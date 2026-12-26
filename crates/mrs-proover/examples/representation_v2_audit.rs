//! Phase 4 campaign re-audit and representation-wall unblocking measurement.
//!
//! This diagnostic tool runs both Wire v1 and Wire v2 DAG request synthesis across
//! the 892-proof campaign corpus, measuring the exact unblocking rate for:
//! 1. The 199 "clausified premise has no clauses" rows
//! 2. The 127 "larger-arity term" rows
//! 3. The 34 "predicate arity ceiling" rows

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{dag_request, dag_request_v2};
use mrs_proover::load::load_with_problem;

fn main() {
    if let Err(error) = run() {
        eprintln!("representation_v2_audit: {error}");
        std::process::exit(1);
    }
}

struct Config {
    audit_file: PathBuf,
    out_dir: PathBuf,
    limit: Option<usize>,
    roots: HashMap<String, (PathBuf, PathBuf)>,
}

#[allow(dead_code)]
struct AuditRow {
    edition: String,
    division: String,
    problem: String,
    strict_verdict: String,
    formal_status: String,
    audit_detail: String,
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut audit_file = None;
    let mut out_dir = None;
    let mut limit = None;
    let mut roots: HashMap<String, (Option<PathBuf>, Option<PathBuf>)> = HashMap::new();
    let mut i = 0usize;
    while i < args.len() {
        let key = args[i].as_str();
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--audit" => audit_file = Some(PathBuf::from(value)),
            "--out" => out_dir = Some(PathBuf::from(value)),
            "--limit" => {
                limit = Some(
                    value
                        .parse::<usize>()
                        .map_err(|e| format!("invalid --limit {value}: {e}"))?,
                );
            }
            "--casc30-proofs" => {
                roots.entry("casc-30".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc30-problems" => {
                roots.entry("casc-30".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            "--casc-j12-proofs" => {
                roots.entry("casc-j12".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc-j12-problems" => {
                roots.entry("casc-j12".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            "--casc-j13-proofs" => {
                roots.entry("casc-j13".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc-j13-problems" => {
                roots.entry("casc-j13".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            _ => return Err(format!("unknown argument {key}")),
        }
        i += 2;
    }
    let mut complete = HashMap::new();
    for (edition, (proofs, problems)) in roots {
        let (Some(proofs), Some(problems)) = (proofs, problems) else {
            return Err(format!("incomplete roots for {edition}"));
        };
        complete.insert(edition, (proofs, problems));
    }
    Ok(Config {
        audit_file: audit_file.ok_or("missing --audit")?,
        out_dir: out_dir.ok_or("missing --out")?,
        limit,
        roots: complete,
    })
}

fn parse_audit_rows(text: &str) -> Result<Vec<AuditRow>, String> {
    let mut rows = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 6 {
            return Err(format!(
                "audit line {} has {} columns, expected >=6",
                line_no + 1,
                cols.len()
            ));
        }
        rows.push(AuditRow {
            edition: cols[0].to_string(),
            division: cols[1].to_string(),
            problem: cols[2].to_string(),
            strict_verdict: cols[3].to_string(),
            formal_status: cols[4].to_string(),
            audit_detail: cols[5].to_string(),
        });
    }
    Ok(rows)
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    fs::create_dir_all(&config.out_dir)
        .map_err(|e| format!("cannot create output directory: {e}"))?;

    let text = fs::read_to_string(&config.audit_file).map_err(|e| {
        format!(
            "cannot read audit file {}: {e}",
            config.audit_file.display()
        )
    })?;
    let rows = parse_audit_rows(&text)?;

    let mut processed = 0usize;
    let mut v1_success = 0usize;
    let mut v2_success = 0usize;
    let mut v2_unblocked_no_clauses = 0usize;
    let mut v2_unblocked_func_arity = 0usize;
    let mut v2_unblocked_pred_arity = 0usize;
    let mut unblocked_rows = Vec::new();

    let limits = VerificationLimits::default();

    for row in &rows {
        if let Some(limit) = config.limit
            && processed >= limit
        {
            break;
        }
        let Some((proofs_root, problems_root)) = config.roots.get(&row.edition) else {
            continue;
        };
        let proof_path = proofs_root
            .join(&row.division)
            .join(format!("{}.s", row.problem));
        if !proof_path.is_file() {
            continue;
        }
        let Ok(job) = load_with_problem(&proof_path, Some(problems_root), None) else {
            continue;
        };
        let Some(problem) = job.problem.as_ref() else {
            continue;
        };
        let source = job.expected_leaf_source();

        let v1_res = dag_request(problem.problem(), job.proof.problem(), source, limits);
        let v2_res = dag_request_v2(problem.problem(), job.proof.problem(), source, limits);

        if v1_res.is_ok() {
            v1_success += 1;
        }
        if v2_res.is_ok() {
            v2_success += 1;
            if v1_res.is_err() {
                let detail = &row.audit_detail;
                if detail.contains("clausified premise has no clauses") {
                    v2_unblocked_no_clauses += 1;
                    unblocked_rows.push(format!(
                        "{}\t{}\t{}\tno_clauses\t{}",
                        row.edition, row.division, row.problem, detail
                    ));
                } else if detail.contains("larger-arity term") {
                    v2_unblocked_func_arity += 1;
                    unblocked_rows.push(format!(
                        "{}\t{}\t{}\tfunc_arity\t{}",
                        row.edition, row.division, row.problem, detail
                    ));
                } else if detail.contains("predicate arity ceiling") {
                    v2_unblocked_pred_arity += 1;
                    unblocked_rows.push(format!(
                        "{}\t{}\t{}\tpred_arity\t{}",
                        row.edition, row.division, row.problem, detail
                    ));
                }
            }
        }

        processed += 1;
        if processed.is_multiple_of(50) {
            eprintln!(
                "representation_v2_audit: processed {processed} (v1={v1_success}, v2={v2_success}, unblocked_no_clauses={v2_unblocked_no_clauses})"
            );
        }
    }

    let summary_path = config.out_dir.join("v2_audit_summary.tsv");
    let summary_text = format!(
        "metric\tvalue\n\
         total_processed\t{processed}\n\
         v1_request_success\t{v1_success}\n\
         v2_request_success\t{v2_success}\n\
         v2_net_gain\t{}\n\
         unblocked_clausified_premise_rows\t{v2_unblocked_no_clauses}\n\
         unblocked_function_arity_rows\t{v2_unblocked_func_arity}\n\
         unblocked_predicate_arity_rows\t{v2_unblocked_pred_arity}\n",
        v2_success.saturating_sub(v1_success)
    );
    fs::write(&summary_path, summary_text).map_err(|e| e.to_string())?;

    let unblocked_path = config.out_dir.join("v2_unblocked_manifest.tsv");
    let mut out_manifest =
        String::from("edition\tdivision\tproblem\tunblock_category\tv27_detail\n");
    for row in unblocked_rows {
        out_manifest.push_str(&row);
        out_manifest.push('\n');
    }
    fs::write(&unblocked_path, out_manifest).map_err(|e| e.to_string())?;

    eprintln!(
        "representation_v2_audit: finished {processed} proofs. V1={v1_success}, V2={v2_success} (+{} net unblocked)",
        v2_success.saturating_sub(v1_success)
    );
    Ok(())
}
