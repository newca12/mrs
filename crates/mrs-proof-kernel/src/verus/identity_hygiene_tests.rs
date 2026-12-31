//! Focused branch-only identity/hygiene regressions for the host Verus bridge.
//!
//! These tests pin fail-closed and identity-preserving behaviour of the trusted
//! host-side witness discovery around variable freshening, target rigidity,
//! equality-symmetry separation, duplicate-literal condensation, AVATAR marker
//! erasure, and substitution-depth limits. They do not invoke the compiled
//! Verus checker and do not change production verification behaviour.

use super::*;

fn var(id: VarId) -> Term {
    Term::Var(id)
}

fn app(symbol: mrs_core::symbol::SymbolId, args: Vec<Term>) -> Term {
    Term::App(symbol, args)
}

fn pred_lit(positive: bool, symbol: mrs_core::symbol::SymbolId, args: Vec<Term>) -> Literal {
    Literal {
        positive,
        atom: Atom::Pred(symbol, args),
    }
}

fn eq_lit(positive: bool, left: Term, right: Term) -> Literal {
    Literal {
        positive,
        atom: Atom::Eq(left, right),
    }
}

fn positive_predicate(symbol: mrs_core::symbol::SymbolId, variable: VarId) -> Literal {
    pred_lit(true, symbol, vec![var(variable)])
}

#[test]
fn freshen_moves_colliding_parent_variable_ids_above_both_clauses() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let left = vec![positive_predicate(p, 0)];
    let right = vec![pred_lit(false, p, vec![var(0)]), positive_predicate(q, 1)];

    let mut next = max_var_clause(&left)
        .max(max_var_clause(&right))
        .checked_add(1)
        .unwrap();
    let (fresh_left, left_map) = freshen(&left, &mut next).unwrap();
    let (fresh_right, right_map) = freshen(&right, &mut next).unwrap();

    let left_vars: BTreeSet<VarId> = fresh_left
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    let right_vars: BTreeSet<VarId> = fresh_right
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    assert!(left_vars.is_disjoint(&right_vars));
    let left_target_ids: BTreeSet<VarId> = left_map
        .iter()
        .filter_map(|(_, target)| match target {
            Term::Var(id) => Some(*id),
            Term::App(_, _) => None,
        })
        .collect();
    let right_target_ids: BTreeSet<VarId> = right_map
        .iter()
        .filter_map(|(_, target)| match target {
            Term::Var(id) => Some(*id),
            Term::App(_, _) => None,
        })
        .collect();
    assert!(left_target_ids.is_disjoint(&right_target_ids));
    assert!(
        left_target_ids
            .iter()
            .all(|id| *id > max_var_clause(&right))
    );
    assert!(
        right_target_ids
            .iter()
            .all(|id| *id > max_var_clause(&left))
    );
    assert!(
        left_target_ids
            .iter()
            .chain(&right_target_ids)
            .all(|id| *id > max_var_clause(&left).max(max_var_clause(&right)))
    );

    // Treating an emerging target variable as a bindable pattern variable
    // would identify distinct parent variables; the parent fresh map must
    // avoid that collision.
    assert_eq!(left_vars.len(), 1);
    assert_eq!(right_vars.len(), 2);

    // Overflow is fail-closed, never a wrap to a colliding low ID.
    let mut overflow_next = VarId::MAX;
    let err = freshen(&left, &mut overflow_next).unwrap_err();
    assert!(err.contains("variable-id overflow"), "{err}");
}

#[test]
fn resolution_certificate_freshens_colliding_parent_ids() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let f = symbols.intern("f");
    // Both parents reuse VarId 0. Without parent freshening, unifying the
    // pivots would attempt the occurs-invalid binding X0 -> f(X0).
    let left = vec![pred_lit(true, p, vec![var(0)])];
    let right = vec![pred_lit(false, p, vec![app(f, vec![var(0)])])];
    let cert = resolution_certificate(&left, &right, &[], VerificationLimits::default())
        .expect("freshened parent variables unify");
    assert!(cert.conclusion.is_empty());
    assert_eq!(cert.left_map.len(), 1);
    assert_eq!(cert.right_map.len(), 1);
    assert_ne!(
        cert.left_map[0].1, cert.right_map[0].1,
        "same numeric source ID in two parents must receive distinct fresh IDs"
    );
}

