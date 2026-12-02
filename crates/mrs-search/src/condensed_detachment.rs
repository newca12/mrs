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
    /// Open detachment steps retained for later composition.
    pub stored_opens: usize,
    /// Pairings between a retained open step and a theorem fact.
    pub open_fact_pairings: u64,
    /// Resolvents of two retained open steps that were stored again.
    pub open_open_resolvents: u64,
}

impl Telemetry {
    fn stop(&mut self, reason: StopReason) {
        self.stop_reason = reason;
    }
}

fn stop_attempt(
    telemetry: &mut Telemetry,
    started: &Instant,
    reason: StopReason,
    facts: usize,
    inferences: u64,
) {
    telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
    telemetry.facts = facts;
    telemetry.inferences = inferences;
    telemetry.stop(reason);
}

/// The closure bounds.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_facts: usize,
    pub max_inferences: u64,
    /// Maximum retained open detachment steps (`T(Q) | ~T(P)`). Zero keeps the
    /// original transient behaviour. See `OpenEntry`.
    pub max_stored_opens: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_facts: MAX_FACTS,
            max_inferences: MAX_INFERENCES,
            max_stored_opens: 0,
        }
    }
}

/// A bounded batch of proved theorem units to seed the ordinary portfolio if
/// condensed detachment does not itself close the goal.
///
/// `clauses` are inference clauses suitable for the initial passive set.
/// `provenance` contains their intermediate inference ancestors; original input
/// clauses and the caller's formula provenance remain supplied by the caller.
#[derive(Debug, Default)]
pub struct LemmaHandoff {
    pub clauses: Vec<Clause>,
    pub provenance: Vec<Clause>,
    /// Per selected clause: normalized structural fit (parts per million),
    /// followed by the number of rigid nodes matched against a goal subterm.
    pub goal_subterm_scores: Vec<(usize, usize)>,
    /// Best-matching goal subterm for each selected clause, for opt-in tracing.
    pub goal_subterm_matches: Vec<Option<Term>>,
    /// Goal role per selected clause: 3 direct, 2 major, 1 minor, 0 other.
    pub goal_roles: Vec<u8>,
}

/// Limits for transferring a small, proof-backed lemma set to the portfolio.
#[derive(Clone, Copy, Debug)]
pub struct LemmaHandoffConfig {
    pub max_lemmas: usize,
    pub max_proof_nodes: usize,
    pub postprocess_budget: Duration,
    pub schedule_deadline: Instant,
}

