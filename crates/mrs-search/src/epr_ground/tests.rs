use super::*;
use mrs_core::clause::ClauseSource;
use mrs_core::symbol::SymbolTable;

fn input(id: ClauseId, lits: Vec<Literal>) -> Clause {
    Clause::new(
        id,
        lits,
        ClauseSource::Input {
            name: format!("c{id:?}"),
            role: "axiom".into(),
        },
    )
}

fn goal(id: ClauseId, lits: Vec<Literal>) -> Clause {
    Clause::new(
        id,
        lits,
        ClauseSource::Input {
            name: format!("g{id:?}"),
            role: "negated_conjecture".into(),
        },
    )
}

fn pred(positive: bool, sym: SymbolId, args: Vec<Term>) -> Literal {
    tests_common::pred(positive, sym, args)
}

/// `p(c,X) ∨ ~p(c,X)` has only the one ground instance `p(c,d) ∨ ~p(c,d)`.
///
/// SOUNDNESS REGRESSION. The `⊥` bootstrap used to replace *every* term, which
/// turned `p(c,X)` into `p($bot,$bot)`. That is not an instance of `p(c,X)` — the
/// instance is `p(c,$bot)` — and it made the SAT abstraction unsatisfiable for
/// a reason unrelated to the problem, so the pre-pass reported refutations whose
/// proofs the checker rejects. The proof that failed read
/// `m_cell_v_token($bot,$bot)` from parent `m_cell_v_token(c_e_h_3,X0)`.
#[test]
fn bot_instance_replaces_variables_not_constants() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let c = symbols.intern("c");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![pred(true, p, vec![Term::constant(c), Term::var(0)])],
    );
    let mut id_gen = ClauseIdGen::new();
    let inst = bot_instance(&clause, bot, &mut id_gen).expect("bootstrap instance");
    assert_eq!(inst.literals.len(), 1);
    match &inst.literals[0].atom {
        Atom::Pred(sym, args) => {
            assert_eq!(*sym, p);
            // The constant must survive; only the variable becomes the
            // placeholder.
            assert_eq!(args[0], Term::constant(c));
            assert_eq!(args[1], Term::constant(bot));
        }
        other => panic!("expected a predicate, got {other:?}"),
    }
}

/// The instance `⊥`-image of a clause is a genuine instance of that clause,
/// which is what makes a refutation over the bootstrap sound.
#[test]
fn bot_instance_is_a_substitution_instance() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![
            pred(true, p, vec![Term::var(0), Term::constant(a)]),
            pred(false, q, vec![Term::var(1), Term::constant(b)]),
        ],
    );
    let mut id_gen = ClauseIdGen::new();
    let inst = bot_instance(&clause, bot, &mut id_gen).expect("bootstrap instance");
    let mut expected = Substitution::new();
    expected.bind(0, Term::constant(bot));
    expected.bind(1, Term::constant(bot));
    let want: Vec<Literal> = clause
        .literals
        .iter()
        .map(|l| expected.apply_literal(l))
        .collect();
    // Literal order is normalised by `Clause::new` (dedup and sort), so the
    // comparison is set-like; a mismatch in *content* is what matters here.
    let got: Vec<Literal> = inst.literals.iter().cloned().collect();
    assert_eq!(got.len(), want.len());
    assert!(got.iter().all(|l| want.contains(l)));
}

#[test]
fn ematch_generates_ground_instances_from_complementary_units() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![pred(true, p, vec![Term::var(0), Term::var(1)])],
    );
    let unit = input(
        ClauseId(1),
        vec![pred(false, p, vec![Term::constant(a), Term::constant(a)])],
    );
    let mut id_gen = ClauseIdGen::new();
    let instances = ematch_instances(
        &[clause.clone(), unit],
        bot,
        &mut id_gen,
        10,
        Instant::now() + Duration::from_secs(1),
    );
    let matched = instances
        .iter()
        .find(|instance| match &instance.source {
            ClauseSource::Inference { rule, parents } => {
                *rule == "instantiation" && parents.contains(&clause.id)
            }
            _ => false,
        })
        .expect("complementary unit should produce an instance");
    assert!(tests_common::is_instance_of(&clause, &matched.literals));
    assert!(matched.literals.iter().all(|literal| match &literal.atom {
        Atom::Pred(_, args) => args.iter().all(|term| constant_of(term).is_some()),
        Atom::Eq(..) => false,
    }));
    assert!(matched.literals.iter().any(|literal| {
            matches!(&literal.atom, Atom::Pred(_, args) if args == &[Term::constant(a), Term::constant(a)])
        }));
}

#[test]
fn ematch_enforces_repeated_variables_and_symmetric_equality() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let p = symbols.intern("p");
    let repeated = Literal {
        positive: true,
        atom: Atom::pred(p, vec![Term::var(0), Term::var(0)]),
    };
    let unequal_target = Literal {
        positive: false,
        atom: Atom::pred(p, vec![Term::constant(a), Term::constant(b)]),
    };
    assert!(match_complementary_literal(&repeated, &unequal_target).is_none());

    let equality = Literal {
        positive: true,
        atom: Atom::eq(Term::var(0), Term::constant(a)),
    };
    let reversed_target = Literal {
        positive: false,
        atom: Atom::eq(Term::constant(a), Term::constant(b)),
    };
    assert_eq!(
        match_complementary_literal(&equality, &reversed_target)
            .and_then(|bindings| bindings.get(&0).copied()),
        Some(b)
    );
}

/// An equality literal is a ground atom like any other, so a bootstrap
/// instance carries it and the `epr_equality` profile is searched by the same
/// loop as the purely relational one.
#[test]
fn equality_survives_grounding() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let bot = symbols.intern("$bot");
    // x = a ∨ ¬(y = b)
    let clause = input(
        ClauseId(0),
        vec![
            Literal {
                positive: true,
                atom: Atom::eq(Term::var(0), Term::constant(a)),
            },
            Literal {
                positive: false,
                atom: Atom::eq(Term::var(1), Term::constant(b)),
            },
        ],
    );
    let mut id_gen = ClauseIdGen::new();
    let inst = bot_instance(&clause, bot, &mut id_gen).expect("bootstrap instance");
    let mut abs = GroundAbstraction::default();
    // Both sides ground, so the clause abstracts; the equality atoms are
    // propositionally atomic and lift back to first-order literals.
    let Abstracted::Clause(pc) = abs.abstract_clause(&inst) else {
        panic!("ground equality clause must abstract");
    };
    assert_eq!(pc.len(), 2);
    for &lit in &pc {
        let atom = &abs.var_to_atom[lit.unsigned_abs() as usize - 1];
        assert!(
            matches!(atom, GAtom::Eq(..)),
            "expected a ground equality atom, got {atom:?}"
        );
        let back = atom.to_literal(lit > 0);
        assert!(matches!(back.atom, Atom::Eq(..)));
    }
}

/// `a = b` and `b = a` are the same ground atom: argument order is
/// canonical, so the two spellings share one SAT variable instead of
/// reasoning as independent propositions.
#[test]
fn equality_atoms_normalize_argument_order() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let fwd = GAtom::of_literal(&Literal {
        positive: true,
        atom: Atom::eq(Term::constant(a), Term::constant(b)),
    });
    let rev = GAtom::of_literal(&Literal {
        positive: false,
        atom: Atom::eq(Term::constant(b), Term::constant(a)),
    });
    assert_eq!(fwd, rev);
}

