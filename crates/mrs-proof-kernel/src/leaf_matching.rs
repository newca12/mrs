//! Proof-leaf matching against problem formulas (alpha/AC equivalence) (extracted from lib.rs; semantics unchanged).

use super::*;

/// Return the position of the exact premise that passed the provenance,
/// role and formula checks, in the unmodified problem formula sequence.
pub(super) fn verify_leaf_impl<'a>(
    node: &Node<'a>,
    problem: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
) -> Result<usize, KernelVerdict> {
    verify_leaf_impl_filtered(node, problem, expected_source, symbols, limits, |_, _| true)
}

/// Match a leaf with the same name/provenance, role and bounded formula
/// semantics as [`verify_leaf_impl`], considering only candidates accepted by
/// `candidate_allowed`. The bridge uses this for a second encodable candidate
/// when the exact leaf match was found but its lowered clauses are outside the
/// active wire fragment. Keeping the selection policy here prevents the
/// host-only fallback from drifting from strict-kernel provenance semantics.
pub(super) fn verify_leaf_impl_filtered<'a>(
    node: &Node<'a>,
    problem: &mrs_tptp::TPTPProblem<'_>,
    expected_source: Option<&str>,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
    candidate_allowed: impl Fn(usize, &AnnotatedFormula<'_>) -> bool,
) -> Result<usize, KernelVerdict> {
    let annotation = node
        .formula
        .annotations()
        .and_then(|annotations| annotations.file_source())
        .ok_or_else(|| KernelVerdict::Inconclusive("leaf has no file provenance".into()))?;
    let anonymous_name = annotation.1 == "unknown";
    if let Some(expected_source) = expected_source
        && annotation.0 != expected_source
    {
        return Err(KernelVerdict::Rejected(format!(
            "leaf `{}` cites `{}` instead of proof source `{expected_source}`",
            node.name, annotation.0
        )));
    }
    let proof_formula = lower_annotated(symbols, node.formula, limits)?;
    if anonymous_name {
        // Some archived provers preserve the source path but serialize the
        // formula identifier as `unknown`. Do not guess an input from that
        // token: accept only when the complete formula matches a supplied
        // premise under the same bounded leaf-equivalence relation used for
        // named sources. This is equivalence, not one-way instantiation or
        // subsumption. The expected source-path check above still applies.
        let mut role_match = false;
        let mut undecided = false;
        for (index, expected) in problem.formulas.iter().enumerate() {
            if !candidate_allowed(index, expected) || !roles_compatible(node.role, expected.role())
            {
                continue;
            }
            role_match = true;
            let expected_formula = lower_annotated(symbols, expected, limits)?;
            match leaf_formula_equiv(
                node.formula,
                expected,
                &proof_formula,
                &expected_formula,
                limits,
            ) {
                MatchOutcome::Match => return Ok(index),
                MatchOutcome::Undecided => undecided = true,
                MatchOutcome::Differ => {}
            }
        }
        if undecided {
            return Err(KernelVerdict::Inconclusive(format!(
                "leaf `{}` anonymous-source comparison exceeded the strict comparison-step limit of {}",
                node.name, limits.max_comparison_steps
            )));
        }
        if !role_match {
            return Err(KernelVerdict::Rejected(format!(
                "leaf `{}` has no premise-compatible problem formula for anonymous provenance",
                node.name
            )));
        }
        return Err(KernelVerdict::Rejected(format!(
            "leaf `{}` with anonymous provenance matches no problem premise",
            node.name
        )));
    }
    // Existential over same-named problem formulas: includes may define one
    // name twice (see above), so a leaf is substantiated when ANY of them
    // matches in role and formula.
    let mut role_match = false;
    // A comparison that ran out of budget has not decided anything, so it must
    // not be allowed to fall through to the `does not match` rejection below:
    // that would report the checker giving up as a broken proof.
    let mut undecided: Option<&'static str> = None;
    let has_named_formula = problem
        .formulas
        .iter()
        .any(|formula| formula.name() == annotation.1);
    for (index, expected) in problem
        .formulas
        .iter()
        .enumerate()
        .filter(|(index, formula)| {
            formula.name() == annotation.1 && candidate_allowed(*index, formula)
        })
    {
        if !roles_compatible(node.role, expected.role()) {
            continue;
        }
        role_match = true;
        let expected_formula = lower_annotated(symbols, expected, limits)?;
        match leaf_formula_equiv(
            node.formula,
            expected,
            &proof_formula,
            &expected_formula,
            limits,
        ) {
            MatchOutcome::Match => return Ok(index),
            MatchOutcome::Undecided => undecided = Some("named"),
            MatchOutcome::Differ => {}
        }
    }
    if !has_named_formula {
        let mut provenance_match = false;
        for (index, expected) in problem.formulas.iter().enumerate().filter(|(_, formula)| {
            formula
                .annotations()
                .and_then(|a| a.file_source())
                .map(|s| s.1 == annotation.1)
                .unwrap_or(false)
        }) {
            provenance_match = true;
            if !candidate_allowed(index, expected) || !roles_compatible(node.role, expected.role())
            {
                continue;
            }
            role_match = true;
            let expected_formula = lower_annotated(symbols, expected, limits)?;
            match leaf_formula_equiv(
                node.formula,
                expected,
                &proof_formula,
                &expected_formula,
                limits,
            ) {
                MatchOutcome::Match => return Ok(index),
                MatchOutcome::Undecided => undecided = Some("provenance"),
                MatchOutcome::Differ => {}
            }
        }
        if !provenance_match {
            return Err(KernelVerdict::Rejected(format!(
                "leaf `{}` references missing problem formula `{}`",
                node.name, annotation.1
            )));
        }
    }
    if let Some(which) = undecided {
        return Err(KernelVerdict::Inconclusive(format!(
            "leaf `{}` {which} comparison against problem formula `{}` exceeded \
             the strict comparison-step limit of {}",
            node.name, annotation.1, limits.max_comparison_steps
        )));
    }
    if !role_match {
        return Err(KernelVerdict::Rejected(format!(
            "leaf `{}` role `{}` is incompatible with problem role `{}`",
            node.name,
            node.role.as_str(),
            annotation.1
        )));
    }
    // Keep the argument in the error so callers can diagnose a forged
    // provenance leaf without exposing the full formula in SZS output.
    Err(KernelVerdict::Rejected(format!(
        "leaf `{}` does not match problem formula `{}`",
        node.name, annotation.1
    )))
}

