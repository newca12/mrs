//! Subsumption: detecting and removing redundant clauses.
//!
//! A clause `C1` subsumes clause `C2` if there exists a substitution `σ`
//! such that every literal in `σ(C1)` appears in `C2`. When `C1` subsumes `C2`,
//! `C2` is logically redundant and can be deleted without losing completeness.
//!
//! Uses one-way matching (not unification) since we only bind variables in `C1`.

use mrs_core::Atom;
use mrs_core::Substitution;
use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource, Literal};
use mrs_core::term::Term;
use mrs_core::witness::{ProofNodeId, ProofWitness};

use crate::rename::{is_ground_id, max_var, max_var_id, rename_clause, rename_clause_id};
use mrs_core::term_bank::{
    IdAtom, IdClause, IdLiteral, IdSubstitution, TermBank, TermId, TermNode,
};

pub fn subsumes_id(c1: &IdClause, c2: &IdClause, bank: &mut TermBank) -> bool {
    subsumes_id_until(c1, c2, bank, None)
}

/// Subsumption test with an optional deadline. A `false` result after the
/// deadline is inconclusive; callers must check the deadline before treating
/// it as proof that no subsumption exists.
pub fn subsumes_id_until(
    c1: &IdClause,
    c2: &IdClause,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> bool {
    if c1.literals.len() > c2.literals.len() {
        return false;
    }
    if c1.literals.is_empty() {
        return true;
    }

    let (c1_has_pos, c1_has_neg) = c1.literals.iter().fold((false, false), |(p, n), l| {
        (p || l.positive, n || !l.positive)
    });
    let (c2_has_pos, c2_has_neg) = c2.literals.iter().fold((false, false), |(p, n), l| {
        (p || l.positive, n || !l.positive)
    });
    if (c1_has_pos && !c2_has_pos) || (c1_has_neg && !c2_has_neg) {
        return false;
    }

    let offset = max_var_id(c2, bank);
    // A ground `c1` is unchanged by the rename, so the renamed copy is a pure
    // clone of a clause the caller already holds. `rename_clause_id` interns
    // every renamed subterm, so skipping it when there is nothing to rename is
    // the difference between one hash lookup per subterm and none. Unit
    // equalities are ground, and on an equational problem they are most of the
    // subsumption candidate set.
    let renamed;
    let c1_literals: &[IdLiteral] = if is_ground_id(c1, bank) {
        &c1.literals
    } else {
        renamed = pattern_clause(c1, offset, bank);
        &renamed.literals
    };

    let subst = IdSubstitution::new();
    let mut steps = 0usize;
    match_literals_id(
        c1_literals,
        &c2.literals,
        None,
        &subst,
        offset,
        bank,
        &mut steps,
        deadline,
    )
}

/// Maximum cached renamed patterns per term bank. The cap keeps this memoized
/// optimization bounded while retaining enough recent patterns to avoid the
/// clear-all churn seen at much smaller limits on compact LCL searches.
const MAX_PATTERN_RENAMES: usize = 1_048_576;

/// Standardize an active clause apart, reusing the interned copy for the same
/// clause/offset. The source snapshot prevents stale reuse after a rewrite that
/// keeps the clause ID.
fn pattern_clause(clause: &IdClause, offset: u32, bank: &mut TermBank) -> std::sync::Arc<IdClause> {
    if let Some((source, renamed)) = bank.pattern_renames.get(&(clause.id, offset))
        && source.as_slice() == clause.literals.as_slice()
    {
        return std::sync::Arc::clone(renamed);
    }
    if bank.pattern_renames.len() >= MAX_PATTERN_RENAMES {
        bank.clear_pattern_renames();
    }
    let renamed = std::sync::Arc::new(rename_clause_id(clause, offset, bank));
    bank.pattern_renames.insert(
        (clause.id, offset),
        (clause.literals.clone(), std::sync::Arc::clone(&renamed)),
    );
    renamed
}

/// Backtracking step limit for subsumption matching.
///
/// Subsumption checking is NP-complete in clause width.  For large clauses
/// (e.g. the 200-literal `HWV`-domain problems), naive backtracking can run
/// for billions of iterations on a single call, bypassing the wall-clock
/// time-limit check.  Capping at 5 000 steps makes the check fail-fast
/// instead, allowing the given-clause loop to continue and respect the limit.
const SUBSUMPTION_STEP_LIMIT: usize = 5_000;

#[cfg(test)]
mod transform_tests;

#[allow(clippy::too_many_arguments)]
fn match_literals_id(
    remaining: &[IdLiteral],
    targets: &[IdLiteral],
    target_flipped_idx: Option<usize>,
    current_subst: &IdSubstitution,
    min_bindable: u32,
    bank: &mut TermBank,
    steps: &mut usize,
    deadline: Option<std::time::Instant>,
) -> bool {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return false;
    }
    if remaining.is_empty() {
        return true;
    }
    *steps += 1;
    if *steps > SUBSUMPTION_STEP_LIMIT {
        return false;
    }

    let lit = &remaining[0];
    let rest = &remaining[1..];

    for (target_idx, target_lit) in targets.iter().enumerate() {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return false;
        }
        let target_pos = if target_flipped_idx == Some(target_idx) {
            !target_lit.positive
        } else {
            target_lit.positive
        };
        if lit.positive != target_pos {
            continue;
        }

        if let Some(extended) = match_atoms_id(
            &lit.atom,
            &target_lit.atom,
            current_subst,
            min_bindable,
            bank,
            deadline,
        ) && match_literals_id(
            rest,
            targets,
            target_flipped_idx,
            &extended,
            min_bindable,
            bank,
            steps,
            deadline,
        ) {
            return true;
        }
    }

    false
}

