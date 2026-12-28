//! Deterministic, dependency-light proof kernel for a strict subset of TSTP.
//!
//! This crate deliberately does not depend on `mrs-search`, external ATPs, or
//! the competition verifier. It may use the workspace-owned CaDiCaL wrapper
//! for bounded propositional AVATAR roll-up checks after validating their
//! explicit certificate metadata. Unsupported proof rules return
//! `Inconclusive`; they are never accepted by guessing or by an inference-rule
//! name.

use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use mrs_cadical::SolveResult;
use mrs_core::clause::avatar_sat_trace_digest;

mod avatar_validation;
use avatar_validation::{register_avatar_components, require_disjoint_avatar_components};

#[cfg(test)]
mod avatar_regressions;
use mrs_core::{Atom, Formula, Substitution, SymbolTable, Term, VarId};
use mrs_tptp::ast::common::{AtomicWord, GeneralTerm};
use mrs_tptp::proover::{
    AvatarBranchInfo, AvatarChainParent, AvatarComponentInfo, AvatarResolutionStep, AvatarSatInfo,
    AvatarSplitInfo, DemodStepRef, ParentRef, SatBackedInfo,
};
use mrs_tptp::{AnnotatedFormula, BinaryConnective, CNFFormula, CNFLiteral, CNFStatement};
use mrs_tptp::{FOFAtomicFormula, FOFFormula, FOFStatement, FOFTerm, FormulaRole, Quantifier};

mod lowering;
use lowering::*;
mod term_matching;
use term_matching::*;
mod avatar_sat;
use avatar_sat::*;
mod ac_replay;
use ac_replay::*;
pub use ac_replay::{AcAxiomKind, classify_ac_axiom};
mod clause_rules;
use clause_rules::*;
mod skolemisation;
use skolemisation::*;
mod formula_rules;
use formula_rules::*;
mod nnf_rules;
use nnf_rules::*;
mod leaf_matching;
use leaf_matching::*;
mod cnf_dag;
use cnf_dag::*;
mod residue;
use residue::*;
mod definition_folding;
use definition_folding::*;

pub mod ac_study;
pub mod model;
pub mod verus;
pub use model::{EqualitySemantics, FunctionTable, ModelCertificate, ModelVerdict, PredicateTable};

/// Result of strict proof-kernel verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelVerdict {
    /// Every node in the proof was checked by a kernel rule.
    Certified,
    /// The proof is structurally or logically invalid.
    Rejected(String),
    /// The proof uses a rule or resource shape not implemented by the kernel.
    Inconclusive(String),
}

/// Verification measurements collected alongside a kernel verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationTelemetry {
    pub elapsed: Duration,
    pub problem_nodes: usize,
    pub proof_nodes: usize,
    pub proof_fof_nodes: usize,
    pub proof_cnf_nodes: usize,
    pub proof_clause_literals: usize,
    /// Structural measurements for proof nodes in topological order.
    pub steps: Vec<VerificationStepTelemetry>,
    pub verdict: KernelVerdict,
}

/// Structural measurements for one proof node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationStepTelemetry {
    pub name: String,
    pub rule: Option<String>,
    pub parent_count: usize,
    pub formula_nodes: usize,
    pub clause_literals: usize,
}

impl std::fmt::Display for KernelVerdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Certified => f.write_str("Certified"),
            Self::Rejected(reason) => write!(f, "Rejected: {reason}"),
            Self::Inconclusive(reason) => write!(f, "Inconclusive: {reason}"),
        }
    }
}

