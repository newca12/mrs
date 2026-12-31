//! Bounded read-only census of recorded proof/problem archives for input
//! closure and citation provenance.
//!
//! This is a static candidate/shape census, not a proof checker or a direct
//! view of the bridge's private input-index and skip-reason vectors. It uses
//! public loader/parser APIs, the recorded 892-row audit, and a deliberately
//! restricted use of the separate `mrs-proover::lower` + `mrs-cnf` path for
//! simple FOF clause-shape counts. The report calls these out as proxies.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use mrs_core::{Atom, Formula, SymbolTable, Term, clause::ClauseIdGen};
use mrs_proof_kernel::classify_ac_axiom;
use mrs_proover::load::{LoadedJob, load_with_problem};
use mrs_tptp::{AnnotatedFormula, FormulaRole, TPTPProblem};
use sha2::{Digest, Sha256};

const MAX_PROOF_BYTES: u64 = 32 * 1024 * 1024;
const AUDIT_COLUMNS: usize = 10;
const DEFAULT_CENSUS_PROOF_LIMIT: u64 = 512 * 1024;
const DEFAULT_CENSUS_TOTAL_PROOF_LIMIT: u64 = 16 * 1024 * 1024;

fn main() {
    if let Err(error) = run() {
        eprintln!("input_closure_census: {error}");
        std::process::exit(1);
    }
}

#[derive(Default)]
struct Config {
    audit: Option<PathBuf>,
    output: Option<PathBuf>,
    skip: usize,
    limit: Option<usize>,
    max_proof_bytes: u64,
    max_total_proof_bytes: u64,
}

#[derive(Default)]
struct PartialRoots {
    proofs: Option<PathBuf>,
    problems: Option<PathBuf>,
}

struct Roots {
    proofs: PathBuf,
    problems: PathBuf,
}

struct AuditRow {
    edition: String,
    division: String,
    problem: String,
    strict: String,
    formal: String,
    detail: String,
    proof_bytes: u64,
}

#[derive(Default)]
struct Metrics {
    proof_formulas: usize,
    proof_citations: usize,
    proof_leaf_citations: usize,
    proof_direct_citations: usize,
    proof_provenance_fallback_citations: usize,
    proof_anonymous_citations: usize,
    leaf_direct_candidates: usize,
    leaf_provenance_candidates: usize,
    leaf_anonymous_candidates: usize,
    leaf_zero_role_candidates: usize,
    leaf_multiple_role_candidates: usize,
    citations_to_duplicate_names: usize,
    problem_formulas: usize,
    problem_cnf_formulas: usize,
    problem_fof_formulas: usize,
    problem_other_formulas: usize,
    problem_duplicate_name_formulas: usize,
    problem_duplicate_name_groups: usize,
    include_edges: usize,
    included_by_cnf: usize,
    included_by_goal_role: usize,
    included_by_anonymous_role: usize,
    included_by_direct_name: usize,
    included_by_original_name: usize,
    included_only_by_background_ac_prefilter: usize,
    uncited_nonac_fof_skipped: usize,
    selected_fof_formulas: usize,
    selected_fof_safe_shape_count: usize,
    selected_fof_zero_clause_estimates: usize,
    selected_fof_one_clause_estimates: usize,
    selected_fof_many_clause_estimates: usize,
    selected_fof_complex_unestimated: usize,
    selected_fof_lowering_unavailable: usize,
    selected_wire_v1_nonbinary_shape: usize,
    selected_cnf_wire_v1_nonbinary_shape: usize,
    selected_fof_wire_v1_nonbinary_shape: usize,
    recorded_no_clauses: usize,
    recorded_larger_arity_or_interpreted: usize,
    recorded_definition_form: usize,
    recorded_predicate_arity: usize,
    recorded_wire_tokens: usize,
    recorded_clause_width: usize,
    recorded_background_ac_or_transport: usize,
    recorded_other_details: usize,
}

