use super::*;
use crate::TermOrdering;
use mrs_calculus::ordering::SymbolConfig;
use mrs_core::clause::{Clause, ClauseIdGen, ClauseSource};
use mrs_core::{Atom, Literal, SymbolTable, Term};
use std::sync::Arc;

#[test]
fn detects_distributed_ac_symbols_without_gating_unary_nesting() {
    let mut symbols = SymbolTable::new();
    let add = symbols.intern("add");
    let mul = symbols.intern("multiply");
    let negate = symbols.intern("negate");
    let mut ids = ClauseIdGen::new();
    let input = |id_gen: &mut ClauseIdGen, lhs: Term, rhs: Term, name: &str| {
        Clause::new(
            id_gen.next(),
            vec![Literal::pos(Atom::Eq(lhs, rhs))],
            ClauseSource::Input {
                name: name.into(),
                role: "axiom".into(),
            },
        )
    };
    let comm = input(
        &mut ids,
        Term::app(add, vec![Term::var(0), Term::var(1)]),
        Term::app(add, vec![Term::var(1), Term::var(0)]),
        "comm",
    );
    let assoc = input(
        &mut ids,
        Term::app(
            add,
            vec![
                Term::app(add, vec![Term::var(0), Term::var(1)]),
                Term::var(2),
            ],
        ),
        Term::app(
            add,
            vec![
                Term::var(0),
                Term::app(add, vec![Term::var(1), Term::var(2)]),
            ],
        ),
        "assoc",
    );
    let distribute = input(
        &mut ids,
        Term::app(
            mul,
            vec![
                Term::app(add, vec![Term::var(0), Term::var(1)]),
                Term::var(2),
            ],
        ),
        Term::app(
            add,
            vec![
                Term::app(mul, vec![Term::var(0), Term::var(2)]),
                Term::app(mul, vec![Term::var(1), Term::var(2)]),
            ],
        ),
        "distribute",
    );
    let state = SearchState::new(
        vec![comm.clone(), assoc.clone(), distribute],
        ids,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols.clone()),
        false,
    );
    let (comm_syms, assoc_syms, _, _) = detect_ac_symbols(&state);
    let ac: HashSet<SymbolId> = comm_syms.intersection(&assoc_syms).copied().collect();
    assert_eq!(
        distributed_ac_symbols(&state, &ac),
        HashSet::from_iter([add])
    );

    let mut ids = ClauseIdGen::new();
    let robbins = input(
        &mut ids,
        Term::app(
            negate,
            vec![Term::app(
                add,
                vec![
                    Term::app(negate, vec![Term::var(0)]),
                    Term::app(negate, vec![Term::var(1)]),
                ],
            )],
        ),
        Term::var(0),
        "robbins",
    );
    let state = SearchState::new(
        vec![comm, assoc, robbins],
        ids,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    let (comm_syms, assoc_syms, _, _) = detect_ac_symbols(&state);
    let ac: HashSet<SymbolId> = comm_syms.intersection(&assoc_syms).copied().collect();
    assert!(distributed_ac_symbols(&state, &ac).is_empty());
}

#[test]
fn commutativity_only_axiom_remains_a_proof_citation() {
    let mut symbols = SymbolTable::new();
    let add = symbols.intern("add");
    let mut ids = ClauseIdGen::new();
    let comm_id = ids.next();
    let comm = Clause::new(
        comm_id,
        vec![Literal::pos(Atom::Eq(
            Term::app(add, vec![Term::var(0), Term::var(1)]),
            Term::app(add, vec![Term::var(1), Term::var(0)]),
        ))],
        ClauseSource::Input {
            name: "comm".into(),
            role: "axiom".into(),
        },
    );
    let mut state = SearchState::new(
        vec![comm],
        ids,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    let config = SearchConfig {
        time_limit: Duration::from_secs(1),
        ..SearchConfig::default()
    };
    search(&mut state, &config);
    assert_eq!(state.comm_symbols, HashSet::from_iter([add]));
    assert!(state.assoc_symbols.is_empty());
    assert_eq!(state.ac_axiom_ids, vec![comm_id]);
}

#[test]
fn imported_witness_substitution_uses_receiver_symbols() {
    let mut publisher = SymbolTable::new();
    let a = publisher.intern("a");
    let mut receiver = SymbolTable::new();
    receiver.intern("different");
    let mapped_a = receiver.intern("a");
    let mut clause = Clause::new(
        ClauseId(7),
        vec![],
        ClauseSource::Inference {
            rule: "equality_resolution",
            parents: vec![ClauseId(3)].into(),
        },
    );
    clause.witness = Some(mrs_core::ProofWitness::EqualityResolution {
        parent: mrs_core::ProofNodeId(3),
        lit_idx: 0,
        unifier: Some(mrs_core::Substitution::singleton(0, Term::constant(a))),
    });
    assert!(remap_shared_clause_symbols(&mut clause, &[mapped_a]));
    let Some(mrs_core::ProofWitness::EqualityResolution {
        unifier: Some(substitution),
        ..
    }) = clause.witness
    else {
        panic!("missing witness")
    };
    assert_eq!(substitution.lookup(0), Some(&Term::constant(mapped_a)));
}

#[test]
fn trajectory_digest_ignores_term_interning_but_detects_selection_changes() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let first = Clause::new(
        ClauseId(17),
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        ClauseSource::Input {
            name: "a".into(),
            role: "axiom".into(),
        },
    );
    let mut left = mrs_core::term_bank::TermBank::new();
    let mut right = mrs_core::term_bank::TermBank::new();
    right.intern_var(100);
    let l = left.clause_from_legacy(&first);
    let r = right.clause_from_legacy(&first);
    let mut one = Sha256::new();
    let mut two = Sha256::new();
    record_trajectory(&mut one, &l, &left, &symbols);
    record_trajectory(&mut two, &r, &right, &symbols);
    assert_eq!(one.clone().finalize(), two.clone().finalize());
    let mut changed = r.clone();
    changed.literals[0].positive = false;
    record_trajectory(&mut one, &l, &left, &symbols);
    record_trajectory(&mut two, &changed, &right, &symbols);
    assert_ne!(one.finalize(), two.finalize());
}

#[test]
fn cancelled_search_does_not_enter_setup_or_claim_initial_contradiction() {
    let input = Clause::new(
        ClauseId(19),
        vec![],
        ClauseSource::Input {
            name: "empty".into(),
            role: "axiom".into(),
        },
    );
    let mut state = SearchState::new(
        vec![input],
        ClauseIdGen::new(),
        Arc::new(SymbolConfig::default()),
        Arc::new(SymbolTable::new()),
        false,
    );
    let mut config = SearchConfig {
        time_limit: Duration::ZERO,
        ..SearchConfig::default()
    };
    assert!(matches!(search(&mut state, &config), SearchResult::Timeout));
    config.time_limit = Duration::from_secs(10);
    state.stop_flag = Some(Arc::new(std::sync::atomic::AtomicBool::new(true)));
    assert!(matches!(search(&mut state, &config), SearchResult::Timeout));
    assert_eq!(state.stats.processed, 0);
}

#[test]
fn avatar_solver_refuses_expired_worker_deadline_even_for_unsat_input() {
    let mut state = SearchState::new(
        vec![],
        ClauseIdGen::new(),
        Arc::new(SymbolConfig::default()),
        Arc::new(SymbolTable::new()),
        true,
    );
    state.avatar.solver.add_clause(&[]);
    state.search_deadline = Some(Instant::now() - Duration::from_secs(1));
    assert_eq!(
        solve_avatar_with_budget(&mut state),
        mrs_cadical::SolveResult::Unknown
    );
}

