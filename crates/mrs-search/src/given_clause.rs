//! The given-clause loop (Otter-style).
//!
//! This is the main proof search algorithm. It alternates between:
//! 1. Selecting a clause from the unprocessed set
//! 2. Generating all inferences with the processed set
//! 3. Adding new clauses to the unprocessed set
//!
//! The loop terminates when:
//! - An empty clause is derived (refutation found)
//! - All clauses are processed (saturation)
//! - A time or clause limit is exceeded

use crate::{HashMap, HashSet, LrsPolicy, SharedClauseChain};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use mrs_calculus::demodulation;
use mrs_calculus::equality;
use mrs_calculus::factoring;
use mrs_calculus::literal_selection::LiteralSelection;
use mrs_calculus::literal_selection::{
    restrict_to_maximal_id, selected_literals_for_search, selected_literals_id,
};
use mrs_calculus::resolution;
use mrs_calculus::subsumption;
use mrs_calculus::superposition;
use mrs_core::clause::{
    AvatarSatTrace, Clause as LegacyClause, ClauseCertificate, ClauseId, ClauseSource,
    avatar_sat_trace_digest,
};
use mrs_core::display::DisplayWithSymbols;
use mrs_core::term_bank::{IdAtom, IdClause, IdLiteral, TermId, TermNode};
use mrs_core::{Atom, Formula, SymbolId, Term};
use mrs_index::fvi::FeatureVector;
use mrs_proof::extract::extract_proof_ids;

use crate::online::{OnlineController, Snapshot};
use crate::select::select;
use crate::state::SearchState;
use crate::weight;
use crate::{SearchConfig, SearchResult};

mod sos;
use sos::*;
mod ac_detect;
use ac_detect::*;
mod avatar_cert;
use avatar_cert::*;
mod shared_pool;
use shared_pool::*;