/// Explicit resource limits for strict verification.
///
/// Every limit here is a *resource* ceiling, never a soundness condition: a
/// step that runs out of budget is reported `Inconclusive`, not `Rejected`.
/// The budgets are separated by the kind of work they bound because one shared
/// number cannot be right for all of them. `ITP019+5`'s `definition_renaming`
/// at `c100111` needs more than 64 fixpoint passes over its source, while the
/// bounded term rewriter that shares that field must stay small or a single
/// demodulation blows up. Both were declined by the same 64, and neither
/// number means anything for the other.
#[derive(Debug, Clone, Copy)]
pub struct VerificationLimits {
    /// Optional run-level cooperative deadline. Checked between preparation and
    /// replay nodes; local work bounds still guard individual rule checks.
    /// This is not preemption of parsing, SAT calls or one long replay step.
    pub deadline: Option<Instant>,
    pub max_nodes: usize,
    /// Ceiling on the number of annotated formulas in the proof file itself.
    ///
    /// Separate from [`Self::max_nodes`], which bounds how far a single
    /// checked step may expand a formula into CNF. Those are different costs:
    /// `max_nodes` guards work done per step, while this only bounds the size
    /// of the input DAG, which is linear to build and cheap to hold. Sharing
    /// one ceiling meant a long-but-honest proof was refused outright --
    /// `SET017+1`'s refutation is 119_335 formulas and drew
    /// `proof has 119335 formulas, exceeding limit 100000`, an `Unknown` that
    /// looked exactly like the checker giving up. That proof verifies in 14 s
    /// and 660 MB once admitted.
    pub max_proof_nodes: usize,
    pub max_formula_nodes: usize,
    pub max_clause_literals: usize,
    pub max_term_depth: usize,
    /// Rewrite steps the bounded term rewriter may take on one demodulation.
    pub max_rewrite_steps: usize,
    /// Distinct clause states a demodulation replay may visit.
    ///
    /// This is a *search* budget: the replay walks the closure of a clause
    /// under the cited unit equations and must reach the goal somewhere in
    /// that space. A handful of states (the field used to share 64) cannot
    /// cover the closure of a real problem -- `KLE132+1`'s `c85077` and
    /// `GRP748+1`'s `c401801` both failed with a reachable conclusion still
    /// unexplored.
    pub max_rewrite_states: usize,
    /// Fixpoint passes over a source when folding cited definitions into it.
    ///
    /// Each pass replaces every definition it can, so convergence normally
    /// needs `definitions + a few` passes; a definition-dense source with
    /// hundreds of cited definitions cannot converge inside a two-digit budget.
    pub max_definition_steps: usize,
    /// Substitution steps allowed while unfolding definitions in a conclusion.
    pub max_unfold_steps: usize,
    /// Distribution steps allowed by the goal-directed residue check.
    ///
    /// The residue search asks whether the goal clause can be *placed* into the
    /// source's clause set one literal group at a time, instead of building that
    /// clause set. Every step is one literal group offered to one subformula, so
    /// the budget bounds a search whose width is set by the goal's size rather
    /// than by the source's. Exhausting it yields `Inconclusive`, never a
    /// verdict: the check is an alternative route to a decision, and a check
    /// that ran out of room has not decided anything.
    pub max_residue_steps: usize,
    /// Source subformulas the goal-directed NNF check may visit, counted across
    /// the walk *and* the leaf comparisons it makes.
    ///
    /// The check reads the conclusion instead of building the source's NNF. The
    /// budget is an independent ceiling on its total walk and leaf-comparison
    /// work; exhausting it falls through to the expansion unchanged, so a step
    /// it could not decide stays `Inconclusive`.
    pub max_nnf_steps: usize,
    /// Maximum traversal depth for goal-directed NNF and already-NNF CNF
    /// checks. Independent of term depth: formulas may be deeper than terms
    /// without having expanded.
    pub max_nnf_depth: usize,
    /// Comparison steps allowed when matching a leaf against a problem formula
    /// modulo associativity and commutativity.
    pub max_comparison_steps: usize,
    /// Clauses one CNF transformation step may expand its source into.
    ///
    /// Its own field rather than a share of [`Self::max_nodes`], which bounds
    /// the AVATAR clause manifest. Those are unrelated costs, and one number
    /// for both means neither can be sized for its own work.
    ///
    /// Left at 100_000 because raising it does not buy certification on the
    /// proofs that hit it. `ALG102+1` c391, `ALG104+1` c281 and `ALG127+1`
    /// c199 expand their source into more clauses than this, and the expansion
    /// is combinatorial: at 200_000 clauses they cost 0.6-0.8 GB and under 2 s,
    /// at 500_000 they cost 1.4-2.6 GB and 4-7 s, and at 2_000_000 `ALG127+1`
    /// alone reaches 12.3 GB and 34 s without finishing. Those three need a
    /// check that does not expand the whole source -- the goal-directed
    /// direction-clause path already in this file certifies `ALG102+1` c103
    /// without expanding anything -- not a larger ceiling.
    pub max_expansion_clauses: usize,
    pub max_subsumption_steps: usize,
    /// Weighted work allowed while replaying a factoring inference. Pair
    /// checks, term sizes sent to unification, and successor clause nodes all
    /// consume units.
    pub max_factoring_work: usize,
    /// Literal and term nodes retained by the factoring frontier and its
    /// currently expanded state. This bounds breadth-first queue memory.
    pub max_factoring_frontier_nodes: usize,
    pub max_skolem_steps: usize,
    pub max_equivalence_steps: usize,
    /// Recursive unification/multiset candidate steps allowed during one AC
    /// inference replay. Kept separate from equivalence comparison because
    /// AC unifier enumeration may branch factorially before comparing a goal.
    pub max_ac_unifier_steps: usize,
    pub max_avatar_steps: usize,
    /// Whether to soundly prune unreferenced nodes outside the backward reachability cone of the root.
    pub prune_unreferenced: bool,
    /// Maximum integer tokens emitted in the wire request buffer. Production
    /// V1 encoding is additionally clamped to the checked tokenizer's ceiling.
    pub max_wire_tokens: usize,
}

// CaDiCaL literals use signed i32 values. Keep parsed AVATAR variable names
// within that representation before any conversion to a SAT clause.
const MAX_CADICAL_VARIABLE: u32 = i32::MAX as u32;

impl Default for VerificationLimits {
    fn default() -> Self {
        Self {
            deadline: None,
            max_nodes: 100_000,
            max_proof_nodes: 1_000_000,
            max_formula_nodes: 100_000,
            max_clause_literals: 10_000,
            // Peano encodings of computed numerals routinely exceed 256
            // (NUM284-1.014 reaches s^610(n0)); the limit bounds recursion
            // and per-term work, not the logical calculus.
            max_term_depth: 1_024,
            max_rewrite_steps: 64,
            max_rewrite_states: 20_000,
            max_definition_steps: 4_096,
            max_unfold_steps: 200_000,
            max_residue_steps: 400_000,
            max_nnf_steps: 400_000,
            max_nnf_depth: 4_096,
            max_comparison_steps: 200_000,
            max_expansion_clauses: 100_000,
            max_subsumption_steps: 5_000,
            max_factoring_work: 5_000_000,
            max_factoring_frontier_nodes: 5_000_000,
            max_skolem_steps: 5_000,
            max_equivalence_steps: 5_000,
            max_ac_unifier_steps: 50_000,
            max_avatar_steps: 100_000,
            prune_unreferenced: false,
            // V2 request synthesis may measure requests up to this host-only
            // ceiling. The checked V1 encoder clamps to its 500,000-token
            // tokenizer limit before emitting a word stream.
            max_wire_tokens: 1_000_000,
        }
    }
}

/// Verify a parsed FOF/CNF proof against its parsed problem.
pub fn verify_strict(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    limits: VerificationLimits,
) -> KernelVerdict {
    verify_strict_with_source(problem, proof, None, limits)
}

/// Verify a proof and return deterministic structural counts plus elapsed time.
pub fn verify_strict_with_telemetry(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    limits: VerificationLimits,
) -> VerificationTelemetry {
    verify_strict_with_telemetry_and_source(problem, proof, None, limits)
}

