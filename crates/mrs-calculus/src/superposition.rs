//! Superposition inference rule.
//!
//! Rewrites subterms in clauses using positive equality literals from another clause.
//! This is the key rule for handling equality in first-order theorem proving.
//!
//! - **Superposition Left**: rewrite into negative literals
//! - **Superposition Right**: rewrite into positive equality literals
//!
//! For each positive equality `l = r` in the equation clause, and each non-variable
//! subterm `u` in the target clause, if `mgu(l, u) = σ` and `lσ ≻ rσ`,
//! produce a new clause with `u` replaced by `r`, under `σ`.

use crate::HashSet;
use smallvec::SmallVec;

use mrs_core::Atom;
use mrs_core::SymbolId;
use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource, Literal};
use mrs_core::term::Term;

use crate::ordering::{TermComparison, TermOrdering};
use crate::rename::{max_var, max_var_id, rename_clause, rename_clause_id};
use mrs_core::term_bank::{
    IdAtom, IdClause, IdLiteral, IdSubstitution, TermBank, TermId, TermNode,
};
use mrs_core::witness::{ProofNodeId, ProofWitness};
use mrs_unify::ac_subset::AcSubsetBudget;

/// Performs all superposition inferences from `eq_clause` into `target`.
///
/// For each positive equality literal in `eq_clause`, rewrites matching
/// subterms in all literals of `target`.
///
/// Both orientations of each equality (l=r and r=l) are tried.
pub fn superpose(
    eq_clause: &Clause,
    target: &Clause,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
) -> Vec<Clause> {
    superpose_selected(
        eq_clause,
        target,
        ordering,
        id_gen,
        None,
        &HashSet::default(),
    )
}

pub fn superpose_id(
    eq_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
) -> Vec<IdClause> {
    superpose_selected_id(eq_clause, target, bank, ordering, id_gen, None, comm, assoc)
}

/// Like [`superpose`], but only rewrites into selected literals of the target.
///
/// `target_sel` restricts which literals in the target clause are eligible
/// for rewriting. `None` means all target literals are eligible.
/// The eq_clause's positive equalities are always eligible (no restriction).
///
/// `comm` is the set of binary function symbols treated as commutative for
/// unification of the `from` term against target subterms.
pub fn superpose_selected(
    eq_clause: &Clause,
    target: &Clause,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
) -> Vec<Clause> {
    let offset = max_var(eq_clause);
    let target_r = rename_clause(target, offset);
    let target_vars = target_r.free_vars();
    let mut results = Vec::new();

    for (i, eq_lit) in eq_clause.literals.iter().enumerate() {
        // Only superpose from positive equality literals
        if !eq_lit.is_positive() {
            continue;
        }
        let (left, right) = match &eq_lit.atom {
            Atom::Eq(l, r) => (l, r),
            _ => continue,
        };

        // Try both orientations: l→r and r→l
        for (from, to, is_left) in [(left, right, true), (right, left, false)] {
            // Standard superposition condition: don't superpose from a variable.
            // A variable from-term unifies with every non-variable subterm,
            // producing many useless inferences that explode the search space.
            if matches!(from, Term::Var(_)) {
                continue;
            }
            superpose_with(
                eq_clause,
                &target_r,
                i,
                from,
                to,
                is_left,
                ordering,
                id_gen,
                target_sel,
                comm,
                &target_vars,
                &mut results,
            );
        }
    }

    results
}

#[allow(clippy::too_many_arguments)]
pub fn superpose_selected_id(
    eq_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
) -> Vec<IdClause> {
    superpose_selected_id_until(
        eq_clause, target, bank, ordering, id_gen, target_sel, comm, assoc, None,
    )
}

/// Superposition with an optional deadline.
///
/// The caller may pass `deadline`; the routine then returns as soon as the
/// instant passes, possibly with a partial result set. Callers must treat a
/// return after the deadline as "search over budget" and discard the partial
/// results, because a partial resolvent set is not a sound basis for any
/// conclusion. The unbounded variant [`superpose_selected_id`] passes `None`.
///
/// The bound is checked in the innermost position loop, so a single call can no
/// longer run past the search deadline no matter how many rewrite positions it
/// would otherwise examine.
#[allow(clippy::too_many_arguments)]
pub fn superpose_selected_id_until(
    eq_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
    deadline: Option<std::time::Instant>,
) -> Vec<IdClause> {
    superpose_selected_id_until_budgeted(
        eq_clause,
        target,
        bank,
        ordering,
        id_gen,
        target_sel,
        comm,
        assoc,
        AC_SUBSET_MATCH_BUDGET,
        deadline,
    )
}

/// [`superpose_selected_id_until`] with the AC subset/permutation search budget
/// stated explicitly rather than taken from [`AC_SUBSET_MATCH_BUDGET`].
///
/// The budget is a *total* for the call, shared across every equation literal,
/// orientation and rewrite position. Running out is not an error the caller has
/// to handle: the affected positions simply produce no inference, which is the
/// same outcome as "no match here". Nothing partial is ever returned, so a
/// truncated search cannot be mistaken for a match.
#[allow(clippy::too_many_arguments)]
pub fn superpose_selected_id_until_budgeted(
    eq_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
    ac_subset_budget: u32,
    deadline: Option<std::time::Instant>,
) -> Vec<IdClause> {
    let mut ac_subset_budget = AcSubsetBudget::new(ac_subset_budget);
    let offset = max_var_id(eq_clause, bank);
    let target_r = rename_clause_id(target, offset, bank);
    let mut results = Vec::new();

    for (i, eq_lit) in eq_clause.literals.iter().enumerate() {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return results;
        }
        if !eq_lit.positive {
            continue;
        }
        let (left, right) = match &eq_lit.atom {
            IdAtom::Eq(l, r) => (*l, *r),
            _ => continue,
        };

        for (from, to, is_left) in [(left, right, true), (right, left, false)] {
            if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                return results;
            }
            if matches!(bank.get(from), mrs_core::term_bank::TermNode::Var(_)) {
                continue;
            }
            superpose_with_id(
                eq_clause,
                &target_r,
                i,
                from,
                to,
                is_left,
                bank,
                ordering,
                id_gen,
                target_sel,
                comm,
                assoc,
                &mut ac_subset_budget,
                &mut results,
                deadline,
            );
        }
    }

    results
}