#[test]
fn fixed_lrs_target_is_independent_of_elapsed_time() {
    assert_eq!(
        lrs_target_size(
            LrsPolicy::FixedIterations { budget: 10_000 },
            2_000,
            Duration::from_millis(1),
            Duration::from_secs(1),
            2_000,
        ),
        Some(8_000)
    );
    assert_eq!(
        lrs_target_size(
            LrsPolicy::FixedIterations { budget: 10_000 },
            2_000,
            Duration::from_secs(20),
            Duration::from_millis(1),
            2_000,
        ),
        Some(8_000)
    );
    assert_eq!(
        lrs_target_size(
            LrsPolicy::FixedIterations { budget: 1_000 },
            2_000,
            Duration::ZERO,
            Duration::ZERO,
            2_000,
        ),
        Some(2_000)
    );
    assert_eq!(
        lrs_target_size(
            LrsPolicy::Disabled,
            2_000,
            Duration::ZERO,
            Duration::ZERO,
            2_000,
        ),
        None
    );
}

#[test]
fn shared_pool_polling_uses_fixed_epochs() {
    assert!(!should_poll_shared_pool(0, 500));
    assert!(!should_poll_shared_pool(499, 500));
    assert!(should_poll_shared_pool(500, 500));
    assert!(!should_poll_shared_pool(501, 500));
    assert!(!should_poll_shared_pool(500, 0));
}

#[test]
fn shared_pool_ready_entries_are_sorted_and_epoch_gated() {
    let chain = |epoch: u64, key: &str| SharedClauseChain {
        epoch,
        key: key.into(),
        symbol_names: Vec::new(),
        chain: Vec::new(),
    };
    let pool = vec![chain(2, "z"), chain(1, "b"), chain(1, "a"), chain(1, "a")];
    let ready = ready_shared_chains(&pool, &HashSet::default(), 1);
    assert_eq!(
        ready
            .iter()
            .map(|entry| entry.key.as_str())
            .collect::<Vec<_>>(),
        vec!["a", "b"]
    );
}

#[test]
fn shared_publication_reports_duplicate_and_full_pool_outcomes() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut id_gen = ClauseIdGen::new();
    let equality = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::Eq(Term::constant(a), Term::constant(b)))],
        "equality",
        "axiom",
    );
    let mut state = SearchState::new(
        vec![equality],
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    let given = state.clause_store.values().next().unwrap().clone();
    let pool = Arc::new(std::sync::RwLock::new(Vec::new()));
    state.shared_pool = Some(Arc::clone(&pool));

    publish_shared_chain_counted(&mut state, &given, 1, 1);
    publish_shared_chain_counted(&mut state, &given, 2, 1);
    assert_eq!(state.stats.shared_published, 1);
    assert_eq!(state.stats.shared_duplicate, 1);

    *pool.write().unwrap() = (0..SHARED_POOL_CAP)
        .map(|index| SharedClauseChain {
            epoch: 0,
            key: format!("pre-filled-{index}"),
            symbol_names: Vec::new(),
            chain: Vec::new(),
        })
        .collect();
    publish_shared_chain_counted(&mut state, &given, 3, 1);
    assert_eq!(state.stats.shared_pool_full, 1);
}

#[test]
#[should_panic(expected = "superposition partner differs between processed index and clause store")]
fn superposition_partner_consistency_check_catches_stale_index_copy() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clause = input_clause(
        &mut ClauseIdGen::new(),
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "p_a",
        "axiom",
    );
    let mut state = SearchState::new(
        vec![clause],
        ClauseIdGen::new(),
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    let mut stale_copy = state
        .clause_store
        .values()
        .next()
        .expect("one input clause")
        .clone();
    stale_copy.literals[0].positive = false;
    state.processed.insert(stale_copy.clone(), &state.term_bank);

    assert_indexed_clause_matches_store(&state, &stale_copy, "test");
}

#[test]
fn search_imports_shared_chain_at_poll_epoch() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut publisher_symbols = symbols.clone();
    let q = publisher_symbols.intern("q");
    let mut id_gen = ClauseIdGen::new();
    let initial = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "initial",
        "axiom",
    );
    let shared = Clause::new(
        id_gen.next(),
        vec![Literal::pos(Atom::pred(q, vec![Term::constant(a)]))],
        ClauseSource::Input {
            name: "shared".into(),
            role: "axiom".into(),
        },
    );
    let mut state = SearchState::new(
        vec![initial],
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    state.shared_pool = Some(Arc::new(std::sync::RwLock::new(vec![SharedClauseChain {
        epoch: 0,
        key: "shared-chain".into(),
        symbol_names: publisher_symbols.iter_names().map(str::to_owned).collect(),
        chain: vec![shared],
    }])));
    let config = SearchConfig {
        time_limit: Duration::from_millis(50),
        max_term_weight: None,
        use_avatar: false,
        shared_pool_poll_interval: 1,
        ..SearchConfig::default()
    };
    let _ = search(&mut state, &config);
    assert_eq!(state.stats.shared_imported, 1);
    assert_eq!(state.stats.shared_enqueued, 1);
    assert_eq!(state.stats.shared_subsumed, 0);
    assert!(state.symbols.resolve_name("q").is_some());
}

#[test]
fn imported_shared_head_subsumed_by_processed_clause_is_counted() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let initial = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "initial",
        "axiom",
    );
    let shared = Clause::new(
        ClauseId(100),
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        ClauseSource::Input {
            name: "shared-copy".into(),
            role: "axiom".into(),
        },
    );
    let mut state = SearchState::new(
        vec![initial],
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols.clone()),
        false,
    );
    state.shared_pool = Some(Arc::new(std::sync::RwLock::new(vec![SharedClauseChain {
        epoch: 0,
        key: "subsumed-shared-head".into(),
        symbol_names: symbols.iter_names().map(str::to_owned).collect(),
        chain: vec![shared],
    }])));
    let config = SearchConfig {
        time_limit: Duration::from_millis(50),
        max_term_weight: None,
        use_avatar: false,
        shared_pool_poll_interval: 1,
        ..SearchConfig::default()
    };

    let _ = search(&mut state, &config);

    assert_eq!(state.stats.shared_imported, 1);
    assert_eq!(state.stats.shared_enqueued, 0);
    assert_eq!(state.stats.shared_subsumed, 1);
}

#[test]
fn shared_import_batch_reuses_introduced_definitions_across_entries() {
    let mut publisher_symbols = SymbolTable::new();
    let definition_symbol = publisher_symbols.intern("shared_definition");
    let left = publisher_symbols.intern("shared_left");
    let right = publisher_symbols.intern("shared_right");
    let symbol_names = publisher_symbols
        .iter_names()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let make_definition = |id| {
        Clause::new(
            ClauseId(id),
            vec![Literal::pos(Atom::Eq(
                Term::constant(left),
                Term::constant(right),
            ))],
            ClauseSource::Introduced {
                symbol: definition_symbol,
                parents: smallvec::SmallVec::new(),
            },
        )
    };

    let mut receiver_symbols = SymbolTable::new();
    let predicate = receiver_symbols.intern("unrelated");
    let constant = receiver_symbols.intern("constant");
    let mut id_gen = ClauseIdGen::new();
    let initial = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(
            predicate,
            vec![Term::constant(constant)],
        ))],
        "initial",
        "axiom",
    );
    let mut state = SearchState::new(
        vec![initial],
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(receiver_symbols),
        false,
    );
    state.shared_pool = Some(Arc::new(std::sync::RwLock::new(vec![
        SharedClauseChain {
            epoch: 0,
            key: "definition-chain-a".into(),
            symbol_names: symbol_names.clone(),
            chain: vec![make_definition(100)],
        },
        SharedClauseChain {
            epoch: 0,
            key: "definition-chain-b".into(),
            symbol_names,
            chain: vec![make_definition(101)],
        },
    ])));

    let config = SearchConfig {
        time_limit: Duration::from_millis(50),
        max_term_weight: None,
        use_avatar: false,
        shared_pool_poll_interval: 1,
        ..SearchConfig::default()
    };
    let _ = search(&mut state, &config);

    assert!(state.stats.shared_imported >= 2);
    assert!(state.shared_pool_seen.contains("definition-chain-a"));
    assert!(state.shared_pool_seen.contains("definition-chain-b"));
    assert_eq!(state.stats.shared_rejected, 0);
    assert_eq!(
        state
            .clause_store
            .values()
            .filter(|clause| matches!(clause.source, ClauseSource::Introduced { .. }))
            .count(),
        1,
        "the second chain should reuse the first imported definition"
    );
}

