//! Proof-producing search for TPTP's `is_a_theorem` condensed-detachment
//! encoding.
//!
//! The relevant input clauses are theorem units `p(F)`, detachment rules
//! (such as `~p(X) | p(Y) | ~p(implies(X,Y))` or `~p(or(not(X),Y)) | ~p(X) | p(Y)`),
//! and goal units `~p(T)`. Detachment is replayed as two ordinary binary
//! resolution inferences against the actual three-literal rule clause.
//! The resulting theorem units are retained and may be reused as either premise
//! of later detachments. Thus every successful result is an ordinary first-
//! order resolution DAG rooted in the input clauses.
//!
//! This is a goal-directed, weight-guided given-clause search with forward
//! subsumption. Formula size, fact count, inference count, and wall time are
//! capped; failure falls through to the regular schedule.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};
use std::time::{Duration, Instant};

use crate::{HashMap, HashSet, SearchResult};

use mrs_calculus::resolution::{resolve, resolve_selected};
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen, Literal};
use mrs_core::formula::Atom;
use mrs_core::symbol::{SymbolId, SymbolTable};
use mrs_core::term::{Term, VarId};
use mrs_proof::tstp::format_tstp;

pub const MAX_FACTS: usize = 20_000;
pub const MAX_INFERENCES: u64 = 500_000;

/// Why a pre-pass attempt ended without a refutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopReason {
    #[default]
    NotRun,
    /// A refutation was derived and rendered.
    Refutation,
    /// No budget, or the input does not carry the detachment rule clause.
    NoFragment,
    /// Rule clause present but no theorem facts and/or no goal units.
    NoGoals,
    /// The wall budget expired mid-closure.
    Deadline,
    /// The inference-count bound was reached.
    MaxInferences,
    /// The theorem-fact count bound was reached.
    MaxFacts,
    /// The closure ran to exhaustion: no more detachments were derivable.
    FactsExhausted,
    /// A refutation was derived but its TSTP rendering came out empty.
    EmptyTstp,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRun => "not_run",
            Self::Refutation => "refutation",
            Self::NoFragment => "no_fragment",
            Self::NoGoals => "no_goals",
            Self::Deadline => "deadline",
            Self::MaxInferences => "max_inferences",
            Self::MaxFacts => "max_facts",
            Self::FactsExhausted => "facts_exhausted",
            Self::EmptyTstp => "empty_tstp",
        }
    }
}

/// What the pre-pass actually did on one problem.
#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    /// The detachment rule clause was found in the input.
    pub shape_matched: bool,
    pub stop_reason: StopReason,
    pub facts: usize,
    pub inferences: u64,
    pub elapsed_ms: u64,
    pub budget_ms: u64,
}

impl Telemetry {
    fn stop(&mut self, reason: StopReason) {
        self.stop_reason = reason;
    }
}

/// The closure bounds.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_facts: usize,
    pub max_inferences: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_facts: MAX_FACTS,
            max_inferences: MAX_INFERENCES,
        }
    }
}

fn collect_subterms(term: &Term, output: &mut HashSet<Term>) {
    if !output.insert(term.clone()) {
        return;
    }
    if let Term::App(_, args) = term {
        for arg in args {
            collect_subterms(arg, output);
        }
    }
}

fn theorem_literal(clause: &Clause) -> Option<(&Literal, SymbolId, &Term)> {
    if clause.literals.len() != 1 {
        return None;
    }
    let lit = &clause.literals[0];
    let Atom::Pred(predicate, args) = &lit.atom else {
        return None;
    };
    let [formula] = args.as_slice() else {
        return None;
    };
    Some((lit, *predicate, formula))
}

fn term_nodes(term: &Term) -> usize {
    match term {
        Term::Var(_) => 1,
        Term::App(_, args) => 1 + args.iter().map(term_nodes).sum::<usize>(),
    }
}

fn max_var_term(term: &Term) -> VarId {
    match term {
        Term::Var(v) => *v + 1,
        Term::App(_, args) => args.iter().map(max_var_term).max().unwrap_or(0),
    }
}

fn rename_term(term: &Term, offset: VarId) -> Term {
    if offset == 0 {
        return term.clone();
    }
    match term {
        Term::Var(v) => Term::Var(v + offset),
        Term::App(f, args) => Term::App(*f, args.iter().map(|a| rename_term(a, offset)).collect()),
    }
}

fn canonical_term(term: &Term, vars: &mut HashMap<u32, usize>, out: &mut String) {
    match term {
        Term::Var(var) => {
            let next = vars.len();
            let canonical = *vars.entry(*var).or_insert(next);
            out.push('v');
            out.push_str(&canonical.to_string());
            out.push(';');
        }
        Term::App(symbol, args) => {
            out.push('f');
            out.push_str(&symbol.index().to_string());
            out.push('/');
            out.push_str(&args.len().to_string());
            out.push('(');
            for arg in args {
                canonical_term(arg, vars, out);
            }
            out.push(')');
        }
    }
}

