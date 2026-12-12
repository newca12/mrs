//! Term positions, rewriting, substitution matching, unification and
//! alpha-equivalence helpers (extracted from lib.rs; semantics unchanged).

use super::*;

pub(super) fn atom_term_positions(atom: &Atom) -> Vec<(usize, Vec<usize>)> {
    let mut positions = Vec::new();
    let terms: Vec<&Term> = match atom {
        Atom::Pred(_, args) => args.iter().collect(),
        Atom::Eq(left, right) => vec![left, right],
    };
    for (side, term) in terms.into_iter().enumerate() {
        collect_term_positions(term, Vec::new(), side, &mut positions);
    }
    positions
}

pub(super) fn collect_term_positions(
    term: &Term,
    path: Vec<usize>,
    side: usize,
    out: &mut Vec<(usize, Vec<usize>)>,
) {
    if !matches!(term, Term::Var(_)) {
        out.push((side, path.clone()));
    }
    if let Term::App(_, args) = term {
        for (idx, arg) in args.iter().enumerate() {
            let mut child_path = path.clone();
            child_path.push(idx);
            collect_term_positions(arg, child_path, side, out);
        }
    }
}

pub(super) fn term_at_position<'a>(term: &'a Term, path: &[usize]) -> Option<&'a Term> {
    if path.is_empty() {
        return Some(term);
    }
    match term {
        Term::App(_, args) => args
            .get(path[0])
            .and_then(|arg| term_at_position(arg, &path[1..])),
        Term::Var(_) => None,
    }
}

pub(super) fn replace_term_at(term: &Term, path: &[usize], replacement: Term) -> Term {
    if path.is_empty() {
        return replacement;
    }
    match term {
        Term::App(symbol, args) => {
            let mut args = args.clone();
            if let Some(arg) = args.get_mut(path[0]) {
                *arg = replace_term_at(arg, &path[1..], replacement);
            }
            Term::App(*symbol, args)
        }
        Term::Var(_) => term.clone(),
    }
}

pub(super) fn replace_atom_side(atom: &Atom, side: usize, replacement: Term) -> Atom {
    match atom {
        Atom::Pred(symbol, args) => {
            let mut args = args.clone();
            if let Some(arg) = args.get_mut(side) {
                *arg = replacement;
            }
            Atom::Pred(*symbol, args)
        }
        Atom::Eq(left, right) => {
            if side == 0 {
                Atom::Eq(replacement, right.clone())
            } else {
                Atom::Eq(left.clone(), replacement)
            }
        }
    }
}

pub(super) fn rewrite_atom(
    atom: &mut Atom,
    rules: &[(Term, Term)],
    steps: &mut usize,
    limits: VerificationLimits,
    max_term_size: usize,
    hit_size_limit: &mut bool,
) -> bool {
    let atom_size = atom_term_size(atom);
    match atom {
        Atom::Pred(_, args) => {
            for term in args {
                let available =
                    max_term_size.saturating_sub(atom_size.saturating_sub(term_size(term)));
                if rewrite_term(term, rules, steps, limits, available, 0, hit_size_limit) {
                    return true;
                }
            }
            false
        }
        Atom::Eq(left, right) => {
            let available_left = max_term_size.saturating_sub(term_size(right));
            if rewrite_term(
                left,
                rules,
                steps,
                limits,
                available_left,
                0,
                hit_size_limit,
            ) {
                return true;
            }
            let available_right = max_term_size.saturating_sub(term_size(left));
            rewrite_term(
                right,
                rules,
                steps,
                limits,
                available_right,
                0,
                hit_size_limit,
            )
        }
    }
}

pub(super) fn rewrite_term(
    term: &mut Term,
    rules: &[(Term, Term)],
    steps: &mut usize,
    limits: VerificationLimits,
    max_term_size: usize,
    depth: usize,
    hit_size_limit: &mut bool,
) -> bool {
    for (left, right) in rules {
        if *steps >= limits.max_rewrite_steps {
            return false;
        }
        let mut substitution = HashMap::new();
        if match_pattern(left, term, &mut substitution) {
            let Some(rewritten) = instantiate_term_bounded(
                right,
                &substitution,
                max_term_size,
                limits.max_term_depth.saturating_sub(depth),
            ) else {
                *hit_size_limit = true;
                continue;
            };
            *term = rewritten;
            *steps += 1;
            return true;
        }
    }
    if let Term::App(_, args) = term {
        let parent_size = 1 + args.iter().map(term_size).sum::<usize>();
        for arg in args {
            let child_budget =
                max_term_size.saturating_sub(parent_size.saturating_sub(term_size(arg)));
            if rewrite_term(
                arg,
                rules,
                steps,
                limits,
                child_budget,
                depth.saturating_add(1),
                hit_size_limit,
            ) {
                return true;
            }
        }
    }
    false
}

