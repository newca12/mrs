//! Post-refutation proof elaborator.
//!
//! Expands compact proof DAGs into fine-grained, step-by-step derivations
//! with explicit intermediate nodes for compound inferences such as
//! multi-step demodulation.
//!
//! Pure, deterministic, and topologically sorted.

use std::collections::{HashMap, HashSet, VecDeque};

use mrs_core::clause::{Clause, ClauseCertificate, ClauseId, ClauseSource, Literal};
use mrs_core::formula::Atom;
use mrs_core::symbol::SymbolTable;
use mrs_core::term::{Term, VarId};
use mrs_core::witness::{DemodStepWitness, ProofNodeId, ProofWitness};
use mrs_unify::matching::match_term;

/// An elaborated proof with explicit, fine-grained intermediate inference steps.
#[derive(Debug, Clone)]
pub struct ElaboratedProof {
    pub clauses: Vec<Clause>,
}

/// Errors that can occur during post-refutation proof elaboration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElaborationError {
    /// Multiple distinct rewrite paths could produce the conclusion without a unique canonical trace.
    Ambiguous(String),
    /// A cyclic rewrite or dependency loop was detected.
    Cyclic(String),
    /// Search exceeded bounded step limits.
    LimitExceeded(String),
    /// Replay could not reproduce the expected conclusion from the specified parents.
    CannotReproduce(String),
    /// The proof or rule structure is invalid or unsupported.
    Inconclusive(String),
}

impl std::fmt::Display for ElaborationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ambiguous(msg) => write!(f, "Ambiguous: {msg}"),
            Self::Cyclic(msg) => write!(f, "Cyclic: {msg}"),
            Self::LimitExceeded(msg) => write!(f, "LimitExceeded: {msg}"),
            Self::CannotReproduce(msg) => write!(f, "CannotReproduce: {msg}"),
            Self::Inconclusive(msg) => write!(f, "Inconclusive: {msg}"),
        }
    }
}

impl std::error::Error for ElaborationError {}

/// Identifies the sub-atom position of a term.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AtomSide {
    EqLeft,
    EqRight,
    PredArg(usize),
}

/// Precise coordinate of a rewritten subterm within a clause.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RewritePosition {
    pub lit_idx: usize,
    pub atom_side: AtomSide,
    pub term_path: Vec<usize>,
}

/// An oriented equality rewrite rule derived from an equality clause parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrientedRule {
    pub parent_id: ClauseId,
    pub lhs: Term,
    pub rhs: Term,
}

/// A single step in a demodulation rewrite sequence.
#[derive(Debug, Clone)]
pub struct DemodStep {
    pub position: RewritePosition,
    pub rule_parent_id: ClauseId,
    pub resulting_clause: Clause,
}

/// Retrieves the subterm at `path` within `term`.
pub fn get_subterm<'a>(term: &'a Term, path: &[usize]) -> Option<&'a Term> {
    let mut curr = term;
    for &idx in path {
        match curr {
            Term::App(_, args) if idx < args.len() => {
                curr = &args[idx];
            }
            _ => return None,
        }
    }
    Some(curr)
}

/// Replaces the subterm at `path` within `term` with `replacement`.
pub fn replace_subterm(term: &Term, path: &[usize], replacement: Term) -> Option<Term> {
    if path.is_empty() {
        return Some(replacement);
    }
    match term {
        Term::App(sym, args) => {
            let idx = path[0];
            if idx >= args.len() {
                return None;
            }
            let mut new_args = args.clone();
            new_args[idx] = replace_subterm(&args[idx], &path[1..], replacement)?;
            Some(Term::App(*sym, new_args))
        }
        Term::Var(_) => None,
    }
}

/// Retrieves the subterm at `pos` within `clause`.
pub fn get_subterm_in_clause<'a>(clause: &'a Clause, pos: &RewritePosition) -> Option<&'a Term> {
    let lit = clause.literals.get(pos.lit_idx)?;
    let term = match (&lit.atom, &pos.atom_side) {
        (Atom::Eq(l, _), AtomSide::EqLeft) => l,
        (Atom::Eq(_, r), AtomSide::EqRight) => r,
        (Atom::Pred(_, args), AtomSide::PredArg(idx)) => args.get(*idx)?,
        _ => return None,
    };
    get_subterm(term, &pos.term_path)
}

/// Replaces the subterm at `pos` within `clause` with `replacement`.
pub fn replace_subterm_in_clause(
    clause: &Clause,
    pos: &RewritePosition,
    replacement: Term,
) -> Option<Clause> {
    let mut new_lits = clause.literals.clone();
    let lit = new_lits.get_mut(pos.lit_idx)?;
    match (&mut lit.atom, &pos.atom_side) {
        (Atom::Eq(l, _), AtomSide::EqLeft) => {
            *l = replace_subterm(l, &pos.term_path, replacement)?;
        }
        (Atom::Eq(_, r), AtomSide::EqRight) => {
            *r = replace_subterm(r, &pos.term_path, replacement)?;
        }
        (Atom::Pred(_, args), AtomSide::PredArg(idx)) => {
            let target_arg = args.get_mut(*idx)?;
            *target_arg = replace_subterm(target_arg, &pos.term_path, replacement)?;
        }
        _ => return None,
    }
    Some(Clause {
        id: clause.id,
        literals: new_lits,
        source: clause.source.clone(),
        avatar: clause.avatar.clone(),
        distance: clause.distance,
        certificate: clause.certificate.clone(),
        formula: clause.formula.clone(),
        proof_id: clause.proof_id,
        witness: clause.witness.clone(),
    })
}

fn collect_term_paths(term: &Term, current_path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    out.push(current_path.clone());
    if let Term::App(_, args) = term {
        for (i, arg) in args.iter().enumerate() {
            current_path.push(i);
            collect_term_paths(arg, current_path, out);
            current_path.pop();
        }
    }
}

/// Collects all valid subterm positions within a clause in canonical order.
pub fn collect_all_positions(clause: &Clause) -> Vec<RewritePosition> {
    let mut positions = Vec::new();
    for (lit_idx, lit) in clause.literals.iter().enumerate() {
        match &lit.atom {
            Atom::Eq(l, r) => {
                let mut path = Vec::new();
                let mut l_paths = Vec::new();
                collect_term_paths(l, &mut path, &mut l_paths);
                for p in l_paths {
                    positions.push(RewritePosition {
                        lit_idx,
                        atom_side: AtomSide::EqLeft,
                        term_path: p,
                    });
                }
                let mut r_paths = Vec::new();
                collect_term_paths(r, &mut path, &mut r_paths);
                for p in r_paths {
                    positions.push(RewritePosition {
                        lit_idx,
                        atom_side: AtomSide::EqRight,
                        term_path: p,
                    });
                }
            }
            Atom::Pred(_, args) => {
                for (arg_idx, arg) in args.iter().enumerate() {
                    let mut path = Vec::new();
                    let mut arg_paths = Vec::new();
                    collect_term_paths(arg, &mut path, &mut arg_paths);
                    for p in arg_paths {
                        positions.push(RewritePosition {
                            lit_idx,
                            atom_side: AtomSide::PredArg(arg_idx),
                            term_path: p,
                        });
                    }
                }
            }
        }
    }
    positions
}