fn fact_key(clause: &Clause) -> Option<String> {
    let (literal, predicate, formula) = theorem_literal(clause)?;
    let mut key = format!("{}:{}:", predicate.index(), literal.positive);
    canonical_term(formula, &mut HashMap::default(), &mut key);
    Some(key)
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct DetachmentShape {
    rule_index: usize,
    implication_literal: usize,
    antecedent_literal: usize,
    conclusion_literal: usize,
    implication_predicate: SymbolId,
    antecedent_predicate: SymbolId,
    conclusion_predicate: SymbolId,
    implication_functor: SymbolId,
    /// When true, implication is encoded as `or(not(A), B)`.
    is_negated_disjunction: bool,
    /// When true, antecedent is the second operand of the binary connective.
    flipped_operands: bool,
}

fn find_detachment_rules(clauses: &[Clause]) -> Vec<DetachmentShape> {
    let mut rules = Vec::new();
    for (rule_index, clause) in clauses.iter().enumerate() {
        if clause.literals.len() != 3 {
            continue;
        }
        let pos_lits: Vec<(usize, &Literal)> = clause
            .literals
            .iter()
            .enumerate()
            .filter(|(_, lit)| lit.positive)
            .collect();
        let neg_lits: Vec<(usize, &Literal)> = clause
            .literals
            .iter()
            .enumerate()
            .filter(|(_, lit)| !lit.positive)
            .collect();
        if pos_lits.len() != 1 || neg_lits.len() != 2 {
            continue;
        }
        let (pos_idx, pos_lit) = pos_lits[0];
        let Atom::Pred(pos_pred, pos_args) = &pos_lit.atom else {
            continue;
        };
        if pos_args.len() != 1 {
            continue;
        }
        let conseq_term = &pos_args[0];

        let (n0_idx, n0_lit) = neg_lits[0];
        let (n1_idx, n1_lit) = neg_lits[1];
        let (Atom::Pred(p0, a0), Atom::Pred(p1, a1)) = (&n0_lit.atom, &n1_lit.atom) else {
            continue;
        };
        if a0.len() != 1 || a1.len() != 1 {
            continue;
        }

        // Try candidate 1: n0 is implication, n1 is antecedent
        if let Some(shape) = check_implication_match(
            rule_index,
            n0_idx,
            n1_idx,
            pos_idx,
            *p0,
            *p1,
            *pos_pred,
            &a0[0],
            &a1[0],
            conseq_term,
        ) {
            rules.push(shape);
            continue;
        }

        // Try candidate 2: n1 is implication, n0 is antecedent
        if let Some(shape) = check_implication_match(
            rule_index,
            n1_idx,
            n0_idx,
            pos_idx,
            *p1,
            *p0,
            *pos_pred,
            &a1[0],
            &a0[0],
            conseq_term,
        ) {
            rules.push(shape);
            continue;
        }
    }
    rules
}

#[allow(clippy::too_many_arguments)]
fn check_implication_match(
    rule_index: usize,
    imp_lit_idx: usize,
    ant_lit_idx: usize,
    conseq_lit_idx: usize,
    imp_pred: SymbolId,
    ant_pred: SymbolId,
    conseq_pred: SymbolId,
    imp_term: &Term,
    ant_term: &Term,
    conseq_term: &Term,
) -> Option<DetachmentShape> {
    let Term::App(functor, args) = imp_term else {
        return None;
    };
    if args.len() != 2 {
        return None;
    }

    // Direct: [ant, conseq]
    if &args[0] == ant_term && &args[1] == conseq_term {
        return Some(DetachmentShape {
            rule_index,
            implication_literal: imp_lit_idx,
            antecedent_literal: ant_lit_idx,
            conclusion_literal: conseq_lit_idx,
            implication_predicate: imp_pred,
            antecedent_predicate: ant_pred,
            conclusion_predicate: conseq_pred,
            implication_functor: *functor,
            is_negated_disjunction: false,
            flipped_operands: false,
        });
    }

    // Direct flipped: [conseq, ant]
    if &args[1] == ant_term && &args[0] == conseq_term {
        return Some(DetachmentShape {
            rule_index,
            implication_literal: imp_lit_idx,
            antecedent_literal: ant_lit_idx,
            conclusion_literal: conseq_lit_idx,
            implication_predicate: imp_pred,
            antecedent_predicate: ant_pred,
            conclusion_predicate: conseq_pred,
            implication_functor: *functor,
            is_negated_disjunction: false,
            flipped_operands: true,
        });
    }

    // Negated disjunction: [not(ant), conseq]
    if let Term::App(_, not_args) = &args[0]
        && not_args.len() == 1
        && &not_args[0] == ant_term
        && &args[1] == conseq_term
    {
        return Some(DetachmentShape {
            rule_index,
            implication_literal: imp_lit_idx,
            antecedent_literal: ant_lit_idx,
            conclusion_literal: conseq_lit_idx,
            implication_predicate: imp_pred,
            antecedent_predicate: ant_pred,
            conclusion_predicate: conseq_pred,
            implication_functor: *functor,
            is_negated_disjunction: true,
            flipped_operands: false,
        });
    }

    // Negated disjunction flipped: [conseq, not(ant)]
    if let Term::App(_, not_args) = &args[1]
        && not_args.len() == 1
        && &not_args[0] == ant_term
        && &args[0] == conseq_term
    {
        return Some(DetachmentShape {
            rule_index,
            implication_literal: imp_lit_idx,
            antecedent_literal: ant_lit_idx,
            conclusion_literal: conseq_lit_idx,
            implication_predicate: imp_pred,
            antecedent_predicate: ant_pred,
            conclusion_predicate: conseq_pred,
            implication_functor: *functor,
            is_negated_disjunction: true,
            flipped_operands: true,
        });
    }

    None
}

fn extract_implication<'a>(
    term: &'a Term,
    shape: &DetachmentShape,
) -> Option<(&'a Term, &'a Term)> {
    let Term::App(f, args) = term else {
        return None;
    };
    if *f != shape.implication_functor || args.len() != 2 {
        return None;
    }
    if shape.is_negated_disjunction {
        if shape.flipped_operands {
            let Term::App(_, not_args) = &args[1] else {
                return None;
            };
            if not_args.len() != 1 {
                return None;
            }
            Some((&not_args[0], &args[0]))
        } else {
            let Term::App(_, not_args) = &args[0] else {
                return None;
            };
            if not_args.len() != 1 {
                return None;
            }
            Some((&not_args[0], &args[1]))
        }
    } else if shape.flipped_operands {
        Some((&args[1], &args[0]))
    } else {
        Some((&args[0], &args[1]))
    }
}

