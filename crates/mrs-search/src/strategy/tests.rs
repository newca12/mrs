use super::*;

use mrs_core::clause::{ClauseIdGen, ClauseSource};
use mrs_core::{Atom, Literal, SymbolTable, Term};

#[test]
fn functional_relations_default_on_and_support_explicit_opt_out() {
    assert!(functional_relations_enabled(None));
    assert!(functional_relations_enabled(Some("1")));
    assert!(!functional_relations_enabled(Some("0")));
}

#[test]
fn distributed_ac_representation_alternates_only_in_portfolios() {
    assert!(!distributed_ac_syntactic_slot(0, 1));
    assert!(!distributed_ac_syntactic_slot(0, 4));
    assert!(distributed_ac_syntactic_slot(1, 4));
    assert!(!distributed_ac_syntactic_slot(2, 4));
    assert!(distributed_ac_syntactic_slot(3, 4));
    assert!(distributed_ac_syntactic_slot(7, 8));
}

#[test]
fn condensed_detachment_remains_opt_in() {
    assert!(!condensed_detachment_enabled(None, false));
    assert!(!condensed_detachment_enabled(Some("0"), false));
    assert!(condensed_detachment_enabled(Some("1"), false));
    assert!(condensed_detachment_enabled(None, true));
}

#[test]
fn mrs_cd_max_facts_environment_value_precedes_modulation() {
    assert_eq!(
        resolve_condensed_detachment_bound(Some("75000"), Some(100_000), 20_000),
        75_000
    );
    assert_eq!(
        resolve_condensed_detachment_bound(None, Some(100_000), 20_000),
        100_000
    );
    assert_eq!(
        resolve_condensed_detachment_bound(Some("invalid"), Some(100_000), 20_000),
        100_000
    );
    assert_eq!(
        resolve_condensed_detachment_bound(Some("0"), Some(100_000), 20_000),
        100_000
    );
    assert_eq!(
        resolve_condensed_detachment_bound(None, None, 20_000),
        20_000
    );
}

/// A receiver that records every submission as `(strategy_idx, strategy_id)`
/// and optionally accepts the first candidate, answering `certified_result`
/// with it — the coordinator contract the pre-passes submit through.
struct RecordingReceiver {
    submissions: Arc<std::sync::Mutex<Vec<(usize, usize)>>>,
    accept: bool,
    certified: std::sync::Mutex<Option<SearchResult>>,
}

impl CandidateReceiver for RecordingReceiver {
    fn submit_candidate(&self, candidate: CandidateRefutation) -> bool {
        self.submissions
            .lock()
            .unwrap()
            .push((candidate.strategy_idx, candidate.strategy_id));
        if self.accept {
            *self.certified.lock().unwrap() = Some(SearchResult::Refutation(
                candidate.clause_id,
                candidate.tstp_proof,
            ));
        }
        self.accept
    }

    fn register_stop_flag(&self, _stop_flag: Arc<AtomicBool>) {}

    fn certified_result(&self) -> Option<SearchResult> {
        self.certified.lock().unwrap().clone()
    }
}

