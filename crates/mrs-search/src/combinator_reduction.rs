//! Bounded, proof-producing applicative rewriting for combinator-shaped inputs.
//!
//! This diagnostic pre-pass recognizes unit equations whose left side is an
//! applicative redex and deliberately keeps the input orientation.  That is
//! useful for duplicating combinators such as `W x y = (x y) y`, which a
//! conventional KBO/LPO demodulation index cannot orient in either direction.
//!
//! Every rewrite is emitted as an ordinary demodulation node and every final
//! contradiction is checked by equality resolution.  Therefore a successful
//! pass is replayable by the normal proof kernel.  A timeout, exhausted bound,
//! or unrecognized input simply falls through to the regular portfolio.

use std::time::{Duration, Instant};

use mrs_calculus::equality::equality_resolve;
use mrs_calculus::resolution::resolve;
use mrs_core::clause::{Clause, ClauseId, ClauseIdGen, ClauseSource, Literal};
use mrs_core::display::DisplayWithSymbols;
use mrs_core::formula::Atom;
use mrs_core::term::Term;
use mrs_proof::tstp::format_tstp;
use mrs_unify::matching::match_term;

use crate::{HashMap, SearchResult};

pub const DEFAULT_BUDGET_MS: u64 = 500;
pub const DEFAULT_MAX_STEPS: usize = 2_000;
pub const DEFAULT_MAX_TERM_SIZE: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StopReason {
    #[default]
    NotRun,
    Refutation,
    NoFragment,
    NoGoals,
    Deadline,
    MaxSteps,
    Exhausted,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotRun => "not_run",
            Self::Refutation => "refutation",
            Self::NoFragment => "no_fragment",
            Self::NoGoals => "no_goals",
            Self::Deadline => "deadline",
            Self::MaxSteps => "max_steps",
            Self::Exhausted => "exhausted",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Limits {
    pub max_steps: usize,
    pub max_term_size: usize,
}

impl Limits {
    pub fn defaults() -> Self {
        Self {
            max_steps: DEFAULT_MAX_STEPS,
            max_term_size: DEFAULT_MAX_TERM_SIZE,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    pub shape_matched: bool,
    pub stop_reason: StopReason,
    pub rules: usize,
    pub candidate_goals: usize,
    pub rewrites: usize,
    pub elapsed_ms: u64,
}

#[derive(Clone)]
struct RewriteRule {
    clause: Clause,
    lhs: Term,
    rhs: Term,
}

pub fn try_refutation(
    clauses: &[Clause],
    provenance: &[Clause],
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    budget: Duration,
    limits: Limits,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    let started = Instant::now();
    let deadline = started + budget;
    if budget.is_zero() {
        telemetry.stop_reason = StopReason::Deadline;
        return None;
    }

    let rules: Vec<_> = clauses.iter().filter_map(applicative_rule).collect();
    telemetry.rules = rules.len();
    if rules.is_empty() {
        telemetry.stop_reason = StopReason::NoFragment;
        telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
        return None;
    }
    telemetry.shape_matched = true;

    let negative_units: Vec<_> = clauses
        .iter()
        .filter(|clause| clause.literals.len() == 1 && !clause.literals[0].is_positive())
        .filter(|clause| matches!(clause.literals[0].atom, Atom::Pred(..)))
        .collect();
    if negative_units.is_empty() {
        telemetry.stop_reason = StopReason::NoGoals;
        telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
        return None;
    }

    let mut by_id: HashMap<ClauseId, Clause> = HashMap::default();
    for clause in clauses.iter().chain(provenance) {
        by_id.entry(clause.id).or_insert_with(|| clause.clone());
    }

    let mut candidates = Vec::new();
    for goal in negative_units {
        for clause in clauses {
            if Instant::now() >= deadline {
                return finish(None, started, StopReason::Deadline, telemetry);
            }
            for derived in resolve(goal, clause, id_gen) {
                if is_unit_disequality(&derived) {
                    by_id.insert(derived.id, derived.clone());
                    candidates.push(derived);
                }
            }
        }
    }
    telemetry.candidate_goals = candidates.len();
    if candidates.is_empty() {
        return finish(None, started, StopReason::NoGoals, telemetry);
    }

    if let Some(result) = close_unit_equalities(
        clauses,
        &candidates,
        &mut by_id,
        id_gen,
        symbols,
        deadline,
        limits.max_steps,
        limits.max_term_size,
        telemetry,
    ) {
        return Some(result);
    }

    for mut goal in candidates {
        let mut rewrite_left_next = true;
        while let Some((left, right)) = unit_disequality(&goal) {
            if Instant::now() >= deadline {
                return finish(None, started, StopReason::Deadline, telemetry);
            }
            if telemetry.rewrites >= limits.max_steps {
                return finish(None, started, StopReason::MaxSteps, telemetry);
            }

            let left_rewrite = || rewrite_once(left, &rules, limits.max_term_size);
            let right_rewrite = || rewrite_once(right, &rules, limits.max_term_size);
            let rewrote = if rewrite_left_next {
                left_rewrite()
                    .map(|(term, rule)| (term, right.clone(), rule))
                    .or_else(|| right_rewrite().map(|(term, rule)| (left.clone(), term, rule)))
            } else {
                right_rewrite()
                    .map(|(term, rule)| (left.clone(), term, rule))
                    .or_else(|| left_rewrite().map(|(term, rule)| (term, right.clone(), rule)))
            };

            let Some((new_left, new_right, rule)) = rewrote else {
                break;
            };
            let derived = Clause::new_avatar(
                id_gen.next(),
                vec![Literal::neg(Atom::Eq(new_left, new_right))],
                ClauseSource::Inference {
                    rule: "demodulation",
                    parents: vec![goal.id, rule.clause.id].into(),
                },
                Vec::new(),
            );
            telemetry.rewrites += 1;
            rewrite_left_next = !rewrite_left_next;
            if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0")
                && telemetry.rewrites <= 50
            {
                eprintln!(
                    "% combinator rewrite n={} equation={}",
                    telemetry.rewrites,
                    derived.literals[0].atom.display(symbols),
                );
            }
            by_id.insert(derived.id, derived.clone());
            goal = derived;
        }

        for empty in equality_resolve(&goal, id_gen) {
            if !empty.is_empty() {
                continue;
            }
            by_id.insert(empty.id, empty.clone());
            let Some(proof) = collect_proof_dag(&empty, &by_id) else {
                continue;
            };
            let tstp = format_tstp(&proof, symbols);
            if tstp.is_empty() {
                continue;
            }
            telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
            telemetry.stop_reason = StopReason::Refutation;
            return Some(SearchResult::Refutation(empty.id, tstp));
        }
    }

    finish(None, started, StopReason::Exhausted, telemetry)
}

fn finish(
    result: Option<SearchResult>,
    started: Instant,
    reason: StopReason,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    telemetry.elapsed_ms = started.elapsed().as_millis() as u64;
    telemetry.stop_reason = reason;
    result
}

fn applicative_rule(clause: &Clause) -> Option<RewriteRule> {
    if !clause.avatar.is_empty() || clause.literals.len() != 1 {
        return None;
    }
    let literal = &clause.literals[0];
    if !literal.is_positive() {
        return None;
    }
    let Atom::Eq(lhs, rhs) = &literal.atom else {
        return None;
    };
    let Term::App(app, lhs_args) = lhs else {
        return None;
    };
    if lhs_args.len() != 2
        || !matches!(rhs, Term::App(rhs_app, rhs_args) if rhs_app == app && rhs_args.len() == 2)
    {
        return None;
    }
    if !left_spine_has_constant(lhs) || lhs.size() < 4 || rhs.size() < 3 {
        return None;
    }
    let lhs_vars = lhs.free_vars();
    if !rhs.free_vars().is_subset(&lhs_vars) {
        return None;
    }
    Some(RewriteRule {
        clause: clause.clone(),
        lhs: lhs.clone(),
        rhs: rhs.clone(),
    })
}

fn left_spine_has_constant(term: &Term) -> bool {
    match term {
        Term::Var(_) => false,
        Term::App(_, args) if args.is_empty() => true,
        Term::App(_, args) => args.first().is_some_and(left_spine_has_constant),
    }
}

fn is_unit_disequality(clause: &Clause) -> bool {
    clause.literals.len() == 1
        && !clause.literals[0].is_positive()
        && matches!(clause.literals[0].atom, Atom::Eq(_, _))
}

fn unit_disequality(clause: &Clause) -> Option<(&Term, &Term)> {
    let literal = clause.literals.first()?;
    if clause.literals.len() != 1 || literal.is_positive() {
        return None;
    }
    let Atom::Eq(left, right) = &literal.atom else {
        return None;
    };
    Some((left, right))
}

fn rewrite_once(
    term: &Term,
    rules: &[RewriteRule],
    max_size: usize,
) -> Option<(Term, RewriteRule)> {
    for position in term.non_variable_positions() {
        let Some(target) = term.subterm_at(&position) else {
            continue;
        };
        let target_max = target.free_vars().into_iter().max().unwrap_or(0);
        for rule in rules {
            let offset = target_max + 1;
            let pattern = shift_term(&rule.lhs, offset);
            let Ok(substitution) = match_term(&pattern, target) else {
                continue;
            };
            let replacement = substitution.apply_term(&shift_term(&rule.rhs, offset));
            let rewritten = term.replace_at(&position, &replacement);
            if rewritten.size() <= max_size {
                return Some((rewritten, rule.clone()));
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn close_unit_equalities(
    clauses: &[Clause],
    goals: &[Clause],
    by_id: &mut HashMap<ClauseId, Clause>,
    id_gen: &mut ClauseIdGen,
    symbols: &mrs_core::SymbolTable,
    deadline: Instant,
    max_steps: usize,
    max_term_size: usize,
    telemetry: &mut Telemetry,
) -> Option<SearchResult> {
    let mut pending = Vec::new();
    let mut active: Vec<Clause> = Vec::new();
    let mut seen = crate::HashSet::default();
    for clause in clauses
        .iter()
        .filter(|clause| is_unit_positive_equality(clause))
    {
        if insert_equation(clause.clone(), &mut pending, &mut seen) {
            telemetry.rewrites += 1;
        }
    }

    while !pending.is_empty() {
        if Instant::now() >= deadline {
            telemetry.stop_reason = StopReason::Deadline;
            return None;
        }
        if telemetry.rewrites >= max_steps {
            telemetry.stop_reason = StopReason::MaxSteps;
            return None;
        }
        let best = pending
            .iter()
            .enumerate()
            .min_by_key(|(index, clause)| (equation_priority(clause, goals), *index))
            .map(|(index, _)| index)?;
        let given = pending.remove(best);
        for goal in goals {
            for empty in resolve(&given, goal, id_gen) {
                if empty.is_empty() {
                    by_id.insert(empty.id, empty.clone());
                    let proof = collect_proof_dag(&empty, by_id)?;
                    let tstp = format_tstp(&proof, symbols);
                    if !tstp.is_empty() {
                        return Some(SearchResult::Refutation(empty.id, tstp));
                    }
                }
            }
        }

        for partner in &active {
            for derived in superpose_unit(&given, partner, id_gen, max_term_size)
                .into_iter()
                .chain(superpose_unit(partner, &given, id_gen, max_term_size))
            {
                if Instant::now() >= deadline {
                    telemetry.stop_reason = StopReason::Deadline;
                    return None;
                }
                by_id.insert(derived.id, derived.clone());
                if insert_equation(derived.clone(), &mut pending, &mut seen) {
                    telemetry.rewrites += 1;
                    if std::env::var("MRS_COMBINATOR_TRACE").is_ok_and(|value| value != "0")
                        && telemetry.rewrites <= 100
                    {
                        eprintln!(
                            "% combinator equation n={} weight={} equation={}",
                            telemetry.rewrites,
                            equation_weight(&derived),
                            derived.literals[0].atom.display(symbols),
                        );
                    }
                }
            }
        }
        for derived in superpose_unit(&given, &given, id_gen, max_term_size) {
            by_id.insert(derived.id, derived.clone());
            if insert_equation(derived, &mut pending, &mut seen) {
                telemetry.rewrites += 1;
            }
        }
        active.push(given);
    }
    None
}

fn is_unit_positive_equality(clause: &Clause) -> bool {
    clause.literals.len() == 1
        && clause.literals[0].is_positive()
        && matches!(clause.literals[0].atom, Atom::Eq(_, _))
}

fn unit_equality(clause: &Clause) -> Option<(&Term, &Term)> {
    if !is_unit_positive_equality(clause) {
        return None;
    }
    let Atom::Eq(left, right) = &clause.literals[0].atom else {
        return None;
    };
    Some((left, right))
}

fn equation_weight(clause: &Clause) -> usize {
    unit_equality(clause)
        .map(|(left, right)| left.size() + right.size())
        .unwrap_or(usize::MAX)
}

fn equation_priority(clause: &Clause, goals: &[Clause]) -> (usize, usize) {
    let Some((left, right)) = unit_equality(clause) else {
        return (usize::MAX, usize::MAX);
    };
    let goal_var_max = goals
        .iter()
        .flat_map(Clause::free_vars)
        .max()
        .map_or(0, |var| var + 1);
    let shifted_left = shift_term(left, goal_var_max);
    let shifted_right = shift_term(right, goal_var_max);
    let mut hits = 0usize;
    let mut largest = 0usize;
    for goal in goals {
        let Some((goal_left, goal_right)) = unit_disequality(goal) else {
            continue;
        };
        for goal_term in [goal_left, goal_right] {
            for position in goal_term.non_variable_positions() {
                let Some(subterm) = goal_term.subterm_at(&position) else {
                    continue;
                };
                for candidate in [&shifted_left, &shifted_right] {
                    if mrs_unify::unify(candidate, subterm).is_ok() {
                        hits += 1;
                        largest = largest.max(candidate.size());
                    }
                }
            }
        }
    }
    (
        equation_weight(clause).saturating_sub(hits.saturating_mul(4) + largest),
        equation_weight(clause),
    )
}

fn insert_equation(
    clause: Clause,
    pending: &mut Vec<Clause>,
    seen: &mut crate::HashSet<String>,
) -> bool {
    if !is_unit_positive_equality(&clause) {
        return false;
    }
    let key = canonical_equation_key(&clause);
    if !seen.insert(key) {
        return false;
    }
    pending.push(clause);
    true
}

fn superpose_unit(
    rule: &Clause,
    target: &Clause,
    id_gen: &mut ClauseIdGen,
    max_term_size: usize,
) -> Vec<Clause> {
    let Some((rule_left, rule_right)) = unit_equality(rule) else {
        return Vec::new();
    };
    let Some((target_left, target_right)) = unit_equality(target) else {
        return Vec::new();
    };
    let offset = target
        .free_vars()
        .into_iter()
        .max()
        .map_or(0, |var| var + 1);
    let target_terms = [(target_left, false), (target_right, true)];
    let mut results = Vec::new();
    for (unshifted_from, unshifted_to) in [(rule_left, rule_right), (rule_right, rule_left)] {
        if matches!(unshifted_from, Term::Var(_)) {
            continue;
        }
        let from = shift_term(unshifted_from, offset);
        let to = shift_term(unshifted_to, offset);
        for (base, on_right) in target_terms {
            for position in base.non_variable_positions() {
                let Some(subterm) = base.subterm_at(&position) else {
                    continue;
                };
                let Ok(substitution) = mrs_unify::unify(&from, subterm) else {
                    continue;
                };
                let replacement = substitution.apply_term(&to);
                let rewritten = base.replace_at(&position, &replacement);
                if rewritten.size() > max_term_size {
                    continue;
                }
                let (left, right) = if on_right {
                    (substitution.apply_term(target_left), rewritten)
                } else {
                    (rewritten, substitution.apply_term(target_right))
                };
                if left == right || left.size() + right.size() > max_term_size.saturating_mul(2) {
                    continue;
                }
                results.push(Clause::new(
                    id_gen.next(),
                    vec![Literal::pos(Atom::Eq(left, right))],
                    ClauseSource::Inference {
                        rule: "superposition",
                        parents: vec![rule.id, target.id].into(),
                    },
                ));
            }
        }
    }
    results
}

fn canonical_equation_key(clause: &Clause) -> String {
    let Some((left, right)) = unit_equality(clause) else {
        return String::new();
    };
    let mut vars = HashMap::default();
    let left = canonical_term(left, &mut vars);
    let right = canonical_term(right, &mut vars);
    format!("{left}={right}")
}

fn canonical_term(term: &Term, vars: &mut HashMap<u32, u32>) -> String {
    match term {
        Term::Var(var) => {
            let next = vars.len() as u32;
            format!("X{}", *vars.entry(*var).or_insert(next))
        }
        Term::App(symbol, args) if args.is_empty() => format!("f{}", symbol.index()),
        Term::App(symbol, args) => format!(
            "f{}({})",
            symbol.index(),
            args.iter()
                .map(|arg| canonical_term(arg, vars))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn shift_term(term: &Term, offset: u32) -> Term {
    match term {
        Term::Var(var) => Term::Var(var + offset),
        Term::App(symbol, args) => Term::App(
            *symbol,
            args.iter().map(|arg| shift_term(arg, offset)).collect(),
        ),
    }
}

fn collect_proof_dag(root: &Clause, by_id: &HashMap<ClauseId, Clause>) -> Option<Vec<Clause>> {
    let mut stack = vec![root.id];
    let mut seen = std::collections::HashSet::new();
    let mut proof = Vec::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        let clause = by_id.get(&id)?;
        proof.push(clause.clone());
        if let ClauseSource::Inference { parents, .. } = &clause.source {
            stack.extend(parents.iter().copied());
        }
    }
    proof.sort_by_key(|clause| clause.id.0);
    Some(proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::SymbolTable;

    fn w_rule(symbols: &mut SymbolTable, id_gen: &mut ClauseIdGen) -> (Clause, mrs_core::SymbolId) {
        let apply = symbols.intern("apply");
        let w = symbols.intern("w");
        let left = Term::app(
            apply,
            vec![
                Term::app(apply, vec![Term::constant(w), Term::var(0)]),
                Term::var(1),
            ],
        );
        let right = Term::app(
            apply,
            vec![
                Term::app(apply, vec![Term::var(0), Term::var(1)]),
                Term::var(1),
            ],
        );
        (
            Clause::new(
                id_gen.next(),
                vec![Literal::pos(Atom::Eq(left, right))],
                ClauseSource::Input {
                    name: "w_definition".into(),
                    role: "axiom".into(),
                },
            ),
            apply,
        )
    }

    #[test]
    fn recognizes_applicative_duplicating_rule() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let (rule, _) = w_rule(&mut symbols, &mut id_gen);
        assert!(applicative_rule(&rule).is_some());
    }

    #[test]
    fn rewrites_w_redex_without_ordering() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let (clause, apply) = w_rule(&mut symbols, &mut id_gen);
        let rule = applicative_rule(&clause).unwrap();
        let a = Term::constant(symbols.intern("a"));
        let b = Term::constant(symbols.intern("b"));
        let w = Term::constant(symbols.intern("w"));
        let redex = Term::app(apply, vec![Term::app(apply, vec![w, a.clone()]), b.clone()]);
        let expected = Term::app(apply, vec![Term::app(apply, vec![a, b.clone()]), b]);

        let (rewritten, _) = rewrite_once(&redex, &[rule], 128).unwrap();
        assert_eq!(rewritten, expected);
    }

    #[test]
    fn canonical_equation_key_ignores_variable_names() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        let (first, apply) = w_rule(&mut symbols, &mut id_gen);
        let w = symbols.intern("w");
        let renamed = Clause::new(
            id_gen.next(),
            vec![Literal::pos(Atom::Eq(
                Term::app(
                    apply,
                    vec![
                        Term::app(apply, vec![Term::constant(w), Term::var(7)]),
                        Term::var(8),
                    ],
                ),
                Term::app(
                    apply,
                    vec![
                        Term::app(apply, vec![Term::var(7), Term::var(8)]),
                        Term::var(8),
                    ],
                ),
            ))],
            ClauseSource::Input {
                name: "renamed_w".into(),
                role: "axiom".into(),
            },
        );
        assert_eq!(
            canonical_equation_key(&first),
            canonical_equation_key(&renamed)
        );
    }
}
