//! Asynchronous candidate certification coordinator.
//!
//! Evaluates candidate refutations emitted by portfolio search workers in real time
//! against the strict proof kernel. Decouples candidate discovery from search termination:
//! an uncertified candidate (e.g. timeout, rejection, or inconclusive verification)
//! is discarded while sibling search workers continue exploring without interruption.

use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::time::{Duration, Instant};

use mrs_proof_kernel::KernelVerdict;
use mrs_search::SearchResult;
use mrs_search::strategy::{CandidateReceiver, CandidateRefutation};

const MAX_QUEUED_CANDIDATES: usize = 8;
const MAX_QUEUED_PROOF_BYTES: usize = 64 * 1024 * 1024;

/// Configuration for the asynchronous certification coordinator.
#[derive(Debug, Clone)]
pub struct AsyncCoordinatorConfig {
    pub time_limit: Duration,
    pub self_check_reserve: Duration,
    pub problem_path: String,
    pub input_text: String,
    pub include_root: Option<PathBuf>,
    pub has_includes: bool,
    pub include_source_snapshots: Arc<Vec<mrs_proover::load::IncludeSourceSnapshot>>,
    pub cert_oversubscribed: bool,
    pub search_workers: usize,
    pub cert_workers: usize,
    pub start_time: Instant,
}

/// Telemetry metrics collected during candidate certification.
#[derive(Debug, Clone, Default)]
pub struct CertificationTelemetry {
    pub candidate_count: usize,
    pub candidate_rejection_count: usize,
    pub candidate_reasons: Vec<String>,
    pub total_elaboration_time: Duration,
    pub total_strict_kernel_time: Duration,
    pub proof_bytes: usize,
    pub proof_nodes: usize,
    pub time_remaining_at_discovery: Duration,
    pub certified_candidate_index: Option<usize>,
    pub cert_oversubscribed: bool,
    pub search_workers: usize,
    pub cert_workers: usize,
    pub coordinator_error: Option<String>,
}

enum CoordinatorMessage {
    Candidate(CandidateRefutation),
    Finish,
}

/// Thread-safe coordinator running asynchronous candidate proof verification.
pub struct AsyncCoordinator {
    config: AsyncCoordinatorConfig,
    tx: mpsc::SyncSender<CoordinatorMessage>,
    queued_proof_bytes: AtomicUsize,
    stop_flag: RwLock<Option<Arc<AtomicBool>>>,
    certified_winner: Mutex<Option<SearchResult>>,
    telemetry: Mutex<CertificationTelemetry>,
    join_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    coordinator_error: Mutex<Option<String>>,
}

impl AsyncCoordinator {
    /// Spawns the coordinator background thread and returns an `Arc<AsyncCoordinator>`.
    pub fn new(config: AsyncCoordinatorConfig) -> Arc<Self> {
        let (tx, rx) = mpsc::sync_channel(MAX_QUEUED_CANDIDATES);
        let coordinator = Arc::new(Self {
            config: config.clone(),
            tx,
            queued_proof_bytes: AtomicUsize::new(0),
            stop_flag: RwLock::new(None),
            certified_winner: Mutex::new(None),
            telemetry: Mutex::new(CertificationTelemetry {
                cert_oversubscribed: config.cert_oversubscribed,
                search_workers: config.search_workers,
                cert_workers: config.cert_workers,
                ..Default::default()
            }),
            join_handle: Mutex::new(None),
            coordinator_error: Mutex::new(None),
        });

        let coordinator_worker = Arc::clone(&coordinator);
        // The coordinator runs the strict proof kernel, which replays a whole
        // derivation and recurses to the depth of every term in it, so it needs
        // the recursion stack rather than the 2 MiB a spawned thread defaults
        // to. An overflow here would abort the process with no output.
        match std::thread::Builder::new()
            .name("mrs-cert-coordinator".to_string())
            .stack_size(mrs_core::RECURSION_STACK_BYTES)
            .spawn(move || {
                coordinator_worker.worker_loop(rx);
            }) {
            Ok(handle) => *coordinator.join_handle.lock().unwrap() = Some(handle),
            Err(error) => {
                // Not fatal: the search runs independently, and this thread
                // only turns refutation candidates into certified results. The
                // run loses certification, not its answer.
                eprintln!(
                    "Warning: could not spawn the certification coordinator ({error}); \
                     continuing without self-check certification."
                );
                *coordinator.coordinator_error.lock().unwrap() =
                    Some(format!("could not spawn: {error}"));
            }
        }

        coordinator
    }

