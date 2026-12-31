//! Replay archived CASC prover output through independently selectable proof
//! verification policies. This tool never invokes MRS: it consumes the raw
//! stdout archived by `casc.sh` and runs one or more checks on that artifact.

use mrs_proof_kernel::model::ModelEvaluation;
use rayon::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use wait_timeout::ChildExt;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Check {
    Strict,
    Mrs,
    Ladder,
}

impl Check {
    fn as_str(self) -> &'static str {
        match self {
            Self::Strict => "strict",
            Self::Mrs => "mrs",
            Self::Ladder => "ladder",
        }
    }
}

#[derive(Clone, Debug)]
struct Checks {
    strict: bool,
    mrs: bool,
    ladder: bool,
}

impl Checks {
    fn all() -> Self {
        Self {
            strict: true,
            mrs: true,
            ladder: true,
        }
    }

    fn contains(&self, check: Check) -> bool {
        match check {
            Check::Strict => self.strict,
            Check::Mrs => self.mrs,
            Check::Ladder => self.ladder,
        }
    }

    fn names(&self) -> String {
        [Check::Strict, Check::Mrs, Check::Ladder]
            .into_iter()
            .filter(|check| self.contains(*check))
            .map(Check::as_str)
            .collect::<Vec<_>>()
            .join(",")
    }
}

#[derive(Clone, Debug)]
struct Args {
    run_csv: PathBuf,
    problems_dir: PathBuf,
    output: PathBuf,
    proover: PathBuf,
    eprover: Option<PathBuf>,
    vampire: Option<PathBuf>,
    checks: Checks,
    strict_time: u64,
    mrs_time: u64,
    ladder_time: u64,
    mrs_workers: usize,
    ladder_workers: usize,
    jobs: usize,
    subset: Option<PathBuf>,
    force: bool,
}

#[derive(Clone, Debug)]
struct RunRow {
    edition: String,
    division: String,
    problem: String,
    system: String,
    timeout: u64,
    generation_status: String,
    generation_detail: String,
    raw_stdout_path: PathBuf,
    raw_stderr_path: PathBuf,
    expected_stdout_sha256: String,
    expected_stderr_sha256: String,
}

#[derive(Clone, Debug, Default)]
struct CheckResult {
    status: String,
    time_s: f64,
    detail: String,
}

