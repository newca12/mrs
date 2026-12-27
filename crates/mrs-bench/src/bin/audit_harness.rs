//! Automated, contention-resistant audit harness for the Verus proof-bridge.
//!
//! Features:
//! 1. Decomposes stage-level timing: load, strict replay, bridge prep, bridge search, encode, and verus execution.
//! 2. Measures exact wire tokens, bytes, and DAG nodes (replacing heuristic proxies).
//! 3. Two-phase execution: parallel evaluation pool followed by automatic outlier isolation and solo retry.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::process::CommandExt;

use clap::Parser;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wait_timeout::ChildExt;

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about = "Contention-resistant Verus proof-bridge audit harness"
)]
struct Args {
    #[arg(
        long,
        default_value = "docs/results/verus-release-20261224-recorded-reflexive-demod/audit-v27.tsv"
    )]
    audit: PathBuf,

    #[arg(
        long,
        default_value = "/mnt/data/EDLA/campaign-casc-30-20261211/certification/proofs/mrs-starexec"
    )]
    proofs_casc30: PathBuf,

    #[arg(
        long,
        default_value = "/mnt/data/EDLA/campaign-casc-j12-20261211/certification/proofs/mrs-starexec"
    )]
    proofs_cascj12: PathBuf,

    #[arg(
        long,
        default_value = "/mnt/data/EDLA/campaign-casc-j13-20261211/certification/proofs/mrs-starexec"
    )]
    proofs_cascj13: PathBuf,

    #[arg(long, default_value = "/mnt/data/EDLA/TPTP-v10.0.0")]
    tptp: PathBuf,

    #[arg(long, default_value = "target/release/mrs-proover")]
    proover: PathBuf,

    #[arg(long, default_value = "/tmp/opencode/mrs-verus-runtime")]
    verus_runtime: PathBuf,

    #[arg(
        long,
        default_value = "5fef003798ae062135e8a0352ee9b9f0f207d9d5851a68903ae749adeee5ca67"
    )]
    verus_sha256: String,

    #[arg(long, default_value_t = 4)]
    jobs: usize,

    #[arg(long, default_value_t = 120)]
    parallel_timeout: u64,

    #[arg(long, default_value_t = 600)]
    solo_timeout: u64,

    #[arg(long, default_value = "docs/results/verifier-profiling-20261226")]
    output_dir: PathBuf,

    #[arg(long)]
    limit: Option<usize>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct AuditInputRow {
    edition: String,
    division: String,
    problem: String,
    v27_strict: String,
    v27_shadow: String,
    v27_detail: String,
    v27_checked_nodes: usize,
    v27_elapsed_ms: u64,
    v27_proof_nodes: usize,
    v27_proof_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct StageTrace {
    t_load_ms: u64,
    t_strict_ms: u64,
    t_bridge_prep_ms: u64,
    t_bridge_search_ms: u64,
    t_encode_ms: u64,
    t_verus_ms: u64,
    t_bridge_total_ms: u64,
    t_total_ms: u64,
    wire_tokens: usize,
    wire_bytes: usize,
    dag_nodes: usize,
}

#[derive(Debug, Clone)]
struct AuditResultRow {
    input: AuditInputRow,
    strict_verdict: String,
    shadow_verdict: String,
    shadow_detail: String,
    checked_nodes: usize,
    trace: StageTrace,
    is_contended_outlier: bool,
    solo_retry_executed: bool,
    solo_retry_succeeded: bool,
}

fn parse_audit_file(path: &Path) -> Result<Vec<AuditInputRow>, String> {
    let content = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut rows = Vec::new();
    for (i, line) in content.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 10 {
            return Err(format!("line {} has only {} columns", i + 1, cols.len()));
        }
        rows.push(AuditInputRow {
            edition: cols[0].to_string(),
            division: cols[1].to_string(),
            problem: cols[2].to_string(),
            v27_strict: cols[3].to_string(),
            v27_shadow: cols[4].to_string(),
            v27_detail: cols[5].to_string(),
            v27_checked_nodes: cols[6]
                .parse()
                .map_err(|e| format!("line {} checked_nodes: {e}", i + 1))?,
            v27_elapsed_ms: cols[7]
                .parse()
                .map_err(|e| format!("line {} elapsed_ms: {e}", i + 1))?,
            v27_proof_nodes: cols[8]
                .parse()
                .map_err(|e| format!("line {} proof_nodes: {e}", i + 1))?,
            v27_proof_bytes: cols[9]
                .parse()
                .map_err(|e| format!("line {} proof_bytes: {e}", i + 1))?,
        });
    }
    Ok(rows)
}

