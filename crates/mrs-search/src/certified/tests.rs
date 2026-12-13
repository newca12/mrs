use super::*;
use mrs_core::clause::ClauseIdGen;

fn input_clause(id_gen: &mut ClauseIdGen, literals: Vec<mrs_core::clause::Literal>) -> Clause {
    Clause::new(
        id_gen.next(),
        literals,
        ClauseSource::Input {
            name: "test".into(),
            role: "axiom".into(),
        },
    )
}

/// The grounder must materialize every *distinct induced clause*.
///
/// This is the test that keeps restricted variable renaming out. The
/// tempting optimization is to enumerate only one representative per orbit
/// of the variable-renaming group, which turns `n^k` into `C(n + k - 1, k)`
/// and makes the two-constant, hundred-variable half of the EPS division
/// groundable at all. It is unsound: renaming a clause generally induces a
/// *different* clause, so an orbit holds several distinct clauses and the
/// representative is not one of the constraints the problem actually
/// imposes. A model of the reduced set then need not satisfy the original,
/// and the certifier would report `Satisfiable` with a model that the
/// independent kernel check rejects.
///
/// The clause below is the concrete case that exposed it: 4 constants, 2
/// variables, 16 distinct induced clauses, and the first-occurrence
/// restriction keeps only 10 of them.
#[test]
fn grounding_is_complete_over_distinct_induced_clauses() {
    let mut symbols = SymbolTable::new();
    let g = symbols.intern("group_element");
    let p = symbols.intern("product");
    let e = [
        symbols.intern("e_1"),
        symbols.intern("e_2"),
        symbols.intern("e_3"),
        symbols.intern("e_4"),
    ];
    let mut ids = ClauseIdGen::new();
    // ~group_element(Y) | product(X,e_4,Y) | ... | product(X,e_1,Y) | ~group_element(X)
    // (GRP123-4.004's `column_surjectivity`, the clause the audit named.)
    let mut literals = vec![mrs_core::clause::Literal::neg(Atom::pred(
        g,
        vec![Term::var(1)],
    ))];
    for constant in e {
        literals.push(mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::var(0), Term::constant(constant), Term::var(1)],
        )));
    }
    literals.push(mrs_core::clause::Literal::neg(Atom::pred(
        g,
        vec![Term::var(0)],
    )));
    let clause = input_clause(&mut ids, literals);

    let grounded = ground_with_constants(
        std::slice::from_ref(&clause),
        &e,
        &mut ids,
        10_000,
        MAX_GROUND_LITERALS,
        Instant::now() + Duration::from_secs(5),
    )
    .expect("grounding");
    assert_eq!(
        grounded.clauses.len(),
        16,
        "every assignment induces a distinct clause here, so all 16 must be present"
    );

    // And no two generated clauses coincide, so nothing is duplicated and
    // nothing is a renaming that could stand in for a missing instance.
    let mut rendered: Vec<String> = grounded
        .clauses
        .iter()
        .map(|instance| {
            let mut literals: Vec<String> = instance
                .literals
                .iter()
                .map(|literal| format!("{:?}", literal))
                .collect();
            literals.sort();
            literals.join(" | ")
        })
        .collect();
    rendered.sort();
    let total = rendered.len();
    rendered.dedup();
    assert_eq!(rendered.len(), total, "no duplicate instances");
}

/// Two instances of the *same* clause that induce the same ground clause
/// are interchangeable; two that differ are not. Pinned because the
/// difference is the whole argument: a grounder that treats "renaming of"
/// as "duplicate of" is unsound for satisfiability, and this is the
/// predicate that says what the difference is.
#[test]
fn instance_equality_is_clause_equality_not_renaming() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut ids = ClauseIdGen::new();
    // p(X) | p(Y): symmetric in X and Y, so the two orders coincide.
    let symmetric = input_clause(
        &mut ids,
        vec![
            mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::var(0)])),
            mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::var(1)])),
        ],
    );
    // p(X,Y): swapping the arguments changes the clause.
    let asymmetric = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::var(0), Term::var(1)],
        ))],
    );
    let mut forward = Substitution::new();
    forward.bind(mrs_core::term::VarId::from(0u32), Term::constant(a));
    forward.bind(mrs_core::term::VarId::from(1u32), Term::constant(b));
    let mut swapped = Substitution::new();
    swapped.bind(mrs_core::term::VarId::from(0u32), Term::constant(b));
    swapped.bind(mrs_core::term::VarId::from(1u32), Term::constant(a));
    assert!(instances_induce_same_clause(&forward, &swapped, &symmetric));
    assert!(!instances_induce_same_clause(
        &forward,
        &swapped,
        &asymmetric
    ));
}

#[test]
fn certifies_empty_residual_theory_with_explicit_nonempty_model() {
    let report = certify_ground_ordered_resolution(
        &[],
        &[],
        &SymbolTable::new(),
        &TermOrdering::KBO,
        &mut ClauseIdGen::new(),
        CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .unwrap();
    let SearchResult::Saturated(witness) = report.result else {
        panic!("expected a model")
    };
    let model = witness
        .model()
        .expect("empty theories still need explicit model data");
    assert_eq!(model.domain_size, 1);
    assert_eq!(model.digest, model.compute_digest());
}

#[test]
fn empty_residual_theory_does_not_emit_an_incomplete_model_for_symbols() {
    let mut symbols = SymbolTable::new();
    symbols.intern("p");
    symbols.intern("a");
    let report = certify_ground_ordered_resolution(
        &[],
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ClauseIdGen::new(),
        CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .unwrap();
    let SearchResult::Saturated(witness) = report.result else {
        panic!("expected a saturation witness")
    };
    assert!(witness.model().is_none());
}

#[test]
fn certifies_ground_satisfiable_ordered_closure() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                q,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite ground SAT closure should certify");
    // The SAT tier decides a satisfiable grounding before the closure is
    // attempted, so the witness is SAT-backed rather than a closure
    // saturation. The *verdict* is what matters and is unchanged; the
    // route is documented here so a future reordering shows up as a test
    // failure rather than as a silent coverage change.
    assert!(matches!(
        report.result,
        SearchResult::Saturated(witness)
            if witness.reason() == crate::SaturationReason::SatBackedGrounding
    ));
    assert_eq!(report.tier, CertifiedTier::Two);
}

#[test]
fn certifies_ground_refutation_with_ordered_resolution() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite ground UNSAT closure should certify");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
}

#[test]
fn certifies_variable_epr_refutation_after_finite_grounding() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::var(0)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite EPR grounding should certify the refutation");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
}

#[test]
fn accepts_variables_and_ground_equality_but_rejects_functions() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let variable_clause = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::var(0)],
        ))],
    );
    assert!(
        certify_ground_ordered_resolution(
            &[variable_clause],
            &[],
            &symbols,
            &TermOrdering::KBO,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            }
        )
        .is_ok()
    );

    let equality_clause = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::Eq(
            Term::constant(a),
            Term::constant(a),
        ))],
    );
    // Ground equality is now inside the certified fragment (congruence
    // expansion + union-find normalization); a reflexive unit normalizes
    // away and the remaining empty set saturates.
    assert!(
        certify_ground_ordered_resolution(
            &[equality_clause],
            &[],
            &symbols,
            &TermOrdering::KBO,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            }
        )
        .is_ok()
    );

    let f = symbols.intern("f");
    let function_clause = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::app(f, vec![Term::constant(a)])],
        ))],
    );
    assert!(matches!(
        certify_ground_ordered_resolution(
            &[function_clause],
            &[],
            &symbols,
            &TermOrdering::KBO,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            }
        ),
        Err(CertificationFailure::Unsupported(
            "function terms are outside the certified EPR fragment"
        ))
    ));
}

#[test]
fn certifies_ground_satisfiable_ordered_closure_lpo() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                q,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::LPO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite ground SAT closure should certify under LPO");
    assert!(matches!(
        report.result,
        SearchResult::Saturated(witness)
            if witness.reason() == crate::SaturationReason::SatBackedGrounding
    ));
}

#[test]
fn certifies_ground_refutation_lpo() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::LPO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite ground UNSAT closure should certify under LPO");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
}

#[test]
fn certifies_variable_epr_refutation_lpo_after_finite_grounding() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::var(0)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::LPO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("finite EPR grounding should certify the refutation under LPO");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
}

