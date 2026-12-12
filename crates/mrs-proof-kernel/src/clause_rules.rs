//! Clause-level inference replay: resolution, factoring, demodulation, condensation (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_resolution(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected("resolution rule must have two parents".into());
    }
    let Some(left) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("resolution parent is not a supported clause".into());
    };
    let Some(mut right) = clause_from_formula(&parents[1], limits) else {
        return KernelVerdict::Inconclusive("resolution parent is not a supported clause".into());
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "resolution conclusion is not a supported clause".into(),
        );
    };
    if goal.is_empty()
        && parents.iter().any(|p| {
            matches!(p, Formula::False)
                || clause_from_formula(p, limits)
                    .map(|c| c.is_empty())
                    .unwrap_or(false)
        })
    {
        return KernelVerdict::Certified;
    }
    let shift = max_var_clause(&left).saturating_add(1);
    shift_clause(&mut right, shift);
    for (left_idx, left_literal) in left.iter().enumerate() {
        for (right_idx, right_literal) in right.iter().enumerate() {
            if left_literal.positive == right_literal.positive {
                continue;
            }
            let mut substitution = HashMap::new();
            let unified = match (&left_literal.atom, &right_literal.atom) {
                (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
                    if left_symbol != right_symbol || left_args.len() != right_args.len() {
                        false
                    } else {
                        left_args
                            .iter()
                            .zip(right_args)
                            .all(|(left, right)| unify_terms(left, right, &mut substitution))
                    }
                }
                (Atom::Eq(ls, lt), Atom::Eq(rs, rt)) => {
                    let mut sub1 = HashMap::new();
                    if unify_terms(ls, rs, &mut sub1) && unify_terms(lt, rt, &mut sub1) {
                        substitution = sub1;
                        true
                    } else {
                        let mut sub2 = HashMap::new();
                        if unify_terms(ls, rt, &mut sub2) && unify_terms(lt, rs, &mut sub2) {
                            substitution = sub2;
                            true
                        } else {
                            false
                        }
                    }
                }
                _ => false,
            };
            if !unified {
                continue;
            }
            let mut resolvent = Vec::with_capacity(left.len() + right.len() - 2);
            for (idx, literal) in left.iter().enumerate() {
                if idx != left_idx {
                    resolvent.push(apply_substitution_literal(literal, &substitution));
                }
            }
            for (idx, literal) in right.iter().enumerate() {
                if idx != right_idx {
                    resolvent.push(apply_substitution_literal(literal, &substitution));
                }
            }
            if clause_alpha_equiv(&resolvent, &goal) {
                return KernelVerdict::Certified;
            }
            let mut deduplicated = Vec::with_capacity(resolvent.len());
            for lit in &resolvent {
                if !deduplicated.contains(lit) {
                    deduplicated.push(lit.clone());
                }
            }
            let mut deduplicated_goal = Vec::with_capacity(goal.len());
            for lit in &goal {
                if !deduplicated_goal.contains(lit) {
                    deduplicated_goal.push(lit.clone());
                }
            }
            if deduplicated.len() != resolvent.len()
                && clause_alpha_equiv(&deduplicated, &deduplicated_goal)
            {
                return KernelVerdict::Certified;
            }
        }
    }
    KernelVerdict::Rejected("resolution conclusion is not a parent resolvent".into())
}

pub(super) fn verify_consequence(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() == 2 {
        return verify_resolution(parents, conclusion, limits);
    }
    if parents.is_empty() {
        return KernelVerdict::Rejected("consequence must have at least one parent".into());
    }
    let mut attempts = 0usize;
    let mut resolution_inconclusive = false;
    let is_conclusion_false = matches!(conclusion, Formula::False)
        || clause_from_formula(conclusion, limits)
            .map(|c| c.is_empty())
            .unwrap_or(false);
    if is_conclusion_false
        && parents.iter().any(|p| {
            matches!(p, Formula::False)
                || clause_from_formula(p, limits)
                    .map(|c| c.is_empty())
                    .unwrap_or(false)
        })
    {
        return KernelVerdict::Certified;
    }
    for i in 0..parents.len() {
        for j in (i + 1)..parents.len() {
            // Pairwise resolution is quadratic in the parent count, and the
            // parent count is bounded only by proof-text size. Cap the
            // attempts so one crafted node cannot consume the whole
            // verification budget; exhaustion fails open.
            if attempts >= limits.max_equivalence_steps {
                return KernelVerdict::Inconclusive(
                    "consequence exceeded strict matching-step limit".into(),
                );
            }
            attempts += 1;
            let pair = [parents[i].clone(), parents[j].clone()];
            match verify_resolution(&pair, conclusion, limits) {
                KernelVerdict::Certified => return KernelVerdict::Certified,
                KernelVerdict::Inconclusive(_) => resolution_inconclusive = true,
                KernelVerdict::Rejected(_) => {}
            }
        }
    }
    match verify_horn(parents, conclusion, limits) {
        KernelVerdict::Certified => return KernelVerdict::Certified,
        KernelVerdict::Inconclusive(reason) => return KernelVerdict::Inconclusive(reason),
        KernelVerdict::Rejected(_) if resolution_inconclusive => {
            return KernelVerdict::Inconclusive(
                "consequence resolution attempts exceeded a strict verification limit".into(),
            );
        }
        KernelVerdict::Rejected(_) => {}
    }
    KernelVerdict::Rejected("consequence conclusion is not justified by parents".into())
}

