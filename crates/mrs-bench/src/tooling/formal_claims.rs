use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Component, Path, PathBuf};

use clap::Args;
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

type ToolResult<T> = Result<T, Box<dyn Error>>;
type AuditResult<T> = Result<T, String>;

const CLAIM_STATUSES: [&str; 5] = [
    "proved + integrated",
    "proved standalone",
    "runtime checked",
    "implemented/pending verification",
    "open",
];

#[derive(Args, Debug)]
pub struct AuditArgs {
    /// Path to the machine-readable assurance claim ledger, relative to the workspace root.
    #[arg(long, default_value = "docs/reference/formal-claims.json")]
    ledger: PathBuf,
    /// Generated current-evidence summary, relative to the workspace root.
    #[arg(long, default_value = "docs/reference/formal-evidence.md")]
    summary: PathBuf,
    /// Regenerate the summary after validating all ledger evidence and identities.
    #[arg(long)]
    write_summary: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ledger {
    schema_version: u32,
    updated: String,
    support_manifest: HashedFile,
    gates: Vec<GateEvidence>,
    corpora: Vec<CorpusEvidence>,
    claims: Vec<Claim>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct HashedFile {
    path: String,
    sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GateEvidence {
    id: String,
    kind: String,
    result: String,
    source_commit: String,
    log: HashedFile,
    source_identity_manifest: HashedFile,
    checked_sources: Vec<String>,
    required_log_markers: Vec<String>,
    resources: Vec<String>,
    qualification: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CorpusEvidence {
    id: String,
    description: String,
    manifest: HashedFile,
    entry_count: usize,
    files: Vec<HashedFile>,
    support_manifest_checks: Vec<ManifestAssertion>,
    qualification: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    id: String,
    title: String,
    status: String,
    scope: String,
    trust_boundary: String,
    source_symbols: Vec<SourceSymbol>,
    dispatch: DispatchEvidence,
    manifest_checks: Vec<ManifestAssertion>,
    gate_refs: Vec<GateReference>,
    corpus_evidence: CorpusReference,
    limitations: Vec<String>,
    evidence_gaps: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(deny_unknown_fields)]
struct SourceSymbol {
    path: String,
    symbol: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DispatchEvidence {
    status: String,
    symbols: Vec<SourceSymbol>,
    explanation: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GateReference {
    gate_id: String,
    role: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CorpusReference {
    status: String,
    corpus_ids: Vec<String>,
    rationale: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ManifestAssertion {
    JsonPointer {
        pointer: String,
        equals: Value,
    },
    RuleField {
        id: String,
        field: String,
        equals: Value,
    },
    StandaloneField {
        id: String,
        field: String,
        equals: Value,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CorpusRow {
    problem: String,
    proof: String,
}

struct AuditSummary {
    status_counts: BTreeMap<String, usize>,
    checked_sources: usize,
    checked_corpus_files: usize,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("mrs-bench is two levels below the workspace root")
        .to_path_buf()
}

pub fn audit(args: AuditArgs) -> ToolResult<()> {
    let root = workspace_root().canonicalize()?;
    let ledger_path = resolve_existing_file(&root, &args.ledger)?;
    let ledger: Ledger = serde_json::from_slice(&fs::read(&ledger_path)?)?;
    let summary = validate_ledger(&root, &ledger).map_err(box_error)?;
    let generated = render_summary(&ledger, &summary);
    let output_path = resolve_output_path(&root, &args.summary)?;

    if args.write_summary {
        fs::write(&output_path, generated)?;
        println!(
            "formal_claim_ledger=valid claims={} gates={} corpora={} checked_sources={} checked_corpus_files={} summary=written",
            ledger.claims.len(),
            ledger.gates.len(),
            ledger.corpora.len(),
            summary.checked_sources,
            summary.checked_corpus_files,
        );
        return Ok(());
    }

    let current = fs::read_to_string(&output_path).map_err(|error| {
        format!(
            "cannot read generated summary {}: {error}; regenerate with --write-summary",
            args.summary.display()
        )
    })?;
    if current != generated {
        return Err(format!(
            "{} is stale relative to {}; regenerate it with `mrs-tools audit-formal-claims --write-summary`",
            args.summary.display(),
            args.ledger.display()
        )
        .into());
    }

    println!(
        "formal_claim_ledger=valid claims={} gates={} corpora={} checked_sources={} checked_corpus_files={} summary=up_to_date",
        ledger.claims.len(),
        ledger.gates.len(),
        ledger.corpora.len(),
        summary.checked_sources,
        summary.checked_corpus_files,
    );
    Ok(())
}

fn validate_ledger(root: &Path, ledger: &Ledger) -> AuditResult<AuditSummary> {
    if ledger.schema_version != 1 {
        return Err(format!(
            "unsupported formal claim ledger schema version {}",
            ledger.schema_version
        ));
    }
    if ledger.updated.trim().is_empty() {
        return Err("ledger updated field must not be empty".into());
    }

    verify_hashed_file(root, &ledger.support_manifest, "support manifest")?;
    let support_manifest: Value = serde_json::from_slice(
        &fs::read(resolve_existing_file(
            root,
            Path::new(&ledger.support_manifest.path),
        )?)
        .map_err(|error| format!("cannot read support manifest: {error}"))?,
    )
    .map_err(|error| format!("support manifest is invalid JSON: {error}"))?;

    let mut gates = BTreeMap::new();
    let mut checked_sources = BTreeSet::new();
    for gate in &ledger.gates {
        if gate.id.trim().is_empty() || gates.contains_key(gate.id.as_str()) {
            return Err(format!("empty or duplicate gate id {:?}", gate.id));
        }
        validate_gate(root, gate)?;
        for path in &gate.checked_sources {
            checked_sources.insert(path.clone());
        }
        gates.insert(gate.id.as_str(), gate);
    }

    let mut corpora = BTreeMap::new();
    let mut checked_corpus_files = 0;
    for corpus in &ledger.corpora {
        if corpus.id.trim().is_empty() || corpora.contains_key(corpus.id.as_str()) {
            return Err(format!("empty or duplicate corpus id {:?}", corpus.id));
        }
        validate_corpus(root, &support_manifest, corpus)?;
        checked_corpus_files += corpus.files.len() + 1;
        corpora.insert(corpus.id.as_str(), corpus);
    }

    if ledger.claims.is_empty() {
        return Err("formal claim ledger must contain at least one claim".into());
    }
    let mut claim_ids = BTreeSet::new();
    let mut status_counts = BTreeMap::new();
    for claim in &ledger.claims {
        if !claim_ids.insert(claim.id.as_str()) {
            return Err(format!("duplicate claim id {:?}", claim.id));
        }
        validate_claim(root, &support_manifest, &gates, &corpora, claim)?;
        *status_counts.entry(claim.status.clone()).or_insert(0) += 1;
    }

    Ok(AuditSummary {
        status_counts,
        checked_sources: checked_sources.len(),
        checked_corpus_files,
    })
}

fn validate_gate(root: &Path, gate: &GateEvidence) -> AuditResult<()> {
    if gate.kind != "pinned_verus_gate" {
        return Err(format!(
            "{}: unsupported gate kind {:?}",
            gate.id, gate.kind
        ));
    }
    if gate.result != "passed" {
        return Err(format!(
            "{}: gate result is {:?}, not passed",
            gate.id, gate.result
        ));
    }
    if gate.source_commit.trim().is_empty() {
        return Err(format!("{}: source commit must not be empty", gate.id));
    }
    if gate.required_log_markers.is_empty() {
        return Err(format!(
            "{}: a passed gate must name log markers that establish its result",
            gate.id
        ));
    }
    if !gate
        .required_log_markers
        .iter()
        .any(|marker| marker.contains("verified, 0 errors"))
        || !gate
            .required_log_markers
            .iter()
            .any(|marker| marker.starts_with("mutation gate passed:"))
    {
        return Err(format!(
            "{}: formal gate evidence must pin a zero-error verifier result and mutation-gate result",
            gate.id
        ));
    }
    if gate.qualification.trim().is_empty() {
        return Err(format!("{}: gate qualification must not be empty", gate.id));
    }

    let log_path = verify_hashed_file(root, &gate.log, &format!("{} gate log", gate.id))?;
    let log = fs::read_to_string(&log_path)
        .map_err(|error| format!("{}: gate log is not UTF-8: {error}", gate.id))?;
    let commit_marker = format!("verification_source_commit={}", gate.source_commit);
    if !log.contains(&commit_marker) {
        return Err(format!(
            "{}: gate log does not contain its declared source commit",
            gate.id
        ));
    }
    for marker in &gate.required_log_markers {
        if marker.trim().is_empty() || !log.contains(marker) {
            return Err(format!(
                "{}: required gate-log marker is missing: {:?}",
                gate.id, marker
            ));
        }
    }

    let identities_path = verify_hashed_file(
        root,
        &gate.source_identity_manifest,
        &format!("{} source identity manifest", gate.id),
    )?;
    let identity_text = fs::read_to_string(&identities_path)
        .map_err(|error| format!("{}: cannot read source identities: {error}", gate.id))?;
    let identities =
        parse_source_identities(&identity_text).map_err(|error| format!("{}: {error}", gate.id))?;
    if gate.checked_sources.is_empty() {
        return Err(format!(
            "{}: gate must bind at least one source identity",
            gate.id
        ));
    }
    let mut seen = BTreeSet::new();
    for source in &gate.checked_sources {
        validate_relative_path(source).map_err(|error| format!("{}: {error}", gate.id))?;
        if !seen.insert(source.as_str()) {
            return Err(format!(
                "{}: duplicate checked source path {source:?}",
                gate.id
            ));
        }
        if !identities.contains_key(source.as_str()) {
            return Err(format!(
                "{}: checked source {source:?} is absent from the source identity manifest",
                gate.id
            ));
        }
    }

    // Historical gates may have been recorded from dirty trees. Their signed
    // source-identity manifest and log bind that historical revision; requiring
    // today's mutable files to retain those hashes would invalidate every old
    // proof gate whenever an unrelated toolchain pin changes. Only a gate whose
    // declared commit is HEAD can be checked live against the workspace.
    let current_commit = std::process::Command::new("git")
        .args([
            "-C",
            root.to_str().ok_or("workspace path is not UTF-8")?,
            "rev-parse",
            "HEAD",
        ])
        .output()
        .map_err(|error| format!("{}: cannot inspect current source commit: {error}", gate.id))?;
    if !current_commit.status.success() {
        return Err(format!("{}: git rev-parse HEAD failed", gate.id));
    }
    let current_commit = String::from_utf8(current_commit.stdout)
        .map_err(|error| format!("{}: current commit is not UTF-8: {error}", gate.id))?;
    if current_commit.trim() == gate.source_commit {
        for source in &gate.checked_sources {
            let expected = identities
                .get(source.as_str())
                .expect("source checked above");
            let actual = hash_file(&resolve_existing_file(root, Path::new(source))?)?;
            if &actual != expected {
                return Err(format!(
                    "{}: checked source hash drift for {source}: expected {expected}, found {actual}",
                    gate.id
                ));
            }
        }
    }
    Ok(())
}

fn validate_corpus(
    root: &Path,
    support_manifest: &Value,
    corpus: &CorpusEvidence,
) -> AuditResult<()> {
    if corpus.description.trim().is_empty() || corpus.qualification.trim().is_empty() {
        return Err(format!(
            "{}: corpus description and qualification must not be empty",
            corpus.id
        ));
    }
    if corpus.entry_count == 0 || corpus.files.is_empty() {
        return Err(format!(
            "{}: exact corpus identity must contain entries and files",
            corpus.id
        ));
    }
    let manifest_path = verify_hashed_file(root, &corpus.manifest, &corpus.id)?;
    let corpus_text = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("{}: cannot read corpus manifest: {error}", corpus.id))?;
    let rows =
        parse_corpus_rows(&corpus_text).map_err(|error| format!("{}: {error}", corpus.id))?;
    if rows.len() != corpus.entry_count {
        return Err(format!(
            "{}: expected {} manifest rows, found {}",
            corpus.id,
            corpus.entry_count,
            rows.len()
        ));
    }

    let mut expected_files = BTreeSet::new();
    for row in &rows {
        expected_files.insert(
            manifest_path
                .parent()
                .ok_or_else(|| format!("{}: corpus manifest has no parent", corpus.id))?
                .join(validate_corpus_member(&row.problem, &corpus.id)?)
                .strip_prefix(root)
                .map_err(|_| format!("{}: corpus problem path escaped the workspace", corpus.id))?
                .to_string_lossy()
                .replace('\\', "/"),
        );
        expected_files.insert(
            manifest_path
                .parent()
                .ok_or_else(|| format!("{}: corpus manifest has no parent", corpus.id))?
                .join(validate_corpus_member(&row.proof, &corpus.id)?)
                .strip_prefix(root)
                .map_err(|_| format!("{}: corpus proof path escaped the workspace", corpus.id))?
                .to_string_lossy()
                .replace('\\', "/"),
        );
    }

    let mut recorded_files = BTreeSet::new();
    for file in &corpus.files {
        if !recorded_files.insert(file.path.clone()) {
            return Err(format!(
                "{}: duplicate corpus file identity {:?}",
                corpus.id, file.path
            ));
        }
        verify_hashed_file(root, file, &format!("{} corpus member", corpus.id))?;
    }
    if expected_files != recorded_files {
        let missing = expected_files
            .difference(&recorded_files)
            .cloned()
            .collect::<Vec<_>>();
        let extra = recorded_files
            .difference(&expected_files)
            .cloned()
            .collect::<Vec<_>>();
        return Err(format!(
            "{}: corpus identity list disagrees with its manifest; missing={missing:?}, extra={extra:?}",
            corpus.id
        ));
    }
    for assertion in &corpus.support_manifest_checks {
        check_manifest_assertion(support_manifest, assertion)
            .map_err(|error| format!("{}: support manifest drift: {error}", corpus.id))?;
    }
    Ok(())
}

fn validate_claim(
    root: &Path,
    support_manifest: &Value,
    gates: &BTreeMap<&str, &GateEvidence>,
    corpora: &BTreeMap<&str, &CorpusEvidence>,
    claim: &Claim,
) -> AuditResult<()> {
    if claim.id.trim().is_empty()
        || claim.title.trim().is_empty()
        || claim.scope.trim().is_empty()
        || claim.trust_boundary.trim().is_empty()
    {
        return Err("claim id, title, scope and trust boundary must not be empty".into());
    }
    if !CLAIM_STATUSES.contains(&claim.status.as_str()) {
        return Err(format!(
            "{}: unsupported claim status {:?}",
            claim.id, claim.status
        ));
    }
    if claim.source_symbols.is_empty() {
        return Err(format!(
            "{}: claim must identify at least one source symbol",
            claim.id
        ));
    }
    for source in claim.source_symbols.iter().chain(&claim.dispatch.symbols) {
        validate_source_symbol(root, source).map_err(|error| format!("{}: {error}", claim.id))?;
    }
    if claim.dispatch.status.trim().is_empty() || claim.dispatch.explanation.trim().is_empty() {
        return Err(format!(
            "{}: dispatch status and explanation must not be empty",
            claim.id
        ));
    }
    for assertion in &claim.manifest_checks {
        check_manifest_assertion(support_manifest, assertion)
            .map_err(|error| format!("{}: support manifest drift: {error}", claim.id))?;
    }
    validate_corpus_reference(corpora, &claim.corpus_evidence)
        .map_err(|error| format!("{}: {error}", claim.id))?;

    let mut gate_roles = BTreeMap::<&str, &GateEvidence>::new();
    for gate_ref in &claim.gate_refs {
        let gate = gates
            .get(gate_ref.gate_id.as_str())
            .ok_or_else(|| format!("{}: unknown gate evidence {:?}", claim.id, gate_ref.gate_id))?;
        if !matches!(gate_ref.role.as_str(), "formal" | "runtime" | "scope_only") {
            return Err(format!(
                "{}: unsupported gate role {:?}",
                claim.id, gate_ref.role
            ));
        }
        if gate.result != "passed" {
            return Err(format!(
                "{}: referenced gate {} did not pass",
                claim.id, gate_ref.gate_id
            ));
        }
        if gate_ref.role != "scope_only" {
            gate_roles.insert(gate_ref.role.as_str(), gate);
        }
    }

    match claim.status.as_str() {
        "proved + integrated" | "proved standalone" => {
            if claim.manifest_checks.is_empty() {
                return Err(format!(
                    "{}: a proved claim must pin its support-manifest scope",
                    claim.id
                ));
            }
            let gate = gate_roles.get("formal").ok_or_else(|| {
                format!(
                    "{}: a proved claim requires a passed formal gate; missing evidence is not proof",
                    claim.id
                )
            })?;
            let bound_sources = gate
                .checked_sources
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>();
            for source in claim.source_symbols.iter().chain(&claim.dispatch.symbols) {
                if !bound_sources.contains(source.path.as_str()) {
                    return Err(format!(
                        "{}: proved source {} is not bound by gate {}",
                        claim.id, source.path, gate.id
                    ));
                }
            }
            if claim.status == "proved + integrated"
                && (claim.dispatch.status != "integrated" || claim.dispatch.symbols.is_empty())
            {
                return Err(format!(
                    "{}: proved + integrated requires a declared formal dispatch",
                    claim.id
                ));
            }
            if claim.status == "proved standalone"
                && (claim.dispatch.status != "standalone_not_dispatched"
                    || !claim.dispatch.symbols.is_empty())
            {
                return Err(format!(
                    "{}: proved standalone must explicitly declare that it is not dispatched",
                    claim.id
                ));
            }
            if !claim.evidence_gaps.is_empty() {
                return Err(format!(
                    "{}: proved status cannot have unresolved evidence gaps; use a non-proved status",
                    claim.id
                ));
            }
        }
        "runtime checked" => {
            let gate = gate_roles.get("runtime").ok_or_else(|| {
                format!(
                    "{}: runtime-checked status requires a passed runtime gate",
                    claim.id
                )
            })?;
            if !gate
                .required_log_markers
                .iter()
                .any(|marker| marker.contains("runtime") || marker.contains("bridge_tests=passed"))
            {
                return Err(format!(
                    "{}: runtime gate lacks an explicit runtime/bridge pass marker",
                    claim.id
                ));
            }
            if claim.corpus_evidence.status == "exact_identity"
                && !gate
                    .required_log_markers
                    .iter()
                    .any(|marker| marker.contains("bridge_tests=passed"))
            {
                return Err(format!(
                    "{}: exact corpus runtime evidence requires a logged bridge-test pass",
                    claim.id
                ));
            }
            let bound_sources = gate
                .checked_sources
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>();
            for source in claim.source_symbols.iter().chain(&claim.dispatch.symbols) {
                if !bound_sources.contains(source.path.as_str()) {
                    return Err(format!(
                        "{}: runtime source {} is not bound by gate {}",
                        claim.id, source.path, gate.id
                    ));
                }
            }
            if claim.evidence_gaps.is_empty() {
                return Err(format!(
                    "{}: runtime evidence must state what it does not prove",
                    claim.id
                ));
            }
        }
        "implemented/pending verification" | "open" => {
            if claim.evidence_gaps.is_empty() {
                return Err(format!(
                    "{}: non-proved status must state its missing evidence",
                    claim.id
                ));
            }
            if gate_roles.contains_key("formal") {
                return Err(format!(
                    "{}: non-proved status cannot cite a formal gate as claim-supporting evidence",
                    claim.id
                ));
            }
        }
        _ => unreachable!("status checked above"),
    }
    Ok(())
}

fn validate_corpus_reference(
    corpora: &BTreeMap<&str, &CorpusEvidence>,
    reference: &CorpusReference,
) -> AuditResult<()> {
    if reference.rationale.trim().is_empty() {
        return Err("corpus evidence rationale must not be empty".into());
    }
    let mut unique = BTreeSet::new();
    for id in &reference.corpus_ids {
        if !unique.insert(id.as_str()) {
            return Err(format!("duplicate corpus reference {id:?}"));
        }
        if !corpora.contains_key(id.as_str()) {
            return Err(format!("unknown exact corpus identity {id:?}"));
        }
    }
    match reference.status.as_str() {
        "exact_identity" | "scope_only" if !reference.corpus_ids.is_empty() => Ok(()),
        "not_applicable" if reference.corpus_ids.is_empty() => Ok(()),
        "exact_identity" | "scope_only" => {
            Err("corpus reference requires at least one exact corpus id".into())
        }
        "not_applicable" => Err("not_applicable corpus reference must not name a corpus".into()),
        other => Err(format!("unsupported corpus evidence status {other:?}")),
    }
}

fn validate_source_symbol(root: &Path, source: &SourceSymbol) -> AuditResult<()> {
    if source.symbol.trim().is_empty() {
        return Err("source symbol name must not be empty".into());
    }
    let path = resolve_existing_file(root, Path::new(&source.path))?;
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read source {}: {error}", source.path))?;
    if !has_rust_declaration(&text, &source.symbol) {
        return Err(format!(
            "source symbol {}::{} is not declared in the named file",
            source.path, source.symbol
        ));
    }
    Ok(())
}

fn has_rust_declaration(source: &str, symbol: &str) -> bool {
    const DECLARATION_KEYWORDS: [&str; 8] = [
        "fn", "struct", "enum", "type", "trait", "const", "static", "mod",
    ];
    source.lines().any(|line| {
        let code = line.split_once("//").map_or(line, |(code, _)| code);
        let tokens = code.split_whitespace().collect::<Vec<_>>();
        tokens.windows(2).any(|window| {
            DECLARATION_KEYWORDS.contains(&window[0])
                && identifier_head(window[1]).is_some_and(|name| name == symbol)
        })
    })
}

fn identifier_head(token: &str) -> Option<&str> {
    let token = token.trim_start_matches("r#");
    let end = token
        .find(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .unwrap_or(token.len());
    (end > 0).then_some(&token[..end])
}

fn check_manifest_assertion(manifest: &Value, assertion: &ManifestAssertion) -> AuditResult<()> {
    let (label, actual, expected) = match assertion {
        ManifestAssertion::JsonPointer { pointer, equals } => (
            format!("JSON pointer {pointer}"),
            manifest.pointer(pointer),
            equals,
        ),
        ManifestAssertion::RuleField { id, field, equals } => (
            format!("rule {id:?} field {field:?}"),
            find_manifest_entry(manifest, "rules", id).and_then(|entry| entry.get(field)),
            equals,
        ),
        ManifestAssertion::StandaloneField { id, field, equals } => (
            format!("standalone guarantee {id:?} field {field:?}"),
            find_manifest_entry(manifest, "standalone_guarantees", id)
                .and_then(|entry| entry.get(field)),
            equals,
        ),
    };
    let Some(actual) = actual else {
        return Err(format!("{label} is missing"));
    };
    if actual != expected {
        return Err(format!(
            "{label} expected {}, found {}",
            json_display(expected),
            json_display(actual)
        ));
    }
    Ok(())
}

fn find_manifest_entry<'a>(manifest: &'a Value, collection: &str, id: &str) -> Option<&'a Value> {
    manifest
        .get(collection)?
        .as_array()?
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(id))
}

fn parse_source_identities(contents: &str) -> AuditResult<BTreeMap<String, String>> {
    let mut identities = BTreeMap::new();
    for (line_number, line) in contents.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (sha256, path) = line
            .split_once("  ")
            .ok_or_else(|| format!("malformed source identity line {}", line_number + 1))?;
        validate_sha256(sha256).map_err(|error| format!("line {}: {error}", line_number + 1))?;
        let path = path.trim().replace('\\', "/");
        validate_relative_path(&path)
            .map_err(|error| format!("line {}: {error}", line_number + 1))?;
        if identities.insert(path.clone(), sha256.to_owned()).is_some() {
            return Err(format!(
                "duplicate source identity path on line {}: {path}",
                line_number + 1
            ));
        }
    }
    if identities.is_empty() {
        return Err("source identity manifest is empty".into());
    }
    Ok(identities)
}

fn parse_corpus_rows(contents: &str) -> AuditResult<Vec<CorpusRow>> {
    let mut rows = Vec::new();
    let mut ids = BTreeSet::new();
    for (line_number, line) in contents.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.len() != 6 {
            return Err(format!(
                "corpus row {} has {} fields, expected 6",
                line_number + 1,
                fields.len()
            ));
        }
        if !ids.insert(fields[0].to_owned()) {
            return Err(format!(
                "corpus row {} repeats id {:?}",
                line_number + 1,
                fields[0]
            ));
        }
        rows.push(CorpusRow {
            problem: fields[2].to_owned(),
            proof: fields[3].to_owned(),
        });
    }
    if rows.is_empty() {
        return Err("corpus manifest contains no rows".into());
    }
    Ok(rows)
}

fn validate_corpus_member<'a>(path: &'a str, corpus_id: &str) -> AuditResult<&'a str> {
    validate_relative_path(path).map_err(|error| format!("{corpus_id}: {error}"))?;
    Ok(path)
}

fn verify_hashed_file(root: &Path, artifact: &HashedFile, label: &str) -> AuditResult<PathBuf> {
    validate_sha256(&artifact.sha256).map_err(|error| format!("{label}: {error}"))?;
    let path = resolve_existing_file(root, Path::new(&artifact.path))?;
    let actual = hash_file(&path)?;
    if actual != artifact.sha256 {
        return Err(format!(
            "{label} hash drift for {}: expected {}, found {actual}",
            artifact.path, artifact.sha256
        ));
    }
    Ok(path)
}

fn hash_file(path: &Path) -> AuditResult<String> {
    let bytes =
        fs::read(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(hash_bytes(&bytes))
}

fn hash_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn validate_sha256(value: &str) -> AuditResult<()> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("invalid SHA-256 digest {value:?}"));
    }
    if value.bytes().any(|byte| byte.is_ascii_uppercase()) {
        return Err(format!("SHA-256 digest must be lowercase: {value:?}"));
    }
    Ok(())
}

fn validate_relative_path(path: &str) -> AuditResult<()> {
    let path = Path::new(path);
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(format!(
            "path must stay relative to the workspace: {:?}",
            path
        ));
    }
    Ok(())
}

