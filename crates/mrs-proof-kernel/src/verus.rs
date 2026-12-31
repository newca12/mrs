//! Bounded shadow bridge to the compiled Verus checker.
//!
//! The parser, lowering, alpha/permutation witness discovery, equality
//! orientation, certificate discovery, wire request encoder and process runner
//! are trusted/unverified. The compiled
//! artifact's wire decoder/tokenizer are Verus-verified. A positive result is
//! evidence about the decoded IR only and never upgrades a kernel verdict.

use super::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const MAX_BYTES: usize = 256 * 1024 * 1024;
const MAX_NODES: usize = 1_048_576;
/// The hash-pinned runtime's verified `wire_tokenize` accepts at most this many
/// integer words. Host encoders must never emit a larger V1 request merely
/// because a caller raised its resource ceiling.
const VERIFIED_V1_WIRE_MAX_TOKENS: usize = 500_000;
const MAX_ALPHA_RENAMING_SWAPS: usize = 512;
const MAX_DEFINITION_EXPANSION_DEPTH: usize = 512;
const MAX_AC_NORMALIZATION_DEPTH: usize = 64;
const MAX_AC_NORMALIZATION_STATES: usize = 4096;
const MAX_AC_NORMALIZATION_WORK: usize = 4_000_000;
const MAX_AC_VARIANT_PAIR_BUDGET: usize = 128;
// Exact producer traces normally have one useful equality orientation. The
// ranked fallback deliberately keeps one goal-nearest state per recorded step.
const MAX_RECORDED_DEMOD_BEAM_STATES: usize = 1;
const MAX_RECORDED_DEMOD_STEP_WORK: usize = 750_000;
const MAX_RECORDED_DEMOD_TOTAL_WORK: usize = 4_000_000;
const MAX_RUNTIME_EVIDENCE_BYTES: usize = 1024 * 1024;
const WORK: u64 = 1_000_000_000;
const CHILD_MEMORY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const CHILD_CPU_SECONDS: u64 = 600;
const CHILD_FILE_BYTES: u64 = 1024 * 1024;
static ARTIFACT_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

/// Explicitly selected, hash-pinned artifact. Its adjacent `.json` evidence
/// sidecar must match the binary hash and contain the support manifest. No
/// binary is downloaded or built by verification; use
/// `formal/superposition-checker/build-runtime.sh`.
#[derive(Debug, Clone)]
pub struct VerusConfig {
    pub executable: PathBuf,
    pub expected_sha256: String,
    pub timeout: Duration,
    /// Runtime dispatch remains V1-only. V2 is retained only so host-side
    /// measurement requests can be configured explicitly; verifier execution
    /// fails closed until a separately verified V2 decoder exists.
    pub wire_version: WireVersion,
}

impl VerusConfig {
    /// Construct a V1 runtime configuration. `MRS_WIRE_VERSION=2|v2|V2`
    /// intentionally selects the host-only V2 mode, which returns `Unknown`
    /// before invoking the V1-only checked artifact.
    pub fn new(executable: PathBuf, expected_sha256: String, timeout: Duration) -> Self {
        let wire_version = match std::env::var("MRS_WIRE_VERSION").as_deref() {
            Ok("2" | "v2" | "V2") => WireVersion::V2,
            _ => WireVersion::V1,
        };
        Self {
            executable,
            expected_sha256,
            timeout,
            wire_version,
        }
    }

    /// Select host request synthesis mode. Selecting V2 is deliberately
    /// fail-closed at runtime rather than sending V2 words to a V1 decoder.
    pub fn with_wire_version(mut self, version: WireVersion) -> Self {
        self.wire_version = version;
        self
    }
}

/// Shadow results deliberately cannot be converted into `KernelVerdict`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum ShadowVerdict {
    AcceptedStepIr,
    CertifiedDagIr,
    RejectedIr,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct ShadowReport {
    pub verdict: ShadowVerdict,
    pub artifact_sha256: Option<String>,
    pub request_sha256: Option<String>,
    /// Full declaration from the hash-checked build sidecar. This metadata is
    /// not part of the Verus theorem and remains inside the trusted build TCB.
    pub support_manifest: Option<serde_json::Value>,
    pub support_manifest_sha256: Option<String>,
    pub build_evidence_sha256: Option<String>,
    pub protocol_version: u32,
    pub checked_nodes: usize,
    /// All reports remain shadow-only while the input bridge is unverified.
    pub production_certification: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<ShadowProfile>,
}

fn unknown(reason: impl Into<String>) -> ShadowReport {
    ShadowReport {
        verdict: ShadowVerdict::Unknown(reason.into()),
        artifact_sha256: None,
        request_sha256: None,
        support_manifest: None,
        support_manifest_sha256: None,
        build_evidence_sha256: None,
        protocol_version: 1,
        checked_nodes: 0,
        production_certification: false,
        profile: None,
    }
}

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct RuntimeEvidence {
    support_manifest: serde_json::Value,
    support_manifest_sha256: String,
    build_evidence_sha256: String,
}

fn runtime_evidence_path(executable: &Path) -> PathBuf {
    let mut sidecar = std::ffi::OsString::from(executable.as_os_str());
    sidecar.push(".json");
    PathBuf::from(sidecar)
}

fn read_runtime_evidence(
    executable: &Path,
    artifact_sha256: &str,
) -> Result<RuntimeEvidence, String> {
    let path = runtime_evidence_path(executable);
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .map_err(|error| format!("checker build evidence: {error}"))?
        .take((MAX_RUNTIME_EVIDENCE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("checker build evidence: {error}"))?;
    if bytes.len() > MAX_RUNTIME_EVIDENCE_BYTES {
        return Err("checker build evidence exceeds size ceiling".into());
    }
    let evidence: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("checker build evidence is malformed: {error}"))?;
    if evidence
        .get("protocol_version")
        .and_then(serde_json::Value::as_u64)
        != Some(1)
    {
        return Err("checker build evidence protocol mismatch".into());
    }
    if evidence
        .get("artifact_sha256")
        .and_then(serde_json::Value::as_str)
        != Some(artifact_sha256)
    {
        return Err("checker build evidence artifact hash mismatch".into());
    }
    let manifest_json = evidence
        .get("supported_rules_json")
        .and_then(serde_json::Value::as_str)
        .ok_or("checker build evidence has no raw support manifest")?;
    let support_manifest_sha256 = evidence
        .get("supported_rules_sha256")
        .and_then(serde_json::Value::as_str)
        .ok_or("checker build evidence has no support manifest hash")?;
    if digest(manifest_json.as_bytes()) != support_manifest_sha256 {
        return Err("checker build evidence support manifest hash mismatch".into());
    }
    let support_manifest: serde_json::Value = serde_json::from_str(manifest_json)
        .map_err(|error| format!("checker support manifest is malformed: {error}"))?;
    if evidence.get("supported_rules") != Some(&support_manifest) {
        return Err("checker build evidence support manifest copies disagree".into());
    }
    if support_manifest
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        != Some(1)
    {
        return Err("checker support manifest schema mismatch".into());
    }
    Ok(RuntimeEvidence {
        support_manifest,
        support_manifest_sha256: support_manifest_sha256.to_owned(),
        build_evidence_sha256: digest(&bytes),
    })
}

/// Hash and execute one private snapshot, never the mutable caller path. This
/// removes the obvious hash-then-replace race between validation and spawn.
struct ArtifactSnapshot(PathBuf);
impl Drop for ArtifactSnapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn snapshot_artifact(source: &std::path::Path) -> Result<(ArtifactSnapshot, String), String> {
    let mut bytes = Vec::new();
    std::fs::File::open(source)
        .map_err(|e| format!("checker artifact: {e}"))?
        .take(128 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("checker artifact size ceiling".into());
    }
    let hash = digest(&bytes);
    let (file, path) = loop {
        let candidate = std::env::temp_dir().join(format!(
            "mrs-verus-{}-{}",
            std::process::id(),
            ARTIFACT_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (file, candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("checker snapshot: {e}")),
        }
    };
    let snapshot = path;
    let mut file = file;
    if let Err(error) = file.write_all(&bytes).and_then(|_| file.sync_all()) {
        let _ = std::fs::remove_file(&snapshot);
        return Err(format!("checker snapshot write: {error}"));
    }
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&snapshot, std::fs::Permissions::from_mode(0o500)).map_err(
            |e| {
                let _ = std::fs::remove_file(&snapshot);
                format!("checker snapshot mode: {e}")
            },
        )?;
    }
    #[cfg(not(unix))]
    {
        let permissions = std::fs::metadata(source)
            .map_err(|e| e.to_string())?
            .permissions();
        std::fs::set_permissions(&snapshot, permissions).map_err(|e| e.to_string())?;
    }
    Ok((ArtifactSnapshot(snapshot), hash))
}

fn configure_child(command: &mut Command) {
    command
        .env_clear()
        .current_dir("/")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        // SAFETY: only async-signal-safe libc resource-limit and prctl calls
        // occur in the child setup before exec; errors abort spawning.
        unsafe {
            command.pre_exec(|| {
                set_limit(libc::RLIMIT_CPU, CHILD_CPU_SECONDS)?;
                set_limit(libc::RLIMIT_AS, CHILD_MEMORY_BYTES)?;
                set_limit(libc::RLIMIT_FSIZE, CHILD_FILE_BYTES)?;
                set_limit(libc::RLIMIT_CORE, 0)?;
                #[cfg(target_os = "linux")]
                if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
}

/// Wire encodings understood by host request synthesis.
///
/// Only V1 is dispatched to the checked runtime. V2 is a host-only protocol
/// prototype until its decoder and semantic bridge are independently verified.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WireVersion {
    V1,
    V2,
}

struct Wire {
    version: WireVersion,
    words: Vec<u64>,
    token_ceiling: usize,
}
impl Wire {
    fn new(command: u64, max_tokens: usize) -> Self {
        Self::with_version_and_ceiling(command, WireVersion::V1, max_tokens)
    }

    #[allow(dead_code)]
    fn new_v2(command: u64, max_tokens: usize) -> Self {
        Self::with_version_and_ceiling(command, WireVersion::V2, max_tokens)
    }

    fn with_version_and_ceiling(command: u64, version: WireVersion, token_ceiling: usize) -> Self {
        let version_tag = match version {
            WireVersion::V1 => 1,
            WireVersion::V2 => 2,
        };
        let token_ceiling = match version {
            WireVersion::V1 => token_ceiling.min(VERIFIED_V1_WIRE_MAX_TOKENS),
            WireVersion::V2 => token_ceiling,
        };
        Self {
            version,
            words: vec![version_tag, command, WORK],
            token_ceiling,
        }
    }

    fn n(&mut self, n: usize) -> Result<(), String> {
        self.words
            .push(u64::try_from(n).map_err(|_| "integer overflow")?);
        if self.words.len() > self.token_ceiling {
            return Err("wire token ceiling".into());
        }
        Ok(())
    }

    fn term(&mut self, term: &Term, depth: usize) -> Result<(), String> {
        if depth >= 64 {
            return Err("term depth exceeds wire limit".into());
        }
        match self.version {
            WireVersion::V1 => match term {
                Term::Var(v) => {
                    self.n(0)?;
                    self.n(*v as usize)?;
                }
                Term::App(s, args) => {
                    self.n(match args.len() {
                        0 => 1,
                        1 => 2,
                        2 => 3,
                        _ => return Err("function arity exceeds two".into()),
                    })?;
                    self.n(s.index() as usize)?;
                    for arg in args {
                        self.term(arg, depth + 1)?;
                    }
                }
            },
            WireVersion::V2 => match term {
                Term::Var(v) => {
                    self.n(0)?;
                    self.n(*v as usize)?;
                }
                Term::App(s, args) => {
                    self.n(1)?;
                    self.n(s.index() as usize)?;
                    self.n(args.len())?;
                    for arg in args {
                        self.term(arg, depth + 1)?;
                    }
                }
            },
        }
        Ok(())
    }

    fn clause(&mut self, clause: &[Literal]) -> Result<(), String> {
        if clause.len() > 64 {
            return Err("clause width exceeds 64".into());
        }
        self.n(clause.len())?;
        for literal in clause {
            self.n(usize::from(literal.positive))?;
            match self.version {
                WireVersion::V1 => match &literal.atom {
                    Atom::Pred(s, args) => {
                        if args.len() > 2 {
                            return Err("predicate arity exceeds two".into());
                        }
                        self.n(args.len())?;
                        self.n(s.index() as usize)?;
                        for arg in args {
                            self.term(arg, 0)?;
                        }
                    }
                    Atom::Eq(a, b) => {
                        self.n(3)?;
                        self.term(a, 0)?;
                        self.term(b, 0)?;
                    }
                },
                WireVersion::V2 => match &literal.atom {
                    Atom::Pred(s, args) => {
                        self.n(0)?;
                        self.n(s.index() as usize)?;
                        self.n(args.len())?;
                        for arg in args {
                            self.term(arg, 0)?;
                        }
                    }
                    Atom::Eq(a, b) => {
                        self.n(1)?;
                        self.term(a, 0)?;
                        self.term(b, 0)?;
                    }
                },
            }
        }
        Ok(())
    }

    fn bindings(&mut self, bindings: &[(VarId, Term)]) -> Result<(), String> {
        let max_bindings = match self.version {
            WireVersion::V1 => 256,
            WireVersion::V2 => 512,
        };
        if bindings.len() > max_bindings {
            return Err(format!("substitution exceeds {max_bindings} bindings"));
        }
        self.n(bindings.len())?;
        for (v, t) in bindings {
            self.n(*v as usize)?;
            self.term(t, 0)?;
        }
        Ok(())
    }

    fn indices(&mut self, indices: &[usize]) -> Result<(), String> {
        if indices.len() > 64 {
            return Err("literal permutation exceeds 64 positions".into());
        }
        self.n(indices.len())?;
        for index in indices {
            if *index >= 64 {
                return Err("literal permutation index exceeds 63".into());
            }
            self.n(*index)?;
        }
        Ok(())
    }

    fn variable_swaps(&mut self, swaps: &[(VarId, VarId)]) -> Result<(), String> {
        if swaps.len() > MAX_ALPHA_RENAMING_SWAPS {
            return Err("alpha-renaming exceeds the wire swap limit".into());
        }
        self.n(swaps.len())?;
        for (left, right) in swaps {
            self.n(*left as usize)?;
            self.n(*right as usize)?;
        }
        Ok(())
    }

    fn finish(self) -> Result<Vec<u8>, String> {
        let text = self
            .words
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        if text.len() > MAX_BYTES {
            Err("wire byte ceiling".into())
        } else {
            Ok(text.into_bytes())
        }
    }
}

type Bindings = Vec<(VarId, Term)>;
type LiteralPermutationWitness = (Vec<usize>, Vec<usize>);
type AlphaPermutationWitness = (Vec<(VarId, VarId)>, Vec<usize>, Vec<usize>);
type SymmetricAtomUnification = (HashMap<VarId, Term>, bool);

#[derive(Clone, Default)]
struct AlphaMatchState {
    left_to_right: HashMap<VarId, VarId>,
    right_to_left: HashMap<VarId, VarId>,
}

#[derive(Clone, Debug)]
struct Certificate {
    source: Vec<Literal>,
    target: Vec<Literal>,
    conclusion: Vec<Literal>,
    source_map: Vec<(VarId, Term)>,
    target_map: Vec<(VarId, Term)>,
    unifier: Vec<(VarId, Term)>,
    si: usize,
    ti: usize,
    slot: usize,
    path: Vec<usize>,
}

#[derive(Clone, Debug)]
struct ResolutionCertificate {
    left: Vec<Literal>,
    right: Vec<Literal>,
    conclusion: Vec<Literal>,
    left_map: Vec<(VarId, Term)>,
    right_map: Vec<(VarId, Term)>,
    unifier: Vec<(VarId, Term)>,
    lp: usize,
    rp: usize,
}

#[derive(Clone, Debug)]
struct EqualityResolutionCertificate {
    clause: Vec<Literal>,
    pivot: usize,
    unifier: Vec<(VarId, Term)>,
    conclusion: Vec<Literal>,
}

#[derive(Clone, Debug)]
struct FactoringCertificate {
    clause: Vec<Literal>,
    first: usize,
    second: usize,
    unifier: Vec<(VarId, Term)>,
    conclusion: Vec<Literal>,
}

#[derive(Clone, Debug)]
struct EqualityFactoringCertificate {
    clause: Vec<Literal>,
    first: usize,
    second: usize,
    unifier: Vec<(VarId, Term)>,
    conclusion: Vec<Literal>,
}

#[derive(Clone, Debug)]
struct SubsumptionResolutionCertificate {
    target: Vec<Literal>,
    active: Vec<Literal>,
    conclusion: Vec<Literal>,
    active_freshening: Vec<(VarId, Term)>,
    unifier: Vec<(VarId, Term)>,
    target_pivot: usize,
    active_pivot: usize,
    matches: Vec<usize>,
}

#[derive(Clone, Debug)]
struct WeakeningCertificate {
    parent: Vec<Literal>,
    inclusions: Vec<usize>,
    conclusion: Vec<Literal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DemodulationCertificate {
    target: Vec<Literal>,
    equality: Vec<Literal>,
    conclusion: Vec<Literal>,
    equality_freshening: Vec<(VarId, Term)>,
    unifier: Vec<(VarId, Term)>,
    target_literal_index: usize,
    target_argument_slot: usize,
    raw_target_path: Vec<usize>,
    fresh_target_path: Vec<usize>,
    reversed: bool,
}

#[derive(Clone, Debug)]
struct InstantiationCertificate {
    parent: Vec<Literal>,
    substitution: Vec<(VarId, Term)>,
    conclusion: Vec<Literal>,
}

#[derive(Clone, Debug)]
struct CondensationCertificate {
    parent: Vec<Literal>,
    substitution: Vec<(VarId, Term)>,
    inclusions: Vec<usize>,
    conclusion: Vec<Literal>,
}

fn instance(
    term: &Term,
    subst: &HashMap<VarId, Term>,
    fuel: &mut usize,
    depth: usize,
) -> Result<Term, String> {
    *fuel = fuel.checked_sub(1).ok_or("substitution work ceiling")?;
    if depth >= 64 {
        return Err("substitution depth ceiling".into());
    }
    match term {
        Term::Var(v) => match subst.get(v) {
            Some(t) => instance(t, subst, fuel, depth + 1),
            None => Ok(term.clone()),
        },
        Term::App(s, args) => Ok(Term::App(
            *s,
            args.iter()
                .map(|t| instance(t, subst, fuel, depth + 1))
                .collect::<Result<_, _>>()?,
        )),
    }
}

fn instantiate(
    literal: &Literal,
    subst: &HashMap<VarId, Term>,
    fuel: &mut usize,
) -> Result<Literal, String> {
    let atom = match &literal.atom {
        Atom::Pred(s, args) => Atom::Pred(
            *s,
            args.iter()
                .map(|t| instance(t, subst, fuel, 0))
                .collect::<Result<_, _>>()?,
        ),
        Atom::Eq(a, b) => Atom::Eq(instance(a, subst, fuel, 0)?, instance(b, subst, fuel, 0)?),
    };
    Ok(Literal {
        positive: literal.positive,
        atom,
    })
}

fn bounded_unify(
    a: &Term,
    b: &Term,
    fuel: &mut usize,
) -> Result<Option<HashMap<VarId, Term>>, String> {
    let mut subst = HashMap::new();
    let mut pending = vec![(a.clone(), b.clone())];
    while let Some((a, b)) = pending.pop() {
        let a = instance(&a, &subst, fuel, 0)?;
        let b = instance(&b, &subst, fuel, 0)?;
        if a == b {
            continue;
        }
        match (a, b) {
            (Term::Var(v), t) | (t, Term::Var(v)) => {
                if t.free_vars().contains(&v) {
                    return Ok(None);
                }
                subst.insert(v, t);
            }
            (Term::App(f, a), Term::App(g, b)) => {
                if f != g || a.len() != b.len() {
                    return Ok(None);
                }
                pending.extend(a.into_iter().zip(b));
            }
        }
    }
    Ok(Some(subst))
}
impl Certificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.source)?;
        wire.clause(&self.target)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.source_map)?;
        wire.bindings(&self.target_map)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.si)?;
        wire.n(self.ti)?;
        wire.n(self.slot)?;
        for _ in 0..2 {
            wire.n(self.path.len())?;
            for child in &self.path {
                wire.n(*child)?;
            }
        }
        Ok(())
    }
}

impl ResolutionCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.left)?;
        wire.clause(&self.right)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.left_map)?;
        wire.bindings(&self.right_map)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.lp)?;
        wire.n(self.rp)?;
        Ok(())
    }
}

impl EqualityResolutionCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.clause)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.pivot)?;
        Ok(())
    }
}

impl FactoringCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.clause)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.first)?;
        wire.n(self.second)?;
        Ok(())
    }
}

impl EqualityFactoringCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.clause)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.first)?;
        wire.n(self.second)?;
        Ok(())
    }
}

impl SubsumptionResolutionCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.target)?;
        wire.clause(&self.active)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.active_freshening)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.target_pivot)?;
        wire.n(self.active_pivot)?;
        wire.n(self.matches.len())?;
        for m in &self.matches {
            wire.n(*m)?;
        }
        Ok(())
    }
}

impl WeakeningCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.parent)?;
        wire.clause(&self.conclusion)?;
        wire.n(self.inclusions.len())?;
        for inc in &self.inclusions {
            wire.n(*inc)?;
        }
        Ok(())
    }
}

impl DemodulationCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.target)?;
        wire.clause(&self.equality)?;
        wire.clause(&self.conclusion)?;
        wire.bindings(&self.equality_freshening)?;
        wire.bindings(&self.unifier)?;
        wire.n(self.target_literal_index)?;
        wire.n(self.target_argument_slot)?;
        wire.n(self.raw_target_path.len())?;
        for child in &self.raw_target_path {
            wire.n(*child)?;
        }
        wire.n(self.fresh_target_path.len())?;
        for child in &self.fresh_target_path {
            wire.n(*child)?;
        }
        wire.n(if self.reversed { 1 } else { 0 })?;
        Ok(())
    }
}

impl InstantiationCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.parent)?;
        wire.bindings(&self.substitution)?;
        wire.clause(&self.conclusion)?;
        Ok(())
    }
}

impl CondensationCertificate {
    fn encode(&self, wire: &mut Wire) -> Result<(), String> {
        wire.clause(&self.parent)?;
        wire.bindings(&self.substitution)?;
        wire.clause(&self.conclusion)?;
        wire.n(self.inclusions.len())?;
        for inc in &self.inclusions {
            wire.n(*inc)?;
        }
        Ok(())
    }
}

fn freshen(clause: &[Literal], next: &mut VarId) -> Result<(Vec<Literal>, Bindings), String> {
    let mut vars: Vec<_> = clause.iter().flat_map(|l| atom_vars(&l.atom)).collect();
    vars.sort_unstable();
    vars.dedup();
    let mut map = Vec::new();
    for v in vars {
        let fresh = *next;
        *next = next.checked_add(1).ok_or("variable-id overflow")?;
        map.push((v, Term::Var(fresh)));
    }
    let subst = map.iter().cloned().collect();
    let fresh = clause
        .iter()
        .map(|l| apply_substitution_literal(l, &subst))
        .collect();
    Ok((fresh, map))
}

/// Discover an unordered, exact-context step. Alpha/permutation equivalence is
/// discovered by this trusted host helper and emitted as a checked DAG node by
/// `dag_request`; source equality symmetry remains a separate normalization.
fn certificate(
    source: &[Literal],
    target: &[Literal],
    goal: &[Literal],
    reverse: bool,
    limits: VerificationLimits,
) -> Result<Certificate, String> {
    let mut next = max_var_clause(source)
        .max(max_var_clause(target))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh_source, source_map) = freshen(source, &mut next)?;
    let (fresh_target, target_map) = freshen(target, &mut next)?;
    let mut attempts = 0usize;
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for (si, eq) in fresh_source.iter().enumerate() {
        if !eq.positive {
            continue;
        }
        let Atom::Eq(a, b) = &eq.atom else {
            continue;
        };
        for swapped in [false, true] {
            if swapped && !reverse {
                continue;
            }
            let (from, to) = if swapped { (b, a) } else { (a, b) };
            if matches!(from, Term::Var(_)) {
                continue;
            }
            for (ti, literal) in fresh_target.iter().enumerate() {
                for (slot, path) in atom_term_positions(&literal.atom) {
                    attempts += 1;
                    if attempts > limits.max_comparison_steps.min(10_000) {
                        return Err("certificate search budget exhausted".into());
                    }
                    let base = match &literal.atom {
                        Atom::Pred(_, args) => &args[slot],
                        Atom::Eq(a, b) => {
                            if slot == 0 {
                                a
                            } else {
                                b
                            }
                        }
                    };
                    let selected = term_at_position(base, &path).ok_or("invalid internal path")?;
                    let Some(subst) = bounded_unify(from, selected, &mut fuel)? else {
                        continue;
                    };
                    let replacement = instance(to, &subst, &mut fuel, 0)?;
                    // Replace *before* simultaneous substitution; this is
                    // equivalent on a valid raw position for the normalized unifier.
                    let atom = replace_atom_side(
                        &literal.atom,
                        slot,
                        replace_term_at(base, &path, replacement),
                    );
                    let mut expected: Vec<_> = fresh_source
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != si)
                        .map(|(_, l)| instantiate(l, &subst, &mut fuel))
                        .collect::<Result<_, _>>()?;
                    expected.extend(
                        fresh_target
                            .iter()
                            .enumerate()
                            .map(|(i, l)| {
                                instantiate(
                                    &Literal {
                                        positive: l.positive,
                                        atom: if i == ti {
                                            atom.clone()
                                        } else {
                                            l.atom.clone()
                                        },
                                    },
                                    &subst,
                                    &mut fuel,
                                )
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                    );
                    // Admit the exact resolvent even when the producer stored
                    // its condensation. The surrounding DAG normalization
                    // emits the separate checked Condensation edge.
                    let matches_exact = expected.len() == goal.len()
                        && clause_alpha_permutation_match_with_fuel(&expected, goal, &mut fuel)?;
                    if !matches_exact && condensation_certificate(&expected, goal, limits).is_err()
                    {
                        continue;
                    }
                    let mut unifier: Vec<_> = subst
                        .iter()
                        .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
                        .collect::<Result<_, String>>()?;
                    unifier.sort_by_key(|(v, _)| *v);
                    let mut oriented_source = source.to_vec();
                    if swapped {
                        let Atom::Eq(a, b) = &source[si].atom else {
                            unreachable!()
                        };
                        oriented_source[si].atom = Atom::Eq(b.clone(), a.clone());
                    }
                    return Ok(Certificate {
                        source: oriented_source,
                        target: target.to_vec(),
                        conclusion: expected,
                        source_map: source_map.clone(),
                        target_map: target_map.clone(),
                        unifier,
                        si,
                        ti,
                        slot,
                        path,
                    });
                }
            }
        }
    }
    Err("no supported exact ordered superposition certificate".into())
}

fn bounded_unify_atoms_into(
    a: &Atom,
    b: &Atom,
    subst: &mut HashMap<VarId, Term>,
    fuel: &mut usize,
) -> Result<bool, String> {
    let mut pending = Vec::new();
    match (a, b) {
        (Atom::Pred(p1, args1), Atom::Pred(p2, args2)) => {
            if p1 != p2 || args1.len() != args2.len() {
                return Ok(false);
            }
            pending.extend(args1.iter().cloned().zip(args2.iter().cloned()));
        }
        (Atom::Eq(a1, a2), Atom::Eq(b1, b2)) => {
            pending.push((a1.clone(), b1.clone()));
            pending.push((a2.clone(), b2.clone()));
        }
        _ => return Ok(false),
    }
    while let Some((a, b)) = pending.pop() {
        let a = instance(&a, subst, fuel, 0)?;
        let b = instance(&b, subst, fuel, 0)?;
        if a == b {
            continue;
        }
        match (a, b) {
            (Term::Var(v), t) | (t, Term::Var(v)) => {
                if t.free_vars().contains(&v) {
                    return Ok(false);
                }
                subst.insert(v, t);
            }
            (Term::App(f, a), Term::App(g, b)) => {
                if f != g || a.len() != b.len() {
                    return Ok(false);
                }
                pending.extend(a.into_iter().zip(b));
            }
        }
    }
    Ok(true)
}

fn bounded_unify_atoms(
    a: &Atom,
    b: &Atom,
    fuel: &mut usize,
) -> Result<Option<HashMap<VarId, Term>>, String> {
    let mut subst = HashMap::new();
    if bounded_unify_atoms_into(a, b, &mut subst, fuel)? {
        Ok(Some(subst))
    } else {
        Ok(None)
    }
}

fn resolution_atoms_match(a: &Atom, b: &Atom) -> bool {
    match (a, b) {
        (Atom::Eq(a1, a2), Atom::Eq(b1, b2)) => (a1 == b1 && a2 == b2) || (a1 == b2 && a2 == b1),
        _ => a == b,
    }
}

fn clauses_alpha_equiv(left: &[Literal], right: &[Literal]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let (mut forward, mut backward) = (HashMap::new(), HashMap::new());
    left.iter().zip(right).all(|(a, b)| {
        a.positive == b.positive && atom_alpha_equiv(&a.atom, &b.atom, &mut forward, &mut backward)
    })
}

fn bounded_unify_resolution_atoms(
    a: &Atom,
    b: &Atom,
    fuel: &mut usize,
) -> Result<Option<HashMap<VarId, Term>>, String> {
    if let Some(subst) = bounded_unify_atoms(a, b, fuel)? {
        return Ok(Some(subst));
    }
    let (Atom::Eq(a1, a2), Atom::Eq(b1, b2)) = (a, b) else {
        return Ok(None);
    };
    let reversed = Atom::Eq(b2.clone(), b1.clone());
    bounded_unify_atoms(&Atom::Eq(a1.clone(), a2.clone()), &reversed, fuel)
}

fn bounded_match_atoms_into(
    pattern: &Atom,
    target: &Atom,
    subst: &mut HashMap<VarId, Term>,
    fuel: &mut usize,
) -> Result<bool, String> {
    let mut pending = Vec::new();
    match (pattern, target) {
        (Atom::Pred(p1, args1), Atom::Pred(p2, args2)) => {
            if p1 != p2 || args1.len() != args2.len() {
                return Ok(false);
            }
            pending.extend(args1.iter().cloned().zip(args2.iter().cloned()));
        }
        (Atom::Eq(a1, a2), Atom::Eq(b1, b2)) => {
            pending.push((a1.clone(), b1.clone()));
            pending.push((a2.clone(), b2.clone()));
        }
        _ => return Ok(false),
    }
    while let Some((pat, tgt)) = pending.pop() {
        let pat = instance(&pat, subst, fuel, 0)?;
        if pat == tgt {
            continue;
        }
        match pat {
            Term::Var(v) => {
                subst.insert(v, tgt);
            }
            Term::App(f, a) => match tgt {
                Term::App(g, b) if f == g && a.len() == b.len() => {
                    pending.extend(a.into_iter().zip(b));
                }
                _ => return Ok(false),
            },
        }
    }
    Ok(true)
}

fn consume_search_fuel(fuel: &mut usize) -> Result<(), String> {
    *fuel = fuel
        .checked_sub(1)
        .ok_or("certificate search work ceiling")?;
    Ok(())
}

fn avatar_condensation_transport(
    actual: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<(CondensationCertificate, Vec<Literal>)> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for first in 0..actual.len() {
        for second in (first + 1)..actual.len() {
            if actual[first].positive != actual[second].positive {
                continue;
            }
            let substitutions = if let Ok(Some(substitution)) =
                bounded_unify_atoms(&actual[first].atom, &actual[second].atom, &mut fuel)
            {
                vec![substitution]
            } else if let (Atom::Eq(left, right), Atom::Eq(other_left, other_right)) =
                (&actual[first].atom, &actual[second].atom)
            {
                bounded_unify_atoms(
                    &Atom::Eq(left.clone(), right.clone()),
                    &Atom::Eq(other_right.clone(), other_left.clone()),
                    &mut fuel,
                )
                .ok()
                .flatten()
                .into_iter()
                .collect()
            } else {
                Vec::new()
            };
            for substitution in substitutions {
                let Ok(instantiated) = actual
                    .iter()
                    .map(|literal| instantiate(literal, &substitution, &mut fuel))
                    .collect::<Result<Vec<_>, _>>()
                else {
                    continue;
                };
                let conclusion = condense_clause(&instantiated);
                if conclusion.len() == actual.len() || conclusion.len() != goal.len() {
                    continue;
                }
                let mut comparison_fuel = limits.max_comparison_steps;
                if !clause_alpha_permutation_match_with_fuel(
                    &conclusion,
                    goal,
                    &mut comparison_fuel,
                )
                .ok()
                .is_some_and(|matches| matches)
                {
                    continue;
                }
                if let Ok(certificate) = condensation_certificate(actual, &conclusion, limits) {
                    return Some((certificate, conclusion));
                }
            }
        }
    }
    None
}

fn avatar_clause_transportable(
    actual: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> bool {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    clause_alpha_permutation_match_with_fuel(actual, goal, &mut fuel)
        .ok()
        .is_some_and(|matches| matches)
        || condensation_certificate(actual, goal, limits).is_ok()
        || weakening_certificate(actual, goal).is_ok()
        || avatar_condensation_transport(actual, goal, limits).is_some()
}

fn resolution_certificate(
    left: &[Literal],
    right: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<ResolutionCertificate, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    resolution_certificate_with_fuel(left, right, goal, limits, &mut fuel, false)
}

fn avatar_resolution_certificate(
    left: &[Literal],
    right: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<ResolutionCertificate, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    resolution_certificate_with_fuel(left, right, goal, limits, &mut fuel, true)
}

fn resolution_certificate_with_fuel(
    left: &[Literal],
    right: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
    fuel: &mut usize,
    allow_avatar_transport: bool,
) -> Result<ResolutionCertificate, String> {
    let mut next = max_var_clause(left)
        .max(max_var_clause(right))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh_left, left_map) = freshen(left, &mut next)?;
    let (fresh_right, right_map) = freshen(right, &mut next)?;
    let mut attempts = 0usize;
    for (lp, l) in fresh_left.iter().enumerate() {
        if !l.positive {
            continue;
        }
        for (rp, r) in fresh_right.iter().enumerate() {
            if r.positive {
                continue;
            }
            consume_search_fuel(fuel)?;
            attempts += 1;
            if attempts > limits.max_comparison_steps.min(10_000) {
                return Err("resolution certificate search budget exhausted".into());
            }
            let Some(subst) = bounded_unify_resolution_atoms(&l.atom, &r.atom, fuel)? else {
                continue;
            };
            let mut expected: Vec<_> = fresh_left
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != lp)
                .map(|(_, lit)| instantiate(lit, &subst, fuel))
                .collect::<Result<_, _>>()?;
            expected.extend(
                fresh_right
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != rp)
                    .map(|(_, lit)| instantiate(lit, &subst, fuel))
                    .collect::<Result<Vec<_>, _>>()?,
            );
            if if allow_avatar_transport {
                !avatar_clause_transportable(&expected, goal, limits)
            } else {
                let matches_exact = expected.len() == goal.len()
                    && clause_alpha_permutation_match_with_fuel(&expected, goal, fuel)?;
                // The producer may omit the contraction of an exact resolvent's
                // duplicate literals. Admit the resolution candidate only when
                // that second edge has its own checked condensation certificate;
                // conclusion normalization below emits that edge separately.
                !matches_exact && condensation_certificate(&expected, goal, limits).is_err()
            } {
                continue;
            }
            let mut unifier: Vec<_> = subst
                .iter()
                .map(|(v, t)| Ok((*v, instance(t, &subst, fuel, 0)?)))
                .collect::<Result<_, String>>()?;
            unifier.sort_by_key(|(v, _)| *v);
            return Ok(ResolutionCertificate {
                left: left.to_vec(),
                right: right.to_vec(),
                conclusion: expected,
                left_map,
                right_map,
                unifier,
                lp,
                rp,
            });
        }
    }
    Err("no supported first-order resolution certificate".into())
}

fn equality_resolution_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<EqualityResolutionCertificate, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for (pivot, lit) in parent.iter().enumerate() {
        if lit.positive {
            continue;
        }
        let Atom::Eq(left, right) = &lit.atom else {
            continue;
        };
        let Some(subst) = bounded_unify(left, right, &mut fuel)? else {
            continue;
        };
        let expected: Vec<_> = parent
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != pivot)
            .map(|(_, l)| instantiate(l, &subst, &mut fuel))
            .collect::<Result<_, _>>()?;
        if expected.len() != goal.len() {
            continue;
        }
        let (mut forward, mut backward) = (HashMap::new(), HashMap::new());
        if !expected.iter().zip(goal).all(|(a, b)| {
            a.positive == b.positive
                && atom_alpha_equiv(&a.atom, &b.atom, &mut forward, &mut backward)
        }) {
            continue;
        }
        let mut unifier: Vec<_> = subst
            .iter()
            .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
            .collect::<Result<_, String>>()?;
        unifier.sort_by_key(|(v, _)| *v);
        return Ok(EqualityResolutionCertificate {
            clause: parent.to_vec(),
            pivot,
            unifier,
            conclusion: expected,
        });
    }
    Err("no supported equality resolution certificate".into())
}

fn factoring_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<FactoringCertificate, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for first in 0..parent.len() {
        for second in (first + 1)..parent.len() {
            let (l1, l2) = (&parent[first], &parent[second]);
            if l1.positive != l2.positive {
                continue;
            }
            let Some(subst) = bounded_unify_atoms(&l1.atom, &l2.atom, &mut fuel)? else {
                continue;
            };
            let expected: Vec<_> = parent
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != second)
                .map(|(_, l)| instantiate(l, &subst, &mut fuel))
                .collect::<Result<_, _>>()?;
            if expected.len() != goal.len() {
                continue;
            }
            let (mut forward, mut backward) = (HashMap::new(), HashMap::new());
            if !expected.iter().zip(goal).all(|(a, b)| {
                a.positive == b.positive
                    && atom_alpha_equiv(&a.atom, &b.atom, &mut forward, &mut backward)
            }) {
                continue;
            }
            let mut unifier: Vec<_> = subst
                .iter()
                .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
                .collect::<Result<_, String>>()?;
            unifier.sort_by_key(|(v, _)| *v);
            return Ok(FactoringCertificate {
                clause: parent.to_vec(),
                first,
                second,
                unifier,
                conclusion: expected,
            });
        }
    }
    Err("no supported clause factoring certificate".into())
}

fn equality_factoring_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<EqualityFactoringCertificate, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for first in 0..parent.len() {
        for second in (first + 1)..parent.len() {
            let (l1, l2) = (&parent[first], &parent[second]);
            if !l1.positive || !l2.positive {
                continue;
            }
            let (Atom::Eq(s, t), Atom::Eq(u, v)) = (&l1.atom, &l2.atom) else {
                continue;
            };
            let Some(subst) = bounded_unify(s, u, &mut fuel)? else {
                continue;
            };
            let s_inst = instance(s, &subst, &mut fuel, 0)?;
            let t_inst = instance(t, &subst, &mut fuel, 0)?;
            let v_inst = instance(v, &subst, &mut fuel, 0)?;
            let ineq = Literal {
                positive: false,
                atom: Atom::Eq(t_inst.clone(), v_inst),
            };
            let mut expected = Vec::new();
            expected.push(Literal {
                positive: true,
                atom: Atom::Eq(s_inst, t_inst),
            });
            expected.push(ineq);
            for (i, l) in parent.iter().enumerate() {
                if i != first && i != second {
                    expected.push(instantiate(l, &subst, &mut fuel)?);
                }
            }
            if expected.len() != goal.len() {
                continue;
            }
            let (mut forward, mut backward) = (HashMap::new(), HashMap::new());
            if !expected.iter().zip(goal).all(|(a, b)| {
                a.positive == b.positive
                    && atom_alpha_equiv(&a.atom, &b.atom, &mut forward, &mut backward)
            }) {
                continue;
            }
            let mut unifier: Vec<_> = subst
                .iter()
                .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
                .collect::<Result<_, String>>()?;
            unifier.sort_by_key(|(v, _)| *v);
            return Ok(EqualityFactoringCertificate {
                clause: parent.to_vec(),
                first,
                second,
                unifier,
                conclusion: expected,
            });
        }
    }
    Err("no supported equality factoring certificate".into())
}

fn equality_factoring_with_symmetry(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<(Vec<Vec<Literal>>, EqualityFactoringCertificate)> {
    for first in 0..parent.len() {
        for second in (first + 1)..parent.len() {
            let (l1, l2) = (&parent[first], &parent[second]);
            if !l1.positive || !l2.positive {
                continue;
            }
            let (Atom::Eq(s, t), Atom::Eq(u, v)) = (&l1.atom, &l2.atom) else {
                continue;
            };
            // 1. Try commute second: u=v -> v=u
            let mut clause2 = parent.to_vec();
            clause2[second] = Literal {
                positive: true,
                atom: Atom::Eq(v.clone(), u.clone()),
            };
            if let Ok(c) = equality_factoring_certificate(&clause2, goal, limits) {
                return Some((vec![clause2], c));
            }
            // 2. Try commute first: s=t -> t=s
            let mut clause1 = parent.to_vec();
            clause1[first] = Literal {
                positive: true,
                atom: Atom::Eq(t.clone(), s.clone()),
            };
            if let Ok(c) = equality_factoring_certificate(&clause1, goal, limits) {
                return Some((vec![clause1], c));
            }
            // 3. Try commute both: s=t -> t=s and u=v -> v=u
            let mut clause12 = clause1.clone();
            clause12[second] = Literal {
                positive: true,
                atom: Atom::Eq(v.clone(), u.clone()),
            };
            if let Ok(c) = equality_factoring_certificate(&clause12, goal, limits) {
                return Some((vec![clause1, clause12], c));
            }
        }
    }
    None
}

fn bounded_match_atoms_with_symmetry_into(
    pattern: &Atom,
    target: &Atom,
    subst: &HashMap<VarId, Term>,
    fuel: &mut usize,
) -> Result<Option<SymmetricAtomUnification>, String> {
    let mut direct = subst.clone();
    if bounded_match_atoms_into(pattern, target, &mut direct, fuel)? {
        return Ok(Some((direct, false)));
    }
    if let (Atom::Eq(pat_a, pat_b), Atom::Eq(tgt_a, tgt_b)) = (pattern, target) {
        let reversed = Atom::Eq(pat_b.clone(), pat_a.clone());
        let mut symmetric = subst.clone();
        if bounded_match_atoms_into(
            &reversed,
            &Atom::Eq(tgt_a.clone(), tgt_b.clone()),
            &mut symmetric,
            fuel,
        )? {
            return Ok(Some((symmetric, true)));
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn match_active_literals(
    active: &[Literal],
    target: &[Literal],
    active_idx: usize,
    active_pivot: usize,
    target_pivot: usize,
    subst: &HashMap<VarId, Term>,
    matches: &mut Vec<usize>,
    symmetries: &mut Vec<usize>,
    fuel: &mut usize,
) -> Result<Option<HashMap<VarId, Term>>, String> {
    consume_search_fuel(fuel)?;
    if active_idx == active.len() {
        return Ok(Some(subst.clone()));
    }
    if active_idx == active_pivot {
        matches.push(target_pivot);
        let res = match_active_literals(
            active,
            target,
            active_idx + 1,
            active_pivot,
            target_pivot,
            subst,
            matches,
            symmetries,
            fuel,
        )?;
        if res.is_some() {
            return Ok(res);
        }
        matches.pop();
        return Ok(None);
    }
    let act_lit = &active[active_idx];
    for tgt_idx in 0..target.len() {
        consume_search_fuel(fuel)?;
        if tgt_idx == target_pivot {
            continue;
        }
        let tgt_lit = &target[tgt_idx];
        if act_lit.positive != tgt_lit.positive {
            continue;
        }
        if let Some((branch_subst, symmetric)) =
            bounded_match_atoms_with_symmetry_into(&act_lit.atom, &tgt_lit.atom, subst, fuel)?
        {
            matches.push(tgt_idx);
            if symmetric {
                symmetries.push(active_idx);
            }
            let res = match_active_literals(
                active,
                target,
                active_idx + 1,
                active_pivot,
                target_pivot,
                &branch_subst,
                matches,
                symmetries,
                fuel,
            )?;
            if res.is_some() {
                return Ok(res);
            }
            if symmetric {
                symmetries.pop();
            }
            matches.pop();
        }
    }
    Ok(None)
}

fn subsumption_resolution_certificate(
    p0: &[Literal],
    p1: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
    allow_unordered_goal: bool,
) -> Result<(SubsumptionResolutionCertificate, bool, Vec<Vec<Literal>>), String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for (target, active, flipped) in [(p0, p1, false), (p1, p0, true)] {
        if target.is_empty() || active.is_empty() {
            continue;
        }
        for target_pivot in 0..target.len() {
            let mut expected = target.to_vec();
            expected.remove(target_pivot);
            if expected.len() != goal.len() {
                continue;
            }
            if allow_unordered_goal {
                if !clause_alpha_permutation_match_with_fuel(&expected, goal, &mut fuel)? {
                    continue;
                }
            } else {
                let (mut forward, mut backward) = (HashMap::new(), HashMap::new());
                if !expected.iter().zip(goal).all(|(left, right)| {
                    left.positive == right.positive
                        && atom_alpha_equiv(&left.atom, &right.atom, &mut forward, &mut backward)
                }) {
                    continue;
                }
            }
            let mut next = max_var_clause(target)
                .max(max_var_clause(active))
                .checked_add(1)
                .ok_or("variable-id overflow")?;
            let (fresh_active, active_freshening) = freshen(active, &mut next)?;
            for active_pivot in 0..fresh_active.len() {
                if fresh_active[active_pivot].positive == target[target_pivot].positive {
                    continue;
                }
                let Some((base_subst, pivot_symmetric)) = bounded_match_atoms_with_symmetry_into(
                    &fresh_active[active_pivot].atom,
                    &target[target_pivot].atom,
                    &HashMap::new(),
                    &mut fuel,
                )?
                else {
                    continue;
                };
                let mut matches = Vec::new();
                let mut symmetries = Vec::new();
                if pivot_symmetric {
                    symmetries.push(active_pivot);
                }
                if let Some(final_subst) = match_active_literals(
                    &fresh_active,
                    target,
                    0,
                    active_pivot,
                    target_pivot,
                    &base_subst,
                    &mut matches,
                    &mut symmetries,
                    &mut fuel,
                )? {
                    let mut unifier: Vec<_> = final_subst
                        .iter()
                        .map(|(v, t)| Ok((*v, instance(t, &final_subst, &mut fuel, 0)?)))
                        .collect::<Result<_, String>>()?;
                    unifier.sort_by_key(|(v, _)| *v);
                    symmetries.sort_unstable();
                    symmetries.dedup();
                    let mut oriented_active = active.to_vec();
                    let mut symmetry_steps = Vec::with_capacity(symmetries.len());
                    for index in symmetries {
                        let Atom::Eq(left, right) = &oriented_active[index].atom else {
                            return Err("subsumption symmetry witness is not equality".into());
                        };
                        oriented_active[index].atom = Atom::Eq(right.clone(), left.clone());
                        symmetry_steps.push(oriented_active.clone());
                    }
                    return Ok((
                        SubsumptionResolutionCertificate {
                            target: target.to_vec(),
                            active: oriented_active,
                            conclusion: expected,
                            active_freshening,
                            unifier,
                            target_pivot,
                            active_pivot,
                            matches,
                        },
                        flipped,
                        symmetry_steps,
                    ));
                }
            }
        }
    }
    Err("no supported subsumption resolution certificate".into())
}

type PivotWeakenedSubsumptionResolution = (
    SubsumptionResolutionCertificate,
    bool,
    Vec<Vec<Literal>>,
    WeakeningCertificate,
);

fn subsumption_resolution_with_pivot_weakening_certificate(
    p0: &[Literal],
    p1: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
    allow_unordered_goal: bool,
) -> Result<Option<PivotWeakenedSubsumptionResolution>, String> {
    for (target, active, flipped) in [(p0, p1, false), (p1, p0, true)] {
        for target_pivot in 0..target.len() {
            let mut complement = target[target_pivot].clone();
            complement.positive.toggle();
            let mut next = max_var_clause(active)
                .max(max_var_clause(target))
                .checked_add(1)
                .ok_or("variable-id overflow")?;
            let (fresh_complement, _) = freshen(std::slice::from_ref(&complement), &mut next)?;
            let mut weakened_active = active.to_vec();
            weakened_active.extend(fresh_complement);
            let Ok((certificate, certificate_flipped, symmetry_steps)) =
                subsumption_resolution_certificate(
                    target,
                    &weakened_active,
                    goal,
                    limits,
                    allow_unordered_goal,
                )
            else {
                continue;
            };
            if certificate_flipped {
                continue;
            }
            let weakening = weakening_certificate(active, &weakened_active)?;
            return Ok(Some((certificate, flipped, symmetry_steps, weakening)));
        }
    }
    Ok(None)
}

fn weakening_certificate(
    parent: &[Literal],
    goal: &[Literal],
) -> Result<WeakeningCertificate, String> {
    if parent.len() > goal.len() {
        return Err("weakening parent larger than goal".into());
    }
    let mut inclusions = Vec::with_capacity(parent.len());
    let mut used = vec![false; goal.len()];
    for p_lit in parent {
        let mut found = None;
        for (g_idx, g_lit) in goal.iter().enumerate() {
            if !used[g_idx] && p_lit.positive == g_lit.positive && p_lit.atom == g_lit.atom {
                used[g_idx] = true;
                found = Some(g_idx);
                break;
            }
        }
        if let Some(idx) = found {
            inclusions.push(idx);
        } else {
            return Err("weakening parent literal not in goal".into());
        }
    }
    Ok(WeakeningCertificate {
        parent: parent.to_vec(),
        inclusions,
        conclusion: goal.to_vec(),
    })
}

fn demodulation_certificate(
    target: &[Literal],
    equality: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<DemodulationCertificate, String> {
    if equality.len() != 1 {
        return Err("demodulation equality parent must be a unit clause".into());
    }
    let eq_lit = &equality[0];
    if !eq_lit.positive {
        return Err("demodulation equality parent must be positive".into());
    }
    if !matches!(eq_lit.atom, Atom::Eq(_, _)) {
        return Err("demodulation equality parent must be an equality".into());
    }
    if target.len() != goal.len() {
        return Err("demodulation target and goal must have same literal count".into());
    }

    let mut next = max_var_clause(target)
        .max(max_var_clause(equality))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh_eq, equality_freshening) = freshen(equality, &mut next)?;
    let Atom::Eq(fresh_lhs, fresh_rhs) = &fresh_eq[0].atom else {
        unreachable!();
    };

    let mut fuel = limits.max_comparison_steps.min(200_000);

    for (ti, literal) in target.iter().enumerate() {
        if literal.positive != goal[ti].positive {
            continue;
        }
        for (slot, path) in atom_term_positions(&literal.atom) {
            let base = match &literal.atom {
                Atom::Pred(_, args) => &args[slot],
                Atom::Eq(a, b) => {
                    if slot == 0 {
                        a
                    } else {
                        b
                    }
                }
            };
            let Some(selected) = term_at_position(base, &path) else {
                continue;
            };
            for reversed in [false, true] {
                consume_search_fuel(&mut fuel)?;
                let (from, to) = if !reversed {
                    (fresh_lhs, fresh_rhs)
                } else {
                    (fresh_rhs, fresh_lhs)
                };
                let Some(subst) = bounded_unify(from, selected, &mut fuel)? else {
                    continue;
                };
                let replacement = instance(to, &subst, &mut fuel, 0)?;
                let new_atom = replace_atom_side(
                    &literal.atom,
                    slot,
                    replace_term_at(base, &path, replacement),
                );
                let new_lit = Literal {
                    positive: literal.positive,
                    atom: new_atom,
                };
                if new_lit != goal[ti] {
                    continue;
                }
                let mut all_match = true;
                for (j, l) in target.iter().enumerate() {
                    if j != ti && *l != goal[j] {
                        all_match = false;
                        break;
                    }
                }
                if !all_match {
                    continue;
                }
                let mut unifier: Vec<_> = subst
                    .iter()
                    .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
                    .collect::<Result<_, String>>()?;
                unifier.sort_by_key(|(v, _)| *v);
                return Ok(DemodulationCertificate {
                    target: target.to_vec(),
                    equality: equality.to_vec(),
                    conclusion: goal.to_vec(),
                    equality_freshening,
                    unifier,
                    target_literal_index: ti,
                    target_argument_slot: slot,
                    raw_target_path: path.clone(),
                    fresh_target_path: path,
                    reversed,
                });
            }
        }
    }
    Err("no supported demodulation certificate".into())
}

fn find_demod_rewrites(
    current: &[Literal],
    equality: &[Literal],
    limits: VerificationLimits,
    fuel: &mut usize,
) -> Result<Vec<Vec<Literal>>, String> {
    let mut results = Vec::new();
    if equality.len() != 1 || !equality[0].positive || !matches!(equality[0].atom, Atom::Eq(_, _)) {
        return Ok(results);
    }
    let mut next = max_var_clause(current)
        .max(max_var_clause(equality))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let Ok((fresh_eq, _)) = freshen(equality, &mut next) else {
        return Ok(results);
    };
    let Atom::Eq(fresh_lhs, fresh_rhs) = &fresh_eq[0].atom else {
        return Ok(results);
    };
    for (ti, literal) in current.iter().enumerate() {
        for (slot, path) in atom_term_positions(&literal.atom) {
            let base = match &literal.atom {
                Atom::Pred(_, args) => {
                    if slot < args.len() {
                        &args[slot]
                    } else {
                        continue;
                    }
                }
                Atom::Eq(a, b) => {
                    if slot == 0 {
                        a
                    } else {
                        b
                    }
                }
            };
            let Some(selected) = term_at_position(base, &path) else {
                continue;
            };
            for reversed in [false, true] {
                consume_search_fuel(fuel)?;
                let (from, to) = if !reversed {
                    (fresh_lhs, fresh_rhs)
                } else {
                    (fresh_rhs, fresh_lhs)
                };
                let Some(subst) = bounded_unify(from, selected, fuel)? else {
                    continue;
                };
                // Demodulation matches the equality against a rigid target;
                // specializing just the rewritten occurrence is not sound.
                if subst.keys().any(|v| {
                    !fresh_lhs.free_vars().contains(v) && !fresh_rhs.free_vars().contains(v)
                }) {
                    continue;
                }
                let replacement = instance(to, &subst, fuel, 0)?;
                let new_atom = replace_atom_side(
                    &literal.atom,
                    slot,
                    replace_term_at(base, &path, replacement),
                );
                let new_lit = Literal {
                    positive: literal.positive,
                    atom: new_atom,
                };
                let mut next_clause = current.to_vec();
                next_clause[ti] = new_lit;
                if clause_term_depth(&next_clause) > limits.max_term_depth {
                    continue;
                }
                if next_clause != current && !results.contains(&next_clause) {
                    results.push(next_clause);
                }
            }
        }
    }
    Ok(results)
}

#[derive(Clone)]
struct DemodStepInfo {
    eq_parent_idx: usize,
    intermediate_clause: Vec<Literal>,
    certificate: Option<DemodulationCertificate>,
}

impl PartialEq for DemodStepInfo {
    fn eq(&self, other: &Self) -> bool {
        self.eq_parent_idx == other.eq_parent_idx
            && self.intermediate_clause == other.intermediate_clause
    }
}

impl Eq for DemodStepInfo {}

fn reduce_via_equality_resolution(
    curr: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<Vec<EqualityResolutionCertificate>> {
    if curr.len() < goal.len() {
        return None;
    }
    if curr.len() == goal.len() {
        if curr == goal {
            return Some(Vec::new());
        }
        return None;
    }
    let mut current_clause = curr.to_vec();
    let mut certs = Vec::new();
    let needed_drops = curr.len() - goal.len();
    for _ in 0..needed_drops {
        let mut step_found = false;
        for pivot in 0..current_clause.len() {
            let lit = &current_clause[pivot];
            if lit.positive {
                continue;
            }
            let Atom::Eq(left, right) = &lit.atom else {
                continue;
            };
            if left != right {
                continue;
            }
            let goal_count = goal.iter().filter(|l| *l == lit).count();
            let curr_count = current_clause.iter().filter(|l| *l == lit).count();
            if curr_count <= goal_count {
                continue;
            }
            let next_clause: Vec<Literal> = current_clause
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != pivot)
                .map(|(_, l)| l.clone())
                .collect();
            if let Ok(cert) = equality_resolution_certificate(&current_clause, &next_clause, limits)
            {
                certs.push(cert);
                current_clause = next_clause;
                step_found = true;
                break;
            }
        }
        if !step_found {
            return None;
        }
    }
    if current_clause == goal {
        Some(certs)
    } else {
        None
    }
}

fn is_ac_axiom_clause(clause: &[Literal]) -> bool {
    matches!(
        clause,
        [Literal {
            positive: true,
            atom: Atom::Eq(left, right),
        }] if classify_ac_axiom(left, right).is_some()
    )
}

#[derive(Clone)]
struct DemodVariant {
    clause: Vec<Literal>,
    chain: Vec<DemodStepInfo>,
}

fn find_demod_variants(
    source: &[Literal],
    equalities: &[(usize, &[Literal])],
    limits: VerificationLimits,
) -> Option<Vec<DemodVariant>> {
    let max_depth = limits.max_rewrite_steps.min(8);
    let max_states = limits.max_rewrite_states.min(128);
    if max_states == 0 || max_depth == 0 || equalities.is_empty() {
        return Some(vec![DemodVariant {
            clause: source.to_vec(),
            chain: Vec::new(),
        }]);
    }
    let mut fuel = limits.max_comparison_steps.min(200_000);
    let mut queue = std::collections::VecDeque::new();
    let mut variants = vec![DemodVariant {
        clause: source.to_vec(),
        chain: Vec::new(),
    }];
    queue.push_back(0usize);
    while let Some(index) = queue.pop_front() {
        if variants[index].chain.len() >= max_depth {
            continue;
        }
        let current = variants[index].clone();
        for (eq_parent_idx, equality) in equalities {
            for next in find_demod_rewrites(&current.clause, equality, limits, &mut fuel).ok()? {
                if variants.iter().any(|variant| variant.clause == next) {
                    continue;
                }
                let mut chain = current.chain.clone();
                chain.push(DemodStepInfo {
                    eq_parent_idx: *eq_parent_idx,
                    intermediate_clause: next.clone(),
                    certificate: None,
                });
                let next_index = variants.len();
                variants.push(DemodVariant {
                    clause: next,
                    chain,
                });
                if variants.len() >= max_states {
                    return Some(variants);
                }
                queue.push_back(next_index);
            }
        }
    }
    Some(variants)
}

fn find_ranked_demod_variants(
    source: &[Literal],
    equalities: &[(usize, &[Literal])],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<Vec<DemodVariant>> {
    let max_depth = limits.max_rewrite_steps.min(16);
    let max_states = limits.max_rewrite_states.min(192);
    if max_states == 0 || max_depth == 0 || equalities.is_empty() {
        return Some(vec![DemodVariant {
            clause: source.to_vec(),
            chain: Vec::new(),
        }]);
    }
    let mut fuel = limits.max_comparison_steps.saturating_mul(4).min(750_000);
    let mut commutative = HashSet::new();
    let mut associative = HashSet::new();
    for (_, equality) in equalities {
        if let [
            Literal {
                positive: true,
                atom: Atom::Eq(left, right),
            },
        ] = *equality
            && let Some((symbol, kind)) = classify_ac_axiom(left, right)
        {
            match kind {
                AcAxiomKind::Commutative => {
                    commutative.insert(symbol);
                }
                AcAxiomKind::Associative => {
                    associative.insert(symbol);
                }
            }
        }
    }
    let mut queue = std::collections::BinaryHeap::new();
    let mut variants = vec![DemodVariant {
        clause: source.to_vec(),
        chain: Vec::new(),
    }];
    queue.push(std::cmp::Reverse((
        ac_clause_shape_distance(source, goal, &commutative, &associative),
        0usize,
        0usize,
    )));
    'search: while let Some(std::cmp::Reverse((_score, depth, index))) = queue.pop() {
        if variants[index].chain.len() != depth || variants[index].chain.len() >= max_depth {
            continue;
        }
        let current = variants[index].clone();
        for (eq_parent_idx, equality) in equalities {
            for next in find_demod_rewrites(&current.clause, equality, limits, &mut fuel).ok()? {
                if variants.iter().any(|variant| variant.clause == next) {
                    continue;
                }
                let mut chain = current.chain.clone();
                chain.push(DemodStepInfo {
                    eq_parent_idx: *eq_parent_idx,
                    intermediate_clause: next.clone(),
                    certificate: None,
                });
                let next_index = variants.len();
                let next_score = ac_clause_shape_distance(&next, goal, &commutative, &associative);
                variants.push(DemodVariant {
                    clause: next,
                    chain,
                });
                queue.push(std::cmp::Reverse((
                    next_score,
                    variants[next_index].chain.len(),
                    next_index,
                )));
                if variants.len() >= max_states {
                    break 'search;
                }
            }
        }
    }
    variants.sort_by_key(|variant| {
        (
            ac_clause_shape_distance(&variant.clause, goal, &commutative, &associative),
            variant.chain.len(),
        )
    });
    Some(variants)
}

fn covers_required_demod_parents(
    left: &DemodVariant,
    right: &DemodVariant,
    required: &[usize],
) -> bool {
    required.iter().all(|required| {
        left.chain
            .iter()
            .chain(&right.chain)
            .any(|step| step.eq_parent_idx == *required)
    })
}

fn ac_output_transport_possible(
    current: &[Literal],
    goal: &[Literal],
    allow_symmetry: bool,
    limits: VerificationLimits,
) -> bool {
    clause_matches_bridge_normalization(current, goal, limits)
        || (allow_symmetry
            && (clause_single_equality_symmetry(current, goal)
                || equality_symmetry_alpha_transport(current, goal, limits)
                    .ok()
                    .flatten()
                    .is_some()))
        || condensation_certificate(current, goal, limits).is_ok()
}

fn find_ac_resolution_variant(
    left_variants: &[DemodVariant],
    right_variants: &[DemodVariant],
    goal: &[Literal],
    limits: VerificationLimits,
    pair_budget: usize,
) -> Option<(ResolutionCertificate, bool, usize, usize)> {
    for (left_index, left_variant) in left_variants.iter().enumerate() {
        if left_index > pair_budget {
            break;
        }
        let right_bound = pair_budget
            .saturating_sub(left_index)
            .min(right_variants.len());
        for (right_index, right_variant) in right_variants.iter().take(right_bound + 1).enumerate()
        {
            if let Ok(certificate) =
                resolution_certificate(&left_variant.clause, &right_variant.clause, goal, limits)
            {
                return Some((certificate, false, left_index, right_index));
            }
            if let Ok(certificate) =
                resolution_certificate(&right_variant.clause, &left_variant.clause, goal, limits)
            {
                return Some((certificate, true, left_index, right_index));
            }
        }
    }
    None
}

fn find_ac_superposition_variant(
    left_variants: &[DemodVariant],
    right_variants: &[DemodVariant],
    goal: &[Literal],
    limits: VerificationLimits,
    pair_budget: usize,
) -> Option<(Certificate, bool, usize, usize)> {
    for (left_index, left_variant) in left_variants.iter().enumerate() {
        if left_index > pair_budget {
            break;
        }
        let right_bound = pair_budget
            .saturating_sub(left_index)
            .min(right_variants.len());
        for (right_index, right_variant) in right_variants.iter().take(right_bound + 1).enumerate()
        {
            if let Ok(certificate) = certificate(
                &left_variant.clause,
                &right_variant.clause,
                goal,
                true,
                limits,
            ) {
                return Some((certificate, false, left_index, right_index));
            }
            if let Ok(certificate) = certificate(
                &right_variant.clause,
                &left_variant.clause,
                goal,
                true,
                limits,
            ) {
                return Some((certificate, true, left_index, right_index));
            }
        }
    }
    None
}

fn demodulation_step_certificate(
    step: &DemodStepInfo,
    target: &[Literal],
    equality: &[Literal],
    conclusion: &[Literal],
    limits: VerificationLimits,
) -> Result<DemodulationCertificate, String> {
    if let Some(certificate) = &step.certificate {
        if certificate.target == target
            && certificate.equality == equality
            && certificate.conclusion == conclusion
        {
            return Ok(certificate.clone());
        }
        return Err("recorded demodulation certificate does not match its replayed step".into());
    }
    demodulation_certificate(target, equality, conclusion, limits)
}

fn materialize_demod_variant(
    nodes: &mut Vec<WireNode>,
    source_idx: usize,
    source: &[Literal],
    chain: &[DemodStepInfo],
    limits: VerificationLimits,
) -> Result<usize, String> {
    let mut prev_idx = source_idx;
    let mut prev_clause = source.to_vec();
    for step in chain {
        let c = demodulation_step_certificate(
            step,
            &prev_clause,
            &nodes[step.eq_parent_idx].clause,
            &step.intermediate_clause,
            limits,
        )?;
        let intermediate_idx = nodes.len();
        if intermediate_idx >= MAX_NODES {
            return Err("expanded DAG node ceiling".into());
        }
        nodes.push(WireNode {
            clause: step.intermediate_clause.clone(),
            parents: vec![prev_idx, step.eq_parent_idx],
            kind: Kind::Demodulation(c),
        });
        prev_idx = intermediate_idx;
        prev_clause = step.intermediate_clause.clone();
    }
    Ok(prev_idx)
}

fn clause_matches_bridge_normalization(
    actual: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> bool {
    if actual == goal {
        return true;
    }
    let mut fuel = limits.max_comparison_steps;
    literal_permutation_witness_with_fuel(actual, goal, &mut fuel)
        .ok()
        .flatten()
        .is_some()
        || alpha_permutation_witness_with_fuel(actual, goal, &mut fuel)
            .ok()
            .flatten()
            .is_some()
}

fn ac_normalization_goal_match(
    actual: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<Option<Vec<Literal>>> {
    if clause_matches_bridge_normalization(actual, goal, limits) {
        return Some(None);
    }
    for (index, literal) in actual.iter().enumerate() {
        let Atom::Eq(left, right) = &literal.atom else {
            continue;
        };
        let mut symmetric = actual.to_vec();
        symmetric[index].atom = Atom::Eq(right.clone(), left.clone());
        if clause_matches_bridge_normalization(&symmetric, goal, limits) {
            return Some(Some(symmetric));
        }
    }
    None
}

type SymmetricGoal = Option<Vec<Literal>>;
type DemodChain = (Vec<DemodStepInfo>, Vec<Literal>, SymmetricGoal);

/// Search-order key only. Variable IDs are local to a lowered clause, so all
/// variables share one key here; exact alpha/permutation checks still decide
/// whether a replayed clause reaches the producer conclusion.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum AcTermKey {
    Var(VarId),
    App(mrs_core::symbol::SymbolId, Vec<AcTermKey>),
}

fn flatten_ac_term_with_depth<'a>(
    term: &'a Term,
    symbol: mrs_core::symbol::SymbolId,
    depth: usize,
    output: &mut Vec<(&'a Term, usize)>,
) {
    match term {
        Term::App(found, args) if *found == symbol && args.len() == 2 => {
            flatten_ac_term_with_depth(&args[0], symbol, depth + 1, output);
            flatten_ac_term_with_depth(&args[1], symbol, depth + 1, output);
        }
        _ => output.push((term, depth)),
    }
}

fn ac_term_key(
    term: &Term,
    commutative: &HashSet<mrs_core::symbol::SymbolId>,
    associative: &HashSet<mrs_core::symbol::SymbolId>,
) -> AcTermKey {
    match term {
        Term::Var(_) => AcTermKey::Var(0),
        Term::App(symbol, args) => {
            let mut operands: Vec<AcTermKey> = if associative.contains(symbol) && args.len() == 2 {
                let mut flattened = Vec::new();
                flatten_ac_term_with_depth(term, *symbol, 0, &mut flattened);
                flattened
                    .into_iter()
                    .map(|(operand, _)| ac_term_key(operand, commutative, associative))
                    .collect()
            } else {
                args.iter()
                    .map(|arg| ac_term_key(arg, commutative, associative))
                    .collect()
            };
            if commutative.contains(symbol) {
                operands.sort();
            }
            AcTermKey::App(*symbol, operands)
        }
    }
}

fn ac_term_shape_distance(
    left: &Term,
    right: &Term,
    commutative: &HashSet<mrs_core::symbol::SymbolId>,
    associative: &HashSet<mrs_core::symbol::SymbolId>,
) -> usize {
    if left == right {
        return 0;
    }
    match (left, right) {
        (Term::Var(_), Term::Var(_)) => return 0,
        (Term::App(left_symbol, _), Term::App(right_symbol, _))
            if left_symbol == right_symbol && associative.contains(left_symbol) =>
        {
            let mut left_operands = Vec::new();
            let mut right_operands = Vec::new();
            flatten_ac_term_with_depth(left, *left_symbol, 0, &mut left_operands);
            flatten_ac_term_with_depth(right, *right_symbol, 0, &mut right_operands);
            if left_operands.len() == right_operands.len() {
                let mut remaining: BTreeMap<AcTermKey, Vec<(usize, &Term, usize)>> =
                    BTreeMap::new();
                for (index, (operand, depth)) in right_operands.into_iter().enumerate() {
                    remaining
                        .entry(ac_term_key(operand, commutative, associative))
                        .or_default()
                        .push((index, operand, depth));
                }
                let mut score = 0usize;
                let mut matched = true;
                for (left_index, (left_operand, left_depth)) in
                    left_operands.into_iter().enumerate()
                {
                    let key = ac_term_key(left_operand, commutative, associative);
                    let Some(candidates) = remaining.get_mut(&key) else {
                        matched = false;
                        break;
                    };
                    let Some((right_index, right_operand, right_depth)) = candidates.pop() else {
                        matched = false;
                        break;
                    };
                    score = score
                        .saturating_add(left_index.abs_diff(right_index))
                        .saturating_add(left_depth.abs_diff(right_depth))
                        .saturating_add(ac_term_shape_distance(
                            left_operand,
                            right_operand,
                            commutative,
                            associative,
                        ));
                }
                if matched && remaining.values().all(Vec::is_empty) {
                    return score.max(1);
                }
            }
            return term_size(left).saturating_add(term_size(right));
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args))
            if left_symbol == right_symbol && left_args.len() == right_args.len() =>
        {
            let direct: usize = left_args
                .iter()
                .zip(right_args)
                .map(|(a, b)| ac_term_shape_distance(a, b, commutative, associative))
                .sum();
            let direct_or_swapped = if commutative.contains(left_symbol) && left_args.len() == 2 {
                direct.min(
                    ac_term_shape_distance(&left_args[0], &right_args[1], commutative, associative)
                        + ac_term_shape_distance(
                            &left_args[1],
                            &right_args[0],
                            commutative,
                            associative,
                        ),
                )
            } else {
                direct
            };
            return direct_or_swapped.max(1);
        }
        _ => {}
    }
    term_size(left).saturating_add(term_size(right))
}

fn ac_atom_shape_distance(
    left: &Atom,
    right: &Atom,
    commutative: &HashSet<mrs_core::symbol::SymbolId>,
    associative: &HashSet<mrs_core::symbol::SymbolId>,
) -> usize {
    match (left, right) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args))
            if left_symbol == right_symbol && left_args.len() == right_args.len() =>
        {
            left_args
                .iter()
                .zip(right_args)
                .map(|(a, b)| ac_term_shape_distance(a, b, commutative, associative))
                .sum()
        }
        (Atom::Eq(left_a, left_b), Atom::Eq(right_a, right_b)) => {
            let direct = ac_term_shape_distance(left_a, right_a, commutative, associative)
                + ac_term_shape_distance(left_b, right_b, commutative, associative);
            let reversed = ac_term_shape_distance(left_a, right_b, commutative, associative)
                + ac_term_shape_distance(left_b, right_a, commutative, associative);
            direct.min(reversed)
        }
        _ => 1 + atom_term_size(left).saturating_add(atom_term_size(right)),
    }
}

fn ac_clause_shape_distance(
    clause: &[Literal],
    goal: &[Literal],
    commutative: &HashSet<mrs_core::symbol::SymbolId>,
    associative: &HashSet<mrs_core::symbol::SymbolId>,
) -> usize {
    if clause.len() != goal.len() {
        return usize::MAX;
    }
    let mut used = vec![false; goal.len()];
    let mut score = 0usize;
    for literal in clause {
        let mut best = None;
        for (index, candidate) in goal.iter().enumerate() {
            if used[index] || literal.positive != candidate.positive {
                continue;
            }
            let distance =
                ac_atom_shape_distance(&literal.atom, &candidate.atom, commutative, associative);
            if best.is_none_or(|(_, best_distance)| distance < best_distance) {
                best = Some((index, distance));
            }
        }
        let Some((index, distance)) = best else {
            return usize::MAX;
        };
        used[index] = true;
        score = score.saturating_add(distance);
    }
    score
}

fn find_subset_demod_chain(
    target: &[Literal],
    equalities: &[(usize, &[Literal])],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<DemodChain> {
    if target.len() != goal.len() {
        return None;
    }
    if let Some(symmetric_goal) = ac_normalization_goal_match(target, goal, limits) {
        return Some((Vec::new(), target.to_vec(), symmetric_goal));
    }
    let max_depth = limits.max_rewrite_steps.min(MAX_AC_NORMALIZATION_DEPTH);
    let max_states = limits.max_rewrite_states.min(MAX_AC_NORMALIZATION_STATES);
    if max_depth == 0 || max_states == 0 || equalities.is_empty() {
        return None;
    }
    let mut fuel = limits
        .max_comparison_steps
        .saturating_mul(20)
        .min(MAX_AC_NORMALIZATION_WORK);
    let mut commutative = HashSet::new();
    let mut associative = HashSet::new();
    for (_, equality) in equalities {
        if let [
            Literal {
                positive: true,
                atom: Atom::Eq(left, right),
            },
        ] = *equality
            && let Some((symbol, kind)) = classify_ac_axiom(left, right)
        {
            match kind {
                AcAxiomKind::Commutative => {
                    commutative.insert(symbol);
                }
                AcAxiomKind::Associative => {
                    associative.insert(symbol);
                }
            }
        }
    }
    let mut variants = vec![DemodVariant {
        clause: target.to_vec(),
        chain: Vec::new(),
    }];
    let mut queue = std::collections::BinaryHeap::new();
    queue.push(std::cmp::Reverse((
        ac_clause_shape_distance(target, goal, &commutative, &associative),
        0usize,
        0usize,
    )));

    while let Some(std::cmp::Reverse((_score, depth, index))) = queue.pop() {
        let current = variants[index].clause.clone();
        let chain = variants[index].chain.clone();
        if chain.len() != depth {
            continue;
        }
        if chain.len() >= max_depth {
            continue;
        }
        for (eq_parent_idx, equality) in equalities {
            let rewrites = find_demod_rewrites(&current, equality, limits, &mut fuel).ok()?;
            for next in rewrites {
                let mut next_chain = chain.clone();
                next_chain.push(DemodStepInfo {
                    eq_parent_idx: *eq_parent_idx,
                    intermediate_clause: next.clone(),
                    certificate: None,
                });
                if let Some(symmetric_goal) = ac_normalization_goal_match(&next, goal, limits) {
                    return Some((next_chain, next, symmetric_goal));
                }
                if variants.len() < max_states
                    && !variants.iter().any(|variant| variant.clause == next)
                {
                    let next_index = variants.len();
                    let next_score =
                        ac_clause_shape_distance(&next, goal, &commutative, &associative);
                    variants.push(DemodVariant {
                        clause: next,
                        chain: next_chain,
                    });
                    queue.push(std::cmp::Reverse((
                        next_score,
                        variants[next_index].chain.len(),
                        next_index,
                    )));
                }
            }
        }
    }
    None
}

struct RecordedDemodRewrite {
    clause: Vec<Literal>,
    certificate: Option<DemodulationCertificate>,
}

fn recorded_demod_rewrites_at(
    current: &[Literal],
    equality: &[Literal],
    literal: usize,
    term_path: &[usize],
    retain_certificate: bool,
    limits: VerificationLimits,
    fuel: &mut usize,
) -> Result<Vec<RecordedDemodRewrite>, String> {
    if equality.len() != 1 || !equality[0].positive || !matches!(equality[0].atom, Atom::Eq(_, _)) {
        return Ok(Vec::new());
    }
    let Some((slot, path)) = term_path.split_first() else {
        return Ok(Vec::new());
    };
    let Some(target_literal) = current.get(literal) else {
        return Ok(Vec::new());
    };
    let base = match &target_literal.atom {
        Atom::Pred(_, args) => args.get(*slot),
        Atom::Eq(left, right) => match slot {
            0 => Some(left),
            1 => Some(right),
            _ => None,
        },
    };
    let Some(base) = base else {
        return Ok(Vec::new());
    };
    let Some(selected) = term_at_position(base, path) else {
        return Ok(Vec::new());
    };
    let mut next = max_var_clause(current)
        .max(max_var_clause(equality))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh_eq, equality_freshening) = freshen(equality, &mut next)?;
    let Atom::Eq(fresh_left, fresh_right) = &fresh_eq[0].atom else {
        unreachable!()
    };
    let mut results: Vec<RecordedDemodRewrite> = Vec::new();
    for reversed in [false, true] {
        let (from, to) = if reversed {
            (fresh_right, fresh_left)
        } else {
            (fresh_left, fresh_right)
        };
        consume_search_fuel(fuel)?;
        let Some(substitution) = bounded_unify(from, selected, fuel)? else {
            continue;
        };
        // The equality is fresh. A binding outside its variables would
        // specialize the rigid target occurrence and is not demodulation.
        if substitution
            .keys()
            .any(|v| !fresh_left.free_vars().contains(v) && !fresh_right.free_vars().contains(v))
        {
            continue;
        }
        let replacement = instance(to, &substitution, fuel, 0)?;
        let next_atom = replace_atom_side(
            &target_literal.atom,
            *slot,
            replace_term_at(base, path, replacement),
        );
        let mut next_clause = current.to_vec();
        next_clause[literal] = Literal {
            positive: target_literal.positive,
            atom: next_atom,
        };
        if clause_term_depth(&next_clause) <= limits.max_term_depth
            && !results.iter().any(|seen| seen.clause == next_clause)
        {
            let certificate = if retain_certificate {
                let mut unifier: Vec<_> = substitution
                    .iter()
                    .map(|(variable, term)| {
                        Ok((*variable, instance(term, &substitution, fuel, 0)?))
                    })
                    .collect::<Result<_, String>>()?;
                unifier.sort_by_key(|(variable, _)| *variable);
                Some(DemodulationCertificate {
                    target: current.to_vec(),
                    equality: equality.to_vec(),
                    conclusion: next_clause.clone(),
                    equality_freshening: equality_freshening.clone(),
                    unifier,
                    target_literal_index: literal,
                    target_argument_slot: *slot,
                    raw_target_path: path.to_vec(),
                    fresh_target_path: path.to_vec(),
                    reversed,
                })
            } else {
                None
            };
            results.push(RecordedDemodRewrite {
                clause: next_clause,
                certificate,
            });
        }
    }
    Ok(results)
}

// Preserve the historical recorded-trace search first so already-supported
// paths and their exact ordering are unchanged.
fn find_recorded_demod_chain_breadth_first(
    target: &[Literal],
    parent_indices: &[usize],
    nodes: &[WireNode],
    definition_ancestry: (&HashSet<usize>, &HashSet<usize>),
    goal: &[Literal],
    steps: &[mrs_tptp::proover::DemodStepRef],
    limits: VerificationLimits,
) -> Result<Option<Vec<DemodStepInfo>>, String> {
    let (definition_nodes, synthetic_definition_nodes) = definition_ancestry;
    let mut fuel = limits.max_comparison_steps.min(200_000);
    let mut states = vec![(target.to_vec(), Vec::<DemodStepInfo>::new())];
    for step in steps {
        if step.rule_parent == 0 || step.rule_parent >= parent_indices.len() {
            return Ok(None);
        }
        let equality_parent = parent_indices[step.rule_parent];
        let equality = &nodes[equality_parent].clause;
        if (definition_nodes.contains(&equality_parent)
            || synthetic_definition_nodes.contains(&equality_parent))
            && matches!(
                equality.as_slice(),
                [Literal {
                    positive: true,
                    atom: Atom::Eq(left, right),
                }] if left == right
            )
        {
            continue;
        }
        let mut next_states = Vec::new();
        for (current, chain) in states {
            for rewrite in recorded_demod_rewrites_at(
                &current,
                equality,
                step.literal,
                &step.term_path,
                true,
                limits,
                &mut fuel,
            )? {
                let intermediate = rewrite.clause;
                let certificate = rewrite.certificate;
                let mut next_chain = chain.clone();
                next_chain.push(DemodStepInfo {
                    eq_parent_idx: equality_parent,
                    intermediate_clause: intermediate.clone(),
                    certificate,
                });
                if !next_states
                    .iter()
                    .any(|(seen, seen_chain)| seen == &intermediate && seen_chain == &next_chain)
                {
                    next_states.push((intermediate, next_chain));
                }
                if next_states.len() > limits.max_rewrite_states {
                    return Ok(None);
                }
            }
        }
        if next_states.is_empty() {
            return Ok(None);
        }
        states = next_states;
    }
    Ok(states.into_iter().find_map(|(conclusion, chain)| {
        (!chain.is_empty() && clause_matches_bridge_normalization(&conclusion, goal, limits))
            .then_some(chain)
    }))
}

// A fallback for exact long traces whose two rewrite orientations make the
// legacy frontier multiply until it exhausts shared fuel. Search order and the
// narrow beam are trusted host work; every retained transition carries an exact
// Demodulation certificate that the compiled checker independently replays.
fn find_ranked_recorded_demod_chain(
    target: &[Literal],
    parent_indices: &[usize],
    nodes: &[WireNode],
    definition_ancestry: (&HashSet<usize>, &HashSet<usize>),
    goal: &[Literal],
    steps: &[mrs_tptp::proover::DemodStepRef],
    limits: VerificationLimits,
) -> Result<Option<Vec<DemodStepInfo>>, String> {
    let (definition_nodes, synthetic_definition_nodes) = definition_ancestry;
    let max_states = limits
        .max_rewrite_states
        .min(MAX_RECORDED_DEMOD_BEAM_STATES);
    if max_states == 0 {
        return Ok(None);
    }
    let commutative = HashSet::new();
    let associative = HashSet::new();
    let mut remaining_work = limits
        .max_comparison_steps
        .saturating_mul(4)
        .saturating_mul(steps.len())
        .min(MAX_RECORDED_DEMOD_TOTAL_WORK);
    let mut states = vec![(target.to_vec(), Vec::<DemodStepInfo>::new())];
    for step in steps {
        if step.rule_parent == 0 || step.rule_parent >= parent_indices.len() {
            return Ok(None);
        }
        let equality_parent = parent_indices[step.rule_parent];
        let equality = &nodes[equality_parent].clause;
        if (definition_nodes.contains(&equality_parent)
            || synthetic_definition_nodes.contains(&equality_parent))
            && matches!(
                equality.as_slice(),
                [Literal {
                    positive: true,
                    atom: Atom::Eq(left, right),
                }] if left == right
            )
        {
            continue;
        }
        if remaining_work == 0 {
            return Ok(None);
        }
        let step_work = remaining_work.min(MAX_RECORDED_DEMOD_STEP_WORK);
        let mut fuel = step_work;
        let mut next_states = Vec::new();
        for (current, chain) in states {
            for rewrite in recorded_demod_rewrites_at(
                &current,
                equality,
                step.literal,
                &step.term_path,
                true,
                limits,
                &mut fuel,
            )? {
                let intermediate = rewrite.clause;
                let certificate = rewrite.certificate;
                let mut next_chain = chain.clone();
                next_chain.push(DemodStepInfo {
                    eq_parent_idx: equality_parent,
                    intermediate_clause: intermediate.clone(),
                    certificate,
                });
                if !next_states
                    .iter()
                    .any(|(seen, seen_chain)| seen == &intermediate && seen_chain == &next_chain)
                {
                    next_states.push((intermediate, next_chain));
                }
            }
        }
        if next_states.is_empty() {
            return Ok(None);
        }
        remaining_work = remaining_work.saturating_sub(step_work - fuel);
        next_states.sort_by_key(|(clause, _)| {
            (
                ac_clause_shape_distance(clause, goal, &commutative, &associative),
                clause
                    .iter()
                    .map(|literal| atom_term_size(&literal.atom))
                    .sum::<usize>(),
            )
        });
        next_states.truncate(max_states);
        states = next_states;
    }
    Ok(states.into_iter().find_map(|(conclusion, chain)| {
        (!chain.is_empty() && clause_matches_bridge_normalization(&conclusion, goal, limits))
            .then_some(chain)
    }))
}

fn find_recorded_demod_chain(
    target: &[Literal],
    parent_indices: &[usize],
    nodes: &[WireNode],
    definition_ancestry: (&HashSet<usize>, &HashSet<usize>),
    goal: &[Literal],
    steps: &[mrs_tptp::proover::DemodStepRef],
    limits: VerificationLimits,
) -> Result<Option<Vec<DemodStepInfo>>, String> {
    if steps.is_empty() || steps.len() > limits.max_equivalence_steps {
        return Ok(None);
    }
    // Keep the established path first. The ranked fallback changes discovery
    // only after the legacy exact search failed or made no goal-reaching choice.
    let original = find_recorded_demod_chain_breadth_first(
        target,
        parent_indices,
        nodes,
        definition_ancestry,
        goal,
        steps,
        limits,
    );
    if matches!(original, Ok(Some(_))) {
        return original;
    }
    find_ranked_recorded_demod_chain(
        target,
        parent_indices,
        nodes,
        definition_ancestry,
        goal,
        steps,
        limits,
    )
}

fn find_demod_chain(
    target: &[Literal],
    equalities: &[(usize, &[Literal])],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<(Vec<DemodStepInfo>, Vec<EqualityResolutionCertificate>)> {
    if target.len() < goal.len() {
        return None;
    }
    if equalities.is_empty()
        && let Some(eq_res) = reduce_via_equality_resolution(target, goal, limits)
    {
        return Some((Vec::new(), eq_res));
    }
    let max_depth = limits.max_rewrite_steps.min(6);
    let max_states = limits.max_rewrite_states.min(128);
    if max_states == 0 {
        return None;
    }
    let mut fuel = limits.max_comparison_steps.min(50_000);
    let mut queue = std::collections::VecDeque::new();
    let mut visited: Vec<Vec<Literal>> = Vec::new();

    queue.push_back((target.to_vec(), Vec::<DemodStepInfo>::new()));
    visited.push(target.to_vec());

    while let Some((curr, chain)) = queue.pop_front() {
        if chain.len() >= max_depth {
            continue;
        }
        for (eq_idx, eq_clause) in equalities {
            for next_clause in find_demod_rewrites(&curr, eq_clause, limits, &mut fuel).ok()? {
                let mut full_chain = chain.clone();
                full_chain.push(DemodStepInfo {
                    eq_parent_idx: *eq_idx,
                    intermediate_clause: next_clause.clone(),
                    certificate: None,
                });
                if equalities
                    .iter()
                    .all(|(idx, _)| full_chain.iter().any(|s| s.eq_parent_idx == *idx))
                    && let Some(eq_res) = reduce_via_equality_resolution(&next_clause, goal, limits)
                {
                    return Some((full_chain, eq_res));
                }
                if visited.len() < max_states && !visited.contains(&next_clause) {
                    visited.push(next_clause.clone());
                    queue.push_back((next_clause, full_chain));
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod identity_hygiene_tests;

#[cfg(test)]
mod demod_chain_tests {
    use super::*;

    #[test]
    fn chain_search_respects_shared_work_and_rewrite_limits() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let p = symbols.intern("p");
        let equality = vec![Literal {
            positive: true,
            atom: Atom::Eq(a.clone(), b.clone()),
        }];
        let target = vec![Literal {
            positive: true,
            atom: Atom::Pred(p, vec![a.clone(), a]),
        }];
        let goal = vec![Literal {
            positive: true,
            atom: Atom::Pred(p, vec![b.clone(), b]),
        }];
        let limits = VerificationLimits::default();
        let (chain, eq_res) = find_demod_chain(&target, &[(1, &equality)], &goal, limits).unwrap();
        assert_eq!(chain.len(), 2);
        assert!(eq_res.is_empty());
        for bounded in [
            VerificationLimits {
                max_comparison_steps: 0,
                ..limits
            },
            VerificationLimits {
                max_rewrite_steps: 1,
                ..limits
            },
            VerificationLimits {
                max_rewrite_states: 0,
                ..limits
            },
        ] {
            assert!(find_demod_chain(&target, &[(1, &equality)], &goal, bounded).is_none());
        }
        let mut fuel = 0;
        assert!(find_demod_rewrites(&target, &equality, limits, &mut fuel).is_err());
    }

    #[test]
    fn chain_search_handles_equality_normalization_to_empty_clause() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let equality = vec![Literal {
            positive: true,
            atom: Atom::Eq(a.clone(), b.clone()),
        }];
        let target = vec![Literal {
            positive: false,
            atom: Atom::Eq(a.clone(), b.clone()),
        }];
        let goal = vec![];
        let limits = VerificationLimits::default();
        let (chain, eq_res) = find_demod_chain(&target, &[(1, &equality)], &goal, limits).unwrap();
        assert_eq!(chain.len(), 1);
        assert_eq!(eq_res.len(), 1);
    }

    #[test]
    fn rewrite_discovery_does_not_specialize_target_variables() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let equality = vec![Literal {
            positive: true,
            atom: Atom::Eq(a, b),
        }];
        let target = vec![Literal {
            positive: true,
            atom: Atom::Pred(symbols.intern("p"), vec![Term::Var(0), Term::Var(0)]),
        }];
        let mut fuel = 1000;
        assert!(
            find_demod_rewrites(&target, &equality, VerificationLimits::default(), &mut fuel)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn recorded_reflexive_demodulation_replays_as_a_checked_noop() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(start,axiom,p(f(a))). cnf(id,axiom,a=a). \
             cnf(rule,axiom,f(X)=g(X)). cnf(neg,axiom,~p(g(a))).",
        )
        .unwrap();
        let proof_text = "cnf(start,axiom,p(f(a)),file('input',start)).
            cnf(id,axiom,a=a,file('input',id)).
            cnf(rule,axiom,f(X)=g(X),file('input',rule)).
            cnf(neg,axiom,~p(g(a)),file('input',neg)).
            cnf(step,plain,p(g(a)),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0,0]),rule(2,0,[0]))],[start,id,rule])).
            cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
        let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
        let limits = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), limits).unwrap();
        assert_eq!(
            node_count, 7,
            "reflexive trace step is an exact checked edge"
        );

        let forged = proof_text.replace("rule(1,0,[0,0])", "rule(1,0,[1,0])");
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let error = dag_request(&problem, &proof, Some("input"), limits).unwrap_err();
        assert!(error.contains("no supported demodulation chain"), "{error}");
    }

    #[test]
    fn expanded_demodulation_cannot_drop_a_cited_parent() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(t,axiom,p(a)). cnf(e,axiom,a=b). cnf(x,axiom,c=d). cnf(n,axiom,~p(b)).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "cnf(t,axiom,p(a),file('input',t)).
            cnf(e,axiom,a=b,file('input',e)). cnf(x,axiom,c=d,file('input',x)).
            cnf(n,axiom,~p(b),file('input',n)).
            cnf(d,plain,p(b),inference(demodulation,[status(thm)],[t,e,x])).
            cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,n])).",
        )
        .unwrap();
        assert!(
            dag_request(
                &problem,
                &proof,
                Some("input"),
                VerificationLimits::default()
            )
            .is_err()
        );
    }

    #[test]
    fn recorded_demodulation_breadth_first_retains_step_certificates_and_avoids_search() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(start,axiom,p(f(g(a)))). cnf(r1,axiom,g(a)=b). \
             cnf(r2,axiom,f(b)=c). cnf(neg,axiom,~p(c)).",
        )
        .unwrap();
        let proof_text = "cnf(start,axiom,p(f(g(a))),file('input',start)).
            cnf(r1,axiom,g(a)=b,file('input',r1)).
            cnf(r2,axiom,f(b)=c,file('input',r2)).
            cnf(neg,axiom,~p(c),file('input',neg)).
            cnf(step,plain,p(c),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0,0]),rule(2,0,[0]))],[start,r1,r2])).
            cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
        let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
        let limits = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), limits).unwrap();
        assert_eq!(
            node_count, 7,
            "multi-step recorded demodulation DAG request"
        );
    }

    #[test]
    fn demodulation_step_certificate_rejects_tampered_retained_certificate() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let c = Term::App(symbols.intern("c"), vec![]);
        let target = vec![Literal {
            positive: true,
            atom: Atom::Pred(symbols.intern("p"), vec![a.clone()]),
        }];
        let equality = vec![Literal {
            positive: true,
            atom: Atom::Eq(a.clone(), b.clone()),
        }];
        let conclusion = vec![Literal {
            positive: true,
            atom: Atom::Pred(symbols.intern("p"), vec![b.clone()]),
        }];
        let wrong_conclusion = vec![Literal {
            positive: true,
            atom: Atom::Pred(symbols.intern("p"), vec![c.clone()]),
        }];
        let valid_cert = demodulation_certificate(
            &target,
            &equality,
            &conclusion,
            VerificationLimits::default(),
        )
        .unwrap();
        let step = DemodStepInfo {
            eq_parent_idx: 1,
            intermediate_clause: conclusion.clone(),
            certificate: Some(valid_cert.clone()),
        };
        assert!(
            demodulation_step_certificate(
                &step,
                &target,
                &equality,
                &conclusion,
                VerificationLimits::default()
            )
            .is_ok()
        );
        let tampered_step = DemodStepInfo {
            eq_parent_idx: 1,
            intermediate_clause: wrong_conclusion.clone(),
            certificate: Some(valid_cert),
        };
        let err = demodulation_step_certificate(
            &tampered_step,
            &target,
            &equality,
            &wrong_conclusion,
            VerificationLimits::default(),
        )
        .unwrap_err();
        assert!(
            err.contains("recorded demodulation certificate does not match its replayed step"),
            "{err}"
        );
    }
}

#[cfg(test)]
mod resolution_chain_tests {
    use super::*;

    #[test]
    fn exact_resolution_chain_derives_goal_in_steps() {
        let mut symbols = SymbolTable::new();
        let p = Atom::Pred(symbols.intern("p"), vec![]);
        let q = Atom::Pred(symbols.intern("q"), vec![]);
        let r = Atom::Pred(symbols.intern("r"), vec![]);

        // Node 0: ~p | ~q | r
        let n0 = WireNode {
            clause: vec![
                Literal {
                    positive: false,
                    atom: p.clone(),
                },
                Literal {
                    positive: false,
                    atom: q.clone(),
                },
                Literal {
                    positive: true,
                    atom: r.clone(),
                },
            ],
            parents: vec![],
            kind: Kind::Input,
        };
        // Node 1: p
        let n1 = WireNode {
            clause: vec![Literal {
                positive: true,
                atom: p.clone(),
            }],
            parents: vec![],
            kind: Kind::Input,
        };
        // Node 2: q
        let n2 = WireNode {
            clause: vec![Literal {
                positive: true,
                atom: q.clone(),
            }],
            parents: vec![],
            kind: Kind::Input,
        };
        let nodes = vec![n0, n1, n2];
        let parents = vec![0, 1, 2];
        let goal = vec![Literal {
            positive: true,
            atom: r.clone(),
        }];
        let limits = VerificationLimits::default();

        let chain = find_resolution_chain(&parents, &nodes, &goal, limits);
        assert!(chain.is_some());
        let steps = chain.unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps.last().unwrap().conclusion, goal);

        // Forged goal is rejected
        let forged = vec![Literal {
            positive: true,
            atom: p,
        }];
        assert!(find_resolution_chain(&parents, &nodes, &forged, limits).is_none());
    }

    #[test]
    fn first_order_resolution_chain_derives_horn_conclusion() {
        let mut symbols = SymbolTable::new();
        let p_sym = symbols.intern("p");
        let q_sym = symbols.intern("q");
        let r_sym = symbols.intern("r");
        let a = Term::App(symbols.intern("a"), vec![]);
        let x = Term::Var(1);

        // Node 0: ~p(X) | q(X)
        let n0 = WireNode {
            clause: vec![
                Literal {
                    positive: false,
                    atom: Atom::Pred(p_sym, vec![x.clone()]),
                },
                Literal {
                    positive: true,
                    atom: Atom::Pred(q_sym, vec![x.clone()]),
                },
            ],
            parents: vec![],
            kind: Kind::Input,
        };
        // Node 1: ~q(X) | r(X)
        let n1 = WireNode {
            clause: vec![
                Literal {
                    positive: false,
                    atom: Atom::Pred(q_sym, vec![x.clone()]),
                },
                Literal {
                    positive: true,
                    atom: Atom::Pred(r_sym, vec![x.clone()]),
                },
            ],
            parents: vec![],
            kind: Kind::Input,
        };
        // Node 2: p(a)
        let n2 = WireNode {
            clause: vec![Literal {
                positive: true,
                atom: Atom::Pred(p_sym, vec![a.clone()]),
            }],
            parents: vec![],
            kind: Kind::Input,
        };
        let nodes = vec![n0, n1, n2];
        let parents = vec![0, 1, 2];
        let goal = vec![Literal {
            positive: true,
            atom: Atom::Pred(r_sym, vec![a]),
        }];
        let limits = VerificationLimits::default();

        let chain = find_resolution_chain(&parents, &nodes, &goal, limits);
        assert!(chain.is_some());
        let steps = chain.unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps.last().unwrap().conclusion, goal);
    }

    #[test]
    fn multi_step_resolution_chain_accepts_alpha_renamed_goal_variables() {
        let mut symbols = SymbolTable::new();
        let p_sym = symbols.intern("p");
        let q_sym = symbols.intern("q");
        let r_sym = symbols.intern("r");
        let x = Term::Var(1);
        let y = Term::Var(2);
        let z = Term::Var(3);
        let nodes = vec![
            WireNode {
                clause: vec![
                    Literal {
                        positive: false,
                        atom: Atom::Pred(p_sym, vec![x.clone()]),
                    },
                    Literal {
                        positive: true,
                        atom: Atom::Pred(q_sym, vec![x]),
                    },
                ],
                parents: vec![],
                kind: Kind::Input,
            },
            WireNode {
                clause: vec![
                    Literal {
                        positive: false,
                        atom: Atom::Pred(q_sym, vec![y.clone()]),
                    },
                    Literal {
                        positive: true,
                        atom: Atom::Pred(r_sym, vec![y]),
                    },
                ],
                parents: vec![],
                kind: Kind::Input,
            },
            WireNode {
                clause: vec![Literal {
                    positive: true,
                    atom: Atom::Pred(p_sym, vec![z.clone()]),
                }],
                parents: vec![],
                kind: Kind::Input,
            },
        ];
        let goal = vec![Literal {
            positive: true,
            atom: Atom::Pred(r_sym, vec![Term::Var(4)]),
        }];
        let chain = find_resolution_chain(&[0, 1, 2], &nodes, &goal, VerificationLimits::default())
            .expect("multi-step first-order chain with alpha-renamed goal");
        assert_eq!(chain.len(), 2);
        assert!(clauses_alpha_equiv(
            &chain.last().unwrap().conclusion,
            &goal
        ));
    }

    #[test]
    fn resolution_accepts_symmetric_equality_pivots() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let p = symbols.intern("p");
        let left = vec![
            Literal {
                positive: true,
                atom: Atom::Eq(a.clone(), b.clone()),
            },
            Literal {
                positive: true,
                atom: Atom::Pred(p, vec![]),
            },
        ];
        let right = vec![Literal {
            positive: false,
            atom: Atom::Eq(b.clone(), a.clone()),
        }];
        let goal = vec![Literal {
            positive: true,
            atom: Atom::Pred(p, vec![]),
        }];
        let nodes = vec![
            WireNode {
                clause: left,
                parents: vec![],
                kind: Kind::Input,
            },
            WireNode {
                clause: right,
                parents: vec![],
                kind: Kind::Input,
            },
        ];
        let chain = find_resolution_chain(&[0, 1], &nodes, &goal, VerificationLimits::default())
            .expect("symmetric exact equality resolution");
        assert_eq!(chain.len(), 1);
        assert!(matches!(chain[0].kind, Kind::Resolution(_, _)));
        assert_eq!(chain[0].conclusion, goal);
    }

    #[test]
    fn first_order_resolution_accepts_symmetric_equality_pivots() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let f = symbols.intern("f");
        let p = symbols.intern("p");
        let x = Term::Var(1);
        let left = vec![
            Literal {
                positive: true,
                atom: Atom::Eq(Term::App(f, vec![x.clone()]), a.clone()),
            },
            Literal {
                positive: true,
                atom: Atom::Pred(p, vec![x.clone()]),
            },
        ];
        let right = vec![Literal {
            positive: false,
            atom: Atom::Eq(a.clone(), Term::App(f, vec![a.clone()])),
        }];
        let goal = vec![Literal {
            positive: true,
            atom: Atom::Pred(p, vec![a]),
        }];
        let nodes = vec![
            WireNode {
                clause: left,
                parents: vec![],
                kind: Kind::Input,
            },
            WireNode {
                clause: right,
                parents: vec![],
                kind: Kind::Input,
            },
        ];
        let chain = find_resolution_chain(&[0, 1], &nodes, &goal, VerificationLimits::default())
            .expect("symmetric first-order equality resolution");
        assert_eq!(chain.len(), 1);
        assert!(matches!(chain[0].kind, Kind::FirstOrderResolution(_)));
        assert_eq!(chain[0].conclusion, goal);
    }

    #[test]
    fn resolvent_enumeration_keeps_first_order_pivots_after_exact_matches() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let a = Term::App(symbols.intern("a"), vec![]);
        let left = vec![
            Literal {
                positive: true,
                atom: Atom::Pred(p, vec![a.clone()]),
            },
            Literal {
                positive: true,
                atom: Atom::Pred(q, vec![Term::Var(1)]),
            },
        ];
        let right = vec![
            Literal {
                positive: false,
                atom: Atom::Pred(p, vec![a.clone()]),
            },
            Literal {
                positive: false,
                atom: Atom::Pred(q, vec![a.clone()]),
            },
        ];
        let goal = vec![
            Literal {
                positive: true,
                atom: Atom::Pred(p, vec![a]),
            },
            Literal {
                positive: false,
                atom: Atom::Pred(p, vec![Term::App(symbols.intern("a"), vec![])]),
            },
        ];
        let mut fuel = 10_000;
        let resolvents = find_all_resolvents(
            &left,
            &right,
            ChainParent::Original(0),
            ChainParent::Original(1),
            &mut fuel,
        );
        assert!(resolvents.iter().any(|step| {
            matches!(step.kind, Kind::FirstOrderResolution(_)) && step.conclusion == goal
        }));
    }

    #[test]
    fn compact_resolution_chain_drops_unused_steps_and_remaps_parents() {
        let clause = vec![Literal {
            positive: true,
            atom: Atom::Pred(SymbolTable::new().intern("p"), vec![]),
        }];
        let steps = vec![
            ChainStep {
                kind: Kind::Resolution(0, 0),
                left: ChainParent::Original(0),
                right: ChainParent::Original(1),
                conclusion: clause.clone(),
            },
            ChainStep {
                kind: Kind::Resolution(0, 0),
                left: ChainParent::Step(0),
                right: ChainParent::Original(2),
                conclusion: clause.clone(),
            },
            ChainStep {
                kind: Kind::Resolution(0, 0),
                left: ChainParent::Step(0),
                right: ChainParent::Original(3),
                conclusion: clause,
            },
        ];
        let compacted = compact_resolution_chain(steps).expect("valid resolution chain");
        assert_eq!(compacted.len(), 2);
        assert_eq!(compacted[0].left, ChainParent::Original(0));
        assert_eq!(compacted[1].left, ChainParent::Step(0));
    }

    #[test]
    fn equality_factoring_with_symmetry_flips_second_equality() {
        let mut symbols = SymbolTable::new();
        let a = Term::App(symbols.intern("a"), vec![]);
        let b = Term::App(symbols.intern("b"), vec![]);
        let c = Term::App(symbols.intern("c"), vec![]);
        // Parent: a = b | c = a  (note: c = a has 'a' on the right, so direct equality factoring fails)
        let parent = vec![
            Literal {
                positive: true,
                atom: Atom::Eq(a.clone(), b.clone()),
            },
            Literal {
                positive: true,
                atom: Atom::Eq(c.clone(), a.clone()),
            },
        ];
        // After symmetry on 2nd literal: a = b | a = c
        // Equality factoring gives: a = b | b != c
        let goal = vec![
            Literal {
                positive: true,
                atom: Atom::Eq(a, b.clone()),
            },
            Literal {
                positive: false,
                atom: Atom::Eq(b, c),
            },
        ];
        let limits = VerificationLimits::default();
        // Direct fails:
        assert!(equality_factoring_certificate(&parent, &goal, limits).is_err());
        // With symmetry succeeds:
        let res = equality_factoring_with_symmetry(&parent, &goal, limits);
        assert!(res.is_some());
        let (symm_steps, cert) = res.unwrap();
        assert_eq!(symm_steps.len(), 1);
        assert_eq!(cert.conclusion, goal);
    }
}

type FreshInstantiation = (
    Vec<Literal>,
    Option<(Vec<(VarId, VarId)>, Vec<usize>, Vec<usize>)>,
    InstantiationCertificate,
);

fn fresh_instantiation_plan(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<FreshInstantiation>, String> {
    let mut next = max_var_clause(parent)
        .max(max_var_clause(goal))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh, _) = freshen(parent, &mut next)?;
    let c = match instantiation_certificate(&fresh, goal, limits) {
        Ok(c) => c,
        Err(_) => return Ok(None),
    };
    if fresh == parent {
        return Ok(Some((fresh, None, c)));
    }
    let mut fuel = limits.max_comparison_steps;
    let Some(witness) = alpha_permutation_witness_with_fuel(parent, &fresh, &mut fuel)? else {
        return Err("fresh instantiation parent has no checked alpha witness".into());
    };
    Ok(Some((fresh, Some(witness), c)))
}

fn instantiation_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<InstantiationCertificate, String> {
    if parent.len() != goal.len() {
        return Err("instantiate parent and conclusion literal count mismatch".into());
    }
    let mut subst = HashMap::new();
    let mut fuel = limits.max_comparison_steps.min(200_000);
    for (p, g) in parent.iter().zip(goal.iter()) {
        if p.positive != g.positive {
            return Err("instantiate literal polarity mismatch".into());
        }
        consume_search_fuel(&mut fuel)?;
        if !bounded_unify_atoms_into(&p.atom, &g.atom, &mut subst, &mut fuel)? {
            return Err("instantiate atoms do not match under substitution".into());
        }
    }
    let expected: Vec<_> = parent
        .iter()
        .map(|literal| instantiate(literal, &subst, &mut fuel))
        .collect::<Result<_, _>>()?;
    if expected != goal {
        return Err("instantiate conclusion mismatch".into());
    }
    let mut substitution: Vec<_> = subst
        .iter()
        .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
        .collect::<Result<_, String>>()?;
    substitution.sort_by_key(|(v, _)| *v);
    Ok(InstantiationCertificate {
        parent: parent.to_vec(),
        substitution,
        conclusion: goal.to_vec(),
    })
}

fn goal_guided_condensation_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<CondensationCertificate>, String> {
    #[derive(Clone)]
    struct State {
        substitution: HashMap<VarId, Term>,
        inclusions: Vec<usize>,
        covered: Vec<bool>,
    }

    if parent.len() > 64 || goal.len() > 64 || goal.is_empty() || goal.len() > parent.len() {
        return Ok(None);
    }
    // Search is host-side witness discovery only. The result is replayed as a
    // verified Condensation node with the complete substitution and one goal
    // inclusion per parent literal, never as a trusted clause transport.
    let mut order: Vec<_> = (0..parent.len()).collect();
    order.sort_by_key(|parent_index| {
        goal.iter()
            .filter(|goal_literal| {
                parent[*parent_index].positive == goal_literal.positive
                    && match (&parent[*parent_index].atom, &goal_literal.atom) {
                        (
                            Atom::Pred(left_symbol, left_args),
                            Atom::Pred(right_symbol, right_args),
                        ) => left_symbol == right_symbol && left_args.len() == right_args.len(),
                        (Atom::Eq(_, _), Atom::Eq(_, _)) => true,
                        _ => false,
                    }
            })
            .count()
    });
    let mut fuel = limits.max_comparison_steps.min(200_000);
    let mut states = vec![State {
        substitution: HashMap::new(),
        inclusions: vec![usize::MAX; parent.len()],
        covered: vec![false; goal.len()],
    }];
    for (position, parent_index) in order.iter().copied().enumerate() {
        let parent_literal = &parent[parent_index];
        let mut next = Vec::new();
        for state in states {
            for (goal_index, goal_literal) in goal.iter().enumerate() {
                if parent_literal.positive != goal_literal.positive {
                    continue;
                }
                let mut substitution = state.substitution.clone();
                if consume_search_fuel(&mut fuel).is_err() {
                    return Ok(None);
                }
                let Ok(matched) = bounded_match_atoms_into(
                    &parent_literal.atom,
                    &goal_literal.atom,
                    &mut substitution,
                    &mut fuel,
                ) else {
                    continue;
                };
                if !matched {
                    continue;
                }
                let mut covered = state.covered.clone();
                covered[goal_index] = true;
                let remaining = parent.len() - position - 1;
                if remaining < covered.iter().filter(|covered| !**covered).count() {
                    continue;
                }
                let mut inclusions = state.inclusions.clone();
                inclusions[parent_index] = goal_index;
                let candidate = State {
                    substitution,
                    inclusions,
                    covered,
                };
                if !next.iter().any(|known: &State| {
                    known.substitution == candidate.substitution
                        && known.inclusions == candidate.inclusions
                        && known.covered == candidate.covered
                }) {
                    next.push(candidate);
                    // The comparison-fuel bound limits work, while this
                    // independent frontier cap keeps hostile clauses from
                    // retaining a large set of cloned substitutions.
                    if next.len() > 4_096 {
                        return Ok(None);
                    }
                }
            }
        }
        states = next;
        if states.is_empty() {
            return Ok(None);
        }
    }
    for state in states {
        if !state.covered.iter().all(|covered| *covered) || state.inclusions.contains(&usize::MAX) {
            continue;
        }
        let mut substitution = Vec::new();
        let mut resolved = true;
        for (variable, term) in &state.substitution {
            match instance(term, &state.substitution, &mut fuel, 0) {
                Ok(term) => substitution.push((*variable, term)),
                Err(_) => {
                    resolved = false;
                    break;
                }
            }
        }
        if !resolved {
            continue;
        }
        let normalized: HashMap<VarId, Term> = substitution.iter().cloned().collect();
        let mut valid = true;
        for (parent_literal, goal_index) in parent.iter().zip(&state.inclusions) {
            match instantiate(parent_literal, &normalized, &mut fuel) {
                Ok(instantiated) if instantiated == goal[*goal_index] => {}
                _ => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid {
            continue;
        }
        substitution.sort_by_key(|(variable, _)| *variable);
        return Ok(Some(CondensationCertificate {
            parent: parent.to_vec(),
            substitution,
            inclusions: state.inclusions,
            conclusion: goal.to_vec(),
        }));
    }
    Ok(None)
}

fn fresh_condensation_plan(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<(CondensationCertificate, Vec<Literal>)>, String> {
    let mut next = max_var_clause(parent)
        .max(max_var_clause(goal))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    // A proof clause's variables can collide numerically with its parent's.
    // Reassign the goal before witness discovery, then the surrounding node
    // normalization elaborates the checked alpha-permutation edge back to the
    // exact proof conclusion.
    let (fresh_goal, _) = freshen(goal, &mut next)?;
    let Ok(certificate) = condensation_certificate(parent, &fresh_goal, limits) else {
        return Ok(None);
    };
    let mut fuel = limits.max_comparison_steps;
    let Some(_) = alpha_permutation_witness_with_fuel(&fresh_goal, goal, &mut fuel)? else {
        return Err("fresh condensation conclusion has no checked alpha witness".into());
    };
    Ok(Some((certificate, fresh_goal)))
}

fn condensation_certificate(
    parent: &[Literal],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Result<CondensationCertificate, String> {
    if parent.is_empty() || goal.is_empty() {
        return Err("condensation parent or conclusion is empty".into());
    }
    if goal.len() > parent.len() {
        return Err("condensation conclusion larger than parent".into());
    }
    if let Some(certificate) = goal_guided_condensation_certificate(parent, goal, limits)? {
        return Ok(certificate);
    }

    let mut fuel = limits.max_comparison_steps.min(200_000);

    let mut candidate_substs = vec![HashMap::new()];

    for i in 0..parent.len() {
        for j in (i + 1)..parent.len() {
            if parent[i].positive != parent[j].positive {
                continue;
            }
            let mut subst = HashMap::new();
            if bounded_unify_atoms_into(&parent[i].atom, &parent[j].atom, &mut subst, &mut fuel)
                .unwrap_or(false)
                && !candidate_substs.iter().any(|c| c == &subst)
            {
                candidate_substs.push(subst);
            }
            if let (Atom::Eq(_, _), Atom::Eq(s2, t2)) = (&parent[i].atom, &parent[j].atom) {
                let mut subst_flip = HashMap::new();
                let flipped_atom = Atom::Eq(t2.clone(), s2.clone());
                if bounded_unify_atoms_into(
                    &parent[i].atom,
                    &flipped_atom,
                    &mut subst_flip,
                    &mut fuel,
                )
                .unwrap_or(false)
                    && !candidate_substs.iter().any(|c| c == &subst_flip)
                {
                    candidate_substs.push(subst_flip);
                }
            }
        }
    }

    for p in parent {
        for g in goal {
            if p.positive != g.positive {
                continue;
            }
            let mut subst = HashMap::new();
            if bounded_match_atoms_into(&p.atom, &g.atom, &mut subst, &mut fuel).unwrap_or(false)
                && !candidate_substs.iter().any(|c| c == &subst)
            {
                candidate_substs.push(subst);
            }
        }
    }

    let mut idx = 0;
    while idx < candidate_substs.len() && candidate_substs.len() < 64 {
        let current = candidate_substs[idx].clone();
        for p in parent {
            for g in goal {
                if p.positive != g.positive {
                    continue;
                }
                let mut extended = current.clone();
                if bounded_match_atoms_into(&p.atom, &g.atom, &mut extended, &mut fuel)
                    .unwrap_or(false)
                    && !candidate_substs.iter().any(|c| c == &extended)
                {
                    candidate_substs.push(extended);
                }
            }
        }
        idx += 1;
    }

    for candidate in candidate_substs {
        let mut ok = true;
        let mut inclusions = Vec::with_capacity(parent.len());
        for p_lit in parent {
            let Ok(inst_lit) = instantiate(p_lit, &candidate, &mut fuel) else {
                ok = false;
                break;
            };
            let mut found = None;
            for (g_idx, g_lit) in goal.iter().enumerate() {
                if inst_lit.positive == g_lit.positive && inst_lit.atom == g_lit.atom {
                    found = Some(g_idx);
                    break;
                }
            }
            if let Some(i) = found {
                inclusions.push(i);
            } else {
                ok = false;
                break;
            }
        }
        if ok && (0..goal.len()).all(|g| inclusions.contains(&g)) {
            let mut substitution: Vec<_> = candidate
                .iter()
                .map(|(v, t)| Ok((*v, instance(t, &candidate, &mut fuel, 0)?)))
                .collect::<Result<_, String>>()?;
            substitution.sort_by_key(|(v, _)| *v);
            return Ok(CondensationCertificate {
                parent: parent.to_vec(),
                substitution,
                inclusions,
                conclusion: goal.to_vec(),
            });
        }
    }

    Err("no supported condensation certificate".into())
}

pub(crate) fn supported_clause(
    symbols: &mut SymbolTable,
    formula: &AnnotatedFormula<'_>,
    limits: VerificationLimits,
) -> Result<Vec<Literal>, String> {
    supported_clause_versioned(symbols, formula, limits, WireVersion::V1)
}

fn supported_clause_versioned(
    symbols: &mut SymbolTable,
    formula: &AnnotatedFormula<'_>,
    limits: VerificationLimits,
    version: WireVersion,
) -> Result<Vec<Literal>, String> {
    if !formula.is_cnf() && !formula.is_fof() {
        return Err("only CNF clauses and restricted FOF clause proofs are supported".into());
    }
    fn term(
        t: &FOFTerm<'_>,
        symbols: &mut SymbolTable,
        vars: &mut HashMap<String, VarId>,
        bound_vars: Option<&HashSet<String>>,
        depth: usize,
        work: &mut usize,
        version: WireVersion,
    ) -> Result<Term, String> {
        *work = work.checked_sub(1).ok_or("syntax work ceiling")?;
        if depth >= 64 {
            return Err("term depth ceiling".into());
        }
        match t {
            FOFTerm::Variable(name) => {
                if bound_vars.is_some_and(|bound| !bound.contains(*name)) {
                    return Err("unbound FOF proof variable is unsupported".into());
                }
                let next = u32::try_from(vars.len()).map_err(|_| "variable ceiling")?;
                Ok(Term::Var(*vars.entry((*name).into()).or_insert(next)))
            }
            FOFTerm::Function(name, args) => {
                if version == WireVersion::V1 && args.len() > 2 {
                    return Err(
                        "unsupported interpreted, distinct-object, numeric or larger-arity term"
                            .into(),
                    );
                }
                Ok(Term::App(
                    symbols.intern(name.as_str()),
                    args.iter()
                        .map(|t| term(t, symbols, vars, bound_vars, depth + 1, work, version))
                        .collect::<Result<_, _>>()?,
                ))
            }
            _ => {
                Err("unsupported interpreted, distinct-object, numeric or larger-arity term".into())
            }
        }
    }
    let mut vars = HashMap::new();
    let mut work = limits.max_formula_nodes.min(100_000);
    let mut clause = Vec::new();
    match formula {
        AnnotatedFormula::CNF(f) => {
            let CNFStatement::Logical(body) = &f.formula;
            let mut body = body;
            let mut depth = 0;
            while let CNFFormula::Parens(inner) = body {
                depth += 1;
                if depth >= 64 {
                    return Err("clause parentheses depth ceiling".into());
                }
                body = inner;
            }
            let CNFFormula::Disjunction(literals) = body else {
                unreachable!()
            };
            if literals.len() > limits.max_clause_literals.min(64) {
                return Err("clause width ceiling".into());
            }
            for literal in literals {
                let (positive, atom) = match literal {
                    CNFLiteral::Positive(mrs_tptp::CNFAtomicFormula::False)
                        if literals.len() == 1 =>
                    {
                        continue;
                    }
                    CNFLiteral::Positive(mrs_tptp::CNFAtomicFormula::Plain(name, args))
                    | CNFLiteral::Negative(mrs_tptp::CNFAtomicFormula::Plain(name, args)) => {
                        if version == WireVersion::V1 && args.len() > 2 {
                            return Err("predicate arity ceiling".into());
                        }
                        (
                            matches!(literal, CNFLiteral::Positive(_)),
                            Atom::Pred(
                                symbols.intern(name.as_str()),
                                args.iter()
                                    .map(|t| {
                                        term(t, symbols, &mut vars, None, 0, &mut work, version)
                                    })
                                    .collect::<Result<_, _>>()?,
                            ),
                        )
                    }
                    CNFLiteral::Equality(a, b) | CNFLiteral::Inequality(a, b) => (
                        matches!(literal, CNFLiteral::Equality(_, _)),
                        Atom::Eq(
                            term(a, symbols, &mut vars, None, 0, &mut work, version)?,
                            term(b, symbols, &mut vars, None, 0, &mut work, version)?,
                        ),
                    ),
                    _ => {
                        return Err(
                            "unsupported CNF atom; no literal may be silently dropped".into()
                        );
                    }
                };
                clause.push(Literal { positive, atom });
            }
        }
        AnnotatedFormula::FOF(f) => {
            struct FofClauseLowering<'a> {
                symbols: &'a mut SymbolTable,
                vars: &'a mut HashMap<String, VarId>,
                bound_vars: &'a HashSet<String>,
                clause: &'a mut Vec<Literal>,
                work: &'a mut usize,
                literal_limit: usize,
                version: WireVersion,
            }

            impl FofClauseLowering<'_> {
                fn charge(&mut self) -> Result<(), String> {
                    *self.work = self.work.checked_sub(1).ok_or("syntax work ceiling")?;
                    Ok(())
                }

                fn push(&mut self, positive: bool, atom: Atom) -> Result<(), String> {
                    if self.clause.len() >= self.literal_limit {
                        return Err("clause width ceiling".into());
                    }
                    self.clause.push(Literal { positive, atom });
                    Ok(())
                }

                fn term(&mut self, value: &FOFTerm<'_>) -> Result<Term, String> {
                    term(
                        value,
                        self.symbols,
                        self.vars,
                        Some(self.bound_vars),
                        0,
                        self.work,
                        self.version,
                    )
                }

                fn append(
                    &mut self,
                    formula: &FOFFormula<'_>,
                    positive: bool,
                    depth: usize,
                ) -> Result<(), String> {
                    self.charge()?;
                    if depth >= 64 {
                        return Err("FOF clause depth ceiling".into());
                    }
                    match formula {
                        FOFFormula::Parens(inner) => self.append(inner, positive, depth + 1),
                        FOFFormula::Negation(inner) => self.append(inner, !positive, depth + 1),
                        FOFFormula::Binary {
                            left,
                            connective: BinaryConnective::Or,
                            right,
                        } if positive => {
                            self.append(left, true, depth + 1)?;
                            self.append(right, true, depth + 1)
                        }
                        FOFFormula::Atomic(FOFAtomicFormula::Plain(name, args)) => {
                            if self.version == WireVersion::V1 && args.len() > 2 {
                                return Err("predicate arity ceiling".into());
                            }
                            let predicate = self.symbols.intern(name.as_str());
                            let args = args
                                .iter()
                                .map(|arg| self.term(arg))
                                .collect::<Result<_, _>>()?;
                            self.push(positive, Atom::Pred(predicate, args))
                        }
                        FOFFormula::Equality(a, b) => {
                            let left = self.term(a)?;
                            let right = self.term(b)?;
                            self.push(positive, Atom::Eq(left, right))
                        }
                        FOFFormula::Inequality(a, b) => {
                            let left = self.term(a)?;
                            let right = self.term(b)?;
                            self.push(!positive, Atom::Eq(left, right))
                        }
                        FOFFormula::Atomic(FOFAtomicFormula::False) if positive => Ok(()),
                        FOFFormula::Atomic(FOFAtomicFormula::True) if !positive => Ok(()),
                        FOFFormula::Atomic(FOFAtomicFormula::True | FOFAtomicFormula::False) => {
                            Err("tautological FOF truth literal is unsupported".into())
                        }
                        _ => Err("FOF proof formula is not a restricted clause".into()),
                    }
                }
            }

            let FOFStatement::Logical(body) = &f.formula else {
                return Err("FOF sequents are unsupported clause proofs".into());
            };
            let mut body = body;
            let mut bound_vars = HashSet::new();
            let mut prefix_depth = 0;
            loop {
                work = work.checked_sub(1).ok_or("syntax work ceiling")?;
                if prefix_depth >= 64 {
                    return Err("FOF clause prefix depth ceiling".into());
                }
                match body {
                    FOFFormula::Parens(inner) => {
                        body = inner.as_ref();
                        prefix_depth += 1;
                    }
                    FOFFormula::Quantified {
                        quantifier: Quantifier::Forall,
                        variables,
                        formula,
                    } => {
                        for variable in variables {
                            let name = (*variable).to_owned();
                            if !bound_vars.insert(name.clone()) {
                                return Err("shadowed FOF clause variable is unsupported".into());
                            }
                            let id = u32::try_from(vars.len()).map_err(|_| "variable ceiling")?;
                            vars.insert(name, id);
                        }
                        body = formula.as_ref();
                        prefix_depth += 1;
                    }
                    FOFFormula::Quantified {
                        quantifier: Quantifier::Exists,
                        ..
                    } => return Err("existential FOF clauses are unsupported".into()),
                    _ => break,
                }
            }
            FofClauseLowering {
                symbols,
                vars: &mut vars,
                bound_vars: &bound_vars,
                clause: &mut clause,
                work: &mut work,
                literal_limit: limits.max_clause_literals.min(64),
                version,
            }
            .append(body, true, prefix_depth)?;
        }
        _ => unreachable!("dialect checked above"),
    }
    // Check all constructors before certificate discovery traverses them.
    Wire::with_version_and_ceiling(0, version, limits.max_wire_tokens).clause(&clause)?;
    Ok(clause)
}

fn clause_as_formula(clause: &[Literal]) -> Formula {
    if clause.is_empty() {
        return Formula::False;
    }
    Formula::or(
        clause
            .iter()
            .map(|literal| {
                let atom = Formula::atom(literal.atom.clone());
                if literal.positive {
                    atom
                } else {
                    Formula::neg(atom)
                }
            })
            .collect(),
    )
}

fn clause_alpha_permutation_match_with_fuel(
    left: &[Literal],
    right: &[Literal],
    fuel: &mut usize,
) -> Result<bool, String> {
    let (result, remaining) =
        cnf_alpha_equiv_with_budget(&clause_as_formula(left), &clause_as_formula(right), *fuel);
    *fuel = remaining;
    match result {
        MatchOutcome::Match => Ok(true),
        MatchOutcome::Differ => Ok(false),
        MatchOutcome::Undecided => Err("clause alpha/permutation comparison ceiling".into()),
    }
}

fn literal_permutation_witness_with_fuel(
    original: &[Literal],
    reordered: &[Literal],
    fuel: &mut usize,
) -> Result<Option<LiteralPermutationWitness>, String> {
    if original.len() != reordered.len() {
        return Ok(None);
    }
    if original.len() > 64 {
        return Err("literal permutation exceeds the wire width".into());
    }

    let mut used = vec![false; original.len()];
    let mut order = Vec::with_capacity(reordered.len());
    let mut inverse = vec![usize::MAX; original.len()];
    for (reordered_index, literal) in reordered.iter().enumerate() {
        let mut found = None;
        for (original_index, candidate) in original.iter().enumerate() {
            *fuel = (*fuel)
                .checked_sub(1)
                .ok_or("literal permutation comparison ceiling")?;
            if !used[original_index] && candidate == literal {
                found = Some(original_index);
                break;
            }
        }
        let Some(original_index) = found else {
            return Ok(None);
        };
        used[original_index] = true;
        order.push(original_index);
        inverse[original_index] = reordered_index;
    }
    Ok(Some((order, inverse)))
}

fn spend_alpha_match_fuel(fuel: &mut usize) -> Result<(), String> {
    *fuel = fuel
        .checked_sub(1)
        .ok_or("alpha/permutation comparison ceiling")?;
    Ok(())
}

fn match_alpha_term(
    left: &Term,
    right: &Term,
    state: &mut AlphaMatchState,
    fuel: &mut usize,
) -> Result<bool, String> {
    spend_alpha_match_fuel(fuel)?;
    match (left, right) {
        (Term::Var(left), Term::Var(right)) => {
            match (
                state.left_to_right.get(left),
                state.right_to_left.get(right),
            ) {
                (Some(mapped), Some(reverse)) => Ok(mapped == right && reverse == left),
                (None, None) => {
                    if state.left_to_right.len() >= MAX_ALPHA_RENAMING_SWAPS {
                        return Err("alpha-renaming variable limit exceeded".into());
                    }
                    state.left_to_right.insert(*left, *right);
                    state.right_to_left.insert(*right, *left);
                    Ok(true)
                }
                _ => Ok(false),
            }
        }
        (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) => {
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                return Ok(false);
            }
            for (left_arg, right_arg) in left_args.iter().zip(right_args) {
                if !match_alpha_term(left_arg, right_arg, state, fuel)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn match_alpha_atom(
    left: &Atom,
    right: &Atom,
    state: &mut AlphaMatchState,
    fuel: &mut usize,
) -> Result<bool, String> {
    spend_alpha_match_fuel(fuel)?;
    match (left, right) {
        (Atom::Pred(left_symbol, left_args), Atom::Pred(right_symbol, right_args)) => {
            if left_symbol != right_symbol || left_args.len() != right_args.len() {
                return Ok(false);
            }
            for (left_arg, right_arg) in left_args.iter().zip(right_args) {
                if !match_alpha_term(left_arg, right_arg, state, fuel)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        (Atom::Eq(left_a, left_b), Atom::Eq(right_a, right_b)) => {
            // Equality symmetry is a separate rule/normalization. Do not hide
            // an orientation change inside an alpha-renaming witness.
            Ok(match_alpha_term(left_a, right_a, state, fuel)?
                && match_alpha_term(left_b, right_b, state, fuel)?)
        }
        _ => Ok(false),
    }
}

fn match_alpha_literal(
    left: &Literal,
    right: &Literal,
    state: &mut AlphaMatchState,
    fuel: &mut usize,
) -> Result<bool, String> {
    spend_alpha_match_fuel(fuel)?;
    if left.positive != right.positive {
        return Ok(false);
    }
    match_alpha_atom(&left.atom, &right.atom, state, fuel)
}

#[allow(clippy::too_many_arguments)]
fn match_alpha_clause_permutation(
    left: &[Literal],
    right: &[Literal],
    index: usize,
    used: &mut [bool],
    state: &mut AlphaMatchState,
    order: &mut [usize],
    inverse: &mut [usize],
    fuel: &mut usize,
) -> Result<bool, String> {
    if index == left.len() {
        return Ok(true);
    }
    for (right_index, candidate) in right.iter().enumerate() {
        if used[right_index] {
            continue;
        }
        spend_alpha_match_fuel(fuel)?;
        let mut branch = state.clone();
        if !match_alpha_literal(&left[index], candidate, &mut branch, fuel)? {
            continue;
        }
        used[right_index] = true;
        order[right_index] = index;
        inverse[index] = right_index;
        if match_alpha_clause_permutation(
            left,
            right,
            index + 1,
            used,
            &mut branch,
            order,
            inverse,
            fuel,
        )? {
            *state = branch;
            return Ok(true);
        }
        used[right_index] = false;
        order[right_index] = usize::MAX;
        inverse[index] = usize::MAX;
    }
    Ok(false)
}

/// Find a bounded witness that the right clause is the left clause after a
/// bijective variable renaming and literal permutation. The finite source to
/// target variable map is extended to a permutation on its finite support and
/// decomposed into ordered transpositions. The decoded-IR checker independently
/// replays those transpositions and checks both literal-occurrence maps.
fn alpha_permutation_witness_with_fuel(
    left: &[Literal],
    right: &[Literal],
    fuel: &mut usize,
) -> Result<Option<AlphaPermutationWitness>, String> {
    if left.len() != right.len() {
        return Ok(None);
    }
    if left.len() > 64 {
        return Err("alpha/permutation clause exceeds the wire literal limit".into());
    }
    let mut state = AlphaMatchState::default();
    let mut used = vec![false; right.len()];
    let mut order = vec![usize::MAX; right.len()];
    let mut inverse = vec![usize::MAX; left.len()];
    if !match_alpha_clause_permutation(
        left,
        right,
        0,
        &mut used,
        &mut state,
        &mut order,
        &mut inverse,
        fuel,
    )? {
        return Ok(None);
    }

    let left_variables: BTreeSet<_> = left
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    let right_variables: BTreeSet<_> = right
        .iter()
        .flat_map(|literal| atom_vars(&literal.atom))
        .collect();
    if state.left_to_right.len() != left_variables.len()
        || state.right_to_left.len() != right_variables.len()
        || state.left_to_right.iter().any(|(source, target)| {
            !left_variables.contains(source) || !right_variables.contains(target)
        })
    {
        return Ok(None);
    }

    let support: BTreeSet<_> = left_variables.union(&right_variables).copied().collect();
    let mapped_targets: BTreeSet<_> = state.left_to_right.values().copied().collect();
    let remaining_sources: Vec<_> = support.difference(&left_variables).copied().collect();
    let remaining_targets: Vec<_> = support.difference(&mapped_targets).copied().collect();
    if remaining_sources.len() != remaining_targets.len() {
        return Ok(None);
    }

    let mut permutation: BTreeMap<VarId, VarId> = state.left_to_right.into_iter().collect();
    for (source, target) in remaining_sources.into_iter().zip(remaining_targets) {
        if permutation.insert(source, target).is_some() {
            return Ok(None);
        }
    }
    let images: BTreeSet<_> = permutation.values().copied().collect();
    let domains: BTreeSet<_> = permutation.keys().copied().collect();
    if domains != support || images != support {
        return Ok(None);
    }

    let mut visited = BTreeSet::new();
    let mut swaps = Vec::new();
    for start in support.iter().copied() {
        if visited.contains(&start) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut current = start;
        loop {
            if visited.contains(&current) {
                if current != start {
                    return Ok(None);
                }
                break;
            }
            visited.insert(current);
            cycle.push(current);
            current = *permutation
                .get(&current)
                .ok_or("incomplete alpha-renaming permutation")?;
            if current == start {
                break;
            }
        }
        // Applying these swaps from left to right realizes the cycle's forward
        // map: x0 -> x1 -> ... -> x(n-1) -> x0.
        for edge in (1..cycle.len()).rev() {
            swaps.push((cycle[edge - 1], cycle[edge]));
        }
        if swaps.len() > MAX_ALPHA_RENAMING_SWAPS {
            return Err("alpha-renaming exceeds the wire swap limit".into());
        }
    }
    if order.contains(&usize::MAX) || inverse.contains(&usize::MAX) {
        return Ok(None);
    }
    Ok(Some((swaps, order, inverse)))
}

#[cfg(test)]
mod alpha_permutation_witness_tests {
    use super::*;

    fn positive_predicate(symbol: mrs_core::symbol::SymbolId, variable: VarId) -> Literal {
        Literal {
            positive: true,
            atom: Atom::Pred(symbol, vec![Term::Var(variable)]),
        }
    }

    fn apply_swaps(mut clause: Vec<Literal>, swaps: &[(VarId, VarId)]) -> Vec<Literal> {
        // These fixtures use unary predicates on variables. Do not use the
        // strict kernel's recursive unifier substitution for a simultaneous swap.
        for &(left, right) in swaps {
            for literal in &mut clause {
                let Atom::Pred(_, args) = &mut literal.atom else {
                    panic!("expected a test predicate");
                };
                let [Term::Var(id)] = args.as_mut_slice() else {
                    panic!("expected a unary variable argument");
                };
                *id = match *id {
                    id if id == left => right,
                    id if id == right => left,
                    id => id,
                };
            }
        }
        clause
    }

    #[test]
    fn discovers_and_replays_a_three_cycle_with_literal_reordering() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let r = symbols.intern("r");
        let parent = vec![
            positive_predicate(p, 1),
            positive_predicate(q, 2),
            positive_predicate(r, 3),
        ];
        let conclusion = vec![
            positive_predicate(r, 1),
            positive_predicate(p, 2),
            positive_predicate(q, 3),
        ];
        let mut fuel = 10_000;
        let (swaps, order, inverse) =
            alpha_permutation_witness_with_fuel(&parent, &conclusion, &mut fuel)
                .unwrap()
                .expect("the clauses are alpha/permutation equivalent");
        assert_eq!(swaps, vec![(2, 3), (1, 2)]);
        assert_eq!(order, vec![2, 0, 1]);
        assert_eq!(inverse, vec![1, 2, 0]);

        let renamed = apply_swaps(parent, &swaps);
        let ordered = order
            .iter()
            .map(|index| renamed[*index].clone())
            .collect::<Vec<_>>();
        assert_eq!(ordered, conclusion);
        for (parent_index, conclusion_index) in inverse.iter().enumerate() {
            assert_eq!(order[*conclusion_index], parent_index);
        }
    }

    #[test]
    fn rejects_variable_identification_and_ground_equality_reversal() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let identified = vec![positive_predicate(p, 1), positive_predicate(q, 2)];
        let collision = vec![positive_predicate(p, 3), positive_predicate(q, 3)];
        let mut fuel = 10_000;
        assert!(
            alpha_permutation_witness_with_fuel(&identified, &collision, &mut fuel)
                .unwrap()
                .is_none()
        );

        let a = Term::App(symbols.intern("a"), Vec::new());
        let b = Term::App(symbols.intern("b"), Vec::new());
        let forward = vec![Literal {
            positive: true,
            atom: Atom::Eq(a.clone(), b.clone()),
        }];
        let reversed = vec![Literal {
            positive: true,
            atom: Atom::Eq(b, a),
        }];
        let mut fuel = 10_000;
        assert!(
            alpha_permutation_witness_with_fuel(&forward, &reversed, &mut fuel)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn extends_a_partial_alpha_map_to_a_finite_permutation() {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let parent = vec![positive_predicate(p, 1), positive_predicate(q, 2)];
        let conclusion = vec![positive_predicate(p, 3), positive_predicate(q, 4)];
        let mut fuel = 10_000;
        let (swaps, order, inverse) =
            alpha_permutation_witness_with_fuel(&parent, &conclusion, &mut fuel)
                .unwrap()
                .expect("disjoint variable-ID sets admit a finite permutation extension");
        assert_eq!(swaps, vec![(1, 3), (2, 4)]);
        assert_eq!(order, vec![0, 1]);
        assert_eq!(inverse, vec![0, 1]);
        assert_eq!(apply_swaps(parent, &swaps), conclusion);
    }
}

fn equality_symmetry_alpha_transport(
    parent: &[Literal],
    conclusion: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<Vec<Literal>>, String> {
    if parent.len() != conclusion.len() || parent.is_empty() || parent.len() > 64 {
        return Ok(None);
    }
    // Discovery is host-side. The caller emits the exact flipped clause as a
    // checked Symmetry node, then the next normalization iteration must supply
    // a checked literal/alpha witness to reach the producer conclusion.
    for index in 0..parent.len() {
        let Atom::Eq(left, right) = &parent[index].atom else {
            continue;
        };
        let mut candidate = parent.to_vec();
        candidate[index].atom = Atom::Eq(right.clone(), left.clone());
        let mut fuel = limits.max_comparison_steps;
        if alpha_permutation_witness_with_fuel(&candidate, conclusion, &mut fuel)?.is_some() {
            return Ok(Some(candidate));
        }
    }
    Ok(None)
}

fn clause_single_equality_symmetry(parent: &[Literal], conclusion: &[Literal]) -> bool {
    if parent.len() != conclusion.len() || parent.is_empty() {
        return false;
    }
    let mut reversed = false;
    for (before, after) in parent.iter().zip(conclusion) {
        if before == after {
            continue;
        }
        if reversed || before.positive != after.positive {
            return false;
        }
        let (Atom::Eq(left, right), Atom::Eq(after_left, after_right)) =
            (&before.atom, &after.atom)
        else {
            return false;
        };
        if (left == after_right && right == after_left)
            || (left == after_left && right == after_right)
        {
            reversed = true;
        } else {
            return false;
        }
    }
    reversed
}

/// Parse actual TPTP parents/conclusion and check one archived/local step.
/// This makes no proof-DAG or problem-provenance claim.
pub fn check_tptp_step(
    text: &str,
    source: &str,
    target: &str,
    conclusion: &str,
    config: &VerusConfig,
) -> ShadowReport {
    let limits = VerificationLimits::default();
    let result = (|| {
        if text.len() > MAX_BYTES {
            return Err("TPTP byte ceiling".into());
        }
        let parsed = mrs_tptp::parse_tptp(text).map_err(|e| e.to_string())?;
        if parsed.formulas.len() > MAX_NODES {
            return Err("TPTP formula ceiling".into());
        }
        if !parsed.includes.is_empty() {
            return Err("unresolved includes".into());
        }
        let mut names = HashSet::new();
        for f in &parsed.formulas {
            if !names.insert(f.name()) {
                return Err("duplicate formula name".into());
            }
        }
        let mut symbols = SymbolTable::new();
        let mut get = |name| {
            let f = parsed
                .formulas
                .iter()
                .find(|f| f.name() == name)
                .ok_or("missing step formula")?;
            supported_clause(&mut symbols, f, limits)
        };
        let (s, t, c) = (get(source)?, get(target)?, get(conclusion)?);
        let mut signatures = HashMap::new();
        for l in s.iter().chain(&t).chain(&c) {
            register_signatures(&Formula::Atom(l.atom.clone()), &mut signatures)?;
        }
        let cert = certificate(&s, &t, &c, true, limits)?;
        let mut wire = Wire::new(1, limits.max_wire_tokens);
        cert.encode(&mut wire)?;
        wire.finish()
    })();
    match result {
        Ok(bytes) => run(config, bytes, 1, false),
        Err(e) => unknown(e),
    }
}

#[derive(Clone, Debug)]
enum Kind {
    #[cfg(test)]
    Input,
    IndexedInput(usize),
    Superposition(Certificate),
    LiteralPermutation {
        order: Vec<usize>,
        inverse: Vec<usize>,
    },
    AlphaPermutation {
        swaps: Vec<(VarId, VarId)>,
        order: Vec<usize>,
        inverse: Vec<usize>,
    },
    Resolution(usize, usize),
    FirstOrderResolution(ResolutionCertificate),
    EqualityResolution(EqualityResolutionCertificate),
    Factoring(FactoringCertificate),
    EqualityFactoring(EqualityFactoringCertificate),
    SubsumptionResolution(SubsumptionResolutionCertificate),
    Weakening(WeakeningCertificate),
    Demodulation(DemodulationCertificate),
    Instantiation(InstantiationCertificate),
    Condensation(CondensationCertificate),
    Reflexivity,
    Transitivity,
    Symmetry,
    ExcludedMiddle,
    Congruence,
    Tautology,
}
struct WireNode {
    clause: Vec<Literal>,
    parents: Vec<usize>,
    kind: Kind,
}
type CnfTransformationTransport = (Kind, Vec<Literal>, Vec<usize>);
type AvatarMarkerEnvironment = HashMap<mrs_core::symbol::SymbolId, Vec<Literal>>;

fn erase_avatar_markers(
    clause: &[Literal],
    replacements: &AvatarMarkerEnvironment,
    symbols: &SymbolTable,
    freshen_replacements: bool,
) -> Result<Vec<Literal>, String> {
    let mut referenced = BTreeSet::new();
    for literal in clause {
        if let Atom::Pred(symbol, arguments) = &literal.atom
            && arguments.is_empty()
            && parse_avatar_var(symbols.resolve(*symbol)).is_some()
        {
            referenced.insert(*symbol);
        }
    }

    let mut renaming = HashMap::new();
    if freshen_replacements {
        let mut replacement_variables = BTreeSet::new();
        for marker in &referenced {
            let replacement = replacements
                .get(marker)
                .ok_or_else(|| format!("undefined AVATAR marker `{}`", symbols.resolve(*marker)))?;
            replacement_variables.extend(
                replacement
                    .iter()
                    .flat_map(|literal| atom_vars(&literal.atom)),
            );
        }
        let mut next = replacement_variables
            .iter()
            .copied()
            .fold(max_var_clause(clause), Ord::max)
            .checked_add(1)
            .ok_or("AVATAR variable-id overflow")?;
        for variable in replacement_variables {
            let fresh = next;
            next = next.checked_add(1).ok_or("AVATAR variable-id overflow")?;
            renaming.insert(variable, Term::Var(fresh));
        }
    }

    let mut erased = Vec::new();
    for literal in clause {
        let Atom::Pred(symbol, arguments) = &literal.atom else {
            erased.push(literal.clone());
            continue;
        };
        if !arguments.is_empty() || parse_avatar_var(symbols.resolve(*symbol)).is_none() {
            erased.push(literal.clone());
            continue;
        }
        if literal.positive {
            return Err("positive AVATAR marker outside split clause".into());
        }
        let replacement = replacements
            .get(symbol)
            .ok_or_else(|| format!("undefined AVATAR marker `{}`", symbols.resolve(*symbol)))?;
        erased.extend(
            replacement
                .iter()
                .map(|literal| apply_substitution_literal(literal, &renaming)),
        );
    }
    if referenced.is_empty() {
        Ok(erased)
    } else {
        Ok(condense_clause(&erased))
    }
}

fn cnf_transformation_candidate(
    nodes: &[WireNode],
    candidate_indices: impl IntoIterator<Item = usize>,
    raw: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<CnfTransformationTransport>, String> {
    for candidate_idx in candidate_indices {
        let candidate = &nodes[candidate_idx].clause;
        if candidate.as_slice() == raw {
            let certificate = instantiation_certificate(candidate, candidate, limits)?;
            return Ok(Some((
                Kind::Instantiation(certificate),
                raw.to_vec(),
                vec![candidate_idx],
            )));
        }
        let mut comparison_fuel = limits.max_comparison_steps;
        if let Some((order, inverse)) =
            literal_permutation_witness_with_fuel(candidate, raw, &mut comparison_fuel)?
        {
            return Ok(Some((
                Kind::LiteralPermutation { order, inverse },
                raw.to_vec(),
                vec![candidate_idx],
            )));
        }
        if let Some((swaps, order, inverse)) =
            alpha_permutation_witness_with_fuel(candidate, raw, &mut comparison_fuel)?
        {
            return Ok(Some((
                Kind::AlphaPermutation {
                    swaps,
                    order,
                    inverse,
                },
                raw.to_vec(),
                vec![candidate_idx],
            )));
        }
        if literal_multiset_subset(candidate, raw)
            && let Ok(certificate) = weakening_certificate(candidate, raw)
        {
            return Ok(Some((
                Kind::Weakening(certificate),
                raw.to_vec(),
                vec![candidate_idx],
            )));
        }
    }
    Ok(None)
}

fn wire_node_covers_citations(nodes: &[WireNode], candidate: usize, citations: &[usize]) -> bool {
    let mut seen = HashSet::new();
    let mut pending = vec![candidate];
    while let Some(index) = pending.pop() {
        if index >= nodes.len() || !seen.insert(index) {
            continue;
        }
        pending.extend(nodes[index].parents.iter().copied());
    }
    citations.iter().all(|index| seen.contains(index))
}

fn is_tautology_clause(clause: &[Literal]) -> bool {
    for (i, lit) in clause.iter().enumerate() {
        if lit.positive && matches!(&lit.atom, Atom::Eq(s, t) if s == t) {
            return true;
        }
        for other in &clause[(i + 1)..] {
            if lit.positive != other.positive && lit.atom == other.atom {
                return true;
            }
        }
    }
    false
}

/// Fresh-symbol equational definitions accepted by the strict kernel's
/// `verify_definition` are eliminated during bridge lowering by substitution,
/// so the decoded DAG derives the empty clause from the problem inputs alone
/// (the definition node itself becomes the reflexivity `rhs = rhs`). The map is
/// precollected before ordinary proof clauses are lowered, making forward
/// definition dependencies consistent throughout the decoded DAG. It stores
/// `(head variables, right-hand side)` per symbol. Strict validation remains in
/// proof order; expansion separately rejects dependency cycles and bounds both
/// work and recursive depth fail-closed.
type DefinedSubstitutions = BTreeMap<mrs_core::symbol::SymbolId, (Vec<VarId>, Term)>;

fn collect_equational_definition_substitutions(
    dag: &Dag<'_>,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
) -> Result<DefinedSubstitutions, String> {
    let mut defined = DefinedSubstitutions::new();
    for index in &dag.topo {
        let node = &dag.nodes[*index];
        if !node.parents.is_empty()
            || !node
                .formula
                .annotations()
                .is_some_and(is_introduced_definition)
        {
            continue;
        }
        let Some(annotations) = node.formula.annotations() else {
            continue;
        };
        let Some(declared_name) = declared_definition_symbol(annotations) else {
            continue;
        };
        let Ok(raw) = supported_clause(symbols, node.formula, limits) else {
            continue;
        };
        let Some(declared_id) = symbols.resolve_name(declared_name) else {
            continue;
        };
        let Some((head_args, rhs)) = (match raw.as_slice() {
            [
                Literal {
                    positive: true,
                    atom: Atom::Eq(left, right),
                },
            ] => {
                if let Term::App(id, args) = left
                    && *id == declared_id
                {
                    Some((args.clone(), right.clone()))
                } else if let Term::App(id, args) = right
                    && *id == declared_id
                {
                    Some((args.clone(), left.clone()))
                } else {
                    None
                }
            }
            _ => None,
        }) else {
            continue;
        };
        let mut head_vars = Vec::new();
        for arg in &head_args {
            let Term::Var(var) = arg else {
                head_vars.clear();
                break;
            };
            if head_vars.contains(var) {
                head_vars.clear();
                break;
            }
            head_vars.push(*var);
        }
        if !head_vars.is_empty() || head_args.is_empty() {
            defined.insert(declared_id, (head_vars, rhs));
        }
    }
    fn collect_dependencies(
        term: &Term,
        definitions: &DefinedSubstitutions,
        dependencies: &mut Vec<mrs_core::symbol::SymbolId>,
    ) {
        match term {
            Term::Var(_) => {}
            Term::App(id, args) => {
                if definitions.contains_key(id) && !dependencies.contains(id) {
                    dependencies.push(*id);
                }
                for arg in args {
                    collect_dependencies(arg, definitions, dependencies);
                }
            }
        }
    }
    let mut dependencies: HashMap<_, Vec<_>> = HashMap::new();
    for (symbol, (_, rhs)) in &defined {
        let mut referenced = Vec::new();
        collect_dependencies(rhs, &defined, &mut referenced);
        dependencies.insert(*symbol, referenced);
    }
    let mut state: HashMap<mrs_core::symbol::SymbolId, u8> = HashMap::new();
    for symbol in defined.keys().copied() {
        if state.get(&symbol) == Some(&2) {
            continue;
        }
        let mut stack = vec![(symbol, false)];
        while let Some((current, exiting)) = stack.pop() {
            if exiting {
                state.insert(current, 2);
                continue;
            }
            match state.get(&current) {
                Some(1) => return Err("cyclic definition expansion".into()),
                Some(2) => continue,
                _ => {}
            }
            state.insert(current, 1);
            stack.push((current, true));
            if let Some(children) = dependencies.get(&current) {
                for child in children {
                    if state.get(child) == Some(&1) {
                        return Err("cyclic definition expansion".into());
                    }
                    if !state.contains_key(child) {
                        stack.push((*child, false));
                    }
                }
            }
        }
    }
    Ok(defined)
}

fn instantiate_head_vars(
    term: &Term,
    vars: &[VarId],
    args: &[Term],
    fuel: &mut usize,
) -> Result<Term, String> {
    *fuel = fuel.checked_sub(1).ok_or("definition expansion ceiling")?;
    match term {
        Term::Var(v) => Ok(match vars.iter().position(|head| head == v) {
            Some(index) => args[index].clone(),
            None => Term::Var(*v),
        }),
        Term::App(id, inner) => Ok(Term::App(
            *id,
            inner
                .iter()
                .map(|arg| instantiate_head_vars(arg, vars, args, fuel))
                .collect::<Result<_, _>>()?,
        )),
    }
}

fn substitute_defined_term(
    term: &Term,
    defined: &DefinedSubstitutions,
    fuel: &mut usize,
) -> Result<Term, String> {
    fn with_depth(
        term: &Term,
        defined: &DefinedSubstitutions,
        fuel: &mut usize,
        depth: usize,
    ) -> Result<Term, String> {
        if depth >= MAX_DEFINITION_EXPANSION_DEPTH {
            return Err("definition expansion depth ceiling".into());
        }
        *fuel = fuel.checked_sub(1).ok_or("definition expansion ceiling")?;
        match term {
            Term::Var(v) => Ok(Term::Var(*v)),
            Term::App(id, args) => {
                let args: Vec<Term> = args
                    .iter()
                    .map(|arg| with_depth(arg, defined, fuel, depth + 1))
                    .collect::<Result<_, _>>()?;
                if let Some((vars, rhs)) = defined.get(id)
                    && vars.len() == args.len()
                {
                    let expanded = instantiate_head_vars(rhs, vars, &args, fuel)?;
                    with_depth(&expanded, defined, fuel, depth + 1)
                } else {
                    Ok(Term::App(*id, args))
                }
            }
        }
    }
    with_depth(term, defined, fuel, 0)
}

fn substitute_defined_clause(
    clause: &[Literal],
    defined: &DefinedSubstitutions,
    fuel: &mut usize,
) -> Result<Vec<Literal>, String> {
    clause
        .iter()
        .map(|literal| {
            let atom = match &literal.atom {
                Atom::Pred(id, args) => Atom::Pred(
                    *id,
                    args.iter()
                        .map(|arg| substitute_defined_term(arg, defined, fuel))
                        .collect::<Result<_, _>>()?,
                ),
                Atom::Eq(left, right) => Atom::Eq(
                    substitute_defined_term(left, defined, fuel)?,
                    substitute_defined_term(right, defined, fuel)?,
                ),
            };
            Ok(Literal {
                positive: literal.positive,
                atom,
            })
        })
        .collect()
}

fn check_supported_literal_versioned(
    literal: &Literal,
    version: WireVersion,
) -> Result<(), String> {
    match version {
        WireVersion::V1 => {
            fn term(t: &Term) -> Result<(), String> {
                match t {
                    Term::Var(_) => Ok(()),
                    Term::App(_, args) => {
                        if args.len() > 2 {
                            Err("larger-arity term in clausified clause in Verus bridge".into())
                        } else {
                            args.iter().try_for_each(term)
                        }
                    }
                }
            }
            match &literal.atom {
                Atom::Pred(_, args) => {
                    if args.len() > 2 {
                        Err("predicate arity ceiling in clausified clause in Verus bridge".into())
                    } else {
                        args.iter().try_for_each(term)
                    }
                }
                Atom::Eq(left, right) => {
                    term(left)?;
                    term(right)
                }
            }
        }
        WireVersion::V2 => {
            if clause_term_depth(std::slice::from_ref(literal)) > 64 {
                Err("term depth exceeds wire limit".into())
            } else {
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum PremiseSkipReason {
    ArityCeiling {
        max_pred_arity: usize,
        max_func_arity: usize,
    },
    ZeroClauses,
    UnencodableCnf(String),
}

fn atom_max_arities(atom: &Atom) -> (usize, usize) {
    fn term_max_func(t: &Term) -> usize {
        match t {
            Term::Var(_) => 0,
            Term::App(_, args) => {
                let inner = args.iter().map(term_max_func).max().unwrap_or(0);
                args.len().max(inner)
            }
        }
    }
    match atom {
        Atom::Pred(_, args) => {
            let func_max = args.iter().map(term_max_func).max().unwrap_or(0);
            (args.len(), func_max)
        }
        Atom::Eq(left, right) => (2, term_max_func(left).max(term_max_func(right))),
    }
}

fn fof_function_parts<'term, 'input>(
    term: &'term FOFTerm<'input>,
) -> Option<(u8, &'input str, &'term [FOFTerm<'input>])> {
    match term {
        FOFTerm::Function(name, arguments) => Some((0, name.as_str(), arguments)),
        FOFTerm::DefinedFunction(name, arguments) => Some((1, name.0, arguments)),
        FOFTerm::SystemFunction(name, arguments) => Some((2, name.0, arguments)),
        _ => None,
    }
}

fn fof_variable<'input>(term: &FOFTerm<'input>) -> Option<&'input str> {
    match term {
        FOFTerm::Variable(name) => Some(name),
        _ => None,
    }
}

fn same_fof_variable(left: &FOFTerm<'_>, right: &FOFTerm<'_>) -> bool {
    fof_variable(left).is_some_and(|left| fof_variable(right) == Some(left))
}

fn fof_function_head_matches(left: &FOFTerm<'_>, right: &FOFTerm<'_>) -> bool {
    matches!(
        (fof_function_parts(left), fof_function_parts(right)),
        (Some((left_kind, left_name, _)), Some((right_kind, right_name, _)))
            if left_kind == right_kind && left_name == right_name
    )
}

fn is_fof_associativity_orientation(left: &FOFTerm<'_>, right: &FOFTerm<'_>) -> bool {
    let Some((left_kind, left_name, left_args)) = fof_function_parts(left) else {
        return false;
    };
    let Some((right_kind, right_name, right_args)) = fof_function_parts(right) else {
        return false;
    };
    if left_kind != right_kind
        || left_name != right_name
        || left_args.len() != 2
        || right_args.len() != 2
    {
        return false;
    }
    let Some((inner_left_kind, inner_left_name, inner_left_args)) =
        fof_function_parts(&left_args[0])
    else {
        return false;
    };
    let Some((inner_right_kind, inner_right_name, inner_right_args)) =
        fof_function_parts(&right_args[1])
    else {
        return false;
    };
    if inner_left_kind != left_kind
        || inner_left_name != left_name
        || inner_right_kind != left_kind
        || inner_right_name != left_name
        || inner_left_args.len() != 2
        || inner_right_args.len() != 2
    {
        return false;
    }
    let (Some(x), Some(y), Some(z), Some(y_again), Some(z_again), Some(x_again)) = (
        fof_variable(&inner_left_args[0]),
        fof_variable(&inner_left_args[1]),
        fof_variable(&left_args[1]),
        fof_variable(&inner_right_args[0]),
        fof_variable(&inner_right_args[1]),
        fof_variable(&right_args[0]),
    ) else {
        return false;
    };
    x != y && x != z && y != z && x == x_again && y == y_again && z == z_again
}

fn is_fof_ac_equality(left: &FOFTerm<'_>, right: &FOFTerm<'_>) -> bool {
    if let (Some((_, _, left_args)), Some((_, _, right_args))) =
        (fof_function_parts(left), fof_function_parts(right))
        && left_args.len() == 2
        && right_args.len() == 2
        && fof_function_head_matches(left, right)
    {
        let x = fof_variable(&left_args[0]);
        let y = fof_variable(&left_args[1]);
        if x.is_some_and(|x| {
            y.is_some_and(|y| {
                x != y
                    && same_fof_variable(&right_args[0], &left_args[1])
                    && same_fof_variable(&right_args[1], &left_args[0])
            })
        }) {
            return true;
        }
    }
    is_fof_associativity_orientation(left, right) || is_fof_associativity_orientation(right, left)
}

/// Cheap AST-level prefilter for uncited FOF background AC premises. This only
/// controls which formulas we pay to lower/clausify; the resulting clause still
/// has to pass `classify_ac_axiom` before it can enter background ancestry.
fn is_fof_background_ac_candidate(formula: &AnnotatedFormula<'_>) -> bool {
    let AnnotatedFormula::FOF(annotated) = formula else {
        return false;
    };
    let FOFStatement::Logical(root) = &annotated.formula else {
        return false;
    };
    let mut body = root;
    loop {
        match body {
            FOFFormula::Parens(inner) => body = inner.as_ref(),
            FOFFormula::Quantified {
                quantifier: Quantifier::Forall,
                formula,
                ..
            } => body = formula.as_ref(),
            _ => break,
        }
    }
    matches!(body, FOFFormula::Equality(left, right) if is_fof_ac_equality(left, right))
}

fn formula_max_arities_core(formula: &Formula) -> (usize, usize) {
    let mut max_pred = 0;
    let mut max_func = 0;
    fn walk(f: &Formula, max_p: &mut usize, max_f: &mut usize) {
        match f {
            Formula::Atom(atom) => {
                let (p, f) = atom_max_arities(atom);
                *max_p = (*max_p).max(p);
                *max_f = (*max_f).max(f);
            }
            Formula::Neg(inner) => walk(inner, max_p, max_f),
            Formula::And(list) | Formula::Or(list) => {
                for item in list {
                    walk(item, max_p, max_f);
                }
            }
            Formula::Implies(l, r) | Formula::Iff(l, r) => {
                walk(l, max_p, max_f);
                walk(r, max_p, max_f);
            }
            Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
                walk(inner, max_p, max_f);
            }
            Formula::True | Formula::False => {}
        }
    }
    walk(formula, &mut max_pred, &mut max_func);
    (max_pred, max_func)
}

fn effective_prune_unreferenced(enabled_by_limit: bool, environment: Option<&str>) -> bool {
    enabled_by_limit && environment != Some("0")
}

fn record_leaf_input_alignment(
    trace: &mut Option<&mut DagRequestInputTraceBuilder>,
    node: &Node<'_>,
    strict_match: Option<usize>,
    bridge_match: Option<usize>,
    alternative_match_used: bool,
    input_positions: Vec<usize>,
    detail: Option<String>,
) {
    let Some(trace) = trace.as_deref_mut() else {
        return;
    };
    let (source_path, cited_name) = node
        .formula
        .annotations()
        .and_then(|annotations| annotations.file_source())
        .unwrap_or(("", ""));
    trace.leaf_alignments.push(LeafInputAlignmentDecision {
        proof_node_name: node.name.to_owned(),
        cited_source_path: source_path.to_owned(),
        cited_formula_name: cited_name.to_owned(),
        strict_matched_problem_formula_index: strict_match,
        bridge_selected_problem_formula_index: bridge_match,
        alternative_encodable_match_used: alternative_match_used,
        provisional_input_positions: input_positions,
        final_input_positions: Vec::new(),
        detail,
    });
}

fn find_alternative_encodable_premise(
    node: &Node<'_>,
    problem: &mrs_tptp::TPTPProblem<'_>,
    input_indices: &[Vec<usize>],
    primary_premise: usize,
    expected_source: Option<&str>,
    symbols: &mut SymbolTable,
    limits: VerificationLimits,
) -> Result<Option<usize>, KernelVerdict> {
    match leaf_matching::verify_leaf_impl_filtered(
        node,
        problem,
        expected_source,
        symbols,
        limits,
        |index, _formula| {
            index != primary_premise
                && input_indices
                    .get(index)
                    .is_some_and(|indices| !indices.is_empty())
        },
    ) {
        Ok(index) => Ok(Some(index)),
        // The primary strict leaf match remains authoritative. A rejected
        // secondary search simply means there is no encodable equivalent;
        // the caller will retain the primary diagnostic. Budget and lowering
        // failures are different: they did not decide that no alternative
        // exists, so they must remain inconclusive.
        Err(KernelVerdict::Rejected(_)) => Ok(None),
        Err(KernelVerdict::Inconclusive(reason)) => Err(KernelVerdict::Inconclusive(reason)),
        Err(KernelVerdict::Certified) => Err(KernelVerdict::Inconclusive(
            "leaf candidate search returned a proof verdict unexpectedly".into(),
        )),
    }
}

fn literal_multiset_subset(needle: &[Literal], haystack: &[Literal]) -> bool {
    if needle.len() > haystack.len() {
        return false;
    }
    let mut used = vec![false; haystack.len()];
    'outer: for literal in needle {
        for (i, candidate) in haystack.iter().enumerate() {
            if !used[i] && candidate == literal {
                used[i] = true;
                continue 'outer;
            }
        }
        return false;
    }
    true
}

fn is_valid_transitivity_step(
    s1: &Term,
    s2: &Term,
    t1: &Term,
    t2: &Term,
    u1: &Term,
    u2: &Term,
) -> bool {
    let s2_t1 = s2 == t1;
    let s2_t2 = s2 == t2;
    let s1_t1 = s1 == t1;
    let s1_t2 = s1 == t2;
    let u_s1_t2 = (u1 == s1 && u2 == t2) || (u1 == t2 && u2 == s1);
    let u_s1_t1 = (u1 == s1 && u2 == t1) || (u1 == t1 && u2 == s1);
    let u_s2_t2 = (u1 == s2 && u2 == t2) || (u1 == t2 && u2 == s2);
    let u_s2_t1 = (u1 == s2 && u2 == t1) || (u1 == t1 && u2 == s2);
    (s2_t1 && u_s1_t2) || (s2_t2 && u_s1_t1) || (s1_t1 && u_s2_t2) || (s1_t2 && u_s2_t1)
}

fn find_transitivity_chain(
    parents: &[usize],
    nodes: &[WireNode],
    goal_u: &Term,
    goal_v: &Term,
) -> Option<Vec<(usize, Term)>> {
    let start = goal_u.clone();
    let goal = goal_v.clone();
    if start == goal {
        return None;
    }
    let mut adjacency: HashMap<Term, Vec<(usize, Term)>> = HashMap::new();
    for &p_idx in parents {
        let c = &nodes[p_idx].clause;
        if c.len() == 1
            && c[0].positive
            && let Atom::Eq(a, b) = &c[0].atom
        {
            adjacency
                .entry(a.clone())
                .or_default()
                .push((p_idx, b.clone()));
            adjacency
                .entry(b.clone())
                .or_default()
                .push((p_idx, a.clone()));
        }
    }
    let mut queue = std::collections::VecDeque::new();
    let mut visited = HashSet::new();
    let mut previous: HashMap<Term, (Term, usize)> = HashMap::new();
    queue.push_back(start.clone());
    visited.insert(start.clone());
    let mut found = false;
    while let Some(curr) = queue.pop_front() {
        if curr == goal {
            found = true;
            break;
        }
        if let Some(neighbors) = adjacency.get(&curr) {
            for (p_idx, next) in neighbors {
                if visited.insert(next.clone()) {
                    previous.insert(next.clone(), (curr.clone(), *p_idx));
                    queue.push_back(next.clone());
                }
            }
        }
    }
    if !found {
        return None;
    }
    let mut path = Vec::new();
    let mut curr = goal;
    while curr != start {
        let (parent, p_idx) = previous.get(&curr)?.clone();
        path.push((p_idx, curr));
        curr = parent;
    }
    path.reverse();
    Some(path)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum ChainParent {
    Original(usize),
    Step(usize),
}

#[derive(Clone, Debug)]
struct ChainStep {
    kind: Kind,
    left: ChainParent,
    right: ChainParent,
    conclusion: Vec<Literal>,
}

fn find_all_resolvents(
    left: &[Literal],
    right: &[Literal],
    left_parent: ChainParent,
    right_parent: ChainParent,
    fuel: &mut usize,
) -> Vec<ChainStep> {
    let mut steps = Vec::new();
    for (lp, l) in left.iter().enumerate() {
        for (rp, r) in right.iter().enumerate() {
            if !l.positive || r.positive {
                continue;
            }
            if consume_search_fuel(fuel).is_err() {
                return steps;
            }
            if resolution_atoms_match(&l.atom, &r.atom) {
                let expected: Vec<_> = left
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| *idx != lp)
                    .chain(right.iter().enumerate().filter(|(idx, _)| *idx != rp))
                    .map(|(_, lit)| lit.clone())
                    .collect();
                if !steps
                    .iter()
                    .any(|step: &ChainStep| step.conclusion == expected)
                {
                    steps.push(ChainStep {
                        kind: Kind::Resolution(lp, rp),
                        left: left_parent,
                        right: right_parent,
                        conclusion: expected,
                    });
                }
            }
        }
    }
    for (rp, r) in right.iter().enumerate() {
        for (lp, l) in left.iter().enumerate() {
            if !r.positive || l.positive {
                continue;
            }
            if consume_search_fuel(fuel).is_err() {
                return steps;
            }
            if resolution_atoms_match(&r.atom, &l.atom) {
                let expected: Vec<_> = right
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| *idx != rp)
                    .chain(left.iter().enumerate().filter(|(idx, _)| *idx != lp))
                    .map(|(_, lit)| lit.clone())
                    .collect();
                if !steps
                    .iter()
                    .any(|step: &ChainStep| step.conclusion == expected)
                {
                    steps.push(ChainStep {
                        kind: Kind::Resolution(rp, lp),
                        left: right_parent,
                        right: left_parent,
                        conclusion: expected,
                    });
                }
            }
        }
    }
    let try_fo = |l_clause: &[Literal],
                  r_clause: &[Literal],
                  l_p: ChainParent,
                  r_p: ChainParent,
                  out: &mut Vec<ChainStep>,
                  f: &mut usize| {
        let mut next = match max_var_clause(l_clause)
            .max(max_var_clause(r_clause))
            .checked_add(1)
        {
            Some(n) => n,
            None => return,
        };
        let (fresh_l, l_map) = match freshen(l_clause, &mut next) {
            Ok(res) => res,
            Err(_) => return,
        };
        let (fresh_r, r_map) = match freshen(r_clause, &mut next) {
            Ok(res) => res,
            Err(_) => return,
        };
        for (lp, l) in fresh_l.iter().enumerate() {
            if !l.positive {
                continue;
            }
            for (rp, r) in fresh_r.iter().enumerate() {
                if r.positive {
                    continue;
                }
                if consume_search_fuel(f).is_err() {
                    return;
                }
                let subst = match bounded_unify_resolution_atoms(&l.atom, &r.atom, f) {
                    Ok(Some(s)) => s,
                    _ => continue,
                };
                let mut expected = match fresh_l
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != lp)
                    .map(|(_, lit)| instantiate(lit, &subst, f))
                    .collect::<Result<Vec<_>, _>>()
                {
                    Ok(e) => e,
                    Err(_) => continue,
                };
                let r_part = match fresh_r
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != rp)
                    .map(|(_, lit)| instantiate(lit, &subst, f))
                    .collect::<Result<Vec<_>, _>>()
                {
                    Ok(e) => e,
                    Err(_) => continue,
                };
                expected.extend(r_part);
                if out.iter().any(|step| step.conclusion == expected) {
                    continue;
                }
                let unifier = match subst
                    .iter()
                    .map(|(v, t)| Ok((*v, instance(t, &subst, f, 0)?)))
                    .collect::<Result<Vec<_>, String>>()
                {
                    Ok(mut u) => {
                        u.sort_by_key(|(v, _)| *v);
                        u
                    }
                    Err(_) => continue,
                };
                let cert = ResolutionCertificate {
                    left: l_clause.to_vec(),
                    right: r_clause.to_vec(),
                    conclusion: expected.clone(),
                    left_map: l_map.clone(),
                    right_map: r_map.clone(),
                    unifier,
                    lp,
                    rp,
                };
                out.push(ChainStep {
                    kind: Kind::FirstOrderResolution(cert),
                    left: l_p,
                    right: r_p,
                    conclusion: expected,
                });
            }
        }
    };
    try_fo(left, right, left_parent, right_parent, &mut steps, fuel);
    try_fo(right, left, right_parent, left_parent, &mut steps, fuel);
    steps
}

fn compact_resolution_chain(steps: Vec<ChainStep>) -> Option<Vec<ChainStep>> {
    let last = steps.len().checked_sub(1)?;
    let mut needed = vec![false; steps.len()];
    let mut pending = vec![last];
    while let Some(index) = pending.pop() {
        if index >= steps.len() {
            return None;
        }
        if needed[index] {
            continue;
        }
        needed[index] = true;
        for parent in [steps[index].left, steps[index].right] {
            if let ChainParent::Step(parent_step) = parent {
                if parent_step >= index {
                    return None;
                }
                pending.push(parent_step);
            }
        }
    }

    let mut remap = vec![usize::MAX; steps.len()];
    let mut compacted = Vec::new();
    for (index, step) in steps.into_iter().enumerate() {
        if needed[index] {
            remap[index] = compacted.len();
            compacted.push(step);
        }
    }
    for step in &mut compacted {
        for parent in [&mut step.left, &mut step.right] {
            if let ChainParent::Step(index) = parent {
                let mapped = *remap.get(*index)?;
                if mapped == usize::MAX {
                    return None;
                }
                *index = mapped;
            }
        }
    }
    Some(compacted)
}

fn find_resolution_chain(
    parents: &[usize],
    nodes: &[WireNode],
    goal: &[Literal],
    limits: VerificationLimits,
) -> Option<Vec<ChainStep>> {
    let mut fuel = limits.max_comparison_steps.min(100_000);
    let max_depth = parents.len().min(6);
    let max_states = 128;

    #[derive(Clone)]
    struct SearchClause {
        clause: Vec<Literal>,
        source: ChainParent,
        used: Vec<usize>,
    }

    let initial_clauses: Vec<_> = parents
        .iter()
        .map(|&p| SearchClause {
            clause: nodes[p].clause.clone(),
            source: ChainParent::Original(p),
            used: vec![p],
        })
        .collect();

    let mut queue = std::collections::VecDeque::new();
    queue.push_back((initial_clauses, Vec::<ChainStep>::new()));
    let mut visited: Vec<(Vec<Literal>, Vec<usize>)> = Vec::new();

    while let Some((clauses, steps)) = queue.pop_front() {
        if steps.len() >= max_depth {
            continue;
        }
        for i in 0..clauses.len() {
            for j in (i + 1)..clauses.len() {
                consume_search_fuel(&mut fuel).ok()?;
                let c1 = &clauses[i];
                let c2 = &clauses[j];
                if !steps.is_empty()
                    && matches!(c1.source, ChainParent::Original(_))
                    && matches!(c2.source, ChainParent::Original(_))
                {
                    continue;
                }
                if c1.used.iter().any(|u| c2.used.contains(u)) {
                    continue;
                }
                for step in
                    find_all_resolvents(&c1.clause, &c2.clause, c1.source, c2.source, &mut fuel)
                {
                    consume_search_fuel(&mut fuel).ok()?;
                    if clauses_alpha_equiv(&step.conclusion, goal) {
                        let mut final_steps = steps.clone();
                        final_steps.push(step);
                        return compact_resolution_chain(final_steps);
                    }
                    let mut combined_used = c1.used.clone();
                    for &u in &c2.used {
                        if !combined_used.contains(&u) {
                            combined_used.push(u);
                        }
                    }
                    combined_used.sort_unstable();
                    if visited.len() < max_states
                        && !visited.iter().any(|(clause, used)| {
                            clause == &step.conclusion && used == &combined_used
                        })
                    {
                        visited.push((step.conclusion.clone(), combined_used.clone()));
                        let mut next_steps = steps.clone();
                        let next_step_idx = next_steps.len();
                        next_steps.push(step.clone());
                        let mut next_clauses = clauses.clone();
                        next_clauses.push(SearchClause {
                            clause: step.conclusion,
                            source: ChainParent::Step(next_step_idx),
                            used: combined_used,
                        });
                        queue.push_back((next_clauses, next_steps));
                    }
                }
            }
        }
    }
    None
}

/// Why an AVATAR SAT-root resolution attempt stopped or succeeded.
///
/// This is diagnostic-only: production proof elaboration only observes whether
/// the attempt returned a chain, so the ran-out cases remain fail-closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSaturationOutcome {
    /// An explicit `avatar_resolution_chain` witness was replayed and compacted.
    /// Heuristic saturation was not invoked.
    WitnessRefuted { chain_steps: usize },
    /// Bounded saturation derived the empty clause and compacted a resolution chain.
    Refuted { chain_steps: usize },
    /// The pending queue emptied without deriving the empty clause.
    QueueExhausted,
    /// The outer per-resolvent acceptance fuel check failed.
    FuelExhausted,
    /// The derived-clause frontier reached the fixed 4,096-clause ceiling.
    StateCeiling,
    /// An empty clause was derived, but chain compaction rejected it.
    ChainCompactionFailed,
}

/// Structured diagnostic for one AVATAR SAT-root resolution attempt.
///
/// The search or witness replay is only a host-side way to find an existing
/// checked proof; a negative outcome never rejects the producer proof in the
/// strict kernel and the host bridge still fails closed when no chain is found.
/// Saturation-search measurements are `None` when an explicit witness bypassed
/// saturation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvatarSaturationObservation {
    pub node: String,
    pub parent_count: usize,
    pub clause_count: Option<usize>,
    pub generated_step_count: Option<usize>,
    pub active_count: Option<usize>,
    pub fuel_remaining: Option<usize>,
    /// Whether any inner `find_all_resolvents` call depleted the shared fuel.
    /// This can coexist with queue exhaustion because the inner search returns
    /// partial results (possibly none) rather than propagating an error.
    pub resolvent_fuel_depleted: Option<bool>,
    pub outcome: AvatarSaturationOutcome,
}

/// Result of one diagnostic bridge request together with every observed AVATAR
/// saturation attempt (including successful ones).
pub struct DagRequestDiagnostics {
    pub result: Result<DagRequestProfile, String>,
    pub avatar_saturations: Vec<AvatarSaturationObservation>,
}

/// A formula-level reason that the lazy bridge considered a problem formula.
/// This is observation data only; it does not affect input selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputInclusionTrigger {
    UnconditionalCnf,
    GoalRole,
    AnonymousRoleCitation,
    DirectNameCitation,
    OriginalNameProvenanceCitation,
    UncitedBackgroundAcRuleAndShape,
}

/// Diagnostic classification for a selected problem formula that yielded no
/// Wire-v1 input. It deliberately distinguishes “not selected” from a selected
/// formula that clausified to zero clauses or had every clause filtered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputSelectionSkipReason {
    NotSelected,
    ArityFiltered {
        max_predicate_arity: usize,
        max_function_arity: usize,
    },
    ZeroClausifiedClauses,
    AllClausesFiltered {
        clausified_clause_count: usize,
        max_predicate_arity: usize,
        max_function_arity: usize,
    },
    UnencodableCnf(String),
    LoweringError(String),
}

/// Host-side observation for one formula in the ordered problem closure.
/// Indices are positions in the resolved problem formula vector; input
/// positions before and after the bridge's final input pruning are reported
/// separately. Source path/name fields are copied from AST annotations; they
/// are not a digest-bound include-edge identity. These fields are not theorem
/// premises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemInputSelectionDecision {
    pub problem_formula_index: usize,
    pub formula_name: String,
    pub role: String,
    pub dialect: String,
    pub source_path: Option<String>,
    pub original_formula_name: Option<String>,
    pub triggers: Vec<InputInclusionTrigger>,
    pub selected_for_lowering: bool,
    pub clausified_clause_count: Option<usize>,
    pub wire_supported_clause_count: Option<usize>,
    pub wire_filtered_clause_count: Option<usize>,
    pub provisional_input_positions: Vec<usize>,
    pub final_input_positions: Vec<usize>,
    pub skip_reason: Option<InputSelectionSkipReason>,
    pub background_ac_prefilter_candidate: bool,
    pub background_ac_clause_selected: bool,
    pub background_ac_input_in_root_ancestry: bool,
}

/// Host-side result of strict formula binding and subsequent bridge alignment
/// for one cited proof leaf. `alternative_encodable_match_used` is true only
/// when the bridge retained a different position than the strict primary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeafInputAlignmentDecision {
    pub proof_node_name: String,
    pub cited_source_path: String,
    pub cited_formula_name: String,
    pub strict_matched_problem_formula_index: Option<usize>,
    pub bridge_selected_problem_formula_index: Option<usize>,
    pub alternative_encodable_match_used: bool,
    pub provisional_input_positions: Vec<usize>,
    pub final_input_positions: Vec<usize>,
    /// Strict or bridge preflight error, if alignment did not complete.
    pub detail: Option<String>,
}

/// Explicit opt-in view of lazy problem-input selection and leaf alignment.
/// Request synthesis is the same as the existing diagnostic profile API; the
/// additional trace is discarded by all production request paths.
pub struct DagRequestInputDiagnostics {
    pub result: Result<DagRequestProfile, String>,
    pub avatar_saturations: Vec<AvatarSaturationObservation>,
    pub problem_inputs: Vec<ProblemInputSelectionDecision>,
    pub leaf_alignments: Vec<LeafInputAlignmentDecision>,
}

#[derive(Default)]
struct DagRequestInputTraceBuilder {
    problem_inputs: Vec<ProblemInputSelectionDecision>,
    leaf_alignments: Vec<LeafInputAlignmentDecision>,
}

struct AvatarSaturationRun {
    steps: Option<Vec<ChainStep>>,
    observation: Option<AvatarSaturationObservation>,
}

fn find_avatar_resolution_saturation_impl(
    node_name: Option<&str>,
    parents: &[usize],
    nodes: &[WireNode],
    limits: VerificationLimits,
) -> AvatarSaturationRun {
    #[derive(Clone)]
    struct SearchClause {
        clause: Vec<Literal>,
        source: ChainParent,
    }

    let mut fuel = limits.max_comparison_steps.min(2_000_000);
    let max_states = 4096usize;
    let mut clauses: Vec<SearchClause> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    let mut steps: Vec<ChainStep> = Vec::new();
    for &parent in parents {
        clauses.push(SearchClause {
            clause: nodes[parent].clause.clone(),
            source: ChainParent::Original(parent),
        });
        pending.push(clauses.len() - 1);
    }
    let mut active: Vec<usize> = Vec::new();
    let mut resolvent_fuel_depleted = false;

    let observe = |generated_step_count: usize,
                   clauses: &[SearchClause],
                   active: &[usize],
                   fuel: usize,
                   resolvent_fuel_depleted: bool,
                   outcome: AvatarSaturationOutcome|
     -> Option<AvatarSaturationObservation> {
        Some(AvatarSaturationObservation {
            node: node_name?.to_owned(),
            parent_count: parents.len(),
            clause_count: Some(clauses.len()),
            generated_step_count: Some(generated_step_count),
            active_count: Some(active.len()),
            fuel_remaining: Some(fuel),
            resolvent_fuel_depleted: Some(resolvent_fuel_depleted),
            outcome,
        })
    };

    while let Some((position, _)) = pending
        .iter()
        .enumerate()
        .min_by_key(|(_, index)| clauses[**index].clause.len())
    {
        let given_index = pending.remove(position);
        for &other_index in &active {
            let fuel_before_resolvents = fuel;
            let resolvents = find_all_resolvents(
                &clauses[other_index].clause,
                &clauses[given_index].clause,
                clauses[other_index].source,
                clauses[given_index].source,
                &mut fuel,
            );
            resolvent_fuel_depleted |= fuel_before_resolvents > 0 && fuel == 0;
            for step in resolvents {
                if consume_search_fuel(&mut fuel).is_err() {
                    return AvatarSaturationRun {
                        steps: None,
                        observation: observe(
                            steps.len(),
                            &clauses,
                            &active,
                            fuel,
                            resolvent_fuel_depleted,
                            AvatarSaturationOutcome::FuelExhausted,
                        ),
                    };
                }
                if clauses_alpha_equiv(&step.conclusion, &[]) {
                    steps.push(step);
                    let generated = steps.len();
                    let chain = compact_resolution_chain(steps);
                    let outcome = match chain.as_ref() {
                        Some(chain) => AvatarSaturationOutcome::Refuted {
                            chain_steps: chain.len(),
                        },
                        None => AvatarSaturationOutcome::ChainCompactionFailed,
                    };
                    return AvatarSaturationRun {
                        steps: chain,
                        observation: observe(
                            generated,
                            &clauses,
                            &active,
                            fuel,
                            resolvent_fuel_depleted,
                            outcome,
                        ),
                    };
                }
                let duplicate = clauses.iter().any(|known| {
                    if known.clause == step.conclusion {
                        return true;
                    }
                    if known.clause.len() != step.conclusion.len() {
                        return false;
                    }
                    let mut comparison_fuel = fuel.min(10_000);
                    clause_alpha_permutation_match_with_fuel(
                        &known.clause,
                        &step.conclusion,
                        &mut comparison_fuel,
                    )
                    .ok()
                    .is_some_and(|matched| matched)
                });
                if duplicate {
                    continue;
                }
                let step_index = steps.len();
                steps.push(step.clone());
                let clause_index = clauses.len();
                clauses.push(SearchClause {
                    clause: step.conclusion,
                    source: ChainParent::Step(step_index),
                });
                pending.push(clause_index);
                if clauses.len() >= max_states {
                    return AvatarSaturationRun {
                        steps: None,
                        observation: observe(
                            steps.len(),
                            &clauses,
                            &active,
                            fuel,
                            resolvent_fuel_depleted,
                            AvatarSaturationOutcome::StateCeiling,
                        ),
                    };
                }
            }
        }
        active.push(given_index);
    }
    AvatarSaturationRun {
        steps: None,
        observation: observe(
            steps.len(),
            &clauses,
            &active,
            fuel,
            resolvent_fuel_depleted,
            AvatarSaturationOutcome::QueueExhausted,
        ),
    }
}

fn find_avatar_resolution_saturation(
    parents: &[usize],
    nodes: &[WireNode],
    limits: VerificationLimits,
) -> Option<Vec<ChainStep>> {
    find_avatar_resolution_saturation_impl(None, parents, nodes, limits).steps
}

fn find_avatar_resolution_saturation_diagnosed(
    node_name: &str,
    parents: &[usize],
    nodes: &[WireNode],
    limits: VerificationLimits,
) -> AvatarSaturationRun {
    find_avatar_resolution_saturation_impl(Some(node_name), parents, nodes, limits)
}

fn single_first_order_resolvent_at_pivots(
    l_clause: &[Literal],
    r_clause: &[Literal],
    l_p: ChainParent,
    r_p: ChainParent,
    lp: usize,
    rp: usize,
    limits: VerificationLimits,
) -> Result<ChainStep, String> {
    let mut fuel = limits.max_comparison_steps.min(200_000);
    let mut next = max_var_clause(l_clause)
        .max(max_var_clause(r_clause))
        .checked_add(1)
        .ok_or("variable-id overflow")?;
    let (fresh_l, l_map) = freshen(l_clause, &mut next)?;
    let (fresh_r, r_map) = freshen(r_clause, &mut next)?;
    let l = fresh_l.get(lp).ok_or("left pivot index out of range")?;
    let r = fresh_r.get(rp).ok_or("right pivot index out of range")?;
    if !l.positive || r.positive {
        return Err(
            "first-order resolution requires positive left pivot and negative right pivot".into(),
        );
    }
    let subst = bounded_unify_resolution_atoms(&l.atom, &r.atom, &mut fuel)?
        .ok_or_else(|| "witness resolution pivots do not unify".to_string())?;
    let mut expected = fresh_l
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != lp)
        .map(|(_, lit)| instantiate(lit, &subst, &mut fuel))
        .collect::<Result<Vec<_>, _>>()?;
    let r_part = fresh_r
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != rp)
        .map(|(_, lit)| instantiate(lit, &subst, &mut fuel))
        .collect::<Result<Vec<_>, _>>()?;
    expected.extend(r_part);
    let mut unifier = subst
        .iter()
        .map(|(v, t)| Ok((*v, instance(t, &subst, &mut fuel, 0)?)))
        .collect::<Result<Vec<_>, String>>()?;
    unifier.sort_by_key(|(v, _)| *v);
    let cert = ResolutionCertificate {
        left: l_clause.to_vec(),
        right: r_clause.to_vec(),
        conclusion: expected.clone(),
        left_map: l_map,
        right_map: r_map,
        unifier,
        lp,
        rp,
    };
    Ok(ChainStep {
        kind: Kind::FirstOrderResolution(cert),
        left: l_p,
        right: r_p,
        conclusion: expected,
    })
}

fn replay_avatar_resolution_witness(
    node_name: &str,
    witness_chain: &[AvatarResolutionStep<'_>],
    candidate_parents: &[usize],
    nodes: &[WireNode],
    clause_sets: &HashMap<String, Vec<usize>>,
    limits: VerificationLimits,
) -> Result<Vec<ChainStep>, String> {
    if witness_chain.is_empty() {
        return Err(format!(
            "node `{node_name}`: avatar_resolution_chain witness is empty"
        ));
    }
    let candidate_set: HashSet<usize> = candidate_parents.iter().copied().collect();
    let mut step_clauses: Vec<Vec<Literal>> = Vec::with_capacity(witness_chain.len());
    let mut chain_steps: Vec<ChainStep> = Vec::with_capacity(witness_chain.len());

    for (step_idx, step) in witness_chain.iter().enumerate() {
        let resolve_parent = |parent_ref: AvatarChainParent<'_>,
                              side: &str|
         -> Result<(ChainParent, &[Literal]), String> {
            match parent_ref {
                AvatarChainParent::Step(s) => {
                    if s >= step_idx {
                        return Err(format!(
                            "node `{node_name}`: witness step {step_idx} {side} references invalid or forward step {s}"
                        ));
                    }
                    Ok((ChainParent::Step(s), step_clauses[s].as_slice()))
                }
                AvatarChainParent::Node(name) => {
                    let wire_indices = clause_sets.get(name).ok_or_else(|| {
                        format!(
                            "node `{node_name}`: witness step {step_idx} {side} references unknown node `{name}`"
                        )
                    })?;
                    let wire_idx = match wire_indices.as_slice() {
                        [wire_idx] => *wire_idx,
                        [] => {
                            return Err(format!(
                                "node `{node_name}`: witness step {step_idx} {side} references node `{name}` with no lowered clauses"
                            ));
                        }
                        many => {
                            return Err(format!(
                                "node `{node_name}`: witness step {step_idx} {side} references node `{name}` with {} lowered clauses, which is ambiguous for an explicit witness",
                                many.len()
                            ));
                        }
                    };
                    if !candidate_set.contains(&wire_idx) {
                        return Err(format!(
                            "node `{node_name}`: witness step {step_idx} {side} references node `{name}` outside AVATAR SAT-root ancestor closure"
                        ));
                    }
                    let clause = nodes.get(wire_idx).ok_or_else(|| {
                        format!(
                            "node `{node_name}`: witness step {step_idx} {side} references out-of-range clause {wire_idx} for node `{name}`"
                        )
                    })?;
                    Ok((ChainParent::Original(wire_idx), clause.clause.as_slice()))
                }
            }
        };

        let (left_parent, left_clause) = resolve_parent(step.left, "left")?;
        let (right_parent, right_clause) = resolve_parent(step.right, "right")?;

        if step.left_pivot >= left_clause.len() {
            return Err(format!(
                "node `{node_name}`: witness step {step_idx} left pivot index {} is out of range for clause of length {}",
                step.left_pivot,
                left_clause.len()
            ));
        }
        if step.right_pivot >= right_clause.len() {
            return Err(format!(
                "node `{node_name}`: witness step {step_idx} right pivot index {} is out of range for clause of length {}",
                step.right_pivot,
                right_clause.len()
            ));
        }

        let l_lit = &left_clause[step.left_pivot];
        let r_lit = &right_clause[step.right_pivot];
        if l_lit.positive == r_lit.positive {
            return Err(format!(
                "node `{node_name}`: witness step {step_idx} pivots have identical polarity ({})",
                if l_lit.positive {
                    "positive"
                } else {
                    "negative"
                }
            ));
        }

        let chain_step = if resolution_atoms_match(&l_lit.atom, &r_lit.atom) {
            if l_lit.positive {
                let expected: Vec<_> = left_clause
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| *idx != step.left_pivot)
                    .chain(
                        right_clause
                            .iter()
                            .enumerate()
                            .filter(|(idx, _)| *idx != step.right_pivot),
                    )
                    .map(|(_, lit)| lit.clone())
                    .collect();
                ChainStep {
                    kind: Kind::Resolution(step.left_pivot, step.right_pivot),
                    left: left_parent,
                    right: right_parent,
                    conclusion: expected,
                }
            } else {
                let expected: Vec<_> = right_clause
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| *idx != step.right_pivot)
                    .chain(
                        left_clause
                            .iter()
                            .enumerate()
                            .filter(|(idx, _)| *idx != step.left_pivot),
                    )
                    .map(|(_, lit)| lit.clone())
                    .collect();
                ChainStep {
                    kind: Kind::Resolution(step.right_pivot, step.left_pivot),
                    left: right_parent,
                    right: left_parent,
                    conclusion: expected,
                }
            }
        } else if l_lit.positive {
            single_first_order_resolvent_at_pivots(
                left_clause,
                right_clause,
                left_parent,
                right_parent,
                step.left_pivot,
                step.right_pivot,
                limits,
            )
            .map_err(|err| {
                format!("node `{node_name}`: witness step {step_idx} FO resolution failed: {err}")
            })?
        } else {
            single_first_order_resolvent_at_pivots(
                right_clause,
                left_clause,
                right_parent,
                left_parent,
                step.right_pivot,
                step.left_pivot,
                limits,
            )
            .map_err(|err| {
                format!("node `{node_name}`: witness step {step_idx} FO resolution failed: {err}")
            })?
        };

        step_clauses.push(chain_step.conclusion.clone());
        chain_steps.push(chain_step);
    }

    let last_step = chain_steps
        .last()
        .ok_or_else(|| format!("node `{node_name}`: avatar_resolution_chain witness is empty"))?;
    if !clauses_alpha_equiv(&last_step.conclusion, &[]) {
        return Err(format!(
            "node `{node_name}`: witness resolution chain does not conclude in the empty clause (concludes in {} literals)",
            last_step.conclusion.len()
        ));
    }
    compact_resolution_chain(chain_steps)
        .ok_or_else(|| format!("node `{node_name}`: witness resolution chain compaction failed"))
}

fn materialize_avatar_resolution_chain(
    nodes: &mut Vec<WireNode>,
    steps: &[ChainStep],
) -> Result<(Kind, Vec<Literal>, Vec<usize>), String> {
    let mut intermediate = Vec::new();
    for (position, step) in steps.iter().enumerate() {
        let left = match step.left {
            ChainParent::Original(index) => index,
            ChainParent::Step(index) => intermediate
                .get(index)
                .copied()
                .ok_or_else(|| format!("invalid AVATAR resolution step {index}"))?,
        };
        let right = match step.right {
            ChainParent::Original(index) => index,
            ChainParent::Step(index) => intermediate
                .get(index)
                .copied()
                .ok_or_else(|| format!("invalid AVATAR resolution step {index}"))?,
        };
        if position + 1 == steps.len() {
            return Ok((
                step.kind.clone(),
                step.conclusion.clone(),
                vec![left, right],
            ));
        }
        let index = nodes.len();
        if index >= MAX_NODES {
            return Err("expanded DAG node ceiling".into());
        }
        nodes.push(WireNode {
            clause: step.conclusion.clone(),
            parents: vec![left, right],
            kind: step.kind.clone(),
        });
        intermediate.push(index);
    }
    Err("empty AVATAR resolution chain".into())
}

fn verify_definition_renaming_transport(
    node: &crate::cnf_dag::Node<'_>,
    dag: &crate::cnf_dag::Dag<'_>,
    symbols: &SymbolTable,
    limits: VerificationLimits,
) -> Result<(), String> {
    let mut transport_symbols = symbols.clone();
    let mut parent_indices = Vec::with_capacity(node.parents.len());
    let mut parents = Vec::with_capacity(node.parents.len());
    let mut proof_var_names = HashMap::with_capacity(node.parents.len() + 1);
    for parent in &node.parents {
        let index = dag
            .by_name
            .get(parent.name)
            .copied()
            .ok_or_else(|| format!("missing definition-renaming parent `{}`", parent.name))?;
        let (formula, names) = lower_annotated_with_var_names(
            &mut transport_symbols,
            dag.nodes[index].formula,
            limits,
        )
        .map_err(|verdict| verdict.to_string())?;
        parent_indices.push(index);
        parents.push(formula);
        proof_var_names.insert(index, names);
    }
    let conclusion_index = dag
        .by_name
        .get(node.name)
        .copied()
        .ok_or_else(|| format!("missing definition-renaming conclusion `{}`", node.name))?;
    let (conclusion, names) =
        lower_annotated_with_var_names(&mut transport_symbols, node.formula, limits)
            .map_err(|verdict| verdict.to_string())?;
    proof_var_names.insert(conclusion_index, names);
    match verify_definition_renaming(
        &parents,
        &conclusion,
        dag,
        &parent_indices,
        &proof_var_names,
        limits,
    ) {
        KernelVerdict::Certified => Ok(()),
        verdict => Err(format!(
            "node `{}`: definition-renaming transport is {verdict}",
            node.name
        )),
    }
}

fn extend_ac_equality_nodes(
    nodes: &mut Vec<WireNode>,
    background_nodes: &mut HashSet<usize>,
    synthetic_background: &mut HashSet<usize>,
    cited: &[usize],
    background_inputs: &[usize],
    inputs: &[Vec<Literal>],
) -> Result<Vec<usize>, String> {
    let mut equality_nodes = cited.to_vec();
    for &input_index in background_inputs {
        let Some(clause) = inputs.get(input_index) else {
            continue;
        };
        if equality_nodes
            .iter()
            .any(|index| nodes[*index].clause == *clause)
        {
            continue;
        }
        let existing = nodes.iter().enumerate().find_map(|(index, node)| {
            matches!(node.kind, Kind::IndexedInput(found) if found == input_index).then_some(index)
        });
        let node_index = if let Some(index) = existing {
            index
        } else {
            let index = nodes.len();
            if index >= MAX_NODES {
                return Err("expanded DAG node ceiling".into());
            }
            nodes.push(WireNode {
                clause: clause.clone(),
                parents: Vec::new(),
                kind: Kind::IndexedInput(input_index),
            });
            synthetic_background.insert(index);
            index
        };
        background_nodes.insert(node_index);
        equality_nodes.push(node_index);
    }
    Ok(equality_nodes)
}

#[allow(clippy::too_many_arguments)]
fn background_ac_superposition_transport(
    nodes: &mut Vec<WireNode>,
    background_nodes: &mut HashSet<usize>,
    synthetic_background: &mut HashSet<usize>,
    background_inputs: &[usize],
    inputs: &[Vec<Literal>],
    source_parent: usize,
    target_parent: usize,
    conclusion: &[Literal],
    limits: VerificationLimits,
) -> Result<Option<(Certificate, usize, usize)>, String> {
    let left = nodes[source_parent].clause.clone();
    let right = nodes[target_parent].clause.clone();
    let equality_nodes = extend_ac_equality_nodes(
        nodes,
        background_nodes,
        synthetic_background,
        &[],
        background_inputs,
        inputs,
    )?;
    let equalities: Vec<(usize, &[Literal])> = equality_nodes
        .iter()
        .map(|index| (*index, &nodes[*index].clause[..]))
        .collect();
    let mut left_variants = find_demod_variants(&left, &equalities, limits)
        .ok_or("background AC-superposition left-variant search exhausted its fuel")?;
    let mut right_variants = find_demod_variants(&right, &equalities, limits)
        .ok_or("background AC-superposition right-variant search exhausted its fuel")?;
    let mut found =
        find_ac_superposition_variant(&left_variants, &right_variants, conclusion, limits, 32);
    if found.is_none() {
        left_variants = find_ranked_demod_variants(&left, &equalities, conclusion, limits)
            .ok_or("ranked background AC-superposition left-variant search exhausted its fuel")?;
        right_variants = find_ranked_demod_variants(&right, &equalities, conclusion, limits)
            .ok_or("ranked background AC-superposition right-variant search exhausted its fuel")?;
        found = find_ac_superposition_variant(
            &left_variants,
            &right_variants,
            conclusion,
            limits,
            MAX_AC_VARIANT_PAIR_BUDGET,
        );
    }
    if found.as_ref().is_some_and(|(certificate, _, _, _)| {
        !ac_output_transport_possible(&certificate.conclusion, conclusion, true, limits)
    }) {
        found = None;
    }
    let Some((certificate, flipped, left_index, right_index)) = found else {
        return Ok(None);
    };
    drop(equalities);
    let left_index = materialize_demod_variant(
        nodes,
        source_parent,
        &left,
        &left_variants[left_index].chain,
        limits,
    )?;
    let right_index = materialize_demod_variant(
        nodes,
        target_parent,
        &right,
        &right_variants[right_index].chain,
        limits,
    )?;
    let (source_index, target_index) = if flipped {
        (right_index, left_index)
    } else {
        (left_index, right_index)
    };
    Ok(Some((certificate, source_index, target_index)))
}

pub struct DagRequestProfile {
    pub bytes: Vec<u8>,
    pub node_count: usize,
    pub token_count: usize,
    pub prep_ms: u64,
    pub search_ms: u64,
    pub encode_ms: u64,
}

/// Diagnostic V1 bridge request that also returns every observed AVATAR
/// saturation attempt for the supplied limits. It executes the same lowering
/// as [`dag_request`]; the observation vector is ignored by production paths.
pub fn diagnostic_dag_request_profile(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
) -> DagRequestDiagnostics {
    let (problem, proof) = match (resolved_problem_snapshot(problem), owned_snapshot(proof)) {
        (Ok(problem), Ok(proof)) => (problem, proof),
        (Err(error), _) | (_, Err(error)) => {
            return DagRequestDiagnostics {
                result: Err(error),
                avatar_saturations: Vec::new(),
            };
        }
    };
    let mut avatar_saturations = Vec::new();
    let result = dag_request_profiled_with_avatar_diagnostics(
        problem.problem(),
        proof.problem(),
        source,
        limits,
        WireVersion::V1,
        Some(&mut avatar_saturations),
        None,
    );
    DagRequestDiagnostics {
        result,
        avatar_saturations,
    }
}

/// Diagnostic V1 bridge request with an opt-in per-formula input-selection
/// trace and per-leaf strict/bridge alignment record. This uses the same
/// lowering and request encoder as [`dag_request`]; production calls do not
/// allocate or consult this trace.
pub fn diagnostic_dag_request_profile_with_input_trace(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
) -> DagRequestInputDiagnostics {
    let (problem, proof) = match (resolved_problem_snapshot(problem), owned_snapshot(proof)) {
        (Ok(problem), Ok(proof)) => (problem, proof),
        (Err(error), _) | (_, Err(error)) => {
            return DagRequestInputDiagnostics {
                result: Err(error),
                avatar_saturations: Vec::new(),
                problem_inputs: Vec::new(),
                leaf_alignments: Vec::new(),
            };
        }
    };
    let mut avatar_saturations = Vec::new();
    let mut input_trace = DagRequestInputTraceBuilder::default();
    let result = dag_request_profiled_with_avatar_diagnostics(
        problem.problem(),
        proof.problem(),
        source,
        limits,
        WireVersion::V1,
        Some(&mut avatar_saturations),
        Some(&mut input_trace),
    );
    DagRequestInputDiagnostics {
        result,
        avatar_saturations,
        problem_inputs: input_trace.problem_inputs,
        leaf_alignments: input_trace.leaf_alignments,
    }
}

pub fn dag_request(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
) -> Result<(Vec<u8>, usize), String> {
    dag_request_profiled(problem, proof, source, limits, WireVersion::V1)
        .map(|prof| (prof.bytes, prof.node_count))
}

/// Synthesize a host-only Wire-v2 measurement request.
///
/// This does **not** produce a certificate accepted by the current runtime:
/// `first_order_core.rs` has only a verified V1 decoder. Use this function for
/// shape/token census work, not production or formal-verifier dispatch.
pub fn dag_request_v2(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
) -> Result<(Vec<u8>, usize), String> {
    dag_request_profiled(problem, proof, source, limits, WireVersion::V2)
        .map(|prof| (prof.bytes, prof.node_count))
}

pub fn dag_request_bytes(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
) -> Result<(Vec<u8>, usize), String> {
    dag_request(problem, proof, source, limits)
}

fn dag_request_profiled(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    wire_version: WireVersion,
) -> Result<DagRequestProfile, String> {
    dag_request_profiled_with_avatar_diagnostics(
        problem,
        proof,
        source,
        limits,
        wire_version,
        None,
        None,
    )
}

fn dag_request_profiled_with_avatar_diagnostics(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    wire_version: WireVersion,
    mut avatar_saturations: Option<&mut Vec<AvatarSaturationObservation>>,
    mut input_trace: Option<&mut DagRequestInputTraceBuilder>,
) -> Result<DagRequestProfile, String> {
    let t_prep_start = Instant::now();
    if !problem.includes.is_empty() || !proof.includes.is_empty() {
        return Err("unresolved includes".into());
    }
    if problem.formulas.len() > MAX_NODES || proof.formulas.len() > MAX_NODES {
        return Err("DAG node ceiling".into());
    }
    if proof
        .formulas
        .iter()
        .any(|formula| formula.role().is_type_declaration())
    {
        return Err("TPTP type declarations in proofs are unsupported by the Verus bridge".into());
    }
    let mut signatures = HashMap::new();
    let dag = build_dag(proof, limits).map_err(|v| v.to_string())?;
    if dag.nodes.iter().any(|node| {
        matches!(
            node.rule,
            Some(
                "avatar_split_clause"
                    | "avatar_component_clause"
                    | "avatar_branch_refutation"
                    | "avatar_sat_refutation"
            )
        )
    }) {
        check_avatar_structure(problem, proof, limits).map_err(|verdict| verdict.to_string())?;
    }
    let avatar_sat_roots: Vec<_> = dag
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(index, node)| (node.rule == Some("avatar_sat_refutation")).then_some(index))
        .collect();
    let mut avatar_sat_ancestors: HashMap<usize, HashSet<usize>> = HashMap::new();
    for &root_index in &avatar_sat_roots {
        let mut ancestors = HashSet::new();
        let mut pending = vec![root_index];
        while let Some(index) = pending.pop() {
            if !ancestors.insert(index) {
                continue;
            }
            pending.extend(
                dag.nodes[index]
                    .parents
                    .iter()
                    .filter_map(|parent| dag.by_name.get(parent.name).copied()),
            );
        }
        avatar_sat_ancestors.insert(root_index, ancestors);
    }
    let mut avatar_ancestors = HashSet::new();
    for ancestors in avatar_sat_ancestors.values() {
        avatar_ancestors.extend(ancestors.iter().copied());
    }
    if let Some(node) = dag.nodes.iter().enumerate().find_map(|(index, node)| {
        (matches!(
            node.rule,
            Some(
                "avatar_split_clause"
                    | "avatar_component_clause"
                    | "avatar_branch_refutation"
                    | "avatar_sat_refutation"
            )
        ) && !avatar_ancestors.contains(&index))
        .then_some(node)
    }) {
        return Err(format!(
            "AVATAR node `{}` is disconnected from every AVATAR SAT root",
            node.name
        ));
    }
    let mut symbols = SymbolTable::new();
    let mut inputs = Vec::new();
    // Clausified clause positions per problem formula, in problem
    // order. CNF formulas map to their single lowered clause; FOF
    // premises and conjectures (clausified under negation, via the
    // producer's own clausifier) may map to several. Leaf binding uses
    // this map for kind-21 positions.
    let mut input_indices: Vec<Vec<usize>> = Vec::new();
    let mut premise_skip_reasons: Vec<Option<PremiseSkipReason>> = Vec::new();
    let may_need_background_ac = dag.nodes.iter().any(|node| {
        matches!(
            node.rule,
            Some(
                "superposition"
                    | "paramodulation"
                    | "paramodulate"
                    | "paramod"
                    | "ac_superposition"
            )
        )
    });

    let problem_formula_names: HashSet<&str> = problem
        .formulas
        .iter()
        .map(|formula| formula.name())
        .collect();
    let mut direct_citations: HashMap<&str, Vec<FormulaRole>> = HashMap::new();
    let mut provenance_citations: HashMap<&str, Vec<FormulaRole>> = HashMap::new();
    let mut anonymous_citation_roles = Vec::new();
    for formula in &proof.formulas {
        if let Some((_, name)) = formula
            .annotations()
            .and_then(|annotations| annotations.file_source())
        {
            if name == "unknown" {
                anonymous_citation_roles.push(formula.role());
            } else if problem_formula_names.contains(name) {
                direct_citations
                    .entry(name)
                    .or_default()
                    .push(formula.role());
            } else {
                // Strict leaf matching uses annotations' original formula names
                // only when no problem formula has the cited top-level name.
                provenance_citations
                    .entry(name)
                    .or_default()
                    .push(formula.role());
            }
        }
    }

    for f in &problem.formulas {
        if !f.role().is_premise()
            && !matches!(
                f.role(),
                FormulaRole::NegatedConjecture | FormulaRole::Conjecture
            )
        {
            return Err("unsupported problem role".into());
        }

        // Lazy inclusion mirrors strict leaf matching's candidate rules: an
        // anonymous source may bind to any role-compatible formula; a named
        // citation binds to same-named formulas if any exist, and otherwise to
        // formulas whose own provenance annotation carries that cited name.
        let role_matches = |roles: &[FormulaRole]| {
            roles
                .iter()
                .any(|role| leaf_matching::roles_compatible(*role, f.role()))
        };
        let cited_by_name = direct_citations
            .get(f.name())
            .is_some_and(|roles| role_matches(roles));
        let cited_by_provenance = f
            .annotations()
            .and_then(|annotations| annotations.file_source())
            .and_then(|(_, original_name)| provenance_citations.get(original_name))
            .is_some_and(|roles| role_matches(roles));
        let ordinarily_included = f.is_cnf()
            || f.role() == FormulaRole::Conjecture
            || f.role() == FormulaRole::NegatedConjecture
            || role_matches(&anonymous_citation_roles)
            || cited_by_name
            || cited_by_provenance;
        // The bridge's omitted-parent AC fallback needs uncited problem
        // commutativity/associativity axioms. Lower clause-shaped FOF AC
        // axioms on a cloned symbol table to classify them, but do not pay the
        // definitional-clausification cost for the rest of a large library.
        let uncited_background_ac = may_need_background_ac
            && !ordinarily_included
            && f.role().is_premise()
            && is_fof_background_ac_candidate(f);
        let is_cited = ordinarily_included || uncited_background_ac;
        let trace_index = input_trace.as_deref_mut().map(|trace| {
            let mut triggers = Vec::new();
            if f.is_cnf() {
                triggers.push(InputInclusionTrigger::UnconditionalCnf);
            }
            if f.role() == FormulaRole::Conjecture || f.role() == FormulaRole::NegatedConjecture {
                triggers.push(InputInclusionTrigger::GoalRole);
            }
            if role_matches(&anonymous_citation_roles) {
                triggers.push(InputInclusionTrigger::AnonymousRoleCitation);
            }
            if cited_by_name {
                triggers.push(InputInclusionTrigger::DirectNameCitation);
            }
            if cited_by_provenance {
                triggers.push(InputInclusionTrigger::OriginalNameProvenanceCitation);
            }
            if uncited_background_ac {
                triggers.push(InputInclusionTrigger::UncitedBackgroundAcRuleAndShape);
            }
            let (source_path, original_formula_name) = f
                .annotations()
                .and_then(|annotations| annotations.file_source())
                .map(|(path, original)| (Some(path.to_owned()), Some(original.to_owned())))
                .unwrap_or((None, None));
            let dialect = if f.is_cnf() {
                "cnf"
            } else if f.is_fof() {
                "fof"
            } else {
                "other"
            };
            let decision_index = trace.problem_inputs.len();
            trace.problem_inputs.push(ProblemInputSelectionDecision {
                problem_formula_index: decision_index,
                formula_name: f.name().to_owned(),
                role: f.role().as_str().to_owned(),
                dialect: dialect.to_owned(),
                source_path,
                original_formula_name,
                triggers,
                selected_for_lowering: is_cited,
                clausified_clause_count: None,
                wire_supported_clause_count: None,
                wire_filtered_clause_count: None,
                provisional_input_positions: Vec::new(),
                final_input_positions: Vec::new(),
                skip_reason: None,
                background_ac_prefilter_candidate: uncited_background_ac,
                background_ac_clause_selected: false,
                background_ac_input_in_root_ancestry: false,
            });
            decision_index
        });
        if !is_cited {
            if let (Some(trace), Some(index)) = (input_trace.as_deref_mut(), trace_index) {
                trace.problem_inputs[index].skip_reason =
                    Some(InputSelectionSkipReason::NotSelected);
            }
            input_indices.push(vec![]);
            premise_skip_reasons.push(Some(PremiseSkipReason::ZeroClauses));
            continue;
        }
        if f.is_cnf() && f.role() != FormulaRole::Conjecture {
            // A premise outside the encodable fragment (arity > 2,
            // interpreted symbols) is skipped rather than failing the
            // whole proof: if a leaf actually binds to it, leaf binding
            // below fails closed on the empty index set.
            match supported_clause_versioned(&mut symbols, f, limits, wire_version) {
                Ok(clause) => {
                    for l in &clause {
                        register_signatures(&Formula::Atom(l.atom.clone()), &mut signatures)?;
                    }
                    let input_position = inputs.len();
                    input_indices.push(vec![inputs.len()]);
                    inputs.push(clause);
                    premise_skip_reasons.push(None);
                    if let (Some(trace), Some(index)) = (input_trace.as_deref_mut(), trace_index) {
                        let decision = &mut trace.problem_inputs[index];
                        decision.clausified_clause_count = Some(1);
                        decision.wire_supported_clause_count = Some(1);
                        decision.wire_filtered_clause_count = Some(0);
                        decision.provisional_input_positions.push(input_position);
                    }
                }
                Err(err) => {
                    let (max_p, max_f) = lower_annotated(&mut symbols.clone(), f, limits)
                        .map(|lowered| formula_max_arities_core(&lowered))
                        .unwrap_or((0, 0));
                    let reason = if max_p > 2 || max_f > 2 {
                        PremiseSkipReason::ArityCeiling {
                            max_pred_arity: max_p,
                            max_func_arity: max_f,
                        }
                    } else {
                        PremiseSkipReason::UnencodableCnf(err.clone())
                    };
                    input_indices.push(vec![]);
                    premise_skip_reasons.push(Some(reason));
                    if let (Some(trace), Some(index)) = (input_trace.as_deref_mut(), trace_index) {
                        let decision = &mut trace.problem_inputs[index];
                        decision.clausified_clause_count = Some(1);
                        decision.wire_supported_clause_count = Some(0);
                        decision.wire_filtered_clause_count = Some(1);
                        decision.skip_reason = Some(if max_p > 2 || max_f > 2 {
                            InputSelectionSkipReason::ArityFiltered {
                                max_predicate_arity: max_p,
                                max_function_arity: max_f,
                            }
                        } else {
                            InputSelectionSkipReason::UnencodableCnf(err)
                        });
                    }
                }
            }
            continue;
        }
        let lowered = match lower_annotated(&mut symbols, f, limits) {
            Ok(lowered) => lowered,
            Err(verdict) => {
                let error = verdict.to_string();
                if let (Some(trace), Some(index)) = (input_trace.as_deref_mut(), trace_index) {
                    trace.problem_inputs[index].skip_reason =
                        Some(InputSelectionSkipReason::LoweringError(error.clone()));
                }
                return Err(error);
            }
        };
        let formula = if f.role() == FormulaRole::Conjecture {
            Formula::neg(lowered)
        } else {
            lowered
        };
        let mut id_gen = mrs_core::clause::ClauseIdGen::new();
        let clauses = mrs_cnf::clausify(&formula, &mut symbols, &mut id_gen, f.name(), "axiom");
        let clausified_clause_count = clauses.len();
        // Zero clausified clauses (or all skipped as unencodable) map
        // to an empty index set; leaf binding fails closed if used.
        let mut indices = Vec::new();
        let mut max_pred_ar = 0usize;
        let mut max_func_ar = 0usize;
        for clause in clauses {
            // Skip clauses outside the encodable fragment (arity > 2);
            // see the CNF branch above for the fail-closed-at-binding
            // contract.
            let mut converted = Vec::with_capacity(clause.literals.len());
            let mut supported = true;
            for l in clause.literals {
                // Kernel `Literal` wraps the same `Atom`/`Term` types as
                // `mrs_core::Literal`; convert field-wise.
                let lit = Literal {
                    positive: l.positive,
                    atom: l.atom,
                };
                if check_supported_literal_versioned(&lit, wire_version).is_err() {
                    supported = false;
                    let (p_ar, f_ar) = atom_max_arities(&lit.atom);
                    max_pred_ar = max_pred_ar.max(p_ar);
                    max_func_ar = max_func_ar.max(f_ar);
                    break;
                }
                converted.push(lit);
            }
            if !supported {
                continue;
            }
            for lit in &converted {
                register_signatures(&Formula::Atom(lit.atom.clone()), &mut signatures)?;
            }
            indices.push(inputs.len());
            inputs.push(converted);
        }
        let skip_reason = if indices.is_empty() {
            if max_pred_ar > 2 || max_func_ar > 2 {
                Some(PremiseSkipReason::ArityCeiling {
                    max_pred_arity: max_pred_ar,
                    max_func_arity: max_func_ar,
                })
            } else {
                Some(PremiseSkipReason::ZeroClauses)
            }
        } else {
            None
        };
        if let (Some(trace), Some(index)) = (input_trace.as_deref_mut(), trace_index) {
            let decision = &mut trace.problem_inputs[index];
            decision.clausified_clause_count = Some(clausified_clause_count);
            decision.wire_supported_clause_count = Some(indices.len());
            decision.wire_filtered_clause_count =
                Some(clausified_clause_count.saturating_sub(indices.len()));
            decision.provisional_input_positions = indices.clone();
            decision.skip_reason = match (clausified_clause_count, skip_reason.as_ref()) {
                (0, Some(PremiseSkipReason::ZeroClauses)) => {
                    Some(InputSelectionSkipReason::ZeroClausifiedClauses)
                }
                (
                    _,
                    Some(PremiseSkipReason::ArityCeiling {
                        max_pred_arity,
                        max_func_arity,
                    }),
                ) => Some(InputSelectionSkipReason::AllClausesFiltered {
                    clausified_clause_count,
                    max_predicate_arity: *max_pred_arity,
                    max_function_arity: *max_func_arity,
                }),
                (count, Some(PremiseSkipReason::ZeroClauses)) if count > 0 => {
                    Some(InputSelectionSkipReason::AllClausesFiltered {
                        clausified_clause_count: count,
                        max_predicate_arity: max_pred_ar,
                        max_function_arity: max_func_ar,
                    })
                }
                _ => None,
            };
        }
        input_indices.push(indices);
        premise_skip_reasons.push(skip_reason);
    }
    let background_ac_inputs: Vec<usize> = inputs
        .iter()
        .enumerate()
        .filter_map(|(index, clause)| is_ac_axiom_clause(clause).then_some(index))
        .collect();
    if let Some(trace) = input_trace.as_deref_mut() {
        for decision in &mut trace.problem_inputs {
            if decision.background_ac_prefilter_candidate {
                decision.background_ac_clause_selected = decision
                    .provisional_input_positions
                    .iter()
                    .any(|position| background_ac_inputs.contains(position));
            }
        }
    }
    // Mirror the strict kernel's definition-introduction bookkeeping:
    // `known_symbols` starts from the problem formulas and grows with
    // every processed proof node, so `verify_definition` sees exactly
    // the freshness context the kernel verdict was based on.
    let mut known_symbols: HashSet<String> = HashSet::new();
    for f in &problem.formulas {
        collect_all_symbols(f, &mut known_symbols);
    }
    let mut defined_symbols: HashSet<String> = HashSet::new();
    let mut defined = collect_equational_definition_substitutions(&dag, &mut symbols, limits)?;
    // Wire indices of definition nodes eliminated to reflexivity nodes.
    // A demodulation chain may cite such a parent without using it: its
    // rewrite is already applied syntactically after substitution.
    let mut definition_nodes: HashSet<usize> = HashSet::new();
    // Synthetic nodes introduced while lowering definitions, including
    // IndexedInput clause aliases and identity transports that collapse only
    // because a definition parent was substituted. These may be removed when
    // the root does not depend on them.
    let mut synthetic_definition_nodes: HashSet<usize> = HashSet::new();
    // Original AVATAR SAT-root ancestors may be redundant in the synthesized
    // ordinary DAG. Track only that source-proof closure for pruning; genuine
    // disconnected nodes remain and are rejected by the Verus DAG contract.
    let mut synthetic_avatar_nodes: HashSet<usize> = HashSet::new();
    // IndexedInput nodes added for uncited problem AC premises. Only those in
    // the root closure survive pruning; all others are adapter auxiliaries.
    let mut background_ac_nodes: HashSet<usize> = HashSet::new();
    let mut synthetic_background_ac_nodes: HashSet<usize> = HashSet::new();
    // A non-clause FOF leaf expands into one IndexedInput node per
    // clausified clause. Keep the expansion groups explicit so an unused
    // sibling can be pruned only when another clause from the same genuine
    // proof leaf is in the root ancestor closure.
    let mut synthetic_input_groups: Vec<Vec<usize>> = Vec::new();
    // Clausified clause nodes per proof node name, for FOF leaves and
    // their transformation chains (fof_nnf_transformation /
    // skolemisation / negated_conjecture alias their parent's set).
    let mut clause_sets: HashMap<String, Vec<usize>> = HashMap::new();
    let mut raw_clauses: HashMap<String, Vec<Literal>> = HashMap::new();
    let mut avatar_environments: HashMap<String, AvatarMarkerEnvironment> = HashMap::new();
    let mut nodes: Vec<WireNode> = Vec::new();
    // Wire nodes emitted while lowering each proof-DAG node, indexed by DAG
    // node position. Each AVATAR SAT root authorizes only the wire nodes
    // emitted for its own source-DAG ancestor closure.
    let mut lowered_wire_nodes: Vec<Vec<usize>> = vec![Vec::new(); dag.nodes.len()];
    let mut indices = HashMap::new();
    let prep_ms = t_prep_start.elapsed().as_millis() as u64;
    let t_search_start = Instant::now();
    for index in &dag.topo {
        let node = &dag.nodes[*index];
        let avatar_ancestor = avatar_ancestors.contains(index);
        let avatar_node_start = nodes.len();
        // The parser-owned input is immutable for the duration of this call;
        // Rust's shared borrow prevents concurrent mutation while the adapter
        // validates and lowers this node.
        let node_formula = node.formula;
        if node
            .formula
            .annotations()
            .is_some_and(|a| !a.parent_refs_well_formed())
        {
            return Err("unsupported parent pedigree".into());
        }
        if !node.parents.is_empty() {
            let annotation = node_formula
                .annotations()
                .ok_or("missing inference annotation")?;
            let GeneralTerm::Function(_, args) = &annotation.source else {
                return Err("unsupported inference source".into());
            };
            let Some(GeneralTerm::List(parents)) = args.get(2) else {
                return Err("malformed inference parents".into());
            };
            if !parents.iter().all(|p| matches!(p, GeneralTerm::Word(_))) {
                return Err("nested/annotated inference parents require explicit replay".into());
            }
        }
        let parents: Vec<usize> = node
            .parents
            .iter()
            .map(|p| {
                if p.negated {
                    return Err("negated pedigree is unsupported".into());
                }
                indices
                    .get(p.name)
                    .copied()
                    .ok_or_else(|| "missing/forward parent".into())
            })
            .collect::<Result<_, String>>()?;
        let cited_parents = parents.clone();
        // FOF transformation-chain nodes carry no clause content beyond
        // their parent's clausification (the clausifier already applied
        // NNF, skolemization, and conjecture negation when the leaf
        // clauses were built), so they alias the parent's clause set
        // instead of emitting a node.
        if matches!(
            node.rule,
            Some("fof_nnf_transformation")
                | Some("skolemisation")
                | Some("skolemize")
                | Some("negated_conjecture")
        ) && parents.len() == 1
        {
            let set = clause_sets
                .get(node.parents[0].name)
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "node `{}`: transformation parent has no clausified clauses",
                        node.name
                    )
                })?;
            let first = *set.first().ok_or_else(|| {
                format!(
                    "node `{}`: transformation parent has no clausified clauses",
                    node.name
                )
            })?;
            clause_sets.insert(node.name.to_string(), set);
            indices.insert(node.name, first);
            collect_all_symbols(node_formula, &mut known_symbols);
            continue;
        }
        // Definitional CNF replaces selected FOF subformulas with fresh
        // predicates before producing the source premise's final clause set.
        // Both the strict rule relation and the cited definition expansions
        // are already available in the host layer. Reuse the source's exact
        // clausified set rather than pretending that definition_renaming is a
        // new decoded-IR inference rule. The generated definition IndexedInput
        // nodes remain synthetic and are pruned only by the existing closure
        // rules when the exact source clauses, not the aliases, reach the root.
        if node.rule == Some("definition_renaming") && parents.len() >= 2 {
            verify_definition_renaming_transport(node, &dag, &symbols, limits)?;
            let source = clause_sets
                .get(node.parents[0].name)
                .cloned()
                .ok_or_else(|| {
                    format!(
                        "node `{}`: definition-renaming source has no clausified clauses",
                        node.name
                    )
                })?;
            for parent in &node.parents[1..] {
                let definition_set = clause_sets.get(parent.name).ok_or_else(|| {
                    format!(
                        "node `{}`: definition-renaming parent `{}` has no clausified clauses",
                        node.name, parent.name
                    )
                })?;
                if definition_set.is_empty()
                    || definition_set.iter().any(|definition_index| {
                        !source.iter().any(|source_index| {
                            nodes[*definition_index].clause == nodes[*source_index].clause
                        })
                    })
                {
                    return Err(format!(
                        "node `{}`: definition-renaming parent `{}` is not represented by the source clause set",
                        node.name, parent.name
                    ));
                }
            }
            let first = *source.first().ok_or_else(|| {
                format!(
                    "node `{}`: definition-renaming source has no clauses",
                    node.name
                )
            })?;
            clause_sets.insert(node.name.to_string(), source);
            indices.insert(node.name, first);
            collect_all_symbols(node_formula, &mut known_symbols);
            continue;
        }
        // Parentless equational definitions are verified exactly as in
        // the strict kernel, then eliminated by substitution (see
        // `DefinedSubstitutions`); every other definition shape fails
        // closed here instead of falling through to leaf matching.
        let mut is_definition = false;
        if node.parents.is_empty()
            && node
                .formula
                .annotations()
                .is_some_and(is_introduced_definition)
        {
            let annotations = node_formula
                .annotations()
                .ok_or("definition node lacks annotations")?;
            match verify_definition(node, annotations, &known_symbols, &mut defined_symbols) {
                KernelVerdict::Certified => is_definition = true,
                verdict => return Err(verdict.to_string()),
            }
        }
        // FOF leaves that are not restricted clauses (outer-universal
        // disjunctions) bind to the clausified clauses of the matched
        // problem premise (inputs were clausified above), one
        // IndexedInput node per clause. The strict leaf check runs
        // first, so provenance/role/formula matching is identical to
        // the kernel verdict. Clause-shaped FOF leaves keep the
        // pre-existing supported_clause path below.
        if !is_definition
            && parents.is_empty()
            && node_formula.is_fof()
            && node_formula
                .annotations()
                .is_some_and(|a| a.file_source().is_some())
            && (node.role == FormulaRole::Conjecture
                || supported_clause_versioned(
                    &mut symbols.clone(),
                    node_formula,
                    limits,
                    wire_version,
                )
                .is_err())
        {
            let premise = match verify_leaf(node, problem, source, &mut symbols, limits) {
                Ok(premise) => premise,
                Err(verdict) => {
                    let detail = verdict.to_string();
                    record_leaf_input_alignment(
                        &mut input_trace,
                        node,
                        None,
                        None,
                        false,
                        Vec::new(),
                        Some(detail.clone()),
                    );
                    return Err(detail);
                }
            };
            let mut alternative_match_used = false;
            let matched_premise = if input_indices
                .get(premise)
                .is_none_or(|indices| indices.is_empty())
            {
                match find_alternative_encodable_premise(
                    node,
                    problem,
                    &input_indices,
                    premise,
                    source,
                    &mut symbols,
                    limits,
                ) {
                    Ok(Some(alternative)) => {
                        alternative_match_used = alternative != premise;
                        alternative
                    }
                    Ok(None) => premise,
                    Err(verdict) => {
                        let detail = verdict.to_string();
                        record_leaf_input_alignment(
                            &mut input_trace,
                            node,
                            Some(premise),
                            None,
                            false,
                            Vec::new(),
                            Some(format!("alternative search: {detail}")),
                        );
                        return Err(detail);
                    }
                }
            } else {
                premise
            };
            let Some(formula_input_positions) = input_indices.get(matched_premise) else {
                let detail = "missing clausified premise".to_owned();
                record_leaf_input_alignment(
                    &mut input_trace,
                    node,
                    Some(premise),
                    Some(matched_premise),
                    alternative_match_used,
                    Vec::new(),
                    Some(detail.clone()),
                );
                return Err(detail);
            };
            let formula_input_positions = formula_input_positions.clone();
            let mut wire_indices = Vec::new();
            for &input_idx in &formula_input_positions {
                if nodes.len() >= MAX_NODES {
                    return Err("expanded DAG node ceiling".into());
                }
                wire_indices.push(nodes.len());
                nodes.push(WireNode {
                    clause: inputs[input_idx].clone(),
                    parents: vec![],
                    kind: Kind::IndexedInput(input_idx),
                });
            }
            if avatar_ancestor {
                synthetic_avatar_nodes.extend(wire_indices.iter().copied());
            }
            lowered_wire_nodes[*index].extend(wire_indices.iter().copied());
            synthetic_input_groups.push(wire_indices.clone());
            let first = match wire_indices.first() {
                Some(first) => *first,
                None => {
                    let premise_name = problem
                        .formulas
                        .get(matched_premise)
                        .map(|f| f.name())
                        .unwrap_or("unknown");
                    let reason = premise_skip_reasons
                        .get(matched_premise)
                        .and_then(|r| r.as_ref());
                    let detail = match reason {
                        Some(PremiseSkipReason::ArityCeiling {
                            max_pred_arity,
                            max_func_arity,
                        }) => {
                            format!(
                                "clausified premise has no clauses (all dropped by wire-v1 arity filter on `{premise_name}`: max_pred_arity={max_pred_arity}, max_func_arity={max_func_arity})"
                            )
                        }
                        Some(PremiseSkipReason::ZeroClauses) => {
                            format!(
                                "clausified premise has no clauses (`{premise_name}` clausified to 0 clauses)"
                            )
                        }
                        Some(PremiseSkipReason::UnencodableCnf(err)) => {
                            format!(
                                "clausified premise has no clauses (`{premise_name}` unencodable in wire-v1: {err})"
                            )
                        }
                        None => "clausified premise has no clauses".into(),
                    };
                    record_leaf_input_alignment(
                        &mut input_trace,
                        node,
                        Some(premise),
                        Some(matched_premise),
                        alternative_match_used,
                        formula_input_positions,
                        Some(detail.clone()),
                    );
                    return Err(detail);
                }
            };
            record_leaf_input_alignment(
                &mut input_trace,
                node,
                Some(premise),
                Some(matched_premise),
                alternative_match_used,
                formula_input_positions,
                None,
            );
            clause_sets.insert(node.name.to_string(), wire_indices);
            indices.insert(node.name, first);
            collect_all_symbols(node_formula, &mut known_symbols);
            continue;
        }
        let raw = match supported_clause_versioned(&mut symbols, node_formula, limits, wire_version)
        {
            Ok(raw) => raw,
            Err(_e) if is_definition => {
                // Predicate (Tseitin) definitions from definitional CNF:
                // the adapter clausifier already introduced the same
                // definitions into the inputs while clausifying the
                // source premises, so the definition node's clause set
                // is exactly the input clauses mentioning the declared
                // predicate. (Clausifying the iff standalone would
                // introduce a nested definition and not match.) No such
                // input clause fails closed.
                let annotations = node_formula
                    .annotations()
                    .ok_or("definition node lacks annotations")?;
                let declared_name = declared_definition_symbol(annotations)
                    .ok_or("unsupported definition form in Verus bridge")?;
                let declared_id = symbols
                    .resolve_name(declared_name)
                    .ok_or("unsupported definition form in Verus bridge")?;
                let mut wire_indices = Vec::new();
                for (input_idx, input) in inputs.iter().enumerate() {
                    let mentions = input
                        .iter()
                        .any(|lit| matches!(&lit.atom, Atom::Pred(id, _) if *id == declared_id));
                    if !mentions {
                        continue;
                    }
                    if nodes.len() >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    wire_indices.push(nodes.len());
                    nodes.push(WireNode {
                        clause: input.clone(),
                        parents: vec![],
                        kind: Kind::IndexedInput(input_idx),
                    });
                }
                synthetic_definition_nodes.extend(wire_indices.iter().copied());
                if avatar_ancestor {
                    synthetic_avatar_nodes.extend(wire_indices.iter().copied());
                }
                lowered_wire_nodes[*index].extend(wire_indices.iter().copied());
                synthetic_input_groups.push(wire_indices.clone());
                let first = *wire_indices
                    .first()
                    .ok_or("unsupported definition form in Verus bridge")?;
                clause_sets.insert(node.name.to_string(), wire_indices);
                indices.insert(node.name, first);
                collect_all_symbols(node_formula, &mut known_symbols);
                continue;
            }
            Err(e) => return Err(format!("node `{}`: {e}", node.name)),
        };
        for l in &raw {
            register_signatures(&Formula::Atom(l.atom.clone()), &mut signatures)?;
        }
        if is_definition {
            let annotations = node_formula
                .annotations()
                .ok_or("definition node lacks annotations")?;
            let declared_name = declared_definition_symbol(annotations)
                .ok_or("definition lacks a single new_symbols declaration")?;
            let declared_id = symbols
                .resolve_name(declared_name)
                .ok_or("definition symbol was not interned")?;
            let (head_args, rhs) = match raw.as_slice() {
                [
                    Literal {
                        positive: true,
                        atom: Atom::Eq(left, right),
                    },
                ] => {
                    if let Term::App(id, args) = left
                        && *id == declared_id
                    {
                        (args.clone(), right.clone())
                    } else if let Term::App(id, args) = right
                        && *id == declared_id
                    {
                        (args.clone(), left.clone())
                    } else {
                        return Err("unsupported definition form in Verus bridge".into());
                    }
                }
                _ => return Err("unsupported definition form in Verus bridge".into()),
            };
            let mut head_vars: Vec<VarId> = Vec::new();
            for arg in &head_args {
                match arg {
                    Term::Var(v) if !head_vars.contains(v) => head_vars.push(*v),
                    _ => return Err("unsupported definition form in Verus bridge".into()),
                }
            }
            fn term_mentions(term: &Term, id: mrs_core::symbol::SymbolId) -> bool {
                match term {
                    Term::Var(_) => false,
                    Term::App(found, args) => {
                        *found == id || args.iter().any(|arg| term_mentions(arg, id))
                    }
                }
            }
            if term_mentions(&rhs, declared_id) {
                return Err("recursive definition in Verus bridge".into());
            }
            let mut fuel = limits.max_formula_nodes;
            let rhs = substitute_defined_term(&rhs, &defined, &mut fuel)?;
            defined.insert(declared_id, (head_vars, rhs));
        }
        let raw = if defined.is_empty() {
            raw
        } else {
            let mut fuel = limits.max_formula_nodes;
            substitute_defined_clause(&raw, &defined, &mut fuel)?
        };
        raw_clauses.insert(node.name.to_owned(), raw.clone());

        match node.rule {
            Some("avatar_split_clause") => {
                let info = node
                    .formula
                    .annotations()
                    .and_then(|annotations| annotations.avatar_split())
                    .ok_or_else(|| {
                        format!("node `{}`: missing AVATAR split metadata", node.name)
                    })?;
                let source_name = node
                    .parents
                    .first()
                    .ok_or_else(|| format!("node `{}`: AVATAR split lacks a parent", node.name))?
                    .name;
                let source_raw = raw_clauses.get(source_name).ok_or_else(|| {
                    format!("node `{}`: AVATAR source has no raw clause", node.name)
                })?;
                let source_environment = avatar_environments
                    .get(source_name)
                    .cloned()
                    .unwrap_or_default();
                let mut ordinary_index = 0;
                let ordinary_mask: Vec<_> = source_raw
                    .iter()
                    .map(|literal| {
                        if is_avatar_split_literal(literal, &symbols) {
                            None
                        } else {
                            let index = ordinary_index;
                            ordinary_index += 1;
                            Some(index)
                        }
                    })
                    .collect();
                let mut split_environment = source_environment.clone();
                for component in &info.components {
                    let marker = symbols.resolve_name(component.sat_var).ok_or_else(|| {
                        format!(
                            "node `{}`: AVATAR marker `{}` was not interned",
                            node.name, component.sat_var
                        )
                    })?;
                    let component_indices: HashSet<_> =
                        component.literal_indices.iter().copied().collect();
                    let complement: Vec<_> = source_raw
                        .iter()
                        .zip(&ordinary_mask)
                        .filter(|(literal, ordinary_index)| {
                            is_avatar_split_literal(literal, &symbols)
                                || ordinary_index
                                    .is_some_and(|index| !component_indices.contains(&index))
                        })
                        .map(|(literal, _)| literal.clone())
                        .collect();
                    split_environment.insert(
                        marker,
                        erase_avatar_markers(&complement, &source_environment, &symbols, false)?,
                    );
                }
                avatar_environments.insert(node.name.to_owned(), split_environment);
                let output = parents[0];
                indices.insert(node.name, output);
                clause_sets.insert(node.name.to_owned(), vec![output]);
                collect_all_symbols(node_formula, &mut known_symbols);
                continue;
            }
            Some("avatar_component_clause") => {
                let environment = avatar_environments
                    .get(node.parents[0].name)
                    .cloned()
                    .ok_or_else(|| {
                        format!(
                            "node `{}`: AVATAR component split has no marker environment",
                            node.name
                        )
                    })?;
                avatar_environments.insert(node.name.to_owned(), environment.clone());
                // Keep the component's producer-visible literal order. The
                // earlier source alias kept the unsplit clause's indices and
                // could reinterpret recorded demodulation positions against a
                // different literal. Marker erasure reconstructs the original
                // clause, so transport it with a checked literal/alpha
                // permutation or duplicate-literal condensation before exposing
                // this component to branch steps.
                let component_clause = erase_avatar_markers(&raw, &environment, &symbols, true)?;
                let parent = parents[0];
                let mut literal_fuel = limits.max_comparison_steps;
                let mut alpha_fuel = limits.max_comparison_steps;
                let output = if nodes[parent].clause == component_clause {
                    parent
                } else if let Some((order, inverse)) = literal_permutation_witness_with_fuel(
                    &nodes[parent].clause,
                    &component_clause,
                    &mut literal_fuel,
                )? {
                    let output = nodes.len();
                    if output >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: component_clause.clone(),
                        parents: vec![parent],
                        kind: Kind::LiteralPermutation { order, inverse },
                    });
                    output
                } else if let Some((swaps, order, inverse)) = alpha_permutation_witness_with_fuel(
                    &nodes[parent].clause,
                    &component_clause,
                    &mut alpha_fuel,
                )? {
                    let output = nodes.len();
                    if output >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: component_clause.clone(),
                        parents: vec![parent],
                        kind: Kind::AlphaPermutation {
                            swaps,
                            order,
                            inverse,
                        },
                    });
                    output
                } else if let Ok(certificate) =
                    condensation_certificate(&nodes[parent].clause, &component_clause, limits)
                {
                    let output = nodes.len();
                    if output >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: component_clause.clone(),
                        parents: vec![parent],
                        kind: Kind::Condensation(certificate),
                    });
                    output
                } else {
                    return Err(format!(
                        "node `{}`: AVATAR component is not a checked permutation of its source",
                        node.name
                    ));
                };
                if avatar_ancestor && output != parent {
                    synthetic_avatar_nodes.insert(output);
                }
                if output != parent {
                    lowered_wire_nodes[*index].push(output);
                }
                indices.insert(node.name, output);
                clause_sets.insert(node.name.to_owned(), vec![output]);
                collect_all_symbols(node_formula, &mut known_symbols);
                continue;
            }
            Some("avatar_branch_refutation") => {
                if parents.len() != 1 {
                    return Err(format!(
                        "node `{}`: AVATAR branch refutation requires one parent",
                        node.name
                    ));
                }
                let environment = avatar_environments
                    .get(node.parents[0].name)
                    .cloned()
                    .unwrap_or_default();
                avatar_environments.insert(node.name.to_owned(), environment);
                let output = parents[0];
                indices.insert(node.name, output);
                clause_sets.insert(node.name.to_owned(), vec![output]);
                collect_all_symbols(node_formula, &mut known_symbols);
                continue;
            }
            _ => {}
        }

        let mut marker_environment = AvatarMarkerEnvironment::new();
        for parent in &node.parents {
            let Some(parent_environment) = avatar_environments.get(parent.name) else {
                continue;
            };
            for (marker, replacement) in parent_environment {
                // The strict AVATAR validator establishes global component
                // equivalence for reused marker names. The first branch-local
                // complement is enough for host discovery; every resulting
                // ordinary step still has to replay as a checked DAG node.
                marker_environment
                    .entry(*marker)
                    .or_insert_with(|| replacement.clone());
            }
        }
        avatar_environments.insert(node.name.to_owned(), marker_environment.clone());
        let raw = erase_avatar_markers(&raw, &marker_environment, &symbols, true)?;
        let raw_conclusion = raw.clone();
        for l in &raw {
            register_signatures(&Formula::Atom(l.atom.clone()), &mut signatures)?;
        }
        // After definition elimination, steps that used a definition
        // equality as a rewrite collapse to identities: the substituted
        // conclusion is already one of the substituted parents (modulo
        // literal permutation). Emit the checked kind-19 transport for
        // exactly those nodes; all other nodes keep their existing
        // dispatch untouched.
        let identity_parent: Option<(usize, Vec<usize>, Vec<usize>)> =
            if parents.is_empty() || defined.is_empty() {
                None
            } else {
                let mut fuel = limits.max_comparison_steps;
                let mut found = None;
                for &parent_idx in &parents {
                    match literal_permutation_witness_with_fuel(
                        &nodes[parent_idx].clause,
                        &raw,
                        &mut fuel,
                    ) {
                        Ok(Some((order, inverse))) => {
                            found = Some((parent_idx, order, inverse));
                            break;
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
                found
            };
        let identity_from_synthetic_definition = identity_parent
            .as_ref()
            .is_some_and(|(parent, _, _)| synthetic_definition_nodes.contains(parent));
        let collapsed_definition_reflexivity =
            matches!(node.rule, Some("demodulation" | "equality_normalization"))
                && parents.iter().all(|index| {
                    definition_nodes.contains(index) || synthetic_definition_nodes.contains(index)
                })
                && matches!(
                    raw.as_slice(),
                    [Literal {
                        positive: true,
                        atom: Atom::Eq(left, right),
                    }] if left == right
                );
        let (kind, clause, parents) = if parents.is_empty() {
            if is_definition {
                // Self-substitution turns `d = rhs` (either orientation)
                // into the reflexivity `rhs = rhs`.
                match raw.as_slice() {
                    [
                        Literal {
                            positive: true,
                            atom: Atom::Eq(left, right),
                        },
                    ] if left == right => (Kind::Reflexivity, raw, parents),
                    _ => {
                        return Err("definition node did not eliminate to a reflexivity".into());
                    }
                }
            } else if node.rule == Some("reflexivity") && raw.len() == 1 && raw[0].positive {
                if let Atom::Eq(s, t) = &raw[0].atom
                    && s == t
                {
                    (Kind::Reflexivity, raw, parents)
                } else {
                    return Err("reflexivity requires t = t".into());
                }
            } else if node.rule == Some("excluded_middle")
                && raw.len() == 2
                && raw[0].positive != raw[1].positive
                && raw[0].atom == raw[1].atom
            {
                (Kind::ExcludedMiddle, raw, parents)
            } else if matches!(node.rule, Some("tautology") | Some("clause_tautology"))
                && is_tautology_clause(&raw)
            {
                (Kind::Tautology, raw, parents)
            } else {
                let premise = match verify_leaf(node, problem, source, &mut symbols, limits) {
                    Ok(premise) => premise,
                    Err(verdict) => {
                        let detail = verdict.to_string();
                        record_leaf_input_alignment(
                            &mut input_trace,
                            node,
                            None,
                            None,
                            false,
                            Vec::new(),
                            Some(detail.clone()),
                        );
                        return Err(detail);
                    }
                };
                let mut alternative_match_used = false;
                let matched_premise = if input_indices
                    .get(premise)
                    .is_none_or(|indices| indices.is_empty())
                {
                    match find_alternative_encodable_premise(
                        node,
                        problem,
                        &input_indices,
                        premise,
                        source,
                        &mut symbols,
                        limits,
                    ) {
                        Ok(Some(alternative)) => {
                            alternative_match_used = alternative != premise;
                            alternative
                        }
                        Ok(None) => premise,
                        Err(verdict) => {
                            let detail = verdict.to_string();
                            record_leaf_input_alignment(
                                &mut input_trace,
                                node,
                                Some(premise),
                                None,
                                false,
                                Vec::new(),
                                Some(format!("alternative search: {detail}")),
                            );
                            return Err(detail);
                        }
                    }
                } else {
                    premise
                };
                let input_idx = match input_indices
                    .get(matched_premise)
                    .and_then(|indices| indices.first())
                    .copied()
                {
                    Some(idx) => idx,
                    None => {
                        let premise_name = problem
                            .formulas
                            .get(matched_premise)
                            .map(|f| f.name())
                            .unwrap_or("unknown");
                        let reason = premise_skip_reasons
                            .get(matched_premise)
                            .and_then(|r| r.as_ref());
                        let detail = match reason {
                            Some(PremiseSkipReason::ArityCeiling {
                                max_pred_arity,
                                max_func_arity,
                            }) => {
                                format!(
                                    "missing lowered premise (dropped by wire-v1 arity filter on `{premise_name}`: max_pred_arity={max_pred_arity}, max_func_arity={max_func_arity})"
                                )
                            }
                            _ => "missing lowered premise".into(),
                        };
                        record_leaf_input_alignment(
                            &mut input_trace,
                            node,
                            Some(premise),
                            Some(matched_premise),
                            alternative_match_used,
                            Vec::new(),
                            Some(detail.clone()),
                        );
                        return Err(detail);
                    }
                };
                record_leaf_input_alignment(
                    &mut input_trace,
                    node,
                    Some(premise),
                    Some(matched_premise),
                    alternative_match_used,
                    vec![input_idx],
                    None,
                );
                let input = inputs.get(input_idx).ok_or("missing lowered premise")?;
                (Kind::IndexedInput(input_idx), input.clone(), parents)
            }
        } else if identity_parent.is_some() {
            let (parent_idx, order, inverse) = identity_parent.unwrap();
            (
                Kind::LiteralPermutation { order, inverse },
                raw.clone(),
                vec![parent_idx],
            )
        } else if collapsed_definition_reflexivity {
            // Definition substitution can collapse a cited rewrite chain into
            // a reflexive equality. Re-emit the zero-parent verified rule rather
            // than depending on the now-reflexive synthetic definition aliases.
            (Kind::Reflexivity, raw, Vec::new())
        } else if node.rule == Some("avatar_sat_refutation") {
            let root_ancestors = avatar_sat_ancestors.get(index).ok_or_else(|| {
                format!(
                    "node `{}`: missing AVATAR SAT-root ancestor closure",
                    node.name
                )
            })?;
            let mut candidate_parents: Vec<_> = root_ancestors
                .iter()
                .flat_map(|ancestor| lowered_wire_nodes[*ancestor].iter().copied())
                .collect();
            candidate_parents.sort_unstable();
            candidate_parents.dedup();
            let witness = match node.formula.annotations() {
                Some(annotations) => annotations
                    .avatar_resolution_chain()
                    .map_err(|error| format!("node `{}`: {error}", node.name))?,
                None => None,
            };
            let steps = if let Some(witness) = witness {
                let steps = replay_avatar_resolution_witness(
                    node.name,
                    &witness,
                    &candidate_parents,
                    &nodes,
                    &clause_sets,
                    limits,
                )?;
                if let Some(observations) = avatar_saturations.as_deref_mut() {
                    observations.push(AvatarSaturationObservation {
                        node: node.name.to_owned(),
                        parent_count: candidate_parents.len(),
                        clause_count: None,
                        generated_step_count: None,
                        active_count: None,
                        fuel_remaining: None,
                        resolvent_fuel_depleted: None,
                        outcome: AvatarSaturationOutcome::WitnessRefuted {
                            chain_steps: steps.len(),
                        },
                    });
                }
                steps
            } else if let Some(observations) = avatar_saturations.as_deref_mut() {
                let run = find_avatar_resolution_saturation_diagnosed(
                    node.name,
                    &candidate_parents,
                    &nodes,
                    limits,
                );
                if let Some(observation) = run.observation {
                    observations.push(observation);
                }
                run.steps.ok_or_else(|| {
                    format!(
                        "node `{}`: no supported AVATAR marker-erasure resolution chain",
                        node.name
                    )
                })?
            } else {
                find_avatar_resolution_saturation(&candidate_parents, &nodes, limits).ok_or_else(
                    || {
                        format!(
                            "node `{}`: no supported AVATAR marker-erasure resolution chain",
                            node.name
                        )
                    },
                )?
            };
            materialize_avatar_resolution_chain(&mut nodes, &steps)?
        } else if node.rule == Some("ac_normalization") && parents.len() >= 2 {
            if parents[1..]
                .iter()
                .any(|idx| !is_ac_axiom_clause(&nodes[*idx].clause))
            {
                return Err(format!(
                    "node `{}`: AC-normalization parent is not a supported AC axiom",
                    node.name
                ));
            }
            let equalities: Vec<(usize, &[Literal])> = parents[1..]
                .iter()
                .map(|idx| (*idx, &nodes[*idx].clause[..]))
                .collect();
            let source_idx = parents[0];
            let source = &nodes[source_idx].clause;
            let Some((chain, conclusion, symmetric_goal)) =
                find_subset_demod_chain(source, &equalities, &raw, limits)
            else {
                return Err(format!(
                    "node `{}`: no supported AC-normalization rewrite chain",
                    node.name
                ));
            };
            if chain.is_empty() {
                if let Some(symmetric) = symmetric_goal {
                    (Kind::Symmetry, symmetric, vec![source_idx])
                } else {
                    let c = instantiation_certificate(source, source, limits)?;
                    (Kind::Instantiation(c), conclusion, vec![source_idx])
                }
            } else {
                let mut prev_idx = source_idx;
                let mut prev_clause = source.clone();
                let materialized = if symmetric_goal.is_some() {
                    chain.len()
                } else {
                    chain.len() - 1
                };
                for step in &chain[..materialized] {
                    let c = demodulation_step_certificate(
                        step,
                        &prev_clause,
                        &nodes[step.eq_parent_idx].clause,
                        &step.intermediate_clause,
                        limits,
                    )?;
                    let intermediate_idx = nodes.len();
                    if intermediate_idx >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: step.intermediate_clause.clone(),
                        parents: vec![prev_idx, step.eq_parent_idx],
                        kind: Kind::Demodulation(c),
                    });
                    prev_idx = intermediate_idx;
                    prev_clause = step.intermediate_clause.clone();
                }
                if let Some(symmetric) = symmetric_goal {
                    (Kind::Symmetry, symmetric, vec![prev_idx])
                } else {
                    let last = &chain[chain.len() - 1];
                    let c = demodulation_step_certificate(
                        last,
                        &prev_clause,
                        &nodes[last.eq_parent_idx].clause,
                        &conclusion,
                        limits,
                    )?;
                    (
                        Kind::Demodulation(c),
                        conclusion,
                        vec![prev_idx, last.eq_parent_idx],
                    )
                }
            }
        } else if node.rule == Some("ac_resolution") && parents.len() >= 2 {
            if parents[2..]
                .iter()
                .any(|idx| !is_ac_axiom_clause(&nodes[*idx].clause))
            {
                return Err(format!(
                    "node `{}`: AC-resolution context parent is not a supported AC axiom",
                    node.name
                ));
            }
            let (left, right) = (&nodes[parents[0]].clause, &nodes[parents[1]].clause);
            let direct = resolution_certificate(left, right, &raw, limits)
                .ok()
                .map(|c| (c, false, None))
                .or_else(|| {
                    resolution_certificate(right, left, &raw, limits)
                        .ok()
                        .map(|c| (c, true, None))
                });
            let (c, flipped, variant_parents) = if let Some(found) = direct {
                found
            } else {
                let equalities: Vec<(usize, &[Literal])> = parents[2..]
                    .iter()
                    .map(|idx| (*idx, &nodes[*idx].clause[..]))
                    .collect();
                let mut left_variants = find_demod_variants(left, &equalities, limits)
                    .ok_or("AC-resolution left-variant search exhausted its fuel")?;
                let mut right_variants = find_demod_variants(right, &equalities, limits)
                    .ok_or("AC-resolution right-variant search exhausted its fuel")?;
                let mut found =
                    find_ac_resolution_variant(&left_variants, &right_variants, &raw, limits, 32);
                if found.is_none() {
                    left_variants = find_ranked_demod_variants(left, &equalities, &raw, limits)
                        .ok_or("ranked AC-resolution left-variant search exhausted its fuel")?;
                    right_variants = find_ranked_demod_variants(right, &equalities, &raw, limits)
                        .ok_or(
                        "ranked AC-resolution right-variant search exhausted its fuel",
                    )?;
                    found = find_ac_resolution_variant(
                        &left_variants,
                        &right_variants,
                        &raw,
                        limits,
                        MAX_AC_VARIANT_PAIR_BUDGET,
                    );
                }
                let Some((c, flipped, left_index, right_index)) = found else {
                    return Err(format!(
                        "node `{}`: no supported AC-resolution replay",
                        node.name
                    ));
                };
                let original_left = left.to_vec();
                let original_right = right.to_vec();
                let left_idx = materialize_demod_variant(
                    &mut nodes,
                    parents[0],
                    &original_left,
                    &left_variants[left_index].chain,
                    limits,
                )?;
                let right_idx = materialize_demod_variant(
                    &mut nodes,
                    parents[1],
                    &original_right,
                    &right_variants[right_index].chain,
                    limits,
                )?;
                let resolved_parents = if flipped {
                    (right_idx, left_idx)
                } else {
                    (left_idx, right_idx)
                };
                (c, flipped, Some(resolved_parents))
            };
            let conclusion = c.conclusion.clone();
            let resolved_parents = variant_parents.unwrap_or_else(|| {
                if flipped {
                    (parents[1], parents[0])
                } else {
                    (parents[0], parents[1])
                }
            });
            (
                Kind::FirstOrderResolution(c),
                conclusion,
                vec![resolved_parents.0, resolved_parents.1],
            )
        } else if node.rule == Some("ac_superposition") && parents.len() >= 2 {
            let mut direct_instance = None;
            for parent in &parents[..2] {
                if let Some((fresh, alpha, c)) =
                    fresh_instantiation_plan(&nodes[*parent].clause, &raw, limits)?
                {
                    direct_instance = Some((*parent, fresh, alpha, c));
                    break;
                }
            }
            let direct_instance = direct_instance.filter(|(_, _, _, certificate)| {
                ac_output_transport_possible(
                    &certificate.conclusion,
                    &raw,
                    parents.len() == 2,
                    limits,
                )
            });
            if let Some((parent, fresh, alpha, c)) = direct_instance {
                let parent = if let Some((swaps, order, inverse)) = alpha {
                    let fresh_idx = nodes.len();
                    if fresh_idx >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: fresh,
                        parents: vec![parent],
                        kind: Kind::AlphaPermutation {
                            swaps,
                            order,
                            inverse,
                        },
                    });
                    fresh_idx
                } else {
                    parent
                };
                let conclusion = c.conclusion.clone();
                (Kind::Instantiation(c), conclusion, vec![parent])
            } else {
                let left = nodes[parents[0]].clause.clone();
                let right = nodes[parents[1]].clause.clone();
                let direct = certificate(&left, &right, &raw, true, limits)
                    .ok()
                    .map(|c| (c, false, None))
                    .or_else(|| {
                        certificate(&right, &left, &raw, true, limits)
                            .ok()
                            .map(|c| (c, true, None))
                    })
                    .filter(|(certificate, _, _)| {
                        ac_output_transport_possible(
                            &certificate.conclusion,
                            &raw,
                            parents.len() == 2,
                            limits,
                        )
                    });
                let (c, flipped, variant_parents) = if let Some(found) = direct {
                    found
                } else {
                    if parents[2..]
                        .iter()
                        .any(|idx| !is_ac_axiom_clause(&nodes[*idx].clause))
                    {
                        return Err(format!(
                            "node `{}`: AC-superposition context parent is not a supported AC axiom",
                            node.name
                        ));
                    }
                    let cited_equalities: Vec<(usize, &[Literal])> = parents[2..]
                        .iter()
                        .map(|idx| (*idx, &nodes[*idx].clause[..]))
                        .collect();
                    let mut left_variants =
                        find_demod_variants(&left, &cited_equalities, limits)
                            .ok_or("AC-superposition left-variant search exhausted its fuel")?;
                    let mut right_variants = find_demod_variants(&right, &cited_equalities, limits)
                        .ok_or("AC-superposition right-variant search exhausted its fuel")?;
                    let mut found = find_ac_superposition_variant(
                        &left_variants,
                        &right_variants,
                        &raw,
                        limits,
                        32,
                    );
                    if found.is_none() {
                        left_variants = find_ranked_demod_variants(
                            &left,
                            &cited_equalities,
                            &raw,
                            limits,
                        )
                        .ok_or("ranked AC-superposition left-variant search exhausted its fuel")?;
                        right_variants = find_ranked_demod_variants(
                            &right,
                            &cited_equalities,
                            &raw,
                            limits,
                        )
                        .ok_or("ranked AC-superposition right-variant search exhausted its fuel")?;
                        found = find_ac_superposition_variant(
                            &left_variants,
                            &right_variants,
                            &raw,
                            limits,
                            MAX_AC_VARIANT_PAIR_BUDGET,
                        );
                    }
                    if found
                        .as_ref()
                        .is_some_and(|(certificate, _, left_index, right_index)| {
                            !ac_output_transport_possible(
                                &certificate.conclusion,
                                &raw,
                                covers_required_demod_parents(
                                    &left_variants[*left_index],
                                    &right_variants[*right_index],
                                    &parents[2..],
                                ),
                                limits,
                            )
                        })
                    {
                        found = None;
                    }
                    if found.is_none() && !background_ac_inputs.is_empty() {
                        let equality_nodes = extend_ac_equality_nodes(
                            &mut nodes,
                            &mut background_ac_nodes,
                            &mut synthetic_background_ac_nodes,
                            &parents[2..],
                            &background_ac_inputs,
                            &inputs,
                        )?;
                        let equalities: Vec<(usize, &[Literal])> = equality_nodes
                            .iter()
                            .map(|idx| (*idx, &nodes[*idx].clause[..]))
                            .collect();
                        left_variants = find_demod_variants(&left, &equalities, limits)
                            .ok_or("AC-superposition left-variant search exhausted its fuel")?;
                        right_variants = find_demod_variants(&right, &equalities, limits)
                            .ok_or("AC-superposition right-variant search exhausted its fuel")?;
                        found = find_ac_superposition_variant(
                            &left_variants,
                            &right_variants,
                            &raw,
                            limits,
                            32,
                        );
                        if found.is_none() {
                            left_variants = find_ranked_demod_variants(
                                &left,
                                &equalities,
                                &raw,
                                limits,
                            )
                            .ok_or(
                                "ranked AC-superposition left-variant search exhausted its fuel",
                            )?;
                            right_variants = find_ranked_demod_variants(
                                &right,
                                &equalities,
                                &raw,
                                limits,
                            )
                            .ok_or(
                                "ranked AC-superposition right-variant search exhausted its fuel",
                            )?;
                            found = find_ac_superposition_variant(
                                &left_variants,
                                &right_variants,
                                &raw,
                                limits,
                                MAX_AC_VARIANT_PAIR_BUDGET,
                            );
                        }
                    }
                    let Some((c, flipped, left_index, right_index)) = found else {
                        return Err(format!(
                            "node `{}`: no supported ordinary AC-superposition replay",
                            node.name
                        ));
                    };
                    let left_idx = materialize_demod_variant(
                        &mut nodes,
                        parents[0],
                        &left,
                        &left_variants[left_index].chain,
                        limits,
                    )?;
                    let right_idx = materialize_demod_variant(
                        &mut nodes,
                        parents[1],
                        &right,
                        &right_variants[right_index].chain,
                        limits,
                    )?;
                    let (source_idx, target_idx) = if flipped {
                        (right_idx, left_idx)
                    } else {
                        (left_idx, right_idx)
                    };
                    (c, flipped, Some((source_idx, target_idx)))
                };
                let conclusion = c.conclusion.clone();
                let (source_index, target_index) = variant_parents.unwrap_or_else(|| {
                    if flipped {
                        (parents[1], parents[0])
                    } else {
                        (parents[0], parents[1])
                    }
                });
                let source_index = if c.source == nodes[source_index].clause {
                    source_index
                } else {
                    if !clause_single_equality_symmetry(&nodes[source_index].clause, &c.source) {
                        return Err("unsupported AC-superposition source orientation".into());
                    }
                    let oriented_index = nodes.len();
                    if oriented_index >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: c.source.clone(),
                        parents: vec![source_index],
                        kind: Kind::Symmetry,
                    });
                    oriented_index
                };
                (
                    Kind::Superposition(c),
                    conclusion,
                    vec![source_index, target_index],
                )
            }
        } else if (matches!(
            node.rule,
            Some("demodulation") | Some("equality_normalization")
        ) && parents.len() >= 2)
        {
            let parent_clauses: Vec<(usize, &[Literal])> = parents
                .iter()
                .map(|idx| (*idx, &nodes[*idx].clause[..]))
                .collect();
            let mut resolved = None;
            if let Some(recorded) = node_formula
                .annotations()
                .and_then(|annotations| annotations.demodulation_steps())
                && !recorded.is_empty()
                && let Some(chain) = find_recorded_demod_chain(
                    &nodes[parents[0]].clause,
                    &parents,
                    &nodes,
                    (&definition_nodes, &synthetic_definition_nodes),
                    &raw,
                    &recorded,
                    limits,
                )?
            {
                resolved = Some((
                    parents[0],
                    nodes[parents[0]].clause.clone(),
                    chain,
                    Vec::new(),
                ));
            }
            for target_cand_idx in 0..parents.len() {
                if resolved.is_some() {
                    break;
                }
                if parent_clauses[target_cand_idx].1.len() < raw.len() {
                    continue;
                }
                let target_idx = parent_clauses[target_cand_idx].0;
                let target_clause = parent_clauses[target_cand_idx].1;
                let equalities: Vec<_> = parent_clauses
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != target_cand_idx)
                    // Definition-node parents are already applied by
                    // substitution; `find_demod_chain` requires every
                    // equality it is given to be used, so exclude them.
                    .filter(|(_, (idx, _))| !definition_nodes.contains(idx))
                    .map(|(_, (idx, c))| (*idx, *c))
                    .collect();
                if let Some((chain, eq_res_certs)) =
                    find_demod_chain(target_clause, &equalities, &raw, limits)
                    && !chain.is_empty()
                    && equalities.iter().all(|(idx, _)| {
                        chain.iter().any(|s| s.eq_parent_idx == *idx)
                            || definition_nodes.contains(idx)
                    })
                {
                    resolved = Some((target_idx, target_clause.to_vec(), chain, eq_res_certs));
                    break;
                }
            }
            if let Some((target_idx, target_clause, chain, eq_res_certs)) = resolved {
                if eq_res_certs.is_empty() {
                    if chain.len() == 1 {
                        let step = &chain[0];
                        let c = demodulation_step_certificate(
                            step,
                            &target_clause,
                            &nodes[step.eq_parent_idx].clause,
                            &step.intermediate_clause,
                            limits,
                        )?;
                        (
                            Kind::Demodulation(c),
                            step.intermediate_clause.clone(),
                            vec![target_idx, step.eq_parent_idx],
                        )
                    } else {
                        let mut prev_target_idx = target_idx;
                        let mut prev_target_clause = target_clause;
                        for step in &chain[..chain.len() - 1] {
                            let c = demodulation_step_certificate(
                                step,
                                &prev_target_clause,
                                &nodes[step.eq_parent_idx].clause,
                                &step.intermediate_clause,
                                limits,
                            )?;
                            let intermediate_idx = nodes.len();
                            if intermediate_idx >= MAX_NODES {
                                return Err("expanded DAG node ceiling".into());
                            }
                            nodes.push(WireNode {
                                clause: step.intermediate_clause.clone(),
                                parents: vec![prev_target_idx, step.eq_parent_idx],
                                kind: Kind::Demodulation(c),
                            });
                            prev_target_idx = intermediate_idx;
                            prev_target_clause = step.intermediate_clause.clone();
                        }
                        let last_step = &chain[chain.len() - 1];
                        let c = demodulation_step_certificate(
                            last_step,
                            &prev_target_clause,
                            &nodes[last_step.eq_parent_idx].clause,
                            &last_step.intermediate_clause,
                            limits,
                        )?;
                        (
                            Kind::Demodulation(c),
                            last_step.intermediate_clause.clone(),
                            vec![prev_target_idx, last_step.eq_parent_idx],
                        )
                    }
                } else {
                    let mut prev_target_idx = target_idx;
                    let mut prev_target_clause = target_clause;
                    for step in &chain {
                        let c = demodulation_step_certificate(
                            step,
                            &prev_target_clause,
                            &nodes[step.eq_parent_idx].clause,
                            &step.intermediate_clause,
                            limits,
                        )?;
                        let intermediate_idx = nodes.len();
                        if intermediate_idx >= MAX_NODES {
                            return Err("expanded DAG node ceiling".into());
                        }
                        nodes.push(WireNode {
                            clause: step.intermediate_clause.clone(),
                            parents: vec![prev_target_idx, step.eq_parent_idx],
                            kind: Kind::Demodulation(c),
                        });
                        prev_target_idx = intermediate_idx;
                        prev_target_clause = step.intermediate_clause.clone();
                    }
                    for cert in &eq_res_certs[..eq_res_certs.len() - 1] {
                        let intermediate_idx = nodes.len();
                        if intermediate_idx >= MAX_NODES {
                            return Err("expanded DAG node ceiling".into());
                        }
                        nodes.push(WireNode {
                            clause: cert.conclusion.clone(),
                            parents: vec![prev_target_idx],
                            kind: Kind::EqualityResolution(cert.clone()),
                        });
                        prev_target_idx = intermediate_idx;
                    }
                    let last_cert = &eq_res_certs[eq_res_certs.len() - 1];
                    (
                        Kind::EqualityResolution(last_cert.clone()),
                        raw,
                        vec![prev_target_idx],
                    )
                }
            } else {
                let mut instantiation = None;
                let has_synthetic_definition_parent = parents.iter().any(|index| {
                    definition_nodes.contains(index) || synthetic_definition_nodes.contains(index)
                });
                if has_synthetic_definition_parent {
                    // Definition substitution can turn the producer-labelled
                    // rewrite into a plain instance of an ordinary cited parent.
                    // Keep the parent citation as a checked Instantiation edge;
                    // the synthetic definition aliases remain only candidates
                    // for pruning, not a source for this certificate.
                    for parent_idx in &parents {
                        if definition_nodes.contains(parent_idx)
                            || synthetic_definition_nodes.contains(parent_idx)
                        {
                            continue;
                        }
                        if let Some((fresh, alpha, c)) =
                            fresh_instantiation_plan(&nodes[*parent_idx].clause, &raw, limits)?
                        {
                            instantiation = Some((*parent_idx, fresh, alpha, c));
                            break;
                        }
                    }
                }
                if let Some((parent_idx, fresh, alpha, c)) = instantiation {
                    let parent_idx = if let Some((swaps, order, inverse)) = alpha {
                        let fresh_idx = nodes.len();
                        if fresh_idx >= MAX_NODES {
                            return Err("expanded DAG node ceiling".into());
                        }
                        nodes.push(WireNode {
                            clause: fresh,
                            parents: vec![parent_idx],
                            kind: Kind::AlphaPermutation {
                                swaps,
                                order,
                                inverse,
                            },
                        });
                        fresh_idx
                    } else {
                        parent_idx
                    };
                    let conclusion = c.conclusion.clone();
                    (Kind::Instantiation(c), conclusion, vec![parent_idx])
                } else if parents.len() == 2 {
                    let (left, right) = (&nodes[parents[0]].clause, &nodes[parents[1]].clause);
                    if let Ok(c) = certificate(left, right, &raw, false, limits) {
                        let conclusion = c.conclusion.clone();
                        (Kind::Superposition(c), conclusion, parents)
                    } else if let Ok(c) = certificate(right, left, &raw, false, limits) {
                        let conclusion = c.conclusion.clone();
                        (
                            Kind::Superposition(c),
                            conclusion,
                            vec![parents[1], parents[0]],
                        )
                    } else {
                        return Err(format!(
                            "node `{}`: no supported demodulation certificate",
                            node.name
                        ));
                    }
                } else {
                    return Err(format!(
                        "node `{}`: no supported demodulation chain",
                        node.name
                    ));
                }
            }
        } else if node.rule == Some("cnf_transformation") && parents.len() > 1 {
            let mut candidate_indices = Vec::new();
            for parent in &node.parents {
                let candidates = clause_sets.get(parent.name).ok_or_else(|| {
                    format!(
                        "node `{}`: CNF transformation parent `{}` has no clausified clause set",
                        node.name, parent.name
                    )
                })?;
                candidate_indices.extend(candidates.iter().copied());
            }
            candidate_indices.sort_unstable();
            candidate_indices.dedup();
            cnf_transformation_candidate(&nodes, candidate_indices, &raw, limits)?.ok_or_else(
                || {
                    format!(
                        "node `{}`: no supported multi-parent CNF transport",
                        node.name
                    )
                },
            )?
        } else if parents.len() == 2 {
            let (left, right) = (&nodes[parents[0]].clause, &nodes[parents[1]].clause);
            match node.rule {
                Some("superposition")
                | Some("paramodulation")
                | Some("paramodulate")
                | Some("paramod") => {
                    // The strict kernel permits either equality orientation for
                    // every supported superposition alias. Keep reverse-source
                    // replay explicit: if selected, the exact equality-symmetry
                    // node below transports the oriented source into the verified
                    // superposition rule.
                    let allow_reverse_source = true;
                    let discovered = certificate(left, right, &raw, allow_reverse_source, limits)
                        .ok()
                        .map(|c| (c, false))
                        .or_else(|| {
                            certificate(right, left, &raw, allow_reverse_source, limits)
                                .ok()
                                .map(|c| (c, true))
                        });
                    if let Some((c, flipped)) = discovered {
                        let conclusion = c.conclusion.clone();
                        let (source_index, target_index) = if flipped {
                            (parents[1], parents[0])
                        } else {
                            (parents[0], parents[1])
                        };
                        let source_index = if c.source == nodes[source_index].clause {
                            source_index
                        } else {
                            // The superposition certificate cites its exact oriented
                            // source. Justify the orientation from the actual source
                            // node instead of substituting it at the wire boundary.
                            if !clause_single_equality_symmetry(
                                &nodes[source_index].clause,
                                &c.source,
                            ) {
                                return Err("unsupported superposition source orientation".into());
                            }
                            let oriented_index = nodes.len();
                            if oriented_index >= MAX_NODES {
                                return Err("expanded DAG node ceiling".into());
                            }
                            nodes.push(WireNode {
                                clause: c.source.clone(),
                                parents: vec![source_index],
                                kind: Kind::Symmetry,
                            });
                            oriented_index
                        };
                        (
                            Kind::Superposition(c),
                            conclusion,
                            vec![source_index, target_index],
                        )
                    } else {
                        // Definition elimination can turn the cited equality
                        // parent into reflexivity. In that case the strict
                        // superposition supplied only an instantiation of the
                        // other parent: after substituting the fresh symbol,
                        // the checked conclusion is exactly that parent
                        // instance. Elaborate this as the verified
                        // Instantiation rule, never by trusting the original
                        // proof label.
                        let mut instantiation = None;
                        for parent_idx in [parents[0], parents[1]] {
                            if let Some((fresh, alpha, c)) =
                                fresh_instantiation_plan(&nodes[parent_idx].clause, &raw, limits)?
                            {
                                instantiation = Some((parent_idx, fresh, alpha, c));
                                break;
                            }
                        }
                        if let Some((parent_idx, fresh, alpha, c)) = instantiation {
                            let parent_idx = if let Some((swaps, order, inverse)) = alpha {
                                let fresh_idx = nodes.len();
                                if fresh_idx >= MAX_NODES {
                                    return Err("expanded DAG node ceiling".into());
                                }
                                nodes.push(WireNode {
                                    clause: fresh,
                                    parents: vec![parent_idx],
                                    kind: Kind::AlphaPermutation {
                                        swaps,
                                        order,
                                        inverse,
                                    },
                                });
                                fresh_idx
                            } else {
                                parent_idx
                            };
                            let conclusion = c.conclusion.clone();
                            (Kind::Instantiation(c), conclusion, vec![parent_idx])
                        } else if !background_ac_inputs.is_empty()
                            && let Some((c, source_index, target_index)) =
                                background_ac_superposition_transport(
                                    &mut nodes,
                                    &mut background_ac_nodes,
                                    &mut synthetic_background_ac_nodes,
                                    &background_ac_inputs,
                                    &inputs,
                                    parents[0],
                                    parents[1],
                                    &raw,
                                    limits,
                                )?
                        {
                            let conclusion = c.conclusion.clone();
                            let source_index = if c.source == nodes[source_index].clause {
                                source_index
                            } else {
                                if !clause_single_equality_symmetry(
                                    &nodes[source_index].clause,
                                    &c.source,
                                ) {
                                    return Err(
                                        "unsupported background-AC superposition source orientation"
                                            .into(),
                                    );
                                }
                                let oriented_index = nodes.len();
                                if oriented_index >= MAX_NODES {
                                    return Err("expanded DAG node ceiling".into());
                                }
                                nodes.push(WireNode {
                                    clause: c.source.clone(),
                                    parents: vec![source_index],
                                    kind: Kind::Symmetry,
                                });
                                oriented_index
                            };
                            (
                                Kind::Superposition(c),
                                conclusion,
                                vec![source_index, target_index],
                            )
                        } else {
                            return Err(format!(
                                "node `{}`: no supported superposition/paramodulation certificate",
                                node.name
                            ));
                        }
                    }
                }
                Some("resolution")
                | Some("disjunctive_syllogism")
                | Some("resolve")
                | Some("consequence")
                | Some("ex_falso")
                | Some("modus_ponens")
                | Some("instantiate_mp")
                | Some("contrapositive")
                | Some("horn") => {
                    let mut exact_pivot = None;
                    for (lp, l) in left.iter().enumerate() {
                        for (rp, r) in right.iter().enumerate() {
                            if l.positive && !r.positive && resolution_atoms_match(&l.atom, &r.atom)
                            {
                                let expected: Vec<_> = left
                                    .iter()
                                    .enumerate()
                                    .filter(|(i, _)| *i != lp)
                                    .chain(right.iter().enumerate().filter(|(i, _)| *i != rp))
                                    .map(|(_, l)| l.clone())
                                    .collect();
                                if expected == raw {
                                    exact_pivot = Some(((lp, rp), false));
                                }
                            }
                        }
                    }
                    if exact_pivot.is_none() {
                        for (rp, r) in right.iter().enumerate() {
                            for (lp, l) in left.iter().enumerate() {
                                if r.positive
                                    && !l.positive
                                    && resolution_atoms_match(&r.atom, &l.atom)
                                {
                                    let expected: Vec<_> = right
                                        .iter()
                                        .enumerate()
                                        .filter(|(i, _)| *i != rp)
                                        .chain(left.iter().enumerate().filter(|(i, _)| *i != lp))
                                        .map(|(_, l)| l.clone())
                                        .collect();
                                    if expected == raw {
                                        exact_pivot = Some(((rp, lp), true));
                                    }
                                }
                            }
                        }
                    }
                    if let Some(((lp, rp), flipped)) = exact_pivot {
                        let parents = if flipped {
                            vec![parents[1], parents[0]]
                        } else {
                            parents
                        };
                        (Kind::Resolution(lp, rp), raw, parents)
                    } else if let Ok(c) = if avatar_ancestor {
                        avatar_resolution_certificate(left, right, &raw, limits)
                    } else {
                        resolution_certificate(left, right, &raw, limits)
                    } {
                        let conclusion = c.conclusion.clone();
                        (Kind::FirstOrderResolution(c), conclusion, parents)
                    } else if let Ok(c) = if avatar_ancestor {
                        avatar_resolution_certificate(right, left, &raw, limits)
                    } else {
                        resolution_certificate(right, left, &raw, limits)
                    } {
                        let conclusion = c.conclusion.clone();
                        (
                            Kind::FirstOrderResolution(c),
                            conclusion,
                            vec![parents[1], parents[0]],
                        )
                    } else {
                        return Err(format!(
                            "node `{}`: no supported first-order resolution certificate",
                            node.name
                        ));
                    }
                }
                Some("subsumption_resolution") => {
                    let (c, flipped, symmetry_steps, pivot_weakening) =
                        match subsumption_resolution_certificate(
                            left,
                            right,
                            &raw,
                            limits,
                            avatar_ancestor,
                        ) {
                            Ok((c, flipped, symmetry_steps)) => (c, flipped, symmetry_steps, None),
                            Err(error) => {
                                let Some((c, flipped, symmetry_steps, weakening)) =
                                    subsumption_resolution_with_pivot_weakening_certificate(
                                        left,
                                        right,
                                        &raw,
                                        limits,
                                        avatar_ancestor,
                                    )?
                                else {
                                    return Err(format!("node `{}`: {error}", node.name));
                                };
                                (c, flipped, symmetry_steps, Some(weakening))
                            }
                        };
                    let conclusion = c.conclusion.clone();
                    let (target_idx, mut active_idx) = if flipped {
                        (parents[1], parents[0])
                    } else {
                        (parents[0], parents[1])
                    };
                    // The strict host SR rule can also accept an active clause
                    // that subsumes the target after the target pivot is
                    // complemented. The verified SR certificate requires that
                    // complement to be an explicit active pivot, so materialize
                    // it with one checked Weakening edge. This preserves both
                    // cited parents in final ancestry instead of silently
                    // rewriting the two-parent proof step as a one-parent one.
                    if let Some(weakening) = pivot_weakening {
                        let weakening_idx = nodes.len();
                        if weakening_idx >= MAX_NODES {
                            return Err("expanded DAG node ceiling".into());
                        }
                        nodes.push(WireNode {
                            clause: weakening.conclusion.clone(),
                            parents: vec![active_idx],
                            kind: Kind::Weakening(weakening),
                        });
                        active_idx = weakening_idx;
                    }
                    for symmetric in symmetry_steps {
                        let symmetry_idx = nodes.len();
                        if symmetry_idx >= MAX_NODES {
                            return Err("expanded DAG node ceiling".into());
                        }
                        nodes.push(WireNode {
                            clause: symmetric,
                            parents: vec![active_idx],
                            kind: Kind::Symmetry,
                        });
                        active_idx = symmetry_idx;
                    }
                    (
                        Kind::SubsumptionResolution(c),
                        conclusion,
                        vec![target_idx, active_idx],
                    )
                }
                Some("transitivity") => {
                    let p1 = left;
                    let p2 = right;
                    if p1.len() == 1 && p2.len() == 1 && raw.len() == 1 {
                        if !p1[0].positive || !p2[0].positive || !raw[0].positive {
                            return Err("transitivity requires positive equalities".into());
                        }
                        let (Atom::Eq(s1, s2), Atom::Eq(t1, t2), Atom::Eq(u1, u2)) =
                            (&p1[0].atom, &p2[0].atom, &raw[0].atom)
                        else {
                            return Err("transitivity requires equality atoms".into());
                        };
                        if is_valid_transitivity_step(s1, s2, t1, t2, u1, u2) {
                            (Kind::Transitivity, raw.clone(), parents)
                        } else {
                            return Err(
                                "transitivity conclusion does not match parent equality chain"
                                    .into(),
                            );
                        }
                    } else if p2.len() == 1 && p2[0].positive && raw.len() == p1.len() {
                        let Atom::Eq(t1, t2) = &p2[0].atom else {
                            return Err("transitivity requires equality atom".into());
                        };
                        let mut chained = false;
                        for k in 0..p1.len() {
                            if p1[k].positive
                                && raw[k].positive
                                && let (Atom::Eq(s1, s2), Atom::Eq(u1, u2)) =
                                    (&p1[k].atom, &raw[k].atom)
                                && is_valid_transitivity_step(s1, s2, t1, t2, u1, u2)
                                && p1.iter().enumerate().all(|(j, l)| j == k || *l == raw[j])
                            {
                                chained = true;
                                break;
                            }
                        }
                        if chained {
                            (Kind::Transitivity, raw.clone(), parents)
                        } else {
                            return Err(
                                "transitivity conclusion does not match chained equality".into()
                            );
                        }
                    } else if p1.len() == 1 && p1[0].positive && raw.len() == p2.len() {
                        let Atom::Eq(t1, t2) = &p1[0].atom else {
                            return Err("transitivity requires equality atom".into());
                        };
                        let mut chained = false;
                        for k in 0..p2.len() {
                            if p2[k].positive
                                && raw[k].positive
                                && let (Atom::Eq(s1, s2), Atom::Eq(u1, u2)) =
                                    (&p2[k].atom, &raw[k].atom)
                                && is_valid_transitivity_step(s1, s2, t1, t2, u1, u2)
                                && p2.iter().enumerate().all(|(j, l)| j == k || *l == raw[j])
                            {
                                chained = true;
                                break;
                            }
                        }
                        if chained {
                            (
                                Kind::Transitivity,
                                raw.clone(),
                                vec![parents[1], parents[0]],
                            )
                        } else {
                            return Err(
                                "transitivity conclusion does not match chained equality".into()
                            );
                        }
                    } else {
                        return Err(
                            "transitivity requires at least one unit equality parent".into()
                        );
                    }
                }
                _ => {
                    return Err(format!(
                        "node `{}`: unsupported inference rule `{}`",
                        node.name,
                        node.rule.unwrap_or("<none>")
                    ));
                }
            }
        } else if parents.len() == 1 {
            let parent = &nodes[parents[0]].clause;
            match node.rule {
                Some("equality_resolution")
                | Some("destructive_equality_resolution")
                | Some("trivial_inequality_removal") => {
                    if let Ok(c) = equality_resolution_certificate(parent, &raw, limits) {
                        let conclusion = c.conclusion.clone();
                        (Kind::EqualityResolution(c), conclusion, parents)
                    } else if let Some(certs) = reduce_via_equality_resolution(parent, &raw, limits)
                        && !certs.is_empty()
                    {
                        let mut prev_idx = parents[0];
                        for cert in &certs[..certs.len() - 1] {
                            let intermediate_idx = nodes.len();
                            if intermediate_idx >= MAX_NODES {
                                return Err("expanded DAG node ceiling".into());
                            }
                            nodes.push(WireNode {
                                clause: cert.conclusion.clone(),
                                parents: vec![prev_idx],
                                kind: Kind::EqualityResolution(cert.clone()),
                            });
                            prev_idx = intermediate_idx;
                        }
                        let last_cert = &certs[certs.len() - 1];
                        (
                            Kind::EqualityResolution(last_cert.clone()),
                            raw,
                            vec![prev_idx],
                        )
                    } else {
                        return Err("no supported equality resolution certificate".into());
                    }
                }
                Some("factoring") | Some("factor") => {
                    let c = factoring_certificate(parent, &raw, limits)?;
                    let conclusion = c.conclusion.clone();
                    (Kind::Factoring(c), conclusion, parents)
                }
                Some("condensation")
                | Some("remove_duplicate_literals")
                | Some("duplicate_literal_removal") => {
                    let (c, conclusion) = match condensation_certificate(parent, &raw, limits) {
                        Ok(c) => {
                            let conclusion = c.conclusion.clone();
                            (c, conclusion)
                        }
                        Err(_) => fresh_condensation_plan(parent, &raw, limits)?
                            .ok_or_else(|| "no supported condensation certificate".to_owned())?,
                    };
                    (Kind::Condensation(c), conclusion, parents)
                }
                Some("equality_factoring") => {
                    if let Ok(c) = equality_factoring_certificate(parent, &raw, limits) {
                        let conclusion = c.conclusion.clone();
                        (Kind::EqualityFactoring(c), conclusion, parents)
                    } else if let Some((symm_steps, c)) =
                        equality_factoring_with_symmetry(parent, &raw, limits)
                    {
                        let mut prev_idx = parents[0];
                        for symm_clause in &symm_steps {
                            let intermediate_idx = nodes.len();
                            if intermediate_idx >= MAX_NODES {
                                return Err("expanded DAG node ceiling".into());
                            }
                            nodes.push(WireNode {
                                clause: symm_clause.clone(),
                                parents: vec![prev_idx],
                                kind: Kind::Symmetry,
                            });
                            prev_idx = intermediate_idx;
                        }
                        let conclusion = c.conclusion.clone();
                        (Kind::EqualityFactoring(c), conclusion, vec![prev_idx])
                    } else {
                        return Err("no supported equality factoring certificate".into());
                    }
                }
                Some("weaken") => {
                    let c = weakening_certificate(parent, &raw)?;
                    let conclusion = c.conclusion.clone();
                    (Kind::Weakening(c), conclusion, parents)
                }
                Some("copy") => {
                    let mut comparison_fuel = limits.max_comparison_steps;
                    if let Some((order, inverse)) =
                        literal_permutation_witness_with_fuel(parent, &raw, &mut comparison_fuel)?
                    {
                        (
                            Kind::LiteralPermutation { order, inverse },
                            raw.clone(),
                            parents,
                        )
                    } else if let Some((swaps, order, inverse)) =
                        alpha_permutation_witness_with_fuel(parent, &raw, &mut comparison_fuel)?
                    {
                        (
                            Kind::AlphaPermutation {
                                swaps,
                                order,
                                inverse,
                            },
                            raw.clone(),
                            parents,
                        )
                    } else if let Ok(c) = condensation_certificate(parent, &raw, limits) {
                        // Some producers label duplicate-literal contraction
                        // as `copy`; the runtime still checks the verified
                        // condensation certificate, not the rule name.
                        let conclusion = c.conclusion.clone();
                        (Kind::Condensation(c), conclusion, parents)
                    } else if clause_single_equality_symmetry(parent, &raw) {
                        (Kind::Symmetry, raw.clone(), parents)
                    } else {
                        return Err(
                            "copy conclusion is not an allowed identity, condensation, or equality symmetry".into(),
                        );
                    }
                }
                Some("cnf_transformation") => {
                    // The parent is a transformation-chain node aliased
                    // to the clausified clauses of its source leaf. The
                    // exported clause may be an identity, checked literal
                    // or alpha permutation, or a weakening of one; otherwise
                    // fall back to the instantiation reading from the single
                    // aliased parent clause.
                    let handled = clause_sets
                        .get(node.parents[0].name)
                        .map(|candidates| {
                            cnf_transformation_candidate(
                                &nodes,
                                candidates.iter().copied(),
                                &raw,
                                limits,
                            )
                        })
                        .transpose()?
                        .flatten();
                    match handled {
                        Some(resolved) => resolved,
                        None => {
                            let c = instantiation_certificate(parent, &raw, limits)
                                .map_err(|error| format!("node `{}`: {error}", node.name))?;
                            let conclusion = c.conclusion.clone();
                            (Kind::Instantiation(c), conclusion, parents)
                        }
                    }
                }
                Some("instantiate")
                | Some("instantiation")
                | Some("rename")
                | Some("variable_rename")
                | Some("rename_variable")
                | Some("rectify")
                | Some("assume")
                | Some("duplicate")
                | Some("alpha")
                | Some("rewrite")
                | Some("double_negation")
                | Some("remove_double_negation")
                | Some("simplification")
                | Some("fof_simplification")
                | Some("flattening") => {
                    let c = instantiation_certificate(parent, &raw, limits)
                        .map_err(|error| format!("node `{}`: {error}", node.name))?;
                    let conclusion = c.conclusion.clone();
                    (Kind::Instantiation(c), conclusion, parents)
                }
                Some("clausify") => {
                    if parent.as_slice() == raw.as_slice() {
                        // The independent strict kernel checks the original
                        // FOF-to-CNF annotation; this formal edge is an exact
                        // identity when no clause transport is required.
                        let c = instantiation_certificate(parent, parent, limits)?;
                        let conclusion = c.conclusion.clone();
                        (Kind::Instantiation(c), conclusion, parents)
                    } else {
                        let mut comparison_fuel = limits.max_comparison_steps;
                        if let Some((order, inverse)) = literal_permutation_witness_with_fuel(
                            parent,
                            &raw,
                            &mut comparison_fuel,
                        )? {
                            (
                                Kind::LiteralPermutation { order, inverse },
                                raw.clone(),
                                parents,
                            )
                        } else if let Some((swaps, order, inverse)) =
                            alpha_permutation_witness_with_fuel(parent, &raw, &mut comparison_fuel)?
                        {
                            (
                                Kind::AlphaPermutation {
                                    swaps,
                                    order,
                                    inverse,
                                },
                                raw.clone(),
                                parents,
                            )
                        } else if clause_single_equality_symmetry(parent, &raw) {
                            (Kind::Symmetry, raw.clone(), parents)
                        } else {
                            return Err(
                                "clausify conclusion is not an explicitly supported clause normalization".into(),
                            );
                        }
                    }
                }
                Some("reflexivity") => {
                    if raw.len() != 1 || !raw[0].positive {
                        return Err("reflexivity conclusion is not positive unit".into());
                    }
                    let Atom::Eq(s, t) = &raw[0].atom else {
                        return Err("reflexivity conclusion is not equality".into());
                    };
                    if s != t {
                        return Err("reflexivity conclusion is not t = t".into());
                    }
                    (Kind::Reflexivity, raw.clone(), parents)
                }
                Some("symmetry") | Some("equality_symmetry") | Some("commute") => {
                    if parent.len() != raw.len() || parent.is_empty() {
                        return Err("symmetry requires matching non-empty clauses".into());
                    }
                    if parent.len() == 1 {
                        if parent[0].positive != raw[0].positive {
                            return Err("symmetry requires matching polarity".into());
                        }
                        let (Atom::Eq(s, t), Atom::Eq(u, v)) = (&parent[0].atom, &raw[0].atom)
                        else {
                            return Err("symmetry requires equality atoms".into());
                        };
                        if (u == t && v == s) || (u == s && v == t) {
                            (Kind::Symmetry, raw.clone(), parents)
                        } else {
                            return Err("symmetry conclusion terms do not match parent".into());
                        }
                    } else {
                        let mut commuted = false;
                        for k in 0..parent.len() {
                            if parent[k].positive == raw[k].positive
                                && let (Atom::Eq(s, t), Atom::Eq(u, v)) =
                                    (&parent[k].atom, &raw[k].atom)
                                && ((u == t && v == s) || (u == s && v == t))
                                && parent
                                    .iter()
                                    .enumerate()
                                    .all(|(j, l)| j == k || *l == raw[j])
                            {
                                commuted = true;
                                break;
                            }
                        }
                        if commuted {
                            (Kind::Symmetry, raw.clone(), parents)
                        } else {
                            return Err(
                                "symmetry conclusion does not match commuted parent equality"
                                    .into(),
                            );
                        }
                    }
                }
                Some("excluded_middle") => {
                    if raw.len() == 2 {
                        if raw[0].positive == raw[1].positive {
                            return Err("excluded_middle requires opposite polarities".into());
                        }
                        if raw[0].atom != raw[1].atom {
                            return Err("excluded_middle requires identical atoms".into());
                        }
                        (Kind::ExcludedMiddle, raw.clone(), parents)
                    } else if is_tautology_clause(&raw) {
                        (Kind::Tautology, raw.clone(), parents)
                    } else {
                        return Err("excluded_middle requires binary clause or tautology".into());
                    }
                }
                Some("congruence") | Some("equality_congruence") => {
                    if parent.len() != raw.len() || parent.is_empty() {
                        return Err("congruence requires matching non-empty clauses".into());
                    }
                    if parent.len() == 1 {
                        if !parent[0].positive || !raw[0].positive {
                            return Err("congruence requires positive equalities".into());
                        }
                        let (Atom::Eq(s, t), Atom::Eq(u, v)) = (&parent[0].atom, &raw[0].atom)
                        else {
                            return Err("congruence requires equality atoms".into());
                        };
                        if congruent_term_context(s, t, u, v) {
                            (Kind::Congruence, raw.clone(), parents)
                        } else {
                            return Err("congruence conclusion terms do not match parent".into());
                        }
                    } else {
                        let mut congruent = false;
                        for k in 0..parent.len() {
                            if parent[k].positive
                                && raw[k].positive
                                && let (Atom::Eq(s, t), Atom::Eq(u, v)) =
                                    (&parent[k].atom, &raw[k].atom)
                                && congruent_term_context(s, t, u, v)
                                && parent
                                    .iter()
                                    .enumerate()
                                    .all(|(j, l)| j == k || *l == raw[j])
                            {
                                congruent = true;
                                break;
                            }
                        }
                        if congruent {
                            (Kind::Congruence, raw.clone(), parents)
                        } else {
                            return Err(
                                "congruence conclusion does not match congruent parent equality"
                                    .into(),
                            );
                        }
                    }
                }
                Some("tautology") | Some("clause_tautology") => {
                    if is_tautology_clause(&raw) {
                        (Kind::Tautology, raw.clone(), parents)
                    } else {
                        return Err("unsupported tautology clause shape".into());
                    }
                }
                _ => {
                    return Err(format!(
                        "node `{}`: unsupported inference rule `{}`",
                        node.name,
                        node.rule.unwrap_or("<none>")
                    ));
                }
            }
        } else if (matches!(
            node.rule,
            Some("consequence") | Some("horn") | Some("contrapositive")
        ) && parents.len() > 2)
        {
            let Some(steps) = find_resolution_chain(&parents, &nodes, &raw, limits) else {
                return Err("no supported multi-parent resolution chain".into());
            };
            if steps.len() == 1 {
                let step = &steps[0];
                let left = match step.left {
                    ChainParent::Original(idx) => idx,
                    ChainParent::Step(_) => return Err("invalid 1-step chain parent".into()),
                };
                let right = match step.right {
                    ChainParent::Original(idx) => idx,
                    ChainParent::Step(_) => return Err("invalid 1-step chain parent".into()),
                };
                (
                    step.kind.clone(),
                    step.conclusion.clone(),
                    vec![left, right],
                )
            } else {
                let mut intermediate_indices = Vec::new();
                for step in &steps[..(steps.len() - 1)] {
                    let left = match step.left {
                        ChainParent::Original(idx) => idx,
                        ChainParent::Step(s) => intermediate_indices[s],
                    };
                    let right = match step.right {
                        ChainParent::Original(idx) => idx,
                        ChainParent::Step(s) => intermediate_indices[s],
                    };
                    let intermediate_idx = nodes.len();
                    if intermediate_idx >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: step.conclusion.clone(),
                        parents: vec![left, right],
                        kind: step.kind.clone(),
                    });
                    intermediate_indices.push(intermediate_idx);
                }
                let last = &steps[steps.len() - 1];
                let left = match last.left {
                    ChainParent::Original(idx) => idx,
                    ChainParent::Step(s) => intermediate_indices[s],
                };
                let right = match last.right {
                    ChainParent::Original(idx) => idx,
                    ChainParent::Step(s) => intermediate_indices[s],
                };
                (
                    last.kind.clone(),
                    last.conclusion.clone(),
                    vec![left, right],
                )
            }
        } else if node.rule == Some("transitivity") && parents.len() > 2 {
            if raw.len() != 1 || !raw[0].positive {
                return Err(
                    "multi-parent transitivity requires unit positive equality conclusion".into(),
                );
            }
            let Atom::Eq(goal_u, goal_v) = &raw[0].atom else {
                return Err("multi-parent transitivity requires equality conclusion".into());
            };
            let Some(path) = find_transitivity_chain(&parents, &nodes, goal_u, goal_v) else {
                return Err("no supported transitivity chain in multi-parent transitivity".into());
            };
            if path.len() < 2 {
                return Err("transitivity chain too short".into());
            }
            if path.len() == 2 {
                (Kind::Transitivity, raw, vec![path[0].0, path[1].0])
            } else {
                let mut prev_idx = nodes.len();
                if prev_idx >= MAX_NODES {
                    return Err("expanded DAG node ceiling".into());
                }
                nodes.push(WireNode {
                    clause: vec![Literal {
                        positive: true,
                        atom: Atom::Eq(goal_u.clone(), path[1].1.clone()),
                    }],
                    parents: vec![path[0].0, path[1].0],
                    kind: Kind::Transitivity,
                });
                for step in &path[2..(path.len() - 1)] {
                    let intermediate_idx = nodes.len();
                    if intermediate_idx >= MAX_NODES {
                        return Err("expanded DAG node ceiling".into());
                    }
                    nodes.push(WireNode {
                        clause: vec![Literal {
                            positive: true,
                            atom: Atom::Eq(goal_u.clone(), step.1.clone()),
                        }],
                        parents: vec![prev_idx, step.0],
                        kind: Kind::Transitivity,
                    });
                    prev_idx = intermediate_idx;
                }
                (
                    Kind::Transitivity,
                    raw,
                    vec![prev_idx, path[path.len() - 1].0],
                )
            }
        } else {
            return Err(format!(
                "node `{}`: unsupported parent count {} for rule `{}`",
                node.name,
                parents.len(),
                node.rule.unwrap_or("<none>")
            ));
        };
        let inference_index = nodes.len();
        if inference_index >= MAX_NODES {
            return Err("expanded DAG node ceiling".into());
        }
        nodes.push(WireNode {
            clause,
            parents,
            kind,
        });
        let mut output_index = inference_index;
        // The ordinary output transport can be decomposed into checked
        // one-literal symmetry and alpha/permutation edges. A multi-parent AC
        // label can use symmetry transport only when its exact replay node
        // transitively retains every cited parent; otherwise the extra
        // citation would become a disconnected premise in the checked DAG.
        let ordinary_symmetry_transport =
            !matches!(node.rule, Some("ac_normalization" | "ac_superposition"))
                || wire_node_covers_citations(&nodes, inference_index, &cited_parents);
        for _ in 0..16 {
            if nodes[output_index].clause == raw_conclusion {
                break;
            }
            let current = nodes[output_index].clause.clone();
            let mut normalization_fuel = limits.max_comparison_steps;
            let normalization = if let Some((order, inverse)) =
                literal_permutation_witness_with_fuel(
                    &current,
                    &raw_conclusion,
                    &mut normalization_fuel,
                )? {
                Some((
                    raw_conclusion.clone(),
                    Kind::LiteralPermutation { order, inverse },
                ))
            } else if let Some((swaps, order, inverse)) = alpha_permutation_witness_with_fuel(
                &current,
                &raw_conclusion,
                &mut normalization_fuel,
            )? {
                Some((
                    raw_conclusion.clone(),
                    Kind::AlphaPermutation {
                        swaps,
                        order,
                        inverse,
                    },
                ))
            } else if ordinary_symmetry_transport
                && clause_single_equality_symmetry(&current, &raw_conclusion)
            {
                Some((raw_conclusion.clone(), Kind::Symmetry))
            } else if ordinary_symmetry_transport
                && let Some(symmetry) =
                    equality_symmetry_alpha_transport(&current, &raw_conclusion, limits)?
            {
                Some((symmetry, Kind::Symmetry))
            } else if let Ok(certificate) =
                condensation_certificate(&current, &raw_conclusion, limits)
            {
                Some((raw_conclusion.clone(), Kind::Condensation(certificate)))
            } else if avatar_ancestor
                && let Some((certificate, conclusion)) =
                    avatar_condensation_transport(&current, &raw_conclusion, limits)
            {
                Some((conclusion, Kind::Condensation(certificate)))
            } else if avatar_ancestor
                && let Ok(certificate) = weakening_certificate(&current, &raw_conclusion)
            {
                Some((raw_conclusion.clone(), Kind::Weakening(certificate)))
            } else {
                None
            };
            let Some((clause, kind)) = normalization else {
                return Err(format!(
                    "node `{}` conclusion requires an unsupported or unverified transport",
                    node.name,
                ));
            };
            if nodes.len() >= MAX_NODES {
                return Err("expanded DAG node ceiling".into());
            }
            let normalization_index = nodes.len();
            nodes.push(WireNode {
                clause,
                parents: vec![output_index],
                kind,
            });
            output_index = normalization_index;
        }
        if nodes[output_index].clause != raw_conclusion {
            return Err(format!(
                "node `{}` conclusion requires an unsupported or unverified transport",
                node.name,
            ));
        }
        if avatar_ancestor {
            synthetic_avatar_nodes.extend(avatar_node_start..nodes.len());
        }
        lowered_wire_nodes[*index].extend(avatar_node_start..nodes.len());
        indices.insert(node.name, output_index);
        clause_sets.insert(node.name.to_string(), vec![output_index]);
        if is_definition || identity_from_synthetic_definition || collapsed_definition_reflexivity {
            synthetic_definition_nodes.insert(inference_index);
            synthetic_definition_nodes.insert(output_index);
        }
        if is_definition {
            definition_nodes.insert(output_index);
            // Mirror the kernel: a definition node's own symbols do not
            // enter `known_symbols` (only its declared symbol is
            // registered, via `defined_symbols` in `verify_definition`),
            // so chained definitions may mention later-defined symbols
            // in their right-hand sides.
        } else {
            collect_all_symbols(node_formula, &mut known_symbols);
        }
    }
    let roots: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| n.clause.is_empty() && !nodes.iter().any(|n| n.parents.contains(i)))
        .map(|(i, _)| i)
        .collect();
    if roots.len() != 1 {
        return Err("expected exactly one empty root".into());
    }
    // The verified DAG contract requires every supplied node to lie in the
    // root ancestor closure. Definition elimination can disconnect the
    // synthetic reflexivity/identity chain, and FOF clausification can leave
    // sibling IndexedInput nodes unused. Prune only those explicitly tracked
    // synthetic nodes. Every other disconnected proof node still reaches the
    // checker and fails closed.
    let mut root = roots[0];
    let mut ancestors: HashSet<usize> = HashSet::new();
    let mut stack = vec![root];
    while let Some(idx) = stack.pop() {
        if ancestors.insert(idx) {
            let node = nodes
                .get(idx)
                .ok_or_else(|| format!("invalid root ancestor node index {idx}"))?;
            stack.extend(node.parents.iter().copied());
        }
    }
    let background_ac_used = background_ac_nodes
        .iter()
        .any(|index| ancestors.contains(index));
    if let Some(trace) = input_trace.as_deref_mut() {
        for decision in &mut trace.problem_inputs {
            if decision.background_ac_clause_selected {
                decision.background_ac_input_in_root_ancestry =
                    decision.provisional_input_positions.iter().any(|input_index| {
                        nodes.iter().enumerate().any(|(node_index, node)| {
                            background_ac_nodes.contains(&node_index)
                                && ancestors.contains(&node_index)
                                && matches!(&node.kind, Kind::IndexedInput(found) if found == input_index)
                        })
                    });
            }
        }
    }
    let mut prunable = HashSet::new();
    // The programmatic limit is authoritative, in particular so an explicit
    // `--no-prune` cannot be reversed by a process-global environment value.
    // The environment may only opt an enabled caller back out for diagnostics.
    let prune_environment = std::env::var("MRS_PRUNE_UNREFERENCED").ok();
    let prune_unreferenced =
        effective_prune_unreferenced(limits.prune_unreferenced, prune_environment.as_deref());
    if prune_unreferenced {
        for idx in 0..nodes.len() {
            if !ancestors.contains(&idx) {
                prunable.insert(idx);
            }
        }
    }
    for idx in synthetic_definition_nodes {
        if idx >= nodes.len() {
            return Err(format!(
                "synthetic definition node index {idx} is out of range"
            ));
        }
        if !ancestors.contains(&idx) {
            prunable.insert(idx);
        }
    }
    for idx in synthetic_avatar_nodes {
        if idx >= nodes.len() {
            return Err(format!("synthetic AVATAR node index {idx} is out of range"));
        }
        if !ancestors.contains(&idx) {
            prunable.insert(idx);
        }
    }
    for idx in synthetic_background_ac_nodes {
        if idx >= nodes.len() {
            return Err(format!(
                "synthetic background-AC node index {idx} is out of range"
            ));
        }
        if !ancestors.contains(&idx) {
            prunable.insert(idx);
        }
    }
    for group in synthetic_input_groups {
        if group.iter().any(|idx| *idx >= nodes.len()) {
            return Err("synthetic IndexedInput node index is out of range".into());
        }
        // A wholly disconnected proof leaf is not an optional clausification
        // sibling: retain it so the checker rejects the genuine disconnected
        // proof node. Only prune unused siblings of a leaf expansion that is
        // otherwise represented in the root closure.
        if group.iter().any(|idx| ancestors.contains(idx)) {
            prunable.extend(group.into_iter().filter(|idx| !ancestors.contains(idx)));
        }
    }
    if background_ac_used
        && (0..nodes.len()).any(|index| !ancestors.contains(&index) && !prunable.contains(&index))
    {
        return Err("background AC replay leaves a genuine disconnected node".into());
    }
    if std::env::var("TRACE_DISCONNECTED_NODES").is_ok() {
        for (idx, node) in nodes.iter().enumerate() {
            if !ancestors.contains(&idx) && !prunable.contains(&idx) {
                let kind_tag = match &node.kind {
                    #[cfg(test)]
                    Kind::Input => "Input".to_string(),
                    Kind::IndexedInput(p) => format!("IndexedInput({p})"),
                    Kind::Superposition(_) => "Superposition".to_string(),
                    Kind::LiteralPermutation { .. } => "LiteralPermutation".to_string(),
                    Kind::AlphaPermutation { .. } => "AlphaPermutation".to_string(),
                    Kind::Resolution(l, r) => format!("Resolution({l},{r})"),
                    Kind::FirstOrderResolution(_) => "FirstOrderResolution".to_string(),
                    Kind::EqualityResolution(_) => "EqualityResolution".to_string(),
                    Kind::Factoring(_) => "Factoring".to_string(),
                    Kind::EqualityFactoring(_) => "EqualityFactoring".to_string(),
                    Kind::SubsumptionResolution(_) => "SubsumptionResolution".to_string(),
                    Kind::Weakening(_) => "Weakening".to_string(),
                    Kind::Demodulation(_) => "Demodulation".to_string(),
                    Kind::Instantiation(_) => "Instantiation".to_string(),
                    Kind::Condensation(_) => "Condensation".to_string(),
                    Kind::Reflexivity => "Reflexivity".to_string(),
                    Kind::Transitivity => "Transitivity".to_string(),
                    Kind::Symmetry => "Symmetry".to_string(),
                    Kind::ExcludedMiddle => "ExcludedMiddle".to_string(),
                    Kind::Congruence => "Congruence".to_string(),
                    Kind::Tautology => "Tautology".to_string(),
                };
                eprintln!(
                    "TRACE_DISCONNECTED: idx={idx}, kind={kind_tag}, parents={:?}, clause_lits={}",
                    node.parents,
                    node.clause.len()
                );
            }
        }
    }
    if !prunable.is_empty() {
        // A disconnected proof node is intentionally retained so the checker
        // can reject the non-closed DAG. If that node references an otherwise
        // prunable synthetic dependency, retain the dependency (and its own
        // parents) rather than producing an invalid remap or silently deleting
        // genuine ancestry.
        loop {
            let required: HashSet<_> = nodes
                .iter()
                .enumerate()
                .filter(|(idx, _)| !prunable.contains(idx))
                .flat_map(|(_, node)| node.parents.iter().copied())
                .filter(|idx| prunable.contains(idx))
                .collect();
            if required.is_empty() {
                break;
            }
            for idx in required {
                prunable.remove(&idx);
            }
        }

        let mut remap: HashMap<usize, usize> = HashMap::new();
        let mut kept: Vec<WireNode> = Vec::new();
        for (idx, node) in nodes.into_iter().enumerate() {
            if prunable.contains(&idx) {
                continue;
            }
            remap.insert(idx, kept.len());
            kept.push(node);
        }
        for node in &mut kept {
            for parent in &mut node.parents {
                *parent = remap.get(parent).copied().ok_or_else(|| {
                    format!("inconsistent synthetic-node remap for parent {parent}")
                })?;
            }
        }
        root = remap
            .get(&root)
            .copied()
            .ok_or("inconsistent synthetic-node remap pruned the root")?;
        nodes = kept;
    }
    // Prune inputs no IndexedInput node references (large problems
    // clausify thousands of premises a given proof never cites). The
    // checked theorem over the referenced subset still implies
    // unsatisfiability of the full clausified premise set.
    let referenced_inputs: HashSet<usize> = nodes
        .iter()
        .filter_map(|node| match node.kind {
            Kind::IndexedInput(idx) => Some(idx),
            _ => None,
        })
        .collect();
    let mut final_input_remap: Option<HashMap<usize, usize>> = None;
    if referenced_inputs.len() < inputs.len() {
        let mut remap: HashMap<usize, usize> = HashMap::new();
        let mut kept_inputs: Vec<Vec<Literal>> = Vec::new();
        for (idx, clause) in inputs.into_iter().enumerate() {
            if referenced_inputs.contains(&idx) {
                remap.insert(idx, kept_inputs.len());
                kept_inputs.push(clause);
            }
        }
        for node in &mut nodes {
            if let Kind::IndexedInput(idx) = &mut node.kind {
                *idx = remap.get(idx).copied().ok_or("pruned input index")?;
            }
        }
        inputs = kept_inputs;
        final_input_remap = Some(remap);
    }
    if let Some(trace) = input_trace {
        let map_positions = |positions: &[usize]| {
            positions
                .iter()
                .filter_map(|position| {
                    final_input_remap
                        .as_ref()
                        .map_or(Some(*position), |remap| remap.get(position).copied())
                })
                .collect::<Vec<_>>()
        };
        for decision in &mut trace.problem_inputs {
            decision.final_input_positions = map_positions(&decision.provisional_input_positions);
        }
        for alignment in &mut trace.leaf_alignments {
            alignment.final_input_positions = map_positions(&alignment.provisional_input_positions);
        }
    }
    let search_ms = t_search_start.elapsed().as_millis() as u64;
    let t_encode_start = Instant::now();
    let mut wire = Wire::with_version_and_ceiling(2, wire_version, limits.max_wire_tokens);
    wire.n(nodes.len())?;
    wire.n(root)?;
    wire.n(inputs.len())?;
    for clause in &inputs {
        wire.clause(clause)?;
    }
    for (i, node) in nodes.iter().enumerate() {
        wire.n(i)?;
        wire.clause(&node.clause)?;
        wire.n(match node.kind {
            #[cfg(test)]
            Kind::Input => 0,
            Kind::IndexedInput(_) => 21,
            Kind::Superposition(_) => 1,
            Kind::LiteralPermutation { .. } => 19,
            Kind::AlphaPermutation { .. } => 20,
            Kind::Resolution(_, _) => 3,
            Kind::FirstOrderResolution(_) => 4,
            Kind::EqualityResolution(_) => 5,
            Kind::Factoring(_) => 6,
            Kind::EqualityFactoring(_) => 7,
            Kind::SubsumptionResolution(_) => 8,
            Kind::Weakening(_) => 9,
            Kind::Demodulation(_) => 10,
            Kind::Instantiation(_) => 11,
            Kind::Condensation(_) => 12,
            Kind::Reflexivity => 13,
            Kind::Transitivity => 14,
            Kind::Symmetry => 15,
            Kind::ExcludedMiddle => 16,
            Kind::Congruence => 17,
            Kind::Tautology => 18,
        })?;
        wire.n(node.parents.len())?;
        for p in &node.parents {
            wire.n(*p)?;
        }
        match &node.kind {
            #[cfg(test)]
            Kind::Input => {}
            Kind::IndexedInput(index) => wire.n(*index)?,
            Kind::Superposition(c) => c.encode(&mut wire)?,
            Kind::LiteralPermutation { order, inverse } => {
                wire.indices(order)?;
                wire.indices(inverse)?;
            }
            Kind::AlphaPermutation {
                swaps,
                order,
                inverse,
            } => {
                wire.variable_swaps(swaps)?;
                wire.indices(order)?;
                wire.indices(inverse)?;
            }
            Kind::Resolution(lp, rp) => {
                wire.n(*lp)?;
                wire.n(*rp)?;
            }
            Kind::FirstOrderResolution(c) => c.encode(&mut wire)?,
            Kind::EqualityResolution(c) => c.encode(&mut wire)?,
            Kind::Factoring(c) => c.encode(&mut wire)?,
            Kind::EqualityFactoring(c) => c.encode(&mut wire)?,
            Kind::SubsumptionResolution(c) => c.encode(&mut wire)?,
            Kind::Weakening(c) => c.encode(&mut wire)?,
            Kind::Demodulation(c) => c.encode(&mut wire)?,
            Kind::Instantiation(c) => c.encode(&mut wire)?,
            Kind::Condensation(c) => c.encode(&mut wire)?,
            Kind::Reflexivity => {}
            Kind::Transitivity => {}
            Kind::Symmetry => {}
            Kind::ExcludedMiddle => {}
            Kind::Congruence => {}
            Kind::Tautology => {}
        }
    }
    let token_count = wire.words.len();
    let bytes = wire.finish()?;
    let encode_ms = t_encode_start.elapsed().as_millis() as u64;
    Ok(DagRequestProfile {
        bytes,
        node_count: nodes.len(),
        token_count,
        prep_ms,
        search_ms,
        encode_ms,
    })
}

/// Detailed stage-level timing and resource measurements for the Verus bridge.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ShadowProfile {
    pub t_load_ms: u64,
    pub t_strict_ms: u64,
    pub t_bridge_prep_ms: u64,
    pub t_bridge_search_ms: u64,
    pub t_encode_ms: u64,
    pub t_verus_ms: u64,
    pub t_bridge_total_ms: u64,
    pub t_total_ms: u64,
    pub wire_tokens: usize,
    pub wire_bytes: usize,
    pub dag_nodes: usize,
}

/// Run the compiled verified DAG checker as an independent shadow check, collecting stage profiling.
pub fn check_tptp_dag_profiled(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    config: &VerusConfig,
) -> (ShadowReport, ShadowProfile) {
    let mut profile = ShadowProfile::default();
    if config.wire_version != WireVersion::V1 {
        profile.t_bridge_total_ms = 0;
        let mut report = unknown(
            "wire-v2 request synthesis is host-only; no verified V2 checker or decoder is installed",
        );
        report.profile = Some(profile.clone());
        return (report, profile);
    }
    let t_bridge_start = Instant::now();
    let (problem, proof) = match (resolved_problem_snapshot(problem), owned_snapshot(proof)) {
        (Ok(problem), Ok(proof)) => (problem, proof),
        (Err(error), _) | (_, Err(error)) => return (unknown(error), profile),
    };
    match dag_request_profiled(
        problem.problem(),
        proof.problem(),
        source,
        limits,
        config.wire_version,
    ) {
        Ok(req) => {
            profile.t_bridge_prep_ms = req.prep_ms;
            profile.t_bridge_search_ms = req.search_ms;
            profile.t_encode_ms = req.encode_ms;
            profile.wire_tokens = req.token_count;
            profile.wire_bytes = req.bytes.len();
            profile.dag_nodes = req.node_count;
            let mut child_config = config.clone();
            if let Some(deadline) = limits.deadline {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    profile.t_bridge_total_ms = t_bridge_start.elapsed().as_millis() as u64;
                    let mut report = unknown("verification deadline expired before checker launch");
                    report.profile = Some(profile.clone());
                    return (report, profile);
                }
                child_config.timeout = child_config.timeout.min(remaining);
            }
            let t_child = Instant::now();
            let mut report = run(&child_config, req.bytes, req.node_count, true);
            profile.t_verus_ms = t_child.elapsed().as_millis() as u64;
            profile.t_bridge_total_ms = t_bridge_start.elapsed().as_millis() as u64;
            report.profile = Some(profile.clone());
            (report, profile)
        }
        Err(e) => {
            profile.t_bridge_total_ms = t_bridge_start.elapsed().as_millis() as u64;
            let mut report = unknown(e);
            report.profile = Some(profile.clone());
            (report, profile)
        }
    }
}

/// Run the compiled verified DAG checker as an independent shadow check.
pub fn check_tptp_dag(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    config: &VerusConfig,
) -> ShadowReport {
    check_tptp_dag_profiled(problem, proof, source, limits, config).0
}

/// Make the included-premise closure explicit and owned before lowering.
/// Unresolved includes are rejected and formula-level annotations are preserved
/// exactly. Duplicate problem names are retained: strict leaf matching treats
/// them existentially by role and bounded formula equivalence, and the bridge
/// carries the matching premise's positional input index into V1 IR.
fn resolved_problem_snapshot(
    problem: &mrs_tptp::TPTPProblem<'_>,
) -> Result<mrs_tptp::owned::OwnedTPTPProblem, String> {
    if !problem.includes.is_empty() {
        return Err("unresolved problem includes; load through mrs-proover first".into());
    }
    let mut source = String::new();
    for formula in &problem.formulas {
        source.push_str(&formula.to_string());
        source.push('\n');
        if source.len() > MAX_BYTES {
            return Err("resolved problem snapshot byte ceiling".into());
        }
    }
    let owned = mrs_tptp::owned::parse_tptp_owned(source).map_err(|e| e.to_string())?;
    validate_snapshot_formulas(problem, owned.problem(), "problem")?;
    Ok(owned)
}

fn validate_snapshot_formulas(
    original: &mrs_tptp::TPTPProblem<'_>,
    reparsed: &mrs_tptp::TPTPProblem<'_>,
    kind: &str,
) -> Result<(), String> {
    if reparsed.formulas.len() != original.formulas.len() {
        return Err(format!("{kind} snapshot did not preserve every formula"));
    }
    for (before, after) in original.formulas.iter().zip(&reparsed.formulas) {
        if before.name() != after.name()
            || before.role() != after.role()
            || before.to_string() != after.to_string()
        {
            return Err(format!(
                "{kind} snapshot changed formula identity or syntax"
            ));
        }
    }
    Ok(())
}

fn owned_snapshot(
    problem: &mrs_tptp::TPTPProblem<'_>,
) -> Result<mrs_tptp::owned::OwnedTPTPProblem, String> {
    if !problem.includes.is_empty() {
        return Err("proof includes are unsupported".into());
    }
    let mut source = String::new();
    for formula in &problem.formulas {
        source.push_str(&formula.to_string());
        source.push('\n');
        if source.len() > MAX_BYTES {
            return Err("proof snapshot byte ceiling".into());
        }
    }
    let owned = mrs_tptp::owned::parse_tptp_owned(source).map_err(|e| e.to_string())?;
    if !owned.problem().includes.is_empty() {
        return Err("proof snapshot introduced unresolved includes".into());
    }
    validate_snapshot_formulas(problem, owned.problem(), "proof")?;
    Ok(owned)
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn v1_wire_ceiling_is_clamped_to_verified_tokenizer_limit() {
        assert_eq!(
            Wire::new(2, 1_000_000).token_ceiling,
            VERIFIED_V1_WIRE_MAX_TOKENS
        );
        assert_eq!(
            Wire::new_v2(2, 1_000_000).token_ceiling,
            1_000_000,
            "V2 is a host-only measurement encoder"
        );
        assert_eq!(VerificationLimits::default().max_wire_tokens, 1_000_000);
    }

    #[test]
    fn prune_environment_can_disable_but_not_enable_pruning() {
        assert!(effective_prune_unreferenced(true, None));
        assert!(effective_prune_unreferenced(true, Some("1")));
        assert!(!effective_prune_unreferenced(true, Some("0")));
        assert!(!effective_prune_unreferenced(false, None));
        assert!(!effective_prune_unreferenced(false, Some("1")));
    }

    #[test]
    fn problem_snapshot_preserves_duplicate_named_premises() {
        let problem = mrs_tptp::parse_tptp("cnf(ax,axiom,p). cnf(ax,axiom,q). ").unwrap();
        let snapshot = resolved_problem_snapshot(&problem).expect("lossless duplicate snapshot");
        assert_eq!(snapshot.problem().formulas.len(), 2);
        assert!(
            snapshot
                .problem()
                .formulas
                .iter()
                .all(|formula| formula.name() == "ax")
        );
    }

    #[test]
    fn proof_snapshot_requires_exact_formula_and_inference_preservation() {
        let proof = mrs_tptp::parse_tptp(
            "cnf(left,axiom,p(a)). cnf(right,axiom,~p(a)). \
             cnf(step,plain,$false,inference(resolution,[status(thm)],[left,right])).",
        )
        .unwrap();
        let snapshot = owned_snapshot(&proof).expect("lossless proof snapshot");
        validate_snapshot_formulas(&proof, snapshot.problem(), "proof")
            .expect("snapshot preserves all formulas");

        let changed_parent = mrs_tptp::parse_tptp(
            "cnf(left,axiom,p(a)). cnf(right,axiom,~p(a)). \
             cnf(step,plain,$false,inference(resolution,[status(thm)],[left,forged])).",
        )
        .unwrap();
        assert_eq!(proof.formulas[2].name(), changed_parent.formulas[2].name());
        assert_eq!(proof.formulas[2].role(), changed_parent.formulas[2].role());
        assert!(
            validate_snapshot_formulas(&proof, &changed_parent, "proof")
                .unwrap_err()
                .contains("changed formula identity or syntax")
        );

        let dropped = mrs_tptp::parse_tptp("cnf(left,axiom,p(a)).").unwrap();
        assert!(
            validate_snapshot_formulas(&proof, &dropped, "proof")
                .unwrap_err()
                .contains("did not preserve every formula")
        );
    }
}

#[cfg(test)]
mod dag_boundary_tests {
    use super::*;

    #[test]
    fn dag_bridge_rejects_proof_type_declarations_instead_of_skipping_them() {
        let problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p). ").unwrap();
        let proof = mrs_tptp::parse_tptp(
            "tff(p_type,type,p:$o). \
             cnf(a,axiom,p,file('input',a)). \
             cnf(b,axiom,~p,file('input',b)). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b])).",
        )
        .unwrap();
        let error = dag_request(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        )
        .unwrap_err();
        assert!(
            error.contains("type declarations in proofs are unsupported"),
            "{error}"
        );
    }

    #[test]
    fn restricted_universal_fof_clause_proofs_lower_and_fail_closed() {
        let parsed = mrs_tptp::parse_tptp("fof(c,axiom,![X,Y]:(~p(X)|q(f(Y)))).").unwrap();
        let mut symbols = SymbolTable::new();
        let clause = supported_clause(
            &mut symbols,
            &parsed.formulas[0],
            VerificationLimits::default(),
        )
        .unwrap();
        assert_eq!(clause.len(), 2);
        assert!(!clause[0].positive);
        assert!(clause[1].positive);

        for unsupported in [
            "fof(conj,axiom,![X]:(p(X)&q(X))).",
            "fof(exists,axiom,?[X]:p(X)).",
            "fof(free,axiom,p(X)).",
            "fof(defined,axiom,$less(1,2)).",
        ] {
            let parsed = mrs_tptp::parse_tptp(unsupported).unwrap();
            let error = supported_clause(
                &mut symbols,
                &parsed.formulas[0],
                VerificationLimits::default(),
            )
            .unwrap_err();
            assert!(!error.is_empty(), "{unsupported} unexpectedly lowered");
        }

        let fof_problem = mrs_tptp::parse_tptp("fof(a,axiom,p).").unwrap();
        let cnf_proof = mrs_tptp::parse_tptp(
            "cnf(a,axiom,p,file('input',a)). \
             cnf(b,axiom,~p,file('input',b)). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b])).",
        )
        .unwrap();
        let error = dag_request(
            &fof_problem,
            &cnf_proof,
            Some("input"),
            VerificationLimits::default(),
        )
        .unwrap_err();
        // FOF problems are clausified for the bridge now, so this proof
        // fails -- still fail-closed -- at leaf binding for the missing
        // premise `b` instead of at the old CNF-only problem gate.
        assert!(error.contains("missing problem formula"), "{error}");
    }

    #[test]
    fn archived_prover9_syn343_clause_dag_lowers_to_exact_input_ir() {
        let problem = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/SYN343-1.p"
        ))
        .unwrap();
        let proof = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/SYN343-1-Prover9-2026-6A.s"
        ))
        .unwrap();
        let (request, node_count) = dag_request(
            &problem,
            &proof,
            Some("theBenchmark.p"),
            VerificationLimits::default(),
        )
        .unwrap();
        // The compiled bridge suite checks exact expanded counts against the
        // corpus manifest. Here check that lowering retains explicit steps.
        assert!(node_count > proof.formulas.len());
        assert!(!request.is_empty());
    }

    #[test]
    fn archived_prover9_puz001_clause_dag_lowers_to_exact_input_ir() {
        let problem = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/PUZ001-1.p"
        ))
        .unwrap();
        let proof = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/PUZ001-1-Prover9-2026-6A.s"
        ))
        .unwrap();
        let (request, node_count) = dag_request(
            &problem,
            &proof,
            Some("theBenchmark.p"),
            VerificationLimits::default(),
        )
        .unwrap();
        assert!(node_count > proof.formulas.len());
        assert!(!request.is_empty());
    }

    #[test]
    fn archived_prover9_puz001_equality_dag_lowers_to_exact_input_ir() {
        let problem = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/PUZ001-2.p"
        ))
        .unwrap();
        let proof = mrs_tptp::parse_tptp(include_str!(
            "../../../formal/superposition-checker/fixtures/PUZ001-2-Prover9-2026-6A.s"
        ))
        .unwrap();
        let (request, node_count) = dag_request(
            &problem,
            &proof,
            Some("theBenchmark.p"),
            VerificationLimits::default(),
        )
        .unwrap();
        assert!(node_count > proof.formulas.len());
        assert!(!request.is_empty());
    }

    #[test]
    fn avatar_component_transport_preserves_producer_literal_order() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(top,axiom,p(a)|p(a)|q(a)). cnf(eq,axiom,a=b). \
             cnf(np,axiom,~p(b)). cnf(nq,axiom,~q(b)).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "cnf(top,axiom,p(a)|p(a)|q(a),file('input',top)).
             cnf(eq,axiom,a=b,file('input',eq)).
             cnf(np,axiom,~p(b),file('input',np)).
             cnf(nq,axiom,~q(b),file('input',nq)).
             cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0,1]),branch(1,spl0_2,[2])],[])],[top])).
             cnf(cp,plain,p(a)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
             cnf(cq,plain,q(a)|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
             cnf(dp,plain,p(b)|~spl0_1,inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0]))],[cp,eq])).
             cnf(dq,plain,q(b)|~spl0_2,inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0]))],[cq,eq])).
             cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[dp,np])).
             cnf(eq_branch,plain,~spl0_2,inference(resolution,[status(thm)],[dq,nq])).
             cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
             cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq_branch])).
             cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq])],[split,bp,bq])).",
        )
        .unwrap();
        let limits = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let error = dag_request(&problem, &proof, Some("input"), limits).unwrap_err();
        assert!(
            error.contains("node `bot`"),
            "component/demodulation transport must progress past dq; got: {error}"
        );
        assert!(
            !error.contains("no supported demodulation"),
            "literal zero of cq must refer to q(a), not the unsplit p(a): {error}"
        );
    }

    #[test]
    fn avatar_component_transport_freshens_inserted_complement_variables() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(source,axiom,~p(X)|q(f(Y))). cnf(np,axiom,p(a)). \
             cnf(nq,axiom,~q(f(b))).",
        )
        .unwrap();
        let proof_text = "cnf(source,axiom,~p(X)|q(f(Y)),file('input',source)).
            cnf(np,axiom,p(a),file('input',np)).
            cnf(nq,axiom,~q(f(b)),file('input',nq)).
            cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
            cnf(cp,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
            cnf(cq,plain,q(f(Y))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
            cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
            cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
            cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
            cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
            cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq])],[split,bp,bq])).";
        let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
        let limits = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), limits).unwrap();
        assert_eq!(node_count, 6, "component complement variables are fresh");

        for forged in [
            proof_text.replace("q(f(Y))|~spl0_2", "q(g(Y))|~spl0_2"),
            proof_text.replace("branch(1,spl0_2,[1])", "branch(1,spl0_2,[0])"),
        ] {
            let proof = mrs_tptp::parse_tptp(&forged).unwrap();
            assert!(
                dag_request(&problem, &proof, Some("input"), limits).is_err(),
                "forged component unexpectedly lowered: {forged}"
            );
        }
    }

    #[test]
    fn alternative_premise_alignment_uses_strict_leaf_semantics() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(ax, axiom, p(a)). cnf(ax, axiom, p(a)). cnf(ax, conjecture, p(a)).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp("cnf(leaf, axiom, p(a), file('input', ax)).").unwrap();
        let node = Node {
            name: proof.formulas[0].name(),
            role: proof.formulas[0].role(),
            parents: Vec::new(),
            rule: None,
            formula: &proof.formulas[0],
            is_false: false,
        };
        let mut symbols = SymbolTable::new();
        let alternative = find_alternative_encodable_premise(
            &node,
            &problem,
            &[Vec::new(), vec![17], vec![18]],
            0,
            Some("input"),
            &mut symbols,
            VerificationLimits::default(),
        )
        .unwrap();
        assert_eq!(
            alternative,
            Some(1),
            "role-incompatible conjecture must not replace the matching premise"
        );

        let mut exhausted = VerificationLimits::default();
        exhausted.max_comparison_steps = 0;
        let verdict = find_alternative_encodable_premise(
            &node,
            &problem,
            &[Vec::new(), vec![17], vec![18]],
            0,
            Some("input"),
            &mut symbols,
            exhausted,
        )
        .unwrap_err();
        assert!(
            matches!(verdict, KernelVerdict::Inconclusive(reason) if reason.contains("comparison-step limit"))
        );
    }

    #[test]
    fn fof_background_ac_prefilter_only_admits_exact_axiom_shapes() {
        for source in [
            "fof(comm,axiom,![X,Y]:f(X,Y)=f(Y,X)).",
            "fof(assoc,axiom,![X,Y,Z]:f(f(X,Y),Z)=f(X,f(Y,Z))).",
            "fof(assoc_reverse,axiom,f(X,f(Y,Z))=f(f(X,Y),Z)).",
        ] {
            let parsed = mrs_tptp::parse_tptp(source).unwrap();
            assert!(
                is_fof_background_ac_candidate(&parsed.formulas[0]),
                "missed AC candidate: {source}"
            );
        }
        for source in [
            "fof(exists,axiom,?[X,Y]:f(X,Y)=f(Y,X)).",
            "fof(same,axiom,![X]:f(X,X)=f(X,X)).",
            "fof(nonassoc,axiom,![X,Y,Z]:f(f(X,Y),Z)=f(f(Y,Z),X)).",
            "fof(predicate,axiom,![X,Y]:p(X,Y)).",
        ] {
            let parsed = mrs_tptp::parse_tptp(source).unwrap();
            assert!(
                !is_fof_background_ac_candidate(&parsed.formulas[0]),
                "admitted non-AC shape: {source}"
            );
        }
    }

    #[test]
    fn lazy_premise_scan_preserves_uncited_fof_background_ac_axioms() {
        let problem = mrs_tptp::parse_tptp(
            "fof(plus_commutative,axiom,![X,Y]:plus(X,Y)=plus(Y,X)).
             fof(one,axiom,plus(int_one,K)=K).
             fof(target,axiom,p(plus(K,int_one))|q).
             fof(np,axiom,~p(K)).
             fof(nq,axiom,~q).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "fof(one,axiom,plus(int_one,K)=K,file('input',one)).
             fof(target,axiom,p(plus(K,int_one))|q,file('input',target)).
             fof(np,axiom,~p(K),file('input',np)).
             fof(nq,axiom,~q,file('input',nq)).
             cnf(sp,plain,p(K)|q,inference(superposition,[status(thm)],[one,target])).
             cnf(r1,plain,q,inference(resolution,[status(thm)],[sp,np])).
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,nq])).",
        )
        .unwrap();
        let limits = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let trace = diagnostic_dag_request_profile_with_input_trace(
            &problem,
            &proof,
            Some("input"),
            limits,
        );
        let trace_profile = trace.result.as_ref().expect("traced AC request");
        let (ordinary_bytes, node_count) = dag_request(&problem, &proof, Some("input"), limits)
            .expect("uncited FOF commutativity must remain an IndexedInput ancestor candidate");
        assert_eq!(trace_profile.bytes, ordinary_bytes);
        assert_eq!(trace_profile.node_count, node_count);
        assert!(node_count >= proof.formulas.len());
        let commutativity = trace
            .problem_inputs
            .iter()
            .find(|decision| decision.formula_name == "plus_commutative")
            .expect("uncited commutativity trace");
        assert!(commutativity.background_ac_prefilter_candidate);
        assert!(commutativity.background_ac_clause_selected);
        assert!(commutativity.background_ac_input_in_root_ancestry);
    }

    #[test]
    fn subsumption_pivot_weakening_preserves_both_cited_parents() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(target,axiom,~d|q(a)|r(a)). cnf(active,axiom,r(X)|q(X)). \
             cnf(nq,axiom,~q(a)). cnf(nr,axiom,~r(a)).",
        )
        .unwrap();
        let proof_text = "cnf(target,axiom,~d|q(a)|r(a),file('input',target)).
            cnf(active,axiom,r(X)|q(X),file('input',active)).
            cnf(nq,axiom,~q(a),file('input',nq)).
            cnf(nr,axiom,~r(a),file('input',nr)).
            cnf(cut,plain,q(a)|r(a),inference(subsumption_resolution,[status(thm)],[target,active])).
            cnf(step,plain,r(a),inference(resolution,[status(thm)],[cut,nq])).
            cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,nr])).";
        let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
        let unpruned = VerificationLimits::default();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), unpruned),
            KernelVerdict::Certified
        );
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), unpruned).unwrap();
        assert_eq!(node_count, 8, "the checked weakening retains both parents");

        let sliced = VerificationLimits {
            prune_unreferenced: true,
            ..unpruned
        };
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), sliced).unwrap();
        assert_eq!(node_count, 8, "both citations remain in the sliced cone");

        let forged = proof_text.replace("cnf(cut,plain,q(a)|r(a),", "cnf(cut,plain,q(a)|r(b),");
        let forged = mrs_tptp::parse_tptp(&forged).unwrap();
        assert!(
            dag_request(&problem, &forged, Some("input"), sliced).is_err(),
            "forged conclusion must fail"
        );

        let disconnected_problem = mrs_tptp::parse_tptp(
            "cnf(target,axiom,~d|q(a)|r(a)). cnf(active,axiom,r(X)|q(X)). \
             cnf(nq,axiom,~q(a)). cnf(nr,axiom,~r(a)). cnf(extra,axiom,s).",
        )
        .unwrap();
        let disconnected_text = format!("{proof_text} cnf(extra,axiom,s,file('input',extra)).");
        let disconnected = mrs_tptp::parse_tptp(&disconnected_text).unwrap();
        let (_, node_count) = dag_request(
            &disconnected_problem,
            &disconnected,
            Some("input"),
            unpruned,
        )
        .unwrap();
        assert_eq!(
            node_count, 9,
            "no-prune retains a genuinely disconnected proof node"
        );
    }

    #[test]
    fn background_ac_replay_requires_exact_problem_ancestry_and_root_closure() {
        let limits = VerificationLimits::default();
        let problem_text = "cnf(src,axiom,f(a,f(b,c))=d). \
             cnf(target,axiom,p(f(f(a,c),b))). \
             cnf(comm,axiom,f(X,Y)=f(Y,X)). \
             cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
             cnf(neg,axiom,~p(d)).";
        let proof_text = "cnf(src,axiom,f(a,f(b,c))=d,file('input',src)). \
             cnf(target,axiom,p(f(f(a,c),b)),file('input',target)). \
             cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)). \
             cnf(neg,axiom,~p(d),file('input',neg)). \
             cnf(step,plain,p(d),inference(ac_superposition,[status(thm)],[src,target,assoc])). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
        let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
        let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
        assert_eq!(
            verify_strict_with_source(&problem, &proof, Some("input"), limits),
            KernelVerdict::Certified
        );
        let (_, node_count) = dag_request(&problem, &proof, Some("input"), limits).unwrap();
        assert_eq!(node_count, 9, "cited plus synthesized AC ancestry");

        let unused_text =
            problem_text.replace("cnf(assoc,", "cnf(unused,axiom,g(X,Y)=g(Y,X)). cnf(assoc,");
        let unused_problem = mrs_tptp::parse_tptp(&unused_text).unwrap();
        let (_, node_count) = dag_request(&unused_problem, &proof, Some("input"), limits).unwrap();
        assert_eq!(node_count, 9, "unused background axioms are pruned");

        let missing_text = problem_text.replace(" cnf(comm,axiom,f(X,Y)=f(Y,X)).", "");
        let missing_problem = mrs_tptp::parse_tptp(&missing_text).unwrap();
        let error = dag_request(&missing_problem, &proof, Some("input"), limits).unwrap_err();
        assert!(
            error.contains("no supported ordinary AC-superposition replay"),
            "{error}"
        );

        let forged_text = proof_text.replace("cnf(step,plain,p(d),", "cnf(step,plain,p(e),");
        let forged = mrs_tptp::parse_tptp(&forged_text).unwrap();
        let error = dag_request(&problem, &forged, Some("input"), limits).unwrap_err();
        assert!(
            error.contains("no supported ordinary AC-superposition replay"),
            "{error}"
        );

        let disconnected_text = format!("{problem_text} cnf(extra,axiom,q).");
        let disconnected_problem = mrs_tptp::parse_tptp(&disconnected_text).unwrap();
        let disconnected_proof_text =
            format!("{proof_text} cnf(extra,axiom,q,file('input',extra)).");
        let disconnected_proof = mrs_tptp::parse_tptp(&disconnected_proof_text).unwrap();
        assert_eq!(
            verify_strict_with_source(
                &disconnected_problem,
                &disconnected_proof,
                Some("input"),
                limits,
            ),
            KernelVerdict::Certified
        );
        let error = dag_request(
            &disconnected_problem,
            &disconnected_proof,
            Some("input"),
            limits,
        )
        .unwrap_err();
        assert_eq!(
            error,
            "background AC replay leaves a genuine disconnected node"
        );
    }
}

fn run(config: &VerusConfig, bytes: Vec<u8>, nodes: usize, dag: bool) -> ShadowReport {
    let mut report = unknown("checker did not respond");
    report.request_sha256 = Some(digest(&bytes));
    report.checked_nodes = nodes;
    let result = (|| -> Result<ShadowVerdict, String> {
        if config.wire_version != WireVersion::V1 {
            return Err(
                "wire-v2 request synthesis is host-only; no verified V2 checker or decoder is installed"
                    .into(),
            );
        }
        if config.timeout.is_zero() || config.timeout > Duration::from_secs(CHILD_CPU_SECONDS) {
            return Err("invalid checker timeout".into());
        }
        let (artifact, hash) = snapshot_artifact(&config.executable)?;
        report.artifact_sha256 = Some(hash.clone());
        let evidence = read_runtime_evidence(&config.executable, &hash)?;
        report.support_manifest = Some(evidence.support_manifest);
        report.support_manifest_sha256 = Some(evidence.support_manifest_sha256);
        report.build_evidence_sha256 = Some(evidence.build_evidence_sha256);
        if config.expected_sha256.len() != 64 || hash != config.expected_sha256 {
            return Err("checker artifact hash mismatch".into());
        }
        let mut command = Command::new(&artifact.0);
        command.arg("--wire-v1");
        configure_child(&mut command);
        let deadline = Instant::now() + config.timeout;
        let mut child = loop {
            match command.spawn() {
                Ok(child) => break child,
                // A concurrent fork can transiently inherit a writable snapshot
                // descriptor before CLOEXEC closes it. Wait within the caller's
                // deadline rather than spuriously declining a valid artifact.
                #[cfg(unix)]
                Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(format!("checker spawn: {e}")),
            }
        };
        let child_id = child.id();
        let mut stdin = child.stdin.take().ok_or("checker stdin missing")?;
        let stdout = child.stdout.take().ok_or("checker stdout missing")?;
        // Both pipes are drained concurrently; the deadline also covers blocked
        // input writes and a peer that floods stdout instead of reading stdin.
        let writer = std::thread::spawn(move || stdin.write_all(&bytes));
        let reader = std::thread::spawn(move || {
            let mut output = Vec::new();
            stdout.take(1025).read_to_end(&mut output).map(|_| output)
        });
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(5))
                }
                Ok(None) => break Err("checker timeout".to_owned()),
                Err(e) => break Err(format!("checker wait: {e}")),
            }
        };
        if status.is_err() {
            let _ = child.kill();
            let _ = child.wait();
            #[cfg(unix)]
            kill_process_group(child_id);
        }
        // An exited child may have forked peers holding pipe ends. Never block
        // waiting on their threads; unfinished pipe work is an unknown result.
        while (!writer.is_finished() || !reader.is_finished()) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if !writer.is_finished() || !reader.is_finished() {
            #[cfg(unix)]
            kill_process_group(child_id);
            if !status.as_ref().is_ok_and(|exit| exit.success()) {
                return Err("checker process failed".into());
            }
            return Err("checker pipe timeout".into());
        }
        writer
            .join()
            .map_err(|_| "checker writer panicked")?
            .map_err(|e| e.to_string())?;
        let output = reader
            .join()
            .map_err(|_| "checker reader panicked")?
            .map_err(|e| e.to_string())?;
        if !status?.success() || output.len() > 1024 {
            return Err("checker failed or exceeded response bound".into());
        }
        match output.as_slice() {
            b"MRS_VERUS 1 Accepted\n" if !dag => Ok(ShadowVerdict::AcceptedStepIr),
            b"MRS_VERUS 1 CertifiedIR\n" if dag => Ok(ShadowVerdict::CertifiedDagIr),
            b"MRS_VERUS 1 Rejected\n" => Ok(ShadowVerdict::RejectedIr),
            b"MRS_VERUS 1 Unknown\n" => Err("verified checker returned Unknown".into()),
            _ => Err("checker version or protocol mismatch".into()),
        }
    })();
    report.verdict = result.unwrap_or_else(ShadowVerdict::Unknown);
    report
}

#[cfg(test)]
mod runtime_evidence_tests {
    use super::*;

    fn write_evidence(executable: &Path, artifact: &[u8], manifest_json: &str) -> PathBuf {
        let support_manifest: serde_json::Value =
            serde_json::from_str(manifest_json).expect("test support manifest is valid JSON");
        let evidence = serde_json::json!({
            "protocol_version": 1,
            "artifact_sha256": digest(artifact),
            "supported_rules": support_manifest,
            "supported_rules_json": manifest_json,
            "supported_rules_sha256": digest(manifest_json.as_bytes()),
        });
        let path = runtime_evidence_path(executable);
        std::fs::write(&path, serde_json::to_vec(&evidence).unwrap()).unwrap();
        path
    }

    #[test]
    fn runtime_evidence_is_hash_bound_and_carries_the_full_manifest() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("checker");
        let artifact = b"verified checker artifact";
        let manifest_json =
            r#"{"schema_version":1,"rules":[{"id":"rule-a"}],"limits":{"max_nodes":512}}"#;
        std::fs::write(&executable, artifact).unwrap();
        let sidecar = write_evidence(&executable, artifact, manifest_json);
        let sidecar_bytes = std::fs::read(&sidecar).unwrap();

        let evidence = read_runtime_evidence(&executable, &digest(artifact)).unwrap();
        assert_eq!(evidence.support_manifest["schema_version"], 1);
        assert_eq!(evidence.support_manifest["rules"][0]["id"], "rule-a");
        assert_eq!(
            evidence.support_manifest_sha256,
            digest(manifest_json.as_bytes())
        );
        assert_eq!(evidence.build_evidence_sha256, digest(&sidecar_bytes));
        assert!(read_runtime_evidence(&executable, &digest(b"different artifact")).is_err());

        let sidecar_json: serde_json::Value = serde_json::from_slice(&sidecar_bytes).unwrap();
        let mut tampered = sidecar_json;
        tampered["supported_rules_sha256"] = serde_json::json!("0".repeat(64));
        std::fs::write(&sidecar, serde_json::to_vec(&tampered).unwrap()).unwrap();
        assert!(read_runtime_evidence(&executable, &digest(artifact)).is_err());

        let valid_sidecar = write_evidence(&executable, artifact, manifest_json);
        let mut tampered_copy: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&valid_sidecar).unwrap()).unwrap();
        tampered_copy["supported_rules"]["rules"][0]["id"] = serde_json::json!("different-rule");
        std::fs::write(&valid_sidecar, serde_json::to_vec(&tampered_copy).unwrap()).unwrap();
        assert!(read_runtime_evidence(&executable, &digest(artifact)).is_err());
    }

    #[test]
    fn runtime_evidence_is_required_for_a_checker_report() {
        let directory = tempfile::tempdir().unwrap();
        let executable = directory.path().join("checker");
        std::fs::write(&executable, b"artifact without sidecar").unwrap();
        assert!(read_runtime_evidence(&executable, &digest(b"artifact without sidecar")).is_err());
        std::fs::write(
            runtime_evidence_path(&executable),
            vec![b'x'; MAX_RUNTIME_EVIDENCE_BYTES + 1],
        )
        .unwrap();
        assert!(read_runtime_evidence(&executable, &digest(b"artifact without sidecar")).is_err());
    }
}

#[cfg(unix)]
fn kill_process_group(child_id: u32) {
    // SAFETY: CommandExt assigned a fresh process group whose id is the child
    // pid. Kill only on timeout or leaked descendant pipe descriptors.
    unsafe {
        libc::kill(-(child_id as i32), libc::SIGKILL);
    }
}

#[cfg(unix)]
fn set_limit(resource: libc::__rlimit_resource_t, value: u64) -> std::io::Result<()> {
    let limit = libc::rlimit {
        rlim_cur: value as libc::rlim_t,
        rlim_max: value as libc::rlim_t,
    };
    // SAFETY: points to a properly initialized rlimit value for this syscall.
    if unsafe { libc::setrlimit(resource, &limit) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// Independent strict-kernel verdict plus optional formal-track shadow evidence.
/// A shadow result cannot turn an unsupported/invalid strict proof into a theorem.
pub fn verify_with_shadow(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    config: &VerusConfig,
) -> (KernelVerdict, ShadowReport) {
    let kernel = verify_strict_with_source(problem, proof, source, limits);
    let shadow = check_tptp_dag(problem, proof, source, limits, config);
    (kernel, shadow)
}

/// Independent strict-kernel verdict plus formal-track shadow evidence with stage profiling.
pub fn verify_with_shadow_profiled(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    config: &VerusConfig,
) -> (KernelVerdict, ShadowReport, ShadowProfile) {
    let t_strict_start = Instant::now();
    let kernel = verify_strict_with_source(problem, proof, source, limits);
    let t_strict_ms = t_strict_start.elapsed().as_millis() as u64;
    let (mut shadow, mut profile) = check_tptp_dag_profiled(problem, proof, source, limits, config);
    profile.t_strict_ms = t_strict_ms;
    shadow.profile = Some(profile.clone());
    (kernel, shadow, profile)
}

/// Explicit dual-check gate. Certification requires both independent strict
/// replay and a positive Verus IR-DAG result. This is an opt-in trusted-adapter
/// gate, not a proof that TPTP decoding/lowering is verified. Any disagreement,
/// unsupported shape, timeout or protocol failure suppresses certification.
pub fn verify_with_verus_gate(
    problem: &mrs_tptp::TPTPProblem<'_>,
    proof: &mrs_tptp::TPTPProblem<'_>,
    source: Option<&str>,
    limits: VerificationLimits,
    config: &VerusConfig,
) -> (KernelVerdict, ShadowReport) {
    let (kernel, shadow) = verify_with_shadow(problem, proof, source, limits, config);
    let verdict = match (&kernel, &shadow.verdict) {
        (KernelVerdict::Certified, ShadowVerdict::CertifiedDagIr) => KernelVerdict::Certified,
        (KernelVerdict::Rejected(_), _) | (KernelVerdict::Inconclusive(_), _) => kernel,
        _ => KernelVerdict::Inconclusive(format!("Verus dual-check gate: {:?}", shadow.verdict)),
    };
    (verdict, shadow)
}

#[cfg(all(test, unix))]
mod process_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);

    fn write_test_evidence(executable: &Path, artifact: &[u8]) {
        let manifest = serde_json::json!({
            "schema_version": 1,
            "rules": [],
            "limits": {},
        });
        let manifest_json = serde_json::to_string(&manifest).unwrap();
        let evidence = serde_json::json!({
            "protocol_version": 1,
            "artifact_sha256": digest(artifact),
            "supported_rules": manifest,
            "supported_rules_json": manifest_json,
            "supported_rules_sha256": digest(manifest_json.as_bytes()),
        });
        std::fs::write(
            runtime_evidence_path(executable),
            serde_json::to_vec(&evidence).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn missing_evidence_sidecar_cannot_accept_a_positive_peer() {
        let shell = Command::new("sh")
            .args(["-c", "command -v sh"])
            .output()
            .unwrap();
        assert!(shell.status.success());
        let shell = String::from_utf8(shell.stdout).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let binary = directory.path().join("peer");
        let script = format!(
            "#!{}\nwhile IFS= read -r line; do :; done\nprintf 'MRS_VERUS 1 CertifiedIR\\n'\n",
            shell.trim()
        );
        std::fs::write(&binary, &script).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        let config = VerusConfig::new(binary, digest(script.as_bytes()), Duration::from_secs(2));

        let report = run(&config, b"1 2 1000".to_vec(), 3, true);
        assert!(
            matches!(report.verdict, ShadowVerdict::Unknown(_)),
            "{report:?}"
        );
        assert!(report.artifact_sha256.is_some(), "{report:?}");
        assert!(report.support_manifest.is_none(), "{report:?}");
    }

    #[test]
    fn failed_malformed_and_hanging_peers_cannot_certify() {
        let shell = Command::new("sh")
            .args(["-c", "command -v sh"])
            .output()
            .unwrap();
        assert!(shell.status.success());
        let shell = String::from_utf8(shell.stdout).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "mrs-verus-peer-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let binary = dir.join("peer");
        for body in [
            "printf 'MRS_VERUS 2 CertifiedIR\\n'",
            "printf 'MRS_VERUS 1 CertifiedIR\\nextra'",
            "printf 'MRS_VERUS 1 CertifiedIR\\n'; exit 1",
            "printf 'MRS_VERUS 1 Accepted\\n'",
            "sleep 10",
            "sleep 10 & exit 0",
            "sleep 10 >&1 & printf 'MRS_VERUS 2 CertifiedIR\\n'; exit 0",
            "while :; do printf 'xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx'; done",
            "pwd; printf '%s\\n' \"${LEAK_ME:-missing}\"",
        ] {
            let script = format!("#!{}\n{body}\n", shell.trim());
            std::fs::write(&binary, &script).unwrap();
            std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
            write_test_evidence(&binary, script.as_bytes());
            let config = VerusConfig::new(
                binary.clone(),
                digest(script.as_bytes()),
                Duration::from_millis(100),
            );
            let start = Instant::now();
            let report = run(&config, b"1 2 1000".to_vec(), 3, true);
            assert!(
                matches!(report.verdict, ShadowVerdict::Unknown(_)),
                "body={body:?} {report:?}"
            );
            assert!(report.support_manifest.is_some(), "{report:?}");
            assert!(start.elapsed() < Duration::from_secs(2));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn child_environment_directory_and_rlimits_are_sanitized() {
        let shell = Command::new("sh")
            .args(["-c", "command -v sh"])
            .output()
            .unwrap();
        assert!(shell.status.success());
        let shell = String::from_utf8(shell.stdout).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "mrs-verus-limits-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let binary = dir.join("peer");
        let script = format!(
            "#!{}\nprintf '%s\\n' \"${{LEAK_ME:-missing}}\"\npwd\nulimit -v\nulimit -t\nulimit -f\nulimit -c\nprintf 'MRS_VERUS 1 CertifiedIR\\n'\n",
            shell.trim()
        );
        std::fs::write(&binary, &script).unwrap();
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
        write_test_evidence(&binary, script.as_bytes());
        let config = VerusConfig::new(
            binary.clone(),
            digest(script.as_bytes()),
            Duration::from_secs(2),
        );
        let old_leak = std::env::var_os("LEAK_ME");
        unsafe {
            std::env::set_var("LEAK_ME", "must-not-be-inherited");
        }
        let report = run(&config, b"1 2 1000".to_vec(), 3, true);
        match old_leak {
            Some(value) => unsafe {
                std::env::set_var("LEAK_ME", value);
            },
            None => unsafe {
                std::env::remove_var("LEAK_ME");
            },
        }
        assert!(
            matches!(report.verdict, ShadowVerdict::Unknown(_)),
            "{report:?}"
        );
        assert!(report.support_manifest.is_some(), "{report:?}");
        // The runner's stdout parser does not expose peer output. Execute the
        // bounded policy check directly in a clean environment as a harness
        // sanity check, then exercise an output that fails the exact protocol.
        let mut command = Command::new(&binary);
        configure_child(&mut command);
        let direct = command.output().unwrap();
        assert!(direct.status.success());
        let output = String::from_utf8_lossy(&direct.stdout);
        let lines: Vec<_> = output.lines().collect();
        assert_eq!(lines[0], "missing");
        assert_eq!(lines[1], "/");
        assert_eq!(lines[2], (CHILD_MEMORY_BYTES / 1024).to_string());
        assert_eq!(lines[3], CHILD_CPU_SECONDS.to_string());
        // Linux shells round file-size limits to filesystem blocks; the
        // requested byte cap is 1 MiB (normally printed as 2048 512-byte
        // blocks), and core dumps remain disabled.
        assert_eq!(lines[4], "2048");
        assert_eq!(lines[5], "0");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn executable_snapshot_is_immutable_when_caller_path_changes() {
        let dir = std::env::temp_dir().join(format!("mrs-verus-snapshot-{}", std::process::id()));
        let _ = std::fs::create_dir(&dir);
        let original = dir.join("checker");
        std::fs::write(&original, b"first artifact").unwrap();
        let (snapshot, hash) = snapshot_artifact(&original).unwrap();
        std::fs::write(&original, b"replaced artifact").unwrap();
        assert_eq!(hash, digest(b"first artifact"));
        assert_eq!(std::fs::read(&snapshot.0).unwrap(), b"first artifact");
        drop(snapshot);
        assert!(!dir.join("unused").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod avatar_saturation_diagnostic_tests {
    use super::*;

    fn prop_literal(symbols: &mut SymbolTable, name: &str, positive: bool) -> Literal {
        let id = symbols.intern(name);
        Literal {
            positive,
            atom: Atom::prop(id),
        }
    }

    fn clause_node(clause: Vec<Literal>) -> WireNode {
        WireNode {
            clause,
            parents: Vec::new(),
            kind: Kind::Reflexivity,
        }
    }

    fn predicate_literal(
        symbols: &mut SymbolTable,
        predicate: &str,
        arguments: Vec<Term>,
        positive: bool,
    ) -> Literal {
        Literal {
            positive,
            atom: Atom::Pred(symbols.intern(predicate), arguments),
        }
    }

    fn constant(symbols: &mut SymbolTable, name: &str) -> Term {
        Term::App(symbols.intern(name), Vec::new())
    }

    fn observation(run: &AvatarSaturationRun) -> &AvatarSaturationObservation {
        run.observation.as_ref().expect("diagnostic observation")
    }

    #[test]
    fn saturation_diagnostic_distinguishes_queue_fuel_refutation_and_ceiling() {
        let mut symbols = SymbolTable::new();
        let p = prop_literal(&mut symbols, "p", true);
        let not_p = prop_literal(&mut symbols, "p", false);
        let q = prop_literal(&mut symbols, "q", true);
        let no_chain_nodes = vec![clause_node(vec![p.clone()]), clause_node(vec![q.clone()])];

        let limit = |fuel| VerificationLimits {
            max_comparison_steps: fuel,
            ..VerificationLimits::default()
        };
        let queue = find_avatar_resolution_saturation_diagnosed(
            "queue",
            &[0, 1],
            &no_chain_nodes,
            limit(10),
        );
        assert!(queue.steps.is_none());
        assert_eq!(observation(&queue).parent_count, 2);
        assert_eq!(observation(&queue).clause_count, Some(2));
        assert_eq!(observation(&queue).generated_step_count, Some(0));
        assert_eq!(observation(&queue).fuel_remaining, Some(10));
        assert_eq!(
            observation(&queue).outcome,
            AvatarSaturationOutcome::QueueExhausted
        );
        assert_eq!(observation(&queue).resolvent_fuel_depleted, Some(false));
        assert_eq!(
            find_avatar_resolution_saturation(&[0, 1], &no_chain_nodes, limit(10)).is_some(),
            queue.steps.is_some()
        );

        // The inner resolvent search returns a partial result when its shared
        // fuel reaches zero. Since this clause pair derives no resolvent, the
        // outer queue can still exhaust normally rather than hit its own
        // consume-search-fuel failure.
        let depleted_nodes = vec![
            clause_node(vec![prop_literal(&mut symbols, "r", true)]),
            clause_node(vec![prop_literal(&mut symbols, "s", false)]),
        ];
        let depleted = find_avatar_resolution_saturation_diagnosed(
            "resolvent-fuel",
            &[0, 1],
            &depleted_nodes,
            limit(1),
        );
        assert_eq!(
            observation(&depleted).outcome,
            AvatarSaturationOutcome::QueueExhausted
        );
        assert_eq!(observation(&depleted).fuel_remaining, Some(0));
        assert_eq!(observation(&depleted).resolvent_fuel_depleted, Some(true));
        assert_eq!(
            find_avatar_resolution_saturation(&[0, 1], &depleted_nodes, limit(1)).is_some(),
            depleted.steps.is_some()
        );

        let refuting_nodes = vec![
            clause_node(vec![p.clone()]),
            clause_node(vec![not_p.clone()]),
        ];
        let exhausted =
            find_avatar_resolution_saturation_diagnosed("fuel", &[0, 1], &refuting_nodes, limit(1));
        assert!(exhausted.steps.is_none());
        assert_eq!(observation(&exhausted).fuel_remaining, Some(0));
        assert_eq!(observation(&exhausted).generated_step_count, Some(0));
        assert_eq!(
            observation(&exhausted).outcome,
            AvatarSaturationOutcome::FuelExhausted
        );
        assert_eq!(observation(&exhausted).resolvent_fuel_depleted, Some(true));
        assert_eq!(
            find_avatar_resolution_saturation(&[0, 1], &refuting_nodes, limit(1)).is_some(),
            exhausted.steps.is_some()
        );

        let refuted = find_avatar_resolution_saturation_diagnosed(
            "refuted",
            &[0, 1],
            &refuting_nodes,
            limit(3),
        );
        assert_eq!(refuted.steps.as_ref().expect("empty clause chain").len(), 1);
        assert_eq!(observation(&refuted).generated_step_count, Some(1));
        assert_eq!(observation(&refuted).fuel_remaining, Some(0));
        assert_eq!(
            observation(&refuted).outcome,
            AvatarSaturationOutcome::Refuted { chain_steps: 1 }
        );
        assert_eq!(
            find_avatar_resolution_saturation(&[0, 1], &refuting_nodes, limit(3))
                .expect("production path returns a chain")
                .len(),
            refuted.steps.as_ref().expect("diagnostic chain").len()
        );

        // 4,095 parents leave room for one derived clause before the fixed
        // 4,096-state frontier ceiling is reached.
        let mut ceiling_nodes = vec![
            clause_node(vec![p.clone(), q.clone()]),
            clause_node(vec![not_p, q]),
        ];
        for index in 0..4093 {
            let a = prop_literal(&mut symbols, &format!("a{index}"), true);
            let b = prop_literal(&mut symbols, &format!("b{index}"), true);
            let c = prop_literal(&mut symbols, &format!("c{index}"), true);
            ceiling_nodes.push(clause_node(vec![a, b, c]));
        }
        let ceiling = find_avatar_resolution_saturation_diagnosed(
            "ceiling",
            &(0..ceiling_nodes.len()).collect::<Vec<_>>(),
            &ceiling_nodes,
            limit(100_000),
        );
        assert!(ceiling.steps.is_none());
        assert_eq!(observation(&ceiling).clause_count, Some(4096));
        assert_eq!(
            observation(&ceiling).outcome,
            AvatarSaturationOutcome::StateCeiling
        );
        assert_eq!(
            find_avatar_resolution_saturation(
                &(0..ceiling_nodes.len()).collect::<Vec<_>>(),
                &ceiling_nodes,
                limit(100_000),
            )
            .is_some(),
            ceiling.steps.is_some()
        );
    }

    #[test]
    fn diagnostic_bridge_request_records_successful_avatar_rollup() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(source,axiom,~p(X)|q(f(Y))). cnf(np,axiom,p(a)). \
             cnf(nq,axiom,~q(f(b))).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "cnf(source,axiom,~p(X)|q(f(Y)),file('input',source)).
             cnf(np,axiom,p(a),file('input',np)).
             cnf(nq,axiom,~q(f(b)),file('input',nq)).
             cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
             cnf(cp,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
             cnf(cq,plain,q(f(Y))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
             cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
             cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
             cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
             cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
             cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq])],[split,bp,bq])).",
        )
        .unwrap();
        let diagnostics = diagnostic_dag_request_profile(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        );
        assert!(
            diagnostics.result.is_ok(),
            "{:?}",
            diagnostics.result.as_ref().err()
        );
        let diagnostic_profile = diagnostics.result.as_ref().expect("diagnostic profile");
        let (production_bytes, production_nodes) = dag_request(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        )
        .expect("production V1 request");
        assert_eq!(production_bytes, diagnostic_profile.bytes);
        assert_eq!(production_nodes, diagnostic_profile.node_count);
        assert_eq!(diagnostics.avatar_saturations.len(), 1);
        let observation = &diagnostics.avatar_saturations[0];
        assert_eq!(observation.node, "bot");
        assert!(matches!(
            observation.outcome,
            AvatarSaturationOutcome::Refuted { chain_steps } if chain_steps > 0
        ));
    }

    #[test]
    fn input_trace_separates_uncited_cnf_from_uncited_fof_and_preserves_wire_request() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(used,axiom,p(a)). cnf(unused_cnf,axiom,r(a)). \
             fof(unused_fof,axiom,(s(a)&t(a))). \
             cnf(goal,negated_conjecture,~p(a)).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "cnf(used,axiom,p(a),file('input',used)). \
             cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[used,goal])).",
        )
        .unwrap();
        let limits = VerificationLimits::default();
        let trace = diagnostic_dag_request_profile_with_input_trace(
            &problem,
            &proof,
            Some("input"),
            limits,
        );
        let trace_profile = trace.result.as_ref().expect("trace request profile");
        let (ordinary_bytes, ordinary_nodes) =
            dag_request(&problem, &proof, Some("input"), limits).expect("ordinary request");
        assert_eq!(trace_profile.bytes, ordinary_bytes);
        assert_eq!(trace_profile.node_count, ordinary_nodes);

        assert_eq!(trace.problem_inputs.len(), 4);
        let used = &trace.problem_inputs[0];
        assert!(used.selected_for_lowering);
        assert!(
            used.triggers
                .contains(&InputInclusionTrigger::UnconditionalCnf)
        );
        assert!(
            used.triggers
                .contains(&InputInclusionTrigger::DirectNameCitation)
        );
        assert_eq!(used.provisional_input_positions, vec![0]);
        assert_eq!(used.final_input_positions, vec![0]);

        let unused_cnf = &trace.problem_inputs[1];
        assert!(unused_cnf.selected_for_lowering);
        assert_eq!(unused_cnf.clausified_clause_count, Some(1));
        assert_eq!(unused_cnf.wire_supported_clause_count, Some(1));
        assert_eq!(unused_cnf.provisional_input_positions, vec![1]);
        assert!(unused_cnf.final_input_positions.is_empty());

        let unused_fof = &trace.problem_inputs[2];
        assert!(!unused_fof.selected_for_lowering);
        assert_eq!(
            unused_fof.skip_reason,
            Some(InputSelectionSkipReason::NotSelected)
        );
        assert_eq!(unused_fof.clausified_clause_count, None);

        let goal = &trace.problem_inputs[3];
        assert!(goal.selected_for_lowering);
        assert_eq!(goal.provisional_input_positions, vec![2]);
        assert_eq!(goal.final_input_positions, vec![1]);

        assert_eq!(trace.leaf_alignments.len(), 2);
        let used_leaf = &trace.leaf_alignments[0];
        assert_eq!(used_leaf.proof_node_name, "used");
        assert_eq!(used_leaf.strict_matched_problem_formula_index, Some(0));
        assert_eq!(used_leaf.bridge_selected_problem_formula_index, Some(0));
        assert!(!used_leaf.alternative_encodable_match_used);
        assert_eq!(used_leaf.final_input_positions, vec![0]);
    }

    #[test]
    fn input_trace_distinguishes_selected_zero_clause_from_arity_filter() {
        let tautology_problem = mrs_tptp::parse_tptp(
            "fof(taut,axiom,(p(a)|~p(a))). cnf(ax,axiom,q(a)). \
             cnf(goal,negated_conjecture,~q(a)).",
        )
        .unwrap();
        let tautology_proof = mrs_tptp::parse_tptp(
            "fof(taut,axiom,(p(a)|~p(a)),file('input',taut)). \
             cnf(ax,axiom,q(a),file('input',ax)). \
             cnf(goal,negated_conjecture,~q(a),file('input',goal)). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[ax,goal])).",
        )
        .unwrap();
        let tautology = diagnostic_dag_request_profile_with_input_trace(
            &tautology_problem,
            &tautology_proof,
            Some("input"),
            VerificationLimits::default(),
        );
        assert!(tautology.result.is_err());
        assert_eq!(tautology.problem_inputs.len(), 3);
        assert!(tautology.problem_inputs[0].selected_for_lowering);
        assert_eq!(tautology.problem_inputs[0].clausified_clause_count, Some(0));
        assert_eq!(
            tautology.problem_inputs[0].skip_reason,
            Some(InputSelectionSkipReason::ZeroClausifiedClauses)
        );

        let arity_problem = mrs_tptp::parse_tptp(
            "fof(big,axiom,vtcheck(a,b,c)). \
             cnf(goal,negated_conjecture,~vtcheck(a,b,c)).",
        )
        .unwrap();
        let arity_proof = mrs_tptp::parse_tptp(
            "fof(big,axiom,vtcheck(a,b,c),file('input',big)). \
             cnf(goal,negated_conjecture,~vtcheck(a,b,c),file('input',goal)). \
             fof(nn,plain,vtcheck(a,b,c),inference(fof_nnf_transformation,[status(thm)],[big])). \
             fof(sk,plain,vtcheck(a,b,c),inference(skolemisation,[status(esa)],[nn])). \
             cnf(cp,plain,vtcheck(a,b,c),inference(cnf_transformation,[status(thm)],[sk])). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[cp,goal])).",
        )
        .unwrap();
        let arity = diagnostic_dag_request_profile_with_input_trace(
            &arity_problem,
            &arity_proof,
            Some("input"),
            VerificationLimits::default(),
        );
        assert!(arity.result.is_err());
        assert_eq!(arity.problem_inputs.len(), 2);
        assert_eq!(arity.problem_inputs[0].clausified_clause_count, Some(1));
        assert_eq!(arity.problem_inputs[0].wire_supported_clause_count, Some(0));
        assert!(matches!(
            arity.problem_inputs[0].skip_reason,
            Some(InputSelectionSkipReason::AllClausesFiltered {
                clausified_clause_count: 1,
                max_predicate_arity: 3,
                ..
            })
        ));
    }

    #[test]
    fn input_trace_reports_strict_match_and_alternative_encodable_alignment() {
        let problem = mrs_tptp::parse_tptp(
            "fof(ax,axiom,(p(a)|~p(a))). \
             cnf(ax,axiom,(p(a)|~p(a))). \
             cnf(neg,axiom,~p(a)). cnf(pos,axiom,p(a)).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "fof(leaf,axiom,(p(a)|~p(a)),file('input',ax)). \
             cnf(neg,axiom,~p(a),file('input',neg)). \
             cnf(pos,axiom,p(a),file('input',pos)). \
             cnf(step,plain,~p(a),inference(resolution,[status(thm)],[leaf,neg])). \
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,pos])).",
        )
        .unwrap();
        let trace = diagnostic_dag_request_profile_with_input_trace(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        );
        assert!(trace.result.is_ok(), "{:?}", trace.result.as_ref().err());
        assert_eq!(
            trace.problem_inputs[0].skip_reason,
            Some(InputSelectionSkipReason::ZeroClausifiedClauses)
        );
        let leaf = trace
            .leaf_alignments
            .iter()
            .find(|alignment| alignment.proof_node_name == "leaf")
            .expect("leaf alignment trace");
        assert_eq!(leaf.strict_matched_problem_formula_index, Some(0));
        assert_eq!(leaf.bridge_selected_problem_formula_index, Some(1));
        assert!(leaf.alternative_encodable_match_used);
        assert_eq!(leaf.provisional_input_positions, vec![0]);
        assert_eq!(leaf.final_input_positions, vec![0]);
    }

    #[test]
    fn explicit_avatar_witness_materializes_exact_and_first_order_steps() {
        let mut symbols = SymbolTable::new();
        let a = constant(&mut symbols, "a");
        let b = constant(&mut symbols, "b");
        let p_a = predicate_literal(&mut symbols, "p", vec![a.clone()], true);
        let not_p_a = predicate_literal(&mut symbols, "p", vec![a.clone()], false);
        let q_a = predicate_literal(&mut symbols, "q", vec![a.clone()], true);
        let not_q_a = predicate_literal(&mut symbols, "q", vec![a.clone()], false);

        let mut nodes = vec![
            clause_node(vec![p_a.clone(), q_a.clone()]),
            clause_node(vec![not_p_a]),
            clause_node(vec![not_q_a]),
        ];
        let mut clause_sets = HashMap::new();
        clause_sets.insert("first".to_string(), vec![0]);
        clause_sets.insert("second".to_string(), vec![1]);
        clause_sets.insert("third".to_string(), vec![2]);
        let witness = [
            AvatarResolutionStep {
                left: AvatarChainParent::Node("first"),
                right: AvatarChainParent::Node("second"),
                left_pivot: 0,
                right_pivot: 0,
            },
            AvatarResolutionStep {
                left: AvatarChainParent::Step(0),
                right: AvatarChainParent::Node("third"),
                left_pivot: 0,
                right_pivot: 0,
            },
        ];
        let chain = replay_avatar_resolution_witness(
            "bot",
            &witness,
            &[0, 1, 2],
            &nodes,
            &clause_sets,
            VerificationLimits::default(),
        )
        .expect("exact two-step witness");
        assert_eq!(chain.len(), 2);
        assert!(matches!(&chain[0].kind, Kind::Resolution(0, 0)));
        assert_eq!(chain[0].conclusion, vec![q_a.clone()]);
        assert!(matches!(&chain[1].kind, Kind::Resolution(0, 0)));
        assert!(chain[1].conclusion.is_empty());

        let (final_kind, final_clause, final_parents) =
            materialize_avatar_resolution_chain(&mut nodes, &chain)
                .expect("materialized exact witness");
        assert_eq!(
            nodes.len(),
            4,
            "the first witness step is an intermediate wire node"
        );
        assert_eq!(nodes[3].clause, vec![q_a]);
        assert_eq!(nodes[3].parents, vec![0, 1]);
        assert!(matches!(&nodes[3].kind, Kind::Resolution(0, 0)));
        assert!(matches!(final_kind, Kind::Resolution(0, 0)));
        assert!(final_clause.is_empty());
        assert_eq!(final_parents, vec![3, 2]);

        // First-order replay standardizes the parents apart and constructs the
        // certificate unifier itself. Reversing witness parent order must still
        // serialize the positive parent on the formal checker's left side.
        let not_p_x = predicate_literal(&mut symbols, "p", vec![Term::Var(0)], false);
        let r_x = predicate_literal(&mut symbols, "r", vec![Term::Var(0)], true);
        let p_a = predicate_literal(&mut symbols, "p", vec![a.clone()], true);
        let r_a = predicate_literal(&mut symbols, "r", vec![a.clone()], true);
        let not_r_a = predicate_literal(&mut symbols, "r", vec![a.clone()], false);
        let mut fo_nodes = vec![
            clause_node(vec![not_p_x.clone(), r_x.clone()]),
            clause_node(vec![p_a.clone()]),
            clause_node(vec![not_r_a.clone()]),
        ];
        let mut fo_clause_sets = HashMap::new();
        fo_clause_sets.insert("negative".to_string(), vec![0]);
        fo_clause_sets.insert("positive".to_string(), vec![1]);
        fo_clause_sets.insert("not_r".to_string(), vec![2]);
        let fo_witness = [
            AvatarResolutionStep {
                left: AvatarChainParent::Node("negative"),
                right: AvatarChainParent::Node("positive"),
                left_pivot: 0,
                right_pivot: 0,
            },
            AvatarResolutionStep {
                left: AvatarChainParent::Step(0),
                right: AvatarChainParent::Node("not_r"),
                left_pivot: 0,
                right_pivot: 0,
            },
        ];
        let fo_chain = replay_avatar_resolution_witness(
            "fo_bot",
            &fo_witness,
            &[0, 1, 2],
            &fo_nodes,
            &fo_clause_sets,
            VerificationLimits::default(),
        )
        .expect("first-order witness");
        assert_eq!(fo_chain.len(), 2);
        assert_eq!(fo_chain[0].left, ChainParent::Original(1));
        assert_eq!(fo_chain[0].right, ChainParent::Original(0));
        let Kind::FirstOrderResolution(certificate) = &fo_chain[0].kind else {
            panic!("non-identical pivots must produce a first-order certificate");
        };
        assert_eq!(certificate.left, vec![p_a]);
        assert_eq!(certificate.right, vec![not_p_x, r_x]);
        assert_eq!((certificate.lp, certificate.rp), (0, 0));
        assert_eq!(certificate.unifier.len(), 1);
        assert_eq!(certificate.conclusion, vec![r_a.clone()]);
        assert!(matches!(&fo_chain[1].kind, Kind::Resolution(0, 0)));
        assert!(fo_chain[1].conclusion.is_empty());
        let (fo_final_kind, fo_final_clause, fo_final_parents) =
            materialize_avatar_resolution_chain(&mut fo_nodes, &fo_chain)
                .expect("materialized first-order witness");
        assert!(matches!(&fo_nodes[3].kind, Kind::FirstOrderResolution(_)));
        assert_eq!(fo_nodes[3].clause, vec![r_a]);
        assert_eq!(fo_nodes[3].parents, vec![1, 0]);
        assert!(matches!(fo_final_kind, Kind::Resolution(0, 0)));
        assert!(fo_final_clause.is_empty());
        assert_eq!(fo_final_parents, vec![3, 2]);

        // A forged intermediate such as q(b) must not replace the actual
        // unifier-applied result q(a): the next selected pivots remain
        // non-unifiable and the witness is rejected.
        let p_x = predicate_literal(&mut symbols, "p", vec![Term::Var(1)], true);
        let q_x = predicate_literal(&mut symbols, "q", vec![Term::Var(1)], true);
        let not_p_a = predicate_literal(&mut symbols, "p", vec![a.clone()], false);
        let not_q_b = predicate_literal(&mut symbols, "q", vec![b], false);
        let mismatch_nodes = vec![
            clause_node(vec![p_x, q_x]),
            clause_node(vec![not_p_a]),
            clause_node(vec![not_q_b]),
        ];
        let mut mismatch_clause_sets = HashMap::new();
        mismatch_clause_sets.insert("pq".to_string(), vec![0]);
        mismatch_clause_sets.insert("not_p".to_string(), vec![1]);
        mismatch_clause_sets.insert("not_q".to_string(), vec![2]);
        let mismatch_error = replay_avatar_resolution_witness(
            "mismatch_bot",
            &[
                AvatarResolutionStep {
                    left: AvatarChainParent::Node("pq"),
                    right: AvatarChainParent::Node("not_p"),
                    left_pivot: 0,
                    right_pivot: 0,
                },
                AvatarResolutionStep {
                    left: AvatarChainParent::Step(0),
                    right: AvatarChainParent::Node("not_q"),
                    left_pivot: 0,
                    right_pivot: 0,
                },
            ],
            &[0, 1, 2],
            &mismatch_nodes,
            &mismatch_clause_sets,
            VerificationLimits::default(),
        )
        .expect_err("the witness cannot forge a mismatched intermediate unifier");
        assert!(
            mismatch_error.contains(
                "witness step 1 FO resolution failed: witness resolution pivots do not unify"
            ),
            "{mismatch_error}"
        );

        // Exact equality resolution permits the symmetric equality orientation
        // checked by the V1 ExactResolution rule.
        let x = constant(&mut symbols, "x");
        let y = constant(&mut symbols, "y");
        let eq_xy = Literal {
            positive: true,
            atom: Atom::Eq(x.clone(), y.clone()),
        };
        let not_eq_yx = Literal {
            positive: false,
            atom: Atom::Eq(y, x),
        };
        let equality_nodes = vec![clause_node(vec![eq_xy]), clause_node(vec![not_eq_yx])];
        let mut equality_clause_sets = HashMap::new();
        equality_clause_sets.insert("eq_left".to_string(), vec![0]);
        equality_clause_sets.insert("eq_right".to_string(), vec![1]);
        let equality_chain = replay_avatar_resolution_witness(
            "eq_bot",
            &[AvatarResolutionStep {
                left: AvatarChainParent::Node("eq_left"),
                right: AvatarChainParent::Node("eq_right"),
                left_pivot: 0,
                right_pivot: 0,
            }],
            &[0, 1],
            &equality_nodes,
            &equality_clause_sets,
            VerificationLimits::default(),
        )
        .expect("symmetric equality witness");
        assert!(matches!(&equality_chain[0].kind, Kind::Resolution(0, 0)));
        assert!(equality_chain[0].conclusion.is_empty());
    }

    #[test]
    fn explicit_avatar_witness_rejects_ambiguous_clause_set_parent() {
        let mut symbols = SymbolTable::new();
        let p = prop_literal(&mut symbols, "p", true);
        let not_p = prop_literal(&mut symbols, "p", false);
        let nodes = vec![clause_node(vec![p]), clause_node(vec![not_p])];
        let mut clause_sets = HashMap::new();
        clause_sets.insert("ambiguous".to_string(), vec![0, 1]);
        let error = replay_avatar_resolution_witness(
            "bot",
            &[AvatarResolutionStep {
                left: AvatarChainParent::Node("ambiguous"),
                right: AvatarChainParent::Node("ambiguous"),
                left_pivot: 0,
                right_pivot: 0,
            }],
            &[0, 1],
            &nodes,
            &clause_sets,
            VerificationLimits::default(),
        )
        .expect_err("ambiguous proof-node aliases must fail closed");
        assert!(
            error.contains("2 lowered clauses, which is ambiguous"),
            "{error}"
        );
    }

    #[test]
    fn avatar_resolution_witness_replays_and_verifies_positive_and_negative_mutations() {
        let problem_text = "cnf(source,axiom,~p(X)|q(f(Y))). cnf(np,axiom,p(a)). cnf(nq,axiom,~q(f(b))). cnf(outside,axiom,r(c)).";
        let base_proof_prefix = "cnf(source,axiom,~p(X)|q(f(Y)),file('input',source)).
cnf(np,axiom,p(a),file('input',np)).
cnf(nq,axiom,~q(f(b)),file('input',nq)).
cnf(outside,axiom,r(c),file('input',outside)).
cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
cnf(cp,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
cnf(cq,plain,q(f(Y))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
";

        let parse_and_diagnostics = |witness_annotation: &str| {
            let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
            let proof_text = format!(
                "{base_proof_prefix}cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq]),{witness_annotation}],[split,bp,bq]))."
            );
            let proof = mrs_tptp::parse_tptp(&proof_text).unwrap();
            diagnostic_dag_request_profile(
                &problem,
                &proof,
                Some("input"),
                VerificationLimits::default(),
            )
        };
        let parse_and_request = |witness_annotation: &str| {
            let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
            let proof_text = format!(
                "{base_proof_prefix}cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq]),{witness_annotation}],[split,bp,bq]))."
            );
            let proof = mrs_tptp::parse_tptp(&proof_text).unwrap();
            dag_request(
                &problem,
                &proof,
                Some("input"),
                VerificationLimits::default(),
            )
        };

        // 1. Positive: Single-step witness resolving bp and nq directly
        let single = parse_and_diagnostics("avatar_resolution_chain([step(bp, nq, 0, 0)])");
        assert!(single.result.is_ok(), "{:?}", single.result.as_ref().err());
        assert!(matches!(
            single.avatar_saturations[0].outcome,
            AvatarSaturationOutcome::WitnessRefuted { chain_steps: 1 }
        ));
        assert_eq!(single.avatar_saturations[0].clause_count, None);
        assert_eq!(single.avatar_saturations[0].generated_step_count, None);
        assert_eq!(single.avatar_saturations[0].active_count, None);
        assert_eq!(single.avatar_saturations[0].fuel_remaining, None);
        assert_eq!(single.avatar_saturations[0].resolvent_fuel_depleted, None);

        // 2. Positive: Multi-step witness resolving np with split, then step(0) with nq
        let multi_annotation =
            "avatar_resolution_chain([step(np, split, 0, 0), step(step(0), nq, 0, 0)])";
        let multi = parse_and_diagnostics(multi_annotation);
        assert!(multi.result.is_ok(), "{:?}", multi.result.as_ref().err());
        assert!(matches!(
            multi.avatar_saturations[0].outcome,
            AvatarSaturationOutcome::WitnessRefuted { chain_steps: 2 }
        ));
        let profile = multi.result.as_ref().expect("witness bridge profile");
        let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
        let proof_text = format!(
            "{base_proof_prefix}cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq]),{multi_annotation}],[split,bp,bq]))."
        );
        let proof = mrs_tptp::parse_tptp(&proof_text).unwrap();
        let production = dag_request(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        )
        .expect("production path replays the explicit witness");
        assert_eq!(production, (profile.bytes.clone(), profile.node_count));

        // 3. Negative Mutation 1: Tampered left pivot index (out of range)
        let res = parse_and_request("avatar_resolution_chain([step(bp, nq, 5, 0)])");
        let err = res.unwrap_err();
        assert!(err.contains("left pivot index 5 is out of range"), "{err}");

        // 4. Negative Mutation 2: Tampered right pivot index (out of range)
        let res = parse_and_request("avatar_resolution_chain([step(bp, nq, 0, 9)])");
        let err = res.unwrap_err();
        assert!(err.contains("right pivot index 9 is out of range"), "{err}");

        // 5. Negative Mutation 3: Identical polarity pivots (p(a) and q(f(Y)) are both positive)
        let res = parse_and_request("avatar_resolution_chain([step(np, bp, 0, 0)])");
        let err = res.unwrap_err();
        assert!(err.contains("pivots have identical polarity"), "{err}");

        // 6. Negative Mutation 4: Forward step reference (step(0) cites step(1))
        let res = parse_and_request(
            "avatar_resolution_chain([step(step(1), nq, 0, 0), step(np, split, 0, 0)])",
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("references invalid or forward step 1"),
            "{err}"
        );

        // A step cannot cite itself or create a cycle through a later step.
        let res = parse_and_request(
            "avatar_resolution_chain([step(np, split, 0, 0), step(step(1), nq, 0, 0)])",
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("references invalid or forward step 1"),
            "{err}"
        );

        // 7. Negative Mutation 5: Truncated chain (does not conclude in empty clause)
        let res = parse_and_request("avatar_resolution_chain([step(np, split, 0, 0)])");
        let err = res.unwrap_err();
        assert!(
            err.contains("does not conclude in the empty clause"),
            "{err}"
        );

        // 8. Negative Mutation 6: Non-unifying pivots (p(a) vs ~q(f(b)))
        let res = parse_and_request("avatar_resolution_chain([step(np, nq, 0, 0)])");
        let err = res.unwrap_err();
        assert!(
            err.contains("witness resolution pivots do not unify"),
            "{err}"
        );

        // 9. Negative Mutation 7: Unsound parent citation (cites unknown node)
        let res = parse_and_request("avatar_resolution_chain([step(ghost_node, nq, 0, 0)])");
        let err = res.unwrap_err();
        assert!(
            err.contains("references unknown node `ghost_node`"),
            "{err}"
        );

        // 10. Negative Mutation 8: Unsound parent citation (cites node outside AVATAR SAT closure)
        let res = parse_and_request("avatar_resolution_chain([step(outside, nq, 0, 0)])");
        let err = res.unwrap_err();
        assert!(
            err.contains("references node `outside` outside AVATAR SAT-root ancestor closure"),
            "{err}"
        );

        // 11. Negative Mutation 9: Empty witness chain
        let res = parse_and_request("avatar_resolution_chain([])");
        let err = res.unwrap_err();
        assert!(
            err.contains("avatar_resolution_chain witness is empty"),
            "{err}"
        );

        // Intermediate clauses and substitutions are derived by replay, not
        // accepted as producer-supplied witness data. Extra fields fail in the
        // parser, and the production bridge must not fall back to saturation.
        for (annotation, expected) in [
            (
                "avatar_resolution_chain([step(np, split, 0, 0, forged_clause)])",
                "expects 4 arguments",
            ),
            (
                "avatar_resolution_chain([step(np, split, 0, 0, unifier)])",
                "expects 4 arguments",
            ),
            ("avatar_resolution_chain", "found bare annotation"),
            (
                "avatar_resolution_chain([step(bp, nq, 0, 0)]), avatar_resolution_steps([res(bp, nq, 0, 0)])",
                "duplicate or ambiguous",
            ),
        ] {
            let error = parse_and_request(annotation).unwrap_err();
            assert!(
                error.contains(expected),
                "expected `{expected}`, got `{error}`"
            );
        }
    }

    #[test]
    fn avatar_sat_witness_cannot_cite_another_sat_roots_ancestor() {
        let problem = mrs_tptp::parse_tptp(
            "cnf(source,axiom,~p(X)|q(f(Y))). cnf(np,axiom,p(a)). \
             cnf(nq,axiom,~q(f(b))). cnf(nq2,axiom,~q(f(c))).",
        )
        .unwrap();
        let proof = mrs_tptp::parse_tptp(
            "cnf(source,axiom,~p(X)|q(f(Y)),file('input',source)).
             cnf(np,axiom,p(a),file('input',np)).
             cnf(nq,axiom,~q(f(b)),file('input',nq)).
             cnf(nq2,axiom,~q(f(c)),file('input',nq2)).
             cnf(split1,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
             cnf(cp1,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split1,0,spl0_1)],[split1])).
             cnf(cq1,plain,q(f(Y))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split1,1,spl0_2)],[split1])).
             cnf(ep1,plain,~spl0_1,inference(resolution,[status(thm)],[cp1,np])).
             cnf(eq1,plain,~spl0_2,inference(resolution,[status(thm)],[cq1,nq])).
             cnf(bp1,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep1])).
             cnf(bq1,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq1])).
             cnf(bot1,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split1],[bp1,bq1])],[split1,bp1,bq1])).
             cnf(split2,plain,spl0_3|spl0_4,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_3,[0]),branch(1,spl0_4,[1])],[])],[source])).
             cnf(cp2,plain,~p(X)|~spl0_3,inference(avatar_component_clause,[status(esa),avatar_component(split2,0,spl0_3)],[split2])).
             cnf(cq2,plain,q(f(Y))|~spl0_4,inference(avatar_component_clause,[status(esa),avatar_component(split2,1,spl0_4)],[split2])).
             cnf(ep2,plain,~spl0_3,inference(resolution,[status(thm)],[cp2,np])).
             cnf(eq2,plain,~spl0_4,inference(resolution,[status(thm)],[cq2,nq2])).
             cnf(bp2,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_3])],[ep2])).
             cnf(bq2,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_4])],[eq2])).
             cnf(bot2,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split2],[bp2,bq2]),avatar_resolution_chain([step(np,split2,0,0),step(step(0),nq,0,0)])],[split2,bp2,bq2])).",
        )
        .unwrap();
        let error = dag_request(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        )
        .expect_err("root-local witness must reject the first SAT root's nq clause");
        assert!(
            error.contains("references node `nq` outside AVATAR SAT-root ancestor closure"),
            "{error}"
        );
    }
}
