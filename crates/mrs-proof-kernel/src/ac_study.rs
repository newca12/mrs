//! Principled AC Replay, Alpha-Renaming, and Literal-Permutation Study Module.
//!
//! Evaluates:
//! 1. Canonical state deduplication in AC search fallbacks.
//! 2. Fail-closed structural planning from untrusted producer `ac_witness` advice.
//! 3. Diagnostics and comparative metrics for the residual AC/transport failures.

use crate::{Literal, VerificationLimits};
use mrs_core::{Atom, SymbolTable, Term, VarId};
use std::collections::{HashMap, HashSet};

/// Parse a TPTP CNF formula clause and compute its unique `CanonicalClause`.
pub fn canonicalize_tptp_clause(input: &str) -> Result<CanonicalClause, String> {
    let parsed = mrs_tptp::parse_tptp(input).map_err(|e| e.to_string())?;
    let formula = parsed.formulas.first().ok_or("no formula in input")?;
    let mut symbols = SymbolTable::new();
    let lits =
        crate::verus::supported_clause(&mut symbols, formula, VerificationLimits::default())?;
    canonicalize_clause(&lits, &symbols)
}

/// Parse multiple TPTP CNF formula clauses sharing one `SymbolTable`
/// and compute their unique `CanonicalClause` keys.
pub fn canonicalize_tptp_clauses_shared_symbols(
    inputs: &[&str],
) -> Result<Vec<CanonicalClause>, String> {
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits::default();
    let mut res = Vec::with_capacity(inputs.len());
    for input in inputs {
        let parsed = mrs_tptp::parse_tptp(input).map_err(|e| e.to_string())?;
        let formula = parsed.formulas.first().ok_or("no formula in input")?;
        let lits = crate::verus::supported_clause(&mut symbols, formula, limits)?;
        res.push(canonicalize_clause(&lits, &symbols)?);
    }
    Ok(res)
}
/// Measure deduplication metrics over a slice of raw TPTP clause strings sharing a `SymbolTable`.
pub fn measure_tptp_clause_deduplication(inputs: &[&str]) -> Result<DeduplicationMetrics, String> {
    let mut clauses = Vec::with_capacity(inputs.len());
    let mut symbols = SymbolTable::new();
    let limits = VerificationLimits::default();
    for input in inputs {
        let parsed = mrs_tptp::parse_tptp(input).map_err(|e| e.to_string())?;
        let formula = parsed.formulas.first().ok_or("no formula in input")?;
        let lits = crate::verus::supported_clause(&mut symbols, formula, limits)?;
        clauses.push(lits);
    }
    measure_clause_deduplication(&clauses, &symbols)
}

/// A canonically normalized term representation for deterministic equivalence testing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CanonicalTerm {
    Var(u32),
    App(String, Vec<CanonicalTerm>),
}

/// A canonically normalized atom representation for deterministic equivalence testing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CanonicalAtom {
    Pred(String, Vec<CanonicalTerm>),
    Eq(CanonicalTerm, CanonicalTerm),
}

/// A canonically normalized literal representation.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CanonicalLiteral {
    pub positive: bool,
    pub atom: CanonicalAtom,
}

/// A canonical clause representation:
/// - Symbol names, rather than per-parse `SymbolId` encounter order, are stored.
/// - Equality literals are oriented canonically ($s \le t$).
/// - Variable numbers minimize the key across alpha-equivalence class profiles.
/// - Literals are sorted deterministically.
///
/// Within the bounded work allowance, any two clauses that differ only by
/// variable renaming (alpha-equivalence), equality orientation symmetry or
/// literal permutation produce identical `CanonicalClause` instances. Work
/// exhaustion returns an error; it never falls back to an unstable key.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CanonicalClause {
    pub literals: Vec<CanonicalLiteral>,
}

