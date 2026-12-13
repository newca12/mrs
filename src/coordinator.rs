//! Asynchronous candidate certification coordinator.
//!
//! Evaluates candidate refutations emitted by portfolio search workers in real time
//! against the strict proof kernel. Decouples candidate discovery from search termination:
//! an uncertified candidate (e.g. timeout, rejection, or inconclusive verification)
//! is discarded while sibling search workers continue exploring without interruption.
//!
//! Certification races up to [`MAX_CONCURRENT_CERTIFIERS`] candidates at a time and,
//! when a slot frees, starts the smallest queued proof first. A single pathological
//! candidate (an `ALG049+1`-shaped proof whose kernel replay takes minutes for a
//! seconds-long search) therefore cannot FIFO-block a cheap candidate from a sibling
//! worker until the deadline — the failure mode measured in
//! `docs/reports/benchmarks/pathological-verification-casc-2026-12-13.md`. The first
//! certified candidate wins; losing checkers are cancelled and reaped.

use std::collections::BinaryHeap;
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
/// How many isolated checkers may run concurrently. Two: more would oversubscribe
/// an 8-core competition run (8 search workers + checkers), while one reintroduces
/// head-of-line blocking behind a pathological candidate. In the common
/// single-candidate case the second slot is simply unused.
pub const MAX_CONCURRENT_CERTIFIERS: usize = 2;

fn certifier_worker_limit(configured: usize) -> usize {
    configured.clamp(1, MAX_CONCURRENT_CERTIFIERS)
}

/// Time a candidate needs in hand before verification is worth starting, as a
/// function of proof size. The old fixed 2 s reserve rejected candidates that
/// would certainly have certified in time (e.g. a 48 ms replay discovered with
/// 1.5 s left), while a 30 MiB proof needs longer than 2 s just to stage.
/// Attempting a candidate that turns out too slow costs only idle checker time:
/// the isolated child is killed at the deadline either way, so the floor is kept
/// small and scales with proof bytes, capped by the configured reserve.
fn admission_reserve(cap: Duration, proof_bytes: usize) -> Duration {
    let scaled = Duration::from_millis(100)
        + Duration::from_secs_f64(proof_bytes as f64 / (32.0 * 1024.0 * 1024.0));
    scaled.min(cap)
}

/// Waiting candidates, smallest proof first (ties broken by arrival order).
/// Proof size is only a weak proxy for kernel replay cost — some small proofs
/// replay pathologically — but it is free, and racing (see module docs) is what
/// bounds the damage when the proxy is wrong.
#[derive(Default)]
struct WaitingCandidates {
    heap: BinaryHeap<std::cmp::Reverse<(usize, u64)>>,
    entries: std::collections::HashMap<u64, CandidateRefutation>,
}

impl WaitingCandidates {
    fn push(&mut self, seq: u64, candidate: CandidateRefutation) {
        let bytes = candidate.tstp_proof.len();
        self.heap.push(std::cmp::Reverse((bytes, seq)));
        self.entries.insert(seq, candidate);
    }

    fn pop_smallest(&mut self) -> Option<(u64, CandidateRefutation)> {
        let std::cmp::Reverse((_, seq)) = self.heap.pop()?;
        self.entries.remove(&seq).map(|candidate| (seq, candidate))
    }

    fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }
}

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
    CheckerDone(CheckerOutcome),
    Finish,
}

struct CheckerOutcome {
    candidate_idx: u64,
    candidate: CandidateRefutation,
    verdict: KernelVerdict,
    error: Option<String>,
    elaboration_time: Duration,
    kernel_time: Duration,
}

/// Thread-safe coordinator running asynchronous candidate proof verification.
pub struct AsyncCoordinator {
    config: Arc<AsyncCoordinatorConfig>,
    tx: mpsc::Sender<CoordinatorMessage>,
    /// Set when a winner is certified (or the coordinator exits) so in-flight
    /// isolated checkers are killed instead of running to the deadline.
    cancel_inflight: Arc<AtomicBool>,
    queued_candidates: AtomicUsize,
    queued_proof_bytes: AtomicUsize,
    stop_flag: RwLock<Option<Arc<AtomicBool>>>,
    certified_winner: Mutex<Option<SearchResult>>,
    telemetry: Mutex<CertificationTelemetry>,
    join_handle: Mutex<Option<std::thread::JoinHandle<()>>>,
    coordinator_error: Mutex<Option<String>>,
}