#[test]
fn lpo_ignores_weights_while_kbo_requires_them() {
    use mrs_calculus::ordering::SymbolConfig;
    use std::sync::Arc;

    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    // An *unsatisfiable* set, so the answer has to come from the ordered
    // closure. That is where ordering validation has to bind: a
    // satisfiable grounding is now decided by the SAT tier from a
    // model that is re-checked against the problem independently of any
    // ordering, so it is legitimately independent of the ordering. The
    // refutation direction has no such escape, which is exactly why this
    // test must use one.
    let unsat = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    // Distinct precedences, zero weights: valid for LPO, invalid for KBO.
    let config = Arc::new(SymbolConfig {
        precedence: vec![10, 20, 30],
        weights: vec![0, 0, 0],
        w0: 0,
    });
    let lpo = TermOrdering::CustomLPO(config.clone());
    let report = certify_ground_ordered_resolution(
        &unsat,
        &[],
        &symbols,
        &lpo,
        &mut ids.clone(),
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(5),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("LPO must not require positive weights");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
    // The same input under a KBO with zero weights, which is not a valid
    // KBO. The invariant here is not "refuse" but "never certify a
    // *saturation*": the ordered closure has no business claiming a
    // complete set under an ordering it could not validate. It may still
    // answer, because the SAT tier re-checks its own model — or, for an
    // unsatisfiable input, its FRAT chain — against the problem
    // independently of any ordering, and that answer is verified either
    // way.
    let kbo = TermOrdering::CustomKBO(config);
    match certify_ground_ordered_resolution(
        &unsat,
        &[],
        &symbols,
        &kbo,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(5),
            workers: 1,
            memory_mb: None,
        },
    ) {
        Err(CertificationFailure::Unsupported(_)) => {}
        Ok(report) => assert!(
            !matches!(report.result, SearchResult::Saturated(_)),
            "an ordering the closure cannot validate must not certify a saturation"
        ),
        Err(other) => panic!("unexpected failure shape: {other:?}"),
    }
}

#[test]
fn rejects_ac_ordering_and_non_kbo_lpo_orderings() {
    use mrs_calculus::ordering::SymbolConfig;
    use std::sync::Arc;

    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    // Unsatisfiable, so the answer has to come from a tier rather than
    // from the satisfiable shortcut. AC and a bare custom ordering are
    // outside the *ordered closure's* fragment, so the closure must refuse
    // them; a tier that verifies its own answer independently of any
    // ordering may still answer, but never with a saturation claim.
    let unsat = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    let config = Arc::new(SymbolConfig::default());
    let ac_symbols: Arc<HashSet<mrs_core::SymbolId>> = Arc::new(HashSet::default());
    let ac = TermOrdering::CustomACKBO(config, ac_symbols);
    match certify_ground_ordered_resolution(
        &unsat,
        &[],
        &symbols,
        &ac,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(5),
            workers: 1,
            memory_mb: None,
        },
    ) {
        Err(CertificationFailure::Unsupported(_)) => {}
        Ok(report) => assert!(
            !matches!(report.result, SearchResult::Saturated(_)),
            "AC is outside the certified fragment and must not certify a saturation"
        ),
        Err(other) => panic!("unexpected failure shape: {other:?}"),
    }
}

#[test]
fn saturation_is_epr_with_equality_only() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let f = symbols.intern("f");
    let mut ids = ClauseIdGen::new();
    let epr = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::constant(a)],
        ))],
    );
    assert!(is_epr_with_equality_input(std::slice::from_ref(&epr)));

    // Ground and variable equalities are fragment members now.
    let ground_eq = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::Eq(
            Term::constant(a),
            Term::constant(b),
        ))],
    );
    assert!(is_epr_with_equality_input(std::slice::from_ref(&ground_eq)));
    let var_eq = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::Eq(
            Term::var(0),
            Term::constant(a),
        ))],
    );
    assert!(is_epr_with_equality_input(std::slice::from_ref(&var_eq)));

    // Function terms (inside predicates or equalities), formula
    // steps, and AVATAR clauses stay outside the fragment.
    let function = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::app(f, vec![Term::constant(a)])],
        ))],
    );
    assert!(!is_epr_with_equality_input(std::slice::from_ref(&function)));
    let function_eq = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::Eq(
            Term::app(f, vec![Term::constant(a)]),
            Term::constant(b),
        ))],
    );
    assert!(!is_epr_with_equality_input(std::slice::from_ref(
        &function_eq
    )));
    assert!(!is_epr_with_equality_input(&[]));
    let formula = Clause::new_formula_step(
        ids.next(),
        mrs_core::Formula::True,
        ClauseSource::Input {
            name: "test".into(),
            role: "axiom".into(),
        },
    );
    assert!(!is_epr_with_equality_input(std::slice::from_ref(&formula)));
    let avatar = Clause::new_avatar(
        ids.next(),
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::constant(a)],
        ))],
        ClauseSource::Input {
            name: "test".into(),
            role: "axiom".into(),
        },
        vec![1],
    );
    assert!(!is_epr_with_equality_input(std::slice::from_ref(&avatar)));

    // A pure unit-equality problem certifies saturation (Tier 1).
    let report = certify_ground_ordered_resolution(
        std::slice::from_ref(&ground_eq),
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(1),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("equality SAT must certify");
    assert!(matches!(report.result, SearchResult::Saturated(_)));

    // Mixed predicate/equality inputs are now decidable, and the reason is
    // that the ground equality literals never reach a tier unresolved:
    // `expand_equality` resolves the unit equation's classes and the
    // unique-name pass resolves everything else, so the SAT tier sees a
    // predicate-only set. What matters for soundness is that the emitted
    // model agrees with those decisions — it must interpret the merged
    // constants as one element, or it would assert `a != b` for a clause
    // set containing `a = b`. `certified_sat` covers that reading; here we
    // pin the routing decision that makes it reachable.
    let report = certify_ground_ordered_resolution(
        &[epr.clone(), ground_eq.clone()],
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(5),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("a mixed predicate/unit-equality set is decidable");
    assert!(matches!(report.result, SearchResult::Saturated(_)));
    if let SearchResult::Saturated(witness) = &report.result {
        let model = witness
            .model()
            .expect("a model certificate is what makes the answer checkable");
        assert_eq!(
            model.constants["a"], model.constants["b"],
            "the certificate must interpret the merged constants as one element"
        );
    }

    // A function term is still outside the fragment on every path.
    let with_function = vec![
        epr.clone(),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::Eq(
                Term::app(f, vec![Term::constant(a)]),
                Term::constant(b),
            ))],
        ),
    ];
    assert!(matches!(
        certify_ground_ordered_resolution(
            &with_function,
            &[],
            &symbols,
            &TermOrdering::KBO,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            }
        ),
        Err(CertificationFailure::Unsupported(_))
    ));
}

/// A unit disequality contradicting its own class refutes immediately
/// through the fast path, with TSTP ancestry (no closure needed).
#[test]
fn equality_contradiction_refutes_fast() {
    let mut symbols = SymbolTable::new();
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::Eq(
                Term::constant(a),
                Term::constant(b),
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::Eq(
                Term::constant(a),
                Term::constant(b),
            ))],
        ),
    ];
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let report = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(5),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("unit contradiction must certify");
        assert!(
            matches!(report.result, SearchResult::Refutation(..)),
            "equality contradiction must refute under {ordering:?}"
        );
    }
}

/// Non-unit positive equalities are outside the certified equality
/// fragment. Without predicate-congruence support, accepting this input
/// would permit a false saturation, so certification must fail closed.
/// An oversized grounding must be refused *before* it is built.
///
/// The observable is the id generator: only `instantiate_clause` draws from
/// it, so a refusal that leaves it untouched is a refusal that materialized
/// nothing. This is the property that matters on a memory-limited host —
/// checking the budget after building most of the set means the peak was
/// already paid by the time the run discovers it cannot finish, and
/// `EPS/HWV042-2` did exactly that at 20.8 GB on a 13.3 GB allowance before
/// reporting `GaveUp` about a set it should never have started.
#[test]
fn grounding_refuses_before_materializing_anything() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let constants: Vec<_> = (0..40)
        .map(|i| symbols.intern(&format!("pre_c{i}")))
        .collect();
    let mut ids = ClauseIdGen::new();
    let clause = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![Term::var(0), Term::var(1), Term::var(2)],
        ))],
    );
    // 40^3 = 64 000 instances, 192 000 literals: over a 1000-literal cap and
    // comfortably under the instance cap, so only the literal bound can fire.
    let mut fresh = ClauseIdGen::new();
    let result = ground_with_constants(
        std::slice::from_ref(&clause),
        &constants,
        &mut fresh,
        10_000_000,
        1_000,
        Instant::now() + Duration::from_secs(30),
    );
    assert!(
        matches!(result, Err(CertificationFailure::Limit(_))),
        "an oversized grounding must fail closed as a Limit"
    );
    assert_eq!(
        fresh.next().0,
        0,
        "a refusal must not have materialized anything, so no clause id was drawn"
    );

    // With the literal bound raised the same input grounds, which is what
    // makes the test above about the cap rather than about the input.
    let mut fresh = ClauseIdGen::new();
    let grounded = ground_with_constants(
        std::slice::from_ref(&clause),
        &constants,
        &mut fresh,
        10_000_000,
        10_000_000,
        Instant::now() + Duration::from_secs(30),
    )
    .expect("a grounding inside the literal cap must succeed");
    assert_eq!(grounded.clauses.len(), 40 * 40 * 40);
}