#[allow(clippy::too_many_arguments)]
fn superpose_with_id(
    eq_clause: &IdClause,
    target: &IdClause,
    eq_lit_idx: usize,
    from: TermId,
    to: TermId,
    is_left: bool,
    bank: &mut TermBank,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
    ac_subset_budget: &mut AcSubsetBudget,
    results: &mut Vec<IdClause>,
    deadline: Option<std::time::Instant>,
) {
    // Retain rigidity for the incomplete theory-specific matching paths.
    // Ordinary syntactic unification below can bind either parent: `target`
    // is standardized apart and sigma is applied to the complete resolvent.
    let mut target_vars = HashSet::default();
    for literal in &target.literals {
        literal.collect_vars(bank, &mut target_vars);
    }

    for (j, target_lit) in target.literals.iter().enumerate() {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return;
        }
        if let Some(sel) = target_sel
            && !sel.contains(&j)
        {
            continue;
        }
        let Some(term_positions) = literal_term_positions_id(target_lit, bank, deadline) else {
            return;
        };

        for (arg_idx, base_term, positions) in term_positions {
            for position_index in 0..positions.len() {
                if let Some(limit) = deadline
                    && std::time::Instant::now() >= limit
                {
                    return;
                }
                // The position list stores each subterm ID directly, so the
                // common failed-match path neither allocates a path nor walks
                // the term again to recover that ID.
                let subterm = positions[position_index].term;

                // Two shapes, tried in this order.
                //
                // 1. Whole-subterm unification (syntactic first, then the
                //    restricted theory-aware implementation).
                // 2. The AC subset shape: under a commutative-associative
                //    symbol the equation side may instead fit into a *non-empty
                //    subset* of the subterm's AC arguments. The rigid whole-
                //    subterm unifier cannot express that shape at all, and it
                //    is the shape UI-1 records as lost capability.
                let from_root = match bank.get(from) {
                    TermNode::App(symbol, _) if assoc.contains(symbol) => Some(*symbol),
                    _ => None,
                };
                let assoc_only_root = from_root.is_some_and(|symbol| {
                    matches!(bank.get(subterm), TermNode::App(target_symbol, _) if *target_symbol == symbol)
                        && !comm.contains(&symbol)
                });
                // Syntactic unification is sound even in the presence of AC
                // axioms. Unlike matching used for demodulation, superposition
                // may instantiate either standardized-apart parent. Apply the
                // resulting substitution to every remaining literal below.
                // `ac_shape` records exactly which theory-aware matcher
                // produced this step (and, for the subset/segment shapes, the
                // flattened target operands it consumed) so the derived
                // clause can carry an exact-match witness. `None` is the
                // syntactic shape, which a verifier re-derives directly.
                let (sigma, replacement, ac_shape) = if let Ok(sigma) =
                    mrs_unify::robinson::unify_id(from, subterm, bank)
                {
                    (sigma, to, None)
                } else if assoc_only_root {
                    match assoc_replacement(
                        from,
                        to,
                        subterm,
                        bank,
                        assoc,
                        &target_vars,
                        ac_subset_budget,
                    ) {
                        Ok((sigma, replacement, consumed)) => (
                            sigma,
                            replacement,
                            Some((mrs_core::AcMatchKind::AssocSegment, consumed)),
                        ),
                        Err(_) => match mrs_unify::robinson::unify_ac_rigid_id(
                            from,
                            subterm,
                            bank,
                            comm,
                            assoc,
                            Some(&target_vars),
                        ) {
                            Ok(sigma) => {
                                (sigma, to, Some((mrs_core::AcMatchKind::Whole, Vec::new())))
                            }
                            Err(_) => continue,
                        },
                    }
                } else {
                    match mrs_unify::robinson::unify_ac_rigid_id(
                        from,
                        subterm,
                        bank,
                        comm,
                        assoc,
                        Some(&target_vars),
                    ) {
                        Ok(sigma) => (sigma, to, Some((mrs_core::AcMatchKind::Whole, Vec::new()))),
                        Err(_) => {
                            if let Ok((sigma, replacement, consumed)) = ac_subset_replacement(
                                from,
                                to,
                                subterm,
                                bank,
                                comm,
                                assoc,
                                &target_vars,
                                ac_subset_budget,
                            ) {
                                (
                                    sigma,
                                    replacement,
                                    Some((mrs_core::AcMatchKind::Subset, consumed)),
                                )
                            } else if let Ok((sigma, replacement, consumed)) = assoc_replacement(
                                from,
                                to,
                                subterm,
                                bank,
                                assoc,
                                &target_vars,
                                ac_subset_budget,
                            ) {
                                (
                                    sigma,
                                    replacement,
                                    Some((mrs_core::AcMatchKind::AssocSegment, consumed)),
                                )
                            } else {
                                continue;
                            }
                        }
                    }
                };

                let from_s = sigma.apply_term(from, bank);
                let to_s = sigma.apply_term(to, bank);
                let comp = ordering.compare_id(from_s, to_s, bank);
                // An exhausted LPO comparison is only a placeholder
                // `Incomparable`, not an ordering decision. In particular, do
                // not let it orient a superposition inference.
                if crate::ordering::lpo_budget_expired() {
                    return;
                }
                if comp == TermComparison::Less || comp == TermComparison::Equal {
                    continue;
                }

                // Materialize an owned path only for an inference that passed
                // both matching and ordering. The parent links are local to
                // this root and remain valid while interning adds new terms.
                let pos = term_position_path(&positions, position_index);
                let replaced_term = bank.replace_at(base_term, &pos, replacement);
                let replaced_lit = rebuild_literal_id(target_lit, arg_idx, replaced_term);
                let replaced_lit = sigma.apply_literal(&replaced_lit, bank);

                let mut new_lits = Vec::new();
                for (k, lit) in eq_clause.literals.iter().enumerate() {
                    if k != eq_lit_idx {
                        new_lits.push(sigma.apply_literal(lit, bank));
                    }
                }
                for (k, lit) in target.literals.iter().enumerate() {
                    if k != j {
                        new_lits.push(sigma.apply_literal(lit, bank));
                    }
                }
                new_lits.push(replaced_lit);

                let mut new_avatar = eq_clause.avatar.clone();
                new_avatar.extend_from_slice(&target.avatar);

                let mut derived = IdClause::new_avatar(
                    id_gen.next(),
                    new_lits,
                    ClauseSource::Inference {
                        rule: "superposition",
                        parents: vec![eq_clause.id, target.id].into(),
                    },
                    new_avatar,
                );
                // Materialize σ only for theory-aware matches: the exact
                // witness exists so a verifier need not re-run the AC
                // search, while syntactic steps (the overwhelming majority)
                // keep the historical `None` and are re-derived directly.
                let ac_match = ac_shape.map(|(kind, consumed)| {
                    let mut term_path = Vec::with_capacity(pos.len() + 1);
                    term_path.push(arg_idx);
                    term_path.extend(pos.iter().copied());
                    mrs_core::AcMatchWitness {
                        kind,
                        term_path,
                        consumed,
                        substitution: sigma.to_legacy(bank),
                    }
                });
                derived.witness = Some(ProofWitness::Superposition {
                    lhs_parent: eq_clause.proof_id.unwrap_or(ProofNodeId(eq_clause.id.0)),
                    rhs_parent: target.proof_id.unwrap_or(ProofNodeId(target.id.0)),
                    lhs_lit_idx: eq_lit_idx,
                    rhs_lit_idx: j,
                    term_path: pos,
                    orientation_left: is_left,
                    unifier: None,
                    ac_match,
                });
                results.push(derived);
            }
        }
    }
}