    /// Stops the coordinator thread, waits for it to finish, and returns the telemetry.
    pub fn finish(&self) -> CertificationTelemetry {
        let _ = self.tx.send(CoordinatorMessage::Finish);
        if let Some(handle) = self.join_handle.lock().unwrap().take()
            && handle.join().is_err()
        {
            *self.coordinator_error.lock().unwrap() =
                Some("coordinator thread panicked before certification completed".into());
        }
        let mut telemetry = self.telemetry.lock().unwrap().clone();
        telemetry.coordinator_error = self.coordinator_error.lock().unwrap().clone();
        telemetry
    }

    /// Returns the certified winner result, if one was certified.
    pub fn certified_result(&self) -> Option<SearchResult> {
        self.certified_winner.lock().unwrap().clone()
    }

    fn worker_loop(&self, rx: mpsc::Receiver<CoordinatorMessage>) {
        let mut candidate_idx = 0;
        while let Ok(msg) = rx.recv() {
            match msg {
                CoordinatorMessage::Finish => break,
                CoordinatorMessage::Candidate(candidate) => {
                    self.queued_proof_bytes
                        .fetch_sub(candidate.tstp_proof.len(), Ordering::Relaxed);
                    candidate_idx += 1;
                    {
                        let mut tele = self.telemetry.lock().unwrap();
                        tele.candidate_count += 1;
                    }

                    // If an earlier candidate already certified, ignore subsequent ones.
                    if self.certified_winner.lock().unwrap().is_some() {
                        continue;
                    }

                    let remaining = self
                        .config
                        .time_limit
                        .saturating_sub(self.config.start_time.elapsed());

                    if remaining < self.config.self_check_reserve {
                        let reason = format!(
                            "candidate {candidate_idx} (strategy {}) rejected: insufficient time remains ({:.2}s < {:.2}s reserve)",
                            candidate.strategy_id,
                            remaining.as_secs_f64(),
                            self.config.self_check_reserve.as_secs_f64()
                        );
                        let mut tele = self.telemetry.lock().unwrap();
                        tele.candidate_rejection_count += 1;
                        tele.candidate_reasons.push(reason);
                        continue;
                    }

                    // Elaboration: format proof with source tag
                    let elab_start = Instant::now();
                    let proof_source = if self.config.problem_path == "-" {
                        "input"
                    } else {
                        &self.config.problem_path
                    };
                    let temp_proof_text =
                        format!("% Proof : {proof_source}\n{}", candidate.tstp_proof);
                    let elab_time = elab_start.elapsed();

                    // Verification: strict kernel execution
                    let kernel_start = Instant::now();
                    let (mut verdict, mut error_msg) =
                        verify_candidate_proof(&self.config, &temp_proof_text);
                    let kernel_time = kernel_start.elapsed();

                    // A certificate that finishes after the process budget is
                    // not a valid certified result for this run. The kernel
                    // is synchronous, so enforce the deadline immediately
                    // after it returns rather than emitting a late theorem.
                    if matches!(verdict, KernelVerdict::Certified)
                        && self.config.start_time.elapsed() >= self.config.time_limit
                    {
                        let msg = "strict self-check exceeded the time limit".to_string();
                        verdict = KernelVerdict::Inconclusive(msg.clone());
                        error_msg = Some(msg);
                    }

                    let mut tele = self.telemetry.lock().unwrap();
                    tele.total_elaboration_time += elab_time;
                    tele.total_strict_kernel_time += kernel_time;

                    if matches!(verdict, KernelVerdict::Certified) {
                        tele.certified_candidate_index = Some(candidate_idx);
                        tele.proof_bytes = candidate.tstp_proof.len();
                        tele.proof_nodes = count_proof_nodes(&candidate.tstp_proof);
                        tele.time_remaining_at_discovery = candidate.time_remaining;

                        *self.certified_winner.lock().unwrap() = Some(SearchResult::Refutation(
                            candidate.clause_id,
                            candidate.tstp_proof,
                        ));
                        drop(tele);

                        // Candidate certified! Signal search workers to stop immediately.
                        if let Some(stop) = self.stop_flag.read().unwrap().as_ref() {
                            stop.store(true, Ordering::Relaxed);
                        }
                        break;
                    } else {
                        let reason = error_msg.unwrap_or_else(|| {
                            format!(
                                "candidate {candidate_idx} (strategy {}) returned {verdict}",
                                candidate.strategy_id
                            )
                        });
                        tele.candidate_rejection_count += 1;
                        tele.candidate_reasons.push(reason);
                    }
                }
            }
        }
    }
}