/// Compare a proof leaf with its named problem formula using the equivalences
/// appropriate to their shared dialect. CNF variables are implicitly
/// universally quantified, but their textual names/order have no semantic
/// significance; in particular, reversing an equality can change the order in
/// which those variables first appear. Compare CNF leaves as clauses with an
/// explicit variable bijection instead of relying on binder-depth alpha
/// equivalence.
pub(super) fn leaf_formula_equiv(
    proof: &AnnotatedFormula<'_>,
    problem: &AnnotatedFormula<'_>,
    proof_formula: &Formula,
    problem_formula: &Formula,
    limits: VerificationLimits,
) -> MatchOutcome {
    // Input normalization can discharge a closed arithmetic/Boolean source to
    // one truth constant. This is safe at a provenance leaf, but must not erase
    // the connective structure of intermediate conjunction/split proof steps.
    if limits.max_comparison_steps > 0
        && let (Ok(left), Ok(right)) = (
            ground_arithmetic_value(proof, limits),
            ground_arithmetic_value(problem, limits),
        )
    {
        return if left == right {
            MatchOutcome::Match
        } else {
            MatchOutcome::Differ
        };
    }
    if proof.is_cnf() && problem.is_cnf() {
        cnf_alpha_equiv(proof_formula, problem_formula, limits)
    } else {
        ac_alpha_equiv(proof_formula, problem_formula, limits)
    }
}

pub(super) fn cnf_alpha_equiv(
    a: &Formula,
    b: &Formula,
    limits: VerificationLimits,
) -> MatchOutcome {
    cnf_alpha_equiv_with_budget(a, b, limits.max_comparison_steps).0
}