/// Reflexive equalities simplify during abstraction: a positive `c = c`
/// makes the clause vacuous, a negative one (`c != c`) is dropped, and a
/// clause of nothing but dropped literals is the empty clause.
#[test]
fn abstraction_simplifies_reflexive_equalities() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut abs = GroundAbstraction::default();
    // `p(a) ∨ a = a`: true in every model, carries no constraint.
    let valid = input(
        ClauseId(0),
        vec![
            pred(true, p, vec![Term::constant(a)]),
            Literal {
                positive: true,
                atom: Atom::eq(Term::constant(a), Term::constant(a)),
            },
        ],
    );
    assert!(matches!(abs.abstract_clause(&valid), Abstracted::Skip));
    // `p(a) ∨ a != a`: the false literal drops, one constraint remains.
    let drop_false = input(
        ClauseId(1),
        vec![
            pred(true, p, vec![Term::constant(a)]),
            Literal {
                positive: false,
                atom: Atom::eq(Term::constant(a), Term::constant(a)),
            },
        ],
    );
    let Abstracted::Clause(pc) = abs.abstract_clause(&drop_false) else {
        panic!("clause with a dropped false literal must abstract");
    };
    assert_eq!(pc.len(), 1);
    // `a != a` alone: the empty clause, an immediate contradiction.
    let empty = input(
        ClauseId(2),
        vec![Literal {
            positive: false,
            atom: Atom::eq(Term::constant(a), Term::constant(a)),
        }],
    );
    let Abstracted::Clause(pc) = abs.abstract_clause(&empty) else {
        panic!("unit `c != c` must abstract to the empty clause");
    };
    assert!(pc.is_empty());
}

/// `c = c` is true and `c != c` is false, regardless of which the model
/// says about anything else: polarity decides, not the solver.
#[test]
fn literal_value_respects_reflexive_equality_polarity() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let abs = GroundAbstraction::default();
    let solver = Solver::new();
    let mk = |positive: bool| Literal {
        positive,
        atom: Atom::eq(Term::constant(a), Term::constant(a)),
    };
    let sigma = HashMap::default();
    assert_eq!(literal_value(&mk(true), &sigma, &abs, &solver), Some(true));
    assert_eq!(
        literal_value(&mk(false), &sigma, &abs, &solver),
        Some(false)
    );
}

/// A variable already bound by `sigma` stands for its constant: `X = Y`
/// with `X` bound is a template in `Y`, not a refusal.
#[test]
fn template_eq_sees_through_bound_variables() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let mut sigma = HashMap::default();
    sigma.insert(0, a);
    let atom = Atom::eq(Term::var(0), Term::var(1));
    let Some((template, var)) = Template::build(&atom, &sigma) else {
        panic!("X = Y with X bound must build a template in Y");
    };
    assert_eq!(var, 1);
    assert!(matches!(template, Template::Eq { other } if other == a));
}

/// Completing a partial substitution with `⊥` grounds it: every variable
/// ends up bound.
#[test]
fn bot_completion_grounds_a_partial_substitution() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let bot = symbols.intern("$bot");
    let mut subst = Substitution::new();
    subst.bind(0, Term::constant(a));
    complete_with_bot(&[0, 1, 2], &mut subst, bot);
    for v in [0, 1, 2] {
        assert!(
            subst.lookup(v).is_some(),
            "variable {v} must be bound after completion"
        );
    }
    assert_eq!(subst.lookup(0), Some(&Term::constant(a)));
    assert_eq!(subst.lookup(1), Some(&Term::constant(bot)));
}

/// REGRESSION. Rungs narrower than the clause used to emit partial
/// instances — one variable bound, the rest free — which the ground-set
/// abstraction drops on arrival, so the rung searched nothing. Every
/// candidate below must be fully ground.
#[test]
fn narrow_rungs_emit_ground_instances() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let c0 = symbols.intern("c0");
    let c1 = symbols.intern("c1");
    let bot = symbols.intern("$bot");
    // Four distinct variables: wider than every rung but uniform/all.
    let clause = input(
        ClauseId(0),
        vec![pred(
            true,
            p,
            vec![Term::var(0), Term::var(1), Term::var(2), Term::var(3)],
        )],
    );
    let vars = clause_vars_ordered(&clause);
    assert_eq!(vars.len(), 4);
    for rung in [
        Rung::OneVariablePivots,
        Rung::OneVariableDomain,
        Rung::TwoVariablePivots,
    ] {
        let mut cursor = 0usize;
        let mut out: Vec<Vec<Literal>> = Vec::new();
        rung_instances(
            &clause,
            &vars,
            rung,
            &[vec![c0, c1], vec![c0, c1], vec![c0, c1], vec![c0, c1]],
            &mut cursor,
            64,
            &mut out,
            Instant::now() + Duration::from_secs(10),
            bot,
        );
        assert!(
            !out.is_empty(),
            "rung {rung:?} must emit candidates for a four-variable clause"
        );
        for lits in &out {
            for lit in lits {
                assert!(
                    GAtom::of_literal(lit).is_some(),
                    "rung {rung:?} emitted a non-ground literal: {lit:?}"
                );
            }
        }
    }
}

#[test]
fn two_variable_rung_enumerates_ordered_constant_pairs() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![pred(true, p, vec![Term::var(0), Term::var(1)])],
    );
    let vars = clause_vars_ordered(&clause);
    let mut cursor = 0;
    let mut out = Vec::new();
    rung_instances(
        &clause,
        &vars,
        Rung::TwoVariablePivots,
        &[vec![a, b], vec![a, b]],
        &mut cursor,
        16,
        &mut out,
        Instant::now() + Duration::from_secs(10),
        bot,
    );

    let pairs: HashSet<(SymbolId, SymbolId)> = out
        .iter()
        .map(|lits| match &lits[0].atom {
            Atom::Pred(_, args) => (
                constant_of(&args[0]).unwrap(),
                constant_of(&args[1]).unwrap(),
            ),
            other => panic!("expected predicate instance, got {other:?}"),
        })
        .collect();
    assert_eq!(pairs.len(), 4, "both ordered pairs (a,b) and (b,a) matter");
    assert!(pairs.contains(&(a, b)));
    assert!(pairs.contains(&(b, a)));
}

#[test]
fn capped_rung_advances_past_the_emitted_outer_bucket() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let bot = symbols.intern("$bot");
    let clause = input(ClauseId(0), vec![pred(true, p, vec![Term::var(0)])]);
    let vars = clause_vars_ordered(&clause);
    let constants = [vec![a, b]];
    let mut cursor = 0;
    let mut first = Vec::new();
    rung_instances(
        &clause,
        &vars,
        Rung::OneVariablePivots,
        &constants,
        &mut cursor,
        1,
        &mut first,
        Instant::now() + Duration::from_secs(10),
        bot,
    );
    assert_eq!(cursor, 1);
    assert_eq!(first.len(), 1);

    let mut second = Vec::new();
    rung_instances(
        &clause,
        &vars,
        Rung::OneVariablePivots,
        &constants,
        &mut cursor,
        1,
        &mut second,
        Instant::now() + Duration::from_secs(10),
        bot,
    );
    assert_eq!(cursor, 2);
    assert_eq!(second.len(), 1);
    assert_ne!(
        first[0], second[0],
        "a capped round must not repeat its prefix"
    );
}

