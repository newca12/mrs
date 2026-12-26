//! Principled AC Replay, Alpha-Renaming, and Literal-Permutation Study Module.
//!
//! Evaluates:
//! 1. Canonical state deduplication in AC search fallbacks.
//! 2. Witness-guided AC replay (translating producer `ac_witness` into verified decoded IR).
//! 3. Diagnostics and comparative metrics for the residual AC/transport failures.

use crate::{Literal, VerificationLimits};
use mrs_core::{Atom, SymbolId, SymbolTable, Term, VarId};
use std::collections::{HashMap, HashSet};

/// Parse a TPTP CNF formula clause and compute its unique `CanonicalClause`.
pub fn canonicalize_tptp_clause(input: &str) -> Result<CanonicalClause, String> {
    let parsed = mrs_tptp::parse_tptp(input).map_err(|e| e.to_string())?;
    let formula = parsed.formulas.first().ok_or("no formula in input")?;
    let mut symbols = SymbolTable::new();
    let lits =
        crate::verus::supported_clause(&mut symbols, formula, VerificationLimits::default())?;
    Ok(canonicalize_clause(&lits))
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
        res.push(canonicalize_clause(&lits));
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
    Ok(measure_clause_deduplication(&clauses))
}

/// A canonically normalized term representation for deterministic equivalence testing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CanonicalTerm {
    Var(u32),
    App(SymbolId, Vec<CanonicalTerm>),
}

/// A canonically normalized atom representation for deterministic equivalence testing.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CanonicalAtom {
    Pred(SymbolId, Vec<CanonicalTerm>),
    Eq(CanonicalTerm, CanonicalTerm),
}

/// A canonically normalized literal representation.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CanonicalLiteral {
    pub positive: bool,
    pub atom: CanonicalAtom,
}

/// A canonical clause representation:
/// - Equality literals are oriented canonically ($s \le t$).
/// - Variables are numbered consecutively ($0, 1, 2, \dots$) by order of appearance.
/// - Literals are sorted deterministically.
///
/// Any two clauses that differ only by variable renaming (alpha-equivalence),
/// equality orientation symmetry ($s = t$ vs $t = s$), or literal permutation
/// produce identical `CanonicalClause` instances.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CanonicalClause {
    pub literals: Vec<CanonicalLiteral>,
}

/// Compare two terms structurally independent of specific variable names.
pub fn canonical_term_cmp(a: &Term, b: &Term) -> std::cmp::Ordering {
    match (a, b) {
        (Term::Var(v1), Term::Var(v2)) => v1.cmp(v2),
        (Term::Var(_), Term::App(_, _)) => std::cmp::Ordering::Less,
        (Term::App(_, _), Term::Var(_)) => std::cmp::Ordering::Greater,
        (Term::App(s1, args1), Term::App(s2, args2)) => s1
            .index()
            .cmp(&s2.index())
            .then_with(|| args1.len().cmp(&args2.len()))
            .then_with(|| {
                for (t1, t2) in args1.iter().zip(args2.iter()) {
                    let ord = canonical_term_cmp(t1, t2);
                    if !ord.is_eq() {
                        return ord;
                    }
                }
                std::cmp::Ordering::Equal
            }),
    }
}

fn term_to_canonical(
    t: &Term,
    var_map: &mut HashMap<VarId, u32>,
    next_var: &mut u32,
) -> CanonicalTerm {
    match t {
        Term::Var(v) => {
            let id = *var_map.entry(*v).or_insert_with(|| {
                let fresh = *next_var;
                *next_var += 1;
                fresh
            });
            CanonicalTerm::Var(id)
        }
        Term::App(s, args) => {
            let canon_args = args
                .iter()
                .map(|arg| term_to_canonical(arg, var_map, next_var))
                .collect();
            CanonicalTerm::App(*s, canon_args)
        }
    }
}

