//! Branch-only static census of clause-identity surfaces in archived proofs.
//!
//! This diagnostic parses the archived Dec-11 TPTP proof files referenced by a
//! recorded audit TSV and records syntactic identity-hygiene features: CNF
//! literal multiplicities and polarities, variable spellings across parent and
//! child clauses, parent-reference hygiene, demodulation/AC/AVATAR metadata
//! index validity, and exposure to identity-sensitive kernel rules.
//!
//! It does not check proofs, invoke the Verus bridge, or change production
//! verification behavior. Every measurement is producer-surface evidence, not
//! certification.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use mrs_tptp::ast::cnf::{CNFAtomicFormula, CNFFormula, CNFLiteral, CNFStatement};
use mrs_tptp::ast::common::GeneralTerm;
use mrs_tptp::ast::fof::FOFTerm;
use mrs_tptp::{AnnotatedFormula, TPTPProblem};

fn main() {
    if let Err(error) = run() {
        eprintln!("clause_identity_census: {error}");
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
    proof_nodes: String,
    proof_bytes: String,
}

const PREFIX_HEADER: &[&str] = &[
    "edition",
    "division",
    "problem",
    "strict_verdict",
    "formal_status",
    "audit_class",
    "audit_detail",
    "proof_bytes",
    "problem_bytes",
];

macro_rules! define_metrics {
    ($($field:ident),* $(,)?) => {
        #[derive(Default)]
        struct Metrics {
            $( $field: usize, )*
        }

        const METRIC_HEADER: &[&str] = &[
            $( stringify!($field), )*
        ];

        impl Metrics {
            fn values(&self) -> Vec<String> {
                vec![$( self.$field.to_string(), )*]
            }
        }
    };
}

define_metrics!(
    proof_formula_nodes,
    proof_node_count_matches_audit,
    proof_cnf_formulas,
    proof_fof_formulas,
    proof_other_formulas,
    duplicate_proof_node_names,
    proof_inference_nodes,
    proof_file_leaf_nodes,
    proof_introduced_definition_nodes,
    proof_unclassified_source_nodes,
    parent_refs_total,
    parent_refs_duplicate_within_node,
    nodes_with_duplicate_parent_refs,
    duplicate_parent_first_two_same_nodes,
    duplicate_parent_other_nodes,
    duplicate_parent_resolution_nodes,
    duplicate_parent_superposition_nodes,
    duplicate_parent_ac_superposition_nodes,
    duplicate_parent_ac_resolution_nodes,
    duplicate_parent_other_rule_nodes,
    parent_refs_missing,
    parent_refs_forward,
    parent_refs_self,
    parent_refs_negated,
    inference_nodes_zero_parents,
    cnf_clauses,
    cnf_literal_occurrences,
    cnf_max_literal_width,
    cnf_variable_occurrences,
    cnf_distinct_variable_names,
    cnf_max_distinct_vars_per_clause,
    cnf_max_variable_index,
    cnf_noncanonical_variable_occurrences,
    cnf_max_term_depth,
    cnf_clauses_with_variables,
    cnf_clauses_with_duplicate_literals,
    cnf_duplicate_literal_occurrences,
    cnf_clauses_with_complementary_literals,
    cnf_complementary_literal_pairs,
    cnf_marker_literal_occurrences,
    cnf_negative_marker_occurrences,
    cnf_positive_marker_occurrences,
    cnf_bad_avatar_marker_names,
    cnf_nodes_with_cnf_parent,
    cnf_nodes_sharing_var_with_parent,
    cnf_shared_var_names_with_parent,
    cnf_nodes_with_two_cnf_parents,
    cnf_parent_pair_nodes_sharing_var,
    cnf_parent_pair_shared_var_names,
    demodulation_nodes,
    demodulation_annotated_nodes,
    demodulation_missing_annotation_nodes,
    demodulation_steps_total,
    demodulation_rule_parent_zero,
    demodulation_rule_parent_out_of_range,
    demodulation_target_width_unknown,
    demodulation_literal_out_of_range,
    demodulation_empty_term_path,
    demodulation_term_path_top_slot_invalid,
    ac_superposition_nodes,
    ac_resolution_nodes,
    superposition_with_witness_nodes,
    ac_witness_nodes,
    ac_witness_missing_required,
    ac_witness_bindings_total,
    ac_witness_duplicate_binding_vars,
    ac_witness_noncanonical_binding_vars,
    ac_witness_eq_lit_out_of_range,
    ac_witness_target_lit_out_of_range,
    ac_witness_lit_check_unknown,
    ac_witness_target_path_invalid,
    avatar_split_nodes,
    avatar_component_nodes,
    avatar_branch_nodes,
    avatar_sat_nodes,
    avatar_context_annotations,
    avatar_split_metadata_missing,
    avatar_component_metadata_missing,
    avatar_branch_metadata_missing,
    avatar_sat_metadata_missing,
    avatar_split_components_total,
    avatar_split_inherited_total,
    avatar_split_literal_indices_total,
    avatar_split_empty_component_indices,
    avatar_split_literal_index_out_of_range,
    avatar_split_literal_index_unknown,
    avatar_split_literal_coverage_gaps,
    avatar_split_duplicate_literal_assignments,
    avatar_split_branch_index_bad,
    avatar_split_duplicate_component_markers,
    avatar_split_bad_marker_names,
    avatar_split_parent_context_mismatch,
    avatar_split_split_context_mismatch,
    avatar_split_positive_marker_mismatch,
    avatar_split_parent_ordinary_too_small,
    avatar_split_branch_inherited_overlap,
    avatar_split_shared_variable_names,
    avatar_component_bad_marker_names,
    avatar_component_split_parent_mismatch,
    avatar_component_branch_index_bad,
    avatar_component_marker_mismatch,
    avatar_component_context_mismatch,
    avatar_component_positive_marker_literals,
    avatar_component_unresolved_split,
    avatar_branch_context_total,
    avatar_branch_context_duplicate_markers,
    avatar_branch_bad_marker_names,
    avatar_branch_clause_mismatch,
    avatar_sat_split_refs_total,
    avatar_sat_branch_refs_total,
    avatar_sat_missing_refs,
    avatar_markers_distinct,
    rule_resolution_nodes,
    rule_factoring_nodes,
    rule_superposition_nodes,
    rule_paramodulation_nodes,
    rule_ac_superposition_nodes,
    rule_ac_resolution_nodes,
    rule_ac_normalization_nodes,
    rule_equality_resolution_nodes,
    rule_equality_factoring_nodes,
    rule_equality_normalization_nodes,
    rule_subsumption_resolution_nodes,
    rule_condensation_nodes,
    rule_demodulation_nodes,
    rule_instantiation_nodes,
    rule_definition_renaming_nodes,
    rule_negated_conjecture_nodes,
    rule_alpha_identity_nodes,
    rule_cnf_transformation_nodes,
    rule_skolemisation_nodes,
    rule_fof_nnf_transformation_nodes,
    rule_goal_transformation_nodes,
    rule_split_component_nodes,
    rule_avatar_split_clause_nodes,
    rule_avatar_component_clause_nodes,
    rule_avatar_branch_refutation_nodes,
    rule_avatar_sat_refutation_nodes,
    rule_sat_backed_refutation_nodes,
    rule_other_nodes,
    identity_sensitive_nodes,
);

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
            proof_nodes: cols[8].to_string(),
            proof_bytes: cols[9].to_string(),
        });
    }
    Ok(rows)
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

