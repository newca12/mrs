//! AC/associative superposition and resolution replay (extracted from lib.rs; semantics unchanged).

use super::*;

/// Shape of a unit equality axiom recognised as commutativity or associativity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcAxiomKind {
    Commutative,
    Associative,
}

/// Classify a binary-function equation as commutativity or associativity.
///
/// Returns the function symbol and the axiom kind when `left = right` matches
/// `f(X,Y) = f(Y,X)` (commutative) or the nested associativity pattern.
pub fn classify_ac_axiom(left: &Term, right: &Term) -> Option<(mrs_core::SymbolId, AcAxiomKind)> {
    let (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) = (left, right)
    else {
        return None;
    };
    if left_symbol != right_symbol || left_args.len() != 2 || right_args.len() != 2 {
        return None;
    }
    if let (Term::Var(x), Term::Var(y), Term::Var(y2), Term::Var(x2)) =
        (&left_args[0], &left_args[1], &right_args[0], &right_args[1])
        && x != y
        && x == x2
        && y == y2
    {
        return Some((*left_symbol, AcAxiomKind::Commutative));
    }

    let associative =
        |left_nested: &Term, left_last: &Term, right_first: &Term, right_nested: &Term| -> bool {
            let (
                Term::App(left_inner_symbol, left_inner_args),
                left_last,
                right_first,
                Term::App(right_inner_symbol, right_inner_args),
            ) = (left_nested, left_last, right_first, right_nested)
            else {
                return false;
            };
            let (Term::Var(z), Term::Var(x2)) = (left_last, right_first) else {
                return false;
            };
            if left_inner_symbol != left_symbol
                || right_inner_symbol != left_symbol
                || left_inner_args.len() != 2
                || right_inner_args.len() != 2
            {
                return false;
            }
            let (Term::Var(x), Term::Var(y)) = (&left_inner_args[0], &left_inner_args[1]) else {
                return false;
            };
            let (Term::Var(y2), Term::Var(z2)) = (&right_inner_args[0], &right_inner_args[1])
            else {
                return false;
            };
            *x != *y && *y != *z && *x != *z && *x == *x2 && *y == *y2 && *z == *z2
        };

    if associative(&left_args[0], &left_args[1], &right_args[0], &right_args[1])
        || associative(&right_args[0], &right_args[1], &left_args[0], &left_args[1])
    {
        return Some((*left_symbol, AcAxiomKind::Associative));
    }
    None
}

/// Whether two clauses are equal up to AC rearrangement and variable renaming.
///
/// `exhausted` reports whether the comparison ran out of
/// `limits.max_equivalence_steps` rather than genuinely failing to match.
/// The two are indistinguishable from the return value alone, and the caller
/// needs to tell them apart: a budget stop is a limit of this checker, while a
/// real mismatch is a claim about the proof. Both fail closed, so the flag
/// only sharpens the diagnostic.
pub(super) fn ac_clause_alpha_equiv(
    left: &[Literal],
    right: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    exhausted: &std::cell::Cell<bool>,
) -> bool {
    if left.len() != right.len() {
        return false;
    }

    #[allow(clippy::too_many_arguments)]
    fn visit(
        index: usize,
        left: &[Literal],
        right: &[Literal],
        used: &mut [bool],
        mapping: &mut HashMap<VarId, VarId>,
        reverse: &mut HashMap<VarId, VarId>,
        commutative: &HashSet<mrs_core::SymbolId>,
        associative: &HashSet<mrs_core::SymbolId>,
        steps: &mut usize,
        limits: VerificationLimits,
        exhausted: &std::cell::Cell<bool>,
    ) -> bool {
        if *steps >= limits.max_equivalence_steps {
            exhausted.set(true);
            return false;
        }
        if index == left.len() {
            return true;
        }
        for right_index in 0..right.len() {
            if used[right_index] || left[index].positive != right[right_index].positive {
                continue;
            }
            used[right_index] = true;
            let mut branch_mapping = mapping.clone();
            let mut branch_reverse = reverse.clone();
            let matched = ac_atom_matches(
                &left[index].atom,
                &right[right_index].atom,
                &mut branch_mapping,
                &mut branch_reverse,
                commutative,
                associative,
                steps,
                limits,
                &mut |next_m, next_r, steps| {
                    let mut m = next_m.clone();
                    let mut r = next_r.clone();
                    visit(
                        index + 1,
                        left,
                        right,
                        used,
                        &mut m,
                        &mut r,
                        commutative,
                        associative,
                        steps,
                        limits,
                        exhausted,
                    )
                },
            );
            // The recursive matcher also stops at the shared step ceiling.
            // It cannot distinguish that stop from an ordinary mismatch, so
            // recover the distinction here while the step counter is visible.
            if !matched && *steps >= limits.max_equivalence_steps {
                exhausted.set(true);
            }
            used[right_index] = false;
            if matched {
                return true;
            }
        }
        false
    }

    visit(
        0,
        left,
        right,
        &mut vec![false; right.len()],
        &mut HashMap::new(),
        &mut HashMap::new(),
        commutative,
        associative,
        &mut 0,
        limits,
        exhausted,
    )
}

type AcCallback<'a> =
    &'a mut dyn FnMut(&HashMap<VarId, VarId>, &HashMap<VarId, VarId>, &mut usize) -> bool;