impl AsyncCoordinator {
    /// Spawns the coordinator background thread and returns an `Arc<AsyncCoordinator>`.
    pub fn new(mut config: AsyncCoordinatorConfig) -> Arc<Self> {
        // The public config is used by tests and future callers as well as the
        // CLI; keep telemetry and the dispatcher bound to the same effective
        // worker count rather than allowing a mismatched value to overstate it.
        config.cert_workers = certifier_worker_limit(config.cert_workers);
        let config = Arc::new(config);
        // Unbounded channel: admission (candidate count / proof bytes) is
        // enforced by atomic accounting in `submit_candidate`, and checker
        // results must never block a checker thread. The bounded FIFO channel
        // this replaces is what made one slow candidate delay every later one.
        let (tx, rx) = mpsc::channel();
        let coordinator = Arc::new(Self {
            config: Arc::clone(&config),
            tx,
            cancel_inflight: Arc::new(AtomicBool::new(false)),
            queued_candidates: AtomicUsize::new(0),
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
        // One dispatcher thread owns the waiting queue and telemetry; checker
        // threads only run an isolated verification and report back. Sharing
        // the config through an `Arc` avoids cloning the (potentially large)
        // problem text per candidate.
        let checker_config = Arc::clone(&self.config);
        let mut waiting = WaitingCandidates::default();
        let mut next_seq: u64 = 0;
        let mut in_flight: usize = 0;
        let certifier_limit = self.config.cert_workers;
        let mut checker_handles: Vec<std::thread::JoinHandle<()>> = Vec::new();
        let mut finishing = false;

        'events: while let Ok(msg) = rx.recv() {
            match msg {
                CoordinatorMessage::Finish => {
                    finishing = true;
                }
                CoordinatorMessage::Candidate(candidate) => {
                    next_seq += 1;
                    let seq = next_seq;
                    {
                        let mut tele = self.telemetry.lock().unwrap();
                        tele.candidate_count += 1;
                    }
                    // If an earlier candidate already certified, ignore subsequent ones.
                    if self.certified_winner.lock().unwrap().is_some() {
                        self.queued_candidates.fetch_sub(1, Ordering::Relaxed);
                        self.queued_proof_bytes
                            .fetch_sub(candidate.tstp_proof.len(), Ordering::Relaxed);
                        continue;
                    }
                    waiting.push(seq, candidate);
                }
                CoordinatorMessage::CheckerDone(mut outcome) => {
                    in_flight = in_flight.saturating_sub(1);
                    // A certificate that finishes after the process budget is
                    // not a valid certified result for this run. The isolated
                    // checker is killed at the deadline, so this is a guard
                    // for scheduling jitter between its return and here.
                    if matches!(outcome.verdict, KernelVerdict::Certified)
                        && self.config.start_time.elapsed() >= self.config.time_limit
                    {
                        let msg = "strict self-check exceeded the time limit".to_string();
                        outcome.verdict = KernelVerdict::Inconclusive(msg.clone());
                        outcome.error = Some(msg);
                    }

                    let candidate_idx = outcome.candidate_idx;
                    let mut tele = self.telemetry.lock().unwrap();
                    tele.total_elaboration_time += outcome.elaboration_time;
                    tele.total_strict_kernel_time += outcome.kernel_time;

                    if matches!(outcome.verdict, KernelVerdict::Certified) {
                        tele.certified_candidate_index = Some(candidate_idx as usize);
                        tele.proof_bytes = outcome.candidate.tstp_proof.len();
                        tele.proof_nodes = count_proof_nodes(&outcome.candidate.tstp_proof);
                        tele.time_remaining_at_discovery = outcome.candidate.time_remaining;

                        *self.certified_winner.lock().unwrap() = Some(SearchResult::Refutation(
                            outcome.candidate.clause_id,
                            outcome.candidate.tstp_proof.clone(),
                        ));
                        drop(tele);

                        // First certified candidate wins the race. Cancel the
                        // losing checkers, reap them (so no isolated child is
                        // orphaned), and signal search workers to stop.
                        self.cancel_inflight.store(true, Ordering::Relaxed);
                        if let Some(stop) = self.stop_flag.read().unwrap().as_ref() {
                            stop.store(true, Ordering::Relaxed);
                        }
                        for handle in checker_handles.drain(..) {
                            let _ = handle.join();
                        }
                        break 'events;
                    } else {
                        let reason = outcome.error.unwrap_or_else(|| {
                            format!(
                                "candidate {candidate_idx} (strategy {}) returned {}",
                                outcome.candidate.strategy_id, outcome.verdict
                            )
                        });
                        tele.candidate_rejection_count += 1;
                        tele.candidate_reasons.push(reason);
                    }
                }
            }

            // Start queued candidates while checker slots are free. On
            // `Finish` this drains the queue (each start is admission-checked
            // against the deadline), preserving the old behaviour of letting
            // an in-flight or queued certification complete in-budget after
            // the search workers have ended.
            while in_flight < certifier_limit
                && let Some((seq, candidate)) = waiting.pop_smallest()
            {
                self.queued_candidates.fetch_sub(1, Ordering::Relaxed);
                self.queued_proof_bytes
                    .fetch_sub(candidate.tstp_proof.len(), Ordering::Relaxed);

                let remaining = self
                    .config
                    .time_limit
                    .saturating_sub(self.config.start_time.elapsed());
                let reserve =
                    admission_reserve(self.config.self_check_reserve, candidate.tstp_proof.len());
                if remaining < reserve {
                    let reason = format!(
                        "candidate {seq} (strategy {}) rejected: insufficient time remains ({:.2}s < {:.2}s reserve)",
                        candidate.strategy_id,
                        remaining.as_secs_f64(),
                        reserve.as_secs_f64()
                    );
                    let mut tele = self.telemetry.lock().unwrap();
                    tele.candidate_rejection_count += 1;
                    tele.candidate_reasons.push(reason);
                    continue;
                }

                let strategy_id = candidate.strategy_id;
                let config = Arc::clone(&checker_config);
                let tx = self.tx.clone();
                let cancel = Arc::clone(&self.cancel_inflight);
                // The coordinator thread runs the strict proof kernel, which
                // replays a whole derivation and recurses to the depth of
                // every term in it, so checker threads need the large stack;
                // the default 2 MiB spawn stack would abort the process.
                let spawned = std::thread::Builder::new()
                    .name("mrs-cert-checker".to_string())
                    .stack_size(mrs_core::RECURSION_STACK_BYTES)
                    .spawn(move || {
                        let mut elaboration_time = Duration::ZERO;
                        let mut kernel_time = Duration::ZERO;
                        let verification =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                let elab_start = Instant::now();
                                let proof_source = if config.problem_path == "-" {
                                    "input"
                                } else {
                                    &config.problem_path
                                };
                                let temp_proof_text =
                                    format!("% Proof : {proof_source}\n{}", candidate.tstp_proof);
                                elaboration_time = elab_start.elapsed();
                                let kernel_start = Instant::now();
                                let result =
                                    verify_candidate_proof(&config, &temp_proof_text, &cancel);
                                kernel_time = kernel_start.elapsed();
                                result
                            }));
                        let (verdict, error) = match verification {
                            Ok(result) => result,
                            Err(panic) => {
                                let detail = panic
                                    .downcast_ref::<&str>()
                                    .map(|message| (*message).to_owned())
                                    .or_else(|| panic.downcast_ref::<String>().cloned())
                                    .unwrap_or_else(|| "unknown panic".into());
                                let reason = format!(
                                    "isolated strict self-check checker thread panicked: {detail}"
                                );
                                (KernelVerdict::Inconclusive(reason.clone()), Some(reason))
                            }
                        };
                        let _ = tx.send(CoordinatorMessage::CheckerDone(CheckerOutcome {
                            candidate_idx: seq,
                            candidate,
                            verdict,
                            error,
                            elaboration_time,
                            kernel_time,
                        }));
                    });
                match spawned {
                    Ok(handle) => {
                        checker_handles.push(handle);
                        in_flight += 1;
                    }
                    Err(error) => {
                        let mut tele = self.telemetry.lock().unwrap();
                        tele.candidate_rejection_count += 1;
                        tele.candidate_reasons.push(format!(
                            "candidate {seq} (strategy {strategy_id}) rejected: could not spawn checker ({error})"
                        ));
                    }
                }
            }