/// Instantiate a rewrite right-hand side without ever constructing a term
/// larger or deeper than the caller's limits. The node budget is charged for
/// every copied substitution occurrence, so rules such as `f(X) = g(X,X)`
/// cannot allocate an unbounded expansion before the replay loop checks its
/// intermediate-clause bound.
pub(super) fn instantiate_term_bounded(
    term: &Term,
    substitution: &HashMap<VarId, Term>,
    max_nodes: usize,
    max_depth: usize,
) -> Option<Term> {
    fn build(
        term: &Term,
        substitution: &HashMap<VarId, Term>,
        nodes: &mut usize,
        max_nodes: usize,
        depth: usize,
        max_depth: usize,
    ) -> Option<Term> {
        match term {
            Term::Var(var) => {
                if let Some(replacement) = substitution.get(var) {
                    return copy_term_bounded(replacement, nodes, max_nodes, depth, max_depth);
                }
                *nodes = nodes.checked_add(1)?;
                (*nodes <= max_nodes).then_some(Term::Var(*var))
            }
            Term::App(symbol, args) => {
                let child_depth = depth.checked_add(1)?;
                if child_depth > max_depth {
                    return None;
                }
                *nodes = nodes.checked_add(1)?;
                if *nodes > max_nodes {
                    return None;
                }
                let mut copied_args = Vec::with_capacity(args.len());
                for arg in args {
                    copied_args.push(build(
                        arg,
                        substitution,
                        nodes,
                        max_nodes,
                        child_depth,
                        max_depth,
                    )?);
                }
                Some(Term::App(*symbol, copied_args))
            }
        }
    }

    build(term, substitution, &mut 0, max_nodes, 0, max_depth)
}

pub(super) fn copy_term_bounded(
    term: &Term,
    nodes: &mut usize,
    max_nodes: usize,
    depth: usize,
    max_depth: usize,
) -> Option<Term> {
    match term {
        Term::Var(var) => {
            *nodes = nodes.checked_add(1)?;
            (*nodes <= max_nodes).then_some(Term::Var(*var))
        }
        Term::App(symbol, args) => {
            let child_depth = depth.checked_add(1)?;
            if child_depth > max_depth {
                return None;
            }
            *nodes = nodes.checked_add(1)?;
            if *nodes > max_nodes {
                return None;
            }
            let mut copied_args = Vec::with_capacity(args.len());
            for arg in args {
                copied_args.push(copy_term_bounded(
                    arg,
                    nodes,
                    max_nodes,
                    child_depth,
                    max_depth,
                )?);
            }
            Some(Term::App(*symbol, copied_args))
        }
    }
}

pub(super) fn match_pattern(
    pattern: &Term,
    target: &Term,
    substitution: &mut HashMap<VarId, Term>,
) -> bool {
    match (pattern, target) {
        (Term::Var(var), target) => match substitution.get(var) {
            Some(existing) => existing == target,
            None => {
                substitution.insert(*var, target.clone());
                true
            }
        },
        (Term::App(pattern_symbol, pattern_args), Term::App(target_symbol, target_args)) => {
            pattern_symbol == target_symbol
                && pattern_args.len() == target_args.len()
                && pattern_args
                    .iter()
                    .zip(target_args)
                    .all(|(pattern, target)| match_pattern(pattern, target, substitution))
        }
        _ => false,
    }
}

pub(super) fn term_var_set(term: &Term) -> HashSet<VarId> {
    let mut vars = HashSet::new();
    collect_term_vars_set(term, &mut vars);
    vars
}

pub(super) fn collect_term_vars_set(term: &Term, vars: &mut HashSet<VarId>) {
    match term {
        Term::Var(var) => {
            vars.insert(*var);
        }
        Term::App(_, args) => {
            for arg in args {
                collect_term_vars_set(arg, vars);
            }
        }
    }
}

