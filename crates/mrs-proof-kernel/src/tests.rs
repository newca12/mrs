use super::*;
use mrs_tptp::parse_tptp;

fn check(problem: &str, proof: &str) -> KernelVerdict {
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    verify_strict(&problem, &proof, VerificationLimits::default())
}

#[allow(unused_imports)]
use super::model::ModelEvaluation as _;

#[test]
fn rejects_model_with_missing_predicate_interpretation() {
    let problem = parse_tptp("fof(a, axiom, p(a)).").expect("problem parses");
    let mut certificate = ModelCertificate {
        domain_size: 1,
        constants: [("a".to_string(), 0)].into_iter().collect(),
        functions: Default::default(),
        predicates: Default::default(),
        equality: EqualitySemantics::StrictIdentity,
        digest: String::new(),
    };
    certificate.digest = certificate.compute_digest();
    assert!(matches!(
        certificate.validate(&problem, Some("Satisfiable")),
        ModelVerdict::Rejected(reason) if reason.contains("predicate `p`")
    ));
}

#[test]
fn classifies_commutativity_axiom() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f");
    let left = Term::app(f, vec![Term::var(0), Term::var(1)]);
    let right = Term::app(f, vec![Term::var(1), Term::var(0)]);
    let (Term::App(left_symbol, left_args), Term::App(right_symbol, right_args)) = (&left, &right)
    else {
        panic!("not apps")
    };
    assert_eq!(left_symbol, right_symbol);
    assert_eq!(left_args.len(), 2);
    assert_eq!(right_args.len(), 2);
    let (Term::Var(x), Term::Var(y)) = (&left_args[0], &left_args[1]) else {
        panic!("left vars")
    };
    let (Term::Var(y2), Term::Var(x2)) = (&right_args[0], &right_args[1]) else {
        panic!("right vars")
    };
    assert_ne!(x, y);
    assert_eq!(x, x2);
    assert_eq!(y, y2);
    assert!(matches!(
        classify_ac_axiom(&left, &right),
        Some((symbol, AcAxiomKind::Commutative)) if symbol == f
    ));

    let assoc_left = Term::app(
        f,
        vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
    );
    let assoc_right = Term::app(
        f,
        vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
    );
    assert!(matches!(
        classify_ac_axiom(&assoc_left, &assoc_right),
        Some((symbol, AcAxiomKind::Associative)) if symbol == f
    ));
}

#[test]
fn certifies_syntactic_superposition_with_target_instance_and_ac_parents() {
    let mut symbols = SymbolTable::new();
    let positive = symbols.intern("positive_part");
    let lub = symbols.intern("least_upper_bound");
    let glb = symbols.intern("greatest_lower_bound");
    let identity = symbols.intern("identity");
    let app = |symbol, args| Term::app(symbol, args);
    let constant = |symbol| Term::constant(symbol);
    let atom = |left, right| Formula::atom(Atom::eq(left, right));
    let x = Term::var(0);
    let y = Term::var(1);
    let z = Term::var(2);

    let source = atom(
        app(positive, vec![x.clone()]),
        app(lub, vec![x.clone(), constant(identity)]),
    );
    let target = atom(
        y.clone(),
        app(glb, vec![y.clone(), app(lub, vec![z.clone(), y.clone()])]),
    );
    let conclusion = atom(
        constant(identity),
        app(
            glb,
            vec![constant(identity), app(positive, vec![z.clone()])],
        ),
    );
    let lub_assoc = atom(
        app(lub, vec![app(lub, vec![x.clone(), y.clone()]), z.clone()]),
        app(lub, vec![x.clone(), app(lub, vec![y.clone(), z.clone()])]),
    );
    let lub_comm = atom(
        app(lub, vec![x.clone(), y.clone()]),
        app(lub, vec![y.clone(), x.clone()]),
    );
    let glb_comm = atom(
        app(glb, vec![x.clone(), y.clone()]),
        app(glb, vec![y.clone(), x.clone()]),
    );
    let glb_assoc = atom(
        app(glb, vec![app(glb, vec![x.clone(), y.clone()]), z.clone()]),
        app(glb, vec![x.clone(), app(glb, vec![y.clone(), z.clone()])]),
    );

    // Instantiate target y=identity and source x=z. Replacing
    // lub(z,identity) by positive(z) gives the recorded conclusion.
    assert_eq!(
        verify_ac_superposition(
            &[source, target, lub_assoc, lub_comm, glb_comm, glb_assoc],
            &conclusion,
            VerificationLimits::default(),
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_swv406_c502_whole_parent_instance() {
    // Source RHS insert(remove(A,K),pair(B,V)) unifies syntactically
    // with insert(T,pair(I,W)) in the target. Instantiate T=remove(A,K),
    // B=I, V=W, replace with the source LHS, and retain both source side
    // literals. This yields c502 exactly; no AC reasoning is needed.
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let parsed = parse_tptp(input).expect("archived clause parses");
        lower_annotated(symbols, &parsed.formulas[0], VerificationLimits::default())
            .expect("archived clause lowers")
    }

    let mut symbols = SymbolTable::new();
    let c27 = lower(
        "cnf(c27, plain, ~contains_slb(X0, X2) | X2 = X1 | \
             remove_slb(insert_slb(X0, pair(X1, X3)), X2) = \
             insert_slb(remove_slb(X0, X2), pair(X1, X3))).",
        &mut symbols,
    );
    let c39 = lower(
        "cnf(c39, plain, remove_slb(insert_slb(X0, pair(X1, X2)), X1) = X0).",
        &mut symbols,
    );
    let c502 = lower(
        "cnf(c502, plain, ~contains_slb(X0, X2) | X2 = X5 | \
             remove_slb(remove_slb(insert_slb(X0, pair(X5, X6)), X2), X5) = \
             remove_slb(X0, X2)).",
        &mut symbols,
    );

    assert_eq!(
        verify_superposition(
            &[c27, c39],
            &c502,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified,
        "c502 is a syntactic superposition instance of both complete parents"
    );
}

#[test]
fn certifies_ac_subset_superposition_replay() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("subset_f");
    let p = symbols.intern("subset_p");
    let a = symbols.intern("subset_a");
    let b = symbols.intern("subset_b");
    let c = symbols.intern("subset_c");
    let d = symbols.intern("subset_d");
    let commutativity = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::var(0), Term::var(1)]),
        Term::app(f, vec![Term::var(1), Term::var(0)]),
    ));
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(d),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            f,
            vec![Term::constant(a), Term::constant(b), Term::constant(c)],
        )],
    ));
    let conclusion = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(f, vec![Term::constant(c), Term::constant(d)])],
    ));

    assert_eq!(
        verify_ac_superposition(
            &[source, target, commutativity, associativity],
            &conclusion,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

fn check_with_ac_budget(problem: &str, proof: &str, max_ac_unifier_steps: usize) -> KernelVerdict {
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    verify_strict(
        &problem,
        &proof,
        VerificationLimits {
            max_ac_unifier_steps,
            ..VerificationLimits::default()
        },
    )
}

const AC_WITNESS_PROBLEM: &str = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X)).\n\
fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z))).\n\
fof(eq, axiom, ![X] : f(a,X) = d).\n\
fof(target, axiom, p(f(f(a,b),c))).\n\
fof(negp, axiom, ~p(f(c,d))).";

fn ac_witness_proof(info: &str) -> String {
    format!(
        "fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X), file('problem.p', comm)).\n\
         fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z)), file('problem.p', assoc)).\n\
         cnf(eq, plain, f(a,X0) = d, file('problem.p', eq)).\n\
         cnf(target, plain, p(f(f(a,b),c)), file('problem.p', target)).\n\
         cnf(negp, plain, ~p(f(c,d)), file('problem.p', negp)).\n\
         cnf(sp, plain, p(f(c,d)), inference(ac_superposition, [status(thm){info}], [eq,target,comm,assoc])).\n\
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [sp,negp]))."
    )
}

#[test]
fn derived_commutativity_citation_replays_and_rejects_forgery() {
    // The problem premise is deliberately not a unit commutativity axiom, so
    // the background-AC fallback cannot justify the theory-aware step. A
    // resolution-derived unit commutativity clause is the exact witness that
    // the searcher must carry into an ac_superposition citation (BOO shape).
    let problem = "cnf(comm_or_q, axiom, f(X,Y) = f(Y,X) | q(a)).\n\
                   cnf(nq, axiom, ~q(a)).\n\
                   cnf(eq, axiom, f(a,b) = c).\n\
                   cnf(target, axiom, p(f(b,a))).\n\
                   cnf(negp, axiom, ~p(c)).";
    let proof = "cnf(comm_or_q, axiom, f(X,Y) = f(Y,X) | q(a), file('problem.p', comm_or_q)).\n\
                 cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                 cnf(eq, axiom, f(a,b) = c, file('problem.p', eq)).\n\
                 cnf(target, axiom, p(f(b,a)), file('problem.p', target)).\n\
                 cnf(negp, axiom, ~p(c), file('problem.p', negp)).\n\
                 cnf(comm, plain, f(X,Y) = f(Y,X), inference(resolution, [status(thm)], [comm_or_q,nq])).\n\
                 cnf(sp, plain, p(c), inference(ac_superposition, [status(thm)], [eq,target,comm])).\n\
                 cnf(bot, plain, $false, inference(resolution, [status(thm)], [sp,negp])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);

    let forged = proof.replace("cnf(sp, plain, p(c),", "cnf(sp, plain, p(forged),");
    let forged_verdict = check(problem, &forged);
    assert!(
        !matches!(forged_verdict, KernelVerdict::Certified),
        "a commutativity citation must not bless a forged AC conclusion, got {forged_verdict:?}"
    );

    let uncited = proof.replace("[eq,target,comm]", "[eq,target]");
    assert!(
        !matches!(check(problem, &uncited), KernelVerdict::Certified),
        "a derived commutativity step cannot be used without a citation"
    );
}

#[test]
fn ac_witness_subset_certifies_with_exhausted_search_budget() {
    // The recorded match (consumed {a, X:=b} of [a,b,c]) is recomputed
    // deterministically; with a zero AC-unifier budget the search replay
    // cannot decide this step at all.
    let proof = ac_witness_proof(", ac_witness(subset, 0, 1, 0, [0], [0, 1], [bind(X0, b)])");
    assert_eq!(
        check_with_ac_budget(AC_WITNESS_PROBLEM, &proof, 0),
        KernelVerdict::Certified
    );

    // Control: the identical proof without the annotation is inconclusive
    // under the same budget — the witness, not a wider search, did the work.
    let bare = ac_witness_proof("");
    assert!(
        matches!(
            check_with_ac_budget(AC_WITNESS_PROBLEM, &bare, 0),
            KernelVerdict::Inconclusive(_)
        ),
        "search replay must remain budget-bound without a witness"
    );

    // A forged witness whose recomputation lands on a different conclusion
    // (consumed {a, c} with X:=c rewrites to p(f(b,d))) never certifies.
    let forged = ac_witness_proof(", ac_witness(subset, 0, 1, 0, [0], [0, 2], [bind(X0, c)])");
    assert!(
        !matches!(
            check_with_ac_budget(AC_WITNESS_PROBLEM, &forged, 0),
            KernelVerdict::Certified
        ),
        "a witness that recomputes a different resolvent must not certify"
    );
}

#[test]
fn ac_witness_whole_and_assoc_segment_certify_with_exhausted_search_budget() {
    // Whole-subterm permutation: f(X0,b) against f(b,a) with X0:=a.
    let problem = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X)).\n\
fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z))).\n\
fof(eq, axiom, ![X] : f(X,b) = d).\n\
fof(target, axiom, p(f(b,a))).\n\
fof(negp, axiom, ~p(d)).";
    let proof = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X), file('problem.p', comm)).\n\
fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z)), file('problem.p', assoc)).\n\
cnf(eq, plain, f(X0,b) = d, file('problem.p', eq)).\n\
cnf(target, plain, p(f(b,a)), file('problem.p', target)).\n\
cnf(negp, plain, ~p(d), file('problem.p', negp)).\n\
cnf(sp, plain, p(d), inference(ac_superposition, [status(thm), ac_witness(whole, 0, 1, 0, [0], [], [bind(X0, a)])], [eq,target,comm,assoc])).\n\
cnf(bot, plain, $false, inference(resolution, [status(thm)], [sp,negp])).";
    assert_eq!(
        check_with_ac_budget(problem, proof, 0),
        KernelVerdict::Certified
    );

    // Ordered associative segment: ground f(b,c)=d rewrites the middle
    // segment of f(a,f(b,f(c,e))) (flattened [a,b,c,e], consumed [1,2]).
    let problem = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X)).\n\
fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z))).\n\
fof(eq, axiom, f(b,c) = d).\n\
fof(target, axiom, p(f(a,f(b,f(c,e))))).\n\
fof(negp, axiom, ~p(f(a,f(d,e)))).";
    let proof = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X), file('problem.p', comm)).\n\
fof(assoc, axiom, ![X,Y,Z] : f(f(X,Y),Z) = f(X,f(Y,Z)), file('problem.p', assoc)).\n\
cnf(eq, plain, f(b,c) = d, file('problem.p', eq)).\n\
cnf(target, plain, p(f(a,f(b,f(c,e)))), file('problem.p', target)).\n\
cnf(negp, plain, ~p(f(a,f(d,e))), file('problem.p', negp)).\n\
cnf(sp, plain, p(f(a,f(d,e))), inference(ac_superposition, [status(thm), ac_witness(assoc_segment, 0, 1, 0, [0], [1, 2], [])], [eq,target,comm,assoc])).\n\
cnf(bot, plain, $false, inference(resolution, [status(thm)], [sp,negp])).";
    assert_eq!(
        check_with_ac_budget(problem, proof, 0),
        KernelVerdict::Certified
    );

    // A non-contiguous segment is not an associative match, even if the
    // substitution validates against the consumed operands taken together.
    let forged = proof.replace("[1, 2]", "[1, 3]");
    assert!(
        !matches!(
            check_with_ac_budget(problem, &forged, 0),
            KernelVerdict::Certified
        ),
        "non-contiguous assoc_segment witness must not certify"
    );
}

#[test]
fn ac_witness_resolution_certifies_with_exhausted_search_budget() {
    let problem = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X)).\n\
fof(left, axiom, p(f(a,b))).\n\
fof(right, axiom, ~p(f(b,a))).";
    let proof = "\
fof(comm, axiom, ![X,Y] : f(X,Y) = f(Y,X), file('problem.p', comm)).\n\
cnf(left, plain, p(f(a,b)), file('problem.p', left)).\n\
cnf(right, plain, ~p(f(b,a)), file('problem.p', right)).\n\
cnf(bot, plain, $false, inference(ac_resolution, [status(thm), ac_witness(resolution, 0, 0, [])], [left,right,comm])).";
    assert_eq!(
        check_with_ac_budget(problem, proof, 0),
        KernelVerdict::Certified
    );

    let bare = proof.replace(", ac_witness(resolution, 0, 0, [])", "");
    assert!(
        matches!(
            check_with_ac_budget(problem, &bare, 0),
            KernelVerdict::Inconclusive(_)
        ),
        "AC resolution search must remain budget-bound without a witness"
    );
}

#[test]
fn certifies_ac_subset_superposition_with_source_variable_absorbing_operands() {
    let mut symbols = SymbolTable::new();
    let meet = symbols.intern("lat171_meet");
    let join = symbols.intern("lat171_join");
    let app2 = |symbol, left, right| Term::app(symbol, vec![left, right]);

    // c41: X0 = meet(X0, join(X0, X1)).
    let source_x0 = Term::var(0);
    let source_x1 = Term::var(1);
    let source = Formula::atom(Atom::eq(
        source_x0.clone(),
        app2(meet, source_x0.clone(), app2(join, source_x0, source_x1)),
    ));

    // c341's right side contains, modulo associativity,
    // meet(U, join(U, join(V, W))) where U = meet(Y1, Y5). Replaying c41
    // therefore requires its source variable X0 to absorb two flattened
    // meet operands while remaining distinct from the target variables.
    let y1 = Term::var(0);
    let y2 = Term::var(1);
    let y5 = Term::var(2);
    let u = app2(meet, y1.clone(), y5.clone());
    let v = app2(
        meet,
        y1.clone(),
        app2(
            meet,
            y2.clone(),
            app2(meet, y5.clone(), app2(join, y1.clone(), y5.clone())),
        ),
    );
    let w = app2(meet, y2.clone(), y5.clone());
    let target = Formula::atom(Atom::eq(
        app2(join, v.clone(), u.clone()),
        app2(meet, y1, app2(meet, y5, app2(join, u, app2(join, v, w)))),
    ));

    // c379, alpha-renamed from the target variables.
    let x3 = Term::var(0);
    let x4 = Term::var(1);
    let x7 = Term::var(2);
    let goal_left = app2(
        join,
        app2(
            meet,
            x3.clone(),
            app2(
                meet,
                x4.clone(),
                app2(meet, x7.clone(), app2(join, x3.clone(), x7.clone())),
            ),
        ),
        app2(meet, x3.clone(), x7.clone()),
    );
    let goal_right = app2(meet, x3.clone(), x7.clone());
    let goal = Formula::atom(Atom::eq(goal_left.clone(), goal_right));

    let meet_comm = Formula::atom(Atom::eq(
        app2(meet, Term::var(0), Term::var(1)),
        app2(meet, Term::var(1), Term::var(0)),
    ));
    let join_comm = Formula::atom(Atom::eq(
        app2(join, Term::var(0), Term::var(1)),
        app2(join, Term::var(1), Term::var(0)),
    ));
    let meet_assoc = Formula::atom(Atom::eq(
        app2(meet, app2(meet, Term::var(0), Term::var(1)), Term::var(2)),
        app2(meet, Term::var(0), app2(meet, Term::var(1), Term::var(2))),
    ));
    let join_assoc = Formula::atom(Atom::eq(
        app2(join, app2(join, Term::var(0), Term::var(1)), Term::var(2)),
        app2(join, Term::var(0), app2(join, Term::var(1), Term::var(2))),
    ));
    let parents = [source, target, meet_comm, join_comm, meet_assoc, join_assoc];

    assert_eq!(
        verify_ac_superposition(
            &parents,
            &goal,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified,
        "the source variable must absorb the contiguous meet operands Y1 and Y5"
    );

    let forged = Formula::atom(Atom::eq(goal_left, app2(meet, x3, x4)));
    assert!(matches!(
        verify_ac_superposition(
            &parents,
            &forged,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn ac_subset_superposition_collapsing_the_whole_target_returns_rhs() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("whole_subset_f");
    let p = symbols.intern("whole_subset_p");
    let a = symbols.intern("whole_subset_a");
    let b = symbols.intern("whole_subset_b");
    let d = symbols.intern("whole_subset_d");
    let x = Term::var(0);
    let y = Term::var(1);
    let commutativity = Formula::atom(Atom::eq(
        Term::app(f, vec![x.clone(), y.clone()]),
        Term::app(f, vec![y, x]),
    ));
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(d),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(f, vec![Term::constant(a), Term::constant(b)])],
    ));
    let conclusion = Formula::atom(Atom::Pred(p, vec![Term::constant(d)]));

    assert_eq!(
        verify_ac_superposition(
            &[source, target, commutativity, associativity],
            &conclusion,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn background_commutativity_replays_whole_term_superposition() {
    let problem = "fof(plus_commutative, axiom, ![X,Y] : plus(X,Y) = plus(Y,X)).\n\
                       fof(one, axiom, plus(int_one,K) = K).\n\
                       fof(target, axiom, p(plus(K,int_one)) | q).\n\
                       fof(np, axiom, ~p(K)).\n\
                       fof(nq, axiom, ~q).";
    let proof = "fof(plus_commutative, axiom, ![X,Y] : plus(X,Y) = plus(Y,X), file('problem.p', plus_commutative)).\n\
                     fof(one, axiom, plus(int_one,K) = K, file('problem.p', one)).\n\
                     fof(target, axiom, p(plus(K,int_one)) | q, file('problem.p', target)).\n\
                     fof(np, axiom, ~p(K), file('problem.p', np)).\n\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\n\
                     cnf(sp, plain, p(K) | q, inference(superposition, [status(thm)], [one,target])).\n\
                     cnf(r1, plain, q, inference(resolution, [status(thm)], [sp,np])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r1,nq])).";

    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn background_commutativity_replay_condenses_shared_avatar_literals() {
    let problem = "fof(plus_commutative, axiom, ![X,Y] : plus(X,Y) = plus(Y,X)).\n\
                       fof(one, axiom, plus(int_one,K) = K).\n\
                       fof(target, axiom, ~int_leq(plus(K,int_one),n) | ~spl0_43 | ~spl0_1899).";
    let proof = "fof(plus_commutative, axiom, ![X,Y] : plus(X,Y) = plus(Y,X), file('problem.p', plus_commutative)).\n\
                     fof(one, axiom, plus(int_one,K) = K, file('problem.p', one)).\n\
                     cnf(eq, plain, plus(int_one,K) = K | ~spl0_43 | ~spl0_45 | ~spl0_1012 | ~spl0_5660, inference(avatar_component_clause, [status(esa)], [])).\n\
                     cnf(target, plain, ~int_leq(plus(K,int_one),n) | ~spl0_43 | ~spl0_1899, inference(avatar_component_clause, [status(esa)], [])).\n\
                     cnf(sp, plain, ~int_leq(K,n) | ~spl0_43 | ~spl0_45 | ~spl0_1012 | ~spl0_1899 | ~spl0_5660, inference(superposition, [status(thm)], [eq,target])).";

    // Exercise the replay directly: the in-memory fixture intentionally
    // omits the AVATAR split DAG, while the inference is a sound rewrite
    // with duplicated context literals condensed in its conclusion.
    let mut symbols = SymbolTable::new();
    let parse = |text: &str, symbols: &mut SymbolTable| {
        let parsed = parse_tptp(text).expect("fixture parses");
        parsed
            .formulas
            .iter()
            .map(|formula| lower_annotated(symbols, formula, VerificationLimits::default()))
            .collect::<Result<Vec<_>, _>>()
            .expect("fixture lowers")
    };
    let problem_formulas = parse(problem, &mut symbols);
    let proof_formulas = parse(proof, &mut symbols);
    let mut commutative = HashSet::new();
    let associative = HashSet::new();
    for formula in problem_formulas {
        if let Some(clause) = clause_from_formula(&formula, VerificationLimits::default())
            && clause.len() == 1
            && let Atom::Eq(left, right) = &clause[0].atom
            && let Some((symbol, AcAxiomKind::Commutative)) = classify_ac_axiom(left, right)
        {
            commutative.insert(symbol);
        }
    }
    let eq = clause_from_formula(&proof_formulas[2], VerificationLimits::default()).unwrap();
    let target = clause_from_formula(&proof_formulas[3], VerificationLimits::default()).unwrap();
    let goal = clause_from_formula(&proof_formulas[4], VerificationLimits::default()).unwrap();
    assert_eq!(
        ac_superposition_replay(
            &eq,
            &target,
            &goal,
            &commutative,
            &associative,
            VerificationLimits::default(),
        ),
        AcReplay::Matched
    );
}

#[test]
fn rejects_ac_subset_superposition_that_drops_unmatched_target_operands() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("subset_drop_f");
    let p = symbols.intern("subset_drop_p");
    let a = symbols.intern("subset_drop_a");
    let b = symbols.intern("subset_drop_b");
    let c = symbols.intern("subset_drop_c");
    let d = symbols.intern("subset_drop_d");
    let commutativity = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::var(0), Term::var(1)]),
        Term::app(f, vec![Term::var(1), Term::var(0)]),
    ));
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(d),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            f,
            vec![Term::constant(a), Term::constant(b), Term::constant(c)],
        )],
    ));
    let forged = Formula::atom(Atom::Pred(p, vec![Term::constant(d)]));

    assert!(matches!(
        verify_ac_superposition(
            &[source, target, commutativity, associativity],
            &forged,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_ordered_associative_superposition_with_rigid_target_variables() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("ordered_assoc_f");
    let p = symbols.intern("ordered_assoc_p");
    let a = symbols.intern("ordered_assoc_a");
    let b = symbols.intern("ordered_assoc_b");
    let c = symbols.intern("ordered_assoc_c");
    let d = symbols.intern("ordered_assoc_d");
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::var(0), Term::constant(a)]),
        Term::constant(b),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            f,
            vec![Term::constant(c), Term::constant(d), Term::constant(a)],
        )],
    ));
    let conclusion = Formula::atom(Atom::Pred(p, vec![Term::constant(b)]));
    assert_eq!(
        verify_ac_superposition(
            &[source, target, associativity],
            &conclusion,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn refuses_commutative_permutation_when_only_associativity_is_cited() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("assoc_only_f");
    let p = symbols.intern("assoc_only_p");
    let a = symbols.intern("assoc_only_a");
    let b = symbols.intern("assoc_only_b");
    let c = symbols.intern("assoc_only_c");
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(c),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(f, vec![Term::constant(b), Term::constant(a)])],
    ));
    let forged = Formula::atom(Atom::Pred(p, vec![Term::constant(c)]));
    let verdict = verify_ac_superposition(
        &[source, target, associativity],
        &forged,
        VerificationLimits::default(),
        &HashSet::new(),
        &HashSet::new(),
    );
    assert!(
        matches!(
            verdict,
            KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
        ),
        "associativity alone authorized a permutation: {verdict:?}"
    );
}

