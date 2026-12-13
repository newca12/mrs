//! Include directive resolution for TPTP problems.
//!
//! TPTP problems can reference other files via `include('filename')` directives.
//! This module resolves those directives by reading, parsing, and lowering the
//! included formulas into the main `LoweredProblem`.
//!
//! Path resolution: if the `$TPTP` environment variable is set, included files
//! are resolved relative to that path. Otherwise, they're resolved relative to
//! the main problem file's directory.

// This module is shared across multiple binary targets via `#[path]`; not all
// binaries use every item, so suppress dead-code warnings here.
#![allow(dead_code)]

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use mrs_proover::load::IncludeSourceSnapshot;
use mrs_tptp::TPTPProblem;

use crate::lowering::{self, LoweredProblem};

/// Error during include resolution.
#[derive(Debug)]
pub enum IncludeError {
    DeadlineExceeded,
    /// Syntax is parsed, but namespace interpretation is not implemented.
    UnsupportedNamespace,
    /// The included file could not be found.
    FileNotFound {
        /// The requested include path (as written in the problem file).
        requested: String,
        /// Every absolute path that was tried.
        tried: Vec<PathBuf>,
    },
    /// An I/O error reading the included file.
    IoError {
        path: PathBuf,
        error: std::io::Error,
    },
    /// A parse error in the included file.
    ParseError {
        path: PathBuf,
        message: String,
    },
    /// Circular include detected.
    CircularInclude {
        path: PathBuf,
    },
}

impl fmt::Display for IncludeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IncludeError::DeadlineExceeded => f.write_str("include resolution deadline expired"),
            IncludeError::UnsupportedNamespace => f.write_str("include namespaces are unsupported"),
            IncludeError::FileNotFound { requested, tried } => {
                write!(f, "Include file not found: '{}'", requested)?;
                if !tried.is_empty() {
                    write!(f, "\n  Tried:")?;
                    for p in tried {
                        write!(f, "\n    {}", p.display())?;
                    }
                    write!(
                        f,
                        "\n  Hint: set TPTP to the root directory that contains Axioms/ \
                         (e.g. TPTP=/path/to/TPTP-v9.2.1)"
                    )?;
                }
                Ok(())
            }
            IncludeError::IoError { path, error } => {
                write!(f, "Error reading {}: {}", path.display(), error)
            }
            IncludeError::ParseError { path, message } => {
                write!(f, "Parse error in {}: {}", path.display(), message)
            }
            IncludeError::CircularInclude { path } => {
                write!(f, "Circular include detected: {}", path.display())
            }
        }
    }
}

/// Resolves all include directives in a parsed TPTP problem, lowering their
/// formulas into the existing `LoweredProblem`.
///
/// This function reads each included file, parses it, converts its formulas
/// to core types via `lower_into`, and recursively resolves any nested includes.
///
/// `base_dir` is the directory of the main problem file.
/// `tptp_root` is the `$TPTP` environment variable path, if set.
pub fn resolve_and_lower(
    problem: &TPTPProblem<'_>,
    lowered: &mut LoweredProblem,
    base_dir: &Path,
    tptp_root: Option<&Path>,
) -> Result<(), IncludeError> {
    resolve_and_lower_until(problem, lowered, base_dir, tptp_root, None)
}

pub fn resolve_and_lower_until(
    problem: &TPTPProblem<'_>,
    lowered: &mut LoweredProblem,
    base_dir: &Path,
    tptp_root: Option<&Path>,
    deadline: Option<Instant>,
) -> Result<(), IncludeError> {
    let mut ignored_snapshots = Vec::new();
    let mut context = IncludeResolutionContext {
        tptp_root,
        snapshots: &mut ignored_snapshots,
        capture_snapshots: false,
        deadline,
    };
    resolve_and_lower_inner(problem, lowered, base_dir, base_dir, &mut context)
}

/// Resolve and lower includes while retaining the exact selected source text
/// and path/selection identity for the strict checker.
pub fn resolve_and_lower_with_snapshot_until(
    problem: &TPTPProblem<'_>,
    lowered: &mut LoweredProblem,
    main_path: &Path,
    base_dir: &Path,
    tptp_root: Option<&Path>,
    snapshots: &mut Vec<IncludeSourceSnapshot>,
    deadline: Option<Instant>,
) -> Result<(), IncludeError> {
    let mut context = IncludeResolutionContext {
        tptp_root,
        snapshots,
        capture_snapshots: true,
        deadline,
    };
    resolve_and_lower_inner(problem, lowered, base_dir, main_path, &mut context)
}

