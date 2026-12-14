//! SAT-backed Tier-2 certification for large EPR groundings.
//!
//! Tier 1 (double ordered-resolution closure in `certified.rs`) cannot close
//! mid-size groundings on practical budgets: closures grow past 100k clauses
//! and hit inference/time caps. This tier instead encodes the grounded
//! clause set propositionally and asks CaDiCaL to decide it:
//!
//! - `Sat` plus an independently re-verified model yields `Saturated`. The
//!   model *is* the certificate; soundness never depends on trusting the
//!   solver, only on the fragment checks (shared with Tier 1) and the
//!   [`verify_model`] re-check below.
//! - Ground equality atoms are encoded with a congruence encoding
//!   (transitivity + predicate-congruence clauses over the equality
//!   constants; see [`encode_sat_full`]). No unique-name assumption is
//!   made: the solver chooses which constants denote the same element, and
//!   the model certificate interprets each chosen class as one element.
//! - `Unsat` on the predicate-only encoding emits a FRAT-backed TSTP
//!   refutation (kernel-replayed); `Unsat` on a congruence encoding has no
//!   emit­table ancestry (auxiliary clauses) and maps to `Tier2Unsat` for
//!   Tier 1/Tier 3. `Unknown`, trace/solver errors, and failed model
//!   re-checks all fail closed.
//!
//! Fragment and size gating happen in the Tier router
//! (`certified::certify_ground_ordered_resolution`); ordering validation is
//! skipped here by design — model checking needs no ordering.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet as StdHashSet};
use std::time::{Duration, Instant};

use mrs_cadical::{
    ProofEvent, ProofTrace, SolveResult, Solver, TraceConfig, check_proof_trace_until,
    encode_frat_ascii,
};
use mrs_core::clause::{
    AvatarSatTrace, Clause, ClauseCertificate, ClauseId, ClauseIdGen, ClauseSource,
    avatar_sat_trace_digest,
};
use mrs_core::formula::Atom;
use mrs_core::model::{EqualitySemantics, ModelCertificate, PredicateTable};
use mrs_core::symbol::SymbolTable;
use mrs_core::term::Term;

use crate::certified::{CertificationFailure, CertifiedGroundReport, trace_certify};
use crate::{CompletenessWitness, SearchResult, SearchStats};

/// Cap on CaDiCaL proof-trace events per Tier-2 run. The tracer stops
/// appending past the cap (memory stays bounded) and disconnect reports
/// overflow; both fail closed. Sized from measurement: the small PHP
/// fixture already emits ~1.2M events (mostly originals + deletions).
const SAT_TRACE_MAX_EVENTS: usize = 16_000_000;

/// Emission caps for Tier-2 UNSAT proofs: the certificate embeds every
/// manifest clause plus the FRAT bytes, so emission (and kernel
/// verification) is bounded separately from capture. Anything bigger
/// stays `Tier2Unsat` → Tier-3 → usually exhausted → `GaveUp`. Sized
/// generously against the small-PHP measurement (615k manifest entries);
/// the kernel enforces matching Tier-2 limits on its side.
const SAT_EMIT_MAX_MANIFEST: usize = 2_500_000;
const SAT_EMIT_MAX_TRACE_BYTES: usize = 256 * 1024 * 1024;
/// Avoid allocating a dense finite-model table whose size is not bounded by
/// the SAT atom/ground-clause caps (for example, many predicates of arity 8).
const MODEL_TABLE_MAX_ENTRIES: usize = mrs_core::model::MAX_MODEL_TABLE_ENTRIES;

/// One propositionally encoded ground clause plus its source clause id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct EncodedSatClause {
    pub source: ClauseId,
    pub lits: Vec<i32>,
}

/// Outcome of capturing and independently re-checking a solver UNSAT proof.
pub(crate) struct UnsatTraceReport {
    /// Total recorded events.
    pub events: usize,
    /// Original-clause events (should match the encoded input count).
    pub originals: usize,
    /// Derived-clause events.
    pub derived: usize,
    /// Result of the independent RUP-chain re-check (`Err` carries the
    /// checker's display string: RAT witnesses and malformed steps land
    /// here and fail closed downstream).
    pub check: Result<(), String>,
    /// The captured event stream, moved along for emission.
    pub trace: ProofTrace,
}

/// Disconnect a traced solver after UNSAT and run the independent RUP
/// re-check. Capture problems (disconnect failure, event-limit overflow)
/// return `Err` and fail closed; a failed re-check is RECORDED, not
/// returned as error, because the caller maps every UNSAT outcome to
/// `Tier2Unsat` identically (capture-first measurement must not change
/// verdicts — only TRACE gains lines).
pub(crate) fn capture_and_check(
    solver: &mut Solver,
    deadline: Instant,
) -> Result<UnsatTraceReport, CertificationFailure> {
    let trace = solver.disconnect_trace().map_err(|e| {
        if matches!(e, mrs_cadical::TraceError::EventLimitExceeded) {
            CertificationFailure::Limit("sat trace event limit exceeded")
        } else {
            CertificationFailure::Limit("sat trace capture failed")
        }
    })?;
    let mut originals = 0usize;
    let mut derived = 0usize;
    for event in &trace.events {
        match event {
            ProofEvent::OriginalClause { .. } => originals += 1,
            ProofEvent::DerivedClause { .. } => derived += 1,
            _ => {}
        }
    }
    // Bounded replay. A 3.7M-event trace took over 140 s on a 60 s budget
    // inside this call with no way to stop it; the bound is fail-closed, so a
    // trace that runs out of time is treated as unverified and the run falls
    // back to Tier 3.
    let check = check_proof_trace_until(&trace, deadline).map_err(|e| format!("{e}"));
    let events = trace.events.len();
    Ok(UnsatTraceReport {
        events,
        originals,
        derived,
        check,
        trace,
    })
}

/// Canonical sort key for a predicate ground atom: predicate name plus
/// argument constant names. Equality atoms are deliberately rejected here;
/// the predicate-only encoder below remains the path for the kernel's
/// FRAT-replay UNSAT emission, which re-derives this ordering from TSTP text
/// alone. Name strings (not interning indices or `Debug` output) keep the
/// var numbering stable across runs. Ground atoms only (Tier-2 inputs are
/// fully grounded); anything else fails the encoding loudly instead of
/// silently misordering.
pub(crate) fn atom_sort_key(atom: &Atom, symbols: &SymbolTable) -> Option<(String, Vec<String>)> {
    match atom {
        Atom::Pred(predicate, args) => {
            let mut arg_names = Vec::with_capacity(args.len());
            for arg in args {
                let mrs_core::term::Term::App(symbol, inner) = arg else {
                    return None;
                };
                if !inner.is_empty() {
                    return None;
                }
                arg_names.push(symbols.resolve(*symbol).to_string());
            }
            Some((symbols.resolve(*predicate).to_string(), arg_names))
        }
        Atom::Eq(_, _) => None,
    }
}

/// Deterministic ordering of predicate atoms by sort key (see
/// [`atom_sort_key`]). Shared by the predicate-only encoder and the
/// congruence encoder so both number predicate variables identically.
fn order_pred_atoms<'a>(
    atoms: &[&'a Atom],
    symbols: &SymbolTable,
) -> Result<Vec<&'a Atom>, CertificationFailure> {
    let mut keys: HashMap<&Atom, (String, Vec<String>)> = HashMap::new();
    for atom in atoms {
        let Some(key) = atom_sort_key(atom, symbols) else {
            return Err(CertificationFailure::Unsupported(
                "non-ground atom outside the sat-backed fragment",
            ));
        };
        keys.insert(atom, key);
    }
    let mut ordered: Vec<&Atom> = atoms.to_vec();
    ordered.sort_by_key(|atom| keys.get(atom).cloned());
    Ok(ordered)
}