fn resolve_existing_file(root: &Path, relative: &Path) -> AuditResult<PathBuf> {
    let display = relative.display().to_string();
    validate_relative_path(&display)?;
    let root = root
        .canonicalize()
        .map_err(|error| format!("cannot resolve workspace root: {error}"))?;
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|error| format!("cannot resolve {display}: {error}"))?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err(format!("{display} is not a workspace file"));
    }
    Ok(path)
}

fn resolve_output_path(root: &Path, relative: &Path) -> ToolResult<PathBuf> {
    let display = relative.display().to_string();
    validate_relative_path(&display).map_err(box_error)?;
    let path = root.join(relative);
    let parent = path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?
        .canonicalize()?;
    if !parent.starts_with(root) {
        return Err(format!("{} escapes the workspace root", path.display()).into());
    }
    if path.exists() && !path.canonicalize()?.starts_with(root) {
        return Err(format!("{} escapes the workspace root", path.display()).into());
    }
    Ok(path)
}

fn render_summary(ledger: &Ledger, summary: &AuditSummary) -> String {
    let mut output = String::new();
    output.push_str("# Formal assurance evidence\n\n");
    output.push_str("<!-- Generated from formal-claims.json by `mrs-tools audit-formal-claims --write-summary`. Do not edit by hand. -->\n\n");
    output.push_str(&format!("Ledger updated: `{}`.\n\n", ledger.updated));
    output.push_str("This is a current evidence index, not a proof artifact or self-authenticating attestation. The checker verifies the pinned files, declarations, manifest assertions, gate-log markers, and corpus digests. Only `proved + integrated` and `proved standalone` statuses carry formal proof evidence; runtime checks and finite corpora do not establish universal soundness.\n\n");

    output.push_str("## Status counts\n\n| Status | Claims |\n|---|---:|\n");
    for status in CLAIM_STATUSES {
        let count = summary.status_counts.get(status).copied().unwrap_or(0);
        output.push_str(&format!("| {} | {} |\n", markdown_inline(status), count));
    }

    output.push_str("\n## Claims\n");
    for claim in &ledger.claims {
        output.push_str(&format!("\n### {} — {}\n\n", claim.id, claim.title));
        output.push_str(&format!("- **Status:** {}\n", claim.status));
        output.push_str(&format!("- **Scope:** {}\n", markdown_inline(&claim.scope)));
        output.push_str(&format!(
            "- **Trust boundary:** {}\n",
            markdown_inline(&claim.trust_boundary)
        ));
        output.push_str(&format!(
            "- **Dispatch:** {} — {}\n",
            markdown_inline(&claim.dispatch.status),
            markdown_inline(&claim.dispatch.explanation)
        ));
        let source_list = claim
            .source_symbols
            .iter()
            .map(|source| format!("`{}::{}`", source.path, source.symbol))
            .collect::<Vec<_>>()
            .join(", ");
        output.push_str(&format!("- **Sources:** {source_list}\n"));
        let gate_list = claim
            .gate_refs
            .iter()
            .map(|reference| format!("`{}` ({})", reference.gate_id, reference.role))
            .collect::<Vec<_>>()
            .join(", ");
        output.push_str(&format!(
            "- **Gate evidence:** {}\n",
            if gate_list.is_empty() {
                "none".to_owned()
            } else {
                gate_list
            }
        ));
        let corpus_list = claim
            .corpus_evidence
            .corpus_ids
            .iter()
            .map(|id| format!("`{id}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let corpus_label = if corpus_list.is_empty() {
            "no corpus".to_owned()
        } else {
            corpus_list
        };
        output.push_str(&format!(
            "- **Corpus evidence:** {} — {}; {}\n",
            claim.corpus_evidence.status,
            corpus_label,
            markdown_inline(&claim.corpus_evidence.rationale)
        ));
        if !claim.manifest_checks.is_empty() {
            output.push_str("- **Support-manifest assertions:**\n");
            for assertion in &claim.manifest_checks {
                output.push_str(&format!(
                    "  - `{}`\n",
                    markdown_inline(&describe_assertion(assertion))
                ));
            }
        }
        for limitation in &claim.limitations {
            output.push_str(&format!(
                "- **Limitation:** {}\n",
                markdown_inline(limitation)
            ));
        }
        for gap in &claim.evidence_gaps {
            let label = if claim.status == "runtime checked" {
                "Not established by runtime evidence"
            } else {
                "Open evidence"
            };
            output.push_str(&format!("- **{label}:** {}\n", markdown_inline(gap)));
        }
    }

    output.push_str("\n## Pinned gates\n");
    for gate in &ledger.gates {
        output.push_str(&format!(
            "\n### {}\n\n- **Result:** {} ({})\n- **Source commit:** `{}` (the exact checked files are separately identity-bound)\n- **Log:** [`{}`](../../{}) — SHA-256 `{}`\n- **Source identity file:** [`{}`](../../{}) — SHA-256 `{}`\n- **Checked source paths:** {}\n- **Gate configuration:** {}\n- **Qualification:** {}\n",
            gate.id,
            gate.result,
            gate.kind,
            gate.source_commit,
            gate.log.path,
            gate.log.path,
            gate.log.sha256,
            gate.source_identity_manifest.path,
            gate.source_identity_manifest.path,
            gate.source_identity_manifest.sha256,
            gate.checked_sources.len(),
            markdown_inline(&gate.resources.join("; ")),
            markdown_inline(&gate.qualification),
        ));
    }

    output.push_str("\n## Exact corpus identities\n");
    for corpus in &ledger.corpora {
        output.push_str(&format!(
            "\n### {}\n\n{}\n\nManifest: [`{}`](../../{}) — SHA-256 `{}`; {} rows.\n\n{}\n\n<details><summary>Exact member file hashes ({} files)</summary>\n\n| Path | SHA-256 |\n|---|---|\n",
            corpus.id,
            corpus.description,
            corpus.manifest.path,
            corpus.manifest.path,
            corpus.manifest.sha256,
            corpus.entry_count,
            corpus.qualification,
            corpus.files.len(),
        ));
        for assertion in &corpus.support_manifest_checks {
            output.push_str(&format!(
                "- Support-manifest assertion: `{}`\n",
                markdown_inline(&describe_assertion(assertion))
            ));
        }
        for file in &corpus.files {
            output.push_str(&format!("| `{}` | `{}` |\n", file.path, file.sha256));
        }
        output.push_str("\n</details>\n");
    }
    output.push_str("\n---\n\nGenerated summaries are deliberately evidence indexes only. Consult the [formal guarantee inventory](formal-guarantees.md) for user-visible policies and the [implementation roadmap](../research/formal-assurance-roadmap.md) for remaining work.\n");
    output
}

fn describe_assertion(assertion: &ManifestAssertion) -> String {
    match assertion {
        ManifestAssertion::JsonPointer { pointer, equals } => {
            format!("{pointer} = {}", json_display(equals))
        }
        ManifestAssertion::RuleField { id, field, equals } => {
            format!("rule[{id}].{field} = {}", json_display(equals))
        }
        ManifestAssertion::StandaloneField { id, field, equals } => {
            format!("standalone[{id}].{field} = {}", json_display(equals))
        }
    }
}

fn json_display(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "<invalid-json>".into())
}