#[test]
fn all_pivots_resume_from_the_next_cross_product_assignment() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![pred(true, p, vec![Term::var(0), Term::var(1)])],
    );
    let vars = clause_vars_ordered(&clause);
    let slots = [vec![a, b], vec![a, b]];
    let mut cursor = 0;
    let mut seen = HashSet::default();

    while cursor < 4 {
        let mut batch = Vec::new();
        rung_instances(
            &clause,
            &vars,
            Rung::AllPivots,
            &slots,
            &mut cursor,
            2,
            &mut batch,
            Instant::now() + Duration::from_secs(10),
            bot,
        );
        assert!(!batch.is_empty());
        for lits in batch {
            let Atom::Pred(_, args) = &lits[0].atom else {
                panic!("expected predicate instance")
            };
            seen.insert((
                constant_of(&args[0]).unwrap(),
                constant_of(&args[1]).unwrap(),
            ));
        }
    }
    assert_eq!(
        seen.len(),
        4,
        "resume must cover the entire ordered product"
    );
}

/// `p(X) ∨ ¬p(X)` has no non-tautological ground instance, so the bootstrap
/// drops it. Emitting it anyway would assert `$bot` and nothing else.
#[test]
fn bot_instance_drops_tautologies() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let bot = symbols.intern("$bot");
    let clause = input(
        ClauseId(0),
        vec![
            pred(true, p, vec![Term::var(0)]),
            pred(false, p, vec![Term::var(0)]),
        ],
    );
    let mut id_gen = ClauseIdGen::new();
    assert!(bot_instance(&clause, bot, &mut id_gen).is_none());
}

/// A refutation over ground instances only. The two clauses are a pair of
/// unit clauses over a shared constant, and the `⊥` bootstrap is the instance
/// that closes them.
#[test]
fn refutes_unit_pair_over_a_shared_constant() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = vec![
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 10_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };
    let (result, tele) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(
        matches!(result, Some(SearchResult::Refutation(..))),
        "expected a refutation, got {result:?} (telemetry {tele:?})"
    );
    assert!(tele.proof_extracted);
}

/// The ground-derivation fallback must not LRS-prune.
///
/// It is entered only after CaDiCaL has returned `Unsat` on the instance
/// set, so completeness of the *derivation* is the whole remaining task and
/// every discarded clause is a potential parent. Measured on CASC-30 EPU
/// `HWV078-1`: LRS on discarded 184 808 clauses, drained the queue and
/// returned `GaveUp` in 1.1 s of an 18 s budget, so the pre-pass reported
/// `proof_extraction_failed` on a set it had already proven unsatisfiable;
/// LRS off refutes in 32.5 s and the strict kernel certifies it.
///
/// Asserted on the policy rather than on a synthetic shape: the pruning
/// that does the damage is the wall-clock heuristic's, and reproducing it
/// needs an instance set large enough for its 2000-clause floor to bite,
/// which is the 4 MB `HWV078-1` input rather than a unit test. `env_lock`
/// serialises the two env-dependent cases.
#[test]
fn fallback_derivation_loop_does_not_lrs_prune() {
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    // SAFETY-adjacent note: this test mutates the process environment, so
    // it must not race another test that reads it. The mutex serialises
    // these two cases against each other; nothing else in this module
    // reads `MRS_EPR_LRS`.
    let prior = std::env::var("MRS_EPR_LRS").ok();
    // SAFETY: guarded by ENV_LOCK above, and no other thread in this test
    // binary reads this variable.
    unsafe { std::env::set_var("MRS_EPR_LRS", "1") };
    assert!(
        matches!(epr_fallback_lrs_policy(), crate::LrsPolicy::WallClock),
        "MRS_EPR_LRS=1 must restore pruning, so the fix stays falsifiable"
    );
    // SAFETY: as above.
    unsafe { std::env::remove_var("MRS_EPR_LRS") };
    assert!(
        matches!(epr_fallback_lrs_policy(), crate::LrsPolicy::Disabled),
        "the ground-derivation fallback must not LRS-prune by default"
    );
    // SAFETY: restore whatever the surrounding environment had.
    unsafe {
        match prior {
            Some(value) => std::env::set_var("MRS_EPR_LRS", value),
            None => std::env::remove_var("MRS_EPR_LRS"),
        }
    }
}

/// A pigeonhole over a wide domain: CaDiCaL settles it immediately and the
/// fallback loop has to emit the whole derivation, so this covers the
/// `grounding_timeout`-free `Unsat` -> `Refutation` path end to end. It is
/// the shape the fix restores; it does not by itself trip LRS, which is
/// why the policy contract is asserted separately above.
#[test]
fn fallback_derivation_loop_refutes_a_pigeonhole() {
    let n = 12u64;
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let domain: Vec<SymbolId> = (0..n).map(|i| symbols.intern(&format!("d{i}"))).collect();

    let mut clauses: Vec<Clause> = domain
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            input(
                ClauseId(i as u64),
                vec![pred(true, p, vec![Term::constant(c)])],
            )
        })
        .collect();
    // `¬p(X₁) ∨ … ∨ ¬p(X_n)`, n distinct variables so every ordered tuple in
    // the domain is an instance.
    clauses.push(input(
        ClauseId(n),
        (0..n)
            .map(|i| pred(false, p, vec![Term::var(i as u32)]))
            .collect(),
    ));

    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(20),
        max_instances: 5_000_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };
    let (result, tele) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(
        matches!(result, Some(SearchResult::Refutation(..))),
        "expected the fallback loop to refute a set CaDiCaL proved unsatisfiable, \
             got {result:?} (telemetry {tele:?})"
    );
    assert!(tele.proof_extracted);
    assert_eq!(
        tele.fallback, None,
        "a refutation must not report a fallback"
    );
}

/// A satisfiable clause set must not produce a refutation. The ground
/// expansion of a satisfiable EPR problem is satisfiable, and the bootstrap
/// plus the widening rungs only ever add genuine instances, so the SAT
/// abstraction cannot be driven unsatisfiable by a choice of instances.
#[test]
fn does_not_refute_a_satisfiable_clause_set() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = vec![
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(b)])]),
    ];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(2),
        max_instances: 10_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };
    let (result, tele) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(
        result.is_none(),
        "a satisfiable clause set must not yield a refutation, got {result:?}"
    );
    assert_ne!(tele.result, "refutation");
}

#[test]
fn epr_model_path_emits_only_a_full_domain_verified_model() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let mut id_gen = ClauseIdGen::new();
    let clause = input(ClauseId(0), vec![pred(true, p, vec![Term::var(0)])]);
    let clauses = [clause.clone()];
    let budget = EprBudget {
        timeout: Duration::from_secs(2),
        max_instances: 10_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };

    let (result, telemetry) =
        try_epr_ground_with_originals(&clauses, &clauses, &[], &mut id_gen, &symbols, budget);
    let Some(SearchResult::Saturated(witness)) = result else {
        panic!("expected a model-certified saturation, telemetry={telemetry:?}");
    };
    let model = witness.model().expect("model certificate");
    assert_eq!(model.domain_size, 1);
    assert_eq!(model.predicates["p"].table, vec![true]);
    assert_eq!(telemetry.result, "model");
}

#[test]
fn epr_model_path_handles_equality_and_empty_constant_signature() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let clause = input(ClauseId(0), vec![pred(true, p, vec![Term::var(0)])]);
    let clauses = [clause.clone()];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(2),
        max_instances: 10_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };

    let (result, telemetry) =
        try_epr_ground_with_originals(&clauses, &clauses, &[], &mut id_gen, &symbols, budget);
    let Some(SearchResult::Saturated(witness)) = result else {
        panic!("expected one-element-domain model, telemetry={telemetry:?}");
    };
    assert_eq!(witness.model().unwrap().domain_size, 1);
}