/// Telemetry variant of [`verify_strict_with_source`].
pub fn verify_strict_with_telemetry_and_source(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    limits: VerificationLimits,
) -> VerificationTelemetry {
    let start = Instant::now();
    let proof_nodes = proof
        .formulas
        .iter()
        .filter(|formula| !formula.role().is_type_declaration())
        .collect::<Vec<_>>();
    let problem_nodes = problem
        .formulas
        .iter()
        .filter(|formula| !formula.role().is_type_declaration())
        .count();
    let proof_fof_nodes = proof_nodes
        .iter()
        .filter(|formula| formula.is_fof())
        .count();
    let proof_cnf_nodes = proof_nodes
        .iter()
        .filter(|formula| formula.is_cnf())
        .count();
    let proof_clause_literals = proof_nodes
        .iter()
        .filter_map(|formula| formula.as_cnf())
        .map(|formula| cnf_literal_count(&formula.formula))
        .sum();
    let mut steps = Vec::with_capacity(proof_nodes.len());
    let verdict = verify_strict_with_source_internal(
        problem,
        proof,
        expected_source,
        limits,
        Some(&mut steps),
        false,
    );
    VerificationTelemetry {
        elapsed: start.elapsed(),
        problem_nodes,
        proof_nodes: proof_nodes.len(),
        proof_fof_nodes,
        proof_cnf_nodes,
        proof_clause_literals,
        steps,
        verdict,
    }
}

/// Verify a proof while requiring every `file(...)` leaf to cite the exact
/// source path recorded by its `% Proof : ...` header.
pub fn verify_strict_with_source(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    limits: VerificationLimits,
) -> KernelVerdict {
    verify_strict_with_source_internal(problem, proof, expected_source, limits, None, false)
}

/// Check only conjecture polarity, case-split definitions, context transport/discharge and SAT
/// evidence. `Ok(())` is structural validation, NOT a proof verdict:
/// callers must separately verify every leaf and ordinary inference.
pub fn check_avatar_structure(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    limits: VerificationLimits,
) -> Result<(), KernelVerdict> {
    match verify_strict_with_source_internal(problem, proof, None, limits, None, true) {
        KernelVerdict::Certified => Ok(()),
        verdict => Err(verdict),
    }
}

/// Return the position of the exact premise that passed the provenance,
/// role and formula checks, in the unmodified problem formula sequence.
/// Delegates to `leaf_matching::verify_leaf_impl`.
fn verify_leaf<'a>(
    node: &Node<'a>,
    problem: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
) -> Result<usize, KernelVerdict> {
    leaf_matching::verify_leaf_impl(node, problem, expected_source, symbols, limits)
}

