//! Regression tests and formal controls for Difficult Point #5:
//! Resolving the semantic policy gap behind RejectedIr via backward-cone proof slicing.

use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{ShadowVerdict, VerusConfig, check_tptp_dag, dag_request};

#[test]
fn unreferenced_dead_node_host_request_slices_to_root_cone() {
    let problem = mrs_tptp::parse_tptp(
        "cnf(ax_p, axiom, p). \
         cnf(ax_np, axiom, ~p). \
         cnf(extra, axiom, r).",
    )
    .unwrap();

    let proof_text = "cnf(ax_p, axiom, p, file('input', ax_p)). \
                      cnf(ax_np, axiom, ~p, file('input', ax_np)). \
                      cnf(extra, axiom, r, file('input', extra)). \
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [ax_p, ax_np])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();

    // Control A: Baseline (prune_unreferenced: false).
    // The unreferenced node `extra` survives into the wire request; the
    // verified checker still owns the root-closure rejection decision.
    let limits_baseline = VerificationLimits {
        prune_unreferenced: false,
        ..Default::default()
    };
    let (_, baseline_nodes) = dag_request(&problem, &proof, Some("input"), limits_baseline)
        .expect("baseline request synthesis");
    assert_eq!(
        baseline_nodes, 4,
        "the dead proof leaf remains in baseline IR"
    );

    // Control B: Sliced (prune_unreferenced: true).
    // The host adapter selects only the root cone. This tests request closure;
    // it is not a substitute for the runtime or soundness integration tests.
    let limits_sliced = VerificationLimits {
        prune_unreferenced: true,
        ..Default::default()
    };
    let (_, sliced_nodes) = dag_request(&problem, &proof, Some("input"), limits_sliced)
        .expect("sliced request synthesis");
    assert_eq!(sliced_nodes, 3, "the dead leaf is outside the root cone");
}

#[test]
fn unsound_step_on_refutation_path_is_never_accepted() {
    let cfg = VerusConfig::new(
        std::path::PathBuf::from("/nonexistent"),
        String::new(),
        std::time::Duration::from_secs(1),
    );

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

    let mut limits = VerificationLimits::default();
    limits.prune_unreferenced = true;
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    // Bridge fails closed on the forged resolution step
    match report.verdict {
        ShadowVerdict::Unknown(reason) => {
            assert!(reason.contains("no supported resolution") || reason.contains("resolution"));
        }
        other => panic!("expected unknown/failure for forged step, got {other:?}"),
    }
}