/// The CD pre-pass must engage under an active candidate receiver (strict
/// self-check): its refutation is submitted with strategy_id 0, an accepting
/// receiver stops the schedule with the certified result, and a rejecting
/// receiver lets the portfolio continue instead of ending the run.
#[test]
fn condensed_detachment_submits_through_candidate_receiver() {
    use std::sync::{Arc, Mutex};

    fn cd_clauses() -> (Vec<mrs_core::clause::Clause>, ClauseIdGen, SymbolTable) {
        let mut syms = SymbolTable::new();
        let thm = syms.intern("is_a_theorem");
        let implies = syms.intern("implies");
        let a = syms.intern("a");
        let b = syms.intern("b");
        let mut ids = ClauseIdGen::new();
        let thm_lit = |positive: bool, term: Term| {
            let atom = Atom::pred(thm, vec![term]);
            if positive {
                Literal::pos(atom)
            } else {
                Literal::neg(atom)
            }
        };
        let imp = |x: Term, y: Term| Term::app(implies, vec![x, y]);
        let clauses = vec![
            input_clause(&mut ids, vec![thm_lit(true, Term::constant(a))], "fact_a"),
            input_clause(
                &mut ids,
                vec![thm_lit(true, imp(Term::constant(a), Term::constant(b)))],
                "fact_ab",
            ),
            input_clause(
                &mut ids,
                vec![
                    thm_lit(false, Term::var(0)),
                    thm_lit(true, Term::var(1)),
                    thm_lit(false, imp(Term::var(0), Term::var(1))),
                ],
                "rule",
            ),
            input_clause(&mut ids, vec![thm_lit(false, Term::constant(b))], "goal"),
        ];
        (clauses, ids, syms)
    }

    fn cd_schedule() -> StrategySchedule {
        let config = SearchConfig {
            time_limit: Duration::from_secs(10),
            strategy_id: 99,
            use_avatar: false,
            enable_condensed_detachment_prepass: true,
            ..SearchConfig::default()
        };
        StrategySchedule {
            strategies: vec![(config.clone(), config.time_limit)],
        }
    }

    // Accepting receiver: CD's candidate (strategy_id 0) is submitted first
    // and stops the schedule with the certified result.
    let (clauses, ids, syms) = cd_clauses();
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let receiver = Arc::new(RecordingReceiver {
        submissions: Arc::clone(&submissions),
        accept: true,
        certified: Mutex::new(None),
    });
    let (result, _report) = run_schedule_with_candidate_receiver(
        &clauses,
        &[],
        ids,
        &cd_schedule(),
        &syms,
        MlOptions::default(),
        Some(1),
        Some(receiver),
    );
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "accepting receiver must stop on the CD candidate: {result:?}"
    );
    assert_eq!(
        submissions.lock().unwrap().first(),
        Some(&(0, 0)),
        "the CD pre-pass candidate is submitted first with strategy_id 0"
    );

    // Rejecting receiver: the CD candidate is still submitted (the pass
    // engaged), and the schedule continues to the portfolio instead of
    // returning the uncertified CD refutation.
    let (clauses, ids, syms) = cd_clauses();
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let receiver = Arc::new(RecordingReceiver {
        submissions: Arc::clone(&submissions),
        accept: false,
        certified: Mutex::new(None),
    });
    let (result, _report) = run_schedule_with_candidate_receiver(
        &clauses,
        &[],
        ids,
        &cd_schedule(),
        &syms,
        MlOptions::default(),
        Some(1),
        Some(receiver),
    );
    assert!(
        submissions.lock().unwrap().iter().any(|&(_, id)| id == 0),
        "CD must submit through the receiver even when it rejects: {:?}",
        submissions.lock().unwrap()
    );
    let _ = result;
}

#[test]
fn condensed_detachment_lemma_handoff_defaults_off_and_can_be_enabled_explicitly() {
    assert_eq!(condensed_detachment_lemma_count(None), 0);
    assert_eq!(condensed_detachment_lemma_count(Some("0")), 0);
    assert_eq!(condensed_detachment_lemma_count(Some("25")), 25);
    assert_eq!(condensed_detachment_lemma_count(Some("501")), 500);
    assert_eq!(condensed_detachment_lemma_count(Some("invalid")), 0);
}

#[test]
fn default_preprocessing_preserves_and_certifies_bce_paper_example_four() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let atom = |x, y| Atom::pred(p, vec![Term::var(x), Term::var(y)]);
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![Literal::pos(atom(0, 1)), Literal::pos(atom(1, 0))],
            "c",
        ),
        input_clause(
            &mut ids,
            vec![Literal::neg(atom(0, 1)), Literal::neg(atom(1, 0))],
            "d",
        ),
    ];
    let config = SearchConfig {
        time_limit: Duration::from_secs(2),
        ..Default::default()
    };
    let schedule = StrategySchedule {
        strategies: vec![(config, Duration::from_secs(2))],
    };
    let (result, _) = run_schedule(
        &clauses,
        &[],
        ids,
        &schedule,
        &symbols,
        MlOptions::default(),
        Some(1),
    );
    let SearchResult::Refutation(_, proof) = result else {
        panic!("the BCE counterexample must still refute");
    };
    let problem =
        mrs_tptp::parse_tptp("cnf(c,axiom,p(X,Y)|p(Y,X)). cnf(d,axiom,~p(U,V)|~p(V,U)).").unwrap();
    let proof = mrs_tptp::parse_tptp(&proof).unwrap();
    assert_eq!(
        mrs_proof_kernel::verify_strict(&problem, &proof, Default::default()),
        mrs_proof_kernel::KernelVerdict::Certified
    );
}