/// Deterministic ceiling on the AC subset/permutation search of one
/// `superpose_selected_id_until` call.
///
/// Matching a `k`-element pattern into an `m`-element argument list has
/// `m!/(m-k)!` candidate pairings for AC subset matching; ordered associative
/// matching has at most `m-k+1` segment starts per position. Each element
/// comparison recurses, so both are bounded rather than merely hoped to
/// terminate. Exhaustion is a non-success (see
/// [`mrs_unify::ac_subset::AcSubsetBudget`]); the value is a per-call total, not
/// a per-position one, so widening the rule cannot make its cost grow with the
/// size of the target clause.
pub const AC_SUBSET_MATCH_BUDGET: u32 = 4096;

/// The AC-subset shape of superposition: rewrite the arguments a match consumed
/// and leave every other argument of the target term in place.
///
/// Returns `(σ, replacement, consumed)` on success, where `replacement` is
/// the term that takes the subterm's place, built with `to` *uninstantiated* —
/// the caller applies `σ` to the rebuilt literal, exactly as it does for the
/// whole-subterm shape — and `consumed` holds the flattened target operand
/// indices the match consumed, for the exact [`AcMatchWitness`] record.
///
/// Every failure is a non-success: an unsupported AC shape, a match that would
/// bind a target variable, and an exhausted budget all return `Err`, so a
/// truncated or partial search can never be read as a match.
#[allow(clippy::too_many_arguments)]
fn ac_subset_replacement(
    from: TermId,
    to: TermId,
    subterm: TermId,
    bank: &mut TermBank,
    comm: &HashSet<SymbolId>,
    assoc: &HashSet<SymbolId>,
    target_vars: &HashSet<u32>,
    budget: &mut AcSubsetBudget,
) -> Result<(IdSubstitution, TermId, Vec<usize>), mrs_unify::UnifyError> {
    // Cheap gate before the matcher's own shape check: the whole-subterm
    // unifier fails on every non-AC symbol too, and without this the matcher is
    // entered tens of millions of times per bounded run just to be told the
    // symbol is not AC.
    let TermNode::App(symbol, _) = bank.get(subterm) else {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    };
    let symbol = *symbol;
    if !comm.contains(&symbol) || !assoc.contains(&symbol) {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    }

    let found = mrs_unify::ac_subset::match_ac_subset_rigid_id(
        from,
        subterm,
        bank,
        comm,
        assoc,
        Some(target_vars),
        budget,
    )?;

    let args = mrs_unify::ac_subset::flatten_ac(subterm, symbol, &found.subst, bank);
    if args.len() < 2 {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    }

    // Keep every argument the match did not consume, then append `to`. Dropping
    // an unmatched argument would be a different rule — one that can delete
    // hypotheses for free — so it is not available here.
    let mut kept: Vec<TermId> = Vec::with_capacity(args.len());
    let mut next = 0usize;
    for (index, &arg) in args.iter().enumerate() {
        if next < found.consumed.len() && found.consumed[next] == index {
            next += 1;
            continue;
        }
        kept.push(arg);
    }
    // `next == consumed.len()` says the consumed indices really were a subset of
    // this argument list. A match that took *every* argument is kept: it is the
    // whole-subterm shape under a permutation the rigid AC unifier never tries
    // (it looks at the flat list in order and reversed, not at all `m!`
    // pairings), and it cannot duplicate that path because the path is only
    // reached after the unifier has already failed.
    if next != found.consumed.len() {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    }
    kept.push(to);

    Ok((
        found.subst,
        rebuild_ac_term(kept, symbol, bank),
        found.consumed,
    ))
}

