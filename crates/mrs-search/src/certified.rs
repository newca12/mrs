//! Bounded certification for the function-free EPR ordered-resolution fragment.
//!
//! This module deliberately certifies a small fragment instead of making a
//! completeness claim about the full given-clause engine.  The supported
//! fragment is:
//!
//! - function-free relational EPR clauses, exhaustively grounded over their
//!   finite constant domain (`Saturated` is enabled for this EPR fragment
//!   only; anything else fails closed as `GaveUp`);
//! - predicate atoms only (no equality);
//! - no AVATAR assertions or formula-level search nodes;
//! - KBO (with a validated positive-weight, total precedence) or LPO (with a
//!   validated total precedence), applied in that implementation order; and
//! - no pruning or heuristic simplification.
//!
//! For that finite fragment, ordered resolution cannot introduce new terms or
//! atoms.  We compute both the ordered closure and an independent unrestricted
//! ground-resolution closure (the double-closure reference is retained by
//! design and is not replaced by a trace replay of the given-clause loop).
//! A positive result is returned only when both closures agree: either both
//! derive the empty clause (refutation) or both saturate without it.  If the
//! ordered closure ever disagrees with the unrestricted reference,
//! certification fails closed.

use std::collections::HashMap as StdHashMap;
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::{CompletenessWitness, HashSet, SearchResult, SearchStats, TermOrdering};
use mrs_calculus::ordering::{SymbolConfig, TermComparison};
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen, ClauseSource};
use mrs_core::formula::Atom;
use mrs_core::subst::Substitution;
use mrs_core::symbol::{SymbolId, SymbolTable};
use mrs_core::term::Term;
use mrs_core::term_bank::TermBank;
use mrs_index::literal_index::LiteralIndex;

mod closure;
use closure::*;
mod grounding;
use grounding::*;

/// Resource caps for the bounded certifier. `MAX_ATOMS` and
/// `MAX_GROUND_INSTANCES` bound Tier 1 (double ordered-resolution closure);
/// `TIER2_MAX_ATOMS` and `TIER2_MAX_GROUND_INSTANCES` bound Tier 2
/// (SAT-backed satisfiability via CaDiCaL, see `certified_sat`). `MAX_CLAUSES`
/// and `MAX_INFERENCES` bound Tier-1 closure memory and work after grounding,
/// and the per-run time limit bounds everything else. Anything beyond the
/// Tier-2 caps fails closed as `Limit`, never as saturation.
///
/// `TIER2_MAX_ATOMS` was raised from 16 384 to 400 000 in 2026-09, from
/// measurement rather than taste: with the routing fixed, the *atom* count
/// rather than the instance count became the binding limit on which
/// groundings reached the solver, and the atom set is not what costs memory
/// (the arena on a million-event UNSAT proof is). The instance cap is
/// unchanged at 2 000 000, which is what the exact `n^k` estimate refuses on;
/// raising it buys the 205-constant HWV problems at ~8 GB peak each.
const MAX_ATOMS: usize = 4096;
const MAX_CLAUSES: usize = 100_000;
/// Total literals in a Tier-1 closure, over the accumulated clause set.
///
/// `MAX_CLAUSES` counts clauses, which bounds nothing when the clauses are
/// wide: on HWV053-1 a wave derived 40 624 clauses averaging ~130 literals of
/// arity 86, and merging them into the index interned ~600M terms — 160 s of
/// the 165 s the run took against a 30 s budget, inside a loop with no
/// deadline check and no cap that could see it. A literal budget bounds the
/// actual work. Sized above the widest legitimate closure measured on the
/// 2026-09 casc-30 EPS corpus while keeping the term bank in the low hundreds
/// of MB.
const MAX_CLAUSE_LITERALS: usize = 8_000_000;
const MAX_INFERENCES: u64 = 1_000_000;
const MAX_GROUND_INSTANCES: usize = 500_000;
const TIER2_MAX_ATOMS: usize = 400_000;
/// Clause-count gate on the grounding, deliberately generous.
///
/// This is *not* the resource bound any more — the literal budget below is, and
/// it is the one that tracks memory. This count only has to be high enough not
/// to be the binding constraint on narrow clauses, where a 20M-clause grounding
/// is ~60M literals and therefore the literal cap refuses it on its own. Kept
/// finite so the estimate loop stays arithmetic and cannot be talked into
/// attempting an unbounded materialization.
const TIER2_MAX_GROUND_INSTANCES: usize = 20_000_000;
/// Total literals the grounding may materialize, as a static ceiling.
///
/// The instance count is the wrong unit, and measurably so: the same clause
/// count costs 6x more depending on clause width. From the 2026-09 casc-30 EPS
/// runs, peak resident bytes per materialized literal across four problems
/// spanning three orders of magnitude of instance count:
///
/// | instances | literals | peak MB | B/literal |
/// |---:|---:|---:|---:|
/// | 33 175 | 162 075 | 1 042 | — (under baseline) |
/// | 200 034 | 3 600 066 | 2 093 | ~293 |
/// | 1 897 273 | 6 208 833 | 3 565 | ~407 |
/// | 1 932 646 | 34 787 082 | 15 488 | ~407 |
///
/// so a clause-count cap cannot see the difference between a cheap grounding and
/// an expensive one. This is the budget the grounder actually enforces, and
/// [`GROUND_BYTES_PER_LITERAL`] turns it into a memory figure.
const MAX_GROUND_LITERALS: usize = 60_000_000;
/// Peak resident bytes per materialized ground literal.
///
/// Re-measured after the redundant equality-expansion copy was removed (see
/// `expand_for_certification`), stage by stage from `/proc/self/statm`:
///
/// | literals | rss after grounding | marginal B/literal |
/// |---:|---:|---:|
/// | 162 075 | 79 MB | ~439 (dominated by a fixed arena) |
/// | 3 600 066 | 680 MB | ~187 |
///
/// and the SAT stage adds ~108 B/literal on top of the grounding, so the
/// whole tier costs ~295 B/literal marginally. This constant is that with a
/// 1.3x margin. The margin direction matters: it is used to refuse *before*
/// allocating, so erring high costs a refused run and erring low costs an
/// out-of-memory kill that the harness records as a lost row. The margin was
/// worth re-deriving rather than keeping the pre-bypass figure, which was
/// measured with the extra copy in place and would have refused work this box
/// can do.
const GROUND_BYTES_PER_LITERAL: u64 = 384;
/// Tier-3 constant-subset search bounds: subset sizes, per-size try caps,
/// and the per-subset grounding cap. Subsets stay small so each Tier-1 run
/// is milliseconds; everything shares the run deadline.
const TIER3_MAX_SUBSET_SIZE: usize = 3;
const TIER3_MAX_SINGLETON_TRIES: usize = 200;
const TIER3_MAX_PAIR_TRIES: usize = 100;
const TIER3_MAX_TRIPLE_TRIES: usize = 30;
const TIER3_MAX_SUBSET_INSTANCES: usize = 50_000;
/// Literal counterpart of `TIER3_MAX_SUBSET_INSTANCES`, same reasoning: a
/// subset try is bounded by what it may materialize, and 50 000 clauses of the
/// width these corpora reach is several times its worth in bytes.
const TIER3_MAX_SUBSET_LITERALS: usize = 4_000_000;