#[allow(clippy::too_many_arguments)]
pub(super) fn ac_atom_matches(
    left: &Atom,
    right: &Atom,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    steps: &mut usize,
    limits: VerificationLimits,
    callback: AcCallback<'_>,
) -> bool {
    match (left, right) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                false
            } else {
                ac_args_matches(
                    left_args,
                    right_args,
                    0,
                    mapping,
                    reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    callback,
                )
            }
        }
        (Atom::Eq(left_left, left_right), Atom::Eq(right_left, right_right)) => {
            let mut direct_mapping = mapping.clone();
            let mut direct_reverse = reverse.clone();
            let direct_matched = ac_term_matches(
                left_left,
                right_left,
                &mut direct_mapping,
                &mut direct_reverse,
                commutative,
                associative,
                steps,
                limits,
                &mut |m, r, steps| {
                    let mut next_m = m.clone();
                    let mut next_r = r.clone();
                    ac_term_matches(
                        left_right,
                        right_right,
                        &mut next_m,
                        &mut next_r,
                        commutative,
                        associative,
                        steps,
                        limits,
                        &mut *callback,
                    )
                },
            );
            if direct_matched {
                return true;
            }
            let mut flipped_mapping = mapping.clone();
            let mut flipped_reverse = reverse.clone();
            ac_term_matches(
                left_left,
                right_right,
                &mut flipped_mapping,
                &mut flipped_reverse,
                commutative,
                associative,
                steps,
                limits,
                &mut |m, r, steps| {
                    let mut next_m = m.clone();
                    let mut next_r = r.clone();
                    ac_term_matches(
                        left_right,
                        right_left,
                        &mut next_m,
                        &mut next_r,
                        commutative,
                        associative,
                        steps,
                        limits,
                        &mut *callback,
                    )
                },
            )
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ac_args_matches(
    left_args: &[Term],
    right_args: &[Term],
    index: usize,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    steps: &mut usize,
    limits: VerificationLimits,
    callback: AcCallback<'_>,
) -> bool {
    if *steps >= limits.max_equivalence_steps {
        return false;
    }
    if index == left_args.len() {
        return callback(mapping, reverse, steps);
    }
    ac_term_matches(
        &left_args[index],
        &right_args[index],
        mapping,
        reverse,
        commutative,
        associative,
        steps,
        limits,
        &mut |m, r, steps| {
            let mut next_m = m.clone();
            let mut next_r = r.clone();
            ac_args_matches(
                left_args,
                right_args,
                index + 1,
                &mut next_m,
                &mut next_r,
                commutative,
                associative,
                steps,
                limits,
                &mut *callback,
            )
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ac_term_matches(
    left: &Term,
    right: &Term,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    steps: &mut usize,
    limits: VerificationLimits,
    callback: AcCallback<'_>,
) -> bool {
    if *steps >= limits.max_equivalence_steps {
        return false;
    }
    *steps += 1;
    match (left, right) {
        (Term::Var(left_var), Term::Var(right_var)) => {
            if let Some(mapped) = mapping.get(left_var) {
                if mapped == right_var {
                    callback(mapping, reverse, steps)
                } else {
                    false
                }
            } else if reverse.contains_key(right_var) {
                false
            } else {
                mapping.insert(*left_var, *right_var);
                reverse.insert(*right_var, *left_var);
                let res = callback(mapping, reverse, steps);
                mapping.remove(left_var);
                reverse.remove(right_var);
                res
            }
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args))
            if left_symbol == right_symbol =>
        {
            if associative.contains(left_symbol)
                && commutative.contains(left_symbol)
                && left_args.len() >= 2
                && right_args.len() >= 2
            {
                let left_leaves = flatten_ac_term(left, *left_symbol, associative);
                let right_leaves = flatten_ac_term(right, *right_symbol, associative);
                if left_leaves.len() != right_leaves.len() {
                    return false;
                }
                match_ac_leaves(
                    &left_leaves,
                    &right_leaves,
                    0,
                    &mut vec![false; right_leaves.len()],
                    mapping,
                    reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    callback,
                )
            } else if associative.contains(left_symbol)
                && left_args.len() >= 2
                && right_args.len() >= 2
            {
                let left_leaves = flatten_ac_term(left, *left_symbol, associative);
                let right_leaves = flatten_ac_term(right, *right_symbol, associative);
                if left_leaves.len() != right_leaves.len() {
                    return false;
                }
                match_assoc_leaves_ordered(
                    &left_leaves,
                    &right_leaves,
                    0,
                    mapping,
                    reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    callback,
                )
            } else if commutative.contains(left_symbol)
                && left_args.len() == 2
                && right_args.len() == 2
            {
                let mut direct_mapping = mapping.clone();
                let mut direct_reverse = reverse.clone();
                let direct_matched = ac_term_matches(
                    &left_args[0],
                    &right_args[0],
                    &mut direct_mapping,
                    &mut direct_reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    &mut |m, r, steps| {
                        let mut next_m = m.clone();
                        let mut next_r = r.clone();
                        ac_term_matches(
                            &left_args[1],
                            &right_args[1],
                            &mut next_m,
                            &mut next_r,
                            commutative,
                            associative,
                            steps,
                            limits,
                            &mut *callback,
                        )
                    },
                );
                if direct_matched {
                    return true;
                }
                let mut flipped_mapping = mapping.clone();
                let mut flipped_reverse = reverse.clone();
                ac_term_matches(
                    &left_args[0],
                    &right_args[1],
                    &mut flipped_mapping,
                    &mut flipped_reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    &mut |m, r, steps| {
                        let mut next_m = m.clone();
                        let mut next_r = r.clone();
                        ac_term_matches(
                            &left_args[1],
                            &right_args[0],
                            &mut next_m,
                            &mut next_r,
                            commutative,
                            associative,
                            steps,
                            limits,
                            &mut *callback,
                        )
                    },
                )
            } else {
                if left_args.len() != right_args.len() {
                    return false;
                }
                ac_args_matches(
                    left_args,
                    right_args,
                    0,
                    mapping,
                    reverse,
                    commutative,
                    associative,
                    steps,
                    limits,
                    callback,
                )
            }
        }
        _ => false,
    }
}

pub(super) fn flatten_ac_term<'a>(
    term: &'a Term,
    symbol: mrs_core::SymbolId,
    associative: &HashSet<mrs_core::SymbolId>,
) -> Vec<&'a Term> {
    match term {
        Term::App(current, args)
            if *current == symbol && args.len() >= 2 && associative.contains(current) =>
        {
            args.iter()
                .flat_map(|arg| flatten_ac_term(arg, symbol, associative))
                .collect()
        }
        _ => vec![term],
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_ac_leaves(
    left: &[&Term],
    right: &[&Term],
    index: usize,
    used: &mut [bool],
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    steps: &mut usize,
    limits: VerificationLimits,
    callback: AcCallback<'_>,
) -> bool {
    if *steps >= limits.max_equivalence_steps {
        return false;
    }
    if index == left.len() {
        return callback(mapping, reverse, steps);
    }
    let mut candidates: Vec<_> = (0..right.len()).filter(|&i| !used[i]).collect();
    candidates.sort_by_key(|&right_index| {
        ac_match_priority(left[index], right[right_index], mapping, reverse)
    });
    for right_index in candidates {
        used[right_index] = true;
        let matched = ac_term_matches(
            left[index],
            right[right_index],
            mapping,
            reverse,
            commutative,
            associative,
            steps,
            limits,
            &mut |next_m, next_r, steps| {
                let mut m = next_m.clone();
                let mut r = next_r.clone();
                match_ac_leaves(
                    left,
                    right,
                    index + 1,
                    used,
                    &mut m,
                    &mut r,
                    commutative,
                    associative,
                    steps,
                    limits,
                    &mut *callback,
                )
            },
        );
        used[right_index] = false;
        if matched {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_assoc_leaves_ordered(
    left: &[&Term],
    right: &[&Term],
    index: usize,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    steps: &mut usize,
    limits: VerificationLimits,
    callback: AcCallback<'_>,
) -> bool {
    if *steps >= limits.max_equivalence_steps {
        return false;
    }
    if index == left.len() {
        return callback(mapping, reverse, steps);
    }
    ac_term_matches(
        left[index],
        right[index],
        mapping,
        reverse,
        commutative,
        associative,
        steps,
        limits,
        &mut |next_m, next_r, steps| {
            let mut m = next_m.clone();
            let mut r = next_r.clone();
            match_assoc_leaves_ordered(
                left,
                right,
                index + 1,
                &mut m,
                &mut r,
                commutative,
                associative,
                steps,
                limits,
                &mut *callback,
            )
        },
    )
}

pub(super) fn ac_match_priority(
    left: &Term,
    right: &Term,
    mapping: &HashMap<VarId, VarId>,
    reverse: &HashMap<VarId, VarId>,
) -> u8 {
    if left == right {
        return 0;
    }
    match (left, right) {
        (Term::Var(left), Term::Var(right)) if mapping.get(left) == Some(right) => 1,
        (Term::Var(left), Term::Var(right)) if left == right && !reverse.contains_key(right) => 2,
        _ => 3,
    }
}

/// Both orientations of the single positive unit equality carried by a cited
/// demodulation parent.
///
/// Returns `None` when the parent is not a single-positive-equality clause,
/// which the caller treats as inconclusive.
/// The two orientations of a positive equality, contracting one first.
pub(super) fn unit_equality_orientations_from_eq(
    atom: &Atom,
    limits: VerificationLimits,
) -> Option<Vec<(Term, Term)>> {
    let _ = limits;
    let Atom::Eq(left, right) = atom else {
        return None;
    };
    if left == right {
        return Some(Vec::new());
    }
    // Try the contracting orientation first.
    //
    // The replay backtracks over per-step orientations, so its cost is the
    // position of the prover's own choice in the search order. A demodulation
    // is contracting under exactly one of the two orientations of a non-trivial
    // equality, and the prover's trace is overwhelmingly contracting steps, so
    // ordering by the size of the replacement finds the trace in one trial
    // instead of enumerating `2^steps` combinations. `KLE132+1`'s `c85077`
    // records 15 steps over 8 parents: with the orientations in source order
    // the prover's trace sits at or beyond trial 4096 and the replay gives up.
    //
    // Ordering only decides where the search starts; it stays exhaustive within
    // its trial budget, and acceptance still requires the replayed clause to
    // equal the exported conclusion.
    let forward = (left.clone(), right.clone());
    let backward = (right.clone(), left.clone());
    let mut orientations = vec![forward, backward];
    if orientations[0].1 != orientations[1].1 {
        orientations.sort_by_key(|(_, to)| term_size(to));
    }
    Some(orientations)
}

/// Replace the subterm selected by `path` in `literal` with `replacement`.
///
/// The path mirrors the prover's record: an argument index for a predicate
/// atom, and `0`/`1` for the left/right side of an equality atom.
pub(super) fn replace_lit_subterm(
    literal: &mut Literal,
    path: &[usize],
    replacement: Term,
) -> bool {
    let mut cursor = match &mut literal.atom {
        Atom::Pred(_, args) => match path.first() {
            Some(&index) => match args.get_mut(index) {
                Some(term) => term,
                None => return false,
            },
            None => return false,
        },
        Atom::Eq(left, right) => match path.first() {
            Some(0) => left,
            Some(1) => right,
            _ => return false,
        },
    };
    for step in &path[1..] {
        cursor = match cursor {
            Term::App(_, args) => match args.get_mut(*step) {
                Some(term) => term,
                None => return false,
            },
            Term::Var(_) => return false,
        };
    }
    *cursor = replacement;
    true
}

/// Replay a prover-recorded demodulation trace.
///
/// Each recorded entry names the cited unit equality, the literal, and the
/// subterm; the rewrite is recomputed by matching that equality against the
/// subterm. A cited equality is symmetric, so either orientation may be the
/// one the prover used — the step is *contracting* under one and *expanding*
/// under the other — and only the orientation that reproduces the exported
/// conclusion is the right one. The replay therefore backtracks over
/// orientations, bounded by a fixed trial budget, and undoes each rewrite by
/// restoring the subterm it replaced.
///
/// Acceptance requires the replayed clause to equal the exported conclusion
/// exactly, so a wrong or incomplete trace can only produce `Inconclusive` —
/// it never certifies.
pub(super) fn replay_recorded_demodulation(
    parents: &[Formula],
    target: &[Literal],
    goal: &[Literal],
    steps: &[DemodStepRef],
    limits: VerificationLimits,
) -> KernelVerdict {
    let verdict = replay_recorded_demodulation_inner(parents, target, goal, steps, limits);
    if matches!(verdict, KernelVerdict::Certified) {
        return verdict;
    }
    let condensed_target = condense_clause(target);
    if condensed_target.len() < target.len() {
        let retry_verdict =
            replay_recorded_demodulation_inner(parents, &condensed_target, goal, steps, limits);
        if matches!(retry_verdict, KernelVerdict::Certified) {
            return retry_verdict;
        }
    }
    verdict
}

pub(super) fn replay_recorded_demodulation_inner(
    parents: &[Formula],
    target: &[Literal],
    goal: &[Literal],
    steps: &[DemodStepRef],
    limits: VerificationLimits,
) -> KernelVerdict {
    if steps.len() > limits.max_equivalence_steps {
        return KernelVerdict::Inconclusive("demodulation replay exceeds strict step limit".into());
    }
    let target_size = clause_term_size(target);
    let goal_size = clause_term_size(goal);
    let size_cap = goal_size
        .saturating_mul(4)
        .max(goal_size.saturating_add(1024))
        .max(target_size)
        .min(limits.max_formula_nodes);
    // Orientation table, resolved once: `None` for the rewritten clause and for
    // a parent that is not a positive unit equality.
    //
    // A cited equality may carry condition literals -- the prover emits
    // `spl0_21 | f(a) = b` as the rule of a demodulation guarded by `spl0_21`.
    // The condition is carried into the clause being rewritten rather than
    // replayed, exactly as the search path does, and is required to be
    // variable-free and already present in the conclusion so that it cannot be
    // a hidden assumption. Refusing such a parent outright left the replay with
    // nothing to do and the step fell through to the search, which cannot
    // reconstruct a 15-step trace: `KLE132+1`'s `c85077` cites 8 such parents.
    let mut orientations: Vec<Option<Vec<(Term, Term)>>> = Vec::with_capacity(parents.len());
    let mut condition_literals: Vec<Literal> = Vec::new();
    for (index, parent) in parents.iter().enumerate() {
        if index == 0 {
            orientations.push(None);
            continue;
        }
        let Some(clause) = clause_from_formula(parent, limits) else {
            orientations.push(None);
            continue;
        };
        let mut eq_idx = None;
        for (position, literal) in clause.iter().enumerate() {
            if literal.positive && matches!(literal.atom, Atom::Eq(_, _)) {
                if eq_idx.is_some() {
                    orientations.push(None);
                    eq_idx = None;
                    break;
                }
                eq_idx = Some(position);
            }
        }
        let Some(eq_idx) = eq_idx else {
            orientations.push(None);
            continue;
        };
        let mut conditions = Vec::new();
        let mut usable = true;
        for (position, literal) in clause.iter().enumerate() {
            if position == eq_idx {
                continue;
            }
            if literal_var_set(literal).is_empty() && goal.contains(literal) {
                if !conditions.contains(literal) {
                    conditions.push(literal.clone());
                }
            } else {
                usable = false;
                break;
            }
        }
        if !usable {
            orientations.push(None);
            continue;
        }
        for literal in conditions {
            if !condition_literals.contains(&literal) {
                condition_literals.push(literal);
            }
        }
        orientations.push(unit_equality_orientations_from_eq(
            &clause[eq_idx].atom,
            limits,
        ));
    }
    for (position, step) in steps.iter().enumerate() {
        if step.rule_parent == 0 || step.rule_parent >= parents.len() {
            return KernelVerdict::Inconclusive(format!(
                "demodulation replay step {position} cites parent {} outside the step's parents",
                step.rule_parent
            ));
        }
        let Some(Some(rules)) = orientations.get(step.rule_parent) else {
            return KernelVerdict::Inconclusive(format!(
                "demodulation replay step {position} cites a parent that is not a unit equality"
            ));
        };
        if rules.is_empty() {
            return KernelVerdict::Inconclusive(format!(
                "demodulation replay step {position} cites a trivial equality"
            ));
        }
        if step.term_path.len() > limits.max_term_depth {
            return KernelVerdict::Inconclusive(
                "demodulation replay term path exceeds strict depth".into(),
            );
        }
    }

    // Bounded backtracking search over per-step orientation choices.
    let max_orientation_trials = limits.max_rewrite_states;
    // The prover's working clause is the target with each cited equality's
    // condition literals appended, and the recorded literal indices index into
    // it, so the replay has to start from the same clause.
    let mut current: Vec<Literal> = target.to_vec();
    for literal in &condition_literals {
        if !current.contains(literal) {
            current.push(literal.clone());
        }
    }
    // Per step: the subterm that step replaced (for undo) and the next
    // orientation index to try.
    let mut undo: Vec<Option<Term>> = vec![None; steps.len()];
    let mut choice: Vec<usize> = vec![0; steps.len()];
    let mut trials = 0usize;
    let mut index = 0usize;

    loop {
        let exhausted = index < steps.len()
            && choice[index]
                >= orientations[steps[index].rule_parent]
                    .as_ref()
                    .map_or(0, |rules| rules.len());
        if !exhausted && index < steps.len() {
            if trials >= max_orientation_trials {
                return KernelVerdict::Inconclusive(
                    "demodulation replay exceeded strict orientation trials".into(),
                );
            }
            let step = &steps[index];
            if clause_term_size(&current) > size_cap {
                return KernelVerdict::Inconclusive(
                    "demodulation recorded state exceeds strict size bound".into(),
                );
            }
            if clause_term_depth(&current) > limits.max_term_depth {
                return KernelVerdict::Inconclusive(
                    "demodulation recorded state exceeds strict term-depth bound".into(),
                );
            }
            let rules = orientations[steps[index].rule_parent]
                .as_ref()
                .expect("validated above");
            let (left, right) = &rules[choice[index]];
            let Some(literal) = current.get(step.literal) else {
                return KernelVerdict::Inconclusive(
                    "demodulation step selects a missing literal".into(),
                );
            };
            let Some(subterm) = lit_subterm(&literal.atom, &step.term_path) else {
                choice[index] += 1;
                continue;
            };
            let mut substitution = HashMap::new();
            if match_pattern(left, &subterm, &mut substitution) {
                let other_literals_size = current
                    .iter()
                    .enumerate()
                    .filter(|(literal_index, _)| *literal_index != step.literal)
                    .fold(0usize, |size, (_, literal)| {
                        size.saturating_add(atom_term_size(&literal.atom))
                    });
                let literal_budget = size_cap.saturating_sub(other_literals_size);
                let atom_size = atom_term_size(&literal.atom);
                let term_budget =
                    literal_budget.saturating_sub(atom_size.saturating_sub(term_size(&subterm)));
                let replacement_ancestor_depth = step.term_path.len().saturating_sub(1);
                let max_result_depth = limits
                    .max_term_depth
                    .saturating_sub(replacement_ancestor_depth);
                if let Some(instantiated) =
                    instantiate_term_bounded(right, &substitution, term_budget, max_result_depth)
                {
                    let resulting_total = other_literals_size
                        .saturating_add(atom_size.saturating_sub(term_size(&subterm)))
                        .saturating_add(term_size(&instantiated));
                    if resulting_total > size_cap {
                        choice[index] += 1;
                        continue;
                    }
                    if !replace_lit_subterm(
                        &mut current[step.literal],
                        &step.term_path,
                        instantiated,
                    ) {
                        choice[index] += 1;
                        continue;
                    }
                    undo[index] = Some(subterm);
                    trials += 1;
                    index += 1;
                    if index < steps.len() {
                        choice[index] = 0;
                    }
                    continue;
                }
            }
            choice[index] += 1;
            continue;
        }

        // Compare condensed. The prover simplifies its clause set, so a replay
        // that is otherwise exact can carry a literal the exported conclusion
        // no longer repeats. `GRP748+1`'s `c401801` rewrites one literal of a
        // four-literal target with a duplicated pair and exports the condensed
        // two-literal clause; duplicate literals are logically inert, so the
        // step is sound and only the comparison was too strict. Requiring the
        // replayed clause to equal the conclusion exactly cannot certify a
        // wrong trace either way -- it can only decline to certify a right one.
        if index == steps.len()
            && clause_alpha_equiv(&condense_clause(&current), &condense_clause(goal))
        {
            return KernelVerdict::Certified;
        }
        if index == 0 {
            return KernelVerdict::Inconclusive(
                "demodulation replay did not reproduce the exported conclusion".into(),
            );
        }
        // Undo the last applied rewrite and try its next orientation.
        index -= 1;
        let step = &steps[index];
        if let Some(previous) = undo[index].take()
            && let Some(literal) = current.get_mut(step.literal)
        {
            let _ = replace_lit_subterm(literal, &step.term_path, previous);
        }
        choice[index] += 1;
    }
}

/// Borrow the subterm selected by `path` inside `atom`.
pub(super) fn lit_subterm(atom: &Atom, path: &[usize]) -> Option<Term> {
    let mut cursor = match atom {
        Atom::Pred(_, args) => args.get(*path.first()?)?,
        Atom::Eq(left, right) => match path.first()? {
            0 => left,
            _ => right,
        },
    };
    for step in &path[1..] {
        cursor = match cursor {
            Term::App(_, args) => args.get(*step)?,
            Term::Var(_) => return None,
        };
    }
    Some(cursor.clone())
}

pub(super) fn verify_goal_transformation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.is_empty() {
        return KernelVerdict::Rejected("goal_transformation requires at least one parent".into());
    }
    if parents.len() == 1 {
        return verify_alpha_identity(parents, conclusion);
    }
    verify_demodulation(parents, conclusion, limits, None)
}

pub(super) fn verify_superposition(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
) -> KernelVerdict {
    verify_superposition_with_witness(
        parents,
        conclusion,
        limits,
        background_commutative,
        background_associative,
        None,
    )
}

pub(super) fn verify_superposition_with_witness(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
    witness: Option<&AcWitness>,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected("superposition must have two parents".into());
    }
    let Some(equation_clause) = clause_from_formula(&parents[0], limits) else {
        return KernelVerdict::Inconclusive(
            "superposition equality parent is not a supported clause".into(),
        );
    };
    let Some(mut target_clause) = clause_from_formula(&parents[1], limits) else {
        return KernelVerdict::Inconclusive(
            "superposition target parent is not a supported clause".into(),
        );
    };
    let Some(goal) = clause_from_formula(conclusion, limits) else {
        return KernelVerdict::Inconclusive(
            "superposition conclusion is not a supported clause".into(),
        );
    };

    let target_shift = max_var_clause(&equation_clause).saturating_add(1);
    shift_clause(&mut target_clause, target_shift);
    for (equation_idx, equation_literal) in equation_clause.iter().enumerate() {
        if !equation_literal.positive {
            continue;
        }
        let Atom::Eq(left, right) = &equation_literal.atom else {
            continue;
        };
        for (from, to) in [(left, right), (right, left)] {
            if matches!(from, Term::Var(_)) {
                continue;
            }
            for (target_idx, target_literal) in target_clause.iter().enumerate() {
                let positions = atom_term_positions(&target_literal.atom);
                for (side, position) in positions {
                    let base = match &target_literal.atom {
                        Atom::Pred(_, args) => args.get(side),
                        Atom::Eq(left, right) => {
                            if side == 0 {
                                Some(left)
                            } else {
                                Some(right)
                            }
                        }
                    };
                    let Some(base) = base else { continue };
                    let Some(subterm) = term_at_position(base, &position) else {
                        continue;
                    };
                    let mut substitution = HashMap::new();
                    if !unify_terms(from, subterm, &mut substitution) {
                        continue;
                    }
                    let replacement = apply_substitution_term(to, &substitution);
                    let replaced_base = replace_term_at(base, &position, replacement);
                    let replaced_atom =
                        replace_atom_side(&target_literal.atom, side, replaced_base);
                    let mut expected = Vec::with_capacity(
                        equation_clause.len() + target_clause.len().saturating_sub(1),
                    );
                    for (idx, literal) in equation_clause.iter().enumerate() {
                        if idx != equation_idx {
                            expected.push(apply_substitution_literal(literal, &substitution));
                        }
                    }
                    for (idx, literal) in target_clause.iter().enumerate() {
                        if idx != target_idx {
                            expected.push(apply_substitution_literal(literal, &substitution));
                        } else {
                            expected.push(Literal {
                                positive: literal.positive,
                                atom: apply_substitution_atom(&replaced_atom, &substitution),
                            });
                        }
                    }
                    if clause_alpha_equiv(&expected, &goal) {
                        return KernelVerdict::Certified;
                    }
                    // The prover condenses duplicate literals (e.g. shared
                    // AVATAR assumptions from both parents), so also accept
                    // the conclusion modulo condensation (GEO127+1 c11104
                    // merges a duplicated `~spl0_1`).
                    if clause_alpha_equiv(&condense_clause(&expected), &condense_clause(&goal)) {
                        return KernelVerdict::Certified;
                    }
                    // Folded demodulation: the prover simplifies
                    // superposition conclusions with unit equalities, citing
                    // only the original parents (SET637+1 c21169 rewrites
                    // `intersection(empty_set, empty_set)` with the cited
                    // equation itself). Accept conclusions reachable by
                    // bounded rewriting with the cited unit equation.
                    if equation_clause.len() == 1
                        && let Atom::Eq(unit_left, unit_right) = &equation_literal.atom
                        && unit_rewrite_closure_matches(
                            unit_left, unit_right, &expected, &goal, limits,
                        )
                    {
                        return KernelVerdict::Certified;
                    }
                }
            }
        }
    }
    // Exact-witness replay: a recorded AC match is recomputed
    // deterministically (no permutation/segment search) against the problem
    // background AC axioms. A witness that does not validate is evidence of
    // nothing — fall through to the search below, exactly as for a recorded
    // demodulation trace.
    let mut witness_reason: Option<String> = None;
    if let Some(witness) = witness
        && (!background_commutative.is_empty() || !background_associative.is_empty())
        && let Some(unshifted_target) = clause_from_formula(&parents[1], limits)
    {
        match verify_ac_superposition_exact(
            &equation_clause,
            &unshifted_target,
            &goal,
            background_commutative,
            background_associative,
            limits,
            witness,
        ) {
            KernelVerdict::Certified => return KernelVerdict::Certified,
            KernelVerdict::Inconclusive(reason) => witness_reason = Some(reason),
            KernelVerdict::Rejected(reason) => witness_reason = Some(reason),
        }
    }
    // Background-theory AC replay: the prover's superposition is AC-aware
    // even when exported as plain `superposition` (SWV486+1 rewrites with
    // commutativity of `plus`, cited nowhere). Retrying against problem
    // AC axioms is sound: they are premises of the problem itself.
    if background_ac_fallback(
        parents,
        &goal,
        limits,
        background_commutative,
        background_associative,
    ) {
        return KernelVerdict::Certified;
    }
    match witness_reason {
        Some(reason) => KernelVerdict::Rejected(format!(
            "superposition conclusion is not a valid rewrite; exact AC witness declined: {reason}"
        )),
        None => KernelVerdict::Rejected("superposition conclusion is not a valid rewrite".into()),
    }
}

/// Background-AC fallback shared by the superposition entry points below.
/// Retries a failed plain check as AC superposition against problem-theory
/// axioms (see the collection site in the main loop).
pub(super) fn background_ac_fallback(
    parents: &[Formula],
    goal: &[Literal],
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
) -> bool {
    if background_commutative.is_empty() && background_associative.is_empty() {
        return false;
    }
    let Ok([first, second]) = <&[Formula; 2]>::try_from(parents) else {
        return false;
    };
    for (equation_parent, target_parent) in [(first, second), (second, first)] {
        let (Some(equation_clause), Some(target_clause)) = (
            clause_from_formula(equation_parent, limits),
            clause_from_formula(target_parent, limits),
        ) else {
            continue;
        };
        if ac_superposition_replay(
            &equation_clause,
            &target_clause,
            goal,
            background_commutative,
            background_associative,
            limits,
        ) == AcReplay::Matched
            || ac_subset_superposition_replay(
                &equation_clause,
                &target_clause,
                goal,
                background_commutative,
                background_associative,
                limits,
            ) == AcReplay::Matched
        {
            return true;
        }
    }
    false
}

/// Whether `goal` is reachable from `start` by bounded rewriting with the
/// unit equation `left = right` (either orientation), comparing modulo
/// condensation. Every rewrite step is an instance of a cited unit
/// premise, hence sound; the state cap keeps the search decidable and
/// exceeding it simply fails closed (`false`, never unsound).
pub(super) fn unit_rewrite_closure_matches(
    left: &Term,
    right: &Term,
    start: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> bool {
    let condensed_goal = condense_clause(goal);
    let mut visited: Vec<Vec<Literal>> = Vec::with_capacity(limits.max_rewrite_steps.max(1));
    let mut stack = vec![start.to_vec(), condense_clause(start)];
    while let Some(state) = stack.pop() {
        if visited.len() >= limits.max_rewrite_steps.max(1) {
            return false;
        }
        if visited.iter().any(|seen| clause_alpha_equiv(seen, &state)) {
            continue;
        }
        visited.push(state.clone());
        if clause_alpha_equiv(&condense_clause(&state), &condensed_goal) {
            return true;
        }
        let rigid_target_vars: HashSet<VarId> = state
            .iter()
            .flat_map(|literal| literal.atom.free_vars())
            .collect();
        for (literal_idx, literal) in state.iter().enumerate() {
            for (from, to) in [(left, right), (right, left)] {
                if matches!(from, Term::Var(_)) {
                    continue;
                }
                for (side, position) in atom_term_positions(&literal.atom) {
                    let base = match &literal.atom {
                        Atom::Pred(_, args) => args.get(side),
                        Atom::Eq(left_term, right_term) => {
                            if side == 0 {
                                Some(left_term)
                            } else {
                                Some(right_term)
                            }
                        }
                    };
                    let Some(base) = base else { continue };
                    let Some(subterm) = term_at_position(base, &position) else {
                        continue;
                    };
                    let mut substitution = HashMap::new();
                    if !unify_superposition_terms(
                        from,
                        subterm,
                        &mut substitution,
                        &rigid_target_vars,
                    ) {
                        continue;
                    }
                    // Simplifications only: the replacement instance must
                    // be strictly smaller than the matched instance.
                    // Besides mirroring demodulation, this guarantees
                    // termination (no rewrite cycles) and keeps the
                    // expanding direction from starving the search.
                    let from_instance = apply_substitution_term(from, &substitution);
                    let to_instance = apply_substitution_term(to, &substitution);
                    if term_size(&to_instance) >= term_size(&from_instance) {
                        continue;
                    }
                    let replacement = to_instance;
                    let replaced_base = replace_term_at(base, &position, replacement);
                    let replaced_atom = replace_atom_side(&literal.atom, side, replaced_base);
                    let mut next: Vec<Literal> = state
                        .iter()
                        .enumerate()
                        .filter(|(idx, _)| *idx != literal_idx)
                        .map(|(_, other)| apply_substitution_literal(other, &substitution))
                        .collect();
                    next.push(Literal {
                        positive: literal.positive,
                        atom: apply_substitution_atom(&replaced_atom, &substitution),
                    });
                    stack.push(next);
                }
            }
        }
    }
    false
}

// Test-facing entry point; production dispatch uses the witnessed variant.
#[cfg(test)]
pub(super) fn verify_ac_superposition(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
) -> KernelVerdict {
    verify_ac_superposition_with_witness(
        parents,
        conclusion,
        limits,
        background_commutative,
        background_associative,
        None,
    )
}

pub(super) fn verify_ac_superposition_with_witness(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
    witness: Option<&AcWitness>,
) -> KernelVerdict {
    if parents.len() < 3 {
        return KernelVerdict::Rejected(
            "ac_superposition requires two inference parents and AC axioms".into(),
        );
    }
    // Exact-witness replay first, with leniently collected AC sets (only
    // axioms that classify are admitted, each justified by its cited
    // premise): a recorded match either recomputes the conclusion here or
    // is ignored in favour of the search below. The strict rejection of a
    // malformed cited axiom further down is unchanged when no witness
    // certifies.
    let mut witness_reason: Option<String> = None;
    if let Some(witness) = witness
        && let Some(source) = clause_from_formula(&parents[0], limits)
        && let Some(target) = clause_from_formula(&parents[1], limits)
        && let Some(goal) = clause_from_formula(conclusion, limits)
    {
        let (mut commutative, mut associative) = (
            background_commutative.clone(),
            background_associative.clone(),
        );
        for parent in &parents[2..] {
            if let Some(clause) = clause_from_formula(parent, limits)
                && clause.len() == 1
                && clause[0].positive
                && let Atom::Eq(left, right) = &clause[0].atom
                && let Some((symbol, kind)) = classify_ac_axiom(left, right)
            {
                match kind {
                    AcAxiomKind::Commutative => {
                        commutative.insert(symbol);
                    }
                    AcAxiomKind::Associative => {
                        associative.insert(symbol);
                    }
                }
            }
        }
        match verify_ac_superposition_exact(
            &source,
            &target,
            &goal,
            &commutative,
            &associative,
            limits,
            witness,
        ) {
            KernelVerdict::Certified => return KernelVerdict::Certified,
            KernelVerdict::Inconclusive(reason) => witness_reason = Some(reason),
            KernelVerdict::Rejected(reason) => witness_reason = Some(reason),
        }
    }
    let inference = verify_superposition(
        &parents[..2],
        conclusion,
        limits,
        background_commutative,
        background_associative,
    );
    // A successful ordinary superposition replay already proves the node from
    // its first two cited parents. Extra AC parents and their bounded replay
    // must not turn that established proof into an inconclusive result.
    if inference == KernelVerdict::Certified {
        return inference;
    }
    let source = match clause_from_formula(&parents[0], limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC source is not a clause".into()),
    };
    let target = match clause_from_formula(&parents[1], limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC target is not a clause".into()),
    };
    let goal = match clause_from_formula(conclusion, limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC conclusion is not a clause".into()),
    };
    let mut commutative = background_commutative.clone();
    let mut associative = background_associative.clone();
    for parent in &parents[2..] {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Inconclusive("AC axiom is not a clause".into());
        };
        if clause.len() != 1 || !clause[0].positive {
            return KernelVerdict::Rejected("AC axiom is not a positive unit equality".into());
        }
        let Atom::Eq(left, right) = &clause[0].atom else {
            return KernelVerdict::Rejected("AC axiom is not an equality".into());
        };
        let Some((symbol, kind)) = classify_ac_axiom(left, right) else {
            return KernelVerdict::Rejected("AC axiom has unsupported shape".into());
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

    let replay_verdict = match ac_superposition_replay(
        &source,
        &target,
        &goal,
        &commutative,
        &associative,
        limits,
    ) {
        AcReplay::Matched => AcReplay::Matched,
        AcReplay::BudgetExhausted => AcReplay::BudgetExhausted,
        AcReplay::NotFound => {
            match ac_superposition_replay(
                &target,
                &source,
                &goal,
                &commutative,
                &associative,
                limits,
            ) {
                AcReplay::NotFound => match ac_subset_superposition_replay(
                    &source,
                    &target,
                    &goal,
                    &commutative,
                    &associative,
                    limits,
                ) {
                    AcReplay::NotFound => ac_subset_superposition_replay(
                        &target,
                        &source,
                        &goal,
                        &commutative,
                        &associative,
                        limits,
                    ),
                    other => other,
                },
                other => other,
            }
        }
    };
    // Keep the recorded witness's reason in the report when it was present
    // but did not validate and the search also declined — the same
    // accelerator-not-evidence convention as demodulation traces.
    let witness_suffix = match &witness_reason {
        Some(reason) => format!("; exact AC witness declined: {reason}"),
        None => String::new(),
    };
    match replay_verdict {
        AcReplay::Matched => KernelVerdict::Certified,
        AcReplay::BudgetExhausted => KernelVerdict::Inconclusive(format!(
            "ac_superposition replay exhausted the AC-equivalence budget ({} steps) before deciding{witness_suffix}",
            limits.max_equivalence_steps
        )),
        AcReplay::NotFound => match inference {
            KernelVerdict::Rejected(reason) => KernelVerdict::Inconclusive(format!(
                "ac_superposition replay is incomplete: {reason}{witness_suffix}"
            )),
            other => other,
        },
    }
}

pub(super) fn verify_ac_resolution(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
    witness: Option<&AcWitness>,
) -> KernelVerdict {
    if parents.len() < 3 {
        return KernelVerdict::Rejected(
            "ac_resolution requires two inference parents and AC axioms".into(),
        );
    }
    let left = match clause_from_formula(&parents[0], limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC left parent is not a clause".into()),
    };
    let right = match clause_from_formula(&parents[1], limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC right parent is not a clause".into()),
    };
    let goal = match clause_from_formula(conclusion, limits) {
        Some(clause) => clause,
        None => return KernelVerdict::Inconclusive("AC conclusion is not a clause".into()),
    };
    let mut commutative = background_commutative.clone();
    let mut associative = background_associative.clone();
    for parent in &parents[2..] {
        let Some(clause) = clause_from_formula(parent, limits) else {
            return KernelVerdict::Inconclusive("AC axiom is not a clause".into());
        };
        if clause.len() != 1 || !clause[0].positive {
            return KernelVerdict::Rejected("AC axiom is not a positive unit equality".into());
        }
        let Atom::Eq(left, right) = &clause[0].atom else {
            return KernelVerdict::Rejected("AC axiom is not an equality".into());
        };
        let Some((symbol, kind)) = classify_ac_axiom(left, right) else {
            return KernelVerdict::Rejected("AC axiom has unsupported shape".into());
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

    // Exact-witness replay first: validate the recorded σ against the two
    // resolved atoms modulo AC and recompute the resolvent, with no unifier
    // search. A witness that does not validate falls through to the search.
    let mut witness_reason: Option<String> = None;
    if let Some(witness) = witness {
        match verify_ac_resolution_exact(
            &left,
            &right,
            &goal,
            &commutative,
            &associative,
            limits,
            witness,
        ) {
            KernelVerdict::Certified => return KernelVerdict::Certified,
            KernelVerdict::Inconclusive(reason) => witness_reason = Some(reason),
            KernelVerdict::Rejected(reason) => witness_reason = Some(reason),
        }
    }
    if ac_resolution_replay(&left, &right, &goal, &commutative, &associative, limits) {
        KernelVerdict::Certified
    } else {
        let witness_suffix = match &witness_reason {
            Some(reason) => format!("; exact AC witness declined: {reason}"),
            None => String::new(),
        };
        KernelVerdict::Inconclusive(format!(
            "ac_resolution replay could not establish equivalence within limits{witness_suffix}"
        ))
    }
}

pub(super) fn ac_resolution_replay(
    left: &[Literal],
    right: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
) -> bool {
    let shift = max_var_clause(left).saturating_add(1);
    let mut shifted_right = right.to_vec();
    shift_clause(&mut shifted_right, shift);
    let unifier_budget = AcUnifierBudget::new(limits.max_ac_unifier_steps);

    for (left_idx, left_literal) in left.iter().enumerate() {
        if unifier_budget.exhausted.get() {
            return false;
        }
        for (right_idx, right_literal) in shifted_right.iter().enumerate() {
            if unifier_budget.exhausted.get() {
                return false;
            }
            if left_literal.positive == right_literal.positive {
                continue;
            }
            let (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) =
                (&left_literal.atom, &right_literal.atom)
            else {
                continue;
            };
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                continue;
            }
            let left_app = Term::app(*left_symbol, left_args.clone());
            let right_app = Term::app(*right_symbol, right_args.clone());
            let matched = for_each_ac_unifier(
                &left_app,
                &right_app,
                &mut HashMap::new(),
                commutative,
                associative,
                limits,
                &unifier_budget,
                &mut |substitution| {
                    let mut resolvent = Vec::with_capacity(left.len() + shifted_right.len() - 2);
                    for (idx, literal) in left.iter().enumerate() {
                        if idx != left_idx {
                            resolvent.push(apply_substitution_literal(literal, substitution));
                        }
                    }
                    for (idx, literal) in shifted_right.iter().enumerate() {
                        if idx != right_idx {
                            resolvent.push(apply_substitution_literal(literal, substitution));
                        }
                    }
                    if ac_clause_alpha_equiv(
                        &resolvent,
                        goal,
                        commutative,
                        associative,
                        limits,
                        &std::cell::Cell::new(false),
                    ) {
                        return true;
                    }
                    let mut deduplicated = Vec::with_capacity(resolvent.len());
                    for lit in &resolvent {
                        if !deduplicated.contains(lit) {
                            deduplicated.push(lit.clone());
                        }
                    }
                    ac_clause_alpha_equiv(
                        &deduplicated,
                        goal,
                        commutative,
                        associative,
                        limits,
                        &std::cell::Cell::new(false),
                    )
                },
            );
            if matched {
                return true;
            }
        }
    }
    false
}

/// Replays the prover's AC subset-superposition shape independently. A source
/// side must match at least two operands of an AC target subterm; all unmatched
/// target operands are retained in the rewritten term. Target variables are
/// rigid, and every recursive search shares the kernel's AC-unifier budget.
pub(super) fn ac_subset_superposition_replay(
    equation_clause: &[Literal],
    target_clause: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
) -> AcReplay {
    let budget = AcUnifierBudget::new(limits.max_ac_unifier_steps);
    let target_shift = max_var_clause(equation_clause).saturating_add(1);
    let mut shifted_target = target_clause.to_vec();
    shift_clause(&mut shifted_target, target_shift);
    let mut rigid: HashSet<VarId> = HashSet::new();
    for literal in &shifted_target {
        rigid.extend(literal.atom.free_vars());
    }

    for (equation_index, equation_literal) in equation_clause.iter().enumerate() {
        if budget.exhausted.get() {
            return AcReplay::BudgetExhausted;
        }
        if !equation_literal.positive {
            continue;
        }
        let Atom::Eq(left, right) = &equation_literal.atom else {
            continue;
        };
        for (from, to) in [(left, right), (right, left)] {
            if matches!(from, Term::Var(_)) {
                continue;
            }
            for (target_index, target_literal) in shifted_target.iter().enumerate() {
                for (side, position) in atom_term_positions(&target_literal.atom) {
                    if budget.exhausted.get() {
                        return AcReplay::BudgetExhausted;
                    }
                    let base = match &target_literal.atom {
                        Atom::Pred(_, args) => args.get(side),
                        Atom::Eq(left, right) => Some(if side == 0 { left } else { right }),
                    };
                    let Some(base) = base else { continue };
                    let Some(subterm) = term_at_position(base, &position) else {
                        continue;
                    };
                    let Some(symbol) = (match subterm {
                        Term::App(symbol, _) if associative.contains(symbol) => Some(*symbol),
                        _ => None,
                    }) else {
                        continue;
                    };
                    if budget.exhausted.get() {
                        return AcReplay::BudgetExhausted;
                    }
                    let Some(match_result) = match_ac_operand_subset(
                        from,
                        subterm,
                        symbol,
                        &rigid,
                        commutative,
                        associative,
                        &budget,
                    ) else {
                        return AcReplay::BudgetExhausted;
                    };
                    let Some((substitution, consumed)) = match_result else {
                        continue;
                    };
                    if consumed.windows(2).any(|pair| pair[1] != pair[0] + 1) {
                        // Non-contiguous consumption is licensed by AC, but not
                        // by associativity alone. The AC branch below proves it
                        // only when commutativity was cited/detected.
                        if !commutative.contains(&symbol) {
                            continue;
                        }
                    }
                    let target_operands = flatten_ac_term(subterm, symbol, associative);
                    let mut rewritten_operands =
                        Vec::with_capacity(target_operands.len() - consumed.len() + 1);
                    let mut inserted_to = false;
                    let mut consumed_index = 0;
                    for (index, operand) in target_operands.iter().enumerate() {
                        if consumed_index < consumed.len() && consumed[consumed_index] == index {
                            if !inserted_to {
                                rewritten_operands.push(apply_substitution_term(to, &substitution));
                                inserted_to = true;
                            }
                            consumed_index += 1;
                        } else {
                            rewritten_operands
                                .push(apply_substitution_term(operand, &substitution));
                        }
                    }
                    if !inserted_to {
                        rewritten_operands.push(apply_substitution_term(to, &substitution));
                    }
                    let replacement = rebuild_ac_term(rewritten_operands, symbol);
                    let replaced_base = replace_term_at(base, &position, replacement);
                    let replaced_atom =
                        replace_atom_side(&target_literal.atom, side, replaced_base);

                    let mut expected = Vec::with_capacity(
                        equation_clause.len() + shifted_target.len().saturating_sub(1),
                    );
                    for (index, literal) in equation_clause.iter().enumerate() {
                        if index != equation_index {
                            expected.push(apply_substitution_literal(literal, &substitution));
                        }
                    }
                    for (index, literal) in shifted_target.iter().enumerate() {
                        if index != target_index {
                            expected.push(apply_substitution_literal(literal, &substitution));
                        } else {
                            expected.push(Literal {
                                positive: literal.positive,
                                atom: apply_substitution_atom(&replaced_atom, &substitution),
                            });
                        }
                    }
                    if clause_alpha_equiv(&expected, goal)
                        || clause_alpha_equiv(&condense_clause(&expected), &condense_clause(goal))
                        || ac_clause_alpha_equiv(
                            &expected,
                            goal,
                            commutative,
                            associative,
                            limits,
                            &std::cell::Cell::new(false),
                        )
                        || ac_clause_alpha_equiv(
                            &condense_clause(&expected),
                            &condense_clause(goal),
                            commutative,
                            associative,
                            limits,
                            &std::cell::Cell::new(false),
                        )
                    {
                        return AcReplay::Matched;
                    }
                    if budget.exhausted.get() {
                        return AcReplay::BudgetExhausted;
                    }
                }
            }
        }
    }
    if budget.exhausted.get() {
        AcReplay::BudgetExhausted
    } else {
        AcReplay::NotFound
    }
}

pub(super) fn rebuild_ac_term(mut operands: Vec<Term>, symbol: mrs_core::SymbolId) -> Term {
    if operands.len() == 1 {
        // AC rewriting works in a semigroup, not a monoid. If the rewrite
        // consumes every operand, there is no remaining f-context to rebuild.
        return operands.pop().expect("one operand");
    }
    let mut result = operands
        .pop()
        .expect("AC subset rewrite retains an operand");
    while let Some(operand) = operands.pop() {
        result = Term::app(symbol, vec![operand, result]);
    }
    result
}

#[allow(clippy::type_complexity)]
pub(super) fn match_ac_operand_subset(
    pattern: &Term,
    target: &Term,
    symbol: mrs_core::SymbolId,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> Option<Option<(HashMap<VarId, Term>, Vec<usize>)>> {
    let Term::App(pattern_symbol, _) = pattern else {
        return Some(None);
    };
    if *pattern_symbol != symbol {
        return Some(None);
    }
    let pattern_operands = flatten_ac_term(pattern, symbol, associative);
    let target_operands = flatten_ac_term(target, symbol, associative);
    if pattern_operands.len() < 2 {
        return Some(None);
    }
    if commutative.contains(&symbol) && pattern_operands.len() <= target_operands.len() {
        let mut used = vec![false; target_operands.len()];
        let mut chosen = Vec::with_capacity(pattern_operands.len());
        let mut substitution = HashMap::new();
        if match_subset_operands(
            &pattern_operands,
            &target_operands,
            0,
            &mut used,
            &mut chosen,
            &mut substitution,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            chosen.sort_unstable();
            return Some(Some((substitution, chosen)));
        }
        if budget.exhausted.get() {
            return None;
        }
        // AC subset matching above pairs each pattern operand with one target
        // operand. It cannot, for example, bind a repeated source variable X
        // to `meet(a,b)` when the target's flattened meet operands are `a,b,...`.
        // Associative matching is a sound subset of AC matching, so the common
        // contiguous case also works when the symbol is known to be AC.
    }

    match_associative_operand_subset(
        &pattern_operands,
        &target_operands,
        symbol,
        rigid,
        commutative,
        associative,
        budget,
    )
}

#[allow(clippy::type_complexity)]
pub(super) fn match_associative_operand_subset(
    pattern_operands: &[&Term],
    target_operands: &[&Term],
    symbol: mrs_core::SymbolId,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> Option<Option<(HashMap<VarId, Term>, Vec<usize>)>> {
    for start in 0..target_operands.len() {
        for end in start + 2..=target_operands.len() {
            if !budget.consume() {
                return None;
            }
            let mut substitution = HashMap::new();
            if match_assoc_exact(
                symbol,
                pattern_operands,
                &target_operands[start..end],
                &mut substitution,
                rigid,
                commutative,
                associative,
                budget,
            ) {
                return Some(Some((substitution, (start..end).collect())));
            }
            if budget.exhausted.get() {
                return None;
            }
        }
    }
    Some(None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_assoc_exact(
    symbol: mrs_core::SymbolId,
    pattern: &[&Term],
    target: &[&Term],
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if pattern.is_empty() {
        return target.is_empty();
    }
    let current = apply_substitution_term(pattern[0], substitution);
    let Term::Var(var) = &current else {
        if target.is_empty() {
            return false;
        }
        let mut next = substitution.clone();
        if !rigid_match_term(
            &current,
            target[0],
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            return false;
        }
        if match_assoc_exact(
            symbol,
            &pattern[1..],
            &target[1..],
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            *substitution = next;
            return true;
        }
        return false;
    };

    if rigid.contains(var) {
        if !target.is_empty() && *target[0] == Term::Var(*var) {
            return match_assoc_exact(
                symbol,
                &pattern[1..],
                &target[1..],
                substitution,
                rigid,
                commutative,
                associative,
                budget,
            );
        }
        return false;
    }

    // A pattern variable can absorb a non-empty contiguous target sequence.
    let max_length = target.len().saturating_sub(pattern.len() - 1);
    if max_length == 0 {
        return false;
    }
    for length in 1..=max_length {
        if !budget.consume() {
            return false;
        }
        let mut value = target[0].clone();
        for operand in &target[1..length] {
            value = Term::app(symbol, vec![value, (*operand).clone()]);
        }
        if rigid.contains(var) || value.free_vars().contains(var) {
            continue;
        }
        let mut next = substitution.clone();
        next.insert(*var, value);
        if match_assoc_exact(
            symbol,
            &pattern[1..],
            &target[length..],
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            *substitution = next;
            return true;
        }
        if budget.exhausted.get() {
            return false;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_subset_operands(
    pattern: &[&Term],
    target: &[&Term],
    index: usize,
    used: &mut [bool],
    chosen: &mut Vec<usize>,
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if index == pattern.len() {
        return true;
    }
    for candidate in 0..target.len() {
        if used[candidate] {
            continue;
        }
        let mut next = substitution.clone();
        if !rigid_match_term(
            pattern[index],
            target[candidate],
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            continue;
        }
        used[candidate] = true;
        chosen.push(candidate);
        if match_subset_operands(
            pattern,
            target,
            index + 1,
            used,
            chosen,
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            *substitution = next;
            return true;
        }
        chosen.pop();
        used[candidate] = false;
        if budget.exhausted.get() {
            return false;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rigid_match_term(
    pattern: &Term,
    target: &Term,
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> bool {
    if !budget.consume() {
        return false;
    }
    let pattern = apply_substitution_term(pattern, substitution);
    let target = apply_substitution_term(target, substitution);
    if pattern == target {
        return true;
    }
    match (&pattern, &target) {
        (Term::Var(var), term) => {
            if rigid.contains(var) || term.free_vars().contains(var) {
                return false;
            }
            substitution.insert(*var, term.clone());
            true
        }
        (_, Term::Var(_)) => false,
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            if left_symbol != right_symbol {
                return false;
            }
            if associative.contains(left_symbol) {
                let left = flatten_ac_term(&pattern, *left_symbol, associative);
                let right = flatten_ac_term(&target, *left_symbol, associative);
                if commutative.contains(left_symbol) {
                    if left.len() > right.len() {
                        return false;
                    }
                    let mut pattern_sorted: Vec<&Term> = left.clone();
                    pattern_sorted.sort_by_key(|t| {
                        let applied = apply_substitution_term(t, substitution);
                        matches!(applied, Term::Var(v) if !rigid.contains(&v))
                    });
                    let mut used = vec![false; right.len()];
                    return match_ac_operands(
                        *left_symbol,
                        &pattern_sorted,
                        &right,
                        0,
                        &mut used,
                        substitution,
                        rigid,
                        commutative,
                        associative,
                        budget,
                    );
                }
                match_assoc_sequence(
                    *left_symbol,
                    &left,
                    &right,
                    0,
                    0,
                    substitution,
                    rigid,
                    commutative,
                    associative,
                    budget,
                )
            } else if left_args.len() != right_args.len() {
                false
            } else {
                left_args
                    .iter()
                    .zip(right_args.iter())
                    .all(|(left, right)| {
                        rigid_match_term(
                            left,
                            right,
                            substitution,
                            rigid,
                            commutative,
                            associative,
                            budget,
                        )
                    })
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_assoc_sequence(
    symbol: mrs_core::SymbolId,
    pattern: &[&Term],
    target: &[&Term],
    pattern_index: usize,
    target_index: usize,
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if pattern_index == pattern.len() {
        return target_index == target.len();
    }
    let remaining_pattern = pattern.len() - pattern_index - 1;
    if target.len().saturating_sub(target_index) <= remaining_pattern {
        return false;
    }
    let current = apply_substitution_term(pattern[pattern_index], substitution);
    if let Term::Var(var) = &current {
        if rigid.contains(var) {
            if target_index < target.len() && *target[target_index] == Term::Var(*var) {
                return match_assoc_sequence(
                    symbol,
                    pattern,
                    target,
                    pattern_index + 1,
                    target_index + 1,
                    substitution,
                    rigid,
                    commutative,
                    associative,
                    budget,
                );
            }
            return false;
        }
        let max_segment = target.len() - target_index - remaining_pattern;
        for length in 1..=max_segment {
            if !budget.consume() {
                return false;
            }
            let mut segment = (*target[target_index]).clone();
            for operand in &target[target_index + 1..target_index + length] {
                segment = Term::app(symbol, vec![segment, (*operand).clone()]);
            }
            let mut next = substitution.clone();
            if !rigid.contains(var) && !segment.free_vars().contains(var) {
                next.insert(*var, segment);
                if match_assoc_sequence(
                    symbol,
                    pattern,
                    target,
                    pattern_index + 1,
                    target_index + length,
                    &mut next,
                    rigid,
                    commutative,
                    associative,
                    budget,
                ) {
                    *substitution = next;
                    return true;
                }
            }
            if budget.exhausted.get() {
                return false;
            }
        }
        return false;
    }
    if target_index >= target.len() {
        return false;
    }
    let mut next = substitution.clone();
    if rigid_match_term(
        &current,
        target[target_index],
        &mut next,
        rigid,
        commutative,
        associative,
        budget,
    ) && match_assoc_sequence(
        symbol,
        pattern,
        target,
        pattern_index + 1,
        target_index + 1,
        &mut next,
        rigid,
        commutative,
        associative,
        budget,
    ) {
        *substitution = next;
        true
    } else {
        false
    }
}

pub(super) fn for_each_combination<T: Copy>(
    items: &[T],
    k: usize,
    budget: &AcUnifierBudget,
    callback: &mut dyn FnMut(&[T]) -> bool,
) -> bool {
    fn backtrack<T: Copy>(
        items: &[T],
        k: usize,
        start: usize,
        current: &mut Vec<T>,
        budget: &AcUnifierBudget,
        callback: &mut dyn FnMut(&[T]) -> bool,
    ) -> bool {
        if !budget.consume() {
            return false;
        }
        if current.len() == k {
            return callback(current);
        }
        let needed = k - current.len();
        if items.len() - start < needed {
            return false;
        }
        for i in start..=items.len() - needed {
            current.push(items[i]);
            if backtrack(items, k, i + 1, current, budget, callback) {
                return true;
            }
            current.pop();
            if budget.exhausted.get() {
                return false;
            }
        }
        false
    }

    let mut current = Vec::with_capacity(k);
    backtrack(items, k, 0, &mut current, budget, callback)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn match_ac_operands(
    symbol: mrs_core::SymbolId,
    pattern: &[&Term],
    target: &[&Term],
    pattern_index: usize,
    used: &mut [bool],
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    budget: &AcUnifierBudget,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if pattern_index == pattern.len() {
        return used.iter().all(|&u| u);
    }

    let current = apply_substitution_term(pattern[pattern_index], substitution);
    if let Term::Var(var) = &current
        && !rigid.contains(var)
    {
        let unused_indices: Vec<usize> = (0..target.len()).filter(|&i| !used[i]).collect();
        let remaining_pattern = pattern.len() - pattern_index - 1;
        if unused_indices.len() <= remaining_pattern {
            return false;
        }
        if pattern_index == pattern.len() - 1 {
            let segment = if unused_indices.len() == 1 {
                (*target[unused_indices[0]]).clone()
            } else {
                rebuild_ac_term(
                    unused_indices
                        .iter()
                        .map(|&i| (*target[i]).clone())
                        .collect(),
                    symbol,
                )
            };
            if !segment.free_vars().contains(var) {
                substitution.insert(*var, segment);
                for &i in &unused_indices {
                    used[i] = true;
                }
                return true;
            }
            return false;
        }

        let max_k = unused_indices.len() - remaining_pattern;
        for k in 1..=max_k {
            if !budget.consume() {
                return false;
            }
            let mut matched = false;
            for_each_combination(&unused_indices, k, budget, &mut |subset| {
                let segment = if subset.len() == 1 {
                    (*target[subset[0]]).clone()
                } else {
                    rebuild_ac_term(
                        subset.iter().map(|&i| (*target[i]).clone()).collect(),
                        symbol,
                    )
                };
                if !segment.free_vars().contains(var) {
                    let mut next = substitution.clone();
                    next.insert(*var, segment);
                    for &i in subset {
                        used[i] = true;
                    }
                    if match_ac_operands(
                        symbol,
                        pattern,
                        target,
                        pattern_index + 1,
                        used,
                        &mut next,
                        rigid,
                        commutative,
                        associative,
                        budget,
                    ) {
                        *substitution = next;
                        matched = true;
                        return true;
                    }
                    for &i in subset {
                        used[i] = false;
                    }
                }
                false
            });
            if matched {
                return true;
            }
            if budget.exhausted.get() {
                return false;
            }
        }
        return false;
    }

    for candidate in 0..target.len() {
        if used[candidate] {
            continue;
        }
        let mut next = substitution.clone();
        if !rigid_match_term(
            &current,
            target[candidate],
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            if budget.exhausted.get() {
                return false;
            }
            continue;
        }
        used[candidate] = true;
        if match_ac_operands(
            symbol,
            pattern,
            target,
            pattern_index + 1,
            used,
            &mut next,
            rigid,
            commutative,
            associative,
            budget,
        ) {
            *substitution = next;
            return true;
        }
        used[candidate] = false;
        if budget.exhausted.get() {
            return false;
        }
    }
    false
}

/// Result of replaying an AC superposition, distinguishing "no superposition
/// of the cited parents yields the conclusion" from "the budget ran out before
/// the comparison could decide".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AcReplay {
    Matched,
    NotFound,
    BudgetExhausted,
}

/// Checks whether two terms are equal modulo AC without allowing variable renaming.
pub(super) fn ac_terms_equal_mod(
    left: &Term,
    right: &Term,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
) -> bool {
    if left == right {
        return true;
    }
    let mut steps = 0;
    ac_term_matches(
        left,
        right,
        &mut HashMap::new(),
        &mut HashMap::new(),
        commutative,
        associative,
        &mut steps,
        limits,
        &mut |mapping, _reverse, _steps| mapping.iter().all(|(k, v)| k == v),
    )
}

pub(super) fn ac_superposition_replay(
    equation_clause: &[Literal],
    target_clause: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
) -> AcReplay {
    let exhausted = std::cell::Cell::new(false);
    let unifier_budget = AcUnifierBudget::new(limits.max_ac_unifier_steps);
    let target_shift = max_var_clause(equation_clause).saturating_add(1);
    let mut shifted_target = target_clause.to_vec();
    shift_clause(&mut shifted_target, target_shift);
    let rigid_target_vars: HashSet<VarId> = shifted_target
        .iter()
        .flat_map(|literal| literal.atom.free_vars())
        .collect();
    for (equation_index, equation_literal) in equation_clause.iter().enumerate() {
        if unifier_budget.exhausted.get() {
            break;
        }
        if !equation_literal.positive {
            continue;
        }
        let Atom::Eq(left, right) = &equation_literal.atom else {
            continue;
        };
        for (from, to) in [(left, right), (right, left)] {
            if unifier_budget.exhausted.get() {
                break;
            }
            if matches!(from, Term::Var(_)) {
                continue;
            }
            for (target_index, target_literal) in shifted_target.iter().enumerate() {
                if unifier_budget.exhausted.get() {
                    break;
                }
                for (side, position) in atom_term_positions(&target_literal.atom) {
                    if unifier_budget.exhausted.get() {
                        break;
                    }
                    let base = match &target_literal.atom {
                        Atom::Pred(_, args) => args.get(side),
                        Atom::Eq(left, right) => Some(if side == 0 { left } else { right }),
                    };
                    let Some(base) = base else { continue };
                    let Some(subterm) = term_at_position(base, &position) else {
                        continue;
                    };
                    let matched = for_each_ac_unifier(
                        from,
                        subterm,
                        &mut HashMap::new(),
                        commutative,
                        associative,
                        limits,
                        &unifier_budget,
                        &mut |substitution| {
                            if substitution
                                .keys()
                                .any(|variable| rigid_target_vars.contains(variable))
                            {
                                return false;
                            }
                            let from_sub = apply_substitution_term(from, substitution);
                            let subterm_sub = apply_substitution_term(subterm, substitution);
                            if !ac_terms_equal_mod(
                                &from_sub,
                                &subterm_sub,
                                commutative,
                                associative,
                                limits,
                            ) {
                                return false;
                            }
                            let replacement = apply_substitution_term(to, substitution);
                            let replaced_base = replace_term_at(base, &position, replacement);
                            let replaced_atom =
                                replace_atom_side(&target_literal.atom, side, replaced_base);
                            let mut expected = Vec::new();
                            for (index, literal) in equation_clause.iter().enumerate() {
                                if index != equation_index {
                                    expected
                                        .push(apply_substitution_literal(literal, substitution));
                                }
                            }
                            for (index, literal) in shifted_target.iter().enumerate() {
                                if index != target_index {
                                    expected
                                        .push(apply_substitution_literal(literal, substitution));
                                } else {
                                    expected.push(Literal {
                                        positive: literal.positive,
                                        atom: apply_substitution_atom(&replaced_atom, substitution),
                                    });
                                }
                            }
                            clause_alpha_equiv(&expected, goal)
                                || clause_alpha_equiv(
                                    &condense_clause(&expected),
                                    &condense_clause(goal),
                                )
                                || ac_clause_alpha_equiv(
                                    &expected,
                                    goal,
                                    commutative,
                                    associative,
                                    limits,
                                    &exhausted,
                                )
                                || ac_clause_alpha_equiv(
                                    &condense_clause(&expected),
                                    &condense_clause(goal),
                                    commutative,
                                    associative,
                                    limits,
                                    &exhausted,
                                )
                        },
                    );
                    if matched {
                        return AcReplay::Matched;
                    }
                }
            }
        }
    }
    if exhausted.get() || unifier_budget.exhausted.get() {
        AcReplay::BudgetExhausted
    } else {
        AcReplay::NotFound
    }
}

/// Bounds the total AC-unifier search performed during one replay. AC
/// multiset matching can have factorially many candidate pairings, so counting
/// only the later equivalence checks does not bound the replay's actual work.
pub(super) struct AcUnifierBudget {
    remaining: std::cell::Cell<usize>,
    exhausted: std::cell::Cell<bool>,
}

impl AcUnifierBudget {
    fn new(limit: usize) -> Self {
        Self {
            remaining: std::cell::Cell::new(limit),
            exhausted: std::cell::Cell::new(false),
        }
    }

    fn consume(&self) -> bool {
        if self.remaining.get() == 0 {
            self.exhausted.set(true);
            return false;
        }
        self.remaining.set(self.remaining.get() - 1);
        true
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn for_each_ac_unifier(
    left: &Term,
    right: &Term,
    substitution: &mut HashMap<VarId, Term>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    budget: &AcUnifierBudget,
    callback: &mut dyn FnMut(&HashMap<VarId, Term>) -> bool,
) -> bool {
    if !budget.consume() {
        return false;
    }
    let left_sub = apply_substitution_term(left, substitution);
    let right_sub = apply_substitution_term(right, substitution);
    if left_sub == right_sub {
        return callback(substitution);
    }
    match (&left_sub, &right_sub) {
        (Term::Var(var), term) | (term, Term::Var(var)) => {
            if occurs(*var, term, substitution) {
                false
            } else {
                let mut next = substitution.clone();
                next.insert(*var, term.clone());
                callback(&next)
            }
        }
        (Term::App(left_symbol, _), Term::App(right_symbol, _))
            if left_symbol == right_symbol
                && associative.contains(left_symbol)
                && commutative.contains(left_symbol) =>
        {
            let left_leaves = flatten_ac_term(&left_sub, *left_symbol, associative);
            let right_leaves = flatten_ac_term(&right_sub, *right_symbol, associative);
            if left_leaves.len() != right_leaves.len() {
                return false;
            }
            let mut used = vec![false; right_leaves.len()];
            for_each_ac_unify_multiset(
                &left_leaves,
                &right_leaves,
                0,
                &mut used,
                substitution,
                commutative,
                associative,
                limits,
                budget,
                callback,
            )
        }
        (Term::App(left_symbol, _), Term::App(right_symbol, _))
            if left_symbol == right_symbol && associative.contains(left_symbol) =>
        {
            let left_leaves = flatten_ac_term(&left_sub, *left_symbol, associative);
            let right_leaves = flatten_ac_term(&right_sub, *right_symbol, associative);
            for_each_assoc_sequence_unifier(
                *left_symbol,
                &left_leaves,
                &right_leaves,
                0,
                0,
                substitution,
                commutative,
                associative,
                limits,
                budget,
                callback,
            )
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args))
            if left_symbol == right_symbol
                && commutative.contains(left_symbol)
                && left_args.len() == 2
                && right_args.len() == 2 =>
        {
            let mut direct = substitution.clone();
            let found = for_each_ac_unifier(
                &left_args[0],
                &right_args[0],
                &mut direct,
                commutative,
                associative,
                limits,
                budget,
                &mut |sub0| {
                    let mut sub0 = sub0.clone();
                    for_each_ac_unifier(
                        &left_args[1],
                        &right_args[1],
                        &mut sub0,
                        commutative,
                        associative,
                        limits,
                        budget,
                        callback,
                    )
                },
            );
            if found {
                return true;
            }
            let mut swapped = substitution.clone();
            for_each_ac_unifier(
                &left_args[0],
                &right_args[1],
                &mut swapped,
                commutative,
                associative,
                limits,
                budget,
                &mut |sub0| {
                    let mut sub0 = sub0.clone();
                    for_each_ac_unifier(
                        &left_args[1],
                        &right_args[0],
                        &mut sub0,
                        commutative,
                        associative,
                        limits,
                        budget,
                        callback,
                    )
                },
            )
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                return false;
            }
            #[allow(clippy::too_many_arguments)]
            fn unify_args_rec(
                left_args: &[Term],
                right_args: &[Term],
                idx: usize,
                subst: &mut HashMap<VarId, Term>,
                commutative: &HashSet<mrs_core::SymbolId>,
                associative: &HashSet<mrs_core::SymbolId>,
                limits: VerificationLimits,
                budget: &AcUnifierBudget,
                callback: &mut dyn FnMut(&HashMap<VarId, Term>) -> bool,
            ) -> bool {
                if idx == left_args.len() {
                    return callback(subst);
                }
                for_each_ac_unifier(
                    &left_args[idx],
                    &right_args[idx],
                    subst,
                    commutative,
                    associative,
                    limits,
                    budget,
                    &mut |next_sub| {
                        unify_args_rec(
                            left_args,
                            right_args,
                            idx + 1,
                            &mut next_sub.clone(),
                            commutative,
                            associative,
                            limits,
                            budget,
                            callback,
                        )
                    },
                )
            }
            unify_args_rec(
                left_args,
                right_args,
                0,
                substitution,
                commutative,
                associative,
                limits,
                budget,
                callback,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn for_each_ac_unify_multiset(
    left: &[&Term],
    right: &[&Term],
    index: usize,
    used: &mut [bool],
    substitution: &mut HashMap<VarId, Term>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    budget: &AcUnifierBudget,
    callback: &mut dyn FnMut(&HashMap<VarId, Term>) -> bool,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if index == left.len() {
        return callback(substitution);
    }
    for right_index in 0..right.len() {
        if budget.exhausted.get() {
            return false;
        }
        if used[right_index] {
            continue;
        }
        used[right_index] = true;
        let mut next = substitution.clone();
        let found = for_each_ac_unifier(
            left[index],
            right[right_index],
            &mut next,
            commutative,
            associative,
            limits,
            budget,
            &mut |sub| {
                for_each_ac_unify_multiset(
                    left,
                    right,
                    index + 1,
                    used,
                    &mut sub.clone(),
                    commutative,
                    associative,
                    limits,
                    budget,
                    callback,
                )
            },
        );
        used[right_index] = false;
        if found {
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(super) fn for_each_assoc_sequence_unifier(
    symbol: mrs_core::SymbolId,
    left: &[&Term],
    right: &[&Term],
    l_idx: usize,
    r_idx: usize,
    substitution: &mut HashMap<VarId, Term>,
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    budget: &AcUnifierBudget,
    callback: &mut dyn FnMut(&HashMap<VarId, Term>) -> bool,
) -> bool {
    if !budget.consume() {
        return false;
    }
    if l_idx == left.len() {
        return if r_idx == right.len() {
            callback(substitution)
        } else {
            false
        };
    }
    if r_idx == right.len() {
        return false;
    }

    let left_rem = left.len() - l_idx;
    let right_rem = right.len() - r_idx;

    let l_curr = apply_substitution_term(left[l_idx], substitution);
    let r_curr = apply_substitution_term(right[r_idx], substitution);

    if l_curr == r_curr {
        let found = for_each_assoc_sequence_unifier(
            symbol,
            left,
            right,
            l_idx + 1,
            r_idx + 1,
            substitution,
            commutative,
            associative,
            limits,
            budget,
            callback,
        );
        if found {
            return true;
        }
    }

    let l_var = match &l_curr {
        Term::Var(v) if !substitution.contains_key(v) => Some(*v),
        _ => None,
    };
    let r_var = match &r_curr {
        Term::Var(v) if !substitution.contains_key(v) => Some(*v),
        _ => None,
    };

    if let Some(v) = l_var {
        let max_k = right_rem.saturating_sub(left_rem - 1);
        for k in 1..=max_k {
            if budget.exhausted.get() {
                return false;
            }
            let mut value = (*right[r_idx]).clone();
            for operand in &right[r_idx + 1..r_idx + k] {
                value = Term::app(symbol, vec![value, (*operand).clone()]);
            }
            let value_sub = apply_substitution_term(&value, substitution);
            if occurs(v, &value_sub, substitution) {
                continue;
            }
            let mut next = substitution.clone();
            next.insert(v, value_sub);
            let found = for_each_assoc_sequence_unifier(
                symbol,
                left,
                right,
                l_idx + 1,
                r_idx + k,
                &mut next,
                commutative,
                associative,
                limits,
                budget,
                callback,
            );
            if found {
                return true;
            }
        }
    }

    if let Some(v) = r_var {
        let min_k = if l_var.is_some() { 2 } else { 1 };
        let max_k = left_rem.saturating_sub(right_rem - 1);
        for k in min_k..=max_k {
            if budget.exhausted.get() {
                return false;
            }
            let mut value = (*left[l_idx]).clone();
            for operand in &left[l_idx + 1..l_idx + k] {
                value = Term::app(symbol, vec![value, (*operand).clone()]);
            }
            let value_sub = apply_substitution_term(&value, substitution);
            if occurs(v, &value_sub, substitution) {
                continue;
            }
            let mut next = substitution.clone();
            next.insert(v, value_sub);
            let found = for_each_assoc_sequence_unifier(
                symbol,
                left,
                right,
                l_idx + k,
                r_idx + 1,
                &mut next,
                commutative,
                associative,
                limits,
                budget,
                callback,
            );
            if found {
                return true;
            }
        }
    }

    if l_var.is_some() || r_var.is_some() {
        return false;
    }

    for_each_ac_unifier(
        &l_curr,
        &r_curr,
        substitution,
        commutative,
        associative,
        limits,
        budget,
        &mut |next_sub| {
            for_each_assoc_sequence_unifier(
                symbol,
                left,
                right,
                l_idx + 1,
                r_idx + 1,
                &mut next_sub.clone(),
                commutative,
                associative,
                limits,
                budget,
                callback,
            )
        },
    )
}

pub(super) fn verify_paramodulation(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
    background_commutative: &HashSet<mrs_core::SymbolId>,
    background_associative: &HashSet<mrs_core::SymbolId>,
) -> KernelVerdict {
    if parents.len() != 2 {
        return KernelVerdict::Rejected("paramodulation must have two parents".into());
    }
    let first = verify_superposition(
        parents,
        conclusion,
        limits,
        background_commutative,
        background_associative,
    );
    if matches!(first, KernelVerdict::Certified) {
        return first;
    }
    let reversed = [parents[1].clone(), parents[0].clone()];
    let second = verify_superposition(
        &reversed,
        conclusion,
        limits,
        background_commutative,
        background_associative,
    );
    if matches!(second, KernelVerdict::Certified) {
        second
    } else if matches!(first, KernelVerdict::Inconclusive(_)) {
        first
    } else {
        second
    }
}

/// Shape of a recorded exact AC match, translated into kernel variable ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AcWitnessKind {
    Whole,
    Subset,
    AssocSegment,
    Resolution,
}

/// An `ac_witness(...)` annotation translated from producer variable *names*
/// into this kernel's standardized-apart frame: first-parent variables keep
/// their lowered ids, second-parent variables are shifted by the same shift
/// the search replay applies. Kernel lowering assigns ids by encounter
/// order per clause, so the producer's `X12` cannot be read as a kernel id —
/// translation goes through each parent's recorded variable names.
#[derive(Clone, Debug)]
pub(crate) struct AcWitness {
    pub(crate) kind: AcWitnessKind,
    /// Superposition: equation literal index. Resolution: left literal index.
    pub(crate) first_lit: usize,
    pub(crate) orientation_left: bool,
    /// Superposition: target literal index. Resolution: right literal index.
    pub(crate) second_lit: usize,
    pub(crate) term_path: Vec<usize>,
    pub(crate) consumed: Vec<usize>,
    pub(crate) substitution: HashMap<VarId, Term>,
}

fn ac_witness_var_number(name: &str) -> Option<usize> {
    name.strip_prefix('X')?.parse().ok()
}

/// Translate a parsed `ac_witness(...)` into kernel ids, or `None` when any
/// part is malformed or unresolvable (the caller then simply replays without
/// a witness, falling back to search). Binding terms are size- and
/// depth-capped by the verification limits.
pub(super) fn translate_ac_witness(
    info: &mrs_tptp::proover::AcWitnessInfo<'_>,
    first_var_names: &HashMap<VarId, String>,
    second_var_names: &HashMap<VarId, String>,
    second_shift: VarId,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
) -> Option<AcWitness> {
    let kind = match info.kind {
        "whole" => AcWitnessKind::Whole,
        "subset" => AcWitnessKind::Subset,
        "assoc_segment" => AcWitnessKind::AssocSegment,
        "resolution" => AcWitnessKind::Resolution,
        _ => return None,
    };
    if info.bindings.len() > limits.max_equivalence_steps
        || info.term_path.len() > limits.max_term_depth
        || info.consumed.len() > limits.max_clause_literals
    {
        return None;
    }
    let first_by_name: HashMap<&str, VarId> = first_var_names
        .iter()
        .map(|(id, name)| (name.as_str(), *id))
        .collect();
    let second_by_name: HashMap<&str, VarId> = second_var_names
        .iter()
        .map(|(id, name)| (name.as_str(), *id))
        .collect();
    // Producer frame: first-parent variables are numbered below this offset,
    // second-parent variables at or above it. This recovers the producer's
    // renaming offset from the first parent's own variable names.
    let name_offset = first_var_names
        .values()
        .filter_map(|name| ac_witness_var_number(name))
        .max()
        .map_or(0, |max| max + 1);
    let resolve_var = |name: &str| -> Option<VarId> {
        let number = ac_witness_var_number(name)?;
        if number >= name_offset {
            let original = format!("X{}", number - name_offset);
            second_by_name
                .get(original.as_str())
                .map(|id| id.saturating_add(second_shift))
        } else {
            first_by_name.get(name).copied()
        }
    };
    fn convert_term(
        term: &mrs_tptp::proover::AcWitnessTerm<'_>,
        depth: usize,
        nodes: &mut usize,
        resolve_var: &dyn Fn(&str) -> Option<VarId>,
        symbols: &mut SymbolTable,
        limits: VerificationLimits,
    ) -> Option<Term> {
        if depth > limits.max_term_depth {
            return None;
        }
        *nodes += 1;
        if *nodes > limits.max_formula_nodes {
            return None;
        }
        match term {
            mrs_tptp::proover::AcWitnessTerm::Var(name) => Some(Term::Var(resolve_var(name)?)),
            mrs_tptp::proover::AcWitnessTerm::Const(name) => {
                Some(Term::App(symbols.intern(name), Vec::new()))
            }
            mrs_tptp::proover::AcWitnessTerm::App(name, args) => {
                let symbol = symbols.intern(name);
                let mut converted = Vec::with_capacity(args.len());
                for arg in args {
                    converted.push(convert_term(
                        arg,
                        depth + 1,
                        nodes,
                        resolve_var,
                        symbols,
                        limits,
                    )?);
                }
                Some(Term::App(symbol, converted))
            }
        }
    }
    let mut nodes = 0usize;
    let mut substitution = HashMap::new();
    for (var_name, term) in &info.bindings {
        let var = resolve_var(var_name)?;
        let value = convert_term(term, 0, &mut nodes, &resolve_var, symbols, limits)?;
        substitution.insert(var, value);
    }
    Some(AcWitness {
        kind,
        first_lit: info.eq_lit,
        orientation_left: info.orientation_left,
        second_lit: info.target_lit,
        term_path: info.term_path.clone(),
        consumed: info.consumed.clone(),
        substitution,
    })
}

fn inconclusive(reason: impl Into<String>) -> KernelVerdict {
    KernelVerdict::Inconclusive(format!("ac witness: {}", reason.into()))
}

/// Deterministic replay of one recorded AC superposition match.
///
/// Validates, with no search over positions, orientations, pairings or
/// segments: the cited equation literal and orientation, the exact target
/// subterm, σ binding no (shifted) target variable, `σ(from)` equivalent
/// modulo the cited AC axioms to the whole subterm (`Whole`) or to the
/// rebuilt consumed operands (`Subset`/`AssocSegment`, with the shape
/// constraints commutativity resp. contiguity), and the recomputed
/// resolvent equal to the conclusion modulo renaming/condensation/AC.
/// Any failure is `Inconclusive` — the witness is an accelerator for the
/// search replay, never an alternative acceptance path.
pub(super) fn verify_ac_superposition_exact(
    equation_clause: &[Literal],
    target_clause: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    witness: &AcWitness,
) -> KernelVerdict {
    if matches!(witness.kind, AcWitnessKind::Resolution) {
        return inconclusive("superposition witness has resolution kind");
    }
    let Some(equation_literal) = equation_clause.get(witness.first_lit) else {
        return inconclusive("equation literal index out of range");
    };
    if !equation_literal.positive {
        return inconclusive("equation literal is not positive");
    }
    let Atom::Eq(eq_left, eq_right) = &equation_literal.atom else {
        return inconclusive("equation literal is not an equality");
    };
    let (from, to) = if witness.orientation_left {
        (eq_left, eq_right)
    } else {
        (eq_right, eq_left)
    };
    if matches!(from, Term::Var(_)) {
        return inconclusive("equation side is a variable");
    }
    let target_shift = max_var_clause(equation_clause).saturating_add(1);
    let mut shifted_target = target_clause.to_vec();
    shift_clause(&mut shifted_target, target_shift);
    let Some(target_literal) = shifted_target.get(witness.second_lit) else {
        return inconclusive("target literal index out of range");
    };
    let Some(subterm) = lit_subterm(&target_literal.atom, &witness.term_path) else {
        return inconclusive("term path selects no subterm");
    };
    let rigid_target_vars: HashSet<VarId> = shifted_target
        .iter()
        .flat_map(|literal| literal.atom.free_vars())
        .collect();
    if witness
        .substitution
        .keys()
        .any(|var| rigid_target_vars.contains(var))
    {
        return inconclusive("substitution binds a target variable");
    }
    let substitution = &witness.substitution;
    let from_sub = apply_substitution_term(from, substitution);
    let replacement = match witness.kind {
        AcWitnessKind::Whole => {
            let subterm_sub = apply_substitution_term(&subterm, substitution);
            if !ac_terms_equal_mod(&from_sub, &subterm_sub, commutative, associative, limits) {
                return inconclusive("σ(from) is not AC-equivalent to the target subterm");
            }
            apply_substitution_term(to, substitution)
        }
        AcWitnessKind::Subset | AcWitnessKind::AssocSegment => {
            let (Term::App(symbol, _), Term::App(from_symbol, _)) = (&subterm, from) else {
                return inconclusive("subset match requires function applications");
            };
            if symbol != from_symbol {
                return inconclusive("subset match symbols differ");
            }
            let symbol = *symbol;
            if !associative.contains(&symbol) {
                return inconclusive("subset symbol is not associative");
            }
            if witness.kind == AcWitnessKind::Subset && !commutative.contains(&symbol) {
                return inconclusive("subset symbol is not commutative");
            }
            let pattern_operands = flatten_ac_term(from, symbol, associative);
            if pattern_operands.len() < 2 {
                return inconclusive("subset pattern has fewer than two operands");
            }
            let target_operands = flatten_ac_term(&subterm, symbol, associative);
            if target_operands.len() < 2 || witness.consumed.len() < 2 {
                return inconclusive("subset match consumes fewer than two operands");
            }
            if witness.consumed.windows(2).any(|pair| pair[1] <= pair[0]) {
                return inconclusive("consumed operands are not strictly increasing");
            }
            if witness.kind == AcWitnessKind::AssocSegment
                && witness
                    .consumed
                    .windows(2)
                    .any(|pair| pair[1] != pair[0] + 1)
            {
                return inconclusive("associative segment is not contiguous");
            }
            if witness
                .consumed
                .iter()
                .any(|index| *index >= target_operands.len())
            {
                return inconclusive("consumed operand index out of range");
            }
            let consumed_term = rebuild_ac_term(
                witness
                    .consumed
                    .iter()
                    .map(|&index| target_operands[index].clone())
                    .collect(),
                symbol,
            );
            let consumed_sub = apply_substitution_term(&consumed_term, substitution);
            if !ac_terms_equal_mod(&from_sub, &consumed_sub, commutative, associative, limits) {
                return inconclusive("σ(from) is not AC-equivalent to the consumed operands");
            }
            // Same reconstruction as `ac_subset_superposition_replay`: the
            // `to` instance takes the first consumed operand's place, every
            // unconsumed operand survives, all under σ.
            let to_sub = apply_substitution_term(to, substitution);
            let mut rewritten_operands =
                Vec::with_capacity(target_operands.len() - witness.consumed.len() + 1);
            let mut inserted_to = false;
            let mut consumed_index = 0;
            for (index, operand) in target_operands.iter().enumerate() {
                let consumed_here = consumed_index < witness.consumed.len()
                    && witness.consumed[consumed_index] == index;
                if consumed_here {
                    if !inserted_to {
                        rewritten_operands.push(to_sub.clone());
                        inserted_to = true;
                    }
                    consumed_index += 1;
                } else {
                    rewritten_operands.push(apply_substitution_term(operand, substitution));
                }
            }
            if !inserted_to {
                rewritten_operands.push(to_sub);
            }
            rebuild_ac_term(rewritten_operands, symbol)
        }
        AcWitnessKind::Resolution => unreachable!("rejected above"),
    };
    let mut replaced_literal = target_literal.clone();
    if !replace_lit_subterm(&mut replaced_literal, &witness.term_path, replacement) {
        return inconclusive("term path cannot be replaced");
    }
    let mut expected =
        Vec::with_capacity(equation_clause.len() + shifted_target.len().saturating_sub(1));
    for (index, literal) in equation_clause.iter().enumerate() {
        if index != witness.first_lit {
            expected.push(apply_substitution_literal(literal, substitution));
        }
    }
    for (index, literal) in shifted_target.iter().enumerate() {
        if index != witness.second_lit {
            expected.push(apply_substitution_literal(literal, substitution));
        } else {
            expected.push(Literal {
                positive: literal.positive,
                atom: apply_substitution_atom(&replaced_literal.atom, substitution),
            });
        }
    }
    let exhausted = std::cell::Cell::new(false);
    if clause_alpha_equiv(&expected, goal)
        || clause_alpha_equiv(&condense_clause(&expected), &condense_clause(goal))
        || ac_clause_alpha_equiv(
            &expected,
            goal,
            commutative,
            associative,
            limits,
            &exhausted,
        )
        || ac_clause_alpha_equiv(
            &condense_clause(&expected),
            &condense_clause(goal),
            commutative,
            associative,
            limits,
            &exhausted,
        )
    {
        return KernelVerdict::Certified;
    }
    if exhausted.get() {
        inconclusive("AC-equivalence budget exhausted while comparing the conclusion")
    } else {
        inconclusive("recomputed resolvent does not match the conclusion")
    }
}

/// Deterministic replay of one recorded AC-resolution substitution:
/// validates σ makes the two resolved atoms AC-equivalent (with opposite
/// polarities) and that the recomputed resolvent matches the conclusion.
/// Failures are `Inconclusive`, falling back to the search replay.
pub(super) fn verify_ac_resolution_exact(
    left: &[Literal],
    right: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::SymbolId>,
    associative: &HashSet<mrs_core::SymbolId>,
    limits: VerificationLimits,
    witness: &AcWitness,
) -> KernelVerdict {
    if witness.kind != AcWitnessKind::Resolution {
        return inconclusive("resolution witness has superposition kind");
    }
    let Some(left_literal) = left.get(witness.first_lit) else {
        return inconclusive("left literal index out of range");
    };
    let shift = max_var_clause(left).saturating_add(1);
    let mut shifted_right = right.to_vec();
    shift_clause(&mut shifted_right, shift);
    let Some(right_literal) = shifted_right.get(witness.second_lit) else {
        return inconclusive("right literal index out of range");
    };
    if left_literal.positive == right_literal.positive {
        return inconclusive("resolved literals have the same polarity");
    }
    let (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) =
        (&left_literal.atom, &right_literal.atom)
    else {
        return inconclusive("resolved atoms are not predicates");
    };
    if left_symbol != right_symbol || left_args.len() != right_args.len() {
        return inconclusive("resolved atoms differ in symbol or arity");
    }
    let substitution = &witness.substitution;
    let left_term =
        apply_substitution_term(&Term::app(*left_symbol, left_args.clone()), substitution);
    let right_term =
        apply_substitution_term(&Term::app(*right_symbol, right_args.clone()), substitution);
    if !ac_terms_equal_mod(&left_term, &right_term, commutative, associative, limits) {
        return inconclusive("σ does not make the resolved atoms AC-equivalent");
    }
    let mut resolvent = Vec::with_capacity(left.len() + shifted_right.len() - 2);
    for (index, literal) in left.iter().enumerate() {
        if index != witness.first_lit {
            resolvent.push(apply_substitution_literal(literal, substitution));
        }
    }
    for (index, literal) in shifted_right.iter().enumerate() {
        if index != witness.second_lit {
            resolvent.push(apply_substitution_literal(literal, substitution));
        }
    }
    let exhausted = std::cell::Cell::new(false);
    let mut deduplicated = Vec::with_capacity(resolvent.len());
    for literal in &resolvent {
        if !deduplicated.contains(literal) {
            deduplicated.push(literal.clone());
        }
    }
    if clause_alpha_equiv(&resolvent, goal)
        || clause_alpha_equiv(&deduplicated, goal)
        || ac_clause_alpha_equiv(
            &resolvent,
            goal,
            commutative,
            associative,
            limits,
            &exhausted,
        )
        || ac_clause_alpha_equiv(
            &deduplicated,
            goal,
            commutative,
            associative,
            limits,
            &exhausted,
        )
    {
        KernelVerdict::Certified
    } else {
        inconclusive("recomputed resolvent does not match the conclusion")
    }
}
