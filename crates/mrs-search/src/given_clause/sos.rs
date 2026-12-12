//! Set-of-support pre-flight for the given-clause loop (extracted from given_clause.rs; semantics unchanged).

use super::*;

/// Consecutive productive-free iterations after which a set-of-support
/// restriction is dropped. A restriction that cannot generate anything is not
/// focusing the search, it is ending it.
pub(super) const SOS_STALL_LIMIT: u32 = 64;

/// Whether the set-of-support gate would block **every** inference the input
/// clauses admit.
///
/// Returns `false` as soon as one input pair is inference-capable with at least
/// one parent inside the support set, in which case the restriction is kept.
///
/// The input set is the *post-clausification* clause set, which for FEQ is far
/// larger than the problem file suggests: `SWX070+1` has 148 FOF axioms and
/// 105 772 clauses after clausification. Enumerating every ordered pair of those
/// is ~1.1x10^10 comparisons, which ran for hours before being removed, and since
/// this runs before the given-clause loop it has no deadline check and produces
/// no progress output — the run just stops emitting lines after `% Problem:`.
///
/// Selected predicate literals are grouped by symbol and polarity first.
/// Enumerating opposite-polarity members of those groups is an exact candidate
/// set: predicates with different symbols cannot resolve. Each candidate pair
/// then answers both questions at once — whether it is support-set connected and
/// whether any inference exists. The cost is proportional to same-symbol,
/// opposite-polarity literal pairs rather than all clause pairs.
///
/// The verdict is unchanged in both directions. A wrong `true` runs unrestricted,
/// which can only cost solves; a wrong `false` keeps a restriction that should
/// have been dropped, which can only cost solves. Neither loses a proof.
pub(super) fn sos_blocks_every_input_inference(
    state: &mut SearchState,
    input_ids: &[mrs_core::clause::ClauseId],
    sos_depth: u32,
    literal_selection: &LiteralSelection,
) -> bool {
    let clauses: Vec<IdClause> = input_ids
        .iter()
        .filter_map(|id| state.clause_store.get(id).cloned())
        .filter(|c| !c.is_empty())
        .collect();
    if clauses.is_empty() {
        return false;
    }
    // The pre-flight is about whether an inference is *available*; use the
    // configuration's own literal selection so the answer matches the loop.
    let selections: Vec<Vec<usize>> = clauses
        .iter()
        .take_while(|_| !state.budget_expired())
        .map(|c| selected_literals_id(c, literal_selection, &state.term_bank))
        .collect();
    if state.budget_expired() {
        return false;
    }

    // Index selected positive and negative predicate literals by symbol. The
    // old pre-flight paid O(n^2) even when every clause had a distinct
    // predicate; these postings only generate pairs that could resolve.
    type ByPolarity = (Vec<(usize, usize)>, Vec<(usize, usize)>);
    let mut by_predicate: HashMap<SymbolId, ByPolarity> = HashMap::default();
    for (ci, clause) in clauses.iter().enumerate() {
        if state.budget_expired() {
            return false;
        }
        for (li, lit) in clause.literals.iter().enumerate() {
            if !selections[ci].contains(&li) {
                continue;
            }
            let IdAtom::Pred(ps, _) = &lit.atom else {
                continue;
            };
            let entry = by_predicate.entry(*ps).or_default();
            if lit.positive {
                entry.0.push((ci, li));
            } else {
                entry.1.push((ci, li));
            }
        }
    }
    let mut any_inference_at_all = false;
    for (positives, negatives) in by_predicate.values() {
        for (i, li) in positives {
            for (j, lj) in negatives {
                if state.budget_expired() {
                    return false;
                }
                if i == j {
                    continue;
                }
                if selected_atoms_unify(&clauses[*i], *li, &clauses[*j], *lj, state) {
                    any_inference_at_all = true;
                    if clauses[*i].distance < sos_depth || clauses[*j].distance < sos_depth {
                        return false;
                    }
                }
            }
        }
    }
    any_inference_at_all
}

/// Largest variable index in a term.
pub(super) fn max_var_id(term: &Term) -> u32 {
    match term {
        Term::Var(v) => *v,
        Term::App(_, args) => args.iter().map(max_var_id).max().unwrap_or(0),
    }
}

/// Renumbers every variable in `term` by `offset`, making it variable-disjoint
/// from another term.
pub(super) fn shift_vars(term: &Term, offset: u32) -> Term {
    match term {
        Term::Var(v) => Term::var(v + offset),
        Term::App(s, args) => Term::app(*s, args.iter().map(|a| shift_vars(a, offset)).collect()),
    }
}

/// Whether two clauses can produce at least one resolvent under the given
/// literal selections.
#[cfg(test)]
pub(super) fn pair_can_resolve(
    left: &IdClause,
    left_sel: &[usize],
    right: &IdClause,
    right_sel: &[usize],
    state: &mut SearchState,
) -> bool {
    for (i, li) in left.literals.iter().enumerate() {
        if !left_sel.contains(&i) {
            continue;
        }
        for (j, lj) in right.literals.iter().enumerate() {
            if !right_sel.contains(&j) || li.positive == lj.positive {
                continue;
            }
            if selected_atoms_unify(left, i, right, j, state) {
                return true;
            }
        }
    }
    false
}

/// Whether two selected literals of opposite polarity have unifiable predicate
/// atoms.
///
/// Both atoms must be predicate atoms; unifying `p(args)` against `q(args')`
/// only succeeds when `p == q`, so this also answers "do these two literals
/// share a predicate symbol".
pub(super) fn selected_atoms_unify(
    left: &IdClause,
    li: usize,
    right: &IdClause,
    lj: usize,
    state: &mut SearchState,
) -> bool {
    let (IdAtom::Pred(ps, pa), IdAtom::Pred(qs, qa)) =
        (&left.literals[li].atom, &right.literals[lj].atom)
    else {
        return false;
    };
    let to_term = |sym: SymbolId, args: &[TermId]| {
        Term::app(
            sym,
            args.iter().map(|a| state.term_bank.to_legacy(*a)).collect(),
        )
    };
    // Clause-local variable numbering: the two terms' `Var(0)` are
    // different variables, so shift the right one clear before unifying
    // or unification reports a spurious occurs-check failure (and the
    // pre-flight concludes, wrongly, that no inference is available).
    let lt = to_term(*ps, pa);
    let rt = shift_vars(&to_term(*qs, qa), max_var_id(&lt) + 1);
    mrs_unify::unify(&lt, &rt).is_ok()
}