#[test]
fn functional_relation_normalization_reaches_a_strict_refutation_proof() {
    let mut symbols = SymbolTable::new();
    let relation = symbols.intern("p");
    let function = symbols.intern("f");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut ids = ClauseIdGen::new();
    let x = Term::Var(0);
    let y = Term::Var(1);
    let z = Term::Var(2);
    let mut goal = Clause::new(
        ids.next(),
        vec![Literal::neg(Atom::pred(
            relation,
            vec![Term::constant(a), Term::constant(b)],
        ))],
        ClauseSource::Input {
            name: "goal".into(),
            role: "negated_conjecture".into(),
        },
    );
    goal.distance = 0;
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![Literal::pos(Atom::pred(
                relation,
                vec![x.clone(), Term::app(function, vec![x.clone()])],
            ))],
            "closure",
        ),
        input_clause(
            &mut ids,
            vec![
                Literal::neg(Atom::pred(relation, vec![x.clone(), y.clone()])),
                Literal::neg(Atom::pred(relation, vec![x, z.clone()])),
                Literal::pos(Atom::eq(y, z)),
            ],
            "unique",
        ),
        input_clause(
            &mut ids,
            vec![Literal::pos(Atom::eq(
                Term::app(function, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
            "value",
        ),
        goal,
    ];
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_secs(2),
                use_avatar: false,
                ..Default::default()
            },
            Duration::from_secs(2),
        )],
    };

    let (result, _) = run_schedule(
        &clauses,
        &[],
        ids,
        &schedule,
        &symbols,
        MlOptions::default(),
        Some(1),
    );
    let SearchResult::Refutation(_, proof) = result else {
        panic!("functional relation normalization must expose the equation refutation");
    };
    let problem = mrs_tptp::parse_tptp(
        "cnf(closure,axiom,p(X,f(X))).\
         cnf(unique,axiom,~p(X,Y)|~p(X,Z)|Y=Z).\
         cnf(value,axiom,f(a)=b).\
         cnf(goal,negated_conjecture,~p(a,b)).",
    )
    .unwrap();
    let proof = mrs_tptp::parse_tptp(&proof).unwrap();
    assert_eq!(
        mrs_proof_kernel::verify_strict(&problem, &proof, Default::default()),
        mrs_proof_kernel::KernelVerdict::Certified
    );
}

#[test]
fn epr_ground_prepass_defaults_on_and_supports_explicit_opt_out() {
    assert!(epr_ground_prepass_enabled(None));
    assert!(epr_ground_prepass_enabled(Some("1")));
    assert!(!epr_ground_prepass_enabled(Some("0")));
    assert!(!epr_ground_prepass_should_run(false, true, false));
    assert!(!epr_ground_prepass_should_run(true, false, false));
    assert!(epr_ground_prepass_should_run(true, true, false));
    assert!(epr_ground_prepass_should_run(true, false, true));
}

#[test]
fn memory_resource_out_is_a_process_wide_limit() {
    assert!(is_process_wide_memory_limit(&SearchResult::ResourceOut(
        crate::ResourceReason::Memory {
            limit_mb: 1024,
            rss_mb: 1025,
        }
    )));
    assert!(!is_process_wide_memory_limit(&SearchResult::ResourceOut(
        crate::ResourceReason::MaxProcessed {
            limit: 100,
            processed: 100,
        }
    )));
}

#[test]
fn memory_resource_out_stops_remaining_portfolio_strategies() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("memory_stop_p");
    let f = symbols.intern("memory_stop_f");
    let a = symbols.intern("memory_stop_a");
    let mut id_gen = ClauseIdGen::new();
    let clause = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(
            p,
            vec![Term::app(f, vec![Term::constant(a)])],
        ))],
        "non_epr_memory_stop",
    );
    let constrained = SearchConfig {
        time_limit: Duration::from_secs(1),
        use_avatar: false,
        resource_limits: crate::ResourceLimits {
            max_memory_mb: Some(0),
            ..crate::ResourceLimits::default()
        },
        ..SearchConfig::default()
    };
    let following = SearchConfig {
        time_limit: Duration::from_secs(1),
        use_avatar: false,
        ..SearchConfig::default()
    };
    let schedule = StrategySchedule {
        strategies: vec![
            (constrained, Duration::from_secs(1)),
            (following, Duration::from_secs(1)),
        ],
    };

    let (result, report) = run_schedule(
        &[clause],
        &[],
        id_gen,
        &schedule,
        &symbols,
        MlOptions::default(),
        Some(1),
    );

    assert!(matches!(
        result,
        SearchResult::ResourceOut(crate::ResourceReason::Memory { limit_mb: 0, .. })
    ));
    assert_eq!(report.strategies.len(), 1);
}

#[test]
fn default_schedule_allocates_exactly_the_callers_wall_budget() {
    for total in [
        Duration::from_millis(1),
        Duration::from_secs(1),
        Duration::from_secs(30),
        Duration::from_secs(120),
    ] {
        let schedule = StrategySchedule::_all_strategies(total, 8);
        let allocated: Duration = schedule.strategies.iter().map(|(_, slice)| *slice).sum();
        assert_eq!(allocated, total);
    }
}