#[test]
fn subsumption_matching_treats_target_variables_as_rigid() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let f = symbols.intern("f");
    let a = symbols.intern("a");
    let constant_a = app(a, vec![]);
    let limits = VerificationLimits::default();

    // Pattern `~p(f(X)) | q(X)` cannot remove `p(X0)` from the rigid target
    // `p(X0) | q(a)` by binding target variable X0 to `f(X)`. The opposite
    // parent orientation has no two-literal consequence matching `q(a)`.
    let target = vec![
        pred_lit(true, p, vec![var(0)]),
        pred_lit(true, q, vec![constant_a.clone()]),
    ];
    let active = vec![
        pred_lit(false, p, vec![app(f, vec![var(2)])]),
        pred_lit(true, q, vec![var(1)]),
    ];
    let err = subsumption_resolution_certificate(
        &target,
        &active,
        std::slice::from_ref(&target[1]),
        limits,
        false,
    )
    .expect_err("target variable must not be instantiated by active pattern");
    assert!(err.contains("no supported subsumption resolution"), "{err}");

    // The valid direction binds only the fresh active variable.
    let valid_target = vec![pred_lit(true, p, vec![app(f, vec![var(1)])])];
    let valid_active = vec![pred_lit(false, p, vec![var(2)])];
    let (cert, flipped, symmetry_steps) =
        subsumption_resolution_certificate(&valid_target, &valid_active, &[], limits, false)
            .expect("active variable may match rigid target term");
    assert!(!flipped);
    assert!(symmetry_steps.is_empty());
    assert!(cert.conclusion.is_empty());
    assert!(
        cert.unifier.iter().any(|(variable, term)| *variable != 0
            && *variable != 1
            && term == &app(f, vec![var(1)]))
    );
}

#[test]
fn subsumption_equality_symmetry_is_emitted_as_an_explicit_orientation() {
    let mut symbols = SymbolTable::new();
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let constant_a = app(a, vec![]);
    let constant_b = app(b, vec![]);
    let target = vec![
        pred_lit(true, q, vec![constant_a.clone()]),
        eq_lit(true, constant_a.clone(), constant_b.clone()),
    ];
    let active = vec![
        pred_lit(false, q, vec![constant_a.clone()]),
        eq_lit(true, constant_b, constant_a),
    ];
    // The active equality matches the target equality only after commuting
    // its sides; the returned symmetry snapshot records that explicit step.
    let (cert, flipped, symmetry_steps) = subsumption_resolution_certificate(
        &target,
        &active,
        &target[1..],
        VerificationLimits::default(),
        true,
    )
    .expect("symmetry match is supported when recorded explicitly");
    assert!(!flipped);
    assert_eq!(symmetry_steps.len(), 1);
    assert_eq!(symmetry_steps[0][1], cert.active[1]);
    assert!(matches!(
        cert.active[1].atom,
        Atom::Eq(ref left, ref right) if left != right
    ));
    assert_eq!(cert.active[1], target[1]);
}

#[test]
fn literal_permutation_witness_is_bijective_and_duplicate_aware() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let original = vec![
        positive_predicate(p, 1),
        positive_predicate(q, 2),
        positive_predicate(p, 1),
    ];
    let reordered = vec![
        positive_predicate(p, 1),
        positive_predicate(p, 1),
        positive_predicate(q, 2),
    ];
    let mut fuel = 1_000;
    let (order, inverse) = literal_permutation_witness_with_fuel(&original, &reordered, &mut fuel)
        .unwrap()
        .expect("duplicate literals support occurrence bijection");
    assert_eq!(order, vec![0, 2, 1]);
    assert_eq!(inverse, vec![0, 2, 1]);
    for (original_index, reordered_index) in inverse.iter().enumerate() {
        assert_eq!(order[*reordered_index], original_index);
        assert_eq!(original[original_index], reordered[*reordered_index]);
    }

    // Multiplicity matters: two p's cannot be paired with one p and one q.
    let missing_occurrence = vec![positive_predicate(p, 1), positive_predicate(q, 2)];
    let mut fuel = 1_000;
    assert!(
        literal_permutation_witness_with_fuel(&original, &missing_occurrence, &mut fuel)
            .unwrap()
            .is_none()
    );

    // The wire width is fail-closed (64 literal occurrences maximum).
    let too_wide = vec![positive_predicate(p, 1); 65];
    let mut fuel = 1_000;
    let err = literal_permutation_witness_with_fuel(&too_wide, &too_wide, &mut fuel).unwrap_err();
    assert!(err.contains("wire width"), "{err}");
}