fn resolve_proof_file(
    args: &Args,
    edition: &str,
    division: &str,
    problem: &str,
) -> Option<PathBuf> {
    let root = match edition {
        "casc-30" => &args.proofs_casc30,
        "casc-j12" => &args.proofs_cascj12,
        "casc-j13" => &args.proofs_cascj13,
        _ => return None,
    };
    let path = root.join(division).join(format!("{problem}.s"));
    if path.is_file() { Some(path) } else { None }
}

fn resolve_problem_file(tptp_root: &Path, problem: &str) -> Option<PathBuf> {
    let domain = problem.split_at(3.min(problem.len())).0;
    let path = tptp_root
        .join("Problems")
        .join(domain)
        .join(format!("{problem}.p"));
    if path.is_file() { Some(path) } else { None }
}

#[cfg(unix)]
fn isolate_process_group(command: &mut Command) {
    // SAFETY: setpgid(0, 0) only reads the inherited process state and creates
    // a child-local group. No closures, pointers or Rust state are accessed.
    unsafe {
        command.pre_exec(|| {
            if libc::setpgid(0, 0) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
}

#[cfg(not(unix))]
fn isolate_process_group(_command: &mut Command) {}

fn terminate_tree(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: child.id() is a live process group leader installed above. kill
    // affects only that group and the subsequent child wait reaps the parent.
    unsafe {
        let _ = libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn execute_verifier(
    args: &Args,
    proof_path: &Path,
    problem_path: &Path,
    timeout_secs: u64,
) -> (String, String, String, usize, StageTrace, bool) {
    let mut stdout_file = match tempfile::tempfile() {
        Ok(file) => file,
        Err(error) => {
            return (
                format!("CaptureError: {error}"),
                "unknown".to_string(),
                error.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };
    let stdout_capture = match stdout_file.try_clone() {
        Ok(file) => file,
        Err(error) => {
            return (
                format!("CaptureError: {error}"),
                "unknown".to_string(),
                error.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };
    let mut stderr_file = match tempfile::tempfile() {
        Ok(file) => file,
        Err(error) => {
            return (
                format!("CaptureError: {error}"),
                "unknown".to_string(),
                error.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };
    let stderr_capture = match stderr_file.try_clone() {
        Ok(file) => file,
        Err(error) => {
            return (
                format!("CaptureError: {error}"),
                "unknown".to_string(),
                error.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };
    let mut cmd = Command::new(&args.proover);
    cmd.arg("--strict")
        .arg("--trace-stages")
        .arg("--verus-shadow")
        .arg(&args.verus_runtime)
        .arg("--verus-sha256")
        .arg(&args.verus_sha256)
        .arg("--time")
        .arg(timeout_secs.to_string())
        .arg("--problem")
        .arg(problem_path)
        .arg(proof_path)
        .env("TPTP", &args.tptp)
        .stdout(Stdio::from(stdout_capture))
        .stderr(Stdio::from(stderr_capture));

    isolate_process_group(&mut cmd);
    let started = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return (
                format!("SpawnError: {e}"),
                "unknown".to_string(),
                e.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };

    let status = match child.wait_timeout(Duration::from_secs(timeout_secs)) {
        Ok(Some(s)) => s,
        Ok(None) => {
            terminate_tree(&mut child);
            return (
                "Timeout".to_string(),
                "unknown".to_string(),
                "process timeout".to_string(),
                0,
                StageTrace {
                    t_total_ms: started.elapsed().as_millis() as u64,
                    ..Default::default()
                },
                true,
            );
        }
        Err(e) => {
            terminate_tree(&mut child);
            return (
                format!("WaitError: {e}"),
                "unknown".to_string(),
                e.to_string(),
                0,
                StageTrace::default(),
                false,
            );
        }
    };

    const MAX_CAPTURE_BYTES: u64 = 8 * 1024 * 1024;
    let mut stdout_bytes = Vec::new();
    if stdout_file.seek(SeekFrom::Start(0)).is_ok() {
        let _ = (&mut stdout_file)
            .take(MAX_CAPTURE_BYTES + 1)
            .read_to_end(&mut stdout_bytes);
    }
    let mut stderr_bytes = Vec::new();
    if stderr_file.seek(SeekFrom::Start(0)).is_ok() {
        let _ = (&mut stderr_file)
            .take(MAX_CAPTURE_BYTES + 1)
            .read_to_end(&mut stderr_bytes);
    }

    let capture_overflow = stdout_bytes.len() > MAX_CAPTURE_BYTES as usize
        || stderr_bytes.len() > MAX_CAPTURE_BYTES as usize;
    stdout_bytes.truncate(MAX_CAPTURE_BYTES as usize);
    stderr_bytes.truncate(MAX_CAPTURE_BYTES as usize);
    let stdout_str = String::from_utf8_lossy(&stdout_bytes);
    let stderr_str = String::from_utf8_lossy(&stderr_bytes);

    let strict_verdict = if capture_overflow {
        "CaptureOverflow".to_string()
    } else {
        stdout_str
            .lines()
            .find(|l| l.starts_with("% SZS status"))
            .map(|l| l.trim().to_string())
            .unwrap_or_else(|| {
                if status.code() == Some(124) {
                    "Timeout".to_string()
                } else {
                    format!("ExitStatus: {status}")
                }
            })
    };

    let is_timeout = capture_overflow
        || strict_verdict.contains("Timeout")
        || stderr_str.contains("deadline passed")
        || stderr_str.contains("checker timeout");

    let mut shadow_verdict = "unknown".to_string();
    let mut shadow_detail = String::new();
    let mut checked_nodes = 0usize;

    if let Some(shadow_line) = stderr_str
        .lines()
        .find(|l| l.starts_with("% Verus shadow:"))
        && let Some(json_str) = shadow_line.strip_prefix("% Verus shadow:")
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str.trim())
    {
        if let Some(v_obj) = val.get("verdict") {
            if let Some(kind) = v_obj.get("kind").and_then(|k| k.as_str()) {
                shadow_verdict = kind.to_string();
            }
            if let Some(detail) = v_obj.get("detail").and_then(|d| d.as_str()) {
                shadow_detail = detail.to_string();
            }
        }
        if let Some(n) = val.get("checked_nodes").and_then(|n| n.as_u64()) {
            checked_nodes = n as usize;
        }
    }

    if capture_overflow {
        shadow_verdict = "unknown".to_string();
        shadow_detail = format!(
            "captured verifier output exceeded the {} MiB audit-harness bound",
            MAX_CAPTURE_BYTES / (1024 * 1024)
        );
    }

    let mut trace = StageTrace::default();
    if let Some(trace_line) = stderr_str.lines().find(|l| l.starts_with("% Verus trace:"))
        && let Some(json_str) = trace_line.strip_prefix("% Verus trace:")
        && let Ok(t) = serde_json::from_str::<StageTrace>(json_str.trim())
    {
        trace = t;
    }
    if trace.t_total_ms == 0 {
        trace.t_total_ms = started.elapsed().as_millis() as u64;
    }

    (
        strict_verdict,
        shadow_verdict,
        shadow_detail,
        checked_nodes,
        trace,
        is_timeout,
    )
}

fn main() {
    let args = Args::parse();
    fs::create_dir_all(&args.output_dir).expect("create output directory");

    let all_rows = parse_audit_file(&args.audit).expect("parse audit input file");
    let rows: Vec<AuditInputRow> = if let Some(limit) = args.limit {
        all_rows.into_iter().take(limit).collect()
    } else {
        all_rows
    };

    println!(
        "[audit_harness] Loaded {} proofs. Starting Phase 1 (parallel evaluation pool, workers={})...",
        rows.len(),
        args.jobs
    );

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(args.jobs)
        .build()
        .expect("build rayon thread pool");

    let t_phase1_start = Instant::now();
    let results: Vec<AuditResultRow> = pool.install(|| {
        rows.par_iter()
            .map(|row| {
                let proof_path =
                    match resolve_proof_file(&args, &row.edition, &row.division, &row.problem) {
                        Some(p) => p,
                        None => {
                            return AuditResultRow {
                                input: row.clone(),
                                strict_verdict: "MISSING_PROOF".to_string(),
                                shadow_verdict: "unknown".to_string(),
                                shadow_detail: "proof file not found".to_string(),
                                checked_nodes: 0,
                                trace: StageTrace::default(),
                                is_contended_outlier: false,
                                solo_retry_executed: false,
                                solo_retry_succeeded: false,
                            };
                        }
                    };

                let problem_path = match resolve_problem_file(&args.tptp, &row.problem) {
                    Some(p) => p,
                    None => {
                        return AuditResultRow {
                            input: row.clone(),
                            strict_verdict: "MISSING_PROBLEM".to_string(),
                            shadow_verdict: "unknown".to_string(),
                            shadow_detail: "problem file not found in TPTP".to_string(),
                            checked_nodes: 0,
                            trace: StageTrace::default(),
                            is_contended_outlier: false,
                            solo_retry_executed: false,
                            solo_retry_succeeded: false,
                        };
                    }
                };

                let (strict_v, shadow_v, shadow_d, checked, trace, is_timeout) =
                    execute_verifier(&args, &proof_path, &problem_path, args.parallel_timeout);

                // Check for contention timeout signatures
                let is_outlier = is_timeout
                    || strict_v.contains("deadline passed")
                    || shadow_d.contains("checker timeout");

                AuditResultRow {
                    input: row.clone(),
                    strict_verdict: strict_v,
                    shadow_verdict: shadow_v,
                    shadow_detail: shadow_d,
                    checked_nodes: checked,
                    trace,
                    is_contended_outlier: is_outlier,
                    solo_retry_executed: false,
                    solo_retry_succeeded: false,
                }
            })
            .collect()
    });

    let phase1_elapsed = t_phase1_start.elapsed();
    println!(
        "[audit_harness] Phase 1 complete in {:.2}s. Evaluating contended outliers...",
        phase1_elapsed.as_secs_f64()
    );

    let contended_count = results.iter().filter(|r| r.is_contended_outlier).count();
    println!(
        "[audit_harness] Identified {} contended timeout outlier(s). Starting Phase 2 (isolated solo retry, timeout={}s)...",
        contended_count, args.solo_timeout
    );

    // Phase 2: Sequential solo retry with exclusive core access
    let mut final_results = Vec::with_capacity(results.len());
    for mut row in results {
        if row.is_contended_outlier {
            println!(
                "[audit_harness] [SOLO RETRY] Re-running outlier {}/{} ({}) in isolation with {}s deadline...",
                row.input.edition, row.input.division, row.input.problem, args.solo_timeout
            );
            if let (Some(proof_path), Some(problem_path)) = (
                resolve_proof_file(
                    &args,
                    &row.input.edition,
                    &row.input.division,
                    &row.input.problem,
                ),
                resolve_problem_file(&args.tptp, &row.input.problem),
            ) {
                let (strict_v, shadow_v, shadow_d, checked, trace, is_timeout) =
                    execute_verifier(&args, &proof_path, &problem_path, args.solo_timeout);

                row.solo_retry_executed = true;
                if !is_timeout && !strict_v.contains("Timeout") {
                    println!(
                        "   -> Solo retry SUCCEEDED: strict={strict_v}, shadow={shadow_v}, checked={checked}, elapsed={:.2}s",
                        trace.t_total_ms as f64 / 1000.0
                    );
                    row.strict_verdict = strict_v;
                    row.shadow_verdict = shadow_v;
                    row.shadow_detail = shadow_d;
                    row.checked_nodes = checked;
                    row.trace = trace;
                    row.solo_retry_succeeded = true;
                } else {
                    println!(
                        "   -> Solo retry remained timeout after {}s",
                        args.solo_timeout
                    );
                }
            }
        }
        final_results.push(row);
    }

    // Phase 3: Write deterministic datasets
    let stage_timings_path = args.output_dir.join("stage_timings.tsv");
    let resource_census_path = args.output_dir.join("resource_census.tsv");

    let mut timings_out = String::from(
        "edition\tdivision\tproblem\tt_load_ms\tt_strict_ms\tt_bridge_prep_ms\tt_bridge_search_ms\tt_encode_ms\tt_verus_ms\tt_bridge_total_ms\tt_total_ms\tstrict_verdict\tshadow_verdict\tchecked_nodes\tshadow_detail\tsolo_retry\n",
    );

    let mut census_out = String::from(
        "edition\tdivision\tproblem\tactual_wire_tokens\tactual_wire_bytes\tdag_nodes\tproof_nodes\tproof_bytes\tstrict_verdict\tshadow_verdict\tshadow_detail\tsolo_retry_succeeded\n",
    );

    for r in &final_results {
        timings_out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.input.edition,
            r.input.division,
            r.input.problem,
            r.trace.t_load_ms,
            r.trace.t_strict_ms,
            r.trace.t_bridge_prep_ms,
            r.trace.t_bridge_search_ms,
            r.trace.t_encode_ms,
            r.trace.t_verus_ms,
            r.trace.t_bridge_total_ms,
            r.trace.t_total_ms,
            r.strict_verdict,
            r.shadow_verdict,
            r.checked_nodes,
            r.shadow_detail,
            r.solo_retry_executed,
        ));

        census_out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.input.edition,
            r.input.division,
            r.input.problem,
            r.trace.wire_tokens,
            r.trace.wire_bytes,
            r.trace.dag_nodes,
            r.input.v27_proof_nodes,
            r.input.v27_proof_bytes,
            r.strict_verdict,
            r.shadow_verdict,
            r.shadow_detail,
            r.solo_retry_succeeded,
        ));
    }

    fs::write(&stage_timings_path, timings_out).expect("write stage_timings.tsv");
    fs::write(&resource_census_path, census_out).expect("write resource_census.tsv");

    println!(
        "[audit_harness] Generated datasets successfully:\n   - {}\n   - {}",
        stage_timings_path.display(),
        resource_census_path.display()
    );
}