fn parse_args() -> Result<(Config, HashMap<String, Roots>), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut config = Config {
        max_proof_bytes: DEFAULT_CENSUS_PROOF_LIMIT,
        max_total_proof_bytes: DEFAULT_CENSUS_TOTAL_PROOF_LIMIT,
        ..Config::default()
    };
    let mut partial = HashMap::<String, PartialRoots>::new();
    let mut index = 0;
    while index < args.len() {
        let key = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--audit" => config.audit = Some(PathBuf::from(value)),
            "--out" => config.output = Some(PathBuf::from(value)),
            "--skip" => {
                config.skip = value
                    .parse()
                    .map_err(|error| format!("invalid --skip {value}: {error}"))?;
            }
            "--limit" => {
                config.limit = Some(
                    value
                        .parse()
                        .map_err(|error| format!("invalid --limit {value}: {error}"))?,
                );
            }
            "--max-proof-bytes" => {
                config.max_proof_bytes = value
                    .parse()
                    .map_err(|error| format!("invalid --max-proof-bytes {value}: {error}"))?;
            }
            "--max-total-proof-bytes" => {
                config.max_total_proof_bytes = value
                    .parse()
                    .map_err(|error| format!("invalid --max-total-proof-bytes {value}: {error}"))?;
            }
            "--casc30-proofs" => {
                partial.entry("casc-30".into()).or_default().proofs = Some(PathBuf::from(value));
            }
            "--casc30-problems" => {
                partial.entry("casc-30".into()).or_default().problems = Some(PathBuf::from(value));
            }
            "--casc-j12-proofs" => {
                partial.entry("casc-j12".into()).or_default().proofs = Some(PathBuf::from(value));
            }
            "--casc-j12-problems" => {
                partial.entry("casc-j12".into()).or_default().problems = Some(PathBuf::from(value));
            }
            "--casc-j13-proofs" => {
                partial.entry("casc-j13".into()).or_default().proofs = Some(PathBuf::from(value));
            }
            "--casc-j13-problems" => {
                partial.entry("casc-j13".into()).or_default().problems = Some(PathBuf::from(value));
            }
            _ => return Err(format!("unknown argument {key}")),
        }
        index += 2;
    }
    let mut roots = HashMap::new();
    for (edition, paths) in partial {
        let (Some(proofs), Some(problems)) = (paths.proofs, paths.problems) else {
            return Err(format!("incomplete roots for {edition}"));
        };
        roots.insert(edition, Roots { proofs, problems });
    }
    if roots.is_empty() {
        return Err("at least one proof/problem root pair is required".into());
    }
    Ok((config, roots))
}

fn parse_audit(path: &Path) -> Result<Vec<AuditRow>, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("cannot read audit {}: {error}", path.display()))?;
    let mut rows = Vec::new();
    for (line_index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let columns: Vec<_> = line.split('\t').collect();
        if columns.len() != AUDIT_COLUMNS {
            return Err(format!(
                "audit line {} has {} columns, expected {AUDIT_COLUMNS}",
                line_index + 1,
                columns.len()
            ));
        }
        rows.push(AuditRow {
            edition: columns[0].to_owned(),
            division: columns[1].to_owned(),
            problem: columns[2].to_owned(),
            strict: columns[3].to_owned(),
            formal: columns[4].to_owned(),
            detail: columns[5].to_owned(),
            proof_bytes: columns[9].parse().map_err(|error| {
                format!(
                    "invalid proof byte count at line {}: {error}",
                    line_index + 1
                )
            })?,
        });
    }
    Ok(rows)
}

fn round_robin_rows(rows: &[AuditRow]) -> Vec<&AuditRow> {
    let mut strata = BTreeMap::<(String, String), Vec<&AuditRow>>::new();
    for row in rows {
        strata
            .entry((row.edition.clone(), row.division.clone()))
            .or_default()
            .push(row);
    }
    let max_stratum_size = strata.values().map(Vec::len).max().unwrap_or_default();
    let mut ordered = Vec::new();
    for index in 0..max_stratum_size {
        for stratum in strata.values() {
            if let Some(row) = stratum.get(index) {
                ordered.push(*row);
            }
        }
    }
    ordered
}

fn roles_compatible(proof_role: FormulaRole, problem_role: FormulaRole) -> bool {
    if proof_role == FormulaRole::Plain || proof_role.is_premise() {
        problem_role.is_premise() || problem_role == FormulaRole::NegatedConjecture
    } else {
        proof_role == problem_role
    }
}

#[derive(Default)]
struct CitationIndex {
    top_level_names: HashSet<String>,
    direct: HashMap<String, Vec<FormulaRole>>,
    original_name: HashMap<String, Vec<FormulaRole>>,
    anonymous_roles: Vec<FormulaRole>,
    name_counts: HashMap<String, usize>,
    may_need_background_ac: bool,
}

fn build_citation_index(problem: &TPTPProblem<'_>, proof: &TPTPProblem<'_>) -> CitationIndex {
    let mut index = CitationIndex::default();
    for formula in &problem.formulas {
        index.top_level_names.insert(formula.name().to_owned());
        *index
            .name_counts
            .entry(formula.name().to_owned())
            .or_default() += 1;
    }
    for formula in &proof.formulas {
        let annotations = formula.annotations();
        if annotations
            .and_then(|a| a.inference_rule())
            .is_some_and(|rule| {
                matches!(
                    rule,
                    "superposition"
                        | "paramodulation"
                        | "paramodulate"
                        | "paramod"
                        | "ac_superposition"
                )
            })
        {
            index.may_need_background_ac = true;
        }
        let Some((_, name)) = annotations.and_then(|annotations| annotations.file_source()) else {
            continue;
        };
        if name == "unknown" {
            index.anonymous_roles.push(formula.role());
        } else if index.top_level_names.contains(name) {
            index
                .direct
                .entry(name.to_owned())
                .or_default()
                .push(formula.role());
        } else {
            index
                .original_name
                .entry(name.to_owned())
                .or_default()
                .push(formula.role());
        }
    }
    index
}