#[derive(Clone, Copy, Debug)]
struct ActiveSubsumeEntry {
    index: usize,
    weight: usize,
}

#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
struct InclusionShape {
    rule_index: usize,
    sub_predicate: SymbolId,
    super_predicate: SymbolId,
    sub_literal: usize,
}

fn find_inclusion_rules(clauses: &[Clause], target_super: SymbolId) -> Vec<InclusionShape> {
    let mut inclusions = Vec::new();
    for (idx, clause) in clauses.iter().enumerate() {
        if clause.literals.len() != 2 {
            continue;
        }
        let pos_lits: Vec<(usize, &Literal)> = clause
            .literals
            .iter()
            .enumerate()
            .filter(|(_, lit)| lit.positive)
            .collect();
        let neg_lits: Vec<(usize, &Literal)> = clause
            .literals
            .iter()
            .enumerate()
            .filter(|(_, lit)| !lit.positive)
            .collect();
        if pos_lits.len() != 1 || neg_lits.len() != 1 {
            continue;
        }
        let (_pos_idx, pos_lit) = pos_lits[0];
        let (neg_idx, neg_lit) = neg_lits[0];
        let (Atom::Pred(pos_pred, pos_args), Atom::Pred(neg_pred, neg_args)) =
            (&pos_lit.atom, &neg_lit.atom)
        else {
            continue;
        };
        if *pos_pred == target_super
            && pos_args.len() == 1
            && neg_args.len() == 1
            && pos_args[0] == neg_args[0]
            && matches!(&pos_args[0], Term::Var(_))
        {
            inclusions.push(InclusionShape {
                rule_index: idx,
                sub_predicate: *neg_pred,
                super_predicate: *pos_pred,
                sub_literal: neg_idx,
            });
        }
    }
    inclusions
}

fn collect_proof_dag(root: &Clause, by_id: &HashMap<ClauseId, Clause>) -> Option<Vec<Clause>> {
    let mut result = Vec::new();
    let mut visited = HashSet::default();
    let mut visiting = HashSet::default();

    fn dfs(
        id: ClauseId,
        by_id: &HashMap<ClauseId, Clause>,
        visited: &mut HashSet<ClauseId>,
        visiting: &mut HashSet<ClauseId>,
        result: &mut Vec<Clause>,
    ) -> Option<()> {
        if visited.contains(&id) {
            return Some(());
        }
        if !visiting.insert(id) {
            return None;
        }
        let clause = by_id.get(&id)?;
        if let mrs_core::clause::ClauseSource::Inference { parents, .. } = &clause.source {
            for &p in parents {
                dfs(p, by_id, visited, visiting, result)?;
            }
        }
        visiting.remove(&id);
        visited.insert(id);
        result.push(clause.clone());
        Some(())
    }

    dfs(root.id, by_id, &mut visited, &mut visiting, &mut result)?;
    Some(result)
}

struct QueuedFact {
    clause: Clause,
    formula: Term,
    weight: usize,
    age: usize,
    predicate: SymbolId,
}

#[derive(Eq, PartialEq)]
struct WeightOrder {
    weight: usize,
    age: usize,
    index: usize,
}

impl Ord for WeightOrder {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .weight
            .cmp(&self.weight)
            .then_with(|| other.age.cmp(&self.age))
    }
}

