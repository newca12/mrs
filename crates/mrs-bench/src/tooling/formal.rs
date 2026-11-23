use std::error::Error;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Duration;

use clap::Args;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wait_timeout::ChildExt;

type ToolResult<T> = Result<T, Box<dyn Error>>;
const CORE_SMT_RLIMIT: &str = "30";
const MAX_RUNTIME_MUTATION_SMT_RLIMIT: u32 = 1000;
const VERIFIER_MUTATIONS: &str = include_str!("verifier_mutations.json");
const RUNTIME_MUTATIONS: &str = include_str!("runtime_mutations.json");
const VERIFIED_RUNTIME_COMPONENTS: [&str; 6] = [
    "first-order IR checker and replay refinements",
    "wire-v1 structural decoder",
    "ASCII decimal wire tokenizer and span correspondence",
    "standalone bounded CNF lexical tokenizer and span correspondence",
    "standalone bounded annotated-CNF parser and source-to-clause correspondence",
    "work-metered kind-19 literal-permutation DAG replay",
];
const UNVERIFIED_RUNTIME_BOUNDARY: [&str; 6] = [
    "production TPTP parser (distinct from the standalone restricted CNF parser)",
    "TPTP AST lowering and symbol assignment",
    "host certificate and permutation-witness discovery; remaining normalization",
    "wire request encoding",
    "bounded caller-byte acquisition",
    "subprocess supervision and response handling",
];

fn available_thread_count() -> usize {
    std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
}