#[test]
fn epr_model_path_uses_real_equality_semantics() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = [
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(b)])]),
        input(
            ClauseId(2),
            vec![Literal {
                positive: true,
                atom: Atom::eq(Term::constant(a), Term::constant(b)),
            }],
        ),
    ];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(2),
        max_instances: 10_000,
        byte_budget: 1 << 30,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };

    let (result, telemetry) =
        try_epr_ground_with_originals(&clauses, &clauses, &[], &mut id_gen, &symbols, budget);
    // Whole-set grounding plus real equality makes this tiny instance
    // unsatisfiable (`p(a)`, `~p(b)`, `a=b`).  The ground fallback must
    // refute it instead of trusting the propositional abstraction's SAT.
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected refutation, telemetry={telemetry:?}");
    };
    assert!(tstp.contains("$false"), "proof must end in $false:\n{tstp}");
    assert_eq!(telemetry.result, "refutation");
    assert!(telemetry.fallback.is_none());
}

#[test]
fn equality_grounding_does_not_claim_a_model_from_propositional_equality() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = [input(
        ClauseId(0),
        vec![Literal {
            positive: true,
            atom: Atom::eq(Term::constant(a), Term::constant(b)),
        }],
    )];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 10_000,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };

    let (result, telemetry) =
        try_epr_ground_with_originals(&clauses, &clauses, &[], &mut id_gen, &symbols, budget);
    assert!(!matches!(result, Some(SearchResult::Saturated(_))));
    assert!(!telemetry.model_verified);
    assert_eq!(telemetry.result, "fallback");
}

#[test]
fn epr_model_path_rechecks_preprocessed_candidate_against_originals() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let search_clause = input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]);
    let original_clause = input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]);
    let _bot = symbols.intern("$bot");
    let mut ground = GroundSet::new(10, &[search_clause.clone()], &[], &symbols);
    assert!(ground.add(search_clause));
    assert_eq!(ground.solver.solve(), SolveResult::Sat);
    assert!(
        verified_finite_model(
            &ground,
            &[original_clause],
            _bot,
            Instant::now() + Duration::from_secs(1),
        )
        .is_none()
    );
}

/// Variables come back in a fixed order, so the widening rungs bind the same
/// variables on every run. A `HashSet` order would make the instantiation
/// restriction — and therefore the search — depend on hash iteration order.
#[test]
fn clause_variables_are_ordered_by_first_appearance() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let clause = input(
        ClauseId(0),
        vec![
            pred(true, p, vec![Term::var(7), Term::var(3)]),
            pred(false, q, vec![Term::var(3), Term::var(9)]),
        ],
    );
    let _ = &symbols;
    assert_eq!(clause_vars_ordered(&clause), vec![7, 3, 9]);
}

/// Pivot selection is deterministic and prefers the goal's own constants,
/// which are the ones a refutation has to involve.
#[test]
fn pivots_are_deterministic_and_goal_weighted() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let skolem = symbols.intern("sK0");
    let rare = symbols.intern("rare");
    let clauses = vec![
        // Two units, so `rare` is seen twice.
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(rare)])]),
        input(ClauseId(1), vec![pred(true, p, vec![Term::constant(rare)])]),
        // The goal mentions `sK0` once, but goal weight is 4.
        goal(
            ClauseId(2),
            vec![pred(true, p, vec![Term::constant(skolem)])],
        ),
    ];
    let pivots = pivot_constants(&clauses, 2);
    assert_eq!(pivots, vec![skolem, rare]);
    assert_eq!(pivot_constants(&clauses, 2), pivots);
}

// -------------------------------------------------------------------------
// Extraction: what the bounded lifters may and may not certify
// -------------------------------------------------------------------------

/// A printed atom split into its name and argument texts. Enough structure
/// to test that a proof step is a *substitution instance* of the clause it
/// cites, which is what an `instantiation` step claims.
fn atom_parts(atom: &str) -> (String, Vec<String>) {
    if let Some((l, r)) = atom.split_once(" = ") {
        return ("=".to_string(), vec![l.to_string(), r.to_string()]);
    }
    if let Some((l, r)) = atom.split_once(" != ") {
        return ("!=".to_string(), vec![l.to_string(), r.to_string()]);
    }
    if let Some((name, args)) = atom.split_once('(') {
        let args = args.trim_suffix(')');
        return (
            name.to_string(),
            args.split(", ")
                .map(str::to_string)
                .filter(|a| !a.is_empty())
                .collect(),
        );
    }
    (atom.to_string(), Vec::new())
}

/// A literal as printed: its polarity and its atom, as owned text.
fn printed_literal(text: &str) -> (bool, String, Vec<String>) {
    let (positive, atom) = match text.strip_prefix('~') {
        Some(rest) => (false, rest),
        None => (true, text),
    };
    let (name, args) = atom_parts(atom);
    (positive, name, args)
}

/// The literals of one printed clause body, as polarity + atom triples.
fn printed_literals(body: &str) -> Vec<(bool, String, Vec<String>)> {
    if body == "$false" {
        return Vec::new();
    }
    body.split(" | ").map(printed_literal).collect()
}

/// Canonical, order-independent key for a set of printed literals.
fn literals_key(lits: &[(bool, String, Vec<String>)]) -> Vec<(bool, String, Vec<String>)> {
    let mut out = lits.to_vec();
    out.sort();
    out.dedup();
    out
}

/// One step of an emitted TSTP proof, as text.
///
/// Re-checking the *emitted* proof rather than the in-memory clauses is the
/// point: the emitted string is the artifact a strict kernel or an
/// independent checker is handed, so that is what has to be recomputable
/// from its citations.
#[derive(Debug)]
struct TstpStep<'a> {
    id: &'a str,
    body: &'a str,
    rule: &'a str,
    parents: Vec<&'a str>,
}

fn parse_tstp_steps(tstp: &str) -> Vec<TstpStep<'_>> {
    let mut out = Vec::new();
    for line in tstp.lines() {
        let Some(inner) = line.strip_prefix("cnf(").and_then(|s| s.strip_suffix(").")) else {
            continue;
        };
        let Some((id, rest)) = inner.split_once(", ") else {
            continue;
        };
        let Some((_role, rest)) = rest.split_once(", ") else {
            continue;
        };
        let Some(split) = rest.find(", inference(").or_else(|| rest.find(", file('")) else {
            continue;
        };
        let body = &rest[..split];
        let ann = &rest[split + 2..];
        if let Some(file) = ann.strip_prefix("file(") {
            // `file('<path>', '<name>')` — an input leaf, no inference.
            let _ = file.strip_suffix(')');
            out.push(TstpStep {
                id,
                body,
                rule: "input",
                parents: Vec::new(),
            });
            continue;
        }
        let Some(ann) = ann
            .strip_prefix("inference(")
            .and_then(|s| s.strip_suffix(')'))
        else {
            continue;
        };
        let Some((rule, rest)) = ann.split_once(", [") else {
            continue;
        };
        let Some((_info, ids)) = rest.split_once("], [") else {
            continue;
        };
        let parents = ids
            .strip_suffix(']')
            .unwrap_or(ids)
            .split(", ")
            .filter(|s| !s.is_empty())
            .collect();
        out.push(TstpStep {
            id,
            body,
            rule,
            parents,
        });
    }
    out
}

fn is_variable(term: &str) -> bool {
    term.starts_with('X') && term[1..].chars().all(|c| c.is_ascii_digit())
}