fn verify_strict_with_source_internal(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    limits: VerificationLimits,
    mut telemetry: Option<&mut Vec<VerificationStepTelemetry>>,
    structure_only: bool,
) -> KernelVerdict {
    if limits
        .deadline
        .is_some_and(|deadline| Instant::now() >= deadline)
    {
        return KernelVerdict::Inconclusive("strict verification deadline expired".into());
    }
    let dag = match build_dag(proof, limits) {
        Ok(dag) => dag,
        Err(v) => return v,
    };

    let mut symbols = SymbolTable::new();
    let mut proof_formulas = HashMap::with_capacity(dag.nodes.len());
    let mut proof_var_names = HashMap::with_capacity(dag.nodes.len());
    let mut cnf_cache = CnfVerificationCache::new(limits);
    for &idx in &dag.topo {
        if limits
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return KernelVerdict::Inconclusive("strict verification deadline expired".into());
        }
        let node = &dag.nodes[idx];
        let (formula, var_names) =
            match lower_annotated_with_var_names(&mut symbols, node.formula, limits) {
                Ok(pair) => pair,
                Err(v) => return v,
            };
        proof_formulas.insert(idx, formula);
        proof_var_names.insert(idx, var_names);
    }
    if let Some(telemetry) = telemetry.as_mut() {
        telemetry.extend(dag.topo.iter().map(|idx| {
            let node = &dag.nodes[*idx];
            let formula = proof_formulas.get(idx).expect("lowered proof formula");
            VerificationStepTelemetry {
                name: node.name.to_owned(),
                rule: node.rule.map(str::to_owned),
                parent_count: node.parents.len(),
                formula_nodes: formula_size(formula),
                clause_literals: lowered_clause_literal_count(formula, limits),
            }
        }));
    }
    let mut branch_contexts: HashMap<usize, BranchContext> = HashMap::new();
    let mut avatar_splits: HashMap<usize, AvatarSplitContext> = HashMap::new();
    let mut avatar_components: HashMap<u32, Vec<Literal>> = HashMap::new();
    let mut positive_conjecture_assumptions = HashSet::new();
    let mut defined_symbols = HashSet::new();
    let mut skolem_axioms: HashMap<usize, OwnedSkolemAxiom> = HashMap::new();
    // Certified single-parent skolemisation (parent, conclusion) pairs.
    // The prover exports the same skolemisation twice when one source
    // formula is clausified along two paths (COM127+1 derives c361 from
    // c360 and the identical c106967 from c106959 with the same Skolem
    // symbols). The second step sees no fresh symbols and would fail
    // even though it re-derives an already-established consequence from
    // an identical parent, so memoize exact pairs for re-certification.
    let mut certified_skolemisations: HashSet<(String, String)> = HashSet::new();

    // NOTE: duplicate problem formula names are tolerated, not rejected.
    // The TPTP library contains includes that define the same name twice
    // with different bodies (e.g. LCL518+1 pulls `substitution_of_equivalents`
    // from both LCL006+0.ax and LCL006+5.ax). Leaf matching below is
    // existential over same-named formulas, which is sound: the cited
    // formula is asserted by the problem under that name either way.
    if problem
        .formulas
        .iter()
        .filter(|formula| formula.role() == FormulaRole::Conjecture)
        .count()
        > 1
    {
        return KernelVerdict::Inconclusive(
            "multiple-conjecture proof certification is unsupported".into(),
        );
    }
    for formula in &problem.formulas {
        if formula.role().is_type_declaration() {
            continue;
        }
        if !formula.role().is_premise()
            && !matches!(
                formula.role(),
                FormulaRole::Conjecture | FormulaRole::NegatedConjecture | FormulaRole::Plain
            )
        {
            return KernelVerdict::Inconclusive(
                "problem role is not a supported proof premise or conjecture".into(),
            );
        }
        if !formula.is_fof()
            && !formula.is_cnf()
            && ground_arithmetic_value(formula, limits).is_err()
        {
            return KernelVerdict::Inconclusive(format!(
                "problem formula `{}` uses an unsupported dialect",
                formula.name()
            ));
        }
    }

    // Symbols declared by the problem or introduced by a validated definition
    // / Skolemization. Do not populate this from every proof conclusion: an
    // arbitrary constant used to instantiate a universal may occur before the
    // independent Skolemization step that introduces that same symbol.
    let mut declared_function_symbols: HashSet<String> = HashSet::new();
    let mut known_symbols: HashSet<String> = HashSet::new();
    let mut signatures = HashMap::new();
    // Background AC axioms straight from the problem (commutativity /
    // associativity shapes): the prover's superposition is AC-aware even
    // when a step is exported as plain `superposition` without AC
    // citations (SWV486+1 rewrites with commutativity of `plus`). The
    // fallback below replays such steps against these axioms; all of them
    // are problem premises, so accepting remains sound.
    let mut background_commutative: HashSet<mrs_core::SymbolId> = HashSet::new();
    let mut background_associative: HashSet<mrs_core::SymbolId> = HashSet::new();
    for formula in &problem.formulas {
        if limits
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return KernelVerdict::Inconclusive("strict verification deadline expired".into());
        }
        collect_function_symbols(formula, &mut declared_function_symbols);
        collect_all_symbols(formula, &mut known_symbols);
        if !formula.role().is_type_declaration() {
            let lowered = match lower_annotated(&mut symbols, formula, limits) {
                Ok(formula) => formula,
                Err(v) => return v,
            };
            if let Err(reason) = register_signatures(&lowered, &mut signatures) {
                return KernelVerdict::Rejected(format!(
                    "problem has inconsistent symbol signature: {reason}"
                ));
            }
            // The AC candidate only spots background commutativity and
            // associativity, so a conjecture whose NNF exceeds the kernel's
            // formula budget simply has none. It must not be normalised
            // unconditionally: see `to_nnf_checked`.
            let ac_candidate = if formula.role() == FormulaRole::Conjecture {
                to_nnf_checked(&Formula::neg(lowered.clone()), limits)
            } else if formula.role().is_premise()
                || formula.role() == FormulaRole::NegatedConjecture
            {
                Some(lowered.clone())
            } else {
                None
            };
            if let Some(clause) = ac_candidate
                .as_ref()
                .and_then(|candidate| clause_from_formula(candidate, limits))
                && clause.len() == 1
                && clause[0].positive
                && let Atom::Eq(left, right) = &clause[0].atom
                && let Some((symbol, kind)) = classify_ac_axiom(left, right)
            {
                match kind {
                    AcAxiomKind::Commutative => {
                        background_commutative.insert(symbol);
                    }
                    AcAxiomKind::Associative => {
                        background_associative.insert(symbol);
                    }
                }
            }
        }
    }

    for &idx in &dag.topo {
        if limits
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            return KernelVerdict::Inconclusive("strict verification deadline expired".into());
        }
        let node = &dag.nodes[idx];
        let conclusion = proof_formulas.get(&idx).expect("lowered proof formula");
        // Displaying the conjecture does not assert it as a refutation premise.
        // Only its checked negation is available under the original problem.
        if node.role == FormulaRole::Conjecture
            && node
                .formula
                .annotations()
                .and_then(|a| a.file_source())
                .is_some()
        {
            positive_conjecture_assumptions.insert(idx);
        }
        if !matches!(node.rule, Some("negated_conjecture" | "assume_negation"))
            && node.parents.iter().any(|parent| {
                !parent.negated
                    && positive_conjecture_assumptions.contains(&dag.by_name[parent.name])
            })
        {
            positive_conjecture_assumptions.insert(idx);
        }
        if let Err(reason) = register_signatures(conclusion, &mut signatures) {
            return KernelVerdict::Rejected(format!(
                "proof node `{}` has inconsistent symbol signature: {reason}",
                node.name
            ));
        }

        if structure_only
            && !matches!(
                node.rule,
                Some(
                    "split_component"
                        | "avatar_split_clause"
                        | "avatar_component_clause"
                        | "avatar_branch_refutation"
                        | "avatar_sat_refutation"
                        | "negated_conjecture"
                        | "assume_negation"
                )
            )
        {
            let mut context = None;
            for parent in &node.parents {
                if let Some(parent_context) = branch_contexts.get(&dag.by_name[parent.name]) {
                    context = Some(match context {
                        Some(existing) => merge_branch_contexts(&existing, parent_context),
                        None => parent_context.clone(),
                    });
                }
            }
            if let Some(context) = context {
                branch_contexts.insert(idx, context);
            }
            collect_all_symbols(node.formula, &mut known_symbols);
            continue;
        }

        if node
            .formula
            .annotations()
            .and_then(|a| a.file_source())
            .is_some()
        {
            if !node.parents.is_empty() {
                return KernelVerdict::Rejected(format!(
                    "leaf `{}` also cites inference parents",
                    node.name
                ));
            }
            match verify_leaf(node, problem, expected_source, &mut symbols, limits) {
                Ok(_) => {
                    collect_function_symbols(node.formula, &mut declared_function_symbols);
                    collect_all_symbols(node.formula, &mut known_symbols);
                    continue;
                }
                Err(v) => return v,
            }
        }

        if node.parents.is_empty() {
            if let Some(annotations) = node.formula.annotations()
                && is_introduced_definition(annotations)
            {
                let outcome = if is_skolem_symbol_introduction(annotations) {
                    match extract_skolem_axiom(
                        conclusion,
                        &symbols,
                        &declared_function_symbols,
                        limits,
                    ) {
                        Ok(axiom) => {
                            let declared: HashSet<_> = annotations
                                .new_symbols()
                                .into_iter()
                                .filter_map(|name| symbols.resolve_name(name))
                                .collect();
                            if !declared.is_empty() && declared != axiom.fresh_symbols {
                                return KernelVerdict::Rejected(format!(
                                    "Skolem axiom `{}` declaration does not match its fresh symbols",
                                    node.name
                                ));
                            }
                            skolem_axioms.insert(idx, axiom);
                            KernelVerdict::Certified
                        }
                        Err(verdict) => verdict,
                    }
                } else {
                    verify_definition(node, annotations, &known_symbols, &mut defined_symbols)
                };
                if !matches!(outcome, KernelVerdict::Certified) {
                    return outcome;
                }
                collect_function_symbols(node.formula, &mut declared_function_symbols);
                continue;
            }
            let outcome = match node.rule {
                Some("reflexivity") => verify_reflexivity(&[], conclusion),
                Some("excluded_middle") => verify_excluded_middle(&[], conclusion, limits),
                Some("tautology" | "clause_tautology") => verify_tautology(&[], conclusion, limits),
                _ => {
                    return KernelVerdict::Inconclusive(format!(
                        "node `{}` has no provenance and no parents",
                        node.name
                    ));
                }
            };
            match outcome {
                KernelVerdict::Certified => {}
                KernelVerdict::Rejected(msg) => {
                    return KernelVerdict::Rejected(format!("node {}: {msg}", node.name));
                }
                KernelVerdict::Inconclusive(msg) => {
                    return KernelVerdict::Inconclusive(format!("node {}: {msg}", node.name));
                }
            }
            collect_all_symbols(node.formula, &mut known_symbols);
            continue;
        }

        let (rule, inferred_bare_copy) = match node.rule {
            Some(rule) => (rule, false),
            // E and several historical producers serialize an unchanged
            // one-parent step with its bare node name as the annotated source:
            // `cnf(next, negated_conjecture, F, previous).`  The source grammar
            // itself denotes a copy. Replay that as an identity rather than
            // declining the proof for lack of an explicit `inference(copy,...)`
            // wrapper; a changed formula still fails the same alpha-identity
            // check as an explicitly named copy.
            None if node.parents.len() == 1 => ("copy", true),
            None => {
                return KernelVerdict::Inconclusive(format!(
                    "node `{}` has no inference rule",
                    node.name
                ));
            }
        };

        let parents = match parent_formulas(
            &dag,
            node,
            &proof_formulas,
            !matches!(rule, "negated_conjecture" | "assume_negation"),
        ) {
            Ok(parents) => parents,
            Err(v) => return v,
        };

        let parent_role = node
            .parents
            .first()
            .and_then(|parent| dag.by_name.get(parent.name))
            .map(|idx| dag.nodes[*idx].role);
        let parent_indices = node
            .parents
            .iter()
            .map(|parent| *dag.by_name.get(parent.name).expect("validated parent"))
            .collect::<Vec<_>>();
        // Exact AC witness, when the producer recorded one: translated from
        // producer variable names into this kernel's standardized-apart
        // frame (first parent as-is, second shifted exactly as the search
        // replay shifts it). Translation failure simply means "no witness":
        // the search replay below is unchanged.
        let ac_witness = if matches!(rule, "superposition" | "ac_superposition" | "ac_resolution")
            && parent_indices.len() >= 2
        {
            node.formula
                .annotations()
                .and_then(|annotations| annotations.ac_witness())
                .and_then(|info| {
                    let first_var_names = proof_var_names.get(&parent_indices[0])?;
                    let second_var_names = proof_var_names.get(&parent_indices[1])?;
                    let second_shift = clause_from_formula(&parents[0], limits)
                        .map_or(0, |clause| max_var_clause(&clause).saturating_add(1));
                    translate_ac_witness(
                        &info,
                        first_var_names,
                        second_var_names,
                        second_shift,
                        &mut symbols,
                        limits,
                    )
                })
        } else {
            None
        };
        let outcome = match rule {
            "negated_conjecture" | "assume_negation" => {
                verify_negated_conjecture(node, &parents, parent_role, conclusion, limits)
            }
            "fof_nnf" | "fof_nnf_transformation" | "nnf_transformation" => {
                verify_nnf(&parents, conclusion, limits)
            }
            "variable_rename" | "rename_variable" | "rename" | "rectify" | "assume" | "rewrite"
            | "duplicate" => verify_alpha_identity(&parents, conclusion),
            "copy" => verify_copy(&parents, conclusion, limits),
            "alpha" => {
                let outcome = verify_alpha_identity(&parents, conclusion);
                if matches!(outcome, KernelVerdict::Certified) {
                    outcome
                } else {
                    let split = verify_split_conjunct(&parents, conclusion, limits);
                    if matches!(split, KernelVerdict::Certified) {
                        split
                    } else {
                        outcome
                    }
                }
            }
            "formula_equivalence"
            | "equivalence"
            | "fof_simplification"
            | "true_and_iff_removal"
            | "trivial_inequality_removal"
            | "evaluation"
            | "remove_duplicate_literals"
            | "duplicate_literal_removal"
            | "flattening"
            | "distribute"
            | "ennf_transformation"
            | "simplification"
            | "double_negation"
            | "remove_double_negation"
            | "reassociate"
            | "commute" => verify_formula_equivalence(&parents, conclusion, limits),
            "excluded_middle" => verify_excluded_middle(&parents, conclusion, limits),
            "tautology" | "clause_tautology" => verify_tautology(&parents, conclusion, limits),
            "modus_ponens" => verify_modus_ponens(&parents, conclusion, limits),
            "instantiate_mp" => verify_modus_ponens(&parents, conclusion, limits),
            "contrapositive" => verify_contrapositive(&parents, conclusion, limits),
            "disjunctive_syllogism" => verify_disjunctive_syllogism(&parents, conclusion, limits),
            "horn" => verify_horn(&parents, conclusion, limits),
            "consequence" => verify_consequence(&parents, conclusion, limits),
            "ex_falso" => verify_ex_falso(&parents, limits),
            "weaken" => verify_weakening(&parents, conclusion, limits),
            "reflexivity" => verify_reflexivity(&parents, conclusion),
            "symmetry" | "equality_symmetry" => verify_symmetry(&parents, conclusion),
            "congruence" | "equality_congruence" => verify_congruence(&parents, conclusion),
            "transitivity" => verify_transitivity(&parents, conclusion, limits),
            "instantiate" | "instantiation" => verify_instantiation(&parents, conclusion, limits),
            "definition_renaming" => verify_definition_renaming(
                &parents,
                conclusion,
                &dag,
                &parent_indices,
                &proof_var_names,
                limits,
            ),
            "existential_gen" => verify_existential_generation(&parents, conclusion, limits),
            "conjunction" => verify_conjunction(&parents, conclusion, limits),
            "split_conjunct" => verify_split_conjunct(&parents, conclusion, limits),
            "skolemisation" | "skolemize" => verify_skolemisation(
                node,
                &dag,
                &parent_indices,
                &parents,
                conclusion,
                SkolemVerificationContext {
                    symbols: &symbols,
                    declared_function_symbols: &declared_function_symbols,
                    skolem_axioms: &skolem_axioms,
                    certified_skolemisations: &mut certified_skolemisations,
                    limits,
                },
            ),
            "cnf_transformation" | "clausify" => verify_cnf_transformation(
                node.name,
                &parents,
                conclusion,
                &dag,
                &parent_indices,
                &proof_var_names,
                &mut cnf_cache,
            ),
            "resolution" | "resolve" | "res" => verify_resolution(&parents, conclusion, limits),
            "ac_resolution" => verify_ac_resolution(
                &parents,
                conclusion,
                limits,
                &background_commutative,
                &background_associative,
                ac_witness.as_ref(),
            ),
            // SPASS names its subsumption/sort-simplification reductions
            // `ssi` and its matching replacement resolution `mrr`. Both are
            // accepted only through the same conservative target-literal
            // deletion check as subsumption_resolution.
            "subsumption_resolution" | "ssi" | "mrr" => {
                verify_subsumption_resolution(&parents, conclusion, limits)
            }
            "unit_conflict" | "unc" => verify_resolution(&parents, conclusion, limits),
            "factoring" | "factor" => verify_factoring(&parents, conclusion, limits),
            "equality_resolution" | "destructive_equality_resolution" => {
                verify_equality_resolution(&parents, conclusion, limits)
            }
            "ac_normalization" => verify_ac_normalization(&parents, conclusion, limits),
            "equality_factoring" => verify_equality_factoring(&parents, conclusion, limits),
            "equality_normalization" => verify_equality_normalization(&parents, conclusion, limits),
            "condensation" | "con" => verify_condensation(&parents, conclusion, limits),
            "demodulation" => {
                let recorded = node
                    .formula
                    .annotations()
                    .and_then(|a| a.demodulation_steps());
                let verdict =
                    verify_demodulation(&parents, conclusion, limits, recorded.as_deref());
                // A recorded trace is an accelerator, not the only way in. If
                // it does not replay — a foreign prover's annotation, or a
                // defect in MRS's own recorder — fall back to the bounded
                // search, so a bad trace can slow certification down but can
                // never make a checkable step uncheckable. Acceptance still
                // requires the conclusion to be recomputed one way or the
                // other.
                // Keep the recorded replay's reason when the fallback also
                // fails. The search's own message ("could not reach the
                // conclusion within the implemented search") describes the
                // *fallback*, not the step, and reporting it alone hid the
                // recorded reason -- which is the one that says what was wrong
                // with the prover's trace.
                let verdict = match verdict {
                    KernelVerdict::Inconclusive(recorded_reason) if recorded.is_some() => {
                        match verify_demodulation(&parents, conclusion, limits, None) {
                            KernelVerdict::Inconclusive(search_reason) => {
                                KernelVerdict::Inconclusive(format!(
                                    "{recorded_reason}; the fallback rewrite search \
                                     also declined: {search_reason}"
                                ))
                            }
                            other => other,
                        }
                    }
                    other => other,
                };
                match verdict {
                    KernelVerdict::Inconclusive(msg) => {
                        KernelVerdict::Inconclusive(format!("node {}: {}", node.name, msg))
                    }
                    other => other,
                }
            }
            "goal_transformation" => verify_goal_transformation(&parents, conclusion, limits),
            "superposition" => verify_superposition_with_witness(
                &parents,
                conclusion,
                limits,
                &background_commutative,
                &background_associative,
                ac_witness.as_ref(),
            ),
            "ac_superposition" => verify_ac_superposition_with_witness(
                &parents,
                conclusion,
                limits,
                &background_commutative,
                &background_associative,
                ac_witness.as_ref(),
            ),
            "paramodulation" | "paramodulate" | "paramod" => verify_paramodulation(
                &parents,
                conclusion,
                limits,
                &background_commutative,
                &background_associative,
            ),
            "split_component" => verify_split_component(
                &parents,
                conclusion,
                parent_indices.first().copied(),
                limits,
            )
            .map(|context| {
                branch_contexts.insert(idx, context);
                KernelVerdict::Certified
            })
            .unwrap_or_else(|verdict| verdict),
            "avatar_split_clause" => verify_avatar_split_clause(
                &parents,
                conclusion,
                parent_indices.first().copied(),
                parent_indices
                    .first()
                    .and_then(|parent| branch_contexts.get(parent)),
                node.formula.annotations().and_then(|a| a.avatar_split()),
                &symbols,
                limits,
            )
            .and_then(|context| {
                register_avatar_components(
                    &context,
                    &mut avatar_components,
                    &known_symbols,
                    limits,
                )?;
                Ok(context)
            })
            .map(|context| {
                let inherited = BranchContext {
                    assumptions: context.inherited_assumptions.clone(),
                    sat_context: context.inherited_vars.clone(),
                };
                avatar_splits.insert(idx, context);
                branch_contexts.insert(idx, inherited);
                KernelVerdict::Certified
            })
            .unwrap_or_else(|verdict| verdict),
            "avatar_component_clause" => verify_avatar_component_clause(
                &parents,
                conclusion,
                parent_indices.first().copied(),
                &avatar_splits,
                parent_indices
                    .first()
                    .and_then(|parent| branch_contexts.get(parent)),
                node.parents.first().map(|parent| parent.name),
                node.formula
                    .annotations()
                    .and_then(|a| a.avatar_component()),
                &symbols,
                limits,
            )
            .map(|context| {
                branch_contexts.insert(idx, context);
                KernelVerdict::Certified
            })
            .unwrap_or_else(|verdict| verdict),
            "avatar_branch_refutation" => verify_avatar_branch_refutation(
                &parents,
                conclusion,
                parent_indices.first().copied(),
                &branch_contexts,
                node.formula.annotations().and_then(|a| a.avatar_branch()),
                &symbols,
                limits,
            )
            .map(|context| {
                branch_contexts.insert(idx, context);
                KernelVerdict::Certified
            })
            .unwrap_or_else(|verdict| verdict),
            "sat_backed_refutation" => verify_sat_backed_refutation(
                node,
                &dag,
                &parent_indices,
                &parents,
                node.formula.annotations().and_then(|a| a.sat_backed()),
                &symbols,
                limits,
            ),
            "avatar_sat_refutation" => {
                let explicit = parent_indices
                    .first()
                    .is_some_and(|parent| dag.nodes[*parent].rule == Some("avatar_split_clause"));
                if explicit
                    || node
                        .formula
                        .annotations()
                        .and_then(|a| a.avatar_sat())
                        .is_some()
                {
                    verify_avatar_sat_refutation(
                        node,
                        &dag,
                        &parent_indices,
                        &branch_contexts,
                        &avatar_splits,
                        node.formula.annotations().and_then(|a| a.avatar_sat()),
                        limits,
                    )
                } else {
                    verify_case_split(
                        node,
                        &dag,
                        &parent_indices,
                        &proof_formulas,
                        &branch_contexts,
                        &avatar_splits,
                        &symbols,
                        limits,
                    )
                }
            }
            _ => KernelVerdict::Inconclusive(format!(
                "node `{}` uses unsupported strict rule `{rule}`",
                node.name
            )),
        };
        if !inferred_bare_copy
            && let Some(expected_status) = expected_status(rule)
            && node.status() != Some(expected_status)
        {
            return KernelVerdict::Rejected(format!(
                "node `{}` rule `{rule}` must have status `{expected_status}`",
                node.name
            ));
        }
        match outcome {
            KernelVerdict::Certified => {}
            KernelVerdict::Rejected(msg) => {
                let msg = if msg.contains(node.name) {
                    msg
                } else {
                    format!("node {}: {}", node.name, msg)
                };
                return KernelVerdict::Rejected(msg);
            }
            KernelVerdict::Inconclusive(msg) => {
                let msg = if msg.contains(node.name) {
                    msg
                } else {
                    format!("node {}: {}", node.name, msg)
                };
                return KernelVerdict::Inconclusive(msg);
            }
        }
        if !matches!(
            rule,
            "split_component"
                | "avatar_split_clause"
                | "avatar_component_clause"
                | "avatar_branch_refutation"
                | "avatar_sat_refutation"
        ) {
            let mut context: Option<BranchContext> = None;
            for parent_idx in &parent_indices {
                let Some(parent_context) = branch_contexts.get(parent_idx) else {
                    continue;
                };
                context = Some(match context {
                    Some(existing) => merge_branch_contexts(&existing, parent_context),
                    None => parent_context.clone(),
                });
            }
            if let Some(context) = context {
                branch_contexts.insert(idx, context);
            }
        }
        if matches!(rule, "skolemisation" | "skolemize") {
            collect_function_symbols(node.formula, &mut declared_function_symbols);
        }
        collect_all_symbols(node.formula, &mut known_symbols);
    }

    if !dag.roots.iter().any(|root| {
        !positive_conjecture_assumptions.contains(root)
            && branch_contexts.get(root).is_none_or(|context| {
                context.assumptions.is_empty() && context.sat_context.is_empty()
            })
    }) {
        return KernelVerdict::Rejected(
            "proof has no unconditional discharged `$false` root".into(),
        );
    }
    if limits
        .deadline
        .is_some_and(|deadline| Instant::now() >= deadline)
    {
        KernelVerdict::Inconclusive("strict verification deadline expired".into())
    } else {
        KernelVerdict::Certified
    }
}