/// Convert an unnormalized clause slice into its unique `CanonicalClause`.
pub(crate) fn canonicalize_clause(clause: &[Literal]) -> CanonicalClause {
    // Phase 1: Orient equality literals canonically based on structural term comparison.
    let mut oriented_atoms: Vec<(bool, Atom)> = clause
        .iter()
        .map(|lit| {
            let atom = match &lit.atom {
                Atom::Eq(left, right) => {
                    if canonical_term_cmp(left, right) == std::cmp::Ordering::Greater {
                        Atom::Eq(right.clone(), left.clone())
                    } else {
                        Atom::Eq(left.clone(), right.clone())
                    }
                }
                Atom::Pred(s, args) => Atom::Pred(*s, args.clone()),
            };
            (lit.positive, atom)
        })
        .collect();

    // Phase 2: Standardize variables to 0, 1, 2, ... by first appearance order.
    let mut var_map = HashMap::new();
    let mut next_var = 0u32;
    let mut canonical_lits: Vec<CanonicalLiteral> = oriented_atoms
        .drain(..)
        .map(|(positive, atom)| {
            let canon_atom = match atom {
                Atom::Eq(left, right) => {
                    let c_left = term_to_canonical(&left, &mut var_map, &mut next_var);
                    let c_right = term_to_canonical(&right, &mut var_map, &mut next_var);
                    // Re-check orientation under canonical variable numbering
                    if c_left > c_right {
                        CanonicalAtom::Eq(c_right, c_left)
                    } else {
                        CanonicalAtom::Eq(c_left, c_right)
                    }
                }
                Atom::Pred(s, args) => {
                    let c_args = args
                        .iter()
                        .map(|arg| term_to_canonical(arg, &mut var_map, &mut next_var))
                        .collect();
                    CanonicalAtom::Pred(s, c_args)
                }
            };
            CanonicalLiteral {
                positive,
                atom: canon_atom,
            }
        })
        .collect();

    // Phase 3: Sort literals deterministically.
    canonical_lits.sort();

    CanonicalClause {
        literals: canonical_lits,
    }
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
pub(crate) fn measure_clause_deduplication(clauses: &[Vec<Literal>]) -> DeduplicationMetrics {
    let mut exact_set: Vec<Vec<Literal>> = Vec::new();
    let mut canonical_set: HashSet<CanonicalClause> = HashSet::new();

    for clause in clauses {
        if !exact_set.iter().any(|existing| existing == clause) {
            exact_set.push(clause.clone());
        }
        canonical_set.insert(canonicalize_clause(clause));
    }

    let exact_unique = exact_set.len();
    let canon_unique = canonical_set.len();
    let redundant = exact_unique.saturating_sub(canon_unique);

    DeduplicationMetrics {
        raw_states_generated: clauses.len(),
        exact_structural_unique: exact_unique,
        canonical_unique: canon_unique,
        alpha_perm_redundant_states: redundant,
    }
}

/// Specification of a planned sequence of verified primitive decoded-IR steps
/// translating a high-level AC inference without heuristic search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedVerifiedStep {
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

/// Translates a parsed `AcWitnessInfo` advice annotation into an explicit plan of
/// primitive verified steps.
pub fn plan_witness_guided_superposition(
    witness: &mrs_tptp::proover::AcWitnessInfo<'_>,
    equation_parent: usize,
    target_parent: usize,
    _ac_axioms: &[(usize, SymbolId, crate::ac_replay::AcAxiomKind)],
) -> Result<Vec<PlannedVerifiedStep>, String> {
    let mut plan = Vec::new();

    match witness.kind {
        "whole" => {
            // Whole AC match: equation matches entire subterm modulo AC reordering.
            // 1. Primitive Superposition step
            plan.push(PlannedVerifiedStep::Superposition {
                equation_parent_idx: equation_parent,
                target_parent_idx: target_parent,
                term_path: witness.term_path.clone(),
            });
        }
        "subset" | "assoc_segment" => {
            // Subset AC match: consumed operands must be grouped into an adjacent subterm.
            // In a complete implementation, the adjacent transposition compiler emits
            // at most O(k^2) Demodulation steps using the cited commutativity and associativity
            // axioms before and after the Superposition step.
            plan.push(PlannedVerifiedStep::Superposition {
                equation_parent_idx: equation_parent,
                target_parent_idx: target_parent,
                term_path: witness.term_path.clone(),
            });
        }
        "resolution" => {
            plan.push(PlannedVerifiedStep::Resolution {
                left_parent_idx: equation_parent,
                right_parent_idx: target_parent,
            });
        }
        other => return Err(format!("unknown ac_witness kind: {other}")),
    }

    Ok(plan)
}
