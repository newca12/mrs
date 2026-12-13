//! The shared parse → lower → include → clausify pipeline.
//!
//! Both the `mrs` binary and the offline pre-phase dumper in `mrs-bench` need
//! the exact clause set the search will see. Keeping one implementation is not a
//! convenience: the dumper's feature vector is only a description of the search's
//! real input if it is computed from the same clauses, and a second copy of the
//! clausification loop is a permanent invitation for the two to drift.

use std::path::Path;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mrs_core::Formula;
use mrs_core::clause::{Clause, ClauseSource};
use mrs_proover::load::IncludeSourceSnapshot;

use crate::lowering::LoweredProblem;
#[cfg(test)]
use crate::lowering::lower_problem;
use mrs_prephase::MetaInput;
use mrs_tptp::TPTPProblem;

/// A problem lowered and clausified, together with the metadata the pre-phase
/// needs and the non-clausal proof steps that document the translation.
pub struct Prepared {
    /// Wall costs for the exact shared preparation path (not search time).
    pub timings: PreparationTimings,
    pub lowered: LoweredProblem,
    /// Input clauses plus the clauses of every axiom, plus the negated
    /// conjecture. This is what the search is handed.
    pub clauses: Vec<Clause>,
    /// NNF / Skolemization / conjecture-negation steps, for the TSTP proof.
    pub provenance: Vec<Clause>,
    pub meta: MetaInput,
    /// Include resolution errors are retained so callers can warn the user or
    /// mark a corpus row as a partial input instead of silently analysing it.
    pub include_error: Option<String>,
    /// Exact selected include source snapshot, populated for strict self-check.
    pub include_source_snapshots: Vec<IncludeSourceSnapshot>,
    #[allow(dead_code)] // read by the pre-phase wiring added below
    pub has_conjecture: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PreparationTimings {
    pub lowering: Duration,
    pub includes: Duration,
    pub clausification: Duration,
}

/// Lower and clausify an already-parsed problem.
///
/// `problem_path` is used only to resolve `%include` directives; pass `None` to
/// disable include resolution. The CLI uses a virtual stdin path and explicit
/// include root when it needs to resolve includes from stdin.
#[allow(dead_code)] // public library compatibility API; CLI uses prepare_until
pub fn prepare(
    problem: &TPTPProblem<'_>,
    problem_path: Option<&str>,
    input_bytes: Option<u64>,
) -> Prepared {
    prepare_until(problem, problem_path, input_bytes, None)
        .expect("unbounded preparation cannot exhaust a deadline")
}

/// Cooperative preparation: never return a partial clause set on expiry.
/// Checks occur between stages, per lowering formula, and per clausified
/// formula; a single formula's internal lowering/clausification traversal
/// still has its own resource-containment needs.
pub fn prepare_until(
    problem: &TPTPProblem<'_>,
    problem_path: Option<&str>,
    input_bytes: Option<u64>,
    deadline: Option<Instant>,
) -> Result<Prepared, PreparationTimeout> {
    prepare_until_with_include_snapshots(problem, problem_path, None, input_bytes, deadline, false)
}

/// Prepare the problem and optionally retain the exact include sources and
/// selection identities consumed by this preparation pass.
pub fn prepare_until_with_include_snapshots(
    problem: &TPTPProblem<'_>,
    problem_path: Option<&str>,
    include_root: Option<&Path>,
    input_bytes: Option<u64>,
    deadline: Option<Instant>,
    capture_include_snapshots: bool,
) -> Result<Prepared, PreparationTimeout> {
    check_deadline(deadline)?;
    let stage = Instant::now();
    let mut lowered =
        crate::lowering::lower_problem_until(problem, deadline).map_err(|_| PreparationTimeout)?;
    let lowering = stage.elapsed();
    check_deadline(deadline)?;

    let mut meta = MetaInput {
        input_bytes,
        dialect: predominant_dialect(problem),
        n_includes: problem.includes.len(),
        n_input_formulas: problem.formulas.len(),
        ..MetaInput::default()
    };
    for formula in &problem.formulas {
        let role = formula.role();
        if role.is_type_declaration() {
            meta.n_type_formulas += 1;
        } else {
            match role {
                mrs_tptp::FormulaRole::Conjecture | mrs_tptp::FormulaRole::NegatedConjecture => {
                    meta.n_conjecture_formulas += 1;
                }
                mrs_tptp::FormulaRole::Definition => meta.n_definition_formulas += 1,
                _ => {}
            }
        }
        if matches!(formula, mrs_tptp::AnnotatedFormula::CNF(_)) {
            meta.n_input_cnf_clauses += 1;
        }
    }

    let stage = Instant::now();
    let mut include_source_snapshots = Vec::new();
    let include_error = if !problem.includes.is_empty()
        && let Some(path) = problem_path
    {
        let (base_dir, main_source_path, capture_snapshots) = if path == "-" {
            let base_dir = include_root.unwrap_or(Path::new("."));
            let main_source_path = include_root
                .map(|root| root.join("stdin.p"))
                .unwrap_or_else(|| PathBuf::from("stdin.p"));
            (
                base_dir,
                main_source_path,
                capture_include_snapshots && include_root.is_some(),
            )
        } else {
            let main_source_path = Path::new(path);
            (
                main_source_path.parent().unwrap_or(Path::new(".")),
                main_source_path.to_path_buf(),
                capture_include_snapshots,
            )
        };
        let tptp_root: Option<PathBuf> = std::env::var("TPTP").ok().map(PathBuf::from);
        // Keep the established behavior of searching the resolvable top-level
        // formulas after an include failure, but surface that the view is partial.
        let resolution = if capture_snapshots {
            crate::include::resolve_and_lower_with_snapshot_until(
                problem,
                &mut lowered,
                &main_source_path,
                base_dir,
                tptp_root.as_deref(),
                &mut include_source_snapshots,
                deadline,
            )
        } else {
            crate::include::resolve_and_lower_until(
                problem,
                &mut lowered,
                base_dir,
                tptp_root.as_deref(),
                deadline,
            )
        };
        match resolution {
            Err(crate::include::IncludeError::DeadlineExceeded) => return Err(PreparationTimeout),
            Err(error) => Some(error.to_string()),
            Ok(()) => None,
        }
    } else {
        None
    };
    let includes = stage.elapsed();
    check_deadline(deadline)?;

    let stage = Instant::now();
    let (clauses, provenance) = clausify_until(&mut lowered, deadline)?;
    let clausification = stage.elapsed();
    let has_conjecture = !lowered.conjectures.is_empty();
    Ok(Prepared {
        timings: PreparationTimings {
            lowering,
            includes,
            clausification,
        },
        lowered,
        clauses,
        provenance,
        meta,
        include_error,
        include_source_snapshots,
        has_conjecture,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationTimeout;

fn check_deadline(deadline: Option<Instant>) -> Result<(), PreparationTimeout> {
    if deadline.is_some_and(|limit| Instant::now() >= limit) {
        Err(PreparationTimeout)
    } else {
        Ok(())
    }
}

/// Clausify a lowered problem into the clause set the search sees.
///
/// Conjectures are negated (refutation-based proving: `axioms ∧ ¬P` must be
/// unsatisfiable), negated-goal clauses carry `distance == 0` so the
/// goal-directed heuristics treat them as goal-connected, and the
/// FOF-level translation steps are returned separately as proof provenance rather
/// than entering the search.
#[allow(dead_code)] // public library compatibility API
pub fn clausify(lowered: &mut LoweredProblem) -> (Vec<Clause>, Vec<Clause>) {
    clausify_until(lowered, None).expect("unbounded clausification cannot exhaust a deadline")
}

pub fn clausify_until(
    lowered: &mut LoweredProblem,
    deadline: Option<Instant>,
) -> Result<(Vec<Clause>, Vec<Clause>), PreparationTimeout> {
    check_deadline(deadline)?;
    let mut id_gen = lowered.id_gen.clone();
    let mut all_clauses: Vec<Clause> = lowered
        .cnf_clauses
        .iter()
        .map(|c| {
            let is_negated_conjecture = matches!(
                &c.source,
                ClauseSource::Input { role, .. } if role == "negated_conjecture"
            );
            c.clone()
                .with_distance(if is_negated_conjecture { 0 } else { 100 })
        })
        .collect();
    let mut provenance: Vec<Clause> = Vec::new();

    for formula in &lowered.axioms {
        check_deadline(deadline)?;
        let leaf_source = ClauseSource::Input {
            name: formula.name.clone(),
            role: formula.role.clone(),
        };
        let (steps, clauses) = mrs_cnf::clausify_with_provenance_until(
            &formula.formula,
            &mut lowered.symbols,
            &mut id_gen,
            &formula.name,
            leaf_source,
            None,
            deadline,
        )
        .map_err(|_| PreparationTimeout)?;
        provenance.extend(steps);
        all_clauses.extend(clauses.into_iter().map(|c| c.with_distance(100)));
    }

    for formula in &lowered.conjectures {
        check_deadline(deadline)?;
        let conjecture_leaf = id_gen.next();
        provenance.push(Clause::new_formula_step(
            conjecture_leaf,
            formula.formula.clone(),
            ClauseSource::Input {
                name: formula.name.clone(),
                role: "conjecture".to_string(),
            },
        ));
        let negated = Formula::neg(formula.formula.clone());
        let (steps, clauses) = mrs_cnf::clausify_with_provenance_until(
            &negated,
            &mut lowered.symbols,
            &mut id_gen,
            &formula.name,
            ClauseSource::Inference {
                rule: "negated_conjecture",
                parents: vec![conjecture_leaf].into(),
            },
            None,
            deadline,
        )
        .map_err(|_| PreparationTimeout)?;
        provenance.extend(steps);
        all_clauses.extend(clauses.into_iter().map(|c| c.with_distance(0)));
    }

    check_deadline(deadline)?;
    Ok((all_clauses, provenance))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_preparation_returns_no_partial_problem() {
        let problem = mrs_tptp::parse_tptp("fof(a,axiom,p). fof(g,conjecture,p).").unwrap();
        assert!(matches!(
            prepare_until(&problem, None, None, Some(Instant::now())),
            Err(PreparationTimeout)
        ));
        let prepared = prepare_until(&problem, None, None, None).unwrap();
        assert!(!prepared.clauses.is_empty());
        let mut lowered = lower_problem(&problem);
        assert!(clausify_until(&mut lowered, Some(Instant::now())).is_err());
    }

    #[test]
    fn preparation_retains_the_selected_include_sources_for_self_check() {
        let directory = tempfile::tempdir().unwrap();
        let include_source = "cnf(wanted,axiom,p). cnf(unselected,axiom,q).\n";
        std::fs::write(directory.path().join("selected.ax"), include_source).unwrap();
        let problem = mrs_tptp::parse_tptp("include('selected.ax',[wanted]).").unwrap();
        let main_path = directory.path().join("problem.p");
        let main_path = main_path.to_string_lossy();

        let prepared = prepare_until_with_include_snapshots(
            &problem,
            Some(&main_path),
            None,
            None,
            None,
            true,
        )
        .unwrap();

        assert_eq!(prepared.include_source_snapshots.len(), 1);
        assert_eq!(
            prepared.include_source_snapshots[0].requested_path,
            "selected.ax"
        );
        assert_eq!(
            prepared.include_source_snapshots[0].selection,
            Some(vec!["wanted".to_owned()])
        );
        assert_eq!(prepared.include_source_snapshots[0].source, include_source);
        assert_eq!(prepared.lowered.cnf_clauses.len(), 1);
    }

    #[test]
    fn stdin_preparation_uses_include_root_for_resolution_and_snapshot_identity() {
        let directory = tempfile::tempdir().unwrap();
        let include_source = "cnf(wanted,axiom,p). cnf(unselected,axiom,q).\n";
        std::fs::write(directory.path().join("selected.ax"), include_source).unwrap();
        let problem = mrs_tptp::parse_tptp("include('selected.ax',[wanted]).").unwrap();

        let prepared = prepare_until_with_include_snapshots(
            &problem,
            Some("-"),
            Some(directory.path()),
            None,
            None,
            true,
        )
        .unwrap();

        assert_eq!(prepared.include_source_snapshots.len(), 1);
        assert_eq!(
            prepared.include_source_snapshots[0].including_path,
            directory.path().join("stdin.p")
        );
        assert_eq!(
            prepared.include_source_snapshots[0].resolved_path,
            directory.path().join("selected.ax")
        );
        assert_eq!(prepared.include_source_snapshots[0].source, include_source);
        assert_eq!(prepared.lowered.cnf_clauses.len(), 1);
    }
}

fn predominant_dialect(problem: &TPTPProblem<'_>) -> String {
    use std::collections::HashMap;
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for formula in &problem.formulas {
        let name = match formula {
            mrs_tptp::AnnotatedFormula::THF(_) => "THF",
            mrs_tptp::AnnotatedFormula::TFF(_) => "TFF",
            mrs_tptp::AnnotatedFormula::FOF(_) => "FOF",
            mrs_tptp::AnnotatedFormula::TCF(_) => "TCF",
            mrs_tptp::AnnotatedFormula::CNF(_) => "CNF",
            mrs_tptp::AnnotatedFormula::TPI(_) => "TPI",
        };
        *counts.entry(name).or_insert(0) += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(name, _)| name.to_string())
        .unwrap_or_else(|| "CNF".to_string())
}