#[derive(Args, Debug)]
pub struct AuditSourceArgs {
    /// Defaults to formal/superposition-checker in the current workspace.
    #[arg(long)]
    source_dir: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct RuntimeCheckArgs {
    verus: PathBuf,
    source: PathBuf,
    /// Defaults to formal/superposition-checker/verus-toolchain.json.
    #[arg(long)]
    manifest: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct MutationCheckArgs {
    verus: PathBuf,
    source: PathBuf,
}

#[derive(Args, Debug)]
pub struct RuntimeEvidenceArgs {
    root: PathBuf,
    binary: PathBuf,
    verus: PathBuf,
    /// Defaults to formal/superposition-checker/verus-toolchain.json.
    #[arg(long)]
    manifest: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct VerusCheckVersionArgs {
    manifest: PathBuf,
    verus: PathBuf,
}

#[derive(Args, Debug)]
pub struct VerusReleaseUrlArgs {
    manifest: PathBuf,
}

#[derive(Args, Debug)]
pub struct VerusReleaseSelectArgs {
    /// JSON response from the GitHub releases API.
    releases: PathBuf,
}

#[derive(Args, Debug)]
pub struct VerusReleaseManifestArgs {
    selection: PathBuf,
    rust_toolchain: PathBuf,
    output: PathBuf,
}

#[derive(Debug, Deserialize)]
struct VerusToolchainPin {
    verus: String,
    rust_toolchain: String,
}

#[derive(Debug, Deserialize)]
struct VerusReleasePin {
    release_tag: String,
    linux_x86_64_asset: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    target_commitish: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    digest: Option<String>,
}

#[derive(Debug, Deserialize, PartialEq, Eq, Serialize)]
struct VerusReleaseSelection {
    verus: String,
    release_tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_commit: Option<String>,
    linux_x86_64_asset: String,
    linux_x86_64_sha256: String,
}

#[derive(Debug, Serialize)]
struct VerusReleaseManifest {
    verus: String,
    release_tag: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_commit: Option<String>,
    rust_toolchain: String,
    linux_x86_64_asset: String,
    linux_x86_64_sha256: String,
}

#[derive(Debug, PartialEq, Eq)]
struct VerusIdentity {
    version: String,
    rust_toolchain: String,
}

#[derive(Debug)]
struct ProcessOutput {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("mrs-bench is two levels below the workspace root")
        .to_path_buf()
}

fn formal_dir() -> PathBuf {
    workspace_root().join("formal/superposition-checker")
}

fn run_capture(
    command: &mut Command,
    input: Option<&[u8]>,
    timeout: Duration,
) -> ToolResult<ProcessOutput> {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let stdout_file = tempfile::NamedTempFile::new()?;
    let stderr_file = tempfile::NamedTempFile::new()?;
    command
        .stdout(Stdio::from(stdout_file.reopen()?))
        .stderr(Stdio::from(stderr_file.reopen()?));
    command.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    let mut child = command.spawn()?;
    if let Some(input) = input {
        let write = child
            .stdin
            .take()
            .ok_or("child stdin was not piped")?
            .write_all(input);
        if let Err(error) = write {
            super::autosearch::terminate_child(&mut child);
            return Err(error.into());
        }
    }
    let status = match child.wait_timeout(timeout) {
        Ok(Some(status)) => status,
        Ok(None) => {
            super::autosearch::terminate_child(&mut child);
            return Err(format!("command timed out after {} seconds", timeout.as_secs()).into());
        }
        Err(error) => {
            super::autosearch::terminate_child(&mut child);
            return Err(error.into());
        }
    };
    Ok(ProcessOutput {
        status,
        stdout: fs::read(stdout_file.path())?,
        stderr: fs::read(stderr_file.path())?,
    })
}

fn output_text(output: &ProcessOutput) -> String {
    let mut combined = String::from_utf8_lossy(&output.stdout).into_owned();
    combined.push_str(&String::from_utf8_lossy(&output.stderr));
    combined
}

fn hash_file(path: &Path) -> ToolResult<String> {
    Ok(hash_bytes(&fs::read(path)?))
}

fn hash_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn load_supported_rules(path: &Path) -> ToolResult<(Value, String, String)> {
    let source = String::from_utf8(fs::read(path)?)?;
    let rules = serde_json::from_str(&source)?;
    let sha256 = hash_bytes(source.as_bytes());
    Ok((rules, source, sha256))
}

fn contains_unchecked_proof_escape(line: &str) -> bool {
    let line = line.split_once("//").map_or(line, |(code, _)| code);
    if line.contains("#[verifier::external_body")
        || line.contains("#[verifier::allow")
        || line.contains("#[verus::external_body")
    {
        return true;
    }
    ["assume", "admit"].into_iter().any(|keyword| {
        line.match_indices(keyword).any(|(index, _)| {
            let before = line[..index].chars().next_back();
            let after_keyword = index + keyword.len();
            let after = line[after_keyword..].chars().next();
            let identifier_char = |character: Option<char>| {
                character.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            };
            if identifier_char(before) || identifier_char(after) {
                return false;
            }
            line[after_keyword..].trim_start().starts_with('(')
        })
    })
}

pub fn audit_source(args: AuditSourceArgs) -> ToolResult<()> {
    let directory = args.source_dir.unwrap_or_else(formal_dir);
    let manifest = directory.join("supported-rules.json");
    let verify_script = fs::read_to_string(directory.join("verify.sh"))?.replace("\\\n", " ");
    let mut sources = walkdir::WalkDir::new(&directory)
        .into_iter()
        .map(|entry| entry.map(|entry| entry.into_path()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .collect::<Vec<_>>();
    sources.sort();
    let mut failures = Vec::new();
    for path in sources {
        let relative_path = path
            .strip_prefix(&directory)?
            .to_string_lossy()
            .replace('\\', "/");
        let source_argument = format!("$(dirname \"$0\")/{relative_path}");
        let verified = verify_script.lines().any(|line| {
            let line = line.trim_start();
            !line.starts_with('#')
                && line.contains("run_check \"$VERUS_BIN\"")
                && line.contains("--no-cheating")
                && line.contains(&source_argument)
        });
        if !verified {
            failures.push(format!(
                "{relative_path}: missing strict Verus verification in verify.sh"
            ));
        }
        let contents = fs::read_to_string(&path)?;
        for (line_number, line) in contents.lines().enumerate() {
            if contains_unchecked_proof_escape(line) {
                failures.push(format!(
                    "{}:{}: unchecked proof escape hatch",
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or_default(),
                    line_number + 1
                ));
            }
        }
    }
    if !failures.is_empty() {
        return Err(failures.join("\n").into());
    }
    if !manifest.is_file() {
        return Err("supported-rules.json is missing".into());
    }
    let _: Value = serde_json::from_slice(&fs::read(manifest)?)?;
    Ok(())
}

fn run_wire(binary: &Path, payload: &[u8], expected: &[u8]) -> ToolResult<()> {
    let output = run_capture(
        Command::new(binary).arg("--wire-v1"),
        Some(payload),
        Duration::from_secs(10),
    )?;
    if !output.status.success() || output.stdout != expected {
        return Err(format!(
            "wire response mismatch: status={}, stdout={:?}, expected={:?}, stderr={:?}",
            output.status, output.stdout, expected, output.stderr
        )
        .into());
    }
    Ok(())
}

pub fn runtime_check(args: RuntimeCheckArgs) -> ToolResult<()> {
    let verus = args.verus.canonicalize()?;
    let source = args.source.canonicalize()?;
    let verus_threads = match std::env::var("VERUS_NUM_THREADS") {
        Ok(value) => match value.parse::<usize>() {
            Ok(threads) if threads > 0 => threads,
            _ => {
                return Err(
                    format!("VERUS_NUM_THREADS must be a positive integer, got {value:?}").into(),
                );
            }
        },
        Err(_) => available_thread_count(),
    }
    .to_string();
    let scratch = tempfile::tempdir()?;
    let binary = scratch.path().join("first-order-core");
    let reference = scratch.path().join("first-order-core.reference");
    for pass in 0..2 {
        let output = run_capture(
            Command::new(&verus)
                .args([
                    "--no-cheating",
                    "--triggers-mode",
                    "silent",
                    "--rlimit",
                    CORE_SMT_RLIMIT,
                ])
                .arg("--num-threads")
                .arg(&verus_threads)
                .arg("--compile")
                .arg(&source)
                .arg("-o")
                .arg(&binary),
            None,
            Duration::from_secs(300),
        )?;
        if !output.status.success() {
            return Err(format!(
                "Verus runtime compilation failed:\n{}",
                output_text(&output)
            )
            .into());
        }
        if pass == 0 {
            fs::copy(&binary, &reference)?;
        } else if fs::read(&reference)? != fs::read(&binary)? {
            return Err("verified runtime artifact changed between identical builds".into());
        }
    }
    let digest = hash_file(&binary)?;
    println!("verified_runtime_sha256={digest}");
    write_runtime_evidence(RuntimeEvidenceArgs {
        root: workspace_root(),
        binary: binary.clone(),
        verus: verus.clone(),
        manifest: args.manifest,
    })?;
    let runtime = run_capture(&mut Command::new(&binary), None, Duration::from_secs(30))?;
    if !runtime.status.success() {
        return Err(format!(
            "verified runtime regression failed:\n{}",
            output_text(&runtime)
        )
        .into());
    }

    let request = b"1 2 100000 3 2 2 1 1 0 9 1 0 0 9 0 1 1 0 9 0 0 1 1 0 0 9 0 0 2 0 2 2 0 1 0 0";
    let certified = b"MRS_VERUS 1 CertifiedIR\n";
    let unknown = b"MRS_VERUS 1 Unknown\n";
    run_wire(&binary, request, certified)?;
    let malformed = [
        format!("{} 0", String::from_utf8_lossy(request)),
        String::from_utf8_lossy(request).replacen("1 2", "2 2", 1),
        String::from_utf8_lossy(request).replacen("3 2 2", "513 2 2", 1),
        "1 1 100000 1 2".to_owned(),
        "1 99 10".to_owned(),
        "-1 0 0".to_owned(),
        "1 0 0 extra".to_owned(),
    ];
    for payload in malformed {
        run_wire(&binary, payload.as_bytes(), unknown)?;
    }
    let tokens = String::from_utf8_lossy(request)
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    for end in 0..tokens.len() {
        run_wire(&binary, tokens[..end].join(" ").as_bytes(), unknown)?;
    }
    for payload in [
        b"1 0 0 \xff".as_slice(),
        b"1 0 0 +1".as_slice(),
        b"1 0 0 18446744073709551616".as_slice(),
    ] {
        run_wire(&binary, payload, unknown)?;
    }
    run_wire(&binary, &vec![b'0'; 4 * 1024 * 1024 + 1], unknown)?;

    let structural =
        b"1 2 100000 3 2 2 1 1 0 9 1 0 0 9 1 1 1 0 9 0 0 2 1 0 0 9 0 0 3 0 2 2 0 1 0 0";
    run_wire(&binary, structural, certified)?;
    let structural_text = String::from_utf8_lossy(structural);
    for (old, new) in [
        ("1 2 100000", "2 2 100000"),
        ("1 2 100000", "1 99 100000"),
        ("1 2 100000", "1 2 10000001"),
        ("3 2 2", "513 2 2"),
        ("3 2 2 1 1 0 9", "3 2 2 1 2 0 9"),
        ("1 1 0 9", "1 9 0 9"),
    ] {
        let changed = structural_text.replacen(old, new, 1);
        if changed == structural_text {
            return Err(format!("runtime wire mutation anchor missing: {old}").into());
        }
        run_wire(&binary, changed.as_bytes(), unknown)?;
    }
    run_wire(
        &binary,
        format!("{} 0", String::from_utf8_lossy(structural)).as_bytes(),
        unknown,
    )?;

    if std::env::var("MRS_VERUS_BRIDGE_TESTS").as_deref() == Ok("1") {
        println!("formal_bridge_tests=enabled");
        let root = workspace_root();
        let bridge = run_capture(
            Command::new("cargo")
                .args([
                    "test",
                    "-p",
                    "mrs-proof-kernel",
                    "--test",
                    "verus_bridge",
                    "--",
                    "--include-ignored",
                ])
                .current_dir(&root)
                .env("MRS_VERUS_TEST_BINARY", &binary)
                .env("MRS_VERUS_TEST_SHA256", &digest),
            None,
            Duration::from_secs(300),
        )?;
        if !bridge.status.success() {
            return Err(
                format!("Verus bridge regression failed:\n{}", output_text(&bridge)).into(),
            );
        }
        println!("mrs_proof_kernel_verus_bridge_tests=passed");
        let loaded_job_bridge = run_capture(
            Command::new("cargo")
                .args([
                    "test",
                    "-p",
                    "mrs-proover",
                    "--test",
                    "verus_bridge",
                    "--",
                    "--include-ignored",
                ])
                .current_dir(&root)
                .env("MRS_VERUS_TEST_BINARY", &binary)
                .env("MRS_VERUS_TEST_SHA256", &digest),
            None,
            Duration::from_secs(300),
        )?;
        if !loaded_job_bridge.status.success() {
            return Err(format!(
                "ProoVer loaded-job Verus bridge regression failed:\n{}",
                output_text(&loaded_job_bridge)
            )
            .into());
        }
        println!("mrs_proover_loaded_job_verus_bridge_tests=passed");
        let proof = source
            .parent()
            .ok_or("formal source has no parent directory")?
            .join("fixtures/superposition-refutation-proof.p");
        for (mode, sha, expected) in [
            ("--verus-shadow", digest.as_str(), "VerifiedGood"),
            ("--verus-gate", digest.as_str(), "VerifiedGood"),
            (
                "--verus-gate",
                "0000000000000000000000000000000000000000000000000000000000000000",
                "Unknown",
            ),
        ] {
            let cli = run_capture(
                Command::new("cargo")
                    .args([
                        "run",
                        "-p",
                        "mrs-proover",
                        "--bin",
                        "mrs-proover",
                        "--",
                        mode,
                    ])
                    .arg(&binary)
                    .args(["--verus-sha256", sha])
                    .arg(&proof)
                    .current_dir(&root),
                None,
                Duration::from_secs(300),
            )?;
            if !cli.status.success() || !String::from_utf8_lossy(&cli.stdout).contains(expected) {
                return Err(format!("ProoVer Verus bridge failed: {}", output_text(&cli)).into());
            }
            if sha == digest.as_str()
                && !String::from_utf8_lossy(&cli.stderr)
                    .contains("\"checker_status\":\"verified_decoded_ir_not_end_to_end_tptp\"")
            {
                return Err(format!(
                    "ProoVer Verus report omitted the support manifest: {}",
                    output_text(&cli)
                )
                .into());
            }
        }
        println!("mrs_proover_verus_cli_bridge_tests=passed");
    }
    println!("reproducible verified runtime and DAG regressions passed");
    Ok(())
}

#[derive(Debug, Deserialize)]
struct VerifierMutation {
    name: String,
    anchor: String,
    replacement: String,
    /// Definition-level changes are checked at a semantic regression caller,
    /// rather than verifying only a spec definition that has no postcondition.
    #[serde(default)]
    verify_root: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RuntimeEdit {
    anchor: String,
    replacement: String,
}

#[derive(Debug, Deserialize)]
struct RuntimeMutation {
    name: String,
    source_file: String,
    binary_name: String,
    edits: Vec<RuntimeEdit>,
    expected_failure: Option<String>,
    wire: bool,
    no_cheating: bool,
    compile_failure_all: Option<Vec<String>>,
    compile_failure_any: Option<Vec<String>>,
    timeout_compile_s: u64,
    timeout_run_s: u64,
    #[serde(default)]
    compile_smt_rlimit: Option<u32>,
}

fn runtime_mutation_smt_rlimit(case: &RuntimeMutation) -> ToolResult<String> {
    let rlimit = case.compile_smt_rlimit.unwrap_or(30);
    if !(1..=MAX_RUNTIME_MUTATION_SMT_RLIMIT).contains(&rlimit) {
        return Err(format!(
            "{} compile_smt_rlimit must be in 1..={MAX_RUNTIME_MUTATION_SMT_RLIMIT}",
            case.name
        )
        .into());
    }
    Ok(rlimit.to_string())
}

fn replace_one(source: &str, anchor: &str, replacement: &str, label: &str) -> ToolResult<String> {
    let count = source.match_indices(anchor).count();
    if count != 1 {
        return Err(format!("{label}: expected exactly one mutation anchor, found {count}").into());
    }
    Ok(source.replacen(anchor, replacement, 1))
}

fn enclosing_function_name(source: &str, position: usize) -> ToolResult<String> {
    let prefix = source
        .get(..position)
        .ok_or("mutation anchor is not on a UTF-8 boundary")?;
    let mut enclosing = None;
    for line in prefix.lines() {
        if let Some(name) = declared_function_name(line) {
            enclosing = Some(name.to_owned());
        }
    }
    enclosing.ok_or_else(|| format!("no enclosing function for mutation at byte {position}").into())
}

fn declared_function_name(line: &str) -> Option<&str> {
    let tokens: Vec<_> = line.split_whitespace().collect();
    let fn_index = tokens.iter().position(|token| *token == "fn")?;
    if !tokens[..fn_index].iter().all(|token| {
        matches!(
            *token,
            "pub"
                | "proof"
                | "spec"
                | "open"
                | "closed"
                | "broadcast"
                | "tracked"
                | "unsafe"
                | "async"
        ) || token.starts_with("pub(")
    }) {
        return None;
    }
    let declaration = *tokens.get(fn_index + 1)?;
    let name = declaration
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .next()?;
    (!name.is_empty()).then_some(name)
}

fn verifier_mutation_root(
    mutation: &VerifierMutation,
    source: &str,
    position: usize,
) -> ToolResult<String> {
    if let Some(root) = &mutation.verify_root {
        if !source
            .lines()
            .filter_map(declared_function_name)
            .any(|name| name == root)
        {
            return Err(format!(
                "{}: unknown explicit verification root {root}",
                mutation.name
            )
            .into());
        }
        Ok(root.clone())
    } else {
        enclosing_function_name(source, position)
    }
}

fn run_runtime_mutation(
    verus: &Path,
    original: &str,
    temp: &Path,
    case: &RuntimeMutation,
    compile_timeout_override: Option<Duration>,
) -> ToolResult<()> {
    let compile_timeout =
        compile_timeout_override.unwrap_or(Duration::from_secs(case.timeout_compile_s));
    let smt_rlimit = runtime_mutation_smt_rlimit(case)?;
    let mut mutated = original.to_owned();
    for edit in &case.edits {
        mutated = replace_one(&mutated, &edit.anchor, &edit.replacement, &case.name)?;
    }
    let source_path = temp.join(&case.source_file);
    let binary_path = temp.join(&case.binary_name);
    fs::write(&source_path, mutated)?;

    if case.compile_failure_all.is_some() || case.compile_failure_any.is_some() {
        let first_edit = case.edits.first().ok_or("runtime mutation has no edits")?;
        let anchor_position = original
            .find(&first_edit.anchor)
            .ok_or("runtime mutation anchor is missing")?;
        let function = enclosing_function_name(original, anchor_position)?;
        let mut command = Command::new(verus);
        // These compile-failure probes use --verify-root, which current Verus
        // releases reject when combined with --no-cheating. The base module is
        // still checked with --no-cheating by verify.sh.
        if case.no_cheating {
            command.arg("--no-cheating");
        }
        command
            .args(["--triggers-mode", "silent", "--rlimit"])
            .arg(&smt_rlimit)
            .args(["--verify-root", "--verify-function"])
            .arg(function)
            .arg(&source_path);
        let output = run_capture(&mut command, None, compile_timeout)?;
        let text = output_text(&output);
        let expected = case
            .compile_failure_all
            .as_ref()
            .is_some_and(|needles| needles.iter().all(|needle| text.contains(needle)))
            || case
                .compile_failure_any
                .as_ref()
                .is_some_and(|needles| needles.iter().any(|needle| text.contains(needle)));
        if !output.status.success() && expected {
            println!("mutation rejected at compile: {}", case.name);
            return Ok(());
        }
        return Err(format!(
            "{} compile-failure mutant did not fail for the expected reason:\n{text}",
            case.name
        )
        .into());
    }

    let mut command = Command::new(verus);
    if case.no_cheating {
        command.arg("--no-cheating");
    }
    // Runtime mutants must verify before their executable behavior is tested.
    // Give those positive compile cases enough SMT budget that a solver rlimit
    // is not mistaken for a mutation caught by the verifier.
    command
        .args(["--triggers-mode", "silent", "--rlimit"])
        .arg(&smt_rlimit)
        .args(["--num-threads", "1", "--compile"])
        .arg(&source_path)
        .arg("-o")
        .arg(&binary_path);
    let compile = run_capture(&mut command, None, compile_timeout)?;
    let compile_text = output_text(&compile);
    if !compile.status.success() {
        return Err(format!(
            "{} mutant failed to compile unexpectedly:\n{compile_text}",
            case.name
        )
        .into());
    }

    let mut command = Command::new(&binary_path);
    if case.wire {
        command.arg("--wire-v1");
        let result = run_capture(
            &mut command,
            Some(b"1 0\xff0"),
            Duration::from_secs(case.timeout_run_s),
        )?;
        if !result.status.success() || result.stdout != b"MRS_VERUS 1 Unknown\n" {
            return Err(format!(
                "{} tokenizer mutation was not rejected by the wire decoder",
                case.name
            )
            .into());
        }
    } else {
        let result = run_capture(&mut command, None, Duration::from_secs(case.timeout_run_s))?;
        let output = output_text(&result);
        if result.status.success() {
            return Err(format!("runtime accepted mutation: {}", case.name).into());
        }
        if let Some(expected) = &case.expected_failure
            && !output.contains(expected)
        {
            return Err(format!(
                "{} mutation failed for an unexpected reason; expected {expected:?}:\n{output}",
                case.name
            )
            .into());
        }
    }
    println!("runtime mutation rejected: {}", case.name);
    Ok(())
}

pub fn mutation_check(args: MutationCheckArgs) -> ToolResult<()> {
    let compile_timeout_override = mutation_compile_timeout(
        std::env::var("VERUS_MUTATION_COMPILE_SECONDS")
            .ok()
            .as_deref(),
    )?;
    if let Some(timeout) = compile_timeout_override {
        println!("runtime_mutation_compile_seconds={}", timeout.as_secs());
    }
    let verus = args.verus.canonicalize()?;
    let source_path = args.source.canonicalize()?;
    let source = fs::read_to_string(&source_path)?;
    let verifier_mutations: Vec<VerifierMutation> = serde_json::from_str(VERIFIER_MUTATIONS)?;
    let runtime_mutations: Vec<RuntimeMutation> = serde_json::from_str(RUNTIME_MUTATIONS)?;
    if verifier_mutations.len() != 69 || runtime_mutations.len() != 55 {
        return Err(format!(
            "mutation inventory changed: verifier-negative={}, compiled-runtime={}",
            verifier_mutations.len(),
            runtime_mutations.len()
        )
        .into());
    }
    for case in &runtime_mutations {
        let rlimit = runtime_mutation_smt_rlimit(case)?;
        if case.compile_smt_rlimit.is_some() {
            println!("runtime_mutation_smt_rlimit={} case={}", rlimit, case.name);
        }
    }
    let temp = tempfile::tempdir()?;
    let probe = temp.path().join("cheating_probe.rs");
    fs::write(
        &probe,
        "use vstd::prelude::*;\nverus! { proof fn cheating_probe() { assume(false); } }\nfn main() {}\n",
    )?;
    let valid_probe = run_capture(
        Command::new(&verus).arg(&probe),
        None,
        Duration::from_secs(60),
    )?;
    if !valid_probe.status.success() {
        return Err(format!(
            "valid assumption probe did not verify:\n{}",
            output_text(&valid_probe)
        )
        .into());
    }
    let strict_probe = run_capture(
        Command::new(&verus)
            .args(["--no-cheating", "--triggers-mode", "silent"])
            .arg(&probe),
        None,
        Duration::from_secs(60),
    )?;
    if strict_probe.status.success() {
        return Err("Verus --no-cheating accepted an assumption probe".into());
    }
    println!("mutation rejected: Verus --no-cheating rejects a valid assumption probe");

    let workers = std::env::var("VERUS_MUTATION_WORKERS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|workers| *workers > 0)
        .unwrap_or_else(available_thread_count);
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()?;
    let results = pool.install(|| {
        verifier_mutations
            .par_iter()
            .enumerate()
            .map(|(index, mutation)| {
                let mutated = replace_one(
                    &source,
                    &mutation.anchor,
                    &mutation.replacement,
                    &mutation.name,
                )
                .map_err(|error| error.to_string())?;
                let anchor_position = source
                    .find(&mutation.anchor)
                    .ok_or_else(|| format!("{}: mutation anchor disappeared", mutation.name))?;
                let function = verifier_mutation_root(mutation, &source, anchor_position)
                    .map_err(|error| error.to_string())?;
                let path = temp
                    .path()
                    .join(format!("first_order_core_mutated_{index}.rs"));
                fs::write(&path, mutated).map_err(|error| error.to_string())?;
                let output = run_capture(
                    Command::new(&verus)
                        .args([
                            "--triggers-mode",
                            "silent",
                            "--num-threads",
                            "1",
                            "--verify-root",
                            "--verify-function",
                        ])
                        .arg(function)
                        .arg(&path),
                    None,
                    Duration::from_secs(300),
                )
                .map_err(|error| error.to_string())?;
                if output.status.success() {
                    return Err(format!("Verus accepted mutation: {}", mutation.name));
                }
                Ok::<_, String>(mutation.name.clone())
            })
            .collect::<Vec<_>>()
    });
    for result in results {
        println!(
            "mutation rejected: {}",
            result.map_err(|error| -> Box<dyn Error> { error.into() })?
        );
    }
    let runtime_results = pool.install(|| {
        runtime_mutations
            .par_iter()
            .map(|case| {
                run_runtime_mutation(&verus, &source, temp.path(), case, compile_timeout_override)
                    .map_err(|error| format!("{}: {error}", case.name))
            })
            .collect::<Vec<_>>()
    });
    for result in runtime_results {
        result.map_err(|error| -> Box<dyn Error> { error.into() })?;
    }
    println!("mutation gate passed: verifier_negative=69 compiled_runtime=55");
    Ok(())
}

fn mutation_compile_timeout(value: Option<&str>) -> ToolResult<Option<Duration>> {
    value
        .map(|value| {
            let seconds = value
                .parse::<u64>()
                .ok()
                .filter(|n| (1..=3600).contains(n))
                .ok_or("VERUS_MUTATION_COMPILE_SECONDS must be in 1..=3600")?;
            Ok(Duration::from_secs(seconds))
        })
        .transpose()
}

pub fn write_runtime_evidence(args: RuntimeEvidenceArgs) -> ToolResult<()> {
    let root = args.root.canonicalize()?;
    let binary = args.binary.canonicalize()?;
    let verus = args.verus.canonicalize()?;
    let formal = root.join("formal/superposition-checker");
    let core = formal.join("first_order_core.rs");
    let toolchain_path = args
        .manifest
        .unwrap_or_else(|| formal.join("verus-toolchain.json"));
    let rules_path = formal.join("supported-rules.json");
    let toolchain: Value = serde_json::from_slice(&fs::read(&toolchain_path)?)?;
    let pin: VerusToolchainPin = serde_json::from_value(toolchain.clone())?;
    let (verus_identity, verus_version_output) = inspect_verus(&verus, &pin)?;
    let (supported_rules, supported_rules_json, supported_rules_sha256) =
        load_supported_rules(&rules_path)?;
    let commit = Command::new("git")
        .args([
            "-C",
            root.to_str().ok_or("workspace path is not UTF-8")?,
            "rev-parse",
            "HEAD",
        ])
        .output()?;
    if !commit.status.success() {
        return Err("git rev-parse HEAD failed".into());
    }
    let dirty = Command::new("git")
        .args([
            "-C",
            root.to_str().ok_or("workspace path is not UTF-8")?,
            "status",
            "--porcelain",
            "--",
            "formal/superposition-checker",
        ])
        .output()?;
    let evidence = json!({
        "protocol_version": 1,
        "source_commit": String::from_utf8_lossy(&commit.stdout).trim(),
        "source_dirty": !dirty.stdout.is_empty(),
        "core_sha256": hash_file(&core)?,
        "artifact_sha256": hash_file(&binary)?,
        "verus_binary_sha256": hash_file(&verus)?,
        "verus_version": verus_identity.version,
        "effective_rust_toolchain": verus_identity.rust_toolchain,
        "verus_version_output": verus_version_output.trim(),
        "toolchain": toolchain,
        "supported_rules": supported_rules,
        "supported_rules_json": supported_rules_json,
        "supported_rules_sha256": supported_rules_sha256,
        "verified_build_flags": [
            "--no-cheating",
            "--triggers-mode",
            "silent",
            "--rlimit",
            CORE_SMT_RLIMIT,
            "--compile"
        ],
        "verified_components": VERIFIED_RUNTIME_COMPONENTS,
        "unverified_boundary": UNVERIFIED_RUNTIME_BOUNDARY,
    });
    let mut sidecar = OsString::from(binary.as_os_str());
    sidecar.push(".json");
    fs::write(
        PathBuf::from(sidecar),
        format!("{}\n", serde_json::to_string_pretty(&evidence)?),
    )?;
    Ok(())
}

pub fn check_verus_version(args: VerusCheckVersionArgs) -> ToolResult<()> {
    let pin: VerusToolchainPin = serde_json::from_slice(&fs::read(&args.manifest)?)?;
    let verus = args.verus.canonicalize()?;
    let (identity, _) = inspect_verus(&verus, &pin)?;
    println!("verus_version={}", identity.version);
    println!("effective_rust_toolchain={}", identity.rust_toolchain);
    println!("verus_binary_sha256={}", hash_file(&verus)?);
    Ok(())
}

/// Print the binary-asset URL for a Verus release pin.
///
/// GitHub release tags containing `/` must be encoded as one path component
/// (`release%2F...`) in the download URL. The human-readable manifest retains
/// the real tag; URL encoding belongs at this transport boundary.
pub fn verus_release_url(args: VerusReleaseUrlArgs) -> ToolResult<String> {
    let pin: VerusReleasePin = serde_json::from_slice(&fs::read(args.manifest)?)?;
    if pin.release_tag.is_empty() || pin.linux_x86_64_asset.is_empty() {
        return Err("Verus release tag and Linux asset must be nonempty".into());
    }
    Ok(github_release_asset_url(
        &pin.release_tag,
        &pin.linux_x86_64_asset,
    ))
}

pub fn select_verus_release(args: VerusReleaseSelectArgs) -> ToolResult<()> {
    let releases: Vec<GitHubRelease> = serde_json::from_slice(&fs::read(args.releases)?)?;
    let selection = select_usable_rolling_release(&releases)?;
    println!("{}", serde_json::to_string_pretty(&selection)?);
    Ok(())
}

pub fn write_verus_release_manifest(args: VerusReleaseManifestArgs) -> ToolResult<()> {
    let selection: VerusReleaseSelection = serde_json::from_slice(&fs::read(args.selection)?)?;
    let rust_toolchain = rustup_toolchain_from_release(&fs::read_to_string(args.rust_toolchain)?)?;
    let manifest = VerusReleaseManifest {
        verus: selection.verus,
        release_tag: selection.release_tag,
        release_commit: selection.release_commit,
        rust_toolchain,
        linux_x86_64_asset: selection.linux_x86_64_asset,
        linux_x86_64_sha256: selection.linux_x86_64_sha256,
    };
    fs::write(
        args.output,
        format!("{}\n", serde_json::to_string_pretty(&manifest)?),
    )?;
    Ok(())
}

fn select_usable_rolling_release(releases: &[GitHubRelease]) -> ToolResult<VerusReleaseSelection> {
    let mut latest: Option<(String, VerusReleaseSelection)> = None;
    for release in releases {
        if release.draft {
            continue;
        }
        let Some(version) = release.tag_name.strip_prefix("release/rolling/") else {
            continue;
        };
        if !safe_release_version(version) {
            continue;
        }
        let asset_name = format!("verus-{version}-x86-linux.zip");
        let Some(asset) = release.assets.iter().find(|asset| asset.name == asset_name) else {
            continue;
        };
        let Some(sha256) = parse_release_sha256(asset.digest.as_deref().unwrap_or_default()) else {
            continue;
        };
        let Some(published_at) = release
            .published_at
            .as_ref()
            .filter(|published_at| !published_at.is_empty())
        else {
            continue;
        };

        // GitHub returns release timestamps in UTC RFC 3339 form, which sorts
        // chronologically as text and avoids depending on another date crate.
        if latest
            .as_ref()
            .is_some_and(|(latest_published_at, _)| published_at <= latest_published_at)
        {
            continue;
        }
        let release_commit = release
            .target_commitish
            .as_deref()
            .filter(|commit| is_full_commit_hash(commit))
            .map(str::to_ascii_lowercase);
        latest = Some((
            published_at.clone(),
            VerusReleaseSelection {
                verus: version.to_owned(),
                release_tag: release.tag_name.clone(),
                release_commit,
                linux_x86_64_asset: asset_name,
                linux_x86_64_sha256: sha256,
            },
        ));
    }
    latest.map(|(_, selection)| selection).ok_or_else(|| {
        "no published Verus rolling release has a Linux x86_64 archive with a GitHub SHA-256 digest"
            .into()
    })
}

fn safe_release_version(version: &str) -> bool {
    version
        .as_bytes()
        .first()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-'))
}

fn parse_release_sha256(digest: &str) -> Option<String> {
    let hash = digest.strip_prefix("sha256:")?;
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(hash.to_ascii_lowercase())
}

fn is_full_commit_hash(commit: &str) -> bool {
    commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn rustup_toolchain_from_release(contents: &str) -> ToolResult<String> {
    let mut in_toolchain_section = false;
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_toolchain_section = line == "[toolchain]";
            continue;
        }
        if !in_toolchain_section {
            continue;
        }
        let Some((key, raw_value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "channel" {
            continue;
        }
        let raw_value = raw_value.trim();
        let Some(quote) = raw_value.chars().next() else {
            return Err("release rust-toolchain.toml channel must be a quoted string".into());
        };
        if !matches!(quote, '\'' | '"') {
            return Err("release rust-toolchain.toml channel must be a quoted string".into());
        }
        let Some(value) = raw_value.strip_prefix(quote) else {
            return Err("invalid release rust-toolchain.toml channel string".into());
        };
        let Some(end) = value.find(quote) else {
            return Err("unterminated release rust-toolchain.toml channel string".into());
        };
        let channel = &value[..end];
        let trailing = value[end + quote.len_utf8()..].trim();
        if !trailing.is_empty() && !trailing.starts_with('#') {
            return Err("unexpected text after release rust-toolchain.toml channel".into());
        }
        if channel.is_empty()
            || !channel.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'+' | b'-')
            })
        {
            return Err("release rust-toolchain.toml has an invalid channel".into());
        }
        let target = "-x86_64-unknown-linux-gnu";
        return Ok(if channel.ends_with(target) {
            channel.to_owned()
        } else {
            format!("{channel}{target}")
        });
    }
    Err("release rust-toolchain.toml is missing [toolchain].channel".into())
}

fn github_release_asset_url(tag: &str, asset: &str) -> String {
    format!(
        "https://github.com/verus-lang/verus/releases/download/{}/{}",
        encode_url_path_component(tag),
        encode_url_path_component(asset),
    )
}

fn encode_url_path_component(value: &str) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(byte as char);
        } else {
            write!(encoded, "%{byte:02X}").expect("writing to String cannot fail");
        }
    }
    encoded
}

fn inspect_verus(verus: &Path, pin: &VerusToolchainPin) -> ToolResult<(VerusIdentity, String)> {
    let output = run_capture(
        Command::new(verus).arg("--version"),
        None,
        Duration::from_secs(30),
    )?;
    let text = output_text(&output);
    if !output.status.success() {
        return Err(format!("Verus --version failed:\n{text}").into());
    }
    let identity = validate_verus_identity(&text, pin)?;
    Ok((identity, text))
}

fn validate_verus_identity(output: &str, pin: &VerusToolchainPin) -> ToolResult<VerusIdentity> {
    let identity = parse_verus_identity(output)?;
    if identity.version != pin.verus {
        return Err(format!(
            "Verus version mismatch: expected {}, found {}",
            pin.verus, identity.version
        )
        .into());
    }
    if identity.rust_toolchain != pin.rust_toolchain {
        return Err(format!(
            "Verus Rust toolchain mismatch: expected {}, found {}",
            pin.rust_toolchain, identity.rust_toolchain
        )
        .into());
    }
    Ok(identity)
}

fn parse_verus_identity(output: &str) -> ToolResult<VerusIdentity> {
    let version = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("Version:"))
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or("could not determine Verus version")?;
    let rust_toolchain = effective_toolchain(output)?;
    Ok(VerusIdentity {
        version: version.to_owned(),
        rust_toolchain: rust_toolchain.to_owned(),
    })
}

pub fn validate_json(path: &Path) -> ToolResult<()> {
    let _: Value = serde_json::from_slice(&fs::read(path)?)?;
    Ok(())
}

pub fn pin_field(path: &Path, field: &str) -> ToolResult<String> {
    let value: Value = serde_json::from_slice(&fs::read(path)?)?;
    value
        .get(field)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("manifest field {field:?} is missing or not a string").into())
}