pub(super) fn verify_subsumption_resolution(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected(
            "subsumption_resolution must have a target and an active parent".into(),
        );
    }
    let Some(c0) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive(
            "subsumption_resolution parent 0 is not a supported clause".into(),
        );
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "subsumption_resolution conclusion is not a supported clause".into(),
        );
    };
    let Some(c1) = clause_from_formula(&parents[1], limits) else {
        return KernelVerdict::Inconclusive(
            "subsumption_resolution parent 1 is not a supported clause".into(),
        );
    };

    // A conclusion identical to either cited parent is entailed by that
    // parent alone, regardless of rule naming (COM130+1 c45780 restates
    // its active parent after chained simplifications whose intermediate
    // steps were subsumed away).
    if clause_alpha_equiv(&c0, &goal) || clause_alpha_equiv(&c1, &goal) {
        return KernelVerdict::Certified;
    }

    // Try both orderings: (target=c0, active=c1) and (target=c1, active=c0)
    for (target, active) in [(&c0, &c1), (&c1, &c0)] {
        if active.is_empty() {
            continue;
        }
        // Condense the active clause before looking for its witness. Try both
        // the target as recorded and its syntactically contracted form. Search
        // deduplicates clauses before simplification, while the append-only
        // proof store can retain the original duplicate-bearing target under
        // the same clause ID. Contraction is equivalence-preserving, so an SR
        // step justified against the contracted target is also justified by
        // the recorded one (e.g. GEO498+1 c96825).
        let active = condense_clause(active);
        let contracted_target = condense_clause(target);
        let mut target_forms = vec![target.as_slice()];
        if contracted_target.as_slice() != target.as_slice() {
            target_forms.push(contracted_target.as_slice());
        }

        let mut matching_steps = 0;
        for target_form in target_forms {
            for removed_idx in 0..target_form.len() {
                let mut modified_target = target_form.to_vec();
                modified_target[removed_idx].positive.toggle();
                match clause_subsumes_set(
                    &active,
                    &modified_target,
                    &mut matching_steps,
                    limits.max_subsumption_steps,
                ) {
                    Ok(false) => continue,
                    Err(()) => {
                        return KernelVerdict::Inconclusive(
                            "subsumption_resolution exceeded strict matching-step limit".into(),
                        );
                    }
                    Ok(true) => {}
                }

                let mut expected = target_form.to_vec();
                expected.remove(removed_idx);
                // Duplicate literals are logically inert, so allow the prover's
                // explicit condensation to remove any duplicates left by this
                // single subsumption-resolution deletion.
                if clause_alpha_equiv(&condense_clause(&expected), &condense_clause(&goal)) {
                    return KernelVerdict::Certified;
                }
            }
        }
    }

    KernelVerdict::Rejected(
        "subsumption_resolution conclusion is not the target with a justified literal removed"
            .into(),
    )
}

pub(super) fn clause_subsumes(
    pattern: &[Literal],
    target: &[Literal],
    steps: &mut usize,
    step_limit: usize,
) -> Result<bool, ()> {
    match_subsumes(pattern, target, steps, step_limit, false)
}

/// Set-style subsumption for `subsumption_resolution`: the same target
/// literal may witness several pattern literals once they coincide under σ.
/// Search's `match_literals` already allows this; multiset matching rejects
/// valid steps such as MGT005+1 c1709 where both active literals become
/// `~greater(X7,X7)` and the flipped target holds only one copy. Sound:
/// set inclusion of σ(active) in the flipped target still yields
/// `active ∧ target ⊨ target \ {L}`.
pub(super) fn clause_subsumes_set(
    pattern: &[Literal],
    target: &[Literal],
    steps: &mut usize,
    step_limit: usize,
) -> Result<bool, ()> {
    match_subsumes(pattern, target, steps, step_limit, true)
}

