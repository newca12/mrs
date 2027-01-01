//! Branch-local strict-verification cost probe.
//!
//! This example is intentionally not dispatched by production verification. It
//! loads one proof/problem pair, then replays the exact public strict kernel on
//! the same immutable parsed job. It is suitable for separating load/parse from
//! kernel replay and for measuring repeated-candidate cost with one process.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use mrs_proof_kernel::{
    KernelVerdict, VerificationLimits, verify_strict_with_source,
    verify_strict_with_telemetry_and_source,
};
use mrs_proover::load::{LoadedJob, load_with_problem};

#[derive(Clone, Copy)]
enum SyntheticKind {
    LinearCopies,
    LargeProblem,
}

struct Config {
    case_id: String,
    proof: Option<PathBuf>,
    problem: Option<PathBuf>,
    problems_root: Option<PathBuf>,
    repeats: usize,
    load_only: bool,
    telemetry: bool,
    synthetic: Option<(SyntheticKind, usize)>,
}

fn usage() -> ! {
    eprintln!(
        "usage: strict_cost_diagnostic --case ID [--proof PATH --problem PATH] \
         [--problems-root PATH] [--repeats N] [--load-only] [--telemetry] \
         [--synthetic-linear-copies N | --synthetic-large-problem N]"
    );
    std::process::exit(2)
}

fn next_value(iter: &mut impl Iterator<Item = String>, option: &str) -> String {
    iter.next().unwrap_or_else(|| {
        eprintln!("missing value for {option}");
        usage()
    })
}

fn parse_positive(value: String, option: &str) -> usize {
    value.parse::<usize>().unwrap_or_else(|_| {
        eprintln!("{option} requires a positive integer, got {value}");
        usage()
    })
}

fn parse_args() -> Config {
    let mut iter = std::env::args().skip(1);
    let mut case_id = None;
    let mut proof = None;
    let mut problem = None;
    let mut problems_root = None;
    let mut repeats = 1usize;
    let mut load_only = false;
    let mut telemetry = false;
    let mut synthetic = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--case" => case_id = Some(next_value(&mut iter, "--case")),
            "--proof" => proof = Some(PathBuf::from(next_value(&mut iter, "--proof"))),
            "--problem" => problem = Some(PathBuf::from(next_value(&mut iter, "--problem"))),
            "--problems-root" => {
                problems_root = Some(PathBuf::from(next_value(&mut iter, "--problems-root")));
            }
            "--repeats" => {
                repeats = parse_positive(next_value(&mut iter, "--repeats"), "--repeats")
            }
            "--load-only" => load_only = true,
            "--telemetry" => telemetry = true,
            "--synthetic-linear-copies" => {
                if synthetic.is_some() {
                    usage();
                }
                synthetic = Some((
                    SyntheticKind::LinearCopies,
                    parse_positive(
                        next_value(&mut iter, "--synthetic-linear-copies"),
                        "--synthetic-linear-copies",
                    ),
                ));
            }
            "--synthetic-large-problem" => {
                if synthetic.is_some() {
                    usage();
                }
                synthetic = Some((
                    SyntheticKind::LargeProblem,
                    parse_positive(
                        next_value(&mut iter, "--synthetic-large-problem"),
                        "--synthetic-large-problem",
                    ),
                ));
            }
            "--help" | "-h" => usage(),
            _ => {
                eprintln!("unknown argument: {arg}");
                usage()
            }
        }
    }
    let case_id = case_id.unwrap_or_else(|| usage());
    if repeats == 0 {
        usage();
    }
    if synthetic.is_none() && (proof.is_none() || problem.is_none()) {
        usage();
    }
    if synthetic.is_some() && (proof.is_some() || problem.is_some()) {
        usage();
    }
    Config {
        case_id,
        proof,
        problem,
        problems_root,
        repeats,
        load_only,
        telemetry,
        synthetic,
    }
}

fn synthetic_linear_problem_and_proof(copies: usize) -> (String, String) {
    let problem = "cnf(ax_p, axiom, p). cnf(ax_n, axiom, ~p).\n".to_owned();
    let mut proof = String::from(
        "% Proof : synthetic-linear.p\n\
         cnf(p0, axiom, p, file('synthetic-linear.p', ax_p)).\n",
    );
    for index in 0..copies {
        proof.push_str(&format!(
            "cnf(p{}, plain, p, inference(copy, [status(thm)], [p{}])).\n",
            index + 1,
            index
        ));
    }
    proof.push_str(&format!(
        "cnf(n, axiom, ~p, file('synthetic-linear.p', ax_n)).\n\
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [p{}, n])).\n",
        copies
    ));
    (problem, proof)
}

fn synthetic_large_problem_and_proof(formulas: usize) -> (String, String) {
    let formulas = formulas.max(2);
    let mut problem = String::from("cnf(ax_p, axiom, p).\n");
    for index in 0..formulas.saturating_sub(2) {
        problem.push_str(&format!("cnf(filler_{index}, axiom, q).\n"));
    }
    problem.push_str("cnf(ax_n, axiom, ~p).\n");
    let proof = "% Proof : synthetic-large-problem.p\n\
         cnf(p, axiom, p, file('synthetic-large-problem.p', ax_p)).\n\
         cnf(n, axiom, ~p, file('synthetic-large-problem.p', ax_n)).\n\
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [p, n])).\n"
        .to_owned();
    (problem, proof)
}