pub fn effective_toolchain(version_output: &str) -> ToolResult<&str> {
    version_output
        .split_once("Toolchain:")
        .map(|(_, rest)| rest.split_whitespace().next().unwrap_or_default())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "could not determine Verus effective toolchain".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn mutation_roots_handle_generic_declarations_and_semantic_callers() {
        let source = "spec fn definition<D>() -> bool { false }\nproof fn semantic_caller() { assert(false); }";
        let position = source.find("false").unwrap();
        let mut mutation = VerifierMutation {
            name: "carrier".into(),
            anchor: "false".into(),
            replacement: "true".into(),
            verify_root: None,
        };
        assert_eq!(
            verifier_mutation_root(&mutation, source, position).unwrap(),
            "definition"
        );
        mutation.verify_root = Some("semantic_caller".into());
        assert_eq!(
            verifier_mutation_root(&mutation, source, position).unwrap(),
            "semantic_caller"
        );
        mutation.verify_root = Some("missing".into());
        assert!(verifier_mutation_root(&mutation, source, position).is_err());
        assert_eq!(
            declared_function_name("pub proof fn theorem<D>("),
            Some("theorem")
        );
        assert_eq!(declared_function_name("// proof fn bogus("), None);
    }

    #[test]
    fn mutation_compile_override_is_bounded_and_never_an_unbounded_fallback() {
        assert_eq!(mutation_compile_timeout(None).unwrap(), None);
        assert_eq!(
            mutation_compile_timeout(Some("900")).unwrap(),
            Some(Duration::from_secs(900))
        );
        for value in ["0", "3601", "unbounded", "bad"] {
            assert!(mutation_compile_timeout(Some(value)).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn timed_out_formal_commands_do_not_leave_descendants_running() {
        let directory = tempfile::tempdir().unwrap();
        let started = directory.path().join("started");
        let escaped = directory.path().join("escaped");
        let mut command = Command::new("sh");
        command
            .args([
                "-c",
                "touch \"$STARTED\"; (sleep 0.75; touch \"$ESCAPED\") & wait",
            ])
            .env("STARTED", &started)
            .env("ESCAPED", &escaped);
        assert!(run_capture(&mut command, None, Duration::from_millis(250)).is_err());
        assert!(
            started.exists(),
            "the subprocess must have entered its fixture"
        );
        std::thread::sleep(Duration::from_secs(1));
        assert!(
            !escaped.exists(),
            "a timed-out verifier descendant escaped cleanup"
        );
    }

    #[test]
    fn source_audit_matches_calls_not_identifiers_or_comments() {
        assert!(contains_unchecked_proof_escape("assume(false);"));
        assert!(contains_unchecked_proof_escape("    admit (false);"));
        assert!(contains_unchecked_proof_escape(
            "#[verifier::external_body]"
        ));
        assert!(!contains_unchecked_proof_escape("assumption(false);"));
        assert!(!contains_unchecked_proof_escape("// assume(false)"));
    }

    #[test]
    fn verus_runtime_evidence_matches_the_pinned_verifier_and_toolchain() {
        let pin = VerusToolchainPin {
            verus: "0.2026.11.21.cc615f2".into(),
            rust_toolchain: "1.100.0-x86_64-unknown-linux-gnu".into(),
        };
        let output = "Verus\n  Version: 0.2026.11.21.cc615f2\n  Profile: release\n  Toolchain: 1.100.0-x86_64-unknown-linux-gnu (overridden by environment variable RUSTUP_TOOLCHAIN)\n";
        let identity = validate_verus_identity(output, &pin).unwrap();
        assert_eq!(identity.version, pin.verus);
        assert_eq!(identity.rust_toolchain, pin.rust_toolchain);

        let wrong_version = output.replace("0.2026.11.21.cc615f2", "0.2026.11.19.other");
        assert!(
            validate_verus_identity(&wrong_version, &pin)
                .unwrap_err()
                .to_string()
                .contains("Verus version mismatch")
        );
        let wrong_toolchain = output.replace("1.100.0-x86_64", "1.99.1-x86_64");
        assert!(
            validate_verus_identity(&wrong_toolchain, &pin)
                .unwrap_err()
                .to_string()
                .contains("Verus Rust toolchain mismatch")
        );
        assert!(parse_verus_identity("Verus\n  Profile: release\n").is_err());
    }

    #[test]
    fn github_release_download_url_encodes_tag_slashes_as_one_component() {
        assert_eq!(
            github_release_asset_url(
                "release/rolling/0.2026.11.21.cc615f2",
                "verus-0.2026.11.21.cc615f2-x86-linux.zip",
            ),
            "https://github.com/verus-lang/verus/releases/download/release%2Frolling%2F0.2026.11.21.cc615f2/verus-0.2026.11.21.cc615f2-x86-linux.zip",
        );
        assert_eq!(encode_url_path_component("a/b c%"), "a%2Fb%20c%25",);
    }

    #[test]
    fn release_url_comes_from_the_pinned_manifest() {
        let directory = tempfile::tempdir().unwrap();
        let manifest = directory.path().join("verus-toolchain.json");
        fs::write(
            &manifest,
            r#"{"release_tag":"release/rolling/0.2026.11.21.cc615f2","linux_x86_64_asset":"verus-0.2026.11.21.cc615f2-x86-linux.zip"}"#,
        ).unwrap();
        assert_eq!(
            verus_release_url(VerusReleaseUrlArgs { manifest }).unwrap(),
            github_release_asset_url(
                "release/rolling/0.2026.11.21.cc615f2",
                "verus-0.2026.11.21.cc615f2-x86-linux.zip",
            ),
        );
    }

    #[test]
    fn rolling_release_selection_skips_unusable_and_nonrolling_releases() {
        let releases: Vec<GitHubRelease> = serde_json::from_value(serde_json::json!([
            {
                "tag_name": "release/rolling/0.2026.11.23.aaaaaaa",
                "published_at": "2026-11-23T04:00:00Z",
                "draft": false,
                "assets": []
            },
            {
                "tag_name": "release/rolling/0.2026.11.22.bbbbbbb",
                "target_commitish": "B".repeat(40),
                "published_at": "2026-11-22T05:00:00Z",
                "draft": false,
                "assets": [{
                    "name": "verus-0.2026.11.22.bbbbbbb-x86-linux.zip",
                    "digest": null
                }]
            },
            {
                "tag_name": "release/rolling/0.2026.11.22.ccccccc",
                "target_commitish": "C".repeat(40),
                "published_at": "2026-11-22T04:00:00Z",
                "draft": false,
                "assets": [{
                    "name": "verus-0.2026.11.22.ccccccc-x86-linux.zip",
                    "digest": format!("sha256:{}", "a".repeat(64))
                }]
            },
            {
                "tag_name": "release/0.2026.11.24.ddddddd",
                "published_at": "2026-11-24T04:00:00Z",
                "draft": false,
                "assets": [{
                    "name": "verus-0.2026.11.24.ddddddd-x86-linux.zip",
                    "digest": format!("sha256:{}", "b".repeat(64))
                }]
            }
        ]))
        .unwrap();

        let selected = select_usable_rolling_release(&releases).unwrap();

        assert_eq!(selected.verus, "0.2026.11.22.ccccccc");
        assert_eq!(selected.release_tag, "release/rolling/0.2026.11.22.ccccccc");
        assert_eq!(selected.release_commit, Some("c".repeat(40)));
        assert_eq!(selected.linux_x86_64_sha256, "a".repeat(64));
    }

    #[test]
    fn rolling_release_selection_requires_a_published_checksummed_linux_asset() {
        let releases: Vec<GitHubRelease> = serde_json::from_value(serde_json::json!([
            {
                "tag_name": "release/rolling/0.2026.11.23.aaaaaaa",
                "published_at": "2026-11-23T04:00:00Z",
                "draft": false,
                "assets": [{
                    "name": "verus-0.2026.11.23.aaaaaaa-x86-linux.zip",
                    "digest": "sha256:invalid"
                }]
            }
        ]))
        .unwrap();

        assert!(
            select_usable_rolling_release(&releases)
                .unwrap_err()
                .to_string()
                .contains("no published Verus rolling release")
        );
    }

    #[test]
    fn release_rust_toolchain_selects_the_linux_host() {
        assert_eq!(
            rustup_toolchain_from_release(
                "[toolchain]\nchannel = \"1.100.0\"\ncomponents = [\"rustc\"]\n"
            )
            .unwrap(),
            "1.100.0-x86_64-unknown-linux-gnu"
        );
        assert_eq!(
            rustup_toolchain_from_release(
                "[toolchain]\nchannel = '1.100.0-x86_64-unknown-linux-gnu'\n"
            )
            .unwrap(),
            "1.100.0-x86_64-unknown-linux-gnu"
        );
    }

    #[test]
    fn runtime_evidence_distinguishes_verified_wire_decode_from_host_bridge() {
        assert!(VERIFIED_RUNTIME_COMPONENTS.contains(&"wire-v1 structural decoder"));
        assert!(
            VERIFIED_RUNTIME_COMPONENTS
                .contains(&"ASCII decimal wire tokenizer and span correspondence")
        );
        assert!(
            VERIFIED_RUNTIME_COMPONENTS
                .contains(&"standalone bounded CNF lexical tokenizer and span correspondence")
        );
        assert!(
            VERIFIED_RUNTIME_COMPONENTS
                .contains(&"work-metered kind-19 literal-permutation DAG replay")
        );
        assert!(
            !UNVERIFIED_RUNTIME_BOUNDARY
                .iter()
                .any(|boundary| boundary.contains("wire decoder"))
        );
        assert!(
            UNVERIFIED_RUNTIME_BOUNDARY
                .iter()
                .any(|boundary| boundary.contains("permutation-witness discovery"))
        );
        assert!(UNVERIFIED_RUNTIME_BOUNDARY.contains(&"wire request encoding"));
        assert!(UNVERIFIED_RUNTIME_BOUNDARY.contains(&"bounded caller-byte acquisition"));
    }

    #[test]
    fn support_manifest_evidence_hashes_the_exact_json_source() {
        let directory = tempfile::tempdir().unwrap();
        let manifest = directory.path().join("supported-rules.json");
        let contents = b"{\"schema_version\":1,\"rules\":[],\"limits\":{}}\n";
        fs::write(&manifest, contents).unwrap();

        let (parsed, exact_text, sha256) = load_supported_rules(&manifest).unwrap();
        assert_eq!(parsed["schema_version"], 1);
        assert_eq!(exact_text.as_bytes(), contents);
        assert_eq!(sha256, hash_bytes(contents));
    }

    #[test]
    fn source_audit_requires_every_rust_file_in_verify_script() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("supported-rules.json"), "{}").unwrap();
        fs::write(directory.path().join("checked.rs"), "fn checked() {}\n").unwrap();
        fs::create_dir_all(directory.path().join("nested")).unwrap();
        fs::write(
            directory.path().join("nested/unverified.rs"),
            "fn unverified() {}\n",
        )
        .unwrap();
        let verify_script = directory.path().join("verify.sh");
        fs::write(
            &verify_script,
            r#"run_check "$VERUS_BIN" --no-cheating --triggers-mode silent "$(dirname "$0")/checked.rs"
"#,
        )
        .unwrap();
        let args = AuditSourceArgs {
            source_dir: Some(directory.path().to_path_buf()),
        };
        let error = audit_source(args).unwrap_err().to_string();
        assert!(error.contains("nested/unverified.rs"), "{error}");

        fs::write(
            &verify_script,
            r#"run_check "$VERUS_BIN" --no-cheating --triggers-mode silent "$(dirname "$0")/checked.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent \
  "$(dirname "$0")/nested/unverified.rs"
"#,
        )
        .unwrap();
        assert!(
            audit_source(AuditSourceArgs {
                source_dir: Some(directory.path().to_path_buf()),
            })
            .is_ok()
        );
    }

    #[test]
    fn verifier_mutation_inventory_is_unique_and_complete() {
        let mutations: Vec<VerifierMutation> = serde_json::from_str(VERIFIER_MUTATIONS).unwrap();
        assert_eq!(mutations.len(), 69);
        let source = formal_source();
        for mutation in mutations {
            let position = source
                .find(&mutation.anchor)
                .unwrap_or_else(|| panic!("missing verifier-mutation anchor: {}", mutation.name));
            assert!(verifier_mutation_root(&mutation, &source, position).is_ok());
            assert!(
                !enclosing_function_name(&source, position)
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                source.matches(&mutation.anchor).count(),
                1,
                "{}",
                mutation.name
            );
        }
    }

    #[test]
    fn runtime_mutation_inventory_has_unique_anchors() {
        let mutations: Vec<RuntimeMutation> = serde_json::from_str(RUNTIME_MUTATIONS).unwrap();
        assert_eq!(mutations.len(), 55);
        let mut source_files = HashSet::new();
        let mut binary_names = HashSet::new();
        for mutation in &mutations {
            assert!(
                source_files.insert(mutation.source_file.as_str()),
                "duplicate runtime-mutation source file: {}",
                mutation.name
            );
            assert!(
                binary_names.insert(mutation.binary_name.as_str()),
                "duplicate runtime-mutation binary name: {}",
                mutation.name
            );
        }
        let source = formal_source();
        let before_replay = mutations
            .iter()
            .find(|mutation| mutation.name == "first_order_core_resets_work_before_replay")
            .unwrap();
        assert_eq!(before_replay.compile_smt_rlimit, Some(60));
        for mutation in mutations {
            if let Some(rlimit) = mutation.compile_smt_rlimit {
                assert!(
                    (1..=MAX_RUNTIME_MUTATION_SMT_RLIMIT).contains(&rlimit),
                    "invalid SMT rlimit for {}",
                    mutation.name
                );
            }
            let mut mutated = source.to_owned();
            for edit in mutation.edits {
                assert_eq!(
                    mutated.matches(&edit.anchor).count(),
                    1,
                    "{}",
                    mutation.name
                );
                mutated = mutated.replacen(&edit.anchor, &edit.replacement, 1);
            }
            assert_ne!(mutated, source, "{}", mutation.name);
        }
    }

    fn formal_source() -> String {
        fs::read_to_string(formal_dir().join("first_order_core.rs")).unwrap()
    }
}