fn selected_triggers(formula: &AnnotatedFormula<'_>, citations: &CitationIndex) -> TriggerSet {
    let role = formula.role();
    let role_hit = |roles: &[FormulaRole]| {
        roles
            .iter()
            .any(|proof_role| roles_compatible(*proof_role, role))
    };
    let cnf = formula.is_cnf();
    let goal_role = role == FormulaRole::Conjecture || role == FormulaRole::NegatedConjecture;
    let anonymous = role_hit(&citations.anonymous_roles);
    let direct = citations
        .direct
        .get(formula.name())
        .is_some_and(|roles| role_hit(roles));
    let original_name = formula
        .annotations()
        .and_then(|annotations| annotations.file_source())
        .and_then(|(_, original)| citations.original_name.get(original))
        .is_some_and(|roles| role_hit(roles));
    let ordinary = cnf || goal_role || anonymous || direct || original_name;
    let background_ac = !ordinary
        && citations.may_need_background_ac
        && role.is_premise()
        && is_ac_candidate(formula);
    TriggerSet {
        cnf,
        goal_role,
        anonymous,
        direct,
        original_name,
        background_ac,
        included: ordinary || background_ac,
    }
}

#[derive(Default)]
struct TriggerSet {
    cnf: bool,
    goal_role: bool,
    anonymous: bool,
    direct: bool,
    original_name: bool,
    background_ac: bool,
    included: bool,
}

fn is_ac_candidate(formula: &AnnotatedFormula<'_>) -> bool {
    if !formula.is_fof() {
        return false;
    }
    // This uses the separate public lightweight lowerer solely to mirror the
    // FOF AST candidate shape. It is not the verified bridge's lowering.
    let mut symbols = SymbolTable::new();
    let mut context = mrs_proover::lower::LowerCtx::new(&mut symbols);
    let Some(mut core) = mrs_proover::lower::lower_annotated_formula(&mut context, formula) else {
        return false;
    };
    while let Formula::Forall(_, body) = &core {
        core = (**body).clone();
    }
    matches!(core, Formula::Atom(Atom::Eq(left, right))
        if classify_ac_axiom(&left, &right).is_some())
}

fn leaf_candidate_counts(
    proof: &TPTPProblem<'_>,
    problem: &TPTPProblem<'_>,
    citations: &CitationIndex,
    metrics: &mut Metrics,
) {
    for leaf in &proof.formulas {
        let Some((_, cited_name)) = leaf
            .annotations()
            .and_then(|annotations| annotations.file_source())
        else {
            continue;
        };
        if !leaf
            .annotations()
            .is_some_and(|annotations| annotations.parent_refs().is_empty())
        {
            continue;
        }
        metrics.proof_leaf_citations += 1;
        let candidates: Vec<_> = if cited_name == "unknown" {
            metrics.proof_anonymous_citations += 1;
            problem
                .formulas
                .iter()
                .filter(|candidate| roles_compatible(leaf.role(), candidate.role()))
                .collect()
        } else if citations.top_level_names.contains(cited_name) {
            metrics.proof_direct_citations += 1;
            if citations
                .name_counts
                .get(cited_name)
                .copied()
                .unwrap_or_default()
                > 1
            {
                metrics.citations_to_duplicate_names += 1;
            }
            let candidates: Vec<_> = problem
                .formulas
                .iter()
                .filter(|candidate| candidate.name() == cited_name)
                .filter(|candidate| roles_compatible(leaf.role(), candidate.role()))
                .collect();
            metrics.leaf_direct_candidates += candidates.len();
            candidates
        } else {
            metrics.proof_provenance_fallback_citations += 1;
            let candidates: Vec<_> = problem
                .formulas
                .iter()
                .filter(|candidate| {
                    candidate
                        .annotations()
                        .and_then(|annotations| annotations.file_source())
                        .is_some_and(|(_, original)| original == cited_name)
                })
                .filter(|candidate| roles_compatible(leaf.role(), candidate.role()))
                .collect();
            metrics.leaf_provenance_candidates += candidates.len();
            candidates
        };
        if cited_name == "unknown" {
            metrics.leaf_anonymous_candidates += candidates.len();
        }
        if candidates.is_empty() {
            metrics.leaf_zero_role_candidates += 1;
        } else if candidates.len() > 1 {
            metrics.leaf_multiple_role_candidates += 1;
        }
    }
}