fn match_atoms_id(
    pattern: &IdAtom,
    target: &IdAtom,
    current_subst: &IdSubstitution,
    min_bindable: u32,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> Option<IdSubstitution> {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return None;
    }
    match (pattern, target) {
        (IdAtom::Pred(p1, args1), IdAtom::Pred(p2, args2)) => {
            if p1 != p2 || args1.len() != args2.len() {
                return None;
            }
            let mut subst = current_subst.clone();
            for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                    return None;
                }
                let a1_applied = apply_subst_flat_id(&subst, a1, bank, deadline);
                if !match_single_term_id(a1_applied, a2, &mut subst, min_bindable, bank, deadline) {
                    return None;
                }
            }
            Some(subst)
        }
        (IdAtom::Eq(l1, r1), IdAtom::Eq(l2, r2)) => match_eq_orientation_id(
            (*l1, *r1),
            (*l2, *r2),
            current_subst,
            min_bindable,
            bank,
            deadline,
        )
        .or_else(|| {
            match_eq_orientation_id(
                (*l1, *r1),
                (*r2, *l2),
                current_subst,
                min_bindable,
                bank,
                deadline,
            )
        }),
        _ => None,
    }
}

/// Return every one-way matching substitution for an atom pair, including both
/// orientations of equality. The source variables must be standardized apart
/// from the target and are the only variables that may be bound.
///
/// This is used by SAT-based subsumption resolution to expose alternative
/// equality matches as separate Boolean choices. The ordinary backtracking
/// matcher should continue to use [`match_atoms_id`], which stops at its first
/// successful equality orientation.
pub fn subsumption_resolution_atom_match_options_id(
    pattern: &IdAtom,
    target: &IdAtom,
    min_bindable: u32,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> Vec<IdSubstitution> {
    match (pattern, target) {
        (IdAtom::Eq(pattern_left, pattern_right), IdAtom::Eq(target_left, target_right)) => {
            let mut matches = Vec::with_capacity(2);
            if let Some(direct) = match_eq_orientation_id(
                (*pattern_left, *pattern_right),
                (*target_left, *target_right),
                &IdSubstitution::new(),
                min_bindable,
                bank,
                deadline,
            ) {
                matches.push(direct);
            }
            if let Some(reversed) = match_eq_orientation_id(
                (*pattern_left, *pattern_right),
                (*target_right, *target_left),
                &IdSubstitution::new(),
                min_bindable,
                bank,
                deadline,
            ) {
                matches.push(reversed);
            }
            matches
        }
        _ => match_atoms_id(
            pattern,
            target,
            &IdSubstitution::new(),
            min_bindable,
            bank,
            deadline,
        )
        .into_iter()
        .collect(),
    }
}

fn match_eq_orientation_id(
    pattern: (TermId, TermId),
    target: (TermId, TermId),
    current_subst: &IdSubstitution,
    min_bindable: u32,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> Option<IdSubstitution> {
    let mut subst = current_subst.clone();
    let left_applied = apply_subst_flat_id(&subst, pattern.0, bank, deadline);
    if !match_single_term_id(
        left_applied,
        target.0,
        &mut subst,
        min_bindable,
        bank,
        deadline,
    ) {
        return None;
    }
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return None;
    }
    let right_applied = apply_subst_flat_id(&subst, pattern.1, bank, deadline);
    match_single_term_id(
        right_applied,
        target.1,
        &mut subst,
        min_bindable,
        bank,
        deadline,
    )
    .then_some(subst)
}

fn match_single_term_id(
    pattern: TermId,
    target: TermId,
    subst: &mut IdSubstitution,
    min_bindable: u32,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> bool {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return false;
    }
    match bank.get(pattern).clone() {
        TermNode::Var(v) => {
            if let Some(bound) = subst.get(v) {
                bound == target
            } else if v < min_bindable {
                pattern == target
            } else {
                let resolved = apply_subst_chain_id(subst, target, bank, deadline);
                if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                    return false;
                }
                if let TermNode::Var(tv) = bank.get(resolved)
                    && *tv == v
                {
                    return true;
                }
                if contains_var_id(resolved, v, bank, deadline) {
                    return false;
                }
                subst.bind(v, resolved);
                true
            }
        }
        TermNode::App(f1, args1) => match bank.get(target).clone() {
            TermNode::App(f2, args2) => {
                if f1 != f2 || args1.len() != args2.len() {
                    return false;
                }
                for (&a1, &a2) in args1.iter().zip(args2.iter()) {
                    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                        return false;
                    }
                    let a1_applied = apply_subst_flat_id(subst, a1, bank, deadline);
                    if !match_single_term_id(a1_applied, a2, subst, min_bindable, bank, deadline) {
                        return false;
                    }
                }
                true
            }
            TermNode::Var(_) => false,
        },
    }
}