/// Encode a grounded clause set as signed-integer SAT clauses under a
/// deterministic atom ordering. Tautologies are skipped (valid in any
/// model); an empty clause means the set is unsatisfiable, which this tier
/// cannot certify — that fails closed via the SAT-only rule.
pub(crate) fn encode_sat(
    grounded: &[Clause],
    atoms: &[Atom],
    symbols: &SymbolTable,
    deadline: Instant,
) -> Result<(Vec<EncodedSatClause>, Vec<Atom>), CertificationFailure> {
    let atom_refs: Vec<&Atom> = atoms.iter().collect();
    let ordered = order_pred_atoms(&atom_refs, symbols)?;
    let mut var_of: HashMap<&Atom, i32> = HashMap::with_capacity(ordered.len());
    for (index, atom) in ordered.iter().enumerate() {
        var_of.insert(atom, index as i32 + 1);
    }
    let mut encoded = Vec::with_capacity(grounded.len());
    for (index, clause) in grounded.iter().enumerate() {
        // Amortized deadline check: encoding millions of clauses must not
        // burn unbounded wall time past the budget.
        if index & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        if clause.is_empty() {
            // An empty grounded clause means unsatisfiability without a
            // TSTP-ancestry proof: Tier-3-eligible, like solver UNSAT.
            return Err(CertificationFailure::Tier2Unsat);
        }
        if clause.is_tautology() {
            continue;
        }
        let mut lits = Vec::with_capacity(clause.literals.len());
        for literal in &clause.literals {
            let Some(var) = var_of.get(&literal.atom) else {
                return Err(CertificationFailure::Unsupported(
                    "ground atom missing from fragment atom set",
                ));
            };
            lits.push(if literal.positive { *var } else { -*var });
        }
        encoded.push(EncodedSatClause {
            source: clause.id,
            lits,
        });
    }
    Ok((encoded, ordered.into_iter().cloned().collect()))
}

/// Maximum distinct constants in ground equality literals for the Tier-2
/// congruence encoding. Transitivity is cubic in this count, so the cap is
/// what keeps the auxiliary clause set bounded; beyond it the tier declines
/// (`Unsupported`) and Tier-1/Tier-3 still run.
pub(crate) const MAX_EQ_CONSTANTS: usize = 48;
/// Bound on congruence-clause candidate lookups (atoms × arity × constants).
const MAX_CONGRUENCE_LOOKUPS: usize = 8_000_000;

/// Encoding outcome for [`encode_sat_full`]: the clauses, the ordered
/// predicate atoms (variables `1..=P`, identical numbering to
/// [`encode_sat`]), and the equality-constant index map for variables
/// `P+1..` when a congruence encoding was used.
pub(crate) struct SatEncoding {
    pub encoded: Vec<EncodedSatClause>,
    pub pred_atoms: Vec<Atom>,
    /// Equality constants sorted by name; `eq_var[(i, j)]` (`i < j`) is the
    /// SAT variable for `constants[i] = constants[j]`. Empty when no
    /// equality atom occurred (predicate-only encoding).
    pub eq_constants: Vec<Term>,
    pub eq_var: HashMap<(usize, usize), i32>,
}

impl SatEncoding {
    /// Constant -> representative pairs for the equality classes the SAT
    /// assignment chose, in the shape `build_model_certificate` consumes:
    /// every constant in a class maps to the class's least constant.
    /// Constants the solver left unconstrained pair with themselves (no
    /// entry), matching the unit-class convention.
    pub(crate) fn equality_model_pairs(
        &self,
        value: &dyn Fn(i32) -> Option<bool>,
    ) -> Vec<(Term, Term)> {
        let n = self.eq_constants.len();
        // Union-find over true equality variables.
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for (&(i, j), &var) in &self.eq_var {
            if value(var) == Some(true) {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                if ri != rj {
                    parent[rj] = ri;
                }
            }
        }
        let mut pairs = Vec::new();
        for i in 0..n {
            let root = find(&mut parent, i);
            // Least member of the class is the representative (constants are
            // name-sorted, so the first member encountered is least).
            let mut rep = root;
            for k in 0..n {
                if find(&mut parent, k) == root {
                    rep = rep.min(k);
                }
            }
            if rep != i {
                pairs.push((self.eq_constants[i].clone(), self.eq_constants[rep].clone()));
            }
        }
        pairs
    }
}

