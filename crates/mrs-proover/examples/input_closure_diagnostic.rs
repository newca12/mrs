//! Synthetic diagnostics for lazy input selection and citation alignment.
//!
//! This example deliberately uses only public APIs. The strict result, host
//! Wire-v1 request result, and optional formal-shadow result are reported in
//! separate columns: a host request is not a certificate, and a shadow
//! `Unknown` is neither rejection nor certification.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use mrs_proof_kernel::verus::{
    DagRequestInputDiagnostics, InputInclusionTrigger, InputSelectionSkipReason, ShadowVerdict,
    VerusConfig, check_tptp_dag, diagnostic_dag_request_profile_with_input_trace,
};
use mrs_proof_kernel::{KernelVerdict, VerificationLimits};
use mrs_proover::strict::verify_text;
use mrs_tptp::parse_tptp;
use sha2::{Digest, Sha256};

struct Fixture {
    id: &'static str,
    family: &'static str,
    polarity: &'static str,
    problem: &'static str,
    proof: &'static str,
    purpose: &'static str,
}

struct Config {
    output: PathBuf,
    trace_output: Option<PathBuf>,
    formal_bin: Option<PathBuf>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("input_closure_diagnostic: {error}");
        std::process::exit(1);
    }
}

fn parse_args() -> Result<Config, String> {
    let mut output = None;
    let mut trace_output = None;
    let mut formal_bin = None;
    let args: Vec<_> = env::args().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        let key = args[index].as_str();
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("missing value for {key}"))?;
        match key {
            "--out" => output = Some(PathBuf::from(value)),
            "--trace-out" => trace_output = Some(PathBuf::from(value)),
            "--formal-bin" => formal_bin = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown argument {key}")),
        }
        index += 2;
    }
    let output = output.unwrap_or_else(|| {
        PathBuf::from("docs/results/input-closure-provenance-20261231/input_closure_diagnostic.tsv")
    });
    Ok(Config {
        output,
        trace_output,
        formal_bin,
    })
}