fn contains_var_id(
    term: TermId,
    var: mrs_core::term::VarId,
    bank: &TermBank,
    deadline: Option<std::time::Instant>,
) -> bool {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return false;
    }
    match bank.get(term) {
        TermNode::Var(v) => *v == var,
        TermNode::App(_, args) => args
            .iter()
            .any(|&a| contains_var_id(a, var, bank, deadline)),
    }
}

fn apply_subst_flat_id(
    subst: &IdSubstitution,
    term: TermId,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> TermId {
    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
        return term;
    }
    // Applying an empty substitution is the identity, and this is called once per
    // (candidate literal, target literal) pair — the matcher rejects most pairs
    // on their first term comparison, and an empty substitution is the state
    // every one of those rejections is in.
    if subst.is_empty() {
        return term;
    }
    match bank.get(term) {
        TermNode::Var(v) => match subst.get(*v) {
            Some(t) => t,
            None => term,
        },
        TermNode::App(..) => bank.map_app_args(term, |arg, bank| {
            apply_subst_flat_id(subst, arg, bank, deadline)
        }),
    }
}

fn apply_subst_chain_id(
    subst: &IdSubstitution,
    mut term: TermId,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> TermId {
    if subst.is_empty() {
        return term;
    }
    let mut steps = 0;
    loop {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return term;
        }
        if let TermNode::Var(v) = bank.get(term)
            && let Some(next) = subst.get(*v)
        {
            term = next;
            steps += 1;
            debug_assert!(steps < 100_000, "apply_subst_chain cycle");
            continue;
        }
        break;
    }

    bank.map_app_args(term, |arg, bank| {
        apply_subst_chain_id(subst, arg, bank, deadline)
    })
}

/// Returns `true` if `c1` subsumes `c2`.
///
/// `c1` subsumes `c2` if there exists a substitution `σ` such that
/// `σ(c1) ⊆ c2` (as a multiset of literals). This means `c2` is
/// redundant whenever `c1` exists.
///
/// Uses backtracking search over all possible literal mappings.
/// C1's variables are renamed to be disjoint from C2's before matching,
/// preventing variable overlap issues in the matching substitution.
pub fn subsumes(c1: &Clause, c2: &Clause) -> bool {
    // Quick size check: c1 can't subsume c2 if it has more literals
    if c1.len() > c2.len() {
        return false;
    }

    // Empty clause subsumes everything
    if c1.is_empty() {
        return true;
    }

    // Rename c1's variables to be disjoint from c2's.
    // After renaming, c1's vars have VarId >= offset, c2's vars have VarId < offset.
    // Only c1's (renamed) variables may be bound during matching.
    let offset = max_var(c2);
    let c1_renamed = rename_clause(c1, offset);

    let subst = Substitution::new();
    match_literals(&c1_renamed.literals, &c2.literals, &subst, offset)
}

/// Recursively tries to match each literal in `remaining` (from c1)
/// to some literal in `targets` (from c2), building up a consistent substitution.
/// `min_bindable` is the minimum VarId that can be bound (c1's renamed vars).
fn match_literals(
    remaining: &[Literal],
    targets: &[Literal],
    current_subst: &Substitution,
    min_bindable: u32,
) -> bool {
    if remaining.is_empty() {
        return true;
    }

    let lit = &remaining[0];
    let rest = &remaining[1..];

    for target_lit in targets {
        // Polarity must match
        if lit.positive != target_lit.positive {
            continue;
        }

        // Try to match the atoms
        if let Some(extended) =
            match_atoms(&lit.atom, &target_lit.atom, current_subst, min_bindable)
        {
            // Recursively match the rest
            if match_literals(rest, targets, &extended, min_bindable) {
                return true;
            }
        }
    }

    false
}

/// Tries to extend `current_subst` so that it maps `pattern` atom to `target` atom.
/// Returns the extended substitution on success, or None on failure.
/// Only variables with VarId >= `min_bindable` may be bound.
fn match_atoms(
    pattern: &Atom,
    target: &Atom,
    current_subst: &Substitution,
    min_bindable: u32,
) -> Option<Substitution> {
    match (pattern, target) {
        (Atom::Pred(p1, args1), Atom::Pred(p2, args2)) => {
            if p1 != p2 || args1.len() != args2.len() {
                return None;
            }
            // Match each argument pair, extending the substitution
            let mut subst = current_subst.clone();
            for (a1, a2) in args1.iter().zip(args2.iter()) {
                // Apply current substitution to the pattern before matching.
                // Use flat (non-chaining) apply to avoid infinite recursion when
                // pattern and target variables share VarIds, creating transitive
                // cycles like V0→V2→mult(V0,...) in the substitution.
                let a1_applied = apply_subst_flat(&subst, a1);
                if !match_single_term(&a1_applied, a2, &mut subst, min_bindable) {
                    return None;
                }
            }
            Some(subst)
        }
        (Atom::Eq(l1, r1), Atom::Eq(l2, r2)) => {
            // Try both orientations of the equality
            // Try l1→l2, r1→r2
            let mut subst = current_subst.clone();
            let l1_applied = apply_subst_flat(&subst, l1);
            if match_single_term(&l1_applied, l2, &mut subst, min_bindable) {
                let r1_applied = apply_subst_flat(&subst, r1);
                if match_single_term(&r1_applied, r2, &mut subst, min_bindable) {
                    return Some(subst);
                }
            }
            // Try l1→r2, r1→l2
            let mut subst = current_subst.clone();
            let l1_applied = apply_subst_flat(&subst, l1);
            if match_single_term(&l1_applied, r2, &mut subst, min_bindable) {
                let r1_applied = apply_subst_flat(&subst, r1);
                if match_single_term(&r1_applied, l2, &mut subst, min_bindable) {
                    return Some(subst);
                }
            }
            None
        }
        _ => None,
    }
}