            if finishing && waiting.is_empty() && in_flight == 0 {
                break;
            }
        }

        // Reap any checker threads still registered (channel closed or a
        // winner broke the loop after joining above, leaving this empty).
        self.cancel_inflight.store(true, Ordering::Relaxed);
        for handle in checker_handles {
            let _ = handle.join();
        }
    }
}

impl CandidateReceiver for AsyncCoordinator {
    fn submit_candidate(&self, candidate: CandidateRefutation) -> bool {
        if self.coordinator_error.lock().unwrap().is_some() {
            return false;
        }
        let bytes = candidate.tstp_proof.len();
        // Admission is count- and byte-bounded waiting work. The reservations
        // are released by the dispatcher when a candidate starts verification
        // (or is discarded), mirroring the old dequeue accounting.
        let reserved_bytes = self
            .queued_proof_bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |queued| {
                queued
                    .checked_add(bytes)
                    .filter(|total| *total <= MAX_QUEUED_PROOF_BYTES)
            })
            .is_ok();
        let reserved_count = reserved_bytes
            && self
                .queued_candidates
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |queued| {
                    queued
                        .checked_add(1)
                        .filter(|total| *total <= MAX_QUEUED_CANDIDATES)
                })
                .is_ok();
        if reserved_bytes && !reserved_count {
            self.queued_proof_bytes.fetch_sub(bytes, Ordering::Relaxed);
        }
        let rejected = if reserved_count {
            if self
                .tx
                .send(CoordinatorMessage::Candidate(candidate))
                .is_err()
            {
                self.queued_candidates.fetch_sub(1, Ordering::Relaxed);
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
        // Return true if certified already, including the pre-pass window
        // before the scheduler has registered its stop flag.
        self.certified_winner.lock().unwrap().is_some()
            || self
                .stop_flag
                .read()
                .unwrap()
                .as_ref()
                .map(|s| s.load(Ordering::Relaxed))
                .unwrap_or(false)
    }

    fn register_stop_flag(&self, stop_flag: Arc<AtomicBool>) {
        let mut registered = self.stop_flag.write().unwrap();
        if self.certified_winner.lock().unwrap().is_some() {
            stop_flag.store(true, Ordering::Relaxed);
        }
        *registered = Some(stop_flag);
    }

    fn certified_result(&self) -> Option<SearchResult> {
        self.certified_winner.lock().unwrap().clone()
    }
}