fn audit_class(strict_verdict: &str, formal_status: &str) -> &'static str {
    match (strict_verdict, formal_status) {
        ("VerifiedGood", "certified_dag_ir") => "strict_verified_certified_dag_ir",
        ("VerifiedGood", _) => "strict_verified_formal_unknown",
        (_, _) => "strict_unknown_formal_unknown",
    }
}

fn collect_cnf_literals<'b, 'a>(formula: &'b CNFFormula<'a>, out: &mut Vec<&'b CNFLiteral<'a>>) {
    match formula {
        CNFFormula::Disjunction(literals) => out.extend(literals.iter()),
        CNFFormula::Parens(inner) => collect_cnf_literals(inner, out),
    }
}

fn cnf_literals_of<'b, 'a>(formula: &'b AnnotatedFormula<'a>) -> Option<Vec<&'b CNFLiteral<'a>>> {
    let cnf = formula.as_cnf()?;
    let CNFStatement::Logical(body) = &cnf.formula;
    let mut out = Vec::new();
    collect_cnf_literals(body, &mut out);
    Some(out)
}

fn atom_args<'b, 'a>(atom: &'b CNFAtomicFormula<'a>) -> &'b [FOFTerm<'a>] {
    match atom {
        CNFAtomicFormula::Plain(_, args)
        | CNFAtomicFormula::Defined(_, args)
        | CNFAtomicFormula::System(_, args) => args,
        CNFAtomicFormula::True | CNFAtomicFormula::False => &[],
    }
}

fn literal_complements(left: &CNFLiteral<'_>, right: &CNFLiteral<'_>) -> bool {
    match (left, right) {
        (CNFLiteral::Positive(a), CNFLiteral::Negative(b))
        | (CNFLiteral::Negative(a), CNFLiteral::Positive(b)) => a == b,
        (CNFLiteral::Equality(l1, r1), CNFLiteral::Inequality(l2, r2))
        | (CNFLiteral::Inequality(l1, r1), CNFLiteral::Equality(l2, r2)) => l1 == l2 && r1 == r2,
        _ => false,
    }
}

fn parse_canonical_variable_index(name: &str) -> Option<usize> {
    let digits = name.strip_prefix('X')?;
    if digits.is_empty()
        || (digits.len() > 1 && digits.starts_with('0'))
        || !digits.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    digits.parse::<usize>().ok()
}

fn collect_term_vars<'t, 'a>(
    term: &'t FOFTerm<'a>,
    vars: &mut Vec<&'a str>,
    occurrences: &mut usize,
    max_depth: &mut usize,
    max_variable_index: &mut usize,
    noncanonical_variable_occurrences: &mut usize,
    stack: &mut Vec<(&'t FOFTerm<'a>, usize)>,
) {
    stack.clear();
    stack.push((term, 1));
    while let Some((current, depth)) = stack.pop() {
        if depth > *max_depth {
            *max_depth = depth;
        }
        match current {
            FOFTerm::Variable(name) => {
                *occurrences += 1;
                vars.push(*name);
                match parse_canonical_variable_index(name) {
                    Some(index) => *max_variable_index = (*max_variable_index).max(index),
                    None => *noncanonical_variable_occurrences += 1,
                }
            }
            FOFTerm::Function(_, args)
            | FOFTerm::DefinedFunction(_, args)
            | FOFTerm::SystemFunction(_, args) => {
                for arg in args {
                    stack.push((arg, depth + 1));
                }
            }
            FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
        }
    }
}

struct ClauseStats<'a> {
    width: usize,
    var_occurrences: usize,
    vars: Vec<&'a str>,
    max_variable_index: usize,
    noncanonical_variable_occurrences: usize,
    max_term_depth: usize,
    duplicate_occurrences: usize,
    complementary_pairs: usize,
}

fn clause_stats<'a>(literals: &[&CNFLiteral<'a>]) -> ClauseStats<'a> {
    let mut duplicate_occurrences = 0usize;
    let mut complementary_pairs = 0usize;
    for (index, literal) in literals.iter().enumerate() {
        for previous in &literals[..index] {
            if previous == literal {
                duplicate_occurrences += 1;
            }
            if literal_complements(previous, literal) {
                complementary_pairs += 1;
            }
        }
    }
    let mut vars = Vec::new();
    let mut var_occurrences = 0usize;
    let mut max_variable_index = 0usize;
    let mut noncanonical_variable_occurrences = 0usize;
    let mut max_term_depth = 0usize;
    let mut stack = Vec::new();
    for literal in literals {
        match literal {
            CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => {
                for arg in atom_args(atom) {
                    collect_term_vars(
                        arg,
                        &mut vars,
                        &mut var_occurrences,
                        &mut max_term_depth,
                        &mut max_variable_index,
                        &mut noncanonical_variable_occurrences,
                        &mut stack,
                    );
                }
            }
            CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                collect_term_vars(
                    left,
                    &mut vars,
                    &mut var_occurrences,
                    &mut max_term_depth,
                    &mut max_variable_index,
                    &mut noncanonical_variable_occurrences,
                    &mut stack,
                );
                collect_term_vars(
                    right,
                    &mut vars,
                    &mut var_occurrences,
                    &mut max_term_depth,
                    &mut max_variable_index,
                    &mut noncanonical_variable_occurrences,
                    &mut stack,
                );
            }
        }
    }
    vars.sort_unstable();
    vars.dedup();
    ClauseStats {
        width: literals.len(),
        var_occurrences,
        vars,
        max_variable_index,
        noncanonical_variable_occurrences,
        max_term_depth,
        duplicate_occurrences,
        complementary_pairs,
    }
}