#[test]
fn shared_chain_symbols_are_remapped_into_receiver_table() {
    let mut publisher_symbols = SymbolTable::new();
    let publisher_goal = publisher_symbols.intern("goal_d0");
    let publisher_base = publisher_symbols.intern("base");
    let mut receiver_symbols = SymbolTable::new();
    let receiver_base = receiver_symbols.intern("base");

    let mut shared = Clause::new(
        ClauseIdGen::new().next(),
        vec![Literal::pos(Atom::Eq(
            Term::constant(publisher_goal),
            Term::constant(publisher_base),
        ))],
        ClauseSource::Introduced {
            symbol: publisher_goal,
            parents: smallvec::SmallVec::new(),
        },
    );
    let symbol_map = publisher_symbols
        .iter_names()
        .map(|name| receiver_symbols.intern(name))
        .collect::<Vec<_>>();

    assert!(remap_shared_clause_symbols(&mut shared, &symbol_map));
    let Atom::Eq(left, right) = &shared.literals[0].atom else {
        panic!("expected an equality");
    };
    let Term::App(left_symbol, _) = left else {
        panic!("expected a function application");
    };
    let Term::App(right_symbol, _) = right else {
        panic!("expected a function application");
    };
    assert_eq!(receiver_symbols.resolve(*left_symbol), "goal_d0");
    assert_eq!(receiver_symbols.resolve(*right_symbol), "base");
    let ClauseSource::Introduced { symbol, .. } = shared.source else {
        panic!("expected an introduced clause");
    };
    assert_eq!(receiver_symbols.resolve(symbol), "goal_d0");
    assert_eq!(receiver_base, *right_symbol);
}

#[test]
fn shared_chain_parent_ids_are_remapped_for_introduced_definitions() {
    let mut symbols = SymbolTable::new();
    let definition_symbol = symbols.intern("d");
    let mut definition = Clause::new_formula_step(
        ClauseId(11),
        Formula::True,
        ClauseSource::Introduced {
            symbol: definition_symbol,
            parents: vec![ClauseId(10)].into(),
        },
    );
    let mut inference = Clause::new(
        ClauseId(12),
        Vec::<mrs_core::Literal>::new(),
        ClauseSource::Inference {
            rule: "resolution",
            parents: vec![ClauseId(11)].into(),
        },
    );
    let mut remap = HashMap::default();
    remap.insert(ClauseId(10), ClauseId(20));
    remap.insert(ClauseId(11), ClauseId(21));
    remap.insert(ClauseId(12), ClauseId(22));

    remap_shared_clause_ids(&mut definition, &remap);
    remap_shared_clause_ids(&mut inference, &remap);

    let ClauseSource::Introduced { parents, .. } = definition.source else {
        panic!("expected introduced source");
    };
    assert_eq!(parents.as_slice(), &[ClauseId(20)]);
    let ClauseSource::Inference { parents, .. } = inference.source else {
        panic!("expected inference source");
    };
    assert_eq!(parents.as_slice(), &[ClauseId(21)]);
}

#[test]
fn compatible_imported_definition_reuses_receiver_symbol() {
    let mut publisher_symbols = SymbolTable::new();
    let publisher_goal = publisher_symbols.intern("goal_d0");
    let publisher_base = publisher_symbols.intern("base");
    let mut receiver_symbols = SymbolTable::new();
    let receiver_goal = receiver_symbols.intern("goal_d0");
    let receiver_base = receiver_symbols.intern("base");

    let introduced = Clause::new(
        ClauseIdGen::new().next(),
        vec![Literal::pos(Atom::Eq(
            Term::constant(publisher_base),
            Term::constant(publisher_goal),
        ))],
        ClauseSource::Introduced {
            symbol: publisher_goal,
            parents: smallvec::SmallVec::new(),
        },
    );
    let mut chain = vec![introduced];
    let symbol_names = publisher_symbols
        .iter_names()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut mapping = symbol_names
        .iter()
        .map(|name| receiver_symbols.intern(name))
        .collect::<Vec<_>>();
    let mut existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
    let existing_definition = Clause::new(
        ClauseIdGen::new().next(),
        vec![Literal::pos(Atom::Eq(
            Term::constant(receiver_base),
            Term::constant(receiver_goal),
        ))],
        ClauseSource::Introduced {
            symbol: receiver_goal,
            parents: smallvec::SmallVec::new(),
        },
    );
    let existing_definitions = vec![(ClauseId(99), receiver_goal, existing_definition)];

    let _ = isolate_shared_introduced_symbols(
        &chain,
        &symbol_names,
        &mut existing_names,
        &existing_definitions,
        &mut receiver_symbols,
        &mut mapping,
    );
    assert_eq!(mapping[publisher_base.index() as usize], receiver_base);
    assert_eq!(mapping[publisher_goal.index() as usize], receiver_goal);

    assert!(
        chain
            .iter_mut()
            .all(|clause| remap_shared_clause_symbols(clause, &mapping))
    );
    let ClauseSource::Introduced { symbol, .. } = chain[0].source else {
        panic!("expected introduced source");
    };
    assert_eq!(symbol, mapping[publisher_goal.index() as usize]);
    assert_eq!(receiver_symbols.resolve(symbol), "goal_d0");
}

#[test]
fn conflicting_imported_definition_gets_isolated_symbol() {
    let mut publisher_symbols = SymbolTable::new();
    let publisher_goal = publisher_symbols.intern("goal_d0");
    let publisher_base = publisher_symbols.intern("publisher_base");
    let mut receiver_symbols = SymbolTable::new();
    let receiver_goal = receiver_symbols.intern("goal_d0");
    let receiver_base = receiver_symbols.intern("receiver_base");

    let introduced = Clause::new(
        ClauseIdGen::new().next(),
        vec![Literal::pos(Atom::Eq(
            Term::constant(publisher_base),
            Term::constant(publisher_goal),
        ))],
        ClauseSource::Introduced {
            symbol: publisher_goal,
            parents: smallvec::SmallVec::new(),
        },
    );
    let mut chain = vec![introduced];
    let symbol_names = publisher_symbols
        .iter_names()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut mapping = symbol_names
        .iter()
        .map(|name| receiver_symbols.intern(name))
        .collect::<Vec<_>>();
    let mut existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
    let existing_definition = Clause::new(
        ClauseIdGen::new().next(),
        vec![Literal::pos(Atom::Eq(
            Term::constant(receiver_base),
            Term::constant(receiver_goal),
        ))],
        ClauseSource::Introduced {
            symbol: receiver_goal,
            parents: smallvec::SmallVec::new(),
        },
    );
    let existing_definitions = vec![(ClauseId(99), receiver_goal, existing_definition)];

    let _ = isolate_shared_introduced_symbols(
        &chain,
        &symbol_names,
        &mut existing_names,
        &existing_definitions,
        &mut receiver_symbols,
        &mut mapping,
    );
    assert_ne!(mapping[publisher_goal.index() as usize], receiver_goal);
    assert_eq!(
        mapping[publisher_base.index() as usize],
        receiver_symbols.resolve_name("publisher_base").unwrap()
    );

    assert!(
        chain
            .iter_mut()
            .all(|clause| remap_shared_clause_symbols(clause, &mapping))
    );
    let ClauseSource::Introduced { symbol, .. } = chain[0].source else {
        panic!("expected introduced source");
    };
    assert_eq!(symbol, mapping[publisher_goal.index() as usize]);
    assert_ne!(receiver_symbols.resolve(symbol), "goal_d0");
}