#[test]
fn certifies_syntactic_target_instance_with_associativity_parent() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("rigid_assoc_f");
    let p = symbols.intern("rigid_assoc_p");
    let a = symbols.intern("rigid_assoc_a");
    let b = symbols.intern("rigid_assoc_b");
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            f,
            vec![Term::app(f, vec![Term::var(0), Term::var(1)]), Term::var(2)],
        ),
        Term::app(
            f,
            vec![Term::var(0), Term::app(f, vec![Term::var(1), Term::var(2)])],
        ),
    ));
    let source = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(a),
    ));
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(f, vec![Term::var(3), Term::constant(b)])],
    ));
    let forged = Formula::atom(Atom::Pred(p, vec![Term::constant(a)]));
    let verdict = verify_ac_superposition(
        &[source, target, associativity],
        &forged,
        VerificationLimits::default(),
        &HashSet::new(),
        &HashSet::new(),
    );
    // target x=a makes f(x,b) exactly the source side f(a,b).
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn certifies_grp179_node_c2012820_associative_subchain_unification() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let c19704 = lower(
        "cnf(c19704, plain, least_upper_bound(X5, multiply(X3, X5)) = multiply(least_upper_bound(identity, least_upper_bound(goal_d2, X3)), X5)).",
        &mut symbols,
    );
    let c36993 = lower(
        "cnf(c36993, plain, X3 = least_upper_bound(X3, multiply(goal_d2, multiply(goal_d0, X3)))).",
        &mut symbols,
    );
    let c4 = lower(
        "cnf(c4, axiom, least_upper_bound(least_upper_bound(X0, X1), X2) = least_upper_bound(X0, least_upper_bound(X1, X2))).",
        &mut symbols,
    );
    let c10 = lower(
        "cnf(c10, axiom, least_upper_bound(X0, X1) = least_upper_bound(X1, X0)).",
        &mut symbols,
    );
    let c12 = lower(
        "cnf(c12, axiom, greatest_lower_bound(X0, X1) = greatest_lower_bound(X1, X0)).",
        &mut symbols,
    );
    let c15 = lower(
        "cnf(c15, axiom, greatest_lower_bound(X0, greatest_lower_bound(X1, X2)) = greatest_lower_bound(greatest_lower_bound(X0, X1), X2)).",
        &mut symbols,
    );
    let c2012820 = lower(
        "cnf(c2012820, plain, X9 = multiply(least_upper_bound(identity, least_upper_bound(goal_d2, multiply(goal_d2, goal_d0))), X9)).",
        &mut symbols,
    );

    let mult = symbols.intern("multiply");
    let mut bg_assoc = HashSet::new();
    bg_assoc.insert(mult);

    let verdict = verify_ac_superposition(
        &[c19704, c36993, c4, c10, c12, c15],
        &c2012820,
        VerificationLimits::default(),
        &HashSet::new(),
        &bg_assoc,
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn certifies_associative_only_reassociation_superposition() {
    let mut symbols = SymbolTable::new();
    let mult = symbols.intern("assoc_mult");
    let p = symbols.intern("assoc_p");
    let a = symbols.intern("assoc_a");
    let b = symbols.intern("assoc_b");
    let c = symbols.intern("assoc_c");
    let d = symbols.intern("assoc_d");
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            mult,
            vec![
                Term::app(mult, vec![Term::var(0), Term::var(1)]),
                Term::var(2),
            ],
        ),
        Term::app(
            mult,
            vec![
                Term::var(0),
                Term::app(mult, vec![Term::var(1), Term::var(2)]),
            ],
        ),
    ));
    // source: mult(mult(a, b), c) = d
    let source = Formula::atom(Atom::eq(
        Term::app(
            mult,
            vec![
                Term::app(mult, vec![Term::constant(a), Term::constant(b)]),
                Term::constant(c),
            ],
        ),
        Term::constant(d),
    ));
    // target: p(mult(a, mult(b, c)))
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            mult,
            vec![
                Term::constant(a),
                Term::app(mult, vec![Term::constant(b), Term::constant(c)]),
            ],
        )],
    ));
    let conclusion = Formula::atom(Atom::Pred(p, vec![Term::constant(d)]));
    let verdict = verify_ac_superposition(
        &[source, target, associativity],
        &conclusion,
        VerificationLimits::default(),
        &HashSet::new(),
        &HashSet::new(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn certifies_associative_only_subset_superposition_preserving_operand_order() {
    let mut symbols = SymbolTable::new();
    let mult = symbols.intern("seq_mult");
    let p = symbols.intern("seq_p");
    let a = symbols.intern("seq_a");
    let b = symbols.intern("seq_b");
    let c = symbols.intern("seq_c");
    let d = symbols.intern("seq_d");
    let x = symbols.intern("seq_x");
    let associativity = Formula::atom(Atom::eq(
        Term::app(
            mult,
            vec![
                Term::app(mult, vec![Term::var(0), Term::var(1)]),
                Term::var(2),
            ],
        ),
        Term::app(
            mult,
            vec![
                Term::var(0),
                Term::app(mult, vec![Term::var(1), Term::var(2)]),
            ],
        ),
    ));
    // source: mult(b, c) = x
    let source = Formula::atom(Atom::eq(
        Term::app(mult, vec![Term::constant(b), Term::constant(c)]),
        Term::constant(x),
    ));
    // target: p(mult(a, mult(b, mult(c, d))))
    let target = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            mult,
            vec![
                Term::constant(a),
                Term::app(
                    mult,
                    vec![
                        Term::constant(b),
                        Term::app(mult, vec![Term::constant(c), Term::constant(d)]),
                    ],
                ),
            ],
        )],
    ));
    // Valid conclusion preserves order: p(mult(a, mult(x, d)))
    let valid_conclusion = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            mult,
            vec![
                Term::constant(a),
                Term::app(mult, vec![Term::constant(x), Term::constant(d)]),
            ],
        )],
    ));
    assert_eq!(
        verify_ac_superposition(
            &[source.clone(), target.clone(), associativity.clone()],
            &valid_conclusion,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );

    // Also test symmetric parent order (target first, source second)
    assert_eq!(
        verify_ac_superposition(
            &[target.clone(), source.clone(), associativity.clone()],
            &valid_conclusion,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );

    // Invalid conclusion with scrambled non-commutative operand order: p(mult(a, mult(d, x)))
    let scrambled = Formula::atom(Atom::Pred(
        p,
        vec![Term::app(
            mult,
            vec![
                Term::constant(a),
                Term::app(mult, vec![Term::constant(d), Term::constant(x)]),
            ],
        )],
    ));
    assert!(matches!(
        verify_ac_superposition(
            &[source, target, associativity],
            &scrambled,
            VerificationLimits::default(),
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn ac_terms_equal_mod_validates_exact_candidate_equivalence() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f_ac");
    let a = symbols.intern("a_ac");
    let b = symbols.intern("b_ac");
    let comm: HashSet<_> = [f].into_iter().collect();
    let assoc: HashSet<_> = [f].into_iter().collect();
    let limits = VerificationLimits::default();

    let t1 = Term::app(f, vec![Term::constant(a), Term::constant(b)]);
    let t2 = Term::app(f, vec![Term::constant(b), Term::constant(a)]);
    assert!(ac_terms_equal_mod(&t1, &t2, &comm, &assoc, limits));

    // Different terms do not match modulo AC
    let t3 = Term::app(f, vec![Term::constant(a), Term::constant(a)]);
    assert!(!ac_terms_equal_mod(&t1, &t3, &comm, &assoc, limits));
}

#[test]
fn ac_superposition_replay_reports_equivalence_budget_exhaustion() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let atom = |left, right| Literal {
        positive: true,
        atom: Atom::eq(left, right),
    };
    let left = vec![atom(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(a),
    )];
    let right = vec![atom(
        Term::app(f, vec![Term::constant(b), Term::constant(a)]),
        Term::constant(a),
    )];
    let commutative = [f].into_iter().collect();
    let limits = VerificationLimits {
        max_equivalence_steps: 0,
        ..VerificationLimits::default()
    };

    assert_eq!(
        ac_superposition_replay(&left, &right, &right, &commutative, &HashSet::new(), limits),
        AcReplay::BudgetExhausted
    );
}

#[test]
fn ac_superposition_replay_reports_unifier_budget_exhaustion() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f");
    let a = symbols.intern("a");
    let b = symbols.intern("b");
    let atom = |left, right| Literal {
        positive: true,
        atom: Atom::eq(left, right),
    };
    let left = vec![atom(
        Term::app(f, vec![Term::constant(a), Term::constant(b)]),
        Term::constant(a),
    )];
    let right = vec![atom(
        Term::app(f, vec![Term::constant(b), Term::constant(a)]),
        Term::constant(a),
    )];
    let commutative = [f].into_iter().collect();
    let limits = VerificationLimits {
        max_ac_unifier_steps: 0,
        ..VerificationLimits::default()
    };

    assert_eq!(
        ac_superposition_replay(&left, &right, &right, &commutative, &HashSet::new(), limits),
        AcReplay::BudgetExhausted
    );
}

#[test]
fn ac_superposition_surfaces_equivalence_budget_exhaustion() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f");
    let g = symbols.intern("g");
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let a = Term::constant(symbols.intern("a"));
    let b = Term::constant(symbols.intern("b"));
    let source = Formula::atom(Atom::eq(Term::app(g, vec![Term::var(0)]), Term::var(0)));
    let target = Formula::or(vec![
        Formula::atom(Atom::Pred(p, vec![Term::app(g, vec![a.clone()])])),
        Formula::atom(Atom::Pred(
            q,
            vec![Term::app(g, vec![Term::app(f, vec![b.clone(), a.clone()])])],
        )),
    ]);
    let conclusion = Formula::or(vec![
        Formula::atom(Atom::Pred(p, vec![a.clone()])),
        Formula::atom(Atom::Pred(
            q,
            vec![Term::app(g, vec![Term::app(f, vec![a.clone(), b.clone()])])],
        )),
    ]);
    let commutativity = Formula::atom(Atom::eq(
        Term::app(f, vec![Term::var(1), Term::var(2)]),
        Term::app(f, vec![Term::var(2), Term::var(1)]),
    ));
    let limits = VerificationLimits {
        max_equivalence_steps: 0,
        ..VerificationLimits::default()
    };

    assert!(matches!(
        verify_ac_superposition(
            &[source, target, commutativity],
            &conclusion,
            limits,
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Inconclusive(reason)
            if reason.contains("exhausted the AC-equivalence budget")
    ));
}

#[test]
fn ac_normalization_keeps_exact_match_when_ac_budget_is_zero() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower("cnf(source, plain, f(X,Y) = X).", &mut symbols);
    let conclusion = lower("cnf(conclusion, plain, f(X,Y) = X).", &mut symbols);
    let commutativity = lower("cnf(comm, axiom, f(X,Y) = f(Y,X)).", &mut symbols);
    let limits = VerificationLimits {
        max_equivalence_steps: 0,
        ..VerificationLimits::default()
    };

    assert_eq!(
        verify_ac_normalization(&[source, commutativity], &conclusion, limits),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_grp167_syntactic_superposition_target_instance() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower(
        "cnf(source, plain, positive_part(X) = least_upper_bound(X, identity)).",
        &mut symbols,
    );
    let target = lower(
        "cnf(target, plain, X = greatest_lower_bound(X, least_upper_bound(Y, X))).",
        &mut symbols,
    );
    let conclusion = lower(
        "cnf(conclusion, plain, identity = greatest_lower_bound(identity, positive_part(X))).",
        &mut symbols,
    );
    let lub_assoc = lower(
        "cnf(lub_assoc, axiom, least_upper_bound(least_upper_bound(X,Y),Z) = least_upper_bound(X,least_upper_bound(Y,Z))).",
        &mut symbols,
    );
    let lub_comm = lower(
        "cnf(lub_comm, axiom, least_upper_bound(X,Y) = least_upper_bound(Y,X)).",
        &mut symbols,
    );
    let glb_comm = lower(
        "cnf(glb_comm, axiom, greatest_lower_bound(X,Y) = greatest_lower_bound(Y,X)).",
        &mut symbols,
    );
    let glb_assoc = lower(
        "cnf(glb_assoc, axiom, greatest_lower_bound(greatest_lower_bound(X,Y),Z) = greatest_lower_bound(X,greatest_lower_bound(Y,Z))).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_superposition(
            &[source, target, lub_assoc, lub_comm, glb_comm, glb_assoc],
            &conclusion,
            VerificationLimits::default(),
            &std::collections::HashSet::new(),
            &std::collections::HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_ac_normalization_with_reversed_equality() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower(
        "cnf(source, axiom, least_upper_bound(X, greatest_lower_bound(X,Y)) = X).",
        &mut symbols,
    );
    let conclusion = lower(
        "cnf(conclusion, plain, X = least_upper_bound(X, greatest_lower_bound(X,Y))).",
        &mut symbols,
    );
    let lub_assoc = lower(
        "cnf(lub_assoc, axiom, least_upper_bound(least_upper_bound(X,Y),Z) = least_upper_bound(X,least_upper_bound(Y,Z))).",
        &mut symbols,
    );
    let lub_comm = lower(
        "cnf(lub_comm, axiom, least_upper_bound(X,Y) = least_upper_bound(Y,X)).",
        &mut symbols,
    );
    let glb_comm = lower(
        "cnf(glb_comm, axiom, greatest_lower_bound(X,Y) = greatest_lower_bound(Y,X)).",
        &mut symbols,
    );
    let glb_assoc = lower(
        "cnf(glb_assoc, axiom, greatest_lower_bound(greatest_lower_bound(X,Y),Z) = greatest_lower_bound(X,greatest_lower_bound(Y,Z))).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_normalization(
            &[source, lub_assoc, lub_comm, glb_comm, glb_assoc],
            &conclusion,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_ac_normalization_predicate_args() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower("cnf(source, plain, ~def(vplus(X5, X3), X5)).", &mut symbols);
    let conclusion = lower(
        "cnf(conclusion, plain, ~def(vplus(X3, X5), X5)).",
        &mut symbols,
    );
    let plus_comm = lower(
        "cnf(plus_comm, axiom, vplus(X1, X0) = vplus(X0, X1)).",
        &mut symbols,
    );
    let plus_assoc = lower(
        "cnf(plus_assoc, axiom, vplus(vplus(X0, X1), X2) = vplus(X0, vplus(X1, X2))).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_normalization(
            &[source, plus_comm, plus_assoc],
            &conclusion,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_ac_normalization_with_nested_lub_glb_terms() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower(
        "cnf(source, axiom, least_upper_bound(X, greatest_lower_bound(X,Y)) = X).",
        &mut symbols,
    );
    let conclusion = lower(
        "cnf(conclusion, plain, X = least_upper_bound(X, greatest_lower_bound(X,Y))).",
        &mut symbols,
    );
    let lub_assoc = lower(
        "cnf(lub_assoc, axiom, least_upper_bound(least_upper_bound(X,Y),Z) = least_upper_bound(X,least_upper_bound(Y,Z))).",
        &mut symbols,
    );
    let lub_comm = lower(
        "cnf(lub_comm, axiom, least_upper_bound(X,Y) = least_upper_bound(Y,X)).",
        &mut symbols,
    );
    let glb_comm = lower(
        "cnf(glb_comm, axiom, greatest_lower_bound(X,Y) = greatest_lower_bound(Y,X)).",
        &mut symbols,
    );
    let glb_assoc = lower(
        "cnf(glb_assoc, axiom, greatest_lower_bound(greatest_lower_bound(X,Y),Z) = greatest_lower_bound(X,greatest_lower_bound(Y,Z))).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_normalization(
            &[source, lub_assoc, lub_comm, glb_comm, glb_assoc],
            &conclusion,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_ac_normalization_with_nested_addition_reassociation() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower(
        "cnf(source, axiom, addition(multiplication(addition(X9,multiplication(X9,X1)),X8),multiplication(X9,X11)) = multiplication(X9,addition(addition(X8,multiplication(X1,X8)),X11))).",
        &mut symbols,
    );
    let conclusion = lower(
        "cnf(conclusion, plain, addition(multiplication(X9,X11),multiplication(addition(X9,multiplication(X9,X1)),X8)) = multiplication(X9,addition(X8,addition(multiplication(X1,X8),X11)))).",
        &mut symbols,
    );
    let add_assoc = lower(
        "cnf(add_assoc, axiom, addition(addition(X,Y),Z) = addition(X,addition(Y,Z))).",
        &mut symbols,
    );
    let add_comm = lower(
        "cnf(add_comm, axiom, addition(X,Y) = addition(Y,X)).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_normalization(
            &[source, add_assoc, add_comm],
            &conclusion,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_ac_normalization_with_nested_meet_reassociation() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let source = lower(
        "cnf(source, axiom, meet(X9,meet(X1,X9)) = meet(X9,meet(meet(X1,X9),join(X9,meet(X1,X9))))).",
        &mut symbols,
    );
    let conclusion = lower(
        "cnf(conclusion, plain, meet(X1,meet(X9,X9)) = meet(X1,meet(X9,meet(X9,join(X9,meet(X1,X9)))))).",
        &mut symbols,
    );
    let meet_assoc = lower(
        "cnf(meet_assoc, axiom, meet(meet(X,Y),Z) = meet(X,meet(Y,Z))).",
        &mut symbols,
    );
    let meet_comm = lower(
        "cnf(meet_comm, axiom, meet(X,Y) = meet(Y,X)).",
        &mut symbols,
    );

    assert_eq!(
        verify_ac_normalization(
            &[source, meet_assoc, meet_comm],
            &conclusion,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

fn flat_definition_problem() -> &'static str {
    "fof(src, axiom, q(a) | r(a)).\n\
         fof(nq, axiom, ~q(a)).\n\
         fof(nr, axiom, ~r(a))."
}

#[test]
fn certifies_definition_remainder_across_quantifier_boundary() {
    // SYO606+1 c102 shape: the defined block `(g & ![X]h(X))` places
    // the quantifier inside while the definition body `(g & h(X))`
    // generalises across it. The kernel floats the vacuous placement
    // outward before matching.
    let problem = "fof(src, axiom, ((g & ![X] : h(X)) | ![Y] : (k & m(Y)))).\n\
                       fof(ng, axiom, ~g).\n\
                       fof(nk, axiom, ~k).";
    let proof = "fof(src, axiom, ((g & ![X] : h(X)) | ![Y] : (k & m(Y))), file('problem.p', src)).\n\
                     fof(ng, axiom, ~g, file('problem.p', ng)).\n\
                     fof(nk, axiom, ~k, file('problem.p', nk)).\n\
                     fof(d1, definition, ![X] : (d1(X) <=> (g & h(X))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     fof(d2, definition, ![Y] : (d2(Y) <=> (k & m(Y))), introduced(definition, [new_symbols(definition, [d2])])).\n\
                     cnf(main, plain, d1(X) | d2(Y), inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(w1, plain, ~d1(X) | g, inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(w2, plain, ~d2(Y) | k, inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(r1, plain, ~d1(X), inference(resolution, [status(thm)], [w1,ng])).\n\
                     cnf(r2, plain, ~d2(Y), inference(resolution, [status(thm)], [w2,nk])).\n\
                     cnf(m1, plain, d2(Y), inference(resolution, [status(thm)], [main,r1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,r2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

/// Two definitions over blocks that are mirror images must each claim their
/// own block.
///
/// Once `And`/`Or` operands are compared as a multiset, `d0(x,y) <=>
/// ~a(x,y) & ~b(x,y)` and `d1(x,y) <=> ~b(x,y) & ~a(x,y)` both match *both*
/// blocks, so the greedy fold gives both blocks to whichever definition runs
/// first and the other never matches anything. Comparing operands in order
/// first keeps them apart. `GEO331+1` c211 and `GEO343+1` c155 are this
/// shape.
#[test]
fn mirror_image_definitions_each_claim_their_own_block() {
    let problem = "fof(src, axiom, ![X,Y,Z] : ((~a(X,Y) & ~b(X,Y)) | (~b(X,Z) & ~a(X,Z)))).\n\
                       fof(na, axiom, ![X,Y] : a(X,Y)).\n\
                       fof(nb, axiom, ![X,Z] : b(X,Z)).";
    let proof = "fof(src, axiom, ![X,Y,Z] : ((~a(X,Y) & ~b(X,Y)) | (~b(X,Z) & ~a(X,Z))), file('problem.p', src)).\n\
                     fof(na, axiom, ![X,Y] : a(X,Y), file('problem.p', na)).\n\
                     fof(nb, axiom, ![X,Z] : b(X,Z), file('problem.p', nb)).\n\
                     fof(d0, definition, ![X,Y] : (d0(X,Y) <=> (~a(X,Y) & ~b(X,Y))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     fof(d1, definition, ![X,Z] : (d1(X,Z) <=> (~b(X,Z) & ~a(X,Z))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     cnf(main, plain, d0(X,Y) | d1(X,Z), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
                     cnf(w0, plain, ~d0(X,Y) | ~a(X,Y), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
                     cnf(w1, plain, ~d1(X,Z) | ~b(X,Z), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
                     cnf(r0, plain, ~d0(X,Y), inference(resolution, [status(thm)], [w0,na])).\n\
                     cnf(r1, plain, ~d1(X,Z), inference(resolution, [status(thm)], [w1,nb])).\n\
                     cnf(m1, plain, d1(X,Z), inference(resolution, [status(thm)], [main,r0])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,r1])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

/// A `cnf_transformation` step whose cited definitions are *nested* must not
/// be rejected just because the matcher cannot place their bodies in the
/// source.
///
/// LCL660+1.020 c698 cites `d2`, whose body is stated in terms of `d1`
/// rather than over the source's own symbols, so no body matches the source
/// and the expansion cannot contain the goal clause. The kernel used to
/// report `Rejected` — "this proof is wrong" — for a step that is sound and
/// that the other two checkers could not decide either (both `Unknown`).
/// An incomplete substitution means the expansion is not the prover's
/// clause set, so its missing the goal says nothing: the verdict must be
/// `Inconclusive`.
#[test]
fn nested_definition_step_is_inconclusive_not_rejected() {
    let problem = "fof(src, axiom, ![X] : ((p(X) & ![Y] : q(X,Y)) | ![Z] : r(Z))).\n\
                       fof(np, axiom, ~p(c)).\n\
                       fof(nq, axiom, ![X] : ~q(X,c)).\n\
                       fof(nr, axiom, ![Z] : ~r(Z)).";
    // `d1`'s body is stated over `p`/`q`; `d2`'s body is stated in terms of
    // `d1`, which is exactly the nesting the prover emits.
    let proof = "fof(src, axiom, ![X] : ((p(X) & ![Y] : q(X,Y)) | ![Z] : r(Z)), file('problem.p', src)).\n\
                     fof(np, axiom, ~p(c), file('problem.p', np)).\n\
                     fof(nq, axiom, ![X] : ~q(X,c), file('problem.p', nq)).\n\
                     fof(nr, axiom, ![Z] : ~r(Z), file('problem.p', nr)).\n\
                     fof(d1, definition, ![X,Y] : (d1(X,Y) <=> (p(X) & q(X,Y))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     fof(d2, definition, ![X,Z] : (d2(X,Z) <=> (d1(X,c) | r(Z))), introduced(definition, [new_symbols(definition, [d2])])).\n\
                     cnf(main, plain, d2(X,Z), inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(w1, plain, ~d1(X,c) | p(X), inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(w2, plain, ~d2(X,Z) | r(Z), inference(cnf_transformation, [status(thm)], [src,d2,d1])).\n\
                     cnf(m1, plain, d1(c,c), inference(resolution, [status(thm)], [w1,np])).\n\
                     cnf(m2, plain, ~q(c,c), inference(resolution, [status(thm)], [m1,nq])).\n\
                     cnf(m3, plain, r(Z), inference(resolution, [status(thm)], [m2,w2])).\n\
                     cnf(m4, plain, d2(c,Z), inference(resolution, [status(thm)], [main,m1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m4,nr])).";
    let verdict = check(problem, proof);
    assert!(
        matches!(verdict, KernelVerdict::Inconclusive(_)),
        "an unmatchable definition body must not be reported as a bad proof, got {verdict:?}"
    );
    assert!(
        !matches!(verdict, KernelVerdict::Rejected(_)),
        "a sound step must never be rejected as wrong"
    );
}

/// The `Inconclusive` guard must not fire when every cited definition body
/// is matched, so a genuinely wrong CNF step is still rejected.
#[test]
fn wrong_goal_clause_over_matched_definitions_is_still_rejected() {
    let problem = "fof(src, axiom, ![X] : (p(X) | q(X))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nq, axiom, ![X] : ~q(X)).";
    // Both bodies match `src`, so the expansion is faithful and the goal
    // clause `p(X)` is simply not among its clauses.
    let proof = "fof(src, axiom, ![X] : (p(X) | q(X)), file('problem.p', src)).\n\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\n\
                     fof(nq, axiom, ![X] : ~q(X), file('problem.p', nq)).\n\
                     fof(d1, definition, ![X] : (d1(X) <=> p(X)), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     cnf(main, plain, d1(X), inference(cnf_transformation, [status(thm)], [src,d1])).\n\
                     cnf(w1, plain, ~d1(X) | p(X), inference(cnf_transformation, [status(thm)], [src,d1])).\n\
                     cnf(m1, plain, p(X), inference(resolution, [status(thm)], [w1,np])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,nq])).";
    assert!(
        matches!(check(problem, proof), KernelVerdict::Rejected(_)),
        "a goal clause absent from a faithful expansion is a real error"
    );
}

#[test]
fn certifies_shared_definition_remainder() {
    // GEO125+1 c176 shape: two definitions cover the two disjuncts
    // of one source block; the remainder keeps one literal from the
    // source alongside both defined heads.
    let problem = "fof(src, axiom, ![X,Y] : (~b(X,Y) | ((p(X,Y) & q(X,Y)) | (r(X,Y) & s(X,Y))))).\n\
                       fof(fb, axiom, b(c,d)).\n\
                       fof(fp, axiom, ~p(c,d)).\n\
                       fof(fr, axiom, ~r(c,d)).";
    let proof = "fof(src, axiom, ![X,Y] : (~b(X,Y) | ((p(X,Y) & q(X,Y)) | (r(X,Y) & s(X,Y)))), file('problem.p', src)).\n\
                     fof(fb, axiom, b(c,d), file('problem.p', fb)).\n\
                     fof(fp, axiom, ~p(c,d), file('problem.p', fp)).\n\
                     fof(fr, axiom, ~r(c,d), file('problem.p', fr)).\n\
                     fof(d0, definition, ![X,Y] : (d0(X,Y) <=> (p(X,Y) & q(X,Y))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     fof(d1, definition, ![X,Y] : (d1(X,Y) <=> (r(X,Y) & s(X,Y))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     cnf(main, plain, ~b(X,Y) | d0(X,Y) | d1(X,Y), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(w0, plain, ~d0(X,Y) | p(X,Y), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(w1, plain, ~d1(X,Y) | r(X,Y), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(m1, plain, d0(c,d) | d1(c,d), inference(resolution, [status(thm)], [main,fb])).\n\
                     cnf(m2, plain, d1(c,d) | p(c,d), inference(resolution, [status(thm)], [m1,w0])).\n\
                     cnf(m3, plain, d1(c,d), inference(resolution, [status(thm)], [m2,fp])).\n\
                     cnf(m4, plain, r(c,d), inference(resolution, [status(thm)], [m3,w1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m4,fr])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

/// UI-7 family 1, positive shape.
///
/// `GEO331+1` c355 / `GEO299+1` c522: the source carries two blocks whose
/// literals are the same in the same order, differing only in which source
/// variables they range over, and two definitions whose bodies are
/// textually identical. The fold cannot tell the blocks apart -- its own
/// `is_identity_mapping` test compares `VarId`s, and two independently
/// lowered formulas never share them -- so the greedy fold gives both
/// blocks to one definition and leaves the other unmatched.
///
/// The residue check decides it without that identity: it distributes the
/// goal over the source's disjunctions and only accepts a block that
/// abbreviates to the head arguments the goal actually names.
#[test]
fn certifies_definitions_over_structurally_identical_blocks() {
    let source = "![X0]: (![X1]: (![X2]: (![X7]: (\
             ( (~ron(X0,X2) & ~rinside(X0,X2)) | ![X5]: (rpoint(X5)) )\
           | ~rcircle(X7)\
           | (~ron(X1,X2) & ~rinside(X1,X2))\
           | ~rR(X2,X0,X1)\
           | rinside(X2,X0)\
         ))))";
    // Problem clauses that refute the goal one literal at a time. Written
    // as universally quantified units so that no constant ever appears in a
    // `cnf` conclusion, where TPTP reads a lowercase name as a variable and
    // the alpha-comparison would not line up.
    let leaves = [
        ("fron", "![X,Y]: (ron(X,Y))"),
        ("fnp", "![X]: (~rpoint(X))"),
        ("frp", "![X]: (rcircle(X))"),
        ("frr", "![X0,X1,X2]: (rR(X2,X0,X1))"),
        ("frin", "![X0,X2]: (~rinside(X2,X0))"),
    ];
    let mut problem = format!("fof(src, axiom, {source}).\n");
    let mut cited = format!("fof(src, axiom, {source}, file('problem.p', src)).\n");
    for (name, body) in leaves {
        problem.push_str(&format!("fof({name}, axiom, {body}).\n"));
        cited.push_str(&format!(
            "fof({name}, axiom, {body}, file('problem.p', {name})).\n"
        ));
    }
    let proof = format!(
        "{cited}\
             fof(d0, definition, ![X0]: (![X2]: ((d0(X0,X2) <=> (~ron(X0,X2) & ~rinside(X0,X2))))), introduced(definition, [new_symbols(definition, [d0])])).\n\
             fof(d1, definition, ![X1]: (![X2]: ((d1(X1,X2) <=> (~ron(X1,X2) & ~rinside(X1,X2))))), introduced(definition, [new_symbols(definition, [d1])])).\n\
             cnf(main, plain, d0(X0,X2) | rpoint(X5) | ~rcircle(X7) | d1(X1,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
             cnf(w0, plain, ~d0(X0,X2) | ~ron(X0,X2), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
             cnf(w1, plain, ~d1(X1,X2) | ~ron(X1,X2), inference(cnf_transformation, [status(thm)], [src,d0,d1])).\n\
             cnf(m1, plain, ~d0(X0,X2), inference(resolution, [status(thm)], [w0,fron])).\n\
             cnf(m2, plain, ~d1(X1,X2), inference(resolution, [status(thm)], [w1,fron])).\n\
             cnf(r1, plain, rpoint(X5) | ~rcircle(X7) | d1(X1,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [main,m1])).\n\
             cnf(r2, plain, ~rcircle(X7) | d1(X1,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [r1,fnp])).\n\
             cnf(r3, plain, d1(X1,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [r2,frp])).\n\
             cnf(r4, plain, d1(X1,X2) | rinside(X2,X0), inference(resolution, [status(thm)], [r3,frr])).\n\
             cnf(r5, plain, d1(X1,X2), inference(resolution, [status(thm)], [r4,frin])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [r5,m2]))."
    );
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
}

/// A definition the cited source cannot match must never be placed.
///
/// Two definitions with textually identical bodies both match either
/// identical block, and the kernel cannot tell the blocks apart. What it
/// *can* refuse is a definition whose body matches nothing: `d2`'s body is
/// about `sq`, which the source never mentions, so no clause derived here
/// can carry `d2(X0,X2)`.
///
/// The step is not a consequence either. A `definition` node is an equation,
/// not an assertion, so nothing here forces `d2`; a model with block A and
/// block B both false and `sq` false falsifies the goal while satisfying the
/// source.
///
/// (A goal that puts *both* identically-bodied heads at the same arguments
/// is a different matter: the prenex makes the two disjuncts range over
/// independent copies, so `d0(u,v) | d1(w,z)` holds for all `u,v,w,z` and
/// every such goal follows. That is why this test pins the unmatchable
/// definition rather than a mismatched block.)
#[test]
fn refuses_definition_that_no_source_block_matches() {
    let source = "![X0]: (![X1]: (![X2]: (![X7]: (\
             ( (~ron(X0,X2) & ~rinside(X0,X2)) | ![X5]: (rpoint(X5)) )\
           | ~rcircle(X7)\
           | (~ron(X1,X2) & ~rinside(X1,X2))\
           | ~rR(X2,X0,X1)\
           | rinside(X2,X0)\
         ))))";
    let leaves = [
        ("fron", "![X,Y]: (ron(X,Y))"),
        ("fnp", "![X]: (~rpoint(X))"),
        ("frp", "![X]: (rcircle(X))"),
        ("frr", "![X0,X1,X2]: (rR(X2,X0,X1))"),
        ("frin", "![X0,X2]: (~rinside(X2,X0))"),
    ];
    let mut problem = format!("fof(src, axiom, {source}).\n");
    let mut cited = format!("fof(src, axiom, {source}, file('problem.p', src)).\n");
    for (name, body) in leaves {
        problem.push_str(&format!("fof({name}, axiom, {body}).\n"));
        cited.push_str(&format!(
            "fof({name}, axiom, {body}, file('problem.p', {name})).\n"
        ));
    }
    let proof = format!(
        "{cited}\
             fof(d0, definition, ![X0]: (![X2]: ((d0(X0,X2) <=> (~ron(X0,X2) & ~rinside(X0,X2))))), introduced(definition, [new_symbols(definition, [d0])])).\n\
             fof(d1, definition, ![X1]: (![X2]: ((d1(X1,X2) <=> (~ron(X1,X2) & ~rinside(X1,X2))))), introduced(definition, [new_symbols(definition, [d1])])).\n\
             fof(d2, definition, ![X0]: (![X2]: ((d2(X0,X2) <=> (~sq(X0,X2) & ~sinside(X0,X2))))), introduced(definition, [new_symbols(definition, [d2])])).\n\
             cnf(main, plain, d0(X0,X2) | rpoint(X5) | ~rcircle(X7) | d1(X1,X2) | d2(X0,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(cnf_transformation, [status(thm)], [src,d2,d1,d0])).\n\
             cnf(w0, plain, ~d0(X0,X2) | ~ron(X0,X2), inference(cnf_transformation, [status(thm)], [src,d2,d1,d0])).\n\
             cnf(w1, plain, ~d1(X1,X2) | ~ron(X1,X2), inference(cnf_transformation, [status(thm)], [src,d2,d1,d0])).\n\
             cnf(m1, plain, ~d0(X0,X2), inference(resolution, [status(thm)], [w0,fron])).\n\
             cnf(m2, plain, ~d1(X1,X2), inference(resolution, [status(thm)], [w1,fron])).\n\
             cnf(r1, plain, rpoint(X5) | ~rcircle(X7) | d1(X1,X2) | d2(X0,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [main,m1])).\n\
             cnf(r2, plain, ~rcircle(X7) | d1(X1,X2) | d2(X0,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [r1,fnp])).\n\
             cnf(r3, plain, d1(X1,X2) | d2(X0,X2) | ~rR(X2,X0,X1) | rinside(X2,X0), inference(resolution, [status(thm)], [r2,frp])).\n\
             cnf(r4, plain, d1(X1,X2) | d2(X0,X2) | rinside(X2,X0), inference(resolution, [status(thm)], [r3,frr])).\n\
             cnf(r5, plain, d1(X1,X2) | d2(X0,X2), inference(resolution, [status(thm)], [r4,frin])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [r5,m2]))."
    );
    let verdict = check(&problem, &proof);
    assert!(
        !matches!(verdict, KernelVerdict::Certified),
        "a goal naming a definition the source cannot match must never certify, got {verdict:?}"
    );
}

/// A definition's bound variable must not be matched against the goal's
/// free variables.
///
/// `d0(X) <=> (p(X) | ![Y] q(X,Y))` states more than the source's
/// `p(X) | ![Y] (q(X,Y) | r(Y))`: the source is satisfied by `p`, `q` and
/// `r` all false, while `d0(X)` is then false. Only a check that confused
/// the body's bound `Y` with a free variable of the matrix could place the
/// fold and read `d0(X)` off it.
#[test]
fn refuses_definition_bound_variable_matched_as_a_free_variable() {
    let source = "![X]: (p(X) | ![Y]: (q(X,Y) | r(Y)))";
    let problem = format!(
        "fof(src, axiom, {source}).\n\
             fof(nd, axiom, ![X]: (~d0(X))).\n\
             fof(bot0, axiom, ![X]: (~p(X)))."
    );
    let proof = format!(
        "fof(src, axiom, {source}, file('problem.p', src)).\n\
             fof(nd, axiom, ![X]: (~d0(X)), file('problem.p', nd)).\n\
             fof(bot0, axiom, ![X]: (~p(X)), file('problem.p', bot0)).\n\
             fof(d0, definition, ![X]: ((d0(X) <=> (p(X) | ![Y]: q(X,Y)))), introduced(definition, [new_symbols(definition, [d0])])).\n\
             cnf(main, plain, d0(X), inference(cnf_transformation, [status(thm)], [src,d0])).\n\
             cnf(r1, plain, $false, inference(resolution, [status(thm)], [main,nd])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [r1,bot0]))."
    );
    let verdict = check(&problem, &proof);
    assert!(
        !matches!(verdict, KernelVerdict::Certified),
        "a definition whose bound variable was read as free must never certify, got {verdict:?}"
    );
}

/// UI-7 family 2 shape, and the reason a ceiling cannot help.
///
/// `ALG127+1` c199: an eight-way case split whose expansion is eight
/// clauses, four of which the prover replaced by definitions, and a goal
/// that is the disjunction of those four heads. The goal is a *weakening*
/// of each of the four unit clauses, so the cited parents entail it -- but
/// it is not one of them, which is why expand-and-look cannot see it.
///
/// The definitions' bodies have two conjuncts each, so the fold only lands
/// on the four blocks it matches and the goal's four heads are each
/// unambiguous. Both `max_expansion_clauses` settings in the two tests
/// below are smaller than the expansion, which is what makes them evidence
/// that no expansion took place.
fn case_split_goal_problem_and_proof() -> (String, String) {
    let blocks = (0..8)
        .map(|i| format!("(p{i} & q{i})"))
        .collect::<Vec<_>>()
        .join(" | ");
    let source = format!("({blocks})");
    let mut problem = format!("fof(src, axiom, {source}).\n");
    let mut leaves = format!("fof(src, axiom, {source}, file('problem.p', src)).\n");
    for i in 0..4 {
        problem.push_str(&format!("fof(fp{i}, axiom, ~p{i}).\n"));
        leaves.push_str(&format!(
            "fof(fp{i}, axiom, ~p{i}, file('problem.p', fp{i})).\n"
        ));
    }
    let mut steps = String::new();
    for i in 0..4 {
        steps.push_str(&format!(
                "fof(d{i}, definition, (d{i} <=> (p{i} & q{i})), introduced(definition, [new_symbols(definition, [d{i}])])).\n"
            ));
    }
    let cited = (0..4)
        .rev()
        .map(|i| format!("d{i}"))
        .collect::<Vec<_>>()
        .join(",");
    steps.push_str(&format!(
            "cnf(main, plain, d0 | d1 | d2 | d3, inference(cnf_transformation, [status(thm)], [src,{cited}])).\n"
        ));
    for i in 0..4 {
        steps.push_str(&format!(
                "cnf(w{i}, plain, ~d{i} | p{i}, inference(cnf_transformation, [status(thm)], [src,{cited}])).\n"
            ));
        steps.push_str(&format!(
            "cnf(m{i}, plain, ~d{i}, inference(resolution, [status(thm)], [w{i},fp{i}])).\n"
        ));
    }
    steps.push_str(
        "cnf(r1, plain, d1 | d2 | d3, inference(resolution, [status(thm)], [main,m0])).\n",
    );
    steps.push_str("cnf(r2, plain, d2 | d3, inference(resolution, [status(thm)], [r1,m1])).\n");
    steps.push_str("cnf(r3, plain, d3, inference(resolution, [status(thm)], [r2,m2])).\n");
    steps.push_str("cnf(bot, plain, $false, inference(resolution, [status(thm)], [r3,m3])).\n");
    (problem, format!("{leaves}{steps}"))
}

#[test]
fn certifies_case_split_goal_without_full_source_expansion() {
    let (problem, proof) = case_split_goal_problem_and_proof();
    let problem = mrs_tptp::parse_tptp(&problem).expect("problem parses");
    let proof = mrs_tptp::parse_tptp(&proof).expect("proof parses");
    let limits = VerificationLimits {
        max_expansion_clauses: 2,
        ..VerificationLimits::default()
    };
    assert_eq!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Certified,
        "goal-directed residue matching handles the case split within its budget"
    );
}

#[test]
fn certifies_small_conjunct_when_residue_budget_is_exhausted() {
    let mut combinatorial = Vec::new();
    for i in 1..=20 {
        combinatorial.push(format!("(c{i} & d{i})"));
    }
    let combinatorial = combinatorial.join(" | ");
    let problem = format!(
        "fof(src, axiom, (p(a) | q(a)) & ({combinatorial})).\n\
             fof(np, axiom, ~p(a)).\n\
             fof(nq, axiom, ~q(a))."
    );
    let proof = format!(
        "fof(src, axiom, (p(a) | q(a)) & ({combinatorial}), file('problem.p', src)).\n\
             fof(np, axiom, ~p(a), file('problem.p', np)).\n\
             fof(nq, axiom, ~q(a), file('problem.p', nq)).\n\
             cnf(main, plain, p(a) | q(a), inference(cnf_transformation, [status(thm)], [src])).\n\
             cnf(m1, plain, q(a), inference(resolution, [status(thm)], [main, np])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1, nq]))."
    );
    let problem = parse_tptp(&problem).expect("problem parses");
    let proof = parse_tptp(&proof).expect("proof parses");
    let limits = VerificationLimits {
        max_expansion_clauses: 100,
        max_residue_steps: 0,
        ..VerificationLimits::default()
    };
    assert_eq!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Certified,
        "the first conjunct yields the goal without expanding its explosive sibling"
    );
}

/// Neither a resource ceiling nor an exhausted search may stand in for a
/// decision.
///
/// The `max_expansion_clauses: 2` case above certifies; with the residue
/// budget set to zero the same proof must *not*, and it must not do so
/// because the search ran out of room. Raising `max_expansion_clauses` to
/// cover the whole source does not change that: the expansion still does
/// not contain the goal, so the step is refused rather than certified by a
/// limit.
#[test]
fn exhausted_residue_search_never_certifies() {
    let (problem, proof) = case_split_goal_problem_and_proof();
    let problem = mrs_tptp::parse_tptp(&problem).expect("problem parses");
    let proof = mrs_tptp::parse_tptp(&proof).expect("proof parses");
    for (name, limits) in [
        (
            "residue budget exhausted",
            VerificationLimits {
                max_expansion_clauses: 2,
                max_residue_steps: 0,
                ..VerificationLimits::default()
            },
        ),
        (
            "expansion ceiling raised instead",
            VerificationLimits {
                max_expansion_clauses: 100_000,
                max_residue_steps: 0,
                ..VerificationLimits::default()
            },
        ),
    ] {
        let verdict = verify_strict(&problem, &proof, limits);
        assert!(
            !matches!(verdict, KernelVerdict::Certified),
            "{name}: an exhausted check must stay fail-closed, got {verdict:?}"
        );
    }
}

/// Wide CNF clauses stay checkable when each goal literal is forced onto one
/// source disjunct (ALG196+1 c3916 shape). The residue split has 30 literals,
/// above the old 20-literal total cap, but no optional branching: each part
/// produces a distinct literal and the substitution is forced.
fn wide_forced_split_problem_and_proof(forged: bool) -> (String, String) {
    let mut atoms = (0..24).map(|i| format!("a{i}")).collect::<Vec<_>>();
    if forged {
        atoms[23] = "a_fake".to_string();
    }
    let mut source_parts = (0..24).map(|i| format!("a{i}")).collect::<Vec<_>>();
    source_parts.extend([
        "(p0 & q0)".to_string(),
        "(p1 & q1)".to_string(),
        "(p2 & q2)".to_string(),
    ]);
    let source = source_parts.join(" | ");
    let goal_literals = atoms
        .iter()
        .cloned()
        .chain(["d0".to_string(), "d1".to_string(), "d2".to_string()])
        .collect::<Vec<_>>();
    let goal = goal_literals.join(" | ");

    let mut problem = format!("fof(src, axiom, {source}).\n");
    for (i, atom) in atoms.iter().enumerate() {
        problem.push_str(&format!("fof(neg_a{i}, axiom, ~{atom}).\n"));
    }
    for i in 0..3 {
        problem.push_str(&format!("fof(n_p{i}, axiom, ~p{i}).\n"));
    }

    let mut proof = format!(
        "fof(src, axiom, {source}, file('problem.p', src)).\n\
         fof(d0, definition, (d0 <=> (p0 & q0)), introduced(definition, [new_symbols(definition, [d0])])).\n\
         fof(d1, definition, (d1 <=> (p1 & q1)), introduced(definition, [new_symbols(definition, [d1])])).\n\
         fof(d2, definition, (d2 <=> (p2 & q2)), introduced(definition, [new_symbols(definition, [d2])])).\n"
    );
    for (i, atom) in atoms.iter().enumerate() {
        proof.push_str(&format!(
            "fof(neg_a{i}, axiom, ~{atom}, file('problem.p', neg_a{i})).\n"
        ));
    }
    for i in 0..3 {
        proof.push_str(&format!(
            "fof(n_p{i}, axiom, ~p{i}, file('problem.p', n_p{i})).\n\
             cnf(dir{i}, plain, ~d{i} | p{i}, inference(cnf_transformation, [status(thm)], [d{i}])).\n"
        ));
    }
    proof.push_str(&format!(
        "cnf(main, plain, {goal}, inference(cnf_transformation, [status(thm)], [src,d0,d1,d2])).\n"
    ));

    // Discharge the wide clause one literal at a time.
    let mut previous = "main".to_string();
    for (i, _) in atoms.iter().enumerate() {
        let remaining = goal_literals[i + 1..].join(" | ");
        let name = format!("r{i}");
        proof.push_str(&format!(
            "cnf({name}, plain, {remaining}, inference(resolution, [status(thm)], [{previous},neg_a{i}])).\n"
        ));
        previous = name;
    }
    for i in 0..3 {
        let after_def = format!("dir{i}");
        let name = format!("q{i}a");
        let remaining_from_dirs = goal_literals
            .iter()
            .skip(atoms.len() + i + 1)
            .cloned()
            .collect::<Vec<_>>();
        let mut conclusion = remaining_from_dirs;
        conclusion.push(format!("p{i}"));
        proof.push_str(&format!(
            "cnf({name}, plain, {}, inference(resolution, [status(thm)], [{previous},{after_def}])).\n",
            conclusion.join(" | ")
        ));
        let name = format!("q{i}b");
        let remaining_defs = goal_literals
            .iter()
            .skip(atoms.len() + i + 1)
            .cloned()
            .collect::<Vec<_>>();
        let conclusion = if remaining_defs.is_empty() {
            "$false".to_string()
        } else {
            remaining_defs.join(" | ")
        };
        proof.push_str(&format!(
            "cnf({name}, plain, {conclusion}, inference(resolution, [status(thm)], [q{i}a,n_p{i}])).\n"
        ));
        previous = name;
    }
    (problem, proof)
}

#[test]
fn certifies_wide_forced_disjunction_split() {
    let (problem, proof) = wide_forced_split_problem_and_proof(false);
    let problem = parse_tptp(&problem).expect("problem parses");
    let proof = parse_tptp(&proof).expect("proof parses");
    assert_eq!(
        verify_strict(
            &problem,
            &proof,
            VerificationLimits {
                max_expansion_clauses: 0,
                ..VerificationLimits::default()
            }
        ),
        KernelVerdict::Certified,
        "the residue check must certify forced wide splits without expanding"
    );
}

#[test]
fn rejects_wide_forced_split_with_a_forged_literal() {
    let (problem, proof) = wide_forced_split_problem_and_proof(true);
    assert!(
        matches!(check(&problem, &proof), KernelVerdict::Rejected(_)),
        "a wide clause with a literal absent from the source must be rejected"
    );
}

#[test]
fn residue_memo_hit_replays_the_substitution() {
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let x = Term::var(0);
    let y = Term::var(1);
    let z = Term::var(2);
    let p_of_x = Formula::atom(Atom::Pred(p, vec![x.clone()]));
    let q_of_x = Formula::atom(Atom::Pred(q, vec![x.clone()]));
    let goal = vec![
        Literal {
            positive: true,
            atom: Atom::Pred(p, vec![y.clone()]),
        },
        Literal {
            positive: true,
            atom: Atom::Pred(q, vec![z]),
        },
    ];
    let mut search = ResidueSearch {
        definitions: &[],
        spent: 0,
        max_steps: 100,
        producible: HashMap::new(),
        suffix: HashMap::new(),
        produces_any: HashMap::new(),
        results: HashMap::new(),
        substitution: Vec::new(),
    };

    assert_eq!(
        residue_covers(&p_of_x, &[0], &goal, &mut search),
        Some(true)
    );
    assert_eq!(search.substitution, vec![(0, y.clone())]);

    // Repeat the same question from the same incoming substitution so it
    // is answered from the memo table. The successful bindings must be
    // restored just as they were by the original traversal.
    search.substitution.clear();
    assert_eq!(
        residue_covers(&p_of_x, &[0], &goal, &mut search),
        Some(true)
    );
    assert_eq!(search.substitution, vec![(0, y)]);

    // A later group using the same source variable must observe that
    // binding; it cannot independently instantiate x to a different goal
    // variable.
    assert_eq!(
        residue_covers(&q_of_x, &[1], &goal, &mut search),
        Some(false)
    );
}

/// A goal clause that is not a consequence of its source and definitions is
/// still a real error, not an undecidable one.
///
/// The definition matches the source exactly, so the expansion is faithful
/// and its not containing the goal is a fact about the proof.
#[test]
fn residue_check_does_not_hide_a_goal_that_is_not_a_consequence() {
    let problem = "fof(src, axiom, ![X]: (p(X) & q(X))).\n\
                       fof(nd, axiom, ![X]: (~d0(X))).\n\
                       fof(nr, axiom, ![X]: (~r(X))).";
    let proof = "fof(src, axiom, ![X]: (p(X) & q(X)), file('problem.p', src)).\n\
                     fof(nd, axiom, ![X]: (~d0(X)), file('problem.p', nd)).\n\
                     fof(nr, axiom, ![X]: (~r(X)), file('problem.p', nr)).\n\
                     fof(d0, definition, ![X]: ((d0(X) <=> (p(X) & q(X)))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     cnf(main, plain, d0(X) | r(X), inference(cnf_transformation, [status(thm)], [src,d0])).\n\
                     cnf(r1, plain, d0(X), inference(resolution, [status(thm)], [main,nr])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r1,nd])).";
    assert!(
        matches!(check(problem, proof), KernelVerdict::Rejected(_)),
        "a goal outside the faithful expansion is a bad proof and must be rejected"
    );
}

#[test]
fn certifies_symmetric_definition_blocks() {
    // GEO125+1 c176 shape: two definitions cover symmetric blocks;
    // each block must be claimed by its own (identity-matching)
    // definition, not cross-matched by permutation.
    let problem = "fof(src, axiom, ![X0]: (![X1]: (![X2]: (![X3]: (((~(between_o(X0, X1, X2, X3)) | ((ordered_by(X0, X3, X2) & ordered_by(X0, X2, X1)) | (ordered_by(X0, X2, X3) & ordered_by(X0, X1, X2)))) & (between_o(X0, X1, X2, X3) | ((~(ordered_by(X0, X3, X2)) | ~(ordered_by(X0, X2, X1))) & (~(ordered_by(X0, X2, X3)) | ~(ordered_by(X0, X1, X2))))))))))).\n\
                       fof(fb, axiom, between_o(a,b,c,d)).\n\
                       fof(f1, axiom, ~ordered_by(a,d,c)).\n\
                       fof(f2, axiom, ~ordered_by(a,c,d)).";
    let proof = "fof(src, axiom, ![X0]: (![X1]: (![X2]: (![X3]: (((~(between_o(X0, X1, X2, X3)) | ((ordered_by(X0, X3, X2) & ordered_by(X0, X2, X1)) | (ordered_by(X0, X2, X3) & ordered_by(X0, X1, X2)))) & (between_o(X0, X1, X2, X3) | ((~(ordered_by(X0, X3, X2)) | ~(ordered_by(X0, X2, X1))) & (~(ordered_by(X0, X2, X3)) | ~(ordered_by(X0, X1, X2)))))))))), file('problem.p', src)).\n\
                     fof(fb, axiom, between_o(a,b,c,d), file('problem.p', fb)).\n\
                     fof(f1, axiom, ~ordered_by(a,d,c), file('problem.p', f1)).\n\
                     fof(f2, axiom, ~ordered_by(a,c,d), file('problem.p', f2)).\n\
                     fof(d0, definition, ![X0]: (![X1]: (![X2]: (![X3]: ((def_between_o_defn_0(X0, X1, X2, X3) <=> (ordered_by(X0, X3, X2) & ordered_by(X0, X2, X1))))))), introduced(definition, [new_symbols(definition, [def_between_o_defn_0])])).\n\
                     fof(d1, definition, ![X0]: (![X1]: (![X2]: (![X3]: ((def_between_o_defn_1(X0, X1, X2, X3) <=> (ordered_by(X0, X2, X3) & ordered_by(X0, X1, X2))))))), introduced(definition, [new_symbols(definition, [def_between_o_defn_1])])).\n\
                     cnf(main, plain, ~between_o(X0, X1, X2, X3) | def_between_o_defn_0(X0, X1, X2, X3) | def_between_o_defn_1(X0, X1, X2, X3), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(w0, plain, ~def_between_o_defn_0(X0,X1,X2,X3) | ordered_by(X0,X3,X2), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(w1, plain, ~def_between_o_defn_1(X0,X1,X2,X3) | ordered_by(X0,X2,X3), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(m1, plain, def_between_o_defn_0(a,b,c,d) | def_between_o_defn_1(a,b,c,d), inference(resolution, [status(thm)], [main,fb])).\n\
                     cnf(m2, plain, def_between_o_defn_1(a,b,c,d) | ordered_by(a,d,c), inference(resolution, [status(thm)], [m1,w0])).\n\
                     cnf(m3, plain, def_between_o_defn_1(a,b,c,d), inference(resolution, [status(thm)], [m2,f1])).\n\
                     cnf(m4, plain, ordered_by(a,c,d), inference(resolution, [status(thm)], [m3,w1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m4,f2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_definition_piece_without_expanding_huge_source() {
    // ALG102+1 c103 shape: the goal is a definition direction
    // clause (`~def | <conjunct piece>`), while the cited source is
    // a 17-way case split whose full distribution (2^17 clauses)
    // exceeds strict limits. Checking direction clauses first
    // certifies without expanding the source at all.
    let mut disjuncts = Vec::new();
    for i in 1..=17 {
        disjuncts.push(format!("(a{i} & b{i})"));
    }
    let source = disjuncts.join(" | ");
    let problem = format!(
        "fof(src, axiom, {source}).\n\
             fof(na, axiom, ~a1).\n\
             fof(pa, axiom, a1).\n\
             fof(pb, axiom, b1)."
    );
    let proof = format!(
        "fof(src, axiom, {source}, file('problem.p', src)).\n\
             fof(d, definition, (def0 <=> (a1 & b1)), introduced(definition, [new_symbols(definition, [def0])])).\n\
             fof(na, axiom, ~a1, file('problem.p', na)).\n\
             fof(pa, axiom, a1, file('problem.p', pa)).\n\
             fof(pb, axiom, b1, file('problem.p', pb)).\n\
             cnf(w, plain, ~def0 | a1, inference(cnf_transformation, [status(thm)], [src,d])).\n\
             cnf(v, plain, def0 | ~a1 | ~b1, inference(cnf_transformation, [status(thm)], [src,d])).\n\
             cnf(m1, plain, ~def0, inference(resolution, [status(thm)], [w,na])).\n\
             cnf(m2, plain, ~a1 | ~b1, inference(resolution, [status(thm)], [m1,v])).\n\
             cnf(m3, plain, ~b1, inference(resolution, [status(thm)], [m2,pa])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [m3,pb]))."
    );
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
}

#[test]
fn skips_definition_replacement_loop_without_definitions() {
    // LCL642+1.010 c246 shape: a huge definition-free source whose
    // vacuous quantifier placements need more hoist passes than the
    // shared 64-step replacement budget, failing the old path even
    // though no definition is cited at all. The goal is one ground
    // unit conjunct of the source.
    let mut conjuncts = vec!["ptarget".to_string()];
    for i in 1..=70 {
        conjuncts.push(format!("![X{i}] : (r{i} | ~p{i})"));
    }
    let source = conjuncts.join(" & ");
    let problem = format!("fof(src, axiom, {source}).\nfof(n, axiom, ~ptarget).");
    let proof = format!(
        "fof(src, axiom, {source}, file('problem.p', src)).\n\
             fof(n, axiom, ~ptarget, file('problem.p', n)).\n\
             cnf(w, plain, ptarget, inference(cnf_transformation, [status(thm)], [src])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [w,n]))."
    );
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
}

#[test]
fn factored_definition_directions_survive_explosive_converse() {
    // SEV678+1 c14914 shape: 17 Horn conjuncts whose converse
    // distributes to 2^17 clauses, so the direct IFF expansion
    // returns None. The forward (`~head | <conjunct piece>`) clauses
    // must still come back.
    let mut symbols = SymbolTable::new();
    let head_symbol = symbols.intern("d0");
    let mut parts = Vec::new();
    for i in 0..17 {
        let left = symbols.intern(&format!("t{i}"));
        let right = symbols.intern(&format!("p{i}"));
        parts.push(Formula::or(vec![
            Formula::neg(Formula::atom(Atom::Pred(left, vec![]))),
            Formula::atom(Atom::Pred(right, vec![])),
        ]));
    }
    let head = Atom::Pred(head_symbol, vec![]);
    let definition = CoreDefinition {
        head: head.clone(),
        rhs: Formula::and(parts),
        var_names: HashMap::new(),
    };
    let directions = definition_direction_clauses(&definition, VerificationLimits::default())
        .expect("forward pieces survive an explosive converse");
    // One (~d0 | ~t9 | p9) piece; the converse is skipped best-effort.
    assert_eq!(directions.len(), 17);
    let target_t = Atom::Pred(symbols.intern("t9"), vec![]);
    let target_p = Atom::Pred(symbols.intern("p9"), vec![]);
    assert!(directions.iter().any(|clause| clause.len() == 3
        && !clause[0].positive
        && clause[0].atom == head
        && !clause[1].positive
        && clause[1].atom == target_t
        && clause[2].positive
        && clause[2].atom == target_p));
}

#[test]
fn bounded_definition_nnf_rejects_explosive_iff_before_materializing() {
    // A small nested IFF tree has exponential NNF growth; the bounded
    // conversion must stop before building the full cross-product.
    let atom = |symbol| Formula::atom(Atom::Pred(symbol, vec![]));
    let mut symbols = SymbolTable::new();
    let a = atom(symbols.intern("a"));
    let b = atom(symbols.intern("b"));
    let mut nested = a;
    for _ in 0..12 {
        nested = Formula::iff(nested, b.clone());
    }
    assert!(to_nnf_bounded(&nested, 256, 256).is_none());
    assert!(to_nnf_bounded(&nested, 100_000, 256).is_some());
}

fn nnf_test_atom(symbols: &mut SymbolTable, name: &str) -> Formula {
    Formula::atom(Atom::Pred(symbols.intern(name), Vec::new()))
}

#[test]
fn goal_directed_nnf_handles_deep_linear_and_supported_connective_shapes() {
    let mut symbols = SymbolTable::new();
    let p = nnf_test_atom(&mut symbols, "nnf_p");
    let q = nnf_test_atom(&mut symbols, "nnf_q");
    let r = nnf_test_atom(&mut symbols, "nnf_r");

    // A 320-deep linear tree exceeds the current NNF converter's formula
    // depth allowance, while its NNF is the same tree and costs linear
    // work. This mirrors the depth shape of the ICU sources.
    let mut deep = p.clone();
    for _ in 0..320 {
        deep = Formula::and(vec![deep, q.clone()]);
    }
    assert_eq!(
        verify_nnf(&[deep.clone()], &deep, VerificationLimits::default()),
        KernelVerdict::Certified
    );

    // Cover negation polarity, implication, biconditional duplication,
    // and quantifier polarity with the ordinary bounded converter as the
    // positive oracle for shapes that fit its explicit bounds.
    for (index, source) in [
        Formula::neg(Formula::or(vec![p.clone(), q.clone()])),
        Formula::implies(p.clone(), Formula::neg(q.clone())),
        Formula::iff(Formula::implies(p.clone(), q.clone()), r.clone()),
        // Negating an IFF changes both disjunctions in the expanded NNF;
        // keep this separate from the positive IFF case above.
        Formula::neg(Formula::iff(p.clone(), q.clone())),
        Formula::forall(
            7,
            Formula::implies(
                Formula::atom(Atom::Pred(symbols.intern("nnf_bound"), vec![Term::var(7)])),
                Formula::exists(
                    8,
                    Formula::atom(Atom::Pred(
                        symbols.intern("nnf_pair"),
                        vec![Term::var(7), Term::var(8)],
                    )),
                ),
            ),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let expected = to_nnf_checked(&source, VerificationLimits::default())
            .expect("small positive control fits the bounded converter");
        assert_eq!(
            verify_nnf(
                std::slice::from_ref(&source),
                &expected,
                VerificationLimits::default()
            ),
            KernelVerdict::Certified
        );
        assert!(
            goal_directed_nnf_agrees(&source, false, &expected, VerificationLimits::default()),
            "goal-directed NNF missed positive source {index}: {source:?}; expected {expected:?}"
        );
    }
}

#[test]
fn goal_directed_negated_conjecture_accepts_deep_equivalent_conclusions_only() {
    let proof_text = "fof(neg, negated_conjecture, $false, \
                            inference(negated_conjecture, [status(cth)], [goal])).";
    let parsed = parse_tptp(proof_text).expect("step parses");
    let formula = &parsed.formulas[0];
    let node = Node {
        name: "neg",
        role: FormulaRole::NegatedConjecture,
        parents: Vec::new(),
        rule: Some("negated_conjecture"),
        formula,
        is_false: false,
    };

    let mut symbols = SymbolTable::new();
    let p = nnf_test_atom(&mut symbols, "neg_deep_p");
    let q = nnf_test_atom(&mut symbols, "neg_deep_q");
    let mut conjecture = p.clone();
    for _ in 0..320 {
        conjecture = Formula::and(vec![conjecture, q.clone()]);
    }
    let literal_negation = Formula::neg(conjecture.clone());
    assert_eq!(
        verify_negated_conjecture(
            &node,
            &[conjecture.clone()],
            Some(FormulaRole::Conjecture),
            &literal_negation,
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );

    let small_parent = Formula::and(vec![p.clone(), q.clone()]);
    let wrong = Formula::neg(Formula::or(vec![p, q]));
    assert!(matches!(
        verify_negated_conjecture(
            &node,
            &[small_parent],
            Some(FormulaRole::Conjecture),
            &wrong,
            VerificationLimits::default(),
        ),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn goal_directed_nnf_rejects_wrong_connective_and_variable_identity() {
    let mut symbols = SymbolTable::new();
    let p = nnf_test_atom(&mut symbols, "bad_p");
    let q = nnf_test_atom(&mut symbols, "bad_q");

    let implication = Formula::implies(p.clone(), q.clone());
    let wrong_implication = Formula::or(vec![p.clone(), q.clone()]);
    assert!(matches!(
        verify_nnf(
            &[implication],
            &wrong_implication,
            VerificationLimits::default()
        ),
        KernelVerdict::Rejected(_)
    ));

    let pred = symbols.intern("bound_identity");
    let quantified = Formula::forall(0, Formula::atom(Atom::Pred(pred, vec![Term::var(0)])));
    let renamed_free = Formula::forall(1, Formula::atom(Atom::Pred(pred, vec![Term::var(2)])));
    assert!(matches!(
        verify_nnf(&[quantified], &renamed_free, VerificationLimits::default()),
        KernelVerdict::Rejected(_)
    ));

    let free_left = Formula::atom(Atom::Pred(pred, vec![Term::var(3)]));
    let free_right = Formula::atom(Atom::Pred(pred, vec![Term::var(4)]));
    assert!(matches!(
        verify_nnf(&[free_left], &free_right, VerificationLimits::default()),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn goal_directed_nnf_budget_exhaustion_stays_inconclusive() {
    let mut symbols = SymbolTable::new();
    let p = nnf_test_atom(&mut symbols, "budget_p");
    let q = nnf_test_atom(&mut symbols, "budget_q");
    let mut deep = p;
    for _ in 0..320 {
        deep = Formula::and(vec![deep, q.clone()]);
    }
    let limits = VerificationLimits {
        max_nnf_steps: 0,
        ..VerificationLimits::default()
    };
    assert!(!goal_directed_nnf_agrees(&deep, false, &deep, limits));
    assert!(matches!(
        verify_nnf(&[deep.clone()], &deep, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn already_nnf_cnf_path_is_iterative_and_bounded() {
    let mut symbols = SymbolTable::new();
    let mut clause = nnf_test_atom(&mut symbols, "cnf_deep_p");
    for _ in 0..320 {
        clause = Formula::or(vec![clause, nnf_test_atom(&mut symbols, "cnf_deep_q")]);
    }
    assert!(already_nnf_bounded(&clause, 1_000, 1_000).is_some());
    assert!(already_nnf_bounded(&clause, 100, 1_000).is_none());
    assert!(
        already_nnf_bounded(
            &Formula::implies(
                nnf_test_atom(&mut symbols, "cnf_imp_p"),
                nnf_test_atom(&mut symbols, "cnf_imp_q"),
            ),
            100,
            1_000,
        )
        .is_none()
    );
}

fn flat_definition_proof() -> &'static str {
    "fof(src, axiom, q(a) | r(a), file('problem.p', src)).\
         fof(nq, axiom, ~q(a), file('problem.p', nq)).\
         fof(nr, axiom, ~r(a), file('problem.p', nr)).\
         fof(d0, definition, ![X] : (d0(X) <=> q(X)),\
             introduced(definition, [new_symbols(definition, [d0])])).\
         fof(d1, definition, ![X] : (d1(X) <=> (d0(X) | r(X))),\
             introduced(definition, [new_symbols(definition, [d1])])).\
         cnf(main, plain, d1(a),\
             inference(cnf_transformation, [status(thm)], [src,d1,d0])).\
         cnf(d0_forward, plain, ~d0(X) | q(X),\
             inference(cnf_transformation, [status(thm)], [src,d1,d0])).\
         cnf(d1_forward, plain, ~d1(X) | d0(X) | r(X),\
             inference(cnf_transformation, [status(thm)], [src,d1,d0])).\
         cnf(nd0, plain, ~d0(a),\
             inference(resolution, [status(thm)], [d0_forward,nq])).\
         cnf(nd1_or_d0, plain, ~d1(a) | d0(a),\
             inference(resolution, [status(thm)], [d1_forward,nr])).\
         cnf(nd1, plain, ~d1(a),\
             inference(resolution, [status(thm)], [nd1_or_d0,nd0])).\
         cnf(bot, plain, $false,\
         inference(resolution, [status(thm)], [main,nd1]))."
}

fn explicit_avatar_sat_trace() -> (String, String) {
    let manifest = vec![vec![1, 2], vec![-1], vec![-2]];
    let original_ids = vec![1, 2, 4];
    let trace = b"o 1  1 2 0\no 2  -1 0\na 3  2 0  l 2 1 0\no 4  -2 0\na 5  0  l 3 4 0\nd 4  -2 0\nf 2  -1 0\nf 3  2 0\nf 1  1 2 0\nf 5  0\n";
    let digest = mrs_core::clause::avatar_sat_trace_digest(
        "frat-lrat",
        2,
        &original_ids,
        &[0, 1, 2],
        &manifest,
        trace,
    );
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let annotation = format!(
        "avatar_sat_refutation([split], [branch_p, branch_q], sat_trace('frat-lrat', 2, '{}', [1, 2, 4], [0, 1, 2], [[1, 2], [-1], [-2]], '{}'))",
        hex(&digest),
        hex(trace),
    );
    (annotation, hex(&digest))
}

fn explicit_avatar_sat_trace_lrat() -> (String, String) {
    let manifest = vec![vec![1, 2], vec![-1], vec![-2]];
    let original_ids = vec![1, 2, 3];
    let trace = b"4 2 0 1 2 0\n5 d 2 0\n6 0 4 3 0\n";
    let digest = mrs_core::clause::avatar_sat_trace_digest(
        "lrat",
        2,
        &original_ids,
        &[0, 1, 2],
        &manifest,
        trace,
    );
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let annotation = format!(
        "avatar_sat_refutation([split], [branch_p, branch_q], sat_trace('lrat', 2, '{}', [1, 2, 3], [0, 1, 2], [[1, 2], [-1], [-2]], '{}'))",
        hex(&digest),
        hex(trace),
    );
    (annotation, hex(&digest))
}

#[test]
fn certifies_direct_resolution() {
    let input = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', b)).\n\
                     fof(s, plain, $false, inference(resolution, [status(thm)], [a,b])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_symbolic_distinct_leaf_expansion() {
    // Shape of the 8 MGT FEQ proofs of `campaign-casc-j13-20261211`:
    // the leaf citing `distinct` is the pairwise-disequality
    // conjunction the prover expands `$distinct` to, and a
    // `cnf_transformation` step extracts one conjunct as a clause.
    let problem = "fof(distinct, axiom, $distinct(a, b, c)).\n\
                   fof(goal, conjecture, ~(a = b)).";
    let proof = "fof(d, axiom, (~(a = b) & ~(a = c) & ~(b = c)), file('problem.p', distinct)).\n\
                     fof(goal, conjecture, ~(a = b), file('problem.p', goal)).\n\
                     fof(neg, negated_conjecture, ~(~(a = b)), inference(negated_conjecture, [status(cth)], [goal])).\n\
                     cnf(ab, plain, a != b, inference(cnf_transformation, [status(thm)], [d])).\n\
                     cnf(eq, plain, a = b, inference(cnf_transformation, [status(thm)], [neg])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [ab,eq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_distinct_leaf_missing_a_pair() {
    // Accepting the expansion must not widen into accepting any
    // sub-conjunction of it: a leaf that drops a pair does not match
    // the cited `$distinct` formula.
    let problem = "fof(distinct, axiom, $distinct(a, b, c)).\n\
                   fof(goal, conjecture, ~(a = b)).";
    let proof = "fof(d, axiom, (~(a = b) & ~(a = c)), file('problem.p', distinct)).\n\
                     fof(goal, conjecture, ~(a = b), file('problem.p', goal)).\n\
                     fof(neg, negated_conjecture, ~(~(a = b)), inference(negated_conjecture, [status(cth)], [goal])).\n\
                     cnf(ab, plain, a != b, inference(cnf_transformation, [status(thm)], [d])).\n\
                     cnf(eq, plain, a = b, inference(cnf_transformation, [status(thm)], [neg])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [ab,eq])).";
    let verdict = check(problem, proof);
    assert!(
        matches!(&verdict, KernelVerdict::Rejected(reason) if reason.contains("does not match problem formula `distinct`")),
        "a leaf missing a pair must be rejected: {verdict}"
    );
}

#[test]
fn certifies_bounded_formula_equivalence() {
    let problem = "fof(a, axiom, (p & q & p)).\nfof(n, axiom, ~p).";
    let proof = "fof(a, axiom, (p & q & p), file('problem.p', a)).\
                     fof(s, plain, (q & p), inference(formula_equivalence, [status(thm)], [a])).\
                     cnf(sc, plain, p, inference(cnf_transformation, [status(thm)], [s])).\
                     fof(n, axiom, ~p, file('problem.p', n)).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [sc,n])).";
    let verdict = check(problem, proof);
    eprintln!("quantified definition CNF verdict: {verdict}");
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn certifies_quantified_cnf_after_explicit_skolemization() {
    let problem = "fof(src, axiom, ?[X] : p(X)).\n\
                       fof(n, axiom, ![X] : ~p(X)).";
    let proof = "fof(src, axiom, ?[X] : p(X), file('problem.p', src)).\
                     fof(n, axiom, ![X] : ~p(X), file('problem.p', n)).\
                     fof(sk, plain, p(sk0), inference(skolemisation, [status(esa)], [src])).\
                     cnf(c, plain, p(sk0), inference(cnf_transformation, [status(thm)], [src,sk])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_scoped_existential_quantified_cnf_clauses() {
    let problem = "fof(src, axiom, ![X] : ?[Y] : (p(X,Y) & q(Y))).\n\
                       fof(np, axiom, ![X,Y] : ~p(X,Y)).\n\
                       fof(nq, axiom, ![Y] : ~q(Y)).";
    let proof = "fof(src, axiom, ![X] : ?[Y] : (p(X,Y) & q(Y)), file('problem.p', src)).\
                     fof(np, axiom, ![X,Y] : ~p(X,Y), file('problem.p', np)).\
                     fof(nq, axiom, ![Y] : ~q(Y), file('problem.p', nq)).\
                     fof(sk, plain, ![X] : (p(X,sk0(X)) & q(sk0(X))), inference(skolemisation, [status(esa)], [src])).\
                     cnf(cp, plain, p(X,sk0(X)), inference(cnf_transformation, [status(thm)], [src,sk])).\
                     cnf(cq, plain, q(sk0(X)), inference(cnf_transformation, [status(thm)], [src,sk])).\
                     cnf(fp, plain, $false, inference(resolution, [status(thm)], [cp,np])).\
                     cnf(fq, plain, $false, inference(resolution, [status(thm)], [cq,nq])).\
                     fof(pair, plain, ($false & $false), inference(conjunction, [status(thm)], [fp,fq])).\
                     fof(bot, plain, $false, inference(split_conjunct, [status(thm)], [pair])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_quantified_cnf_with_a_fresh_definition_parent() {
    let problem = "fof(src, axiom, ?[X] : (p(X) | (q(X) & r(X)))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nq, axiom, ![X] : ~q(X)).";
    let proof = "fof(src, axiom, ?[X] : (p(X) | (q(X) & r(X))), file('problem.p', src)).\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
                     fof(nq, axiom, ![X] : ~q(X), file('problem.p', nq)).\
                     fof(sk, plain, p(sk0) | (q(sk0) & r(sk0)), inference(skolemisation, [status(esa)], [src])).\
                     fof(d, definition, ![X] : (d(X) <=> (q(X) & r(X))), introduced(definition, [new_symbols(definition, [d])])).\
                     cnf(main, plain, p(sk0) | d(sk0), inference(cnf_transformation, [status(thm)], [src,sk,d])).\
                     cnf(dq, plain, ~d(X) | q(X), inference(cnf_transformation, [status(thm)], [src,sk,d])).\
                     cnf(mid, plain, d(sk0), inference(resolution, [status(thm)], [main,np])).\
                     cnf(nd, plain, ~d(X), inference(resolution, [status(thm)], [dq,nq])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid,nd])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_cnf_with_quantifiers_under_disjunction() {
    let problem = "fof(src, axiom, (![X] : p(X)) | (![Y] : q(Y))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nq, axiom, ![Y] : ~q(Y)).";
    let proof = "fof(src, axiom, (![X] : p(X)) | (![Y] : q(Y)), file('problem.p', src)).\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
                     fof(nq, axiom, ![Y] : ~q(Y), file('problem.p', nq)).\
                     cnf(c, plain, p(X) | q(Y), inference(cnf_transformation, [status(thm)], [src])).\
                     cnf(mid, plain, q(Y), inference(resolution, [status(thm)], [c,np])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn quantified_cnf_requires_a_cited_skolemization_parent() {
    let problem = "fof(src, axiom, ?[X] : p(X)).\n\
                       fof(n, axiom, ![X] : ~p(X)).";
    let proof = "fof(src, axiom, ?[X] : p(X), file('problem.p', src)).\
                     fof(n, axiom, ![X] : ~p(X), file('problem.p', n)).\
                     cnf(c, plain, p(sk0), inference(cnf_transformation, [status(thm)], [src])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c,n])).";
    let verdict = check(problem, proof);
    eprintln!("{verdict}");
    assert!(matches!(verdict, KernelVerdict::Inconclusive(_)));
}

#[test]
fn quantified_cnf_rejects_unrelated_skolemization_parent() {
    let problem = "fof(src, axiom, ?[X] : p(X)).\n\
                       fof(other, axiom, ?[X] : q(X)).\n\
                       fof(n, axiom, ![X] : ~p(X)).";
    let proof = "fof(src, axiom, ?[X] : p(X), file('problem.p', src)).\
                     fof(other, axiom, ?[X] : q(X), file('problem.p', other)).\
                     fof(n, axiom, ![X] : ~p(X), file('problem.p', n)).\
                     fof(sk, plain, q(sk0), inference(skolemisation, [status(esa)], [other])).\
                     cnf(c, plain, p(sk0), inference(cnf_transformation, [status(thm)], [src,sk])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn quantified_cnf_normalization_limit_is_inconclusive() {
    let problem = parse_tptp(
        "fof(src, axiom, (![X] : p(X)) | (![Y] : q(Y))).\n\
             fof(np, axiom, ![X] : ~p(X)).\n\
             fof(nq, axiom, ![Y] : ~q(Y)).",
    )
    .expect("problem parses");
    let proof = parse_tptp(
        "fof(src, axiom, (![X] : p(X)) | (![Y] : q(Y)), file('problem.p', src)).\
             fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
             fof(nq, axiom, ![Y] : ~q(Y), file('problem.p', nq)).\
             cnf(c, plain, p(X) | q(Y), inference(cnf_transformation, [status(thm)], [src])).\
             cnf(mid, plain, q(Y), inference(resolution, [status(thm)], [c,np])).\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid,nq])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_formula_nodes: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_forged_formula_equivalence() {
    let problem = "fof(a, axiom, (p & q)).";
    let proof = "fof(a, axiom, (p & q), file('problem.p', a)).\
                     fof(s, plain, p, inference(formula_equivalence, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_inconsistent_symbol_arity() {
    let problem = "fof(a, axiom, p(a)).\nfof(b, axiom, p(a, b)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(b, axiom, p(a, b), file('problem.p', b)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [a])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_proof_symbol_arity_change() {
    let problem = "fof(a, axiom, p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(s, plain, p(a, b), inference(formula_equivalence, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn formula_equivalence_limit_is_inconclusive() {
    let problem = parse_tptp("fof(a, axiom, (p & q)).").expect("problem parses");
    let proof = parse_tptp(
        "fof(a, axiom, (p & q), file('problem.p', a)).\
             fof(s, plain, (q & p), inference(formula_equivalence, [status(thm)], [a])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_formula_nodes: 2,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_subsumption_resolution_with_matching() {
    let input = "cnf(target, axiom, ~p(a) | q(a) | r(a)).\n\
                     cnf(active, axiom, p(X) | q(X)).\n\
                     cnf(nq, axiom, ~q(a)).\n\
                     cnf(nr, axiom, ~r(a)).";
    let proof = "cnf(target, axiom, ~p(a) | q(a) | r(a), file('problem.p', target)).\n\
                     cnf(active, axiom, p(X) | q(X), file('problem.p', active)).\n\
                     cnf(cut, plain, q(a) | r(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                     cnf(r, plain, r(a), inference(resolution, [status(thm)], [cut,nq])).\n\
                     cnf(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r,nr])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_condensed_conclusion() {
    // SYN353+1 shape: the target carries a duplicate literal while the
    // conclusion is condensed (`C | L | L` vs `C | L`).
    let input = "cnf(target, axiom, ~p(a) | q(a) | r(a) | q(a)).\n\
                     cnf(active, axiom, p(X) | q(X)).\n\
                     cnf(nq, axiom, ~q(a)).\n\
                     cnf(nr, axiom, ~r(a)).";
    let proof = "cnf(target, axiom, ~p(a) | q(a) | r(a) | q(a), file('problem.p', target)).\n\
                     cnf(active, axiom, p(X) | q(X), file('problem.p', active)).\n\
                     cnf(cut, plain, q(a) | r(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                     cnf(r, plain, r(a), inference(resolution, [status(thm)], [cut,nq])).\n\
                     cnf(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r,nr])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_restating_parent() {
    // COM130+1 c45780 shape: chained simplifications delete the
    // intermediate steps, leaving a conclusion identical to the
    // active parent (and not reachable by single-literal removal).
    // A premise entails itself, so the step is sound regardless of
    // rule naming.
    let input = "cnf(target, axiom, p(a) | q(a)).\n\
                     cnf(active, axiom, q(a) | r(a)).\n\
                     cnf(nq, axiom, ~q(a)).\n\
                     cnf(nr, axiom, ~r(a)).";
    let proof = "cnf(target, axiom, p(a) | q(a), file('problem.p', target)).\n\
                     cnf(active, axiom, q(a) | r(a), file('problem.p', active)).\n\
                     cnf(cut, plain, q(a) | r(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                     cnf(r, plain, r(a), inference(resolution, [status(thm)], [cut,nq])).\n\
                     cnf(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r,nr])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_from_a_target_with_duplicates() {
    // GEO111+1 c15029: the target still carries duplicate literals, so the
    // justified literal is only removable once it is condensed away. The
    // shape is `D | D | I | I` simplified with active parent `D | ~I` to
    // `D`, which the resolution fixpoint derives. Condensing the target
    // before the search is what makes the single removal visible.
    let input = "cnf(target, axiom, d(X5) | d(X5) | i(X5) | i(X5)).\n\
                     cnf(active, axiom, d(X1) | ~i(X1)).\n\
                     cnf(nd, axiom, ~d(X5)).";
    let proof = "cnf(target, axiom, d(X5) | d(X5) | i(X5) | i(X5), file('problem.p', target)).\n\
                     cnf(active, axiom, d(X1) | ~i(X1), file('problem.p', active)).\n\
                     cnf(cut, plain, d(X5), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nd, axiom, ~d(X5), file('problem.p', nd)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [cut,nd])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_preserving_duplicate_target_literals() {
    // GEO111+1 c10744 shape: target and active are alpha-equivalent, each
    // with three copies of P. Subsumption-resolution flips one target P;
    // the active clause's P literals can reuse the two remaining P copies,
    // so search removes exactly one duplicate in the recorded conclusion.
    let input = "cnf(target, axiom, ~d(X2,X0) | ~e(X4,X2) | p(X2,X2) | p(X2,X2) | p(X2,X2)).\n\
                     cnf(active, axiom, ~e(X4,X3) | ~d(X3,X0) | p(X3,X3) | p(X3,X3) | p(X3,X3)).\n\
                     cnf(d_unit, axiom, d(a,b)).\n\
                     cnf(e_unit, axiom, e(c,a)).\n\
                     cnf(np, axiom, ~p(a,a)).";
    let proof = "cnf(target, axiom, ~d(X2,X0) | ~e(X4,X2) | p(X2,X2) | p(X2,X2) | p(X2,X2), file('problem.p', target)).\n\
                      cnf(active, axiom, ~e(X4,X3) | ~d(X3,X0) | p(X3,X3) | p(X3,X3) | p(X3,X3), file('problem.p', active)).\n\
                      cnf(cut, plain, ~d(X2,X0) | ~e(X4,X2) | p(X2,X2) | p(X2,X2), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                      cnf(d_unit, axiom, d(a,b), file('problem.p', d_unit)).\n\
                      cnf(e_cut, plain, ~e(X4,a) | p(a,a) | p(a,a), inference(resolution, [status(thm)], [cut,d_unit])).\n\
                      cnf(e_unit, axiom, e(c,a), file('problem.p', e_unit)).\n\
                      cnf(p_pair, plain, p(a,a) | p(a,a), inference(resolution, [status(thm)], [e_cut,e_unit])).\n\
                      cnf(np, axiom, ~p(a,a), file('problem.p', np)).\n\
                      cnf(p, plain, p(a,a), inference(resolution, [status(thm)], [p_pair,np])).\n\
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [p,np])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_after_search_target_contraction() {
    // GEO498+1 c96825: the proof store retains both copies of ~s_e, but
    // search deduplicates the target before SR. The active unit therefore
    // removes the sole ~s_e in the contracted target, leaving s_e3.
    let input = "cnf(target, axiom, ~s_e(X2,X2,X5,X5) | s_e3(X2,X2,X2,X5,X5,X5) | ~s_e(X2,X2,X5,X5)).\n\
                     cnf(active, axiom, s_e(X0,X0,X1,X1)).\n\
                     cnf(negative, axiom, ~s_e3(a,a,a,b,b,b)).";
    let proof = "cnf(target, axiom, ~s_e(X2,X2,X5,X5) | s_e3(X2,X2,X2,X5,X5,X5) | ~s_e(X2,X2,X5,X5), file('problem.p', target)).\n\
                      cnf(active, axiom, s_e(X0,X0,X1,X1), file('problem.p', active)).\n\
                      cnf(cut, plain, s_e3(X2,X2,X2,X5,X5,X5), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                      cnf(negative, axiom, ~s_e3(a,a,a,b,b,b), file('problem.p', negative)).\n\
                      cnf(bot, plain, $false, inference(resolution, [status(thm)], [cut,negative])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_subsumption_resolution_conclusion() {
    let input = "cnf(target, axiom, ~p(a) | q(a) | r(a)).\n\
                     cnf(active, axiom, p(X) | q(X)).\n\
                     cnf(nq, axiom, ~q(a)).\n\
                     cnf(ns, axiom, ~s(a)).";
    let proof = "cnf(target, axiom, ~p(a) | q(a) | r(a), file('problem.p', target)).\n\
                     cnf(active, axiom, p(X) | q(X), file('problem.p', active)).\n\
                     cnf(forged, plain, q(a) | s(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                     cnf(s, plain, s(a), inference(resolution, [status(thm)], [forged,nq])).\n\
                     cnf(ns, axiom, ~s(a), file('problem.p', ns)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [s,ns])).";
    assert!(matches!(check(input, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_subsumption_resolution_reusing_a_target_literal() {
    // Set-style matching: both active literals may witness the same
    // flipped target literal once they coincide under σ. Sound because
    // σ(active) set-inclusion still yields `active ∧ target ⊨ target\{L}`
    // (`p(X)|p(Y)` entails `p(a)`, so `~p(a)|r(a)` reduces to `r(a)`).
    let input = "cnf(target, axiom, ~p(a) | r(a)).\n\
                     cnf(active, axiom, p(X) | p(Y)).\n\
                     cnf(nr, axiom, ~r(a)).";
    let proof = "cnf(target, axiom, ~p(a) | r(a), file('problem.p', target)).\n\
                     cnf(active, axiom, p(X) | p(Y), file('problem.p', active)).\n\
                     cnf(cut, plain, r(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [cut,nr])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_subsumption_resolution_shared_flipped_literal() {
    // MGT005+1 c1709 shape: active `~g(X,Y)|~g(Y,X)` becomes two copies
    // of `~g(a,a)` under σ, but the flipped target holds only one.
    let input = "cnf(target, axiom, g(a,a) | r(a)).\n\
                     cnf(active, axiom, ~g(X,Y) | ~g(Y,X)).\n\
                     cnf(nr, axiom, ~r(a)).\n\
                     cnf(ng, axiom, ~g(a,a)).";
    let proof = "cnf(target, axiom, g(a,a) | r(a), file('problem.p', target)).\n\
                     cnf(active, axiom, ~g(X,Y) | ~g(Y,X), file('problem.p', active)).\n\
                     cnf(cut, plain, r(a), inference(subsumption_resolution, [status(thm)], [target,active])).\n\
                     cnf(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [cut,nr])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_resolution_conclusion() {
    let input = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', b)).\n\
                     fof(s, plain, q(a), inference(resolution, [status(thm)], [a,b])).";
    assert!(matches!(check(input, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_anonymous_leaf_when_formula_matches_a_problem_premise() {
    let input = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', unknown)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', unknown)).\n\
                     fof(s, plain, $false, inference(resolution, [status(thm)], [a,b])).";
    assert_eq!(check(input, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_anonymous_leaf_that_matches_no_problem_premise() {
    let input = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(b), file('problem.p', unknown)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', unknown)).\n\
                     fof(s, plain, $false, inference(resolution, [status(thm)], [a,b])).";
    assert!(matches!(check(input, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_recorded_demodulation_replay() {
    // MRS records the rewrite it applied: which cited equality was used,
    // in which literal, at which subterm. Replaying that trace needs no
    // search, so a chain of rewrites that no bounded search could order
    // still certifies.
    let problem = "fof(r1, axiom, ![X] : f(X) = g(X)).\n\
                       fof(r2, axiom, ![X] : g(X) = h(X)).\n\
                       fof(r3, axiom, ![X] : h(X) = k(X)).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(k(a))).";
    let proof = "fof(r1, axiom, ![X] : f(X) = g(X), file('problem.p', r1)).\n\
                     fof(r2, axiom, ![X] : g(X) = h(X), file('problem.p', r2)).\n\
                     fof(r3, axiom, ![X] : h(X) = k(X), file('problem.p', r3)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(k(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]), rule(2, 0, [0]), rule(3, 0, [0]))], \
                       [target,r1,r2,r3])).\n\
                     fof(n, axiom, ~p(k(a)), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_replay_carries_a_condition_literal() {
    // KLE132+1 c85077 shape: the cited equality arrives guarded
    // (`spl_0 | f(a) = b`), and the replay used to refuse any parent that
    // was not a bare unit equality, leaving the step to a search that
    // cannot reconstruct a long trace. The condition is carried into the
    // clause being rewritten instead, and must already be in the
    // conclusion so it cannot be a hidden assumption.
    let problem = "fof(rule, axiom, spl_0 | f(a) = b).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(b)).\n\
                       fof(nospl, axiom, ~spl_0).";
    let proof = "fof(rule, axiom, spl_0 | f(a) = b, file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(b) | spl_0, inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~p(b), file('problem.p', neg)).\n\
                     fof(nospl, axiom, ~spl_0, file('problem.p', nospl)).\n\
                     fof(half, plain, spl_0, inference(resolution, [status(thm)], [s,n])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [half,nospl])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_replay_with_condensed_parent() {
    // COM149+1 c2151 shape: the target clause contains a duplicated literal
    // from resolution (e.g. `p(f(X)) | p(f(X)) | spl_0`). The prover simplifies/condenses
    // it before rewriting, so recorded step indexes into the condensed clause.
    let problem = "fof(rule, axiom, ![X] : g = f(X)).\n\
                       fof(target, axiom, p(f(a)) | p(f(a)) | spl_0).\n\
                       fof(neg, axiom, ~p(g)).\n\
                       fof(nospl, axiom, ~spl_0).";
    let proof = "fof(rule, axiom, ![X] : g = f(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)) | p(f(a)) | spl_0, file('problem.p', target)).\n\
                     fof(s, plain, p(g) | spl_0, inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~p(g), file('problem.p', neg)).\n\
                     fof(nospl, axiom, ~spl_0, file('problem.p', nospl)).\n\
                     fof(half, plain, spl_0, inference(resolution, [status(thm)], [s,n])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [half,nospl])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_replay_rejects_an_unsatisfied_condition() {
    // A condition literal absent from the conclusion would be a hidden
    // assumption: the rule could only fire because the guard held, and the
    // conclusion does not say so. That must not replay.
    let problem = "fof(rule, axiom, ~spl_0 | f(a) = b).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(b)).";
    let proof = "fof(rule, axiom, ~spl_0 | f(a) = b, file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(b), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~p(b), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_ne!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_replay_accepts_a_condensed_conclusion() {
    // GRP748+1 c401801 shape: the target repeats a literal, one copy of a
    // different literal is rewritten, and the prover's conclusion is the
    // condensed result. The replayed clause still carries both copies;
    // duplicate literals are inert, so the step is sound.
    let problem = "fof(rule, axiom, f(a) = b).\n\
                       fof(target, axiom, p(a) | p(a) | q(f(a))).\n\
                       fof(neg, axiom, ~q(b)).\n\
                       fof(npa, axiom, ~p(a)).";
    let proof = "fof(rule, axiom, f(a) = b, file('problem.p', rule)).\n\
                     fof(target, axiom, p(a) | p(a) | q(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(a) | q(b), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 2, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~q(b), file('problem.p', neg)).\n\
                     fof(npa, axiom, ~p(a), file('problem.p', npa)).\n\
                     fof(half, plain, p(a), inference(resolution, [status(thm)], [s,n])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [half,npa])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_replay_handles_expanding_rule() {
    // Weight-increasing rules (GRP472-1 c39 shape) are emitted by the
    // prover and must replay with the recorded orientation, not only the
    // contracting one.
    let problem = "fof(rule, axiom, ![X] : f(X) = g(X,h(X))).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(g(a,h(a)))).";
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X,h(X)), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a,h(a))), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~p(g(a,h(a))), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn recorded_demodulation_rewrites_an_equality_side() {
    // Path element 0/1 selects the left/right side of an equality atom.
    let problem = "fof(rule, axiom, ![X] : f(X) = a).\n\
                       fof(left, axiom, ~ f(b) = a).\n\
                       fof(left_neg, axiom, a = a).\n\
                       fof(right, axiom, ~ b = f(b)).\n\
                       fof(right_neg, axiom, b = a).";
    let proof = "fof(rule, axiom, ![X] : f(X) = a, file('problem.p', rule)).\n\
                     fof(left, axiom, ~ f(b) = a, file('problem.p', left)).\n\
                     fof(left_neg, axiom, a = a, file('problem.p', left_neg)).\n\
                     fof(sl, plain, ~ a = a, inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [left,rule])).\n\
                     fof(bl, plain, $false, inference(resolution, [status(thm)], [sl,left_neg])).\n\
                     fof(right, axiom, ~ b = f(b), file('problem.p', right)).\n\
                     fof(right_neg, axiom, b = a, file('problem.p', right_neg)).\n\
                     fof(sr, plain, ~ b = a, inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [1]))], [right,rule])).\n\
                     fof(br, plain, $false, inference(resolution, [status(thm)], [sr,right_neg])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

/// Run only the recorded-replay path, so a guard inside it is tested
/// without the bounded search masking the outcome.
fn replay_only(proof: &str) -> KernelVerdict {
    let parsed = mrs_tptp::parse_tptp(proof).expect("proof parses");
    let mut symbols = SymbolTable::new();
    let lowered: Vec<Formula> = parsed
        .formulas
        .iter()
        .map(|af| {
            lower_annotated(&mut symbols, af, VerificationLimits::default())
                .expect("formula lowers")
        })
        .collect();
    let demod_node = parsed
        .formulas
        .iter()
        .position(|af| {
            af.annotations()
                .and_then(|a| a.inference_rule())
                .is_some_and(|rule| rule == "demodulation")
        })
        .expect("proof has a demodulation step");
    let recorded = parsed.formulas[demod_node]
        .annotations()
        .and_then(|a| a.demodulation_steps())
        .expect("demodulation step records its rewrites");
    verify_demodulation(
        &[lowered[0].clone(), lowered[1].clone()],
        &lowered[demod_node],
        VerificationLimits::default(),
        Some(&recorded),
    )
}

#[test]
fn recorded_demodulation_wrong_position_is_inconclusive() {
    // The recorded position does not match the cited equality. The trace
    // is only evidence, so the replay must decline it.
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)) | q(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a)) | q(f(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 1, [0]))], [target,rule])).";
    assert!(matches!(replay_only(proof), KernelVerdict::Inconclusive(_)));
}

#[test]
fn recorded_demodulation_cannot_skip_a_cited_equality() {
    // A forged rule index is outside the step's parents, so it must not be
    // read as a rule at all.
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(7, 0, [0]))], [target,rule])).";
    assert!(matches!(replay_only(proof), KernelVerdict::Inconclusive(_)));
}

#[test]
fn recorded_demodulation_cannot_use_the_target_as_a_rule() {
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(0, 0, [0]))], [target,rule])).";
    assert!(matches!(replay_only(proof), KernelVerdict::Inconclusive(_)));
}

#[test]
fn recorded_demodulation_cannot_introduce_a_step_the_prover_never_ran() {
    // A trace longer than the single rewrite can justify never reproduces
    // the conclusion, whatever the extra entries claim.
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]), rule(1, 0, [0]))], [target,rule])).";
    assert!(matches!(replay_only(proof), KernelVerdict::Inconclusive(_)));
}

#[test]
fn recorded_demodulation_cannot_certify_an_underivable_conclusion() {
    // End to end: a bogus annotation in front of a conclusion no rewrite
    // sequence produces must not certify. The bounded search is tried as a
    // fallback and also declines.
    let problem = "fof(rule, axiom, ![X] : f(X) = g(X)).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(g(a))).";
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(k(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [0]))], [target,rule])).\n\
                     fof(n, axiom, ~p(g(a)), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn recorded_demodulation_survives_a_wrong_trace_via_the_search() {
    // The recorded trace is an accelerator: when it is wrong but the step
    // is genuinely derivable, the bounded search still certifies it. A
    // recorder defect must cost speed, never certification.
    let problem = "fof(rule, axiom, ![X] : f(X) = g(X)).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(g(a))).";
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a)), inference(demodulation, [status(thm), \
                       demodulation_steps(rule(1, 0, [5]))], [target,rule])).\n\
                     fof(n, axiom, ~p(g(a)), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_expanding_demodulation() {
    // The prover emits weight-increasing demodulations such as
    // `multiply(X,Y)` to `divide(X,inverse(Y))` (GRP472-1 c39), which
    // the ATP fallback checkers accept. The kernel replays either
    // orientation of a cited non-trivial equality.
    let problem = "fof(rule, axiom, ![X] : f(X) = g(X,h(X))).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(g(a,h(a)))).";
    let proof = "fof(rule, axiom, ![X] : f(X) = g(X,h(X)), file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(g(a,h(a))), inference(demodulation, [status(thm)], [target,rule])).\n\
                     fof(n, axiom, ~p(g(a,h(a))), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn expanding_demodulation_walk_fails_fast_on_size_blowup() {
    // Two compounding expanding rules with an unreachable conclusion
    // must fail closed via the size bound, not wander the full step
    // budget while cloning ever-larger clauses (REL031-1/TOP052-1
    // class, which previously ran hundreds of seconds).
    let problem = "fof(r1, axiom, ![X] : f(X) = g(X,X)).\n\
                       fof(r2, axiom, ![X,Y] : g(X,Y) = f(h(X,Y))).\n\
                       fof(target, axiom, p(f(a))).";
    let proof = "fof(r1, axiom, ![X] : f(X) = g(X,X), file('problem.p', r1)).\
                     fof(r2, axiom, ![X,Y] : g(X,Y) = f(h(X,Y)), file('problem.p', r2)).\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\
                     fof(s, plain, p(q(a)), inference(demodulation, [status(thm)], [target,r1,r2])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(detail) if detail.contains("size bound")
    ));
}

#[test]
fn rejects_single_step_demodulation_expansion_before_materializing_it() {
    // A single right-hand side duplicates a huge matched subterm. The
    // replay must account for each copied occurrence against the clause
    // budget before constructing the expanded result.
    let mut nested = "a".to_string();
    for _ in 0..120 {
        nested = format!("f({nested})");
    }
    let expanded_args = std::iter::repeat_n("X", 12).collect::<Vec<_>>().join(",");
    let rule = format!("![X] : f(X) = g({expanded_args})");
    let problem = format!(
        "fof(rule, axiom, {rule}).\n\
             fof(target, axiom, p(f({nested})))."
    );
    let proof = format!(
        "fof(rule, axiom, {rule}, file('problem.p', rule)).\
             fof(target, axiom, p(f({nested})), file('problem.p', target)).\
             fof(s, plain, p(q(a)), inference(demodulation, [status(thm)], [target,rule])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [s]))."
    );
    assert!(matches!(
        check(&problem, &proof),
        KernelVerdict::Inconclusive(detail) if detail.contains("size bound")
    ));
}

#[test]
fn certifies_nested_expanding_demodulation() {
    // Doubly-nested expansion with one rule applied twice, mirroring
    // `domain(X)` to `antidomain(antidomain(X))` (KLE113+1 c3781).
    let problem = "fof(rule, axiom, ![X] : d(X) = a(a(X))).\n\
                       fof(target, axiom, p(d(f),d(b))).\n\
                       fof(neg, axiom, ~p(a(a(f)),a(a(b)))).";
    let proof = "fof(rule, axiom, ![X] : d(X) = a(a(X)), file('problem.p', rule)).\n\
                     fof(target, axiom, p(d(f),d(b)), file('problem.p', target)).\n\
                     fof(s, plain, p(a(a(f)),a(a(b))), inference(demodulation, [status(thm)], [target,rule])).\n\
                     fof(n, axiom, ~p(a(a(f)),a(a(b))), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_unrelated_dangling_node() {
    let input = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', b)).\n\
                     fof(s, plain, $false, inference(resolution, [status(thm)], [a,b])).\n\
                     fof(d, axiom, q(a), file('problem.p', a)).";
    assert!(matches!(check(input, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_mrs_style_preprocessing_chain() {
    let problem = "fof(ax, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(goal, conjecture, q(a)).";
    let proof = "fof(ax, axiom, ![X] : (p(X) => q(X)), file('problem.p', ax)).\n\
                     fof(nnf, plain, ![X] : (~p(X) | q(X)), inference(fof_nnf_transformation, [status(thm)], [ax])).\n\
                     fof(skol, plain, ![X] : (~p(X) | q(X)), inference(skolemisation, [status(esa)], [nnf])).\n\
                     cnf(clause, plain, ~p(X) | q(X), inference(cnf_transformation, [status(thm)], [skol])).\n\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\n\
                     fof(goal, conjecture, q(a), file('problem.p', goal)).\n\
                     fof(neg, negated_conjecture, ~q(a), inference(negated_conjecture, [status(cth)], [goal])).\n\
                     cnf(derived, plain, q(a), inference(resolution, [status(thm)], [clause, fact])).\n\
                     cnf(bot, plain, $false, inference(subsumption_resolution, [status(thm)], [derived, neg])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_definition_renaming_before_nnf() {
    // Local replay starts from an asserted negated-goal premise, not from
    // treating the positive conjecture as an axiom of a refutation.
    let problem = "fof(goal, negated_conjecture, ~((p => q) <=> r)).\n\
                       fof(posr, axiom, r).\n\
                       fof(negr, axiom, ~r).";
    let proof = "fof(goal, negated_conjecture, ~((p => q) <=> r), file('problem.p', goal)).\
                     fof(posr, axiom, r, file('problem.p', posr)).\
                     fof(negr, axiom, ~r, file('problem.p', negr)).\
                     fof(d, definition, (d0 <=> (p => q)), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(r, plain, ~(d0 <=> r), inference(definition_renaming, [status(thm)], [goal,d])).\
                     fof(n, plain, ((d0 | r) & (~d0 | ~r)), inference(fof_nnf_transformation, [status(thm)], [r])).\
                     fof(sk, plain, ((d0 | r) & (~d0 | ~r)), inference(skolemisation, [status(esa)], [n])).\
                     cnf(p, plain, d0 | r, inference(cnf_transformation, [status(thm)], [sk])).\
                     cnf(np, plain, ~d0 | ~r, inference(cnf_transformation, [status(thm)], [sk])).\
                     cnf(d0, plain, d0, inference(resolution, [status(thm)], [p,negr])).\
                     cnf(nd0, plain, ~d0, inference(resolution, [status(thm)], [np,posr])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [d0,nd0])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_krs187_definition_renaming() {
    let problem = "fof(goal, negated_conjecture, ~(((?[X2]: (model(X2, a)) <=> ?[X3]: (model(X3, b))) <=> r))).\n\
                       fof(posr, axiom, r).\n\
                       fof(negr, axiom, ~r).";
    let proof = "fof(goal, negated_conjecture, ~(((?[X2]: (model(X2, a)) <=> ?[X3]: (model(X3, b))) <=> r)), file('problem.p', goal)).\n\
                     fof(posr, axiom, r, file('problem.p', posr)).\n\
                     fof(negr, axiom, ~r, file('problem.p', negr)).\n\
                     fof(c95, definition, ![X0]: ((def_esa_iff_0(X0) <=> ?[X2]: (model(X2, X0)))), introduced(definition, [new_symbols(definition, [def_esa_iff_0])])).\n\
                     fof(c96, definition, ![X1]: ((def_esa_iff_1(X1) <=> ?[X3]: (model(X3, X1)))), introduced(definition, [new_symbols(definition, [def_esa_iff_1])])).\n\
                     fof(c97, definition, ![X0]: (![X1]: ((def_esa_iff_2(X0, X1) <=> (def_esa_iff_0(X0) <=> def_esa_iff_1(X1))))), introduced(definition, [new_symbols(definition, [def_esa_iff_2])])).\n\
                     fof(c98, plain, ~(def_esa_iff_2(a, b) <=> r), inference(definition_renaming, [status(thm)], [goal, c95, c96, c97])).\n\
                     fof(n, plain, ((def_esa_iff_2(a, b) | r) & (~def_esa_iff_2(a, b) | ~r)), inference(fof_nnf_transformation, [status(thm)], [c98])).\n\
                     fof(sk, plain, ((def_esa_iff_2(a, b) | r) & (~def_esa_iff_2(a, b) | ~r)), inference(skolemisation, [status(esa)], [n])).\n\
                     cnf(p, plain, def_esa_iff_2(a, b) | r, inference(cnf_transformation, [status(thm)], [sk])).\n\
                     cnf(np, plain, ~def_esa_iff_2(a, b) | ~r, inference(cnf_transformation, [status(thm)], [sk])).\n\
                     cnf(d2, plain, def_esa_iff_2(a, b), inference(resolution, [status(thm)], [p, negr])).\n\
                     cnf(nd2, plain, ~def_esa_iff_2(a, b), inference(resolution, [status(thm)], [np, posr])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [d2, nd2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_definition_renaming_noop_conclusion() {
    let problem = "fof(goal, conjecture, p).";
    let proof = "fof(goal, conjecture, p, file('problem.p', goal)).\
                     fof(d, definition, (d0 <=> q), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(noop, plain, p, inference(definition_renaming, [status(thm)], [goal,d])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [noop])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_definition_renaming_inconsistent_repeated_head_arguments() {
    let problem = "fof(goal, conjecture, p(a)).";
    let proof = "fof(goal, conjecture, p(a), file('problem.p', goal)).\
                     fof(d, definition, ![X] : (d0(X,X) <=> q(X)), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(bad, plain, d0(a,b), inference(definition_renaming, [status(thm)], [goal,d])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [bad])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn definition_renaming_cycle_is_inconclusive() {
    let problem = "fof(goal, conjecture, p).";
    let proof = "fof(goal, conjecture, p, file('problem.p', goal)).\
                     fof(d0, definition, (d0 <=> d1), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(d1, definition, (d1 <=> d0), introduced(definition, [new_symbols(definition, [d1])])).\
                     fof(result, plain, d0, inference(definition_renaming, [status(thm)], [goal,d0,d1])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [result])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn definition_renaming_fails_closed_without_a_definition_matching_budget() {
    let problem = parse_tptp("fof(goal, conjecture, ~((p => q) <=> r)).").expect("problem parses");
    let proof = parse_tptp(
            "fof(goal, conjecture, ~((p => q) <=> r), file('problem.p', goal)).\
             fof(d, definition, (d0 <=> (p => q)), introduced(definition, [new_symbols(definition, [d0])])).\
             fof(r, plain, ~(d0 <=> r), inference(definition_renaming, [status(thm)], [goal,d])).\
             fof(n, plain, ((d0 | r) & (~d0 | ~r)), inference(fof_nnf_transformation, [status(thm)], [r])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [n])).",
        )
        .expect("proof parses");
    // Both budgets `definition_renaming` needs: folding the cited
    // definitions into the source, and unfolding them in the conclusion.
    // With neither, the rule has to report that it could not check the
    // step rather than accept or reject it.
    let limits = VerificationLimits {
        max_definition_steps: 0,
        max_unfold_steps: 0,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_fresh_definition_and_its_cnf_clause() {
    let problem = "fof(p, axiom, p(a)).\nfof(np, axiom, ~p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\n\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\n\
                     fof(d, definition, ![X] : (d0(X) <=> p(X)), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     cnf(d_clause, plain, ~d0(X) | p(X), inference(cnf_transformation, [status(thm)], [d])).\n\
                     cnf(d_other, plain, d0(X) | ~p(X), inference(cnf_transformation, [status(thm)], [d])).\n\
                     cnf(d_atom, plain, d0(a), inference(resolution, [status(thm)], [d_other,p])).\n\
                     cnf(p_again, plain, p(a), inference(resolution, [status(thm)], [d_clause,d_atom])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [p_again,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn folds_goal_definition_before_overlapping_subformula_definition() {
    // The small definition matches an inner block of the large definition
    // as well as a separate source block. The large definition's body is
    // reordered and uses a differently named variable, so it only matches
    // in the permuting mode. Force the expansion path rather than allowing
    // the independent goal-directed fast path to decide the CNF step.
    fn verify_case(goal: &str, direction: &str, parents: &str) -> KernelVerdict {
        let source = "![X] : (((p(X) & q(X)) & r(X)) & (p(X) & q(X)))";
        let problem =
            format!("fof(src, axiom, {source}).\nfof(neg, axiom, ![X] : ~{direction}(X)).");
        let proof = format!(
            "fof(src, axiom, {source}, file('problem.p', src)).\n\
                 fof(neg, axiom, ![X] : ~{direction}(X), file('problem.p', neg)).\n\
                 fof(d_small, definition, ![X] : (d_small(X) <=> (p(X) & q(X))), introduced(definition, [new_symbols(definition, [d_small])])).\n\
                 fof(d_large, definition, ![Y] : (d_large(Y) <=> (r(Y) & (q(Y) & p(Y)))), introduced(definition, [new_symbols(definition, [d_large])])).\n\
                 cnf(goal, plain, {goal}(X), inference(cnf_transformation, [status(thm)], [{parents}])).\n\
                 cnf(direction, plain, ~{goal}(X) | {direction}(X), inference(cnf_transformation, [status(thm)], [{parents}])).\n\
                 cnf(neg_goal, plain, ~{goal}(X), inference(resolution, [status(thm)], [direction,neg])).\n\
                 cnf(bot, plain, $false, inference(resolution, [status(thm)], [goal,neg_goal]))."
        );
        let problem = parse_tptp(&problem).expect("problem parses");
        let proof = parse_tptp(&proof).expect("proof parses");
        let limits = VerificationLimits {
            max_residue_steps: 0,
            ..VerificationLimits::default()
        };
        verify_strict(&problem, &proof, limits)
    }

    // Goal-first order protects the large body although the smaller
    // subformula definition is listed first in the inference parents.
    assert_eq!(
        verify_case("d_large", "r", "src,d_small,d_large"),
        KernelVerdict::Certified
    );
    // If goal-first order itself consumes the only small block needed by
    // another head, citation order is retried as a bounded fallback.
    assert_eq!(
        verify_case("d_small", "p", "src,d_large,d_small"),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_nested_definitional_cnf_with_transitive_parents() {
    let problem = "fof(src, axiom, p(a) | ((~q(a) | (r(a) & s(a))) & (q(a) | t(a)))).\n\
                       fof(np, axiom, ~p(a)).\n\
                       fof(nq, axiom, ~q(a)).\
                       fof(nt, axiom, ~t(a)).";
    let proof = "fof(src, axiom, p(a) | ((~q(a) | (r(a) & s(a))) & (q(a) | t(a))), file('problem.p', src)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(nt, axiom, ~t(a), file('problem.p', nt)).\
                     fof(d0, definition, ![X] : (d0(X) <=> (r(X) & s(X))), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(d1, definition, ![X] : (d1(X) <=> ((~q(X) | d0(X)) & (q(X) | t(X)))), introduced(definition, [new_symbols(definition, [d1])])).\
                     cnf(main, plain, p(a) | d1(a), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\
                     cnf(d1_body, plain, ~d1(X) | q(X) | t(X), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\
                     cnf(d1_from_source, plain, d1(a), inference(resolution, [status(thm)], [main,np])).\
                     cnf(nd1_or_t, plain, ~d1(a) | t(a), inference(resolution, [status(thm)], [d1_body,nq])).\
                     cnf(nd1, plain, ~d1(a), inference(resolution, [status(thm)], [nd1_or_t,nt])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [d1_from_source,nd1])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_definitional_cnf_clause() {
    let problem = "fof(src, axiom, p(a) | (q(a) & r(a))).";
    let proof = "fof(src, axiom, p(a) | (q(a) & r(a)), file('problem.p', src)).\
                     fof(d, definition, ![X] : (d0(X) <=> (q(X) & r(X))), introduced(definition, [new_symbols(definition, [d0])])).\
                     cnf(forged, plain, p(a) | d0(b), inference(cnf_transformation, [status(thm)], [src,d])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [forged])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_definitional_cnf_without_transitive_definition_parent() {
    let problem = "fof(src, axiom, p(a) | ((~q(a) | (r(a) & s(a))) & (q(a) | t(a)))).";
    let proof = "fof(src, axiom, p(a) | ((~q(a) | (r(a) & s(a))) & (q(a) | t(a))), file('problem.p', src)).\
                     fof(d0, definition, ![X] : (d0(X) <=> (r(X) & s(X))), introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(d1, definition, ![X] : (d1(X) <=> ((~q(X) | d0(X)) & (q(X) | t(X)))), introduced(definition, [new_symbols(definition, [d1])])).\
                     cnf(main, plain, p(a) | d1(a), inference(cnf_transformation, [status(thm)], [src,d1])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [main])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_flat_clause_definition_dependencies() {
    assert_eq!(
        check(flat_definition_problem(), flat_definition_proof()),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_cnf_clause_with_condensed_duplicates() {
    // GEO452+1 c6456 shape: CNF expansion of `(~d | p | q | p)`
    // yields a duplicated literal the prover condenses away.
    let problem = "fof(src, axiom, ((~d | (p | q) | p) & (d | (~p & ~q) & ~p))).\n\
                       fof(nd, axiom, d).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let proof = "fof(src, axiom, ((~d | (p | q) | p) & (d | (~p & ~q) & ~p)), file('problem.p', src)).\n\
                     fof(nd, axiom, d, file('problem.p', nd)).\n\
                     fof(np, axiom, ~p, file('problem.p', np)).\n\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\n\
                     cnf(c, plain, ~d | p | q, inference(cnf_transformation, [status(thm)], [src])).\n\
                     cnf(m1, plain, p | q, inference(resolution, [status(thm)], [c,nd])).\n\
                     cnf(m2, plain, q, inference(resolution, [status(thm)], [m1,np])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m2,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_structurally_identical_definitions_over_distinct_variables() {
    // UI-7 Family 1 shape (GEO331+1 c355, GEO343+1 c286, GEO299+1 c522, GEO300+1 c285, ITP019+5 c700):
    // Two definitions have identical bodies modulo variable names.
    // Each definition must claim its own block by variable identity.
    let problem = "fof(src, axiom, ![X0,X1,X2]: ((~ron(X0,X2) & ~rinside(X0,X2)) | (~ron(X1,X2) & ~rinside(X1,X2)))).\n\
                       fof(f0, axiom, ron(a,c)).\n\
                       fof(f1, axiom, ron(b,c)).";
    let proof = "fof(src, axiom, ![X0,X1,X2]: ((~ron(X0,X2) & ~rinside(X0,X2)) | (~ron(X1,X2) & ~rinside(X1,X2))), file('problem.p', src)).\n\
                     fof(f0, axiom, ron(a,c), file('problem.p', f0)).\n\
                     fof(f1, axiom, ron(b,c), file('problem.p', f1)).\n\
                     fof(d0, definition, ![X0,X2]: (d0(X0,X2) <=> (~ron(X0,X2) & ~rinside(X0,X2))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     fof(d1, definition, ![X1,X2]: (d1(X1,X2) <=> (~ron(X1,X2) & ~rinside(X1,X2))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     cnf(main, plain, d0(X0,X2) | d1(X1,X2), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     cnf(w0, plain, ~d0(X0,X2) | ~ron(X0,X2), inference(cnf_transformation, [status(thm)], [src,d0])).\n\
                     cnf(w1, plain, ~d1(X1,X2) | ~ron(X1,X2), inference(cnf_transformation, [status(thm)], [src,d1])).\n\
                     cnf(m1, plain, d1(X1,X2) | ~ron(X0,X2), inference(resolution, [status(thm)], [main,w0])).\n\
                     cnf(m2, plain, ~ron(X1,X2) | ~ron(X0,X2), inference(resolution, [status(thm)], [m1,w1])).\n\
                     cnf(m3, plain, ~ron(X1,c), inference(resolution, [status(thm)], [m2,f0])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m3,f1])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_definition_matched_to_wrong_structurally_similar_block() {
    // Adversarial test: attempting to swap the variable mapping so that d0 claims block B and d1 claims block A.
    let problem = "fof(src, axiom, ![X0,X1,X2]: ((~ron(X0,X2) & ~rinside(X0,X2)) | (~ron(X1,X2) & ~rinside(X1,X2)))).\n\
                       fof(f0, axiom, ron(a,c)).\n\
                       fof(f1, axiom, ron(b,c)).";
    let proof = "fof(src, axiom, ![X0,X1,X2]: ((~ron(X0,X2) & ~rinside(X0,X2)) | (~ron(X1,X2) & ~rinside(X1,X2))), file('problem.p', src)).\n\
                     fof(f0, axiom, ron(a,c), file('problem.p', f0)).\n\
                     fof(f1, axiom, ron(b,c), file('problem.p', f1)).\n\
                     fof(d0, definition, ![X0,X2]: (d0(X0,X2) <=> (~ron(X0,X2) & ~rinside(X0,X2))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     fof(d1, definition, ![X1,X2]: (d1(X1,X2) <=> (~ron(X1,X2) & ~rinside(X1,X2))), introduced(definition, [new_symbols(definition, [d1])])).\n\
                     cnf(forged, plain, d0(X1,X2) | d1(X0,X2), inference(cnf_transformation, [status(thm)], [src,d1,d0])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [forged])).";
    let verdict = check(problem, proof);
    assert!(matches!(
        verdict,
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_free_variable_confused_with_bound_variable() {
    // Adversarial test: definition d0(X) is defined over a free variable X,
    // but the source binds X locally under a quantifier ![X]: (p(X) & q(X)).
    // A forged step attempts to match free X in definition to a bound variable in source or pull it free.
    let problem = "fof(src, axiom, r(a) | ![X]: (p(X) & q(X))).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(src, axiom, r(a) | ![X]: (p(X) & q(X)), file('problem.p', src)).\n\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\n\
                     fof(d0, definition, ![X]: (d0(X) <=> (p(X) & q(X))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     cnf(forged, plain, r(a) | d0(b), inference(cnf_transformation, [status(thm)], [src,d0])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [forged])).";
    let verdict = check(problem, proof);
    assert!(matches!(
        verdict,
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_cnf_goal_from_conjunct_without_combinatorial_explosion() {
    // UI-7 Family 2 shape (ALG102+1 c391, ALG104+1 c281, ALG127+1 c199):
    // Source is a conjunction of a small clause and a combinatorial clause whose full CNF
    // distribution exceeds limits. The goal is a clause of the small conjunct.
    let mut combinatorial = Vec::new();
    for i in 1..=20 {
        combinatorial.push(format!("(c{i} & d{i})"));
    }
    let comb_str = combinatorial.join(" | ");
    let problem = format!(
        "fof(src, axiom, (p(a) | q(a)) & ({comb_str})).\n\
             fof(np, axiom, ~p(a)).\n\
             fof(nq, axiom, ~q(a))."
    );
    let proof = format!(
        "fof(src, axiom, (p(a) | q(a)) & ({comb_str}), file('problem.p', src)).\n\
             fof(np, axiom, ~p(a), file('problem.p', np)).\n\
             fof(nq, axiom, ~q(a), file('problem.p', nq)).\n\
             cnf(main, plain, p(a) | q(a), inference(cnf_transformation, [status(thm)], [src])).\n\
             cnf(m1, plain, q(a), inference(resolution, [status(thm)], [main, np])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1, nq]))."
    );
    let limits = VerificationLimits {
        max_expansion_clauses: 100, // Far smaller than 2^20
        ..VerificationLimits::default()
    };
    let parsed_prob = parse_tptp(&problem).unwrap();
    let parsed_proof = parse_tptp(&proof).unwrap();
    assert_eq!(
        verify_strict(&parsed_prob, &parsed_proof, limits),
        KernelVerdict::Certified
    );
}

#[test]
fn rejects_cnf_goal_not_consequence_of_source_and_definitions() {
    // Adversarial test: goal clause contains an unjustified atom not entailed by source.
    let problem = "fof(src, axiom, p(a) | q(a)).";
    let proof = "fof(src, axiom, p(a) | q(a), file('problem.p', src)).\n\
                     cnf(forged, plain, p(a) | r(a), inference(cnf_transformation, [status(thm)], [src])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [forged])).";
    let verdict = check(problem, proof);
    assert!(matches!(verdict, KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_cnf_goal_when_expansion_budget_exceeded_and_goal_unproved() {
    // Adversarial test: goal is NOT a consequence, but source exceeds expansion budget.
    // The kernel MUST NOT treat budget exhaustion as success! It must return Inconclusive.
    let mut combinatorial = Vec::new();
    for i in 1..=10 {
        combinatorial.push(format!("(c{i} & d{i})"));
    }
    let comb_str = combinatorial.join(" | ");
    let problem = format!("fof(src, axiom, {comb_str}).");
    let proof = format!(
        "fof(src, axiom, {comb_str}, file('problem.p', src)).\n\
             cnf(forged, plain, unentailed_target, inference(cnf_transformation, [status(thm)], [src])).\n\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [forged]))."
    );
    let limits = VerificationLimits {
        max_expansion_clauses: 4,
        ..VerificationLimits::default()
    };
    let parsed_prob = parse_tptp(&problem).unwrap();
    let parsed_proof = parse_tptp(&proof).unwrap();
    let verdict = verify_strict(&parsed_prob, &parsed_proof, limits);
    assert!(matches!(verdict, KernelVerdict::Inconclusive(_)));
}

#[test]
fn rejects_flat_definition_cnf_with_missing_dependency() {
    let proof = flat_definition_proof().replacen(",d1,d0]", ",d1]", 1);
    assert!(matches!(
        check(flat_definition_problem(), &proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_flat_definition_cnf_with_wrong_instantiation() {
    let proof = flat_definition_proof().replace("cnf(main, plain, d1(a)", "cnf(main, plain, d1(b)");
    assert!(matches!(
        check(flat_definition_problem(), &proof),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn rejects_cyclic_flat_definition_dependencies() {
    let problem = "fof(src, axiom, q(a) | r(a)).";
    let proof = "fof(src, axiom, q(a) | r(a), file('problem.p', src)).\
                     fof(d0, definition, ![X] : (d0(X) <=> (d1(X) | q(X))),\
                         introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(d1, definition, ![X] : (d1(X) <=> (d0(X) | r(X))),\
                         introduced(definition, [new_symbols(definition, [d1])])).\
                     cnf(main, plain, d0(a),\
                         inference(cnf_transformation, [status(thm)], [src,d0,d1])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [main])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn flat_definition_cnf_literal_limit_is_inconclusive() {
    let problem = parse_tptp(flat_definition_problem()).expect("problem parses");
    let proof = parse_tptp(flat_definition_proof()).expect("proof parses");
    let limits = VerificationLimits {
        max_clause_literals: 2,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_e_style_skolemize_metadata() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : r(X, Y)).\n\
                       fof(n, axiom, ![X,Y] : ~r(X, Y)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : r(X, Y), file('problem.p', a)).\
                     fof(sk, plain, ![X] : r(X, sK0(X)),\
                         inference(skolemize,\
                                   [status(esa), new_symbols(skolem, [sK0]),\
                                    skolemize(Y, sK0(X))], [a])).\
                     fof(n, axiom, ![X,Y] : ~r(X, Y), file('problem.p', n)).\
                     fof(bot, plain, $false,\
                         inference(resolution, [status(thm)], [sk, n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_e_style_negated_skolemize_metadata() {
    let problem = "fof(a, axiom, ~![X] : p(X)).\n\
                       fof(n, axiom, ![X] : p(X)).";
    let proof = "fof(a, axiom, ~![X] : p(X), file('problem.p', a)).\
                     fof(sk, plain, ~p(sK0),\
                         inference(skolemize,\
                                   [status(esa), new_symbols(skolem, [sK0]),\
                                    skolemize(X, sK0)], [a])).\
                     fof(n, axiom, ![X] : p(X), file('problem.p', n)).\
                     fof(bot, plain, $false,\
                         inference(resolution, [status(thm)], [sk, n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_e_style_skolemize_metadata_mismatch() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : r(X, Y)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : r(X, Y), file('problem.p', a)).\
                     fof(sk, plain, ![X] : r(X, sK0(X)),\
                         inference(skolemize,\
                                   [status(esa), new_symbols(skolem, [sK0]),\
                                    skolemize(Y, sK0)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [sk])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn e_style_skolemize_without_metadata_is_inconclusive() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : r(X, Y)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : r(X, Y), file('problem.p', a)).\
                     fof(sk, plain, ![X] : r(X, sK0(X)),\
                         inference(skolemize, [status(esa)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [sk])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_ground_instantiate() {
    let problem = "fof(a, axiom, ![X] : p(X)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, ![X] : p(X), file('problem.p', a)).\
                     fof(i, plain, p(a), inference(instantiate, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [i,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_nested_instantiate() {
    let problem = "fof(a, axiom, ![X] : ![Y] : p(X, Y)).\n\
                       fof(n, axiom, ~p(a, b)).";
    let proof = "fof(a, axiom, ![X] : ![Y] : p(X, Y), file('problem.p', a)).\
                     fof(i, plain, p(a, b), inference(instantiate, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a, b), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [i,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_permuted_clausal_instantiate() {
    let problem = "cnf(a, axiom, ~p(X) | q(X)).\ncnf(n1, axiom, p(c)).\ncnf(n2, axiom, ~q(c)).";
    let proof = "cnf(a, axiom, ~p(X) | q(X), file('problem.p', a)).\
                     cnf(i, plain, q(c) | ~p(c), inference(instantiate, [status(thm)], [a])).\
                     cnf(n1, axiom, p(c), file('problem.p', n1)).\
                     cnf(n2, axiom, ~q(c), file('problem.p', n2)).\
                     cnf(r1, plain, ~p(c), inference(resolution, [status(thm)], [i, n2])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [r1, n1])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_resolution_with_duplicate_condensation() {
    let problem = "cnf(c1, axiom, ~r | q).\ncnf(c2, axiom, q | p | r).\ncnf(c3, axiom, ~q).\ncnf(c4, axiom, ~p).";
    let proof = "cnf(c1, axiom, ~r | q, file('problem.p', c1)).\
                     cnf(c2, axiom, q | p | r, file('problem.p', c2)).\
                     cnf(c3, axiom, ~q, file('problem.p', c3)).\
                     cnf(c4, axiom, ~p, file('problem.p', c4)).\
                     cnf(c5, plain, q | p, inference(resolution, [status(thm)], [c1, c2])).\
                     cnf(c6, plain, p, inference(resolution, [status(thm)], [c5, c3])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c6, c4])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

fn lower_test_formula_pair(parent_text: &str, conclusion_text: &str) -> (Formula, Formula) {
    let parent_problem = parse_tptp(parent_text).expect("parent parses");
    let conclusion_problem = parse_tptp(conclusion_text).expect("conclusion parses");
    let mut symbols = SymbolTable::new();
    let parent = lower_annotated(
        &mut symbols,
        &parent_problem.formulas[0],
        VerificationLimits::default(),
    )
    .expect("parent lowers");
    let conclusion = lower_annotated(
        &mut symbols,
        &conclusion_problem.formulas[0],
        VerificationLimits::default(),
    )
    .expect("conclusion lowers");
    (parent, conclusion)
}

fn lower_test_formulas(inputs: &[&str]) -> Vec<Formula> {
    let mut symbols = SymbolTable::new();
    inputs
        .iter()
        .map(|input| {
            let problem = parse_tptp(input).expect("formula parses");
            lower_annotated(
                &mut symbols,
                &problem.formulas[0],
                VerificationLimits::default(),
            )
            .expect("formula lowers")
        })
        .collect()
}

#[test]
fn certifies_existential_generation_from_ground_witness() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a)).", "fof(a, plain, ?[X] : p(X)).");
    assert_eq!(
        verify_existential_generation(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_existential_generation_under_universal_scope() {
    let (parent, conclusion) = lower_test_formula_pair(
        "fof(a, axiom, ![Y] : p(Y, a)).",
        "fof(a, plain, ![Y] : ?[X] : p(Y, X)).",
    );
    assert_eq!(
        verify_existential_generation(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn rejects_existential_generation_with_changed_matrix() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a)).", "fof(a, plain, ?[X] : q(X)).");
    assert!(matches!(
        verify_existential_generation(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn rejects_existential_generation_without_existential() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a)).", "fof(a, plain, p(a)).");
    assert!(matches!(
        verify_existential_generation(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn existential_generation_matching_limit_is_inconclusive() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a)).", "fof(a, plain, ?[X] : p(X)).");
    let limits = VerificationLimits {
        max_formula_nodes: 2,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_existential_generation(&[parent], &conclusion, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_conjunction_of_parents() {
    let formulas = lower_test_formulas(&[
        "fof(a, axiom, p(a)).",
        "fof(a, axiom, q(a)).",
        "fof(a, plain, p(a) & q(a)).",
    ]);
    assert_eq!(
        verify_conjunction(&formulas[..2], &formulas[2], VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_reordered_conjunction_of_parents() {
    let formulas = lower_test_formulas(&[
        "fof(a, axiom, p(a)).",
        "fof(a, axiom, q(a)).",
        "fof(a, plain, q(a) & p(a)).",
    ]);
    assert_eq!(
        verify_conjunction(&formulas[..2], &formulas[2], VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn rejects_conjunction_with_missing_parent_part() {
    let problem = "fof(a, axiom, p(a)).\nfof(b, axiom, q(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(b, axiom, q(a), file('problem.p', b)).\
                     fof(c, plain, p(a), inference(conjunction, [status(thm)], [a,b])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [c])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn conjunction_matching_limit_is_inconclusive() {
    let problem = "fof(a, axiom, p(a)).\nfof(b, axiom, q(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(b, axiom, q(a), file('problem.p', b)).\
                     fof(c, plain, (p(a) & q(a)),\
                         inference(conjunction, [status(thm)], [a,b])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [c])).";
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_split_conjunct() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a) & q(a)).", "fof(a, plain, p(a)).");
    assert_eq!(
        verify_split_conjunct(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn certifies_split_conjunct_under_universal_prefix() {
    let (parent, conclusion) = lower_test_formula_pair(
        "fof(a, axiom, ![X] : (p(X) & q(X))).",
        "fof(a, plain, ![X] : q(X)).",
    );
    assert_eq!(
        verify_split_conjunct(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Certified
    );
}

#[test]
fn rejects_split_conjunct_with_non_conjunct() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a) & q(a)).", "fof(a, plain, r(a)).");
    assert!(matches!(
        verify_split_conjunct(&[parent], &conclusion, VerificationLimits::default()),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn split_conjunct_matching_limit_is_inconclusive() {
    let (parent, conclusion) =
        lower_test_formula_pair("fof(a, axiom, p(a) & q(a)).", "fof(a, plain, q(a)).");
    let limits = VerificationLimits {
        max_equivalence_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_split_conjunct(&[parent], &conclusion, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_copy_alias() {
    let problem = "fof(a, axiom, p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(c, plain, p(a), inference(copy, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [c,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_copy_alias_for_clause_condensation() {
    let problem = "cnf(duplicate,axiom,p|p).\ncnf(negative,axiom,~p).";
    let proof = "cnf(duplicate,axiom,p|p,file('problem.p',duplicate)).\
                     cnf(single,plain,p,inference(copy,[status(thm)],[duplicate])).\
                     cnf(negative,axiom,~p,file('problem.p',negative)).\
                     cnf(bot,plain,$false,inference(resolve,[status(thm)],[single,negative])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_copy_alias_that_drops_a_distinct_literal() {
    let problem = "cnf(parent,axiom,p|q).\ncnf(negative,axiom,~p).";
    let proof = "cnf(parent,axiom,p|q,file('problem.p',parent)).\
                     cnf(single,plain,p,inference(copy,[status(thm)],[parent])).\
                     cnf(negative,axiom,~p,file('problem.p',negative)).\
                     cnf(bot,plain,$false,inference(resolve,[status(thm)],[single,negative])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_double_negation_alias() {
    let problem = "fof(a, axiom, ~~p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, ~~p(a), file('problem.p', a)).\
                     fof(d, plain, p(a),\
                         inference(double_negation, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [d,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_copy_with_changed_formula() {
    let problem = "fof(a, axiom, p(a)).\nfof(f, axiom, $false).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(c, plain, q(a), inference(copy, [status(thm)], [a])).\
                     fof(f, axiom, $false, file('problem.p', f)).\
                     fof(bot, plain, $false, inference(conjunction, [status(thm)], [c,f])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_double_negation_with_non_equivalent_formula() {
    let problem = "fof(a, axiom, p(a)).\nfof(f, axiom, $false).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(d, plain, ~~q(a), inference(double_negation, [status(thm)], [a])).\
                     fof(f, axiom, $false, file('problem.p', f)).\
                     fof(bot, plain, $false, inference(conjunction, [status(thm)], [d,f])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_excluded_middle() {
    let problem = "fof(a, axiom, p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(e, plain, (p(a) | ~p(a)),\
                         inference(excluded_middle, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(mid, plain, ~p(a), inference(resolution, [status(thm)], [e,n])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,a])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_modus_ponens_with_universal_instantiation() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(s, plain, q(a), inference(modus_ponens, [status(thm)], [rule,fact])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_modus_ponens_with_reversed_parents() {
    let problem = "fof(rule, axiom, (p(a) => q(a))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(rule, axiom, (p(a) => q(a)), file('problem.p', rule)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(s, plain, q(a), inference(modus_ponens, [status(thm)], [fact,rule])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_modus_ponens_with_forged_conclusion() {
    let problem = "fof(rule, axiom, (p(a) => q(a))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(rule, axiom, (p(a) => q(a)), file('problem.p', rule)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(s, plain, r(a), inference(modus_ponens, [status(thm)], [rule,fact])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nr])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_modus_ponens_without_an_antecedent_parent() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(s, plain, q(a), inference(modus_ponens, [status(thm)], [rule])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nq])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_bounded_horn_forward_chain() {
    let problem = "fof(r1, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(r2, axiom, ![X] : (q(X) => r(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(r1, axiom, ![X] : (p(X) => q(X)), file('problem.p', r1)).\
                     fof(r2, axiom, ![X] : (q(X) => r(X)), file('problem.p', r2)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(h, plain, r(a), inference(horn, [status(thm)], [r2,fact,r1])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [h,nr])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_horn_chain_from_universal_cnf_facts_with_renamed_goal() {
    let problem = "cnf(r1,axiom,~p(X)|q(X)).\n\
                       cnf(r2,axiom,~q(X)|r(X)).\n\
                       cnf(fact,axiom,p(Y)).\n\
                       cnf(nr,axiom,~r(Y)).";
    let proof = "cnf(r1,axiom,~p(X)|q(X),file('problem.p',r1)).\
                     cnf(r2,axiom,~q(X)|r(X),file('problem.p',r2)).\
                     cnf(fact,axiom,p(Y),file('problem.p',fact)).\
                     cnf(h,plain,r(Y),inference(horn,[status(thm)],[r2,fact,r1])).\
                     cnf(nr,axiom,~r(Y),file('problem.p',nr)).\
                     cnf(bot,plain,$false,inference(resolution,[status(thm)],[h,nr])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_horn_with_forged_conclusion() {
    let problem = "fof(r1, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(ns, axiom, ~s(a)).";
    let proof = "fof(r1, axiom, ![X] : (p(X) => q(X)), file('problem.p', r1)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(h, plain, s(a), inference(horn, [status(thm)], [fact,r1])).\
                     fof(ns, axiom, ~s(a), file('problem.p', ns)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [h,ns])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn horn_does_not_split_conjunction_antecedents() {
    let problem = "fof(rule, axiom, ((p(a) & q(a)) => r(a))).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(q, axiom, q(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(rule, axiom, ((p(a) & q(a)) => r(a)), file('problem.p', rule)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(q, axiom, q(a), file('problem.p', q)).\
                     fof(h, plain, r(a), inference(horn, [status(thm)], [rule,p,q])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [h,nr])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn horn_matching_limit_is_inconclusive() {
    let problem = parse_tptp(
        "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
             fof(fact, axiom, p(a)).\n\
             fof(nq, axiom, ~q(a)).",
    )
    .expect("problem parses");
    let proof = parse_tptp(
        "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
             fof(fact, axiom, p(a), file('problem.p', fact)).\
             fof(h, plain, q(a), inference(horn, [status(thm)], [fact,rule])).\
             fof(nq, axiom, ~q(a), file('problem.p', nq)).\
             fof(bot, plain, $false, inference(resolution, [status(thm)], [h,nq])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 0,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_consequence_as_resolution_alias() {
    let problem = "fof(p, axiom, p(a)).\nfof(np, axiom, ~p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [p,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_consequence_with_forged_non_resolution_step() {
    let problem = "fof(p, axiom, p(a)).\nfof(q, axiom, q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(q, axiom, q(a), file('problem.p', q)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [p,q])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn consequence_requires_two_parents() {
    let problem = "fof(p, axiom, p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [p])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_consequence_from_resolving_pair() {
    // Three parents where one pair resolves: extra cited parents are
    // harmless by monotonicity.
    let problem = "fof(p, axiom, p(a)).\nfof(np, axiom, ~p(a)).\nfof(q, axiom, q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(q, axiom, q(a), file('problem.p', q)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [p,np,q])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_consequence_ex_falso_single_parent() {
    let problem = "fof(p, axiom, p(a)).\nfof(np, axiom, ~p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(f, plain, $false, inference(resolution, [status(thm)], [p,np])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [f])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_consequence_when_no_pair_resolves() {
    let problem = "fof(a, axiom, p(a)).\nfof(b, axiom, p(b)).\nfof(c, axiom, q(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(b, axiom, p(b), file('problem.p', b)).\
                     fof(c, axiom, q(a), file('problem.p', c)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [a,b,c])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn consequence_pair_search_is_step_bounded() {
    // Six pairs but a budget of two: exhaustion must fail open
    // (Inconclusive) instead of running the full quadratic scan.
    let problem =
        "fof(a, axiom, p(a)).\nfof(b, axiom, p(b)).\nfof(c, axiom, q(a)).\nfof(d, axiom, q(b)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(b, axiom, p(b), file('problem.p', b)).\
                     fof(c, axiom, q(a), file('problem.p', c)).\
                     fof(d, axiom, q(b), file('problem.p', d)).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [a,b,c,d])).";
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 2,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_assume_and_rewrite_identity_aliases() {
    let problem = "fof(p, axiom, p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(a, plain, p(a), inference(assume, [status(thm)], [p])).\
                     fof(r, plain, p(a), inference(rewrite, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [r,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_assume_with_changed_formula() {
    let problem = "fof(p, axiom, p(a)).\nfof(n, axiom, ~q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(a, plain, q(a), inference(assume, [status(thm)], [p])).\
                     fof(n, axiom, ~q(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [a,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_ex_falso_from_two_contradiction_parents() {
    let problem = "fof(p, axiom, p(a)).\n\
                       fof(np, axiom, ~p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(ex, plain, q(a), inference(ex_falso, [status(thm)], [p,np])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [ex,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_ex_falso_from_a_false_parent() {
    let problem = "fof(p, axiom, p(a)).\n\
                       fof(np, axiom, ~p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(false_parent, plain, $false, inference(resolution, [status(thm)], [p,np])).\
                     fof(ex, plain, q(a), inference(ex_falso, [status(thm)], [false_parent])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [ex,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_ex_falso_without_a_contradiction() {
    let problem = "fof(p, axiom, p(a)).\n\
                       fof(q, axiom, q(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(q, axiom, q(a), file('problem.p', q)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(ex, plain, q(a), inference(ex_falso, [status(thm)], [p,q])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [ex,nq])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_ex_falso_with_wrong_parent_count() {
    let problem = "fof(p, axiom, p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(ex, plain, q(a), inference(ex_falso, [status(thm)], [p,n,p])).\
                     fof(nq, axiom, ~q(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [ex,nq])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_bounded_disjunctive_weakening() {
    let problem = "fof(src, axiom, p(a)).\n\
                       fof(nq, axiom, ~q(a)).\n\
                       fof(nr, axiom, ~r(a)).\n\
                       fof(np, axiom, ~p(a)).";
    let proof = "fof(src, axiom, p(a), file('problem.p', src)).\
                     fof(w, plain, (r(a) | p(a) | q(a)), inference(weaken, [status(thm)], [src])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(mid, plain, (r(a) | p(a)), inference(resolution, [status(thm)], [w,nq])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(last, plain, p(a), inference(resolution, [status(thm)], [mid,nr])).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [last,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_weakening_that_changes_a_parent_disjunct() {
    let problem = "fof(src, axiom, p(a) | q(a)).\nfof(nr, axiom, ~r(a)).";
    let proof = "fof(src, axiom, p(a) | q(a), file('problem.p', src)).\
                     fof(w, plain, p(a) | r(a), inference(weaken, [status(thm)], [src])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [w,nr])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_weakening_with_non_disjunctive_conclusion() {
    let problem = "fof(src, axiom, p(a)).\nfof(np, axiom, ~p(a)).";
    let proof = "fof(src, axiom, p(a), file('problem.p', src)).\
                     fof(w, plain, (p(a) & q(a)), inference(weaken, [status(thm)], [src])).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [w,np])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn weaken_matching_limit_is_inconclusive() {
    let problem = parse_tptp("fof(src, axiom, p(a) | q(a)).\nfof(nr, axiom, ~r(a)).")
        .expect("problem parses");
    let proof = parse_tptp(
        "fof(src, axiom, p(a) | q(a), file('problem.p', src)).\
             fof(w, plain, (p(a) | q(a) | r(a)), inference(weaken, [status(thm)], [src])).\
             fof(nr, axiom, ~r(a), file('problem.p', nr)).\
             fof(bot, plain, $false, inference(resolution, [status(thm)], [w,nr])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_reflexivity_from_a_dependency_parent() {
    let problem = "fof(src, axiom, p(a)).\nfof(neg, axiom, ~p(a)).";
    let proof = "fof(src, axiom, p(a), file('problem.p', src)).\
                     fof(eq, plain, f(a) = f(a), inference(reflexivity, [status(thm)], [src])).\
                     fof(pair, plain, (f(a) = f(a) & p(a)), inference(conjunction, [status(thm)], [eq,src])).\
                     fof(selected, plain, p(a), inference(split_conjunct, [status(thm)], [pair])).\
                     fof(neg, axiom, ~p(a), file('problem.p', neg)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [selected,neg])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_reflexivity_with_non_reflexive_equality() {
    let problem = "fof(src, axiom, p(a)).";
    let proof = "fof(src, axiom, p(a), file('problem.p', src)).\
                     fof(eq, plain, a = b, inference(reflexivity, [status(thm)], [src])).\
                     fof(pair, plain, (a = b & p(a)), inference(conjunction, [status(thm)], [eq,src])).\
                     fof(selected, plain, p(a), inference(split_conjunct, [status(thm)], [pair])).\
                     fof(neg, axiom, ~p(a), file('problem.p', src)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [selected,neg])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_reflexivity_without_a_parent() {
    let problem = "fof(src, axiom, p(a)).";
    let proof = "fof(src, axiom, p(a), file('problem.p', src)).\
                     fof(eq, plain, a = a, inference(reflexivity, [status(thm)], [src,src])).\
                     fof(neg, axiom, ~p(a), file('problem.p', src)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [src,neg])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_ground_equality_transitivity() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(bc, axiom, b = c).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(bc, axiom, b = c, file('problem.p', bc)).\
                     fof(ac, plain, a = c, inference(transitivity, [status(thm)], [ab,bc])).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(pair, plain, (a = c & p(a)), inference(conjunction, [status(thm)], [ac,p])).\
                     fof(selected, plain, p(a), inference(split_conjunct, [status(thm)], [pair])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [selected,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_transitivity_with_reversed_orientation() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(cb, axiom, c = b).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(cb, axiom, c = b, file('problem.p', cb)).\
                     fof(ac, plain, a = c, inference(transitivity, [status(thm)], [ab,cb])).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(pair, plain, (a = c & p(a)), inference(conjunction, [status(thm)], [ac,p])).\
                     fof(selected, plain, p(a), inference(split_conjunct, [status(thm)], [pair])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [selected,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_transitivity_with_wrong_middle_term() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(cd, axiom, c = d).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(cd, axiom, c = d, file('problem.p', cd)).\
                     fof(ad, plain, a = d, inference(transitivity, [status(thm)], [ab,cd])).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [p,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn transitivity_with_variables_is_inconclusive() {
    let problem =
        parse_tptp("fof(ab, axiom, a = b).\nfof(bc, axiom, b = c).").expect("problem parses");
    let proof = parse_tptp(
        "fof(ab, axiom, X = b, file('problem.p', ab)).\
             fof(bc, axiom, b = c, file('problem.p', bc)).\
             fof(ac, plain, X = c, inference(transitivity, [status(thm)], [ab,bc])).\
             fof(n, axiom, ~p(a), file('problem.p', n)).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [n,n])).",
    )
    .expect("proof parses");
    assert!(matches!(
        verify_strict(&problem, &proof, VerificationLimits::default()),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_equality_normalization_predicate_rewrite() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(b)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(b), file('problem.p', n)).\
                     fof(na, plain, ~p(a), inference(equality_normalization, [status(thm)], [n,ab])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [na,p])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_normalization_multi_parent_chain() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(bc, axiom, b = c).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(c)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(bc, axiom, b = c, file('problem.p', bc)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(c), file('problem.p', n)).\
                     fof(na, plain, ~p(a), inference(equality_normalization, [status(thm)], [n,ab,bc])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [na,p])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_normalization_any_representative() {
    // The search-side union-find is rank-based while the kernel is
    // left-biased: both agree on connectivity but may elect different
    // class representatives. A conclusion using the `b` representative
    // must certify just like the `a` form above.
    let problem = "fof(bc, axiom, b = c).\n\
                       fof(ab, axiom, a = b).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(c)).";
    let proof = "fof(bc, axiom, b = c, file('problem.p', bc)).\
                     fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(c), file('problem.p', n)).\
                     fof(nb, plain, ~p(b), inference(equality_normalization, [status(thm)], [n,bc])).\
                     fof(pb, plain, p(b), inference(equality_normalization, [status(thm)], [p,ab])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [nb,pb])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_normalization_target_last() {
    // Parent order must not matter: the target is the parent that is
    // not a positive ground unit equality.
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(b)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(b), file('problem.p', n)).\
                     fof(na, plain, ~p(a), inference(equality_normalization, [status(thm)], [ab,n])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [na,p])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_normalization_to_empty_clause() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(neq, axiom, ~(a = b)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(neq, axiom, ~(a = b), file('problem.p', neq)).\
                     fof(bot, plain, $false, inference(equality_normalization, [status(thm)], [neq,ab])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_equality_normalization_forged_conclusion() {
    let problem = "fof(ab, axiom, a = b).\n\
                       fof(p, axiom, p(a)).\n\
                       fof(n, axiom, ~p(b)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(n, axiom, ~p(b), file('problem.p', n)).\
                     fof(bad, plain, ~r(a), inference(equality_normalization, [status(thm)], [n,ab])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [p,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_equality_normalization_non_unit_equality_parent() {
    let problem = "fof(dis, axiom, (a = b | c = d)).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(dis, axiom, (a = b | c = d), file('problem.p', dis)).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bad, plain, ~p(b), inference(equality_normalization, [status(thm)], [n,dis])).\
                     fof(p, axiom, p(a), file('problem.p', p)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [p,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_equality_normalization_non_equality_parent() {
    let problem = "fof(q, axiom, q(a)).\n\
                       fof(n, axiom, ~p(b)).";
    let proof = "fof(q, axiom, q(a), file('problem.p', q)).\
                     fof(n, axiom, ~p(b), file('problem.p', n)).\
                     fof(bad, plain, ~p(b), inference(equality_normalization, [status(thm)], [n,q])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [n,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_equality_normalization_positive_reflexive_target() {
    let problem = "fof(ab, axiom, a = b).";
    let proof = "fof(ab, axiom, a = b, file('problem.p', ab)).\
                     fof(bad, plain, a = b, inference(equality_normalization, [status(thm)], [ab,ab])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [bad,bad])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_equality_normalization_missing_equality_parents() {
    let problem = "fof(n, axiom, ~p(b)).";
    let proof = "fof(n, axiom, ~p(b), file('problem.p', n)).\
                     fof(bad, plain, ~p(b), inference(equality_normalization, [status(thm)], [n])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [n,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn equality_normalization_non_ground_parent_is_inconclusive() {
    let problem =
        parse_tptp("fof(ab, axiom, X = b).\nfof(n, axiom, ~p(X)).").expect("problem parses");
    let proof = parse_tptp(
        "fof(ab, axiom, X = b, file('problem.p', ab)).\
             fof(n, axiom, ~p(b), file('problem.p', n)).\
             fof(bad, plain, ~p(b), inference(equality_normalization, [status(thm)], [n,ab])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [n,n])).",
    )
    .expect("proof parses");
    assert!(matches!(
        verify_strict(&problem, &proof, VerificationLimits::default()),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_commute_and_instantiate_mp_aliases() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(s, plain, q(a), inference(instantiate_mp, [status(thm)], [rule,fact])).\
                     fof(em, plain, (q(a) | ~q(a)), inference(excluded_middle, [status(thm)], [s])).\
                     fof(commuted, plain, (~q(a) | q(a)), inference(commute, [status(thm)], [em])).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(mid, plain, ~q(a), inference(resolution, [status(thm)], [commuted,nq])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,s])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_instantiate_mp_with_forged_conclusion() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(fact, axiom, p(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(fact, axiom, p(a), file('problem.p', fact)).\
                     fof(s, plain, r(a), inference(instantiate_mp, [status(thm)], [rule,fact])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nr])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_contrapositive_and_disjunctive_syllogism() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(nq, axiom, ~q(a)).\n\
                       fof(disj, axiom, (r(a) | q(a))).\n\
                       fof(nq2, axiom, ~q(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(np, plain, ~p(a), inference(contrapositive, [status(thm)], [rule,nq])).\
                     fof(disj, axiom, (r(a) | q(a)), file('problem.p', disj)).\
                     fof(nq2, axiom, ~q(a), file('problem.p', nq)).\
                     fof(r, plain, r(a), inference(disjunctive_syllogism, [status(thm)], [disj,nq2])).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(mid, plain, $false, inference(resolution, [status(thm)], [r,nr])).\
                     fof(ex, plain, p(a), inference(ex_falso, [status(thm)], [mid])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [ex,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_contrapositive_with_forged_conclusion() {
    let problem = "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
                       fof(nq, axiom, ~q(a)).\n\
                       fof(nr, axiom, ~r(a)).";
    let proof = "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(nr, axiom, ~r(a), file('problem.p', nr)).\
                     fof(np, plain, ~p(a), inference(contrapositive, [status(thm)], [rule,nr])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [np,nq])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_disjunctive_syllogism_with_wrong_remaining_disjunct() {
    let problem = "fof(disj, axiom, (p(a) | q(a))).\n\
                       fof(nq, axiom, ~q(a)).\n\
                       fof(ns, axiom, ~s(a)).";
    let proof = "fof(disj, axiom, (p(a) | q(a)), file('problem.p', disj)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     fof(s, plain, s(a), inference(disjunctive_syllogism, [status(thm)], [disj,nq])).\
                     fof(ns, axiom, ~s(a), file('problem.p', ns)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,ns])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_paramodulation_in_both_parent_orders() {
    let problem = "fof(eq, axiom, f(a) = b).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(b)).";
    let proof = "fof(eq, axiom, f(a) = b, file('problem.p', eq)).\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\
                     fof(first, plain, p(b), inference(paramodulation, [status(thm)], [eq,target])).\
                     fof(second, plain, p(b), inference(paramodulation, [status(thm)], [target,eq])).\
                     fof(neg, axiom, ~p(b), file('problem.p', neg)).\
                     fof(bot1, plain, $false, inference(resolution, [status(thm)], [first,neg])).\
                     fof(pair, plain, (p(b) & $false), inference(conjunction, [status(thm)], [second,bot1])).\
                     fof(bot, plain, $false, inference(split_conjunct, [status(thm)], [pair])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_paramodulation_conclusion() {
    let problem = "fof(eq, axiom, f(a) = b).\nfof(target, axiom, p(f(a))).";
    let proof = "fof(eq, axiom, f(a) = b, file('problem.p', eq)).\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\
                     fof(s, plain, q(b), inference(paramodulation, [status(thm)], [eq,target])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s,s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn modus_ponens_matching_limit_is_inconclusive() {
    let problem = parse_tptp(
        "fof(rule, axiom, ![X] : (p(X) => q(X))).\n\
             fof(fact, axiom, p(a)).\n\
             fof(nq, axiom, ~q(a)).",
    )
    .expect("problem parses");
    let proof = parse_tptp(
        "fof(rule, axiom, ![X] : (p(X) => q(X)), file('problem.p', rule)).\
             fof(fact, axiom, p(a), file('problem.p', fact)).\
             fof(s, plain, q(a), inference(modus_ponens, [status(thm)], [rule,fact])).\
             fof(nq, axiom, ~q(a), file('problem.p', nq)).\
             fof(bot, plain, $false, inference(resolution, [status(thm)], [s,nq])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_excluded_middle_with_changed_formula() {
    let problem = "fof(a, axiom, p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\
                     fof(e, plain, (q(a) | ~q(a)),\
                         inference(excluded_middle, [status(thm)], [a])).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [a,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn matches_leaf_by_provenance_after_name_mismatch() {
    let problem = "fof(alias, axiom, p(a)).\nfof(source_name, axiom, q(a)).\nfof(n, axiom, ~q(a)).";
    let proof = "fof(alias, axiom, q(a), file('problem.p', source_name)).\
                     fof(n, axiom, ~q(a), file('problem.p', n)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [alias,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn excluded_middle_matching_limit_is_inconclusive() {
    let problem = parse_tptp("fof(a, axiom, (p(a) & q(a) & r(a))).").expect("problem parses");
    let proof = parse_tptp(
        "fof(a, axiom, (p(a) & q(a) & r(a)), file('problem.p', a)).\
             fof(e, plain, ((p(a) & q(a) & r(a)) | ~(p(a) & q(a) & r(a))),\
                 inference(excluded_middle, [status(thm)], [a])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [e])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_formula_nodes: 2,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_instantiate_with_inconsistent_substitution() {
    let problem = "fof(a, axiom, ![X] : p(X, X)).";
    let proof = "fof(a, axiom, ![X] : p(X, X), file('problem.p', a)).\
                     fof(i, plain, p(a, b), inference(instantiate, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [i])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_instantiate_with_changed_matrix() {
    let problem = "fof(a, axiom, ![X] : p(X)).";
    let proof = "fof(a, axiom, ![X] : p(X), file('problem.p', a)).\
                     fof(i, plain, q(a), inference(instantiate, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [i])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn instantiate_matching_limit_is_inconclusive() {
    let problem = parse_tptp("fof(a, axiom, ![X] : p(X)).").expect("problem parses");
    let proof = parse_tptp(
        "fof(a, axiom, ![X] : p(X), file('problem.p', a)).\
             fof(i, plain, p(a), inference(instantiate, [status(thm)], [a])).\
             fof(bot, plain, $false, inference(limit_wrapper, [status(thm)], [i])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_equivalence_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_non_fresh_definition_symbol() {
    let problem = "fof(d, axiom, p(a)).";
    let proof = "fof(d, definition, ![X] : (p(X) <=> q(X)), introduced(definition, [new_symbols(definition, [p])])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [d])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_recursive_definition() {
    let problem = "fof(a, axiom, p(a)).";
    let proof = "fof(d, definition, ![X] : (d0(X) <=> (p(X) | d0(X))), introduced(definition, [new_symbols(definition, [d0])])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [d])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_forged_cnf_clause() {
    let problem = "fof(a, axiom, p(a) | q(a)).";
    let proof = "fof(a, axiom, p(a) | q(a), file('problem.p', a)).\n\
                     cnf(s, plain, p(b), inference(cnf_transformation, [status(thm)], [a])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_constant_skolemization() {
    let problem = "fof(a, axiom, ?[X] : p(X)).\nfof(n, axiom, ![X] : ~p(X)).";
    let proof = "fof(a, axiom, ?[X] : p(X), file('problem.p', a)).\n\
                     fof(s, plain, p(sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(n, axiom, ![X] : ~p(X), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_duplicate_skolemization_of_identical_parent() {
    // The prover exports one skolemisation per clausification path,
    // so the same parent can be skolemised twice with the same
    // symbols (COM127+1 derives c361 from c360 and the identical
    // c106967 from c106959). The repeat re-derives an established
    // pair and creates no new witness roles.
    let problem = "fof(a, axiom, ?[X] : p(X)).\nfof(n, axiom, ![Y] : ~p(Y)).";
    let proof = "fof(a, axiom, ?[X] : p(X), file('problem.p', a)).\n\
                     fof(s1, plain, p(sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(s2, plain, p(sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(n, axiom, ![Y] : ~p(Y), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s2,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn duplicate_skolemization_cannot_reassign_existing_witnesses() {
    // Reusing the same symbol for a different existential position is
    // not an identical re-derivation, even when the source formula is
    // unchanged. The exact certified pair memo must fail closed.
    let problem = "fof(a, axiom, ?[X,Y] : p(X,Y)).";
    let proof = "fof(a, axiom, ?[X,Y] : p(X,Y), file('problem.p', a)).\
                     fof(s1, plain, p(sk0,sk1), inference(skolemisation, [status(esa)], [a])).\
                     fof(s2, plain, p(sk1,sk0), inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s2])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn skolemization_symbol_reuse_for_different_existential_stays_inconclusive() {
    // Reusing one witness constant for two different existentials
    // must stay fail-closed: the memoized pair does not match, and
    // the fresh-symbol path is unavailable.
    let problem = "fof(a, axiom, ?[X] : p(X)).\nfof(b, axiom, ?[Y] : q(Y)).";
    let proof = "fof(a, axiom, ?[X] : p(X), file('problem.p', a)).\n\
                     fof(b, axiom, ?[Y] : q(Y), file('problem.p', b)).\n\
                     fof(s1, plain, p(sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(s2, plain, q(sk0), inference(skolemisation, [status(esa)], [b])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s2])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn definition_folding_hoists_beyond_sixteen_quantifier_layers() {
    // LCL674+1.010 c169 shape: the defined block `(p & r)` spans across a
    // vacuous quantifier placement, and each outer loop iteration can pull
    // one layer outward. A fixed 16-pass hoist cap left the body unmatched;
    // the shared definition-step budget must bound the loop instead.
    let quantified = (1..=17).fold("p".to_string(), |body, i| format!("![X{i}] : ({body})"));
    let source = format!("({quantified} & r)");
    let problem = format!(
        "fof(src, axiom, {source}).\n\
         fof(np, axiom, ~p).\n\
         fof(nr, axiom, ~r)."
    );
    let proof = format!(
        "fof(src, axiom, {source}, file('problem.p', src)).\n\
         fof(np, axiom, ~p, file('problem.p', np)).\n\
         fof(nr, axiom, ~r, file('problem.p', nr)).\n\
         fof(d, definition, (d <=> (p & r)), introduced(definition, [new_symbols(definition, [d])])).\n\
         cnf(main, plain, d, inference(cnf_transformation, [status(thm)], [src,d])).\n\
         cnf(m1, plain, ~d | p, inference(cnf_transformation, [status(thm)], [src,d])).\n\
         cnf(m3, plain, ~d, inference(resolution, [status(thm)], [m1,np])).\n\
         cnf(bot, plain, $false, inference(resolution, [status(thm)], [main,m3]))."
    );
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
}

#[test]
fn definition_folding_prefers_specialized_overlapping_body() {
    // SYN917+1 c195 shape: a variable definition body can first consume a
    // ground subformula needed by another introduced definition. A complete
    // citation fold must retry with the more constrained body first.
    let problem = "fof(src, axiom, (p(b) & ~p(a)) & ![X]: (p(X) & ~p(a))).\n\
                   fof(np, axiom, ~p(b)).";
    let proof = "fof(src, axiom, (p(b) & ~p(a)) & ![X]: (p(X) & ~p(a)), file('problem.p', src)).\n\
                 fof(np, axiom, ~p(b), file('problem.p', np)).\n\
                 fof(general, definition, ![X]: ((general(X) <=> (p(X) & ~p(a)))), introduced(definition, [new_symbols(definition, [general])])).\n\
                 fof(specific, definition, (specific <=> (p(b) & ~p(a))), introduced(definition, [new_symbols(definition, [specific])])).\n\
                 cnf(main, plain, specific, inference(cnf_transformation, [status(thm)], [src,general,specific])).\n\
                 cnf(dir, plain, ~specific | p(b), inference(cnf_transformation, [status(thm)], [specific])).\n\
                 cnf(ns, plain, ~specific, inference(resolution, [status(thm)], [dir,np])).\n\
                 cnf(bot, plain, $false, inference(resolution, [status(thm)], [main,ns])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn large_quantified_cnf_normalization_uses_formula_size_budget() {
    // ALG196+1 c3916: a source formula with several thousand atomic leaves is
    // admitted by max_formula_nodes, so prenexing its NNF must not fail the
    // much smaller equivalence-matching budget. The normalized matrix must
    // retain every conjunct.
    let mut symbols = SymbolTable::new();
    let predicate = symbols.intern("p");
    let constant = symbols.intern("a");
    let parts = (0..6_000)
        .map(|_| Formula::atom(Atom::Pred(predicate, vec![Term::constant(constant)])))
        .collect::<Vec<_>>();
    let formula = Formula::and(parts);
    let limits = VerificationLimits::default();
    assert!(formula_size(&formula) > limits.max_equivalence_steps);
    assert!(formula_size(&formula) <= limits.max_formula_nodes);
    let normalized = normalize_quantified_cnf(&formula, limits)
        .expect("formula within max_formula_nodes must normalize");
    assert_eq!(formula_size(&normalized), formula_size(&formula));

    // Quantified disjuncts batch-rename their prefixes once and charge that
    // traversal, so a formula below max_formula_nodes still normalizes in
    // linear work while an over-budget prenex work amount fails closed.
    let quantified = Formula::or(vec![
        Formula::forall(
            0,
            Formula::and(
                (0..2_500)
                    .map(|_| Formula::atom(Atom::Pred(predicate, vec![Term::var(0)])))
                    .collect(),
            ),
        ),
        Formula::forall(
            1,
            Formula::and(
                (0..2_500)
                    .map(|_| Formula::atom(Atom::Pred(predicate, vec![Term::var(1)])))
                    .collect(),
            ),
        ),
    ]);
    let normalized = normalize_quantified_cnf(&quantified, limits)
        .expect("quantified formula within max_formula_nodes must normalize");
    assert_eq!(formula_size(&normalized), formula_size(&quantified));

    let small_quantified = Formula::or(vec![
        Formula::forall(
            0,
            Formula::and(
                (0..50)
                    .map(|_| Formula::atom(Atom::Pred(predicate, vec![Term::var(0)])))
                    .collect(),
            ),
        ),
        Formula::forall(
            1,
            Formula::and(
                (0..50)
                    .map(|_| Formula::atom(Atom::Pred(predicate, vec![Term::var(1)])))
                    .collect(),
            ),
        ),
    ]);
    let tight_limits = VerificationLimits {
        max_formula_nodes: 250,
        ..limits
    };
    assert!(formula_size(&small_quantified) <= tight_limits.max_formula_nodes);
    let verdict = normalize_quantified_cnf(&small_quantified, tight_limits);
    assert!(
        matches!(
            verdict,
            Err(KernelVerdict::Inconclusive(ref reason)) if reason.contains("matching-step limit")
        ),
        "unexpected tight-limit verdict: {verdict:?}"
    );

    // The independent formula-size ceiling still fails closed.
    let too_large = Formula::and(
        (0..200_000)
            .map(|_| Formula::atom(Atom::Pred(predicate, Vec::new())))
            .collect(),
    );
    assert!(matches!(
        normalize_quantified_cnf(&too_large, limits),
        Err(KernelVerdict::Inconclusive(_))
    ));
}

#[test]
fn certifies_vacuous_existential_elimination() {
    // `?[X] : p` with X absent from the matrix is equivalent to `p`; removing
    // the vacuous binder introduces no fresh witness symbol (SYN400/932/933).
    let problem = "fof(a, axiom, q | ?[X] : p).\n\
                       fof(nq, axiom, ~q).\n\
                       fof(np, axiom, ~p).";
    let proof = "fof(a, axiom, q | ?[X] : p, file('problem.p', a)).\n\
                     fof(s, plain, q | p, inference(skolemisation, [status(esa)], [a])).\n\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\n\
                     fof(np, axiom, ~p, file('problem.p', np)).\n\
                     fof(mid, plain, p, inference(resolution, [status(thm)], [s,nq])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn non_vacuous_existential_elimination_without_fresh_symbol_is_not_certified() {
    // `?[X] : p(X)` cannot be replaced by `p(a)` without a fresh Skolem
    // witness, even when `a` already occurs in the problem. It must never be
    // certified by the vacuous-binder fast path.
    let problem = "fof(a, axiom, ?[X] : p(X)).\n\
                       fof(has_a, axiom, q(a)).\n\
                       fof(np, axiom, ![X] : ~p(X)).";
    let proof = "fof(a, axiom, ?[X] : p(X), file('problem.p', a)).\n\
                     fof(has_a, axiom, q(a), file('problem.p', has_a)).\n\
                     fof(s, plain, p(a), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s,np])).";
    let verdict = check(problem, proof);
    assert!(
        matches!(verdict, KernelVerdict::Inconclusive(_)),
        "non-vacuous existential without fresh witness must fail closed, got {verdict:?}"
    );
}

#[test]
fn vacuous_existential_elimination_rejects_changed_matrix() {
    let problem = "fof(a, axiom, ?[X] : p).\n\
                       fof(np, axiom, ~q).";
    let proof = "fof(a, axiom, ?[X] : p, file('problem.p', a)).\n\
                     fof(np, axiom, ~q, file('problem.p', np)).\n\
                     fof(s, plain, q, inference(skolemisation, [status(esa)], [a])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,np])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_scoped_skolemization() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : p(X, Y)).\nfof(n, axiom, ![X] : ~p(a, X)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : p(X, Y), file('problem.p', a)).\n\
                     fof(s, plain, ![X] : p(X, sk0(X)), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(n, axiom, ![X] : ~p(a, X), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_skolemization_that_reorders_preserved_existential_scope() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : ?[Z] : p(X, Y, Z)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : ?[Z] : p(X, Y, Z), file('problem.p', a)).\
                     fof(s, plain, ?[Y] : ![X] : p(X, Y, sk0(X)), inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s,s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_nested_multi_existential_skolemization() {
    let problem = "fof(a, axiom, ?[X] : (![Y] : ?[Z] : (p(X, Z) | q(Y, Z)))).\n\
                       fof(np, axiom, ![X,Y] : ~p(X, Y)).\n\
                       fof(nq, axiom, ![X,Y] : ~q(X, Y)).";
    let proof = "fof(a, axiom, ?[X] : (![Y] : ?[Z] : (p(X, Z) | q(Y, Z))), file('problem.p', a)).\n\
                     fof(s, plain, ![Y] : (p(sk0, sk1(Y)) | q(Y, sk1(Y))), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(np, axiom, ![X,Y] : ~p(X, Y), file('problem.p', np)).\n\
                     fof(mid, plain, q(Y, sk1(Y)), inference(resolution, [status(thm)], [s,np])).\n\
                     fof(nq, axiom, ![X,Y] : ~q(X, Y), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_regrouped_universal_skolemization() {
    let problem = "fof(a, axiom, ![X] : (? [Y] : (![Z] : (? [W] : (p(X, Y) | q(Z, W)))))).\n\
                       fof(np, axiom, ![X,Y] : ~p(X, Y)).\n\
                       fof(nq, axiom, ![X,Y] : ~q(X, Y)).";
    let proof = "fof(a, axiom, ![X] : (? [Y] : (![Z] : (? [W] : (p(X, Y) | q(Z, W))))), file('problem.p', a)).\
                     fof(s, plain, ![X,Z] : (p(X, sk0(X)) | q(Z, sk1(X,Z))), inference(skolemisation, [status(esa)], [a])).\
                     fof(np, axiom, ![X,Y] : ~p(X, Y), file('problem.p', np)).\
                     fof(mid, plain, q(Z, sk1(X,Z)), inference(resolution, [status(thm)], [s,np])).\
                     fof(nq, axiom, ![X,Y] : ~q(X, Y), file('problem.p', nq)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_associative_reordered_skolemization_matrix() {
    let problem = "fof(a, axiom, ?[X] : (p(X) | (q(X) | r(X)))).\n\
                      fof(np, axiom, ~p(X)).\n\
                       fof(nq, axiom, ~q(X)).\
                       fof(nr, axiom, ~r(X)).";
    let proof = "fof(a, axiom, ?[X] : (p(X) | (q(X) | r(X))), file('problem.p', a)).\
                     fof(s, plain, (q(sk0) | r(sk0)) | p(sk0), inference(skolemisation, [status(esa)], [a])).\
                     fof(np, axiom, ~p(X), file('problem.p', np)).\
                     fof(mid, plain, q(sk0) | r(sk0), inference(resolution, [status(thm)], [s,np])).\
                     fof(nq, axiom, ~q(X), file('problem.p', nq)).\
                     fof(last, plain, r(sk0), inference(resolution, [status(thm)], [mid,nq])).\
                     fof(nr, axiom, ~r(X), file('problem.p', nr)).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [last,nr])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_skolemization_of_existentials_in_separate_disjuncts() {
    // KRS168+1 c15->c16: three existential binders occur in separate
    // disjuncts, and each is replaced by its own fresh constant. The same
    // constants first occur as arbitrary instantiation terms in unrelated
    // branches of the proof DAG. Such an occurrence is not a declaration
    // and must not make the later Skolem symbols appear non-fresh.
    let problem = "fof(src, axiom, ((?[X0] : (~p(X0) | q(X0)) | ?[X1] : ((r(X1) | ~s(X1)) & (~r(X1) | s(X1)))) | ?[X2] : ((u(X2) | v(X2)) & (~u(X2) | ~v(X2))))).\n\
                       fof(u0, axiom, ![Y] : h(Y)).\n\
                       fof(u1, axiom, ![Y] : k(Y)).\n\
                       fof(a, axiom, z).\n\
                       fof(n, axiom, ~z).";
    let proof = "fof(src, axiom, ((?[X0] : (~p(X0) | q(X0)) | ?[X1] : ((r(X1) | ~s(X1)) & (~r(X1) | s(X1)))) | ?[X2] : ((u(X2) | v(X2)) & (~u(X2) | ~v(X2)))), file('problem.p', src)).\n\
                      fof(u0, axiom, ![Y] : h(Y), file('problem.p', u0)).\n\
                      fof(use0, plain, h(sk0), inference(instantiation, [status(thm)], [u0])).\n\
                      fof(u1, axiom, ![Y] : k(Y), file('problem.p', u1)).\n\
                      fof(use1, plain, k(sk1), inference(instantiation, [status(thm)], [u1])).\n\
                      fof(sk, plain, (((~p(sk0) | q(sk0)) | ((r(sk1) | ~s(sk1)) & (~r(sk1) | s(sk1)))) | ((u(sk2) | v(sk2)) & (~u(sk2) | ~v(sk2)))), inference(skolemisation, [status(esa)], [src])).\n\
                      fof(a, axiom, z, file('problem.p', a)).\n\
                      fof(n, axiom, ~z, file('problem.p', n)).\n\
                      fof(bot, plain, $false, inference(resolution, [status(thm)], [a, n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_skolemization_with_extra_witness_argument() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : p(X, Y)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : p(X, Y), file('problem.p', a)).\
                     fof(s, plain, ![X] : p(X, sk0(X, X)), inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_nested_skolemization_that_drops_matrix_content() {
    let problem = "fof(a, axiom, ?[X] : (![Y] : ?[Z] : (p(X, Z) | q(Y, Z)))).";
    let proof = "fof(a, axiom, ?[X] : (![Y] : ?[Z] : (p(X, Z) | q(Y, Z))), file('problem.p', a)).\
                     fof(s, plain, ![Y] : p(sk0, sk1(Y)), inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn skolemization_matching_limit_is_inconclusive() {
    let problem = parse_tptp("fof(a, axiom, ![X] : ?[Y] : p(X, Y)).").expect("problem parses");
    let proof = parse_tptp(
        "fof(a, axiom, ![X] : ?[Y] : p(X, Y), file('problem.p', a)).\
             fof(s, plain, ![X] : p(X, sk0(X)), inference(skolemisation, [status(esa)], [a])).\
             fof(bot, plain, $false, inference(limit_wrapper, [status(thm)], [s])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_skolem_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_skolem_that_drops_universal_scope() {
    let problem = "fof(a, axiom, ![X] : ?[Y] : p(X, Y)).\nfof(n, axiom, ![X] : ~p(a, X)).";
    let proof = "fof(a, axiom, ![X] : ?[Y] : p(X, Y), file('problem.p', a)).\n\
                     fof(s, plain, ![X] : p(X, sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(n, axiom, ![X] : ~p(a, X), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_skolem_witness_reuse_across_existentials() {
    let problem = "fof(a, axiom, ?[X] : ?[Y] : p(X, Y)).\n\
                       fof(n, axiom, ![X] : ![Y] : ~(p(X, Y))).";
    let proof = "fof(a, axiom, ?[X] : ?[Y] : p(X, Y), file('problem.p', a)).\n\
                     fof(s, plain, p(sk0, sk0), inference(skolemisation, [status(esa)], [a])).\n\
                     fof(n, axiom, ![X] : ![Y] : ~(p(X, Y)), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_negated_universal_skolemization() {
    let problem = "fof(a, axiom, ![X] : r(X)).\n\
                       fof(c, conjecture, ![X] : r(X)).";
    let proof = "fof(a, axiom, ![X] : r(X), file('problem.p', a)).\
                     fof(c, conjecture, ![X] : r(X), file('problem.p', c)).\
                     fof(neg, negated_conjecture, ~![X] : r(X),\
                         inference(negated_conjecture, [status(cth)], [c])).\
                     fof(sk, plain, ~r(sk0),\
                         inference(skolemisation, [status(esa)], [neg])).\
                     fof(bot, plain, $false,\
                         inference(resolution, [status(thm)], [a, sk])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_scoped_negated_universal_skolemization() {
    let problem = "fof(a, axiom, ![U] : ~(![X] : p(U, X))).\n\
                       fof(n, axiom, ![U,X] : p(U, X)).";
    let proof = "fof(a, axiom, ![U] : ~(![X] : p(U, X)), file('problem.p', a)).\
                     fof(n, axiom, ![U,X] : p(U, X), file('problem.p', n)).\
                     fof(sk, plain, ![U] : ~p(U, sk0(U)),\
                         inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false,\
                         inference(resolution, [status(thm)], [n, sk])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_negated_skolemization_with_dropped_scope() {
    let problem = "fof(a, axiom, ![U] : ~(![X] : p(U, X))).";
    let proof = "fof(a, axiom, ![U] : ~(![X] : p(U, X)), file('problem.p', a)).\
                     fof(sk, plain, ![U] : ~p(U, sk0),\
                         inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false,\
                         inference(consequence, [status(thm)], [sk])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_skolemization_of_universal_effective_quantifier() {
    let problem = "fof(a, axiom, ~?[X] : p(X)).";
    let proof = "fof(a, axiom, ~?[X] : p(X), file('problem.p', a)).\
                     fof(sk, plain, ~p(sk0),\
                         inference(skolemisation, [status(esa)], [a])).\
                     fof(bot, plain, $false,\
                         inference(consequence, [status(thm)], [sk])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn negated_skolemization_matching_limit_is_inconclusive() {
    let problem = parse_tptp("fof(a, axiom, ~![X] : p(X)).").expect("problem parses");
    let proof = parse_tptp(
        "fof(a, axiom, ~![X] : p(X), file('problem.p', a)).\
             fof(sk, plain, ~p(sk0), inference(skolemisation, [status(esa)], [a])).\
             fof(bot, plain, $false, inference(consequence, [status(thm)], [sk])).",
    )
    .expect("proof parses");
    let limits = VerificationLimits {
        max_skolem_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_vampire_dependent_multi_parent_skolemization() {
    let problem = "fof(source, axiom, ?[X] : (p(X) | ?[Y] : r(X, Y))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nr, axiom, ![X,Y] : ~r(X, Y)).";
    let proof = "fof(source, axiom, ?[X] : (p(X) | ?[Y] : r(X, Y)), file('problem.p', source)).\
                     fof(ax_outer, plain,\
                         ((? [X] : (p(X) | ? [Y] : r(X, Y)))\
                          => (p(sk0) | ? [Y] : r(sk0, Y))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(ax_inner, plain,\
                         ((? [Y] : r(sk0, Y)) => r(sk0, sk1)),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) | r(sk0, sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0, sk1])],\
                                   [source, ax_inner, ax_outer])).\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
                     fof(nr, axiom, ![X,Y] : ~r(X, Y), file('problem.p', nr)).\
                      fof(mid, plain, r(sk0, sk1), inference(resolution, [status(thm)], [step, np])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid, nr])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_multi_existential_skolem_axiom() {
    let problem = "fof(source, axiom, ?[X] : ?[Y] : (p(X) | q(Y))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nq, axiom, ![X] : ~q(X)).";
    let proof = "fof(source, axiom, ?[X] : ?[Y] : (p(X) | q(Y)), file('problem.p', source)).\
                     fof(ax, plain,\
                         ((? [X] : ? [Y] : (p(X) | q(Y))) => (p(sk0) | q(sk1))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) | q(sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0, sk1])],\
                                   [source, ax])).\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
                     fof(nq, axiom, ![X] : ~q(X), file('problem.p', nq)).\
                     fof(mid, plain, q(sk1), inference(resolution, [status(thm)], [step, np])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid, nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_multi_parent_skolemization_conclusion() {
    let problem = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y))).";
    let proof = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y)), file('problem.p', source)).\
                     fof(ax_outer, plain,\
                         ((? [X] : (p(X) & ? [Y] : r(X, Y)))\
                          => (p(sk0) & ? [Y] : r(sk0, Y))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(ax_inner, plain,\
                         ((? [Y] : r(sk0, Y)) => r(sk0, sk1)),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) & q(sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0, sk1])],\
                                   [source, ax_outer, ax_inner])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_multi_parent_skolemization_with_omitted_axiom() {
    let problem = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y))).";
    let proof = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y)), file('problem.p', source)).\
                     fof(ax_outer, plain,\
                         ((? [X] : (p(X) & ? [Y] : r(X, Y)))\
                          => (p(sk0) & ? [Y] : r(sk0, Y))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) & r(sk0, sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0, sk1])],\
                                   [source, ax_outer])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_multi_parent_skolemization_with_wrong_declaration() {
    let problem = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y))).";
    let proof = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y)), file('problem.p', source)).\
                     fof(ax_outer, plain,\
                         ((? [X] : (p(X) & ? [Y] : r(X, Y)))\
                          => (p(sk0) & ? [Y] : r(sk0, Y))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(ax_inner, plain,\
                         ((? [Y] : r(sk0, Y)) => r(sk0, sk1)),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) & r(sk0, sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0])],\
                                   [source, ax_outer, ax_inner])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn multi_parent_skolemization_matching_limit_is_inconclusive() {
    let problem = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y))).\n\
                       fof(np, axiom, ![X] : ~p(X)).\n\
                       fof(nr, axiom, ![X,Y] : ~r(X, Y)).";
    let proof = "fof(source, axiom, ?[X] : (p(X) & ?[Y] : r(X, Y)), file('problem.p', source)).\
                     fof(ax_outer, plain,\
                         ((? [X] : (p(X) & ? [Y] : r(X, Y)))\
                          => (p(sk0) & ? [Y] : r(sk0, Y))),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(ax_inner, plain,\
                         ((? [Y] : r(sk0, Y)) => r(sk0, sk1)),\
                         introduced(definition, [], [skolem_symbol_introduction])).\
                     fof(step, plain, (p(sk0) & r(sk0, sk1)),\
                         inference(skolemisation,\
                                   [status(esa), new_symbols(skolem, [sk0, sk1])],\
                                   [source, ax_inner, ax_outer])).\
                     fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\
                     fof(nr, axiom, ![X,Y] : ~r(X, Y), file('problem.p', nr)).\
                     fof(mid, plain, r(sk0, sk1), inference(resolution, [status(thm)], [step, np])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid, nr])).";
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    let limits = VerificationLimits {
        max_skolem_steps: 1,
        ..VerificationLimits::default()
    };
    assert!(matches!(
        verify_strict(&problem, &proof, limits),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_leaf_source_path_mismatch() {
    let problem = "fof(a, axiom, p(a)).\nfof(b, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\n\
                     fof(b, axiom, ~p(a), file('problem.p', b)).\n\
                     fof(s, plain, $false, inference(resolution, [status(thm)], [a,b])).";
    let problem = parse_tptp(problem).expect("problem parses");
    let proof = parse_tptp(proof).expect("proof parses");
    assert!(matches!(
        verify_strict_with_source(
            &problem,
            &proof,
            Some("different.p"),
            VerificationLimits::default()
        ),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn ignores_axiom_leaves_outside_the_root_derivation() {
    // GEO127+1 shape: the exporter emits every input axiom as a leaf,
    // including ones the refutation never uses. Unreachable nodes
    // cannot affect validity, so the kernel verifies the reachable
    // subgraph instead of rejecting the proof.
    let problem = "fof(a, axiom, p(a)).\n\
                       fof(unused, axiom, q(b)).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, p(a), file('problem.p', a)).\n\
                     fof(unused, axiom, q(b), file('problem.p', unused)).\n\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [a,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn matches_leaf_against_duplicate_problem_names() {
    // LCL518+1 shape: two includes define `dup` differently. A leaf
    // is substantiated when ANY same-named problem formula matches.
    let problem = "fof(dup, axiom, p(a)).\n\
                       fof(dup, axiom, q(b)).\n\
                       fof(n, axiom, ~q(b)).";
    let proof = "fof(dup, axiom, q(b), file('problem.p', dup)).\n\
                     fof(n, axiom, ~q(b), file('problem.p', n)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [dup,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_factoring() {
    let problem = "fof(a, axiom, p(X) | p(a) | q(X)).\n\
                       fof(n1, axiom, ~p(a)).\n\
                       fof(n2, axiom, ~q(a)).";
    let proof = "fof(a, axiom, p(X) | p(a) | q(X), file('problem.p', a)).\n\
                     fof(n1, axiom, ~p(a), file('problem.p', n1)).\n\
                     fof(n2, axiom, ~q(a), file('problem.p', n2)).\n\
                     fof(s, plain, p(a) | q(a), inference(factoring, [status(thm)], [a])).\n\
                     fof(mid, plain, q(a), inference(resolution, [status(thm)], [s,n1])).\n\
                      fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,n2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_factoring_condensed_conclusion() {
    // MGT079+1 c257→c9135 shape: merge two negative `is_v` lits, which
    // leaves a duplicate the prover condenses before export.
    let problem = "fof(a, axiom, ~is_v(X) | ~is_v(Y) | ~is_v(X) | q(X)).\n\
                       fof(n1, axiom, is_v(a)).\n\
                       fof(n2, axiom, ~q(a)).";
    let proof = "fof(a, axiom, ~is_v(X) | ~is_v(Y) | ~is_v(X) | q(X), file('problem.p', a)).\n\
                     fof(n1, axiom, is_v(a), file('problem.p', n1)).\n\
                     fof(n2, axiom, ~q(a), file('problem.p', n2)).\n\
                     fof(s, plain, ~is_v(X) | q(X), inference(factoring, [status(thm)], [a])).\n\
                     fof(mid, plain, q(a), inference(resolution, [status(thm)], [s,n1])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,n2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_wide_clause_factoring_step() {
    // Synthetic wide-clause regression motivated by GEO340+1 c102813:
    // decoy q-factorings create more than 5,000 one-step candidates, but
    // only the p-p branch can reach the goal. A depth-first stack spends
    // its budget exploring those decoys first.
    let mut symbols = SymbolTable::new();
    let p = symbols.intern("p");
    let q = symbols.intern("q");
    let p_literal = |variable| Formula::atom(Atom::Pred(p, vec![Term::var(variable)]));
    let q_literal = |variable| Formula::atom(Atom::Pred(q, vec![Term::var(variable)]));

    let mut parent_literals = vec![p_literal(0), p_literal(1), p_literal(2)];
    let mut goal_literals = vec![p_literal(2)];
    for index in 0..103 {
        let literal = q_literal(3 + index);
        parent_literals.push(literal.clone());
        goal_literals.push(literal);
    }
    let parent = Formula::or(parent_literals);
    let goal = Formula::or(goal_literals);
    let parents = [parent.clone()];

    assert_eq!(
        verify_factoring(&parents, &goal, VerificationLimits::default()),
        KernelVerdict::Certified
    );

    for limits in [
        VerificationLimits {
            max_factoring_work: 0,
            ..VerificationLimits::default()
        },
        VerificationLimits {
            max_factoring_frontier_nodes: 0,
            ..VerificationLimits::default()
        },
    ] {
        assert!(matches!(
            verify_factoring(&parents, &goal, limits),
            KernelVerdict::Inconclusive(_)
        ));
    }
}

#[test]
fn certifies_multi_literal_factoring() {
    // SYN353+1 shape: three literals collapse at once via X1 = X2 = X3.
    let problem = "fof(a, axiom, ~p(X1,X2,X3) | ~p(X2,X3,X1) | ~p(X3,X1,X2) | ~q(X1,X2,X3)).\n\
                       fof(n1, axiom, p(a,a,a)).\n\
                       fof(n2, axiom, q(a,a,a)).";
    let proof = "fof(a, axiom, ~p(X1,X2,X3) | ~p(X2,X3,X1) | ~p(X3,X1,X2) | ~q(X1,X2,X3), file('problem.p', a)).\n\
                     fof(n1, axiom, p(a,a,a), file('problem.p', n1)).\n\
                     fof(n2, axiom, q(a,a,a), file('problem.p', n2)).\n\
                     fof(s, plain, ~p(X3,X3,X3) | ~q(X3,X3,X3), inference(factoring, [status(thm)], [a])).\n\
                     fof(mid, plain, ~q(a,a,a), inference(resolution, [status(thm)], [s,n1])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [mid,n2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_condensation() {
    let problem = "fof(a, axiom, p(X) | q(X) | p(Y)).\n\
                       fof(n, axiom, ~p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(a, axiom, p(X) | q(X) | p(Y), file('problem.p', a)).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     cnf(c, plain, p(X) | q(X), inference(condensation, [status(thm)], [a])).\
                     cnf(mid, plain, q(a), inference(resolution, [status(thm)], [c,n])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_condensation_equality_flipped_orientation() {
    // CSR015+1 c10797→c10798 shape: unify `push = X0` with `X0 = push`.
    // The direct unifier binds X0↦push and misses the goal; the flipped
    // unifier is the identity and yields exactly the exported clause.
    let problem = "fof(a, axiom, r(X) | push = X | pl = X | X = push).\n\
                       fof(n, axiom, ~r(push)).\n\
                       fof(nq, axiom, pl != push).\n\
                       fof(np, axiom, ~(push = push)).";
    let proof = "fof(a, axiom, r(X) | push = X | pl = X | X = push, file('problem.p', a)).\
                     fof(n, axiom, ~r(push), file('problem.p', n)).\
                     fof(nq, axiom, pl != push, file('problem.p', nq)).\
                     fof(np, axiom, ~(push = push), file('problem.p', np)).\
                     cnf(c, plain, r(X) | pl = X | X = push, inference(condensation, [status(thm)], [a])).\
                     cnf(m1, plain, pl = push | push = push, inference(resolution, [status(thm)], [c,n])).\
                     cnf(m2, plain, push = push, inference(resolution, [status(thm)], [m1,nq])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m2,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_condensation_retaining_duplicates() {
    // CSR115+6 c41390→c648782 shape: the factor substitutes one variable
    // into another, so the exported conclusion still holds two syntactic
    // copies of a literal the parent had only once under different vars.
    let problem = "fof(a, axiom, p(X) | p(Y) | p(X) | q(X)).\n\
                       fof(n, axiom, ~p(a)).\n\
                       fof(nq, axiom, ~q(a)).";
    let proof = "fof(a, axiom, p(X) | p(Y) | p(X) | q(X), file('problem.p', a)).\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\
                     fof(nq, axiom, ~q(a), file('problem.p', nq)).\
                     cnf(c, plain, p(Y) | p(Y) | q(Y), inference(condensation, [status(thm)], [a])).\
                     cnf(mid1, plain, p(a) | q(a), inference(resolution, [status(thm)], [c,n])).\
                     cnf(mid2, plain, q(a), inference(resolution, [status(thm)], [mid1,n])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid2,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_spass_rule_aliases() {
    let problem = "cnf(a, axiom, p(X) | p(a)).\n\
                       cnf(n, axiom, ~p(a)).";
    let proof = "cnf(a, axiom, p(X) | p(a), file('problem.p', a)).\
                     cnf(n, axiom, ~p(a), file('problem.p', n)).\
                     cnf(c, plain, p(a), inference(con, [status(thm)], [a])).\
                     cnf(bot, plain, $false, inference(mrr, [status(thm)], [n, c])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_spass_resolution_alias() {
    let problem = "cnf(a, axiom, p(X)).\n\
                       cnf(n, axiom, ~p(a)).";
    let proof = "cnf(a, axiom, p(X), file('problem.p', a)).\
                     cnf(n, axiom, ~p(a), file('problem.p', n)).\
                     cnf(bot, plain, $false, inference(res, [status(thm)], [a, n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_spass_aliases() {
    let problem = "cnf(a, axiom, p(X) | p(a)).\n\
                       cnf(n, axiom, ~p(a)).";
    let forged_con = "cnf(a, axiom, p(X) | p(a), file('problem.p', a)).\
                      cnf(n, axiom, ~p(a), file('problem.p', n)).\
                      cnf(c, plain, p(b), inference(con, [status(thm)], [a])).\
                      cnf(bot, plain, $false, inference(res, [status(thm)], [c, n])).";
    assert!(matches!(
        check(problem, forged_con),
        KernelVerdict::Rejected(_)
    ));

    let forged_mrr = "cnf(a, axiom, p(X) | q(X), file('problem.p', a)).\
                      cnf(n, axiom, ~p(a), file('problem.p', n)).\
                      cnf(c, plain, q(X), inference(mrr, [status(thm)], [a, n])).\
                      cnf(bot, plain, $false, inference(res, [status(thm)], [c, n])).";
    assert!(matches!(
        check(problem, forged_mrr),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn rejects_forged_condensation_conclusion() {
    let problem = "fof(a, axiom, p(X) | p(a) | q(X)).";
    let proof = "fof(a, axiom, p(X) | p(a) | q(X), file('problem.p', a)).\
                     cnf(c, plain, p(a) | r(a), inference(condensation, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [c])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_condensation_with_symmetric_equality_coincidence() {
    // SWB073+1 c1681→c254477 shape: unifying ~iext(X1, X2, X3) with
    // ~iext(X1, X2, X4) substitutes X3↦X4. In the remaining literals,
    // `X3 = X5` becomes `X4 = X5`, which coincides with `X5 = X4` up to
    // symmetry. Set subsumption verifies that the condensed clause subsumes
    // the parent clause without multiset target exhaustion.
    let problem = "fof(a, axiom, ~d(X1, X2) | ~i(X1, X2, X3) | ~i(X1, X2, X4) | ~i(X1, X2, X5) | X3 = X5 | X5 = X4).\n\
                       fof(nd, axiom, d(a, b)).\n\
                       fof(ni, axiom, i(a, b, c)).\n\
                       fof(ne, axiom, c != c).";
    let proof = "fof(a, axiom, ~d(X1, X2) | ~i(X1, X2, X3) | ~i(X1, X2, X4) | ~i(X1, X2, X5) | X3 = X5 | X5 = X4, file('problem.p', a)).\
                     fof(nd, axiom, d(a, b), file('problem.p', nd)).\
                     fof(ni, axiom, i(a, b, c), file('problem.p', ni)).\
                     fof(ne, axiom, c != c, file('problem.p', ne)).\
                     cnf(c, plain, ~d(X1, X2) | ~i(X1, X2, X4) | ~i(X1, X2, X5) | X4 = X5 | X5 = X4, inference(condensation, [status(thm)], [a])).\
                     cnf(c1, plain, ~i(a, b, X4) | ~i(a, b, X5) | X4 = X5 | X5 = X4, inference(resolution, [status(thm)], [c, nd])).\
                     cnf(c2, plain, ~i(a, b, X5) | c = X5 | X5 = c, inference(resolution, [status(thm)], [c1, ni])).\
                     cnf(c3, plain, c = c | c = c, inference(resolution, [status(thm)], [c2, ni])).\
                     cnf(c4, plain, c = c, inference(condensation, [status(thm)], [c3])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c4, ne])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_resolution() {
    let problem = "fof(a, axiom, ~(X = X) | p(a)).\nfof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, ~(X = X) | p(a), file('problem.p', a)).\n\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\n\
                     fof(s, plain, p(a), inference(equality_resolution, [status(thm)], [a])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_resolution_condensed_conclusion() {
    // CSR117+1 c15639 shape: resolving `~(X = Y)` instantiates the rest
    // into three copies of the same literal; the exported conclusion is
    // the condensed single copy.
    let problem = "fof(a, axiom, ~(X = Y) | p(X) | p(Y) | p(X)).\n\
                       fof(n, axiom, ~p(a)).";
    let proof = "fof(a, axiom, ~(X = Y) | p(X) | p(Y) | p(X), file('problem.p', a)).\n\
                     fof(n, axiom, ~p(a), file('problem.p', n)).\n\
                     fof(s, plain, p(X), inference(equality_resolution, [status(thm)], [a])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_equality_factoring() {
    let problem = "fof(a, axiom, f(X) = a | f(X) = a).\n\
                       fof(target, axiom, p(f(b))).\n\
                       fof(np, axiom, ~p(a)).";
    let proof = "fof(a, axiom, f(X) = a | f(X) = a, file('problem.p', a)).\
                     fof(target, axiom, p(f(b)), file('problem.p', target)).\
                     fof(np, axiom, ~p(a), file('problem.p', np)).\
                     fof(f, plain, f(X) = a | ~(a = a), inference(equality_factoring, [status(thm)], [a])).\
                     fof(mid, plain, ~(a = a) | p(a), inference(superposition, [status(thm)], [f,target])).\
                     fof(last, plain, p(a), inference(equality_resolution, [status(thm)], [mid])).\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [last,np])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_equality_factoring_conclusion() {
    let problem = "fof(a, axiom, f(X) = a | f(Y) = b | p(X, Y)).";
    let proof = "fof(a, axiom, f(X) = a | f(Y) = b | p(X, Y), file('problem.p', a)).\
                     fof(f, plain, f(a) = a | ~(a = c) | p(a, a), inference(equality_factoring, [status(thm)], [a])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [f])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_forged_factoring_conclusion() {
    let problem = "fof(a, axiom, p(X) | p(a) | q(X)).";
    let proof = "fof(a, axiom, p(X) | p(a) | q(X), file('problem.p', a)).\n\
                     fof(s, plain, r(a), inference(factoring, [status(thm)], [a])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,a])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_demodulation() {
    let problem = "fof(rule, axiom, f(a) = b).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(b)).";
    let proof = "fof(rule, axiom, f(a) = b, file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(b), inference(demodulation, [status(thm)], [target,rule])).\n\
                     fof(n, axiom, ~p(b), file('problem.p', neg)).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,n])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_avatar_conditional_demodulation() {
    let problem = "cnf(target, axiom, p(f(a)) | ~spl0_1).\n\
                       cnf(rule, axiom, f(a) = b | ~spl0_1).\n\
                       cnf(neg, axiom, ~p(b) | ~spl0_1).\n\
                       cnf(spl, axiom, spl0_1).";
    let proof = "cnf(target, axiom, p(f(a)) | ~spl0_1, file('problem.p', target)).\n\
                     cnf(rule, axiom, f(a) = b | ~spl0_1, file('problem.p', rule)).\
                     cnf(neg, axiom, ~p(b) | ~spl0_1, file('problem.p', neg)).\
                     cnf(spl, axiom, spl0_1, file('problem.p', spl)).\
                     cnf(s, plain, p(b) | ~spl0_1, inference(demodulation, [status(thm)], [target, rule])).\
                     cnf(c, plain, ~spl0_1, inference(resolution, [status(thm)], [s, neg])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c, spl])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_conditional_demodulation_with_unsatisfied_condition() {
    let problem = "cnf(target, axiom, p(f(a))).\n\
                       cnf(rule, axiom, f(a) = b | ~spl0_1).";
    let proof = "cnf(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     cnf(rule, axiom, f(a) = b | ~spl0_1, file('problem.p', rule)).\
                     cnf(s, plain, p(b), inference(demodulation, [status(thm)], [target, rule])).\
                     cnf(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_conditional_demodulation_propagating_ground_condition() {
    let problem = "cnf(target, axiom, p(f(a))).\n\
                       cnf(rule, axiom, f(a) = b | ~spl0_1).\n\
                       cnf(neg, axiom, ~p(b) | ~spl0_1).\n\
                       cnf(spl, axiom, spl0_1).";
    let proof = "cnf(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     cnf(rule, axiom, f(a) = b | ~spl0_1, file('problem.p', rule)).\
                     cnf(neg, axiom, ~p(b) | ~spl0_1, file('problem.p', neg)).\
                     cnf(spl, axiom, spl0_1, file('problem.p', spl)).\
                     cnf(s, plain, p(b) | ~spl0_1, inference(demodulation, [status(thm)], [target, rule])).\
                     cnf(c, plain, ~spl0_1, inference(resolution, [status(thm)], [s, neg])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [c, spl])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn demodulation_replay_failure_is_inconclusive() {
    let problem = "fof(rule, axiom, f(a) = b).\n\
                       fof(target, axiom, p(f(a))).";
    let proof = "fof(rule, axiom, f(a) = b, file('problem.p', rule)).\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\
                     fof(s, plain, q(a), inference(demodulation, [status(thm)], [target,rule])).\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn rejects_demodulation_without_unit_equality_parent() {
    let problem = "fof(rule, axiom, f(a) = b).\nfof(target, axiom, p(f(a))).";
    let proof = "fof(rule, axiom, f(a) = b, file('problem.p', rule)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, p(b), inference(demodulation, [status(thm)], [target])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn introduced_definition_symbol_is_reserved_for_later_skolemization() {
    let problem = "fof(source, axiom, ?[X] : p(X)).\n\
                       fof(neg, axiom, ![X] : ~p(X)).";
    let proof = "fof(source, axiom, ?[X] : p(X), file('problem.p', source)).\
                     fof(neg, axiom, ![X] : ~p(X), file('problem.p', neg)).\
                     cnf(def, definition, d0 = a, introduced(definition, [new_symbols(definition, [d0])])).\
                     fof(sk, plain, p(d0), inference(skolemisation, [status(esa)], [source])).\
                     cnf(p_a, plain, p(a), inference(superposition, [status(thm)], [def, sk])).\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [p_a, neg])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_superposition_into_predicate() {
    let problem = "fof(eq, axiom, f(a) = b).\n\
                       fof(target, axiom, p(f(a))).\n\
                       fof(neg, axiom, ~p(b)).";
    let proof = "fof(eq, axiom, f(a) = b, file('problem.p', eq)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(neg, axiom, ~p(b), file('problem.p', neg)).\n\
                     fof(s, plain, p(b), inference(superposition, [status(thm)], [eq,target])).\n\
                     fof(bot, plain, $false, inference(resolution, [status(thm)], [s,neg])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn superposition_instantiates_every_target_literal() {
    let problem = "cnf(eq, axiom, f(a) = b).\n\
                       cnf(target, axiom, q(X) | p(f(X))).\n\
                       cnf(np, axiom, ~p(b)).\n\
                       cnf(nq, axiom, ~q(a)).";
    let proof = "cnf(eq, axiom, f(a) = b, file('problem.p', eq)).\n\
                     cnf(target, axiom, q(X) | p(f(X)), file('problem.p', target)).\n\
                     cnf(np, axiom, ~p(b), file('problem.p', np)).\n\
                     cnf(nq, axiom, ~q(a), file('problem.p', nq)).\n\
                     cnf(s, plain, q(a) | p(b), inference(superposition, [status(thm)], [eq,target])).\n\
                     cnf(m, plain, q(a), inference(resolution, [status(thm)], [s,np])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m,nq])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
    // Instantiating only the rewritten literal would assert q(X)|p(b),
    // which is stronger and is not the resolvent of the cited parents.
    let forged = proof.replace("q(a) | p(b)", "q(X) | p(b)");
    assert!(matches!(
        check(problem, &forged),
        KernelVerdict::Rejected(_)
    ));
}

#[test]
fn certifies_superposition_with_condensed_conclusion() {
    // GEO127+1 c11104 shape: both parents share an AVATAR assumption,
    // so the raw rewrite has a duplicate literal the prover condenses.
    let problem = "cnf(eq, axiom, f(a) = b | ~s1 | ~s2).\n\
                       cnf(target, axiom, p(f(a)) | ~s1).\n\
                       cnf(neg, axiom, ~p(b)).\n\
                       cnf(a1, axiom, s1).\n\
                       cnf(a2, axiom, s2).";
    let proof = "cnf(eq, axiom, f(a) = b | ~s1 | ~s2, file('problem.p', eq)).\n\
                     cnf(target, axiom, p(f(a)) | ~s1, file('problem.p', target)).\n\
                     cnf(neg, axiom, ~p(b), file('problem.p', neg)).\n\
                     cnf(a1, axiom, s1, file('problem.p', a1)).\n\
                     cnf(a2, axiom, s2, file('problem.p', a2)).\n\
                     cnf(s, plain, p(b) | ~s1 | ~s2, inference(superposition, [status(thm)], [eq,target])).\n\
                     cnf(mid, plain, ~s1 | ~s2, inference(resolution, [status(thm)], [s,neg])).\n\
                     cnf(mid2, plain, ~s2, inference(resolution, [status(thm)], [mid,a1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid2,a2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_forged_superposition_conclusion() {
    let problem = "fof(eq, axiom, f(a) = b).\n\
                       fof(target, axiom, p(f(a))).";
    let proof = "fof(eq, axiom, f(a) = b, file('problem.p', eq)).\n\
                     fof(target, axiom, p(f(a)), file('problem.p', target)).\n\
                     fof(s, plain, q(b), inference(superposition, [status(thm)], [eq,target])).\n\
                     fof(bot, plain, $false, inference(consequence, [status(thm)], [s])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn refuses_background_commutativity_that_specializes_target() {
    // The required commutative pairing binds target variable Y to `one`.
    let problem = "fof(comm, axiom, ![X,Y] : (plus(X,Y) = plus(Y,X))).\n\
                       fof(eq, axiom, plus(X1,one) = plus(X1,sk(X1))).\n\
                       fof(target, axiom, p(plus(Y,sk0)) | q(Y)).\n\
                       fof(n1, axiom, ~p(plus(sk0,sk(sk0)))).\n\
                       fof(n2, axiom, ~q(one)).";
    let proof = "fof(comm, axiom, ![X,Y] : (plus(X,Y) = plus(Y,X)), file('problem.p', comm)).\n\
                     fof(eq, axiom, plus(X1,one) = plus(X1,sk(X1)), file('problem.p', eq)).\n\
                     fof(target, axiom, p(plus(Y,sk0)) | q(Y), file('problem.p', target)).\n\
                     fof(n1, axiom, ~p(plus(sk0,sk(sk0))), file('problem.p', n1)).\n\
                     fof(n2, axiom, ~q(one), file('problem.p', n2)).\n\
                     cnf(s, plain, p(plus(sk0,sk(sk0))) | q(one), inference(superposition, [status(thm)], [eq,target])).\n\
                     cnf(m1, plain, q(one), inference(resolution, [status(thm)], [s,n1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,n2])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_superposition_with_negated_conjecture_commutativity() {
    // SWX217+1 shape: commutativity of `x` is the *negated conjecture*
    // itself (`? [X,Y] : x(X,Y) != x(Y,X)`), not a cited axiom. Negating
    // a conjecture is a premise of every refutation of it, so the kernel
    // loads the flipped equality as background AC and replays the plain
    // superposition that used `unify_comm`.
    let problem = "fof(goal, conjecture, ? [X,Y] : x(X,Y) != x(Y,X)).\n\
                       fof(eq, axiom, x(suc(zero), a) = b).\n\
                       fof(target, axiom, p(x(a, suc(zero))) | q(a)).\n\
                       fof(n1, axiom, ~p(b)).\n\
                       fof(n2, axiom, ~q(a)).";
    let proof = "fof(goal, conjecture, ? [X,Y] : x(X,Y) != x(Y,X), file('problem.p', goal)).\n\
                     fof(eq, axiom, x(suc(zero), a) = b, file('problem.p', eq)).\n\
                     fof(target, axiom, p(x(a, suc(zero))) | q(a), file('problem.p', target)).\n\
                     fof(n1, axiom, ~p(b), file('problem.p', n1)).\n\
                     fof(n2, axiom, ~q(a), file('problem.p', n2)).\n\
                     cnf(s, plain, p(b) | q(a), inference(superposition, [status(thm)], [eq,target])).\n\
                     cnf(m1, plain, q(a), inference(resolution, [status(thm)], [s,n1])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,n2])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn certifies_folded_superposition_of_whole_target_instance() {
    // SET637+1 c21169 shape: the single rewrite leaves a redex
    // (`inter(es,es)`) that the prover demodulates with the cited
    // equation itself before emitting the conclusion. X8=es is applied
    // to the complete target, including d(X8) and sk(X8).
    let problem = "fof(eq, axiom, inter(X,es) = es).\n\
                       fof(target, axiom, d(X8) | m(sk(X8), inter(X8,inter(X8,X8)))).\n\
                       fof(nd, axiom, ~d(es)).\n\
                       fof(nm, axiom, ~m(sk(es),es)).";
    let proof = "fof(eq, axiom, inter(X,es) = es, file('problem.p', eq)).\n\
                     fof(target, axiom, d(X8) | m(sk(X8), inter(X8,inter(X8,X8))), file('problem.p', target)).\n\
                     fof(nd, axiom, ~d(es), file('problem.p', nd)).\n\
                     fof(nm, axiom, ~m(sk(es),es), file('problem.p', nm)).\n\
                     cnf(s, plain, d(es) | m(sk(es),es), inference(superposition, [status(thm)], [eq,target])).\n\
                     cnf(m1, plain, m(sk(es),es), inference(resolution, [status(thm)], [s,nd])).\n\
                     cnf(bot, plain, $false, inference(resolution, [status(thm)], [m1,nm])).";
    // Instantiate X8=es everywhere, then rewrite inter(es,es) twice.
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn ac_superposition_preserves_plain_certification_when_ac_budget_is_zero() {
    let mut symbols = SymbolTable::new();
    let f = symbols.intern("f");
    let g = symbols.intern("g");
    let p = symbols.intern("p");
    let a = Term::constant(symbols.intern("a"));
    let x = Term::var(0);
    let source = Formula::atom(Atom::eq(Term::app(f, vec![x.clone()]), x.clone()));
    let target = Formula::atom(Atom::Pred(p, vec![Term::app(f, vec![a.clone()])]));
    let conclusion = Formula::atom(Atom::Pred(p, vec![a]));
    let commutativity = Formula::atom(Atom::eq(
        Term::app(g, vec![Term::var(1), Term::var(2)]),
        Term::app(g, vec![Term::var(2), Term::var(1)]),
    ));
    let limits = VerificationLimits {
        max_equivalence_steps: 0,
        ..VerificationLimits::default()
    };

    assert_eq!(
        verify_ac_superposition(
            &[source, target, commutativity],
            &conclusion,
            limits,
            &HashSet::new(),
            &HashSet::new(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn refuses_kle145_ac_superposition_target_specialization() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let c40326 = lower(
        "cnf(c40326, plain, true = leq(X8, addition(X7, X8))).",
        &mut symbols,
    );
    let c345 = lower(
        "cnf(c345, plain, true = ifeq(leq(addition(one, X3), addition(X5, addition(X6, multiplication(X5, X3)))), true, leq(addition(one, X3), multiplication(strong_iteration(X5), X6)), true)).",
        &mut symbols,
    );
    let c3 = lower(
        "cnf(c3, axiom, addition(addition(X0, X1), X2) = addition(X0, addition(X1, X2))).",
        &mut symbols,
    );
    let c21 = lower(
        "cnf(c21, axiom, addition(X0, X1) = addition(X1, X0)).",
        &mut symbols,
    );
    let c40513 = lower(
        "cnf(c40513, plain, true = ifeq(true, true, leq(addition(one, X14), multiplication(strong_iteration(X14), one)), true)).",
        &mut symbols,
    );

    let verdict = verify_ac_superposition(
        &[c40326, c345, c3, c21],
        &c40513,
        VerificationLimits::default(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    assert!(matches!(
        verdict,
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn test_lat142_node_c26184() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let c72 = lower(
        "cnf(c72, plain, X0 = meet(X0, join(X0, X1))).",
        &mut symbols,
    );
    let c26102 = lower(
        "cnf(c26102, plain, goal_d0 = meet(goal_d0, meet(join(goal_d1, X1), join(goal_d0, join(meet(goal_d1, X1), meet(X1, meet(join(goal_d0, meet(goal_d1, X1)), join(goal_d1, meet(goal_d0, meet(X1, meet(join(goal_d1, X1), join(goal_d0, meet(goal_d1, X1))))))))))))).",
        &mut symbols,
    );
    let c3 = lower("cnf(c3, axiom, meet(X0, X1) = meet(X1, X0)).", &mut symbols);
    let c4 = lower("cnf(c4, axiom, join(X0, X1) = join(X1, X0)).", &mut symbols);
    let c6 = lower(
        "cnf(c6, axiom, meet(meet(X0, X1), X2) = meet(X0, meet(X1, X2))).",
        &mut symbols,
    );
    let c9 = lower(
        "cnf(c9, axiom, join(X0, join(X1, X2)) = join(join(X0, X1), X2)).",
        &mut symbols,
    );
    let c26184 = lower(
        "cnf(c26184, plain, goal_d0 = meet(join(goal_d1, X3), goal_d0)).",
        &mut symbols,
    );

    let verdict = verify_ac_superposition(
        &[c72, c26102, c3, c4, c6, c9],
        &c26184,
        VerificationLimits::default(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn test_kle071_node_c11506() {
    fn lower(input: &str, symbols: &mut SymbolTable) -> Formula {
        let problem = parse_tptp(input).expect("formula parses");
        lower_annotated(symbols, &problem.formulas[0], VerificationLimits::default())
            .expect("formula lowers")
    }

    let mut symbols = SymbolTable::new();
    let c23 = lower(
        "cnf(c23, plain, addition(X1, X0) = addition(X0, X1)).",
        &mut symbols,
    );
    let c44 = lower(
        "cnf(c44, plain, addition(addition(X2, X1), X0) = addition(X2, addition(X1, X0))).",
        &mut symbols,
    );
    let c231 = lower(
        "cnf(c231, plain, X5 = addition(X5, addition(multiplication(domain(X0), X5), multiplication(domain(X1), X5)))).",
        &mut symbols,
    );
    let c11439 = lower(
        "cnf(c11439, plain, ~leq(X10, domain(X10)) | X11 = addition(X11, multiplication(X10, X11))).",
        &mut symbols,
    );
    let c11506 = lower(
        "cnf(c11506, plain, ~leq(domain(X12), domain(domain(X12))) | X17 = addition(multiplication(domain(X13), X17), X17)).",
        &mut symbols,
    );

    let verdict = verify_ac_superposition(
        &[c11439, c231, c23, c44],
        &c11506,
        VerificationLimits::default(),
        &std::collections::HashSet::new(),
        &std::collections::HashSet::new(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn certifies_complete_case_split() {
    let problem = "fof(top, axiom, p | q).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let proof = "fof(top, axiom, p | q, file('problem.p', top)).\n\
                     fof(np, axiom, ~p, file('problem.p', np)).\n\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\n\
                     fof(b0, plain, p, inference(split_component, [status(esa)], [top])).\n\
                     fof(b1, plain, q, inference(split_component, [status(esa)], [top])).\n\
                     fof(f0, plain, $false, inference(resolution, [status(thm)], [b0,np])).\n\
                     fof(f1, plain, $false, inference(resolution, [status(thm)], [b1,nq])).\n\
                     fof(bot, plain, $false, inference(avatar_sat_refutation, [status(thm)], [top,f0,f1])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_case_split_with_missing_branch() {
    let problem = "fof(top, axiom, p | q).\nfof(np, axiom, ~p).";
    let proof = "fof(top, axiom, p | q, file('problem.p', top)).\n\
                     fof(np, axiom, ~p, file('problem.p', np)).\n\
                     fof(b0, plain, p, inference(split_component, [status(esa)], [top])).\n\
                     fof(f0, plain, $false, inference(resolution, [status(thm)], [b0,np])).\n\
                     fof(bot, plain, $false, inference(avatar_sat_refutation, [status(thm)], [top,f0])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn rejects_avatar_variable_that_overflows_cadical_literal() {
    let problem = "fof(top, axiom, p | q).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let proof = "fof(top, axiom, p | q, file('problem.p', top)).\n\
                     fof(np, axiom, ~p, file('problem.p', np)).\n\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\n\
                     fof(split, plain, spl0_2147483648 | spl0_2,\
                         inference(avatar_split_clause,\
                           [status(esa),\
                            avatar_split([branch(0, spl0_2147483648, [0]),\
                                         branch(1, spl0_2, [1])], [])],\
                           [top])).\n\
                     fof(comp_p, plain, p | ~spl0_2147483648,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 0, spl0_2147483648)],\
                           [split])).\n\
                     fof(comp_q, plain, q | ~spl0_2,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 1, spl0_2)],\
                           [split])).\n\
                     fof(empty_p, plain, ~spl0_2147483648,\
                         inference(resolution, [status(thm)], [comp_p, np])).\n\
                     fof(empty_q, plain, ~spl0_2,\
                         inference(resolution, [status(thm)], [comp_q, nq])).\n\
                     fof(branch_p, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_2147483648])], [empty_p])).\n\
                     fof(branch_q, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_2])], [empty_q])).\n\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation, [status(thm)],\
                           [split, branch_p, branch_q])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_explicit_avatar_certificate() {
    let problem = "fof(top, axiom, p | q).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let (sat_trace, _) = explicit_avatar_sat_trace();
    let proof = format!(
        "fof(top, axiom, p | q, file('problem.p', top)).\
                     fof(np, axiom, ~p, file('problem.p', np)).\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\
                     fof(split, plain, spl0_1 | spl0_2,\
                         inference(avatar_split_clause,\
                           [status(esa),\
                            avatar_split([branch(0, spl0_1, [0]),\
                                         branch(1, spl0_2, [1])], [])],\
                           [top])).\
                     fof(comp_p, plain, p | ~spl0_1,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 0, spl0_1)],\
                           [split])).\
                     fof(comp_q, plain, q | ~spl0_2,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 1, spl0_2)],\
                           [split])).\
                     fof(empty_p, plain, ~spl0_1,\
                         inference(resolution, [status(thm)], [comp_p, np])).\
                     fof(empty_q, plain, ~spl0_2,\
                         inference(resolution, [status(thm)], [comp_q, nq])).\
                     fof(branch_p, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_1])], [empty_p])).\
                     fof(branch_q, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_2])], [empty_q])).\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation,\
                            [status(thm),\
                             {sat_trace}],\
                            [split, branch_p, branch_q])).",
    );
    assert_eq!(check(problem, &proof), KernelVerdict::Certified);

    let (sat_trace, digest) = explicit_avatar_sat_trace();
    let corrupted = proof.replace(&digest, &"0".repeat(digest.len()));
    assert!(matches!(
        check(problem, &corrupted),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
    assert!(sat_trace.contains("sat_trace"));
}

#[test]
fn certifies_avatar_component_with_condensed_duplicates() {
    // COM133+1 shape: the split parent carries a duplicated literal,
    // so branch 0 covers two identical indices while the derived
    // component clause is condensed to one.
    let problem = "fof(top, axiom, p | p | q).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let (sat_trace, _) = explicit_avatar_sat_trace();
    let proof = format!(
        "fof(top, axiom, p | p | q, file('problem.p', top)).\
                     fof(np, axiom, ~p, file('problem.p', np)).\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\
                     fof(split, plain, spl0_1 | spl0_2,\
                         inference(avatar_split_clause,\
                           [status(esa),\
                            avatar_split([branch(0, spl0_1, [0, 1]),\
                                         branch(1, spl0_2, [2])], [])],\
                           [top])).\
                     fof(comp_p, plain, p | ~spl0_1,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 0, spl0_1)],\
                           [split])).\
                     fof(comp_q, plain, q | ~spl0_2,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 1, spl0_2)],\
                           [split])).\
                     fof(empty_p, plain, ~spl0_1,\
                         inference(resolution, [status(thm)], [comp_p, np])).\
                     fof(empty_q, plain, ~spl0_2,\
                         inference(resolution, [status(thm)], [comp_q, nq])).\
                     fof(branch_p, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_1])], [empty_p])).\
                     fof(branch_q, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_2])], [empty_q])).\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation,\
                            [status(thm),\
                             {sat_trace}],\
                            [split, branch_p, branch_q])).",
    );
    assert_eq!(check(problem, &proof), KernelVerdict::Certified);
}

fn sat_backed_annotation(
    manifest: &[Vec<i32>],
    original_ids: &[i64],
    trace: &[u8],
) -> (String, String) {
    let digest = mrs_core::clause::avatar_sat_trace_digest(
        "frat-lrat",
        1,
        original_ids,
        &[0, 1],
        manifest,
        trace,
    );
    let hex = |bytes: &[u8]| {
        bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let manifest_text = manifest
        .iter()
        .map(|clause| {
            format!(
                "[{}]",
                clause
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let annotation = format!(
        "sat_backed_refutation([ax1, ax2], sat_trace('frat-lrat', 1, '{}', [1, 2], [0, 1], [{manifest_text}], '{}'))",
        hex(&digest),
        hex(trace),
    );
    (annotation, hex(&digest))
}

fn sat_backed_proof(annotation: &str) -> (String, String) {
    let problem = "cnf(ax1, axiom, p(a)).\ncnf(ax2, axiom, ~p(a)).";
    let proof = format!(
        "cnf(ax1, axiom, p(a), file('problem.p', ax1)).\
             cnf(ax2, axiom, ~p(a), file('problem.p', ax2)).\
             cnf(bot, plain, $false, inference(sat_backed_refutation, [status(thm), {annotation}], [ax1, ax2])).",
    );
    (problem.to_string(), proof)
}

#[test]
fn certifies_sat_backed_refutation() {
    // Real (if tiny) FRAT proof of [1],[-1]: two originals, one empty
    // RUP addition, finalization.
    let trace = b"o 1 1 0\no 2 -1 0\na 3 0 l 1 2 0\nf 3 0\n";
    let manifest = vec![vec![1], vec![-1]];
    let (annotation, _) = sat_backed_annotation(&manifest, &[1, 2], trace);
    let (problem, proof) = sat_backed_proof(&annotation);
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
}

#[test]
fn rejects_sat_backed_refutation_mutations() {
    let trace = b"o 1 1 0\no 2 -1 0\na 3 0 l 1 2 0\nf 3 0\n";
    let manifest = vec![vec![1], vec![-1]];
    let (annotation, digest) = sat_backed_annotation(&manifest, &[1, 2], trace);
    let (problem, proof) = sat_backed_proof(&annotation);
    assert_eq!(check(&problem, &proof), KernelVerdict::Certified);

    // Corrupted digest.
    let corrupted = proof.replace(&digest, &"0".repeat(digest.len()));
    assert!(matches!(
        check(&problem, &corrupted),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
    // Dropped parent (ax2 gone from parents and inputs alike): the
    // manifest no longer matches the cited set.
    let dropped = proof.replace(", ax2]", "]").replace("[ax1, ax2]", "[ax1]");
    assert!(matches!(
        check(&problem, &dropped),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
    // Flipped trace literal breaks the manifest binding (the digest
    // is recomputed over the flipped bytes, so only the replay
    // content check can catch it).
    let flipped_trace = b"o 1 1 0\no 2 1 0\na 3 0 l 1 2 0\nf 3 0\n";
    let (bad_annotation, _) = sat_backed_annotation(&manifest, &[1, 2], flipped_trace);
    let (_, bad_proof) = sat_backed_proof(&bad_annotation);
    assert!(matches!(
        check(&problem, &bad_proof),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
    // Missing trace payload is inconclusive, never certified.
    let bare = "cnf(ax1, axiom, p(a), file('problem.p', ax1)).\
                    cnf(ax2, axiom, ~p(a), file('problem.p', ax2)).\
                    cnf(bot, plain, $false, inference(sat_backed_refutation, [status(thm)], [ax1, ax2])).";
    assert!(matches!(
        check(&problem, bare),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn certifies_explicit_avatar_certificate_lrat() {
    let problem = "fof(top, axiom, p | q).\n\
                       fof(np, axiom, ~p).\n\
                       fof(nq, axiom, ~q).";
    let (sat_trace, _) = explicit_avatar_sat_trace_lrat();
    let proof = format!(
        "fof(top, axiom, p | q, file('problem.p', top)).\
                     fof(np, axiom, ~p, file('problem.p', np)).\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\
                     fof(split, plain, spl0_1 | spl0_2,\
                         inference(avatar_split_clause,\
                           [status(esa),\
                            avatar_split([branch(0, spl0_1, [0]),\
                                         branch(1, spl0_2, [1])], [])],\
                           [top])).\
                     fof(comp_p, plain, p | ~spl0_1,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 0, spl0_1)],\
                           [split])).\
                     fof(comp_q, plain, q | ~spl0_2,\
                         inference(avatar_component_clause,\
                           [status(esa), avatar_component(split, 1, spl0_2)],\
                           [split])).\
                     fof(empty_p, plain, ~spl0_1,\
                         inference(resolution, [status(thm)], [comp_p, np])).\
                     fof(empty_q, plain, ~spl0_2,\
                         inference(resolution, [status(thm)], [comp_q, nq])).\
                     fof(branch_p, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_1])], [empty_p])).\
                     fof(branch_q, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_2])], [empty_q])).\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation,\
                            [status(thm),\
                             {sat_trace}],\
                            [split, branch_p, branch_q])).",
    );
    assert_eq!(check(problem, &proof), KernelVerdict::Certified);

    let (sat_trace, digest) = explicit_avatar_sat_trace_lrat();
    let corrupted = proof.replace(&digest, &"0".repeat(digest.len()));
    assert!(matches!(
        check(problem, &corrupted),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
    assert!(sat_trace.contains("sat_trace"));
}

#[test]
fn rejects_avatar_trace_manifest_binding_mutation() {
    let problem = "fof(top, axiom, p | q).\nfof(np, axiom, ~p).\nfof(nq, axiom, ~q).";
    let (sat_trace, _) = explicit_avatar_sat_trace();
    let proof = format!(
        "fof(top, axiom, p | q, file('problem.p', top)).\
             fof(np, axiom, ~p, file('problem.p', np)).\
             fof(nq, axiom, ~q, file('problem.p', nq)).\
             fof(split, plain, spl0_1 | spl0_2, inference(avatar_split_clause, [status(esa), avatar_split([branch(0, spl0_1, [0]), branch(1, spl0_2, [1])], [])], [top])).\
             fof(comp_p, plain, p | ~spl0_1, inference(avatar_component_clause, [status(esa), avatar_component(split, 0, spl0_1)], [split])).\
             fof(comp_q, plain, q | ~spl0_2, inference(avatar_component_clause, [status(esa), avatar_component(split, 1, spl0_2)], [split])).\
             fof(empty_p, plain, ~spl0_1, inference(resolution, [status(thm)], [comp_p, np])).\
             fof(empty_q, plain, ~spl0_2, inference(resolution, [status(thm)], [comp_q, nq])).\
             fof(branch_p, plain, $false, inference(avatar_branch_refutation, [status(esa), avatar_context([spl0_1])], [empty_p])).\
             fof(branch_q, plain, $false, inference(avatar_branch_refutation, [status(esa), avatar_context([spl0_2])], [empty_q])).\
             fof(bot, plain, $false, inference(avatar_sat_refutation, [status(thm), {sat_trace}], [split, branch_p, branch_q]))."
    );
    let mutated = proof.replace("[0, 1, 2]", "[0, 0, 2]");
    assert!(matches!(
        check(problem, &mutated),
        KernelVerdict::Rejected(_) | KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn explicit_avatar_certificate_requires_metadata() {
    let problem = "fof(top, axiom, p | q).\nfof(np, axiom, ~p).\nfof(nq, axiom, ~q).";
    let proof = "fof(top, axiom, p | q, file('problem.p', top)).\
                     fof(np, axiom, ~p, file('problem.p', np)).\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\
                     fof(split, plain, spl0_1 | spl0_2,\
                         inference(avatar_split_clause, [status(esa)], [top])).\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation,\
                           [status(thm)], [split])).";
    assert!(matches!(
        check(problem, proof),
        KernelVerdict::Inconclusive(_) | KernelVerdict::Rejected(_)
    ));
}

#[test]
fn rejects_explicit_avatar_certificate_with_duplicate_branch_context() {
    let problem = "fof(top, axiom, p | q).\nfof(np, axiom, ~p).\nfof(nq, axiom, ~q).";
    let proof = "fof(top, axiom, p | q, file('problem.p', top)).\
                     fof(np, axiom, ~p, file('problem.p', np)).\
                     fof(nq, axiom, ~q, file('problem.p', nq)).\
                     fof(split, plain, spl0_1 | spl0_2,\
                         inference(avatar_split_clause,\
                           [status(esa),\
                            avatar_split([branch(0, spl0_1, [0]),\
                                         branch(1, spl0_2, [1])], [])],\
                           [top])).\
                     fof(empty_p, plain, ~spl0_1,\
                         inference(resolution, [status(thm)], [split,np])).\
                     fof(branch_p, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_1])], [empty_p])).\
                     fof(branch_p2, plain, $false,\
                         inference(avatar_branch_refutation,\
                           [status(esa), avatar_context([spl0_1])], [empty_p])).\
                     fof(bot, plain, $false,\
                         inference(avatar_sat_refutation,\
                           [status(thm)], [split, branch_p, branch_p2])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_bare_single_parent_source_as_copy() {
    let problem = "cnf(a, axiom, p).\ncnf(b, axiom, ~p).";
    let proof = "cnf(a, axiom, p, file('problem.p', a)).\n\
                 cnf(b, axiom, ~p, file('problem.p', b)).\n\
                 cnf(a_copy, plain, p, a).\n\
                 cnf(bot, plain, $false, inference(resolution, [status(thm)], [a_copy, b])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn rejects_mutated_bare_single_parent_source() {
    let problem = "cnf(a, axiom, p).\ncnf(b, axiom, ~p).";
    let proof = "cnf(a, axiom, p, file('problem.p', a)).\n\
                 cnf(b, axiom, ~p, file('problem.p', b)).\n\
                 cnf(a_copy, plain, q, a).\n\
                 cnf(bot, plain, $false, inference(resolution, [status(thm)], [a_copy, b])).";
    assert!(matches!(check(problem, proof), KernelVerdict::Rejected(_)));
}

#[test]
fn certifies_ac_resolution_with_commutativity_axiom() {
    let problem = "cnf(c1, axiom, p(f(a, b))).\n\
                       cnf(c2, axiom, ~p(f(b, a))).\n\
                       cnf(c_comm, axiom, f(X, Y) = f(Y, X)).";
    let proof = "cnf(c1, axiom, p(f(a, b)), file('problem.p', c1)).\n\
                     cnf(c2, axiom, ~p(f(b, a)), file('problem.p', c2)).\n\
                     cnf(c_comm, axiom, f(X, Y) = f(Y, X), file('problem.p', c_comm)).\n\
                     cnf(c_bot, plain, $false, inference(ac_resolution, [status(thm)], [c1, c2, c_comm])).";
    assert_eq!(check(problem, proof), KernelVerdict::Certified);
}

#[test]
fn proof_node_ceiling_is_separate_from_per_step_expansion_ceiling() {
    // The two guard different costs. `max_proof_nodes` bounds the input
    // DAG and must admit a long proof; `max_nodes` bounds per-step CNF
    // expansion and must stay where it was, or a single bloomed step
    // silently gets an order of magnitude more headroom.
    let limits = VerificationLimits::default();
    assert_eq!(limits.max_nodes, 100_000);
    assert!(limits.max_proof_nodes > 100_000);
}

#[test]
fn admits_a_proof_longer_than_the_old_shared_node_ceiling() {
    // `SET017+1`'s refutation is 119_335 formulas. Under the old single
    // 100_000 ceiling `build_dag` refused it before checking anything and
    // the audit recorded an `Unknown` indistinguishable from the checker
    // giving up. Build a proof just over that old ceiling and assert the
    // refusal is gone: the chain must be decided, not declined.
    let steps = 100_050usize;
    let mut proof = String::with_capacity(steps * 24);
    proof.push_str("fof(src, axiom, ![X] : p(X), file('problem.p', src)).\n");
    proof.push_str("fof(np, axiom, ![X] : ~p(X), file('problem.p', np)).\n");
    for index in 0..steps {
        proof.push_str(&format!(
            "cnf(s{index}, plain, q({index}), inference(supposition, [status(thm)], [src])).\n"
        ));
    }
    proof.push_str(
        "cnf(mid, plain, p(X), inference(resolution, [status(thm)], [src, np])).\n\
             cnf(bot, plain, $false, inference(resolution, [status(thm)], [mid, src])).\n",
    );

    let parsed = parse_tptp(&proof).expect("proof parses");
    assert!(
        parsed.formulas.len() > 100_000,
        "test proof must exceed the old ceiling, got {}",
        parsed.formulas.len()
    );
    let verdict = verify_strict(
        &parse_tptp("fof(src, axiom, ![X] : p(X)).").expect("problem parses"),
        &parsed,
        VerificationLimits::default(),
    );
    assert!(
        !matches!(&verdict, KernelVerdict::Inconclusive(reason) if reason.contains("exceeding limit")),
        "long proof was declined on the node ceiling: {verdict:?}"
    );
}

#[test]
fn certifies_nested_equality_congruence_and_rejects_mutations() {
    for (parent, left, right) in [
        ("a=b", "f(a)", "f(b)"),
        ("a=b", "f(f(f(a)))", "f(f(f(b)))"),
        ("a=b", "f(f(f(b)))", "f(f(f(a)))"),
        ("b=a", "f(f(f(a)))", "f(f(f(b)))"),
        ("a=b", "h(g(c,f(a)),d)", "h(g(c,f(b)),d)"),
        ("b=a", "h(g(c,f(a)),d)", "h(g(c,f(b)),d)"),
        ("a=b", "h(g(c,f(b)),d)", "h(g(c,f(a)),d)"),
        ("f(X)=g(X)", "h(k(f(X),c))", "h(k(g(X),c))"),
    ] {
        let problem = format!("cnf(a,axiom,{parent}). cnf(b,axiom,{left}!={right}).");
        for rule in ["congruence", "equality_congruence"] {
            let proof = format!(
                "cnf(a,axiom,{parent},file('input',a)).\n\
                     cnf(b,axiom,{left}!={right},file('input',b)).\n\
                     cnf(c,plain,{left}={right},inference({rule},[status(thm)],[a])).\n\
                     cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b]))."
            );
            assert_eq!(check(&problem, &proof), KernelVerdict::Certified);
        }
    }

    for right in [
        "h(g(c,f(e)),d)", // Deep replacement not justified by a=b.
        "h(g(c,k(b)),d)", // Deep function symbol mismatch.
        "h(g(e,f(b)),d)", // Inner sibling changed.
        "h(g(c,f(b)),e)", // Outer sibling changed.
        "h(g(b,f(b)),d)", // Two holes require separate replay steps.
    ] {
        let problem = format!("cnf(a,axiom,a=b). cnf(b,axiom,h(g(c,f(a)),d)!={right}).");
        let proof = format!(
            "cnf(a,axiom,a=b,file('input',a)).\n\
                 cnf(b,axiom,h(g(c,f(a)),d)!={right},file('input',b)).\n\
                 cnf(c,plain,h(g(c,f(a)),d)={right},inference(congruence,[status(thm)],[a])).\n\
                 cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b]))."
        );
        assert_ne!(check(&problem, &proof), KernelVerdict::Certified);
    }

    // Negative equality parent is rejected.
    let neg_parent_prob = "cnf(a,axiom,a!=b). cnf(b,axiom,f(a)!=f(b)).";
    let neg_parent_proof = "cnf(a,axiom,a!=b,file('input',a)).\n\
             cnf(b,axiom,f(a)!=f(b),file('input',b)).\n\
             cnf(c,plain,f(a)=f(b),inference(congruence,[status(thm)],[a])).\n\
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b])).";
    assert_ne!(
        check(neg_parent_prob, neg_parent_proof),
        KernelVerdict::Certified
    );

    // Multiple parents rejected.
    let multi_parent_prob = "cnf(a,axiom,a=b). cnf(a2,axiom,c=d). cnf(b,axiom,f(a)!=f(b)).";
    let multi_parent_proof = "cnf(a,axiom,a=b,file('input',a)).\n\
             cnf(a2,axiom,c=d,file('input',a2)).\n\
             cnf(b,axiom,f(a)!=f(b),file('input',b)).\n\
             cnf(c,plain,f(a)=f(b),inference(congruence,[status(thm)],[a,a2])).\n\
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b])).";
    assert_ne!(
        check(multi_parent_prob, multi_parent_proof),
        KernelVerdict::Certified
    );
}