/// Whether `conclusion` is a substitution instance of `parent`: one
/// assignment of the parent's variables to the conclusion's ground terms.
///
/// Brute force over the parent's variables, because that is the definition
/// and the clauses here are small. A wider instance check belongs in the
/// strict kernel, not in a unit test.
fn is_ground_instance(
    parent: &[(bool, String, Vec<String>)],
    conclusion: &[(bool, String, Vec<String>)],
) -> bool {
    let mut vars: Vec<String> = Vec::new();
    for (_, _, args) in parent {
        for a in args {
            if is_variable(a) && !vars.contains(a) {
                vars.push(a.clone());
            }
        }
    }
    let mut domain: Vec<String> = Vec::new();
    for lits in [parent, conclusion] {
        for (_, _, args) in lits {
            for a in args {
                if is_variable(a) || domain.contains(a) {
                    continue;
                }
                domain.push(a.clone());
            }
        }
    }
    if vars.is_empty() || domain.is_empty() {
        return literals_key(parent) == literals_key(conclusion);
    }
    let mut choice = vec![0usize; vars.len()];
    loop {
        let grounded: Vec<(bool, String, Vec<String>)> = parent
            .iter()
            .map(|(p, n, args)| {
                let mapped = args
                    .iter()
                    .map(|a| {
                        match choice.get(vars.iter().position(|v| v == a).unwrap_or(usize::MAX)) {
                            Some(&slot) if is_variable(a) => domain[slot].clone(),
                            _ => a.clone(),
                        }
                    })
                    .collect();
                (*p, n.clone(), mapped)
            })
            .collect();
        if literals_key(&grounded) == literals_key(conclusion) {
            return true;
        }
        // Odometer over the domain.
        let mut i = 0usize;
        loop {
            if i == choice.len() {
                return false;
            }
            choice[i] += 1;
            if choice[i] < domain.len() {
                break;
            }
            choice[i] = 0;
            i += 1;
        }
    }
}

/// Recomputes every step of an emitted proof from its citations.
///
/// Returns the failing step's description, so a test can print it rather than
/// assert a bare `false`. A step is legal only if:
///
/// - an `instantiation` step's conclusion is a substitution instance of its
///   single cited parent — the provenance mapping from ground instance back
///   to the input clause it came from;
/// - a `resolution` step's conclusion is the binary resolvent of its two
///   cited parents on some literal.
fn recheck_tstp(tstp: &str) -> Result<(), String> {
    let steps = parse_tstp_steps(tstp);
    assert!(!steps.is_empty(), "no cnf steps parsed from:\n{tstp}");
    let literals_of = |id: &str| -> Result<Vec<(bool, String, Vec<String>)>, String> {
        let step = steps
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("step {id} is cited but not emitted"))?;
        Ok(printed_literals(step.body))
    };
    for step in &steps {
        let conclusion = printed_literals(step.body);
        match step.rule {
            "input" => {}
            "instantiation" => {
                let [parent] = step.parents.as_slice() else {
                    return Err(format!(
                        "step {}: instantiation cites {} parents",
                        step.id,
                        step.parents.len()
                    ));
                };
                let parent_lits = literals_of(parent)?;
                if !is_ground_instance(&parent_lits, &conclusion) {
                    return Err(format!(
                        "step {}: [{}] is not an instance of {parent}",
                        step.id, step.body
                    ));
                }
            }
            "resolution" => {
                let [a, b] = step.parents.as_slice() else {
                    return Err(format!(
                        "step {}: resolution cites {} parents",
                        step.id,
                        step.parents.len()
                    ));
                };
                let pa = literals_of(a)?;
                let pb = literals_of(b)?;
                let want = literals_key(&conclusion);
                let mut legal = false;
                for (pos, name, args) in &pa {
                    if !pb.contains(&(!*pos, name.clone(), args.clone())) {
                        continue;
                    }
                    let mut res = literals_key(&pa);
                    res.retain(|l| l != &(*pos, name.clone(), args.clone()));
                    let mut from_b = literals_key(&pb);
                    from_b.retain(|l| l != &(!*pos, name.clone(), args.clone()));
                    res.extend(from_b);
                    res.sort();
                    res.dedup();
                    if res == want {
                        legal = true;
                        break;
                    }
                }
                if !legal {
                    return Err(format!(
                        "step {}: [{}] is not the resolvent of {a} and {b}",
                        step.id, step.body
                    ));
                }
            }
            other => return Err(format!("step {}: rule {other} is not recomputed", step.id)),
        }
    }
    let last = steps.last().expect("steps");
    if !printed_literals(last.body).is_empty() {
        return Err(format!(
            "the proof does not end in the empty clause: {}",
            last.body
        ));
    }
    Ok(())
}

/// MSC024-1's shape in miniature, on the route that *does* certify it end to
/// end.
///
/// The real problem has a two-element Herbrand universe — its only
/// constant-bearing clause is `cnf(true_not_false, axiom, false != true)` —
/// and wide arity-8 predicates, so each clause grounds to `2^k` instances
/// and a refutation is a propositional resolution derivation over them. Its
/// 385 830-clause image cannot be closed by the bounded lifters, which is
/// what UI-5 records; this pins the same shape small enough that the lift
/// runs to completion, so the ground-to-first-order extraction stays
/// exercised rather than only ever being reached on instances too large to
/// finish.
#[test]
fn two_element_domain_refutation_lifts_from_its_ground_parents() {
    let mut symbols = SymbolTable::new();
    let q = symbols.intern("q");
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    // Two constants, so the domain is {a, b} and a two-variable clause has
    // four ground instances. `q` is wide enough that the refutation cannot
    // be seen without enumerating them.
    let clauses = vec![
        input(
            ClauseId(0),
            vec![
                pred(false, q, vec![Term::var(0), Term::var(1)]),
                pred(true, p, vec![Term::var(0)]),
            ],
        ),
        input(
            ClauseId(1),
            vec![
                pred(false, q, vec![Term::var(0), Term::var(1)]),
                pred(true, p, vec![Term::var(1)]),
            ],
        ),
        input(
            ClauseId(2),
            vec![pred(true, q, vec![Term::constant(a), Term::constant(b)])],
        ),
        input(
            ClauseId(3),
            vec![pred(true, q, vec![Term::constant(b), Term::constant(a)])],
        ),
        input(
            ClauseId(4),
            vec![
                pred(false, p, vec![Term::constant(a)]),
                pred(false, p, vec![Term::constant(b)]),
            ],
        ),
    ];
    // The generator must start above the input ids: the public entry point
    // takes the caller's generator, and the input clauses already own ids
    // 0..5 from the lowering that produced them.
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(4));
    let budget = EprBudget {
        timeout: Duration::from_secs(30),
        max_instances: 100_000,
        byte_budget: 1 << 28,
        memory_ceiling_mb: None,
        max_rounds: 8,
    };
    let (result, tele) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected a refutation over the two-element domain, got {result:?}");
    };
    assert!(tele.proof_extracted, "telemetry {tele:?}");
    assert_eq!(
        tele.fallback, None,
        "a refutation must not report a fallback"
    );
    assert_eq!(tele.domain, 2, "the universe must be the two constants");
    assert!(
        tele.est_instances > 4,
        "the wide clause must be enumerated, not skipped"
    );
    assert_eq!(
        tele.rounds, 0,
        "whole-set grounding answers before round one"
    );
    // Every emitted step must be recomputable from its citations.
    recheck_tstp(&tstp).unwrap_or_else(|e| panic!("{e}\n---\n{tstp}"));
}