#[test]
fn conflicting_imported_definition_chain_isolated_transitively() {
    let mut publisher_symbols = SymbolTable::new();
    let goal0 = publisher_symbols.intern("goal_d0");
    let goal1 = publisher_symbols.intern("goal_d1");
    let base = publisher_symbols.intern("base");
    let mut receiver_symbols = SymbolTable::new();
    let receiver_goal0 = receiver_symbols.intern("goal_d0");
    let receiver_goal1 = receiver_symbols.intern("goal_d1");
    let receiver_base = receiver_symbols.intern("other_base");
    let mut ids = ClauseIdGen::new();
    let chain = vec![
        Clause::new(
            ids.next(),
            vec![Literal::pos(Atom::eq(
                Term::constant(base),
                Term::constant(goal0),
            ))],
            ClauseSource::Introduced {
                symbol: goal0,
                parents: smallvec::SmallVec::new(),
            },
        ),
        Clause::new(
            ids.next(),
            vec![Literal::pos(Atom::eq(
                Term::app(goal0, vec![]),
                Term::constant(goal1),
            ))],
            ClauseSource::Introduced {
                symbol: goal1,
                parents: smallvec::SmallVec::new(),
            },
        ),
    ];
    let symbol_names = publisher_symbols
        .iter_names()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let mut mapping = symbol_names
        .iter()
        .map(|name| receiver_symbols.intern(name))
        .collect::<Vec<_>>();
    let mut existing_names = receiver_symbols.iter_names().map(str::to_owned).collect();
    let existing_definitions = vec![(
        ClauseId(99),
        receiver_goal0,
        Clause::new(
            ClauseId(99),
            vec![Literal::pos(Atom::eq(
                Term::constant(receiver_base),
                Term::constant(receiver_goal0),
            ))],
            ClauseSource::Introduced {
                symbol: receiver_goal0,
                parents: smallvec::SmallVec::new(),
            },
        ),
    )];
    let _ = isolate_shared_introduced_symbols(
        &chain,
        &symbol_names,
        &mut existing_names,
        &existing_definitions,
        &mut receiver_symbols,
        &mut mapping,
    );
    assert_ne!(mapping[goal0.index() as usize], receiver_goal0);
    assert_ne!(mapping[goal1.index() as usize], receiver_goal1);
}

fn input_clause(id_gen: &mut ClauseIdGen, lits: Vec<Literal>, name: &str, role: &str) -> Clause {
    Clause::new(
        id_gen.next(),
        lits,
        ClauseSource::Input {
            name: name.into(),
            role: role.into(),
        },
    )
}

#[test]
fn prove_p_and_not_p() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();

    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax1",
        "axiom",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
        "ax2",
        "axiom",
    );

    let mut state = crate::state::SearchState::new(
        vec![c1, c2],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig::default();
    let result = search(&mut state, &config);
    assert!(matches!(result, SearchResult::Refutation(..)));
}

#[test]
fn high_arity_resolution_refutes_and_replays() {
    for arity in [255, 256, 257, 512] {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let f = symbols.intern("f");
        let a = symbols.intern("a");
        let term = Term::app(f, vec![Term::constant(a); arity]);
        let mut ids = ClauseIdGen::new();
        let clauses = vec![
            input_clause(
                &mut ids,
                vec![
                    Literal::pos(Atom::pred(p, vec![Term::var(0)])),
                    Literal::pos(Atom::pred(q, vec![Term::var(0)])),
                ],
                "c",
                "axiom",
            ),
            input_clause(
                &mut ids,
                vec![Literal::neg(Atom::pred(p, vec![term.clone()]))],
                "np",
                "axiom",
            ),
            input_clause(
                &mut ids,
                vec![Literal::neg(Atom::pred(q, vec![term]))],
                "nq",
                "axiom",
            ),
        ];
        let mut state = SearchState::new(
            clauses,
            ids,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );
        let config = SearchConfig {
            time_limit: std::time::Duration::from_secs(2),
            max_term_weight: None,
            use_avatar: false,
            lrs_policy: crate::LrsPolicy::Disabled,
            ..Default::default()
        };
        let SearchResult::Refutation(_, proof) = search(&mut state, &config) else {
            panic!("arity {arity} must refute");
        };
        let term = format!("f({})", vec!["a"; arity].join(","));
        let problem =
            format!("cnf(c,axiom,p(X)|q(X)). cnf(np,axiom,~p({term})). cnf(nq,axiom,~q({term})).");
        let verdict = mrs_proof_kernel::verify_strict(
            &mrs_tptp::parse_tptp(&problem).unwrap(),
            &mrs_tptp::parse_tptp(&proof).unwrap(),
            Default::default(),
        );
        assert_eq!(
            verdict,
            mrs_proof_kernel::KernelVerdict::Certified,
            "arity {arity}"
        );
    }
}

#[test]
fn prove_socrates() {
    let mut syms = SymbolTable::new();
    let human = syms.intern("human");
    let mortal = syms.intern("mortal");
    let socrates = syms.intern("socrates");
    let mut id_gen = ClauseIdGen::new();

    let c1 = input_clause(
        &mut id_gen,
        vec![
            Literal::neg(Atom::pred(human, vec![Term::var(0)])),
            Literal::pos(Atom::pred(mortal, vec![Term::var(0)])),
        ],
        "ax1",
        "axiom",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(
            human,
            vec![Term::constant(socrates)],
        ))],
        "ax2",
        "axiom",
    );
    let c3 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(
            mortal,
            vec![Term::constant(socrates)],
        ))],
        "goal",
        "negated_conjecture",
    );

    let mut state = crate::state::SearchState::new(
        vec![c1, c2, c3],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig::default();
    let result = search(&mut state, &config);
    assert!(matches!(result, SearchResult::Refutation(..)));
}

#[test]
fn saturates_on_satisfiable_ground() {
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
        "axiom",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
        "ax2",
        "axiom",
    );

    let mut state = crate::state::SearchState::new(
        vec![c1, c2],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(mrs_core::SymbolTable::new()),
        true,
    );
    let config = SearchConfig::default();
    let result = search(&mut state, &config);
    assert!(matches!(result, SearchResult::GaveUp));
}

#[test]
fn ordered_saturation_is_demoted_to_gave_up() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();
    let clause = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
        "ax",
        "axiom",
    );

    let mut state = crate::state::SearchState::new(
        vec![clause],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms),
        false,
    );
    let config = SearchConfig {
        ordered_inferences: true,
        ..SearchConfig::default()
    };
    assert!(matches!(search(&mut state, &config), SearchResult::GaveUp));
}

/// A small ground problem whose queues genuinely drain: the search runs to
/// the end of the unprocessed set and leaves it empty.
fn drained_search_state(use_avatar: bool) -> crate::state::SearchState {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let q = syms.intern("q");
    let a = syms.intern("a");
    let b = syms.intern("b");
    let mut id_gen = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![Term::constant(a)]))],
            "ax1",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![Term::constant(b)]))],
            "ax2",
            "axiom",
        ),
    ];
    crate::state::SearchState::new(
        clauses,
        id_gen,
        std::sync::Arc::new(SymbolConfig::default()),
        std::sync::Arc::new(syms),
        use_avatar,
    )
}