impl CheckResult {
    fn not_run() -> Self {
        Self {
            status: "not_run".to_string(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug)]
struct AuditRow {
    edition: String,
    division: String,
    problem: String,
    system: String,
    timeout: u64,
    raw_stdout_path: String,
    raw_stderr_path: String,
    raw_stdout_sha256: String,
    raw_stderr_sha256: String,
    proof_path: String,
    proof_sha256: String,
    generation_status: String,
    generation_detail: String,
    strict: CheckResult,
    mrs: CheckResult,
    ladder: CheckResult,
    checks: String,
    audit_time_s: f64,
}

impl AuditRow {
    fn key(&self) -> String {
        row_key(&self.edition, &self.division, &self.problem, &self.system)
    }

    fn from_run(run: &RunRow) -> Self {
        Self {
            edition: run.edition.clone(),
            division: run.division.clone(),
            problem: run.problem.clone(),
            system: run.system.clone(),
            timeout: run.timeout,
            raw_stdout_path: absolute_path(&run.raw_stdout_path)
                .to_string_lossy()
                .into_owned(),
            raw_stderr_path: absolute_path(&run.raw_stderr_path)
                .to_string_lossy()
                .into_owned(),
            raw_stdout_sha256: String::new(),
            raw_stderr_sha256: String::new(),
            proof_path: String::new(),
            proof_sha256: String::new(),
            generation_status: run.generation_status.clone(),
            generation_detail: run.generation_detail.clone(),
            strict: CheckResult::not_run(),
            mrs: CheckResult::not_run(),
            ladder: CheckResult::not_run(),
            checks: String::new(),
            audit_time_s: 0.0,
        }
    }
}

fn main() {
    let args = match parse_args(std::env::args().skip(1).collect()) {
        Ok(args) => args,
        Err(error) => fail(&error),
    };

    if !args.run_csv.is_file() {
        fail(&format!(
            "run CSV does not exist: {}",
            args.run_csv.display()
        ));
    }
    if !args.problems_dir.is_dir() {
        fail(&format!(
            "problems directory does not exist: {}",
            args.problems_dir.display()
        ));
    }
    if !args.proover.is_file() {
        fail(&format!(
            "mrs-proover binary does not exist: {}",
            args.proover.display()
        ));
    }

    let mut runs = load_run_csv(&args.run_csv).unwrap_or_else(|error| fail(&error));
    if let Some(subset_path) = &args.subset {
        let requested = load_subset(subset_path).unwrap_or_else(|error| fail(&error));
        let before = runs.len();
        runs.retain(|run| {
            requested.contains(&run.problem)
                || requested.contains(&format!(
                    "{}/{}",
                    run.division.to_ascii_lowercase(),
                    run.problem
                ))
                || requested.contains(&format!(
                    "{}/{}",
                    run.division.to_ascii_uppercase(),
                    run.problem
                ))
        });
        if runs.is_empty() {
            fail(&format!(
                "subset {} matched no rows in {}",
                subset_path.display(),
                args.run_csv.display()
            ));
        }
        let matched_keys = runs
            .iter()
            .map(|run| format!("{}/{}", run.division.to_ascii_lowercase(), run.problem))
            .collect::<std::collections::HashSet<_>>();
        eprintln!(
            "[audit] subset selected {} of {} run rows ({} distinct problem/division keys)",
            runs.len(),
            before,
            matched_keys.len()
        );
    }
    if runs.is_empty() {
        fail("run CSV contains no benchmark rows");
    }

    fs::create_dir_all(&args.output)
        .unwrap_or_else(|error| fail(&format!("create output directory: {error}")));
    let report_path = args.output.join("audit.csv");
    let identity = audit_identity(&args).unwrap_or_else(|error| fail(&error));
    let identity_path = args.output.join("audit-identity.json");
    if report_path.exists() {
        let previous_identity = fs::read_to_string(&identity_path).unwrap_or_else(|_| {
            fail("existing audit has no identity manifest; use a fresh --output directory")
        });
        if previous_identity != identity {
            fail(
                "audit identity changed (binary, corpus, run or limits); use a fresh --output directory to retain historical verdicts",
            );
        }
    } else {
        fs::write(&identity_path, &identity)
            .unwrap_or_else(|error| fail(&format!("write audit identity: {error}")));
    }
    let previous = if report_path.is_file() {
        load_audit_csv(&report_path).unwrap_or_else(|error| fail(&error))
    } else {
        HashMap::new()
    };

    let jobs = runs
        .iter()
        .map(|run| {
            let mut row = AuditRow::from_run(run);
            if let Some(old) = previous.get(&row.key()) {
                // The raw-artifact hash check below decides whether these
                // cached check results are still usable.
                row.strict = old.strict.clone();
                row.mrs = old.mrs.clone();
                row.ladder = old.ladder.clone();
                row.proof_path = old.proof_path.clone();
                row.proof_sha256 = old.proof_sha256.clone();
                row.raw_stdout_sha256 = old.raw_stdout_sha256.clone();
                row.raw_stderr_sha256 = old.raw_stderr_sha256.clone();
                row.checks = old.checks.clone();
            }
            (run.clone(), row)
        })
        .collect::<Vec<_>>();

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(args.jobs)
        .build()
        .unwrap_or_else(|error| fail(&format!("create audit thread pool: {error}")));
    let mut rows = pool.install(|| {
        jobs.par_iter()
            .map(|(run, row)| audit_one(run, row.clone(), &args))
            .collect::<Vec<_>>()
    });
    rows.sort_by_key(AuditRow::key);

    write_audit_csv(&report_path, &rows).unwrap_or_else(|error| fail(&error));
    let summary_path = args.output.join("audit-summary.txt");
    let summary = render_summary(&rows, &args.checks, &report_path, &summary_path);
    fs::write(&summary_path, &summary)
        .unwrap_or_else(|error| fail(&format!("write {}: {error}", summary_path.display())));
    archive_audit_snapshot(&args.output, &identity).unwrap_or_else(|error| fail(&error));
    print!("{summary}");
}

/// Content-addressed immutable snapshots retain every completed audit, including
/// forced reruns. The mutable top-level CSV remains the resume view.
fn archive_audit_snapshot(output: &Path, identity: &str) -> Result<(), String> {
    let csv = fs::read(output.join("audit.csv")).map_err(|error| error.to_string())?;
    let key = sha256_bytes(&csv);
    let snapshots = output.join("snapshots");
    fs::create_dir_all(&snapshots).map_err(|error| error.to_string())?;
    let destination = snapshots.join(&key);
    if destination.exists() {
        let saved = fs::read(destination.join("audit.csv")).map_err(|error| error.to_string())?;
        let saved_identity = fs::read_to_string(destination.join("audit-identity.json"))
            .map_err(|error| error.to_string())?;
        if saved != csv || saved_identity != identity {
            return Err("audit snapshot identity/content mismatch".into());
        }
        return Ok(());
    }
    // Publish only complete directories. A failed write cannot become evidence.
    let temporary = tempfile::tempdir_in(&snapshots).map_err(|error| error.to_string())?;
    fs::write(temporary.path().join("audit.csv"), csv).map_err(|error| error.to_string())?;
    fs::write(temporary.path().join("audit-identity.json"), identity)
        .map_err(|error| error.to_string())?;
    fs::copy(
        output.join("audit-summary.txt"),
        temporary.path().join("audit-summary.txt"),
    )
    .map_err(|error| error.to_string())?;
    fs::rename(temporary.path(), destination).map_err(|error| error.to_string())?;
    Ok(())
}

/// Hash the complete include tree in stable relative-path order. Streaming
/// avoids holding large corpus files in memory. Symlinks are refused because
/// hashing only the link name would miss changed include content.
fn corpus_digest(root: &Path) -> Result<String, String> {
    let mut entries = walkdir::WalkDir::new(root)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("enumerate corpus: {error}"))?;
    entries.sort_by(|a, b| a.path().cmp(b.path()));
    let mut digest = Sha256::new();
    for entry in entries {
        if entry.file_type().is_symlink() {
            return Err(format!(
                "corpus identity requires a materialized tree, not symlink {}",
                entry.path().display()
            ));
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(root)
            .map_err(|error| error.to_string())?;
        let name = relative.to_str().ok_or("non-UTF-8 corpus path")?;
        digest.update((name.len() as u64).to_le_bytes());
        digest.update(name.as_bytes());
        let mut file = fs::File::open(entry.path()).map_err(|error| error.to_string())?;
        let mut content = Sha256::new();
        let mut buffer = [0u8; 65536];
        loop {
            use std::io::Read;
            let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
            if count == 0 {
                break;
            }
            content.update(&buffer[..count]);
        }
        digest.update(content.finalize());
    }
    let mut hex = String::with_capacity(64);
    for byte in digest.finalize() {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    Ok(hex)
}

fn audit_identity(args: &Args) -> Result<String, String> {
    let hash_file = |path: &Path| {
        fs::read(path)
            .map(|bytes| sha256_bytes(&bytes))
            .map_err(|error| format!("hash {}: {error}", path.display()))
    };
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let producer_metadata = args
        .run_csv
        .parent()
        .unwrap_or(Path::new("."))
        .join("run_meta.json");
    let producer_metadata_sha256 = if producer_metadata.is_file() {
        Some(hash_file(&producer_metadata)?)
    } else {
        None
    };
    let identity = serde_json::json!({
        "schema": 1,
        "audit_binary_sha256": hash_file(&executable)?,
        "proover_binary_sha256": hash_file(&args.proover)?,
        "eprover_binary_sha256": args.eprover.as_deref().map(hash_file).transpose()?,
        "vampire_binary_sha256": args.vampire.as_deref().map(hash_file).transpose()?,
        "run_csv_sha256": hash_file(&args.run_csv)?,
        "producer_metadata_sha256": producer_metadata_sha256,
        "corpus_sha256": corpus_digest(&args.problems_dir)?,
        "checks": args.checks.names(),
        "strict_time": args.strict_time, "mrs_time": args.mrs_time,
        "ladder_time": args.ladder_time, "mrs_workers": args.mrs_workers,
        "ladder_workers": args.ladder_workers, "jobs": args.jobs,
        "subset_sha256": args.subset.as_deref().map(hash_file).transpose()?,
        "environment": std::env::vars().filter(|(name, _)|
            name.starts_with("MRS_") || name.starts_with("OMP_") || name == "TPTP" || name == "PATH"
        ).collect::<std::collections::BTreeMap<_, _>>(),
    });
    serde_json::to_string_pretty(&identity).map_err(|error| error.to_string())
}

fn parse_args(args: Vec<String>) -> Result<Args, String> {
    let mut run = None;
    let mut problems_dir = None;
    let mut output = None;
    let mut proover = None;
    let mut eprover = None;
    let mut vampire = None;
    let mut checks = Checks::all();
    let mut strict_time = 30;
    let mut mrs_time = 10;
    let mut ladder_time = 30;
    let mut mrs_workers = 1;
    let mut ladder_workers = 8;
    let mut jobs = 1;
    let mut subset = None;
    let mut force = false;
    let mut iter = args.into_iter();

    while let Some(arg) = iter.next() {
        let next = |iter: &mut std::vec::IntoIter<String>, name: &str| {
            iter.next()
                .ok_or_else(|| format!("{name} requires a value"))
        };
        match arg.as_str() {
            "--run" => run = Some(PathBuf::from(next(&mut iter, "--run")?)),
            "--problems-dir" => {
                problems_dir = Some(PathBuf::from(next(&mut iter, "--problems-dir")?))
            }
            "--output" => output = Some(PathBuf::from(next(&mut iter, "--output")?)),
            "--proover" => proover = Some(PathBuf::from(next(&mut iter, "--proover")?)),
            "--eprover" => eprover = Some(PathBuf::from(next(&mut iter, "--eprover")?)),
            "--vampire" => vampire = Some(PathBuf::from(next(&mut iter, "--vampire")?)),
            "--checks" => checks = parse_checks(&next(&mut iter, "--checks")?)?,
            "--strict-time" => {
                strict_time = parse_positive(&next(&mut iter, "--strict-time")?, "--strict-time")?
            }
            "--mrs-time" => {
                mrs_time = parse_positive(&next(&mut iter, "--mrs-time")?, "--mrs-time")?
            }
            "--ladder-time" => {
                ladder_time = parse_positive(&next(&mut iter, "--ladder-time")?, "--ladder-time")?
            }
            "--mrs-workers" => {
                mrs_workers =
                    parse_usize_positive(&next(&mut iter, "--mrs-workers")?, "--mrs-workers")?
            }
            "--ladder-workers" => {
                ladder_workers =
                    parse_usize_positive(&next(&mut iter, "--ladder-workers")?, "--ladder-workers")?
            }
            "--jobs" => jobs = parse_usize_positive(&next(&mut iter, "--jobs")?, "--jobs")?,
            "--subset" => subset = Some(PathBuf::from(next(&mut iter, "--subset")?)),
            "--force" => force = true,
            "--help" | "-h" => {
                println!(
                    "audit_casc_proofs --run RUN_DIR|run.csv --problems-dir DIR [options]\n\
                     options: --output DIR --checks strict,mrs,ladder --strict-time SEC\n\
                              --subset FILE\n\
                              --mrs-time SEC --ladder-time SEC --mrs-workers N\n\
                              --ladder-workers N --jobs N --proover PATH\n\
                              --eprover PATH --vampire PATH --force"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }

    let run_path = run.ok_or_else(|| "--run is required".to_string())?;
    let run_dir = if run_path.is_dir() {
        run_path.clone()
    } else {
        run_path.parent().unwrap_or(Path::new(".")).to_path_buf()
    };
    let run_csv = if run_path.is_dir() {
        run_path.join("run.csv")
    } else {
        run_path
    };
    let output = output.unwrap_or_else(|| run_dir.join("proof-audit"));
    let default_proover = current_exe_sibling("mrs-proover");
    let root = workspace_root();
    let default_eprover = root.join("crates/mrs-bench/systems/eprover/bin/eprover");
    let default_vampire = root.join("crates/mrs-bench/systems/vampire/bin/vampire");

    Ok(Args {
        run_csv,
        problems_dir: problems_dir.ok_or_else(|| "--problems-dir is required".to_string())?,
        output,
        proover: proover.unwrap_or(default_proover),
        eprover: eprover.or_else(|| default_eprover.is_file().then_some(default_eprover)),
        vampire: vampire.or_else(|| default_vampire.is_file().then_some(default_vampire)),
        checks,
        strict_time,
        mrs_time,
        ladder_time,
        mrs_workers,
        ladder_workers,
        jobs,
        subset,
        force,
    })
}

fn parse_checks(value: &str) -> Result<Checks, String> {
    let mut checks = Checks {
        strict: false,
        mrs: false,
        ladder: false,
    };
    for name in value
        .split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        match name.to_ascii_lowercase().as_str() {
            "strict" | "kernel" => checks.strict = true,
            "mrs" | "mrs-only" => checks.mrs = true,
            "ladder" | "competition" => checks.ladder = true,
            other => return Err(format!("unknown check `{other}`; use strict,mrs,ladder")),
        }
    }
    if !checks.strict && !checks.mrs && !checks.ladder {
        return Err("--checks must select at least one check".to_string());
    }
    Ok(checks)
}

fn parse_positive(value: &str, name: &str) -> Result<u64, String> {
    let parsed = value
        .parse::<u64>()
        .map_err(|_| format!("invalid value for {name}"))?;
    if parsed == 0 {
        return Err(format!("{name} must be positive"));
    }
    Ok(parsed)
}

fn parse_usize_positive(value: &str, name: &str) -> Result<usize, String> {
    let parsed = parse_positive(value, name)?;
    usize::try_from(parsed).map_err(|_| format!("{name} is too large"))
}

fn load_subset(path: &Path) -> Result<std::collections::HashSet<String>, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("read subset {}: {error}", path.display()))?;
    let mut names = std::collections::HashSet::new();
    for raw in text.lines() {
        let entry = raw.split('#').next().unwrap_or("").trim();
        if entry.is_empty() {
            continue;
        }
        let (division, problem) = match entry.split_once('/') {
            Some((division, problem)) => (
                Some(division.to_ascii_lowercase()),
                problem.trim_end_matches(".p"),
            ),
            None => (None, entry.trim_end_matches(".p")),
        };
        if problem.is_empty() || division.as_deref() == Some("") {
            return Err(format!("invalid subset entry `{entry}`"));
        }
        let key = match division {
            Some(division) => format!("{division}/{problem}"),
            None => problem.to_string(),
        };
        names.insert(key);
    }
    if names.is_empty() {
        return Err(format!("subset {} has no problem entries", path.display()));
    }
    Ok(names)
}

fn load_run_csv(path: &Path) -> Result<Vec<RunRow>, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or_else(|| format!("run CSV is empty: {}", path.display()))?;
    let headers = parse_csv_line(header);
    let col = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .ok_or_else(|| format!("run CSV is missing `{name}`"))
    };
    let edition = col("edition")?;
    let division = col("division")?;
    let problem = col("problem")?;
    let system = col("system")?;
    let status = col("szs_status")?;
    let detail = headers.iter().position(|header| header == "failure_detail");
    let timeout = headers.iter().position(|header| header == "timeout");
    let stdout_path = headers
        .iter()
        .position(|header| header == "raw_stdout_path");
    let stderr_path = headers
        .iter()
        .position(|header| header == "raw_stderr_path");
    let stdout_hash = headers
        .iter()
        .position(|header| header == "raw_stdout_sha256");
    let stderr_hash = headers
        .iter()
        .position(|header| header == "raw_stderr_sha256");
    let run_dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();

    let mut rows = Vec::new();
    let mut run_edition: Option<String> = None;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        let get = |index: usize| fields.get(index).cloned().unwrap_or_default();
        let edition_value = get(edition);
        if let Some(expected) = &run_edition {
            if expected != &edition_value {
                return Err(format!(
                    "run CSV mixes editions `{expected}` and `{edition_value}`; audit each edition from its own run directory"
                ));
            }
        } else {
            run_edition = Some(edition_value.clone());
        }
        let division_value = get(division);
        let problem_value = get(problem);
        let system_value = get(system);
        let stdout_rel = stdout_path
            .and_then(|index| fields.get(index).cloned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                format!("raw/{system_value}/{division_value}/{problem_value}.stdout")
            });
        let stderr_rel = stderr_path
            .and_then(|index| fields.get(index).cloned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| {
                format!("raw/{system_value}/{division_value}/{problem_value}.stderr")
            });
        let timeout_value = timeout
            .and_then(|index| fields.get(index))
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        rows.push(RunRow {
            edition: edition_value,
            division: division_value,
            problem: problem_value,
            system: system_value,
            timeout: timeout_value,
            generation_status: get(status),
            generation_detail: detail.map(get).unwrap_or_default(),
            raw_stdout_path: resolve_path(&run_dir, Path::new(&stdout_rel)),
            raw_stderr_path: resolve_path(&run_dir, Path::new(&stderr_rel)),
            expected_stdout_sha256: stdout_hash.map(get).unwrap_or_default(),
            expected_stderr_sha256: stderr_hash.map(get).unwrap_or_default(),
        });
    }
    Ok(rows)
}

