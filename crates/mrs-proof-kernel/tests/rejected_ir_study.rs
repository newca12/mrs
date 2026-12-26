//! Regression tests and formal controls for Difficult Point #5:
//! Resolving the semantic policy gap behind RejectedIr via backward-cone proof slicing.

use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{ShadowVerdict, VerusConfig, check_tptp_dag};

#[test]
fn unreferenced_dead_node_slices_soundly_to_root_cone() {
    let runtime_path = std::path::PathBuf::from("/tmp/opencode/mrs-verus-runtime");
    if !runtime_path.is_file() {
        return;
    }
    let cfg = VerusConfig {
        executable: runtime_path,
        expected_sha256: "5fef003798ae062135e8a0352ee9b9f0f207d9d5851a68903ae749adeee5ca67"
            .to_string(),
        timeout: std::time::Duration::from_secs(10),
    };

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
    // The unreferenced node `extra` survives into the wire request.
    // The compiled Verus checker rejects the non-closed DAG with RejectedIr.
    let limits_baseline = VerificationLimits {
        prune_unreferenced: false,
        ..Default::default()
    };
    let report_baseline = check_tptp_dag(&problem, &proof, Some("input"), limits_baseline, &cfg);
    assert_eq!(report_baseline.verdict, ShadowVerdict::RejectedIr);

    // Control B: Sliced (prune_unreferenced: true).
    // The unreferenced node `extra` is soundly sliced from the DAG before wire emission.
    // The compiled Verus checker certifies the self-contained refutation with CertifiedDagIr!
    let limits_sliced = VerificationLimits {
        prune_unreferenced: true,
        ..Default::default()
    };
    let report_sliced = check_tptp_dag(&problem, &proof, Some("input"), limits_sliced, &cfg);
    assert_eq!(report_sliced.verdict, ShadowVerdict::CertifiedDagIr);
}

#[test]
fn unsound_step_on_refutation_path_is_never_accepted() {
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
