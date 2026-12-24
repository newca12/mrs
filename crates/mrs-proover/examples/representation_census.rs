//! Branch-only representation-wall census for eligible strict-kernel Unknown proofs.
//!
//! This example is diagnostic only. It measures syntactic representation features
//! of archived TPTP proofs and their resolved problems; it does not certify proofs
//! and its relaxed-gate projections are not certification evidence.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use mrs_core::clause::ClauseIdGen;
use mrs_core::{Atom, Formula, SymbolTable, Term};
use mrs_proover::load::load_with_problem;
use mrs_proover::lower::{LowerCtx, lower_annotated_formula};
use mrs_tptp::{
    AnnotatedFormula, AtomicWord, BinaryConnective, CNFAtomicFormula, CNFFormula, CNFLiteral,
    CNFStatement, FOFAtomicFormula, FOFFormula, FOFStatement, FOFTerm, FormulaRole, GeneralTerm,
    Quantifier, TPTPProblem,
};

const MAX_CLAUSE_LITERALS: usize = 64;
const MAX_TERM_DEPTH: usize = 64;
const WIRE_TOKEN_CEILING: u64 = 400_000;

fn main() {
    if let Err(error) = run() {
        eprintln!("representation_census: {error}");
        std::process::exit(1);
    }
}

struct Config {
    cohort: PathBuf,
    out_dir: PathBuf,
    limit: Option<usize>,
    roots: HashMap<String, (PathBuf, PathBuf)>,
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    fs::create_dir_all(&config.out_dir)
        .map_err(|e| format!("cannot create output directory: {e}"))?;

    let cohort_text = fs::read_to_string(&config.cohort)
        .map_err(|e| format!("cannot read cohort {}: {e}", config.cohort.display()))?;
    let cohort = parse_cohort(&cohort_text)?;

    let mut census_rows = Vec::new();
    let mut census_header: Option<Vec<&'static str>> = None;
    let mut shape_rows = Vec::new();
    let mut shape_header: Option<Vec<&'static str>> = None;
    let mut definition_rows = Vec::new();
    let mut definition_header: Option<Vec<&'static str>> = None;

