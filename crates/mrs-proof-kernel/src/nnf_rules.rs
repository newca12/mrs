//! Negated-conjecture and NNF step verification (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn verify_negated_conjecture(
    node: &Node<'_>,
    parents: &[Formula],
    parent_role: Option<FormulaRole>,
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if node.role != FormulaRole::NegatedConjecture || node.status() != Some("cth") {
        return KernelVerdict::Rejected(format!(
            "node `{}` is not a correctly annotated negated conjecture",
            node.name
        ));
    }
    if parents.len() != 1 || parent_role != Some(FormulaRole::Conjecture) {
        return KernelVerdict::Rejected(format!(
            "node `{}` must have exactly one conjecture parent",
            node.name
        ));
    }
    // Fast paths, before either side is normalised. Both sides are, so the
    // obligation is really `conclusion === ~parent`, and each path decides a
    // sufficient form of that without expanding either formula:
    //
    // * the conclusion is already the parent's NNF, read goal-directedly;
    // * the conclusion is the parent's literal negation, compared as written.
    //
    // `EEE001+1` c71 is the second shape: a 319-deep conjunction and its
    // negation, with an NNF that is one linear pass over the input. Only the
    // depth ceiling stands between it and a verdict.
    if goal_directed_nnf_agrees(&parents[0], true, conclusion, limits) {
        return KernelVerdict::Certified;
    }
    if alpha_equiv(&Formula::neg(parents[0].clone()), conclusion) {
        return KernelVerdict::Certified;
    }
    let (Some(expected), Some(actual)) = (
        to_nnf_checked(&Formula::neg(parents[0].clone()), limits),
        to_nnf_checked(conclusion, limits),
    ) else {
        return KernelVerdict::Inconclusive(
            "negated_conjecture exceeds strict formula-size limit".into(),
        );
    };
    if alpha_equiv(&expected, &actual) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected(format!(
            "node `{}` is not the negation of its conjecture",
            node.name
        ))
    }
}

pub(super) fn verify_nnf(
    parents: &[Formula],
    conclusion: &Formula,
    limits: VerificationLimits,
) -> KernelVerdict {
    if parents.len() != 1 {
        return KernelVerdict::Rejected("NNF rule must have one parent".into());
    }
    if goal_directed_nnf_agrees(&parents[0], false, conclusion, limits) {
        return KernelVerdict::Certified;
    }
    let Some(expected) = to_nnf_checked(&parents[0], limits) else {
        return KernelVerdict::Inconclusive("NNF rule exceeded strict formula-size limit".into());
    };
    if alpha_equiv(&expected, conclusion) {
        KernelVerdict::Certified
    } else {
        KernelVerdict::Rejected("conclusion is not the parent's NNF".into())
    }
}

/// Whether `to_nnf(source)` under polarity `negated` *is* `conclusion`.
///
/// This reads the conclusion instead of building the result, which is what
/// makes it useful where the expansion cannot run. `to_nnf_bounded` refuses
/// anything deeper than `max_term_depth`, and that ceiling is reached by
/// ordinary formulas long before any biconditional expansion becomes the
/// problem: `EEE001+1`'s `negated_conjecture` cites a 319-deep conjunction and
/// `CSE007+1`'s `fof_nnf_transformation` cites a 461-deep one, both with no
/// `<=>` anywhere and an NNF that is a single linear pass over the input. The
/// archived ICU audit blamed nested biconditionals for both; the reproduction
/// shows that diagnosis does not hold, and that the two failures are one
/// ceiling rather than an exponential one.
///
/// So the check models `to_nnf_bounded`'s construction case for case and reads
/// the goal against it. The relation it decides is exactly the one the
/// expansion decides, with one restriction: operands are matched *positionally*
/// rather than by `alpha_equiv`'s greedy first-fit pairing of equal-arity
/// `And`/`Or` nodes. That can only lose answers, never gain them -- a
/// positional pairing is one of the pairings `alpha_equiv` would consider -- so
/// a goal this check cannot read positionally simply falls through to the
/// expansion below it and is decided there, exactly as before.
///
/// Leaf and binder comparison are [`AcState`]'s, which is `alpha_equiv`'s own
/// relation: bound variables match at equal binder depth, a free variable only
/// itself, and `=` matches in either orientation. Free-variable identity and
/// bound-variable scope therefore come out the same as they do everywhere else
/// in the kernel, and `alpha_equiv` itself is untouched.
///
/// `false` covers both "not the NNF" and "out of budget"; the caller cannot and
/// must not tell them apart, because both leave the expansion to decide.
pub(super) fn goal_directed_nnf_agrees(
    source: &Formula,
    negated: bool,
    conclusion: &Formula,
    limits: VerificationLimits,
) -> bool {
    let mut state = AcState {
        bindings: AcBindings::default(),
        budget: Rc::new(Cell::new(limits.max_nnf_steps)),
    };
    nnf_agrees(
        source,
        negated,
        conclusion,
        &mut state,
        0,
        limits.max_nnf_depth,
    ) == MatchOutcome::Match
}