/// Tries to match a single (already-substituted) pattern term against a target,
/// extending the substitution. Returns true on success.
/// Only variables with VarId >= `min_bindable` may be bound; others are treated
/// as constants (they come from C2's variable space).
fn match_single_term(
    pattern: &Term,
    target: &Term,
    subst: &mut Substitution,
    min_bindable: u32,
) -> bool {
    match pattern {
        Term::Var(v) => {
            if let Some(bound) = subst.lookup(*v) {
                // Already bound: check consistency
                bound == target
            } else if *v < min_bindable {
                // This is a C2 variable that leaked into the pattern via substitution.
                // It must match the target exactly (treated as a constant).
                pattern == target
            } else {
                // Resolve the target through the current substitution chain before
                // performing the occurs check.  A direct check on the raw target
                // misses transitive cycles: if subst = {4 → f(Var(5))} and we try
                // to bind 5 → Var(4), the raw check sees Var(4).contains(5) = false
                // and allows the binding, creating the cycle {4→f(5), 5→4}.
                // Resolving Var(4) via the chain gives f(Var(5)), whose occurs
                // check correctly rejects the binding.
                let resolved = apply_subst_chain(subst, target);

                // Trivial: binding v to itself is a no-op.
                if let Term::Var(tv) = &resolved
                    && *tv == *v
                {
                    return true;
                }
                // Transitive occurs check on the fully-resolved target.
                if resolved.contains_var(*v) {
                    return false;
                }
                subst.bind(*v, resolved);
                true
            }
        }
        Term::App(f1, args1) => match target {
            Term::App(f2, args2) => {
                if f1 != f2 || args1.len() != args2.len() {
                    return false;
                }
                for (a1, a2) in args1.iter().zip(args2.iter()) {
                    let a1_applied = apply_subst_flat(subst, a1);
                    if !match_single_term(&a1_applied, a2, subst, min_bindable) {
                        return false;
                    }
                }
                true
            }
            Term::Var(_) => false,
        },
    }
}

/// Applies a substitution without following variable chains.
///
/// In subsumption matching, pattern variables can be bound to target variables
/// that coincidentally share VarIds with other pattern variables. The standard
/// `Substitution::apply_term` follows chains transitively (V0→V2→mult(V0,...)),
/// which can infinite-loop on such substitutions.
///
/// This function does single-level lookup only: if V is bound to T, it returns T
/// without recursing into T to resolve further variables. This is correct for
/// subsumption matching because we conceptually only substitute pattern variables.
fn apply_subst_flat(subst: &Substitution, term: &Term) -> Term {
    match term {
        Term::Var(v) => match subst.lookup(*v) {
            Some(t) => t.clone(),
            None => term.clone(),
        },
        Term::App(f, args) => {
            let new_args: Vec<Term> = args.iter().map(|a| apply_subst_flat(subst, a)).collect();
            Term::App(*f, new_args)
        }
    }
}

/// Follows variable chains in `subst` iteratively, with cycle detection.
///
/// Unlike `apply_subst_flat` (single-level) or `Substitution::apply_term`
/// (recursive, can loop on cycles), this function chases the chain of variable
/// bindings until it reaches a non-variable term or an unbound variable, breaking
/// on any cycle.  When the chain ends at an `App` term, one level of flat
/// substitution is applied to its arguments.
///
/// This is used in `match_single_term` before storing a new binding, to ensure
/// the occurs check is performed on the *fully resolved* target rather than a
/// raw (possibly transitive) variable reference.  Without this, a sequence of
/// bindings can create a cycle:
///   bind 4 → App(f,[Var(5)])          -- direct occurs check passes (5 ∉ App)
///   bind 5 → Var(4)                   -- direct occurs check: Var(4).contains(5)=false ← BUG
///   apply_subst_chain resolves Var(4) → App(f,[Var(5)]), contains(5)=true → rejected ✓
fn apply_subst_chain(subst: &Substitution, term: &Term) -> Term {
    use crate::HashSet;

    let mut current = term.clone();
    let mut seen: HashSet<u32> = HashSet::default();
    loop {
        match current {
            Term::Var(v) => {
                if !seen.insert(v) {
                    // Cycle in variable chain — stop here.
                    return Term::Var(v);
                }
                match subst.lookup(v) {
                    None => return Term::Var(v),
                    Some(t) => current = t.clone(),
                }
            }
            // Non-variable term: apply one level of flat substitution to args.
            _ => return apply_subst_flat(subst, &current),
        }
    }
}

