//! Diagnostic test suite for Difficult Point #3:
//! Principled AC, Alpha-Renaming, and Literal-Permutation Replay Architecture.

use mrs_proof_kernel::ac_study::{
    PlannedReplayStep, canonicalize_tptp_clause, measure_tptp_clause_deduplication,
    plan_witness_guided_superposition,
};

#[test]
fn canonical_clause_invariant_under_alpha_renaming() {
    let c1 = canonicalize_tptp_clause("cnf(c1, plain, p(X0, X1) | q(X0)).").unwrap();
    let c2 = canonicalize_tptp_clause("cnf(c2, plain, p(X9, X4) | q(X9)).").unwrap();
    assert_eq!(
        c1, c2,
        "alpha-equivalent clauses must have identical CanonicalClause keys"
    );

    let c3 = canonicalize_tptp_clause("cnf(c3, plain, f(X, Y) = g(Y, X)).").unwrap();
    let c4 = canonicalize_tptp_clause("cnf(c4, plain, f(A, B) = g(B, A)).").unwrap();
    assert_eq!(c3, c4);
}

#[test]
fn canonical_clause_invariant_under_equality_symmetry() {
    let c_left = canonicalize_tptp_clause("cnf(c_left, plain, f(a, b) = g(c, d)).").unwrap();
    let c_right = canonicalize_tptp_clause("cnf(c_right, plain, g(c, d) = f(a, b)).").unwrap();
    assert_eq!(
        c_left, c_right,
        "s = t and t = s must produce identical CanonicalClause keys"
    );

    let c_var_l =
        canonicalize_tptp_clause("cnf(c_var_l, plain, join(X0, X1) = join(X1, X0)).").unwrap();
    let c_var_r =
        canonicalize_tptp_clause("cnf(c_var_r, plain, join(X1, X0) = join(X0, X1)).").unwrap();
    assert_eq!(c_var_l, c_var_r);
}

#[test]
fn canonical_clause_invariant_under_literal_permutation() {
    let perms = mrs_proof_kernel::ac_study::canonicalize_tptp_clauses_shared_symbols(&[
        "cnf(p1, plain, p(a) | q(b) | ~r(c)).",
        "cnf(p2, plain, q(b) | ~r(c) | p(a)).",
        "cnf(p3, plain, ~r(c) | p(a) | q(b)).",
    ])
    .unwrap();
    assert_eq!(perms[0], perms[1]);
    assert_eq!(perms[1], perms[2]);

    // The first appearance of variables used to be recorded before literal
    // sorting. Reordering these non-ground, sharing literals changed that map
    // even though the clause is the same.
    let shared = canonicalize_tptp_clause("cnf(a, plain, p(X, Y) | p(Y, Z) | q(X)).").unwrap();
    let shared_permuted =
        canonicalize_tptp_clause("cnf(b, plain, p(B, C) | q(A) | p(A, B)).").unwrap();
    assert_eq!(
        shared, shared_permuted,
        "shared-variable clauses must be invariant under literal permutation and alpha-renaming"
    );

    // Canonical symbols are names, not SymbolId encounter order from a fresh
    // table; the reverse literal order interns q before p in that parser pass.
    let independent_tables = canonicalize_tptp_clause("cnf(a, plain, p(X) | q(Y)).").unwrap();
    let independent_tables_reordered =
        canonicalize_tptp_clause("cnf(b, plain, q(B) | p(A)).").unwrap();
    assert_eq!(independent_tables, independent_tables_reordered);

    // All three variables have the same occurrence profile in this cycle.
    // Residual symmetric assignments must be enumerated rather than tied to
    // raw variable IDs or to the original literal order.
    let cycle = canonicalize_tptp_clause("cnf(a, plain, p(X, Y) | p(Y, Z) | p(Z, X)).").unwrap();
    let cycle_permuted =
        canonicalize_tptp_clause("cnf(b, plain, p(C, A) | p(B, C) | p(A, B)).").unwrap();
    assert_eq!(cycle, cycle_permuted);

    let symmetric_equality =
        canonicalize_tptp_clause("cnf(a, plain, f(X, Y) = f(Y, X) | q(X, Y)).").unwrap();
    let symmetric_equality_flipped =
        canonicalize_tptp_clause("cnf(b, plain, q(C, A) | f(A, C) = f(C, A)).").unwrap();
    assert_eq!(symmetric_equality, symmetric_equality_flipped);
}