fn audit_one(run: &RunRow, mut row: AuditRow, args: &Args) -> AuditRow {
    let start = Instant::now();
    let stdout_path = &run.raw_stdout_path;
    let stderr_path = &run.raw_stderr_path;
    let raw_stdout = match fs::read(stdout_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            mark_selected_error(
                &mut row,
                &args.checks,
                "artifact_error",
                &format!("cannot read raw stdout: {error}"),
            );
            row.audit_time_s = start.elapsed().as_secs_f64();
            return row;
        }
    };
    let raw_stderr = fs::read(stderr_path).unwrap_or_default();
    let stdout_hash = sha256_bytes(&raw_stdout);
    let stderr_hash = sha256_bytes(&raw_stderr);
    // Compare the saved identities before replacing them with today's hashes.
    // Legacy run CSVs may have no expected hashes of their own.
    let artifacts_changed = (!row.raw_stdout_sha256.is_empty()
        && row.raw_stdout_sha256 != stdout_hash)
        || (!row.raw_stderr_sha256.is_empty() && row.raw_stderr_sha256 != stderr_hash);
    row.raw_stdout_path = absolute_path(stdout_path).to_string_lossy().into_owned();
    row.raw_stderr_path = absolute_path(stderr_path).to_string_lossy().into_owned();
    row.raw_stdout_sha256 = stdout_hash.clone();
    row.raw_stderr_sha256 = stderr_hash.clone();

    if (!run.expected_stdout_sha256.is_empty() && run.expected_stdout_sha256 != stdout_hash)
        || (!run.expected_stderr_sha256.is_empty() && run.expected_stderr_sha256 != stderr_hash)
    {
        mark_selected_error(
            &mut row,
            &args.checks,
            "artifact_mismatch",
            "raw artifact hash does not match run.csv",
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }

    if artifacts_changed {
        row.strict = CheckResult::not_run();
        row.mrs = CheckResult::not_run();
        row.ladder = CheckResult::not_run();
        row.proof_path.clear();
        row.proof_sha256.clear();
    }

    let stdout_text = String::from_utf8_lossy(&raw_stdout).into_owned();
    let status = extract_szs_status(&stdout_text).unwrap_or_else(|| run.generation_status.clone());
    row.generation_status = status.clone();
    if status != "Theorem" && status != "Unsatisfiable" {
        if (status == "Satisfiable" || status == "CounterSatisfiable")
            && let Ok(cert) =
                mrs_proof_kernel::model::ModelCertificate::extract_from_text(&stdout_text)
            && let Some(problem_path) =
                find_problem(&args.problems_dir, &run.division, &run.problem)
            && let Ok(problem_text) = fs::read_to_string(&problem_path)
            && let Ok(problem) = mrs_tptp::parse_tptp(&problem_text)
        {
            let verdict = cert.validate(&problem, Some(&status));
            match verdict {
                mrs_proof_kernel::model::ModelVerdict::Certified {
                    domain_size,
                    digest,
                    ..
                } => {
                    let res = CheckResult {
                        status: "VerifiedGood".to_string(),
                        time_s: start.elapsed().as_secs_f64(),
                        detail: format!("certified_model:domain={domain_size},digest={digest}"),
                    };
                    row.strict = res.clone();
                    row.mrs = res.clone();
                    row.ladder = res;
                    row.checks = available_check_names(&row);
                    row.audit_time_s = start.elapsed().as_secs_f64();
                    return row;
                }
                mrs_proof_kernel::model::ModelVerdict::Rejected(reason) => {
                    mark_selected_error(&mut row, &args.checks, "invalid_model", &reason);
                    row.audit_time_s = start.elapsed().as_secs_f64();
                    return row;
                }
                mrs_proof_kernel::model::ModelVerdict::Inconclusive(reason) => {
                    mark_selected_error(&mut row, &args.checks, "inconclusive_model", &reason);
                    row.audit_time_s = start.elapsed().as_secs_f64();
                    return row;
                }
            }
        }
        mark_selected_error(
            &mut row,
            &args.checks,
            "non_refutation",
            "archived MRS output is not a refutation",
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }
    if !stdout_text.contains("$false") {
        // A `$false`-less stdout after a `Theorem` has two very different
        // causes, and reporting them alike is what let two deliberately
        // withheld proofs read as broken proof extraction. `mrs` drops a proof
        // that exceeds `--proof-bytes-limit` on purpose: CASC caps total
        // stdout, and an over-budget proof can get the process killed before
        // it flushes the status line, losing the solve as well. It says so,
        // on stderr (`proof_emitted=false`) and on stdout (`% Proof: ...
        // (omitted: over the --proof-bytes-limit)`). That is a solved problem
        // with no evidence attached, which is its own finding -- but it is not
        // a verification failure, and `no_proof` should mean the second thing:
        // the prover claimed a refutation and emitted no proof and no reason.
        let stderr_text = String::from_utf8_lossy(&raw_stderr).into_owned();
        if let Some(reason) = proof_omission(&stdout_text, &stderr_text) {
            mark_selected_error(
                &mut row,
                &args.checks,
                "proof_omitted",
                &format!(
                    "refutation found but the prover withheld its own proof ({reason}); \
                     counted as solved, not verified -- re-run with a larger \
                     --proof-bytes-limit to certify it"
                ),
            );
        } else {
            mark_selected_error(
                &mut row,
                &args.checks,
                "no_proof",
                "refutation status has no $false proof root and no proof-omission marker",
            );
        }
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }

    let problem_path = find_problem(&args.problems_dir, &run.division, &run.problem);
    let Some(problem_path) = problem_path else {
        mark_selected_error(
            &mut row,
            &args.checks,
            "problem_missing",
            "matching CASC problem file was not found",
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    };
    let proof_dir = args
        .output
        .join("proofs")
        .join(safe_component(&run.system))
        .join(safe_component(&run.division));
    let proof_path = proof_dir.join(format!("{}.s", safe_component(&run.problem)));
    let proof_problem_dir = proof_dir.join("Problems");
    if let Err(error) = fs::create_dir_all(&proof_problem_dir) {
        mark_selected_error(
            &mut row,
            &args.checks,
            "artifact_error",
            &format!("create proof directory: {error}"),
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }
    let problem_filename = problem_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(&run.problem);
    let linked_problem = proof_problem_dir.join(problem_filename);
    if let Err(error) = fs::copy(&problem_path, &linked_problem) {
        mark_selected_error(
            &mut row,
            &args.checks,
            "artifact_error",
            &format!("copy linked problem: {error}"),
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }

    let proof_text = normalize_proof(&stdout_text, problem_filename);
    let proof_bytes = proof_text.as_bytes();
    let proof_hash = sha256_bytes(proof_bytes);
    let reusable = !args.force
        && row.proof_path == absolute_path(&proof_path).to_string_lossy()
        && row.proof_sha256 == proof_hash
        && proof_path.is_file();
    if !reusable && let Err(error) = fs::write(&proof_path, proof_bytes) {
        mark_selected_error(
            &mut row,
            &args.checks,
            "artifact_error",
            &format!("write normalized proof: {error}"),
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }
    row.proof_path = absolute_path(&proof_path).to_string_lossy().into_owned();
    row.proof_sha256 = proof_hash;

    let check_output_dir = args.output.join("checks");
    if let Err(error) = fs::create_dir_all(&check_output_dir) {
        mark_selected_error(
            &mut row,
            &args.checks,
            "artifact_error",
            &format!("create check output directory: {error}"),
        );
        row.audit_time_s = start.elapsed().as_secs_f64();
        return row;
    }
    for check in [Check::Strict, Check::Mrs, Check::Ladder] {
        if !args.checks.contains(check) {
            continue;
        }
        if !args.force && !check_result_is_pending(check_result(&row, check)) {
            continue;
        }
        let result = run_check(check, &proof_path, &proof_dir, &check_output_dir, args);
        *check_result_mut(&mut row, check) = result;
    }
    row.checks = available_check_names(&row);
    row.audit_time_s = start.elapsed().as_secs_f64();
    row
}

/// First ancestor of `dir` (including itself) that contains an `Axioms/`
/// directory — the include root for problems whose `%include` directives
/// name `Axioms/...` files.  Edition roots keep `Axioms/` beside the
/// division directories, and a `Problems/`-rooted corpus keeps it one
/// level up, so walking up covers both layouts.
fn include_root_fallback(dir: &Path) -> Option<PathBuf> {
    let mut current = Some(dir);
    while let Some(path) = current {
        if path.join("Axioms").is_dir() {
            return Some(path.to_path_buf());
        }
        current = path.parent();
    }
    None
}

fn run_check(
    check: Check,
    proof_path: &Path,
    proof_dir: &Path,
    output_dir: &Path,
    args: &Args,
) -> CheckResult {
    let (limit, workers) = match check {
        Check::Strict => (args.strict_time, 1),
        Check::Mrs => (args.mrs_time, args.mrs_workers),
        Check::Ladder => (args.ladder_time, args.ladder_workers),
    };
    let mut command = Command::new(&args.proover);
    // `--problems-dir` below points at the staged competition problem, while
    // TPTP points at the library used by its `%include` directives. Preserve
    // the caller's TPTP environment instead of redirecting it to the problem
    // corpus, which may not contain `Axioms/`.  When the caller did not set
    // TPTP, derive the include root from the corpus ancestors: the staged
    // copy alone has no `Axioms/` ancestor, so include-dependent problems
    // (e.g. HEN) would otherwise audit as Unknown for a missing include
    // rather than on their proofs.
    if std::env::var_os("TPTP").is_none()
        && let Some(include_root) = include_root_fallback(&args.problems_dir)
    {
        command.env("TPTP", include_root);
    }
    command.arg("--problems-dir").arg(proof_dir);
    command.arg("--workers").arg(workers.to_string());
    command.arg("--time").arg(limit.to_string());
    match check {
        Check::Strict => {
            command.arg("--strict");
        }
        Check::Mrs => {
            command.arg("--only-mrs");
        }
        Check::Ladder => {
            if let Some(path) = &args.eprover {
                command.arg("--eprover").arg(path);
            }
            if let Some(path) = &args.vampire {
                command.arg("--vampire").arg(path);
            }
        }
    }
    command.arg(proof_path);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());

    let start = Instant::now();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return CheckResult {
                status: "infrastructure_error".to_string(),
                time_s: start.elapsed().as_secs_f64(),
                detail: format!("spawn verifier: {error}"),
            };
        }
    };
    let output = match child.wait_timeout(Duration::from_secs(limit.saturating_add(5))) {
        Ok(Some(_)) => child.wait_with_output(),
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return CheckResult {
                status: "Timeout".to_string(),
                time_s: start.elapsed().as_secs_f64(),
                detail: format!("verifier exceeded {limit}s wall-clock limit"),
            };
        }
        Err(error) => Err(error),
    };
    let elapsed = start.elapsed().as_secs_f64();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            return CheckResult {
                status: "infrastructure_error".to_string(),
                time_s: elapsed,
                detail: format!("collect verifier output: {error}"),
            };
        }
    };
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let prefix = format!(
        "{}-{}",
        safe_component(proof_path.to_string_lossy().as_ref()),
        check.as_str()
    );
    let _ = fs::write(output_dir.join(format!("{prefix}.stdout")), &stdout);
    let _ = fs::write(output_dir.join(format!("{prefix}.stderr")), &stderr);
    let status = extract_szs_status(&stdout)
        .or_else(|| extract_szs_status(&stderr))
        .unwrap_or_else(|| "Unknown".to_string());
    let detail = extract_status_detail(&stdout)
        .or_else(|| extract_status_detail(&stderr))
        .or_else(|| {
            stderr
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .map(str::to_string)
        })
        .unwrap_or_default();
    CheckResult {
        status,
        time_s: elapsed,
        detail,
    }
}