#[test]
fn alpha_permutation_keeps_equality_orientation_and_duplicate_multiplicity() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let f = symbols.intern("f");
    let a = symbols.intern("a");
    let constant_a = app(a, vec![]);
    let f_var = app(f, vec![var(1)]);

    let forward = vec![eq_lit(true, f_var.clone(), constant_a.clone())];
    let reversed = vec![eq_lit(true, constant_a.clone(), f_var.clone())];
    let mut fuel = 10_000;
    assert!(
        alpha_permutation_witness_with_fuel(&forward, &reversed, &mut fuel)
            .unwrap()
            .is_none(),
        "constant-variable equality reversal is not an alpha renaming"
    );
    let limits = VerificationLimits::default();
    let flipped = equality_symmetry_alpha_transport(&forward, &reversed, limits)
        .unwrap()
        .expect("host emits a separate checked symmetry transport");
    assert_eq!(flipped, reversed);
    assert_ne!(flipped, forward);

    // Duplicate literal occurrences must be matched by distinct occurrences,
    // and repeated variables remain identified.
    let repeated = vec![positive_predicate(p, 1), positive_predicate(p, 1)];
    let renamed_repeated = vec![positive_predicate(p, 3), positive_predicate(p, 3)];
    let mut fuel = 10_000;
    assert!(
        alpha_permutation_witness_with_fuel(&repeated, &renamed_repeated, &mut fuel)
            .unwrap()
            .is_some()
    );
    let split_variables = vec![positive_predicate(p, 3), positive_predicate(p, 4)];
    let mut fuel = 10_000;
    assert!(
        alpha_permutation_witness_with_fuel(&repeated, &split_variables, &mut fuel)
            .unwrap()
            .is_none(),
        "alpha renaming is bijective on variables"
    );
}

#[test]
fn condensation_and_weakening_reject_forged_conclusions() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let constant_a = app(a, vec![]);
    let limits = VerificationLimits::default();

    let parent = vec![positive_predicate(p, 0), positive_predicate(p, 1)];
    let goal = vec![pred_lit(true, p, vec![constant_a.clone()])];
    let cert = condensation_certificate(&parent, &goal, limits)
        .expect("duplicate literals can condense under substitution");
    assert_eq!(cert.conclusion, goal);
    assert_eq!(cert.inclusions, vec![0, 0]);
    assert!(!cert.substitution.is_empty());

    let forged = vec![pred_lit(true, q, vec![constant_a.clone()])];
    assert!(condensation_certificate(&parent, &forged, limits).is_err());

    let weakening_parent = vec![positive_predicate(p, 0)];
    let weakening_goal = vec![positive_predicate(p, 0), positive_predicate(q, 1)];
    let weakening = weakening_certificate(&weakening_parent, &weakening_goal).unwrap();
    assert_eq!(weakening.inclusions, vec![0]);
    let forged_weakening = vec![positive_predicate(p, 1), positive_predicate(q, 0)];
    assert!(weakening_certificate(&weakening_parent, &forged_weakening).is_err());
}