impl PartialOrd for WeightOrder {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Attempts a bounded, proof-producing condensed-detachment closure.
pub fn try_refutation(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: Duration,
    limits: Limits,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    let started = Instant::now();
    telemetry.budget_ms = budget.as_millis() as u64;
    let finish = |telemetry: &mut Telemetry| {
        telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
    };
    if budget.is_zero() {
        finish(telemetry);
        telemetry.stop(StopReason::NoFragment);
        return None;
    }
    let deadline = Instant::now().checked_add(budget)?;

    let detachment_rules = find_detachment_rules(clauses);
    if detachment_rules.is_empty() {
        finish(telemetry);
        telemetry.stop(StopReason::NoFragment);
        return None;
    }
    telemetry.shape_matched = true;
    let shape = detachment_rules[0];
    let rule = &clauses[shape.rule_index];

    let mut by_id: HashMap<ClauseId, Clause> = provenance
        .iter()
        .chain(clauses)
        .map(|c| (c.id, c.clone()))
        .collect();

    let inclusion_rules = find_inclusion_rules(clauses, shape.conclusion_predicate);

    let mut goal_units = Vec::new();
    let mut target_subterms = HashSet::default();
    let mut max_goal_nodes = 0;
    for (idx, clause) in clauses.iter().enumerate() {
        if idx == shape.rule_index {
            continue;
        }
        if let Some((lit, p, formula)) = theorem_literal(clause)
            && !lit.positive
            && p == shape.conclusion_predicate
        {
            max_goal_nodes = max_goal_nodes.max(term_nodes(formula));
            collect_subterms(formula, &mut target_subterms);
            goal_units.push(clause.clone());
        }
    }

    let mut initial_facts = Vec::new();
    for (idx, clause) in clauses.iter().enumerate() {
        if idx == shape.rule_index {
            continue;
        }
        if let Some((lit, p, _)) = theorem_literal(clause) {
            if lit.positive
                && (p == shape.conclusion_predicate
                    || p == shape.antecedent_predicate
                    || p == shape.implication_predicate)
            {
                initial_facts.push(clause.clone());
            }
            if lit.positive {
                // Check if an inclusion rule applies
                for inc in &inclusion_rules {
                    if p == inc.sub_predicate {
                        let lifted_list = resolve_selected(
                            &clauses[inc.rule_index],
                            clause,
                            id_gen,
                            Some(&[inc.sub_literal]),
                            Some(&[0]),
                            &HashSet::default(),
                        );
                        for lifted in lifted_list {
                            by_id.insert(lifted.id, lifted.clone());
                            initial_facts.push(lifted);
                        }
                    }
                }
            }
        }
    }

    if initial_facts.is_empty() || goal_units.is_empty() {
        finish(telemetry);
        telemetry.stop(StopReason::NoGoals);
        return None;
    }

    if limits.max_facts == 0 {
        finish(telemetry);
        telemetry.stop(StopReason::MaxFacts);
        return None;
    }

    let mut max_axiom_nodes = 0;
    for fact in &initial_facts {
        if let Some((_, _, formula)) = theorem_literal(fact) {
            max_axiom_nodes = max_axiom_nodes.max(term_nodes(formula));
        }
    }
    let max_formula_nodes = std::env::var("MRS_CD_MAX_WEIGHT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or_else(|| {
            max_axiom_nodes
                .max(max_goal_nodes)
                .saturating_add(18)
                .max(36)
        });

    let mut all_facts: Vec<QueuedFact> = Vec::new();
    let mut passive_weight: BinaryHeap<WeightOrder> = BinaryHeap::new();
    let mut passive_age: VecDeque<usize> = VecDeque::new();
    let mut seen: HashSet<String> = HashSet::default();
    let mut fact_counter = 0;
    let mut inferences = 0;

    for fact in initial_facts {
        let Some((lit, p, formula)) = theorem_literal(&fact) else {
            continue;
        };
        if !lit.positive {
            continue;
        }
        let Some(key) = fact_key(&fact) else {
            continue;
        };
        if !seen.insert(key) {
            continue;
        }
        let weight = term_nodes(formula);
        let formula_cloned = formula.clone();
        let idx = all_facts.len();
        let queued = QueuedFact {
            clause: fact,
            formula: formula_cloned,
            weight,
            age: fact_counter,
            predicate: p,
        };
        fact_counter += 1;
        passive_weight.push(WeightOrder {
            weight,
            age: queued.age,
            index: idx,
        });
        passive_age.push_back(idx);
        all_facts.push(queued);
    }

    // Check refutations against initial facts directly
    for fact in &all_facts {
        for goal in &goal_units {
            for empty in resolve(&fact.clause, goal, id_gen) {
                inferences += 1;
                if empty.is_empty() {
                    by_id.insert(empty.id, empty.clone());
                    let proof = collect_proof_dag(&empty, &by_id)?;
                    let tstp = format_tstp(&proof, symbols);
                    telemetry.facts = all_facts.len();
                    telemetry.inferences = inferences;
                    if !tstp.is_empty() {
                        telemetry.stop(StopReason::Refutation);
                        finish(telemetry);
                        return Some(SearchResult::Refutation(empty.id, tstp));
                    }
                    finish(telemetry);
                    telemetry.stop(StopReason::EmptyTstp);
                    return None;
                }
            }
        }
    }