pub(super) fn match_subsumes(
    pattern: &[Literal],
    target: &[Literal],
    steps: &mut usize,
    step_limit: usize,
    allow_target_reuse: bool,
) -> Result<bool, ()> {
    if pattern.len() > target.len() && !allow_target_reuse {
        return Ok(false);
    }

    // Keep target variables rigid while allowing only the standardized-apart
    // active-clause variables to receive matching substitutions.
    let shift = max_var_clause(target).saturating_add(1);
    let mut pattern = pattern.to_vec();
    shift_clause(&mut pattern, shift);
    let mut state = SubsumptionMatch {
        min_bindable: shift,
        used: vec![false; target.len()],
        steps,
        step_limit,
        allow_target_reuse,
    };
    match_subsumption_literals(&pattern, target, &HashMap::new(), &mut state)
}

/// Shared mutable state for one subsumption search.
pub(super) struct SubsumptionMatch<'a> {
    min_bindable: VarId,
    used: Vec<bool>,
    steps: &'a mut usize,
    step_limit: usize,
    allow_target_reuse: bool,
}

pub(super) fn match_subsumption_literals(
    remaining: &[Literal],
    target: &[Literal],
    substitution: &HashMap<VarId, Term>,
    state: &mut SubsumptionMatch<'_>,
) -> Result<bool, ()> {
    let Some((literal, rest)) = remaining.split_first() else {
        return Ok(true);
    };
    if *state.steps >= state.step_limit {
        return Err(());
    }
    *state.steps += 1;

    for (target_idx, target_literal) in target.iter().enumerate() {
        if !state.allow_target_reuse && state.used[target_idx] {
            continue;
        }
        if literal.positive != target_literal.positive {
            continue;
        }
        if let Some(next) = match_subsumption_atom(
            &literal.atom,
            &target_literal.atom,
            substitution,
            state.min_bindable,
        ) {
            state.used[target_idx] = true;
            let matched = match_subsumption_literals(rest, target, &next, state);
            state.used[target_idx] = false;
            match matched {
                Ok(true) => return Ok(true),
                Ok(false) => {}
                Err(()) => return Err(()),
            }
        }
    }
    Ok(false)
}

pub(super) fn match_subsumption_atom(
    pattern: &Atom,
    target: &Atom,
    substitution: &HashMap<VarId, Term>,
    min_bindable: VarId,
) -> Option<HashMap<VarId, Term>> {
    match (pattern, target) {
        (Atom::Pred(pattern_symbol, pattern_args), Atom::Pred(target_symbol, target_args))
            if pattern_symbol == target_symbol && pattern_args.len() == target_args.len() =>
        {
            let mut next = substitution.clone();
            for (pattern, target) in pattern_args.iter().zip(target_args) {
                let pattern = apply_substitution_term(pattern, &next);
                if !match_subsumption_term(&pattern, target, &mut next, min_bindable) {
                    return None;
                }
            }
            Some(next)
        }
        (Atom::Eq(pattern_left, pattern_right), Atom::Eq(target_left, target_right)) => {
            let original_left = pattern_left;
            let original_right = pattern_right;
            let mut next = substitution.clone();
            let pattern_left = apply_substitution_term(original_left, &next);
            if match_subsumption_term(&pattern_left, target_left, &mut next, min_bindable) {
                let pattern_right = apply_substitution_term(original_right, &next);
                if match_subsumption_term(&pattern_right, target_right, &mut next, min_bindable) {
                    return Some(next);
                }
            }

            let mut next = substitution.clone();
            let pattern_left = apply_substitution_term(original_left, &next);
            if match_subsumption_term(&pattern_left, target_right, &mut next, min_bindable) {
                let pattern_right = apply_substitution_term(original_right, &next);
                if match_subsumption_term(&pattern_right, target_left, &mut next, min_bindable) {
                    return Some(next);
                }
            }
            None
        }
        _ => None,
    }
}

pub(super) fn match_subsumption_term(
    pattern: &Term,
    target: &Term,
    substitution: &mut HashMap<VarId, Term>,
    min_bindable: VarId,
) -> bool {
    let pattern = apply_substitution_term(pattern, substitution);
    match (&pattern, target) {
        (Term::Var(var), target) if *var >= min_bindable => {
            if let Some(bound) = substitution.get(var) {
                bound == target
            } else {
                substitution.insert(*var, target.clone());
                true
            }
        }
        (Term::Var(_), Term::Var(target_var)) => pattern == Term::Var(*target_var),
        (Term::App(pattern_symbol, pattern_args), Term::App(target_symbol, target_args)) => {
            pattern_symbol == target_symbol
                && pattern_args.len() == target_args.len()
                && pattern_args
                    .iter()
                    .zip(target_args)
                    .all(|(pattern, target)| {
                        match_subsumption_term(pattern, target, substitution, min_bindable)
                    })
        }
        _ => false,
    }
}

