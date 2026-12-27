//! `mrs-proover` CLI entrypoint.
//!
//! Usage:
//!
//! ```text
//! mrs-proover [--strict] [--problem PATH] [--problems-dir DIR] [--no-atp] [--verbose] <proof.p>
//! ```
//!
//! Emits one line on stdout: `% SZS status VerifiedGood|VerifiedBad|Unknown`.
//! With `--verbose`, also writes per-step progress to stderr.
//!
//! With `--strict`, the independent `mrs-proof-kernel` is used and no ATP is
//! invoked. By default, the verifier auto-discovers `eprover` and `vampire` in the
//! repo's `crates/mrs-bench/systems/*/bin/` directory and uses them as a
//! ladder ATP backend for inference steps not covered by internal checks.
//! Use `--no-atp` to disable external ATP calls.

use mrs_proof_kernel::model::ModelEvaluation;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mrs_proover::atp::{
    EProverAtp, LadderAtp, MrsAtp, NoopAtp, VampireAtp, VampireFmbAtp, find_eprover, find_vampire,
};
use mrs_proover::load::{LoadError, load_with_problem};
use mrs_proover::verdict::Verdict;
use mrs_proover::verify::{Settings, verify_with};

fn print_and_exit(v: Verdict) -> ExitCode {
    println!("{}", v.as_szs_line());
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: mrs-proover [--strict] [--problem PATH] [--problems-dir DIR]\n\
                       [--no-atp] [--no-mrs] [--no-fmb]\n\
                       [--eprover PATH] [--vampire PATH]\n\
                       [--verus-shadow PATH|--verus-gate PATH] [--verus-sha256 HASH]\n\
                      [--only-mrs|--only-eprover|--only-vampire]\n\
                      [--no-prune] [--trace-stages|--profile] [--audit-input-identity]\n\
                      [--time SECS] [--workers N] [--verbose] <proof.p>"
    );
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut proof_path: Option<PathBuf> = None;
    let mut problem_override: Option<PathBuf> = None;
    let mut problems_dir: Option<PathBuf> = None;
    let mut no_atp = false;
    let mut no_mrs = false;
    let mut no_fmb = false;
    let mut strict = false;
    let mut no_prune = false;
    let mut trace_stages = false;
    let mut audit_input_identity = false;
    let mut verus: Option<(PathBuf, bool)> = None;
    let mut verus_hash: Option<String> = None;
    let mut eprover_override: Option<PathBuf> = None;
    let mut vampire_override: Option<PathBuf> = None;
    let mut verbose = false;
    let mut total_budget_secs: Option<u64> = None;
    let mut workers: Option<usize> = None;
    let mut only: Option<&'static str> = None;
    let mut iter = args.into_iter();
    while let Some(a) = iter.next() {
        match a.as_str() {
            "-h" | "--help" => return usage(),
            "--problems-dir" => match iter.next() {
                Some(v) => problems_dir = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--problem" => match iter.next() {
                Some(v) => problem_override = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--no-atp" => no_atp = true,
            "--no-mrs" => no_mrs = true,
            "--no-fmb" => no_fmb = true,
            "--strict" => strict = true,
            "--no-prune" => no_prune = true,
            "--trace-stages" | "--profile" => trace_stages = true,
            "--audit-input-identity" => audit_input_identity = true,
            "--verus-shadow" | "--verus-gate" => {
                if verus.is_some() {
                    return usage();
                }
                let Some(path) = iter.next() else {
                    return usage();
                };
                strict = true;
                verus = Some((path.into(), a == "--verus-gate"));
            }
            "--verus-sha256" => {
                let Some(hash) = iter.next() else {
                    return usage();
                };
                if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return usage();
                }
                verus_hash = Some(hash.to_ascii_lowercase());
            }
            "--only-mrs" => only = Some("mrs"),
            "--only-eprover" => only = Some("eprover"),
            "--only-vampire" => only = Some("vampire"),
            "--eprover" => match iter.next() {
                Some(v) => eprover_override = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--vampire" => match iter.next() {
                Some(v) => vampire_override = Some(PathBuf::from(v)),
                None => return usage(),
            },
            "--time" => match iter.next().and_then(|s| s.parse::<u64>().ok()) {
                Some(n) if n > 0 => total_budget_secs = Some(n),
                None => return usage(),
                Some(_) => return usage(),
            },
            "--workers" => match iter.next().and_then(|s| s.parse::<usize>().ok()) {
                Some(n) if n > 0 => workers = Some(n),
                None => return usage(),
                Some(_) => return usage(),
            },
            "-v" | "--verbose" => verbose = true,
            s if s.starts_with("--") => return usage(),
            _ => {
                if proof_path.is_some() {
                    return usage();
                }
                proof_path = Some(PathBuf::from(a));
            }
        }
    }
    let Some(proof_path) = proof_path else {
        return usage();
    };
    if verus.is_some() != verus_hash.is_some() {
        return usage();
    }

    let problems_dir = problems_dir.or_else(|| std::env::var("TPTP").ok().map(PathBuf::from));

    // Check if the input file contains a model certificate
    if let Ok(raw_text) = std::fs::read_to_string(&proof_path)
        && let Ok(cert) = mrs_proover::model::ModelCertificate::extract_from_text(&raw_text)
    {
        if verus.is_some() {
            return print_and_exit(Verdict::Unknown(
                "Verus proof-DAG mode does not support model certificates".into(),
            ));
        }
        let header_link = mrs_tptp::proover::proof_header_link(&raw_text);
        let prob_path = problem_override.clone().or_else(|| {
            header_link
                .and_then(|link| {
                    mrs_proover::load::resolve_problem_path_with_base(
                        &proof_path,
                        problems_dir.as_deref(),
                        std::path::Path::new("."),
                        link,
                    )
                })
                .or_else(|| {
                    let stem = proof_path.file_stem()?.to_str()?;
                    problems_dir
                        .as_ref()
                        .map(|dir| dir.join(format!("{stem}.p")))
                })
        });

        if let Some(path) = prob_path {
            let verdict = cert.validate_file(&path, None);
            let v = match verdict {
                mrs_proover::model::ModelVerdict::Certified { .. } => Verdict::VerifiedGood,
                mrs_proover::model::ModelVerdict::Rejected(reason) => Verdict::VerifiedBad(reason),
                mrs_proover::model::ModelVerdict::Inconclusive(reason) => Verdict::Unknown(reason),
            };
            return print_and_exit(v);
        }
    }

    let job = match load_with_problem(
        &proof_path,
        problems_dir.as_deref(),
        problem_override.as_deref(),
    ) {
        Ok(j) => j,
        Err(LoadError::MissingProofHeader) => {
            return print_and_exit(Verdict::Unknown(
                "proof file has no `% Proof :` header; cannot locate problem file".into(),
            ));
        }
        // A proof file that doesn't parse as TPTP is *by definition* a bad
        // proof: the ProoVer 2026 rules promise "All provided proofs will be
        // syntactically well-formed and parsable in TPTP", and the
        // official `example3_e_proof.p` evil example contains a malformed
        // `skolemize(Groom sK0(Marriage))` (missing comma) that should be
        // flagged as bad. Reporting `VerifiedBad` scores +2 instead of
        // 0 in that case; the rules' guarantee means we should never
        // wrongly hit this branch on a legitimate good proof.
        Err(LoadError::ParseProof(detail)) if strict => {
            return print_and_exit(Verdict::Unknown(format!(
                "strict proof parse error: {detail}"
            )));
        }
        Err(LoadError::ParseProof(detail)) => {
            return print_and_exit(Verdict::VerifiedBad(format!(
                "proof file is not parseable TPTP: {detail}"
            )));
        }
        // ReadProof / ReadProblem / ParseProblem are infrastructure or
        // problem-file issues, not proof faults; stay conservative.
        Err(e) => {
            return print_and_exit(Verdict::Unknown(format!("load error: {e}")));
        }
    };

    if audit_input_identity {
        eprintln!(
            "% Audit input identity: {}",
            mrs_proover::strict::input_identity(&job)
        );
    }
    if strict {
        let limits = mrs_proof_kernel::VerificationLimits {
            deadline: started.checked_add(Duration::from_secs(total_budget_secs.unwrap_or(10))),
            prune_unreferenced: !no_prune,
            ..Default::default()
        };
        let kernel = if let Some((path, gate)) = verus {
            let config = mrs_proof_kernel::verus::VerusConfig::new(
                path,
                verus_hash.expect("validated Verus hash"),
                Duration::from_secs(total_budget_secs.unwrap_or(10).min(600)),
            );
            if trace_stages && !gate {
                let t_load_ms = started.elapsed().as_millis() as u64;
                match mrs_proover::strict::verify_loaded_job_with_verus_shadow_profiled(
                    &job, limits, &config,
                ) {
                    Ok((kernel, report, mut profile)) => {
                        profile.t_load_ms = t_load_ms;
                        profile.t_total_ms = started.elapsed().as_millis() as u64;
                        let report_json = serde_json::to_string(&report)
                            .expect("Verus shadow reports are JSON serializable");
                        eprintln!("% Verus shadow: {report_json}");
                        let trace_json = serde_json::to_string(&profile)
                            .expect("Verus trace profiles are JSON serializable");
                        eprintln!("% Verus trace: {trace_json}");
                        kernel
                    }
                    Err(verdict) => verdict,
                }
            } else {
                let verify = if gate {
                    mrs_proover::strict::verify_loaded_job_with_verus_gate
                } else {
                    mrs_proover::strict::verify_loaded_job_with_verus_shadow
                };
                match verify(&job, limits, &config) {
                    Ok((kernel, report)) => {
                        let report_json = serde_json::to_string(&report)
                            .expect("Verus shadow reports are JSON serializable");
                        eprintln!(
                            "% Verus {}: {report_json}",
                            if gate { "dual-check gate" } else { "shadow" }
                        );
                        kernel
                    }
                    Err(verdict) => verdict,
                }
            }
        } else {
            mrs_proover::strict::verify_loaded_job(&job, limits)
        };
        let verdict = match kernel {
            mrs_proof_kernel::KernelVerdict::Certified => Verdict::VerifiedGood,
            mrs_proof_kernel::KernelVerdict::Rejected(reason) => Verdict::VerifiedBad(reason),
            mrs_proof_kernel::KernelVerdict::Inconclusive(reason) => Verdict::Unknown(reason),
        };
        return print_and_exit(verdict);
    }

    let mut settings = Settings {
        verbose,
        ..Settings::default()
    };
    if let Some(s) = total_budget_secs {
        settings.total_budget = Duration::from_secs(s);
    }
    if let Some(w) = workers {
        settings.workers = w;
    }

    if no_atp {
        let atp = NoopAtp;
        return print_and_exit(verify_with(&job, &settings, &atp));
    }

    // Build ladder: in-process mrs first (cheapest), then eprover, then vampire.
    // `--only-<backend>` overrides everything else.
    let mut ladder = LadderAtp::new();
    let pick = |name: &str| match only {
        Some(o) => o == name,
        None => match name {
            "mrs" => !no_mrs,
            _ => true,
        },
    };
    if pick("mrs") {
        ladder = ladder.push(Box::new(MrsAtp::new()));
    }
    if pick("eprover")
        && let Some(p) = eprover_override.or_else(find_eprover)
    {
        ladder = ladder.push(Box::new(EProverAtp::new(p)));
    }
    if pick("vampire")
        && let Some(p) = vampire_override.clone().or_else(find_vampire)
    {
        ladder = ladder.push(Box::new(VampireAtp::new(p)));
    }
    // Counter-model finder rung (last): only when not in single-backend mode
    // and not explicitly disabled. FMB confirms non-entailments the saturation
    // provers can only time out on, earning VerifiedBad (+2) on bad proofs.
    // The esa guard in `delegate_to_atp` still suppresses any FMB refutation of
    // an equisatisfiability step, so this never costs us a good-proof point.
    if only.is_none()
        && !no_fmb
        && let Some(p) = vampire_override.or_else(find_vampire)
    {
        ladder = ladder.push(Box::new(VampireFmbAtp::new(p)));
    }
    let v = if ladder.backends.is_empty() {
        let atp = NoopAtp;
        verify_with(&job, &settings, &atp)
    } else {
        verify_with(&job, &settings, &ladder)
    };
    print_and_exit(v)
}