/// Resident set size in MB, for stage-by-stage sizing telemetry.
///
/// Deliberately best-effort and allocation-free: it reads `/proc/self/statm`
/// and returns `None` if that is unreadable, so a platform without procfs loses
/// a number in a trace line and nothing else.
pub(crate) fn current_rss_mb() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096 / (1024 * 1024))
}

/// Diagnostic logging for certification sizing, gated on `TRACE_CERTIFY=1`.
/// Follows the `TRACE_LRS` / `TRACE_BCE` precedent: refusal reasons plus
/// the problem sizes that triggered them, so cap changes stay data-driven.
pub(crate) fn trace_certify(message: String) {
    if std::env::var_os("TRACE_CERTIFY").is_some() {
        eprintln!("[CERTIFY] {message}");
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CertificationFailure {
    Unsupported(&'static str),
    Limit(&'static str),
    OrderedClosureMismatch,
    /// Tier-2 SAT solving proved unsatisfiability: sound but uncertifiable
    /// in the SAT-only tier (no FRAT-to-TSTP elaborator). The router may
    /// still try Tier-3 subset search for a TSTP-ancestry refutation.
    Tier2Unsat,
}

pub(crate) struct CertifiedGroundReport {
    pub result: SearchResult,
    pub stats: SearchStats,
    pub tier: CertifiedTier,
}

/// Which certification tier produced a report. Surfaced as `cert_tier=`
/// telemetry so benchmark harnesses can attribute coverage without TRACE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CertifiedTier {
    /// Double ordered-resolution closure over a small grounding.
    One,
    /// SAT-backed satisfiability over a large grounding.
    Two,
    /// Constant-subset refutation for infeasible groundings.
    Three,
}

impl CertifiedTier {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            CertifiedTier::One => "1",
            CertifiedTier::Two => "2",
            CertifiedTier::Three => "3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClosureStatus {
    Saturated,
    Refuted,
}

#[derive(Debug)]
struct Closure {
    clauses: Vec<Clause>,
    status: ClosureStatus,
    inferences: u64,
}

/// The run-shaped limits a certification gets, kept together because they are
/// one decision made in one place: the caller resolves a wall clock, a worker
/// count and a memory allowance from the hardware mode, and the tiers below
/// have to agree on all three or the numbers in the refusal traces stop meaning
/// anything.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CertifyBudget {
    pub time_limit: Duration,
    /// Workers the closure may fan its waves across.
    pub workers: usize,
    /// The enforced memory ceiling in MB, from the hardware profile. `None`
    /// means no ceiling was resolved, in which case only the static caps apply.
    pub memory_mb: Option<u64>,
}

/// Certify and run ordered resolution for the bounded ground fragment.
#[allow(dead_code)] // exercised by the certified test suite; production uses the proof-limited variant below
pub(crate) fn certify_ground_ordered_resolution(
    clauses: &[Clause],
    provenance: &[Clause],
    symbols: &SymbolTable,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    budget: CertifyBudget,
) -> Result<CertifiedGroundReport, CertificationFailure> {
    certify_ground_ordered_resolution_with_proof_limit(
        clauses, provenance, symbols, ordering, id_gen, budget, None,
    )
}

/// As [`certify_ground_ordered_resolution`], with an optional
/// serialized-proof ceiling applied to every tier's refutation emission:
/// an over-ceiling proof is emitted as empty text instead of a retained
/// proof-sized string.
#[allow(clippy::too_many_arguments)]
pub(crate) fn certify_ground_ordered_resolution_with_proof_limit(
    clauses: &[Clause],
    provenance: &[Clause],
    symbols: &SymbolTable,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    budget: CertifyBudget,
    proof_bytes_limit: Option<usize>,
) -> Result<CertifiedGroundReport, CertificationFailure> {
    let CertifyBudget {
        time_limit,
        workers,
        memory_mb,
    } = budget;
    let mut proof_symbols = symbols.clone();
    let deadline = Instant::now() + time_limit;
    if clauses.is_empty() {
        if time_limit.is_zero() {
            return Err(CertificationFailure::Limit(
                "certification deadline expired",
            ));
        }
        // An empty residual theory is satisfiable over a nonempty domain.
        // Exact arithmetic can simplify every source formula away, in which
        // case an empty signature has a complete one-element witness. If
        // tautology elimination removed clauses containing uninterpreted
        // symbols, an empty table set would be incomplete; keep the saturation
        // result but omit that model certificate.
        let model = if symbols.is_empty() {
            let mut model = mrs_core::model::ModelCertificate {
                domain_size: 1,
                constants: Default::default(),
                functions: Default::default(),
                predicates: Default::default(),
                equality: mrs_core::model::EqualitySemantics::StrictIdentity,
                digest: String::new(),
            };
            model.digest = model.compute_digest();
            Some(model)
        } else {
            None
        };
        return Ok(CertifiedGroundReport {
            result: SearchResult::Saturated(
                CompletenessWitness::ground_ordered_resolution().with_model(model),
            ),
            stats: SearchStats::default(),
            tier: CertifiedTier::One,
        });
    }
    // The grounding budget is the smaller of a static ceiling and what the
    // memory allowance can hold at the measured per-literal cost. The static
    // ceiling is what makes a competition-shaped run comparable across hosts;
    // the scaled one is what keeps a development box from being killed by the
    // OOM reaper before the watchdog can fail it closed.
    let literal_budget = match memory_mb {
        Some(mb) => {
            let affordable = mb.saturating_mul(1024 * 1024) / GROUND_BYTES_PER_LITERAL;
            MAX_GROUND_LITERALS.min(usize::try_from(affordable).unwrap_or(usize::MAX))
        }
        None => MAX_GROUND_LITERALS,
    };
    let constants = collect_grounding_constants(clauses, &mut proof_symbols)?;
    // Full grounding first; only size limits divert to Tier 3 below —
    // fragment errors propagate because subsets cannot fix them.
    let grounding_started = Instant::now();
    let grounded = match ground_with_constants(
        clauses,
        &constants,
        id_gen,
        TIER2_MAX_GROUND_INSTANCES,
        literal_budget,
        deadline,
    ) {
        Err(CertificationFailure::Limit(_)) => None,
        Err(other) => return Err(other),
        Ok(grounded) => Some(grounded),
    };
    if let Some(grounded) = grounded {
        trace_certify(format!(
            "phase=ground instances={} lits={} rss_mb={} ms={}",
            grounded.clauses.len(),
            grounded
                .clauses
                .iter()
                .map(|clause| clause.literals.len())
                .sum::<usize>(),
            current_rss_mb().unwrap_or(0),
            grounding_started.elapsed().as_millis()
        ));
        let expansion_started = Instant::now();
        // Equality expansion (unit-equality union-find normalization and
        // reflexivity fast paths). Predicate-only inputs pass through
        // byte-identical, so the legacy fragment observes no change.
        let (expanded_inputs, contradiction) =
            expand_for_certification(grounded, ordering, id_gen, deadline)?;
        trace_certify(format!(
            "phase=expand clauses={} rss_mb={} ms={}",
            expanded_inputs.clauses.len(),
            current_rss_mb().unwrap_or(0),
            expansion_started.elapsed().as_millis()
        ));
        if let Some(empty) = contradiction {
            trace_certify("eq_contradiction: unit disequality in its own class".to_string());
            return Ok(refute_from_ancestry(
                &empty,
                &expanded_inputs.originals,
                provenance,
                &proof_symbols,
                expanded_inputs.clauses.len() as u64,
                proof_bytes_limit,
            ));
        }
        // Expansion may delete every clause (all reflexivity-valid
        // tautologies). The empty set is vacuously saturated; the EPR
        // gate still applies so non-EPR inputs cannot take this path.
        if expanded_inputs.clauses.is_empty() {
            if !is_epr_with_equality_input(&expanded_inputs.originals) {
                return Err(CertificationFailure::Unsupported(
                    "saturation is certified for EPR inputs only",
                ));
            }
            trace_certify(
                "eq_expansion: all inputs reflexivity-valid, vacuous saturation".to_string(),
            );
            return Ok(CertifiedGroundReport {
                result: SearchResult::Saturated(CompletenessWitness::ground_ordered_resolution()),
                stats: SearchStats {
                    processed: 0,
                    generated: 0,
                    ..SearchStats::default()
                },
                tier: CertifiedTier::One,
            });
        }
        let atoms = collect_fragment_atoms(&expanded_inputs.clauses)?;
        // Tier router on the expanded set. Tier 2 (SAT-backed, no ordering
        // needed) decides the ground CNF as a propositional formula; Tier 1
        // (double ordered-resolution closure) is the only route that can
        // produce a TSTP-ancestry *refutation*, and its closure is exponential
        // in the grounding size.
        let tier1 =
            atoms.len() <= MAX_ATOMS && expanded_inputs.clauses.len() <= MAX_GROUND_INSTANCES;
        // `tier2_eligible` is the size/shape gate. The EPR fragment check is
        // applied where Tier 2 runs and only *skips* the tier — it must not
        // abort the router, because an input outside the SAT fragment is
        // exactly the input Tier 1 and Tier 3 can still handle.
        //
        // The EPR check is `is_epr_input`, not the stricter
        // `is_epr_with_equality_input`: a mixed predicate/equality input is
        // admissible here because the ground equality literals that survive
        // unit-class expansion are encoded by the congruence encoding in
        // `certified_sat` (transitivity + predicate congruence over the
        // equality constants, no unique-name assumption), so what reaches
        // the solver is a faithful propositional encoding either way.
        // `tier2_equality_encodable` is the encoding-level requirement,
        // checked on the *expanded* set.
        let tier2_eligible = tier2_equality_encodable(&expanded_inputs.clauses)
            && atoms.len() <= TIER2_MAX_ATOMS
            && expanded_inputs.clauses.len() <= TIER2_MAX_GROUND_INSTANCES
            && is_epr_input(&expanded_inputs.originals);
        if tier1 || tier2_eligible {
            if tier2_eligible {
                // Try the SAT tier first. The encoding is linear in a
                // grounding that is already materialized, so the call is
                // cheap even on the small groundings Tier 1 can close, and it
                // is the only tier that answers the satisfiability questions
                // an exponential closure never reaches. It certifies
                // satisfiability alone: an UNSAT verdict from the solver
                // carries no TSTP ancestry, so it falls through to Tier 1 for
                // the refutation.
                trace_certify(format!(
                    "sat_tier=2 grounded={} atoms={}",
                    expanded_inputs.clauses.len(),
                    atoms.len()
                ));
                match crate::certified_sat::certify_sat_backed(
                    &expanded_inputs.clauses,
                    &expanded_inputs.originals,
                    provenance,
                    &atoms,
                    &expanded_inputs.class_representatives,
                    &proof_symbols,
                    &mut *id_gen,
                    deadline.saturating_duration_since(Instant::now()),
                    proof_bytes_limit,
                ) {
                    Ok(report) => return Ok(report),
                    Err(CertificationFailure::Tier2Unsat) => {
                        // Sound but proof-less: the refutation still needs a
                        // tier that can carry its ancestry.
                        trace_certify("sat_tier=2 unsat_without_proof".to_string());
                    }
                    Err(other) => {
                        // A declined SAT tier (limit, unsupported encoding
                        // estimate, solver unknown) must not block the tiers
                        // that can still decide: Tier 1 below re-checks its
                        // own caps and deadline, then Tier 3 runs. Returning
                        // the error here previously skipped both.
                        trace_certify(format!(
                            "sat_tier=2 declined ({other:?}); falling through to tier1/tier3"
                        ));
                    }
                }
            }
            if tier1 {
                match run_tier1(
                    &expanded_inputs,
                    provenance,
                    ordering,
                    &proof_symbols,
                    id_gen,
                    deadline,
                    "tier1",
                    workers,
                    proof_bytes_limit,
                ) {
                    Ok(report) => return Ok(report),
                    // A closure that ran out of time or hit a cap is not a
                    // verdict, so hand the run to the subset search rather than
                    // reporting a refusal it can still make progress on.
                    // `Unsupported` still propagates (the input is outside the
                    // ordered fragment) and so does `OrderedClosureMismatch`,
                    // which is a soundness alarm and must never be swallowed.
                    Err(CertificationFailure::Limit(reason)) => {
                        trace_certify(format!(
                            "tier1_incomplete instances={} reason={reason}",
                            expanded_inputs.clauses.len()
                        ));
                    }
                    Err(other) => return Err(other),
                }
            }
        } else {
            trace_certify(format!(
                "refuse=tier_size grounded={} atoms={}",
                expanded_inputs.clauses.len(),
                atoms.len()
            ));
        }
    }
    // Tier 3: the full grounding is infeasible or proved UNSAT without a
    // proof — search small constant subsets for a certified refutation.
    tier3_subset_unsat(
        clauses,
        provenance,
        &constants,
        ordering,
        &proof_symbols,
        id_gen,
        deadline,
        literal_budget,
        proof_bytes_limit,
    )
}

/// Expand a grounded set for certification routing: unit-equality
/// normalization and reflexivity fast paths. Returns the
/// expanded inputs (originals preserved for proof ancestry) plus any
/// immediate contradiction. Predicate-only inputs pass through
/// byte-identical.
fn expand_for_certification(
    grounded: GroundedInputs,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
) -> Result<(GroundedInputs, Option<Clause>), CertificationFailure> {
    // Nothing to resolve. `certified_eq`'s own contract is that a predicate-only
    // input passes through byte-identical, so the pass would clone every clause
    // in order to reproduce it exactly. That is a second full copy of the whole
    // ground set, and on the 2026-09 casc-30 EPS measurements it is not a
    // rounding error: on `NLP116-1` the grounding ends at 680 MB and the
    // expansion pushes it to 1 557 MB, so the copy is ~245 of the ~435 bytes
    // per ground literal this tier peaks at — over half the peak, to compute
    // nothing. Checking for an equality literal is a linear scan with no
    // allocation, and most of this division is predicate-only.
    if !grounded.clauses.iter().any(|clause| {
        clause
            .literals
            .iter()
            .any(|lit| matches!(lit.atom, Atom::Eq(..)))
    }) {
        trace_certify(
            "eq_expansion: no equality literal in the grounding, passes through".to_string(),
        );
        return Ok((grounded, None));
    }
    let expanded =
        crate::certified_eq::expand_equality(&grounded.clauses, ordering, id_gen, deadline)?;
    let contradiction = expanded.contradiction;
    Ok((
        GroundedInputs {
            clauses: expanded.clauses,
            originals: grounded.originals,
            class_representatives: expanded.class_representatives,
        },
        contradiction,
    ))
}

/// Assemble a refutation from an empty clause derived outside the
/// closures (equality-contradiction fast path): provenance plus the full
/// originals plus the empty clause, extracted and rendered as TSTP.
fn refute_from_ancestry(
    empty: &Clause,
    originals: &[Clause],
    provenance: &[Clause],
    proof_symbols: &SymbolTable,
    processed: u64,
    proof_bytes_limit: Option<usize>,
) -> CertifiedGroundReport {
    let mut store: StdHashMap<ClauseId, Clause> = StdHashMap::new();
    for clause in provenance {
        store.insert(clause.id, clause.clone());
    }
    for clause in originals {
        store.insert(clause.id, clause.clone());
    }
    store.insert(empty.id, empty.clone());
    let proof = mrs_proof::extract::extract_proof(empty.id, &store);
    let tstp = mrs_proof::tstp::format_tstp_with_limit(&proof, proof_symbols, proof_bytes_limit);
    CertifiedGroundReport {
        result: SearchResult::Refutation(empty.id, tstp),
        stats: SearchStats {
            processed,
            ..SearchStats::default()
        },
        tier: CertifiedTier::One,
    }
}

/// Tier 1: double ordered-resolution closure with agreement over an
/// already-routed grounding. Shared by the normal path and Tier-3 subset
/// tries (each subset carries full Tier-1 guarantees, including the
/// agreement check and TSTP-ancestry proofs).
#[allow(clippy::too_many_arguments)]
/// Wall-clock budget for recovering a finite model after a Tier-1 saturation.
/// The model is a bonus for the competition's model credit, never a
/// precondition of the verdict, so this is a small slice of the deadline
/// rather than the whole of it.
const MODEL_EXTRACTION_BUDGET: Duration = Duration::from_millis(500);

#[allow(clippy::too_many_arguments)]
fn run_tier1(
    grounded: &GroundedInputs,
    provenance: &[Clause],
    ordering: &TermOrdering,
    proof_symbols: &SymbolTable,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    context: &'static str,
    workers: usize,
    proof_bytes_limit: Option<usize>,
) -> Result<CertifiedGroundReport, CertificationFailure> {
    let atoms = collect_fragment_atoms(&grounded.clauses)?;
    validate_ordering_kind(ordering)?;
    if atoms.len() > MAX_ATOMS {
        trace_certify(format!("refuse=atom_limit atoms={}", atoms.len()));
        return Err(CertificationFailure::Limit("ground atom limit exceeded"));
    }
    validate_ground_order(ordering, &atoms, deadline)?;

    let mut ordered_id_gen = id_gen.clone();
    let ordered = closure_indexed(
        &grounded.clauses,
        ordering,
        true,
        &mut ordered_id_gen,
        deadline,
        workers,
    )?;

    let mut reference_id_gen = id_gen.clone();
    let reference = closure_indexed(
        &grounded.clauses,
        ordering,
        false,
        &mut reference_id_gen,
        deadline,
        workers,
    )?;

    if ordered.status != reference.status {
        return Err(CertificationFailure::OrderedClosureMismatch);
    }

    trace_certify(format!(
        "certified {context} status={:?} grounded={} atoms={} ordered_clauses={} ordered_inferences={} reference_clauses={} reference_inferences={}",
        ordered.status,
        grounded.clauses.len(),
        atoms.len(),
        ordered.clauses.len(),
        ordered.inferences,
        reference.clauses.len(),
        reference.inferences,
    ));

    *id_gen = ordered_id_gen;
    let stats = SearchStats {
        processed: ordered.clauses.len() as u64,
        generated: ordered.inferences,
        ..SearchStats::default()
    };

    match ordered.status {
        ClosureStatus::Refuted => {
            let empty = ordered
                .clauses
                .last()
                .filter(|clause| clause.is_empty())
                .ok_or(CertificationFailure::Unsupported(
                    "ordered closure lost its empty clause",
                ))?;
            let mut store: StdHashMap<ClauseId, Clause> = StdHashMap::new();
            for clause in provenance {
                store.insert(clause.id, clause.clone());
            }
            for clause in &grounded.originals {
                store.insert(clause.id, clause.clone());
            }
            for clause in &ordered.clauses {
                store.insert(clause.id, clause.clone());
            }
            let proof = mrs_proof::extract::extract_proof(empty.id, &store);
            let tstp =
                mrs_proof::tstp::format_tstp_with_limit(&proof, proof_symbols, proof_bytes_limit);
            Ok(CertifiedGroundReport {
                result: SearchResult::Refutation(empty.id, tstp),
                stats,
                tier: CertifiedTier::One,
            })
        }
        ClosureStatus::Saturated => {
            // `Saturated` is enabled for the function-free relational EPR
            // or pure unit-equality fragments only. The fragment checks above already
            // reject function terms and formula/AVATAR clauses, but
            // re-check the pre-grounding inputs here so a future refactor
            // cannot accidentally certify saturation for a non-EPR problem.
            if !is_epr_with_equality_input(&grounded.originals) {
                return Err(CertificationFailure::Unsupported(
                    "saturation is certified for EPR inputs only",
                ));
            }
            // The closure agreement certifies satisfiability but yields no
            // model, and an unprinted model earns no credit. Recover one from
            // the same grounded set; a failure here cannot affect the verdict.
            let model = crate::certified_sat::extract_model(
                &grounded.clauses,
                &grounded.originals,
                &atoms,
                proof_symbols,
                Instant::now() + MODEL_EXTRACTION_BUDGET,
            );
            Ok(CertifiedGroundReport {
                result: SearchResult::Saturated(
                    CompletenessWitness::ground_ordered_resolution().with_model(model),
                ),
                stats,
                tier: CertifiedTier::One,
            })
        }
    }
}

/// Returns `true` iff every input clause is in the positive-status fragment:
/// function-free relational EPR, or a pure unit-equality problem. Mixed
/// predicate/equality clause sets are excluded until predicate congruence is
/// certified end to end. Formula-level and AVATAR clauses are excluded.
fn is_epr_with_equality_input(clauses: &[Clause]) -> bool {
    if clauses.is_empty()
        || clauses.iter().any(|clause| {
            clause.formula.is_some() || !clause.avatar.is_empty() || clause.literals.is_empty()
        })
    {
        return false;
    }
    let has_equality = clauses.iter().any(|clause| {
        clause
            .literals
            .iter()
            .any(|literal| matches!(literal.atom, Atom::Eq(..)))
    });
    if has_equality {
        clauses.iter().all(|clause| {
            clause.literals.len() == 1
                && matches!(clause.literals[0].atom, Atom::Eq(..))
                && clause.literals.iter().all(|literal| match &literal.atom {
                    Atom::Eq(left, right) => {
                        term_is_epr_constant_or_var(left) && term_is_epr_constant_or_var(right)
                    }
                    Atom::Pred(_, _) => false,
                })
        })
    } else {
        is_epr_input(clauses)
    }
}

/// Function-free relational EPR: every atom argument is a constant or a
/// variable, and no clause is formula-level, AVATAR-asserted, or empty.
///
/// This is the *input* side of the EPR check, deliberately weaker than
/// [`is_epr_with_equality_input`]: it admits a clause that mixes predicates
/// with equality. The mixed case is decidable because the ground equality
/// literals are resolved before the tiers run — unit classes by
/// `expand_equality`, and everything else by the unique-name axiom — so a
/// mixed input that reaches the SAT tier has already become predicate-only. The
/// stronger check exists for the *vacuous saturation* path, which runs on the
/// originals and therefore cannot rely on a resolution pass having happened.
fn is_epr_input(clauses: &[Clause]) -> bool {
    !clauses.is_empty()
        && !clauses.iter().any(|clause| {
            clause.formula.is_some() || !clause.avatar.is_empty() || clause.literals.is_empty()
        })
        && clauses.iter().all(|clause| {
            clause.literals.iter().all(|literal| match &literal.atom {
                Atom::Pred(_, args) => args.iter().all(term_is_epr_constant_or_var),
                Atom::Eq(left, right) => {
                    term_is_epr_constant_or_var(left) && term_is_epr_constant_or_var(right)
                }
            })
        })
}

/// Whether every equality literal in an expanded grounding can go through
/// the Tier-2 congruence encoding: both sides ground constants, and the
/// distinct-constant count within the encoder's cap (transitivity is cubic
/// in it). Predicate-only sets are trivially encodable.
fn tier2_equality_encodable(clauses: &[Clause]) -> bool {
    let mut constants = HashSet::default();
    for clause in clauses {
        for literal in &clause.literals {
            let Atom::Eq(left, right) = &literal.atom else {
                continue;
            };
            for side in [left, right] {
                match side {
                    Term::App(_, args) if args.is_empty() => {
                        constants.insert(side.clone());
                    }
                    _ => return false,
                }
            }
            if constants.len() > crate::certified_sat::MAX_EQ_CONSTANTS {
                return false;
            }
        }
    }
    true
}

fn term_is_epr_constant_or_var(term: &Term) -> bool {
    match term {
        Term::Var(_) => true,
        Term::App(_, args) => args.is_empty(),
    }
}

/// SInE-style tolerance ladder for Tier-3b clause subsets, strict first.
/// Mirrors the portfolio's proven tolerance points; each rung is estimated
/// and tried independently, so a rung that keeps everything is simply free.
const TIER3B_TOLERANCES: [f64; 4] = [1.0, 1.5, 2.0, 3.5];

/// Goal-relevance filter for Tier-3b clause subsets: SInE trigger logic
/// anchored on distance-0 (negated-conjecture) clauses instead of
/// role-conjecture inputs, which the clausifier turns into literalless
/// formula steps that plain SInE cannot start from. Empty clauses are
/// always kept (free proof material); with no distance-0 clauses the
/// filter is the identity (caller skips it). Output preserves input order
/// for determinism.
fn relevance_filter(clauses: &[Clause], tolerance: f64) -> Vec<Clause> {
    // Symbol sets per clause (literals only) plus frequencies. Crate
    // FxHash collections throughout (a std RandomState set would not
    // typecheck against the shared helpers).
    let mut item_syms: Vec<HashSet<SymbolId>> = Vec::with_capacity(clauses.len());
    let mut sym_counts: StdHashMap<SymbolId, usize> = StdHashMap::new();
    for clause in clauses {
        let mut syms = HashSet::default();
        for literal in &clause.literals {
            let Atom::Pred(predicate, args) = &literal.atom else {
                continue;
            };
            syms.insert(*predicate);
            for arg in args {
                collect_filter_symbols(arg, &mut syms);
            }
        }
        for &symbol in &syms {
            *sym_counts.entry(symbol).or_insert(0) += 1;
        }
        item_syms.push(syms);
    }
    // Trigger map exactly like SInE: a symbol triggers the items whose own
    // minimum generality it satisfies.
    let mut triggers: StdHashMap<SymbolId, Vec<usize>> = StdHashMap::new();
    for (index, syms) in item_syms.iter().enumerate() {
        if syms.is_empty() {
            continue;
        }
        let min_g = syms.iter().map(|s| sym_counts[s]).min().unwrap() as f64;
        let threshold = min_g * tolerance;
        for &symbol in syms {
            if let Some(count) = sym_counts.get(&symbol)
                && (*count as f64) <= threshold
            {
                triggers.entry(symbol).or_default().push(index);
            }
        }
    }
    // Anchor on goal-connected clauses (distance 0), always keeping empty
    // clauses alongside them.
    let mut active: HashSet<usize> = HashSet::default();
    let mut active_syms: HashSet<SymbolId> = HashSet::default();
    let mut frontier: HashSet<SymbolId> = HashSet::default();
    for (index, clause) in clauses.iter().enumerate() {
        if clause.literals.is_empty() || clause.distance == 0 {
            active.insert(index);
            for &symbol in &item_syms[index] {
                if active_syms.insert(symbol) {
                    frontier.insert(symbol);
                }
            }
        }
    }
    if active_syms.is_empty() {
        return clauses.to_vec();
    }
    while !frontier.is_empty() {
        let mut next = HashSet::default();
        for symbol in std::mem::take(&mut frontier) {
            if let Some(triggered) = triggers.get(&symbol) {
                for &index in triggered {
                    if active.insert(index) {
                        for &new_symbol in &item_syms[index] {
                            if active_syms.insert(new_symbol) {
                                next.insert(new_symbol);
                            }
                        }
                    }
                }
            }
        }
        frontier = next;
    }
    clauses
        .iter()
        .enumerate()
        .filter(|(index, _)| active.contains(index))
        .map(|(_, clause)| clause.clone())
        .collect()
}

fn collect_filter_symbols(term: &Term, syms: &mut HashSet<SymbolId>) {
    if let Term::App(symbol, args) = term {
        syms.insert(*symbol);
        for arg in args {
            collect_filter_symbols(arg, syms);
        }
    }
}

/// Outcome of one Tier-3 subset try: a certified refutation (returned
/// immediately), a saturation (proves nothing — try the next subset), or
/// a failure of the subset attempt itself (limits, mismatch — likewise
/// only rules out this subset).
enum Tier3Try {
    // Boxed: `CertifiedGroundReport` embeds a `SearchResult`, which carries the
    // proof text and the resource reason, so inlining it here made the enum
    // several times the size of its other variants. This path only runs when
    // tier 3 is being tried, so the allocation is not on a hot path.
    Refuted(Box<CertifiedGroundReport>),
    Saturated,
    Failed,
}

/// Expand one subset grounding and run Tier 1 on it, handling the
/// contradiction fast path. Shared by the Tier-3b clause-subset ladder
/// and the Tier-3a constant-subset loop so both carry identical
/// guarantees (agreement, TSTP ancestry, EPR+Eq fragment).
#[allow(clippy::too_many_arguments)]
fn tier3_try_grounded(
    subset_grounded: GroundedInputs,
    provenance: &[Clause],
    ordering: &TermOrdering,
    proof_symbols: &SymbolTable,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    context: &'static str,
    proof_bytes_limit: Option<usize>,
) -> Tier3Try {
    let (expanded_inputs, contradiction) =
        match expand_for_certification(subset_grounded, ordering, id_gen, deadline) {
            Ok(expanded) => expanded,
            Err(_) => return Tier3Try::Failed,
        };
    if let Some(empty) = contradiction {
        let report = refute_from_ancestry(
            &empty,
            &expanded_inputs.originals,
            provenance,
            proof_symbols,
            expanded_inputs.clauses.len() as u64,
            proof_bytes_limit,
        );
        return Tier3Try::Refuted(Box::new(report));
    }
    match run_tier1(
        &expanded_inputs,
        provenance,
        ordering,
        proof_symbols,
        id_gen,
        deadline,
        context,
        // Tier-3 subsets are bounded to a few thousand instances each and
        // saturate in milliseconds; fanning them out would cost more in thread
        // setup than the work, and would make the tier's failure accounting
        // order-dependent.
        1,
        proof_bytes_limit,
    ) {
        Ok(report) if matches!(report.result, SearchResult::Refutation(..)) => {
            Tier3Try::Refuted(Box::new(report))
        }
        Ok(_) => Tier3Try::Saturated,
        Err(_) => Tier3Try::Failed,
    }
}

/// Tier 3: constant-subset unsatisfiability search for groundings that are
/// infeasible in full (size refusals) or proved UNSAT without a proof
/// (Tier-2 SAT outcomes).
///
/// Soundness: subset instances are a subset of full instances, so an empty
/// clause derived from a subset — via the full Tier-1 double closure with
/// agreement and TSTP ancestry — is a valid refutation of the whole
/// problem. Subset *saturation* proves nothing and is skipped over: this
/// tier can only refute, never certify satisfiability. That asymmetry is
/// load-bearing and unit-tested.
///
/// Completeness is explicitly absent: unsatisfiability may genuinely need
/// many constants (pigeonhole-style), and tries are bounded. Exhaustion
/// fails closed.
///
/// Outcome encoding: `Ok(report)` is a certified refutation (returned);
/// `Err(())` means "try the next subset"; `Err` with `timed_out` set means
/// the shared deadline expired (fail closed immediately).
#[allow(clippy::too_many_arguments)]
fn tier3_subset_unsat(
    clauses: &[Clause],
    provenance: &[Clause],
    constants: &[SymbolId],
    ordering: &TermOrdering,
    proof_symbols: &SymbolTable,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    literal_budget: usize,
    proof_bytes_limit: Option<usize>,
) -> Result<CertifiedGroundReport, CertificationFailure> {
    // Tier 3 has a smaller static working-set cap than the full grounding, but
    // it must still fit the run's resolved memory allowance.
    let subset_literal_cap = TIER3_MAX_SUBSET_LITERALS.min(literal_budget);
    // Ordering applies to every Tier-1 subset run: reject once here instead
    // of once per subset.
    validate_ordering_kind(ordering)?;
    // Tier-3b first: goal-relevant clause subsets over the FULL domain.
    // Dropping premises preserves unsatisfiability, so a refutation here
    // is a valid whole-problem proof; saturation proves nothing and is
    // skipped like everywhere in this tier. Strict tolerances first: each
    // rung is estimated against Tier-1 caps and skipped when oversized or
    // when the filter is a no-op.
    for tolerance in TIER3B_TOLERANCES {
        if Instant::now() >= deadline {
            trace_certify("tier3_exhausted tries=0 (deadline)".to_string());
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let filtered = relevance_filter(clauses, tolerance);
        if filtered.len() == clauses.len() {
            trace_certify(format!("tier3b_rung tolerance={tolerance} kept=all noop"));
            continue;
        }
        let mut estimated = 0usize;
        let mut fits = true;
        for clause in &filtered {
            let vars = clause.free_vars().len();
            match constants
                .len()
                .checked_pow(vars as u32)
                .and_then(|instances| estimated.checked_add(instances))
            {
                Some(total) if total <= MAX_GROUND_INSTANCES => {
                    estimated = total;
                }
                _ => {
                    fits = false;
                    break;
                }
            }
        }
        if !fits {
            trace_certify(format!(
                "tier3b_rung tolerance={tolerance} kept={} oversize",
                filtered.len()
            ));
            continue;
        }
        trace_certify(format!(
            "tier3b_rung tolerance={tolerance} kept={} estimated={estimated}",
            filtered.len()
        ));
        let filtered_grounded = match ground_with_constants(
            &filtered,
            constants,
            id_gen,
            MAX_GROUND_INSTANCES,
            subset_literal_cap,
            deadline,
        ) {
            Ok(grounded) => grounded,
            Err(_) => continue,
        };
        match tier3_try_grounded(
            filtered_grounded,
            provenance,
            ordering,
            proof_symbols,
            id_gen,
            deadline,
            "tier3b-sub",
            proof_bytes_limit,
        ) {
            Tier3Try::Refuted(boxed) => {
                let mut report = *boxed;
                trace_certify(format!(
                    "tier3b_found tolerance={tolerance} kept={}",
                    filtered.len()
                ));
                report.tier = CertifiedTier::Three;
                return Ok(report);
            }
            Tier3Try::Saturated => {
                trace_certify(format!(
                    "tier3b_rung tolerance={tolerance} kept={} saturated",
                    filtered.len()
                ));
            }
            Tier3Try::Failed => {
                trace_certify(format!(
                    "tier3b_rung tolerance={tolerance} kept={} failed",
                    filtered.len()
                ));
            }
        }
    }
    let biased = bias_order_constants(clauses, constants);
    // Per-clause variable counts, computed once: subset estimates stay
    // arithmetic, never materialized speculatively.
    let var_counts: Vec<usize> = clauses
        .iter()
        .map(|clause| clause.free_vars().len())
        .collect();

    // k = 1: every constant alone (bias order), then bounded biased k = 2, 3.
    let mut subsets: Vec<Vec<SymbolId>> = Vec::new();
    for (index, constant) in biased.iter().enumerate() {
        if index >= TIER3_MAX_SINGLETON_TRIES {
            break;
        }
        subsets.push(vec![*constant]);
    }
    'pairs: for (i, a) in biased.iter().enumerate() {
        for b in biased.iter().skip(i + 1) {
            if subsets.len() >= TIER3_MAX_SINGLETON_TRIES + TIER3_MAX_PAIR_TRIES {
                break 'pairs;
            }
            subsets.push(vec![*a, *b]);
        }
    }
    'triples: for (i, a) in biased.iter().enumerate() {
        for (j, b) in biased.iter().enumerate().skip(i + 1) {
            for c in biased.iter().skip(j + 1) {
                if subsets.len()
                    >= TIER3_MAX_SINGLETON_TRIES + TIER3_MAX_PAIR_TRIES + TIER3_MAX_TRIPLE_TRIES
                {
                    break 'triples;
                }
                subsets.push(vec![*a, *b, *c]);
            }
        }
    }
    debug_assert!(subsets.iter().all(|s| s.len() <= TIER3_MAX_SUBSET_SIZE));

    let mut tries = 0u64;
    for subset in &subsets {
        if Instant::now() >= deadline {
            trace_certify(format!("tier3_exhausted tries={tries} (deadline)"));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        // Arithmetic pre-check: skip subsets whose grounding alone would
        // exceed the per-subset budget.
        let mut estimated = 0usize;
        let mut fits = true;
        for &vars in &var_counts {
            match subset.len().checked_pow(vars as u32) {
                Some(instances)
                    if estimated
                        .checked_add(instances)
                        .is_some_and(|total| total <= TIER3_MAX_SUBSET_INSTANCES) =>
                {
                    estimated += instances;
                }
                _ => {
                    fits = false;
                    break;
                }
            }
        }
        if !fits {
            continue;
        }
        tries += 1;
        // Vocabulary restriction: keep only clauses whose constants all
        // lie in the subset (variable-only clauses are always kept — they
        // ground over the subset). Dropping premises is sound for the
        // refutation direction: a proof from fewer premises stays valid
        // for the full problem. It also keeps each try cheap when the
        // input is ground-heavy.
        let restricted: Vec<Clause> = clauses
            .iter()
            .filter(|clause| clause_mentions_only(clause, subset))
            .cloned()
            .collect();
        if restricted.is_empty() {
            continue;
        }
        let subset_grounded = match ground_with_constants(
            &restricted,
            subset,
            id_gen,
            TIER3_MAX_SUBSET_INSTANCES,
            subset_literal_cap,
            deadline,
        ) {
            Ok(grounded) => grounded,
            Err(_) => continue,
        };
        // Subset saturation proves nothing about the full problem, and
        // subset failures (limits, mismatch) only rule out this subset.
        if let Tier3Try::Refuted(boxed) = tier3_try_grounded(
            subset_grounded,
            provenance,
            ordering,
            proof_symbols,
            id_gen,
            deadline,
            "tier3-sub",
            proof_bytes_limit,
        ) {
            trace_certify(format!(
                "tier3_found subset_size={} tries={tries}",
                subset.len()
            ));
            let mut report = *boxed;
            report.tier = CertifiedTier::Three;
            return Ok(report);
        }
    }
    trace_certify(format!("tier3_exhausted tries={tries}"));
    if Instant::now() >= deadline {
        return Err(CertificationFailure::Limit(
            "certification time limit exceeded",
        ));
    }
    Err(CertificationFailure::Limit(
        "subset instantiation budget exhausted",
    ))
}

/// Order constants for subset enumeration: goal-connected constants
/// (`distance == 0`, i.e. negated-conjecture descendants) first, then by
/// decreasing occurrence frequency, stably by first-seen position. Small
/// unsatisfiable cores usually involve the goal vocabulary, so bias order
/// is hit-rate, not soundness: every subset is decided independently.
fn bias_order_constants(clauses: &[Clause], constants: &[SymbolId]) -> Vec<SymbolId> {
    let mut position: StdHashMap<SymbolId, usize> = StdHashMap::new();
    for (index, constant) in constants.iter().enumerate() {
        position.insert(*constant, index);
    }
    let mut goal = HashSet::default();
    let mut frequency: StdHashMap<SymbolId, u64> = StdHashMap::new();
    for clause in clauses {
        for literal in &clause.literals {
            let Atom::Pred(_, args) = &literal.atom else {
                continue;
            };
            for arg in args {
                count_constants(arg, &mut frequency, clause.distance == 0, &mut goal);
            }
        }
    }
    let mut biased = constants.to_vec();
    biased.sort_by_key(|constant| {
        let goal_rank = if goal.contains(constant) { 0 } else { 1 };
        let frequency = frequency.get(constant).copied().unwrap_or(0);
        (
            goal_rank,
            std::cmp::Reverse(frequency),
            position.get(constant).copied().unwrap_or(usize::MAX),
        )
    });
    biased
}

fn count_constants(
    term: &Term,
    frequency: &mut StdHashMap<SymbolId, u64>,
    is_goal: bool,
    goal: &mut HashSet<SymbolId>,
) {
    if let Term::App(symbol, args) = term {
        if args.is_empty() {
            *frequency.entry(*symbol).or_default() += 1;
            if is_goal {
                goal.insert(*symbol);
            }
        } else {
            for arg in args {
                count_constants(arg, frequency, is_goal, goal);
            }
        }
    }
}

/// Returns `true` iff every constant occurring in `clause` is a member of
/// `subset` (variables are unrestricted). Used for Tier-3 vocabulary
/// restriction: kept clauses ground over the subset using only subset
/// constants, so their instances are a subset of the full instances.
fn clause_mentions_only(clause: &Clause, subset: &[SymbolId]) -> bool {
    clause.literals.iter().all(|literal| match &literal.atom {
        Atom::Pred(_, args) => args.iter().all(|arg| term_mentions_only(arg, subset)),
        Atom::Eq(left, right) => {
            term_mentions_only(left, subset) && term_mentions_only(right, subset)
        }
    })
}

fn term_mentions_only(term: &Term, subset: &[SymbolId]) -> bool {
    match term {
        Term::Var(_) => true,
        Term::App(symbol, args) => {
            if args.is_empty() {
                subset.contains(symbol)
            } else {
                // Fragment-clean inputs have no function terms; treat any
                // nested term conservatively as outside the subset.
                false
            }
        }
    }
}

fn is_kbo(ordering: &TermOrdering) -> bool {
    matches!(ordering, TermOrdering::KBO | TermOrdering::CustomKBO(_))
}

fn is_lpo(ordering: &TermOrdering) -> bool {
    matches!(ordering, TermOrdering::LPO | TermOrdering::CustomLPO(_))
}

fn validate_ordering_kind(ordering: &TermOrdering) -> Result<(), CertificationFailure> {
    if matches!(
        ordering,
        TermOrdering::CustomACKBO(_, _) | TermOrdering::CustomACRPO(_, _)
    ) {
        return Err(CertificationFailure::Unsupported(
            "AC ordering is outside the certified fragment",
        ));
    }
    if !(is_kbo(ordering) || is_lpo(ordering)) {
        return Err(CertificationFailure::Unsupported(
            "only KBO and LPO are certified for ordered ground resolution",
        ));
    }
    Ok(())
}

/// Fragment checks shared by both tiers: non-empty input, no
/// formula/AVATAR clauses, predicate atoms only, consistent arities.
/// Returns the distinct ground atoms. Ordering validation and size caps are
/// tier-specific and applied by the caller.
fn collect_fragment_atoms(clauses: &[Clause]) -> Result<Vec<Atom>, CertificationFailure> {
    if clauses.is_empty() {
        return Err(CertificationFailure::Unsupported("empty input clause set"));
    }
    let mut atoms = HashSet::default();
    let mut arities = StdHashMap::<SymbolId, usize>::new();
    for clause in clauses {
        if clause.formula.is_some() || !clause.avatar.is_empty() {
            return Err(CertificationFailure::Unsupported(
                "formula-level or AVATAR clause in ground certification",
            ));
        }
        for literal in &clause.literals {
            match &literal.atom {
                Atom::Pred(predicate, args) => {
                    record_arity(&mut arities, *predicate, args.len())?;
                    for arg in args {
                        record_term_arities(arg, &mut arities)?;
                    }
                }
                Atom::Eq(left, right) => {
                    record_term_arities(left, &mut arities)?;
                    record_term_arities(right, &mut arities)?;
                }
            }
            atoms.insert(literal.atom.clone());
        }
    }
    Ok(atoms.into_iter().collect())
}

fn record_arity(
    arities: &mut StdHashMap<SymbolId, usize>,
    symbol: SymbolId,
    arity: usize,
) -> Result<(), CertificationFailure> {
    if let Some(previous) = arities.insert(symbol, arity)
        && previous != arity
    {
        return Err(CertificationFailure::Unsupported(
            "symbol used with inconsistent arity",
        ));
    }
    Ok(())
}

fn record_term_arities(
    term: &Term,
    arities: &mut StdHashMap<SymbolId, usize>,
) -> Result<(), CertificationFailure> {
    let Term::App(symbol, args) = term else {
        return Ok(());
    };
    record_arity(arities, *symbol, args.len())?;
    for arg in args {
        record_term_arities(arg, arities)?;
    }
    Ok(())
}

fn validate_ground_order(
    ordering: &TermOrdering,
    atoms: &[Atom],
    deadline: Instant,
) -> Result<(), CertificationFailure> {
    let config = ordering.symbol_config();
    validate_symbol_config(ordering, &config, atoms)?;
    let terms: Vec<Term> = atoms.iter().map(atom_term).collect();

    for (i, left) in terms.iter().enumerate() {
        if i & 0x1F == 0 && Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=order_validation_time atoms={} row={i}",
                terms.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        for (j, right) in terms.iter().enumerate() {
            if i == j {
                continue;
            }
            if !matches!(
                ordering.compare(left, right),
                TermComparison::Greater | TermComparison::Less
            ) {
                return Err(CertificationFailure::Unsupported(
                    "ordering is not a strict total order on ground atoms",
                ));
            }
        }
    }

    // Transitivity, without the cubic scan.
    //
    // The obvious check — for every a, b, c, `a > b > c` implies `a > c` — is
    // O(n^3) comparisons, and each comparison here is a KBO or LPO comparison
    // of two whole ground atoms. On the high-arity half of the EPS division
    // (1400-odd atoms of arity 86) that is billions of comparisons: HWV053-1
    // spent over 200 s on a 10 s budget inside this function and never reached
    // the closure, with no deadline check to stop it.
    //
    // The reduction is not a relaxation. If the relation agrees with *some*
    // total order on the atoms, it **is** that linear order, and a linear order
    // is transitive. So: sort the atoms with the comparison to obtain candidate
    // ranks (the sort itself may be arbitrary — a non-transitive comparator has
    // no defined meaning for `sort_by` — which is why agreement is then
    // verified rather than assumed), and check every pair against those ranks.
    // Passing the check *proves* transitivity; a genuine total order always
    // passes, because sorting by it yields its own ranks.
    let mut ranked: Vec<usize> = (0..terms.len()).collect();
    ranked.sort_by(
        |&left, &right| match ordering.compare(&terms[left], &terms[right]) {
            TermComparison::Less => std::cmp::Ordering::Less,
            TermComparison::Greater => std::cmp::Ordering::Greater,
            // The strict-total-order pass above already rejected this; ordering a
            // tie is deterministic so the failure is reproducible, not arbitrary.
            TermComparison::Equal | TermComparison::Incomparable => std::cmp::Ordering::Equal,
        },
    );
    for (position, &index) in ranked.iter().enumerate() {
        if position & 0x3F == 0 && Instant::now() >= deadline {
            trace_certify(format!(
                "refuse=order_validation_time atoms={} position={position}",
                terms.len()
            ));
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        for &other in &ranked[position + 1..] {
            if ordering.compare(&terms[index], &terms[other]) != TermComparison::Less {
                return Err(CertificationFailure::Unsupported(
                    "ordering is not transitive on ground atoms",
                ));
            }
        }
    }
    Ok(())
}

fn validate_symbol_config(
    ordering: &TermOrdering,
    config: &SymbolConfig,
    atoms: &[Atom],
) -> Result<(), CertificationFailure> {
    // KBO is validated first, then LPO: KBO needs positive weights plus a
    // total precedence, while LPO needs only the total precedence (weights
    // are irrelevant to LPO comparison).
    if is_kbo(ordering) && config.w0 == 0 {
        return Err(CertificationFailure::Unsupported(
            "KBO variable weight must be positive",
        ));
    }
    let mut symbols = HashSet::default();
    for atom in atoms {
        match atom {
            Atom::Pred(predicate, args) => {
                symbols.insert(*predicate);
                for arg in args {
                    collect_term_symbols(arg, &mut symbols);
                }
            }
            // Equality sides contribute their constants; the reserved
            // ordering pseudo-symbol is deliberately never collected (it
            // lives only inside ordering temporaries, validated through
            // the config fallbacks).
            Atom::Eq(left, right) => {
                collect_term_symbols(left, &mut symbols);
                collect_term_symbols(right, &mut symbols);
            }
        }
    }
    let mut precedence = HashSet::default();
    for symbol in symbols {
        if is_kbo(ordering) && config.symbol_weight(symbol) == 0 {
            return Err(CertificationFailure::Unsupported(
                "KBO symbol weight must be positive",
            ));
        }
        if !precedence.insert(config.symbol_precedence(symbol)) {
            return Err(CertificationFailure::Unsupported(
                "precedence must be total on the input signature",
            ));
        }
    }
    Ok(())
}

fn collect_term_symbols(term: &Term, symbols: &mut HashSet<SymbolId>) {
    if let Term::App(symbol, args) = term {
        symbols.insert(*symbol);
        for arg in args {
            collect_term_symbols(arg, symbols);
        }
    }
}

fn atom_term(atom: &Atom) -> Term {
    crate::certified_eq::atom_term_eq(atom)
}

#[cfg(test)]
#[path = "certified/tests.rs"]
mod tests;
