use vstd::prelude::*;

verus! {

/// First-order terms with variables, constants, and unary/binary functions.
pub enum Term {
    Var(u64),
    Const(u64),
    App1(u64, Box<Term>),
    App2(u64, Box<Term>, Box<Term>),
}

/// A term-tree position is a sequence of child indices. Unary applications
/// have child 0; binary applications have children 0 (left) and 1 (right).
pub struct TermPosition {
    path: Seq<nat>,
}

pub enum Atom {
    Pred0(u64),
    Pred1(u64, Box<Term>),
    Pred2(u64, Box<Term>, Box<Term>),
    Eq(Term, Term),
}

pub struct Literal {
    positive: bool,
    atom: Atom,
}

pub struct Clause {
    literals: Seq<Literal>,
}

spec fn seq_equal<T>(left: Seq<T>, right: Seq<T>) -> bool {
    left.len() == right.len()
        && forall|i: int| 0 <= i < left.len() ==> left[i] == right[i]
}

spec fn clause_equal(left: Clause, right: Clause) -> bool {
    seq_equal(left.literals, right.literals)
}

spec fn literal_permutation_forward_at(
    original: Clause,
    reordered: Clause,
    order: Seq<usize>,
    reordered_index: int,
) -> bool
    recommends 0 <= reordered_index < order.len()
{
    0 <= (order[reordered_index] as int)
        && (order[reordered_index] as int) < original.literals.len()
        && reordered.literals[reordered_index]
            == original.literals[(order[reordered_index] as int)]
}

spec fn literal_permutation_inverse_at(
    order: Seq<usize>,
    inverse: Seq<usize>,
    original_index: int,
) -> bool
    recommends 0 <= original_index < inverse.len()
{
    (inverse[original_index] as int) < order.len()
        && (order[(inverse[original_index] as int)] as int) == original_index
}

#[verifier::reject_recursive_types(D)]
pub struct Interpretation<D> {
    // Denotations belong to an arbitrary semantic carrier D, not syntax IDs.
    // ISet and total IMap interpretations impose no cardinality ceiling.
    domain: ISet<D>,
    functions: IMap<(u64, Seq<D>), D>,
    predicates: IMap<(u64, Seq<D>), bool>,
}

#[verifier::reject_recursive_types(D)]
pub struct Valuation<D> {
    values: IMap<u64, D>,
}

#[verifier::reject_recursive_types(D)]
pub struct Model<D> {
    interp: Interpretation<D>,
    valuation: Valuation<D>,
}

/// The semantic carrier is non-empty and all signature interpretations are
/// total and return carrier elements. Predicate interpretations are total as
/// well, so substituted argument tuples are always defined.
spec fn interpretation_well_formed<D>(interp: Interpretation<D>) -> bool {
    (exists|x: D| interp.domain.contains(x))
        && interp.functions.is_full()
        && interp.predicates.is_full()
        && forall|f: u64, args: Seq<D>|
            interp.domain.contains(interp.functions[(f, args)])
}

spec fn valuation_well_formed<D>(interp: Interpretation<D>, valuation: Valuation<D>) -> bool {
    valuation.values.is_full()
        && forall|x: u64| interp.domain.contains(valuation.values[x])
}

/// Truth of a universally closed formula with one free variable.
pub struct UniversalFormula {
    body: IMap<int, bool>,
}

spec fn formula_holds(formula: UniversalFormula) -> bool {
    forall|value: int| formula.body[value]
}

proof fn universal_formula_instance(formula: UniversalFormula, chosen: int)
    requires formula_holds(formula)
    ensures formula.body[chosen]
{
    assert(formula.body[chosen]);
}

/// A finite simultaneous substitution. Duplicate-free domains are checked by
/// the executable checker below. RHS terms are not recursively substituted.
pub struct Substitution {
    bindings: Seq<(u64, Term)>,
}

spec fn lookup_rec(bindings: Seq<(u64, Term)>, v: u64, n: nat) -> Option<Term>
    decreases n
{
    if n == 0 {
        None
    } else if bindings[n - 1].0 == v {
        Some(bindings[n - 1].1)
    } else {
        lookup_rec(bindings, v, (n - 1) as nat)
    }
}

spec fn lookup(sigma: Substitution, v: u64) -> Option<Term> {
    lookup_rec(sigma.bindings, v, sigma.bindings.len())
}

spec fn apply(term: Term, sigma: Substitution) -> Term
    decreases term
{
    match term {
        Term::Var(v) => match lookup(sigma, v) {
            Some(t) => t,
            None => Term::Var(v),
        },
        Term::Const(c) => Term::Const(c),
        Term::App1(f, child) => Term::App1(f, Box::new(apply(*child, sigma))),
        Term::App2(f, left, right) => Term::App2(
            f,
            Box::new(apply(*left, sigma)),
            Box::new(apply(*right, sigma)),
        ),
    }
}

spec fn eval<D>(term: Term, interp: Interpretation<D>, valuation: Valuation<D>) -> D
    decreases term
{
    match term {
        Term::Var(v) => valuation.values[v],
        Term::Const(c) => interp.functions[(c, seq![])],
        Term::App1(f, child) => interp.functions[(f, seq![eval(*child, interp, valuation)])],
        Term::App2(f, left, right) => interp.functions[(
            f,
            seq![eval(*left, interp, valuation), eval(*right, interp, valuation)],
        )],
    }
}

/// Replace the first occurrence of `needle` in a term, searching left to
/// right. The Boolean records whether a replacement was performed.
spec fn replace_term(term: Term, needle: Term, replacement: Term) -> (Term, bool)
    decreases term
{
    if term == needle {
        (replacement, true)
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => (term, false),
            Term::App1(f, child) => {
                let (child2, changed) = replace_term(*child, needle, replacement);
                (Term::App1(f, Box::new(child2)), changed)
            },
            Term::App2(f, left, right) => {
                let (left2, changed_left) = replace_term(*left, needle, replacement);
                if changed_left {
                    (Term::App2(f, Box::new(left2), right), true)
                } else {
                    let (right2, changed_right) = replace_term(*right, needle, replacement);
                    (Term::App2(f, left, Box::new(right2)), changed_right)
                }
            },
        }
    }
}

spec fn term_at_position(term: Term, position: TermPosition, depth: nat) -> Option<Term>
    recommends depth <= position.path.len()
    decreases term
{
    if depth == position.path.len() {
        Some(term)
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => None,
            Term::App1(_, child) => {
                if position.path[depth as int] == 0 {
                    term_at_position(*child, position, depth + 1)
                } else {
                    None
                }
            },
            Term::App2(_, left, right) => {
                if position.path[depth as int] == 0 {
                    term_at_position(*left, position, depth + 1)
                } else if position.path[depth as int] == 1 {
                    term_at_position(*right, position, depth + 1)
                } else {
                    None
                }
            },
        }
    }
}

spec fn replace_at_position(
    term: Term,
    position: TermPosition,
    replacement: Term,
    depth: nat,
) -> Option<Term>
    recommends depth <= position.path.len()
    decreases term
{
    if depth == position.path.len() {
        Some(replacement)
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => None,
            Term::App1(f, child) => {
                if position.path[depth as int] == 0 {
                    match replace_at_position(*child, position, replacement, depth + 1) {
                        Some(child2) => Some(Term::App1(f, Box::new(child2))),
                        None => None,
                    }
                } else {
                    None
                }
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    match replace_at_position(*left, position, replacement, depth + 1) {
                        Some(left2) => Some(Term::App2(f, Box::new(left2), right)),
                        None => None,
                    }
                } else if position.path[depth as int] == 1 {
                    match replace_at_position(*right, position, replacement, depth + 1) {
                        Some(right2) => Some(Term::App2(f, left, Box::new(right2))),
                        None => None,
                    }
                } else {
                    None
                }
            },
        }
    }
}

spec fn replace_at_position_preserving_context(
    term: Term,
    position: TermPosition,
    replacement: Term,
    depth: nat,
) -> Option<Term>
    recommends depth <= position.path.len()
    decreases term
{
    if depth == position.path.len() {
        Some(replacement)
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => None,
            Term::App1(f, child) => {
                if position.path[depth as int] == 0 {
                    match replace_at_position_preserving_context(
                        *child, position, replacement, depth + 1,
                    ) {
                        Some(child2) => Some(Term::App1(f, Box::new(child2))),
                        None => None,
                    }
                } else { None }
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    match replace_at_position_preserving_context(
                        *left, position, replacement, depth + 1,
                    ) {
                        Some(left2) => Some(Term::App2(f, Box::new(left2), right)),
                        None => None,
                    }
                } else if position.path[depth as int] == 1 {
                    match replace_at_position_preserving_context(
                        *right, position, replacement, depth + 1,
                    ) {
                        Some(right2) => Some(Term::App2(f, left, Box::new(right2))),
                        None => None,
                    }
                } else { None }
            },
        }
    }
}

proof fn replace_at_valid_position_exists(
    term: Term,
    position: TermPosition,
    replacement: Term,
    depth: nat,
)
    requires depth <= position.path.len(),
        term_at_position(term, position, depth).is_some(),
    ensures replace_at_position(term, position, replacement, depth).is_some()
    decreases position.path.len() - depth
{
    if depth == position.path.len() {
        assert(replace_at_position(term, position, replacement, depth)
            == Some(replacement));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {
                assert(term_at_position(term, position, depth) == None);
            },
            Term::App1(_, child) => {
                assert(position.path[depth as int] == 0);
                assert(term_at_position(*child, position, depth + 1).is_some());
                replace_at_valid_position_exists(*child, position, replacement, depth + 1);
            },
            Term::App2(_, left, right) => {
                if position.path[depth as int] == 0 {
                    assert(term_at_position(*left, position, depth + 1).is_some());
                    replace_at_valid_position_exists(*left, position, replacement, depth + 1);
                } else {
                    assert(position.path[depth as int] == 1);
                    assert(term_at_position(*right, position, depth + 1).is_some());
                    replace_at_valid_position_exists(*right, position, replacement, depth + 1);
                }
            },
        }
    }
}

proof fn replacement_commutes_with_substitution_at_position(
    term: Term,
    sigma: Substitution,
    position: TermPosition,
    replacement: Term,
    depth: nat,
)
    requires depth <= position.path.len(),
        term_at_position(term, position, depth).is_some(),
    ensures replace_at_position(apply(term, sigma), position,
            apply(replacement, sigma), depth)
        == match replace_at_position(term, position, replacement, depth) {
            Some(rewritten) => Some(apply(rewritten, sigma)),
            None => None,
        }
    decreases position.path.len() - depth
{
    if depth == position.path.len() {
        assert(replace_at_position(term, position, replacement, depth) == Some(replacement));
        assert(replace_at_position(apply(term, sigma), position,
            apply(replacement, sigma), depth) == Some(apply(replacement, sigma)));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {
                assert(term_at_position(term, position, depth) == None);
            },
            Term::App1(f, child) => {
                assert(position.path[depth as int] == 0);
                replacement_commutes_with_substitution_at_position(
                    *child, sigma, position, replacement, depth + 1,
                );
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    replacement_commutes_with_substitution_at_position(
                        *left, sigma, position, replacement, depth + 1,
                    );
                } else {
                    assert(position.path[depth as int] == 1);
                    replacement_commutes_with_substitution_at_position(
                        *right, sigma, position, replacement, depth + 1,
                    );
                }
            },
        }
    }
}

proof fn position_replacement_preserves_evaluation<D>(
    term: Term,
    position: TermPosition,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
    depth: nat,
)
    requires
        interp.functions.is_full(),
        depth <= position.path.len(),
        term_at_position(term, position, depth).is_some(),
        match term_at_position(term, position, depth) {
            Some(found) => eval(found, interp, valuation) == eval(replacement, interp, valuation),
            None => false,
        },
    ensures
        replace_at_position(term, position, replacement, depth).is_some(),
        match replace_at_position(term, position, replacement, depth) {
            Some(replaced) => eval(replaced, interp, valuation) == eval(term, interp, valuation),
            None => false,
        }
    decreases term
{
    if depth == position.path.len() {
        assert(term_at_position(term, position, depth) == Some(term));
        assert(replace_at_position(term, position, replacement, depth) == Some(replacement));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {
                assert(term_at_position(term, position, depth) == None);
            },
            Term::App1(f, child) => {
                assert(position.path[depth as int] == 0);
                position_replacement_preserves_evaluation(
                    *child, position, replacement, interp, valuation, depth + 1,
                );
                assert(replace_at_position(term, position, replacement, depth).is_some());
                assert(interp.functions.is_full());
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    position_replacement_preserves_evaluation(
                        *left, position, replacement, interp, valuation, depth + 1,
                    );
                    assert(replace_at_position(term, position, replacement, depth).is_some());
                } else {
                    assert(position.path[depth as int] == 1);
                    position_replacement_preserves_evaluation(
                        *right, position, replacement, interp, valuation, depth + 1,
                    );
                    assert(replace_at_position(term, position, replacement, depth).is_some());
                }
                assert(interp.functions.is_full());
            },
        }
    }
}

/// First-order function interpretations are congruent: replacing an
/// occurrence by a term with the same denotation preserves the whole term.
proof fn eval_after_replacing_equal_subterm<D>(
    term: Term,
    needle: Term,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        eval(needle, interp, valuation) == eval(replacement, interp, valuation),
    ensures
        replace_term(term, needle, replacement).1
            ==> eval(replace_term(term, needle, replacement).0, interp, valuation)
                == eval(term, interp, valuation)
    decreases term
{
    if term == needle {
        assert(replace_term(term, needle, replacement) == (replacement, true));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {},
            Term::App1(f, child) => {
                eval_after_replacing_equal_subterm(
                    *child, needle, replacement, interp, valuation,
                );
                if replace_term(*child, needle, replacement).1 {
                    assert(eval(replace_term(*child, needle, replacement).0, interp, valuation)
                        == eval(*child, interp, valuation));
                }
            },
            Term::App2(f, left, right) => {
                eval_after_replacing_equal_subterm(
                    *left, needle, replacement, interp, valuation,
                );
                if replace_term(*left, needle, replacement).1 {
                    assert(eval(replace_term(*left, needle, replacement).0, interp, valuation)
                        == eval(*left, interp, valuation));
                } else {
                    eval_after_replacing_equal_subterm(
                        *right, needle, replacement, interp, valuation,
                    );
                    if replace_term(*right, needle, replacement).1 {
                        assert(eval(replace_term(*right, needle, replacement).0, interp, valuation)
                            == eval(*right, interp, valuation));
                    }
                }
            },
        }
    }
}

proof fn eval_in_domain<D>(term: Term, interp: Interpretation<D>, valuation: Valuation<D>)
    requires
        interpretation_well_formed(interp),
        valuation_well_formed(interp, valuation),
    ensures interp.domain.contains(eval(term, interp, valuation))
    decreases term
{
    match term {
        Term::Var(v) => {
            assert(interp.domain.contains(valuation.values[v]));
        },
        Term::Const(c) => {
            assert(interp.domain.contains(interp.functions[(c, seq![])]));
        },
        Term::App1(f, child) => {
            eval_in_domain(*child, interp, valuation);
            assert(interp.domain.contains(interp.functions[
                (f, seq![eval(*child, interp, valuation)])]));
        },
        Term::App2(f, left, right) => {
            eval_in_domain(*left, interp, valuation);
            eval_in_domain(*right, interp, valuation);
            assert(interp.domain.contains(interp.functions[(
                f,
                seq![eval(*left, interp, valuation), eval(*right, interp, valuation)],
            )]));
        },
    }
}

/// Update variables simultaneously: each replacement is interpreted using
/// the original valuation and unmapped variables retain their original value.
spec fn valuation_after<D>(
    interp: Interpretation<D>,
    valuation: Valuation<D>,
    sigma: Substitution,
) -> Valuation<D> {
    Valuation {
        values: IMap::total(|x: u64| match lookup(sigma, x) {
            Some(replacement) => eval(replacement, interp, valuation),
            None => valuation.values[x],
        }),
    }
}

/// A model pointwise updated by the simultaneous substitution. Keeping the
/// denotation as a total IMap makes instance semantics available for every
/// variable in a parent clause.
spec fn update_valuation<D>(interp: Interpretation<D>, valuation: Valuation<D>, sigma: Substitution)
    -> Valuation<D>
{
    Valuation {
        values: IMap::total(|x: u64| match lookup(sigma, x) {
            Some(replacement) => eval(replacement, interp, valuation),
            None => valuation.values[x],
        }),
    }
}

proof fn updated_valuation_well_formed<D>(
    interp: Interpretation<D>,
    valuation: Valuation<D>,
    sigma: Substitution,
)
    requires
        interpretation_well_formed(interp),
        valuation_well_formed(interp, valuation),
    ensures valuation_well_formed(interp, update_valuation(interp, valuation, sigma))
{
    assert forall|x: u64| interp.domain.contains(
        update_valuation(interp, valuation, sigma).values[x]) by {
        match lookup(sigma, x) {
            Some(replacement) => {
                eval_in_domain(replacement, interp, valuation);
            },
            None => {
                assert(interp.domain.contains(valuation.values[x]));
            },
        }
    }
}

/// Applying a simultaneous substitution to a term and then evaluating it is
/// equivalent to evaluating the original term under the substitution-updated
/// valuation. This is the general semantic bridge used by inference proofs.
proof fn eval_after_substitution<D>(
    term: Term,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        valuation.values.is_full(),
    ensures eval(apply(term, sigma), interp, valuation)
        == eval(term, interp, valuation_after(interp, valuation, sigma))
    decreases term
{
    match term {
        Term::Var(x) => {
            match lookup(sigma, x) {
                Some(replacement) => {
                    assert(apply(Term::Var(x), sigma) == replacement);
                    assert(valuation_after(interp, valuation, sigma).values[x]
                        == eval(replacement, interp, valuation));
                },
                None => {
                    assert(apply(Term::Var(x), sigma) == Term::Var(x));
                    assert(valuation_after(interp, valuation, sigma).values[x]
                        == valuation.values[x]);
                },
            }
        },
        Term::Const(_) => {},
        Term::App1(f, child) => {
            eval_after_substitution(*child, sigma, interp, valuation);
        },
        Term::App2(f, left, right) => {
            eval_after_substitution(*left, sigma, interp, valuation);
            eval_after_substitution(*right, sigma, interp, valuation);
        },
    }
}

spec fn atom_holds<D>(atom: Atom, interp: Interpretation<D>, valuation: Valuation<D>) -> bool
    decreases atom
{
    match atom {
        Atom::Pred0(p) => interp.predicates[(p, seq![])],
        Atom::Pred1(p, arg) => interp.predicates[(p, seq![eval(*arg, interp, valuation)])],
        Atom::Pred2(p, left, right) => interp.predicates[(
            p,
            seq![eval(*left, interp, valuation), eval(*right, interp, valuation)],
        )],
        Atom::Eq(left, right) => eval(left, interp, valuation) == eval(right, interp, valuation),
    }
}

/// Replace one occurrence in an atom's term arguments, searching in argument
/// order. Predicate symbols and literal polarity are unchanged.
spec fn replace_atom(atom: Atom, needle: Term, replacement: Term) -> (Atom, bool)
    decreases atom
{
    match atom {
        Atom::Pred0(p) => (Atom::Pred0(p), false),
        Atom::Pred1(p, arg) => {
            let (arg2, changed) = replace_term(*arg, needle, replacement);
            (Atom::Pred1(p, Box::new(arg2)), changed)
        },
        Atom::Pred2(p, left, right) => {
            let (left2, changed_left) = replace_term(*left, needle, replacement);
            if changed_left {
                (Atom::Pred2(p, Box::new(left2), right), true)
            } else {
                let (right2, changed_right) = replace_term(*right, needle, replacement);
                (Atom::Pred2(p, left, Box::new(right2)), changed_right)
            }
        },
        Atom::Eq(left, right) => {
            let (left2, changed_left) = replace_term(left, needle, replacement);
            if changed_left {
                (Atom::Eq(left2, right), true)
            } else {
                let (right2, changed_right) = replace_term(right, needle, replacement);
                (Atom::Eq(left, right2), changed_right)
            }
        },
    }
}

proof fn atom_holds_after_equal_subterm_replacement<D>(
    atom: Atom,
    needle: Term,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        eval(needle, interp, valuation) == eval(replacement, interp, valuation),
    ensures replace_atom(atom, needle, replacement).1
        ==> atom_holds(replace_atom(atom, needle, replacement).0, interp, valuation)
            == atom_holds(atom, interp, valuation)
    decreases atom
{
    match atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            eval_after_replacing_equal_subterm(*arg, needle, replacement, interp, valuation);
        },
        Atom::Pred2(_, left, right) => {
            eval_after_replacing_equal_subterm(*left, needle, replacement, interp, valuation);
            if !replace_term(*left, needle, replacement).1 {
                eval_after_replacing_equal_subterm(*right, needle, replacement, interp, valuation);
            }
        },
        Atom::Eq(left, right) => {
            eval_after_replacing_equal_subterm(left, needle, replacement, interp, valuation);
            if !replace_term(left, needle, replacement).1 {
                eval_after_replacing_equal_subterm(right, needle, replacement, interp, valuation);
            }
        },
    }
}

spec fn replace_literal(literal: Literal, needle: Term, replacement: Term) -> (Literal, bool) {
    let (atom2, changed) = replace_atom(literal.atom, needle, replacement);
    (Literal { positive: literal.positive, atom: atom2 }, changed)
}

spec fn atom_at_position(atom: Atom, slot: nat, position: TermPosition) -> Option<Term> {
    match atom {
        Atom::Pred0(_) => None,
        Atom::Pred1(_, arg) => {
            if slot == 0 { term_at_position(*arg, position, 0) } else { None }
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                term_at_position(*left, position, 0)
            } else if slot == 1 {
                term_at_position(*right, position, 0)
            } else {
                None
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                term_at_position(left, position, 0)
            } else if slot == 1 {
                term_at_position(right, position, 0)
            } else {
                None
            }
        },
    }
}

spec fn replace_atom_at_position(
    atom: Atom,
    slot: nat,
    position: TermPosition,
    replacement: Term,
) -> Option<Atom> {
    match atom {
        Atom::Pred0(_) => None,
        Atom::Pred1(p, arg) => {
            if slot == 0 {
                match replace_at_position(*arg, position, replacement, 0) {
                    Some(arg2) => Some(Atom::Pred1(p, Box::new(arg2))),
                    None => None,
                }
            } else { None }
        },
        Atom::Pred2(p, left, right) => {
            if slot == 0 {
                match replace_at_position(*left, position, replacement, 0) {
                    Some(left2) => Some(Atom::Pred2(p, Box::new(left2), right)),
                    None => None,
                }
            } else if slot == 1 {
                match replace_at_position(*right, position, replacement, 0) {
                    Some(right2) => Some(Atom::Pred2(p, left, Box::new(right2))),
                    None => None,
                }
            } else { None }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                match replace_at_position(left, position, replacement, 0) {
                    Some(left2) => Some(Atom::Eq(left2, right)),
                    None => None,
                }
            } else if slot == 1 {
                match replace_at_position(right, position, replacement, 0) {
                    Some(right2) => Some(Atom::Eq(left, right2)),
                    None => None,
                }
            } else { None }
        },
    }
}

spec fn literal_at_position(
    literal: Literal,
    slot: nat,
    position: TermPosition,
) -> Option<Term> {
    atom_at_position(literal.atom, slot, position)
}

spec fn term_variables(term: Term) -> Set<u64>
    decreases term
{
    match term {
        Term::Var(v) => Set::empty().insert(v),
        Term::Const(_) => Set::empty(),
        Term::App1(_, child) => term_variables(*child),
        Term::App2(_, left, right) => term_variables(*left).union(term_variables(*right)),
    }
}

spec fn atom_variables(atom: Atom) -> Set<u64>
    decreases atom
{
    match atom {
        Atom::Pred0(_) => Set::empty(),
        Atom::Pred1(_, arg) => term_variables(*arg),
        Atom::Pred2(_, left, right) => term_variables(*left).union(term_variables(*right)),
        Atom::Eq(left, right) => term_variables(left).union(term_variables(right)),
    }
}

spec fn literal_variables(literal: Literal) -> Set<u64> {
    atom_variables(literal.atom)
}

spec fn renaming_substitution(sigma: Substitution) -> bool {
    forall|v: u64| lookup(sigma, v).is_some()
        ==> exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh))
}

spec fn renames_variables_on(sigma: Substitution, variables: Set<u64>) -> bool {
    forall|v: u64| variables.contains(v)
        ==> exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh))
}

proof fn renaming_restricts_to_subset(sigma: Substitution, subset: Set<u64>, superset: Set<u64>)
    requires renames_variables_on(sigma, superset),
        forall|v: u64| subset.contains(v) ==> superset.contains(v),
    ensures renames_variables_on(sigma, subset)
{}

proof fn apply_view_exec_term(term: ExecTerm, bindings: Seq<ExecBinding>)
    ensures apply(view(term), view_subst(bindings)) == view(apply_exec_model(term, bindings))
    decreases term
{
    match term {
        ExecTerm::Var(v) => {
            match lookup(view_subst(bindings), v) {
                Some(t) => {
                    assert(apply(Term::Var(v), view_subst(bindings)) == t);
                    assert(apply_exec_model(term, bindings) == view_to_exec(t));
                    view_to_exec_roundtrip(t);
                },
                None => assert(view(apply_exec_model(term, bindings)) == Term::Var(v)),
            }
        },
        ExecTerm::Const(_) => {},
        ExecTerm::App1(f, child) => apply_view_exec_term(*child, bindings),
        ExecTerm::App2(f, left, right) => {
            apply_view_exec_term(*left, bindings);
            apply_view_exec_term(*right, bindings);
        },
    }
}

proof fn renaming_preserves_selected_position(
    literal: Literal,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
    variables: Set<u64>,
)
    requires
        renaming_substitution(sigma),
        renames_variables_on(sigma, variables),
        forall|v: u64| literal_variables(literal).contains(v) ==> variables.contains(v),
    ensures match literal_at_position(literal, slot, position) {
        Some(term) => literal_at_position(substitute_literal(literal, sigma), slot, position)
            == Some(apply(term, sigma)),
        None => literal_at_position(substitute_literal(literal, sigma), slot, position) == None,
    }
{
    match literal.atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            if slot == 0 {
                term_position_substitution(*arg, sigma, position, 0);
            }
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                term_position_substitution(*left, sigma, position, 0);
            } else if slot == 1 {
                term_position_substitution(*right, sigma, position, 0);
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                term_position_substitution(left, sigma, position, 0);
            } else if slot == 1 {
                term_position_substitution(right, sigma, position, 0);
            }
        },
    }
}

proof fn executable_freshening_preserves_selected_position(
    literal: Literal,
    sigma: Substitution,
    variables: Set<u64>,
    slot: nat,
    position: TermPosition,
)
    requires
        renaming_substitution(sigma),
        renames_variables_on(sigma, variables),
        forall|v: u64| literal_variables(literal).contains(v) ==> variables.contains(v),
    ensures match literal_at_position(literal, slot, position) {
        Some(term) => literal_at_position(substitute_literal(literal, sigma), slot, position)
            == Some(apply(term, sigma)),
        None => literal_at_position(substitute_literal(literal, sigma), slot, position) == None,
    }
{
    renaming_preserves_selected_position(literal, sigma, slot, position, variables);
}

/// Lift successful path stability through atoms and literal polarity. This is
/// the certificate-facing position fact for a general unifier, which may map
/// the selected subterm itself to a non-variable term.
proof fn literal_position_substitution_success(
    literal: Literal,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
)
    requires literal_at_position(literal, slot, position).is_some(),
    ensures match literal_at_position(literal, slot, position) {
        Some(found) => literal_at_position(
            substitute_literal(literal, sigma), slot, position,
        ) == Some(apply(found, sigma)),
        None => false,
    }
{
    match literal.atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            assert(slot == 0);
            assert(term_at_position(*arg, position, 0).is_some());
            term_position_substitution_success(*arg, sigma, position, 0);
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                assert(term_at_position(*left, position, 0).is_some());
                term_position_substitution_success(*left, sigma, position, 0);
            } else {
                assert(slot == 1);
                assert(term_at_position(*right, position, 0).is_some());
                term_position_substitution_success(*right, sigma, position, 0);
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                assert(term_at_position(left, position, 0).is_some());
                term_position_substitution_success(left, sigma, position, 0);
            } else {
                assert(slot == 1);
                assert(term_at_position(right, position, 0).is_some());
                term_position_substitution_success(right, sigma, position, 0);
            }
        },
    }
}

proof fn atom_position_substitution_success(
    atom: Atom,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
)
    requires atom_at_position(atom, slot, position).is_some(),
    ensures match atom_at_position(atom, slot, position) {
        Some(found) => atom_at_position(substitute_atom(atom, sigma), slot, position)
            == Some(apply(found, sigma)),
        None => false,
    }
{
    match atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            assert(slot == 0);
            assert(term_at_position(*arg, position, 0).is_some());
            term_position_substitution_success(*arg, sigma, position, 0);
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                assert(term_at_position(*left, position, 0).is_some());
                term_position_substitution_success(*left, sigma, position, 0);
            } else {
                assert(slot == 1);
                assert(term_at_position(*right, position, 0).is_some());
                term_position_substitution_success(*right, sigma, position, 0);
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                assert(term_at_position(left, position, 0).is_some());
                term_position_substitution_success(left, sigma, position, 0);
            } else {
                assert(slot == 1);
                assert(term_at_position(right, position, 0).is_some());
                term_position_substitution_success(right, sigma, position, 0);
            }
        },
    }
}

proof fn term_position_substitution(
    term: Term,
    sigma: Substitution,
    position: TermPosition,
    depth: nat,
)
    requires depth <= position.path.len(), renaming_substitution(sigma)
    ensures match term_at_position(term, position, depth) {
        Some(found) => term_at_position(apply(term, sigma), position, depth)
            == Some(apply(found, sigma)),
        None => term_at_position(apply(term, sigma), position, depth) == None,
    }
    decreases position.path.len() - depth
{
    if depth == position.path.len() {
        assert(term_at_position(term, position, depth) == Some(term));
        assert(term_at_position(apply(term, sigma), position, depth)
            == Some(apply(term, sigma)));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {
                assert(term_at_position(term, position, depth) == None);
                match term {
                    Term::Var(v) => match lookup(sigma, v) {
                        Some(Term::Var(fresh)) => {
                            assert(apply(term, sigma) == Term::Var(fresh));
                            assert(term_at_position(Term::Var(fresh), position, depth) == None);
                        },
                        _ => {},
                    },
                    Term::Const(_) => {},
                    _ => {},
                }
            },
            Term::App1(f, child) => {
                if position.path[depth as int] == 0 {
                    term_position_substitution(*child, sigma, position, depth + 1);
                } else {
                    assert(term_at_position(term, position, depth) == None);
                    assert(term_at_position(apply(term, sigma), position, depth) == None);
                }
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    term_position_substitution(*left, sigma, position, depth + 1);
                } else if position.path[depth as int] == 1 {
                    term_position_substitution(*right, sigma, position, depth + 1);
                } else {
                    assert(term_at_position(term, position, depth) == None);
                    assert(term_at_position(apply(term, sigma), position, depth) == None);
                }
            },
        }
    }
}

/// A substitution preserves any already-valid function-tree position, even
/// when it maps the variable at that position to a compound term. The
/// renaming-only lemma above also characterizes invalid positions; this
/// success-only version is the one needed after general unification.
proof fn term_position_substitution_success(
    term: Term,
    sigma: Substitution,
    position: TermPosition,
    depth: nat,
)
    requires
        depth <= position.path.len(),
        term_at_position(term, position, depth).is_some(),
    ensures match term_at_position(term, position, depth) {
        Some(found) => term_at_position(apply(term, sigma), position, depth)
            == Some(apply(found, sigma)),
        None => false,
    }
    decreases position.path.len() - depth
{
    if depth == position.path.len() {
        assert(term_at_position(term, position, depth) == Some(term));
        assert(term_at_position(apply(term, sigma), position, depth)
            == Some(apply(term, sigma)));
    } else {
        match term {
            Term::Var(_) | Term::Const(_) => {
                assert(term_at_position(term, position, depth) == None);
            },
            Term::App1(f, child) => {
                assert(position.path[depth as int] == 0);
                assert(term_at_position(*child, position, depth + 1).is_some());
                term_position_substitution_success(*child, sigma, position, depth + 1);
            },
            Term::App2(f, left, right) => {
                if position.path[depth as int] == 0 {
                    assert(term_at_position(*left, position, depth + 1).is_some());
                    term_position_substitution_success(*left, sigma, position, depth + 1);
                } else {
                    assert(position.path[depth as int] == 1);
                    assert(term_at_position(*right, position, depth + 1).is_some());
                    term_position_substitution_success(*right, sigma, position, depth + 1);
                }
            },
        }
    }
}

spec fn replace_literal_at_position(
    literal: Literal,
    slot: nat,
    position: TermPosition,
    replacement: Term,
) -> Option<Literal> {
    match replace_atom_at_position(literal.atom, slot, position, replacement) {
        Some(atom2) => Some(Literal { positive: literal.positive, atom: atom2 }),
        None => None,
    }
}

proof fn atom_holds_after_position_replacement<D>(
    atom: Atom,
    slot: nat,
    position: TermPosition,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        atom_at_position(atom, slot, position).is_some(),
        replace_atom_at_position(atom, slot, position, replacement).is_some(),
        match atom_at_position(atom, slot, position) {
            Some(found) => eval(found, interp, valuation) == eval(replacement, interp, valuation),
            None => false,
        },
    ensures match replace_atom_at_position(atom, slot, position, replacement) {
        Some(replaced) => atom_holds(replaced, interp, valuation)
            == atom_holds(atom, interp, valuation),
        None => false,
    }
{
    match atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            position_replacement_preserves_evaluation(
                *arg, position, replacement, interp, valuation, 0,
            );
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                position_replacement_preserves_evaluation(
                    *left, position, replacement, interp, valuation, 0,
                );
            } else {
                position_replacement_preserves_evaluation(
                    *right, position, replacement, interp, valuation, 0,
                );
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                position_replacement_preserves_evaluation(
                    left, position, replacement, interp, valuation, 0,
                );
            } else {
                position_replacement_preserves_evaluation(
                    right, position, replacement, interp, valuation, 0,
                );
            }
        },
    }
}

proof fn literal_holds_after_position_replacement<D>(
    literal: Literal,
    slot: nat,
    position: TermPosition,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        literal_at_position(literal, slot, position).is_some(),
        replace_literal_at_position(literal, slot, position, replacement).is_some(),
        match literal_at_position(literal, slot, position) {
            Some(found) => eval(found, interp, valuation) == eval(replacement, interp, valuation),
            None => false,
        },
    ensures match replace_literal_at_position(literal, slot, position, replacement) {
        Some(replaced) => literal_holds(replaced, interp, valuation)
            == literal_holds(literal, interp, valuation),
        None => false,
    }
{
    atom_holds_after_position_replacement(
        literal.atom, slot, position, replacement, interp, valuation,
    );
}

proof fn literal_position_replacement_after_substitution(
    literal: Literal,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
    replacement: Term,
)
    requires literal_at_position(literal, slot, position).is_some(),
        replace_literal_at_position(literal, slot, position, replacement).is_some(),
    ensures replace_literal_at_position(
        substitute_literal(literal, sigma), slot, position,
        apply(replacement, sigma),
    ).is_some(),
        replace_literal_at_position(
            substitute_literal(literal, sigma), slot, position,
            apply(replacement, sigma),
        ) == match replace_literal_at_position(literal, slot, position, replacement) {
            Some(rewritten) => Some(substitute_literal(rewritten, sigma)),
            None => None,
        }
{
    literal_position_substitution_success(literal, sigma, slot, position);
    match literal.atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(p, arg) => {
            assert(slot == 0);
            term_position_substitution_success(*arg, sigma, position, 0);
            replace_at_valid_position_exists(
                apply(*arg, sigma), position, apply(replacement, sigma), 0,
            );
            replacement_commutes_with_substitution_at_position(
                *arg, sigma, position, replacement, 0,
            );
        },
        Atom::Pred2(p, left, right) => {
            if slot == 0 {
                assert(term_at_position(*left, position, 0).is_some());
                term_position_substitution_success(*left, sigma, position, 0);
                replace_at_valid_position_exists(
                    apply(*left, sigma), position, apply(replacement, sigma), 0,
                );
                replacement_commutes_with_substitution_at_position(
                    *left, sigma, position, replacement, 0,
                );
            } else {
                assert(slot == 1);
                assert(term_at_position(*right, position, 0).is_some());
                term_position_substitution_success(*right, sigma, position, 0);
                replace_at_valid_position_exists(
                    apply(*right, sigma), position, apply(replacement, sigma), 0,
                );
                replacement_commutes_with_substitution_at_position(
                    *right, sigma, position, replacement, 0,
                );
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                assert(term_at_position(left, position, 0).is_some());
                term_position_substitution_success(left, sigma, position, 0);
                replace_at_valid_position_exists(
                    apply(left, sigma), position, apply(replacement, sigma), 0,
                );
                replacement_commutes_with_substitution_at_position(
                    left, sigma, position, replacement, 0,
                );
            } else {
                assert(slot == 1);
                assert(term_at_position(right, position, 0).is_some());
                term_position_substitution_success(right, sigma, position, 0);
                replace_at_valid_position_exists(
                    apply(right, sigma), position, apply(replacement, sigma), 0,
                );
                replacement_commutes_with_substitution_at_position(
                    right, sigma, position, replacement, 0,
                );
            }
        },
    }
}

proof fn atom_position_replacement_commutes_with_substitution(
    atom: Atom,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
    replacement: Term,
)
    requires atom_at_position(atom, slot, position).is_some(),
        replace_atom_at_position(atom, slot, position, replacement).is_some(),
    ensures replace_atom_at_position(
        substitute_atom(atom, sigma), slot, position, apply(replacement, sigma),
    ) == match replace_atom_at_position(atom, slot, position, replacement) {
        Some(rewritten) => Some(substitute_atom(rewritten, sigma)),
        None => None,
    }
{
    match atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(p, arg) => {
            assert(slot == 0);
            replacement_commutes_with_substitution_at_position(
                *arg, sigma, position, replacement, 0,
            );
        },
        Atom::Pred2(p, left, right) => {
            if slot == 0 {
                replacement_commutes_with_substitution_at_position(
                    *left, sigma, position, replacement, 0,
                );
            } else {
                assert(slot == 1);
                replacement_commutes_with_substitution_at_position(
                    *right, sigma, position, replacement, 0,
                );
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                replacement_commutes_with_substitution_at_position(
                    left, sigma, position, replacement, 0,
                );
            } else {
                assert(slot == 1);
                replacement_commutes_with_substitution_at_position(
                    right, sigma, position, replacement, 0,
                );
            }
        },
    }
}

proof fn literal_position_replacement_exists(
    literal: Literal,
    slot: nat,
    position: TermPosition,
    replacement: Term,
)
    requires literal_at_position(literal, slot, position).is_some(),
    ensures replace_literal_at_position(literal, slot, position, replacement).is_some()
{
    match literal.atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            assert(slot == 0);
            replace_at_valid_position_exists(*arg, position, replacement, 0);
        },
        Atom::Pred2(_, left, right) => {
            if slot == 0 {
                replace_at_valid_position_exists(*left, position, replacement, 0);
            } else {
                assert(slot == 1);
                replace_at_valid_position_exists(*right, position, replacement, 0);
            }
        },
        Atom::Eq(left, right) => {
            if slot == 0 {
                replace_at_valid_position_exists(left, position, replacement, 0);
            } else {
                assert(slot == 1);
                replace_at_valid_position_exists(right, position, replacement, 0);
            }
        },
    }
}

proof fn literal_position_replacement_commutes_with_substitution(
    literal: Literal,
    sigma: Substitution,
    slot: nat,
    position: TermPosition,
    replacement: Term,
)
    requires literal_at_position(literal, slot, position).is_some(),
        replace_literal_at_position(literal, slot, position, replacement).is_some(),
    ensures replace_literal_at_position(
        substitute_literal(literal, sigma), slot, position, apply(replacement, sigma),
    ) == match replace_literal_at_position(literal, slot, position, replacement) {
        Some(rewritten) => Some(substitute_literal(rewritten, sigma)),
        None => None,
    }
{
    atom_position_replacement_commutes_with_substitution(
        literal.atom, sigma, slot, position, replacement,
    );
}

proof fn target_literal_replacement_commutes_through_freshening_then_unifier(
    literal: Literal,
    target_freshening: Substitution,
    unifier: Substitution,
    slot: nat,
    position: TermPosition,
    replacement: Term,
)
    requires
        literal_at_position(literal, slot, position).is_some(),
        replace_literal_at_position(literal, slot, position, replacement).is_some(),
        replace_literal_at_position(
            substitute_literal(literal, target_freshening), slot, position,
            apply(replacement, target_freshening),
        ).is_some(),
        literal_at_position(
            substitute_literal(literal, target_freshening), slot, position,
        ).is_some(),
    ensures replace_literal_at_position(
        substitute_literal(substitute_literal(literal, target_freshening), unifier),
        slot, position, apply(apply(replacement, target_freshening), unifier),
    ) == match replace_literal_at_position(
        substitute_literal(literal, target_freshening), slot, position,
        apply(replacement, target_freshening),
    ) {
        Some(rewritten) => Some(substitute_literal(rewritten, unifier)),
        None => None,
    }
{
    literal_position_replacement_commutes_with_substitution(
        literal, target_freshening, slot, position, replacement,
    );
    let after_freshening = substitute_literal(literal, target_freshening);
    literal_position_replacement_commutes_with_substitution(
        after_freshening, unifier, slot, position,
        apply(replacement, target_freshening),
    );
}

proof fn literal_holds_after_equal_subterm_replacement<D>(
    literal: Literal,
    needle: Term,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        eval(needle, interp, valuation) == eval(replacement, interp, valuation),
    ensures replace_literal(literal, needle, replacement).1
        ==> literal_holds(replace_literal(literal, needle, replacement).0, interp, valuation)
            == literal_holds(literal, interp, valuation)
{
    atom_holds_after_equal_subterm_replacement(
        literal.atom, needle, replacement, interp, valuation,
    );
}

/// Semantic core of ordinary superposition. The parents have already been
/// standardized apart and instantiated by the same proposed unifier. Their
/// non-selected literals are represented by `source_context` and
/// `target_context`; `target_literal` is the selected target literal. If the
/// positive source equality's left side and the selected target subterm have
/// equal denotation, and the equality holds, replacing that occurrence by the
/// right side preserves the target literal. Therefore the conclusion context
/// is entailed by the two instantiated parents.
proof fn superposition_context_sound<D>(
    source_context: Clause,
    source_equality: Literal,
    target_context: Clause,
    target_literal: Literal,
    target_subterm: Term,
    source_left: Term,
    source_right: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        valuation.values.is_full(),
        source_equality.positive,
        source_equality.atom == Atom::Eq(source_left, source_right),
        clause_holds(source_context, interp, valuation)
            || literal_holds(source_equality, interp, valuation),
        clause_holds(target_context, interp, valuation)
            || literal_holds(target_literal, interp, valuation),
        eval(source_left, interp, valuation) == eval(target_subterm, interp, valuation),
        replace_literal(target_literal, target_subterm, source_right).1,
    ensures
        clause_holds(source_context, interp, valuation)
            || clause_holds(target_context, interp, valuation)
            || literal_holds(
                replace_literal(target_literal, target_subterm, source_right).0,
                interp,
                valuation,
            )
{
    if clause_holds(source_context, interp, valuation) {
    } else if clause_holds(target_context, interp, valuation) {
    } else {
        assert(literal_holds(source_equality, interp, valuation));
        assert(literal_holds(target_literal, interp, valuation));
        assert(atom_holds(source_equality.atom, interp, valuation));
        assert(eval(source_left, interp, valuation) == eval(source_right, interp, valuation));
        assert(eval(target_subterm, interp, valuation) == eval(source_right, interp, valuation));
        literal_holds_after_equal_subterm_replacement(
            target_literal,
            target_subterm,
            source_right,
            interp,
            valuation,
        );
    }
}

/// Substitution preserves atom truth when the valuation is updated
/// simultaneously. Total predicate interpretations are essential here: they
/// guarantee meaning for every substituted argument tuple.
proof fn atom_holds_after_substitution<D>(
    atom: Atom,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        valuation.values.is_full(),
    ensures atom_holds(substitute_atom(atom, sigma), interp, valuation)
        == atom_holds(atom, interp, update_valuation(interp, valuation, sigma))
    decreases atom
{
    match atom {
        Atom::Pred0(_) => {},
        Atom::Pred1(_, arg) => {
            eval_after_substitution(*arg, sigma, interp, valuation);
        },
        Atom::Pred2(_, left, right) => {
            eval_after_substitution(*left, sigma, interp, valuation);
            eval_after_substitution(*right, sigma, interp, valuation);
        },
        Atom::Eq(left, right) => {
            eval_after_substitution(left, sigma, interp, valuation);
            eval_after_substitution(right, sigma, interp, valuation);
        },
    }
}

spec fn substitute_atom(atom: Atom, sigma: Substitution) -> Atom
    decreases atom
{
    match atom {
        Atom::Pred0(p) => Atom::Pred0(p),
        Atom::Pred1(p, arg) => Atom::Pred1(p, Box::new(apply(*arg, sigma))),
        Atom::Pred2(p, left, right) =>
            Atom::Pred2(p, Box::new(apply(*left, sigma)), Box::new(apply(*right, sigma))),
        Atom::Eq(left, right) => Atom::Eq(apply(left, sigma), apply(right, sigma)),
    }
}

spec fn substitute_literal(literal: Literal, sigma: Substitution) -> Literal {
    Literal { positive: literal.positive, atom: substitute_atom(literal.atom, sigma) }
}

spec fn substitute_clause(clause: Clause, sigma: Substitution) -> Clause {
    Clause {
        literals: clause.literals.map(|_i: int, literal: Literal|
            substitute_literal(literal, sigma)),
    }
}

spec fn replace_clause_literal(
    clause: Clause,
    literal_index: int,
    slot: nat,
    position: TermPosition,
    replacement: Term,
) -> Option<Clause> {
    if 0 <= literal_index < clause.literals.len() {
        match replace_literal_at_position(
            clause.literals[literal_index], slot, position, replacement,
        ) {
            Some(literal) => Some(Clause {
                literals: clause.literals.update(literal_index, literal),
            }),
            None => None,
        }
    } else {
        None
    }
}

spec fn literal_holds<D>(literal: Literal, interp: Interpretation<D>, valuation: Valuation<D>) -> bool {
    literal.positive == atom_holds(literal.atom, interp, valuation)
}

spec fn clause_holds<D>(clause: Clause, interp: Interpretation<D>, valuation: Valuation<D>) -> bool {
    exists|i: int| 0 <= i < clause.literals.len()
        && literal_holds(clause.literals[i], interp, valuation)
}

/// Universal closure semantics: a clause is true in an interpretation when
/// it holds for every valuation of its universally quantified variables into
/// the non-empty carrier.
spec fn clause_valid<D>(clause: Clause, interp: Interpretation<D>) -> bool {
    forall|valuation: Valuation<D>|
        valuation_well_formed(interp, valuation)
            ==> clause_holds(clause, interp, valuation)
}

/// A countably infinite model: constant 0 denotes zero; unary symbol 1 is
/// successor on the nonnegative carrier. Out-of-carrier argument tuples have
/// an arbitrary total extension, as required by interpretation_well_formed.
spec fn infinite_successor_interpretation() -> Interpretation<int> {
    Interpretation {
        domain: ISet::new(|value: int| value >= 0),
        functions: IMap::total(|key: (u64, Seq<int>)|
            if key.0 == 1 && key.1.len() == 1 && key.1[0] >= 0 {
                key.1[0] + 1
            } else { 0 }),
        predicates: IMap::total(|_key: (u64, Seq<int>)| false),
    }
}

spec fn successor_of(variable: u64) -> Term {
    Term::App1(1, Box::new(Term::Var(variable)))
}

spec fn successor_injectivity_clause() -> Clause {
    Clause { literals: seq![
        Literal { positive: false, atom: Atom::Eq(successor_of(0), successor_of(1)) },
        Literal { positive: true, atom: Atom::Eq(Term::Var(0), Term::Var(1)) },
    ] }
}

spec fn zero_outside_successor_range_clause() -> Clause {
    Clause { literals: seq![Literal {
        positive: false,
        atom: Atom::Eq(successor_of(0), Term::Const(0)),
    }] }
}

/// This finite clause theory has an infinite model (an injective unary function
/// with an element outside its range). Checking only machine-finite carriers
/// would not establish the intended first-order no-model claim for this theory.
proof fn infinite_semantic_carrier_regression()
    ensures
        interpretation_well_formed(infinite_successor_interpretation()),
        forall|value: int| value >= 0
            ==> infinite_successor_interpretation().domain.contains(value),
        infinite_successor_interpretation().domain.contains(u64::MAX as int + 1),
        clause_valid(successor_injectivity_clause(), infinite_successor_interpretation()),
        clause_valid(zero_outside_successor_range_clause(), infinite_successor_interpretation()),
{
    reveal_with_fuel(eval::<int>, 2);
    let interp = infinite_successor_interpretation();
    assert(interp.domain.contains(0));
    assert(interp.functions.is_full());
    assert(interp.predicates.is_full());
    assert forall|symbol: u64, args: Seq<int>|
        interp.domain.contains(interp.functions[(symbol, args)]) by {
        if symbol == 1 && args.len() == 1 && args[0] >= 0 {
            assert(args[0] + 1 >= 0);
        }
    }
    assert(interpretation_well_formed(interp));
    assert forall|value: int| value >= 0
        implies interp.domain.contains(value) by {}
    assert(interp.domain.contains(u64::MAX as int + 1));

    assert forall|valuation: Valuation<int>| valuation_well_formed(interp, valuation)
        implies clause_holds(successor_injectivity_clause(), interp, valuation) by {
        let x = valuation.values[0];
        let y = valuation.values[1];
        assert(x >= 0 && y >= 0);
        assert(eval(successor_of(0), interp, valuation) == x + 1);
        assert(eval(successor_of(1), interp, valuation) == y + 1);
        let clause = successor_injectivity_clause();
        if x == y {
            assert(literal_holds(clause.literals[1], interp, valuation));
        } else {
            assert(x + 1 != y + 1);
            assert(literal_holds(clause.literals[0], interp, valuation));
        }
    }
    assert forall|valuation: Valuation<int>| valuation_well_formed(interp, valuation)
        implies clause_holds(zero_outside_successor_range_clause(), interp, valuation) by {
        let x = valuation.values[0];
        assert(x >= 0);
        assert(eval(successor_of(0), interp, valuation) == x + 1);
        assert(eval(Term::Const(0), interp, valuation) == 0);
        assert(x + 1 != 0);
        assert(literal_holds(zero_outside_successor_range_clause().literals[0], interp, valuation));
    }
}

/// A nonnumeric carrier deliberately has no Copy/Clone/Ord/Eq bounds.
pub enum OpaqueCarrier {
    Left,
    Right,
}

spec fn opaque_interpretation() -> Interpretation<OpaqueCarrier> {
    Interpretation {
        domain: ISet::full(),
        functions: IMap::total(|key: (u64, Seq<OpaqueCarrier>)|
            if key.0 == 1 { OpaqueCarrier::Right } else { OpaqueCarrier::Left }),
        predicates: IMap::total(|_key: (u64, Seq<OpaqueCarrier>)| false),
    }
}

spec fn powerset_interpretation() -> Interpretation<ISet<int>> {
    Interpretation {
        domain: ISet::full(),
        functions: IMap::total(|key: (u64, Seq<ISet<int>>)|
            if key.0 == 1 { ISet::full() } else { ISet::empty() }),
        predicates: IMap::total(|_key: (u64, Seq<ISet<int>>)| false),
    }
}

/// Exercise evaluation/substitution with constructor-valued denotations, not
/// integers or runtime term IDs, and reject the empty semantic domain.
proof fn opaque_carrier_semantics_regression()
    ensures interpretation_well_formed(opaque_interpretation()),
        eval(Term::Const(0), opaque_interpretation(), Valuation {
            values: IMap::total(|_variable: u64| OpaqueCarrier::Left),
        }) == OpaqueCarrier::Left,
        eval(Term::Const(1), opaque_interpretation(), Valuation {
            values: IMap::total(|_variable: u64| OpaqueCarrier::Left),
        }) == OpaqueCarrier::Right,
{
    let interp = opaque_interpretation();
    assert(interp.domain.contains(OpaqueCarrier::Left));
    assert(interpretation_well_formed(interp));
    let valuation = Valuation { values: IMap::total(|_variable: u64| OpaqueCarrier::Left) };
    assert(valuation_well_formed(interp, valuation));
    let substitution = Substitution { bindings: seq![(0u64, Term::Const(1))] };
    eval_after_substitution(Term::Var(0), substitution, interp, valuation);
    assert(eval(apply(Term::Var(0), substitution), interp, valuation) == OpaqueCarrier::Right);
    assert(eval(Term::Var(0), interp, update_valuation(interp, valuation, substitution))
        == OpaqueCarrier::Right);
    let empty = Interpretation { domain: ISet::<OpaqueCarrier>::empty(), ..interp };
    assert(!interpretation_well_formed(empty));
}

/// A semantic carrier may itself contain every integer set. This requires no
/// numeric coding or countable-model transport, and no cardinal-arithmetic
/// theorem is assumed by the generic checker.
proof fn powerset_carrier_semantics_regression()
    ensures interpretation_well_formed(powerset_interpretation()),
        forall|set: ISet<int>| powerset_interpretation().domain.contains(set),
{
    let interp = powerset_interpretation();
    assert(interp.domain.contains(ISet::<int>::empty()));
    assert(interpretation_well_formed(interp));
    let valuation = Valuation { values: IMap::total(|_variable: u64| ISet::<int>::empty()) };
    assert(valuation_well_formed(interp, valuation));
    let substitution = Substitution { bindings: seq![(0u64, Term::Const(1))] };
    eval_after_substitution(Term::Var(0), substitution, interp, valuation);
    assert(eval(apply(Term::Var(0), substitution), interp, valuation) == ISet::<int>::full());
    assert forall|set: ISet<int>| interp.domain.contains(set) by {}
}

proof fn literal_holds_after_substitution<D>(
    literal: Literal,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        valuation.values.is_full(),
    ensures literal_holds(substitute_literal(literal, sigma), interp, valuation)
        == literal_holds(literal, interp, update_valuation(interp, valuation, sigma))
{
    atom_holds_after_substitution(literal.atom, sigma, interp, valuation);
}

proof fn clause_holds_after_substitution<D>(
    clause: Clause,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interp.functions.is_full(),
        interp.predicates.is_full(),
        valuation.values.is_full(),
    ensures clause_holds(substitute_clause(clause, sigma), interp, valuation)
        == clause_holds(clause, interp, update_valuation(interp, valuation, sigma))
{
    assert forall|i: int| 0 <= i < clause.literals.len()
        implies literal_holds(substitute_clause(clause, sigma).literals[i], interp, valuation)
            == literal_holds(clause.literals[i], interp,
                update_valuation(interp, valuation, sigma)) by {
        assert(substitute_clause(clause, sigma).literals[i]
            == substitute_literal(clause.literals[i], sigma));
        literal_holds_after_substitution(clause.literals[i], sigma, interp, valuation);
    }
}

/// Every simultaneous substitution instance of a universally closed clause
/// is entailed by that clause. This is the semantic fact that permits a
/// unifier to instantiate variables from either standardized-apart parent.
proof fn universal_clause_substitution_instance<D>(
    clause: Clause,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
        valuation_well_formed(interp, valuation),
    ensures clause_holds(substitute_clause(clause, sigma), interp, valuation)
{
    updated_valuation_well_formed(interp, valuation, sigma);
    assert(clause_holds(clause, interp, update_valuation(interp, valuation, sigma)));
    clause_holds_after_substitution(clause, sigma, interp, valuation);
}

spec fn append_literal(clause: Clause, literal: Literal) -> Clause {
    Clause { literals: clause.literals.push(literal) }
}

spec fn clause_concat(left: Clause, right: Clause) -> Clause {
    Clause { literals: left.literals + right.literals }
}

spec fn singleton_clause(literal: Literal) -> Clause {
    Clause { literals: seq![literal] }
}

spec fn delete_literal(clause: Clause, pivot: int) -> Clause {
    Clause { literals: clause.literals.subrange(0, pivot)
        + clause.literals.subrange(pivot + 1, clause.literals.len() as int) }
}

spec fn resolution_conclusion(left: Clause, right: Clause,
    left_pivot: int, right_pivot: int) -> Clause {
    clause_concat(delete_literal(left, left_pivot), delete_literal(right, right_pivot))
}

proof fn nullary_predicate_resolution_sound<D>(
    left: Clause, right: Clause, left_pivot: int, right_pivot: int,
    interp: Interpretation<D>, valuation: Valuation<D>,
)
    requires
        interpretation_well_formed(interp),
        valuation_well_formed(interp, valuation),
        clause_holds(left, interp, valuation),
        clause_holds(right, interp, valuation),
        0 <= left_pivot < left.literals.len(),
        0 <= right_pivot < right.literals.len(),
        match left.literals[left_pivot].atom {
            Atom::Pred0(p) => left.literals[left_pivot].positive
                && right.literals[right_pivot] == Literal {
                    positive: false, atom: Atom::Pred0(p),
                },
            _ => false,
        },
    ensures clause_holds(resolution_conclusion(left, right,
        left_pivot, right_pivot), interp, valuation)
{
    let left_true = choose|i: int| 0 <= i < left.literals.len()
        && literal_holds(left.literals[i], interp, valuation);
    let right_true = choose|i: int| 0 <= i < right.literals.len()
        && literal_holds(right.literals[i], interp, valuation);
    if left_true != left_pivot {
        let mapped = if left_true < left_pivot { left_true } else { left_true - 1 };
        assert(0 <= mapped < delete_literal(left, left_pivot).literals.len());
        assert(delete_literal(left, left_pivot).literals[mapped] == left.literals[left_true]);
        assert(clause_holds(delete_literal(left, left_pivot), interp, valuation));
    } else {
        assert(right_true != right_pivot);
        let mapped = if right_true < right_pivot { right_true } else { right_true - 1 };
        assert(0 <= mapped < delete_literal(right, right_pivot).literals.len());
        assert(delete_literal(right, right_pivot).literals[mapped] == right.literals[right_true]);
        assert(clause_holds(delete_literal(right, right_pivot), interp, valuation));
    }
    clause_holds_concat(delete_literal(left, left_pivot),
        delete_literal(right, right_pivot), interp, valuation);
}

/// Exact syntactic pivots need no unification: both parents hold under the
/// same valuation, so complementary occurrences of the same atom cannot both
/// be their only true literal. This includes equality atoms and variables.
proof fn exact_atom_resolution_sound<D>(
    left: Clause, right: Clause, left_pivot: int, right_pivot: int,
    interp: Interpretation<D>, valuation: Valuation<D>,
)
    requires
        clause_holds(left, interp, valuation), clause_holds(right, interp, valuation),
        0 <= left_pivot < left.literals.len(), 0 <= right_pivot < right.literals.len(),
        left.literals[left_pivot].positive, !right.literals[right_pivot].positive,
        left.literals[left_pivot].atom == right.literals[right_pivot].atom,
    ensures clause_holds(resolution_conclusion(left, right, left_pivot, right_pivot),
        interp, valuation)
{
    let li = choose|i: int| 0 <= i < left.literals.len()
        && literal_holds(left.literals[i], interp, valuation);
    let ri = choose|i: int| 0 <= i < right.literals.len()
        && literal_holds(right.literals[i], interp, valuation);
    if li != left_pivot {
        let j = if li < left_pivot { li } else { li - 1 };
        assert(delete_literal(left, left_pivot).literals[j] == left.literals[li]);
        assert(clause_holds(delete_literal(left, left_pivot), interp, valuation));
    } else {
        assert(ri != right_pivot);
        let j = if ri < right_pivot { ri } else { ri - 1 };
        assert(delete_literal(right, right_pivot).literals[j] == right.literals[ri]);
        assert(clause_holds(delete_literal(right, right_pivot), interp, valuation));
    }
    clause_holds_concat(delete_literal(left, left_pivot), delete_literal(right, right_pivot),
        interp, valuation);
}

/// Soundness theorem for exact resolution with symmetric equality pivots:
/// if positive left pivot has equality s = t and negative right pivot has
/// equality u != v where s == v and t == u, the concatenated resolvent is sound.
proof fn exact_resolution_symmetric_sound<D>(
    left: Clause, right: Clause, left_pivot: int, right_pivot: int,
    interp: Interpretation<D>, valuation: Valuation<D>,
)
    requires
        clause_holds(left, interp, valuation), clause_holds(right, interp, valuation),
        0 <= left_pivot < left.literals.len(), 0 <= right_pivot < right.literals.len(),
        left.literals[left_pivot].positive, !right.literals[right_pivot].positive,
        match (left.literals[left_pivot].atom, right.literals[right_pivot].atom) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => (s == v && t == u),
            _ => false,
        },
    ensures clause_holds(resolution_conclusion(left, right, left_pivot, right_pivot),
        interp, valuation),
{
    let li = choose|i: int| 0 <= i < left.literals.len()
        && literal_holds(left.literals[i], interp, valuation);
    let ri = choose|i: int| 0 <= i < right.literals.len()
        && literal_holds(right.literals[i], interp, valuation);
    if li != left_pivot {
        let j = if li < left_pivot { li } else { li - 1 };
        assert(delete_literal(left, left_pivot).literals[j] == left.literals[li]);
        assert(clause_holds(delete_literal(left, left_pivot), interp, valuation));
    } else {
        match (left.literals[left_pivot].atom, right.literals[right_pivot].atom) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => {
                assert(eval(s, interp, valuation) == eval(t, interp, valuation));
                assert(eval(u, interp, valuation) == eval(v, interp, valuation));
                assert(atom_holds(right.literals[right_pivot].atom, interp, valuation));
                assert(!literal_holds(right.literals[right_pivot], interp, valuation));
            },
            _ => {},
        }
        assert(ri != right_pivot);
        let j = if ri < right_pivot { ri } else { ri - 1 };
        assert(delete_literal(right, right_pivot).literals[j] == right.literals[ri]);
        assert(clause_holds(delete_literal(right, right_pivot), interp, valuation));
    }
    clause_holds_concat(delete_literal(left, left_pivot), delete_literal(right, right_pivot),
        interp, valuation);
}

proof fn clause_holds_concat<D>(left: Clause, right: Clause, interp: Interpretation<D>,
    valuation: Valuation<D>)
    ensures clause_holds(clause_concat(left, right), interp, valuation)
        == (clause_holds(left, interp, valuation) || clause_holds(right, interp, valuation))
{
    let combined = clause_concat(left, right);
    if clause_holds(combined, interp, valuation) {
        let i = choose|i: int| 0 <= i < combined.literals.len()
            && literal_holds(combined.literals[i], interp, valuation);
        if i < left.literals.len() {
            assert(combined.literals[i] == left.literals[i]);
            assert(clause_holds(left, interp, valuation));
        } else {
            let j = i - left.literals.len();
            assert(0 <= j < right.literals.len());
            assert(combined.literals[i] == right.literals[j]);
            assert(clause_holds(right, interp, valuation));
        }
    } else {
        if clause_holds(left, interp, valuation) {
            let i = choose|i: int| 0 <= i < left.literals.len()
                && literal_holds(left.literals[i], interp, valuation);
            assert(combined.literals[i] == left.literals[i]);
            assert(clause_holds(combined, interp, valuation));
        } else if clause_holds(right, interp, valuation) {
            let j = choose|j: int| 0 <= j < right.literals.len()
                && literal_holds(right.literals[j], interp, valuation);
            let i = left.literals.len() + j;
            assert(combined.literals[i] == right.literals[j]);
            assert(clause_holds(combined, interp, valuation));
        }
    }
}

proof fn clause_holds_singleton<D>(literal: Literal, interp: Interpretation<D>, valuation: Valuation<D>)
    ensures clause_holds(singleton_clause(literal), interp, valuation)
        == literal_holds(literal, interp, valuation)
{
    if clause_holds(singleton_clause(literal), interp, valuation) {
        let i = choose|i: int| 0 <= i < 1 && literal_holds(
            singleton_clause(literal).literals[i], interp, valuation);
        assert(i == 0);
        assert(singleton_clause(literal).literals[0] == literal);
    } else if literal_holds(literal, interp, valuation) {
        assert(singleton_clause(literal).literals[0] == literal);
        assert(clause_holds(singleton_clause(literal), interp, valuation));
    }
}

/// If the selected source equality and target literal are the final entries
/// of their standardized, unifier-instantiated parents, the checker resolvent
/// is the concatenation of the non-equality source context and the rewritten
/// target parent. This converts the semantic disjunction theorem into ordinary
/// clause validity for the emitted binary resolvent.
proof fn standardized_superposition_resolvent_valid<D>(
    source_context: Clause,
    source_equality: Literal,
    target_context: Clause,
    target_literal: Literal,
    source_left: Term,
    source_right: Term,
    target_subterm: Term,
    target_slot: nat,
    target_position: TermPosition,
    source_freshening: Substitution,
    target_freshening: Substitution,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(append_literal(source_context, source_equality), interp),
        clause_valid(append_literal(target_context, target_literal), interp),
        source_equality.positive,
        source_equality.atom == Atom::Eq(source_left, source_right),
        apply(apply(source_left, source_freshening), unifier)
            == apply(apply(target_subterm, target_freshening), unifier),
        literal_at_position(
            substitute_literal(substitute_literal(target_literal, target_freshening), unifier),
            target_slot,
            target_position,
        ) == Some(apply(apply(target_subterm, target_freshening), unifier)),
        replace_literal_at_position(
            substitute_literal(substitute_literal(target_literal, target_freshening), unifier),
            target_slot,
            target_position,
            apply(apply(source_right, source_freshening), unifier),
        ).is_some(),
    ensures clause_valid(clause_concat(
        clause_concat(
            substitute_clause(substitute_clause(source_context, source_freshening), unifier),
            substitute_clause(substitute_clause(target_context, target_freshening), unifier),
        ),
        singleton_clause(match replace_literal_at_position(
            substitute_literal(substitute_literal(target_literal, target_freshening), unifier),
            target_slot,
            target_position,
            apply(apply(source_right, source_freshening), unifier),
        ) {
            Some(rewritten) => rewritten,
            None => target_literal,
        }),
    ), interp)
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(clause_concat(
            clause_concat(
                substitute_clause(substitute_clause(source_context, source_freshening), unifier),
                substitute_clause(substitute_clause(target_context, target_freshening), unifier),
            ),
            singleton_clause(match replace_literal_at_position(
                substitute_literal(substitute_literal(target_literal, target_freshening), unifier),
                target_slot,
                target_position,
                apply(apply(source_right, source_freshening), unifier),
            ) {
                Some(rewritten) => rewritten,
                None => target_literal,
            }),
        ), interp, valuation) by {
        standardized_superposition_sound(
            source_context,
            source_equality,
            target_context,
            target_literal,
            source_left,
            source_right,
            target_subterm,
            target_slot,
            target_position,
            source_freshening,
            target_freshening,
            unifier,
            interp,
            valuation,
        );
        let rewritten_literal = match replace_literal_at_position(
            substitute_literal(substitute_literal(target_literal, target_freshening), unifier),
            target_slot,
            target_position,
            apply(apply(source_right, source_freshening), unifier),
        ) {
            Some(rewritten) => rewritten,
            None => target_literal,
        };
        clause_holds_singleton(rewritten_literal, interp, valuation);
        clause_holds_concat(
            substitute_clause(substitute_clause(source_context, source_freshening), unifier),
            substitute_clause(substitute_clause(target_context, target_freshening), unifier),
            interp,
            valuation,
        );
        clause_holds_concat(
            clause_concat(
                substitute_clause(substitute_clause(source_context, source_freshening), unifier),
                substitute_clause(substitute_clause(target_context, target_freshening), unifier),
            ),
            singleton_clause(rewritten_literal),
            interp,
            valuation,
        );
    }
}

proof fn clause_valid_from_context_concatenation<D>(
    left: Clause,
    right: Clause,
    interp: Interpretation<D>,
)
    requires interpretation_well_formed(interp),
        clause_valid(clause_concat(left, right), interp),
    ensures forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        ==> clause_holds(left, interp, valuation) || clause_holds(right, interp, valuation)
{
    assert forall|valuation: Valuation<D>|
        valuation_well_formed(interp, valuation)
        implies clause_holds(left, interp, valuation)
            || clause_holds(right, interp, valuation) by {
        assert(clause_holds(clause_concat(left, right), interp, valuation)) by {
            assert(clause_valid(clause_concat(left, right), interp));
        }
        clause_holds_concat(left, right, interp, valuation);
    }
}

proof fn clause_validity_is_stable_under_literal_permutation<D>(
    original: Clause,
    reordered: Clause,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        original.literals.len() == reordered.literals.len(),
        forall|i: int| 0 <= i < original.literals.len()
            && #[trigger] original.literals[i] == original.literals[i]
            ==> exists|j: int| 0 <= j < reordered.literals.len()
                && original.literals[i] == reordered.literals[j],
        forall|j: int| 0 <= j < reordered.literals.len()
            && #[trigger] reordered.literals[j] == reordered.literals[j]
            ==> exists|i: int| 0 <= i < original.literals.len()
                && reordered.literals[j] == original.literals[i],
        forall|i: int, j: int| 0 <= i < original.literals.len()
            && 0 <= j < reordered.literals.len()
            && original.literals[i] == reordered.literals[j]
            ==> i == j,
        forall|j: int, i: int| 0 <= j < reordered.literals.len()
            && 0 <= i < original.literals.len()
            && reordered.literals[j] == original.literals[i]
            ==> j == i,
    ensures clause_valid(original, interp) == clause_valid(reordered, interp)
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(original, interp, valuation)
            == clause_holds(reordered, interp, valuation) by {
        if clause_holds(original, interp, valuation) {
            let index = choose|i: int| 0 <= i < original.literals.len()
                && literal_holds(original.literals[i], interp, valuation);
            let corresponding = choose|j: int| 0 <= j < reordered.literals.len()
                && original.literals[index] == reordered.literals[j];
            assert(literal_holds(reordered.literals[corresponding], interp, valuation));
        } else if clause_holds(reordered, interp, valuation) {
            let index = choose|j: int| 0 <= j < reordered.literals.len()
                && literal_holds(reordered.literals[j], interp, valuation);
            let corresponding = choose|i: int| 0 <= i < original.literals.len()
                && reordered.literals[index] == original.literals[i];
            assert(literal_holds(original.literals[corresponding], interp, valuation));
        }
    }
}

proof fn clause_validity_is_stable_under_certified_literal_permutation<D>(
    original: Clause,
    reordered: Clause,
    order: Seq<usize>,
    inverse: Seq<usize>,
    interp: Interpretation<D>,
)
    requires
        original.literals.len() == reordered.literals.len(),
        order.len() == reordered.literals.len(),
        inverse.len() == original.literals.len(),
        forall|i: int| 0 <= i < order.len()
            ==> #[trigger] literal_permutation_forward_at(original, reordered, order, i),
        forall|i: int| 0 <= i < inverse.len()
            ==> #[trigger] literal_permutation_inverse_at(order, inverse, i),
    ensures clause_valid(original, interp) == clause_valid(reordered, interp)
{
    assert forall|valuation: Valuation<D>|
        valuation_well_formed(interp, valuation)
        implies clause_holds(original, interp, valuation)
            == clause_holds(reordered, interp, valuation) by {
        if clause_holds(original, interp, valuation) {
            let original_index = choose|i: int|
                0 <= i < original.literals.len()
                    && literal_holds(original.literals[i], interp, valuation);
            assert(inverse.len() == original.literals.len());
            assert(0 <= original_index);
            assert(original_index < inverse.len());
            assert(literal_permutation_inverse_at(order, inverse, original_index));
            reveal(literal_permutation_inverse_at);
            let reordered_index = inverse[original_index] as int;
            assert(0 <= reordered_index < order.len());
            assert((order[reordered_index] as int) == original_index);
            assert(literal_permutation_forward_at(
                original, reordered, order, reordered_index,
            ));
            reveal(literal_permutation_forward_at);
            assert(reordered.literals[reordered_index]
                == original.literals[original_index]);
            assert(literal_holds(
                reordered.literals[reordered_index], interp, valuation,
            ));
        } else if clause_holds(reordered, interp, valuation) {
            let reordered_index = choose|j: int|
                0 <= j < reordered.literals.len()
                    && literal_holds(reordered.literals[j], interp, valuation);
            assert(literal_permutation_forward_at(
                original, reordered, order, reordered_index,
            ));
            reveal(literal_permutation_forward_at);
            let original_index = order[reordered_index] as int;
            assert(0 <= original_index < original.literals.len());
            assert(reordered.literals[reordered_index]
                == original.literals[original_index]);
            assert(literal_holds(
                original.literals[original_index], interp, valuation,
            ));
        }
    }
    assert(clause_valid(original, interp) == clause_valid(reordered, interp));
}

proof fn accepted_exec_clause_permutation_preserves_validity<D>(
    original: ExecClause,
    reordered: ExecClause,
    order: Seq<usize>,
    inverse: Seq<usize>,
    interp: Interpretation<D>,
)
    requires
        view_clause(original).literals.len() == view_clause(reordered).literals.len(),
        order.len() == view_clause(reordered).literals.len(),
        inverse.len() == view_clause(original).literals.len(),
        forall|i: int| 0 <= i < order.len()
            ==> #[trigger] literal_permutation_forward_at(
                view_clause(original), view_clause(reordered), order, i,
            ),
        forall|i: int| 0 <= i < inverse.len()
            ==> #[trigger] literal_permutation_inverse_at(order, inverse, i),
    ensures clause_valid(view_clause(original), interp)
        == clause_valid(view_clause(reordered), interp)
{
    clause_validity_is_stable_under_certified_literal_permutation(
        view_clause(original), view_clause(reordered), order, inverse, interp,
    );
}

/// A bijective variable renaming followed by a certified literal permutation
/// preserves universal clause validity. This composes the two equivalences
/// needed by alpha-normalized clause comparison; it does not implement a
/// runtime alpha-renaming discovery procedure.
proof fn alpha_and_literal_permutation_preserve_clause_validity<D>(
    original: Clause,
    reordered: Clause,
    renaming: Substitution,
    inverse_renaming: Substitution,
    order: Seq<usize>,
    inverse_order: Seq<usize>,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        inverse_renamings(renaming, inverse_renaming),
        substitute_clause(original, renaming).literals.len() == reordered.literals.len(),
        order.len() == reordered.literals.len(),
        inverse_order.len() == substitute_clause(original, renaming).literals.len(),
        forall|i: int| 0 <= i < order.len()
            ==> #[trigger] literal_permutation_forward_at(
                substitute_clause(original, renaming), reordered, order, i,
            ),
        forall|i: int| 0 <= i < inverse_order.len()
            ==> #[trigger] literal_permutation_inverse_at(order, inverse_order, i),
    ensures clause_valid(reordered, interp) == clause_valid(original, interp)
{
    standardization_apart_preserves_clause_validity(
        original, renaming, inverse_renaming, interp,
    );
    clause_validity_is_stable_under_certified_literal_permutation(
        substitute_clause(original, renaming), reordered, order, inverse_order, interp,
    );
    assert(clause_valid(reordered, interp) == clause_valid(original, interp));
}

/// A variable transposition is encoded as a simultaneous substitution. Unlike
/// a general finite substitution, every such step is bijective by
/// construction, and a sequence of transpositions can represent any finite
/// variable permutation.
spec fn variable_swap_substitution(left: u64, right: u64) -> Substitution {
    if left == right {
        Substitution { bindings: seq![(left, Term::Var(left))] }
    } else {
        Substitution { bindings: seq![
            (left, Term::Var(right)),
            (right, Term::Var(left)),
        ] }
    }
}

/// Apply the first `count` transpositions from left to right. The recursive
/// definition applies the last transposition to the result of its prefix.
spec fn apply_variable_swap_sequence(
    clause: Clause,
    swaps: Seq<(u64, u64)>,
    count: nat,
) -> Clause
    recommends count <= swaps.len()
    decreases count
{
    if count == 0 {
        clause
    } else {
        substitute_clause(
            apply_variable_swap_sequence(clause, swaps, (count - 1) as nat),
            variable_swap_substitution(
                swaps[(count - 1) as int].0,
                swaps[(count - 1) as int].1,
            ),
        )
    }
}

proof fn variable_swap_lookup(left: u64, right: u64, variable: u64)
    ensures lookup(variable_swap_substitution(left, right), variable)
        == if left == right {
            if variable == left { Some(Term::Var(left)) } else { None }
        } else if variable == left {
            Some(Term::Var(right))
        } else if variable == right {
            Some(Term::Var(left))
        } else {
            None
        }
{
    reveal(variable_swap_substitution);
    reveal(lookup);
    reveal_with_fuel(lookup_rec, 3);
}

proof fn variable_swap_is_self_inverse(left: u64, right: u64)
    ensures inverse_renamings(
        variable_swap_substitution(left, right),
        variable_swap_substitution(left, right),
    )
{
    assert forall|variable: u64|
        apply(
            apply(Term::Var(variable), variable_swap_substitution(left, right)),
            variable_swap_substitution(left, right),
        ) == Term::Var(variable) by {
        variable_swap_lookup(left, right, variable);
        if left == right {
            assert(apply(
                Term::Var(variable), variable_swap_substitution(left, right),
            ) == Term::Var(variable)) by { reveal(apply); }
        } else if variable == left {
            variable_swap_lookup(left, right, right);
            assert(apply(
                Term::Var(left), variable_swap_substitution(left, right),
            ) == Term::Var(right)) by { reveal(apply); }
            assert(apply(
                Term::Var(right), variable_swap_substitution(left, right),
            ) == Term::Var(left)) by { reveal(apply); }
        } else if variable == right {
            variable_swap_lookup(left, right, left);
            assert(apply(
                Term::Var(right), variable_swap_substitution(left, right),
            ) == Term::Var(left)) by { reveal(apply); }
            assert(apply(
                Term::Var(left), variable_swap_substitution(left, right),
            ) == Term::Var(right)) by { reveal(apply); }
        } else {
            assert(apply(
                Term::Var(variable), variable_swap_substitution(left, right),
            ) == Term::Var(variable)) by { reveal(apply); }
        }
    }
}

proof fn variable_swap_sequence_preserves_clause_validity<D>(
    clause: Clause,
    swaps: Seq<(u64, u64)>,
    count: nat,
    interp: Interpretation<D>,
)
    requires interpretation_well_formed(interp), count <= swaps.len()
    ensures clause_valid(apply_variable_swap_sequence(clause, swaps, count), interp)
        == clause_valid(clause, interp)
    decreases count
{
    if count > 0 {
        let previous = apply_variable_swap_sequence(clause, swaps, (count - 1) as nat);
        let left = swaps[(count - 1) as int].0;
        let right = swaps[(count - 1) as int].1;
        variable_swap_sequence_preserves_clause_validity(
            clause, swaps, (count - 1) as nat, interp,
        );
        variable_swap_is_self_inverse(left, right);
        standardization_apart_preserves_clause_validity(
            previous,
            variable_swap_substitution(left, right),
            variable_swap_substitution(left, right),
            interp,
        );
    }
}

/// Bijections assembled from transpositions, followed by a witnessed literal
/// permutation, preserve universal clause validity. This is the semantic rule
/// used by the executable alpha/permutation DAG node below.
proof fn alpha_swap_and_literal_permutation_preserve_clause_validity<D>(
    original: Clause,
    reordered: Clause,
    swaps: Seq<(u64, u64)>,
    order: Seq<usize>,
    inverse_order: Seq<usize>,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        apply_variable_swap_sequence(original, swaps, swaps.len()).literals.len()
            == reordered.literals.len(),
        order.len() == apply_variable_swap_sequence(original, swaps, swaps.len()).literals.len(),
        inverse_order.len()
            == apply_variable_swap_sequence(original, swaps, swaps.len()).literals.len(),
        forall|i: int| 0 <= i < order.len()
            ==> #[trigger] literal_permutation_forward_at(
                apply_variable_swap_sequence(original, swaps, swaps.len()),
                reordered,
                order,
                i,
            ),
        forall|i: int| 0 <= i < inverse_order.len()
            ==> #[trigger] literal_permutation_inverse_at(order, inverse_order, i),
    ensures clause_valid(reordered, interp) == clause_valid(original, interp)
{
    variable_swap_sequence_preserves_clause_validity(
        original, swaps, swaps.len(), interp,
    );
    clause_validity_is_stable_under_certified_literal_permutation(
        apply_variable_swap_sequence(original, swaps, swaps.len()),
        reordered,
        order,
        inverse_order,
        interp,
    );
    assert(clause_valid(reordered, interp) == clause_valid(original, interp));
}

proof fn permutation_reindexed_sequence(
    source: Clause,
    source_equality_index: int,
    target: Clause,
    target_literal_index: int,
    rewritten: Literal,
)
    requires
        0 <= source_equality_index < source.literals.len(),
        0 <= target_literal_index < target.literals.len(),
    ensures clause_equal(
        Clause { literals:
            source.literals.subrange(0, source_equality_index)
                + source.literals.subrange(source_equality_index + 1,
                    source.literals.len() as int)
                + target.literals.update(target_literal_index, rewritten) },
        Clause { literals:
            source.literals.subrange(0, source_equality_index)
                + source.literals.subrange(source_equality_index + 1,
                    source.literals.len() as int)
                + target.literals.subrange(0, target_literal_index)
                + seq![rewritten]
                + target.literals.subrange(target_literal_index + 1,
                    target.literals.len() as int) },
    )
{
    assert(clause_equal(
        Clause { literals: source.literals.subrange(0, source_equality_index)
            + source.literals.subrange(source_equality_index + 1,
                source.literals.len() as int)
            + target.literals.update(target_literal_index, rewritten) },
        Clause { literals: source.literals.subrange(0, source_equality_index)
            + source.literals.subrange(source_equality_index + 1,
                source.literals.len() as int)
            + target.literals.subrange(0, target_literal_index)
            + seq![rewritten]
            + target.literals.subrange(target_literal_index + 1,
                target.literals.len() as int) },
    ));
}

proof fn superposition_rewrite_is_locally_entailed<D>(
    source_equality: Literal,
    target_literal: Literal,
    source_left: Term,
    source_right: Term,
    target_subterm: Term,
    slot: nat,
    position: TermPosition,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(singleton_clause(source_equality), interp),
        clause_valid(singleton_clause(target_literal), interp),
        source_equality.positive,
        source_equality.atom == Atom::Eq(source_left, source_right),
        source_left == target_subterm,
        literal_at_position(target_literal, slot, position) == Some(target_subterm),
        replace_literal_at_position(target_literal, slot, position, source_right).is_some(),
    ensures clause_valid(singleton_clause(match replace_literal_at_position(
        target_literal, slot, position, source_right,
    ) {
        Some(rewritten) => rewritten,
        None => target_literal,
    }), interp)
{
    let rewritten = match replace_literal_at_position(target_literal, slot, position, source_right) {
        Some(rewritten) => rewritten,
        None => target_literal,
    };
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies literal_holds(rewritten, interp, valuation) by {
        assert(clause_holds(singleton_clause(source_equality), interp, valuation));
        assert(clause_holds(singleton_clause(target_literal), interp, valuation));
        assert(literal_holds(source_equality, interp, valuation));
        assert(literal_holds(target_literal, interp, valuation));
        assert(atom_holds(source_equality.atom, interp, valuation));
        assert(eval(source_left, interp, valuation) == eval(source_right, interp, valuation));
        assert(eval(target_subterm, interp, valuation) == eval(source_left, interp, valuation));
        literal_holds_after_position_replacement(
            target_literal, slot, position, source_right, interp, valuation,
        );
        assert(replace_literal_at_position(target_literal, slot, position, source_right)
            == Some(rewritten));
        assert(literal_holds(rewritten, interp, valuation)
            == literal_holds(target_literal, interp, valuation));
    }
    assert(clause_valid(singleton_clause(rewritten), interp)) by {
        assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
            implies clause_holds(singleton_clause(rewritten), interp, valuation) by {
            clause_holds_singleton(rewritten, interp, valuation);
            assert(literal_holds(rewritten, interp, valuation));
        }
    }
}

proof fn clause_holds_after_appending_literal<D>(
    clause: Clause,
    literal: Literal,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    ensures clause_holds(append_literal(clause, literal), interp, valuation)
        == (clause_holds(clause, interp, valuation)
            || literal_holds(literal, interp, valuation))
{
    let extended = append_literal(clause, literal);
    if clause_holds(extended, interp, valuation) {
        let index = choose|i: int| 0 <= i < extended.literals.len()
            && literal_holds(extended.literals[i], interp, valuation);
        assert(extended.literals.len() == clause.literals.len() + 1);
        if index < clause.literals.len() {
            assert(clause.literals[index] == extended.literals[index]);
            assert(clause_holds(clause, interp, valuation));
        } else {
            assert(index == clause.literals.len());
            assert(extended.literals[index] == literal);
            assert(literal_holds(literal, interp, valuation));
        }
    } else {
        if clause_holds(clause, interp, valuation) {
            let index = choose|i: int| 0 <= i < clause.literals.len()
                && literal_holds(clause.literals[i], interp, valuation);
            assert(index < extended.literals.len());
            assert(extended.literals[index] == clause.literals[index]);
            assert(clause_holds(extended, interp, valuation));
        } else if literal_holds(literal, interp, valuation) {
            assert(extended.literals[clause.literals.len() as int] == literal);
            assert(0 <= clause.literals.len() < extended.literals.len());
            assert(clause_holds(extended, interp, valuation));
        }
    }
}

spec fn superposition_resolvent_holds<D>(
    source_context: Clause,
    target_context: Clause,
    rewritten_target: Literal,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
) -> bool {
    clause_holds(source_context, interp, valuation)
        || clause_holds(target_context, interp, valuation)
        || literal_holds(rewritten_target, interp, valuation)
}

/// Clause-level semantic superposition theorem for an explicitly supplied
/// simultaneous unifier. The source and target clauses consist of arbitrary
/// context clauses plus the selected source equality / target literal. Both
/// whole parents are instantiated with the same substitution. The syntactic
/// unifier equation ensures the oriented source side and selected target
/// subterm have the same denotation under every valuation. The result is the
/// standard resolvent shape: both parent contexts plus the rewritten target
/// literal.
proof fn universally_closed_superposition_sound<D>(
    source_context: Clause,
    source_equality: Literal,
    target_context: Clause,
    target_literal: Literal,
    source_left: Term,
    source_right: Term,
    target_subterm: Term,
    target_slot: nat,
    target_position: TermPosition,
    sigma: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interpretation_well_formed(interp),
        valuation_well_formed(interp, valuation),
        clause_valid(append_literal(source_context, source_equality), interp),
        clause_valid(append_literal(target_context, target_literal), interp),
        source_equality.positive,
        source_equality.atom == Atom::Eq(source_left, source_right),
        apply(source_left, sigma) == apply(target_subterm, sigma),
        literal_at_position(
            substitute_literal(target_literal, sigma), target_slot, target_position,
        ) == Some(apply(target_subterm, sigma)),
        replace_literal_at_position(
            substitute_literal(target_literal, sigma),
            target_slot,
            target_position,
            apply(source_right, sigma),
        ).is_some(),
    ensures superposition_resolvent_holds(
        substitute_clause(source_context, sigma),
        substitute_clause(target_context, sigma),
        match replace_literal_at_position(
            substitute_literal(target_literal, sigma),
            target_slot,
            target_position,
            apply(source_right, sigma),
        ) {
            Some(rewritten) => rewritten,
            None => target_literal,
        },
        interp,
        valuation,
    )
{
    let source_parent = append_literal(source_context, source_equality);
    let target_parent = append_literal(target_context, target_literal);
    universal_clause_substitution_instance(source_parent, sigma, interp, valuation);
    universal_clause_substitution_instance(target_parent, sigma, interp, valuation);

    let source_instance = substitute_clause(source_parent, sigma);
    let target_instance = substitute_clause(target_parent, sigma);
    assert(source_instance.literals
        == substitute_clause(source_context, sigma).literals.push(
            substitute_literal(source_equality, sigma)));
    assert(target_instance.literals
        == substitute_clause(target_context, sigma).literals.push(
            substitute_literal(target_literal, sigma)));
    clause_holds_after_appending_literal(
        substitute_clause(source_context, sigma),
        substitute_literal(source_equality, sigma),
        interp,
        valuation,
    );
    clause_holds_after_appending_literal(
        substitute_clause(target_context, sigma),
        substitute_literal(target_literal, sigma),
        interp,
        valuation,
    );
    assert(clause_holds(source_instance, interp, valuation));
    assert(clause_holds(target_instance, interp, valuation));
    assert(clause_holds(substitute_clause(source_context, sigma), interp, valuation)
        || literal_holds(substitute_literal(source_equality, sigma), interp, valuation));
    assert(clause_holds(substitute_clause(target_context, sigma), interp, valuation)
        || literal_holds(substitute_literal(target_literal, sigma), interp, valuation));

    assert(substitute_literal(source_equality, sigma).positive);
    assert(substitute_literal(source_equality, sigma).atom
        == Atom::Eq(apply(source_left, sigma), apply(source_right, sigma)));
    assert(eval(apply(source_left, sigma), interp, valuation)
        == eval(apply(target_subterm, sigma), interp, valuation));
    if clause_holds(substitute_clause(source_context, sigma), interp, valuation) {
    } else if clause_holds(substitute_clause(target_context, sigma), interp, valuation) {
    } else {
        assert(literal_holds(substitute_literal(source_equality, sigma), interp, valuation));
        assert(literal_holds(substitute_literal(target_literal, sigma), interp, valuation));
        assert(substitute_literal(source_equality, sigma).atom
            == Atom::Eq(apply(source_left, sigma), apply(source_right, sigma)));
        assert(eval(apply(source_left, sigma), interp, valuation)
            == eval(apply(source_right, sigma), interp, valuation));
        assert(eval(apply(target_subterm, sigma), interp, valuation)
            == eval(apply(source_right, sigma), interp, valuation));
        assert(literal_at_position(
            substitute_literal(target_literal, sigma), target_slot, target_position,
        ) == Some(apply(target_subterm, sigma)));
        assert(match literal_at_position(
            substitute_literal(target_literal, sigma), target_slot, target_position,
        ) {
            Some(found) => eval(found, interp, valuation)
                == eval(apply(source_right, sigma), interp, valuation),
            None => false,
        });
        literal_holds_after_position_replacement(
            substitute_literal(target_literal, sigma),
            target_slot,
            target_position,
            apply(source_right, sigma),
            interp,
            valuation,
        );
        assert(replace_literal_at_position(
            substitute_literal(target_literal, sigma), target_slot, target_position,
            apply(source_right, sigma),
        ).is_some());
        assert(match replace_literal_at_position(
            substitute_literal(target_literal, sigma),
            target_slot,
            target_position,
            apply(source_right, sigma),
        ) {
            Some(rewritten) => literal_holds(rewritten, interp, valuation),
            None => false,
        });
    }
}

/// End-to-end semantic rule theorem for parent clauses that are first
/// standardized independently and then instantiated by one supplied unifier.
/// Freshening is proved as an instance of each universally closed parent;
/// the unifier is then applied to both entire standardized clauses before the
/// selected target occurrence is replaced.
proof fn standardized_superposition_sound<D>(
    source_context: Clause,
    source_equality: Literal,
    target_context: Clause,
    target_literal: Literal,
    source_left: Term,
    source_right: Term,
    target_subterm: Term,
    target_slot: nat,
    target_position: TermPosition,
    source_freshening: Substitution,
    target_freshening: Substitution,
    unifier: Substitution,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
)
    requires
        interpretation_well_formed(interp),
        valuation_well_formed(interp, valuation),
        clause_valid(append_literal(source_context, source_equality), interp),
        clause_valid(append_literal(target_context, target_literal), interp),
        source_equality.positive,
        source_equality.atom == Atom::Eq(source_left, source_right),
        apply(apply(source_left, source_freshening), unifier)
            == apply(apply(target_subterm, target_freshening), unifier),
        literal_at_position(
            substitute_literal(
                substitute_literal(target_literal, target_freshening),
                unifier,
            ),
            target_slot,
            target_position,
        ) == Some(apply(apply(target_subterm, target_freshening), unifier)),
        replace_literal_at_position(
            substitute_literal(
                substitute_literal(target_literal, target_freshening),
                unifier,
            ),
            target_slot,
            target_position,
            apply(apply(source_right, source_freshening), unifier),
        ).is_some(),
    ensures superposition_resolvent_holds(
        substitute_clause(
            substitute_clause(source_context, source_freshening),
            unifier,
        ),
        substitute_clause(
            substitute_clause(target_context, target_freshening),
            unifier,
        ),
        match replace_literal_at_position(
            substitute_literal(
                substitute_literal(target_literal, target_freshening),
                unifier,
            ),
            target_slot,
            target_position,
            apply(apply(source_right, source_freshening), unifier),
        ) {
            Some(rewritten) => rewritten,
            None => target_literal,
        },
        interp,
        valuation,
    )
{
    let source_parent = append_literal(source_context, source_equality);
    let target_parent = append_literal(target_context, target_literal);
    standardized_parent_valid(source_parent, source_freshening, interp);
    standardized_parent_valid(target_parent, target_freshening, interp);

    let fresh_source_context = substitute_clause(source_context, source_freshening);
    let fresh_source_equality = substitute_literal(source_equality, source_freshening);
    let fresh_target_context = substitute_clause(target_context, target_freshening);
    let fresh_target_literal = substitute_literal(target_literal, target_freshening);
    assert(substitute_clause(source_parent, source_freshening).literals
        == fresh_source_context.literals.push(fresh_source_equality));
    assert(substitute_clause(target_parent, target_freshening).literals
        == fresh_target_context.literals.push(fresh_target_literal));
    assert(clause_valid(
        append_literal(fresh_source_context, fresh_source_equality), interp,
    ));
    assert(clause_valid(
        append_literal(fresh_target_context, fresh_target_literal), interp,
    ));

    universally_closed_superposition_sound(
        fresh_source_context,
        fresh_source_equality,
        fresh_target_context,
        fresh_target_literal,
        apply(source_left, source_freshening),
        apply(source_right, source_freshening),
        apply(target_subterm, target_freshening),
        target_slot,
        target_position,
        unifier,
        interp,
        valuation,
    );
}

/// Universal validity is preserved by simultaneous substitution. This covers
/// the forward semantic direction of standardization apart: renaming a
/// universally quantified clause to fresh variable IDs cannot invalidate it.
/// (A converse requires an inverse renaming and is not needed for inference
/// soundness.)
proof fn clause_valid_after_substitution<D>(
    clause: Clause,
    renaming: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
    ensures clause_valid(substitute_clause(clause, renaming), interp)
{
    assert forall|valuation: Valuation<D>|
        valuation_well_formed(interp, valuation)
            implies clause_holds(substitute_clause(clause, renaming), interp, valuation) by {
        universal_clause_substitution_instance(clause, renaming, interp, valuation);
    }
}

/// Standardization-apart is a simultaneous substitution instance of a
/// universally closed parent, so validity survives even when the two parents
/// are renamed independently. Injectivity and disjointness are certificate
/// hygiene properties checked separately; they do not need to be assumed as
/// semantic axioms for this direction of the proof.
proof fn standardized_parent_valid<D>(
    parent: Clause,
    freshening: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
    ensures clause_valid(substitute_clause(parent, freshening), interp)
{
    clause_valid_after_substitution(parent, freshening, interp);
}

/// Soundness theorem for universal clause instantiation:
/// from universally valid clause C and arbitrary simultaneous substitution sigma,
/// the instantiated clause C sigma is universally valid.
proof fn instantiation_sound<D>(
    clause: Clause,
    substitution: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
    ensures clause_valid(substitute_clause(clause, substitution), interp)
{
    clause_valid_after_substitution(clause, substitution, interp);
}

/// Parent validity plus independent standardization maps and a common
/// unifier yield valid standardized parents for the central step theorem. This
/// is the semantic bridge for the front end of a checker; subsequent
/// certificate refinement must connect its executable maps to these
/// substitutions.
proof fn standardized_superposition_parents_are_valid<D>(
    source_parent: Clause,
    target_parent: Clause,
    source_freshening: Substitution,
    target_freshening: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(source_parent, interp),
        clause_valid(target_parent, interp),
    ensures clause_valid(substitute_clause(source_parent, source_freshening), interp)
        && clause_valid(substitute_clause(target_parent, target_freshening), interp)
{
    standardized_parent_valid(source_parent, source_freshening, interp);
    standardized_parent_valid(target_parent, target_freshening, interp);
}

/// Soundness theorem for first-order binary resolution with independent
/// parent standardization and a common simultaneous one-step unifier.
proof fn standardized_first_order_resolution_sound<D>(
    left: Clause,
    right: Clause,
    left_pivot: int,
    right_pivot: int,
    left_freshening: Substitution,
    right_freshening: Substitution,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(left, interp),
        clause_valid(right, interp),
        0 <= left_pivot < left.literals.len(),
        0 <= right_pivot < right.literals.len(),
        left.literals[left_pivot].positive,
        !right.literals[right_pivot].positive,
        substitute_atom(substitute_atom(left.literals[left_pivot].atom, left_freshening), unifier)
            == substitute_atom(substitute_atom(right.literals[right_pivot].atom, right_freshening), unifier),
    ensures
        clause_valid(
            resolution_conclusion(
                substitute_clause(substitute_clause(left, left_freshening), unifier),
                substitute_clause(substitute_clause(right, right_freshening), unifier),
                left_pivot,
                right_pivot,
            ),
            interp,
        )
{
    let left_inst = substitute_clause(substitute_clause(left, left_freshening), unifier);
    let right_inst = substitute_clause(substitute_clause(right, right_freshening), unifier);
    standardized_parent_valid(left, left_freshening, interp);
    clause_valid_after_substitution(substitute_clause(left, left_freshening), unifier, interp);
    standardized_parent_valid(right, right_freshening, interp);
    clause_valid_after_substitution(substitute_clause(right, right_freshening), unifier, interp);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(resolution_conclusion(left_inst, right_inst, left_pivot, right_pivot),
            interp, valuation) by {
        assert(clause_holds(left_inst, interp, valuation));
        assert(clause_holds(right_inst, interp, valuation));
        assert(left_inst.literals[left_pivot].positive);
        assert(!right_inst.literals[right_pivot].positive);
        assert(left_inst.literals[left_pivot].atom == right_inst.literals[right_pivot].atom);
        exact_atom_resolution_sound(left_inst, right_inst, left_pivot, right_pivot, interp, valuation);
    }
}

/// Soundness theorem for first-order binary resolution with symmetric equality pivots:
/// if positive left pivot has equality s = t and negative right pivot has
/// equality u != v where (s\sigma == v\sigma and t\sigma == u\sigma), the resolvent is sound.
proof fn standardized_first_order_resolution_symmetric_sound<D>(
    left: Clause,
    right: Clause,
    left_pivot: int,
    right_pivot: int,
    left_freshening: Substitution,
    right_freshening: Substitution,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(left, interp),
        clause_valid(right, interp),
        0 <= left_pivot < left.literals.len(),
        0 <= right_pivot < right.literals.len(),
        left.literals[left_pivot].positive,
        !right.literals[right_pivot].positive,
        match (
            substitute_atom(substitute_atom(left.literals[left_pivot].atom, left_freshening), unifier),
            substitute_atom(substitute_atom(right.literals[right_pivot].atom, right_freshening), unifier),
        ) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => (s == v && t == u),
            _ => false,
        },
    ensures
        clause_valid(
            resolution_conclusion(
                substitute_clause(substitute_clause(left, left_freshening), unifier),
                substitute_clause(substitute_clause(right, right_freshening), unifier),
                left_pivot,
                right_pivot,
            ),
            interp,
        ),
{
    let left_inst = substitute_clause(substitute_clause(left, left_freshening), unifier);
    let right_inst = substitute_clause(substitute_clause(right, right_freshening), unifier);
    standardized_parent_valid(left, left_freshening, interp);
    clause_valid_after_substitution(substitute_clause(left, left_freshening), unifier, interp);
    standardized_parent_valid(right, right_freshening, interp);
    clause_valid_after_substitution(substitute_clause(right, right_freshening), unifier, interp);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(resolution_conclusion(left_inst, right_inst, left_pivot, right_pivot),
            interp, valuation) by {
        assert(clause_holds(left_inst, interp, valuation));
        assert(clause_holds(right_inst, interp, valuation));
        assert(left_inst.literals[left_pivot].positive);
        assert(!right_inst.literals[right_pivot].positive);
        exact_resolution_symmetric_sound(left_inst, right_inst, left_pivot, right_pivot, interp, valuation);
    }
}

/// Soundness theorem for equality resolution (reflexivity resolution):
/// from C | (s != t), where s and t unify under unifier sigma, derive C sigma.
proof fn equality_resolution_sound<D>(
    clause: Clause,
    pivot: int,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
        0 <= pivot < clause.literals.len(),
        !clause.literals[pivot].positive,
        match clause.literals[pivot].atom {
            Atom::Eq(left, right) => apply(left, unifier) == apply(right, unifier),
            _ => false,
        },
    ensures
        clause_valid(
            delete_literal(substitute_clause(clause, unifier), pivot),
            interp,
        )
{
    let inst = substitute_clause(clause, unifier);
    clause_valid_after_substitution(clause, unifier, interp);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(delete_literal(inst, pivot), interp, valuation) by {
        assert(clause_holds(inst, interp, valuation));
        let i = choose|i: int| 0 <= i < inst.literals.len()
            && literal_holds(inst.literals[i], interp, valuation);
        if i == pivot {
            let atom = inst.literals[pivot].atom;
            match clause.literals[pivot].atom {
                Atom::Eq(left, right) => {
                    assert(atom == Atom::Eq(apply(left, unifier), apply(right, unifier)));
                    assert(apply(left, unifier) == apply(right, unifier));
                    assert(atom_holds(atom, interp, valuation));
                    assert(!literal_holds(inst.literals[pivot], interp, valuation));
                },
                _ => {},
            }
        }
        assert(i != pivot);
        let j = if i < pivot { i } else { i - 1 };
        assert(delete_literal(inst, pivot).literals[j] == inst.literals[i]);
        assert(literal_holds(delete_literal(inst, pivot).literals[j], interp, valuation));
    }
}

/// Soundness theorem for first-order clause factoring:
/// from C | L1 | L2, where L1 and L2 have the same polarity and their atoms
/// unify under unifier sigma, derive (C | L1) sigma.
proof fn clause_factoring_sound<D>(
    clause: Clause,
    first: int,
    second: int,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
        0 <= first < second < clause.literals.len(),
        clause.literals[first].positive == clause.literals[second].positive,
        substitute_atom(clause.literals[first].atom, unifier)
            == substitute_atom(clause.literals[second].atom, unifier),
    ensures
        clause_valid(
            delete_literal(substitute_clause(clause, unifier), second),
            interp,
        )
{
    let inst = substitute_clause(clause, unifier);
    clause_valid_after_substitution(clause, unifier, interp);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(delete_literal(inst, second), interp, valuation) by {
        assert(clause_holds(inst, interp, valuation));
        let i = choose|i: int| 0 <= i < inst.literals.len()
            && literal_holds(inst.literals[i], interp, valuation);
        let target_i = if i == second { first } else { i };
        assert(literal_holds(inst.literals[target_i], interp, valuation));
        assert(target_i != second);
        let j = if target_i < second { target_i } else { target_i - 1 };
        assert(delete_literal(inst, second).literals[j] == inst.literals[target_i]);
        assert(literal_holds(delete_literal(inst, second).literals[j], interp, valuation));
    }
}

spec fn equality_factoring_conclusion(
    clause: Clause,
    first: int,
    second: int,
    right: Term,
    other_right: Term,
) -> Clause {
    let ineq = Literal { positive: false, atom: Atom::Eq(right, other_right) };
    let c1 = delete_literal(clause, second);
    let c2 = delete_literal(c1, first);
    clause_concat(
        Clause { literals: seq![clause.literals[first], ineq] },
        c2,
    )
}

/// Soundness theorem for equality factoring:
/// from C | s = t | u = v where s and u unify under sigma,
/// derive (C | t != v | s = t) sigma.
proof fn equality_factoring_sound<D>(
    clause: Clause,
    first: int,
    second: int,
    unifier: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
        0 <= first < second < clause.literals.len(),
        clause.literals[first].positive,
        clause.literals[second].positive,
        match (clause.literals[first].atom, clause.literals[second].atom) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => apply(s, unifier) == apply(u, unifier),
            _ => false,
        },
    ensures
        clause_valid(
            equality_factoring_conclusion(
                substitute_clause(clause, unifier),
                first,
                second,
                match clause.literals[first].atom { Atom::Eq(_, t) => apply(t, unifier), _ => Term::Var(0) },
                match clause.literals[second].atom { Atom::Eq(_, v) => apply(v, unifier), _ => Term::Var(0) },
            ),
            interp,
        )
{
    let inst = substitute_clause(clause, unifier);
    clause_valid_after_substitution(clause, unifier, interp);
    let (s_inst, t_inst, u_inst, v_inst) = match (clause.literals[first].atom, clause.literals[second].atom) {
        (Atom::Eq(s, t), Atom::Eq(u, v)) => (apply(s, unifier), apply(t, unifier), apply(u, unifier), apply(v, unifier)),
        _ => (Term::Var(0), Term::Var(0), Term::Var(0), Term::Var(0)),
    };
    let concl = equality_factoring_conclusion(inst, first, second, t_inst, v_inst);
    let c1 = delete_literal(inst, second);
    let c2 = delete_literal(c1, first);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(concl, interp, valuation) by {
        assert(clause_holds(inst, interp, valuation));
        let i = choose|i: int| 0 <= i < inst.literals.len()
            && literal_holds(inst.literals[i], interp, valuation);
        if i == first {
            assert(concl.literals[0] == inst.literals[first]);
            assert(literal_holds(concl.literals[0], interp, valuation));
            assert(clause_holds(concl, interp, valuation));
        } else if i == second {
            if eval(t_inst, interp, valuation) != eval(v_inst, interp, valuation) {
                assert(literal_holds(concl.literals[1], interp, valuation));
                assert(clause_holds(concl, interp, valuation));
            } else {
                assert(eval(s_inst, interp, valuation) == eval(u_inst, interp, valuation));
                assert(eval(u_inst, interp, valuation) == eval(v_inst, interp, valuation));
                assert(eval(s_inst, interp, valuation) == eval(t_inst, interp, valuation));
                assert(literal_holds(concl.literals[0], interp, valuation));
                assert(clause_holds(concl, interp, valuation));
            }
        } else {
            let j1 = if i < second { i } else { i - 1 };
            assert(c1.literals[j1] == inst.literals[i]);
            let j2 = if j1 < first { j1 } else { j1 - 1 };
            assert(c2.literals[j2] == c1.literals[j1]);
            assert(literal_holds(c2.literals[j2], interp, valuation));
            assert(clause_holds(c2, interp, valuation));
            clause_holds_concat(Clause { literals: seq![inst.literals[first], Literal { positive: false, atom: Atom::Eq(t_inst, v_inst) }] }, c2, interp, valuation);
            assert(clause_holds(concl, interp, valuation));
        }
    }
}

/// Soundness theorem for subsumption resolution (contextual literal elimination):
/// from target clause C | L and active clause A | ~L sigma where (A sigma) is a subset of C,
/// derive C.
proof fn subsumption_resolution_sound<D>(
    target: Clause,
    active: Clause,
    target_pivot: int,
    active_pivot: int,
    active_freshening: Substitution,
    unifier: Substitution,
    matches: Seq<int>,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(target, interp),
        clause_valid(active, interp),
        0 <= target_pivot < target.literals.len(),
        0 <= active_pivot < active.literals.len(),
        matches.len() == active.literals.len(),
        forall|j: int| 0 <= j < active.literals.len() && j != active_pivot ==> {
            &&& 0 <= matches[j] < target.literals.len()
            &&& matches[j] != target_pivot
            &&& substitute_literal(substitute_literal(active.literals[j], active_freshening), unifier)
                == target.literals[matches[j]]
        },
        substitute_literal(substitute_literal(active.literals[active_pivot], active_freshening), unifier).positive
            != target.literals[target_pivot].positive,
        substitute_literal(substitute_literal(active.literals[active_pivot], active_freshening), unifier).atom
            == target.literals[target_pivot].atom,
    ensures
        clause_valid(delete_literal(target, target_pivot), interp),
{
    let active_inst = substitute_clause(substitute_clause(active, active_freshening), unifier);
    standardized_parent_valid(active, active_freshening, interp);
    clause_valid_after_substitution(substitute_clause(active, active_freshening), unifier, interp);
    let concl = delete_literal(target, target_pivot);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(concl, interp, valuation) by {
        assert(clause_holds(target, interp, valuation));
        assert(clause_holds(active_inst, interp, valuation));
        let t_idx = choose|i: int| 0 <= i < target.literals.len()
            && literal_holds(target.literals[i], interp, valuation);
        if t_idx != target_pivot {
            let j = if t_idx < target_pivot { t_idx } else { t_idx - 1 };
            assert(concl.literals[j] == target.literals[t_idx]);
            assert(literal_holds(concl.literals[j], interp, valuation));
            assert(clause_holds(concl, interp, valuation));
        } else {
            let act_p_lit = active_inst.literals[active_pivot];
            let tgt_p_lit = target.literals[target_pivot];
            assert(act_p_lit.atom == tgt_p_lit.atom);
            assert(act_p_lit.positive != tgt_p_lit.positive);
            assert(literal_holds(tgt_p_lit, interp, valuation));
            assert(!literal_holds(act_p_lit, interp, valuation));
            let a_idx = choose|k: int| 0 <= k < active_inst.literals.len()
                && literal_holds(active_inst.literals[k], interp, valuation);
            assert(a_idx != active_pivot);
            let m_idx = matches[a_idx];
            assert(0 <= m_idx < target.literals.len());
            assert(m_idx != target_pivot);
            assert(active_inst.literals[a_idx] == target.literals[m_idx]);
            assert(literal_holds(target.literals[m_idx], interp, valuation));
            let j = if m_idx < target_pivot { m_idx } else { m_idx - 1 };
            assert(concl.literals[j] == target.literals[m_idx]);
            assert(literal_holds(concl.literals[j], interp, valuation));
            assert(clause_holds(concl, interp, valuation));
        }
    }
}

/// Soundness theorem for clause weakening:
/// from universally valid clause C, any clause D containing all literals of C is universally valid.
proof fn clause_weakening_sound<D>(
    parent: Clause,
    conclusion: Clause,
    inclusions: Seq<int>,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        inclusions.len() == parent.literals.len(),
        forall|i: int| 0 <= i < parent.literals.len() ==> {
            &&& 0 <= inclusions[i] < conclusion.literals.len()
            &&& parent.literals[i] == conclusion.literals[inclusions[i]]
        },
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(parent, interp, valuation));
        let i = choose|i: int| 0 <= i < parent.literals.len()
            && literal_holds(parent.literals[i], interp, valuation);
        let k = inclusions[i];
        assert(0 <= k < conclusion.literals.len());
        assert(conclusion.literals[k] == parent.literals[i]);
        assert(literal_holds(conclusion.literals[k], interp, valuation));
        assert(clause_holds(conclusion, interp, valuation));
    }
}

/// Soundness theorem for clause condensation:
/// from universally valid parent clause C, simultaneous substitution sigma,
/// and conclusion clause D containing all literals of C sigma (witnessed by
/// inclusions mapping each literal of C to an index in D), D is universally valid.
proof fn condensation_sound<D>(
    parent: Clause,
    substitution: Substitution,
    conclusion: Clause,
    inclusions: Seq<int>,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        inclusions.len() == parent.literals.len(),
        forall|i: int| 0 <= i < parent.literals.len() ==> {
            &&& 0 <= inclusions[i] < conclusion.literals.len()
            &&& substitute_literal(parent.literals[i], substitution) == conclusion.literals[inclusions[i]]
        },
    ensures
        clause_valid(conclusion, interp),
{
    let inst = substitute_clause(parent, substitution);
    clause_valid_after_substitution(parent, substitution, interp);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(inst, interp, valuation));
        let i = choose|i: int| 0 <= i < inst.literals.len()
            && literal_holds(inst.literals[i], interp, valuation);
        let k = inclusions[i];
        assert(0 <= k < conclusion.literals.len());
        assert(inst.literals[i] == substitute_literal(parent.literals[i], substitution));
        assert(conclusion.literals[k] == inst.literals[i]);
        assert(literal_holds(conclusion.literals[k], interp, valuation));
        assert(clause_holds(conclusion, interp, valuation));
    }
}

/// Soundness theorem for equality reflexivity:
/// the unit equality clause t = t is universally valid in every interpretation.
proof fn equality_reflexivity_sound<D>(
    term: Term,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
    ensures
        clause_valid(
            Clause {
                literals: Seq::new(1, |_i: int| Literal {
                    positive: true,
                    atom: Atom::Eq(term, term),
                }),
            },
            interp,
        ),
{
    let concl = Clause {
        literals: Seq::new(1, |_i: int| Literal {
            positive: true,
            atom: Atom::Eq(term, term),
        }),
    };
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(concl, interp, valuation) by {
        assert(concl.literals[0] == Literal { positive: true, atom: Atom::Eq(term, term) });
        assert(literal_holds(concl.literals[0], interp, valuation));
        assert(clause_holds(concl, interp, valuation));
    }
}

spec fn valid_transitivity_step(
    s1: Term, s2: Term,
    t1: Term, t2: Term,
    u1: Term, u2: Term,
) -> bool {
    ||| (s2 == t1 && ((u1 == s1 && u2 == t2) || (u1 == t2 && u2 == s1)))
    ||| (s2 == t2 && ((u1 == s1 && u2 == t1) || (u1 == t1 && u2 == s1)))
    ||| (s1 == t1 && ((u1 == s2 && u2 == t2) || (u1 == t2 && u2 == s2)))
    ||| (s1 == t2 && ((u1 == s2 && u2 == t1) || (u1 == t1 && u2 == s2)))
}

/// Soundness theorem for equality transitivity:
/// from universally valid unit equality parents s1 = s2 and t1 = t2,
/// any chained conclusion u1 = u2 matching one of the transitive orientations
/// is universally valid.
proof fn equality_transitivity_sound<D>(
    left: Clause,
    right: Clause,
    conclusion: Clause,
    s1: Term, s2: Term,
    t1: Term, t2: Term,
    u1: Term, u2: Term,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(left, interp),
        clause_valid(right, interp),
        left.literals.len() == 1,
        left.literals[0] == (Literal { positive: true, atom: Atom::Eq(s1, s2) }),
        right.literals.len() == 1,
        right.literals[0] == (Literal { positive: true, atom: Atom::Eq(t1, t2) }),
        conclusion.literals.len() == 1,
        conclusion.literals[0] == (Literal { positive: true, atom: Atom::Eq(u1, u2) }),
        valid_transitivity_step(s1, s2, t1, t2, u1, u2),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(left, interp, valuation));
        assert(clause_holds(right, interp, valuation));
        assert(literal_holds(left.literals[0], interp, valuation));
        assert(literal_holds(right.literals[0], interp, valuation));
        assert(eval(s1, interp, valuation) == eval(s2, interp, valuation));
        assert(eval(t1, interp, valuation) == eval(t2, interp, valuation));
        assert(eval(u1, interp, valuation) == eval(u2, interp, valuation));
        assert(literal_holds(conclusion.literals[0], interp, valuation));
        assert(clause_holds(conclusion, interp, valuation));
    }
}

spec fn valid_clause_transitivity(
    clause: Clause,
    unit_eq: Clause,
    conclusion: Clause,
    k: int,
) -> bool {
    0 <= k < clause.literals.len()
        && clause.literals.len() == conclusion.literals.len()
        && unit_eq.literals.len() == 1
        && unit_eq.literals[0].positive
        && clause.literals[k].positive
        && conclusion.literals[k].positive
        && match (clause.literals[k].atom, unit_eq.literals[0].atom, conclusion.literals[k].atom) {
            (Atom::Eq(s1, s2), Atom::Eq(t1, t2), Atom::Eq(u1, u2)) => valid_transitivity_step(s1, s2, t1, t2, u1, u2),
            _ => false,
        }
        && forall|j: int| 0 <= j < clause.literals.len() && j != k
            ==> clause.literals[j] == conclusion.literals[j]
}

/// Soundness theorem for clause-level equality transitivity:
/// from universally valid parent clause C containing a positive equality literal at index k
/// and universally valid unit positive equality parent t1 = t2,
/// replacing the equality literal with a transitive consequence while preserving all other literals
/// preserves universal validity of the clause.
proof fn clause_transitivity_sound<D>(
    clause: Clause,
    unit_eq: Clause,
    conclusion: Clause,
    k: int,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(clause, interp),
        clause_valid(unit_eq, interp),
        valid_clause_transitivity(clause, unit_eq, conclusion, k),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(clause, interp, valuation));
        assert(clause_holds(unit_eq, interp, valuation));
        assert(literal_holds(unit_eq.literals[0], interp, valuation));
        let pos = choose|j: int| 0 <= j < clause.literals.len()
            && literal_holds(clause.literals[j], interp, valuation);
        if pos == k {
            let lit = clause.literals[k];
            let u_lit = unit_eq.literals[0];
            let concl_lit = conclusion.literals[k];
            match (lit.atom, u_lit.atom, concl_lit.atom) {
                (Atom::Eq(s1, s2), Atom::Eq(t1, t2), Atom::Eq(u1, u2)) => {
                    assert(eval(s1, interp, valuation) == eval(s2, interp, valuation));
                    assert(eval(t1, interp, valuation) == eval(t2, interp, valuation));
                    assert(eval(u1, interp, valuation) == eval(u2, interp, valuation));
                    assert(literal_holds(concl_lit, interp, valuation));
                    assert(clause_holds(conclusion, interp, valuation));
                },
                _ => {},
            }
        } else {
            assert(clause.literals[pos] == conclusion.literals[pos]);
            assert(literal_holds(conclusion.literals[pos], interp, valuation));
            assert(clause_holds(conclusion, interp, valuation));
        }
    }
}

spec fn valid_symmetry_step(
    s: Term, t: Term,
    u: Term, v: Term,
) -> bool {
    (u == t && v == s) || (u == s && v == t)
}

/// Soundness theorem for equality symmetry:
/// from universally valid unit equality parent s = t (or s != t),
/// the commuted conclusion u = v (or u != v) matching the symmetric orientation
/// is universally valid.
proof fn equality_symmetry_sound<D>(
    parent: Clause,
    conclusion: Clause,
    s: Term, t: Term,
    u: Term, v: Term,
    positive: bool,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        parent.literals.len() == 1,
        parent.literals[0] == (Literal { positive, atom: Atom::Eq(s, t) }),
        conclusion.literals.len() == 1,
        conclusion.literals[0] == (Literal { positive, atom: Atom::Eq(u, v) }),
        valid_symmetry_step(s, t, u, v),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(parent, interp, valuation));
        assert(literal_holds(parent.literals[0], interp, valuation));
        assert(literal_holds(conclusion.literals[0], interp, valuation));
        assert(clause_holds(conclusion, interp, valuation));
    }
}

spec fn valid_clause_symmetry(parent: Clause, conclusion: Clause, k: int) -> bool {
    0 <= k < parent.literals.len()
        && parent.literals.len() == conclusion.literals.len()
        && parent.literals[k].positive == conclusion.literals[k].positive
        && match (parent.literals[k].atom, conclusion.literals[k].atom) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => valid_symmetry_step(s, t, u, v),
            _ => false,
        }
        && forall|j: int| 0 <= j < parent.literals.len() && j != k
            ==> parent.literals[j] == conclusion.literals[j]
}

/// Soundness theorem for clause-level equality symmetry:
/// from universally valid parent clause C, commuting an equality literal
/// at index k (positive or negative) preserves universal validity of the clause.
proof fn clause_symmetry_sound<D>(
    parent: Clause,
    conclusion: Clause,
    k: int,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        valid_clause_symmetry(parent, conclusion, k),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(parent, interp, valuation));
        let pos = choose|j: int| 0 <= j < parent.literals.len()
            && literal_holds(parent.literals[j], interp, valuation);
        if pos == k {
            let lit = parent.literals[k];
            let concl_lit = conclusion.literals[k];
            match (lit.atom, concl_lit.atom) {
                (Atom::Eq(s, t), Atom::Eq(u, v)) => {
                    assert(eval(s, interp, valuation) == eval(t, interp, valuation)
                        <==> eval(u, interp, valuation) == eval(v, interp, valuation));
                    assert(literal_holds(concl_lit, interp, valuation));
                    assert(clause_holds(conclusion, interp, valuation));
                },
                _ => {},
            }
        } else {
            assert(parent.literals[pos] == conclusion.literals[pos]);
            assert(literal_holds(conclusion.literals[pos], interp, valuation));
            assert(clause_holds(conclusion, interp, valuation));
        }
    }
}

spec fn valid_excluded_middle_step(
    l1: Literal,
    l2: Literal,
) -> bool {
    l1.positive != l2.positive && l1.atom == l2.atom
}

/// Soundness theorem for the law of excluded middle:
/// for any first-order atom, the binary clause A | ~A (or ~A | A)
/// is universally valid in every interpretation.
proof fn excluded_middle_sound<D>(
    conclusion: Clause,
    atom: Atom,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        conclusion.literals.len() == 2,
        (conclusion.literals[0] == (Literal { positive: true, atom })
            && conclusion.literals[1] == (Literal { positive: false, atom }))
        || (conclusion.literals[0] == (Literal { positive: false, atom })
            && conclusion.literals[1] == (Literal { positive: true, atom })),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        if atom_holds(atom, interp, valuation) {
            let idx: int = if conclusion.literals[0].positive { 0 } else { 1 };
            assert(0 <= idx < conclusion.literals.len());
            assert(conclusion.literals[idx] == (Literal { positive: true, atom }));
            assert(literal_holds(conclusion.literals[idx], interp, valuation));
            assert(clause_holds(conclusion, interp, valuation));
        } else {
            let idx: int = if !conclusion.literals[0].positive { 0 } else { 1 };
            assert(0 <= idx < conclusion.literals.len());
            assert(conclusion.literals[idx] == (Literal { positive: false, atom }));
            assert(literal_holds(conclusion.literals[idx], interp, valuation));
            assert(clause_holds(conclusion, interp, valuation));
        }
    }
}

spec fn same_or_commuted_terms(s: Term, t: Term, a: Term, b: Term) -> bool {
    (a == s && b == t) || (a == t && b == s)
}

spec fn valid_oriented_congruence(
    s: Term, t: Term,
    u: Term, v: Term,
) -> bool
    decreases u,
{
    match (u, v) {
        (Term::App1(f1, a1), Term::App1(f2, a2)) => {
            f1 == f2 && (same_or_commuted_terms(s, t, *a1, *a2)
                || valid_oriented_congruence(s, t, *a1, *a2))
        },
        (Term::App2(f1, a1, b1), Term::App2(f2, a2, b2)) => {
            f1 == f2 && (
                ((same_or_commuted_terms(s, t, *a1, *a2)
                    || valid_oriented_congruence(s, t, *a1, *a2)) && *b1 == *b2)
                || (*a1 == *a2 && (same_or_commuted_terms(s, t, *b1, *b2)
                    || valid_oriented_congruence(s, t, *b1, *b2)))
            )
        },
        _ => false,
    }
}

/// Congruence through a nonempty, single-hole unary/binary term context.
proof fn oriented_congruence_preserves_value<D>(
    s: Term, t: Term, u: Term, v: Term,
    interp: Interpretation<D>, valuation: Valuation<D>,
)
    requires
        valid_oriented_congruence(s, t, u, v),
        eval(s, interp, valuation) == eval(t, interp, valuation),
    ensures eval(u, interp, valuation) == eval(v, interp, valuation),
    decreases u,
{
    match (u, v) {
        (Term::App1(_, a1), Term::App1(_, a2)) => {
            if !same_or_commuted_terms(s, t, *a1, *a2) {
                oriented_congruence_preserves_value(s, t, *a1, *a2, interp, valuation);
            }
        },
        (Term::App2(_, a1, b1), Term::App2(_, a2, b2)) => {
            if (same_or_commuted_terms(s, t, *a1, *a2)
                || valid_oriented_congruence(s, t, *a1, *a2)) && *b1 == *b2 {
                if !same_or_commuted_terms(s, t, *a1, *a2) {
                    oriented_congruence_preserves_value(s, t, *a1, *a2, interp, valuation);
                }
            } else if !same_or_commuted_terms(s, t, *b1, *b2) {
                oriented_congruence_preserves_value(s, t, *b1, *b2, interp, valuation);
            }
        },
        _ => {},
    }
}

spec fn valid_congruence_step(
    s: Term, t: Term,
    u: Term, v: Term,
) -> bool {
    valid_oriented_congruence(s, t, u, v) || valid_oriented_congruence(s, t, v, u)
}

/// Soundness theorem for equality congruence:
/// from universally valid unit equality parent s = t, any congruent
/// unit equality conclusion C[s] = C[t] in a nonempty single-hole term context
/// is universally valid.
proof fn equality_congruence_sound<D>(
    parent: Clause,
    conclusion: Clause,
    s: Term, t: Term,
    u: Term, v: Term,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        parent.literals.len() == 1,
        parent.literals[0] == (Literal { positive: true, atom: Atom::Eq(s, t) }),
        conclusion.literals.len() == 1,
        conclusion.literals[0] == (Literal { positive: true, atom: Atom::Eq(u, v) }),
        valid_congruence_step(s, t, u, v),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(parent, interp, valuation));
        assert(literal_holds(parent.literals[0], interp, valuation));
        assert(eval(s, interp, valuation) == eval(t, interp, valuation));
        if valid_oriented_congruence(s, t, u, v) {
            oriented_congruence_preserves_value(s, t, u, v, interp, valuation);
        } else {
            oriented_congruence_preserves_value(s, t, v, u, interp, valuation);
        }
        assert(eval(u, interp, valuation) == eval(v, interp, valuation));
        assert(literal_holds(conclusion.literals[0], interp, valuation));
        assert(clause_holds(conclusion, interp, valuation));
    }
}

spec fn valid_clause_congruence(parent: Clause, conclusion: Clause, k: int) -> bool {
    0 <= k < parent.literals.len()
        && parent.literals.len() == conclusion.literals.len()
        && parent.literals[k].positive
        && conclusion.literals[k].positive
        && match (parent.literals[k].atom, conclusion.literals[k].atom) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => valid_congruence_step(s, t, u, v),
            _ => false,
        }
        && forall|j: int| 0 <= j < parent.literals.len() && j != k
            ==> parent.literals[j] == conclusion.literals[j]
}

/// Soundness theorem for clause-level equality congruence:
/// from universally valid parent clause C, deriving C with a positive equality literal
/// at index k replaced by a congruent equality in a nonempty single-hole term context
/// while preserving all other literals preserves universal validity of the clause.
proof fn clause_congruence_sound<D>(
    parent: Clause,
    conclusion: Clause,
    k: int,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(parent, interp),
        valid_clause_congruence(parent, conclusion, k),
    ensures
        clause_valid(conclusion, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        assert(clause_holds(parent, interp, valuation));
        let pos = choose|j: int| 0 <= j < parent.literals.len()
            && literal_holds(parent.literals[j], interp, valuation);
        if pos == k {
            let lit = parent.literals[k];
            let concl_lit = conclusion.literals[k];
            match (lit.atom, concl_lit.atom) {
                (Atom::Eq(s, t), Atom::Eq(u, v)) => {
                    assert(eval(s, interp, valuation) == eval(t, interp, valuation));
                    if valid_oriented_congruence(s, t, u, v) {
                        oriented_congruence_preserves_value(s, t, u, v, interp, valuation);
                    } else {
                        oriented_congruence_preserves_value(s, t, v, u, interp, valuation);
                    }
                    assert(eval(u, interp, valuation) == eval(v, interp, valuation));
                    assert(literal_holds(concl_lit, interp, valuation));
                    assert(clause_holds(conclusion, interp, valuation));
                },
                _ => {},
            }
        } else {
            assert(parent.literals[pos] == conclusion.literals[pos]);
            assert(literal_holds(conclusion.literals[pos], interp, valuation));
            assert(clause_holds(conclusion, interp, valuation));
        }
    }
}

spec fn valid_clause_tautology(clause: Clause) -> bool {
    (exists|idx: int| 0 <= idx < clause.literals.len()
        && clause.literals[idx].positive
        && match clause.literals[idx].atom {
            Atom::Eq(s, t) => s == t,
            _ => false,
        })
    || (exists|i: int, j: int| 0 <= i < j < clause.literals.len()
        && clause.literals[i].positive != clause.literals[j].positive
        && clause.literals[i].atom == clause.literals[j].atom)
}

/// Soundness theorem for clause tautology:
/// any clause containing a reflexive equality literal s = s or a complementary pair of literals A and ~A
/// is universally valid in every interpretation.
proof fn clause_tautology_sound<D>(
    clause: Clause,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        valid_clause_tautology(clause),
    ensures
        clause_valid(clause, interp),
{
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(clause, interp, valuation) by {
        if exists|idx: int| 0 <= idx < clause.literals.len()
            && clause.literals[idx].positive
            && match clause.literals[idx].atom {
                Atom::Eq(s, t) => s == t,
                _ => false,
            } {
            let idx = choose|idx: int| 0 <= idx < clause.literals.len()
                && clause.literals[idx].positive
                && match clause.literals[idx].atom {
                    Atom::Eq(s, t) => s == t,
                    _ => false,
                };
            let lit = clause.literals[idx];
            assert(lit.positive);
            let s = match lit.atom {
                Atom::Eq(s, _) => s,
                _ => Term::Var(0),
            };
            assert(lit.atom == Atom::Eq(s, s));
            assert(eval(s, interp, valuation) == eval(s, interp, valuation));
            assert(atom_holds(lit.atom, interp, valuation));
            assert(literal_holds(lit, interp, valuation));
            assert(clause_holds(clause, interp, valuation));
        } else {
            let (i, j) = choose|i: int, j: int| 0 <= i < j < clause.literals.len()
                && clause.literals[i].positive != clause.literals[j].positive
                && clause.literals[i].atom == clause.literals[j].atom;
            let atom = clause.literals[i].atom;
            if atom_holds(atom, interp, valuation) {
                let pos_idx: int = if clause.literals[i].positive { i } else { j };
                assert(0 <= pos_idx < clause.literals.len());
                assert(clause.literals[pos_idx].positive);
                assert(clause.literals[pos_idx].atom == atom);
                assert(literal_holds(clause.literals[pos_idx], interp, valuation));
                assert(clause_holds(clause, interp, valuation));
            } else {
                let neg_idx: int = if !clause.literals[i].positive { i } else { j };
                assert(0 <= neg_idx < clause.literals.len());
                assert(!clause.literals[neg_idx].positive);
                assert(clause.literals[neg_idx].atom == atom);
                assert(literal_holds(clause.literals[neg_idx], interp, valuation));
                assert(clause_holds(clause, interp, valuation));
            }
        }
    }
}

/// Soundness theorem for demodulation (unit equality rewriting):
/// from universally valid target clause C and universally valid unit equality clause s = t (or t = s),
/// replacing an occurrence of s\sigma (or t\sigma) at position p in literal k of C by t\sigma (or s\sigma)
/// yields a universally valid conclusion clause without instantiating C.
proof fn demodulation_sound<D>(
    target: Clause,
    equality: Clause,
    equality_freshening: Substitution,
    unifier: Substitution,
    target_literal_index: int,
    slot: nat,
    position: TermPosition,
    reversed: bool,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        clause_valid(target, interp),
        clause_valid(equality, interp),
        equality.literals.len() == 1,
        equality.literals[0].positive,
        match equality.literals[0].atom {
            Atom::Eq(_, _) => true,
            _ => false,
        },
        0 <= target_literal_index < target.literals.len(),
        literal_at_position(target.literals[target_literal_index], slot, position).is_some(),
        {
            let (lhs, rhs) = match equality.literals[0].atom {
                Atom::Eq(l, r) => (apply(l, equality_freshening), apply(r, equality_freshening)),
                _ => (Term::Var(0), Term::Var(0)),
            };
            let (from, to) = if !reversed { (lhs, rhs) } else { (rhs, lhs) };
            let target_subterm = match literal_at_position(target.literals[target_literal_index], slot, position) {
                Some(subterm) => subterm,
                None => Term::Var(0),
            };
            apply(from, unifier) == target_subterm
                && replace_clause_literal(
                    target,
                    target_literal_index,
                    slot,
                    position,
                    apply(to, unifier),
                ).is_some()
        },
    ensures
        {
            let (lhs, rhs) = match equality.literals[0].atom {
                Atom::Eq(l, r) => (apply(l, equality_freshening), apply(r, equality_freshening)),
                _ => (Term::Var(0), Term::Var(0)),
            };
            let to = if !reversed { rhs } else { lhs };
            let concl = replace_clause_literal(
                target,
                target_literal_index,
                slot,
                position,
                apply(to, unifier),
            ).unwrap();
            clause_valid(concl, interp)
        },
{
    let (lhs, rhs) = match equality.literals[0].atom {
        Atom::Eq(l, r) => (apply(l, equality_freshening), apply(r, equality_freshening)),
        _ => (Term::Var(0), Term::Var(0)),
    };
    let (from, to) = if !reversed { (lhs, rhs) } else { (rhs, lhs) };
    let to_inst = apply(to, unifier);
    let concl = replace_clause_literal(
        target,
        target_literal_index,
        slot,
        position,
        to_inst,
    ).unwrap();

    let fresh_eq = substitute_clause(equality, equality_freshening);
    standardized_parent_valid(equality, equality_freshening, interp);
    let inst_eq = substitute_clause(fresh_eq, unifier);
    clause_valid_after_substitution(fresh_eq, unifier, interp);

    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(concl, interp, valuation) by {
        assert(clause_holds(target, interp, valuation));
        assert(clause_holds(inst_eq, interp, valuation));
        assert(inst_eq.literals.len() == 1);
        assert(literal_holds(inst_eq.literals[0], interp, valuation));
        assert(inst_eq.literals[0].positive);
        assert(inst_eq.literals[0].atom == Atom::Eq(apply(lhs, unifier), apply(rhs, unifier)));
        assert(eval(apply(lhs, unifier), interp, valuation) == eval(apply(rhs, unifier), interp, valuation));
        assert(eval(apply(from, unifier), interp, valuation) == eval(apply(to, unifier), interp, valuation));

        let t_subterm = literal_at_position(target.literals[target_literal_index], slot, position).unwrap();
        assert(apply(from, unifier) == t_subterm);
        assert(eval(t_subterm, interp, valuation) == eval(to_inst, interp, valuation));

        literal_holds_after_position_replacement(
            target.literals[target_literal_index],
            slot,
            position,
            to_inst,
            interp,
            valuation,
        );
        let replaced_lit = replace_literal_at_position(
            target.literals[target_literal_index],
            slot,
            position,
            to_inst,
        ).unwrap();
        assert(literal_holds(replaced_lit, interp, valuation)
            == literal_holds(target.literals[target_literal_index], interp, valuation));

        let idx = choose|i: int| 0 <= i < target.literals.len()
            && literal_holds(target.literals[i], interp, valuation);
        assert(0 <= idx < concl.literals.len());
        if idx == target_literal_index {
            assert(concl.literals[idx] == replaced_lit);
            assert(literal_holds(concl.literals[idx], interp, valuation));
        } else {
            assert(concl.literals[idx] == target.literals[idx]);
            assert(literal_holds(concl.literals[idx], interp, valuation));
        }
        assert(clause_holds(concl, interp, valuation));
    };
}

spec fn inverse_renamings(sigma: Substitution, inverse: Substitution) -> bool {
    forall|x: u64|
        apply(apply(Term::Var(x), sigma), inverse) == Term::Var(x)
        && apply(apply(Term::Var(x), inverse), sigma) == Term::Var(x)
}

proof fn updated_valuation_composition_identity<D>(
    interp: Interpretation<D>,
    valuation: Valuation<D>,
    first: Substitution,
    second: Substitution,
)
    requires
        interp.functions.is_full(),
        valuation.values.is_full(),
        forall|x: u64| #[trigger] apply(apply(Term::Var(x), second), first) == Term::Var(x),
    ensures update_valuation(
        interp,
        update_valuation(interp, valuation, first),
        second,
    ).values == valuation.values
{
    assert forall|x: u64| update_valuation(
        interp,
        update_valuation(interp, valuation, first),
        second,
    ).values[x] == valuation.values[x] by {
        eval_after_substitution(
            apply(Term::Var(x), second),
            first,
            interp,
            valuation,
        );
        assert(eval(apply(Term::Var(x), second), interp,
            update_valuation(interp, valuation, first))
            == eval(apply(apply(Term::Var(x), second), first), interp, valuation));
    }
}

/// A bijective variable renaming preserves universal clause meaning in both
/// directions. This is the semantic standardization-apart theorem; freshness
/// of the chosen IDs is an executable syntactic side condition for the caller.
proof fn standardization_apart_preserves_clause_validity<D>(
    clause: Clause,
    renaming: Substitution,
    inverse: Substitution,
    interp: Interpretation<D>,
)
    requires
        interpretation_well_formed(interp),
        inverse_renamings(renaming, inverse),
    ensures clause_valid(substitute_clause(clause, renaming), interp)
        == clause_valid(clause, interp)
{
    if clause_valid(clause, interp) {
        clause_valid_after_substitution(clause, renaming, interp);
    } else {
        assert(!clause_valid(clause, interp));
    }

    assert(clause_valid(substitute_clause(clause, renaming), interp)
        ==> clause_valid(clause, interp)) by {
        if clause_valid(substitute_clause(clause, renaming), interp) {
            assert forall|valuation: Valuation<D>|
                valuation_well_formed(interp, valuation)
                    implies clause_holds(clause, interp, valuation) by {
                updated_valuation_well_formed(interp, valuation, inverse);
                assert(clause_holds(
                    substitute_clause(clause, renaming),
                    interp,
                    update_valuation(interp, valuation, inverse),
                ));
                clause_holds_after_substitution(
                    clause,
                    renaming,
                    interp,
                    update_valuation(interp, valuation, inverse),
                );
                updated_valuation_composition_identity(
                    interp,
                    valuation,
                    inverse,
                    renaming,
                );
                assert(clause_holds(clause, interp, valuation));
            }
        }
    }
}

proof fn universal_clause_instance(p: IMap<int, bool>, instance: int)
    requires forall|x: int| p[x]
    ensures p[instance]
{
    assert(p[instance]);
}

spec fn positive_clause_holds_after<D>(
    clause: Clause,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
) -> bool {
    exists|i: int| 0 <= i < clause.literals.len()
        && clause.literals[i].positive
        && atom_holds(clause.literals[i].atom, interp, valuation)
}

/// A semantic superposition instance where the ground source equality
/// `f(a)=b` rewrites `p(f(y))` in the universally closed target clause
/// `q(y) | p(f(y))`. Unification binds the target variable `y` to `a`; applying
/// that substitution to the *whole* target clause gives `q(a) | p(b)`. The
/// other target literal is instantiated too. This proves the soundness of this
/// instance, not the validity of archived c502 or of the general calculus.
proof fn target_variable_superposition_instance(
    f: IMap<int, int>,
    p: IMap<int, bool>,
    q: IMap<int, bool>,
    a: int,
    b: int,
)
    requires
        f.dom().contains(a),
        p.dom().contains(b),
        q.dom().contains(a),
        f[a] == b,
        forall|y: int| f.dom().contains(y) && q.dom().contains(y) && p.dom().contains(f[y])
            ==> q[y] || p[f[y]],
    ensures
        q[a] || p[b],
{
    assert(q[a] || p[f[a]]);
    assert(f[a] == b);
    assert(p[f[a]] == p[b]);
}

spec fn domain_unique(sigma: Substitution) -> bool {
    forall|i: int, j: int|
        #![auto]
        0 <= i < j < sigma.bindings.len() as int
            ==> sigma.bindings[i].0 != sigma.bindings[j].0
}

/// Executable mirror of the mathematical term syntax.
#[derive(PartialEq, Eq)]
pub enum ExecTerm {
    Var(u64),
    Const(u64),
    App1(u64, Box<ExecTerm>),
    App2(u64, Box<ExecTerm>, Box<ExecTerm>),
}

spec fn exec_term_depth(term: ExecTerm) -> nat
    decreases term
{
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => 0,
        ExecTerm::App1(_, child) => 1 + exec_term_depth(*child),
        ExecTerm::App2(_, left, right) => if exec_term_depth(*left) > exec_term_depth(*right) {
            1 + exec_term_depth(*left)
        } else { 1 + exec_term_depth(*right) },
    }
}

spec fn exec_atom_depth_below(atom: ExecAtom, bound: nat) -> bool {
    match atom {
        ExecAtom::Pred0(_) => true,
        ExecAtom::Pred1(_, arg) => exec_term_depth(*arg) < bound,
        ExecAtom::Pred2(_, left, right) => exec_term_depth(*left) < bound
            && exec_term_depth(*right) < bound,
        ExecAtom::Eq(left, right) => exec_term_depth(left) < bound
            && exec_term_depth(right) < bound,
    }
}

#[derive(PartialEq, Eq)]
pub struct ExecBinding {
    variable: u64,
    replacement: ExecTerm,
}

#[derive(PartialEq, Eq)]
pub enum ExecAtom {
    Pred0(u64),
    Pred1(u64, Box<ExecTerm>),
    Pred2(u64, Box<ExecTerm>, Box<ExecTerm>),
    Eq(ExecTerm, ExecTerm),
}

#[derive(PartialEq, Eq)]
pub struct ExecLiteral {
    positive: bool,
    atom: ExecAtom,
}

#[derive(PartialEq, Eq)]
pub struct ExecClause {
    literals: Vec<ExecLiteral>,
}

const MAX_ALPHA_RENAMING_SWAPS: usize = 512;

pub struct SuperpositionCertificate {
    source: ExecClause,
    target: ExecClause,
    source_freshening: Vec<ExecBinding>,
    target_freshening: Vec<ExecBinding>,
    source_equality_index: usize,
    target_literal_index: usize,
    target_argument_slot: u64,
    target_path: Vec<u64>,
    fresh_target_path: Vec<u64>,
    unifier: Vec<ExecBinding>,
    conclusion: ExecClause,
}

pub struct FirstOrderResolutionCertificate {
    left: ExecClause,
    right: ExecClause,
    left_freshening: Vec<ExecBinding>,
    right_freshening: Vec<ExecBinding>,
    unifier: Vec<ExecBinding>,
    left_pivot: usize,
    right_pivot: usize,
    conclusion: ExecClause,
}

pub struct EqualityResolutionCertificate {
    clause: ExecClause,
    pivot: usize,
    unifier: Vec<ExecBinding>,
    conclusion: ExecClause,
}

pub struct ClauseFactoringCertificate {
    clause: ExecClause,
    first: usize,
    second: usize,
    unifier: Vec<ExecBinding>,
    conclusion: ExecClause,
}

pub struct EqualityFactoringCertificate {
    clause: ExecClause,
    first: usize,
    second: usize,
    unifier: Vec<ExecBinding>,
    conclusion: ExecClause,
}

pub struct SubsumptionResolutionCertificate {
    target: ExecClause,
    active: ExecClause,
    target_pivot: usize,
    active_pivot: usize,
    active_freshening: Vec<ExecBinding>,
    unifier: Vec<ExecBinding>,
    matches: Vec<usize>,
    conclusion: ExecClause,
}

pub struct WeakeningCertificate {
    parent: ExecClause,
    inclusions: Vec<usize>,
    conclusion: ExecClause,
}

pub struct DemodulationCertificate {
    target: ExecClause,
    equality: ExecClause,
    equality_freshening: Vec<ExecBinding>,
    unifier: Vec<ExecBinding>,
    target_literal_index: usize,
    target_argument_slot: u64,
    raw_target_path: Vec<u64>,
    fresh_target_path: Vec<u64>,
    reversed: bool,
    conclusion: ExecClause,
}

pub struct InstantiationCertificate {
    parent: ExecClause,
    substitution: Vec<ExecBinding>,
    conclusion: ExecClause,
}

pub struct CondensationCertificate {
    parent: ExecClause,
    substitution: Vec<ExecBinding>,
    inclusions: Vec<usize>,
    conclusion: ExecClause,
}

#[derive(PartialEq, Eq)]
pub enum ProofNodeKind {
    Input,
    /// Exact membership at the declared position, not at an arbitrary match.
    IndexedInput(usize),
    Superposition,
    /// Positive-left/negative-right nullary-predicate resolution pivot indices.
    Resolution(usize, usize),
    /// Exact identical atom pivots, without unification or normalization.
    ExactResolution(usize, usize),
    /// Standardized first-order binary resolution with a unifier.
    FirstOrderResolution,
    /// Equality resolution (reflexivity resolution) on a negative equality literal.
    EqualityResolution,
    /// First-order clause factoring of two same-polarity literals under a unifier.
    Factoring,
    /// Equality factoring of two positive equality literals under a unifier.
    EqualityFactoring,
    /// Contextual literal elimination (subsumption resolution) of target literal by active clause.
    SubsumptionResolution,
    /// Clause weakening (superset clause conclusion).
    Weakening,
    /// Demodulation (unit equality rewriting).
    Demodulation,
    /// Clause instantiation (universal substitution instance).
    Instantiation,
    /// Clause condensation (subclause conclusion under substitution).
    Condensation,
    /// Equality reflexivity (t = t conclusion).
    Reflexivity,
    /// Equality transitivity (t1 = t3 conclusion from t1 = t2 and t2 = t3).
    Transitivity,
    /// Equality symmetry (t = s conclusion from s = t, or t != s from s != t).
    Symmetry,
    /// Law of excluded middle (P | ~P conclusion).
    ExcludedMiddle,
    /// Equality congruence (f(s) = f(t) conclusion from s = t).
    Congruence,
    /// Clause tautology (clause containing reflexive equality s = s or complementary literals A and ~A).
    Tautology,
    /// Literal-order normalization. `order[j]` selects the parent occurrence
    /// for conclusion position `j`; `inverse[i]` selects that occurrence's
    /// conclusion position. Both directions are checked to preserve duplicates.
    LiteralPermutation(Vec<usize>, Vec<usize>),
    /// Alpha-renaming and literal-order normalization. The ordered sequence of
    /// variable transpositions is bijective by construction; `order` and
    /// `inverse` are checked exactly as for LiteralPermutation.
    AlphaPermutation(Vec<(u64, u64)>, Vec<usize>, Vec<usize>),
    Unsupported,
}

spec fn supported_inference(kind: ProofNodeKind) -> bool {
    kind == ProofNodeKind::Superposition || kind is Resolution
        || kind is ExactResolution || kind == ProofNodeKind::FirstOrderResolution
        || kind == ProofNodeKind::EqualityResolution || kind == ProofNodeKind::Factoring
        || kind == ProofNodeKind::EqualityFactoring || kind == ProofNodeKind::SubsumptionResolution
        || kind == ProofNodeKind::Weakening || kind == ProofNodeKind::Demodulation
        || kind == ProofNodeKind::Instantiation || kind == ProofNodeKind::Condensation
        || kind == ProofNodeKind::Reflexivity || kind == ProofNodeKind::Transitivity
        || kind == ProofNodeKind::Symmetry || kind == ProofNodeKind::ExcludedMiddle
        || kind == ProofNodeKind::Congruence || kind == ProofNodeKind::Tautology
        || kind is LiteralPermutation || kind is AlphaPermutation
}

spec fn is_input_node(kind: ProofNodeKind) -> bool {
    kind == ProofNodeKind::Input || kind is IndexedInput
}

pub struct ProofNode {
    id: u64,
    clause: ExecClause,
    kind: ProofNodeKind,
    parents: Vec<usize>,
    step: Option<SuperpositionCertificate>,
    res_step: Option<FirstOrderResolutionCertificate>,
    eq_step: Option<EqualityResolutionCertificate>,
    fact_step: Option<ClauseFactoringCertificate>,
    eq_fact_step: Option<EqualityFactoringCertificate>,
    sub_step: Option<SubsumptionResolutionCertificate>,
    weaken_step: Option<WeakeningCertificate>,
    demod_step: Option<DemodulationCertificate>,
    inst_step: Option<InstantiationCertificate>,
    cond_step: Option<CondensationCertificate>,
}

pub struct ProofDag {
    nodes: Vec<ProofNode>,
    input_clauses: Vec<ExecClause>,
    root: usize,
}

#[derive(PartialEq, Eq)]
pub enum DagVerdict {
    Certified,
    Inconclusive,
    Rejected,
    Unknown,
}

/// A checked node has earlier parents and either an exact input witness or a
/// semantic local-step contract. No Boolean supplied by the proof is trusted.
spec fn validated_dag_node<D>(dag: ProofDag, i: int) -> bool {
    0 <= i < dag.nodes@.len()
        && (forall|j: int| 0 <= j < dag.nodes@[i].parents@.len()
            ==> dag.nodes@[i].parents@[j] < i)
        && (is_input_node(dag.nodes@[i].kind)
                && dag.nodes@[i].parents@.len() == 0
                && input_leaf_is_validated(dag.nodes@[i], dag.input_clauses@)
            || supported_inference(dag.nodes@[i].kind)
                && (forall|interp: Interpretation<D>| interpretation_well_formed(interp)
                    ==> local_node_entails_from_parents(dag.nodes@[i], dag.nodes@, interp)))
}

spec fn dag_inputs_unsatisfiable<D>(dag: ProofDag) -> bool {
    !exists|interp: Interpretation<D>| interpretation_well_formed(interp)
        && (forall|i: int| 0 <= i < dag.input_clauses@.len()
            ==> clause_valid(view_clause(dag.input_clauses@[i]), interp))
}

spec fn node_parent_clauses_hold<D>(
    node: ProofNode,
    nodes: Seq<ProofNode>,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
) -> bool {
    forall|j: int| 0 <= j < node.parents@.len()
        ==> clause_holds(view_clause(nodes[node.parents@[j] as int].clause), interp, valuation)
}

/// Inference consumes universally closed parents, not their truth at just one
/// valuation: a supplied substitution can change the valuation at which a
/// parent must hold.
spec fn local_node_entails_from_parents<D>(node: ProofNode, nodes: Seq<ProofNode>,
    interp: Interpretation<D>) -> bool {
    (forall|j: int| 0 <= j < node.parents@.len()
        ==> clause_valid(view_clause(nodes[node.parents@[j] as int].clause), interp))
        ==> clause_valid(view_clause(node.clause), interp)
}

spec fn input_leaf_is_validated(node: ProofNode, inputs: Seq<ExecClause>) -> bool {
    match node.kind {
        ProofNodeKind::IndexedInput(index) => (index as int) < inputs.len()
            && clause_equal(view_clause(node.clause), view_clause(inputs[index as int])),
        _ => exists|i: int| 0 <= i < inputs.len()
            && clause_equal(view_clause(node.clause), view_clause(inputs[i])),
    }
}

spec fn empty_clause(clause: Clause) -> bool {
    clause.literals.len() == 0
}

spec fn dag_proves_empty(dag: ProofDag) -> bool {
    dag.nodes.len() > 0
        && dag.root < dag.nodes.len()
        && empty_clause(view_clause(dag.nodes@[dag.root as int].clause))
}

proof fn proof_dag_nodes_follow_from_local_rule_soundness<D>(
    nodes: Seq<ProofNode>,
    inputs: Seq<ExecClause>,
    interp: Interpretation<D>,
    count: nat,
)
    requires
        interpretation_well_formed(interp),
        count <= nodes.len(),
        forall|i: int| 0 <= i < count as int
            ==> (is_input_node(nodes[i].kind)
                    && input_leaf_is_validated(nodes[i], inputs)
                || supported_inference(nodes[i].kind)
                    && local_node_entails_from_parents(nodes[i], nodes, interp)),
        forall|i: int, j: int| 0 <= i < count as int
            && 0 <= j < nodes[i].parents@.len()
            ==> nodes[i].parents@[j] < i as usize,
        forall|i: int| 0 <= i < inputs.len()
            ==> clause_valid(view_clause(inputs[i]), interp),
    ensures forall|i: int| 0 <= i < count as int
        ==> clause_valid(view_clause(nodes[i].clause), interp)
    decreases count
{
    if count == 0 {
    } else {
        proof_dag_nodes_follow_from_local_rule_soundness(nodes, inputs, interp, (count - 1) as nat);
        let last = count - 1;
        let node = nodes[last as int];
        if is_input_node(node.kind) {
            assert(input_leaf_is_validated(node, inputs));
            let input_index = match node.kind {
                ProofNodeKind::IndexedInput(index) => index as int,
                _ => choose|k: int| 0 <= k < inputs.len()
                    && clause_equal(view_clause(node.clause), view_clause(inputs[k])),
            };
            assert forall|valuation: Valuation<D>|
                valuation_well_formed(interp, valuation)
                    implies clause_holds(view_clause(node.clause), interp, valuation) by {
                assert(clause_holds(view_clause(inputs[input_index]), interp, valuation));
            }
        } else {
            assert(supported_inference(node.kind));
            assert forall|j: int| 0 <= j < node.parents@.len()
                implies clause_valid(view_clause(nodes[node.parents@[j] as int].clause),
                    interp) by {
                let parent = node.parents@[j] as int;
                assert(parent < last as int);
            }
            assert forall|valuation: Valuation<D>|
                valuation_well_formed(interp, valuation)
                    implies clause_holds(view_clause(node.clause), interp, valuation) by {
                assert forall|j: int| 0 <= j < node.parents@.len()
                    implies clause_holds(view_clause(nodes[node.parents@[j] as int].clause),
                        interp, valuation) by {
                    let parent = node.parents@[j] as int;
                    assert(parent < last as int);
                    assert(clause_valid(view_clause(nodes[parent].clause), interp));
                    assert(clause_holds(view_clause(nodes[parent].clause), interp, valuation));
                }
                assert(local_node_entails_from_parents(node, nodes, interp));
            }
        }
    }
}

proof fn certified_empty_dag_implies_unsatisfiable<D>(
    nodes: Seq<ProofNode>,
    inputs: Seq<ExecClause>,
    interp: Interpretation<D>,
    root: nat,
)
    requires
        interpretation_well_formed(interp),
        root < nodes.len(),
        empty_clause(view_clause(nodes[root as int].clause)),
        forall|i: int| 0 <= i <= root as int
            ==> (is_input_node(nodes[i].kind)
                    && input_leaf_is_validated(nodes[i], inputs)
                || supported_inference(nodes[i].kind)
                    && local_node_entails_from_parents(nodes[i], nodes, interp)),
        forall|i: int, j: int| 0 <= i <= root as int
            && 0 <= j < nodes[i].parents@.len()
            ==> nodes[i].parents@[j] < i as usize,
        forall|i: int| 0 <= i < inputs.len()
            ==> clause_valid(view_clause(inputs[i]), interp),
    ensures !exists|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        && forall|i: int| 0 <= i < inputs.len()
            ==> clause_holds(view_clause(inputs[i]), interp, valuation)
{
    proof_dag_nodes_follow_from_local_rule_soundness(nodes, inputs, interp, root + 1);
    assert(clause_valid(view_clause(nodes[root as int].clause), interp));
    assert forall|valuation: Valuation<D>|
        valuation_well_formed(interp, valuation)
            && forall|i: int| 0 <= i < inputs.len()
                ==> clause_holds(view_clause(inputs[i]), interp, valuation)
        implies false by {
        assert(!clause_holds(view_clause(nodes[root as int].clause), interp, valuation));
    }
}

pub struct Freshening {
    bindings: Vec<ExecBinding>,
}

pub struct VariableBudget {
    visited: usize,
    limit: usize,
}

pub struct FreshenResult {
    freshened: ExecClause,
    mapping: Vec<ExecBinding>,
}

spec fn view(term: ExecTerm) -> Term
    decreases term
{
    match term {
        ExecTerm::Var(v) => Term::Var(v),
        ExecTerm::Const(c) => Term::Const(c),
        ExecTerm::App1(f, child) => Term::App1(f, Box::new(view(*child))),
        ExecTerm::App2(f, left, right) => Term::App2(
            f,
            Box::new(view(*left)),
            Box::new(view(*right)),
        ),
    }
}

spec fn view_atom(atom: ExecAtom) -> Atom
    decreases atom
{
    match atom {
        ExecAtom::Pred0(p) => Atom::Pred0(p),
        ExecAtom::Pred1(p, arg) => Atom::Pred1(p, Box::new(view(*arg))),
        ExecAtom::Pred2(p, left, right) =>
            Atom::Pred2(p, Box::new(view(*left)), Box::new(view(*right))),
        ExecAtom::Eq(left, right) => Atom::Eq(view(left), view(right)),
    }
}

spec fn view_literal(literal: ExecLiteral) -> Literal {
    Literal { positive: literal.positive, atom: view_atom(literal.atom) }
}

spec fn view_clause(clause: ExecClause) -> Clause {
    Clause {
        literals: clause.literals@.map(|_i: int, literal: ExecLiteral| view_literal(literal)),
    }
}

spec fn exec_term_variables(term: ExecTerm) -> Set<u64>
    decreases term
{
    match term {
        ExecTerm::Var(v) => Set::empty().insert(v),
        ExecTerm::Const(_) => Set::empty(),
        ExecTerm::App1(_, child) => exec_term_variables(*child),
        ExecTerm::App2(_, left, right) =>
            exec_term_variables(*left).union(exec_term_variables(*right)),
    }
}

spec fn variables_subset(term: ExecTerm, variables: Seq<u64>) -> bool {
    forall|v: u64| exec_term_variables(term).contains(v) ==> variables.contains(v)
}

spec fn exec_term_node_count(term: ExecTerm) -> nat
    decreases term
{
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => 1,
        ExecTerm::App1(_, child) => 1 + exec_term_node_count(*child),
        ExecTerm::App2(_, left, right) => 1 + exec_term_node_count(*left)
            + exec_term_node_count(*right),
    }
}

spec fn exec_clause_node_count(clause: ExecClause) -> nat {
    clause.literals@.len() as nat
}

spec fn exec_atom_variables(atom: ExecAtom) -> Set<u64>
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => Set::empty(),
        ExecAtom::Pred1(_, arg) => exec_term_variables(*arg),
        ExecAtom::Pred2(_, left, right) =>
            exec_term_variables(*left).union(exec_term_variables(*right)),
        ExecAtom::Eq(left, right) =>
            exec_term_variables(left).union(exec_term_variables(right)),
    }
}

spec fn term_clause_view_contains(clause: ExecClause, v: u64) -> bool {
    exists|i: int| 0 <= i < clause.literals@.len()
        && literal_variables(view_literal(clause.literals@[i])).contains(v)
}

spec fn exec_clause_variables(clause: ExecClause) -> Set<u64> {
    exec_clause_variables_from_view(clause)
}

spec fn clause_collection_exact(clause: ExecClause, variables: Seq<u64>) -> bool {
    (forall|v: u64| term_clause_view_contains(clause, v) ==> variables.contains(v))
        && (forall|v: u64| variables.contains(v) ==> term_clause_view_contains(clause, v))
}

spec fn exec_clause_variables_from_view(clause: ExecClause) -> Set<u64> {
    Set::new(|v: u64| term_clause_view_contains(clause, v)).unwrap()
}

spec fn clause_variable_sequence_view(clause: ExecClause) -> Seq<u64> {
    Set::new(|v: u64| term_clause_view_contains(clause, v)).unwrap().to_seq()
}

proof fn term_variable_view(term: ExecTerm)
    ensures term_variables(view(term)) == exec_term_variables(term)
    decreases term
{
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => {},
        ExecTerm::App1(_, child) => term_variable_view(*child),
        ExecTerm::App2(_, left, right) => {
            term_variable_view(*left);
            term_variable_view(*right);
        },
    }
}

proof fn atom_variable_view(atom: ExecAtom)
    ensures atom_variables(view_atom(atom)) == exec_atom_variables(atom)
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => {},
        ExecAtom::Pred1(_, arg) => term_variable_view(*arg),
        ExecAtom::Pred2(_, left, right) => {
            term_variable_view(*left);
            term_variable_view(*right);
        },
        ExecAtom::Eq(left, right) => {
            term_variable_view(left);
            term_variable_view(right);
        },
    }
}

proof fn literal_variable_view(literal: ExecLiteral)
    ensures literal_variables(view_literal(literal)) == exec_atom_variables(literal.atom)
{
    atom_variable_view(literal.atom);
}

proof fn atom_variable_membership_view(atom: ExecAtom, variable: u64)
    requires exec_atom_variables(atom).contains(variable)
    ensures literal_variables(view_literal(ExecLiteral { positive: true, atom })).contains(variable)
{
    atom_variable_view(atom);
}

proof fn clause_variable_view(clause: ExecClause)
{}

proof fn freshening_maps_clause_variables(
    clause: ExecClause,
    variables: Seq<u64>,
    sigma: Substitution,
    avoid: Seq<u64>,
)
    requires
        clause_collection_exact(clause, variables),
        freshening_sequence_valid(variables, avoid, sigma),
    ensures forall|v: u64| term_clause_view_contains(clause, v)
        && #[trigger] variables.contains(v)
        ==> exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh))
{
    assert forall|v: u64| term_clause_view_contains(clause, v)
        && #[trigger] variables.contains(v)
        && #[trigger] freshening_sequence_valid(variables, avoid, sigma)
        implies exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh)) by {
        assert(variables.contains(v)) by { reveal(clause_collection_exact); }
        let i = choose|i: int| 0 <= i < variables.len() && variables[i] == v;
        let fresh = renamed_variable(sigma, variables[i]).unwrap();
        reveal(renamed_variable);
        assert(lookup(sigma, v) == Some(Term::Var(fresh)));
    }
}

proof fn freshening_maps_selected_literal(
    clause: ExecClause,
    literal_index: int,
    variables: Seq<u64>,
    bindings: Seq<ExecBinding>,
)
    requires
        0 <= literal_index < clause.literals@.len(),
        clause_collection_exact(clause, variables),
        freshening_images_are_variable(bindings, variables),
        forall|v: u64| term_clause_view_contains(clause, v)
            && #[trigger] variables.contains(v)
            ==> exists|fresh: u64| lookup(view_subst(bindings), v) == Some(Term::Var(fresh)),
    ensures forall|v: u64|
        literal_variables(view_literal(clause.literals@[literal_index])).contains(v)
        ==> exists|fresh: u64| lookup(view_subst(bindings), v) == Some(Term::Var(fresh))
{
    assert forall|v: u64|
        literal_variables(view_literal(clause.literals@[literal_index])).contains(v)
        implies exists|fresh: u64|
            lookup(view_subst(bindings), v) == Some(Term::Var(fresh)) by {
        selected_literal_variables_are_clause_variables(clause, literal_index, v);
        assert(variables.contains(v)) by { reveal(clause_collection_exact); }
        assert(term_clause_view_contains(clause, v));
        assert(variables.contains(v));
        assert(exists|fresh: u64|
            lookup(view_subst(bindings), v) == Some(Term::Var(fresh)));
    }
}

proof fn selected_literal_variables_are_subset_of_clause_variables(
    clause: ExecClause,
    literal_index: int,
    variable: u64,
)
    requires
        0 <= literal_index < clause.literals@.len(),
        literal_variables(view_literal(clause.literals@[literal_index])).contains(variable),
    ensures term_clause_view_contains(clause, variable)
{}

proof fn clause_variables_cover_exec_variables(clause: ExecClause, variables: Seq<u64>)
    requires clause_collection_exact(clause, variables)
    ensures exec_clause_variables(clause) == exec_clause_variables_from_view(clause)
{}

spec fn renamed_variable(sigma: Substitution, variable: u64) -> Option<u64> {
    match lookup(sigma, variable) {
        Some(Term::Var(v)) => Some(v),
        _ => None,
    }
}

spec fn finite_renaming_injective(sigma: Substitution) -> bool {
    forall|x: u64, y: u64| x != y
        && lookup(sigma, x).is_some()
        && lookup(sigma, y).is_some()
        ==> renamed_variable(sigma, x) != renamed_variable(sigma, y)
}

spec fn renames_variables_only_on(sigma: Substitution, variables: Set<u64>) -> bool {
    forall|v: u64| variables.contains(v)
        ==> exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh))
}

spec fn sets_disjoint(left: Set<u64>, right: Set<u64>) -> bool {
    forall|v: u64| left.contains(v) ==> !right.contains(v)
}

spec fn freshening_valid(
    variables: Set<u64>,
    sigma: Substitution,
    avoid: Set<u64>,
) -> bool {
    domain_unique(sigma)
        && finite_renaming_injective(sigma)
        && renames_variables_only_on(sigma, variables)
        && forall|v: u64| variables.contains(v)
            ==> renamed_variable(sigma, v).is_some()
        && forall|v: u64| variables.contains(v)
            ==> !avoid.contains(renamed_variable(sigma, v).unwrap())
}

spec fn freshening_sequence_valid(
    variables: Seq<u64>,
    avoid: Seq<u64>,
    sigma: Substitution,
) -> bool {
    domain_unique(sigma)
        && forall|i: int| 0 <= i < variables.len()
            ==> #[trigger] renamed_variable(sigma, variables[i]).is_some()
                && exists|fresh: u64|
                    lookup(sigma, variables[i]) == Some(Term::Var(fresh))
                && !avoid.contains(renamed_variable(sigma, variables[i]).unwrap())
        && forall|i: int, j: int| 0 <= i < j < variables.len()
            && variables[i] != variables[j]
            ==> exists|fresh_i: u64, fresh_j: u64|
                lookup(sigma, variables[i]) == Some(Term::Var(fresh_i))
                && lookup(sigma, variables[j]) == Some(Term::Var(fresh_j))
                && fresh_i != fresh_j
}

spec fn freshening_images_are_variable(bindings: Seq<ExecBinding>, variables: Seq<u64>) -> bool {
    forall|i: int| 0 <= i < variables.len()
        ==> renamed_variable(view_subst(bindings), variables[i]).is_some()
}

proof fn renaming_images_cover_clause_variables(
    clause: ExecClause,
    variables: Seq<u64>,
    bindings: Seq<ExecBinding>,
    variable: u64,
)
    requires
        clause_collection_exact(clause, variables),
        term_clause_view_contains(clause, variable),
        freshening_images_are_variable(bindings, variables),
    ensures exists|fresh: u64|
        lookup(view_subst(bindings), variable) == Some(Term::Var(fresh))
{
    assert(variables.contains(variable)) by { reveal(clause_collection_exact); }
    let index = choose|i: int| 0 <= i < variables.len() && variables[i] == variable;
    assert(renamed_variable(view_subst(bindings), variables[index]).is_some());
    let fresh = renamed_variable(view_subst(bindings), variable).unwrap();
    reveal(renamed_variable);
    assert(lookup(view_subst(bindings), variable) == Some(Term::Var(fresh)));
}

proof fn collected_renaming_covers_selected_literal(
    clause: ExecClause,
    variables: Seq<u64>,
    bindings: Seq<ExecBinding>,
    literal_index: int,
)
    requires
        clause_collection_exact(clause, variables),
        freshening_images_are_variable(bindings, variables),
        0 <= literal_index < clause.literals@.len(),
    ensures renames_variables_on(
        view_subst(bindings), literal_variables(view_literal(clause.literals@[literal_index])),
    )
{
    assert forall|v: u64|
        literal_variables(view_literal(clause.literals@[literal_index])).contains(v)
        implies exists|fresh: u64| lookup(view_subst(bindings), v) == Some(Term::Var(fresh)) by {
        assert(term_clause_view_contains(clause, v));
        renaming_images_cover_clause_variables(clause, variables, bindings, v);
    }
}

proof fn freshening_maps_variables_in_selected_literal(
    clause: ExecClause,
    literal_index: int,
    variables: Seq<u64>,
    bindings: Seq<ExecBinding>,
)
    requires
        0 <= literal_index < clause.literals@.len(),
        clause_collection_exact(clause, variables),
        freshening_images_are_variable(bindings, variables),
    ensures forall|v: u64|
        literal_variables(view_literal(clause.literals@[literal_index])).contains(v)
            ==> exists|fresh: u64|
                lookup(view_subst(bindings), v) == Some(Term::Var(fresh))
{
    assert forall|v: u64|
        literal_variables(view_literal(clause.literals@[literal_index])).contains(v)
        implies exists|fresh: u64|
            lookup(view_subst(bindings), v) == Some(Term::Var(fresh)) by {
        assert(term_clause_view_contains(clause, v)) by {
            clause_variable_view(clause);
            reveal(term_clause_view_contains);
        }
        assert(variables.contains(v));
        assert(renamed_variable(view_subst(bindings), v).is_some());
        let fresh = renamed_variable(view_subst(bindings), v).unwrap();
        reveal(renamed_variable);
        assert(lookup(view_subst(bindings), v) == Some(Term::Var(fresh)));
    }
}

spec fn mapped_variable_set(variables: Set<u64>, sigma: Substitution) -> Set<u64> {
    Set::new(|fresh: u64| exists|source: u64|
        variables.contains(source) && renamed_variable(sigma, source) == Some(fresh)).unwrap()
}

spec fn standardized_apart_valid(left: ExecClause, right: ExecClause, sigma_left: Substitution,
    sigma_right: Substitution) -> bool
{
    freshening_valid(exec_clause_variables(left), sigma_left, exec_clause_variables(right))
        && freshening_valid(exec_clause_variables(right), sigma_right,
            mapped_variable_set(exec_clause_variables(left), sigma_left))
        && sets_disjoint(
            mapped_variable_set(exec_clause_variables(left), sigma_left),
            mapped_variable_set(exec_clause_variables(right), sigma_right),
        )
}

spec fn collection_complete(variables: Seq<u64>, expected: Set<u64>) -> bool {
    forall|v: u64| expected.contains(v) ==> variables.contains(v)
}

spec fn collection_exact(variables: Seq<u64>, expected: Set<u64>) -> bool {
    collection_complete(variables, expected)
        && forall|v: u64| variables.contains(v) ==> expected.contains(v)
}

proof fn append_keeps_set_member(values: Seq<u64>, value: u64, member: u64)
    requires values.contains(member)
    ensures values.push(value).contains(member)
{
    assert(exists|i: int| 0 <= i < values.len() && values[i] == member);
    let i = choose|i: int| 0 <= i < values.len() && values[i] == member;
    assert(i < values.push(value).len());
    assert(values.push(value)[i] == member);
}

proof fn set_member_to_exec_seq(values: &Vec<u64>, member: u64)
    requires values@.contains(member)
    ensures exists|i: int| 0 <= i < values@.len() && values@[i] == member
{}

proof fn add_variable_keeps_old_members(values: Seq<u64>, variable: u64, member: u64)
    requires values.contains(member)
    ensures values.contains(variable)
        || values.push(variable).contains(member)
{
    if values.contains(variable) {
        assert(values.contains(variable));
    } else {
        append_keeps_set_member(values, variable, member);
    }
}

fn contains_u64(values: &Vec<u64>, needle: u64) -> (found: bool)
    ensures found == values@.contains(needle)
{
    let mut i: usize = 0;
    while i < values.len()
        invariant
            i <= values.len(),
            forall|k: int| 0 <= k < i as int ==> values@[k] != needle,
        decreases values.len() - i
    {
        if values[i] == needle {
            assert(values@.contains(needle));
            return true;
        }
        assert(values@[i as int] != needle);
        i += 1;
    }
    assert forall|k: int| 0 <= k < values@.len() implies values@[k] != needle by {
        assert(k < i as int);
    }
    assert(!values@.contains(needle));
    false
}

fn contains_u64_with_work(
    values: &Vec<u64>,
    needle: u64,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == values@.contains(needle),
{
    let mut i: usize = 0;
    while i < values.len()
        invariant i <= values.len(),
            *work <= work_limit,
            forall|k: int| 0 <= k < i as int ==> values@[k] != needle,
        decreases values.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        if values[i] == needle {
            assert(values@.contains(needle));
            return Some(true);
        }
        assert(values@[i as int] != needle);
        i += 1;
    }
    assert forall|k: int| 0 <= k < values@.len() implies values@[k] != needle by {
        assert(k < i as int);
    }
    assert(!values@.contains(needle));
    Some(false)
}

fn term_contains_variable(term: &ExecTerm, variable: u64) -> (found: bool)
    ensures found == exec_term_variables(*term).contains(variable)
    decreases term
{
    match term {
        ExecTerm::Var(v) => *v == variable,
        ExecTerm::Const(_) => false,
        ExecTerm::App1(_, child) => term_contains_variable(child, variable),
        ExecTerm::App2(_, left, right) =>
            term_contains_variable(left, variable) || term_contains_variable(right, variable),
    }
}

fn atom_contains_variable(atom: &ExecAtom, variable: u64) -> (found: bool)
    ensures found == exec_atom_variables(*atom).contains(variable)
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => false,
        ExecAtom::Pred1(_, arg) => term_contains_variable(arg, variable),
        ExecAtom::Pred2(_, left, right) =>
            term_contains_variable(left, variable) || term_contains_variable(right, variable),
        ExecAtom::Eq(left, right) =>
            term_contains_variable(left, variable) || term_contains_variable(right, variable),
    }
}

fn clause_view_contains_variable(clause: &ExecClause, variable: u64) -> (found: bool)
    ensures found == term_clause_view_contains(*clause, variable)
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            forall|j: int| 0 <= j < i as int
                ==> !literal_variables(view_literal(clause.literals@[j])).contains(variable)
        decreases clause.literals.len() - i
    {
        let current = &clause.literals[i];
        if atom_contains_variable(&current.atom, variable) {
            assert(literal_variables(view_literal(*current)).contains(variable)) by {
                literal_variable_view(*current);
            }
            assert(term_clause_view_contains(*clause, variable));
            return true;
        }
        assert(!literal_variables(view_literal(*current)).contains(variable)) by {
            literal_variable_view(*current);
        }
        i += 1;
    }
    false
}

fn term_contains_variable_with_work(
    term: &ExecTerm,
    variable: u64,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == exec_term_variables(*term).contains(variable),
    decreases term
{
    if !consume_work(work, work_limit) { return None; }
    match term {
        ExecTerm::Var(v) => Some(*v == variable),
        ExecTerm::Const(_) => Some(false),
        ExecTerm::App1(_, child) =>
            term_contains_variable_with_work(child, variable, work, work_limit),
        ExecTerm::App2(_, left, right) => {
            let Some(left_contains) = term_contains_variable_with_work(
                left, variable, work, work_limit,
            ) else { return None; };
            if left_contains {
                Some(true)
            } else {
                term_contains_variable_with_work(right, variable, work, work_limit)
            }
        },
    }
}

fn atom_contains_variable_with_work(
    atom: &ExecAtom,
    variable: u64,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == exec_atom_variables(*atom).contains(variable),
    decreases atom
{
    if !consume_work(work, work_limit) { return None; }
    match atom {
        ExecAtom::Pred0(_) => Some(false),
        ExecAtom::Pred1(_, arg) =>
            term_contains_variable_with_work(arg, variable, work, work_limit),
        ExecAtom::Pred2(_, left, right) => {
            let Some(left_contains) = term_contains_variable_with_work(
                left, variable, work, work_limit,
            ) else { return None; };
            if left_contains {
                Some(true)
            } else {
                term_contains_variable_with_work(right, variable, work, work_limit)
            }
        },
        ExecAtom::Eq(left, right) => {
            let Some(left_contains) = term_contains_variable_with_work(
                left, variable, work, work_limit,
            ) else { return None; };
            if left_contains {
                Some(true)
            } else {
                term_contains_variable_with_work(right, variable, work, work_limit)
            }
        },
    }
}

fn clause_view_contains_variable_with_work(
    clause: &ExecClause,
    variable: u64,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == term_clause_view_contains(*clause, variable),
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < i as int
                ==> !literal_variables(view_literal(clause.literals@[j])).contains(variable),
        decreases clause.literals.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        let current = &clause.literals[i];
        let Some(found) = atom_contains_variable_with_work(
            &current.atom, variable, work, work_limit,
        ) else { return None; };
        if found {
            assert(literal_variables(view_literal(*current)).contains(variable)) by {
                literal_variable_view(*current);
            }
            assert(term_clause_view_contains(*clause, variable));
            return Some(true);
        }
        assert(!literal_variables(view_literal(*current)).contains(variable)) by {
            literal_variable_view(*current);
        }
        i += 1;
    }
    assert forall|j: int| 0 <= j < clause.literals@.len()
        implies !literal_variables(view_literal(clause.literals@[j])).contains(variable) by {
        assert(j < i as int);
    }
    assert(!term_clause_view_contains(*clause, variable));
    Some(false)
}

fn term_variables_covered(term: &ExecTerm, variables: &Vec<u64>) -> (covered: bool)
    ensures covered == variables_subset(*term, variables@)
    decreases term
{
    match term {
        ExecTerm::Var(v) => contains_u64(variables, *v),
        ExecTerm::Const(_) => true,
        ExecTerm::App1(_, child) => term_variables_covered(child, variables),
        ExecTerm::App2(_, left, right) =>
            term_variables_covered(left, variables) && term_variables_covered(right, variables),
    }
}

fn atom_variables_covered(atom: &ExecAtom, variables: &Vec<u64>) -> (covered: bool)
    ensures covered == forall|v: u64| exec_atom_variables(*atom).contains(v)
        ==> variables@.contains(v)
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => true,
        ExecAtom::Pred1(_, arg) => term_variables_covered(arg, variables),
        ExecAtom::Pred2(_, left, right) =>
            term_variables_covered(left, variables) && term_variables_covered(right, variables),
        ExecAtom::Eq(left, right) =>
            term_variables_covered(left, variables) && term_variables_covered(right, variables),
    }
}

fn literal_variables_covered(literal: &ExecLiteral, variables: &Vec<u64>) -> (covered: bool)
    ensures covered == forall|v: u64| exec_atom_variables(literal.atom).contains(v)
        ==> variables@.contains(v)
{
    atom_variables_covered(&literal.atom, variables)
}

fn clause_variables_covered(clause: &ExecClause, variables: &Vec<u64>) -> (covered: bool)
    ensures covered ==> forall|v: u64| term_clause_view_contains(*clause, v)
        ==> variables@.contains(v)
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            forall|v: u64, j: int| 0 <= j < i as int
                && #[trigger] exec_atom_variables(clause.literals@[j].atom).contains(v)
                ==> variables@.contains(v)
        decreases clause.literals.len() - i
    {
        let lit_covered = literal_variables_covered(&clause.literals[i], variables);
        if !lit_covered { return false; }
        assert forall|v: u64|
            exec_atom_variables(clause.literals@[i as int].atom).contains(v)
        implies variables@.contains(v) by {
            assert(lit_covered);
        }
        i += 1;
    }
    assert(i == clause.literals.len());
    assert forall|v: u64| term_clause_view_contains(*clause, v)
        implies variables@.contains(v) by {
        let literal_index = choose|j: int| 0 <= j < clause.literals@.len()
            && literal_variables(view_literal(clause.literals@[j])).contains(v);
        assert(literal_variables(view_literal(clause.literals@[literal_index]))
            == exec_atom_variables(clause.literals@[literal_index].atom)) by {
            literal_variable_view(clause.literals@[literal_index]);
        }
        assert(exec_atom_variables(clause.literals@[literal_index].atom).contains(v));
        assert(variables@.contains(v));
    }
    true
}

fn term_variables_covered_with_work(
    term: &ExecTerm,
    variables: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == variables_subset(*term, variables@),
    decreases term
{
    if !consume_work(work, work_limit) { return None; }
    match term {
        ExecTerm::Var(v) => contains_u64_with_work(variables, *v, work, work_limit),
        ExecTerm::Const(_) => Some(true),
        ExecTerm::App1(_, child) =>
            term_variables_covered_with_work(child, variables, work, work_limit),
        ExecTerm::App2(_, left, right) => {
            let Some(left_covered) = term_variables_covered_with_work(
                left, variables, work, work_limit,
            ) else { return None; };
            if !left_covered {
                Some(false)
            } else {
                term_variables_covered_with_work(right, variables, work, work_limit)
            }
        },
    }
}

fn atom_variables_covered_with_work(
    atom: &ExecAtom,
    variables: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (forall|v: u64|
            exec_atom_variables(*atom).contains(v) ==> variables@.contains(v)),
    decreases atom
{
    if !consume_work(work, work_limit) { return None; }
    match atom {
        ExecAtom::Pred0(_) => Some(true),
        ExecAtom::Pred1(_, arg) =>
            term_variables_covered_with_work(arg, variables, work, work_limit),
        ExecAtom::Pred2(_, left, right) => {
            let Some(left_covered) = term_variables_covered_with_work(
                left, variables, work, work_limit,
            ) else { return None; };
            if !left_covered {
                Some(false)
            } else {
                term_variables_covered_with_work(right, variables, work, work_limit)
            }
        },
        ExecAtom::Eq(left, right) => {
            let Some(left_covered) = term_variables_covered_with_work(
                left, variables, work, work_limit,
            ) else { return None; };
            if !left_covered {
                Some(false)
            } else {
                term_variables_covered_with_work(right, variables, work, work_limit)
            }
        },
    }
}

fn clause_variables_covered_with_work(
    clause: &ExecClause,
    variables: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() && result.unwrap() ==> forall|v: u64|
            term_clause_view_contains(*clause, v) ==> variables@.contains(v),
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            *work <= work_limit,
            forall|v: u64, j: int| 0 <= j < i as int
                && #[trigger] exec_atom_variables(clause.literals@[j].atom).contains(v)
                ==> variables@.contains(v),
        decreases clause.literals.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        let Some(covered) = atom_variables_covered_with_work(
            &clause.literals[i].atom, variables, work, work_limit,
        ) else { return None; };
        if !covered { return Some(false); }
        i += 1;
    }
    assert forall|v: u64| term_clause_view_contains(*clause, v)
        implies variables@.contains(v) by {
        let literal_index = choose|j: int| 0 <= j < clause.literals@.len()
            && literal_variables(view_literal(clause.literals@[j])).contains(v);
        assert(exec_atom_variables(clause.literals@[literal_index].atom).contains(v)) by {
            literal_variable_view(clause.literals@[literal_index]);
        }
    }
    Some(true)
}

proof fn selected_literal_variables_are_clause_variables(
    clause: ExecClause,
    literal_index: int,
    variable: u64,
)
    requires
        0 <= literal_index < clause.literals@.len(),
        literal_variables(view_literal(clause.literals@[literal_index])).contains(variable),
    ensures term_clause_view_contains(clause, variable)
{}

fn consume_work(work: &mut usize, limit: usize) -> (ok: bool)
    ensures
        ok ==> *final(work) == old(work) + 1,
        ok ==> old(work) < limit && *final(work) <= limit,
        !ok ==> *final(work) == *old(work),
{
    if *work >= limit { false } else { *work += 1; true }
}

fn add_variable(values: &mut Vec<u64>, variable: u64)
    ensures final(values)@.contains(variable),
        forall|v: u64| old(values)@.contains(v) ==> final(values)@.contains(v),
{
    values.push(variable);
    assert(values@ == old(values)@.push(variable));
    assert(old(values)@.len() < values@.len());
    assert(values@[old(values)@.len() as int] == variable);
    assert(values@.contains(variable));
    assert forall|v: u64| old(values)@.contains(v) implies values@.contains(v) by {
        append_keeps_set_member(old(values)@, variable, v);
    }
}

fn collect_term_variables_exec(
    term: &ExecTerm,
    variables: &mut Vec<u64>,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *old(work) <= limit,
    ensures ok ==> forall|v: u64| exec_term_variables(*term).contains(v)
            ==> final(variables)@.contains(v),
        ok ==> forall|v: u64| old(variables)@.contains(v) ==> final(variables)@.contains(v),
        *final(work) <= limit,
    decreases term
{
    match term {
        ExecTerm::Var(v) => {
            if !consume_work(work, limit) { return false; }
            add_variable(variables, *v);
            true
        },
        ExecTerm::Const(_) => consume_work(work, limit),
        ExecTerm::App1(_, child) => {
            if !consume_work(work, limit) { return false; }
            collect_term_variables_exec(child, variables, work, limit)
        },
        ExecTerm::App2(_, left, right) => {
            if !consume_work(work, limit) { return false; }
            if !collect_term_variables_exec(left, variables, work, limit) { return false; }
            if !collect_term_variables_exec(right, variables, work, limit) { return false; }
            true
        },
    }
}

fn collect_atom_variables_exec(
    atom: &ExecAtom,
    variables: &mut Vec<u64>,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *old(work) <= limit
    ensures ok ==> forall|v: u64| exec_atom_variables(*atom).contains(v)
            ==> final(variables)@.contains(v),
        ok ==> forall|v: u64| old(variables)@.contains(v)
            ==> final(variables)@.contains(v),
        *final(work) <= limit,
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => true,
        ExecAtom::Pred1(_, arg) =>
            collect_term_variables_exec(arg, variables, work, limit),
        ExecAtom::Pred2(_, left, right) =>
            collect_term_variables_exec(left, variables, work, limit)
                && collect_term_variables_exec(right, variables, work, limit),
        ExecAtom::Eq(left, right) =>
            collect_term_variables_exec(left, variables, work, limit)
                && collect_term_variables_exec(right, variables, work, limit),
    }
}

fn collect_clause_variables_exec(
    clause: &ExecClause,
    variables: &mut Vec<u64>,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *old(work) <= limit
    ensures ok ==> forall|v: u64, j: int|
            0 <= j < clause.literals@.len()
                && #[trigger] exec_atom_variables(clause.literals@[j].atom).contains(v)
            ==> final(variables)@.contains(v),
        ok ==> forall|v: u64| old(variables)@.contains(v)
            ==> final(variables)@.contains(v),
        *final(work) <= limit,
{
    if !consume_work(work, limit) { return false; }
    let mut literal_index: usize = 0;
    while literal_index < clause.literals.len()
        invariant literal_index <= clause.literals.len(),
            *work <= limit,
            forall|v: u64, j: int| 0 <= j < literal_index as int
                && #[trigger] exec_atom_variables(clause.literals@[j].atom).contains(v)
                ==> variables@.contains(v),
            forall|v: u64| old(variables)@.contains(v) ==> variables@.contains(v),
        decreases clause.literals.len() - literal_index
    {
        // Charge the clause-literal iteration as well as recursive term visits.
        if !consume_work(work, limit) { return false; }
        if !collect_atom_variables_exec(
            &clause.literals[literal_index].atom, variables, work, limit,
        ) { return false; }
        assert forall|v: u64|
            exec_atom_variables(clause.literals@[literal_index as int].atom).contains(v)
            implies variables@.contains(v) by {}
        literal_index += 1;
    }
    assert(*work <= limit);
    true
}

fn collect_clause_variables_bounded_with_work(
    clause: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<Vec<u64>>)
    requires *old(work) <= work_limit,
    ensures match result {
        Some(variables) => clause_collection_exact(*clause, variables@),
        None => true,
    },
        *final(work) <= work_limit
{
    if work_limit - *work < 8 || clause.literals.len() > 64 { return None; }
    let mut variables: Vec<u64> = Vec::new();
    if !collect_clause_variables_exec(clause, &mut variables, work, work_limit) {
        return None;
    }
    let Some(covered) = clause_variables_covered_with_work(
        clause, &variables, work, work_limit,
    ) else { return None; };
    if !covered { return None; }
    let mut i: usize = 0;
    while i < variables.len()
        invariant i <= variables.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < i as int
                ==> term_clause_view_contains(*clause, variables@[j]),
        decreases variables.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        let Some(contains) = clause_view_contains_variable_with_work(
            clause, variables[i], work, work_limit,
        ) else { return None; };
        if !contains { return None; }
        assert(term_clause_view_contains(*clause, variables@[i as int]));
        i += 1;
    }
    assert forall|v: u64| variables@.contains(v)
        implies term_clause_view_contains(*clause, v) by {
        let index = choose|j: int| 0 <= j < variables@.len() && variables@[j] == v;
        assert(index < i as int);
    }
    assert forall|v: u64| term_clause_view_contains(*clause, v)
        implies variables@.contains(v) by {
        let literal_index = choose|j: int| 0 <= j < clause.literals@.len()
            && literal_variables(view_literal(clause.literals@[j])).contains(v);
        assert(exec_atom_variables(clause.literals@[literal_index].atom).contains(v)) by {
            literal_variable_view(clause.literals@[literal_index]);
        }
        assert(variables@.contains(v));
    }
    Some(variables)
}

fn collect_clause_variables_bounded(
    clause: &ExecClause,
    work_limit: usize,
) -> (result: Option<Vec<u64>>)
    ensures match result {
        Some(variables) => clause_collection_exact(*clause, variables@),
        None => true,
    }
{
    let mut work: usize = 0;
    collect_clause_variables_bounded_with_work(clause, &mut work, work_limit)
}

fn check_freshening_with_work(
    original: &Vec<u64>,
    avoid: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (valid: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        valid ==> freshening_sequence_valid(original@, avoid@, view_subst(bindings@)),
        valid ==> freshening_images_are_variable(bindings@, original@),
        valid ==> forall|v: u64| original@.contains(v)
            ==> exists|fresh: u64|
                lookup(view_subst(bindings@), v) == Some(Term::Var(fresh))
{
    if !check_domain_unique_with_work(bindings, work, work_limit) {
        return false;
    }
    let mut i: usize = 0;
    while i < original.len()
        invariant
            i <= original.len(),
            *work <= work_limit,
            forall|k: int| 0 <= k < i as int
                && #[trigger] renamed_variable(view_subst(bindings@), original@[k]).is_some()
                ==> exists|fresh: u64|
                    lookup(view_subst(bindings@), original@[k]) == Some(Term::Var(fresh)),
            forall|k: int| 0 <= k < i as int
                && #[trigger] renamed_variable(view_subst(bindings@), original@[k]).is_some()
                ==> exists|fresh: u64|
                    lookup(view_subst(bindings@), original@[k]) == Some(Term::Var(fresh)),
            forall|k: int| 0 <= k < i as int
                ==> renamed_variable(view_subst(bindings@), original@[k]).is_some()
                    && !avoid@.contains(
                        renamed_variable(view_subst(bindings@), original@[k]).unwrap()),
            forall|k: int, l: int| 0 <= k < l < i as int
                && original@[k] != original@[l]
                ==> renamed_variable(view_subst(bindings@), original@[k])
                    != renamed_variable(view_subst(bindings@), original@[l]),
        decreases original.len() - i
    {
        if !consume_work(work, work_limit) { return false; }
        let Some(mapped) = lookup_exec_with_work(
            bindings, original[i], work, work_limit,
        ) else { return false; };
        let Some(mapped) = mapped else { return false; };
        let ExecTerm::Var(fresh) = mapped else { return false; };
        let Some(is_forbidden) = contains_u64_with_work(
            avoid, fresh, work, work_limit,
        ) else { return false; };
        if is_forbidden { return false; }
        assert(renamed_variable(view_subst(bindings@), original@[i as int]) == Some(fresh));
        assert(lookup(view_subst(bindings@), original@[i as int]) == Some(Term::Var(fresh))) by {
            reveal(renamed_variable);
        }
        assert(exists|fresh_id: u64|
            lookup(view_subst(bindings@), original@[i as int]) == Some(Term::Var(fresh_id)));
        assert(!avoid@.contains(fresh));
        let mut j: usize = 0;
        while j < i
            invariant
                j <= i, i < original.len(), *work <= work_limit,
                forall|k: int| 0 <= k < j as int && original@[k] != original@[i as int]
                    ==> renamed_variable(view_subst(bindings@), original@[k])
                        != Some(fresh),
            decreases i - j
        {
            assert(j < original.len());
            assert(i < original.len());
            if !consume_work(work, work_limit) { return false; }
            let same_source = original[j] == original[i];
            let mut diff_image = false;
            if !same_source {
                let Some(previous) = lookup_exec_with_work(
                    bindings, original[j], work, work_limit,
                ) else { return false; };
                let Some(previous) = previous else { return false; };
                let ExecTerm::Var(previous_fresh) = previous else { return false; };
                if !consume_work(work, work_limit) { return false; }
                if fresh == previous_fresh { return false; }
                diff_image = true;
                assert(renamed_variable(view_subst(bindings@), original@[j as int])
                    == Some(previous_fresh));
            }
            assert forall|k: int| 0 <= k < (j + 1) as int
                && original@[k] != original@[i as int]
                implies renamed_variable(view_subst(bindings@), original@[k])
                    != Some(fresh) by {
                if k < j as int {
                } else {
                    assert(k == j as int);
                    assert(!same_source);
                    assert(diff_image);
                }
            }
            j += 1;
        }
        assert forall|k: int| 0 <= k < i as int
            && original@[k] != original@[i as int]
            implies renamed_variable(view_subst(bindings@), original@[k])
                != renamed_variable(view_subst(bindings@), original@[i as int]) by {
            assert(renamed_variable(view_subst(bindings@), original@[i as int]) == Some(fresh));
        }
        i += 1;
    }
    assert(i == original.len());
    assert forall|k: int| 0 <= k < original@.len()
        implies renamed_variable(view_subst(bindings@), original@[k]).is_some() by {
        assert(k < i as int);
    }
    assert forall|v: u64| original@.contains(v)
        implies exists|fresh: u64|
            lookup(view_subst(bindings@), v) == Some(Term::Var(fresh)) by {
        let position = choose|k: int| 0 <= k < original@.len() && original@[k] == v;
        assert(exists|fresh: u64|
            lookup(view_subst(bindings@), original@[position]) == Some(Term::Var(fresh)));
        assert(original@[position] == v);
    }
    true
}

fn check_freshening(
    original: &Vec<u64>,
    avoid: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work_limit: usize,
) -> (valid: bool)
    ensures
        valid ==> freshening_sequence_valid(original@, avoid@, view_subst(bindings@)),
        valid ==> freshening_images_are_variable(bindings@, original@),
        valid ==> forall|v: u64| original@.contains(v)
            ==> exists|fresh: u64|
                lookup(view_subst(bindings@), v) == Some(Term::Var(fresh))
{
    let mut work: usize = 0;
    check_freshening_with_work(original, avoid, bindings, &mut work, work_limit)
}

fn freshen_clause_apart_with_work(
    clause: &ExecClause,
    variables: &Vec<u64>,
    avoid: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires clause_collection_exact(*clause, variables@),
        *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        match result {
            Some(fresh) => view_clause(fresh)
                == substitute_clause(view_clause(*clause), view_subst(bindings@))
                && (forall|v: u64| term_clause_view_contains(*clause, v)
                    ==> exists|fresh_id: u64|
                        lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id))),
            None => true,
        },
        result.is_some() ==> freshening_sequence_valid(
            variables@, avoid@, view_subst(bindings@)),
        result.is_some() ==> freshening_images_are_variable(bindings@, variables@),
        result.is_some() ==> forall|i: int| 0 <= i < clause.literals@.len()
            ==> renames_variables_on(view_subst(bindings@),
                literal_variables(view_literal(clause.literals@[i])))
{
    if !check_freshening_with_work(variables, avoid, bindings, work, work_limit) {
        return None;
    }
    assert(freshening_images_are_variable(bindings@, variables@));
    proof {
        assert forall|i: int| 0 <= i < clause.literals@.len()
            implies renames_variables_on(view_subst(bindings@),
                literal_variables(view_literal(clause.literals@[i]))) by {
            collected_renaming_covers_selected_literal(*clause, variables@, bindings@, i);
        }
    }
    let Some(fresh) = freshen_clause_with_variable_map_with_work(
        clause, variables, bindings, work, work_limit,
    ) else { return None; };
    Some(fresh)
}

fn freshen_clause_apart(
    clause: &ExecClause,
    avoid: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    ensures match result {
        Some(fresh) => view_clause(fresh)
            == substitute_clause(view_clause(*clause), view_subst(bindings@))
            && (forall|v: u64| term_clause_view_contains(*clause, v)
                ==> exists|fresh_id: u64|
                    lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id))),
        None => true,
    },
        result.is_some() ==> forall|i: int| 0 <= i < clause.literals@.len()
            ==> renames_variables_on(view_subst(bindings@),
                literal_variables(view_literal(clause.literals@[i])))
{
    let mut work: usize = 0;
    let Some(variables) = collect_clause_variables_bounded_with_work(
        clause, &mut work, work_limit,
    ) else {
        return None;
    };
    freshen_clause_apart_with_work(
        clause, &variables, avoid, bindings, &mut work, work_limit,
    )
}

fn freshen_clause_with_variable_map(
    clause: &ExecClause,
    variables: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
) -> (fresh: ExecClause)
    requires
        clause_collection_exact(*clause, variables@),
        freshening_images_are_variable(bindings@, variables@),
    ensures view_clause(fresh)
            == substitute_clause(view_clause(*clause), view_subst(bindings@)),
        forall|v: u64| term_clause_view_contains(*clause, v)
            ==> exists|fresh_id: u64|
                lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id))
{
    let fresh = substitute_clause_exec(clause, bindings);
    assert(view_clause(fresh)
        == substitute_clause(view_clause(*clause), view_subst(bindings@)));
    assert forall|v: u64| term_clause_view_contains(*clause, v)
        implies exists|fresh_id: u64|
            lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id)) by {
        renaming_images_cover_clause_variables(*clause, variables@, bindings@, v);
    }
    fresh
}

fn freshen_clause_with_variable_map_with_work(
    clause: &ExecClause,
    variables: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires clause_collection_exact(*clause, variables@),
        freshening_images_are_variable(bindings@, variables@),
        *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view_clause(result.unwrap())
            == substitute_clause(view_clause(*clause), view_subst(bindings@)),
        result.is_some() ==> forall|v: u64| term_clause_view_contains(*clause, v)
            ==> exists|fresh_id: u64|
                lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id))
{
    let Some(fresh) = substitute_clause_exec_with_work(clause, bindings, work, work_limit) else {
        return None;
    };
    assert(view_clause(fresh)
        == substitute_clause(view_clause(*clause), view_subst(bindings@)));
    assert forall|v: u64| term_clause_view_contains(*clause, v)
        implies exists|fresh_id: u64|
            lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id)) by {
        renaming_images_cover_clause_variables(*clause, variables@, bindings@, v);
    }
    Some(fresh)
}

fn freshen_clause_refines_renaming(
    clause: &ExecClause,
    avoid: &Vec<u64>,
    bindings: &Vec<ExecBinding>,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    ensures match result {
        Some(fresh) => view_clause(fresh)
            == substitute_clause(view_clause(*clause), view_subst(bindings@))
            && (forall|v: u64| term_clause_view_contains(*clause, v)
                ==> exists|fresh_id: u64|
                    lookup(view_subst(bindings@), v) == Some(Term::Var(fresh_id))),
        None => true,
    }
{
    freshen_clause_apart(clause, avoid, bindings, work_limit)
}

fn check_standardized_apart_pair(
    left: &ExecClause,
    right: &ExecClause,
    left_mapping: &Vec<ExecBinding>,
    right_mapping: &Vec<ExecBinding>,
    work_limit: usize,
) -> (valid: bool)
{
    if work_limit == 0 { return false; }
    let pair_budget = work_limit / 4;
    let Some(left_variables) = collect_clause_variables_bounded(left, work_limit) else {
        return false;
    };
    let Some(right_variables) = collect_clause_variables_bounded(right, work_limit) else {
        return false;
    };
    if !check_freshening(&left_variables, &right_variables, left_mapping, pair_budget) {
        return false;
    }
    let Some(fresh_left) = freshen_clause_apart(left, &right_variables, left_mapping, pair_budget) else {
        return false;
    };
    let mut avoid: Vec<u64> = Vec::new();
    let mut i: usize = 0;
    while i < right_variables.len()
        invariant i <= right_variables.len()
        decreases right_variables.len() - i
    {
        let value = right_variables[i];
        if !contains_u64(&avoid, value) { avoid.push(value); }
        i += 1;
    }
    let Some(fresh_left_variables) = collect_clause_variables_bounded(&fresh_left, pair_budget) else {
        return false;
    };
    let mut k: usize = 0;
    while k < fresh_left_variables.len()
        invariant k <= fresh_left_variables.len()
        decreases fresh_left_variables.len() - k
    {
        let value = fresh_left_variables[k];
        if !contains_u64(&avoid, value) { avoid.push(value); }
        k += 1;
    }
    if !check_freshening(&right_variables, &avoid, right_mapping, pair_budget) {
        return false;
    }
    let Some(fresh_right) = freshen_clause_apart(right, &avoid, right_mapping, pair_budget) else {
        return false;
    };
    let Some(fresh_right_variables) = collect_clause_variables_bounded(&fresh_right, pair_budget) else {
        return false;
    };
    let mut j: usize = 0;
    while j < fresh_right_variables.len()
        invariant j <= fresh_right_variables.len()
        decreases fresh_right_variables.len() - j
    {
        if contains_u64(&fresh_left_variables, fresh_right_variables[j]) {
            return false;
        }
        j += 1;
    }
    true
}

spec fn exec_terms_bound(term: ExecTerm, bound: nat) -> bool
    decreases term
{
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => true,
        ExecTerm::App1(_, child) => exec_terms_bound(*child, bound),
        ExecTerm::App2(_, left, right) =>
            exec_terms_bound(*left, bound) && exec_terms_bound(*right, bound),
    }
}

spec fn view_exec_position(slot: u64, path: Seq<u64>) -> (nat, TermPosition) {
    (slot as nat, view_position(path))
}

spec fn view_subst(bindings: Seq<ExecBinding>) -> Substitution {
    Substitution {
        bindings: bindings.map(|_i: int, b: ExecBinding| (b.variable, view(b.replacement))),
    }
}

spec fn apply_exec_model(term: ExecTerm, bindings: Seq<ExecBinding>) -> ExecTerm
    decreases term
{
    match term {
        ExecTerm::Var(v) => match lookup(view_subst(bindings), v) {
            Some(Term::Var(fresh)) => ExecTerm::Var(fresh),
            Some(Term::Const(c)) => ExecTerm::Const(c),
            Some(Term::App1(f, child)) => ExecTerm::App1(f, Box::new(view_to_exec(*child))),
            Some(Term::App2(f, left, right)) => ExecTerm::App2(
                f, Box::new(view_to_exec(*left)), Box::new(view_to_exec(*right)),
            ),
            None => ExecTerm::Var(v),
        },
        ExecTerm::Const(c) => ExecTerm::Const(c),
        ExecTerm::App1(f, child) => ExecTerm::App1(f,
            Box::new(apply_exec_model(*child, bindings))),
        ExecTerm::App2(f, left, right) => ExecTerm::App2(
            f,
            Box::new(apply_exec_model(*left, bindings)),
            Box::new(apply_exec_model(*right, bindings)),
        ),
    }
}

proof fn view_to_exec_roundtrip(term: Term)
    ensures view(view_to_exec(term)) == term
    decreases term
{
    match term {
        Term::Var(_) | Term::Const(_) => {},
        Term::App1(_, child) => view_to_exec_roundtrip(*child),
        Term::App2(_, left, right) => {
            view_to_exec_roundtrip(*left);
            view_to_exec_roundtrip(*right);
        },
    }
}

spec fn view_to_exec(term: Term) -> ExecTerm
    decreases term
{
    match term {
        Term::Var(v) => ExecTerm::Var(v),
        Term::Const(c) => ExecTerm::Const(c),
        Term::App1(f, child) => ExecTerm::App1(f, Box::new(view_to_exec(*child))),
        Term::App2(f, left, right) => ExecTerm::App2(
            f, Box::new(view_to_exec(*left)), Box::new(view_to_exec(*right)),
        ),
    }
}

spec fn view_position(path: Seq<u64>) -> TermPosition {
    TermPosition { path: path.map(|_i: int, child: u64| child as nat) }
}

/// Bounded-by-input executable traversal for an explicit term-tree path. An
/// invalid child index, a path continuing below a variable/constant, or a
/// depth beyond the path returns `None` rather than accepting a partial walk.
fn subterm_at_exec(term: &ExecTerm, path: &Vec<u64>, depth: usize) -> (result: Option<ExecTerm>)
    requires depth <= path.len()
    ensures match result {
        Some(found) => term_at_position(view(*term), view_position(path@), depth as nat)
            == Some(view(found)),
        None => term_at_position(view(*term), view_position(path@), depth as nat) == None,
    },
        result.is_some() == term_at_position(view(*term), view_position(path@), depth as nat).is_some()
    decreases term
{
    if depth == path.len() {
        return Some(copy_term(term));
    }
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => None,
        ExecTerm::App1(_, child) => {
            if path[depth] == 0 {
                subterm_at_exec(child, path, depth + 1)
            } else {
                None
            }
        },
        ExecTerm::App2(_, left, right) => {
            if path[depth] == 0 {
                subterm_at_exec(left, path, depth + 1)
            } else if path[depth] == 1 {
                subterm_at_exec(right, path, depth + 1)
            } else {
                None
            }
        },
    }
}

/// Executable replacement at an explicit position. The returned term refines
/// the mathematical replay operation; all malformed paths fail closed.
fn replace_at_exec(
    term: &ExecTerm,
    path: &Vec<u64>,
    replacement: &ExecTerm,
    depth: usize,
) -> (result: Option<ExecTerm>)
    requires depth <= path.len()
    ensures match result {
        Some(replaced) => replace_at_position(
            view(*term), view_position(path@), view(*replacement), depth as nat,
        ) == Some(view(replaced)),
        None => replace_at_position(
            view(*term), view_position(path@), view(*replacement), depth as nat,
        ) == None,
    },
        result.is_some() == replace_at_position(
            view(*term), view_position(path@), view(*replacement), depth as nat,
        ).is_some()
    decreases term
{
    if depth == path.len() {
        return Some(copy_term(replacement));
    }
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => None,
        ExecTerm::App1(f, child) => {
            if path[depth] == 0 {
                match replace_at_exec(child, path, replacement, depth + 1) {
                    Some(child2) => Some(ExecTerm::App1(*f, Box::new(child2))),
                    None => None,
                }
            } else {
                None
            }
        },
        ExecTerm::App2(f, left, right) => {
            if path[depth] == 0 {
                match replace_at_exec(left, path, replacement, depth + 1) {
                    Some(left2) => Some(ExecTerm::App2(*f, Box::new(left2),
                        Box::new(copy_term(right)))),
                    None => None,
                }
            } else if path[depth] == 1 {
                match replace_at_exec(right, path, replacement, depth + 1) {
                    Some(right2) => Some(ExecTerm::App2(*f, Box::new(copy_term(left)),
                        Box::new(right2))),
                    None => None,
                }
            } else {
                None
            }
        },
    }
}

fn substitute_atom_exec(atom: &ExecAtom, bindings: &Vec<ExecBinding>) -> (result: ExecAtom)
    ensures view_atom(result) == substitute_atom(view_atom(*atom), view_subst(bindings@))
    decreases atom
{
    match atom {
        ExecAtom::Pred0(p) => ExecAtom::Pred0(*p),
        ExecAtom::Pred1(p, arg) => ExecAtom::Pred1(
            *p, Box::new(apply_exec(arg, bindings)),
        ),
        ExecAtom::Pred2(p, left, right) => ExecAtom::Pred2(
            *p,
            Box::new(apply_exec(left, bindings)),
            Box::new(apply_exec(right, bindings)),
        ),
        ExecAtom::Eq(left, right) => ExecAtom::Eq(
            apply_exec(left, bindings), apply_exec(right, bindings),
        ),
    }
}

fn substitute_literal_exec(literal: &ExecLiteral, bindings: &Vec<ExecBinding>)
    -> (result: ExecLiteral)
    ensures view_literal(result) == substitute_literal(view_literal(*literal), view_subst(bindings@))
{
    ExecLiteral {
        positive: literal.positive,
        atom: substitute_atom_exec(&literal.atom, bindings),
    }
}

fn substitute_clause_exec(clause: &ExecClause, bindings: &Vec<ExecBinding>)
    -> (result: ExecClause)
    ensures view_clause(result)
        == substitute_clause(view_clause(*clause), view_subst(bindings@))
        && result.literals@.len() == clause.literals@.len()
        && forall|j: int| 0 <= j < result.literals@.len()
            ==> view_literal(result.literals@[j])
                == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@))
{
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant
            i <= clause.literals.len(),
            literals@.len() == i,
            forall|j: int| 0 <= j < i as int
                ==> view_literal(literals@[j])
                    == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@)),
        decreases clause.literals.len() - i
    {
        let literal = substitute_literal_exec(&clause.literals[i], bindings);
        assert(view_literal(literal)
            == substitute_literal(view_literal(clause.literals@[i as int]), view_subst(bindings@)));
        literals.push(literal);
        i += 1;
    }
    let result = ExecClause { literals };
    assert(result.literals@.len() == clause.literals@.len());
    assert forall|j: int| 0 <= j < result.literals@.len()
        implies view_literal(result.literals@[j])
            == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@)) by {
        assert(result.literals@[j] == literals@[j]);
    }
    assert(view_clause(result).literals
        == substitute_clause(view_clause(*clause), view_subst(bindings@)).literals);
    result
}

fn substitute_atom_exec_with_work(
    atom: &ExecAtom,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecAtom>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view_atom(result.unwrap())
            == substitute_atom(view_atom(*atom), view_subst(bindings@)),
    decreases atom
{
    if !consume_work(work, work_limit) { return None; }
    match atom {
        ExecAtom::Pred0(p) => Some(ExecAtom::Pred0(*p)),
        ExecAtom::Pred1(p, arg) => {
            let Some(arg2) = apply_exec_with_work(arg, bindings, work, work_limit) else {
                return None;
            };
            Some(ExecAtom::Pred1(*p, Box::new(arg2)))
        },
        ExecAtom::Pred2(p, left, right) => {
            let Some(left2) = apply_exec_with_work(left, bindings, work, work_limit) else {
                return None;
            };
            let Some(right2) = apply_exec_with_work(right, bindings, work, work_limit) else {
                return None;
            };
            Some(ExecAtom::Pred2(*p, Box::new(left2), Box::new(right2)))
        },
        ExecAtom::Eq(left, right) => {
            let Some(left2) = apply_exec_with_work(left, bindings, work, work_limit) else {
                return None;
            };
            let Some(right2) = apply_exec_with_work(right, bindings, work, work_limit) else {
                return None;
            };
            Some(ExecAtom::Eq(left2, right2))
        },
    }
}

fn substitute_literal_exec_with_work(
    literal: &ExecLiteral,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecLiteral>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view_literal(result.unwrap())
            == substitute_literal(view_literal(*literal), view_subst(bindings@)),
{
    if !consume_work(work, work_limit) { return None; }
    let Some(atom) = substitute_atom_exec_with_work(
        &literal.atom, bindings, work, work_limit,
    ) else { return None; };
    Some(ExecLiteral { positive: literal.positive, atom })
}

fn substitute_clause_exec_with_work(
    clause: &ExecClause,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        match result {
            Some(substituted) => view_clause(substituted)
                == substitute_clause(view_clause(*clause), view_subst(bindings@))
                && substituted.literals@.len() == clause.literals@.len()
                && forall|j: int| 0 <= j < substituted.literals@.len()
                    ==> view_literal(substituted.literals@[j])
                        == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@)),
            None => true,
        }
{
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            *work <= work_limit,
            literals@.len() == i,
            forall|j: int| 0 <= j < i as int
                ==> view_literal(literals@[j])
                    == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@)),
        decreases clause.literals.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        let Some(literal) = substitute_literal_exec_with_work(
            &clause.literals[i], bindings, work, work_limit,
        ) else { return None; };
        assert(view_literal(literal)
            == substitute_literal(view_literal(clause.literals@[i as int]), view_subst(bindings@)));
        literals.push(literal);
        i += 1;
    }
    let result = ExecClause { literals };
    assert(result.literals@.len() == clause.literals@.len());
    assert forall|j: int| 0 <= j < result.literals@.len()
        implies view_literal(result.literals@[j])
            == substitute_literal(view_clause(*clause).literals[j], view_subst(bindings@)) by {
        assert(j < i as int);
    }
    assert(view_clause(result).literals
        == substitute_clause(view_clause(*clause), view_subst(bindings@)).literals);
    assert(view_clause(result)
        == substitute_clause(view_clause(*clause), view_subst(bindings@)));
    Some(result)
}

fn instantiate_superposition_parents_with_work(
    source: &ExecClause,
    target: &ExecClause,
    unifier: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<(ExecClause, ExecClause)>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        match result {
            Some((instantiated_source, instantiated_target)) =>
                view_clause(instantiated_source)
                    == substitute_clause(view_clause(*source), view_subst(unifier@))
                && instantiated_source.literals@.len() == source.literals@.len()
                && forall|j: int| 0 <= j < instantiated_source.literals@.len()
                    ==> view_literal(instantiated_source.literals@[j])
                        == substitute_literal(view_clause(*source).literals[j], view_subst(unifier@))
                && view_clause(instantiated_target)
                    == substitute_clause(view_clause(*target), view_subst(unifier@))
                && instantiated_target.literals@.len() == target.literals@.len()
                && forall|j: int| 0 <= j < instantiated_target.literals@.len()
                    ==> view_literal(instantiated_target.literals@[j])
                        == substitute_literal(view_clause(*target).literals[j], view_subst(unifier@)),
            None => true,
        }
{
    let Some(instantiated_source) = substitute_clause_exec_with_work(
        source, unifier, work, work_limit,
    ) else { return None; };
    let Some(instantiated_target) = substitute_clause_exec_with_work(
        target, unifier, work, work_limit,
    ) else { return None; };
    Some((instantiated_source, instantiated_target))
}

fn replace_clause_literal_exec(
    clause: &ExecClause,
    literal_index: usize,
    slot: u64,
    path: &Vec<u64>,
    replacement: &ExecTerm,
) -> (result: Option<ExecClause>)
    ensures match result {
        Some(replaced) => replace_clause_literal(
            view_clause(*clause), literal_index as int, slot as nat,
            view_position(path@), view(*replacement),
        ) == Some(view_clause(replaced))
            && replaced.literals@.len() == clause.literals@.len()
            && forall|j: int| 0 <= j < replaced.literals@.len()
                ==> view_literal(replaced.literals@[j])
                    == match replace_clause_literal(
                        view_clause(*clause), literal_index as int, slot as nat,
                        view_position(path@), view(*replacement),
                    ) {
                        Some(result) => result.literals[j],
                        None => view_clause(*clause).literals[j],
                    },
        None => replace_clause_literal(
            view_clause(*clause), literal_index as int, slot as nat,
            view_position(path@), view(*replacement),
        ) == None,
    }
{
    if literal_index >= clause.literals.len() {
        return None;
    }
    match replace_literal_position_exec(
        &clause.literals[literal_index], slot, path, replacement,
    ) {
        None => None,
        Some(rewritten) => {
            let mut literals: Vec<ExecLiteral> = Vec::new();
            let mut i: usize = 0;
            while i < clause.literals.len()
                invariant
                    i <= clause.literals.len(),
                    literals@.len() == i,
                    literal_index < clause.literals.len(),
                    forall|j: int| 0 <= j < i as int ==> if j == literal_index as int {
                        view_literal(literals@[j]) == view_literal(rewritten)
                    } else {
                        view_literal(literals@[j]) == view_literal(clause.literals@[j])
                    },
                decreases clause.literals.len() - i
            {
                if i == literal_index {
                    let copied = copy_literal(&rewritten);
                    assert(view_literal(copied) == view_literal(rewritten));
                    literals.push(copied);
                } else {
                    let copied = copy_literal(&clause.literals[i]);
                    assert(view_literal(copied) == view_literal(clause.literals@[i as int]));
                    literals.push(copied);
                }
                assert forall|j: int| 0 <= j < (i + 1) as int
                    implies if j == literal_index as int {
                        view_literal(literals@[j]) == view_literal(rewritten)
                    } else {
                        view_literal(literals@[j]) == view_literal(clause.literals@[j])
                    } by {
                    if j < i as int {
                    } else if i == literal_index {
                        assert(j == literal_index as int);
                    } else {
                        assert(j == i as int);
                    }
                }
                i += 1;
            }
            let result = ExecClause { literals };
            assert(result.literals@.len() == clause.literals@.len());
            assert forall|j: int| 0 <= j < result.literals@.len()
                implies if j == literal_index as int {
                    view_literal(result.literals@[j]) == view_literal(rewritten)
                } else {
                    view_literal(result.literals@[j]) == view_literal(clause.literals@[j])
                } by {
                assert(j < i as int);
            }
            assert(view_clause(result).literals
                == view_clause(*clause).literals.update(
                    literal_index as int, view_literal(rewritten)));
            Some(result)
        },
    }
}

fn replace_clause_literal_exec_with_work(
    clause: &ExecClause,
    literal_index: usize,
    slot: u64,
    path: &Vec<u64>,
    replacement: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> replace_clause_literal(
            view_clause(*clause), literal_index as int, slot as nat,
            view_position(path@), view(*replacement),
        ) == Some(view_clause(result.unwrap()))
{
    // Charge the target traversal and replacement data before recursive replay.
    if !charge_clause_structure(clause, work, work_limit) { return None; }
    if !charge_u64_sequence(path, work, work_limit) { return None; }
    if !charge_term_structure(replacement, work, work_limit) { return None; }
    replace_clause_literal_exec(clause, literal_index, slot, path, replacement)
}

proof fn clause_literal_replacement_is_pointwise(
    clause: ExecClause,
    literal_index: int,
    slot: nat,
    position: TermPosition,
    replacement: Term,
    replaced: Clause,
)
    requires
        0 <= literal_index < clause.literals@.len(),
        replace_clause_literal(view_clause(clause), literal_index, slot, position, replacement)
            == Some(replaced),
    ensures replaced.literals.len() == clause.literals@.len()
        && forall|j: int| 0 <= j < replaced.literals.len()
            ==> replaced.literals[j] == if j == literal_index {
                match replace_literal_at_position(
                    view_literal(clause.literals@[literal_index]), slot, position, replacement,
                ) {
                    Some(literal) => literal,
                    None => view_literal(clause.literals@[j]),
                }
            } else { view_literal(clause.literals@[j]) }
{}

fn executable_clause_replay_example()
{
    let clause = ExecClause {
        literals: vec![
            ExecLiteral {
                positive: true,
                atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(17))),
            },
            ExecLiteral {
                positive: false,
                atom: ExecAtom::Pred2(
                    3,
                    Box::new(ExecTerm::Const(5)),
                    Box::new(ExecTerm::Var(17)),
                ),
            },
        ],
    };
    let bindings = vec![ExecBinding { variable: 17, replacement: ExecTerm::Const(8) }];
    let instance = substitute_clause_exec(&clause, &bindings);
    assert(view_clause(instance)
        == substitute_clause(view_clause(clause), view_subst(bindings@)));

    let path = Vec::<u64>::new();
    let replacement = ExecTerm::Const(11);
    let rewritten = replace_clause_literal_exec(&instance, 1, 0, &path, &replacement);
    assert(rewritten.is_some());

    let invalid_index = replace_clause_literal_exec(&instance, 2, 0, &path, &replacement);
    assert(invalid_index.is_none());
}

/// Positive and negative examples for the supplied finite-unifier checker.
/// Substitutions have simultaneous, one-step RHS semantics; cyclic RHS terms
/// are permitted as substitutions, but are accepted only when that one-step
/// application makes the selected terms equal. The checker does not compute
/// MGUs and does not impose a separate occurs-check completeness policy.
fn executable_unifier_certificate_examples()
{
    let left = ExecTerm::Var(11);
    let right = ExecTerm::Const(7);
    let valid = vec![ExecBinding { variable: 11, replacement: ExecTerm::Const(7) }];
    assert(valid@.len() == 1);
    let valid_domain_unique = check_domain_unique(&valid, 10);
    assert(valid_domain_unique);
    let valid_result = check_unifier(&left, &right, &valid, 10);
    assert(domain_unique(view_subst(valid@)));
    assert(lookup(view_subst(valid@), 11) == Some(Term::Const(7)));
    assert(valid_result);

    let wrong_instance = vec![ExecBinding {
        variable: 11, replacement: ExecTerm::Const(8),
    }];
    let wrong_instance_result = check_unifier(&left, &right, &wrong_instance, 1);
    assert(domain_unique(view_subst(wrong_instance@)));
    assert(lookup(view_subst(wrong_instance@), 11) == Some(Term::Const(8)));
    assert(!wrong_instance_result);

    let wrong_shape = ExecTerm::App1(4, Box::new(ExecTerm::Const(7)));
    let wrong_shape_result = check_unifier(&left, &wrong_shape, &valid, 1);
    assert(!wrong_shape_result);

    let duplicate_domain = vec![
        ExecBinding { variable: 11, replacement: ExecTerm::Const(7) },
        ExecBinding { variable: 11, replacement: ExecTerm::Const(8) },
    ];
    let duplicate_domain_result = check_unifier(&left, &right, &duplicate_domain, 4);
    assert(duplicate_domain[0].variable == duplicate_domain[1].variable);
    assert(!duplicate_domain_result);

    let distinct_domain = vec![
        ExecBinding { variable: 11, replacement: ExecTerm::Const(7) },
        ExecBinding { variable: 12, replacement: ExecTerm::Const(8) },
    ];
    let insufficient_domain_budget = check_domain_unique(&distinct_domain, 0);
    assert(!insufficient_domain_budget);

    let cyclic = vec![ExecBinding {
        variable: 11,
        replacement: ExecTerm::App1(5, Box::new(ExecTerm::Var(11))),
    }];
    let cycle_left = ExecTerm::Var(11);
    let cycle_right = ExecTerm::Var(11);
    assert(apply(view(cycle_left), view_subst(cyclic@))
        == apply(view(cycle_right), view_subst(cyclic@)));
    let cyclic_result = check_unifier(&cycle_left, &cycle_right, &cyclic, 1);
    assert(cyclic_result);

    // Adversarial case: repeated variable on left with conflicting distinct constants on right.
    let repeated_var_left = ExecTerm::App2(
        3,
        Box::new(ExecTerm::Var(11)),
        Box::new(ExecTerm::Var(11)),
    );
    let distinct_right = ExecTerm::App2(
        3,
        Box::new(ExecTerm::Const(7)),
        Box::new(ExecTerm::Const(8)),
    );
    let repeated_conflict_unifier = vec![ExecBinding { variable: 11, replacement: ExecTerm::Const(7) }];
    assert(view_subst(repeated_conflict_unifier@).bindings[0] == (11, Term::Const(7)));
    assert(lookup(view_subst(repeated_conflict_unifier@), 11) == Some(Term::Const(7)));
    assert(apply(Term::Var(11), view_subst(repeated_conflict_unifier@)) == Term::Const(7));
    assert(apply(Term::Const(7), view_subst(repeated_conflict_unifier@)) == Term::Const(7));
    assert(apply(Term::Const(8), view_subst(repeated_conflict_unifier@)) == Term::Const(8));
    assert(apply(view(repeated_var_left), view_subst(repeated_conflict_unifier@))
        == Term::App2(3, Box::new(Term::Const(7)), Box::new(Term::Const(7))));
    assert(apply(view(distinct_right), view_subst(repeated_conflict_unifier@))
        == Term::App2(3, Box::new(Term::Const(7)), Box::new(Term::Const(8))));
    let repeated_conflict_result = check_unifier(&repeated_var_left, &distinct_right, &repeated_conflict_unifier, 1);
    assert(!repeated_conflict_result);

    // Repeated variable on left matching identical constants on right succeeds.
    let same_right = ExecTerm::App2(
        3,
        Box::new(ExecTerm::Const(7)),
        Box::new(ExecTerm::Const(7)),
    );
    let d1 = check_domain_unique(&repeated_conflict_unifier, 1);
    assert(d1);
    let repeated_match_result = check_unifier(&repeated_var_left, &same_right, &repeated_conflict_unifier, 1);
    assert(repeated_match_result);

    // Variable-to-variable matching.
    let var_to_var_left = ExecTerm::App1(3, Box::new(ExecTerm::Var(11)));
    let var_to_var_right = ExecTerm::App1(3, Box::new(ExecTerm::Var(12)));
    let var_to_var_subst = vec![ExecBinding { variable: 11, replacement: ExecTerm::Var(12) }];
    assert(view_subst(var_to_var_subst@).bindings[0] == (11, Term::Var(12)));
    assert(lookup(view_subst(var_to_var_subst@), 11) == Some(Term::Var(12)));
    assert(lookup_rec(view_subst(var_to_var_subst@).bindings, 12, 0) == None);
    assert(lookup_rec(view_subst(var_to_var_subst@).bindings, 12, 1) == None);
    assert(lookup(view_subst(var_to_var_subst@), 12) == None);
    assert(apply(Term::Var(11), view_subst(var_to_var_subst@)) == Term::Var(12));
    assert(apply(Term::Var(12), view_subst(var_to_var_subst@)) == Term::Var(12));
    assert(apply(view(var_to_var_left), view_subst(var_to_var_subst@))
        == Term::App1(3, Box::new(Term::Var(12))));
    assert(apply(view(var_to_var_right), view_subst(var_to_var_subst@))
        == Term::App1(3, Box::new(Term::Var(12))));
    let d2 = check_domain_unique(&var_to_var_subst, 1);
    assert(d2);
    let var_to_var_result = check_unifier(&var_to_var_left, &var_to_var_right, &var_to_var_subst, 1);
    assert(var_to_var_result);

    // Variable-to-variable mismatch where the other variable is left unbound.
    let var_to_var_mismatch = vec![ExecBinding { variable: 11, replacement: ExecTerm::Var(13) }];
    assert(view_subst(var_to_var_mismatch@).bindings[0] == (11, Term::Var(13)));
    assert(lookup(view_subst(var_to_var_mismatch@), 11) == Some(Term::Var(13)));
    assert(lookup_rec(view_subst(var_to_var_mismatch@).bindings, 12, 0) == None);
    assert(lookup_rec(view_subst(var_to_var_mismatch@).bindings, 12, 1) == None);
    assert(lookup(view_subst(var_to_var_mismatch@), 12) == None);
    assert(apply(Term::Var(11), view_subst(var_to_var_mismatch@)) == Term::Var(13));
    assert(apply(Term::Var(12), view_subst(var_to_var_mismatch@)) == Term::Var(12));
    assert(apply(view(var_to_var_left), view_subst(var_to_var_mismatch@))
        == Term::App1(3, Box::new(Term::Var(13))));
    assert(apply(view(var_to_var_right), view_subst(var_to_var_mismatch@))
        == Term::App1(3, Box::new(Term::Var(12))));
    let var_to_var_mismatch_result = check_unifier(&var_to_var_left, &var_to_var_right, &var_to_var_mismatch, 1);
    assert(!var_to_var_mismatch_result);

    // Target variable occurring below a function symbol with simultaneous bindings.
    let nested_var_right = ExecTerm::App1(3, Box::new(ExecTerm::Var(12)));
    let nested_var_subst = vec![
        ExecBinding { variable: 11, replacement: ExecTerm::App1(3, Box::new(ExecTerm::Const(9))) },
        ExecBinding { variable: 12, replacement: ExecTerm::Const(9) },
    ];
    assert(view_subst(nested_var_subst@).bindings[0] == (11, Term::App1(3, Box::new(Term::Const(9)))));
    assert(view_subst(nested_var_subst@).bindings[1] == (12, Term::Const(9)));
    assert(view_subst(nested_var_subst@).bindings[0].0 != view_subst(nested_var_subst@).bindings[1].0);
    assert(domain_unique(view_subst(nested_var_subst@)));
    assert(lookup_rec(view_subst(nested_var_subst@).bindings, 11, 1) == Some(Term::App1(3, Box::new(Term::Const(9)))));
    assert(lookup_rec(view_subst(nested_var_subst@).bindings, 11, 2) == Some(Term::App1(3, Box::new(Term::Const(9)))));
    assert(lookup(view_subst(nested_var_subst@), 11) == Some(Term::App1(3, Box::new(Term::Const(9)))));
    assert(lookup_rec(view_subst(nested_var_subst@).bindings, 12, 2) == Some(Term::Const(9)));
    assert(lookup(view_subst(nested_var_subst@), 12) == Some(Term::Const(9)));
    assert(apply(Term::Var(11), view_subst(nested_var_subst@)) == Term::App1(3, Box::new(Term::Const(9))));
    assert(apply(Term::Var(12), view_subst(nested_var_subst@)) == Term::Const(9));
    assert(apply(view(ExecTerm::Var(11)), view_subst(nested_var_subst@))
        == apply(view(nested_var_right), view_subst(nested_var_subst@)));
    assert(nested_var_subst@.len() == 2);
    let d3 = check_domain_unique(&nested_var_subst, 10);
    assert(d3);
    let nested_var_result = check_unifier(&ExecTerm::Var(11), &nested_var_right, &nested_var_subst, 10);
    assert(nested_var_result);
}

fn executable_standardization_apart_example() -> bool
{
    let left = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))),
        }],
    };
    let right = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(2, Box::new(ExecTerm::App1(
                3, Box::new(ExecTerm::Var(7)),
            ))),
        }],
    };
    let left_variables = collect_clause_variables_bounded(&left, 10000);
    let right_variables = collect_clause_variables_bounded(&right, 10000);
    let left_variables = match left_variables {
        Some(vars) => vars,
        None => Vec::new(),
    };
    let right_variables = match right_variables {
        Some(vars) => vars,
        None => Vec::new(),
    };

    let left_mapping = vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(100) }];
    let right_mapping = vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(200) }];
    let valid = check_standardized_apart_pair(
        &left, &right, &left_mapping, &right_mapping, 100000,
    );
    let colliding_mapping = vec![ExecBinding {
        variable: 7,
        replacement: ExecTerm::Var(100),
    }];
    let collision = check_standardized_apart_pair(
        &left, &right, &left_mapping, &colliding_mapping, 100000,
    );

    // Parent variable ID collision: target clause already contains variable 100,
    // so mapping left's variable 7 to 100 is rejected by the avoid set.
    let right_with_100 = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(100))),
        }],
    };
    let right_with_100_mapping = vec![ExecBinding { variable: 100, replacement: ExecTerm::Var(200) }];
    let pre_existing_collision = check_standardized_apart_pair(
        &left, &right_with_100, &left_mapping, &right_with_100_mapping, 100000,
    );
    valid && !collision && !pre_existing_collision
}

fn executable_freshening_work_accounting_example() -> bool
{
    let original = vec![1u64];
    let avoid = Vec::new();
    let bindings = vec![ExecBinding { variable: 1, replacement: ExecTerm::Var(10) }];

    let mut exact_work: usize = 0;
    let accepted = check_freshening_with_work(
        &original, &avoid, &bindings, &mut exact_work, 4,
    );
    let mut short_work: usize = 0;
    let rejected = !check_freshening_with_work(
        &original, &avoid, &bindings, &mut short_work, 3,
    );
    let mut shared_work: usize = 0;
    let first_shared = check_freshening_with_work(
        &original, &avoid, &bindings, &mut shared_work, 7,
    );
    let second_shared = !check_freshening_with_work(
        &original, &avoid, &bindings, &mut shared_work, 7,
    );
    accepted && exact_work == 4 && rejected && short_work == 3
        && first_shared && second_shared && shared_work == 7
}

fn executable_clause_freshening_work_accounting_example() -> bool
{
    let clause = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))),
        }],
    };
    let avoid = Vec::new();
    let bindings = vec![ExecBinding { variable: 1, replacement: ExecTerm::Var(10) }];

    let mut exact_work: usize = 0;
    let Some(exact_variables) = collect_clause_variables_bounded_with_work(
        &clause, &mut exact_work, 21,
    ) else { return false; };
    let exact_result = freshen_clause_apart_with_work(
        &clause, &exact_variables, &avoid, &bindings, &mut exact_work, 21,
    );

    let mut short_work: usize = 0;
    let Some(short_variables) = collect_clause_variables_bounded_with_work(
        &clause, &mut short_work, 20,
    ) else { return false; };
    let short_result = freshen_clause_apart_with_work(
        &clause, &short_variables, &avoid, &bindings, &mut short_work, 20,
    );
    exact_result.is_some() && exact_work == 21 && short_result.is_none() && short_work == 20
}

fn executable_unifier_work_accounting_example() -> bool
{
    let left = ExecTerm::Var(1);
    let right = ExecTerm::Var(2);
    let bindings = vec![
        ExecBinding { variable: 1, replacement: ExecTerm::Const(3) },
        ExecBinding { variable: 2, replacement: ExecTerm::Const(3) },
    ];
    let mut exact_work: usize = 0;
    let accepted = check_unifier_with_work(
        &left, &right, &bindings, &mut exact_work, 11,
    );
    let mut short_work: usize = 0;
    let rejected = !check_unifier_with_work(
        &left, &right, &bindings, &mut short_work, 10,
    );
    accepted && exact_work == 11 && rejected && short_work == 10
}

fn executable_replay_substitution_work_accounting_example() -> bool
{
    let parent = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))),
    }] };
    let unifier = vec![ExecBinding {
        variable: 7,
        replacement: ExecTerm::Const(9),
    }];
    let mut exact_work: usize = 0;
    let exact_result = instantiate_superposition_parents_with_work(
        &parent, &parent, &unifier, &mut exact_work, 12,
    );
    let expected_instance = substitute_clause_exec(&parent, &unifier);
    let exact_ok = match exact_result {
        Some((source, target)) => same_clause_exact(&source, &expected_instance)
            && same_clause_exact(&target, &expected_instance),
        None => false,
    };
    let mut short_work: usize = 0;
    let short_result = instantiate_superposition_parents_with_work(
        &parent, &parent, &unifier, &mut short_work, 11,
    );
    exact_ok && exact_work == 12 && short_result.is_none() && short_work == 11
}

fn executable_replay_output_work_accounting_example() -> bool
{
    let source = ExecClause { literals: vec![
        ExecLiteral {
            positive: true,
            atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)),
        },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(3) },
    ] };
    let target = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Pred1(5, Box::new(ExecTerm::Const(8))),
    }] };
    let replacement = ExecTerm::Const(9);
    let path = Vec::<u64>::new();
    let expected = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(3) },
        ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(5, Box::new(ExecTerm::Const(9))),
        },
    ] };

    let mut exact_work: usize = 0;
    let exact_replay = match replace_clause_literal_exec_with_work(
        &target, 0, 0, &path, &replacement, &mut exact_work, 23,
    ) {
        Some(rewritten) => match build_superposition_conclusion_exec_with_work(
            &source, 0, &rewritten, &mut exact_work, 23,
        ) {
            Some(replayed) => match same_clause_exact_with_work(
                &replayed, &expected, &mut exact_work, 23,
            ) {
                Some(same) => same,
                None => false,
            },
            None => false,
        },
        None => false,
    };

    let mut short_work: usize = 0;
    let short_result = match replace_clause_literal_exec_with_work(
        &target, 0, 0, &path, &replacement, &mut short_work, 22,
    ) {
        Some(rewritten) => match build_superposition_conclusion_exec_with_work(
            &source, 0, &rewritten, &mut short_work, 22,
        ) {
            Some(replayed) => same_clause_exact_with_work(
                &replayed, &expected, &mut short_work, 22,
            ),
            None => None,
        },
        None => None,
    };
    exact_replay && exact_work == 23 && short_result.is_none() && short_work == 22
}

fn executable_path_sequence_work_accounting_example() -> bool
{
    let left = vec![0u64, 1u64];
    let right = vec![0u64, 1u64];
    let mut exact_work: usize = 0;
    let exact = same_u64_sequence_with_work(&left, &right, &mut exact_work, 4);
    let mut short_work: usize = 0;
    let short = same_u64_sequence_with_work(&left, &right, &mut short_work, 3);
    exact == Some(true) && exact_work == 4 && short.is_none() && short_work == 2
}

fn executable_selected_term_work_accounting_example() -> bool
{
    let atom = ExecAtom::Pred1(4, Box::new(ExecTerm::App2(
        5,
        Box::new(ExecTerm::Const(6)),
        Box::new(ExecTerm::Const(7)),
    )));
    let path = vec![0u64];
    let mut exact_work: usize = 0;
    let exact = selected_atom_term_exec_with_work(&atom, 0, &path, &mut exact_work, 5);
    let exact_ok = match exact {
        Some(term) => same_term(&term, &ExecTerm::Const(6)),
        None => false,
    };
    let mut short_work: usize = 0;
    let short = selected_atom_term_exec_with_work(&atom, 0, &path, &mut short_work, 4);
    exact_ok && exact_work == 5 && short.is_none() && short_work == 4
}

fn executable_atom_comparison_work_accounting_example() -> bool
{
    let atom = ExecAtom::Pred1(1, Box::new(ExecTerm::Const(2)));
    let mut exact_work: usize = 0;
    let exact = same_atom_with_work(&atom, &atom, &mut exact_work, 4);
    let mut short_work: usize = 0;
    let short = same_atom_with_work(&atom, &atom, &mut short_work, 3);
    exact == Some(true) && exact_work == 4 && short.is_none() && short_work == 3
}

fn executable_reflexivity_work_meter_example<D>() -> bool
{
    let clause = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)),
    }] };
    let mut exact_work: usize = 0;
    let exact = check_reflexivity_and_replay_with_work::<D>(&clause, &mut exact_work, 5);
    let mut short_work: usize = 0;
    let short = check_reflexivity_and_replay_with_work::<D>(&clause, &mut short_work, 4);
    exact && exact_work == 5 && !short && short_work == 4
}

fn executable_subsumption_literal_comparison_work_example() -> bool
{
    let literal = ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) };
    let mut exact_work: usize = 0;
    let exact = same_literal_with_work(&literal, &literal, &mut exact_work, 3);
    let mut short_work: usize = 0;
    let short = same_literal_with_work(&literal, &literal, &mut short_work, 2);
    exact == Some(true) && exact_work == 3 && short.is_none() && short_work == 2
}

fn executable_clause_deletion_work_accounting_example() -> bool
{
    let clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(2) },
    ] };
    let expected = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(2) },
    ] };
    let mut exact_work: usize = 0;
    let exact = match delete_clause_literal_exec_with_work(
        &clause, 0, &mut exact_work, 4,
    ) {
        Some(deleted) => same_clause_exact(&deleted, &expected),
        None => false,
    };
    let mut short_work: usize = 0;
    let short = delete_clause_literal_exec_with_work(
        &clause, 0, &mut short_work, 3,
    );
    exact && exact_work == 4 && short.is_none() && short_work == 3
}

fn executable_superposition_preflight_replay_shared_work_example<D>() -> bool
{
    let certificate = parent_variable_superposition_certificate(
        200,
        vec![
            ExecBinding { variable: 200, replacement: ExecTerm::Var(100) },
            ExecBinding { variable: 500, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 501, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 502, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 503, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 504, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 505, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 506, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 507, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 508, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 509, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 510, replacement: ExecTerm::Const(9) },
            ExecBinding { variable: 511, replacement: ExecTerm::Const(9) },
        ],
    );
    let mut structural_work: usize = 0;
    if !charge_clause_structure(&certificate.source, &mut structural_work, 100000)
        || !charge_clause_structure(&certificate.target, &mut structural_work, 100000)
        || !charge_clause_structure(&certificate.conclusion, &mut structural_work, 100000)
        || !charge_binding_structure(&certificate.source_freshening, &mut structural_work, 100000)
        || !charge_binding_structure(&certificate.target_freshening, &mut structural_work, 100000)
        || !charge_binding_structure(&certificate.unifier, &mut structural_work, 100000)
    {
        return false;
    }
    let mut preflight_work: usize = 0;
    if !check_superposition_certificate_with_work(
        &certificate, &mut preflight_work, 100000,
    ) {
        return false;
    }
    if preflight_work > usize::MAX - structural_work { return false; }
    let combined_preflight_work = structural_work + preflight_work;
    let mut total_work: usize = 0;
    let accepted = check_superposition_and_replay_with_work::<D>(
        &certificate, &mut total_work, combined_preflight_work,
    );
    !accepted && total_work == combined_preflight_work
}

fn executable_dag_superposition_shared_work_example<D>() -> bool
{
    let certificate = parent_variable_superposition_certificate(
        200,
        vec![ExecBinding { variable: 200, replacement: ExecTerm::Var(100) }],
    );
    let mut dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: ExecClause { literals: vec![ExecLiteral {
                    positive: true,
                    atom: ExecAtom::Eq(
                        ExecTerm::App1(4, Box::new(ExecTerm::Var(0))),
                        ExecTerm::Var(1),
                    ),
                }] },
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: ExecClause { literals: vec![ExecLiteral {
                    positive: true,
                    atom: ExecAtom::Pred1(8, Box::new(ExecTerm::App1(
                        4, Box::new(ExecTerm::Var(2)),
                    ))),
                }] },
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: ExecClause { literals: vec![ExecLiteral {
                    positive: true,
                    atom: ExecAtom::Pred1(8, Box::new(ExecTerm::Var(101))),
                }] },
                kind: ProofNodeKind::Superposition,
                parents: vec![0usize, 1usize],
                step: Some(certificate),
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 4,
                clause: ExecClause { literals: Vec::new() },
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 3,
    };
    let source_input = ExecClause {
        literals: vec![copy_literal(&dag.nodes[0].clause.literals[0])],
    };
    let target_input = ExecClause {
        literals: vec![copy_literal(&dag.nodes[1].clause.literals[0])],
    };
    dag.input_clauses = vec![
        source_input,
        target_input,
        ExecClause { literals: Vec::new() },
    ];
    let node = &dag.nodes[2];
    let Some(step) = &node.step else { return false; };

    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100000)
        || !consume_work(&mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_certificate_structure(step, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[1].clause, &mut dag_preflight_work, 100000)
    {
        return false;
    }
    let Some(source_matches) = same_clause_exact_with_work(
        &step.source, &dag.nodes[0].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(target_matches) = same_clause_exact_with_work(
        &step.target, &dag.nodes[1].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    if !source_matches || !target_matches || !conclusion_matches { return false; }

    let mut standalone_work: usize = 0;
    if !check_superposition_and_replay_with_work::<D>(step, &mut standalone_work, 100000) {
        return false;
    }
    if standalone_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + standalone_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact_accepted = validate_dag_node_with_work::<D>(
        &dag, 2, &mut exact_work, exact_limit,
    );
    let mut short_work: usize = 0;
    let short_accepted = validate_dag_node_with_work::<D>(
        &dag, 2, &mut short_work, exact_limit - 1,
    );
    if !exact_accepted || exact_work != exact_limit || short_accepted { return false; }

    // Structural preflight compares each certificate clause with a cited
    // parent or the node conclusion. Each comparison must charge both complete
    // structures, including when those clauses were already visited elsewhere
    // in the DAG pass. This fixture's exact total is 128 work units.
    let mut structural_work: usize = 0;
    let structural = check_dag_structure_with_work(
        &dag, 10, 100, &mut structural_work, 128,
    );
    let mut short_structural_work: usize = 0;
    let short_structural = check_dag_structure_with_work(
        &dag, 10, 100, &mut short_structural_work, 127,
    );
    structural == DagVerdict::Unknown
        && structural_work == 128
        && short_structural == DagVerdict::Rejected
        && short_structural_work == 127
}

fn executable_dag_first_order_resolution_shared_work_example<D>() -> bool
{
    let certificate = FirstOrderResolutionCertificate {
        left: res_fo_in1(),
        right: res_fo_in2(),
        left_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(10) }],
        right_freshening: Vec::new(),
        unifier: vec![ExecBinding { variable: 10, replacement: ExecTerm::Const(1) }],
        left_pivot: 0,
        right_pivot: 0,
        conclusion: res_fo_n4(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: res_fo_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: res_fo_in2(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: res_fo_n4(),
                kind: ProofNodeKind::FirstOrderResolution,
                parents: vec![0usize, 1usize],
                step: None,
                res_step: Some(certificate),
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let Some(step) = &node.res_step else { return false; };

    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100000)
        || !consume_work(&mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_first_order_resolution_certificate(step, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[1].clause, &mut dag_preflight_work, 100000)
    {
        return false;
    }
    let Some(left_matches) = same_clause_exact_with_work(
        &step.left, &dag.nodes[0].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(right_matches) = same_clause_exact_with_work(
        &step.right, &dag.nodes[1].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    if !left_matches || !right_matches || !conclusion_matches { return false; }

    let mut standalone_work: usize = 0;
    if !check_first_order_resolution_and_replay_with_work::<D>(
        step, &mut standalone_work, 100000,
    ) {
        return false;
    }
    if standalone_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + standalone_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact_accepted = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short_accepted = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact_accepted && exact_work == exact_limit && !short_accepted
}

fn executable_dag_equality_resolution_shared_work_example<D>() -> bool
{
    let certificate = EqualityResolutionCertificate {
        clause: eq_res_in1(),
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: eq_res_n3(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: eq_res_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: eq_res_n3(),
                kind: ProofNodeKind::EqualityResolution,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: Some(certificate),
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let Some(step) = &node.eq_step else { return false; };

    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_equality_resolution_certificate(step, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100000)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.clause, &dag.nodes[0].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    if !parent_matches || !conclusion_matches { return false; }

    let mut standalone_work: usize = 0;
    if !check_equality_resolution_and_replay_with_work::<D>(
        step, &mut standalone_work, 100000,
    ) {
        return false;
    }
    if standalone_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + standalone_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact_accepted = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short_accepted = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact_accepted && exact_work == exact_limit && !short_accepted
}

fn executable_dag_clause_factoring_shared_work_example<D>() -> bool
{
    let certificate = ClauseFactoringCertificate {
        clause: fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: fact_n2(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: fact_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: fact_n2(),
                kind: ProofNodeKind::Factoring,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: Some(certificate),
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let Some(step) = &node.fact_step else { return false; };

    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_clause_factoring_certificate(step, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100000)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.clause, &dag.nodes[0].clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100000,
    ) else { return false; };
    if !parent_matches || !conclusion_matches { return false; }

    let mut standalone_work: usize = 0;
    if !check_clause_factoring_and_replay_with_work::<D>(step, &mut standalone_work, 100000) {
        return false;
    }
    if standalone_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + standalone_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact_accepted = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short_accepted = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact_accepted && exact_work == exact_limit && !short_accepted
}

fn executable_dag_subsumption_resolution_shared_work_example<D>() -> bool
{
    let certificate = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: sub_res_in2(),
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: sub_res_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: sub_res_in2(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: sub_res_concl(),
                kind: ProofNodeKind::SubsumptionResolution,
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: Some(certificate),
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000)
        || !consume_work(&mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !check_dag_subsumption_resolution_step_with_work::<D>(
            node, &dag.nodes, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_weakening_shared_work_example<D>() -> bool
{
    let certificate = WeakeningCertificate {
        parent: weaken_in1(),
        inclusions: vec![0],
        conclusion: weaken_concl(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: weaken_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: weaken_concl(),
                kind: ProofNodeKind::Weakening,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: Some(certificate),
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let Some(step) = &node.weaken_step else { return false; };
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_weakening_certificate(step, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &dag.nodes[0].clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    if !parent_matches || !conclusion_matches { return false; }

    let mut replay_work: usize = 0;
    if !check_weakening_and_replay_with_work::<D>(step, &mut replay_work, 100_000) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_instantiation_shared_work_example<D>() -> bool
{
    let certificate = InstantiationCertificate {
        parent: inst_in1(),
        substitution: vec![
            ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
            ExecBinding { variable: 2, replacement: ExecTerm::Const(2) },
        ],
        conclusion: inst_concl(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: inst_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: inst_concl(),
                kind: ProofNodeKind::Instantiation,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: Some(certificate),
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let Some(step) = &node.inst_step else { return false; };
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_instantiation_certificate(step, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &dag.nodes[0].clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    if !parent_matches || !conclusion_matches { return false; }
    let mut replay_work: usize = 0;
    if !check_instantiation_and_replay_with_work::<D>(step, &mut replay_work, 100_000) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_condensation_shared_work_example<D>() -> bool
{
    let certificate = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![ExecBinding { variable: 2, replacement: ExecTerm::Var(1) }],
        inclusions: vec![0, 1, 0],
        conclusion: cond_concl(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: cond_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: cond_concl(),
                kind: ProofNodeKind::Condensation,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: Some(certificate),
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let Some(step) = &node.cond_step else { return false; };
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_condensation_certificate(step, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &dag.nodes[0].clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    if !parent_matches || !conclusion_matches { return false; }
    let mut replay_work: usize = 0;
    if !check_condensation_and_replay_with_work::<D>(step, &mut replay_work, 100_000) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_demodulation_shared_work_example<D>() -> bool
{
    let certificate = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: demod_concl(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: demod_in_target(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: demod_in_eq(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: demod_concl(),
                kind: ProofNodeKind::Demodulation,
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: Some(certificate),
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let Some(step) = &node.demod_step else { return false; };
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_demodulation_certificate(step, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[1].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let Some(target_matches) = same_clause_exact_with_work(
        &step.target, &dag.nodes[0].clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    let Some(equality_matches) = same_clause_exact_with_work(
        &step.equality, &dag.nodes[1].clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, &mut dag_preflight_work, 100_000,
    ) else { return false; };
    if !target_matches || !equality_matches || !conclusion_matches { return false; }
    let mut replay_work: usize = 0;
    if !check_demodulation_and_replay_with_work::<D>(step, &mut replay_work, 100_000) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_reflexivity_shared_work_example<D>() -> bool
{
    let clause = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)),
    }] };
    let dag = ProofDag {
        nodes: vec![ProofNode {
            id: 1,
            clause,
            kind: ProofNodeKind::Reflexivity,
            parents: Vec::new(),
            step: None,
            res_step: None,
            eq_step: None,
            fact_step: None,
            eq_fact_step: None,
            sub_step: None,
            weaken_step: None,
            demod_step: None,
            inst_step: None,
            cond_step: None,
        }],
        input_clauses: Vec::new(),
        root: 0,
    };
    let node = &dag.nodes[0];
    let mut dag_preflight_work: usize = 0;
    if !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let mut replay_work: usize = 0;
    if !check_reflexivity_and_replay_with_work::<D>(&node.clause, &mut replay_work, 100_000) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 0, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 0, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_nullary_resolution_shared_work_example<D>() -> bool
{
    let left = ExecClause { literals: vec![ExecLiteral {
        positive: true, atom: ExecAtom::Pred0(1),
    }] };
    let right = ExecClause { literals: vec![ExecLiteral {
        positive: false, atom: ExecAtom::Pred0(1),
    }] };
    let conclusion = ExecClause { literals: Vec::new() };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: left,
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: right,
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: conclusion,
                kind: ProofNodeKind::Resolution(0, 0),
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[1].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let mut replay_work: usize = 0;
    if !check_nullary_resolution_with_work::<D>(
        &dag.nodes[0].clause, &dag.nodes[1].clause, 0, 0, &node.clause,
        &mut replay_work, 100_000,
    ) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_dag_exact_resolution_shared_work_example<D>() -> bool
{
    let left = ExecClause { literals: vec![ExecLiteral {
        positive: true, atom: ExecAtom::Pred0(1),
    }] };
    let right = ExecClause { literals: vec![ExecLiteral {
        positive: false, atom: ExecAtom::Pred0(1),
    }] };
    let conclusion = ExecClause { literals: Vec::new() };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: left,
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: right,
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: conclusion,
                kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let mut dag_preflight_work: usize = 0;
    if !consume_work(&mut dag_preflight_work, 100_000)
        || !consume_work(&mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[0].clause, &mut dag_preflight_work, 100_000)
        || !charge_clause_structure(&dag.nodes[1].clause, &mut dag_preflight_work, 100_000)
    {
        return false;
    }
    let mut replay_work: usize = 0;
    if !check_exact_resolution_with_work::<D>(
        &dag.nodes[0].clause, &dag.nodes[1].clause, 0, 0, &node.clause,
        &mut replay_work, 100_000,
    ) {
        return false;
    }
    if replay_work > usize::MAX - dag_preflight_work { return false; }
    let exact_limit = dag_preflight_work + replay_work;
    if exact_limit == 0 { return false; }
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn parent_variable_superposition_certificate(
    target_image: u64,
    unifier: Vec<ExecBinding>,
) -> SuperpositionCertificate
{
    SuperpositionCertificate {
        source: ExecClause {
            literals: vec![ExecLiteral {
                positive: true,
                atom: ExecAtom::Eq(
                    ExecTerm::App1(4, Box::new(ExecTerm::Var(0))),
                    ExecTerm::Var(1),
                ),
            }],
        },
        target: ExecClause {
            literals: vec![ExecLiteral {
                positive: true,
                atom: ExecAtom::Pred1(8, Box::new(ExecTerm::App1(
                    4, Box::new(ExecTerm::Var(2)),
                ))),
            }],
        },
        source_freshening: vec![
            ExecBinding { variable: 0, replacement: ExecTerm::Var(100) },
            ExecBinding { variable: 1, replacement: ExecTerm::Var(101) },
        ],
        target_freshening: vec![ExecBinding {
            variable: 2,
            replacement: ExecTerm::Var(target_image),
        }],
        source_equality_index: 0,
        target_literal_index: 0,
        target_argument_slot: 0,
        target_path: Vec::new(),
        fresh_target_path: Vec::new(),
        unifier,
        conclusion: ExecClause {
            literals: vec![ExecLiteral {
                positive: true,
                atom: ExecAtom::Pred1(8, Box::new(ExecTerm::Var(101))),
            }],
        },
    }
}

fn executable_disjoint_parent_freshening_example<D>() -> bool
{
    // The target variable is first renamed to 200, then unified with source 100.
    let certificate = parent_variable_superposition_certificate(
        200,
        vec![ExecBinding { variable: 200, replacement: ExecTerm::Var(100) }],
    );
    check_superposition_and_replay::<D>(&certificate, 1000)
}

fn executable_parent_variable_freshening_collision_rejected_example<D>() -> bool
{
    // Mapping the target variable directly to the source fresh ID violates
    // the checker’s standardized-apart certificate policy.
    let certificate = parent_variable_superposition_certificate(100, Vec::new());
    !check_superposition_and_replay::<D>(&certificate, 1000)
}

fn executable_superposition_certificate_example<D>() -> bool
{
    let source = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Eq(
                ExecTerm::App1(4, Box::new(ExecTerm::Const(1))),
                ExecTerm::Const(2),
            ),
        }],
    };
    let target = ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(8, Box::new(ExecTerm::App1(
                4, Box::new(ExecTerm::Const(1)),
            ))),
        }],
    };
    let mut certificate = SuperpositionCertificate {
        source,
        target,
        source_freshening: Vec::new(),
        target_freshening: Vec::new(),
        source_equality_index: 0,
        target_literal_index: 0,
        target_argument_slot: 0,
        target_path: Vec::new(),
        fresh_target_path: Vec::new(),
        unifier: Vec::new(),
        conclusion: ExecClause { literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(8, Box::new(ExecTerm::Const(2))),
        }] },
    };
    if !check_superposition_and_replay::<D>(&certificate, 1000) { return false; }

    // Differing raw/fresh paths must fail even when the structural path itself
    // remains valid; an invalid continuation below a leaf must also fail.
    certificate.fresh_target_path = vec![0u64];
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.target_path = vec![0u64, 0u64];
    certificate.fresh_target_path = vec![0u64, 0u64];
    if check_superposition_certificate(&certificate, 1000) { return false; }

    // Out-of-range atom slots and forged conclusions fail closed.
    certificate.target_path = Vec::new();
    certificate.fresh_target_path = Vec::new();
    certificate.target_argument_slot = 1;
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.target_argument_slot = 0;

    // Out-of-range literal and equality indices fail closed.
    certificate.target_literal_index = 5;
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.target_literal_index = 0;
    certificate.source_equality_index = 5;
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.source_equality_index = 0;

    // Negative source equality literal fails closed.
    certificate.source.literals[0].positive = false;
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.source.literals[0].positive = true;

    // Non-equality source literal fails closed.
    certificate.source.literals[0].atom = ExecAtom::Pred1(4, Box::new(ExecTerm::Const(1)));
    if check_superposition_certificate(&certificate, 1000) { return false; }

    // Source equality with variable left-hand side fails closed.
    certificate.source.literals[0].atom = ExecAtom::Eq(
        ExecTerm::Var(1),
        ExecTerm::Const(2),
    );
    if check_superposition_certificate(&certificate, 1000) { return false; }
    certificate.source.literals[0].atom = ExecAtom::Eq(
        ExecTerm::App1(4, Box::new(ExecTerm::Const(1))),
        ExecTerm::Const(2),
    );

    certificate.conclusion.literals[0].atom = ExecAtom::Pred1(8,
        Box::new(ExecTerm::Const(3)));
    !check_superposition_and_replay::<D>(&certificate, 1000)
}

fn c502_exec_certificate(forge_conclusion: bool) -> SuperpositionCertificate {
    fn variable(id: u64) -> ExecTerm { ExecTerm::Var(id) }
    fn app2(symbol: u64, left: ExecTerm, right: ExecTerm) -> ExecTerm {
        ExecTerm::App2(symbol, Box::new(left), Box::new(right))
    }
    fn insert_term(a: ExecTerm, b: ExecTerm, value: ExecTerm) -> ExecTerm {
        app2(3, a, app2(4, b, value))
    }
    fn remove_insert(a: ExecTerm, b: ExecTerm, value: ExecTerm, key: ExecTerm) -> ExecTerm {
        app2(2, insert_term(a, b, value), key)
    }
    fn eq_literal(left: ExecTerm, right: ExecTerm) -> ExecLiteral {
        ExecLiteral { positive: true, atom: ExecAtom::Eq(left, right) }
    }
    fn neg_eq_literal(left: ExecTerm, right: ExecTerm) -> ExecLiteral {
        ExecLiteral { positive: false, atom: ExecAtom::Eq(left, right) }
    }
    fn contains_literal(a: ExecTerm, key: ExecTerm) -> ExecLiteral {
        ExecLiteral { positive: false,
            atom: ExecAtom::Pred2(1, Box::new(a), Box::new(key)) }
    }

    // Archived c27, independently standardized to 100..103. Its positive
    // equality is oriented right-to-left so that the selected source side is
    // insert(remove(A,K), pair(B,V)).
    let source = ExecClause { literals: vec![
        contains_literal(variable(0), variable(2)),
        eq_literal(variable(2), variable(1)),
        eq_literal(
            insert_term(
                app2(2, variable(0), variable(2)),
                variable(1), variable(3)),
            remove_insert(variable(0), variable(1), variable(3), variable(2)),
        ),
    ] };

    // Archived c39, standardized apart to 200..202. The selected occurrence
    // is child 0 of the outer remove_slb in the left equality argument.
    let target = ExecClause { literals: vec![eq_literal(
        app2(2,
            insert_term(variable(0), variable(1), variable(2)),
            variable(1)),
        variable(0),
    )] };
    let unifier = vec![
        ExecBinding { variable: 200,
            replacement: app2(2, variable(100), variable(102)) },
        ExecBinding { variable: 201, replacement: variable(101) },
        ExecBinding { variable: 202, replacement: variable(103) },
    ];
    let rewritten_target = eq_literal(
        app2(2,
            remove_insert(variable(100), variable(101), variable(103), variable(102)),
            variable(101)),
        app2(2, variable(100), variable(102)),
    );
    let conclusion = ExecClause { literals: vec![
        contains_literal(variable(100), variable(102)),
        eq_literal(variable(102), variable(101)),
        if forge_conclusion {
            ExecLiteral { positive: true,
                atom: ExecAtom::Pred0(999) }
        } else {
            rewritten_target
        },
    ] };

    SuperpositionCertificate {
        source,
        target,
        source_freshening: vec![
            ExecBinding { variable: 0, replacement: ExecTerm::Var(100) },
            ExecBinding { variable: 2, replacement: ExecTerm::Var(102) },
            ExecBinding { variable: 1, replacement: ExecTerm::Var(101) },
            ExecBinding { variable: 3, replacement: ExecTerm::Var(103) },
        ],
        target_freshening: vec![
            ExecBinding { variable: 0, replacement: ExecTerm::Var(200) },
            ExecBinding { variable: 1, replacement: ExecTerm::Var(201) },
            ExecBinding { variable: 2, replacement: ExecTerm::Var(202) },
        ],
        source_equality_index: 2,
        target_literal_index: 0,
        target_argument_slot: 0,
        target_path: vec![0u64],
        fresh_target_path: vec![0u64],
        unifier,
        conclusion,
    }
}

fn executable_c502_certificate_example<D>() -> bool {
    let certificate = c502_exec_certificate(false);
    let accepted = check_superposition_and_replay::<D>(&certificate, 10000);
    if !accepted { return false; }

    // A forged c502 equality is rejected even though all parent and unifier
    // data is unchanged.
    let forged = c502_exec_certificate(true);
    !check_superposition_and_replay::<D>(&forged, 10000)
}

fn executable_source_variable_superposition_example<D>() -> bool {
    let source = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(
            ExecTerm::App1(40, Box::new(ExecTerm::Var(0))),
            ExecTerm::Const(7),
        ),
    }] };
    let target = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Pred1(41,
            Box::new(ExecTerm::App1(40, Box::new(ExecTerm::Const(8))))),
    }] };
    let certificate = SuperpositionCertificate {
        source,
        target,
        source_freshening: vec![ExecBinding {
            variable: 0, replacement: ExecTerm::Var(100),
        }],
        target_freshening: Vec::new(),
        source_equality_index: 0,
        target_literal_index: 0,
        target_argument_slot: 0,
        target_path: Vec::new(),
        fresh_target_path: Vec::new(),
        unifier: vec![ExecBinding {
            variable: 100, replacement: ExecTerm::Const(8),
        }],
        conclusion: ExecClause { literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(41, Box::new(ExecTerm::Const(7))),
        }] },
    };
    check_superposition_and_replay::<D>(&certificate, 1000)
}

fn copy_literal(literal: &ExecLiteral) -> (copy: ExecLiteral)
    ensures view_literal(copy) == view_literal(*literal)
{
    ExecLiteral { positive: literal.positive, atom: copy_atom(&literal.atom) }
}

fn append_literal_copy(literals: &mut Vec<ExecLiteral>, literal: &ExecLiteral)
    ensures final(literals)@.len() == old(literals)@.len() + 1,
        forall|j: int| 0 <= j < old(literals)@.len()
            ==> final(literals)@[j] == old(literals)@[j],
        view_literal(final(literals)@[old(literals)@.len() as int]) == view_literal(*literal)
{
    literals.push(copy_literal(literal));
    assert(literals@.len() == old(literals)@.len() + 1);
    assert(view_literal(literals@[old(literals)@.len() as int]) == view_literal(*literal));
}

fn copy_clause_exec(clause: &ExecClause) -> (copy: ExecClause)
    ensures view_clause(copy) == view_clause(*clause),
        copy.literals@.len() == clause.literals@.len(),
        forall|i: int| 0 <= i < copy.literals@.len()
            ==> view_literal(copy.literals@[i]) == view_literal(clause.literals@[i])
{
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            literals@.len() == i,
            forall|j: int| 0 <= j < i as int
                ==> view_literal(literals@[j]) == view_literal(clause.literals@[j]),
        decreases clause.literals.len() - i
    {
        append_literal_copy(&mut literals, &clause.literals[i]);
        i += 1;
    }
    let copy = ExecClause { literals };
    assert(copy.literals@.len() == clause.literals@.len());
    assert forall|j: int| 0 <= j < copy.literals@.len()
        implies view_literal(copy.literals@[j]) == view_literal(clause.literals@[j]) by {
        assert(j < i as int);
    }
    assert(view_clause(copy).literals =~= view_clause(*clause).literals);
    assert(view_clause(copy) == view_clause(*clause));
    copy
}

fn build_superposition_conclusion_exec(
    source: &ExecClause,
    source_equality_index: usize,
    rewritten_target: &ExecClause,
) -> (conclusion: ExecClause)
    requires source_equality_index < source.literals.len(),
        source.literals.len() - 1 + rewritten_target.literals.len() <= usize::MAX,
    ensures view_clause(conclusion).literals.len()
            == source.literals.len() - 1 + rewritten_target.literals.len(),
        forall|k: int| 0 <= k < view_clause(conclusion).literals.len()
            ==> view_clause(conclusion).literals[k]
                == if k < source.literals.len() as int - 1 {
                    view_literal(source.literals@[if k < source_equality_index as int {
                        k
                    } else {
                        k + 1
                    }])
                } else {
                    view_literal(rewritten_target.literals@[
                        k - (source.literals.len() as int - 1)])
                }
{
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut i: usize = 0;
    while i < source.literals.len()
        invariant i <= source.literals.len(),
            literals@.len() == if i <= source_equality_index {
                i as int
            } else {
                i as int - 1
            },
            forall|k: int| 0 <= k < literals@.len()
                ==> view_literal(literals@[k])
                    == view_literal(source.literals@[if k < source_equality_index as int {
                        k
                    } else {
                        k + 1
                    }]),
        decreases source.literals.len() - i
    {
        if i != source_equality_index {
            let before_len = literals.len();
            append_literal_copy(&mut literals, &source.literals[i]);
            assert forall|k: int| 0 <= k < literals@.len()
                implies view_literal(literals@[k])
                    == view_literal(source.literals@[if k < source_equality_index as int {
                        k
                    } else {
                        k + 1
                    }]) by {
                if k < before_len as int {
                } else {
                    assert(k == before_len as int);
                    assert(k == if i <= source_equality_index {
                        i as int
                    } else {
                        i as int - 1
                    });
                    assert(i != source_equality_index);
                    assert(if i < source_equality_index {
                        k == i as int
                    } else {
                        k + 1 == i as int
                    });
                    assert(view_literal(literals@[k]) == view_literal(source.literals@[i as int]));
                }
            }
        }
        i += 1;
    }
    let mut j: usize = 0;
    assert(literals@.len() == source.literals.len() as int - 1);
    while j < rewritten_target.literals.len()
        invariant j <= rewritten_target.literals.len(),
            literals@.len() == source.literals.len() - 1 + j,
            forall|k: int| 0 <= k < literals@.len()
                ==> view_literal(literals@[k])
                    == if k < source.literals.len() as int - 1 {
                        view_literal(source.literals@[if k < source_equality_index as int {
                            k
                        } else {
                            k + 1
                        }])
                    } else {
                        view_literal(rewritten_target.literals@[
                            k - (source.literals.len() as int - 1)])
                    },
        decreases rewritten_target.literals.len() - j
    {
        let before_len = literals.len();
        append_literal_copy(&mut literals, &rewritten_target.literals[j]);
        assert forall|k: int| 0 <= k < literals@.len()
            implies view_literal(literals@[k])
                == if k < source.literals.len() as int - 1 {
                    view_literal(source.literals@[if k < source_equality_index as int {
                        k
                    } else {
                        k + 1
                    }])
                } else {
                    view_literal(rewritten_target.literals@[
                        k - (source.literals.len() as int - 1)])
                } by {
            if k < before_len as int {
            } else {
                assert(k == before_len as int);
                assert(k == source.literals.len() as int - 1 + j as int);
                assert(k - (source.literals.len() as int - 1) == j as int);
                assert(view_literal(literals@[k])
                    == view_literal(rewritten_target.literals@[j as int]));
            }
        }
        j += 1;
    }
    let conclusion = ExecClause { literals };
    assert(view_clause(conclusion).literals.len() == source.literals.len() - 1
        + rewritten_target.literals.len());
    conclusion
}

fn build_superposition_conclusion_exec_with_work(
    source: &ExecClause,
    source_equality_index: usize,
    rewritten_target: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires source_equality_index < source.literals.len(),
        *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view_clause(result.unwrap()).literals.len()
            == source.literals.len() - 1 + rewritten_target.literals.len(),
        result.is_some() ==> forall|k: int| 0 <= k < view_clause(result.unwrap()).literals.len()
            ==> view_clause(result.unwrap()).literals[k]
                == if k < source.literals.len() as int - 1 {
                    view_literal(source.literals@[if k < source_equality_index as int {
                        k
                    } else {
                        k + 1
                    }])
                } else {
                    view_literal(rewritten_target.literals@[
                        k - (source.literals.len() as int - 1)])
                }
{
    if rewritten_target.literals.len() > usize::MAX - (source.literals.len() - 1) {
        return None;
    }
    // Charge both input clauses before copying the resolvent literals.
    if !charge_clause_structure(source, work, work_limit)
        || !charge_clause_structure(rewritten_target, work, work_limit)
    {
        return None;
    }
    Some(build_superposition_conclusion_exec(source, source_equality_index, rewritten_target))
}

proof fn exact_resolvent_width_decomposition(
    source: Clause,
    source_equality_index: int,
    target: Clause,
    target_literal_index: int,
)
    requires
        0 <= source_equality_index < source.literals.len(),
        0 <= target_literal_index < target.literals.len(),
    ensures source.literals.subrange(0, source_equality_index)
            + source.literals.subrange(source_equality_index + 1, source.literals.len() as int)
            + target.literals
        == source.literals.subrange(0, source_equality_index)
            + source.literals.subrange(source_equality_index + 1, source.literals.len() as int)
            + target.literals.update(target_literal_index,
                target.literals[target_literal_index])
{
    assert(target.literals.update(target_literal_index,
        target.literals[target_literal_index]) == target.literals);
}

fn copy_atom(atom: &ExecAtom) -> (copy: ExecAtom)
    ensures view_atom(copy) == view_atom(*atom)
    decreases atom
{
    match atom {
        ExecAtom::Pred0(p) => ExecAtom::Pred0(*p),
        ExecAtom::Pred1(p, arg) => ExecAtom::Pred1(*p, Box::new(copy_term(arg))),
        ExecAtom::Pred2(p, left, right) => ExecAtom::Pred2(
            *p, Box::new(copy_term(left)), Box::new(copy_term(right)),
        ),
        ExecAtom::Eq(left, right) => ExecAtom::Eq(copy_term(left), copy_term(right)),
    }
}

fn replace_atom_position_exec(
    atom: &ExecAtom,
    slot: u64,
    path: &Vec<u64>,
    replacement: &ExecTerm,
) -> (result: Option<ExecAtom>)
    ensures match result {
        Some(replaced) => replace_atom_at_position(
            view_atom(*atom), slot as nat, view_position(path@), view(*replacement),
        ) == Some(view_atom(replaced)),
        None => replace_atom_at_position(
            view_atom(*atom), slot as nat, view_position(path@), view(*replacement),
        ) == None,
    }
    decreases atom
{
    match atom {
        ExecAtom::Pred0(_) => None,
        ExecAtom::Pred1(p, arg) => {
            if slot == 0 {
                match replace_at_exec(arg, path, replacement, 0) {
                    Some(arg2) => Some(ExecAtom::Pred1(*p, Box::new(arg2))),
                    None => None,
                }
            } else {
                None
            }
        },
        ExecAtom::Pred2(p, left, right) => {
            if slot == 0 {
                match replace_at_exec(left, path, replacement, 0) {
                    Some(left2) => Some(ExecAtom::Pred2(
                        *p, Box::new(left2), Box::new(copy_term(right)),
                    )),
                    None => None,
                }
            } else if slot == 1 {
                match replace_at_exec(right, path, replacement, 0) {
                    Some(right2) => Some(ExecAtom::Pred2(
                        *p, Box::new(copy_term(left)), Box::new(right2),
                    )),
                    None => None,
                }
            } else {
                None
            }
        },
        ExecAtom::Eq(left, right) => {
            if slot == 0 {
                match replace_at_exec(left, path, replacement, 0) {
                    Some(left2) => Some(ExecAtom::Eq(left2, copy_term(right))),
                    None => None,
                }
            } else if slot == 1 {
                match replace_at_exec(right, path, replacement, 0) {
                    Some(right2) => Some(ExecAtom::Eq(copy_term(left), right2)),
                    None => None,
                }
            } else {
                None
            }
        },
    }
}

fn replace_literal_position_exec(
    literal: &ExecLiteral,
    slot: u64,
    path: &Vec<u64>,
    replacement: &ExecTerm,
) -> (result: Option<ExecLiteral>)
    ensures match result {
        Some(replaced) => replace_literal_at_position(
            view_literal(*literal), slot as nat, view_position(path@), view(*replacement),
        ) == Some(view_literal(replaced)),
        None => replace_literal_at_position(
            view_literal(*literal), slot as nat, view_position(path@), view(*replacement),
        ) == None,
    }
{
    match replace_atom_position_exec(&literal.atom, slot, path, replacement) {
        Some(atom2) => Some(ExecLiteral { positive: literal.positive, atom: atom2 }),
        None => None,
    }
}

fn executable_literal_replay_examples()
{
    let literal = ExecLiteral {
        positive: true,
        atom: ExecAtom::Pred2(
            12,
            Box::new(ExecTerm::Const(1)),
            Box::new(ExecTerm::App2(
                3,
                Box::new(ExecTerm::Var(4)),
                Box::new(ExecTerm::Const(5)),
            )),
        ),
    };
    let bindings = vec![ExecBinding {
        variable: 4,
        replacement: ExecTerm::Const(9),
    }];
    let instance = substitute_literal_exec(&literal, &bindings);
    assert(view_literal(instance) == substitute_literal(view_literal(literal), view_subst(bindings@)));

    let path = Vec::<u64>::new();
    let replacement = ExecTerm::Const(7);
    let rewritten = replace_literal_position_exec(&literal, 1u64, &path, &replacement);
    assert(rewritten.is_some());
    assert(view_literal(rewritten.unwrap()) == Literal {
        positive: true,
        atom: Atom::Pred2(
            12,
            Box::new(Term::Const(1)),
            Box::new(Term::Const(7)),
        ),
    });

    let bad_slot = replace_literal_position_exec(&literal, 2u64, &path, &replacement);
    assert(bad_slot.is_none());
}

fn check_domain_unique(bindings: &Vec<ExecBinding>, work_limit: usize) -> (unique: bool)
    ensures unique == ((bindings.len() == 0
        || bindings.len() <= work_limit / bindings.len())
        && domain_unique(view_subst(bindings@)))
{
    // This nested scan performs at most n*n comparisons. Refuse before
    // starting if that work cannot fit in the supplied budget.
    if bindings.len() > 0 && bindings.len() > work_limit / bindings.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < bindings.len()
        invariant
            i <= bindings.len(),
            forall|p: int, q: int|
                #![auto]
                0 <= p < i as int && p < q < bindings@.len() as int
                    ==> bindings@[p].variable != bindings@[q].variable,
        decreases bindings.len() - i
    {
        assert(i < bindings.len());
        let mut j: usize = i + 1;
        while j < bindings.len()
            invariant
                i < bindings.len(),
                i < j <= bindings.len(),
                forall|p: int, q: int|
                    #![auto]
                    0 <= p < i as int && p < q < bindings@.len() as int
                        ==> bindings@[p].variable != bindings@[q].variable,
                forall|k: int| i < k < j as int
                    ==> bindings@[i as int].variable != bindings@[k].variable,
            decreases bindings.len() - j
        {
            assert(j < bindings.len());
            assert forall|k: int| i < k < j as int
                implies bindings@[i as int].variable != bindings@[k].variable by {
                assert(k < bindings@.len());
                assert(bindings@[i as int].variable != bindings@[k].variable);
            }
            if bindings[i].variable == bindings[j].variable {
                proof {
                    let p = i as int;
                    let q = j as int;
                    assert(0 <= p && p < q && q < bindings@.len());
                    assert(bindings@[p].variable == bindings@[q].variable);
                    assert(!domain_unique(view_subst(bindings@))) by {
                        assert(!(view_subst(bindings@).bindings[p].0
                            != view_subst(bindings@).bindings[q].0));
                    }
                }
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    assert(domain_unique(view_subst(bindings@)));
    true
}

fn check_domain_unique_with_work(
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (unique: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        unique ==> domain_unique(view_subst(bindings@))
{
    let mut i: usize = 0;
    while i < bindings.len()
        invariant
            i <= bindings.len(),
            *work <= work_limit,
            forall|p: int, q: int|
                #![auto]
                0 <= p < i as int && p < q < bindings@.len() as int
                    ==> bindings@[p].variable != bindings@[q].variable,
        decreases bindings.len() - i
    {
        if !consume_work(work, work_limit) { return false; }
        let mut j: usize = i + 1;
        while j < bindings.len()
            invariant
                i < bindings.len(),
                i < j <= bindings.len(),
                *work <= work_limit,
                forall|p: int, q: int|
                    #![auto]
                    0 <= p < i as int && p < q < bindings@.len() as int
                        ==> bindings@[p].variable != bindings@[q].variable,
                forall|k: int| i < k < j as int
                    ==> bindings@[i as int].variable != bindings@[k].variable,
            decreases bindings.len() - j
        {
            if !consume_work(work, work_limit) { return false; }
            if bindings[i].variable == bindings[j].variable {
                return false;
            }
            j += 1;
        }
        assert forall|k: int| i < k < bindings@.len() as int
            implies bindings@[i as int].variable != bindings@[k].variable by {
            assert(k < j as int);
        }
        i += 1;
    }
    assert forall|p: int, q: int|
        0 <= p < q < bindings@.len() as int
        implies bindings@[p].variable != bindings@[q].variable by {
        assert(p < i as int);
    }
    assert(domain_unique(view_subst(bindings@)));
    true
}

fn copy_term(term: &ExecTerm) -> (copy: ExecTerm)
    ensures view(copy) == view(*term)
    decreases term
{
    match term {
        ExecTerm::Var(v) => ExecTerm::Var(*v),
        ExecTerm::Const(c) => ExecTerm::Const(*c),
        ExecTerm::App1(f, child) => ExecTerm::App1(*f, Box::new(copy_term(child))),
        ExecTerm::App2(f, left, right) => ExecTerm::App2(
            *f,
            Box::new(copy_term(left)),
            Box::new(copy_term(right)),
        ),
    }
}

fn charge_term_structure(term: &ExecTerm, work: &mut usize, limit: usize) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
    decreases term
{
    if *work >= limit { return false; }
    *work += 1;
    match term {
        ExecTerm::Var(_) | ExecTerm::Const(_) => true,
        ExecTerm::App1(_, child) => charge_term_structure(child, work, limit),
        ExecTerm::App2(_, left, right) => {
            if !charge_term_structure(left, work, limit) { return false; }
            charge_term_structure(right, work, limit)
        },
    }
}

fn charge_atom_structure(atom: &ExecAtom, work: &mut usize, limit: usize) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
    decreases atom
{
    if *work >= limit { return false; }
    *work += 1;
    match atom {
        ExecAtom::Pred0(_) => true,
        ExecAtom::Pred1(_, arg) => charge_term_structure(arg, work, limit),
        ExecAtom::Pred2(_, left, right) => {
            if !charge_term_structure(left, work, limit) { return false; }
            charge_term_structure(right, work, limit)
        },
        ExecAtom::Eq(left, right) => {
            if !charge_term_structure(left, work, limit) { return false; }
            charge_term_structure(right, work, limit)
        },
    }
}

fn charge_clause_structure(clause: &ExecClause, work: &mut usize, limit: usize) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(), *work <= limit
        decreases clause.literals.len() - i
    {
        if *work >= limit { return false; }
        *work += 1;
        if !charge_atom_structure(&clause.literals[i].atom, work, limit) { return false; }
        i += 1;
    }
    true
}

fn charge_binding_structure(bindings: &Vec<ExecBinding>, work: &mut usize, limit: usize)
    -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    let mut i: usize = 0;
    while i < bindings.len()
        invariant i <= bindings.len(), *work <= limit
        decreases bindings.len() - i
    {
        if *work >= limit { return false; }
        *work += 1;
        if !charge_term_structure(&bindings[i].replacement, work, limit) { return false; }
        i += 1;
    }
    true
}

fn charge_u64_sequence(path: &Vec<u64>, work: &mut usize, limit: usize) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if path.len() > limit - *work { return false; }
    *work += path.len();
    true
}

fn charge_certificate_structure(
    certificate: &SuperpositionCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.source, work, limit)
        || !charge_clause_structure(&certificate.target, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.source_freshening, work, limit)
        || !charge_binding_structure(&certificate.target_freshening, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
        || !charge_u64_sequence(&certificate.target_path, work, limit)
        || !charge_u64_sequence(&certificate.fresh_target_path, work, limit)
    {
        return false;
    }
    true
}

fn charge_first_order_resolution_certificate(
    certificate: &FirstOrderResolutionCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.left, work, limit)
        || !charge_clause_structure(&certificate.right, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.left_freshening, work, limit)
        || !charge_binding_structure(&certificate.right_freshening, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
    {
        return false;
    }
    true
}

fn charge_equality_resolution_certificate(
    certificate: &EqualityResolutionCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.clause, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
    {
        return false;
    }
    true
}

fn charge_clause_factoring_certificate(
    certificate: &ClauseFactoringCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.clause, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
    {
        return false;
    }
    true
}

fn charge_equality_factoring_certificate(
    certificate: &EqualityFactoringCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.clause, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
    {
        return false;
    }
    true
}

fn charge_subsumption_resolution_certificate(
    certificate: &SubsumptionResolutionCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.target, work, limit)
        || !charge_clause_structure(&certificate.active, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.active_freshening, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
    {
        return false;
    }
    if limit - *work < certificate.matches.len() {
        return false;
    }
    *work += certificate.matches.len();
    true
}

fn charge_weakening_certificate(
    certificate: &WeakeningCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.parent, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
    {
        return false;
    }
    if limit - *work < certificate.inclusions.len() {
        return false;
    }
    *work += certificate.inclusions.len();
    true
}

fn charge_demodulation_certificate(
    certificate: &DemodulationCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.target, work, limit)
        || !charge_clause_structure(&certificate.equality, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.equality_freshening, work, limit)
        || !charge_binding_structure(&certificate.unifier, work, limit)
        || !charge_u64_sequence(&certificate.raw_target_path, work, limit)
        || !charge_u64_sequence(&certificate.fresh_target_path, work, limit)
    {
        return false;
    }
    true
}

fn charge_instantiation_certificate(
    certificate: &InstantiationCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.parent, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.substitution, work, limit)
    {
        return false;
    }
    true
}

fn charge_condensation_certificate(
    certificate: &CondensationCertificate,
    work: &mut usize,
    limit: usize,
) -> (ok: bool)
    requires *work <= limit
    ensures *final(work) <= limit
{
    if !charge_clause_structure(&certificate.parent, work, limit)
        || !charge_clause_structure(&certificate.conclusion, work, limit)
        || !charge_binding_structure(&certificate.substitution, work, limit)
    {
        return false;
    }
    if limit - *work < certificate.inclusions.len() {
        return false;
    }
    *work += certificate.inclusions.len();
    true
}

fn lookup_exec(bindings: &Vec<ExecBinding>, variable: u64) -> (result: Option<ExecTerm>)
    ensures
        match result {
            Some(t) => Some(view(t)) == lookup(view_subst(bindings@), variable),
            None => lookup(view_subst(bindings@), variable) == None,
        }
{
    let mut i: usize = bindings.len();
    while i > 0
        invariant
            i <= bindings.len(),
            lookup_rec(view_subst(bindings@).bindings, variable, i as nat)
                == lookup(view_subst(bindings@), variable),
        decreases i,
    {
        i -= 1;
        if bindings[i].variable == variable {
            return Some(copy_term(&bindings[i].replacement));
        }
    }
    None
}

fn lookup_exec_with_work(
    bindings: &Vec<ExecBinding>,
    variable: u64,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<Option<ExecTerm>>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> match result.unwrap() {
            Some(term) => Some(view(term)) == lookup(view_subst(bindings@), variable),
            None => lookup(view_subst(bindings@), variable) == None,
        }
{
    let mut i: usize = bindings.len();
    while i > 0
        invariant i <= bindings.len(),
            *work <= work_limit,
            lookup_rec(view_subst(bindings@).bindings, variable, i as nat)
                == lookup(view_subst(bindings@), variable),
        decreases i
    {
        i -= 1;
        // Charge each binding-domain comparison and every node copied from a
        // matching replacement term.
        if !consume_work(work, work_limit) { return None; }
        if bindings[i].variable == variable {
            if !charge_term_structure(&bindings[i].replacement, work, work_limit) {
                return None;
            }
            return Some(Some(copy_term(&bindings[i].replacement)));
        }
    }
    Some(None)
}

fn apply_exec(term: &ExecTerm, bindings: &Vec<ExecBinding>) -> (result: ExecTerm)
    ensures view(result) == apply(view(*term), view_subst(bindings@))
    decreases term
{
    match term {
        ExecTerm::Var(v) => match lookup_exec(bindings, *v) {
            Some(t) => t,
            None => ExecTerm::Var(*v),
        },
        ExecTerm::Const(c) => ExecTerm::Const(*c),
        ExecTerm::App1(f, child) => ExecTerm::App1(
            *f,
            Box::new(apply_exec(child, bindings)),
        ),
        ExecTerm::App2(f, left, right) => ExecTerm::App2(
            *f,
            Box::new(apply_exec(left, bindings)),
            Box::new(apply_exec(right, bindings)),
        ),
    }
}

fn apply_exec_with_work(
    term: &ExecTerm,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecTerm>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view(result.unwrap()) == apply(view(*term), view_subst(bindings@)),
    decreases term
{
    // Charge each term node visited during substitution materialization.
    if !consume_work(work, work_limit) { return None; }
    match term {
        ExecTerm::Var(v) => {
            let Some(mapped) = lookup_exec_with_work(bindings, *v, work, work_limit) else {
                return None;
            };
            match mapped {
                Some(replacement) => Some(replacement),
                None => Some(ExecTerm::Var(*v)),
            }
        },
        ExecTerm::Const(c) => Some(ExecTerm::Const(*c)),
        ExecTerm::App1(f, child) => {
            let Some(child2) = apply_exec_with_work(child, bindings, work, work_limit) else {
                return None;
            };
            Some(ExecTerm::App1(*f, Box::new(child2)))
        },
        ExecTerm::App2(f, left, right) => {
            let Some(left2) = apply_exec_with_work(left, bindings, work, work_limit) else {
                return None;
            };
            let Some(right2) = apply_exec_with_work(right, bindings, work, work_limit) else {
                return None;
            };
            Some(ExecTerm::App2(*f, Box::new(left2), Box::new(right2)))
        },
    }
}

/// Structural comparison refined to equality in the first-order model.
fn same_term(left: &ExecTerm, right: &ExecTerm) -> (same: bool)
    ensures same == (view(*left) == view(*right))
    decreases left
{
    match (left, right) {
        (ExecTerm::Var(x), ExecTerm::Var(y)) => x == y,
        (ExecTerm::Const(x), ExecTerm::Const(y)) => x == y,
        (ExecTerm::App1(f, l), ExecTerm::App1(g, r)) => *f == *g && same_term(l, r),
        (ExecTerm::App2(f, ll, lr), ExecTerm::App2(g, rl, rr)) => {
            *f == *g && same_term(ll, rl) && same_term(lr, rr)
        },
        _ => false,
    }
}

fn same_term_with_work(
    left: &ExecTerm,
    right: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (view(*left) == view(*right)),
    decreases left
{
    // Charge one unit for each compared term-node pair.
    if !consume_work(work, work_limit) { return None; }
    match (left, right) {
        (ExecTerm::Var(x), ExecTerm::Var(y)) => Some(*x == *y),
        (ExecTerm::Const(x), ExecTerm::Const(y)) => Some(*x == *y),
        (ExecTerm::App1(f, l), ExecTerm::App1(g, r)) => {
            if *f != *g { return Some(false); }
            same_term_with_work(l, r, work, work_limit)
        },
        (ExecTerm::App2(f, ll, lr), ExecTerm::App2(g, rl, rr)) => {
            if *f != *g { return Some(false); }
            let Some(left_same) = same_term_with_work(ll, rl, work, work_limit) else {
                return None;
            };
            if !left_same { return Some(false); }
            same_term_with_work(lr, rr, work, work_limit)
        },
        _ => Some(false),
    }
}

fn same_atom(left: &ExecAtom, right: &ExecAtom) -> (same: bool)
    ensures same == (view_atom(*left) == view_atom(*right))
    decreases left
{
    match (left, right) {
        (ExecAtom::Pred0(p), ExecAtom::Pred0(q)) => p == q,
        (ExecAtom::Pred1(p, a), ExecAtom::Pred1(q, b)) => *p == *q && same_term(a, b),
        (ExecAtom::Pred2(p, a1, a2), ExecAtom::Pred2(q, b1, b2)) =>
            *p == *q && same_term(a1, b1) && same_term(a2, b2),
        (ExecAtom::Eq(a1, a2), ExecAtom::Eq(b1, b2)) =>
            same_term(a1, b1) && same_term(a2, b2),
        _ => false,
    }
}

/// Equality atoms are symmetric for resolution pivots; predicate arguments
/// remain ordered. This comparison is deliberately separate from `same_atom`
/// because the other replay rules use exact atom identity.
fn same_symmetric_equality(left: &ExecAtom, right: &ExecAtom) -> (same: bool)
    ensures same == match (view_atom(*left), view_atom(*right)) {
        (Atom::Eq(s, t), Atom::Eq(u, v)) => s == v && t == u,
        _ => false,
    }
    decreases left
{
    match (left, right) {
        (ExecAtom::Eq(a, b), ExecAtom::Eq(c, d)) => same_term(a, d) && same_term(b, c),
        _ => false,
    }
}

fn same_atom_with_work(
    left: &ExecAtom,
    right: &ExecAtom,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (view_atom(*left) == view_atom(*right))
{
    // Charge both operands before the exact recursive atom comparison.
    if !charge_atom_structure(left, work, work_limit)
        || !charge_atom_structure(right, work, work_limit)
    {
        return None;
    }
    Some(same_atom(left, right))
}

fn same_symmetric_equality_with_work(
    left: &ExecAtom,
    right: &ExecAtom,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == match (view_atom(*left), view_atom(*right)) {
            (Atom::Eq(s, t), Atom::Eq(u, v)) => s == v && t == u,
            _ => false,
        }
{
    // Equality symmetry still compares both complete term structures.
    if !charge_atom_structure(left, work, work_limit)
        || !charge_atom_structure(right, work, work_limit)
    {
        return None;
    }
    Some(same_symmetric_equality(left, right))
}

fn same_literal(left: &ExecLiteral, right: &ExecLiteral) -> (same: bool)
    ensures same == (view_literal(*left) == view_literal(*right))
{
    left.positive == right.positive && same_atom(&left.atom, &right.atom)
}

fn same_literal_with_work(
    left: &ExecLiteral,
    right: &ExecLiteral,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (view_literal(*left) == view_literal(*right))
{
    // Charge literal polarity and both atom structures before recursive match.
    if !consume_work(work, work_limit)
        || !charge_atom_structure(&left.atom, work, work_limit)
        || !charge_atom_structure(&right.atom, work, work_limit)
    {
        return None;
    }
    Some(same_literal(left, right))
}

fn same_clause(left: &ExecClause, right: &ExecClause) -> (same: bool)
    ensures same ==> clause_equal(view_clause(*left), view_clause(*right))
{
    if left.literals.len() != right.literals.len() { return false; }
    let mut i: usize = 0;
    while i < left.literals.len()
        invariant
            i <= left.literals.len(),
            left.literals.len() == right.literals.len(),
            forall|j: int| 0 <= j < i as int
                ==> view_literal(left.literals@[j]) == view_literal(right.literals@[j]),
        decreases left.literals.len() - i
    {
        if !same_literal(&left.literals[i], &right.literals[i]) {
            return false;
        }
        i += 1;
    }
    assert forall|j: int| 0 <= j < left.literals@.len()
        implies view_literal(left.literals@[j]) == view_literal(right.literals@[j]) by {
        assert(j < i as int);
    }
    true
}

fn same_clause_exact(left: &ExecClause, right: &ExecClause) -> (same: bool)
    ensures same ==> clause_equal(view_clause(*left), view_clause(*right))
{
    if left.literals.len() != right.literals.len() { return false; }
    let mut i: usize = 0;
    while i < left.literals.len()
        invariant
            i <= left.literals.len(),
            left.literals.len() == right.literals.len(),
            forall|j: int| 0 <= j < i as int
                ==> view_literal(left.literals@[j]) == view_literal(right.literals@[j]),
        decreases left.literals.len() - i
    {
        let same = same_literal(&left.literals[i], &right.literals[i]);
        if !same { return false; }
        i += 1;
    }
    assert forall|j: int| 0 <= j < left.literals@.len()
        implies view_literal(left.literals@[j]) == view_literal(right.literals@[j]) by {
        assert(j < i as int);
    }
    true
}

fn same_clause_exact_with_work(
    left: &ExecClause,
    right: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() && result.unwrap() ==> clause_equal(view_clause(*left), view_clause(*right))
{
    // Charge both compared clause structures before exact ordered comparison.
    if !charge_clause_structure(left, work, work_limit)
        || !charge_clause_structure(right, work, work_limit)
    {
        return None;
    }
    Some(same_clause_exact(left, right))
}

/// A completed exact comparison is true only when the clauses are equal. Work
/// exhaustion is deliberately collapsed to false here because the structural
/// preflight rejects both mismatches and incomplete comparisons.
fn same_clause_exact_checked_with_work(
    left: &ExecClause,
    right: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (same: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        same ==> clause_equal(view_clause(*left), view_clause(*right))
{
    match same_clause_exact_with_work(left, right, work, work_limit) {
        Some(same) => same,
        None => false,
    }
}

fn apply_variable_swaps_to_clause_with_work(
    clause: &ExecClause,
    swaps: &Vec<(u64, u64)>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view_clause(result.unwrap())
            == apply_variable_swap_sequence(
                view_clause(*clause), swaps@, swaps@.len() as nat,
            )
{
    if swaps.len() > MAX_ALPHA_RENAMING_SWAPS {
        return None;
    }
    // The initial copy is charged once; each transposition below is charged
    // while the whole clause is substituted and materialized.
    if !charge_clause_structure(clause, work, work_limit) {
        return None;
    }
    let mut current = copy_clause_exec(clause);
    let mut i: usize = 0;
    while i < swaps.len()
        invariant
            i <= swaps.len(),
            swaps.len() <= MAX_ALPHA_RENAMING_SWAPS,
            *work <= work_limit,
            i as nat <= swaps@.len(),
            view_clause(current)
                == apply_variable_swap_sequence(view_clause(*clause), swaps@, i as nat),
        decreases swaps.len() - i
    {
        if !consume_work(work, work_limit) {
            return None;
        }
        let left = swaps[i].0;
        let right = swaps[i].1;
        let bindings: Vec<ExecBinding> = if left == right {
            vec![ExecBinding {
                variable: left,
                replacement: ExecTerm::Var(left),
            }]
        } else {
            vec![
                ExecBinding {
                    variable: left,
                    replacement: ExecTerm::Var(right),
                },
                ExecBinding {
                    variable: right,
                    replacement: ExecTerm::Var(left),
                },
            ]
        };
        let Some(next) = substitute_clause_exec_with_work(
            &current, &bindings, work, work_limit,
        ) else {
            return None;
        };
        assert(view_subst(bindings@).bindings
            =~= variable_swap_substitution(left, right).bindings) by {
            reveal(view_subst);
            reveal(view);
            reveal(variable_swap_substitution);
        }
        assert(view_subst(bindings@) == variable_swap_substitution(left, right));
        assert(view_clause(next)
            == apply_variable_swap_sequence(view_clause(*clause), swaps@, (i + 1) as nat)) by {
            reveal(apply_variable_swap_sequence);
        }
        current = next;
        i += 1;
    }
    Some(current)
}

/// Compare a parent after a sequence of bijective variable transpositions and
/// a witnessed literal permutation. Every transformation and comparison uses
/// the same caller-owned work meter.
fn same_clause_alpha_permutation_with_work(
    original: &ExecClause,
    reordered: &ExecClause,
    swaps: &Vec<(u64, u64)>,
    order: &Vec<usize>,
    inverse: &Vec<usize>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result == Some(true) ==> (
            apply_variable_swap_sequence(
                view_clause(*original), swaps@, swaps@.len() as nat,
            ).literals.len()
                == view_clause(*reordered).literals.len()
            && order@.len() == view_clause(*reordered).literals.len()
            && inverse@.len()
                == apply_variable_swap_sequence(
                    view_clause(*original), swaps@, swaps@.len() as nat,
                ).literals.len()
            && forall|i: int| 0 <= i < order@.len()
                ==> #[trigger] literal_permutation_forward_at(
                    apply_variable_swap_sequence(
                        view_clause(*original), swaps@, swaps@.len() as nat,
                    ),
                    view_clause(*reordered),
                    order@,
                    i,
                )
            && forall|i: int| 0 <= i < inverse@.len()
                ==> #[trigger] literal_permutation_inverse_at(order@, inverse@, i)
        )
{
    if swaps.len() > MAX_ALPHA_RENAMING_SWAPS {
        return Some(false);
    }
    let Some(renamed) = apply_variable_swaps_to_clause_with_work(
        original, swaps, work, work_limit,
    ) else {
        return None;
    };
    let permutation_result = same_clause_permutation_with_work(
        &renamed, reordered, order, inverse, work, work_limit,
    );
    if permutation_result != Some(true) {
        return permutation_result;
    }
    assert(permutation_result == Some(true));
    let mut inverse_index: usize = 0;
    while inverse_index < inverse.len()
        invariant
            inverse_index <= inverse.len(),
            *work <= work_limit,
            forall|i: int| 0 <= i < inverse_index as int
                ==> #[trigger] literal_permutation_inverse_at(order@, inverse@, i),
        decreases inverse.len() - inverse_index
    {
        if !consume_work(work, work_limit) {
            return None;
        }
        let reordered_index = inverse[inverse_index];
        if reordered_index >= order.len() || order[reordered_index] != inverse_index {
            return Some(false);
        }
        assert(literal_permutation_inverse_at(
            order@,
            inverse@,
            inverse_index as int,
        ));
        inverse_index += 1;
    }
    assert(inverse_index == inverse.len());
    assert forall|i: int| 0 <= i < inverse@.len()
        implies #[trigger] literal_permutation_inverse_at(order@, inverse@, i) by {
        assert(i < inverse_index as int);
    }
    assert(view_clause(renamed)
        == apply_variable_swap_sequence(
            view_clause(*original), swaps@, swaps@.len() as nat,
        ));
    assert forall|i: int| 0 <= i < order@.len()
        implies #[trigger] literal_permutation_forward_at(
            apply_variable_swap_sequence(
                view_clause(*original), swaps@, swaps@.len() as nat,
            ),
            view_clause(*reordered),
            order@,
            i,
        ) by {
        assert(literal_permutation_forward_at(
            view_clause(renamed), view_clause(*reordered), order@, i,
        ));
    }
    assert forall|i: int| 0 <= i < inverse@.len()
        implies #[trigger] literal_permutation_inverse_at(order@, inverse@, i) by {
        assert(permutation_result == Some(true));
        assert(i < inverse_index as int);
    }
    Some(true)
}

/// Compare clauses under a caller-supplied literal-position permutation.
/// Every occurrence is matched, so duplicates cannot be added or removed.
/// The returned `None` means the shared work ceiling was exhausted.
fn same_clause_permutation_with_work(
    original: &ExecClause,
    reordered: &ExecClause,
    order: &Vec<usize>,
    inverse: &Vec<usize>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result == Some(true) ==> (
            view_clause(*original).literals.len() == view_clause(*reordered).literals.len()
                && order@.len() == view_clause(*reordered).literals.len()
                && inverse@.len() == view_clause(*original).literals.len()
                && forall|i: int| 0 <= i < order@.len()
                    ==> #[trigger] literal_permutation_forward_at(
                        view_clause(*original), view_clause(*reordered), order@, i,
                    )
                && forall|i: int| 0 <= i < inverse@.len()
                    ==> #[trigger] literal_permutation_inverse_at(order@, inverse@, i)
        )
{
    if original.literals.len() != reordered.literals.len()
        || order.len() != reordered.literals.len()
        || inverse.len() != original.literals.len()
    {
        return Some(false);
    }
    if !charge_clause_structure(original, work, work_limit)
        || !charge_clause_structure(reordered, work, work_limit)
    {
        return None;
    }

    let mut position: usize = 0;
    while position < order.len()
        invariant
            position <= order.len(),
            order.len() == original.literals.len(),
            inverse.len() == original.literals.len(),
            original.literals.len() == reordered.literals.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < position as int
                ==> (order@[j] as int) < original.literals@.len()
                    && view_literal(original.literals@[order@[j] as int])
                        == view_literal(reordered.literals@[j]),
        decreases order.len() - position
    {
        if !consume_work(work, work_limit) { return None; }
        let original_index = order[position];
        if original_index >= original.literals.len() { return Some(false); }
        match same_literal_with_work(
            &original.literals[original_index],
            &reordered.literals[position],
            work,
            work_limit,
        ) {
            Some(true) => {},
            Some(false) => return Some(false),
            None => return None,
        }
        assert(view_literal(original.literals@[original_index as int])
            == view_literal(reordered.literals@[position as int]));
        position += 1;
    }

    let mut original_index: usize = 0;
    while original_index < original.literals.len()
        invariant
            original_index <= original.literals.len(),
            order.len() == original.literals.len(),
            inverse.len() == original.literals.len(),
            original.literals.len() == reordered.literals.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < order@.len()
                ==> (order@[j] as int) < original.literals@.len()
                    && view_literal(original.literals@[order@[j] as int])
                        == view_literal(reordered.literals@[j]),
            forall|j: int| 0 <= j < original_index as int
                ==> (inverse@[j] as int) < order@.len()
                    && (order@[inverse@[j] as int] as int) == j,
        decreases original.literals.len() - original_index
    {
        if !consume_work(work, work_limit) { return None; }
        let reordered_index = inverse[original_index];
        if reordered_index >= order.len() { return Some(false); }
        if order[reordered_index] != original_index { return Some(false); }
        assert((inverse@[original_index as int] as int) < order@.len());
        assert((order@[inverse@[original_index as int] as int] as int)
            == original_index as int);
        original_index += 1;
    }

    assert(position == order.len());
    assert(original_index == inverse.len());
    assert forall|i: int| 0 <= i < order@.len()
        implies #[trigger] literal_permutation_forward_at(
            view_clause(*original), view_clause(*reordered), order@, i,
        ) by {
        assert(i < position as int);
        reveal(literal_permutation_forward_at);
        assert(view_clause(*reordered).literals[i]
            == view_literal(reordered.literals@[i]));
        assert(view_clause(*original).literals[order@[i] as int]
            == view_literal(original.literals@[order@[i] as int]));
    }
    assert forall|i: int| 0 <= i < inverse@.len()
        implies #[trigger] literal_permutation_inverse_at(order@, inverse@, i) by {
        assert(i < original_index as int);
        reveal(literal_permutation_inverse_at);
    }
    Some(true)
}

fn build_nullary_resolution_conclusion(left: &ExecClause, right: &ExecClause,
    left_pivot: usize, right_pivot: usize) -> (conclusion: ExecClause)
    requires left_pivot < left.literals.len(), right_pivot < right.literals.len(),
    ensures clause_equal(view_clause(conclusion), resolution_conclusion(view_clause(*left),
        view_clause(*right), left_pivot as int, right_pivot as int)),
{
    let mut literals = Vec::new();
    let mut i: usize = 0;
    while i < left.literals.len()
        invariant i <= left.literals.len(),
            literals@.len() == if i <= left_pivot { i as int } else { i as int - 1 },
            forall|j: int| 0 <= j < literals@.len()
                ==> view_literal(literals@[j]) == view_literal(left.literals@[
                    if j < left_pivot as int { j } else { j + 1 }]),
        decreases left.literals.len() - i
    {
        if i != left_pivot { append_literal_copy(&mut literals, &left.literals[i]); }
        i += 1;
    }
    let mut j: usize = 0;
    while j < right.literals.len()
        invariant j <= right.literals.len(),
            literals@.len() == left.literals.len() - 1
                + if j <= right_pivot { j as int } else { j as int - 1 },
            forall|k: int| 0 <= k < literals@.len()
                ==> view_literal(literals@[k]) == if k < left.literals.len() as int - 1 {
                    view_literal(left.literals@[if k < left_pivot as int { k } else { k + 1 }])
                } else {
                    let r = k - (left.literals.len() as int - 1);
                    view_literal(right.literals@[if r < right_pivot as int { r } else { r + 1 }])
                },
        decreases right.literals.len() - j
    {
        if j != right_pivot { append_literal_copy(&mut literals, &right.literals[j]); }
        j += 1;
    }
    let conclusion = ExecClause { literals };
    conclusion
}

fn build_nullary_resolution_conclusion_with_work(
    left: &ExecClause,
    right: &ExecClause,
    left_pivot: usize,
    right_pivot: usize,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires left_pivot < left.literals.len(),
        right_pivot < right.literals.len(),
        *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> clause_equal(view_clause(result.unwrap()),
            resolution_conclusion(view_clause(*left), view_clause(*right),
                left_pivot as int, right_pivot as int))
{
    // Charge both input clauses before copying the resolvent literals.
    if !charge_clause_structure(left, work, work_limit)
        || !charge_clause_structure(right, work, work_limit)
    {
        return None;
    }
    Some(build_nullary_resolution_conclusion(left, right, left_pivot, right_pivot))
}

fn check_nullary_resolution_with_work<D>(
    left: &ExecClause,
    right: &ExecClause,
    left_pivot: usize,
    right_pivot: usize,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
)
    -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> clause_equal(view_clause(*conclusion), resolution_conclusion(
        view_clause(*left), view_clause(*right), left_pivot as int, right_pivot as int)),
        *final(work) <= work_limit,
        accepted ==> match left.literals@[left_pivot as int].atom {
            ExecAtom::Pred0(p) => right.literals@[right_pivot as int].atom
                == ExecAtom::Pred0(p),
            _ => false,
        },
        accepted ==> left.literals@[left_pivot as int].positive
            && !right.literals@[right_pivot as int].positive,
        accepted ==> left_pivot < left.literals.len() && right_pivot < right.literals.len(),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*left), interp)
            && clause_valid(view_clause(*right), interp)
            ==> clause_valid(view_clause(*conclusion), interp),
{
    if !charge_clause_structure(left, work, work_limit)
        || !charge_clause_structure(right, work, work_limit)
        || !charge_clause_structure(conclusion, work, work_limit)
    { return false; }
    if left_pivot >= left.literals.len() || right_pivot >= right.literals.len() {
        return false;
    }
    let ExecAtom::Pred0(predicate) = left.literals[left_pivot].atom else { return false; };
    let right_literal = &right.literals[right_pivot];
    let complementary = !left.literals[left_pivot].positive && right_literal.positive
        || left.literals[left_pivot].positive && !right_literal.positive;
    if !complementary { return false; }
    let ExecAtom::Pred0(right_predicate) = right_literal.atom else { return false; };
    if right_predicate != predicate { return false; }
    if !left.literals[left_pivot].positive || right_literal.positive {
        return false;
    }
    assert(right_literal.atom == ExecAtom::Pred0(predicate));
    assert(left.literals@[left_pivot as int].atom == ExecAtom::Pred0(predicate));
    let Some(expected) = build_nullary_resolution_conclusion_with_work(
        left, right, left_pivot, right_pivot, work, work_limit,
    ) else { return false; };
    let Some(same) = same_clause_exact_with_work(
        &expected, conclusion, work, work_limit,
    ) else { return false; };
    if !same { return false; }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*left), interp)
            && clause_valid(view_clause(*right), interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
                implies clause_holds(view_clause(*conclusion), interp, valuation) by {
                assert(clause_holds(view_clause(*left), interp, valuation));
                assert(clause_holds(view_clause(*right), interp, valuation));
                nullary_predicate_resolution_sound(view_clause(*left), view_clause(*right),
                    left_pivot as int, right_pivot as int, interp, valuation);
                assert(view_clause(*conclusion).literals =~=
                    resolution_conclusion(view_clause(*left), view_clause(*right),
                        left_pivot as int, right_pivot as int).literals);
            }
        }
    }
    true
}

fn check_nullary_resolution<D>(left: &ExecClause, right: &ExecClause,
    left_pivot: usize, right_pivot: usize, conclusion: &ExecClause, work_limit: usize)
    -> (accepted: bool)
    ensures accepted ==> clause_equal(view_clause(*conclusion), resolution_conclusion(
        view_clause(*left), view_clause(*right), left_pivot as int, right_pivot as int)),
        accepted ==> match left.literals@[left_pivot as int].atom {
            ExecAtom::Pred0(p) => right.literals@[right_pivot as int].atom
                == ExecAtom::Pred0(p),
            _ => false,
        },
        accepted ==> left.literals@[left_pivot as int].positive
            && !right.literals@[right_pivot as int].positive,
        accepted ==> left_pivot < left.literals.len() && right_pivot < right.literals.len(),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*left), interp)
            && clause_valid(view_clause(*right), interp)
            ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_nullary_resolution_with_work::<D>(
        left, right, left_pivot, right_pivot, conclusion, &mut work, work_limit,
    )
}

fn check_exact_resolution_with_work<D>(
    left: &ExecClause,
    right: &ExecClause,
    lp: usize,
    rp: usize,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*left), interp) && clause_valid(view_clause(*right), interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(left, work, work_limit)
        || !charge_clause_structure(right, work, work_limit)
        || !charge_clause_structure(conclusion, work, work_limit) { return false; }
    if lp >= left.literals.len() || rp >= right.literals.len() { return false; }
    if !left.literals[lp].positive || right.literals[rp].positive { return false; }
    let Some(exact_atoms_match) = same_atom_with_work(
        &left.literals[lp].atom, &right.literals[rp].atom, work, work_limit,
    ) else { return false; };
    let atoms_match = if exact_atoms_match {
        true
    } else {
        let Some(symmetric_equality_matches) = same_symmetric_equality_with_work(
            &left.literals[lp].atom, &right.literals[rp].atom, work, work_limit,
        ) else { return false; };
        symmetric_equality_matches
    };
    if !atoms_match { return false; }
    let Some(expected) = build_nullary_resolution_conclusion_with_work(
        left, right, lp, rp, work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches { return false; }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*left), interp) && clause_valid(view_clause(*right), interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
                implies clause_holds(view_clause(*conclusion), interp, valuation) by {
                if view_atom(left.literals@[lp as int].atom)
                    == view_atom(right.literals@[rp as int].atom)
                {
                    exact_atom_resolution_sound(view_clause(*left), view_clause(*right), lp as int,
                        rp as int, interp, valuation);
                } else {
                    exact_resolution_symmetric_sound(view_clause(*left), view_clause(*right),
                        lp as int, rp as int, interp, valuation);
                }
                assert(view_clause(*conclusion).literals =~= resolution_conclusion(
                    view_clause(*left), view_clause(*right), lp as int, rp as int).literals);
            }
        }
    }
    true
}

fn check_exact_resolution<D>(left: &ExecClause, right: &ExecClause,
    lp: usize, rp: usize, conclusion: &ExecClause, work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*left), interp) && clause_valid(view_clause(*right), interp)
        ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_exact_resolution_with_work::<D>(left, right, lp, rp, conclusion, &mut work, work_limit)
}

fn check_dag_exact_resolution_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let ProofNodeKind::ExactResolution(lp, rp) = &node.kind else { return false; };
    if node.parents.len() != 2 { return false; }
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() { return false; }
    if !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    { return false; }
    // Keep node and cited-parent charges in exact-resolution replay's meter.
    if !check_exact_resolution_with_work::<D>(
        &nodes[node.parents[0]].clause, &nodes[node.parents[1]].clause,
        *lp, *rp, &node.clause, work, work_limit,
    ) { return false; }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(nodes@[node.parents@[0] as int].clause), interp));
                assert(clause_valid(view_clause(nodes@[node.parents@[1] as int].clause), interp));
            }
        }
    }
    true
}

fn check_dag_exact_resolution_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>, work_limit: usize)
    -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_exact_resolution_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_resolution_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let ProofNodeKind::Resolution(lp, rp) = &node.kind else { return false; };
    if node.parents.len() != 2 { return false; }
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() { return false; }
    if !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    { return false; }
    // Keep node and cited-parent charges in nullary-resolution replay's meter.
    let checked = check_nullary_resolution_with_work::<D>(
        &nodes[node.parents[0]].clause,
        &nodes[node.parents[1]].clause,
        *lp,
        *rp,
        &node.clause,
        work,
        work_limit,
    );
    if !checked { return false; }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(nodes@[node.parents@[0] as int].clause), interp));
                assert(clause_valid(view_clause(nodes@[node.parents@[1] as int].clause), interp));
                assert(clause_valid(view_clause(node.clause), interp));
            }
        }
    }
    true
}

fn check_dag_resolution_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>, work_limit: usize)
    -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_resolution_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_first_order_resolution_and_replay_with_work<D>(
    certificate: &FirstOrderResolutionCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.left.literals.len()
            + certificate.right.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.left), interp)
            && clause_valid(view_clause(certificate.right), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_first_order_resolution_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.left.literals.len() > work_limit
        || certificate.right.literals.len() > work_limit - certificate.left.literals.len()
    {
        return false;
    }
    let replay_work = certificate.left.literals.len() + certificate.right.literals.len();
    if certificate.conclusion.literals.len() > work_limit - replay_work {
        return false;
    }
    if certificate.left_pivot >= certificate.left.literals.len()
        || certificate.right_pivot >= certificate.right.literals.len()
    {
        return false;
    }
    if !certificate.left.literals[certificate.left_pivot].positive
        || certificate.right.literals[certificate.right_pivot].positive
    {
        return false;
    }
    let Some(left_variables) = collect_clause_variables_bounded_with_work(
        &certificate.left, work, work_limit,
    ) else {
        return false;
    };
    let Some(right_variables) = collect_clause_variables_bounded_with_work(
        &certificate.right, work, work_limit,
    ) else {
        return false;
    };
    let Some(fresh_left) = freshen_clause_apart_with_work(
        &certificate.left, &left_variables, &right_variables,
        &certificate.left_freshening, work, work_limit,
    ) else { return false; };
    let Some(fresh_left_variables) = collect_clause_variables_bounded_with_work(
        &fresh_left, work, work_limit,
    ) else {
        return false;
    };
    let mut target_avoid = Vec::new();
    if !extend_unique_with_work(&mut target_avoid, &right_variables, work, work_limit)
        || !extend_unique_with_work(&mut target_avoid, &fresh_left_variables, work, work_limit)
    {
        return false;
    }
    let Some(fresh_right) = freshen_clause_apart_with_work(
        &certificate.right, &right_variables, &target_avoid,
        &certificate.right_freshening, work, work_limit,
    ) else { return false; };

    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }
    let Some((inst_left, inst_right)) = instantiate_superposition_parents_with_work(
        &fresh_left, &fresh_right, &certificate.unifier, work, work_limit,
    ) else { return false; };
    if certificate.left_pivot >= inst_left.literals.len()
        || certificate.right_pivot >= inst_right.literals.len()
    {
        return false;
    }
    let left_pivot_atom = &inst_left.literals[certificate.left_pivot].atom;
    let right_pivot_atom = &inst_right.literals[certificate.right_pivot].atom;
    let Some(exact_atoms_match) = same_atom_with_work(
        left_pivot_atom, right_pivot_atom, work, work_limit,
    ) else { return false; };
    let atoms_match = if exact_atoms_match {
        true
    } else {
        let Some(symmetric_equality_matches) = same_symmetric_equality_with_work(
            left_pivot_atom, right_pivot_atom, work, work_limit,
        ) else { return false; };
        symmetric_equality_matches
    };
    if !atoms_match {
        return false;
    }
    let Some(expected) = build_nullary_resolution_conclusion_with_work(
        &inst_left, &inst_right, certificate.left_pivot, certificate.right_pivot,
        work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }
    proof {
        assert(view_clause(inst_left)
            == substitute_clause(
                substitute_clause(view_clause(certificate.left),
                    view_subst(certificate.left_freshening@)),
                view_subst(certificate.unifier@)));
        assert(view_clause(inst_right)
            == substitute_clause(
                substitute_clause(view_clause(certificate.right),
                    view_subst(certificate.right_freshening@)),
                view_subst(certificate.unifier@)));
        assert(view_clause(inst_left).literals[certificate.left_pivot as int].atom
            == view_atom(inst_left.literals@[certificate.left_pivot as int].atom));
        assert(view_clause(inst_right).literals[certificate.right_pivot as int].atom
            == view_atom(inst_right.literals@[certificate.right_pivot as int].atom));
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.left), interp)
            && clause_valid(view_clause(certificate.right), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            if view_atom(inst_left.literals@[certificate.left_pivot as int].atom)
                == view_atom(inst_right.literals@[certificate.right_pivot as int].atom)
            {
                assert(view_clause(inst_left).literals[certificate.left_pivot as int].atom
                    == view_clause(inst_right).literals[certificate.right_pivot as int].atom);
                standardized_first_order_resolution_sound(
                    view_clause(certificate.left),
                    view_clause(certificate.right),
                    certificate.left_pivot as int,
                    certificate.right_pivot as int,
                    view_subst(certificate.left_freshening@),
                    view_subst(certificate.right_freshening@),
                    view_subst(certificate.unifier@),
                    interp,
                );
            } else {
                assert(match (view_clause(inst_left).literals[certificate.left_pivot as int].atom,
                    view_clause(inst_right).literals[certificate.right_pivot as int].atom) {
                    (Atom::Eq(s, t), Atom::Eq(u, v)) => s == v && t == u,
                    _ => false,
                });
                standardized_first_order_resolution_symmetric_sound(
                    view_clause(certificate.left),
                    view_clause(certificate.right),
                    certificate.left_pivot as int,
                    certificate.right_pivot as int,
                    view_subst(certificate.left_freshening@),
                    view_subst(certificate.right_freshening@),
                    view_subst(certificate.unifier@),
                    interp,
                );
            }
            assert(clause_equal(view_clause(expected), resolution_conclusion(
                view_clause(inst_left), view_clause(inst_right),
                certificate.left_pivot as int, certificate.right_pivot as int)));
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        }
    }
    true
}

fn check_first_order_resolution_and_replay<D>(
    certificate: &FirstOrderResolutionCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.left.literals.len()
            + certificate.right.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.left), interp)
            && clause_valid(view_clause(certificate.right), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_first_order_resolution_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn delete_clause_literal_exec(clause: &ExecClause, pivot: usize) -> (result: ExecClause)
    requires pivot < clause.literals.len()
    ensures clause_equal(view_clause(result), delete_literal(view_clause(*clause), pivot as int))
{
    let mut literals = Vec::new();
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(),
            literals@.len() == if i <= pivot { i as int } else { i as int - 1 },
            forall|j: int| 0 <= j < literals@.len()
                ==> view_literal(literals@[j]) == view_literal(clause.literals@[
                    if j < pivot as int { j } else { j + 1 }]),
        decreases clause.literals.len() - i
    {
        if i != pivot { append_literal_copy(&mut literals, &clause.literals[i]); }
        i += 1;
    }
    let result = ExecClause { literals };
    assert(clause_equal(view_clause(result), delete_literal(view_clause(*clause), pivot as int)));
    result
}

fn delete_clause_literal_exec_with_work(
    clause: &ExecClause,
    pivot: usize,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires pivot < clause.literals.len(), *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> clause_equal(view_clause(result.unwrap()),
            delete_literal(view_clause(*clause), pivot as int))
{
    // Charge the clause before copying the retained literal context.
    if !charge_clause_structure(clause, work, work_limit) { return None; }
    Some(delete_clause_literal_exec(clause, pivot))
}

fn check_equality_resolution_and_replay_with_work<D>(
    certificate: &EqualityResolutionCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            && clause_valid(view_clause(certificate.conclusion), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_equality_resolution_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.clause.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.clause.literals.len()
    {
        return false;
    }
    if certificate.pivot >= certificate.clause.literals.len() {
        return false;
    }
    let pivot_lit = &certificate.clause.literals[certificate.pivot];
    if pivot_lit.positive {
        return false;
    }
    let ExecAtom::Eq(left, right) = &pivot_lit.atom else {
        return false;
    };
    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }
    let Some(left_inst) = apply_exec_with_work(left, &certificate.unifier, work, work_limit) else {
        return false;
    };
    let Some(right_inst) = apply_exec_with_work(right, &certificate.unifier, work, work_limit) else {
        return false;
    };
    let Some(pivot_terms_match) = same_term_with_work(
        &left_inst, &right_inst, work, work_limit,
    ) else { return false; };
    if !pivot_terms_match {
        return false;
    }
    let Some(inst_clause) = substitute_clause_exec_with_work(
        &certificate.clause, &certificate.unifier, work, work_limit,
    ) else { return false; };
    if certificate.pivot >= inst_clause.literals.len() {
        return false;
    }
    let Some(expected) = delete_clause_literal_exec_with_work(
        &inst_clause, certificate.pivot, work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }
    proof {
        assert(apply(view(*left), view_subst(certificate.unifier@))
            == apply(view(*right), view_subst(certificate.unifier@)));
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            equality_resolution_sound(
                view_clause(certificate.clause),
                certificate.pivot as int,
                view_subst(certificate.unifier@),
                interp,
            );
            assert(clause_equal(view_clause(expected), delete_literal(
                substitute_clause(view_clause(certificate.clause), view_subst(certificate.unifier@)),
                certificate.pivot as int)));
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        }
    }
    true
}

fn check_equality_resolution_and_replay<D>(
    certificate: &EqualityResolutionCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            && clause_valid(view_clause(certificate.conclusion), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_equality_resolution_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_clause_factoring_and_replay_with_work<D>(
    certificate: &ClauseFactoringCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_clause_factoring_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.clause.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.clause.literals.len()
    {
        return false;
    }
    if certificate.first >= certificate.second || certificate.second >= certificate.clause.literals.len() {
        return false;
    }
    let first_lit = &certificate.clause.literals[certificate.first];
    let second_lit = &certificate.clause.literals[certificate.second];
    if first_lit.positive != second_lit.positive {
        return false;
    }
    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }
    let Some(inst_clause) = substitute_clause_exec_with_work(
        &certificate.clause, &certificate.unifier, work, work_limit,
    ) else { return false; };
    if certificate.second >= inst_clause.literals.len() {
        return false;
    }
    let Some(factored_atoms_match) = same_atom_with_work(
        &inst_clause.literals[certificate.first].atom,
        &inst_clause.literals[certificate.second].atom,
        work,
        work_limit,
    ) else { return false; };
    if !factored_atoms_match {
        return false;
    }
    let Some(expected) = delete_clause_literal_exec_with_work(
        &inst_clause, certificate.second, work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }
    proof {
        assert(view_atom(inst_clause.literals@[certificate.first as int].atom)
            == view_atom(inst_clause.literals@[certificate.second as int].atom));
        assert(view_clause(inst_clause).literals[certificate.first as int].atom
            == view_atom(inst_clause.literals@[certificate.first as int].atom));
        assert(view_clause(inst_clause).literals[certificate.second as int].atom
            == view_atom(inst_clause.literals@[certificate.second as int].atom));
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            clause_factoring_sound(
                view_clause(certificate.clause),
                certificate.first as int,
                certificate.second as int,
                view_subst(certificate.unifier@),
                interp,
            );
            assert(clause_equal(view_clause(expected), delete_literal(
                substitute_clause(view_clause(certificate.clause), view_subst(certificate.unifier@)),
                certificate.second as int)));
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        }
    }
    true
}

fn check_clause_factoring_and_replay<D>(
    certificate: &ClauseFactoringCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_clause_factoring_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn build_equality_factoring_conclusion_exec(
    clause: &ExecClause,
    first: usize,
    second: usize,
    right: &ExecTerm,
    other_right: &ExecTerm,
) -> (conclusion: ExecClause)
    requires first < second < clause.literals.len()
    ensures clause_equal(
        view_clause(conclusion),
        equality_factoring_conclusion(view_clause(*clause), first as int, second as int, view(*right), view(*other_right)),
    )
{
    let ineq = ExecLiteral {
        positive: false,
        atom: ExecAtom::Eq(copy_term(right), copy_term(other_right)),
    };
    let c1 = delete_clause_literal_exec(clause, second);
    let c2 = delete_clause_literal_exec(&c1, first);
    let mut literals = Vec::new();
    append_literal_copy(&mut literals, &clause.literals[first]);
    literals.push(ineq);
    let mut i: usize = 0;
    while i < c2.literals.len()
        invariant i <= c2.literals.len(),
            literals@.len() == 2 + i as int,
            view_literal(literals@[0]) == view_literal(clause.literals@[first as int]),
            view_literal(literals@[1]) == (Literal { positive: false, atom: Atom::Eq(view(*right), view(*other_right)) }),
            forall|j: int| 0 <= j < i as int ==> view_literal(literals@[2 + j]) == view_literal(c2.literals@[j]),
        decreases c2.literals.len() - i
    {
        let before_len = literals.len();
        append_literal_copy(&mut literals, &c2.literals[i]);
        assert forall|j: int| 0 <= j < i as int + 1
            implies view_literal(literals@[2 + j]) == view_literal(c2.literals@[j]) by {
            if j < i as int {
                assert(2 + j < before_len as int);
            } else {
                assert(2 + j == before_len as int);
            }
        };
        i += 1;
    }
    let res = ExecClause { literals };
    proof {
        let expected = equality_factoring_conclusion(
            view_clause(*clause), first as int, second as int, view(*right), view(*other_right),
        );
        let c2_spec = delete_literal(delete_literal(view_clause(*clause), second as int), first as int);
        assert(expected.literals.len() == 2 + c2_spec.literals.len());
        assert(c2.literals@.len() == c2_spec.literals.len());
        assert(view_clause(res).literals.len() == expected.literals.len());
        assert forall|k: int| 0 <= k < expected.literals.len()
            implies view_clause(res).literals[k] == expected.literals[k] by {
            if k == 0 {
                assert(view_clause(res).literals[0] == view_literal(clause.literals@[first as int]));
            } else if k == 1 {
                assert(view_clause(res).literals[1] == (Literal { positive: false, atom: Atom::Eq(view(*right), view(*other_right)) }));
            } else {
                let j = k - 2;
                assert(view_clause(res).literals[k] == view_literal(c2.literals@[j]));
                assert(view_clause(c2).literals[j] == view_literal(c2.literals@[j]));
                assert(delete_literal(view_clause(c1), first as int).literals[j] == view_clause(c2).literals[j]);
                assert(view_clause(c1).literals =~= delete_literal(view_clause(*clause), second as int).literals);
                assert(c2_spec.literals[j] == expected.literals[k]);
            }
        };
        assert(seq_equal(view_clause(res).literals, expected.literals));
    }
    res
}

fn build_equality_factoring_conclusion_exec_with_work(
    clause: &ExecClause,
    first: usize,
    second: usize,
    right: &ExecTerm,
    other_right: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecClause>)
    requires first < second < clause.literals.len(),
        *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> clause_equal(
            view_clause(result.unwrap()),
            equality_factoring_conclusion(
                view_clause(*clause), first as int, second as int,
                view(*right), view(*other_right),
            ),
        )
{
    // Two literal deletions and resolvent assembly each traverse/copy clause
    // structure; the new negative equality copies both instantiated RHS terms.
    if !charge_clause_structure(clause, work, work_limit)
        || !charge_clause_structure(clause, work, work_limit)
        || !charge_clause_structure(clause, work, work_limit)
        || !charge_term_structure(right, work, work_limit)
        || !charge_term_structure(other_right, work, work_limit)
    {
        return None;
    }
    Some(build_equality_factoring_conclusion_exec(
        clause, first, second, right, other_right,
    ))
}

fn equality_factoring_left_unifier_with_work(
    left: &ExecTerm,
    right: &ExecTerm,
    unifier: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<(ExecTerm, ExecTerm)>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> view(result.unwrap().0)
            == apply(view(*left), view_subst(unifier@)),
        result.is_some() ==> view(result.unwrap().1)
            == apply(view(*right), view_subst(unifier@)),
        result.is_some() ==> view(result.unwrap().0) == view(result.unwrap().1)
{
    let Some(left_instance) = apply_exec_with_work(left, unifier, work, work_limit) else {
        return None;
    };
    let Some(right_instance) = apply_exec_with_work(right, unifier, work, work_limit) else {
        return None;
    };
    let Some(equal) = same_term_with_work(&left_instance, &right_instance, work, work_limit)
    else { return None; };
    if !equal { return None; }
    Some((left_instance, right_instance))
}

fn check_equality_factoring_and_replay_with_work<D>(
    certificate: &EqualityFactoringCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_equality_factoring_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.clause.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.clause.literals.len()
    {
        return false;
    }
    if certificate.first >= certificate.second || certificate.second >= certificate.clause.literals.len() {
        return false;
    }
    let first_lit = &certificate.clause.literals[certificate.first];
    let second_lit = &certificate.clause.literals[certificate.second];
    if !first_lit.positive || !second_lit.positive {
        return false;
    }
    let ExecAtom::Eq(s, t) = &first_lit.atom else { return false; };
    let ExecAtom::Eq(u, v) = &second_lit.atom else { return false; };
    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }
    let Some((s_inst, u_inst)) = equality_factoring_left_unifier_with_work(
        s, u, &certificate.unifier, work, work_limit,
    ) else { return false; };
    let Some(t_inst) = apply_exec_with_work(t, &certificate.unifier, work, work_limit) else {
        return false;
    };
    let Some(v_inst) = apply_exec_with_work(v, &certificate.unifier, work, work_limit) else {
        return false;
    };
    let Some(inst_clause) = substitute_clause_exec_with_work(
        &certificate.clause, &certificate.unifier, work, work_limit,
    ) else { return false; };
    if certificate.second >= inst_clause.literals.len() {
        return false;
    }
    let Some(expected) = build_equality_factoring_conclusion_exec_with_work(
        &inst_clause, certificate.first, certificate.second, &t_inst, &v_inst,
        work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }
    proof {
        assert(apply(view(*s), view_subst(certificate.unifier@))
            == apply(view(*u), view_subst(certificate.unifier@)));
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            equality_factoring_sound(
                view_clause(certificate.clause),
                certificate.first as int,
                certificate.second as int,
                view_subst(certificate.unifier@),
                interp,
            );
            assert(clause_equal(view_clause(expected), equality_factoring_conclusion(
                substitute_clause(view_clause(certificate.clause), view_subst(certificate.unifier@)),
                certificate.first as int,
                certificate.second as int,
                view(t_inst),
                view(v_inst),
            )));
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        }
    }
    true
}

fn check_equality_factoring_and_replay<D>(
    certificate: &EqualityFactoringCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.clause.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.clause), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_equality_factoring_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_subsumption_resolution_and_replay_with_work<D>(
    certificate: &SubsumptionResolutionCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.target.literals.len()
            + certificate.active.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.target), interp)
            && clause_valid(view_clause(certificate.active), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_subsumption_resolution_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.target.literals.len() > work_limit
        || certificate.active.literals.len() > work_limit - certificate.target.literals.len()
        || certificate.conclusion.literals.len() > work_limit - certificate.target.literals.len() - certificate.active.literals.len()
    {
        return false;
    }
    if certificate.target_pivot >= certificate.target.literals.len()
        || certificate.active_pivot >= certificate.active.literals.len()
        || certificate.matches.len() != certificate.active.literals.len()
    {
        return false;
    }
    let Some(target_variables) = collect_clause_variables_bounded_with_work(
        &certificate.target, work, work_limit,
    ) else {
        return false;
    };
    let Some(active_variables) = collect_clause_variables_bounded_with_work(
        &certificate.active, work, work_limit,
    ) else {
        return false;
    };
    let Some(fresh_active) = freshen_clause_apart_with_work(
        &certificate.active, &active_variables, &target_variables,
        &certificate.active_freshening, work, work_limit,
    ) else { return false; };
    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }
    let Some(inst_active) = substitute_clause_exec_with_work(
        &fresh_active, &certificate.unifier, work, work_limit,
    ) else { return false; };
    if inst_active.literals.len() != certificate.active.literals.len() {
        return false;
    }

    let target_pivot_lit = &certificate.target.literals[certificate.target_pivot];
    let active_pivot_lit = &inst_active.literals[certificate.active_pivot];
    if target_pivot_lit.positive == active_pivot_lit.positive {
        return false;
    }
    let Some(pivot_atoms_match) = same_atom_with_work(
        &target_pivot_lit.atom, &active_pivot_lit.atom, work, work_limit,
    ) else { return false; };
    if !pivot_atoms_match {
        return false;
    }

    let mut j: usize = 0;
    while j < inst_active.literals.len()
        invariant
            j <= inst_active.literals.len(),
            *work <= work_limit,
            inst_active.literals@.len() == certificate.active.literals@.len(),
            certificate.matches@.len() == certificate.active.literals@.len(),
            certificate.target_pivot < certificate.target.literals@.len(),
            certificate.active_pivot < certificate.active.literals@.len(),
            forall|k: int| 0 <= k < j && k != certificate.active_pivot as int ==> {
                &&& certificate.matches@[k] < certificate.target.literals@.len()
                &&& certificate.matches@[k] != certificate.target_pivot
                &&& view_literal(inst_active.literals@[k]) == view_literal(certificate.target.literals@[certificate.matches@[k] as int])
            },
        decreases inst_active.literals.len() - j
    {
        if j != certificate.active_pivot {
            let target_idx = certificate.matches[j];
            if target_idx >= certificate.target.literals.len() || target_idx == certificate.target_pivot {
                return false;
            }
            let Some(literals_match) = same_literal_with_work(
                &inst_active.literals[j], &certificate.target.literals[target_idx],
                work, work_limit,
            ) else { return false; };
            if !literals_match {
                return false;
            }
        }
        j += 1;
    }

    let Some(expected) = delete_clause_literal_exec_with_work(
        &certificate.target, certificate.target_pivot, work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }

    proof {
        assert(view_clause(inst_active)
            == substitute_clause(
                substitute_clause(view_clause(certificate.active),
                    view_subst(certificate.active_freshening@)),
                view_subst(certificate.unifier@)));
        let spec_matches = Seq::new(certificate.matches@.len(), |i: int| certificate.matches@[i] as int);
        assert forall|k: int| 0 <= k < certificate.active.literals@.len() && k != certificate.active_pivot as int implies {
            &&& 0 <= spec_matches[k] < view_clause(certificate.target).literals.len()
            &&& spec_matches[k] != certificate.target_pivot as int
            &&& substitute_literal(substitute_literal(view_clause(certificate.active).literals[k], view_subst(certificate.active_freshening@)), view_subst(certificate.unifier@))
                == view_clause(certificate.target).literals[spec_matches[k]]
        } by {
            assert(0 <= spec_matches[k] < certificate.target.literals@.len());
            assert(spec_matches[k] != certificate.target_pivot as int);
            assert(view_literal(inst_active.literals@[k]) == view_literal(certificate.target.literals@[spec_matches[k]]));
            assert(view_clause(inst_active).literals[k] == view_literal(inst_active.literals@[k]));
            assert(view_clause(certificate.target).literals[spec_matches[k]] == view_literal(certificate.target.literals@[spec_matches[k]]));
        };
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.target), interp)
            && clause_valid(view_clause(certificate.active), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            subsumption_resolution_sound(
                view_clause(certificate.target),
                view_clause(certificate.active),
                certificate.target_pivot as int,
                certificate.active_pivot as int,
                view_subst(certificate.active_freshening@),
                view_subst(certificate.unifier@),
                spec_matches,
                interp,
            );
            assert(clause_equal(view_clause(expected), delete_literal(view_clause(certificate.target), certificate.target_pivot as int)));
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        };
    }
    true
}

fn check_subsumption_resolution_and_replay<D>(
    certificate: &SubsumptionResolutionCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.target.literals.len()
            + certificate.active.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.target), interp)
            && clause_valid(view_clause(certificate.active), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_subsumption_resolution_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_weakening_and_replay_with_work<D>(
    certificate: &WeakeningCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_weakening_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.parent.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.parent.literals.len()
    {
        return false;
    }
    if certificate.inclusions.len() != certificate.parent.literals.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < certificate.parent.literals.len()
        invariant
            i <= certificate.parent.literals.len(),
            *work <= work_limit,
            certificate.inclusions@.len() == certificate.parent.literals@.len(),
            forall|k: int| 0 <= k < i as int ==> {
                &&& certificate.inclusions@[k] < certificate.conclusion.literals@.len()
                &&& view_literal(certificate.parent.literals@[k])
                    == view_literal(certificate.conclusion.literals@[certificate.inclusions@[k] as int])
            },
        decreases certificate.parent.literals.len() - i
    {
        let target_idx = certificate.inclusions[i];
        if target_idx >= certificate.conclusion.literals.len() {
            return false;
        }
        let Some(literal_matches) = same_literal_with_work(
            &certificate.parent.literals[i], &certificate.conclusion.literals[target_idx],
            work, work_limit,
        ) else { return false; };
        if !literal_matches {
            return false;
        }
        i += 1;
    }

    proof {
        let spec_inclusions = Seq::new(certificate.inclusions@.len(), |j: int| certificate.inclusions@[j] as int);
        assert forall|k: int| 0 <= k < certificate.parent.literals@.len() implies {
            &&& 0 <= spec_inclusions[k] < view_clause(certificate.conclusion).literals.len()
            &&& view_clause(certificate.parent).literals[k] == view_clause(certificate.conclusion).literals[spec_inclusions[k]]
        } by {
            assert(0 <= spec_inclusions[k] < certificate.conclusion.literals@.len());
            assert(view_literal(certificate.parent.literals@[k]) == view_literal(certificate.conclusion.literals@[spec_inclusions[k]]));
            assert(view_clause(certificate.parent).literals[k] == view_literal(certificate.parent.literals@[k]));
            assert(view_clause(certificate.conclusion).literals[spec_inclusions[k]] == view_literal(certificate.conclusion.literals@[spec_inclusions[k]]));
        };
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            clause_weakening_sound(
                view_clause(certificate.parent),
                view_clause(certificate.conclusion),
                spec_inclusions,
                interp,
            );
        };
    }
    true
}

fn check_weakening_and_replay<D>(
    certificate: &WeakeningCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_weakening_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_demodulation_and_replay_with_work<D>(
    certificate: &DemodulationCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.target.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.target), interp)
            && clause_valid(view_clause(certificate.equality), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_demodulation_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.target.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.target.literals.len()
    {
        return false;
    }
    if certificate.equality.literals.len() != 1 {
        return false;
    }
    let eq_lit = &certificate.equality.literals[0];
    if !eq_lit.positive {
        return false;
    }
    let ExecAtom::Eq(s, t) = &eq_lit.atom else { return false; };
    if certificate.target_literal_index >= certificate.target.literals.len() {
        return false;
    }
    let Some(paths_match) = same_u64_sequence_with_work(
        &certificate.raw_target_path, &certificate.fresh_target_path, work, work_limit,
    ) else { return false; };
    if !paths_match {
        return false;
    }
    let Some(target_variables) = collect_clause_variables_bounded_with_work(
        &certificate.target, work, work_limit,
    ) else {
        return false;
    };
    let Some(eq_variables) = collect_clause_variables_bounded_with_work(
        &certificate.equality, work, work_limit,
    ) else {
        return false;
    };
    let Some(fresh_eq) = freshen_clause_apart_with_work(
        &certificate.equality, &eq_variables, &target_variables,
        &certificate.equality_freshening, work, work_limit,
    ) else { return false; };
    if fresh_eq.literals.len() != 1 {
        return false;
    }
    let fresh_eq_lit = &fresh_eq.literals[0];
    let ExecAtom::Eq(fresh_s, fresh_t) = &fresh_eq_lit.atom else { return false; };

    if !check_domain_unique_with_work(&certificate.unifier, work, work_limit) {
        return false;
    }

    let (from_uninst, to_uninst) = if !certificate.reversed {
        (fresh_s, fresh_t)
    } else {
        (fresh_t, fresh_s)
    };
    let Some(from_inst) = apply_exec_with_work(
        from_uninst, &certificate.unifier, work, work_limit,
    ) else { return false; };
    let Some(to_inst) = apply_exec_with_work(
        to_uninst, &certificate.unifier, work, work_limit,
    ) else { return false; };

    let target_lit = &certificate.target.literals[certificate.target_literal_index];
    let Some(selected_subterm) = selected_atom_term_exec_with_work(
        &target_lit.atom, certificate.target_argument_slot, &certificate.raw_target_path,
        work, work_limit,
    ) else {
        return false;
    };

    let Some(selected_term_matches) = same_term_with_work(
        &from_inst, &selected_subterm, work, work_limit,
    ) else { return false; };
    if !selected_term_matches {
        return false;
    }

    let Some(expected) = replace_clause_literal_exec_with_work(
        &certificate.target,
        certificate.target_literal_index,
        certificate.target_argument_slot,
        &certificate.raw_target_path,
        &to_inst,
        work,
        work_limit,
    ) else {
        return false;
    };

    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }

    proof {
        let spec_equality = view_clause(certificate.equality);
        let spec_target = view_clause(certificate.target);
        let spec_fresh_eq = view_clause(fresh_eq);
        assert(spec_fresh_eq == substitute_clause(spec_equality, view_subst(certificate.equality_freshening@)));
        assert(spec_equality.literals.len() == 1);
        assert(spec_equality.literals[0].atom == Atom::Eq(view(*s), view(*t)));
        assert(spec_fresh_eq.literals[0].atom == Atom::Eq(
            apply(view(*s), view_subst(certificate.equality_freshening@)),
            apply(view(*t), view_subst(certificate.equality_freshening@)),
        ));
        assert(view(*fresh_s) == apply(view(*s), view_subst(certificate.equality_freshening@)));
        assert(view(*fresh_t) == apply(view(*t), view_subst(certificate.equality_freshening@)));
        let lhs = apply(view(*s), view_subst(certificate.equality_freshening@));
        let rhs = apply(view(*t), view_subst(certificate.equality_freshening@));
        let from = if !certificate.reversed { lhs } else { rhs };
        let to = if !certificate.reversed { rhs } else { lhs };
        assert(view(*from_uninst) == from);
        assert(view(*to_uninst) == to);
        assert(view(from_inst) == apply(from, view_subst(certificate.unifier@)));
        assert(view(to_inst) == apply(to, view_subst(certificate.unifier@)));

        let ti = certificate.target_literal_index as int;
        let slot = certificate.target_argument_slot as nat;
        let path = view_position(certificate.raw_target_path@);
        assert(spec_target.literals[ti] == view_literal(*target_lit));
        assert(literal_at_position(spec_target.literals[ti], slot, path)
            == atom_at_position(view_atom(target_lit.atom), slot, path));
        assert(literal_at_position(spec_target.literals[ti], slot, path) == Some(view(selected_subterm)));
        assert(view(from_inst) == view(selected_subterm));
        assert(apply(from, view_subst(certificate.unifier@)) == view(selected_subterm));

        assert(replace_clause_literal(
            spec_target, ti, slot, path, view(to_inst),
        ) == Some(view_clause(expected)));

        assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
        assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);

        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(spec_target, interp)
            && clause_valid(spec_equality, interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            demodulation_sound(
                spec_target,
                spec_equality,
                view_subst(certificate.equality_freshening@),
                view_subst(certificate.unifier@),
                ti,
                slot,
                path,
                certificate.reversed,
                interp,
            );
        };
    }
    true
}

fn check_demodulation_and_replay<D>(
    certificate: &DemodulationCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.target.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.target), interp)
            && clause_valid(view_clause(certificate.equality), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_demodulation_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_instantiation_and_replay_with_work<D>(
    certificate: &InstantiationCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_instantiation_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.parent.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.parent.literals.len()
    {
        return false;
    }
    if !check_domain_unique_with_work(&certificate.substitution, work, work_limit) {
        return false;
    }
    let Some(expected) = substitute_clause_exec_with_work(
        &certificate.parent, &certificate.substitution, work, work_limit,
    ) else { return false; };
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &expected, &certificate.conclusion, work, work_limit,
    ) else { return false; };
    if !conclusion_matches {
        return false;
    }
    proof {
        assert(view_clause(expected)
            == substitute_clause(view_clause(certificate.parent), view_subst(certificate.substitution@)));
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            instantiation_sound(
                view_clause(certificate.parent),
                view_subst(certificate.substitution@),
                interp,
            );
            assert(clause_equal(view_clause(expected), view_clause(certificate.conclusion)));
            assert(view_clause(certificate.conclusion).literals =~= view_clause(expected).literals);
        }
    }
    true
}

fn check_instantiation_and_replay<D>(
    certificate: &InstantiationCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_instantiation_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_condensation_and_replay_with_work<D>(
    certificate: &CondensationCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_condensation_certificate(certificate, work, work_limit) {
        return false;
    }
    if certificate.parent.literals.len() > work_limit
        || certificate.conclusion.literals.len() > work_limit - certificate.parent.literals.len()
    {
        return false;
    }
    if !check_domain_unique_with_work(&certificate.substitution, work, work_limit) {
        return false;
    }
    if certificate.inclusions.len() != certificate.parent.literals.len() {
        return false;
    }
    let mut i: usize = 0;
    while i < certificate.parent.literals.len()
        invariant
            i <= certificate.parent.literals.len(),
            *work <= work_limit,
            certificate.inclusions@.len() == certificate.parent.literals@.len(),
            forall|k: int| 0 <= k < i as int ==> {
                &&& certificate.inclusions@[k] < certificate.conclusion.literals@.len()
                &&& substitute_literal(
                        view_clause(certificate.parent).literals[k],
                        view_subst(certificate.substitution@),
                    ) == view_clause(certificate.conclusion).literals[certificate.inclusions@[k] as int]
            },
        decreases certificate.parent.literals.len() - i
    {
        let target_idx = certificate.inclusions[i];
        if target_idx >= certificate.conclusion.literals.len() {
            return false;
        }
        let Some(instantiated) = substitute_literal_exec_with_work(
            &certificate.parent.literals[i], &certificate.substitution, work, work_limit,
        ) else { return false; };
        let Some(literal_matches) = same_literal_with_work(
            &instantiated, &certificate.conclusion.literals[target_idx], work, work_limit,
        ) else { return false; };
        if !literal_matches {
            return false;
        }
        assert(view_clause(certificate.parent).literals[i as int] == view_literal(certificate.parent.literals@[i as int]));
        assert(view_clause(certificate.conclusion).literals[target_idx as int] == view_literal(certificate.conclusion.literals@[target_idx as int]));
        i += 1;
    }

    proof {
        let spec_inclusions = Seq::new(certificate.inclusions@.len(), |j: int| certificate.inclusions@[j] as int);
        let spec_subst = view_subst(certificate.substitution@);
        assert forall|k: int| 0 <= k < certificate.parent.literals@.len() implies {
            &&& 0 <= spec_inclusions[k] < view_clause(certificate.conclusion).literals.len()
            &&& substitute_literal(view_clause(certificate.parent).literals[k], spec_subst)
                == view_clause(certificate.conclusion).literals[spec_inclusions[k]]
        } by {
            assert(0 <= spec_inclusions[k] < certificate.conclusion.literals@.len());
        };
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            implies clause_valid(view_clause(certificate.conclusion), interp) by {
            condensation_sound(
                view_clause(certificate.parent),
                spec_subst,
                view_clause(certificate.conclusion),
                spec_inclusions,
                interp,
            );
        };
    }
    true
}

fn check_condensation_and_replay<D>(
    certificate: &CondensationCertificate,
    work_limit: usize,
) -> (accepted: bool)
    ensures
        accepted ==> certificate.parent.literals.len()
            + certificate.conclusion.literals.len() <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.parent), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_condensation_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

fn check_reflexivity_and_replay_with_work<D>(
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> clause_valid(view_clause(*conclusion), interp),
{
    if !charge_clause_structure(conclusion, work, work_limit) { return false; }
    if conclusion.literals.len() != 1 { return false; }
    let lit = &conclusion.literals[0];
    if !lit.positive { return false; }
    let ExecAtom::Eq(s, t) = &lit.atom else { return false; };
    let Some(terms_match) = same_term_with_work(s, t, work, work_limit) else {
        return false;
    };
    if !terms_match { return false; }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            assert(view(*s) == view(*t));
            equality_reflexivity_sound(view(*s), interp);
            let concl = Clause {
                literals: Seq::new(1, |_i: int| Literal {
                    positive: true,
                    atom: Atom::Eq(view(*s), view(*s)),
                }),
            };
            assert(view_clause(*conclusion).literals =~= concl.literals);
        };
    }
    true
}

fn check_reflexivity_and_replay<D>(conclusion: &ExecClause, work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> clause_valid(view_clause(*conclusion), interp),
{
    let mut work: usize = 0;
    check_reflexivity_and_replay_with_work::<D>(conclusion, &mut work, work_limit)
}

fn same_unordered_pair_with_work(
    left_a: &ExecTerm,
    left_b: &ExecTerm,
    right_a: &ExecTerm,
    right_b: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (
            view(*left_a) == view(*right_a) && view(*left_b) == view(*right_b)
            || view(*left_a) == view(*right_b) && view(*left_b) == view(*right_a)
        )
{
    let Some(direct_left) = same_term_with_work(left_a, right_a, work, work_limit) else {
        return None;
    };
    if direct_left {
        return same_term_with_work(left_b, right_b, work, work_limit);
    }
    let Some(cross_left) = same_term_with_work(left_a, right_b, work, work_limit) else {
        return None;
    };
    if !cross_left { return Some(false); }
    same_term_with_work(left_b, right_a, work, work_limit)
}

fn check_transitivity_step_exec_with_work(
    s1: &ExecTerm, s2: &ExecTerm,
    t1: &ExecTerm, t2: &ExecTerm,
    u1: &ExecTerm, u2: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid == Some(true) ==> valid_transitivity_step(
            view(*s1), view(*s2), view(*t1), view(*t2), view(*u1), view(*u2)),
{
    let Some(s2_t1) = same_term_with_work(s2, t1, work, work_limit) else { return None; };
    let Some(s2_t2) = same_term_with_work(s2, t2, work, work_limit) else { return None; };
    let Some(s1_t1) = same_term_with_work(s1, t1, work, work_limit) else { return None; };
    let Some(s1_t2) = same_term_with_work(s1, t2, work, work_limit) else { return None; };
    let Some(u_s1_t2) = same_unordered_pair_with_work(u1, u2, s1, t2, work, work_limit) else {
        return None;
    };
    let Some(u_s1_t1) = same_unordered_pair_with_work(u1, u2, s1, t1, work, work_limit) else {
        return None;
    };
    let Some(u_s2_t2) = same_unordered_pair_with_work(u1, u2, s2, t2, work, work_limit) else {
        return None;
    };
    let Some(u_s2_t1) = same_unordered_pair_with_work(u1, u2, s2, t1, work, work_limit) else {
        return None;
    };
    Some((s2_t1 && u_s1_t2) || (s2_t2 && u_s1_t1)
        || (s1_t1 && u_s2_t2) || (s1_t2 && u_s2_t1))
}

fn check_transitivity_step_exec(
    s1: &ExecTerm, s2: &ExecTerm,
    t1: &ExecTerm, t2: &ExecTerm,
    u1: &ExecTerm, u2: &ExecTerm,
) -> (valid: bool)
    ensures valid ==> valid_transitivity_step(view(*s1), view(*s2), view(*t1), view(*t2), view(*u1), view(*u2)),
{
    let mut work: usize = 0;
    check_transitivity_step_exec_with_work(s1, s2, t1, t2, u1, u2, &mut work, usize::MAX)
        == Some(true)
}

fn check_clause_transitivity_exec_with_work(
    clause: &ExecClause,
    unit_eq: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<usize>)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        match result {
            Some(k) => valid_clause_transitivity(view_clause(*clause), view_clause(*unit_eq), view_clause(*conclusion), k as int),
            None => true,
        },
{
    if clause.literals.len() != conclusion.literals.len() || clause.literals.len() == 0 || unit_eq.literals.len() != 1 {
        return None;
    }
    let u_lit = &unit_eq.literals[0];
    if !u_lit.positive {
        return None;
    }
    let ExecAtom::Eq(t1, t2) = &u_lit.atom else {
        return None;
    };
    proof {
        assert(view_clause(*unit_eq).literals[0] == view_literal(*u_lit));
    }
    // At most one occurrence may differ: the selected equality literal.
    // Find that occurrence in one pass so adversarial clauses cannot make
    // replay quadratic by presenting many candidate equalities.
    let mut changed: usize = clause.literals.len();
    let mut j: usize = 0;
    while j < clause.literals.len()
        invariant
            clause.literals.len() == conclusion.literals.len(),
            unit_eq.literals.len() == 1,
            u_lit.positive,
            u_lit.atom == ExecAtom::Eq(*t1, *t2),
            view_clause(*unit_eq).literals[0] == view_literal(*u_lit),
            j <= clause.literals.len(),
            *work <= work_limit,
            changed <= clause.literals.len(),
            changed == clause.literals.len() ==> forall|m: int|
                0 <= m < j as int
                    ==> view_literal(clause.literals@[m]) == view_literal(conclusion.literals@[m]),
            changed < clause.literals.len() ==> changed < j
                && view_literal(clause.literals@[changed as int])
                    != view_literal(conclusion.literals@[changed as int])
                && forall|m: int| 0 <= m < j as int && m != changed as int
                    ==> view_literal(clause.literals@[m]) == view_literal(conclusion.literals@[m]),
        decreases clause.literals.len() - j,
    {
        let Some(literals_match) = same_literal_with_work(
            &clause.literals[j], &conclusion.literals[j], work, work_limit,
        ) else { return None; };
        if !literals_match {
            if changed < clause.literals.len() {
                return None;
            }
            changed = j;
        }
        j += 1;
    }

    if changed < clause.literals.len() {
        let k = changed;
        let p_lit = &clause.literals[k];
        let c_lit = &conclusion.literals[k];
        if !p_lit.positive || !c_lit.positive {
            return None;
        }
        let (ExecAtom::Eq(s1, s2), ExecAtom::Eq(u1, u2)) = (&p_lit.atom, &c_lit.atom) else {
            return None;
        };
        let Some(step_valid) = check_transitivity_step_exec_with_work(
            s1, s2, t1, t2, u1, u2, work, work_limit,
        ) else { return None; };
        if !step_valid {
            return None;
        }
        proof {
            assert forall|m: int| 0 <= m < clause.literals@.len() && m != k as int implies {
                view_clause(*clause).literals[m] == view_clause(*conclusion).literals[m]
            } by {
                assert(m < j as int);
                assert(m != changed as int);
                assert(view_literal(clause.literals@[m]) == view_literal(conclusion.literals@[m]));
                assert(view_clause(*clause).literals[m] == view_literal(clause.literals@[m]));
                assert(view_clause(*conclusion).literals[m] == view_literal(conclusion.literals@[m]));
            };
            assert(view_clause(*clause).literals[k as int] == view_literal(*p_lit));
            assert(view_clause(*unit_eq).literals[0] == view_literal(*u_lit));
            assert(view_clause(*conclusion).literals[k as int] == view_literal(*c_lit));
        }
        return Some(k);
    }

    // If the clauses are identical, a reflexive/degenerate chain can still
    // justify the selected equality. In that case any matching position works.
    assert forall|m: int| 0 <= m < clause.literals@.len() implies {
        view_clause(*clause).literals[m] == view_clause(*conclusion).literals[m]
    } by {
        assert(m < j as int);
        assert(view_literal(clause.literals@[m]) == view_literal(conclusion.literals@[m]));
        assert(view_clause(*clause).literals[m] == view_literal(clause.literals@[m]));
        assert(view_clause(*conclusion).literals[m] == view_literal(conclusion.literals@[m]));
    };
    let mut k: usize = 0;
    while k < clause.literals.len()
        invariant
            clause.literals.len() == conclusion.literals.len(),
            unit_eq.literals.len() == 1,
            u_lit.positive,
            u_lit.atom == ExecAtom::Eq(*t1, *t2),
            view_clause(*unit_eq).literals[0] == view_literal(*u_lit),
            changed == clause.literals.len(),
            k <= clause.literals.len(),
            *work <= work_limit,
            forall|m: int| 0 <= m < clause.literals@.len()
                ==> view_clause(*clause).literals[m] == view_clause(*conclusion).literals[m],
        decreases clause.literals.len() - k,
    {
        if !consume_work(work, work_limit) { return None; }
        let p_lit = &clause.literals[k];
        let c_lit = &conclusion.literals[k];
        if p_lit.positive && c_lit.positive {
            if let (ExecAtom::Eq(s1, s2), ExecAtom::Eq(u1, u2)) = (&p_lit.atom, &c_lit.atom) {
                let Some(step_valid) = check_transitivity_step_exec_with_work(
                    s1, s2, t1, t2, u1, u2, work, work_limit,
                ) else { return None; };
                if step_valid {
                    assert(view_clause(*clause).literals[k as int] == view_literal(*p_lit));
                    assert(view_clause(*unit_eq).literals[0] == view_literal(*u_lit));
                    assert(view_clause(*conclusion).literals[k as int] == view_literal(*c_lit));
                    return Some(k);
                }
            }
        }
        k += 1;
    }
    None
}

fn check_clause_transitivity_exec(
    clause: &ExecClause,
    unit_eq: &ExecClause,
    conclusion: &ExecClause,
) -> (result: Option<usize>)
    ensures match result {
        Some(k) => valid_clause_transitivity(
            view_clause(*clause), view_clause(*unit_eq), view_clause(*conclusion), k as int,
        ),
        None => true,
    }
{
    let mut work: usize = 0;
    check_clause_transitivity_exec_with_work(clause, unit_eq, conclusion, &mut work, usize::MAX)
}

fn check_transitivity_and_replay_with_work<D>(
    left: &ExecClause,
    right: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*left), interp)
        && clause_valid(view_clause(*right), interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(left, work, work_limit)
        || !charge_clause_structure(right, work, work_limit)
        || !charge_clause_structure(conclusion, work, work_limit)
    {
        return false;
    }
    if right.literals.len() == 1 {
        if let Some(k) = check_clause_transitivity_exec_with_work(
            left, right, conclusion, work, work_limit,
        ) {
            proof {
                assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
                    && clause_valid(view_clause(*left), interp)
                    && clause_valid(view_clause(*right), interp)
                    implies clause_valid(view_clause(*conclusion), interp) by {
                    clause_transitivity_sound(
                        view_clause(*left),
                        view_clause(*right),
                        view_clause(*conclusion),
                        k as int,
                        interp,
                    );
                };
            }
            return true;
        }
    }
    if left.literals.len() == 1 {
        if let Some(k) = check_clause_transitivity_exec_with_work(
            right, left, conclusion, work, work_limit,
        ) {
            proof {
                assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
                    && clause_valid(view_clause(*left), interp)
                    && clause_valid(view_clause(*right), interp)
                    implies clause_valid(view_clause(*conclusion), interp) by {
                    clause_transitivity_sound(
                        view_clause(*right),
                        view_clause(*left),
                        view_clause(*conclusion),
                        k as int,
                        interp,
                    );
                };
            }
            return true;
        }
    }
    false
}

fn check_transitivity_and_replay<D>(
    left: &ExecClause,
    right: &ExecClause,
    conclusion: &ExecClause,
    work_limit: usize,
) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*left), interp)
        && clause_valid(view_clause(*right), interp)
        ==> clause_valid(view_clause(*conclusion), interp),
{
    let mut work: usize = 0;
    check_transitivity_and_replay_with_work::<D>(left, right, conclusion, &mut work, work_limit)
}

fn check_symmetry_step_exec_with_work(
    s: &ExecTerm, t: &ExecTerm,
    u: &ExecTerm, v: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid.is_some() ==> valid.unwrap() == (
            view(*u) == view(*t) && view(*v) == view(*s)
            || view(*u) == view(*s) && view(*v) == view(*t)
        )
{
    let Some(reverse_left) = same_term_with_work(u, t, work, work_limit) else {
        return None;
    };
    if reverse_left {
        return same_term_with_work(v, s, work, work_limit);
    }
    let Some(direct_left) = same_term_with_work(u, s, work, work_limit) else {
        return None;
    };
    if !direct_left { return Some(false); }
    same_term_with_work(v, t, work, work_limit)
}

fn check_symmetry_step_exec(
    s: &ExecTerm, t: &ExecTerm,
    u: &ExecTerm, v: &ExecTerm,
) -> (valid: bool)
    ensures valid ==> valid_symmetry_step(view(*s), view(*t), view(*u), view(*v)),
{
    let mut work: usize = 0;
    check_symmetry_step_exec_with_work(s, t, u, v, &mut work, usize::MAX) == Some(true)
}

fn check_clause_symmetry_exec_with_work(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<usize>)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        match result {
            Some(k) => valid_clause_symmetry(view_clause(*parent), view_clause(*conclusion), k as int),
            None => true,
        },
{
    if parent.literals.len() != conclusion.literals.len() || parent.literals.len() == 0 {
        return None;
    }
    let mut k: usize = 0;
    while k < parent.literals.len()
        invariant
            parent.literals.len() == conclusion.literals.len(),
            k <= parent.literals.len(),
            *work <= work_limit,
        decreases parent.literals.len() - k,
    {
        if !consume_work(work, work_limit) { return None; }
        let p_lit = &parent.literals[k];
        let c_lit = &conclusion.literals[k];
        if p_lit.positive == c_lit.positive {
            if let (ExecAtom::Eq(s, t), ExecAtom::Eq(u, v)) = (&p_lit.atom, &c_lit.atom) {
                let Some(step_valid) = check_symmetry_step_exec_with_work(
                    s, t, u, v, work, work_limit,
                ) else { return None; };
                if step_valid {
                    let mut all_others_match = true;
                    let mut j: usize = 0;
                    while j < parent.literals.len()
                        invariant
                            parent.literals.len() == conclusion.literals.len(),
                            k < parent.literals.len(),
                            j <= parent.literals.len(),
                            *work <= work_limit,
                            all_others_match ==> forall|m: int| 0 <= m < j as int && m != k as int
                                ==> view_literal(parent.literals@[m]) == view_literal(conclusion.literals@[m]),
                        decreases parent.literals.len() - j,
                    {
                        if !consume_work(work, work_limit) { return None; }
                        if j != k {
                            let Some(literals_match) = same_literal_with_work(
                                &parent.literals[j], &conclusion.literals[j], work, work_limit,
                            ) else { return None; };
                            if !literals_match { all_others_match = false; }
                        }
                        j += 1;
                    }
                    if all_others_match {
                        assert forall|m: int| 0 <= m < parent.literals@.len() && m != k as int implies {
                            view_clause(*parent).literals[m] == view_clause(*conclusion).literals[m]
                        } by {
                            assert(view_literal(parent.literals@[m]) == view_literal(conclusion.literals@[m]));
                            assert(view_clause(*parent).literals[m] == view_literal(parent.literals@[m]));
                            assert(view_clause(*conclusion).literals[m] == view_literal(conclusion.literals@[m]));
                        };
                        assert(view_clause(*parent).literals[k as int] == view_literal(*p_lit));
                        assert(view_clause(*conclusion).literals[k as int] == view_literal(*c_lit));
                        return Some(k);
                    }
                }
            }
        }
        k += 1;
    }
    None
}

fn check_clause_symmetry_exec(
    parent: &ExecClause,
    conclusion: &ExecClause,
) -> (result: Option<usize>)
    ensures
        match result {
            Some(k) => valid_clause_symmetry(view_clause(*parent), view_clause(*conclusion), k as int),
            None => true,
        },
{
    let mut work: usize = 0;
    check_clause_symmetry_exec_with_work(parent, conclusion, &mut work, usize::MAX)
}

fn check_symmetry_and_replay_with_work<D>(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*parent), interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(parent, work, work_limit)
        || !charge_clause_structure(conclusion, work, work_limit)
    {
        return false;
    }
    let Some(k) = check_clause_symmetry_exec_with_work(
        parent, conclusion, work, work_limit,
    ) else {
        return false;
    };

    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*parent), interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            clause_symmetry_sound(
                view_clause(*parent),
                view_clause(*conclusion),
                k as int,
                interp,
            );
        };
    }
    true
}

fn check_symmetry_and_replay<D>(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work_limit: usize,
) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*parent), interp)
        ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_symmetry_and_replay_with_work::<D>(parent, conclusion, &mut work, work_limit)
}

fn check_excluded_middle_step_exec_with_work(
    l1: &ExecLiteral,
    l2: &ExecLiteral,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid.is_some() ==> valid.unwrap() == valid_excluded_middle_step(
            view_literal(*l1), view_literal(*l2),
        )
{
    if !consume_work(work, work_limit) { return None; }
    if l1.positive == l2.positive { return Some(false); }
    let Some(atoms_match) = same_atom_with_work(&l1.atom, &l2.atom, work, work_limit) else {
        return None;
    };
    Some(atoms_match)
}

fn check_excluded_middle_step_exec(
    l1: &ExecLiteral,
    l2: &ExecLiteral,
) -> (valid: bool)
    ensures valid ==> valid_excluded_middle_step(view_literal(*l1), view_literal(*l2)),
{
    let mut work: usize = 0;
    check_excluded_middle_step_exec_with_work(l1, l2, &mut work, usize::MAX) == Some(true)
}

fn check_excluded_middle_and_replay_with_work<D>(
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(conclusion, work, work_limit) {
        return false;
    }
    if conclusion.literals.len() != 2 {
        return false;
    }
    let l1 = &conclusion.literals[0];
    let l2 = &conclusion.literals[1];

    let Some(step_valid) = check_excluded_middle_step_exec_with_work(
        l1, l2, work, work_limit,
    ) else { return false; };
    if !step_valid {
        return false;
    }

    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            let spec_atom = view_literal(*l1).atom;
            assert(valid_excluded_middle_step(view_literal(*l1), view_literal(*l2)));
            assert(view_clause(*conclusion).literals.len() == 2);
            assert(view_clause(*conclusion).literals[0] == view_literal(*l1));
            assert(view_clause(*conclusion).literals[1] == view_literal(*l2));
            excluded_middle_sound(
                view_clause(*conclusion),
                spec_atom,
                interp,
            );
        };
    }
    true
}

fn check_excluded_middle_and_replay<D>(
    conclusion: &ExecClause,
    work_limit: usize,
) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_excluded_middle_and_replay_with_work::<D>(conclusion, &mut work, work_limit)
}

fn same_or_commuted_exec_with_work(
    s: &ExecTerm, t: &ExecTerm,
    a: &ExecTerm, b: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid.is_some() ==> valid.unwrap() == same_or_commuted_terms(
            view(*s), view(*t), view(*a), view(*b),
        )
{
    let Some(direct_left) = same_term_with_work(a, s, work, work_limit) else { return None; };
    let Some(direct_right) = same_term_with_work(b, t, work, work_limit) else { return None; };
    let Some(cross_left) = same_term_with_work(a, t, work, work_limit) else { return None; };
    let Some(cross_right) = same_term_with_work(b, s, work, work_limit) else { return None; };
    Some((direct_left && direct_right) || (cross_left && cross_right))
}

fn check_oriented_congruence_exec_with_work(
    s: &ExecTerm, t: &ExecTerm,
    u: &ExecTerm, v: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid == Some(true) ==> valid_oriented_congruence(
            view(*s), view(*t), view(*u), view(*v),
        ),
    decreases u,
{
    if !consume_work(work, work_limit) { return None; }
    match (u, v) {
        (ExecTerm::App1(f1, a1), ExecTerm::App1(f2, a2)) => {
            if *f1 != *f2 { return Some(false); }
            let Some(commuted) = same_or_commuted_exec_with_work(
                s, t, a1, a2, work, work_limit,
            ) else { return None; };
            if commuted { return Some(true); }
            check_oriented_congruence_exec_with_work(s, t, a1, a2, work, work_limit)
        },
        (ExecTerm::App2(f1, a1, b1), ExecTerm::App2(f2, a2, b2)) => {
            if *f1 != *f2 { return Some(false); }
            let Some(left_commuted) = same_or_commuted_exec_with_work(
                s, t, a1, a2, work, work_limit,
            ) else { return None; };
            let left_related = if left_commuted {
                Some(true)
            } else {
                check_oriented_congruence_exec_with_work(s, t, a1, a2, work, work_limit)
            };
            let Some(left_related) = left_related else { return None; };
            if left_related {
                let Some(sibling_same) = same_term_with_work(b1, b2, work, work_limit) else {
                    return None;
                };
                if sibling_same { return Some(true); }
            }
            let Some(first_same) = same_term_with_work(a1, a2, work, work_limit) else {
                return None;
            };
            if !first_same { return Some(false); }
            let Some(right_commuted) = same_or_commuted_exec_with_work(
                s, t, b1, b2, work, work_limit,
            ) else { return None; };
            if right_commuted { return Some(true); }
            check_oriented_congruence_exec_with_work(s, t, b1, b2, work, work_limit)
        },
        _ => Some(false),
    }
}

fn check_congruence_step_exec_with_work(
    s: &ExecTerm, t: &ExecTerm,
    u: &ExecTerm, v: &ExecTerm,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid == Some(true) ==> valid_congruence_step(
            view(*s), view(*t), view(*u), view(*v),
        ),
{
    let Some(first_orientation) = check_oriented_congruence_exec_with_work(
        s, t, u, v, work, work_limit,
    ) else { return None; };
    if first_orientation { return Some(true); }
    check_oriented_congruence_exec_with_work(s, t, v, u, work, work_limit)
}

fn check_congruence_step_exec(
    s: &ExecTerm, t: &ExecTerm,
    u: &ExecTerm, v: &ExecTerm,
) -> (valid: bool)
    ensures valid ==> valid_congruence_step(view(*s), view(*t), view(*u), view(*v)),
{
    let mut work: usize = 0;
    check_congruence_step_exec_with_work(s, t, u, v, &mut work, usize::MAX) == Some(true)
}

fn check_clause_congruence_exec_with_work(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<usize>)
    requires *old(work) <= work_limit,
    ensures
        *final(work) <= work_limit,
        match result {
            Some(k) => valid_clause_congruence(view_clause(*parent), view_clause(*conclusion), k as int),
            None => true,
        },
{
    if parent.literals.len() != conclusion.literals.len() || parent.literals.len() == 0 {
        return None;
    }
    let mut k: usize = 0;
    while k < parent.literals.len()
        invariant
            parent.literals.len() == conclusion.literals.len(),
            k <= parent.literals.len(),
            *work <= work_limit,
        decreases parent.literals.len() - k,
    {
        if !consume_work(work, work_limit) { return None; }
        let p_lit = &parent.literals[k];
        let c_lit = &conclusion.literals[k];
        if p_lit.positive && c_lit.positive {
            if let (ExecAtom::Eq(s, t), ExecAtom::Eq(u, v)) = (&p_lit.atom, &c_lit.atom) {
                let Some(step_valid) = check_congruence_step_exec_with_work(
                    s, t, u, v, work, work_limit,
                ) else { return None; };
                if step_valid {
                    let mut all_others_match = true;
                    let mut j: usize = 0;
                    while j < parent.literals.len()
                        invariant
                            parent.literals.len() == conclusion.literals.len(),
                            k < parent.literals.len(),
                            j <= parent.literals.len(),
                            *work <= work_limit,
                            all_others_match ==> forall|m: int| 0 <= m < j as int && m != k as int
                                ==> view_literal(parent.literals@[m]) == view_literal(conclusion.literals@[m]),
                        decreases parent.literals.len() - j,
                    {
                        if !consume_work(work, work_limit) { return None; }
                        if j != k {
                            let Some(literals_match) = same_literal_with_work(
                                &parent.literals[j], &conclusion.literals[j], work, work_limit,
                            ) else { return None; };
                            if !literals_match { all_others_match = false; }
                        }
                        j += 1;
                    }
                    if all_others_match {
                        assert forall|m: int| 0 <= m < parent.literals@.len() && m != k as int implies {
                            view_clause(*parent).literals[m] == view_clause(*conclusion).literals[m]
                        } by {
                            assert(view_literal(parent.literals@[m]) == view_literal(conclusion.literals@[m]));
                            assert(view_clause(*parent).literals[m] == view_literal(parent.literals@[m]));
                            assert(view_clause(*conclusion).literals[m] == view_literal(conclusion.literals@[m]));
                        };
                        assert(view_clause(*parent).literals[k as int] == view_literal(*p_lit));
                        assert(view_clause(*conclusion).literals[k as int] == view_literal(*c_lit));
                        return Some(k);
                    }
                }
            }
        }
        k += 1;
    }
    None
}

fn check_clause_congruence_exec(
    parent: &ExecClause,
    conclusion: &ExecClause,
) -> (result: Option<usize>)
    ensures
        match result {
            Some(k) => valid_clause_congruence(view_clause(*parent), view_clause(*conclusion), k as int),
            None => true,
        },
{
    let mut work: usize = 0;
    check_clause_congruence_exec_with_work(parent, conclusion, &mut work, usize::MAX)
}

fn check_congruence_and_replay_with_work<D>(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*parent), interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(parent, work, work_limit)
        || !charge_clause_structure(conclusion, work, work_limit)
    {
        return false;
    }
    let Some(k) = check_clause_congruence_exec_with_work(
        parent, conclusion, work, work_limit,
    ) else {
        return false;
    };

    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(*parent), interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            clause_congruence_sound(
                view_clause(*parent),
                view_clause(*conclusion),
                k as int,
                interp,
            );
        };
    }
    true
}

fn check_congruence_and_replay<D>(
    parent: &ExecClause,
    conclusion: &ExecClause,
    work_limit: usize,
) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(*parent), interp)
        ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_congruence_and_replay_with_work::<D>(parent, conclusion, &mut work, work_limit)
}

fn check_clause_tautology_exec_with_work(
    clause: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (valid: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        valid == Some(true) ==> valid_clause_tautology(view_clause(*clause)),
{
    let mut i: usize = 0;
    while i < clause.literals.len()
        invariant i <= clause.literals.len(), *work <= work_limit,
        decreases clause.literals.len() - i,
    {
        if !consume_work(work, work_limit) { return None; }
        if clause.literals[i].positive {
            if let ExecAtom::Eq(s, t) = &clause.literals[i].atom {
                let Some(reflexive) = same_term_with_work(s, t, work, work_limit) else {
                    return None;
                };
                if reflexive {
                    proof {
                        let idx = i as int;
                        assert(0 <= idx < view_clause(*clause).literals.len());
                        assert(view_clause(*clause).literals[idx].positive);
                        assert(match view_clause(*clause).literals[idx].atom {
                            Atom::Eq(s_view, t_view) => s_view == t_view,
                            _ => false,
                        });
                    }
                    return Some(true);
                }
            }
        }
        let mut j: usize = i + 1;
        while j < clause.literals.len()
            invariant
                i < clause.literals.len(),
                i < j <= clause.literals.len(),
                *work <= work_limit,
            decreases clause.literals.len() - j,
        {
            if !consume_work(work, work_limit) { return None; }
            if clause.literals[i].positive != clause.literals[j].positive {
                let Some(atoms_match) = same_atom_with_work(
                    &clause.literals[i].atom, &clause.literals[j].atom, work, work_limit,
                ) else { return None; };
                if atoms_match {
                proof {
                    let idx_i = i as int;
                    let idx_j = j as int;
                    assert(0 <= idx_i < idx_j < view_clause(*clause).literals.len());
                    assert(view_clause(*clause).literals[idx_i].positive != view_clause(*clause).literals[idx_j].positive);
                    assert(view_clause(*clause).literals[idx_i].atom == view_clause(*clause).literals[idx_j].atom);
                }
                return Some(true);
                }
            }
            j += 1;
        }
        i += 1;
    }
    Some(false)
}

fn check_tautology_and_replay_with_work<D>(
    conclusion: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> clause_valid(view_clause(*conclusion), interp),
        *final(work) <= work_limit,
{
    if !charge_clause_structure(conclusion, work, work_limit) {
        return false;
    }
    let Some(is_tautology) = check_clause_tautology_exec_with_work(
        conclusion, work, work_limit,
    ) else { return false; };
    if !is_tautology {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies clause_valid(view_clause(*conclusion), interp) by {
            clause_tautology_sound(view_clause(*conclusion), interp);
        };
    }
    true
}

fn check_tautology_and_replay<D>(
    conclusion: &ExecClause,
    work_limit: usize,
) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> clause_valid(view_clause(*conclusion), interp)
{
    let mut work: usize = 0;
    check_tautology_and_replay_with_work::<D>(conclusion, &mut work, work_limit)
}

fn replace_literal_position_exec_refines_substitution(
    literal: &ExecLiteral,
    bindings: &Vec<ExecBinding>,
    slot: u64,
    path: &Vec<u64>,
    replacement: &ExecTerm,
) -> (result: Option<ExecLiteral>)
    ensures result.is_some() ==> replace_literal_at_position(
        substitute_literal(view_literal(*literal), view_subst(bindings@)),
        slot as nat,
        view_position(path@),
        apply(view(*replacement), view_subst(bindings@)),
    ).is_some()
{
    let substituted = substitute_literal_exec(literal, bindings);
    let instantiated_replacement = apply_exec(replacement, bindings);
    let replaced = replace_literal_position_exec(
        &substituted, slot, path, &instantiated_replacement,
    );
    match replaced {
        Some(value) => {
            assert(replace_literal_at_position(
                substitute_literal(view_literal(*literal), view_subst(bindings@)),
                slot as nat, view_position(path@),
                apply(view(*replacement), view_subst(bindings@)),
            ) == Some(view_literal(value)));
            Some(value)
        },
        None => None,
    }
}

/// Validate a supplied finite simultaneous-unifier certificate. This does not
/// compute an MGU; it verifies domain uniqueness and that applying the same
/// substitution to both selected terms makes them equal.
fn check_unifier(
    left: &ExecTerm,
    right: &ExecTerm,
    bindings: &Vec<ExecBinding>,
    work_limit: usize,
) -> (unifies: bool)
    ensures unifies == ((bindings.len() == 0
        || bindings.len() <= work_limit / bindings.len())
        && domain_unique(view_subst(bindings@))
        && apply(view(*left), view_subst(bindings@))
            == apply(view(*right), view_subst(bindings@)))
{
    if !check_domain_unique(bindings, work_limit) {
        return false;
    }
    let left_instance = apply_exec(left, bindings);
    let right_instance = apply_exec(right, bindings);
    let same = same_term(&left_instance, &right_instance);
    assert(same == (apply(view(*left), view_subst(bindings@))
        == apply(view(*right), view_subst(bindings@))));
    same
}

fn check_unifier_with_work(
    left: &ExecTerm,
    right: &ExecTerm,
    bindings: &Vec<ExecBinding>,
    work: &mut usize,
    work_limit: usize,
) -> (unifies: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        unifies ==> domain_unique(view_subst(bindings@)),
        unifies ==> apply(view(*left), view_subst(bindings@))
            == apply(view(*right), view_subst(bindings@))
{
    if !check_domain_unique_with_work(bindings, work, work_limit) {
        return false;
    }
    let Some(left_instance) = apply_exec_with_work(left, bindings, work, work_limit) else {
        return false;
    };
    let Some(right_instance) = apply_exec_with_work(right, bindings, work, work_limit) else {
        return false;
    };
    let Some(same) = same_term_with_work(
        &left_instance, &right_instance, work, work_limit,
    ) else { return false; };
    same
}

proof fn accepted_unifier_has_semantic_equal_instances(
    left: ExecTerm,
    right: ExecTerm,
    bindings: Seq<ExecBinding>,
)
    requires domain_unique(view_subst(bindings)),
        apply(view(left), view_subst(bindings)) == apply(view(right), view_subst(bindings)),
    ensures apply(view(left), view_subst(bindings))
        == apply(view(right), view_subst(bindings))
{}

fn selected_atom_term_exec(
    atom: &ExecAtom,
    slot: u64,
    path: &Vec<u64>,
) -> (result: Option<ExecTerm>)
    ensures match result {
        Some(term) => atom_at_position(view_atom(*atom), slot as nat, view_position(path@))
            == Some(view(term)),
        None => atom_at_position(view_atom(*atom), slot as nat, view_position(path@)) == None,
    }
{
    let root = match atom {
        ExecAtom::Pred0(_) => return None,
        ExecAtom::Pred1(_, arg) => {
            if slot != 0 { return None; }
            copy_term(arg)
        },
        ExecAtom::Pred2(_, left, right) => {
            if slot == 0 { copy_term(left) }
            else if slot == 1 { copy_term(right) }
            else { return None; }
        },
        ExecAtom::Eq(left, right) => {
            if slot == 0 { copy_term(left) }
            else if slot == 1 { copy_term(right) }
            else { return None; }
        },
    };
    let result = subterm_at_exec(&root, path, 0);
    assert(match result {
        Some(term) => atom_at_position(view_atom(*atom), slot as nat, view_position(path@))
            == Some(view(term)),
        None => atom_at_position(view_atom(*atom), slot as nat, view_position(path@)) == None,
    });
    result
}

fn selected_atom_term_exec_with_work(
    atom: &ExecAtom,
    slot: u64,
    path: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<ExecTerm>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> atom_at_position(view_atom(*atom), slot as nat, view_position(path@))
            == Some(view(result.unwrap()))
{
    // Charge the atom traversal and path before selecting/copying a subterm.
    if !charge_atom_structure(atom, work, work_limit) { return None; }
    if !charge_u64_sequence(path, work, work_limit) { return None; }
    selected_atom_term_exec(atom, slot, path)
}

proof fn proposed_unifier_certificate_sound(
    left: ExecTerm,
    right: ExecTerm,
    bindings: Seq<ExecBinding>,
)
    requires domain_unique(view_subst(bindings)),
        apply(view(left), view_subst(bindings)) == apply(view(right), view_subst(bindings)),
    ensures view(apply_exec_model(left, bindings)) == view(apply_exec_model(right, bindings))
{
    apply_view_exec_term(left, bindings);
    apply_view_exec_term(right, bindings);
}

spec fn selected_source_left(certificate: SuperpositionCertificate) -> Term {
    match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(left, _) => apply(view(left), view_subst(certificate.source_freshening@)),
        _ => Term::Var(0),
    }
}

spec fn selected_source_left_after_freshening(certificate: SuperpositionCertificate) -> Term {
    apply(selected_source_left(certificate), view_subst(certificate.unifier@))
}

spec fn certificate_selected_source_left(certificate: SuperpositionCertificate) -> Term {
    match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(left, _) => apply(
            apply(view(left), view_subst(certificate.source_freshening@)),
            view_subst(certificate.unifier@),
        ),
        _ => Term::Var(0),
    }
}

spec fn certificate_selected_source_right(certificate: SuperpositionCertificate) -> Term {
    match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(_, right) => apply(
            apply(view(right), view_subst(certificate.source_freshening@)),
            view_subst(certificate.unifier@),
        ),
        _ => Term::Var(0),
    }
}

spec fn source_right_exec(certificate: SuperpositionCertificate) -> ExecTerm {
    match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(_, right) => right,
        _ => ExecTerm::Var(0),
    }
}

spec fn certificate_selected_target_raw_term(certificate: SuperpositionCertificate) -> Option<Term> {
    atom_at_position(
        view_atom(certificate.target.literals@[certificate.target_literal_index as int].atom),
        certificate.target_argument_slot as nat,
        view_position(certificate.target_path@),
    )
}

spec fn certificate_selected_target_fresh_term(certificate: SuperpositionCertificate) -> Option<Term> {
    match atom_at_position(
        view_atom(certificate.target.literals@[certificate.target_literal_index as int].atom),
        certificate.target_argument_slot as nat,
        view_position(certificate.target_path@),
    ) {
        Some(term) => Some(apply(term, view_subst(certificate.target_freshening@))),
        None => None,
    }
}

spec fn selected_source_right(certificate: SuperpositionCertificate) -> Term {
    match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(_, right) => view(right),
        _ => Term::Var(0),
    }
}

spec fn selected_target_subterm(certificate: SuperpositionCertificate) -> Term {
    match atom_at_position(
        view_atom(certificate.target.literals@[certificate.target_literal_index as int].atom),
        certificate.target_argument_slot as nat,
        view_position(certificate.target_path@),
    ) {
        Some(term) => apply(term, view_subst(certificate.target_freshening@)),
        None => Term::Var(0),
    }
}

spec fn selected_target_subterm_after_freshening(certificate: SuperpositionCertificate) -> Term {
    apply(selected_target_subterm(certificate), view_subst(certificate.unifier@))
}

spec fn selected_rewrite_rhs(certificate: SuperpositionCertificate) -> Term {
    apply(apply(selected_source_right(certificate),
        view_subst(certificate.source_freshening@)), view_subst(certificate.unifier@))
}

spec fn expected_superposition_conclusion(
    certificate: SuperpositionCertificate,
    work_limit: nat,
) -> Seq<Literal> {
    let source_fresh = substitute_clause(view_clause(certificate.source),
        view_subst(certificate.source_freshening@));
    let target_fresh = substitute_clause(view_clause(certificate.target),
        view_subst(certificate.target_freshening@));
    let source_instance = substitute_clause(source_fresh, view_subst(certificate.unifier@));
    let target_instance = substitute_clause(target_fresh, view_subst(certificate.unifier@));
    let right = match certificate.source.literals@[certificate.source_equality_index as int].atom {
        ExecAtom::Eq(_, rhs) => apply(apply(view(rhs), view_subst(certificate.source_freshening@)),
            view_subst(certificate.unifier@)),
        _ => Term::Var(0),
    };
    let target_rewritten = match replace_literal_at_position(
        target_instance.literals[certificate.target_literal_index as int],
        certificate.target_argument_slot as nat,
        view_position(certificate.fresh_target_path@),
        right,
    ) {
        Some(literal) => literal,
        None => target_instance.literals[certificate.target_literal_index as int],
    };
    source_instance.literals.subrange(0, certificate.source_equality_index as int)
        + source_instance.literals.subrange(
            certificate.source_equality_index as int + 1, source_instance.literals.len() as int)
        + target_instance.literals.update(certificate.target_literal_index as int, target_rewritten)
}

fn check_superposition_certificate_with_work(
    certificate: &SuperpositionCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> replay_semantic_premises(*certificate),
        accepted ==> certificate.target_path@ == certificate.fresh_target_path@
        && accepted ==> certificate.source.literals.len()
            + certificate.target.literals.len()
            + certificate.source_freshening.len()
            + certificate.target_freshening.len()
            + certificate.unifier.len()
            + certificate.target_path.len()
            + certificate.fresh_target_path.len()
            + certificate.conclusion.literals.len() <= work_limit
        && accepted ==> certificate.source_equality_index < certificate.source.literals.len()
        && accepted ==> certificate.target_literal_index < certificate.target.literals.len()
        && accepted ==> certificate.source.literals@[certificate.source_equality_index as int].positive
        && accepted ==> match certificate.source.literals@[certificate.source_equality_index as int].atom {
            ExecAtom::Eq(ExecTerm::Var(_), _) => false,
            ExecAtom::Eq(_, _) => true,
            _ => false,
        }
        && accepted ==> forall|v: u64| term_clause_view_contains(certificate.source, v)
            ==> exists|fresh: u64| lookup(view_subst(certificate.source_freshening@), v)
                == Some(Term::Var(fresh))
        && accepted ==> forall|v: u64| term_clause_view_contains(certificate.target, v)
            ==> exists|fresh: u64| lookup(view_subst(certificate.target_freshening@), v)
                == Some(Term::Var(fresh))
        && accepted ==> forall|v: u64|
            literal_variables(view_literal(
                certificate.target.literals@[certificate.target_literal_index as int]))
                .contains(v)
            ==> exists|fresh: u64|
                lookup(view_subst(certificate.target_freshening@), v)
                    == Some(Term::Var(fresh))
        && accepted ==> forall|v: u64|
            literal_variables(view_literal(
                certificate.target.literals@[certificate.target_literal_index as int]))
                .contains(v)
            ==> term_clause_view_contains(certificate.target, v)
        && accepted ==> certificate_selected_source_left(*certificate)
            == selected_target_subterm_after_freshening(*certificate)
        && accepted ==> selected_rewrite_rhs(*certificate)
            == apply(apply(certificate_selected_source_right(*certificate),
                view_subst(certificate.source_freshening@)), view_subst(certificate.unifier@))
        && accepted ==> selected_source_left_after_freshening(*certificate)
            == selected_target_subterm_after_freshening(*certificate)
        && accepted ==> selected_rewrite_rhs(*certificate)
            == apply(apply(selected_source_right(*certificate),
                view_subst(certificate.source_freshening@)), view_subst(certificate.unifier@))
        && accepted ==> certificate_selected_source_left(*certificate)
            == apply(apply(selected_source_left(*certificate),
                view_subst(certificate.source_freshening@)),
                view_subst(certificate.unifier@))
        && accepted ==> certificate_selected_source_right(*certificate)
            == apply(apply(view(source_right_exec(*certificate)),
                view_subst(certificate.source_freshening@)),
                view_subst(certificate.unifier@))
        && accepted ==> certificate_selected_target_fresh_term(*certificate)
            == Some(selected_target_subterm(*certificate))
        && accepted ==> match certificate_selected_target_raw_term(*certificate) {
            Some(raw) => selected_target_subterm(*certificate)
                == apply(raw, view_subst(certificate.target_freshening@)),
            None => false,
        }
        && accepted ==> match certificate_selected_target_fresh_term(*certificate) {
            Some(fresh) => apply(fresh, view_subst(certificate.unifier@))
                == selected_target_subterm_after_freshening(*certificate),
            None => false,
        }
        && accepted ==> literal_at_position(
            substitute_literal(
                substitute_literal(
                    view_literal(certificate.target.literals@[
                        certificate.target_literal_index as int]),
                    view_subst(certificate.target_freshening@)),
                view_subst(certificate.unifier@)),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
        ) == Some(selected_target_subterm_after_freshening(*certificate))
        && accepted ==> replace_literal_at_position(
            substitute_literal(
                substitute_literal(
                    view_literal(certificate.target.literals@[
                        certificate.target_literal_index as int]),
                    view_subst(certificate.target_freshening@)),
                view_subst(certificate.unifier@)),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
            selected_rewrite_rhs(*certificate),
        ).is_some()
        && accepted ==> match replace_literal_at_position(
            substitute_literal(
                substitute_literal(
                    view_literal(certificate.target.literals@[
                        certificate.target_literal_index as int]),
                    view_subst(certificate.target_freshening@)),
                view_subst(certificate.unifier@)),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
            selected_rewrite_rhs(*certificate),
        ) {
            Some(rewritten) => rewritten == match replace_literal_at_position(
                substitute_literal(
                    substitute_literal(
                        view_literal(certificate.target.literals@[
                            certificate.target_literal_index as int]),
                        view_subst(certificate.target_freshening@)),
                    view_subst(certificate.unifier@)),
                certificate.target_argument_slot as nat,
                view_position(certificate.target_path@),
                certificate_selected_source_right(*certificate),
            ) {
                Some(expected) => expected,
                None => rewritten,
            },
            None => false,
        }
        && accepted ==> view_clause(certificate.conclusion).literals.len()
            == certificate.source.literals.len() - 1 + certificate.target.literals.len()
        && accepted ==> atom_at_position(
            view_atom(certificate.target.literals@[certificate.target_literal_index as int].atom),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
        ).is_some()
        && accepted ==> match atom_at_position(
            view_atom(certificate.target.literals@[certificate.target_literal_index as int].atom),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
        ) {
            Some(raw) => selected_target_subterm(*certificate)
                == apply(raw, view_subst(certificate.target_freshening@)),
            None => false,
        }
        && accepted ==> forall|i: int| 0 <= i < certificate.source.literals@.len()
            ==> renames_variables_on(view_subst(certificate.source_freshening@),
                literal_variables(view_literal(certificate.source.literals@[i]))),
        accepted ==> forall|i: int| 0 <= i < certificate.target.literals@.len()
            ==> renames_variables_on(view_subst(certificate.target_freshening@),
                literal_variables(view_literal(certificate.target.literals@[i])))
{
    if !charge_clause_structure(&certificate.source, work, work_limit)
        || !charge_clause_structure(&certificate.target, work, work_limit)
        || !charge_clause_structure(&certificate.conclusion, work, work_limit)
        || !charge_binding_structure(&certificate.source_freshening, work, work_limit)
        || !charge_binding_structure(&certificate.target_freshening, work, work_limit)
        || !charge_binding_structure(&certificate.unifier, work, work_limit)
    {
        return false;
    }
    if certificate.source.literals.len() > work_limit
        || certificate.target.literals.len() > work_limit - certificate.source.literals.len()
    {
        return false;
    }
    let mut remaining_work = work_limit - certificate.source.literals.len()
        - certificate.target.literals.len();
    if certificate.source_freshening.len() > remaining_work { return false; }
    remaining_work -= certificate.source_freshening.len();
    if certificate.target_freshening.len() > remaining_work { return false; }
    remaining_work -= certificate.target_freshening.len();
    if certificate.unifier.len() > remaining_work { return false; }
    remaining_work -= certificate.unifier.len();
    if certificate.target_path.len() > remaining_work { return false; }
    remaining_work -= certificate.target_path.len();
    if certificate.fresh_target_path.len() > remaining_work { return false; }
    remaining_work -= certificate.fresh_target_path.len();
    if certificate.conclusion.literals.len() > remaining_work { return false; }
    let Some(paths_match) = same_u64_sequence_with_work(
        &certificate.target_path, &certificate.fresh_target_path,
        work, work_limit,
    ) else {
        return false;
    };
    if !paths_match {
        return false;
    }

    if certificate.source_equality_index >= certificate.source.literals.len()
        || certificate.target_literal_index >= certificate.target.literals.len()
    {
        return false;
    }

    let source_literal = &certificate.source.literals[certificate.source_equality_index];
    if !source_literal.positive { return false; }
    let ExecAtom::Eq(source_left, source_right) = &source_literal.atom else { return false; };
    if let ExecTerm::Var(_) = source_left { return false; }

    let left_variables = match collect_clause_variables_bounded_with_work(
        &certificate.source, work, work_limit,
    ) {
        Some(vars) => vars,
        None => return false,
    };
    let right_variables = match collect_clause_variables_bounded_with_work(
        &certificate.target, work, work_limit,
    ) {
        Some(vars) => vars,
        None => return false,
    };
    // Both parent freshening validations debit the same local meter.
    let fresh_source = match freshen_clause_apart_with_work(
        &certificate.source,
        &left_variables,
        &right_variables,
        &certificate.source_freshening,
        work,
        work_limit,
    ) {
        Some(clause) => clause,
        None => return false,
    };
    assert(view_clause(fresh_source)
        == substitute_clause(view_clause(certificate.source),
            view_subst(certificate.source_freshening@)));
    let fresh_source_variables = match collect_clause_variables_bounded_with_work(
        &fresh_source, work, work_limit,
    ) {
        Some(vars) => vars,
        None => return false,
    };
    let mut avoid_target: Vec<u64> = Vec::new();
    if !extend_unique_with_work(
        &mut avoid_target, &right_variables, work, work_limit,
    ) || !extend_unique_with_work(
        &mut avoid_target, &fresh_source_variables, work, work_limit,
    )
    {
        return false;
    }
    let target_literal_freshening_vars = match collect_clause_variables_bounded_with_work(
        &ExecClause { literals: vec![copy_literal(
            &certificate.target.literals[certificate.target_literal_index],
        )] },
        work,
        work_limit,
    ) {
        Some(vars) => vars,
        None => return false,
    };
    if !is_variable_renaming(&target_literal_freshening_vars, &certificate.target_freshening) {
        return false;
    }
    let fresh_target = match freshen_clause_apart_with_work(
        &certificate.target,
        &right_variables,
        &avoid_target,
        &certificate.target_freshening,
        work,
        work_limit,
    ) {
        Some(clause) => clause,
        None => return false,
    };
    assert(view_clause(fresh_target)
        == substitute_clause(view_clause(certificate.target),
            view_subst(certificate.target_freshening@)));
    if certificate.source_equality_index >= fresh_source.literals.len()
        || certificate.target_literal_index >= fresh_target.literals.len()
    {
        return false;
    }

    let target_subterm_result = selected_atom_term_exec_with_work(
        &certificate.target.literals[certificate.target_literal_index].atom,
        certificate.target_argument_slot,
        &certificate.target_path,
        work,
        work_limit,
    );
    let Some(target_subterm) = target_subterm_result else { return false; };
    let source_eq_fresh = &fresh_source.literals[certificate.source_equality_index];
    let ExecAtom::Eq(fresh_source_left, _) = &source_eq_fresh.atom else { return false; };
    assert(view_clause(fresh_source).literals[certificate.source_equality_index as int]
        == substitute_literal(view_literal(*source_literal),
            view_subst(certificate.source_freshening@)));
    let target_selected = &fresh_target.literals[certificate.target_literal_index];
    let Some(fresh_target_subterm) = selected_atom_term_exec_with_work(
        &target_selected.atom, certificate.target_argument_slot, &certificate.fresh_target_path,
        work, work_limit,
    ) else { return false; };
    let Some(raw_selected_after_freshening) = apply_exec_with_work(
        &target_subterm, &certificate.target_freshening,
        work, work_limit,
    ) else { return false; };
    let Some(raw_target_matches) = same_term_with_work(
        &raw_selected_after_freshening, &fresh_target_subterm,
        work, work_limit,
    ) else { return false; };
    if !raw_target_matches {
        return false;
    }
    let unifies = check_unifier_with_work(
        fresh_source_left, &fresh_target_subterm, &certificate.unifier,
        work, work_limit,
    );
    if !unifies {
        return false;
    }
    assert(view(*fresh_source_left)
        == apply(view(*source_left), view_subst(certificate.source_freshening@)));
    assert(domain_unique(view_subst(certificate.unifier@)));
    assert(apply(view(*fresh_source_left), view_subst(certificate.unifier@))
        == apply(view(fresh_target_subterm), view_subst(certificate.unifier@)));
    assert(certificate_selected_source_left(*certificate)
        == apply(view(*fresh_source_left), view_subst(certificate.unifier@)));
    assert(certificate_selected_target_fresh_term(*certificate)
        == Some(view(fresh_target_subterm)));
    assert(certificate_selected_target_raw_term(*certificate)
        == Some(view(target_subterm)));
    assert(apply(view(fresh_target_subterm), view_subst(certificate.unifier@))
        == selected_target_subterm_after_freshening(*certificate));
    assert(certificate_selected_source_left(*certificate)
        == selected_target_subterm_after_freshening(*certificate));
    proof {
        let raw_target_literal = view_literal(
            certificate.target.literals@[certificate.target_literal_index as int]);
        assert(literal_at_position(raw_target_literal,
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@)).is_some());
        literal_position_substitution_success(
            raw_target_literal,
            view_subst(certificate.target_freshening@),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
        );
        let freshened_target_literal = substitute_literal(
            raw_target_literal, view_subst(certificate.target_freshening@));
        assert(literal_at_position(freshened_target_literal,
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@)).is_some());
        literal_position_substitution_success(
            freshened_target_literal,
            view_subst(certificate.unifier@),
            certificate.target_argument_slot as nat,
            view_position(certificate.target_path@),
        );
    }
    let source_right = match &source_eq_fresh.atom {
        ExecAtom::Eq(_, right) => right,
        _ => return false,
    };
    let Some(instantiated_source_left) = apply_exec_with_work(
        fresh_source_left, &certificate.unifier,
        work, work_limit,
    ) else { return false; };
    let Some(instantiated_source_right) = apply_exec_with_work(
        source_right, &certificate.unifier,
        work, work_limit,
    ) else { return false; };
    assert(view(*source_right)
        == apply(view(source_right_exec(*certificate)),
            view_subst(certificate.source_freshening@)));
    assert(view(instantiated_source_right)
        == certificate_selected_source_right(*certificate));
    assert(view(*source_right)
        == apply(view(source_right_exec(*certificate)),
            view_subst(certificate.source_freshening@)));
    assert(view(instantiated_source_right)
        == apply(view(*source_right), view_subst(certificate.unifier@)));
    assert(view(instantiated_source_right) == certificate_selected_source_right(*certificate));
    let Some(raw_selected_after_freshening) = apply_exec_with_work(
        &target_subterm, &certificate.target_freshening,
        work, work_limit,
    ) else { return false; };
    let Some(raw_target_matches_again) = same_term_with_work(
        &raw_selected_after_freshening, &fresh_target_subterm,
        work, work_limit,
    ) else { return false; };
    if !raw_target_matches_again {
        return false;
    }
    let Some(selected_after_unification) = apply_exec_with_work(
        &fresh_target_subterm, &certificate.unifier,
        work, work_limit,
    ) else { return false; };
    let Some(selected_terms_match) = same_term_with_work(
        &instantiated_source_left, &selected_after_unification,
        work, work_limit,
    ) else { return false; };
    if !selected_terms_match {
        return false;
    }
    // Ensure both oriented source sides were instantiated by the same unifier;
    // the semantic theorem uses this exact RHS when constructing the resolvent.
    let _rewritten_rhs = instantiated_source_right;
    proof {
        let target_literal = view_literal(certificate.target.literals@[
            certificate.target_literal_index as int]);
        let tf = view_subst(certificate.target_freshening@);
        let u = view_subst(certificate.unifier@);
        let slot = certificate.target_argument_slot as nat;
        let path = view_position(certificate.target_path@);
        let raw = view(target_subterm);
        assert(literal_at_position(target_literal, slot, path) == Some(raw));
        literal_position_substitution_success(target_literal, tf, slot, path);
        literal_position_substitution_success(substitute_literal(target_literal, tf),
            u, slot, path);
        assert(literal_at_position(substitute_literal(substitute_literal(target_literal,
            tf), u), slot, path) == Some(apply(apply(raw, tf), u)));
        literal_position_replacement_exists(
            substitute_literal(substitute_literal(target_literal, tf), u),
            slot, path, selected_rewrite_rhs(*certificate));
        assert(replay_semantic_premises(*certificate));
    }
    true
}

fn check_superposition_certificate(certificate: &SuperpositionCertificate, work_limit: usize)
    -> (accepted: bool)
    ensures accepted ==> replay_semantic_premises(*certificate)
{
    let mut work: usize = 0;
    check_superposition_certificate_with_work(certificate, &mut work, work_limit)
}

fn is_variable_renaming(variables: &Vec<u64>, bindings: &Vec<ExecBinding>) -> (valid: bool)
    ensures valid == freshening_images_are_variable(bindings@, variables@)
{
    let mut i: usize = 0;
    while i < variables.len()
        invariant i <= variables.len(),
            forall|k: int| 0 <= k < i as int
                ==> renamed_variable(view_subst(bindings@), variables@[k]).is_some()
        decreases variables.len() - i
    {
        match lookup_exec(bindings, variables[i]) {
            Some(ExecTerm::Var(fresh)) => {
                assert(renamed_variable(view_subst(bindings@), variables@[i as int])
                    == Some(fresh));
            },
            Some(_) => {
                assert(renamed_variable(view_subst(bindings@), variables@[i as int]).is_none());
                return false;
            },
            None => {
                assert(renamed_variable(view_subst(bindings@), variables@[i as int]).is_none());
                return false;
            },
        }
        i += 1;
    }
    assert(i == variables.len());
    assert forall|k: int| 0 <= k < variables@.len()
        implies renamed_variable(view_subst(bindings@), variables@[k]).is_some() by {
        assert(k < i as int);
    }
    assert(i == variables.len());
    assert forall|k: int| 0 <= k < variables@.len()
        implies renamed_variable(view_subst(bindings@), variables@[k]).is_some() by {
        assert(k < i as int);
    }
    true
}

spec fn renames_all_variables(sigma: Substitution) -> bool {
    forall|v: u64| #[trigger] lookup(sigma, v).is_some()
        ==> exists|fresh: u64| lookup(sigma, v) == Some(Term::Var(fresh))
}

proof fn renaming_on_all_implies_finite_renaming(sigma: Substitution)
    requires renames_all_variables(sigma)
    ensures renaming_substitution(sigma)
{}

fn extend_unique(destination: &mut Vec<u64>, source: &Vec<u64>, work_limit: usize) -> (ok: bool)
{
    let mut i: usize = 0;
    while i < source.len()
        invariant i <= source.len()
        decreases source.len() - i
    {
        if destination.len() >= work_limit { return false; }
        let value = source[i];
        if !contains_u64(destination, value) {
            destination.push(value);
        }
        i += 1;
    }
    true
}

fn extend_unique_with_work(
    destination: &mut Vec<u64>,
    source: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (ok: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        ok ==> forall|i: int| 0 <= i < source@.len()
            ==> final(destination)@.contains(source@[i]),
        ok ==> forall|v: u64| old(destination)@.contains(v)
            ==> final(destination)@.contains(v),
{
    let mut i: usize = 0;
    while i < source.len()
        invariant i <= source.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < i as int
                ==> destination@.contains(source@[j]),
            forall|v: u64| old(destination)@.contains(v)
                ==> destination@.contains(v),
        decreases source.len() - i
    {
        if !consume_work(work, work_limit) { return false; }
        let Some(found) = contains_u64_with_work(destination, source[i], work, work_limit) else {
            return false;
        };
        if !found {
            if !consume_work(work, work_limit) { return false; }
            add_variable(destination, source[i]);
        }
        assert(destination@.contains(source@[i as int]));
        i += 1;
    }
    true
}

fn same_u64_sequence(left: &Vec<u64>, right: &Vec<u64>) -> (same: bool)
    ensures same == (left@ == right@)
{
    if left.len() != right.len() { return false; }
    let mut i: usize = 0;
    while i < left.len()
        invariant
            i <= left.len(),
            left.len() == right.len(),
            forall|j: int| 0 <= j < i as int ==> left@[j] == right@[j],
        decreases left.len() - i
    {
        if left[i] != right[i] { return false; }
        assert(left@[i as int] == right@[i as int]);
        i += 1;
    }
    assert forall|j: int| 0 <= j < left@.len() implies left@[j] == right@[j] by {
        assert(j < i as int);
    }
    assert(left@ == right@);
    true
}

fn same_u64_sequence_with_work(
    left: &Vec<u64>,
    right: &Vec<u64>,
    work: &mut usize,
    work_limit: usize,
) -> (result: Option<bool>)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        result.is_some() ==> result.unwrap() == (left@ == right@)
{
    // Charge both path sequences before element-wise comparison.
    if !charge_u64_sequence(left, work, work_limit)
        || !charge_u64_sequence(right, work, work_limit)
    {
        return None;
    }
    Some(same_u64_sequence(left, right))
}

/// Remove exactly one occurrence; duplicates in either context are preserved.
spec fn parent_context(parent: Clause, selected: int) -> Clause {
    Clause { literals: parent.literals.subrange(0, selected)
        + parent.literals.subrange(selected + 1, parent.literals.len() as int) }
}

proof fn parent_context_facts<D>(parent: Clause, selected: int, sigma: Substitution,
    interp: Interpretation<D>)
    requires 0 <= selected < parent.literals.len(),
    ensures
        parent_context(substitute_clause(parent, sigma), selected)
            == substitute_clause(parent_context(parent, selected), sigma),
        clause_valid(parent, interp)
            ==> clause_valid(append_literal(parent_context(parent, selected),
                parent.literals[selected]), interp),
{
    let context = parent_context(parent, selected);
    assert(parent_context(substitute_clause(parent, sigma), selected).literals
        =~= substitute_clause(context, sigma).literals);
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        && clause_valid(parent, interp)
        implies clause_holds(append_literal(context, parent.literals[selected]),
            interp, valuation) by {
        let i = choose|i: int| 0 <= i < parent.literals.len()
            && literal_holds(parent.literals[i], interp, valuation);
        if i == selected {
            assert(append_literal(context, parent.literals[selected]).literals[
                context.literals.len() as int] == parent.literals[i]);
        } else {
            let j = if i < selected { i } else { i - 1 };
            assert(0 <= j < context.literals.len());
            assert(context.literals[j] == parent.literals[i]);
            assert(append_literal(context, parent.literals[selected]).literals[j]
                == parent.literals[i]);
        }
    }
}

/// Exactly the semantic premises exported by successful certificate checking.
spec fn replay_semantic_premises(c: SuperpositionCertificate) -> bool {
    let source = view_clause(c.source);
    let target = view_clause(c.target);
    let si = c.source_equality_index as int;
    let ti = c.target_literal_index as int;
    let sf = view_subst(c.source_freshening@);
    let tf = view_subst(c.target_freshening@);
    let u = view_subst(c.unifier@);
    0 <= si < source.literals.len() && 0 <= ti < target.literals.len()
        && c.target_path@ == c.fresh_target_path@
        && source.literals[si].positive
        && match source.literals[si].atom {
            Atom::Eq(left, right) => match certificate_selected_target_raw_term(c) {
                Some(raw) => apply(apply(left, sf), u) == apply(apply(raw, tf), u)
                    && literal_at_position(substitute_literal(
                        substitute_literal(target.literals[ti], tf), u),
                        c.target_argument_slot as nat, view_position(c.target_path@))
                        == Some(apply(apply(raw, tf), u))
                    && replace_literal_at_position(substitute_literal(
                        substitute_literal(target.literals[ti], tf), u),
                        c.target_argument_slot as nat, view_position(c.target_path@),
                        apply(apply(right, sf), u)).is_some(),
                None => false,
            },
            _ => false,
        }
}

/// Bridge arbitrary selected indices and exact executable sequence order to
/// the context-based standardized superposition theorem.
proof fn accepted_replay_preserves_validity<D>(c: SuperpositionCertificate,
    work_limit: nat, interp: Interpretation<D>)
    requires interpretation_well_formed(interp), replay_semantic_premises(c),
        view_clause(c.conclusion).literals == expected_superposition_conclusion(c, work_limit),
        clause_valid(view_clause(c.source), interp),
        clause_valid(view_clause(c.target), interp),
    ensures clause_valid(view_clause(c.conclusion), interp)
{
    let source = view_clause(c.source);
    let target = view_clause(c.target);
    let si = c.source_equality_index as int;
    let ti = c.target_literal_index as int;
    let sf = view_subst(c.source_freshening@);
    let tf = view_subst(c.target_freshening@);
    let u = view_subst(c.unifier@);
    let sc = parent_context(source, si);
    let tc = parent_context(target, ti);
    let source_instance = substitute_clause(substitute_clause(source, sf), u);
    let target_instance = substitute_clause(substitute_clause(target, tf), u);
    parent_context_facts(source, si, sf, interp);
    parent_context_facts(target, ti, tf, interp);
    parent_context_facts(substitute_clause(source, sf), si, u, interp);
    parent_context_facts(substitute_clause(target, tf), ti, u, interp);
    let (left, right) = match source.literals[si].atom {
        Atom::Eq(left, right) => (left, right),
        _ => { assert(false); return; },
    };
    let raw = certificate_selected_target_raw_term(c).unwrap();
    let rewritten = replace_literal_at_position(target_instance.literals[ti],
        c.target_argument_slot as nat, view_position(c.target_path@),
        apply(apply(right, sf), u)).unwrap();
    let sci = substitute_clause(substitute_clause(sc, sf), u);
    let tci = substitute_clause(substitute_clause(tc, tf), u);
    let conclusion = view_clause(c.conclusion);
    assert(conclusion.literals == parent_context(source_instance, si).literals
        + target_instance.literals.update(ti, rewritten));
    assert forall|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
        implies clause_holds(conclusion, interp, valuation) by {
        standardized_superposition_sound(sc, source.literals[si], tc,
            target.literals[ti], left, right, raw, c.target_argument_slot as nat,
            view_position(c.target_path@), sf, tf, u, interp, valuation);
        if clause_holds(sci, interp, valuation) {
            let i = choose|i: int| 0 <= i < sci.literals.len()
                && literal_holds(sci.literals[i], interp, valuation);
            assert(conclusion.literals[i] == sci.literals[i]);
        } else if clause_holds(tci, interp, valuation) {
            let i = choose|i: int| 0 <= i < tci.literals.len()
                && literal_holds(tci.literals[i], interp, valuation);
            let j = if i < ti { i } else { i + 1 };
            assert(0 <= j < target_instance.literals.len() && j != ti);
            assert(tci.literals[i] == target_instance.literals[j]);
            assert(conclusion.literals[sci.literals.len() + j] == tci.literals[i]);
        } else {
            assert(literal_holds(rewritten, interp, valuation));
            assert(conclusion.literals[sci.literals.len() + ti] == rewritten);
        }
    }
}

fn check_superposition_and_replay_with_work<D>(
    certificate: &SuperpositionCertificate,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> certificate.source.literals.len()
            + certificate.target.literals.len()
            + certificate.conclusion.literals.len() <= work_limit
        && accepted ==> clause_equal(view_clause(certificate.conclusion),
            Clause { literals: expected_superposition_conclusion(
                *certificate, work_limit as nat) }),
        accepted ==> replay_semantic_premises(*certificate),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.source), interp)
            && clause_valid(view_clause(certificate.target), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp),
{
    if !charge_clause_structure(&certificate.source, work, work_limit)
        || !charge_clause_structure(&certificate.target, work, work_limit)
        || !charge_clause_structure(&certificate.conclusion, work, work_limit)
        || !charge_binding_structure(&certificate.source_freshening, work, work_limit)
        || !charge_binding_structure(&certificate.target_freshening, work, work_limit)
        || !charge_binding_structure(&certificate.unifier, work, work_limit)
    {
        return false;
    }
    assert(*work <= work_limit);
    if certificate.source.literals.len() > work_limit
        || certificate.target.literals.len() > work_limit - certificate.source.literals.len()
    {
        return false;
    }
    let replay_work = certificate.source.literals.len() + certificate.target.literals.len();
    if certificate.conclusion.literals.len() > work_limit - replay_work {
        return false;
    }
    if !check_superposition_certificate_with_work(certificate, work, work_limit) {
        return false;
    }
    if certificate.source_equality_index >= certificate.source.literals.len()
        || certificate.target_literal_index >= certificate.target.literals.len()
    {
        return false;
    }
    // Continue the preflight counter through replay freshening and output.
    let Some(target_variables) = collect_clause_variables_bounded_with_work(
        &certificate.target, work, work_limit,
    ) else {
        return false;
    };
    let Some(source_variables) = collect_clause_variables_bounded_with_work(
        &certificate.source, work, work_limit,
    ) else {
        return false;
    };
    let Some(fresh_source) = freshen_clause_apart_with_work(
        &certificate.source,
        &source_variables,
        &target_variables,
        &certificate.source_freshening,
        work,
        work_limit,
    ) else { return false; };
    let Some(fresh_source_variables) = collect_clause_variables_bounded_with_work(
        &fresh_source, work, work_limit,
    ) else {
        return false;
    };
    let mut target_avoid = Vec::new();
    if !extend_unique_with_work(
        &mut target_avoid, &target_variables, work, work_limit,
    ) || !extend_unique_with_work(
        &mut target_avoid, &fresh_source_variables, work, work_limit,
    )
    {
        return false;
    }
    let Some(fresh_target) = freshen_clause_apart_with_work(
        &certificate.target,
        &target_variables,
        &target_avoid,
        &certificate.target_freshening,
        work,
        work_limit,
    ) else { return false; };
    let Some((instantiated_source, instantiated_target)) =
        instantiate_superposition_parents_with_work(
            &fresh_source, &fresh_target, &certificate.unifier,
            work, work_limit,
        )
    else { return false; };
    if certificate.source_equality_index >= instantiated_source.literals.len()
        || certificate.target_literal_index >= instantiated_target.literals.len()
    {
        return false;
    }

    let source_literal = &instantiated_source.literals[certificate.source_equality_index];
    let ExecAtom::Eq(_, source_right) = &source_literal.atom else { return false; };
    assert(view_clause(instantiated_source)
        == substitute_clause(
            substitute_clause(view_clause(certificate.source),
                view_subst(certificate.source_freshening@)),
            view_subst(certificate.unifier@)));
    assert(view_clause(instantiated_target)
        == substitute_clause(
            substitute_clause(view_clause(certificate.target),
                view_subst(certificate.target_freshening@)),
            view_subst(certificate.unifier@)));
    assert(view(*source_right) == certificate_selected_source_right(*certificate));
    assert(view(*source_right) == selected_rewrite_rhs(*certificate));
    let Some(rewritten_target) = replace_clause_literal_exec_with_work(
        &instantiated_target,
        certificate.target_literal_index,
        certificate.target_argument_slot,
        &certificate.fresh_target_path,
        source_right,
        work,
        work_limit,
    ) else { return false; };

    let Some(replayed_conclusion) = build_superposition_conclusion_exec_with_work(
        &instantiated_source, certificate.source_equality_index, &rewritten_target,
        work, work_limit,
    ) else { return false; };
    assert(view_clause(replayed_conclusion).literals
        == expected_superposition_conclusion(*certificate, work_limit as nat));
    let conclusion = &certificate.conclusion;
    let Some(same) = same_clause_exact_with_work(
        &replayed_conclusion, conclusion, work, work_limit,
    ) else { return false; };
    if !same { return false; }
    assert(clause_equal(view_clause(replayed_conclusion), view_clause(*conclusion)));
    assert(clause_equal(view_clause(*conclusion), Clause {
        literals: expected_superposition_conclusion(*certificate, work_limit as nat),
    }));
    assert(view_clause(certificate.conclusion).literals
        =~= expected_superposition_conclusion(*certificate, work_limit as nat));
    assert(replay_semantic_premises(*certificate));
    assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && clause_valid(view_clause(certificate.source), interp)
        && clause_valid(view_clause(certificate.target), interp)
        implies clause_valid(view_clause(certificate.conclusion), interp) by {
        accepted_replay_preserves_validity(*certificate, work_limit as nat, interp);
    }
    true
}

fn check_superposition_and_replay<D>(certificate: &SuperpositionCertificate, work_limit: usize)
    -> (accepted: bool)
    ensures accepted ==> certificate.source.literals.len()
            + certificate.target.literals.len()
            + certificate.conclusion.literals.len() <= work_limit
        && accepted ==> clause_equal(view_clause(certificate.conclusion),
            Clause { literals: expected_superposition_conclusion(
                *certificate, work_limit as nat) }),
        accepted ==> replay_semantic_premises(*certificate),
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(certificate.source), interp)
            && clause_valid(view_clause(certificate.target), interp)
            ==> clause_valid(view_clause(certificate.conclusion), interp)
{
    let mut work: usize = 0;
    check_superposition_and_replay_with_work::<D>(certificate, &mut work, work_limit)
}

/// An executable DAG-step boundary: bind the certificate to the actual two
/// parent nodes and conclusion, then consume the proved replay postcondition.
fn check_dag_superposition_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Superposition || node.parents.len() != 2 {
        return false;
    }
    let Some(step) = &node.step else { return false; };
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() {
        return false;
    }
    // Bound recursive comparisons before traversing untrusted clause syntax.
    if !charge_certificate_structure(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    {
        return false;
    }
    let Some(source_matches) = same_clause_exact_with_work(
        &step.source, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !source_matches { return false; }
    let Some(target_matches) = same_clause_exact_with_work(
        &step.target, &nodes[node.parents[1]].clause, work, work_limit,
    ) else { return false; };
    if !target_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep all DAG structure and parent-comparison charges in local replay.
    if !conclusion_matches
        || !check_superposition_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.source).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.target).literals
            =~= view_clause(nodes@[node.parents@[1] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.source), interp));
                assert(clause_valid(view_clause(step.target), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_superposition_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_superposition_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_first_order_resolution_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::FirstOrderResolution || node.parents.len() != 2 {
        return false;
    }
    let Some(step) = &node.res_step else { return false; };
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() {
        return false;
    }
    if !charge_first_order_resolution_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    {
        return false;
    }
    let Some(left_matches) = same_clause_exact_with_work(
        &step.left, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !left_matches { return false; }
    let Some(right_matches) = same_clause_exact_with_work(
        &step.right, &nodes[node.parents[1]].clause, work, work_limit,
    ) else { return false; };
    if !right_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep DAG node and cited-parent charges in first-order resolution replay.
    if !conclusion_matches
        || !check_first_order_resolution_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.left).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.right).literals
            =~= view_clause(nodes@[node.parents@[1] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.left), interp));
                assert(clause_valid(view_clause(step.right), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_first_order_resolution_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_first_order_resolution_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_equality_resolution_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::EqualityResolution || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.eq_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_equality_resolution_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.clause, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep DAG node and cited-parent charges in equality-resolution replay.
    if !conclusion_matches
        || !check_equality_resolution_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.clause).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.clause), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_equality_resolution_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_equality_resolution_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_factoring_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Factoring || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.fact_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_clause_factoring_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.clause, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep DAG node and cited-parent charges in clause factoring replay.
    if !conclusion_matches
        || !check_clause_factoring_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.clause).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.clause), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_factoring_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_factoring_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_equality_factoring_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::EqualityFactoring || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.eq_fact_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_equality_factoring_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.clause, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep DAG node and cited-parent charges in equality factoring replay.
    if !conclusion_matches
        || !check_equality_factoring_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.clause).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.clause), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_equality_factoring_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_equality_factoring_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_subsumption_resolution_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::SubsumptionResolution || node.parents.len() != 2 {
        return false;
    }
    let Some(step) = &node.sub_step else { return false; };
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() {
        return false;
    }
    if !charge_subsumption_resolution_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    {
        return false;
    }
    let Some(target_matches) = same_clause_exact_with_work(
        &step.target, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !target_matches { return false; }
    let Some(active_matches) = same_clause_exact_with_work(
        &step.active, &nodes[node.parents[1]].clause, work, work_limit,
    ) else { return false; };
    if !active_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep cited-parent comparisons in subsumption-resolution replay's meter.
    if !conclusion_matches
        || !check_subsumption_resolution_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.target).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.active).literals
            =~= view_clause(nodes@[node.parents@[1] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.target), interp));
                assert(clause_valid(view_clause(step.active), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_subsumption_resolution_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_subsumption_resolution_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_weakening_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Weakening || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.weaken_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_weakening_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep parent and conclusion structure comparisons in the weakening meter.
    if !conclusion_matches
        || !check_weakening_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.parent).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.parent), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_weakening_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_weakening_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_demodulation_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Demodulation || node.parents.len() != 2 {
        return false;
    }
    let Some(step) = &node.demod_step else { return false; };
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() {
        return false;
    }
    if !charge_demodulation_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    {
        return false;
    }
    let Some(target_matches) = same_clause_exact_with_work(
        &step.target, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !target_matches { return false; }
    let Some(equality_matches) = same_clause_exact_with_work(
        &step.equality, &nodes[node.parents[1]].clause, work, work_limit,
    ) else { return false; };
    if !equality_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep parent and conclusion structure comparisons in the demodulation meter.
    if !conclusion_matches
        || !check_demodulation_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.target).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.equality).literals
            =~= view_clause(nodes@[node.parents@[1] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.target), interp));
                assert(clause_valid(view_clause(step.equality), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_demodulation_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_demodulation_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_instantiation_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Instantiation || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.inst_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_instantiation_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep parent and conclusion structure comparisons in instantiation's meter.
    if !conclusion_matches
        || !check_instantiation_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.parent).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.parent), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_instantiation_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_instantiation_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_condensation_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Condensation || node.parents.len() != 1 {
        return false;
    }
    let Some(step) = &node.cond_step else { return false; };
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_condensation_certificate(step, work, work_limit)
        || !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    let Some(parent_matches) = same_clause_exact_with_work(
        &step.parent, &nodes[node.parents[0]].clause, work, work_limit,
    ) else { return false; };
    if !parent_matches { return false; }
    let Some(conclusion_matches) = same_clause_exact_with_work(
        &step.conclusion, &node.clause, work, work_limit,
    ) else { return false; };
    // Keep parent and conclusion structure comparisons in condensation's meter.
    if !conclusion_matches
        || !check_condensation_and_replay_with_work::<D>(step, work, work_limit)
    {
        return false;
    }
    proof {
        assert(view_clause(step.parent).literals
            =~= view_clause(nodes@[node.parents@[0] as int].clause).literals);
        assert(view_clause(step.conclusion).literals =~= view_clause(node.clause).literals);
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(step.parent), interp));
                assert(clause_valid(view_clause(step.conclusion), interp));
            }
        }
    }
    true
}

fn check_dag_condensation_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_condensation_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_reflexivity_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Reflexivity || node.parents.len() > 1 {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit) {
        return false;
    }
    if node.parents.len() == 1 {
        if node.parents[0] >= nodes.len()
            || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        {
            return false;
        }
    }
    // Continue per-node work through reflexivity's equality comparison.
    if !check_reflexivity_and_replay_with_work::<D>(&node.clause, work, work_limit) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_reflexivity_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_reflexivity_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_transitivity_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Transitivity || node.parents.len() != 2 {
        return false;
    }
    if node.parents[0] >= nodes.len() || node.parents[1] >= nodes.len() {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[1]].clause, work, work_limit)
    {
        return false;
    }
    // Keep parent structure and all transitivity comparisons on the node meter.
    if !check_transitivity_and_replay_with_work::<D>(
        &nodes[node.parents[0]].clause,
        &nodes[node.parents[1]].clause,
        &node.clause,
        work,
        work_limit,
    ) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(nodes@[node.parents@[0] as int].clause), interp));
                assert(clause_valid(view_clause(nodes@[node.parents@[1] as int].clause), interp));
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_transitivity_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_transitivity_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_symmetry_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Symmetry || node.parents.len() != 1 {
        return false;
    }
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    // Keep parent structure and all symmetry comparisons on the node meter.
    if !check_symmetry_and_replay_with_work::<D>(
        &nodes[node.parents[0]].clause,
        &node.clause,
        work,
        work_limit,
    ) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_symmetry_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_symmetry_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_excluded_middle_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::ExcludedMiddle || node.parents.len() > 1 {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit) {
        return false;
    }
    if node.parents.len() == 1 {
        if node.parents[0] >= nodes.len()
            || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        {
            return false;
        }
    }
    // Continue per-node charges through the polarity and atom checks.
    if !check_excluded_middle_and_replay_with_work::<D>(
        &node.clause,
        work,
        work_limit,
    ) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_excluded_middle_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_excluded_middle_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_congruence_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Congruence || node.parents.len() != 1 {
        return false;
    }
    if node.parents[0] >= nodes.len() {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit)
        || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
    {
        return false;
    }
    // Keep parent structure and recursive term comparisons on the node meter.
    if !check_congruence_and_replay_with_work::<D>(
        &nodes[node.parents[0]].clause,
        &node.clause,
        work,
        work_limit,
    ) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_congruence_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_congruence_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_tautology_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    if node.kind != ProofNodeKind::Tautology || node.parents.len() > 1 {
        return false;
    }
    if !charge_clause_structure(&node.clause, work, work_limit) {
        return false;
    }
    if node.parents.len() == 1 {
        if node.parents[0] >= nodes.len()
            || !charge_clause_structure(&nodes[node.parents[0]].clause, work, work_limit)
        {
            return false;
        }
    }
    // Keep the node counter through the bounded clause scan.
    if !check_tautology_and_replay_with_work::<D>(
        &node.clause,
        work,
        work_limit,
    ) {
        return false;
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp) {
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

fn check_dag_tautology_step<D>(node: &ProofNode, nodes: &Vec<ProofNode>,
    work_limit: usize) -> (accepted: bool)
    ensures accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let mut work: usize = 0;
    check_dag_tautology_step_with_work::<D>(node, nodes, &mut work, work_limit)
}

fn check_dag_literal_permutation_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let ProofNodeKind::LiteralPermutation(order, inverse) = &node.kind else {
        return false;
    };
    if node.parents.len() != 1 || node.parents[0] >= nodes.len() {
        return false;
    }
    let parent_index = node.parents[0];
    let permutation_result = same_clause_permutation_with_work(
        &nodes[parent_index].clause,
        &node.clause,
        order,
        inverse,
        work,
        work_limit,
    );
    if permutation_result != Some(true) {
        return false;
    }
    // Re-establish the inverse fact at this call boundary as a loop invariant;
    // the comparator has already checked it, and this scan keeps the local
    // semantic proof independent of quantified postcondition instantiation.
    let mut inverse_index: usize = 0;
    while inverse_index < inverse.len()
        invariant
            inverse_index <= inverse.len(),
            *work <= work_limit,
            forall|i: int| 0 <= i < inverse_index as int
                ==> #[trigger] literal_permutation_inverse_at(
                    order@, inverse@, i,
                ),
        decreases inverse.len() - inverse_index
    {
        if !consume_work(work, work_limit) {
            return false;
        }
        let reordered_index = inverse[inverse_index];
        if reordered_index >= order.len() || order[reordered_index] != inverse_index {
            return false;
        }
        assert(literal_permutation_inverse_at(
            order@,
            inverse@,
            inverse_index as int,
        ));
        inverse_index += 1;
    }
    assert(inverse_index == inverse.len());
    proof {
        assert(inverse_index as int == inverse@.len());
        assert forall|i: int| 0 <= i < inverse@.len()
            implies #[trigger] literal_permutation_inverse_at(
                order@, inverse@, i,
            ) by {
            assert(i < inverse_index as int);
        }
    }
    proof {
        assert(permutation_result == Some(true));
        assert forall|i: int| 0 <= i < order@.len()
            implies #[trigger] literal_permutation_forward_at(
                view_clause(nodes@[parent_index as int].clause),
                view_clause(node.clause),
                order@,
                i,
            ) by {
            assert(literal_permutation_forward_at(
                view_clause(nodes@[parent_index as int].clause),
                view_clause(node.clause),
                order@,
                i,
            ));
        }
    }
    proof {
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp)
            {
                assert(node.parents@.len() == 1);
                assert(clause_valid(
                    view_clause(nodes@[parent_index as int].clause), interp,
                ));
                accepted_exec_clause_permutation_preserves_validity(
                    nodes@[parent_index as int].clause,
                    node.clause,
                    order@,
                    inverse@,
                    interp,
                );
                assert(clause_valid(view_clause(node.clause), interp));
            }
        }
    }
    true
}

fn check_dag_alpha_permutation_step_with_work<D>(
    node: &ProofNode,
    nodes: &Vec<ProofNode>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            ==> local_node_entails_from_parents(*node, nodes@, interp),
{
    let ProofNodeKind::AlphaPermutation(swaps, order, inverse) = &node.kind else {
        return false;
    };
    if node.parents.len() != 1 || node.parents[0] >= nodes.len() {
        return false;
    }
    let parent_index = node.parents[0];
    let alpha_result = same_clause_alpha_permutation_with_work(
        &nodes[parent_index].clause,
        &node.clause,
        swaps,
        order,
        inverse,
        work,
        work_limit,
    );
    if alpha_result != Some(true) {
        return false;
    }
    let mut inverse_index: usize = 0;
    while inverse_index < inverse.len()
        invariant
            inverse_index <= inverse.len(),
            *work <= work_limit,
            forall|i: int| 0 <= i < inverse_index as int
                ==> #[trigger] literal_permutation_inverse_at(order@, inverse@, i),
        decreases inverse.len() - inverse_index
    {
        if !consume_work(work, work_limit) {
            return false;
        }
        let reordered_index = inverse[inverse_index];
        if reordered_index >= order.len() || order[reordered_index] != inverse_index {
            return false;
        }
        assert(literal_permutation_inverse_at(
            order@,
            inverse@,
            inverse_index as int,
        ));
        inverse_index += 1;
    }
    assert(inverse_index == inverse.len());
    proof {
        assert(alpha_result == Some(true));
        assert forall|i: int| 0 <= i < inverse@.len()
            implies #[trigger] literal_permutation_inverse_at(order@, inverse@, i) by {
            assert(i < inverse_index as int);
        }
        assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
            implies local_node_entails_from_parents(*node, nodes@, interp) by {
            if forall|j: int| 0 <= j < node.parents@.len()
                ==> clause_valid(view_clause(nodes@[node.parents@[j] as int].clause), interp)
            {
                assert(node.parents@.len() == 1);
                assert(clause_valid(
                    view_clause(nodes@[parent_index as int].clause), interp,
                ));
                alpha_swap_and_literal_permutation_preserve_clause_validity(
                    view_clause(nodes@[parent_index as int].clause),
                    view_clause(node.clause),
                    swaps@,
                    order@,
                    inverse@,
                    interp,
                );
                assert(clause_valid(view_clause(node.clause), interp));
            }
        };
    }
    true
}

proof fn replayed_conclusion_has_source_target_context_split(
    certificate: SuperpositionCertificate,
    work_limit: nat,
)
    requires
        certificate.source_equality_index < certificate.source.literals.len(),
        certificate.target_literal_index < certificate.target.literals.len(),
        view_clause(certificate.conclusion).literals
            == expected_superposition_conclusion(certificate, work_limit),
    ensures exists|source_context: Clause, target_context: Clause|
        #![trigger source_context.literals, target_context.literals]
        source_context.literals.len() + target_context.literals.len() + 1
            == view_clause(certificate.conclusion).literals.len()
{
    let source_instance = substitute_clause(
        substitute_clause(view_clause(certificate.source),
            view_subst(certificate.source_freshening@)),
        view_subst(certificate.unifier@));
    let target_instance = substitute_clause(
        substitute_clause(view_clause(certificate.target),
            view_subst(certificate.target_freshening@)),
        view_subst(certificate.unifier@));
    let source_context = Clause { literals:
        source_instance.literals.subrange(0, certificate.source_equality_index as int)
            + source_instance.literals.subrange(
                certificate.source_equality_index as int + 1,
                source_instance.literals.len() as int) };
    let target_context = Clause { literals:
        target_instance.literals.subrange(0, certificate.target_literal_index as int)
            + target_instance.literals.subrange(
                certificate.target_literal_index as int + 1,
                target_instance.literals.len() as int) };
    let rewritten = match replace_literal_at_position(
        target_instance.literals[certificate.target_literal_index as int],
        certificate.target_argument_slot as nat,
        view_position(certificate.fresh_target_path@),
        selected_rewrite_rhs(certificate),
    ) {
        Some(literal) => literal,
        None => target_instance.literals[certificate.target_literal_index as int],
    };
    assert(view_clause(certificate.conclusion).literals.len()
        == source_context.literals.len() + target_context.literals.len() + 1);
}

fn check_indexed_input_with_work(
    node: &ProofNode,
    inputs: &Vec<ExecClause>,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        accepted ==> node.kind is IndexedInput && node.parents@.len() == 0
            && input_leaf_is_validated(*node, inputs@),
{
    let ProofNodeKind::IndexedInput(index) = &node.kind else {
        return false;
    };
    if node.parents.len() != 0 || !consume_work(work, work_limit) || *index >= inputs.len() {
        return false;
    }
    // Neither normalization nor fallback to another position is permitted.
    if !same_clause_exact_checked_with_work(&node.clause, &inputs[*index], work, work_limit) {
        return false;
    }
    true
}

// Preflight only needs a decision. Keep the quantified replay facts out of
// its large structural loop; topological validation uses the full contracts.
fn permutation_preflight_with_work(
    node: &ProofNode,
    parent: &ExecClause,
    work: &mut usize,
    work_limit: usize,
) -> (accepted: bool)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
{
    match &node.kind {
        ProofNodeKind::LiteralPermutation(order, inverse) =>
            same_clause_permutation_with_work(
                parent, &node.clause, order, inverse, work, work_limit,
            ) == Some(true),
        ProofNodeKind::AlphaPermutation(swaps, order, inverse) =>
            same_clause_alpha_permutation_with_work(
                parent, &node.clause, swaps, order, inverse, work, work_limit,
            ) == Some(true),
        _ => false,
    }
}

fn check_dag_structure_with_work(
    dag: &ProofDag,
    node_limit: usize,
    literal_limit: usize,
    work: &mut usize,
    work_limit: usize,
)
    -> (verdict: DagVerdict)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        verdict == DagVerdict::Unknown || verdict == DagVerdict::Rejected,
        (dag.nodes.len() == 0 || dag.nodes.len() > node_limit
            || dag.input_clauses.len() > node_limit || dag.root >= dag.nodes.len())
            ==> verdict == DagVerdict::Rejected,
        (verdict == DagVerdict::Unknown || verdict == DagVerdict::Rejected)
        && (dag.nodes.len() == 0 || dag.nodes.len() > node_limit
            || dag.input_clauses.len() > node_limit || dag.root >= dag.nodes.len())
            ==> verdict == DagVerdict::Rejected
        && verdict == DagVerdict::Unknown ==> dag.nodes.len() > 0
            && dag.nodes.len() <= node_limit
            && dag.input_clauses.len() <= node_limit
            && dag.root < dag.nodes.len()
        && verdict == DagVerdict::Unknown ==> forall|i: int| 0 <= i < dag.nodes.len()
            ==> is_input_node(dag.nodes[i].kind) && dag.nodes[i].parents@.len() == 0
                || dag.nodes[i].kind == ProofNodeKind::Superposition
                    && dag.nodes[i].parents@.len() == 2 && dag.nodes[i].step.is_some()
                || dag.nodes[i].kind is Resolution && dag.nodes[i].parents@.len() == 2
                || dag.nodes[i].kind is ExactResolution && dag.nodes[i].parents@.len() == 2
                || dag.nodes[i].kind == ProofNodeKind::FirstOrderResolution
                    && dag.nodes[i].parents@.len() == 2 && dag.nodes[i].res_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::EqualityResolution
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].eq_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Factoring
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].fact_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::EqualityFactoring
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].eq_fact_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::SubsumptionResolution
                    && dag.nodes[i].parents@.len() == 2 && dag.nodes[i].sub_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Weakening
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].weaken_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Demodulation
                    && dag.nodes[i].parents@.len() == 2 && dag.nodes[i].demod_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Instantiation
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].inst_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Condensation
                    && dag.nodes[i].parents@.len() == 1 && dag.nodes[i].cond_step.is_some()
                || dag.nodes[i].kind == ProofNodeKind::Reflexivity
                    && dag.nodes[i].parents@.len() <= 1
                || dag.nodes[i].kind == ProofNodeKind::Transitivity
                    && dag.nodes[i].parents@.len() == 2
                || dag.nodes[i].kind == ProofNodeKind::Symmetry
                    && dag.nodes[i].parents@.len() == 1
                || dag.nodes[i].kind == ProofNodeKind::ExcludedMiddle
                    && dag.nodes[i].parents@.len() <= 1
                || dag.nodes[i].kind == ProofNodeKind::Congruence
                    && dag.nodes[i].parents@.len() == 1
                || dag.nodes[i].kind == ProofNodeKind::Tautology
                    && dag.nodes[i].parents@.len() <= 1
                || dag.nodes[i].kind is LiteralPermutation
                    && dag.nodes[i].parents@.len() == 1
                || dag.nodes[i].kind is AlphaPermutation
                    && dag.nodes[i].parents@.len() == 1
        && verdict == DagVerdict::Unknown ==> forall|i: int, j: int|
            0 <= i < j < dag.nodes.len() ==> dag.nodes[i].id != dag.nodes[j].id
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Input
            ==> exists|input_index: int| 0 <= input_index < dag.input_clauses.len()
                && clause_equal(view_clause(dag.nodes[i].clause),
                    view_clause(dag.input_clauses[input_index]))
        && verdict == DagVerdict::Unknown ==> dag.nodes@[dag.root as int]
            .clause.literals.len() == 0
        && verdict == DagVerdict::Unknown ==> forall|i: int, j: int|
            0 <= i < dag.nodes.len() && 0 <= j < dag.nodes[i].parents@.len()
            ==> dag.nodes[i].parents@[j] < i as usize
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Superposition
            ==> match dag.nodes[i].step {
                Some(step) => clause_equal(view_clause(step.source),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.target),
                        view_clause(dag.nodes[dag.nodes[i].parents@[1] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::FirstOrderResolution
            ==> match dag.nodes[i].res_step {
                Some(step) => clause_equal(view_clause(step.left),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.right),
                        view_clause(dag.nodes[dag.nodes[i].parents@[1] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::EqualityResolution
            ==> match dag.nodes[i].eq_step {
                Some(step) => clause_equal(view_clause(step.clause),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Factoring
            ==> match dag.nodes[i].fact_step {
                Some(step) => clause_equal(view_clause(step.clause),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::EqualityFactoring
            ==> match dag.nodes[i].eq_fact_step {
                Some(step) => clause_equal(view_clause(step.clause),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::SubsumptionResolution
            ==> match dag.nodes[i].sub_step {
                Some(step) => clause_equal(view_clause(step.target),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.active),
                        view_clause(dag.nodes[dag.nodes[i].parents@[1] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Weakening
            ==> match dag.nodes[i].weaken_step {
                Some(step) => clause_equal(view_clause(step.parent),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Demodulation
            ==> match dag.nodes[i].demod_step {
                Some(step) => clause_equal(view_clause(step.target),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.equality),
                        view_clause(dag.nodes[dag.nodes[i].parents@[1] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Instantiation
            ==> match dag.nodes[i].inst_step {
                Some(step) => clause_equal(view_clause(step.parent),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
        && verdict == DagVerdict::Unknown ==> forall|i: int|
            0 <= i < dag.nodes.len() && dag.nodes[i].kind == ProofNodeKind::Condensation
            ==> match dag.nodes[i].cond_step {
                Some(step) => clause_equal(view_clause(step.parent),
                        view_clause(dag.nodes[dag.nodes[i].parents@[0] as int].clause))
                    && clause_equal(view_clause(step.conclusion), view_clause(dag.nodes[i].clause)),
                None => false,
            }
{
    hide(valid_clause_symmetry);
    // This bounded pass checks global shape and budgets only. Local inference
    // replay belongs to validate_dag_node under the shared cumulative meter.
    // Symmetry's checked result/work bound suffice here; its clause relation
    // need not expand into every unrelated node branch of this proof.
    if dag.nodes.len() > node_limit || dag.input_clauses.len() > node_limit {
        return DagVerdict::Rejected;
    }
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() { return DagVerdict::Rejected; }
    if node_limit == 0 { return DagVerdict::Rejected; }
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() { return DagVerdict::Rejected; }
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() { return DagVerdict::Rejected; }
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() {
        return DagVerdict::Rejected;
    }
    let mut total_literals: usize = 0;
    let mut total_parents: usize = 0;
    let mut i: usize = 0;
    while i < dag.nodes.len()
        invariant
            i <= dag.nodes.len(),
            dag.nodes.len() <= node_limit,
            total_literals <= literal_limit,
            total_parents <= node_limit,
            *work <= work_limit,
            decreases dag.nodes.len() - i
    {
        let node = &dag.nodes[i];
        if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
        if node.kind == ProofNodeKind::Superposition && node.parents.len() != 2 {
            return DagVerdict::Rejected;
        }
        let mut prior: usize = 0;
        while prior < i
            invariant
                prior <= i,
                i <= dag.nodes.len(),
                *work <= work_limit,
                total_parents <= node_limit,
                total_literals <= literal_limit,
                forall|j: int| 0 <= j < prior as int
                    ==> dag.nodes[j].id != node.id,
            decreases i - prior
        {
            if !consume_work(work, work_limit) {
                return DagVerdict::Rejected;
            }
            if dag.nodes[prior].id == node.id {
                return DagVerdict::Rejected;
            }
            prior += 1;
        }
        assert forall|j: int| 0 <= j < i as int
            implies dag.nodes[j].id != node.id by {
            assert(j < prior as int);
        }
        if node.kind == ProofNodeKind::Input && node.parents.len() != 0
            || node.kind == ProofNodeKind::Superposition && node.step.is_none()
            || node.kind == ProofNodeKind::Unsupported
            || node.clause.literals.len() > literal_limit - total_literals
        {
            return DagVerdict::Rejected;
        }
        if node.kind == ProofNodeKind::Superposition {
            let Some(step) = &node.step else { return DagVerdict::Rejected; };
            if !charge_certificate_structure(step, work, work_limit) {
                return DagVerdict::Rejected;
            }
            let mut step_parents: usize = 0;
            while step_parents < node.parents.len()
                invariant
                    step_parents <= node.parents.len(),
                    total_parents <= node_limit,
                    *work <= work_limit,
                decreases node.parents.len() - step_parents
            {
                if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
                if step_parents >= 2 || step_parents >= node_limit - total_parents {
                    return DagVerdict::Rejected;
                }
                total_parents += 1;
                step_parents += 1;
            }
            if step_parents != 2 { return DagVerdict::Rejected; }
        }
            total_literals += node.clause.literals.len();
        if node.kind != ProofNodeKind::Superposition {
            if node.parents.len() > node_limit - total_parents {
                return DagVerdict::Rejected;
            }
            total_parents += node.parents.len();
        }
        if !charge_clause_structure(&node.clause, work, work_limit) {
            return DagVerdict::Rejected;
        }
        let mut parent_index: usize = 0;
        while parent_index < node.parents.len()
            invariant
                parent_index <= node.parents.len(),
                total_parents <= node_limit,
                *work <= work_limit,
                forall|j: int| 0 <= j < parent_index as int
                    ==> node.parents@[j] < dag.nodes.len() && node.parents@[j] < i,
            decreases node.parents.len() - parent_index
        {
            if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
            if node.parents[parent_index] >= dag.nodes.len()
                || node.parents[parent_index] >= i
            {
                return DagVerdict::Rejected;
            }
            parent_index += 1;
        }
        assert forall|j: int| 0 <= j < node.parents@.len()
            implies node.parents@[j] < dag.nodes.len() by {
            assert(j < parent_index as int);
        }
        if node.kind == ProofNodeKind::Superposition {
            let Some(step) = &node.step else { return DagVerdict::Rejected; };
            if node.parents.len() != 2 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            assert(node.parents[1] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.source, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.target, &dag.nodes[node.parents[1]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::FirstOrderResolution {
            let Some(step) = &node.res_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 2 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            assert(node.parents[1] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.left, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.right, &dag.nodes[node.parents[1]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::EqualityResolution {
            let Some(step) = &node.eq_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.clause, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Factoring {
            let Some(step) = &node.fact_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.clause, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::EqualityFactoring {
            let Some(step) = &node.eq_fact_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.clause, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::SubsumptionResolution {
            let Some(step) = &node.sub_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 2 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            assert(node.parents[1] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.target, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.active, &dag.nodes[node.parents[1]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Weakening {
            let Some(step) = &node.weaken_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.parent, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Demodulation {
            let Some(step) = &node.demod_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 2 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            assert(node.parents[1] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.target, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.equality, &dag.nodes[node.parents[1]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Instantiation {
            let Some(step) = &node.inst_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.parent, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Condensation {
            let Some(step) = &node.cond_step else { return DagVerdict::Rejected; };
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            if !same_clause_exact_checked_with_work(
                    &step.parent, &dag.nodes[node.parents[0]].clause, work, work_limit,
                )
                || !same_clause_exact_checked_with_work(
                    &step.conclusion, &node.clause, work, work_limit,
                )
            {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Reflexivity {
            if node.parents.len() > 1 { return DagVerdict::Rejected; }
            if node.parents.len() == 1 {
                assert(node.parents[0] < dag.nodes.len());
            }
            if node.clause.literals.len() != 1 || !node.clause.literals[0].positive {
                return DagVerdict::Rejected;
            }
            let ExecAtom::Eq(s, t) = &node.clause.literals[0].atom else {
                return DagVerdict::Rejected;
            };
            let Some(reflexive) = same_term_with_work(s, t, work, work_limit) else {
                return DagVerdict::Rejected;
            };
            if !reflexive {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Transitivity {
            if node.parents.len() != 2 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            assert(node.parents[1] < dag.nodes.len());
            let p1 = &dag.nodes[node.parents[0]].clause;
            let p2 = &dag.nodes[node.parents[1]].clause;
            let mut valid = false;
            if p2.literals.len() == 1 {
                valid = check_clause_transitivity_exec_with_work(
                    p1, p2, &node.clause, work, work_limit,
                ).is_some();
            }
            if !valid && p1.literals.len() == 1 {
                valid = check_clause_transitivity_exec_with_work(
                    p2, p1, &node.clause, work, work_limit,
                ).is_some();
            }
            if !valid {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Symmetry {
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            let p = &dag.nodes[node.parents[0]].clause;
            if check_clause_symmetry_exec_with_work(
                p, &node.clause, work, work_limit,
            ).is_none() {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::ExcludedMiddle {
            if node.parents.len() > 1 { return DagVerdict::Rejected; }
            if node.parents.len() == 1 {
                assert(node.parents[0] < dag.nodes.len());
            }
            if node.clause.literals.len() != 2 {
                return DagVerdict::Rejected;
            }
            let l1 = &node.clause.literals[0];
            let l2 = &node.clause.literals[1];
            let Some(step_valid) = check_excluded_middle_step_exec_with_work(
                l1, l2, work, work_limit,
            ) else { return DagVerdict::Rejected; };
            if !step_valid {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Congruence {
            if node.parents.len() != 1 { return DagVerdict::Rejected; }
            assert(node.parents[0] < dag.nodes.len());
            let p = &dag.nodes[node.parents[0]].clause;
            if check_clause_congruence_exec_with_work(
                p, &node.clause, work, work_limit,
            ).is_none() {
                return DagVerdict::Rejected;
            }
        }
        if node.kind == ProofNodeKind::Tautology {
            if node.parents.len() > 1 { return DagVerdict::Rejected; }
            if node.parents.len() == 1 {
                assert(node.parents[0] < dag.nodes.len());
            }
            let Some(is_tautology) = check_clause_tautology_exec_with_work(
                &node.clause, work, work_limit,
            ) else { return DagVerdict::Rejected; };
            if !is_tautology {
                return DagVerdict::Rejected;
            }
        }
        if matches!(&node.kind, ProofNodeKind::LiteralPermutation(_, _)
            | ProofNodeKind::AlphaPermutation(_, _, _))
        {
            if node.parents.len() != 1 {
                return DagVerdict::Rejected;
            }
            assert(node.parents[0] < dag.nodes.len());
            if !permutation_preflight_with_work(
                node,
                &dag.nodes[node.parents[0]].clause,
                work,
                work_limit,
            ) {
                return DagVerdict::Rejected;
            }
        }
        i += 1;
    }
    let mut input_index: usize = 0;
    while input_index < dag.input_clauses.len()
        invariant
            input_index <= dag.input_clauses.len(),
            total_literals <= literal_limit,
            *work <= work_limit,
        decreases dag.input_clauses.len() - input_index
    {
        if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
        let input_clause = &dag.input_clauses[input_index];
        if input_clause.literals.len() > literal_limit - total_literals {
            return DagVerdict::Rejected;
        }
        total_literals += input_clause.literals.len();
        if !charge_clause_structure(input_clause, work, work_limit) {
            return DagVerdict::Rejected;
        }
        input_index += 1;
    }
    let mut node_index: usize = 0;
    while node_index < dag.nodes.len()
        invariant
            node_index <= dag.nodes.len(),
            dag.nodes.len() <= node_limit,
            input_index == dag.input_clauses.len(),
            *work <= work_limit,
        decreases dag.nodes.len() - node_index
    {
        if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
        let node = &dag.nodes[node_index];
        if let ProofNodeKind::IndexedInput(_) = &node.kind {
            if !check_indexed_input_with_work(node, &dag.input_clauses, work, work_limit) {
                return DagVerdict::Rejected;
            }
        } else if node.kind == ProofNodeKind::Input {
            let mut found: bool = false;
            let mut candidate: usize = 0;
            while candidate < dag.input_clauses.len()
                invariant
                    candidate <= dag.input_clauses.len(),
                    *work <= work_limit,
                decreases dag.input_clauses.len() - candidate
            {
                if !consume_work(work, work_limit) { return DagVerdict::Rejected; }
                // Exact clause comparison traverses both clauses. The
                // candidate is charged below; charge the node again for
                // each candidate rather than treating its one-time global
                // shape charge as payment for repeated comparisons.
                if !charge_clause_structure(&node.clause, work, work_limit) {
                    return DagVerdict::Rejected;
                }
                if !charge_clause_structure(&dag.input_clauses[candidate], work, work_limit) {
                    return DagVerdict::Rejected;
                }
                if same_clause_exact(&node.clause, &dag.input_clauses[candidate]) {
                    found = true;
                    break;
                }
                candidate += 1;
            }
    if !found { return DagVerdict::Rejected; }
        }
        node_index += 1;
    }
    let root = &dag.nodes[dag.root];
    if root.clause.literals.len() != 0 { return DagVerdict::Rejected; }
    DagVerdict::Unknown
}

fn check_dag_structure(dag: &ProofDag, node_limit: usize, literal_limit: usize)
    -> (verdict: DagVerdict)
    ensures verdict == DagVerdict::Unknown || verdict == DagVerdict::Rejected,
        (dag.nodes.len() == 0 || dag.nodes.len() > node_limit
            || dag.input_clauses.len() > node_limit || dag.root >= dag.nodes.len())
            ==> verdict == DagVerdict::Rejected,
        (verdict == DagVerdict::Unknown || verdict == DagVerdict::Rejected)
        && (dag.nodes.len() == 0 || dag.nodes.len() > node_limit
            || dag.input_clauses.len() > node_limit || dag.root >= dag.nodes.len())
            ==> verdict == DagVerdict::Rejected
{
    let mut work: usize = 0;
    check_dag_structure_with_work(dag, node_limit, literal_limit, &mut work, literal_limit)
}

/// Check one node with a postcondition that survives loop boundaries.
fn validate_dag_node_with_work<D>(
    dag: &ProofDag,
    index: usize,
    work: &mut usize,
    work_limit: usize,
) -> (ok: bool)
    requires index < dag.nodes.len(), *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        ok ==> validated_dag_node::<D>(*dag, index as int),
{
    let node = &dag.nodes[index];
    let mut parent: usize = 0;
    while parent < node.parents.len()
        invariant parent <= node.parents.len(),
            index < dag.nodes.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < parent as int ==> node.parents@[j] < index,
        decreases node.parents.len() - parent
    {
        if *work >= work_limit { return false; }
        *work += 1;
        if node.parents[parent] >= index { return false; }
        parent += 1;
    }
    assert(forall|j: int| 0 <= j < node.parents@.len() ==> node.parents@[j] < index);
    if let ProofNodeKind::LiteralPermutation(_, _) = &node.kind {
        if !charge_clause_structure(&node.clause, work, work_limit) {
            return false;
        }
        return check_dag_literal_permutation_step_with_work::<D>(
            node,
            &dag.nodes,
            work,
            work_limit,
        );
    }
    if let ProofNodeKind::AlphaPermutation(_, _, _) = &node.kind {
        if !charge_clause_structure(&node.clause, work, work_limit) {
            return false;
        }
        return check_dag_alpha_permutation_step_with_work::<D>(
            node,
            &dag.nodes,
            work,
            work_limit,
        );
    }
    match &node.kind {
        ProofNodeKind::IndexedInput(_) => {
            check_indexed_input_with_work(node, &dag.input_clauses, work, work_limit)
        },
        ProofNodeKind::Input => {
        if node.parents.len() != 0 { return false; }
        let mut k: usize = 0;
        while k < dag.input_clauses.len()
            invariant k <= dag.input_clauses.len(), *work <= work_limit,
                index < dag.nodes.len(), node == &dag.nodes@[index as int],
                node.kind == ProofNodeKind::Input, node.parents@.len() == 0,
            decreases dag.input_clauses.len() - k
        {
            if *work >= work_limit { return false; }
            *work += 1;
            // This leaf may be compared against many supplied inputs, so
            // include both sides of every exact comparison in this node's
            // shared meter. A single upfront charge for the node would let
            // repeated comparisons evade the per-node ceiling.
            if !charge_clause_structure(&node.clause, work, work_limit) {
                return false;
            }
            if !charge_clause_structure(&dag.input_clauses[k], work, work_limit) {
                return false;
            }
            if same_clause_exact(&node.clause, &dag.input_clauses[k]) {
                assert(input_leaf_is_validated(*node, dag.input_clauses@));
                return true;
            }
            k += 1;
        }
        false
        },
        ProofNodeKind::Superposition => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_superposition_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Resolution(_, _) => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_resolution_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::ExactResolution(_, _) => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_exact_resolution_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::FirstOrderResolution => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_first_order_resolution_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::EqualityResolution => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_equality_resolution_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Factoring => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_factoring_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::EqualityFactoring => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_equality_factoring_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::SubsumptionResolution => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_subsumption_resolution_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Weakening => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_weakening_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Demodulation => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_demodulation_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Instantiation => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_instantiation_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Condensation => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_condensation_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Reflexivity => {
        if node.parents.len() > 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_reflexivity_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Transitivity => {
        if node.parents.len() != 2 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_transitivity_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Symmetry => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_symmetry_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::ExcludedMiddle => {
        if node.parents.len() > 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_excluded_middle_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Congruence => {
        if node.parents.len() != 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_congruence_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::Tautology => {
        if node.parents.len() > 1 { return false; }
        if !charge_clause_structure(&node.clause, work, work_limit) { return false; }
        check_dag_tautology_step_with_work::<D>(node, &dag.nodes, work, work_limit)
        },
        ProofNodeKind::LiteralPermutation(_, _) => false,
        ProofNodeKind::AlphaPermutation(_, _, _) => false,
        ProofNodeKind::Unsupported => false,
    }
}

fn validate_dag_node<D>(dag: &ProofDag, index: usize, work_limit: usize) -> (ok: bool)
    requires index < dag.nodes.len(),
    ensures ok ==> validated_dag_node::<D>(*dag, index as int),
{
    let mut work: usize = 0;
    validate_dag_node_with_work::<D>(dag, index, &mut work, work_limit)
}

proof fn validated_dag_has_no_model<D>(dag: ProofDag)
    requires dag_proves_empty(dag),
        forall|i: int| 0 <= i < dag.nodes@.len() ==> validated_dag_node::<D>(dag, i),
    ensures dag_inputs_unsatisfiable::<D>(dag),
{
    assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
        && (forall|i: int| 0 <= i < dag.input_clauses@.len()
            ==> clause_valid(view_clause(dag.input_clauses@[i]), interp))
        implies false by {
        assert forall|i: int| 0 <= i < dag.nodes@.len()
            implies (is_input_node(dag.nodes@[i].kind)
                    && input_leaf_is_validated(dag.nodes@[i], dag.input_clauses@)
                || supported_inference(dag.nodes@[i].kind)
                    && local_node_entails_from_parents(dag.nodes@[i], dag.nodes@, interp)) by {
            assert(validated_dag_node::<D>(dag, i));
        }
        assert forall|i: int, j: int| 0 <= i < dag.nodes@.len()
            && 0 <= j < dag.nodes@[i].parents@.len()
            implies dag.nodes@[i].parents@[j] < i as usize by {
            assert(validated_dag_node::<D>(dag, i));
        }
        proof_dag_nodes_follow_from_local_rule_soundness(
            dag.nodes@, dag.input_clauses@, interp, dag.nodes@.len(),
        );
        let element = choose|element: D| interp.domain.contains(element);
        let valuation = Valuation { values: IMap::total(|v: u64| element) };
        assert(valuation.values.is_full());
        assert forall|v: u64| interp.domain.contains(valuation.values[v]) by {
            assert(valuation.values[v] == element);
        }
        assert(valuation_well_formed(interp, valuation));
        assert(clause_valid(view_clause(dag.nodes@[dag.root as int].clause), interp));
        assert(clause_holds(view_clause(dag.nodes@[dag.root as int].clause), interp, valuation));
    }
}

/// Certification is relative to the supplied finite input clause set. No
/// interpretation or semantic validity decision is an executable argument.
fn certify_dag_with_work<D>(
    dag: &ProofDag,
    node_limit: usize,
    work: &mut usize,
    work_limit: usize,
) -> (verdict: DagVerdict)
    requires *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
        verdict == DagVerdict::Certified ==> dag_inputs_unsatisfiable::<D>(*dag),
        verdict == DagVerdict::Certified ==> (forall|i: int| 0 <= i < dag.nodes@.len()
            && dag.nodes@[i].kind is IndexedInput
            ==> input_leaf_is_validated(dag.nodes@[i], dag.input_clauses@)),
{
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() { return DagVerdict::Rejected; }
    if dag.nodes.len() > node_limit || dag.input_clauses.len() > node_limit {
        return DagVerdict::Rejected;
    }
    // One caller-owned meter spans structural preflight, root closure, and
    // every topological node validation. A phase cannot replenish work used by
    // an earlier phase or by a preceding node.
    if !consume_work(work, work_limit) { return DagVerdict::Unknown; }
    match check_dag_structure_with_work(dag, node_limit, work_limit, work, work_limit) {
        DagVerdict::Rejected => return DagVerdict::Rejected,
        DagVerdict::Unknown | DagVerdict::Inconclusive | DagVerdict::Certified => {},
    }
    if dag.nodes.len() == 0 || dag.root >= dag.nodes.len() { return DagVerdict::Rejected; }
    if !consume_work(work, work_limit) { return DagVerdict::Unknown; }
    if dag.nodes[dag.root].clause.literals.len() != 0 { return DagVerdict::Rejected; }
    match check_root_ancestor_closure_with_work(dag, work, work_limit) {
        Some(true) => {},
        Some(false) => return DagVerdict::Rejected,
        None => return DagVerdict::Unknown,
    }
    let mut i: usize = 0;
    while i < dag.nodes.len()
        invariant i <= dag.nodes.len(), dag_proves_empty(*dag),
            *work <= work_limit,
            forall|j: int| 0 <= j < i as int ==> validated_dag_node::<D>(*dag, j),
        decreases dag.nodes.len() - i
    {
        if !consume_work(work, work_limit) { return DagVerdict::Unknown; }
        if !validate_dag_node_with_work::<D>(dag, i, work, work_limit) {
            return DagVerdict::Unknown;
        }
        i += 1;
    }
    proof { validated_dag_has_no_model::<D>(*dag); }
    assert forall|i: int| 0 <= i < dag.nodes@.len()
        && dag.nodes@[i].kind is IndexedInput
        implies input_leaf_is_validated(dag.nodes@[i], dag.input_clauses@) by {
        assert(validated_dag_node::<D>(*dag, i));
    }
    DagVerdict::Certified
}

fn certify_dag<D>(dag: &ProofDag, node_limit: usize, work_limit: usize) -> (verdict: DagVerdict)
    ensures verdict == DagVerdict::Certified ==> dag_inputs_unsatisfiable::<D>(*dag),
        verdict == DagVerdict::Certified ==> (forall|i: int| 0 <= i < dag.nodes@.len()
            && dag.nodes@[i].kind is IndexedInput
            ==> input_leaf_is_validated(dag.nodes@[i], dag.input_clauses@)),
{
    let mut work: usize = 0;
    certify_dag_with_work::<D>(dag, node_limit, &mut work, work_limit)
}

/// Require the proof to contain exactly the root's backward dependency closure.
/// A false result is a malformed/disconnected graph; None means the explicit
/// traversal budget was exhausted. Parent order was checked by the structural
/// preflight, so a reverse topological walk visits every newly discovered parent
/// only after its children have been processed.
fn check_root_ancestor_closure_with_work(
    dag: &ProofDag,
    work: &mut usize,
    work_limit: usize,
) -> (closed: Option<bool>)
    requires dag.nodes.len() > 0, dag.root < dag.nodes.len(), *old(work) <= work_limit,
    ensures *final(work) <= work_limit,
{
    let mut reachable: Vec<bool> = Vec::new();
    let mut initialized: usize = 0;
    while initialized < dag.nodes.len()
        invariant initialized <= dag.nodes.len(),
            reachable@.len() == initialized as int,
            *work <= work_limit,
        decreases dag.nodes.len() - initialized
    {
        if !consume_work(work, work_limit) { return None; }
        reachable.push(false);
        initialized += 1;
    }
    reachable[dag.root] = true;

    let mut cursor: usize = dag.root + 1;
    while cursor > 0
        invariant cursor <= dag.root + 1,
            dag.root < dag.nodes.len(),
            reachable@.len() == dag.nodes.len(),
            *work <= work_limit,
        decreases cursor
    {
        cursor -= 1;
        if !consume_work(work, work_limit) { return None; }
        if reachable[cursor] {
            let node = &dag.nodes[cursor];
            let mut parent_index: usize = 0;
            while parent_index < node.parents.len()
                invariant parent_index <= node.parents.len(),
                    cursor < dag.nodes.len(),
                    reachable@.len() == dag.nodes.len(),
                    *work <= work_limit,
                decreases node.parents.len() - parent_index
            {
                if !consume_work(work, work_limit) { return None; }
                let parent = node.parents[parent_index];
                if parent >= cursor { return Some(false); }
                reachable[parent] = true;
                parent_index += 1;
            }
        }
    }

    let mut i: usize = 0;
    while i < dag.nodes.len()
        invariant i <= dag.nodes.len(),
            reachable@.len() == dag.nodes.len(),
            *work <= work_limit,
            forall|j: int| 0 <= j < i as int ==> reachable@[j],
        decreases dag.nodes.len() - i
    {
        if !consume_work(work, work_limit) { return None; }
        if !reachable[i] { return Some(false); }
        i += 1;
    }
    Some(true)
}

fn check_root_ancestor_closure(dag: &ProofDag, work_limit: usize) -> (closed: Option<bool>)
    requires dag.nodes.len() > 0, dag.root < dag.nodes.len(),
{
    let mut work: usize = 0;
    check_root_ancestor_closure_with_work(dag, &mut work, work_limit)
}

fn executable_dag_certification_examples<D>() -> bool {
    let mut dag = ProofDag {
        nodes: vec![ProofNode { id: 1, clause: ExecClause { literals: Vec::new() },
            kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None }],
        input_clauses: vec![ExecClause { literals: Vec::new() }],
        root: 0,
    };
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Certified {
        return false;
    }
    if check_root_ancestor_closure(&dag, 2) != None
        || check_root_ancestor_closure(&dag, 3) != Some(true) {
        return false;
    }
    // Use a nontrivial refutation: an unrelated input must not be accepted as
    // part of the certified proof graph even though the root still refutes the
    // actual input set.
    let positive = resolution_unit(17, true);
    let negative = resolution_unit(17, false);
    dag.nodes = vec![
        ProofNode { id: 10, clause: resolution_unit(17, true), kind: ProofNodeKind::Input,
            parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ProofNode { id: 11, clause: resolution_unit(17, false), kind: ProofNodeKind::Input,
            parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ProofNode { id: 12, clause: ExecClause { literals: Vec::new() },
            kind: ProofNodeKind::Resolution(0, 0), parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
    ];
    dag.input_clauses = vec![positive, negative];
    dag.root = 2;
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Certified { return false; }
    // Node IDs are producer-facing identities; duplicate IDs must fail closed
    // even when the vector-index parent graph itself is otherwise valid.
    dag.nodes[1].id = dag.nodes[0].id;
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Rejected { return false; }
    dag.nodes[1].id = 11;
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Certified { return false; }
    if certify_dag::<D>(&dag, 10, 2) == DagVerdict::Certified { return false; }
    dag.nodes.push(ProofNode { id: 2, clause: resolution_unit(17, true),
        kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None });
    dag.input_clauses.push(resolution_unit(17, true));
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Rejected { return false; }
    dag.nodes.pop();
    dag.input_clauses.pop();
    if certify_dag::<D>(&dag, 10, 1000) != DagVerdict::Certified { return false; }
    dag.nodes = vec![ProofNode { id: 1, clause: ExecClause { literals: Vec::new() },
        kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None }];
    dag.input_clauses = vec![ExecClause { literals: Vec::new() }];
    dag.root = 0;
    if check_root_ancestor_closure(&dag, 0) != None { return false; }
    if certify_dag::<D>(&dag, 0, 1000) == DagVerdict::Certified
        || certify_dag::<D>(&dag, 10, 0) == DagVerdict::Certified {
        return false;
    }
    dag.input_clauses = Vec::new();
    if certify_dag::<D>(&dag, 10, 1000) == DagVerdict::Certified {
        return false;
    }
    dag.input_clauses = vec![ExecClause { literals: Vec::new() }];
    dag.nodes[0].parents = vec![0usize];
    if certify_dag::<D>(&dag, 10, 1000) == DagVerdict::Certified {
        return false;
    }
    dag.nodes[0].parents = Vec::new();
    dag.nodes[0].kind = ProofNodeKind::Unsupported;
    if certify_dag::<D>(&dag, 10, 1000) == DagVerdict::Certified {
        return false;
    }
    dag.nodes[0].kind = ProofNodeKind::Input;
    dag.nodes[0].clause.literals = vec![ExecLiteral {
        positive: true, atom: ExecAtom::Pred0(1),
    }];
    if certify_dag::<D>(&dag, 10, 1000) == DagVerdict::Certified { return false; }
    dag.nodes[0].clause.literals = Vec::new();
    dag.root = 1;
    if certify_dag::<D>(&dag, 10, 1000) == DagVerdict::Certified {
        return false;
    }
    true
}

fn executable_dag_global_work_budget_example<D>() -> bool
{
    let positive = resolution_unit(17, true);
    let negative = resolution_unit(17, false);
    let empty = ExecClause { literals: Vec::new() };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: resolution_unit(17, true),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: resolution_unit(17, false),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: empty,
                kind: ProofNodeKind::Resolution(0, 0),
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: vec![positive, negative],
        root: 2,
    };
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000) {
        return false;
    }
    match check_dag_structure_with_work(
        &dag, 10, 100_000, &mut measured_work, 100_000,
    ) {
        DagVerdict::Rejected => return false,
        DagVerdict::Unknown | DagVerdict::Inconclusive | DagVerdict::Certified => {},
    }
    if !consume_work(&mut measured_work, 100_000)
        || dag.nodes[dag.root].clause.literals.len() != 0
    {
        return false;
    }
    match check_root_ancestor_closure_with_work(&dag, &mut measured_work, 100_000) {
        Some(true) => {},
        Some(false) | None => return false,
    }
    let mut index: usize = 0;
    while index < dag.nodes.len()
        invariant index <= dag.nodes.len(), measured_work <= 100_000,
        decreases dag.nodes.len() - index,
    {
        if !consume_work(&mut measured_work, 100_000)
            || !validate_dag_node_with_work::<D>(&dag, index, &mut measured_work, 100_000)
        {
            return false;
        }
        index += 1;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = certify_dag_with_work::<D>(&dag, 10, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = certify_dag_with_work::<D>(&dag, 10, &mut short_work, exact_limit - 1);
    exact == DagVerdict::Certified
        && exact_work == exact_limit
        && short != DagVerdict::Certified
        && short_work == exact_limit - 1
}

fn executable_input_leaf_comparison_budget_example<D>() -> bool {
    let accepted = resolution_unit(9, true);
    let empty = ExecClause { literals: Vec::new() };
    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: accepted, kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: empty, kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![
            resolution_unit(9, false),
            resolution_unit(10, true),
            resolution_unit(9, true),
            ExecClause { literals: Vec::new() },
        ],
        root: 1,
    };
    // Two failed comparisons and a matching third candidate charge one
    // candidate and both one-literal clauses: 3 * 5 = 15. Without the repeated
    // node charge, that scan would fit in 9.
    let node_cutoff = !validate_dag_node::<D>(&dag, 0, 14) && validate_dag_node::<D>(&dag, 0, 15);
    if !node_cutoff { return false; }
    check_dag_structure(&dag, 10, 1000) == DagVerdict::Unknown
}

fn executable_nullary_resolution_examples<D>() -> bool {
    let positive = ExecClause { literals: vec![ExecLiteral {
        positive: true, atom: ExecAtom::Pred0(9),
    }] };
    let negative = ExecClause { literals: vec![ExecLiteral {
        positive: false, atom: ExecAtom::Pred0(9),
    }] };
    let empty = ExecClause { literals: Vec::new() };
    if !check_nullary_resolution::<D>(&positive, &negative, 0, 0, &empty, 100) {
        return false;
    }
    let wrong_pivot = ExecClause { literals: vec![ExecLiteral {
        positive: false, atom: ExecAtom::Pred0(10),
    }] };
    if check_nullary_resolution::<D>(&positive, &wrong_pivot, 0, 0, &empty, 100) {
        return false;
    }
    let wrong_conclusion = ExecClause { literals: vec![ExecLiteral {
        positive: true, atom: ExecAtom::Pred0(9),
    }] };
    if check_nullary_resolution::<D>(&positive, &negative, 0, 0, &wrong_conclusion, 100) {
        return false;
    }
    let out_of_range = ExecClause { literals: Vec::new() };
    if check_nullary_resolution::<D>(&positive, &negative, 1, 0, &out_of_range, 100) {
        return false;
    }
    true
}

fn executable_first_order_resolution_examples<D>() -> bool {
    // left: p(X) | q(X)
    let left = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    // right: ~p(a) | r(b)
    let right = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(2))) },
    ] };
    // conclusion: q(a) | r(b)
    let conclusion = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(2))) },
    ] };
    let mut cert = FirstOrderResolutionCertificate {
        left: left,
        right: right,
        left_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(10) }],
        right_freshening: Vec::new(),
        unifier: vec![ExecBinding { variable: 10, replacement: ExecTerm::Const(1) }],
        left_pivot: 0,
        right_pivot: 0,
        conclusion: conclusion,
    };
    if !check_first_order_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Standardized first-order resolution also accepts an equality pivot in
    // the opposite orientation: f(X) = a resolves with a != f(a).
    let symmetric_cert = FirstOrderResolutionCertificate {
        left: ExecClause { literals: vec![
            ExecLiteral {
                positive: true,
                atom: ExecAtom::Eq(
                    ExecTerm::App1(1, Box::new(ExecTerm::Var(7))),
                    ExecTerm::Const(1),
                ),
            },
            ExecLiteral {
                positive: true,
                atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))),
            },
        ] },
        right: ExecClause { literals: vec![ExecLiteral {
            positive: false,
            atom: ExecAtom::Eq(
                ExecTerm::Const(1),
                ExecTerm::App1(1, Box::new(ExecTerm::Const(1))),
            ),
        }] },
        left_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(10) }],
        right_freshening: Vec::new(),
        unifier: vec![ExecBinding { variable: 10, replacement: ExecTerm::Const(1) }],
        left_pivot: 0,
        right_pivot: 0,
        conclusion: ExecClause { literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))),
        }] },
    };
    if !check_first_order_resolution_and_replay::<D>(&symmetric_cert, 1000) {
        return false;
    }
    let mut forged_symmetric = symmetric_cert;
    forged_symmetric.right.literals[0].atom = ExecAtom::Eq(
        ExecTerm::Const(2),
        ExecTerm::App1(1, Box::new(ExecTerm::Const(1))),
    );
    if check_first_order_resolution_and_replay::<D>(&forged_symmetric, 1000) {
        return false;
    }

    // Forged conclusion (wrong constant 99) fails closed.
    cert.conclusion = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(99))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(2))) },
    ] };
    if check_first_order_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Atom predicate mismatch fails closed.
    cert.conclusion = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(2))) },
    ] };
    cert.right.literals[0].atom = ExecAtom::Pred1(99, Box::new(ExecTerm::Const(1)));
    if check_first_order_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Wrong polarity (right pivot positive) fails closed.
    cert.right.literals[0].atom = ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1)));
    cert.right.literals[0].positive = true;
    if check_first_order_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    true
}

fn resolution_unit(predicate: u64, positive: bool) -> ExecClause {
    ExecClause { literals: vec![ExecLiteral { positive, atom: ExecAtom::Pred0(predicate) }] }
}

fn resolution_pair(p: u64, positive: bool, q: u64) -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive, atom: ExecAtom::Pred0(p) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(q) },
    ] }
}

fn executable_resolution_chain_examples<D>() -> bool {
    // p | q, ~p, ~q -> q -> empty. The first pivot is not a unit parent.
    let mut dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: resolution_pair(9, true, 10),
                kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: resolution_unit(9, false),
                kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: resolution_unit(10, false),
                kind: ProofNodeKind::Input, parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: resolution_unit(10, true),
                kind: ProofNodeKind::Resolution(0, 0), parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: ExecClause { literals: Vec::new() },
                kind: ProofNodeKind::Resolution(0, 0), parents: vec![3usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![resolution_pair(9, true, 10), resolution_unit(9, false),
            resolution_unit(10, false)], root: 4,
    };
    if certify_dag::<D>(&dag, 10, 10000) != DagVerdict::Certified { return false; }
    // Omitting the surviving context must not certify, even with an empty root.
    dag.nodes[3].clause = ExecClause { literals: Vec::new() };
    if certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified { return false; }
    let left = resolution_pair(9, true, 9);
    let right = resolution_unit(9, false);
    let empty = ExecClause { literals: Vec::new() };
    if check_nullary_resolution::<D>(&left, &right, 0, 0, &empty, 1000) { return false; }
    check_nullary_resolution::<D>(&left, &right, 1, 0, &resolution_unit(9, true), 1000)
}

fn exact_symmetric_resolution_left() -> ExecClause {
    ExecClause {
        literals: vec![ExecLiteral {
            positive: true,
            atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)),
        }],
    }
}

fn exact_symmetric_resolution_right() -> ExecClause {
    ExecClause {
        literals: vec![ExecLiteral {
            positive: false,
            atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)),
        }],
    }
}

fn executable_resolution_dag_examples<D>() -> bool {
    let mut dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: resolution_unit(9, true), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: resolution_unit(9, false), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: ExecClause { literals: Vec::new() },
                kind: ProofNodeKind::Resolution(0, 0), parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![resolution_unit(9, true), resolution_unit(9, false)], root: 2,
    };
    if certify_dag::<D>(&dag, 10, 10000) != DagVerdict::Certified { return false; }
    dag.nodes[2].kind = ProofNodeKind::Resolution(1, 0);
    if certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified { return false; }
    dag.nodes[2].kind = ProofNodeKind::Resolution(0, 0);
    dag.nodes[1].clause = resolution_unit(10, false);
    dag.input_clauses[1] = resolution_unit(10, false);
    if certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified { return false; }
    dag.nodes[1].clause = resolution_unit(9, false);
    dag.input_clauses[1] = resolution_unit(9, false);
    dag.nodes[2].parents = vec![1usize, 0usize];
    if certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified { return false; }
    dag.nodes[2].parents = vec![0usize, 2usize];
    if certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified { return false; }
    dag.nodes[2].parents = vec![0usize, 1usize];
    if certify_dag::<D>(&dag, 10, 0) == DagVerdict::Certified { return false; }
    if certify_dag::<D>(&dag, 10, 10000) != DagVerdict::Certified { return false; }

    let left = exact_symmetric_resolution_left();
    let right = exact_symmetric_resolution_right();
    let empty = ExecClause { literals: Vec::new() };
    if !check_exact_resolution::<D>(&left, &right, 0, 0, &empty, 10000) { return false; }
    let wrong_right = ExecClause { literals: vec![ExecLiteral {
        positive: false,
        atom: ExecAtom::Eq(ExecTerm::Const(3), ExecTerm::Const(1)),
    }] };
    if check_exact_resolution::<D>(&left, &wrong_right, 0, 0, &empty, 10000) { return false; }
    let symmetric_dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: exact_symmetric_resolution_left(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: exact_symmetric_resolution_right(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![exact_symmetric_resolution_left(), exact_symmetric_resolution_right()],
        root: 2,
    };
    certify_dag::<D>(&symmetric_dag, 10, 10000) == DagVerdict::Certified
}

fn res_fo_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] }
}

fn res_fo_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn res_fo_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn res_fo_n4() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn first_order_symmetric_resolution_left() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral {
            positive: true,
            atom: ExecAtom::Eq(
                ExecTerm::App1(1, Box::new(ExecTerm::Var(7))),
                ExecTerm::Const(1),
            ),
        },
        ExecLiteral {
            positive: true,
            atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))),
        },
    ] }
}

fn first_order_symmetric_resolution_right() -> ExecClause {
    ExecClause { literals: vec![ExecLiteral {
        positive: false,
        atom: ExecAtom::Eq(
            ExecTerm::Const(1),
            ExecTerm::App1(1, Box::new(ExecTerm::Const(1))),
        ),
    }] }
}

fn first_order_symmetric_resolution_positive_fact() -> ExecClause {
    ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))),
    }] }
}

fn first_order_symmetric_resolution_negative_fact() -> ExecClause {
    ExecClause { literals: vec![ExecLiteral {
        positive: false,
        atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))),
    }] }
}

fn executable_first_order_resolution_dag_examples<D>() -> bool {
    let cert = FirstOrderResolutionCertificate {
        left: res_fo_in1(),
        right: res_fo_in2(),
        left_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(10) }],
        right_freshening: Vec::new(),
        unifier: vec![ExecBinding { variable: 10, replacement: ExecTerm::Const(1) }],
        left_pivot: 0,
        right_pivot: 0,
        conclusion: res_fo_n4(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: res_fo_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: res_fo_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: res_fo_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: res_fo_n4(), kind: ProofNodeKind::FirstOrderResolution,
                parents: vec![0usize, 1usize], step: None, res_step: Some(cert), eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: ExecClause { literals: Vec::new() }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![res_fo_in1(), res_fo_in2(), res_fo_in3()],
        root: 4,
    };
    if certify_dag::<D>(&dag, 10, 10000) != DagVerdict::Certified { return false; }

    let symmetric_empty = ExecClause { literals: Vec::new() };
    let symmetric_cert = FirstOrderResolutionCertificate {
        left: first_order_symmetric_resolution_left(),
        right: first_order_symmetric_resolution_right(),
        left_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(10) }],
        right_freshening: Vec::new(),
        unifier: vec![ExecBinding { variable: 10, replacement: ExecTerm::Const(1) }],
        left_pivot: 0,
        right_pivot: 0,
        conclusion: first_order_symmetric_resolution_positive_fact(),
    };
    let symmetric_dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: first_order_symmetric_resolution_left(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: first_order_symmetric_resolution_right(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: first_order_symmetric_resolution_negative_fact(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: first_order_symmetric_resolution_positive_fact(), kind: ProofNodeKind::FirstOrderResolution,
                parents: vec![0usize, 1usize], step: None, res_step: Some(symmetric_cert), eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: symmetric_empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![
            first_order_symmetric_resolution_left(),
            first_order_symmetric_resolution_right(),
            first_order_symmetric_resolution_negative_fact(),
        ],
        root: 4,
    };
    certify_dag::<D>(&symmetric_dag, 10, 10000) == DagVerdict::Certified
}

fn eq_res_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Var(7), ExecTerm::Const(1)) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] }
}

fn eq_res_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn eq_res_n3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_equality_resolution_examples<D>() -> bool {
    let cert = EqualityResolutionCertificate {
        clause: eq_res_in1(),
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: eq_res_n3(),
    };
    if !check_equality_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Forged conclusion (wrong constant 99) fails closed.
    let forged_cert = EqualityResolutionCertificate {
        clause: eq_res_in1(),
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(99))) },
        ] },
    };
    if check_equality_resolution_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Positive pivot fails closed.
    let pos_pivot_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Var(7), ExecTerm::Const(1)) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let pos_cert = EqualityResolutionCertificate {
        clause: pos_pivot_clause,
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: eq_res_n3(),
    };
    if check_equality_resolution_and_replay::<D>(&pos_cert, 1000) {
        return false;
    }

    // Non-equality pivot fails closed.
    let pred_pivot_clause = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let pred_cert = EqualityResolutionCertificate {
        clause: pred_pivot_clause,
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: eq_res_n3(),
    };
    if check_equality_resolution_and_replay::<D>(&pred_cert, 1000) {
        return false;
    }

    // Non-unifying substitution fails closed.
    let non_unifying_cert = EqualityResolutionCertificate {
        clause: eq_res_in1(),
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(99) }],
        conclusion: eq_res_n3(),
    };
    if check_equality_resolution_and_replay::<D>(&non_unifying_cert, 1000) {
        return false;
    }

    true
}

fn executable_equality_resolution_dag_examples<D>() -> bool {
    let cert = EqualityResolutionCertificate {
        clause: eq_res_in1(),
        pivot: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: eq_res_n3(),
    };
    let empty = ExecClause { literals: Vec::new() };
    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: eq_res_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: eq_res_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: eq_res_n3(), kind: ProofNodeKind::EqualityResolution,
                parents: vec![0usize], step: None, res_step: None, eq_step: Some(cert), fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![eq_res_in1(), eq_res_in2()],
        root: 3,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn fact_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] }
}

fn fact_n2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_clause_factoring_examples<D>() -> bool {
    let cert = ClauseFactoringCertificate {
        clause: fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: fact_n2(),
    };
    if !check_clause_factoring_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Forged conclusion (wrong constant 99) fails closed.
    let forged_cert = ClauseFactoringCertificate {
        clause: fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(99))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ] },
    };
    if check_clause_factoring_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Opposite polarity fails closed.
    let opp_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let opp_cert = ClauseFactoringCertificate {
        clause: opp_clause,
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: fact_n2(),
    };
    if check_clause_factoring_and_replay::<D>(&opp_cert, 1000) {
        return false;
    }

    // Atom predicate mismatch fails closed.
    let mismatch_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(99, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let mismatch_cert = ClauseFactoringCertificate {
        clause: mismatch_clause,
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: fact_n2(),
    };
    if check_clause_factoring_and_replay::<D>(&mismatch_cert, 1000) {
        return false;
    }

    // Non-unifying substitution fails closed.
    let non_unifying_cert = ClauseFactoringCertificate {
        clause: fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(99) }],
        conclusion: fact_n2(),
    };
    if check_clause_factoring_and_replay::<D>(&non_unifying_cert, 1000) {
        return false;
    }

    true
}

fn fact_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn fact_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_clause_factoring_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = ClauseFactoringCertificate {
        clause: fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(1) }],
        conclusion: fact_n2(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: fact_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: fact_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: fact_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: fact_n2(), kind: ProofNodeKind::Factoring,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: Some(cert), eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 6, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![fact_in1(), fact_in2(), fact_in3()],
        root: 5,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn eq_fact_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Var(7))),
            ExecTerm::Const(1),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(3),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Var(7))) },
    ] }
}

fn eq_fact_n2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(1),
        ) },
        ExecLiteral { positive: false, atom: ExecAtom::Eq(
            ExecTerm::Const(1),
            ExecTerm::Const(3),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Const(2))) },
    ] }
}

fn executable_equality_factoring_pivot_work_meter_example() -> bool
{
    let left = ExecTerm::Var(7);
    let right = ExecTerm::Const(2);
    let unifier = vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }];
    let mut exact_work: usize = 0;
    let exact = equality_factoring_left_unifier_with_work(
        &left, &right, &unifier, &mut exact_work, 5,
    );
    let exact_ok = match exact {
        Some((left_instance, right_instance)) =>
            same_term(&left_instance, &ExecTerm::Const(2))
                && same_term(&right_instance, &ExecTerm::Const(2)),
        None => false,
    };
    let mut short_work: usize = 0;
    let short = equality_factoring_left_unifier_with_work(
        &left, &right, &unifier, &mut short_work, 4,
    );
    exact_ok && exact_work == 5 && short.is_none() && short_work == 4
}

fn executable_equality_factoring_examples<D>() -> bool {
    let cert = EqualityFactoringCertificate {
        clause: eq_fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    if !check_equality_factoring_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Negative literal fails closed.
    let neg_clause = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Var(7))),
            ExecTerm::Const(1),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(3),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Var(7))) },
    ] };
    let neg_cert = EqualityFactoringCertificate {
        clause: neg_clause,
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    if check_equality_factoring_and_replay::<D>(&neg_cert, 1000) {
        return false;
    }

    // Left side term mismatch fails closed.
    let mismatch_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Var(7))),
            ExecTerm::Const(1),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(99, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(3),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Var(7))) },
    ] };
    let mismatch_cert = EqualityFactoringCertificate {
        clause: mismatch_clause,
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    if check_equality_factoring_and_replay::<D>(&mismatch_cert, 1000) {
        return false;
    }

    // Non-equality literal fails closed.
    let non_eq_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(5, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(3),
        ) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Var(7))) },
    ] };
    let non_eq_cert = EqualityFactoringCertificate {
        clause: non_eq_clause,
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    if check_equality_factoring_and_replay::<D>(&non_eq_cert, 1000) {
        return false;
    }

    // Out of order indices fails closed.
    let out_of_order_cert = EqualityFactoringCertificate {
        clause: eq_fact_in1(),
        first: 1,
        second: 0,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    if check_equality_factoring_and_replay::<D>(&out_of_order_cert, 1000) {
        return false;
    }

    true
}

fn eq_fact_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(
            ExecTerm::App1(5, Box::new(ExecTerm::Const(2))),
            ExecTerm::Const(1),
        ) },
    ] }
}

fn eq_fact_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::Const(1),
            ExecTerm::Const(3),
        ) },
    ] }
}

fn eq_fact_in4() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Const(2))) },
    ] }
}

fn executable_equality_factoring_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = EqualityFactoringCertificate {
        clause: eq_fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: eq_fact_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: eq_fact_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: eq_fact_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: eq_fact_in4(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: eq_fact_n2(), kind: ProofNodeKind::EqualityFactoring,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: Some(cert), sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 6, clause: ExecClause { literals: vec![
                ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Const(2))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 7, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(9, Box::new(ExecTerm::Const(2))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 5usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 8, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![6usize, 3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![eq_fact_in1(), eq_fact_in2(), eq_fact_in3(), eq_fact_in4()],
        root: 7,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_equality_factoring_shared_work_example<D>() -> bool
{
    let certificate = EqualityFactoringCertificate {
        clause: eq_fact_in1(),
        first: 0,
        second: 1,
        unifier: vec![ExecBinding { variable: 7, replacement: ExecTerm::Const(2) }],
        conclusion: eq_fact_n2(),
    };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: eq_fact_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: eq_fact_n2(),
                kind: ProofNodeKind::EqualityFactoring,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: Some(certificate),
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !check_dag_equality_factoring_step_with_work::<D>(
            node, &dag.nodes, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn sub_res_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn sub_res_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] }
}

fn sub_res_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn sub_res_in4() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn sub_res_concl() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_subsumption_resolution_examples<D>() -> bool {
    let cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: sub_res_in2(),
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    if !check_subsumption_resolution_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Forged conclusion fails closed.
    let forged_cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: sub_res_in2(),
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
        ] },
    };
    if check_subsumption_resolution_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Pivot polarity mismatch fails closed (same positive polarity).
    let same_polarity_cert = SubsumptionResolutionCertificate {
        target: sub_res_concl(),
        active: sub_res_in2(),
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 0],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
        ] },
    };
    if check_subsumption_resolution_and_replay::<D>(&same_polarity_cert, 1000) {
        return false;
    }

    // Pivot atom mismatch fails closed.
    let atom_mismatch_active = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(99, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let atom_mismatch_cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: atom_mismatch_active,
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    if check_subsumption_resolution_and_replay::<D>(&atom_mismatch_cert, 1000) {
        return false;
    }

    // Non-pivot literal polarity mismatch fails closed.
    let non_pivot_neg_active = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(7))) },
    ] };
    let non_pivot_neg_cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: non_pivot_neg_active,
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    if check_subsumption_resolution_and_replay::<D>(&non_pivot_neg_cert, 1000) {
        return false;
    }

    // Non-pivot literal atom mismatch fails closed.
    let non_pivot_mismatch_active = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(7))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(99, Box::new(ExecTerm::Var(7))) },
    ] };
    let non_pivot_mismatch_cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: non_pivot_mismatch_active,
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    if check_subsumption_resolution_and_replay::<D>(&non_pivot_mismatch_cert, 1000) {
        return false;
    }

    // Out of bounds pivot fails closed.
    let out_of_bounds_cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: sub_res_in2(),
        target_pivot: 5,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };
    if check_subsumption_resolution_and_replay::<D>(&out_of_bounds_cert, 1000) {
        return false;
    }

    true
}

fn executable_subsumption_resolution_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = SubsumptionResolutionCertificate {
        target: sub_res_in1(),
        active: sub_res_in2(),
        target_pivot: 0,
        active_pivot: 0,
        active_freshening: vec![ExecBinding { variable: 7, replacement: ExecTerm::Var(77) }],
        unifier: vec![ExecBinding { variable: 77, replacement: ExecTerm::Const(1) }],
        matches: vec![0, 1],
        conclusion: sub_res_concl(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: sub_res_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: sub_res_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: sub_res_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: sub_res_in4(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: sub_res_concl(), kind: ProofNodeKind::SubsumptionResolution,
                parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: Some(cert), weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 6, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(1))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 7, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![5usize, 3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![sub_res_in1(), sub_res_in2(), sub_res_in3(), sub_res_in4()],
        root: 6,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn weaken_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn weaken_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn weaken_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn weaken_concl() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_weakening_examples<D>() -> bool {
    let cert = WeakeningCertificate {
        parent: weaken_in1(),
        inclusions: vec![0],
        conclusion: weaken_concl(),
    };
    if !check_weakening_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Forged conclusion (literal mismatch) fails closed.
    let forged_cert = WeakeningCertificate {
        parent: weaken_in1(),
        inclusions: vec![0],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(99, Box::new(ExecTerm::Const(1))) },
        ] },
    };
    if check_weakening_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Out of bounds inclusion fails closed.
    let out_of_bounds_cert = WeakeningCertificate {
        parent: weaken_in1(),
        inclusions: vec![5],
        conclusion: weaken_concl(),
    };
    if check_weakening_and_replay::<D>(&out_of_bounds_cert, 1000) {
        return false;
    }

    true
}

fn executable_weakening_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = WeakeningCertificate {
        parent: weaken_in1(),
        inclusions: vec![0],
        conclusion: weaken_concl(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: weaken_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: weaken_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: weaken_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: weaken_concl(), kind: ProofNodeKind::Weakening,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: Some(cert), demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 6, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![weaken_in1(), weaken_in2(), weaken_in3()],
        root: 5,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn demod_in_target() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::App1(10, Box::new(ExecTerm::Const(1))))) },
    ] }
}

fn demod_in_eq() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] }
}

fn demod_in_neg() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::App1(10, Box::new(ExecTerm::Const(2))))) },
    ] }
}

fn demod_concl() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::App1(10, Box::new(ExecTerm::Const(2))))) },
    ] }
}

fn executable_demodulation_examples<D>() -> bool {
    let cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: demod_concl(),
    };
    if !check_demodulation_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Reversed equality (b = a with reversed: true).
    let rev_eq = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    let rev_cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: rev_eq,
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: true,
        conclusion: demod_concl(),
    };
    if !check_demodulation_and_replay::<D>(&rev_cert, 1000) {
        return false;
    }

    // Forged conclusion fails closed.
    let forged_cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(99, Box::new(ExecTerm::Const(1))) },
        ] },
    };
    if check_demodulation_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Negative equality parent fails closed.
    let neg_eq = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let neg_cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: neg_eq,
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: demod_concl(),
    };
    if check_demodulation_and_replay::<D>(&neg_cert, 1000) {
        return false;
    }

    // Out of bounds literal index fails closed.
    let out_of_bounds_cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 5,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: demod_concl(),
    };
    if check_demodulation_and_replay::<D>(&out_of_bounds_cert, 1000) {
        return false;
    }

    // Mismatched raw/fresh path fails closed.
    let mismatched_path_cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![1],
        reversed: false,
        conclusion: demod_concl(),
    };
    if check_demodulation_and_replay::<D>(&mismatched_path_cert, 1000) {
        return false;
    }

    true
}

fn executable_demodulation_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = DemodulationCertificate {
        target: demod_in_target(),
        equality: demod_in_eq(),
        equality_freshening: Vec::new(),
        unifier: Vec::new(),
        target_literal_index: 0,
        target_argument_slot: 0,
        raw_target_path: vec![0],
        fresh_target_path: vec![0],
        reversed: false,
        conclusion: demod_concl(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: demod_in_target(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: demod_in_eq(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: demod_in_neg(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: demod_concl(), kind: ProofNodeKind::Demodulation,
                parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: Some(cert), inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![demod_in_target(), demod_in_eq(), demod_in_neg()],
        root: 4,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn inst_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(2))) },
    ] }
}

fn inst_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn inst_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
    ] }
}

fn inst_concl() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
    ] }
}

fn executable_instantiation_examples<D>() -> bool {
    let subst = vec![
        ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
        ExecBinding { variable: 2, replacement: ExecTerm::Const(2) },
    ];
    let cert = InstantiationCertificate {
        parent: inst_in1(),
        substitution: subst,
        conclusion: inst_concl(),
    };
    if !check_instantiation_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Forged conclusion fails closed.
    let forged_cert = InstantiationCertificate {
        parent: inst_in1(),
        substitution: vec![
            ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
            ExecBinding { variable: 2, replacement: ExecTerm::Const(2) },
        ],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(99))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
        ] },
    };
    if check_instantiation_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Duplicate substitution domain fails closed.
    let dup_cert = InstantiationCertificate {
        parent: inst_in1(),
        substitution: vec![
            ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
            ExecBinding { variable: 1, replacement: ExecTerm::Const(2) },
        ],
        conclusion: inst_concl(),
    };
    if check_instantiation_and_replay::<D>(&dup_cert, 1000) {
        return false;
    }

    true
}

fn executable_instantiation_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cert = InstantiationCertificate {
        parent: inst_in1(),
        substitution: vec![
            ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
            ExecBinding { variable: 2, replacement: ExecTerm::Const(2) },
        ],
        conclusion: inst_concl(),
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: inst_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: inst_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: inst_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: inst_concl(), kind: ProofNodeKind::Instantiation,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: Some(cert), cond_step: None },
            ProofNode { id: 5, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 6, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![inst_in1(), inst_in2(), inst_in3()],
        root: 5,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn cond_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(2))) },
    ] }
}

fn cond_concl() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(1))) },
    ] }
}

fn cond_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn cond_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_condensation_examples<D>() -> bool {
    let cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
        ],
        inclusions: vec![0, 1, 0],
        conclusion: cond_concl(),
    };
    if !check_condensation_and_replay::<D>(&cert, 1000) {
        return false;
    }

    // Duplicate removal with empty substitution: p(a) | p(a) -> p(a)
    let dup_parent = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    let dup_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    let dup_cert = CondensationCertificate {
        parent: dup_parent,
        substitution: Vec::new(),
        inclusions: vec![0, 0],
        conclusion: dup_concl,
    };
    if !check_condensation_and_replay::<D>(&dup_cert, 1000) {
        return false;
    }

    // Forged conclusion fails closed.
    let forged_cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
        ],
        inclusions: vec![0, 1, 0],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(99))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(1))) },
        ] },
    };
    if check_condensation_and_replay::<D>(&forged_cert, 1000) {
        return false;
    }

    // Out-of-bounds inclusion index fails closed.
    let oob_cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
        ],
        inclusions: vec![0, 99, 0],
        conclusion: cond_concl(),
    };
    if check_condensation_and_replay::<D>(&oob_cert, 1000) {
        return false;
    }

    // Mismatched literal mapping fails closed.
    let mis_cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
        ],
        inclusions: vec![1, 1, 0],
        conclusion: cond_concl(),
    };
    if check_condensation_and_replay::<D>(&mis_cert, 1000) {
        return false;
    }

    // Duplicate substitution domain fails closed.
    let dup_domain_cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
            ExecBinding { variable: 2, replacement: ExecTerm::Var(3) },
        ],
        inclusions: vec![0, 1, 0],
        conclusion: cond_concl(),
    };
    if check_condensation_and_replay::<D>(&dup_domain_cert, 1000) {
        return false;
    }

    true
}

fn executable_condensation_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };

    let cond_step_cert = CondensationCertificate {
        parent: cond_in1(),
        substitution: vec![
            ExecBinding { variable: 2, replacement: ExecTerm::Var(1) },
        ],
        inclusions: vec![0, 1, 0],
        conclusion: cond_concl(),
    };

    let inst_step_cert = InstantiationCertificate {
        parent: cond_concl(),
        substitution: vec![
            ExecBinding { variable: 1, replacement: ExecTerm::Const(1) },
        ],
        conclusion: ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
        ] },
    };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: cond_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: cond_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: cond_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: cond_concl(), kind: ProofNodeKind::Condensation,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: Some(cond_step_cert) },
            ProofNode { id: 5, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
            ] }, kind: ProofNodeKind::Instantiation,
                parents: vec![3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: Some(inst_step_cert), cond_step: None },
            ProofNode { id: 6, clause: ExecClause { literals: vec![
                ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(1))) },
            ] }, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![4usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 7, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![5usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![cond_in1(), cond_in2(), cond_in3()],
        root: 6,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_reflexivity_examples<D>() -> bool {
    let refl_clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
    ] };
    if !check_reflexivity_and_replay::<D>(&refl_clause, 1000) {
        return false;
    }

    // Compound term reflexivity: f(a) = f(a)
    let comp_refl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(1, Box::new(ExecTerm::Const(2))),
            ExecTerm::App1(1, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if !check_reflexivity_and_replay::<D>(&comp_refl, 1000) {
        return false;
    }

    // Forged: f(a) = f(b) fails closed
    let forged = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(1, Box::new(ExecTerm::Const(2))),
            ExecTerm::App1(1, Box::new(ExecTerm::Const(3))),
        ) },
    ] };
    if check_reflexivity_and_replay::<D>(&forged, 1000) {
        return false;
    }

    // Negative equality: a != a fails closed
    let neg = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
    ] };
    if check_reflexivity_and_replay::<D>(&neg, 1000) {
        return false;
    }

    true
}

fn executable_transitivity_examples<D>() -> bool {
    let c1 = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let c2 = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(3)) },
    ] };
    let concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
    ] };
    if !check_transitivity_and_replay::<D>(&c1, &c2, &concl, 1000) {
        return false;
    }

    // Reversed orientation: b = a and c = b -> c = a
    let c1_rev = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    let c2_rev = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(3), ExecTerm::Const(2)) },
    ] };
    let concl_rev = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(3), ExecTerm::Const(1)) },
    ] };
    if !check_transitivity_and_replay::<D>(&c1_rev, &c2_rev, &concl_rev, 1000) {
        return false;
    }

    // Forged: a = b and b = c -> a = d fails closed
    let forged = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(4)) },
    ] };
    if check_transitivity_and_replay::<D>(&c1, &c2, &forged, 1000) {
        return false;
    }

    // Multi-literal clause transitivity:
    // Left parent: p(c) | 1 = 2
    // Right parent: 2 = 3
    // Conclusion: p(c) | 1 = 3
    let multi_c1 = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(5))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let multi_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(5))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
    ] };
    if !check_transitivity_and_replay::<D>(&multi_c1, &c2, &multi_concl, 1000) {
        return false;
    }

    // Right parent multi-literal (flipped parents):
    if !check_transitivity_and_replay::<D>(&c2, &multi_c1, &multi_concl, 1000) {
        return false;
    }

    // Forged multi-literal conclusion term:
    let multi_forged_term = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(5))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(4)) },
    ] };
    if check_transitivity_and_replay::<D>(&multi_c1, &c2, &multi_forged_term, 1000) {
        return false;
    }

    // Forged multi-literal side literal:
    let multi_forged_side = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(6))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
    ] };
    if check_transitivity_and_replay::<D>(&multi_c1, &c2, &multi_forged_side, 1000) {
        return false;
    }

    // When multiple positions can be transitivity candidates, select the only
    // changed occurrence rather than stopping at an earlier unchanged one.
    let duplicate_equalities = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let reflexive_unit = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
    ] };
    let changed_second = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_transitivity_and_replay::<D>(
        &duplicate_equalities,
        &reflexive_unit,
        &changed_second,
        1000,
    ) {
        return false;
    }

    true
}

fn executable_transitivity_step_work_meter_example() -> bool
{
    let s1 = ExecTerm::Const(1);
    let s2 = ExecTerm::Const(2);
    let t1 = ExecTerm::Const(2);
    let t2 = ExecTerm::Const(3);
    let u1 = ExecTerm::Const(1);
    let u2 = ExecTerm::Const(3);
    let mut exact_work: usize = 0;
    let exact = check_transitivity_step_exec_with_work(
        &s1, &s2, &t1, &t2, &u1, &u2, &mut exact_work, 12,
    );
    let mut short_work: usize = 0;
    let short = check_transitivity_step_exec_with_work(
        &s1, &s2, &t1, &t2, &u1, &u2, &mut short_work, 11,
    );
    exact == Some(true) && exact_work == 12 && short.is_none() && short_work == 11
}

fn executable_transitivity_fallback_scan_work_meter_example() -> bool
{
    let unchanged_negative_equality = ExecClause { literals: vec![
        ExecLiteral {
            positive: false,
            atom: ExecAtom::Eq(ExecTerm::Const(3), ExecTerm::Const(4)),
        },
    ] };
    let unit_equality = ExecClause { literals: vec![
        ExecLiteral {
            positive: true,
            atom: ExecAtom::Eq(ExecTerm::Const(5), ExecTerm::Const(6)),
        },
    ] };
    let mut exact_work: usize = 0;
    let exact = check_clause_transitivity_exec_with_work(
        &unchanged_negative_equality,
        &unit_equality,
        &unchanged_negative_equality,
        &mut exact_work,
        8,
    );
    let mut short_work: usize = 0;
    let short = check_clause_transitivity_exec_with_work(
        &unchanged_negative_equality,
        &unit_equality,
        &unchanged_negative_equality,
        &mut short_work,
        7,
    );
    exact.is_none() && exact_work == 8 && short.is_none() && short_work == 7
}

fn refl_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn refl_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_reflexivity_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let refl_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
    ] };
    let mid_concl = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: refl_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: refl_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: refl_concl, kind: ProofNodeKind::Reflexivity,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: mid_concl, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![0usize, 3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![refl_in1(), refl_in2()],
        root: 4,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn trans_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] }
}

fn trans_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(3)) },
    ] }
}

fn trans_in3() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
    ] }
}

fn executable_transitivity_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let trans_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)) },
    ] };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: trans_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: trans_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: trans_in3(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: trans_concl, kind: ProofNodeKind::Transitivity,
                parents: vec![0usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![3usize, 2usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![trans_in1(), trans_in2(), trans_in3()],
        root: 4,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_transitivity_shared_work_example<D>() -> bool
{
    let conclusion = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(3)),
    }] };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: trans_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: trans_in2(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 3,
                clause: conclusion,
                kind: ProofNodeKind::Transitivity,
                parents: vec![0usize, 1usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 2,
    };
    let node = &dag.nodes[2];
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000)
        || !consume_work(&mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !check_dag_transitivity_step_with_work::<D>(
            node, &dag.nodes, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 2, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 2, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_symmetry_examples<D>() -> bool {
    // Unit equality: a = b -> b = a
    let c = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_symmetry_and_replay::<D>(&c, &concl, 1000) {
        return false;
    }

    // Compound terms: f(a) = g(b) -> g(b) = f(a)
    let c_comp = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(1, Box::new(ExecTerm::Const(2))),
            ExecTerm::App1(2, Box::new(ExecTerm::Const(3))),
        ) },
    ] };
    let concl_comp = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(2, Box::new(ExecTerm::Const(3))),
            ExecTerm::App1(1, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if !check_symmetry_and_replay::<D>(&c_comp, &concl_comp, 1000) {
        return false;
    }

    // Negative equality: a != b -> b != a
    let c_neg = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let concl_neg = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_symmetry_and_replay::<D>(&c_neg, &concl_neg, 1000) {
        return false;
    }

    // Forged: a = b -> b = c fails closed
    let forged = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(3)) },
    ] };
    if check_symmetry_and_replay::<D>(&c, &forged, 1000) {
        return false;
    }

    // Polarity mismatch: a = b -> b != a fails closed
    let forged_pol = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if check_symmetry_and_replay::<D>(&c, &forged_pol, 1000) {
        return false;
    }

    // Predicate atom: p(a) -> p(a) fails closed
    let pred_c = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if check_symmetry_and_replay::<D>(&pred_c, &pred_c, 1000) {
        return false;
    }

    // Multi-literal clause: p(a) | a = b -> p(a) | b = a
    let multi_c = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let multi_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_symmetry_and_replay::<D>(&multi_c, &multi_concl, 1000) {
        return false;
    }

    // Multi-literal negative equality: q(x) | a != b -> q(x) | b != a
    let multi_neg = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(0))) },
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let multi_neg_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(0))) },
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_symmetry_and_replay::<D>(&multi_neg, &multi_neg_concl, 1000) {
        return false;
    }

    // Multi-literal forged non-equality: p(a) | a = b -> p(b) | b = a fails closed
    let multi_forged = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(2))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if check_symmetry_and_replay::<D>(&multi_c, &multi_forged, 1000) {
        return false;
    }

    true
}

fn executable_symmetry_step_work_meter_example() -> bool
{
    let s = ExecTerm::Const(1);
    let t = ExecTerm::Const(2);
    let u = ExecTerm::Const(1);
    let v = ExecTerm::Const(2);
    let mut exact_work: usize = 0;
    let exact = check_symmetry_step_exec_with_work(&s, &t, &u, &v, &mut exact_work, 3);
    let mut short_work: usize = 0;
    let short = check_symmetry_step_exec_with_work(&s, &t, &u, &v, &mut short_work, 2);
    exact == Some(true) && exact_work == 3 && short.is_none() && short_work == 2
}

fn symm_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] }
}

fn symm_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] }
}

fn executable_symmetry_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let symm_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: symm_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: symm_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: symm_concl, kind: ProofNodeKind::Symmetry,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![symm_in1(), symm_in2()],
        root: 3,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_symmetry_shared_work_example<D>() -> bool
{
    let conclusion = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)),
    }] };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: symm_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: conclusion,
                kind: ProofNodeKind::Symmetry,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let parent = &dag.nodes[0].clause;
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(parent, &mut measured_work, 100_000)
        || !check_symmetry_and_replay_with_work::<D>(
            parent, &node.clause, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_excluded_middle_examples<D>() -> bool {
    // Proposition: p | ~p
    let p_em = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
    ] };
    if !check_excluded_middle_and_replay::<D>(&p_em, 1000) {
        return false;
    }

    // Reversed polarity: ~p | p
    let p_rev = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
    ] };
    if !check_excluded_middle_and_replay::<D>(&p_rev, 1000) {
        return false;
    }

    // Unary predicate: q(a) | ~q(a)
    let q_em = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if !check_excluded_middle_and_replay::<D>(&q_em, 1000) {
        return false;
    }

    // Equality: a = b | a != b
    let eq_em = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
        ExecLiteral { positive: false, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    if !check_excluded_middle_and_replay::<D>(&eq_em, 1000) {
        return false;
    }

    // Forged: p(a) | ~p(b) fails closed
    let forged_atom = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(2))) },
    ] };
    if check_excluded_middle_and_replay::<D>(&forged_atom, 1000) {
        return false;
    }

    // Same polarity: p(a) | p(a) fails closed
    let forged_pol = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if check_excluded_middle_and_replay::<D>(&forged_pol, 1000) {
        return false;
    }

    // Unit clause: p(a) fails closed
    let unit = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if check_excluded_middle_and_replay::<D>(&unit, 1000) {
        return false;
    }

    true
}

fn executable_excluded_middle_work_meter_example() -> bool
{
    let positive = ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) };
    let negative = ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) };
    let mut exact_work: usize = 0;
    let exact = check_excluded_middle_step_exec_with_work(
        &positive, &negative, &mut exact_work, 3,
    );
    let mut short_work: usize = 0;
    let short = check_excluded_middle_step_exec_with_work(
        &positive, &negative, &mut short_work, 2,
    );
    exact == Some(true) && exact_work == 3 && short.is_none() && short_work == 2
}

fn em_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn em_in2() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] }
}

fn executable_excluded_middle_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let em_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    let mid_concl = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: em_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: em_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: em_concl, kind: ProofNodeKind::ExcludedMiddle,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: mid_concl, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![1usize, 3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![em_in1(), em_in2()],
        root: 4,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_excluded_middle_shared_work_example<D>() -> bool
{
    let clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
    ] };
    let dag = ProofDag {
        nodes: vec![ProofNode {
            id: 1,
            clause,
            kind: ProofNodeKind::ExcludedMiddle,
            parents: Vec::new(),
            step: None,
            res_step: None,
            eq_step: None,
            fact_step: None,
            eq_fact_step: None,
            sub_step: None,
            weaken_step: None,
            demod_step: None,
            inst_step: None,
            cond_step: None,
        }],
        input_clauses: Vec::new(),
        root: 0,
    };
    let node = &dag.nodes[0];
    let mut measured_work: usize = 0;
    if !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !check_excluded_middle_and_replay_with_work::<D>(
            &node.clause, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 0, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 0, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_congruence_examples<D>() -> bool {
    // Unary function: a = b -> f(a) = f(b)
    let c = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let concl_unary = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if !check_congruence_and_replay::<D>(&c, &concl_unary, 1000) {
        return false;
    }

    // Mixed nested context h(g(c, f(_)), d), with deep boundary mutations.
    let nested = nested_congruence_clause(2, 10, 3, true);
    if !check_congruence_and_replay::<D>(&c, &nested, 1000)
        || check_congruence_and_replay::<D>(&c, &nested_congruence_clause(2, 10, 3, false), 1000)
        || check_congruence_and_replay::<D>(&c, &nested, 0)
        || check_congruence_and_replay::<D>(&c, &nested_congruence_clause(4, 10, 3, true), 1000)
        || check_congruence_and_replay::<D>(&c, &nested_congruence_clause(2, 11, 3, true), 1000)
        || check_congruence_and_replay::<D>(&c, &nested_congruence_clause(2, 10, 4, true), 1000)
    {
        return false;
    }

    // Binary function arg 1: a = b -> g(a, c) = g(b, c)
    let concl_bin1 = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App2(20, Box::new(ExecTerm::Const(1)), Box::new(ExecTerm::Const(3))),
            ExecTerm::App2(20, Box::new(ExecTerm::Const(2)), Box::new(ExecTerm::Const(3))),
        ) },
    ] };
    if !check_congruence_and_replay::<D>(&c, &concl_bin1, 1000) {
        return false;
    }

    // Binary function arg 2: a = b -> g(c, a) = g(c, b)
    let concl_bin2 = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App2(20, Box::new(ExecTerm::Const(3)), Box::new(ExecTerm::Const(1))),
            ExecTerm::App2(20, Box::new(ExecTerm::Const(3)), Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if !check_congruence_and_replay::<D>(&c, &concl_bin2, 1000) {
        return false;
    }

    // Commuted parent: b = a -> f(a) = f(b)
    let c_rev = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(2), ExecTerm::Const(1)) },
    ] };
    if !check_congruence_and_replay::<D>(&c_rev, &concl_unary, 1000) {
        return false;
    }

    // Commuted conclusion: a = b -> f(b) = f(a)
    let concl_comm = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
        ) },
    ] };
    if !check_congruence_and_replay::<D>(&c, &concl_comm, 1000) {
        return false;
    }

    // Forged function symbol: a = b -> f(a) = g(b) fails closed
    let forged_fn = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(11, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if check_congruence_and_replay::<D>(&c, &forged_fn, 1000) {
        return false;
    }

    // Forged term: a = b -> f(a) = f(c) fails closed
    let forged_term = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(3))),
        ) },
    ] };
    if check_congruence_and_replay::<D>(&c, &forged_term, 1000) {
        return false;
    }

    // Negative equality: a = b -> f(a) != f(b) fails closed
    let forged_neg = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if check_congruence_and_replay::<D>(&c, &forged_neg, 1000) {
        return false;
    }

    // Multi-literal clause congruence: p(c) | a = b -> p(c) | f(a) = f(b)
    let multi_parent = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(50, Box::new(ExecTerm::Const(3))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    let multi_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(50, Box::new(ExecTerm::Const(3))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if !check_congruence_and_replay::<D>(&multi_parent, &multi_concl, 1000) {
        return false;
    }

    // Forged multi-literal congruence: other literal altered fails closed
    let multi_forged = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(50, Box::new(ExecTerm::Const(4))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
        ) },
    ] };
    if check_congruence_and_replay::<D>(&multi_parent, &multi_forged, 1000) {
        return false;
    }

    true
}

fn executable_congruence_step_work_meter_example() -> bool
{
    let s = ExecTerm::Const(1);
    let t = ExecTerm::Const(2);
    let u = ExecTerm::App1(10, Box::new(ExecTerm::Const(1)));
    let v = ExecTerm::App1(10, Box::new(ExecTerm::Const(2)));
    let mut exact_work: usize = 0;
    let exact = check_congruence_step_exec_with_work(
        &s, &t, &u, &v, &mut exact_work, 5,
    );
    let mut short_work: usize = 0;
    let short = check_congruence_step_exec_with_work(
        &s, &t, &u, &v, &mut short_work, 4,
    );
    exact == Some(true) && exact_work == 5 && short.is_none() && short_work == 4
}

fn cong_in1() -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] }
}

fn nested_congruence_term(value: u64, inner_symbol: u64, sibling: u64) -> ExecTerm {
    ExecTerm::App2(30, Box::new(ExecTerm::App2(20,
        Box::new(ExecTerm::Const(sibling)),
        Box::new(ExecTerm::App1(inner_symbol, Box::new(ExecTerm::Const(value)))),
    )), Box::new(ExecTerm::Const(5)))
}

fn nested_congruence_clause(value: u64, inner_symbol: u64, sibling: u64,
    positive: bool) -> ExecClause {
    ExecClause { literals: vec![
        ExecLiteral { positive, atom: ExecAtom::Eq(
            nested_congruence_term(1, 10, 3),
            nested_congruence_term(value, inner_symbol, sibling),
        ) },
    ] }
}

fn cong_in2() -> ExecClause {
    nested_congruence_clause(2, 10, 3, false)
}

fn executable_congruence_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let cong_concl = nested_congruence_clause(2, 10, 3, true);

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: cong_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: cong_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: cong_concl, kind: ProofNodeKind::Congruence,
                parents: vec![0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 1usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![cong_in1(), cong_in2()],
        root: 3,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_congruence_shared_work_example<D>() -> bool
{
    let conclusion = ExecClause { literals: vec![ExecLiteral {
        positive: true,
        atom: ExecAtom::Eq(
            ExecTerm::App1(10, Box::new(ExecTerm::Const(1))),
            ExecTerm::App1(10, Box::new(ExecTerm::Const(2))),
        ),
    }] };
    let dag = ProofDag {
        nodes: vec![
            ProofNode {
                id: 1,
                clause: cong_in1(),
                kind: ProofNodeKind::Input,
                parents: Vec::new(),
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
            ProofNode {
                id: 2,
                clause: conclusion,
                kind: ProofNodeKind::Congruence,
                parents: vec![0usize],
                step: None,
                res_step: None,
                eq_step: None,
                fact_step: None,
                eq_fact_step: None,
                sub_step: None,
                weaken_step: None,
                demod_step: None,
                inst_step: None,
                cond_step: None,
            },
        ],
        input_clauses: Vec::new(),
        root: 1,
    };
    let node = &dag.nodes[1];
    let parent = &dag.nodes[0].clause;
    let mut measured_work: usize = 0;
    if !consume_work(&mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(parent, &mut measured_work, 100_000)
        || !check_congruence_and_replay_with_work::<D>(
            parent, &node.clause, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 1, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 1, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn executable_tautology_examples<D>() -> bool {
    // 1. Reflexive equality unit: a = a
    let c_refl_unit = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
    ] };
    if !check_tautology_and_replay::<D>(&c_refl_unit, 1000) {
        return false;
    }

    // 2. Reflexive equality in multi-literal clause: p(b) | a = a | q(c)
    let c_refl_multi = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(1)) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(3))) },
    ] };
    if !check_tautology_and_replay::<D>(&c_refl_multi, 1000) {
        return false;
    }

    // 3. Complementary pair binary: p(a) | ~p(a)
    let c_comp_bin = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if !check_tautology_and_replay::<D>(&c_comp_bin, 1000) {
        return false;
    }

    // 4. Complementary pair multi-literal: q(b) | ~p(a) | r(c) | p(a)
    let c_comp_multi = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Const(3))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if !check_tautology_and_replay::<D>(&c_comp_multi, 1000) {
        return false;
    }

    // Negative tests:
    // Non-tautology: p(a) | q(b)
    let c_bad = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Const(2))) },
    ] };
    if check_tautology_and_replay::<D>(&c_bad, 1000) {
        return false;
    }

    // Same polarity: p(a) | p(a)
    let c_same_pol = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    if check_tautology_and_replay::<D>(&c_same_pol, 1000) {
        return false;
    }

    // Non-reflexive equality: a = b
    let c_non_refl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Eq(ExecTerm::Const(1), ExecTerm::Const(2)) },
    ] };
    if check_tautology_and_replay::<D>(&c_non_refl, 1000) {
        return false;
    }

    // Zero budget
    if check_tautology_and_replay::<D>(&c_refl_unit, 0) {
        return false;
    }

    true
}

fn executable_tautology_work_meter_example() -> bool
{
    let clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
    ] };
    let mut exact_work: usize = 0;
    let exact = check_clause_tautology_exec_with_work(&clause, &mut exact_work, 4);
    let mut short_work: usize = 0;
    let short = check_clause_tautology_exec_with_work(&clause, &mut short_work, 3);
    exact == Some(true) && exact_work == 4 && short.is_none() && short_work == 3
}

fn executable_tautology_dag_examples<D>() -> bool {
    let empty = ExecClause { literals: Vec::new() };
    let tau_concl = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };
    let mid_concl = ExecClause { literals: vec![
        ExecLiteral { positive: false, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Const(1))) },
    ] };

    let dag = ProofDag {
        nodes: vec![
            ProofNode { id: 1, clause: em_in1(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 2, clause: em_in2(), kind: ProofNodeKind::Input,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 3, clause: tau_concl, kind: ProofNodeKind::Tautology,
                parents: Vec::new(), step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 4, clause: mid_concl, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![2usize, 0usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
            ProofNode { id: 5, clause: empty, kind: ProofNodeKind::ExactResolution(0, 0),
                parents: vec![1usize, 3usize], step: None, res_step: None, eq_step: None, fact_step: None, eq_fact_step: None, sub_step: None, weaken_step: None, demod_step: None, inst_step: None, cond_step: None },
        ],
        input_clauses: vec![em_in1(), em_in2()],
        root: 4,
    };
    certify_dag::<D>(&dag, 10, 10000) == DagVerdict::Certified
}

fn executable_dag_tautology_shared_work_example<D>() -> bool
{
    let clause = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
    ] };
    let dag = ProofDag {
        nodes: vec![ProofNode {
            id: 1,
            clause,
            kind: ProofNodeKind::Tautology,
            parents: Vec::new(),
            step: None,
            res_step: None,
            eq_step: None,
            fact_step: None,
            eq_fact_step: None,
            sub_step: None,
            weaken_step: None,
            demod_step: None,
            inst_step: None,
            cond_step: None,
        }],
        input_clauses: Vec::new(),
        root: 0,
    };
    let node = &dag.nodes[0];
    let mut measured_work: usize = 0;
    if !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !charge_clause_structure(&node.clause, &mut measured_work, 100_000)
        || !check_tautology_and_replay_with_work::<D>(
            &node.clause, &mut measured_work, 100_000,
        )
    {
        return false;
    }
    if measured_work == 0 { return false; }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    let exact = validate_dag_node_with_work::<D>(&dag, 0, &mut exact_work, exact_limit);
    let mut short_work: usize = 0;
    let short = validate_dag_node_with_work::<D>(&dag, 0, &mut short_work, exact_limit - 1);
    exact && exact_work == exact_limit && !short && short_work == exact_limit - 1
}

fn check_dag_with_local_soundness(
    dag: &ProofDag,
    node_limit: usize,
    literal_limit: usize,
    local_soundness: &Vec<bool>,
) -> (verdict: DagVerdict)
{
    match check_dag_structure(dag, node_limit, literal_limit) {
        DagVerdict::Certified => DagVerdict::Unknown,
        DagVerdict::Rejected => DagVerdict::Rejected,
        DagVerdict::Unknown => DagVerdict::Unknown,
        DagVerdict::Inconclusive => {
            if local_soundness.len() != dag.nodes.len() {
                return DagVerdict::Unknown;
            }
            let mut i: usize = 0;
            while i < dag.nodes.len()
                invariant i <= dag.nodes.len(), local_soundness.len() == dag.nodes.len()
                decreases dag.nodes.len() - i
            {
                if dag.nodes[i].kind == ProofNodeKind::Superposition && !local_soundness[i] {
                    return DagVerdict::Unknown;
                }
                i += 1;
            }
            DagVerdict::Inconclusive
        },
    }
}

spec fn dag_all_local_steps_sound(dag: ProofDag, local_soundness: Seq<bool>) -> bool {
    local_soundness.len() == dag.nodes.len()
        && forall|i: int| 0 <= i < dag.nodes.len()
            && dag.nodes[i].kind == ProofNodeKind::Superposition
            ==> local_soundness[i]
}

proof fn dag_local_soundness_postcondition(
    dag: ProofDag,
    local_soundness: Seq<bool>,
)
    requires
        local_soundness.len() == dag.nodes.len(),
        forall|i: int| 0 <= i < dag.nodes.len()
            && dag.nodes[i].kind == ProofNodeKind::Superposition
            ==> local_soundness[i],
    ensures dag_all_local_steps_sound(dag, local_soundness)
{}

spec fn dag_root_valid<D>(dag: ProofDag, interp: Interpretation<D>) -> bool {
    dag.root < dag.nodes.len()
        && clause_valid(view_clause(dag.nodes@[dag.root as int].clause), interp)
}

proof fn dag_semantic_result_from_local_postcondition<D>(
    dag: ProofDag,
    inputs: Seq<ExecClause>,
    interp: Interpretation<D>,
    local_soundness: Seq<bool>,
)
    requires
        interpretation_well_formed(interp),
        dag.nodes.len() > 0,
        dag.root < dag.nodes.len(),
        dag.nodes@[dag.root as int].clause.literals.len() == 0,
        local_soundness.len() == dag.nodes.len(),
        forall|i: int| 0 <= i < dag.nodes.len()
            && dag.nodes[i].kind == ProofNodeKind::Superposition
            ==> local_soundness[i],
        forall|i: int| 0 <= i < dag.nodes.len()
            && dag.nodes[i].kind == ProofNodeKind::Superposition
            ==> local_node_entails_from_parents(dag.nodes@[i], dag.nodes@, interp),
        forall|i: int| 0 <= i < dag.nodes.len()
            ==> (dag.nodes[i].kind == ProofNodeKind::Input
                ==> input_leaf_is_validated(dag.nodes[i], inputs)),
        forall|i: int| 0 <= i < dag.nodes.len()
            ==> dag.nodes[i].kind == ProofNodeKind::Input
                || dag.nodes[i].kind == ProofNodeKind::Superposition,
        forall|i: int| 0 <= i < inputs.len()
            ==> clause_valid(view_clause(inputs[i]), interp),
        forall|i: int, j: int| 0 <= i < dag.nodes.len()
            && 0 <= j < dag.nodes[i].parents@.len()
            ==> dag.nodes[i].parents@[j] < i as usize,
    ensures dag_root_valid(dag, interp)
        && !exists|valuation: Valuation<D>| valuation_well_formed(interp, valuation)
            && forall|i: int| 0 <= i < inputs.len()
                ==> clause_holds(view_clause(inputs[i]), interp, valuation)
{
    assert forall|i: int| 0 <= i < dag.nodes.len()
        implies (dag.nodes[i].kind == ProofNodeKind::Input
                && input_leaf_is_validated(dag.nodes[i], inputs)
            || dag.nodes[i].kind == ProofNodeKind::Superposition
                && local_node_entails_from_parents(dag.nodes@[i], dag.nodes@, interp)) by {
        if dag.nodes[i].kind == ProofNodeKind::Input {
            assert(input_leaf_is_validated(dag.nodes[i], inputs));
        } else {
            assert(dag.nodes[i].kind == ProofNodeKind::Superposition);
            assert(local_node_entails_from_parents(dag.nodes@[i], dag.nodes@, interp));
        }
    }
    proof_dag_nodes_follow_from_local_rule_soundness(
        dag.nodes@, inputs, interp, dag.nodes.len() as nat,
    );
    assert(clause_valid(view_clause(dag.nodes@[dag.root as int].clause), interp));
    certified_empty_dag_implies_unsatisfiable(dag.nodes@, inputs, interp, dag.root as nat);
}

/// The semantic fact behind instance substitution for a universally closed
/// clause: any term substitution maps a term variable to its chosen instance.
spec fn variable_instance() -> bool {
    let sigma = Substitution { bindings: seq![(7u64, Term::Const(19u64))] };
    apply(Term::Var(7), sigma) == Term::Const(19)
}

proof fn variable_substitution_is_an_instance()
    ensures variable_instance()
{
    let sigma = Substitution { bindings: seq![(7u64, Term::Const(19u64))] };
    assert(lookup(sigma, 7) == Some(Term::Const(19)));
    assert(apply(Term::Var(7), sigma) == Term::Const(19));
}

fn wire_number(tokens: &Vec<u64>, cursor: &mut usize) -> (value: Option<u64>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        value.is_some() ==> *final(cursor) == *old(cursor) + 1,
        value.is_some() ==> value.unwrap() == tokens@[(*old(cursor)) as int],
        value.is_none() ==> *final(cursor) == *old(cursor)
{
    if *cursor >= tokens.len() { return None; }
    let value = tokens[*cursor];
    *cursor += 1;
    Some(value)
}

fn wire_count(tokens: &Vec<u64>, cursor: &mut usize, maximum: usize) -> (value: Option<usize>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        value.is_some() ==> *final(cursor) == *old(cursor) + 1,
        value.is_some() ==> value.unwrap() <= maximum
{
    let Some(value) = wire_number(tokens, cursor) else { return None; };
    match usize::try_from(value) { Ok(n) if n <= maximum => Some(n), _ => None }
}

fn wire_term(tokens: &Vec<u64>, cursor: &mut usize, depth: usize) -> (term: Option<ExecTerm>)
    requires *old(cursor) <= tokens.len(), depth <= 64
    ensures *final(cursor) <= tokens.len(), term.is_some() ==> *final(cursor) > *old(cursor),
        term.is_some() ==> depth + exec_term_depth(term.unwrap()) < 64
    decreases 64 - depth
{
    if depth >= 64 { return None; }
    let Some(tag) = wire_number(tokens, cursor) else { return None; };
    let Some(symbol) = wire_number(tokens, cursor) else { return None; };
    match tag {
        0 => Some(ExecTerm::Var(symbol)),
        1 => Some(ExecTerm::Const(symbol)),
        2 => match wire_term(tokens, cursor, depth + 1) {
            Some(child) => Some(ExecTerm::App1(symbol, Box::new(child))), None => None,
        },
        3 => match wire_term(tokens, cursor, depth + 1) {
            Some(left) => match wire_term(tokens, cursor, depth + 1) {
                Some(right) => Some(ExecTerm::App2(symbol, Box::new(left), Box::new(right))),
                None => None,
            }, None => None,
        },
        _ => None,
    }
}

fn wire_clause(tokens: &Vec<u64>, cursor: &mut usize) -> (clause: Option<ExecClause>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        clause.is_some() ==> clause.unwrap().literals@.len() <= 64,
        clause.is_some() ==> forall|i: int| 0 <= i < clause.unwrap().literals@.len()
            ==> #[trigger] exec_atom_depth_below(clause.unwrap().literals@[i].atom, 64)
{
    let Some(count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut i: usize = 0;
    while i < count
        invariant i <= count, literals@.len() == i, *cursor <= tokens.len(),
            forall|j: int| 0 <= j < i ==> exec_atom_depth_below(literals@[j].atom, 64)
        decreases count - i
    {
        let Some(polarity) = wire_number(tokens, cursor) else { return None; };
        let positive = match polarity { 0 => false, 1 => true, _ => return None };
        let Some(tag) = wire_number(tokens, cursor) else { return None; };
        let atom = match tag {
            0 => match wire_number(tokens, cursor) { Some(p) => ExecAtom::Pred0(p), None => return None },
            1 => {
                let Some(p) = wire_number(tokens, cursor) else { return None; };
                let Some(arg) = wire_term(tokens, cursor, 0) else { return None; };
                ExecAtom::Pred1(p, Box::new(arg))
            },
            2 => {
                let Some(p) = wire_number(tokens, cursor) else { return None; };
                let Some(a) = wire_term(tokens, cursor, 0) else { return None; };
                let Some(b) = wire_term(tokens, cursor, 0) else { return None; };
                ExecAtom::Pred2(p, Box::new(a), Box::new(b))
            },
            3 => {
                let Some(a) = wire_term(tokens, cursor, 0) else { return None; };
                let Some(b) = wire_term(tokens, cursor, 0) else { return None; };
                ExecAtom::Eq(a, b)
            },
            _ => return None,
        };
        literals.push(ExecLiteral { positive, atom });
        i += 1;
    }
    Some(ExecClause { literals })
}

fn wire_bindings(tokens: &Vec<u64>, cursor: &mut usize) -> (bindings: Option<Vec<ExecBinding>>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        bindings.is_some() ==> bindings.unwrap()@.len() <= 256
{
    let Some(count) = wire_count(tokens, cursor, 256) else { return None; };
    let mut bindings: Vec<ExecBinding> = Vec::new();
    let mut i: usize = 0;
    while i < count
        invariant i <= count, bindings@.len() == i, *cursor <= tokens.len()
        decreases count - i
    {
        let Some(variable) = wire_number(tokens, cursor) else { return None; };
        let Some(replacement) = wire_term(tokens, cursor, 0) else { return None; };
        bindings.push(ExecBinding { variable, replacement });
        i += 1;
    }
    Some(bindings)
}

fn wire_path(tokens: &Vec<u64>, cursor: &mut usize) -> (path: Option<Vec<u64>>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(), path.is_some() ==> path.unwrap()@.len() <= 64
{
    let Some(count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut path: Vec<u64> = Vec::new();
    let mut i: usize = 0;
    while i < count
        invariant i <= count, path@.len() == i, *cursor <= tokens.len()
        decreases count - i
    {
        let Some(child) = wire_number(tokens, cursor) else { return None; };
        path.push(child);
        i += 1;
    }
    Some(path)
}

fn wire_indices(tokens: &Vec<u64>, cursor: &mut usize)
    -> (indices: Option<Vec<usize>>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        indices.is_some() ==> indices.unwrap()@.len() <= 64,
        indices.is_some() ==> forall|i: int| 0 <= i < indices.unwrap()@.len()
            ==> indices.unwrap()@[i] <= 63,
{
    let Some(count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut indices: Vec<usize> = Vec::new();
    let mut i: usize = 0;
    while i < count
        invariant i <= count, indices@.len() == i, *cursor <= tokens.len(),
            count <= 64,
            forall|j: int| 0 <= j < indices@.len() ==> indices@[j] <= 63,
        decreases count - i
    {
        let Some(index) = wire_count(tokens, cursor, 63) else { return None; };
        indices.push(index);
        i += 1;
    }
    Some(indices)
}

fn wire_variable_swaps(tokens: &Vec<u64>, cursor: &mut usize)
    -> (swaps: Option<Vec<(u64, u64)>>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        swaps.is_some() ==> swaps.unwrap()@.len() <= MAX_ALPHA_RENAMING_SWAPS
{
    let Some(count) = wire_count(tokens, cursor, MAX_ALPHA_RENAMING_SWAPS) else {
        return None;
    };
    let mut swaps: Vec<(u64, u64)> = Vec::new();
    let mut i: usize = 0;
    while i < count
        invariant i <= count,
            swaps@.len() == i,
            count <= MAX_ALPHA_RENAMING_SWAPS,
            *cursor <= tokens.len(),
        decreases count - i
    {
        let Some(left) = wire_number(tokens, cursor) else { return None; };
        let Some(right) = wire_number(tokens, cursor) else { return None; };
        swaps.push((left, right));
        i += 1;
    }
    Some(swaps)
}

fn wire_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<SuperpositionCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(source) = wire_clause(tokens, cursor) else { return None; };
    let Some(target) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(source_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(target_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(si) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(ti) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(slot) = wire_number(tokens, cursor) else { return None; };
    let Some(path) = wire_path(tokens, cursor) else { return None; };
    let Some(fresh_path) = wire_path(tokens, cursor) else { return None; };
    Some(SuperpositionCertificate { source, target, conclusion, source_freshening,
        target_freshening, unifier, source_equality_index: si, target_literal_index: ti,
        target_argument_slot: slot, target_path: path, fresh_target_path: fresh_path })
}

fn wire_first_order_resolution_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<FirstOrderResolutionCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(left) = wire_clause(tokens, cursor) else { return None; };
    let Some(right) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(left_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(right_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(lp) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(rp) = wire_count(tokens, cursor, 63) else { return None; };
    Some(FirstOrderResolutionCertificate { left, right, left_freshening,
        right_freshening, unifier, left_pivot: lp, right_pivot: rp, conclusion })
}

fn wire_equality_resolution_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<EqualityResolutionCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(clause) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(pivot) = wire_count(tokens, cursor, 63) else { return None; };
    Some(EqualityResolutionCertificate { clause, pivot, unifier, conclusion })
}

fn wire_clause_factoring_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<ClauseFactoringCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(clause) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(first) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(second) = wire_count(tokens, cursor, 63) else { return None; };
    Some(ClauseFactoringCertificate { clause, first, second, unifier, conclusion })
}

fn wire_equality_factoring_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<EqualityFactoringCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(clause) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(first) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(second) = wire_count(tokens, cursor, 63) else { return None; };
    Some(EqualityFactoringCertificate { clause, first, second, unifier, conclusion })
}

fn wire_subsumption_resolution_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<SubsumptionResolutionCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(target) = wire_clause(tokens, cursor) else { return None; };
    let Some(active) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(active_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(target_pivot) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(active_pivot) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(matches_count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut matches = Vec::new();
    let mut i: usize = 0;
    while i < matches_count
        invariant i <= matches_count, matches@.len() == i, *cursor <= tokens.len()
        decreases matches_count - i
    {
        let Some(idx) = wire_count(tokens, cursor, 63) else { return None; };
        matches.push(idx);
        i += 1;
    }
    Some(SubsumptionResolutionCertificate {
        target,
        active,
        target_pivot,
        active_pivot,
        active_freshening,
        unifier,
        matches,
        conclusion,
    })
}

fn wire_weakening_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<WeakeningCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(parent) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(inclusions_count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut inclusions = Vec::new();
    let mut i: usize = 0;
    while i < inclusions_count
        invariant i <= inclusions_count, inclusions@.len() == i, *cursor <= tokens.len()
        decreases inclusions_count - i
    {
        let Some(idx) = wire_count(tokens, cursor, 63) else { return None; };
        inclusions.push(idx);
        i += 1;
    }
    Some(WeakeningCertificate { parent, inclusions, conclusion })
}

fn wire_demodulation_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<DemodulationCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(target) = wire_clause(tokens, cursor) else { return None; };
    let Some(equality) = wire_clause(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(equality_freshening) = wire_bindings(tokens, cursor) else { return None; };
    let Some(unifier) = wire_bindings(tokens, cursor) else { return None; };
    let Some(ti) = wire_count(tokens, cursor, 63) else { return None; };
    let Some(slot) = wire_number(tokens, cursor) else { return None; };
    let Some(raw_path) = wire_path(tokens, cursor) else { return None; };
    let Some(fresh_path) = wire_path(tokens, cursor) else { return None; };
    let Some(rev) = wire_count(tokens, cursor, 1) else { return None; };
    let reversed = rev == 1;
    Some(DemodulationCertificate {
        target,
        equality,
        equality_freshening,
        unifier,
        target_literal_index: ti,
        target_argument_slot: slot,
        raw_target_path: raw_path,
        fresh_target_path: fresh_path,
        reversed,
        conclusion,
    })
}

fn wire_instantiation_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<InstantiationCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(parent) = wire_clause(tokens, cursor) else { return None; };
    let Some(substitution) = wire_bindings(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    Some(InstantiationCertificate { parent, substitution, conclusion })
}

fn wire_condensation_certificate(tokens: &Vec<u64>, cursor: &mut usize)
    -> (certificate: Option<CondensationCertificate>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len()
{
    let Some(parent) = wire_clause(tokens, cursor) else { return None; };
    let Some(substitution) = wire_bindings(tokens, cursor) else { return None; };
    let Some(conclusion) = wire_clause(tokens, cursor) else { return None; };
    let Some(inclusions_count) = wire_count(tokens, cursor, 64) else { return None; };
    let mut inclusions = Vec::new();
    let mut i: usize = 0;
    while i < inclusions_count
        invariant i <= inclusions_count, inclusions@.len() == i, *cursor <= tokens.len()
        decreases inclusions_count - i
    {
        let Some(idx) = wire_count(tokens, cursor, 63) else { return None; };
        inclusions.push(idx);
        i += 1;
    }
    Some(CondensationCertificate { parent, substitution, inclusions, conclusion })
}

fn wire_dag(tokens: &Vec<u64>, cursor: &mut usize) -> (dag: Option<ProofDag>)
    requires *old(cursor) <= tokens.len()
    ensures *final(cursor) <= tokens.len(),
        dag.is_some() ==> dag.unwrap().nodes@.len() <= 512,
        dag.is_some() ==> dag.unwrap().input_clauses@.len() <= 512,
        dag.is_some() ==> dag.unwrap().root <= 511,
        dag.is_some() ==> forall|i: int| 0 <= i < dag.unwrap().nodes@.len()
            ==> dag.unwrap().nodes@[i].parents@.len() <= 2,
        dag.is_some() ==> forall|i: int, j: int| 0 <= i < dag.unwrap().nodes@.len()
            && 0 <= j < dag.unwrap().nodes@[i].parents@.len()
            ==> dag.unwrap().nodes@[i].parents@[j] <= 511
{
    let Some(count) = wire_count(tokens, cursor, 512) else { return None; };
    let Some(root) = wire_count(tokens, cursor, 511) else { return None; };
    let Some(input_count) = wire_count(tokens, cursor, 512) else { return None; };
    let mut inputs: Vec<ExecClause> = Vec::new();
    let mut i: usize = 0;
    while i < input_count
        invariant i <= input_count, inputs@.len() == i, *cursor <= tokens.len()
        decreases input_count - i
    {
        let Some(c) = wire_clause(tokens, cursor) else { return None; };
        inputs.push(c); i += 1;
    }
    let mut nodes: Vec<ProofNode> = Vec::new();
    let mut n: usize = 0;
    while n < count
        invariant n <= count, nodes@.len() == n, *cursor <= tokens.len(),
            forall|j: int| 0 <= j < n ==> nodes@[j].parents@.len() <= 2,
            forall|j: int, k: int| 0 <= j < n && 0 <= k < nodes@[j].parents@.len()
                ==> nodes@[j].parents@[k] <= 511
        decreases count - n
    {
        let Some(id) = wire_number(tokens, cursor) else { return None; };
        let Some(clause) = wire_clause(tokens, cursor) else { return None; };
        let Some(tag) = wire_number(tokens, cursor) else { return None; };
        let Some(parent_count) = wire_count(tokens, cursor, 2) else { return None; };
        let mut parents: Vec<usize> = Vec::new();
        let mut p: usize = 0;
        while p < parent_count
            invariant p <= parent_count, parents@.len() == p, *cursor <= tokens.len(),
                forall|j: int| 0 <= j < p ==> parents@[j] <= 511
            decreases parent_count - p
        {
            let Some(parent) = wire_count(tokens, cursor, 511) else { return None; };
            parents.push(parent); p += 1;
        }
        let (kind, step, res_step, eq_step, fact_step, eq_fact_step, sub_step, weaken_step, demod_step, inst_step, cond_step) = match tag {
            0 => (ProofNodeKind::Input, None, None, None, None, None, None, None, None, None, None),
            1 => {
                let Some(c) = wire_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Superposition, Some(c), None, None, None, None, None, None, None, None, None)
            },
            2 => {
                let Some(lp) = wire_count(tokens, cursor, 63) else { return None; };
                let Some(rp) = wire_count(tokens, cursor, 63) else { return None; };
                (ProofNodeKind::Resolution(lp, rp), None, None, None, None, None, None, None, None, None, None)
            },
            3 => {
                let Some(lp) = wire_count(tokens, cursor, 63) else { return None; };
                let Some(rp) = wire_count(tokens, cursor, 63) else { return None; };
                (ProofNodeKind::ExactResolution(lp, rp), None, None, None, None, None, None, None, None, None, None)
            },
            4 => {
                let Some(c) = wire_first_order_resolution_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::FirstOrderResolution, None, Some(c), None, None, None, None, None, None, None, None)
            },
            5 => {
                let Some(c) = wire_equality_resolution_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::EqualityResolution, None, None, Some(c), None, None, None, None, None, None, None)
            },
            6 => {
                let Some(c) = wire_clause_factoring_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Factoring, None, None, None, Some(c), None, None, None, None, None, None)
            },
            7 => {
                let Some(c) = wire_equality_factoring_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::EqualityFactoring, None, None, None, None, Some(c), None, None, None, None, None)
            },
            8 => {
                let Some(c) = wire_subsumption_resolution_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::SubsumptionResolution, None, None, None, None, None, Some(c), None, None, None, None)
            },
            9 => {
                let Some(c) = wire_weakening_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Weakening, None, None, None, None, None, None, Some(c), None, None, None)
            },
            10 => {
                let Some(c) = wire_demodulation_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Demodulation, None, None, None, None, None, None, None, Some(c), None, None)
            },
            11 => {
                let Some(c) = wire_instantiation_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Instantiation, None, None, None, None, None, None, None, None, Some(c), None)
            },
            12 => {
                let Some(c) = wire_condensation_certificate(tokens, cursor) else { return None; };
                (ProofNodeKind::Condensation, None, None, None, None, None, None, None, None, None, Some(c))
            },
            13 => (ProofNodeKind::Reflexivity, None, None, None, None, None, None, None, None, None, None),
            14 => (ProofNodeKind::Transitivity, None, None, None, None, None, None, None, None, None, None),
            15 => (ProofNodeKind::Symmetry, None, None, None, None, None, None, None, None, None, None),
            16 => (ProofNodeKind::ExcludedMiddle, None, None, None, None, None, None, None, None, None, None),
            17 => (ProofNodeKind::Congruence, None, None, None, None, None, None, None, None, None, None),
            18 => (ProofNodeKind::Tautology, None, None, None, None, None, None, None, None, None, None),
            19 => {
                let Some(order) = wire_indices(tokens, cursor) else { return None; };
                let Some(inverse) = wire_indices(tokens, cursor) else { return None; };
                (ProofNodeKind::LiteralPermutation(order, inverse),
                    None, None, None, None, None, None, None, None, None, None)
            },
            20 => {
                let Some(swaps) = wire_variable_swaps(tokens, cursor) else { return None; };
                let Some(order) = wire_indices(tokens, cursor) else { return None; };
                let Some(inverse) = wire_indices(tokens, cursor) else { return None; };
                (ProofNodeKind::AlphaPermutation(swaps, order, inverse),
                    None, None, None, None, None, None, None, None, None, None)
            },
            21 => {
                let Some(index) = wire_count(tokens, cursor, 511) else { return None; };
                (ProofNodeKind::IndexedInput(index),
                    None, None, None, None, None, None, None, None, None, None)
            },
            _ => return None,
        };
        nodes.push(ProofNode { id, clause, kind, parents, step, res_step, eq_step, fact_step, eq_fact_step, sub_step, weaken_step, demod_step, inst_step, cond_step }); n += 1;
    }
    Some(ProofDag { nodes, input_clauses: inputs, root })
}

fn check_wire_tokens<D>(tokens: &Vec<u64>) -> (response: u64)
    ensures response <= 4
{
    let mut cursor: usize = 0;
    let Some(version) = wire_number(tokens, &mut cursor) else { return 4; };
    if version != 1 { return 4; }
    let Some(command) = wire_number(tokens, &mut cursor) else { return 4; };
    let Some(work) = wire_count(tokens, &mut cursor, 10_000_000) else { return 4; };
    let response = match command {
        0 => 0,
        1 => {
            let Some(c) = wire_certificate(tokens, &mut cursor) else { return 4; };
            if check_superposition_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        2 => {
            let Some(dag) = wire_dag(tokens, &mut cursor) else { return 4; };
            match certify_dag::<D>(&dag, 512, work) {
                DagVerdict::Certified => 2,
                DagVerdict::Rejected => 3,
                _ => 4,
            }
        },
        3 => {
            let Some(c) = wire_first_order_resolution_certificate(tokens, &mut cursor) else { return 4; };
            if check_first_order_resolution_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        4 => {
            let Some(c) = wire_equality_resolution_certificate(tokens, &mut cursor) else { return 4; };
            if check_equality_resolution_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        5 => {
            let Some(c) = wire_clause_factoring_certificate(tokens, &mut cursor) else { return 4; };
            if check_clause_factoring_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        6 => {
            let Some(c) = wire_equality_factoring_certificate(tokens, &mut cursor) else { return 4; };
            if check_equality_factoring_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        7 => {
            let Some(c) = wire_subsumption_resolution_certificate(tokens, &mut cursor) else { return 4; };
            if check_subsumption_resolution_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        8 => {
            let Some(c) = wire_weakening_certificate(tokens, &mut cursor) else { return 4; };
            if check_weakening_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        9 => {
            let Some(c) = wire_demodulation_certificate(tokens, &mut cursor) else { return 4; };
            if check_demodulation_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        10 => {
            let Some(c) = wire_instantiation_certificate(tokens, &mut cursor) else { return 4; };
            if check_instantiation_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        11 => {
            let Some(c) = wire_condensation_certificate(tokens, &mut cursor) else { return 4; };
            if check_condensation_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        12 => {
            let Some(c) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_reflexivity_and_replay::<D>(&c, work) { 1 } else { 4 }
        },
        13 => {
            let Some(left) = wire_clause(tokens, &mut cursor) else { return 4; };
            let Some(right) = wire_clause(tokens, &mut cursor) else { return 4; };
            let Some(concl) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_transitivity_and_replay::<D>(&left, &right, &concl, work) { 1 } else { 4 }
        },
        14 => {
            let Some(parent) = wire_clause(tokens, &mut cursor) else { return 4; };
            let Some(concl) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_symmetry_and_replay::<D>(&parent, &concl, work) { 1 } else { 4 }
        },
        15 => {
            let Some(concl) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_excluded_middle_and_replay::<D>(&concl, work) { 1 } else { 4 }
        },
        16 => {
            let Some(parent) = wire_clause(tokens, &mut cursor) else { return 4; };
            let Some(concl) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_congruence_and_replay::<D>(&parent, &concl, work) { 1 } else { 4 }
        },
        17 => {
            let Some(concl) = wire_clause(tokens, &mut cursor) else { return 4; };
            if check_tautology_and_replay::<D>(&concl, work) { 1 } else { 4 }
        },
        _ => return 4,
    };
    if cursor != tokens.len() { return 4; }
    response
}

fn wire_is_space(byte: u8) -> (space: bool)
    ensures space == (byte == 32 || byte == 9 || byte == 10 || byte == 11 || byte == 12 || byte == 13)
{
    byte == 32 || byte == 9 || byte == 10 || byte == 11 || byte == 12 || byte == 13
}

fn wire_decimal_append(value: u64, digit: u64) -> (next: Option<u64>)
    requires digit < 10
    ensures next.is_some() ==> next.unwrap() as int == value as int * 10 + digit as int
{
    let Some(times_ten) = value.checked_mul(10) else { return None; };
    let Some(next) = times_ten.checked_add(digit) else { return None; };
    Some(next)
}

spec fn is_ascii_digit(byte: u8) -> bool {
    48 <= byte <= 57
}

spec fn decimal_digit_value(byte: u8) -> int {
    (byte - 48) as int
}

spec fn decimal_digits_value(bytes: Seq<u8>) -> int
    decreases bytes.len()
{
    if bytes.len() == 0 {
        0
    } else {
        decimal_digits_value(bytes.subrange(0, bytes.len() - 1 as int)) * 10
            + decimal_digit_value(bytes[bytes.len() - 1 as int])
    }
}

spec fn all_ascii_digits(bytes: Seq<u8>) -> bool {
    forall|i: int| 0 <= i < bytes.len() ==> is_ascii_digit(bytes[i])
}

spec fn wire_tokens_span_correspondence(
    bytes: Seq<u8>,
    tokens: Seq<u64>,
    spans: Seq<(usize, usize)>,
) -> bool {
    &&& spans.len() == tokens.len()
    &&& forall|i: int| #![trigger spans[i]] 0 <= i < spans.len() ==> {
        &&& spans[i].0 < spans[i].1 <= bytes.len()
        &&& all_ascii_digits(bytes.subrange(spans[i].0 as int, spans[i].1 as int))
        &&& tokens[i] as int == decimal_digits_value(
            bytes.subrange(spans[i].0 as int, spans[i].1 as int))
    }
}

proof fn lemma_decimal_digits_value_append(prefix: Seq<u8>, d: u8)
    ensures decimal_digits_value(prefix.push(d))
        == decimal_digits_value(prefix) * 10 + decimal_digit_value(d)
{
    let combined = prefix.push(d);
    assert(combined.subrange(0, combined.len() - 1 as int) =~= prefix);
}

proof fn lemma_all_ascii_digits_append(prefix: Seq<u8>, d: u8)
    requires all_ascii_digits(prefix), is_ascii_digit(d)
    ensures all_ascii_digits(prefix.push(d))
{
    let combined = prefix.push(d);
    assert forall|i: int| 0 <= i < combined.len() implies is_ascii_digit(combined[i]) by {
        if i < prefix.len() {
            assert(combined[i] == prefix[i]);
        }
    }
}

proof fn lemma_subrange_extend_one(bytes: Seq<u8>, start: int, end: int)
    requires 0 <= start <= end < bytes.len()
    ensures bytes.subrange(start, end + 1) =~= bytes.subrange(start, end).push(bytes[end])
{
}

// Verified ASCII whitespace/decimal-u64 tokenizer. UTF-8 is unnecessary for
// this numeric protocol: every non-ASCII byte is rejected as a malformed token.
fn wire_tokenize(bytes: &Vec<u8>) -> (tokens: Option<Vec<u64>>)
    ensures
        tokens.is_some() ==> tokens.unwrap()@.len() <= 500_000,
        tokens.is_some() ==> exists|spans: Seq<(usize, usize)>|
            #![trigger wire_tokens_span_correspondence(bytes@, tokens.unwrap()@, spans)]
            wire_tokens_span_correspondence(bytes@, tokens.unwrap()@, spans),
{
    if bytes.len() > 4 * 1024 * 1024 { return None; }
    let mut tokens: Vec<u64> = Vec::new();
    let mut cursor: usize = 0;
    let mut value: u64 = 0;
    let mut in_token = false;
    let mut token_start: usize = 0;
    let mut spans: Ghost<Seq<(usize, usize)>> = Ghost(Seq::empty());
    while cursor < bytes.len()
        invariant
            cursor <= bytes.len(),
            tokens@.len() <= 500_000,
            tokens@.len() == spans@.len(),
            forall|i: int| #![trigger spans@[i]]
                0 <= i < spans@.len() ==> {
                    &&& spans@[i].0 < spans@[i].1 <= cursor
                    &&& all_ascii_digits(bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
                    &&& tokens@[i] as int == decimal_digits_value(
                        bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
                },
            in_token ==> {
                &&& token_start < cursor
                &&& all_ascii_digits(bytes@.subrange(token_start as int, cursor as int))
                &&& value as int == decimal_digits_value(
                    bytes@.subrange(token_start as int, cursor as int))
            },
        decreases bytes.len() - cursor
    {
        let byte = bytes[cursor];
        if wire_is_space(byte) {
            if in_token {
                if tokens.len() >= 500_000 { return None; }
                tokens.push(value);
                let ghost old_spans = spans@;
                let ghost old_tokens = tokens@;
                spans = Ghost(spans@.push((token_start, cursor)));
                proof {
                    let last = (spans@.len() - 1) as int;
                    assert(spans@[last] == (token_start, cursor));
                    assert(tokens@[last] == value);
                    assert forall|i: int| 0 <= i < spans@.len() implies {
                        &&& spans@[i].0 < spans@[i].1 <= (cursor + 1)
                        &&& all_ascii_digits(bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
                        &&& tokens@[i] as int == decimal_digits_value(
                            bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
                    } by {
                        if i < last {
                            assert(spans@[i] == old_spans[i]);
                            assert(tokens@[i] == old_tokens[i]);
                        }
                    }
                }
                value = 0;
                in_token = false;
            }
        } else {
            if byte < 48 || byte > 57 { return None; }
            let digit = (byte - 48) as u64;
            if in_token {
                let Some(next) = wire_decimal_append(value, digit) else { return None; };
                proof {
                    lemma_subrange_extend_one(bytes@, token_start as int, cursor as int);
                    lemma_decimal_digits_value_append(
                        bytes@.subrange(token_start as int, cursor as int), byte);
                    lemma_all_ascii_digits_append(
                        bytes@.subrange(token_start as int, cursor as int), byte);
                    assert(token_start < cursor + 1);
                    assert(next as int == decimal_digits_value(
                        bytes@.subrange(token_start as int, (cursor + 1) as int)));
                    assert(all_ascii_digits(
                        bytes@.subrange(token_start as int, (cursor + 1) as int)));
                }
                value = next;
            } else {
                let Some(next) = wire_decimal_append(0, digit) else { return None; };
                token_start = cursor;
                in_token = true;
                proof {
                    assert(bytes@.subrange(cursor as int, cursor as int) =~= Seq::empty());
                    lemma_subrange_extend_one(bytes@, cursor as int, cursor as int);
                    lemma_decimal_digits_value_append(Seq::empty(), byte);
                    assert(all_ascii_digits(bytes@.subrange(cursor as int, cursor as int + 1)));
                    assert(cursor < cursor + 1);
                    assert(next as int == decimal_digits_value(
                        bytes@.subrange(cursor as int, (cursor + 1) as int)));
                }
                value = next;
            }
        }
        cursor += 1;
    }
    if in_token {
        if tokens.len() >= 500_000 { return None; }
        tokens.push(value);
        let ghost old_spans = spans@;
        let ghost old_tokens = tokens@;
        spans = Ghost(spans@.push((token_start, cursor)));
        proof {
            let last = (spans@.len() - 1) as int;
            assert(spans@[last] == (token_start, cursor));
            assert(tokens@[last] == value);
            assert forall|i: int| #![trigger spans@[i]] 0 <= i < spans@.len() implies {
                &&& spans@[i].0 < spans@[i].1 <= cursor
                &&& all_ascii_digits(bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
                &&& tokens@[i] as int == decimal_digits_value(
                    bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
            } by {
                if i < last {
                    assert(spans@[i] == old_spans[i]);
                    assert(tokens@[i] == old_tokens[i]);
                }
            }
        }
    }
    let res = Some(tokens);
    proof {
        assert forall|i: int| #![trigger spans@[i]] 0 <= i < spans@.len() implies {
            &&& spans@[i].0 < spans@[i].1 <= bytes@.len()
            &&& all_ascii_digits(bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
            &&& tokens@[i] as int == decimal_digits_value(
                bytes@.subrange(spans@[i].0 as int, spans@[i].1 as int))
        } by {
            assert(spans@[i].1 <= cursor);
        }
        assert(res.unwrap()@ =~= tokens@);
        assert(wire_tokens_span_correspondence(bytes@, res.unwrap()@, spans@));
    }
    res
}

fn wire_dispatch_regressions<D>() -> bool {
    let ready = vec![1u64, 0, 0];
    let wrong_version = vec![2u64, 0, 0];
    let unknown_command = vec![1u64, 9, 0];
    let truncated = vec![1u64, 2];
    let trailing = vec![1u64, 0, 0, 7];
    let decimal = wire_tokenize(&vec![49u8, 32, 50, 32, 48]);
    let attached = wire_tokenize(&vec![49u8, 32, 49, 50, 51]);
    let whitespace = wire_tokenize(&vec![49u8, 9, 10, 50]);
    let decimal_ok = match decimal {
        Some(tokens) => tokens.len() == 3 && tokens[0] == 1 && tokens[1] == 2 && tokens[2] == 0,
        None => false,
    };
    let attached_ok = match attached {
        Some(tokens) => tokens.len() == 2 && tokens[0] == 1 && tokens[1] == 123,
        None => false,
    };
    let whitespace_ok = match whitespace {
        Some(tokens) => tokens.len() == 2 && tokens[0] == 1 && tokens[1] == 2,
        None => false,
    };
    let empty: Vec<u8> = Vec::new();
    let spaces = vec![32u8, 9, 10, 13, 12, 11];
    let mut permutation_dag = vec![
        1u64, 2, 1_000_000, 7, 6, 3,
        // Supplied clauses: p1 | p1 | p2, ~p2, ~p1.
        3, 1, 0, 1, 1, 0, 1, 1, 0, 2,
        1, 0, 0, 2,
        1, 0, 0, 1,
        // Input nodes.
        1, 3, 1, 0, 1, 1, 0, 1, 1, 0, 2, 0, 0,
        2, 1, 0, 0, 2, 0, 0,
        3, 1, 0, 0, 1, 0, 0,
        // Kind 19: p2 | p1 | p1, with forward and inverse witnesses.
        4, 3, 1, 0, 2, 1, 0, 1, 1, 0, 1, 19, 1, 0,
        3, 2, 0, 1, 3, 1, 2, 0,
        // Resolve p2, then duplicate p1, then close the empty root.
        5, 2, 1, 0, 1, 1, 0, 1, 3, 2, 3, 1, 0, 0,
        6, 1, 1, 0, 1, 3, 2, 4, 2, 0, 0,
        7, 0, 3, 2, 5, 2, 0, 0,
    ];
    let mut bad_permutation_order = permutation_dag.clone();
    // The first forward index in node 3 (zero-based position 66).
    bad_permutation_order[66] = 0;
    let mut bad_permutation_inverse = permutation_dag.clone();
    // The first inverse index in node 3 (zero-based position 70).
    bad_permutation_inverse[70] = 0;
    let mut out_of_range_permutation = permutation_dag.clone();
    out_of_range_permutation[66] = 64;
    let mut no_permutation_work = permutation_dag.clone();
    no_permutation_work[2] = 0;
    check_wire_tokens::<D>(&ready) == 0
        && check_wire_tokens::<D>(&wrong_version) == 4
        && check_wire_tokens::<D>(&unknown_command) == 4
        && check_wire_tokens::<D>(&truncated) == 4
        && check_wire_tokens::<D>(&trailing) == 4
        && decimal_ok && attached_ok && whitespace_ok
        && wire_tokenize(&vec![49u8, 46, 50]).is_none()
        && wire_tokenize(&vec![45u8, 49]).is_none()
        && wire_tokenize(&vec![49u8, 32, 255]).is_none()
        && wire_tokenize(&vec![49u8; 21]).is_none()
        && wire_tokenize(&vec![50u8; 20]).is_none()
        && match wire_tokenize(&empty) { Some(tokens) => tokens.len() == 0, None => false }
        && match wire_tokenize(&spaces) { Some(tokens) => tokens.len() == 0, None => false }
        && check_wire_tokens::<D>(&permutation_dag) == 2
        && check_wire_tokens::<D>(&bad_permutation_order) == 3
        && check_wire_tokens::<D>(&bad_permutation_inverse) == 3
        && check_wire_tokens::<D>(&out_of_range_permutation) == 4
        && check_wire_tokens::<D>(&no_permutation_work) == 4
        && alpha_wire_dispatch_status::<D>() == 0
        && indexed_input_wire_examples::<D>()
}

fn indexed_input_wire_examples<D>() -> bool {
    let request = vec![
        1u64, 2, 10_000, 3, 2, 2,
        1, 1, 0, 1, // p
        1, 0, 0, 1, // ~p
        1, 1, 1, 0, 1, 21, 0, 0, // p at index 0
        2, 1, 0, 0, 1, 21, 0, 1, // ~p at index 1
        3, 0, 3, 2, 0, 1, 0, 0, // exact resolution
    ];
    let mut wrong_index = request.clone();
    wrong_index[21] = 1; // p is present, but not at the claimed index
    let mut missing_index = request.clone();
    missing_index[21] = 2;
    let mut oversized_index = request.clone();
    oversized_index[21] = 512;
    check_wire_tokens::<D>(&request) == 2
        && check_wire_tokens::<D>(&wrong_index) == 3
        && check_wire_tokens::<D>(&missing_index) == 3
        && check_wire_tokens::<D>(&oversized_index) == 4
}

fn alpha_wire_dispatch_status<D>() -> (status: u64) {
    let alpha_permutation_dag = vec![
        1u64, 2, 1_000_000, 8, 7, 4,
        // Supplied clauses: p1(X) | p2(Y) | p3(Z), ~p3(X), ~p1(Y), ~p2(Z).
        3, 1, 1, 1, 0, 1, 1, 1, 2, 0, 2, 1, 1, 3, 0, 3,
        1, 0, 1, 3, 0, 1,
        1, 0, 1, 1, 0, 2,
        1, 0, 1, 2, 0, 3,
        // Input nodes.
        1, 3, 1, 1, 1, 0, 1, 1, 1, 2, 0, 2, 1, 1, 3, 0, 3, 0, 0,
        2, 1, 0, 1, 3, 0, 1, 0, 0,
        3, 1, 0, 1, 1, 0, 2, 0, 0,
        4, 1, 0, 1, 2, 0, 3, 0, 0,
        // Kind 20: alpha-renamed and reordered clause, with a witnessed 3-cycle.
        5, 3, 1, 1, 3, 0, 1, 1, 1, 1, 0, 2, 1, 1, 2, 0, 3,
        20, 1, 0, 2, 2, 3, 1, 2, 3, 2, 0, 1, 3, 1, 2, 0,
        // Resolve p3, then p1, then close the empty root.
        6, 2, 1, 1, 1, 0, 2, 1, 1, 2, 0, 3, 3, 2, 4, 1, 0, 0,
        7, 1, 1, 1, 2, 0, 3, 3, 2, 5, 2, 0, 0,
        8, 0, 3, 2, 6, 3, 0, 0,
    ];
    let mut bad_alpha_swap = alpha_permutation_dag.clone();
    bad_alpha_swap[108] = 4;
    let mut bad_alpha_order = alpha_permutation_dag.clone();
    bad_alpha_order[112] = 0;
    let mut bad_alpha_inverse = alpha_permutation_dag.clone();
    bad_alpha_inverse[116] = 0;
    let mut excessive_alpha_swaps = alpha_permutation_dag.clone();
    excessive_alpha_swaps[106] = 513;
    let mut no_alpha_work = alpha_permutation_dag.clone();
    no_alpha_work[2] = 0;
    let positive_result = check_wire_tokens::<D>(&alpha_permutation_dag);
    if positive_result != 2 {
        let mut cursor: usize = 0;
        if wire_number(&alpha_permutation_dag, &mut cursor).is_none()
            || wire_number(&alpha_permutation_dag, &mut cursor).is_none()
            || wire_number(&alpha_permutation_dag, &mut cursor).is_none()
        {
            return 10;
        }
        let Some(dag) = wire_dag(&alpha_permutation_dag, &mut cursor) else {
            return 11;
        };
        if cursor != alpha_permutation_dag.len() {
            return 12;
        }
        if check_dag_structure(&dag, 512, 1_000_000) == DagVerdict::Rejected {
            return 13;
        }
        let mut node_index: usize = 0;
        while node_index < dag.nodes.len()
            invariant node_index <= dag.nodes.len(),
            decreases dag.nodes.len() - node_index
        {
            if !validate_dag_node::<D>(&dag, node_index, 1_000_000) {
                if node_index >= 512 {
                    return 999;
                }
                return 100 + node_index as u64;
            }
            node_index += 1;
        }
        let certification = certify_dag::<D>(&dag, 512, 1_000_000);
        return match certification {
            DagVerdict::Certified => 200,
            DagVerdict::Rejected => 201,
            DagVerdict::Inconclusive => 202,
            DagVerdict::Unknown => 203,
        };
    }
    if check_wire_tokens::<D>(&bad_alpha_swap) != 3 {
        return 2;
    }
    if check_wire_tokens::<D>(&bad_alpha_order) != 3 {
        return 3;
    }
    if check_wire_tokens::<D>(&bad_alpha_inverse) != 3 {
        return 4;
    }
    if check_wire_tokens::<D>(&excessive_alpha_swaps) != 4 {
        return 5;
    }
    if check_wire_tokens::<D>(&no_alpha_work) != 4 {
        return 6;
    }
    0
}

fn wire_tokenizer_boundary_regression() -> bool {
    let maximum_u64 = vec![49u8, 56, 52, 52, 54, 55, 52, 52, 48, 55, 51, 55, 48,
        57, 53, 53, 49, 54, 49, 53];
    let max_value_ok = match wire_tokenize(&maximum_u64) {
        Some(tokens) => tokens.len() == 1 && tokens[0] == u64::MAX,
        None => false,
    };
    let mut max_tokens: Vec<u8> = Vec::new();
    let mut i: usize = 0;
    while i < 500_000
        invariant i <= 500_000,
            max_tokens@.len() == i * 2,
        decreases 500_000 - i
    {
        max_tokens.push(48u8);
        max_tokens.push(32u8);
        i += 1;
    }
    let exact_count_ok = match wire_tokenize(&max_tokens) {
        Some(tokens) => tokens.len() == 500_000 && tokens[0] == 0
            && tokens[499_999] == 0,
        None => false,
    };
    // Check both shortest/longest encodings of zero and leading-zero decimal
    // forms. These are regression examples; semantic byte-span correspondence
    // remains a separate quantified proof obligation.
    let zeros = wire_tokenize(&vec![48u8, 32, 48, 48, 48]);
    let zeros_ok = match zeros {
        Some(tokens) => tokens.len() == 2 && tokens[0] == 0 && tokens[1] == 0,
        None => false,
    };
    max_tokens.push(48u8);
    max_tokens.push(32u8);
    let over_count_rejected = wire_tokenize(&max_tokens).is_none();

    let decimal_append_max = match wire_decimal_append(u64::MAX / 10, u64::MAX % 10) {
        Some(value) => value == u64::MAX,
        None => false,
    };
    let decimal_append_overflow = wire_decimal_append(u64::MAX / 10, u64::MAX % 10 + 1).is_none()
        && wire_decimal_append(u64::MAX, 0).is_none();

    let mut max_bytes: Vec<u8> = Vec::new();
    let mut j: usize = 0;
    while j < 4 * 1024 * 1024
        invariant j <= 4 * 1024 * 1024, max_bytes@.len() == j as int,
        decreases 4 * 1024 * 1024 - j
    {
        max_bytes.push(32u8);
        j += 1;
    }
    let exact_byte_limit_ok = match wire_tokenize(&max_bytes) {
        Some(tokens) => tokens.len() == 0,
        None => false,
    };
    max_bytes.push(32u8);
    let over_byte_limit_rejected = wire_tokenize(&max_bytes).is_none();

    let mut too_many_tokens: Vec<u8> = Vec::new();
    let mut token_index: usize = 0;
    while token_index < 500_001
        invariant token_index <= 500_001,
            too_many_tokens@.len() == token_index * 2,
        decreases 500_001 - token_index
    {
        too_many_tokens.push(48u8);
        too_many_tokens.push(32u8);
        token_index += 1;
    }
    let too_many_tokens_rejected = wire_tokenize(&too_many_tokens).is_none();
    max_value_ok && zeros_ok && exact_count_ok && over_count_rejected
        && decimal_append_max && decimal_append_overflow
        && exact_byte_limit_ok && over_byte_limit_rejected && too_many_tokens_rejected
}

const MAX_CNF_IDENTIFIER_BYTES: usize = 64;
const MAX_CNF_SOURCE_BYTES: usize = 4 * 1024 * 1024;
const MAX_CNF_TOKENS: usize = 100_000;

/// TPTP-style unquoted identifier class for a restricted CNF byte grammar.
/// This scanner is a standalone refinement pilot; the host parser does not call it.
pub enum CnfIdentifierClass {
    LowerWord,
    UpperWord,
}

spec fn cnf_identifier_lower_start(byte: u8) -> bool {
    97 <= byte <= 122
}

spec fn cnf_identifier_upper_start(byte: u8) -> bool {
    65 <= byte <= 90
}

spec fn cnf_identifier_continue(byte: u8) -> bool {
    cnf_identifier_lower_start(byte)
        || cnf_identifier_upper_start(byte)
        || 48 <= byte <= 57
        || byte == 95
}

spec fn cnf_identifier_start_matches(byte: u8, class: CnfIdentifierClass) -> bool {
    match class {
        CnfIdentifierClass::LowerWord => cnf_identifier_lower_start(byte),
        CnfIdentifierClass::UpperWord => cnf_identifier_upper_start(byte),
    }
}

spec fn cnf_identifier_span_valid(
    bytes: Seq<u8>,
    start: int,
    end: int,
    class: CnfIdentifierClass,
) -> bool {
    &&& 0 <= start < end <= bytes.len()
    &&& end - start <= MAX_CNF_IDENTIFIER_BYTES as int
    &&& (start == 0 || (start > 0 && !cnf_identifier_continue(bytes[start - 1])))
    &&& cnf_identifier_start_matches(bytes[start], class)
    &&& forall|i: int| start < i < end ==> cnf_identifier_continue(bytes[i])
    &&& end == bytes.len() || (end < bytes.len() && !cnf_identifier_continue(bytes[end]))
}

spec fn cnf_identifier_class_for_span(
    bytes: Seq<u8>,
    start: int,
    end: int,
) -> Option<CnfIdentifierClass> {
    if cnf_identifier_span_valid(bytes, start, end, CnfIdentifierClass::LowerWord) {
        Some(CnfIdentifierClass::LowerWord)
    } else if cnf_identifier_span_valid(bytes, start, end, CnfIdentifierClass::UpperWord) {
        Some(CnfIdentifierClass::UpperWord)
    } else {
        None
    }
}

fn cnf_identifier_continue_byte(byte: u8) -> (answer: bool)
    ensures answer == cnf_identifier_continue(byte)
{
    (97 <= byte && byte <= 122)
        || (65 <= byte && byte <= 90)
        || (48 <= byte && byte <= 57)
        || byte == 95
}

fn cnf_identifier_start_class_byte(byte: u8) -> (class: Option<CnfIdentifierClass>)
    ensures
        class.is_some() ==> cnf_identifier_start_matches(byte, class.unwrap()),
        class.is_none() ==> !cnf_identifier_lower_start(byte) && !cnf_identifier_upper_start(byte),
{
    if 97 <= byte && byte <= 122 {
        Some(CnfIdentifierClass::LowerWord)
    } else if 65 <= byte && byte <= 90 {
        Some(CnfIdentifierClass::UpperWord)
    } else {
        None
    }
}

/// Classify one caller-supplied byte span as a complete bounded unquoted word.
/// The byte-range contract is exact but is not yet connected to a TPTP parser.
fn classify_cnf_identifier_span(
    bytes: &Vec<u8>,
    start: usize,
    end: usize,
) -> (class: Option<CnfIdentifierClass>)
    requires start <= end <= bytes.len()
    ensures class == cnf_identifier_class_for_span(bytes@, start as int, end as int)
{
    if start == end || end - start > MAX_CNF_IDENTIFIER_BYTES {
        return None;
    }
    if start > 0 && cnf_identifier_continue_byte(bytes[start - 1]) {
        return None;
    }

    let first = bytes[start];
    let Some(class) = cnf_identifier_start_class_byte(first) else { return None; };

    let mut cursor = start + 1;
    while cursor < end
        invariant
            start < cursor <= end,
            end <= bytes.len(),
            end - start <= MAX_CNF_IDENTIFIER_BYTES,
            cnf_identifier_start_matches(first, class),
            forall|i: int| #![trigger bytes@[i]]
                (start as int) < i && i < (cursor as int)
                    ==> cnf_identifier_continue(bytes@[i]),
        decreases end - cursor
    {
        if !cnf_identifier_continue_byte(bytes[cursor]) {
            return None;
        }
        cursor += 1;
    }

    if end < bytes.len() && cnf_identifier_continue_byte(bytes[end]) {
        return None;
    }
    Some(class)
}

/// Lexical token kinds for the intentionally small, untyped CNF input grammar.
/// Names retain their exact source spans; this lexer does not assign IR IDs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CnfTokenKind {
    LowerWord,
    UpperWord,
    FalseKeyword,
    OpenParen,
    CloseParen,
    Comma,
    Dot,
    Disjunction,
    Negation,
    Equality,
    Inequality,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CnfToken {
    kind: CnfTokenKind,
    start: usize,
    end: usize,
}

spec fn cnf_token_kind_equal(left: CnfTokenKind, right: CnfTokenKind) -> bool {
    match (left, right) {
        (CnfTokenKind::LowerWord, CnfTokenKind::LowerWord)
        | (CnfTokenKind::UpperWord, CnfTokenKind::UpperWord)
        | (CnfTokenKind::FalseKeyword, CnfTokenKind::FalseKeyword)
        | (CnfTokenKind::OpenParen, CnfTokenKind::OpenParen)
        | (CnfTokenKind::CloseParen, CnfTokenKind::CloseParen)
        | (CnfTokenKind::Comma, CnfTokenKind::Comma)
        | (CnfTokenKind::Dot, CnfTokenKind::Dot)
        | (CnfTokenKind::Disjunction, CnfTokenKind::Disjunction)
        | (CnfTokenKind::Negation, CnfTokenKind::Negation)
        | (CnfTokenKind::Equality, CnfTokenKind::Equality)
        | (CnfTokenKind::Inequality, CnfTokenKind::Inequality) => true,
        _ => false,
    }
}

fn cnf_token_kinds_equal(left: CnfTokenKind, right: CnfTokenKind) -> (equal: bool)
    ensures equal == cnf_token_kind_equal(left, right)
{
    match (left, right) {
        (CnfTokenKind::LowerWord, CnfTokenKind::LowerWord)
        | (CnfTokenKind::UpperWord, CnfTokenKind::UpperWord)
        | (CnfTokenKind::FalseKeyword, CnfTokenKind::FalseKeyword)
        | (CnfTokenKind::OpenParen, CnfTokenKind::OpenParen)
        | (CnfTokenKind::CloseParen, CnfTokenKind::CloseParen)
        | (CnfTokenKind::Comma, CnfTokenKind::Comma)
        | (CnfTokenKind::Dot, CnfTokenKind::Dot)
        | (CnfTokenKind::Disjunction, CnfTokenKind::Disjunction)
        | (CnfTokenKind::Negation, CnfTokenKind::Negation)
        | (CnfTokenKind::Equality, CnfTokenKind::Equality)
        | (CnfTokenKind::Inequality, CnfTokenKind::Inequality) => true,
        _ => false,
    }
}

const MAX_CNF_LITERALS: usize = 64;
const MAX_CNF_TERM_DEPTH: usize = 64;
const MAX_CNF_ANNOTATED_TOKENS: usize = 1024;
const MAX_CNF_SIGNATURE_NAMES: usize = 512;

/// A syntax tree for the restricted annotated-CNF grammar. Names retain their
/// exact source token spans until the verified lowering assigns IR identifiers.
pub enum CnfTermSyntax {
    Variable(CnfToken),
    Constant(CnfToken),
    UnaryFunction(CnfToken, Box<CnfTermSyntax>),
    BinaryFunction(CnfToken, Box<CnfTermSyntax>, Box<CnfTermSyntax>),
}

pub enum CnfAtomSyntax {
    NullaryPredicate(CnfToken),
    UnaryPredicate(CnfToken, Box<CnfTermSyntax>),
    BinaryPredicate(CnfToken, Box<CnfTermSyntax>, Box<CnfTermSyntax>),
    Equality(Box<CnfTermSyntax>, Box<CnfTermSyntax>),
}

pub struct CnfLiteralSyntax {
    positive: bool,
    atom: CnfAtomSyntax,
}

pub struct CnfAnnotatedSyntax {
    name: CnfToken,
    role: CnfToken,
    literals: Vec<CnfLiteralSyntax>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CnfSymbolBinding {
    name: CnfToken,
    id: u64,
    arity: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CnfVariableBinding {
    name: CnfToken,
    id: u64,
}

pub struct CnfParsedClause {
    tokens: Vec<CnfToken>,
    syntax: CnfAnnotatedSyntax,
    clause: ExecClause,
    functions: Vec<CnfSymbolBinding>,
    predicates: Vec<CnfSymbolBinding>,
    variables: Vec<CnfVariableBinding>,
}

spec fn cnf_syntax_kind_at(
    tokens: Seq<CnfToken>,
    index: int,
    kind: CnfTokenKind,
) -> bool {
    0 <= index < tokens.len() && cnf_token_kind_equal(tokens[index].kind, kind)
}

spec fn cnf_term_syntax_token_count(term: CnfTermSyntax) -> nat
    decreases term
{
    match term {
        CnfTermSyntax::Variable(_) | CnfTermSyntax::Constant(_) => 1,
        CnfTermSyntax::UnaryFunction(_, child) =>
            3 + cnf_term_syntax_token_count(*child),
        CnfTermSyntax::BinaryFunction(_, left, right) =>
            4 + cnf_term_syntax_token_count(*left) + cnf_term_syntax_token_count(*right),
    }
}

spec fn cnf_term_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    term: CnfTermSyntax,
) -> bool
    decreases term
{
    if start < 0 || end > tokens.len()
        || end - start != cnf_term_syntax_token_count(term) as int
    {
        false
    } else {
        match term {
            CnfTermSyntax::Variable(name) =>
                end == start + 1
                    && tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::UpperWord),
            CnfTermSyntax::Constant(name) =>
                end == start + 1
                    && tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord),
            CnfTermSyntax::UnaryFunction(name, child) => {
                let child_len = cnf_term_syntax_token_count(*child) as int;
                tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord)
                    && cnf_syntax_kind_at(tokens, start + 1, CnfTokenKind::OpenParen)
                    && cnf_term_syntax_matches(tokens, start + 2, start + 2 + child_len, *child)
                    && cnf_syntax_kind_at(
                        tokens, start + 2 + child_len, CnfTokenKind::CloseParen,
                    )
            },
            CnfTermSyntax::BinaryFunction(name, left, right) => {
                let left_len = cnf_term_syntax_token_count(*left) as int;
                let right_len = cnf_term_syntax_token_count(*right) as int;
                let comma = start + 2 + left_len;
                let right_start = comma + 1;
                tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord)
                    && cnf_syntax_kind_at(tokens, start + 1, CnfTokenKind::OpenParen)
                    && cnf_term_syntax_matches(tokens, start + 2, comma, *left)
                    && cnf_syntax_kind_at(tokens, comma, CnfTokenKind::Comma)
                    && cnf_term_syntax_matches(tokens, right_start, right_start + right_len, *right)
                    && cnf_syntax_kind_at(
                        tokens, right_start + right_len, CnfTokenKind::CloseParen,
                    )
            },
        }
    }
}

spec fn cnf_atom_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    atom: CnfAtomSyntax,
) -> bool
    decreases atom
{
    if start < 0 || end > tokens.len() {
        false
    } else {
        match atom {
            CnfAtomSyntax::NullaryPredicate(name) =>
                end == start + 1
                    && tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord),
            CnfAtomSyntax::UnaryPredicate(name, arg) => {
                let arg_end = start + 2 + cnf_term_syntax_token_count(*arg) as int;
                end == arg_end + 1
                    && tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord)
                    && cnf_syntax_kind_at(tokens, start + 1, CnfTokenKind::OpenParen)
                    && cnf_term_syntax_matches(tokens, start + 2, arg_end, *arg)
                    && cnf_syntax_kind_at(tokens, arg_end, CnfTokenKind::CloseParen)
            },
            CnfAtomSyntax::BinaryPredicate(name, left, right) => {
                let left_end = start + 2 + cnf_term_syntax_token_count(*left) as int;
                let right_start = left_end + 1;
                let right_end = right_start + cnf_term_syntax_token_count(*right) as int;
                end == right_end + 1
                    && tokens[start] == name
                    && cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord)
                    && cnf_syntax_kind_at(tokens, start + 1, CnfTokenKind::OpenParen)
                    && cnf_term_syntax_matches(tokens, start + 2, left_end, *left)
                    && cnf_syntax_kind_at(tokens, left_end, CnfTokenKind::Comma)
                    && cnf_term_syntax_matches(tokens, right_start, right_end, *right)
                    && cnf_syntax_kind_at(tokens, right_end, CnfTokenKind::CloseParen)
            },
            CnfAtomSyntax::Equality(left, right) => {
                let operator = start + cnf_term_syntax_token_count(*left) as int;
                let right_start = operator + 1;
                end == right_start + cnf_term_syntax_token_count(*right) as int
                    && cnf_term_syntax_matches(tokens, start, operator, *left)
                    && (cnf_syntax_kind_at(tokens, operator, CnfTokenKind::Equality)
                        || cnf_syntax_kind_at(tokens, operator, CnfTokenKind::Inequality))
                    && cnf_term_syntax_matches(tokens, right_start, end, *right)
            },
        }
    }
}

spec fn cnf_atom_parse_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    atom: CnfAtomSyntax,
    base_positive: bool,
) -> bool
    decreases atom
{
    match atom {
        CnfAtomSyntax::NullaryPredicate(_)
        | CnfAtomSyntax::UnaryPredicate(_, _)
        | CnfAtomSyntax::BinaryPredicate(_, _, _) =>
            base_positive && cnf_atom_syntax_matches(tokens, start, end, atom),
        CnfAtomSyntax::Equality(left, right) => {
            let operator = start + cnf_term_syntax_token_count(*left) as int;
            let is_equality = cnf_syntax_kind_at(tokens, operator, CnfTokenKind::Equality);
            let is_inequality = cnf_syntax_kind_at(tokens, operator, CnfTokenKind::Inequality);
            cnf_atom_syntax_matches(tokens, start, end, atom)
                && (is_equality || is_inequality)
                && base_positive == is_equality
        },
    }
}

spec fn cnf_argument_list_syntax_matches(
    tokens: Seq<CnfToken>,
    open_index: int,
    next: int,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
) -> bool {
    let first_start = open_index + 1;
    let first_end = first_start + cnf_term_syntax_token_count(first) as int;
    if open_index < 0 || open_index >= tokens.len()
        || !cnf_syntax_kind_at(tokens, open_index, CnfTokenKind::OpenParen)
    {
        false
    } else {
        match second {
            None =>
                next == first_end + 1
                    && cnf_term_syntax_matches(tokens, first_start, first_end, first)
                    && cnf_syntax_kind_at(tokens, first_end, CnfTokenKind::CloseParen),
            Some(right) => {
                let right_start = first_end + 1;
                let right_end = right_start + cnf_term_syntax_token_count(right) as int;
                next == right_end + 1
                    && cnf_term_syntax_matches(tokens, first_start, first_end, first)
                    && cnf_syntax_kind_at(tokens, first_end, CnfTokenKind::Comma)
                    && cnf_term_syntax_matches(tokens, right_start, right_end, right)
                    && cnf_syntax_kind_at(tokens, right_end, CnfTokenKind::CloseParen)
            },
        }
    }
}

spec fn cnf_function_syntax_from_arguments(
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
) -> CnfTermSyntax {
    match second {
        None => CnfTermSyntax::UnaryFunction(name, Box::new(first)),
        Some(right) => CnfTermSyntax::BinaryFunction(
            name, Box::new(first), Box::new(right),
        ),
    }
}

spec fn cnf_predicate_syntax_from_arguments(
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
) -> CnfAtomSyntax {
    match second {
        None => CnfAtomSyntax::UnaryPredicate(name, Box::new(first)),
        Some(right) => CnfAtomSyntax::BinaryPredicate(
            name, Box::new(first), Box::new(right),
        ),
    }
}

proof fn lemma_cnf_function_syntax_matches_arguments(
    tokens: Seq<CnfToken>,
    cursor: int,
    next: int,
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
)
    requires
        0 <= cursor < tokens.len(),
        tokens[cursor] == name,
        cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord),
        cnf_argument_list_syntax_matches(tokens, cursor + 1, next, first, second),
    ensures cnf_term_syntax_matches(
        tokens, cursor, next,
        cnf_function_syntax_from_arguments(name, first, second),
    )
{
    reveal(cnf_argument_list_syntax_matches);
    reveal(cnf_term_syntax_matches);
    match second {
        None => {
            assert(next == cursor + 3 + cnf_term_syntax_token_count(first) as int);
        },
        Some(right) => {
            assert(next == cursor + 4
                + cnf_term_syntax_token_count(first) as int
                + cnf_term_syntax_token_count(right) as int);
        },
    }
}

proof fn lemma_cnf_predicate_syntax_matches_arguments(
    tokens: Seq<CnfToken>,
    cursor: int,
    next: int,
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
)
    requires
        0 <= cursor < tokens.len(),
        tokens[cursor] == name,
        cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord),
        cnf_argument_list_syntax_matches(tokens, cursor + 1, next, first, second),
    ensures cnf_atom_syntax_matches(
        tokens, cursor, next,
        cnf_predicate_syntax_from_arguments(name, first, second),
    )
{
    reveal(cnf_argument_list_syntax_matches);
    reveal(cnf_atom_syntax_matches);
    reveal(cnf_term_syntax_matches);
    match second {
        None => {
            assert(next == cursor + 3 + cnf_term_syntax_token_count(first) as int);
        },
        Some(right) => {
            assert(next == cursor + 4
                + cnf_term_syntax_token_count(first) as int
                + cnf_term_syntax_token_count(right) as int);
        },
    }
}

fn cnf_token_at(tokens: &Vec<CnfToken>, index: usize) -> (token: Option<CnfToken>)
    requires index <= tokens.len()
    ensures
        token.is_some() == (index < tokens.len()),
        token.is_some() ==> token.unwrap() == tokens@[index as int]
{
    if index >= tokens.len() { None } else { Some(tokens[index]) }
}

fn cnf_byte_at(bytes: &Vec<u8>, index: usize) -> (byte: Option<u8>)
    requires index <= bytes.len()
    ensures
        byte.is_some() == (index < bytes.len()),
        byte.is_some() ==> byte.unwrap() == bytes@[index as int]
{
    if index >= bytes.len() { None } else { Some(bytes[index]) }
}

fn make_cnf_function_syntax(
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
) -> (term: CnfTermSyntax)
    ensures term == cnf_function_syntax_from_arguments(name, first, second)
{
    match second {
        None => CnfTermSyntax::UnaryFunction(name, Box::new(first)),
        Some(right) => CnfTermSyntax::BinaryFunction(
            name, Box::new(first), Box::new(right),
        ),
    }
}

fn make_cnf_predicate_syntax(
    name: CnfToken,
    first: CnfTermSyntax,
    second: Option<CnfTermSyntax>,
) -> (atom: CnfAtomSyntax)
    ensures atom == cnf_predicate_syntax_from_arguments(name, first, second)
{
    match second {
        None => CnfAtomSyntax::UnaryPredicate(name, Box::new(first)),
        Some(right) => CnfAtomSyntax::BinaryPredicate(
            name, Box::new(first), Box::new(right),
        ),
    }
}

spec fn cnf_literal_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    literal: CnfLiteralSyntax,
) -> bool
    decreases literal.atom
{
    if start < 0 || end > tokens.len() || start >= end {
        false
    } else {
        let negated = cnf_syntax_kind_at(tokens, start, CnfTokenKind::Negation);
        let atom_start = if negated { start + 1 } else { start };
        if atom_start >= end
            || (negated && cnf_syntax_kind_at(tokens, atom_start, CnfTokenKind::Negation))
        {
            false
        } else {
            match literal.atom {
                CnfAtomSyntax::NullaryPredicate(_)
                | CnfAtomSyntax::UnaryPredicate(_, _)
                | CnfAtomSyntax::BinaryPredicate(_, _, _) =>
                    literal.positive == !negated
                        && cnf_atom_syntax_matches(tokens, atom_start, end, literal.atom),
                CnfAtomSyntax::Equality(left, right) => {
                    let operator = atom_start + cnf_term_syntax_token_count(*left) as int;
                    let right_start = operator + 1;
                    let is_equality = cnf_syntax_kind_at(
                        tokens, operator, CnfTokenKind::Equality,
                    );
                    let is_inequality = cnf_syntax_kind_at(
                        tokens, operator, CnfTokenKind::Inequality,
                    );
                    let base_positive = is_equality;
                    end == right_start + cnf_term_syntax_token_count(*right) as int
                        && cnf_term_syntax_matches(tokens, atom_start, operator, *left)
                        && (is_equality || is_inequality)
                        && cnf_term_syntax_matches(tokens, right_start, end, *right)
                        && literal.positive == (base_positive != negated)
                },
            }
        }
    }
}

spec fn cnf_clause_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    literals: Seq<CnfLiteralSyntax>,
) -> bool
    decreases literals.len()
{
    if start < 0 || end > tokens.len() || start >= end
        || literals.len() > MAX_CNF_LITERALS as nat
    {
        false
    } else if literals.len() == 0 {
        end == start + 1
            && cnf_syntax_kind_at(tokens, start, CnfTokenKind::FalseKeyword)
    } else if literals.len() == 1 {
        cnf_literal_syntax_matches(tokens, start, end, literals[0])
    } else {
        cnf_literal_sequence_syntax_matches(tokens, start, end, literals)
    }
}

spec fn cnf_literal_sequence_syntax_matches(
    tokens: Seq<CnfToken>,
    start: int,
    end: int,
    literals: Seq<CnfLiteralSyntax>,
) -> bool
    decreases literals.len()
{
    if literals.len() == 0 || start < 0 || end > tokens.len() {
        false
    } else if literals.len() == 1 {
        cnf_literal_syntax_matches(tokens, start, end, literals[0])
    } else {
        exists|last_start: int|
            #![trigger cnf_literal_syntax_matches(
                tokens, last_start, end, literals[(literals.len() - 1) as int],
            )]
            start < last_start < end
                && cnf_literal_sequence_syntax_matches(
                    tokens,
                    start,
                    last_start - 1,
                    literals.subrange(0, literals.len() as int - 1),
                )
                && cnf_syntax_kind_at(tokens, last_start - 1, CnfTokenKind::Disjunction)
                && cnf_literal_syntax_matches(
                    tokens, last_start, end, literals[(literals.len() - 1) as int],
                )
    }
}

spec fn cnf_keyword_span(bytes: Seq<u8>, token: CnfToken) -> bool {
    match token.kind {
        CnfTokenKind::LowerWord =>
            token.start <= token.end && token.end <= bytes.len()
                && token.end - token.start == 3
                && bytes[token.start as int] == 99
                && bytes[token.start as int + 1] == 110
                && bytes[token.start as int + 2] == 102,
        _ => false,
    }
}

spec fn cnf_annotated_syntax_matches(
    bytes: Seq<u8>,
    tokens: Seq<CnfToken>,
    syntax: CnfAnnotatedSyntax,
) -> bool {
    tokens.len() >= 9
        && cnf_keyword_span(bytes, tokens[0])
        && cnf_syntax_kind_at(tokens, 1, CnfTokenKind::OpenParen)
        && tokens[2] == syntax.name
        && cnf_token_kind_equal(syntax.name.kind, CnfTokenKind::LowerWord)
        && cnf_syntax_kind_at(tokens, 3, CnfTokenKind::Comma)
        && tokens[4] == syntax.role
        && cnf_token_kind_equal(syntax.role.kind, CnfTokenKind::LowerWord)
        && cnf_syntax_kind_at(tokens, 5, CnfTokenKind::Comma)
        && cnf_syntax_kind_at(tokens, tokens.len() as int - 2, CnfTokenKind::CloseParen)
        && cnf_syntax_kind_at(tokens, tokens.len() as int - 1, CnfTokenKind::Dot)
        && cnf_clause_syntax_matches(
            tokens,
            6,
            tokens.len() as int - 2,
            syntax.literals@,
        )
}

spec fn cnf_token_name_equal_spec(
    bytes: Seq<u8>,
    left: CnfToken,
    right: CnfToken,
) -> bool {
    &&& cnf_token_kind_equal(left.kind, right.kind)
    &&& left.start <= left.end <= bytes.len()
    &&& right.start <= right.end <= bytes.len()
    &&& left.end - left.start <= MAX_CNF_IDENTIFIER_BYTES
    &&& right.end - right.start <= MAX_CNF_IDENTIFIER_BYTES
    &&& left.end - left.start == right.end - right.start
    &&& forall|offset: int| #![trigger bytes[(left.start as int) + offset]]
        0 <= offset < (left.end - left.start) as int
            ==> bytes[(left.start as int) + offset]
                == bytes[(right.start as int) + offset]
}

spec fn cnf_symbol_bindings_valid(
    bytes: Seq<u8>,
    bindings: Seq<CnfSymbolBinding>,
) -> bool {
    &&& bindings.len() <= MAX_CNF_SIGNATURE_NAMES as nat
    &&& forall|i: int| #![trigger bindings[i]]
        0 <= i < bindings.len() ==> {
            &&& bindings[i].name.start < bindings[i].name.end <= bytes.len()
            &&& bindings[i].name.end - bindings[i].name.start <= MAX_CNF_IDENTIFIER_BYTES
            &&& cnf_token_kind_equal(bindings[i].name.kind, CnfTokenKind::LowerWord)
            &&& bindings[i].id == bindings[i].name.start as u64
            &&& bindings[i].arity <= 2
        }
    &&& forall|i: int, j: int| #![trigger bindings[i], bindings[j]]
        0 <= i < j < bindings.len() ==> {
            &&& !cnf_token_name_equal_spec(bytes, bindings[i].name, bindings[j].name)
            &&& bindings[i].id != bindings[j].id
        }
}

spec fn cnf_variable_bindings_valid(
    bytes: Seq<u8>,
    bindings: Seq<CnfVariableBinding>,
) -> bool {
    &&& bindings.len() <= MAX_CNF_SIGNATURE_NAMES as nat
    &&& forall|i: int| #![trigger bindings[i]]
        0 <= i < bindings.len() ==> {
            &&& bindings[i].name.start < bindings[i].name.end <= bytes.len()
            &&& bindings[i].name.end - bindings[i].name.start <= MAX_CNF_IDENTIFIER_BYTES
            &&& cnf_token_kind_equal(bindings[i].name.kind, CnfTokenKind::UpperWord)
            &&& bindings[i].id == bindings[i].name.start as u64
        }
    &&& forall|i: int, j: int| #![trigger bindings[i], bindings[j]]
        0 <= i < j < bindings.len() ==> {
            &&& !cnf_token_name_equal_spec(bytes, bindings[i].name, bindings[j].name)
            &&& bindings[i].id != bindings[j].id
        }
}

spec fn cnf_symbol_binding_resolves(
    bytes: Seq<u8>,
    bindings: Seq<CnfSymbolBinding>,
    name: CnfToken,
    arity: usize,
    id: u64,
) -> bool {
    exists|i: int| #![trigger bindings[i]]
        0 <= i < bindings.len()
            && bindings[i].id == id
            && bindings[i].arity == arity
            && cnf_token_name_equal_spec(bytes, bindings[i].name, name)
}

spec fn cnf_variable_binding_resolves(
    bytes: Seq<u8>,
    bindings: Seq<CnfVariableBinding>,
    name: CnfToken,
    id: u64,
) -> bool {
    exists|i: int| #![trigger bindings[i]]
        0 <= i < bindings.len()
            && bindings[i].id == id
            && cnf_token_name_equal_spec(bytes, bindings[i].name, name)
}

spec fn cnf_term_syntax_maps_to_ir(
    bytes: Seq<u8>,
    syntax: CnfTermSyntax,
    term: Term,
    functions: Seq<CnfSymbolBinding>,
    variables: Seq<CnfVariableBinding>,
) -> bool
    decreases syntax
{
    match (syntax, term) {
        (CnfTermSyntax::Variable(name), Term::Var(id)) =>
            cnf_variable_binding_resolves(bytes, variables, name, id),
        (CnfTermSyntax::Constant(name), Term::Const(id)) =>
            cnf_symbol_binding_resolves(bytes, functions, name, 0, id),
        (CnfTermSyntax::UnaryFunction(name, child), Term::App1(id, inner)) =>
            cnf_symbol_binding_resolves(bytes, functions, name, 1, id)
                && cnf_term_syntax_maps_to_ir(bytes, *child, *inner, functions, variables),
        (CnfTermSyntax::BinaryFunction(name, left, right), Term::App2(id, left_ir, right_ir)) =>
            cnf_symbol_binding_resolves(bytes, functions, name, 2, id)
                && cnf_term_syntax_maps_to_ir(bytes, *left, *left_ir, functions, variables)
                && cnf_term_syntax_maps_to_ir(bytes, *right, *right_ir, functions, variables),
        _ => false,
    }
}

spec fn cnf_atom_syntax_maps_to_ir(
    bytes: Seq<u8>,
    syntax: CnfAtomSyntax,
    atom: Atom,
    functions: Seq<CnfSymbolBinding>,
    predicates: Seq<CnfSymbolBinding>,
    variables: Seq<CnfVariableBinding>,
) -> bool {
    match (syntax, atom) {
        (CnfAtomSyntax::NullaryPredicate(name), Atom::Pred0(id)) =>
            cnf_symbol_binding_resolves(bytes, predicates, name, 0, id),
        (CnfAtomSyntax::UnaryPredicate(name, arg), Atom::Pred1(id, arg_ir)) =>
            cnf_symbol_binding_resolves(bytes, predicates, name, 1, id)
                && cnf_term_syntax_maps_to_ir(bytes, *arg, *arg_ir, functions, variables),
        (CnfAtomSyntax::BinaryPredicate(name, left, right), Atom::Pred2(id, left_ir, right_ir)) =>
            cnf_symbol_binding_resolves(bytes, predicates, name, 2, id)
                && cnf_term_syntax_maps_to_ir(bytes, *left, *left_ir, functions, variables)
                && cnf_term_syntax_maps_to_ir(bytes, *right, *right_ir, functions, variables),
        (CnfAtomSyntax::Equality(left, right), Atom::Eq(left_ir, right_ir)) =>
            cnf_term_syntax_maps_to_ir(bytes, *left, left_ir, functions, variables)
                && cnf_term_syntax_maps_to_ir(bytes, *right, right_ir, functions, variables),
        _ => false,
    }
}

spec fn cnf_literal_syntax_maps_to_ir(
    bytes: Seq<u8>,
    syntax: CnfLiteralSyntax,
    literal: Literal,
    functions: Seq<CnfSymbolBinding>,
    predicates: Seq<CnfSymbolBinding>,
    variables: Seq<CnfVariableBinding>,
) -> bool {
    syntax.positive == literal.positive
        && cnf_atom_syntax_maps_to_ir(
            bytes, syntax.atom, literal.atom, functions, predicates, variables,
        )
}

spec fn cnf_literal_prefix_maps_to_ir(
    bytes: Seq<u8>,
    syntax: Seq<CnfLiteralSyntax>,
    literals: Seq<ExecLiteral>,
    functions: Seq<CnfSymbolBinding>,
    predicates: Seq<CnfSymbolBinding>,
    variables: Seq<CnfVariableBinding>,
) -> bool {
    literals.len() <= syntax.len()
        && forall|i: int| #![trigger literals[i]]
            0 <= i < literals.len() ==> cnf_literal_syntax_maps_to_ir(
                bytes,
                syntax[i],
                view_literal(literals[i]),
                functions,
                predicates,
                variables,
            )
}

spec fn view_exec_literal_sequence(literals: Seq<ExecLiteral>) -> Seq<Literal> {
    literals.map(|_i: int, literal: ExecLiteral| view_literal(literal))
}

spec fn cnf_clause_syntax_maps_to_ir(
    bytes: Seq<u8>,
    syntax: Seq<CnfLiteralSyntax>,
    clause: ExecClause,
    functions: Seq<CnfSymbolBinding>,
    predicates: Seq<CnfSymbolBinding>,
    variables: Seq<CnfVariableBinding>,
) -> bool {
    syntax.len() == clause.literals@.len()
        && cnf_literal_prefix_maps_to_ir(
            bytes, syntax, clause.literals@, functions, predicates, variables,
        )
}

proof fn lemma_cnf_symbol_resolves_after_extension(
    bytes: Seq<u8>,
    old_bindings: Seq<CnfSymbolBinding>,
    new_bindings: Seq<CnfSymbolBinding>,
    name: CnfToken,
    arity: usize,
    id: u64,
)
    requires
        cnf_symbol_bindings_extend(old_bindings, new_bindings),
        cnf_symbol_binding_resolves(bytes, old_bindings, name, arity, id),
    ensures cnf_symbol_binding_resolves(bytes, new_bindings, name, arity, id)
{
    reveal(cnf_symbol_bindings_extend);
    reveal(cnf_symbol_binding_resolves);
    let i = choose|i: int| #![trigger old_bindings[i]]
        0 <= i < old_bindings.len()
            && old_bindings[i].id == id
            && old_bindings[i].arity == arity
            && cnf_token_name_equal_spec(bytes, old_bindings[i].name, name);
    assert(i < new_bindings.len());
    assert(new_bindings[i].id == old_bindings[i].id);
    assert(new_bindings[i].arity == old_bindings[i].arity);
    assert(new_bindings[i].name == old_bindings[i].name);
}

proof fn lemma_cnf_variable_resolves_after_extension(
    bytes: Seq<u8>,
    old_bindings: Seq<CnfVariableBinding>,
    new_bindings: Seq<CnfVariableBinding>,
    name: CnfToken,
    id: u64,
)
    requires
        cnf_variable_bindings_extend(old_bindings, new_bindings),
        cnf_variable_binding_resolves(bytes, old_bindings, name, id),
    ensures cnf_variable_binding_resolves(bytes, new_bindings, name, id)
{
    reveal(cnf_variable_bindings_extend);
    reveal(cnf_variable_binding_resolves);
    let i = choose|i: int| #![trigger old_bindings[i]]
        0 <= i < old_bindings.len()
            && old_bindings[i].id == id
            && cnf_token_name_equal_spec(bytes, old_bindings[i].name, name);
    assert(i < new_bindings.len());
    assert(new_bindings[i].id == old_bindings[i].id);
    assert(new_bindings[i].name == old_bindings[i].name);
}

proof fn lemma_cnf_symbol_bindings_extend_transitive(
    first: Seq<CnfSymbolBinding>,
    middle: Seq<CnfSymbolBinding>,
    last: Seq<CnfSymbolBinding>,
)
    requires
        cnf_symbol_bindings_extend(first, middle),
        cnf_symbol_bindings_extend(middle, last),
    ensures cnf_symbol_bindings_extend(first, last)
{
    reveal(cnf_symbol_bindings_extend);
    assert forall|i: int| #![trigger first[i], last[i]]
        0 <= i < first.len() implies {
            &&& first[i].name == last[i].name
            &&& first[i].id == last[i].id
            &&& first[i].arity == last[i].arity
        } by {
        assert(first[i].name == middle[i].name);
        assert(middle[i].name == last[i].name);
        assert(first[i].id == middle[i].id);
        assert(middle[i].id == last[i].id);
        assert(first[i].arity == middle[i].arity);
        assert(middle[i].arity == last[i].arity);
    }
}

proof fn lemma_cnf_variable_bindings_extend_transitive(
    first: Seq<CnfVariableBinding>,
    middle: Seq<CnfVariableBinding>,
    last: Seq<CnfVariableBinding>,
)
    requires
        cnf_variable_bindings_extend(first, middle),
        cnf_variable_bindings_extend(middle, last),
    ensures cnf_variable_bindings_extend(first, last)
{
    reveal(cnf_variable_bindings_extend);
    assert forall|i: int| #![trigger first[i], last[i]]
        0 <= i < first.len() implies {
            &&& first[i].name == last[i].name
            &&& first[i].id == last[i].id
        } by {
        assert(first[i].name == middle[i].name);
        assert(middle[i].name == last[i].name);
        assert(first[i].id == middle[i].id);
        assert(middle[i].id == last[i].id);
    }
}

proof fn lemma_cnf_term_mapping_survives_extension(
    bytes: Seq<u8>,
    syntax: CnfTermSyntax,
    term: Term,
    old_functions: Seq<CnfSymbolBinding>,
    new_functions: Seq<CnfSymbolBinding>,
    old_variables: Seq<CnfVariableBinding>,
    new_variables: Seq<CnfVariableBinding>,
)
    requires
        cnf_symbol_bindings_extend(old_functions, new_functions),
        cnf_variable_bindings_extend(old_variables, new_variables),
        cnf_term_syntax_maps_to_ir(bytes, syntax, term, old_functions, old_variables),
    ensures cnf_term_syntax_maps_to_ir(bytes, syntax, term, new_functions, new_variables)
    decreases syntax
{
    reveal(cnf_term_syntax_maps_to_ir);
    match (syntax, term) {
        (CnfTermSyntax::Variable(name), Term::Var(id)) => {
            lemma_cnf_variable_resolves_after_extension(
                bytes, old_variables, new_variables, name, id,
            );
        },
        (CnfTermSyntax::Constant(name), Term::Const(id)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_functions, new_functions, name, 0, id,
            );
        },
        (CnfTermSyntax::UnaryFunction(name, child), Term::App1(id, inner)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_functions, new_functions, name, 1, id,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *child, *inner, old_functions, new_functions,
                old_variables, new_variables,
            );
        },
        (CnfTermSyntax::BinaryFunction(name, left, right), Term::App2(id, left_ir, right_ir)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_functions, new_functions, name, 2, id,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *left, *left_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *right, *right_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
        },
        _ => {},
    }
}

proof fn lemma_cnf_atom_mapping_survives_extension(
    bytes: Seq<u8>,
    syntax: CnfAtomSyntax,
    atom: Atom,
    old_functions: Seq<CnfSymbolBinding>,
    new_functions: Seq<CnfSymbolBinding>,
    old_predicates: Seq<CnfSymbolBinding>,
    new_predicates: Seq<CnfSymbolBinding>,
    old_variables: Seq<CnfVariableBinding>,
    new_variables: Seq<CnfVariableBinding>,
)
    requires
        cnf_symbol_bindings_extend(old_functions, new_functions),
        cnf_symbol_bindings_extend(old_predicates, new_predicates),
        cnf_variable_bindings_extend(old_variables, new_variables),
        cnf_atom_syntax_maps_to_ir(
            bytes, syntax, atom, old_functions, old_predicates, old_variables,
        ),
    ensures cnf_atom_syntax_maps_to_ir(
        bytes, syntax, atom, new_functions, new_predicates, new_variables,
    )
{
    reveal(cnf_atom_syntax_maps_to_ir);
    match (syntax, atom) {
        (CnfAtomSyntax::NullaryPredicate(name), Atom::Pred0(id)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_predicates, new_predicates, name, 0, id,
            );
        },
        (CnfAtomSyntax::UnaryPredicate(name, arg), Atom::Pred1(id, arg_ir)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_predicates, new_predicates, name, 1, id,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *arg, *arg_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
        },
        (CnfAtomSyntax::BinaryPredicate(name, left, right), Atom::Pred2(id, left_ir, right_ir)) => {
            lemma_cnf_symbol_resolves_after_extension(
                bytes, old_predicates, new_predicates, name, 2, id,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *left, *left_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *right, *right_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
        },
        (CnfAtomSyntax::Equality(left, right), Atom::Eq(left_ir, right_ir)) => {
            lemma_cnf_term_mapping_survives_extension(
                bytes, *left, left_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
            lemma_cnf_term_mapping_survives_extension(
                bytes, *right, right_ir, old_functions, new_functions,
                old_variables, new_variables,
            );
        },
        _ => {},
    }
}

proof fn lemma_cnf_literal_mapping_survives_extension(
    bytes: Seq<u8>,
    syntax: CnfLiteralSyntax,
    literal: Literal,
    old_functions: Seq<CnfSymbolBinding>,
    new_functions: Seq<CnfSymbolBinding>,
    old_predicates: Seq<CnfSymbolBinding>,
    new_predicates: Seq<CnfSymbolBinding>,
    old_variables: Seq<CnfVariableBinding>,
    new_variables: Seq<CnfVariableBinding>,
)
    requires
        cnf_symbol_bindings_extend(old_functions, new_functions),
        cnf_symbol_bindings_extend(old_predicates, new_predicates),
        cnf_variable_bindings_extend(old_variables, new_variables),
        cnf_literal_syntax_maps_to_ir(
            bytes, syntax, literal, old_functions, old_predicates, old_variables,
        ),
    ensures cnf_literal_syntax_maps_to_ir(
        bytes, syntax, literal, new_functions, new_predicates, new_variables,
    )
{
    reveal(cnf_literal_syntax_maps_to_ir);
    lemma_cnf_atom_mapping_survives_extension(
        bytes, syntax.atom, literal.atom, old_functions, new_functions,
        old_predicates, new_predicates, old_variables, new_variables,
    );
}

proof fn lemma_cnf_literal_prefix_mapping_survives_extension(
    bytes: Seq<u8>,
    syntax: Seq<CnfLiteralSyntax>,
    literals: Seq<ExecLiteral>,
    old_functions: Seq<CnfSymbolBinding>,
    new_functions: Seq<CnfSymbolBinding>,
    old_predicates: Seq<CnfSymbolBinding>,
    new_predicates: Seq<CnfSymbolBinding>,
    old_variables: Seq<CnfVariableBinding>,
    new_variables: Seq<CnfVariableBinding>,
)
    requires
        cnf_symbol_bindings_extend(old_functions, new_functions),
        cnf_symbol_bindings_extend(old_predicates, new_predicates),
        cnf_variable_bindings_extend(old_variables, new_variables),
        cnf_literal_prefix_maps_to_ir(
            bytes, syntax, literals, old_functions, old_predicates, old_variables,
        ),
    ensures cnf_literal_prefix_maps_to_ir(
        bytes, syntax, literals, new_functions, new_predicates, new_variables,
    )
{
    assert forall|i: int| #![trigger literals[i]]
        0 <= i < literals.len() implies cnf_literal_syntax_maps_to_ir(
            bytes,
            syntax[i],
            view_literal(literals[i]),
            new_functions,
            new_predicates,
            new_variables,
        ) by {
        lemma_cnf_literal_mapping_survives_extension(
            bytes, syntax[i], view_literal(literals[i]), old_functions, new_functions,
            old_predicates, new_predicates, old_variables, new_variables,
        );
    }
}

spec fn cnf_parsed_clause_refines_input(
    bytes: Seq<u8>,
    parsed: CnfParsedClause,
) -> bool {
    &&& bytes.len() <= MAX_CNF_SOURCE_BYTES
    &&& parsed.tokens@.len() <= MAX_CNF_ANNOTATED_TOKENS as nat
    &&& cnf_token_sequence_span_correspondence(bytes, parsed.tokens@)
    &&& cnf_annotated_syntax_matches(bytes, parsed.tokens@, parsed.syntax)
    &&& cnf_symbol_bindings_valid(bytes, parsed.functions@)
    &&& cnf_symbol_bindings_valid(bytes, parsed.predicates@)
    &&& cnf_variable_bindings_valid(bytes, parsed.variables@)
    &&& cnf_clause_syntax_maps_to_ir(
        bytes,
        parsed.syntax.literals@,
        parsed.clause,
        parsed.functions@,
        parsed.predicates@,
        parsed.variables@,
    )
}

spec fn cnf_ascii_whitespace(byte: u8) -> bool {
    byte == 32 || byte == 9 || byte == 10 || byte == 11 || byte == 12 || byte == 13
}

spec fn cnf_line_end(byte: u8) -> bool {
    byte == 10 || byte == 13
}

fn cnf_ascii_whitespace_byte(byte: u8) -> (answer: bool)
    ensures answer == cnf_ascii_whitespace(byte)
{
    byte == 32 || byte == 9 || byte == 10 || byte == 11 || byte == 12 || byte == 13
}

fn cnf_line_end_byte(byte: u8) -> (answer: bool)
    ensures answer == cnf_line_end(byte)
{
    byte == 10 || byte == 13
}

spec fn cnf_trivia_next(comment_open: bool, byte: u8) -> bool {
    if comment_open {
        !cnf_line_end(byte)
    } else {
        byte == 37
    }
}

fn cnf_trivia_next_byte(comment_open: bool, byte: u8) -> (next: bool)
    ensures next == cnf_trivia_next(comment_open, byte)
{
    if comment_open {
        !cnf_line_end_byte(byte)
    } else {
        byte == 37
    }
}

/// Deterministic trivia automaton. It consumes ASCII whitespace and `%` line
/// comments; `Some(state)` means every byte in the range was trivia and `state`
/// records whether EOF currently falls inside a comment.
spec fn cnf_trivia_after(
    bytes: Seq<u8>,
    start: int,
    end: int,
    comment_open: bool,
) -> Option<bool>
    recommends 0 <= start <= end <= bytes.len()
    decreases end - start
{
    if start < end {
        let byte = bytes[start];
        if comment_open || cnf_ascii_whitespace(byte) || byte == 37 {
            cnf_trivia_after(
                bytes, start + 1, end, cnf_trivia_next(comment_open, byte),
            )
        } else {
            None
        }
    } else {
        Some(comment_open)
    }
}

spec fn cnf_trivia_after_range(
    bytes: Seq<u8>,
    start: int,
    end: int,
    comment_open: bool,
) -> Option<bool> {
    if 0 <= start && start <= end && end <= bytes.len() {
        cnf_trivia_after(bytes, start, end, comment_open)
    } else {
        None
    }
}

spec fn cnf_trivia_bytes(bytes: Seq<u8>, start: int, end: int) -> bool {
    cnf_trivia_after_range(bytes, start, end, false).is_some()
}

spec fn cnf_trivia_closed(bytes: Seq<u8>, start: int, end: int) -> bool {
    cnf_trivia_after_range(bytes, start, end, false) == Some(false)
}

spec fn cnf_prefix_gap_start(tokens: Seq<CnfToken>) -> int {
    if tokens.len() == 0 {
        0
    } else {
        tokens[(tokens.len() - 1) as int].end as int
    }
}

spec fn cnf_token_span_matches(bytes: Seq<u8>, token: CnfToken) -> bool {
    let start = token.start as int;
    let end = token.end as int;
    if 0 <= start && start < end && end <= bytes.len() {
        match token.kind {
            CnfTokenKind::LowerWord => cnf_identifier_span_valid(
                bytes, start, end, CnfIdentifierClass::LowerWord,
            ),
            CnfTokenKind::UpperWord => cnf_identifier_span_valid(
                bytes, start, end, CnfIdentifierClass::UpperWord,
            ),
            CnfTokenKind::FalseKeyword => end - start == 6
                && bytes[start] == 36
                && bytes[start + 1] == 102
                && bytes[start + 2] == 97
                && bytes[start + 3] == 108
                && bytes[start + 4] == 115
                && bytes[start + 5] == 101
                && (end == bytes.len()
                    || (end < bytes.len() && !cnf_identifier_continue(bytes[end]))),
            CnfTokenKind::OpenParen => end - start == 1 && bytes[start] == 40,
            CnfTokenKind::CloseParen => end - start == 1 && bytes[start] == 41,
            CnfTokenKind::Comma => end - start == 1 && bytes[start] == 44,
            CnfTokenKind::Dot => end - start == 1 && bytes[start] == 46,
            CnfTokenKind::Disjunction => end - start == 1 && bytes[start] == 124,
            CnfTokenKind::Negation => end - start == 1 && bytes[start] == 126,
            CnfTokenKind::Equality => end - start == 1 && bytes[start] == 61,
            CnfTokenKind::Inequality => {
                end - start == 2 && bytes[start] == 33 && bytes[start + 1] == 61
            },
        }
    } else {
        false
    }
}

/// Prefix invariant at a token boundary: every emitted token is exact,
/// ordered, and separated only by closed trivia. The cursor is the end of the
/// last token (or zero before the first token).
spec fn cnf_tokens_prefix(bytes: Seq<u8>, tokens: Seq<CnfToken>, cursor: int) -> bool
    decreases tokens.len()
{
    if tokens.len() == 0 {
        cursor == 0
    } else {
        let prefix = tokens.subrange(0, (tokens.len() - 1) as int);
        let last = tokens[(tokens.len() - 1) as int];
        &&& tokens.len() <= MAX_CNF_TOKENS as nat
        &&& (last.end as int) == cursor
        &&& cnf_tokens_prefix(bytes, prefix, cnf_prefix_gap_start(prefix))
        &&& cnf_token_span_matches(bytes, last)
        &&& cnf_trivia_closed(bytes, cnf_prefix_gap_start(prefix), last.start as int)
    }
}

proof fn lemma_cnf_tokens_prefix_gap_start(
    bytes: Seq<u8>,
    tokens: Seq<CnfToken>,
    cursor: int,
)
    requires cnf_tokens_prefix(bytes, tokens, cursor)
    ensures cnf_prefix_gap_start(tokens) == cursor
{
    reveal(cnf_tokens_prefix);
    if tokens.len() == 0 {
        assert(cursor == 0);
    } else {
        assert(tokens[(tokens.len() - 1) as int].end as int == cursor);
    }
}

/// The returned spans form an exact lexical cover: all gaps are whitespace or
/// comments, and each token span has the declared byte-level shape.
spec fn cnf_token_sequence_span_correspondence(
    bytes: Seq<u8>,
    tokens: Seq<CnfToken>,
) -> bool {
    &&& cnf_tokens_prefix(bytes, tokens, cnf_prefix_gap_start(tokens))
    &&& cnf_trivia_bytes(bytes, cnf_prefix_gap_start(tokens), bytes.len() as int)
}

proof fn lemma_cnf_trivia_after_append(
    bytes: Seq<u8>,
    start: int,
    end: int,
    initial_comment_open: bool,
    comment_open: bool,
    byte: u8,
)
    requires
        0 <= start <= end,
        end < bytes.len(),
        bytes[end] == byte,
        cnf_trivia_after(bytes, start, end, initial_comment_open) == Some(comment_open),
        cnf_ascii_whitespace(byte) || byte == 37 || comment_open,
    ensures cnf_trivia_after(bytes, start, end + 1, initial_comment_open)
        == Some(cnf_trivia_next(comment_open, byte))
    decreases end - start
{
    if start == end {
        assert(comment_open == initial_comment_open);
        assert(cnf_trivia_after(bytes, start, end + 1, initial_comment_open)
            == Some(cnf_trivia_next(initial_comment_open, byte)));
    } else {
        let first = bytes[start];
        let next_comment_open = cnf_trivia_next(initial_comment_open, first);
        if initial_comment_open || cnf_ascii_whitespace(first) || first == 37 {
            assert(cnf_trivia_after(bytes, start, end, initial_comment_open)
                == cnf_trivia_after(bytes, start + 1, end, next_comment_open));
            lemma_cnf_trivia_after_append(
                bytes, start + 1, end, next_comment_open, comment_open, byte,
            );
            assert(cnf_trivia_after(bytes, start, end + 1, initial_comment_open)
                == cnf_trivia_after(bytes, start + 1, end + 1, next_comment_open));
        } else {
            assert(cnf_trivia_after(bytes, start, end, initial_comment_open) == None);
            assert(false);
        }
    }
}

proof fn lemma_cnf_token_prefix_push(
    bytes: Seq<u8>,
    old_tokens: Seq<CnfToken>,
    old_cursor: int,
    token_start: int,
    token: CnfToken,
)
    requires
        cnf_tokens_prefix(bytes, old_tokens, old_cursor),
        old_tokens.len() < MAX_CNF_TOKENS as nat,
        cnf_trivia_closed(bytes, old_cursor, token_start),
        (token.start as int) == token_start,
        cnf_token_span_matches(bytes, token),
    ensures cnf_tokens_prefix(bytes, old_tokens.push(token), token.end as int)
{
    let new_tokens = old_tokens.push(token);
    lemma_cnf_tokens_prefix_gap_start(bytes, old_tokens, old_cursor);
    assert(new_tokens.subrange(0, (new_tokens.len() - 1) as int) =~= old_tokens);
    assert(cnf_tokens_prefix(
        bytes,
        new_tokens,
        token.end as int,
    )) by {
        reveal(cnf_tokens_prefix);
        assert(new_tokens.len() > 0);
        assert(new_tokens[(new_tokens.len() - 1) as int] == token);
        assert(cnf_prefix_gap_start(old_tokens) == old_cursor);
        assert(cnf_tokens_prefix(bytes, old_tokens, cnf_prefix_gap_start(old_tokens)));
    }
}

/// Consume only whitespace and `%` line-comment bytes from `start`. If the
/// result is before EOF, it is the start of a token and no comment is open.
fn skip_cnf_trivia(
    bytes: &Vec<u8>,
    start: usize,
) -> (result: (usize, bool))
    requires start <= bytes.len()
    ensures
        start <= result.0 <= bytes.len(),
        cnf_trivia_bytes(bytes@, start as int, result.0 as int),
        cnf_trivia_after_range(bytes@, start as int, result.0 as int, false) == Some(result.1),
        result.0 < bytes.len() ==> !result.1,
{
    let mut cursor = start;
    let mut comment_open = false;
    while cursor < bytes.len()
        && (cnf_ascii_whitespace_byte(bytes[cursor]) || bytes[cursor] == 37 || comment_open)
        invariant
            start <= cursor <= bytes.len(),
            cnf_trivia_after_range(
                bytes@, start as int, cursor as int, false,
            ) == Some(comment_open),
        decreases bytes.len() - cursor
    {
        let byte = bytes[cursor];
        proof {
            lemma_cnf_trivia_after_append(
                bytes@, start as int, cursor as int, false, comment_open, byte,
            );
        }
        comment_open = cnf_trivia_next_byte(comment_open, byte);
        cursor += 1;
    }
    if cursor < bytes.len() {
        assert(!comment_open);
    }
    (cursor, comment_open)
}

/// Tokenize a bounded ASCII clause-oriented CNF vocabulary while retaining
/// exact source spans. Quoted names, dollar words other than the exact `$false`
/// token, numbers, annotations beyond the listed punctuation, and non-ASCII token
/// bytes are rejected. This function
/// is a standalone F2 refinement and is not called by the TPTP parser or bridge.
fn tokenize_bounded_cnf(bytes: &Vec<u8>) -> (tokens: Option<Vec<CnfToken>>)
    ensures
        tokens.is_some() ==> bytes.len() <= MAX_CNF_SOURCE_BYTES,
        tokens.is_some() ==> tokens.unwrap()@.len() <= MAX_CNF_TOKENS,
        tokens.is_some() ==> cnf_token_sequence_span_correspondence(
            bytes@, tokens.unwrap()@,
        ),
{
    if bytes.len() > MAX_CNF_SOURCE_BYTES { return None; }
    proof { assert(bytes.len() <= MAX_CNF_SOURCE_BYTES); }
    let mut tokens: Vec<CnfToken> = Vec::new();
    let mut cursor: usize = 0;
    while cursor < bytes.len()
        invariant
            cursor <= bytes.len(),
            bytes.len() <= MAX_CNF_SOURCE_BYTES,
            tokens@.len() <= MAX_CNF_TOKENS,
            cnf_tokens_prefix(bytes@, tokens@, cursor as int),
        decreases bytes.len() - cursor
    {
        let (token_start, comment_open) = skip_cnf_trivia(bytes, cursor);
        if token_start == bytes.len() {
            proof {
                lemma_cnf_tokens_prefix_gap_start(bytes@, tokens@, cursor as int);
                assert(cnf_prefix_gap_start(tokens@) == cursor as int);
                assert(cnf_trivia_bytes(
                    bytes@, cursor as int, token_start as int,
                ));
                assert(cnf_trivia_bytes(
                    bytes@, cnf_prefix_gap_start(tokens@), bytes@.len() as int,
                ));
                assert(cnf_token_sequence_span_correspondence(bytes@, tokens@));
            }
            return Some(tokens);
        }
        assert(token_start < bytes.len());
        assert(!comment_open);
        if tokens.len() >= MAX_CNF_TOKENS { return None; }
        let start = token_start;
        let byte = bytes[start];
        if cnf_identifier_start_class_byte(byte).is_some() {
            let mut end = start + 1;
            while end < bytes.len() && cnf_identifier_continue_byte(bytes[end])
                invariant
                    start < end <= bytes.len(),
                    end - start <= MAX_CNF_IDENTIFIER_BYTES,
                decreases bytes.len() - end
            {
                if end - start >= MAX_CNF_IDENTIFIER_BYTES { return None; }
                end += 1;
            }
            let Some(class) = classify_cnf_identifier_span(bytes, start, end) else {
                return None;
            };
            let kind = match class {
                CnfIdentifierClass::LowerWord => CnfTokenKind::LowerWord,
                CnfIdentifierClass::UpperWord => CnfTokenKind::UpperWord,
            };
            let token = CnfToken { kind, start, end };
            proof {
                assert(cnf_trivia_closed(bytes@, cursor as int, start as int)) by {
                    assert(cnf_trivia_bytes(bytes@, cursor as int, start as int));
                    assert(!comment_open);
                }
                assert(cnf_token_span_matches(bytes@, token));
                lemma_cnf_token_prefix_push(
                    bytes@, tokens@, cursor as int, start as int, token,
                );
            }
            tokens.push(token);
            cursor = end;
        } else {
            let (kind, token_end) = match byte {
                40 => (CnfTokenKind::OpenParen, start + 1),
                41 => (CnfTokenKind::CloseParen, start + 1),
                44 => (CnfTokenKind::Comma, start + 1),
                46 => (CnfTokenKind::Dot, start + 1),
                124 => (CnfTokenKind::Disjunction, start + 1),
                126 => (CnfTokenKind::Negation, start + 1),
                61 => (CnfTokenKind::Equality, start + 1),
                36 => {
                    if start + 6 > bytes.len() { return None; }
                    if bytes[start + 1] != 102 || bytes[start + 2] != 97
                        || bytes[start + 3] != 108 || bytes[start + 4] != 115
                        || bytes[start + 5] != 101
                    {
                        return None;
                    }
                    let false_end = start + 6;
                    if false_end < bytes.len()
                        && cnf_identifier_continue_byte(bytes[false_end])
                    {
                        return None;
                    }
                    (CnfTokenKind::FalseKeyword, false_end)
                },
                33 => {
                    if start + 1 >= bytes.len() { return None; }
                    if bytes[start + 1] != 61 { return None; }
                    (CnfTokenKind::Inequality, start + 2)
                },
                _ => return None,
            };
            let token = CnfToken { kind, start, end: token_end };
            proof {
                assert(cnf_trivia_closed(bytes@, cursor as int, start as int)) by {
                    assert(cnf_trivia_bytes(bytes@, cursor as int, start as int));
                    assert(!comment_open);
                }
                assert(cnf_token_span_matches(bytes@, token));
                lemma_cnf_token_prefix_push(
                    bytes@, tokens@, cursor as int, start as int, token,
                );
            }
            tokens.push(token);
            cursor = token_end;
        }
    }
    proof {
        assert(cursor == bytes.len());
        lemma_cnf_tokens_prefix_gap_start(bytes@, tokens@, cursor as int);
        assert(cnf_prefix_gap_start(tokens@) == cursor as int);
        assert(cnf_trivia_bytes(
            bytes@, cnf_prefix_gap_start(tokens@), bytes@.len() as int,
        ));
        assert(cnf_token_sequence_span_correspondence(bytes@, tokens@));
    }
    Some(tokens)
}

fn cnf_token_kind_at(
    tokens: &Vec<CnfToken>,
    index: usize,
    kind: CnfTokenKind,
) -> (found: bool)
    requires index <= tokens.len()
    ensures found == (if index < tokens.len() {
        cnf_token_kind_equal(tokens@[index as int].kind, kind)
    } else { false })
{
    let Some(token) = cnf_token_at(tokens, index) else { return false; };
    let matched = cnf_token_kinds_equal(token.kind, kind);
    proof {
        assert(index < tokens.len());
        assert(token == tokens@[index as int]);
    }
    matched
}

fn cnf_is_keyword(bytes: &Vec<u8>, token: CnfToken) -> (is_cnf: bool)
    requires token.start <= token.end <= bytes.len()
    ensures is_cnf == cnf_keyword_span(bytes@, token)
{
    match token.kind {
        CnfTokenKind::LowerWord => {
            if token.end - token.start != 3 {
                proof {
                    reveal(cnf_keyword_span);
                    assert(!cnf_keyword_span(bytes@, token));
                }
                return false;
            }
            proof { assert(token.start as int + 2 < bytes.len() as int); }
            let Some(first_byte) = cnf_byte_at(bytes, token.start) else { return false; };
            let Some(second_byte) = cnf_byte_at(bytes, token.start + 1) else { return false; };
            let Some(third_byte) = cnf_byte_at(bytes, token.start + 2) else { return false; };
            let first = first_byte == 99;
            let second = second_byte == 110;
            let third = third_byte == 102;
            let is_cnf = first && second && third;
            proof {
                assert(token.end as int == token.start as int + 3);
                assert(token.start + 2 < bytes.len());
                assert(first_byte == bytes@[token.start as int]);
                assert(second_byte == bytes@[token.start as int + 1]);
                assert(third_byte == bytes@[token.start as int + 2]);
                reveal(cnf_keyword_span);
                assert(is_cnf == cnf_keyword_span(bytes@, token));
            }
            is_cnf
        },
        _ => false,
    }
}

fn cnf_keyword_at(bytes: &Vec<u8>, tokens: &Vec<CnfToken>, index: usize) -> (found: bool)
    requires index <= tokens.len()
    ensures found == (if index < tokens.len() {
        cnf_keyword_span(bytes@, tokens@[index as int])
    } else { false })
{
    let Some(token) = cnf_token_at(tokens, index) else { return false; };
    if token.start > token.end || token.end > bytes.len() {
        return false;
    }
    let found = cnf_is_keyword(bytes, token);
    proof {
        assert(token == tokens@[index as int]);
        assert(found == cnf_keyword_span(bytes@, tokens@[index as int]));
    }
    found
}

fn cnf_token_names_equal(
    bytes: &Vec<u8>,
    left: CnfToken,
    right: CnfToken,
) -> (equal: bool)
    ensures equal == cnf_token_name_equal_spec(bytes@, left, right)
{
    if left.start > left.end || left.end > bytes.len()
        || right.start > right.end || right.end > bytes.len()
    {
        proof {
            reveal(cnf_token_name_equal_spec);
            assert(!cnf_token_name_equal_spec(bytes@, left, right));
        }
        return false;
    }
    if left.end - left.start > MAX_CNF_IDENTIFIER_BYTES
        || right.end - right.start > MAX_CNF_IDENTIFIER_BYTES
    {
        proof {
            reveal(cnf_token_name_equal_spec);
            assert(!cnf_token_name_equal_spec(bytes@, left, right));
        }
        return false;
    }
    if !cnf_token_kinds_equal(left.kind, right.kind) {
        proof {
            reveal(cnf_token_name_equal_spec);
            assert(!cnf_token_name_equal_spec(bytes@, left, right));
        }
        return false;
    }
    let left_len = left.end - left.start;
    let right_len = right.end - right.start;
    if left_len != right_len {
        proof {
            reveal(cnf_token_name_equal_spec);
            assert(!cnf_token_name_equal_spec(bytes@, left, right));
        }
        return false;
    }
    let mut offset: usize = 0;
    while offset < left_len
        invariant
            offset <= left_len,
            left.start <= left.end <= bytes.len(),
            right.start <= right.end <= bytes.len(),
            left_len == right_len,
            left_len == left.end - left.start,
            right_len == right.end - right.start,
            left.start as int + offset as int <= left.end as int,
            right.start as int + offset as int <= right.end as int,
            cnf_token_kind_equal(left.kind, right.kind),
            forall|i: int| #![trigger bytes@[(left.start as int) + i]]
                0 <= i < offset as int ==> {
                    &&& (left.start as int) + i < bytes@.len()
                    &&& (right.start as int) + i < bytes@.len()
                    &&& bytes@[(left.start as int) + i]
                        == bytes@[(right.start as int) + i]
                },
        decreases left_len - offset
    {
        proof {
            assert(offset < left_len);
            assert(offset <= bytes.len() - left.start);
            assert(offset <= bytes.len() - right.start);
        }
        if offset > bytes.len() - left.start || offset > bytes.len() - right.start {
            return false;
        }
        let left_index = left.start + offset;
        let right_index = right.start + offset;
        let Some(left_byte) = cnf_byte_at(bytes, left_index) else { return false; };
        let Some(right_byte) = cnf_byte_at(bytes, right_index) else { return false; };
        if left_byte != right_byte {
            proof {
                assert(left_byte == bytes@[left_index as int]);
                assert(right_byte == bytes@[right_index as int]);
                assert(!cnf_token_name_equal_spec(bytes@, left, right)) by {
                    reveal(cnf_token_name_equal_spec);
                    assert(exists|i: int|
                        #![trigger bytes@[(left.start as int) + i]]
                        i == offset as int
                            && bytes@[(left.start as int) + i]
                                != bytes@[(right.start as int) + i]);
                }
            }
            return false;
        }
        proof {
            assert(left_index as int == (left.start as int) + offset as int);
            assert(right_index as int == (right.start as int) + offset as int);
            assert(bytes@[left_index as int] == bytes@[right_index as int]);
        }
        offset += 1;
    }
    proof {
        assert forall|i: int| #![trigger bytes@[(left.start as int) + i]]
            0 <= i < (left.end - left.start) as int
                implies bytes@[(left.start as int) + i]
                    == bytes@[(right.start as int) + i] by {
            assert(i < offset as int);
        }
        reveal(cnf_token_name_equal_spec);
    }
    true
}

spec fn cnf_symbol_bindings_extend(
    old_bindings: Seq<CnfSymbolBinding>,
    new_bindings: Seq<CnfSymbolBinding>,
) -> bool {
    old_bindings.len() <= new_bindings.len()
        && forall|i: int| #![trigger old_bindings[i], new_bindings[i]]
            0 <= i < old_bindings.len()
                ==> old_bindings[i].name == new_bindings[i].name
                    && old_bindings[i].id == new_bindings[i].id
                    && old_bindings[i].arity == new_bindings[i].arity
}

spec fn cnf_variable_bindings_extend(
    old_bindings: Seq<CnfVariableBinding>,
    new_bindings: Seq<CnfVariableBinding>,
) -> bool {
    old_bindings.len() <= new_bindings.len()
        && forall|i: int| #![trigger old_bindings[i], new_bindings[i]]
            0 <= i < old_bindings.len()
                ==> old_bindings[i].name == new_bindings[i].name
                    && old_bindings[i].id == new_bindings[i].id
}

proof fn lemma_cnf_symbol_binding_push(
    bytes: Seq<u8>,
    old_bindings: Seq<CnfSymbolBinding>,
    binding: CnfSymbolBinding,
)
    requires
        cnf_symbol_bindings_valid(bytes, old_bindings),
        old_bindings.len() < MAX_CNF_SIGNATURE_NAMES as nat,
        binding.name.start < binding.name.end <= bytes.len(),
        binding.name.end - binding.name.start <= MAX_CNF_IDENTIFIER_BYTES,
        cnf_token_kind_equal(binding.name.kind, CnfTokenKind::LowerWord),
        binding.id == binding.name.start as u64,
        binding.arity <= 2,
        forall|i: int| #![trigger old_bindings[i]]
            0 <= i < old_bindings.len()
                ==> !cnf_token_name_equal_spec(bytes, old_bindings[i].name, binding.name)
                    && old_bindings[i].id != binding.id,
    ensures cnf_symbol_bindings_valid(bytes, old_bindings.push(binding))
{
    reveal(cnf_symbol_bindings_valid);
    assert forall|i: int| #![trigger old_bindings.push(binding)[i]]
        0 <= i < old_bindings.push(binding).len() implies {
            &&& old_bindings.push(binding)[i].name.start
                < old_bindings.push(binding)[i].name.end <= bytes.len()
            &&& old_bindings.push(binding)[i].name.end
                - old_bindings.push(binding)[i].name.start <= MAX_CNF_IDENTIFIER_BYTES
            &&& cnf_token_kind_equal(
                old_bindings.push(binding)[i].name.kind, CnfTokenKind::LowerWord,
            )
            &&& old_bindings.push(binding)[i].id
                == old_bindings.push(binding)[i].name.start as u64
            &&& old_bindings.push(binding)[i].arity <= 2
        } by {
        if i < old_bindings.len() {
            assert(old_bindings.push(binding)[i] == old_bindings[i]);
        } else {
            assert(i == old_bindings.len() as int);
            assert(old_bindings.push(binding)[i] == binding);
        }
    }
    assert forall|i: int, j: int| #![trigger old_bindings.push(binding)[i], old_bindings.push(binding)[j]]
        0 <= i < j < old_bindings.push(binding).len() implies {
            &&& !cnf_token_name_equal_spec(
                bytes,
                old_bindings.push(binding)[i].name,
                old_bindings.push(binding)[j].name,
            )
            &&& old_bindings.push(binding)[i].id != old_bindings.push(binding)[j].id
        } by {
        if j < old_bindings.len() {
            assert(old_bindings.push(binding)[i] == old_bindings[i]);
            assert(old_bindings.push(binding)[j] == old_bindings[j]);
        } else {
            assert(j == old_bindings.len() as int);
            assert(old_bindings.push(binding)[j] == binding);
            assert(i < old_bindings.len() as int);
        }
    }
}

proof fn lemma_cnf_variable_binding_push(
    bytes: Seq<u8>,
    old_bindings: Seq<CnfVariableBinding>,
    binding: CnfVariableBinding,
)
    requires
        cnf_variable_bindings_valid(bytes, old_bindings),
        old_bindings.len() < MAX_CNF_SIGNATURE_NAMES as nat,
        binding.name.start < binding.name.end <= bytes.len(),
        binding.name.end - binding.name.start <= MAX_CNF_IDENTIFIER_BYTES,
        cnf_token_kind_equal(binding.name.kind, CnfTokenKind::UpperWord),
        binding.id == binding.name.start as u64,
        forall|i: int| #![trigger old_bindings[i]]
            0 <= i < old_bindings.len()
                ==> !cnf_token_name_equal_spec(bytes, old_bindings[i].name, binding.name)
                    && old_bindings[i].id != binding.id,
    ensures cnf_variable_bindings_valid(bytes, old_bindings.push(binding))
{
    reveal(cnf_variable_bindings_valid);
    assert forall|i: int| #![trigger old_bindings.push(binding)[i]]
        0 <= i < old_bindings.push(binding).len() implies {
            &&& old_bindings.push(binding)[i].name.start
                < old_bindings.push(binding)[i].name.end <= bytes.len()
            &&& old_bindings.push(binding)[i].name.end
                - old_bindings.push(binding)[i].name.start <= MAX_CNF_IDENTIFIER_BYTES
            &&& cnf_token_kind_equal(
                old_bindings.push(binding)[i].name.kind, CnfTokenKind::UpperWord,
            )
            &&& old_bindings.push(binding)[i].id
                == old_bindings.push(binding)[i].name.start as u64
        } by {
        if i < old_bindings.len() {
            assert(old_bindings.push(binding)[i] == old_bindings[i]);
        } else {
            assert(i == old_bindings.len() as int);
            assert(old_bindings.push(binding)[i] == binding);
        }
    }
    assert forall|i: int, j: int| #![trigger old_bindings.push(binding)[i], old_bindings.push(binding)[j]]
        0 <= i < j < old_bindings.push(binding).len() implies {
            &&& !cnf_token_name_equal_spec(
                bytes,
                old_bindings.push(binding)[i].name,
                old_bindings.push(binding)[j].name,
            )
            &&& old_bindings.push(binding)[i].id != old_bindings.push(binding)[j].id
        } by {
        if j < old_bindings.len() {
            assert(old_bindings.push(binding)[i] == old_bindings[i]);
            assert(old_bindings.push(binding)[j] == old_bindings[j]);
        } else {
            assert(j == old_bindings.len() as int);
            assert(old_bindings.push(binding)[j] == binding);
            assert(i < old_bindings.len() as int);
        }
    }
}

fn intern_cnf_symbol(
    bytes: &Vec<u8>,
    bindings: &mut Vec<CnfSymbolBinding>,
    name: CnfToken,
    arity: usize,
) -> (id: Option<u64>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        cnf_symbol_bindings_valid(bytes@, bindings@),
    ensures
        cnf_symbol_bindings_valid(bytes@, final(bindings)@),
        cnf_symbol_bindings_extend(old(bindings)@, final(bindings)@),
        id.is_some() ==> cnf_symbol_binding_resolves(
            bytes@, final(bindings)@, name, arity, id.unwrap(),
        ),
    decreases MAX_CNF_SIGNATURE_NAMES - bindings.len()
{
    if name.start >= name.end || name.end > bytes.len()
        || name.end - name.start > MAX_CNF_IDENTIFIER_BYTES || arity > 2
        || !cnf_token_kinds_equal(name.kind, CnfTokenKind::LowerWord)
    {
        return None;
    }
    proof {
        assert(name.start <= name.end);
        assert(name.end <= bytes.len());
    }
    let mut index: usize = 0;
    while index < bindings.len()
        invariant
            index <= bindings.len(),
            bindings.len() <= MAX_CNF_SIGNATURE_NAMES,
            cnf_symbol_bindings_valid(bytes@, bindings@),
            forall|i: int| #![trigger bindings@[i]]
                0 <= i < index as int
                    ==> !cnf_token_name_equal_spec(bytes@, bindings@[i].name, name),
            forall|i: int| #![trigger bindings@[i]]
                0 <= i < index as int ==> bindings@[i].id != name.start as u64,
        decreases bindings.len() - index
    {
        let binding = bindings[index];
        proof {
            assert(binding.name.start <= binding.name.end);
            assert(binding.name.end <= bytes.len());
        }
        let same_name = cnf_token_names_equal(bytes, binding.name, name);
        if same_name {
            if binding.arity != arity { return None; }
            proof {
                assert(cnf_token_name_equal_spec(bytes@, binding.name, name));
                assert(exists|i: int| #![trigger bindings@[i]]
                    i == index as int
                        && 0 <= i < bindings@.len()
                        && bindings@[i].id == binding.id
                        && bindings@[i].arity == arity
                        && cnf_token_name_equal_spec(bytes@, bindings@[i].name, name));
                assert(cnf_symbol_binding_resolves(
                    bytes@, bindings@, name, arity, binding.id,
                ));
            }
            return Some(binding.id);
        }
        if binding.id == name.start as u64 { return None; }
        proof {
            assert(!cnf_token_name_equal_spec(bytes@, binding.name, name));
        }
        index += 1;
    }
    if bindings.len() >= MAX_CNF_SIGNATURE_NAMES { return None; }
    let ghost old_bindings = bindings@;
    let binding = CnfSymbolBinding { name, id: name.start as u64, arity };
    bindings.push(binding);
    proof {
        lemma_cnf_symbol_binding_push(bytes@, old_bindings, binding);
        assert(cnf_symbol_bindings_extend(old_bindings, bindings@));
        let last = bindings@.len() as int - 1;
        assert(last == old_bindings.len() as int);
        assert(bindings@[last] == binding);
        assert(cnf_token_name_equal_spec(bytes@, binding.name, name));
        assert(exists|i: int| #![trigger bindings@[i]]
            i == last
                && 0 <= i < bindings@.len()
                && bindings@[i].id == binding.id
                && bindings@[i].arity == arity
                && cnf_token_name_equal_spec(bytes@, bindings@[i].name, name));
        assert(cnf_symbol_binding_resolves(
            bytes@, bindings@, name, arity, binding.id,
        ));
    }
    Some(binding.id)
}

fn intern_cnf_variable(
    bytes: &Vec<u8>,
    bindings: &mut Vec<CnfVariableBinding>,
    name: CnfToken,
) -> (id: Option<u64>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        cnf_variable_bindings_valid(bytes@, bindings@),
    ensures
        cnf_variable_bindings_valid(bytes@, final(bindings)@),
        cnf_variable_bindings_extend(old(bindings)@, final(bindings)@),
        id.is_some() ==> cnf_variable_binding_resolves(
            bytes@, final(bindings)@, name, id.unwrap(),
        ),
    decreases MAX_CNF_SIGNATURE_NAMES - bindings.len()
{
    if name.start >= name.end || name.end > bytes.len()
        || name.end - name.start > MAX_CNF_IDENTIFIER_BYTES
        || !cnf_token_kinds_equal(name.kind, CnfTokenKind::UpperWord)
    {
        return None;
    }
    let mut index: usize = 0;
    while index < bindings.len()
        invariant
            index <= bindings.len(),
            bindings.len() <= MAX_CNF_SIGNATURE_NAMES,
            cnf_variable_bindings_valid(bytes@, bindings@),
            forall|i: int| #![trigger bindings@[i]]
                0 <= i < index as int
                    ==> !cnf_token_name_equal_spec(bytes@, bindings@[i].name, name),
            forall|i: int| #![trigger bindings@[i]]
                0 <= i < index as int ==> bindings@[i].id != name.start as u64,
        decreases bindings.len() - index
    {
        let binding = bindings[index];
        let same_name = cnf_token_names_equal(bytes, binding.name, name);
        if same_name {
            proof {
                assert(cnf_token_name_equal_spec(bytes@, binding.name, name));
                assert(exists|i: int| #![trigger bindings@[i]]
                    i == index as int
                        && 0 <= i < bindings@.len()
                        && bindings@[i].id == binding.id
                        && cnf_token_name_equal_spec(bytes@, bindings@[i].name, name));
                assert(cnf_variable_binding_resolves(
                    bytes@, bindings@, name, binding.id,
                ));
            }
            return Some(binding.id);
        }
        if binding.id == name.start as u64 { return None; }
        proof {
            assert(!cnf_token_name_equal_spec(bytes@, binding.name, name));
        }
        index += 1;
    }
    if bindings.len() >= MAX_CNF_SIGNATURE_NAMES { return None; }
    let ghost old_bindings = bindings@;
    let binding = CnfVariableBinding { name, id: name.start as u64 };
    bindings.push(binding);
    proof {
        lemma_cnf_variable_binding_push(bytes@, old_bindings, binding);
        assert(cnf_variable_bindings_extend(old_bindings, bindings@));
        let last = bindings@.len() as int - 1;
        assert(last == old_bindings.len() as int);
        assert(bindings@[last] == binding);
        assert(cnf_token_name_equal_spec(bytes@, binding.name, name));
        assert(exists|i: int| #![trigger bindings@[i]]
            i == last
                && 0 <= i < bindings@.len()
                && bindings@[i].id == binding.id
                && cnf_token_name_equal_spec(bytes@, bindings@[i].name, name));
        assert(cnf_variable_binding_resolves(
            bytes@, bindings@, name, binding.id,
        ));
    }
    Some(binding.id)
}

fn lower_cnf_term_syntax(
    bytes: &Vec<u8>,
    syntax: &CnfTermSyntax,
    functions: &mut Vec<CnfSymbolBinding>,
    variables: &mut Vec<CnfVariableBinding>,
) -> (result: Option<ExecTerm>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        cnf_symbol_bindings_valid(bytes@, functions@),
        cnf_variable_bindings_valid(bytes@, variables@),
    ensures
        cnf_symbol_bindings_valid(bytes@, final(functions)@),
        cnf_variable_bindings_valid(bytes@, final(variables)@),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(functions)@, final(functions)@,
        ),
        result.is_some() ==> cnf_variable_bindings_extend(
            old(variables)@, final(variables)@,
        ),
        result.is_some() ==> cnf_term_syntax_maps_to_ir(
            bytes@, *syntax, view(result.unwrap()),
            final(functions)@, final(variables)@,
        ),
decreases *syntax
{
    let ghost initial_functions = functions@;
    let ghost initial_variables = variables@;
    match syntax {
        CnfTermSyntax::Variable(name) => {
            let Some(id) = intern_cnf_variable(bytes, variables, *name) else {
                return None;
            };
            let term = ExecTerm::Var(id);
            proof {
                assert(cnf_term_syntax_maps_to_ir(
                    bytes@, *syntax, view(term), functions@, variables@,
                ));
                assert(cnf_symbol_bindings_extend(initial_functions, functions@));
                assert(cnf_variable_bindings_extend(initial_variables, variables@));
            }
            Some(term)
        },
        CnfTermSyntax::Constant(name) => {
            let Some(id) = intern_cnf_symbol(bytes, functions, *name, 0) else {
                return None;
            };
            let term = ExecTerm::Const(id);
            proof {
                assert(cnf_term_syntax_maps_to_ir(
                    bytes@, *syntax, view(term), functions@, variables@,
                ));
                assert(cnf_symbol_bindings_extend(initial_functions, functions@));
                assert(cnf_variable_bindings_extend(initial_variables, variables@));
            }
            Some(term)
        },
        CnfTermSyntax::UnaryFunction(name, child) => {
            let Some(child_ir) = lower_cnf_term_syntax(bytes, child, functions, variables) else {
                return None;
            };
            let ghost child_functions = functions@;
            let ghost child_variables = variables@;
            let ghost before_intern_functions = functions@;
            let ghost before_intern_variables = variables@;
            let Some(id) = intern_cnf_symbol(bytes, functions, *name, 1) else {
                return None;
            };
            proof {
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, before_intern_functions, functions@,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, before_intern_variables, variables@,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@,
                    **child,
                    view(child_ir),
                    child_functions,
                    functions@,
                    child_variables,
                    variables@,
                );
            }
            let term = ExecTerm::App1(id, Box::new(child_ir));
            proof {
                assert(cnf_term_syntax_maps_to_ir(
                    bytes@, *syntax, view(term), functions@, variables@,
                ));
            }
            Some(term)
        },
        CnfTermSyntax::BinaryFunction(name, left, right) => {
            let Some(left_ir) = lower_cnf_term_syntax(bytes, left, functions, variables) else {
                return None;
            };
            let ghost left_functions = functions@;
            let ghost left_variables = variables@;
            let Some(right_ir) = lower_cnf_term_syntax(bytes, right, functions, variables) else {
                return None;
            };
            let ghost right_functions = functions@;
            let ghost right_variables = variables@;
            proof {
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), left_functions, right_functions,
                    left_variables, right_variables,
                );
            }
            let ghost before_parent_functions = functions@;
            let ghost before_parent_variables = variables@;
            let Some(id) = intern_cnf_symbol(bytes, functions, *name, 2) else {
                return None;
            };
            proof {
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, left_functions, right_functions,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, right_functions, before_parent_functions,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, before_parent_functions, functions@,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, left_variables, right_variables,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, right_variables, before_parent_variables,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, before_parent_variables, variables@,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), right_functions, functions@,
                    right_variables, variables@,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **right, view(right_ir), right_functions, functions@,
                    right_variables, variables@,
                );
            }
            let term = ExecTerm::App2(id, Box::new(left_ir), Box::new(right_ir));
            proof {
                assert(cnf_term_syntax_maps_to_ir(
                    bytes@, *syntax, view(term), functions@, variables@,
                ));
            }
            Some(term)
        },
    }
}

fn lower_cnf_atom_syntax(
    bytes: &Vec<u8>,
    syntax: &CnfAtomSyntax,
    functions: &mut Vec<CnfSymbolBinding>,
    predicates: &mut Vec<CnfSymbolBinding>,
    variables: &mut Vec<CnfVariableBinding>,
) -> (result: Option<ExecAtom>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        cnf_symbol_bindings_valid(bytes@, functions@),
        cnf_symbol_bindings_valid(bytes@, predicates@),
        cnf_variable_bindings_valid(bytes@, variables@),
    ensures
        cnf_symbol_bindings_valid(bytes@, final(functions)@),
        cnf_symbol_bindings_valid(bytes@, final(predicates)@),
        cnf_variable_bindings_valid(bytes@, final(variables)@),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(functions)@, final(functions)@,
        ),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(predicates)@, final(predicates)@,
        ),
        result.is_some() ==> cnf_variable_bindings_extend(
            old(variables)@, final(variables)@,
        ),
        result.is_some() ==> cnf_atom_syntax_maps_to_ir(
            bytes@, *syntax, view_atom(result.unwrap()),
            final(functions)@, final(predicates)@, final(variables)@,
        ),
{
    let ghost initial_functions = functions@;
    let ghost initial_predicates = predicates@;
    let ghost initial_variables = variables@;
    match syntax {
        CnfAtomSyntax::NullaryPredicate(name) => {
            let Some(id) = intern_cnf_symbol(bytes, predicates, *name, 0) else {
                return None;
            };
            let atom = ExecAtom::Pred0(id);
            proof {
                assert(cnf_symbol_bindings_extend(initial_functions, functions@));
                assert(cnf_variable_bindings_extend(initial_variables, variables@));
                assert(cnf_atom_syntax_maps_to_ir(
                    bytes@, *syntax, view_atom(atom),
                    functions@, predicates@, variables@,
                ));
            }
            Some(atom)
        },
        CnfAtomSyntax::UnaryPredicate(name, arg) => {
            let Some(arg_ir) = lower_cnf_term_syntax(bytes, arg, functions, variables) else {
                return None;
            };
            let ghost arg_functions = functions@;
            let ghost arg_variables = variables@;
            let Some(id) = intern_cnf_symbol(bytes, predicates, *name, 1) else {
                return None;
            };
            proof {
                assert(cnf_symbol_bindings_extend(arg_functions, functions@));
                assert(cnf_variable_bindings_extend(arg_variables, variables@));
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **arg, view(arg_ir), arg_functions, functions@,
                    arg_variables, variables@,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, arg_functions, functions@,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, arg_variables, variables@,
                );
                assert(cnf_atom_syntax_maps_to_ir(
                    bytes@, *syntax, view_atom(ExecAtom::Pred1(id, Box::new(arg_ir))),
                    functions@, predicates@, variables@,
                ));
            }
            Some(ExecAtom::Pred1(id, Box::new(arg_ir)))
        },
        CnfAtomSyntax::BinaryPredicate(name, left, right) => {
            let Some(left_ir) = lower_cnf_term_syntax(bytes, left, functions, variables) else {
                return None;
            };
            let ghost left_functions = functions@;
            let ghost left_variables = variables@;
            let Some(right_ir) = lower_cnf_term_syntax(bytes, right, functions, variables) else {
                return None;
            };
            let ghost right_functions = functions@;
            let ghost right_variables = variables@;
            proof {
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), left_functions, right_functions,
                    left_variables, right_variables,
                );
            }
            let Some(id) = intern_cnf_symbol(bytes, predicates, *name, 2) else {
                return None;
            };
            proof {
                assert(cnf_symbol_bindings_extend(right_functions, functions@));
                assert(cnf_variable_bindings_extend(right_variables, variables@));
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), right_functions, functions@,
                    right_variables, variables@,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **right, view(right_ir), right_functions, functions@,
                    right_variables, variables@,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, left_functions, right_functions,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, right_functions, functions@,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, left_variables, right_variables,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, right_variables, variables@,
                );
                assert(cnf_atom_syntax_maps_to_ir(
                    bytes@,
                    *syntax,
                    view_atom(ExecAtom::Pred2(
                        id, Box::new(left_ir), Box::new(right_ir),
                    )),
                    functions@,
                    predicates@,
                    variables@,
                ));
            }
            Some(ExecAtom::Pred2(id, Box::new(left_ir), Box::new(right_ir)))
        },
        CnfAtomSyntax::Equality(left, right) => {
            let Some(left_ir) = lower_cnf_term_syntax(bytes, left, functions, variables) else {
                return None;
            };
            let ghost left_functions = functions@;
            let ghost left_variables = variables@;
            let Some(right_ir) = lower_cnf_term_syntax(bytes, right, functions, variables) else {
                return None;
            };
            let ghost right_functions = functions@;
            let ghost right_variables = variables@;
            proof {
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), left_functions, right_functions,
                    left_variables, right_variables,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **left, view(left_ir), right_functions, functions@,
                    right_variables, variables@,
                );
                lemma_cnf_term_mapping_survives_extension(
                    bytes@, **right, view(right_ir), right_functions, functions@,
                    right_variables, variables@,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, left_functions, right_functions,
                );
                lemma_cnf_symbol_bindings_extend_transitive(
                    initial_functions, right_functions, functions@,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, left_variables, right_variables,
                );
                lemma_cnf_variable_bindings_extend_transitive(
                    initial_variables, right_variables, variables@,
                );
                assert(cnf_symbol_bindings_extend(initial_predicates, predicates@));
                assert(cnf_atom_syntax_maps_to_ir(
                    bytes@,
                    *syntax,
                    view_atom(ExecAtom::Eq(left_ir, right_ir)),
                    functions@,
                    predicates@,
                    variables@,
                ));
            }
            Some(ExecAtom::Eq(left_ir, right_ir))
        },
    }
}

fn lower_cnf_literal_syntax(
    bytes: &Vec<u8>,
    syntax: &CnfLiteralSyntax,
    functions: &mut Vec<CnfSymbolBinding>,
    predicates: &mut Vec<CnfSymbolBinding>,
    variables: &mut Vec<CnfVariableBinding>,
) -> (result: Option<ExecLiteral>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        cnf_symbol_bindings_valid(bytes@, functions@),
        cnf_symbol_bindings_valid(bytes@, predicates@),
        cnf_variable_bindings_valid(bytes@, variables@),
    ensures
        cnf_symbol_bindings_valid(bytes@, final(functions)@),
        cnf_symbol_bindings_valid(bytes@, final(predicates)@),
        cnf_variable_bindings_valid(bytes@, final(variables)@),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(functions)@, final(functions)@,
        ),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(predicates)@, final(predicates)@,
        ),
        result.is_some() ==> cnf_variable_bindings_extend(
            old(variables)@, final(variables)@,
        ),
        result.is_some() ==> cnf_literal_syntax_maps_to_ir(
            bytes@, *syntax, view_literal(result.unwrap()),
            final(functions)@, final(predicates)@, final(variables)@,
        ),
{
    let ghost initial_functions = functions@;
    let ghost initial_predicates = predicates@;
    let ghost initial_variables = variables@;
    let Some(atom) = lower_cnf_atom_syntax(
        bytes, &syntax.atom, functions, predicates, variables,
    ) else {
        return None;
    };
    let literal = ExecLiteral { positive: syntax.positive, atom };
    proof {
        assert(cnf_symbol_bindings_extend(initial_functions, functions@));
        assert(cnf_symbol_bindings_extend(initial_predicates, predicates@));
        assert(cnf_variable_bindings_extend(initial_variables, variables@));
        assert(cnf_literal_syntax_maps_to_ir(
            bytes@, *syntax, view_literal(literal), functions@, predicates@, variables@,
        ));
    }
    Some(literal)
}

fn lower_cnf_clause_syntax(
    bytes: &Vec<u8>,
    syntax: &Vec<CnfLiteralSyntax>,
    functions: &mut Vec<CnfSymbolBinding>,
    predicates: &mut Vec<CnfSymbolBinding>,
    variables: &mut Vec<CnfVariableBinding>,
) -> (result: Option<ExecClause>)
    requires
        bytes.len() <= MAX_CNF_SOURCE_BYTES,
        syntax.len() <= MAX_CNF_LITERALS,
        cnf_symbol_bindings_valid(bytes@, functions@),
        cnf_symbol_bindings_valid(bytes@, predicates@),
        cnf_variable_bindings_valid(bytes@, variables@),
    ensures
        cnf_symbol_bindings_valid(bytes@, final(functions)@),
        cnf_symbol_bindings_valid(bytes@, final(predicates)@),
        cnf_variable_bindings_valid(bytes@, final(variables)@),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(functions)@, final(functions)@,
        ),
        result.is_some() ==> cnf_symbol_bindings_extend(
            old(predicates)@, final(predicates)@,
        ),
        result.is_some() ==> cnf_variable_bindings_extend(
            old(variables)@, final(variables)@,
        ),
        result.is_some() ==> cnf_clause_syntax_maps_to_ir(
            bytes@, syntax@, result.unwrap(),
            final(functions)@, final(predicates)@, final(variables)@,
        ),
{
    let ghost initial_functions = functions@;
    let ghost initial_predicates = predicates@;
    let ghost initial_variables = variables@;
    let mut literals: Vec<ExecLiteral> = Vec::new();
    let mut index: usize = 0;
    proof {
        assert(cnf_literal_prefix_maps_to_ir(
            bytes@, syntax@, literals@, functions@, predicates@, variables@,
        ));
    }
    while index < syntax.len()
        invariant
            index <= syntax.len(),
            bytes.len() <= MAX_CNF_SOURCE_BYTES,
            syntax.len() <= MAX_CNF_LITERALS,
            literals@.len() == index as nat,
            cnf_symbol_bindings_valid(bytes@, functions@),
            cnf_symbol_bindings_valid(bytes@, predicates@),
            cnf_variable_bindings_valid(bytes@, variables@),
            cnf_symbol_bindings_extend(initial_functions, functions@),
            cnf_symbol_bindings_extend(initial_predicates, predicates@),
            cnf_variable_bindings_extend(initial_variables, variables@),
            cnf_literal_prefix_maps_to_ir(
                bytes@, syntax@, literals@, functions@, predicates@, variables@,
            ),
        decreases syntax.len() - index
    {
        let ghost before_functions = functions@;
        let ghost before_predicates = predicates@;
        let ghost before_variables = variables@;
        let ghost old_literals = literals@;
        let Some(literal) = lower_cnf_literal_syntax(
            bytes, &syntax[index], functions, predicates, variables,
        ) else {
            return None;
        };
        proof {
            lemma_cnf_literal_prefix_mapping_survives_extension(
                bytes@, syntax@, old_literals,
                before_functions, functions@,
                before_predicates, predicates@,
                before_variables, variables@,
            );
            lemma_cnf_symbol_bindings_extend_transitive(
                initial_functions, before_functions, functions@,
            );
            lemma_cnf_symbol_bindings_extend_transitive(
                initial_predicates, before_predicates, predicates@,
            );
            lemma_cnf_variable_bindings_extend_transitive(
                initial_variables, before_variables, variables@,
            );
        }
        literals.push(literal);
        proof {
            assert(literals@.len() == old_literals.len() + 1);
            assert(literals@.subrange(0, old_literals.len() as int) =~= old_literals);
            assert(literals@[index as int] == literal);
            assert(cnf_literal_syntax_maps_to_ir(
                bytes@,
                syntax@[index as int],
                view_literal(literal),
                functions@,
                predicates@,
                variables@,
            ));
            assert(cnf_literal_prefix_maps_to_ir(
                bytes@, syntax@, literals@, functions@, predicates@, variables@,
            )) by {
                reveal(cnf_literal_prefix_maps_to_ir);
                assert forall|i: int| #![trigger literals@[i]]
                    0 <= i < literals@.len() implies cnf_literal_syntax_maps_to_ir(
                        bytes@,
                        syntax@[i],
                        view_literal(literals@[i]),
                        functions@,
                        predicates@,
                        variables@,
                    ) by {
                    if i < old_literals.len() as int {
                        assert(old_literals[i] == literals@[i]);
                    } else {
                        assert(i == index as int);
                        assert(literals@[i] == literal);
                    }
                }
            }
        }
        index += 1;
    }
    let clause = ExecClause { literals };
    proof {
        assert(clause.literals@.len() == syntax@.len());
        assert(cnf_clause_syntax_maps_to_ir(
            bytes@, syntax@, clause, functions@, predicates@, variables@,
        )) by {
            reveal(cnf_clause_syntax_maps_to_ir);
            assert(cnf_literal_prefix_maps_to_ir(
                bytes@, syntax@, clause.literals@, functions@, predicates@, variables@,
            ));
        }
    }
    Some(clause)
}

fn parse_cnf_term_syntax(
    tokens: &Vec<CnfToken>,
    cursor: usize,
    depth: usize,
) -> (result: (Option<CnfTermSyntax>, usize))
    requires cursor <= tokens.len(), depth <= MAX_CNF_TERM_DEPTH
    ensures
        result.1 <= tokens.len(),
        result.0.is_some() ==> result.1 > cursor,
        result.0.is_some() ==> cnf_term_syntax_matches(
            tokens@, cursor as int, result.1 as int, result.0.unwrap(),
        ),
    decreases MAX_CNF_TERM_DEPTH - depth
{
    if cursor >= tokens.len() {
        return (None, cursor);
    }
    let Some(head) = cnf_token_at(tokens, cursor) else { return (None, cursor); };
    proof { assert(head == tokens@[cursor as int]); }
    match head.kind {
        CnfTokenKind::UpperWord => {
            let term = CnfTermSyntax::Variable(head);
            proof {
                reveal(cnf_term_syntax_token_count);
                reveal(cnf_term_syntax_matches);
                assert(cnf_term_syntax_matches(
                    tokens@, cursor as int, cursor as int + 1, term,
                ));
            }
            (Some(term), cursor + 1)
        },
        CnfTokenKind::LowerWord => {
            if !cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::OpenParen) {
                let term = CnfTermSyntax::Constant(head);
                proof {
                    reveal(cnf_term_syntax_token_count);
                    reveal(cnf_term_syntax_matches);
                    assert(cnf_term_syntax_matches(
                        tokens@, cursor as int, cursor as int + 1, term,
                    ));
                }
                return (Some(term), cursor + 1);
            }
            if depth >= MAX_CNF_TERM_DEPTH {
                return (None, cursor);
            }
            let (arguments, next) = parse_cnf_argument_list(tokens, cursor + 1, depth + 1);
            let Some((first, second)) = arguments else {
                return (None, cursor);
            };
            proof {
                assert(cnf_argument_list_syntax_matches(
                    tokens@, cursor as int + 1, next as int, first, second,
                ));
                lemma_cnf_function_syntax_matches_arguments(
                    tokens@, cursor as int, next as int, head, first, second,
                );
            }
            let term = make_cnf_function_syntax(head, first, second);
            (Some(term), next)
        },
        _ => (None, cursor),
    }
}

fn parse_cnf_argument_list(
    tokens: &Vec<CnfToken>,
    open_index: usize,
    depth: usize,
) -> (result: (Option<(CnfTermSyntax, Option<CnfTermSyntax>)>, usize))
    requires
        open_index <= tokens.len(),
        depth <= MAX_CNF_TERM_DEPTH,
    ensures
        result.1 <= tokens.len(),
        result.0.is_some() ==> result.1 > open_index,
        result.0.is_some() ==> cnf_argument_list_syntax_matches(
            tokens@,
            open_index as int,
            result.1 as int,
            result.0.unwrap().0,
            result.0.unwrap().1,
        ),
    decreases MAX_CNF_TERM_DEPTH - depth
{
    if depth >= MAX_CNF_TERM_DEPTH
        || !cnf_token_kind_at(tokens, open_index, CnfTokenKind::OpenParen)
    {
        return (None, open_index);
    }
    let first_start = open_index + 1;
    let (first_result, first_end) = parse_cnf_term_syntax(tokens, first_start, depth + 1);
    let Some(first) = first_result else { return (None, open_index); };
    if cnf_token_kind_at(tokens, first_end, CnfTokenKind::Comma) {
        let second_start = first_end + 1;
        let (second_result, second_end) = parse_cnf_term_syntax(tokens, second_start, depth + 1);
        let Some(second) = second_result else { return (None, open_index); };
        if !cnf_token_kind_at(tokens, second_end, CnfTokenKind::CloseParen) {
            return (None, open_index);
        }
        let next = second_end + 1;
        let parsed = (first, Some(second));
        proof {
            assert(cnf_argument_list_syntax_matches(
                tokens@, open_index as int, next as int, parsed.0, parsed.1,
            ));
        }
        (Some(parsed), next)
    } else if cnf_token_kind_at(tokens, first_end, CnfTokenKind::CloseParen) {
        let next = first_end + 1;
        let parsed = (first, None);
        proof {
            assert(cnf_argument_list_syntax_matches(
                tokens@, open_index as int, next as int, parsed.0, parsed.1,
            ));
        }
        (Some(parsed), next)
    } else {
        (None, open_index)
    }
}

fn parse_cnf_atom_syntax(
    tokens: &Vec<CnfToken>,
    cursor: usize,
    depth: usize,
) -> (result: (Option<(CnfAtomSyntax, bool)>, usize))
    requires cursor <= tokens.len(), depth <= MAX_CNF_TERM_DEPTH
    ensures
        result.1 <= tokens.len(),
        result.0.is_some() ==> result.1 > cursor,
        result.0.is_some() ==> cnf_atom_parse_syntax_matches(
            tokens@, cursor as int, result.1 as int,
            result.0.unwrap().0, result.0.unwrap().1,
        ),
    decreases MAX_CNF_TERM_DEPTH - depth
{
    if cursor >= tokens.len() {
        return (None, cursor);
    }
    let Some(head) = cnf_token_at(tokens, cursor) else { return (None, cursor); };
    proof { assert(head == tokens@[cursor as int]); }
    match head.kind {
      CnfTokenKind::LowerWord => {
        if cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::OpenParen) {
            if depth >= MAX_CNF_TERM_DEPTH {
                return (None, cursor);
            }
            let (arguments, after_args) = parse_cnf_argument_list(
                tokens, cursor + 1, depth + 1,
            );
            let Some((first, second)) = arguments else {
                return (None, cursor);
            };
            proof {
                assert(cnf_argument_list_syntax_matches(
                    tokens@, cursor as int + 1, after_args as int, first, second,
                ));
            }
            let is_eq = cnf_token_kind_at(tokens, after_args, CnfTokenKind::Equality);
            let is_neq = cnf_token_kind_at(tokens, after_args, CnfTokenKind::Inequality);
            if is_eq || is_neq {
                if depth >= MAX_CNF_TERM_DEPTH {
                    return (None, cursor);
                }
                let (right_result, right_end) = parse_cnf_term_syntax(
                    tokens, after_args + 1, depth + 1,
                );
                let Some(right) = right_result else { return (None, cursor); };
                proof {
                    lemma_cnf_function_syntax_matches_arguments(
                        tokens@, cursor as int, after_args as int, head, first, second,
                    );
                }
                let left = make_cnf_function_syntax(head, first, second);
                let atom = CnfAtomSyntax::Equality(Box::new(left), Box::new(right));
                let base_positive = is_eq;
                proof {
                    reveal(cnf_atom_parse_syntax_matches);
                    reveal(cnf_atom_syntax_matches);
                    assert(cnf_atom_parse_syntax_matches(
                        tokens@, cursor as int, right_end as int, atom, base_positive,
                    ));
                }
                (Some((atom, base_positive)), right_end)
            } else {
                proof {
                    lemma_cnf_predicate_syntax_matches_arguments(
                        tokens@, cursor as int, after_args as int, head, first, second,
                    );
                }
                let atom = make_cnf_predicate_syntax(head, first, second);
                proof {
                    reveal(cnf_atom_parse_syntax_matches);
                    assert(cnf_atom_parse_syntax_matches(
                        tokens@, cursor as int, after_args as int, atom, true,
                    ));
                }
                (Some((atom, true)), after_args)
            }
        } else {
            let is_eq = cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::Equality);
            let is_neq = cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::Inequality);
            if is_eq || is_neq {
                if depth >= MAX_CNF_TERM_DEPTH {
                    return (None, cursor);
                }
                let (right_result, right_end) = parse_cnf_term_syntax(
                    tokens, cursor + 2, depth + 1,
                );
                let Some(right) = right_result else { return (None, cursor); };
                let left = CnfTermSyntax::Constant(head);
                proof {
                    reveal(cnf_term_syntax_token_count);
                    reveal(cnf_term_syntax_matches);
                    assert(cnf_term_syntax_matches(
                        tokens@, cursor as int, cursor as int + 1, left,
                    ));
                }
                let atom = CnfAtomSyntax::Equality(Box::new(left), Box::new(right));
                let base_positive = is_eq;
                proof {
                    assert(cnf_atom_parse_syntax_matches(
                        tokens@, cursor as int, right_end as int, atom, base_positive,
                    ));
                }
                (Some((atom, base_positive)), right_end)
            } else {
                let atom = CnfAtomSyntax::NullaryPredicate(head);
                proof {
                    reveal(cnf_atom_syntax_matches);
                    reveal(cnf_atom_parse_syntax_matches);
                    assert(cnf_atom_parse_syntax_matches(
                        tokens@, cursor as int, cursor as int + 1, atom, true,
                    ));
                }
                (Some((atom, true)), cursor + 1)
            }
        }
      },
      CnfTokenKind::UpperWord => {
        let is_eq = cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::Equality);
        let is_neq = cnf_token_kind_at(tokens, cursor + 1, CnfTokenKind::Inequality);
        if !is_eq && !is_neq {
            return (None, cursor);
        }
        if depth >= MAX_CNF_TERM_DEPTH {
            return (None, cursor);
        }
        let (right_result, right_end) = parse_cnf_term_syntax(tokens, cursor + 2, depth + 1);
        let Some(right) = right_result else { return (None, cursor); };
        let left = CnfTermSyntax::Variable(head);
        proof {
            reveal(cnf_term_syntax_token_count);
            reveal(cnf_term_syntax_matches);
            assert(cnf_term_syntax_matches(
                tokens@, cursor as int, cursor as int + 1, left,
            ));
        }
        let atom = CnfAtomSyntax::Equality(Box::new(left), Box::new(right));
        let base_positive = is_eq;
        proof {
            reveal(cnf_atom_parse_syntax_matches);
            reveal(cnf_atom_syntax_matches);
            assert(cnf_atom_parse_syntax_matches(
                tokens@, cursor as int, right_end as int, atom, base_positive,
            ));
        }
        (Some((atom, base_positive)), right_end)
      },
      _ => (None, cursor),
    }
}

fn parse_cnf_literal_syntax(
    tokens: &Vec<CnfToken>,
    cursor: usize,
    depth: usize,
) -> (result: (Option<CnfLiteralSyntax>, usize))
    requires cursor <= tokens.len(), depth <= MAX_CNF_TERM_DEPTH
    ensures
        result.1 <= tokens.len(),
        result.0.is_some() ==> result.1 > cursor,
        result.0.is_some() ==> cnf_literal_syntax_matches(
            tokens@, cursor as int, result.1 as int, result.0.unwrap(),
        ),
    decreases MAX_CNF_TERM_DEPTH - depth
{
    if depth >= MAX_CNF_TERM_DEPTH {
        return (None, cursor);
    }
    let negated = cnf_token_kind_at(tokens, cursor, CnfTokenKind::Negation);
    let atom_start = if negated { cursor + 1 } else { cursor };
    if cnf_token_kind_at(tokens, atom_start, CnfTokenKind::Negation) {
        return (None, cursor);
    }
    let (atom_result, next) = parse_cnf_atom_syntax(tokens, atom_start, depth + 1);
    let Some((atom, base_positive)) = atom_result else { return (None, cursor); };
    let literal = CnfLiteralSyntax { positive: base_positive != negated, atom };
    proof {
        assert(cnf_literal_syntax_matches(
            tokens@, cursor as int, next as int, literal,
        ));
    }
    (Some(literal), next)
}

fn parse_cnf_clause_syntax(
    tokens: &Vec<CnfToken>,
    start: usize,
    depth: usize,
) -> (result: (Option<Vec<CnfLiteralSyntax>>, usize))
    requires start <= tokens.len(), depth <= MAX_CNF_TERM_DEPTH
    ensures
        result.1 <= tokens.len(),
        result.0.is_some() ==> cnf_clause_syntax_matches(
            tokens@, start as int, result.1 as int, result.0.unwrap()@,
        ),
{
    if cnf_token_kind_at(tokens, start, CnfTokenKind::FalseKeyword) {
        let empty: Vec<CnfLiteralSyntax> = Vec::new();
        proof {
            assert(cnf_clause_syntax_matches(
                tokens@, start as int, start as int + 1, empty@,
            ));
        }
        return (Some(empty), start + 1);
    }
    let (first_result, first_end) = parse_cnf_literal_syntax(tokens, start, depth);
    let Some(first) = first_result else { return (None, start); };
    let mut literals: Vec<CnfLiteralSyntax> = Vec::new();
    literals.push(first);
    let mut cursor = first_end;
    proof {
        assert(cnf_literal_sequence_syntax_matches(
            tokens@, start as int, cursor as int, literals@,
        ));
    }
    while cnf_token_kind_at(tokens, cursor, CnfTokenKind::Disjunction)
        invariant
            start < cursor <= tokens.len(),
            depth <= MAX_CNF_TERM_DEPTH,
            0 < literals@.len() <= MAX_CNF_LITERALS as nat,
            cnf_literal_sequence_syntax_matches(
                tokens@, start as int, cursor as int, literals@,
            ),
        decreases tokens.len() - cursor
    {
        if literals.len() >= MAX_CNF_LITERALS {
            return (None, start);
        }
        let literal_start = cursor + 1;
        if literal_start > tokens.len() {
            return (None, start);
        }
        let (literal_result, literal_end) = parse_cnf_literal_syntax(
            tokens, literal_start, depth,
        );
        let Some(literal) = literal_result else { return (None, start); };
        let ghost previous = literals@;
        literals.push(literal);
        proof {
            assert(literals@.subrange(0, literals@.len() as int - 1) =~= previous);
            assert(cnf_literal_sequence_syntax_matches(
                tokens@, start as int, cursor as int, previous,
            ));
            assert(cnf_literal_syntax_matches(
                tokens@, literal_start as int, literal_end as int,
                literals@[literals@.len() - 1],
            ));
            assert(cnf_literal_sequence_syntax_matches(
                tokens@, start as int, literal_end as int, literals@,
            )) by {
                reveal(cnf_literal_sequence_syntax_matches);
                assert(literals@.len() > 1);
                assert(exists|last_start: int|
                    #![trigger cnf_literal_syntax_matches(
                        tokens@, last_start, literal_end as int,
                        literals@[(literals@.len() - 1) as int],
                    )]
                    last_start == literal_start
                        && (start as int) < last_start
                        && last_start < (literal_end as int)
                        && cnf_literal_sequence_syntax_matches(
                            tokens@, start as int, last_start - 1, previous,
                        )
                        && cnf_syntax_kind_at(
                            tokens@, last_start - 1, CnfTokenKind::Disjunction,
                        )
                        && cnf_literal_syntax_matches(
                            tokens@, last_start, literal_end as int,
                            literals@[(literals@.len() - 1) as int],
                        ));
            }
        }
        cursor = literal_end;
    }
    proof {
        assert(cnf_clause_syntax_matches(
            tokens@, start as int, cursor as int, literals@,
        ));
    }
    (Some(literals), cursor)
}

fn parse_cnf_annotated_syntax(
    bytes: &Vec<u8>,
    tokens: &Vec<CnfToken>,
) -> (parsed: Option<CnfAnnotatedSyntax>)
    requires tokens.len() <= MAX_CNF_TOKENS
    ensures parsed.is_some() ==> cnf_annotated_syntax_matches(
        bytes@, tokens@, parsed.unwrap(),
    )
{
    if tokens.len() < 9 {
        return None;
    }
    let has_keyword = cnf_keyword_at(bytes, tokens, 0);
    let open_paren = cnf_token_kind_at(tokens, 1, CnfTokenKind::OpenParen);
    let name_comma = cnf_token_kind_at(tokens, 3, CnfTokenKind::Comma);
    let role_comma = cnf_token_kind_at(tokens, 5, CnfTokenKind::Comma);
    let close_paren = cnf_token_kind_at(tokens, tokens.len() - 2, CnfTokenKind::CloseParen);
    let final_dot = cnf_token_kind_at(tokens, tokens.len() - 1, CnfTokenKind::Dot);
    let Some(name) = cnf_token_at(tokens, 2) else { return None; };
    let Some(role) = cnf_token_at(tokens, 4) else { return None; };
    if !has_keyword || !open_paren || !name_comma || !role_comma
        || !close_paren || !final_dot
    {
        return None;
    }
    match name.kind {
        CnfTokenKind::LowerWord => {},
        _ => return None,
    }
    match role.kind {
        CnfTokenKind::LowerWord => {},
        _ => return None,
    }
    let close_index = tokens.len() - 2;
    let (literals, next) = parse_cnf_clause_syntax(tokens, 6, 0);
    let Some(literals) = literals else { return None; };
    if next != close_index {
        return None;
    }
    let syntax = CnfAnnotatedSyntax {
        name, role, literals,
    };
    proof {
        assert(tokens.len() >= 9);
        assert(cnf_keyword_span(bytes@, tokens@[0])) by {
            assert(has_keyword);
        }
        assert(cnf_syntax_kind_at(tokens@, 1, CnfTokenKind::OpenParen)) by {
            assert(open_paren);
        }
        assert(tokens@[2] == name);
        assert(tokens@[4] == role);
        assert(syntax.name == name);
        assert(cnf_token_kind_equal(name.kind, CnfTokenKind::LowerWord));
        assert(cnf_syntax_kind_at(tokens@, 3, CnfTokenKind::Comma)) by {
            assert(name_comma);
        }
        assert(syntax.role == role);
        assert(cnf_token_kind_equal(role.kind, CnfTokenKind::LowerWord));
        assert(cnf_syntax_kind_at(tokens@, 5, CnfTokenKind::Comma)) by {
            assert(role_comma);
        }
        assert(cnf_syntax_kind_at(
            tokens@, tokens.len() as int - 2, CnfTokenKind::CloseParen,
        )) by {
            assert(close_paren);
        }
        assert(cnf_syntax_kind_at(
            tokens@, tokens.len() as int - 1, CnfTokenKind::Dot,
        )) by {
            assert(final_dot);
        }
        assert(cnf_clause_syntax_matches(
            tokens@, 6, tokens.len() as int - 2, syntax.literals@,
        )) by {
            assert(cnf_clause_syntax_matches(
                tokens@, 6, next as int, syntax.literals@,
            ));
            assert(next == close_index);
            assert(close_index + 2 == tokens.len());
        }
        assert(cnf_annotated_syntax_matches(bytes@, tokens@, syntax));
    }
    Some(syntax)
}

/// Parse and lower one deliberately restricted annotated CNF statement. The
/// result retains source token spans and exact name/role text locations; no
/// host TPTP parser, include resolver, or production bridge calls this pilot.
fn parse_bounded_annotated_cnf(
    bytes: &Vec<u8>,
) -> (parsed: Option<CnfParsedClause>)
    ensures parsed.is_some() ==> cnf_parsed_clause_refines_input(bytes@, parsed.unwrap())
{
    let Some(tokens) = tokenize_bounded_cnf(bytes) else { return None; };
    if tokens.len() > MAX_CNF_ANNOTATED_TOKENS {
        return None;
    }
    let Some(syntax) = parse_cnf_annotated_syntax(bytes, &tokens) else {
        return None;
    };
    let mut functions: Vec<CnfSymbolBinding> = Vec::new();
    let mut predicates: Vec<CnfSymbolBinding> = Vec::new();
    let mut variables: Vec<CnfVariableBinding> = Vec::new();
    proof {
        assert(cnf_symbol_bindings_valid(bytes@, functions@));
        assert(cnf_symbol_bindings_valid(bytes@, predicates@));
        assert(cnf_variable_bindings_valid(bytes@, variables@));
    }
    let Some(clause) = lower_cnf_clause_syntax(
        bytes, &syntax.literals, &mut functions, &mut predicates, &mut variables,
    ) else {
        return None;
    };
    let parsed = CnfParsedClause {
        tokens, syntax, clause, functions, predicates, variables,
    };
    proof {
        assert(parsed.tokens@.len() <= MAX_CNF_ANNOTATED_TOKENS as nat);
        assert(bytes.len() <= MAX_CNF_SOURCE_BYTES);
        assert(cnf_parsed_clause_refines_input(bytes@, parsed));
    }
    Some(parsed)
}

fn cnf_test_bytes(source: &[u8]) -> (bytes: Vec<u8>)
    ensures bytes@ == source@
{
    let mut bytes: Vec<u8> = Vec::new();
    let mut index: usize = 0;
    while index < source.len()
        invariant
            index <= source.len(),
            bytes@ == source@.subrange(0, index as int),
        decreases source.len() - index
    {
        bytes.push(source[index]);
        index += 1;
    }
    bytes
}

spec fn cnf_axiom_role(bytes: Seq<u8>, role: CnfToken) -> bool {
    0 <= role.start <= role.end <= bytes.len()
        && bytes.subrange(role.start as int, role.end as int)
            == seq![97u8, 120u8, 105u8, 111u8, 109u8]
}

fn cnf_role_is_axiom(bytes: &Vec<u8>, role: CnfToken) -> (accepted: bool)
    ensures accepted ==> cnf_axiom_role(bytes@, role)
{
    let start = role.start;
    if start > role.end || role.end > bytes.len() || role.end - start != 5 {
        return false;
    }
    if bytes[start] != 97 || bytes[start + 1] != 120 || bytes[start + 2] != 105
        || bytes[start + 3] != 111 || bytes[start + 4] != 109
    {
        return false;
    }
    assert(bytes@.subrange(start as int, role.end as int)
        =~= seq![97u8, 120u8, 105u8, 111u8, 109u8]);
    true
}

/// Standalone F2 slice: bind exactly one caller-owned annotated CNF axiom
/// to the entire decoded DAG input vector. This is not a filesystem or
/// multi-statement closure checker. Parser bounds are separate from replay fuel.
fn certify_single_cnf_axiom<D>(
    bytes: &Vec<u8>,
    dag: &ProofDag,
    work_limit: usize,
) -> (verdict: DagVerdict)
    ensures verdict == DagVerdict::Certified ==> exists|parsed: CnfParsedClause|
        #[trigger] cnf_parsed_clause_refines_input(bytes@, parsed)
        && cnf_axiom_role(bytes@, parsed.syntax.role)
        && !(exists|interp: Interpretation<D>| interpretation_well_formed(interp)
            && clause_valid(view_clause(parsed.clause), interp)),
{
    if dag.input_clauses.len() != 1 {
        return DagVerdict::Rejected;
    }
    let Some(parsed) = parse_bounded_annotated_cnf(bytes) else {
        return DagVerdict::Unknown;
    };
    if !cnf_role_is_axiom(bytes, parsed.syntax.role) {
        return DagVerdict::Unknown;
    }
    let mut work = 0;
    if !same_clause_exact_checked_with_work(
        &parsed.clause, &dag.input_clauses[0], &mut work, work_limit,
    ) {
        return DagVerdict::Rejected;
    }
    let result = certify_dag_with_work::<D>(dag, 512, &mut work, work_limit);
    proof {
        if result == DagVerdict::Certified {
            assert forall|interp: Interpretation<D>| interpretation_well_formed(interp)
                && clause_valid(view_clause(parsed.clause), interp) implies false by {
                assert(view_clause(parsed.clause).literals =~=
                    view_clause(dag.input_clauses@[0]).literals);
                assert forall|i: int| 0 <= i < dag.input_clauses@.len()
                    implies clause_valid(view_clause(dag.input_clauses@[i]), interp) by {
                    assert(i == 0);
                }
            }
            assert(cnf_parsed_clause_refines_input(bytes@, parsed));
        }
    }
    result
}

fn single_cnf_axiom_examples<D>() -> bool {
    let mut dag = ProofDag {
        nodes: vec![permutation_test_node(
            1, ExecClause { literals: Vec::new() }, ProofNodeKind::IndexedInput(0), Vec::new(),
        )],
        input_clauses: vec![ExecClause { literals: Vec::new() }],
        root: 0,
    };
    let axiom = cnf_test_bytes(b"% test\ncnf(a,axiom,$false).");
    if certify_single_cnf_axiom::<D>(&axiom, &dag, 1000) != DagVerdict::Certified
        || certify_single_cnf_axiom::<D>(&axiom, &dag, 0) == DagVerdict::Certified
        || certify_single_cnf_axiom::<D>(
            &cnf_test_bytes(b"cnf(a,conjecture,$false)."), &dag, 1000,
        ) != DagVerdict::Unknown
        || certify_single_cnf_axiom::<D>(
            &cnf_test_bytes(b"cnf(axiom,lemma,$false)."), &dag, 1000,
        ) != DagVerdict::Unknown
        || certify_single_cnf_axiom::<D>(
            &cnf_test_bytes(b"cnf(a,axiom,p)."), &dag, 1000,
        ) != DagVerdict::Rejected
        || certify_single_cnf_axiom::<D>(
            &cnf_test_bytes(b"cnf(a,axiom,$false). cnf(b,axiom,p)."), &dag, 1000,
        ) != DagVerdict::Unknown
    {
        return false;
    }
    dag.input_clauses.push(ExecClause { literals: Vec::new() });
    certify_single_cnf_axiom::<D>(&axiom, &dag, 1000) == DagVerdict::Rejected
}

fn bounded_cnf_annotated_parser_failure_code() -> usize {
    // Keep distinct failure bands so a compiled mutation identifies whether it
    // broke parsing, source/signature identity, clause lowering, polarity, or a
    // fail-closed malformed-input control.
    let sample = cnf_test_bytes(b"cnf(s,axiom,p(X)|~q(f(a),X)|f(a)!=X).");
    let Some(parsed) = parse_bounded_annotated_cnf(&sample) else { return 1; };
    if parsed.syntax.name.start != 4 { return 211; }
    if parsed.syntax.name.end != 5 { return 212; }
    if parsed.syntax.role.start != 6 { return 213; }
    if parsed.syntax.role.end != 11 { return 214; }
    if parsed.tokens.len() != 30 { return 22; }
    if parsed.clause.literals.len() != 3 { return 23; }
    if parsed.functions.len() != 2 { return 24; }
    if parsed.predicates.len() != 2 { return 25; }
    if parsed.variables.len() != 1 { return 26; }
    let constant_id = parsed.functions[0].id;
    let function_id = parsed.functions[1].id;
    let first_predicate_id = parsed.predicates[0].id;
    let second_predicate_id = parsed.predicates[1].id;
    let variable_id = parsed.variables[0].id;
    if parsed.functions[0].name.start != 22 { return 301; }
    if parsed.functions[1].name.start != 20 { return 302; }
    if parsed.predicates[0].name.start != 12 { return 303; }
    if parsed.predicates[1].name.start != 18 { return 304; }
    if parsed.variables[0].name.start != 14 { return 305; }
    if function_id != 20 || constant_id != 22
        || first_predicate_id != 12 || second_predicate_id != 18 || variable_id != 14
    {
        return 31;
    }
    if !cnf_token_names_equal(&sample, parsed.tokens[14], parsed.tokens[22])
        || !cnf_token_names_equal(&sample, parsed.tokens[8], parsed.tokens[19])
        || !cnf_token_names_equal(&sample, parsed.tokens[8], parsed.tokens[27])
        || !cnf_token_names_equal(&sample, parsed.tokens[16], parsed.tokens[24])
    {
        return 32;
    }

    let first_literal = &parsed.clause.literals[0];
    let first_literal_ok = first_literal.positive && match &first_literal.atom {
        ExecAtom::Pred1(predicate, argument) => *predicate == first_predicate_id
            && match &**argument {
                ExecTerm::Var(variable) => *variable == variable_id,
                _ => false,
            },
        _ => false,
    };
    let second_literal = &parsed.clause.literals[1];
    let second_literal_ok = !second_literal.positive && match &second_literal.atom {
        ExecAtom::Pred2(predicate, left, right) => *predicate == second_predicate_id
            && match &**left {
                ExecTerm::App1(function, child) => *function == function_id
                    && match &**child {
                        ExecTerm::Const(constant) => *constant == constant_id,
                        _ => false,
                    },
                _ => false,
            }
            && match &**right {
                ExecTerm::Var(variable) => *variable == variable_id,
                _ => false,
            },
        _ => false,
    };
    let third_literal = &parsed.clause.literals[2];
    let third_literal_ok = !third_literal.positive && match &third_literal.atom {
        ExecAtom::Eq(left, right) => (match left {
            ExecTerm::App1(function, child) => *function == function_id
                && match &**child {
                    ExecTerm::Const(constant) => *constant == constant_id,
                    _ => false,
                },
            _ => false,
        }) && (match right {
            ExecTerm::Var(variable) => *variable == variable_id,
            _ => false,
        }),
        _ => false,
    };

    let toggled = cnf_test_bytes(b"cnf(toggle,axiom,~a!=b).");
    let toggled_ok = match parse_bounded_annotated_cnf(&toggled) {
        Some(parsed) if parsed.clause.literals.len() == 1 => {
            parsed.clause.literals[0].positive
                && matches!(parsed.clause.literals[0].atom, ExecAtom::Eq(_, _))
        },
        _ => false,
    };
    let empty = cnf_test_bytes(b"cnf(empty,axiom,$false).");
    let empty_ok = match parse_bounded_annotated_cnf(&empty) {
        Some(parsed) => parsed.clause.literals.is_empty(),
        None => false,
    };
    let binary_function = cnf_test_bytes(b"cnf(binary,axiom,p(f(a,b))).");
    let binary_function_ok = match parse_bounded_annotated_cnf(&binary_function) {
        Some(parsed) if parsed.clause.literals.len() == 1 => {
            match &parsed.clause.literals[0].atom {
                ExecAtom::Pred1(_, argument) => match &**argument {
                    ExecTerm::App2(_, _, _) => true,
                    _ => false,
                },
                _ => false,
            }
        },
        _ => false,
    };
    let commented = cnf_test_bytes(b"cnf(comment,axiom,% gap\np).");
    let comment_ok = match parse_bounded_annotated_cnf(&commented) {
        Some(parsed) => parsed.clause.literals.len() == 1,
        None => false,
    };
    let positive_equality = cnf_test_bytes(b"cnf(eq,axiom,a=b).");
    let positive_equality_ok = match parse_bounded_annotated_cnf(&positive_equality) {
        Some(parsed) if parsed.clause.literals.len() == 1 => {
            parsed.clause.literals[0].positive
                && matches!(&parsed.clause.literals[0].atom, ExecAtom::Eq(_, _))
        },
        _ => false,
    };
    let negated_equality = cnf_test_bytes(b"cnf(neq,axiom,~a=b).");
    let negated_equality_ok = match parse_bounded_annotated_cnf(&negated_equality) {
        Some(parsed) if parsed.clause.literals.len() == 1 => {
            !parsed.clause.literals[0].positive
                && matches!(&parsed.clause.literals[0].atom, ExecAtom::Eq(_, _))
        },
        _ => false,
    };
    let nullary_predicates = cnf_test_bytes(b"cnf(nullary,axiom,ready|~halt).");
    let nullary_ok = match parse_bounded_annotated_cnf(&nullary_predicates) {
        Some(parsed) if parsed.clause.literals.len() == 2 => {
            parsed.clause.literals[0].positive
                && matches!(&parsed.clause.literals[0].atom, ExecAtom::Pred0(_))
                && !parsed.clause.literals[1].positive
                && matches!(&parsed.clause.literals[1].atom, ExecAtom::Pred0(_))
        },
        _ => false,
    };

    let malformed_rejected = parse_bounded_annotated_cnf(
        &cnf_test_bytes(b"cnf(bad,axiom,p(a)|p(a,b))."),
    ).is_none()
        && parse_bounded_annotated_cnf(
            &cnf_test_bytes(b"cnf(bad,axiom,p(f(a))|q(f(a,b)))."),
        ).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,p(a,b,c)).")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,p()).")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,~~p).")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,$true).")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,'p').")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,p(a),file(src)).")).is_none()
        && parse_bounded_annotated_cnf(&cnf_test_bytes(b"cnf(bad,axiom,$false|p).")).is_none()
        && parse_bounded_annotated_cnf(
            &cnf_test_bytes(b"cnf(bad,axiom,p). cnf(next,axiom,q)."),
        ).is_none();

    if !first_literal_ok || !second_literal_ok || !third_literal_ok { return 4; }
    if !toggled_ok { return 5; }
    if !empty_ok { return 6; }
    if !malformed_rejected { return 7; }
    if !binary_function_ok { return 8; }
    if !comment_ok { return 9; }
    if !positive_equality_ok { return 10; }
    if !negated_equality_ok { return 11; }
    if !nullary_ok { return 12; }
    0
}

fn cnf_token_matches(
    tokens: &Vec<CnfToken>,
    index: usize,
    kind: CnfTokenKind,
    start: usize,
    end: usize,
) -> bool {
    if index >= tokens.len() { return false; }
    let token = &tokens[index];
    token.kind == kind && token.start == start && token.end == end
}

fn bounded_cnf_lexer_examples() -> bool {
    let sample = vec![
        112u8, 40, 88, 41, 124, 126, 113, 40, 97, 41, 33, 61, 98, 32, 37, 32, 110,
        111, 116, 101, 13, 10,
    ];
    let Some(tokens) = tokenize_bounded_cnf(&sample) else { return false; };
    let exact_spans = tokens.len() == 12
        && cnf_token_matches(&tokens, 0, CnfTokenKind::LowerWord, 0, 1)
        && cnf_token_matches(&tokens, 1, CnfTokenKind::OpenParen, 1, 2)
        && cnf_token_matches(&tokens, 2, CnfTokenKind::UpperWord, 2, 3)
        && cnf_token_matches(&tokens, 3, CnfTokenKind::CloseParen, 3, 4)
        && cnf_token_matches(&tokens, 4, CnfTokenKind::Disjunction, 4, 5)
        && cnf_token_matches(&tokens, 5, CnfTokenKind::Negation, 5, 6)
        && cnf_token_matches(&tokens, 6, CnfTokenKind::LowerWord, 6, 7)
        && cnf_token_matches(&tokens, 7, CnfTokenKind::OpenParen, 7, 8)
        && cnf_token_matches(&tokens, 8, CnfTokenKind::LowerWord, 8, 9)
        && cnf_token_matches(&tokens, 9, CnfTokenKind::CloseParen, 9, 10)
        && cnf_token_matches(&tokens, 10, CnfTokenKind::Inequality, 10, 12)
        && cnf_token_matches(&tokens, 11, CnfTokenKind::LowerWord, 12, 13);

    let interleaved_comment = vec![112u8, 37, 32, 99, 111, 109, 109, 101, 110, 116, 10, 40, 88, 41];
    let interleaved_ok = match tokenize_bounded_cnf(&interleaved_comment) {
        Some(tokens) => tokens.len() == 4
            && cnf_token_matches(&tokens, 0, CnfTokenKind::LowerWord, 0, 1)
            && cnf_token_matches(&tokens, 1, CnfTokenKind::OpenParen, 11, 12)
            && cnf_token_matches(&tokens, 2, CnfTokenKind::UpperWord, 12, 13)
            && cnf_token_matches(&tokens, 3, CnfTokenKind::CloseParen, 13, 14),
        None => false,
    };
    let empty_and_comment_only = match tokenize_bounded_cnf(&Vec::new()) {
        Some(tokens) => tokens.is_empty(),
        None => false,
    } && match tokenize_bounded_cnf(&vec![37u8, 32, 99, 111, 109, 109, 101, 110, 116, 32, 116, 111, 32, 69, 79, 70]) {
        Some(tokens) => tokens.is_empty(),
        None => false,
    };
    let false_keyword = match tokenize_bounded_cnf(&vec![36u8, 102, 97, 108, 115, 101]) {
        Some(tokens) => tokens.len() == 1
            && cnf_token_matches(&tokens, 0, CnfTokenKind::FalseKeyword, 0, 6),
        None => false,
    };

    let bad_punctuation = tokenize_bounded_cnf(&vec![33u8]).is_none()
        && tokenize_bounded_cnf(&vec![33u8, 120]).is_none();
    let unsupported_bytes = tokenize_bounded_cnf(&vec![36u8, 116, 114, 117, 101]).is_none()
        && tokenize_bounded_cnf(&vec![36u8, 102, 97, 108, 115, 101, 120]).is_none()
        && tokenize_bounded_cnf(&vec![39u8, 113, 117, 111, 116, 101, 100, 39]).is_none()
        && tokenize_bounded_cnf(&vec![255u8]).is_none();
    let overlong_name = tokenize_bounded_cnf(
        &vec![97u8; MAX_CNF_IDENTIFIER_BYTES + 1],
    )
    .is_none();
    let source_limit = tokenize_bounded_cnf(
        &vec![32u8; MAX_CNF_SOURCE_BYTES + 1],
    )
    .is_none();
    let mut excessive_tokens: Vec<u8> = Vec::new();
    let mut token_count: usize = 0;
    while token_count <= MAX_CNF_TOKENS
        invariant
            token_count <= MAX_CNF_TOKENS + 1,
            excessive_tokens@.len() == token_count * 2,
        decreases MAX_CNF_TOKENS + 1 - token_count
    {
        excessive_tokens.push(97u8);
        excessive_tokens.push(32u8);
        token_count += 1;
    }
    let token_limit = tokenize_bounded_cnf(&excessive_tokens).is_none();

    exact_spans && interleaved_ok && empty_and_comment_only && false_keyword && bad_punctuation
        && unsupported_bytes && overlong_name && source_limit && token_limit
}

fn bounded_cnf_identifier_examples() -> bool {
    let mixed = vec![102u8, 111, 111, 44, 66, 97, 114, 95, 50, 46]; // foo,Bar_2.
    let lower_ok = match classify_cnf_identifier_span(&mixed, 0, 3) {
        Some(CnfIdentifierClass::LowerWord) => true,
        _ => false,
    };
    let upper_ok = match classify_cnf_identifier_span(&mixed, 4, 9) {
        Some(CnfIdentifierClass::UpperWord) => true,
        _ => false,
    };
    let prefix_is_not_a_token = classify_cnf_identifier_span(&mixed, 0, 2).is_none();
    let midword_suffix_is_not_a_token = classify_cnf_identifier_span(&mixed, 1, 3).is_none();
    let exact_maximum_ok = match classify_cnf_identifier_span(
        &vec![97u8; MAX_CNF_IDENTIFIER_BYTES],
        0,
        MAX_CNF_IDENTIFIER_BYTES,
    ) {
        Some(CnfIdentifierClass::LowerWord) => true,
        _ => false,
    };
    let overlong_rejected = classify_cnf_identifier_span(
        &vec![97u8; MAX_CNF_IDENTIFIER_BYTES + 1],
        0,
        MAX_CNF_IDENTIFIER_BYTES + 1,
    )
    .is_none();
    let invalid_starts_rejected = classify_cnf_identifier_span(&vec![95u8, 120], 0, 2).is_none()
        && classify_cnf_identifier_span(&vec![36u8, 120], 0, 2).is_none()
        && classify_cnf_identifier_span(&vec![49u8, 120], 0, 2).is_none()
        && classify_cnf_identifier_span(&vec![255u8], 0, 1).is_none();
    let invalid_interior_rejected = classify_cnf_identifier_span(&vec![97u8, 45, 98], 0, 3)
        .is_none();
    let empty_rejected = classify_cnf_identifier_span(&mixed, 3, 3).is_none();

    lower_ok
        && upper_ok
        && prefix_is_not_a_token
        && midword_suffix_is_not_a_token
        && exact_maximum_ok
        && overlong_rejected
        && invalid_starts_rejected
        && invalid_interior_rejected
        && empty_rejected
}

fn executable_clause_permutation_examples() -> bool {
    let predicate = ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) };
    let other = ExecLiteral { positive: true, atom: ExecAtom::Pred0(2) };
    let original = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(2) },
    ] };
    let reordered = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(2) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
    ] };
    let order = vec![2usize, 0, 1];
    let inverse = vec![1usize, 2, 0];

    let mut measured_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &reordered, &order, &inverse, &mut measured_work, usize::MAX,
    ) != Some(true) {
        return false;
    }
    // Independent cost: 12 units for both clause structures, 12 for three
    // literal comparisons plus their outer scans, and 3 for inverse validation.
    let required_work = 27usize;
    if measured_work != required_work { return false; }

    let mut exact_work: usize = 0;
    let exact_result = same_clause_permutation_with_work(
        &original, &reordered, &order, &inverse, &mut exact_work, required_work,
    );
    if exact_result != Some(true) || exact_work != required_work { return false; }

    let mut short_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &reordered, &order, &inverse, &mut short_work, required_work - 1,
    ).is_some() {
        return false;
    }

    let duplicate_index_order = vec![0usize, 0, 2];
    let duplicate_index_inverse = vec![0usize, 2, 2];
    let same_order = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(2) },
    ] };
    let mut duplicate_work: usize = 0;
    if same_clause_permutation_with_work(
        &same_order, &same_order, &duplicate_index_order, &duplicate_index_inverse,
        &mut duplicate_work, usize::MAX,
    ) != Some(false) {
        return false;
    }

    let out_of_range_order = vec![3usize, 0, 1];
    let mut out_of_range_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &reordered, &out_of_range_order, &inverse,
        &mut out_of_range_work, usize::MAX,
    ) != Some(false) {
        return false;
    }

    let out_of_range_inverse = vec![3usize, 0, 1];
    let mut invalid_inverse_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &reordered, &order, &out_of_range_inverse,
        &mut invalid_inverse_work, usize::MAX,
    ) != Some(false) {
        return false;
    }

    let mismatched = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(2) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred0(1) },
        ExecLiteral { positive: false, atom: ExecAtom::Pred0(1) },
    ] };
    let mut mismatch_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &mismatched, &order, &inverse, &mut mismatch_work, usize::MAX,
    ) != Some(false) {
        return false;
    }

    let too_short = ExecClause { literals: vec![predicate, other] };
    let mut length_work: usize = 0;
    if same_clause_permutation_with_work(
        &original, &too_short, &order, &inverse, &mut length_work, usize::MAX,
    ) != Some(false) {
        return false;
    }

    let mut zero_work: usize = 0;
    same_clause_permutation_with_work(
        &original, &reordered, &order, &inverse, &mut zero_work, 0,
    ).is_none()
}

fn permutation_test_literal(predicate: u64, positive: bool) -> ExecLiteral {
    ExecLiteral { positive, atom: ExecAtom::Pred0(predicate) }
}

fn permutation_test_parent() -> ExecClause {
    ExecClause { literals: vec![
        permutation_test_literal(1, true),
        permutation_test_literal(1, true),
        permutation_test_literal(2, true),
    ] }
}

fn permutation_test_reordered() -> ExecClause {
    ExecClause { literals: vec![
        permutation_test_literal(2, true),
        permutation_test_literal(1, true),
        permutation_test_literal(1, true),
    ] }
}

fn permutation_test_node(
    id: u64,
    clause: ExecClause,
    kind: ProofNodeKind,
    parents: Vec<usize>,
) -> ProofNode {
    ProofNode {
        id,
        clause,
        kind,
        parents,
        step: None,
        res_step: None,
        eq_step: None,
        fact_step: None,
        eq_fact_step: None,
        sub_step: None,
        weaken_step: None,
        demod_step: None,
        inst_step: None,
        cond_step: None,
    }
}

fn indexed_input_work_example<D>() -> bool {
    let node = permutation_test_node(
        1,
        ExecClause { literals: vec![permutation_test_literal(1, true)] },
        ProofNodeKind::IndexedInput(1),
        Vec::new(),
    );
    let dag = ProofDag {
        nodes: vec![node],
        input_clauses: vec![
            ExecClause { literals: vec![permutation_test_literal(2, true)] },
            ExecClause { literals: vec![permutation_test_literal(1, true)] },
        ],
        root: 0,
    };
    // One unit for the index, two for each of the nullary unit clauses.
    let mut exact: usize = 0;
    let mut short: usize = 0;
    let accepted = validate_dag_node_with_work::<D>(&dag, 0, &mut exact, 5);
    let exhausted = !validate_dag_node_with_work::<D>(&dag, 0, &mut short, 4);
    accepted && exact == 5 && exhausted && short == 4
}

fn executable_dag_literal_permutation_shared_work_example<D>() -> bool {
    let local_dag = ProofDag {
        nodes: vec![
            permutation_test_node(
                1,
                permutation_test_parent(),
                ProofNodeKind::Input,
                Vec::new(),
            ),
            permutation_test_node(
                2,
                permutation_test_reordered(),
                ProofNodeKind::LiteralPermutation(
                    vec![2usize, 0, 1],
                    vec![1usize, 2, 0],
                ),
                vec![0usize],
            ),
        ],
        input_clauses: vec![permutation_test_parent()],
        root: 1,
    };

    let mut measured_work: usize = 0;
    if !validate_dag_node_with_work::<D>(
        &local_dag,
        1,
        &mut measured_work,
        usize::MAX,
    ) || measured_work == 0
    {
        return false;
    }
    let exact_limit = measured_work;
    let mut exact_work: usize = 0;
    if !validate_dag_node_with_work::<D>(
        &local_dag,
        1,
        &mut exact_work,
        exact_limit,
    ) || exact_work != exact_limit
    {
        return false;
    }
    let mut short_work: usize = 0;
    if validate_dag_node_with_work::<D>(
        &local_dag,
        1,
        &mut short_work,
        exact_limit - 1,
    ) || short_work != exact_limit - 1
    {
        return false;
    }

    let mut forged = local_dag;
    forged.nodes[1].kind = ProofNodeKind::LiteralPermutation(
        vec![2usize, 0, 1],
        vec![0usize, 2, 2],
    );
    if validate_dag_node::<D>(&forged, 1, 100_000) {
        return false;
    }

    let one_p1 = ExecClause { literals: vec![permutation_test_literal(1, true)] };
    let two_p1 = ExecClause { literals: vec![
        permutation_test_literal(1, true),
        permutation_test_literal(1, true),
    ] };
    let negative_p1 = ExecClause { literals: vec![permutation_test_literal(1, false)] };
    let negative_p2 = ExecClause { literals: vec![permutation_test_literal(2, false)] };
    let empty = ExecClause { literals: Vec::new() };
    let refutation = ProofDag {
        nodes: vec![
            permutation_test_node(
                10,
                permutation_test_parent(),
                ProofNodeKind::Input,
                Vec::new(),
            ),
            permutation_test_node(11, negative_p2, ProofNodeKind::Input, Vec::new()),
            permutation_test_node(12, negative_p1, ProofNodeKind::Input, Vec::new()),
            permutation_test_node(
                13,
                permutation_test_reordered(),
                ProofNodeKind::LiteralPermutation(
                    vec![2usize, 0, 1],
                    vec![1usize, 2, 0],
                ),
                vec![0usize],
            ),
            permutation_test_node(
                14,
                two_p1,
                ProofNodeKind::ExactResolution(0, 0),
                vec![3usize, 1usize],
            ),
            permutation_test_node(
                15,
                one_p1,
                ProofNodeKind::ExactResolution(0, 0),
                vec![4usize, 2usize],
            ),
            permutation_test_node(
                16,
                empty,
                ProofNodeKind::ExactResolution(0, 0),
                vec![5usize, 2usize],
            ),
        ],
        input_clauses: vec![
            permutation_test_parent(),
            ExecClause { literals: vec![permutation_test_literal(2, false)] },
            ExecClause { literals: vec![permutation_test_literal(1, false)] },
        ],
        root: 6,
    };
    certify_dag::<D>(&refutation, 10, 100_000) == DagVerdict::Certified
}

fn executable_dag_alpha_permutation_shared_work_example<D>() -> bool {
    let empty_clause = ExecClause { literals: Vec::new() };
    let one_swap = vec![(1u64, 2u64)];
    let mut swap_exact_work: usize = 0;
    let Some(swapped_empty) = apply_variable_swaps_to_clause_with_work(
        &empty_clause,
        &one_swap,
        &mut swap_exact_work,
        1,
    ) else {
        return false;
    };
    if !swapped_empty.literals.is_empty() || swap_exact_work != 1 {
        return false;
    }
    let mut swap_short_work: usize = 0;
    if apply_variable_swaps_to_clause_with_work(
        &empty_clause,
        &one_swap,
        &mut swap_short_work,
        0,
    )
    .is_some()
        || swap_short_work != 0
    {
        return false;
    }

    let parent = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(2))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Var(3))) },
    ] };
    // The source variables map through the three-cycle 1 -> 2 -> 3 -> 1.
    // The two transpositions are applied left to right, then the literals are
    // reordered with both occurrence-index maps checked by the DAG node.
    let reordered = ExecClause { literals: vec![
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Var(1))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(2))) },
        ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(3))) },
    ] };
    let swaps = vec![(2u64, 3u64), (1u64, 2u64)];
    let order = vec![2usize, 0, 1];
    let inverse = vec![1usize, 2, 0];
    let local_dag = ProofDag {
        nodes: vec![
            permutation_test_node(1, parent, ProofNodeKind::Input, Vec::new()),
            permutation_test_node(
                2,
                reordered,
                ProofNodeKind::AlphaPermutation(swaps.clone(), order.clone(), inverse.clone()),
                vec![0usize],
            ),
        ],
        input_clauses: vec![ExecClause { literals: vec![
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(1, Box::new(ExecTerm::Var(1))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(2, Box::new(ExecTerm::Var(2))) },
            ExecLiteral { positive: true, atom: ExecAtom::Pred1(3, Box::new(ExecTerm::Var(3))) },
        ] }],
        root: 1,
    };

    let mut measured_work: usize = 0;
    if !validate_dag_node_with_work::<D>(
        &local_dag, 1, &mut measured_work, usize::MAX,
    ) || measured_work == 0
    {
        return false;
    }
    let required_work = measured_work;
    let mut exact_work: usize = 0;
    if !validate_dag_node_with_work::<D>(
        &local_dag, 1, &mut exact_work, required_work,
    ) || exact_work != required_work
    {
        return false;
    }
    let mut short_work: usize = 0;
    if validate_dag_node_with_work::<D>(
        &local_dag, 1, &mut short_work, required_work - 1,
    ) || short_work != required_work - 1
    {
        return false;
    }

    let mut forged_swap = local_dag;
    forged_swap.nodes[1].kind = ProofNodeKind::AlphaPermutation(
        vec![(2u64, 4u64), (1u64, 2u64)],
        order.clone(),
        inverse.clone(),
    );
    if validate_dag_node::<D>(&forged_swap, 1, 100_000) {
        return false;
    }
    let mut forged_permutation = forged_swap;
    forged_permutation.nodes[1].kind = ProofNodeKind::AlphaPermutation(
        swaps,
        vec![0usize, 0, 1],
        vec![0usize, 2, 2],
    );
    !validate_dag_node::<D>(&forged_permutation, 1, 100_000)
}

fn arbitrary_carrier_runtime_regressions() -> bool {
    proof {
        opaque_carrier_semantics_regression();
        powerset_carrier_semantics_regression();
    }
    // Full inference-family/cutoff regression aggregation on two nonnumeric
    // type specializations. The semantic parameter adds no wire/model payload.
    run_examples::<OpaqueCarrier>() && run_examples::<ISet<int>>()
        && wire_dispatch_regressions::<OpaqueCarrier>()
        && wire_dispatch_regressions::<ISet<int>>()
}

fn run_examples<D>() -> bool {
    proof { variable_substitution_is_an_instance(); }
    if !executable_clause_permutation_examples() { return false; }
    if !executable_dag_literal_permutation_shared_work_example::<D>() { return false; }
    if !executable_dag_alpha_permutation_shared_work_example::<D>() { return false; }
    executable_literal_replay_examples();
    executable_clause_replay_example();
    executable_unifier_certificate_examples();
    if !executable_standardization_apart_example() { return false; }
    if !executable_freshening_work_accounting_example() { return false; }
    if !executable_clause_freshening_work_accounting_example() { return false; }
    if !executable_unifier_work_accounting_example() { return false; }
    if !executable_replay_substitution_work_accounting_example() { return false; }
    if !executable_replay_output_work_accounting_example() { return false; }
    if !executable_path_sequence_work_accounting_example() { return false; }
    if !executable_selected_term_work_accounting_example() { return false; }
    if !executable_atom_comparison_work_accounting_example() { return false; }
    if !executable_subsumption_literal_comparison_work_example() { return false; }
    if !executable_clause_deletion_work_accounting_example() { return false; }
    if !executable_superposition_preflight_replay_shared_work_example::<D>() { return false; }
    if !executable_dag_superposition_shared_work_example::<D>() { return false; }
    if !executable_dag_first_order_resolution_shared_work_example::<D>() { return false; }
    if !executable_dag_equality_resolution_shared_work_example::<D>() { return false; }
    if !executable_dag_clause_factoring_shared_work_example::<D>() { return false; }
    if !executable_disjoint_parent_freshening_example::<D>() { return false; }
    if !executable_parent_variable_freshening_collision_rejected_example::<D>() { return false; }
    if !executable_superposition_certificate_example::<D>() { return false; }

    // Supplied unifier certificate binding target-side variable 42 to
    // constant 9. Domain validity and simultaneous application are checked.
    if !executable_dag_certification_examples::<D>() { return false; }
    if !executable_dag_global_work_budget_example::<D>() { return false; }
    if !executable_input_leaf_comparison_budget_example::<D>() { return false; }
    if !executable_nullary_resolution_examples::<D>() { return false; }
    if !executable_first_order_resolution_examples::<D>() { return false; }
    if !executable_equality_resolution_examples::<D>() { return false; }
    if !executable_clause_factoring_examples::<D>() { return false; }
    if !executable_equality_factoring_examples::<D>() { return false; }
    if !executable_resolution_dag_examples::<D>() { return false; }
    if !executable_first_order_resolution_dag_examples::<D>() { return false; }
    if !executable_equality_resolution_dag_examples::<D>() { return false; }
    if !executable_clause_factoring_dag_examples::<D>() { return false; }
    if !executable_equality_factoring_dag_examples::<D>() { return false; }
    if !executable_equality_factoring_pivot_work_meter_example() { return false; }
    if !executable_dag_equality_factoring_shared_work_example::<D>() { return false; }
    if !executable_dag_subsumption_resolution_shared_work_example::<D>() { return false; }
    if !executable_dag_weakening_shared_work_example::<D>() { return false; }
    if !executable_dag_instantiation_shared_work_example::<D>() { return false; }
    if !executable_dag_condensation_shared_work_example::<D>() { return false; }
    if !executable_dag_demodulation_shared_work_example::<D>() { return false; }
    if !executable_reflexivity_work_meter_example::<D>() { return false; }
    if !executable_dag_reflexivity_shared_work_example::<D>() { return false; }
    if !executable_dag_nullary_resolution_shared_work_example::<D>() { return false; }
    if !executable_dag_exact_resolution_shared_work_example::<D>() { return false; }
    if !executable_subsumption_resolution_examples::<D>() { return false; }
    if !executable_subsumption_resolution_dag_examples::<D>() { return false; }
    if !executable_weakening_examples::<D>() { return false; }
    if !executable_weakening_dag_examples::<D>() { return false; }
    if !executable_demodulation_examples::<D>() { return false; }
    if !executable_demodulation_dag_examples::<D>() { return false; }
    if !executable_instantiation_examples::<D>() { return false; }
    if !executable_instantiation_dag_examples::<D>() { return false; }
    if !executable_condensation_examples::<D>() { return false; }
    if !executable_condensation_dag_examples::<D>() { return false; }
    if !executable_reflexivity_examples::<D>() { return false; }
    if !executable_reflexivity_dag_examples::<D>() { return false; }
    if !executable_transitivity_examples::<D>() { return false; }
    if !executable_transitivity_step_work_meter_example() { return false; }
    if !executable_transitivity_fallback_scan_work_meter_example() { return false; }
    if !executable_transitivity_dag_examples::<D>() { return false; }
    if !executable_dag_transitivity_shared_work_example::<D>() { return false; }
    if !executable_symmetry_examples::<D>() { return false; }
    if !executable_symmetry_step_work_meter_example() { return false; }
    if !executable_symmetry_dag_examples::<D>() { return false; }
    if !executable_dag_symmetry_shared_work_example::<D>() { return false; }
    if !executable_excluded_middle_examples::<D>() { return false; }
    if !executable_excluded_middle_work_meter_example() { return false; }
    if !executable_excluded_middle_dag_examples::<D>() { return false; }
    if !executable_dag_excluded_middle_shared_work_example::<D>() { return false; }
    if !executable_congruence_examples::<D>() { return false; }
    if !executable_congruence_step_work_meter_example() { return false; }
    if !executable_congruence_dag_examples::<D>() { return false; }
    if !executable_dag_congruence_shared_work_example::<D>() { return false; }
    if !executable_tautology_examples::<D>() { return false; }
    if !executable_tautology_work_meter_example() { return false; }
    if !executable_tautology_dag_examples::<D>() { return false; }
    if !executable_dag_tautology_shared_work_example::<D>() { return false; }
    if !executable_resolution_chain_examples::<D>() { return false; }
    if !wire_dispatch_regressions::<D>() { return false; }
    if !wire_tokenizer_boundary_regression() { return false; }
    true
}

} // verus!

fn regression_main<D>() {
    assert!(executable_c502_certificate_example::<D>(), "c502 replay regression failed");
    assert!(executable_source_variable_superposition_example::<D>(),
        "source-variable unification regression failed");
    assert!(executable_standardization_apart_example(),
        "standardization-apart collision regression failed");
    assert!(executable_freshening_work_accounting_example(),
        "freshening cumulative work regression failed");
    assert!(executable_clause_freshening_work_accounting_example(),
        "clause freshening cumulative work regression failed");
    assert!(executable_unifier_work_accounting_example(),
        "unifier cumulative work regression failed");
    assert!(executable_replay_substitution_work_accounting_example(),
        "replay substitution cumulative work regression failed");
    assert!(executable_replay_output_work_accounting_example(),
        "replay output cumulative work regression failed");
    assert!(executable_path_sequence_work_accounting_example(),
        "path sequence cumulative work regression failed");
    assert!(executable_selected_term_work_accounting_example(),
        "selected-term cumulative work regression failed");
    assert!(executable_atom_comparison_work_accounting_example(),
        "atom comparison cumulative work regression failed");
    assert!(executable_subsumption_literal_comparison_work_example(),
        "subsumption literal comparison work regression failed");
    assert!(executable_clause_deletion_work_accounting_example(),
        "clause deletion cumulative work regression failed");
    assert!(executable_superposition_preflight_replay_shared_work_example::<D>(),
        "superposition preflight/replay shared work regression failed");
    assert!(executable_dag_superposition_shared_work_example::<D>(),
        "DAG superposition shared work regression failed");
    assert!(executable_dag_first_order_resolution_shared_work_example::<D>(),
        "DAG first-order resolution shared work regression failed");
    assert!(executable_dag_equality_resolution_shared_work_example::<D>(),
        "DAG equality resolution shared work regression failed");
    assert!(executable_dag_clause_factoring_shared_work_example::<D>(),
        "DAG clause factoring shared work regression failed");
    assert!(executable_dag_subsumption_resolution_shared_work_example::<D>(),
        "DAG subsumption resolution shared work regression failed");
    assert!(executable_dag_weakening_shared_work_example::<D>(),
        "DAG weakening shared work regression failed");
    assert!(executable_dag_instantiation_shared_work_example::<D>(),
        "DAG instantiation shared work regression failed");
    assert!(executable_dag_condensation_shared_work_example::<D>(),
        "DAG condensation shared work regression failed");
    assert!(executable_dag_demodulation_shared_work_example::<D>(),
        "DAG demodulation shared work regression failed");
    assert!(executable_reflexivity_work_meter_example::<D>(),
        "reflexivity work-meter regression failed");
    assert!(executable_dag_reflexivity_shared_work_example::<D>(),
        "DAG reflexivity shared work regression failed");
    assert!(executable_dag_nullary_resolution_shared_work_example::<D>(),
        "DAG nullary resolution shared work regression failed");
    assert!(executable_dag_exact_resolution_shared_work_example::<D>(),
        "DAG exact resolution shared work regression failed");
    assert!(executable_equality_factoring_pivot_work_meter_example(),
        "equality factoring pivot work regression failed");
    assert!(executable_dag_equality_factoring_shared_work_example::<D>(),
        "DAG equality factoring shared work regression failed");
    assert!(executable_disjoint_parent_freshening_example::<D>(),
        "disjoint superposition freshening regression failed");
    assert!(executable_parent_variable_freshening_collision_rejected_example::<D>(),
        "superposition parent-variable collision regression failed");
    assert!(executable_superposition_certificate_example::<D>(),
        "superposition path regression failed");
    assert!(executable_dag_certification_examples::<D>(), "base DAG certification regression failed");
    assert!(executable_dag_global_work_budget_example::<D>(),
        "DAG cumulative work composition regression failed");
    assert!(executable_input_leaf_comparison_budget_example::<D>(),
        "input leaf comparison budget regression failed");
    assert!(executable_nullary_resolution_examples::<D>(), "nullary resolution regression failed");
    assert!(executable_first_order_resolution_examples::<D>(),
        "first-order resolution regression failed");
    assert!(executable_equality_resolution_examples::<D>(),
        "equality resolution regression failed");
    assert!(executable_clause_factoring_examples::<D>(),
        "clause factoring regression failed");
    assert!(executable_equality_factoring_examples::<D>(),
        "equality factoring regression failed");
    assert!(executable_resolution_dag_examples::<D>(), "resolution DAG regression failed");
    assert!(executable_first_order_resolution_dag_examples::<D>(),
        "first-order resolution DAG regression failed");
    assert!(executable_equality_resolution_dag_examples::<D>(),
        "equality resolution DAG regression failed");
    assert!(executable_clause_factoring_dag_examples::<D>(),
        "clause factoring DAG regression failed");
    assert!(executable_equality_factoring_dag_examples::<D>(),
        "equality factoring DAG regression failed");
    assert!(executable_subsumption_resolution_examples::<D>(),
        "subsumption resolution regression failed");
    assert!(executable_subsumption_resolution_dag_examples::<D>(),
        "subsumption resolution DAG regression failed");
    assert!(executable_weakening_examples::<D>(),
        "weakening regression failed");
    assert!(executable_weakening_dag_examples::<D>(),
        "weakening DAG regression failed");
    assert!(executable_demodulation_examples::<D>(),
        "demodulation regression failed");
    assert!(executable_demodulation_dag_examples::<D>(),
        "demodulation DAG regression failed");
    assert!(executable_instantiation_examples::<D>(),
        "instantiation regression failed");
    assert!(executable_instantiation_dag_examples::<D>(),
        "instantiation DAG regression failed");
    assert!(executable_condensation_examples::<D>(),
        "condensation regression failed");
    assert!(executable_condensation_dag_examples::<D>(),
        "condensation DAG regression failed");
    assert!(executable_reflexivity_examples::<D>(),
        "reflexivity regression failed");
    assert!(executable_reflexivity_dag_examples::<D>(),
        "reflexivity DAG regression failed");
    assert!(executable_transitivity_examples::<D>(),
        "transitivity regression failed");
    assert!(executable_transitivity_step_work_meter_example(),
        "transitivity step work-meter regression failed");
    assert!(executable_transitivity_fallback_scan_work_meter_example(),
        "transitivity fallback scan work-meter regression failed");
    assert!(executable_transitivity_dag_examples::<D>(),
        "transitivity DAG regression failed");
    assert!(executable_dag_transitivity_shared_work_example::<D>(),
        "DAG transitivity shared work regression failed");
    assert!(executable_symmetry_examples::<D>(),
        "symmetry regression failed");
    assert!(executable_symmetry_step_work_meter_example(),
        "symmetry step work-meter regression failed");
    assert!(executable_symmetry_dag_examples::<D>(),
        "symmetry DAG regression failed");
    assert!(executable_dag_symmetry_shared_work_example::<D>(),
        "DAG symmetry shared work regression failed");
    assert!(executable_excluded_middle_examples::<D>(),
        "excluded middle regression failed");
    assert!(executable_excluded_middle_work_meter_example(),
        "excluded middle work-meter regression failed");
    assert!(executable_excluded_middle_dag_examples::<D>(),
        "excluded middle DAG regression failed");
    assert!(executable_dag_excluded_middle_shared_work_example::<D>(),
        "DAG excluded middle shared work regression failed");
    assert!(executable_congruence_examples::<D>(),
        "congruence regression failed");
    assert!(executable_congruence_step_work_meter_example(),
        "congruence step work-meter regression failed");
    assert!(executable_congruence_dag_examples::<D>(),
        "congruence DAG regression failed");
    assert!(executable_dag_congruence_shared_work_example::<D>(),
        "DAG congruence shared work regression failed");
    assert!(executable_tautology_examples::<D>(),
        "tautology regression failed");
    assert!(executable_tautology_work_meter_example(),
        "tautology work-meter regression failed");
    assert!(executable_tautology_dag_examples::<D>(),
        "tautology DAG regression failed");
    assert!(executable_dag_tautology_shared_work_example::<D>(),
        "DAG tautology shared work regression failed");
    assert!(executable_dag_literal_permutation_shared_work_example::<D>(),
        "DAG literal permutation shared work regression failed");
    assert!(executable_dag_alpha_permutation_shared_work_example::<D>(),
        "DAG alpha/permutation work regression failed");
    assert!(executable_resolution_chain_examples::<D>(), "resolution-chain DAG regression failed");
    let alpha_wire_status = alpha_wire_dispatch_status::<D>();
    assert!(alpha_wire_status == 0,
        "alpha wire dispatch regression failed with status {alpha_wire_status}");
    assert!(wire_dispatch_regressions::<D>(), "verified wire-dispatch regression failed");
    assert!(wire_tokenizer_boundary_regression(), "verified wire-tokenizer boundary failed");
    assert!(bounded_cnf_identifier_examples(), "bounded CNF identifier regression failed");
    assert!(bounded_cnf_lexer_examples(), "bounded CNF lexer regression failed");
    let cnf_parser_result = bounded_cnf_annotated_parser_failure_code();
    assert!(
        cnf_parser_result == 0,
        "bounded annotated-CNF parser regression failed: code {cnf_parser_result}"
    );
    assert!(indexed_input_work_example::<D>(), "indexed input work regression failed");
    assert!(single_cnf_axiom_examples::<D>(), "single CNF axiom binding regression failed");
    assert!(run_examples::<D>(), "DAG certification regression failed");
    assert!(arbitrary_carrier_runtime_regressions(), "arbitrary carrier regression failed");
}

mod wire {
    use super::*;
    use std::io::{Read, Write};

    const MAX_BYTES: u64 = 4 * 1024 * 1024;
    pub fn run() {
        let mut bytes = Vec::new();
        let result = std::io::stdin().take(MAX_BYTES + 1).read_to_end(&mut bytes);
        let code = if result.is_err() || bytes.len() as u64 > MAX_BYTES { 4 }
            else { wire_tokenize(&bytes).map(|tokens| check_wire_tokens::<int>(&tokens)).unwrap_or(4) };
        let verdict = match code { 0 => "Ready", 1 => "Accepted", 2 => "CertifiedIR",
            3 => "Rejected", _ => "Unknown" };
        let _ = writeln!(std::io::stdout(), "MRS_VERUS 1 {}", verdict);
    }
}

fn main() {
    if std::env::args().skip(1).eq(["--wire-v1"]) { wire::run(); }
    else if std::env::args().len() == 1 { regression_main::<int>(); }
    else { std::process::exit(2); }
}