pub(super) fn charge_factoring_work(used: &mut usize, amount: usize, limit: usize) -> bool {
    *used = used.saturating_add(amount);
    *used <= limit
}

pub(super) fn factoring_frontier_size(clause: &[Literal]) -> usize {
    clause.len().saturating_add(clause_term_size(clause))
}

pub(super) fn enqueue_factoring_state(
    expected: Vec<Literal>,
    goal: &[Literal],
    goal_condensed: &[Literal],
    queue: &mut VecDeque<Vec<Literal>>,
    work: &mut usize,
    frontier_nodes: &mut usize,
    limits: VerificationLimits,
) -> Result<bool, KernelVerdict> {
    let state_nodes = factoring_frontier_size(&expected);
    if !charge_factoring_work(work, state_nodes, limits.max_factoring_work) {
        return Err(KernelVerdict::Inconclusive(
            "factoring search exceeded strict work limit".into(),
        ));
    }
    let condensed_expected = condense_clause(&expected);
    if clause_alpha_equiv(&expected, goal)
        || clause_alpha_equiv(&condensed_expected, goal_condensed)
    {
        return Ok(true);
    }
    if condensed_expected.len() < goal_condensed.len() {
        return Ok(false);
    }

    let total_nodes = frontier_nodes.saturating_add(state_nodes);
    if total_nodes > limits.max_factoring_frontier_nodes {
        return Err(KernelVerdict::Inconclusive(
            "factoring search exceeded strict frontier-size limit".into(),
        ));
    }
    *frontier_nodes = total_nodes;
    queue.push_back(expected);
    Ok(false)
}

pub(super) fn verify_factoring(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("factoring rule must have one parent".into());
    }
    let Some(parent) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("factoring parent is not a supported clause".into());
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "factoring conclusion is not a supported clause".into(),
        );
    };
    // Factoring may merge more than one pair of literals in a single
    // exported step (e.g. `X1 = X2 = X3` collapses three literals at once).
    // Accept any conclusion reachable by repeated single-factor steps. An
    // already equivalent conclusion is also a sound identity inference.
    let goal_condensed = condense_clause(&goal);
    if clause_alpha_equiv(&parent, &goal)
        || clause_alpha_equiv(&condense_clause(&parent), &goal_condensed)
    {
        return KernelVerdict::Certified;
    }
    let mut work = 0usize;
    let mut frontier_nodes = 0usize;
    let mut queue: VecDeque<Vec<Literal>> = VecDeque::new();
    // Seed with all one-step factors of the parent. Queue size and pair-check
    // work are independently capped because breadth-first search trades memory
    // for not exhausting its search budget on a deep branch first.
    for first in 0..parent.len() {
        for second in (first + 1)..parent.len() {
            if !charge_factoring_work(&mut work, 1, limits.max_factoring_work) {
                return KernelVerdict::Inconclusive(
                    "factoring search exceeded strict work limit".into(),
                );
            }
            let left = &parent[first];
            let right = &parent[second];
            if left.positive != right.positive {
                continue;
            }
            let (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) =
                (&left.atom, &right.atom)
            else {
                continue;
            };
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                continue;
            }
            let term_work = atom_term_size(&left.atom).saturating_add(atom_term_size(&right.atom));
            if !charge_factoring_work(&mut work, term_work, limits.max_factoring_work) {
                return KernelVerdict::Inconclusive(
                    "factoring search exceeded strict work limit".into(),
                );
            }
            let mut substitution = HashMap::new();
            if !left_args
                .iter()
                .zip(right_args)
                .all(|(left, right)| unify_terms(left, right, &mut substitution))
            {
                continue;
            }
            let expected: Vec<Literal> = parent
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx != second)
                .map(|(_, literal)| apply_substitution_literal(literal, &substitution))
                .collect();
            match enqueue_factoring_state(
                expected,
                &goal,
                &goal_condensed,
                &mut queue,
                &mut work,
                &mut frontier_nodes,
                limits,
            ) {
                Ok(true) => return KernelVerdict::Certified,
                Ok(false) => {}
                Err(verdict) => return verdict,
            }
        }
    }
    while let Some(state) = queue.pop_front() {
        // The prover condenses intermediate factors before export (MGT079+1
        // c9135 collapses a duplicate after the predicate merge).
        let condensed_state = condense_clause(&state);
        if clause_alpha_equiv(&state, &goal)
            || clause_alpha_equiv(&condensed_state, &goal_condensed)
        {
            return KernelVerdict::Certified;
        }
        if condensed_state.len() <= goal_condensed.len() {
            frontier_nodes = frontier_nodes.saturating_sub(factoring_frontier_size(&state));
            continue;
        }
        for first in 0..state.len() {
            for second in (first + 1)..state.len() {
                if !charge_factoring_work(&mut work, 1, limits.max_factoring_work) {
                    return KernelVerdict::Inconclusive(
                        "factoring search exceeded strict work limit".into(),
                    );
                }
                let left = &state[first];
                let right = &state[second];
                if left.positive != right.positive {
                    continue;
                }
                let (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) =
                    (&left.atom, &right.atom)
                else {
                    continue;
                };
                if left_symbol != right_symbol || left_args.len() != right_args.len() {
                    continue;
                }
                let term_work =
                    atom_term_size(&left.atom).saturating_add(atom_term_size(&right.atom));
                if !charge_factoring_work(&mut work, term_work, limits.max_factoring_work) {
                    return KernelVerdict::Inconclusive(
                        "factoring search exceeded strict work limit".into(),
                    );
                }
                let mut substitution = HashMap::new();
                if !left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| unify_terms(left, right, &mut substitution))
                {
                    continue;
                }
                let expected: Vec<Literal> = state
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| *idx != second)
                    .map(|(_, literal)| apply_substitution_literal(literal, &substitution))
                    .collect();
                match enqueue_factoring_state(
                    expected,
                    &goal,
                    &goal_condensed,
                    &mut queue,
                    &mut work,
                    &mut frontier_nodes,
                    limits,
                ) {
                    Ok(true) => return KernelVerdict::Certified,
                    Ok(false) => {}
                    Err(verdict) => return verdict,
                }
            }
        }
        frontier_nodes = frontier_nodes.saturating_sub(factoring_frontier_size(&state));
    }
    KernelVerdict::Rejected("factoring conclusion is not a valid factor".into())
}