impl CandidateReceiver for AsyncCoordinator {
    fn submit_candidate(&self, candidate: CandidateRefutation) -> bool {
        if self.coordinator_error.lock().unwrap().is_some() {
            return false;
        }
        let bytes = candidate.tstp_proof.len();
        let reserved = self
            .queued_proof_bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |queued| {
                queued
                    .checked_add(bytes)
                    .filter(|total| *total <= MAX_QUEUED_PROOF_BYTES)
            })
            .is_ok();
        let rejected = if reserved {
            if self
                .tx
                .try_send(CoordinatorMessage::Candidate(candidate))
                .is_err()
            {
                self.queued_proof_bytes.fetch_sub(bytes, Ordering::Relaxed);
                true
            } else {
                false
            }
        } else {
            true
        };
        if rejected {
            let mut telemetry = self.telemetry.lock().unwrap();
            telemetry.candidate_count += 1;
            telemetry.candidate_rejection_count += 1;
            // Keep overload diagnostics bounded as well as proof payloads.
            if !telemetry
                .candidate_reasons
                .iter()
                .any(|r| r == "candidate queue capacity exceeded")
            {
                telemetry
                    .candidate_reasons
                    .push("candidate queue capacity exceeded".into());
            }
        }
        // Return true if certified already, signaling the caller to stop immediately.
        self.stop_flag
            .read()
            .unwrap()
            .as_ref()
            .map(|s| s.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    fn register_stop_flag(&self, stop_flag: Arc<AtomicBool>) {
        *self.stop_flag.write().unwrap() = Some(stop_flag);
    }

    fn certified_result(&self) -> Option<SearchResult> {
        self.certified_winner.lock().unwrap().clone()
    }
}

fn verify_candidate_proof(
    config: &AsyncCoordinatorConfig,
    temp_proof_text: &str,
) -> (KernelVerdict, Option<String>) {
    let verdict =
        isolated_verification(config, temp_proof_text).unwrap_or_else(KernelVerdict::Inconclusive);
    let reason = (!matches!(verdict, KernelVerdict::Certified))
        .then(|| format!("strict self-check returned {verdict}"));
    (verdict, reason)
}

#[derive(serde::Serialize, serde::Deserialize)]
struct VerificationRequest {
    problem_path: String,
    include_root: Option<PathBuf>,
    has_includes: bool,
    include_snapshots: Vec<IncludeSnapshotMetadata>,
    budget_ms: u64,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct IncludeSnapshotMetadata {
    including_path: PathBuf,
    requested_path: String,
    resolved_path: PathBuf,
    canonical_path: PathBuf,
    selection: Option<Vec<String>>,
}

fn write_include_snapshot_files(
    directory: &Path,
    snapshots: &[mrs_proover::load::IncludeSourceSnapshot],
    deadline: Instant,
) -> Result<Vec<IncludeSnapshotMetadata>, String> {
    if snapshots.is_empty() {
        return Ok(Vec::new());
    }
    let snapshot_dir = directory.join("include-snapshots");
    std::fs::create_dir(&snapshot_dir).map_err(|error| error.to_string())?;
    let mut metadata = Vec::with_capacity(snapshots.len());
    for (index, snapshot) in snapshots.iter().enumerate() {
        if Instant::now() >= deadline {
            return Err(
                "strict self-check deadline expired while staging include snapshots".into(),
            );
        }
        std::fs::write(snapshot_dir.join(format!("{index}.p")), &snapshot.source)
            .map_err(|error| error.to_string())?;
        metadata.push(IncludeSnapshotMetadata {
            including_path: snapshot.including_path.clone(),
            requested_path: snapshot.requested_path.clone(),
            resolved_path: snapshot.resolved_path.clone(),
            canonical_path: snapshot.canonical_path.clone(),
            selection: snapshot.selection.clone(),
        });
    }
    Ok(metadata)
}

fn read_include_snapshot_files(
    directory: &Path,
    metadata: &[IncludeSnapshotMetadata],
) -> Result<Vec<mrs_proover::load::IncludeSourceSnapshot>, String> {
    metadata
        .iter()
        .enumerate()
        .map(|(index, metadata)| {
            let source = std::fs::read_to_string(
                directory
                    .join("include-snapshots")
                    .join(format!("{index}.p")),
            )
            .map_err(|error| error.to_string())?;
            Ok(mrs_proover::load::IncludeSourceSnapshot {
                including_path: metadata.including_path.clone(),
                requested_path: metadata.requested_path.clone(),
                resolved_path: metadata.resolved_path.clone(),
                canonical_path: metadata.canonical_path.clone(),
                selection: metadata.selection.clone(),
                source,
            })
        })
        .collect()
}

#[derive(serde::Serialize, serde::Deserialize)]
enum VerificationResponse {
    Certified,
    Rejected(String),
    Inconclusive(String),
}

fn isolated_verification(
    config: &AsyncCoordinatorConfig,
    proof: &str,
) -> Result<KernelVerdict, String> {
    let deadline = config
        .start_time
        .checked_add(config.time_limit)
        .ok_or("certification deadline overflow")?;
    if Instant::now() >= deadline {
        return Err("strict self-check deadline expired before launch".into());
    }
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    std::fs::write(directory.path().join("problem.p"), &config.input_text)
        .map_err(|error| error.to_string())?;
    std::fs::write(directory.path().join("proof.p"), proof).map_err(|error| error.to_string())?;
    let include_snapshots =
        write_include_snapshot_files(directory.path(), &config.include_source_snapshots, deadline)?;
    let request = VerificationRequest {
        problem_path: config.problem_path.clone(),
        include_root: config.include_root.clone(),
        has_includes: config.has_includes,
        include_snapshots,
        budget_ms: deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u64::MAX as u128) as u64,
    };
    std::fs::write(
        directory.path().join("request.json"),
        serde_json::to_vec(&request).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    if Instant::now() >= deadline {
        return Err("strict self-check deadline expired during request preparation".into());
    }
    let output_path = directory.path().join("response.json");
    let output = std::fs::File::create(&output_path).map_err(|error| error.to_string())?;
    let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
        .arg("--internal-certify")
        .arg(directory.path())
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("spawn isolated checker: {error}"))?;
    let status = wait_for_checker(&mut child, deadline)?;
    if !status.success() || Instant::now() >= deadline {
        return Err(format!(
            "isolated checker failed or finished late: {status}"
        ));
    }
    if std::fs::metadata(&output_path)
        .map_err(|error| error.to_string())?
        .len()
        > 65536
    {
        return Err("isolated checker response exceeds byte limit".into());
    }
    let response: VerificationResponse =
        serde_json::from_slice(&std::fs::read(output_path).map_err(|error| error.to_string())?)
            .map_err(|error| format!("malformed isolated checker response: {error}"))?;
    Ok(match response {
        VerificationResponse::Certified => KernelVerdict::Certified,
        VerificationResponse::Rejected(reason) => KernelVerdict::Rejected(reason),
        VerificationResponse::Inconclusive(reason) => KernelVerdict::Inconclusive(reason),
    })
}

fn wait_for_checker(
    child: &mut process::Child,
    deadline: Instant,
) -> Result<process::ExitStatus, String> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(
                Duration::from_millis(2).min(deadline.saturating_duration_since(Instant::now())),
            ),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match result {
                    Err(error) => format!("wait for isolated checker: {error}"),
                    _ => "isolated strict self-check exceeded the time limit".into(),
                });
            }
        }
    }
}

