//! Load and parse a proof file together with its linked problem file.

use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use mrs_tptp::owned::{OwnedTPTPProblem, parse_tptp_owned};
use mrs_tptp::proover::proof_header_link;
use sha2::{Digest, Sha256};

// Keep proof artifacts bounded, but do not impose an arbitrary byte ceiling on
// competition problem sources or their includes. Include traversal itself is
// bounded independently below.
const MAX_INCLUDE_DEPTH: usize = 64;
const MAX_INCLUDE_FILES: usize = 1024;
const MAX_PROOF_FILE_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
struct IncludeResolutionState {
    active_paths: HashSet<PathBuf>,
    active_depth: usize,
    files_read: usize,
    problem_includes: Vec<OwnedTPTPProblem>,
    include_source_identities: Vec<IncludeSourceIdentity>,
}

fn source_sha256(source: &str) -> String {
    Sha256::digest(source.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Raw source and selection identity for one resolved include edge.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct IncludeSourceSnapshot {
    /// Path of the problem source containing this include directive.
    pub including_path: PathBuf,
    /// Include filename as written in the containing source.
    pub requested_path: String,
    /// Path selected by the resolver during preparation.
    pub resolved_path: PathBuf,
    /// Canonical path identity used for cycle detection.
    pub canonical_path: PathBuf,
    /// Exact selected formula names, or `None` when the whole file was selected.
    pub selection: Option<Vec<String>>,
    /// Source text read during preparation.
    pub source: String,
}

/// Hash-bound path and selection identity retained after parsing an include.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct IncludeSourceIdentity {
    pub including_path: PathBuf,
    pub requested_path: String,
    pub resolved_path: PathBuf,
    pub canonical_path: PathBuf,
    pub selection: Option<Vec<String>>,
    pub source_sha256: String,
}

/// How the problem paired with a proof was selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemBinding {
    /// The proof's `% Proof :` header selected the problem.
    Header,
    /// An explicit `--problem` path selected the problem.
    ExplicitPath,
    /// Caller supplied the problem text directly (including replay snapshots).
    InMemory,
}

/// All inputs for one verification job.
pub struct LoadedJob {
    /// Path of the proof file (as provided).
    pub proof_path: PathBuf,
    /// Raw text of the proof file (kept for header parsing).
    pub proof_text: String,
    /// Parsed proof.
    pub proof: OwnedTPTPProblem,
    /// How the linked problem was selected.
    pub problem_binding: ProblemBinding,
    /// Path of the linked problem file, if any was found.
    pub problem_path: Option<PathBuf>,
    /// Parsed problem (if found and parsable).
    pub problem: Option<OwnedTPTPProblem>,
    /// Included problem files (kept alive for lifetime purposes).
    pub problem_includes: Vec<OwnedTPTPProblem>,
    /// Exact selected include sources used to build the linked problem AST.
    pub include_source_identities: Vec<IncludeSourceIdentity>,
}

impl LoadedJob {
    /// Source path expected in leaf `file(...)` provenance, when the proof was
    /// bound through its own header. An explicit `--problem` binding makes the
    /// proof's stale sandbox path non-authoritative while leaving every
    /// formula, role, and formula-name provenance check active.
    pub fn expected_leaf_source(&self) -> Option<&str> {
        match self.problem_binding {
            ProblemBinding::ExplicitPath => None,
            ProblemBinding::Header | ProblemBinding::InMemory => {
                proof_header_link(&self.proof_text)
            }
        }
    }
}

/// Errors that prevent any verification from starting.
#[derive(Debug)]
pub enum LoadError {
    /// Could not read the proof file.
    ReadProof(String),
    /// Could not parse the proof file.
    ParseProof(String),
    /// The proof file did not contain a `% Proof : …` header.
    MissingProofHeader,
    /// Could not read the linked problem file.
    ReadProblem(String, PathBuf),
    /// Could not parse the linked problem file.
    ParseProblem(String, PathBuf),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoadError::ReadProof(e) => write!(f, "cannot read proof file: {e}"),
            LoadError::ParseProof(e) => write!(f, "cannot parse proof file: {e}"),
            LoadError::MissingProofHeader => write!(f, "no `% Proof :` header in proof file"),
            LoadError::ReadProblem(e, p) => {
                write!(f, "cannot read problem file {}: {e}", p.display())
            }
            LoadError::ParseProblem(e, p) => {
                write!(f, "cannot parse problem file {}: {e}", p.display())
            }
        }
    }
}