struct IncludeResolutionContext<'a> {
    tptp_root: Option<&'a Path>,
    snapshots: &'a mut Vec<IncludeSourceSnapshot>,
    capture_snapshots: bool,
    deadline: Option<Instant>,
}

fn resolve_and_lower_inner(
    problem: &TPTPProblem<'_>,
    lowered: &mut LoweredProblem,
    base_dir: &Path,
    main_path: &Path,
    context: &mut IncludeResolutionContext<'_>,
) -> Result<(), IncludeError> {
    let mut visited = HashSet::new();
    resolve_includes_recursive(problem, lowered, base_dir, &mut visited, main_path, context)
}

fn check_include_deadline(deadline: Option<Instant>) -> Result<(), IncludeError> {
    if deadline.is_some_and(|limit| Instant::now() >= limit) {
        Err(IncludeError::DeadlineExceeded)
    } else {
        Ok(())
    }
}

/// Recursive helper for include resolution.
fn resolve_includes_recursive(
    problem: &TPTPProblem<'_>,
    lowered: &mut LoweredProblem,
    base_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    current_source: &Path,
    context: &mut IncludeResolutionContext<'_>,
) -> Result<(), IncludeError> {
    check_include_deadline(context.deadline)?;
    for include in &problem.includes {
        check_include_deadline(context.deadline)?;
        if include.space_name.is_some() {
            return Err(IncludeError::UnsupportedNamespace);
        }
        let (path, tried) = resolve_path(include.file_name, base_dir, context.tptp_root);

        // Circular include detection
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !visited.insert(canonical.clone()) {
            return Err(IncludeError::CircularInclude { path });
        }

        // Read the file
        if !path.exists() {
            return Err(IncludeError::FileNotFound {
                requested: include.file_name.to_owned(),
                tried,
            });
        }

        let content = fs::read_to_string(&path).map_err(|e| IncludeError::IoError {
            path: path.clone(),
            error: e,
        })?;
        check_include_deadline(context.deadline)?;
        if context.capture_snapshots {
            context.snapshots.push(IncludeSourceSnapshot {
                including_path: current_source.to_path_buf(),
                requested_path: include.file_name.to_owned(),
                resolved_path: path.clone(),
                canonical_path: canonical.clone(),
                selection: include
                    .selection
                    .as_ref()
                    .map(|names| names.iter().map(|name| name.as_str().to_owned()).collect()),
                source: content.clone(),
            });
        }

        // Parse
        let inc_problem = mrs_tptp::parse_tptp(&content).map_err(|e| IncludeError::ParseError {
            path: path.clone(),
            message: format!("{}", e),
        })?;
        check_include_deadline(context.deadline)?;

        // Build selection filter: convert Option<Vec<Name>> to Option<Vec<&str>>
        let sel_strs: Option<Vec<&str>> = include
            .selection
            .as_ref()
            .map(|sel| sel.iter().map(|n| n.as_str()).collect());
        let sel_refs: Option<&[&str]> = sel_strs.as_deref();

        // Lower included formulas into the existing LoweredProblem
        lowering::lower_into_until(lowered, &inc_problem, sel_refs, context.deadline)
            .map_err(|_| IncludeError::DeadlineExceeded)?;

        // Recursively resolve any includes in the included file
        let inc_dir = path.parent().unwrap_or(Path::new("."));
        resolve_includes_recursive(&inc_problem, lowered, inc_dir, visited, &path, context)?;
        // Only the current recursion stack denotes cycles. The same include
        // can legitimately be selected differently by sibling directives.
        visited.remove(&canonical);
    }

    check_include_deadline(context.deadline)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn include_namespace_is_not_silently_discarded() {
        let problem = mrs_tptp::parse_tptp("include('axioms.ax',*,space).").unwrap();
        let mut lowered = lowering::lower_problem(&problem);
        assert!(matches!(
            resolve_and_lower(&problem, &mut lowered, Path::new("."), None),
            Err(IncludeError::UnsupportedNamespace)
        ));
    }

    #[test]
    fn expired_include_budget_is_distinct_from_missing_input() {
        let problem = mrs_tptp::parse_tptp("include('missing.ax').").unwrap();
        let mut lowered = lowering::lower_problem(&problem);
        assert!(matches!(
            resolve_and_lower_until(
                &problem,
                &mut lowered,
                Path::new("."),
                None,
                Some(Instant::now())
            ),
            Err(IncludeError::DeadlineExceeded)
        ));
    }

    #[test]
    fn sibling_selections_are_not_circular_includes() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join("axioms.ax"),
            "cnf(a,axiom,p). cnf(b,axiom,q).",
        )
        .unwrap();
        let problem =
            mrs_tptp::parse_tptp("include('axioms.ax',[a]). include('axioms.ax',[b]).").unwrap();
        let mut lowered = lowering::lower_problem(&problem);
        resolve_and_lower(&problem, &mut lowered, directory.path(), None).unwrap();
        assert_eq!(lowered.cnf_clauses.len(), 2);
        fs::write(directory.path().join("cycle.ax"), "include('cycle.ax').").unwrap();
        let cycle = mrs_tptp::parse_tptp("include('cycle.ax').").unwrap();
        assert!(matches!(
            resolve_and_lower(&cycle, &mut lowered, directory.path(), None),
            Err(IncludeError::CircularInclude { .. })
        ));
    }

    #[test]
    fn snapshot_records_the_resolved_source_and_formula_selection() {
        let directory = tempfile::tempdir().unwrap();
        let main_path = directory.path().join("problem.p");
        let include_path = directory.path().join("selected.ax");
        let source = "cnf(wanted,axiom,p). cnf(other,axiom,q).\n";
        fs::write(&include_path, source).unwrap();

        let problem = mrs_tptp::parse_tptp("include('selected.ax',[wanted]).").unwrap();
        let mut lowered = lowering::lower_problem(&problem);
        let mut snapshots = Vec::new();
        resolve_and_lower_with_snapshot_until(
            &problem,
            &mut lowered,
            &main_path,
            directory.path(),
            None,
            &mut snapshots,
            None,
        )
        .unwrap();

        assert_eq!(lowered.cnf_clauses.len(), 1);
        assert_eq!(snapshots.len(), 1);
        assert_eq!(snapshots[0].including_path, main_path);
        assert_eq!(snapshots[0].requested_path, "selected.ax");
        assert_eq!(snapshots[0].resolved_path, include_path);
        assert_eq!(snapshots[0].selection, Some(vec!["wanted".to_owned()]));
        assert_eq!(snapshots[0].source, source);
    }
}