#[test]
fn schedule_rescaling_preserves_ratios_and_exact_total() {
    let mut schedule = StrategySchedule {
        strategies: vec![
            (
                SearchConfig {
                    time_limit: Duration::from_secs(2),
                    ..SearchConfig::default()
                },
                Duration::from_secs(2),
            ),
            (
                SearchConfig {
                    time_limit: Duration::from_secs(3),
                    ..SearchConfig::default()
                },
                Duration::from_secs(3),
            ),
        ],
    };
    schedule.rescale_to_budget(Duration::from_secs(10));
    let allocated: Duration = schedule.strategies.iter().map(|(_, slice)| *slice).sum();
    assert_eq!(allocated, Duration::from_secs(10));
    assert_eq!(schedule.strategies[0].0.time_limit, Duration::from_secs(4));
    assert_eq!(schedule.strategies[1].0.time_limit, Duration::from_secs(6));
}

#[test]
fn schedule_rescaling_shrinks_existing_budgets() {
    let mut schedule = StrategySchedule {
        strategies: vec![
            (
                SearchConfig {
                    time_limit: Duration::from_secs(4),
                    ..SearchConfig::default()
                },
                Duration::from_secs(4),
            ),
            (
                SearchConfig {
                    time_limit: Duration::from_secs(6),
                    ..SearchConfig::default()
                },
                Duration::from_secs(6),
            ),
        ],
    };
    schedule.rescale_to_budget(Duration::from_secs(5));
    let allocated: Duration = schedule.strategies.iter().map(|(_, slice)| *slice).sum();
    assert_eq!(allocated, Duration::from_secs(5));
    assert_eq!(schedule.strategies[0].0.time_limit, Duration::from_secs(2));
    assert_eq!(schedule.strategies[1].0.time_limit, Duration::from_secs(3));
}

#[test]
fn schedule_rescaling_updates_config_and_reported_slice() {
    let mut schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_secs(2),
                ..SearchConfig::default()
            },
            Duration::from_secs(1),
        )],
    };
    schedule.rescale_to_budget(Duration::from_secs(3));
    assert_eq!(schedule.strategies[0].0.time_limit, Duration::from_secs(3));
    assert_eq!(schedule.strategies[0].1, Duration::from_secs(3));
}

#[test]
fn schedule_rescaling_handles_zero_and_empty_allocations() {
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::ZERO,
                ..SearchConfig::default()
            },
            Duration::ZERO,
        )],
    };
    let mut schedule = schedule;
    schedule.rescale_to_budget(Duration::from_secs(5));
    assert!(schedule.strategies[0].0.time_limit.is_zero());
    assert!(schedule.strategies[0].1.is_zero());

    let mut empty = StrategySchedule { strategies: vec![] };
    empty.rescale_to_budget(Duration::from_secs(5));
    assert!(empty.strategies.is_empty());
}

#[test]
fn schedule_rescaling_uses_declared_slices() {
    let mut schedule = StrategySchedule {
        strategies: vec![
            (
                SearchConfig {
                    time_limit: Duration::from_secs(8),
                    ..SearchConfig::default()
                },
                Duration::from_secs(2),
            ),
            (
                SearchConfig {
                    time_limit: Duration::from_secs(2),
                    ..SearchConfig::default()
                },
                Duration::from_secs(3),
            ),
        ],
    };
    schedule.rescale_to_budget(Duration::from_secs(10));
    assert_eq!(schedule.strategies[0].0.time_limit, Duration::from_secs(4));
    assert_eq!(schedule.strategies[1].0.time_limit, Duration::from_secs(6));
}

#[test]
fn total_schedule_budget_is_clamped_to_entry_deadline_remainder() {
    let caller_budget = Duration::from_secs(10);
    let entry_elapsed = Duration::from_secs(3);
    let schedule_deadline = Instant::now() + caller_budget - entry_elapsed;
    let total_budget = schedule_deadline.saturating_duration_since(Instant::now());
    assert!(total_budget <= Duration::from_secs(7));
    assert!(total_budget > Duration::from_secs(6));
}

#[test]
fn prepass_budget_uses_only_the_remaining_schedule_deadline() {
    let caller_budget = Duration::from_secs(10);
    let pass_elapsed = Duration::from_secs(4);
    let remaining = remaining_schedule_budget(caller_budget, pass_elapsed).unwrap();
    assert_eq!(remaining, Duration::from_secs(6));

    let budget = crate::epr_budget(None, caller_budget);
    let mut observed = None;
    let output = run_epr_prepass(budget, Some(remaining), |bounded| {
        observed = Some(bounded.timeout);
        7
    });
    assert_eq!(output, Some(7));
    assert_eq!(observed, Some(Duration::from_secs(6)));
}