fn sat_simplification_selected_for_strategy(config: &SearchConfig) -> bool {
    if std::env::var("MRS_SAT_SR").as_deref() != Ok("1") {
        return false;
    }
    match std::env::var("MRS_SAT_SR_STRATEGY") {
        Ok(raw) => raw
            .parse::<usize>()
            .is_ok_and(|strategy_id| strategy_id == config.strategy_id),
        Err(std::env::VarError::NotPresent) => true,
        Err(std::env::VarError::NotUnicode(_)) => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn try_sat_simplification_pair(
    active: &IdClause,
    target: &IdClause,
    bank: &mut mrs_core::term_bank::TermBank,
    deadline: Option<Instant>,
    cancellation: Option<&std::sync::atomic::AtomicBool>,
    stats: &mut crate::SearchStats,
) -> crate::sat_subsumption::SatSimplificationOutcome {
    let attempt =
        crate::sat_subsumption::simplify_pair_until(active, target, bank, deadline, cancellation);
    stats.sat_simplification_attempts += 1;
    stats.sat_simplification_elapsed_us += attempt.elapsed_us;
    if attempt.subsumption_solver_entered {
        stats.sat_subsumption_solver_entries += 1;
    }
    match attempt.subsumption {
        crate::sat_subsumption::SatQueryOutcome::Sat => stats.sat_subsumption_sat += 1,
        crate::sat_subsumption::SatQueryOutcome::Unsat => stats.sat_subsumption_unsat += 1,
        crate::sat_subsumption::SatQueryOutcome::NoMatch => stats.sat_subsumption_no_match += 1,
        crate::sat_subsumption::SatQueryOutcome::Unknown => stats.sat_subsumption_unknown += 1,
        crate::sat_subsumption::SatQueryOutcome::Limit => stats.sat_subsumption_limited += 1,
        crate::sat_subsumption::SatQueryOutcome::InvalidModel => stats.sat_subsumption_invalid += 1,
        crate::sat_subsumption::SatQueryOutcome::NotRun => {}
    }
    if attempt.sr != crate::sat_subsumption::SatQueryOutcome::NotRun {
        stats.sat_sr_attempts += 1;
    }
    if attempt.sr_solver_entered {
        stats.sat_sr_solver_entries += 1;
    }
    match attempt.sr {
        crate::sat_subsumption::SatQueryOutcome::Sat => stats.sat_sr_sat += 1,
        crate::sat_subsumption::SatQueryOutcome::Unsat => stats.sat_sr_unsat += 1,
        crate::sat_subsumption::SatQueryOutcome::NoMatch => stats.sat_sr_no_match += 1,
        crate::sat_subsumption::SatQueryOutcome::Unknown => stats.sat_sr_unknown += 1,
        crate::sat_subsumption::SatQueryOutcome::Limit => stats.sat_sr_limited += 1,
        crate::sat_subsumption::SatQueryOutcome::InvalidModel => stats.sat_sr_invalid += 1,
        crate::sat_subsumption::SatQueryOutcome::NotRun => {}
    }
    match attempt.outcome {
        crate::sat_subsumption::SatSimplificationOutcome::Subsumed => {
            stats.sat_subsumption_deleted += 1
        }
        crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution(_) => {
            stats.sat_sr_simplified += 1
        }
        _ => {}
    }
    attempt.outcome
}

/// After the SAT model changes, move clauses between active and dormant sets to
/// reflect the new assignment. Also updates the demodulation index for any
/// unit-equality clauses that cross the active/dormant boundary.
fn sync_active_dormant(state: &mut SearchState, ordering: &crate::TermOrdering) {
    // 1. Processed -> Dormant
    let mut to_remove: Vec<_> = state
        .processed
        .iter()
        .filter(|p| !state.is_active(p))
        .map(|p| p.id)
        .collect();
    to_remove.sort_unstable();
    for id in to_remove {
        if let Some(p) = state.processed.remove(id, &state.term_bank) {
            if is_unit_positive_equality_id(&p)
                && let IdAtom::Eq(l, r) = &p.literals[0].atom
            {
                use mrs_calculus::ordering::TermComparison;
                if ordering.compare_id(*l, *r, &state.term_bank) == TermComparison::Greater {
                    state
                        .demod_index
                        .remove(*l, &state.term_bank, &(*l, *r, p.id));
                    state.demod_memo.invalidate(*l, &state.term_bank);
                } else if ordering.compare_id(*r, *l, &state.term_bank) == TermComparison::Greater {
                    state
                        .demod_index
                        .remove(*r, &state.term_bank, &(*r, *l, p.id));
                    state.demod_memo.invalidate(*r, &state.term_bank);
                }
            }
            state.dormant_processed.insert(p.id, p);
        }
    }

    // 2. Unprocessed -> Dormant
    let inactive_unproc: HashSet<_> = state
        .unprocessed
        .iter()
        .filter(|id| !state.is_active(state.clause_store.get(id).unwrap()))
        .collect();
    state
        .unprocessed
        .retain(|id| !inactive_unproc.contains(&id));
    for id in inactive_unproc {
        let u = state.clause_store.get(&id).unwrap().clone();
        state.dormant_unprocessed.insert(id, u);
    }

    // 3. Dormant Processed -> Unprocessed
    let mut to_restore_proc: Vec<_> = state
        .dormant_processed
        .keys()
        .copied()
        .filter(|id| state.is_active(state.dormant_processed.get(id).unwrap()))
        .collect();
    to_restore_proc.sort_unstable();
    for id in to_restore_proc {
        let p = state.dormant_processed.remove(&id).unwrap();
        #[cfg(feature = "ml-guidance")]
        let score = state.get_ml_score(&p);
        #[cfg(not(feature = "ml-guidance"))]
        let score = None;
        let w = state.compute_weight(&p);
        state.push_unprocessed(&p, w, score);
    }

    // 4. Dormant Unprocessed -> Unprocessed
    let mut to_restore_unproc: Vec<_> = state
        .dormant_unprocessed
        .keys()
        .copied()
        .filter(|id| state.is_active(state.dormant_unprocessed.get(id).unwrap()))
        .collect();
    to_restore_unproc.sort_unstable();
    for id in to_restore_unproc {
        let u = state.dormant_unprocessed.remove(&id).unwrap();
        #[cfg(feature = "ml-guidance")]
        let score = state.get_ml_score(&u);
        #[cfg(not(feature = "ml-guidance"))]
        let score = None;
        let w = state.compute_weight(&u);
        state.push_unprocessed(&u, w, score);
    }
}

/// Update the SAT model from the solver's current assignment.
fn update_model(state: &mut SearchState) {
    state.avatar.current_model.clear();
    for v in 1..state.avatar.next_var {
        if state.avatar.solver.value(v as i32) == Some(true) {
            state.avatar.current_model.insert(v);
        }
    }
}

/// Hard ceiling on the cross-strategy shared unit-equality pool
/// (`SearchState::shared_pool`).
///
/// Without a cap, strategies can re-broadcast semantically-identical unit
/// equalities to each other indefinitely: each ingested clause is assigned a
/// *fresh* clause id (`given_clause.rs` ingestion loop), so once it is later
/// selected as a "given" clause it is eligible to be pushed straight back to
/// the pool as if it were new — forward-subsumption at ingestion time only
/// checks against each thread's own `processed` set, not against duplicates
/// concurrently sitting in *other* threads' unprocessed queues, so this
/// ping-pong is not reliably caught. On small, equality-heavy problems with a
/// tiny Herbrand vocabulary (e.g. ground boolean-gate rewriting systems) this
/// was observed to produce 100k+ pool pushes and LRS-discards within a few
/// seconds for an otherwise trivial problem, drowning out strategies that
/// would have solved it near-instantly on their own. Capping the pool bounds
/// the worst case while still letting the first (and most valuable) wave of
/// genuinely new derived facts flow between strategies for harder problems.
const SHARED_POOL_CAP: usize = 4096;

/// Runs the given-clause proof search.
///
/// Returns `SearchResult::Refutation(id)` if the empty clause is derived,
/// `SearchResult::Saturated(witness)` if all clauses are processed without
/// contradiction and the configuration audit passes, or `SearchResult::Timeout`
/// on timeout.
fn extract_and_format_proof(
    empty_id: mrs_core::clause::ClauseId,
    state: &crate::state::SearchState,
    proof_bytes_limit: Option<usize>,
) -> String {
    if state.symbols.is_empty() {
        return String::new();
    }
    if std::env::var("TRACE_SEARCH").is_ok() {
        if let Some(ic) = state.clause_store.get(&empty_id) {
            eprintln!(
                "[TRACE] extract_and_format_proof: empty_id = {}, clause in store literals len = {}, source = {:?}",
                empty_id.0,
                ic.literals.len(),
                ic.source
            );
        } else {
            eprintln!(
                "[TRACE] extract_and_format_proof: empty_id = {} NOT FOUND in store!",
                empty_id.0
            );
        }
    }
    let proof =
        mrs_proof::extract::extract_interned_proof(empty_id, &state.clause_store, &state.term_bank);
    mrs_proof::tstp::format_tstp_with_limit(&proof, &state.symbols, proof_bytes_limit)
}

pub fn search(state: &mut SearchState, config: &SearchConfig) -> SearchResult {
    let res = search_internal(state, config);
    match res {
        SearchResult::Refutation(empty_id, tstp) if tstp.is_empty() && empty_id.0 != 0 => {
            if std::env::var("TRACE_SEARCH").is_ok() {
                eprintln!(
                    "[TRACE] search_internal returned Refutation with empty_id = {}",
                    empty_id.0
                );
                for (&cid, ic) in &state.clause_store {
                    if ic.literals.is_empty() {
                        eprintln!(
                            "[TRACE] found actual empty clause in store: id = {}, source = {:?}",
                            cid.0, ic.source
                        );
                    }
                }
            }
            let (final_id, tstp_proof) = if config.use_avatar {
                let is_pure_fol = state
                    .clause_store
                    .get(&empty_id)
                    .is_some_and(|c| c.avatar.is_empty());
                if is_pure_fol {
                    (
                        empty_id,
                        extract_and_format_proof(empty_id, state, config.proof_bytes_limit),
                    )
                } else {
                    let parents = avatar_certificate_parents(state);
                    if parents.is_empty() {
                        return SearchResult::Refutation(
                            empty_id,
                            extract_and_format_proof(empty_id, state, config.proof_bytes_limit),
                        );
                    }
                    let final_id = state.id_gen.next();
                    let split_nodes = avatar_certificate_split_ids(state);
                    let branch_roots = avatar_certificate_branch_ids(state);
                    let mut final_false_clause = IdClause::new(
                        final_id,
                        vec![],
                        mrs_core::clause::ClauseSource::Inference {
                            rule: "avatar_sat_refutation",
                            parents: parents.into(),
                        },
                    );
                    final_false_clause.certificate = Some(ClauseCertificate::AvatarSatRefutation {
                        sat_trace: avatar_sat_trace(
                            state,
                            &split_nodes,
                            &branch_roots,
                            config.emit_avatar_trace,
                        ),
                        split_nodes,
                        branch_roots,
                    });
                    state.register_clause(&final_false_clause);
                    let final_proof = mrs_proof::extract::extract_interned_proof(
                        final_id,
                        &state.clause_store,
                        &state.term_bank,
                    );

                    let tstp = if state.symbols.is_empty() {
                        String::new()
                    } else {
                        mrs_proof::tstp::format_tstp_with_limit(
                            &final_proof,
                            &state.symbols,
                            config.proof_bytes_limit,
                        )
                    };
                    (final_id, tstp)
                }
            } else {
                (
                    empty_id,
                    extract_and_format_proof(empty_id, state, config.proof_bytes_limit),
                )
            };

            if std::env::var("TRACE_SEARCH").is_ok() {
                eprintln!(
                    "[TRACE] wrapper search Refutation called with empty_id = {}, tstp_proof len = {}",
                    final_id.0,
                    tstp_proof.len()
                );
            }
            SearchResult::Refutation(final_id, tstp_proof)
        }
        SearchResult::Refutation(empty_id, tstp) if tstp.is_empty() && empty_id.0 == 0 => {
            let input_ids = avatar_certificate_parents(state);
            if input_ids.is_empty() {
                return SearchResult::Refutation(empty_id, String::new());
            }
            let final_id = state.id_gen.next();
            let split_nodes = avatar_certificate_split_ids(state);
            let branch_roots = avatar_certificate_branch_ids(state);
            let mut final_false_clause = IdClause::new(
                final_id,
                vec![],
                mrs_core::clause::ClauseSource::Inference {
                    rule: "avatar_sat_refutation",
                    parents: input_ids.into(),
                },
            );

            final_false_clause.certificate = Some(ClauseCertificate::AvatarSatRefutation {
                sat_trace: avatar_sat_trace(
                    state,
                    &split_nodes,
                    &branch_roots,
                    config.emit_avatar_trace,
                ),
                split_nodes,
                branch_roots,
            });

            state.register_clause(&final_false_clause);

            // Prune to the root derivation: emitting the whole store would
            // include unused input axioms and dead clauses, which the strict
            // kernel (and TSTP hygiene) rejects as outside the derivation.
            let final_proof = mrs_proof::extract::extract_interned_proof(
                final_id,
                &state.clause_store,
                &state.term_bank,
            );

            let tstp_proof = if state.symbols.is_empty() {
                String::new()
            } else {
                mrs_proof::tstp::format_tstp_with_limit(
                    &final_proof,
                    &state.symbols,
                    config.proof_bytes_limit,
                )
            };
            SearchResult::Refutation(final_id, tstp_proof)
        }
        _ => res,
    }
}

fn search_internal(state: &mut SearchState, config: &SearchConfig) -> SearchResult {
    // Setup consumes the same allowance as inference. Previously AC setup ran
    // before the clock origin and could silently extend the schedule budget.
    let start = Instant::now();
    state.stats.online_mode = config
        .online_control
        .is_enabled()
        .then_some(config.online_control.mode);
    let mut trajectory = std::env::var("MRS_TRAJECTORY_DIGEST")
        .is_ok_and(|value| value == "1")
        .then(Sha256::new);
    let compact_queues = std::env::var("MRS_COMPACT_QUEUES").is_ok_and(|value| value == "1");
    if std::env::var("MRS_SPECIALIZE_QUEUES").is_ok_and(|value| value == "1") {
        state
            .unprocessed
            .specialize(&config.selection, config.sos_depth);
    }
    state.search_deadline = start.checked_add(config.time_limit);
    if config.time_limit.is_zero()
        || state
            .stop_flag
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return SearchResult::Timeout;
    }
    // Arm before setup too: removing redundant clauses can update demodulation
    // indexes through LPO comparisons before the given-clause loop begins.
    let _lpo_budget = crate::LpoBudgetGuard::arm(crate::LPO_STEP_BUDGET);

    let mut ordering = config.ordering.clone();
    let sym_config = ordering.symbol_config();

    // Ordered inference remains useful for finding refutations, but its
    // saturation result is rejected by the completeness audit below.
    let ordered_inferences = config.ordered_inferences_enabled();

    // The combined SAT simplifier is experimental and selected per portfolio
    // strategy. It extends both ordinary subsumption and SR to wider targets;
    // failure to simplify is always a safe no-op.
    let sat_simplification_enabled = sat_simplification_selected_for_strategy(config);
    state.stats.sat_simplification_enabled = sat_simplification_enabled;
    let sr_width_ok = |width: usize| {
        if sat_simplification_enabled {
            width <= crate::sat_subsumption::MAX_SAT_SR_WIDTH
        } else {
            config
                .max_subsumption_resolution_literals
                .is_none_or(|max| width <= max)
        }
    };
    let condense_allowed = |width: usize| {
        config
            .max_condensation_literals
            .is_none_or(|max| width <= max)
    };

    let (comm_syms, assoc_syms, to_remove, ac_axiom_symbols) =
        if std::env::var("MRS_NO_AC").is_ok_and(|value| value != "0") {
            (
                HashSet::default(),
                HashSet::default(),
                Vec::new(),
                Vec::new(),
            )
        } else {
            detect_ac_symbols(state)
        };
    if state.budget_expired() {
        return SearchResult::Timeout;
    }
    state.comm_symbols = comm_syms.clone();
    state.assoc_symbols = assoc_syms.clone();

    let ac_syms: HashSet<SymbolId> = comm_syms.intersection(&assoc_syms).copied().collect();
    let mut ac_normalize_syms = ac_syms.clone();
    if config.distributed_ac_syntactic {
        let distributed = distributed_ac_symbols(state, &ac_syms);
        for symbol in distributed {
            ac_normalize_syms.remove(&symbol);
        }
    }
    // Cite every detected commutativity/associativity axiom, not only the
    // symbols that are both commutative and associative (AC normalization).
    // Commutative-only or associative-only unification also uses these
    // axioms: a derived commutativity law (e.g. BOO's `add` from functional
    // relation normalization) justifies a theory-aware superposition match
    // just as a direct source axiom does.
    state.ac_axiom_ids = ac_axiom_symbols.into_iter().map(|(id, _)| id).collect();
    state.ac_axiom_ids.sort_unstable();
    state.ac_axiom_ids.dedup();
    if !ac_syms.is_empty() {
        state.ac_normalize_all(&ac_normalize_syms);
        if state.budget_expired() {
            return SearchResult::Timeout;
        }
        if matches!(
            ordering,
            crate::TermOrdering::KBO | crate::TermOrdering::CustomKBO(_)
        ) {
            ordering = crate::TermOrdering::CustomACKBO(
                sym_config.clone(),
                std::sync::Arc::new(ac_syms.clone()),
            );
        } else if matches!(
            ordering,
            crate::TermOrdering::LPO | crate::TermOrdering::CustomLPO(_)
        ) {
            ordering = crate::TermOrdering::CustomACRPO(
                sym_config.clone(),
                std::sync::Arc::new(ac_syms.clone()),
            );
        }
    }

    for id in to_remove {
        if start.elapsed() >= config.time_limit {
            return SearchResult::Timeout;
        }
        state.remove_clause_and_orphans(id, &ordering);
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }
    }
    // Initial memory watchdog check
    if let Some(limit_mb) = config.resource_limits.max_memory_mb
        && let Some(current_mb) = crate::current_memory_mb()
        && current_mb >= limit_mb
    {
        if std::env::var("TRACE_SEARCH").is_ok() {
            eprintln!(
                "[WATCHDOG] Initial memory limit exceeded: {} MB >= {} MB",
                current_mb, limit_mb
            );
        }
        return SearchResult::ResourceOut(crate::ResourceReason::Memory {
            limit_mb,
            rss_mb: current_mb,
        });
    }

    // Initial SAT sync
    if config.use_avatar {
        state.avatar.current_model.clear();
        match solve_avatar_with_budget(state) {
            mrs_cadical::SolveResult::Sat => {
                update_model(state);
                sync_active_dormant(state, &ordering);
                if crate::lpo_budget_expired() {
                    return SearchResult::Timeout;
                }
            }
            mrs_cadical::SolveResult::Unsat => {
                if std::env::var("TRACE_SEARCH").is_ok() {
                    eprintln!("[TRACE] return site 1 (line 437) called with id = 0");
                }
                return SearchResult::Refutation(mrs_core::clause::ClauseId(0), String::new());
            }
            mrs_cadical::SolveResult::Unknown => return SearchResult::Timeout,
        }
    }

    // Check for initial empty clauses
    let mut initial_ids: Vec<_> = state.unprocessed.iter().collect();
    initial_ids.sort_unstable();
    // Set-of-support depth actually enforced for this search.
    //
    // A set-of-support restriction is a promise that inferences touching the
    // goal are worth making and axiom-side churn is not. When the input cannot
    // keep that promise the gate stops being a restriction and becomes a total
    // block: if *every* inference the input admits has both parents outside the
    // support set, the search consumes its input clauses, generates nothing and
    // gives up. The restriction did not focus the search, it ended it.
    //
    // That degenerate case is not hypothetical, and it is not cheap. It costs
    // two whole FNE portfolio workers (s10, s13) their entire budget on TPTP's
    // LCL "theoremhood" encodings, where the negated conjecture is a lone
    // negative unit that unifies with nothing and the only productive step is
    // axiom-side: on `LCL978+1` both workers report `processed=3 generated=0`
    // and `GaveUp` in 71 ms. Detect it on the input clauses and fall back to
    // unrestricted inference; whenever the support set can still reach an
    // inference the restriction is kept exactly as configured.
    let mut sos_depth = config.sos_depth;
    if sos_depth < u32::MAX
        && sos_blocks_every_input_inference(
            state,
            &initial_ids,
            sos_depth,
            &config.literal_selection,
        )
    {
        if std::env::var("TRACE_SEARCH").is_ok() {
            eprintln!(
                "[TRACE] set-of-support at depth {sos_depth} blocks every inference the input \
                 admits; running unrestricted"
            );
        }
        sos_depth = u32::MAX;
    }

    for id in initial_ids {
        if state.budget_expired() {
            return SearchResult::Timeout;
        }
        let clause = state.clause_store.get(&id).unwrap().clone();
        if clause.is_empty() {
            if clause.avatar.is_empty() || !config.use_avatar {
                if std::env::var("TRACE_SEARCH").is_ok() {
                    eprintln!(
                        "[TRACE] return site 2 (line 447) called with id = {}",
                        clause.id.0
                    );
                }
                return SearchResult::Refutation(clause.id, String::new());
            } else {
                let avatar = clause.avatar.clone();
                let cid = clause.id;
                match avatar_refute_branch(state, cid, &avatar, &ordering) {
                    AvatarBranchResult::Unsat => {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 3 (line 452) called with id = {}",
                                cid.0
                            );
                        }
                        return SearchResult::Refutation(cid, String::new());
                    }
                    AvatarBranchResult::Sat | AvatarBranchResult::Unknown => {}
                }
            }
        }
    }

    let mut iteration: u64 = 0;
    // Consecutive given-clause iterations that produced nothing, used to drop
    // a set-of-support restriction that is not paying for itself.
    let mut starved_iterations: u32 = 0;
    let mut runtime_lrs_tuning = config.lrs_tuning;
    let mut runtime_selection = config.selection.clone();
    let trace_online = std::env::var("TRACE_ONLINE").is_ok();
    let mut online_controller = OnlineController::new(
        config.online_control,
        config.lrs_policy != LrsPolicy::Disabled,
        runtime_lrs_tuning,
        runtime_selection.clone(),
        sos_depth,
        Snapshot::new(
            iteration,
            state.stats.processed,
            state.stats.generated,
            state.stats.forward_subsumed,
            state.stats.backward_deleted,
            state.stats.weight_discarded,
            state.unprocessed.active_count(),
        ),
    );

    loop {
        // Ingest shared clauses (each entry is a full ancestor chain: input
        // clauses first, the shared unit-equality clause last).
        if should_poll_shared_pool(iteration, config.shared_pool_poll_interval)
            && let Some(pool_lock) = &state.shared_pool
        {
            let mut to_add: Vec<SharedClauseChain> = Vec::new();
            if let Ok(pool) = pool_lock.read() {
                to_add = ready_shared_chains(
                    &pool,
                    &state.shared_pool_seen,
                    iteration / config.shared_pool_poll_interval,
                );
            }
            for entry in to_add {
                let existing_names = state.symbols.iter_names().map(str::to_owned).collect();
                let existing_definitions = state
                    .clause_store
                    .values()
                    .filter_map(|clause| match clause.source {
                        ClauseSource::Introduced { symbol, .. } => {
                            Some((clause.id, symbol, state.term_bank.clause_to_legacy(clause)))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                let mut symbol_map = {
                    let symbols = std::sync::Arc::make_mut(&mut state.symbols);
                    entry
                        .symbol_names
                        .iter()
                        .map(|name| symbols.intern(name))
                        .collect::<Vec<_>>()
                };
                let mut chain = entry.chain;
                isolate_shared_introduced_symbols(
                    &chain,
                    &entry.symbol_names,
                    &existing_names,
                    &existing_definitions,
                    std::sync::Arc::make_mut(&mut state.symbols),
                    &mut symbol_map,
                );
                if !chain
                    .iter_mut()
                    .all(|clause| remap_shared_clause_symbols(clause, &symbol_map))
                {
                    // Do not retry malformed entries or partially insert them
                    // into the receiving worker's proof store.
                    state.shared_pool_seen.insert(entry.key);
                    continue;
                }

                // Deduplicate compatible introduced definitions across the
                // imported chain itself as well as against definitions already
                // present in this worker. Multiple workers can publish paths
                // that introduce the same goal_d* definition; retaining both
                // nodes would make a semantically identical proof fail the
                // verifier's fresh-symbol invariant.
                let mut known_definitions = existing_definitions;
                let mut definition_reuse: HashMap<ClauseId, ClauseId> = HashMap::default();
                for clause in &chain {
                    let ClauseSource::Introduced { symbol, .. } = clause.source else {
                        continue;
                    };
                    if let Some(existing_id) =
                        find_compatible_definition_id(clause, symbol, &known_definitions)
                    {
                        definition_reuse.insert(clause.id, existing_id);
                    } else {
                        known_definitions.push((clause.id, symbol, clause.clone()));
                    }
                }

                state.shared_pool_seen.insert(entry.key);
                state.stats.shared_imported += 1;
                // Remap every clause ID in the chain to a fresh local ID,
                // and rewrite `Inference` parent references accordingly,
                // so the spliced-in subtree is fully self-consistent
                // within this thread's own `clause_store` — preserving
                // real derivation history instead of the old parent-less
                // `shared` stub, which failed GDV-style structural
                // "every derived formula has parents" checks.
                let head_old_id = chain.last().map(|clause| clause.id);
                let mut remap: HashMap<ClauseId, ClauseId> = HashMap::default();
                let mut imported = Vec::with_capacity(chain.len());
                for mut c in chain {
                    let old_id = c.id;
                    if let Some(&existing_id) = definition_reuse.get(&old_id) {
                        remap.insert(old_id, existing_id);
                        continue;
                    }
                    let new_id = state.id_gen.next();
                    remap.insert(old_id, new_id);
                    c.id = new_id;
                    imported.push(c);
                }
                for mut c in imported {
                    remap_shared_clause_ids(&mut c, &remap);
                    let id_clause = state.term_bank.clause_from_legacy(&c);
                    state.register_clause(&id_clause);
                }
                let head = head_old_id
                    .and_then(|old_id| remap.get(&old_id).copied())
                    .and_then(|id| state.clause_store.get(&id).cloned());

                // Only the chain's head (the shared unit equality itself)
                // is offered to the active search as a new premise;
                // ancestors are recorded in `clause_store` purely for
                // provenance/proof extraction and are not re-indexed or
                // re-selected.
                if let Some(id_clause) = head {
                    let fv = FeatureVector::from_id_clause(&id_clause, &state.term_bank);
                    let candidates = state.processed.subsumption_candidate_ids(&fv);
                    let already_present = candidates.iter().any(|id| {
                        state.processed.get(*id).is_some_and(|p| {
                            p.avatar_is_subset_of(&id_clause)
                                && subsumption::subsumes_id_until(
                                    p,
                                    &id_clause,
                                    &mut state.term_bank,
                                    state.search_deadline,
                                )
                        })
                    });
                    if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                        return SearchResult::Timeout;
                    }
                    if crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                    if !already_present {
                        #[cfg(feature = "ml-guidance")]
                        let score = state.get_ml_score(&id_clause);
                        #[cfg(not(feature = "ml-guidance"))]
                        let score = None;
                        let w = state.compute_weight(&id_clause);
                        state.push_unprocessed(&id_clause, w, score);
                    }
                }
            }
        }

        if iteration.is_multiple_of(100) && iteration >= 100 {
            // Experimental storage-only maintenance: never delete a live
            // clause or alter queue priorities. The threshold is opt-in until
            // representative cost/benefit measurements establish a default.
            if compact_queues
                && state.unprocessed.stored_entries()
                    > state
                        .unprocessed
                        .active_count()
                        .saturating_mul(32)
                        .max(4096)
            {
                state.stats.queue_tombstones_removed += state.unprocessed.compact() as u64;
            }
        }

        if let Some(controller) = online_controller.as_mut()
            && let Some(observation) = controller.observe(
                Snapshot::new(
                    iteration,
                    state.stats.processed,
                    state.stats.generated,
                    state.stats.forward_subsumed,
                    state.stats.backward_deleted,
                    state.stats.weight_discarded,
                    state.unprocessed.active_count(),
                ),
                sos_depth,
            )
        {
            let action = observation
                .event
                .as_ref()
                .map(|event| event.action.as_str());
            state.stats.online_observations += 1;
            state.stats.online_last_regime = Some(observation.regime);
            runtime_lrs_tuning = observation.lrs_tuning;
            runtime_selection = observation.selection;
            sos_depth = observation.sos_depth;
            if trace_online {
                eprintln!(
                    "[ONLINE] strategy={} iter={} regime={} action={} processed={} generated={} \
                     subsumed={} backward_deleted={} weight_discarded={} passive={}",
                    config.strategy_id,
                    iteration,
                    observation.regime.as_str(),
                    action.unwrap_or("none"),
                    observation.metrics.processed,
                    observation.metrics.generated,
                    observation.metrics.forward_subsumed,
                    observation.metrics.backward_deleted,
                    observation.metrics.weight_discarded,
                    observation.metrics.passive_after,
                );
            }
            if let Some(event) = observation.event {
                state.stats.online_redirects += 1;
                state.stats.online_events.push(event);
            }
        }

        let lrs_interval = runtime_lrs_tuning.maintenance_interval.max(1);
        if iteration.is_multiple_of(lrs_interval) && iteration >= lrs_interval {
            let elapsed = start.elapsed();
            if let Some(target_size) = lrs_target_size(
                config.lrs_policy,
                iteration,
                elapsed,
                config.time_limit,
                runtime_lrs_tuning.target_floor,
            ) {
                let active = state.unprocessed.active_count();
                // Start pruning early once the process is using a large enough
                // share of its memory budget to be at risk. The share is a
                // fraction of the configured ceiling rather than a fixed 1 GB,
                // so a memory-constrained run prunes early and a large-memory
                // run does not prune at a threshold that is irrelevant to it.
                let mem_pressure = match (
                    crate::current_memory_mb(),
                    config.resource_limits.max_memory_mb,
                ) {
                    (Some(mem_mb), Some(limit)) if limit > 0 => {
                        mem_mb
                            >= limit
                                .saturating_mul(runtime_lrs_tuning.memory_pressure_percent.min(100))
                                / 100
                    }
                    (Some(mem_mb), None) => {
                        mem_mb > runtime_lrs_tuning.unbounded_memory_threshold_mb
                    }
                    _ => false,
                };
                let target_with_margin =
                    target_size.saturating_add(runtime_lrs_tuning.prune_margin);
                let should_prune = if active > runtime_lrs_tuning.active_threshold {
                    active > target_with_margin
                } else {
                    mem_pressure && active > target_with_margin
                };

                if should_prune {
                    let age_reserve = std::env::var("MRS_LRS_AGE_RESERVE")
                        .ok()
                        .and_then(|value| value.parse::<usize>().ok())
                        .unwrap_or(runtime_lrs_tuning.age_reserve_percent);
                    let discarded = state.unprocessed.prune(target_size, age_reserve);
                    state.stats.lrs_discarded += discarded as u64;
                    state.term_bank.clear_pattern_renames();
                    if std::env::var("TRACE_LRS").is_ok() {
                        eprintln!(
                            "[LRS] pruned passive queue to target={} (discarded {})",
                            target_size, discarded
                        );
                    }
                }
            }
        }

        // Hard search-resource ceilings are independent of the periodic LRS
        // pruning cadence. The processed limit in particular must be checked
        // after every given clause to be an exact fixed-work cap.
        if let Some(limit) = config.resource_limits.max_processed
            && state.stats.processed >= limit
        {
            if std::env::var("TRACE_SEARCH").is_ok() {
                eprintln!(
                    "[RESOURCE] Processed clause limit exceeded: {} >= {}",
                    state.stats.processed, limit
                );
            }
            return SearchResult::ResourceOut(crate::ResourceReason::MaxProcessed {
                limit,
                processed: state.stats.processed,
            });
        }
        if iteration.is_multiple_of(10) && iteration >= 10 {
            // Memory is process-wide across the portfolio. Sample more often
            // than the queue/term ceilings so one fast allocation burst is
            // less likely to cross the host's limit before a worker notices.
            if let Some(limit_mb) = config.resource_limits.max_memory_mb
                && let Some(current_mb) = crate::current_memory_mb()
                && current_mb >= limit_mb
            {
                if std::env::var("TRACE_SEARCH").is_ok() {
                    eprintln!(
                        "[WATCHDOG] Memory limit exceeded: {} MB >= {} MB",
                        current_mb, limit_mb
                    );
                }
                return SearchResult::ResourceOut(crate::ResourceReason::Memory {
                    limit_mb,
                    rss_mb: current_mb,
                });
            }
        }

        if iteration.is_multiple_of(100) && iteration >= 100 {
            // --- Resource Containment Ceilings ---
            if let Some(limit) = config.resource_limits.max_passive {
                let passive_count = state.unprocessed.active_count() as u64;
                if passive_count >= limit {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[RESOURCE] Passive clause limit exceeded: {} >= {}",
                            passive_count, limit
                        );
                    }
                    return SearchResult::ResourceOut(crate::ResourceReason::MaxPassive {
                        limit,
                        passive: passive_count,
                    });
                }
            }
            if let Some(limit) = config.resource_limits.max_terms
                && state.term_bank.len() >= limit
            {
                if std::env::var("TRACE_SEARCH").is_ok() {
                    eprintln!(
                        "[RESOURCE] Term bank limit exceeded: {} >= {}",
                        state.term_bank.len(),
                        limit
                    );
                }
                return SearchResult::ResourceOut(crate::ResourceReason::TermBank {
                    limit,
                    len: state.term_bank.len(),
                });
            }
        }

        let given_id = match select(
            &mut state.unprocessed,
            &runtime_selection,
            iteration,
            sos_depth,
        ) {
            Some(id) => id,
            None => break,
        };

        let given = state.clause_store.get(&given_id).unwrap().clone();
        if let Some(digest) = &mut trajectory {
            record_trajectory(digest, &given, &state.term_bank, &state.symbols);
            state.stats.trajectory_sha256 = Some(
                digest
                    .clone()
                    .finalize()
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect(),
            );
        }
        let mut given = state.ac_normalize_for_search(given, &ac_normalize_syms);

        let trace_progress = std::env::var("TRACE_PROGRESS").is_ok();
        if trace_progress {
            eprintln!(
                "[PROGRESS] iter={} given={} lits={} terms={} processed={} passive={}",
                iteration,
                given.id.0,
                given.literals.len(),
                state.term_bank.len(),
                state.stats.processed,
                state.unprocessed.active_count()
            );
        }

        if !state.is_active(&given) {
            state.dormant_unprocessed.insert(given.id, given);
            continue;
        }

        // Record where the run stood at the CASC reference wall clock, once.
        // In casc-sim the search continues past this point, so without a record
        // here a memory stop and a plain timeout look identical in the report.
        if state.stats.casc_limit_state.is_none()
            && let Some(reference) = config.casc_reference_limit
        {
            let elapsed = start.elapsed();
            if elapsed >= reference {
                state.stats.casc_limit_state = Some(crate::CascLimitState {
                    elapsed_ms: elapsed.as_millis() as u64,
                    iterations: state.stats.iterations,
                    processed: state.stats.processed,
                    generated: state.stats.generated,
                    passive: state.stats.passive_size,
                });
            }
        }

        // Check time limit (and parallel stop-flag)
        if start.elapsed() >= config.time_limit
            || state
                .stop_flag
                .as_ref()
                .is_some_and(|f| f.load(Ordering::Relaxed))
            // An LPO comparison gave up, so this iteration's inferences were
            // decided from an incomplete comparison set. Stop now, at the top of
            // the iteration, rather than continuing on a partially ordered term
            // set.
            || crate::lpo_budget_expired()
        {
            return SearchResult::Timeout;
        }

        // Skip tautologies
        if given.is_tautology() {
            iteration += 1;
            continue;
        }

        // Forward subsumption and subsumption resolution
        let mut given_fv = FeatureVector::from_id_clause(&given, &state.term_bank);
        // The candidate list is built once, not once per removed literal.
        //
        // `subsumption_resolution_candidates_for` unions the posting lists of
        // the target's symbols and then applies the feature-vector test. Every
        // one of those conditions is *stricter* as the target loses literals
        // (its symbol set shrinks, and `can_subsumption_resolve` compares the
        // candidate's widths and counts against a shrinking target), so the
        // list built for the widest target is a superset of the list any later
        // iteration would build. Re-testing a few now-rejected candidates costs
        // a feature-vector comparison; rebuilding the list costs a hash set
        // over every processed clause that shares a symbol with the target,
        // once per literal removed, which on an equational problem is most of
        // the processed set.
        let sat_width_threshold = config.max_subsumption_resolution_literals.unwrap_or(20);
        let mut sr_candidates = if sr_width_ok(given.literals.len()) {
            state
                .processed
                .subsumption_resolution_candidates_for(&given, &given_fv)
        } else {
            Vec::new()
        };
        let initial_sat_pair = sat_simplification_enabled
            && given.literals.len() > sat_width_threshold
            && given.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH;
        if initial_sat_pair {
            // A plain subsumer is also an SR feature-vector candidate, but union
            // both index queries here so the combined check remains robust if
            // either filter is tightened independently in the future.
            sr_candidates.extend(state.processed.subsumption_candidate_ids(&given_fv));
            sr_candidates.sort_unstable();
            sr_candidates.dedup();
        }
        let mut given_subsumed = false;
        loop {
            if !sr_width_ok(given.literals.len()) {
                break;
            }
            if start.elapsed() >= config.time_limit {
                return SearchResult::Timeout;
            }
            let mut changed = false;
            for candidate_id in &sr_candidates {
                if start.elapsed() >= config.time_limit {
                    return SearchResult::Timeout;
                }
                if !state
                    .processed
                    .feature_vector(*candidate_id)
                    .is_some_and(|fv| fv.can_subsumption_resolve(&given_fv))
                {
                    continue;
                }
                let Some(p) = state.processed.get(*candidate_id) else {
                    continue;
                };
                let pair_result = if p.avatar_is_subset_of(&given) {
                    if sat_simplification_enabled
                        && given.literals.len() > sat_width_threshold
                        && given.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH
                    {
                        try_sat_simplification_pair(
                            p,
                            &given,
                            &mut state.term_bank,
                            state.search_deadline,
                            state.stop_flag.as_deref(),
                            &mut state.stats,
                        )
                    } else {
                        subsumption::subsumption_resolution_id_until(
                            p,
                            &given,
                            &mut state.term_bank,
                            state.search_deadline,
                        )
                        .map(
                            crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution,
                        )
                        .unwrap_or(
                            crate::sat_subsumption::SatSimplificationOutcome::NoSimplification,
                        )
                    }
                } else {
                    crate::sat_subsumption::SatSimplificationOutcome::NoSimplification
                };
                if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                    return SearchResult::Timeout;
                }
                if pair_result == crate::sat_subsumption::SatSimplificationOutcome::Subsumed {
                    given_subsumed = true;
                    break;
                }
                if let crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution(
                    removed_idx,
                ) = pair_result
                {
                    let parent = p.id;
                    let target_proof_id = given
                        .proof_id
                        .unwrap_or(mrs_core::witness::ProofNodeId(given.id.0));
                    let subsumer_proof_id =
                        p.proof_id.unwrap_or(mrs_core::witness::ProofNodeId(p.id.0));
                    let mut new_lits = given.literals.clone();
                    new_lits.remove(removed_idx);
                    given = IdClause::new_avatar(
                        state.id_gen.next(),
                        new_lits,
                        ClauseSource::Inference {
                            rule: "subsumption_resolution",
                            parents: vec![given.id, parent].into(),
                        },
                        given.avatar.clone(),
                    );
                    given.witness = Some(mrs_core::witness::ProofWitness::SubsumptionResolution {
                        target: target_proof_id,
                        subsumer: subsumer_proof_id,
                        deleted_lit_idx: removed_idx,
                    });
                    state.register_clause(&given);
                    given_fv = FeatureVector::from_id_clause(&given, &state.term_bank);
                    changed = true;
                    break;
                }
            }
            if !changed || given.is_empty() {
                break;
            }
        }
        if given_subsumed {
            state.stats.forward_subsumed += 1;
            iteration += 1;
            continue;
        }
        if start.elapsed() >= config.time_limit {
            return SearchResult::Timeout;
        }
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        if given.is_empty() {
            if given.avatar.is_empty() {
                if std::env::var("TRACE_AVATAR").is_ok() {
                    eprintln!(
                        "[AVATAR] empty given {} (no avatar) → Refutation",
                        given.id.0
                    );
                }
                if std::env::var("TRACE_SEARCH").is_ok() {
                    eprintln!(
                        "[TRACE] return site 4 (line 626) called with id = {}",
                        given.id.0
                    );
                }
                return SearchResult::Refutation(given.id, String::new());
            } else {
                let avatar = given.avatar.clone();
                let id = given.id;
                if std::env::var("TRACE_AVATAR").is_ok() {
                    eprintln!(
                        "[AVATAR] empty given {} (avatar={:?}): calling avatar_refute_branch",
                        id.0, avatar
                    );
                }
                if matches!(
                    avatar_refute_branch(state, id, &avatar, &ordering),
                    AvatarBranchResult::Unsat
                ) {
                    if std::env::var("TRACE_AVATAR").is_ok() {
                        eprintln!(
                            "[AVATAR] empty given {}: avatar_refute_branch returned false → Refutation",
                            id.0
                        );
                    }
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!("[TRACE] return site 5 (line 643) called with id = {}", id.0);
                    }
                    return SearchResult::Refutation(id, String::new());
                }
                continue;
            }
        }

        // A wide target has already been checked for both ordinary subsumption
        // and SR against this candidate superset. Narrow targets retain the
        // legacy ordinary-subsumption path.
        let combined_wide_subsumption_checked = sat_simplification_enabled
            && given.literals.len() > sat_width_threshold
            && given.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH;
        if !combined_wide_subsumption_checked {
            let candidates = state.processed.subsumption_candidate_ids(&given_fv);
            let mut subsumed = false;
            for id in &candidates {
                if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                    return SearchResult::Timeout;
                }
                if state.processed.get(*id).is_some_and(|p| {
                    p.avatar_is_subset_of(&given)
                        && subsumption::subsumes_id_until(
                            p,
                            &given,
                            &mut state.term_bank,
                            state.search_deadline,
                        )
                }) {
                    subsumed = true;
                    break;
                }
            }
            if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                return SearchResult::Timeout;
            }
            if subsumed {
                state.stats.forward_subsumed += 1;
                iteration += 1;
                continue;
            }
        }

        // Forward demodulation: simplify given using unit equalities
        let given = {
            let simplified = demodulation::demodulate_id_until(
                &given,
                &mut state.term_bank,
                &state.demod_index,
                &state.clause_store,
                &mut state.id_gen,
                &ac_syms,
                Some(&mut state.demod_memo),
                state.search_deadline,
            );
            if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                return SearchResult::Timeout;
            }
            if let Some(simplified) = simplified {
                state.register_clause(&given);
                state.register_clause(&simplified);
                simplified
            } else {
                given
            }
        };
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        // Destructive Equality Resolution (DER)
        let given = if let Some((simplified, steps)) =
            crate::der::destructive_equality_resolution_id(
                &given,
                &mut state.term_bank,
                &mut state.id_gen,
            ) {
            state.register_clause(&given);
            for s in &steps {
                state.register_clause(s);
            }
            state.register_clause(&simplified);
            if simplified.is_empty() {
                if simplified.avatar.is_empty() || !config.use_avatar {
                    return SearchResult::Refutation(simplified.id, String::new());
                }
                let avatar = simplified.avatar.clone();
                let id = simplified.id;
                if matches!(
                    avatar_refute_branch(state, id, &avatar, &ordering),
                    AvatarBranchResult::Unsat
                ) {
                    return SearchResult::Refutation(id, String::new());
                }
            }
            simplified
        } else {
            given
        };
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        // Condensation
        let condensed = if condense_allowed(given.literals.len()) {
            subsumption::condense_id_until(
                &given,
                &mut state.term_bank,
                &mut state.id_gen,
                state.search_deadline,
            )
        } else {
            None
        };
        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
            return SearchResult::Timeout;
        }
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }
        let given = if let Some(condensed) = condensed {
            if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                return SearchResult::Timeout;
            }
            state.register_clause(&given);
            state.register_clause(&condensed);
            condensed
        } else {
            given
        };
        state.register_clause(&given);
        let given_fv = FeatureVector::from_id_clause(&given, &state.term_bank);

        // Compute selected literals for the given clause (with the ordered-
        // inference maximal-literal restriction for all-positive clauses).
        let given_sel = {
            let base = selected_literals_for_search(
                &given,
                &config.literal_selection,
                &ordering,
                &mut state.term_bank,
            );
            if ordered_inferences {
                restrict_to_maximal_id(&given, &base, &ordering, &mut state.term_bank)
            } else {
                base
            }
        };
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        // Generate inferences
        let mut new_clauses = Vec::new();

        // --- Resolution ---
        {
            let mut resolution_partner_ids = HashSet::default();
            'resolution: for &lit_idx in &given_sel {
                let lit = &given.literals[lit_idx];
                let partners = state.processed.resolution_partner_ids(
                    &lit.atom,
                    lit.positive,
                    &state.term_bank,
                );
                if std::env::var("TRACE_RES").is_ok() {
                    eprintln!(
                        "[RES] given={} dist={} sel={:?} partners={}",
                        given.id.0,
                        given.distance,
                        given_sel,
                        partners.len()
                    );
                }
                for partner_id in partners {
                    let Some(partner) = state.processed.get(partner_id) else {
                        continue;
                    };
                    // SOS restriction: skip if both parents are outside the support set.
                    if std::env::var("TRACE_RES").is_ok() {
                        eprintln!(
                            "[RES]   partner={} dist={} sos_gate={} unit_gate={}",
                            partner.id.0,
                            partner.distance,
                            sos_depth < u32::MAX
                                && given.distance >= sos_depth
                                && partner.distance >= sos_depth,
                            config.unit_only_resolution
                                && given.literals.len() > 1
                                && partner.literals.len() > 1
                        );
                    }
                    if sos_depth < u32::MAX
                        && given.distance >= sos_depth
                        && partner.distance >= sos_depth
                    {
                        continue;
                    }
                    // Unit-only restriction: at least one parent must be a unit clause.
                    if config.unit_only_resolution
                        && given.literals.len() > 1
                        && partner.literals.len() > 1
                    {
                        continue;
                    }
                    if resolution_partner_ids.insert(partner.id) {
                        // Guidance mutates the whole state; clone only the
                        // partner that survived deduplication and cheap gates.
                        let partner = partner.clone();
                        #[cfg(feature = "parent-guidance")]
                        let inference_kind =
                            mrs_core::ml::parent_guidance::InferenceKind::Resolution;
                        #[cfg(feature = "parent-guidance")]
                        let (reject, sample) = state.reject_parent_pair(
                            &given,
                            &partner,
                            inference_kind,
                            given_sel.len() + partner.literals.len(),
                        );
                        #[cfg(not(feature = "parent-guidance"))]
                        let reject = false;
                        if reject {
                            state.stats.parent_guidance_pruned += 1;
                            continue;
                        }
                        #[cfg(feature = "parent-guidance")]
                        let parent_sample = sample;
                        let active_sel = {
                            let base = selected_literals_for_search(
                                &partner,
                                &config.literal_selection,
                                &ordering,
                                &mut state.term_bank,
                            );
                            if ordered_inferences {
                                restrict_to_maximal_id(
                                    &partner,
                                    &base,
                                    &ordering,
                                    &mut state.term_bank,
                                )
                            } else {
                                base
                            }
                        };
                        if crate::lpo_budget_expired() {
                            return SearchResult::Timeout;
                        }
                        let resolvents = resolution::resolve_selected_id_until(
                            &given,
                            &partner,
                            &mut state.term_bank,
                            &mut state.id_gen,
                            Some(&given_sel),
                            Some(&active_sel),
                            &state.comm_symbols,
                            &state.assoc_symbols,
                            state.search_deadline,
                        );
                        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                            return SearchResult::Timeout;
                        }
                        #[cfg(feature = "parent-guidance")]
                        state.record_parent_pair_outcome(parent_sample, !resolvents.is_empty());
                        for mut r in resolvents {
                            mark_ac_resolution(&mut r, &state.ac_axiom_ids);
                            new_clauses.push(r);
                        }
                        if start.elapsed() >= config.time_limit || crate::lpo_budget_expired() {
                            return SearchResult::Timeout;
                        }
                    }
                }
                if start.elapsed() >= config.time_limit {
                    break 'resolution;
                }
            }
        }

        // --- Superposition ---
        {
            // (1) Given as equation source, processed as targets
            let given_has_pos_eq = given
                .literals
                .iter()
                .any(|l| l.positive && matches!(&l.atom, IdAtom::Eq(_, _)));

            if given_has_pos_eq {
                let mut candidate_targets = Vec::new();
                let mut seen_ids = HashSet::default();
                for lit in &given.literals {
                    if lit.positive
                        && let IdAtom::Eq(l, r) = &lit.atom
                    {
                        for side in [*l, *r] {
                            if !matches!(
                                state.term_bank.get(side),
                                mrs_core::term_bank::TermNode::Var(_)
                            ) {
                                for tgt in state
                                    .processed
                                    .superposition_target_ids(side, &state.term_bank)
                                {
                                    if seen_ids.insert(tgt) {
                                        candidate_targets.push(tgt);
                                    }
                                }
                            }
                        }
                    }
                }
                candidate_targets.sort_unstable();

                for id in candidate_targets {
                    let Some(active) = state.processed.get(id) else {
                        continue;
                    };
                    assert_indexed_clause_matches_store(state, active, "given-as-equation-source");
                    if sos_depth < u32::MAX
                        && given.distance >= sos_depth
                        && active.distance >= sos_depth
                    {
                        continue;
                    }
                    // Parent guidance mutates `state`; own the active clause
                    // before sampling so the processed-store borrow is released.
                    // Without the feature, keep this hot path zero-copy.
                    #[cfg(feature = "parent-guidance")]
                    let active_owned = active.clone();
                    #[cfg(feature = "parent-guidance")]
                    let active = &active_owned;
                    #[cfg(feature = "parent-guidance")]
                    let (reject, parent_sample) = state.reject_parent_pair(
                        &given,
                        active,
                        mrs_core::ml::parent_guidance::InferenceKind::GivenAsEqualitySource,
                        given_sel.len() + active.literals.len(),
                    );
                    #[cfg(not(feature = "parent-guidance"))]
                    let reject = false;
                    if reject {
                        state.stats.parent_guidance_pruned += 1;
                        continue;
                    }
                    let active_sel = {
                        let base = selected_literals_for_search(
                            active,
                            &config.literal_selection,
                            &ordering,
                            &mut state.term_bank,
                        );
                        if ordered_inferences {
                            restrict_to_maximal_id(active, &base, &ordering, &mut state.term_bank)
                        } else {
                            base
                        }
                    };
                    if crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                    let sp = superposition::superpose_selected_id_until(
                        &given,
                        active,
                        &mut state.term_bank,
                        &ordering,
                        &mut state.id_gen,
                        Some(&active_sel),
                        &state.comm_symbols,
                        &state.assoc_symbols,
                        state.search_deadline,
                    );
                    #[cfg(feature = "parent-guidance")]
                    state.record_parent_pair_outcome(parent_sample, !sp.is_empty());
                    new_clauses.extend(sp.into_iter().map(|mut clause| {
                        mark_ac_superposition(&mut clause, &state.ac_axiom_ids);
                        clause
                    }));
                    if start.elapsed() >= config.time_limit || crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                }
                // self-superposition
                if start.elapsed() >= config.time_limit {
                    return SearchResult::Timeout;
                }
                if sos_depth == u32::MAX || given.distance < sos_depth {
                    let given_sel_local = {
                        let base = selected_literals_for_search(
                            &given,
                            &config.literal_selection,
                            &ordering,
                            &mut state.term_bank,
                        );
                        if ordered_inferences {
                            restrict_to_maximal_id(&given, &base, &ordering, &mut state.term_bank)
                        } else {
                            base
                        }
                    };
                    if crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                    #[cfg(feature = "parent-guidance")]
                    let (reject_self, self_sample) = state.reject_parent_pair(
                        &given,
                        &given,
                        mrs_core::ml::parent_guidance::InferenceKind::SelfSuperposition,
                        given_sel_local.len() * 2,
                    );
                    #[cfg(not(feature = "parent-guidance"))]
                    let reject_self = false;
                    #[cfg(not(feature = "parent-guidance"))]
                    let _self_sample: Option<usize> = None;
                    if reject_self {
                        state.stats.parent_guidance_pruned += 1;
                    } else {
                        let sp = superposition::superpose_selected_id_until(
                            &given,
                            &given,
                            &mut state.term_bank,
                            &ordering,
                            &mut state.id_gen,
                            Some(&given_sel_local),
                            &state.comm_symbols,
                            &state.assoc_symbols,
                            state.search_deadline,
                        );
                        #[cfg(feature = "parent-guidance")]
                        state.record_parent_pair_outcome(self_sample, !sp.is_empty());
                        new_clauses.extend(sp.into_iter().map(|mut clause| {
                            mark_ac_superposition(&mut clause, &state.ac_axiom_ids);
                            clause
                        }));
                        if crate::lpo_budget_expired() {
                            return SearchResult::Timeout;
                        }
                    }
                }
            }

            // (2) Processed clause as equation source, given as target
            {
                let mut candidate_sources = Vec::new();
                let mut seen_ids = HashSet::default();
                for &lit_idx in &given_sel {
                    if let Some(lit) = given.literals.get(lit_idx) {
                        match &lit.atom {
                            IdAtom::Pred(_, args) => {
                                for &arg in args {
                                    for u in state.term_bank.non_variable_subterms(arg) {
                                        let __st = std::time::Instant::now();
                                        let __srcs = state
                                            .processed
                                            .superposition_source_ids(u, &state.term_bank);
                                        if trace_progress
                                            && __st.elapsed()
                                                > std::time::Duration::from_millis(200)
                                        {
                                            eprintln!(
                                                "[PROGRESS] iter={} slow_source_query n={} took={:?} terms={}",
                                                iteration,
                                                __srcs.len(),
                                                __st.elapsed(),
                                                state.term_bank.len()
                                            );
                                        }
                                        for src in __srcs {
                                            if seen_ids.insert(src) {
                                                candidate_sources.push(src);
                                            }
                                        }
                                    }
                                }
                            }
                            IdAtom::Eq(l, r) => {
                                for &side in &[l, r] {
                                    for u in state.term_bank.non_variable_subterms(*side) {
                                        let __st = std::time::Instant::now();
                                        let __srcs = state
                                            .processed
                                            .superposition_source_ids(u, &state.term_bank);
                                        if trace_progress
                                            && __st.elapsed()
                                                > std::time::Duration::from_millis(200)
                                        {
                                            eprintln!(
                                                "[PROGRESS] iter={} slow_source_query n={} took={:?} terms={}",
                                                iteration,
                                                __srcs.len(),
                                                __st.elapsed(),
                                                state.term_bank.len()
                                            );
                                        }
                                        for src in __srcs {
                                            if seen_ids.insert(src) {
                                                candidate_sources.push(src);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                candidate_sources.sort_unstable();

                for id in candidate_sources {
                    let Some(active) = state.processed.get(id) else {
                        continue;
                    };
                    assert_indexed_clause_matches_store(state, active, "given-as-target-source");
                    if sos_depth < u32::MAX
                        && given.distance >= sos_depth
                        && active.distance >= sos_depth
                    {
                        continue;
                    }
                    // Parent guidance mutates `state`; own the active clause
                    // before sampling so the processed-store borrow is released.
                    // Without the feature, keep this hot path zero-copy.
                    #[cfg(feature = "parent-guidance")]
                    let active_owned = active.clone();
                    #[cfg(feature = "parent-guidance")]
                    let active = &active_owned;
                    #[cfg(feature = "parent-guidance")]
                    let (reject, parent_sample) = state.reject_parent_pair(
                        &given,
                        active,
                        mrs_core::ml::parent_guidance::InferenceKind::GivenAsTarget,
                        given_sel.len() + active.literals.len(),
                    );
                    #[cfg(not(feature = "parent-guidance"))]
                    let reject = false;
                    if reject {
                        state.stats.parent_guidance_pruned += 1;
                        continue;
                    }
                    if crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                    let sp = superposition::superpose_selected_id_until(
                        active,
                        &given,
                        &mut state.term_bank,
                        &ordering,
                        &mut state.id_gen,
                        Some(&given_sel),
                        &state.comm_symbols,
                        &state.assoc_symbols,
                        state.search_deadline,
                    );
                    #[cfg(feature = "parent-guidance")]
                    state.record_parent_pair_outcome(parent_sample, !sp.is_empty());
                    new_clauses.extend(sp.into_iter().map(|mut clause| {
                        mark_ac_superposition(&mut clause, &state.ac_axiom_ids);
                        clause
                    }));
                    if start.elapsed() >= config.time_limit || crate::lpo_budget_expired() {
                        return SearchResult::Timeout;
                    }
                }
            }
        }

        // Unary inferences: Factoring, Equality Resolution, and Equality Factoring
        // are crucial simplification rules. They are always applied unconditionally,
        // even under SOS, to preserve the refutational completeness of the calculus.
        if start.elapsed() >= config.time_limit {
            return SearchResult::Timeout;
        }
        new_clauses.extend(factoring::factor_id_until(
            &given,
            &mut state.term_bank,
            &mut state.id_gen,
            state.search_deadline,
        ));
        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
            return SearchResult::Timeout;
        }
        new_clauses.extend(equality::equality_resolve_id_until(
            &given,
            &mut state.term_bank,
            &mut state.id_gen,
            state.search_deadline,
        ));
        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
            return SearchResult::Timeout;
        }
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }
        new_clauses.extend(equality::equality_factor_id_until(
            &given,
            &mut state.term_bank,
            &ordering,
            &mut state.id_gen,
            state.search_deadline,
        ));
        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
            return SearchResult::Timeout;
        }
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        // Backward subsumption: remove processed clauses subsumed by the given
        let mut to_remove_from_processed = Vec::new();
        // Backward subsumption and SR share one match set for wide targets.
        // Narrow targets retain the legacy two-stage checks below.
        let mut backward_sr_simplified = Vec::new();
        {
            let subsumption_candidates = state.processed.subsumed_candidate_ids(&given_fv);
            let sr_candidates = if sr_width_ok(given.literals.len()) {
                state
                    .processed
                    .backward_subsumption_resolution_candidates_for(&given, &given_fv)
            } else {
                Vec::new()
            };
            let mut candidates = subsumption_candidates.clone();
            candidates.extend(sr_candidates.iter().copied());
            candidates.sort_unstable();
            candidates.dedup();

            for candidate_id in candidates {
                if start.elapsed() >= config.time_limit {
                    return SearchResult::Timeout;
                }
                let Some(p) = state.processed.get(candidate_id) else {
                    continue;
                };
                let is_subsumption_candidate =
                    subsumption_candidates.binary_search(&candidate_id).is_ok();
                let is_sr_candidate = sr_candidates.binary_search(&candidate_id).is_ok();
                let sat_wide_target = sat_simplification_enabled
                    && p.literals.len() > config.max_subsumption_resolution_literals.unwrap_or(20)
                    && p.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH
                    && given.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH;

                if sat_wide_target && given.avatar_is_subset_of(p) {
                    let result = try_sat_simplification_pair(
                        &given,
                        p,
                        &mut state.term_bank,
                        state.search_deadline,
                        state.stop_flag.as_deref(),
                        &mut state.stats,
                    );
                    match result {
                        crate::sat_subsumption::SatSimplificationOutcome::Subsumed => {
                            to_remove_from_processed.push(candidate_id);
                        }
                        crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution(
                            removed_idx,
                        ) => {
                            let target_proof_id =
                                p.proof_id.unwrap_or(mrs_core::witness::ProofNodeId(p.id.0));
                            let subsumer_proof_id = given
                                .proof_id
                                .unwrap_or(mrs_core::witness::ProofNodeId(given.id.0));
                            let mut new_lits = p.literals.clone();
                            new_lits.remove(removed_idx);
                            let mut simplified = IdClause::new_avatar(
                                state.id_gen.next(),
                                new_lits,
                                ClauseSource::Inference {
                                    rule: "subsumption_resolution",
                                    parents: vec![p.id, given.id].into(),
                                },
                                p.avatar.clone(),
                            );
                            simplified.witness =
                                Some(mrs_core::witness::ProofWitness::SubsumptionResolution {
                                    target: target_proof_id,
                                    subsumer: subsumer_proof_id,
                                    deleted_lit_idx: removed_idx,
                                });
                            backward_sr_simplified.push((p.id, simplified));
                        }
                        _ => {}
                    }
                    continue;
                }

                let subsumed = is_subsumption_candidate
                    && given.avatar_is_subset_of(p)
                    && subsumption::subsumes_id_until(
                        &given,
                        p,
                        &mut state.term_bank,
                        state.search_deadline,
                    );
                if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                    return SearchResult::Timeout;
                }
                if subsumed {
                    to_remove_from_processed.push(candidate_id);
                    continue;
                }

                // Here `p` is the target being simplified. SR's width guard
                // applies to that target, not to the active `given` clause.
                if !is_sr_candidate || !sr_width_ok(p.literals.len()) {
                    continue;
                }
                if given.avatar_is_subset_of(p)
                    && let Some(removed_idx) = subsumption::subsumption_resolution_id_until(
                        &given,
                        p,
                        &mut state.term_bank,
                        state.search_deadline,
                    )
                {
                    let target_proof_id =
                        p.proof_id.unwrap_or(mrs_core::witness::ProofNodeId(p.id.0));
                    let subsumer_proof_id = given
                        .proof_id
                        .unwrap_or(mrs_core::witness::ProofNodeId(given.id.0));
                    let mut new_lits = p.literals.clone();
                    new_lits.remove(removed_idx);
                    let mut simplified = IdClause::new_avatar(
                        state.id_gen.next(),
                        new_lits,
                        ClauseSource::Inference {
                            rule: "subsumption_resolution",
                            parents: vec![p.id, given.id].into(),
                        },
                        p.avatar.clone(),
                    );
                    simplified.witness =
                        Some(mrs_core::witness::ProofWitness::SubsumptionResolution {
                            target: target_proof_id,
                            subsumer: subsumer_proof_id,
                            deleted_lit_idx: removed_idx,
                        });
                    backward_sr_simplified.push((p.id, simplified));
                }
            }
        }

        for id in to_remove_from_processed {
            state.stats.backward_deleted += 1;
            state.processed.remove(id, &state.term_bank);
            state.unprocessed.remove(id);
            state.dormant_processed.remove(&id);
            state.dormant_unprocessed.remove(&id);
        }

        for (old_id, simplified) in backward_sr_simplified {
            state.stats.backward_deleted += 1;
            state.processed.remove(old_id, &state.term_bank);
            state.unprocessed.remove(old_id);
            state.dormant_processed.remove(&old_id);
            state.dormant_unprocessed.remove(&old_id);

            state.register_clause(&simplified);
            if simplified.is_empty() {
                if simplified.avatar.is_empty() || !config.use_avatar {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] return site 4b (backward SR empty) called with id = {}",
                            simplified.id.0
                        );
                    }
                    return SearchResult::Refutation(simplified.id, String::new());
                }
                let avatar = simplified.avatar.clone();
                let cid = simplified.id;
                if matches!(
                    avatar_refute_branch(state, cid, &avatar, &ordering),
                    AvatarBranchResult::Unsat
                ) {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] return site 4c (backward SR avatar refutation) called with id = {}",
                            cid.0
                        );
                    }
                    return SearchResult::Refutation(cid, String::new());
                }
            } else {
                #[cfg(feature = "ml-guidance")]
                let score = state.get_ml_score(&simplified);
                #[cfg(not(feature = "ml-guidance"))]
                let score = None;
                let w = state.compute_weight(&simplified);
                state.push_unprocessed(&simplified, w, score);
            }
        }

        // Add given to processed set (indexed)
        state.register_clause(&given.clone());
        state.processed.insert(given.clone(), &state.term_bank);
        state.stats.processed += 1;

        publish_shared_chain_counted(state, &given, iteration, config.shared_pool_poll_interval);

        // Ordering comparisons in this worker may have exhausted their per-call
        // LPO budget while maintaining the demodulation index. Stop before those
        // partial results can be consumed by later inference steps.
        if crate::lpo_budget_expired() {
            return SearchResult::Timeout;
        }

        if is_unit_positive_equality_id(&given)
            && let IdAtom::Eq(l, r) = &given.literals[0].atom
        {
            use mrs_calculus::ordering::TermComparison;
            if ordering.compare_id(*l, *r, &state.term_bank) == TermComparison::Greater {
                state
                    .demod_index
                    .insert(*l, &state.term_bank, (*l, *r, given.id));
                state.demod_memo.invalidate(*l, &state.term_bank);
            } else if ordering.compare_id(*r, *l, &state.term_bank) == TermComparison::Greater {
                state
                    .demod_index
                    .insert(*r, &state.term_bank, (*r, *l, given.id));
                state.demod_memo.invalidate(*r, &state.term_bank);
            }
        }

        // Backward demodulation: if given is a unit positive equality,
        // rewrite processed clauses using it in-place. Iterate until fixpoint.
        if is_unit_positive_equality_id(&given) {
            let mut new_units: Vec<IdClause> = vec![given.clone()];
            let mut backward_demod_empty: Vec<IdClause> = Vec::new();

            loop {
                if new_units.is_empty() {
                    break;
                }

                if start.elapsed() >= config.time_limit {
                    return SearchResult::Timeout;
                }

                let mut temp_demod_index: mrs_index::stree::STreeId<(
                    TermId,
                    TermId,
                    mrs_core::clause::ClauseId,
                )> = mrs_index::stree::STreeId::new();
                for u in &new_units {
                    if start.elapsed() >= config.time_limit {
                        return SearchResult::Timeout;
                    }
                    if let IdAtom::Eq(l, r) = &u.literals[0].atom {
                        use mrs_calculus::ordering::TermComparison;
                        if ordering.compare_id(*l, *r, &state.term_bank) == TermComparison::Greater
                        {
                            temp_demod_index.insert(*l, &state.term_bank, (*l, *r, u.id));
                        } else if ordering.compare_id(*r, *l, &state.term_bank)
                            == TermComparison::Greater
                        {
                            temp_demod_index.insert(*r, &state.term_bank, (*r, *l, u.id));
                        }
                    }
                }

                let mut candidate_ids: HashSet<ClauseId> = HashSet::default();
                for u in &new_units {
                    if let IdAtom::Eq(l, r) = &u.literals[0].atom {
                        use mrs_calculus::ordering::TermComparison;
                        let from = if ordering.compare_id(*l, *r, &state.term_bank)
                            == TermComparison::Greater
                        {
                            *l
                        } else if ordering.compare_id(*r, *l, &state.term_bank)
                            == TermComparison::Greater
                        {
                            *r
                        } else {
                            continue;
                        };
                        for target in state
                            .processed
                            .superposition_target_ids(from, &state.term_bank)
                        {
                            if start.elapsed() >= config.time_limit {
                                return SearchResult::Timeout;
                            }
                            if target != u.id {
                                candidate_ids.insert(target);
                            }
                        }
                    }
                }

                let mut created_units = Vec::new();

                let mut candidate_ids = candidate_ids.into_iter().collect::<Vec<_>>();
                candidate_ids.sort_unstable();
                for cid in candidate_ids {
                    if start.elapsed() >= config.time_limit {
                        return SearchResult::Timeout;
                    }
                    let simplified = {
                        let Some(proc) = state.processed.get(cid) else {
                            continue;
                        };
                        if new_units.iter().any(|u| u.id == cid) {
                            continue;
                        }

                        // No memo: `temp_demod_index` is a different index from the
                        // one `state.demod_memo` was populated against.
                        demodulation::demodulate_id_until(
                            proc,
                            &mut state.term_bank,
                            &temp_demod_index,
                            &state.clause_store,
                            &mut state.id_gen,
                            &ac_syms,
                            None,
                            state.search_deadline,
                        )
                    };
                    if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                        return SearchResult::Timeout;
                    }
                    if let Some(simplified) = simplified {
                        let proc = state.processed.get(cid).cloned().unwrap();
                        state.register_clause(&proc);

                        // Chain further rewriting using existing active unit equalities in demod_index
                        let simplified = if let Some(further) = demodulation::demodulate_id_until(
                            &simplified,
                            &mut state.term_bank,
                            &state.demod_index,
                            &state.clause_store,
                            &mut state.id_gen,
                            &ac_syms,
                            Some(&mut state.demod_memo),
                            state.search_deadline,
                        ) {
                            if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                                return SearchResult::Timeout;
                            }
                            state.register_clause(&simplified);
                            further
                        } else {
                            if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                                return SearchResult::Timeout;
                            }
                            simplified
                        };

                        // Remove old clause from processed and demod_index
                        state.processed.remove(proc.id, &state.term_bank);
                        state.stats.backward_deleted += 1;
                        state.dormant_processed.remove(&proc.id);
                        state.dormant_unprocessed.remove(&proc.id);

                        if is_unit_positive_equality_id(&proc)
                            && let IdAtom::Eq(l, r) = &proc.literals[0].atom
                        {
                            use mrs_calculus::ordering::TermComparison;
                            if ordering.compare_id(*l, *r, &state.term_bank)
                                == TermComparison::Greater
                            {
                                state
                                    .demod_index
                                    .remove(*l, &state.term_bank, &(*l, *r, proc.id));
                                state.demod_memo.invalidate(*l, &state.term_bank);
                            } else if ordering.compare_id(*r, *l, &state.term_bank)
                                == TermComparison::Greater
                            {
                                state
                                    .demod_index
                                    .remove(*r, &state.term_bank, &(*r, *l, proc.id));
                                state.demod_memo.invalidate(*r, &state.term_bank);
                            }
                        }

                        if simplified.is_empty() {
                            state.register_clause(&simplified.clone());
                            backward_demod_empty.push(simplified);
                            continue;
                        }
                        if is_trivial_contradiction_id(&simplified) {
                            let mut empty = IdClause::new_avatar(
                                state.id_gen.next(),
                                vec![],
                                ClauseSource::Inference {
                                    rule: "equality_resolution",
                                    parents: vec![simplified.id].into(),
                                },
                                simplified.avatar.clone(),
                            );
                            empty.witness =
                                Some(mrs_core::witness::ProofWitness::EqualityResolution {
                                    parent: simplified
                                        .proof_id
                                        .unwrap_or(mrs_core::witness::ProofNodeId(simplified.id.0)),
                                    lit_idx: 0,
                                    unifier: None,
                                });
                            state.register_clause(&simplified);
                            state.register_clause(&empty.clone());
                            backward_demod_empty.push(empty);
                            continue;
                        }
                        if !simplified.is_tautology() {
                            if is_unit_positive_equality_id(&simplified) {
                                if let IdAtom::Eq(l, r) = &simplified.literals[0].atom {
                                    use mrs_calculus::ordering::TermComparison;
                                    if ordering.compare_id(*l, *r, &state.term_bank)
                                        == TermComparison::Greater
                                    {
                                        state.demod_index.insert(
                                            *l,
                                            &state.term_bank,
                                            (*l, *r, simplified.id),
                                        );
                                        state.demod_memo.invalidate(*l, &state.term_bank);
                                    } else if ordering.compare_id(*r, *l, &state.term_bank)
                                        == TermComparison::Greater
                                    {
                                        state.demod_index.insert(
                                            *r,
                                            &state.term_bank,
                                            (*r, *l, simplified.id),
                                        );
                                        state.demod_memo.invalidate(*r, &state.term_bank);
                                    }
                                }
                                created_units.push(simplified.clone());
                            }
                            state.register_clause(&simplified.clone());
                            state.processed.insert(simplified.clone(), &state.term_bank);
                            publish_shared_chain_counted(
                                state,
                                &simplified,
                                iteration,
                                config.shared_pool_poll_interval,
                            );
                        }
                    }
                }
                new_units = created_units;
            }

            for empty in backward_demod_empty {
                if empty.avatar.is_empty() || !config.use_avatar {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] return site 6 (line 1125) called with id = {}",
                            empty.id.0
                        );
                    }
                    return SearchResult::Refutation(empty.id, String::new());
                }
                let avatar = empty.avatar.clone();
                let id = empty.id;
                if matches!(
                    avatar_refute_branch(state, id, &avatar, &ordering),
                    AvatarBranchResult::Unsat
                ) {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] return site 7 (line 1131) called with id = {}",
                            id.0
                        );
                    }
                    return SearchResult::Refutation(id, String::new());
                }
            }
        }

        // A set-of-support restriction that has produced nothing for a long
        // stretch is not a restriction, it is a block. The degenerate case is
        // a goal clause that shares no unifiable atom with the axiom side: the
        // only productive inference is between two axiom-side clauses, which
        // the gate forbids, so the search consumes its input and gives up. On
        // the LCL "theoremhood" encodings that costs two whole FNE portfolio
        // workers (s10, s13) their entire budget for zero clauses. Give the
        // search its full inference power once the restriction has demonstrably
        // stalled.
        if sos_depth < u32::MAX {
            if new_clauses.is_empty() {
                starved_iterations = starved_iterations.saturating_add(1);
                if starved_iterations >= SOS_STALL_LIMIT {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] set-of-support produced nothing for {SOS_STALL_LIMIT} \
                             iterations; dropping the restriction"
                        );
                    }
                    sos_depth = u32::MAX;
                }
            } else {
                starved_iterations = 0;
            }
        }

        // Split new inferences into AVATAR components
        let trace_avatar = std::env::var("TRACE_AVATAR").is_ok();
        let mut final_new_clauses = Vec::new();
        let mut model_violated = false;
        for clause in new_clauses {
            if config.use_avatar {
                if let Some(splits) = state.avatar.split_clause_id(
                    &clause,
                    &mut state.id_gen,
                    &state.term_bank,
                    &mut state.clause_store,
                    std::sync::Arc::make_mut(&mut state.symbols),
                ) {
                    if trace_avatar {
                        eprintln!(
                            "[AVATAR] split clause {} ({} lits, avatar={:?}) -> {} components",
                            clause.id.0,
                            clause.literals.len(),
                            clause.avatar,
                            splits.len()
                        );
                        for s in &splits {
                            eprintln!(
                                "  component {} ({} lits, avatar={:?})",
                                s.id.0,
                                s.literals.len(),
                                s.avatar
                            );
                        }
                    }
                    let mut violated = clause
                        .avatar
                        .iter()
                        .all(|&a| state.avatar.current_model.contains(&a));
                    if violated {
                        violated = splits.iter().all(|s| {
                            !state
                                .avatar
                                .current_model
                                .contains(s.avatar.last().unwrap())
                        });
                    }
                    if violated {
                        model_violated = true;
                    }

                    for split in splits {
                        state.register_clause(&split.clone());
                        final_new_clauses.push(split);
                    }
                } else {
                    final_new_clauses.push(clause);
                }
            } else {
                final_new_clauses.push(clause);
            }
        }

        if config.use_avatar && model_violated {
            let past_deadline = state.search_deadline.is_some_and(|d| Instant::now() >= d);
            if !past_deadline {
                if trace_avatar {
                    eprintln!(
                        "[AVATAR] model_violated: re-querying SAT solver (given={})",
                        given.id.0
                    );
                }
                match solve_avatar_with_budget(state) {
                    mrs_cadical::SolveResult::Sat => {
                        update_model(state);
                        sync_active_dormant(state, &ordering);
                        if crate::lpo_budget_expired() {
                            return SearchResult::Timeout;
                        }
                    }
                    mrs_cadical::SolveResult::Unsat => {
                        if trace_avatar {
                            eprintln!(
                                "[AVATAR] model_violated path: SAT UNSAT → Refutation(given={})",
                                given.id.0
                            );
                        }
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!("[TRACE] return site 8 (line 1217) called with id = 0");
                        }
                        return SearchResult::Refutation(
                            mrs_core::clause::ClauseId(0),
                            String::new(),
                        );
                    }
                    mrs_cadical::SolveResult::Unknown => return SearchResult::Timeout,
                }
            }
        }

        if trace_progress {
            eprintln!(
                "[PROGRESS] iter={} generated={} t={:?}",
                iteration,
                final_new_clauses.len(),
                start.elapsed()
            );
        }

        for (new_index, mut clause) in final_new_clauses.into_iter().enumerate() {
            // The simplification pipeline below is a sequence of unbounded-cost
            // stages (subsumption resolution, demodulation, condensation). A
            // single given clause can produce many new clauses, so the deadline
            // is enforced per new clause as well as per given clause.
            if start.elapsed() >= config.time_limit {
                return SearchResult::Timeout;
            }
            let new_started = std::time::Instant::now();
            // Propagate goal-distance from parent clauses so that GoalDirected
            // and SOS strategies can reward descendants of the negated conjecture.
            // distance = min(parent distances) + 1; defaults to 1000 if no parent
            // has been tracked yet (e.g. AVATAR introduction steps).
            if let ClauseSource::Inference { parents, .. } = &clause.source {
                let min_parent_dist = parents
                    .iter()
                    .filter_map(|id| state.clause_store.get(id))
                    .map(|p| p.distance)
                    .min()
                    .unwrap_or(1000);
                clause.distance = min_parent_dist.saturating_add(1);
            }

            clause.deduplicate();

            if clause.is_empty() {
                state.register_clause(&clause.clone());

                if clause.avatar.is_empty() || !config.use_avatar {
                    if std::env::var("TRACE_SEARCH").is_ok() {
                        eprintln!(
                            "[TRACE] return site 9 (line 1243) called with id = {}",
                            clause.id.0
                        );
                    }
                    return SearchResult::Refutation(clause.id, String::new());
                } else {
                    let avatar = clause.avatar.clone();
                    let id = clause.id;
                    if trace_avatar {
                        eprintln!(
                            "[AVATAR] empty clause {} (avatar={:?}): calling avatar_refute_branch",
                            id.0, avatar
                        );
                    }
                    if matches!(
                        avatar_refute_branch(state, id, &avatar, &ordering),
                        AvatarBranchResult::Unsat
                    ) {
                        if trace_avatar {
                            eprintln!(
                                "[AVATAR] avatar_refute_branch returned false → SAT UNSAT → Refutation({})",
                                id.0
                            );
                        }
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 10 (line 1260) called with id = {}",
                                id.0
                            );
                        }
                        return SearchResult::Refutation(id, String::new());
                    }
                    continue;
                }
            }

            if !clause.is_tautology() {
                let stage_mark = std::time::Instant::now();
                // Forward demodulation on new clauses
                let demodulated = demodulation::demodulate_id_until(
                    &clause,
                    &mut state.term_bank,
                    &state.demod_index,
                    &state.clause_store,
                    &mut state.id_gen,
                    &ac_syms,
                    Some(&mut state.demod_memo),
                    state.search_deadline,
                );
                if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                    return SearchResult::Timeout;
                }
                if crate::lpo_budget_expired() {
                    return SearchResult::Timeout;
                }
                let clause = if let Some(simplified) = demodulated {
                    state.register_clause(&clause);
                    simplified
                } else {
                    clause
                };

                if clause.is_empty() {
                    state.register_clause(&clause.clone());
                    if clause.avatar.is_empty() || !config.use_avatar {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 11 (line 1293) called with id = {}",
                                clause.id.0
                            );
                        }
                        return SearchResult::Refutation(clause.id, String::new());
                    }
                    let avatar = clause.avatar.clone();
                    let id = clause.id;
                    if matches!(
                        avatar_refute_branch(state, id, &avatar, &ordering),
                        AvatarBranchResult::Unsat
                    ) {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 12 (line 1298) called with id = {}",
                                id.0
                            );
                        }
                        return SearchResult::Refutation(id, String::new());
                    }
                    continue;
                }

                if is_trivial_contradiction_id(&clause) {
                    let empty = IdClause::new_avatar(
                        state.id_gen.next(),
                        vec![],
                        ClauseSource::Inference {
                            rule: "equality_resolution",
                            parents: vec![clause.id].into(),
                        },
                        clause.avatar.clone(),
                    );
                    state.register_clause(&clause.clone());
                    state.register_clause(&empty.clone());
                    if empty.avatar.is_empty() || !config.use_avatar {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 13 (line 1316) called with id = {}",
                                empty.id.0
                            );
                        }
                        return SearchResult::Refutation(empty.id, String::new());
                    }
                    let avatar = empty.avatar.clone();
                    let id = empty.id;
                    if matches!(
                        avatar_refute_branch(state, id, &avatar, &ordering),
                        AvatarBranchResult::Unsat
                    ) {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 14 (line 1321) called with id = {}",
                                id.0
                            );
                        }
                        return SearchResult::Refutation(id, String::new());
                    }
                    continue;
                }

                if clause.is_tautology() {
                    continue;
                }

                // Preserve the pre-normalized inference in the proof store;
                // AC normalization is an operational search representation.
                state.register_clause(&clause);
                let clause = state.ac_normalize_for_search(clause, &ac_normalize_syms);

                trace_stage(trace_progress, iteration, new_index, "demod", &stage_mark);
                let stage_mark = std::time::Instant::now();
                // Destructive Equality Resolution (DER)
                let clause = if let Some((simplified, steps)) =
                    crate::der::destructive_equality_resolution_id(
                        &clause,
                        &mut state.term_bank,
                        &mut state.id_gen,
                    ) {
                    state.register_clause(&clause);
                    for s in &steps {
                        state.register_clause(s);
                    }
                    state.register_clause(&simplified);
                    if simplified.is_empty() {
                        if simplified.avatar.is_empty() || !config.use_avatar {
                            if std::env::var("TRACE_SEARCH").is_ok() {
                                eprintln!(
                                    "[TRACE] return site 10 (line DER) called with id = {}",
                                    simplified.id.0
                                );
                            }
                            return SearchResult::Refutation(simplified.id, String::new());
                        }
                        let avatar = simplified.avatar.clone();
                        let id = simplified.id;
                        if matches!(
                            avatar_refute_branch(state, id, &avatar, &ordering),
                            AvatarBranchResult::Unsat
                        ) {
                            if std::env::var("TRACE_SEARCH").is_ok() {
                                eprintln!(
                                    "[TRACE] return site 11 (line DER) called with id = {}",
                                    id.0
                                );
                            }
                            return SearchResult::Refutation(id, String::new());
                        }
                        continue;
                    }
                    simplified
                } else {
                    clause
                };

                if clause.is_tautology() {
                    continue;
                }

                trace_stage(trace_progress, iteration, new_index, "der", &stage_mark);
                let stage_mark = std::time::Instant::now();
                // Condensation
                let condensed = if condense_allowed(clause.literals.len()) {
                    subsumption::condense_id_until(
                        &clause,
                        &mut state.term_bank,
                        &mut state.id_gen,
                        state.search_deadline,
                    )
                } else {
                    None
                };
                if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                    return SearchResult::Timeout;
                }
                let clause = if let Some(condensed) = condensed {
                    state.register_clause(&clause);
                    condensed
                } else {
                    clause
                };

                // Max term weight filter
                if let Some(max_w) = config.max_term_weight
                    && weight::clause_weight_exceeds_id(
                        &clause,
                        max_w,
                        &state.term_bank,
                        &sym_config,
                    )
                {
                    state.stats.weight_discarded += 1;
                    continue;
                }

                trace_stage(
                    trace_progress,
                    iteration,
                    new_index,
                    "condense",
                    &stage_mark,
                );
                let stage_mark = std::time::Instant::now();
                // Forward subsumption and SR simplify a clause using processed clauses
                // Register the pre-simplification clause before creating a
                // destructive child. The child cites this clause as its
                // primary parent, and proof extraction must be able to walk
                // that edge even when the clause never enters the passive
                // queue unchanged.
                state.register_clause(&clause);
                let mut clause_fv = FeatureVector::from_id_clause(&clause, &state.term_bank);
                let mut clause = clause;
                let sat_width_threshold = config.max_subsumption_resolution_literals.unwrap_or(20);
                let skip_generated_sr = config.skip_generated_subsumption_resolution;
                // See the given-clause forward-SR loop for why the candidate
                // list is built once and the feature-vector test re-applied per
                // removal instead of the list being rebuilt.
                let mut sr_candidates = if !skip_generated_sr && sr_width_ok(clause.literals.len())
                {
                    state
                        .processed
                        .subsumption_resolution_candidates_for(&clause, &clause_fv)
                } else {
                    Vec::new()
                };
                let initial_sat_pair = !skip_generated_sr
                    && sat_simplification_enabled
                    && clause.literals.len() > sat_width_threshold
                    && clause.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH;
                if initial_sat_pair {
                    sr_candidates.extend(state.processed.subsumption_candidate_ids(&clause_fv));
                    sr_candidates.sort_unstable();
                    sr_candidates.dedup();
                }
                let mut clause_subsumed = false;
                loop {
                    // One pass over the subsumption-resolution candidates can be
                    // expensive on wide clauses with a weakly selective feature
                    // vector, and the loop repeats once per literal removed. Check
                    // the deadline per pass so a single clause cannot run away.
                    if start.elapsed() >= config.time_limit {
                        return SearchResult::Timeout;
                    }
                    let mut changed = false;
                    for candidate_id in &sr_candidates {
                        if start.elapsed() >= config.time_limit {
                            return SearchResult::Timeout;
                        }
                        if !state
                            .processed
                            .feature_vector(*candidate_id)
                            .is_some_and(|fv| fv.can_subsumption_resolve(&clause_fv))
                        {
                            continue;
                        }
                        let Some(p) = state.processed.get(*candidate_id) else {
                            continue;
                        };
                        let pair_result = if p.avatar_is_subset_of(&clause) {
                            if sat_simplification_enabled
                                && clause.literals.len() > sat_width_threshold
                                && clause.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH
                            {
                                try_sat_simplification_pair(
                                    p,
                                    &clause,
                                    &mut state.term_bank,
                                    state.search_deadline,
                                    state.stop_flag.as_deref(),
                                    &mut state.stats,
                                )
                            } else {
                                subsumption::subsumption_resolution_id_until(
                                    p,
                                    &clause,
                                    &mut state.term_bank,
                                    state.search_deadline,
                                )
                                .map(crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution)
                                .unwrap_or(crate::sat_subsumption::SatSimplificationOutcome::NoSimplification)
                            }
                        } else {
                            crate::sat_subsumption::SatSimplificationOutcome::NoSimplification
                        };
                        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                            return SearchResult::Timeout;
                        }
                        if pair_result == crate::sat_subsumption::SatSimplificationOutcome::Subsumed
                        {
                            clause_subsumed = true;
                            break;
                        }
                        if let crate::sat_subsumption::SatSimplificationOutcome::SubsumptionResolution(
                            removed_idx,
                        ) = pair_result
                        {
                            let parent = p.id;
                            let target_proof_id = clause
                                .proof_id
                                .unwrap_or(mrs_core::witness::ProofNodeId(clause.id.0));
                            let subsumer_proof_id =
                                p.proof_id.unwrap_or(mrs_core::witness::ProofNodeId(p.id.0));
                            let mut new_lits = clause.literals.clone();
                            new_lits.remove(removed_idx);
                            clause = IdClause::new_avatar(
                                state.id_gen.next(),
                                new_lits,
                                ClauseSource::Inference {
                                    rule: "subsumption_resolution",
                                    parents: vec![clause.id, parent].into(),
                                },
                                clause.avatar.clone(),
                            );
                            clause.witness =
                                Some(mrs_core::witness::ProofWitness::SubsumptionResolution {
                                    target: target_proof_id,
                                    subsumer: subsumer_proof_id,
                                    deleted_lit_idx: removed_idx,
                                });
                            state.register_clause(&clause);
                            clause_fv = FeatureVector::from_id_clause(&clause, &state.term_bank);
                            changed = true;
                            break;
                        }
                    }
                    if !changed || clause.is_empty() {
                        break;
                    }
                }
                if clause_subsumed {
                    state.stats.forward_subsumed += 1;
                    continue;
                }

                trace_stage(trace_progress, iteration, new_index, "fwd_sr", &stage_mark);
                if clause.is_empty() {
                    if clause.avatar.is_empty() || !config.use_avatar {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 12 (forward SR empty) called with id = {}",
                                clause.id.0
                            );
                        }
                        return SearchResult::Refutation(clause.id, String::new());
                    }
                    let avatar = clause.avatar.clone();
                    let id = clause.id;
                    if matches!(
                        avatar_refute_branch(state, id, &avatar, &ordering),
                        AvatarBranchResult::Unsat
                    ) {
                        if std::env::var("TRACE_SEARCH").is_ok() {
                            eprintln!(
                                "[TRACE] return site 13 (forward SR avatar refutation) called with id = {}",
                                id.0
                            );
                        }
                        return SearchResult::Refutation(id, String::new());
                    }
                    continue;
                }

                // The wide SAT path checked ordinary subsumption together with
                // SR. Keep the legacy check for narrow targets and any width
                // outside the SAT ceiling.
                let combined_wide_subsumption_checked = sat_simplification_enabled
                    && clause.literals.len() > sat_width_threshold
                    && clause.literals.len() <= crate::sat_subsumption::MAX_SAT_SR_WIDTH;
                if !combined_wide_subsumption_checked {
                    let candidates = state.processed.subsumption_candidate_ids(&clause_fv);
                    let mut subsumed = false;
                    for id in &candidates {
                        if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                            return SearchResult::Timeout;
                        }
                        if state.processed.get(*id).is_some_and(|p| {
                            p.avatar_is_subset_of(&clause)
                                && subsumption::subsumes_id_until(
                                    p,
                                    &clause,
                                    &mut state.term_bank,
                                    state.search_deadline,
                                )
                        }) {
                            subsumed = true;
                            break;
                        }
                    }
                    if state.search_deadline.is_some_and(|d| Instant::now() >= d) {
                        return SearchResult::Timeout;
                    }
                    if subsumed {
                        state.stats.forward_subsumed += 1;
                        continue;
                    }
                }

                state.register_clause(&clause.clone());
                #[cfg(feature = "ml-guidance")]
                let score = state.get_ml_score(&clause);
                #[cfg(not(feature = "ml-guidance"))]
                let score = None;
                let w = state.compute_weight(&clause);
                state.push_unprocessed(&clause, w, score);
                state.stats.generated += 1;
                if trace_progress && new_started.elapsed() > std::time::Duration::from_millis(50) {
                    eprintln!(
                        "[PROGRESS] iter={} new#{} total={:?}",
                        iteration,
                        new_index,
                        new_started.elapsed()
                    );
                }
            }
        }

        iteration += 1;
        state.stats.iterations += 1;
    }

    // If LRS discarded any clauses, the passive queue may be empty because
    // LRS pruned proof-relevant clauses — not because no proof exists.
    // An empty queue after LRS activity is NOT a genuine saturation;
    // return GaveUp (incomplete) to prevent the portfolio stop-flag from
    // firing and producing a false CounterSatisfiable verdict.
    if crate::lpo_budget_expired() {
        return SearchResult::Timeout;
    }
    if state.stats.lrs_discarded > 0 {
        state.stats.incompleteness_reason = Some(crate::IncompletenessReason::LrsDiscarded(
            state.stats.lrs_discarded,
        ));
        return SearchResult::GaveUp;
    }

    #[cfg(feature = "parent-guidance")]
    let parent_guidance_pruned = state.stats.parent_guidance_pruned;
    #[cfg(not(feature = "parent-guidance"))]
    let parent_guidance_pruned = 0;
    if parent_guidance_pruned > 0 {
        state.stats.incompleteness_reason = Some(crate::IncompletenessReason::ParentGuidancePruned);
        return SearchResult::GaveUp;
    }
    // A spent LPO budget means some comparisons were abandoned rather than
    // decided, so completeness was never established even if every queue is
    // empty. Report a timeout, never a saturation result: the run stopped
    // early rather than exhausting the search space.
    if crate::lpo_budget_expired() {
        if std::env::var("TRACE_SEARCH").is_ok() {
            eprintln!("[TRACE] LPO step budget exhausted; search aborted before saturation");
        }
        return SearchResult::Timeout;
    }
    let audit = config.check_completeness(
        state.stats.weight_discarded,
        state.stats.lrs_discarded,
        false,
        parent_guidance_pruned,
    );
    if let Err(reason) = &audit {
        state.stats.incompleteness_reason = Some(reason.clone());
    }
    if std::env::var("TRACE_SEARCH").is_ok() {
        eprintln!(
            "[TRACE] ordinary given-clause saturation is not independently certified: audit={audit:?}"
        );
    }
    // The ordinary engine has not yet been proven complete with respect to
    // indexing, simplification, preprocessing, AC handling, and cancellation.
    // Only `certified.rs` may return positive saturation evidence.
    SearchResult::GaveUp
}