pub(super) fn max_var_term(term: &Term) -> VarId {
    term_var_set(term).into_iter().max().unwrap_or(0)
}

pub(super) fn literal_var_set(literal: &Literal) -> HashSet<VarId> {
    let mut vars = HashSet::new();
    match &literal.atom {
        Atom::Pred(_, args) => {
            for arg in args {
                collect_term_vars_set(arg, &mut vars);
            }
        }
        Atom::Eq(left, right) => {
            collect_term_vars_set(left, &mut vars);
            collect_term_vars_set(right, &mut vars);
        }
    }
    vars
}

pub(super) fn clause_from_formula(
    formula: &Formula,
    limits: VerificationLimits,
) -> Option<Vec<Literal>> {
    let mut body = formula;
    while let Formula::Forall(_, inner) = body {
        body = inner;
    }
    let mut literals = Vec::new();
    collect_disjunction(body, &mut literals)?;
    (literals.len() <= limits.max_clause_literals).then_some(literals)
}

pub(super) fn collect_disjunction(formula: &Formula, out: &mut Vec<Literal>) -> Option<()> {
    match formula {
        Formula::Or(parts) => {
            for part in parts {
                collect_disjunction(part, out)?;
            }
            Some(())
        }
        Formula::Atom(atom) => {
            out.push(Literal {
                positive: true,
                atom: atom.clone(),
            });
            Some(())
        }
        Formula::Neg(inner) => match inner.as_ref() {
            Formula::Atom(atom) => {
                out.push(Literal {
                    positive: false,
                    atom: atom.clone(),
                });
                Some(())
            }
            _ => None,
        },
        Formula::False => Some(()),
        _ => None,
    }
}

pub(super) fn shift_clause(clause: &mut [Literal], shift: VarId) {
    for literal in clause {
        shift_atom(&mut literal.atom, shift);
    }
}

pub(super) fn shift_atom(atom: &mut Atom, shift: VarId) {
    match atom {
        Atom::Pred(_, terms) => terms.iter_mut().for_each(|term| shift_term(term, shift)),
        Atom::Eq(left, right) => {
            shift_term(left, shift);
            shift_term(right, shift);
        }
    }
}

pub(super) fn shift_term(term: &mut Term, shift: VarId) {
    match term {
        Term::Var(var) => *var = var.saturating_add(shift),
        Term::App(_, args) => args.iter_mut().for_each(|arg| shift_term(arg, shift)),
    }
}

pub(super) fn max_var_clause(clause: &[Literal]) -> VarId {
    clause
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .max()
        .unwrap_or(0)
}

pub(super) fn atom_vars(atom: &Atom) -> Vec<VarId> {
    let mut out = Vec::new();
    match atom {
        Atom::Pred(_, args) => args
            .iter()
            .for_each(|term| collect_term_vars(term, &mut out)),
        Atom::Eq(left, right) => {
            collect_term_vars(left, &mut out);
            collect_term_vars(right, &mut out);
        }
    }
    out
}

pub(super) fn collect_term_vars(term: &Term, out: &mut Vec<VarId>) {
    match term {
        Term::Var(var) => out.push(*var),
        Term::App(_, args) => args.iter().for_each(|arg| collect_term_vars(arg, out)),
    }
}

pub(super) fn unify_superposition_terms(
    left: &Term,
    right: &Term,
    substitution: &mut HashMap<VarId, Term>,
    rigid: &HashSet<VarId>,
) -> bool {
    let left = apply_substitution_term(left, substitution);
    let right = apply_substitution_term(right, substitution);
    if left == right {
        return true;
    }
    match (&left, &right) {
        (Term::Var(var), term) if !rigid.contains(var) => {
            if term.free_vars().contains(var) {
                return false;
            }
            substitution.insert(*var, term.clone());
            true
        }
        (Term::Var(_), _) => false,
        (_, Term::Var(_)) => false,
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args.iter())
                    .all(|(left, right)| {
                        unify_superposition_terms(left, right, substitution, rigid)
                    })
        }
    }
}

pub(super) fn unify_terms(
    left: &Term,
    right: &Term,
    substitution: &mut HashMap<VarId, Term>,
) -> bool {
    let left = resolve_term(left, substitution);
    let right = resolve_term(right, substitution);
    match (&left, &right) {
        (Term::Var(left), Term::Var(right)) if left == right => true,
        (Term::Var(var), term) | (term, Term::Var(var)) => {
            if occurs(*var, term, substitution) {
                false
            } else {
                substitution.insert(*var, term.clone());
                true
            }
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| unify_terms(left, right, substitution))
        }
    }
}

