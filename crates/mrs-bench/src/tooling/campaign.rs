//! Competition campaign orchestration: search phase (`casc.sh`) followed by
//! the strict-kernel audit of its archived proofs, summary, and archival.
//!
//! This is the Rust port of the former `certification_campaign.sh`. The
//! shell script is now a thin launcher; argument/plan validation, corpus and
//! TPTP-root resolution from `run_meta.txt`, subprocess staging, and atomic
//! archiving live here so they are unit-testable. `casc.sh` remains the
//! search executor (system adapters, timeout/memory supervision) and is
//! invoked as a subprocess, as is the `audit_casc_proofs` binary.

use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use clap::Args;

use super::bench;

type ToolResult<T> = Result<T, Box<dyn Error>>;

/// Usage/configuration failure in a certification campaign. The CLI maps
/// this to exit code 2, matching the former shell script.
#[derive(Debug)]
pub struct CampaignUsageError(pub String);

impl fmt::Display for CampaignUsageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Error for CampaignUsageError {}

fn usage(message: impl Into<String>) -> CampaignUsageError {
    CampaignUsageError(message.into())
}

#[derive(Args, Debug)]
pub struct CertificationCampaignArgs {
    /// Arguments are parsed with the same grammar the shell script used:
    /// recognised flags are consumed here, everything else is forwarded to
    /// `casc.sh` verbatim and in order.
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    pub args: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ArchiveFormat {
    #[default]
    TarBz2,
    TarGz,
}

impl ArchiveFormat {
    fn suffix(self) -> &'static str {
        match self {
            Self::TarBz2 => ".tar.bz2",
            Self::TarGz => ".tar.gz",
        }
    }

    fn tar_create_flag(self) -> &'static str {
        match self {
            Self::TarBz2 => "-cjf",
            Self::TarGz => "-czf",
        }
    }
}

/// Environment inputs the shell script read directly.
#[derive(Debug, Default, Clone)]
pub struct CampaignEnv {
    pub workers: Option<String>,
    pub shared_pool_interval: Option<String>,
    pub hardware: Option<String>,
    pub portfolio: Option<String>,
    pub schedule: Option<String>,
    pub eps_certify: Option<String>,
}

impl CampaignEnv {
    pub fn from_env() -> Self {
        Self {
            workers: std::env::var("MRS_WORKERS").ok(),
            shared_pool_interval: std::env::var("MRS_SHARED_POOL_INTERVAL").ok(),
            hardware: std::env::var("MRS_HARDWARE").ok(),
            portfolio: std::env::var("MRS_PORTFOLIO").ok(),
            schedule: std::env::var("MRS_SCHEDULE").ok(),
            eps_certify: std::env::var("MRS_EPS_CERTIFY").ok(),
        }
    }

    /// Mirrors `${MRS_EPS_CERTIFY:-1}`: unset or empty enables certification.
    pub fn eps_certify_enabled(&self) -> bool {
        match &self.eps_certify {
            None => true,
            Some(value) => value.is_empty() || value != "0",
        }
    }
}

/// Validated campaign plan produced by [`parse_campaign_args`].
#[derive(Debug, Clone)]
pub struct CampaignPlan {
    pub edition: String,
    pub output: Option<PathBuf>,
    pub audit_only: Option<PathBuf>,
    pub subset: Option<PathBuf>,
    pub archive_format: ArchiveFormat,
    /// Arguments forwarded to `casc.sh`, in order.
    pub casc_args: Vec<String>,
    /// Divisions in effect after edition defaults (used to validate an
    /// explicit portfolio against the EPS worker reservation).
    pub effective_divisions: Vec<String>,
    pub workers: usize,
    pub shared_pool_interval: u64,
    pub hardware: String,
    pub portfolio: Option<String>,
}

fn value_after<'a>(
    args: &'a [String],
    i: usize,
    display: &str,
) -> Result<&'a String, CampaignUsageError> {
    args.get(i + 1)
        .ok_or_else(|| usage(format!("campaign: {display} requires a value")))
}