/// Private same-binary worker entry. No verdict is accepted from an external
/// configured executable. The parent owns the private request directory and
/// kills/reaps this process at the original run deadline.
pub fn run_internal_verification() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--internal-certify")) {
        return false;
    }
    let outcome = (|| -> Result<KernelVerdict, String> {
        let directory = PathBuf::from(args.next().ok_or("missing checker request directory")?);
        if args.next().is_some() {
            return Err("unexpected checker arguments".into());
        }
        let request: VerificationRequest = serde_json::from_slice(
            &std::fs::read(directory.join("request.json")).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        let include_source_snapshots =
            read_include_snapshot_files(&directory, &request.include_snapshots)?;
        let config = AsyncCoordinatorConfig {
            time_limit: Duration::from_millis(request.budget_ms),
            self_check_reserve: Duration::ZERO,
            problem_path: request.problem_path,
            include_root: request.include_root,
            has_includes: request.has_includes,
            include_source_snapshots: Arc::new(Vec::new()),
            input_text: std::fs::read_to_string(directory.join("problem.p"))
                .map_err(|error| error.to_string())?,
            cert_oversubscribed: false,
            search_workers: 0,
            cert_workers: 1,
            start_time: Instant::now(),
        };
        let proof = std::fs::read_to_string(directory.join("proof.p"))
            .map_err(|error| error.to_string())?;
        Ok(verify_candidate_in_process(&config, &proof, include_source_snapshots).0)
    })()
    .unwrap_or_else(KernelVerdict::Inconclusive);
    let response = match outcome {
        KernelVerdict::Certified => VerificationResponse::Certified,
        KernelVerdict::Rejected(reason) => VerificationResponse::Rejected(reason),
        KernelVerdict::Inconclusive(reason) => VerificationResponse::Inconclusive(reason),
    };
    if serde_json::to_writer(std::io::stdout().lock(), &response).is_err() {
        process::exit(1);
    }
    true
}