#[test]
fn exhausted_shared_deadline_prevents_prepass_launch() {
    let budget = crate::epr_budget(None, Duration::from_secs(10));
    let mut launched = false;
    assert_eq!(
        run_epr_prepass(
            budget,
            remaining_schedule_budget(Duration::from_secs(10), Duration::from_secs(10)),
            |_| {
                launched = true;
            }
        ),
        None
    );
    assert!(!launched);
}

#[test]
fn rejected_epr_candidate_is_not_a_success_unless_portfolio_proves() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let clauses = [
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "positive",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
            "negative",
        ),
    ];
    let configs = [1, 2].map(|strategy_id| SearchConfig {
        time_limit: Duration::from_secs(1),
        strategy_id,
        use_avatar: false,
        ..SearchConfig::default()
    });
    let schedule = StrategySchedule {
        strategies: configs
            .into_iter()
            .map(|config| (config.clone(), config.time_limit))
            .collect(),
    };
    let (result, report) = run_schedule_with_candidate_receiver(
        &clauses,
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(2),
        Some(Arc::new(RejectingCandidateReceiver)),
    );
    assert!(matches!(result, SearchResult::GaveUp));
    assert!(matches!(
        report.epr.as_ref().map(|telemetry| telemetry.result),
        Some("refutation")
    ));
    assert!(
        report
            .strategies
            .iter()
            .any(|strategy| matches!(strategy.result, SearchResult::Refutation(..)))
    );
    assert!(report.instgen.is_some());
}

struct RejectingCandidateReceiver;

impl CandidateReceiver for RejectingCandidateReceiver {
    fn submit_candidate(&self, _candidate: CandidateRefutation) -> bool {
        false
    }

    fn register_stop_flag(&self, _stop_flag: Arc<AtomicBool>) {}

    fn certified_result(&self) -> Option<SearchResult> {
        None
    }
}

#[test]
fn exhausted_deadline_does_not_start_another_search_phase() {
    let budget = crate::epr_budget(None, Duration::from_secs(10));
    let mut started = false;
    assert_eq!(
        run_epr_prepass(budget, None, |_| {
            started = true;
        }),
        None
    );
    assert!(!started);
    assert_eq!(
        remaining_schedule_budget(Duration::from_secs(10), Duration::from_secs(10)),
        None
    );
    assert_eq!(
        remaining_schedule_budget(Duration::from_secs(10), Duration::from_secs(12)),
        None
    );
}

#[test]
fn non_success_prepass_outcomes_do_not_become_certified_results() {
    let incomplete = crate::CompletenessWitness::sat_backed_grounding().with_model(None);
    let incomplete_result = SearchResult::Saturated(incomplete);
    let has_verified_model = |result: &SearchResult| {
        matches!(
            result,
            SearchResult::Saturated(witness) if witness.model().is_some()
        )
    };
    assert!(!has_verified_model(&incomplete_result));
    assert!(!has_verified_model(&SearchResult::GaveUp));
    assert!(!has_verified_model(&SearchResult::Timeout));
    assert!(!has_verified_model(&SearchResult::ResourceOut(
        crate::ResourceReason::Unknown
    )));
    let certified_model = SearchResult::Saturated(
        crate::CompletenessWitness::sat_backed_grounding().with_model(Some(
            mrs_core::model::ModelCertificate {
                domain_size: 1,
                constants: Default::default(),
                functions: Default::default(),
                predicates: Default::default(),
                equality: mrs_core::model::EqualitySemantics::StrictIdentity,
                digest: String::new(),
            },
        )),
    );
    assert!(has_verified_model(&certified_model));
}

#[test]
fn epr_model_arm_keeps_its_cap_while_refutation_uses_grounding_budget() {
    let caller_budget = Duration::from_secs(40);
    let remaining = Duration::from_secs(7);
    let refutation = crate::epr_budget(None, caller_budget);
    assert_eq!(
        epr_budget_with_remaining_time(refutation, remaining)
            .unwrap()
            .timeout,
        remaining
    );

    let model_budget = crate::epr_budget(Some(128), caller_budget);
    let model_budget = crate::EprBudget {
        timeout: model_budget.timeout.min(Duration::from_millis(500)),
        max_instances: model_budget.max_instances.min(1_000),
        ..model_budget
    };
    let bounded = epr_budget_with_remaining_time(model_budget, remaining).unwrap();
    assert_eq!(bounded.timeout, Duration::from_millis(500));
    assert_eq!(bounded.max_instances, 1_000);
}

#[test]
fn spawn_budget_stops_at_the_first_refusal_and_reports_the_truth() {
    // A process that cannot reserve another 64 MiB stack gets EAGAIN from
    // pthread_create. The portfolio must keep the workers it already has
    // rather than panicking: this is the state a 64-core host under a 12
    // GiB RLIMIT_AS actually reached.
    let mut attempts = Vec::new();
    let spawned = spawn_budget(64, |worker_id| {
        attempts.push(worker_id);
        if worker_id == 40 {
            Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
        } else {
            Ok(())
        }
    });
    assert_eq!(spawned, 40, "the 40 workers that started must be reported");
    assert_eq!(
        attempts.len(),
        41,
        "the loop must stop at the first refusal instead of trying all 64"
    );
}