/// Ordered associative superposition. The source's flattened operands match a
/// contiguous segment of the target's flattened operands, in order. The segment
/// is replaced by the equation's right side and all remaining target operands
/// are retained. This is justified solely by associativity; no identity or
/// commutativity law is assumed here.
#[allow(clippy::too_many_arguments)]
fn assoc_replacement(
    from: TermId,
    to: TermId,
    subterm: TermId,
    bank: &mut TermBank,
    assoc: &HashSet<SymbolId>,
    target_vars: &HashSet<u32>,
    budget: &mut AcSubsetBudget,
) -> Result<(IdSubstitution, TermId, Vec<usize>), mrs_unify::UnifyError> {
    let TermNode::App(symbol, _) = bank.get(subterm) else {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    };
    let symbol = *symbol;
    if !assoc.contains(&symbol) {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    }
    let subst = IdSubstitution::new();
    let source = mrs_unify::ac_subset::flatten_ac(from, symbol, &subst, bank);
    let target = mrs_unify::ac_subset::flatten_ac(subterm, symbol, &subst, bank);
    // A unary f(X) is not an operand-level match: associativity cannot erase
    // the outer f. A source with at least two operands may match a contiguous
    // target segment of any length >= 2 through variable segment bindings.
    if source.len() < 2 {
        return Err(mrs_unify::UnifyError::UnsupportedShape);
    }

    let mut last_error = mrs_unify::UnifyError::NoAcSubsetMatch;
    for start in 0..target.len() {
        for end in start + 2..=target.len() {
            if !budget.consume() {
                return Err(mrs_unify::UnifyError::BudgetExhausted);
            }
            let mut candidate = IdSubstitution::new();
            if let Err(err) = assoc_match_sequence(
                &source,
                &target[start..end],
                symbol,
                &mut candidate,
                bank,
                assoc,
                target_vars,
                budget,
            ) {
                last_error = err;
                if last_error == mrs_unify::UnifyError::BudgetExhausted {
                    return Err(last_error);
                }
                continue;
            }
            let consumed: Vec<usize> = (start..end).collect();
            if start == 0 && end == target.len() {
                return Ok((candidate, to, consumed));
            }
            let mut rewritten = target[..start].to_vec();
            rewritten.push(to);
            rewritten.extend_from_slice(&target[end..]);
            return Ok((
                candidate,
                rebuild_ac_term(rewritten, symbol, bank),
                consumed,
            ));
        }
    }
    Err(last_error)
}

#[allow(clippy::too_many_arguments)]
fn assoc_match_sequence(
    pattern: &[TermId],
    target: &[TermId],
    symbol: SymbolId,
    subst: &mut IdSubstitution,
    bank: &mut TermBank,
    assoc: &HashSet<SymbolId>,
    rigid: &HashSet<u32>,
    budget: &mut AcSubsetBudget,
) -> Result<(), mrs_unify::UnifyError> {
    if !budget.consume() {
        return Err(mrs_unify::UnifyError::BudgetExhausted);
    }
    if pattern.is_empty() {
        return if target.is_empty() {
            Ok(())
        } else {
            Err(mrs_unify::UnifyError::NoAcSubsetMatch)
        };
    }
    if target.is_empty() || target.len() < pattern.len() {
        return Err(mrs_unify::UnifyError::NoAcSubsetMatch);
    }

    let current = assoc_deref(pattern[0], subst, bank);
    if matches!(bank.get(current), TermNode::Var(_)) {
        for length in 1..=target.len() - pattern.len() + 1 {
            if !budget.consume() {
                return Err(mrs_unify::UnifyError::BudgetExhausted);
            }
            let segment = rebuild_ac_term(target[..length].to_vec(), symbol, bank);
            let mut candidate = subst.clone();
            if let Err(err) =
                assoc_unify_element(current, segment, &mut candidate, bank, assoc, rigid, budget)
            {
                if err == mrs_unify::UnifyError::BudgetExhausted {
                    return Err(err);
                }
                continue;
            }
            match assoc_match_sequence(
                &pattern[1..],
                &target[length..],
                symbol,
                &mut candidate,
                bank,
                assoc,
                rigid,
                budget,
            ) {
                Ok(()) => {
                    *subst = candidate;
                    return Ok(());
                }
                Err(mrs_unify::UnifyError::BudgetExhausted) => {
                    return Err(mrs_unify::UnifyError::BudgetExhausted);
                }
                Err(_) => {}
            }
        }
        return Err(mrs_unify::UnifyError::NoAcSubsetMatch);
    }

    let mut candidate = subst.clone();
    assoc_unify_element(
        current,
        target[0],
        &mut candidate,
        bank,
        assoc,
        rigid,
        budget,
    )?;
    assoc_match_sequence(
        &pattern[1..],
        &target[1..],
        symbol,
        &mut candidate,
        bank,
        assoc,
        rigid,
        budget,
    )?;
    *subst = candidate;
    Ok(())
}