fn verify_candidate_in_process(
    config: &AsyncCoordinatorConfig,
    temp_proof_text: &str,
    include_source_snapshots: Vec<mrs_proover::load::IncludeSourceSnapshot>,
) -> (KernelVerdict, Option<String>) {
    let limits = mrs_proof_kernel::VerificationLimits {
        deadline: config.start_time.checked_add(config.time_limit),
        ..mrs_proof_kernel::VerificationLimits::default()
    };

    if config.problem_path == "-" {
        let Some(root) = config.include_root.as_deref() else {
            let msg = "strict self-check for stdin requires --include-root DIR".to_string();
            return (KernelVerdict::Inconclusive(msg.clone()), Some(msg));
        };
        let verdict = if config.has_includes {
            if include_source_snapshots.is_empty() {
                let msg = "strict self-check is missing the prepared stdin include-source snapshot"
                    .to_string();
                return (KernelVerdict::Inconclusive(msg.clone()), Some(msg));
            }
            mrs_proover::strict::verify_text_with_include_snapshots(
                config.input_text.clone(),
                temp_proof_text.to_string(),
                &root.join("stdin.p"),
                include_source_snapshots,
                limits,
            )
        } else {
            mrs_proover::strict::verify_text_with_include_root(
                config.input_text.clone(),
                temp_proof_text.to_string(),
                root,
                limits,
            )
        };
        let reason = if matches!(verdict, KernelVerdict::Certified) {
            None
        } else {
            Some(format!("strict self-check returned {verdict}"))
        };
        (verdict, reason)
    } else if !config.has_includes {
        let verdict = mrs_proover::strict::verify_text(
            &config.input_text,
            temp_proof_text,
            Some(&config.problem_path),
            limits,
        );
        let reason = if matches!(verdict, KernelVerdict::Certified) {
            None
        } else {
            Some(format!("strict self-check returned {verdict}"))
        };
        (verdict, reason)
    } else {
        if include_source_snapshots.is_empty() {
            let msg =
                "strict self-check is missing the prepared include-source snapshot".to_string();
            return (KernelVerdict::Inconclusive(msg.clone()), Some(msg));
        }
        let verdict = mrs_proover::strict::verify_text_with_include_snapshots(
            config.input_text.clone(),
            temp_proof_text.to_owned(),
            Path::new(&config.problem_path),
            include_source_snapshots,
            limits,
        );
        let reason = if matches!(verdict, KernelVerdict::Certified) {
            None
        } else {
            Some(format!("strict self-check returned {verdict}"))
        };
        (verdict, reason)
    }
}

