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
use mrs_calculus::literal_selection::{
    LiteralSelection, restrict_to_maximal_id, selected_literals_for_search, selected_literals_id,
    selected_literals_max_lcomplex_for_resolution_partner_id,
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

use crate::select::select;
use crate::state::SearchState;
use crate::weight;
use crate::{SearchConfig, SearchResult};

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

/// Builds a topologically-ordered ancestor chain for `head_id` (input
/// clauses first, `head_id` last), converting each clause to its portable
/// "legacy" representation for the cross-strategy shared pool.
///
/// Pushing the full chain (rather than just the head clause) lets a
/// receiving thread splice the entire justification into its own
/// `clause_store` with remapped IDs, so a shared clause never ends up in
/// the final extracted proof with an empty/unjustified parent list.
fn build_shared_chain(state: &SearchState, head_id: ClauseId) -> Vec<LegacyClause> {
    let ids = extract_proof_ids(head_id, &state.clause_store);
    let proof = ids
        .iter()
        .filter_map(|id| state.clause_store.get(id))
        .map(|clause| state.term_bank.clause_to_legacy(clause))
        .collect::<Vec<_>>();
    mrs_proof::elaborate::topological_sort(&proof).unwrap_or_default()
}

fn shared_chain_key(chain: &[LegacyClause], symbols: &mrs_core::SymbolTable) -> String {
    chain
        .iter()
        .map(|clause| format!("{}", clause.display(symbols)))
        .collect::<Vec<_>>()
        .join(" -> ")
}

fn remap_symbol(symbol: &mut SymbolId, mapping: &[SymbolId]) -> bool {
    let Some(mapped) = mapping.get(symbol.index() as usize) else {
        return false;
    };
    *symbol = *mapped;
    true
}

fn remap_term(term: &mut Term, mapping: &[SymbolId]) -> bool {
    match term {
        Term::Var(_) => true,
        Term::App(symbol, args) => {
            let mut valid = remap_symbol(symbol, mapping);
            for arg in args {
                valid &= remap_term(arg, mapping);
            }
            valid
        }
    }
}

fn remap_atom(atom: &mut Atom, mapping: &[SymbolId]) -> bool {
    match atom {
        Atom::Pred(symbol, args) => {
            let mut valid = remap_symbol(symbol, mapping);
            for arg in args {
                valid &= remap_term(arg, mapping);
            }
            valid
        }
        Atom::Eq(left, right) => remap_term(left, mapping) & remap_term(right, mapping),
    }
}

fn remap_formula(formula: &mut Formula, mapping: &[SymbolId]) -> bool {
    match formula {
        Formula::Atom(atom) => remap_atom(atom, mapping),
        Formula::Neg(inner) => remap_formula(inner, mapping),
        Formula::And(formulas) | Formula::Or(formulas) => formulas
            .iter_mut()
            .all(|formula| remap_formula(formula, mapping)),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            remap_formula(left, mapping) & remap_formula(right, mapping)
        }
        Formula::Forall(_, body) | Formula::Exists(_, body) => remap_formula(body, mapping),
        Formula::True | Formula::False => true,
    }
}

/// Rebind every symbol in a shared legacy clause to the receiving worker's
/// symbol table. Worker-local symbol IDs cannot cross the shared-pool boundary
/// without this name-based remapping.
fn remap_shared_clause_symbols(clause: &mut LegacyClause, mapping: &[SymbolId]) -> bool {
    let mut valid = true;
    for literal in &mut clause.literals {
        valid &= remap_atom(&mut literal.atom, mapping);
    }
    if let ClauseSource::Introduced { symbol, .. } = &mut clause.source {
        valid &= remap_symbol(symbol, mapping);
    }
    if let Some(formula) = &mut clause.formula {
        valid &= remap_formula(formula, mapping);
    }
    if let Some(witness) = &mut clause.witness {
        use mrs_core::ProofWitness;
        let mut substitution = |subst: &mut Option<mrs_core::Substitution>| {
            if let Some(subst) = subst {
                let bindings = subst
                    .iter()
                    .map(|(&var, term)| (var, term.clone()))
                    .collect::<Vec<_>>();
                for (var, mut term) in bindings {
                    valid &= remap_term(&mut term, mapping);
                    subst.bind(var, term);
                }
            }
        };
        match witness {
            ProofWitness::Resolution { unifier, .. }
            | ProofWitness::Factoring { unifier, .. }
            | ProofWitness::EqualityResolution { unifier, .. }
            | ProofWitness::EqualityFactoring { unifier, .. }
            | ProofWitness::Superposition { unifier, .. } => substitution(unifier),
            ProofWitness::Demodulation { steps, .. } => {
                for step in steps {
                    substitution(&mut step.substitution);
                }
            }
            ProofWitness::AcNormalization { ac_symbols, .. } => {
                for symbol in ac_symbols {
                    valid &= remap_symbol(symbol, mapping);
                }
            }
            ProofWitness::Cnf {
                source_formula: Some(formula),
                ..
            } => {
                valid &= remap_formula(formula, mapping);
            }
            ProofWitness::Definition {
                symbol,
                defining_formula,
            } => {
                valid &= remap_symbol(symbol, mapping);
                if let Some(formula) = defining_formula {
                    valid &= remap_formula(formula, mapping);
                }
            }
            ProofWitness::Skolemization { symbol, .. } => valid &= remap_symbol(symbol, mapping),
            ProofWitness::SharedLemma { symbol_mapping, .. } => {
                for symbol in symbol_mapping {
                    valid &= remap_symbol(symbol, mapping);
                }
            }
            _ => {}
        }
    }
    valid
}

/// Rebind parent clause IDs when a shared proof chain is imported into a
/// receiving worker. All IDs are assigned before this runs, so forward parent
/// references are remapped just like ordinary backward references.
fn remap_shared_clause_ids(clause: &mut LegacyClause, mapping: &HashMap<ClauseId, ClauseId>) {
    let remap_proof_id = |id: mrs_core::ProofNodeId| {
        mapping
            .get(&ClauseId(id.0))
            .map_or(id, |mapped| mrs_core::ProofNodeId(mapped.0))
    };
    if let Some(id) = &mut clause.proof_id {
        *id = remap_proof_id(*id);
    }
    if let Some(witness) = &mut clause.witness {
        witness.map_parent_ids(remap_proof_id);
    }
    match &mut clause.source {
        ClauseSource::Inference { parents, .. } | ClauseSource::Introduced { parents, .. } => {
            for parent in parents {
                if let Some(&mapped) = mapping.get(parent) {
                    *parent = mapped;
                }
            }
        }
        ClauseSource::Input { .. } => {}
    }
    if let Some(certificate) = &mut clause.certificate {
        match certificate {
            ClauseCertificate::AvatarComponent { split_parent, .. } => {
                if let Some(&mapped) = mapping.get(split_parent) {
                    *split_parent = mapped;
                }
            }
            ClauseCertificate::AvatarSatRefutation {
                split_nodes,
                branch_roots,
                ..
            } => {
                for id in split_nodes.iter_mut().chain(branch_roots.iter_mut()) {
                    if let Some(&mapped) = mapping.get(id) {
                        *id = mapped;
                    }
                }
            }
            ClauseCertificate::SatBackedRefutation { inputs, .. } => {
                for id in inputs.iter_mut() {
                    if let Some(&mapped) = mapping.get(id) {
                        *id = mapped;
                    }
                }
            }
            ClauseCertificate::AvatarSplit { .. }
            | ClauseCertificate::AvatarBranchRefutation { .. } => {}
        }
    }
}

/// Give imported definition symbols a fresh receiver-local name when the
/// publisher used a name already present in the receiver's symbol table and
/// the definition is incompatible with the receiver's existing definition.
///
/// Goal transformation currently emits names such as `goal_d0` independently
/// in each strategy. The ordinary symbol remapping below intentionally interns
/// names by text, so importing such a chain would otherwise merge unrelated
/// definitions. Compatible definitions retain the existing symbol to preserve
/// the search behavior; conflicting definitions get a fresh name. Updating the
/// source-index mapping before remapping the chain keeps every occurrence,
/// including `ClauseSource::Introduced`, consistent.
fn isolate_shared_introduced_symbols(
    chain: &[LegacyClause],
    symbol_names: &[String],
    existing_names: &HashSet<String>,
    existing_definitions: &[(ClauseId, SymbolId, LegacyClause)],
    symbols: &mut mrs_core::SymbolTable,
    mapping: &mut [SymbolId],
) {
    let mut fresh_counter = 0usize;
    loop {
        let mut renamed = false;
        for clause in chain.iter() {
            let ClauseSource::Introduced { symbol, .. } = clause.source else {
                continue;
            };
            let index = symbol.index() as usize;
            let Some(name) = symbol_names.get(index) else {
                continue;
            };
            let mapped_is_original = mapping.get(index).copied() == symbols.resolve_name(name);
            let collides = mapped_is_original
                && existing_names.contains(name)
                && !definition_matches_existing(
                    clause,
                    mapping.get(index).copied(),
                    existing_definitions,
                    mapping,
                );
            if !collides {
                continue;
            }
            let fresh_name = loop {
                let candidate = format!("{name}__shared_{fresh_counter}");
                fresh_counter += 1;
                if symbols.resolve_name(&candidate).is_none() {
                    break candidate;
                }
            };
            if let Some(mapped) = mapping.get_mut(index) {
                *mapped = symbols.intern(&fresh_name);
                renamed = true;
            }
        }
        if !renamed {
            break;
        }
    }
}

fn definition_matches_existing(
    clause: &LegacyClause,
    mapped_symbol: Option<SymbolId>,
    existing_definitions: &[(ClauseId, SymbolId, LegacyClause)],
    mapping: &[SymbolId],
) -> bool {
    let Some(mapped_symbol) = mapped_symbol else {
        return false;
    };
    let mut candidate = clause.clone();
    if !remap_shared_clause_symbols(&mut candidate, mapping) {
        return false;
    }
    existing_definitions.iter().any(|(_, symbol, existing)| {
        *symbol == mapped_symbol && definitions_equivalent(&candidate, existing)
    })
}

fn definitions_equivalent(left: &LegacyClause, right: &LegacyClause) -> bool {
    if left.literals.len() != 1 || right.literals.len() != 1 {
        return false;
    }
    if !left.literals[0].positive || !right.literals[0].positive {
        return false;
    }
    match (&left.literals[0].atom, &right.literals[0].atom) {
        (Atom::Eq(left_l, left_r), Atom::Eq(right_l, right_r)) => {
            (left_l == right_l && left_r == right_r) || (left_l == right_r && left_r == right_l)
        }
        _ => false,
    }
}

fn find_compatible_definition_id(
    clause: &LegacyClause,
    symbol: SymbolId,
    definitions: &[(ClauseId, SymbolId, LegacyClause)],
) -> Option<ClauseId> {
    definitions
        .iter()
        .find(|(_, known_symbol, known_clause)| {
            *known_symbol == symbol && definitions_equivalent(clause, known_clause)
        })
        .map(|(id, _, _)| *id)
}

fn lrs_target_size(
    policy: LrsPolicy,
    iteration: u64,
    elapsed: Duration,
    time_limit: Duration,
) -> Option<usize> {
    let remaining_iterations = match policy {
        LrsPolicy::Disabled => return None,
        LrsPolicy::WallClock => {
            let avg_nanos = (elapsed.as_nanos() / iteration.max(1) as u128).max(1);
            let remaining_nanos = time_limit.saturating_sub(elapsed).as_nanos();
            (remaining_nanos / avg_nanos) as u64
        }
        LrsPolicy::FixedIterations { budget } => budget.saturating_sub(iteration),
    };
    Some(remaining_iterations.max(2000) as usize)
}