/// UI-9: `GoalDirected` must not be able to end the search early, and an
/// end-of-search verdict from the ordinary loop is never a positive one.
///
/// The goal queue holds an entry for every active clause, so
/// `select` returns `None` only when the whole set is empty; this runs the
/// full loop under that selector and checks both halves of that claim —
/// the set really drained, and the run is reported as `GaveUp`, never
/// `Saturated`.
#[test]
fn goal_directed_end_of_search_is_never_a_positive_verdict() {
    for use_avatar in [false, true] {
        for sos_depth in [u32::MAX, 100] {
            let mut state = drained_search_state(use_avatar);
            let config = SearchConfig {
                selection: crate::SelectionStrategy::GoalDirected(10),
                sos_depth,
                ..SearchConfig::default()
            };
            let result = search(&mut state, &config);
            assert!(
                state.stats.processed > 0,
                "the search did not run (use_avatar={use_avatar}, sos_depth={sos_depth})",
            );
            assert!(
                state.unprocessed.is_empty(),
                "GoalDirected left {} clause(s) unprocessed (use_avatar={use_avatar}, \
                     sos_depth={sos_depth})",
                state.unprocessed.active_count(),
            );
            assert!(
                matches!(result, SearchResult::GaveUp),
                "expected GaveUp, got {result:?} (use_avatar={use_avatar}, sos_depth={sos_depth})"
            );
        }
    }
}

/// The same guarantee for every other selector, so a future queue change
/// cannot make some other strategy the one that truncates its own search.
#[test]
fn end_of_search_is_never_a_positive_verdict_for_any_selector() {
    let selectors = [
        crate::SelectionStrategy::Fifo,
        crate::SelectionStrategy::SmallestFirst,
        crate::SelectionStrategy::AgeWeight(5),
        crate::SelectionStrategy::GoalDirected(10),
        crate::SelectionStrategy::GoalDirected(0),
        crate::SelectionStrategy::MlGuided {
            ratio: 5,
            alpha: 0.3,
        },
        crate::SelectionStrategy::MultiQueue(vec![
            (crate::select::QueueType::Goal, 3),
            (crate::select::QueueType::Unit, 1),
            (crate::select::QueueType::Age, 1),
        ]),
    ];
    for selection in selectors {
        let mut state = drained_search_state(false);
        let config = SearchConfig {
            selection: selection.clone(),
            ..SearchConfig::default()
        };
        let result = search(&mut state, &config);
        assert!(
            state.unprocessed.is_empty(),
            "{selection:?} left {} clause(s) unprocessed",
            state.unprocessed.active_count(),
        );
        assert!(
            matches!(result, SearchResult::GaveUp | SearchResult::Timeout),
            "{selection:?} produced a definitive verdict from an incomplete search: {result:?}"
        );
    }
}

#[test]
fn pel27_literal_selection_all() {
    use crate::{LiteralSelection, SelectionStrategy};

    let mut syms = SymbolTable::new();
    let f_sym = syms.intern("f");
    let g_sym = syms.intern("g");
    let h_sym = syms.intern("h");
    let i_sym = syms.intern("i");
    let j_sym = syms.intern("j");
    let sk1 = syms.intern("sk_ax1_0");
    let sk2 = syms.intern("sk_goal_0");
    let mut id_gen = ClauseIdGen::new();

    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(f_sym, vec![Term::constant(sk1)]))],
            "ax1_0",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(g_sym, vec![Term::constant(sk1)]))],
            "ax1_1",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(f_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(h_sym, vec![Term::var(0)])),
            ],
            "ax2",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(j_sym, vec![Term::var(0)])),
                Literal::neg(Atom::pred(i_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(f_sym, vec![Term::var(0)])),
            ],
            "ax3",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(h_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(g_sym, vec![Term::var(0)])),
                Literal::neg(Atom::pred(i_sym, vec![Term::var(1)])),
                Literal::neg(Atom::pred(h_sym, vec![Term::var(1)])),
            ],
            "ax4",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(j_sym, vec![Term::constant(sk2)]))],
            "goal_0",
            "negated_conjecture",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(i_sym, vec![Term::constant(sk2)]))],
            "goal_1",
            "negated_conjecture",
        ),
    ];

    let mut state = crate::state::SearchState::new(
        clauses.clone(),
        id_gen.clone(),
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms.clone()),
        true,
    );
    let config = SearchConfig {
        time_limit: std::time::Duration::from_secs(5),
        selection: SelectionStrategy::AgeWeight(5),
        literal_selection: LiteralSelection::All,
        ordering: TermOrdering::KBO,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "Expected refutation with All selection, got {:?}",
        result
    );
}

/// Soundness regression test: a trivial contradiction produced by forward
/// demodulation under AVATAR assumptions must NOT cause a global Refutation
/// without first consulting the AVATAR SAT solver.
#[test]
fn avatar_forward_demod_no_false_refutation() {
    use crate::{LiteralSelection, SelectionStrategy};

    let mut syms = SymbolTable::new();
    let f_sym = syms.intern("f");
    let a_sym = syms.intern("a");
    let q_sym = syms.intern("q");
    let mut id_gen = ClauseIdGen::new();

    let a = Term::constant(a_sym);
    let fa = Term::app(f_sym, vec![a.clone()]);

    let clause_a = input_clause(
        &mut id_gen,
        vec![
            Literal::pos(Atom::eq(fa.clone(), a.clone())),
            Literal::pos(Atom::pred(q_sym, vec![a.clone()])),
        ],
        "ax1",
        "axiom",
    );

    let clause_b = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::eq(fa.clone(), a.clone()))],
        "ax2",
        "axiom",
    );

    let mut state = crate::state::SearchState::new(
        vec![clause_a, clause_b],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(mrs_core::SymbolTable::new()),
        true,
    );
    let config = SearchConfig {
        time_limit: std::time::Duration::from_secs(5),
        selection: SelectionStrategy::AgeWeight(5),
        literal_selection: LiteralSelection::All,
        ordering: TermOrdering::KBO,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    assert!(
        !matches!(result, SearchResult::Refutation(..)),
        "Soundness bug: got false Refutation for a satisfiable problem (expected Saturated)"
    );
}