/// Load the proof and, if it references a problem file, parse that too.
///
/// `problems_root` is consulted if the header path is relative and the file is
/// not found next to the proof. This mirrors the typical competition layout:
/// proofs live in one folder and `Problems/foo.p` siblings live in another.
pub fn load(proof_path: &Path, problems_root: Option<&Path>) -> Result<LoadedJob, LoadError> {
    load_with_problem(proof_path, problems_root, None)
}

/// Load a proof and bind it to either an explicit problem path or the problem
/// named by its `% Proof :` header.
///
/// Archive proofs often have no header, or carry a sandbox path from the
/// original run. An explicit problem path overrides both, while the strict
/// kernel still checks every leaf formula, role, and formula name against the
/// supplied problem.
pub fn load_with_problem(
    proof_path: &Path,
    problems_root: Option<&Path>,
    problem_override: Option<&Path>,
) -> Result<LoadedJob, LoadError> {
    let proof_text =
        read_proof_file(proof_path).map_err(|e| LoadError::ReadProof(e.to_string()))?;

    let proof =
        parse_tptp_owned(proof_text.clone()).map_err(|e| LoadError::ParseProof(e.to_string()))?;

    let header = proof_header_link(&proof_text);
    let mut include_state = IncludeResolutionState::default();
    let (problem_binding, problem_path, problem) = if let Some(path) = problem_override {
        let parsed = load_problem_file(
            proof_path,
            problems_root,
            path.to_path_buf(),
            &mut include_state,
        )?;
        (
            ProblemBinding::ExplicitPath,
            Some(path.to_path_buf()),
            Some(parsed),
        )
    } else if let Some(rel) = header {
        let candidate =
            resolve_problem_path_with_base(proof_path, problems_root, Path::new("."), rel);
        match candidate {
            Some(path) => {
                let parsed =
                    load_problem_file(proof_path, problems_root, path.clone(), &mut include_state)?;
                (ProblemBinding::Header, Some(path), Some(parsed))
            }
            None => (ProblemBinding::Header, None, None),
        }
    } else {
        (ProblemBinding::Header, None, None)
    };

    let mut job = LoadedJob {
        proof_path: proof_path.to_path_buf(),
        proof_text,
        proof,
        problem_binding,
        problem_path,
        problem,
        problem_includes: include_state.problem_includes,
        include_source_identities: include_state.include_source_identities,
    };

    // Merge included formulas into the main problem
    if let Some(ref mut prob) = job.problem {
        prob.clear_includes();
        for inc in &job.problem_includes {
            let inc_tptp: &mrs_tptp::ast::TPTPProblem<'static> = inc;
            prob.append_formulas(&inc_tptp.formulas);
        }
    }

    Ok(job)
}

fn load_problem_file(
    proof_path: &Path,
    problems_root: Option<&Path>,
    path: PathBuf,
    include_state: &mut IncludeResolutionState,
) -> Result<OwnedTPTPProblem, LoadError> {
    let problem_source =
        read_tptp_file(&path).map_err(|e| LoadError::ReadProblem(e.to_string(), path.clone()))?;
    let parsed = parse_tptp_owned(problem_source)
        .map_err(|e| LoadError::ParseProblem(e.to_string(), path.clone()))?;

    let base_dir = path.parent().unwrap_or(Path::new("."));
    let canonical_problem_path = fs::canonicalize(&path).map_err(|error| {
        LoadError::ReadProblem(
            format!("cannot canonicalize linked problem file: {error}"),
            path.clone(),
        )
    })?;
    include_state.active_paths.insert(canonical_problem_path);
    resolve_includes_recursive(
        proof_path,
        problems_root,
        &parsed.problem().includes,
        base_dir,
        &path,
        include_state,
    )?;
    Ok(parsed)
}