fn literal_base_term<'b, 'a>(literal: &'b CNFLiteral<'a>, slot: usize) -> Option<&'b FOFTerm<'a>> {
    match literal {
        CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => atom_args(atom).get(slot),
        CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => match slot {
            0 => Some(left),
            1 => Some(right),
            _ => None,
        },
    }
}

/// Validate the producer term-path shape for an atom literal: first index
/// selects the atom argument or equality side, remaining indices descend
/// through function applications.
fn term_path_valid<'b, 'a>(literal: &'b CNFLiteral<'a>, path: &[usize]) -> bool {
    let Some((slot, rest)) = path.split_first() else {
        return false;
    };
    let Some(mut term) = literal_base_term(literal, *slot) else {
        return false;
    };
    for step in rest {
        match term {
            FOFTerm::Function(_, args)
            | FOFTerm::DefinedFunction(_, args)
            | FOFTerm::SystemFunction(_, args) => match args.get(*step) {
                Some(next) => term = next,
                None => return false,
            },
            _ => return false,
        }
    }
    true
}

/// Validate the rewrite-invariant part of a demodulation term path: the first
/// index selects the atom argument or equality side. Later indices descend
/// into the evolving intermediate term and are only checked by replay.
fn term_path_top_slot_valid<'b, 'a>(literal: &'b CNFLiteral<'a>, path: &[usize]) -> bool {
    let Some((slot, _)) = path.split_first() else {
        return false;
    };
    literal_base_term(literal, *slot).is_some()
}

fn parse_avatar_var_u32(name: &str) -> Option<u32> {
    let digits = name
        .strip_prefix("spl0_")
        .or_else(|| name.strip_prefix("spl_"))?;
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits
        .parse::<u32>()
        .ok()
        .filter(|value| *value > 0 && *value <= i32::MAX as u32)
}

fn parse_avatar_var_strict(name: &str) -> bool {
    parse_avatar_var_u32(name).is_some()
}

fn normalize_marker_vars(names: &[&str]) -> Option<Vec<u32>> {
    let mut vars = Vec::with_capacity(names.len());
    for name in names {
        vars.push(parse_avatar_var_u32(name)?);
    }
    vars.sort_unstable();
    vars.dedup();
    Some(vars)
}

fn marker_lists_equal(left: &[&str], right: &[&str]) -> bool {
    matches!(
        (normalize_marker_vars(left), normalize_marker_vars(right)),
        (Some(left), Some(right)) if left == right
    )
}

fn cnf_marker_literal<'a>(literal: &CNFLiteral<'a>) -> Option<(&'a str, bool)> {
    let (atom, positive) = match literal {
        CNFLiteral::Positive(atom) => (atom, true),
        CNFLiteral::Negative(atom) => (atom, false),
        CNFLiteral::Equality(_, _) | CNFLiteral::Inequality(_, _) => return None,
    };
    let CNFAtomicFormula::Plain(word, args) = atom else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    let name = word.as_str();
    if name.starts_with("spl0_") || name.starts_with("spl_") {
        Some((name, positive))
    } else {
        None
    }
}

fn cnf_literal_is_false(literal: &CNFLiteral<'_>) -> bool {
    matches!(
        literal,
        CNFLiteral::Positive(CNFAtomicFormula::False)
            | CNFLiteral::Negative(CNFAtomicFormula::True)
    )
}

fn parse_ac_var_name(name: &str) -> bool {
    let Some(digits) = name.strip_prefix('X') else {
        return false;
    };
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
}

fn is_introduced_source(source: &GeneralTerm<'_>) -> bool {
    matches!(
        source,
        GeneralTerm::Function(word, _) if word.as_str() == "introduced"
    )
}

fn count_rule(metrics: &mut Metrics, rule: &str) {
    match rule {
        "resolution" | "resolve" | "res" | "unit_conflict" | "unc" => {
            metrics.rule_resolution_nodes += 1;
        }
        "factoring" | "factor" => metrics.rule_factoring_nodes += 1,
        "superposition" => metrics.rule_superposition_nodes += 1,
        "paramodulation" | "paramodulate" | "paramod" => {
            metrics.rule_paramodulation_nodes += 1;
        }
        "ac_superposition" => {
            metrics.rule_ac_superposition_nodes += 1;
            metrics.ac_superposition_nodes += 1;
        }
        "ac_resolution" => {
            metrics.rule_ac_resolution_nodes += 1;
            metrics.ac_resolution_nodes += 1;
        }
        "ac_normalization" => metrics.rule_ac_normalization_nodes += 1,
        "equality_resolution" | "destructive_equality_resolution" => {
            metrics.rule_equality_resolution_nodes += 1;
        }
        "equality_factoring" => metrics.rule_equality_factoring_nodes += 1,
        "equality_normalization" => metrics.rule_equality_normalization_nodes += 1,
        "subsumption_resolution" | "ssi" | "mrr" => {
            metrics.rule_subsumption_resolution_nodes += 1;
        }
        "condensation" | "con" => metrics.rule_condensation_nodes += 1,
        "demodulation" => {
            metrics.rule_demodulation_nodes += 1;
            metrics.demodulation_nodes += 1;
        }
        "instantiate" | "instantiation" => metrics.rule_instantiation_nodes += 1,
        "definition_renaming" => metrics.rule_definition_renaming_nodes += 1,
        "negated_conjecture" | "assume_negation" => {
            metrics.rule_negated_conjecture_nodes += 1;
        }
        "variable_rename" | "rename_variable" | "rename" | "rectify" | "assume" | "rewrite"
        | "duplicate" | "copy" | "alpha" => metrics.rule_alpha_identity_nodes += 1,
        "cnf_transformation" => metrics.rule_cnf_transformation_nodes += 1,
        "skolemisation" => metrics.rule_skolemisation_nodes += 1,
        "fof_nnf_transformation" => metrics.rule_fof_nnf_transformation_nodes += 1,
        "goal_transformation" => metrics.rule_goal_transformation_nodes += 1,
        "split_component" => metrics.rule_split_component_nodes += 1,
        "avatar_split_clause" => metrics.rule_avatar_split_clause_nodes += 1,
        "avatar_component_clause" => metrics.rule_avatar_component_clause_nodes += 1,
        "avatar_branch_refutation" => metrics.rule_avatar_branch_refutation_nodes += 1,
        "avatar_sat_refutation" => metrics.rule_avatar_sat_refutation_nodes += 1,
        "sat_backed_refutation" => metrics.rule_sat_backed_refutation_nodes += 1,
        _ => metrics.rule_other_nodes += 1,
    }
}

