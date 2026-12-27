//! Standalone formal pilot for a linked N-ary term representation (Phase 3 study).
//!
//! This module formally proves:
//! 1. Native N-ary term representation via structural mutually recursive `TermList` and `Term::App`.
//! 2. N-ary substitution functions (`apply`, `apply_list`) with structural termination.
//! 3. Semantic interpretation (`eval`, `eval_list`) over an arbitrary carrier `D`.
//! 4. N-ary subterm position lookup (`term_at_position`) and replacement (`replace_at_position`).
//! 5. Soundness of equality replacement at arbitrary N-ary term positions (`position_replacement_preserves_evaluation`).
//!
//! These definitions and the replacement theorem are a standalone model only;
//! this file does not prove a Wire-v2 decoder, host encoder, substitution
//! composition, unification, or production superposition replay.

use vstd::prelude::*;

verus! {

pub enum TermList {
    Nil,
    Cons(Box<Term>, Box<TermList>),
}

pub enum Term {
    Var(u64),
    App(u64, Box<TermList>),
}

pub struct Substitution {
    pub bindings: Seq<(u64, Term)>,
}

pub open spec fn lookup_rec(bindings: Seq<(u64, Term)>, v: u64, n: nat) -> Option<Term>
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

pub open spec fn lookup(sigma: Substitution, v: u64) -> Option<Term> {
    lookup_rec(sigma.bindings, v, sigma.bindings.len())
}

pub open spec fn apply(term: Term, sigma: Substitution) -> Term
    decreases term
{
    match term {
        Term::Var(v) => match lookup(sigma, v) {
            Some(t) => t,
            None => Term::Var(v),
        },
        Term::App(f, children) => Term::App(f, Box::new(apply_list(*children, sigma))),
    }
}

pub open spec fn apply_list(list: TermList, sigma: Substitution) -> TermList
    decreases list
{
    match list {
        TermList::Nil => TermList::Nil,
        TermList::Cons(head, tail) => TermList::Cons(
            Box::new(apply(*head, sigma)),
            Box::new(apply_list(*tail, sigma)),
        ),
    }
}

#[verifier::reject_recursive_types(D)]
pub struct Interpretation<D> {
    pub domain: ISet<D>,
    pub functions: IMap<(u64, Seq<D>), D>,
    pub predicates: IMap<(u64, Seq<D>), bool>,
}

#[verifier::reject_recursive_types(D)]
pub struct Valuation<D> {
    pub values: IMap<u64, D>,
}

pub open spec fn eval<D>(term: Term, interp: Interpretation<D>, valuation: Valuation<D>) -> D
    decreases term
{
    match term {
        Term::Var(v) => valuation.values[v],
        Term::App(f, children) => interp.functions[(f, eval_list(*children, interp, valuation))],
    }
}

pub open spec fn eval_list<D>(list: TermList, interp: Interpretation<D>, valuation: Valuation<D>) -> Seq<D>
    decreases list
{
    match list {
        TermList::Nil => seq![],
        TermList::Cons(head, tail) => seq![eval(*head, interp, valuation)] + eval_list(*tail, interp, valuation),
    }
}

pub struct TermPosition {
    pub path: Seq<nat>,
}

pub open spec fn term_at_position(term: Term, position: TermPosition, depth: nat) -> Option<Term>
    recommends depth <= position.path.len()
    decreases term
{
    if depth == position.path.len() {
        Some(term)
    } else {
        match term {
            Term::Var(_) => None,
            Term::App(_, children) => {
                let child_index = position.path[depth as int];
                list_at_position(*children, child_index, position, depth + 1)
            }
        }
    }
}

pub open spec fn list_at_position(list: TermList, child_index: nat, position: TermPosition, depth: nat) -> Option<Term>
    recommends depth <= position.path.len()
    decreases list
{
    match list {
        TermList::Nil => None,
        TermList::Cons(head, tail) => {
            if child_index == 0 {
                term_at_position(*head, position, depth)
            } else {
                list_at_position(*tail, (child_index - 1) as nat, position, depth)
            }
        }
    }
}

pub open spec fn replace_at_position(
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
            Term::Var(_) => None,
            Term::App(f, children) => {
                let child_index = position.path[depth as int];
                match replace_list_at_position(*children, child_index, position, replacement, depth + 1) {
                    Some(new_children) => Some(Term::App(f, Box::new(new_children))),
                    None => None,
                }
            }
        }
    }
}

pub open spec fn replace_list_at_position(
    list: TermList,
    child_index: nat,
    position: TermPosition,
    replacement: Term,
    depth: nat,
) -> Option<TermList>
    recommends depth <= position.path.len()
    decreases list
{
    match list {
        TermList::Nil => None,
        TermList::Cons(head, tail) => {
            if child_index == 0 {
                match replace_at_position(*head, position, replacement, depth) {
                    Some(new_head) => Some(TermList::Cons(Box::new(new_head), tail)),
                    None => None,
                }
            } else {
                match replace_list_at_position(*tail, (child_index - 1) as nat, position, replacement, depth) {
                    Some(new_tail) => Some(TermList::Cons(head, Box::new(new_tail))),
                    None => None,
                }
            }
        }
    }
}



pub enum Atom {
    Pred(u64, Box<TermList>),
    Eq(Term, Term),
}

pub open spec fn eval_atom<D>(atom: Atom, interp: Interpretation<D>, valuation: Valuation<D>) -> bool
    decreases atom
{
    match atom {
        Atom::Pred(p, children) => interp.predicates[(p, eval_list(*children, interp, valuation))],
        Atom::Eq(left, right) => eval(left, interp, valuation) == eval(right, interp, valuation),
    }
}

pub proof fn position_replacement_preserves_evaluation<D>(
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
            Term::Var(_) => {
                assert(term_at_position(term, position, depth) == None);
            },
            Term::App(f, children) => {
                let child_index = position.path[depth as int];
                list_position_replacement_preserves_evaluation(
                    *children, child_index, position, replacement, interp, valuation, depth + 1,
                );
            },
        }
    }
}

pub proof fn list_position_replacement_preserves_evaluation<D>(
    list: TermList,
    child_index: nat,
    position: TermPosition,
    replacement: Term,
    interp: Interpretation<D>,
    valuation: Valuation<D>,
    depth: nat,
)
    requires
        interp.functions.is_full(),
        depth <= position.path.len(),
        list_at_position(list, child_index, position, depth).is_some(),
        match list_at_position(list, child_index, position, depth) {
            Some(found) => eval(found, interp, valuation) == eval(replacement, interp, valuation),
            None => false,
        },
    ensures
        replace_list_at_position(list, child_index, position, replacement, depth).is_some(),
        match replace_list_at_position(list, child_index, position, replacement, depth) {
            Some(replaced) => eval_list(replaced, interp, valuation) == eval_list(list, interp, valuation),
            None => false,
        }
    decreases list
{
    match list {
        TermList::Nil => {},
        TermList::Cons(head, tail) => {
            if child_index == 0 {
                position_replacement_preserves_evaluation(
                    *head, position, replacement, interp, valuation, depth,
                );
            } else {
                list_position_replacement_preserves_evaluation(
                    *tail, (child_index - 1) as nat, position, replacement, interp, valuation, depth,
                );
            }
        }
    }
}

fn main() {}
}
