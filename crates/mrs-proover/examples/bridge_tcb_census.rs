//! Branch-only Verus proof-bridge TCB census.
//!
//! This diagnostic example reads the selected V27 certified-DAG cohort and
//! measures producer annotations on archived TPTP proofs/problems when the
//! pinned roots are present. If a configured root or file is absent, the row is
//! emitted explicitly as `unmeasured` with no fabricated metrics. It does not
//! invoke Verus, certify proofs, or upgrade any trusted boundary.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use mrs_proover::load::load_with_problem;
use mrs_tptp::{AtomicWord, GeneralTerm};

fn main() {
    if let Err(error) = run() {
        eprintln!("bridge_tcb_census: {error}");
        std::process::exit(1);
    }
}

struct Config {
    cohort: PathBuf,
    out_dir: PathBuf,
    limit: Option<usize>,
    roots: HashMap<String, RootPair>,
}

#[derive(Clone)]
struct RootPair {
    proofs: PathBuf,
    problems: PathBuf,
}

struct CohortRow {
    edition: String,
    division: String,
    problem: String,
    strict_verdict: String,
    formal_status: String,
    audit_detail: String,
}

struct RootState {
    proofs: PathBuf,
    problems: PathBuf,
    proof_root_present: bool,
    problem_root_present: bool,
}

impl RootState {
    fn new(root: &RootPair) -> Self {
        Self {
            proofs: root.proofs.clone(),
            problems: root.problems.clone(),
            proof_root_present: root.proofs.is_dir(),
            problem_root_present: root.problems.is_dir(),
        }
    }

