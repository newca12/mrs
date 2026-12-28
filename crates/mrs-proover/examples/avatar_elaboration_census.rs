//! Branch-only static census of AVATAR-bearing archived proofs.
//!
//! This diagnostic parses archived TPTP proof files and records producer
//! AVATAR annotations, marker names, branch contexts, SAT payload presence,
//! and AVATAR SAT-root ancestor-closure sizes. It does not invoke the Verus
//! bridge, check proofs, or change production verification behavior.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use mrs_tptp::{AnnotatedFormula, TPTPProblem};

fn main() {
    if let Err(error) = run() {
        eprintln!("avatar_elaboration_census: {error}");
        std::process::exit(1);
    }
}

struct Config {
    audit: PathBuf,
    out_dir: PathBuf,
    roots: HashMap<String, RootPair>,
}

#[derive(Clone)]
struct RootPair {
    proofs: PathBuf,
    problems: PathBuf,
}

struct AuditRow {
    edition: String,
    division: String,
    problem: String,
    strict_verdict: String,
    formal_status: String,
    audit_detail: String,
    checked_nodes: String,
    elapsed_ms: String,
    proof_nodes: String,
    proof_bytes: String,
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut audit = None;
    let mut out_dir = None;
    let mut roots: HashMap<String, (Option<PathBuf>, Option<PathBuf>)> = HashMap::new();
    let mut i = 0usize;
    while i < args.len() {
        let key = args[i].as_str();
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--audit" => audit = Some(PathBuf::from(value)),
            "--out" => out_dir = Some(PathBuf::from(value)),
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
        audit: audit.ok_or("missing --audit")?,
        out_dir: out_dir.ok_or("missing --out")?,
        roots: complete,
    })
}

fn parse_audit(path: &Path) -> Result<Vec<AuditRow>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut rows = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 10 {
            return Err(format!(
                "{}:{} has {} columns, expected 10",
                path.display(),
                line_no + 1,
                cols.len()
            ));
        }
        rows.push(AuditRow {
            edition: cols[0].to_string(),
            division: cols[1].to_string(),
            problem: cols[2].to_string(),
            strict_verdict: cols[3].to_string(),
            formal_status: cols[4].to_string(),
            audit_detail: cols[5].to_string(),
            checked_nodes: cols[6].to_string(),
            elapsed_ms: cols[7].to_string(),
            proof_nodes: cols[8].to_string(),
            proof_bytes: cols[9].to_string(),
        });
    }
    Ok(rows)
}

fn is_avatar_rule(rule: &str) -> bool {
    matches!(
        rule,
        "avatar_split_clause"
            | "avatar_component_clause"
            | "avatar_branch_refutation"
            | "avatar_sat_refutation"
    )
}

fn annotated_formula_has_avatar_annotation(formula: &AnnotatedFormula<'_>) -> bool {
    let Some(annotations) = formula.annotations() else {
        return false;
    };
    !annotations.avatar_context().is_empty()
        || annotations.avatar_split().is_some()
        || annotations.avatar_component().is_some()
        || annotations.avatar_branch().is_some()
        || annotations.avatar_sat().is_some()
}

fn is_avatar_rule_formula(formula: &AnnotatedFormula<'_>) -> bool {
    formula
        .annotations()
        .and_then(|annotations| annotations.inference_rule())
        .is_some_and(is_avatar_rule)
}