#[test]
fn ground_clauses_are_included_in_both_preflight_caps() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("ground_cap_p");
    let q = symbols.intern("ground_cap_q");
    let a = symbols.intern("ground_cap_a");
    let mut source_ids = ClauseIdGen::new();
    let clause = input_clause(
        &mut source_ids,
        vec![
            mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
            mrs_core::clause::Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
        ],
    );
    let mut ids = ClauseIdGen::new();

    let by_instances = ground_with_constants(
        std::slice::from_ref(&clause),
        &[a],
        &mut ids,
        0,
        10,
        Instant::now() + Duration::from_secs(1),
    );
    assert!(matches!(by_instances, Err(CertificationFailure::Limit(_))));
    assert_eq!(ids.next().0, 0, "preflight refusal must not consume ids");

    let mut ids = ClauseIdGen::new();
    let by_literals = ground_with_constants(
        std::slice::from_ref(&clause),
        &[a],
        &mut ids,
        1,
        1,
        Instant::now() + Duration::from_secs(1),
    );
    assert!(matches!(by_literals, Err(CertificationFailure::Limit(_))));
    assert_eq!(ids.next().0, 0, "preflight refusal must not consume ids");
}

/// The grounding budget the certifier enforces is derived from the memory
/// allowance, and a lower allowance has to produce a lower budget — that is
/// the whole point of it. Pinned here because the derivation is three lines
/// of arithmetic with no test otherwise, and because getting it backwards
/// would silently disable the bound on exactly the hosts that need it.
#[test]
fn grounding_literal_budget_tracks_the_memory_allowance() {
    // A 128 GB allowance may afford more literals than a 1 GB one, and both
    // are capped by the static ceiling.
    let one_gb = 1024u64;
    let plenty = one_gb.saturating_mul(1024 * 1024) / GROUND_BYTES_PER_LITERAL;
    let tiny = 256u64;
    let scarce = tiny.saturating_mul(1024 * 1024) / GROUND_BYTES_PER_LITERAL;
    assert!(
        plenty > scarce,
        "a larger allowance must afford more literals"
    );
    assert!(
        scarce < MAX_GROUND_LITERALS as u64,
        "a small allowance must be below the static ceiling, or the scaling is inert"
    );
    // The static ceiling is what binds on a competition-shaped host, and the
    // threshold is derivable: `MAX_GROUND_LITERALS * bytes/literal`.
    let ceiling_bytes = (MAX_GROUND_LITERALS as u64).saturating_mul(GROUND_BYTES_PER_LITERAL);
    assert_eq!(
        ceiling_bytes, 23_040_000_000,
        "the static ceiling is 60M literals at 384 B each; if this moves, the \
             smallest allowance that reaches the ceiling moves with it and the \
             assertion below needs restating"
    );
    // An allowance comfortably past that reaches the ceiling, and the
    // budget is the ceiling rather than the raw affordable figure.
    let competition = 64u64 * 1024;
    let affordable = competition * 1024 * 1024 / GROUND_BYTES_PER_LITERAL;
    assert!(
        affordable > MAX_GROUND_LITERALS as u64,
        "a 64 GB allowance should afford more than the static ceiling"
    );
    assert_eq!(
        MAX_GROUND_LITERALS.min(affordable as usize),
        MAX_GROUND_LITERALS,
        "so the enforced budget is the static ceiling"
    );
}

/// This fixture (unsatisfiable only through equality transitivity:
/// `a = b`, `b = c`, `a != c`) still certifies nothing, but by a different
/// route than before: the Tier-2 congruence encoding proves it UNSAT with
/// no emit­table ancestry (`Tier2Unsat`), Tier-1's closure saturates
/// propositionally over the equality atoms, and Tier-1's saturation
/// fragment check refuses mixed inputs — so the run ends `Unsupported`,
/// never a false saturation. The 2026-09 unique-name relaxation this
/// replaces was unsound for satisfiability verdicts (it flipped
/// `EPS/HWV042-1` off a `Satisfiable` reference); the congruence encoding
/// makes no unique-name assumption. Satisfiable non-unit-equality inputs
/// are certified by Tier 2 — see
/// `tier2_congruence_certifies_models_for_conditional_equalities`.
#[test]
fn non_unit_positive_equality_stays_outside_the_fragment() {
    let mut symbols = SymbolTable::new();
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let c = symbols.intern("c");
    let mut ids = ClauseIdGen::new();
    let eq = |positive: bool, l: SymbolId, r: SymbolId| {
        if positive {
            mrs_core::clause::Literal::pos(Atom::Eq(Term::constant(l), Term::constant(r)))
        } else {
            mrs_core::clause::Literal::neg(Atom::Eq(Term::constant(l), Term::constant(r)))
        }
    };
    let pred = |positive: bool, sym: SymbolId, constant: SymbolId| {
        if positive {
            mrs_core::clause::Literal::pos(Atom::pred(sym, vec![Term::constant(constant)]))
        } else {
            mrs_core::clause::Literal::neg(Atom::pred(sym, vec![Term::constant(constant)]))
        }
    };
    // `~q(a) | a = b` is ground, both sides are constants, and the
    // unique-name pass would decide the equality literal. The closure
    // cannot supply the congruence axioms the reasoning would need, so
    // the input is refused rather than decided.
    let clauses = vec![
        input_clause(&mut ids, vec![pred(false, q, a), eq(true, a, b)]),
        input_clause(&mut ids, vec![pred(false, q, b), eq(true, b, c)]),
        input_clause(&mut ids, vec![pred(true, q, a)]),
        input_clause(&mut ids, vec![pred(true, q, b)]),
        input_clause(&mut ids, vec![eq(false, a, c)]),
    ];
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let result = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(10),
                workers: 1,
                memory_mb: None,
            },
        );
        assert!(
            matches!(result, Err(CertificationFailure::Unsupported(_))),
            "a non-unit positive equality must stay outside the fragment under {ordering:?}"
        );
    }
}