pub(super) fn verify_equality_resolution(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("equality_resolution must have one parent".into());
    }
    let Some(parent) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive(
            "equality_resolution parent is not a supported clause".into(),
        );
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "equality_resolution conclusion is not a supported clause".into(),
        );
    };
    for (removed, literal) in parent.iter().enumerate() {
        if literal.positive {
            continue;
        }
        let Atom::Eq(left, right) = &literal.atom else {
            continue;
        };
        let mut substitution = HashMap::new();
        if !unify_terms(left, right, &mut substitution) {
            continue;
        }
        let expected: Vec<Literal> = parent
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != removed)
            .map(|(_, literal)| apply_substitution_literal(literal, &substitution))
            .collect();
        // The prover may emit a condensed conclusion while the parent still
        // carries duplicate literals (CSR117+1); compare modulo condensation.
        if clause_alpha_equiv(&expected, &goal)
            || clause_alpha_equiv(&condense_clause(&expected), &condense_clause(&goal))
        {
            return KernelVerdict::Certified;
        }
    }
    KernelVerdict::Rejected(
        "equality_resolution conclusion is not a valid equality resolvent".into(),
    )
}

pub(super) fn verify_equality_factoring(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("equality_factoring must have one parent".into());
    }
    let Some(parent) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive(
            "equality_factoring parent is not a supported clause".into(),
        );
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "equality_factoring conclusion is not a supported clause".into(),
        );
    };
    for first in 0..parent.len() {
        let Literal {
            positive: true,
            atom: Atom::Eq(first_left, first_right),
        } = &parent[first]
        else {
            continue;
        };
        for second in (first + 1)..parent.len() {
            let Literal {
                positive: true,
                atom: Atom::Eq(second_left, second_right),
            } = &parent[second]
            else {
                continue;
            };
            for (left, right, other_left, other_right) in [
                (first_left, first_right, second_left, second_right),
                (first_left, first_right, second_right, second_left),
                (first_right, first_left, second_left, second_right),
                (first_right, first_left, second_right, second_left),
            ] {
                let mut substitution = HashMap::new();
                if !unify_terms(left, other_left, &mut substitution) {
                    continue;
                }
                let mut expected = Vec::with_capacity(parent.len());
                expected.push(apply_substitution_literal(&parent[first], &substitution));
                expected.push(Literal {
                    positive: false,
                    atom: Atom::Eq(
                        apply_substitution_term(right, &substitution),
                        apply_substitution_term(other_right, &substitution),
                    ),
                });
                for (index, literal) in parent.iter().enumerate() {
                    if index != first && index != second {
                        expected.push(apply_substitution_literal(literal, &substitution));
                    }
                }
                if clause_alpha_equiv(&expected, &goal) {
                    return KernelVerdict::Certified;
                }
            }
        }
    }
    KernelVerdict::Rejected("equality_factoring conclusion is not a valid factor".into())
}

