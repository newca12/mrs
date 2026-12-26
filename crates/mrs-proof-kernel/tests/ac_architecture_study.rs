//! Diagnostic test suite for Difficult Point #3:
//! Principled AC, Alpha-Renaming, and Literal-Permutation Replay Architecture.

use mrs_proof_kernel::ac_study::{
    PlannedVerifiedStep, canonicalize_tptp_clause, measure_tptp_clause_deduplication,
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

    let plan_whole = plan_witness_guided_superposition(&whole_witness, 10, 20, &[]).unwrap();
    assert_eq!(
        plan_whole,
        vec![PlannedVerifiedStep::Superposition {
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

    let plan_subset = plan_witness_guided_superposition(&subset_witness, 12, 25, &[]).unwrap();
    assert_eq!(
        plan_subset,
        vec![PlannedVerifiedStep::Superposition {
            equation_parent_idx: 12,
            target_parent_idx: 25,
            term_path: vec![1],
        }]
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

    let plan_res = plan_witness_guided_superposition(&res_witness, 5, 8, &[]).unwrap();
    assert_eq!(
        plan_res,
        vec![PlannedVerifiedStep::Resolution {
            left_parent_idx: 5,
            right_parent_idx: 8,
        }]
    );
}
