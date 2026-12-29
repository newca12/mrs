//! Branch-only diagnostic for AVATAR SAT-root resolution roll-up.
//!
//! This example runs the same V1 bridge lowering as production and reports each
//! AVATAR SAT-root saturation or explicit-witness outcome. It does not change
//! verification behavior, certify proofs, or replace the strict kernel. A
//! non-refuted roll-up remains fail-closed in production.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use mrs_proof_kernel::VerificationLimits;
use mrs_proof_kernel::verus::{
    AvatarSaturationObservation, AvatarSaturationOutcome, diagnostic_dag_request_profile,
};
use mrs_proover::load::load_with_problem;
use sha2::{Digest, Sha256};

const DEFAULT_CASES: &[(&str, &str, &str)] = &[
    ("casc-30", "feq", "KLE071+1"),
    ("casc-30", "feq", "SWV199+1"),
    ("casc-30", "feq", "SWW963+1"),
    ("casc-j12", "feq", "SEU387+1"),
    ("casc-j12", "feq", "SWW963+1"),
    ("casc-j13", "feq", "SYN077+1"),
];

const HEADER: &[&str] = &[
    "edition",
    "division",
    "problem",
    "proof_sha256",
    "problem_sha256",
    "include_sources",
    "node",
    "max_comparison_steps",
    "parent_count",
    "clause_count",
    "generated_step_count",
    "active_count",
    "fuel_remaining",
    "resolvent_fuel_depleted",
    "outcome",
    "bridge_status",
    "detail",
];

fn main() {
    if let Err(error) = run() {
        eprintln!("avatar_saturation_diagnostic: {error}");
        std::process::exit(1);
    }
}

struct Config {
    campaign_root: PathBuf,
    problems_root: PathBuf,
    cases: Vec<(String, String, String)>,
    max_comparison_steps: usize,
    out: Option<PathBuf>,
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut campaign_root = PathBuf::from("/mnt/data/EDLA");
    let mut problems_root = PathBuf::from("/mnt/data/EDLA/problems");
    let mut cases = Vec::new();
    let mut max_comparison_steps = VerificationLimits::default().max_comparison_steps;
    let mut out = None;
    let mut i = 0usize;
    while i < args.len() {
        let key = args[i].as_str();
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--campaign-root" => campaign_root = PathBuf::from(value),
            "--problems-root" => problems_root = PathBuf::from(value),
            "--case" => {
                let parts: Vec<&str> = value.split(':').collect();
                if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
                    return Err(format!(
                        "invalid --case `{value}`: expected edition:division:problem"
                    ));
                }
                cases.push((
                    parts[0].to_string(),
                    parts[1].to_string(),
                    parts[2].to_string(),
                ));
            }
            "--max-comparison-steps" => {
                max_comparison_steps = value
                    .parse::<usize>()
                    .map_err(|e| format!("invalid --max-comparison-steps {value}: {e}"))?;
            }
            "--out" => out = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown argument {key}")),
        }
        i += 2;
    }
    if cases.is_empty() {
        cases = DEFAULT_CASES
            .iter()
            .map(|(edition, division, problem)| {
                (
                    (*edition).to_string(),
                    (*division).to_string(),
                    (*problem).to_string(),
                )
            })
            .collect();
    }
    Ok(Config {
        campaign_root,
        problems_root,
        cases,
        max_comparison_steps,
        out,
    })
}

fn outcome_name(outcome: AvatarSaturationOutcome) -> String {
    match outcome {
        AvatarSaturationOutcome::WitnessRefuted { chain_steps } => {
            format!("witness_refuted:chain_steps={chain_steps}")
        }
        AvatarSaturationOutcome::Refuted { chain_steps } => {
            format!("refuted:chain_steps={chain_steps}")
        }
        AvatarSaturationOutcome::QueueExhausted => "queue_exhausted".to_string(),
        AvatarSaturationOutcome::FuelExhausted => "fuel_exhausted".to_string(),
        AvatarSaturationOutcome::StateCeiling => "state_ceiling".to_string(),
        AvatarSaturationOutcome::ChainCompactionFailed => "chain_compaction_failed".to_string(),
    }
}

struct CaseIdentity<'a> {
    edition: &'a str,
    division: &'a str,
    problem: &'a str,
    proof_sha256: &'a str,
    problem_sha256: &'a str,
    include_sources: &'a str,
}