fn mark_selected_error(row: &mut AuditRow, checks: &Checks, status: &str, detail: &str) {
    for check in [Check::Strict, Check::Mrs, Check::Ladder] {
        if checks.contains(check) {
            *check_result_mut(row, check) = CheckResult {
                status: status.to_string(),
                time_s: 0.0,
                detail: detail.to_string(),
            };
        }
    }
    row.checks = available_check_names(row);
}

fn available_check_names(row: &AuditRow) -> String {
    [
        (Check::Strict, &row.strict),
        (Check::Mrs, &row.mrs),
        (Check::Ladder, &row.ladder),
    ]
    .into_iter()
    .filter(|(_, result)| !check_result_is_pending(result))
    .map(|(check, _)| check.as_str())
    .collect::<Vec<_>>()
    .join(",")
}

fn check_result(row: &AuditRow, check: Check) -> &CheckResult {
    match check {
        Check::Strict => &row.strict,
        Check::Mrs => &row.mrs,
        Check::Ladder => &row.ladder,
    }
}

fn check_result_mut(row: &mut AuditRow, check: Check) -> &mut CheckResult {
    match check {
        Check::Strict => &mut row.strict,
        Check::Mrs => &mut row.mrs,
        Check::Ladder => &mut row.ladder,
    }
}