/// Logs a slow simplification stage when `TRACE_PROGRESS` is set.
fn trace_stage(
    enabled: bool,
    iteration: u64,
    new_index: usize,
    stage: &str,
    mark: &std::time::Instant,
) {
    if !enabled {
        return;
    }
    let elapsed = mark.elapsed();
    if elapsed > std::time::Duration::from_millis(50) {
        eprintln!(
            "[PROGRESS] iter={} new#{} stage={} took={:?}",
            iteration, new_index, stage, elapsed
        );
    }
}

/// Hash rendered logical content, not worker-local TermIds or hash-map order.
/// Length framing and fixed-width metadata make clause boundaries unambiguous.
fn record_trajectory(
    digest: &mut Sha256,
    clause: &IdClause,
    bank: &mrs_core::term_bank::TermBank,
    symbols: &mrs_core::SymbolTable,
) {
    digest.update(b"mrs-selection-v1");
    digest.update(clause.id.0.to_le_bytes());
    digest.update(clause.distance.to_le_bytes());
    digest.update((clause.avatar.len() as u64).to_le_bytes());
    for context in &clause.avatar {
        digest.update(context.to_le_bytes());
    }
    let legacy = bank.clause_to_legacy(clause);
    digest.update((legacy.literals.len() as u64).to_le_bytes());
    for literal in legacy.literals {
        let text = format!("{}", literal.display(symbols));
        digest.update((text.len() as u64).to_le_bytes());
        digest.update(text.as_bytes());
    }
}