fn should_poll_shared_pool(iteration: u64, interval: u64) -> bool {
    interval > 0 && iteration > 0 && iteration.is_multiple_of(interval)
}

fn ready_shared_chains(
    pool: &[SharedClauseChain],
    seen: &HashSet<String>,
    epoch: u64,
) -> Vec<SharedClauseChain> {
    let mut ready = pool
        .iter()
        .filter(|entry| entry.epoch <= epoch && !seen.contains(&entry.key))
        .cloned()
        .collect::<Vec<_>>();
    ready.sort_by(|left, right| left.key.cmp(&right.key));
    ready.dedup_by(|left, right| left.key == right.key);
    ready
}

fn publish_shared_chain(
    state: &SearchState,
    given: &IdClause,
    iteration: u64,
    interval: u64,
) -> bool {
    if interval == 0 || !is_unit_positive_equality_id(given) || !given.avatar.is_empty() {
        return false;
    }
    let Some(pool_lock) = &state.shared_pool else {
        return false;
    };
    let Ok(mut pool) = pool_lock.write() else {
        return false;
    };
    if pool.len() >= SHARED_POOL_CAP {
        return false;
    }
    let chain = build_shared_chain(state, given.id);
    if chain.is_empty() {
        return false;
    }
    let key = shared_chain_key(&chain, &state.symbols);
    if pool.iter().any(|entry| entry.key == key) {
        return false;
    }
    pool.push(SharedClauseChain {
        epoch: iteration / interval,
        key,
        symbol_names: state.symbols.iter_names().map(str::to_owned).collect(),
        chain,
    });
    true
}

fn publish_shared_chain_counted(
    state: &mut SearchState,
    given: &IdClause,
    iteration: u64,
    interval: u64,
) {
    if publish_shared_chain(state, given, iteration, interval) {
        state.stats.shared_published += 1;
    }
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AvatarBranchResult {
    Sat,
    Unsat,
    Unknown,
}

/// Add the negation of an AVATAR clause's assumptions to the SAT solver and
/// check satisfiability.
fn avatar_refute_branch(
    state: &mut SearchState,
    cid: mrs_core::clause::ClauseId,
    avatar: &[u32],
    ordering: &crate::TermOrdering,
) -> AvatarBranchResult {
    if state.search_deadline.is_some_and(|d| Instant::now() >= d)
        || state
            .stop_flag
            .as_ref()
            .is_some_and(|f| f.load(Ordering::Relaxed))
    {
        return AvatarBranchResult::Unknown;
    }
    let sat_clause: Vec<i32> = avatar.iter().map(|&a| -(a as i32)).collect();
    state.avatar.add_sat_clause(sat_clause);

    if state.branch_empty_ids.iter().any(|existing| {
        state
            .clause_store
            .get(existing)
            .and_then(|clause| clause.certificate.as_ref())
            .is_some_and(|certificate| {
                matches!(
                    certificate,
                    ClauseCertificate::AvatarBranchRefutation { context }
                        if context == avatar
                )
            })
    }) {
        return match solve_avatar_with_budget(state) {
            mrs_cadical::SolveResult::Sat => {
                update_model(state);
                sync_active_dormant(state, ordering);
                if crate::lpo_budget_expired() {
                    return AvatarBranchResult::Unknown;
                }
                AvatarBranchResult::Sat
            }
            mrs_cadical::SolveResult::Unsat => AvatarBranchResult::Unsat,
            mrs_cadical::SolveResult::Unknown => AvatarBranchResult::Unknown,
        };
    }

    // The first-order empty clause is a branch refutation even when the SAT
    // solver still has another model.  Record every such branch; the final
    // SAT roll-up needs the complete set of excluded contexts, not only the
    // call that happened to make CaDiCaL return UNSAT.
    let mut branch_root = IdClause::new(
        state.id_gen.next(),
        Vec::<IdLiteral>::new(),
        ClauseSource::Inference {
            rule: "avatar_branch_refutation",
            parents: vec![cid].into(),
        },
    );
    branch_root.certificate = Some(ClauseCertificate::AvatarBranchRefutation {
        context: avatar.to_vec(),
    });
    state.register_clause(&branch_root);
    state.branch_empty_ids.push(branch_root.id);

    match solve_avatar_with_budget(state) {
        mrs_cadical::SolveResult::Sat => {
            update_model(state);
            sync_active_dormant(state, ordering);
            if crate::lpo_budget_expired() {
                return AvatarBranchResult::Unknown;
            }
            AvatarBranchResult::Sat
        }
        mrs_cadical::SolveResult::Unsat => AvatarBranchResult::Unsat,
        mrs_cadical::SolveResult::Unknown => AvatarBranchResult::Unknown,
    }
}

fn avatar_certificate_parents(state: &crate::state::SearchState) -> Vec<ClauseId> {
    let mut relevant = HashSet::default();
    for &id in &state.avatar.sat_split_ids {
        if state.clause_store.contains_key(&id) {
            relevant.insert(id);
        }
    }
    for branch_root in &state.branch_empty_ids {
        for ancestor in extract_proof_ids(*branch_root, &state.clause_store) {
            if matches!(
                state.clause_store.get(&ancestor).map(|clause| &clause.source),
                Some(ClauseSource::Inference { rule, .. }) if *rule == "avatar_split_clause"
            ) {
                relevant.insert(ancestor);
            }
        }
    }
    let mut parents: Vec<_> = relevant.into_iter().collect();
    parents.sort_unstable_by_key(|id| id.0);
    parents.extend(state.branch_empty_ids.iter().copied());
    parents.dedup();
    parents
}

fn avatar_certificate_split_ids(state: &crate::state::SearchState) -> Vec<ClauseId> {
    avatar_certificate_parents(state)
        .into_iter()
        .filter(|id| {
            matches!(
                state.clause_store.get(id).map(|clause| &clause.source),
                Some(ClauseSource::Inference { rule, .. }) if *rule == "avatar_split_clause"
            )
        })
        .collect()
}

fn avatar_certificate_branch_ids(state: &crate::state::SearchState) -> Vec<ClauseId> {
    state.branch_empty_ids.clone()
}

fn avatar_sat_trace(
    state: &crate::state::SearchState,
    split_nodes: &[ClauseId],
    branch_roots: &[ClauseId],
    enabled: bool,
) -> Option<AvatarSatTrace> {
    if !enabled {
        return None;
    }
    let cited_clauses = avatar_certificate_manifest(state, split_nodes, branch_roots)?;
    let clauses = state.avatar.sat_manifest.clone();
    if clauses.is_empty() {
        return None;
    }
    let mut used = vec![false; clauses.len()];
    let mut cited_indices = Vec::with_capacity(cited_clauses.len());
    for cited_clause in cited_clauses {
        let (index, _) = clauses
            .iter()
            .enumerate()
            .find(|(index, clause)| !used[*index] && **clause == cited_clause)?;
        used[index] = true;
        cited_indices.push(index);
    }
    let max_variable = clauses
        .iter()
        .flat_map(|clause| clause.iter())
        .map(|literal| literal.unsigned_abs())
        .max()
        .unwrap_or(0);
    let trace = mrs_cadical::trace_manifest(&clauses, max_variable).ok()?;
    let parsed = mrs_cadical::parse_frat_ascii(std::str::from_utf8(&trace).ok()?).ok()?;
    let original_ids = parsed
        .events
        .iter()
        .filter_map(|event| match event {
            mrs_cadical::ProofEvent::OriginalClause { id, .. } => Some(*id),
            _ => None,
        })
        .collect::<Vec<_>>();
    if original_ids.len() != clauses.len() {
        return None;
    }
    let digest = avatar_sat_trace_digest(
        "frat-lrat",
        max_variable,
        &original_ids,
        &cited_indices,
        &clauses,
        &trace,
    );
    Some(AvatarSatTrace {
        format: "frat-lrat",
        variables: max_variable,
        original_ids,
        cited_indices,
        clauses,
        trace,
        digest,
    })
}

fn avatar_certificate_manifest(
    state: &crate::state::SearchState,
    split_nodes: &[ClauseId],
    branch_roots: &[ClauseId],
) -> Option<Vec<Vec<i32>>> {
    let mut manifest = Vec::with_capacity(split_nodes.len() + branch_roots.len());
    for split_id in split_nodes {
        let clause = state.clause_store.get(split_id)?;
        let ClauseCertificate::AvatarSplit {
            inherited,
            components,
        } = clause.certificate.as_ref()?
        else {
            return None;
        };
        let mut sat_clause = components
            .iter()
            .map(|component| component.sat_var as i32)
            .collect::<Vec<_>>();
        sat_clause.extend(inherited.iter().map(|var| -(*var as i32)));
        manifest.push(sat_clause);
    }
    for branch_id in branch_roots {
        let clause = state.clause_store.get(branch_id)?;
        let ClauseCertificate::AvatarBranchRefutation { context } = clause.certificate.as_ref()?
        else {
            return None;
        };
        manifest.push(context.iter().map(|var| -(*var as i32)).collect());
    }
    Some(manifest)
}

/// Scans the clause store for commutativity and associativity axioms:
/// Commutativity: `f(X,Y) = f(Y,X)`
/// Associativity: `f(f(X,Y),Z) = f(X,f(Y,Z))` or `f(X,f(Y,Z)) = f(f(X,Y),Z)`
/// Returns the set of commutative symbols, associative symbols, and the IDs of the axioms to remove.
#[allow(clippy::type_complexity)]
fn detect_ac_symbols(
    state: &crate::state::SearchState,
) -> (
    HashSet<SymbolId>,
    HashSet<SymbolId>,
    Vec<mrs_core::clause::ClauseId>,
    Vec<(mrs_core::clause::ClauseId, SymbolId)>,
) {
    let mut comm = HashSet::default();
    let mut assoc = HashSet::default();
    let mut to_remove = Vec::new();
    let mut ac_axioms = Vec::new();
    for clause in state.clause_store.values() {
        if state.budget_expired() {
            break;
        }
        if clause.len() == 1
            && clause.literals[0].positive
            && let IdAtom::Eq(l, r) = &clause.literals[0].atom
            && let (TermNode::App(f1, args1), TermNode::App(f2, args2)) =
                (state.term_bank.get(*l), state.term_bank.get(*r))
            && f1 == f2
            && args1.len() == 2
            && args2.len() == 2
        {
            // Commutativity: f(x,y) = f(y,x)
            if let (TermNode::Var(x1), TermNode::Var(y1), TermNode::Var(x2), TermNode::Var(y2)) = (
                state.term_bank.get(args1[0]),
                state.term_bank.get(args1[1]),
                state.term_bank.get(args2[0]),
                state.term_bank.get(args2[1]),
            ) && x1 != y1
                && x1 == y2
                && y1 == x2
            {
                comm.insert(*f1);
                ac_axioms.push((clause.id, *f1));
                to_remove.push(clause.id);
                continue;
            }

            // Associativity: f(f(x,y),z) = f(x,f(y,z))
            // Left side: f(f(x,y),z)
            let is_assoc_left = if let TermNode::App(fl, args_l) = state.term_bank.get(args1[0]) {
                fl == f1 && args_l.len() == 2
            } else {
                false
            };

            // Right side: f(x,f(y,z))
            let is_assoc_right = if let TermNode::App(fr, args_r) = state.term_bank.get(args2[1]) {
                fr == f2 && args_r.len() == 2
            } else {
                false
            };

            if is_assoc_left && is_assoc_right {
                let TermNode::App(_, args_l) = state.term_bank.get(args1[0]) else {
                    unreachable!()
                };
                let TermNode::App(_, args_r) = state.term_bank.get(args2[1]) else {
                    unreachable!()
                };

                if let (
                    TermNode::Var(x1),
                    TermNode::Var(y1),
                    TermNode::Var(z1),
                    TermNode::Var(x2),
                    TermNode::Var(y2),
                    TermNode::Var(z2),
                ) = (
                    state.term_bank.get(args_l[0]),
                    state.term_bank.get(args_l[1]),
                    state.term_bank.get(args1[1]),
                    state.term_bank.get(args2[0]),
                    state.term_bank.get(args_r[0]),
                    state.term_bank.get(args_r[1]),
                ) && x1 != y1
                    && y1 != z1
                    && x1 != z1
                    && x1 == x2
                    && y1 == y2
                    && z1 == z2
                {
                    assoc.insert(*f1);
                    ac_axioms.push((clause.id, *f1));
                    // to_remove.push(clause.id); // DO NOT remove associativity axioms
                    continue;
                }
            }

            // Associativity reversed: f(x,f(y,z)) = f(f(x,y),z)
            let is_assoc_left_rev = if let TermNode::App(fl, args_l) = state.term_bank.get(args1[1])
            {
                fl == f1 && args_l.len() == 2
            } else {
                false
            };
            let is_assoc_right_rev =
                if let TermNode::App(fr, args_r) = state.term_bank.get(args2[0]) {
                    fr == f2 && args_r.len() == 2
                } else {
                    false
                };

            if is_assoc_left_rev && is_assoc_right_rev {
                let TermNode::App(_, args_l) = state.term_bank.get(args1[1]) else {
                    unreachable!()
                };
                let TermNode::App(_, args_r) = state.term_bank.get(args2[0]) else {
                    unreachable!()
                };

                if let (
                    TermNode::Var(x1),
                    TermNode::Var(y1),
                    TermNode::Var(z1),
                    TermNode::Var(x2),
                    TermNode::Var(y2),
                    TermNode::Var(z2),
                ) = (
                    state.term_bank.get(args1[0]),
                    state.term_bank.get(args_l[0]),
                    state.term_bank.get(args_l[1]),
                    state.term_bank.get(args_r[0]),
                    state.term_bank.get(args_r[1]),
                    state.term_bank.get(args2[1]),
                ) && x1 != y1
                    && y1 != z1
                    && x1 != z1
                    && x1 == x2
                    && y1 == y2
                    && z1 == z2
                {
                    assoc.insert(*f1);
                    ac_axioms.push((clause.id, *f1));
                    // to_remove.push(clause.id); // DO NOT remove associativity axioms
                    continue;
                }
            }
        }
    }
    to_remove.sort_unstable();
    ac_axioms.sort_unstable();
    (comm, assoc, to_remove, ac_axioms)
}

/// Debug-only consistency check for the two independent copies used in
/// superposition: the active-index partner and its proof/search store entry.
/// This intentionally avoids a verbose inference trace and fires only when
/// the copies diverge.
#[inline]
fn assert_indexed_clause_matches_store(state: &SearchState, indexed: &IdClause, site: &str) {
    #[cfg(debug_assertions)]
    match state.clause_store.get(&indexed.id) {
        Some(stored) => debug_assert_eq!(
            indexed.literals, stored.literals,
            "superposition partner differs between processed index and clause store at {site}; id={} indexed_source={:?} stored_source={:?}",
            indexed.id.0, indexed.source, stored.source,
        ),
        None => panic!(
            "superposition partner is absent from clause store at {site}; id={} indexed_source={:?}",
            indexed.id.0, indexed.source,
        ),
    }
    #[cfg(not(debug_assertions))]
    let _ = (state, indexed, site);
}

fn mark_ac_superposition(clause: &mut IdClause, ac_axiom_ids: &[ClauseId]) {
    let ClauseSource::Inference { rule, parents } = &mut clause.source else {
        return;
    };
    if *rule != "superposition" || ac_axiom_ids.is_empty() {
        return;
    }
    *rule = "ac_superposition";
    parents.extend(ac_axiom_ids.iter().copied());
}

fn mark_ac_resolution(clause: &mut IdClause, ac_axiom_ids: &[ClauseId]) {
    let ClauseSource::Inference { rule, parents } = &mut clause.source else {
        return;
    };
    if *rule != "ac_resolution" || ac_axiom_ids.is_empty() {
        return;
    }
    parents.extend(ac_axiom_ids.iter().copied());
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
    mrs_proof::tstp::format_tstp(&proof, &state.symbols)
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
                    (empty_id, extract_and_format_proof(empty_id, state))
                } else {
                    let parents = avatar_certificate_parents(state);
                    if parents.is_empty() {
                        return SearchResult::Refutation(
                            empty_id,
                            extract_and_format_proof(empty_id, state),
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
                        mrs_proof::tstp::format_tstp(&final_proof, &state.symbols)
                    };
                    (final_id, tstp)
                }
            } else {
                (empty_id, extract_and_format_proof(empty_id, state))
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
                mrs_proof::tstp::format_tstp(&final_proof, &state.symbols)
            };
            SearchResult::Refutation(final_id, tstp_proof)
        }
        _ => res,
    }
}

