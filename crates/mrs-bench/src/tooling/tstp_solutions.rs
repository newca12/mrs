//! Report-only audit of the SeeTPTP TSTP Solutions archive.
//!
//! The tool never mutates the archive and never rewrites proof syntax. It
//! caches raw listings/archives, extracts them with path validation, binds each
//! archived proof to the exact downloaded problem bundle, and records both the
//! independent strict-kernel verdict and the competition-style verification
//! verdict together with raw evidence and hashes.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clap::{Args, Subcommand};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wait_timeout::ChildExt;
use walkdir::WalkDir;

use super::{autosearch, bench};

type ToolResult<T> = Result<T, Box<dyn Error>>;

const SCHEMA: u32 = 1;
const DEFAULT_BASE_URL: &str = "https://seetptp.tptp.org";
const MAX_CACHED_TEXT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TARBALL_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Args, Debug)]
pub struct TstpSolutionsArgs {
    #[command(subcommand)]
    pub command: TstpSolutionsCommand,
}

#[derive(Subcommand, Debug)]
pub enum TstpSolutionsCommand {
    /// Fetch/cache SeeTPTP domain listings and write a problem census.
    Census(CensusArgs),
    /// Fetch selected problems, audit archived proofs, and write report-only artifacts.
    Audit(Box<AuditArgs>),
    /// Regenerate report.json/report.md/categorized.json from an existing manifest.
    Report(ReportArgs),
}

#[derive(Args, Debug)]
pub struct CensusArgs {
    /// SeeTPTP base URL.
    #[arg(long, default_value = DEFAULT_BASE_URL)]
    base_url: String,
    /// Resumable raw listing/archive cache.
    #[arg(long)]
    cache_dir: PathBuf,
    /// Output census JSON path.
    #[arg(long)]
    output: PathBuf,
    /// Comma-separated domain prefixes (default: every domain in the root listing).
    #[arg(long, value_delimiter = ',')]
    domains: Option<Vec<String>>,
    /// Do not perform network requests; use cache only.
    #[arg(long, default_value_t = false)]
    offline: bool,
    /// Re-fetch cached listings/archives.
    #[arg(long, default_value_t = false)]
    refresh: bool,
}

#[derive(Args, Debug)]
pub struct AuditArgs {
    /// SeeTPTP base URL.
    #[arg(long, default_value = DEFAULT_BASE_URL)]
    base_url: String,
    /// Resumable raw listing/archive cache.
    #[arg(long)]
    cache_dir: PathBuf,
    /// Fresh output directory for report-only artifacts and evidence.
    #[arg(long)]
    output: PathBuf,
    /// Comma-separated problem names, e.g. SYN343-1,PUZ001-1.
    #[arg(long, value_delimiter = ',')]
    problems: Option<Vec<String>>,
    /// File containing one problem name per line.
    #[arg(long)]
    problems_file: Option<PathBuf>,
    /// Comma-separated domains whose solved problem folders are selected.
    #[arg(long, value_delimiter = ',')]
    domains: Option<Vec<String>>,
    /// Select every solved problem in the selected domains.
    #[arg(long, default_value_t = false)]
    all: bool,
    /// Stop after selecting this many problems (0 = unlimited).
    #[arg(long, default_value_t = 0)]
    limit_problems: usize,
    /// Audit at most this many solution files per problem (0 = all).
    #[arg(long, default_value_t = 0)]
    limit_solutions: usize,
    /// Comma-separated archived proof filenames; only these files are audited.
    #[arg(long, value_delimiter = ',')]
    solutions: Option<Vec<String>>,
    /// Strict/competition prover executable.
    #[arg(long, default_value = "target/debug/mrs-proover")]
    proover: PathBuf,
    /// Strict-kernel budget in seconds.
    #[arg(long, default_value_t = 10)]
    strict_time: u64,
    /// Competition-mode budget in seconds.
    #[arg(long, default_value_t = 10)]
    competition_time: u64,
    /// Competition-mode worker count.
    #[arg(long, default_value_t = 1)]
    competition_workers: usize,
    /// Per-process address-space budget in MiB.
    #[arg(long, default_value_t = 2048)]
    memory_mb: u64,
    /// Optional TPTP library root for include fallback (downloaded bundles are used first).
    #[arg(long)]
    tptp_root: Option<PathBuf>,
    /// Optional GDV executable for a controlled baseline rerun.
    #[arg(long)]
    gdv: Option<PathBuf>,
    /// GDV -y unacceptability mode.
    #[arg(long, default_value_t = 1)]
    gdv_mode: u32,
    /// GDV per-check time limit in seconds.
    #[arg(long, default_value_t = 10)]
    gdv_time: u64,
    /// Hard wall-clock limit for one GDV process in seconds.
    #[arg(long, default_value_t = 60)]
    gdv_wall_time: u64,
    /// Run GDV on at most this many in-scope solutions (0 = all).
    #[arg(long, default_value_t = 0)]
    gdv_max: usize,
    /// Do not perform network requests; use cache only.
    #[arg(long, default_value_t = false)]
    offline: bool,
    /// Re-fetch cached listings/archives.
    #[arg(long, default_value_t = false)]
    refresh: bool,
}