fn verify_candidate_proof(
    config: &AsyncCoordinatorConfig,
    temp_proof_text: &str,
    cancel: &AtomicBool,
) -> (KernelVerdict, Option<String>) {
    let verdict = isolated_verification(config, temp_proof_text, cancel)
        .unwrap_or_else(KernelVerdict::Inconclusive);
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
    cancel: &AtomicBool,
) -> Result<Vec<IncludeSnapshotMetadata>, String> {
    if snapshots.is_empty() {
        return Ok(Vec::new());
    }
    let snapshot_dir = directory.join("include-snapshots");
    std::fs::create_dir(&snapshot_dir).map_err(|error| error.to_string())?;
    let mut metadata = Vec::with_capacity(snapshots.len());
    for (index, snapshot) in snapshots.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(
                "isolated strict self-check cancelled while staging include snapshots".into(),
            );
        }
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
    cancel: &AtomicBool,
) -> Result<KernelVerdict, String> {
    let deadline = config
        .start_time
        .checked_add(config.time_limit)
        .ok_or("certification deadline overflow")?;
    if cancel.load(Ordering::Relaxed) {
        return Err("isolated strict self-check cancelled".into());
    }
    if Instant::now() >= deadline {
        return Err("strict self-check deadline expired before launch".into());
    }
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    std::fs::write(directory.path().join("problem.p"), &config.input_text)
        .map_err(|error| error.to_string())?;
    std::fs::write(directory.path().join("proof.p"), proof).map_err(|error| error.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("isolated strict self-check cancelled during request staging".into());
    }
    let include_snapshots = write_include_snapshot_files(
        directory.path(),
        &config.include_source_snapshots,
        deadline,
        cancel,
    )?;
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
    if cancel.load(Ordering::Relaxed) {
        return Err("isolated strict self-check cancelled during request staging".into());
    }
    if Instant::now() >= deadline {
        return Err("strict self-check deadline expired during request preparation".into());
    }
    let output_path = directory.path().join("response.json");
    let output = std::fs::File::create(&output_path).map_err(|error| error.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Err("isolated strict self-check cancelled before launch".into());
    }
    let mut child = Command::new(std::env::current_exe().map_err(|error| error.to_string())?)
        .arg("--internal-certify")
        .arg(directory.path())
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("spawn isolated checker: {error}"))?;
    let status = wait_for_checker(&mut child, deadline, cancel)?;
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
    cancel: &AtomicBool,
) -> Result<process::ExitStatus, String> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if cancel.load(Ordering::Relaxed) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("isolated strict self-check cancelled".into());
            }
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
            &AtomicBool::new(false),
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
        assert!(
            wait_for_checker(
                &mut child,
                start + Duration::from_millis(20),
                &AtomicBool::new(false),
            )
            .is_err()
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn cancelled_checker_is_killed_and_reaped_on_request() {
        // The losing side of a certification race must die promptly, not run
        // to the deadline holding a core.
        let mut child = Command::new("sh")
            .args(["-c", "while :; do :; done"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let cancel = AtomicBool::new(true);
        let start = Instant::now();
        let err = wait_for_checker(&mut child, start + Duration::from_secs(60), &cancel)
            .expect_err("cancelled checker must fail");
        assert!(err.contains("cancel"), "{err}");
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn configured_certifier_workers_are_bounded_and_nonzero() {
        assert_eq!(certifier_worker_limit(0), 1);
        assert_eq!(certifier_worker_limit(1), 1);
        assert_eq!(certifier_worker_limit(MAX_CONCURRENT_CERTIFIERS), 2);
        assert_eq!(
            certifier_worker_limit(usize::MAX),
            MAX_CONCURRENT_CERTIFIERS
        );
    }

    #[test]
    fn a_winner_is_preserved_when_the_search_stop_flag_is_registered_late() {
        let coordinator = AsyncCoordinator::new(AsyncCoordinatorConfig {
            time_limit: Duration::from_secs(10),
            self_check_reserve: Duration::ZERO,
            problem_path: "input".into(),
            input_text: String::new(),
            include_root: None,
            has_includes: false,
            include_source_snapshots: Arc::new(Vec::new()),
            cert_oversubscribed: true,
            search_workers: 1,
            cert_workers: 2,
            start_time: Instant::now(),
        });
        *coordinator.certified_winner.lock().unwrap() = Some(SearchResult::Refutation(
            mrs_core::clause::ClauseId(1),
            "proof".into(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        coordinator.register_stop_flag(Arc::clone(&stop));
        assert!(stop.load(Ordering::Relaxed));
        coordinator.finish();
    }

    #[test]
    fn admission_reserve_scales_with_proof_size_and_respects_the_cap() {
        let cap = Duration::from_secs(2);
        // A tiny proof discovered with well under the old fixed 2 s reserve
        // left must still be attempted: certification of small proofs is
        // measured in tens of milliseconds.
        assert_eq!(admission_reserve(cap, 0), Duration::from_millis(100));
        assert!(admission_reserve(cap, 1024) < Duration::from_millis(200));
        // A multi-megabyte proof needs staging time, but never more than the cap.
        assert!(admission_reserve(cap, 32 * 1024 * 1024) > Duration::from_secs(1));
        assert_eq!(admission_reserve(cap, 512 * 1024 * 1024), cap);
        // Monotonic in proof size, and a zero cap admits anything (tests).
        assert!(
            admission_reserve(cap, 1024) < admission_reserve(cap, 1024 * 1024)
                && admission_reserve(cap, 1024 * 1024) < admission_reserve(cap, 16 * 1024 * 1024)
        );
        assert_eq!(
            admission_reserve(Duration::ZERO, 1024 * 1024),
            Duration::ZERO
        );
    }

    #[test]
    fn waiting_candidates_pop_smallest_proof_first_with_arrival_tiebreak() {
        let candidate = |proof: &str| CandidateRefutation {
            strategy_idx: 0,
            strategy_id: 1,
            clause_id: mrs_core::clause::ClauseId(1),
            tstp_proof: proof.into(),
            elapsed_ms: 0,
            time_remaining: Duration::from_secs(10),
        };
        let mut waiting = WaitingCandidates::default();
        waiting.push(1, candidate("aaaa")); // 4 bytes, seq 1
        waiting.push(2, candidate("bb")); // 2 bytes, seq 2
        waiting.push(3, candidate("cc")); // 2 bytes, seq 3
        waiting.push(4, candidate("dddddddd")); // 8 bytes, seq 4
        let order: Vec<u64> =
            std::iter::from_fn(|| waiting.pop_smallest().map(|(seq, _)| seq)).collect();
        // Smallest proof first; equal sizes keep arrival order. The first
        // arrival overall still starts immediately when the queue is empty
        // (the dispatcher pops before blocking), so this only reorders work
        // that is already waiting behind running checkers.
        assert_eq!(order, vec![2, 3, 1, 4]);
    }

    #[test]
    fn candidate_discovered_inside_the_scaled_reserve_is_rejected_without_a_checker() {
        // Deterministic admission rejection: the run clock started 9.999s ago
        // against a 10s limit, leaving ~1ms — below even the 100ms floor for
        // a tiny proof. No checker may be launched (in a unit test the
        // isolated child would be the test binary); the candidate is counted
        // and rejected with the reserve reason, and search semantics are
        // untouched (fail closed, no certified winner).
        let start_time = Instant::now()
            .checked_sub(Duration::from_millis(9_999))
            .expect("instant arithmetic");
        let coordinator = AsyncCoordinator::new(AsyncCoordinatorConfig {
            time_limit: Duration::from_secs(10),
            self_check_reserve: Duration::from_secs(2),
            problem_path: "input".into(),
            input_text: String::new(),
            include_root: None,
            has_includes: false,
            include_source_snapshots: Arc::new(Vec::new()),
            cert_oversubscribed: true,
            search_workers: 1,
            cert_workers: 1,
            start_time,
        });
        coordinator.submit_candidate(CandidateRefutation {
            strategy_idx: 0,
            strategy_id: 7,
            clause_id: mrs_core::clause::ClauseId(1),
            tstp_proof: "proof".into(),
            elapsed_ms: 0,
            time_remaining: Duration::from_millis(1),
        });
        let telemetry = coordinator.finish();
        assert_eq!(telemetry.candidate_count, 1);
        assert_eq!(telemetry.candidate_rejection_count, 1);
        assert!(
            telemetry
                .candidate_reasons
                .iter()
                .any(|r| r.contains("insufficient time remains")),
            "{:?}",
            telemetry.candidate_reasons
        );
        assert!(coordinator.certified_result().is_none());
    }

    #[test]
    fn candidate_backpressure_is_nonblocking_and_releases_failed_reservations() {
        // A receiver held without a consumer makes count/byte pressure exact,
        // independent of verifier timing.
        let (tx, _rx) = mpsc::channel();
        let coordinator = AsyncCoordinator {
            config: Arc::new(AsyncCoordinatorConfig {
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
            }),
            tx,
            cancel_inflight: Arc::new(AtomicBool::new(false)),
            queued_candidates: AtomicUsize::new(0),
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
        // Eight 5-byte candidates fit the waiting admission bound; the ninth
        // is rejected by count and must release its byte reservation.
        for _ in 0..MAX_QUEUED_CANDIDATES {
            assert!(!coordinator.submit_candidate(candidate()));
        }
        assert_eq!(coordinator.queued_candidates.load(Ordering::Relaxed), 8);
        assert_eq!(coordinator.queued_proof_bytes.load(Ordering::Relaxed), 40);
        assert!(!coordinator.submit_candidate(candidate()));
        assert_eq!(coordinator.queued_candidates.load(Ordering::Relaxed), 8);
        assert_eq!(coordinator.queued_proof_bytes.load(Ordering::Relaxed), 40);
        // Byte pressure rejects the same way, also without leaking reservations.
        coordinator
            .queued_proof_bytes
            .store(MAX_QUEUED_PROOF_BYTES, Ordering::Relaxed);
        coordinator.queued_candidates.store(0, Ordering::Relaxed);
        assert!(!coordinator.submit_candidate(candidate()));
        assert_eq!(
            coordinator.queued_proof_bytes.load(Ordering::Relaxed),
            MAX_QUEUED_PROOF_BYTES
        );
        assert_eq!(coordinator.queued_candidates.load(Ordering::Relaxed), 0);
        let telemetry = coordinator.telemetry.lock().unwrap();
        assert_eq!(telemetry.candidate_rejection_count, 2);
        assert_eq!(telemetry.candidate_reasons.len(), 1);
    }
}