/// Condenses a clause by removing redundant literals.
///
/// A clause C condenses to C' if C' is a factor of C and C' subsumes C.
/// This means some literals in C are "subsumed" by other literals in the
/// same clause under a consistent substitution. Condensation reduces clause
/// size without losing logical content.
///
/// Returns `Some(condensed_clause)` if condensation was possible, `None` otherwise.
pub fn condense(clause: &Clause, id_gen: &mut ClauseIdGen) -> Option<Clause> {
    // Try to find a matching σ that maps literal i to literal j (i ≠ j)
    for i in 0..clause.literals.len() {
        for j in 0..clause.literals.len() {
            if i == j {
                continue;
            }

            let lit_i = &clause.literals[i];
            let lit_j = &clause.literals[j];

            // Same polarity required
            if lit_i.positive != lit_j.positive {
                continue;
            }

            // Try to match lit_i's atom (pattern) to lit_j's atom (target)
            // min_bindable=0: within the same clause, all variables are bindable
            let subst = Substitution::new();
            if let Some(sigma) = match_atoms(&lit_i.atom, &lit_j.atom, &subst, 0) {
                // Apply σ to all literals, remove literal i (it maps to literal j)
                let mut new_lits: Vec<Literal> = Vec::new();
                for (k, lit) in clause.literals.iter().enumerate() {
                    if k == i {
                        continue;
                    }
                    new_lits.push(sigma.apply_literal(lit));
                }

                // Deduplicate (σ might collapse other pairs too)
                let mut new_clause = Clause::new_avatar(
                    id_gen.next(),
                    new_lits,
                    ClauseSource::Inference {
                        rule: "condensation",
                        parents: vec![clause.id].into(),
                    },
                    clause.avatar.clone(),
                );
                new_clause.witness = Some(ProofWitness::Condensation {
                    parent: clause.proof_id.unwrap_or(ProofNodeId(clause.id.0)),
                    retained_indices: (0..clause.literals.len()).filter(|&k| k != i).collect(),
                });
                new_clause.deduplicate();

                // Verify that the condensed clause actually has fewer literals
                // AND that it subsumes the original. Without the subsumption check,
                // condensation can incorrectly merge independent variables (e.g.,
                // ~h(X0)|g(X0)|~i(X1)|~h(X1) condensed to g(X1)|~i(X1)|~h(X1)
                // ties X0=X1, losing a degree of freedom needed for the proof).
                if new_clause.len() < clause.len() && subsumes(&new_clause, clause) {
                    return Some(new_clause);
                }
            }
        }
    }

    None
}

/// Applies Subsumption Resolution to `target` using `active_clause`.
///
/// If `active_clause` $\sigma \subseteq (target \setminus \{L\}) \cup \{\overline{L}\}$
/// for some literal $L \in target$, we can remove $L$ from `target`.
/// Returns the index of the literal that can be removed, if any.
pub fn subsumption_resolution(active_clause: &Clause, target: &Clause) -> Option<usize> {
    if active_clause.len() > target.len() {
        return None;
    }

    if active_clause.is_empty() {
        return None; // Empty clause subsumes target completely, handled by subsumption.
    }

    let offset = max_var(target);
    let active_renamed = rename_clause(active_clause, offset);

    // Try to remove each literal `i` from target
    for i in 0..target.literals.len() {
        // Construct the modified target: (target \ {L_i}) U {~L_i}
        let mut modified_target = Vec::with_capacity(target.len());
        for (j, lit) in target.literals.iter().enumerate() {
            if i == j {
                // Add the complement of L_i
                modified_target.push(Literal {
                    positive: !lit.positive,
                    atom: lit.atom.clone(),
                });
            } else {
                modified_target.push(lit.clone());
            }
        }

        let subst = Substitution::new();
        if match_literals(&active_renamed.literals, &modified_target, &subst, offset) {
            return Some(i);
        }
    }

    None
}

pub fn condense_id(
    clause: &IdClause,
    bank: &mut TermBank,
    id_gen: &mut ClauseIdGen,
) -> Option<IdClause> {
    condense_id_until(clause, bank, id_gen, None)
}