fn identity_rule_features(metrics: &Metrics) -> Vec<&'static str> {
    let mut features = Vec::new();
    let mut push = |count: usize, name: &'static str| {
        if count > 0 {
            features.push(name);
        }
    };
    push(metrics.rule_resolution_nodes, "resolution");
    push(metrics.rule_factoring_nodes, "factoring");
    push(metrics.rule_superposition_nodes, "superposition");
    push(metrics.rule_paramodulation_nodes, "paramodulation");
    push(metrics.rule_ac_superposition_nodes, "ac_superposition");
    push(metrics.rule_ac_resolution_nodes, "ac_resolution");
    push(metrics.rule_ac_normalization_nodes, "ac_normalization");
    push(
        metrics.rule_equality_resolution_nodes,
        "equality_resolution",
    );
    push(metrics.rule_equality_factoring_nodes, "equality_factoring");
    push(
        metrics.rule_equality_normalization_nodes,
        "equality_normalization",
    );
    push(
        metrics.rule_subsumption_resolution_nodes,
        "subsumption_resolution",
    );
    push(metrics.rule_condensation_nodes, "condensation");
    push(metrics.rule_demodulation_nodes, "demodulation");
    push(metrics.rule_instantiation_nodes, "instantiation");
    push(
        metrics.rule_definition_renaming_nodes,
        "definition_renaming",
    );
    push(metrics.rule_negated_conjecture_nodes, "negated_conjecture");
    push(metrics.rule_alpha_identity_nodes, "alpha_identity");
    push(metrics.rule_cnf_transformation_nodes, "cnf_transformation");
    push(metrics.rule_skolemisation_nodes, "skolemisation");
    push(
        metrics.rule_fof_nnf_transformation_nodes,
        "fof_nnf_transformation",
    );
    push(
        metrics.rule_goal_transformation_nodes,
        "goal_transformation",
    );
    push(metrics.rule_split_component_nodes, "split_component");
    push(
        metrics.rule_avatar_split_clause_nodes,
        "avatar_split_clause",
    );
    push(
        metrics.rule_avatar_component_clause_nodes,
        "avatar_component_clause",
    );
    push(
        metrics.rule_avatar_branch_refutation_nodes,
        "avatar_branch_refutation",
    );
    push(
        metrics.rule_avatar_sat_refutation_nodes,
        "avatar_sat_refutation",
    );
    push(
        metrics.rule_sat_backed_refutation_nodes,
        "sat_backed_refutation",
    );
    push(metrics.rule_other_nodes, "other");
    features
}

fn compute_identity_sensitive_nodes(metrics: &Metrics) -> usize {
    metrics.rule_resolution_nodes
        + metrics.rule_factoring_nodes
        + metrics.rule_superposition_nodes
        + metrics.rule_paramodulation_nodes
        + metrics.rule_ac_superposition_nodes
        + metrics.rule_ac_resolution_nodes
        + metrics.rule_ac_normalization_nodes
        + metrics.rule_equality_resolution_nodes
        + metrics.rule_equality_factoring_nodes
        + metrics.rule_equality_normalization_nodes
        + metrics.rule_subsumption_resolution_nodes
        + metrics.rule_condensation_nodes
        + metrics.rule_demodulation_nodes
        + metrics.rule_instantiation_nodes
        + metrics.rule_definition_renaming_nodes
        + metrics.rule_negated_conjecture_nodes
        + metrics.rule_alpha_identity_nodes
        + metrics.rule_cnf_transformation_nodes
        + metrics.rule_skolemisation_nodes
        + metrics.rule_fof_nnf_transformation_nodes
        + metrics.rule_goal_transformation_nodes
        + metrics.rule_split_component_nodes
        + metrics.rule_avatar_split_clause_nodes
        + metrics.rule_avatar_component_clause_nodes
        + metrics.rule_avatar_branch_refutation_nodes
        + metrics.rule_avatar_sat_refutation_nodes
        + metrics.rule_sat_backed_refutation_nodes
        + metrics.rule_other_nodes
}

#[derive(Clone)]
struct ClauseSurface<'a> {
    ordinary_len: usize,
    positive_markers: Vec<&'a str>,
    negative_markers: Vec<&'a str>,
    is_false_clause: bool,
}

struct SplitSummary<'a> {
    component_count: usize,
    markers_by_branch: Vec<Option<&'a str>>,
    inherited: Vec<&'a str>,
}