#[derive(Default)]
struct Metrics {
    proof_bytes: usize,
    problem_bytes: u64,
    proof_formulas: usize,
    proof_cnf_formulas: usize,
    proof_fof_formulas: usize,
    proof_other_formulas: usize,
    avatar_rule_nodes: usize,
    avatar_split_nodes: usize,
    avatar_component_nodes: usize,
    avatar_branch_nodes: usize,
    avatar_sat_nodes: usize,
    avatar_context_annotations: usize,
    avatar_split_metadata_ok: usize,
    avatar_component_metadata_ok: usize,
    avatar_branch_metadata_ok: usize,
    avatar_sat_metadata_ok: usize,
    avatar_split_metadata_missing: usize,
    avatar_component_metadata_missing: usize,
    avatar_branch_metadata_missing: usize,
    avatar_sat_metadata_missing: usize,
    avatar_marker_vars_distinct: usize,
    avatar_split_components_total: usize,
    avatar_split_literal_assignments_total: usize,
    avatar_split_inherited_total: usize,
    avatar_split_max_components: usize,
    avatar_split_max_inherited: usize,
    avatar_component_with_marker: usize,
    avatar_branch_context_total: usize,
    avatar_branch_max_context: usize,
    avatar_sat_split_refs_total: usize,
    avatar_sat_branch_refs_total: usize,
    avatar_sat_max_split_refs: usize,
    avatar_sat_max_branch_refs: usize,
    avatar_sat_with_trace_nodes: usize,
    avatar_sat_without_trace_nodes: usize,
    avatar_sat_trace_frat_lrat_nodes: usize,
    avatar_sat_trace_lrat_nodes: usize,
    avatar_sat_trace_other_nodes: usize,
    avatar_sat_trace_clauses_total: usize,
    avatar_sat_trace_hex_chars_total: usize,
    avatar_sat_trace_original_ids_total: usize,
    avatar_ancestor_nodes: usize,
    avatar_ancestor_split_nodes: usize,
    avatar_ancestor_component_nodes: usize,
    avatar_ancestor_branch_nodes: usize,
    avatar_ancestor_sat_nodes: usize,
    avatar_ancestor_ordinary_nodes: usize,
    avatar_unreachable_rule_nodes: usize,
    duplicate_proof_node_names: usize,
    avatar_ancestor_parent_refs: usize,
    avatar_ancestor_missing_parent_refs: usize,
}