/// Condensation with an optional deadline.
///
/// Returns as soon as the instant passes, with `None` meaning "no
/// condensation found within budget" rather than "no condensation exists".
/// Callers must treat a return after the deadline as "search over budget":
/// the unbounded variant [`condense_id`] passes `None`.
pub fn condense_id_until(
    clause: &IdClause,
    bank: &mut TermBank,
    id_gen: &mut ClauseIdGen,
    deadline: Option<std::time::Instant>,
) -> Option<IdClause> {
    // Condensation is O(N³) in clause width (N² literal pairs × matching cost).
    // For clauses wider than 50 literals the cost exceeds any benefit; skip it.
    if clause.literals.len() > 50 {
        return None;
    }
    for i in 0..clause.literals.len() {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return None;
        }
        for j in 0..clause.literals.len() {
            if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                return None;
            }
            if i == j {
                continue;
            }

            let lit_i = &clause.literals[i];
            let lit_j = &clause.literals[j];

            if lit_i.positive != lit_j.positive {
                continue;
            }

            let subst = IdSubstitution::new();
            if let Some(sigma) = match_atoms_id(&lit_i.atom, &lit_j.atom, &subst, 0, bank, deadline)
            {
                let mut new_lits = Vec::new();
                for (k, lit) in clause.literals.iter().enumerate() {
                    if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
                        return None;
                    }
                    if k != i {
                        new_lits.push(sigma.apply_literal(lit, bank));
                    }
                }

                let mut condensed = IdClause::new_avatar(
                    id_gen.next(),
                    new_lits,
                    ClauseSource::Inference {
                        rule: "condensation",
                        parents: vec![clause.id].into(),
                    },
                    clause.avatar.clone(),
                );
                condensed.witness = Some(ProofWitness::Condensation {
                    parent: clause.proof_id.unwrap_or(ProofNodeId(clause.id.0)),
                    retained_indices: (0..clause.literals.len()).filter(|&k| k != i).collect(),
                });

                if subsumes_id_until(&condensed, clause, bank, deadline) {
                    return Some(condensed);
                }
            }
        }
    }
    None
}

pub fn subsumption_resolution_id(
    active_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
) -> Option<usize> {
    subsumption_resolution_id_until(active_clause, target, bank, None)
}

/// Subsumption resolution with an optional deadline.
///
/// Returns as soon as the instant passes, with `None` meaning "no removable
/// literal found within budget" rather than "no removable literal exists".
/// Callers must treat a return after the deadline as "search over budget":
/// the unbounded variant [`subsumption_resolution_id`] passes `None`.
pub fn subsumption_resolution_id_until(
    active_clause: &IdClause,
    target: &IdClause,
    bank: &mut TermBank,
    deadline: Option<std::time::Instant>,
) -> Option<usize> {
    if active_clause.literals.len() > target.literals.len() {
        return None;
    }

    if active_clause.literals.is_empty() {
        return None;
    }

    let offset = max_var_id(target, bank);
    // See `subsumes_id`: renaming a ground active clause is the identity, and
    // `rename_clause_id` interns every subterm it walks.
    let ground_active = is_ground_id(active_clause, bank);
    let renamed;
    let active_literals: &[IdLiteral] = if ground_active {
        &active_clause.literals
    } else {
        renamed = pattern_clause(active_clause, offset, bank);
        &renamed.literals
    };

    // Direct, allocation-free evaluation: literal `i` is virtually flipped in
    // place via `target_flipped_idx`, eliminating a clone of the entire target
    // literal vector per candidate and preventing any polarity leak between indices.
    for i in 0..target.literals.len() {
        if deadline.is_some_and(|limit| std::time::Instant::now() >= limit) {
            return None;
        }

        let subst = IdSubstitution::new();
        let mut steps = 0usize;
        let matched = match_literals_id(
            active_literals,
            &target.literals,
            Some(i),
            &subst,
            offset,
            bank,
            &mut steps,
            deadline,
        );
        if matched {
            return Some(i);
        }
    }

    None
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
    fn subsumes_identical() {
        // p(a) subsumes p(a)
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "c2",
        );

        assert!(subsumes(&c1, &c2));
    }

    #[test]
    fn subsumes_more_general() {
        // p(X) subsumes p(a)
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::var(0)]))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "c2",
        );

        assert!(subsumes(&c1, &c2));
        // Not the other way: p(a) does not subsume p(X)
        assert!(!subsumes(&c2, &c1));
    }

    #[test]
    fn subsumes_subset() {
        // {p(X)} subsumes {p(a), q(b)}
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::var(0)]))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(b)])),
            ],
            "c2",
        );

        assert!(subsumes(&c1, &c2));
        assert!(!subsumes(&c2, &c1));
    }

    #[test]
    fn subsumes_different_predicates() {
        // p(a) does NOT subsume q(a)
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
            "c2",
        );

        assert!(!subsumes(&c1, &c2));
    }

    #[test]
    fn subsumes_polarity_matters() {
        // p(X) does NOT subsume ¬p(a)
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::var(0)]))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
            "c2",
        );

        assert!(!subsumes(&c1, &c2));
    }

    #[test]
    fn subsumes_empty_clause() {
        // Empty clause subsumes everything
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();

        let empty = input_clause(&mut id_gen, vec![], "empty");
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "c2",
        );

        assert!(subsumes(&empty, &c2));
    }

    #[test]
    fn subsumes_equality() {
        // X = Y subsumes a = b
        let mut syms = SymbolTable::new();
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(Term::var(0), Term::var(1)))],
            "c1",
        );
        let c2 = input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(b)))],
            "c2",
        );

        assert!(subsumes(&c1, &c2));
    }

    #[test]
    fn subsumes_consistent_binding() {
        // {p(X), q(X)} subsumes {p(a), q(a)} but not {p(a), q(b)}
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();

        let c1 = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::var(0)])),
                Literal::pos(Atom::pred(q, vec![Term::var(0)])),
            ],
            "c1",
        );
        let c2_ok = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
            ],
            "c2_ok",
        );
        let c2_bad = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(b)])),
            ],
            "c2_bad",
        );

        assert!(subsumes(&c1, &c2_ok));
        assert!(!subsumes(&c1, &c2_bad));
    }

    #[test]
    fn condense_redundant_literal() {
        // {p(X), q(X), p(Y)} can be condensed to {q(Y), p(Y)} by X→Y
        // because {q(Y), p(Y)} subsumes {p(X), q(X), p(Y)} (via Z→X).
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let mut id_gen = ClauseIdGen::new();

        let c = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::var(0)])),
                Literal::pos(Atom::pred(q, vec![Term::var(0)])),
                Literal::pos(Atom::pred(p, vec![Term::var(1)])),
            ],
            "c",
        );

        let result = condense(&c, &mut id_gen);
        assert!(result.is_some());
        let condensed = result.unwrap();
        assert_eq!(condensed.len(), 2); // p(Y) and q(Y)
    }

    #[test]
    fn condense_already_condensed() {
        // {p(a), q(b)} — no condensation possible
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut id_gen = ClauseIdGen::new();

        let c = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(b)])),
            ],
            "c",
        );

        assert!(condense(&c, &mut id_gen).is_none());
    }

    #[test]
    fn condense_duplicate_literals() {
        // {p(X), p(Y)} can be condensed to {p(X)} by X→Y (or Y→X)
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let mut id_gen = ClauseIdGen::new();

        let c = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::var(0)])),
                Literal::pos(Atom::pred(p, vec![Term::var(1)])),
            ],
            "c",
        );

        let result = condense(&c, &mut id_gen);
        assert!(result.is_some());
        assert_eq!(result.unwrap().len(), 1);
    }

    #[test]
    fn condense_independent_variables_rejected() {
        // ~h(X0) | g(X0) | ~i(X1) | ~h(X1) should NOT be condensed
        // because merging X0=X1 loses independence of the two variables.
        // The condensed g(X1)|~i(X1)|~h(X1) does NOT subsume the original.
        let mut syms = SymbolTable::new();
        let h = syms.intern("h");
        let g = syms.intern("g");
        let i = syms.intern("i");
        let mut id_gen = ClauseIdGen::new();

        let c = input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(h, vec![Term::var(0)])),
                Literal::pos(Atom::pred(g, vec![Term::var(0)])),
                Literal::neg(Atom::pred(i, vec![Term::var(1)])),
                Literal::neg(Atom::pred(h, vec![Term::var(1)])),
            ],
            "c",
        );

        // This should return None because the "condensed" clause
        // doesn't subsume the original (variables get merged)
        assert!(condense(&c, &mut id_gen).is_none());
    }
}