/// Tier-2 congruence certification: conditional equalities that force the
/// solver to *identify* two constants, and conditional disequalities that
/// force it to *distinguish* them, both produce kernel-validated models.
/// Neither outcome is reachable through Tier 1 (its saturation fragment
/// check refuses mixed inputs) — this is the ablation delta of the
/// congruence encoding over the previous guard. A tampered certificate
/// (identification removed) is rejected by the kernel validator, pinning
/// zero invalid models.
#[test]
fn tier2_congruence_certifies_models_for_conditional_equalities() {
    use mrs_proof_kernel::ModelVerdict;
    use mrs_proof_kernel::model::ModelEvaluation as _;

    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let s = symbols.intern("s");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let eq_lit = |positive: bool, l: SymbolId, r: SymbolId| {
        if positive {
            mrs_core::clause::Literal::pos(Atom::Eq(Term::constant(l), Term::constant(r)))
        } else {
            mrs_core::clause::Literal::neg(Atom::Eq(Term::constant(l), Term::constant(r)))
        }
    };
    let pred_lit = |positive: bool, sym: SymbolId, constant: Option<SymbolId>| {
        let atom = match constant {
            Some(c) => Atom::pred(sym, vec![Term::constant(c)]),
            None => Atom::pred(sym, vec![]),
        };
        if positive {
            mrs_core::clause::Literal::pos(atom)
        } else {
            mrs_core::clause::Literal::neg(atom)
        }
    };
    let certify = |clauses: &[mrs_core::clause::Clause]| {
        let mut ids = ClauseIdGen::new();
        // Re-id the fixture clauses so extracted ancestry cannot collide.
        let clauses: Vec<_> = clauses
            .iter()
            .map(|clause| {
                let mut clause = clause.clone();
                clause.id = ids.next();
                clause
            })
            .collect();
        certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &TermOrdering::KBO,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(10),
                workers: 1,
                memory_mb: None,
            },
        )
    };
    let model_of = |report: &crate::certified::CertifiedGroundReport| match &report.result {
        SearchResult::Saturated(witness) => {
            assert_eq!(report.tier, crate::certified::CertifiedTier::Two);
            witness
                .model()
                .expect("Tier-2 saturation must carry a model certificate")
                .clone()
        }
        other => panic!("expected Tier-2 saturation, got {other:?}"),
    };

    // Identification: [a = b | s], [~s], [p(a)] is satisfiable only with
    // a and b denoting the same element (s is false, so a = b must hold).
    let mut ids = ClauseIdGen::new();
    let identify = vec![
        input_clause(&mut ids, vec![eq_lit(true, a, b), pred_lit(true, s, None)]),
        input_clause(&mut ids, vec![pred_lit(false, s, None)]),
        input_clause(&mut ids, vec![pred_lit(true, p, Some(a))]),
    ];
    let report = certify(&identify).expect("identification case certifies");
    let mut model = model_of(&report);
    assert_eq!(
        model.constants.get("a"),
        model.constants.get("b"),
        "the model must identify a and b: {:?}",
        model.constants
    );
    let problem =
        mrs_tptp::parse_tptp("fof(c1,axiom,a = b | s).\nfof(c2,axiom,~s).\nfof(c3,axiom,p(a)).\n")
            .unwrap();
    assert!(
        matches!(
            model.validate(&problem, Some("Satisfiable")),
            ModelVerdict::Certified { .. }
        ),
        "kernel must validate the identification model"
    );
    // Zero invalid models: splitting the identified constants (and
    // recomputing the digest so only semantics speaks) is rejected.
    let a_elem = model.constants["a"];
    let own = (0..model.domain_size)
        .find(|index| *index != a_elem)
        .expect("domain has an element distinct from a's");
    model.constants.insert("b".to_string(), own);
    model.digest = String::new();
    model.digest = model.compute_digest();
    assert!(
        !matches!(
            model.validate(&problem, Some("Satisfiable")),
            ModelVerdict::Certified { .. }
        ),
        "the split-constants tamper must not validate"
    );

    // Distinction (the HWV042 shape): [p(a)], [~p(b)], [a != b | p(b)] is
    // satisfiable with a and b distinct — the UNA relaxation decided the
    // equality literal by name and could flip exactly this shape.
    let mut ids = ClauseIdGen::new();
    let distinguish = vec![
        input_clause(&mut ids, vec![pred_lit(true, p, Some(a))]),
        input_clause(&mut ids, vec![pred_lit(false, p, Some(b))]),
        input_clause(
            &mut ids,
            vec![eq_lit(false, a, b), pred_lit(true, p, Some(b))],
        ),
    ];
    let report = certify(&distinguish).expect("distinction case certifies");
    let model = model_of(&report);
    assert_ne!(
        model.constants.get("a"),
        model.constants.get("b"),
        "the model must distinguish a and b: {:?}",
        model.constants
    );
    let problem = mrs_tptp::parse_tptp(
        "fof(c1,axiom,p(a)).\nfof(c2,axiom,~p(b)).\nfof(c3,axiom,a != b | p(b)).\n",
    )
    .unwrap();
    assert!(
        matches!(
            model.validate(&problem, Some("Satisfiable")),
            ModelVerdict::Certified { .. }
        ),
        "kernel must validate the distinction model"
    );
}

#[test]
fn unit_equality_normalizes_predicate_arguments() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut ids = ClauseIdGen::new();
    let clauses = vec![
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::Eq(
                Term::constant(a),
                Term::constant(b),
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                p,
                vec![Term::constant(a)],
            ))],
        ),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                p,
                vec![Term::constant(b)],
            ))],
        ),
    ];
    assert!(matches!(
                certify_ground_ordered_resolution(
                    &clauses,
                    &[],
                    &symbols,
                    &TermOrdering::KBO,
                    &mut ids,
                    crate::certified::CertifyBudget {
                        time_limit: Duration::from_secs(1),
                        workers: 1,
                        memory_mb: None,
                    })
    ,
                Ok(report) if matches!(report.result, SearchResult::Refutation(..))
            ));
}

/// Regression canary for the historical false-`Satisfiable` shape
/// (SYN861/862/866): an unsatisfiable clause set containing an
/// all-positive clause must REFUTE under ordered resolution, never
/// saturate — under both certified orderings.
#[test]
fn all_positive_epr_unsat_refutes_under_kbo_and_lpo() {
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut symbols = SymbolTable::new();
        let p = symbols.intern("p");
        let q = symbols.intern("q");
        let a = symbols.intern("a");
        let mut ids = ClauseIdGen::new();
        // p(a) | q(a) , ~p(a) , ~q(a) — unsatisfiable.
        let clauses = vec![
            input_clause(
                &mut ids,
                vec![
                    mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                    mrs_core::clause::Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
            input_clause(
                &mut ids,
                vec![mrs_core::clause::Literal::neg(Atom::pred(
                    p,
                    vec![Term::constant(a)],
                ))],
            ),
            input_clause(
                &mut ids,
                vec![mrs_core::clause::Literal::neg(Atom::pred(
                    q,
                    vec![Term::constant(a)],
                ))],
            ),
        ];
        let report = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("all-positive UNSAT EPR must certify");
        assert!(
            matches!(report.result, SearchResult::Refutation(..)),
            "all-positive UNSAT EPR must refute under {ordering:?}, got {:?}",
            report.result
        );
    }
}

/// The transitivity check was reduced from a cubic triple loop to rank
/// agreement, so the property to pin is that the cheap version is not
/// *weaker*. A strictly total comparison whose rank order it disagrees with
/// must still be refused, and so must a comparison that is not a strict
/// total order in the first place.
///
/// Both refusals are load-bearing: a non-transitive ordering makes
/// "maximal literal" ill-defined, and the ordered-closure agreement check
/// would then be comparing two arbitrary saturation orders.
#[test]
fn ground_order_validation_refuses_non_total_and_non_transitive_orderings() {
    use mrs_calculus::ordering::SymbolConfig;
    use std::sync::Arc;

    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let mut ids = ClauseIdGen::new();
    let atoms = vec![
        Atom::pred(p, vec![Term::constant(a)]),
        Atom::pred(p, vec![Term::constant(b)]),
    ];
    let far = Instant::now() + Duration::from_secs(10);

    // A comparison that never separates the two atoms is not a strict total
    // order, and the first pass must say so.
    let tied = Arc::new(SymbolConfig {
        precedence: vec![10, 10, 10],
        weights: vec![0, 0, 0],
        w0: 0,
    });
    assert!(matches!(
        validate_ground_order(&TermOrdering::CustomLPO(tied), &atoms, far),
        Err(CertificationFailure::Unsupported(_))
    ));

    // A total order passes: the rank check must not reject a real one.
    let ordered = Arc::new(SymbolConfig {
        precedence: vec![10, 20, 30],
        weights: vec![0, 0, 0],
        w0: 0,
    });
    assert!(validate_ground_order(&TermOrdering::CustomLPO(ordered.clone()), &atoms, far).is_ok());
    let kbo = Arc::new(SymbolConfig {
        precedence: vec![10, 20, 30],
        weights: vec![1, 1, 1],
        w0: 1,
    });
    assert!(validate_ground_order(&TermOrdering::CustomKBO(kbo), &atoms, far).is_ok());

    // An already-expired deadline must produce a `Limit`, not a silent
    // quadratic scan: this is the check that was missing.
    assert!(matches!(
        validate_ground_order(
            &TermOrdering::CustomLPO(ordered),
            &atoms,
            Instant::now() - Duration::from_secs(1)
        ),
        Err(CertificationFailure::Limit(_))
    ));
    let _ = (&mut ids, b);
}

/// A wide-arity grounding must fail closed *inside its budget*.
///
/// Three separate unbounded steps used to sit between the budget and the
/// result, all found on HWV053-1 (1408 clauses, 86-ary atoms) where a 30 s
/// budget took 165 s and a 120 s one was killed at 240 s with an 81 GB
/// footprint and no SZS status at all:
///
/// 1. `validate_ground_order`'s transitivity check was a cubic triple loop
///    over the atoms with no deadline. Replaced by rank agreement, which
///    proves transitivity in O(n^2) and, being quadratic with a deadline
///    check, is bounded.
/// 2. The wave's cap counted *clauses*, so a wave could hold 40k
///    171-literal resolvents before anything looked. Now counts literals.
/// 3. The merge that folds a finished wave into the index — the most
///    expensive step in the tier, proportional to literals times arity —
///    had neither a cap nor a deadline check.
///
/// The test asserts the property, not the arithmetic: a budget of one
/// second must be reported as roughly one second, and the refusal must be a
/// `Limit` rather than a panic or a silence.
#[test]
fn wide_arity_grounding_fails_closed_inside_its_budget() {
    let mut symbols = SymbolTable::new();
    let mut ids = ClauseIdGen::new();
    // 60 clauses over 40 clauses of the domain each, every atom of arity
    // 30. The grounding stays small (one constant per clause) while the
    // resolvents are wide enough that a clause-count cap cannot see them.
    let constants: Vec<_> = (0..40)
        .map(|i| symbols.intern(&format!("wide_c{i}")))
        .collect();
    let mut clauses = Vec::new();
    for (index, constant) in constants.iter().enumerate() {
        let predicate = symbols.intern(&format!("wide_p{index}"));
        let mut args: Vec<Term> = (0..30)
            .map(|j| Term::var(u32::try_from(j).unwrap()))
            .collect();
        args[29] = Term::constant(*constant);
        clauses.push(input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(predicate, args))],
        ));
    }
    let budget = Duration::from_millis(1200);
    let started = Instant::now();
    let result = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: budget,
            workers: 1,
            memory_mb: None,
        },
    );
    let elapsed = started.elapsed();
    assert!(
        matches!(result, Err(CertificationFailure::Limit(_))),
        "a wide-arity grounding must fail closed as a Limit, got {:?}",
        result.map(|report| report.tier)
    );
    // Generous, because the point is that the budget is not *ignored*:
    // a scheduling hiccup should not fail the test, a 100x overrun should.
    assert!(
        elapsed < budget * 10,
        "a {budget:?} budget took {elapsed:?}; a step is not honouring the deadline"
    );
}