pub(super) fn cnf_alpha_equiv_with_budget(
    a: &Formula,
    b: &Formula,
    budget: usize,
) -> (MatchOutcome, usize) {
    fn universal_body(mut formula: &Formula) -> &Formula {
        while let Formula::Forall(_, body) = formula {
            formula = body;
        }
        formula
    }

    fn clause_literals<'a>(formula: &'a Formula, out: &mut Vec<&'a Formula>) {
        match formula {
            Formula::Or(parts) => {
                for part in parts {
                    clause_literals(part, out);
                }
            }
            other => out.push(other),
        }
    }

    let mut left = Vec::new();
    let mut right = Vec::new();
    clause_literals(universal_body(a), &mut left);
    clause_literals(universal_body(b), &mut right);
    if left.len() != right.len() {
        return (MatchOutcome::Differ, budget);
    }
    let mut state = CnfAlphaState {
        left_to_right: HashMap::new(),
        right_to_left: HashMap::new(),
        budget: Rc::new(Cell::new(budget)),
    };
    let result = state.match_literals(&left, &right, 0, &mut vec![false; right.len()]);
    (result, state.budget.get())
}

/// Clause comparison for TPTP CNF leaves. Unlike binder-depth comparison,
/// this constructs one consistent bijection between the implicit universally
/// quantified variables in each clause. Candidate literal pairings and the two
/// orientations of equality backtrack over that same relation.
pub(super) struct CnfAlphaState {
    left_to_right: HashMap<VarId, VarId>,
    right_to_left: HashMap<VarId, VarId>,
    budget: Rc<Cell<usize>>,
}

impl Clone for CnfAlphaState {
    fn clone(&self) -> Self {
        Self {
            left_to_right: self.left_to_right.clone(),
            right_to_left: self.right_to_left.clone(),
            // Speculative branches share the total work budget.
            budget: Rc::clone(&self.budget),
        }
    }
}

impl CnfAlphaState {
    pub(super) fn spend(&self) -> bool {
        let remaining = self.budget.get();
        if remaining == 0 {
            false
        } else {
            self.budget.set(remaining - 1);
            true
        }
    }

    fn match_literals(
        &mut self,
        left: &[&Formula],
        right: &[&Formula],
        index: usize,
        used: &mut [bool],
    ) -> MatchOutcome {
        if index == left.len() {
            return MatchOutcome::Match;
        }
        let mut undecided = false;
        for (right_index, candidate) in right.iter().enumerate() {
            if used[right_index] {
                continue;
            }
            if !self.spend() {
                undecided = true;
                break;
            }
            let mut branch = self.clone();
            match branch.literal_eq(left[index], candidate) {
                MatchOutcome::Match => {}
                MatchOutcome::Differ => continue,
                MatchOutcome::Undecided => {
                    undecided = true;
                    break;
                }
            }
            used[right_index] = true;
            match branch.match_literals(left, right, index + 1, used) {
                MatchOutcome::Match => {
                    self.left_to_right = branch.left_to_right;
                    self.right_to_left = branch.right_to_left;
                    return MatchOutcome::Match;
                }
                MatchOutcome::Undecided => {
                    used[right_index] = false;
                    undecided = true;
                    break;
                }
                MatchOutcome::Differ => used[right_index] = false,
            }
        }
        if undecided {
            MatchOutcome::Undecided
        } else {
            MatchOutcome::Differ
        }
    }