/// A propositionally tautological parent must not yield a clause the two
/// cited parents do not entail.
///
/// With `c1 = {v,-v,x}`, `c2 = {v,y}` and pivot `v`, removing the pivot from
/// *both* parents emits `{x,y}` — which `c1 ∪ c2` does not entail, since `c1`
/// is a tautology that constrains nothing. The first-order resolvent is
/// `(c1 \ {v}) ∪ (c2 \ {-v}) = {-v,x,y}`, a tautology, so the correct answer
/// is to refuse. The test set is satisfiable (`v=F, x=F, y=F`), so any
/// refutation derived from it would be a forged one.
#[test]
fn a_tautological_parent_cannot_forge_a_resolvent() {
    let taut = vec![1i32, -1, 3];
    let partner = vec![1, 4];
    let negs = vec![-3];
    let other = vec![-4];
    assert_eq!(
        resolve_prop(&taut, &partner, 1),
        None,
        "the resolvent {{-v,x,y}} is a tautology and must be refused, not emitted as {{x,y}}"
    );
    // The whole set is satisfiable, so no refutation may be reported at all.
    let pcs = vec![taut, partner, negs, other];
    let far = Instant::now() + Duration::from_secs(60);
    assert!(
        prop_bfs_refute(&pcs, 1 << 20, far).is_err(),
        "a satisfiable set must not produce the empty clause"
    );
}

/// `resolve_prop` must be exactly the first-order binary resolvent, for
/// every shape of parent — including the tautological ones that used to be
/// mishandled. The oracle here is written independently of the
/// implementation: remove the pivot from each side, and refuse a tautology.
#[test]
fn resolution_is_the_binary_resolvent_of_its_cited_parents() {
    let oracle = |c1: &[i32], c2: &[i32], lit: i32| -> Option<Vec<i32>> {
        let mut out: Vec<i32> = c1
            .iter()
            .copied()
            .filter(|&l| l != lit)
            .chain(c2.iter().copied().filter(|&l| l != -lit))
            .collect::<HashSet<i32>>()
            .into_iter()
            .collect();
        out.sort_unstable();
        for &l in &out {
            if l > 0 && out.binary_search(&-l).is_ok() {
                return None;
            }
        }
        Some(out)
    };
    let universe = [1i32, -1, 2, -2, 3];
    // Every ordered pair of clauses over a three-variable alphabet, so the
    // tautological parents are in the sweep too.
    for mask in 0u32..(1u32 << universe.len()) {
        let c1: Vec<i32> = universe
            .iter()
            .enumerate()
            .filter(|(i, _)| mask >> i & 1 == 1)
            .map(|(_, l)| *l)
            .collect();
        for mask2 in 0u32..(1u32 << universe.len()) {
            let c2: Vec<i32> = universe
                .iter()
                .enumerate()
                .filter(|(i, _)| mask2 >> i & 1 == 1)
                .map(|(_, l)| *l)
                .collect();
            for &lit in &c1 {
                if !c2.contains(&-lit) {
                    continue;
                }
                assert_eq!(
                    resolve_prop(&c1, &c2, lit),
                    oracle(&c1, &c2, lit),
                    "mismatch on c1={c1:?} c2={c2:?} lit={lit}"
                );
            }
        }
    }
}

/// An exhausted bound is not a refutation.
///
/// This is the fail-closed half of the extractor. `proof_extraction_failed`
/// is the correct report when the bounded lifters run out of room or clock,
/// and the caller must fall through to the portfolio rather than claim a
/// refutation. Measured on CASC-30 EPU `MSC024-1` at `f59ca34`: its image is
/// 385 830 clauses over 101 860 atoms, the BFS exhausts
/// [`PROP_BFS_CLAUSE_CAP`] after 2.7 s, and raising the cap to 8 000 000 only
/// moves the failure to the deadline at 3 103 544 derived clauses — the bound
/// is not what stands between that set and a derivation, and no amount of it
/// converts exhaustion into a refutation.
#[test]
fn an_exhausted_bound_is_inconclusive() {
    // `p | q`, `~p | q`, `~q` — unsatisfiable, and the empty clause needs two
    // resolutions.
    let unsat = vec![vec![1i32, 2], vec![-1, 2], vec![-2]];
    let far = Instant::now() + Duration::from_secs(60);
    // The set fits, so the lift happens.
    assert!(
        prop_bfs_refute(&unsat, PROP_BFS_CLAUSE_CAP, far).is_ok(),
        "the positive control: this set must refute"
    );
    // No clause room: exhausted at the cap, and nothing is claimed.
    assert_eq!(
        prop_bfs_refute(&unsat, 0, far).err(),
        Some(BfsExhaustion::ClauseCap),
        "a zero clause cap must report exhaustion, not a refutation"
    );
    // No clock: exhausted at the deadline, and nothing is claimed. The
    // deadline is only sampled every 4096 resolution attempts, so the set
    // has to offer more attempts than that before it can be reached — this
    // one is satisfiable, offers one complementary pair per index, and never
    // produces the empty clause.
    let mut sat = Vec::new();
    let shared = 8_000i32;
    for i in 1..=6_000i32 {
        sat.push(vec![i, shared]);
        sat.push(vec![-i, shared]);
    }
    assert_eq!(
        prop_bfs_refute(&sat, 1 << 20, Instant::now()).err(),
        Some(BfsExhaustion::Deadline),
        "a spent deadline must report exhaustion, not a refutation"
    );
    // The same set, with clock to spare, reaches its fixpoint without the
    // empty clause: a statement about the set, and still not a refutation.
    assert_eq!(
        prop_bfs_refute(&sat, 1 << 20, far).err(),
        Some(BfsExhaustion::Satisfiable),
        "a satisfiable set must not produce the empty clause"
    );
}

/// The lift must never name a parent the proof does not contain.
///
/// `lift_bfs_refutation` builds the clause store from the ground instances,
/// the pre-pass inputs and the original provenance before it walks the
/// dependency closure, so a `resolution` node's two citations must both
/// resolve to a clause that was actually emitted. A provenance mapping that
/// dropped one of those sources would produce a dangling citation here.
#[test]
fn a_lifted_proof_cites_only_clauses_it_contains() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = vec![
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(true, p, vec![Term::constant(b)])]),
        goal(
            ClauseId(2),
            vec![
                pred(false, p, vec![Term::constant(a)]),
                pred(false, p, vec![Term::constant(b)]),
            ],
        ),
    ];
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(2));
    let mut ground = GroundSet::new(16, &clauses, &clauses, &symbols);
    for c in &clauses {
        assert!(
            ground.add(c.clone()),
            "the ground set must take these instances"
        );
    }
    let pcs: Vec<Pc> = ground.clauses.iter().map(|g| g.pc.clone()).collect();
    let far = Instant::now() + Duration::from_secs(30);
    let found = prop_bfs_refute(&pcs, PROP_BFS_CLAUSE_CAP, far).expect("the unit pair refutes");
    let (result, nodes) = lift_bfs_refutation(&ground, &mut id_gen, &symbols, found, None);
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected the unit pair to lift, got {result:?}");
    };
    assert!(nodes > 0);
    let steps = parse_tstp_steps(&tstp);
    let ids: Vec<&str> = steps.iter().map(|s| s.id).collect();
    for step in &steps {
        for parent in &step.parents {
            assert!(
                ids.contains(parent),
                "step {} cites {parent}, which the proof does not contain:\n{tstp}",
                step.id
            );
        }
    }
    // And the provenance still points back at the input clause the instance
    // came from, rather than at a fresh id with nothing behind it.
    recheck_tstp(&tstp).unwrap_or_else(|e| panic!("{e}\n---\n{tstp}"));
}