fn measure_proof(proof: &TPTPProblem<'_>, proof_bytes: usize) -> (Metrics, Vec<&'static str>) {
    let mut metrics = Metrics {
        proof_bytes,
        proof_formulas: proof.formulas.len(),
        ..Metrics::default()
    };
    let mut markers = HashSet::new();
    let mut name_to_index: HashMap<&str, usize> = HashMap::new();
    for (index, formula) in proof.formulas.iter().enumerate() {
        match name_to_index.entry(formula.name()) {
            std::collections::hash_map::Entry::Occupied(_) => {
                metrics.duplicate_proof_node_names += 1;
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(index);
            }
        }
        if formula.is_cnf() {
            metrics.proof_cnf_formulas += 1;
        } else if formula.is_fof() {
            metrics.proof_fof_formulas += 1;
        } else {
            metrics.proof_other_formulas += 1;
        }
    }

    let mut avatar_rule_indices = HashSet::new();
    let mut sat_root_indices = Vec::new();
    for (index, formula) in proof.formulas.iter().enumerate() {
        let Some(annotations) = formula.annotations() else {
            continue;
        };
        if !annotations.avatar_context().is_empty() {
            metrics.avatar_context_annotations += 1;
        }
        let Some(rule) = annotations.inference_rule() else {
            continue;
        };
        if !is_avatar_rule(rule) {
            continue;
        }
        avatar_rule_indices.insert(index);
        metrics.avatar_rule_nodes += 1;
        match rule {
            "avatar_split_clause" => {
                metrics.avatar_split_nodes += 1;
                if let Some(info) = annotations.avatar_split() {
                    metrics.avatar_split_metadata_ok += 1;
                    metrics.avatar_split_components_total += info.components.len();
                    metrics.avatar_split_inherited_total += info.inherited.len();
                    metrics.avatar_split_max_components = metrics
                        .avatar_split_max_components
                        .max(info.components.len());
                    metrics.avatar_split_max_inherited =
                        metrics.avatar_split_max_inherited.max(info.inherited.len());
                    for component in &info.components {
                        metrics.avatar_split_literal_assignments_total +=
                            component.literal_indices.len();
                        markers.insert(component.sat_var);
                    }
                    for inherited in &info.inherited {
                        markers.insert(*inherited);
                    }
                } else {
                    metrics.avatar_split_metadata_missing += 1;
                }
            }
            "avatar_component_clause" => {
                metrics.avatar_component_nodes += 1;
                if let Some(info) = annotations.avatar_component() {
                    metrics.avatar_component_metadata_ok += 1;
                    metrics.avatar_component_with_marker += 1;
                    markers.insert(info.sat_var);
                } else {
                    metrics.avatar_component_metadata_missing += 1;
                }
            }
            "avatar_branch_refutation" => {
                metrics.avatar_branch_nodes += 1;
                if let Some(info) = annotations.avatar_branch() {
                    metrics.avatar_branch_metadata_ok += 1;
                    metrics.avatar_branch_context_total += info.context.len();
                    metrics.avatar_branch_max_context =
                        metrics.avatar_branch_max_context.max(info.context.len());
                    for marker in &info.context {
                        markers.insert(*marker);
                    }
                } else {
                    metrics.avatar_branch_metadata_missing += 1;
                }
            }
            "avatar_sat_refutation" => {
                metrics.avatar_sat_nodes += 1;
                sat_root_indices.push(index);
                if let Some(info) = annotations.avatar_sat() {
                    metrics.avatar_sat_metadata_ok += 1;
                    metrics.avatar_sat_split_refs_total += info.split_nodes.len();
                    metrics.avatar_sat_branch_refs_total += info.branch_roots.len();
                    metrics.avatar_sat_max_split_refs = metrics
                        .avatar_sat_max_split_refs
                        .max(info.split_nodes.len());
                    metrics.avatar_sat_max_branch_refs = metrics
                        .avatar_sat_max_branch_refs
                        .max(info.branch_roots.len());
                    let has_trace_payload = info.trace_format.is_some()
                        || info.trace_variables.is_some()
                        || info.trace_digest.is_some()
                        || !info.trace_original_ids.is_empty()
                        || !info.trace_cited_indices.is_empty()
                        || !info.trace_clauses.is_empty()
                        || info.trace_bytes.is_some();
                    if has_trace_payload {
                        metrics.avatar_sat_with_trace_nodes += 1;
                        match info.trace_format {
                            Some("frat-lrat") => metrics.avatar_sat_trace_frat_lrat_nodes += 1,
                            Some("lrat") => metrics.avatar_sat_trace_lrat_nodes += 1,
                            Some(_) => metrics.avatar_sat_trace_other_nodes += 1,
                            None => {}
                        }
                        metrics.avatar_sat_trace_clauses_total += info.trace_clauses.len();
                        metrics.avatar_sat_trace_original_ids_total +=
                            info.trace_original_ids.len();
                        metrics.avatar_sat_trace_hex_chars_total +=
                            info.trace_bytes.map(str::len).unwrap_or(0);
                    } else {
                        metrics.avatar_sat_without_trace_nodes += 1;
                    }
                } else {
                    metrics.avatar_sat_metadata_missing += 1;
                }
            }
            _ => {}
        }
    }
    metrics.avatar_marker_vars_distinct = markers.len();

    // Prove the ancestor closure of every AVATAR SAT root over recorded proof
    // parent names. This is a static producer-DAG reachability count, not the
    // host bridge's expanded synthetic wire node count.
    let mut ancestors = HashSet::new();
    let mut stack = sat_root_indices.clone();
    while let Some(index) = stack.pop() {
        if !ancestors.insert(index) {
            continue;
        }
        let formula = &proof.formulas[index];
        let Some(annotations) = formula.annotations() else {
            continue;
        };
        let parent_refs = annotations.parent_refs();
        metrics.avatar_ancestor_parent_refs += parent_refs.len();
        for parent in parent_refs {
            if let Some(&parent_index) = name_to_index.get(parent.name) {
                stack.push(parent_index);
            } else {
                metrics.avatar_ancestor_missing_parent_refs += 1;
            }
        }
    }
    metrics.avatar_ancestor_nodes = ancestors.len();
    for &index in &ancestors {
        if is_avatar_rule_formula(&proof.formulas[index]) {
            let rule = proof.formulas[index]
                .annotations()
                .and_then(|annotations| annotations.inference_rule());
            match rule {
                Some("avatar_split_clause") => metrics.avatar_ancestor_split_nodes += 1,
                Some("avatar_component_clause") => metrics.avatar_ancestor_component_nodes += 1,
                Some("avatar_branch_refutation") => metrics.avatar_ancestor_branch_nodes += 1,
                Some("avatar_sat_refutation") => metrics.avatar_ancestor_sat_nodes += 1,
                _ => {}
            }
        }
    }
    metrics.avatar_ancestor_ordinary_nodes = metrics.avatar_ancestor_nodes
        - metrics.avatar_ancestor_split_nodes
        - metrics.avatar_ancestor_component_nodes
        - metrics.avatar_ancestor_branch_nodes
        - metrics.avatar_ancestor_sat_nodes;
    metrics.avatar_unreachable_rule_nodes =
        avatar_rule_indices.len() - ancestors.intersection(&avatar_rule_indices).count();

    let mut features = Vec::new();
    if metrics.avatar_split_nodes > 0 {
        features.push("split");
    }
    if metrics.avatar_component_nodes > 0 {
        features.push("component");
    }
    if metrics.avatar_branch_nodes > 0 {
        features.push("branch");
    }
    if metrics.avatar_sat_nodes > 0 {
        features.push("sat");
    }
    (metrics, features)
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

const COHORT_HEADER: &str = "edition\tdivision\tproblem\tstrict_verdict\tformal_status\taudit_detail\tchecked_nodes\telapsed_ms\tproof_nodes\tproof_bytes";

fn census_header() -> String {
    [
        "edition",
        "division",
        "problem",
        "strict_verdict",
        "formal_status",
        "audit_class",
        "audit_detail",
        "proof_bytes",
        "problem_bytes",
        "proof_formulas",
        "proof_cnf_formulas",
        "proof_fof_formulas",
        "proof_other_formulas",
        "avatar_rule_nodes",
        "avatar_split_nodes",
        "avatar_component_nodes",
        "avatar_branch_nodes",
        "avatar_sat_nodes",
        "avatar_context_annotations",
        "avatar_split_metadata_ok",
        "avatar_component_metadata_ok",
        "avatar_branch_metadata_ok",
        "avatar_sat_metadata_ok",
        "avatar_split_metadata_missing",
        "avatar_component_metadata_missing",
        "avatar_branch_metadata_missing",
        "avatar_sat_metadata_missing",
        "avatar_marker_vars_distinct",
        "avatar_split_components_total",
        "avatar_split_literal_assignments_total",
        "avatar_split_inherited_total",
        "avatar_split_max_components",
        "avatar_split_max_inherited",
        "avatar_component_with_marker",
        "avatar_branch_context_total",
        "avatar_branch_max_context",
        "avatar_sat_split_refs_total",
        "avatar_sat_branch_refs_total",
        "avatar_sat_max_split_refs",
        "avatar_sat_max_branch_refs",
        "avatar_sat_with_trace_nodes",
        "avatar_sat_without_trace_nodes",
        "avatar_sat_trace_frat_lrat_nodes",
        "avatar_sat_trace_lrat_nodes",
        "avatar_sat_trace_other_nodes",
        "avatar_sat_trace_clauses_total",
        "avatar_sat_trace_hex_chars_total",
        "avatar_sat_trace_original_ids_total",
        "avatar_ancestor_nodes",
        "avatar_ancestor_split_nodes",
        "avatar_ancestor_component_nodes",
        "avatar_ancestor_branch_nodes",
        "avatar_ancestor_sat_nodes",
        "avatar_ancestor_ordinary_nodes",
        "avatar_unreachable_rule_nodes",
        "duplicate_proof_node_names",
        "avatar_ancestor_parent_refs",
        "avatar_ancestor_missing_parent_refs",
        "avatar_features",
    ]
    .join("\t")
}

fn audit_class(strict_verdict: &str, formal_status: &str) -> &'static str {
    match (strict_verdict, formal_status) {
        ("VerifiedGood", "certified_dag_ir") => "strict_verified_certified_dag_ir",
        ("VerifiedGood", _) => "strict_verified_formal_unknown",
        (_, _) => "strict_unknown_formal_unknown",
    }
}