#[test]
fn subsumption_pivot_weakening_preserves_cited_parent_consequences() {
    let mut symbols = SymbolTable::new();
    let d = symbols.intern("d");
    let q = symbols.intern("q");
    let r = symbols.intern("r");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let constant_a = app(a, vec![]);
    let constant_b = app(b, vec![]);
    let limits = VerificationLimits::default();

    let target = vec![
        pred_lit(false, d, vec![]),
        pred_lit(true, q, vec![constant_a.clone()]),
        pred_lit(true, r, vec![constant_a.clone()]),
    ];
    let active = vec![
        pred_lit(true, r, vec![var(0)]),
        pred_lit(true, q, vec![var(0)]),
    ];
    let goal = vec![
        pred_lit(true, q, vec![constant_a.clone()]),
        pred_lit(true, r, vec![constant_a.clone()]),
    ];
    assert!(
        subsumption_resolution_certificate(&target, &active, &goal, limits, false).is_err(),
        "direct subsumption lacks the complemented active pivot"
    );
    let (_, flipped, symmetry_steps, weakening) =
        subsumption_resolution_with_pivot_weakening_certificate(
            &target, &active, &goal, limits, false,
        )
        .unwrap()
        .expect("checked weakening materializes the complemented pivot");
    assert!(!flipped);
    assert!(symmetry_steps.is_empty());
    assert_eq!(weakening.parent, active);
    assert!(weakening.conclusion.starts_with(&active[..]));
    assert_eq!(weakening.conclusion.len(), active.len() + 1);

    let forged_goal = vec![
        pred_lit(true, q, vec![constant_a]),
        pred_lit(true, r, vec![constant_b]),
    ];
    assert!(
        subsumption_resolution_with_pivot_weakening_certificate(
            &target,
            &active,
            &forged_goal,
            limits,
            false
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn avatar_marker_erasure_freshens_replacements_and_rejects_bad_markers() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let marker = symbols.intern("spl0_1");
    let undefined = symbols.intern("spl0_9");
    let mut environment: AvatarMarkerEnvironment = HashMap::new();
    environment.insert(
        marker,
        vec![
            pred_lit(true, p, vec![var(0)]),
            pred_lit(true, q, vec![var(1)]),
        ],
    );

    let clause = vec![
        pred_lit(true, p, vec![var(0)]),
        pred_lit(false, marker, vec![]),
    ];
    let erased = erase_avatar_markers(&clause, &environment, &symbols, true).unwrap();
    let erased_vars: BTreeSet<VarId> = erased
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    assert_eq!(erased.len(), 3);
    assert!(erased.iter().all(|literal| !matches!(
        &literal.atom,
        Atom::Pred(symbol, args) if *symbol == marker && args.is_empty()
    )));
    assert!(
        erased_vars.contains(&0),
        "original clause variable remains visible"
    );
    assert!(
        erased_vars.iter().all(|id| *id <= 1 || *id >= 2),
        "replacement variables are fresh above the clause and replacement IDs"
    );
    assert_eq!(
        erased_vars.len(),
        3,
        "the colliding replacement variable is freshened"
    );

    // Without replacement freshening the same fixture collides and loses a
    // distinct variable; this pins the reason freshening is enabled.
    let unfreshened = erase_avatar_markers(&clause, &environment, &symbols, false).unwrap();
    let unfreshened_vars: BTreeSet<VarId> = unfreshened
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    assert_eq!(unfreshened_vars.len(), 2);

    let positive_marker = vec![pred_lit(true, marker, vec![])];
    let err = erase_avatar_markers(&positive_marker, &environment, &symbols, true).unwrap_err();
    assert!(err.contains("positive AVATAR marker"), "{err}");

    let undefined_marker = vec![pred_lit(false, undefined, vec![])];
    let err = erase_avatar_markers(&undefined_marker, &environment, &symbols, true).unwrap_err();
    assert!(err.contains("undefined AVATAR marker"), "{err}");

    // Exact syntactic duplicates introduced by replacement erasure are
    // condensed only when a marker was actually referenced.
    let marker_only = vec![pred_lit(false, marker, vec![])];
    let duplicate_replacement = vec![pred_lit(true, p, vec![]), pred_lit(true, p, vec![])];
    let mut duplicate_environment: AvatarMarkerEnvironment = HashMap::new();
    duplicate_environment.insert(marker, duplicate_replacement);
    assert_eq!(
        erase_avatar_markers(&marker_only, &duplicate_environment, &symbols, true)
            .unwrap()
            .len(),
        1
    );
    let no_marker_clause = vec![pred_lit(true, p, vec![]), pred_lit(true, p, vec![])];
    assert_eq!(
        erase_avatar_markers(&no_marker_clause, &duplicate_environment, &symbols, true)
            .unwrap()
            .len(),
        2,
        "condensation is gated on an actual marker reference"
    );
}

#[test]
fn substitution_depth_ceiling_fails_closed_at_64() {
    let mut subst = HashMap::new();
    for variable in 0..64u32 {
        subst.insert(variable, var(variable + 1));
    }
    let mut fuel = 100_000;
    let err = instance(&var(0), &subst, &mut fuel, 0).unwrap_err();
    assert!(err.contains("substitution depth ceiling"), "{err}");

    // One fewer binding stays below the ceiling and yields the terminal
    // unbound variable rather than failing closed.
    let mut shorter = HashMap::new();
    for variable in 0..63u32 {
        shorter.insert(variable, var(variable + 1));
    }
    let mut fuel = 100_000;
    assert_eq!(instance(&var(0), &shorter, &mut fuel, 0).unwrap(), var(63));
}