#[test]
fn pel27_literal_selection_all_negative() {
    use crate::{LiteralSelection, SelectionStrategy};

    let mut syms = SymbolTable::new();
    let f_sym = syms.intern("f");
    let g_sym = syms.intern("g");
    let h_sym = syms.intern("h");
    let i_sym = syms.intern("i");
    let j_sym = syms.intern("j");
    let sk1 = syms.intern("sk_ax1_0");
    let sk2 = syms.intern("sk_goal_0");
    let mut id_gen = ClauseIdGen::new();

    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(f_sym, vec![Term::constant(sk1)]))],
            "ax1_0",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::neg(Atom::pred(g_sym, vec![Term::constant(sk1)]))],
            "ax1_1",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(f_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(h_sym, vec![Term::var(0)])),
            ],
            "ax2",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(j_sym, vec![Term::var(0)])),
                Literal::neg(Atom::pred(i_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(f_sym, vec![Term::var(0)])),
            ],
            "ax3",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![
                Literal::neg(Atom::pred(h_sym, vec![Term::var(0)])),
                Literal::pos(Atom::pred(g_sym, vec![Term::var(0)])),
                Literal::neg(Atom::pred(i_sym, vec![Term::var(1)])),
                Literal::neg(Atom::pred(h_sym, vec![Term::var(1)])),
            ],
            "ax4",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(j_sym, vec![Term::constant(sk2)]))],
            "goal_0",
            "negated_conjecture",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(i_sym, vec![Term::constant(sk2)]))],
            "goal_1",
            "negated_conjecture",
        ),
    ];

    let mut state = crate::state::SearchState::new(
        clauses,
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig {
        time_limit: std::time::Duration::from_secs(5),
        selection: SelectionStrategy::AgeWeight(5),
        literal_selection: LiteralSelection::AllNegative,
        ordering: TermOrdering::KBO,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    let _ = result;
}

#[test]
fn initial_empty_clause() {
    let mut id_gen = ClauseIdGen::new();
    let c = Clause::new(
        id_gen.next(),
        vec![],
        ClauseSource::Input {
            name: "empty".into(),
            role: "axiom".into(),
        },
    );
    let mut state = crate::state::SearchState::new(
        vec![c],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(mrs_core::SymbolTable::new()),
        true,
    );
    let config = SearchConfig::default();
    let result = search(&mut state, &config);
    assert!(matches!(result, SearchResult::Refutation(..)));
}

/// Regression for the EPR false-`Satisfiable` bug (SYN861/862/866): an
/// unsatisfiable, all-positive-containing EPR clause set must REFUTE (not
/// saturate) under `ordered_inferences = true`, including with the
/// `MaxNegativeOrMaxPositive` selection that exposed the maximal-literal
/// intersection bug. A premature `Saturated` here would mean the prover
/// could emit a false `Satisfiable` on an unsatisfiable problem.
#[test]
fn ordered_inferences_refutes_all_positive_epr_unsat() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let q = syms.intern("q");
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();

    // p(a) | q(a) , ~p(a) , ~q(a)  — unsatisfiable.
    let c1 = input_clause(
        &mut id_gen,
        vec![
            Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
            Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
        ],
        "ax1",
        "axiom",
    );
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(p, vec![Term::constant(a)]))],
        "ax2",
        "axiom",
    );
    let c3 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::pred(q, vec![Term::constant(a)]))],
        "ax3",
        "axiom",
    );

    let mut state = crate::state::SearchState::new(
        vec![c1, c2, c3],
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig {
        literal_selection: crate::LiteralSelection::MaxNegativeOrMaxPositive,
        ordered_inferences: true,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "ordered_inferences must not cause premature saturation on \
             unsatisfiable all-positive EPR clauses (got {result:?})"
    );
}

/// A wide clause must not stall the search inside the new-clause
/// simplification pipeline. Regresses the EPS/HWV042-1 hang, where a
/// 202-literal ground clause made one given-clause iteration take minutes
/// because subsumption resolution rebuilt a modified copy of the target
/// for every literal against every candidate.
#[test]
fn wide_clause_search_terminates_and_does_not_refute() {
    let mut syms = SymbolTable::new();
    let a = syms.intern("a");
    let mut id_gen = ClauseIdGen::new();

    // A wide disjunction of distinct ground atoms: no pair of literals
    // unifies, so this is satisfiable and must never be refuted.
    let wide: Vec<Literal> = (0..60)
        .map(|i| {
            let p = syms.intern(&format!("p{i}"));
            Literal::pos(Atom::pred(p, vec![Term::constant(a)]))
        })
        .collect();
    let clauses = vec![input_clause(&mut id_gen, wide, "wide", "axiom")];

    let mut state = crate::state::SearchState::new(
        clauses,
        id_gen.clone(),
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(syms.clone()),
        false,
    );
    let config = SearchConfig {
        time_limit: Duration::from_secs(5),
        ..SearchConfig::default()
    };
    let started = std::time::Instant::now();
    let result = search(&mut state, &config);
    assert!(
        !matches!(result, SearchResult::Refutation(..)),
        "a satisfiable ground input must not be refuted, got {:?}",
        result
    );
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "search must respect its time limit, took {:?}",
        started.elapsed()
    );
}

/// The subsumption-resolution width bound is config driven, and a wide
/// clause is exempt from the check when the bound is disabled.
#[test]
fn subsumption_resolution_width_bound_is_configurable() {
    assert_eq!(
        SearchConfig::default().max_subsumption_resolution_literals,
        Some(20)
    );

    let sr_width_ok = |width: usize, max: Option<usize>| max.is_none_or(|m| width <= m);
    assert!(sr_width_ok(20, Some(20)));
    assert!(!sr_width_ok(21, Some(20)));
    assert!(sr_width_ok(10_000, None));
}

/// Condensation is quadratic in clause width with a backtracking subsumption
/// test per literal pair, so it is bounded the same way. The bound must be
/// configurable and must not reject narrow clauses.
#[test]
fn condensation_width_bound_is_configurable() {
    assert_eq!(SearchConfig::default().max_condensation_literals, Some(10));

    let condense_allowed = |width: usize, max: Option<usize>| max.is_none_or(|m| width <= m);
    assert!(condense_allowed(10, Some(10)));
    assert!(!condense_allowed(11, Some(10)));
    assert!(condense_allowed(1_000, None));
}

#[test]
fn in_place_backward_demodulation_rewrites_processed_clause() {
    let mut syms = SymbolTable::new();
    let f = syms.intern("f");
    let a = syms.intern("a");
    let b = syms.intern("b");
    let c = syms.intern("c");
    let mut id_gen = ClauseIdGen::new();

    // c1: f(a) != b
    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::eq(
            Term::app(f, vec![Term::constant(a)]),
            Term::constant(b),
        ))],
        "ax1",
        "axiom",
    );
    // c2: a = c
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::eq(Term::constant(a), Term::constant(c)))],
        "ax2",
        "axiom",
    );
    // c3: f(c) = b
    let c3 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::eq(
            Term::app(f, vec![Term::constant(c)]),
            Term::constant(b),
        ))],
        "ax3",
        "axiom",
    );

    let mut ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();
    let max_idx = f.index().max(a.index()).max(b.index()).max(c.index()) as usize;
    ordering_cfg.weights = vec![1; max_idx + 1];
    ordering_cfg.weights[a.index() as usize] = 3;
    ordering_cfg.weights[c.index() as usize] = 1;

    let mut state = crate::state::SearchState::new(
        vec![c1, c2, c3],
        id_gen,
        std::sync::Arc::new(ordering_cfg),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig {
        ordering: TermOrdering::KBO,
        selection: crate::SelectionStrategy::Fifo,
        literal_selection: crate::LiteralSelection::All,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    assert!(
        matches!(result, SearchResult::Refutation(..)),
        "in-place backward demodulation should refute f(a)!=b, a=c, f(c)=b (got {result:?})"
    );
}

#[test]
fn demodulated_given_clause_backward_sr_empty_extracts_complete_proof() {
    let mut syms = SymbolTable::new();
    let f = syms.intern("f");
    let g = syms.intern("g");
    let h = syms.intern("h");
    let a = syms.intern("a");
    let c = syms.intern("c");
    let mut id_gen = ClauseIdGen::new();

    // c1: f(a) != g(a) (processed first, enters processed set)
    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::neg(Atom::eq(
            Term::app(f, vec![Term::constant(a)]),
            Term::app(g, vec![Term::constant(a)]),
        ))],
        "goal",
        "negated_conjecture",
    );
    // c2: h(c) = f(a) (processed second, enters processed set and demod index)
    let c2 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::eq(
            Term::app(h, vec![Term::constant(c)]),
            Term::app(f, vec![Term::constant(a)]),
        ))],
        "rewrite",
        "axiom",
    );
    // c3: h(c) = g(a) (processed third, forward-demodulated by c2 to f(a) = g(a).
    // f(a) = g(a) is KBO-incomparable with equal weights, so backward demodulation
    // cannot orient it, but backward subsumption resolution simplifies c1 to $false).
    let c3 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::eq(
            Term::app(h, vec![Term::constant(c)]),
            Term::app(g, vec![Term::constant(a)]),
        ))],
        "subsumer_raw",
        "axiom",
    );

    let mut ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();
    let max_idx = h
        .index()
        .max(f.index())
        .max(g.index())
        .max(a.index())
        .max(c.index()) as usize;
    ordering_cfg.weights = vec![1; max_idx + 1];
    ordering_cfg.weights[h.index() as usize] = 5;

    let mut state = crate::state::SearchState::new(
        vec![c1, c2, c3],
        id_gen,
        std::sync::Arc::new(ordering_cfg),
        std::sync::Arc::new(syms),
        true,
    );
    let config = SearchConfig {
        ordering: TermOrdering::KBO,
        selection: crate::SelectionStrategy::Fifo,
        literal_selection: crate::LiteralSelection::All,
        ..SearchConfig::default()
    };
    let result = search(&mut state, &config);
    match result {
        SearchResult::Refutation(empty_id, tstp) => {
            assert_ne!(empty_id.0, 0);
            assert!(!tstp.is_empty(), "proof text should not be empty");
            assert!(
                tstp.contains("subsumption_resolution"),
                "proof should cite subsumption_resolution: {tstp}"
            );
            assert!(
                tstp.contains("demodulation"),
                "proof should cite demodulation: {tstp}"
            );
            assert!(
                tstp.contains("$false"),
                "proof should contain empty clause $false: {tstp}"
            );
        }
        other => panic!("expected Refutation, got {other:?}"),
    }
}