fn is_positive_int(text: &str) -> bool {
    !text.is_empty() && text.as_bytes()[0] != b'0' && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_non_negative_int(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Validate `1,2,…,15` portfolio syntax exactly as the shell regex
/// `^([1-9]|1[0-5])(,([1-9]|1[0-5]))*$` did, returning the strategy count.
fn parse_portfolio(text: &str) -> Result<usize, CampaignUsageError> {
    let mut count = 0;
    for token in text.split(',') {
        count += 1;
        let valid = is_positive_int(token)
            && token
                .parse::<usize>()
                .is_ok_and(|value| (1..=15).contains(&value));
        if !valid {
            return Err(usage(
                "campaign: portfolio must be comma-separated strategy IDs in 1..15".to_string(),
            ));
        }
    }
    Ok(count)
}

/// Parse and validate campaign arguments. Pure: environment is passed in so
/// the validation matrix is unit-testable without touching process env.
pub fn parse_campaign_args(
    args: &[String],
    env: &CampaignEnv,
) -> Result<CampaignPlan, CampaignUsageError> {
    let mut edition = "casc-30".to_string();
    let mut output: Option<PathBuf> = None;
    let mut audit_only: Option<PathBuf> = None;
    let mut subset: Option<PathBuf> = None;
    let mut archive_format = ArchiveFormat::default();
    let mut portfolio_arg: Option<String> = None;
    let mut divisions_arg: Option<String> = None;
    let mut systems_explicit = false;
    let mut schedule_explicit = false;
    let mut casc_times_explicit = false;
    let mut global_time_explicit = false;
    let systems_value: Option<String> = None;
    let mut casc_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        match arg.as_str() {
            "--output" => {
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| usage("campaign: --output requires a directory".to_string()))?;
                output = Some(PathBuf::from(value));
                casc_args.push("--output".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--audit-only" => {
                let value = value_after(args, i, "--audit-only")?;
                audit_only = Some(PathBuf::from(value));
                i += 2;
            }
            "--archive-format" => {
                let value = value_after(args, i, "--archive-format")?;
                archive_format = match value.as_str() {
                    "tar.bz2" => ArchiveFormat::TarBz2,
                    "tar.gz" => ArchiveFormat::TarGz,
                    _ => {
                        return Err(usage(
                            "campaign: --archive-format must be tar.bz2 or tar.gz".to_string(),
                        ));
                    }
                };
                i += 2;
            }
            "--portfolio" => {
                let value = value_after(args, i, "--portfolio")?;
                if value.is_empty() {
                    return Err(usage(
                        "campaign: --portfolio requires strategy IDs".to_string(),
                    ));
                }
                if portfolio_arg.is_some() {
                    return Err(usage(
                        "campaign: --portfolio may be specified only once".to_string(),
                    ));
                }
                portfolio_arg = Some(value.clone());
                i += 2;
            }
            "--systems" => {
                let value = value_after(args, i, "--systems")?;
                systems_explicit = true;
                casc_args.push("--systems".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--schedule" => {
                let value = value_after(args, i, "--schedule")?;
                schedule_explicit = true;
                casc_args.push("--schedule".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--casc-times" => {
                casc_times_explicit = true;
                casc_args.push("--casc-times".into());
                i += 1;
            }
            "--time" => {
                let value = value_after(args, i, "--time")?;
                global_time_explicit = true;
                casc_args.push("--time".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--edition" => {
                let value = value_after(args, i, "--edition")?;
                edition = value.clone();
                casc_args.push("--edition".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--divisions" => {
                let value = value_after(args, i, "--divisions")?;
                divisions_arg = Some(value.clone());
                casc_args.push("--divisions".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--subset" => {
                let value = value_after(args, i, "--subset")?;
                subset = Some(PathBuf::from(value));
                casc_args.push("--subset".into());
                casc_args.push(value.clone());
                i += 2;
            }
            "--subset-list-out" | "--manifest-out" => {
                let value = value_after(args, i, arg)?;
                casc_args.push(arg.clone());
                casc_args.push(value.clone());
                i += 2;
            }
            _ if arg.starts_with("--time-") => {
                let value = value_after(args, i, arg)?;
                casc_args.push(arg.clone());
                casc_args.push(value.clone());
                i += 2;
            }
            _ => {
                casc_args.push(arg.clone());
                i += 1;
            }
        }
    }
    let _ = systems_value;

    if output.is_none() && audit_only.is_none() {
        return Err(usage("campaign: --output DIR is required".to_string()));
    }

    let env_portfolio = env.portfolio.as_deref().filter(|value| !value.is_empty());
    let env_schedule = env.schedule.as_deref().filter(|value| !value.is_empty());
    let custom_routing = portfolio_arg.is_some()
        || env_portfolio.is_some()
        || schedule_explicit
        || env_schedule.is_some();

    let mut explicit_systems: Option<String> = None;
    // Recover the explicit --systems value from casc_args, mirroring the
    // shell which recorded it during the scan (the last occurrence wins).
    if systems_explicit {
        let mut iter = casc_args.iter();
        while let Some(arg) = iter.next() {
            if arg == "--systems" {
                explicit_systems = iter.next().cloned();
            }
        }
        if custom_routing
            && audit_only.is_none()
            && !explicit_systems
                .as_deref()
                .is_some_and(|systems| systems.to_lowercase().split(',').any(|name| name == "mrs"))
        {
            return Err(usage(
                "campaign: --schedule/--portfolio overrides require --systems mrs; mrs-starexec always uses --auto-schedule"
                    .to_string(),
            ));
        }
    }

    if audit_only.is_none() {
        if !systems_explicit {
            let systems = if custom_routing {
                println!(
                    "campaign: custom schedule/portfolio requested; using local --systems mrs"
                );
                println!(
                    "campaign: this search is a portfolio experiment, not the competition entry point"
                );
                "mrs"
            } else {
                println!(
                    "campaign: defaulting to the competition entry point (--systems mrs-starexec)"
                );
                "mrs-starexec"
            };
            casc_args.push("--systems".into());
            casc_args.push(systems.into());
        }
        if !casc_times_explicit && !global_time_explicit {
            casc_args.push("--casc-times".into());
            println!("campaign: defaulting to per-edition CASC time limits");
        }
    }

    let effective_divisions: Vec<String> = match &divisions_arg {
        Some(divisions) => divisions.split(',').map(str::to_string).collect(),
        None => match edition.as_str() {
            "casc-j12" => "tne,teq,tfi,tfe,tfn,fne,feq,ueq,slh,icu",
            "casc-29" => "tne,teq,tfi,tfe,tfn,fne,feq,fnn,fnq,ueq,slh",
            _ => "fne,feq,epu,eps,ueq,icu",
        }
        .split(',')
        .map(str::to_string)
        .collect(),
    };

    // Resolve the worker/portfolio configuration before starting the
    // expensive search. Audit-only runs do not search, so their result must
    // not depend on the caller's prover environment.
    let mut workers = 8usize;
    let mut shared_pool_interval = 0u64;
    let mut hardware = "casc".to_string();
    let mut portfolio: Option<String> = None;
    if audit_only.is_none() {
        let workers_text = env.workers.clone().unwrap_or_else(|| "8".into());
        if !is_positive_int(&workers_text) {
            return Err(usage(
                "campaign: MRS_WORKERS must be a positive integer".to_string(),
            ));
        }
        workers = workers_text
            .parse()
            .map_err(|_| usage("campaign: MRS_WORKERS must be a positive integer".to_string()))?;
        let shared_text = env
            .shared_pool_interval
            .clone()
            .unwrap_or_else(|| "0".into());
        if !is_non_negative_int(&shared_text) {
            return Err(usage(
                "campaign: MRS_SHARED_POOL_INTERVAL must be a non-negative integer".to_string(),
            ));
        }
        shared_pool_interval = shared_text.parse().map_err(|_| {
            usage("campaign: MRS_SHARED_POOL_INTERVAL must be a non-negative integer".to_string())
        })?;
        hardware = env
            .hardware
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "casc".into());

        portfolio = portfolio_arg.or_else(|| env_portfolio.map(str::to_string));
        if let Some(portfolio_text) = &portfolio {
            let count = parse_portfolio(portfolio_text)?;
            let mut expected_workers = workers;
            let mut has_eps = false;
            if env.eps_certify_enabled() {
                let mut has_other = false;
                for division in &effective_divisions {
                    if division.is_empty() {
                        continue;
                    } else if division.eq_ignore_ascii_case("eps") {
                        has_eps = true;
                    } else {
                        has_other = true;
                    }
                }
                if has_eps {
                    if workers < 2 {
                        return Err(usage(
                            "campaign: EPS certification requires MRS_WORKERS >= 2".to_string(),
                        ));
                    }
                    if has_other {
                        return Err(usage(
                            "campaign: one explicit portfolio cannot cover EPS and non-EPS divisions while EPS certification is enabled (EPS uses MRS_WORKERS-1 portfolio workers; other divisions use MRS_WORKERS); split the campaign by division"
                                .to_string(),
                        ));
                    }
                    expected_workers = workers - 1;
                }
            }
            if count != expected_workers {
                let message = if has_eps {
                    format!(
                        "campaign: EPS reserves one of MRS_WORKERS={workers} for certification; its portfolio needs {expected_workers} strategies, got {count}"
                    )
                } else {
                    format!(
                        "campaign: portfolio has {count} strategies but the selected worker count requires {expected_workers}"
                    )
                };
                return Err(usage(message));
            }
        }
    }

    Ok(CampaignPlan {
        edition,
        output,
        audit_only,
        subset,
        archive_format,
        casc_args,
        effective_divisions,
        workers,
        shared_pool_interval,
        hardware,
        portfolio,
    })
}

/// Read the first `key=value` line from `run_meta.txt`, mirroring the
/// shell's `sed -n 's/^key=//p' | head -1` extraction.
pub fn read_run_meta_value(run_dir: &Path, key: &str) -> Option<String> {
    let metadata = fs::read_to_string(run_dir.join("run_meta.txt")).ok()?;
    let prefix = format!("{key}=");
    metadata
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(str::to_string)
}

fn absolutize(path: &Path, cwd: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    }
}

/// Corpus resolution: the run's recorded `problems_dir` wins when it still
/// exists, then `CASC_PROBLEMS_ROOT`, then `problems/<edition>` under the
/// benchmark tree.
pub fn resolve_problems_dir(
    run_meta_value: Option<String>,
    env_root: Option<String>,
    fallback: &Path,
    cwd: &Path,
) -> PathBuf {
    if let Some(value) = run_meta_value.filter(|value| !value.is_empty()) {
        let recorded = PathBuf::from(&value);
        if recorded.is_dir() {
            return absolutize(&recorded, cwd);
        }
    }
    match env_root.filter(|value| !value.is_empty()) {
        Some(value) => absolutize(Path::new(&value), cwd),
        None => fallback.to_path_buf(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TptpSource {
    Caller,
    RunMetadata,
    CorpusFallback,
}

impl fmt::Display for TptpSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            TptpSource::Caller => "caller",
            TptpSource::RunMetadata => "run metadata",
            TptpSource::CorpusFallback => "problem corpus fallback",
        };
        write!(f, "{label}")
    }
}

/// TPTP include-root resolution, mirroring the shell precedence: caller
/// `TPTP`, then the run's recorded `tptp_root`, then the problem corpus.
/// A missing caller root is fatal; a missing recorded/fallback root falls
/// back to the corpus, which must itself exist.
pub fn resolve_tptp_root(
    caller: Option<String>,
    run_meta_value: Option<String>,
    problems_dir: &Path,
    cwd: &Path,
) -> Result<(PathBuf, TptpSource), CampaignUsageError> {
    let (value, source) = if let Some(caller) = caller.filter(|value| !value.is_empty()) {
        (PathBuf::from(caller), TptpSource::Caller)
    } else if let Some(recorded) = run_meta_value.filter(|value| !value.is_empty()) {
        (PathBuf::from(recorded), TptpSource::RunMetadata)
    } else {
        (problems_dir.to_path_buf(), TptpSource::CorpusFallback)
    };
    let resolved = absolutize(&value, cwd);
    if resolved.is_dir() {
        let nested = resolved.join("Problems");
        if !resolved.join("Axioms").is_dir() && nested.join("Axioms").is_dir() {
            return Ok((nested, source));
        }
        return Ok((resolved, source));
    }
    if source == TptpSource::Caller {
        return Err(usage(format!(
            "campaign: TPTP root '{}' from the caller does not exist.",
            resolved.display()
        )));
    }
    eprintln!(
        "campaign: {source} TPTP root '{}' is unavailable; falling back to {}",
        resolved.display(),
        problems_dir.display()
    );
    if problems_dir.is_dir() {
        let nested = problems_dir.join("Problems");
        let fallback = if !problems_dir.join("Axioms").is_dir() && nested.join("Axioms").is_dir() {
            nested
        } else {
            problems_dir.to_path_buf()
        };
        Ok((fallback, TptpSource::CorpusFallback))
    } else {
        Err(usage(
            "campaign: no usable TPTP include root; set TPTP or provide an accessible run tptp_root"
                .to_string(),
        ))
    }
}

fn contains_problem_file(root: &Path) -> bool {
    let mut stack: VecDeque<PathBuf> = VecDeque::new();
    stack.push_back(root.to_path_buf());
    while let Some(dir) = stack.pop_front() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "p") && path.is_file() {
                return true;
            }
            if path.is_dir() {
                stack.push_back(path);
            }
        }
    }
    false
}

fn command_exists(program: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(metadata) = fs::metadata(&candidate)
                    && metadata.permissions().mode() & 0o111 != 0
                {
                    return true;
                }
            }
            #[cfg(not(unix))]
            {
                return true;
            }
        }
    }
    false
}