/// Every AVATAR solve uses the worker's existing run deadline. No new SAT-local
/// clock may extend the search allowance.
fn solve_avatar_with_budget(state: &mut SearchState) -> mrs_cadical::SolveResult {
    if state
        .stop_flag
        .as_ref()
        .is_some_and(|flag| flag.load(Ordering::Relaxed))
    {
        return mrs_cadical::SolveResult::Unknown;
    }
    match state.search_deadline {
        Some(deadline) => {
            state
                .avatar
                .solver
                .solve_until_or_cancel_with_entry(deadline, state.stop_flag.as_deref())
                .0
        }
        None => state.avatar.solver.solve(),
    }
}

/// Returns true if a clause is a unit positive equality (used for demodulation).
fn is_unit_positive_equality_id(clause: &IdClause) -> bool {
    clause.len() == 1
        && clause.literals[0].positive
        && matches!(&clause.literals[0].atom, IdAtom::Eq(_, _))
}

/// Returns true if a clause is a trivial contradiction: a single negative equality
/// `s ≠ s` where both sides are the same `TermId` (structural equality via hash-consing).
fn is_trivial_contradiction_id(clause: &IdClause) -> bool {
    clause.len() == 1
        && !clause.literals[0].positive
        && matches!(&clause.literals[0].atom, IdAtom::Eq(l, r) if l == r)
}

#[cfg(test)]
#[path = "given_clause/tests.rs"]
mod tests;