/// Resource canary: a finite EPR grounding that exceeds the instance
/// budget must fail closed with `Limit`, never with a saturation claim.
#[test]
fn grounding_blowup_fails_closed_with_limit() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let mut ids = ClauseIdGen::new();
    // Twelve distinct constants plus one 6-variable clause:
    // 12^6 = 2_985_984 instances exceeds TIER2_MAX_GROUND_INSTANCES.
    let mut clauses = Vec::new();
    for i in 0..12 {
        let c = symbols.intern(&format!("blowup_c{i}"));
        clauses.push(input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::pos(Atom::pred(
                q,
                vec![Term::constant(c)],
            ))],
        ));
    }
    clauses.push(input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            p,
            vec![
                Term::var(0),
                Term::var(1),
                Term::var(2),
                Term::var(3),
                Term::var(4),
                Term::var(5),
            ],
        ))],
    ));
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let result = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(1),
                workers: 1,
                memory_mb: None,
            },
        );
        // Full grounding is refused (2.98M > Tier-2 cap); Tier-3 subset
        // tries find only all-positive saturations and exhaust. Either
        // Limit fails closed — never a saturation claim.
        assert!(
            matches!(result, Err(CertificationFailure::Limit(_))),
            "grounding blowup must fail closed with Limit under {ordering:?}"
        );
    }
}

/// Tier 3 finds a small unsatisfiable core: p(a) / ~p(a) hide among
/// junk whose full grounding (10^8) is refused, but the {a} singleton
/// grounds trivially and Tier 1 refutes with agreement.
#[test]
fn tier3_finds_small_unsatisfiable_core() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let big = symbols.intern("big");
    let a = symbols.intern("core_a");
    let mut ids = ClauseIdGen::new();
    let mut clauses = vec![ground_pos(&mut ids, p, a), ground_neg(&mut ids, p, a)];
    for i in 0..10 {
        let c = symbols.intern(&format!("junk_c{i}"));
        clauses.push(ground_pos(&mut ids, q, c));
    }
    // One wide junk clause (a separate predicate keeps arities
    // consistent) forces the full grounding refusal.
    //
    // The width has to exceed what restricted variable renaming can
    // absorb: renaming reduces `n^k` to `C(n + k - 1, k)`, which over the
    // 13 constants here is only ~126k instances at 8 variables, so an
    // 8-variable clause is groundable and would never reach Tier 3. 40
    // variables gives `C(52, 40)`, far past the cap, and no renaming can
    // bring it back.
    clauses.push(input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            big,
            (0..40).map(Term::var).collect(),
        ))],
    ));
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let report = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(5),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("small core must certify");
        assert!(
            matches!(report.result, SearchResult::Refutation(..)),
            "Tier 3 must refute via the small core under {ordering:?}"
        );
        assert_eq!(report.tier, CertifiedTier::Three);
    }
}

/// Tier 3 never certifies satisfiability: an all-positive problem whose
/// full grounding is refused saturates every subset and exhausts.
#[test]
fn tier3_never_claims_saturation_from_subsets() {
    let mut symbols = SymbolTable::new();
    let r = symbols.intern("r");
    let mut ids = ClauseIdGen::new();
    // r(X1..X6) over 20 occurring constants: 64M instances, refused in
    // full. Every subset grounding is all-positive, hence saturating —
    // which must never become a saturation claim.
    let mut clauses = Vec::new();
    for i in 0..20 {
        let c = symbols.intern(&format!("sat_c{i}"));
        clauses.push(ground_pos(&mut ids, r, c));
    }
    clauses.push(input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            r,
            vec![
                Term::var(0),
                Term::var(1),
                Term::var(2),
                Term::var(3),
                Term::var(4),
                Term::var(5),
            ],
        ))],
    ));
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let result = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(5),
                workers: 1,
                memory_mb: None,
            },
        );
        assert!(
            !matches!(
                result,
                Ok(ref report) if matches!(
                    report.result,
                    SearchResult::Saturated(_)
                )
            ),
            "Tier 3 must never saturate from subsets under {ordering:?}"
        );
    }
}

/// Tier 3 respects a zero budget: it fails closed immediately instead of
/// enumerating subsets without time.
#[test]
fn tier3_zero_budget_fails_closed_fast() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let big = symbols.intern("big");
    let mut ids = ClauseIdGen::new();
    let mut clauses = vec![
        ground_pos(&mut ids, p, symbols.intern("z_a")),
        ground_neg(&mut ids, p, symbols.intern("z_a")),
    ];
    for i in 0..10 {
        let c = symbols.intern(&format!("z_c{i}"));
        clauses.push(ground_pos(&mut ids, q, c));
    }
    clauses.push(input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            big,
            vec![
                Term::var(0),
                Term::var(1),
                Term::var(2),
                Term::var(3),
                Term::var(4),
                Term::var(5),
                Term::var(6),
                Term::var(7),
            ],
        ))],
    ));
    let start = Instant::now();
    let result = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::ZERO,
            workers: 1,
            memory_mb: None,
        },
    );
    assert!(result.is_err(), "zero budget must fail closed");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "zero budget must not enumerate subsets"
    );
}

/// Goal bias: constants from distance-0 (negated-conjecture) clauses
/// sort before frequent non-goal constants.
#[test]
fn bias_order_puts_goal_constants_first() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let goal_c = symbols.intern("goal_c");
    let freq_c = symbols.intern("freq_c");
    let rare_c = symbols.intern("rare_c");
    let mut ids = ClauseIdGen::new();
    let mut goal_clause = ground_pos(&mut ids, p, goal_c);
    goal_clause.distance = 0;
    let clauses = vec![
        goal_clause,
        ground_pos(&mut ids, p, freq_c),
        ground_pos(&mut ids, p, freq_c),
        ground_pos(&mut ids, p, freq_c),
        ground_pos(&mut ids, p, rare_c),
    ];
    let constants = vec![freq_c, goal_c, rare_c];
    let biased = bias_order_constants(&clauses, &constants);
    assert_eq!(biased.first(), Some(&goal_c));
    assert_eq!(biased.get(1), Some(&freq_c));
    assert_eq!(biased.get(2), Some(&rare_c));
}