fn count_proof_nodes(tstp_proof: &str) -> usize {
    tstp_proof
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("cnf(")
                || trimmed.starts_with("fof(")
                || trimmed.starts_with("tff(")
                || trimmed.starts_with("thf(")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolated_include_snapshot_staging_round_trips_bytes_and_selection_identity() {
        let directory = tempfile::tempdir().unwrap();
        let snapshot = mrs_proover::load::IncludeSourceSnapshot {
            including_path: PathBuf::from("/problem/main.p"),
            requested_path: "Axioms/child.ax".into(),
            resolved_path: PathBuf::from("/tptp/Axioms/child.ax"),
            canonical_path: PathBuf::from("/tptp/Axioms/child.ax"),
            selection: Some(vec!["chosen".into()]),
            source: "cnf(chosen,axiom,p).\ncnf(other,axiom,q).\n".into(),
        };

        let metadata = write_include_snapshot_files(
            directory.path(),
            std::slice::from_ref(&snapshot),
            Instant::now() + Duration::from_secs(5),
        )
        .unwrap();
        let restored = read_include_snapshot_files(directory.path(), &metadata).unwrap();

        assert_eq!(restored, vec![snapshot]);
    }

    #[test]
    fn included_file_self_check_uses_the_original_main_and_include_snapshots() {
        let directory = tempfile::tempdir().unwrap();
        let problem_path = directory.path().join("problem.p");
        // Simulate the on-disk main file changing after search preparation.
        std::fs::write(&problem_path, "cnf(stale,axiom,q(a)).\n").unwrap();
        let included_path = directory.path().join("axioms.p");
        let included_source = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).\n";
        std::fs::write(&included_path, included_source).unwrap();

        let source = problem_path.to_string_lossy().into_owned();
        let input_text = "include('axioms.p').\n".to_owned();
        let proof = format!(
            "% Proof : {source}\n\
             fof(a, axiom, p(a), file('{source}', a)).\
             fof(b, axiom, ~p(a), file('{source}', b)).\
             fof(bot, plain, $false, inference(resolution, [status(thm)], [a,b]))."
        );
        let config = AsyncCoordinatorConfig {
            time_limit: Duration::from_secs(10),
            self_check_reserve: Duration::ZERO,
            problem_path: source,
            input_text,
            include_root: None,
            has_includes: true,
            include_source_snapshots: Arc::new(vec![mrs_proover::load::IncludeSourceSnapshot {
                including_path: problem_path.clone(),
                requested_path: "axioms.p".into(),
                resolved_path: included_path.clone(),
                canonical_path: std::fs::canonicalize(&included_path).unwrap(),
                selection: None,
                source: included_source.into(),
            }]),
            cert_oversubscribed: false,
            search_workers: 0,
            cert_workers: 1,
            start_time: Instant::now(),
        };

        // The checker must consume the include bytes captured with the main
        // source, not a later filesystem version.
        std::fs::write(&included_path, "cnf(changed_include,axiom,q(a)).\n").unwrap();

        let (verdict, reason) = verify_candidate_in_process(
            &config,
            &proof,
            config.include_source_snapshots.as_ref().clone(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{reason:?}");
    }

    #[test]
    fn stdin_include_self_check_uses_the_prepared_source_snapshot() {
        let directory = tempfile::tempdir().unwrap();
        let virtual_problem_path = directory.path().join("stdin.p");
        let included_path = directory.path().join("axioms.p");
        let included_source = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).\n";
        std::fs::write(&included_path, included_source).unwrap();
        let proof = "% Proof : input\n\
             fof(a, axiom, p(a), file('input', a)).\
             fof(b, axiom, ~p(a), file('input', b)).\
             fof(bot, plain, $false, inference(resolution, [status(thm)], [a,b])).";
        let config = AsyncCoordinatorConfig {
            time_limit: Duration::from_secs(10),
            self_check_reserve: Duration::ZERO,
            problem_path: "-".into(),
            input_text: "include('axioms.p').\n".into(),
            include_root: Some(directory.path().to_path_buf()),
            has_includes: true,
            include_source_snapshots: Arc::new(vec![mrs_proover::load::IncludeSourceSnapshot {
                including_path: virtual_problem_path,
                requested_path: "axioms.p".into(),
                resolved_path: included_path.clone(),
                canonical_path: std::fs::canonicalize(&included_path).unwrap(),
                selection: None,
                source: included_source.into(),
            }]),
            cert_oversubscribed: false,
            search_workers: 0,
            cert_workers: 1,
            start_time: Instant::now(),
        };

        std::fs::write(&included_path, "cnf(changed_include,axiom,q(a)).\n").unwrap();
        let (verdict, reason) = verify_candidate_in_process(
            &config,
            proof,
            config.include_source_snapshots.as_ref().clone(),
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{reason:?}");
    }

    #[cfg(unix)]
    #[test]
    fn stalled_checker_is_killed_and_reaped_at_deadline() {
        let mut child = Command::new("sh")
            .args(["-c", "while :; do :; done"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        assert!(wait_for_checker(&mut child, start + Duration::from_millis(20)).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn candidate_backpressure_is_nonblocking_and_releases_failed_reservations() {
        // A receiver held without a consumer makes count/byte pressure exact,
        // independent of verifier timing.
        let (tx, _rx) = mpsc::sync_channel(1);
        let coordinator = AsyncCoordinator {
            config: AsyncCoordinatorConfig {
                time_limit: Duration::from_secs(10),
                self_check_reserve: Duration::ZERO,
                problem_path: "input".into(),
                input_text: String::new(),
                include_root: None,
                has_includes: false,
                include_source_snapshots: Arc::new(Vec::new()),
                cert_oversubscribed: false,
                search_workers: 1,
                cert_workers: 1,
                start_time: Instant::now(),
            },
            tx,
            queued_proof_bytes: AtomicUsize::new(0),
            stop_flag: RwLock::new(None),
            certified_winner: Mutex::new(None),
            telemetry: Mutex::new(CertificationTelemetry::default()),
            join_handle: Mutex::new(None),
            coordinator_error: Mutex::new(None),
        };
        let candidate = || CandidateRefutation {
            strategy_idx: 0,
            strategy_id: 1,
            clause_id: mrs_core::clause::ClauseId(1),
            tstp_proof: "proof".into(),
            elapsed_ms: 0,
            time_remaining: Duration::from_secs(10),
        };
        assert!(!coordinator.submit_candidate(candidate()));
        assert!(!coordinator.submit_candidate(candidate()));
        assert_eq!(coordinator.queued_proof_bytes.load(Ordering::Relaxed), 5);
        coordinator
            .queued_proof_bytes
            .store(MAX_QUEUED_PROOF_BYTES, Ordering::Relaxed);
        assert!(!coordinator.submit_candidate(candidate()));
        assert_eq!(
            coordinator.queued_proof_bytes.load(Ordering::Relaxed),
            MAX_QUEUED_PROOF_BYTES
        );
        let telemetry = coordinator.telemetry.lock().unwrap();
        assert_eq!(telemetry.candidate_rejection_count, 2);
        assert_eq!(telemetry.candidate_reasons.len(), 1);
    }
}