/// Parse a problem and proof from memory and resolve `%include` directives
/// below an explicit root directory.
pub fn load_text(
    problem_text: String,
    proof_text: String,
    include_root: &Path,
) -> Result<LoadedJob, LoadError> {
    let problem_path = include_root.join("stdin.p");
    validate_proof_length(proof_text.len())
        .map_err(|reason| LoadError::ReadProof(reason.to_owned()))?;
    let proof =
        parse_tptp_owned(proof_text.clone()).map_err(|e| LoadError::ParseProof(e.to_string()))?;
    let mut problem = parse_tptp_owned(problem_text)
        .map_err(|e| LoadError::ParseProblem(e.to_string(), problem_path.clone()))?;
    let virtual_proof_path = problem_path;
    let mut include_state = IncludeResolutionState::default();
    resolve_includes_recursive(
        &virtual_proof_path,
        Some(include_root),
        &problem.problem().includes,
        include_root,
        &virtual_proof_path,
        &mut include_state,
    )?;
    problem.clear_includes();
    for inc in &include_state.problem_includes {
        let inc_tptp: &mrs_tptp::ast::TPTPProblem<'static> = inc;
        problem.append_formulas(&inc_tptp.formulas);
    }
    Ok(LoadedJob {
        proof_path: virtual_proof_path,
        proof_text,
        proof,
        problem_binding: ProblemBinding::InMemory,
        problem_path: None,
        problem: Some(problem),
        problem_includes: include_state.problem_includes,
        include_source_identities: include_state.include_source_identities,
    })
}

/// Parse an in-memory problem/proof pair against the exact include sources and
/// formula selections captured by preparation. This path does not reopen
/// included files while checking the candidate proof.
pub fn load_text_with_include_snapshots(
    problem_text: String,
    proof_text: String,
    problem_path: &Path,
    include_source_snapshots: Vec<IncludeSourceSnapshot>,
) -> Result<LoadedJob, LoadError> {
    validate_proof_length(proof_text.len())
        .map_err(|reason| LoadError::ReadProof(reason.to_owned()))?;
    let proof = parse_tptp_owned(proof_text.clone())
        .map_err(|error| LoadError::ParseProof(error.to_string()))?;
    let mut problem = parse_tptp_owned(problem_text)
        .map_err(|error| LoadError::ParseProblem(error.to_string(), problem_path.to_path_buf()))?;

    let mut state = IncludeResolutionState::default();
    let mut cursor = 0;
    let mut snapshots = include_source_snapshots
        .into_iter()
        .map(Some)
        .collect::<Vec<_>>();
    resolve_includes_from_snapshots(
        problem_path,
        &problem.problem().includes,
        &mut snapshots,
        &mut cursor,
        &mut state,
    )?;
    if cursor != snapshots.len() {
        return Err(LoadError::ReadProblem(
            "include source snapshot contains unused entries".into(),
            problem_path.to_path_buf(),
        ));
    }

    problem.clear_includes();
    for included in &state.problem_includes {
        let included_tptp: &mrs_tptp::ast::TPTPProblem<'static> = included;
        problem.append_formulas(&included_tptp.formulas);
    }

    Ok(LoadedJob {
        proof_path: problem_path.with_file_name("self-check-proof.p"),
        proof_text,
        proof,
        problem_binding: ProblemBinding::InMemory,
        problem_path: Some(problem_path.to_path_buf()),
        problem: Some(problem),
        problem_includes: state.problem_includes,
        include_source_identities: state.include_source_identities,
    })
}