fn census_row(row: &AuditRow, metrics: &Metrics, features: &[&str]) -> String {
    let values: Vec<String> = vec![
        row.edition.clone(),
        row.division.clone(),
        row.problem.clone(),
        row.strict_verdict.clone(),
        row.formal_status.clone(),
        audit_class(&row.strict_verdict, &row.formal_status).to_string(),
        escape_tsv(&row.audit_detail),
        metrics.proof_bytes.to_string(),
        metrics.problem_bytes.to_string(),
        metrics.proof_formulas.to_string(),
        metrics.proof_cnf_formulas.to_string(),
        metrics.proof_fof_formulas.to_string(),
        metrics.proof_other_formulas.to_string(),
        metrics.avatar_rule_nodes.to_string(),
        metrics.avatar_split_nodes.to_string(),
        metrics.avatar_component_nodes.to_string(),
        metrics.avatar_branch_nodes.to_string(),
        metrics.avatar_sat_nodes.to_string(),
        metrics.avatar_context_annotations.to_string(),
        metrics.avatar_split_metadata_ok.to_string(),
        metrics.avatar_component_metadata_ok.to_string(),
        metrics.avatar_branch_metadata_ok.to_string(),
        metrics.avatar_sat_metadata_ok.to_string(),
        metrics.avatar_split_metadata_missing.to_string(),
        metrics.avatar_component_metadata_missing.to_string(),
        metrics.avatar_branch_metadata_missing.to_string(),
        metrics.avatar_sat_metadata_missing.to_string(),
        metrics.avatar_marker_vars_distinct.to_string(),
        metrics.avatar_split_components_total.to_string(),
        metrics.avatar_split_literal_assignments_total.to_string(),
        metrics.avatar_split_inherited_total.to_string(),
        metrics.avatar_split_max_components.to_string(),
        metrics.avatar_split_max_inherited.to_string(),
        metrics.avatar_component_with_marker.to_string(),
        metrics.avatar_branch_context_total.to_string(),
        metrics.avatar_branch_max_context.to_string(),
        metrics.avatar_sat_split_refs_total.to_string(),
        metrics.avatar_sat_branch_refs_total.to_string(),
        metrics.avatar_sat_max_split_refs.to_string(),
        metrics.avatar_sat_max_branch_refs.to_string(),
        metrics.avatar_sat_with_trace_nodes.to_string(),
        metrics.avatar_sat_without_trace_nodes.to_string(),
        metrics.avatar_sat_trace_frat_lrat_nodes.to_string(),
        metrics.avatar_sat_trace_lrat_nodes.to_string(),
        metrics.avatar_sat_trace_other_nodes.to_string(),
        metrics.avatar_sat_trace_clauses_total.to_string(),
        metrics.avatar_sat_trace_hex_chars_total.to_string(),
        metrics.avatar_sat_trace_original_ids_total.to_string(),
        metrics.avatar_ancestor_nodes.to_string(),
        metrics.avatar_ancestor_split_nodes.to_string(),
        metrics.avatar_ancestor_component_nodes.to_string(),
        metrics.avatar_ancestor_branch_nodes.to_string(),
        metrics.avatar_ancestor_sat_nodes.to_string(),
        metrics.avatar_ancestor_ordinary_nodes.to_string(),
        metrics.avatar_unreachable_rule_nodes.to_string(),
        metrics.duplicate_proof_node_names.to_string(),
        metrics.avatar_ancestor_parent_refs.to_string(),
        metrics.avatar_ancestor_missing_parent_refs.to_string(),
        features.join(","),
    ];
    values.join("\t")
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    fs::create_dir_all(&config.out_dir)
        .map_err(|e| format!("cannot create output directory: {e}"))?;
    let audit_rows = parse_audit(&config.audit)?;
    let mut cohort_lines = vec![COHORT_HEADER.to_string()];
    let mut census_lines = vec![census_header()];
    let mut scanned = 0usize;
    let mut selected = 0usize;
    let mut parse_errors = 0usize;
    for row in &audit_rows {
        let root = config
            .roots
            .get(&row.edition)
            .ok_or_else(|| format!("no roots configured for edition {}", row.edition))?;
        let proof_path = root
            .proofs
            .join(&row.division)
            .join(format!("{}.s", row.problem));
        let text = fs::read_to_string(&proof_path)
            .map_err(|e| format!("cannot read {}: {e}", proof_path.display()))?;
        let recorded_proof_bytes = row
            .proof_bytes
            .parse::<usize>()
            .map_err(|e| format!("invalid recorded proof_bytes for {}: {e}", row.problem))?;
        if text.len() != recorded_proof_bytes {
            return Err(format!(
                "proof byte identity mismatch for {} {} {}: audit={} source={}",
                row.edition,
                row.division,
                row.problem,
                recorded_proof_bytes,
                text.len()
            ));
        }
        scanned += 1;
        // Every producer AVATAR annotation and rule name contains this token;
        // skipping unrelated proofs avoids parsing the full 892-proof corpus.
        if !text.contains("avatar_") {
            continue;
        }
        let proof = match mrs_tptp::parse_tptp(&text) {
            Ok(proof) => proof,
            Err(error) => {
                parse_errors += 1;
                eprintln!(
                    "avatar_elaboration_census: parse error in {}: {error}",
                    proof_path.display()
                );
                continue;
            }
        };
        let has_avatar = proof.formulas.iter().any(|formula| {
            is_avatar_rule_formula(formula) || annotated_formula_has_avatar_annotation(formula)
        });
        if !has_avatar {
            continue;
        }
        selected += 1;
        let (mut metrics, features) = measure_proof(&proof, text.len());
        let problem_path = root
            .problems
            .join(row.division.to_uppercase())
            .join(format!("{}.p", row.problem));
        metrics.problem_bytes = fs::metadata(&problem_path)
            .map_err(|e| format!("cannot stat {}: {e}", problem_path.display()))?
            .len();
        cohort_lines.push(
            [
                row.edition.as_str(),
                &row.division,
                &row.problem,
                &row.strict_verdict,
                &row.formal_status,
                &escape_tsv(&row.audit_detail),
                &row.checked_nodes,
                &row.elapsed_ms,
                &row.proof_nodes,
                &row.proof_bytes,
            ]
            .join("\t"),
        );
        census_lines.push(census_row(row, &metrics, &features));
        if selected.is_multiple_of(25) {
            eprintln!("avatar_elaboration_census: selected {selected} AVATAR proofs");
        }
    }
    if parse_errors != 0 {
        return Err(format!("{parse_errors} proof files failed to parse"));
    }
    fs::write(
        config.out_dir.join("cohort.tsv"),
        format!("{}\n", cohort_lines.join("\n")),
    )
    .map_err(|e| format!("cannot write cohort.tsv: {e}"))?;
    fs::write(
        config.out_dir.join("avatar_census.tsv"),
        format!("{}\n", census_lines.join("\n")),
    )
    .map_err(|e| format!("cannot write avatar_census.tsv: {e}"))?;
    eprintln!(
        "avatar_elaboration_census: scanned {scanned} audit rows, selected {selected} AVATAR proofs"
    );
    Ok(())
}