pub(super) fn resolve_term(term: &Term, substitution: &HashMap<VarId, Term>) -> Term {
    match term {
        Term::Var(var) => substitution
            .get(var)
            .map(|term| resolve_term(term, substitution))
            .unwrap_or_else(|| term.clone()),
        _ => term.clone(),
    }
}

pub(super) fn occurs(var: VarId, term: &Term, substitution: &HashMap<VarId, Term>) -> bool {
    match term {
        Term::Var(other) => {
            *other == var
                || substitution
                    .get(other)
                    .is_some_and(|term| occurs(var, term, substitution))
        }
        Term::App(_, args) => args.iter().any(|arg| occurs(var, arg, substitution)),
    }
}

pub(super) fn apply_substitution_literal(
    literal: &Literal,
    substitution: &HashMap<VarId, Term>,
) -> Literal {
    Literal {
        positive: literal.positive,
        atom: apply_substitution_atom(&literal.atom, substitution),
    }
}

pub(super) fn apply_substitution_atom(atom: &Atom, substitution: &HashMap<VarId, Term>) -> Atom {
    match atom {
        Atom::Pred(symbol, args) => Atom::Pred(
            *symbol,
            args.iter()
                .map(|term| apply_substitution_term(term, substitution))
                .collect(),
        ),
        Atom::Eq(left, right) => Atom::Eq(
            apply_substitution_term(left, substitution),
            apply_substitution_term(right, substitution),
        ),
    }
}

pub(super) fn apply_substitution_term(term: &Term, substitution: &HashMap<VarId, Term>) -> Term {
    match term {
        Term::Var(var) => substitution
            .get(var)
            .map(|term| apply_substitution_term(term, substitution))
            .unwrap_or_else(|| term.clone()),
        Term::App(symbol, args) => Term::App(
            *symbol,
            args.iter()
                .map(|arg| apply_substitution_term(arg, substitution))
                .collect(),
        ),
    }
}

pub(super) fn clause_alpha_equiv(left: &[Literal], right: &[Literal]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    // Match the most constrained literal shapes first. This keeps the
    // backtracking search complete (unlike an order-preserving large-clause
    // shortcut) while avoiding factorial work on clauses with distinct
    // predicates or polarities.
    let mut order: Vec<usize> = (0..left.len()).collect();
    order.sort_by_key(|&left_idx| {
        right
            .iter()
            .filter(|candidate| literal_shape_compatible(&left[left_idx], candidate))
            .count()
    });
    fn go(
        idx: usize,
        order: &[usize],
        left: &[Literal],
        right: &[Literal],
        used: &mut [bool],
        mapping: &mut HashMap<VarId, VarId>,
        reverse: &mut HashMap<VarId, VarId>,
    ) -> bool {
        if idx == left.len() {
            return true;
        }
        let left_idx = order[idx];
        for right_idx in 0..right.len() {
            if used[right_idx] || !literal_shape_compatible(&left[left_idx], &right[right_idx]) {
                continue;
            }
            let mut next_mapping = mapping.clone();
            let mut next_reverse = reverse.clone();
            if atom_alpha_equiv(
                &left[left_idx].atom,
                &right[right_idx].atom,
                &mut next_mapping,
                &mut next_reverse,
            ) {
                used[right_idx] = true;
                if go(
                    idx + 1,
                    order,
                    left,
                    right,
                    used,
                    &mut next_mapping,
                    &mut next_reverse,
                ) {
                    return true;
                }
                used[right_idx] = false;
            }
        }
        false
    }
    go(
        0,
        &order,
        left,
        right,
        &mut vec![false; right.len()],
        &mut HashMap::new(),
        &mut HashMap::new(),
    )
}

pub(super) fn literal_shape_compatible(left: &Literal, right: &Literal) -> bool {
    left.positive == right.positive
        && match (&left.atom, &right.atom) {
            (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
                left_symbol == right_symbol && left_args.len() == right_args.len()
            }
            (Atom::Eq(_, _), Atom::Eq(_, _)) => true,
            _ => false,
        }
}