fn check_result_is_pending(result: &CheckResult) -> bool {
    result.status.is_empty() || result.status == "not_run"
}

fn find_problem(root: &Path, division: &str, problem: &str) -> Option<PathBuf> {
    let filename = if problem.ends_with(".p") {
        problem.to_string()
    } else {
        format!("{problem}.p")
    };
    let division_upper = division.to_ascii_uppercase();
    let division_lower = division.to_ascii_lowercase();
    let division_roots = [
        root.join(division),
        root.join(&division_upper),
        root.join(&division_lower),
        root.join("Problems").join(division),
        root.join("Problems").join(&division_upper),
        root.join("Problems").join(&division_lower),
    ];

    let mut candidates = Vec::with_capacity(division_roots.len() * 3);
    for division_root in division_roots {
        candidates.push(division_root.join(&filename));
        candidates.push(
            division_root
                .join(format!("{division_upper}ProblemFiles"))
                .join(&filename),
        );
        candidates.push(
            division_root
                .join(format!("{division_lower}ProblemFiles"))
                .join(&filename),
        );
    }
    candidates
        .into_iter()
        .find(|path| path.is_file())
        .or_else(|| find_tptp_domain_problem(root, &filename))
}

/// A full TPTP distribution stores problems under native domain directories,
/// while the run CSV retains the CASC division. Search the problem-ID prefix
/// first, then only the immediate domain directories for non-prefix IDs. This
/// mirrors casc.sh's subset resolver without recursively walking the corpus.
fn find_tptp_domain_problem(root: &Path, filename: &str) -> Option<PathBuf> {
    if !root.join("Axioms").is_dir()
        || !root.join("Problems").is_dir()
        || !(root.join("Scripts").is_dir()
            || root.join("TPTP2X").is_dir()
            || root.join("Generators").is_dir())
    {
        return None;
    }

    let problem = filename.strip_suffix(".p").unwrap_or(filename);
    let upper = problem.to_ascii_uppercase();
    let lower = problem.to_ascii_lowercase();
    let prefix: String = upper.chars().take(3).collect();
    let variants = [
        filename.to_string(),
        format!("{upper}.p"),
        format!("{lower}.p"),
    ];
    let domain_root = root.join("Problems");

    if domain_root.join(&prefix).is_dir() {
        for variant in &variants {
            let candidate = domain_root.join(&prefix).join(variant);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let mut domains = fs::read_dir(&domain_root)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            entry
                .file_type()
                .ok()
                .filter(|kind| kind.is_dir())
                .map(|_| entry.path())
        })
        .collect::<Vec<_>>();
    domains.sort();
    for domain in domains {
        if domain
            .file_name()
            .is_some_and(|name| name == prefix.as_str())
        {
            continue;
        }
        for variant in &variants {
            let candidate = domain.join(variant);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn normalize_proof(text: &str, problem_filename: &str) -> String {
    let source = format!("Problems/{problem_filename}");
    let mut output = String::with_capacity(text.len());
    for original_line in text.lines() {
        let mut line = original_line.to_string();
        if line.trim_start().starts_with("% Proof :") {
            line = format!("% Proof : {source}");
        }
        let mut search_from = 0;
        while let Some(relative) = line[search_from..].find("file('") {
            let start = search_from + relative + "file('".len();
            let Some(end_relative) = line[start..].find("',") else {
                break;
            };
            let end = start + end_relative;
            line.replace_range(start..end, &source);
            search_from = start + source.len();
        }
        output.push_str(&line);
        output.push('\n');
    }
    output
}

fn load_audit_csv(path: &Path) -> Result<HashMap<String, AuditRow>, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or_else(|| format!("audit CSV is empty: {}", path.display()))?;
    let headers = parse_csv_line(header);
    let col = |name: &str| headers.iter().position(|header| header == name);
    let required = |name: &str| col(name).ok_or_else(|| format!("audit CSV is missing `{name}`"));
    let edition = required("edition")?;
    let division = required("division")?;
    let problem = required("problem")?;
    let system = required("system")?;
    let mut records = HashMap::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let fields = parse_csv_line(line);
        let get = |name: &str| {
            col(name)
                .and_then(|index| fields.get(index).cloned())
                .unwrap_or_default()
        };
        let row = AuditRow {
            edition: get_at(&fields, edition),
            division: get_at(&fields, division),
            problem: get_at(&fields, problem),
            system: get_at(&fields, system),
            timeout: get("timeout").parse().unwrap_or(0),
            raw_stdout_path: get("raw_stdout_path"),
            raw_stderr_path: get("raw_stderr_path"),
            raw_stdout_sha256: get("raw_stdout_sha256"),
            raw_stderr_sha256: get("raw_stderr_sha256"),
            proof_path: get("proof_path"),
            proof_sha256: get("proof_sha256"),
            generation_status: get("generation_status"),
            generation_detail: get("generation_detail"),
            strict: read_check_result(&get, "strict"),
            mrs: read_check_result(&get, "mrs"),
            ladder: read_check_result(&get, "ladder"),
            checks: get("checks"),
            audit_time_s: get("audit_time_s").parse().unwrap_or(0.0),
        };
        records.insert(row.key(), row);
    }
    Ok(records)
}

fn read_check_result(get: &impl Fn(&str) -> String, name: &str) -> CheckResult {
    CheckResult {
        status: get(&format!("{name}_status")),
        time_s: get(&format!("{name}_time_s")).parse().unwrap_or(0.0),
        detail: get(&format!("{name}_detail")),
    }
}

fn write_audit_csv(path: &Path, rows: &[AuditRow]) -> Result<(), String> {
    let mut output = String::from(
        "edition,division,problem,system,timeout,raw_stdout_path,raw_stderr_path,raw_stdout_sha256,raw_stderr_sha256,proof_path,proof_sha256,generation_status,generation_detail,strict_status,strict_time_s,strict_detail,mrs_status,mrs_time_s,mrs_detail,ladder_status,ladder_time_s,ladder_detail,checks,audit_time_s\n",
    );
    for row in rows {
        let values = [
            row.edition.clone(),
            row.division.clone(),
            row.problem.clone(),
            row.system.clone(),
            row.timeout.to_string(),
            row.raw_stdout_path.clone(),
            row.raw_stderr_path.clone(),
            row.raw_stdout_sha256.clone(),
            row.raw_stderr_sha256.clone(),
            row.proof_path.clone(),
            row.proof_sha256.clone(),
            row.generation_status.clone(),
            row.generation_detail.clone(),
            row.strict.status.clone(),
            format!("{:.6}", row.strict.time_s),
            row.strict.detail.clone(),
            row.mrs.status.clone(),
            format!("{:.6}", row.mrs.time_s),
            row.mrs.detail.clone(),
            row.ladder.status.clone(),
            format!("{:.6}", row.ladder.time_s),
            row.ladder.detail.clone(),
            row.checks.clone(),
            format!("{:.6}", row.audit_time_s),
        ];
        output.push_str(
            &values
                .iter()
                .map(|value| csv_escape(value))
                .collect::<Vec<_>>()
                .join(","),
        );
        output.push('\n');
    }
    fs::write(path, output).map_err(|error| format!("write {}: {error}", path.display()))
}

fn render_summary(
    rows: &[AuditRow],
    checks: &Checks,
    report: &Path,
    summary_path: &Path,
) -> String {
    let mut divisions = rows
        .iter()
        .map(|row| row.division.clone())
        .collect::<Vec<_>>();
    divisions.sort();
    divisions.dedup();

    let mut output = String::new();
    output.push_str(&format!("audit_report={}\n", report.display()));
    output.push_str(&format!("summary_report={}\n", summary_path.display()));
    output.push_str(&format!("checks=[{}]\n", checks.names()));

    for division in divisions {
        let division_rows = rows
            .iter()
            .filter(|row| row.division == division)
            .collect::<Vec<_>>();
        output.push('\n');
        output.push_str(&format!("{}\n", "=".repeat(80)));
        output.push_str(&format!(
            "Division: {division:<60} Rows: {}\n",
            division_rows.len()
        ));
        output.push_str(&format!("{}\n\n", "=".repeat(80)));

        output.push_str("Generation\n");
        output.push_str(&format_generation_table(&division_rows));
        output.push('\n');

        output.push_str("Verification (Refutations)\n");
        output.push_str(&format_verification_table(&division_rows, checks));

        let has_models = division_rows
            .iter()
            .any(|row| generation_scope(&row.generation_status) == GenerationScope::Model);
        if has_models {
            output.push('\n');
            output.push_str("Verification (Model Certificates)\n");
            output.push_str(&format_model_verification_table(&division_rows));
        }
    }
    output
}

fn format_model_verification_table(rows: &[&AuditRow]) -> String {
    const HEADERS: [&str; 4] = [
        "Total Models",
        "Certified Models",
        "Invalid Models",
        "Uncertified (N/A: Model)",
    ];
    let model_rows: Vec<_> = rows
        .iter()
        .filter(|row| generation_scope(&row.generation_status) == GenerationScope::Model)
        .collect();
    let total = model_rows.len();
    let certified = model_rows
        .iter()
        .filter(|row| row.strict.status == "VerifiedGood")
        .count();
    let invalid = model_rows
        .iter()
        .filter(|row| row.strict.status == "VerifiedBad")
        .count();
    let uncertified = total.saturating_sub(certified + invalid);

    let table_rows = vec![vec![
        total.to_string(),
        certified.to_string(),
        invalid.to_string(),
        uncertified.to_string(),
    ]];
    ascii_table(&HEADERS, &table_rows)
}

fn format_generation_table(rows: &[&AuditRow]) -> String {
    const HEADERS: [&str; 2] = ["Status", "Count"];
    let statuses = [
        "Theorem",
        "Unsatisfiable",
        "Satisfiable",
        "CounterSatisfiable",
        "GaveUp",
        "Timeout",
        "Error",
        "Other",
    ];
    let mut counts = HashMap::<&str, usize>::new();
    let mut other = 0;
    for row in rows {
        let status = row.generation_status.as_str();
        if statuses[..statuses.len() - 1].contains(&status) {
            *counts.entry(status).or_default() += 1;
        } else {
            other += 1;
        }
    }
    let mut output = String::new();
    output.push_str(&ascii_table(
        &HEADERS,
        &statuses
            .iter()
            .map(|status| {
                let count = if *status == "Other" {
                    other
                } else {
                    counts.get(status).copied().unwrap_or(0)
                };
                vec![status.to_string(), count.to_string()]
            })
            .collect::<Vec<_>>(),
    ));
    output
}

fn format_verification_table(rows: &[&AuditRow], checks: &Checks) -> String {
    const HEADERS: [&str; 11] = [
        "Mode",
        "Applicable",
        "VerifiedGood",
        "VerifiedBad",
        "Unknown",
        "Timeout",
        "Proof Omitted",
        "N/A: Model",
        "N/A: Incomplete",
        "Error",
        "Other",
    ];
    // Buckets a refutation's check result can land in that the table names
    // explicitly. Anything else -- `artifact_mismatch`, `problem_missing`,
    // `no_proof`, `artifact_error` -- is reported under "Other", and it is the
    // sum of those rather than a literal lookup: an unmatched status used to
    // disappear, so a run whose proofs were never checked could print a table
    // whose columns did not add up to `Applicable` and still look complete.
    const NAMED: [&str; 5] = [
        "VerifiedGood",
        "VerifiedBad",
        "Unknown",
        "Timeout",
        "proof_omitted",
    ];
    let mut table_rows = Vec::new();
    for check in [Check::Strict, Check::Mrs, Check::Ladder] {
        if !checks.contains(check) {
            continue;
        }
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut applicable = 0;
        let mut other = 0;
        for row in rows {
            let scope = generation_scope(&row.generation_status);
            let value = check_result_for(row, check).status.as_str();
            if scope == GenerationScope::Refutation {
                applicable += 1;
                if NAMED.contains(&value) || value == "Error" {
                    *counts.entry(value).or_default() += 1;
                } else {
                    other += 1;
                }
            } else if scope == GenerationScope::Model {
                *counts.entry("N/A: Model").or_default() += 1;
            } else if scope == GenerationScope::Incomplete {
                *counts.entry("N/A: Incomplete").or_default() += 1;
            } else {
                *counts.entry("Error").or_default() += 1;
            }
        }
        table_rows.push(vec![
            check.as_str().to_string(),
            applicable.to_string(),
            count_string(&counts, "VerifiedGood"),
            count_string(&counts, "VerifiedBad"),
            count_string(&counts, "Unknown"),
            count_string(&counts, "Timeout"),
            count_string(&counts, "proof_omitted"),
            count_string(&counts, "N/A: Model"),
            count_string(&counts, "N/A: Incomplete"),
            count_string(&counts, "Error"),
            other.to_string(),
        ]);
    }
    ascii_table(&HEADERS, &table_rows)
}

fn check_result_for(row: &AuditRow, check: Check) -> &CheckResult {
    match check {
        Check::Strict => &row.strict,
        Check::Mrs => &row.mrs,
        Check::Ladder => &row.ladder,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum GenerationScope {
    Refutation,
    Model,
    Incomplete,
    Error,
}

fn generation_scope(status: &str) -> GenerationScope {
    match status {
        "Theorem" | "Unsatisfiable" => GenerationScope::Refutation,
        "Satisfiable" | "CounterSatisfiable" => GenerationScope::Model,
        "GaveUp" | "Timeout" | "ResourceOut" | "Unknown" => GenerationScope::Incomplete,
        _ => GenerationScope::Error,
    }
}

fn count_string(counts: &HashMap<&str, usize>, status: &str) -> String {
    counts.get(status).copied().unwrap_or(0).to_string()
}

fn ascii_table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut widths = headers
        .iter()
        .map(|header| header.len())
        .collect::<Vec<_>>();
    for row in rows {
        for (index, value) in row.iter().enumerate() {
            widths[index] = widths[index].max(value.len());
        }
    }
    let separator = format!(
        "+{}+\n",
        widths
            .iter()
            .map(|width| "-".repeat(width + 2))
            .collect::<Vec<_>>()
            .join("+")
    );
    let format_row = |values: &[String]| {
        format!(
            "|{}|\n",
            values
                .iter()
                .enumerate()
                .map(|(index, value)| format!(" {:>width$} ", value, width = widths[index]))
                .collect::<Vec<_>>()
                .join("|")
        )
    };
    let mut output = separator.clone();
    output.push_str(&format_row(
        &headers
            .iter()
            .map(|header| (*header).to_string())
            .collect::<Vec<_>>(),
    ));
    output.push_str(&separator);
    for row in rows {
        output.push_str(&format_row(row));
    }
    output.push_str(&separator);
    output
}

fn row_key(edition: &str, division: &str, problem: &str, system: &str) -> String {
    format!("{edition}\t{division}\t{problem}\t{system}")
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.trim_end_matches('\r').chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                current.push('"');
            }
            '"' => quoted.toggle(),
            ',' if !quoted => {
                fields.push(current.trim().to_string());
                current.clear();
            }
            other => current.push(other),
        }
    }
    fields.push(current.trim().to_string());
    fields
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn get_at(fields: &[String], index: usize) -> String {
    fields.get(index).cloned().unwrap_or_default()
}