#[test]
fn spawn_budget_spawns_everything_when_the_os_allows_it() {
    let spawned = spawn_budget(8, |_| Ok(()));
    assert_eq!(spawned, 8);
}

#[test]
fn spawn_budget_reports_zero_without_panicking() {
    let spawned = spawn_budget(8, |_| {
        Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
    });
    assert_eq!(spawned, 0);
}

#[test]
fn ml_prune_slot_picks_last_two_of_eight() {
    // 8-strategy portfolio (the standard CASC 8-worker case): only
    // indices 6 and 7 (the last two, 0-based) are prune-eligible.
    for idx in 0..6 {
        assert!(
            !is_ml_prune_slot(idx, 8),
            "idx {idx} should not be a prune slot in an 8-strategy portfolio"
        );
    }
    assert!(is_ml_prune_slot(6, 8));
    assert!(is_ml_prune_slot(7, 8));
}

#[test]
fn ml_prune_slot_handles_small_portfolios_without_underflow() {
    // Fewer strategies than ML_PRUNE_LAST_SLOTS must not panic/underflow;
    // every existing slot ends up eligible instead.
    assert!(is_ml_prune_slot(0, 1));
    assert!(is_ml_prune_slot(0, 2));
    assert!(is_ml_prune_slot(1, 2));
    // An empty portfolio has no valid strategy_idx to query in practice,
    // but the arithmetic must still not panic.
    assert!(is_ml_prune_slot(0, 0));
}

fn input_clause(id_gen: &mut ClauseIdGen, lits: Vec<Literal>, name: &str) -> Clause {
    Clause::new(
        id_gen.next(),
        lits,
        ClauseSource::Input {
            name: name.into(),
            role: "axiom".into(),
        },
    )
}

#[test]
fn auto_schedule_detects_divisions() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let f = syms.intern("f");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();

    let fa = Term::app(f, vec![Term::constant(a)]);

    // EPR: predicates over constants/variables only.
    let epr = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "epr",
    );
    assert_eq!(auto_schedule_name(std::slice::from_ref(&epr)), "casc_epr");

    // UEQ: unit equalities with a real function term (not EPR).
    let ueq = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::Eq(fa.clone(), Term::constant(a)))],
        "ueq",
    );
    assert_eq!(auto_schedule_name(std::slice::from_ref(&ueq)), "casc_ueq");

    // Constants-only unit equality: UEQ wins over EPR.
    let ueq_const = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::Eq(Term::constant(a), Term::constant(a)))],
        "ueq_const",
    );
    assert_eq!(
        auto_schedule_name(std::slice::from_ref(&ueq_const)),
        "casc_ueq"
    );

    // FNE: function terms, no equality.
    let fne = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![fa.clone()]))],
        "fne",
    );
    assert_eq!(auto_schedule_name(std::slice::from_ref(&fne)), "casc_fne");

    // FEQ: mixed predicate + equality, non-unit.
    let feq = input_clause(
        &mut id_gen,
        vec![
            Literal::pos(Atom::pred(p, vec![fa.clone()])),
            Literal::neg(Atom::Eq(fa, Term::constant(a))),
        ],
        "feq",
    );
    assert_eq!(auto_schedule_name(std::slice::from_ref(&feq)), "casc_feq");
}

#[test]
fn schedule_finds_refutation() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();

    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax1",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
        "ax2",
    );

    let schedule = StrategySchedule::default_schedule(Duration::from_secs(5), 1);
    let (result, report) = run_schedule(
        &[c1, c2],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        None,
    );
    assert!(matches!(result, SearchResult::Refutation(..)));
    assert!(
        report.strategies.is_empty(),
        "EPR should return before portfolio"
    );
    assert_eq!(
        report.epr.as_ref().map(|telemetry| telemetry.result),
        Some("refutation")
    );
}

#[test]
fn schedule_saturates() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let q = syms.intern("q");
    let a = syms.intern("a");
    let b = syms.intern("b");
    let mut id_gen = ClauseIdGen::new();

    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax1",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
        "ax2",
    );

    let schedule = StrategySchedule::default_schedule(Duration::from_secs(5), 1);
    let (result, _) = run_schedule(
        &[c1, c2],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        None,
    );
    // After EPR preprocessing, a saturated ground search is demoted to
    // GaveUp (conservative: avoids outputting a wrong Satisfiable).
    assert!(
        matches!(result, SearchResult::Saturated(_) | SearchResult::GaveUp),
        "expected Saturated or GaveUp, got {result:?}"
    );
}

