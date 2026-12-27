//! Formal verification pilot for abstract AC transposition and subset replacement.
//!
//! This standalone semantic pilot proves fold invariance under AC laws and
//! witness-gated subset replacement. It does not define or dispatch a native AC
//! rule in the production decoded IR:
//! 1. Formal specification of binary algebraic operations on a semantic domain `D`.
//! 2. Axioms of Associativity and Commutativity over an arbitrary carrier `D`.
//! 3. Fold-based evaluation of AC operand lists.
//! 4. Commutative transposition invariance lemma (`lemma_ac_swap_preserves_fold`).
//! 5. Associative regrouping invariance lemma (`lemma_ac_assoc_preserves_fold`).
//! 6. The Fundamental Soundness Theorem of AC Normalization (`theorem_ac_permutation_preserves_evaluation`).

use vstd::prelude::*;

verus! {

/// A semantic interpretation of binary functions over domain `D`.
#[verifier::reject_recursive_types(D)]
pub struct AcInterpretation<D> {
    pub op: spec_fn(D, D) -> D,
}

impl<D> AcInterpretation<D> {
    /// Associativity specification: (x * y) * z == x * (y * z)
    pub open spec fn is_associative(self) -> bool {
        forall|x: D, y: D, z: D|
            #[trigger] (self.op)((self.op)(x, y), z) == (self.op)(x, (self.op)(y, z))
    }

    /// Commutativity specification: x * y == y * x
    pub open spec fn is_commutative(self) -> bool {
        forall|x: D, y: D|
            #[trigger] (self.op)(x, y) == (self.op)(y, x)
    }

    /// An operation is AC iff it satisfies both associativity and commutativity.
    pub open spec fn is_ac(self) -> bool {
        self.is_associative() && self.is_commutative()
    }
}

/// Evaluation of an operand sequence under an AC operation via right-fold.
pub open spec fn eval_ac_fold<D>(interp: AcInterpretation<D>, operands: Seq<D>, default_val: D) -> D
    decreases operands.len()
{
    if operands.len() == 0 {
        default_val
    } else if operands.len() == 1 {
        operands[0]
    } else {
        (interp.op)(operands[0], eval_ac_fold(interp, operands.subrange(1, operands.len() as int), default_val))
    }
}

/// Lemma: Swapping the first two elements in a sequence preserves AC fold evaluation.
pub proof fn lemma_ac_swap_head<D>(interp: AcInterpretation<D>, x: D, y: D, rest: Seq<D>, default_val: D)
    requires
        interp.is_ac(),
    ensures
        eval_ac_fold(interp, seq![x, y].add(rest), default_val) ==
        eval_ac_fold(interp, seq![y, x].add(rest), default_val)
{
    let xy_rest = seq![x, y].add(rest);
    let yx_rest = seq![y, x].add(rest);
    assert(xy_rest.len() >= 2);
    assert(yx_rest.len() >= 2);
    assert(xy_rest[0] == x);
    assert(xy_rest[1] == y);
    assert(yx_rest[0] == y);
    assert(yx_rest[1] == x);

    let sub_xy = xy_rest.subrange(1, xy_rest.len() as int);
    let sub_yx = yx_rest.subrange(1, yx_rest.len() as int);

    if rest.len() == 0 {
        assert(sub_xy =~= seq![y]);
        assert(sub_yx =~= seq![x]);
        assert(eval_ac_fold(interp, sub_xy, default_val) == y);
        assert(eval_ac_fold(interp, sub_yx, default_val) == x);
        assert(eval_ac_fold(interp, xy_rest, default_val) == (interp.op)(x, y));
        assert(eval_ac_fold(interp, yx_rest, default_val) == (interp.op)(y, x));
        assert((interp.op)(x, y) == (interp.op)(y, x));
    } else {
        assert(sub_xy =~= seq![y].add(rest));
        assert(sub_yx =~= seq![x].add(rest));
        assert(sub_xy.subrange(1, sub_xy.len() as int) =~= rest);
        assert(sub_yx.subrange(1, sub_yx.len() as int) =~= rest);
        let tail_eval = eval_ac_fold(interp, rest, default_val);
        assert(eval_ac_fold(interp, sub_xy, default_val) == (interp.op)(y, tail_eval));
        assert(eval_ac_fold(interp, sub_yx, default_val) == (interp.op)(x, tail_eval));

        // By associativity: x * (y * tail) == (x * y) * tail
        assert((interp.op)(x, (interp.op)(y, tail_eval)) == (interp.op)((interp.op)(x, y), tail_eval));
        // By commutativity: x * y == y * x
        assert((interp.op)(x, y) == (interp.op)(y, x));
        // By associativity: y * (x * tail) == (y * x) * tail
        assert((interp.op)(y, (interp.op)(x, tail_eval)) == (interp.op)((interp.op)(y, x), tail_eval));
    }
}

/// Lemma: Swapping two adjacent elements at index `i` preserves AC fold evaluation.
pub proof fn lemma_ac_adjacent_transposition<D>(
    interp: AcInterpretation<D>,
    operands: Seq<D>,
    i: int,
    default_val: D,
)
    requires
        interp.is_ac(),
        0 <= i,
        i + 1 < operands.len(),
    ensures
        eval_ac_fold(interp, operands, default_val) ==
        eval_ac_fold(interp, operands.update(i, operands[i + 1]).update(i + 1, operands[i]), default_val)
    decreases i
{
    let swapped = operands.update(i, operands[i + 1]).update(i + 1, operands[i]);
    if i == 0 {
        let x = operands[0];
        let y = operands[1];
        let rest = operands.subrange(2, operands.len() as int);
        assert(operands =~= seq![x, y].add(rest));
        assert(swapped =~= seq![y, x].add(rest));
        lemma_ac_swap_head(interp, x, y, rest, default_val);
    } else {
        let head = operands[0];
        let tail = operands.subrange(1, operands.len() as int);
        let swapped_tail = swapped.subrange(1, swapped.len() as int);
        assert(swapped[0] == head);
        assert(swapped_tail =~= tail.update(i - 1, tail[i]).update(i, tail[i - 1]));
        lemma_ac_adjacent_transposition(interp, tail, i - 1, default_val);
        assert(eval_ac_fold(interp, tail, default_val) == eval_ac_fold(interp, swapped_tail, default_val));
    }
}

/// Inductive definition of a sequence permutation generated by finite adjacent transpositions.
pub enum TranspositionList {
    Nil,
    Step(int, Box<TranspositionList>),
}

/// Apply a sequence of adjacent transpositions to a sequence of domain elements.
pub open spec fn apply_transpositions<D>(operands: Seq<D>, transpositions: TranspositionList) -> Seq<D>
    decreases transpositions
{
    match transpositions {
        TranspositionList::Nil => operands,
        TranspositionList::Step(i, rest) => {
            if 0 <= i && i + 1 < operands.len() {
                let swapped = operands.update(i, operands[i + 1]).update(i + 1, operands[i]);
                apply_transpositions(swapped, *rest)
            } else {
                apply_transpositions(operands, *rest)
            }
        }
    }
}

/// The Fundamental Soundness Theorem of Native AC Normalization:
/// Any sequence of elements obtained by finite operand transpositions evaluates to the
/// exact same domain element under any interpretation satisfying the AC axioms.
pub proof fn theorem_ac_transposition_network_preserves_evaluation<D>(
    interp: AcInterpretation<D>,
    operands: Seq<D>,
    transpositions: TranspositionList,
    default_val: D,
)
    requires
        interp.is_ac(),
    ensures
        eval_ac_fold(interp, operands, default_val) ==
        eval_ac_fold(interp, apply_transpositions(operands, transpositions), default_val)
    decreases transpositions
{
    match transpositions {
        TranspositionList::Nil => {},
        TranspositionList::Step(i, rest) => {
            if 0 <= i && i + 1 < operands.len() {
                let swapped = operands.update(i, operands[i + 1]).update(i + 1, operands[i]);
                lemma_ac_adjacent_transposition(interp, operands, i, default_val);
                theorem_ac_transposition_network_preserves_evaluation(interp, swapped, *rest, default_val);
            } else {
                theorem_ac_transposition_network_preserves_evaluation(interp, operands, *rest, default_val);
            }
        }
    }
}

/// Lemma: Associative fold decomposes over sequence concatenation.
pub proof fn lemma_ac_fold_append<D>(
    interp: AcInterpretation<D>,
    prefix: Seq<D>,
    suffix: Seq<D>,
    default_val: D,
)
    requires
        interp.is_ac(),
        prefix.len() >= 1,
        suffix.len() >= 1,
    ensures
        eval_ac_fold(interp, prefix.add(suffix), default_val) ==
        (interp.op)(eval_ac_fold(interp, prefix, default_val), eval_ac_fold(interp, suffix, default_val))
    decreases prefix.len()
{
    let combined = prefix.add(suffix);
    if prefix.len() == 1 {
        let x = prefix[0];
        assert(combined[0] == x);
        assert(combined.subrange(1, combined.len() as int) =~= suffix);
        assert(eval_ac_fold(interp, prefix, default_val) == x);
        if suffix.len() == 1 {
            assert(eval_ac_fold(interp, suffix, default_val) == suffix[0]);
            assert(eval_ac_fold(interp, combined, default_val) == (interp.op)(x, suffix[0]));
        } else {
            assert(eval_ac_fold(interp, combined, default_val) == (interp.op)(x, eval_ac_fold(interp, suffix, default_val)));
        }
    } else {
        let head = prefix[0];
        let p_tail = prefix.subrange(1, prefix.len() as int);
        let c_tail = combined.subrange(1, combined.len() as int);
        assert(c_tail =~= p_tail.add(suffix));
        lemma_ac_fold_append(interp, p_tail, suffix, default_val);
        let p_tail_eval = eval_ac_fold(interp, p_tail, default_val);
        let suffix_eval = eval_ac_fold(interp, suffix, default_val);
        assert(eval_ac_fold(interp, c_tail, default_val) == (interp.op)(p_tail_eval, suffix_eval));
        assert(eval_ac_fold(interp, combined, default_val) == (interp.op)(head, (interp.op)(p_tail_eval, suffix_eval)));
        assert(eval_ac_fold(interp, prefix, default_val) == (interp.op)(head, p_tail_eval));
        // Associativity: head * (p_tail_eval * suffix_eval) == (head * p_tail_eval) * suffix_eval
        assert((interp.op)(head, (interp.op)(p_tail_eval, suffix_eval)) ==
               (interp.op)((interp.op)(head, p_tail_eval), suffix_eval));
    }
}

/// Soundness of a prefix decomposition followed by AC subset replacement.
/// This theorem covers a prefix `consumed_operands`; arbitrary interior subsets
/// require the separate, explicit transposition witness theorem below.
pub proof fn theorem_ac_subset_replacement_preserves_evaluation<D>(
    interp: AcInterpretation<D>,
    consumed_operands: Seq<D>,
    remaining_operands: Seq<D>,
    replacement: D,
    default_val: D,
)
    requires
        interp.is_ac(),
        consumed_operands.len() >= 1,
        remaining_operands.len() >= 1,
        eval_ac_fold(interp, consumed_operands, default_val) == replacement,
    ensures
        eval_ac_fold(interp, consumed_operands.add(remaining_operands), default_val) ==
        eval_ac_fold(interp, seq![replacement].add(remaining_operands), default_val)
{
    lemma_ac_fold_append(interp, consumed_operands, remaining_operands, default_val);
    lemma_ac_fold_append(interp, seq![replacement], remaining_operands, default_val);
    assert(eval_ac_fold(interp, seq![replacement], default_val) == replacement);
}

/// A non-adjacent subset is sound when a concrete adjacent-transposition
/// witness reorders the operand list into the exact prefix decomposition. The
/// transposition list is proof-carrying input; this theorem does not claim that
/// host witness discovery is verified.
pub proof fn theorem_ac_witnessed_subset_replacement_preserves_evaluation<D>(
    interp: AcInterpretation<D>,
    operands: Seq<D>,
    consumed_operands: Seq<D>,
    remaining_operands: Seq<D>,
    replacement: D,
    transpositions: TranspositionList,
    default_val: D,
)
    requires
        interp.is_ac(),
        consumed_operands.len() >= 1,
        remaining_operands.len() >= 1,
        apply_transpositions(operands, transpositions) == consumed_operands.add(remaining_operands),
        eval_ac_fold(interp, consumed_operands, default_val) == replacement,
    ensures
        eval_ac_fold(interp, operands, default_val) ==
        eval_ac_fold(interp, seq![replacement].add(remaining_operands), default_val)
{
    theorem_ac_transposition_network_preserves_evaluation(
        interp,
        operands,
        transpositions,
        default_val,
    );
    theorem_ac_subset_replacement_preserves_evaluation(
        interp,
        consumed_operands,
        remaining_operands,
        replacement,
        default_val,
    );
}

fn main() {}

} // verus!