/// Two clauses answering to one id must not yield a certified refutation.
///
/// `try_epr_ground_refutation` takes the caller's `ClauseIdGen`, and nothing
/// inside it can tell a generator reserved past the input ids from one that
/// was not. With an unreserved generator the ground instances and the input
/// clauses collide, `store[&id]` then resolves a citation to whichever of
/// the two was inserted last, and the emitted proof cites parents whose
/// literals are not the ones the step was computed from. Observed exactly
/// that while building the regression above: a step printed as
/// `p(a)` from parents `q(b,a)` and `q(a,b)`, which resolve to nothing.
///
/// The lift must refuse, and the pre-pass must fall through rather than
/// hand a proof whose parents are ambiguous.
#[test]
fn an_ambiguous_clause_id_cannot_produce_a_certified_refutation() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = vec![
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(true, p, vec![Term::constant(b)])]),
        goal(
            ClauseId(2),
            vec![
                pred(false, p, vec![Term::constant(a)]),
                pred(false, p, vec![Term::constant(b)]),
            ],
        ),
    ];
    let mut ground = GroundSet::new(16, &clauses, &clauses, &symbols);
    for c in &clauses {
        assert!(ground.add(c.clone()));
    }
    let pcs: Vec<Pc> = ground.clauses.iter().map(|g| g.pc.clone()).collect();
    let far = Instant::now() + Duration::from_secs(30);
    let found = prop_bfs_refute(&pcs, PROP_BFS_CLAUSE_CAP, far)
        .expect("the unit pair refutes; the ground set is small");
    // A generator that was *not* reserved past the input ids: the first
    // `next()` returns ClauseId(0), which the input already owns.
    let mut colliding = ClauseIdGen::new();
    let (result, nodes) = lift_bfs_refutation(&ground, &mut colliding, &symbols, found, None);
    assert!(
        result.is_none(),
        "an ambiguous id must not produce a proof, got {result:?} with {nodes} nodes"
    );
    assert_eq!(nodes, 0);
}

#[test]
fn lrat_extraction_refutes_and_certifies_chained_derivation_shape() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let r = symbols.intern("r");
    let a = symbols.intern("a");
    let clauses = vec![
        input(
            ClauseId(0),
            vec![
                pred(true, p, vec![Term::constant(a)]),
                pred(true, q, vec![Term::constant(a)]),
            ],
        ),
        input(
            ClauseId(1),
            vec![
                pred(false, p, vec![Term::var(0)]),
                pred(true, r, vec![Term::var(0)]),
            ],
        ),
        input(
            ClauseId(2),
            vec![
                pred(false, q, vec![Term::var(0)]),
                pred(true, r, vec![Term::var(0)]),
            ],
        ),
        input(ClauseId(3), vec![pred(false, r, vec![Term::constant(a)])]),
    ];
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(10));
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 10_000,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 5,
    };
    let (result, telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(matches!(result, Some(SearchResult::Refutation(..))));
    assert!(telemetry.proof_extracted);
    assert!(matches!(telemetry.extraction, "lrat_lift" | "bfs_lift"));
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected refutation");
    };
    let problem = "cnf('cClauseId(0)',axiom,p(a) | q(a)).\n\
cnf('cClauseId(1)',axiom,~p(X) | r(X)).\n\
cnf('cClauseId(2)',axiom,~q(X) | r(X)).\n\
cnf('cClauseId(3)',axiom,~r(a)).\n";
    let parsed_problem = mrs_tptp::parse_tptp(problem).expect("problem parses");
    let parsed_proof = mrs_tptp::parse_tptp(&tstp).expect("proof parses");
    assert_eq!(
        mrs_proof_kernel::verify_strict(
            &parsed_problem,
            &parsed_proof,
            mrs_proof_kernel::VerificationLimits::default(),
        ),
        mrs_proof_kernel::KernelVerdict::Certified,
        "extracted proof must pass the strict kernel:\n{tstp}"
    );
}

#[test]
fn lrat_lift_certifies_duplicate_and_reflexive_disequality_normalization() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = vec![
        input(
            ClauseId(0),
            vec![
                pred(true, p, vec![Term::constant(a)]),
                pred(true, p, vec![Term::constant(a)]),
                Literal {
                    positive: false,
                    atom: Atom::eq(Term::constant(a), Term::constant(a)),
                },
            ],
        ),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(1));
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 100,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 5,
    };
    let (result, telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected a refutation, got {result:?}");
    };
    assert!(
        matches!(telemetry.extraction, "lrat_lift" | "bfs_lift"),
        "telemetry {telemetry:?}"
    );
    assert!(tstp.contains("inference(equality_resolution"), "{tstp}");
    assert!(tstp.contains("inference(condensation"), "{tstp}");

    let problem = "cnf('cClauseId(0)',axiom,p(a) | p(a) | a != a).\n\
cnf('cClauseId(1)',axiom,~p(a)).\n";
    let parsed_problem = mrs_tptp::parse_tptp(problem).expect("problem parses");
    let parsed_proof = mrs_tptp::parse_tptp(&tstp).expect("proof parses");
    assert_eq!(
        mrs_proof_kernel::verify_strict(
            &parsed_problem,
            &parsed_proof,
            mrs_proof_kernel::VerificationLimits::default(),
        ),
        mrs_proof_kernel::KernelVerdict::Certified,
        "the normalized EPR proof must replay strictly:\n{tstp}"
    );
}

#[test]
fn lrat_lift_certifies_a_ground_clause_reduced_to_empty() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let clauses = vec![input(
        ClauseId(0),
        vec![Literal {
            positive: false,
            atom: Atom::eq(Term::constant(a), Term::constant(a)),
        }],
    )];
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(0));
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 100,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 5,
    };
    let (result, _telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected a refutation, got {result:?}");
    };
    assert!(tstp.contains("inference(equality_resolution"), "{tstp}");

    let problem = "cnf('cClauseId(0)',axiom,a != a).\n";
    let parsed_problem = mrs_tptp::parse_tptp(problem).expect("problem parses");
    let parsed_proof = mrs_tptp::parse_tptp(&tstp).expect("proof parses");
    assert_eq!(
        mrs_proof_kernel::verify_strict(
            &parsed_problem,
            &parsed_proof,
            mrs_proof_kernel::VerificationLimits::default(),
        ),
        mrs_proof_kernel::KernelVerdict::Certified,
        "the reduced empty ground instance must replay strictly:\n{tstp}"
    );
}

#[test]
fn lrat_lift_certifies_canonicalization_of_equality_orientation() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let clauses = vec![
        input(
            ClauseId(0),
            vec![
                Literal {
                    positive: true,
                    atom: Atom::eq(Term::constant(a), Term::constant(b)),
                },
                Literal {
                    positive: true,
                    atom: Atom::eq(Term::constant(b), Term::constant(a)),
                },
            ],
        ),
        input(
            ClauseId(1),
            vec![Literal {
                positive: false,
                atom: Atom::eq(Term::constant(b), Term::constant(a)),
            }],
        ),
    ];
    let mut id_gen = ClauseIdGen::new();
    id_gen.reserve_at_least(ClauseId(1));
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 100,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 5,
    };
    let (result, telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    let Some(SearchResult::Refutation(_, tstp)) = result else {
        panic!("expected a refutation, got {result:?}");
    };
    assert!(
        matches!(telemetry.extraction, "lrat_lift" | "bfs_lift"),
        "telemetry {telemetry:?}"
    );
    assert!(tstp.contains("inference(symmetry"), "{tstp}");
    assert!(tstp.contains("inference(condensation"), "{tstp}");

    let problem = "cnf('cClauseId(0)',axiom,a = b | b = a).\n\
cnf('cClauseId(1)',axiom,b != a).\n";
    let parsed_problem = mrs_tptp::parse_tptp(problem).expect("problem parses");
    let parsed_proof = mrs_tptp::parse_tptp(&tstp).expect("proof parses");
    assert_eq!(
        mrs_proof_kernel::verify_strict(
            &parsed_problem,
            &parsed_proof,
            mrs_proof_kernel::VerificationLimits::default(),
        ),
        mrs_proof_kernel::KernelVerdict::Certified,
        "the equality-normalized EPR proof must replay strictly:\n{tstp}"
    );
}