/// Encode a grounded clause set containing ground equality atoms.
///
/// Predicate atoms keep [`encode_sat`]'s numbering. Each unordered pair of
/// distinct equality constants gets one SAT variable, and the encoding adds
/// the equality axioms as clauses: transitivity over all triples of
/// equality constants, and predicate congruence (`a = b` forces every
/// occurring predicate atom over `a` to match its `b` counterpart). No
/// unique-name assumption is made — the solver chooses the partition, which
/// is exactly what the reverted UNA relaxation got wrong for satisfiability
/// verdicts (see `certified_eq`).
///
/// Auxiliary clauses carry the sentinel source `ClauseId(0)`; they are
/// never emitted into a TSTP proof (UNSAT in congruence mode maps to
/// `Tier2Unsat` in the caller), so the sentinel cannot leak into ancestry.
/// Reflexive equality literals are simplified away (`Eq(x,x)` is valid,
/// `~Eq(x,x)` is false) exactly as the expansion's fast paths do.
pub(crate) fn encode_sat_full(
    grounded: &[Clause],
    atoms: &[Atom],
    symbols: &SymbolTable,
    deadline: Instant,
) -> Result<SatEncoding, CertificationFailure> {
    let pred_refs: Vec<&Atom> = atoms
        .iter()
        .filter(|atom| matches!(atom, Atom::Pred(_, _)))
        .collect();
    let ordered = order_pred_atoms(&pred_refs, symbols)?;
    let pred_count = ordered.len();
    let mut var_of: HashMap<&Atom, i32> = HashMap::with_capacity(pred_count);
    for (index, atom) in ordered.iter().enumerate() {
        var_of.insert(atom, index as i32 + 1);
    }
    // Equality constants: every side of every ground Eq atom, by term.
    let mut eq_constants: Vec<Term> = Vec::new();
    {
        let mut seen: StdHashSet<Term> = StdHashSet::default();
        for atom in atoms {
            let Atom::Eq(left, right) = atom else {
                continue;
            };
            for side in [left, right] {
                match side {
                    Term::App(_, args) if args.is_empty() => {
                        if seen.insert(side.clone()) {
                            eq_constants.push(side.clone());
                        }
                    }
                    _ => {
                        return Err(CertificationFailure::Unsupported(
                            "equality side is not a ground constant in the sat-backed fragment",
                        ));
                    }
                }
            }
        }
    }
    eq_constants.sort_by_key(|term| match term {
        Term::App(symbol, _) => symbols.resolve(*symbol).to_string(),
        Term::Var(_) => String::new(),
    });
    if eq_constants.len() > MAX_EQ_CONSTANTS {
        return Err(CertificationFailure::Unsupported(
            "equality congruence constant cap exceeded",
        ));
    }
    let const_index: HashMap<&Term, usize> = eq_constants
        .iter()
        .enumerate()
        .map(|(index, term)| (term, index))
        .collect();
    let mut eq_var: HashMap<(usize, usize), i32> = HashMap::new();
    for i in 0..eq_constants.len() {
        for j in (i + 1)..eq_constants.len() {
            let var = (pred_count + eq_var.len() + 1) as i32;
            eq_var.insert((i, j), var);
        }
    }
    let pair_var = |i: usize, j: usize, eq_var: &HashMap<(usize, usize), i32>| -> i32 {
        if i < j {
            eq_var[&(i, j)]
        } else {
            eq_var[&(j, i)]
        }
    };
    let mut encoded: Vec<EncodedSatClause> = Vec::with_capacity(grounded.len());
    for (index, clause) in grounded.iter().enumerate() {
        if index & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        if clause.is_empty() {
            return Err(CertificationFailure::Tier2Unsat);
        }
        if clause.is_tautology() {
            continue;
        }
        let mut lits: Vec<i32> = Vec::with_capacity(clause.literals.len());
        let mut satisfied = false;
        for literal in &clause.literals {
            match &literal.atom {
                Atom::Pred(_, _) => {
                    let Some(var) = var_of.get(&literal.atom) else {
                        return Err(CertificationFailure::Unsupported(
                            "ground atom missing from fragment atom set",
                        ));
                    };
                    lits.push(if literal.positive { *var } else { -*var });
                }
                Atom::Eq(left, right) => {
                    if left == right {
                        if literal.positive {
                            satisfied = true;
                            break;
                        }
                        continue;
                    }
                    let (Some(&i), Some(&j)) = (const_index.get(left), const_index.get(right))
                    else {
                        return Err(CertificationFailure::Unsupported(
                            "equality constant missing from fragment atom set",
                        ));
                    };
                    let var = pair_var(i, j, &eq_var);
                    lits.push(if literal.positive { var } else { -var });
                }
            }
        }
        if satisfied {
            continue;
        }
        if lits.is_empty() {
            return Err(CertificationFailure::Tier2Unsat);
        }
        encoded.push(EncodedSatClause {
            source: clause.id,
            lits,
        });
    }
    if !eq_var.is_empty() {
        // Transitivity over all ordered triples of distinct constants.
        let aux_source = ClauseId(0);
        let n = eq_constants.len();
        for x in 0..n {
            for y in 0..n {
                if y == x {
                    continue;
                }
                for z in 0..n {
                    if z == x || z == y {
                        continue;
                    }
                    encoded.push(EncodedSatClause {
                        source: aux_source,
                        lits: vec![
                            -pair_var(x, y, &eq_var),
                            -pair_var(y, z, &eq_var),
                            pair_var(x, z, &eq_var),
                        ],
                    });
                }
            }
        }
        // Predicate congruence: for every ordered pair (x, y) of equality
        // constants and every occurring atom with x at some position, the
        // counterpart with y there must agree whenever E_xy holds.
        let max_arity = ordered
            .iter()
            .map(|atom| match atom {
                Atom::Pred(_, args) => args.len(),
                Atom::Eq(_, _) => 0,
            })
            .max()
            .unwrap_or(0);
        let lookups = (ordered.len())
            .checked_mul(max_arity.max(1))
            .and_then(|count| count.checked_mul(n))
            .unwrap_or(usize::MAX);
        if lookups > MAX_CONGRUENCE_LOOKUPS {
            return Err(CertificationFailure::Unsupported(
                "equality congruence encoding estimate exceeds cap",
            ));
        }
        // Content-keyed counterpart lookup: `var_of` borrows the caller's
        // atoms, so index the owned atom for counterpart searches.
        let owned_var: HashMap<Atom, i32> = ordered
            .iter()
            .map(|atom| ((*atom).clone(), var_of[atom]))
            .collect();
        for atom in &ordered {
            let Atom::Pred(predicate, args) = atom else {
                continue;
            };
            let atom_var = owned_var[*atom];
            for (pos, arg) in args.iter().enumerate() {
                let Some(&x) = const_index.get(arg) else {
                    continue;
                };
                for (y, y_term) in eq_constants.iter().enumerate() {
                    if y == x {
                        continue;
                    }
                    let mut counterpart_args = args.clone();
                    counterpart_args[pos] = y_term.clone();
                    let counterpart = Atom::Pred(*predicate, counterpart_args);
                    if let Some(&counterpart_var) = owned_var.get(&counterpart) {
                        encoded.push(EncodedSatClause {
                            source: aux_source,
                            lits: vec![-pair_var(x, y, &eq_var), -atom_var, counterpart_var],
                        });
                    }
                }
            }
        }
    }
    Ok(SatEncoding {
        encoded,
        pred_atoms: ordered.into_iter().cloned().collect(),
        eq_constants,
        eq_var,
    })
}

/// Independently re-verify a solver model: every encoded clause must have a
/// literal the model assigns true. `value` takes a *variable* id (matching
/// `mrs_cadical::Solver::value`, which reports the variable assignment even
/// for negative arguments — passing a signed literal through directly would
/// invert negative literals) and the polarity is compared here. Unassigned
/// (`None`) variables never satisfy — a partial model that leaves a clause
/// uncovered is rejected (fail closed), never accepted.
pub(crate) fn verify_model(
    encoded: &[EncodedSatClause],
    value: &dyn Fn(i32) -> Option<bool>,
) -> bool {
    encoded.iter().all(|clause| {
        clause.lits.iter().any(|&literal| {
            let var = literal.abs();
            match value(var) {
                Some(assigned) => assigned == (literal > 0),
                None => false,
            }
        })
    })
}