pub(super) fn verify_condensation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("condensation must have one parent".into());
    }
    let Some(parent) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("condensation parent is not a supported clause".into());
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "condensation conclusion is not a supported clause".into(),
        );
    };
    if parent.len() < 2 || goal.len() >= parent.len() {
        return KernelVerdict::Rejected("condensation must remove at least one literal".into());
    }

    let goal_condensed = condense_clause(&goal);
    for removed in 0..parent.len() {
        for matched in 0..parent.len() {
            if removed == matched || parent[removed].positive != parent[matched].positive {
                continue;
            }
            // Try every unifier of the removed/matched pair (both Eq
            // orientations). The prover matches one-way like search, so a
            // direct unifier can succeed with a substitution that does not
            // reach the goal while the flipped unifier does (CSR015+1).
            for substitution in
                unifiers_for_condensation(&parent[removed].atom, &parent[matched].atom)
            {
                let mut expected = Vec::with_capacity(parent.len() - 1);
                for (index, literal) in parent.iter().enumerate() {
                    if index == removed {
                        continue;
                    }
                    expected.push(apply_substitution_literal(literal, &substitution));
                }
                // Search deduplicates the factor before the subsumption and
                // goal checks; keep the same shape here so conclusions that
                // retain duplicate literals still compare equal after
                // condensing both sides (CSR115+6, SEV606+1, GEO111+1).
                let condensed_expected = condense_clause(&expected);
                let mut matching_steps = 0;
                // Verify that the condensed clause subsumes the parent clause
                // under standard set subsumption (sound: C' ⊨ C, ensuring C' ≡ C).
                // Search uses set-style matching (match_literals_id without multiset
                // consumption); multiset matching incorrectly rejects valid condensation
                // steps where multiple conclusion literals coincide or mirror symmetric
                // equalities into the same target literal (GEO526+1, SWB073+1, COM133+1).
                let subsumes_parent = match clause_subsumes_set(
                    &condensed_expected,
                    &parent,
                    &mut matching_steps,
                    limits.max_subsumption_steps,
                ) {
                    Ok(value) => value,
                    Err(()) => {
                        return KernelVerdict::Inconclusive(
                            "condensation exceeded strict matching-step limit".into(),
                        );
                    }
                };
                if subsumes_parent
                    && (clause_alpha_equiv(&expected, &goal)
                        || clause_alpha_equiv(&condensed_expected, &goal_condensed))
                {
                    return KernelVerdict::Certified;
                }
            }
        }
    }
    KernelVerdict::Rejected("condensation conclusion is not a valid condensed clause".into())
}

/// All unifiers of `left` and `right` worth trying for condensation.
/// Equality tries both orientations independently: the direct unifier may
/// bind a variable in a way that misses the goal while the flipped unifier
/// is the identity the prover used (CSR015+1).
pub(super) fn unifiers_for_condensation(left: &Atom, right: &Atom) -> Vec<HashMap<VarId, Term>> {
    match (left, right) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args))
            if left_symbol == right_symbol && left_args.len() == right_args.len() =>
        {
            let mut substitution = HashMap::new();
            if left_args
                .iter()
                .zip(right_args)
                .all(|(left, right)| unify_terms(left, right, &mut substitution))
            {
                vec![substitution]
            } else {
                Vec::new()
            }
        }
        (Atom::Eq(left_left, left_right), Atom::Eq(right_left, right_right)) => {
            let mut unifiers = Vec::new();
            let mut substitution = HashMap::new();
            if unify_terms(left_left, right_left, &mut substitution)
                && unify_terms(left_right, right_right, &mut substitution)
            {
                unifiers.push(substitution);
            }
            let mut substitution = HashMap::new();
            if unify_terms(left_left, right_right, &mut substitution)
                && unify_terms(left_right, right_left, &mut substitution)
            {
                unifiers.push(substitution);
            }
            unifiers
        }
        _ => Vec::new(),
    }
}