fn resolve_includes_from_snapshots(
    including_path: &Path,
    includes: &[mrs_tptp::ast::Include<'_>],
    snapshots: &mut [Option<IncludeSourceSnapshot>],
    cursor: &mut usize,
    state: &mut IncludeResolutionState,
) -> Result<(), LoadError> {
    for include in includes {
        if include.space_name.is_some() {
            return Err(LoadError::ReadProblem(
                "include namespaces are unsupported".into(),
                PathBuf::from(include.file_name),
            ));
        }
        if state.active_depth >= MAX_INCLUDE_DEPTH {
            return Err(LoadError::ReadProblem(
                format!("include nesting exceeds the limit of {MAX_INCLUDE_DEPTH}"),
                PathBuf::from(include.file_name),
            ));
        }
        if state.files_read >= MAX_INCLUDE_FILES {
            return Err(LoadError::ReadProblem(
                format!("include file count exceeds the limit of {MAX_INCLUDE_FILES}"),
                PathBuf::from(include.file_name),
            ));
        }

        let snapshot = snapshots
            .get_mut(*cursor)
            .and_then(Option::take)
            .ok_or_else(|| {
                LoadError::ReadProblem(
                    "selected include is missing from the prepared source snapshot".into(),
                    PathBuf::from(include.file_name),
                )
            })?;
        let selection = include.selection.as_ref().map(|names| {
            names
                .iter()
                .map(|name| name.as_str().to_owned())
                .collect::<Vec<_>>()
        });
        if snapshot.including_path != including_path
            || snapshot.requested_path != include.file_name
            || snapshot.selection != selection
        {
            return Err(LoadError::ReadProblem(
                "include directive does not match the prepared source snapshot".into(),
                snapshot.resolved_path.clone(),
            ));
        }
        *cursor += 1;

        if state.active_paths.contains(&snapshot.canonical_path) {
            return Err(LoadError::ReadProblem(
                "include cycle detected in prepared source snapshot".into(),
                snapshot.resolved_path.clone(),
            ));
        }
        state.files_read += 1;
        state.active_depth += 1;
        state.active_paths.insert(snapshot.canonical_path.clone());

        state.include_source_identities.push(IncludeSourceIdentity {
            including_path: snapshot.including_path.clone(),
            requested_path: snapshot.requested_path.clone(),
            resolved_path: snapshot.resolved_path.clone(),
            canonical_path: snapshot.canonical_path.clone(),
            selection: snapshot.selection.clone(),
            source_sha256: source_sha256(&snapshot.source),
        });
        let resolved_path = snapshot.resolved_path.clone();
        let canonical_path = snapshot.canonical_path.clone();
        let mut parsed = parse_tptp_owned(snapshot.source)
            .map_err(|error| LoadError::ParseProblem(error.to_string(), resolved_path.clone()))?;
        let nested_result = resolve_includes_from_snapshots(
            &resolved_path,
            &parsed.problem().includes,
            snapshots,
            cursor,
            state,
        );
        state.active_depth -= 1;
        state.active_paths.remove(&canonical_path);
        nested_result?;

        parsed.retain_formula_names(include.selection.as_deref());
        parsed.clear_includes();
        state.problem_includes.push(parsed);
    }
    Ok(())
}

#[cfg(test)]
mod include_selection_tests {
    use super::*;

    #[test]
    fn include_selection_imports_only_named_formulas_and_clears_resolved_directives() {
        let root =
            std::env::temp_dir().join(format!("mrs_include_selection_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("selected.p"),
            "cnf(wanted,axiom,p). cnf(unselected,axiom,q).\n",
        )
        .unwrap();
        let job = load_text(
            "include('selected.p',[wanted]).\n".into(),
            "% Proof : input\ncnf(wanted,axiom,p,file('input',wanted)).\n".to_owned(),
            &root,
        )
        .unwrap();
        let problem = job.problem.as_ref().unwrap().problem();
        assert!(problem.includes.is_empty());
        assert_eq!(
            problem
                .formulas
                .iter()
                .filter(|f| f.name() == "wanted")
                .count(),
            1
        );
        assert_eq!(
            problem
                .formulas
                .iter()
                .filter(|f| f.name() == "unselected")
                .count(),
            0
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_include_selection_is_respected_at_each_level() {
        let root = std::env::temp_dir().join(format!(
            "mrs_nested_include_selection_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("outer.p"),
            "include('inner.p',[chosen]).\ncnf(outer_unselected,axiom,r).\n",
        )
        .unwrap();
        std::fs::write(
            root.join("inner.p"),
            "cnf(chosen,axiom,p). cnf(inner_unselected,axiom,q).\n",
        )
        .unwrap();
        let job = load_text(
            "include('outer.p',[outer_unselected]).\n".into(),
            "% Proof : input\ncnf(outer_unselected,axiom,r,file('input',outer_unselected)).\n"
                .into(),
            &root,
        )
        .unwrap();
        let names: Vec<_> = job
            .problem
            .as_ref()
            .unwrap()
            .problem()
            .formulas
            .iter()
            .map(|formula| formula.name())
            .collect();
        assert_eq!(names, vec!["chosen", "outer_unselected"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recursive_include_cycle_is_rejected() {
        let root = std::env::temp_dir().join(format!(
            "mrs_recursive_include_cycle_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.p"), "include('b.p').\n").unwrap();
        std::fs::write(root.join("b.p"), "include('a.p').\n").unwrap();

        let error = match load_text(
            "include('a.p').\n".into(),
            "% Proof : input\ncnf(root,axiom,p,file('input',root)).\n".into(),
            &root,
        ) {
            Err(error) => error,
            Ok(_) => panic!("cyclic include graph should be rejected"),
        };

        assert!(error.to_string().contains("include cycle"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn include_cycle_back_to_linked_problem_is_rejected() {
        let root = std::env::temp_dir().join(format!(
            "mrs_linked_problem_include_cycle_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("problem.p"),
            "include('child.p').\ncnf(root,axiom,p).\n",
        )
        .unwrap();
        std::fs::write(root.join("child.p"), "include('problem.p').\n").unwrap();
        std::fs::write(
            root.join("proof.p"),
            "% Proof : problem.p\ncnf(root,axiom,p,file('problem.p',root)).\n",
        )
        .unwrap();

        let error = match load(&root.join("proof.p"), None) {
            Err(error) => error,
            Ok(_) => panic!("include cycle back to the linked problem should be rejected"),
        };

        assert!(error.to_string().contains("include cycle"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn include_nesting_limit_is_enforced() {
        let root =
            std::env::temp_dir().join(format!("mrs_include_depth_limit_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for index in 0..=MAX_INCLUDE_DEPTH {
            let contents = if index < MAX_INCLUDE_DEPTH {
                format!("include('nested-{}.p').\n", index + 1)
            } else {
                "cnf(leaf,axiom,p).\n".to_owned()
            };
            std::fs::write(root.join(format!("nested-{index}.p")), contents).unwrap();
        }

        let error = match load_text(
            "include('nested-0.p').\n".into(),
            "% Proof : input\ncnf(root,axiom,p,file('input',root)).\n".into(),
            &root,
        ) {
            Err(error) => error,
            Ok(_) => panic!("include nesting beyond the configured limit should fail"),
        };

        assert!(
            error
                .to_string()
                .contains("include nesting exceeds the limit")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn total_include_file_limit_is_enforced() {
        let root =
            std::env::temp_dir().join(format!("mrs_include_file_limit_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("shared.p"), "cnf(shared,axiom,p).\n").unwrap();
        let problem = (0..=MAX_INCLUDE_FILES)
            .map(|_| "include('shared.p').\n")
            .collect::<String>();

        let error = match load_text(
            problem,
            "% Proof : input\ncnf(root,axiom,p,file('input',root)).\n".into(),
            &root,
        ) {
            Err(error) => error,
            Ok(_) => panic!("include count beyond the configured limit should fail"),
        };

        assert!(
            error
                .to_string()
                .contains("include file count exceeds the limit")
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn include_resolution_limits_match_formal_manifest() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../formal/superposition-checker/supported-rules.json"
        ))
        .unwrap();
        let limits = &manifest["limits"];

        assert_eq!(
            limits["include_resolution_max_active_depth"],
            MAX_INCLUDE_DEPTH
        );
        assert_eq!(
            limits["include_resolution_max_file_count"],
            MAX_INCLUDE_FILES
        );
        assert_eq!(
            limits["include_resolution_cycle_detection"],
            "canonicalized_active_paths"
        );
        assert_eq!(
            limits["include_resolution_max_file_bytes"],
            serde_json::Value::Null
        );
        assert_eq!(
            limits["include_resolution_max_total_bytes"],
            serde_json::Value::Null
        );
        assert_eq!(limits["include_resolution_file_bytes_bounded"], false);
        assert_eq!(limits["include_resolution_total_bytes_bounded"], false);
        assert_eq!(
            limits["include_resolution_total_bytes_includes_proof"],
            false
        );
        assert_eq!(
            limits["proof_dag_input_max_file_bytes"],
            MAX_PROOF_FILE_BYTES
        );
        assert_eq!(limits["include_resolver_verified"], false);
    }

    #[test]
    fn tptp_problem_file_reader_accepts_files_larger_than_the_proof_limit() {
        let root =
            std::env::temp_dir().join(format!("mrs_unbounded_tptp_reader_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("large-problem.p");
        std::fs::File::create(&path)
            .unwrap()
            .set_len((MAX_PROOF_FILE_BYTES + 1) as u64)
            .unwrap();

        let source = read_tptp_file(&path).unwrap();
        assert_eq!(source.len(), MAX_PROOF_FILE_BYTES + 1);

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn proof_file_reader_still_enforces_its_separate_limit() {
        let root =
            std::env::temp_dir().join(format!("mrs_bounded_proof_reader_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("oversized-proof.p");
        std::fs::File::create(&path)
            .unwrap()
            .set_len((MAX_PROOF_FILE_BYTES + 1) as u64)
            .unwrap();

        let error = read_proof_file(&path).unwrap_err();
        assert!(error.to_string().contains("proof file exceeds byte limit"));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn load_text_accepts_problem_text_larger_than_the_proof_limit() {
        let mut problem_text = "cnf(input,axiom,p).\n".to_owned();
        problem_text.extend(std::iter::repeat_n(' ', MAX_PROOF_FILE_BYTES + 1));
        let proof_text = "% Proof : input\ncnf(root,plain,p,file('input',root)).\n".to_owned();

        let job = load_text(problem_text, proof_text, Path::new(".")).unwrap();
        assert_eq!(job.problem.unwrap().problem().formulas.len(), 1);
    }

    #[test]
    fn load_text_still_bounds_proof_text() {
        let problem_text = "cnf(input,axiom,p).\n".to_owned();
        let mut proof_text = "% Proof : input\n".to_owned();
        proof_text.extend(std::iter::repeat_n(' ', MAX_PROOF_FILE_BYTES + 1));

        let error = match load_text(problem_text, proof_text, Path::new(".")) {
            Err(error) => error,
            Ok(_) => panic!("proof text beyond the configured limit should be rejected"),
        };
        assert!(error.to_string().contains("proof file exceeds byte limit"));
    }

    #[test]
    fn explicit_problem_binding_overrides_header_and_ignores_leaf_path() {
        let root = std::env::temp_dir().join(format!(
            "mrs_explicit_problem_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        let problem_path = root.join("problem.p");
        let proof_path = root.join("proof.s");
        fs::write(
            &problem_path,
            "cnf(clause1, negated_conjecture, p(a) | ~p(a)).\n",
        )
        .unwrap();
        fs::write(
            &proof_path,
            "% Proof : /stale/sandbox/theBenchmark.p\n\
             cnf(clause1, axiom, p(a) | ~p(a), file('/stale/sandbox/theBenchmark.p', clause1)).\n",
        )
        .unwrap();
        let job = load_with_problem(&proof_path, None, Some(&problem_path)).unwrap();
        assert_eq!(job.problem_binding, ProblemBinding::ExplicitPath);
        assert!(job.expected_leaf_source().is_none());
        assert!(job.problem.is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn load_text_with_include_snapshots_uses_captured_bytes_and_selection() {
        let root = std::env::temp_dir().join(format!(
            "mrs_include_source_snapshot_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let problem_path = root.join("problem.p");
        let include_path = root.join("selected.p");
        let captured = "cnf(wanted,axiom,p). cnf(other,axiom,q).\n";
        std::fs::write(&include_path, captured).unwrap();
        let snapshot = IncludeSourceSnapshot {
            including_path: problem_path.clone(),
            requested_path: "selected.p".into(),
            resolved_path: include_path.clone(),
            canonical_path: std::fs::canonicalize(&include_path).unwrap(),
            selection: Some(vec!["wanted".into()]),
            source: captured.into(),
        };
        std::fs::write(&include_path, "cnf(changed,axiom,r).\n").unwrap();

        let job = load_text_with_include_snapshots(
            "include('selected.p',[wanted]).\n".into(),
            "% Proof : problem.p\ncnf(root,plain,p,file('problem.p',root)).\n".into(),
            &problem_path,
            vec![snapshot],
        )
        .unwrap();
        let formulas = &job.problem.as_ref().unwrap().problem().formulas;
        assert_eq!(formulas.len(), 1);
        assert_eq!(formulas[0].name(), "wanted");
        assert_eq!(
            job.include_source_identities[0].source_sha256,
            source_sha256(captured)
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_loader_reconstructs_nested_includes_from_the_same_closure() {
        let root = std::env::temp_dir().join(format!(
            "mrs_nested_include_snapshot_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock after epoch")
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let problem_path = root.join("problem.p");
        let outer_path = root.join("outer.p");
        let nested_path = root.join("nested.p");
        let outer_source = "include('nested.p',[nested]). cnf(wanted,axiom,p).\n";
        let nested_source = "cnf(nested,axiom,q). cnf(unselected,axiom,r).\n";
        std::fs::write(&outer_path, outer_source).unwrap();
        std::fs::write(&nested_path, nested_source).unwrap();
        let snapshots = vec![
            IncludeSourceSnapshot {
                including_path: problem_path.clone(),
                requested_path: "outer.p".into(),
                resolved_path: outer_path.clone(),
                canonical_path: std::fs::canonicalize(&outer_path).unwrap(),
                selection: Some(vec!["wanted".into()]),
                source: outer_source.into(),
            },
            IncludeSourceSnapshot {
                including_path: outer_path.clone(),
                requested_path: "nested.p".into(),
                resolved_path: nested_path.clone(),
                canonical_path: std::fs::canonicalize(&nested_path).unwrap(),
                selection: Some(vec!["nested".into()]),
                source: nested_source.into(),
            },
        ];
        std::fs::write(&outer_path, "cnf(changed_outer,axiom,s).\n").unwrap();
        std::fs::write(&nested_path, "cnf(changed_nested,axiom,t).\n").unwrap();

        let job = load_text_with_include_snapshots(
            "include('outer.p',[wanted]).\n".into(),
            "% Proof : problem.p\ncnf(root,plain,p,file('problem.p',root)).\n".into(),
            &problem_path,
            snapshots,
        )
        .unwrap();
        let names = job
            .problem
            .as_ref()
            .unwrap()
            .problem()
            .formulas
            .iter()
            .map(|formula| formula.name())
            .collect::<Vec<_>>();
        assert_eq!(names, vec!["nested", "wanted"]);
        assert_eq!(job.include_source_identities.len(), 2);
        assert_eq!(job.include_source_identities[0].requested_path, "outer.p");
        assert_eq!(job.include_source_identities[1].including_path, outer_path);
        assert_eq!(job.include_source_identities[1].requested_path, "nested.p");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_loader_rejects_missing_extra_and_mismatched_include_edges() {
        let problem_path = Path::new("/problem/main.p");
        let snapshot = || IncludeSourceSnapshot {
            including_path: problem_path.to_path_buf(),
            requested_path: "selected.p".into(),
            resolved_path: PathBuf::from("/problem/selected.p"),
            canonical_path: PathBuf::from("/problem/selected.p"),
            selection: Some(vec!["wanted".into()]),
            source: "cnf(wanted,axiom,p).\n".into(),
        };
        let proof = "% Proof : main.p\ncnf(root,plain,p,file('main.p',root)).\n".to_owned();

        let missing = load_text_with_include_snapshots(
            "include('selected.p',[wanted]).\n".into(),
            proof.clone(),
            problem_path,
            Vec::new(),
        );
        let missing = match missing {
            Err(error) => error,
            Ok(_) => panic!("missing include snapshot should be rejected"),
        };
        assert!(
            missing
                .to_string()
                .contains("missing from the prepared source snapshot")
        );

        let extra = load_text_with_include_snapshots(
            "cnf(input,axiom,p).\n".into(),
            proof.clone(),
            problem_path,
            vec![snapshot()],
        );
        let extra = match extra {
            Err(error) => error,
            Ok(_) => panic!("unused include snapshot should be rejected"),
        };
        assert!(
            extra
                .to_string()
                .contains("snapshot contains unused entries")
        );

        let mismatched = load_text_with_include_snapshots(
            "include('selected.p',[different]).\n".into(),
            proof,
            problem_path,
            vec![snapshot()],
        );
        let mismatched = match mismatched {
            Err(error) => error,
            Ok(_) => panic!("mismatched include snapshot should be rejected"),
        };
        assert!(
            mismatched
                .to_string()
                .contains("does not match the prepared source snapshot")
        );
    }
}

fn read_tptp_file(path: &Path) -> io::Result<String> {
    let mut source = String::new();
    fs::File::open(path)?.read_to_string(&mut source)?;
    Ok(source)
}

fn read_proof_file(path: &Path) -> io::Result<String> {
    let mut source = String::new();
    fs::File::open(path)?
        .take((MAX_PROOF_FILE_BYTES as u64).saturating_add(1))
        .read_to_string(&mut source)?;
    if source.len() > MAX_PROOF_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("proof file exceeds byte limit ({MAX_PROOF_FILE_BYTES})"),
        ));
    }
    Ok(source)
}

fn validate_proof_length(proof_bytes: usize) -> Result<(), String> {
    if proof_bytes > MAX_PROOF_FILE_BYTES {
        return Err(format!(
            "proof file exceeds byte limit ({MAX_PROOF_FILE_BYTES})"
        ));
    }
    Ok(())
}

fn resolve_includes_recursive(
    proof_path: &Path,
    problems_root: Option<&Path>,
    includes: &[mrs_tptp::ast::Include<'_>],
    base_dir: &Path,
    including_path: &Path,
    state: &mut IncludeResolutionState,
) -> Result<(), LoadError> {
    for inc in includes {
        let rel = inc.file_name;
        let candidate = resolve_problem_path_with_base(proof_path, problems_root, base_dir, rel);
        if let Some(path) = candidate {
            let canonical_path = fs::canonicalize(&path).map_err(|error| {
                LoadError::ReadProblem(
                    format!("cannot canonicalize included file: {error}"),
                    path.clone(),
                )
            })?;
            if state.active_paths.contains(&canonical_path) {
                return Err(LoadError::ReadProblem(
                    "include cycle detected".into(),
                    path,
                ));
            }
            if state.active_depth >= MAX_INCLUDE_DEPTH {
                return Err(LoadError::ReadProblem(
                    format!("include nesting exceeds the limit of {MAX_INCLUDE_DEPTH}"),
                    path,
                ));
            }
            if state.files_read >= MAX_INCLUDE_FILES {
                return Err(LoadError::ReadProblem(
                    format!("include file count exceeds the limit of {MAX_INCLUDE_FILES}"),
                    path,
                ));
            }
            state.files_read += 1;

            let source = read_tptp_file(&path)
                .map_err(|e| LoadError::ReadProblem(e.to_string(), path.clone()))?;
            state.include_source_identities.push(IncludeSourceIdentity {
                including_path: including_path.to_path_buf(),
                requested_path: rel.to_owned(),
                resolved_path: path.clone(),
                canonical_path: canonical_path.clone(),
                selection: inc
                    .selection
                    .as_ref()
                    .map(|names| names.iter().map(|name| name.as_str().to_owned()).collect()),
                source_sha256: source_sha256(&source),
            });
            let mut parsed = parse_tptp_owned(source)
                .map_err(|e| LoadError::ParseProblem(e.to_string(), path.clone()))?;

            state.active_paths.insert(canonical_path.clone());
            state.active_depth += 1;
            let inc_dir = path.parent().unwrap_or(Path::new("."));
            let nested_result = resolve_includes_recursive(
                proof_path,
                problems_root,
                &parsed.problem().includes,
                inc_dir,
                &path,
                state,
            );
            state.active_depth -= 1;
            state.active_paths.remove(&canonical_path);
            nested_result?;

            parsed.retain_formula_names(inc.selection.as_deref());
            parsed.clear_includes();
            state.problem_includes.push(parsed);
        } else {
            return Err(LoadError::ReadProblem(
                "included file not found".into(),
                PathBuf::from(rel),
            ));
        }
    }
    Ok(())
}

/// Resolve the `% Proof :` header path to an existing problem file.
///
/// Candidate order matters: a relative header such as `Problems/foo.p` is
/// resolved *against the proof's own directory* first, then against an
/// explicit `--problems-dir` root. Only if neither matches do we fall back to
/// the bare relative path, i.e. against the process working directory. Putting
/// the cwd-relative candidate last means a proof verified from an unrelated
/// working directory cannot silently bind to a same-named `Problems/foo.p` in
/// that directory, and a genuinely missing problem is now reported as missing
/// (and refused by the verifier) instead of binding to whatever happens to
/// sit in the caller's cwd.
pub fn resolve_problem_path_with_base(
    proof_path: &Path,
    problems_root: Option<&Path>,
    base_dir: &Path,
    rel: &str,
) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    if let Some(parent) = proof_path.parent() {
        v.push(parent.join(rel));
        v.push(parent.join(base_dir).join(rel));
    }
    if let Some(root) = problems_root {
        v.push(root.join(rel));
        v.push(root.join(base_dir).join(rel));
        if let Some(name) = Path::new(rel).file_name() {
            v.push(root.join(name));
        }
    }
    if let Ok(tptp_val) = std::env::var("TPTP") {
        let root = Path::new(&tptp_val);
        v.push(root.join(rel));
        v.push(root.join(base_dir).join(rel));
        if let Some(name) = Path::new(rel).file_name() {
            v.push(root.join(name));
        }
    }
    // Last resort: the header path as given, relative to the process cwd.
    v.push(PathBuf::from(rel));
    v.push(base_dir.join(rel));
    v.into_iter().find(|p| p.is_file())
}