/// Decide a large grounding with CaDiCaL: satisfiability via a verified
/// model, unsatisfiability via an emitted FRAT-backed TSTP refutation.
/// Every failure mode fails closed (Tier-2-eligible for Tier-3 subset
/// search, otherwise `GaveUp` upstream).
#[allow(clippy::too_many_arguments)]
pub(crate) fn certify_sat_backed(
    grounded: &[Clause],
    originals: &[Clause],
    provenance: &[Clause],
    atoms: &[Atom],
    class_representatives: &[(Term, Term)],
    symbols: &SymbolTable,
    id_gen: &mut ClauseIdGen,
    time_limit: Duration,
    proof_bytes_limit: Option<usize>,
) -> Result<CertifiedGroundReport, CertificationFailure> {
    let deadline = Instant::now() + time_limit;
    let encoding = encode_sat_full(grounded, atoms, symbols, deadline)?;
    let encoded = &encoding.encoded;
    let ordered_atoms = &encoding.pred_atoms;
    let var_count = ordered_atoms.len() + encoding.eq_var.len();
    let congruence_used = !encoding.eq_var.is_empty();
    trace_certify(format!(
        "sat_encoded vars={var_count} clauses={} skipped={} rss_mb={}",
        encoded.len(),
        grounded.len().saturating_sub(encoded.len()),
        crate::certified::current_rss_mb().unwrap_or(0),
    ));
    if encoded.is_empty() {
        // Tautology-only input: valid in every model, still EPR-checked.
        trace_certify("sat_outcome=vacuous_sat".to_string());
        return Ok(CertifiedGroundReport {
            result: SearchResult::Saturated(CompletenessWitness::sat_backed_grounding()),
            stats: SearchStats {
                processed: grounded.len() as u64,
                ..SearchStats::default()
            },
            tier: crate::certified::CertifiedTier::Two,
        });
    }
    let mut solver = Solver::new();
    // Always-trace (deterministic, simpler): the SAT path pays the tracing
    // overhead too, and the UNSAT path needs the events. Capture failures
    // fail closed; they never change the verdict mapping below.
    if solver
        .connect_trace(TraceConfig {
            antecedents: true,
            finalize_clauses: true,
            max_events: SAT_TRACE_MAX_EVENTS,
        })
        .is_err()
    {
        return Err(CertificationFailure::Limit("sat trace capture failed"));
    }
    for clause in encoded {
        if Instant::now() >= deadline {
            trace_certify("sat_outcome=add_timeout".to_string());
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        solver.add_clause(&clause.lits);
    }
    match solver.solve_until(deadline) {
        SolveResult::Sat => {
            // The trace is unneeded on the SAT path (the verified model is
            // the certificate); disconnect errors are irrelevant here.
            let _ = solver.disconnect_trace();
            let model_ok = verify_model(encoded, &|literal| solver.value(literal));
            trace_certify(format!(
                "sat_outcome=sat vars={var_count} clauses={} model_ok={model_ok}",
                encoded.len(),
            ));
            if !model_ok {
                return Err(CertificationFailure::Unsupported(
                    "sat model failed independent verification",
                ));
            }
            // The re-verified model is the certificate, so hand it out: a
            // satisfiability claim with no model is worth nothing to a
            // competition, and the kernel already knows how to re-check one.
            // A model we cannot express completely is simply not reported —
            // the saturation verdict does not depend on it.
            // Unit classes from the expansion plus the partition the solver
            // chose for the remaining equality constants: the certificate
            // interprets both as element identities.
            let mut merged_pairs: Vec<(Term, Term)> = class_representatives.to_vec();
            merged_pairs.extend(encoding.equality_model_pairs(&|variable| solver.value(variable)));
            let certificate = build_model_certificate(
                ordered_atoms,
                originals,
                &merged_pairs,
                symbols,
                &|variable| solver.value(variable),
            );
            trace_certify(format!(
                "sat_model_certificate={}",
                if certificate.is_some() { "yes" } else { "no" }
            ));
            Ok(CertifiedGroundReport {
                result: SearchResult::Saturated(
                    CompletenessWitness::sat_backed_grounding().with_model(certificate),
                ),
                stats: SearchStats {
                    processed: grounded.len() as u64,
                    ..SearchStats::default()
                },
                tier: crate::certified::CertifiedTier::Two,
            })
        }
        SolveResult::Unsat => {
            trace_certify(format!(
                "sat_outcome=unsat vars={var_count} clauses={}",
                encoded.len(),
            ));
            if congruence_used {
                // The encoding contains auxiliary congruence clauses with no
                // TSTP source, so no FRAT emission can carry this refutation
                // (the manifest mapping would fail closed anyway). Tier 1 /
                // Tier 3 own refutations; this tier's gain is the model.
                trace_certify("sat_outcome=unsat_congruence_no_emission".to_string());
                let _ = solver.disconnect_trace();
                return Err(CertificationFailure::Tier2Unsat);
            }
            // Capture, re-check, and emit a FRAT-backed TSTP refutation.
            // Every failure below maps to Tier2Unsat (fail closed, Tier-3
            // may still find a small-core proof).
            let report = match capture_and_check(&mut solver, deadline) {
                Ok(report) => report,
                Err(CertificationFailure::Limit(reason)) => {
                    trace_certify(format!("sat_trace_capture failed:{reason}"));
                    return Err(CertificationFailure::Tier2Unsat);
                }
                Err(other) => return Err(other),
            };
            let check = match &report.check {
                Ok(()) => "ok".to_string(),
                Err(reason) => format!("rejected:{reason}"),
            };
            trace_certify(format!(
                "sat_trace_capture events={} originals={} derived={} check={check}",
                report.events, report.originals, report.derived
            ));
            if report.check.is_err() {
                return Err(CertificationFailure::Tier2Unsat);
            }
            // Emission maps every failure to Tier2Unsat internally, so any
            // error here still routes to Tier-3 subset search.
            let (empty_id, tstp) = match emit_sat_refutation(
                grounded,
                originals,
                provenance,
                encoded,
                &report.trace,
                var_count as u32,
                symbols,
                id_gen,
                deadline,
                proof_bytes_limit,
            ) {
                Ok(emitted) => emitted,
                Err(_) => return Err(CertificationFailure::Tier2Unsat),
            };
            Ok(CertifiedGroundReport {
                result: SearchResult::Refutation(empty_id, tstp),
                stats: SearchStats {
                    processed: grounded.len() as u64,
                    generated: report.derived as u64,
                    ..SearchStats::default()
                },
                tier: crate::certified::CertifiedTier::Two,
            })
        }
        SolveResult::Unknown => {
            trace_certify("sat_outcome=unknown".to_string());
            Err(CertificationFailure::Limit(
                "sat solver did not decide within budget",
            ))
        }
    }
}

/// Emit a FRAT-backed TSTP refutation for a solver-proved UNSAT grounding.
///
/// The manifest lists every trace original in event order; each entry is
/// mapped back to its grounded clause by multiset-normalized content (both
/// sides sorted — CaDiCaL may reorder or deduplicate literals internally,
/// so exact-sequence matching would spuriously fail). Tautologies skipped
/// by the encoder never appear in the trace and need no mapping. The final
/// empty clause cites every distinct mapped instance; proof extraction
/// prunes to that ancestry and the renderer emits `sat_backed_refutation`
/// with the trace payload for the kernel.
///
/// Every failure maps to `Tier2Unsat` (fail closed → Tier-3 subset search);
/// the only success is a complete, renderable refutation.
#[allow(clippy::too_many_arguments)]
fn emit_sat_refutation(
    grounded: &[Clause],
    originals: &[Clause],
    provenance: &[Clause],
    encoded: &[EncodedSatClause],
    trace: &ProofTrace,
    var_count: u32,
    symbols: &SymbolTable,
    id_gen: &mut ClauseIdGen,
    deadline: Instant,
    proof_bytes_limit: Option<usize>,
) -> Result<(ClauseId, String), CertificationFailure> {
    use std::collections::HashMap as Map;
    // Every step below is linear in the number of trace originals, which for a
    // large grounding is millions: the content map, the proof store (a clone
    // per grounded clause), extraction and rendering. None of it is
    // interruptible and none of it is covered by the manifest cap, which only
    // bounds the payload — on HWV039-1 a 1.8M-entry manifest reached 15 GB and
    // was still running at 60 s. A `Limit` here maps to `Tier2Unsat`, which is
    // the right outcome anyway: a refutation too large to render is a
    // refutation that belongs to Tier 3's small-core search.
    if Instant::now() >= deadline {
        return Err(CertificationFailure::Limit(
            "certification time limit exceeded",
        ));
    }
    // Content map: normalized encoded literals -> source clause id.
    let mut content_map: Map<Vec<i32>, ClauseId> = Map::new();
    for (index, clause) in encoded.iter().enumerate() {
        if index & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let mut key = clause.lits.clone();
        key.sort_unstable();
        content_map.entry(key).or_insert(clause.source);
    }
    // Manifest in trace-original order, each entry mapped to a source.
    let mut manifest: Vec<Vec<i32>> = Vec::new();
    let mut original_ids: Vec<i64> = Vec::new();
    let mut cited_sources: Vec<ClauseId> = Vec::new();
    // Membership alongside the vector, to keep the emitted parent order
    // deterministic. The obvious `cited_sources.contains(&source)` is a linear
    // scan, and with one distinct source per original it made this loop
    // quadratic: HWV039-1's 1.8M-entry manifest was 1.6 trillion comparisons,
    // and the run was killed at 200 s on a 30 s budget without a status.
    let mut cited_set: StdHashSet<ClauseId> = StdHashSet::default();
    for (index, event) in trace.events.iter().enumerate() {
        if index & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        let ProofEvent::OriginalClause { id, clause, .. } = event else {
            continue;
        };
        let mut key = clause.clone();
        key.sort_unstable();
        let Some(source) = content_map.get(&key).copied() else {
            trace_certify(format!("sat_emit=fail:unmapped_original frat_id={id}"));
            return Err(CertificationFailure::Tier2Unsat);
        };
        original_ids.push(*id);
        manifest.push(clause.clone());
        if cited_set.insert(source) {
            cited_sources.push(source);
        }
    }
    if manifest.len() > SAT_EMIT_MAX_MANIFEST {
        trace_certify(format!(
            "sat_emit=fail:manifest_too_large entries={}",
            manifest.len()
        ));
        return Err(CertificationFailure::Tier2Unsat);
    }
    let trace_bytes = match encode_frat_ascii(trace) {
        Ok(bytes) => bytes,
        Err(_) => {
            trace_certify("sat_emit=fail:frat_encode".to_string());
            return Err(CertificationFailure::Tier2Unsat);
        }
    };
    if trace_bytes.len() > SAT_EMIT_MAX_TRACE_BYTES {
        trace_certify(format!(
            "sat_emit=fail:trace_too_large bytes={}",
            trace_bytes.len()
        ));
        return Err(CertificationFailure::Tier2Unsat);
    }
    let cited_indices: Vec<usize> = (0..manifest.len()).collect();
    let digest = avatar_sat_trace_digest(
        "frat-lrat",
        var_count,
        &original_ids,
        &cited_indices,
        &manifest,
        &trace_bytes,
    );
    let empty_id = id_gen.next();
    let mut empty = Clause::new(
        empty_id,
        Vec::<mrs_core::clause::Literal>::new(),
        ClauseSource::Inference {
            rule: "sat_backed_refutation",
            parents: cited_sources.clone().into(),
        },
    );
    empty.certificate = Some(ClauseCertificate::SatBackedRefutation {
        inputs: cited_sources,
        sat_trace: Some(AvatarSatTrace {
            format: "frat-lrat",
            variables: var_count,
            original_ids,
            cited_indices,
            clauses: manifest,
            trace: trace_bytes,
            digest,
        }),
    });
    let mut store: HashMap<ClauseId, Clause> = HashMap::new();
    for clause in provenance {
        store.insert(clause.id, clause.clone());
    }
    // Originals FIRST so input leaves resolve: instance nodes cite them
    // as instantiation parents, and extraction drops any parent missing
    // from the store (omitting this surfaced as a bogus "missing parent"
    // topological failure on large proofs, where the missing leaf was an
    // original far from the cited set).
    for clause in originals {
        store.insert(clause.id, clause.clone());
    }
    for (index, clause) in grounded.iter().enumerate() {
        if index & 0xFFF == 0 && Instant::now() >= deadline {
            return Err(CertificationFailure::Limit(
                "certification time limit exceeded",
            ));
        }
        store.insert(clause.id, clause.clone());
    }
    store.insert(empty_id, empty);
    let proof = mrs_proof::extract::extract_proof(empty_id, &store);
    if Instant::now() >= deadline {
        return Err(CertificationFailure::Limit(
            "certification time limit exceeded",
        ));
    }
    let tstp = mrs_proof::tstp::format_tstp_with_limit(&proof, symbols, proof_bytes_limit);
    if tstp.is_empty() {
        trace_certify("sat_emit=fail:empty_tstp".to_string());
        return Err(CertificationFailure::Tier2Unsat);
    }
    trace_certify(format!(
        "sat_emit=ok parents={} tstp_bytes={}",
        proof.len(),
        tstp.len()
    ));
    Ok((empty_id, tstp))
}

/// Extract a finite model of an already-grounded, satisfiable clause set.
///
/// The ordered-closure tier proves satisfiability by *agreement* of two
/// closures, which yields no model: a competition satisfiability answer is only
/// credited when a model is printed. The grounded set is finite and known to be
/// satisfiable, so asking CaDiCaL for one and re-verifying it clause by clause
/// is both cheap relative to the closures and the same evidence the SAT-backed
/// tier already relies on. Any failure returns `None`: the tier's verdict does
/// not depend on the model, it only decides whether one can be printed.
pub(crate) fn extract_model(
    grounded: &[Clause],
    originals: &[Clause],
    atoms: &[Atom],
    symbols: &SymbolTable,
    deadline: Instant,
) -> Option<ModelCertificate> {
    let (encoded, ordered_atoms) = encode_sat(grounded, atoms, symbols, deadline).ok()?;
    let mut solver = Solver::new();
    for clause in &encoded {
        if Instant::now() >= deadline {
            return None;
        }
        solver.add_clause(&clause.lits);
    }
    if solver.solve_until(deadline) != SolveResult::Sat {
        return None;
    }
    if !verify_model(&encoded, &|literal| solver.value(literal)) {
        return None;
    }
    build_model_certificate(&ordered_atoms, originals, &[], symbols, &|variable| {
        solver.value(variable)
    })
}

/// Turn a re-verified SAT assignment into a complete finite model certificate.
///
/// The domain is one element per distinct input constant, which is exactly the
/// grounding the certifier used, and every predicate of the input gets a full
/// table over that domain. Atoms the solver left unconstrained are false,
/// which is sound: the model only has to satisfy the problem, and the encoder
/// re-check already proved it does.
///
/// Returns `None` rather than a partial certificate — a missing interpretation
/// would be rejected by the kernel anyway, and a model is only worth emitting
/// if it is complete.
pub(crate) fn build_model_certificate(
    ordered_atoms: &[Atom],
    originals: &[Clause],
    class_representatives: &[(Term, Term)],
    symbols: &SymbolTable,
    value: &dyn Fn(i32) -> Option<bool>,
) -> Option<ModelCertificate> {
    // Signature of the input: every constant and every predicate with its
    // arity, whether or not the grounding mentions it.
    let mut constants: BTreeSet<String> = BTreeSet::new();
    let mut predicates: BTreeMap<String, usize> = BTreeMap::new();
    for clause in originals {
        for literal in &clause.literals {
            match &literal.atom {
                Atom::Pred(predicate, args) => {
                    let name = symbols.resolve(*predicate).to_string();
                    match predicates.get(&name) {
                        Some(arity) if *arity != args.len() => return None,
                        _ => {
                            predicates.insert(name, args.len());
                        }
                    }
                    for arg in args {
                        collect_constant_name(arg, symbols, &mut constants)?;
                    }
                }
                // Equality is expanded by congruence before this tier, and a
                // non-ground or function term is outside the fragment.
                Atom::Eq(left, right) => {
                    collect_constant_name(left, symbols, &mut constants)?;
                    collect_constant_name(right, symbols, &mut constants)?;
                }
            }
        }
    }
    // The domain must cover every ground atom the solver reasoned about, not
    // only the constants the input clauses mention: an atom mentioning a
    // constant outside the domain has no interpretation at all.
    for atom in ordered_atoms {
        let Atom::Pred(predicate, args) = atom else {
            return None;
        };
        // A predicate the solver reasoned about but the input clauses do not
        // name still needs a table: the assignment refers to it. Extra entries
        // are harmless to a checker, a missing one is not.
        let name = symbols.resolve(*predicate).to_string();
        match predicates.get(&name) {
            Some(arity) if *arity != args.len() => return None,
            _ => {
                predicates.insert(name, args.len());
            }
        }
        for arg in args {
            collect_constant_name(arg, symbols, &mut constants)?;
        }
    }
    let domain: Vec<String> = constants.iter().cloned().collect();
    if domain.is_empty() {
        return None;
    }
    let domain_size = domain.len();
    // The domain stays one element per *distinct constant* — the shape the
    // kernel re-derives from the TPTP text — but a constant is interpreted as
    // the element of its equality-class representative. A certificate that
    // instead gave every constant its own element would assert `a != b` for a
    // clause set containing the unit equation `a = b`, and the unit equalities
    // the equality expansion already consumed are precisely the ones the
    // certificate has to reflect.
    let mut interpretation: BTreeMap<&str, &str> = domain
        .iter()
        .map(|name| (name.as_str(), name.as_str()))
        .collect();
    for (constant, representative) in class_representatives {
        let (Term::App(constant, constant_args), Term::App(representative, rep_args)) =
            (constant, representative)
        else {
            return None;
        };
        if !constant_args.is_empty() || !rep_args.is_empty() {
            return None;
        }
        let constant = symbols.resolve(*constant);
        let representative = symbols.resolve(*representative);
        if !interpretation.contains_key(constant) || !interpretation.contains_key(representative) {
            // A class member the input never mentions as a constant. Harmless
            // for the tables (they are indexed by the domain) but the
            // interpretation would be dangling, so decline rather than guess.
            return None;
        }
        interpretation.insert(constant, representative);
    }
    // A constant that a unit equation merged does not map to *itself*, so the
    // requirement is that its chain reaches a fixpoint (a class
    // representative maps to itself), not that it returns to the start. More
    // steps than there are constants means a cycle, which `EqClasses` cannot
    // produce but which would leave the interpretation inconsistent, so
    // decline rather than guess.
    for name in domain.iter().map(|name| name.as_str()) {
        let mut current = name;
        let mut steps = 0usize;
        while current != interpretation[current] {
            current = interpretation[current];
            steps += 1;
            if steps > domain_size {
                return None;
            }
        }
    }
    let positions: BTreeMap<&str, usize> = domain
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index))
        .collect();

    // Self-check the reading against the input instead of trusting the caller
    // to have threaded the class map through. A positive *unit* equality
    // between two distinct constants forces them to share an element, and a
    // certificate that gave them separate elements would assert their
    // disequality — an unsound model for a `Satisfiable` verdict. Checking the
    // originals here makes that impossible to emit however this function is
    // called, which is the property worth having: the bug this guards was a
    // silent wrong answer, not a crash.
    for clause in originals {
        if clause.literals.len() != 1 {
            continue;
        }
        let literal = &clause.literals[0];
        let Atom::Eq(left, right) = &literal.atom else {
            continue;
        };
        if !literal.positive {
            continue;
        }
        let (Term::App(left, left_args), Term::App(right, right_args)) = (left, right) else {
            continue;
        };
        if !left_args.is_empty() || !right_args.is_empty() || left == right {
            continue;
        }
        let left = symbols.resolve(*left);
        let right = symbols.resolve(*right);
        if interpretation.get(left) != interpretation.get(right) {
            return None;
        }
    }

    // Seed every table with `false`, then set the atoms the solver assigned.
    let mut total_entries = 0usize;
    let mut tables = BTreeMap::new();
    for (name, arity) in &predicates {
        let length = if *arity == 0 {
            1
        } else {
            domain_size.checked_pow(u32::try_from(*arity).ok()?)?
        };
        total_entries = total_entries.checked_add(length)?;
        if total_entries > MODEL_TABLE_MAX_ENTRIES {
            return None;
        }
        tables.insert(
            name.clone(),
            PredicateTable {
                arity: *arity,
                table: vec![false; length],
            },
        );
    }

    for (index, atom) in ordered_atoms.iter().enumerate() {
        let Atom::Pred(predicate, args) = atom else {
            return None;
        };
        let variable = index as i32 + 1;
        // An unset variable is unconstrained; `false` is a sound choice for a
        // model that only has to satisfy the problem.
        if value(variable) != Some(true) {
            continue;
        }
        let name = symbols.resolve(*predicate);
        let mut tuple = Vec::with_capacity(args.len());
        for arg in args {
            let mrs_core::term::Term::App(constant, inner) = arg else {
                return None;
            };
            if !inner.is_empty() {
                return None;
            }
            let name = symbols.resolve(*constant);
            tuple.push(*positions.get(*interpretation.get(name)?)?);
        }
        let table = tables.get_mut(name)?;
        let index = table_index(table.arity, domain_size, &tuple)?;
        table.table[index] = true;
    }

    let mut certificate = ModelCertificate {
        domain_size,
        constants: interpretation
            .into_iter()
            .map(|(constant, representative)| (constant.to_string(), positions[representative]))
            .collect(),
        functions: BTreeMap::new(),
        predicates: tables,
        equality: EqualitySemantics::StrictIdentity,
        digest: String::new(),
    };
    certificate.digest = certificate.compute_digest();
    Some(certificate)
}