fn assoc_unify_element(
    pattern: TermId,
    target: TermId,
    subst: &mut IdSubstitution,
    bank: &mut TermBank,
    assoc: &HashSet<SymbolId>,
    rigid: &HashSet<u32>,
    budget: &mut AcSubsetBudget,
) -> Result<(), mrs_unify::UnifyError> {
    use mrs_core::term_bank::TermNode;
    if !budget.consume() {
        return Err(mrs_unify::UnifyError::BudgetExhausted);
    }
    let pattern = assoc_deref(pattern, subst, bank);
    let target = assoc_deref(target, subst, bank);
    if pattern == target {
        return Ok(());
    }
    match (bank.get(pattern).clone(), bank.get(target).clone()) {
        (TermNode::Var(var), _) => {
            if rigid.contains(&var) {
                return Err(mrs_unify::UnifyError::RigidVariable { var });
            }
            if assoc_occurs(var, target, subst, bank) {
                return Err(mrs_unify::UnifyError::OccursCheck { var });
            }
            subst.bind(var, target);
            Ok(())
        }
        (_, TermNode::Var(var)) => Err(mrs_unify::UnifyError::RigidVariable { var }),
        (TermNode::App(left_symbol, left_args), TermNode::App(right_symbol, right_args)) => {
            if left_symbol != right_symbol {
                return Err(mrs_unify::UnifyError::SymbolClash {
                    left: format!("{left_symbol:?}"),
                    right: format!("{right_symbol:?}"),
                });
            }
            if assoc.contains(&left_symbol) {
                let left = mrs_unify::ac_subset::flatten_ac(pattern, left_symbol, subst, bank);
                let right = mrs_unify::ac_subset::flatten_ac(target, left_symbol, subst, bank);
                return assoc_match_sequence(
                    &left,
                    &right,
                    left_symbol,
                    subst,
                    bank,
                    assoc,
                    rigid,
                    budget,
                );
            }
            if left_args.len() != right_args.len() {
                return Err(mrs_unify::UnifyError::ArityMismatch {
                    expected: left_args.len(),
                    found: right_args.len(),
                });
            }
            for (left, right) in left_args.into_iter().zip(right_args) {
                assoc_unify_element(left, right, subst, bank, assoc, rigid, budget)?;
            }
            Ok(())
        }
    }
}

fn assoc_deref(mut term: TermId, subst: &IdSubstitution, bank: &TermBank) -> TermId {
    while let TermNode::Var(var) = bank.get(term) {
        let Some(next) = subst.get(*var) else { break };
        term = next;
    }
    term
}

fn assoc_occurs(var: u32, term: TermId, subst: &IdSubstitution, bank: &TermBank) -> bool {
    let term = assoc_deref(term, subst, bank);
    match bank.get(term) {
        TermNode::Var(found) => *found == var,
        TermNode::App(_, args) => args.iter().any(|&arg| assoc_occurs(var, arg, subst, bank)),
    }
}

/// Rebuilds an AC term from a non-empty argument list in the prover's canonical
/// shape: right-nested, matching [`TermBank::ac_normalize`].
fn rebuild_ac_term(args: Vec<TermId>, symbol: SymbolId, bank: &mut TermBank) -> TermId {
    if args.len() == 1 {
        // The caller is rebuilding an AC subset rewrite after replacing the
        // consumed operands. Returning its only operand expresses that rewrite
        // and does not manufacture an f/1 application from a binary AC step.
        return args[0];
    }
    let mut rebuilt = args[args.len() - 1];
    for &arg in args[..args.len() - 1].iter().rev() {
        rebuilt = bank.intern_app(symbol, smallvec::SmallVec::from([arg, rebuilt]));
    }
    rebuilt
}

/// A non-variable position in a term, linked to its parent position instead
/// of owning a separately allocated `Vec<usize>` path. `parent` contains the
/// parent position index and this node's child index; a root has no parent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct TermPosition {
    term: TermId,
    parent: Option<(usize, usize)>,
}

/// Four common positions stay inline; larger terms retain the SmallVec heap
/// fallback because TPTP term depth and arity have no fixed upper bound.
type TermPositions = SmallVec<TermPosition, 4>;
type LiteralTermPositions = SmallVec<(usize, TermId, TermPositions), 2>;

fn collect_term_positions_id_until(
    term: TermId,
    parent: Option<(usize, usize)>,
    bank: &TermBank,
    positions: &mut TermPositions,
    deadline: Option<std::time::Instant>,
) -> Option<()> {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return None;
    }
    let TermNode::App(_, args) = bank.get(term) else {
        return Some(());
    };

    let position_index = positions.len();
    positions.push(TermPosition { term, parent });
    for (child_index, &child) in args.iter().enumerate() {
        collect_term_positions_id_until(
            child,
            Some((position_index, child_index)),
            bank,
            positions,
            deadline,
        )?;
    }
    Some(())
}