fn merge_branch_contexts(left: &BranchContext, right: &BranchContext) -> BranchContext {
    let mut assumptions = left.assumptions.clone();
    for assumption in &right.assumptions {
        if !assumptions.contains(assumption) {
            assumptions.push(assumption.clone());
        }
    }
    let mut sat_context = left.sat_context.clone();
    sat_context.extend(right.sat_context.iter().copied());
    sat_context.sort_unstable();
    sat_context.dedup();
    BranchContext {
        assumptions,
        sat_context,
    }
}

fn expected_status(rule: &str) -> Option<&'static str> {
    match rule {
        "negated_conjecture" | "assume_negation" => Some("cth"),
        "skolemisation"
        | "skolemize"
        | "avatar_split_clause"
        | "avatar_component_clause"
        | "avatar_branch_refutation"
        | "split_component" => Some("esa"),
        "fof_nnf"
        | "fof_nnf_transformation"
        | "nnf_transformation"
        | "variable_rename"
        | "rename_variable"
        | "rename"
        | "alpha"
        | "rectify"
        | "copy"
        | "assume"
        | "rewrite"
        | "duplicate"
        | "reassociate"
        | "formula_equivalence"
        | "equivalence"
        | "fof_simplification"
        | "true_and_iff_removal"
        | "trivial_inequality_removal"
        | "evaluation"
        | "remove_duplicate_literals"
        | "duplicate_literal_removal"
        | "flattening"
        | "distribute"
        | "ennf_transformation"
        | "simplification"
        | "double_negation"
        | "remove_double_negation"
        | "commute"
        | "excluded_middle"
        | "tautology"
        | "clause_tautology"
        | "modus_ponens"
        | "instantiate_mp"
        | "contrapositive"
        | "disjunctive_syllogism"
        | "horn"
        | "consequence"
        | "ex_falso"
        | "weaken"
        | "reflexivity"
        | "symmetry"
        | "equality_symmetry"
        | "congruence"
        | "equality_congruence"
        | "transitivity"
        | "instantiate"
        | "instantiation"
        | "definition_renaming"
        | "existential_gen"
        | "conjunction"
        | "split_conjunct"
        | "cnf_transformation"
        | "clausify"
        | "resolution"
        | "resolve"
        | "res"
        | "subsumption_resolution"
        | "mrr"
        | "ssi"
        | "unit_conflict"
        | "unc"
        | "factoring"
        | "factor"
        | "equality_resolution"
        | "destructive_equality_resolution"
        | "equality_factoring"
        | "equality_normalization"
        | "condensation"
        | "con"
        | "demodulation"
        | "goal_transformation"
        | "ac_normalization"
        | "avatar_sat_refutation"
        | "sat_backed_refutation"
        | "superposition"
        | "ac_superposition"
        | "ac_resolution"
        | "paramodulation"
        | "paramodulate"
        | "paramod" => Some("thm"),
        _ => None,
    }
}