    let mut active_indices: Vec<usize> = Vec::new();
    let mut active_major: Vec<usize> = Vec::new();
    let mut active_subsume_by_sym: HashMap<SymbolId, Vec<ActiveSubsumeEntry>> = HashMap::default();
    let mut active_subsume_vars: Vec<ActiveSubsumeEntry> = Vec::new();
    let mut active_minors_by_sym: HashMap<SymbolId, Vec<usize>> = HashMap::default();
    let mut active_minors_var: Vec<usize> = Vec::new();
    let mut active_majors_by_ant_sym: HashMap<SymbolId, Vec<usize>> = HashMap::default();
    let mut active_majors_ant_var: Vec<usize> = Vec::new();
    let mut is_active: Vec<bool> = vec![false; all_facts.len()];
    let mut cut_off = false;
    let mut iteration = 0;

    while active_indices.len() < limits.max_facts {
        if Instant::now() >= deadline {
            cut_off = true;
            break;
        }

        let pick_by_age = (iteration % 5) == 0;
        iteration += 1;

        let given_idx = if pick_by_age {
            let mut chosen = None;
            while let Some(idx) = passive_age.pop_front() {
                if !is_active[idx] {
                    chosen = Some(idx);
                    break;
                }
            }
            if chosen.is_none() {
                while let Some(order) = passive_weight.pop() {
                    if !is_active[order.index] {
                        chosen = Some(order.index);
                        break;
                    }
                }
            }
            chosen
        } else {
            let mut chosen = None;
            while let Some(order) = passive_weight.pop() {
                if !is_active[order.index] {
                    chosen = Some(order.index);
                    break;
                }
            }
            if chosen.is_none() {
                while let Some(idx) = passive_age.pop_front() {
                    if !is_active[idx] {
                        chosen = Some(idx);
                        break;
                    }
                }
            }
            chosen
        };

        let Some(given_idx) = given_idx else {
            // Passive queues exhausted
            break;
        };

        is_active[given_idx] = true;
        let given = &all_facts[given_idx];

        // Check if given clause refutes any goal
        for goal in &goal_units {
            for empty in resolve(&given.clause, goal, id_gen) {
                inferences += 1;
                if empty.is_empty() {
                    by_id.insert(empty.id, empty.clone());
                    let proof = collect_proof_dag(&empty, &by_id)?;
                    let tstp = format_tstp(&proof, symbols);
                    telemetry.facts = all_facts.len();
                    telemetry.inferences = inferences;
                    if !tstp.is_empty() {
                        telemetry.stop(StopReason::Refutation);
                        finish(telemetry);
                        return Some(SearchResult::Refutation(empty.id, tstp));
                    }
                    finish(telemetry);
                    telemetry.stop(StopReason::EmptyTstp);
                    return None;
                }
            }
        }

        let given_is_implication = given.predicate == shape.implication_predicate
            && extract_implication(&given.formula, &shape).is_some();
        let given_is_antecedent = given.predicate == shape.antecedent_predicate;
        let top_sym = match &given.formula {
            Term::App(s, _) => Some(*s),
            Term::Var(_) => None,
        };

        let mut pairs = Vec::new();
        if given_is_implication && let Some(imp) = extract_implication(&given.formula, &shape) {
            if let Term::App(ant_s, _) = imp.0 {
                if let Some(minors) = active_minors_by_sym.get(ant_s) {
                    for &min_idx in minors {
                        pairs.push((given_idx, min_idx));
                    }
                }
                for &min_idx in &active_minors_var {
                    pairs.push((given_idx, min_idx));
                }
            } else {
                for &min_idx in &active_indices {
                    if all_facts[min_idx].predicate == shape.antecedent_predicate {
                        pairs.push((given_idx, min_idx));
                    }
                }
            }
            if given_is_antecedent {
                pairs.push((given_idx, given_idx));
            }
        }
        if given_is_antecedent {
            if let Some(s) = top_sym {
                if let Some(majors) = active_majors_by_ant_sym.get(&s) {
                    for &maj_idx in majors {
                        if maj_idx != given_idx {
                            pairs.push((maj_idx, given_idx));
                        }
                    }
                }
            } else {
                for &maj_idx in &active_major {
                    if maj_idx != given_idx {
                        pairs.push((maj_idx, given_idx));
                    }
                }
            }
            for &maj_idx in &active_majors_ant_var {
                if maj_idx != given_idx {
                    pairs.push((maj_idx, given_idx));
                }
            }
        }

        active_indices.push(given_idx);
        if given_is_implication {
            active_major.push(given_idx);
            if let Some(imp) = extract_implication(&given.formula, &shape) {
                if let Term::App(ant_s, _) = imp.0 {
                    active_majors_by_ant_sym
                        .entry(*ant_s)
                        .or_default()
                        .push(given_idx);
                } else {
                    active_majors_ant_var.push(given_idx);
                }
            }
        }
        if given_is_antecedent {
            if let Some(s) = top_sym {
                active_minors_by_sym.entry(s).or_default().push(given_idx);
            } else {
                active_minors_var.push(given_idx);
            }
        }
        if let Some(s) = top_sym {
            let list = active_subsume_by_sym.entry(s).or_default();
            let pos = list.partition_point(|entry| entry.weight <= given.weight);
            list.insert(
                pos,
                ActiveSubsumeEntry {
                    index: given_idx,
                    weight: given.weight,
                },
            );
        } else {
            let pos = active_subsume_vars.partition_point(|entry| entry.weight <= given.weight);
            active_subsume_vars.insert(
                pos,
                ActiveSubsumeEntry {
                    index: given_idx,
                    weight: given.weight,
                },
            );
        }

        for (maj_idx, min_idx) in pairs {
            if Instant::now() >= deadline {
                cut_off = true;
                break;
            }
            let major_clause = all_facts[maj_idx].clause.clone();
            let minor_clause = all_facts[min_idx].clause.clone();
            let imp_antecedent = {
                let Some(imp) = extract_implication(&all_facts[maj_idx].formula, &shape) else {
                    continue;
                };
                imp.0.clone()
            };

            // Fast Robinson unification filter:
            let offset = max_var_term(&all_facts[maj_idx].formula);
            let minor_renamed = rename_term(&all_facts[min_idx].formula, offset);
            if mrs_unify::unify(&imp_antecedent, &minor_renamed).is_err() {
                continue;
            }

            for open in resolve_selected(
                rule,
                &major_clause,
                id_gen,
                Some(&[shape.implication_literal]),
                Some(&[0]),
                &HashSet::default(),
            ) {
                if Instant::now() >= deadline {
                    cut_off = true;
                    break;
                }
                let Some(open_ant) = open.literals.iter().position(|l| !l.positive) else {
                    continue;
                };
                for derived in resolve_selected(
                    &open,
                    &minor_clause,
                    id_gen,
                    Some(&[open_ant]),
                    Some(&[0]),
                    &HashSet::default(),
                ) {
                    if Instant::now() >= deadline {
                        cut_off = true;
                        break;
                    }
                    inferences += 2;
                    if inferences > limits.max_inferences {
                        finish(telemetry);
                        telemetry.facts = all_facts.len();
                        telemetry.inferences = inferences;
                        telemetry.stop(StopReason::MaxInferences);
                        return None;
                    }
                    let Some((lit, p, formula)) = theorem_literal(&derived) else {
                        continue;
                    };
                    if !lit.positive || p != shape.conclusion_predicate {
                        continue;
                    }
                    let weight = term_nodes(formula);
                    if weight > max_formula_nodes {
                        continue;
                    }

                    // Duplicate check
                    let Some(key) = fact_key(&derived) else {
                        continue;
                    };
                    if !seen.insert(key) {
                        continue;
                    }

                    let formula_cloned = formula.clone();

                    // Fast forward subsumption against active facts
                    let is_subsumed = {
                        let mut sub = false;
                        for act in &active_subsume_vars {
                            if act.weight > weight {
                                break;
                            }
                            if mrs_unify::match_term(&all_facts[act.index].formula, &formula_cloned)
                                .is_ok()
                            {
                                sub = true;
                                break;
                            }
                        }
                        if !sub
                            && let Term::App(s, _) = &formula_cloned
                            && let Some(list) = active_subsume_by_sym.get(s)
                        {
                            for act in list {
                                if act.weight > weight {
                                    break;
                                }
                                if mrs_unify::match_term(
                                    &all_facts[act.index].formula,
                                    &formula_cloned,
                                )
                                .is_ok()
                                {
                                    sub = true;
                                    break;
                                }
                            }
                        }
                        sub
                    };
                    if is_subsumed {
                        continue;
                    }

                    by_id.insert(open.id, open.clone());
                    by_id.insert(derived.id, derived.clone());

                    // Check refutation immediately!
                    for goal in &goal_units {
                        for empty in resolve(&derived, goal, id_gen) {
                            inferences += 1;
                            if empty.is_empty() {
                                by_id.insert(empty.id, empty.clone());
                                let proof = collect_proof_dag(&empty, &by_id)?;
                                let tstp = format_tstp(&proof, symbols);
                                telemetry.facts = all_facts.len() + 1;
                                telemetry.inferences = inferences;
                                if !tstp.is_empty() {
                                    telemetry.stop(StopReason::Refutation);
                                    finish(telemetry);
                                    return Some(SearchResult::Refutation(empty.id, tstp));
                                }
                                finish(telemetry);
                                telemetry.stop(StopReason::EmptyTstp);
                                return None;
                            }
                        }
                    }

                    if all_facts.len() >= limits.max_facts.saturating_mul(10).max(50_000) {
                        continue;
                    }

                    let new_idx = all_facts.len();
                    let fact_item = QueuedFact {
                        clause: derived,
                        formula: formula_cloned,
                        weight,
                        age: fact_counter,
                        predicate: p,
                    };
                    fact_counter += 1;
                    passive_weight.push(WeightOrder {
                        weight,
                        age: fact_item.age,
                        index: new_idx,
                    });
                    passive_age.push_back(new_idx);
                    all_facts.push(fact_item);
                    is_active.push(false);
                }
            }
        }
    }