    fn literal_eq(&mut self, a: &Formula, b: &Formula) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Formula::True, Formula::True) | (Formula::False, Formula::False) => {
                return MatchOutcome::Match;
            }
            (Formula::Neg(left), Formula::Neg(right))
                if matches!(
                    (&**left, &**right),
                    (Formula::True, Formula::True) | (Formula::False, Formula::False)
                ) =>
            {
                return MatchOutcome::Match;
            }
            _ => {}
        }
        let (positive_a, atom_a) = match a {
            Formula::Atom(atom) => (true, atom),
            Formula::Neg(inner) => match inner.as_ref() {
                Formula::Atom(atom) => (false, atom),
                _ => return MatchOutcome::Differ,
            },
            _ => return MatchOutcome::Differ,
        };
        let (positive_b, atom_b) = match b {
            Formula::Atom(atom) => (true, atom),
            Formula::Neg(inner) => match inner.as_ref() {
                Formula::Atom(atom) => (false, atom),
                _ => return MatchOutcome::Differ,
            },
            _ => return MatchOutcome::Differ,
        };
        if positive_a != positive_b {
            return MatchOutcome::Differ;
        }
        self.atom_eq(atom_a, atom_b)
    }

    pub(super) fn atom_eq(&mut self, a: &Atom, b: &Atom) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Atom::Pred(symbol_a, args_a), Atom::Pred(symbol_b, args_b)) => {
                if symbol_a != symbol_b || args_a.len() != args_b.len() {
                    return MatchOutcome::Differ;
                }
                self.terms_eq(args_a, args_b)
            }
            (Atom::Eq(left_a, right_a), Atom::Eq(left_b, right_b)) => {
                let mut direct = self.clone();
                let direct_result = direct
                    .term_eq(left_a, left_b)
                    .and_then(|| direct.term_eq(right_a, right_b));
                if direct_result == MatchOutcome::Match {
                    self.left_to_right = direct.left_to_right;
                    self.right_to_left = direct.right_to_left;
                    return MatchOutcome::Match;
                }
                if direct_result == MatchOutcome::Undecided {
                    return MatchOutcome::Undecided;
                }
                let mut flipped = self.clone();
                match flipped
                    .term_eq(left_a, right_b)
                    .and_then(|| flipped.term_eq(right_a, left_b))
                {
                    MatchOutcome::Match => {
                        self.left_to_right = flipped.left_to_right;
                        self.right_to_left = flipped.right_to_left;
                        MatchOutcome::Match
                    }
                    other => other,
                }
            }
            _ => MatchOutcome::Differ,
        }
    }

    fn terms_eq(&mut self, left: &[Term], right: &[Term]) -> MatchOutcome {
        for (left_term, right_term) in left.iter().zip(right) {
            match self.term_eq(left_term, right_term) {
                MatchOutcome::Match => {}
                other => return other,
            }
        }
        MatchOutcome::Match
    }

    fn term_eq(&mut self, a: &Term, b: &Term) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Term::Var(left), Term::Var(right)) => {
                match (self.left_to_right.get(left), self.right_to_left.get(right)) {
                    (Some(mapped), Some(reverse)) => {
                        if mapped == right && reverse == left {
                            MatchOutcome::Match
                        } else {
                            MatchOutcome::Differ
                        }
                    }
                    (None, None) => {
                        self.left_to_right.insert(*left, *right);
                        self.right_to_left.insert(*right, *left);
                        MatchOutcome::Match
                    }
                    _ => MatchOutcome::Differ,
                }
            }
            (Term::App(symbol_a, args_a), Term::App(symbol_b, args_b)) => {
                if symbol_a != symbol_b || args_a.len() != args_b.len() {
                    return MatchOutcome::Differ;
                }
                self.terms_eq(args_a, args_b)
            }
            _ => MatchOutcome::Differ,
        }
    }
}

pub(super) fn roles_compatible(proof: FormulaRole, problem: FormulaRole) -> bool {
    if proof == FormulaRole::Plain || proof.is_premise() {
        // A refutation producer may re-label a supplied negated-conjecture
        // clause as an axiom. Both are assumptions in the clause problem; the
        // source/name/formula checks still bind the leaf to that exact clause.
        problem.is_premise() || problem == FormulaRole::NegatedConjecture
    } else {
        proof == problem
    }
}

/// The outcome of a bounded formula comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MatchOutcome {
    /// The two formulas are the same under the laws this comparison accepts.
    Match,
    /// They are not.
    Differ,
    /// The comparison exhausted its budget before it could decide.
    ///
    /// Distinct from [`Self::Differ`] on purpose. A comparison that ran out of
    /// room is the checker giving up, not the proof being wrong, and the two
    /// must never be reported the same way.
    Undecided,
}