    let mut processed = 0usize;
    for item in &cohort {
        if let Some(limit) = config.limit
            && processed >= limit
        {
            break;
        }
        let (proofs_root, problems_root) = config
            .roots
            .get(&item.edition)
            .ok_or_else(|| format!("unknown edition {}", item.edition))?;
        let proof_path = proofs_root
            .join(&item.division)
            .join(format!("{}.s", item.problem));
        let job = load_with_problem(&proof_path, Some(problems_root), None)
            .map_err(|e| format!("{}: {e}", proof_path.display()))?;
        let proof_bytes = job.proof_text.len();
        let problem = job.problem.as_ref().map(|owned| owned.problem());
        let problem_bytes = job
            .problem
            .as_ref()
            .map(|owned| owned.source().len())
            .unwrap_or(0);

        let problem_analysis = problem.map(|problem| analyze_problem(problem));
        let empty_problem = ProblemAnalysis::default();
        let problem_analysis_ref = problem_analysis.as_ref().unwrap_or(&empty_problem);

        let first_failure = normalize_failure(&item.detail);
        let detail_node = detail_node_name(&item.detail);

        let mut row = Row::new();
        row.s("edition", &item.edition)
            .s("division", &item.division)
            .s("problem", &item.problem)
            .s("v23_verdict", &item.verdict)
            .s("v23_detail", &item.detail)
            .s("first_failure", &first_failure)
            .s("detail_node", detail_node.as_deref().unwrap_or(""))
            .s("proof_bytes", proof_bytes)
            .s("problem_bytes", problem_bytes);

        let mut proof_summary = FeatureSummary::default();
        let mut all_shape_counts: HashMap<&'static str, usize> = HashMap::new();
        let mut nondef_shape_counts: HashMap<&'static str, usize> = HashMap::new();
        let mut proof_max_clause_width = 0usize;
        let mut proof_supported_clause_words = 0u64;
        let mut proof_shape_supported_nodes = 0usize;
        let mut proof_shape_fail_nodes = 0usize;
        let mut proof_def_shape_fail_nodes = 0usize;
        let mut proof_fof_file_leaves = 0usize;
        let mut proof_fof_leaves_special = 0usize;
        let mut proof_fof_leaves_special_matched = 0usize;
        let mut proof_fof_leaves_special_supported_gt0 = 0usize;
        let mut proof_fof_leaves_special_raw_gt0_supported0 = 0usize;
        let mut proof_fof_leaves_special_raw_zero = 0usize;
        let mut proof_fof_leaves_special_missing = 0usize;
        let mut proof_fof_leaves_special_skipped_pred = 0usize;
        let mut proof_fof_leaves_special_skipped_func = 0usize;
        let mut proof_fof_leaves_special_raw_clauses = 0usize;
        let mut proof_fof_leaves_special_supported_clauses = 0usize;

        let mut proof_def_rows = 0usize;
        let mut proof_def_shape_fof_iff = 0usize;
        let mut proof_def_shape_fof_eq = 0usize;
        let mut proof_def_shape_cnf_eq = 0usize;
        let mut proof_def_shape_other = 0usize;
        let mut proof_def_declared_arity_max = 0usize;
        let mut proof_def_declared_arity_gt2 = 0usize;
        let mut proof_def_declared_missing = 0usize;
        let mut proof_def_shape_supported_rows = 0usize;
        let mut proof_def_shape_fail_rows = 0usize;

        let mut first_fail_node_found = false;
        let mut first_fail_node_role = String::new();
        let mut first_fail_node_rule = String::new();
        let mut first_fail_node_shape = String::new();
        let mut first_fail_node_max_pred_arity = 0usize;
        let mut first_fail_node_max_func_arity = 0usize;
        let mut first_fail_node_defined_symbol = false;
        let mut first_fail_node_numeric = false;
        let mut first_fail_node_distinct_object = false;
        let mut first_fail_node_distinct_pred = false;
        let mut first_fail_node_is_definition = false;
        let mut first_fail_node_declared_symbol = String::new();
        let mut first_fail_node_declared_arity = String::new();
        let mut first_fail_leaf_special = false;
        let mut first_fail_leaf_source_formula = String::new();
        let mut first_fail_leaf_raw_clauses = String::new();
        let mut first_fail_leaf_supported_clauses = String::new();
        let mut first_fail_leaf_skipped_pred_clauses = String::new();
        let mut first_fail_leaf_skipped_func_clauses = String::new();
        let mut first_fail_leaf_missing = false;

        let proof = job.proof.problem();
        for af in &proof.formulas {
            let ff = walk_annotated_formula(af);
            proof_summary.add(af, &ff);
            let shape = classify_af(af);
            *all_shape_counts.entry(shape.category).or_default() += 1;
            let is_intro_def = is_introduced_definition(af);
            let is_role_def = af.role() == FormulaRole::Definition;
            let is_definition_like = is_intro_def || is_role_def;
            if !is_definition_like {
                *nondef_shape_counts.entry(shape.category).or_default() += 1;
            }
            if shape.supported {
                proof_shape_supported_nodes += 1;
                proof_supported_clause_words += shape.clause_words;
            } else {
                proof_shape_fail_nodes += 1;
                if is_definition_like {
                    proof_def_shape_fail_nodes += 1;
                }
            }
            proof_max_clause_width = proof_max_clause_width.max(shape.width);

            let annotations = af.annotations();
            let rule = annotations
                .map(|a| {
                    a.inference_rule().unwrap_or_else(|| {
                        if a.file_source().is_some() {
                            "file"
                        } else {
                            "other"
                        }
                    })
                })
                .unwrap_or("none");

            let is_definition_target = detail_node.as_deref() == Some(af.name());
            if is_definition_target {
                first_fail_node_found = true;
                first_fail_node_role = af.role().as_str().to_string();
                first_fail_node_rule = rule.to_string();
                first_fail_node_shape = shape.category.to_string();
                first_fail_node_max_pred_arity = ff.max_pred_arity;
                first_fail_node_max_func_arity = ff.max_func_arity;
                first_fail_node_defined_symbol = ff.defined_atom || ff.defined_func;
                first_fail_node_numeric = ff.numeric;
                first_fail_node_distinct_object = ff.distinct_object;
                first_fail_node_distinct_pred = ff.distinct_pred;
                first_fail_node_is_definition = is_definition_like;
            }

            if is_role_def || is_intro_def {
                proof_def_rows += 1;
                let declared = declared_definition_symbol(af).map(str::to_string);
                let (definition_shape, head_arity, head_kind) =
                    definition_shape(af, declared.as_deref());
                let declared_arity = head_arity.or_else(|| {
                    declared
                        .as_deref()
                        .and_then(|name| symbol_arity_in_af(af, name))
                });
                match definition_shape {
                    "fof_iff_pred" | "fof_iff_other" => proof_def_shape_fof_iff += 1,
                    "fof_eq_func" | "fof_eq_other" => proof_def_shape_fof_eq += 1,
                    "cnf_eq_func" | "cnf_eq_other" => proof_def_shape_cnf_eq += 1,
                    _ => proof_def_shape_other += 1,
                }
                if let Some(arity) = declared_arity {
                    proof_def_declared_arity_max = proof_def_declared_arity_max.max(arity);
                    if arity > 2 {
                        proof_def_declared_arity_gt2 += 1;
                    }
                }
                if declared.is_none() {
                    proof_def_declared_missing += 1;
                }
                if shape.supported {
                    proof_def_shape_supported_rows += 1;
                } else {
                    proof_def_shape_fail_rows += 1;
                }
                let raw_problem_mentions = declared
                    .as_deref()
                    .is_some_and(|name| problem_analysis_ref.raw_symbols.contains(name));
                let supported_input_mentions = declared.as_deref().is_some_and(|name| {
                    problem_analysis_ref.supported_input_symbols.contains(name)
                });
                let skipped_clause_mentions = declared
                    .as_deref()
                    .is_some_and(|name| problem_analysis_ref.skipped_clause_symbols.contains(name));

                let mut def_row = Row::new();
                def_row
                    .s("edition", &item.edition)
                    .s("division", &item.division)
                    .s("problem", &item.problem)
                    .s("node_name", af.name())
                    .s("role", af.role().as_str())
                    .s("introduced_definition", usize::from(is_intro_def))
                    .s("inference_rule", rule)
                    .s("declared_symbol", declared.as_deref().unwrap_or(""))
                    .s(
                        "declared_arity",
                        declared_arity.map_or_else(|| "none".to_string(), |v| v.to_string()),
                    )
                    .s("definition_shape", definition_shape)
                    .s("head_kind", head_kind)
                    .s("shape_supported", usize::from(shape.supported))
                    .s("shape_category", shape.category)
                    .s("node_max_pred_arity", ff.max_pred_arity)
                    .s("node_max_func_arity", ff.max_func_arity)
                    .s(
                        "node_uses_defined_symbol",
                        usize::from(ff.defined_atom || ff.defined_func),
                    )
                    .s("node_uses_numeric", usize::from(ff.numeric))
                    .s("node_uses_distinct_object", usize::from(ff.distinct_object))
                    .s("node_uses_distinct_pred", usize::from(ff.distinct_pred))
                    .s("raw_problem_mentions", usize::from(raw_problem_mentions))
                    .s(
                        "supported_input_mentions",
                        usize::from(supported_input_mentions),
                    )
                    .s(
                        "skipped_clause_mentions",
                        usize::from(skipped_clause_mentions),
                    )
                    .s(
                        "first_failure_is_definition",
                        usize::from(first_failure == "unsupported definition form in Verus bridge"),
                    );
                push_row(&mut definition_rows, &mut definition_header, def_row)?;

                if is_definition_target {
                    first_fail_node_declared_symbol = declared.unwrap_or_default();
                    first_fail_node_declared_arity =
                        declared_arity.map_or_else(|| "none".to_string(), |v| v.to_string());
                }
            }

            if let Some((_, source_name)) = annotations.and_then(|a| a.file_source()) {
                proof_fof_file_leaves += 1;
                let special = !is_definition_like
                    && (af.role() == FormulaRole::Conjecture || !shape.supported);
                if special {
                    proof_fof_leaves_special += 1;
                    if is_definition_target {
                        first_fail_leaf_special = true;
                        first_fail_leaf_source_formula = source_name.to_string();
                    }
                    match problem_analysis_ref.by_name.get(source_name) {
                        Some(info) => {
                            proof_fof_leaves_special_matched += 1;
                            proof_fof_leaves_special_raw_clauses += info.raw_clauses;
                            proof_fof_leaves_special_supported_clauses += info.supported_clauses;
                            proof_fof_leaves_special_skipped_pred += info.skipped_pred;
                            proof_fof_leaves_special_skipped_func += info.skipped_func;
                            if info.raw_clauses == 0 {
                                proof_fof_leaves_special_raw_zero += 1;
                            } else if info.supported_clauses == 0 {
                                proof_fof_leaves_special_raw_gt0_supported0 += 1;
                            } else {
                                proof_fof_leaves_special_supported_gt0 += 1;
                            }
                            if is_definition_target {
                                first_fail_leaf_raw_clauses = info.raw_clauses.to_string();
                                first_fail_leaf_supported_clauses =
                                    info.supported_clauses.to_string();
                                first_fail_leaf_skipped_pred_clauses =
                                    info.skipped_pred.to_string();
                                first_fail_leaf_skipped_func_clauses =
                                    info.skipped_func.to_string();
                            }
                        }
                        None => {
                            proof_fof_leaves_special_missing += 1;
                            if is_definition_target {
                                first_fail_leaf_missing = true;
                            }
                        }
                    }
                }
            }
        }

        let nodes = proof_summary.total_nodes;
        let nondef_fail_nodes: usize = nondef_shape_counts
            .iter()
            .filter(|(category, _)| !category.starts_with("supported_"))
            .map(|(_, count)| *count)
            .sum();
        let count_cat = |category: &str| nondef_shape_counts.get(category).copied().unwrap_or(0);
        let pred_arity = count_cat("pred_arity_gt2");
        let func_arity = count_cat("func_arity_gt2");
        let width = count_cat("cnf_width_gt64") + count_cat("fof_width_gt64");
        let interpreted_term = count_cat("term_defined_func")
            + count_cat("term_system_func")
            + count_cat("term_numeric")
            + count_cat("term_distinct_object");
        let fof_sequent = count_cat("fof_sequent");
        let fof_existential = count_cat("fof_existential");
        let fof_connective = count_cat("fof_connective");
        let fof_quantifier_body = count_cat("fof_quantifier_body");
        let fof_defined_system_atom = count_cat("fof_defined_atom") + count_cat("fof_system_atom");
        let fof_truth = count_cat("fof_truth_literal");
        let fof_var = count_cat("fof_shadowed_var") + count_cat("unbound_fof_var");
        let fof_depth = count_cat("term_depth_gt64")
            + count_cat("fof_prefix_depth_gt64")
            + count_cat("fof_depth_gt64");
        let cnf_atom = count_cat("cnf_defined_atom")
            + count_cat("cnf_system_atom")
            + count_cat("cnf_true_false_atom");
        let non_fof_cnf = count_cat("non_fof_cnf_dialect");
        let accounted = pred_arity
            + func_arity
            + width
            + interpreted_term
            + fof_sequent
            + fof_existential
            + fof_connective
            + fof_quantifier_body
            + fof_defined_system_atom
            + fof_truth
            + fof_var
            + fof_depth
            + cnf_atom
            + non_fof_cnf;
        let other = nondef_fail_nodes.saturating_sub(accounted);

        row.s("proof_nodes", nodes)
            .s(
                "proof_logical_nodes",
                proof_summary
                    .total_nodes
                    .saturating_sub(proof_summary.type_nodes),
            )
            .s("proof_fof_nodes", proof_summary.fof_nodes)
            .s("proof_cnf_nodes", proof_summary.cnf_nodes)
            .s(
                "proof_other_dialect_nodes",
                proof_summary.other_dialect_nodes,
            )
            .s("proof_type_nodes", proof_summary.type_nodes)
            .s("proof_premise_nodes", proof_summary.premise_nodes)
            .s("proof_conjecture_nodes", proof_summary.conjecture_nodes)
            .s(
                "proof_definition_role_nodes",
                proof_summary.definition_role_nodes,
            )
            .s(
                "proof_introduced_definition_nodes",
                proof_summary.introduced_definition_nodes,
            )
            .s("proof_max_pred_arity", proof_summary.max_pred_arity)
            .s("proof_max_func_arity", proof_summary.max_func_arity)
            .s("proof_max_term_depth", proof_summary.max_term_depth)
            .s("proof_max_formula_depth", proof_summary.max_formula_depth)
            .s("proof_max_clause_width", proof_max_clause_width)
            .s("proof_nodes_pred_gt2", proof_summary.nodes_pred_gt2)
            .s("proof_nodes_func_gt2", proof_summary.nodes_func_gt2)
            .s("proof_nodes_defined_atom", proof_summary.nodes_defined_atom)
            .s("proof_nodes_defined_func", proof_summary.nodes_defined_func)
            .s(
                "proof_nodes_defined_symbol",
                proof_summary.nodes_defined_symbol,
            )
            .s("proof_nodes_system", proof_summary.nodes_system)
            .s("proof_nodes_numeric", proof_summary.nodes_numeric)
            .s(
                "proof_nodes_distinct_object",
                proof_summary.nodes_distinct_object,
            )
            .s(
                "proof_nodes_distinct_pred",
                proof_summary.nodes_distinct_pred,
            )
            .s("proof_nodes_true_false", proof_summary.nodes_true_false)
            .s("proof_nodes_fof_forall", proof_summary.nodes_fof_forall)
            .s("proof_nodes_fof_exists", proof_summary.nodes_fof_exists)
            .s("proof_nodes_fof_sequent", proof_summary.nodes_fof_sequent)
            .s("proof_nodes_fof_impl", proof_summary.nodes_fof_impl)
            .s("proof_nodes_fof_iff", proof_summary.nodes_fof_iff)
            .s("proof_nodes_fof_negation", proof_summary.nodes_fof_negation)
            .s(
                "proof_nodes_fof_other_connective",
                proof_summary.nodes_fof_other_connective,
            )
            .s("proof_shape_supported_nodes", proof_shape_supported_nodes)
            .s("proof_shape_fail_nodes", proof_shape_fail_nodes)
            .s("proof_def_shape_fail_nodes", proof_def_shape_fail_nodes)
            .s("proof_nondef_shape_fail_nodes", nondef_fail_nodes)
            .s("proof_nondef_fail_pred_arity", pred_arity)
            .s("proof_nondef_fail_func_arity", func_arity)
            .s("proof_nondef_fail_interpreted_term", interpreted_term)
            .s("proof_nondef_fail_width", width)
            .s("proof_nondef_fail_fof_sequent", fof_sequent)
            .s("proof_nondef_fail_fof_existential", fof_existential)
            .s("proof_nondef_fail_fof_connective", fof_connective)
            .s("proof_nondef_fail_fof_quantifier_body", fof_quantifier_body)
            .s(
                "proof_nondef_fail_fof_defined_system_atom",
                fof_defined_system_atom,
            )
            .s("proof_nondef_fail_fof_truth", fof_truth)
            .s("proof_nondef_fail_fof_var", fof_var)
            .s("proof_nondef_fail_fof_depth", fof_depth)
            .s("proof_nondef_fail_cnf_atom", cnf_atom)
            .s("proof_nondef_fail_non_fof_cnf", non_fof_cnf)
            .s("proof_nondef_fail_other", other)
            .s("proof_fof_file_leaves", proof_fof_file_leaves)
            .s("proof_fof_leaves_special", proof_fof_leaves_special)
            .s(
                "proof_fof_leaves_special_matched",
                proof_fof_leaves_special_matched,
            )
            .s(
                "proof_fof_leaves_special_supported_gt0",
                proof_fof_leaves_special_supported_gt0,
            )
            .s(
                "proof_fof_leaves_special_raw_gt0_supported0",
                proof_fof_leaves_special_raw_gt0_supported0,
            )
            .s(
                "proof_fof_leaves_special_raw_zero",
                proof_fof_leaves_special_raw_zero,
            )
            .s(
                "proof_fof_leaves_special_missing",
                proof_fof_leaves_special_missing,
            )
            .s(
                "proof_fof_leaves_special_skipped_pred_clauses",
                proof_fof_leaves_special_skipped_pred,
            )
            .s(
                "proof_fof_leaves_special_skipped_func_clauses",
                proof_fof_leaves_special_skipped_func,
            )
            .s(
                "proof_fof_leaves_special_raw_clauses",
                proof_fof_leaves_special_raw_clauses,
            )
            .s(
                "proof_fof_leaves_special_supported_clauses",
                proof_fof_leaves_special_supported_clauses,
            )
            .s("proof_supported_clause_words", proof_supported_clause_words)
            .s(
                "proof_wire_min_words_proxy",
                proof_supported_clause_words + 4 * nodes as u64,
            )
            .s("proof_def_rows", proof_def_rows)
            .s("proof_def_shape_fof_iff", proof_def_shape_fof_iff)
            .s("proof_def_shape_fof_eq", proof_def_shape_fof_eq)
            .s("proof_def_shape_cnf_eq", proof_def_shape_cnf_eq)
            .s("proof_def_shape_other", proof_def_shape_other)
            .s("proof_def_declared_arity_max", proof_def_declared_arity_max)
            .s("proof_def_declared_arity_gt2", proof_def_declared_arity_gt2)
            .s("proof_def_declared_missing", proof_def_declared_missing)
            .s(
                "proof_def_shape_supported_rows",
                proof_def_shape_supported_rows,
            )
            .s("proof_def_shape_fail_rows", proof_def_shape_fail_rows)
            .s("first_fail_node_found", usize::from(first_fail_node_found))
            .s("first_fail_node_role", first_fail_node_role)
            .s("first_fail_node_rule", first_fail_node_rule)
            .s("first_fail_node_shape", first_fail_node_shape)
            .s(
                "first_fail_node_max_pred_arity",
                first_fail_node_max_pred_arity,
            )
            .s(
                "first_fail_node_max_func_arity",
                first_fail_node_max_func_arity,
            )
            .s(
                "first_fail_node_defined_symbol",
                usize::from(first_fail_node_defined_symbol),
            )
            .s(
                "first_fail_node_numeric",
                usize::from(first_fail_node_numeric),
            )
            .s(
                "first_fail_node_distinct_object",
                usize::from(first_fail_node_distinct_object),
            )
            .s(
                "first_fail_node_distinct_pred",
                usize::from(first_fail_node_distinct_pred),
            )
            .s(
                "first_fail_node_is_definition",
                usize::from(first_fail_node_is_definition),
            )
            .s(
                "first_fail_node_declared_symbol",
                first_fail_node_declared_symbol,
            )
            .s(
                "first_fail_node_declared_arity",
                first_fail_node_declared_arity,
            )
            .s(
                "first_fail_leaf_special",
                usize::from(first_fail_leaf_special),
            )
            .s(
                "first_fail_leaf_source_formula",
                first_fail_leaf_source_formula,
            )
            .s("first_fail_leaf_raw_clauses", first_fail_leaf_raw_clauses)
            .s(
                "first_fail_leaf_supported_clauses",
                first_fail_leaf_supported_clauses,
            )
            .s(
                "first_fail_leaf_skipped_pred_clauses",
                first_fail_leaf_skipped_pred_clauses,
            )
            .s(
                "first_fail_leaf_skipped_func_clauses",
                first_fail_leaf_skipped_func_clauses,
            )
            .s(
                "first_fail_leaf_missing",
                usize::from(first_fail_leaf_missing),
            );

        let p = &problem_analysis_ref;
        let problem_has_defined = p.summary.nodes_defined_symbol > 0;
        let problem_has_numeric = p.summary.nodes_numeric > 0;
        let problem_has_distinct_object = p.summary.nodes_distinct_object > 0;
        let problem_has_distinct_pred = p.summary.nodes_distinct_pred > 0;
        let problem_has_system = p.summary.nodes_system > 0;
        row.s("problem_total_formulas", p.summary.total_nodes)
            .s("problem_fof_formulas", p.summary.fof_nodes)
            .s("problem_cnf_formulas", p.summary.cnf_nodes)
            .s(
                "problem_other_dialect_formulas",
                p.summary.other_dialect_nodes,
            )
            .s("problem_type_formulas", p.summary.type_nodes)
            .s("problem_premise_formulas", p.summary.premise_nodes)
            .s("problem_conjecture_formulas", p.summary.conjecture_nodes)
            .s(
                "problem_definition_role_formulas",
                p.summary.definition_role_nodes,
            )
            .s(
                "problem_introduced_definition_formulas",
                p.summary.introduced_definition_nodes,
            )
            .s("problem_duplicate_names", usize::from(p.duplicate_names))
            .s("problem_max_pred_arity", p.summary.max_pred_arity)
            .s("problem_max_func_arity", p.summary.max_func_arity)
            .s("problem_max_term_depth", p.summary.max_term_depth)
            .s("problem_max_formula_depth", p.summary.max_formula_depth)
            .s("problem_max_cnf_width", p.max_cnf_width)
            .s("problem_nodes_pred_gt2", p.summary.nodes_pred_gt2)
            .s("problem_nodes_func_gt2", p.summary.nodes_func_gt2)
            .s("problem_nodes_defined_atom", p.summary.nodes_defined_atom)
            .s("problem_nodes_defined_func", p.summary.nodes_defined_func)
            .s(
                "problem_nodes_defined_symbol",
                p.summary.nodes_defined_symbol,
            )
            .s("problem_nodes_system", p.summary.nodes_system)
            .s("problem_nodes_numeric", p.summary.nodes_numeric)
            .s(
                "problem_nodes_distinct_object",
                p.summary.nodes_distinct_object,
            )
            .s("problem_nodes_distinct_pred", p.summary.nodes_distinct_pred)
            .s("problem_nodes_true_false", p.summary.nodes_true_false)
            .s("problem_nodes_fof_exists", p.summary.nodes_fof_exists)
            .s("problem_nodes_fof_impl", p.summary.nodes_fof_impl)
            .s("problem_nodes_fof_iff", p.summary.nodes_fof_iff)
            .s("problem_nodes_fof_sequent", p.summary.nodes_fof_sequent)
            .s("problem_raw_has_defined", usize::from(problem_has_defined))
            .s("problem_raw_has_numeric", usize::from(problem_has_numeric))
            .s(
                "problem_raw_has_distinct_object",
                usize::from(problem_has_distinct_object),
            )
            .s(
                "problem_raw_has_distinct_pred",
                usize::from(problem_has_distinct_pred),
            )
            .s("problem_raw_has_system", usize::from(problem_has_system))
            .s("problem_clausify_formulas", p.clausify_formulas)
            .s("problem_clausified_raw_clauses", p.clausified_raw_clauses)
            .s(
                "problem_clausified_supported_clauses",
                p.clausified_supported_clauses,
            )
            .s(
                "problem_clausified_skipped_clauses",
                p.clausified_skipped_clauses,
            )
            .s(
                "problem_clausified_skipped_pred_clauses",
                p.clausified_skipped_pred_clauses,
            )
            .s(
                "problem_clausified_skipped_func_clauses",
                p.clausified_skipped_func_clauses,
            )
            .s(
                "problem_clausified_zero_clause_formulas",
                p.clausified_zero_clause_formulas,
            )
            .s(
                "problem_clausified_all_skipped_formulas",
                p.clausified_all_skipped_formulas,
            )
            .s("problem_clausified_max_width", p.clausified_max_width)
            .s(
                "problem_clausified_max_pred_arity",
                p.clausified_max_pred_arity,
            )
            .s(
                "problem_clausified_max_func_arity",
                p.clausified_max_func_arity,
            )
            .s(
                "problem_clausified_supported_words",
                p.clausified_supported_words,
            )
            .s(
                "problem_clausified_supported_with_dollar",
                p.clausified_supported_with_dollar,
            )
            .s("problem_cnf_premise_formulas", p.cnf_premise_formulas)
            .s(
                "problem_cnf_premise_supported_clauses",
                p.cnf_premise_supported,
            )
            .s(
                "problem_cnf_premise_skipped_formulas",
                p.cnf_premise_skipped,
            )
            .s("problem_cnf_premise_max_width", p.cnf_premise_max_width)
            .s(
                "problem_bridge_input_clauses",
                p.cnf_premise_supported + p.clausified_supported_clauses,
            )
            .s(
                "problem_bridge_input_words",
                p.cnf_premise_supported_words + p.clausified_supported_words,
            )
            .s("problem_raw_symbol_count", p.raw_symbols.len())
            .s(
                "problem_supported_input_symbol_count",
                p.supported_input_symbols.len(),
            )
            .s(
                "problem_skipped_clause_symbol_count",
                p.skipped_clause_symbols.len(),
            );

        push_row(&mut census_rows, &mut census_header, row)?;

        let mut categories: Vec<_> = all_shape_counts.into_iter().collect();
        categories.sort_by_key(|(category, _)| *category);
        for (category, count) in categories {
            let mut shape_row = Row::new();
            shape_row
                .s("edition", &item.edition)
                .s("division", &item.division)
                .s("problem", &item.problem)
                .s("category", category)
                .s("count", count);
            push_row(&mut shape_rows, &mut shape_header, shape_row)?;
        }

        processed += 1;
        if processed.is_multiple_of(25) {
            eprintln!(
                "representation_census: processed {processed}/{}",
                cohort.len()
            );
        }
    }