/// One step of [`goal_directed_nnf_agrees`], mirroring [`to_nnf_bounded`]'s
/// `visit`: the connective `visit` would have *built* is the one `goal` has to
/// *be*, and the parts `visit` would have concatenated are matched in order.
pub(super) fn nnf_agrees(
    source: &Formula,
    negated: bool,
    goal: &Formula,
    state: &mut AcState,
    depth: usize,
    max_depth: usize,
) -> MatchOutcome {
    if depth > max_depth {
        return MatchOutcome::Undecided;
    }
    if !state.spend() {
        return MatchOutcome::Undecided;
    }
    match source {
        Formula::Atom(atom) => match (negated, goal) {
            (false, Formula::Atom(goal_atom)) => state.atom_eq(atom, goal_atom),
            (true, Formula::Neg(inner)) => match inner.as_ref() {
                Formula::Atom(goal_atom) => state.atom_eq(atom, goal_atom),
                _ => MatchOutcome::Differ,
            },
            _ => MatchOutcome::Differ,
        },
        Formula::True => match goal {
            Formula::True if !negated => MatchOutcome::Match,
            Formula::False if negated => MatchOutcome::Match,
            _ => MatchOutcome::Differ,
        },
        Formula::False => match goal {
            Formula::False if !negated => MatchOutcome::Match,
            Formula::True if negated => MatchOutcome::Match,
            _ => MatchOutcome::Differ,
        },
        Formula::Neg(inner) => nnf_agrees(inner, !negated, goal, state, depth + 1, max_depth),
        Formula::And(parts) | Formula::Or(parts) => {
            // `Formula::and`/`Formula::or` collapse a one-element operand list
            // to the operand itself, so a single-part node is transparent.
            let [only] = parts.as_slice() else {
                let is_and = matches!(source, Formula::And(_)) != negated;
                let shape = if is_and {
                    FormulaShape::And
                } else {
                    FormulaShape::Or
                };
                let goal_parts = match (shape, goal) {
                    (FormulaShape::And, Formula::And(parts)) => parts.as_slice(),
                    (FormulaShape::Or, Formula::Or(parts)) => parts.as_slice(),
                    _ => return MatchOutcome::Differ,
                };
                if parts.len() != goal_parts.len() {
                    return MatchOutcome::Differ;
                }
                return parts.iter().zip(goal_parts).fold(
                    MatchOutcome::Match,
                    |outcome, (part, goal_part)| {
                        outcome.and_then(|| {
                            nnf_agrees(part, negated, goal_part, state, depth + 1, max_depth)
                        })
                    },
                );
            };
            nnf_agrees(only, negated, goal, state, depth + 1, max_depth)
        }
        // `A => B` becomes `~A | B` and `~(A => B)` becomes `A & ~B`.
        Formula::Implies(left, right) => {
            let shape = if negated {
                FormulaShape::And
            } else {
                FormulaShape::Or
            };
            let Some((goal_left, goal_right)) = nnf_binary(goal, shape) else {
                return MatchOutcome::Differ;
            };
            nnf_agrees(left, !negated, goal_left, state, depth + 1, max_depth)
                .and_then(|| nnf_agrees(right, negated, goal_right, state, depth + 1, max_depth))
        }
        // `A <=> B` becomes `(~A | B) & (~B | A)` and
        // `~(A <=> B)` becomes `(A | B) & (~A | ~B)`: one conjunction of two
        // disjunctions, each side visited twice. Only a goal that already *is*
        // that shape gets this far, which is what keeps a right-nested chain of
        // them expensive rather than affordable -- an exponential NNF is still
        // refused, by the node ceiling on the conclusion itself.
        Formula::Iff(left, right) => {
            let Some((goal_first, goal_second)) = nnf_binary(goal, FormulaShape::And) else {
                return MatchOutcome::Differ;
            };
            let Some((first_left, first_right)) = nnf_binary(goal_first, FormulaShape::Or) else {
                return MatchOutcome::Differ;
            };
            let Some((second_left, second_right)) = nnf_binary(goal_second, FormulaShape::Or)
            else {
                return MatchOutcome::Differ;
            };
            let (
                first_left_negated,
                first_right_negated,
                second_left_negated,
                second_right_negated,
            ) = if negated {
                (false, false, true, true)
            } else {
                (true, false, false, true)
            };
            nnf_agrees(
                left,
                first_left_negated,
                first_left,
                state,
                depth + 1,
                max_depth,
            )
            .and_then(|| {
                nnf_agrees(
                    right,
                    first_right_negated,
                    first_right,
                    state,
                    depth + 1,
                    max_depth,
                )
            })
            .and_then(|| {
                nnf_agrees(
                    left,
                    second_left_negated,
                    second_left,
                    state,
                    depth + 1,
                    max_depth,
                )
            })
            .and_then(|| {
                nnf_agrees(
                    right,
                    second_right_negated,
                    second_right,
                    state,
                    depth + 1,
                    max_depth,
                )
            })
        }
        Formula::Forall(var, body) | Formula::Exists(var, body) => {
            let is_forall = matches!(source, Formula::Forall(..)) != negated;
            let goal_body = match (is_forall, goal) {
                (true, Formula::Forall(_, body)) => body.as_ref(),
                (false, Formula::Exists(_, body)) => body.as_ref(),
                _ => return MatchOutcome::Differ,
            };
            // The same binder scope `alpha_equiv` builds: the goal's binder is
            // entered at the same depth, so a variable bound here matches the
            // goal's bound variable there and only there.
            let depth = state.bindings.depth;
            state.bindings.depth += 1;
            let goal_var = match goal {
                Formula::Forall(goal_var, _) | Formula::Exists(goal_var, _) => *goal_var,
                _ => unreachable!("quantifier shape already matched"),
            };
            let old_left = state.bindings.left.insert(*var, depth);
            let old_right = state.bindings.right.insert(goal_var, depth);
            let outcome = nnf_agrees(
                body,
                negated,
                goal_body,
                state,
                (depth + 1) as usize,
                max_depth,
            );
            restore_binding(&mut state.bindings.left, *var, old_left);
            restore_binding(&mut state.bindings.right, goal_var, old_right);
            state.bindings.depth = depth;
            outcome
        }
    }
}

/// The connective a goal must be built from to be a source's NNF.
///
/// `A => B` and `A <=> B` both *produce* a connective of their own, so the goal
/// is read by asking for that shape explicitly rather than by inferring it.
#[derive(Clone, Copy)]
pub(super) enum FormulaShape {
    And,
    Or,
}

/// The two operands of `goal` when it is a binary `And`/`Or` of `shape`.
///
/// `to_nnf_bounded` always builds implication and biconditional results
/// through `Formula::and`/`Formula::or` with two operands, so a goal that is
/// not exactly that node is not that goal's NNF.
pub(super) fn nnf_binary(goal: &Formula, shape: FormulaShape) -> Option<(&Formula, &Formula)> {
    let parts = match (shape, goal) {
        (FormulaShape::And, Formula::And(parts)) => parts,
        (FormulaShape::Or, Formula::Or(parts)) => parts,
        _ => return None,
    };
    match parts.as_slice() {
        [left, right] => Some((left, right)),
        _ => None,
    }
}