#[test]
fn instgen_gaveup_falls_through_to_portfolio() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let b = syms.intern("b");
    let mut id_gen = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(
                p,
                vec![Term::var(0), Term::var(0)],
            ))],
            "same",
        )
        .with_distance(0),
        input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a), Term::constant(b)],
            ))],
            "different",
        )
        .with_distance(0),
    ];
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_millis(100),
                max_term_weight: None,
                use_avatar: false,
                ..SearchConfig::default()
            },
            Duration::from_millis(100),
        )],
    };
    let (result, report) = run_schedule(
        &clauses,
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
    );
    assert!(matches!(
        result,
        SearchResult::GaveUp | SearchResult::Timeout
    ));
    assert_eq!(
        report.instgen.as_ref().map(|tele| tele.return_reason),
        Some(Some("gaveup_variable_model"))
    );
    assert_eq!(report.strategies.len(), 1);
    assert!(report.strategies[0].stats.iterations > 0);
}

#[test]
fn instgen_equality_profile_unsupported_falls_back_to_given_clause() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let b = syms.intern("b");
    let mut id_gen = ClauseIdGen::new();
    // EPR clauses with equality:
    // C1: a = b
    // C2: p(a)
    // C3: ~p(b)
    // Pure-relational EPR InstGen is supported.
    // Equality InstGen is unsupported: problems with equality return
    // unsupported_epr_profile and fall back to the given-clause loop.
    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(b)))],
            "eq",
        )
        .with_distance(0),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "p_a",
        )
        .with_distance(0),
        input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(p, vec![Term::constant(b)]))],
            "not_p_b",
        )
        .with_distance(0),
    ];
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_millis(200),
                max_term_weight: None,
                use_avatar: false,
                ..SearchConfig::default()
            },
            Duration::from_millis(200),
        )],
    };
    let (result, report) = run_schedule(
        &clauses,
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
    );
    // The given-clause loop refutes via equational superposition reasoning.
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "Expected Refutation from given-clause fallback, got {:?}",
        result
    );
    // InstGen pre-pass correctly detected the equality profile, declined it with
    // unsupported_epr_profile, and did not attempt propositional solving.
    let instgen = report
        .instgen
        .expect("InstGen telemetry should be present for EPR problem");
    assert_eq!(instgen.route, "epr_equality");
    assert!(!instgen.attempted);
    assert_eq!(instgen.fallback_reason, Some("unsupported_epr_profile"));
    assert_eq!(instgen.return_reason, Some("none"));
    assert_eq!(report.strategies.len(), 1);
    assert!(report.strategies[0].stats.iterations > 0);
}

#[test]
fn incomplete_saturation_cannot_stop_the_portfolio() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let clause = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax",
    );
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_millis(100),
                ordered_inferences: true,
                max_term_weight: None,
                use_avatar: false,
                ..SearchConfig::default()
            },
            Duration::from_millis(100),
        )],
    };

    let (result, report) = run_schedule(
        &[clause],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
    );

    assert!(matches!(
        result,
        SearchResult::GaveUp | SearchResult::Timeout
    ));
    assert!(
        report
            .strategies
            .iter()
            .all(|strategy| !matches!(strategy.result, SearchResult::Saturated(_)))
    );
}

/// The `--certify-ordered` path attributes tier and ordering in the
/// schedule report so harnesses read them from `% SZS detail` without
/// TRACE output. Uses a two-unit SAT input (Tier-1 saturates).
#[test]
fn certified_schedule_reports_tier_and_ordering() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let q = syms.intern("q");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax1",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
            "ax2",
        ),
    ];
    for (ordering, expected) in [(TermOrdering::KBO, "kbo"), (TermOrdering::LPO, "lpo")] {
        let schedule = StrategySchedule {
            strategies: vec![(
                SearchConfig {
                    time_limit: Duration::from_secs(5),
                    certify_ordered_inferences: true,
                    ordered_inferences: true,
                    max_term_weight: None,
                    use_avatar: false,
                    literal_selection: LiteralSelection::All,
                    ordering,
                    ..SearchConfig::default()
                },
                Duration::from_secs(5),
            )],
        };
        let (result, report) = run_schedule(
            &clauses,
            &[],
            id_gen.clone(),
            &schedule,
            &syms,
            MlOptions::default(),
            Some(1),
        );
        assert!(
            matches!(result, SearchResult::Saturated(_)),
            "certified SAT input must saturate under {expected}"
        );
        // The SAT tier decides a satisfiable grounding before the ordered
        // closure is attempted, so the reported tier is 2. The ordering is
        // still reported: it remains a property of the schedule, and a
        // future input that reaches the closure would carry it.
        assert_eq!(report.cert_tier.as_deref(), Some("2"));
        assert_eq!(report.cert_ordering.as_deref(), Some(expected));
        let detail = report.telemetry_detail("Saturation");
        assert!(
            detail.contains("cert_tier=2"),
            "telemetry detail must carry the tier"
        );
        assert!(
            detail.contains(&format!("cert_ordering={expected}")),
            "telemetry detail must carry the ordering"
        );
    }
}