#[test]
fn canonical_clause_symmetry_exhaustion_is_fail_closed() {
    let clause = "cnf(symmetric, plain, p(X0) | p(X1) | p(X2) | p(X3) | p(X4) | p(X5) | p(X6) | p(X7) | p(X8)).";
    let error = canonicalize_tptp_clause(clause).unwrap_err();
    assert!(
        error.contains("work ceiling"),
        "symmetric permutation search must not return a raw-ID-dependent key: {error}"
    );
}

#[test]
fn canonical_clause_distinguishes_distinct_structural_sharing() {
    let c_distinct = canonicalize_tptp_clause("cnf(d, plain, p(X0, X1)).").unwrap();
    let c_shared = canonicalize_tptp_clause("cnf(s, plain, p(X0, X0)).").unwrap();
    assert_ne!(
        c_distinct, c_shared,
        "p(X, Y) and p(X, X) must have different CanonicalClause keys"
    );
}

#[test]
fn canonical_deduplication_prunes_ac_permutation_redundancy() {
    // Generate associative and commutative variants of f(a, f(b, c))
    let raw_variants = [
        "cnf(v1, plain, f(a, f(b, c)) = d).",
        "cnf(v2, plain, f(a, f(c, b)) = d).",
        "cnf(v3, plain, f(f(b, c), a) = d).",
        "cnf(v4, plain, f(f(c, b), a) = d).",
        "cnf(v5, plain, d = f(a, f(b, c))).",
        "cnf(v6, plain, d = f(a, f(c, b))).",
        "cnf(v7, plain, d = f(f(b, c), a)).",
        "cnf(v8, plain, d = f(f(c, b), a)).",
    ];

    let metrics = measure_tptp_clause_deduplication(&raw_variants).unwrap();
    assert_eq!(metrics.raw_states_generated, 8);
    assert_eq!(metrics.exact_structural_unique, 8);
    // Symmetry canonicalization merges the 4 LHS with the 4 RHS
    assert!(metrics.canonical_unique <= 4);
    assert!(metrics.redundancy_reduction_percent() >= 50.0);
}

#[test]
fn witness_guided_superposition_planning_whole_and_subset() {
    let whole_witness = mrs_tptp::proover::AcWitnessInfo {
        kind: "whole",
        eq_lit: 0,
        orientation_left: true,
        target_lit: 0,
        term_path: vec![0, 1],
        consumed: vec![],
        bindings: vec![],
    };

    let plan_whole = plan_witness_guided_superposition(&whole_witness, 10, 20).unwrap();
    assert_eq!(
        plan_whole,
        vec![PlannedReplayStep::Superposition {
            equation_parent_idx: 10,
            target_parent_idx: 20,
            term_path: vec![0, 1],
        }]
    );

    let subset_witness = mrs_tptp::proover::AcWitnessInfo {
        kind: "subset",
        eq_lit: 0,
        orientation_left: true,
        target_lit: 0,
        term_path: vec![1],
        consumed: vec![0, 2],
        bindings: vec![],
    };

    let subset_error = plan_witness_guided_superposition(&subset_witness, 12, 25).unwrap_err();
    assert!(
        subset_error.contains("not compilable") && subset_error.contains("concrete target"),
        "incomplete subset advice must fail closed: {subset_error}"
    );

    let res_witness = mrs_tptp::proover::AcWitnessInfo {
        kind: "resolution",
        eq_lit: 0,
        orientation_left: false,
        target_lit: 0,
        term_path: vec![],
        consumed: vec![],
        bindings: vec![],
    };

    let plan_res = plan_witness_guided_superposition(&res_witness, 5, 8).unwrap();
    assert_eq!(
        plan_res,
        vec![PlannedReplayStep::Resolution {
            left_parent_idx: 5,
            right_parent_idx: 8,
        }]
    );
}