fn measure_proof<'a>(proof: &'a TPTPProblem<'a>, recorded_proof_nodes: usize) -> Metrics {
    let mut metrics = Metrics {
        proof_formula_nodes: proof.formulas.len(),
        proof_node_count_matches_audit: usize::from(proof.formulas.len() == recorded_proof_nodes),
        ..Metrics::default()
    };

    // Pass A: index unique node names.
    let mut name_to_index: HashMap<&'a str, usize> = HashMap::new();
    for (index, formula) in proof.formulas.iter().enumerate() {
        match name_to_index.entry(formula.name()) {
            std::collections::hash_map::Entry::Occupied(_) => {
                metrics.duplicate_proof_node_names += 1;
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(index);
            }
        }
    }

    let node_count = proof.formulas.len();
    let mut node_literals: Vec<Option<Vec<&'a CNFLiteral<'a>>>> = vec![None; node_count];
    let mut node_vars: Vec<Option<Vec<&'a str>>> = vec![None; node_count];
    let mut node_surfaces: Vec<Option<ClauseSurface<'a>>> = vec![None; node_count];
    let mut split_summaries: HashMap<&'a str, SplitSummary<'a>> = HashMap::new();
    let mut distinct_vars: HashSet<&'a str> = HashSet::new();
    let mut marker_vars: HashSet<&'a str> = HashSet::new();

    // Pass B: clause surface, rule exposure, metadata presence.
    for (index, formula) in proof.formulas.iter().enumerate() {
        if formula.is_cnf() {
            metrics.proof_cnf_formulas += 1;
            let literals = cnf_literals_of(formula).expect("CNF formula has CNF body");
            let stats = clause_stats(&literals);
            metrics.cnf_clauses += 1;
            metrics.cnf_literal_occurrences += stats.width;
            metrics.cnf_max_literal_width = metrics.cnf_max_literal_width.max(stats.width);
            metrics.cnf_variable_occurrences += stats.var_occurrences;
            metrics.cnf_max_distinct_vars_per_clause = metrics
                .cnf_max_distinct_vars_per_clause
                .max(stats.vars.len());
            metrics.cnf_max_variable_index =
                metrics.cnf_max_variable_index.max(stats.max_variable_index);
            metrics.cnf_noncanonical_variable_occurrences +=
                stats.noncanonical_variable_occurrences;
            metrics.cnf_max_term_depth = metrics.cnf_max_term_depth.max(stats.max_term_depth);
            if stats.var_occurrences > 0 {
                metrics.cnf_clauses_with_variables += 1;
            }
            if stats.duplicate_occurrences > 0 {
                metrics.cnf_clauses_with_duplicate_literals += 1;
                metrics.cnf_duplicate_literal_occurrences += stats.duplicate_occurrences;
            }
            if stats.complementary_pairs > 0 {
                metrics.cnf_clauses_with_complementary_literals += 1;
                metrics.cnf_complementary_literal_pairs += stats.complementary_pairs;
            }
            let mut surface = ClauseSurface {
                ordinary_len: 0,
                positive_markers: Vec::new(),
                negative_markers: Vec::new(),
                is_false_clause: literals.len() == 1 && cnf_literal_is_false(literals[0]),
            };
            for literal in &literals {
                if let Some((name, positive)) = cnf_marker_literal(literal) {
                    metrics.cnf_marker_literal_occurrences += 1;
                    if positive {
                        metrics.cnf_positive_marker_occurrences += 1;
                        surface.positive_markers.push(name);
                    } else {
                        metrics.cnf_negative_marker_occurrences += 1;
                        surface.negative_markers.push(name);
                    }
                    if !parse_avatar_var_strict(name) {
                        metrics.cnf_bad_avatar_marker_names += 1;
                    }
                    marker_vars.insert(name);
                } else {
                    surface.ordinary_len += 1;
                }
            }
            for variable in &stats.vars {
                distinct_vars.insert(*variable);
            }
            node_vars[index] = Some(stats.vars);
            node_literals[index] = Some(literals);
            node_surfaces[index] = Some(surface);
        } else if formula.is_fof() {
            metrics.proof_fof_formulas += 1;
        } else {
            metrics.proof_other_formulas += 1;
        }

        let Some(annotations) = formula.annotations() else {
            metrics.proof_unclassified_source_nodes += 1;
            continue;
        };
        if !annotations.avatar_context().is_empty() {
            metrics.avatar_context_annotations += 1;
        }
        if annotations.file_source().is_some() {
            metrics.proof_file_leaf_nodes += 1;
        }
        let Some(rule) = annotations.inference_rule() else {
            if annotations.file_source().is_none() {
                if is_introduced_source(&annotations.source) {
                    metrics.proof_introduced_definition_nodes += 1;
                } else {
                    metrics.proof_unclassified_source_nodes += 1;
                }
            }
            continue;
        };
        metrics.proof_inference_nodes += 1;
        count_rule(&mut metrics, rule);

        match rule {
            "avatar_split_clause" => {
                metrics.avatar_split_nodes += 1;
                if let Some(info) = annotations.avatar_split() {
                    metrics.avatar_split_components_total += info.components.len();
                    metrics.avatar_split_inherited_total += info.inherited.len();
                    let component_count = info.components.len();
                    let mut markers_by_branch = vec![None; component_count];
                    for component in &info.components {
                        metrics.avatar_split_literal_indices_total +=
                            component.literal_indices.len();
                        marker_vars.insert(component.sat_var);
                        if component.branch_index < component_count {
                            markers_by_branch[component.branch_index] = Some(component.sat_var);
                        }
                    }
                    for marker in &info.inherited {
                        marker_vars.insert(*marker);
                    }
                    split_summaries.insert(
                        formula.name(),
                        SplitSummary {
                            component_count,
                            markers_by_branch,
                            inherited: info.inherited,
                        },
                    );
                } else {
                    metrics.avatar_split_metadata_missing += 1;
                }
            }
            "avatar_component_clause" => {
                metrics.avatar_component_nodes += 1;
                if let Some(info) = annotations.avatar_component() {
                    marker_vars.insert(info.sat_var);
                } else {
                    metrics.avatar_component_metadata_missing += 1;
                }
            }
            "avatar_branch_refutation" => {
                metrics.avatar_branch_nodes += 1;
                if let Some(info) = annotations.avatar_branch() {
                    metrics.avatar_branch_context_total += info.context.len();
                    for marker in &info.context {
                        marker_vars.insert(*marker);
                    }
                } else {
                    metrics.avatar_branch_metadata_missing += 1;
                }
            }
            "avatar_sat_refutation" => {
                metrics.avatar_sat_nodes += 1;
                if let Some(info) = annotations.avatar_sat() {
                    metrics.avatar_sat_split_refs_total += info.split_nodes.len();
                    metrics.avatar_sat_branch_refs_total += info.branch_roots.len();
                } else {
                    metrics.avatar_sat_metadata_missing += 1;
                }
            }
            _ => {}
        }
    }
    metrics.cnf_distinct_variable_names = distinct_vars.len();
    metrics.avatar_markers_distinct = marker_vars.len();

    // Pass C: parent-graph hygiene, parent variable overlap, and witness index
    // validation against resolved parent clauses.
    for (index, formula) in proof.formulas.iter().enumerate() {
        let Some(annotations) = formula.annotations() else {
            continue;
        };
        let refs = annotations.parent_refs();
        metrics.parent_refs_total += refs.len();
        let mut seen_refs = HashSet::new();
        let mut duplicate_refs_in_node = 0usize;
        let mut parent_indices = Vec::new();
        for reference in &refs {
            if reference.negated {
                metrics.parent_refs_negated += 1;
            }
            if !seen_refs.insert(reference.name) {
                metrics.parent_refs_duplicate_within_node += 1;
                duplicate_refs_in_node += 1;
            }
            match name_to_index.get(reference.name) {
                Some(&parent_index) => {
                    if parent_index == index {
                        metrics.parent_refs_self += 1;
                    } else if parent_index > index {
                        metrics.parent_refs_forward += 1;
                    }
                    parent_indices.push(parent_index);
                }
                None => metrics.parent_refs_missing += 1,
            }
        }
        if duplicate_refs_in_node > 0 {
            metrics.nodes_with_duplicate_parent_refs += 1;
            if refs.len() >= 2 && refs[0].name == refs[1].name {
                metrics.duplicate_parent_first_two_same_nodes += 1;
            } else {
                metrics.duplicate_parent_other_nodes += 1;
            }
            match annotations.inference_rule() {
                Some("resolution") => metrics.duplicate_parent_resolution_nodes += 1,
                Some("superposition") => metrics.duplicate_parent_superposition_nodes += 1,
                Some("ac_superposition") => {
                    metrics.duplicate_parent_ac_superposition_nodes += 1;
                }
                Some("ac_resolution") => metrics.duplicate_parent_ac_resolution_nodes += 1,
                _ => metrics.duplicate_parent_other_rule_nodes += 1,
            }
        }
        if annotations.inference_rule().is_some() && refs.is_empty() {
            metrics.inference_nodes_zero_parents += 1;
        }

        if formula.is_cnf() {
            let mut cnf_parents = Vec::new();
            for parent_index in &parent_indices {
                if node_literals[*parent_index].is_some() {
                    cnf_parents.push(*parent_index);
                }
            }
            if !cnf_parents.is_empty() {
                metrics.cnf_nodes_with_cnf_parent += 1;
                let mut shared: HashSet<&str> = HashSet::new();
                if let Some(own_vars) = node_vars[index].as_ref() {
                    for parent_index in &cnf_parents {
                        if let Some(parent_vars) = node_vars[*parent_index].as_ref() {
                            for variable in own_vars {
                                if parent_vars.binary_search(variable).is_ok() {
                                    shared.insert(*variable);
                                }
                            }
                        }
                    }
                }
                if !shared.is_empty() {
                    metrics.cnf_nodes_sharing_var_with_parent += 1;
                    metrics.cnf_shared_var_names_with_parent += shared.len();
                }
            }
            if cnf_parents.len() >= 2 {
                metrics.cnf_nodes_with_two_cnf_parents += 1;
                let mut shared_pair = 0usize;
                if let (Some(left), Some(right)) = (
                    node_vars[cnf_parents[0]].as_ref(),
                    node_vars[cnf_parents[1]].as_ref(),
                ) {
                    let mut left_iter = left.iter().copied().peekable();
                    let mut right_iter = right.iter().copied().peekable();
                    while let (Some(a), Some(b)) = (left_iter.peek(), right_iter.peek()) {
                        match a.cmp(b) {
                            std::cmp::Ordering::Less => {
                                left_iter.next();
                            }
                            std::cmp::Ordering::Greater => {
                                right_iter.next();
                            }
                            std::cmp::Ordering::Equal => {
                                shared_pair += 1;
                                left_iter.next();
                                right_iter.next();
                            }
                        }
                    }
                }
                if shared_pair > 0 {
                    metrics.cnf_parent_pair_nodes_sharing_var += 1;
                    metrics.cnf_parent_pair_shared_var_names += shared_pair;
                }
            }
        }

        let Some(rule) = annotations.inference_rule() else {
            continue;
        };

        let target_literals = parent_indices
            .first()
            .and_then(|parent_index| node_literals[*parent_index].as_ref());

        match rule {
            "demodulation" => {
                let steps = annotations.demodulation_steps();
                if let Some(steps) = steps {
                    metrics.demodulation_annotated_nodes += 1;
                    metrics.demodulation_steps_total += steps.len();
                    for step in steps {
                        if step.rule_parent == 0 {
                            metrics.demodulation_rule_parent_zero += 1;
                        } else if step.rule_parent >= parent_indices.len() {
                            metrics.demodulation_rule_parent_out_of_range += 1;
                        }
                        if step.term_path.is_empty() {
                            metrics.demodulation_empty_term_path += 1;
                        }
                        match target_literals {
                            None => metrics.demodulation_target_width_unknown += 1,
                            Some(literals) => match literals.get(step.literal) {
                                None => metrics.demodulation_literal_out_of_range += 1,
                                Some(literal) => {
                                    if !step.term_path.is_empty()
                                        && !term_path_top_slot_valid(literal, &step.term_path)
                                    {
                                        metrics.demodulation_term_path_top_slot_invalid += 1;
                                    }
                                }
                            },
                        }
                    }
                } else {
                    metrics.demodulation_missing_annotation_nodes += 1;
                }
            }
            "ac_superposition" | "ac_resolution" | "superposition" => {
                match annotations.ac_witness() {
                    Some(witness) => {
                        metrics.ac_witness_nodes += 1;
                        if rule == "superposition" {
                            metrics.superposition_with_witness_nodes += 1;
                        }
                        metrics.ac_witness_bindings_total += witness.bindings.len();
                        let mut binding_vars = HashSet::new();
                        for (name, _) in &witness.bindings {
                            if !binding_vars.insert(*name) {
                                metrics.ac_witness_duplicate_binding_vars += 1;
                            }
                            if !parse_ac_var_name(name) {
                                metrics.ac_witness_noncanonical_binding_vars += 1;
                            }
                        }
                        let first_literals = parent_indices
                            .first()
                            .and_then(|parent_index| node_literals[*parent_index].as_ref());
                        let second_literals = parent_indices
                            .get(1)
                            .and_then(|parent_index| node_literals[*parent_index].as_ref());
                        match first_literals {
                            None => metrics.ac_witness_lit_check_unknown += 1,
                            Some(literals) => {
                                if witness.eq_lit >= literals.len() {
                                    metrics.ac_witness_eq_lit_out_of_range += 1;
                                }
                            }
                        }
                        match second_literals {
                            None => metrics.ac_witness_lit_check_unknown += 1,
                            Some(literals) => match literals.get(witness.target_lit) {
                                None => metrics.ac_witness_target_lit_out_of_range += 1,
                                Some(literal) => {
                                    if witness.kind != "resolution"
                                        && (witness.term_path.is_empty()
                                            || !term_path_valid(literal, &witness.term_path))
                                    {
                                        metrics.ac_witness_target_path_invalid += 1;
                                    }
                                }
                            },
                        }
                    }
                    None => {
                        if matches!(rule, "ac_superposition" | "ac_resolution") {
                            metrics.ac_witness_missing_required += 1;
                        }
                    }
                }
            }
            _ => {}
        }

        match rule {
            "avatar_split_clause" => {
                if let Some(info) = annotations.avatar_split() {
                    let parent_surface = parent_indices
                        .first()
                        .and_then(|parent_index| node_surfaces[*parent_index].as_ref());
                    let own_surface = node_surfaces[index].as_ref();
                    for component in &info.components {
                        if !parse_avatar_var_strict(component.sat_var) {
                            metrics.avatar_split_bad_marker_names += 1;
                        }
                        if component.literal_indices.is_empty() {
                            metrics.avatar_split_empty_component_indices += 1;
                        }
                    }
                    for marker in &info.inherited {
                        if !parse_avatar_var_strict(marker) {
                            metrics.avatar_split_bad_marker_names += 1;
                        }
                    }
                    let mut seen_literals = HashSet::new();
                    let mut seen_branches = HashSet::new();
                    let mut seen_markers = HashSet::new();
                    for component in &info.components {
                        if component.branch_index >= info.components.len()
                            || !seen_branches.insert(component.branch_index)
                        {
                            metrics.avatar_split_branch_index_bad += 1;
                        }
                        if !seen_markers.insert(component.sat_var) {
                            metrics.avatar_split_duplicate_component_markers += 1;
                        }
                        for literal_index in &component.literal_indices {
                            if !seen_literals.insert(*literal_index) {
                                metrics.avatar_split_duplicate_literal_assignments += 1;
                            }
                            match parent_surface {
                                None => metrics.avatar_split_literal_index_unknown += 1,
                                Some(surface) => {
                                    if *literal_index >= surface.ordinary_len {
                                        metrics.avatar_split_literal_index_out_of_range += 1;
                                    }
                                }
                            }
                        }
                    }
                    for branch in 0..info.components.len() {
                        if !seen_branches.contains(&branch) {
                            metrics.avatar_split_branch_index_bad += 1;
                        }
                    }
                    if let Some(surface) = parent_surface {
                        if surface.ordinary_len < 2 {
                            metrics.avatar_split_parent_ordinary_too_small += 1;
                        }
                        let covered_in_range = seen_literals
                            .iter()
                            .filter(|literal_index| **literal_index < surface.ordinary_len)
                            .count();
                        if covered_in_range < surface.ordinary_len {
                            metrics.avatar_split_literal_coverage_gaps +=
                                surface.ordinary_len - covered_in_range;
                        }
                    }
                    let parent_context_ok = parent_surface.is_some_and(|surface| {
                        surface.positive_markers.is_empty()
                            && own_surface.is_some_and(|own| {
                                marker_lists_equal(&surface.negative_markers, &own.negative_markers)
                            })
                    });
                    if !parent_context_ok {
                        metrics.avatar_split_parent_context_mismatch += 1;
                    }
                    let split_context_ok = own_surface.is_some_and(|own| {
                        marker_lists_equal(&info.inherited, &own.negative_markers)
                    });
                    if !split_context_ok {
                        metrics.avatar_split_split_context_mismatch += 1;
                    }
                    let positive_marker_ok = own_surface.is_some_and(|own| {
                        own.positive_markers.len() >= 2
                            && own.positive_markers.len() == info.components.len()
                            && info.components.iter().all(|component| {
                                component.branch_index < own.positive_markers.len()
                                    && parse_avatar_var_u32(
                                        own.positive_markers[component.branch_index],
                                    ) == parse_avatar_var_u32(component.sat_var)
                            })
                    });
                    if !positive_marker_ok {
                        metrics.avatar_split_positive_marker_mismatch += 1;
                    }
                    let inherited_parsed: HashSet<u32> = info
                        .inherited
                        .iter()
                        .filter_map(|marker| parse_avatar_var_u32(marker))
                        .collect();
                    if info.components.iter().any(|component| {
                        parse_avatar_var_u32(component.sat_var)
                            .is_some_and(|value| inherited_parsed.contains(&value))
                    }) {
                        metrics.avatar_split_branch_inherited_overlap += 1;
                    }
                    if let (Some(own_vars), Some(parent_index)) =
                        (node_vars[index].as_ref(), parent_indices.first())
                        && let Some(parent_vars) = node_vars[*parent_index].as_ref()
                    {
                        let mut own_iter = own_vars.iter().copied().peekable();
                        let mut parent_iter = parent_vars.iter().copied().peekable();
                        while let (Some(a), Some(b)) = (own_iter.peek(), parent_iter.peek()) {
                            match a.cmp(b) {
                                std::cmp::Ordering::Less => {
                                    own_iter.next();
                                }
                                std::cmp::Ordering::Greater => {
                                    parent_iter.next();
                                }
                                std::cmp::Ordering::Equal => {
                                    metrics.avatar_split_shared_variable_names += 1;
                                    own_iter.next();
                                    parent_iter.next();
                                }
                            }
                        }
                    }
                }
            }
            "avatar_component_clause" => {
                if let Some(info) = annotations.avatar_component() {
                    let own_surface = node_surfaces[index].as_ref();
                    if !parse_avatar_var_strict(info.sat_var) {
                        metrics.avatar_component_bad_marker_names += 1;
                    }
                    if let Some(surface) = own_surface {
                        metrics.avatar_component_positive_marker_literals +=
                            surface.positive_markers.len();
                    }
                    let parent_matches = parent_indices.first().is_some_and(|parent_index| {
                        let parent = &proof.formulas[*parent_index];
                        parent.name() == info.split_parent
                            && parent.annotations().and_then(|a| a.inference_rule())
                                == Some("avatar_split_clause")
                    });
                    if !parent_matches {
                        metrics.avatar_component_split_parent_mismatch += 1;
                    }
                    match split_summaries.get(info.split_parent) {
                        None => metrics.avatar_component_unresolved_split += 1,
                        Some(summary) => {
                            if info.branch_index >= summary.component_count {
                                metrics.avatar_component_branch_index_bad += 1;
                                metrics.avatar_component_context_mismatch += 1;
                            } else {
                                let expected_marker = summary
                                    .markers_by_branch
                                    .get(info.branch_index)
                                    .copied()
                                    .flatten();
                                let marker_matches = expected_marker
                                    .and_then(parse_avatar_var_u32)
                                    .zip(parse_avatar_var_u32(info.sat_var))
                                    .is_some_and(|(expected, actual)| expected == actual);
                                if !marker_matches {
                                    metrics.avatar_component_marker_mismatch += 1;
                                }
                                let mut expected_context = summary.inherited.clone();
                                if let Some(marker) = expected_marker {
                                    expected_context.push(marker);
                                }
                                let context_ok = own_surface.is_some_and(|surface| {
                                    marker_lists_equal(&expected_context, &surface.negative_markers)
                                });
                                if !context_ok {
                                    metrics.avatar_component_context_mismatch += 1;
                                }
                            }
                        }
                    }
                }
            }
            "avatar_branch_refutation" => {
                if let Some(info) = annotations.avatar_branch() {
                    let mut seen = HashSet::new();
                    for marker in &info.context {
                        if !parse_avatar_var_strict(marker) {
                            metrics.avatar_branch_bad_marker_names += 1;
                        }
                        if !seen.insert(*marker) {
                            metrics.avatar_branch_context_duplicate_markers += 1;
                        }
                    }
                    let own_surface = node_surfaces[index].as_ref();
                    let parent_surface = parent_indices
                        .first()
                        .and_then(|parent_index| node_surfaces[*parent_index].as_ref());
                    let clause_ok = own_surface.is_some_and(|surface| surface.is_false_clause)
                        && parent_surface.is_some_and(|surface| {
                            surface.ordinary_len == 0
                                && surface.positive_markers.is_empty()
                                && marker_lists_equal(&surface.negative_markers, &info.context)
                        });
                    if !clause_ok {
                        metrics.avatar_branch_clause_mismatch += 1;
                    }
                }
            }
            "avatar_sat_refutation" => {
                if let Some(info) = annotations.avatar_sat() {
                    for name in &info.split_nodes {
                        if !name_to_index.contains_key(name) {
                            metrics.avatar_sat_missing_refs += 1;
                        }
                    }
                    for name in &info.branch_roots {
                        if !name_to_index.contains_key(name) {
                            metrics.avatar_sat_missing_refs += 1;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    metrics.identity_sensitive_nodes = compute_identity_sensitive_nodes(&metrics);
    metrics
}

fn census_header() -> String {
    let mut columns: Vec<&str> = PREFIX_HEADER.to_vec();
    columns.extend_from_slice(METRIC_HEADER);
    columns.push("identity_rules");
    columns.join("\t")
}

fn census_row(row: &AuditRow, proof_bytes: usize, problem_bytes: u64, metrics: &Metrics) -> String {
    let mut values: Vec<String> = vec![
        row.edition.clone(),
        row.division.clone(),
        row.problem.clone(),
        row.strict_verdict.clone(),
        row.formal_status.clone(),
        audit_class(&row.strict_verdict, &row.formal_status).to_string(),
        escape_tsv(&row.audit_detail),
        proof_bytes.to_string(),
        problem_bytes.to_string(),
    ];
    values.extend(metrics.values());
    values.push(identity_rule_features(metrics).join(","));
    debug_assert_eq!(values.len(), PREFIX_HEADER.len() + METRIC_HEADER.len() + 1);
    values.join("\t")
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    fs::create_dir_all(&config.out_dir)
        .map_err(|e| format!("cannot create output directory: {e}"))?;
    let audit_rows = parse_audit(&config.audit)?;
    let mut lines = vec![census_header()];
    let mut scanned = 0usize;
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
        let recorded_proof_nodes = row
            .proof_nodes
            .parse::<usize>()
            .map_err(|e| format!("invalid recorded proof_nodes for {}: {e}", row.problem))?;
        let proof = match mrs_tptp::parse_tptp(&text) {
            Ok(proof) => proof,
            Err(error) => {
                parse_errors += 1;
                eprintln!(
                    "clause_identity_census: parse error in {}: {error}",
                    proof_path.display()
                );
                continue;
            }
        };
        let problem_path = root
            .problems
            .join(row.division.to_uppercase())
            .join(format!("{}.p", row.problem));
        let problem_bytes = fs::metadata(&problem_path)
            .map_err(|e| format!("cannot stat {}: {e}", problem_path.display()))?
            .len();
        let metrics = measure_proof(&proof, recorded_proof_nodes);
        scanned += 1;
        lines.push(census_row(row, text.len(), problem_bytes, &metrics));
        if scanned.is_multiple_of(25) {
            eprintln!(
                "clause_identity_census: processed {scanned}/{}",
                audit_rows.len()
            );
        }
    }
    if parse_errors != 0 {
        return Err(format!("{parse_errors} proof files failed to parse"));
    }
    fs::write(
        config.out_dir.join("proof_identity_census.tsv"),
        format!("{}\n", lines.join("\n")),
    )
    .map_err(|e| format!("cannot write proof_identity_census.tsv: {e}"))?;
    eprintln!(
        "clause_identity_census: scanned {scanned} audit rows -> {}",
        config.out_dir.join("proof_identity_census.tsv").display()
    );
    Ok(())
}