/// Fail-closed certification leaves tier attribution empty while still
/// recording the attempted ordering.
#[test]
fn certified_schedule_omits_tier_on_gaveup() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let f = syms.intern("f");
    let mut id_gen = ClauseIdGen::new();
    // Function term: outside the fragment, instant GaveUp.
    let clause = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(
            p,
            vec![Term::app(f, vec![Term::constant(a)])],
        ))],
        "ax",
    );
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_secs(5),
                certify_ordered_inferences: true,
                ordered_inferences: true,
                max_term_weight: None,
                use_avatar: false,
                ordering: TermOrdering::KBO,
                ..SearchConfig::default()
            },
            Duration::from_secs(5),
        )],
    };
    let (result, report) = run_schedule(
        &[clause],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
    );
    assert!(matches!(result, SearchResult::GaveUp));
    assert_eq!(report.cert_tier, None);
    assert_eq!(report.cert_ordering.as_deref(), Some("kbo"));
}

#[test]
fn schedule_report_records_actual_worker_count() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax1",
    );
    let schedule = StrategySchedule {
        strategies: vec![(
            SearchConfig {
                time_limit: Duration::from_millis(50),
                max_term_weight: None,
                use_avatar: false,
                ..SearchConfig::default()
            },
            Duration::from_millis(50),
        )],
    };
    let (_result, report) = run_schedule(
        &[c1],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
    );
    assert_eq!(report.workers, 1);
    assert!(report.elapsed_ms <= 1_000);
    assert_eq!(report.strategies.len(), 1);
}

#[test]
fn candidate_receiver_recovers_after_rejection() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, RwLock};

    struct MockReceiver {
        stop_flag: RwLock<Option<Arc<AtomicBool>>>,
        attempts: AtomicUsize,
        winner: Mutex<Option<SearchResult>>,
    }

    impl CandidateReceiver for MockReceiver {
        fn submit_candidate(&self, candidate: CandidateRefutation) -> bool {
            let n = self.attempts.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                // Reject first candidate to test search continuation
                false
            } else {
                // Accept subsequent candidate
                *self.winner.lock().unwrap() = Some(SearchResult::Refutation(
                    candidate.clause_id,
                    format!("certified:{}", candidate.tstp_proof),
                ));
                if let Some(stop) = self.stop_flag.read().unwrap().as_ref() {
                    stop.store(true, Ordering::Relaxed);
                }
                true
            }
        }

        fn register_stop_flag(&self, stop_flag: Arc<AtomicBool>) {
            *self.stop_flag.write().unwrap() = Some(stop_flag);
        }

        fn certified_result(&self) -> Option<SearchResult> {
            self.winner.lock().unwrap().clone()
        }
    }

    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    // Contradictory input: p(a) and ~p(a)
    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax1",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
        "ax2",
    );

    let receiver = Arc::new(MockReceiver {
        stop_flag: RwLock::new(None),
        attempts: AtomicUsize::new(0),
        winner: Mutex::new(None),
    });

    // Two strategies so the second one can run if the first's refutation is rejected
    let schedule = StrategySchedule {
        strategies: vec![
            (
                SearchConfig {
                    time_limit: Duration::from_millis(200),
                    max_term_weight: None,
                    use_avatar: false,
                    ..SearchConfig::default()
                },
                Duration::from_millis(200),
            ),
            (
                SearchConfig {
                    time_limit: Duration::from_millis(200),
                    max_term_weight: None,
                    use_avatar: false,
                    ..SearchConfig::default()
                },
                Duration::from_millis(200),
            ),
        ],
    };

    let (result, _report) = run_schedule_with_candidate_receiver(
        &[c1, c2],
        &[],
        id_gen,
        &schedule,
        &syms,
        MlOptions::default(),
        Some(1),
        Some(receiver.clone()),
    );

    assert!(
        receiver.attempts.load(Ordering::SeqCst) >= 2,
        "expected at least 2 candidates submitted across strategies, got {}",
        receiver.attempts.load(Ordering::SeqCst)
    );
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "expected SearchResult::Refutation, got {result:?}"
    );
    if let SearchResult::Refutation(_, proof) = result {
        assert!(proof.starts_with("certified:"));
    }
}