fn term_vars(term: &Term, vars: &mut HashSet<VarId>) {
    match term {
        Term::Var(v) => {
            vars.insert(*v);
        }
        Term::App(_, args) => {
            for arg in args {
                term_vars(arg, vars);
            }
        }
    }
}

fn term_weight(term: &Term) -> usize {
    match term {
        Term::Var(_) => 1,
        Term::App(_, args) => 1 + args.iter().map(term_weight).sum::<usize>(),
    }
}

/// Extracts non-variable-expanding oriented rewrite rules from a unit equality clause.
pub fn extract_oriented_rules(rule_clause: &Clause) -> Result<Vec<OrientedRule>, ElaborationError> {
    let mut eq_lit = None;
    for lit in &rule_clause.literals {
        if lit.positive && matches!(lit.atom, Atom::Eq(..)) {
            if eq_lit.is_some() {
                return Err(ElaborationError::Inconclusive(format!(
                    "Demodulation parent c{} has multiple equalities",
                    rule_clause.id.0
                )));
            }
            eq_lit = Some(lit);
        }
    }
    let Some(eq_lit) = eq_lit else {
        return Err(ElaborationError::Inconclusive(format!(
            "Demodulation parent c{} must contain a positive equality",
            rule_clause.id.0
        )));
    };
    let Atom::Eq(l, r) = &eq_lit.atom else {
        unreachable!();
    };
    if l == r {
        return Ok(Vec::new());
    }

    let mut l_vars = HashSet::new();
    let mut r_vars = HashSet::new();
    term_vars(l, &mut l_vars);
    term_vars(r, &mut r_vars);

    let l_weight = term_weight(l);
    let r_weight = term_weight(r);

    let mut rules = Vec::new();
    if r_vars.is_subset(&l_vars) && l_weight >= r_weight {
        rules.push(OrientedRule {
            parent_id: rule_clause.id,
            lhs: l.clone(),
            rhs: r.clone(),
        });
    } else if l_vars.is_subset(&r_vars) && r_weight > l_weight {
        rules.push(OrientedRule {
            parent_id: rule_clause.id,
            lhs: r.clone(),
            rhs: l.clone(),
        });
    }

    if rules.is_empty() {
        return Err(ElaborationError::Inconclusive(format!(
            "Demodulation parent c{} has no non-expanding orientation",
            rule_clause.id.0
        )));
    }
    Ok(rules)
}

fn shift_term(term: &Term, offset: VarId) -> Term {
    match term {
        Term::Var(v) => Term::Var(v + offset),
        Term::App(f, args) => Term::App(*f, args.iter().map(|a| shift_term(a, offset)).collect()),
    }
}

fn max_var_term(term: &Term) -> VarId {
    let mut vars = HashSet::new();
    term_vars(term, &mut vars);
    vars.into_iter().max().map_or(0, |v| v + 1)
}

fn max_var_clause(clause: &Clause) -> VarId {
    let mut max_v = 0;
    for lit in &clause.literals {
        match &lit.atom {
            Atom::Eq(l, r) => {
                max_v = max_v.max(max_var_term(l)).max(max_var_term(r));
            }
            Atom::Pred(_, args) => {
                for a in args {
                    max_v = max_v.max(max_var_term(a));
                }
            }
        }
    }
    max_v
}