fn safe_clause_shape(formula: &Formula) -> Option<usize> {
    fn is_literal(formula: &Formula) -> bool {
        match formula {
            Formula::Atom(_) => true,
            Formula::Neg(inner) => matches!(inner.as_ref(), Formula::Atom(_)),
            _ => false,
        }
    }
    fn clause_count(formula: &Formula) -> Option<usize> {
        match formula {
            Formula::Forall(_, inner) => clause_count(inner),
            Formula::And(items) => {
                let mut total = 0usize;
                for item in items {
                    total = total.checked_add(clause_count(item)?)?;
                }
                Some(total)
            }
            Formula::True => Some(0),
            Formula::False => Some(1),
            Formula::Or(items) if items.iter().all(is_literal) => Some(1),
            atom if is_literal(atom) => Some(1),
            _ => None,
        }
    }
    clause_count(formula)
}

fn max_arities(formula: &Formula) -> (usize, usize) {
    fn walk_term(value: &Term) -> usize {
        match value {
            Term::Var(_) => 0,
            Term::App(_, args) => args
                .iter()
                .map(walk_term)
                .max()
                .unwrap_or(0)
                .max(args.len()),
        }
    }
    fn walk(formula: &Formula, predicate: &mut usize, function: &mut usize) {
        match formula {
            Formula::Atom(Atom::Pred(_, args)) => {
                *predicate = (*predicate).max(args.len());
                *function = (*function).max(args.iter().map(walk_term).max().unwrap_or(0));
            }
            Formula::Atom(Atom::Eq(left, right)) => {
                *predicate = (*predicate).max(2);
                *function = (*function).max(walk_term(left)).max(walk_term(right));
            }
            Formula::Neg(inner) | Formula::Forall(_, inner) | Formula::Exists(_, inner) => {
                walk(inner, predicate, function);
            }
            Formula::And(items) | Formula::Or(items) => {
                for item in items {
                    walk(item, predicate, function);
                }
            }
            Formula::Implies(left, right) | Formula::Iff(left, right) => {
                walk(left, predicate, function);
                walk(right, predicate, function);
            }
            Formula::True | Formula::False => {}
        }
    }
    let mut predicate = 0;
    let mut function = 0;
    walk(formula, &mut predicate, &mut function);
    (predicate, function)
}

fn update_metrics(job: &LoadedJob, audit: &AuditRow) -> Result<Metrics, String> {
    let problem = job
        .problem
        .as_ref()
        .ok_or_else(|| format!("{} has no linked problem", audit.problem))?
        .problem();
    let proof = job.proof.problem();
    let mut metrics = Metrics {
        proof_formulas: proof.formulas.len(),
        proof_citations: proof
            .formulas
            .iter()
            .filter(|formula| {
                formula
                    .annotations()
                    .and_then(|annotations| annotations.file_source())
                    .is_some()
            })
            .count(),
        problem_formulas: problem.formulas.len(),
        include_edges: job.include_source_identities.len(),
        ..Metrics::default()
    };
    let citations = build_citation_index(problem, proof);
    metrics.problem_duplicate_name_groups = citations
        .name_counts
        .values()
        .filter(|count| **count > 1)
        .count();
    leaf_candidate_counts(proof, problem, &citations, &mut metrics);

    let mut symbols = SymbolTable::new();
    for formula in &problem.formulas {
        match (formula.is_cnf(), formula.is_fof()) {
            (true, _) => metrics.problem_cnf_formulas += 1,
            (_, true) => metrics.problem_fof_formulas += 1,
            _ => metrics.problem_other_formulas += 1,
        }
        if citations
            .name_counts
            .get(formula.name())
            .copied()
            .unwrap_or_default()
            > 1
        {
            metrics.problem_duplicate_name_formulas += 1;
        }
        let triggers = selected_triggers(formula, &citations);
        metrics.included_by_cnf += usize::from(triggers.cnf);
        metrics.included_by_goal_role += usize::from(triggers.goal_role);
        metrics.included_by_anonymous_role += usize::from(triggers.anonymous);
        metrics.included_by_direct_name += usize::from(triggers.direct);
        metrics.included_by_original_name += usize::from(triggers.original_name);
        metrics.included_only_by_background_ac_prefilter += usize::from(triggers.background_ac);
        if formula.is_fof() && !triggers.included && formula.role().is_premise() {
            metrics.uncited_nonac_fof_skipped += 1;
        }
        if !triggers.included || !formula.is_fof() {
            continue;
        }
        metrics.selected_fof_formulas += 1;
        let mut context = mrs_proover::lower::LowerCtx::new(&mut symbols);
        let Some(mut core) = mrs_proover::lower::lower_annotated_formula(&mut context, formula)
        else {
            metrics.selected_fof_lowering_unavailable += 1;
            continue;
        };
        if formula.role() == FormulaRole::Conjecture {
            core = Formula::neg(core);
        }
        let (max_predicate, max_function) = max_arities(&core);
        if max_predicate > 2 || max_function > 2 {
            metrics.selected_wire_v1_nonbinary_shape += 1;
            metrics.selected_fof_wire_v1_nonbinary_shape += 1;
        }
        let Some(_expected_clauses) = safe_clause_shape(&core) else {
            metrics.selected_fof_complex_unestimated += 1;
            continue;
        };
        // The FOF shape was restricted to a conjunction of literals/clauses,
        // which avoids distributive blowup. Clause counts are generated by
        // the general lowerer, not the exact verified bridge implementation.
        let mut clause_ids = ClauseIdGen::new();
        let clauses = mrs_cnf::clausify(
            &core,
            &mut symbols,
            &mut clause_ids,
            formula.name(),
            "axiom",
        );
        metrics.selected_fof_safe_shape_count += 1;
        match clauses.len() {
            0 => metrics.selected_fof_zero_clause_estimates += 1,
            1 => metrics.selected_fof_one_clause_estimates += 1,
            _ => metrics.selected_fof_many_clause_estimates += 1,
        }
    }
    for formula in &problem.formulas {
        if !formula.is_cnf() || !selected_triggers(formula, &citations).included {
            continue;
        }
        let mut context = mrs_proover::lower::LowerCtx::new(&mut symbols);
        if let Some(core) = mrs_proover::lower::lower_annotated_formula(&mut context, formula) {
            let (max_predicate, max_function) = max_arities(&core);
            if max_predicate > 2 || max_function > 2 {
                metrics.selected_wire_v1_nonbinary_shape += 1;
                metrics.selected_cnf_wire_v1_nonbinary_shape += 1;
            }
        }
    }
    Ok(metrics)
}

