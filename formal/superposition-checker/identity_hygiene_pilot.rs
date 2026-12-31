//! Standalone formal pilot for clause-identity hygiene invariants.
//!
//! This file is deliberately not part of the production checker. It proves two
//! small facts used as design targets for identity-preserving transformations:
//!
//! 1. An injective variable renaming preserves term identity, literal polarity,
//!    and variable-occurrence membership.
//! 2. A finite adjacent-transposition network on a literal sequence preserves
//!    every literal's occurrence multiplicity and therefore membership.
//!
//! It does not verify host-side witness discovery, substitution depth limits,
//! decoded-IR transport, AVATAR marker erasure, or the production proof checker.

use vstd::prelude::*;

verus! {

/// A small first-order term model sufficient for identity-preservation proofs.
pub enum Term {
    Var(u64),
    Const(u64),
    App1(u64, Box<Term>),
    App2(u64, Box<Term>, Box<Term>),
}

#[verifier::reject_recursive_types]
pub struct Renaming {
    pub map: spec_fn(u64) -> u64,
}

impl Renaming {
    pub open spec fn same_image(self, a: u64, b: u64) -> bool {
        (self.map)(a) == (self.map)(b)
    }

    pub open spec fn is_injective(self) -> bool {
        forall|a: u64, b: u64|
            #[trigger] self.same_image(a, b) ==> a == b
    }
}

pub open spec fn term_size(term: Term) -> nat
    decreases term
{
    match term {
        Term::Var(_) | Term::Const(_) => 1,
        Term::App1(_, child) => 1 + term_size(*child),
        Term::App2(_, left, right) => 1 + term_size(*left) + term_size(*right),
    }
}

pub open spec fn rename_term(renaming: Renaming, term: Term) -> Term
    decreases term
{
    match term {
        Term::Var(variable) => Term::Var((renaming.map)(variable)),
        Term::Const(symbol) => Term::Const(symbol),
        Term::App1(symbol, child) => {
            Term::App1(symbol, Box::new(rename_term(renaming, *child)))
        },
        Term::App2(symbol, left, right) => Term::App2(
            symbol,
            Box::new(rename_term(renaming, *left)),
            Box::new(rename_term(renaming, *right)),
        ),
    }
}

pub open spec fn term_has_var(term: Term, variable: u64) -> bool
    decreases term
{
    match term {
        Term::Var(v) => v == variable,
        Term::Const(_) => false,
        Term::App1(_, child) => term_has_var(*child, variable),
        Term::App2(_, left, right) => {
            term_has_var(*left, variable) || term_has_var(*right, variable)
        },
    }
}

proof fn rename_term_injective(renaming: Renaming, left: Term, right: Term)
    requires
        renaming.is_injective(),
    ensures
        rename_term(renaming, left) == rename_term(renaming, right) <==> left == right,
    decreases term_size(left) + term_size(right),
{
    if rename_term(renaming, left) == rename_term(renaming, right) {
        match (left, right) {
            (Term::Var(a), Term::Var(b)) => {
                assert((renaming.map)(a) == (renaming.map)(b));
                assert(renaming.same_image(a, b));
                assert(a == b);
            },
            (Term::Const(a), Term::Const(b)) => {
                assert(a == b);
            },
            (Term::App1(fa, la), Term::App1(fb, lb)) => {
                assert(fa == fb);
                rename_term_injective(renaming, *la, *lb);
                assert(*la == *lb);
            },
            (Term::App2(fa, la, ra), Term::App2(fb, lb, rb)) => {
                assert(fa == fb);
                rename_term_injective(renaming, *la, *lb);
                rename_term_injective(renaming, *ra, *rb);
                assert(*la == *lb);
                assert(*ra == *rb);
            },
            _ => {
                assert(false);
            },
        }
    }
}

proof fn rename_term_has_var(renaming: Renaming, term: Term, variable: u64)
    requires
        renaming.is_injective(),
    ensures
        term_has_var(rename_term(renaming, term), (renaming.map)(variable))
            <==> term_has_var(term, variable),
    decreases term,
{
    match term {
        Term::Var(v) => {
            if (renaming.map)(v) == (renaming.map)(variable) {
                assert(renaming.same_image(v, variable));
                assert(v == variable);
            }
            if v == variable {
                assert(renaming.same_image(v, variable));
                assert((renaming.map)(v) == (renaming.map)(variable));
            }
        },
        Term::Const(_) => {},
        Term::App1(_, child) => {
            rename_term_has_var(renaming, *child, variable);
        },
        Term::App2(_, left, right) => {
            rename_term_has_var(renaming, *left, variable);
            rename_term_has_var(renaming, *right, variable);
        },
    }
}

pub struct Literal {
    pub positive: bool,
    pub term: Term,
}

pub open spec fn rename_literal(renaming: Renaming, literal: Literal) -> Literal {
    Literal {
        positive: literal.positive,
        term: rename_term(renaming, literal.term),
    }
}

proof fn rename_literal_preserves_polarity(renaming: Renaming, literal: Literal)
    ensures
        rename_literal(renaming, literal).positive == literal.positive,
{
}

proof fn rename_literal_injective(renaming: Renaming, left: Literal, right: Literal)
    requires
        renaming.is_injective(),
    ensures
        rename_literal(renaming, left) == rename_literal(renaming, right)
            <==> left == right,
{
    if rename_literal(renaming, left) == rename_literal(renaming, right) {
        assert(left.positive == right.positive);
        assert(rename_term(renaming, left.term) == rename_term(renaming, right.term));
        rename_term_injective(renaming, left.term, right.term);
        assert(left.term == right.term);
        assert(left == right);
    }
}

/// Recursive occurrence count over a literal sequence. This is the formal
/// counterpart of multiplicity-aware literal matching: duplicates are counted
/// as separate occurrences, not collapsed as a set.
pub open spec fn occurrence_count(sequence: Seq<Literal>, needle: Literal) -> nat
    decreases sequence.len()
{
    if sequence.len() == 0 {
        0
    } else {
        (if sequence[0] == needle { 1nat } else { 0nat })
            + occurrence_count(sequence.subrange(1, sequence.len() as int), needle)
    }
}

pub open spec fn seq_contains(sequence: Seq<Literal>, needle: Literal) -> bool
    decreases sequence.len()
{
    if sequence.len() == 0 {
        false
    } else {
        sequence[0] == needle
            || seq_contains(sequence.subrange(1, sequence.len() as int), needle)
    }
}

proof fn occurrence_count_positive_iff_contains(
    sequence: Seq<Literal>,
    needle: Literal,
)
    ensures
        (occurrence_count(sequence, needle) > 0) <==> seq_contains(sequence, needle),
    decreases sequence.len(),
{
    if sequence.len() == 0 {
    } else {
        occurrence_count_positive_iff_contains(
            sequence.subrange(1, sequence.len() as int),
            needle,
        );
    }
}

proof fn occurrence_count_append(
    left: Seq<Literal>,
    right: Seq<Literal>,
    needle: Literal,
)
    ensures
        occurrence_count(left.add(right), needle)
            == occurrence_count(left, needle) + occurrence_count(right, needle),
    decreases left.len(),
{
    if left.len() == 0 {
        assert(left.add(right) =~= right);
    } else {
        assert(left.add(right)[0] == left[0]);
        assert(
            left.add(right).subrange(1, left.add(right).len() as int)
                =~= left.subrange(1, left.len() as int).add(right)
        );
        occurrence_count_append(
            left.subrange(1, left.len() as int),
            right,
            needle,
        );
    }
}

proof fn occurrence_count_swap_pair(
    first: Literal,
    second: Literal,
    needle: Literal,
)
    ensures
        occurrence_count(seq![first, second], needle)
            == occurrence_count(seq![second, first], needle),
{
    assert(seq![first, second][0] == first);
    assert(seq![first, second].subrange(1, 2) =~= seq![second]);
    assert(seq![second, first][0] == second);
    assert(seq![second, first].subrange(1, 2) =~= seq![first]);
    assert(seq![second].subrange(1, 1) =~= Seq::empty());
    assert(seq![first].subrange(1, 1) =~= Seq::empty());
    assert(occurrence_count(Seq::empty(), needle) == 0);
    assert(
        occurrence_count(seq![second], needle)
            == (if second == needle { 1nat } else { 0nat })
    );
    assert(
        occurrence_count(seq![first], needle)
            == (if first == needle { 1nat } else { 0nat })
    );
    assert(
        occurrence_count(seq![first, second], needle)
            == (if first == needle { 1nat } else { 0nat })
                + (if second == needle { 1nat } else { 0nat })
    );
    assert(
        occurrence_count(seq![second, first], needle)
            == (if second == needle { 1nat } else { 0nat })
                + (if first == needle { 1nat } else { 0nat })
    );
}

pub open spec fn transposed(sequence: Seq<Literal>, index: int) -> Seq<Literal> {
    if 0 <= index && index + 1 < sequence.len() {
        sequence
            .update(index, sequence[index + 1])
            .update(index + 1, sequence[index])
    } else {
        sequence
    }
}

proof fn occurrence_count_transposed(
    sequence: Seq<Literal>,
    needle: Literal,
    index: int,
)
    ensures
        occurrence_count(sequence, needle) == occurrence_count(transposed(sequence, index), needle),
{
    if 0 <= index && index + 1 < sequence.len() {
        let prefix = sequence.subrange(0, index);
        let suffix = sequence.subrange(index + 2, sequence.len() as int);
        let first = sequence[index];
        let second = sequence[index + 1];
        let pair = seq![first, second];
        let reversed_pair = seq![second, first];
        let original_prefix = prefix.add(pair);
        let swapped_prefix = prefix.add(reversed_pair);
        assert(sequence =~= original_prefix.add(suffix));
        assert(transposed(sequence, index) =~= swapped_prefix.add(suffix));
        occurrence_count_append(original_prefix, suffix, needle);
        occurrence_count_append(prefix, pair, needle);
        occurrence_count_append(swapped_prefix, suffix, needle);
        occurrence_count_append(prefix, reversed_pair, needle);
        occurrence_count_swap_pair(first, second, needle);
    }
}

pub enum TranspositionList {
    Nil,
    Step(int, Box<TranspositionList>),
}

pub open spec fn apply_transpositions(
    sequence: Seq<Literal>,
    transpositions: TranspositionList,
) -> Seq<Literal>
    decreases transpositions
{
    match transpositions {
        TranspositionList::Nil => sequence,
        TranspositionList::Step(index, rest) => {
            apply_transpositions(transposed(sequence, index), *rest)
        },
    }
}

proof fn occurrence_count_transpositions_preserved(
    sequence: Seq<Literal>,
    transpositions: TranspositionList,
    needle: Literal,
)
    ensures
        occurrence_count(sequence, needle)
            == occurrence_count(apply_transpositions(sequence, transpositions), needle),
    decreases transpositions,
{
    match transpositions {
        TranspositionList::Nil => {},
        TranspositionList::Step(index, rest) => {
            occurrence_count_transposed(sequence, needle, index);
            occurrence_count_transpositions_preserved(
                transposed(sequence, index),
                *rest,
                needle,
            );
        },
    }
}

/// A witnessed finite transposition network preserves both literal multiplicity
/// and literal membership. Nothing here checks how a host computes the network.
pub proof fn theorem_transpositions_preserve_literal_identity(
    sequence: Seq<Literal>,
    transpositions: TranspositionList,
    needle: Literal,
)
    ensures
        occurrence_count(sequence, needle)
            == occurrence_count(apply_transpositions(sequence, transpositions), needle),
        seq_contains(sequence, needle)
            <==> seq_contains(apply_transpositions(sequence, transpositions), needle),
{
    occurrence_count_transpositions_preserved(sequence, transpositions, needle);
    occurrence_count_positive_iff_contains(sequence, needle);
    occurrence_count_positive_iff_contains(
        apply_transpositions(sequence, transpositions),
        needle,
    );
}

fn main() {}

} // verus!