    write_tsv(
        &config.out_dir.join("census.tsv"),
        census_header.as_ref(),
        &census_rows,
    )?;
    write_tsv(
        &config.out_dir.join("node_shapes.tsv"),
        shape_header.as_ref(),
        &shape_rows,
    )?;
    write_tsv(
        &config.out_dir.join("definition_nodes.tsv"),
        definition_header.as_ref(),
        &definition_rows,
    )?;
    eprintln!(
        "representation_census: wrote {} rows to {}",
        processed,
        config.out_dir.display()
    );
    Ok(())
}

fn parse_args() -> Result<Config, String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut cohort = None;
    let mut out_dir = None;
    let mut limit = None;
    let mut roots = HashMap::new();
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
                roots
                    .entry("casc-30".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .0 = PathBuf::from(value);
            }
            "--casc30-problems" => {
                roots
                    .entry("casc-30".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .1 = PathBuf::from(value);
            }
            "--casc-j12-proofs" => {
                roots
                    .entry("casc-j12".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .0 = PathBuf::from(value);
            }
            "--casc-j12-problems" => {
                roots
                    .entry("casc-j12".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .1 = PathBuf::from(value);
            }
            "--casc-j13-proofs" => {
                roots
                    .entry("casc-j13".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .0 = PathBuf::from(value);
            }
            "--casc-j13-problems" => {
                roots
                    .entry("casc-j13".to_string())
                    .or_insert_with(|| (PathBuf::new(), PathBuf::new()))
                    .1 = PathBuf::from(value);
            }
            _ => return Err(format!("unknown argument {key}")),
        }
        i += 2;
    }
    for (edition, (proofs, problems)) in &roots {
        if proofs.as_os_str().is_empty() || problems.as_os_str().is_empty() {
            return Err(format!("incomplete roots for {edition}"));
        }
    }
    Ok(Config {
        cohort: cohort.ok_or("missing --cohort")?,
        out_dir: out_dir.ok_or("missing --out")?,
        limit,
        roots,
    })
}

struct CohortRow {
    edition: String,
    division: String,
    problem: String,
    verdict: String,
    detail: String,
}

fn parse_cohort(text: &str) -> Result<Vec<CohortRow>, String> {
    let mut rows = Vec::new();
    for (line_no, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(5, '\t').collect();
        if cols.len() < 5 {
            if line_no == 0 && line.starts_with("edition\t") {
                continue;
            }
            return Err(format!(
                "cohort line {} has {} columns, expected 5",
                line_no + 1,
                cols.len()
            ));
        }
        if line_no == 0 && cols[0] == "edition" {
            continue;
        }
        rows.push(CohortRow {
            edition: cols[0].to_string(),
            division: cols[1].to_string(),
            problem: cols[2].to_string(),
            verdict: cols[3].to_string(),
            detail: cols[4].to_string(),
        });
    }
    Ok(rows)
}

fn normalize_failure(detail: &str) -> String {
    let s = detail.trim();
    if let Some(rest) = s.strip_prefix("node `")
        && let Some(end) = rest.find('`')
    {
        let after = rest[end + 1..].trim_start();
        let after = after.strip_prefix(':').map_or(after, str::trim_start);
        return after.to_string();
    }
    if let Some(rest) = s.strip_prefix("node ")
        && let Some((_, tail)) = rest.split_once(": ")
    {
        return tail.trim_start().to_string();
    }
    s.to_string()
}

fn detail_node_name(detail: &str) -> Option<String> {
    let s = detail.trim();
    if let Some(rest) = s.strip_prefix("node `") {
        let end = rest.find('`')?;
        return Some(rest[..end].to_string());
    }
    if let Some(rest) = s.strip_prefix("node ") {
        let name = rest
            .split(|c: char| c == ':' || c.is_whitespace())
            .next()
            .unwrap_or("");
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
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

fn push_row(
    rows: &mut Vec<String>,
    header: &mut Option<Vec<&'static str>>,
    row: Row,
) -> Result<(), String> {
    match header {
        Some(expected) => {
            if row.header() != *expected {
                return Err("inconsistent TSV column schema".to_string());
            }
        }
        None => *header = Some(row.header()),
    }
    rows.push(row.tsv());
    Ok(())
}

fn write_tsv(
    path: &Path,
    header: Option<&Vec<&'static str>>,
    rows: &[String],
) -> Result<(), String> {
    let mut out = String::new();
    if let Some(header) = header {
        out.push_str(&header.join("\t"));
        out.push('\n');
    }
    for row in rows {
        out.push_str(row);
        out.push('\n');
    }
    fs::write(path, out).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Raw AST feature traversal
// ---------------------------------------------------------------------------

#[derive(Default)]
struct FormulaFeatures {
    max_pred_arity: usize,
    max_func_arity: usize,
    max_term_depth: usize,
    max_formula_depth: usize,
    defined_atom: bool,
    defined_func: bool,
    system: bool,
    numeric: bool,
    distinct_object: bool,
    distinct_pred: bool,
    true_false: bool,
    fof_forall: bool,
    fof_exists: bool,
    fof_sequent: bool,
    fof_impl: bool,
    fof_iff: bool,
    fof_negation: bool,
    fof_other_connective: bool,
}

#[derive(Default)]
struct FeatureSummary {
    total_nodes: usize,
    fof_nodes: usize,
    cnf_nodes: usize,
    other_dialect_nodes: usize,
    type_nodes: usize,
    premise_nodes: usize,
    conjecture_nodes: usize,
    definition_role_nodes: usize,
    introduced_definition_nodes: usize,
    max_pred_arity: usize,
    max_func_arity: usize,
    max_term_depth: usize,
    max_formula_depth: usize,
    nodes_pred_gt2: usize,
    nodes_func_gt2: usize,
    nodes_defined_atom: usize,
    nodes_defined_func: usize,
    nodes_defined_symbol: usize,
    nodes_system: usize,
    nodes_numeric: usize,
    nodes_distinct_object: usize,
    nodes_distinct_pred: usize,
    nodes_true_false: usize,
    nodes_fof_forall: usize,
    nodes_fof_exists: usize,
    nodes_fof_sequent: usize,
    nodes_fof_impl: usize,
    nodes_fof_iff: usize,
    nodes_fof_negation: usize,
    nodes_fof_other_connective: usize,
}

impl FeatureSummary {
    fn add(&mut self, af: &AnnotatedFormula<'_>, ff: &FormulaFeatures) {
        self.total_nodes += 1;
        if af.is_fof() {
            self.fof_nodes += 1;
        } else if af.is_cnf() {
            self.cnf_nodes += 1;
        } else {
            self.other_dialect_nodes += 1;
        }
        let role = af.role();
        if role.is_type_declaration() {
            self.type_nodes += 1;
        }
        if role.is_premise() {
            self.premise_nodes += 1;
        }
        if role == FormulaRole::Conjecture {
            self.conjecture_nodes += 1;
        }
        if role == FormulaRole::Definition {
            self.definition_role_nodes += 1;
        }
        if is_introduced_definition(af) {
            self.introduced_definition_nodes += 1;
        }
        self.max_pred_arity = self.max_pred_arity.max(ff.max_pred_arity);
        self.max_func_arity = self.max_func_arity.max(ff.max_func_arity);
        self.max_term_depth = self.max_term_depth.max(ff.max_term_depth);
        self.max_formula_depth = self.max_formula_depth.max(ff.max_formula_depth);
        if ff.max_pred_arity > 2 {
            self.nodes_pred_gt2 += 1;
        }
        if ff.max_func_arity > 2 {
            self.nodes_func_gt2 += 1;
        }
        if ff.defined_atom {
            self.nodes_defined_atom += 1;
        }
        if ff.defined_func {
            self.nodes_defined_func += 1;
        }
        if ff.defined_atom || ff.defined_func {
            self.nodes_defined_symbol += 1;
        }
        if ff.system {
            self.nodes_system += 1;
        }
        if ff.numeric {
            self.nodes_numeric += 1;
        }
        if ff.distinct_object {
            self.nodes_distinct_object += 1;
        }
        if ff.distinct_pred {
            self.nodes_distinct_pred += 1;
        }
        if ff.true_false {
            self.nodes_true_false += 1;
        }
        if ff.fof_forall {
            self.nodes_fof_forall += 1;
        }
        if ff.fof_exists {
            self.nodes_fof_exists += 1;
        }
        if ff.fof_sequent {
            self.nodes_fof_sequent += 1;
        }
        if ff.fof_impl {
            self.nodes_fof_impl += 1;
        }
        if ff.fof_iff {
            self.nodes_fof_iff += 1;
        }
        if ff.fof_negation {
            self.nodes_fof_negation += 1;
        }
        if ff.fof_other_connective {
            self.nodes_fof_other_connective += 1;
        }
    }
}

fn walk_annotated_formula(af: &AnnotatedFormula<'_>) -> FormulaFeatures {
    let mut ff = FormulaFeatures::default();
    match af {
        AnnotatedFormula::FOF(f) => match &f.formula {
            FOFStatement::Logical(formula) => walk_fof_formula(formula, 0, &mut ff),
            FOFStatement::Sequent(lhs, rhs) => {
                ff.fof_sequent = true;
                for formula in lhs {
                    walk_fof_formula(formula, 0, &mut ff);
                }
                for formula in rhs {
                    walk_fof_formula(formula, 0, &mut ff);
                }
            }
        },
        AnnotatedFormula::CNF(f) => {
            let CNFStatement::Logical(formula) = &f.formula;
            walk_cnf_formula(formula, &mut ff);
        }
        _ => {}
    }
    ff
}

fn walk_fof_formula(formula: &FOFFormula<'_>, depth: usize, ff: &mut FormulaFeatures) {
    ff.max_formula_depth = ff.max_formula_depth.max(depth);
    match formula {
        FOFFormula::Atomic(atom) => walk_fof_atom(atom, ff),
        FOFFormula::Negation(inner) => {
            ff.fof_negation = true;
            walk_fof_formula(inner, depth + 1, ff);
        }
        FOFFormula::Parens(inner) => walk_fof_formula(inner, depth + 1, ff),
        FOFFormula::Quantified {
            quantifier,
            formula,
            ..
        } => {
            match quantifier {
                Quantifier::Forall => ff.fof_forall = true,
                Quantifier::Exists => ff.fof_exists = true,
            }
            walk_fof_formula(formula, depth + 1, ff);
        }
        FOFFormula::Binary {
            left,
            connective,
            right,
        } => {
            match connective {
                BinaryConnective::Impl | BinaryConnective::RevImpl => ff.fof_impl = true,
                BinaryConnective::Iff => ff.fof_iff = true,
                BinaryConnective::Xor
                | BinaryConnective::Nor
                | BinaryConnective::Nand
                | BinaryConnective::Or
                | BinaryConnective::And => {
                    if !matches!(connective, BinaryConnective::Or | BinaryConnective::And) {
                        ff.fof_other_connective = true;
                    }
                }
            }
            walk_fof_formula(left, depth + 1, ff);
            walk_fof_formula(right, depth + 1, ff);
        }
        FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
            walk_term_depth(left, ff);
            walk_term_depth(right, ff);
        }
    }
}

fn walk_fof_atom(atom: &FOFAtomicFormula<'_>, ff: &mut FormulaFeatures) {
    match atom {
        FOFAtomicFormula::Plain(_, args) => {
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        FOFAtomicFormula::Defined(name, args) => {
            ff.defined_atom = true;
            if name.0 == "distinct" {
                ff.distinct_pred = true;
            }
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        FOFAtomicFormula::System(_, args) => {
            ff.system = true;
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        FOFAtomicFormula::True | FOFAtomicFormula::False => ff.true_false = true,
    }
}

fn walk_cnf_formula(formula: &CNFFormula<'_>, ff: &mut FormulaFeatures) {
    match formula {
        CNFFormula::Disjunction(literals) => {
            for literal in literals {
                walk_cnf_literal(literal, ff);
            }
        }
        CNFFormula::Parens(inner) => walk_cnf_formula(inner, ff),
    }
}

fn walk_cnf_literal(literal: &CNFLiteral<'_>, ff: &mut FormulaFeatures) {
    match literal {
        CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => walk_cnf_atom(atom, ff),
        CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
            walk_term_depth(left, ff);
            walk_term_depth(right, ff);
        }
    }
}

fn walk_cnf_atom(atom: &CNFAtomicFormula<'_>, ff: &mut FormulaFeatures) {
    match atom {
        CNFAtomicFormula::Plain(_, args) => {
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        CNFAtomicFormula::Defined(name, args) => {
            ff.defined_atom = true;
            if name.0 == "distinct" {
                ff.distinct_pred = true;
            }
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        CNFAtomicFormula::System(_, args) => {
            ff.system = true;
            ff.max_pred_arity = ff.max_pred_arity.max(args.len());
            for arg in args {
                walk_term_depth(arg, ff);
            }
        }
        CNFAtomicFormula::True | CNFAtomicFormula::False => ff.true_false = true,
    }
}

fn walk_term_depth(term: &FOFTerm<'_>, ff: &mut FormulaFeatures) -> usize {
    let depth = match term {
        FOFTerm::Variable(_) => 0,
        FOFTerm::Number(_) => {
            ff.numeric = true;
            0
        }
        FOFTerm::DistinctObject(_) => {
            ff.distinct_object = true;
            0
        }
        FOFTerm::Function(_, args) => {
            ff.max_func_arity = ff.max_func_arity.max(args.len());
            if args.is_empty() {
                0
            } else {
                1 + args
                    .iter()
                    .map(|arg| walk_term_depth(arg, ff))
                    .max()
                    .unwrap_or(0)
            }
        }
        FOFTerm::DefinedFunction(_, args) => {
            ff.defined_func = true;
            ff.max_func_arity = ff.max_func_arity.max(args.len());
            if args.is_empty() {
                0
            } else {
                1 + args
                    .iter()
                    .map(|arg| walk_term_depth(arg, ff))
                    .max()
                    .unwrap_or(0)
            }
        }
        FOFTerm::SystemFunction(_, args) => {
            ff.system = true;
            ff.max_func_arity = ff.max_func_arity.max(args.len());
            if args.is_empty() {
                0
            } else {
                1 + args
                    .iter()
                    .map(|arg| walk_term_depth(arg, ff))
                    .max()
                    .unwrap_or(0)
            }
        }
    };
    ff.max_term_depth = ff.max_term_depth.max(depth);
    depth
}

fn is_introduced_definition(af: &AnnotatedFormula<'_>) -> bool {
    let Some(annotations) = af.annotations() else {
        return false;
    };
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = &annotations.source else {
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

fn declared_definition_symbol<'a>(af: &'a AnnotatedFormula<'a>) -> Option<&'a str> {
    let annotations = af.annotations()?;
    let GeneralTerm::Function(AtomicWord::Lower("introduced"), args) = &annotations.source else {
        return None;
    };
    let GeneralTerm::List(info) = args.get(1)? else {
        return None;
    };
    for item in info {
        let GeneralTerm::Function(AtomicWord::Lower("new_symbols"), args) = item else {
            continue;
        };
        let GeneralTerm::List(symbols) = args.get(1)? else {
            continue;
        };
        if symbols.len() == 1
            && let GeneralTerm::Word(AtomicWord::Lower(symbol) | AtomicWord::SingleQuoted(symbol)) =
                &symbols[0]
        {
            return Some(symbol);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Boundary-shape classification (census approximation of the Verus bridge gates)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ShapeInfo {
    supported: bool,
    category: &'static str,
    width: usize,
    clause_words: u64,
}

fn unsupported(category: &'static str, width: usize) -> ShapeInfo {
    ShapeInfo {
        supported: false,
        category,
        width,
        clause_words: 0,
    }
}

fn classify_af(af: &AnnotatedFormula<'_>) -> ShapeInfo {
    if af.is_cnf() {
        classify_cnf(af)
    } else if af.is_fof() {
        classify_fof(af)
    } else {
        unsupported("non_fof_cnf_dialect", 0)
    }
}

fn classify_cnf(af: &AnnotatedFormula<'_>) -> ShapeInfo {
    let Some(f) = af.as_cnf() else {
        return unsupported("non_fof_cnf_dialect", 0);
    };
    let CNFStatement::Logical(formula) = &f.formula;
    let literals = formula.literals();
    let width = literals.len();
    if width > MAX_CLAUSE_LITERALS {
        return unsupported("cnf_width_gt64", width);
    }
    let mut words = 1u64;
    for literal in literals {
        match literal {
            CNFLiteral::Positive(CNFAtomicFormula::False) if width == 1 => {}
            CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => {
                let positive = matches!(literal, CNFLiteral::Positive(_));
                match atom {
                    CNFAtomicFormula::Plain(_, args) => {
                        if args.len() > 2 {
                            return unsupported("pred_arity_gt2", width);
                        }
                        let mut term_words = 0u64;
                        for arg in args {
                            match fof_term_shape(arg, 0, None) {
                                Ok(w) => term_words += w,
                                Err(category) => return unsupported(category, width),
                            }
                        }
                        let _ = positive;
                        words += 3 + term_words;
                    }
                    CNFAtomicFormula::Defined(_, _) => {
                        return unsupported("cnf_defined_atom", width);
                    }
                    CNFAtomicFormula::System(_, _) => {
                        return unsupported("cnf_system_atom", width);
                    }
                    CNFAtomicFormula::True | CNFAtomicFormula::False => {
                        return unsupported("cnf_true_false_atom", width);
                    }
                }
            }
            CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                let mut term_words = 0u64;
                for term in [left, right] {
                    match fof_term_shape(term, 0, None) {
                        Ok(w) => term_words += w,
                        Err(category) => return unsupported(category, width),
                    }
                }
                words += 2 + term_words;
            }
        }
    }
    ShapeInfo {
        supported: true,
        category: "supported_cnf",
        width,
        clause_words: words,
    }
}

fn classify_fof(af: &AnnotatedFormula<'_>) -> ShapeInfo {
    let Some(f) = af.as_fof() else {
        return unsupported("non_fof_cnf_dialect", 0);
    };
    let FOFStatement::Logical(body) = &f.formula else {
        return unsupported("fof_sequent", 0);
    };
    let mut body: &FOFFormula<'_> = body;
    let mut bound = HashSet::new();
    let mut prefix_depth = 0usize;
    loop {
        if prefix_depth >= MAX_TERM_DEPTH {
            return unsupported("fof_prefix_depth_gt64", 0);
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
                    if !bound.insert((*variable).to_string()) {
                        return unsupported("fof_shadowed_var", 0);
                    }
                }
                body = formula.as_ref();
                prefix_depth += 1;
            }
            FOFFormula::Quantified {
                quantifier: Quantifier::Exists,
                ..
            } => return unsupported("fof_existential", 0),
            _ => break,
        }
    }
    let mut state = FofAppendState {
        bound: &bound,
        width: 0,
        words: 0,
    };
    match fof_append(body, true, prefix_depth, &mut state) {
        Ok(()) => ShapeInfo {
            supported: true,
            category: "supported_fof",
            width: state.width,
            clause_words: state.words,
        },
        Err(category) => unsupported(category, state.width),
    }
}

struct FofAppendState<'a> {
    bound: &'a HashSet<String>,
    width: usize,
    words: u64,
}

fn fof_append(
    formula: &FOFFormula<'_>,
    positive: bool,
    depth: usize,
    state: &mut FofAppendState<'_>,
) -> Result<(), &'static str> {
    if depth >= MAX_TERM_DEPTH {
        return Err("fof_depth_gt64");
    }
    match formula {
        FOFFormula::Parens(inner) => fof_append(inner, positive, depth + 1, state),
        FOFFormula::Negation(inner) => fof_append(inner, !positive, depth + 1, state),
        FOFFormula::Binary {
            left,
            connective: BinaryConnective::Or,
            right,
        } if positive => {
            fof_append(left, true, depth + 1, state)?;
            fof_append(right, true, depth + 1, state)
        }
        FOFFormula::Binary { .. } => Err("fof_connective"),
        FOFFormula::Atomic(FOFAtomicFormula::Plain(_, args)) => {
            if args.len() > 2 {
                return Err("pred_arity_gt2");
            }
            let mut term_words = 0u64;
            for arg in args {
                term_words += fof_term_shape(arg, 0, Some(state.bound))?;
            }
            state.width += 1;
            if state.width > MAX_CLAUSE_LITERALS {
                return Err("fof_width_gt64");
            }
            state.words += 3 + term_words;
            Ok(())
        }
        FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
            let term_words = fof_term_shape(left, 0, Some(state.bound))?
                + fof_term_shape(right, 0, Some(state.bound))?;
            state.width += 1;
            if state.width > MAX_CLAUSE_LITERALS {
                return Err("fof_width_gt64");
            }
            state.words += 2 + term_words;
            Ok(())
        }
        FOFFormula::Atomic(FOFAtomicFormula::False) if positive => Ok(()),
        FOFFormula::Atomic(FOFAtomicFormula::True) if !positive => Ok(()),
        FOFFormula::Atomic(FOFAtomicFormula::Defined(_, _)) => Err("fof_defined_atom"),
        FOFFormula::Atomic(FOFAtomicFormula::System(_, _)) => Err("fof_system_atom"),
        FOFFormula::Atomic(FOFAtomicFormula::True | FOFAtomicFormula::False) => {
            Err("fof_truth_literal")
        }
        FOFFormula::Quantified { .. } => Err("fof_quantifier_body"),
    }
}

fn fof_term_shape(
    term: &FOFTerm<'_>,
    depth: usize,
    bound: Option<&HashSet<String>>,
) -> Result<u64, &'static str> {
    if depth >= MAX_TERM_DEPTH {
        return Err("term_depth_gt64");
    }
    match term {
        FOFTerm::Variable(name) => {
            if let Some(bound) = bound
                && !bound.contains(*name)
            {
                return Err("unbound_fof_var");
            }
            Ok(2)
        }
        FOFTerm::Function(_, args) if args.len() <= 2 => {
            let mut words = 2u64;
            for arg in args {
                words += fof_term_shape(arg, depth + 1, bound)?;
            }
            Ok(words)
        }
        FOFTerm::Function(_, _) => Err("func_arity_gt2"),
        FOFTerm::DefinedFunction(_, _) => Err("term_defined_func"),
        FOFTerm::SystemFunction(_, _) => Err("term_system_func"),
        FOFTerm::Number(_) => Err("term_numeric"),
        FOFTerm::DistinctObject(_) => Err("term_distinct_object"),
    }
}

// ---------------------------------------------------------------------------
// Resolved-problem analysis and clausification census
// ---------------------------------------------------------------------------

#[derive(Default, Clone)]
struct FormulaClauseInfo {
    raw_clauses: usize,
    supported_clauses: usize,
    skipped_pred: usize,
    skipped_func: usize,
    max_width: usize,
    supported_words: u64,
}

#[derive(Default)]
struct ProblemAnalysis {
    summary: FeatureSummary,
    duplicate_names: bool,
    max_cnf_width: usize,
    cnf_premise_formulas: usize,
    cnf_premise_supported: usize,
    cnf_premise_skipped: usize,
    cnf_premise_max_width: usize,
    cnf_premise_supported_words: u64,
    clausify_formulas: usize,
    clausified_raw_clauses: usize,
    clausified_supported_clauses: usize,
    clausified_skipped_clauses: usize,
    clausified_skipped_pred_clauses: usize,
    clausified_skipped_func_clauses: usize,
    clausified_zero_clause_formulas: usize,
    clausified_all_skipped_formulas: usize,
    clausified_max_width: usize,
    clausified_max_pred_arity: usize,
    clausified_max_func_arity: usize,
    clausified_supported_words: u64,
    clausified_supported_with_dollar: usize,
    raw_symbols: HashSet<String>,
    supported_input_symbols: HashSet<String>,
    skipped_clause_symbols: HashSet<String>,
    by_name: HashMap<String, FormulaClauseInfo>,
}

fn analyze_problem(problem: &TPTPProblem<'_>) -> ProblemAnalysis {
    let mut analysis = ProblemAnalysis::default();
    let mut symbols = SymbolTable::new();

    for af in &problem.formulas {
        let name = af.name().to_string();
        let ff = walk_annotated_formula(af);
        analysis.summary.add(af, &ff);
        collect_symbol_names_af(af, &mut analysis.raw_symbols);

        let mut info = FormulaClauseInfo::default();
        let is_cnf_premise = af.is_cnf() && af.role() != FormulaRole::Conjecture;

        if is_cnf_premise {
            analysis.cnf_premise_formulas += 1;
            let width = cnf_raw_width(af);
            info.raw_clauses = 1;
            info.max_width = width;
            analysis.max_cnf_width = analysis.max_cnf_width.max(width);
            analysis.cnf_premise_max_width = analysis.cnf_premise_max_width.max(width);
            let shape = classify_af(af);
            if shape.supported {
                info.supported_clauses = 1;
                info.supported_words = shape.clause_words;
                analysis.cnf_premise_supported += 1;
                analysis.cnf_premise_supported_words += shape.clause_words;
                collect_symbol_names_af(af, &mut analysis.supported_input_symbols);
            } else {
                analysis.cnf_premise_skipped += 1;
                match shape.category {
                    "pred_arity_gt2" | "func_arity_gt2" => {
                        if shape.category == "pred_arity_gt2" {
                            info.skipped_pred = 1;
                        } else {
                            info.skipped_func = 1;
                        }
                    }
                    _ => {}
                }
                collect_symbol_names_af(af, &mut analysis.skipped_clause_symbols);
            }
        } else if af.is_fof() || af.is_cnf() {
            analysis.clausify_formulas += 1;
            let lowered = {
                let mut ctx = LowerCtx::new(&mut symbols);
                ctx.reset_vars();
                lower_annotated_formula(&mut ctx, af)
            };
            if let Some(lowered) = lowered {
                let formula = if af.role() == FormulaRole::Conjecture {
                    Formula::neg(lowered)
                } else {
                    lowered
                };
                let mut id_gen = ClauseIdGen::new();
                let clauses =
                    mrs_cnf::clausify(&formula, &mut symbols, &mut id_gen, af.name(), "axiom");
                info.raw_clauses = clauses.len();
                for clause in &clauses {
                    analysis.clausified_raw_clauses += 1;
                    analysis.clausified_max_width =
                        analysis.clausified_max_width.max(clause.literals.len());
                    info.max_width = info.max_width.max(clause.literals.len());
                    let mut scan = CoreClauseScan::default();
                    let words = scan_core_clause(clause, &mut scan);
                    analysis.clausified_max_pred_arity =
                        analysis.clausified_max_pred_arity.max(scan.max_pred_arity);
                    analysis.clausified_max_func_arity =
                        analysis.clausified_max_func_arity.max(scan.max_func_arity);
                    if scan.pred_bad {
                        info.skipped_pred += 1;
                        analysis.clausified_skipped_pred_clauses += 1;
                    }
                    if scan.func_bad {
                        info.skipped_func += 1;
                        analysis.clausified_skipped_func_clauses += 1;
                    }
                    if scan.supported() {
                        info.supported_clauses += 1;
                        info.supported_words += words;
                        analysis.clausified_supported_clauses += 1;
                        analysis.clausified_supported_words += words;
                        collect_core_clause_symbols(
                            clause,
                            &symbols,
                            &mut analysis.supported_input_symbols,
                        );
                        if core_clause_has_dollar_symbol(clause, &symbols) {
                            analysis.clausified_supported_with_dollar += 1;
                        }
                    } else {
                        analysis.clausified_skipped_clauses += 1;
                        collect_core_clause_symbols(
                            clause,
                            &symbols,
                            &mut analysis.skipped_clause_symbols,
                        );
                    }
                }
                if clauses.is_empty() {
                    analysis.clausified_zero_clause_formulas += 1;
                } else if info.supported_clauses == 0 {
                    analysis.clausified_all_skipped_formulas += 1;
                }
            }
        }

        if analysis.by_name.insert(name, info).is_some() {
            analysis.duplicate_names = true;
        }
    }
    analysis
}

#[derive(Default)]
struct CoreClauseScan {
    max_pred_arity: usize,
    max_func_arity: usize,
    pred_bad: bool,
    func_bad: bool,
}

impl CoreClauseScan {
    fn supported(&self) -> bool {
        !self.pred_bad && !self.func_bad
    }
}

fn scan_core_clause(clause: &mrs_core::clause::Clause, scan: &mut CoreClauseScan) -> u64 {
    let mut words = 1u64;
    for literal in &clause.literals {
        words += 1;
        match &literal.atom {
            Atom::Pred(_, args) => {
                scan.max_pred_arity = scan.max_pred_arity.max(args.len());
                if args.len() > 2 {
                    scan.pred_bad = true;
                }
                words += 2;
                for arg in args {
                    words += scan_core_term(arg, scan);
                }
            }
            Atom::Eq(left, right) => {
                words += 1;
                words += scan_core_term(left, scan);
                words += scan_core_term(right, scan);
            }
        }
    }
    words
}

fn scan_core_term(term: &Term, scan: &mut CoreClauseScan) -> u64 {
    match term {
        Term::Var(_) => 2,
        Term::App(_, args) => {
            scan.max_func_arity = scan.max_func_arity.max(args.len());
            if args.len() > 2 {
                scan.func_bad = true;
            }
            let mut words = 2u64;
            for arg in args {
                words += scan_core_term(arg, scan);
            }
            words
        }
    }
}

fn collect_core_clause_symbols(
    clause: &mrs_core::clause::Clause,
    symbols: &SymbolTable,
    out: &mut HashSet<String>,
) {
    for literal in &clause.literals {
        match &literal.atom {
            Atom::Pred(symbol, args) => {
                out.insert(symbols.resolve(*symbol).to_string());
                for arg in args {
                    collect_core_term_symbols(arg, symbols, out);
                }
            }
            Atom::Eq(left, right) => {
                collect_core_term_symbols(left, symbols, out);
                collect_core_term_symbols(right, symbols, out);
            }
        }
    }
}

fn collect_core_term_symbols(term: &Term, symbols: &SymbolTable, out: &mut HashSet<String>) {
    if let Term::App(symbol, args) = term {
        out.insert(symbols.resolve(*symbol).to_string());
        for arg in args {
            collect_core_term_symbols(arg, symbols, out);
        }
    }
}

fn core_clause_has_dollar_symbol(clause: &mrs_core::clause::Clause, symbols: &SymbolTable) -> bool {
    fn term(t: &Term, symbols: &SymbolTable) -> bool {
        match t {
            Term::Var(_) => false,
            Term::App(symbol, args) => {
                let name = symbols.resolve(*symbol);
                name.starts_with('$') || args.iter().any(|arg| term(arg, symbols))
            }
        }
    }
    clause.literals.iter().any(|literal| match &literal.atom {
        Atom::Pred(symbol, args) => {
            let name = symbols.resolve(*symbol);
            name.starts_with('$') || args.iter().any(|arg| term(arg, symbols))
        }
        Atom::Eq(left, right) => term(left, symbols) || term(right, symbols),
    })
}

fn cnf_raw_width(af: &AnnotatedFormula<'_>) -> usize {
    let Some(cnf) = af.as_cnf() else {
        return 0;
    };
    let CNFStatement::Logical(formula) = &cnf.formula;
    formula.literals().len()
}

fn collect_symbol_names_af(af: &AnnotatedFormula<'_>, out: &mut HashSet<String>) {
    fn term(t: &FOFTerm<'_>, out: &mut HashSet<String>) {
        match t {
            FOFTerm::Variable(_) | FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
            FOFTerm::Function(name, args) => {
                out.insert(name.as_str().to_string());
                for arg in args {
                    term(arg, out);
                }
            }
            FOFTerm::DefinedFunction(name, args) => {
                out.insert(format!("${}", name.0));
                for arg in args {
                    term(arg, out);
                }
            }
            FOFTerm::SystemFunction(name, args) => {
                out.insert(format!("$${}", name.0));
                for arg in args {
                    term(arg, out);
                }
            }
        }
    }
    fn fof_formula(formula: &FOFFormula<'_>, out: &mut HashSet<String>) {
        match formula {
            FOFFormula::Atomic(atom) => match atom {
                FOFAtomicFormula::Plain(name, args) => {
                    out.insert(name.as_str().to_string());
                    for arg in args {
                        term(arg, out);
                    }
                }
                FOFAtomicFormula::Defined(name, args) => {
                    out.insert(format!("${}", name.0));
                    for arg in args {
                        term(arg, out);
                    }
                }
                FOFAtomicFormula::System(name, args) => {
                    out.insert(format!("$${}", name.0));
                    for arg in args {
                        term(arg, out);
                    }
                }
                FOFAtomicFormula::True | FOFAtomicFormula::False => {}
            },
            FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => fof_formula(inner, out),
            FOFFormula::Quantified { formula, .. } => fof_formula(formula, out),
            FOFFormula::Binary { left, right, .. } => {
                fof_formula(left, out);
                fof_formula(right, out);
            }
            FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
                term(left, out);
                term(right, out);
            }
        }
    }
    fn cnf_formula(formula: &CNFFormula<'_>, out: &mut HashSet<String>) {
        match formula {
            CNFFormula::Disjunction(literals) => {
                for literal in literals {
                    match literal {
                        CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => match atom {
                            CNFAtomicFormula::Plain(name, args) => {
                                out.insert(name.as_str().to_string());
                                for arg in args {
                                    term(arg, out);
                                }
                            }
                            CNFAtomicFormula::Defined(name, args) => {
                                out.insert(format!("${}", name.0));
                                for arg in args {
                                    term(arg, out);
                                }
                            }
                            CNFAtomicFormula::System(name, args) => {
                                out.insert(format!("$${}", name.0));
                                for arg in args {
                                    term(arg, out);
                                }
                            }
                            CNFAtomicFormula::True | CNFAtomicFormula::False => {}
                        },
                        CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                            term(left, out);
                            term(right, out);
                        }
                    }
                }
            }
            CNFFormula::Parens(inner) => cnf_formula(inner, out),
        }
    }
    match af {
        AnnotatedFormula::FOF(f) => match &f.formula {
            FOFStatement::Logical(formula) => fof_formula(formula, out),
            FOFStatement::Sequent(lhs, rhs) => {
                for formula in lhs {
                    fof_formula(formula, out);
                }
                for formula in rhs {
                    fof_formula(formula, out);
                }
            }
        },
        AnnotatedFormula::CNF(f) => {
            let CNFStatement::Logical(formula) = &f.formula;
            cnf_formula(formula, out);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Definition shape helpers
// ---------------------------------------------------------------------------

fn strip_forall_fof<'a, 'b>(formula: &'b FOFFormula<'a>) -> &'b FOFFormula<'a> {
    match formula {
        FOFFormula::Parens(inner) => strip_forall_fof(inner),
        FOFFormula::Quantified {
            quantifier: Quantifier::Forall,
            formula,
            ..
        } => strip_forall_fof(formula),
        _ => formula,
    }
}

fn fof_predicate_head_arity(formula: &FOFFormula<'_>, declared: &str) -> Option<usize> {
    match formula {
        FOFFormula::Parens(inner) => fof_predicate_head_arity(inner, declared),
        FOFFormula::Atomic(FOFAtomicFormula::Plain(name, args)) if name.as_str() == declared => {
            Some(args.len())
        }
        _ => None,
    }
}

fn fof_equality_head_arity(term: &FOFTerm<'_>, declared: &str) -> Option<usize> {
    match term {
        FOFTerm::Function(name, args) if name.as_str() == declared => Some(args.len()),
        _ => None,
    }
}

fn symbol_arity_in_af(af: &AnnotatedFormula<'_>, declared: &str) -> Option<usize> {
    fn term(t: &FOFTerm<'_>, declared: &str, out: &mut Option<usize>) {
        match t {
            FOFTerm::Variable(_) | FOFTerm::Number(_) | FOFTerm::DistinctObject(_) => {}
            FOFTerm::Function(name, args) => {
                if name.as_str() == declared {
                    *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                }
                for arg in args {
                    term(arg, declared, out);
                }
            }
            FOFTerm::DefinedFunction(name, args) => {
                if format!("${}", name.0) == declared {
                    *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                }
                for arg in args {
                    term(arg, declared, out);
                }
            }
            FOFTerm::SystemFunction(name, args) => {
                if format!("$${}", name.0) == declared {
                    *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                }
                for arg in args {
                    term(arg, declared, out);
                }
            }
        }
    }
    fn fof_formula(formula: &FOFFormula<'_>, declared: &str, out: &mut Option<usize>) {
        match formula {
            FOFFormula::Atomic(atom) => match atom {
                FOFAtomicFormula::Plain(name, args) => {
                    if name.as_str() == declared {
                        *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                    }
                    for arg in args {
                        term(arg, declared, out);
                    }
                }
                FOFAtomicFormula::Defined(name, args) => {
                    if format!("${}", name.0) == declared {
                        *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                    }
                    for arg in args {
                        term(arg, declared, out);
                    }
                }
                FOFAtomicFormula::System(name, args) => {
                    if format!("$${}", name.0) == declared {
                        *out = Some(out.map_or(args.len(), |old: usize| old.max(args.len())));
                    }
                    for arg in args {
                        term(arg, declared, out);
                    }
                }
                FOFAtomicFormula::True | FOFAtomicFormula::False => {}
            },
            FOFFormula::Negation(inner) | FOFFormula::Parens(inner) => {
                fof_formula(inner, declared, out)
            }
            FOFFormula::Quantified { formula, .. } => fof_formula(formula, declared, out),
            FOFFormula::Binary { left, right, .. } => {
                fof_formula(left, declared, out);
                fof_formula(right, declared, out);
            }
            FOFFormula::Equality(left, right) | FOFFormula::Inequality(left, right) => {
                term(left, declared, out);
                term(right, declared, out);
            }
        }
    }
    fn cnf_formula(formula: &CNFFormula<'_>, declared: &str, out: &mut Option<usize>) {
        match formula {
            CNFFormula::Disjunction(literals) => {
                for literal in literals {
                    match literal {
                        CNFLiteral::Positive(atom) | CNFLiteral::Negative(atom) => match atom {
                            CNFAtomicFormula::Plain(name, args) => {
                                if name.as_str() == declared {
                                    *out = Some(
                                        out.map_or(args.len(), |old: usize| old.max(args.len())),
                                    );
                                }
                                for arg in args {
                                    term(arg, declared, out);
                                }
                            }
                            CNFAtomicFormula::Defined(name, args) => {
                                if format!("${}", name.0) == declared {
                                    *out = Some(
                                        out.map_or(args.len(), |old: usize| old.max(args.len())),
                                    );
                                }
                                for arg in args {
                                    term(arg, declared, out);
                                }
                            }
                            CNFAtomicFormula::System(name, args) => {
                                if format!("$${}", name.0) == declared {
                                    *out = Some(
                                        out.map_or(args.len(), |old: usize| old.max(args.len())),
                                    );
                                }
                                for arg in args {
                                    term(arg, declared, out);
                                }
                            }
                            CNFAtomicFormula::True | CNFAtomicFormula::False => {}
                        },
                        CNFLiteral::Equality(left, right) | CNFLiteral::Inequality(left, right) => {
                            term(left, declared, out);
                            term(right, declared, out);
                        }
                    }
                }
            }
            CNFFormula::Parens(inner) => cnf_formula(inner, declared, out),
        }
    }
    let mut out = None;
    match af {
        AnnotatedFormula::FOF(f) => match &f.formula {
            FOFStatement::Logical(formula) => fof_formula(formula, declared, &mut out),
            FOFStatement::Sequent(lhs, rhs) => {
                for formula in lhs {
                    fof_formula(formula, declared, &mut out);
                }
                for formula in rhs {
                    fof_formula(formula, declared, &mut out);
                }
            }
        },
        AnnotatedFormula::CNF(f) => {
            let CNFStatement::Logical(formula) = &f.formula;
            cnf_formula(formula, declared, &mut out);
        }
        _ => {}
    }
    out
}

fn definition_shape(
    af: &AnnotatedFormula<'_>,
    declared: Option<&str>,
) -> (&'static str, Option<usize>, &'static str) {
    let fallback_arity = || declared.and_then(|name| symbol_arity_in_af(af, name));
    match af {
        AnnotatedFormula::FOF(f) => match &f.formula {
            FOFStatement::Sequent(_, _) => ("fof_sequent", fallback_arity(), "none"),
            FOFStatement::Logical(formula) => {
                let body = strip_forall_fof(formula);
                match body {
                    FOFFormula::Binary {
                        left,
                        connective: BinaryConnective::Iff,
                        right,
                    } => {
                        if let Some(declared) = declared
                            && let Some(arity) = fof_predicate_head_arity(left, declared)
                                .or_else(|| fof_predicate_head_arity(right, declared))
                        {
                            ("fof_iff_pred", Some(arity), "pred")
                        } else {
                            ("fof_iff_other", fallback_arity(), "other")
                        }
                    }
                    FOFFormula::Equality(left, right) => {
                        if let Some(declared) = declared
                            && let Some(arity) = fof_equality_head_arity(left, declared)
                                .or_else(|| fof_equality_head_arity(right, declared))
                        {
                            ("fof_eq_func", Some(arity), "func")
                        } else {
                            ("fof_eq_other", fallback_arity(), "other")
                        }
                    }
                    _ => ("fof_other", fallback_arity(), "other"),
                }
            }
        },
        AnnotatedFormula::CNF(f) => {
            let CNFStatement::Logical(formula) = &f.formula;
            let literals = formula.literals();
            if literals.len() == 1
                && let CNFLiteral::Equality(left, right) = literals[0]
            {
                if let Some(declared) = declared
                    && let Some(arity) = fof_equality_head_arity(left, declared)
                        .or_else(|| fof_equality_head_arity(right, declared))
                {
                    return ("cnf_eq_func", Some(arity), "func");
                }
                return ("cnf_eq_other", fallback_arity(), "other");
            }
            ("cnf_other", fallback_arity(), "other")
        }
        _ => ("other_dialect", fallback_arity(), "none"),
    }
}

#[allow(dead_code)]
const WIRE_TOKEN_CEILING_REFERENCE: u64 = WIRE_TOKEN_CEILING;