#[cfg(test)]
mod tests2 {
    use super::*;
    use mrs_core::clause::{ClauseIdGen, ClauseSource};
    use mrs_core::{Atom, Literal, SymbolTable, Term};

    fn id_clause(id_gen: &mut ClauseIdGen, lits: Vec<IdLiteral>, name: &str) -> IdClause {
        IdClause::new(
            id_gen.next(),
            lits,
            ClauseSource::Input {
                name: name.into(),
                role: "axiom".into(),
            },
        )
    }

    fn input_clause(
        id_gen: &mut ClauseIdGen,
        lits: Vec<Literal>,
        name: &str,
    ) -> mrs_core::clause::Clause {
        mrs_core::clause::Clause::new(
            id_gen.next(),
            lits,
            ClauseSource::Input {
                name: name.into(),
                role: "axiom".into(),
            },
        )
    }

    #[test]
    fn subsumption_resolution_basic() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let r = syms.intern("r");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let c = syms.intern("c");
        let mut id_gen = ClauseIdGen::new();

        let active = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::pos(Atom::pred(q, vec![Term::constant(b)])),
            ],
            "active",
        );

        let target = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                Literal::neg(Atom::pred(q, vec![Term::constant(b)])),
                Literal::pos(Atom::pred(r, vec![Term::constant(c)])),
            ],
            "target",
        );

        let removed_idx = subsumption_resolution(&active, &target);
        assert_eq!(removed_idx, Some(1));
    }

    /// The reported index must be the position whose flip actually made the
    /// active clause embed.
    ///
    /// The polarity flip is applied in place across positions, so a version that
    /// forgets to undo it presents position `i` with a target whose literals
    /// `0..i` are all reversed. The fixture below is shaped so that this changes
    /// the answer: the active clause embeds the *unflipped* literal 0, position 0
    /// is tried first and correctly fails, and position 1 is the true answer. With
    /// a stale flip, position 1 is offered a reversed literal 0 and fails too, and
    /// so does position 2, so the function returns `None` where it must return
    /// `Some(1)`.
    ///
    /// Such a step is still a consequence of its parents, so a replay of the
    /// prover's own reasoning accepts it, and `mrs-proover --strict` rejects every
    /// one with "conclusion is not the target with a justified literal removed" —
    /// which is how the bug was found, and why the check is on the index rather
    /// than on the proof.
    #[test]
    fn subsumption_resolution_id_reports_the_position_whose_flip_matched() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let r = syms.intern("r");
        let mut id_gen = ClauseIdGen::new();
        let mut bank = TermBank::new();
        let pos = |sym: mrs_core::SymbolId, bank: &mut TermBank, v: u32| IdLiteral {
            positive: true,
            atom: IdAtom::Pred(sym, smallvec::SmallVec::from_vec(vec![bank.intern_var(v)])),
        };

        let active = id_clause(&mut id_gen, vec![pos(p, &mut bank, 0)], "active");
        let target = id_clause(
            &mut id_gen,
            vec![
                pos(p, &mut bank, 0),
                pos(q, &mut bank, 1),
                pos(r, &mut bank, 2),
            ],
            "target",
        );

        assert_eq!(
            subsumption_resolution_id(&active, &target, &mut bank),
            Some(1),
            "literal 0 embeds only once literal 1 is reversed"
        );
    }

    #[test]
    fn subsumption_resolution_until_expired_deadline_returns_none() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let mut id_gen = ClauseIdGen::new();
        let mut bank = TermBank::new();
        let pos = |sym: mrs_core::SymbolId, bank: &mut TermBank, v: u32| IdLiteral {
            positive: true,
            atom: IdAtom::Pred(sym, smallvec::SmallVec::from_vec(vec![bank.intern_var(v)])),
        };

        let active = id_clause(&mut id_gen, vec![pos(p, &mut bank, 0)], "active");
        let target = id_clause(
            &mut id_gen,
            vec![pos(p, &mut bank, 0), pos(q, &mut bank, 1)],
            "target",
        );

        assert_eq!(
            subsumption_resolution_id(&active, &target, &mut bank),
            Some(1)
        );
        let past = std::time::Instant::now() - std::time::Duration::from_secs(1);
        assert_eq!(
            subsumption_resolution_id_until(&active, &target, &mut bank, Some(past)),
            None
        );
        assert_eq!(
            subsumption_resolution_id_until(&active, &target, &mut bank, None),
            Some(1)
        );
    }

    #[test]
    fn condense_until_expired_deadline_returns_none() {
        // {p(a), p(a)} condenses to {p(a)}, unless the deadline passed.
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let a = syms.intern("a");
        let mut id_gen = ClauseIdGen::new();
        let mut bank = TermBank::new();
        let lit = IdLiteral {
            positive: true,
            atom: IdAtom::Pred(
                p,
                smallvec::SmallVec::from_vec(vec![bank.intern_app(a, smallvec::SmallVec::new())]),
            ),
        };

        let clause = id_clause(&mut id_gen, vec![lit.clone(), lit], "dup");

        assert!(condense_id(&clause, &mut bank, &mut id_gen).is_some());
        let past = std::time::Instant::now() - std::time::Duration::from_secs(1);
        assert!(condense_id_until(&clause, &mut bank, &mut id_gen, Some(past)).is_none());
        assert!(condense_id_until(&clause, &mut bank, &mut id_gen, None).is_some());
    }

    #[test]
    fn subsumes_until_expired_deadline_returns_false() {
        let mut syms = SymbolTable::new();
        let p = syms.intern("p");
        let q = syms.intern("q");
        let mut id_gen = ClauseIdGen::new();
        let mut bank = TermBank::new();
        let pos = |sym: mrs_core::SymbolId, bank: &mut TermBank, v: u32| IdLiteral {
            positive: true,
            atom: IdAtom::Pred(sym, smallvec::SmallVec::from_vec(vec![bank.intern_var(v)])),
        };
        let general = id_clause(
            &mut id_gen,
            vec![pos(p, &mut bank, 0), pos(q, &mut bank, 1)],
            "general",
        );
        let specific = id_clause(
            &mut id_gen,
            vec![pos(p, &mut bank, 2), pos(q, &mut bank, 3)],
            "specific",
        );

        assert!(subsumes_id(&general, &specific, &mut bank));
        let past = std::time::Instant::now() - std::time::Duration::from_secs(1);
        assert!(!subsumes_id_until(
            &general,
            &specific,
            &mut bank,
            Some(past)
        ));
        assert!(subsumes_id_until(&general, &specific, &mut bank, None));
    }

    #[test]
    fn renamed_pattern_cache_preserves_subsumption_and_clear_semantics() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let mut ids = ClauseIdGen::new();
        let mut bank = TermBank::new();
        let positive = |predicate, variable, bank: &mut TermBank| IdLiteral {
            positive: true,
            atom: IdAtom::Pred(
                predicate,
                smallvec::SmallVec::from_vec(vec![bank.intern_var(variable)]),
            ),
        };
        let general = id_clause(
            &mut ids,
            vec![positive(p, 0, &mut bank), positive(q, 1, &mut bank)],
            "general",
        );
        let specific = id_clause(
            &mut ids,
            vec![positive(p, 2, &mut bank), positive(q, 3, &mut bank)],
            "specific",
        );

        assert!(subsumes_id(&general, &specific, &mut bank));
        assert_eq!(bank.pattern_renames.len(), 1);
        assert!(subsumes_id(&general, &specific, &mut bank));
        assert_eq!(bank.pattern_renames.len(), 1);

        bank.clear_pattern_renames();
        assert!(bank.pattern_renames.is_empty());
        assert!(subsumes_id(&general, &specific, &mut bank));
        assert_eq!(bank.pattern_renames.len(), 1);
    }
}