/// Formula comparison modulo the AC laws of `And`/`Or`, on top of the relation
/// [`alpha_equiv`] already decides.
///
/// This is deliberately *not* [`alpha_equiv`], and the global alpha-equivalence
/// contract is deliberately left alone. `alpha_equiv` compares `And`/`Or`
/// operand-by-operand without flattening the connective, so `p & q & r` and
/// `r & q & p` -- the same formula under associativity and commutativity of
/// `&` -- compare unequal. A proof leaf is a re-serialisation of its cited
/// axiom rather than a copy of it: the corpus serialises a four-way
/// conjunction one way, the prover emits a left-associative binary tree, and
/// every `%include` problem whose axiom groups its conjuncts differently was
/// refused. That is UI-4 in `docs/policies/unresolved-issues.md`: 16 rows of
/// `campaign-cascj13-feq-W8C8J1-20261002`, every one `VerifiedBad`, every one
/// independently confirmed to be an AC-permutation of its cited axiom.
///
/// Widening acceptance is justified here only because the extra equivalences
/// are the associative and commutative laws of `&`/`|`, which hold in every
/// model of classical logic. A leaf this comparison accepts is therefore an
/// instance of its cited axiom by those laws alone: no inference beyond them
/// is being assumed, and nothing is accepted that a model could separate. It is
/// *not* general logical equivalence, and it makes no other shape
/// interchangeable. Alpha-equivalence itself, biconditional mirroring, equation
/// symmetry and reverse implication are inherited unchanged from
/// `alpha_equiv`, so the only difference between this and the previous leaf
/// check is the connective shape.
///
/// Two further differences are deliberate and both only ever accept more:
/// same-connective operands are flattened before matching, and the operand
/// lists are matched by complete backtracking search rather than greedy
/// first-fit. Greedy pairing misses permutations that do exist, which is a
/// false negative, not a false positive.
///
/// The search is bounded by [`VerificationLimits::max_comparison_steps`];
/// exhausting it yields [`MatchOutcome::Undecided`] rather than a difference,
/// so a budget-limited comparison can never be reported as a mismatch.
pub(super) fn ac_alpha_equiv(a: &Formula, b: &Formula, limits: VerificationLimits) -> MatchOutcome {
    let mut state = AcState {
        bindings: AcBindings::default(),
        budget: Rc::new(Cell::new(limits.max_comparison_steps)),
    };
    state.formula_eq(a, b)
}

/// The bound-variable correspondence threaded through one comparison.
#[derive(Default)]
pub(super) struct AcBindings {
    /// Binder depth of each variable bound on the left, indexed by `VarId`.
    pub(super) left: HashMap<VarId, u32>,
    /// The same for the right.
    pub(super) right: HashMap<VarId, u32>,
    /// Current binder depth, shared by both sides.
    pub(super) depth: u32,
}

/// Mutable state of one bounded comparison.
pub(super) struct AcState {
    pub(super) bindings: AcBindings,
    /// Remaining comparison steps.
    /// Shared by speculative branches so backtracking cannot mint a fresh
    /// allowance each time the comparison state is cloned.
    pub(super) budget: Rc<Cell<usize>>,
}

/// Which connective an `And`/`Or` node is built from.
///
/// Carried alongside the operand list so that `A & B` and `A | B` cannot be
/// compared as the same shape. Returning the operands alone would accept
/// `p & q` for `p | q`, which is not an instance of any law this comparison
/// is allowed to use.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AcConnective {
    And,
    Or,
}

/// The operands of an `And`/`Or` node with same-connective descendants folded
/// in, so that `(A & B) & C` and `A & (B & C)` present the same operand list.
///
/// Returns `None` for every other shape, which keeps connective-against-atom
/// cases decided as differences.
pub(super) fn ac_operands(formula: &Formula) -> Option<(AcConnective, Vec<&Formula>)> {
    let connective = match formula {
        Formula::And(_) => AcConnective::And,
        Formula::Or(_) => AcConnective::Or,
        _ => return None,
    };
    let mut operands = Vec::new();
    let mut pending = vec![formula];
    while let Some(current) = pending.pop() {
        match current {
            Formula::And(parts) if connective == AcConnective::And => pending.extend(parts.iter()),
            Formula::Or(parts) if connective == AcConnective::Or => pending.extend(parts.iter()),
            other => operands.push(other),
        }
    }
    // `pending` is a stack, so reverse to keep source order for the common
    // no-reassociation case. The result is a multiset either way.
    operands.reverse();
    Some((connective, operands))
}