#[test]
fn resource_ceiling_triggers_graceful_resource_out() {
    let mut syms = SymbolTable::new();
    let p = syms.intern("p");
    let mut id_gen = ClauseIdGen::new();
    let c1 = input_clause(
        &mut id_gen,
        vec![Literal::pos(Atom::pred(p, vec![]))],
        "ax1",
        "axiom",
    );
    let ordering_cfg = mrs_calculus::ordering::SymbolConfig::default();

    let mut state = crate::state::SearchState::new(
        vec![c1],
        id_gen,
        std::sync::Arc::new(ordering_cfg),
        std::sync::Arc::new(syms),
        false,
    );

    // Ceiling with max_memory_mb: Some(0) triggers immediately
    let mut config = SearchConfig::default();
    config.resource_limits.max_memory_mb = Some(0);
    let result = search(&mut state, &config);
    assert!(
        matches!(result, SearchResult::ResourceOut(_)),
        "watchdog should trigger ResourceOut when memory limit is exceeded (got {result:?})"
    );
}

#[test]
fn processed_limit_is_enforced_between_lrs_prune_epochs() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let mut id_gen = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(p, vec![]))],
            "p",
            "axiom",
        ),
        input_clause(
            &mut id_gen,
            vec![Literal::pos(Atom::pred(q, vec![]))],
            "q",
            "axiom",
        ),
    ];
    let mut state = crate::state::SearchState::new(
        clauses,
        id_gen,
        std::sync::Arc::new(mrs_calculus::ordering::SymbolConfig::default()),
        std::sync::Arc::new(symbols),
        false,
    );
    let mut config = SearchConfig {
        time_limit: Duration::from_secs(5),
        ..SearchConfig::default()
    };
    config.resource_limits.max_processed = Some(1);
    config.lrs_policy = crate::LrsPolicy::FixedIterations { budget: 1_000 };
    let result = search(&mut state, &config);
    assert!(matches!(
        result,
        SearchResult::ResourceOut(crate::ResourceReason::MaxProcessed { processed: 1, .. })
    ));
    assert_eq!(state.stats.processed, 1);
}

/// Builds the three-clause "theoremhood" fragment of TPTP's LCL domain, in
/// the shape `LCL978+1` clausifies to: the axiom schema `a5`, the
/// detachment rule, and a lone negated-conjecture unit. This is the shape on
/// which a set-of-support restriction admits no inference at all.
fn cd_fragment(symbols: &mut SymbolTable, id_gen: &mut ClauseIdGen) -> Vec<Clause> {
    let p = symbols.intern("p");
    let imp = symbols.intern("imp");
    let not = symbols.intern("not");
    let (a, b, c) = (Term::var(0), Term::var(1), Term::var(2));
    let (d, e) = (Term::var(3), Term::var(4));
    let axiom_arg = Term::app(
        imp,
        vec![
            Term::app(
                imp,
                vec![
                    a.clone(),
                    Term::app(
                        imp,
                        vec![
                            Term::app(imp, vec![Term::app(not, vec![a.clone()]), b.clone()]),
                            c.clone(),
                        ],
                    ),
                ],
            ),
            Term::app(
                imp,
                vec![
                    d.clone(),
                    Term::app(
                        imp,
                        vec![
                            Term::app(
                                imp,
                                vec![
                                    Term::app(not, vec![e.clone()]),
                                    Term::app(imp, vec![c.clone(), e.clone()]),
                                ],
                            ),
                            Term::app(imp, vec![a.clone(), d.clone()]),
                        ],
                    ),
                ],
            ),
        ],
    );
    let rule_arg = Term::app(imp, vec![Term::var(0), Term::var(1)]);
    let goal_arg = {
        let (s0, s1, s2) = (
            Term::constant(symbols.intern("sk0")),
            Term::constant(symbols.intern("sk1")),
            Term::constant(symbols.intern("sk2")),
        );
        Term::app(
            imp,
            vec![
                Term::app(imp, vec![s0.clone(), s1.clone()]),
                Term::app(
                    imp,
                    vec![
                        Term::app(imp, vec![s1.clone(), s2.clone()]),
                        Term::app(imp, vec![s0, s2]),
                    ],
                ),
            ],
        )
    };
    vec![
        Clause::new(
            id_gen.next(),
            vec![Literal::pos(Atom::pred(p, vec![axiom_arg]))],
            ClauseSource::Input {
                name: "a5".into(),
                role: "axiom".into(),
            },
        )
        .with_distance(100),
        Clause::new(
            id_gen.next(),
            vec![
                Literal::neg(Atom::pred(p, vec![Term::var(0)])),
                Literal::pos(Atom::pred(p, vec![Term::var(1)])),
                Literal::neg(Atom::pred(p, vec![rule_arg])),
            ],
            ClauseSource::Input {
                name: "condensed_detachment".into(),
                role: "axiom".into(),
            },
        )
        .with_distance(100),
        Clause::new(
            id_gen.next(),
            vec![Literal::neg(Atom::pred(p, vec![goal_arg]))],
            ClauseSource::Input {
                name: "prove_cn_1".into(),
                role: "negated_conjecture".into(),
            },
        )
        .with_distance(0),
    ]
}