    finish(telemetry);
    telemetry.facts = all_facts.len();
    telemetry.inferences = inferences;
    telemetry.stop(if cut_off {
        StopReason::Deadline
    } else if active_indices.len() >= limits.max_facts {
        StopReason::MaxFacts
    } else {
        StopReason::FactsExhausted
    });
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::clause::ClauseSource;
    use mrs_core::term::Term;
    use mrs_proof_kernel::{KernelVerdict, VerificationLimits, verify_strict};
    use mrs_tptp::parse_tptp;

    fn input(id_gen: &mut ClauseIdGen, literals: Vec<Literal>, name: &str) -> Clause {
        Clause::new(
            id_gen.next(),
            literals,
            ClauseSource::Input {
                name: name.into(),
                role: "axiom".into(),
            },
        )
    }

    #[test]
    fn derives_and_reuses_theorem_facts_by_ordinary_resolution() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let implies = symbols.intern("implies");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let c = Term::constant(symbols.intern("c"));
        let mut id_gen = ClauseIdGen::new();
        let fact_ab = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![a.clone(), b.clone()])],
            ))],
            "fact_ab",
        );
        let fact_bc = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![b.clone(), c.clone()])],
            ))],
            "fact_bc",
        );
        let transitivity = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(
                    implies,
                    vec![
                        Term::app(implies, vec![Term::var(0), Term::var(1)]),
                        Term::app(
                            implies,
                            vec![
                                Term::app(implies, vec![Term::var(1), Term::var(2)]),
                                Term::app(implies, vec![Term::var(0), Term::var(2)]),
                            ],
                        ),
                    ],
                )],
            ))],
            "cn_1",
        );
        let rule = input(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(theorem, vec![Term::var(0)])),
                Literal::pos(Atom::pred(theorem, vec![Term::var(1)])),
                Literal::neg(Atom::pred(
                    theorem,
                    vec![Term::app(implies, vec![Term::var(0), Term::var(1)])],
                )),
            ],
            "condensed_detachment",
        );
        let goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![a, c])],
            ))],
            ClauseSource::Input {
                name: "goal".into(),
                role: "negated_conjecture".into(),
            },
        );
        let clauses = vec![transitivity, rule, fact_ab, fact_bc, goal];
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &symbols,
            Duration::from_secs(1),
            Limits::default(),
            &mut Telemetry::default(),
        );
        let Some(SearchResult::Refutation(_, tstp)) = result else {
            panic!("expected a condensed-detachment refutation");
        };
        assert!(tstp.contains("inference(resolution"));
        assert!(!tstp.contains("inference(condensed_detachment"));

        let problem = "cnf(cn_1,axiom,is_a_theorem(implies(implies(X,Y),implies(implies(Y,Z),implies(X,Z))))).\n\
            cnf(condensed_detachment,axiom,~is_a_theorem(X) | is_a_theorem(Y) | ~is_a_theorem(implies(X,Y))).\n\
            cnf(fact_ab,axiom,is_a_theorem(implies(a,b))).\n\
            cnf(fact_bc,axiom,is_a_theorem(implies(b,c))).\n\
            cnf(goal,negated_conjecture,~is_a_theorem(implies(a,c))).\n";
        let parsed_problem = parse_tptp(problem).expect("problem parses");
        let parsed_proof = parse_tptp(&tstp).expect("generated proof parses");
        let verdict = verify_strict(
            &parsed_problem,
            &parsed_proof,
            VerificationLimits::default(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{verdict:#?}\n{tstp}");
    }

    #[test]
    fn returns_none_for_zero_budget_and_non_fragment_inputs() {
        let mut symbols = SymbolTable::new();
        let predicate = symbols.intern("is_a_theorem");
        let atom = Clause::new(
            ClauseIdGen::new().next(),
            vec![Literal::pos(Atom::pred(
                predicate,
                vec![Term::constant(symbols.intern("a"))],
            ))],
            ClauseSource::Input {
                name: "fact".into(),
                role: "axiom".into(),
            },
        );
        let mut id_gen = ClauseIdGen::new();
        assert!(
            try_refutation(
                &[atom.clone()],
                &[],
                &mut id_gen,
                &symbols,
                Duration::ZERO,
                Limits::default(),
                &mut Telemetry::default(),
            )
            .is_none()
        );
        assert!(
            try_refutation(
                &[atom],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_millis(5),
                Limits::default(),
                &mut Telemetry::default(),
            )
            .is_none()
        );
    }

    #[test]
    fn reports_why_it_stopped_so_a_null_result_is_readable() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let implies = symbols.intern("implies");
        let mut id_gen = ClauseIdGen::new();

        let rule = input(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(theorem, vec![Term::var(0)])),
                Literal::pos(Atom::pred(theorem, vec![Term::var(1)])),
                Literal::neg(Atom::pred(
                    theorem,
                    vec![Term::app(implies, vec![Term::var(0), Term::var(1)])],
                )),
            ],
            "condensed_detachment",
        );
        let fact = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::constant(symbols.intern("a"))],
            ))],
            "fact",
        );
        let goal = input(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                theorem,
                vec![Term::constant(symbols.intern("z"))],
            ))],
            "goal",
        );

        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation(
                &[rule.clone(), fact.clone()],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits::default(),
                &mut telemetry,
            )
            .is_none()
        );
        assert!(telemetry.shape_matched, "the rule clause was present");
        assert_eq!(telemetry.stop_reason, StopReason::NoGoals);
        assert_eq!(telemetry.stop_reason.as_str(), "no_goals");
        assert_eq!(telemetry.budget_ms, 1000);

        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation(
                &[fact.clone(), goal.clone()],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits::default(),
                &mut telemetry,
            )
            .is_none()
        );
        assert!(!telemetry.shape_matched, "no detachment rule in this input");
        assert_eq!(telemetry.stop_reason, StopReason::NoFragment);

        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation(
                &[rule.clone(), fact.clone(), goal.clone()],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits::default(),
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::FactsExhausted);
        assert_eq!(telemetry.facts, 1);

        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation(
                &[rule, fact, goal],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits {
                    max_facts: 0,
                    max_inferences: u64::MAX,
                },
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::MaxFacts);
    }

    #[test]
    fn derives_and_certifies_a_goal_from_the_detachment_rule() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let implies = symbols.intern("implies");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let mut id_gen = ClauseIdGen::new();
        let fact_a = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(theorem, vec![a.clone()]))],
            "fact_a",
        );
        let fact_ab = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![a, b.clone()])],
            ))],
            "fact_ab",
        );
        let rule = input(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(theorem, vec![Term::var(0)])),
                Literal::pos(Atom::pred(theorem, vec![Term::var(1)])),
                Literal::neg(Atom::pred(
                    theorem,
                    vec![Term::app(implies, vec![Term::var(0), Term::var(1)])],
                )),
            ],
            "condensed_detachment",
        );
        let goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(theorem, vec![b]))],
            ClauseSource::Input {
                name: "goal".into(),
                role: "negated_conjecture".into(),
            },
        );
        let clauses = [fact_a, fact_ab, rule, goal];
        let problem = "cnf(fact_a,axiom,is_a_theorem(a)).\n\
            cnf(fact_ab,axiom,is_a_theorem(implies(a,b))).\n\
            cnf(condensed_detachment,axiom,~is_a_theorem(X) | is_a_theorem(Y) | ~is_a_theorem(implies(X,Y))).\n\
            cnf(goal,negated_conjecture,~is_a_theorem(b)).\n";
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &symbols,
            Duration::from_secs(1),
            Limits::default(),
            &mut Telemetry::default(),
        );
        let Some(SearchResult::Refutation(_, tstp)) = result else {
            panic!("expected detached theorem refutation");
        };
        let parsed_problem = parse_tptp(problem).expect("problem parses");
        let parsed_proof = parse_tptp(&tstp).expect("generated proof parses");
        let verdict = verify_strict(
            &parsed_problem,
            &parsed_proof,
            VerificationLimits::default(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{verdict:#?}\n{tstp}");
    }

    #[test]
    fn derives_and_certifies_disjunction_not_condensed_detachment() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let or_sym = symbols.intern("or");
        let not_sym = symbols.intern("not");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let mut id_gen = ClauseIdGen::new();
        let fact_a = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(theorem, vec![a.clone()]))],
            "fact_a",
        );
        // or(not(a), b)
        let fact_or_not_ab = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(
                    or_sym,
                    vec![Term::app(not_sym, vec![a]), b.clone()],
                )],
            ))],
            "fact_or_not_ab",
        );
        // ~is_a_theorem(or(not(X), Y)) | ~is_a_theorem(X) | is_a_theorem(Y)
        let rule = input(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(
                    theorem,
                    vec![Term::app(
                        or_sym,
                        vec![Term::app(not_sym, vec![Term::var(0)]), Term::var(1)],
                    )],
                )),
                Literal::neg(Atom::pred(theorem, vec![Term::var(0)])),
                Literal::pos(Atom::pred(theorem, vec![Term::var(1)])),
            ],
            "condensed_detachment",
        );
        let goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(theorem, vec![b]))],
            ClauseSource::Input {
                name: "goal".into(),
                role: "negated_conjecture".into(),
            },
        );
        let clauses = [fact_a, fact_or_not_ab, rule, goal];
        let problem = "cnf(fact_a,axiom,is_a_theorem(a)).\n\
            cnf(fact_or_not_ab,axiom,is_a_theorem(or(not(a),b))).\n\
            cnf(condensed_detachment,axiom,~is_a_theorem(or(not(X),Y)) | ~is_a_theorem(X) | is_a_theorem(Y)).\n\
            cnf(goal,negated_conjecture,~is_a_theorem(b)).\n";
        let result = try_refutation(
            &clauses,
            &[],
            &mut id_gen,
            &symbols,
            Duration::from_secs(1),
            Limits::default(),
            &mut Telemetry::default(),
        );
        let Some(SearchResult::Refutation(_, tstp)) = result else {
            panic!("expected detached theorem refutation for or(not(X), Y)");
        };
        let parsed_problem = parse_tptp(problem).expect("problem parses");
        let parsed_proof = parse_tptp(&tstp).expect("generated proof parses");
        let verdict = verify_strict(
            &parsed_problem,
            &parsed_proof,
            VerificationLimits::default(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{verdict:#?}\n{tstp}");
    }
}
