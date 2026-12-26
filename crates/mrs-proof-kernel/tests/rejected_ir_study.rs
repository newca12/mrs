//! Regression tests and formal controls for Difficult Point #5:
//! Resolving the semantic policy gap behind RejectedIr via backward-cone proof slicing.

use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{ShadowVerdict, VerusConfig, check_tptp_dag};

#[test]
fn unreferenced_dead_node_slices_soundly_to_root_cone() {
    let limits = VerificationLimits::default();
    let cfg = VerusConfig {
        executable: std::path::PathBuf::from("/nonexistent"),
        expected_sha256: String::new(),
        timeout: std::time::Duration::from_secs(1),
    };

    let problem = mrs_tptp::parse_tptp(
        "cnf(ax_p, axiom, p). \
         cnf(ax_np, axiom, ~p). \
         cnf(ax_q, axiom, q).",
    )
    .unwrap();

    // The proof derives $false from ax_p and ax_np, but also contains an unreferenced
    // dead node `dead` derived from `ax_q` that never links to $false.
    let proof_text = "cnf(ax_p, axiom, p, file('input', ax_p)). \
                      cnf(ax_np, axiom, ~p, file('input', ax_np)). \
                      cnf(ax_q, axiom, q, file('input', ax_q)). \
                      cnf(dead, plain, q, inference(copy, [status(thm)], [ax_q])). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [ax_p, ax_np])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();

    // Control A: Baseline (MRS_PRUNE_UNREFERENCED=0).
    // The unreferenced node `dead` is not synthetic, so the legacy bridge retains it.
    // The bridge completes request encoding and attempts to run the checker (which returns
    // non-zero/error for /nonexistent), meaning the dead node survived into the request.
    unsafe {
        std::env::set_var("MRS_PRUNE_UNREFERENCED", "0");
    }
    let report_baseline = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    // Baseline encoded 4 nodes (ax_p, ax_np, dead, bot)
    assert!(report_baseline.checked_nodes >= 4);

    // Control B: Sliced (MRS_PRUNE_UNREFERENCED=1).
    // The backward reachability cone of `bot` ($false) contains only ax_p, ax_np, and bot.
    // The unreferenced node `dead` and its parent `ax_q` are cleanly sliced away.
    unsafe {
        std::env::set_var("MRS_PRUNE_UNREFERENCED", "1");
    }
    let report_sliced = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    // Sliced DAG contains exactly 3 nodes: ax_p, ax_np, bot!
    assert_eq!(report_sliced.checked_nodes, 3);
}

#[test]
fn unsound_step_on_refutation_path_is_never_accepted() {
    let limits = VerificationLimits::default();
    let cfg = VerusConfig {
        executable: std::path::PathBuf::from("/nonexistent"),
        expected_sha256: String::new(),
        timeout: std::time::Duration::from_secs(1),
    };

    let problem = mrs_tptp::parse_tptp(
        "cnf(ax_p, axiom, p). \
         cnf(ax_q, axiom, q).",
    )
    .unwrap();

    // Forged step on the path to $false: resolving p with q to derive $false is unsound!
    let forged_proof_text = "cnf(ax_p, axiom, p, file('input', ax_p)). \
                             cnf(ax_q, axiom, q, file('input', ax_q)). \
                             cnf(bot, plain, $false, inference(resolution, [status(thm)], [ax_p, ax_q])).";
    let proof = mrs_tptp::parse_tptp(forged_proof_text).unwrap();

    unsafe {
        std::env::set_var("MRS_PRUNE_UNREFERENCED", "1");
    }
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    // Bridge fails closed on the forged resolution step
    match report.verdict {
        ShadowVerdict::Unknown(reason) => {
            assert!(reason.contains("no supported resolution") || reason.contains("resolution"));
        }
        other => panic!("expected unknown/failure for forged step, got {other:?}"),
    }
}