fn fixtures() -> Vec<Fixture> {
    vec![
        Fixture {
            id: "top_name_positive",
            family: "top_level_name_citation",
            polarity: "positive",
            problem: "cnf(ax,axiom,p(a)). cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(ax,axiom,p(a),file('input',ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[ax,goal])).",
            purpose: "direct name and formula match",
        },
        Fixture {
            id: "top_name_mismatch",
            family: "top_level_name_citation",
            polarity: "negative",
            problem: "cnf(ax,axiom,p(a)). cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(ax,axiom,q(a),file('input',ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[ax,goal])).",
            purpose: "same top-level name does not override formula mismatch",
        },
        Fixture {
            id: "provenance_original_name_positive",
            family: "original_name_provenance_citation",
            polarity: "positive",
            problem: "fof(actual,axiom,p(a),file('included.ax',cited_ax)). \
                     cnf(goal,negated_conjecture,~p(a)).",
            proof: "fof(leaf,axiom,p(a),file('input',cited_ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,goal])).",
            purpose: "fallback from absent top-level name to source annotation name",
        },
        Fixture {
            id: "provenance_shadowed_by_top_name",
            family: "duplicate_name_and_provenance_conflict",
            polarity: "negative",
            problem: "cnf(cited_ax,axiom,q(a)). \
                     fof(actual,axiom,p(a),file('included.ax',cited_ax)). \
                     cnf(goal,negated_conjecture,~p(a)).",
            proof: "fof(leaf,axiom,p(a),file('input',cited_ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,goal])).",
            purpose: "an existing top-level name shadows original-name fallback",
        },
        Fixture {
            id: "anonymous_formula_match",
            family: "anonymous_and_role_alternatives",
            polarity: "positive",
            problem: "fof(actual,axiom,p(a)). cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(leaf,axiom,p(a),file('input',unknown)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,goal])).",
            purpose: "unknown name binds only by compatible role and formula equivalence",
        },
        Fixture {
            id: "anonymous_formula_mismatch",
            family: "anonymous_and_role_alternatives",
            polarity: "negative",
            problem: "fof(actual,axiom,p(a)). cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(leaf,axiom,q(a),file('input',unknown)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,goal])).",
            purpose: "anonymous provenance does not license a formula mismatch",
        },
        Fixture {
            id: "role_compatible_negated_conjecture",
            family: "anonymous_and_role_alternatives",
            polarity: "positive",
            problem: "cnf(actual,negated_conjecture,p(a)). \
                     cnf(negative,negated_conjecture,~p(a)).",
            proof: "cnf(leaf,axiom,p(a),file('input',actual)). \
                    cnf(negative,negated_conjecture,~p(a),file('input',negative)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,negative])).",
            purpose: "premise-role proof leaf may match problem negated-conjecture role",
        },
        Fixture {
            id: "named_role_incompatible",
            family: "anonymous_and_role_alternatives",
            polarity: "negative",
            problem: "cnf(ax,conjecture,p(a)). \
                     cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(ax,axiom,p(a),file('input',ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[ax,goal])).",
            purpose: "direct name and formula identity do not override role incompatibility",
        },
        Fixture {
            id: "duplicate_name_encodable_match",
            family: "duplicate_name_and_provenance_conflict",
            polarity: "positive",
            problem: "fof(ax,axiom,vtcheck(a,b,c)). \
                     cnf(ax,axiom,p(a)). \
                     cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(leaf,axiom,p(a),file('input',ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[leaf,goal])).",
            purpose: "same-name candidates are existential; one exact match is encodable",
        },
        Fixture {
            id: "duplicate_name_alternative_alignment",
            family: "duplicate_name_and_provenance_conflict",
            polarity: "positive",
            problem: "fof(ax,axiom,(p(a)|~p(a))). \
                     cnf(ax,axiom,(p(a)|~p(a))). \
                     cnf(neg,axiom,~p(a)). cnf(pos,axiom,p(a)).",
            proof: "fof(leaf,axiom,(p(a)|~p(a)),file('input',ax)). \
                    cnf(neg,axiom,~p(a),file('input',neg)). \
                    cnf(pos,axiom,p(a),file('input',pos)). \
                    cnf(step,plain,~p(a),inference(resolution,[status(thm)],[leaf,neg])). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,pos])).",
            purpose: "strict binds the first FOF duplicate; bridge records the encodable CNF alternative",
        },
        Fixture {
            id: "uncited_cnf_vs_fof",
            family: "uncited_cnf_vs_fof_premise",
            polarity: "contrast",
            problem: "cnf(used,axiom,p(a)). \
                     cnf(unused_cnf,axiom,unused(a)). \
                     fof(unused_fof,axiom,(other(a)&third(a))). \
                     cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(used,axiom,p(a),file('input',used)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[used,goal])).",
            purpose: "models unconditional CNF trigger versus uncited non-AC FOF skip",
        },
        Fixture {
            id: "cited_fof_two_clauses",
            family: "cited_fof_multiple_clauses",
            polarity: "positive",
            problem: "fof(src,axiom,(p(a)&q(a))). \
                     cnf(neg,negated_conjecture,(~p(a)|~q(a))).",
            proof: "fof(src,axiom,(p(a)&q(a)),file('input',src)). \
                    cnf(neg,negated_conjecture,(~p(a)|~q(a)),file('input',neg)). \
                    fof(nn,plain,(p(a)&q(a)),inference(fof_nnf_transformation,[status(thm)],[src])). \
                    fof(sk,plain,(p(a)&q(a)),inference(skolemisation,[status(esa)],[nn])). \
                    cnf(cp,plain,p(a),inference(cnf_transformation,[status(thm)],[sk])). \
                    cnf(cq,plain,q(a),inference(cnf_transformation,[status(thm)],[sk])). \
                    cnf(rp,plain,~q(a),inference(resolution,[status(thm)],[cp,neg])). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[cq,rp])).",
            purpose: "one cited FOF premise yields two clause inputs and sibling transforms",
        },
        Fixture {
            id: "cited_fof_arity_filtered",
            family: "skipped_unencodable_or_over_arity_premise",
            polarity: "positive_strict_bridge_blocked",
            problem: "fof(ax,axiom,vtcheck(a,b,c)). \
                     cnf(goal,negated_conjecture,~vtcheck(a,b,c)).",
            proof: "fof(ax,axiom,vtcheck(a,b,c),file('input',ax)). \
                    cnf(goal,negated_conjecture,~vtcheck(a,b,c),file('input',goal)). \
                    fof(nn,plain,vtcheck(a,b,c),inference(fof_nnf_transformation,[status(thm)],[ax])). \
                    fof(sk,plain,vtcheck(a,b,c),inference(skolemisation,[status(esa)],[nn])). \
                    cnf(cp,plain,vtcheck(a,b,c),inference(cnf_transformation,[status(thm)],[sk])). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[cp,goal])).",
            purpose: "strict supports arity three; Wire-v1 premise clauses are filtered",
        },
        Fixture {
            id: "uncited_fof_ac_selected_by_superposition_prefilter",
            family: "uncited_fof_background_ac_heuristic",
            polarity: "positive",
            problem: "fof(plus_commutative,axiom,![X,Y]:plus(X,Y)=plus(Y,X)). \
                     fof(one,axiom,plus(int_one,K)=K). \
                     fof(target,axiom,p(plus(K,int_one))|q). \
                     fof(np,axiom,~p(K)). fof(nq,axiom,~q).",
            proof: "fof(one,axiom,plus(int_one,K)=K,file('input',one)). \
                    fof(target,axiom,p(plus(K,int_one))|q,file('input',target)). \
                    fof(np,axiom,~p(K),file('input',np)). \
                    fof(nq,axiom,~q,file('input',nq)). \
                    cnf(sp,plain,p(K)|q,inference(superposition,[status(thm)],[one,target])). \
                    cnf(r1,plain,q,inference(resolution,[status(thm)],[sp,np])). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,nq])).",
            purpose: "uncited commutativity is a candidate only with a superposition-like rule",
        },
        Fixture {
            id: "uncited_fof_ac_without_prefilter_rule",
            family: "uncited_fof_background_ac_heuristic",
            polarity: "control_not_selected",
            problem: "fof(plus_commutative,axiom,![X,Y]:plus(X,Y)=plus(Y,X)). \
                     cnf(ax,axiom,p(a)). cnf(goal,negated_conjecture,~p(a)).",
            proof: "cnf(ax,axiom,p(a),file('input',ax)). \
                    cnf(goal,negated_conjecture,~p(a),file('input',goal)). \
                    cnf(bot,plain,$false,inference(resolution,[status(thm)],[ax,goal])).",
            purpose: "uncited AC remains omitted without a superposition-like proof-rule trigger",
        },
    ]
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

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn strict_label(verdict: &KernelVerdict) -> (&'static str, String) {
    match verdict {
        KernelVerdict::Certified => ("certified", String::new()),
        KernelVerdict::Rejected(reason) => ("rejected", reason.clone()),
        KernelVerdict::Inconclusive(reason) => ("unknown", reason.clone()),
    }
}

fn shadow_label(verdict: &ShadowVerdict) -> (&'static str, String) {
    match verdict {
        ShadowVerdict::AcceptedStepIr => ("accepted_step_ir", String::new()),
        ShadowVerdict::CertifiedDagIr => ("certified_dag_ir", String::new()),
        ShadowVerdict::RejectedIr => ("rejected_ir", String::new()),
        ShadowVerdict::Unknown(reason) => ("unknown", reason.clone()),
    }
}

fn trigger_names(triggers: &[InputInclusionTrigger]) -> String {
    let names = triggers
        .iter()
        .map(|trigger| match trigger {
            InputInclusionTrigger::UnconditionalCnf => "unconditional_cnf",
            InputInclusionTrigger::GoalRole => "goal_role",
            InputInclusionTrigger::AnonymousRoleCitation => "anonymous_role_citation",
            InputInclusionTrigger::DirectNameCitation => "direct_name_citation",
            InputInclusionTrigger::OriginalNameProvenanceCitation => {
                "original_name_provenance_citation"
            }
            InputInclusionTrigger::UncitedBackgroundAcRuleAndShape => {
                "uncited_background_ac_rule_and_shape"
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    if names.is_empty() {
        "-".to_owned()
    } else {
        names
    }
}

fn optional_index(index: Option<usize>) -> String {
    index.map_or_else(|| "-".to_owned(), |index| index.to_string())
}

fn positions(indices: &[usize]) -> String {
    let positions = indices
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",");
    if positions.is_empty() {
        "-".to_owned()
    } else {
        positions
    }
}

const INPUT_TRACE_HEADER: &str = "case_id\trecord_type\tproblem_formula_index\tformula_name\trole\tdialect\tsource_path\toriginal_formula_name\tselected_for_lowering\tinclusion_triggers\tclausified_clause_count\twire_supported_clause_count\twire_filtered_clause_count\tprovisional_input_positions\tfinal_input_positions\tskip_reason\tbackground_ac_prefilter_candidate\tbackground_ac_clause_selected\tbackground_ac_input_in_root_ancestry\tproof_node_name\tcited_source_path\tcited_formula_name\tstrict_match_formula_index\tbridge_selected_formula_index\talternative_encodable_match_used\talignment_detail";

fn input_trace_rows(case_id: &str, diagnostics: &DagRequestInputDiagnostics) -> Vec<String> {
    let mut rows = Vec::new();
    for decision in &diagnostics.problem_inputs {
        rows.push(
            [
                case_id.to_owned(),
                "problem_formula".to_owned(),
                decision.problem_formula_index.to_string(),
                decision.formula_name.clone(),
                decision.role.clone(),
                decision.dialect.clone(),
                decision
                    .source_path
                    .clone()
                    .unwrap_or_else(|| "-".to_owned()),
                decision
                    .original_formula_name
                    .clone()
                    .unwrap_or_else(|| "-".to_owned()),
                decision.selected_for_lowering.to_string(),
                trigger_names(&decision.triggers),
                decision
                    .clausified_clause_count
                    .map_or_else(|| "-".to_owned(), |count| count.to_string()),
                decision
                    .wire_supported_clause_count
                    .map_or_else(|| "-".to_owned(), |count| count.to_string()),
                decision
                    .wire_filtered_clause_count
                    .map_or_else(|| "-".to_owned(), |count| count.to_string()),
                positions(&decision.provisional_input_positions),
                positions(&decision.final_input_positions),
                decision
                    .skip_reason
                    .as_ref()
                    .map_or_else(|| "-".to_owned(), |reason| format!("{reason:?}")),
                decision.background_ac_prefilter_candidate.to_string(),
                decision.background_ac_clause_selected.to_string(),
                decision.background_ac_input_in_root_ancestry.to_string(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
            ]
            .iter()
            .map(|value| escape_tsv(value))
            .collect::<Vec<_>>()
            .join("\t"),
        );
    }
    for alignment in &diagnostics.leaf_alignments {
        rows.push(
            [
                case_id.to_owned(),
                "leaf_alignment".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                positions(&alignment.provisional_input_positions),
                positions(&alignment.final_input_positions),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                "-".to_owned(),
                alignment.proof_node_name.clone(),
                alignment.cited_source_path.clone(),
                alignment.cited_formula_name.clone(),
                optional_index(alignment.strict_matched_problem_formula_index),
                optional_index(alignment.bridge_selected_problem_formula_index),
                alignment.alternative_encodable_match_used.to_string(),
                alignment.detail.clone().unwrap_or_else(|| "-".to_owned()),
            ]
            .iter()
            .map(|value| escape_tsv(value))
            .collect::<Vec<_>>()
            .join("\t"),
        );
    }
    rows
}

fn trace_expectation_failures(
    fixture_id: &str,
    diagnostics: &DagRequestInputDiagnostics,
) -> Vec<String> {
    let mut failures = Vec::new();
    let formula = |name: &str| {
        diagnostics
            .problem_inputs
            .iter()
            .find(|decision| decision.formula_name == name)
    };
    match fixture_id {
        "uncited_cnf_vs_fof" => {
            let cnf_ok = formula("unused_cnf").is_some_and(|decision| {
                decision.selected_for_lowering
                    && !decision.provisional_input_positions.is_empty()
                    && decision.final_input_positions.is_empty()
            });
            let fof_skipped = formula("unused_fof").is_some_and(|decision| {
                !decision.selected_for_lowering
                    && decision.skip_reason == Some(InputSelectionSkipReason::NotSelected)
            });
            if !cnf_ok || !fof_skipped {
                failures.push(format!(
                    "{fixture_id}: trace must distinguish selected/pruned CNF from unselected FOF"
                ));
            }
        }
        "cited_fof_two_clauses" => {
            if !formula("src").is_some_and(|decision| {
                decision.clausified_clause_count == Some(2)
                    && decision.wire_supported_clause_count == Some(2)
                    && decision.final_input_positions.len() == 2
            }) {
                failures.push(format!(
                    "{fixture_id}: trace must retain both FOF clause positions"
                ));
            }
        }
        "cited_fof_arity_filtered" => {
            if !formula("ax").is_some_and(|decision| {
                decision.clausified_clause_count == Some(1)
                    && decision.wire_supported_clause_count == Some(0)
                    && matches!(
                        decision.skip_reason,
                        Some(InputSelectionSkipReason::AllClausesFiltered {
                            max_predicate_arity: 3,
                            ..
                        })
                    )
            }) {
                failures.push(format!(
                    "{fixture_id}: trace must record the arity-filtered clause"
                ));
            }
        }
        "uncited_fof_ac_selected_by_superposition_prefilter" => {
            if !formula("plus_commutative").is_some_and(|decision| {
                decision.background_ac_prefilter_candidate
                    && decision.background_ac_clause_selected
                    && decision.background_ac_input_in_root_ancestry
            }) {
                failures.push(format!(
                    "{fixture_id}: trace must record the used background-AC input"
                ));
            }
        }
        "uncited_fof_ac_without_prefilter_rule" => {
            if !formula("plus_commutative").is_some_and(|decision| {
                !decision.background_ac_prefilter_candidate
                    && !decision.selected_for_lowering
                    && decision.skip_reason == Some(InputSelectionSkipReason::NotSelected)
            }) {
                failures.push(format!(
                    "{fixture_id}: trace must show background AC was not selected"
                ));
            }
        }
        "duplicate_name_alternative_alignment" => {
            if !diagnostics.leaf_alignments.iter().any(|alignment| {
                alignment.proof_node_name == "leaf"
                    && alignment.strict_matched_problem_formula_index == Some(0)
                    && alignment.bridge_selected_problem_formula_index == Some(1)
                    && alignment.alternative_encodable_match_used
            }) {
                failures.push(format!(
                    "{fixture_id}: trace must expose alternative leaf alignment"
                ));
            }
        }
        _ => {}
    }
    failures
}

fn run() -> Result<(), String> {
    let config = parse_args()?;
    let trace_output = config.trace_output.clone().unwrap_or_else(|| {
        config
            .output
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .join("input_closure_trace.tsv")
    });
    let formal_config = config
        .formal_bin
        .as_ref()
        .map(|path| {
            let bytes = fs::read(path).map_err(|error| {
                format!("cannot read formal runtime {}: {error}", path.display())
            })?;
            let digest = Sha256::digest(bytes)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            Ok::<_, String>(VerusConfig::new(
                path.clone(),
                digest,
                Duration::from_secs(60),
            ))
        })
        .transpose()?;

    let fixtures = fixtures();
    let mut lines = vec![
        [
            "case_id",
            "family",
            "polarity",
            "strict_kernel",
            "strict_detail",
            "host_request",
            "host_detail",
            "host_nodes",
            "host_tokens",
            "selected_problem_formula_count",
            "formal_shadow",
            "shadow_detail",
            "problem_sha256",
            "proof_sha256",
            "purpose",
        ]
        .join("\t"),
    ];
    let mut trace_lines = vec![INPUT_TRACE_HEADER.to_owned()];
    let limits = VerificationLimits::default();
    let mut expectation_failures = Vec::new();

    for fixture in fixtures {
        let problem = parse_tptp(fixture.problem)
            .map_err(|error| format!("{} problem parse: {error}", fixture.id))?;
        let proof = parse_tptp(fixture.proof)
            .map_err(|error| format!("{} proof parse: {error}", fixture.id))?;
        let strict = verify_text(fixture.problem, fixture.proof, Some("input"), limits);
        let (strict_state, strict_detail) = strict_label(&strict);
        let diagnostics = diagnostic_dag_request_profile_with_input_trace(
            &problem,
            &proof,
            Some("input"),
            limits,
        );
        expectation_failures.extend(trace_expectation_failures(fixture.id, &diagnostics));
        let (host_state, host_nodes, host_tokens, host_detail) = match &diagnostics.result {
            Ok(profile) => (
                "request_ok".to_owned(),
                profile.node_count.to_string(),
                profile.token_count.to_string(),
                String::new(),
            ),
            Err(error) => (
                "request_error".to_owned(),
                String::new(),
                String::new(),
                error.clone(),
            ),
        };
        let expects_host_success = matches!(
            fixture.polarity,
            "positive" | "contrast" | "control_not_selected"
        );
        let expects_strict_success = fixture.polarity != "negative";
        let strict_is_certified = matches!(strict, KernelVerdict::Certified);
        let host_is_success = host_state == "request_ok";
        if strict_is_certified != expects_strict_success {
            expectation_failures.push(format!(
                "{}: strict expected {}, got {strict_state}",
                fixture.id,
                if expects_strict_success {
                    "certified"
                } else {
                    "rejected"
                }
            ));
        }
        if host_is_success != expects_host_success {
            expectation_failures.push(format!(
                "{}: host request expected {}, got {host_state}: {host_detail}",
                fixture.id,
                if expects_host_success {
                    "success"
                } else {
                    "error"
                }
            ));
        }
        let selected_problem_formula_count = diagnostics
            .problem_inputs
            .iter()
            .filter(|decision| decision.selected_for_lowering)
            .count();
        let (shadow_state, shadow_detail) = match &formal_config {
            Some(formal_config) => {
                let report = check_tptp_dag(&problem, &proof, Some("input"), limits, formal_config);
                let (state, detail) = shadow_label(&report.verdict);
                (state.to_owned(), detail)
            }
            None => (
                "blocked_runtime_not_supplied".to_owned(),
                "formal-shadow not run; supply --formal-bin with a pinned runtime sidecar".into(),
            ),
        };
        if formal_config.is_some() && expects_host_success && shadow_state != "certified_dag_ir" {
            expectation_failures.push(format!(
                "{}: host-positive formal shadow expected certified_dag_ir, got {shadow_state}: {shadow_detail}",
                fixture.id
            ));
        }
        lines.push(
            [
                fixture.id.to_owned(),
                fixture.family.to_owned(),
                fixture.polarity.to_owned(),
                strict_state.to_owned(),
                strict_detail,
                host_state,
                host_detail,
                host_nodes,
                host_tokens,
                selected_problem_formula_count.to_string(),
                shadow_state,
                shadow_detail,
                hash(fixture.problem),
                hash(fixture.proof),
                fixture.purpose.to_owned(),
            ]
            .iter()
            .map(|value| escape_tsv(value))
            .collect::<Vec<_>>()
            .join("\t"),
        );
        trace_lines.extend(input_trace_rows(fixture.id, &diagnostics));
    }

    if let Some(parent) = config.output.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&config.output, format!("{}\n", lines.join("\n")))
        .map_err(|error| format!("cannot write {}: {error}", config.output.display()))?;
    if let Some(parent) = trace_output.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    fs::write(&trace_output, format!("{}\n", trace_lines.join("\n")))
        .map_err(|error| format!("cannot write {}: {error}", trace_output.display()))?;
    eprintln!(
        "input_closure_diagnostic: wrote {} fixture rows to {} and {} trace rows to {}",
        lines.len() - 1,
        config.output.display(),
        trace_lines.len() - 1,
        trace_output.display()
    );
    if !expectation_failures.is_empty() {
        return Err(format!(
            "diagnostic expectation failures: {}",
            expectation_failures.join("; ")
        ));
    }
    Ok(())
}