fn markdown_inline(value: &str) -> String {
    value.replace('|', "\\|").replace(['\n', '\r'], " ")
}

fn box_error(error: String) -> Box<dyn Error> {
    error.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_in_ledger_and_generated_summary_are_consistent() {
        let root = workspace_root().canonicalize().unwrap();
        let path = root.join("docs/reference/formal-claims.json");
        let ledger: Ledger = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let summary = validate_ledger(&root, &ledger).unwrap();
        let generated = render_summary(&ledger, &summary);
        assert_eq!(
            fs::read_to_string(root.join("docs/reference/formal-evidence.md")).unwrap(),
            generated
        );
    }

    #[test]
    fn proved_status_without_formal_evidence_fails_closed() {
        let claim = Claim {
            id: "forged".into(),
            title: "Forged proof status".into(),
            status: "proved + integrated".into(),
            scope: "A deliberately incomplete test claim.".into(),
            trust_boundary: "Test only.".into(),
            source_symbols: vec![SourceSymbol {
                path: "formal/superposition-checker/first_order_core.rs".into(),
                symbol: "certify_dag".into(),
            }],
            dispatch: DispatchEvidence {
                status: "integrated".into(),
                symbols: vec![SourceSymbol {
                    path: "formal/superposition-checker/first_order_core.rs".into(),
                    symbol: "certify_dag_with_work".into(),
                }],
                explanation: "A test dispatch.".into(),
            },
            manifest_checks: vec![ManifestAssertion::JsonPointer {
                pointer: "/checker_status".into(),
                equals: Value::String("verified_decoded_ir_not_end_to_end_tptp".into()),
            }],
            gate_refs: Vec::new(),
            corpus_evidence: CorpusReference {
                status: "not_applicable".into(),
                corpus_ids: Vec::new(),
                rationale: "No corpus used in this test.".into(),
            },
            limitations: Vec::new(),
            evidence_gaps: Vec::new(),
        };
        let manifest: Value = serde_json::from_str(
            &fs::read_to_string(
                workspace_root().join("formal/superposition-checker/supported-rules.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let error = validate_claim(
            &workspace_root(),
            &manifest,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &claim,
        )
        .unwrap_err();
        assert!(error.contains("missing evidence is not proof"), "{error}");
    }

    #[test]
    fn source_links_must_be_declarations_not_comments_or_substrings() {
        assert!(has_rust_declaration(
            "pub proof fn theorem<D>() {}",
            "theorem"
        ));
        assert!(has_rust_declaration(
            "pub struct Interpretation<D> {}",
            "Interpretation"
        ));
        assert!(!has_rust_declaration("// fn theorem() {}", "theorem"));
        assert!(!has_rust_declaration("fn theorem_extra() {}", "theorem"));
    }

    #[test]
    fn source_identity_parser_rejects_duplicate_and_unsafe_paths() {
        let duplicate = format!(
            "{}  src/a.rs\n{}  src/a.rs\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert!(parse_source_identities(&duplicate).is_err());
        let unsafe_path = format!("{}  ../outside.rs\n", "a".repeat(64));
        assert!(parse_source_identities(&unsafe_path).is_err());
    }

    #[test]
    fn corpus_parser_requires_unique_ids_and_exact_row_shape() {
        let valid = "# header\na origin problem.p proof.p source.p 2\n";
        assert_eq!(parse_corpus_rows(valid).unwrap().len(), 1);
        assert!(parse_corpus_rows("a origin problem.p proof.p source.p\n").is_err());
        assert!(
            parse_corpus_rows(
                "a origin problem.p proof.p source.p 2\na origin problem.p proof.p source.p 2\n"
            )
            .is_err()
        );
    }

    #[test]
    fn sha256_parser_requires_lowercase_fixed_width_hex() {
        assert!(validate_sha256(&"a".repeat(64)).is_ok());
        assert!(validate_sha256(&"A".repeat(64)).is_err());
        assert!(validate_sha256("abcd").is_err());
    }
}