/// Resolves a TPTP include path, trying multiple candidate roots.
///
/// Resolution order:
/// 1. `$TPTP/file_name`  (if the env-var root is provided)
/// 2. Walk up from `base_dir` looking for the first ancestor that contains
///    an `Axioms/` subdirectory, then try `<ancestor>/file_name`.  This
///    auto-detects the TPTP root even when `$TPTP` is set to a wrong value
///    (e.g. `.../Problems/` instead of `.../TPTP-v9.2.1/`).
/// 3. `base_dir/file_name`  (last resort)
///
/// Returns the best candidate path (the first existing one, or the last
/// candidate if none exist) together with the list of every path tried.
fn resolve_path(
    file_name: &str,
    base_dir: &Path,
    tptp_root: Option<&Path>,
) -> (PathBuf, Vec<PathBuf>) {
    let mut tried: Vec<PathBuf> = Vec::new();

    // 1. $TPTP/file_name
    if let Some(root) = tptp_root {
        let p = root.join(file_name);
        tried.push(p.clone());
        if p.exists() {
            return (p, tried);
        }
    }

    // 2. Walk up from base_dir, find the first ancestor with Axioms/
    let mut dir = base_dir.to_path_buf();
    loop {
        if dir.join("Axioms").is_dir() {
            let p = dir.join(file_name);
            if !tried.contains(&p) {
                tried.push(p.clone());
            }
            if p.exists() {
                return (p, tried);
            }
            break;
        }
        if !dir.pop() {
            break;
        }
    }

    // 3. base_dir/file_name
    let fallback = base_dir.join(file_name);
    if !tried.contains(&fallback) {
        tried.push(fallback.clone());
    }
    (fallback, tried)
}