impl AcState {
    /// Spend one unit of the comparison budget. `false` means it is exhausted.
    pub(super) fn spend(&mut self) -> bool {
        let remaining = self.budget.get();
        if remaining == 0 {
            false
        } else {
            self.budget.set(remaining - 1);
            true
        }
    }

    fn formula_eq(&mut self, a: &Formula, b: &Formula) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Formula::True, Formula::True) | (Formula::False, Formula::False) => {
                MatchOutcome::Match
            }
            (Formula::Atom(x), Formula::Atom(y)) => self.atom_eq(x, y),
            (Formula::Neg(x), Formula::Neg(y)) => self.formula_eq(x, y),
            _ => {
                if let (Some((connective, xs)), Some((other, ys))) =
                    (ac_operands(a), ac_operands(b))
                    && connective == other
                {
                    return self.multiset_eq(&xs, &ys);
                }
                match (a, b) {
                    (Formula::Iff(a1, b1), Formula::Iff(a2, b2)) => {
                        let mut direct = self.clone();
                        let outcome = direct
                            .formula_eq(a1, a2)
                            .and_then(|| direct.formula_eq(b1, b2));
                        if outcome != MatchOutcome::Differ {
                            return outcome;
                        }
                        let mut mirrored = self.clone();
                        mirrored
                            .formula_eq(a1, b2)
                            .and_then(|| mirrored.formula_eq(b1, a2))
                    }
                    (Formula::Implies(a1, b1), Formula::Implies(a2, b2)) => {
                        let mut state = self.clone();
                        state
                            .formula_eq(a1, a2)
                            .and_then(|| state.formula_eq(b1, b2))
                    }
                    (Formula::Forall(v1, body1), Formula::Forall(v2, body2))
                    | (Formula::Exists(v1, body1), Formula::Exists(v2, body2)) => {
                        let depth = self.bindings.depth;
                        self.bindings.depth += 1;
                        let old_left = self.bindings.left.insert(*v1, depth);
                        let old_right = self.bindings.right.insert(*v2, depth);
                        let outcome = self.formula_eq(body1, body2);
                        restore_binding(&mut self.bindings.left, *v1, old_left);
                        restore_binding(&mut self.bindings.right, *v2, old_right);
                        self.bindings.depth = depth;
                        outcome
                    }
                    _ => MatchOutcome::Differ,
                }
            }
        }
    }

    pub(super) fn atom_eq(&mut self, a: &Atom, b: &Atom) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Atom::Pred(s1, args1), Atom::Pred(s2, args2)) => {
                if s1 != s2 || args1.len() != args2.len() {
                    return MatchOutcome::Differ;
                }
                self.terms_eq(args1, args2)
            }
            (Atom::Eq(l1, r1), Atom::Eq(l2, r2)) => {
                let mut direct = self.clone();
                if direct.term_eq(l1, l2) == MatchOutcome::Match
                    && direct.term_eq(r1, r2) == MatchOutcome::Match
                {
                    return MatchOutcome::Match;
                }
                // Equation symmetry, as `alpha_equiv` allows. A budget spent on
                // the first orientation is reported rather than retried: the
                // second orientation costs the same.
                if self.budget.get() == 0 {
                    return MatchOutcome::Undecided;
                }
                let mut flipped = self.clone();
                flipped.term_eq(l1, r2).and_then(|| flipped.term_eq(r1, l2))
            }
            _ => MatchOutcome::Differ,
        }
    }

    fn terms_eq(&mut self, left: &[Term], right: &[Term]) -> MatchOutcome {
        for (left_term, right_term) in left.iter().zip(right.iter()) {
            match self.term_eq(left_term, right_term) {
                MatchOutcome::Match => {}
                other => return other,
            }
        }
        MatchOutcome::Match
    }

    /// Term comparison under the same depth-indexed relation `alpha_equiv`
    /// uses, so the only difference between this comparison and the previous
    /// leaf check stays the connective shape.
    fn term_eq(&mut self, a: &Term, b: &Term) -> MatchOutcome {
        if !self.spend() {
            return MatchOutcome::Undecided;
        }
        match (a, b) {
            (Term::Var(v1), Term::Var(v2)) => {
                if self.bindings.variables_eq(*v1, *v2) {
                    MatchOutcome::Match
                } else {
                    MatchOutcome::Differ
                }
            }
            (Term::App(s1, args1), Term::App(s2, args2)) => {
                if s1 != s2 || args1.len() != args2.len() {
                    return MatchOutcome::Differ;
                }
                self.terms_eq(args1, args2)
            }
            _ => MatchOutcome::Differ,
        }
    }

    /// Decide whether two operand lists are the same multiset, by complete
    /// backtracking search.
    fn multiset_eq(&mut self, xs: &[&Formula], ys: &[&Formula]) -> MatchOutcome {
        if xs.len() != ys.len() {
            return MatchOutcome::Differ;
        }
        let mut used = vec![false; ys.len()];
        self.multiset_search(xs, ys, 0, &mut used)
    }

    fn multiset_search(
        &mut self,
        xs: &[&Formula],
        ys: &[&Formula],
        index: usize,
        used: &mut [bool],
    ) -> MatchOutcome {
        if index == xs.len() {
            return MatchOutcome::Match;
        }
        // A pairing that ran out of budget has not decided anything, so it must
        // not be reported as "no matching exists".
        let mut undecided = false;
        for (target_index, y) in ys.iter().enumerate() {
            if used[target_index] {
                continue;
            }
            if !self.spend() {
                undecided = true;
                break;
            }
            let mut candidate = self.clone();
            match candidate.formula_eq(xs[index], y) {
                MatchOutcome::Undecided => {
                    undecided = true;
                    break;
                }
                MatchOutcome::Differ => continue,
                MatchOutcome::Match => {}
            }
            used[target_index] = true;
            match candidate.multiset_search(xs, ys, index + 1, used) {
                MatchOutcome::Match => {
                    *self = candidate;
                    return MatchOutcome::Match;
                }
                MatchOutcome::Undecided => {
                    undecided = true;
                    break;
                }
                MatchOutcome::Differ => {}
            }
            used[target_index] = false;
        }
        if undecided {
            MatchOutcome::Undecided
        } else {
            MatchOutcome::Differ
        }
    }
}