fn extract_szs_status(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        fields
            .iter()
            .position(|field| *field == "status")
            .and_then(|index| fields.get(index + 1))
            .map(|status| status.to_string())
    })
}

fn extract_status_detail(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        line.find(": ")
            .map(|index| line[index + 2..].trim().to_string())
    })
}

/// Returns why the prover withheld its own proof, if it did.
///
/// Prefers the stderr telemetry (`proof_emitted=false`, alongside
/// `proof_nodes=`/`proof_bytes=`) because that field is emitted by the run
/// itself and cannot be confused with anything else. Where the run reported
/// the field at all it is authoritative: `proof_emitted=true` with a
/// `$false`-less stdout is a genuine anomaly, not an omission, so this returns
/// `None` and lets the caller call it `no_proof`. The stdout statistics
/// comment is only a fallback for outputs recorded before the field existed.
fn proof_omission(stdout: &str, stderr: &str) -> Option<String> {
    if let Some(detail) = stderr.lines().find(|line| line.contains("proof_emitted=")) {
        let detail = detail.trim();
        if !detail.contains("proof_emitted=false") {
            return None;
        }
        let field = |name: &str| {
            detail
                .split_whitespace()
                .find_map(|token| token.strip_prefix(&format!("{name}=")))
                .unwrap_or("?")
                .to_string()
        };
        return Some(format!(
            "proof_emitted=false, proof_nodes={}, proof_bytes={}",
            field("proof_nodes"),
            field("proof_bytes")
        ));
    }
    stdout_marker(stdout)
}

/// The stdout-side omission marker: `% Proof: 25 nodes, 3200 bytes (omitted:
/// over the --proof-bytes-limit)`.
fn stdout_marker(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .map(str::trim_start)
        .find(|line| line.starts_with("% Proof:") && line.contains("(omitted:"))
        .map(|line| line.trim_start_matches("% Proof:").trim().to_string())
}

fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    hex
}

fn resolve_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    }
}

fn absolute_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn safe_component(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '+' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn current_exe_sibling(name: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.join(name)))
        .unwrap_or_else(|| PathBuf::from(format!("target/release/{name}")))
}

fn workspace_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.parent()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .map(Path::to_path_buf)
        })
        .unwrap_or_else(|| PathBuf::from("."))
}

fn fail(message: &str) -> ! {
    eprintln!("audit_casc_proofs: {message}");
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn snapshots_preserve_old_audits_and_refuse_identity_replacement() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("audit.csv"), "first verdict").unwrap();
        fs::write(root.path().join("audit-summary.txt"), "summary").unwrap();
        archive_audit_snapshot(root.path(), "checker-one").unwrap();
        archive_audit_snapshot(root.path(), "checker-one").unwrap();
        assert!(archive_audit_snapshot(root.path(), "checker-two").is_err());
        fs::write(root.path().join("audit.csv"), "second verdict").unwrap();
        archive_audit_snapshot(root.path(), "checker-one").unwrap();
        assert_eq!(
            fs::read_dir(root.path().join("snapshots")).unwrap().count(),
            2
        );
        assert_eq!(
            fs::read_to_string(
                root.path()
                    .join("snapshots")
                    .join(sha256_bytes(b"first verdict"))
                    .join("audit.csv")
            )
            .unwrap(),
            "first verdict"
        );
    }
    #[test]
    fn corpus_identity_tracks_include_contents_and_names() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.ax"), "premise").unwrap();
        let first = super::corpus_digest(root.path()).unwrap();
        assert_eq!(first, super::corpus_digest(root.path()).unwrap());
        std::fs::write(root.path().join("a.ax"), "changed premise").unwrap();
        let changed = super::corpus_digest(root.path()).unwrap();
        assert_ne!(first, changed);
        std::fs::rename(root.path().join("a.ax"), root.path().join("b.ax")).unwrap();
        assert_ne!(changed, super::corpus_digest(root.path()).unwrap());
    }

    use super::*;

    #[test]
    fn finds_j12_problemfiles_layout_from_edition_root() {
        let root = tempfile::tempdir().unwrap();
        let problem = root.path().join("Problems/UEQ/UEQProblemFiles/ALG245-1.p");
        fs::create_dir_all(problem.parent().unwrap()).unwrap();
        fs::write(&problem, "cnf(test, axiom, p).\n").unwrap();

        assert_eq!(find_problem(root.path(), "ueq", "ALG245-1"), Some(problem));
    }

    #[test]
    fn finds_j12_problemfiles_layout_when_root_is_problems_directory() {
        let root = tempfile::tempdir().unwrap();
        let problem = root.path().join("TFN/TFNProblemFiles/ITP302_10.p");
        fs::create_dir_all(problem.parent().unwrap()).unwrap();
        fs::write(&problem, "tff(test, type, p: $o).\n").unwrap();

        assert_eq!(find_problem(root.path(), "tfn", "ITP302_10"), Some(problem));
    }

    #[test]
    fn finds_native_tptp_domain_problem_using_casc_division_label() {
        let root = tempfile::tempdir().unwrap();
        let problem = root.path().join("Problems/GRP/GRP001-1.p");
        fs::create_dir_all(problem.parent().unwrap()).unwrap();
        fs::create_dir_all(root.path().join("Axioms")).unwrap();
        fs::create_dir_all(root.path().join("Scripts")).unwrap();
        fs::write(&problem, "fof(test, axiom, p(a)).\n").unwrap();

        assert_eq!(find_problem(root.path(), "feq", "GRP001-1"), Some(problem));
    }

    #[test]
    fn finds_native_tptp_non_prefix_id_across_domains() {
        let root = tempfile::tempdir().unwrap();
        let problem = root.path().join("Problems/ALT/ODD003-1.p");
        fs::create_dir_all(problem.parent().unwrap()).unwrap();
        fs::create_dir_all(root.path().join("Axioms")).unwrap();
        fs::create_dir_all(root.path().join("Scripts")).unwrap();
        fs::write(&problem, "fof(test, axiom, p(a)).\n").unwrap();

        assert_eq!(find_problem(root.path(), "ueq", "ODD003-1"), Some(problem));
    }

    #[test]
    fn include_root_fallback_walks_up_to_axioms_dir() {
        let root = tempfile::tempdir().unwrap();
        let problems = root.path().join("Problems/HEN");
        fs::create_dir_all(&problems).unwrap();
        fs::create_dir_all(root.path().join("Axioms")).unwrap();

        // Corpus rooted at the Problems directory resolves one level up;
        // corpus rooted at the edition directory resolves in place.
        assert_eq!(
            include_root_fallback(&problems),
            Some(root.path().to_path_buf())
        );
        assert_eq!(
            include_root_fallback(root.path()),
            Some(root.path().to_path_buf())
        );

        let bare = tempfile::tempdir().unwrap();
        assert_eq!(include_root_fallback(bare.path()), None);
    }

    /// The stdout `mrs` writes when it drops an over-budget proof. Taken from a
    /// real run (`MGT079+1`, `campaign-feq-W8C16J2-20260930`).
    const OMITTED_STDOUT: &str = "% SZS status Theorem for MGT079+1\n\
         % ------------------------------\n\
         % Version: mrs 0.2.3\n\
         % Termination reason: Refutation\n\
         % Time elapsed: 36.293 s\n\
         % Proof: 132643 nodes, 21230015 bytes (omitted: over the --proof-bytes-limit)\n\
         % Peak memory usage: 7182 MB\n\
         % ------------------------------\n";

    const OMITTED_STDERR: &str = "% Problem: MGT079+1 (56 axioms, 1 conjectures, 0 cnf clauses)\n\
         % Proof omitted: 21230015 bytes / 132643 nodes exceeds the --proof-bytes-limit of 8388608 bytes\n\
         % SZS detail strategies=8 workers=8 result=Refutation elapsed_ms=36271 \
         proof_nodes=132643 proof_bytes=21230015 proof_emitted=false\n";

    #[test]
    fn recognises_a_proof_the_prover_withheld_on_purpose() {
        // This is what `MGT079+1` and `SET017+1` did. Reporting it as
        // `no_proof` said "proof extraction broke"; the truth is "the solve is
        // real and its evidence was too big to print".
        let reason = proof_omission(OMITTED_STDOUT, OMITTED_STDERR).expect("omission detected");
        assert!(reason.contains("proof_emitted=false"));
        assert!(reason.contains("proof_nodes=132643"));
        assert!(reason.contains("proof_bytes=21230015"));
    }

    #[test]
    fn an_emitted_proof_is_not_an_omission() {
        // `proof_emitted=true` with a `$false`-less stdout is a real anomaly,
        // so the telemetry must not be overruled by the stdout comment.
        let stderr = "% SZS detail result=Refutation proof_nodes=25 proof_bytes=3200 \
                      proof_emitted=true\n";
        assert!(proof_omission(OMITTED_STDOUT, stderr).is_none());
    }

    #[test]
    fn falls_back_to_the_stdout_marker_without_telemetry() {
        // Outputs recorded before the `proof_emitted` field existed still carry
        // the omission on stdout, which is weaker evidence but better than
        // calling the run broken.
        assert_eq!(
            proof_omission(OMITTED_STDOUT, "").as_deref(),
            Some("132643 nodes, 21230015 bytes (omitted: over the --proof-bytes-limit)")
        );
    }

    #[test]
    fn a_normal_refutation_reports_no_omission() {
        let stdout = "% SZS status Theorem for X\n% Proof: 25 nodes, 3200 bytes\n";
        let stderr = "% SZS detail result=Refutation proof_nodes=25 proof_bytes=3200 \
                      proof_emitted=true\n";
        assert!(proof_omission(stdout, stderr).is_none());
        assert!(proof_omission("", "").is_none());
    }

    /// Reads a numeric column out of the rendered ASCII table.
    fn column(table: &str, name: &str) -> String {
        // Header cells are centre-padded, so match on the split cell rather
        // than the raw text.
        let header = table
            .lines()
            .find(|line| line.split('|').any(|cell| cell.trim() == "Mode"))
            .unwrap_or_else(|| panic!("no verification table header in {table}"));
        let index = header
            .split('|')
            .map(str::trim)
            .position(|cell| cell == name)
            .unwrap_or_else(|| panic!("no column `{name}` in {header}"));
        let data = table
            .lines()
            .find(|line| line.split('|').any(|cell| cell.trim() == "strict"))
            .unwrap_or_else(|| panic!("no strict row in {table}"));
        data.split('|')
            .map(str::trim)
            .nth(index)
            .expect("cell")
            .to_string()
    }

    #[test]
    fn verification_table_accounts_for_every_applicable_row() {
        // `artifact_mismatch`, `problem_missing` and `no_proof` used to land in
        // a literal `"Other"` lookup that nothing ever wrote to, so they
        // vanished while still inflating `Applicable`: a run whose proofs were
        // never checked printed a table whose columns did not add up and still
        // read as complete.
        let row = |generation: &str, status: &str| AuditRow {
            edition: "casc-j13".into(),
            division: "feq".into(),
            problem: "P.p".into(),
            system: "mrs".into(),
            timeout: 0,
            raw_stdout_path: String::new(),
            raw_stderr_path: String::new(),
            raw_stdout_sha256: String::new(),
            raw_stderr_sha256: String::new(),
            proof_path: String::new(),
            proof_sha256: String::new(),
            generation_status: generation.into(),
            generation_detail: String::new(),
            strict: CheckResult {
                status: status.into(),
                time_s: 0.0,
                detail: String::new(),
            },
            mrs: CheckResult::not_run(),
            ladder: CheckResult::not_run(),
            checks: "strict".into(),
            audit_time_s: 0.0,
        };
        let rows = [
            row("Theorem", "VerifiedGood"),
            row("Theorem", "VerifiedBad"),
            row("Theorem", "Unknown"),
            row("Theorem", "Timeout"),
            row("Theorem", "proof_omitted"),
            row("Theorem", "artifact_mismatch"),
            row("Theorem", "problem_missing"),
            row("Theorem", "no_proof"),
            row("Timeout", "not_run"),
        ];
        let refs = rows.iter().collect::<Vec<_>>();
        let strict_only = Checks {
            strict: true,
            mrs: false,
            ladder: false,
        };
        let table = format_verification_table(&refs, &strict_only);
        let applicable = column(&table, "Applicable");
        let total = [
            "VerifiedGood",
            "VerifiedBad",
            "Unknown",
            "Timeout",
            "Proof Omitted",
            "N/A: Model",
            "N/A: Incomplete",
            "Error",
            "Other",
        ]
        .iter()
        .map(|name| column(&table, name).parse::<usize>().unwrap())
        .sum::<usize>();
        assert_eq!(applicable, "8", "every Theorem row is applicable");
        assert_eq!(total, 9, "columns must cover every row: {table}");
        assert_eq!(column(&table, "Proof Omitted"), "1");
        assert_eq!(
            column(&table, "Other"),
            "3",
            "the three unnamed statuses must be counted, not dropped"
        );
    }

    /// Builds a one-row run directory holding `stdout`/`stderr` verbatim and
    /// runs [`audit_one`] over it, returning the resulting check status.
    ///
    /// The helper-level tests above pin the classification; this one pins the
    /// wiring, so dropping the `proof_omitted` branch from `audit_one` fails
    /// here rather than silently reverting the fix.
    fn audit_one_status(name: &str, stdout: &str, stderr: &str) -> String {
        let root = std::env::temp_dir().join(format!(
            "audit-omission-{}-{}-{:?}",
            std::process::id(),
            name,
            std::thread::current().id()
        ));
        let raw = root.join("raw").join("mrs").join("feq");
        fs::create_dir_all(&raw).expect("create raw dir");
        fs::write(raw.join("P+1.stdout"), stdout).expect("write stdout");
        fs::write(raw.join("P+1.stderr"), stderr).expect("write stderr");

        let run = RunRow {
            edition: "casc-j13".into(),
            division: "feq".into(),
            problem: "P+1".into(),
            system: "mrs".into(),
            timeout: 240,
            generation_status: "Theorem".into(),
            generation_detail: String::new(),
            raw_stdout_path: raw.join("P+1.stdout"),
            raw_stderr_path: raw.join("P+1.stderr"),
            expected_stdout_sha256: String::new(),
            expected_stderr_sha256: String::new(),
        };
        let args = Args {
            run_csv: root.join("run.csv"),
            problems_dir: root.clone(),
            output: root.join("out"),
            proover: PathBuf::from("unused"),
            eprover: None,
            vampire: None,
            checks: Checks {
                strict: true,
                mrs: false,
                ladder: false,
            },
            strict_time: 30,
            mrs_time: 10,
            ladder_time: 30,
            mrs_workers: 1,
            ladder_workers: 8,
            jobs: 1,
            subset: None,
            force: true,
        };
        let row = audit_one(&run, AuditRow::from_run(&run), &args);
        fs::remove_dir_all(&root).ok();
        row.strict.status
    }

    #[test]
    fn audit_one_reports_a_withheld_proof_as_proof_omitted() {
        // `MGT079+1` and `SET017+1`: `Theorem`, no `$false`, and the prover's
        // own telemetry saying it dropped the proof. This must not be `no_proof`,
        // which says proof extraction broke.
        let status = audit_one_status("omitted", OMITTED_STDOUT, OMITTED_STDERR);
        assert_eq!(status, "proof_omitted");
    }

    #[test]
    fn audit_one_still_calls_a_missing_proof_no_proof() {
        // `Theorem` with no `$false`, and nothing anywhere saying a proof was
        // dropped on purpose: proof extraction quietly produced nothing, which
        // is the anomaly `no_proof` is for.
        let stdout = "% SZS status Theorem for P+1\n\
             % Termination reason: Refutation\n\
             % Time elapsed: 1.000 s\n";
        let status = audit_one_status("anomalous", stdout, "% SZS detail result=Refutation\n");
        assert_eq!(status, "no_proof");
    }

    #[test]
    fn parses_selected_checks() {
        let checks = parse_checks("strict,ladder").unwrap();
        assert!(checks.strict);
        assert!(!checks.mrs);
        assert!(checks.ladder);
        assert_eq!(checks.names(), "strict,ladder");
    }

    #[test]
    fn rejects_run_csv_with_multiple_editions() {
        let path = std::env::temp_dir().join(format!(
            "audit-mixed-editions-{}-{:?}.csv",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::write(
            &path,
            "edition,division,problem,system,szs_status\n\
             casc-j13,FEQ,P1+1,mrs,Theorem\n\
             casc-30,FEQ,P1+1,mrs,Theorem\n",
        )
        .expect("write mixed-edition run CSV");

        let result = load_run_csv(&path);
        fs::remove_file(&path).ok();

        let error = result.expect_err("mixed-edition run must fail closed");
        assert!(
            error.contains("mixes editions"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn normalizes_proof_provenance_without_changing_derivation() {
        let input = "% Proof : /tmp/problem.p\ncnf(a, axiom, p, file('/tmp/problem.p', a)).\n";
        let output = normalize_proof(input, "TEST.p");
        assert!(output.contains("% Proof : Problems/TEST.p"));
        assert!(output.contains("file('Problems/TEST.p', a)"));
        assert!(!output.contains("/tmp/problem.p"));
    }

    #[test]
    fn csv_round_trip_preserves_quoted_fields() {
        let line = ["a", "detail, with \"quotes\"", "c"]
            .into_iter()
            .map(csv_escape)
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(
            parse_csv_line(&line),
            vec!["a", "detail, with \"quotes\"", "c"]
        );
    }

    #[test]
    fn summary_separates_model_rows_from_refutation_checks() {
        let row = |status: &str| AuditRow {
            edition: "casc-30".to_string(),
            division: "EPS".to_string(),
            problem: "P.p".to_string(),
            system: "mrs".to_string(),
            timeout: 120,
            raw_stdout_path: String::new(),
            raw_stderr_path: String::new(),
            raw_stdout_sha256: String::new(),
            raw_stderr_sha256: String::new(),
            proof_path: String::new(),
            proof_sha256: String::new(),
            generation_status: status.to_string(),
            generation_detail: String::new(),
            strict: CheckResult::not_run(),
            mrs: CheckResult::not_run(),
            ladder: CheckResult::not_run(),
            checks: String::new(),
            audit_time_s: 0.0,
        };
        let rows = vec![row("Satisfiable"), row("GaveUp"), row("Timeout")];
        let summary = render_summary(
            &rows,
            &Checks::all(),
            Path::new("audit.csv"),
            Path::new("audit-summary.txt"),
        );
        assert!(summary.contains("Division: EPS"));
        assert!(summary.contains("Satisfiable"));
        assert!(summary.contains("strict"));
        assert!(summary.contains("N/A: Model"));
        assert!(summary.contains("N/A: Incomplete"));
        assert_eq!(generation_scope("Satisfiable"), GenerationScope::Model);
    }
}