/// A set-of-support restriction that blocks every inference the input can
/// make is not focusing the search, it is ending it, and must be released.
///
/// This is the `LCL978+1` shape: with the single-negative literal selection
/// `casc_fne` installs, the detachment rule's only selected literal is
/// `~p(X => Y)`, and the only clause it unifies with is the axiom schema —
/// both at the axiom distance. With the restriction in place the search
/// reports `processed=3 generated=0 GaveUp` in 71 ms.
#[test]
fn sos_that_blocks_all_input_inference_is_released() {
    let mut symbols = SymbolTable::new();
    let mut id_gen = ClauseIdGen::new();
    let clauses = cd_fragment(&mut symbols, &mut id_gen);
    let mut state = SearchState::new(
        clauses,
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    let input_ids: Vec<_> = state.unprocessed.iter().collect();
    assert_eq!(input_ids.len(), 3);
    assert!(
        sos_blocks_every_input_inference(
            &mut state,
            &input_ids,
            100,
            &LiteralSelection::MaxNegative
        ),
        "the LCL fragment admits only axiom-side inferences, so the \
             set-of-support gate blocks all of them"
    );
}

/// The escape hatch must not fire when the support set can still reach an
/// inference, so the restriction keeps doing its job.
#[test]
fn sos_is_kept_when_the_support_set_can_reach_an_inference() {
    let mut symbols = SymbolTable::new();
    let mut id_gen = ClauseIdGen::new();
    let clauses = cd_fragment(&mut symbols, &mut id_gen);
    let mut state = SearchState::new(
        clauses,
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    // Mark the detachment rule goal-connected: the restricted search can now
    // resolve it, so the restriction is doing its job and must stay.
    for clause in state.clause_store.values_mut() {
        if clause.literals.len() == 3 {
            clause.distance = 0;
        }
    }
    let input_ids: Vec<_> = state.unprocessed.iter().collect();
    assert!(!sos_blocks_every_input_inference(
        &mut state,
        &input_ids,
        100,
        &LiteralSelection::MaxNegative
    ));
}

/// A support set that no input clause falls into cannot restrict anything,
/// only block; that is the degenerate case as well.
#[test]
fn sos_with_an_empty_support_set_is_released() {
    let mut symbols = SymbolTable::new();
    let mut id_gen = ClauseIdGen::new();
    let clauses = cd_fragment(&mut symbols, &mut id_gen);
    let mut state = SearchState::new(
        clauses,
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );
    for clause in state.clause_store.values_mut() {
        clause.distance = 100;
    }
    let input_ids: Vec<_> = state.unprocessed.iter().collect();
    assert!(sos_blocks_every_input_inference(
        &mut state,
        &input_ids,
        100,
        &LiteralSelection::MaxNegative
    ));
}

/// A large input must not make the pre-flight quadratic.
///
/// The bug this pins was an all-pairs enumeration of the post-clausification
/// clause set: `SWX070+1` has 148 FOF axioms and 105 772 clauses, which is
/// ~1.1x10^10 pairs, and the pre-flight runs before the given-clause loop so
/// it has no deadline check and prints nothing. The run just stopped emitting
/// lines after `% Problem:` and was killed by the harness.
///
/// Many disjoint predicate symbols make that quadratic blowup visible while
/// keeping the test fast: a pairwise scan would do ~n^2 unify attempts, while
/// the predicate-indexed pass does none, because no two literals share a
/// predicate symbol. The time bound is therefore a regression guard, not the
/// property under test — the verdict is.
#[test]
fn sos_preflight_is_not_quadratic_in_the_clause_count() {
    const CLAUSES: usize = 4_000;

    let mut symbols = SymbolTable::new();
    let mut id_gen = ClauseIdGen::new();
    let mut clauses = Vec::with_capacity(CLAUSES);
    // Each clause gets its own predicate symbol and remains outside the
    // support set. The indexed scan therefore has no candidate pairs; a
    // clause-pair scan would still examine every pair in Pass A and B.
    for i in 0..CLAUSES {
        let p = symbols.intern(&format!("p{i}_{i}"));
        let mut clause = input_clause(
            &mut id_gen,
            vec![
                Literal::pos(Atom::pred(p, vec![])),
                Literal::neg(Atom::pred(p, vec![])),
            ],
            &format!("p{i}"),
            "axiom",
        );
        clause.distance = 100;
        clauses.push(clause);
    }
    let ids: Vec<_> = clauses.iter().map(|c| c.id).collect();
    let mut state = SearchState::new(
        clauses,
        id_gen,
        Arc::new(SymbolConfig::default()),
        Arc::new(symbols),
        false,
    );

    let started = std::time::Instant::now();
    // No two clauses share a predicate, so the input admits no inference
    // and the gate reports that there is nothing for SOS to block.
    assert!(
        !sos_blocks_every_input_inference(&mut state, &ids, 50, &LiteralSelection::All),
        "a set with no complementary literals should admit no inference"
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "pre-flight took {:?} over {CLAUSES} clauses; it is quadratic again",
        started.elapsed()
    );
}

/// The verdict must match the all-pairs definition on inputs where both can
/// be run.
///
/// Candidate generation uses a predicate index. Its result is asserted
/// against a brute-force all-pairs reference so a future optimization
/// cannot quietly change what the gate decides.
#[test]
fn sos_verdict_matches_an_all_pairs_reference() {
    // Exercise the four meaningful cases: support-connected inference,
    // only out-of-support inference, no inference, and a support clause
    // isolated alongside unrelated out-of-support inferences.
    let expected = [false, true, false, true];
    for (case, expected) in expected.into_iter().enumerate() {
        let mut symbols = SymbolTable::new();
        let mut id_gen = ClauseIdGen::new();
        // `p`/`q` and `r`/`s` are complementary pairs; `t` has no
        // complementary partner.
        let p = symbols.intern("p");
        let r = symbols.intern("r");
        let s = symbols.intern("s");
        let t = symbols.intern("t");
        let mut next_name = 0usize;
        let mut clause = |sym_pos: SymbolId, sym_neg: SymbolId, dist: u32, positive_first: bool| {
            let pos = Literal::pos(Atom::pred(sym_pos, vec![]));
            let neg = Literal::neg(Atom::pred(sym_neg, vec![]));
            let lits = if positive_first {
                vec![pos, neg]
            } else {
                vec![neg, pos]
            };
            next_name += 1;
            let name = format!("c{next_name}");
            let mut c = input_clause(&mut id_gen, lits, &name, "axiom");
            c.distance = dist;
            c
        };

        let clauses = match case {
            // A support-set negative p literal resolves with positive p.
            0 => vec![clause(r, p, 0, true), clause(p, s, 100, true)],
            // Inferences exist, but both complementary literals are outside
            // the support set.
            1 => vec![clause(r, p, 100, true), clause(p, s, 100, true)],
            // No complementary selected literals exist.
            2 => vec![clause(p, p, 0, true), clause(r, r, 100, true)],
            // Support clause is isolated while unrelated non-support
            // clauses still resolve with each other.
            _ => vec![
                clause(t, t, 0, true),
                clause(r, p, 100, true),
                clause(p, s, 100, true),
            ],
        };
        let ids: Vec<_> = clauses.iter().map(|c| c.id).collect();

        let mut state = SearchState::new(
            clauses,
            id_gen,
            Arc::new(SymbolConfig::default()),
            Arc::new(symbols),
            false,
        );

        let selection = LiteralSelection::All;
        let got = sos_blocks_every_input_inference(&mut state, &ids, 100, &selection);
        let want = all_pairs_reference(&mut state, &ids, 100, &selection);
        assert_eq!(got, want, "case {case}");
        assert_eq!(got, expected, "unexpected verdict for case {case}");
    }
}

/// The pre-fix definition: every ordered pair, `true` only if some
/// inference-capable pair has both parents outside the support set.
fn all_pairs_reference(
    state: &mut SearchState,
    input_ids: &[mrs_core::clause::ClauseId],
    sos_depth: u32,
    literal_selection: &LiteralSelection,
) -> bool {
    let clauses: Vec<IdClause> = input_ids
        .iter()
        .filter_map(|id| state.clause_store.get(id).cloned())
        .filter(|c| !c.is_empty())
        .collect();
    if clauses.is_empty() {
        return false;
    }
    let selections: Vec<Vec<usize>> = clauses
        .iter()
        .map(|c| selected_literals_id(c, literal_selection, &state.term_bank))
        .collect();
    let mut any_inference_at_all = false;
    for i in 0..clauses.len() {
        for j in (i + 1)..clauses.len() {
            if !pair_can_resolve(
                &clauses[i],
                &selections[i],
                &clauses[j],
                &selections[j],
                state,
            ) {
                continue;
            }
            any_inference_at_all = true;
            if clauses[i].distance < sos_depth || clauses[j].distance < sos_depth {
                return false;
            }
        }
    }
    any_inference_at_all
}