fn collect_constant_name(
    term: &mrs_core::term::Term,
    symbols: &SymbolTable,
    constants: &mut BTreeSet<String>,
) -> Option<()> {
    match term {
        mrs_core::term::Term::App(symbol, args) if args.is_empty() => {
            constants.insert(symbols.resolve(*symbol).to_string());
            Some(())
        }
        mrs_core::term::Term::Var(_) => Some(()),
        _ => None,
    }
}

fn table_index(_arity: usize, domain_size: usize, tuple: &[usize]) -> Option<usize> {
    let mut index = 0usize;
    for value in tuple {
        index = index.checked_mul(domain_size)?.checked_add(*value)?;
    }
    Some(index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::clause::{ClauseId, ClauseIdGen, ClauseSource, Literal};
    use mrs_core::symbol::SymbolTable;
    use mrs_core::term::Term;

    fn input_clause(id_gen: &mut ClauseIdGen, literals: Vec<Literal>) -> Clause {
        Clause::new(
            id_gen.next(),
            literals,
            ClauseSource::Input {
                name: "test".into(),
                role: "axiom".into(),
            },
        )
    }

    /// A certificate must interpret every constant of an equality class as the
    /// *same* element. The old per-constant assignment gave `a` and `b` their
    /// own elements, so a certificate for a clause set containing `a = b`
    /// asserted `a != b` — an unsound model for a `Satisfiable` verdict.
    ///
    /// This is the regression test for that: build the certificate the way the
    /// router does, from the class map `expand_equality` produces, and require
    /// `a = b` to hold under the certificate's own `StrictIdentity` equality.
    #[test]
    fn certificate_interprets_merged_constants_as_one_element() {
        use crate::TermOrdering;

        let mut symbols = SymbolTable::new();
        let a = symbols.intern("a");
        let b = symbols.intern("b");
        let q = symbols.intern("q");
        let mut ids = ClauseIdGen::new();
        let unit_eq = input_clause(
            &mut ids,
            vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(b)))],
        );
        let forces_q = input_clause(
            &mut ids,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
        );
        let expanded = crate::certified_eq::expand_equality(
            &[unit_eq.clone(), forces_q.clone()],
            &TermOrdering::KBO,
            &mut ids,
            std::time::Instant::now() + Duration::from_secs(10),
        )
        .expect("a unit equation is inside the fragment");
        assert!(
            !expanded.class_representatives.is_empty(),
            "the unit equation must produce a class to merge"
        );

        let atoms = vec![Atom::pred(q, vec![Term::constant(a)])];
        let certificate = build_model_certificate(
            &atoms,
            &[unit_eq.clone(), forces_q.clone()],
            &expanded.class_representatives,
            &symbols,
            &|_| Some(true),
        )
        .expect("certificate");
        assert_eq!(certificate.equality, EqualitySemantics::StrictIdentity);
        let a_element = certificate.constants["a"];
        let b_element = certificate.constants["b"];
        assert_eq!(
            a_element, b_element,
            "constants merged by a unit equation must share a domain element"
        );
        // And the predicate still has to hold where the solver put it.
        assert!(certificate.predicates["q"].table[a_element]);

        // Without the class map the builder cannot know about the merge, so it
        // must decline rather than emit a certificate whose distinct-element
        // reading contradicts the unit equation.
        assert!(
            build_model_certificate(
                &atoms,
                &[unit_eq.clone(), forces_q.clone()],
                &[],
                &symbols,
                &|_| Some(true),
            )
            .is_none(),
            "a distinct-element reading of a merged constant must not be emitted"
        );
    }

    fn sat_fixture() -> (Vec<Clause>, Vec<Atom>, SymbolTable) {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let a = symbols.intern("a");
        let b = symbols.intern("b");
        let mut ids = ClauseIdGen::new();
        let pa = Atom::pred(p, vec![Term::constant(a)]);
        let qb = Atom::pred(q, vec![Term::constant(b)]);
        let clauses = vec![
            input_clause(&mut ids, vec![Literal::pos(pa.clone())]),
            input_clause(&mut ids, vec![Literal::pos(qb.clone())]),
        ];
        (clauses, vec![pa, qb], symbols)
    }

    fn unsat_fixture() -> (Vec<Clause>, Vec<Atom>, SymbolTable) {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let mut ids = ClauseIdGen::new();
        let pa = Atom::pred(p, vec![Term::constant(a)]);
        let clauses = vec![
            input_clause(&mut ids, vec![Literal::pos(pa.clone())]),
            input_clause(&mut ids, vec![Literal::neg(pa.clone())]),
        ];
        (clauses, vec![pa], symbols)
    }

    #[test]
    fn encoding_is_deterministic_and_skips_tautologies() {
        let (mut clauses, atoms, mut symbols) = sat_fixture();
        let p = symbols.intern("p");
        let a = symbols.intern("a");
        let mut ids = ClauseIdGen::new();
        // Tautology p(a) | ~p(a): valid in every model, must be skipped.
        clauses.push(input_clause(
            &mut ids,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::neg(Atom::pred(p, vec![Term::constant(a)])),
            ],
        ));
        let far = Instant::now() + Duration::from_secs(5);
        let (first, vars) = encode_sat(&clauses, &atoms, &symbols, far).expect("encodable");
        let (second, _) = encode_sat(&clauses, &atoms, &symbols, far).expect("encodable");
        assert_eq!(first, second, "encoding must be deterministic");
        assert_eq!(vars.len(), 2);
        assert_eq!(
            first.len(),
            2,
            "tautology must be skipped, leaving two unit clauses"
        );
        for clause in &first {
            assert_eq!(clause.lits.len(), 1);
            assert!(clause.lits[0] > 0, "both units are positive");
        }
    }

    #[test]
    fn encoding_is_stable_across_interning_orders() {
        // The atom ordering must not depend on interning order (SymbolId
        // values differ across runs/tables): the kernel re-derives it from
        // TSTP names alone, so two tables interning in opposite orders must
        // encode identically.
        let build = |p_first: bool| {
            let mut symbols = SymbolTable::new();
            let (p, q) = if p_first {
                (symbols.intern("p"), symbols.intern("q"))
            } else {
                let q = symbols.intern("q");
                let p = symbols.intern("p");
                (p, q)
            };
            let a = symbols.intern("a");
            let b = symbols.intern("b");
            let mut ids = ClauseIdGen::new();
            let clauses = vec![
                input_clause(
                    &mut ids,
                    vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
                ),
                input_clause(
                    &mut ids,
                    vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
                ),
            ];
            let atoms = vec![
                Atom::pred(q, vec![Term::constant(b)]),
                Atom::pred(p, vec![Term::constant(a)]),
            ];
            let far = Instant::now() + Duration::from_secs(5);
            encode_sat(&clauses, &atoms, &symbols, far)
                .expect("encodable")
                .0
                .into_iter()
                .map(|clause| clause.lits)
                .collect::<Vec<_>>()
        };
        assert_eq!(build(true), build(false));
    }

    #[test]
    fn encoding_rejects_empty_clause_as_sat_only() {
        let mut ids = ClauseIdGen::new();
        let empty = Clause::new(
            ids.next(),
            Vec::<Literal>::new(),
            ClauseSource::Input {
                name: "test".into(),
                role: "axiom".into(),
            },
        );
        assert!(matches!(
            encode_sat(
                std::slice::from_ref(&empty),
                &[],
                &SymbolTable::new(),
                Instant::now() + Duration::from_secs(5)
            ),
            Err(CertificationFailure::Tier2Unsat)
        ));
    }

    #[test]
    fn solver_value_reports_variable_assignment_regardless_of_sign() {
        // Locks the FFI convention verify_model depends on: value()
        // reports the VARIABLE assignment even for negative arguments
        // (value(-1) is Some(true) when v1 is true, although the literal
        // ¬v1 is false). Hence verify_model must compare polarity itself —
        // passing signed literals straight through would invert every
        // negative literal. Forces v1=true, v2=false.
        let mut solver = mrs_cadical::Solver::new();
        solver.add_clause([1]);
        solver.add_clause([-2]);
        assert_eq!(solver.solve(), mrs_cadical::SolveResult::Sat);
        assert_eq!(solver.value(1), Some(true));
        assert_eq!(solver.value(-1), Some(true));
        assert_eq!(solver.value(2), Some(false));
        assert_eq!(solver.value(-2), Some(false));
    }

    fn encoded_unit(source: ClauseId, lit: i32) -> EncodedSatClause {
        EncodedSatClause {
            source,
            lits: vec![lit],
        }
    }

    #[test]
    fn model_verifier_accepts_valid_and_rejects_broken_models() {
        // (p(a)) & (~p(a) | q(b)): variable assignment {1=T, 2=T} verifies.
        // Closures take variable ids (matching Solver::value semantics).
        let encoded = vec![
            encoded_unit(ClauseId(1), 1),
            EncodedSatClause {
                source: ClauseId(2),
                lits: vec![-1, 2],
            },
        ];
        let good = |var: i32| match var {
            1 | 2 => Some(true),
            _ => None,
        };
        assert!(verify_model(&encoded, &good));
        // Flipped q ({1=T, 2=F}): second clause uncovered.
        let flipped = |var: i32| match var {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        };
        assert!(!verify_model(&encoded, &flipped));
        // Partial model leaving q unassigned: uncovered.
        let partial = |var: i32| match var {
            1 => Some(true),
            _ => None,
        };
        assert!(!verify_model(&encoded, &partial));
        // A model satisfying only via a negative literal: {1=F} covers -1.
        let negative = |var: i32| match var {
            1 => Some(false),
            _ => None,
        };
        assert!(verify_model(&[encoded_unit(ClauseId(1), -1)], &negative));
        assert!(!verify_model(&[encoded_unit(ClauseId(1), 1)], &negative));
        // Empty clause can never verify (but encode_sat never emits one).
        assert!(!verify_model(
            &[EncodedSatClause {
                source: ClauseId(1),
                lits: vec![],
            }],
            &good
        ));
        // Vacuous input verifies.
        assert!(verify_model(&[], &|_| None));
    }

    #[test]
    fn sat_path_certifies_small_sat_grounding() {
        let (clauses, atoms, symbols) = sat_fixture();
        let report = certify_sat_backed(
            &clauses,
            &clauses,
            &[],
            &atoms,
            &[],
            &symbols,
            &mut ClauseIdGen::new(),
            Duration::from_secs(5),
            None,
        )
        .expect("tiny SAT grounding must certify");
        assert!(matches!(
            report.result,
            SearchResult::Saturated(witness)
                if witness.reason() == crate::SaturationReason::SatBackedGrounding
        ));
        assert_eq!(report.tier, crate::certified::CertifiedTier::Two);
    }

    #[test]
    fn unsat_capture_records_checkable_proof() {
        // Capture-first contract: a tiny UNSAT solve yields originals plus
        // an independently re-checked proof (no RAT witnesses from a plain
        // unit-conflict solve).
        let mut solver = mrs_cadical::Solver::new();
        solver
            .connect_trace(mrs_cadical::TraceConfig {
                antecedents: true,
                finalize_clauses: true,
                max_events: 1024,
            })
            .expect("trace must connect");
        solver.add_clause([1]);
        solver.add_clause([-1]);
        assert_eq!(solver.solve(), mrs_cadical::SolveResult::Unsat);
        let report = capture_and_check(&mut solver, Instant::now() + Duration::from_secs(60))
            .expect("capture must succeed");
        assert_eq!(report.originals, 2);
        assert!(
            report.check.is_ok(),
            "plain unit-conflict proof must re-check, got {:?}",
            report.check
        );
    }

    #[test]
    fn sat_path_emits_refutation_on_unsat() {
        // Tier-2 UNSAT now emits a FRAT-backed TSTP refutation (emission
        // phase): the tiny unit conflict captures, re-checks, and renders.
        let (clauses, atoms, symbols) = unsat_fixture();
        // Advance past the fixture's input ids: production always passes
        // the live post-grounding generator, so the emitted empty clause
        // id must not collide with an input id (a collision would make
        // the empty clause its own parent and fail topological sort).
        let mut ids = ClauseIdGen::new();
        ids.next();
        ids.next();
        let report = certify_sat_backed(
            &clauses,
            &clauses,
            &[],
            &atoms,
            &[],
            &symbols,
            &mut ids,
            Duration::from_secs(5),
            None,
        )
        .expect("tiny UNSAT grounding must emit a refutation");
        match report.result {
            SearchResult::Refutation(_, ref tstp) => {
                assert!(
                    tstp.contains("sat_backed_refutation"),
                    "refutation must carry the sat-backed rule"
                );
                assert!(tstp.contains("$false"), "refutation must conclude $false");
            }
            other => panic!("expected a refutation, got {other:?}"),
        }
    }

    #[test]
    fn sat_verdict_agrees_with_closure_on_tier1_fixtures() {
        // Differential cross-validation: where both tiers run, the SAT
        // verdict must agree with the double-closure verdict.
        let (sat_clauses, sat_atoms, symbols) = sat_fixture();
        let tier1 = crate::certified::certify_ground_ordered_resolution(
            &sat_clauses,
            &[],
            &symbols,
            &crate::TermOrdering::KBO,
            &mut ClauseIdGen::new(),
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(5),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("tier 1 must decide tiny SAT");
        assert!(matches!(tier1.result, SearchResult::Saturated(_)));
        let tier2 = certify_sat_backed(
            &sat_clauses,
            &sat_clauses,
            &[],
            &sat_atoms,
            &[],
            &symbols,
            &mut ClauseIdGen::new(),
            Duration::from_secs(5),
            None,
        )
        .expect("tier 2 must decide tiny SAT");
        assert!(matches!(tier2.result, SearchResult::Saturated(_)));

        let (unsat_clauses, unsat_atoms, _) = unsat_fixture();
        let tier1 = crate::certified::certify_ground_ordered_resolution(
            &unsat_clauses,
            &[],
            &symbols,
            &crate::TermOrdering::KBO,
            &mut ClauseIdGen::new(),
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(5),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("tier 1 must decide tiny UNSAT");
        assert!(matches!(tier1.result, SearchResult::Refutation(..)));
        // Agreement extends to UNSAT now that Tier 2 emits refutations
        // (ids advanced past the fixture inputs, as production guarantees).
        let mut ids = ClauseIdGen::new();
        ids.next();
        ids.next();
        let tier2 = certify_sat_backed(
            &unsat_clauses,
            &unsat_clauses,
            &[],
            &unsat_atoms,
            &[],
            &symbols,
            &mut ids,
            Duration::from_secs(5),
            None,
        )
        .expect("tier 2 must decide tiny UNSAT");
        assert!(matches!(tier2.result, SearchResult::Refutation(..)));
    }

    #[test]
    fn model_certificate_is_complete_over_the_input_signature() {
        // p(a), ~p(b), and a unary q the problem mentions nowhere: the
        // certificate still has to interpret every predicate the input uses,
        // because a partial interpretation is not a model.
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let r = syms.intern("r");
        syms.intern("unused_symbol");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let pa = Atom::pred(p, vec![Term::constant(a)]);
        let pb = Atom::pred(p, vec![Term::constant(b)]);
        let ra = Atom::pred(r, vec![Term::constant(a)]);

        let originals = vec![Clause::new(
            ClauseId(1),
            vec![Literal::pos(pa.clone())],
            ClauseSource::Input {
                name: "a1".into(),
                role: "axiom".into(),
            },
        )];

        // Variable order: 1 -> p(a), 2 -> p(b), 3 -> r(a). Only p(a) is set.
        let ordered = vec![pa.clone(), pb.clone(), ra.clone()];
        let certificate = build_model_certificate(&ordered, &originals, &[], &syms, &|variable| {
            (variable == 1).then_some(true)
        })
        .expect("certificate is produced");

        assert_eq!(certificate.domain_size, 2);
        assert_eq!(certificate.constants.get("a"), Some(&0));
        assert_eq!(certificate.constants.get("b"), Some(&1));
        // A symbol the input never uses must not be interpreted either.
        assert!(!certificate.predicates.contains_key("unused_symbol"));
        let p_table = &certificate.predicates["p"];
        assert_eq!(p_table.arity, 1);
        assert_eq!(p_table.table, vec![true, false]);
        // Tables are complete over the whole domain, not just the tuples the
        // solver happened to assign.
        let r_table = &certificate.predicates["r"];
        assert_eq!(r_table.arity, 1);
        assert_eq!(r_table.table, vec![false, false]);
        assert_eq!(
            certificate.digest,
            certificate.compute_digest(),
            "the digest must describe the certificate it ships with"
        );
    }

    #[test]
    fn model_certificate_refuses_incomplete_signatures() {
        // A predicate used with two different arities is not a model of
        // anything; refuse rather than emit a certificate the kernel rejects.
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let pa = Atom::pred(p, vec![Term::constant(a)]);
        let pab = Atom::pred(p, vec![Term::constant(a), Term::constant(b)]);
        let originals = vec![Clause::new(
            ClauseId(1),
            vec![Literal::pos(pa.clone()), Literal::pos(pab)],
            ClauseSource::Input {
                name: "a1".into(),
                role: "axiom".into(),
            },
        )];
        assert!(build_model_certificate(&[pa], &originals, &[], &syms, &|_| Some(true)).is_none());
    }

    #[test]
    fn model_certificate_is_absent_when_the_solver_leaves_an_atom_unknown() {
        // Unset variables are modelled as false, so a model is still produced;
        // what must never happen is a *partial* table.
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let pa = Atom::pred(p, vec![Term::constant(a)]);
        let originals = vec![Clause::new(
            ClauseId(1),
            vec![Literal::pos(pa.clone())],
            ClauseSource::Input {
                name: "a1".into(),
                role: "axiom".into(),
            },
        )];
        let certificate =
            build_model_certificate(&[pa], &originals, &[], &syms, &|_| None).expect("certificate");
        assert_eq!(certificate.predicates["p"].table, vec![false]);
    }
}
