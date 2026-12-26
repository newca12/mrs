use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{ShadowVerdict, VerusConfig, check_tptp_dag};
use mrs_proover::load::load_with_problem;
use std::path::PathBuf;

fn main() {
    let cases = [
        ("casc-30", "feq", "NUM835+1"),
        ("casc-30", "feq", "ALG102+1"),
        ("casc-30", "feq", "ALG104+1"),
        ("casc-30", "feq", "ALG107+1"),
        ("casc-30", "feq", "ALG127+1"),
        ("casc-30", "feq", "GRP776+1"),
        ("casc-30", "feq", "KLE071+1"),
        ("casc-30", "feq", "LCL894+1"),
        ("casc-30", "feq", "LCL895+1"),
        ("casc-30", "feq", "PUZ078+1"),
        ("casc-30", "ueq", "GRP167-1"),
        ("casc-30", "ueq", "GRP185-2"),
        ("casc-30", "ueq", "LAT168-1"),
        ("casc-30", "ueq", "LAT171-1"),
        ("casc-30", "ueq", "LAT177-1"),
        ("casc-30", "ueq", "MVA011-1"),
        ("casc-j12", "feq", "ALG047+1"),
        ("casc-j12", "feq", "ALG049+1"),
        ("casc-j12", "feq", "ALG050+1"),
        ("casc-j12", "feq", "ALG104+1"),
        ("casc-j12", "feq", "ALG108+1"),
        ("casc-j12", "feq", "ALG128+1"),
        ("casc-j12", "fne", "KRS159+1"),
        ("casc-j12", "ueq", "LAT171-1"),
        ("casc-j12", "ueq", "NUN133-1"),
        ("casc-j12", "ueq", "REL024-2"),
        ("casc-j13", "feq", "NUM835+1"),
        ("casc-j13", "ueq", "LAT022-1"),
        ("casc-j13", "ueq", "LAT142-1"),
        ("casc-j13", "ueq", "LAT171-1"),
        ("casc-j13", "ueq", "NUN133-1"),
        ("casc-j13", "ueq", "REL010-2"),
        ("casc-j13", "ueq", "REL020-2"),
    ];

    let tptp_root = PathBuf::from(
        std::env::var("TPTP").unwrap_or_else(|_| "/mnt/data/EDLA/TPTP-v10.0.0".to_string()),
    );
    let limits = VerificationLimits::default();
    let config = VerusConfig {
        executable: PathBuf::from("/nonexistent"),
        expected_sha256: String::new(),
        timeout: std::time::Duration::from_secs(1),
    };

    for (ed, div, prob) in cases {
        let proof_path = PathBuf::from(format!(
            "/mnt/data/EDLA/campaign-{ed}-20261211/certification/proofs/mrs-starexec/{div}/{prob}.s"
        ));
        if !proof_path.is_file() {
            println!("{ed}\t{div}\t{prob}\tMISSING_FILE");
            continue;
        }
        let job = match load_with_problem(&proof_path, Some(&tptp_root), None) {
            Ok(job) => job,
            Err(e) => {
                println!("{ed}\t{div}\t{prob}\tLOAD_ERROR\t{e}");
                continue;
            }
        };
        let Some(problem) = job.problem.as_ref() else {
            println!("{ed}\t{div}\t{prob}\tNO_PROBLEM");
            continue;
        };
        let source = job.expected_leaf_source();
        let report = check_tptp_dag(
            problem.problem(),
            job.proof.problem(),
            source,
            limits,
            &config,
        );
        let err_msg = match report.verdict {
            ShadowVerdict::Unknown(err) => err,
            other => format!("{other:?}"),
        };
        println!("{ed}\t{div}\t{prob}\t{err_msg}");

        // Extract node name from error message: e.g. "node `c236`: ..."
        if let Some(start) = err_msg.find("node `") {
            let rest = &err_msg[start + 6..];
            if let Some(end) = rest.find('`') {
                let node_name = &rest[..end];
                for formula in &job.proof.problem().formulas {
                    if formula.name() == node_name {
                        let ann = formula.annotations();
                        let has_ac_witness = ann.as_ref().and_then(|a| a.ac_witness()).is_some();
                        let has_demod_steps =
                            ann.as_ref().and_then(|a| a.demodulation_steps()).is_some();
                        let parent_refs = ann.as_ref().map(|a| a.parent_refs()).unwrap_or_default();
                        let parent_names: Vec<_> = parent_refs.iter().map(|p| p.name).collect();
                        let rule = ann.as_ref().and_then(|a| a.inference_rule());
                        println!(
                            "   -> node `{node_name}`: rule={rule:?}, parents={parent_names:?}, has_ac_witness={has_ac_witness}, has_demod_steps={has_demod_steps}"
                        );
                        break;
                    }
                }
            }
        }
    }
}