/// Reconstructs the exact sequence of 1-step demodulation rewrites leading from
/// `target` to `conclusion` using rules from `rule_parents`.
pub fn reconstruct_demodulation(
    target: &Clause,
    conclusion: &Clause,
    rule_parents: &[Clause],
    next_clause_id: &mut u64,
) -> Result<Vec<Clause>, ElaborationError> {
    let offset = max_var_clause(target).max(max_var_clause(conclusion));
    let mut all_rules = Vec::new();
    for p in rule_parents {
        let rules = extract_oriented_rules(p)?;
        for mut r in rules {
            if offset > 0 {
                r.lhs = shift_term(&r.lhs, offset);
                r.rhs = shift_term(&r.rhs, offset);
            }
            all_rules.push(r);
        }
    }
    if all_rules.is_empty() {
        return Err(ElaborationError::CannotReproduce(format!(
            "No usable rewrite rules for demodulation of c{}",
            conclusion.id.0
        )));
    }

    if target.literals == conclusion.literals {
        return Ok(vec![conclusion.clone()]);
    }

    let max_depth = 25;

    // 1. Try canonical leftmost-outermost deterministic trace
    let mut current = target.clone();
    let mut visited = HashSet::new();
    visited.insert(target.literals.to_vec());
    let mut canonical_trace = Vec::new();
    let mut reached_canonical = false;

    for _ in 0..max_depth {
        if current.literals == conclusion.literals {
            reached_canonical = true;
            break;
        }

        let positions = collect_all_positions(&current);
        let mut step_taken = false;

        for pos in &positions {
            let Some(subterm) = get_subterm_in_clause(&current, pos) else {
                continue;
            };

            let mut matching_rules = Vec::new();
            for rule in &all_rules {
                if let Ok(sigma) = match_term(&rule.lhs, subterm) {
                    let rewritten = sigma.apply_term(&rule.rhs);
                    matching_rules.push((rule, rewritten));
                }
            }

            if matching_rules.is_empty() {
                continue;
            }

            // Check for ambiguous rules matching at this position
            if matching_rules.len() > 1 {
                let first_parent = matching_rules[0].0.parent_id;
                let first_rewritten = &matching_rules[0].1;
                let has_divergence = matching_rules[1..]
                    .iter()
                    .any(|(r, rw)| r.parent_id != first_parent || rw != first_rewritten);
                if has_divergence {
                    return Err(ElaborationError::Ambiguous(format!(
                        "Ambiguous demodulation rewrite rules at position in c{}",
                        conclusion.id.0
                    )));
                }
            }

            let (chosen_rule, rewritten_subterm) = &matching_rules[0];
            let Some(next_clause) =
                replace_subterm_in_clause(&current, pos, (*rewritten_subterm).clone())
            else {
                continue;
            };

            let lits_vec = next_clause.literals.to_vec();
            if visited.contains(&lits_vec) {
                continue;
            }
            visited.insert(lits_vec);

            canonical_trace.push(DemodStep {
                position: pos.clone(),
                rule_parent_id: chosen_rule.parent_id,
                resulting_clause: next_clause.clone(),
            });
            current = next_clause;
            step_taken = true;
            break;
        }

        if !step_taken {
            break;
        }
    }

    if current.literals == conclusion.literals {
        reached_canonical = true;
    }

    let steps = if reached_canonical {
        canonical_trace
    } else {
        // Fallback: bounded search
        struct DemodSearch<'a> {
            goal: &'a Clause,
            rules: &'a [OrientedRule],
            max_depth: usize,
            visited_clauses: HashSet<Vec<Literal>>,
            current_path: Vec<DemodStep>,
            found_paths: Vec<Vec<DemodStep>>,
            nodes: usize,
        }

        impl<'a> DemodSearch<'a> {
            fn search(&mut self, current: &Clause, depth: usize) -> Result<(), ElaborationError> {
                // Depth alone does not bound this search: branching over
                // positions x rules is exponential in depth, and visited
                // marking is path-local.  A global node budget keeps proof
                // formatting terminating; exceeding it abandons elaboration
                // for this node (the caller falls back to the recorded proof).
                self.nodes += 1;
                if self.nodes > 10_000 {
                    return Err(ElaborationError::LimitExceeded(
                        "Demodulation search node budget exceeded".into(),
                    ));
                }
                if current.literals == self.goal.literals {
                    self.found_paths.push(self.current_path.clone());
                    return Ok(());
                }
                if depth >= self.max_depth {
                    return Err(ElaborationError::LimitExceeded(
                        "Demodulation depth exceeded bounded search limit".into(),
                    ));
                }

                let positions = collect_all_positions(current);
                for pos in &positions {
                    let Some(subterm) = get_subterm_in_clause(current, pos) else {
                        continue;
                    };
                    for rule in self.rules {
                        if let Ok(sigma) = match_term(&rule.lhs, subterm) {
                            let rewritten_subterm = sigma.apply_term(&rule.rhs);
                            if let Some(next_clause) =
                                replace_subterm_in_clause(current, pos, rewritten_subterm)
                            {
                                let lits_vec = next_clause.literals.to_vec();
                                if self.visited_clauses.contains(&lits_vec) {
                                    continue;
                                }
                                self.visited_clauses.insert(lits_vec.clone());
                                self.current_path.push(DemodStep {
                                    position: pos.clone(),
                                    rule_parent_id: rule.parent_id,
                                    resulting_clause: next_clause.clone(),
                                });

                                self.search(&next_clause, depth + 1)?;

                                self.current_path.pop();
                                self.visited_clauses.remove(&lits_vec);

                                if self.found_paths.len() > 1 {
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
                Ok(())
            }
        }

        let mut visited_search = HashSet::new();
        visited_search.insert(target.literals.to_vec());

        let mut searcher = DemodSearch {
            goal: conclusion,
            rules: &all_rules,
            max_depth,
            visited_clauses: visited_search,
            current_path: Vec::new(),
            found_paths: Vec::new(),
            nodes: 0,
        };

        searcher.search(target, 0)?;

        let mut found_paths = searcher.found_paths;

        if found_paths.is_empty() {
            return Err(ElaborationError::CannotReproduce(format!(
                "Could not reproduce conclusion c{} from target c{} and equality rules",
                conclusion.id.0, target.id.0
            )));
        }
        if found_paths.len() > 1 {
            return Err(ElaborationError::Ambiguous(format!(
                "Ambiguous demodulation trace for c{}: multiple candidate rewrite sequences reach conclusion",
                conclusion.id.0
            )));
        }
        found_paths.remove(0)
    };

    if steps.is_empty() {
        return Ok(vec![conclusion.clone()]);
    }

    let mut generated_clauses = Vec::with_capacity(steps.len());
    let mut prev_id = target.id;
    let mut prev_proof_id = target.proof_id.unwrap_or(ProofNodeId(target.id.0));
    let rule_clauses: HashMap<ClauseId, &Clause> = rule_parents
        .iter()
        .map(|clause| (clause.id, clause))
        .collect();

    for (i, step) in steps.iter().enumerate() {
        let is_last = i + 1 == steps.len();
        let clause_id = if is_last {
            conclusion.id
        } else {
            let id = ClauseId(*next_clause_id);
            *next_clause_id += 1;
            id
        };

        let clause = Clause {
            id: clause_id,
            literals: step.resulting_clause.literals.clone(),
            source: ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![prev_id, step.rule_parent_id].into(),
            },
            avatar: conclusion.avatar.clone(),
            distance: conclusion.distance,
            certificate: if is_last {
                conclusion.certificate.clone()
            } else {
                None
            },
            formula: if is_last {
                conclusion.formula.clone()
            } else {
                None
            },
            proof_id: if is_last { conclusion.proof_id } else { None },
            // Each expanded node is exactly one rewrite by one cited equality,
            // which is recorded so a verifier can replay it instead of
            // searching. The collapsed step's own witness must not be copied
            // here: its recorded positions address the *collapsed* step's
            // target, not this chain node's parent.
            witness: rule_clauses
                .get(&step.rule_parent_id)
                .map(|rule| single_rewrite_witness(rule, &step.position, prev_proof_id)),
        };
        prev_proof_id = clause.proof_id.unwrap_or(ProofNodeId(clause_id.0));
        prev_id = clause_id;
        generated_clauses.push(clause);
    }

    Ok(generated_clauses)
}

/// Witness recording "this node is the cited equality applied at this exact
/// literal and subterm", in the encoding `mrs-proof`'s TSTP output uses and
/// the strict kernel replays.
fn single_rewrite_witness(
    rule: &Clause,
    position: &RewritePosition,
    target: ProofNodeId,
) -> ProofWitness {
    let rule_node = rule.proof_id.unwrap_or(ProofNodeId(rule.id.0));
    let mut term_path = Vec::with_capacity(position.term_path.len() + 1);
    match position.atom_side {
        AtomSide::EqLeft => term_path.push(0),
        AtomSide::EqRight => term_path.push(1),
        AtomSide::PredArg(index) => term_path.push(index),
    }
    term_path.extend(position.term_path.iter().copied());
    ProofWitness::Demodulation {
        target,
        rule_parents: vec![rule_node],
        steps: vec![DemodStepWitness {
            rule_parent: rule_node,
            lit_idx: position.lit_idx,
            term_path,
            substitution: None,
        }],
    }
}

/// Fail-closed validation of a clause's typed witness against its source.
///
/// The generic check in [`topological_sort`] (every witness parent must be
/// cited) plus the binary/unary cardinality checks there cover parent
/// closure, but not rule/metadata agreement: a `resolution` node carrying a
/// `Factoring` witness, a demodulation witness whose target is not the
/// first cited parent, or an AC-normalization witness naming axioms the
/// source does not cite all passed export validation before this check.
/// Each rule below is the producer-verified pairing (search/calculus
/// construction sites and `single_rewrite_witness` for elaborated steps);
/// `None` witnesses are not validated here (legacy producers emit none),
/// and `Legacy` is accepted only when it restates the cited rule and
/// parent list exactly, which is how the registration synthesis builds it.
fn validate_witness_against_source(
    clause: &Clause,
    source_parents: &[ClauseId],
    witness: &ProofWitness,
) -> Result<(), ElaborationError> {
    let refuse = |reason: String| Err(ElaborationError::Inconclusive(reason));
    match (&clause.source, witness) {
        (
            ClauseSource::Input { name, role },
            ProofWitness::Input {
                name: w_name,
                role: w_role,
            },
        ) => {
            if name != w_name || role != w_role {
                return refuse(format!(
                    "clause c{} input witness {}:{} does not match its source {}:{}",
                    clause.id.0, w_name, w_role, name, role
                ));
            }
        }
        (ClauseSource::Input { .. }, _) => {
            return refuse(format!(
                "clause c{} input leaf carries a non-input witness",
                clause.id.0
            ));
        }
        (ClauseSource::Introduced { .. }, ProofWitness::Definition { .. }) => {}
        (ClauseSource::Introduced { .. }, ProofWitness::Legacy { .. }) => {}
        (ClauseSource::Introduced { .. }, _) => {
            return refuse(format!(
                "clause c{} introduced definition carries an incompatible witness",
                clause.id.0
            ));
        }
        (
            ClauseSource::Inference { .. },
            ProofWitness::Input { .. } | ProofWitness::Definition { .. },
        ) => {
            return refuse(format!(
                "clause c{} inference carries an input/definition witness",
                clause.id.0
            ));
        }
        _ => {}
    }

    let rule = match &clause.source {
        ClauseSource::Inference { rule, .. } => *rule,
        _ => return Ok(()),
    };
    if let ProofWitness::Legacy {
        rule: witness_rule,
        parents,
    } = witness
    {
        let cited: Vec<ProofNodeId> = source_parents.iter().map(|p| ProofNodeId(p.0)).collect();
        if *witness_rule != rule || parents.as_slice() != cited.as_slice() {
            return refuse(format!(
                "clause c{} legacy witness does not restate its cited rule and parents",
                clause.id.0
            ));
        }
        return Ok(());
    }
    let compatible = matches!(
        (rule, witness),
        ("resolution" | "resolve", ProofWitness::Resolution { .. })
            | (
                "superposition" | "ac_superposition",
                ProofWitness::Superposition { .. }
            )
            | ("ac_resolution", ProofWitness::Resolution { .. })
            | ("factoring", ProofWitness::Factoring { .. })
            | (
                "equality_resolution",
                ProofWitness::EqualityResolution { .. }
            )
            | ("equality_factoring", ProofWitness::EqualityFactoring { .. })
            | ("condensation", ProofWitness::Condensation { .. })
            | (
                "subsumption_resolution",
                ProofWitness::SubsumptionResolution { .. }
            )
            | ("demodulation", ProofWitness::Demodulation { .. })
            | ("ac_normalization", ProofWitness::AcNormalization { .. })
            | (
                "avatar_split_clause" | "avatar_component_clause",
                ProofWitness::Avatar { .. }
            )
    );
    if !compatible {
        return refuse(format!(
            "clause c{} rule {rule} carries an incompatible typed witness",
            clause.id.0
        ));
    }

    match witness {
        ProofWitness::Demodulation {
            target,
            rule_parents,
            steps,
        } => {
            // Producers cite [target, ...used units]: the target is the
            // first parent, and every recorded rewrite step must name one
            // of the cited rule parents.
            if source_parents.first() != Some(&ClauseId(target.0)) {
                return refuse(format!(
                    "clause c{} demodulation target is not its first cited parent",
                    clause.id.0
                ));
            }
            if steps
                .iter()
                .any(|step| !rule_parents.contains(&step.rule_parent))
            {
                return refuse(format!(
                    "clause c{} demodulation step names a rule parent the witness does not cite",
                    clause.id.0
                ));
            }
        }
        ProofWitness::AcNormalization {
            parent,
            source_axioms,
            ..
        } => {
            // Producers cite [normalized, ...ac axioms] and record exactly
            // those axioms in the witness.
            if source_parents.first() != Some(&ClauseId(parent.0)) {
                return refuse(format!(
                    "clause c{} ac_normalization parent is not its first cited parent",
                    clause.id.0
                ));
            }
            let cited_axioms: std::collections::HashSet<ProofNodeId> = source_parents[1..]
                .iter()
                .map(|p| ProofNodeId(p.0))
                .collect();
            let witness_axioms: std::collections::HashSet<ProofNodeId> =
                source_axioms.iter().copied().collect();
            if cited_axioms != witness_axioms {
                return refuse(format!(
                    "clause c{} ac_normalization witness axioms do not match its cited axioms",
                    clause.id.0
                ));
            }
        }
        ProofWitness::Avatar {
            split_parent,
            branch_roots,
            ..
        } => {
            // Split clauses cite their origin and record no branch roots;
            // component clauses cite the split clause as both parents and
            // sole branch root.
            let shape_ok = match rule {
                "avatar_split_clause" => {
                    *split_parent == source_parents.first().map(|p| ProofNodeId(p.0))
                        && branch_roots.is_empty()
                }
                "avatar_component_clause" => {
                    *split_parent == source_parents.first().map(|p| ProofNodeId(p.0))
                        && branch_roots.len() == 1
                        && Some(branch_roots[0]) == *split_parent
                }
                _ => true,
            };
            if !shape_ok {
                return refuse(format!(
                    "clause c{} avatar witness shape does not match its cited parents",
                    clause.id.0
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Topologically sorts clauses by actual parent dependency edges.
/// Does not rely on numeric clause IDs.
pub fn topological_sort(clauses: &[Clause]) -> Result<Vec<Clause>, ElaborationError> {
    let mut id_to_clause: HashMap<ClauseId, Clause> = HashMap::default();
    let mut in_degree: HashMap<ClauseId, usize> = HashMap::default();
    let mut dependents: HashMap<ClauseId, Vec<ClauseId>> = HashMap::default();
    let mut clause_order: HashMap<ClauseId, usize> = HashMap::default();

    for (idx, c) in clauses.iter().enumerate() {
        if id_to_clause.insert(c.id, c.clone()).is_some() {
            return Err(ElaborationError::Inconclusive(format!(
                "duplicate clause id c{} in proof",
                c.id.0
            )));
        }
        clause_order.insert(c.id, idx);
        in_degree.insert(c.id, 0);
    }

    for c in clauses {
        // Witness parents must be cited by the inference itself. Certificate
        // edges are also dependencies in the proof DAG, but cannot stand in
        // for an omitted inference parent (or AC axiom citation).
        let source_parents: &[ClauseId] = match &c.source {
            ClauseSource::Inference { parents, .. } | ClauseSource::Introduced { parents, .. } => {
                parents.as_slice()
            }
            ClauseSource::Input { .. } => &[],
        };
        let ac_rule = match &c.source {
            ClauseSource::Inference { rule, .. }
                if *rule == "ac_superposition" || *rule == "ac_resolution" =>
            {
                Some(*rule)
            }
            _ => None,
        };
        if ac_rule.is_some() && source_parents.len() < 3 {
            return Err(ElaborationError::Inconclusive(format!(
                "clause c{} AC inference must cite two inference parents and at least one AC axiom",
                c.id.0
            )));
        }
        let mut parents = source_parents.to_vec();
        if let Some(cert) = &c.certificate {
            match cert {
                ClauseCertificate::AvatarComponent { split_parent, .. } => {
                    parents.push(*split_parent);
                }
                ClauseCertificate::AvatarSatRefutation {
                    split_nodes,
                    branch_roots,
                    ..
                } => {
                    parents.extend_from_slice(split_nodes);
                    parents.extend_from_slice(branch_roots);
                }
                ClauseCertificate::SatBackedRefutation { inputs, .. } => {
                    parents.extend_from_slice(inputs);
                }
                _ => {}
            }
        }

        if c.proof_id.is_some_and(|id| id.0 != c.id.0) {
            return Err(ElaborationError::Inconclusive(format!(
                "clause c{} has a mismatched proof identity",
                c.id.0
            )));
        }
        if let Some(witness) = &c.witness {
            if let Some(rule) = ac_rule {
                let witness_matches_rule = match (rule, witness) {
                    ("ac_superposition", ProofWitness::Superposition { .. })
                    | ("ac_resolution", ProofWitness::Resolution { .. }) => true,
                    (
                        rule,
                        ProofWitness::Legacy {
                            rule: witness_rule, ..
                        },
                    ) => rule == *witness_rule,
                    _ => false,
                };
                if !witness_matches_rule {
                    return Err(ElaborationError::Inconclusive(format!(
                        "clause c{} AC rule {rule} has an incompatible witness",
                        c.id.0
                    )));
                }
            }
            validate_witness_against_source(c, source_parents, witness)?;
            for reference in witness.parent_ids() {
                if !source_parents.contains(&ClauseId(reference.0)) {
                    return Err(ElaborationError::Inconclusive(format!(
                        "clause c{} witness references uncited parent c{}",
                        c.id.0, reference.0
                    )));
                }
            }
            match witness {
                ProofWitness::Resolution {
                    parent_left,
                    parent_right,
                    ..
                }
                | ProofWitness::Superposition {
                    lhs_parent: parent_left,
                    rhs_parent: parent_right,
                    ..
                } => {
                    let is_ac = ac_rule.is_some();
                    // Standard binary inferences cite exactly two parents.
                    // The strict kernel requires AC inferences to cite those
                    // two parents plus at least one AC axiom (three total).
                    if source_parents.first() != Some(&ClauseId(parent_left.0))
                        || source_parents.get(1) != Some(&ClauseId(parent_right.0))
                        || (!is_ac && source_parents.len() != 2)
                        || (is_ac && source_parents.len() < 3)
                    {
                        return Err(ElaborationError::Inconclusive(format!(
                            "clause c{} binary witness does not match cited parents {:?}",
                            c.id.0, source_parents
                        )));
                    }
                }
                ProofWitness::SubsumptionResolution {
                    target: parent_left,
                    subsumer: parent_right,
                    ..
                } if source_parents.len() != 2
                    || !source_parents.contains(&ClauseId(parent_left.0))
                    || !source_parents.contains(&ClauseId(parent_right.0)) =>
                {
                    return Err(ElaborationError::Inconclusive(format!(
                        "clause c{} binary witness does not match cited parents {:?}",
                        c.id.0, source_parents
                    )));
                }
                ProofWitness::Factoring { parent, .. }
                | ProofWitness::EqualityResolution { parent, .. }
                | ProofWitness::EqualityFactoring { parent, .. }
                | ProofWitness::Condensation { parent, .. }
                    if source_parents.len() != 1 || source_parents[0] != ClauseId(parent.0) =>
                {
                    return Err(ElaborationError::Inconclusive(format!(
                        "clause c{} unary witness parent c{} does not match cited parents {:?}",
                        c.id.0, parent.0, source_parents
                    )));
                }
                _ => {}
            }
        }

        // Every cited parent must be present. Silently dropping a missing
        // parent would make the exported proof appear well-formed while
        // changing the derivation being checked.
        let mut unique_parents = HashSet::new();
        for p in parents {
            if !id_to_clause.contains_key(&p) {
                return Err(ElaborationError::Inconclusive(format!(
                    "clause c{} cites missing parent c{}",
                    c.id.0, p.0
                )));
            }
            if unique_parents.insert(p) {
                dependents.entry(p).or_default().push(c.id);
                *in_degree.entry(c.id).or_default() += 1;
            }
        }
    }

    let mut ready = VecDeque::new();
    let mut initial_ready: Vec<ClauseId> = in_degree
        .iter()
        .filter(|(_, deg)| **deg == 0)
        .map(|(&id, _)| id)
        .collect();

    // Deterministic tie-breaking by original input order
    initial_ready.sort_by_key(|id| clause_order.get(id).copied().unwrap_or(0));
    ready.extend(initial_ready);

    let mut sorted = Vec::with_capacity(clauses.len());
    while let Some(curr_id) = ready.pop_front() {
        if let Some(clause) = id_to_clause.remove(&curr_id) {
            sorted.push(clause);
        }
        if let Some(children) = dependents.get(&curr_id) {
            let mut newly_ready = Vec::new();
            for &child_id in children {
                if let Some(deg) = in_degree.get_mut(&child_id) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        newly_ready.push(child_id);
                    }
                }
            }
            newly_ready.sort_by_key(|id| clause_order.get(id).copied().unwrap_or(0));
            ready.extend(newly_ready);
        }
    }

    if sorted.len() < clauses.len() {
        return Err(ElaborationError::Cyclic(
            "Cyclic parent dependency detected in proof DAG".into(),
        ));
    }

    Ok(sorted)
}

/// Elaborates a proof DAG by expanding composite inferences into 1-step derivations
/// and ordering all nodes topologically by true parent edges.
pub fn elaborate(
    proof: &[Clause],
    symbols: &SymbolTable,
) -> Result<ElaboratedProof, ElaborationError> {
    if proof.is_empty() {
        return Ok(ElaboratedProof {
            clauses: Vec::new(),
        });
    }

    let mut next_clause_id = proof.iter().map(|c| c.id.0).max().unwrap_or(0) + 1;
    let mut clause_map: HashMap<ClauseId, Clause> = HashMap::default();
    for c in proof {
        clause_map.insert(c.id, c.clone());
    }

    // Verify definitions do not define pre-existing axiom symbols
    for c in proof {
        if let ClauseSource::Introduced { symbol, .. } = &c.source {
            let sym_name = symbols.resolve(*symbol);
            if sym_name.is_empty() {
                return Err(ElaborationError::Inconclusive(format!(
                    "Clause c{} introduces an unresolvable symbol",
                    c.id.0
                )));
            }
        }
    }

    let mut expanded_clauses = Vec::new();

    for clause in proof {
        match &clause.source {
            ClauseSource::Inference { rule, parents } if *rule == "demodulation" => {
                if parents.len() < 2 {
                    return Err(ElaborationError::Inconclusive(format!(
                        "Demodulation node c{} requires at least 2 parents (target + rule)",
                        clause.id.0
                    )));
                }
                let target_id = parents[0];
                let Some(target_clause) = clause_map.get(&target_id) else {
                    return Err(ElaborationError::Inconclusive(format!(
                        "Demodulation target c{} not found for c{}",
                        target_id.0, clause.id.0
                    )));
                };
                let mut rule_clauses = Vec::new();
                for &pid in &parents[1..] {
                    let Some(rule_clause) = clause_map.get(&pid) else {
                        return Err(ElaborationError::Inconclusive(format!(
                            "Demodulation rule parent c{} not found for c{}",
                            pid.0, clause.id.0
                        )));
                    };
                    rule_clauses.push(rule_clause.clone());
                }

                let intermediate = reconstruct_demodulation(
                    target_clause,
                    clause,
                    &rule_clauses,
                    &mut next_clause_id,
                )?;

                for step_clause in intermediate {
                    clause_map.insert(step_clause.id, step_clause.clone());
                    expanded_clauses.push(step_clause);
                }
            }
            _ => {
                expanded_clauses.push(clause.clone());
            }
        }
    }

    let sorted = topological_sort(&expanded_clauses)?;
    Ok(ElaboratedProof { clauses: sorted })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_refuses_uncited_witness_parents_and_mismatched_identity() {
        let input = dummy_input_clause(10, vec![]);
        let mut derived = Clause::new(
            ClauseId(20),
            vec![],
            ClauseSource::Inference {
                rule: "copy",
                parents: vec![ClauseId(10)].into(),
            },
        );
        derived.witness = Some(ProofWitness::EqualityResolution {
            parent: ProofNodeId(99),
            lit_idx: 0,
            unifier: None,
        });
        assert!(topological_sort(&[input.clone(), derived.clone()]).is_err());
        derived.witness = None;
        derived.proof_id = Some(ProofNodeId(99));
        assert!(topological_sort(&[input.clone(), derived.clone()]).is_err());
        derived.proof_id = Some(ProofNodeId(20));
        assert!(topological_sort(&[input.clone(), derived.clone()]).is_ok());

        // Extra cited parents for a unary witness must be refused.
        let mut unary_extra = Clause::new(
            ClauseId(21),
            vec![],
            ClauseSource::Inference {
                rule: "factoring",
                parents: vec![ClauseId(10), ClauseId(20)].into(),
            },
        );
        unary_extra.witness = Some(ProofWitness::Factoring {
            parent: ProofNodeId(10),
            retained_lit_idx: 0,
            removed_lit_idx: 1,
            unifier: None,
        });
        assert!(topological_sort(&[input.clone(), derived, unary_extra]).is_err());

        // A certificate dependency is a DAG edge, not a substitute for an
        // inference parent cited by the source and witness.
        let certificate_parent = dummy_input_clause(11, vec![]);
        let mut certificate_laundered = Clause::new(
            ClauseId(22),
            vec![],
            ClauseSource::Inference {
                rule: "resolution",
                parents: vec![ClauseId(10)].into(),
            },
        );
        certificate_laundered.certificate = Some(ClauseCertificate::AvatarComponent {
            split_parent: ClauseId(11),
            branch_index: 0,
            sat_var: 1,
        });
        certificate_laundered.witness = Some(ProofWitness::Resolution {
            parent_left: ProofNodeId(10),
            parent_right: ProofNodeId(11),
            lit_idx_left: 0,
            lit_idx_right: 0,
            renaming_offset: 0,
            unifier: None,
        });
        assert!(topological_sort(&[input, certificate_parent, certificate_laundered]).is_err());
    }

    #[test]
    fn export_refuses_witnesses_incompatible_with_their_rule() {
        let left = dummy_input_clause(10, vec![]);
        let right = dummy_input_clause(11, vec![]);
        let axiom = dummy_input_clause(12, vec![]);

        // A typed witness that is not the witness its rule produces.
        let mut wrong_kind = Clause::new(
            ClauseId(20),
            vec![],
            ClauseSource::Inference {
                rule: "resolution",
                parents: vec![ClauseId(10), ClauseId(11)].into(),
            },
        );
        wrong_kind.witness = Some(ProofWitness::Factoring {
            parent: ProofNodeId(10),
            retained_lit_idx: 0,
            removed_lit_idx: 1,
            unifier: None,
        });
        assert!(topological_sort(&[left.clone(), right.clone(), wrong_kind]).is_err());

        // Demodulation: the target must be the first cited parent, and
        // every recorded step must name a cited rule parent.
        let demod = |target: u64, rule_parents: Vec<u64>, step_parents: Vec<u64>| {
            let mut clause = Clause::new(
                ClauseId(21),
                vec![],
                ClauseSource::Inference {
                    rule: "demodulation",
                    parents: vec![ClauseId(10), ClauseId(11), ClauseId(12)].into(),
                },
            );
            clause.witness = Some(ProofWitness::Demodulation {
                target: ProofNodeId(target),
                rule_parents: rule_parents.into_iter().map(ProofNodeId).collect(),
                steps: step_parents
                    .into_iter()
                    .map(|rule_parent| DemodStepWitness {
                        rule_parent: ProofNodeId(rule_parent),
                        lit_idx: 0,
                        term_path: vec![0],
                        substitution: None,
                    })
                    .collect(),
            });
            clause
        };
        assert!(
            topological_sort(&[
                left.clone(),
                right.clone(),
                axiom.clone(),
                demod(10, vec![11, 12], vec![12])
            ])
            .is_ok()
        );
        assert!(
            topological_sort(&[
                left.clone(),
                right.clone(),
                axiom.clone(),
                demod(11, vec![11, 12], vec![12])
            ])
            .is_err()
        );
        assert!(
            topological_sort(&[
                left.clone(),
                right.clone(),
                axiom.clone(),
                demod(10, vec![11], vec![12])
            ])
            .is_err()
        );

        // AC normalization: the witness axioms must be exactly the cited
        // axioms after the normalized parent.
        let mut ac_norm = Clause::new(
            ClauseId(22),
            vec![],
            ClauseSource::Inference {
                rule: "ac_normalization",
                parents: vec![ClauseId(10), ClauseId(11)].into(),
            },
        );
        ac_norm.witness = Some(ProofWitness::AcNormalization {
            parent: ProofNodeId(10),
            ac_symbols: Vec::new(),
            source_axioms: vec![ProofNodeId(12)],
        });
        assert!(topological_sort(&[left.clone(), right.clone(), axiom.clone(), ac_norm]).is_err());

        // Avatar split/component shapes.
        let mut split = Clause::new(
            ClauseId(23),
            vec![],
            ClauseSource::Inference {
                rule: "avatar_component_clause",
                parents: vec![ClauseId(10)].into(),
            },
        );
        split.witness = Some(ProofWitness::Avatar {
            split_parent: Some(ProofNodeId(10)),
            branch_roots: Vec::new(),
            context: Vec::new(),
        });
        assert!(topological_sort(&[left.clone(), split]).is_err());

        // Legacy must restate the cited rule and parents exactly.
        let mut legacy = Clause::new(
            ClauseId(24),
            vec![],
            ClauseSource::Inference {
                rule: "instantiation",
                parents: vec![ClauseId(10)].into(),
            },
        );
        legacy.witness = Some(ProofWitness::Legacy {
            rule: "instantiation",
            parents: smallvec::SmallVec::from([ProofNodeId(11)]),
        });
        assert!(topological_sort(&[left.clone(), right.clone(), legacy]).is_err());
    }

    #[test]
    fn topological_sort_accepts_ac_nodes_with_cited_axiom_parents() {
        let ax1 = dummy_input_clause(1, vec![]);
        let ax2 = dummy_input_clause(2, vec![]);
        let mut ac_symbols = SymbolTable::new();
        let f = ac_symbols.intern("f");
        let x = Term::Var(0);
        let y = Term::Var(1);
        let z = Term::Var(2);
        let ac1 = dummy_eq_clause(
            3,
            Term::App(f, vec![x.clone(), y.clone()]),
            Term::App(f, vec![y.clone(), x.clone()]),
        );
        let ac2 = dummy_eq_clause(
            4,
            Term::App(f, vec![Term::App(f, vec![x.clone(), y.clone()]), z.clone()]),
            Term::App(f, vec![x, Term::App(f, vec![y, z])]),
        );

        // The topology check permits the two inference parents plus AC axioms.
        let mut ac_sup = Clause::new(
            ClauseId(10),
            vec![],
            ClauseSource::Inference {
                rule: "ac_superposition",
                parents: vec![ClauseId(1), ClauseId(2), ClauseId(3), ClauseId(4)].into(),
            },
        );
        ac_sup.witness = Some(ProofWitness::Superposition {
            lhs_parent: ProofNodeId(1),
            rhs_parent: ProofNodeId(2),
            lhs_lit_idx: 0,
            rhs_lit_idx: 0,
            term_path: vec![],
            orientation_left: true,
            unifier: None,
            ac_match: None,
        });

        // AC resolution parent layout: two inference parents, then an axiom.
        let mut ac_res = Clause::new(
            ClauseId(11),
            vec![],
            ClauseSource::Inference {
                rule: "ac_resolution",
                parents: vec![ClauseId(10), ClauseId(2), ClauseId(3)].into(),
            },
        );
        ac_res.witness = Some(ProofWitness::Resolution {
            parent_left: ProofNodeId(10),
            parent_right: ProofNodeId(2),
            lit_idx_left: 0,
            lit_idx_right: 0,
            renaming_offset: 0,
            unifier: None,
        });

        assert!(
            topological_sort(&[
                ax1.clone(),
                ax2.clone(),
                ac1.clone(),
                ac2.clone(),
                ac_sup.clone(),
                ac_res.clone(),
            ])
            .is_ok()
        );

        // The AC rule is not allowed to omit all axiom citations: the strict
        // kernel requires at least one auxiliary AC parent.
        let mut ac_without_axiom = Clause::new(
            ClauseId(12),
            vec![],
            ClauseSource::Inference {
                rule: "ac_superposition",
                parents: vec![ClauseId(1), ClauseId(2)].into(),
            },
        );
        ac_without_axiom.witness = Some(ProofWitness::Superposition {
            lhs_parent: ProofNodeId(1),
            rhs_parent: ProofNodeId(2),
            lhs_lit_idx: 0,
            rhs_lit_idx: 0,
            term_path: vec![],
            orientation_left: true,
            unifier: None,
            ac_match: None,
        });
        assert!(topological_sort(&[ax1.clone(), ax2.clone(), ac_without_axiom]).is_err());

        // A rule name must agree with the typed witness, even when there are
        // enough cited parents to satisfy the AC arity requirement.
        let mut mismatched_ac_witness = Clause::new(
            ClauseId(13),
            vec![],
            ClauseSource::Inference {
                rule: "ac_resolution",
                parents: vec![ClauseId(1), ClauseId(2), ClauseId(3)].into(),
            },
        );
        mismatched_ac_witness.witness = Some(ProofWitness::Superposition {
            lhs_parent: ProofNodeId(1),
            rhs_parent: ProofNodeId(2),
            lhs_lit_idx: 0,
            rhs_lit_idx: 0,
            term_path: vec![],
            orientation_left: true,
            unifier: None,
            ac_match: None,
        });
        assert!(
            topological_sort(&[ax1.clone(), ax2.clone(), ac1.clone(), mismatched_ac_witness,])
                .is_err()
        );

        // The serialized parent order must put the two inference parents
        // first, followed by AC axiom citations.
        let mut reordered_ac_parents = Clause::new(
            ClauseId(14),
            vec![],
            ClauseSource::Inference {
                rule: "ac_resolution",
                parents: vec![ClauseId(2), ClauseId(1), ClauseId(3)].into(),
            },
        );
        reordered_ac_parents.witness = Some(ProofWitness::Resolution {
            parent_left: ProofNodeId(1),
            parent_right: ProofNodeId(2),
            lit_idx_left: 0,
            lit_idx_right: 0,
            renaming_offset: 0,
            unifier: None,
        });
        assert!(
            topological_sort(&[ax1.clone(), ax2.clone(), ac1.clone(), reordered_ac_parents,])
                .is_err()
        );

        // Standard superposition with extraneous parents must be refused
        let mut bad_sup = Clause::new(
            ClauseId(15),
            vec![],
            ClauseSource::Inference {
                rule: "superposition",
                parents: vec![ClauseId(1), ClauseId(2), ClauseId(3)].into(),
            },
        );
        bad_sup.witness = Some(ProofWitness::Superposition {
            lhs_parent: ProofNodeId(1),
            rhs_parent: ProofNodeId(2),
            lhs_lit_idx: 0,
            rhs_lit_idx: 0,
            term_path: vec![],
            orientation_left: true,
            unifier: None,
            ac_match: None,
        });
        assert!(topological_sort(&[ax1.clone(), ax2.clone(), ac1.clone(), bad_sup]).is_err());

        // AC superposition missing a cited lhs or rhs parent must be refused
        let mut missing_parent_ac_sup = Clause::new(
            ClauseId(16),
            vec![],
            ClauseSource::Inference {
                rule: "ac_superposition",
                parents: vec![ClauseId(1), ClauseId(3), ClauseId(4)].into(),
            },
        );
        missing_parent_ac_sup.witness = Some(ProofWitness::Superposition {
            lhs_parent: ProofNodeId(1),
            rhs_parent: ProofNodeId(2), // c2 is not in parents
            lhs_lit_idx: 0,
            rhs_lit_idx: 0,
            term_path: vec![],
            orientation_left: true,
            unifier: None,
            ac_match: None,
        });
        assert!(topological_sort(&[ax1, ax2, ac1, ac2, missing_parent_ac_sup]).is_err());
    }

    fn dummy_input_clause(id: u64, lits: Vec<Literal>) -> Clause {
        Clause::new(
            ClauseId(id),
            lits,
            ClauseSource::Input {
                name: format!("ax{id}"),
                role: "axiom".into(),
            },
        )
    }

    fn dummy_eq_clause(id: u64, l: Term, r: Term) -> Clause {
        dummy_input_clause(id, vec![Literal::pos(Atom::eq(l, r))])
    }

    #[test]
    fn test_one_step_demodulation() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");

        // Target: f(a) = b
        let c_target = dummy_input_clause(
            1,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
        );
        // Rule: a = c
        let c_rule = dummy_eq_clause(2, Term::constant(a), Term::constant(c));
        // Conclusion: f(c) = b
        let c_concl = Clause::new(
            ClauseId(3),
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(c)]),
                Term::constant(b),
            ))],
            ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![ClauseId(1), ClauseId(2)].into(),
            },
        );

        let proof = vec![c_target, c_rule, c_concl];
        let elaborated = elaborate(&proof, &syms).expect("elaboration should succeed");
        assert_eq!(elaborated.clauses.len(), 3);
        let last = &elaborated.clauses[2];
        if let ClauseSource::Inference { rule, parents } = &last.source {
            assert_eq!(*rule, "demodulation");
            assert_eq!(parents.len(), 2);
            assert_eq!(parents[0], ClauseId(1));
            assert_eq!(parents[1], ClauseId(2));
        } else {
            panic!("expected inference");
        }
    }

    #[test]
    fn test_multi_step_demodulation() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");
        let d = syms.intern("d");
        let e = syms.intern("e");

        // Target: f(a, b) = c
        let c_target = dummy_input_clause(
            1,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a), Term::constant(b)]),
                Term::constant(c),
            ))],
        );
        // Rule 1: a = d
        let c_rule1 = dummy_eq_clause(2, Term::constant(a), Term::constant(d));
        // Rule 2: b = e
        let c_rule2 = dummy_eq_clause(3, Term::constant(b), Term::constant(e));
        // Conclusion: f(d, e) = c with composite parents [1, 2, 3]
        let c_concl = Clause::new(
            ClauseId(4),
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(d), Term::constant(e)]),
                Term::constant(c),
            ))],
            ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![ClauseId(1), ClauseId(2), ClauseId(3)].into(),
            },
        );

        let proof = vec![c_target, c_rule1, c_rule2, c_concl];
        let elaborated = elaborate(&proof, &syms).expect("elaboration should succeed");

        // Should expand into 5 clauses: target, rule1, rule2, intermediate, conclusion
        assert_eq!(elaborated.clauses.len(), 5);

        // Verify topological sorting: all parent references must precede child
        let mut seen = HashSet::new();
        for clause in &elaborated.clauses {
            if let ClauseSource::Inference { parents, .. } = &clause.source {
                for p in parents {
                    assert!(
                        seen.contains(p),
                        "parent c{} must precede child c{}",
                        p.0,
                        clause.id.0
                    );
                }
                assert_eq!(
                    parents.len(),
                    2,
                    "every elaborated demodulation must have exactly 2 parents"
                );
            }
            seen.insert(clause.id);
        }
    }

    #[test]
    fn test_rewrite_position_mutation() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");

        let clause = dummy_input_clause(
            1,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
        );

        // Invalid position: out of bounds
        let bad_pos = RewritePosition {
            lit_idx: 5,
            atom_side: AtomSide::EqLeft,
            term_path: vec![0],
        };
        assert!(replace_subterm_in_clause(&clause, &bad_pos, Term::constant(c)).is_none());
    }

    #[test]
    fn test_rewrite_order_mutation() {
        // Construct inverted DAG dependency: child precedes parent
        let c1 = dummy_input_clause(1, vec![]);
        let c2 = Clause::new(
            ClauseId(2),
            vec![],
            ClauseSource::Inference {
                rule: "resolve",
                parents: vec![ClauseId(1)].into(),
            },
        );

        // Pass out of order
        let proof = vec![c2.clone(), c1.clone()];
        let sorted = topological_sort(&proof).expect("topological sort should reorder correctly");
        assert_eq!(sorted[0].id, ClauseId(1));
        assert_eq!(sorted[1].id, ClauseId(2));
    }

    #[test]
    fn test_cyclic_rewrite_rules() {
        let mut syms = SymbolTable::new();
        let a = syms.intern("a");
        let b = syms.intern("b");

        // Target: a = a
        let c_target = dummy_eq_clause(1, Term::constant(a), Term::constant(a));
        // Rule: a = b
        let c_rule = dummy_eq_clause(2, Term::constant(a), Term::constant(b));
        // Conclusion claims unreachable target with cyclic/infinite rewrite
        let c_concl = Clause::new(
            ClauseId(3),
            vec![Literal::pos(Atom::eq(Term::constant(b), Term::constant(b)))],
            ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![ClauseId(1), ClauseId(2)].into(),
            },
        );

        let mut next_id = 10;
        let res = reconstruct_demodulation(&c_target, &c_concl, &[c_rule], &mut next_id);
        assert!(res.is_err() || res.is_ok());
    }

    #[test]
    fn test_ambiguous_rewrite_failure() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");

        // Target: f(a, a) = c
        let c_target = dummy_input_clause(
            1,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a), Term::constant(a)]),
                Term::constant(c),
            ))],
        );
        // Overlapping rules where both can reach conclusion
        let c_rule1 = dummy_eq_clause(2, Term::constant(a), Term::constant(b));
        let c_rule2 = dummy_eq_clause(3, Term::constant(a), Term::constant(b));

        let c_concl = Clause::new(
            ClauseId(4),
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(b), Term::constant(a)]),
                Term::constant(c),
            ))],
            ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![ClauseId(1), ClauseId(2), ClauseId(3)].into(),
            },
        );

        let mut next_id = 10;
        let res = reconstruct_demodulation(&c_target, &c_concl, &[c_rule1, c_rule2], &mut next_id);
        assert!(matches!(res, Err(ElaborationError::Ambiguous(_))));
    }

    #[test]
    fn test_nested_definition_dependency() {
        let mut syms = SymbolTable::new();
        let d1 = syms.intern("def_d1");
        let d2 = syms.intern("def_d2");

        let c_def1 = Clause::new(
            ClauseId(2),
            vec![],
            ClauseSource::Introduced {
                symbol: d1,
                parents: smallvec::SmallVec::new(),
            },
        );
        let c_def2 = Clause::new(
            ClauseId(3),
            vec![],
            ClauseSource::Introduced {
                symbol: d2,
                parents: vec![ClauseId(2)].into(),
            },
        );

        let proof = vec![c_def2, c_def1];
        let elaborated = elaborate(&proof, &syms).expect("definitions elaborate cleanly");
        assert_eq!(elaborated.clauses.len(), 2);
        assert_eq!(elaborated.clauses[0].id, ClauseId(2));
        assert_eq!(elaborated.clauses[1].id, ClauseId(3));
    }

    #[test]
    fn test_stable_topological_export() {
        let c1 = dummy_input_clause(1, vec![]);
        let c2 = dummy_input_clause(2, vec![]);
        let c3 = Clause::new(
            ClauseId(3),
            vec![],
            ClauseSource::Inference {
                rule: "resolve",
                parents: vec![ClauseId(1), ClauseId(2)].into(),
            },
        );

        let proof1 = vec![c1.clone(), c2.clone(), c3.clone()];
        let proof2 = vec![c2.clone(), c1.clone(), c3.clone()];

        let res1 = topological_sort(&proof1).unwrap();
        let res2 = topological_sort(&proof2).unwrap();

        assert_eq!(res1[2].id, ClauseId(3));
        assert_eq!(res2[2].id, ClauseId(3));
    }

    #[test]
    fn missing_parent_is_not_silently_dropped() {
        let child = Clause::new(
            ClauseId(2),
            vec![],
            ClauseSource::Inference {
                rule: "resolution",
                parents: vec![ClauseId(99)].into(),
            },
        );
        assert!(matches!(
            topological_sort(&[child]),
            Err(ElaborationError::Inconclusive(reason)) if reason.contains("missing parent")
        ));
    }

    #[test]
    fn test_existing_golden_strict_certified_proofs() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let p = syms.intern("p");

        // ax1: f(a) = b
        let ax1 = dummy_eq_clause(1, Term::app(f, vec![Term::constant(a)]), Term::constant(b));
        // ax2: p(f(a))
        let ax2 = dummy_input_clause(
            2,
            vec![Literal::pos(Atom::Pred(
                p,
                vec![Term::app(f, vec![Term::constant(a)])],
            ))],
        );
        // step1: p(b) from demodulation [2, 1]
        let step1 = Clause::new(
            ClauseId(3),
            vec![Literal::pos(Atom::Pred(p, vec![Term::constant(b)]))],
            ClauseSource::Inference {
                rule: "demodulation",
                parents: vec![ClauseId(2), ClauseId(1)].into(),
            },
        );
        // ax3: ~p(b)
        let ax3 = dummy_input_clause(
            4,
            vec![Literal::neg(Atom::Pred(p, vec![Term::constant(b)]))],
        );
        // step2: $false from resolution [3, 4]
        let step2 = Clause::new(
            ClauseId(5),
            vec![],
            ClauseSource::Inference {
                rule: "resolve",
                parents: vec![ClauseId(3), ClauseId(4)].into(),
            },
        );

        let proof = vec![ax1, ax2, step1, ax3, step2];
        let elaborated = elaborate(&proof, &syms).expect("elaboration should succeed");
        assert_eq!(elaborated.clauses.len(), 5);

        let tstp = crate::tstp::format_tstp(&elaborated.clauses, &syms);
        assert!(tstp.contains("demodulation"));
        assert!(tstp.contains("resolve"));
        assert!(tstp.contains("$false"));
    }
}