impl LemmaHandoffConfig {
    /// Keep transfer disabled until a selection policy demonstrates a benefit.
    pub const DEFAULT_MAX_LEMMAS: usize = 0;
    pub const DEFAULT_MAX_PROOF_NODES: usize = 5_000;
    pub const DEFAULT_POSTPROCESS_BUDGET: Duration = Duration::from_millis(50);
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

fn max_var_term(term: &Term) -> Option<VarId> {
    match term {
        Term::Var(v) => v.checked_add(1),
        Term::App(_, args) => {
            let mut max_var = 0;
            for arg in args {
                max_var = max_var.max(max_var_term(arg)?);
            }
            Some(max_var)
        }
    }
}

fn rename_term(term: &Term, offset: VarId) -> Option<Term> {
    if offset == 0 {
        return Some(term.clone());
    }
    match term {
        Term::Var(v) => Some(Term::Var(v.checked_add(offset)?)),
        Term::App(f, args) => Some(Term::App(
            *f,
            args.iter()
                .map(|arg| rename_term(arg, offset))
                .collect::<Option<Vec<_>>>()?,
        )),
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

/// A retained open detachment step `T(positive) | ~T(antecedent)`.
///
/// The transient search builds these from a rule and a major implication and
/// discards them once paired with a minor. Retaining them lets a later theorem
/// fact, or a second open step, supply the missing antecedent.
#[derive(Clone)]
struct OpenEntry {
    clause: Clause,
    positive: Term,
    antecedent: Term,
}

fn open_entry(clause: &Clause, shape: &DetachmentShape) -> Option<OpenEntry> {
    if clause.literals.len() != 2 {
        return None;
    }
    let mut positive = None;
    let mut antecedent = None;
    for literal in &clause.literals {
        let Atom::Pred(predicate, args) = &literal.atom else {
            return None;
        };
        let [argument] = args.as_slice() else {
            return None;
        };
        if literal.positive {
            if *predicate != shape.conclusion_predicate || positive.is_some() {
                return None;
            }
            positive = Some(argument.clone());
        } else {
            if *predicate != shape.antecedent_predicate || antecedent.is_some() {
                return None;
            }
            antecedent = Some(argument.clone());
        }
    }
    Some(OpenEntry {
        clause: clause.clone(),
        positive: positive?,
        antecedent: antecedent?,
    })
}

/// Whether some fact already derived or passive can serve as this open step's
/// minor. Composed open steps are kept only when they have such a partner, so
/// the bounded store is not filled with steps that can never be paired.
fn antecedent_matches_any(
    entry: &OpenEntry,
    facts: &[QueuedFact],
    shape: &DetachmentShape,
) -> bool {
    facts.iter().any(|fact| {
        fact.predicate == shape.antecedent_predicate
            && terms_unify_apart(&entry.antecedent, &fact.formula)
    })
}

/// Promotes passive facts that match a newly retained open step's antecedent
/// to the front of the queue. A weight of zero outranks every ordinary fact,
/// and the activation check discards any duplicate entry later.
fn promote_for_open(
    entry: &OpenEntry,
    facts: &[QueuedFact],
    is_active: &[bool],
    passive: &mut BinaryHeap<WeightOrder>,
    shape: &DetachmentShape,
) {
    for (index, fact) in facts.iter().enumerate() {
        if is_active[index]
            || fact.predicate != shape.antecedent_predicate
            || !terms_unify_apart(&entry.antecedent, &fact.formula)
        {
            continue;
        }
        passive.push(WeightOrder {
            weight: 0,
            age: fact.age,
            index,
        });
    }
}

fn store_open(
    open_store: &mut Vec<OpenEntry>,
    keys: &mut HashSet<String>,
    by_id: &mut HashMap<ClauseId, Clause>,
    entry: OpenEntry,
    limit: usize,
    telemetry: &mut Telemetry,
) -> Option<usize> {
    if open_store.len() >= limit || !keys.insert(open_clause_key(&entry.clause)) {
        return None;
    }
    by_id.insert(entry.clause.id, entry.clause.clone());
    telemetry.stored_opens += 1;
    open_store.push(entry);
    Some(open_store.len() - 1)
}

fn open_clause_key(clause: &Clause) -> String {
    let mut vars = HashMap::default();
    let mut out = String::new();
    for literal in &clause.literals {
        out.push(if literal.positive { '+' } else { '-' });
        if let Atom::Pred(predicate, args) = &literal.atom {
            out.push_str(&predicate.index().to_string());
            out.push('(');
            for argument in args {
                canonical_term(argument, &mut vars, &mut out);
            }
            out.push(')');
        }
        out.push('|');
    }
    out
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

fn find_detachment_rule(clauses: &[Clause], deadline: Instant) -> Option<DetachmentShape> {
    for (rule_index, clause) in clauses.iter().enumerate() {
        if Instant::now() >= deadline {
            return None;
        }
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
            return Some(shape);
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
            return Some(shape);
        }
    }
    None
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

fn find_inclusion_rules(
    clauses: &[Clause],
    target_super: SymbolId,
    deadline: Instant,
) -> Option<Vec<InclusionShape>> {
    let mut inclusions = Vec::new();
    for (idx, clause) in clauses.iter().enumerate() {
        if Instant::now() >= deadline {
            return None;
        }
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
    Some(inclusions)
}

fn collect_proof_dag(root: &Clause, by_id: &HashMap<ClauseId, Clause>) -> Option<Vec<Clause>> {
    let mut result = Vec::new();
    let mut visited = HashSet::default();
    let mut visiting = HashSet::default();
    let mut pending = vec![(root.id, false)];
    while let Some((id, exiting)) = pending.pop() {
        if exiting {
            if !visiting.remove(&id) {
                return None;
            }
            if visited.insert(id) {
                result.push(by_id.get(&id)?.clone());
            }
            continue;
        }
        if visited.contains(&id) {
            continue;
        }
        if !visiting.insert(id) {
            return None;
        }
        let clause = by_id.get(&id)?;
        pending.push((id, true));
        match &clause.source {
            mrs_core::clause::ClauseSource::Inference { parents, .. }
            | mrs_core::clause::ClauseSource::Introduced { parents, .. } => {
                for &parent in parents.iter().rev() {
                    pending.push((parent, false));
                }
            }
            mrs_core::clause::ClauseSource::Input { .. } => {}
        }
    }
    Some(result)
}

fn collect_proof_dag_bounded(
    root: &Clause,
    by_id: &HashMap<ClauseId, Clause>,
    deadline: Instant,
    max_nodes: usize,
) -> Option<Vec<Clause>> {
    let mut result = Vec::new();
    let mut visited = HashSet::default();
    let mut visiting = HashSet::default();
    let mut pending = vec![(root.id, false)];
    while let Some((id, exiting)) = pending.pop() {
        if Instant::now() >= deadline || result.len() >= max_nodes {
            return None;
        }
        if exiting {
            if !visiting.remove(&id) {
                return None;
            }
            if visited.insert(id) {
                result.push(by_id.get(&id)?.clone());
            }
            continue;
        }
        if visited.contains(&id) {
            continue;
        }
        if !visiting.insert(id) {
            return None;
        }
        let clause = by_id.get(&id)?;
        pending.push((id, true));
        match &clause.source {
            mrs_core::clause::ClauseSource::Inference { parents, .. }
            | mrs_core::clause::ClauseSource::Introduced { parents, .. } => {
                for &parent in parents.iter().rev() {
                    pending.push((parent, false));
                }
            }
            mrs_core::clause::ClauseSource::Input { .. } => {}
        }
    }
    Some(result)
}

fn collect_term_symbols(term: &Term, symbols: &mut HashSet<SymbolId>) {
    let mut pending = vec![term];
    while let Some(current) = pending.pop() {
        if let Term::App(symbol, args) = current {
            symbols.insert(*symbol);
            pending.extend(args);
        }
    }
}

fn goal_symbol_overlap(term: &Term, goal_symbols: &HashSet<SymbolId>) -> usize {
    let mut symbols = HashSet::default();
    collect_term_symbols(term, &mut symbols);
    symbols
        .into_iter()
        .filter(|symbol| goal_symbols.contains(symbol))
        .count()
}

/// Counts rigid symbol/arity matches between a candidate and any goal subterm.
/// Variables do not contribute, so a generic candidate cannot score merely by
/// unifying with everything. Recursing only when the root shapes agree rewards
/// specific goal structure rather than the tiny shared LCL connective alphabet.
fn aligned_term_symbol_overlap(candidate: &Term, target: &Term) -> usize {
    match (candidate, target) {
        (Term::App(candidate_symbol, candidate_args), Term::App(target_symbol, target_args))
            if candidate_symbol == target_symbol && candidate_args.len() == target_args.len() =>
        {
            1 + candidate_args
                .iter()
                .zip(target_args)
                .map(|(candidate, target)| aligned_term_symbol_overlap(candidate, target))
                .sum::<usize>()
        }
        _ => 0,
    }
}

fn collect_goal_subterms(goals: &[Term], deadline: Instant) -> Vec<(&Term, usize)> {
    let mut subterms = Vec::new();
    for goal in goals {
        if Instant::now() >= deadline {
            break;
        }
        let mut pending = vec![goal];
        while let Some(term) = pending.pop() {
            if Instant::now() >= deadline {
                return subterms;
            }
            subterms.push((term, term_nodes(term)));
            if let Term::App(_, args) = term {
                pending.extend(args);
            }
        }
    }
    subterms
}

fn root_symbol_arity(term: &Term) -> Option<(SymbolId, usize)> {
    match term {
        Term::Var(_) => None,
        Term::App(symbol, args) => Some((*symbol, args.len())),
    }
}

fn terms_unify_apart(left: &Term, right: &Term) -> bool {
    let Some(offset) = max_var_term(left) else {
        return false;
    };
    let Some(right) = rename_term(right, offset) else {
        return false;
    };
    mrs_unify::unify(left, &right).is_ok()
}

fn goal_subterm_score(
    candidate: &Term,
    goal_subterms: &[(&Term, usize)],
    deadline: Instant,
) -> (usize, usize, Option<Term>) {
    let candidate_nodes = term_nodes(candidate);
    let Some(candidate_root) = root_symbol_arity(candidate) else {
        return (0, 0, None);
    };
    let mut best = (0, 0, None);
    for (target, target_nodes) in goal_subterms {
        if Instant::now() >= deadline {
            break;
        }
        // A rigid root/arity clash cannot be repaired by substitution. This
        // avoids invoking the unifier on most candidate/goal-subterm pairs.
        if root_symbol_arity(target) != Some(candidate_root) || candidate_nodes > *target_nodes {
            continue;
        }
        if !terms_unify_apart(candidate, target) {
            continue;
        }
        let matched_nodes = aligned_term_symbol_overlap(candidate, target);
        let union_nodes = candidate_nodes
            .saturating_add(*target_nodes)
            .saturating_sub(matched_nodes);
        let fit_ppm = matched_nodes.saturating_mul(1_000_000) / union_nodes.max(1);
        if (fit_ppm, matched_nodes) > (best.0, best.1) {
            best = (fit_ppm, matched_nodes, Some((*target).clone()));
        }
    }
    best
}

fn backward_goal_support_roles(
    facts: &[QueuedFact],
    shape: &DetachmentShape,
    goal_subterms: &[(&Term, usize)],
    deadline: Instant,
) -> (HashMap<ClauseId, Term>, HashMap<ClauseId, Term>) {
    let mut major_matches = HashMap::default();
    let mut antecedents_by_root: HashMap<(SymbolId, usize), Vec<Term>> = HashMap::default();
    for fact in facts {
        if Instant::now() >= deadline {
            break;
        }
        if fact.predicate != shape.conclusion_predicate {
            continue;
        }
        let Some((antecedent, consequent)) = extract_implication(&fact.formula, shape) else {
            continue;
        };
        let Some(goal_match) = goal_subterm_score(consequent, goal_subterms, deadline).2 else {
            continue;
        };
        major_matches.entry(fact.clause.id).or_insert(goal_match);
        if let Some(root) = root_symbol_arity(antecedent) {
            antecedents_by_root
                .entry(root)
                .or_default()
                .push(antecedent.clone());
        }
    }

    let mut minor_matches = HashMap::default();
    for fact in facts {
        if Instant::now() >= deadline {
            break;
        }
        if fact.predicate != shape.conclusion_predicate {
            continue;
        }
        let Some(root) = root_symbol_arity(&fact.formula) else {
            continue;
        };
        if let Some(antecedents) = antecedents_by_root.get(&root) {
            for antecedent in antecedents {
                if Instant::now() >= deadline {
                    break;
                }
                if terms_unify_apart(&fact.formula, antecedent) {
                    minor_matches
                        .entry(fact.clause.id)
                        .or_insert_with(|| antecedent.clone());
                    break;
                }
            }
        }
    }
    (major_matches, minor_matches)
}

fn collect_lemma_handoff(
    handoff: &mut LemmaHandoff,
    config: LemmaHandoffConfig,
    shape: DetachmentShape,
    goal_terms: &[Term],
    facts: &[QueuedFact],
    by_id: &HashMap<ClauseId, Clause>,
    base_ids: &HashSet<ClauseId>,
) -> usize {
    handoff.clauses.clear();
    handoff.provenance.clear();
    handoff.goal_subterm_scores.clear();
    handoff.goal_subterm_matches.clear();
    handoff.goal_roles.clear();
    if config.max_lemmas == 0 || config.max_proof_nodes == 0 {
        return 0;
    }

    let deadline = Instant::now()
        .checked_add(config.postprocess_budget)
        .unwrap_or(config.schedule_deadline)
        .min(config.schedule_deadline);
    if Instant::now() >= deadline {
        return 0;
    }
    let goal_subterms = collect_goal_subterms(goal_terms, deadline);
    if Instant::now() >= deadline {
        return 0;
    }
    let (major_matches, minor_matches) =
        backward_goal_support_roles(facts, &shape, &goal_subterms, deadline);
    if Instant::now() >= deadline {
        return 0;
    }
    let mut candidates = Vec::new();
    for fact in facts.iter().filter(|fact| {
        fact.predicate == shape.conclusion_predicate
            && !base_ids.contains(&fact.clause.id)
            && matches!(
                &fact.clause.source,
                mrs_core::clause::ClauseSource::Inference { .. }
            )
            && !matches!(&fact.formula, Term::Var(_))
    }) {
        if Instant::now() >= deadline {
            break;
        }
        let (fit_ppm, matched_nodes, mut goal_match) =
            goal_subterm_score(&fact.formula, &goal_subterms, deadline);
        let goal_role = if fit_ppm > 0 {
            3
        } else {
            if let Some(major_match) = major_matches.get(&fact.clause.id) {
                goal_match = Some(major_match.clone());
                2
            } else if let Some(minor_match) = minor_matches.get(&fact.clause.id) {
                goal_match = Some(minor_match.clone());
                1
            } else {
                0
            }
        };
        candidates.push((fact, (fit_ppm, matched_nodes, goal_match), goal_role));
    }
    if Instant::now() >= deadline {
        return 0;
    }
    candidates.sort_by(
        |(left, left_score, left_role), (right, right_score, right_role)| {
            right_role
                .cmp(left_role)
                .then_with(|| right_score.0.cmp(&left_score.0))
                .then_with(|| right_score.1.cmp(&left_score.1))
                .then_with(|| right.goal_overlap.cmp(&left.goal_overlap))
                .then_with(|| right.use_count.cmp(&left.use_count))
                .then_with(|| left.weight.cmp(&right.weight))
                .then_with(|| left.age.cmp(&right.age))
                .then_with(|| left.clause.id.cmp(&right.clause.id))
        },
    );
    if Instant::now() >= deadline {
        return 0;
    }

    let mut selected_ids = HashSet::default();
    let mut provenance_by_id: HashMap<ClauseId, Clause> = HashMap::default();
    for (candidate, (fit_ppm, matched_nodes, goal_subterm_match), goal_role) in candidates {
        if handoff.clauses.len() >= config.max_lemmas || Instant::now() >= deadline {
            break;
        }
        if !selected_ids.insert(candidate.clause.id) {
            continue;
        }
        let Some(proof) =
            collect_proof_dag_bounded(&candidate.clause, by_id, deadline, config.max_proof_nodes)
        else {
            selected_ids.remove(&candidate.clause.id);
            continue;
        };
        let additional_nodes = proof
            .iter()
            .filter(|clause| {
                !base_ids.contains(&clause.id) && !provenance_by_id.contains_key(&clause.id)
            })
            .count();
        if provenance_by_id
            .len()
            .saturating_add(handoff.clauses.len())
            .saturating_add(additional_nodes)
            > config.max_proof_nodes
        {
            selected_ids.remove(&candidate.clause.id);
            continue;
        }
        for clause in proof {
            if !base_ids.contains(&clause.id) && !selected_ids.contains(&clause.id) {
                provenance_by_id.entry(clause.id).or_insert(clause);
            }
        }
        handoff.clauses.push(candidate.clause.clone());
        handoff.goal_subterm_scores.push((fit_ppm, matched_nodes));
        handoff.goal_subterm_matches.push(goal_subterm_match);
        handoff.goal_roles.push(goal_role);
    }

    let mut provenance: Vec<_> = provenance_by_id
        .into_iter()
        .filter_map(|(id, clause)| {
            (!base_ids.contains(&id) && !selected_ids.contains(&id)).then_some(clause)
        })
        .collect();
    provenance.sort_unstable_by_key(|clause| clause.id);
    handoff.provenance = provenance;
    handoff.clauses.len()
}

struct QueuedFact {
    clause: Clause,
    formula: Term,
    weight: usize,
    age: usize,
    predicate: SymbolId,
    goal_overlap: usize,
    use_count: usize,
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
    let mut handoff = LemmaHandoff::default();
    try_refutation_with_lemma_handoff(
        clauses,
        provenance,
        id_gen,
        symbols,
        budget,
        limits,
        LemmaHandoffConfig {
            max_lemmas: 0,
            max_proof_nodes: 0,
            postprocess_budget: Duration::ZERO,
            schedule_deadline: Instant::now(),
        },
        &mut handoff,
        telemetry,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn try_refutation_with_lemma_handoff(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &SymbolTable,
    budget: Duration,
    limits: Limits,
    handoff_config: LemmaHandoffConfig,
    handoff: &mut LemmaHandoff,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    handoff.clauses.clear();
    handoff.provenance.clear();
    handoff.goal_subterm_scores.clear();
    handoff.goal_subterm_matches.clear();
    handoff.goal_roles.clear();
    let started = Instant::now();
    let capture_lemmas = handoff_config.max_lemmas > 0
        && handoff_config.max_proof_nodes > 0
        && handoff_config.schedule_deadline > started;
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

    let Some(shape) = find_detachment_rule(clauses, deadline) else {
        let reason = if Instant::now() >= deadline {
            StopReason::Deadline
        } else {
            StopReason::NoFragment
        };
        stop_attempt(telemetry, &started, reason, 0, 0);
        return None;
    };
    telemetry.shape_matched = true;
    let rule = &clauses[shape.rule_index];

    if limits.max_facts == 0 {
        stop_attempt(telemetry, &started, StopReason::MaxFacts, 0, 0);
        return None;
    }
    if limits.max_inferences == 0 {
        stop_attempt(telemetry, &started, StopReason::MaxInferences, 0, 0);
        return None;
    }

    let mut by_id: HashMap<ClauseId, Clause> = HashMap::default();
    let mut base_ids = HashSet::default();
    for clause in provenance.iter().chain(clauses) {
        if Instant::now() >= deadline {
            stop_attempt(telemetry, &started, StopReason::Deadline, 0, 0);
            return None;
        }
        base_ids.insert(clause.id);
        by_id.insert(clause.id, clause.clone());
    }

    let Some(inclusion_rules) = find_inclusion_rules(clauses, shape.conclusion_predicate, deadline)
    else {
        stop_attempt(telemetry, &started, StopReason::Deadline, 0, 0);
        return None;
    };

    let mut goal_units = Vec::new();
    let mut goal_symbols = HashSet::default();
    let mut goal_terms = Vec::new();
    let mut max_goal_nodes = 0;
    for (idx, clause) in clauses.iter().enumerate() {
        if Instant::now() >= deadline {
            stop_attempt(telemetry, &started, StopReason::Deadline, 0, 0);
            return None;
        }
        if idx == shape.rule_index {
            continue;
        }
        if let Some((lit, p, formula)) = theorem_literal(clause)
            && !lit.positive
            && p == shape.conclusion_predicate
        {
            if goal_units.len() >= limits.max_facts {
                stop_attempt(
                    telemetry,
                    &started,
                    StopReason::MaxFacts,
                    goal_units.len(),
                    0,
                );
                return None;
            }
            max_goal_nodes = max_goal_nodes.max(term_nodes(formula));
            if capture_lemmas {
                collect_term_symbols(formula, &mut goal_symbols);
                goal_terms.push(formula.clone());
            }
            goal_units.push(clause.clone());
        }
    }

    let mut initial_facts = Vec::new();
    let mut initial_fact_keys = HashSet::default();
    let mut inferences = 0;
    for (idx, clause) in clauses.iter().enumerate() {
        if Instant::now() >= deadline {
            stop_attempt(
                telemetry,
                &started,
                StopReason::Deadline,
                initial_facts.len(),
                inferences,
            );
            return None;
        }
        if idx == shape.rule_index {
            continue;
        }
        if let Some((lit, p, _)) = theorem_literal(clause) {
            if lit.positive
                && (p == shape.conclusion_predicate
                    || p == shape.antecedent_predicate
                    || p == shape.implication_predicate)
                && let Some(key) = fact_key(clause)
                && initial_fact_keys.insert(key)
            {
                if initial_facts.len() >= limits.max_facts {
                    stop_attempt(
                        telemetry,
                        &started,
                        StopReason::MaxFacts,
                        initial_facts.len(),
                        inferences,
                    );
                    return None;
                }
                initial_facts.push(clause.clone());
            }
            if lit.positive {
                // Check if an inclusion rule applies
                for inc in &inclusion_rules {
                    if Instant::now() >= deadline {
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::Deadline,
                            initial_facts.len(),
                            inferences,
                        );
                        return None;
                    }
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
                            if Instant::now() >= deadline {
                                stop_attempt(
                                    telemetry,
                                    &started,
                                    StopReason::Deadline,
                                    initial_facts.len(),
                                    inferences,
                                );
                                return None;
                            }
                            inferences += 1;
                            if inferences > limits.max_inferences {
                                stop_attempt(
                                    telemetry,
                                    &started,
                                    StopReason::MaxInferences,
                                    initial_facts.len(),
                                    inferences,
                                );
                                return None;
                            }
                            if let Some(key) = fact_key(&lifted)
                                && initial_fact_keys.insert(key)
                            {
                                if initial_facts.len() >= limits.max_facts {
                                    stop_attempt(
                                        telemetry,
                                        &started,
                                        StopReason::MaxFacts,
                                        initial_facts.len(),
                                        inferences,
                                    );
                                    return None;
                                }
                                by_id.insert(lifted.id, lifted.clone());
                                initial_facts.push(lifted);
                            }
                        }
                    }
                }
            }
        }
    }

    if initial_facts.is_empty() || goal_units.is_empty() {
        stop_attempt(
            telemetry,
            &started,
            StopReason::NoGoals,
            initial_facts.len(),
            inferences,
        );
        return None;
    }

    let mut max_axiom_nodes = 0;
    for fact in &initial_facts {
        if Instant::now() >= deadline {
            stop_attempt(
                telemetry,
                &started,
                StopReason::Deadline,
                initial_facts.len(),
                inferences,
            );
            return None;
        }
        if let Some((_, _, formula)) = theorem_literal(fact) {
            max_axiom_nodes = max_axiom_nodes.max(term_nodes(formula));
        }
    }
    let max_formula_nodes = std::env::var("MRS_CD_MAX_WEIGHT")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|weight| *weight > 0)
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

    for fact in initial_facts {
        if Instant::now() >= deadline {
            stop_attempt(
                telemetry,
                &started,
                StopReason::Deadline,
                all_facts.len(),
                inferences,
            );
            return None;
        }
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
        let goal_overlap = if capture_lemmas {
            goal_symbol_overlap(formula, &goal_symbols)
        } else {
            0
        };
        let formula_cloned = formula.clone();
        let idx = all_facts.len();
        let queued = QueuedFact {
            clause: fact,
            formula: formula_cloned,
            weight,
            age: fact_counter,
            predicate: p,
            goal_overlap,
            use_count: 0,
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

    let search_result = (|| {
        // Check refutations against initial facts directly
        for fact in &all_facts {
            for goal in &goal_units {
                if Instant::now() >= deadline {
                    stop_attempt(
                        telemetry,
                        &started,
                        StopReason::Deadline,
                        all_facts.len(),
                        inferences,
                    );
                    return None;
                }
                for empty in resolve(&fact.clause, goal, id_gen) {
                    inferences += 1;
                    if inferences > limits.max_inferences {
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::MaxInferences,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
                    }
                    if empty.is_empty() {
                        by_id.insert(empty.id, empty.clone());
                        let proof = collect_proof_dag(&empty, &by_id)?;
                        let tstp = format_tstp(&proof, symbols);
                        if Instant::now() >= deadline {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::Deadline,
                                all_facts.len(),
                                inferences,
                            );
                            return None;
                        }
                        if !tstp.is_empty() {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::Refutation,
                                all_facts.len(),
                                inferences,
                            );
                            return Some(SearchResult::Refutation(empty.id, tstp));
                        }
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::EmptyTstp,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
                    }
                }
            }
        }

        let mut active_indices: Vec<usize> = Vec::new();
        let mut active_major: Vec<usize> = Vec::new();
        let mut active_subsume_by_sym: HashMap<SymbolId, Vec<ActiveSubsumeEntry>> =
            HashMap::default();
        let mut active_subsume_vars: Vec<ActiveSubsumeEntry> = Vec::new();
        let mut active_minors_by_sym: HashMap<SymbolId, Vec<usize>> = HashMap::default();
        let mut active_minors_var: Vec<usize> = Vec::new();
        let mut active_majors_by_ant_sym: HashMap<SymbolId, Vec<usize>> = HashMap::default();
        let mut active_majors_ant_var: Vec<usize> = Vec::new();
        let mut is_active: Vec<bool> = vec![false; all_facts.len()];
        let mut cut_off = false;
        let mut iteration = 0;
        let mut open_store: Vec<OpenEntry> = Vec::new();
        let mut open_keys: HashSet<String> = HashSet::default();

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
                if Instant::now() >= deadline {
                    cut_off = true;
                    break;
                }
                for empty in resolve(&given.clause, goal, id_gen) {
                    inferences += 1;
                    if inferences > limits.max_inferences {
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::MaxInferences,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
                    }
                    if empty.is_empty() {
                        by_id.insert(empty.id, empty.clone());
                        let proof = collect_proof_dag(&empty, &by_id)?;
                        let tstp = format_tstp(&proof, symbols);
                        if Instant::now() >= deadline {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::Deadline,
                                all_facts.len(),
                                inferences,
                            );
                            return None;
                        }
                        if !tstp.is_empty() {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::Refutation,
                                all_facts.len(),
                                inferences,
                            );
                            return Some(SearchResult::Refutation(empty.id, tstp));
                        }
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::EmptyTstp,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
                    }
                }
            }
            if cut_off {
                break;
            }

            let given_is_implication = given.predicate == shape.implication_predicate
                && extract_implication(&given.formula, &shape).is_some();
            let given_is_antecedent = given.predicate == shape.antecedent_predicate;
            let top_sym = match &given.formula {
                Term::App(s, _) => Some(*s),
                Term::Var(_) => None,
            };

            let mut pairs = Vec::new();
            let mut stored_pairs: Vec<(usize, usize)> = Vec::new();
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

            let mut new_opens: Vec<usize> = Vec::new();
            if limits.max_stored_opens > 0 && given_is_implication {
                for open in resolve_selected(
                    rule,
                    &given.clause,
                    id_gen,
                    Some(&[shape.implication_literal]),
                    Some(&[0]),
                    &HashSet::default(),
                ) {
                    if Instant::now() >= deadline {
                        break;
                    }
                    let Some(entry) = open_entry(&open, &shape) else {
                        continue;
                    };
                    if term_nodes(&entry.antecedent) > max_formula_nodes
                        || term_nodes(&entry.positive) > max_formula_nodes
                    {
                        continue;
                    }
                    if let Some(k) = store_open(
                        &mut open_store,
                        &mut open_keys,
                        &mut by_id,
                        entry,
                        limits.max_stored_opens,
                        telemetry,
                    ) {
                        new_opens.push(k);
                    }
                }

                // Compose each new open step with the retained ones (both
                // directions). Each result is again an open step, not a unit.
                let mut next = 0;
                while next < new_opens.len() {
                    let k = new_opens[next];
                    next += 1;
                    for e in 0..open_store.len() {
                        if Instant::now() >= deadline {
                            break;
                        }
                        let mut pairs_to_resolve: Vec<(Clause, Clause)> = Vec::new();
                        if terms_unify_apart(&open_store[k].antecedent, &open_store[e].positive) {
                            pairs_to_resolve
                                .push((open_store[k].clause.clone(), open_store[e].clause.clone()));
                        }
                        if terms_unify_apart(&open_store[e].antecedent, &open_store[k].positive) {
                            pairs_to_resolve
                                .push((open_store[e].clause.clone(), open_store[k].clause.clone()));
                        }
                        for (left, right) in pairs_to_resolve {
                            let (Some(neg), Some(pos)) = (
                                left.literals.iter().position(|l| !l.positive),
                                right.literals.iter().position(|l| l.positive),
                            ) else {
                                continue;
                            };
                            for composed in resolve_selected(
                                &left,
                                &right,
                                id_gen,
                                Some(&[neg]),
                                Some(&[pos]),
                                &HashSet::default(),
                            ) {
                                inferences += 1;
                                if inferences > limits.max_inferences {
                                    break;
                                }
                                let Some(entry) = open_entry(&composed, &shape) else {
                                    continue;
                                };
                                if term_nodes(&entry.antecedent) > max_formula_nodes
                                    || term_nodes(&entry.positive) > max_formula_nodes
                                {
                                    continue;
                                }
                                if !antecedent_matches_any(&entry, &all_facts, &shape) {
                                    continue;
                                }
                                if let Some(stored) = store_open(
                                    &mut open_store,
                                    &mut open_keys,
                                    &mut by_id,
                                    entry,
                                    limits.max_stored_opens,
                                    telemetry,
                                ) {
                                    telemetry.open_open_resolvents += 1;
                                    new_opens.push(stored);
                                }
                            }
                        }
                    }
                }

                // Each new open step also pairs with active facts that unify
                // with its antecedent.
                for &k in &new_opens {
                    for &a in &active_indices {
                        if all_facts[a].predicate == shape.antecedent_predicate
                            && terms_unify_apart(&open_store[k].antecedent, &all_facts[a].formula)
                        {
                            stored_pairs.push((k, a));
                        }
                    }
                }
                for &k in &new_opens {
                    promote_for_open(
                        &open_store[k],
                        &all_facts,
                        &is_active,
                        &mut passive_weight,
                        &shape,
                    );
                }
            }
            if !open_store.is_empty() && given_is_antecedent {
                for (k, entry) in open_store.iter().enumerate() {
                    if terms_unify_apart(&entry.antecedent, &given.formula) {
                        stored_pairs.push((k, given_idx));
                        telemetry.open_fact_pairings += 1;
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

            let pair_sources: Vec<(usize, usize, Option<usize>)> = pairs
                .into_iter()
                .map(|(maj_idx, min_idx)| (maj_idx, min_idx, None))
                .chain(
                    stored_pairs
                        .into_iter()
                        .map(|(store_idx, min_idx)| (min_idx, min_idx, Some(store_idx))),
                )
                .collect();
            for (maj_idx, min_idx, stored) in pair_sources {
                if Instant::now() >= deadline {
                    cut_off = true;
                    break;
                }
                let minor_clause = all_facts[min_idx].clause.clone();
                let opens: Vec<Clause> = if let Some(store_idx) = stored {
                    vec![open_store[store_idx].clause.clone()]
                } else {
                    let major_clause = all_facts[maj_idx].clause.clone();
                    let imp_antecedent = {
                        let Some(imp) = extract_implication(&all_facts[maj_idx].formula, &shape)
                        else {
                            continue;
                        };
                        imp.0.clone()
                    };

                    // Fast Robinson unification filter:
                    let incompatible = max_var_term(&all_facts[maj_idx].formula)
                        .and_then(|offset| rename_term(&all_facts[min_idx].formula, offset))
                        .is_some_and(|minor| mrs_unify::unify(&imp_antecedent, &minor).is_err());
                    if incompatible {
                        continue;
                    }
                    resolve_selected(
                        rule,
                        &major_clause,
                        id_gen,
                        Some(&[shape.implication_literal]),
                        Some(&[0]),
                        &HashSet::default(),
                    )
                };

                for open in opens {
                    if Instant::now() >= deadline {
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::Deadline,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
                    }
                    inferences += 1;
                    if inferences > limits.max_inferences {
                        stop_attempt(
                            telemetry,
                            &started,
                            StopReason::MaxInferences,
                            all_facts.len(),
                            inferences,
                        );
                        return None;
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
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::Deadline,
                                all_facts.len(),
                                inferences,
                            );
                            return None;
                        }
                        inferences += 1;
                        if inferences > limits.max_inferences {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::MaxInferences,
                                all_facts.len(),
                                inferences,
                            );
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
                        let goal_overlap = if capture_lemmas {
                            goal_symbol_overlap(formula, &goal_symbols)
                        } else {
                            0
                        };

                        // Fast forward subsumption against active facts
                        let is_subsumed = {
                            let mut sub = false;
                            for act in &active_subsume_vars {
                                if act.weight > weight {
                                    break;
                                }
                                if all_facts[act.index].predicate == p
                                    && mrs_unify::match_term(
                                        &all_facts[act.index].formula,
                                        &formula_cloned,
                                    )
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
                                    if all_facts[act.index].predicate == p
                                        && mrs_unify::match_term(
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

                        if capture_lemmas {
                            all_facts[maj_idx].use_count =
                                all_facts[maj_idx].use_count.saturating_add(1);
                            all_facts[min_idx].use_count =
                                all_facts[min_idx].use_count.saturating_add(1);
                        }

                        by_id.insert(open.id, open.clone());
                        by_id.insert(derived.id, derived.clone());

                        // Check refutation immediately!
                        for goal in &goal_units {
                            if Instant::now() >= deadline {
                                stop_attempt(
                                    telemetry,
                                    &started,
                                    StopReason::Deadline,
                                    all_facts.len(),
                                    inferences,
                                );
                                return None;
                            }
                            for empty in resolve(&derived, goal, id_gen) {
                                inferences += 1;
                                if inferences > limits.max_inferences {
                                    stop_attempt(
                                        telemetry,
                                        &started,
                                        StopReason::MaxInferences,
                                        all_facts.len(),
                                        inferences,
                                    );
                                    return None;
                                }
                                if empty.is_empty() {
                                    by_id.insert(empty.id, empty.clone());
                                    let proof = collect_proof_dag(&empty, &by_id)?;
                                    let tstp = format_tstp(&proof, symbols);
                                    if Instant::now() >= deadline {
                                        stop_attempt(
                                            telemetry,
                                            &started,
                                            StopReason::Deadline,
                                            all_facts.len() + 1,
                                            inferences,
                                        );
                                        return None;
                                    }
                                    if !tstp.is_empty() {
                                        stop_attempt(
                                            telemetry,
                                            &started,
                                            StopReason::Refutation,
                                            all_facts.len() + 1,
                                            inferences,
                                        );
                                        return Some(SearchResult::Refutation(empty.id, tstp));
                                    }
                                    stop_attempt(
                                        telemetry,
                                        &started,
                                        StopReason::EmptyTstp,
                                        all_facts.len() + 1,
                                        inferences,
                                    );
                                    return None;
                                }
                            }
                        }

                        if all_facts.len() >= limits.max_facts {
                            stop_attempt(
                                telemetry,
                                &started,
                                StopReason::MaxFacts,
                                all_facts.len(),
                                inferences,
                            );
                            return None;
                        }

                        let new_idx = all_facts.len();
                        let fact_item = QueuedFact {
                            clause: derived,
                            formula: formula_cloned,
                            weight,
                            age: fact_counter,
                            predicate: p,
                            goal_overlap,
                            use_count: 0,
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
                        if !open_store.is_empty() {
                            let last = all_facts.len() - 1;
                            if all_facts[last].predicate == shape.antecedent_predicate
                                && open_store.iter().any(|entry| {
                                    terms_unify_apart(&entry.antecedent, &all_facts[last].formula)
                                })
                            {
                                passive_weight.push(WeightOrder {
                                    weight: 0,
                                    age: all_facts[last].age,
                                    index: last,
                                });
                            }
                        }
                    }
                }
            }
        }

        finish(telemetry);
        telemetry.facts = all_facts.len();
        telemetry.inferences = inferences;
        telemetry.stop(if cut_off {
            StopReason::Deadline
        } else {
            StopReason::FactsExhausted
        });
        None
    })();

    if search_result.is_none() {
        collect_lemma_handoff(
            handoff,
            handoff_config,
            shape,
            &goal_terms,
            &all_facts,
            &by_id,
            &base_ids,
        );
        telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
    }
    search_result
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
    fn proof_dag_collection_handles_deep_chains_iteratively() {
        let mut id_gen = ClauseIdGen::new();
        let mut by_id = HashMap::default();
        let mut parent: Option<ClauseId> = None;
        for _ in 0..30_000 {
            let source = match parent {
                Some(parent) => ClauseSource::Inference {
                    rule: "resolution",
                    parents: smallvec::smallvec![parent],
                },
                None => ClauseSource::Input {
                    name: "root".into(),
                    role: "axiom".into(),
                },
            };
            let clause = Clause::new(id_gen.next(), Vec::new(), source);
            parent = Some(clause.id);
            by_id.insert(clause.id, clause);
        }
        let root = by_id.get(&parent.expect("the chain has a root")).unwrap();
        let dag = collect_proof_dag(root, &by_id).unwrap();
        assert_eq!(dag.len(), 30_000);
        assert!(matches!(&dag[0].source, ClauseSource::Input { .. }));
    }

    #[test]
    fn variable_renaming_overflow_disables_only_the_fast_filter() {
        assert_eq!(max_var_term(&Term::Var(u32::MAX)), None);
        assert_eq!(
            rename_term(&Term::Var(0), u32::MAX),
            Some(Term::Var(u32::MAX))
        );
        assert_eq!(rename_term(&Term::Var(1), u32::MAX), None);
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
                    max_stored_opens: 0,
                },
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::MaxFacts);
    }

    #[test]
    fn initial_fact_and_goal_work_respects_limits() {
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
        let fact_a = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::constant(symbols.intern("a"))],
            ))],
            "fact_a",
        );
        let fact_b = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::constant(symbols.intern("b"))],
            ))],
            "fact_b",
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
                &[rule.clone(), fact_a.clone(), fact_b, goal.clone()],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits {
                    max_facts: 1,
                    max_inferences: 10,
                    max_stored_opens: 0,
                },
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::MaxFacts);
        assert_eq!(telemetry.facts, 1);

        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation(
                &[rule, fact_a, goal],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits {
                    max_facts: 10,
                    max_inferences: 0,
                    max_stored_opens: 0,
                },
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::MaxInferences);
    }

    #[test]
    fn total_fact_limit_includes_derived_facts() {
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
                vec![Term::app(implies, vec![a, b])],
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
                &[fact_a, fact_ab, rule, goal],
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits {
                    max_facts: 2,
                    max_inferences: 10,
                    max_stored_opens: 0,
                },
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::MaxFacts);
        assert_eq!(telemetry.facts, 2);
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
    fn inclusion_facts_are_lifted_and_certified_by_resolution() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let axiom = symbols.intern("is_an_axiom");
        let implies = symbols.intern("implies");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let mut id_gen = ClauseIdGen::new();
        let input_a = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(axiom, vec![a.clone()]))],
            "input_a",
        );
        let implication = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![a, b.clone()])],
            ))],
            "implication",
        );
        let inclusion = input(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(axiom, vec![Term::var(0)])),
                Literal::pos(Atom::pred(theorem, vec![Term::var(0)])),
            ],
            "axiom_is_theorem",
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
        let clauses = [input_a, implication, inclusion, rule, goal];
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
            panic!("expected a refutation using the lifted theorem unit");
        };
        let problem = "cnf(input_a,axiom,is_an_axiom(a)).\n\
            cnf(implication,axiom,is_a_theorem(implies(a,b))).\n\
            cnf(axiom_is_theorem,axiom,~is_an_axiom(X)|is_a_theorem(X)).\n\
            cnf(condensed_detachment,axiom,~is_a_theorem(X)|is_a_theorem(Y)|~is_a_theorem(implies(X,Y))).\n\
            cnf(goal,negated_conjecture,~is_a_theorem(b)).\n";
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

    #[test]
    fn lemma_handoff_ranks_relevance_reuse_and_size_with_stable_bounds() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let relevant = symbols.intern("relevant");
        let nested = symbols.intern("nested");
        let unrelated = symbols.intern("unrelated");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let goal_terms = vec![Term::app(
            relevant,
            vec![Term::app(nested, vec![a.clone()])],
        )];
        let mut id_gen = ClauseIdGen::new();
        let base = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(theorem, vec![a.clone()]))],
            "base",
        );
        let mut by_id = HashMap::default();
        by_id.insert(base.id, base.clone());
        let base_ids = HashSet::from_iter([base.id]);
        let goal_symbols = HashSet::from_iter([relevant]);
        let shape = DetachmentShape {
            rule_index: 0,
            implication_literal: 0,
            antecedent_literal: 0,
            conclusion_literal: 0,
            implication_predicate: theorem,
            antecedent_predicate: theorem,
            conclusion_predicate: theorem,
            implication_functor: symbols.intern("implies"),
            is_negated_disjunction: false,
            flipped_operands: false,
        };

        // In insertion order: a shallow/rare fact, a shallow/reused fact, an
        // exact goal-subterm match that is larger, and an unrelated but heavily
        // reused fact. Structural relevance must dominate reuse, then reuse
        // must dominate size.
        let specifications = [
            (Term::app(relevant, vec![a.clone()]), 1),
            (Term::app(relevant, vec![b]), 4),
            (
                Term::app(relevant, vec![Term::app(nested, vec![a.clone()])]),
                4,
            ),
            (Term::app(unrelated, vec![a]), 100),
        ];
        let mut facts = Vec::new();
        let mut ids = Vec::new();
        for (age, (formula, use_count)) in specifications.into_iter().enumerate() {
            let clause = Clause::new(
                id_gen.next(),
                vec![Literal::pos(Atom::pred(theorem, vec![formula.clone()]))],
                ClauseSource::Inference {
                    rule: "resolution",
                    parents: smallvec::smallvec![base.id],
                },
            );
            ids.push(clause.id);
            by_id.insert(clause.id, clause.clone());
            facts.push(QueuedFact {
                weight: term_nodes(&formula),
                goal_overlap: goal_symbol_overlap(&formula, &goal_symbols),
                age,
                use_count,
                predicate: theorem,
                formula,
                clause,
            });
        }

        let config = LemmaHandoffConfig {
            max_lemmas: 3,
            max_proof_nodes: 3,
            postprocess_budget: Duration::from_secs(1),
            schedule_deadline: Instant::now() + Duration::from_secs(2),
        };
        let mut first = LemmaHandoff::default();
        let mut second = LemmaHandoff::default();
        collect_lemma_handoff(
            &mut first,
            config,
            shape,
            &goal_terms,
            &facts,
            &by_id,
            &base_ids,
        );
        collect_lemma_handoff(
            &mut second,
            config,
            shape,
            &goal_terms,
            &facts,
            &by_id,
            &base_ids,
        );

        let expected = vec![ids[2], ids[1], ids[0]];
        let clause_ids = |handoff: &LemmaHandoff| {
            handoff
                .clauses
                .iter()
                .map(|clause| clause.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(clause_ids(&first), expected);
        assert_eq!(clause_ids(&second), expected);
        assert_eq!(first.goal_roles, vec![3, 0, 0]);
        let expected_goal_scores = vec![(1_000_000, 3), (0, 0), (0, 0)];
        assert_eq!(first.goal_subterm_scores, expected_goal_scores);
        assert_eq!(second.goal_subterm_scores, expected_goal_scores);
        assert_eq!(
            first.goal_subterm_matches,
            vec![Some(goal_terms[0].clone()), None, None]
        );
        assert_eq!(first.goal_roles, vec![3, 0, 0]);
        assert!(first.provenance.is_empty());

        // A three-lemma request is still bounded by the union of retained proof
        // nodes: each candidate has one non-base root and shares only the base.
        let mut node_bounded = LemmaHandoff::default();
        collect_lemma_handoff(
            &mut node_bounded,
            LemmaHandoffConfig {
                max_proof_nodes: 2,
                ..config
            },
            shape,
            &goal_terms,
            &facts,
            &by_id,
            &base_ids,
        );
        assert_eq!(clause_ids(&node_bounded), vec![ids[2], ids[1]]);

        let mut expired = LemmaHandoff::default();
        collect_lemma_handoff(
            &mut expired,
            LemmaHandoffConfig {
                schedule_deadline: Instant::now() - Duration::from_secs(1),
                ..config
            },
            shape,
            &goal_terms,
            &facts,
            &by_id,
            &base_ids,
        );
        assert!(expired.clauses.is_empty());
        assert!(expired.provenance.is_empty());
    }

    #[test]
    fn goal_subterm_score_rewards_specific_structure_not_generic_variables() {
        let mut symbols = SymbolTable::new();
        let or = symbols.intern("or");
        let not = symbols.intern("not");
        let and = symbols.intern("and");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let goal = Term::app(or, vec![Term::app(not, vec![a.clone()]), b.clone()]);
        let exact = goal.clone();
        let generic = Term::app(or, vec![Term::app(not, vec![Term::var(0)]), Term::var(1)]);
        let unrelated = Term::app(and, vec![a, b]);

        let deadline = Instant::now() + Duration::from_secs(1);
        let goal_subterms = collect_goal_subterms(std::slice::from_ref(&goal), deadline);
        assert_eq!(
            goal_subterm_score(&exact, &goal_subterms, deadline),
            (1_000_000, 4, Some(goal.clone()))
        );
        assert_eq!(
            goal_subterm_score(&generic, &goal_subterms, deadline),
            (333_333, 2, Some(goal.clone()))
        );
        assert_eq!(
            goal_subterm_score(&unrelated, &goal_subterms, deadline),
            (0, 0, None)
        );
        assert_eq!(
            goal_subterm_score(&Term::var(0), &goal_subterms, deadline),
            (0, 0, None)
        );
    }

    #[test]
    fn goal_subterm_unification_renames_variables_apart() {
        let mut symbols = SymbolTable::new();
        let f = symbols.intern("f");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let left = Term::app(f, vec![Term::var(0), a]);
        let right = Term::app(f, vec![b, Term::var(0)]);

        assert!(mrs_unify::unify(&left, &right).is_err());
        assert!(terms_unify_apart(&left, &right));
    }

    #[test]
    fn backward_goal_support_marks_major_and_minor_facts() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let implies = symbols.intern("implies");
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let mut ids = ClauseIdGen::new();
        let goal = Term::app(p, vec![a.clone()]);
        let major_formula = Term::app(implies, vec![b.clone(), goal.clone()]);
        let irrelevant_formula = Term::app(q, vec![b.clone()]);
        let major = input(
            &mut ids,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![major_formula.clone()],
            ))],
            "major",
        );
        let minor = input(
            &mut ids,
            vec![Literal::pos(Atom::pred(theorem, vec![b.clone()]))],
            "minor",
        );
        let irrelevant = input(
            &mut ids,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![irrelevant_formula.clone()],
            ))],
            "irrelevant",
        );
        let facts = [
            (major, major_formula),
            (minor, b.clone()),
            (irrelevant, irrelevant_formula),
        ]
        .into_iter()
        .enumerate()
        .map(|(age, (clause, formula))| QueuedFact {
            weight: term_nodes(&formula),
            goal_overlap: 0,
            age,
            use_count: 0,
            predicate: theorem,
            formula,
            clause,
        })
        .collect::<Vec<_>>();
        let shape = DetachmentShape {
            rule_index: 0,
            implication_literal: 0,
            antecedent_literal: 0,
            conclusion_literal: 0,
            implication_predicate: theorem,
            antecedent_predicate: theorem,
            conclusion_predicate: theorem,
            implication_functor: implies,
            is_negated_disjunction: false,
            flipped_operands: false,
        };
        let goal_terms = [goal.clone()];
        let deadline = Instant::now() + Duration::from_secs(1);
        let goal_subterms = collect_goal_subterms(&goal_terms, deadline);
        let (major_matches, minor_matches) =
            backward_goal_support_roles(&facts, &shape, &goal_subterms, deadline);

        assert_eq!(major_matches.get(&facts[0].clause.id), Some(&goal));
        assert_eq!(minor_matches.get(&facts[1].clause.id), Some(&b));
        assert!(!major_matches.contains_key(&facts[2].clause.id));
        assert!(!minor_matches.contains_key(&facts[2].clause.id));
    }

    #[test]
    fn hands_off_a_goal_relevant_lemma_with_strictly_replayable_ancestors() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let implies = symbols.intern("implies");
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let z = Term::constant(symbols.intern("z"));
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
        let fact_a = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(theorem, vec![a.clone()]))],
            "fact_a",
        );
        let implication = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![a, b.clone()])],
            ))],
            "fact_implication",
        );
        let distant_goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(
                theorem,
                vec![Term::app(implies, vec![b.clone(), z])],
            ))],
            ClauseSource::Input {
                name: "distant_goal".into(),
                role: "negated_conjecture".into(),
            },
        );
        let clauses = [
            rule.clone(),
            fact_a.clone(),
            implication.clone(),
            distant_goal.clone(),
        ];

        let mut handoff = LemmaHandoff::default();
        let mut telemetry = Telemetry::default();
        assert!(
            try_refutation_with_lemma_handoff(
                &clauses,
                &[],
                &mut id_gen,
                &symbols,
                Duration::from_secs(1),
                Limits {
                    max_facts: 100,
                    max_inferences: 1_000,
                    max_stored_opens: 0,
                },
                LemmaHandoffConfig {
                    max_lemmas: 5,
                    max_proof_nodes: 100,
                    postprocess_budget: Duration::from_millis(100),
                    schedule_deadline: Instant::now() + Duration::from_secs(2),
                },
                &mut handoff,
                &mut telemetry,
            )
            .is_none()
        );
        assert_eq!(telemetry.stop_reason, StopReason::FactsExhausted);
        let lemma = handoff
            .clauses
            .iter()
            .find(|clause| {
                theorem_literal(clause)
                    .is_some_and(|(_, predicate, formula)| predicate == theorem && formula == &b)
            })
            .expect("the derived theorem unit is handed to the portfolio");
        assert!(
            handoff.provenance.iter().any(|clause| matches!(
                clause.source,
                ClauseSource::Inference {
                    rule: "resolution",
                    ..
                }
            )),
            "the open resolution step needed to justify the lemma must travel with it"
        );

        // Model the next portfolio step: resolve the handed-off theorem unit
        // with a goal it actually closes. Its ancestry must remain available
        // and produce an ordinary, independently replayable resolution proof.
        let goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(theorem, vec![b]))],
            ClauseSource::Input {
                name: "goal_b".into(),
                role: "negated_conjecture".into(),
            },
        );
        let empty = resolve(lemma, &goal, &mut id_gen)
            .into_iter()
            .find(|clause| clause.literals.is_empty())
            .expect("handed-off lemma resolves with the later goal");
        let mut by_id: HashMap<_, _> = clauses
            .iter()
            .chain(&handoff.provenance)
            .chain(&handoff.clauses)
            .cloned()
            .map(|clause| (clause.id, clause))
            .collect();
        by_id.insert(goal.id, goal);
        by_id.insert(empty.id, empty.clone());
        let proof = collect_proof_dag(&empty, &by_id).expect("complete handoff ancestry");
        let tstp = format_tstp(&proof, &symbols);
        let problem = "cnf(condensed_detachment,axiom,~is_a_theorem(X)|is_a_theorem(Y)|~is_a_theorem(implies(X,Y))).\n\
            cnf(fact_a,axiom,is_a_theorem(a)).\n\
            cnf(fact_implication,axiom,is_a_theorem(implies(a,b))).\n\
            cnf(distant_goal,negated_conjecture,~is_a_theorem(implies(b,z))).\n\
            cnf(goal_b,negated_conjecture,~is_a_theorem(b)).\n";
        let parsed_problem = parse_tptp(problem).expect("problem parses");
        let parsed_proof = parse_tptp(&tstp).expect("handed-off proof parses");
        let verdict = verify_strict(
            &parsed_problem,
            &parsed_proof,
            VerificationLimits::default(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{verdict:#?}\n{tstp}");
    }
}

#[cfg(test)]
mod stored_open_tests {
    use super::*;
    use mrs_core::clause::ClauseSource;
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
    fn stored_open_step_yields_strictly_replayable_refutation() {
        let mut symbols = SymbolTable::new();
        let theorem = symbols.intern("is_a_theorem");
        let or = symbols.intern("or");
        let not = symbols.intern("not");
        let p = Term::constant(symbols.intern("p"));
        let q = Term::constant(symbols.intern("q"));
        let mut id_gen = ClauseIdGen::new();

        let rule = input(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(theorem, vec![Term::var(2)])),
                Literal::neg(Atom::pred(
                    theorem,
                    vec![Term::app(
                        or,
                        vec![Term::app(not, vec![Term::var(1)]), Term::var(2)],
                    )],
                )),
                Literal::neg(Atom::pred(theorem, vec![Term::var(1)])),
            ],
            "condensed_detachment",
        );
        let major = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                theorem,
                vec![Term::app(
                    or,
                    vec![Term::app(not, vec![p.clone()]), q.clone()],
                )],
            ))],
            "major",
        );
        let minor = input(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(theorem, vec![p.clone()]))],
            "minor",
        );
        let goal = Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(theorem, vec![q.clone()]))],
            ClauseSource::Input {
                name: "goal".into(),
                role: "negated_conjecture".into(),
            },
        );
        let clauses = [rule, major, minor, goal];

        let mut telemetry = Telemetry::default();
        let result = try_refutation_with_lemma_handoff(
            &clauses,
            &[],
            &mut id_gen,
            &symbols,
            Duration::from_secs(2),
            Limits {
                max_facts: 100,
                max_inferences: 10_000,
                max_stored_opens: 8,
            },
            LemmaHandoffConfig {
                max_lemmas: 0,
                max_proof_nodes: 0,
                postprocess_budget: Duration::ZERO,
                schedule_deadline: Instant::now(),
            },
            &mut LemmaHandoff::default(),
            &mut telemetry,
        );
        let Some(SearchResult::Refutation(_, tstp)) = result else {
            panic!("expected a refutation with retained open steps");
        };
        assert!(
            telemetry.stored_opens >= 1,
            "the open step must be retained"
        );

        let problem = "cnf(condensed_detachment,axiom,(is_a_theorem(X2)|~is_a_theorem(or(not(X1),X2))|~is_a_theorem(X1))).\n\
            cnf(major,axiom,is_a_theorem(or(not(p),q))).\n\
            cnf(minor,axiom,is_a_theorem(p)).\n\
            cnf(goal,negated_conjecture,~is_a_theorem(q)).\n";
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