fn detail_flags(detail: &str, metrics: &mut Metrics) {
    if detail.is_empty() {
        return;
    }
    let no_clauses = detail.contains("clausified premise has no clauses");
    let arity = detail.contains("larger-arity term")
        || detail.contains("unsupported interpreted, distinct-object, numeric");
    let definition = detail.contains("unsupported definition form");
    let predicate_arity = detail.contains("predicate arity ceiling");
    let wire_tokens = detail.contains("wire token ceiling");
    let clause_width = detail.contains("clause width ceiling");
    let background_ac = detail.contains("background AC")
        || detail.contains("AC-superposition")
        || detail.contains("AC-normalization");
    metrics.recorded_no_clauses += usize::from(no_clauses);
    metrics.recorded_larger_arity_or_interpreted += usize::from(arity);
    metrics.recorded_definition_form += usize::from(definition);
    metrics.recorded_predicate_arity += usize::from(predicate_arity);
    metrics.recorded_wire_tokens += usize::from(wire_tokens);
    metrics.recorded_clause_width += usize::from(clause_width);
    metrics.recorded_background_ac_or_transport += usize::from(background_ac);
    let known = no_clauses || arity || definition || predicate_arity || wire_tokens;
    if !known {
        metrics.recorded_other_details += 1;
    }
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn include_digest(job: &LoadedJob) -> String {
    let text = job
        .include_source_identities
        .iter()
        .map(|identity| identity.source_sha256.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    sha256(text.as_bytes())
}

fn escape_tsv(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '\t' | '\n' | '\r' => ' ',
            _ => ch,
        })
        .collect()
}

fn add_summary(summary: &mut BTreeMap<&'static str, usize>, metric: &'static str, value: usize) {
    *summary.entry(metric).or_default() += value;
}

fn census_header() -> &'static str {
    "edition\tdivision\tproblem\trecorded_strict\trecorded_formal\trecorded_detail\tproof_formulas\tproof_citations\tproof_leaf_citations\tdirect_citations\tprovenance_fallback_citations\tanonymous_citations\tleaf_direct_role_candidates\tleaf_provenance_role_candidates\tleaf_anonymous_role_candidates\tleaf_zero_role_candidates\tleaf_multiple_role_candidates\tcitations_to_duplicate_names\tproblem_formulas\tproblem_cnf\tproblem_fof\tproblem_other\tduplicate_name_formulas\tduplicate_name_groups\tinclude_edges\ttrigger_cnf\ttrigger_goal_role\ttrigger_anonymous_role\ttrigger_direct_name\ttrigger_original_name\ttrigger_uncited_background_ac\tuncited_nonac_fof_skipped\tselected_fof\tselected_fof_safe_clause_shape\tfof_zero_clause_estimate\tfof_one_clause_estimate\tfof_many_clause_estimate\tfof_complex_unestimated\tfof_lowering_unavailable\tselected_nonbinary_shapes\tselected_cnf_nonbinary_shapes\tselected_fof_nonbinary_shapes\trecorded_no_clauses\trecorded_larger_arity_or_interpreted\trecorded_definition_form\trecorded_predicate_arity\trecorded_wire_tokens\trecorded_clause_width\trecorded_background_ac_or_transport\trecorded_other_details\tproof_bytes\tinclude_source_sha256\tproof_sha256\tmain_problem_source_sha256"
}