fn term_positions_id_until(
    term: TermId,
    bank: &TermBank,
    deadline: Option<std::time::Instant>,
) -> Option<TermPositions> {
    let mut positions = TermPositions::new();
    collect_term_positions_id_until(term, None, bank, &mut positions, deadline)?;
    Some(positions)
}

fn term_position_path(positions: &[TermPosition], mut position_index: usize) -> Vec<usize> {
    let mut path = Vec::new();
    while let Some((parent_index, child_index)) = positions[position_index].parent {
        path.push(child_index);
        position_index = parent_index;
    }
    path.reverse();
    path
}

fn literal_term_positions_id(
    lit: &IdLiteral,
    bank: &TermBank,
    deadline: Option<std::time::Instant>,
) -> Option<LiteralTermPositions> {
    match &lit.atom {
        IdAtom::Pred(_, args) => {
            let mut positions = LiteralTermPositions::new();
            for (i, &arg) in args.iter().enumerate() {
                if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                    return None;
                }
                positions.push((i, arg, term_positions_id_until(arg, bank, deadline)?));
            }
            Some(positions)
        }
        IdAtom::Eq(l, r) => {
            let mut positions = LiteralTermPositions::new();
            positions.push((0, *l, term_positions_id_until(*l, bank, deadline)?));
            positions.push((1, *r, term_positions_id_until(*r, bank, deadline)?));
            Some(positions)
        }
    }
}

fn rebuild_literal_id(lit: &IdLiteral, arg_idx: usize, replacement: TermId) -> IdLiteral {
    let new_atom = match &lit.atom {
        IdAtom::Pred(p, args) => {
            let mut new_args = args.clone();
            new_args[arg_idx] = replacement;
            IdAtom::Pred(*p, new_args)
        }
        IdAtom::Eq(l, r) => {
            if arg_idx == 0 {
                IdAtom::Eq(replacement, *r)
            } else {
                IdAtom::Eq(*l, replacement)
            }
        }
    };
    IdLiteral {
        positive: lit.positive,
        atom: new_atom,
    }
}

/// Tries superposition with a specific oriented equality `from → to`.
#[allow(clippy::too_many_arguments)]
fn superpose_with(
    eq_clause: &Clause,
    target: &Clause,
    eq_lit_idx: usize,
    from: &Term,
    to: &Term,
    is_left: bool,
    ordering: &TermOrdering,
    id_gen: &mut ClauseIdGen,
    target_sel: Option<&[usize]>,
    comm: &HashSet<SymbolId>,
    target_vars: &HashSet<u32>,
    results: &mut Vec<Clause>,
) {
    for (j, target_lit) in target.literals.iter().enumerate() {
        // Skip non-selected target literals
        if let Some(sel) = target_sel
            && !sel.contains(&j)
        {
            continue;
        }
        // Collect non-variable positions from the terms in this literal
        let term_positions = literal_term_positions(target_lit);

        for (base_term, positions) in &term_positions {
            for pos in positions {
                let subterm = match base_term.subterm_at(pos) {
                    Some(t) => t,
                    None => continue,
                };

                // Try to unify `from` with this subterm
                let sigma = match mrs_unify::unify(from, subterm).or_else(|_| {
                    mrs_unify::robinson::unify_comm_rigid(from, subterm, comm, target_vars)
                }) {
                    Ok(s) => s,
                    Err(_) => continue,
                };

                // Check ordering: from·σ ≻ to·σ (or incomparable)
                let from_s = sigma.apply_term(from);
                let to_s = sigma.apply_term(to);
                let comp = ordering.compare(&from_s, &to_s);
                if comp == TermComparison::Less || comp == TermComparison::Equal {
                    continue;
                }

                // Build the result clause
                let replaced_term = base_term.replace_at(pos, to);
                let replaced_lit = rebuild_literal(target_lit, base_term, &replaced_term);
                let replaced_lit = sigma.apply_literal(&replaced_lit);

                let mut new_lits = Vec::new();
                // Add remaining literals from eq_clause (except the equality used)
                for (k, lit) in eq_clause.literals.iter().enumerate() {
                    if k != eq_lit_idx {
                        new_lits.push(sigma.apply_literal(lit));
                    }
                }
                // Add remaining literals from target (except the one being rewritten)
                for (k, lit) in target.literals.iter().enumerate() {
                    if k != j {
                        new_lits.push(sigma.apply_literal(lit));
                    }
                }
                // Add the rewritten literal
                new_lits.push(replaced_lit);

                let mut new_avatar = eq_clause.avatar.clone();
                new_avatar.extend_from_slice(&target.avatar);

                let mut derived = Clause::new_avatar(
                    id_gen.next(),
                    new_lits,
                    ClauseSource::Inference {
                        rule: "superposition",
                        parents: vec![eq_clause.id, target.id].into(),
                    },
                    new_avatar,
                );
                derived.witness = Some(ProofWitness::Superposition {
                    lhs_parent: eq_clause.proof_id.unwrap_or(ProofNodeId(eq_clause.id.0)),
                    rhs_parent: target.proof_id.unwrap_or(ProofNodeId(target.id.0)),
                    lhs_lit_idx: eq_lit_idx,
                    rhs_lit_idx: j,
                    term_path: pos.clone(),
                    orientation_left: is_left,
                    unifier: Some(sigma),
                    // The legacy (non-interned) path carries no subset/segment
                    // matching, so there is no operand matching to record;
                    // the recorded unifier covers its commutative shape.
                    ac_match: None,
                });
                results.push(derived);
            }
        }
    }
}