/// Tier-2-UNSAT routes into Tier 3 and refutes: ~4100 ground units
/// exceed the Tier-1 atom cap (landing in Tier-2 range with few
/// instances), the solver proves UNSAT without a proof, and Tier 3
/// finds the TSTP refutation — vocabulary restriction drops the 4100
/// off-core units from the {a} subset, leaving just the core pair.
#[test]
fn tier2_unsat_falls_through_to_tier3_refutation() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let a = symbols.intern("core2_a");
    let mut ids = ClauseIdGen::new();
    let mut clauses = vec![ground_pos(&mut ids, p, a), ground_neg(&mut ids, p, a)];
    for i in 0..4100 {
        let c = symbols.intern(&format!("wide_c{i}"));
        clauses.push(ground_pos(&mut ids, p, c));
    }
    let report = certify_ground_ordered_resolution(
        &clauses,
        &[],
        &symbols,
        &TermOrdering::KBO,
        &mut ids,
        crate::certified::CertifyBudget {
            time_limit: Duration::from_secs(30),
            workers: 1,
            memory_mb: None,
        },
    )
    .expect("vocabulary-restricted core must certify after Tier-2 UNSAT");
    assert!(matches!(report.result, SearchResult::Refutation(..)));
}

fn goal_clause(id_gen: &mut ClauseIdGen, literals: Vec<mrs_core::clause::Literal>) -> Clause {
    let mut clause = input_clause(id_gen, literals);
    clause.distance = 0;
    clause
}

/// Direct filter checks: goal-anchored SInE-style selection keeps the
/// relevant core and drops disconnected junk; empty clauses are always
/// kept; without a goal the filter is the identity; loosening the
/// tolerance only ever adds clauses.
#[test]
fn relevance_filter_selects_goal_connected_core() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let r = symbols.intern("r");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let mut ids = ClauseIdGen::new();
    // Goal shares `p` with the core and `r` with nothing else.
    let goal = goal_clause(
        &mut ids,
        vec![
            mrs_core::clause::Literal::neg(Atom::pred(p, vec![Term::constant(a)])),
            mrs_core::clause::Literal::pos(Atom::pred(r, vec![Term::constant(a)])),
        ],
    );
    let core_pos = ground_pos(&mut ids, p, a);
    let core_neg = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::neg(Atom::pred(
            r,
            vec![Term::constant(a)],
        ))],
    );
    let junk_unit = ground_pos(&mut ids, q, symbols.intern("junk_c"));
    let junk_var = input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            q,
            vec![Term::var(0), Term::var(1)],
        ))],
    );
    let clauses = vec![
        goal.clone(),
        core_pos.clone(),
        core_neg.clone(),
        junk_unit.clone(),
        junk_var.clone(),
    ];
    let strict = relevance_filter(&clauses, 1.0);
    let strict_ids: Vec<_> = strict.iter().map(|c| c.id).collect();
    // Goal + core kept; both junk shapes dropped.
    assert!(strict_ids.contains(&goal.id));
    assert!(strict_ids.contains(&core_pos.id));
    assert!(strict_ids.contains(&core_neg.id));
    assert!(!strict_ids.contains(&junk_unit.id));
    assert!(!strict_ids.contains(&junk_var.id));
    // Loosening never drops: strict output is a subset of loose output.
    for tolerance in [1.5, 2.0, 3.5] {
        let loose = relevance_filter(&clauses, tolerance);
        let loose_ids: Vec<_> = loose.iter().map(|c| c.id).collect();
        for id in &strict_ids {
            assert!(
                loose_ids.contains(id),
                "tolerance {tolerance} must keep strict subset"
            );
        }
    }
    // Empty clauses are always kept, even with no shared symbols.
    let mut empty = Clause::new(
        ids.next(),
        Vec::<mrs_core::clause::Literal>::new(),
        ClauseSource::Input {
            name: "empty".into(),
            role: "axiom".into(),
        },
    );
    empty.distance = 100;
    let mut with_empty = clauses.clone();
    with_empty.push(empty.clone());
    let filtered = relevance_filter(&with_empty, 1.0);
    assert!(filtered.iter().any(|c| c.id == empty.id));
    // No distance-0 clause: identity (caller skips the rung).
    let no_goal: Vec<Clause> = clauses
        .iter()
        .map(|c| {
            let mut rewritten = c.clone();
            rewritten.distance = 100;
            rewritten
        })
        .collect();
    let identity = relevance_filter(&no_goal, 1.0);
    assert_eq!(identity.len(), no_goal.len());
}

/// End-to-end Tier-3b: many constants plus a variable-heavy junk
/// clause refuse the full grounding, but the relevance ladder keeps
/// exactly the goal-connected core and Tier 1 refutes it.
#[test]
fn tier3b_finds_relevance_core() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let r = symbols.intern("r");
    let q = symbols.intern("q");
    let big = symbols.intern("big");
    let a = symbols.intern("core3_a");
    let mut ids = ClauseIdGen::new();
    let mut clauses = vec![
        goal_clause(
            &mut ids,
            vec![
                mrs_core::clause::Literal::neg(Atom::pred(p, vec![Term::constant(a)])),
                mrs_core::clause::Literal::pos(Atom::pred(r, vec![Term::constant(a)])),
            ],
        ),
        ground_pos(&mut ids, p, a),
        input_clause(
            &mut ids,
            vec![mrs_core::clause::Literal::neg(Atom::pred(
                r,
                vec![Term::constant(a)],
            ))],
        ),
    ];
    // Junk: 300 disconnected ground units plus an 8-variable clause
    // over all 301 constants (301^8 refuses the full grounding).
    for i in 0..300 {
        let c = symbols.intern(&format!("tier3b_c{i}"));
        clauses.push(ground_pos(&mut ids, q, c));
    }
    clauses.push(input_clause(
        &mut ids,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            big,
            vec![
                Term::var(0),
                Term::var(1),
                Term::var(2),
                Term::var(3),
                Term::var(4),
                Term::var(5),
                Term::var(6),
                Term::var(7),
            ],
        ))],
    ));
    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        let mut ids = ids.clone();
        let report = certify_ground_ordered_resolution(
            &clauses,
            &[],
            &symbols,
            &ordering,
            &mut ids,
            crate::certified::CertifyBudget {
                time_limit: Duration::from_secs(10),
                workers: 1,
                memory_mb: None,
            },
        )
        .expect("relevance core must certify");
        assert!(
            matches!(report.result, SearchResult::Refutation(..)),
            "Tier-3b must refute via the relevance core under {ordering:?}"
        );
        assert_eq!(report.tier, CertifiedTier::Three);
    }
}

fn ground_pos(id_gen: &mut ClauseIdGen, pred: SymbolId, constant: SymbolId) -> Clause {
    input_clause(
        id_gen,
        vec![mrs_core::clause::Literal::pos(Atom::pred(
            pred,
            vec![Term::constant(constant)],
        ))],
    )
}

fn ground_neg(id_gen: &mut ClauseIdGen, pred: SymbolId, constant: SymbolId) -> Clause {
    input_clause(
        id_gen,
        vec![mrs_core::clause::Literal::neg(Atom::pred(
            pred,
            vec![Term::constant(constant)],
        ))],
    )
}

fn closure_key_set(closure: &Closure) -> Vec<Vec<String>> {
    let mut keys: Vec<Vec<String>> = closure.clauses.iter().map(clause_key).collect();
    keys.sort();
    keys
}