fn metric_values(metrics: &Metrics) -> Vec<(&'static str, usize)> {
    [
        ("proof_formulas", metrics.proof_formulas),
        ("proof_citations", metrics.proof_citations),
        ("proof_leaf_citations", metrics.proof_leaf_citations),
        ("direct_citations", metrics.proof_direct_citations),
        (
            "provenance_fallback_citations",
            metrics.proof_provenance_fallback_citations,
        ),
        ("anonymous_citations", metrics.proof_anonymous_citations),
        (
            "leaf_direct_role_candidates",
            metrics.leaf_direct_candidates,
        ),
        (
            "leaf_provenance_role_candidates",
            metrics.leaf_provenance_candidates,
        ),
        (
            "leaf_anonymous_role_candidates",
            metrics.leaf_anonymous_candidates,
        ),
        (
            "leaf_zero_role_candidates",
            metrics.leaf_zero_role_candidates,
        ),
        (
            "leaf_multiple_role_candidates",
            metrics.leaf_multiple_role_candidates,
        ),
        (
            "citations_to_duplicate_names",
            metrics.citations_to_duplicate_names,
        ),
        ("problem_formulas", metrics.problem_formulas),
        ("problem_cnf", metrics.problem_cnf_formulas),
        ("problem_fof", metrics.problem_fof_formulas),
        ("problem_other", metrics.problem_other_formulas),
        (
            "duplicate_name_formulas",
            metrics.problem_duplicate_name_formulas,
        ),
        (
            "duplicate_name_groups",
            metrics.problem_duplicate_name_groups,
        ),
        ("include_edges", metrics.include_edges),
        ("trigger_cnf", metrics.included_by_cnf),
        ("trigger_goal_role", metrics.included_by_goal_role),
        ("trigger_anonymous_role", metrics.included_by_anonymous_role),
        ("trigger_direct_name", metrics.included_by_direct_name),
        ("trigger_original_name", metrics.included_by_original_name),
        (
            "trigger_uncited_background_ac",
            metrics.included_only_by_background_ac_prefilter,
        ),
        (
            "uncited_nonac_fof_skipped",
            metrics.uncited_nonac_fof_skipped,
        ),
        ("selected_fof", metrics.selected_fof_formulas),
        (
            "selected_fof_safe_clause_shape",
            metrics.selected_fof_safe_shape_count,
        ),
        (
            "fof_zero_clause_estimate",
            metrics.selected_fof_zero_clause_estimates,
        ),
        (
            "fof_one_clause_estimate",
            metrics.selected_fof_one_clause_estimates,
        ),
        (
            "fof_many_clause_estimate",
            metrics.selected_fof_many_clause_estimates,
        ),
        (
            "fof_complex_unestimated",
            metrics.selected_fof_complex_unestimated,
        ),
        (
            "fof_lowering_unavailable",
            metrics.selected_fof_lowering_unavailable,
        ),
        (
            "selected_nonbinary_shapes",
            metrics.selected_wire_v1_nonbinary_shape,
        ),
        (
            "selected_cnf_nonbinary_shapes",
            metrics.selected_cnf_wire_v1_nonbinary_shape,
        ),
        (
            "selected_fof_nonbinary_shapes",
            metrics.selected_fof_wire_v1_nonbinary_shape,
        ),
        ("recorded_no_clauses", metrics.recorded_no_clauses),
        (
            "recorded_larger_arity_or_interpreted",
            metrics.recorded_larger_arity_or_interpreted,
        ),
        ("recorded_definition_form", metrics.recorded_definition_form),
        ("recorded_predicate_arity", metrics.recorded_predicate_arity),
        ("recorded_wire_tokens", metrics.recorded_wire_tokens),
        ("recorded_clause_width", metrics.recorded_clause_width),
        (
            "recorded_background_ac_or_transport",
            metrics.recorded_background_ac_or_transport,
        ),
        ("recorded_other_details", metrics.recorded_other_details),
    ]
    .to_vec()
}