impl Clone for AcState {
    fn clone(&self) -> Self {
        // Tentative pairings are real work, so clones share the same remaining
        // allowance rather than getting an independent budget.
        Self {
            bindings: AcBindings {
                left: self.bindings.left.clone(),
                right: self.bindings.right.clone(),
                depth: self.bindings.depth,
            },
            budget: Rc::clone(&self.budget),
        }
    }
}

impl AcBindings {
    /// A bound variable equals a bound variable at the same binder depth; a
    /// free variable only itself. This is `alpha_equiv`'s relation.
    fn variables_eq(&self, v1: VarId, v2: VarId) -> bool {
        match (self.left.get(&v1), self.right.get(&v2)) {
            (Some(d1), Some(d2)) => d1 == d2,
            (None, None) => v1 == v2,
            _ => false,
        }
    }
}

/// Chain a comparison with the next one, stopping at the first non-`Match`.
pub(super) trait ChainOutcome {
    fn and_then(self, next: impl FnOnce() -> MatchOutcome) -> MatchOutcome;
}

impl ChainOutcome for MatchOutcome {
    fn and_then(self, next: impl FnOnce() -> MatchOutcome) -> MatchOutcome {
        match self {
            MatchOutcome::Undecided => MatchOutcome::Undecided,
            MatchOutcome::Match => next(),
            MatchOutcome::Differ => MatchOutcome::Differ,
        }
    }
}

pub(super) fn restore_binding(
    map: &mut HashMap<VarId, u32>,
    variable: VarId,
    previous: Option<u32>,
) {
    match previous {
        Some(depth) => {
            map.insert(variable, depth);
        }
        None => {
            map.remove(&variable);
        }
    }
}