    fn proof_status(&self) -> &'static str {
        if self.proof_root_present {
            "present"
        } else {
            "missing"
        }
    }

    fn problem_status(&self) -> &'static str {
        if self.problem_root_present {
            "present"
        } else {
            "missing"
        }
    }
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    fs::create_dir_all(&config.out_dir)
        .map_err(|e| format!("cannot create output directory: {e}"))?;

    let cohort_text = fs::read_to_string(&config.cohort)
        .map_err(|e| format!("cannot read cohort {}: {e}", config.cohort.display()))?;
    let cohort = parse_cohort(&cohort_text)?;

    let mut root_states: HashMap<String, RootState> = HashMap::new();
    for (edition, root) in &config.roots {
        root_states.insert(edition.clone(), RootState::new(root));
    }

    let mut rows = Vec::new();
    let mut measured = 0usize;
    let mut unmeasured = 0usize;
    let mut processed = 0usize;
    for item in &cohort {
        if let Some(limit) = config.limit
            && processed >= limit
        {
            break;
        }
        let state = root_states
            .get(&item.edition)
            .ok_or_else(|| format!("no roots configured for edition {}", item.edition))?;

        let (census_status, reason, detail, metrics) = if !state.proof_root_present {
            (
                "unmeasured",
                "missing_proof_root",
                format!("proof root does not exist: {}", state.proofs.display()),
                None,
            )
        } else if !state.problem_root_present {
            (
                "unmeasured",
                "missing_problem_root",
                format!("problem root does not exist: {}", state.problems.display()),
                None,
            )
        } else {
            let proof_path = state
                .proofs
                .join(&item.division)
                .join(format!("{}.s", item.problem));
            if !proof_path.is_file() {
                (
                    "unmeasured",
                    "missing_proof_file",
                    format!("proof file does not exist: {}", proof_path.display()),
                    None,
                )
            } else {
                match load_with_problem(&proof_path, Some(&state.problems), None) {
                    Ok(job) => {
                        if job.problem.is_none() {
                            (
                                "unmeasured",
                                "missing_problem_file",
                                format!("no linked problem resolved for {}", proof_path.display()),
                                None,
                            )
                        } else {
                            ("measured", "", String::new(), Some(measure_job(&job)))
                        }
                    }
                    Err(error) => ("unmeasured", "load_error", error.to_string(), None),
                }
            }
        };

        match metrics {
            Some(_) => measured += 1,
            None => unmeasured += 1,
        }

        let mut row = Row::new();
        row.s("edition", &item.edition)
            .s("division", &item.division)
            .s("problem", &item.problem)
            .s("strict_verdict", &item.strict_verdict)
            .s("formal_status", &item.formal_status)
            .s("audit_detail", &item.audit_detail)
            .s("proof_root_status", state.proof_status())
            .s("problem_root_status", state.problem_status())
            .s("census_status", census_status)
            .s("census_reason", reason)
            .s("census_detail", detail);
        push_metric_cells(&mut row, metrics.as_ref());
        rows.push(row.tsv());

        processed += 1;
        if processed.is_multiple_of(50) {
            eprintln!("bridge_tcb_census: processed {processed}/{}", cohort.len());
        }
    }

    let header = census_header();
    write_tsv(&config.out_dir.join("census.tsv"), &header, &rows)?;
    eprintln!(
        "bridge_tcb_census: wrote {} rows ({} measured, {} unmeasured) to {}",
        rows.len(),
        measured,
        unmeasured,
        config.out_dir.display()
    );
    Ok(())
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cohort = None;
    let mut out_dir = None;
    let mut limit = None;
    let mut roots: HashMap<String, (Option<PathBuf>, Option<PathBuf>)> = HashMap::new();
    let mut i = 0usize;
    while i < args.len() {
        let key = args[i].as_str();
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--cohort" => cohort = Some(PathBuf::from(value)),
            "--out" => out_dir = Some(PathBuf::from(value)),
            "--limit" => {
                limit = Some(
                    value
                        .parse::<usize>()
                        .map_err(|e| format!("invalid --limit {value}: {e}"))?,
                );
            }
            "--casc30-proofs" => {
                roots.entry("casc-30".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc30-problems" => {
                roots.entry("casc-30".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            "--casc-j12-proofs" => {
                roots.entry("casc-j12".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc-j12-problems" => {
                roots.entry("casc-j12".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            "--casc-j13-proofs" => {
                roots.entry("casc-j13".to_string()).or_default().0 = Some(PathBuf::from(value));
            }
            "--casc-j13-problems" => {
                roots.entry("casc-j13".to_string()).or_default().1 = Some(PathBuf::from(value));
            }
            _ => return Err(format!("unknown argument {key}")),
        }
        i += 2;
    }
    let mut complete = HashMap::new();
    for (edition, (proofs, problems)) in roots {
        let (Some(proofs), Some(problems)) = (proofs, problems) else {
            return Err(format!("incomplete roots for {edition}"));
        };
        complete.insert(edition, RootPair { proofs, problems });
    }
    Ok(Config {
        cohort: cohort.ok_or("missing --cohort")?,
        out_dir: out_dir.ok_or("missing --out")?,
        limit,
        roots: complete,
    })
}

fn parse_cohort(text: &str) -> Result<Vec<CohortRow>, String> {
    let mut rows = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if line_no == 0 {
            if line
                != "edition\tdivision\tproblem\tstrict_verdict\tformal_status\taudit_detail\tchecked_nodes\telapsed_ms\tproof_nodes\tproof_bytes"
            {
                return Err("cohort has unexpected header".into());
            }
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 10 {
            return Err(format!(
                "cohort line {} has {} columns, expected 10",
                line_no + 1,
                cols.len()
            ));
        }
        rows.push(CohortRow {
            edition: cols[0].to_string(),
            division: cols[1].to_string(),
            problem: cols[2].to_string(),
            strict_verdict: cols[3].to_string(),
            formal_status: cols[4].to_string(),
            audit_detail: cols[5].to_string(),
        });
    }
    Ok(rows)
}

#[derive(Default)]
struct ProofMetrics {
    proof_bytes: usize,
    problem_bytes: usize,
    proof_formulas: usize,
    proof_fof_formulas: usize,
    proof_cnf_formulas: usize,
    proof_other_formulas: usize,
    proof_type_formulas: usize,
    annotated_formulas: usize,
    inference_source_formulas: usize,
    inference_rule_formulas: usize,
    parent_refs_illformed_formulas: usize,
    file_source_formulas: usize,
    status_annotations: usize,
    new_symbols_annotations: usize,
    avatar_context_annotations: usize,
    avatar_split_annotations: usize,
    avatar_component_annotations: usize,
    avatar_branch_annotations: usize,
    avatar_sat_annotations: usize,
    sat_backed_annotations: usize,
    demodulation_steps_annotations: usize,
    demodulation_steps_total: usize,
    ac_witness_annotations: usize,
    skolemize_annotations: usize,
    introduced_source_formulas: usize,
    introduced_definition_formulas: usize,
    other_source_formulas: usize,
    rule_demodulation: usize,
    rule_resolution: usize,
    rule_superposition: usize,
    rule_equality_resolution: usize,
    rule_factoring: usize,
    rule_equality_factoring: usize,
    rule_subsumption_resolution: usize,
    rule_cnf_transformation: usize,
    rule_fof_nnf_transformation: usize,
    rule_skolemisation: usize,
    rule_negated_conjecture: usize,
    rule_assume_negation: usize,
    rule_avatar_split: usize,
    rule_avatar_component: usize,
    rule_avatar_branch: usize,
    rule_avatar_sat: usize,
    rule_sat_backed: usize,
    rule_ac_superposition: usize,
    rule_ac_resolution: usize,
    rule_ac_normalization: usize,
    rule_definition_renaming: usize,
    rule_condensation: usize,
    rule_goal_transformation: usize,
    rule_other: usize,
}

fn measure_job(job: &mrs_proover::load::LoadedJob) -> ProofMetrics {
    let mut metrics = ProofMetrics {
        proof_bytes: job.proof_text.len(),
        problem_bytes: job
            .problem
            .as_ref()
            .map(|problem| problem.source().len())
            .unwrap_or(0),
        ..ProofMetrics::default()
    };
    let proof = job.proof.problem();
    metrics.proof_formulas = proof.formulas.len();
    for formula in &proof.formulas {
        if formula.is_fof() {
            metrics.proof_fof_formulas += 1;
        } else if formula.is_cnf() {
            metrics.proof_cnf_formulas += 1;
        } else {
            metrics.proof_other_formulas += 1;
        }
        if formula.role().is_type_declaration() {
            metrics.proof_type_formulas += 1;
        }
        let Some(annotations) = formula.annotations() else {
            continue;
        };
        metrics.annotated_formulas += 1;
        if let Some(rule) = annotations.inference_rule() {
            metrics.inference_rule_formulas += 1;
            match rule {
                "demodulation" => metrics.rule_demodulation += 1,
                "resolution" => metrics.rule_resolution += 1,
                "superposition" => metrics.rule_superposition += 1,
                "equality_resolution" => metrics.rule_equality_resolution += 1,
                "factoring" | "factor" => metrics.rule_factoring += 1,
                "equality_factoring" => metrics.rule_equality_factoring += 1,
                "subsumption_resolution" | "ssi" | "mrr" => {
                    metrics.rule_subsumption_resolution += 1
                }
                "cnf_transformation" => metrics.rule_cnf_transformation += 1,
                "fof_nnf_transformation" | "fof_nnf" | "nnf_transformation" => {
                    metrics.rule_fof_nnf_transformation += 1
                }
                "skolemisation" => metrics.rule_skolemisation += 1,
                "negated_conjecture" => metrics.rule_negated_conjecture += 1,
                "assume_negation" => metrics.rule_assume_negation += 1,
                "avatar_split_clause" => metrics.rule_avatar_split += 1,
                "avatar_component_clause" => metrics.rule_avatar_component += 1,
                "avatar_branch_refutation" => metrics.rule_avatar_branch += 1,
                "avatar_sat_refutation" => metrics.rule_avatar_sat += 1,
                "sat_backed_refutation" => metrics.rule_sat_backed += 1,
                "ac_superposition" => metrics.rule_ac_superposition += 1,
                "ac_resolution" => metrics.rule_ac_resolution += 1,
                "ac_normalization" => metrics.rule_ac_normalization += 1,
                "definition_renaming" => metrics.rule_definition_renaming += 1,
                "condensation" | "con" => metrics.rule_condensation += 1,
                "goal_transformation" => metrics.rule_goal_transformation += 1,
                _ => metrics.rule_other += 1,
            }
        }
        if !annotations.parent_refs_well_formed() {
            metrics.parent_refs_illformed_formulas += 1;
        }
        if annotations.status().is_some() {
            metrics.status_annotations += 1;
        }
        if !annotations.new_symbols().is_empty() {
            metrics.new_symbols_annotations += 1;
        }
        if !annotations.avatar_context().is_empty() {
            metrics.avatar_context_annotations += 1;
        }
        if annotations.avatar_split().is_some() {
            metrics.avatar_split_annotations += 1;
        }
        if annotations.avatar_component().is_some() {
            metrics.avatar_component_annotations += 1;
        }
        if annotations.avatar_branch().is_some() {
            metrics.avatar_branch_annotations += 1;
        }
        if annotations.avatar_sat().is_some() {
            metrics.avatar_sat_annotations += 1;
        }
        if annotations.sat_backed().is_some() {
            metrics.sat_backed_annotations += 1;
        }
        if let Some(steps) = annotations.demodulation_steps() {
            metrics.demodulation_steps_annotations += 1;
            metrics.demodulation_steps_total += steps.len();
        }
        if annotations.ac_witness().is_some() {
            metrics.ac_witness_annotations += 1;
        }
        if annotations.skolemize_info().is_some() {
            metrics.skolemize_annotations += 1;
        }
        match &annotations.source {
            GeneralTerm::Function(AtomicWord::Lower("inference"), _) => {
                metrics.inference_source_formulas += 1;
            }
            GeneralTerm::Function(AtomicWord::Lower("file"), _) => {
                metrics.file_source_formulas += 1;
            }
            GeneralTerm::Function(AtomicWord::Lower("introduced"), _) => {
                metrics.introduced_source_formulas += 1;
                if is_introduced_definition_source(&annotations.source) {
                    metrics.introduced_definition_formulas += 1;
                }
            }
            _ => metrics.other_source_formulas += 1,
        }
    }
    metrics
}

fn is_introduced_definition_source(source: &GeneralTerm<'_>) -> bool {
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = source else {
        return false;
    };
    args.first().is_some_and(|term| {
        matches!(
            term,
            GeneralTerm::Word(AtomicWord::Lower("definition"))
                | GeneralTerm::Word(AtomicWord::SingleQuoted("definition"))
        )
    })
}

fn push_metric_cells(row: &mut Row, metrics: Option<&ProofMetrics>) {
    macro_rules! push_metric {
        ($name:literal, $field:ident) => {
            row.s(
                $name,
                match metrics {
                    Some(metrics) => metrics.$field.to_string(),
                    None => String::new(),
                },
            );
        };
    }
    push_metric!("proof_bytes", proof_bytes);
    push_metric!("problem_bytes", problem_bytes);
    push_metric!("proof_formulas", proof_formulas);
    push_metric!("proof_fof_formulas", proof_fof_formulas);
    push_metric!("proof_cnf_formulas", proof_cnf_formulas);
    push_metric!("proof_other_formulas", proof_other_formulas);
    push_metric!("proof_type_formulas", proof_type_formulas);
    push_metric!("annotated_formulas", annotated_formulas);
    push_metric!("inference_source_formulas", inference_source_formulas);
    push_metric!("inference_rule_formulas", inference_rule_formulas);
    push_metric!(
        "parent_refs_illformed_formulas",
        parent_refs_illformed_formulas
    );
    push_metric!("file_source_formulas", file_source_formulas);
    push_metric!("status_annotations", status_annotations);
    push_metric!("new_symbols_annotations", new_symbols_annotations);
    push_metric!("avatar_context_annotations", avatar_context_annotations);
    push_metric!("avatar_split_annotations", avatar_split_annotations);
    push_metric!("avatar_component_annotations", avatar_component_annotations);
    push_metric!("avatar_branch_annotations", avatar_branch_annotations);
    push_metric!("avatar_sat_annotations", avatar_sat_annotations);
    push_metric!("sat_backed_annotations", sat_backed_annotations);
    push_metric!(
        "demodulation_steps_annotations",
        demodulation_steps_annotations
    );
    push_metric!("demodulation_steps_total", demodulation_steps_total);
    push_metric!("ac_witness_annotations", ac_witness_annotations);
    push_metric!("skolemize_annotations", skolemize_annotations);
    push_metric!("introduced_source_formulas", introduced_source_formulas);
    push_metric!(
        "introduced_definition_formulas",
        introduced_definition_formulas
    );
    push_metric!("other_source_formulas", other_source_formulas);
    push_metric!("rule_demodulation", rule_demodulation);
    push_metric!("rule_resolution", rule_resolution);
    push_metric!("rule_superposition", rule_superposition);
    push_metric!("rule_equality_resolution", rule_equality_resolution);
    push_metric!("rule_factoring", rule_factoring);
    push_metric!("rule_equality_factoring", rule_equality_factoring);
    push_metric!("rule_subsumption_resolution", rule_subsumption_resolution);
    push_metric!("rule_cnf_transformation", rule_cnf_transformation);
    push_metric!("rule_fof_nnf_transformation", rule_fof_nnf_transformation);
    push_metric!("rule_skolemisation", rule_skolemisation);
    push_metric!("rule_negated_conjecture", rule_negated_conjecture);
    push_metric!("rule_assume_negation", rule_assume_negation);
    push_metric!("rule_avatar_split", rule_avatar_split);
    push_metric!("rule_avatar_component", rule_avatar_component);
    push_metric!("rule_avatar_branch", rule_avatar_branch);
    push_metric!("rule_avatar_sat", rule_avatar_sat);
    push_metric!("rule_sat_backed", rule_sat_backed);
    push_metric!("rule_ac_superposition", rule_ac_superposition);
    push_metric!("rule_ac_resolution", rule_ac_resolution);
    push_metric!("rule_ac_normalization", rule_ac_normalization);
    push_metric!("rule_definition_renaming", rule_definition_renaming);
    push_metric!("rule_condensation", rule_condensation);
    push_metric!("rule_goal_transformation", rule_goal_transformation);
    push_metric!("rule_other", rule_other);
}

fn census_header() -> Vec<&'static str> {
    let mut row = Row::new();
    row.s("edition", "")
        .s("division", "")
        .s("problem", "")
        .s("strict_verdict", "")
        .s("formal_status", "")
        .s("audit_detail", "")
        .s("proof_root_status", "")
        .s("problem_root_status", "")
        .s("census_status", "")
        .s("census_reason", "")
        .s("census_detail", "");
    push_metric_cells(&mut row, None);
    row.header()
}

struct Row {
    cells: Vec<(&'static str, String)>,
}

impl Row {
    fn new() -> Self {
        Self { cells: Vec::new() }
    }

    fn s(&mut self, name: &'static str, value: impl ToString) -> &mut Self {
        self.cells.push((name, value.to_string()));
        self
    }

    fn header(&self) -> Vec<&'static str> {
        self.cells.iter().map(|(name, _)| *name).collect()
    }

    fn tsv(&self) -> String {
        self.cells
            .iter()
            .map(|(_, value)| escape_tsv(value))
            .collect::<Vec<_>>()
            .join("\t")
    }
}

fn escape_tsv(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '\t' | '\n' | '\r' => ' ',
            _ => c,
        })
        .collect()
}

fn write_tsv(path: &Path, header: &[&str], rows: &[String]) -> Result<(), String> {
    let mut out = String::new();
    out.push_str(&header.join("\t"));
    out.push('\n');
    for row in rows {
        out.push_str(row);
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