fn summary_tsv(
    parsed_rows: usize,
    audit_rows: usize,
    oversize_skipped: usize,
    byte_budget_skipped: usize,
    proof_bytes_parsed: u64,
    max_proof_bytes: u64,
    max_total_proof_bytes: u64,
    metrics: &BTreeMap<&'static str, usize>,
    recorded_details: &Metrics,
    formal: &HashMap<String, usize>,
    strict: &HashMap<String, usize>,
) -> String {
    let mut lines = vec!["scope\tmetric\tvalue\tunit\tevidence_kind".to_owned()];
    lines.push(
        "static_census\trow_order\tround_robin_edition_division\ttext\tregeneration_policy".into(),
    );
    let mut push = |scope: &str, metric: &str, value: usize, unit: &str, kind: &str| {
        lines.push(format!("{scope}\t{metric}\t{value}\t{unit}\t{kind}"));
    };
    push(
        "recorded_audit",
        "audit_rows",
        audit_rows,
        "proofs",
        "recorded",
    );
    push(
        "static_census",
        "parsed_rows",
        parsed_rows,
        "proofs",
        "regenerated_static",
    );
    push(
        "static_census",
        "oversize_proof_rows_skipped",
        oversize_skipped,
        "proofs",
        "bounded_input_policy",
    );
    push(
        "static_census",
        "total_byte_budget_rows_skipped",
        byte_budget_skipped,
        "proofs",
        "bounded_input_policy",
    );
    push(
        "static_census",
        "proof_bytes_parsed",
        proof_bytes_parsed as usize,
        "bytes",
        "bounded_input_policy",
    );
    push(
        "static_census",
        "per_proof_byte_cap",
        max_proof_bytes as usize,
        "bytes",
        "bounded_input_policy",
    );
    push(
        "static_census",
        "total_proof_byte_cap",
        max_total_proof_bytes as usize,
        "bytes",
        "bounded_input_policy",
    );
    push(
        "recorded_audit",
        "strict_verified_good",
        *strict.get("VerifiedGood").unwrap_or(&0),
        "proofs",
        "recorded",
    );
    push(
        "recorded_audit",
        "strict_unknown",
        *strict.get("Unknown").unwrap_or(&0),
        "proofs",
        "recorded",
    );
    push(
        "recorded_audit",
        "formal_certified_dag_ir",
        *formal.get("certified_dag_ir").unwrap_or(&0),
        "proofs",
        "recorded",
    );
    push(
        "recorded_audit",
        "formal_rejected_ir",
        *formal.get("rejected_ir").unwrap_or(&0),
        "proofs",
        "recorded",
    );
    push(
        "recorded_audit",
        "formal_unknown",
        *formal.get("unknown").unwrap_or(&0),
        "proofs",
        "recorded",
    );
    for (name, value) in [
        ("detail_no_clauses", recorded_details.recorded_no_clauses),
        (
            "detail_larger_arity_or_interpreted",
            recorded_details.recorded_larger_arity_or_interpreted,
        ),
        (
            "detail_unsupported_definition",
            recorded_details.recorded_definition_form,
        ),
        (
            "detail_predicate_arity",
            recorded_details.recorded_predicate_arity,
        ),
        (
            "detail_wire_token_ceiling",
            recorded_details.recorded_wire_tokens,
        ),
        ("detail_other", recorded_details.recorded_other_details),
    ] {
        push(
            "recorded_audit",
            name,
            value,
            "primary_detail_rows",
            "recorded_detail_primary_category",
        );
    }
    for (name, value) in [
        (
            "detail_clause_width_overlap",
            recorded_details.recorded_clause_width,
        ),
        (
            "detail_background_ac_or_transport_overlap",
            recorded_details.recorded_background_ac_or_transport,
        ),
    ] {
        push(
            "recorded_audit",
            name,
            value,
            "rows_with_overlapping_flag",
            "recorded_detail_overlap_flag",
        );
    }
    for (name, value) in metrics {
        if name.starts_with("recorded_") {
            continue;
        }
        push(
            "static_census",
            name,
            *value,
            "count",
            "regenerated_static_proxy",
        );
    }
    push(
        "static_census",
        "archive_census_exact_leaf_indices_collected",
        0,
        "leaf_positions",
        "not_collected_by_static_pass",
    );
    lines.join("\n") + "\n"
}

