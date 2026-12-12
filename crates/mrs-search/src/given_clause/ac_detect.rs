//! AC symbol detection and AC-axiom citation marking (extracted from given_clause.rs; semantics unchanged).

use super::*;

/// Scans the clause store for commutativity and associativity axioms:
/// Commutativity: `f(X,Y) = f(Y,X)`
/// Associativity: `f(f(X,Y),Z) = f(X,f(Y,Z))` or `f(X,f(Y,Z)) = f(f(X,Y),Z)`
/// Returns the set of commutative symbols, associative symbols, and the IDs of the axioms to remove.
#[allow(clippy::type_complexity)]
pub(super) fn detect_ac_symbols(
    state: &crate::state::SearchState,
) -> (
    HashSet<SymbolId>,
    HashSet<SymbolId>,
    Vec<mrs_core::clause::ClauseId>,
    Vec<(mrs_core::clause::ClauseId, SymbolId)>,
) {
    let mut comm = HashSet::default();
    let mut assoc = HashSet::default();
    let mut to_remove = Vec::new();
    let mut ac_axioms = Vec::new();
    for clause in state.clause_store.values() {
        if state.budget_expired() {
            break;
        }
        if clause.len() == 1
            && clause.literals[0].positive
            && let IdAtom::Eq(l, r) = &clause.literals[0].atom
            && let (TermNode::App(f1, args1), TermNode::App(f2, args2)) =
                (state.term_bank.get(*l), state.term_bank.get(*r))
            && f1 == f2
            && args1.len() == 2
            && args2.len() == 2
        {
            // Commutativity: f(x,y) = f(y,x)
            if let (TermNode::Var(x1), TermNode::Var(y1), TermNode::Var(x2), TermNode::Var(y2)) = (
                state.term_bank.get(args1[0]),
                state.term_bank.get(args1[1]),
                state.term_bank.get(args2[0]),
                state.term_bank.get(args2[1]),
            ) && x1 != y1
                && x1 == y2
                && y1 == x2
            {
                comm.insert(*f1);
                ac_axioms.push((clause.id, *f1));
                to_remove.push(clause.id);
                continue;
            }

            // Associativity: f(f(x,y),z) = f(x,f(y,z))
            // Left side: f(f(x,y),z)
            let is_assoc_left = if let TermNode::App(fl, args_l) = state.term_bank.get(args1[0]) {
                fl == f1 && args_l.len() == 2
            } else {
                false
            };

            // Right side: f(x,f(y,z))
            let is_assoc_right = if let TermNode::App(fr, args_r) = state.term_bank.get(args2[1]) {
                fr == f2 && args_r.len() == 2
            } else {
                false
            };

            if is_assoc_left && is_assoc_right {
                let TermNode::App(_, args_l) = state.term_bank.get(args1[0]) else {
                    unreachable!()
                };
                let TermNode::App(_, args_r) = state.term_bank.get(args2[1]) else {
                    unreachable!()
                };

                if let (
                    TermNode::Var(x1),
                    TermNode::Var(y1),
                    TermNode::Var(z1),
                    TermNode::Var(x2),
                    TermNode::Var(y2),
                    TermNode::Var(z2),
                ) = (
                    state.term_bank.get(args_l[0]),
                    state.term_bank.get(args_l[1]),
                    state.term_bank.get(args1[1]),
                    state.term_bank.get(args2[0]),
                    state.term_bank.get(args_r[0]),
                    state.term_bank.get(args_r[1]),
                ) && x1 != y1
                    && y1 != z1
                    && x1 != z1
                    && x1 == x2
                    && y1 == y2
                    && z1 == z2
                {
                    assoc.insert(*f1);
                    ac_axioms.push((clause.id, *f1));
                    // to_remove.push(clause.id); // DO NOT remove associativity axioms
                    continue;
                }
            }

            // Associativity reversed: f(x,f(y,z)) = f(f(x,y),z)
            let is_assoc_left_rev = if let TermNode::App(fl, args_l) = state.term_bank.get(args1[1])
            {
                fl == f1 && args_l.len() == 2
            } else {
                false
            };
            let is_assoc_right_rev =
                if let TermNode::App(fr, args_r) = state.term_bank.get(args2[0]) {
                    fr == f2 && args_r.len() == 2
                } else {
                    false
                };

            if is_assoc_left_rev && is_assoc_right_rev {
                let TermNode::App(_, args_l) = state.term_bank.get(args1[1]) else {
                    unreachable!()
                };
                let TermNode::App(_, args_r) = state.term_bank.get(args2[0]) else {
                    unreachable!()
                };

                if let (
                    TermNode::Var(x1),
                    TermNode::Var(y1),
                    TermNode::Var(z1),
                    TermNode::Var(x2),
                    TermNode::Var(y2),
                    TermNode::Var(z2),
                ) = (
                    state.term_bank.get(args1[0]),
                    state.term_bank.get(args_l[0]),
                    state.term_bank.get(args_l[1]),
                    state.term_bank.get(args_r[0]),
                    state.term_bank.get(args_r[1]),
                    state.term_bank.get(args2[1]),
                ) && x1 != y1
                    && y1 != z1
                    && x1 != z1
                    && x1 == x2
                    && y1 == y2
                    && z1 == z2
                {
                    assoc.insert(*f1);
                    ac_axioms.push((clause.id, *f1));
                    // to_remove.push(clause.id); // DO NOT remove associativity axioms
                    continue;
                }
            }
        }
    }
    to_remove.sort_unstable();
    ac_axioms.sort_unstable();
    (comm, assoc, to_remove, ac_axioms)
}

/// Debug-only consistency check for the two independent copies used in
/// superposition: the active-index partner and its proof/search store entry.
/// This intentionally avoids a verbose inference trace and fires only when
/// the copies diverge.
#[inline]
pub(super) fn assert_indexed_clause_matches_store(
    state: &SearchState,
    indexed: &IdClause,
    site: &str,
) {
    #[cfg(debug_assertions)]
    match state.clause_store.get(&indexed.id) {
        Some(stored) => debug_assert_eq!(
            indexed.literals, stored.literals,
            "superposition partner differs between processed index and clause store at {site}; id={} indexed_source={:?} stored_source={:?}",
            indexed.id.0, indexed.source, stored.source,
        ),
        None => panic!(
            "superposition partner is absent from clause store at {site}; id={} indexed_source={:?}",
            indexed.id.0, indexed.source,
        ),
    }
    #[cfg(not(debug_assertions))]
    let _ = (state, indexed, site);
}

pub(super) fn mark_ac_superposition(clause: &mut IdClause, ac_axiom_ids: &[ClauseId]) {
    let ClauseSource::Inference { rule, parents } = &mut clause.source else {
        return;
    };
    if *rule != "superposition" || ac_axiom_ids.is_empty() {
        return;
    }
    *rule = "ac_superposition";
    parents.extend(ac_axiom_ids.iter().copied());
}

pub(super) fn mark_ac_resolution(clause: &mut IdClause, ac_axiom_ids: &[ClauseId]) {
    let ClauseSource::Inference { rule, parents } = &mut clause.source else {
        return;
    };
    if *rule != "ac_resolution" || ac_axiom_ids.is_empty() {
        return;
    }
    parents.extend(ac_axiom_ids.iter().copied());
}