fn cnf_literal_count(statement: &CNFStatement<'_>) -> usize {
    fn count(formula: &CNFFormula<'_>) -> usize {
        match formula {
            CNFFormula::Parens(inner) => count(inner),
            CNFFormula::Disjunction(literals) => literals.len(),
        }
    }
    match statement {
        CNFStatement::Logical(formula) => count(formula),
    }
}

fn register_signatures(
    formula: &Formula,
    signatures: &mut HashMap<mrs_core::SymbolId, usize>,
) -> Result<(), String> {
    fn visit_term(
        value: &Term,
        signatures: &mut HashMap<mrs_core::SymbolId, usize>,
    ) -> Result<(), String> {
        match value {
            Term::Var(_) => Ok(()),
            Term::App(symbol, args) => {
                register(*symbol, args.len(), signatures)?;
                for arg in args {
                    visit_term(arg, signatures)?;
                }
                Ok(())
            }
        }
    }
    fn atom(
        atom: &Atom,
        signatures: &mut HashMap<mrs_core::SymbolId, usize>,
    ) -> Result<(), String> {
        match atom {
            Atom::Pred(symbol, args) => {
                register(*symbol, args.len(), signatures)?;
                for arg in args {
                    visit_term(arg, signatures)?;
                }
                Ok(())
            }
            Atom::Eq(left, right) => {
                visit_term(left, signatures)?;
                visit_term(right, signatures)
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn visit(
        formula: &Formula,
        signatures: &mut HashMap<mrs_core::SymbolId, usize>,
    ) -> Result<(), String> {
        match formula {
            Formula::Atom(atom_value) => atom(atom_value, signatures),
            Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
                visit(inner, signatures)
            }
            Formula::And(parts) | Formula::Or(parts) => {
                for part in parts {
                    visit(part, signatures)?;
                }
                Ok(())
            }
            Formula::Implies(left, right) | Formula::Iff(left, right) => {
                visit(left, signatures)?;
                visit(right, signatures)
            }
            Formula::True | Formula::False => Ok(()),
        }
    }
    fn register(
        symbol: mrs_core::SymbolId,
        arity: usize,
        signatures: &mut HashMap<mrs_core::SymbolId, usize>,
    ) -> Result<(), String> {
        if let Some(previous) = signatures.insert(symbol, arity)
            && previous != arity
        {
            return Err(format!(
                "symbol {} used with arities {} and {}",
                symbol.index(),
                previous,
                arity
            ));
        }
        Ok(())
    }
    visit(formula, signatures)
}

fn is_introduced_definition(annotations: &mrs_tptp::Annotations<'_>) -> bool {
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = &annotations.source else {
        return false;
    };
    args.first().is_some_and(|term| {
        matches!(
            term,
            GeneralTerm::Word(AtomicWord::Lower("definition"))
                | GeneralTerm::Word(AtomicWord::SingleQuoted("definition"))
        )
    })
}

fn is_skolem_symbol_introduction(annotations: &mrs_tptp::Annotations<'_>) -> bool {
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = &annotations.source else {
        return false;
    };
    matches!(
        args.get(2),
        Some(GeneralTerm::List(items)) if items.iter().any(|item| matches!(
            item,
            GeneralTerm::Word(AtomicWord::Lower("skolem_symbol_introduction"))
                | GeneralTerm::Word(AtomicWord::SingleQuoted("skolem_symbol_introduction"))
        ))
    )
}

fn declared_definition_symbol<'a>(annotations: &'a mrs_tptp::Annotations<'a>) -> Option<&'a str> {
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = &annotations.source else {
        return None;
    };
    let GeneralTerm::List(info) = args.get(1)? else {
        return None;
    };
    for item in info {
        let GeneralTerm::Function(AtomicWord::Lower("new_symbols"), args) = item else {
            continue;
        };
        let GeneralTerm::List(symbols) = args.get(1)? else {
            continue;
        };
        if symbols.len() == 1
            && let GeneralTerm::Word(AtomicWord::Lower(symbol) | AtomicWord::SingleQuoted(symbol)) =
                &symbols[0]
        {
            return Some(symbol);
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Literal {
    positive: bool,
    atom: Atom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BranchContext {
    assumptions: Vec<BranchAssumption>,
    sat_context: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BranchAssumption {
    split_parent: usize,
    branch_index: usize,
    literal: Literal,
    sat_var: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AvatarSplitContext {
    split_parent: usize,
    parent_literals: Vec<Literal>,
    branch_vars: Vec<u32>,
    component_literal_indices: Vec<Vec<usize>>,
    inherited_vars: Vec<u32>,
    inherited_assumptions: Vec<BranchAssumption>,
}

impl Node<'_> {
    fn status(&self) -> Option<&str> {
        self.formula
            .annotations()
            .and_then(|annotations| annotations.status())
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "leaf_matching_tests.rs"]
mod leaf_matching_tests;