/// Consecutive productive-free iterations after which a set-of-support
/// restriction is dropped. A restriction that cannot generate anything is not
/// focusing the search, it is ending it.
const SOS_STALL_LIMIT: u32 = 64;

/// Whether the set-of-support gate would block **every** inference the input
/// clauses admit.
///
/// Returns `false` as soon as one input pair is inference-capable with at least
/// one parent inside the support set, in which case the restriction is kept.
///
/// The input set is the *post-clausification* clause set, which for FEQ is far
/// larger than the problem file suggests: `SWX070+1` has 148 FOF axioms and
/// 105 772 clauses after clausification. Enumerating every ordered pair of those
/// is ~1.1x10^10 comparisons, which ran for hours before being removed, and since
/// this runs before the given-clause loop it has no deadline check and produces
/// no progress output — the run just stops emitting lines after `% Problem:`.
///
/// Selected predicate literals are grouped by symbol and polarity first.
/// Enumerating opposite-polarity members of those groups is an exact candidate
/// set: predicates with different symbols cannot resolve. Each candidate pair
/// then answers both questions at once — whether it is support-set connected and
/// whether any inference exists. The cost is proportional to same-symbol,
/// opposite-polarity literal pairs rather than all clause pairs.
///
/// The verdict is unchanged in both directions. A wrong `true` runs unrestricted,
/// which can only cost solves; a wrong `false` keeps a restriction that should
/// have been dropped, which can only cost solves. Neither loses a proof.
fn sos_blocks_every_input_inference(
    state: &mut SearchState,
    input_ids: &[mrs_core::clause::ClauseId],
    sos_depth: u32,
    literal_selection: &LiteralSelection,
) -> bool {
    let clauses: Vec<IdClause> = input_ids
        .iter()
        .filter_map(|id| state.clause_store.get(id).cloned())
        .filter(|c| !c.is_empty())
        .collect();
    if clauses.is_empty() {
        return false;
    }
    // The pre-flight is about whether an inference is *available*; use the
    // configuration's own literal selection so the answer matches the loop.
    let selections: Vec<Vec<usize>> = clauses
        .iter()
        .take_while(|_| !state.budget_expired())
        .map(|c| selected_literals_id(c, literal_selection, &state.term_bank))
        .collect();
    if state.budget_expired() {
        return false;
    }

    // Index selected positive and negative predicate literals by symbol. The
    // old pre-flight paid O(n^2) even when every clause had a distinct
    // predicate; these postings only generate pairs that could resolve.
    type ByPolarity = (Vec<(usize, usize)>, Vec<(usize, usize)>);
    let mut by_predicate: HashMap<SymbolId, ByPolarity> = HashMap::default();
    for (ci, clause) in clauses.iter().enumerate() {
        if state.budget_expired() {
            return false;
        }
        for (li, lit) in clause.literals.iter().enumerate() {
            if !selections[ci].contains(&li) {
                continue;
            }
            let IdAtom::Pred(ps, _) = &lit.atom else {
                continue;
            };
            let entry = by_predicate.entry(*ps).or_default();
            if lit.positive {
                entry.0.push((ci, li));
            } else {
                entry.1.push((ci, li));
            }
        }
    }
    let mut any_inference_at_all = false;
    for (positives, negatives) in by_predicate.values() {
        for (i, li) in positives {
            for (j, lj) in negatives {
                if state.budget_expired() {
                    return false;
                }
                if i == j {
                    continue;
                }
                if selected_atoms_unify(&clauses[*i], *li, &clauses[*j], *lj, state) {
                    any_inference_at_all = true;
                    if clauses[*i].distance < sos_depth || clauses[*j].distance < sos_depth {
                        return false;
                    }
                }
            }
        }
    }
    any_inference_at_all
}

/// Largest variable index in a term.
fn max_var_id(term: &Term) -> u32 {
    match term {
        Term::Var(v) => *v,
        Term::App(_, args) => args.iter().map(max_var_id).max().unwrap_or(0),
    }
}

/// Renumbers every variable in `term` by `offset`, making it variable-disjoint
/// from another term.
fn shift_vars(term: &Term, offset: u32) -> Term {
    match term {
        Term::Var(v) => Term::var(v + offset),
        Term::App(s, args) => Term::app(*s, args.iter().map(|a| shift_vars(a, offset)).collect()),
    }
}

/// Whether two clauses can produce at least one resolvent under the given
/// literal selections.
#[cfg(test)]
fn pair_can_resolve(
    left: &IdClause,
    left_sel: &[usize],
    right: &IdClause,
    right_sel: &[usize],
    state: &mut SearchState,
) -> bool {
    for (i, li) in left.literals.iter().enumerate() {
        if !left_sel.contains(&i) {
            continue;
        }
        for (j, lj) in right.literals.iter().enumerate() {
            if !right_sel.contains(&j) || li.positive == lj.positive {
                continue;
            }
            if selected_atoms_unify(left, i, right, j, state) {
                return true;
            }
        }
    }
    false
}

/// Whether two selected literals of opposite polarity have unifiable predicate
/// atoms.
///
/// Both atoms must be predicate atoms; unifying `p(args)` against `q(args')`
/// only succeeds when `p == q`, so this also answers "do these two literals
/// share a predicate symbol".
fn selected_atoms_unify(
    left: &IdClause,
    li: usize,
    right: &IdClause,
    lj: usize,
    state: &mut SearchState,
) -> bool {
    let (IdAtom::Pred(ps, pa), IdAtom::Pred(qs, qa)) =
        (&left.literals[li].atom, &right.literals[lj].atom)
    else {
        return false;
    };
    let to_term = |sym: SymbolId, args: &[TermId]| {
        Term::app(
            sym,
            args.iter().map(|a| state.term_bank.to_legacy(*a)).collect(),
        )
    };
    // Clause-local variable numbering: the two terms' `Var(0)` are
    // different variables, so shift the right one clear before unifying
    // or unification reports a spurious occurs-check failure (and the
    // pre-flight concludes, wrongly, that no inference is available).
    let lt = to_term(*ps, pa);
    let rt = shift_vars(&to_term(*qs, qa), max_var_id(&lt) + 1);
    mrs_unify::unify(&lt, &rt).is_ok()
}