fn run() -> Result<(), String> {
    let (config, roots) = parse_args()?;
    let audit_path = config.audit.unwrap_or_else(|| {
        PathBuf::from(
            "docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv",
        )
    });
    let output = config
        .output
        .unwrap_or_else(|| PathBuf::from("docs/results/input-closure-provenance-20261231"));
    let audit = parse_audit(&audit_path)?;
    let mut recorded_details = Metrics::default();
    let mut strict_counts = HashMap::new();
    let mut formal_counts = HashMap::new();
    for row in &audit {
        detail_flags(&row.detail, &mut recorded_details);
        *strict_counts.entry(row.strict.clone()).or_default() += 1;
        *formal_counts.entry(row.formal.clone()).or_default() += 1;
    }
    // Interleave edition/division cohorts so the proof-byte budget does not
    // spend itself on the first audit block (CASC-30 EPU) alone.
    let ordered_rows = round_robin_rows(&audit);
    let rows = ordered_rows.into_iter().skip(config.skip);
    fs::create_dir_all(&output)
        .map_err(|error| format!("cannot create output {}: {error}", output.display()))?;
    let mut census = vec![census_header().to_owned()];
    let mut aggregate = BTreeMap::new();
    let mut parsed = 0usize;
    let mut oversize_skipped = 0usize;
    let mut byte_budget_skipped = 0usize;
    let mut proof_bytes_parsed = 0u64;

    for row in rows {
        if config.limit.is_some_and(|limit| parsed >= limit) {
            break;
        }
        let roots = roots
            .get(&row.edition)
            .ok_or_else(|| format!("missing roots for edition {}", row.edition))?;
        let proof_path = roots
            .proofs
            .join(&row.division)
            .join(format!("{}.s", row.problem));
        let main_problem_path = roots
            .problems
            .join(row.division.to_ascii_uppercase())
            .join(format!("{}.p", row.problem));
        if !proof_path.is_file() {
            return Err(format!("missing proof {}", proof_path.display()));
        }
        if !main_problem_path.is_file() {
            return Err(format!("missing problem {}", main_problem_path.display()));
        }
        let proof_size = fs::metadata(&proof_path)
            .map_err(|error| format!("cannot stat {}: {error}", proof_path.display()))?
            .len();
        if proof_size > MAX_PROOF_BYTES {
            return Err(format!(
                "proof {} exceeds the loader limit of {MAX_PROOF_BYTES} bytes",
                proof_path.display()
            ));
        }
        if proof_size > config.max_proof_bytes {
            oversize_skipped += 1;
            continue;
        }
        if proof_bytes_parsed.saturating_add(proof_size) > config.max_total_proof_bytes {
            byte_budget_skipped += 1;
            continue;
        }
        if proof_size != row.proof_bytes {
            return Err(format!(
                "recorded proof byte identity mismatch for {} {} {}: audit={} archive={proof_size}",
                row.edition, row.division, row.problem, row.proof_bytes
            ));
        }
        let job = load_with_problem(&proof_path, Some(&roots.problems), Some(&main_problem_path))
            .map_err(|error| format!("load {}: {error}", proof_path.display()))?;
        if job.proof_text.len() as u64 != row.proof_bytes {
            return Err(format!(
                "loaded proof byte identity mismatch for {} {} {}",
                row.edition, row.division, row.problem
            ));
        }
        let problem = job
            .problem
            .as_ref()
            .ok_or_else(|| format!("{} has no linked problem", row.problem))?;
        let metrics = update_metrics(&job, row)?;
        let proof_hash = sha256(job.proof_text.as_bytes());
        let problem_hash = sha256(problem.source().as_bytes());
        let include_hash = include_digest(&job);
        let mut row_metrics = metrics;
        detail_flags(&row.detail, &mut row_metrics);
        for (name, value) in metric_values(&row_metrics) {
            if !name.starts_with("recorded_") {
                add_summary(&mut aggregate, name, value);
            }
        }

        let mut values = vec![
            row.edition.clone(),
            row.division.clone(),
            row.problem.clone(),
            row.strict.clone(),
            row.formal.clone(),
            row.detail.clone(),
        ];
        values.extend(
            metric_values(&row_metrics)
                .iter()
                .map(|(_, value)| value.to_string()),
        );
        values.extend([
            row.proof_bytes.to_string(),
            include_hash,
            proof_hash,
            problem_hash,
        ]);
        census.push(
            values
                .iter()
                .map(|value| escape_tsv(value))
                .collect::<Vec<_>>()
                .join("\t"),
        );
        parsed += 1;
        proof_bytes_parsed = proof_bytes_parsed.saturating_add(proof_size);
        if parsed.is_multiple_of(100) {
            eprintln!("input_closure_census: parsed {parsed} archive rows");
        }
    }
    fs::write(
        output.join("input_closure_census.tsv"),
        format!("{}\n", census.join("\n")),
    )
    .map_err(|error| format!("cannot write census TSV: {error}"))?;
    fs::write(
        output.join("input_closure_summary.tsv"),
        summary_tsv(
            parsed,
            audit.len(),
            oversize_skipped,
            byte_budget_skipped,
            proof_bytes_parsed,
            config.max_proof_bytes,
            config.max_total_proof_bytes,
            &aggregate,
            &recorded_details,
            &formal_counts,
            &strict_counts,
        ),
    )
    .map_err(|error| format!("cannot write summary TSV: {error}"))?;
    eprintln!(
        "input_closure_census: parsed {parsed} of {} audit rows",
        audit.len()
    );
    Ok(())
}