fn observation_row(
    identity: &CaseIdentity<'_>,
    max_comparison_steps: usize,
    observation: &AvatarSaturationObservation,
    bridge_status: &str,
    detail: &str,
) -> String {
    [
        identity.edition.to_string(),
        identity.division.to_string(),
        identity.problem.to_string(),
        identity.proof_sha256.to_string(),
        identity.problem_sha256.to_string(),
        escape_tsv(identity.include_sources),
        observation.node.clone(),
        max_comparison_steps.to_string(),
        observation.parent_count.to_string(),
        observation
            .clause_count
            .map(|value| value.to_string())
            .unwrap_or_default(),
        observation
            .generated_step_count
            .map(|value| value.to_string())
            .unwrap_or_default(),
        observation
            .active_count
            .map(|value| value.to_string())
            .unwrap_or_default(),
        observation
            .fuel_remaining
            .map(|value| value.to_string())
            .unwrap_or_default(),
        observation
            .resolvent_fuel_depleted
            .map(|value| value.to_string())
            .unwrap_or_default(),
        outcome_name(observation.outcome),
        bridge_status.to_string(),
        escape_tsv(detail),
    ]
    .join("\t")
}

fn error_row(
    edition: &str,
    division: &str,
    problem: &str,
    max_comparison_steps: usize,
    detail: &str,
) -> String {
    [
        edition.to_string(),
        division.to_string(),
        problem.to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        max_comparison_steps.to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        "error".to_string(),
        escape_tsv(detail),
    ]
    .join("\t")
}

fn escape_tsv(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '\t' | '\n' | '\r' => ' ',
            _ => c,
        })
        .collect()
}

fn proof_path(config: &Config, edition: &str, division: &str, problem: &str) -> PathBuf {
    config
        .campaign_root
        .join(format!("campaign-{edition}-20261211"))
        .join("certification")
        .join("proofs")
        .join("mrs-starexec")
        .join(division)
        .join(format!("{problem}.s"))
}

fn problem_path(config: &Config, edition: &str, division: &str, problem: &str) -> PathBuf {
    config
        .problems_root
        .join(edition)
        .join(division.to_uppercase())
        .join(format!("{problem}.p"))
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    let limits = VerificationLimits {
        max_comparison_steps: config.max_comparison_steps,
        ..VerificationLimits::default()
    };
    let mut lines = Vec::with_capacity(config.cases.len() + 1);
    lines.push(HEADER.join("\t"));
    for (edition, division, problem) in &config.cases {
        let started = Instant::now();
        let proof = proof_path(&config, edition, division, problem);
        let problem_file = problem_path(&config, edition, division, problem);
        let edition_root = config.problems_root.join(edition);
        let job = load_with_problem(&proof, Some(&edition_root), Some(&problem_file))
            .map_err(|error| format!("load {}: {error}", proof.display()))?;
        let Some(loaded_problem) = job.problem.as_ref() else {
            lines.push(error_row(
                edition,
                division,
                problem,
                config.max_comparison_steps,
                "loaded proof has no problem",
            ));
            continue;
        };
        let proof_sha256 = sha256_hex(job.proof_text.as_bytes());
        let problem_sha256 = match &job.problem_path {
            Some(path) => {
                let bytes = fs::read(path)
                    .map_err(|e| format!("cannot read problem {}: {e}", path.display()))?;
                sha256_hex(&bytes)
            }
            None => String::new(),
        };
        let include_sources = job
            .include_source_identities
            .iter()
            .map(|identity| {
                format!(
                    "{}={}",
                    identity.resolved_path.display(),
                    identity.source_sha256
                )
            })
            .collect::<Vec<_>>()
            .join(";");
        let source = job.expected_leaf_source();
        let diagnostics = diagnostic_dag_request_profile(
            loaded_problem.problem(),
            job.proof.problem(),
            source,
            limits,
        );
        let bridge_status = if diagnostics.result.is_ok() {
            "ok"
        } else {
            "error"
        };
        let detail = diagnostics
            .result
            .as_ref()
            .err()
            .map(String::as_str)
            .unwrap_or("");
        if diagnostics.avatar_saturations.is_empty() {
            lines.push(error_row(
                edition,
                division,
                problem,
                config.max_comparison_steps,
                detail,
            ));
        } else {
            for observation in &diagnostics.avatar_saturations {
                lines.push(observation_row(
                    &CaseIdentity {
                        edition,
                        division,
                        problem,
                        proof_sha256: &proof_sha256,
                        problem_sha256: &problem_sha256,
                        include_sources: &include_sources,
                    },
                    config.max_comparison_steps,
                    observation,
                    bridge_status,
                    detail,
                ));
            }
        }
        eprintln!(
            "avatar_saturation_diagnostic: {edition} {division} {problem} took {} ms",
            started.elapsed().as_millis()
        );
    }
    let text = format!("{}\n", lines.join("\n"));
    match &config.out {
        Some(path) => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
            }
            fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            eprintln!(
                "avatar_saturation_diagnostic: wrote {} rows to {}",
                lines.len().saturating_sub(1),
                path.display()
            );
        }
        None => print!("{text}"),
    }
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