fn tsv_escape(value: impl AsRef<str>) -> String {
    value
        .as_ref()
        .replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn verdict_pair(verdict: &KernelVerdict) -> (&'static str, String) {
    match verdict {
        KernelVerdict::Certified => ("certified", String::new()),
        KernelVerdict::Rejected(reason) => ("rejected", reason.clone()),
        KernelVerdict::Inconclusive(reason) => ("inconclusive", reason.clone()),
    }
}

fn job_summary(job: &LoadedJob) -> (usize, usize, usize, usize) {
    let main_source_bytes = job
        .problem
        .as_ref()
        .map_or(0, |problem| problem.source().len());
    let include_source_bytes = job
        .problem_includes
        .iter()
        .map(|included| included.source().len())
        .sum();
    let problem_formulas = job
        .problem
        .as_ref()
        .map_or(0, |problem| problem.problem().formulas.len());
    let proof_formulas = job.proof.problem().formulas.len();
    (
        main_source_bytes,
        include_source_bytes,
        problem_formulas,
        proof_formulas,
    )
}

fn rule_summary(
    telemetry: &mrs_proof_kernel::VerificationTelemetry,
) -> (usize, usize, usize, String) {
    let mut per_rule: BTreeMap<String, (usize, usize, usize, usize)> = BTreeMap::new();
    let mut total_formula_nodes = 0usize;
    let mut total_clause_literals = 0usize;
    let mut max_formula_nodes = 0usize;
    for step in &telemetry.steps {
        total_formula_nodes = total_formula_nodes.saturating_add(step.formula_nodes);
        total_clause_literals = total_clause_literals.saturating_add(step.clause_literals);
        max_formula_nodes = max_formula_nodes.max(step.formula_nodes);
        let key = step
            .rule
            .clone()
            .unwrap_or_else(|| "leaf_or_bare".to_owned());
        let entry = per_rule.entry(key).or_default();
        entry.0 += 1;
        entry.1 = entry.1.saturating_add(step.formula_nodes);
        entry.2 = entry.2.saturating_add(step.clause_literals);
        entry.3 = entry.3.max(step.formula_nodes);
    }
    let encoded = per_rule
        .into_iter()
        .map(
            |(rule, (count, formula_nodes, clause_literals, max_nodes))| {
                format!("{rule}:{count}:{formula_nodes}:{clause_literals}:{max_nodes}")
            },
        )
        .collect::<Vec<_>>()
        .join(",");
    (
        total_formula_nodes,
        total_clause_literals,
        max_formula_nodes,
        encoded,
    )
}

fn main() {
    let config = parse_args();
    let load_started = Instant::now();
    let job = if let Some((kind, size)) = config.synthetic {
        let (problem, proof) = match kind {
            SyntheticKind::LinearCopies => synthetic_linear_problem_and_proof(size),
            SyntheticKind::LargeProblem => synthetic_large_problem_and_proof(size),
        };
        mrs_proover::load::load_text(problem, proof, &std::env::temp_dir())
            .unwrap_or_else(|error| panic!("synthetic load failed: {error}"))
    } else {
        load_with_problem(
            config.proof.as_deref().expect("proof argument"),
            config.problems_root.as_deref(),
            config.problem.as_deref(),
        )
        .unwrap_or_else(|error| panic!("load failed: {error}"))
    };
    let load_us = load_started.elapsed().as_micros();
    let (main_problem_bytes, include_source_bytes, problem_formulas, proof_formulas) =
        job_summary(&job);
    let proof_source_bytes = job.proof_text.len();

    println!(
        "case_id\tmode\trepetition\tload_us\tverify_us\tproblem_main_source_bytes\tproblem_include_source_bytes\tproof_source_bytes\tproblem_formulas\tproof_formulas\tproof_clause_literals\ttotal_step_formula_nodes\ttotal_step_clause_literals\tmax_step_formula_nodes\trule_summary\tverdict\tdetail"
    );
    if config.load_only {
        println!(
            "{}\tload_only\t0\t{}\t0\t{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\t-\tnot_run\t-",
            tsv_escape(&config.case_id),
            load_us,
            main_problem_bytes,
            include_source_bytes,
            proof_source_bytes,
            problem_formulas,
            proof_formulas,
        );
        return;
    }

    let problem = job.problem.as_ref().expect("diagnostic job has problem");
    for repetition in 0..config.repeats {
        let verify_started = Instant::now();
        let (
            verdict_value,
            detail_value,
            proof_clause_literals,
            total_nodes,
            total_literals,
            max_nodes,
            rules,
        ) = if config.telemetry {
            let telemetry = verify_strict_with_telemetry_and_source(
                problem.problem(),
                job.proof.problem(),
                job.expected_leaf_source(),
                VerificationLimits::default(),
            );
            let (total_nodes, total_literals, max_nodes, rules) = rule_summary(&telemetry);
            let (verdict, detail) = verdict_pair(&telemetry.verdict);
            (
                verdict,
                detail,
                telemetry.proof_clause_literals,
                total_nodes,
                total_literals,
                max_nodes,
                rules,
            )
        } else {
            let verdict = verify_strict_with_source(
                problem.problem(),
                job.proof.problem(),
                job.expected_leaf_source(),
                VerificationLimits::default(),
            );
            let (verdict, detail) = verdict_pair(&verdict);
            (verdict, detail, 0, 0, 0, 0, "-".to_owned())
        };
        let verify_us = verify_started.elapsed().as_micros();
        let mode = if config.telemetry {
            "strict_telemetry"
        } else {
            "strict_replay"
        };
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            tsv_escape(&config.case_id),
            mode,
            repetition + 1,
            load_us,
            verify_us,
            main_problem_bytes,
            include_source_bytes,
            proof_source_bytes,
            problem_formulas,
            proof_formulas,
            proof_clause_literals,
            total_nodes,
            total_literals,
            max_nodes,
            tsv_escape(rules),
            verdict_value,
            tsv_escape(detail_value),
        );
    }
}