#[derive(Args, Debug)]
pub struct ReportArgs {
    /// Existing manifest.json written by an audit.
    #[arg(long)]
    manifest: PathBuf,
    /// Output directory for report.json/report.md/categorized.json.
    #[arg(long)]
    output: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Census {
    schema: u32,
    source: String,
    generated_at_unix: u64,
    root_html_sha256: Option<String>,
    domains: Vec<DomainCensus>,
    summary: CensusSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CensusSummary {
    domains: usize,
    solved_problem_folders: usize,
    unsolved_markers: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DomainCensus {
    domain: String,
    listing_sha256: Option<String>,
    solved_problems: Vec<String>,
    unsolved_problems: Vec<String>,
}

#[derive(Debug, Clone)]
struct CachedFile {
    path: PathBuf,
    sha256: String,
}

struct Cache {
    root: PathBuf,
    base_url: String,
    offline: bool,
    refresh: bool,
}

impl Cache {
    fn new(root: PathBuf, base_url: &str, offline: bool, refresh: bool) -> ToolResult<Self> {
        if offline && refresh {
            return Err("--offline and --refresh are mutually exclusive".into());
        }
        fs::create_dir_all(&root)?;
        Ok(Self {
            root,
            base_url: base_url.trim_end_matches('/').to_owned(),
            offline,
            refresh,
        })
    }

    fn listing_path(&self, relative: &str) -> ToolResult<PathBuf> {
        let relative = safe_relative(relative)?;
        Ok(self.root.join("listings").join(relative))
    }

    fn archive_path(&self, relative: &str) -> ToolResult<PathBuf> {
        let relative = safe_relative(relative)?;
        Ok(self.root.join("archives").join(relative))
    }

    fn materialized_path(&self, relative: &str) -> ToolResult<PathBuf> {
        let relative = safe_relative(relative)?;
        Ok(self.root.join("materialized").join(relative))
    }

    fn fetch(
        &self,
        url_path: &str,
        destination: PathBuf,
        max_bytes: u64,
    ) -> ToolResult<CachedFile> {
        if destination.is_file() && !self.refresh {
            let bytes = fs::read(&destination)?;
            if bytes.len() as u64 > max_bytes {
                return Err(
                    format!("cached file {} exceeds byte limit", destination.display()).into(),
                );
            }
            return Ok(CachedFile {
                path: destination,
                sha256: hex_digest(&bytes),
            });
        }
        if self.offline {
            return Err(format!(
                "offline cache miss for {} ({})",
                url_path,
                destination.display()
            )
            .into());
        }
        let parent = destination
            .parent()
            .ok_or_else(|| format!("cache path has no parent: {}", destination.display()))?;
        fs::create_dir_all(parent)?;
        let temporary = destination.with_extension(format!("tmp-{}", std::process::id()));
        let _ = fs::remove_file(&temporary);
        let url = format!("{}{}", self.base_url, url_path);
        let status = Command::new("curl")
            .args(["-m", "120", "-fsSL", "--retry", "2", "-o"])
            .arg(&temporary)
            .arg(&url)
            .status();
        let status = match status {
            Ok(status) => status,
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                return Err(format!("failed to execute curl for {url}: {error}").into());
            }
        };
        if !status.success() {
            let _ = fs::remove_file(&temporary);
            return Err(format!("curl failed for {url}: status {status}").into());
        }
        let metadata = fs::metadata(&temporary)?;
        if metadata.len() > max_bytes {
            let _ = fs::remove_file(&temporary);
            return Err(format!("download exceeds byte limit: {url}").into());
        }
        if destination.exists() {
            fs::remove_file(&destination)?;
        }
        fs::rename(&temporary, &destination)?;
        let bytes = fs::read(&destination)?;
        Ok(CachedFile {
            path: destination,
            sha256: hex_digest(&bytes),
        })
    }

    fn fetch_text(&self, url_path: &str, destination: PathBuf) -> ToolResult<(CachedFile, String)> {
        let file = self.fetch(url_path, destination, MAX_CACHED_TEXT_BYTES)?;
        let text = fs::read_to_string(&file.path)?;
        Ok((file, text))
    }
}

pub fn run(args: TstpSolutionsArgs) -> ToolResult<()> {
    match args.command {
        TstpSolutionsCommand::Census(args) => run_census(args),
        TstpSolutionsCommand::Audit(args) => run_audit(*args),
        TstpSolutionsCommand::Report(args) => run_report(args),
    }
}

fn run_census(args: CensusArgs) -> ToolResult<()> {
    let cache = Cache::new(
        args.cache_dir.clone(),
        &args.base_url,
        args.offline,
        args.refresh,
    )?;
    let root_path = cache.listing_path("root.html")?;
    let (root_file, root_html) =
        cache.fetch_text("/?folder=TPTPWorld/TSTP/Solutions/", root_path)?;
    let listed_domains = parse_domains(&root_html);
    let selected: Vec<String> = match args.domains {
        Some(domains) => {
            let mut result = Vec::new();
            for domain in domains {
                let domain = domain.trim().to_ascii_uppercase();
                if domain.is_empty() {
                    continue;
                }
                validate_component(&domain, "domain")?;
                if !result.contains(&domain) {
                    result.push(domain);
                }
            }
            result
        }
        None => listed_domains,
    };
    if selected.is_empty() {
        return Err("no domains selected".into());
    }
    let mut domains = Vec::with_capacity(selected.len());
    let mut solved = 0usize;
    let mut unsolved = 0usize;
    for domain in selected {
        let path = cache.listing_path(&format!("domain/{domain}.html"))?;
        let (listing_file, html) = cache.fetch_text(
            &format!("/?folder=TPTPWorld/TSTP/Solutions/{domain}/"),
            path,
        )?;
        let entries = parse_domain_problems(&html, &domain)?;
        solved += entries.0.len();
        unsolved += entries.1.len();
        domains.push(DomainCensus {
            domain,
            listing_sha256: Some(listing_file.sha256),
            solved_problems: entries.0,
            unsolved_problems: entries.1,
        });
    }
    let census = Census {
        schema: SCHEMA,
        source: cache.base_url,
        generated_at_unix: now_unix(),
        root_html_sha256: Some(root_file.sha256),
        summary: CensusSummary {
            domains: domains.len(),
            solved_problem_folders: solved,
            unsolved_markers: unsolved,
        },
        domains,
    };
    write_json_atomic(&args.output, &census)?;
    println!(
        "census: {} domains, {} solved problem folders, {} unsolved markers -> {}",
        census.summary.domains,
        census.summary.solved_problem_folders,
        census.summary.unsolved_markers,
        args.output.display()
    );
    Ok(())
}

fn run_audit(args: AuditArgs) -> ToolResult<()> {
    if args.strict_time == 0 || args.competition_time == 0 {
        return Err("--strict-time and --competition-time must be positive".into());
    }
    if args.competition_workers == 0 || !(512..=8192).contains(&args.memory_mb) {
        return Err("positive workers and memory 512..=8192 MiB are required".into());
    }
    if args.gdv.is_some() && (args.gdv_time == 0 || args.gdv_wall_time == 0) {
        return Err("--gdv-time and --gdv-wall-time must be positive when --gdv is used".into());
    }
    if let Some(solutions) = &args.solutions {
        for solution in solutions {
            validate_component(solution.trim(), "solution file")?;
        }
    }
    let proover = args.proover.canonicalize()?;
    if !proover.is_file() {
        return Err(format!("prover is not a file: {}", proover.display()).into());
    }
    let gdv = args
        .gdv
        .as_ref()
        .map(|path| -> ToolResult<PathBuf> {
            let path = path.canonicalize()?;
            if !path.is_file() {
                return Err(format!("GDV is not a file: {}", path.display()).into());
            }
            Ok(path)
        })
        .transpose()?;
    let tptp_root = args
        .tptp_root
        .as_ref()
        .map(|path| -> ToolResult<PathBuf> {
            let path = path.canonicalize()?;
            if !path.is_dir() {
                return Err(format!("TPTP root is not a directory: {}", path.display()).into());
            }
            Ok(path)
        })
        .transpose()?;
    if args.output.exists() {
        return Err("use a fresh --output; historical audit evidence is never overwritten".into());
    }
    let output = resolve_fresh_directory(&args.output)?;
    let cache = Cache::new(
        args.cache_dir.clone(),
        &args.base_url,
        args.offline,
        args.refresh,
    )?;
    let selected_problems = select_problems(&args, &cache)?;
    if selected_problems.is_empty() {
        return Err("no problems selected".into());
    }
    let selected_problems: Vec<ProblemRef> = if args.limit_problems > 0 {
        selected_problems
            .into_iter()
            .take(args.limit_problems)
            .collect()
    } else {
        selected_problems
    };

    fs::create_dir_all(&output)?;
    fs::create_dir_all(output.join("evidence/raw"))?;
    fs::create_dir_all(output.join("evidence/verdicts"))?;
    fs::create_dir_all(output.join("proposed-repairs"))?;

    let eprover_info = discover_atp_binary("eprover");
    let vampire_info = discover_atp_binary("vampire");
    let atp_paths = AtpToolPaths {
        eprover: eprover_info.as_ref().map(|info| info.path.clone()),
        vampire: vampire_info.as_ref().map(|info| info.path.clone()),
    };
    let prover_sha256 = bench::sha256_file(&proover)?;
    let gdv_sha256 = gdv.as_deref().map(bench::sha256_file).transpose()?;
    let gdv_git_commit = gdv
        .as_deref()
        .and_then(Path::parent)
        .and_then(git_revision_in_dir);
    let gdv_jjparser_git_commit = gdv
        .as_deref()
        .and_then(Path::parent)
        .and_then(|dir| git_revision_in_dir(&dir.join("JJParser")));
    let identity = json!({
        "schema": SCHEMA,
        "kind": "report-only TSTP Solutions archive audit",
        "policy": "archive bytes are never mutated; proofs are never rewritten; unsupported/unknown outcomes are reported separately; any repaired artifact belongs under proposed-repairs and is not used during audit",
        "generated_at_unix": now_unix(),
        "base_url": cache.base_url,
        "cache_dir": cache.root,
        "tool_sha256": bench::sha256_file(&std::env::current_exe()?)?,
        "prover_path": proover,
        "prover_sha256": prover_sha256,
        "atp_backends": {
            "mrs": {
                "kind": "in-process mrs-search embedded in mrs-proover",
                "embedded_in_prover_sha256": prover_sha256,
            },
            "eprover": eprover_info.as_ref().map(atp_binary_json),
            "vampire": vampire_info.as_ref().map(atp_binary_json),
            "vampire_fmb": vampire_info.as_ref().map(atp_binary_json),
        },
        "gdv_path": gdv,
        "gdv_sha256": gdv_sha256,
        "gdv_git_commit": gdv_git_commit,
        "gdv_jjparser_git_commit": gdv_jjparser_git_commit,
        "gdv_mode": gdv.as_ref().map(|_| args.gdv_mode),
        "gdv_time_seconds": gdv.as_ref().map(|_| args.gdv_time),
        "gdv_wall_time_seconds": gdv.as_ref().map(|_| args.gdv_wall_time),
        "strict_time_seconds": args.strict_time,
        "competition_time_seconds": args.competition_time,
        "competition_workers": args.competition_workers,
        "memory_mb": args.memory_mb,
        "tptp_root": tptp_root,
        "selected_problems": selected_problems.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
        "limit_solutions": args.limit_solutions,
        "selected_solution_filenames": args.solutions,
        "gdv_max": args.gdv_max,
        "offline": args.offline,
        "refresh": args.refresh,
        "git_commit": git_output(&["rev-parse", "HEAD"]),
        "git_dirty": !git_output(&["status", "--porcelain", "--untracked-files=no"]).is_empty(),
        "scope": "v1 FOF/CNF refutations only; Alethe/S-expression, TFF/THF/TCF/TPI, connection-matrix, model/assumption/assurance and model-certificate artifacts are classified as unsupported/out of scope, not rejected as unsound",
    });
    write_json_atomic(&output.join("identity.json"), &identity)?;

    let mut records = Vec::new();
    let mut gdv_runs = 0usize;
    for problem_ref in &selected_problems {
        let domain_dir = output.join("evidence/raw").join(&problem_ref.domain);
        let problem_evidence_dir = domain_dir.join(&problem_ref.problem);
        fs::create_dir_all(&problem_evidence_dir)?;
        let problem_bundle = match ensure_problem_bundle(&cache, problem_ref) {
            Ok(bundle) => bundle,
            Err(error) => {
                let record = infrastructure_record(problem_ref, format!("problem bundle: {error}"));
                append_record(&output, &mut records, record)?;
                continue;
            }
        };
        let problem_archive_evidence = problem_evidence_dir.join("problem.tgz");
        let problem_archive_cache = cache.archive_path(&format!(
            "problems/{}/{}.tgz",
            problem_ref.domain, problem_ref.problem
        ))?;
        fs::copy(&problem_archive_cache, &problem_archive_evidence)?;
        let evidence_problem_dir = problem_evidence_dir.join("problem");
        remove_dir_if_exists(&evidence_problem_dir)?;
        copy_directory_regular_files(&problem_bundle.materialized_dir, &evidence_problem_dir)?;
        let problem_bytes = fs::read(&problem_bundle.main_path)?;
        let problem_text = String::from_utf8_lossy(&problem_bytes).into_owned();
        let problem_metadata = parse_problem_metadata(&problem_text);
        let problem_inspection = inspect_problem_bundle(&problem_bundle)?;
        let problem_main_relative = problem_bundle
            .main_path
            .strip_prefix(&problem_bundle.materialized_dir)?
            .to_string_lossy()
            .replace('\\', "/");

        let solutions = match ensure_solution_archive(&cache, problem_ref) {
            Ok(solutions) => solutions,
            Err(error) => {
                let record =
                    infrastructure_record(problem_ref, format!("solution archive: {error}"));
                append_record(&output, &mut records, record)?;
                continue;
            }
        };
        let solution_archive_cache = cache.archive_path(&format!(
            "solutions/{}/{}.tgz",
            problem_ref.domain, problem_ref.problem
        ))?;
        fs::copy(
            &solution_archive_cache,
            problem_evidence_dir.join("solutions.tgz"),
        )?;
        let mut solution_files = solutions;
        solution_files.sort_by(|a, b| a.filename.cmp(&b.filename));
        if let Some(selected) = &args.solutions {
            solution_files.retain(|solution| {
                selected
                    .iter()
                    .any(|selected| selected.trim() == solution.filename)
            });
        }
        if args.limit_solutions > 0 {
            solution_files.truncate(args.limit_solutions);
        }
        if solution_files.is_empty() {
            let detail = if let Some(selected) = &args.solutions {
                format!(
                    "solution archive has none of the selected files: {}",
                    selected.join(",")
                )
            } else {
                "solution archive contains no proof files".into()
            };
            let record = infrastructure_record(problem_ref, detail);
            append_record(&output, &mut records, record)?;
            continue;
        }
        for solution in solution_files {
            let proof_evidence_dir = problem_evidence_dir.join(&solution.filename);
            fs::create_dir_all(&proof_evidence_dir)?;
            let proof_raw_path = proof_evidence_dir.join("proof.s");
            fs::copy(&solution.path, &proof_raw_path)?;
            let proof_bytes = fs::read(&proof_raw_path)?;
            let proof_sha = hex_digest(&proof_bytes);
            let proof_text = String::from_utf8_lossy(&proof_bytes).into_owned();
            let proof_metadata = parse_proof_metadata(&proof_text);
            let version_drift = version_drift(&proof_metadata, &problem_metadata);
            let inspection = inspect_proof(&proof_text);
            let scope_exclusion = proof_scope_exclusion(&proof_metadata, &solution.filename);
            let verdict_dir = output
                .join("evidence/verdicts")
                .join(&problem_ref.domain)
                .join(&problem_ref.problem)
                .join(safe_filename_component(&solution.filename));
            fs::create_dir_all(&verdict_dir)?;

            let mut record = AuditRecord {
                schema: SCHEMA,
                solution_id: format!(
                    "{}/{}/{}",
                    problem_ref.domain, problem_ref.problem, solution.filename
                ),
                domain: problem_ref.domain.clone(),
                problem: problem_ref.problem.clone(),
                proof_file: solution.filename.clone(),
                source_folder_url: format!(
                    "{}/?folder=TPTPWorld/TSTP/Solutions/{}/{}/",
                    cache.base_url,
                    problem_ref.domain,
                    percent_encode_segment(&problem_ref.problem)
                ),
                source_file_url: format!(
                    "{}/file/TPTPWorld/TSTP/Solutions/{}/{}/{}",
                    cache.base_url,
                    problem_ref.domain,
                    percent_encode_segment(&problem_ref.problem),
                    percent_encode_segment(&solution.filename)
                ),
                proof: ArtifactInfo {
                    path: format!(
                        "evidence/raw/{}/{}/{}/proof.s",
                        problem_ref.domain, problem_ref.problem, solution.filename
                    ),
                    sha256: proof_sha.clone(),
                    bytes: proof_bytes.len() as u64,
                    source_archive_path: format!(
                        "evidence/raw/{}/{}/solutions.tgz",
                        problem_ref.domain, problem_ref.problem
                    ),
                    source_archive_url: format!(
                        "{}/download/TPTPWorld/TSTP/Solutions/{}/{}/",
                        cache.base_url,
                        problem_ref.domain,
                        percent_encode_segment(&problem_ref.problem)
                    ),
                    source_archive_sha256: solution.archive_sha256.clone(),
                    source_archive_bytes: solution.archive_bytes,
                },
                problem_artifact: ProblemArtifactInfo {
                    main_path: format!(
                        "evidence/raw/{}/{}/problem/{}",
                        problem_ref.domain, problem_ref.problem, problem_main_relative
                    ),
                    main_sha256: problem_bundle.main_sha256.clone(),
                    main_bytes: problem_bundle.main_bytes,
                    archive_path: format!(
                        "evidence/raw/{}/{}/problem.tgz",
                        problem_ref.domain, problem_ref.problem
                    ),
                    archive_url: format!(
                        "{}/download/TPTPWorld/TPTP/Problems/{}/{}.p",
                        cache.base_url,
                        problem_ref.domain,
                        percent_encode_segment(&problem_ref.problem)
                    ),
                    archive_sha256: problem_bundle.archive_sha256.clone(),
                    archive_bytes: problem_bundle.archive_bytes,
                    files: problem_bundle.files.clone(),
                },
                proof_metadata,
                problem_metadata: problem_metadata.clone(),
                version_drift,
                scope: ScopeInfo {
                    in_scope: scope_exclusion.is_none()
                        && inspection.supported
                        && problem_inspection.supported
                        && inspection.has_false_root,
                    proof_dialect: inspection.dialect.clone(),
                    problem_dialect: problem_inspection.dialect.clone(),
                    unsupported_reason: scope_exclusion
                        .or_else(|| inspection.unsupported_reason.clone())
                        .or_else(|| problem_inspection.unsupported_reason.clone()),
                    proof_parse_error: inspection.parse_error.clone(),
                    proof_fof_nodes: inspection.fof,
                    proof_cnf_nodes: inspection.cnf,
                    proof_other_dialect_nodes: inspection.other_dialects.clone(),
                    proof_has_false_root: inspection.has_false_root,
                    proof_line_prefixed: inspection.line_prefixed,
                    sniffed_proof_keywords: inspection.sniffed_keywords.clone(),
                    problem_parse_error: problem_inspection.parse_error.clone(),
                    problem_bundle_files: problem_bundle.files.len(),
                },
                strict: None,
                competition: None,
                gdv: None,
                category: String::new(),
                subcategory: String::new(),
                unsound_candidate: false,
                disagreements: Vec::new(),
                infrastructure_errors: Vec::new(),
                notes: Vec::new(),
                evidence_dir: relative_evidence_path(&output, &verdict_dir),
            };
            record.notes.extend(metadata_notes(&record, &proof_text));
            write_evidence_artifact(&verdict_dir, &record)?;

            if !record.scope.in_scope {
                record.category = "unsupported".into();
                record.subcategory = unsupported_subcategory(&record);
            } else {
                match run_proover(
                    &proover,
                    &proof_raw_path,
                    &problem_bundle.main_path,
                    &verdict_dir,
                    false,
                    None,
                    args.strict_time,
                    args.memory_mb,
                    tptp_root.as_deref(),
                    &atp_paths,
                    &proof_sha,
                    &problem_bundle.main_sha256,
                ) {
                    Ok(run) => record.strict = Some(run),
                    Err(error) => {
                        let detail = format!("strict verifier invocation failed: {error}");
                        record.notes.push(detail.clone());
                        record.infrastructure_errors.push(detail);
                    }
                }
                match run_proover(
                    &proover,
                    &proof_raw_path,
                    &problem_bundle.main_path,
                    &verdict_dir,
                    true,
                    Some(args.competition_workers),
                    args.competition_time,
                    args.memory_mb,
                    tptp_root.as_deref(),
                    &atp_paths,
                    &proof_sha,
                    &problem_bundle.main_sha256,
                ) {
                    Ok(run) => record.competition = Some(run),
                    Err(error) => {
                        let detail = format!("competition verifier invocation failed: {error}");
                        record.notes.push(detail.clone());
                        record.infrastructure_errors.push(detail);
                    }
                }

                if let Some(gdv) = gdv.as_deref() {
                    let within_gdv_limit = args.gdv_max == 0 || gdv_runs < args.gdv_max;
                    if within_gdv_limit {
                        gdv_runs += 1;
                        match run_gdv(
                            gdv,
                            &proof_raw_path,
                            &problem_bundle.main_path,
                            &verdict_dir,
                            args.gdv_mode,
                            args.gdv_time,
                            args.gdv_wall_time,
                        ) {
                            Ok(gdv_run) => {
                                record.gdv = Some(gdv_run);
                            }
                            Err(error) => {
                                let detail = format!("GDV invocation failed: {error}");
                                record.notes.push(detail.clone());
                                record.infrastructure_errors.push(detail);
                            }
                        }
                    }
                }
                classify_record(&mut record);
            }
            append_record(&output, &mut records, record)?;
        }
    }

    let manifest = ManifestFile {
        schema: SCHEMA,
        records: records.clone(),
    };
    write_json_atomic(&output.join("manifest.json"), &manifest)?;
    let jsonl_path = output.join("manifest.jsonl");
    let mut jsonl = File::create(&jsonl_path)?;
    for record in &records {
        serde_json::to_writer(&mut jsonl, record)?;
        jsonl.write_all(b"\n")?;
    }
    write_reports(&output, &records)?;
    println!(
        "TSTP Solutions audit: {} records, {} candidate unsound, {} disagreements -> {}",
        records.len(),
        records.iter().filter(|r| r.unsound_candidate).count(),
        records
            .iter()
            .filter(|r| !r.disagreements.is_empty())
            .count(),
        output.display()
    );
    Ok(())
}

fn run_report(args: ReportArgs) -> ToolResult<()> {
    let manifest: ManifestFile = serde_json::from_slice(&fs::read(&args.manifest)?)?;
    fs::create_dir_all(&args.output)?;
    write_reports(&args.output, &manifest.records)?;
    println!("report regenerated -> {}", args.output.display());
    Ok(())
}

fn append_record(
    output: &Path,
    records: &mut Vec<AuditRecord>,
    record: AuditRecord,
) -> ToolResult<()> {
    records.push(record);
    let manifest = ManifestFile {
        schema: SCHEMA,
        records: records.clone(),
    };
    write_json_atomic(&output.join("manifest.json"), &manifest)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestFile {
    schema: u32,
    records: Vec<AuditRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProblemRef {
    domain: String,
    problem: String,
    name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArtifactInfo {
    path: String,
    sha256: String,
    bytes: u64,
    #[serde(default)]
    source_archive_path: String,
    #[serde(default)]
    source_archive_url: String,
    #[serde(default)]
    source_archive_sha256: String,
    #[serde(default)]
    source_archive_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProblemArtifactInfo {
    main_path: String,
    main_sha256: String,
    main_bytes: u64,
    #[serde(default)]
    archive_path: String,
    #[serde(default)]
    archive_url: String,
    archive_sha256: String,
    #[serde(default)]
    archive_bytes: u64,
    files: Vec<BundleFileInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BundleFileInfo {
    path: String,
    sha256: String,
    bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProofMetadata {
    file: Option<String>,
    problem: Option<String>,
    tptp_version: Option<String>,
    result: Option<String>,
    output: Option<String>,
    szs_type: Option<String>,
    format: Option<String>,
    command: Option<String>,
    wc_limit: Option<String>,
    cpu_limit: Option<String>,
    system: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ProblemMetadata {
    file: Option<String>,
    tptp_version: Option<String>,
    status: Option<String>,
    spc: Option<String>,
    domain: Option<String>,
    problem: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScopeInfo {
    in_scope: bool,
    proof_dialect: String,
    problem_dialect: String,
    unsupported_reason: Option<String>,
    proof_parse_error: Option<String>,
    proof_fof_nodes: usize,
    proof_cnf_nodes: usize,
    proof_other_dialect_nodes: BTreeMap<String, usize>,
    proof_has_false_root: bool,
    proof_line_prefixed: bool,
    sniffed_proof_keywords: Vec<String>,
    problem_parse_error: Option<String>,
    problem_bundle_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VerdictRun {
    command: String,
    status: String,
    raw_status: Option<String>,
    reason: Option<String>,
    subcategory: Option<String>,
    exit_code: Option<i32>,
    timed_out: bool,
    elapsed_ms: u64,
    stdout_path: String,
    stdout_sha256: String,
    stderr_path: String,
    stderr_sha256: String,
    input_identity: Option<Value>,
    input_identity_binds_proof: bool,
    input_identity_binds_problem: bool,
    step_counts: BTreeMap<String, usize>,
    non_sound_steps: Vec<String>,
    workers: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GdvRun {
    command: String,
    working_dir: Option<String>,
    mode: u32,
    time_limit_seconds: u64,
    status: String,
    outcome_class: String,
    reason: Option<String>,
    exit_code: Option<i32>,
    timed_out: bool,
    elapsed_ms: u64,
    stdout_path: String,
    stdout_sha256: String,
    stderr_path: String,
    stderr_sha256: String,
    environment_failure_lines: Vec<String>,
    failure_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuditRecord {
    schema: u32,
    solution_id: String,
    domain: String,
    problem: String,
    proof_file: String,
    source_folder_url: String,
    source_file_url: String,
    proof: ArtifactInfo,
    problem_artifact: ProblemArtifactInfo,
    proof_metadata: ProofMetadata,
    problem_metadata: ProblemMetadata,
    version_drift: bool,
    scope: ScopeInfo,
    strict: Option<VerdictRun>,
    competition: Option<VerdictRun>,
    gdv: Option<GdvRun>,
    category: String,
    subcategory: String,
    unsound_candidate: bool,
    disagreements: Vec<String>,
    infrastructure_errors: Vec<String>,
    notes: Vec<String>,
    evidence_dir: String,
}

fn infrastructure_record(problem_ref: &ProblemRef, detail: String) -> AuditRecord {
    AuditRecord {
        schema: SCHEMA,
        solution_id: format!("{}/{}", problem_ref.domain, problem_ref.problem),
        domain: problem_ref.domain.clone(),
        problem: problem_ref.problem.clone(),
        proof_file: String::new(),
        source_folder_url: String::new(),
        source_file_url: String::new(),
        proof: ArtifactInfo {
            path: String::new(),
            sha256: String::new(),
            bytes: 0,
            source_archive_path: String::new(),
            source_archive_url: String::new(),
            source_archive_sha256: String::new(),
            source_archive_bytes: 0,
        },
        problem_artifact: ProblemArtifactInfo {
            main_path: String::new(),
            main_sha256: String::new(),
            main_bytes: 0,
            archive_path: String::new(),
            archive_url: String::new(),
            archive_sha256: String::new(),
            archive_bytes: 0,
            files: Vec::new(),
        },
        proof_metadata: empty_proof_metadata(),
        problem_metadata: empty_problem_metadata(),
        version_drift: false,
        scope: ScopeInfo {
            in_scope: false,
            proof_dialect: "not-inspected".into(),
            problem_dialect: "not-inspected".into(),
            unsupported_reason: Some(detail.clone()),
            proof_parse_error: None,
            proof_fof_nodes: 0,
            proof_cnf_nodes: 0,
            proof_other_dialect_nodes: BTreeMap::new(),
            proof_has_false_root: false,
            proof_line_prefixed: false,
            sniffed_proof_keywords: Vec::new(),
            problem_parse_error: None,
            problem_bundle_files: 0,
        },
        strict: None,
        competition: None,
        gdv: None,
        category: "infrastructure_error".into(),
        subcategory: "fetch_or_extract".into(),
        unsound_candidate: false,
        disagreements: Vec::new(),
        infrastructure_errors: vec![detail.clone()],
        notes: vec![detail],
        evidence_dir: String::new(),
    }
}

fn select_problems(args: &AuditArgs, cache: &Cache) -> ToolResult<Vec<ProblemRef>> {
    let mut explicit = Vec::new();
    if let Some(problems) = &args.problems {
        explicit.extend(
            problems
                .iter()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty()),
        );
    }
    if let Some(path) = &args.problems_file {
        let text = fs::read_to_string(path)?;
        explicit.extend(
            text.lines()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty() && !line.starts_with('#')),
        );
    }
    if !explicit.is_empty() {
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        for value in explicit {
            let problem_ref = parse_problem_ref(&value)?;
            if seen.insert(problem_ref.name.clone()) {
                result.push(problem_ref);
            }
        }
        return Ok(result);
    }
    if args.domains.is_none() && !args.all {
        return Err("select problems with --problems/--problems-file, --domains, or --all".into());
    }
    let domains = if args.all && args.domains.is_none() {
        let root_path = cache.listing_path("root.html")?;
        let (_, root_html) = cache.fetch_text("/?folder=TPTPWorld/TSTP/Solutions/", root_path)?;
        parse_domains(&root_html)
    } else {
        args.domains
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|domain| domain.trim().to_ascii_uppercase())
            .filter(|domain| !domain.is_empty())
            .collect()
    };
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for domain in domains {
        validate_component(&domain, "domain")?;
        let path = cache.listing_path(&format!("domain/{domain}.html"))?;
        let (_, html) = cache.fetch_text(
            &format!("/?folder=TPTPWorld/TSTP/Solutions/{domain}/"),
            path,
        )?;
        let (solved, _) = parse_domain_problems(&html, &domain)?;
        for problem in solved {
            let name = format!("{domain}/{problem}");
            if seen.insert(name.clone()) {
                result.push(ProblemRef {
                    domain: domain.clone(),
                    problem,
                    name,
                });
            }
        }
    }
    Ok(result)
}

fn parse_problem_ref(value: &str) -> ToolResult<ProblemRef> {
    let (domain, problem) = if let Some((domain, problem)) = value.split_once('/') {
        (
            domain.trim().to_ascii_uppercase(),
            problem.trim().to_owned(),
        )
    } else {
        let problem = value.trim().to_owned();
        if problem.len() < 3 || !problem[..3].bytes().all(|byte| byte.is_ascii_alphabetic()) {
            return Err(format!("cannot infer domain from problem name: {value}").into());
        }
        (problem[..3].to_ascii_uppercase(), problem)
    };
    validate_component(&domain, "domain")?;
    validate_component(&problem, "problem")?;
    Ok(ProblemRef {
        name: format!("{domain}/{problem}"),
        domain,
        problem,
    })
}

fn parse_domains(html: &str) -> Vec<String> {
    let mut domains = Vec::new();
    for attributes in anchor_attributes(html) {
        let Some(class) = attributes.get("class") else {
            continue;
        };
        if !class.split_whitespace().any(|value| value == "item") {
            continue;
        }
        let Some(title) = attributes.get("title") else {
            continue;
        };
        let decoded = html_unescape(title);
        let domain = decoded
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        if domain.len() == 3
            && domain.bytes().all(|byte| byte.is_ascii_uppercase())
            && !domains.contains(&domain)
        {
            domains.push(domain);
        }
    }
    domains
}

fn parse_domain_problems(html: &str, domain: &str) -> ToolResult<(Vec<String>, Vec<String>)> {
    let mut solved = Vec::new();
    let mut unsolved = Vec::new();
    for attributes in anchor_attributes(html) {
        let Some(class) = attributes.get("class") else {
            continue;
        };
        if !class.split_whitespace().any(|value| value == "item") {
            continue;
        }
        let Some(title) = attributes.get("title") else {
            continue;
        };
        let title = html_unescape(title);
        let is_unsolved = class.split_whitespace().any(|value| value == "unsolved")
            || title.ends_with(": no solutions");
        let problem = title
            .split(':')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        if problem.is_empty() || !problem.starts_with(domain) {
            continue;
        }
        if validate_component(&problem, "problem").is_err() {
            continue;
        }
        if is_unsolved {
            if !unsolved.contains(&problem) {
                unsolved.push(problem);
            }
        } else if !solved.contains(&problem) {
            solved.push(problem);
        }
    }
    Ok((solved, unsolved))
}

fn anchor_attributes(html: &str) -> Vec<BTreeMap<String, String>> {
    let anchor = Regex::new(r#"(?s)<a\s+([^>]*)>"#).expect("valid anchor regex");
    let attribute =
        Regex::new(r#"([A-Za-z0-9_-]+)\s*=\s*"([^"]*)""#).expect("valid attribute regex");
    let mut result = Vec::new();
    for capture in anchor.captures_iter(html) {
        let mut map = BTreeMap::new();
        for attribute_capture in attribute.captures_iter(&capture[1]) {
            map.insert(
                attribute_capture[1].to_ascii_lowercase(),
                attribute_capture[2].to_owned(),
            );
        }
        result.push(map);
    }
    result
}

fn html_unescape(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn ensure_problem_bundle(cache: &Cache, problem_ref: &ProblemRef) -> ToolResult<ProblemBundle> {
    let archive_rel = format!(
        "problems/{}/{}.tgz",
        problem_ref.domain, problem_ref.problem
    );
    let archive_path = cache.archive_path(&archive_rel)?;
    let url_path = format!(
        "/download/TPTPWorld/TPTP/Problems/{}/{}.p",
        problem_ref.domain,
        percent_encode_segment(&problem_ref.problem)
    );
    let archive = cache.fetch(&url_path, archive_path, MAX_TARBALL_BYTES)?;
    let entries = validate_tarball(&archive.path)?;
    let materialized = cache.materialized_path(&format!(
        "problems/{}/{}",
        problem_ref.domain, problem_ref.problem
    ))?;
    remove_dir_if_exists(&materialized)?;
    fs::create_dir_all(&materialized)?;
    let extracted = extract_tarball(&archive.path, &entries, &materialized, None)?;
    let main_path = extracted
        .iter()
        .find(|entry| entry.relative == format!("{}.p", problem_ref.problem))
        .map(|entry| entry.path.clone())
        .or_else(|| {
            extracted
                .iter()
                .find(|entry| entry.relative == problem_ref.problem)
                .map(|entry| entry.path.clone())
        })
        .ok_or_else(|| {
            format!(
                "problem archive {} does not contain {}.p",
                archive.path.display(),
                problem_ref.problem
            )
        })?;
    let main_bytes = fs::read(&main_path)?;
    let files = extracted
        .iter()
        .map(|entry| -> ToolResult<BundleFileInfo> {
            let bytes = fs::read(&entry.path)?;
            Ok(BundleFileInfo {
                path: entry.relative.clone(),
                sha256: hex_digest(&bytes),
                bytes: bytes.len() as u64,
            })
        })
        .collect::<ToolResult<Vec<_>>>()?;
    let archive_bytes = fs::metadata(&archive.path)?.len();
    Ok(ProblemBundle {
        materialized_dir: materialized,
        main_path,
        main_sha256: hex_digest(&main_bytes),
        main_bytes: main_bytes.len() as u64,
        archive_sha256: archive.sha256,
        archive_bytes,
        files,
    })
}

struct ProblemBundle {
    materialized_dir: PathBuf,
    main_path: PathBuf,
    main_sha256: String,
    main_bytes: u64,
    archive_sha256: String,
    archive_bytes: u64,
    files: Vec<BundleFileInfo>,
}

#[derive(Debug, Clone)]
struct MaterializedSolution {
    filename: String,
    path: PathBuf,
    archive_sha256: String,
    archive_bytes: u64,
}

fn ensure_solution_archive(
    cache: &Cache,
    problem_ref: &ProblemRef,
) -> ToolResult<Vec<MaterializedSolution>> {
    let archive_rel = format!(
        "solutions/{}/{}.tgz",
        problem_ref.domain, problem_ref.problem
    );
    let archive_path = cache.archive_path(&archive_rel)?;
    let url_path = format!(
        "/download/TPTPWorld/TSTP/Solutions/{}/{}/",
        problem_ref.domain,
        percent_encode_segment(&problem_ref.problem)
    );
    let archive = cache.fetch(&url_path, archive_path, MAX_TARBALL_BYTES)?;
    let archive_bytes = fs::metadata(&archive.path)?.len();
    let entries = validate_tarball(&archive.path)?;
    let materialized = cache.materialized_path(&format!(
        "solutions/{}/{}",
        problem_ref.domain, problem_ref.problem
    ))?;
    remove_dir_if_exists(&materialized)?;
    fs::create_dir_all(&materialized)?;
    let extracted = extract_tarball(
        &archive.path,
        &entries,
        &materialized,
        Some(&problem_ref.problem),
    )?;
    let mut result = Vec::new();
    for entry in extracted {
        let filename = entry.relative.rsplit('/').next().unwrap_or("").to_owned();
        if filename.ends_with(".s") && validate_component(&filename, "proof file").is_ok() {
            result.push(MaterializedSolution {
                filename,
                path: entry.path,
                archive_sha256: archive.sha256.clone(),
                archive_bytes,
            });
        }
    }
    result.sort_by(|left, right| left.filename.cmp(&right.filename));
    result.dedup_by(|left, right| left.filename == right.filename);
    Ok(result)
}

#[derive(Debug, Clone)]
struct TarEntry {
    relative: String,
}

#[derive(Debug, Clone)]
struct ExtractedFile {
    relative: String,
    path: PathBuf,
}

fn validate_tarball(path: &Path) -> ToolResult<Vec<TarEntry>> {
    let verbose = Command::new("tar").arg("-tvzf").arg(path).output()?;
    if !verbose.status.success() {
        return Err(format!(
            "cannot inspect tarball {}: {}",
            path.display(),
            String::from_utf8_lossy(&verbose.stderr).trim()
        )
        .into());
    }
    for line in String::from_utf8_lossy(&verbose.stdout).lines() {
        let Some(kind) = line.chars().next() else {
            continue;
        };
        if !matches!(kind, '-' | 'd') {
            return Err(format!("archive contains non-regular/non-directory entry: {line}").into());
        }
    }

    let output = Command::new("tar").arg("-tzf").arg(path).output()?;
    if !output.status.success() {
        return Err(format!(
            "cannot list tarball {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let text = String::from_utf8(output.stdout)?;
    let mut entries = Vec::new();
    for line in text.lines() {
        let relative = line.trim_end_matches('/');
        if relative.is_empty() {
            continue;
        }
        if relative.starts_with('/') || relative.contains('\\') {
            return Err(format!("unsafe absolute/backslash path in archive: {line}").into());
        }
        let path = Path::new(relative);
        if path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            return Err(format!("unsafe parent/root path in archive: {line}").into());
        }
        for component in path.components() {
            if let Component::Normal(value) = component {
                let value = value.to_string_lossy();
                if value.is_empty() || value == "." || value == ".." {
                    return Err(format!("unsafe path component in archive: {line}").into());
                }
            }
        }
        if entries
            .iter()
            .any(|entry: &TarEntry| entry.relative == relative)
        {
            return Err(format!("duplicate archive entry: {relative}").into());
        }
        entries.push(TarEntry {
            relative: relative.to_owned(),
        });
    }
    Ok(entries)
}

fn extract_tarball(
    archive: &Path,
    entries: &[TarEntry],
    destination: &Path,
    expected_root: Option<&str>,
) -> ToolResult<Vec<ExtractedFile>> {
    for entry in entries {
        if let Some(root) = expected_root {
            let prefix = format!("{root}/");
            if entry.relative != root && !entry.relative.starts_with(&prefix) {
                return Err(format!(
                    "archive entry {} is outside expected root {root}/",
                    entry.relative
                )
                .into());
            }
            if entry.relative.starts_with(&prefix) {
                let suffix = &entry.relative[prefix.len()..];
                if suffix.contains('/') {
                    return Err(format!(
                        "nested archive entry is not expected in solution archive: {}",
                        entry.relative
                    )
                    .into());
                }
            }
        }
    }
    fs::create_dir_all(destination)?;
    let status = Command::new("tar")
        .args(["--no-same-owner", "--no-same-permissions", "-xzf"])
        .arg(archive)
        .arg("-C")
        .arg(destination)
        .status()?;
    if !status.success() {
        return Err(format!("tar extraction failed for {}", archive.display()).into());
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(destination).follow_links(false) {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err(format!("archive contains symlink: {}", entry.path().display()).into());
        }
        if !file_type.is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(destination)?
            .to_string_lossy()
            .replace('\\', "/");
        if expected_root.is_some() && relative == expected_root.unwrap_or_default() {
            continue;
        }
        files.push(ExtractedFile {
            relative,
            path: entry.path().to_path_buf(),
        });
    }
    files.sort_by(|left, right| left.relative.cmp(&right.relative));
    Ok(files)
}

#[derive(Debug, Clone, Default)]
struct SyntaxInspection {
    supported: bool,
    dialect: String,
    unsupported_reason: Option<String>,
    parse_error: Option<String>,
    fof: usize,
    cnf: usize,
    other_dialects: BTreeMap<String, usize>,
    has_false_root: bool,
    line_prefixed: bool,
    sniffed_keywords: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ProblemInspection {
    supported: bool,
    dialect: String,
    unsupported_reason: Option<String>,
    parse_error: Option<String>,
}

fn inspect_proof(text: &str) -> SyntaxInspection {
    let mut inspection = SyntaxInspection {
        dialect: "unparsed".into(),
        ..SyntaxInspection::default()
    };
    let sniff = sniff_tptp_text(text);
    inspection.line_prefixed = sniff.line_prefixed;
    inspection.sniffed_keywords = sniff.keywords.clone();
    match mrs_tptp::parse_tptp(text) {
        Ok(problem) => {
            let mut other = BTreeMap::new();
            let mut opaque_false_root = false;
            for formula in &problem.formulas {
                let is_false_root = match formula {
                    mrs_tptp::AnnotatedFormula::FOF(node) => fof_has_false(&node.formula),
                    mrs_tptp::AnnotatedFormula::CNF(node) => cnf_has_false(&node.formula),
                    _ => false,
                };
                if is_false_root
                    && formula.annotations().is_some_and(|annotations| {
                        annotations.file_source().is_none()
                            && annotations.inference_rule().is_some()
                            && annotations.parent_refs().is_empty()
                    })
                {
                    opaque_false_root = true;
                }
                match formula {
                    mrs_tptp::AnnotatedFormula::FOF(node) => {
                        inspection.fof += 1;
                        if fof_has_false(&node.formula) {
                            inspection.has_false_root = true;
                        }
                    }
                    mrs_tptp::AnnotatedFormula::CNF(node) => {
                        inspection.cnf += 1;
                        if cnf_has_false(&node.formula) {
                            inspection.has_false_root = true;
                        }
                    }
                    mrs_tptp::AnnotatedFormula::TFF(_) => {
                        *other.entry("tff".into()).or_default() += 1;
                    }
                    mrs_tptp::AnnotatedFormula::THF(_) => {
                        *other.entry("thf".into()).or_default() += 1;
                    }
                    mrs_tptp::AnnotatedFormula::TCF(_) => {
                        *other.entry("tcf".into()).or_default() += 1;
                    }
                    mrs_tptp::AnnotatedFormula::TPI(_) => {
                        *other.entry("tpi".into()).or_default() += 1;
                    }
                }
            }
            inspection.other_dialects = other;
            if inspection.other_dialects.is_empty() {
                if inspection.fof == 0 && inspection.cnf == 0 {
                    inspection.dialect = "no-tptp-steps".into();
                    inspection.unsupported_reason = Some(if sniff.line_prefixed {
                        "proof body formulas are hidden under archived line prefixes; raw proof contains no parseable FOF/CNF steps".into()
                    } else if !sniff.keywords.is_empty() {
                        format!(
                            "proof contains no parseable FOF/CNF steps (sniffed keywords: {})",
                            sniff.keywords.join(",")
                        )
                    } else {
                        "proof contains no parseable FOF/CNF steps".into()
                    });
                } else {
                    inspection.dialect = if inspection.fof > 0 && inspection.cnf > 0 {
                        "fof+cnf".into()
                    } else if inspection.fof > 0 {
                        "fof".into()
                    } else {
                        "cnf".into()
                    };
                    let lower = text.to_ascii_lowercase();
                    if lower.contains("finite_model_not_found_")
                        || lower.contains("finite_model_not_found(")
                    {
                        inspection.unsupported_reason = Some(
                            "model-finder exhaustion certificate, not an FOF/CNF inference derivation"
                                .into(),
                        );
                    } else if opaque_false_root {
                        inspection.unsupported_reason = Some(
                            "opaque zero-parent $false certificate; no step-level FOF/CNF derivation is supplied"
                                .into(),
                        );
                    } else if inspection.has_false_root {
                        inspection.supported = true;
                    } else {
                        inspection.unsupported_reason = Some(
                            "parsed FOF/CNF proof has no top-level $false/empty-clause refutation root"
                                .into(),
                        );
                    }
                }
            } else {
                let dialects = inspection
                    .other_dialects
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("+");
                inspection.dialect = dialects.clone();
                inspection.unsupported_reason = Some(format!(
                    "unsupported TPTP proof dialect(s): {dialects} (v1 scope is FOF/CNF refutations)"
                ));
            }
        }
        Err(error) => {
            let message = error.to_string();
            inspection.parse_error = Some(message.clone());
            inspection.dialect = sniff.dialect();
            inspection.unsupported_reason = Some(if sniff.line_prefixed {
                format!(
                    "raw proof is not parseable TPTP (archived line prefixes hide formulas; sniffed keywords: {}): {message}",
                    sniff.keywords.join(",")
                )
            } else if sniff.keywords.is_empty() {
                format!(
                    "raw proof is not parseable TPTP and has no sniffed TPTP keywords: {message}"
                )
            } else {
                format!(
                    "raw proof is not parseable TPTP (sniffed keywords: {}): {message}",
                    sniff.keywords.join(",")
                )
            });
        }
    }
    inspection
}

fn inspect_problem_bundle(bundle: &ProblemBundle) -> ToolResult<ProblemInspection> {
    let mut dialects = BTreeSet::new();
    let mut unsupported = Vec::new();
    let mut parse_errors = Vec::new();
    for file in &bundle.files {
        if !(file.path.ends_with(".p")
            || file.path.ends_with(".ax")
            || file.path.ends_with(".tptp"))
        {
            continue;
        }
        let path = bundle.materialized_dir.join(&file.path);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                parse_errors.push(format!("{}: {error}", file.path));
                continue;
            }
        };
        match mrs_tptp::parse_tptp(&text) {
            Ok(problem) => {
                for formula in &problem.formulas {
                    match formula {
                        mrs_tptp::AnnotatedFormula::FOF(_) => {
                            dialects.insert("fof".to_owned());
                        }
                        mrs_tptp::AnnotatedFormula::CNF(_) => {
                            dialects.insert("cnf".to_owned());
                        }
                        mrs_tptp::AnnotatedFormula::TFF(_) => {
                            dialects.insert("tff".to_owned());
                        }
                        mrs_tptp::AnnotatedFormula::THF(_) => {
                            dialects.insert("thf".to_owned());
                        }
                        mrs_tptp::AnnotatedFormula::TCF(_) => {
                            dialects.insert("tcf".to_owned());
                        }
                        mrs_tptp::AnnotatedFormula::TPI(_) => {
                            dialects.insert("tpi".to_owned());
                        }
                    }
                }
            }
            Err(error) => parse_errors.push(format!("{}: {error}", file.path)),
        }
    }
    let unsupported_dialects = dialects
        .iter()
        .filter(|dialect| !matches!(dialect.as_str(), "fof" | "cnf"))
        .cloned()
        .collect::<Vec<_>>();
    for dialect in &unsupported_dialects {
        unsupported.push(dialect.clone());
    }
    let dialect = if dialects.is_empty() {
        "unparsed-or-empty".into()
    } else {
        dialects.into_iter().collect::<Vec<_>>().join("+")
    };
    let parse_error = if parse_errors.is_empty() {
        None
    } else {
        Some(
            parse_errors
                .into_iter()
                .take(5)
                .collect::<Vec<_>>()
                .join("; "),
        )
    };
    let mut supported = unsupported.is_empty() && parse_error.is_none();
    let mut unsupported_reason = if unsupported.is_empty() {
        None
    } else {
        Some(format!(
            "unsupported problem/included dialect(s): {} (v1 scope is FOF/CNF)",
            unsupported.join("+")
        ))
    };
    if supported && dialect == "unparsed-or-empty" {
        supported = false;
        unsupported_reason = Some("problem bundle has no parseable FOF/CNF formulas".into());
    }
    if let Some(error) = &parse_error {
        supported = false;
        unsupported_reason = Some(match unsupported_reason {
            Some(existing) => format!("{existing}; problem/included parse error: {error}"),
            None => format!("problem/included parse error: {error}"),
        });
    }
    Ok(ProblemInspection {
        supported,
        dialect,
        unsupported_reason,
        parse_error,
    })
}

fn fof_has_false(statement: &mrs_tptp::ast::FOFStatement<'_>) -> bool {
    fn root_is_false(formula: &mrs_tptp::ast::FOFFormula<'_>) -> bool {
        use mrs_tptp::ast::fof::{FOFAtomicFormula, FOFFormula};
        match formula {
            FOFFormula::Atomic(FOFAtomicFormula::False) => true,
            FOFFormula::Parens(inner) => root_is_false(inner),
            _ => false,
        }
    }
    match statement {
        mrs_tptp::ast::fof::FOFStatement::Logical(formula) => root_is_false(formula),
        mrs_tptp::ast::fof::FOFStatement::Sequent(_, _) => false,
    }
}

fn cnf_has_false(statement: &mrs_tptp::ast::CNFStatement<'_>) -> bool {
    fn root_is_false(formula: &mrs_tptp::ast::CNFFormula<'_>) -> bool {
        use mrs_tptp::ast::CNFAtomicFormula;
        use mrs_tptp::ast::cnf::{CNFFormula, CNFLiteral};
        match formula {
            CNFFormula::Parens(inner) => root_is_false(inner),
            CNFFormula::Disjunction(literals) => {
                literals.is_empty()
                    || literals.iter().all(|literal| {
                        matches!(literal, CNFLiteral::Positive(CNFAtomicFormula::False))
                    })
            }
        }
    }
    match statement {
        mrs_tptp::ast::CNFStatement::Logical(formula) => root_is_false(formula),
    }
}

struct Sniff {
    line_prefixed: bool,
    keywords: Vec<String>,
}

impl Sniff {
    fn dialect(&self) -> String {
        if self.keywords.is_empty() {
            if self.line_prefixed {
                "line-prefixed-non-tptp".into()
            } else {
                "non-tptp".into()
            }
        } else {
            self.keywords.join("+")
        }
    }
}

fn sniff_tptp_text(text: &str) -> Sniff {
    let mut line_prefixed = false;
    let mut keywords = Vec::new();
    let timestamp_prefix =
        Regex::new(r"^[0-9]+\.[0-9]+/[0-9]+\.[0-9]+\s+").expect("valid timestamp regex");
    for raw_line in text.lines() {
        let raw_line = raw_line.trim_start();
        let line = if let Some(rest) = raw_line.strip_prefix('%') {
            let rest = rest.trim_start();
            if timestamp_prefix.is_match(rest) {
                line_prefixed = true;
                let stripped = timestamp_prefix.replace(rest, "").into_owned();
                stripped.trim_start().to_owned()
            } else {
                continue;
            }
        } else {
            raw_line.to_owned()
        };
        let lower = line.to_ascii_lowercase();
        for keyword in ["fof", "cnf", "tff", "thf", "tcf", "tpi", "include"] {
            if lower.starts_with(&format!("{keyword}(")) && !keywords.contains(&keyword.to_owned())
            {
                keywords.push(keyword.to_owned());
            }
        }
        if (lower.starts_with("(step ") || lower.starts_with("(assume "))
            && !keywords.contains(&"smtlib-alethe".to_owned())
        {
            keywords.push("smtlib-alethe".into());
        }
        if lower.starts_with("(declare-") && !keywords.contains(&"smtlib-alethe".to_owned()) {
            keywords.push("smtlib-alethe".into());
        }
    }
    Sniff {
        line_prefixed,
        keywords,
    }
}

fn parse_proof_metadata(text: &str) -> ProofMetadata {
    let mut metadata = empty_proof_metadata();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('%') else {
            continue;
        };
        let rest = rest.trim();
        let Some((key, value)) = rest.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().to_owned();
        match key {
            "File" => metadata.file = Some(value),
            "Problem" => {
                if let Some((problem, version)) = value.split_once(':') {
                    metadata.problem = Some(problem.trim().to_owned());
                    metadata.tptp_version = Some(version.trim().to_owned());
                } else {
                    metadata.problem = Some(value);
                }
            }
            "Result" => metadata.result = Some(value),
            "Output" => metadata.output = Some(value),
            "SZS Type" => metadata.szs_type = Some(value),
            "Format" => metadata.format = Some(value),
            "Command" => metadata.command = Some(value),
            "WCLimit" => metadata.wc_limit = Some(value),
            "CPULimit" => metadata.cpu_limit = Some(value),
            "System" => metadata.system = Some(value),
            _ => {}
        }
    }
    metadata
}

fn parse_problem_metadata(text: &str) -> ProblemMetadata {
    let mut metadata = empty_problem_metadata();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix('%') else {
            continue;
        };
        let rest = rest.trim();
        let Some((key, value)) = rest.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim().to_owned();
        match key {
            "File" => {
                if let Some((file, version)) = value.split_once(':') {
                    metadata.file = Some(file.trim().to_owned());
                    metadata.tptp_version = Some(version.trim().to_owned());
                } else {
                    metadata.file = Some(value);
                }
            }
            "Status" => metadata.status = Some(value),
            "SPC" => metadata.spc = Some(value),
            "Domain" => metadata.domain = Some(value),
            "Problem" => metadata.problem = Some(value),
            _ => {}
        }
    }
    metadata
}

fn empty_proof_metadata() -> ProofMetadata {
    ProofMetadata {
        file: None,
        problem: None,
        tptp_version: None,
        result: None,
        output: None,
        szs_type: None,
        format: None,
        command: None,
        wc_limit: None,
        cpu_limit: None,
        system: None,
    }
}

fn empty_problem_metadata() -> ProblemMetadata {
    ProblemMetadata {
        file: None,
        tptp_version: None,
        status: None,
        spc: None,
        domain: None,
        problem: None,
    }
}

fn version_drift(proof: &ProofMetadata, problem: &ProblemMetadata) -> bool {
    match (
        proof.tptp_version.as_deref(),
        problem.tptp_version.as_deref(),
    ) {
        (Some(left), Some(right)) => left != right,
        _ => false,
    }
}

fn proof_scope_exclusion(metadata: &ProofMetadata, filename: &str) -> Option<String> {
    let header = format!(
        "{} {} {} {}",
        metadata.file.as_deref().unwrap_or(""),
        metadata.output.as_deref().unwrap_or(""),
        metadata.szs_type.as_deref().unwrap_or(""),
        filename
    )
    .to_ascii_lowercase();
    if header.contains("assurance")
        || header.contains("model-certificate")
        || header.contains("model certificate")
        || filename.to_ascii_lowercase().ends_with("-ass.s")
    {
        return Some(
            "assurance/model-finder or assumption artifact; v1 audits only proof derivations"
                .into(),
        );
    }
    if header.contains("finite-model")
        || header.contains("finite model")
        || header.contains("model output")
    {
        return Some(
            "model-finder/model-certificate artifact; v1 audits only refutation derivations".into(),
        );
    }
    let system = metadata
        .file
        .as_deref()
        .unwrap_or(filename)
        .to_ascii_lowercase();
    if [
        "connectpp---",
        "satcop---",
        "hopcop---",
        "lazycop---",
        "leancop---",
        "nanocop---",
        "setheo---",
        "s-setheo---",
    ]
    .iter()
    .any(|prefix| system.contains(prefix))
    {
        return Some(
            "connection-matrix/tableau output is separate from the v1 superposition-style FOF/CNF derivation scope"
                .into(),
        );
    }
    None
}

fn metadata_notes(record: &AuditRecord, proof_text: &str) -> Vec<String> {
    let mut notes = Vec::new();
    if record.version_drift {
        notes.push(format!(
            "TPTP version drift: proof declares {:?}, downloaded problem declares {:?}",
            record.proof_metadata.tptp_version, record.problem_metadata.tptp_version
        ));
    }
    if let Some(header_problem) = record.proof_metadata.problem.as_deref() {
        let normalized = header_problem.trim().trim_end_matches(".p").trim();
        if normalized != record.problem
            && !normalized.is_empty()
            && !normalized.ends_with(&format!("/{}", record.problem))
        {
            notes.push(format!(
                "proof header names problem {header_problem:?}, differing from selected problem {:?}",
                record.problem
            ));
        }
    }
    if record.scope.proof_line_prefixed {
        notes.push(
            "archived proof body contains `% <time>/<time>` line prefixes; raw bytes are audited unchanged"
                .into(),
        );
    }
    if let Some(system) = &record.proof_metadata.system
        && system.to_ascii_uppercase().contains("SPASS")
        && proof_text.contains("f(a,u)")
    {
        notes.push(
            "SPASS archive serialization contains lowercase constants where the problem has variables; a leaf mismatch may be a serialization defect rather than logical unsoundness"
                .into(),
        );
    }
    if record
        .proof_metadata
        .output
        .as_deref()
        .is_some_and(|value| value.to_ascii_lowercase().contains("assurance"))
        || record
            .proof_metadata
            .szs_type
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().contains("assurance"))
    {
        notes.push(
            "proof header declares an assurance/model output; body bytes still determine scope and verdict"
                .into(),
        );
    }
    if record
        .proof_metadata
        .szs_type
        .as_deref()
        .is_some_and(|value| {
            let lower = value.to_ascii_lowercase();
            lower.starts_with("none") || lower.starts_with("error")
        })
    {
        notes.push(format!(
            "proof header SZS Type reports a parsing/analysis failure: {:?}",
            record.proof_metadata.szs_type
        ));
    }
    notes
}

#[allow(clippy::too_many_arguments)]
fn run_proover(
    proover: &Path,
    proof_path: &Path,
    problem_path: &Path,
    verdict_dir: &Path,
    competition: bool,
    workers: Option<usize>,
    time_seconds: u64,
    memory_mb: u64,
    tptp_root: Option<&Path>,
    atp_paths: &AtpToolPaths,
    proof_sha256: &str,
    problem_sha256: &str,
) -> ToolResult<VerdictRun> {
    let prefix = if competition { "competition" } else { "strict" };
    let stdout_path = verdict_dir.join(format!("{prefix}.stdout"));
    let stderr_path = verdict_dir.join(format!("{prefix}.stderr"));
    let stdout_file = File::create(&stdout_path)?;
    let stderr_file = File::create(&stderr_path)?;
    let mut command = Command::new(proover);
    if !competition {
        command.arg("--strict");
    }
    command
        .args(["--audit-input-identity", "--time"])
        .arg(time_seconds.to_string())
        .arg("--problem")
        .arg(problem_path);
    if competition {
        command.arg("--verbose");
    }
    if let Some(workers) = workers {
        command.arg("--workers").arg(workers.to_string());
    }
    if let Some(path) = &atp_paths.eprover {
        command.arg("--eprover").arg(path);
    }
    if let Some(path) = &atp_paths.vampire {
        command.arg("--vampire").arg(path);
    }
    if let Some(root) = tptp_root {
        command.arg("--problems-dir").arg(root);
    }
    command.arg(proof_path);
    for (name, _) in std::env::vars_os() {
        let value = name.to_string_lossy();
        if value.starts_with("MRS_") || value.starts_with("TRACE_") || value == "TPTP" {
            command.env_remove(name);
        }
    }
    if let Some(root) = tptp_root {
        command.env("TPTP", root);
    }
    let command_string = command_to_string(&command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    autosearch::apply_address_space_limit(&mut command, memory_mb);
    let started = Instant::now();
    let mut child = command.spawn()?;
    let wall = Duration::from_secs(time_seconds.saturating_add(5));
    let (exit_code, timed_out) = match child.wait_timeout(wall)? {
        Some(status) => (status.code(), false),
        None => {
            autosearch::terminate_child(&mut child);
            (None, true)
        }
    };
    let elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let stdout = fs::read(&stdout_path)?;
    let stderr = fs::read(&stderr_path)?;
    let stdout_text = String::from_utf8_lossy(&stdout);
    let stderr_text = String::from_utf8_lossy(&stderr);
    let (raw_status, reason) = parse_szs_status(&stdout_text);
    let mut status = if timed_out {
        "Timeout".to_owned()
    } else {
        raw_status.clone().unwrap_or_else(|| "NoStatus".into())
    };
    if !timed_out && exit_code != Some(0) && (status == "VerifiedGood" || raw_status.is_none()) {
        status = "ExitFailure".into();
    }
    let input_identity = stderr_text
        .lines()
        .find_map(|line| line.strip_prefix("% Audit input identity: "))
        .and_then(|text| serde_json::from_str::<Value>(text).ok());
    let binds_proof = input_identity
        .as_ref()
        .and_then(|identity| identity["proof_sha256"].as_str())
        == Some(proof_sha256);
    let binds_problem = input_identity
        .as_ref()
        .and_then(|identity| identity["problem_sha256"].as_str())
        == Some(problem_sha256);
    let mut step_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut non_sound_steps = Vec::new();
    for line in stderr_text.lines() {
        let Some(rest) = line.strip_prefix("% step ") else {
            continue;
        };
        let outcome = step_line_outcome(rest);
        *step_counts.entry(outcome.to_owned()).or_default() += 1;
        if outcome != "sound" && non_sound_steps.len() < 100 {
            non_sound_steps.push(rest.chars().take(512).collect());
        }
    }
    Ok(VerdictRun {
        command: command_string,
        status,
        raw_status,
        reason,
        subcategory: None,
        exit_code,
        timed_out,
        elapsed_ms,
        stdout_path: relative_verdict_path(&stdout_path),
        stdout_sha256: hex_digest(&stdout),
        stderr_path: relative_verdict_path(&stderr_path),
        stderr_sha256: hex_digest(&stderr),
        input_identity,
        input_identity_binds_proof: binds_proof,
        input_identity_binds_problem: binds_problem,
        step_counts,
        non_sound_steps,
        workers,
    })
}

fn step_line_outcome(rest: &str) -> &'static str {
    if rest.contains("-> Some(Sound)") || rest.contains("-> Sound") {
        "sound"
    } else if rest.contains("-> Some(Unsound") || rest.contains("-> Unsound") {
        "unsound"
    } else if rest.contains("-> Some(Unknown") || rest.contains("-> Unknown") {
        "unknown"
    } else {
        "other"
    }
}

#[allow(clippy::too_many_arguments)]
fn run_gdv(
    gdv: &Path,
    proof_path: &Path,
    problem_path: &Path,
    verdict_dir: &Path,
    mode: u32,
    time_seconds: u64,
    wall_seconds: u64,
) -> ToolResult<GdvRun> {
    let stdout_path = verdict_dir.join("gdv.stdout");
    let stderr_path = verdict_dir.join("gdv.stderr");
    let stdout_file = File::create(&stdout_path)?;
    let stderr_file = File::create(&stderr_path)?;
    let mut command = Command::new(gdv);
    command
        .args(["-q", "2", "-y"])
        .arg(mode.to_string())
        .args(["-t"])
        .arg(time_seconds.to_string())
        .arg("-p")
        .arg(problem_path)
        .arg(proof_path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    let working_dir = gdv.parent().map(|dir| dir.to_path_buf());
    if let Some(dir) = &working_dir {
        command.current_dir(dir);
    }
    let command_string = command_to_string(&command);
    autosearch::apply_address_space_limit(&mut command, 4096);
    let started = Instant::now();
    let mut child = command.spawn()?;
    let (exit_code, timed_out) = match child.wait_timeout(Duration::from_secs(wall_seconds))? {
        Some(status) => (status.code(), false),
        None => {
            autosearch::terminate_child(&mut child);
            (None, true)
        }
    };
    let elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let stdout = fs::read(&stdout_path)?;
    let stderr = fs::read(&stderr_path)?;
    let stdout_text = String::from_utf8_lossy(&stdout);
    let stderr_text = String::from_utf8_lossy(&stderr);
    let text = format!("{stdout_text}\n{stderr_text}");
    let (raw_status, reason) = {
        let (status, reason) = parse_szs_status(&stdout_text);
        if status.is_some() {
            (status, reason)
        } else {
            parse_szs_status(&text)
        }
    };
    let status = if timed_out {
        "Timeout".to_owned()
    } else {
        raw_status.unwrap_or_else(|| "NoStatus".into())
    };
    let failure_lines = text
        .lines()
        .filter(|line| {
            let line = line.trim();
            line.contains("FAILURE:")
                || line.contains("ERROR:")
                || line.contains("WARNING:")
                || line.contains("NOTICE: Not verified")
                || line.contains("DANGER:")
        })
        .take(100)
        .map(|line| line.trim().chars().take(512).collect())
        .collect::<Vec<String>>();
    let environment_failure_lines = text
        .lines()
        .filter(|line| is_gdv_environment_failure_line(line))
        .take(100)
        .map(|line| line.trim().chars().take(512).collect())
        .collect::<Vec<String>>();
    let parse_failure = is_gdv_parse_failure(&text);
    let outcome_class = classify_gdv_outcome(
        &status,
        timed_out,
        &environment_failure_lines,
        parse_failure,
    );
    Ok(GdvRun {
        command: command_string,
        working_dir: working_dir
            .as_ref()
            .map(|dir| dir.to_string_lossy().into_owned()),
        mode,
        time_limit_seconds: time_seconds,
        status,
        outcome_class,
        reason,
        exit_code,
        timed_out,
        elapsed_ms,
        stdout_path: relative_verdict_path(&stdout_path),
        stdout_sha256: hex_digest(&stdout),
        stderr_path: relative_verdict_path(&stderr_path),
        stderr_sha256: hex_digest(&stderr),
        environment_failure_lines,
        failure_lines,
    })
}

fn is_gdv_environment_failure_line(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    line.contains("curl failed")
        || line.contains("could not start local systemontptp")
        || line.contains("could not start remote systemontptp")
        || (line.contains("could not start") && line.contains("systemontptp"))
        || line.contains("could not global initialize curl")
        || line.contains("could not easy initialize curl")
        || line.contains("could not set url")
        || line.contains("could not build multi-part form")
        || line.contains("could not set multi-part form")
        || line.contains("could not create and open a pipe")
        || line.contains("cannot fork to run curl")
        || line.contains("could not make problem file")
}

fn is_gdv_parse_failure(text: &str) -> bool {
    let saw_syntax_check = text.contains("Checking the syntax of the derivation file");
    let syntax_ok = text.contains("SUCCESS: Syntax of the derivation file");
    let error_lines = text.lines().any(|line| {
        let line = line.trim();
        line.starts_with("ERROR: Line ")
            || line.starts_with("ERROR: Could not parse")
            || line.starts_with("ERROR: Problem")
    });
    error_lines || (saw_syntax_check && !syntax_ok)
}

fn classify_gdv_outcome(
    status: &str,
    timed_out: bool,
    environment_failure_lines: &[String],
    parse_failure: bool,
) -> String {
    if timed_out {
        return "timeout".into();
    }
    match status {
        "VerifiedGood" => "semantic_verified_good".into(),
        "VerifiedBad" => "semantic_verified_bad".into(),
        "SyntaxError" | "TypeError" | "SemanticError" => "parse_or_input_failure".into(),
        "Unknown" => {
            if environment_failure_lines.is_empty() {
                "semantic_unknown".into()
            } else {
                "semantic_unknown_with_environment_warnings".into()
            }
        }
        "GaveUp" | "NoStatus" => {
            if parse_failure {
                "parse_or_input_failure".into()
            } else if !environment_failure_lines.is_empty() {
                "environment_failure".into()
            } else if status == "NoStatus" {
                "no_verdict".into()
            } else {
                "gaveup".into()
            }
        }
        other => format!("other_{}", other.to_ascii_lowercase()),
    }
}

fn parse_szs_status(text: &str) -> (Option<String>, Option<String>) {
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("% SZS status "));
    let Some(line) = line else {
        return (None, None);
    };
    let rest = line
        .trim_start()
        .strip_prefix("% SZS status ")
        .unwrap_or("")
        .trim();
    if let Some((status, reason)) = rest.split_once(" : ") {
        (
            Some(status.trim().to_owned()),
            Some(reason.trim().to_owned()),
        )
    } else if let Some((status, reason)) = rest.split_once(':') {
        (
            Some(status.trim().to_owned()),
            Some(reason.trim().to_owned()),
        )
    } else {
        (Some(rest.trim().to_owned()), None)
    }
}

fn gdv_leaf_copy_only_failure(gdv: &GdvRun) -> bool {
    let mut saw_leaf_copy_failure = false;
    for line in &gdv.failure_lines {
        let lower = line.to_ascii_lowercase();
        if lower.contains("leaf '") && lower.contains("not a copy") {
            saw_leaf_copy_failure = true;
            continue;
        }
        if lower.contains("leaf '") && lower.contains("not a copy of any problem formula") {
            continue;
        }
        if lower.contains("failed verification")
            || (lower.starts_with("warning:")
                && lower.contains("leaf axiom(_like) formulae")
                && lower.contains("satisfiable"))
        {
            continue;
        }
        return false;
    }
    saw_leaf_copy_failure
}

fn classify_record(record: &mut AuditRecord) {
    if let Some(run) = record.strict.as_mut() {
        run.subcategory = Some(reason_subcategory(
            &run.status,
            run.reason.as_deref().unwrap_or(""),
        ));
    }
    if let Some(run) = record.competition.as_mut() {
        run.subcategory = Some(reason_subcategory(
            &run.status,
            run.reason.as_deref().unwrap_or(""),
        ));
    }
    let strict = record.strict.as_ref();
    let competition = record.competition.as_ref();
    let strict_status = strict.map(|run| run.status.as_str()).unwrap_or("Missing");
    let comp_status = competition
        .map(|run| run.status.as_str())
        .unwrap_or("Missing");
    let strict_reason = strict.and_then(|run| run.reason.as_deref()).unwrap_or("");
    let comp_reason = competition
        .and_then(|run| run.reason.as_deref())
        .unwrap_or("");
    let strict_kind = reason_subcategory(strict_status, strict_reason);
    let comp_kind = reason_subcategory(comp_status, comp_reason);
    let strict_identity_ok = strict
        .is_some_and(|run| run.input_identity_binds_proof && run.input_identity_binds_problem);

    if strict_status == "VerifiedGood" && !strict_identity_ok {
        record.category = "infrastructure_error".into();
        record.subcategory = "strict_identity_not_bound".into();
        record.notes.push(
            "strict verifier reported VerifiedGood without a bound proof/problem identity".into(),
        );
    } else if strict_status == "Missing" && comp_status == "VerifiedGood" {
        record.category = "verified_good_competition_only".into();
        record.subcategory = if record.infrastructure_errors.is_empty() {
            "strict_not_run_competition_verified".into()
        } else {
            "strict_infrastructure_error_competition_verified".into()
        };
    } else if strict_status == "Missing" {
        record.category = "infrastructure_error".into();
        record.subcategory = if record.infrastructure_errors.is_empty() {
            "strict_verifier_not_run".into()
        } else {
            "verifier_invocation_failed".into()
        };
    } else if strict_status == "VerifiedGood" {
        record.category = "verified_good_strict".into();
        record.subcategory = if record.version_drift {
            "strict_verified_despite_version_drift".into()
        } else {
            "strict_verified".into()
        };
    } else if strict_status == "Unknown"
        && strict_kind == "missing_inference_provenance"
        && comp_status == "VerifiedBad"
    {
        record.category = "unknown".into();
        record.subcategory = "competition_rejected_unanchored_premise".into();
        record.notes.push(
            "the competition tier rejected a step whose cited premises were unanchored; this is incomplete proof provenance, not independent evidence of logical unsoundness"
                .into(),
        );
    } else if strict_status == "VerifiedBad"
        && comp_status == "VerifiedGood"
        && !matches!(
            strict_kind.as_str(),
            "leaf_provenance_or_version_mismatch"
                | "formula_representation_mismatch"
                | "proof_role_status_mismatch"
                | "proof_structure_or_serialization_mismatch"
                | "proof_serialization_defect"
        )
    {
        record.category = "unknown".into();
        record.subcategory = "strict_replay_rejected_competition_verified".into();
        record.notes.push(
            "strict replay and the trusted-ATP ladder disagree; not classified as unsound without a shared counter-model or agreeing step-level rejection"
                .into(),
        );
    } else if matches!(strict_status, "VerifiedBad")
        || (strict_status == "Unknown" && comp_status == "VerifiedBad")
    {
        let kind = if strict_status == "VerifiedBad" {
            strict_kind.clone()
        } else {
            comp_kind.clone()
        };
        match kind.as_str() {
            "leaf_provenance_or_version_mismatch"
            | "formula_representation_mismatch"
            | "proof_role_status_mismatch"
            | "proof_structure_or_serialization_mismatch" => {
                record.category = "format_or_provenance_mismatch".into();
                record.subcategory = if record.version_drift {
                    format!("{kind}_with_tptp_version_drift")
                } else {
                    kind
                };
            }
            "proof_serialization_defect" => {
                record.category = "rejected_step_level".into();
                record.subcategory = kind;
            }
            "inference_not_entailed" => {
                record.category = "rejected_step_level".into();
                record.subcategory = if strict_status == "VerifiedBad" {
                    "strict_inference_not_entailed".into()
                } else {
                    "competition_inference_not_entailed".into()
                };
                record.unsound_candidate = true;
            }
            _ => {
                record.category = "rejected_step_level".into();
                record.subcategory = kind;
            }
        }
    } else if strict_status == "Unknown" && comp_status == "VerifiedGood" {
        record.category = "verified_good_competition_only".into();
        record.subcategory = if strict_kind == "unknown_reason" {
            "strict_unknown_competition_verified".into()
        } else {
            format!("strict_{strict_kind}_competition_verified")
        };
    } else if matches!(strict_status, "Unknown" | "Timeout")
        || matches!(comp_status, "Unknown" | "Timeout")
    {
        record.category = "unknown".into();
        record.subcategory = if strict_status == "Timeout" || comp_status == "Timeout" {
            "timeout_or_budget".into()
        } else if strict_kind != "unknown_reason" {
            strict_kind.clone()
        } else {
            comp_kind.clone()
        };
    } else {
        record.category = "infrastructure_error".into();
        record.subcategory = "unexpected_verifier_outcome".into();
    }

    let gdv_leaf_copy_policy_mismatch = record.gdv.as_ref().is_some_and(|gdv| {
        gdv.status == "VerifiedBad"
            && gdv_leaf_copy_only_failure(gdv)
            && !matches!(
                strict_kind.as_str(),
                "leaf_provenance_or_version_mismatch" | "proof_serialization_defect"
            )
            && comp_status == "VerifiedGood"
    });
    if gdv_leaf_copy_policy_mismatch {
        record.category = "format_or_provenance_mismatch".into();
        record.subcategory = if record.version_drift {
            "gdv_leaf_copy_representation_mismatch_with_tptp_version_drift".into()
        } else {
            "gdv_leaf_copy_representation_mismatch".into()
        };
        record.unsound_candidate = false;
        record.notes.push(
            "GDV rejected only leaf-copy identity while mrs accepted all reached leaves; this is a literal-order/path/dialect/representation policy disagreement, not step-level unsoundness"
                .into(),
        );
    }

    let mut disagreements = Vec::new();
    if let Some(gdv) = record.gdv.as_ref() {
        let semantic_baseline = matches!(
            gdv.outcome_class.as_str(),
            "semantic_verified_good" | "semantic_verified_bad" | "semantic_unknown"
        );
        if !semantic_baseline {
            record.notes.push(format!(
                "GDV rerun did not produce a semantic baseline (outcome_class={}); not used for disagreement classification",
                gdv.outcome_class
            ));
        } else {
            match gdv.status.as_str() {
                "VerifiedGood" => {
                    if record.category == "rejected_step_level"
                        || record.category == "format_or_provenance_mismatch"
                    {
                        disagreements.push("gdv_accepted_but_mrs_rejected".into());
                    } else if record.category == "unknown"
                        || record.category == "infrastructure_error"
                    {
                        disagreements.push("gdv_accepted_but_mrs_unknown".into());
                    } else if record.category == "verified_good_competition_only" {
                        disagreements.push(
                            "gdv_accepted_and_competition_verified_but_strict_unknown".into(),
                        );
                    }
                }
                "VerifiedBad" => {
                    if gdv_leaf_copy_policy_mismatch {
                        disagreements.push(
                            "gdv_leaf_copy_policy_mismatch_but_mrs_reached_formula_equivalence"
                                .into(),
                        );
                    } else if record.category == "verified_good_strict"
                        || record.category == "verified_good_competition_only"
                    {
                        disagreements.push("gdv_rejected_but_mrs_verified".into());
                    } else if record.category == "unknown" {
                        disagreements.push("gdv_rejected_but_mrs_unknown".into());
                    }
                }
                "Unknown"
                    if record.category == "verified_good_strict"
                        || record.category == "verified_good_competition_only" =>
                {
                    disagreements.push("gdv_inconclusive_but_mrs_verified".into());
                }
                _ => {}
            }
        }
        if gdv.outcome_class == "semantic_verified_good" && record.category == "rejected_step_level"
        {
            record.category = "unknown".into();
            record.subcategory = "gdv_good_mrs_rejected_pending_investigation".into();
            record.unsound_candidate = false;
            record.notes.push(
                "GDV accepted this proof; step-level mrs rejection is recorded as an investigation item, not as confirmed unsoundness"
                    .into(),
            );
        }
    }
    if record.category == "verified_good_strict" && comp_status == "VerifiedBad" {
        disagreements.push("strict_good_competition_bad".into());
    }
    if record.category == "verified_good_strict"
        && comp_status != "VerifiedGood"
        && comp_status != "VerifiedBad"
    {
        disagreements.push(format!(
            "strict_good_competition_{}",
            comp_status.to_ascii_lowercase()
        ));
    }
    if record.category == "verified_good_strict" && comp_status == "VerifiedGood" {
        // Agreement between the two independent mrs tiers.
    }
    record.disagreements = disagreements;
}

fn reason_subcategory(status: &str, reason: &str) -> String {
    if status != "VerifiedBad" && status != "Unknown" {
        return "not_applicable".into();
    }
    let lower = reason.to_ascii_lowercase();
    if status == "Unknown" {
        if lower.contains("deadline") || lower.contains("timeout") || lower.contains("budget") {
            return "timeout_or_budget".into();
        }
        if lower.contains("unsupported strict rule") {
            return "unsupported_rule".into();
        }
        if lower.contains("has no inference rule") || lower.contains("no provenance") {
            return "missing_inference_provenance".into();
        }
        if lower.contains("proof parse") || lower.contains("parse error") {
            return "proof_parse_error".into();
        }
        if lower.contains("no linked problem") || lower.contains("load error") {
            return "problem_binding_error".into();
        }
        return "unknown_reason".into();
    }
    if lower.contains("lowercase") && lower.contains("constant") {
        return "proof_serialization_defect".into();
    }
    if lower.contains("matches no problem premise")
        || lower.contains("not a copy")
        || lower.contains("matches no problem formula")
        || lower.contains("problem premise")
        || lower.contains("provenance")
        || lower.contains("leaf")
    {
        return "leaf_provenance_or_version_mismatch".into();
    }
    if lower.contains("literal order")
        || (lower.contains("literal") && lower.contains("order"))
        || lower.contains("formula equivalence")
    {
        return "formula_representation_mismatch".into();
    }
    if lower.contains("malformed parent reference")
        || lower.contains("references unknown parent")
        || lower.contains("malformed parent")
    {
        return "proof_structure_or_serialization_mismatch".into();
    }
    if lower.contains("rule `") && lower.contains("must have status") {
        return "proof_role_status_mismatch".into();
    }
    if lower.contains("atp ladder refuted entailment")
        || lower.contains("refuted entailment")
        || lower.contains("not entailed")
    {
        return "inference_not_entailed".into();
    }
    if lower.contains("status") && lower.contains("must have") {
        return "proof_role_status_mismatch".into();
    }
    "step_rejected_other".into()
}

fn unsupported_subcategory(record: &AuditRecord) -> String {
    let reason = record
        .scope
        .unsupported_reason
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    if reason.contains("tff")
        || reason.contains("thf")
        || reason.contains("tcf")
        || reason.contains("tpi")
    {
        return "unsupported_dialect".into();
    }
    if reason.contains("no parseable fof/cnf")
        || reason.contains("no top-level $false")
        || reason.contains("line prefixes")
    {
        return "no_parseable_fof_cnf_refutation".into();
    }
    if reason.contains("smtlib") || reason.contains("alethe") {
        return "alethe_or_smtlib".into();
    }
    if reason.contains("connection-matrix") || reason.contains("connection matrix") {
        return "connection_matrix_or_tableau".into();
    }
    if reason.contains("assurance") || reason.contains("assumption artifact") {
        return "assurance_or_model_artifact".into();
    }
    if reason.contains("model-finder") {
        return "model_finder_certificate".into();
    }
    if reason.contains("opaque zero-parent") {
        return "opaque_zero_parent_certificate".into();
    }
    if reason.contains("problem") && reason.contains("parse") {
        return "problem_unparsed".into();
    }
    if reason.contains("no parseable") {
        return "no_parseable_proof".into();
    }
    "unsupported_other".into()
}

fn write_evidence_artifact(verdict_dir: &Path, record: &AuditRecord) -> ToolResult<()> {
    // The raw copies already live under evidence/raw; verdict-directory
    // entries avoid duplicating large proof/problem bodies while preserving
    // stable relative pointers and hashes for each solution verdict.
    let pointer = format!(
        "proof={}\nproof_sha256={}\nsolution_archive={}\nsolution_archive_sha256={}\nproblem={}\nproblem_sha256={}\nproblem_archive={}\nproblem_archive_sha256={}\n",
        record.proof.path,
        record.proof.sha256,
        record.proof.source_archive_path,
        record.proof.source_archive_sha256,
        record.problem_artifact.main_path,
        record.problem_artifact.main_sha256,
        record.problem_artifact.archive_path,
        record.problem_artifact.archive_sha256
    );
    fs::write(verdict_dir.join("inputs.txt"), pointer)?;
    Ok(())
}

fn write_reports(output: &Path, records: &[AuditRecord]) -> ToolResult<()> {
    let mut by_category: BTreeMap<String, Vec<&AuditRecord>> = BTreeMap::new();
    let mut by_subcategory: BTreeMap<String, usize> = BTreeMap::new();
    let mut gdv_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut gdv_class_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut strict_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut competition_counts: BTreeMap<String, usize> = BTreeMap::new();
    for record in records {
        by_category
            .entry(record.category.clone())
            .or_default()
            .push(record);
        *by_subcategory
            .entry(format!("{}/{}", record.category, record.subcategory))
            .or_default() += 1;
        if let Some(gdv) = &record.gdv {
            *gdv_counts.entry(gdv.status.clone()).or_default() += 1;
            *gdv_class_counts
                .entry(gdv.outcome_class.clone())
                .or_default() += 1;
        }
        if let Some(strict) = &record.strict {
            *strict_counts.entry(strict.status.clone()).or_default() += 1;
        }
        if let Some(competition) = &record.competition {
            *competition_counts
                .entry(competition.status.clone())
                .or_default() += 1;
        }
    }
    let disagreements = records
        .iter()
        .filter(|record| !record.disagreements.is_empty())
        .collect::<Vec<_>>();
    let candidate_unsound = records
        .iter()
        .filter(|record| record.unsound_candidate)
        .collect::<Vec<_>>();
    let report_json = json!({
        "schema": SCHEMA,
        "policy": "report-only archive audit; raw bytes preserved and never rewritten; unsupported/unknown are separate from step-level rejection",
        "summary": {
            "total_records": records.len(),
            "by_category": by_category.iter().map(|(key, values)| (key.clone(), values.len())).collect::<BTreeMap<_, _>>(),
            "by_subcategory": by_subcategory,
            "gdv_status_counts": gdv_counts,
            "gdv_outcome_class_counts": gdv_class_counts,
            "strict_status_counts": strict_counts,
            "competition_status_counts": competition_counts,
            "disagreements": disagreements.len(),
            "candidate_unsound": candidate_unsound.len(),
        },
        "categories": by_category.iter().map(|(key, values)| {
            let entries = values.iter().map(|record| json!({
                "solution_id": record.solution_id,
                "problem": record.problem,
                "proof_file": record.proof_file,
                "subcategory": record.subcategory,
                "version_drift": record.version_drift,
                "strict_status": record.strict.as_ref().map(|run| &run.status),
                "strict_reason": record.strict.as_ref().and_then(|run| run.reason.as_ref()),
                "competition_status": record.competition.as_ref().map(|run| &run.status),
                "competition_reason": record.competition.as_ref().and_then(|run| run.reason.as_ref()),
                "gdv_status": record.gdv.as_ref().map(|run| &run.status),
                "gdv_outcome_class": record.gdv.as_ref().map(|run| &run.outcome_class),
                "gdv_reason": record.gdv.as_ref().and_then(|run| run.reason.as_ref()),
                "unsound_candidate": record.unsound_candidate,
                "disagreements": record.disagreements,
                "infrastructure_errors": record.infrastructure_errors,
                "notes": record.notes,
            })).collect::<Vec<_>>();
            (key.clone(), entries)
        }).collect::<BTreeMap<_, _>>(),
    });
    write_json_atomic(&output.join("report.json"), &report_json)?;
    let categorized = json!({
        "schema": SCHEMA,
        "unsupported": records.iter().filter(|r| r.category == "unsupported").map(|r| json!({
            "solution_id": r.solution_id, "subcategory": r.subcategory,
            "reason": r.scope.unsupported_reason, "proof_dialect": r.scope.proof_dialect,
            "problem_dialect": r.scope.problem_dialect,
        })).collect::<Vec<_>>(),
        "unknown": records.iter().filter(|r| r.category == "unknown").map(|r| json!({
            "solution_id": r.solution_id, "subcategory": r.subcategory,
            "strict_reason": r.strict.as_ref().and_then(|run| run.reason.as_ref()),
            "competition_reason": r.competition.as_ref().and_then(|run| run.reason.as_ref()),
        })).collect::<Vec<_>>(),
        "format_or_provenance_mismatch": records.iter().filter(|r| r.category == "format_or_provenance_mismatch").map(|r| json!({
            "solution_id": r.solution_id, "subcategory": r.subcategory,
            "version_drift": r.version_drift,
            "strict_reason": r.strict.as_ref().and_then(|run| run.reason.as_ref()),
            "competition_reason": r.competition.as_ref().and_then(|run| run.reason.as_ref()),
            "gdv_reason": r.gdv.as_ref().and_then(|run| run.reason.as_ref()),
        })).collect::<Vec<_>>(),
        "rejected_step_level": records.iter().filter(|r| r.category == "rejected_step_level").map(|r| json!({
            "solution_id": r.solution_id, "subcategory": r.subcategory,
            "unsound_candidate": r.unsound_candidate,
            "strict_reason": r.strict.as_ref().and_then(|run| run.reason.as_ref()),
            "competition_reason": r.competition.as_ref().and_then(|run| run.reason.as_ref()),
            "gdv_status": r.gdv.as_ref().map(|run| &run.status),
            "gdv_outcome_class": r.gdv.as_ref().map(|run| &run.outcome_class),
            "gdv_reason": r.gdv.as_ref().and_then(|run| run.reason.as_ref()),
            "notes": r.notes,
        })).collect::<Vec<_>>(),
        "disagreements": disagreements.iter().map(|r| json!({
            "solution_id": r.solution_id, "category": r.category, "subcategory": r.subcategory,
            "disagreements": r.disagreements,
            "strict_status": r.strict.as_ref().map(|run| &run.status),
            "strict_reason": r.strict.as_ref().and_then(|run| run.reason.as_ref()),
            "competition_status": r.competition.as_ref().map(|run| &run.status),
            "competition_reason": r.competition.as_ref().and_then(|run| run.reason.as_ref()),
            "gdv_status": r.gdv.as_ref().map(|run| &run.status),
            "gdv_outcome_class": r.gdv.as_ref().map(|run| &run.outcome_class),
            "gdv_reason": r.gdv.as_ref().and_then(|run| run.reason.as_ref()),
        })).collect::<Vec<_>>(),
    });
    write_json_atomic(&output.join("categorized.json"), &categorized)?;
    let markdown = render_markdown(records, &report_json, &disagreements);
    write_text_atomic(&output.join("report.md"), &markdown)?;
    Ok(())
}

fn render_markdown(
    records: &[AuditRecord],
    report: &Value,
    disagreements: &[&AuditRecord],
) -> String {
    let mut out = String::new();
    out.push_str("# TSTP Solutions archive audit (report-only)\n\n");
    out.push_str(
        "This report is an audit-only observation of the SeeTPTP TSTP Solutions archive. ",
    );
    out.push_str("The archive was not mutated and no archived proof was rewritten. ");
    out.push_str("v1 scope is parsed FOF/CNF refutation derivations bound to the downloaded problem bundle; ");
    out.push_str("Alethe/S-expression, TFF/THF/TCF/TPI, connection-matrix, model-finder/assumption/assurance, ");
    out.push_str("and model-certificate artifacts are categorized as unsupported/out-of-scope rather than rejected as unsound.\n\n");
    out.push_str("## Summary\n\n");
    out.push_str("| Category | Count |\n|---|---:|\n");
    if let Some(categories) = report["summary"]["by_category"].as_object() {
        for (key, value) in categories {
            out.push_str(&format!("| {key} | {value} |\n"));
        }
    }
    out.push_str(&format!(
        "\nTotal records: {}; disagreement records: {}; candidate unsound records: {}.\n\n",
        records.len(),
        disagreements.len(),
        records.iter().filter(|r| r.unsound_candidate).count()
    ));
    out.push_str("## Verifier and GDV outcome counts\n\n");
    for key in [
        "strict_status_counts",
        "competition_status_counts",
        "gdv_status_counts",
    ] {
        out.push_str(&format!("### {key}\n\n"));
        if let Some(values) = report["summary"][key].as_object() {
            if values.is_empty() {
                out.push_str("_Not run / no records._\n\n");
            } else {
                for (status, count) in values {
                    out.push_str(&format!("- `{status}`: {count}\n"));
                }
                out.push('\n');
            }
        }
    }
    out.push_str("## Candidate unsound / step-level rejections\n\n");
    let rejected = records
        .iter()
        .filter(|r| r.category == "rejected_step_level")
        .collect::<Vec<_>>();
    if rejected.is_empty() {
        out.push_str("None in this audit batch.\n\n");
    } else {
        for record in rejected {
            out.push_str(&format!(
                "### `{}` ({})\n\n",
                record.solution_id, record.subcategory
            ));
            out.push_str(&format!(
                "- **unsound candidate**: {}\n- **strict**: {} — {}\n- **competition**: {} — {}\n- **GDV**: {} — {}\n- **disagreements**: {}\n",
                record.unsound_candidate,
                record.strict.as_ref().map(|r| r.status.as_str()).unwrap_or("not-run"),
                md_escape(record.strict.as_ref().and_then(|r| r.reason.as_deref()).unwrap_or("")),
                record.competition.as_ref().map(|r| r.status.as_str()).unwrap_or("not-run"),
                md_escape(record.competition.as_ref().and_then(|r| r.reason.as_deref()).unwrap_or("")),
                record.gdv.as_ref().map(|r| r.status.as_str()).unwrap_or("not-run"),
                md_escape(record.gdv.as_ref().and_then(|r| r.reason.as_deref()).unwrap_or("")),
                if record.disagreements.is_empty() { "none".to_string() } else { record.disagreements.join(", ") },
            ));
            for note in &record.notes {
                out.push_str(&format!("- **note**: {}\n", md_escape(note)));
            }
            out.push_str(&format!("- **evidence**: `{}`\n\n", record.evidence_dir));
        }
    }
    out.push_str("## GDV / mrs disagreements (investigate before claiming unsoundness)\n\n");
    if disagreements.is_empty() {
        out.push_str("None in this audit batch.\n\n");
    } else {
        for record in disagreements {
            out.push_str(&format!(
                "- `{}` — {}; strict={}, competition={}, GDV={} (GDV reason: {}). Evidence: `{}`\n",
                record.solution_id,
                record.disagreements.join(", "),
                record
                    .strict
                    .as_ref()
                    .map(|r| r.status.as_str())
                    .unwrap_or("not-run"),
                record
                    .competition
                    .as_ref()
                    .map(|r| r.status.as_str())
                    .unwrap_or("not-run"),
                record
                    .gdv
                    .as_ref()
                    .map(|r| r.status.as_str())
                    .unwrap_or("not-run"),
                md_escape(
                    record
                        .gdv
                        .as_ref()
                        .and_then(|r| r.reason.as_deref())
                        .unwrap_or("")
                ),
                record.evidence_dir
            ));
        }
        out.push('\n');
    }
    out.push_str("## Format / provenance mismatches (not automatically unsound)\n\n");
    let mismatches = records
        .iter()
        .filter(|r| r.category == "format_or_provenance_mismatch")
        .collect::<Vec<_>>();
    if mismatches.is_empty() {
        out.push_str("None in this audit batch.\n\n");
    } else {
        for record in mismatches {
            out.push_str(&format!(
                "- `{}` ({}) — strict: {}; competition: {}; GDV: {}. {}\n",
                record.solution_id,
                record.subcategory,
                md_escape(&verdict_run_summary(record.strict.as_ref())),
                md_escape(&verdict_run_summary(record.competition.as_ref())),
                record
                    .gdv
                    .as_ref()
                    .map(|r| r.status.as_str())
                    .unwrap_or("not-run"),
                if record.version_drift {
                    "TPTP version drift recorded."
                } else {
                    ""
                }
            ));
        }
        out.push('\n');
    }
    out.push_str("## Unsupported / out of scope\n\n");
    let unsupported = records
        .iter()
        .filter(|r| r.category == "unsupported")
        .collect::<Vec<_>>();
    if unsupported.is_empty() {
        out.push_str("None in this audit batch.\n\n");
    } else {
        let mut grouped: BTreeMap<&str, Vec<&AuditRecord>> = BTreeMap::new();
        for record in &unsupported {
            grouped
                .entry(record.subcategory.as_str())
                .or_default()
                .push(record);
        }
        for (subcategory, values) in grouped {
            out.push_str(&format!("### {subcategory} ({})\n\n", values.len()));
            for record in values {
                out.push_str(&format!(
                    "- `{}` — {}\n",
                    record.solution_id,
                    md_escape(record.scope.unsupported_reason.as_deref().unwrap_or(""))
                ));
            }
            out.push('\n');
        }
    }
    out.push_str("## Unknown / unverified\n\n");
    let unknown = records
        .iter()
        .filter(|r| r.category == "unknown")
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        out.push_str("None in this audit batch.\n\n");
    } else {
        let mut grouped: BTreeMap<&str, Vec<&AuditRecord>> = BTreeMap::new();
        for record in &unknown {
            grouped
                .entry(record.subcategory.as_str())
                .or_default()
                .push(record);
        }
        for (subcategory, values) in grouped {
            out.push_str(&format!("### {subcategory} ({})\n\n", values.len()));
            for record in values {
                out.push_str(&format!(
                    "- `{}` — strict: {}; competition: {}\n",
                    record.solution_id,
                    md_escape(
                        record
                            .strict
                            .as_ref()
                            .and_then(|r| r.reason.as_deref())
                            .unwrap_or("not-run")
                    ),
                    md_escape(
                        record
                            .competition
                            .as_ref()
                            .and_then(|r| r.reason.as_deref())
                            .unwrap_or("not-run")
                    )
                ));
            }
            out.push('\n');
        }
    }
    out.push_str("## VerifiedGood records\n\n");
    let verified_strict = records
        .iter()
        .filter(|r| r.category == "verified_good_strict")
        .collect::<Vec<_>>();
    let verified_comp = records
        .iter()
        .filter(|r| r.category == "verified_good_competition_only")
        .collect::<Vec<_>>();
    out.push_str(&format!(
        "- strict-certified: {}\n- competition-only certified: {}\n\n",
        verified_strict.len(),
        verified_comp.len()
    ));
    if !verified_strict.is_empty() {
        out.push_str("### Strict-certified solutions\n\n");
        for record in verified_strict {
            out.push_str(&format!("- `{}`\n", record.solution_id));
        }
        out.push('\n');
    }
    if !verified_comp.is_empty() {
        out.push_str("### Competition-only verified solutions\n\n");
        for record in verified_comp {
            out.push_str(&format!(
                "- `{}` — strict: {}\n",
                record.solution_id,
                md_escape(
                    record
                        .strict
                        .as_ref()
                        .and_then(|r| r.reason.as_deref())
                        .unwrap_or("not-run")
                )
            ));
        }
        out.push('\n');
    }
    out.push_str("## Evidence and provenance\n\n");
    out.push_str("- `identity.json`: tool/prover/GDV hashes and audit configuration.\n");
    out.push_str("- `manifest.json` / `manifest.jsonl`: one provenance record per solution (raw proof/problem hashes, metadata, verdicts, step-level reasons, identity checks, category).\n");
    out.push_str("- `report.json` / `categorized.json`: machine-readable categorized summary; `categorized.json` lists every unsupported, unknown, mismatch, rejection, and disagreement record.\n");
    out.push_str("- `evidence/raw/`: exact raw proof, problem/include, problem-tarball, and solution-tarball bytes; `evidence/verdicts/`: raw stdout/stderr/GDV logs and hash-bound input pointers.\n");
    out.push_str("- `proposed-repairs/`: kept empty for this report-only run; any proposed repaired artifact must be reviewed separately and is never used as audit input.\n");
    out
}

fn verdict_run_summary(run: Option<&VerdictRun>) -> String {
    let Some(run) = run else {
        return "not-run".into();
    };
    match run.reason.as_deref() {
        Some(reason) if !reason.is_empty() => format!("{} — {reason}", run.status),
        _ => run.status.clone(),
    }
}

fn md_escape(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> ToolResult<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, bytes)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(temporary, path)?;
    Ok(())
}

fn write_text_atomic(path: &Path, text: &str) -> ToolResult<()> {
    let temporary = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&temporary, text)?;
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(temporary, path)?;
    Ok(())
}

fn resolve_fresh_directory(path: &Path) -> ToolResult<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let parent = absolute
        .parent()
        .ok_or_else(|| format!("output has no parent: {}", path.display()))?;
    fs::create_dir_all(parent)?;
    let parent = parent.canonicalize()?;
    let name = absolute
        .file_name()
        .ok_or_else(|| format!("output has no filename: {}", path.display()))?;
    Ok(parent.join(name))
}

fn relative_evidence_path(output: &Path, path: &Path) -> String {
    path.strip_prefix(output)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn relative_verdict_path(path: &Path) -> String {
    // Keep log paths relative to the per-solution verdict directory. The
    // caller joins this with evidence_dir.
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn safe_relative(relative: &str) -> ToolResult<PathBuf> {
    if relative.is_empty() {
        return Err("empty relative path".into());
    }
    let path = Path::new(relative);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(format!("unsafe relative path: {relative}").into());
    }
    Ok(path.to_path_buf())
}

fn validate_component(value: &str, label: &str) -> ToolResult<()> {
    if value.is_empty()
        || value == "."
        || value == ".."
        || value.bytes().any(|byte| {
            !(byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+' | b'.' | b'^'))
        })
    {
        return Err(format!("invalid {label} name: {value:?}").into());
    }
    Ok(())
}

fn safe_filename_component(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'+') {
                byte as char
            } else {
                '_'
            }
        })
        .collect()
}

fn percent_encode_segment(value: &str) -> String {
    let mut output = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn copy_directory_regular_files(source: &Path, destination: &Path) -> ToolResult<()> {
    fs::create_dir_all(destination)?;
    for entry in WalkDir::new(source).follow_links(false) {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        let file_type = metadata.file_type();
        if file_type.is_symlink() {
            return Err(format!(
                "refusing symlink in materialized bundle: {}",
                entry.path().display()
            )
            .into());
        }
        if file_type.is_dir() {
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let relative = entry.path().strip_prefix(source)?;
        let target = destination.join(relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &target)?;
    }
    Ok(())
}

fn remove_dir_if_exists(path: &Path) -> ToolResult<()> {
    if path.exists() {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

fn hex_digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn git_output(args: &[&str]) -> String {
    Command::new("git")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn git_revision_in_dir(dir: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let revision = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!revision.is_empty()).then_some(revision)
}

#[derive(Debug, Clone)]
struct AtpBinaryInfo {
    path: PathBuf,
    sha256: String,
    version: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct AtpToolPaths {
    eprover: Option<PathBuf>,
    vampire: Option<PathBuf>,
}

fn discover_atp_binary(name: &str) -> Option<AtpBinaryInfo> {
    let env_name = format!("MRS_PROOVER_{}", name.to_ascii_uppercase());
    let mut candidates = Vec::new();
    if let Ok(value) = std::env::var(&env_name) {
        candidates.push(PathBuf::from(value));
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    candidates.push(
        workspace
            .join("crates/mrs-bench/systems")
            .join(name)
            .join("bin")
            .join(name),
    );
    candidates.push(PathBuf::from(format!(
        "crates/mrs-bench/systems/{name}/bin/{name}"
    )));
    candidates.push(PathBuf::from(format!("systems/{name}/bin/{name}")));
    candidates.push(PathBuf::from(format!("/usr/local/bin/{name}")));
    candidates.push(PathBuf::from(format!("/usr/bin/{name}")));
    let path = candidates.into_iter().find(|path| path.is_file())?;
    let path = path.canonicalize().unwrap_or(path);
    let sha256 = bench::sha256_file(&path).ok()?;
    let version = binary_version(&path);
    Some(AtpBinaryInfo {
        path,
        sha256,
        version,
    })
}

fn binary_version(path: &Path) -> Option<String> {
    let mut child = Command::new(path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    match child.wait_timeout(Duration::from_secs(5)).ok()? {
        Some(_) => {}
        None => {
            autosearch::terminate_child(&mut child);
            let _ = child.wait();
            return None;
        }
    }
    let output = child.wait_with_output().ok()?;
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(line.chars().take(512).collect())
}

fn atp_binary_json(info: &AtpBinaryInfo) -> Value {
    json!({
        "path": info.path,
        "sha256": info.sha256,
        "version": info.version,
    })
}

fn command_to_string(command: &Command) -> String {
    let mut parts = Vec::new();
    parts.push(shell_quote(&command.get_program().to_string_lossy()));
    for arg in command.get_args() {
        parts.push(shell_quote(&arg.to_string_lossy()));
    }
    parts.join(" ")
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_./:=+,@%^".contains(&byte))
    {
        return value.to_owned();
    }
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_domains_and_solved_unsolved_problem_links() {
        let root = r#"
            <a class="item" title="SYN" href="/?folder=TPTPWorld/TSTP/Solutions/SYN/">
            <a class="item unsolved" title="LIN: no solutions" href="/?folder=TPTPWorld/TSTP/Solutions/LIN/">
            <a class="item" title="AGT" href="/?folder=TPTPWorld/TSTP/Solutions/AGT/">
        "#;
        assert_eq!(parse_domains(root), vec!["SYN", "LIN", "AGT"]);
        let domain = r#"
            <a class="item" title="SYN343-1" href="/?folder=TPTPWorld/TSTP/Solutions/SYN/SYN343-1/">
            <a class="item unsolved" title="SYN000+2: no solutions" href="/?folder=TPTPWorld/TSTP/Solutions/SYN/SYN000%2B2/">
            <a class="item" title="SYN000+1" href="/?folder=TPTPWorld/TSTP/Solutions/SYN/SYN000%2B1/">
        "#;
        let (solved, unsolved) = parse_domain_problems(domain, "SYN").unwrap();
        assert_eq!(solved, vec!["SYN343-1", "SYN000+1"]);
        assert_eq!(unsolved, vec!["SYN000+2"]);
    }

    #[test]
    fn proof_inspection_distinguishes_supported_refutation_from_dialects() {
        let fof = "% SZS output start Proof\nfof(a,axiom,p).\nfof(b,plain,$false,inference(resolution,[status(thm)],[a])).\n";
        let inspection = inspect_proof(fof);
        assert!(inspection.supported);
        assert!(inspection.has_false_root);
        assert_eq!(inspection.dialect, "fof");

        let cnf = "cnf(a,negated_conjecture,p).\ncnf(b,plain,$false,inference(resolution,[status(thm)],[a])).\n";
        let inspection = inspect_proof(cnf);
        assert!(inspection.supported);
        assert_eq!(inspection.dialect, "cnf");

        let tff = "tff(a,axiom,p).\ntff(b,plain,$false,inference(resolution,[status(thm)],[a])).\n";
        let inspection = inspect_proof(tff);
        assert!(!inspection.supported);
        assert!(inspection.dialect.contains("tff"));

        let wrapped = "% 0.19/0.38  cnf(a,negated_conjecture,p).\n% 0.19/0.38  cnf(b,plain,$false,inference(resolution,[status(thm)],[a])).\n";
        let inspection = inspect_proof(wrapped);
        assert!(!inspection.supported);
        assert!(inspection.line_prefixed);
        assert!(inspection.sniffed_keywords.contains(&"cnf".to_owned()));

        let alethe = "% SZS output start Proof\n(step @p1 (assume h1 false))\n";
        let inspection = inspect_proof(alethe);
        assert!(!inspection.supported);
        assert!(
            inspection
                .sniffed_keywords
                .iter()
                .any(|key| key == "smtlib-alethe")
        );

        let opaque = "cnf(root,plain,$false,inference(cadical,[status(thm)],[])).\n";
        let inspection = inspect_proof(opaque);
        assert!(!inspection.supported);
        assert!(
            inspection
                .unsupported_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("opaque zero-parent"))
        );

        let model_finder =
            "fof(root,plain,$false,inference(finite_model_not_found_(exhausted),[],[a])).\n";
        let inspection = inspect_proof(model_finder);
        assert!(!inspection.supported);
        assert!(
            inspection
                .unsupported_reason
                .as_deref()
                .is_some_and(|reason| reason.contains("model-finder"))
        );
    }

    #[test]
    fn tarball_validation_rejects_parent_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("bad.tgz");
        let payload = temp.path().join("payload");
        fs::create_dir_all(payload.join("PROBLEM")).unwrap();
        fs::write(payload.join("PROBLEM/file.s"), "x").unwrap();
        let status = Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&payload)
            .arg("PROBLEM/file.s")
            .status()
            .unwrap();
        assert!(status.success());
        let entries = validate_tarball(&archive).unwrap();
        assert_eq!(entries[0].relative, "PROBLEM/file.s");
        assert!(safe_relative("../escape").is_err());
        assert!(validate_component("SYN343-1", "problem").is_ok());
        assert!(validate_component("../bad", "problem").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn tarball_validation_rejects_symlinks_before_extraction() {
        let temp = tempfile::tempdir().unwrap();
        let archive = temp.path().join("link.tgz");
        let payload = temp.path().join("payload");
        fs::create_dir_all(&payload).unwrap();
        fs::write(payload.join("target"), "x").unwrap();
        std::os::unix::fs::symlink("target", payload.join("link")).unwrap();
        let status = Command::new("tar")
            .args(["-czf"])
            .arg(&archive)
            .arg("-C")
            .arg(&payload)
            .arg("target")
            .arg("link")
            .status()
            .unwrap();
        assert!(status.success());
        let error = validate_tarball(&archive).expect_err("symlink must be rejected");
        assert!(error.to_string().contains("non-regular"));
    }

    #[test]
    fn reason_classification_separates_leaf_mismatch_from_entailment_failure() {
        assert_eq!(
            reason_subcategory(
                "VerifiedBad",
                "node 1: leaf 4 with anonymous provenance matches no problem premise"
            ),
            "leaf_provenance_or_version_mismatch"
        );
        assert_eq!(
            reason_subcategory(
                "VerifiedBad",
                "step 5: ATP ladder refuted entailment by premises"
            ),
            "inference_not_entailed"
        );
        assert_eq!(
            reason_subcategory("Unknown", "node `c_0_5` has no inference rule"),
            "missing_inference_provenance"
        );
        assert_eq!(
            reason_subcategory(
                "VerifiedBad",
                "node less_successor references unknown parent input"
            ),
            "proof_structure_or_serialization_mismatch"
        );
    }

    #[test]
    fn gdv_leaf_copy_only_failure_recognizes_representation_policy_mismatch() {
        let mut run = GdvRun {
            command: "GDV".into(),
            working_dir: None,
            mode: 1,
            time_limit_seconds: 10,
            status: "VerifiedBad".into(),
            outcome_class: "semantic_verified_bad".into(),
            reason: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "gdv.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "gdv.stderr".into(),
            stderr_sha256: "x".into(),
            environment_failure_lines: Vec::new(),
            failure_lines: vec![
                "WARNING: Leaf axiom(_like) formulae are unsatisfiable".into(),
                "FAILURE: Leaf 'clause2' is not a copy of 'clause2' (from the problem)".into(),
                "WARNING: Leaf 'clause2' is not a copy of any problem formula".into(),
                "FAILURE: Failed verification".into(),
            ],
        };
        assert!(gdv_leaf_copy_only_failure(&run));
        run.failure_lines
            .push("FAILURE: Derived step is invalid".into());
        assert!(!gdv_leaf_copy_only_failure(&run));
    }

    #[test]
    fn record_classification_flags_gdv_disagreement_and_blocks_unsound_claim() {
        let mut record = infrastructure_record(
            &ProblemRef {
                domain: "SYN".into(),
                problem: "SYN343-1".into(),
                name: "SYN/SYN343-1".into(),
            },
            "fixture".into(),
        );
        record.category.clear();
        record.scope.in_scope = true;
        record.strict = Some(VerdictRun {
            command: "mrs-proover --strict".into(),
            status: "VerifiedBad".into(),
            raw_status: Some("VerifiedBad".into()),
            reason: Some("node 5: ATP ladder refuted entailment by premises".into()),
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "strict.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "strict.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: Some(json!({"proof_sha256": "p", "problem_sha256": "q"})),
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: None,
        });
        record.competition = Some(VerdictRun {
            command: "mrs-proover --workers 1".into(),
            status: "VerifiedBad".into(),
            raw_status: Some("VerifiedBad".into()),
            reason: Some("step 5: ATP ladder refuted entailment by premises".into()),
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "competition.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "competition.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: Some(json!({"proof_sha256": "p", "problem_sha256": "q"})),
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: Some(1),
        });
        record.gdv = Some(GdvRun {
            command: "GDV".into(),
            working_dir: None,
            mode: 1,
            time_limit_seconds: 10,
            status: "VerifiedGood".into(),
            outcome_class: "semantic_verified_good".into(),
            reason: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "gdv.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "gdv.stderr".into(),
            stderr_sha256: "x".into(),
            environment_failure_lines: Vec::new(),
            failure_lines: Vec::new(),
        });
        classify_record(&mut record);
        assert_eq!(record.category, "unknown");
        assert_eq!(
            record.subcategory,
            "gdv_good_mrs_rejected_pending_investigation"
        );
        assert!(!record.unsound_candidate);
        assert!(
            record
                .disagreements
                .iter()
                .any(|value| value == "gdv_accepted_but_mrs_rejected")
        );
    }

    #[test]
    fn parse_szs_status_handles_reasons_and_plain_status() {
        assert_eq!(
            parse_szs_status("% SZS status VerifiedBad : node 1: bad step\n"),
            (Some("VerifiedBad".into()), Some("node 1: bad step".into()))
        );
        assert_eq!(
            parse_szs_status("% SZS status VerifiedGood\n"),
            (Some("VerifiedGood".into()), None)
        );
    }

    #[test]
    fn parses_competition_step_outcomes() {
        assert_eq!(step_line_outcome("leaf -> Some(Sound)"), "sound");
        assert_eq!(
            step_line_outcome("leaf -> Some(Unsound(reason))"),
            "unsound"
        );
        assert_eq!(
            step_line_outcome("leaf -> Some(Unknown(reason))"),
            "unknown"
        );
        assert_eq!(step_line_outcome("unrecognized"), "other");
    }

    #[test]
    fn nested_false_is_not_a_refutation_root() {
        let fof = "fof(a,axiom,(p => $false)).\n";
        let inspection = inspect_proof(fof);
        assert!(!inspection.has_false_root);
        assert!(!inspection.supported);

        let cnf = "cnf(a,axiom,p | $false).\n";
        let inspection = inspect_proof(cnf);
        assert!(!inspection.has_false_root);
        assert!(!inspection.supported);
    }

    #[test]
    fn metadata_parses_version_and_records_drift_and_notes() {
        let proof = "% File : SPASS---3.9\n% Problem : SYN343-1 : TPTP v8.1.0. Released v1.2.0.\n% Output : Assurance 0s\n% SZS Type : -\n";
        let problem = "% File : SYN343-1 : TPTP v10.0.1. Released v1.2.0.\n% Status : Theorem\n";
        let proof_metadata = parse_proof_metadata(proof);
        let problem_metadata = parse_problem_metadata(problem);
        assert_eq!(proof_metadata.problem.as_deref(), Some("SYN343-1"));
        assert!(version_drift(&proof_metadata, &problem_metadata));
        let mut record = infrastructure_record(
            &ProblemRef {
                domain: "SYN".into(),
                problem: "SYN343-1".into(),
                name: "SYN/SYN343-1".into(),
            },
            "fixture".into(),
        );
        record.proof_metadata = proof_metadata;
        record.problem_metadata = problem_metadata;
        record.version_drift = true;
        let notes = metadata_notes(&mut record, proof);
        assert!(notes.iter().any(|note| note.contains("TPTP version drift")));
        assert!(
            notes
                .iter()
                .any(|note| note.contains("assurance/model output"))
        );
    }

    #[test]
    fn separates_non_derivation_solution_scopes() {
        let mut metadata = empty_proof_metadata();
        metadata.file = Some("Darwin---1.4.5".into());
        metadata.output = Some("Assurance 0s".into());
        assert!(
            proof_scope_exclusion(&metadata, "Darwin---1.4.5.UNS-Ass.s")
                .is_some_and(|reason| reason.contains("assurance"))
        );
        let metadata = ProofMetadata {
            file: Some("ConnectPP---0.7.2".into()),
            ..empty_proof_metadata()
        };
        assert!(
            proof_scope_exclusion(&metadata, "ConnectPP---0.7.2.UNS-Prf.s")
                .is_some_and(|reason| reason.contains("connection-matrix"))
        );
        let metadata = empty_proof_metadata();
        assert!(proof_scope_exclusion(&metadata, "Prover9---2026-6A.UNS-CRf.s").is_none());
    }

    #[test]
    fn gdv_failure_classification_separates_environment_from_semantic() {
        assert!(is_gdv_environment_failure_line(
            " ERROR: curl failed: Could not connect to server"
        ));
        assert!(is_gdv_environment_failure_line(
            " ERROR: Could not start remote SystemOnTPTP"
        ));
        assert!(!is_gdv_environment_failure_line(
            " SUCCESS: 'c_0_2' is a thm of 'query_1'"
        ));
        assert_eq!(
            classify_gdv_outcome(
                "GaveUp",
                false,
                &["ERROR: curl failed: timeout".into()],
                false
            ),
            "environment_failure"
        );
        assert_eq!(
            classify_gdv_outcome("GaveUp", false, &[], true),
            "parse_or_input_failure"
        );
        assert_eq!(
            classify_gdv_outcome("SyntaxError", false, &[], false),
            "parse_or_input_failure"
        );
        assert_eq!(
            classify_gdv_outcome("VerifiedBad", false, &[], false),
            "semantic_verified_bad"
        );
        assert_eq!(
            classify_gdv_outcome("Unknown", false, &["curl failed".into()], false),
            "semantic_unknown_with_environment_warnings"
        );
    }

    #[test]
    fn gdv_environment_failure_is_not_counted_as_a_disagreement() {
        let mut record = infrastructure_record(
            &ProblemRef {
                domain: "SYN".into(),
                problem: "SYN343-1".into(),
                name: "SYN/SYN343-1".into(),
            },
            "fixture".into(),
        );
        record.category.clear();
        record.scope.in_scope = true;
        record.strict = Some(VerdictRun {
            command: "mrs-proover --strict".into(),
            status: "VerifiedGood".into(),
            raw_status: Some("VerifiedGood".into()),
            reason: None,
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "strict.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "strict.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: Some(json!({"proof_sha256": "p", "problem_sha256": "q"})),
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: None,
        });
        record.competition = Some(VerdictRun {
            command: "mrs-proover --workers 2".into(),
            status: "VerifiedGood".into(),
            raw_status: Some("VerifiedGood".into()),
            reason: None,
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "competition.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "competition.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: Some(json!({"proof_sha256": "p", "problem_sha256": "q"})),
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: Some(2),
        });
        record.gdv = Some(GdvRun {
            command: "GDV".into(),
            working_dir: None,
            mode: 1,
            time_limit_seconds: 10,
            status: "GaveUp".into(),
            outcome_class: "environment_failure".into(),
            reason: None,
            exit_code: Some(1),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "gdv.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "gdv.stderr".into(),
            stderr_sha256: "x".into(),
            environment_failure_lines: vec!["ERROR: curl failed".into()],
            failure_lines: vec!["ERROR: curl failed".into()],
        });
        classify_record(&mut record);
        assert_eq!(record.category, "verified_good_strict");
        assert!(record.disagreements.is_empty());
        assert!(
            record
                .notes
                .iter()
                .any(|note| note.contains("did not produce a semantic baseline"))
        );
    }

    #[test]
    fn competition_rejection_without_anchored_premises_is_not_unsound() {
        let mut record = infrastructure_record(
            &ProblemRef {
                domain: "SYN".into(),
                problem: "SYN343-1".into(),
                name: "SYN/SYN343-1".into(),
            },
            "fixture".into(),
        );
        record.scope.in_scope = true;
        record.strict = Some(VerdictRun {
            command: "mrs-proover --strict".into(),
            status: "Unknown".into(),
            raw_status: Some("Unknown".into()),
            reason: Some("node `leaf` has no provenance and no parents".into()),
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "strict.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "strict.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: None,
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: None,
        });
        record.competition = Some(VerdictRun {
            command: "mrs-proover --workers 1".into(),
            status: "VerifiedBad".into(),
            raw_status: Some("VerifiedBad".into()),
            reason: Some("step leaf: ATP ladder refuted entailment by premises".into()),
            subcategory: None,
            exit_code: Some(0),
            timed_out: false,
            elapsed_ms: 1,
            stdout_path: "competition.stdout".into(),
            stdout_sha256: "x".into(),
            stderr_path: "competition.stderr".into(),
            stderr_sha256: "x".into(),
            input_identity: None,
            input_identity_binds_proof: true,
            input_identity_binds_problem: true,
            step_counts: BTreeMap::new(),
            non_sound_steps: Vec::new(),
            workers: Some(1),
        });
        classify_record(&mut record);
        assert_eq!(record.category, "unknown");
        assert_eq!(
            record.subcategory,
            "competition_rejected_unanchored_premise"
        );
        assert!(!record.unsound_candidate);
    }

    #[test]
    fn shell_quote_preserves_simple_arguments_and_quotes_spaces() {
        assert_eq!(shell_quote("--workers"), "--workers");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("a'b"), "'a'\\''b'");
    }
}