/// The indexed closure must compute the same fixpoint as the linear
/// all-pairs closure: same status always, and the same derived clause
/// set (as content keys — fresh id assignment may differ when the index
/// over-approximates retrieval) whenever a run saturates. Refuted runs
/// return at the first empty clause, so their truncated clause sets may
/// legitimately differ by pair-visit order; only the status must agree.
/// This mirrors the production agreement check, which compares statuses.
#[test]
fn indexed_closure_matches_linear_closure() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = symbols.intern("a");
    let b = symbols.intern("b");

    let build_inputs = |ids: &mut ClauseIdGen| -> Vec<Vec<Clause>> {
        // 0: SAT pair. 1: direct UNSAT pair.
        // 2: all-positive UNSAT (needs two resolution steps).
        // 3: full binary tree over p(a), q(a) (UNSAT, multi-step).
        let sat = vec![ground_pos(ids, p, a), ground_pos(ids, q, a)];
        let unsat = vec![ground_pos(ids, p, a), ground_neg(ids, p, a)];
        let all_pos = vec![
            input_clause(
                ids,
                vec![
                    mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                    mrs_core::clause::Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
            ground_neg(ids, p, a),
            ground_neg(ids, q, a),
        ];
        let tree = vec![
            input_clause(
                ids,
                vec![
                    mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::constant(a)])),
                    mrs_core::clause::Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
            input_clause(
                ids,
                vec![
                    mrs_core::clause::Literal::neg(Atom::pred(p, vec![Term::constant(a)])),
                    mrs_core::clause::Literal::pos(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
            input_clause(
                ids,
                vec![
                    mrs_core::clause::Literal::pos(Atom::pred(p, vec![Term::constant(b)])),
                    mrs_core::clause::Literal::neg(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
            input_clause(
                ids,
                vec![
                    mrs_core::clause::Literal::neg(Atom::pred(p, vec![Term::constant(b)])),
                    mrs_core::clause::Literal::neg(Atom::pred(q, vec![Term::constant(a)])),
                ],
            ),
        ];
        vec![sat, unsat, all_pos, tree]
    };

    for ordering in [TermOrdering::KBO, TermOrdering::LPO] {
        for ordered in [true, false] {
            let mut ids = ClauseIdGen::new();
            for (case, input) in build_inputs(&mut ids).into_iter().enumerate() {
                let mut linear_ids = ClauseIdGen::new();
                let linear = closure_linear(
                    &input,
                    &ordering,
                    ordered,
                    &mut linear_ids,
                    Instant::now() + Duration::from_secs(5),
                )
                .expect("linear closure must terminate on tiny inputs");
                let mut indexed_ids = ClauseIdGen::new();
                let indexed = closure_indexed(
                    &input,
                    &ordering,
                    ordered,
                    &mut indexed_ids,
                    Instant::now() + Duration::from_secs(5),
                    1,
                )
                .expect("indexed closure must terminate on tiny inputs");
                assert_eq!(
                    linear.status, indexed.status,
                    "status mismatch case={case} ordered={ordered} ordering={ordering:?}"
                );
                if matches!(linear.status, ClosureStatus::Saturated) {
                    assert_eq!(
                        closure_key_set(&linear),
                        closure_key_set(&indexed),
                        "clause-set mismatch case={case} ordered={ordered} ordering={ordering:?}"
                    );
                } else {
                    assert!(
                        closure_key_set(&indexed).contains(&Vec::new()),
                        "refuted indexed closure must contain the empty clause"
                    );
                }
            }
        }
    }
}

/// The wave fan-out must be a scheduling change and nothing else.
///
/// A position's partner set only ever contains clauses that existed before
/// it, so splitting the positions of a wave across threads and merging the
/// buffered derivations afterwards has to reproduce the sequential scan
/// exactly: same status, same clause set, same inference count. This runs
/// the same fixtures through 1, 2, 3 and 8 workers and demands equality,
/// including for the refuted cases where the empty clause has to survive
/// the trip back from the worker that found it.
#[test]
fn parallel_wave_matches_sequential_wave() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let r = symbols.intern("r");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let c = symbols.intern("c");

    let fixtures: Vec<(&str, Vec<Clause>)> = vec![
        (
            "satisfiable pair",
            vec![ground_pos(&mut ClauseIdGen::new(), p, a)],
        ),
        (
            "direct conflict",
            vec![
                ground_pos(&mut ClauseIdGen::new(), p, a),
                ground_neg(&mut ClauseIdGen::new(), p, a),
            ],
        ),
        (
            "multi-step refutation",
            vec![
                ground_pos(&mut ClauseIdGen::new(), p, a),
                ground_neg(&mut ClauseIdGen::new(), p, b),
                ground_neg(&mut ClauseIdGen::new(), p, c),
                input_clause(&mut ClauseIdGen::new(), vec![]),
            ],
        ),
        (
            "wide saturated set",
            vec![
                ground_pos(&mut ClauseIdGen::new(), p, a),
                ground_pos(&mut ClauseIdGen::new(), q, b),
                ground_pos(&mut ClauseIdGen::new(), r, c),
                ground_neg(&mut ClauseIdGen::new(), p, b),
                ground_neg(&mut ClauseIdGen::new(), q, c),
            ],
        ),
    ];

    let orderings = [TermOrdering::KBO, TermOrdering::LPO];

    for ordering in &orderings {
        for ordered in [true, false] {
            for (label, template) in &fixtures {
                // Rebuild the fixture per run so clause ids start clean.
                let baseline_input = {
                    let mut ids = ClauseIdGen::new();
                    (*template)
                        .clone()
                        .into_iter()
                        .map(|mut clause| {
                            clause.id = ids.next();
                            clause
                        })
                        .collect::<Vec<Clause>>()
                };
                let mut baseline_ids = ClauseIdGen::new();
                let baseline = closure_indexed(
                    &baseline_input,
                    ordering,
                    ordered,
                    &mut baseline_ids,
                    Instant::now() + Duration::from_secs(30),
                    1,
                )
                .expect("baseline closure terminates");

                for workers in [2usize, 3, 8] {
                    let mut ids = ClauseIdGen::new();
                    let input = (*template)
                        .clone()
                        .into_iter()
                        .map(|mut clause| {
                            clause.id = ids.next();
                            clause
                        })
                        .collect::<Vec<Clause>>();
                    let mut parallel_ids = ClauseIdGen::new();
                    let parallel = closure_indexed(
                        &input,
                        ordering,
                        ordered,
                        &mut parallel_ids,
                        Instant::now() + Duration::from_secs(30),
                        workers,
                    )
                    .expect("parallel closure terminates");

                    assert_eq!(
                        baseline.status, parallel.status,
                        "status diverged at workers={workers} case={label} \
                             ordered={ordered} ordering={ordering:?}"
                    );
                    assert_eq!(
                        baseline.inferences, parallel.inferences,
                        "inference count diverged at workers={workers} case={label} \
                             ordered={ordered} ordering={ordering:?}"
                    );
                    assert_eq!(
                        closure_key_set(&baseline),
                        closure_key_set(&parallel),
                        "clause set diverged at workers={workers} case={label} \
                             ordered={ordered} ordering={ordering:?}"
                    );
                }
            }
        }
    }
}

/// A wave must not be able to spend more inferences than the sequential
/// scan would have allowed, including when the remaining allowance is less
/// than the number of worker chunks.
///
/// The derived clauses of a wave are buffered until it merges, so the
/// remaining budget is partitioned between chunks. This fixture is 40 pairs
/// wide and offers 1 600 inferences. Both a tiny residual budget (smaller
/// than the worker count) and a mid-wave budget must be refused at every
/// worker count.
#[test]
fn parallel_wave_cannot_exceed_the_inference_budget() {
    const WIDTH: usize = 40;

    let mut symbols = SymbolTable::new();
    let c = symbols.intern("c");
    let p = symbols.intern("p");
    let pos =
        |pred: SymbolId| mrs_core::clause::Literal::pos(Atom::pred(pred, vec![Term::constant(c)]));
    let neg =
        |pred: SymbolId| mrs_core::clause::Literal::neg(Atom::pred(pred, vec![Term::constant(c)]));
    let mut ids = ClauseIdGen::new();
    let mut input = Vec::new();
    for i in 0..WIDTH {
        let a = symbols.intern(&format!("a{i}"));
        let b = symbols.intern(&format!("b{i}"));
        input.push(input_clause(&mut ids, vec![pos(p), pos(a)]));
        input.push(input_clause(&mut ids, vec![neg(p), pos(b)]));
    }

    // Roomy budget: the closure saturates, so the refusals below are about
    // the ceiling and nothing else.
    let mut roomy_ids = ClauseIdGen::new();
    let roomy = closure_indexed_with_budget(
        &input,
        &TermOrdering::KBO,
        false,
        &mut roomy_ids,
        Instant::now() + Duration::from_secs(120),
        1,
        10_000_000,
    )
    .expect("a generous budget must saturate the fixture");
    assert_eq!(roomy.status, ClosureStatus::Saturated);
    assert!(
        roomy.inferences > 500,
        "fixture must exceed the small budget, got {}",
        roomy.inferences
    );

    for workers in [1usize, 2, 4, 8] {
        for budget in [1, 500] {
            let result = closure_indexed_with_budget(
                &input,
                &TermOrdering::KBO,
                false,
                &mut ClauseIdGen::new(),
                Instant::now() + Duration::from_secs(120),
                workers,
                budget,
            );
            assert!(
                matches!(
                    result,
                    Err(CertificationFailure::Limit(
                        "ground inference limit exceeded"
                    ))
                ),
                "workers={workers} must refuse once the {budget}-inference budget is spent"
            );
        }
    }
}

/// Derived clause IDs must not collide with the input's, whoever allocated
/// them.
///
/// Two structures here are keyed by clause ID: `id_to_pos`, and
/// `LiteralIndex`'s own clause map behind
/// `get_unifiable_resolution_partners`. A derived clause that reuses an
/// input clause's ID overwrites both, so a later partner lookup resolves to
/// an unrelated clause instead of missing, and the closure silently stops
/// deriving while still reporting `Saturated`.
///
/// The production caller avoids this by accident — its generator has
/// already advanced past the input IDs — which is an invariant three frames
/// away with nothing documenting or checking it. Comparing the ordered run
/// against the reference is no help: both production closures are
/// `closure_indexed`, and neither is checked against a fixpoint.
///
/// The fixture is chained on purpose. A single-wave fixture cannot expose
/// this: the wave buffers every derivation and merges it only after the
/// wave ends, so wave 0 — which is all of the input — runs against pristine
/// maps and does the whole job. The refutation here is only reachable in
/// wave 1, by a *derived* clause resolving against an input clause whose ID
/// a wave-0 derivation has already claimed. Without the fix that partner
/// lookup lands on the wrong clause, the empty clause is never derived, and
/// the run reports `Saturated` on an unsatisfiable input.
#[test]
fn closure_result_does_not_depend_on_the_callers_id_generator() {
    let mut symbols = SymbolTable::new();
    let c = symbols.intern("c");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let pos =
        |pred: SymbolId| mrs_core::clause::Literal::pos(Atom::pred(pred, vec![Term::constant(c)]));
    let neg =
        |pred: SymbolId| mrs_core::clause::Literal::neg(Atom::pred(pred, vec![Term::constant(c)]));
    let mut ids = ClauseIdGen::new();
    // Wave 0 derives `a(c)` (id 0, colliding with `~a(c)`) and `~b(c)`
    // (id 1, colliding with `b(c)`). Wave 1 then needs `a(c)` to resolve
    // against `~a(c)` to reach the empty clause.
    let input = vec![
        input_clause(&mut ids, vec![neg(a)]),
        input_clause(&mut ids, vec![pos(b)]),
        input_clause(&mut ids, vec![neg(b), pos(a)]),
    ];

    // A generator that has not seen the input IDs: derived IDs start at 0
    // and collide with every input clause.
    let mut fresh = ClauseIdGen::new();
    // A generator that has already advanced well past them.
    let mut advanced = ClauseIdGen::new();
    for _ in 0..10_000 {
        advanced.next();
    }

    let deadline = || Instant::now() + Duration::from_secs(120);
    // Single worker and an inference ceiling the fixture cannot reach, so
    // the caller's id generator is the only thing that varies.
    let with_fresh = closure_indexed_with_budget(
        &input,
        &TermOrdering::KBO,
        false,
        &mut fresh,
        deadline(),
        1,
        10_000_000,
    )
    .expect("fresh-generator closure terminates");
    let with_advanced = closure_indexed_with_budget(
        &input,
        &TermOrdering::KBO,
        false,
        &mut advanced,
        deadline(),
        1,
        10_000_000,
    )
    .expect("advanced-generator closure terminates");
    // The reference scans positions rather than ids, so it is unaffected by
    // the collision and states the true fixpoint.
    let reference = closure_linear(
        &input,
        &TermOrdering::KBO,
        false,
        &mut ClauseIdGen::new(),
        deadline(),
    )
    .expect("reference closure terminates");

    assert_eq!(
        with_fresh.status, reference.status,
        "indexed closure disagreed with the reference on status"
    );
    assert_eq!(
        with_fresh.inferences, reference.inferences,
        "indexed closure disagreed with the reference on inference count"
    );
    assert_eq!(
        closure_key_set(&with_fresh),
        closure_key_set(&reference),
        "indexed closure disagreed with the reference on clause set"
    );

    assert_eq!(
        with_fresh.status, with_advanced.status,
        "status depended on the caller's id generator"
    );
    assert_eq!(
        with_fresh.inferences, with_advanced.inferences,
        "inference count depended on the caller's id generator"
    );
    assert_eq!(
        closure_key_set(&with_fresh),
        closure_key_set(&with_advanced),
        "clause set depended on the caller's id generator"
    );

    // And the real check: the refutation was actually reached. A collision
    // drops the `a(c)` x `~a(c)` pair, so the closure saturates instead.
    assert_eq!(
        with_fresh.status,
        ClosureStatus::Refuted,
        "closure under-derived: a colliding id generator turned a refutation into a saturation"
    );
    assert!(
        closure_key_set(&with_fresh).contains(&Vec::new()),
        "a refuted closure must contain the empty clause"
    );
}

/// The deadline has to be enforced inside a position, not only between
/// them.
///
/// A position's partner set is every earlier clause sharing one of its
/// selected literals, so a single position can own thousands of resolution
/// pairs. With the deadline only sampled at position boundaries, such a
/// position runs to completion however far past the budget it is: the
/// closure then reports `Saturated` for a 1 ms budget after real work, and
/// under a competition wall clock the process is killed mid-loop and prints
/// no SZS status at all. The inference budget does not stand in for this —
/// it bounds work, not elapsed time.
///
/// Scope: this pins that the deadline is honoured at all. It does not, and
/// cannot cheaply, isolate the *per-pair* check from the per-position one —
/// with a per-position check still in place a tight budget is always caught
/// eventually, so both variants pass. The per-pair granularity is justified
/// by measurement rather than by a timing test: on `casc-30/EPS` the
/// position-granular version overran a 100 s budget by 64 % (164 s wall),
/// and a competition wall clock is enforced from outside, so the prover is
/// killed mid-loop and reports no SZS status at all.
///
/// The fixture puts `k` clauses of the form `p(c) | a_i(c)` opposite `k`
/// clauses of the form `~p(c) | b_j(c)`, all over one constant. Every
/// positive clause therefore has all `k` negative clauses as partners, for
/// `k^2` pairs, and each resolvent `a_i(c) | b_j(c)` is non-empty and
/// carries no negative literal, so the set saturates without a conflict.
/// That gives a closure whose work is seconds-to-milliseconds of real
/// resolution while still ending in `Saturated` — which is what makes the
/// deadline the only difference between the two calls below.
#[test]
fn closure_honours_the_deadline_inside_one_position() {
    const WIDTH: usize = 40;

    let mut symbols = SymbolTable::new();
    let c = symbols.intern("c");
    let p = symbols.intern("p");
    let pos =
        |pred: SymbolId| mrs_core::clause::Literal::pos(Atom::pred(pred, vec![Term::constant(c)]));
    let neg =
        |pred: SymbolId| mrs_core::clause::Literal::neg(Atom::pred(pred, vec![Term::constant(c)]));
    let mut ids = ClauseIdGen::new();
    let mut input = Vec::new();
    for i in 0..WIDTH {
        let a = symbols.intern(&format!("a{i}"));
        let b = symbols.intern(&format!("b{i}"));
        input.push(input_clause(&mut ids, vec![pos(p), pos(a)]));
        input.push(input_clause(&mut ids, vec![neg(p), pos(b)]));
    }
    assert_eq!(
        input.len(),
        WIDTH * 2,
        "fixture must present every clause to the closure"
    );

    // Roomy budget: the closure completes and saturates. The inference
    // ceiling sits far above the fixture's 1 600 pairs so the refusals
    // below are about the deadline and nothing else.
    let mut roomy_ids = ClauseIdGen::new();
    let roomy = closure_indexed_with_budget(
        &input,
        &TermOrdering::KBO,
        false,
        &mut roomy_ids,
        Instant::now() + Duration::from_secs(120),
        1,
        10_000_000,
    )
    .expect("the fixture must saturate given room");
    assert_eq!(
        roomy.status,
        ClosureStatus::Saturated,
        "fixture must be conflict-free so the deadline is the only difference"
    );
    assert!(
        roomy.inferences > (WIDTH * WIDTH / 2) as u64,
        "fixture must actually do quadratic resolution work, got {} inferences",
        roomy.inferences
    );

    // One millisecond: the same closure must bail out rather than finish.
    for (label, result) in [
        (
            "indexed",
            closure_indexed_with_budget(
                &input,
                &TermOrdering::KBO,
                false,
                &mut ClauseIdGen::new(),
                Instant::now() + Duration::from_millis(1),
                1,
                10_000_000,
            ),
        ),
        (
            "linear",
            closure_linear(
                &input,
                &TermOrdering::KBO,
                false,
                &mut ClauseIdGen::new(),
                Instant::now() + Duration::from_millis(1),
            ),
        ),
    ] {
        assert!(
            matches!(
                result,
                Err(CertificationFailure::Limit(
                    "certification time limit exceeded"
                ))
            ),
            "{label} closure ignored a 1 ms deadline and reported {result:?}"
        );
    }
}