/// Remove syntactically duplicate literals, keeping the first of each
/// class. Duplicate literals are logically inert (`C | L | L` ≡ `C | L`),
/// but the prover does not always condense intermediate clauses while
/// conclusions are condensed, so strict checks must compare modulo
/// condensation.
///
/// NOTE: only *syntactic* duplicates are removed. Merging
/// alpha-variant literals (`p(X,Y) | p(U,V)` to `p(X,Y)`) is unsound in
/// general (it strengthens the clause) and must go through real
/// condensation (unify + global substitution), never silent deletion.
pub(super) fn condense_clause(clause: &[Literal]) -> Vec<Literal> {
    let mut kept: Vec<Literal> = Vec::with_capacity(clause.len());
    for literal in clause {
        if !kept.contains(literal) {
            kept.push(literal.clone());
        }
    }
    kept
}

pub(super) fn atom_alpha_equiv(
    left: &Atom,
    right: &Atom,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
) -> bool {
    match (left, right) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| term_alpha_equiv(left, right, mapping, reverse))
        }
        (Atom::Eq(left_l, left_r), Atom::Eq(right_l, right_r)) => {
            let mut direct_mapping = mapping.clone();
            let mut direct_reverse = reverse.clone();
            if term_alpha_equiv(left_l, right_l, &mut direct_mapping, &mut direct_reverse)
                && term_alpha_equiv(left_r, right_r, &mut direct_mapping, &mut direct_reverse)
            {
                *mapping = direct_mapping;
                *reverse = direct_reverse;
                true
            } else {
                let mut flip_mapping = mapping.clone();
                let mut flip_reverse = reverse.clone();
                if term_alpha_equiv(left_l, right_r, &mut flip_mapping, &mut flip_reverse)
                    && term_alpha_equiv(left_r, right_l, &mut flip_mapping, &mut flip_reverse)
                {
                    *mapping = flip_mapping;
                    *reverse = flip_reverse;
                    true
                } else {
                    false
                }
            }
        }
        _ => false,
    }
}

pub(super) fn term_alpha_equiv(
    left: &Term,
    right: &Term,
    mapping: &mut HashMap<VarId, VarId>,
    reverse: &mut HashMap<VarId, VarId>,
) -> bool {
    match (left, right) {
        (Term::Var(left), Term::Var(right)) => {
            if let Some(mapped) = mapping.get(left) {
                mapped == right
            } else if reverse.contains_key(right) {
                false
            } else {
                mapping.insert(*left, *right);
                reverse.insert(*right, *left);
                true
            }
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            left_symbol == right_symbol
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| term_alpha_equiv(left, right, mapping, reverse))
        }
        _ => false,
    }
}

pub(super) fn contains_exists(formula: &Formula) -> bool {
    match formula {
        Formula::Exists(_, _) => true,
        Formula::Forall(_, body) | Formula::Neg(body) => contains_exists(body),
        Formula::And(parts) | Formula::Or(parts) => parts.iter().any(contains_exists),
        Formula::Implies(left, right) | Formula::Iff(left, right) => {
            contains_exists(left) || contains_exists(right)
        }
        Formula::Atom(_) | Formula::True | Formula::False => false,
    }
}

pub(super) fn alpha_equiv(left: &Formula, right: &Formula) -> bool {
    mrs_core::alpha::alpha_equiv(left, right)
}

/// Node and depth ceilings for an NNF conversion that has no
/// `VerificationLimits` in hand. Both are far above any real TPTP formula; they
/// exist so a nested biconditional cannot expand without bound.
pub(super) const NNF_NODE_BUDGET: usize = 100_000;
pub(super) const NNF_DEPTH_BUDGET: usize = 256;

/// NNF under the caller's limits, for the many sites that normalise a formula
/// before comparing it.
///
/// `to_nnf` is unbounded and NNF *distributes* nested biconditionals, so a
/// right-nested `<=>` chain of depth n expands to up to 2^n nodes. Every
/// normalising site in the kernel therefore goes through this helper and
/// reports `Inconclusive` when the result would be too large, instead of
/// spending the caller's whole budget inside one conversion. The
/// ProoVer-2026 fixture `PRV043+1` is a 100-term chain: before this bound the
/// verifier spent unbounded time in its own problem preparation and produced no
/// verdict at all.
pub(super) fn to_nnf_checked(formula: &Formula, limits: VerificationLimits) -> Option<Formula> {
    to_nnf_bounded(formula, limits.max_formula_nodes, limits.max_term_depth)
}