/// Returns the terms from a literal along with their non-variable positions.
///
/// For `Pred(p, args)`: each argument and its positions.
/// For `Eq(l, r)`: both sides and their positions.
fn literal_term_positions(lit: &Literal) -> Vec<(&Term, Vec<Vec<usize>>)> {
    match &lit.atom {
        Atom::Pred(_, args) => args
            .iter()
            .map(|arg| (arg, arg.non_variable_positions()))
            .collect(),
        Atom::Eq(l, r) => {
            vec![
                (l, l.non_variable_positions()),
                (r, r.non_variable_positions()),
            ]
        }
    }
}

/// Rebuilds a literal after replacing a term.
///
/// Finds which part of the literal matches `original` and replaces it with `replacement`.
fn rebuild_literal(lit: &Literal, original: &Term, replacement: &Term) -> Literal {
    let new_atom = match &lit.atom {
        Atom::Pred(p, args) => {
            let new_args: Vec<Term> = args
                .iter()
                .map(|a| {
                    if std::ptr::eq(a, original) {
                        replacement.clone()
                    } else {
                        a.clone()
                    }
                })
                .collect();
            Atom::Pred(*p, new_args)
        }
        Atom::Eq(l, r) => {
            let new_l = if std::ptr::eq(l, original) {
                replacement.clone()
            } else {
                l.clone()
            };
            let new_r = if std::ptr::eq(r, original) {
                replacement.clone()
            } else {
                r.clone()
            };
            Atom::Eq(new_l, new_r)
        }
    };
    Literal {
        positive: lit.positive,
        atom: new_atom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource};
    use mrs_core::{Atom, Literal, SymbolTable, Term};

    fn input_clause(id_gen: &mut ClauseIdGen, lits: Vec<Literal>, name: &str) -> Clause {
        Clause::new(
            id_gen.next(),
            lits,
            ClauseSource::Input {
                name: name.into(),
                role: "axiom".into(),
            },
        )
    }

    #[test]
    fn compact_id_positions_reconstruct_paths_for_shared_subterms() {
        let mut symbols = SymbolTable::new();
        let f = symbols.intern("f");
        let g = symbols.intern("g");
        let a = symbols.intern("a");

        let mut bank = TermBank::new();
        let leaf = bank.intern_app(a, smallvec::SmallVec::<TermId, 4>::new());
        let variable = bank.intern_var(0);
        let nested = bank.intern_app(g, smallvec::SmallVec::from([leaf, variable]));
        let root = bank.intern_app(f, smallvec::SmallVec::from([nested, leaf]));

        let positions = term_positions_id_until(root, &bank, None).unwrap();
        let paths = (0..positions.len())
            .map(|index| term_position_path(&positions, index))
            .collect::<Vec<_>>();

        assert_eq!(paths, bank.non_variable_positions(root));
        for (position, path) in positions.iter().zip(&paths) {
            assert_eq!(Some(position.term), bank.subterm_at(root, path));
        }
    }

    #[test]
    fn superpose_simple_rewrite() {
        // Clause 1: f(a) = b
        // Clause 2: g(f(a)) != c  (negated goal)
        // Expected: g(b) != c (by replacing f(a) with b)
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let g = syms.intern("g");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");
        let mut id_gen = ClauseIdGen::new();
        let ordering = TermOrdering::KBO;

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
            "ax1",
        );

        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::eq(
                Term::app(g, vec![Term::app(f, vec![Term::constant(a)])]),
                Term::constant(c),
            ))],
            "goal",
        );

        let results = superpose(&c1, &c2, &ordering, &mut id_gen);
        assert!(
            !results.is_empty(),
            "should produce at least one superposition result"
        );

        // Check that at least one result contains g(b)
        let has_rewritten = results.iter().any(|clause| {
            clause.literals.iter().any(|lit| match &lit.atom {
                Atom::Eq(l, _r) => *l == Term::app(g, vec![Term::constant(b)]),
                _ => false,
            })
        });
        assert!(
            has_rewritten,
            "should contain g(b) after rewriting f(a) to b"
        );
    }

    #[test]
    fn superpose_no_equality_no_result() {
        // Clause 1: p(a) (no equality literal)
        // Clause 2: q(a)
        // No superposition possible
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();
        let ordering = TermOrdering::KBO;

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
            "ax2",
        );

        let results = superpose(&c1, &c2, &ordering, &mut id_gen);
        assert!(results.is_empty());
    }

    #[test]
    fn superpose_into_predicate() {
        // Clause 1: a = b
        // Clause 2: p(a)
        // Expected: p(b) (by replacing a with b in p(a))
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();
        let ordering = TermOrdering::KBO;

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(b)))],
            "ax1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax2",
        );

        let _results = superpose(&c1, &c2, &ordering, &mut id_gen);
        // a and b are constants with same weight. Precedence: b > a (later SymbolId).
        // So b > a, meaning a = b oriented as b → a. Try a → b: a !> b. Try b → a: b > a.
        // For superposition into p(a): need to unify "from" with "a".
        // When from=b, to=a: unify(b, a) fails (different constants).
        // When from=a, to=b: unify(a, a) succeeds, but need a > b? No, a < b. Skip.
        // Hmm, this means neither orientation works for rewriting a to b.
        //
        // Actually for a=b where b > a: the orientation should be b→a.
        // To rewrite p(a), we'd need from=something that unifies with a and from>to.
        // With from=a, to=b: a < b, so this fails.
        // With from=b, to=a: unify(b, a) fails since they're different constants.
        //
        // This is correct: superposition with ordering can't rewrite a→b
        // when b > a. We'd need the equality b=a or to use it the other way.
        // This is actually a feature of KBO: not all rewrites are allowed.
        //
        // For the search engine to solve a=b ⊢ p(b)→p(a) etc, it needs to
        // also try superposing c2 into c1 (the other direction).
        // That test belongs to the search integration.
    }

    #[test]
    fn superpose_with_variable() {
        // Clause 1: f(X) = X  (collapse rule)
        // Clause 2: ¬p(f(a))  (negative literal)
        // Expected: ¬p(a)     (by unifying X=a, replacing f(a) with a)
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();
        let ordering = TermOrdering::KBO;

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::var(0)]),
                Term::var(0),
            ))],
            "ax1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                p,
                vec![Term::app(f, vec![Term::constant(a)])],
            ))],
            "ax2",
        );

        let results = superpose(&c1, &c2, &ordering, &mut id_gen);
        // f(X) > X under KBO (weight 2 > weight 1), so orientation f(X) → X is valid.
        // Unify f(X) with f(a): X=a. Replace f(a) with a. Result: ¬p(a).
        assert!(!results.is_empty(), "should produce superposition result");
        let has_pa = results.iter().any(|clause| {
            clause.literals.iter().any(|lit| {
                lit.is_negative()
                    && match &lit.atom {
                        Atom::Pred(_, args) => args.len() == 1 && args[0] == Term::constant(a),
                        _ => false,
                    }
            })
        });
        assert!(has_pa, "should contain ¬p(a)");
    }

    #[test]
    fn superpose_instantiates_target_variable() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let p = syms.intern("p");
        let mut id_gen = ClauseIdGen::new();
        let equation = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
            "eq",
        );
        let target = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                p,
                vec![Term::app(f, vec![Term::var(0)])],
            ))],
            "target",
        );

        let results = superpose(&equation, &target, &TermOrdering::KBO, &mut id_gen);
        assert!(
            results.iter().any(|clause| clause.literals.iter().any(|lit| {
                matches!(&lit.atom, Atom::Pred(sym, args) if *sym == p && args == &vec![Term::constant(b)])
            })),
            "ordinary superposition must admit the target instance at a"
        );
    }

    #[test]
    fn superpose_tracks_parents() {
        let mut syms = SymbolTable::new();
        let f = syms.intern("f");
        let a = syms.intern("a");
        let _b = syms.intern("b");
        let p = syms.intern("p");
        let mut id_gen = ClauseIdGen::new();
        let ordering = TermOrdering::KBO;

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(
                Term::app(f, vec![Term::var(0)]),
                Term::var(0),
            ))],
            "ax1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                p,
                vec![Term::app(f, vec![Term::constant(a)])],
            ))],
            "ax2",
        );

        let results = superpose(&c1, &c2, &ordering, &mut id_gen);
        for clause in &results {
            if let ClauseSource::Inference { rule, parents } = &clause.source {
                assert_eq!(*rule, "superposition");
                assert_eq!(parents.len(), 2);
                assert_eq!(parents[0], c1.id);
                // Note: parent[1] is the original target id, not the renamed one
            }
        }
    }

    #[test]
    fn ac_rebuild_with_one_operand_does_not_invent_unary_application() {
        let mut symbols = SymbolTable::new();
        let f = symbols.intern("f");
        let a = symbols.intern("a");
        let b = symbols.intern("b");
        let d = symbols.intern("d");
        let mut bank = TermBank::new();
        let a = bank.intern_app(a, smallvec::SmallVec::from([]));
        let b = bank.intern_app(b, smallvec::SmallVec::from([]));
        let d = bank.intern_app(d, smallvec::SmallVec::from([]));

        assert_eq!(rebuild_ac_term(vec![a], f, &mut bank), a);

        let from = bank.intern_app(f, smallvec::SmallVec::from([a, b]));
        let mut commutative = HashSet::default();
        commutative.insert(f);
        let mut associative = HashSet::default();
        associative.insert(f);
        let mut budget = AcSubsetBudget::new(32);
        let (_, replacement, _) = ac_subset_replacement(
            from,
            d,
            from,
            &mut bank,
            &commutative,
            &associative,
            &HashSet::default(),
            &mut budget,
        )
        .expect("whole-term AC match succeeds");
        assert_eq!(replacement, d);
    }

    #[test]
    fn associative_single_operand_binding_is_not_wrapped_in_unary_symbol() {
        let mut symbols = SymbolTable::new();
        let f = symbols.intern("assoc_single_f");
        let a = symbols.intern("assoc_single_a");
        let b = symbols.intern("assoc_single_b");
        let c = symbols.intern("assoc_single_c");
        let mut bank = TermBank::new();
        let x = bank.intern_var(0);
        let a = bank.intern_app(a, smallvec::SmallVec::from([]));
        let b = bank.intern_app(b, smallvec::SmallVec::from([]));
        let c = bank.intern_app(c, smallvec::SmallVec::from([]));
        let from = bank.intern_app(f, smallvec::SmallVec::from([x, a]));
        let target = bank.intern_app(f, smallvec::SmallVec::from([c, a]));
        let mut associative = HashSet::default();
        associative.insert(f);
        let mut budget = AcSubsetBudget::new(32);

        let (subst, replacement, _) = assoc_replacement(
            from,
            b,
            target,
            &mut bank,
            &associative,
            &HashSet::default(),
            &mut budget,
        )
        .expect("ordered associative match succeeds");

        assert_eq!(replacement, b);
        assert_eq!(subst.get(0), Some(c));
    }
}