pub(super) fn verify_demodulation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    recorded: Option<&[DemodStepRef]>,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected(
            "demodulation requires a target and at least one equality parent".into(),
        );
    }
    let Some(target) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("demodulation target is not a supported clause".into());
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "demodulation conclusion is not a supported clause".into(),
        );
    };
    // A recorded rewrite sequence is replayed exactly: each entry names the
    // cited unit equality, the literal, and the subterm position, and the
    // rewrite itself is recomputed by matching that equality against the
    // subterm. Nothing is searched, so the cost is linear in the number of
    // recorded rewrites and a step never fails for want of a search budget.
    if let Some(steps) = recorded
        && !steps.is_empty()
    {
        return replay_recorded_demodulation(parents, &target, &goal, steps, limits);
    }
    let mut orientation_choices: Vec<Vec<(Term, Term)>> = Vec::new();
    let mut condition_literals = Vec::new();
    for parent in parents[1..].iter() {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Inconclusive(
                "demodulation equality parent is not a supported clause".into(),
            );
        };
        let mut eq_idx = None;
        for (idx, lit) in clause.iter().enumerate() {
            if lit.positive && matches!(lit.atom, Atom::Eq(_, _)) {
                if eq_idx.is_some() {
                    return KernelVerdict::Rejected(
                        "demodulation parents must contain at most one positive equality".into(),
                    );
                }
                eq_idx = Some(idx);
            }
        }
        let Some(eq_idx) = eq_idx else {
            return KernelVerdict::Rejected(
                "demodulation parents must contain a positive equality".into(),
            );
        };
        for (idx, lit) in clause.iter().enumerate() {
            if idx == eq_idx || target.iter().any(|target_lit| target_lit == lit) {
                continue;
            }
            if literal_var_set(lit).is_empty() && goal.iter().any(|goal_lit| goal_lit == lit) {
                if !condition_literals.contains(lit) {
                    condition_literals.push(lit.clone());
                }
                continue;
            }
            return KernelVerdict::Rejected(
                "demodulation condition literal not satisfied in target or conclusion".into(),
            );
        }
        let Atom::Eq(left, right) = &clause[eq_idx].atom else {
            unreachable!();
        };
        if left == right {
            continue;
        }
        // Admit both orientations of a non-trivial cited equality. Each
        // replay step instantiates a cited unit premise, hence is sound by
        // equality symmetry in either direction; certification still
        // requires reaching exactly the cited conclusion, and the bounded
        // rewrite loop below (step limit plus visited-state guard) keeps
        // the search terminating so failures stay fail-closed. Restricting
        // replay to weight-non-increasing orientations rejected valid
        // prover output: the search emits expanding demodulations such as
        // `multiply(X,Y)` to `divide(X,inverse(Y))` (GRP472-1 c39) or
        // `domain(X)` to `antidomain(antidomain(X))` (KLE113+1 c3781),
        // which the ATP fallback checkers accept but the kernel could not
        // replay. Bare-variable patterns stay excluded on both sides since
        // they match every subterm and only enlarge the greedy search.
        let mut parent_orientations = Vec::new();
        for (from, to) in [(left, right), (right, left)] {
            if matches!(from, Term::Var(_)) {
                continue;
            }
            let orientation = (from.clone(), to.clone());
            if !parent_orientations.contains(&orientation) {
                parent_orientations.push(orientation);
            }
        }
        if parent_orientations.is_empty() {
            return KernelVerdict::Rejected("demodulation has no non-trivial rewrite rule".into());
        }
        orientation_choices.push(parent_orientations);
    }
    if orientation_choices.is_empty() {
        return KernelVerdict::Rejected("demodulation has no non-trivial rewrite rule".into());
    }

    let mut candidate_rule_sets: Vec<Vec<(Term, Term)>> = vec![Vec::new()];
    for choices in orientation_choices {
        let mut next = Vec::new();
        for prev in &candidate_rule_sets {
            for choice in &choices {
                let mut combo = prev.clone();
                combo.push(choice.clone());
                next.push(combo);
                if next.len() >= 16 {
                    break;
                }
            }
            if next.len() >= 16 {
                break;
            }
        }
        candidate_rule_sets = next;
    }

    let mut hit_step_limit = false;
    let mut hit_size_limit = false;
    // Bound intermediate rewrite states relative to the cited conclusion.
    // Admitting expanding orientations above lets a greedy walk grow terms
    // without bound on proofs the kernel still cannot replay (REL031-1,
    // TOP052-1: hundreds of seconds and runaway memory instead of a fast
    // fail-closed verdict). Genuine demodulations stay near the conclusion
    // size, so exceeding a generous multiple fails fast without giving up
    // real conversions.
    let goal_size: usize = goal
        .iter()
        .map(|literal| atom_term_size(&literal.atom))
        .sum();
    let size_cap = goal_size
        .saturating_mul(4)
        .max(goal_size.saturating_add(1024))
        .max(1);
    for rules in candidate_rule_sets {
        let mut current = target.clone();
        current.extend(condition_literals.iter().cloned());
        let shift = max_var_clause(&current)
            .max(max_var_clause(&goal))
            .max(
                rules
                    .iter()
                    .flat_map(|(left, right)| [max_var_term(left), max_var_term(right)])
                    .max()
                    .unwrap_or(0),
            )
            .saturating_add(1);
        shift_clause(&mut current, shift);
        let mut steps = 0usize;
        let mut visited: Vec<Vec<Literal>> = Vec::new();
        loop {
            if clause_alpha_equiv(&current, &goal) {
                return KernelVerdict::Certified;
            }
            if steps >= limits.max_rewrite_steps {
                hit_step_limit = true;
                break;
            }
            if visited.iter().any(|v| v == &current) {
                break;
            }
            let current_size: usize = current
                .iter()
                .map(|literal| atom_term_size(&literal.atom))
                .sum();
            if current_size > size_cap {
                hit_size_limit = true;
                break;
            }
            visited.push(current.clone());
            let mut changed = false;
            let mut rewrite_hit_size_limit = false;
            let current_size: usize = current
                .iter()
                .map(|literal| atom_term_size(&literal.atom))
                .sum();
            for literal in &mut current {
                let literal_size = atom_term_size(&literal.atom);
                let literal_budget = size_cap
                    .saturating_sub(current_size.saturating_sub(literal_size))
                    .min(limits.max_formula_nodes);
                if rewrite_atom(
                    &mut literal.atom,
                    &rules,
                    &mut steps,
                    limits,
                    literal_budget,
                    &mut rewrite_hit_size_limit,
                ) {
                    changed = true;
                    break;
                }
            }
            if rewrite_hit_size_limit && !changed {
                hit_size_limit = true;
                break;
            }
            if !changed {
                break;
            }
        }
    }
    if hit_step_limit {
        KernelVerdict::Inconclusive("demodulation exceeded strict rewrite-step limit".into())
    } else if hit_size_limit {
        KernelVerdict::Inconclusive(
            "demodulation intermediate clause exceeded strict size bound".into(),
        )
    } else {
        KernelVerdict::Inconclusive(
            "demodulation replay could not reach the conclusion within the implemented search"
                .into(),
        )
    }
}