#[test]
fn lrat_extraction_rejects_forged_rup_conclusions() {
    let mut clauses = vec![vec![1, 2], vec![-1, 3]];
    let mut sources = vec![PSrc::Input(0), PSrc::Input(1)];
    assert!(expand_rup_step(&[4], &[0, 1], &mut clauses, &mut sources).is_none());
}

#[test]
fn incomplete_or_dangling_solver_trace_cannot_become_a_refutation() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = [
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut ground = GroundSet::new(8, &clauses, &clauses, &symbols);
    for clause in &clauses {
        assert!(ground.add(clause.clone()));
    }

    let truncated = ProofTrace {
        events: vec![ProofEvent::OriginalClause {
            id: 1,
            redundant: false,
            clause: vec![1],
            restored: false,
        }],
    };
    assert!(lrat_refute(&ground, &truncated).is_none());

    let dangling = ProofTrace {
        events: vec![
            ProofEvent::OriginalClause {
                id: 1,
                redundant: false,
                clause: vec![1],
                restored: false,
            },
            ProofEvent::DerivedClause {
                id: 2,
                redundant: false,
                witness: 0,
                clause: vec![],
                antecedents: vec![999],
            },
        ],
    };
    assert!(lrat_refute(&ground, &dangling).is_none());
}

/// The empty clause is present but forged: it is cited from a single
/// antecedent that cannot RUP-derive it.
///
/// The neighbour test above covers a trace that stops before the empty
/// clause and one that cites an antecedent it never defines. Neither is
/// this shape. Here the conclusion the solver trace rests on *is* in the
/// capture, and every antecedent resolves to a real clause, so nothing
/// upstream of the citation check notices the defect: the step is refused
/// because `[]` does not follow from `p(a)` alone. That is the shape a
/// compromised or buggy capture would take, and it is the one that would
/// otherwise be lifted into a refutation.
///
/// Read together with `a_well_cited_empty_clause_yields_a_refutation`, which
/// pins that the same ground set does reconstruct when the citation is
/// correct — without that control this assertion could hold for the wrong
/// reason.
#[test]
fn a_forged_empty_clause_cannot_yield_a_refutation() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = [
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut ground = GroundSet::new(8, &clauses, &clauses, &symbols);
    for clause in &clauses {
        assert!(ground.add(clause.clone()));
    }

    // `p(a)` abstracts to literal 1 and `~p(a)` to -1, so both originals map
    // onto real ground clauses and the derived step is well formed in every
    // respect except its citation. Resolving literal 1 with itself is not a
    // step, so `[]` cannot be reached from antecedent 1 alone.
    let forged = ProofTrace {
        events: vec![
            ProofEvent::OriginalClause {
                id: 1,
                redundant: false,
                clause: vec![1],
                restored: false,
            },
            ProofEvent::OriginalClause {
                id: 2,
                redundant: false,
                clause: vec![-1],
                restored: false,
            },
            ProofEvent::DerivedClause {
                id: 3,
                redundant: false,
                witness: 0,
                clause: vec![],
                antecedents: vec![1],
            },
        ],
    };
    assert!(
        lrat_refute(&ground, &forged).is_none(),
        "an empty clause forged from a single antecedent must be refused"
    );
}

/// Positive control for the refusal above: the same ground set, with the
/// empty clause correctly cited from both antecedents, *does* reconstruct.
///
/// `a_forged_empty_clause_cannot_yield_a_refutation` and the truncated and
/// dangling cases beside it all assert that `lrat_refute` returns `None`.
/// A reader cannot tell from those alone whether it refuses the forged
/// step or merely fails on this setup for some unrelated reason. This pins
/// the difference to the citation: the identical originals and ground set
/// reconstruct, so the refusal is about the step and not the input.
#[test]
fn a_well_cited_empty_clause_yields_a_refutation() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = [
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut ground = GroundSet::new(8, &clauses, &clauses, &symbols);
    for clause in &clauses {
        assert!(ground.add(clause.clone()));
    }

    // The same trace as the forged case with the citation corrected: the
    // empty clause follows from resolving literal 1 against -1.
    let correct = ProofTrace {
        events: vec![
            ProofEvent::OriginalClause {
                id: 1,
                redundant: false,
                clause: vec![1],
                restored: false,
            },
            ProofEvent::OriginalClause {
                id: 2,
                redundant: false,
                clause: vec![-1],
                restored: false,
            },
            ProofEvent::DerivedClause {
                id: 3,
                redundant: false,
                witness: 0,
                clause: vec![],
                antecedents: vec![1, 2],
            },
        ],
    };
    let (reconstructed, sources, empty_idx) =
        lrat_refute(&ground, &correct).expect("a correctly cited empty clause must reconstruct");
    assert!(
        reconstructed[empty_idx].is_empty(),
        "the reconstructed conclusion at the empty clause's index must be empty"
    );
    assert!(
        sources
            .iter()
            .any(|src| matches!(src, PSrc::Resolvent { .. })),
        "a refutation must be built from resolution steps, not lifted inputs"
    );
}

#[test]
fn unknown_solver_result_records_round_and_clock_origin_without_claiming() {
    let mut telemetry = EprTelemetry::default();
    record_sat_unknown(&mut telemetry, 7, true);
    assert_eq!(telemetry.rounds, 7);
    assert_eq!(telemetry.fallback, Some("sat_solver_unknown"));
    assert_eq!(telemetry.result, "fallback");

    record_sat_unknown(&mut telemetry, 8, false);
    assert_eq!(telemetry.rounds, 8);
    assert_eq!(telemetry.fallback, Some("grounding_timeout"));
    assert_eq!(telemetry.result, "fallback");
    assert!(!telemetry.proof_extracted);
    assert!(!telemetry.model_verified);
}

#[test]
fn expired_prepass_deadline_skips_solver_entry() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = [input(
        ClauseId(0),
        vec![pred(true, p, vec![Term::constant(a)])],
    )];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::ZERO,
        max_instances: 1_000,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 4,
    };

    let (result, telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(result.is_none());
    assert_eq!(telemetry.result, "fallback");
    assert_eq!(telemetry.fallback, Some("grounding_timeout"));
    assert_eq!(telemetry.solves, 0);
    assert_eq!(telemetry.solve_entries, 0);
    assert_eq!(telemetry.solve_ms, 0);
}

#[test]
fn solver_entry_telemetry_counts_a_decisive_call() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let clauses = [
        input(ClauseId(0), vec![pred(true, p, vec![Term::constant(a)])]),
        input(ClauseId(1), vec![pred(false, p, vec![Term::constant(a)])]),
    ];
    let mut id_gen = ClauseIdGen::new();
    let budget = EprBudget {
        timeout: Duration::from_secs(5),
        max_instances: 1_000,
        byte_budget: 1 << 20,
        memory_ceiling_mb: None,
        max_rounds: 4,
    };

    let (result, telemetry) =
        try_epr_ground_refutation(&clauses, &clauses, &mut id_gen, &symbols, budget);
    assert!(matches!(result, Some(SearchResult::Refutation(..))));
    assert!(telemetry.solves >= 1);
    assert!(telemetry.solve_entries >= 1);
    assert!(telemetry.solve_ms <= telemetry.elapsed_ms + 50);
}