const MAX_CANONICAL_VARIABLE_WORK: usize = 200_000;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ShapeTerm {
    Var,
    App(String, Vec<ShapeTerm>),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ShapeAtom {
    Pred(String, Vec<ShapeTerm>),
    Eq(ShapeTerm, ShapeTerm),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct LiteralShape {
    positive: bool,
    atom: ShapeAtom,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct VariableOccurrence {
    literal: LiteralShape,
    path: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct VariableProfile {
    occurrences: Vec<VariableOccurrence>,
}

fn shape_term(term: &Term, symbols: &SymbolTable) -> ShapeTerm {
    match term {
        Term::Var(_) => ShapeTerm::Var,
        Term::App(symbol, args) => ShapeTerm::App(
            symbols.resolve(*symbol).to_owned(),
            args.iter().map(|arg| shape_term(arg, symbols)).collect(),
        ),
    }
}

fn literal_shape(literal: &Literal, symbols: &SymbolTable) -> LiteralShape {
    let atom = match &literal.atom {
        Atom::Pred(symbol, args) => ShapeAtom::Pred(
            symbols.resolve(*symbol).to_owned(),
            args.iter().map(|arg| shape_term(arg, symbols)).collect(),
        ),
        Atom::Eq(left, right) => {
            let mut terms = [shape_term(left, symbols), shape_term(right, symbols)];
            terms.sort();
            ShapeAtom::Eq(terms[0].clone(), terms[1].clone())
        }
    };
    LiteralShape {
        positive: literal.positive,
        atom,
    }
}

fn collect_term_occurrences(
    term: &Term,
    literal: &LiteralShape,
    path: &mut Vec<usize>,
    profiles: &mut HashMap<VarId, Vec<VariableOccurrence>>,
) {
    match term {
        Term::Var(variable) => profiles
            .entry(*variable)
            .or_default()
            .push(VariableOccurrence {
                literal: literal.clone(),
                path: path.clone(),
            }),
        Term::App(_, args) => {
            for (index, arg) in args.iter().enumerate() {
                path.push(index + 1);
                collect_term_occurrences(arg, literal, path, profiles);
                path.pop();
            }
        }
    }
}

fn variable_profile_groups(clause: &[Literal], symbols: &SymbolTable) -> Vec<Vec<VarId>> {
    let mut profiles: HashMap<VarId, Vec<VariableOccurrence>> = HashMap::new();
    for literal in clause {
        let shape = literal_shape(literal, symbols);
        match &literal.atom {
            Atom::Pred(_, args) => {
                for (index, arg) in args.iter().enumerate() {
                    collect_term_occurrences(arg, &shape, &mut vec![0, index], &mut profiles);
                }
            }
            Atom::Eq(left, right) => {
                let left_shape = shape_term(left, symbols);
                let right_shape = shape_term(right, symbols);
                match left_shape.cmp(&right_shape) {
                    std::cmp::Ordering::Less => {
                        collect_term_occurrences(left, &shape, &mut vec![1, 0], &mut profiles);
                        collect_term_occurrences(right, &shape, &mut vec![1, 1], &mut profiles);
                    }
                    std::cmp::Ordering::Greater => {
                        collect_term_occurrences(right, &shape, &mut vec![1, 0], &mut profiles);
                        collect_term_occurrences(left, &shape, &mut vec![1, 1], &mut profiles);
                    }
                    // Equal alpha-abstract shapes are the equality-symmetric
                    // case. Do not let the original side position create a
                    // distinction that flipping the equality could erase.
                    std::cmp::Ordering::Equal => {
                        collect_term_occurrences(left, &shape, &mut vec![1], &mut profiles);
                        collect_term_occurrences(right, &shape, &mut vec![1], &mut profiles);
                    }
                }
            }
        }
    }
    let mut grouped: Vec<(VariableProfile, Vec<VarId>)> = profiles
        .into_iter()
        .map(|(variable, mut occurrences)| {
            occurrences.sort();
            (VariableProfile { occurrences }, vec![variable])
        })
        .collect();
    grouped.sort_by(|left, right| left.0.cmp(&right.0));
    let mut merged: Vec<(VariableProfile, Vec<VarId>)> = Vec::new();
    for (profile, variables) in grouped {
        if let Some((previous, existing)) = merged.last_mut()
            && *previous == profile
        {
            existing.extend(variables);
        } else {
            merged.push((profile, variables));
        }
    }
    merged
        .into_iter()
        .map(|(_, mut variables)| {
            variables.sort_unstable();
            variables
        })
        .collect()
}

fn canonical_term(
    term: &Term,
    mapping: &HashMap<VarId, u32>,
    symbols: &SymbolTable,
) -> CanonicalTerm {
    match term {
        Term::Var(variable) => CanonicalTerm::Var(
            *mapping
                .get(variable)
                .expect("all clause variables receive a canonical number"),
        ),
        Term::App(symbol, args) => CanonicalTerm::App(
            symbols.resolve(*symbol).to_owned(),
            args.iter()
                .map(|arg| canonical_term(arg, mapping, symbols))
                .collect(),
        ),
    }
}

fn canonical_with_mapping(
    clause: &[Literal],
    mapping: &HashMap<VarId, u32>,
    symbols: &SymbolTable,
) -> CanonicalClause {
    let mut literals = clause
        .iter()
        .map(|literal| {
            let atom = match &literal.atom {
                Atom::Pred(symbol, args) => CanonicalAtom::Pred(
                    symbols.resolve(*symbol).to_owned(),
                    args.iter()
                        .map(|arg| canonical_term(arg, mapping, symbols))
                        .collect(),
                ),
                Atom::Eq(left, right) => {
                    let mut terms = [
                        canonical_term(left, mapping, symbols),
                        canonical_term(right, mapping, symbols),
                    ];
                    terms.sort();
                    CanonicalAtom::Eq(terms[0].clone(), terms[1].clone())
                }
            };
            CanonicalLiteral {
                positive: literal.positive,
                atom,
            }
        })
        .collect::<Vec<_>>();
    literals.sort();
    CanonicalClause { literals }
}

#[allow(clippy::too_many_arguments)]
fn enumerate_group_permutations(
    groups: &[Vec<VarId>],
    group_index: usize,
    next_label: u32,
    mapping: &mut HashMap<VarId, u32>,
    current_group: &mut [bool],
    clause: &[Literal],
    symbols: &SymbolTable,
    work: &mut usize,
    best: &mut Option<CanonicalClause>,
) -> Result<(), String> {
    *work = work
        .checked_add(1)
        .ok_or("canonical clause variable-permutation work overflow")?;
    if *work > MAX_CANONICAL_VARIABLE_WORK {
        return Err("canonical clause variable-permutation work ceiling".into());
    }
    if group_index == groups.len() {
        let candidate = canonical_with_mapping(clause, mapping, symbols);
        if best.as_ref().is_none_or(|previous| candidate < *previous) {
            *best = Some(candidate);
        }
        return Ok(());
    }
    if current_group.iter().all(|used| *used) {
        if group_index + 1 == groups.len() {
            enumerate_group_permutations(
                groups,
                group_index + 1,
                next_label + groups[group_index].len() as u32,
                mapping,
                &mut [],
                clause,
                symbols,
                work,
                best,
            )
        } else {
            enumerate_group_permutations(
                groups,
                group_index + 1,
                next_label + groups[group_index].len() as u32,
                mapping,
                &mut vec![false; groups[group_index + 1].len()],
                clause,
                symbols,
                work,
                best,
            )
        }
    } else {
        let position = next_label + current_group.iter().filter(|used| **used).count() as u32;
        for variable_index in 0..current_group.len() {
            if current_group[variable_index] {
                continue;
            }
            current_group[variable_index] = true;
            mapping.insert(groups[group_index][variable_index], position);
            let result = enumerate_group_permutations(
                groups,
                group_index,
                next_label,
                mapping,
                current_group,
                clause,
                symbols,
                work,
                best,
            );
            mapping.remove(&groups[group_index][variable_index]);
            current_group[variable_index] = false;
            result?;
        }
        Ok(())
    }
}

/// Convert an unnormalized clause into a deterministic canonical key modulo
/// variable bijection, literal permutation and equality orientation.
///
/// The profile partition removes non-symmetric variable permutations. Residual
/// symmetries are enumerated exactly under a bounded work budget; exhaustion is
/// reported as an error instead of returning an alpha-dependent key.
pub(crate) fn canonicalize_clause(
    clause: &[Literal],
    symbols: &SymbolTable,
) -> Result<CanonicalClause, String> {
    let groups = variable_profile_groups(clause, symbols);
    let mut best = None;
    let mut work = 0;
    let mut mapping = HashMap::new();
    let first_group = groups.first().map(Vec::len).unwrap_or(0);
    enumerate_group_permutations(
        &groups,
        0,
        0,
        &mut mapping,
        &mut vec![false; first_group],
        clause,
        symbols,
        &mut work,
        &mut best,
    )?;
    best.ok_or_else(|| "canonical clause has no variable assignment".into())
}

/// Statistics collected when measuring deduplication efficiency.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DeduplicationMetrics {
    pub raw_states_generated: usize,
    pub exact_structural_unique: usize,
    pub canonical_unique: usize,
    pub alpha_perm_redundant_states: usize,
}

impl DeduplicationMetrics {
    /// Percentage of states saved by canonical deduplication over exact structural deduplication.
    pub fn redundancy_reduction_percent(&self) -> f64 {
        if self.exact_structural_unique == 0 {
            0.0
        } else {
            (self.alpha_perm_redundant_states as f64 / self.exact_structural_unique as f64) * 100.0
        }
    }
}

/// Measures the difference between exact structural comparison (`variant.clause == next`)
/// and canonical deduplication (`seen.insert(canonicalize_clause(next))`).
pub(crate) fn measure_clause_deduplication(
    clauses: &[Vec<Literal>],
    symbols: &SymbolTable,
) -> Result<DeduplicationMetrics, String> {
    let mut exact_set: Vec<Vec<Literal>> = Vec::new();
    let mut canonical_set: HashSet<CanonicalClause> = HashSet::new();

    for clause in clauses {
        if !exact_set.iter().any(|existing| existing == clause) {
            exact_set.push(clause.clone());
        }
        canonical_set.insert(canonicalize_clause(clause, symbols)?);
    }

    let exact_unique = exact_set.len();
    let canon_unique = canonical_set.len();
    let redundant = exact_unique.saturating_sub(canon_unique);

    Ok(DeduplicationMetrics {
        raw_states_generated: clauses.len(),
        exact_structural_unique: exact_unique,
        canonical_unique: canon_unique,
        alpha_perm_redundant_states: redundant,
    })
}

/// Host-side advisory plan for primitive decoded-IR steps.
///
/// A plan is not a certificate: the bridge must materialize concrete clauses,
/// witnesses and AC-axiom identities, and the checked runtime must validate
/// every resulting step. This type therefore deliberately records neither a
/// formal proof nor a verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedReplayStep {
    /// Single-step unit equality demodulation at target subterm path.
    Demodulation {
        target_clause_idx: usize,
        equality_parent_idx: usize,
        term_path: Vec<usize>,
        reversed: bool,
    },
    /// First-order superposition between equation and target at subterm path.
    Superposition {
        equation_parent_idx: usize,
        target_parent_idx: usize,
        term_path: Vec<usize>,
    },
    /// First-order resolution on literal pivots.
    Resolution {
        left_parent_idx: usize,
        right_parent_idx: usize,
    },
    /// Reindexing of variables / literals.
    AlphaPermutation {
        parent_idx: usize,
        swaps: Vec<(u64, u64)>,
        order: Vec<usize>,
    },
}

/// Translate producer advice into a structural replay hint.
///
/// Whole and resolution hints identify the candidate ordinary primitive step.
/// They are still untrusted and require concrete clause reconstruction and
/// checked replay. `subset` and `assoc_segment` cannot be compiled from the
/// annotation alone: grouping non-adjacent operands requires the actual target
/// term, operator symbol, and exact cited associativity/commutativity steps.
/// Emitting a bare superposition for those kinds is unsound advice, so the
/// planner fails closed instead.
pub fn plan_witness_guided_superposition(
    witness: &mrs_tptp::proover::AcWitnessInfo<'_>,
    equation_parent: usize,
    target_parent: usize,
) -> Result<Vec<PlannedReplayStep>, String> {
    let mut plan = Vec::new();

    match witness.kind {
        "whole" => {
            // Whole AC match: equation matches entire subterm modulo AC reordering.
            // 1. Primitive Superposition step
            plan.push(PlannedReplayStep::Superposition {
                equation_parent_idx: equation_parent,
                target_parent_idx: target_parent,
                term_path: witness.term_path.clone(),
            });
        }
        "subset" | "assoc_segment" => {
            return Err(format!(
                "{} AC witness is not compilable without the concrete target clause and exact operator-specific AC axiom steps",
                witness.kind
            ));
        }
        "resolution" => {
            plan.push(PlannedReplayStep::Resolution {
                left_parent_idx: equation_parent,
                right_parent_idx: target_parent,
            });
        }
        other => return Err(format!("unknown ac_witness kind: {other}")),
    }

    Ok(plan)
}
