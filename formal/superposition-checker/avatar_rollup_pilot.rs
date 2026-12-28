//! Standalone semantic pilot for the propositional AVATAR split/SAT roll-up.
//!
//! This file is deliberately not part of the production checker. It proves
//! two small facts about a two-component Boolean abstraction: marker clauses
//! plus component implications recover the original split clause, and the
//! split clause together with both branch-refutation clauses is unsatisfiable.
//! It does not verify host marker erasure, branch enumeration, trace binding,
//! or the production root-DAG construction.

use vstd::prelude::*;

verus! {

/// A signed propositional variable used only by this finite semantic model.
pub struct PropLiteral {
    pub variable: nat,
    pub positive: bool,
}

pub open spec fn literal_value(valuation: Seq<bool>, literal: PropLiteral) -> bool
    recommends literal.variable < valuation.len()
{
    if literal.positive {
        valuation[literal.variable as int]
    } else {
        !valuation[literal.variable as int]
    }
}

/// A clause is interpreted as the disjunction of its signed Boolean literals.
pub open spec fn clause_value(valuation: Seq<bool>, clause: Seq<PropLiteral>) -> bool
    recommends forall|i: int| 0 <= i < clause.len() ==> clause[i].variable < valuation.len()
{
    exists|i: int| 0 <= i < clause.len() && literal_value(valuation, clause[i])
}

pub open spec fn positive(variable: nat) -> PropLiteral {
    PropLiteral { variable, positive: true }
}

pub open spec fn negative(variable: nat) -> PropLiteral {
    PropLiteral { variable, positive: false }
}

/// In the two-component abstraction, a marker is only an over-approximation:
/// when marker `p` is true, its original component clause must be true. Thus
/// the split clause `p | q` and both component clauses `C_p | ~p`, `C_q | ~q`
/// imply the original clause `C_p | C_q`.
pub proof fn lemma_avatar_marker_components_recover_split(
    valuation: Seq<bool>,
    p: nat,
    q: nat,
    component_p: Seq<PropLiteral>,
    component_q: Seq<PropLiteral>,
)
    requires
        p < valuation.len(),
        q < valuation.len(),
        forall|i: int| 0 <= i < component_p.len() ==> component_p[i].variable < valuation.len(),
        forall|i: int| 0 <= i < component_q.len() ==> component_q[i].variable < valuation.len(),
        clause_value(valuation, seq![positive(p), positive(q)]),
        clause_value(valuation, component_p.add(seq![negative(p)])),
        clause_value(valuation, component_q.add(seq![negative(q)])),
    ensures
        clause_value(valuation, component_p.add(component_q)),
{
    if valuation[p as int] {
        assert(!literal_value(valuation, negative(p)));
        let augmented = component_p.add(seq![negative(p)]);
        let witness = choose|i: int| 0 <= i < augmented.len() && literal_value(valuation, augmented[i]);
        if witness < component_p.len() {
            assert(augmented[witness] == component_p[witness]);
            assert(clause_value(valuation, component_p));
            let component_witness = choose|i: int| 0 <= i < component_p.len() && literal_value(valuation, component_p[i]);
            assert(component_p.add(component_q)[component_witness] == component_p[component_witness]);
            assert(clause_value(valuation, component_p.add(component_q)));
        } else {
            assert(witness == component_p.len());
            assert(augmented[witness] == negative(p));
            assert(false);
        }
    } else {
        assert(valuation[q as int]);
        assert(!literal_value(valuation, negative(q)));
        let augmented = component_q.add(seq![negative(q)]);
        let witness = choose|i: int| 0 <= i < augmented.len() && literal_value(valuation, augmented[i]);
        if witness < component_q.len() {
            assert(augmented[witness] == component_q[witness]);
            assert(clause_value(valuation, component_q));
            let component_witness = choose|i: int| 0 <= i < component_q.len() && literal_value(valuation, component_q[i]);
            assert(component_p.add(component_q)[component_p.len() + component_witness] == component_q[component_witness]);
            assert(clause_value(valuation, component_p.add(component_q)));
        } else {
            assert(witness == component_q.len());
            assert(augmented[witness] == negative(q));
            assert(false);
        }
    }
}

/// The usual binary-resolution resolvent, with the selected pivot literals
/// deleted. Its semantic soundness is independent of how a host found the
/// pivot: falsity of both parents forces every resolvent literal false.
pub open spec fn resolution_resolvent(
    left: Seq<PropLiteral>,
    right: Seq<PropLiteral>,
    left_pivot: int,
    right_pivot: int,
) -> Seq<PropLiteral>
    recommends
        0 <= left_pivot < left.len(),
        0 <= right_pivot < right.len(),
{
    left.subrange(0, left_pivot)
        .add(left.subrange(left_pivot + 1, left.len() as int))
        .add(right.subrange(0, right_pivot))
        .add(right.subrange(right_pivot + 1, right.len() as int))
}

pub proof fn lemma_resolution_preserves_falsity(
    valuation: Seq<bool>,
    left: Seq<PropLiteral>,
    right: Seq<PropLiteral>,
    left_pivot: int,
    right_pivot: int,
)
    requires
        0 <= left_pivot < left.len(),
        0 <= right_pivot < right.len(),
        left[left_pivot].variable == right[right_pivot].variable,
        left[left_pivot].positive != right[right_pivot].positive,
        forall|i: int| 0 <= i < left.len() ==> left[i].variable < valuation.len(),
        forall|i: int| 0 <= i < right.len() ==> right[i].variable < valuation.len(),
        !clause_value(valuation, left),
        !clause_value(valuation, right),
    ensures
        !clause_value(valuation, resolution_resolvent(left, right, left_pivot, right_pivot)),
{
    let left_without = left.subrange(0, left_pivot)
        .add(left.subrange(left_pivot + 1, left.len() as int));
    let right_without = right.subrange(0, right_pivot)
        .add(right.subrange(right_pivot + 1, right.len() as int));
    let resolvent = left_without.add(right_without);
    assert forall|i: int| 0 <= i < resolvent.len() implies !literal_value(valuation, resolvent[i]) by {
        if i < left_without.len() {
            if i < left_pivot {
                assert(left_without[i] == left[i]);
                assert(!clause_value(valuation, left));
                assert(!literal_value(valuation, left[i]));
            } else {
                let source = i + 1;
                assert(left_without[i] == left[source]);
                assert(!clause_value(valuation, left));
                assert(!literal_value(valuation, left[source]));
            }
        } else {
            let j = i - left_without.len();
            if j < right_pivot {
                assert(right_without[j] == right[j]);
                assert(!clause_value(valuation, right));
                assert(!literal_value(valuation, right[j]));
            } else {
                let source = j + 1;
                assert(right_without[j] == right[source]);
                assert(!clause_value(valuation, right));
                assert(!literal_value(valuation, right[source]));
            }
        }
    }
    assert(!clause_value(valuation, resolvent));
}

/// A concrete SAT roll-up shape: split clause `p | q`, followed by the two
/// branch refutations `~p` and `~q`. The conclusion is the empty clause.
pub proof fn theorem_avatar_two_branch_rollup_is_unsatisfiable(
    valuation: Seq<bool>,
    p: nat,
    q: nat,
)
    requires
        p < valuation.len(),
        q < valuation.len(),
    ensures
        !(clause_value(valuation, seq![positive(p), positive(q)])
            && clause_value(valuation, seq![negative(p)])
            && clause_value(valuation, seq![negative(q)])),
{
    if valuation[p as int] {
        assert(!clause_value(valuation, seq![negative(p)]));
    } else if valuation[q as int] {
        assert(!clause_value(valuation, seq![negative(q)]));
    } else {
        assert(!clause_value(valuation, seq![positive(p), positive(q)]));
    }
}

} // verus!

fn main() {}