fn search_internal(state: &mut SearchState, config: &SearchConfig) -> SearchResult {
    // Setup consumes the same allowance as inference. Previously AC setup ran
    // before the clock origin and could silently extend the schedule budget.
    let start = Instant::now();
    // This experimental rule is deliberately opt-in and specific to
    // MaxLComplex. Ordinary schedules and the given-side selection are unchanged.
    let max_lcomplex_resolution_asymmetry =
        matches!(&config.literal_selection, LiteralSelection::MaxLComplex)
            && std::env::var("MRS_EXP_RESOLUTION_ASYMMETRY").as_deref() == Ok("1");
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

    let (comm_syms, assoc_syms, to_remove, ac_axiom_symbols) = detect_ac_symbols(state);
    if state.budget_expired() {
        return SearchResult::Timeout;
    }
    state.comm_symbols = comm_syms.clone();
    state.assoc_symbols = assoc_syms.clone();

    let ac_syms: HashSet<SymbolId> = comm_syms.intersection(&assoc_syms).copied().collect();
    state.ac_axiom_ids = ac_axiom_symbols
        .into_iter()
        .filter(|(_, symbol)| ac_syms.contains(symbol))
        .map(|(id, _)| id)
        .collect();
    state.ac_axiom_ids.sort_unstable();
    state.ac_axiom_ids.dedup();
    if !ac_syms.is_empty() {
        state.ac_normalize_all(&ac_syms);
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
            let elapsed = start.elapsed();
            if let Some(target_size) =
                lrs_target_size(config.lrs_policy, iteration, elapsed, config.time_limit)
            {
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
                        mem_mb >= limit.saturating_mul(4) / 5
                    }
                    (Some(mem_mb), None) => mem_mb > 1024,
                    _ => false,
                };
                let should_prune = if active > 10_000 {
                    active > target_size.saturating_add(1000)
                } else {
                    mem_pressure && active > target_size.saturating_add(1000)
                };

                if should_prune {
                    let age_reserve = std::env::var("MRS_LRS_AGE_RESERVE")
                        .ok()
                        .and_then(|value| value.parse::<usize>().ok())
                        .unwrap_or_else(|| match config.selection {
                            crate::SelectionStrategy::AgeWeight(_) => 20,
                            crate::SelectionStrategy::MultiQueue(ref qs)
                                if qs.iter().any(|(q, _)| *q == crate::select::QueueType::Age) =>
                            {
                                25
                            }
                            _ => 0,
                        });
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
            &config.selection,
            iteration,
            sos_depth,
        ) {
            Some(id) => id,
            None => break,
        };

        let given = state.clause_store.get(&given_id).unwrap().clone();
        if let Some(path) = std::env::var_os("MRS_DUMP_GIVEN")
            && let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            use std::io::Write;
            let line = crate::state::dump_clause(&given, &state.term_bank, &state.symbols);
            let _ = writeln!(file, "{line}");
        }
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
        let mut given = state.ac_normalize_for_search(given, &ac_syms);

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
                            if max_lcomplex_resolution_asymmetry {
                                selected_literals_max_lcomplex_for_resolution_partner_id(
                                    &partner,
                                    &ordering,
                                    &mut state.term_bank,
                                )
                            } else {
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
                        if std::env::var("TRACE_RES").is_ok() {
                            eprintln!(
                                "[RES-OUT] given={} partner={} resolvents={:?}",
                                given.id.0,
                                partner.id.0,
                                resolvents
                                    .iter()
                                    .map(|r| r.literals.len())
                                    .collect::<Vec<_>>()
                            );
                        }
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
                let clause = state.ac_normalize_for_search(clause, &ac_syms);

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
                let skip_gen_sr = config.max_subsumption_resolution_literals == Some(0)
                    || std::env::var("MRS_EXP_NO_GEN_SR").is_ok_and(|v| v != "0");
                // See the given-clause forward-SR loop for why the candidate
                // list is built once and the feature-vector test re-applied per
                // removal instead of the list being rebuilt.
                let mut sr_candidates = if !skip_gen_sr && sr_width_ok(clause.literals.len()) {
                    state
                        .processed
                        .subsumption_resolution_candidates_for(&clause, &clause_fv)
                } else {
                    Vec::new()
                };
                let initial_sat_pair = !skip_gen_sr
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
mod tests {
    use super::*;
    use crate::TermOrdering;
    use mrs_calculus::ordering::SymbolConfig;
    use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource};
    use mrs_core::{Atom, Literal, SymbolTable, Term};
    use std::sync::Arc;

    #[test]
    fn imported_witness_substitution_uses_receiver_symbols() {
        let mut publisher = SymbolTable::new();
        let a = publisher.intern("a");
        let mut receiver = SymbolTable::new();
        receiver.intern("different");
        let mapped_a = receiver.intern("a");
        let mut clause = Clause::new(
            ClauseId(7),
            vec![],
            ClauseSource::Inference {
                rule: "equality_resolution",
                parents: vec![ClauseId(3)].into(),
            },
        );
        clause.witness = Some(mrs_core::ProofWitness::EqualityResolution {
            parent: mrs_core::ProofNodeId(3),
            lit_idx: 0,
            unifier: Some(mrs_core::Substitution::singleton(0, Term::constant(a))),
        });
        assert!(remap_shared_clause_symbols(&mut clause, &[mapped_a]));
        let Some(mrs_core::ProofWitness::EqualityResolution {
            unifier: Some(substitution),
            ..
        }) = clause.witness
        else {
            panic!("missing witness")
        };
        assert_eq!(substitution.lookup(0), Some(&Term::constant(mapped_a)));
    }

    #[test]
    fn trajectory_digest_ignores_term_interning_but_detects_selection_changes() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let first = Clause::new(
            ClauseId(17),
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            ClauseSource::Input {
                name: "a".into(),
                role: "axiom".into(),
            },
        );
        let mut left = mrs_core::term_bank::TermBank::new();
        let mut right = mrs_core::term_bank::TermBank::new();
        right.intern_var(100);
        let l = left.clause_from_legacy(&first);
        let r = right.clause_from_legacy(&first);
        let mut one = Sha256::new();
        let mut two = Sha256::new();
        record_trajectory(&mut one, &l, &left, &symbols);
        record_trajectory(&mut two, &r, &right, &symbols);
        assert_eq!(one.clone().finalize(), two.clone().finalize());
        let mut changed = r.clone();
        changed.literals[0].positive = false;
        record_trajectory(&mut one, &l, &left, &symbols);
        record_trajectory(&mut two, &changed, &right, &symbols);
        assert_ne!(one.finalize(), two.finalize());
    }

    #[test]
    fn cancelled_search_does_not_enter_setup_or_claim_initial_contradiction() {
        let input = Clause::new(
            ClauseId(19),
            vec![],
            ClauseSource::Input {
                name: "empty".into(),
                role: "axiom".into(),
            },
        );
        let mut state = SearchState::new(
            vec![input],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(SymbolTable::new()),
            false,
        );
        let mut config = SearchConfig {
            time_limit: Duration::ZERO,
            ..SearchConfig::default()
        };
        assert!(matches!(search(&mut state, &config), SearchResult::Timeout));
        config.time_limit = Duration::from_secs(10);
        state.stop_flag = Some(Arc::new(std::sync::atomic::AtomicBool::new(true)));
        assert!(matches!(search(&mut state, &config), SearchResult::Timeout));
        assert_eq!(state.stats.processed, 0);
    }

    #[test]
    fn avatar_solver_refuses_expired_worker_deadline_even_for_unsat_input() {
        let mut state = SearchState::new(
            vec![],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(SymbolTable::new()),
            true,
        );
        state.avatar.solver.add_clause(&[]);
        state.search_deadline = Some(Instant::now() - Duration::from_secs(1));
        assert_eq!(
            solve_avatar_with_budget(&mut state),
            mrs_cadical::SolveResult::Unknown
        );
    }

    #[test]
    fn fixed_lrs_target_is_independent_of_elapsed_time() {
        assert_eq!(
            lrs_target_size(
                LrsPolicy::FixedIterations { budget: 10_000 },
                2_000,
                Duration::from_millis(1),
                Duration::from_secs(1),
            ),
            Some(8_000)
        );
        assert_eq!(
            lrs_target_size(
                LrsPolicy::FixedIterations { budget: 10_000 },
                2_000,
                Duration::from_secs(20),
                Duration::from_millis(1),
            ),
            Some(8_000)
        );
        assert_eq!(
            lrs_target_size(
                LrsPolicy::FixedIterations { budget: 1_000 },
                2_000,
                Duration::ZERO,
                Duration::ZERO,
            ),
            Some(2_000)
        );
        assert_eq!(
            lrs_target_size(LrsPolicy::Disabled, 2_000, Duration::ZERO, Duration::ZERO,),
            None
        );
    }

    #[test]
    fn shared_pool_polling_uses_fixed_epochs() {
        assert!(!should_poll_shared_pool(0, 500));
        assert!(!should_poll_shared_pool(499, 500));
        assert!(should_poll_shared_pool(500, 500));
        assert!(!should_poll_shared_pool(501, 500));
        assert!(!should_poll_shared_pool(500, 0));
    }

    #[test]
    fn shared_pool_ready_entries_are_sorted_and_epoch_gated() {
        let chain = |epoch: u64, key: &str| SharedClauseChain {
            epoch,
            key: key.into(),
            symbol_names: Vec::new(),
            chain: Vec::new(),
        };
        let pool = vec![chain(2, "z"), chain(1, "b"), chain(1, "a"), chain(1, "a")];
        let ready = ready_shared_chains(&pool, &HashSet::default(), 1);
        assert_eq!(
            ready
                .iter()
                .map(|entry| entry.key.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    #[should_panic(
        expected = "superposition partner differs between processed index and clause store"
    )]
    fn superposition_partner_consistency_check_catches_stale_index_copy() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let clause = input_clause(
            &mut ClauseIdGen::new(),
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "p_a",
            "axiom",
        );
        let mut state = SearchState::new(
            vec![clause],
            ClauseIdGen::new(),
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        let mut stale_copy = state
            .clause_store
            .values()
            .next()
            .expect("one input clause")
            .clone();
        stale_copy.literals[0].positive = false;
        state.processed.insert(stale_copy.clone(), &state.term_bank);

        assert_indexed_clause_matches_store(&state, &stale_copy, "test");
    }

    #[test]
    fn search_imports_shared_chain_at_poll_epoch() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let mut publisher_symbols = symbols.clone();
        let q = publisher_symbols.intern("q");
        let mut id_gen = ClauseIdGen::new();
        let initial = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "initial",
            "axiom",
        );
        let shared = Clause::new(
            id_gen.next(),
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
            ClauseSource::Input {
                name: "shared".into(),
                role: "axiom".into(),
            },
        );
        let mut state = SearchState::new(
            vec![initial],
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        state.shared_pool = Some(Arc::new(std::sync::RwLock::new(vec![SharedClauseChain {
            epoch: 0,
            key: "shared-chain".into(),
            symbol_names: publisher_symbols.iter_names().map(str::to_owned).collect(),
            chain: vec![shared],
        }])));
        let config = SearchConfig {
            time_limit: Duration::from_millis(50),
            max_term_weight: None,
            use_avatar: false,
            shared_pool_poll_interval: 1,
            ..SearchConfig::default()
        };
        let _ = search(&mut state, &config);
        assert_eq!(state.stats.shared_imported, 1);
        assert!(state.symbols.resolve_name("q").is_some());
    }

    #[test]
    fn shared_chain_symbols_are_remapped_into_receiver_table() {
        let mut publisher_symbols = SymbolTable::new();
        let publisher_goal = publisher_symbols.intern("goal_d0");
        let publisher_base = publisher_symbols.intern("base");
        let mut receiver_symbols = SymbolTable::new();
        let receiver_base = receiver_symbols.intern("base");

        let mut shared = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::Eq(
                Term::constant(publisher_goal),
                Term::constant(publisher_base),
            ))],
            ClauseSource::Introduced {
                symbol: publisher_goal,
                parents: smallvec::SmallVec::new(),
            },
        );
        let symbol_map = publisher_symbols
            .iter_names()
            .map(|name| receiver_symbols.intern(name))
            .collect::<Vec<_>>();

        assert!(remap_shared_clause_symbols(&mut shared, &symbol_map));
        let Atom::Eq(left, right) = &shared.literals[0].atom else {
            panic!("expected an equality");
        };
        let Term::App(left_symbol, _) = left else {
            panic!("expected a function application");
        };
        let Term::App(right_symbol, _) = right else {
            panic!("expected a function application");
        };
        assert_eq!(receiver_symbols.resolve(*left_symbol), "goal_d0");
        assert_eq!(receiver_symbols.resolve(*right_symbol), "base");
        let ClauseSource::Introduced { symbol, .. } = shared.source else {
            panic!("expected an introduced clause");
        };
        assert_eq!(receiver_symbols.resolve(symbol), "goal_d0");
        assert_eq!(receiver_base, *right_symbol);
    }

    #[test]
    fn shared_chain_parent_ids_are_remapped_for_introduced_definitions() {
        let mut symbols = SymbolTable::new();
        let definition_symbol = symbols.intern("d");
        let mut definition = Clause::new_formula_step(
            ClauseId(11),
            Formula::True,
            ClauseSource::Introduced {
                symbol: definition_symbol,
                parents: vec![ClauseId(10)].into(),
            },
        );
        let mut inference = Clause::new(
            ClauseId(12),
            Vec::<mrs_core::Literal>::new(),
            ClauseSource::Inference {
                rule: "resolution",
                parents: vec![ClauseId(11)].into(),
            },
        );
        let mut remap = HashMap::default();
        remap.insert(ClauseId(10), ClauseId(20));
        remap.insert(ClauseId(11), ClauseId(21));
        remap.insert(ClauseId(12), ClauseId(22));

        remap_shared_clause_ids(&mut definition, &remap);
        remap_shared_clause_ids(&mut inference, &remap);

        let ClauseSource::Introduced { parents, .. } = definition.source else {
            panic!("expected introduced source");
        };
        assert_eq!(parents.as_slice(), &[ClauseId(20)]);
        let ClauseSource::Inference { parents, .. } = inference.source else {
            panic!("expected inference source");
        };
        assert_eq!(parents.as_slice(), &[ClauseId(21)]);
    }

    #[test]
    fn compatible_imported_definition_reuses_receiver_symbol() {
        let mut publisher_symbols = SymbolTable::new();
        let publisher_goal = publisher_symbols.intern("goal_d0");
        let publisher_base = publisher_symbols.intern("base");
        let mut receiver_symbols = SymbolTable::new();
        let receiver_goal = receiver_symbols.intern("goal_d0");
        let receiver_base = receiver_symbols.intern("base");

        let introduced = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::Eq(
                Term::constant(publisher_base),
                Term::constant(publisher_goal),
            ))],
            ClauseSource::Introduced {
                symbol: publisher_goal,
                parents: smallvec::SmallVec::new(),
            },
        );
        let mut chain = vec![introduced];
        let symbol_names = publisher_symbols
            .iter_names()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut mapping = symbol_names
            .iter()
            .map(|name| receiver_symbols.intern(name))
            .collect::<Vec<_>>();
        let existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
        let existing_definition = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::Eq(
                Term::constant(receiver_base),
                Term::constant(receiver_goal),
            ))],
            ClauseSource::Introduced {
                symbol: receiver_goal,
                parents: smallvec::SmallVec::new(),
            },
        );
        let existing_definitions = vec![(ClauseId(99), receiver_goal, existing_definition)];

        isolate_shared_introduced_symbols(
            &chain,
            &symbol_names,
            &existing_names,
            &existing_definitions,
            &mut receiver_symbols,
            &mut mapping,
        );
        assert_eq!(mapping[publisher_base.index() as usize], receiver_base);
        assert_eq!(mapping[publisher_goal.index() as usize], receiver_goal);

        assert!(
            chain
                .iter_mut()
                .all(|clause| remap_shared_clause_symbols(clause, &mapping))
        );
        let ClauseSource::Introduced { symbol, .. } = chain[0].source else {
            panic!("expected introduced source");
        };
        assert_eq!(symbol, mapping[publisher_goal.index() as usize]);
        assert_eq!(receiver_symbols.resolve(symbol), "goal_d0");
    }

    #[test]
    fn conflicting_imported_definition_gets_isolated_symbol() {
        let mut publisher_symbols = SymbolTable::new();
        let publisher_goal = publisher_symbols.intern("goal_d0");
        let publisher_base = publisher_symbols.intern("publisher_base");
        let mut receiver_symbols = SymbolTable::new();
        let receiver_goal = receiver_symbols.intern("goal_d0");
        let receiver_base = receiver_symbols.intern("receiver_base");

        let introduced = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::Eq(
                Term::constant(publisher_base),
                Term::constant(publisher_goal),
            ))],
            ClauseSource::Introduced {
                symbol: publisher_goal,
                parents: smallvec::SmallVec::new(),
            },
        );
        let mut chain = vec![introduced];
        let symbol_names = publisher_symbols
            .iter_names()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut mapping = symbol_names
            .iter()
            .map(|name| receiver_symbols.intern(name))
            .collect::<Vec<_>>();
        let existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
        let existing_definition = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::Eq(
                Term::constant(receiver_base),
                Term::constant(receiver_goal),
            ))],
            ClauseSource::Introduced {
                symbol: receiver_goal,
                parents: smallvec::SmallVec::new(),
            },
        );
        let existing_definitions = vec![(ClauseId(99), receiver_goal, existing_definition)];

        isolate_shared_introduced_symbols(
            &chain,
            &symbol_names,
            &existing_names,
            &existing_definitions,
            &mut receiver_symbols,
            &mut mapping,
        );
        assert_ne!(mapping[publisher_goal.index() as usize], receiver_goal);
        assert_eq!(
            mapping[publisher_base.index() as usize],
            receiver_symbols.resolve_name("publisher_base").unwrap()
        );

        assert!(
            chain
                .iter_mut()
                .all(|clause| remap_shared_clause_symbols(clause, &mapping))
        );
        let ClauseSource::Introduced { symbol, .. } = chain[0].source else {
            panic!("expected introduced source");
        };
        assert_eq!(symbol, mapping[publisher_goal.index() as usize]);
        assert_ne!(receiver_symbols.resolve(symbol), "goal_d0");
    }

    #[test]
    fn conflicting_imported_definition_chain_isolated_transitively() {
        let mut publisher_symbols = SymbolTable::new();
        let goal0 = publisher_symbols.intern("goal_d0");
        let goal1 = publisher_symbols.intern("goal_d1");
        let base = publisher_symbols.intern("base");
        let mut receiver_symbols = SymbolTable::new();
        let receiver_goal0 = receiver_symbols.intern("goal_d0");
        let receiver_goal1 = receiver_symbols.intern("goal_d1");
        let receiver_base = receiver_symbols.intern("other_base");
        let mut ids = ClauseIdGen::new();
        let chain = vec![
            Clause::new(
                ids.next(),
                vec![Literal::pos(Atom::eq(
                    Term::constant(base),
                    Term::constant(goal0),
                ))],
                ClauseSource::Introduced {
                    symbol: goal0,
                    parents: smallvec::SmallVec::new(),
                },
            ),
            Clause::new(
                ids.next(),
                vec![Literal::pos(Atom::eq(
                    Term::app(goal0, vec![]),
                    Term::constant(goal1),
                ))],
                ClauseSource::Introduced {
                    symbol: goal1,
                    parents: smallvec::SmallVec::new(),
                },
            ),
        ];
        let symbol_names = publisher_symbols
            .iter_names()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut mapping = symbol_names
            .iter()
            .map(|name| receiver_symbols.intern(name))
            .collect::<Vec<_>>();
        let existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
        let existing_definitions = vec![(
            ClauseId(99),
            receiver_goal0,
            Clause::new(
                ClauseId(99),
                vec![Literal::pos(Atom::eq(
                    Term::constant(receiver_base),
                    Term::constant(receiver_goal0),
                ))],
                ClauseSource::Introduced {
                    symbol: receiver_goal0,
                    parents: smallvec::SmallVec::new(),
                },
            ),
        )];
        isolate_shared_introduced_symbols(
            &chain,
            &symbol_names,
            &existing_names,
            &existing_definitions,
            &mut receiver_symbols,
            &mut mapping,
        );
        assert_ne!(mapping[goal0.index() as usize], receiver_goal0);
        assert_ne!(mapping[goal1.index() as usize], receiver_goal1);
    }

    fn input_clause(
        id_gen: &mut ClauseIdGen,
        lits: Vec<Literal>,
        name: &str,
        role: &str,
    ) -> Clause {
        Clause::new(
            id_gen.next(),
            lits,
            ClauseSource::Input {
                name: name.into(),
                role: role.into(),
            },
        )
    }

    #[test]
    fn prove_p_and_not_p() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax1",
            "axiom",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
            "ax2",
            "axiom",
        );

        let mut state = crate::state::SearchState::new(
            vec![c1, c2],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig::default();
        let result = search(&mut state, &config);
        assert!(matches!(result, SearchResult::Refutation(..)));
    }

    #[test]
    fn high_arity_resolution_refutes_and_replays() {
        for arity in [255, 256, 257, 512] {
            let mut symbols = SymbolTable::new();
            let p = symbols.intern("p");
            let q = symbols.intern("q");
            let f = symbols.intern("f");
            let a = symbols.intern("a");
            let term = Term::app(f, vec![Term::constant(a); arity]);
            let mut ids = ClauseIdGen::new();
            let clauses = vec![
                input_clause(
                    &mut ids,
                    vec![
                        Literal::pos(Atom::pred(p, vec![Term::var(0)])),
                        Literal::pos(Atom::pred(q, vec![Term::var(0)])),
                    ],
                    "c",
                    "axiom",
                ),
                input_clause(
                    &mut ids,
                    vec![Literal::neg(Atom::pred(p, vec![term.clone()]))],
                    "np",
                    "axiom",
                ),
                input_clause(
                    &mut ids,
                    vec![Literal::neg(Atom::pred(q, vec![term]))],
                    "nq",
                    "axiom",
                ),
            ];
            let mut state = SearchState::new(
                clauses,
                ids,
                Arc::new(SymbolConfig::default()),
                Arc::new(symbols),
                false,
            );
            let config = SearchConfig {
                time_limit: std::time::Duration::from_secs(2),
                max_term_weight: None,
                use_avatar: false,
                lrs_policy: crate::LrsPolicy::Disabled,
                ..Default::default()
            };
            let SearchResult::Refutation(_, proof) = search(&mut state, &config) else {
                panic!("arity {arity} must refute");
            };
            let term = format!("f({})", vec!["a"; arity].join(","));
            let problem = format!(
                "cnf(c,axiom,p(X)|q(X)). cnf(np,axiom,~p({term})). cnf(nq,axiom,~q({term}))."
            );
            let verdict = mrs_proof_kernel::verify_strict(
                &mrs_tptp::parse_tptp(&problem).unwrap(),
                &mrs_tptp::parse_tptp(&proof).unwrap(),
                Default::default(),
            );
            assert_eq!(
                verdict,
                mrs_proof_kernel::KernelVerdict::Certified,
                "arity {arity}"
            );
        }
    }

    #[test]
    fn prove_socrates() {
        let mut syms = SymbolTable::new();
        let human = syms.intern("human");
        let mortal = syms.intern("mortal");
        let socrates = syms.intern("socrates");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(human, vec![Term::var(0)])),
                Literal::pos(Atom::pred(mortal, vec![Term::var(0)])),
            ],
            "ax1",
            "axiom",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                human,
                vec![Term::constant(socrates)],
            ))],
            "ax2",
            "axiom",
        );
        let c3 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                mortal,
                vec![Term::constant(socrates)],
            ))],
            "goal",
            "negated_conjecture",
        );

        let mut state = crate::state::SearchState::new(
            vec![c1, c2, c3],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig::default();
        let result = search(&mut state, &config);
        assert!(matches!(result, SearchResult::Refutation(..)));
    }

    #[test]
    fn saturates_on_satisfiable_ground() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax1",
            "axiom",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
            "ax2",
            "axiom",
        );

        let mut state = crate::state::SearchState::new(
            vec![c1, c2],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(mrs_core::SymbolTable::new()),
            true,
        );
        let config = SearchConfig::default();
        let result = search(&mut state, &config);
        assert!(matches!(result, SearchResult::GaveUp));
    }

    #[test]
    fn ordered_saturation_is_demoted_to_gave_up() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();
        let clause = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax",
            "axiom",
        );

        let mut state = crate::state::SearchState::new(
            vec![clause],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms),
            false,
        );
        let config = SearchConfig {
            ordered_inferences: true,
            ..SearchConfig::default()
        };
        assert!(matches!(search(&mut state, &config), SearchResult::GaveUp));
    }

    /// A small ground problem whose queues genuinely drain: the search runs to
    /// the end of the unprocessed set and leaves it empty.
    fn drained_search_state(use_avatar: bool) -> crate::state::SearchState {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();
        let clauses = vec![
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
                "ax1",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
                "ax2",
                "axiom",
            ),
        ];
        crate::state::SearchState::new(
            clauses,
            id_gen,
            std::sync::Arc::new(SymbolConfig::default()),
            std::sync::Arc::new(syms),
            use_avatar,
        )
    }

    /// UI-9: `GoalDirected` must not be able to end the search early, and an
    /// end-of-search verdict from the ordinary loop is never a positive one.
    ///
    /// The goal queue holds an entry for every active clause, so
    /// `select` returns `None` only when the whole set is empty; this runs the
    /// full loop under that selector and checks both halves of that claim —
    /// the set really drained, and the run is reported as `GaveUp`, never
    /// `Saturated`.
    #[test]
    fn goal_directed_end_of_search_is_never_a_positive_verdict() {
        for use_avatar in [false, true] {
            for sos_depth in [u32::MAX, 100] {
                let mut state = drained_search_state(use_avatar);
                let config = SearchConfig {
                    selection: crate::SelectionStrategy::GoalDirected(10),
                    sos_depth,
                    ..SearchConfig::default()
                };
                let result = search(&mut state, &config);
                assert!(
                    state.stats.processed > 0,
                    "the search did not run (use_avatar={use_avatar}, sos_depth={sos_depth})",
                );
                assert!(
                    state.unprocessed.is_empty(),
                    "GoalDirected left {} clause(s) unprocessed (use_avatar={use_avatar}, \
                     sos_depth={sos_depth})",
                    state.unprocessed.active_count(),
                );
                assert!(
                    matches!(result, SearchResult::GaveUp),
                    "expected GaveUp, got {result:?} (use_avatar={use_avatar}, sos_depth={sos_depth})"
                );
            }
        }
    }

    /// The same guarantee for every other selector, so a future queue change
    /// cannot make some other strategy the one that truncates its own search.
    #[test]
    fn end_of_search_is_never_a_positive_verdict_for_any_selector() {
        let selectors = [
            crate::SelectionStrategy::Fifo,
            crate::SelectionStrategy::SmallestFirst,
            crate::SelectionStrategy::AgeWeight(5),
            crate::SelectionStrategy::GoalDirected(10),
            crate::SelectionStrategy::GoalDirected(0),
            crate::SelectionStrategy::MlGuided {
                ratio: 5,
                alpha: 0.3,
            },
            crate::SelectionStrategy::MultiQueue(vec![
                (crate::select::QueueType::Goal, 3),
                (crate::select::QueueType::Unit, 1),
                (crate::select::QueueType::Age, 1),
            ]),
        ];
        for selection in selectors {
            let mut state = drained_search_state(false);
            let config = SearchConfig {
                selection: selection.clone(),
                ..SearchConfig::default()
            };
            let result = search(&mut state, &config);
            assert!(
                state.unprocessed.is_empty(),
                "{selection:?} left {} clause(s) unprocessed",
                state.unprocessed.active_count(),
            );
            assert!(
                matches!(result, SearchResult::GaveUp | SearchResult::Timeout),
                "{selection:?} produced a definitive verdict from an incomplete search: {result:?}"
            );
        }
    }

    #[test]
    fn pel27_literal_selection_all() {
        use crate::{LiteralSelection, SelectionStrategy};

        let mut syms = SymbolTable::new();
        let f_sym = syms.intern("f");
        let g_sym = syms.intern("g");
        let h_sym = syms.intern("h");
        let i_sym = syms.intern("i");
        let j_sym = syms.intern("j");
        let sk1 = syms.intern("sk_ax1_0");
        let sk2 = syms.intern("sk_goal_0");
        let mut id_gen = ClauseIdGen::new();

        let clauses = vec![
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(f_sym, vec![Term::constant(sk1)]))],
                "ax1_0",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::neg(Atom::pred(g_sym, vec![Term::constant(sk1)]))],
                "ax1_1",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(f_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(h_sym, vec![Term::var(0)])),
                ],
                "ax2",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(j_sym, vec![Term::var(0)])),
                    Literal::neg(Atom::pred(i_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(f_sym, vec![Term::var(0)])),
                ],
                "ax3",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(h_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(g_sym, vec![Term::var(0)])),
                    Literal::neg(Atom::pred(i_sym, vec![Term::var(1)])),
                    Literal::neg(Atom::pred(h_sym, vec![Term::var(1)])),
                ],
                "ax4",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(j_sym, vec![Term::constant(sk2)]))],
                "goal_0",
                "negated_conjecture",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(i_sym, vec![Term::constant(sk2)]))],
                "goal_1",
                "negated_conjecture",
            ),
        ];

        let mut state = crate::state::SearchState::new(
            clauses.clone(),
            id_gen.clone(),
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms.clone()),
            true,
        );
        let config = SearchConfig {
            time_limit: std::time::Duration::from_secs(5),
            selection: SelectionStrategy::AgeWeight(5),
            literal_selection: LiteralSelection::All,
            ordering: TermOrdering::KBO,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        assert!(
            matches!(result, SearchResult::Refutation(..)),
            "Expected refutation with All selection, got {:?}",
            result
        );
    }

    /// Soundness regression test: a trivial contradiction produced by forward
    /// demodulation under AVATAR assumptions must NOT cause a global Refutation
    /// without first consulting the AVATAR SAT solver.
    #[test]
    fn avatar_forward_demod_no_false_refutation() {
        use crate::{LiteralSelection, SelectionStrategy};

        let mut syms = SymbolTable::new();
        let f_sym = syms.intern("f");
        let a_sym = syms.intern("a");
        let q_sym = syms.intern("q");
        let mut id_gen = ClauseIdGen::new();

        let a = Term::constant(a_sym);
        let fa = Term::app(f_sym, vec![a.clone()]);

        let clause_a = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::eq(fa.clone(), a.clone())),
                Literal::pos(Atom::pred(q_sym, vec![a.clone()])),
            ],
            "ax1",
            "axiom",
        );

        let clause_b = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::eq(fa.clone(), a.clone()))],
            "ax2",
            "axiom",
        );

        let mut state = crate::state::SearchState::new(
            vec![clause_a, clause_b],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(mrs_core::SymbolTable::new()),
            true,
        );
        let config = SearchConfig {
            time_limit: std::time::Duration::from_secs(5),
            selection: SelectionStrategy::AgeWeight(5),
            literal_selection: LiteralSelection::All,
            ordering: TermOrdering::KBO,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        assert!(
            !matches!(result, SearchResult::Refutation(..)),
            "Soundness bug: got false Refutation for a satisfiable problem (expected Saturated)"
        );
    }

    #[test]
    fn pel27_literal_selection_all_negative() {
        use crate::{LiteralSelection, SelectionStrategy};

        let mut syms = SymbolTable::new();
        let f_sym = syms.intern("f");
        let g_sym = syms.intern("g");
        let h_sym = syms.intern("h");
        let i_sym = syms.intern("i");
        let j_sym = syms.intern("j");
        let sk1 = syms.intern("sk_ax1_0");
        let sk2 = syms.intern("sk_goal_0");
        let mut id_gen = ClauseIdGen::new();

        let clauses = vec![
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(f_sym, vec![Term::constant(sk1)]))],
                "ax1_0",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::neg(Atom::pred(g_sym, vec![Term::constant(sk1)]))],
                "ax1_1",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(f_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(h_sym, vec![Term::var(0)])),
                ],
                "ax2",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(j_sym, vec![Term::var(0)])),
                    Literal::neg(Atom::pred(i_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(f_sym, vec![Term::var(0)])),
                ],
                "ax3",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![
                    Literal::neg(Atom::pred(h_sym, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(g_sym, vec![Term::var(0)])),
                    Literal::neg(Atom::pred(i_sym, vec![Term::var(1)])),
                    Literal::neg(Atom::pred(h_sym, vec![Term::var(1)])),
                ],
                "ax4",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(j_sym, vec![Term::constant(sk2)]))],
                "goal_0",
                "negated_conjecture",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(i_sym, vec![Term::constant(sk2)]))],
                "goal_1",
                "negated_conjecture",
            ),
        ];

        let mut state = crate::state::SearchState::new(
            clauses,
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig {
            time_limit: std::time::Duration::from_secs(5),
            selection: SelectionStrategy::AgeWeight(5),
            literal_selection: LiteralSelection::AllNegative,
            ordering: TermOrdering::KBO,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        let _ = result;
    }

    #[test]
    fn initial_empty_clause() {
        let mut id_gen = ClauseIdGen::new();
        let c = Clause::new(
            id_gen.next(),
            vec![],
            ClauseSource::Input {
                name: "empty".into(),
                role: "axiom".into(),
            },
        );
        let mut state = crate::state::SearchState::new(
            vec![c],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(mrs_core::SymbolTable::new()),
            true,
        );
        let config = SearchConfig::default();
        let result = search(&mut state, &config);
        assert!(matches!(result, SearchResult::Refutation(..)));
    }

    /// Regression for the EPR false-`Satisfiable` bug (SYN861/862/866): an
    /// unsatisfiable, all-positive-containing EPR clause set must REFUTE (not
    /// saturate) under `ordered_inferences = true`, including with the
    /// `MaxNegativeOrMaxPositive` selection that exposed the maximal-literal
    /// intersection bug. A premature `Saturated` here would mean the prover
    /// could emit a false `Satisfiable` on an unsatisfiable problem.
    #[test]
    fn ordered_inferences_refutes_all_positive_epr_unsat() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        // p(a) | q(a) , ~p(a) , ~q(a)  — unsatisfiable.
        let c1 = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
            ],
            "ax1",
            "axiom",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
            "ax2",
            "axiom",
        );
        let c3 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(q, vec![Term::constant(a)]))],
            "ax3",
            "axiom",
        );

        let mut state = crate::state::SearchState::new(
            vec![c1, c2, c3],
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig {
            literal_selection: crate::LiteralSelection::MaxNegativeOrMaxPositive,
            ordered_inferences: true,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        assert!(
            matches!(result, SearchResult::Refutation(..)),
            "ordered_inferences must not cause premature saturation on \
             unsatisfiable all-positive EPR clauses (got {result:?})"
        );
    }

    /// A wide clause must not stall the search inside the new-clause
    /// simplification pipeline. Regresses the EPS/HWV042-1 hang, where a
    /// 202-literal ground clause made one given-clause iteration take minutes
    /// because subsumption resolution rebuilt a modified copy of the target
    /// for every literal against every candidate.
    #[test]
    fn wide_clause_search_terminates_and_does_not_refute() {
        let mut syms = SymbolTable::new();
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        // A wide disjunction of distinct ground atoms: no pair of literals
        // unifies, so this is satisfiable and must never be refuted.
        let wide: Vec<Literal> = (0..60)
            .map(|i| {
                let p = syms.intern(&format!("p{i}"));
                Literal::pos(Atom::pred(p, vec![Term::constant(a)]))
            })
            .collect();
        let clauses = vec![input_clause(&mut id_gen, wide, "wide", "axiom")];

        let mut state = crate::state::SearchState::new(
            clauses,
            id_gen.clone(),
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(syms.clone()),
            false,
        );
        let config = SearchConfig {
            time_limit: Duration::from_secs(5),
            ..SearchConfig::default()
        };
        let started = std::time::Instant::now();
        let result = search(&mut state, &config);
        assert!(
            !matches!(result, SearchResult::Refutation(..)),
            "a satisfiable ground input must not be refuted, got {:?}",
            result
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "search must respect its time limit, took {:?}",
            started.elapsed()
        );
    }

    /// The subsumption-resolution width bound is config driven, and a wide
    /// clause is exempt from the check when the bound is disabled.
    #[test]
    fn subsumption_resolution_width_bound_is_configurable() {
        assert_eq!(
            SearchConfig::default().max_subsumption_resolution_literals,
            Some(20)
        );

        let sr_width_ok = |width: usize, max: Option<usize>| max.is_none_or(|m| width <= m);
        assert!(sr_width_ok(20, Some(20)));
        assert!(!sr_width_ok(21, Some(20)));
        assert!(sr_width_ok(10_000, None));
    }

    /// Condensation is quadratic in clause width with a backtracking subsumption
    /// test per literal pair, so it is bounded the same way. The bound must be
    /// configurable and must not reject narrow clauses.
    #[test]
    fn condensation_width_bound_is_configurable() {
        assert_eq!(SearchConfig::default().max_condensation_literals, Some(10));

        let condense_allowed = |width: usize, max: Option<usize>| max.is_none_or(|m| width <= m);
        assert!(condense_allowed(10, Some(10)));
        assert!(!condense_allowed(11, Some(10)));
        assert!(condense_allowed(1_000, None));
    }

    #[test]
    fn in_place_backward_demodulation_rewrites_processed_clause() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");
        let mut id_gen = ClauseIdGen::new();

        // c1: f(a) != b
        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
            "ax1",
            "axiom",
        );
        // c2: a = c
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(c)))],
            "ax2",
            "axiom",
        );
        // c3: f(c) = b
        let c3 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(c)]),
                Term::constant(b),
            ))],
            "ax3",
            "axiom",
        );

        let mut ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();
        let max_idx = f.index().max(a.index()).max(b.index()).max(c.index()) as usize;
        ordering_cfg.weights = vec![1; max_idx + 1];
        ordering_cfg.weights[a.index() as usize] = 3;
        ordering_cfg.weights[c.index() as usize] = 1;

        let mut state = crate::state::SearchState::new(
            vec![c1, c2, c3],
            id_gen,
            std::sync::Arc::new(ordering_cfg),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig {
            ordering: TermOrdering::KBO,
            selection: crate::SelectionStrategy::Fifo,
            literal_selection: crate::LiteralSelection::All,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        assert!(
            matches!(result, SearchResult::Refutation(..)),
            "in-place backward demodulation should refute f(a)!=b, a=c, f(c)=b (got {result:?})"
        );
    }

    #[test]
    fn demodulated_given_clause_backward_sr_empty_extracts_complete_proof() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let g = syms.intern("g");
        let h = syms.intern("h");
        let a = syms.intern("a");
        let c = syms.intern("c");
        let mut id_gen = ClauseIdGen::new();

        // c1: f(a) != g(a) (processed first, enters processed set)
        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::app(g, vec![Term::constant(a)]),
            ))],
            "goal",
            "negated_conjecture",
        );
        // c2: h(c) = f(a) (processed second, enters processed set and demod index)
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(h, vec![Term::constant(c)]),
                Term::app(f, vec![Term::constant(a)]),
            ))],
            "rewrite",
            "axiom",
        );
        // c3: h(c) = g(a) (processed third, forward-demodulated by c2 to f(a) = g(a).
        // f(a) = g(a) is KBO-incomparable with equal weights, so backward demodulation
        // cannot orient it, but backward subsumption resolution simplifies c1 to $false).
        let c3 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(h, vec![Term::constant(c)]),
                Term::app(g, vec![Term::constant(a)]),
            ))],
            "subsumer_raw",
            "axiom",
        );

        let mut ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();
        let max_idx = h
            .index()
            .max(f.index())
            .max(g.index())
            .max(a.index())
            .max(c.index()) as usize;
        ordering_cfg.weights = vec![1; max_idx + 1];
        ordering_cfg.weights[h.index() as usize] = 5;

        let mut state = crate::state::SearchState::new(
            vec![c1, c2, c3],
            id_gen,
            std::sync::Arc::new(ordering_cfg),
            std::sync::Arc::new(syms),
            true,
        );
        let config = SearchConfig {
            ordering: TermOrdering::KBO,
            selection: crate::SelectionStrategy::Fifo,
            literal_selection: crate::LiteralSelection::All,
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        match result {
            SearchResult::Refutation(empty_id, tstp) => {
                assert_ne!(empty_id.0, 0);
                assert!(!tstp.is_empty(), "proof text should not be empty");
                assert!(
                    tstp.contains("subsumption_resolution"),
                    "proof should cite subsumption_resolution: {tstp}"
                );
                assert!(
                    tstp.contains("demodulation"),
                    "proof should cite demodulation: {tstp}"
                );
                assert!(
                    tstp.contains("$false"),
                    "proof should contain empty clause $false: {tstp}"
                );
            }
            other => panic!("expected Refutation, got {other:?}"),
        }
    }

    #[test]
    fn resource_ceiling_triggers_graceful_resource_out() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let mut id_gen = ClauseIdGen::new();
        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![]))],
            "ax1",
            "axiom",
        );
        let ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();

        let mut state = crate::state::SearchState::new(
            vec![c1],
            id_gen,
            std::sync::Arc::new(ordering_cfg),
            std::sync::Arc::new(syms),
            false,
        );

        // Ceiling with max_memory_mb: Some(0) triggers immediately
        let mut config = SearchConfig::default();
        config.resource_limits.max_memory_mb = Some(0);
        let result = search(&mut state, &config);
        assert!(
            matches!(result, SearchResult::ResourceOut(_)),
            "watchdog should trigger ResourceOut when memory limit is exceeded (got {result:?})"
        );
    }

    #[test]
    fn processed_limit_is_enforced_between_lrs_prune_epochs() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let mut id_gen = ClauseIdGen::new();
        let clauses = vec![
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(p, vec![]))],
                "p",
                "axiom",
            ),
            input_clause(
                &mut id_gen,
                vec![Literal::pos(Atom::pred(q, vec![]))],
                "q",
                "axiom",
            ),
        ];
        let mut state = crate::state::SearchState::new(
            clauses,
            id_gen,
            std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
            std::sync::Arc::new(symbols),
            false,
        );
        let mut config = SearchConfig {
            time_limit: Duration::from_secs(5),
            ..SearchConfig::default()
        };
        config.resource_limits.max_processed = Some(1);
        config.lrs_policy = crate::LrsPolicy::FixedIterations { budget: 1_000 };
        let result = search(&mut state, &config);
        assert!(matches!(
            result,
            SearchResult::ResourceOut(crate::ResourceReason::MaxProcessed { processed: 1, .. })
        ));
        assert_eq!(state.stats.processed, 1);
    }

    /// Builds the three-clause "theoremhood" fragment of TPTP's LCL domain, in
    /// the shape `LCL978+1` clausifies to: the axiom schema `a5`, the
    /// detachment rule, and a lone negated-conjecture unit. This is the shape on
    /// which a set-of-support restriction admits no inference at all.
    fn cd_fragment(symbols: &mut SymbolTable, id_gen: &mut ClauseIdGen) -> Vec<Clause> {
        let p = symbols.intern("p");
        let imp = symbols.intern("imp");
        let not = symbols.intern("not");
        let (a, b, c) = (Term::var(0), Term::var(1), Term::var(2));
        let (d, e) = (Term::var(3), Term::var(4));
        let axiom_arg = Term::app(
            imp,
            vec![
                Term::app(
                    imp,
                    vec![
                        a.clone(),
                        Term::app(
                            imp,
                            vec![
                                Term::app(imp, vec![Term::app(not, vec![a.clone()]), b.clone()]),
                                c.clone(),
                            ],
                        ),
                    ],
                ),
                Term::app(
                    imp,
                    vec![
                        d.clone(),
                        Term::app(
                            imp,
                            vec![
                                Term::app(
                                    imp,
                                    vec![
                                        Term::app(not, vec![e.clone()]),
                                        Term::app(imp, vec![c.clone(), e.clone()]),
                                    ],
                                ),
                                Term::app(imp, vec![a.clone(), d.clone()]),
                            ],
                        ),
                    ],
                ),
            ],
        );
        let rule_arg = Term::app(imp, vec![Term::var(0), Term::var(1)]);
        let goal_arg = {
            let (s0, s1, s2) = (
                Term::constant(symbols.intern("sk0")),
                Term::constant(symbols.intern("sk1")),
                Term::constant(symbols.intern("sk2")),
            );
            Term::app(
                imp,
                vec![
                    Term::app(imp, vec![s0.clone(), s1.clone()]),
                    Term::app(
                        imp,
                        vec![
                            Term::app(imp, vec![s1.clone(), s2.clone()]),
                            Term::app(imp, vec![s0, s2]),
                        ],
                    ),
                ],
            )
        };
        vec![
            Clause::new(
                id_gen.next(),
                vec![Literal::pos(Atom::pred(p, vec![axiom_arg]))],
                ClauseSource::Input {
                    name: "a5".into(),
                    role: "axiom".into(),
                },
            )
            .with_distance(100),
            Clause::new(
                id_gen.next(),
                vec![
                    Literal::neg(Atom::pred(p, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(p, vec![Term::var(1)])),
                    Literal::neg(Atom::pred(p, vec![rule_arg])),
                ],
                ClauseSource::Input {
                    name: "condensed_detachment".into(),
                    role: "axiom".into(),
                },
            )
            .with_distance(100),
            Clause::new(
                id_gen.next(),
                vec![Literal::neg(Atom::pred(p, vec![goal_arg]))],
                ClauseSource::Input {
                    name: "prove_cn_1".into(),
                    role: "negated_conjecture".into(),
                },
            )
            .with_distance(0),
        ]
    }

    /// A set-of-support restriction that blocks every inference the input can
    /// make is not focusing the search, it is ending it, and must be released.
    ///
    /// This is the `LCL978+1` shape: with the single-negative literal selection
    /// `casc_fne` installs, the detachment rule's only selected literal is
    /// `~p(X => Y)`, and the only clause it unifies with is the axiom schema —
    /// both at the axiom distance. With the restriction in place the search
    /// reports `processed=3 generated=0 GaveUp` in 71 ms.
    #[test]
    fn sos_that_blocks_all_input_inference_is_released() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let clauses = cd_fragment(&mut symbols, &mut id_gen);
        let mut state = SearchState::new(
            clauses,
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        let input_ids: Vec<_> = state.unprocessed.iter().collect();
        assert_eq!(input_ids.len(), 3);
        assert!(
            sos_blocks_every_input_inference(
                &mut state,
                &input_ids,
                100,
                &LiteralSelection::MaxNegative
            ),
            "the LCL fragment admits only axiom-side inferences, so the \
             set-of-support gate blocks all of them"
        );
    }

    /// The escape hatch must not fire when the support set can still reach an
    /// inference, so the restriction keeps doing its job.
    #[test]
    fn sos_is_kept_when_the_support_set_can_reach_an_inference() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let clauses = cd_fragment(&mut symbols, &mut id_gen);
        let mut state = SearchState::new(
            clauses,
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        // Mark the detachment rule goal-connected: the restricted search can now
        // resolve it, so the restriction is doing its job and must stay.
        for clause in state.clause_store.values_mut() {
            if clause.literals.len() == 3 {
                clause.distance = 0;
            }
        }
        let input_ids: Vec<_> = state.unprocessed.iter().collect();
        assert!(!sos_blocks_every_input_inference(
            &mut state,
            &input_ids,
            100,
            &LiteralSelection::MaxNegative
        ));
    }

    /// A support set that no input clause falls into cannot restrict anything,
    /// only block; that is the degenerate case as well.
    #[test]
    fn sos_with_an_empty_support_set_is_released() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let clauses = cd_fragment(&mut symbols, &mut id_gen);
        let mut state = SearchState::new(
            clauses,
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        for clause in state.clause_store.values_mut() {
            clause.distance = 100;
        }
        let input_ids: Vec<_> = state.unprocessed.iter().collect();
        assert!(sos_blocks_every_input_inference(
            &mut state,
            &input_ids,
            100,
            &LiteralSelection::MaxNegative
        ));
    }

    /// A large input must not make the pre-flight quadratic.
    ///
    /// The bug this pins was an all-pairs enumeration of the post-clausification
    /// clause set: `SWX070+1` has 148 FOF axioms and 105 772 clauses, which is
    /// ~1.1x10^10 pairs, and the pre-flight runs before the given-clause loop so
    /// it has no deadline check and prints nothing. The run just stopped emitting
    /// lines after `% Problem:` and was killed by the harness.
    ///
    /// Many disjoint predicate symbols make that quadratic blowup visible while
    /// keeping the test fast: a pairwise scan would do ~n^2 unify attempts, while
    /// the predicate-indexed pass does none, because no two literals share a
    /// predicate symbol. The time bound is therefore a regression guard, not the
    /// property under test — the verdict is.
    #[test]
    fn sos_preflight_is_not_quadratic_in_the_clause_count() {
        const CLAUSES: usize = 4_000;

        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let mut clauses = Vec::with_capacity(CLAUSES);
        // Each clause gets its own predicate symbol and remains outside the
        // support set. The indexed scan therefore has no candidate pairs; a
        // clause-pair scan would still examine every pair in Pass A and B.
        for i in 0..CLAUSES {
            let p = symbols.intern(&format!("p{i}_{i}"));
            let mut clause = input_clause(
                &mut id_gen,
                vec![
                    Literal::pos(Atom::pred(p, vec![])),
                    Literal::neg(Atom::pred(p, vec![])),
                ],
                &format!("p{i}"),
                "axiom",
            );
            clause.distance = 100;
            clauses.push(clause);
        }
        let ids: Vec<_> = clauses.iter().map(|c| c.id).collect();
        let mut state = SearchState::new(
            clauses,
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );

        let started = std::time::Instant::now();
        // No two clauses share a predicate, so the input admits no inference
        // and the gate reports that there is nothing for SOS to block.
        assert!(
            !sos_blocks_every_input_inference(&mut state, &ids, 50, &LiteralSelection::All),
            "a set with no complementary literals should admit no inference"
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "pre-flight took {:?} over {CLAUSES} clauses; it is quadratic again",
            started.elapsed()
        );
    }

    /// The verdict must match the all-pairs definition on inputs where both can
    /// be run.
    ///
    /// Candidate generation uses a predicate index. Its result is asserted
    /// against a brute-force all-pairs reference so a future optimization
    /// cannot quietly change what the gate decides.
    #[test]
    fn sos_verdict_matches_an_all_pairs_reference() {
        // Exercise the four meaningful cases: support-connected inference,
        // only out-of-support inference, no inference, and a support clause
        // isolated alongside unrelated out-of-support inferences.
        let expected = [false, true, false, true];
        for (case, expected) in expected.into_iter().enumerate() {
            let mut symbols = SymbolTable::new();
            let mut id_gen = ClauseIdGen::new();
            // `p`/`q` and `r`/`s` are complementary pairs; `t` has no
            // complementary partner.
            let p = symbols.intern("p");
            let r = symbols.intern("r");
            let s = symbols.intern("s");
            let t = symbols.intern("t");
            let mut next_name = 0usize;
            let mut clause =
                |sym_pos: SymbolId, sym_neg: SymbolId, dist: u32, positive_first: bool| {
                    let pos = Literal::pos(Atom::pred(sym_pos, vec![]));
                    let neg = Literal::neg(Atom::pred(sym_neg, vec![]));
                    let lits = if positive_first {
                        vec![pos, neg]
                    } else {
                        vec![neg, pos]
                    };
                    next_name += 1;
                    let name = format!("c{next_name}");
                    let mut c = input_clause(&mut id_gen, lits, &name, "axiom");
                    c.distance = dist;
                    c
                };

            let clauses = match case {
                // A support-set negative p literal resolves with positive p.
                0 => vec![clause(r, p, 0, true), clause(p, s, 100, true)],
                // Inferences exist, but both complementary literals are outside
                // the support set.
                1 => vec![clause(r, p, 100, true), clause(p, s, 100, true)],
                // No complementary selected literals exist.
                2 => vec![clause(p, p, 0, true), clause(r, r, 100, true)],
                // Support clause is isolated while unrelated non-support
                // clauses still resolve with each other.
                _ => vec![
                    clause(t, t, 0, true),
                    clause(r, p, 100, true),
                    clause(p, s, 100, true),
                ],
            };
            let ids: Vec<_> = clauses.iter().map(|c| c.id).collect();

            let mut state = SearchState::new(
                clauses,
                id_gen,
                Arc::new(SymbolConfig::default()),
                Arc::new(symbols),
                false,
            );

            let selection = LiteralSelection::All;
            let got = sos_blocks_every_input_inference(&mut state, &ids, 100, &selection);
            let want = all_pairs_reference(&mut state, &ids, 100, &selection);
            assert_eq!(got, want, "case {case}");
            assert_eq!(got, expected, "unexpected verdict for case {case}");
        }
    }

    #[test]
    fn max_lcomplex_resolution_adds_only_active_maximal_positive_from_literals() {
        use mrs_core::term_bank::TermBank;

        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let mut id_gen = ClauseIdGen::new();
        let given = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
            "given",
            "axiom",
        );
        // The two p-atoms are incomparable maximal literals. MaxLComplex
        // selects the negative at index 0, but its positive maximal literal at
        // index 1 must still be available as an active "from" literal.
        let partner = input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(p, vec![Term::var(0)])),
                Literal::pos(Atom::pred(p, vec![Term::var(1)])),
            ],
            "partner",
            "axiom",
        );
        let mut bank = TermBank::new();
        let given = bank.clause_from_legacy(&given);
        let partner = bank.clause_from_legacy(&partner);
        let strategy = LiteralSelection::MaxLComplex;
        let ordering = TermOrdering::KBO;

        let given_sel = selected_literals_for_search(&given, &strategy, &ordering, &mut bank);
        let partner_base = selected_literals_for_search(&partner, &strategy, &ordering, &mut bank);
        assert_eq!(given_sel, vec![0]);
        assert_eq!(partner_base, vec![0]);

        let blocked = resolution::resolve_selected_id_until(
            &given,
            &partner,
            &mut bank,
            &mut id_gen,
            Some(&given_sel),
            Some(&partner_base),
            &Default::default(),
            &Default::default(),
            None,
        );
        assert!(blocked.is_empty());

        let with_asymmetry = selected_literals_max_lcomplex_for_resolution_partner_id(
            &partner, &ordering, &mut bank,
        );
        assert_eq!(with_asymmetry, vec![0, 1]);
        let resolvents = resolution::resolve_selected_id_until(
            &given,
            &partner,
            &mut bank,
            &mut id_gen,
            Some(&given_sel),
            Some(&with_asymmetry),
            &Default::default(),
            &Default::default(),
            None,
        );
        assert_eq!(resolvents.len(), 1);
        assert!(matches!(
            &resolvents[0].witness,
            Some(mrs_core::witness::ProofWitness::Resolution {
                lit_idx_right: 1,
                ..
            })
        ));
    }

    /// The pre-fix definition: every ordered pair, `true` only if some
    /// inference-capable pair has both parents outside the support set.
    fn all_pairs_reference(
        state: &mut SearchState,
        input_ids: &[mrs_core::clause::ClauseId],
        sos_depth: u32,
        literal_selection: &LiteralSelection,
    ) -> bool {
        let clauses: Vec<IdClause> = input_ids
            .iter()
            .filter_map(|id| state.clause_store.get(id).cloned())
            .filter(|c| !c.is_empty())
            .collect();
        if clauses.is_empty() {
            return false;
        }
        let selections: Vec<Vec<usize>> = clauses
            .iter()
            .map(|c| selected_literals_id(c, literal_selection, &state.term_bank))
            .collect();
        let mut any_inference_at_all = false;
        for i in 0..clauses.len() {
            for j in (i + 1)..clauses.len() {
                if !pair_can_resolve(
                    &clauses[i],
                    &selections[i],
                    &clauses[j],
                    &selections[j],
                    state,
                ) {
                    continue;
                }
                any_inference_at_all = true;
                if clauses[i].distance < sos_depth || clauses[j].distance < sos_depth {
                    return false;
                }
            }
        }
        any_inference_at_all
    }
}