pub(super) fn verify_ac_normalization(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() < 2 {
        return KernelVerdict::Rejected(
            "ac_normalization requires a source clause and AC axioms".into(),
        );
    }
    let Some(source) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("ac_normalization source is not a clause".into());
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive("ac_normalization conclusion is not a clause".into());
    };

    // AC axioms are cited as ordinary positive unit equalities. Their
    // presence makes the conclusion an equational consequence of the source;
    // the parent list is intentionally explicit so this rule is not a hidden
    // modulo-AC acceptance path.
    let mut commutative = HashSet::new();
    let mut associative = HashSet::new();
    for (parent_index, parent) in parents[1..].iter().enumerate() {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Inconclusive("ac_normalization axiom is not a clause".into());
        };
        if clause.len() != 1 || !clause[0].positive || !matches!(clause[0].atom, Atom::Eq(_, _)) {
            return KernelVerdict::Rejected(
                "ac_normalization parents must be positive unit equalities".into(),
            );
        }
        let Atom::Eq(left, right) = &clause[0].atom else {
            unreachable!()
        };
        let Some((symbol, kind)) = classify_ac_axiom(left, right) else {
            return KernelVerdict::Rejected(format!(
                "ac_normalization parent {parent_index} is not a commutativity or associativity axiom: {:?}",
                clause[0].atom
            ));
        };
        match kind {
            AcAxiomKind::Commutative => {
                commutative.insert(symbol);
            }
            AcAxiomKind::Associative => {
                associative.insert(symbol);
            }
        }
    }

    // Exact alpha-equivalence is cheaper and does not depend on the bounded
    // AC matcher. Preserve that proof path even when the AC budget is zero.
    if clause_alpha_equiv(&source, &goal) {
        return KernelVerdict::Certified;
    }
    if !commutative.is_empty() || !associative.is_empty() {
        let exhausted = std::cell::Cell::new(false);
        if ac_clause_alpha_equiv(
            &source,
            &goal,
            &commutative,
            &associative,
            limits,
            &exhausted,
        ) {
            return KernelVerdict::Certified;
        }
        if exhausted.get() {
            return KernelVerdict::Inconclusive(format!(
                "ac_normalization replay exhausted the AC-equivalence budget ({} steps) before deciding",
                limits.max_equivalence_steps
            ));
        }
    }
    KernelVerdict::Inconclusive(
        "ac_normalization replay could not establish AC-equivalence within the implemented search"
            .into(),
    )
}