fn run_checked(command: &mut Command, description: &str) -> ToolResult<()> {
    let status = command.status().map_err(|error| {
        Box::<dyn Error>::from(format!("campaign: failed to launch {description}: {error}"))
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(Box::<dyn Error>::from(format!(
            "campaign: {description} failed with status {status}"
        )))
    }
}

/// Archive `run_dir` as its sibling `<run_dir>.tar.bz2`, staged through a
/// temporary sibling file and renamed atomically so an interrupted
/// compression cannot leave a plausible partial archive.
fn archive_run(run_dir: &Path, format: ArchiveFormat) -> Result<PathBuf, CampaignUsageError> {
    let parent = run_dir
        .parent()
        .ok_or_else(|| usage("campaign: run directory has no parent".to_string()))?;
    let name = run_dir
        .file_name()
        .ok_or_else(|| usage("campaign: run directory has no name".to_string()))?;
    let archive = PathBuf::from(format!("{}{}", run_dir.display(), format.suffix()));
    let archive_name = archive
        .file_name()
        .ok_or_else(|| usage("campaign: archive path has no file name".to_string()))?
        .to_string_lossy()
        .into_owned();
    let pid = std::process::id();
    let mut tmp: Option<PathBuf> = None;
    for attempt in 0..100u32 {
        let candidate = parent.join(format!("{archive_name}.tmp.{pid}.{attempt}"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => {
                tmp = Some(candidate);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(usage(format!(
                    "campaign: could not create temporary archive beside {}: {error}",
                    archive.display()
                )));
            }
        }
    }
    let tmp = tmp.ok_or_else(|| {
        usage(format!(
            "campaign: could not create temporary archive beside {}",
            archive.display()
        ))
    })?;
    let status = Command::new("tar")
        .arg(format.tar_create_flag())
        .arg(&tmp)
        .arg("-C")
        .arg(parent)
        .arg(name)
        .status();
    match status {
        Ok(status) if status.success() => {}
        _ => {
            let _ = fs::remove_file(&tmp);
            return Err(usage(format!(
                "campaign: failed to create archive {}",
                archive.display()
            )));
        }
    }
    if let Err(error) = fs::rename(&tmp, &archive) {
        let _ = fs::remove_file(&tmp);
        return Err(usage(format!(
            "campaign: failed to publish archive {}: {error}",
            archive.display()
        )));
    }
    Ok(archive)
}

pub fn run_certification_campaign(args: CertificationCampaignArgs) -> ToolResult<()> {
    let env = CampaignEnv::from_env();
    let plan = parse_campaign_args(&args.args, &env).map_err(Box::<dyn Error>::from)?;

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .join("../..")
        .canonicalize()
        .unwrap_or(manifest_dir.join("../.."));
    let script_dir = root.join("crates/mrs-bench");
    let cwd = std::env::current_dir()?;

    if !command_exists("tar") {
        return Err(Box::<dyn Error>::from(usage(
            "campaign: tar is required to archive the run".to_string(),
        )));
    }

    // Build the competition binary and both strict-audit executables before the campaign.
    // Building only when a binary is *missing* is not enough: stale
    // executables silently measure yesterday's prover or checker.
    if plan.audit_only.is_none() {
        run_checked(
            Command::new("cargo")
                .current_dir(&root)
                .args(["build", "--release", "--bin", "mrs"]),
            "cargo build --release --bin mrs",
        )?;
    }
    let proover_bin = root.join("target/release/mrs-proover");
    run_checked(
        Command::new("cargo").current_dir(&root).args([
            "build",
            "--release",
            "-p",
            "mrs-proover",
            "--bin",
            "mrs-proover",
        ]),
        "cargo build --release -p mrs-proover --bin mrs-proover",
    )?;
    if !proover_bin.is_file() {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: {} not built",
            proover_bin.display()
        ))));
    }
    let audit_bin = root.join("target/release/audit_casc_proofs");
    run_checked(
        Command::new("cargo").current_dir(&root).args([
            "build",
            "--release",
            "-p",
            "mrs-bench",
            "--bin",
            "audit_casc_proofs",
        ]),
        "cargo build --release -p mrs-bench --bin audit_casc_proofs",
    )?;
    if !audit_bin.is_file() {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: {} not built",
            audit_bin.display()
        ))));
    }

    let run_dir: PathBuf = if let Some(audit_only) = &plan.audit_only {
        println!("audit-only: search skipped, auditing the archived run in place");
        absolutize(audit_only, &cwd)
    } else {
        // The binary defaults to strict self-check; MRS_SELF_CHECK=0 (which
        // invoke.sh translates to --no-self-check) selects raw emission.
        println!("== phase 1/2: search ==");
        let mut command = Command::new("bash");
        command
            .current_dir(&root)
            .arg(script_dir.join("casc.sh"))
            .args(&plan.casc_args)
            .env("MRS_WORKERS", plan.workers.to_string())
            .env(
                "MRS_SHARED_POOL_INTERVAL",
                plan.shared_pool_interval.to_string(),
            )
            .env("MRS_HARDWARE", &plan.hardware);
        if let Some(portfolio) = &plan.portfolio {
            command.env("MRS_PORTFOLIO", portfolio);
        }
        run_checked(&mut command, "casc.sh search phase")?;

        let output = plan
            .output
            .as_ref()
            .expect("output is required when not audit-only");
        let under_root = root.join(output);
        let chosen = if under_root.is_dir() {
            under_root
        } else {
            output.clone()
        };
        absolutize(&chosen, &cwd)
    };
    println!("run directory: {}", run_dir.display());
    if !run_dir.join("run.csv").is_file() {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: no run.csv at {}",
            run_dir.join("run.csv").display()
        ))));
    }
    let run_dir = run_dir.canonicalize().unwrap_or(run_dir);

    if plan.audit_only.is_some() {
        println!("== strict-kernel audit of the archived proofs ==");
    } else {
        println!("== phase 2/2: strict-kernel audit of the archived proofs ==");
    }

    // Resolve the corpus the same way casc.sh does (CASC_PROBLEMS_ROOT, else
    // problems/<edition>), preferring the run's own record over both: it is
    // what phase 1 provably used.
    let fallback_problems = script_dir.join("problems").join(&plan.edition);
    let problems_dir = resolve_problems_dir(
        read_run_meta_value(&run_dir, "problems_dir"),
        std::env::var("CASC_PROBLEMS_ROOT").ok(),
        &fallback_problems,
        &cwd,
    );

    // Carry the phase-1 TPTP root forward from run metadata, allow an
    // explicit caller override, and finally fall back to the corpus.
    let (tptp_root, tptp_source) = resolve_tptp_root(
        std::env::var("TPTP").ok(),
        read_run_meta_value(&run_dir, "tptp_root"),
        &problems_dir,
        &cwd,
    )
    .map_err(Box::<dyn Error>::from)?;
    println!("audit TPTP root: {} ({tptp_source})", tptp_root.display());

    let mut subset = plan.subset.clone();
    if subset.is_some() && run_dir.join("subset_resolved.txt").is_file() {
        subset = Some(run_dir.join("subset_resolved.txt"));
    }
    if let Some(subset_path) = &subset
        && !subset_path.is_file()
    {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: subset file does not exist: {}",
            subset_path.display()
        ))));
    }
    let subset = subset.map(|path| absolutize(&path, &cwd));

    let cert_out = match std::env::var("CERT_OUT")
        .ok()
        .filter(|value| !value.is_empty())
    {
        Some(value) => absolutize(Path::new(&value), &cwd),
        None => run_dir.join("certification"),
    };

    // An audit that cannot see the problems would report every proof as
    // unknown, or nothing at all. Refuse to start rather than produce a
    // coverage number.
    if !problems_dir.is_dir() {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: problems root '{}' does not exist. Use the run's recorded corpus root, --edition, or CASC_PROBLEMS_ROOT.",
            problems_dir.display()
        ))));
    }
    if !contains_problem_file(&problems_dir) {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: no .p files under '{}'; refusing to audit proofs against an empty corpus.",
            problems_dir.display()
        ))));
    }
    println!("audit problems root: {}", problems_dir.display());

    let strict_time = std::env::var("CERT_STRICT_TIME")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "240".into());
    let jobs = std::env::var("CERT_JOBS")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "4".into());
    let mut audit_command = Command::new(&audit_bin);
    audit_command
        .arg("--run")
        .arg(&run_dir)
        .arg("--problems-dir")
        .arg(&problems_dir);
    if let Some(subset_path) = &subset {
        audit_command.arg("--subset").arg(subset_path);
    }
    audit_command
        .args([
            "--checks",
            "strict",
            "--strict-time",
            &strict_time,
            "--jobs",
            &jobs,
        ])
        .arg("--output")
        .arg(&cert_out)
        .arg("--force")
        .env("TPTP", &tptp_root)
        .stdin(Stdio::null());
    run_checked(&mut audit_command, "audit_casc_proofs")?;

    let report = cert_out.join("audit.csv");
    if !report.is_file() {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: no audit report at {}",
            report.display()
        ))));
    }
    let report_text = fs::read_to_string(&report).unwrap_or_default();
    if report_text.contains("load error: cannot read problem file") {
        return Err(Box::<dyn Error>::from(usage(format!(
            "campaign: strict audit could not load one or more problem/include files using TPTP='{}'. Audit details are in {}; set TPTP to the matching complete source root and rerun --audit-only.",
            tptp_root.display(),
            report.display()
        ))));
    }

    println!("== outcome ==");
    bench::summarize_certification(bench::CertificationSummaryArgs::new(
        report,
        run_dir.join("run_meta.txt"),
    ))?;

    let archive = archive_run(&run_dir, plan.archive_format).map_err(Box::<dyn Error>::from)?;
    println!("archive: {}", archive.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "mrs-campaign-test-{}-{tag}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| part.to_string()).collect()
    }

    #[test]
    fn tar_gz_archive_format_is_selected_without_forwarding_to_casc() {
        let plan = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--subset",
                "subset.list",
                "--archive-format",
                "tar.gz",
            ]),
            &CampaignEnv::default(),
        )
        .expect("tar.gz campaign plan");
        assert_eq!(plan.archive_format, ArchiveFormat::TarGz);
        assert!(
            plan.casc_args
                .windows(2)
                .any(|pair| pair == ["--subset", "subset.list"])
        );
        assert!(!plan.casc_args.iter().any(|arg| arg == "--archive-format"));
    }

    #[test]
    fn tar_gz_archive_is_a_readable_tarball() {
        let parent = temp_dir("tar-gz");
        let run_dir = parent.join("run");
        fs::create_dir_all(&run_dir).expect("run directory");
        fs::write(run_dir.join("artifact.txt"), "campaign artifact").expect("artifact");

        let archive = archive_run(&run_dir, ArchiveFormat::TarGz).expect("archive");
        assert_eq!(archive, parent.join("run.tar.gz"));
        let listing = Command::new("tar")
            .arg("-tzf")
            .arg(&archive)
            .output()
            .expect("list gzip tarball");
        assert!(listing.status.success());
        assert!(String::from_utf8_lossy(&listing.stdout).contains("run/artifact.txt"));

        fs::remove_dir_all(parent).expect("remove archive fixture");
    }

    #[test]
    fn output_is_required_without_audit_only() {
        let error = parse_campaign_args(&argv(&["--edition", "casc-30"]), &CampaignEnv::default())
            .expect_err("missing output must fail");
        assert!(error.0.contains("--output DIR is required"), "{error}");
    }

    #[test]
    fn audit_only_needs_no_output_and_forwards_nothing() {
        let plan = parse_campaign_args(
            &argv(&["--audit-only", "some/run", "--jobs", "2"]),
            &CampaignEnv::default(),
        )
        .expect("audit-only plan");
        assert_eq!(plan.audit_only, Some(PathBuf::from("some/run")));
        assert_eq!(plan.archive_format, ArchiveFormat::TarBz2);
        assert!(plan.casc_args.contains(&"--jobs".to_string()));
        assert!(!plan.casc_args.iter().any(|arg| arg == "--audit-only"));
    }

    #[test]
    fn archive_format_rejects_unknown_values() {
        let error = parse_campaign_args(
            &argv(&["--output", "out", "--archive-format", "zip"]),
            &CampaignEnv::default(),
        )
        .expect_err("unsupported archive format must fail");
        assert!(error.0.contains("must be tar.bz2 or tar.gz"), "{error}");
    }

    #[test]
    fn portfolio_may_be_specified_only_once() {
        let error = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--portfolio",
                "1,2",
                "--portfolio",
                "3,4",
            ]),
            &CampaignEnv::default(),
        )
        .expect_err("duplicate portfolio must fail");
        assert!(error.0.contains("specified only once"), "{error}");
    }

    #[test]
    fn default_systems_and_casc_times_are_appended() {
        let plan = parse_campaign_args(
            &argv(&["--output", "out", "--divisions", "fne"]),
            &CampaignEnv::default(),
        )
        .expect("default plan");
        assert!(
            plan.casc_args
                .windows(2)
                .any(|w| w == ["--systems", "mrs-starexec"])
        );
        assert!(plan.casc_args.contains(&"--casc-times".to_string()));
    }

    #[test]
    fn explicit_time_suppresses_casc_times_default() {
        let plan = parse_campaign_args(
            &argv(&["--output", "out", "--time", "30"]),
            &CampaignEnv::default(),
        )
        .expect("explicit time plan");
        assert!(!plan.casc_args.contains(&"--casc-times".to_string()));
    }

    #[test]
    fn custom_portfolio_defaults_to_local_mrs_system() {
        let env = CampaignEnv {
            workers: Some("2".into()),
            ..CampaignEnv::default()
        };
        let plan = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "fne",
                "--portfolio",
                "1,2",
            ]),
            &env,
        )
        .expect("portfolio plan");
        assert!(plan.casc_args.windows(2).any(|w| w == ["--systems", "mrs"]));
    }

    #[test]
    fn custom_routing_rejects_explicit_starexec_system() {
        let error = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--systems",
                "mrs-starexec",
                "--portfolio",
                "1",
            ]),
            &CampaignEnv::default(),
        )
        .expect_err("starexec with portfolio must fail");
        assert!(error.0.contains("--systems mrs"), "{error}");
    }

    #[test]
    fn portfolio_must_match_worker_count() {
        let env = CampaignEnv {
            workers: Some("2".into()),
            ..CampaignEnv::default()
        };
        let error = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "fne",
                "--portfolio",
                "1,2,3",
            ]),
            &env,
        )
        .expect_err("worker mismatch must fail");
        assert!(error.0.contains("requires 2"), "{error}");
    }

    #[test]
    fn portfolio_rejects_bad_strategy_ids() {
        let error = parse_campaign_args(
            &argv(&["--output", "out", "--portfolio", "1,16"]),
            &CampaignEnv::default(),
        )
        .expect_err("bad strategy id must fail");
        assert!(error.0.contains("strategy IDs in 1..15"), "{error}");
    }

    #[test]
    fn eps_portfolio_reserves_one_worker() {
        let ok = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "eps",
                "--portfolio",
                "1,2,3,4,5,6,7",
            ]),
            &CampaignEnv::default(),
        );
        assert!(ok.is_ok(), "{ok:?}");

        let error = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "eps",
                "--portfolio",
                "1,2,3,4,5,6,7,8",
            ]),
            &CampaignEnv::default(),
        )
        .expect_err("eight EPS portfolio ids must fail");
        assert!(error.0.contains("reserves one of MRS_WORKERS=8"), "{error}");
    }

    #[test]
    fn eps_mixed_with_other_divisions_is_rejected() {
        let error = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "eps,fne",
                "--portfolio",
                "1,2,3,4,5,6,7",
            ]),
            &CampaignEnv::default(),
        )
        .expect_err("mixed EPS portfolio must fail");
        assert!(error.0.contains("cannot cover EPS and non-EPS"), "{error}");
    }

    #[test]
    fn eps_certify_disabled_uses_full_worker_count() {
        let env = CampaignEnv {
            eps_certify: Some("0".into()),
            ..CampaignEnv::default()
        };
        let plan = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--divisions",
                "eps",
                "--portfolio",
                "1,2,3,4,5,6,7,8",
            ]),
            &env,
        );
        assert!(plan.is_ok(), "{plan:?}");
    }

    #[test]
    fn historical_default_divisions_differ_from_casc30() {
        let j12 = parse_campaign_args(
            &argv(&["--output", "out", "--edition", "casc-j12"]),
            &CampaignEnv::default(),
        )
        .expect("j12 plan");
        assert!(j12.effective_divisions.contains(&"tne".to_string()));
        assert!(!j12.effective_divisions.contains(&"eps".to_string()));

        let casc29 = parse_campaign_args(
            &argv(&["--output", "out", "--edition", "casc-29"]),
            &CampaignEnv::default(),
        )
        .expect("casc-29 plan");
        assert_eq!(casc29.effective_divisions.len(), 11);
        assert!(casc29.effective_divisions.contains(&"fnn".to_string()));
        assert!(casc29.effective_divisions.contains(&"fnq".to_string()));
        assert!(!casc29.effective_divisions.contains(&"eps".to_string()));

        let casc30 = parse_campaign_args(&argv(&["--output", "out"]), &CampaignEnv::default())
            .expect("casc-30 plan");
        assert!(casc30.effective_divisions.contains(&"eps".to_string()));
    }

    #[test]
    fn unknown_flags_are_forwarded_verbatim() {
        let plan = parse_campaign_args(
            &argv(&[
                "--output",
                "out",
                "--jobs",
                "2",
                "--time-feq",
                "240",
                "--bogus",
                "x",
            ]),
            &CampaignEnv::default(),
        )
        .expect("forwarding plan");
        for expected in ["--jobs", "2", "--time-feq", "240", "--bogus", "x"] {
            assert!(plan.casc_args.contains(&expected.to_string()), "{expected}");
        }
    }

    #[test]
    fn missing_flag_value_is_an_error() {
        let error = parse_campaign_args(&argv(&["--output"]), &CampaignEnv::default())
            .expect_err("missing value must fail");
        assert!(error.0.contains("--output requires a directory"), "{error}");
    }

    #[test]
    fn run_meta_value_reads_first_match() {
        let dir = temp_dir("meta");
        fs::write(
            dir.join("run_meta.txt"),
            "problems_dir=/first\ntptp_root=/tptp\nproblems_dir=/second\n",
        )
        .expect("write meta");
        assert_eq!(
            read_run_meta_value(&dir, "problems_dir").as_deref(),
            Some("/first")
        );
        assert_eq!(
            read_run_meta_value(&dir, "tptp_root").as_deref(),
            Some("/tptp")
        );
        assert_eq!(read_run_meta_value(&dir, "missing"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn problems_dir_precedence_run_meta_then_env_then_fallback() {
        let recorded = temp_dir("recorded");
        let env_root = temp_dir("envroot");
        let fallback = temp_dir("fallback");
        let cwd = temp_dir("cwd");

        let resolved = resolve_problems_dir(
            Some(recorded.to_string_lossy().into_owned()),
            Some(env_root.to_string_lossy().into_owned()),
            &fallback,
            &cwd,
        );
        assert_eq!(resolved, recorded);

        // Recorded root no longer exists: env wins over fallback.
        let missing = cwd.join("does-not-exist");
        let resolved = resolve_problems_dir(
            Some(missing.to_string_lossy().into_owned()),
            Some(env_root.to_string_lossy().into_owned()),
            &fallback,
            &cwd,
        );
        assert_eq!(resolved, env_root);

        let resolved = resolve_problems_dir(None, None, &fallback, &cwd);
        assert_eq!(resolved, fallback);

        let _ = fs::remove_dir_all(&recorded);
        let _ = fs::remove_dir_all(&env_root);
        let _ = fs::remove_dir_all(&fallback);
        let _ = fs::remove_dir_all(&cwd);
    }

    #[test]
    fn tptp_root_precedence_and_fallbacks() {
        let caller_root = temp_dir("caller");
        let recorded_root = temp_dir("recorded-tptp");
        let corpus = temp_dir("corpus");
        let cwd = temp_dir("cwd2");

        // Caller wins when it exists.
        let (resolved, source) = resolve_tptp_root(
            Some(caller_root.to_string_lossy().into_owned()),
            Some(recorded_root.to_string_lossy().into_owned()),
            &corpus,
            &cwd,
        )
        .expect("caller root");
        assert_eq!(resolved, caller_root);
        assert_eq!(source, TptpSource::Caller);

        // Recorded root wins over the corpus.
        let (resolved, source) = resolve_tptp_root(
            None,
            Some(recorded_root.to_string_lossy().into_owned()),
            &corpus,
            &cwd,
        )
        .expect("recorded root");
        assert_eq!(resolved, recorded_root);
        assert_eq!(source, TptpSource::RunMetadata);

        // Missing recorded root falls back to the corpus.
        let missing = cwd.join("nope");
        let (resolved, source) = resolve_tptp_root(
            None,
            Some(missing.to_string_lossy().into_owned()),
            &corpus,
            &cwd,
        )
        .expect("corpus fallback");
        assert_eq!(resolved, corpus);
        assert_eq!(source, TptpSource::CorpusFallback);

        // Historical archives may bundle Axioms/ under Problems/.
        let nested = corpus.join("Problems").join("Axioms");
        fs::create_dir_all(&nested).expect("nested axioms");
        let (resolved, source) =
            resolve_tptp_root(None, None, &corpus, &cwd).expect("nested corpus fallback");
        assert_eq!(resolved, corpus.join("Problems"));
        assert_eq!(source, TptpSource::CorpusFallback);

        // Missing caller root is fatal.
        let error = resolve_tptp_root(
            Some(missing.to_string_lossy().into_owned()),
            Some(recorded_root.to_string_lossy().into_owned()),
            &corpus,
            &cwd,
        )
        .expect_err("caller root must exist");
        assert!(
            error.0.contains("from the caller does not exist"),
            "{error}"
        );

        let _ = fs::remove_dir_all(&caller_root);
        let _ = fs::remove_dir_all(&recorded_root);
        let _ = fs::remove_dir_all(&corpus);
        let _ = fs::remove_dir_all(&cwd);
    }
}
