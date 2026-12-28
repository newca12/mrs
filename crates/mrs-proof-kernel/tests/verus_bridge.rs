//! Executed against the artifact built by the formal verification job.
use mrs_proof_kernel::verus::{
    ShadowVerdict, VerusConfig, check_tptp_dag, check_tptp_step, verify_with_shadow,
    verify_with_verus_gate,
};
use mrs_proof_kernel::{KernelVerdict, VerificationLimits, verify_strict_with_source};
use sha2::{Digest, Sha256};
use std::time::Duration;

fn config() -> VerusConfig {
    VerusConfig::new(
        std::env::var_os("MRS_VERUS_TEST_BINARY")
            .expect("compiled Verus binary")
            .into(),
        std::env::var("MRS_VERUS_TEST_SHA256").expect("artifact SHA-256"),
        Duration::from_secs(10),
    )
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn multi_step_demodulation_fixture_certifies_in_strict_kernel() {
    let problem = mrs_tptp::parse_tptp(include_str!(
        "../../../formal/superposition-checker/fixtures/multi-step-demodulation-problem.p"
    ))
    .expect("multi-step demodulation problem parses");
    let proof = mrs_tptp::parse_tptp(include_str!(
        "../../../formal/superposition-checker/fixtures/multi-step-demodulation-proof.p"
    ))
    .expect("multi-step demodulation proof parses");

    assert_eq!(
        verify_strict_with_source(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
fn archived_prover9_syn052_proof_certifies_in_strict_kernel() {
    let problem = mrs_tptp::parse_tptp(include_str!(
        "../../../formal/superposition-checker/fixtures/SYN052-1.p"
    ))
    .expect("SYN052-1 problem parses");
    let proof = mrs_tptp::parse_tptp(include_str!(
        "../../../formal/superposition-checker/fixtures/SYN052-1-Prover9-2026-6A.s"
    ))
    .expect("SYN052-1 Prover9 proof parses");

    assert_eq!(
        verify_strict_with_source(
            &problem,
            &proof,
            Some("theBenchmark.p"),
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn named_leaf_uses_the_matched_premise_not_an_equivalent_neighbor() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(earlier,axiom,q(a)|p(a)). cnf(named,axiom,p(a)|q(a)).
         cnf(notp,axiom,~p(a)). cnf(notq,axiom,~q(a)).",
    )
    .unwrap();
    let text = "cnf(leaf,axiom,p(a)|q(a),file('input',named)).
        cnf(notp,axiom,~p(a),file('input',notp)).
        cnf(notq,axiom,~q(a),file('input',notq)).
        cnf(s,plain,q(a),inference(resolution,[status(thm)],[leaf,notp])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,notq])).";
    for (name, expected_nodes) in [("named", 5), ("earlier", 6), ("unknown", 6)] {
        let candidate = text.replace("file('input',named)", &format!("file('input',{name})"));
        let proof = mrs_tptp::parse_tptp(&candidate).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_eq!(strict, KernelVerdict::Certified, "{name}: {report:?}");
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr);
        assert_eq!(report.checked_nodes, expected_nodes, "{name}");
    }

    let wrong = text.replace("file('input',named)", "file('input',notp)");
    let proof = mrs_tptp::parse_tptp(&wrong).unwrap();
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert!(matches!(report.verdict, ShadowVerdict::Unknown(_)));
    assert_eq!(report.request_sha256, None);
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn reverse_paramodulation_replays_explicit_source_symmetry() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem =
        mrs_tptp::parse_tptp("cnf(e,axiom,a=f(a)). cnf(t,axiom,p(f(a))). cnf(n,axiom,~p(a)).")
            .unwrap();
    let text = "cnf(e,axiom,a=f(a),file('input',e)).
        cnf(t,axiom,p(f(a)),file('input',t)).
        cnf(n,axiom,~p(a),file('input',n)).
        cnf(s,plain,p(a),inference(paramod,[status(thm)],[e,t])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,n])).";

    let ordinary = text.replace("inference(paramod,", "inference(superposition,");
    for candidate in [
        text.to_owned(),
        text.replace("[e,t]", "[t,e]"),
        ordinary.clone(),
    ] {
        let proof = mrs_tptp::parse_tptp(&candidate).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr);
        assert_eq!(report.checked_nodes, 6, "one explicit symmetry node");
    }

    for candidate in [
        text.replace("[e,t]", "[e,n]"),
        text.replace(
            "plain,p(a),inference(paramod",
            "plain,q(a),inference(paramod",
        ),
        ordinary.replace(
            "plain,p(a),inference(superposition",
            "plain,p(b),inference(superposition",
        ),
    ] {
        let proof = mrs_tptp::parse_tptp(&candidate).unwrap();
        let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{candidate}");
    }
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn definition_collapsing_superposition_freshens_before_instantiation() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(ax,axiom,p(f(X0),X1)). \
         cnf(neg,negated_conjecture,~p(f(a),b)).",
    )
    .unwrap();
    let text = "cnf(ax,axiom,p(f(X0),X1),file('input',ax)).
        cnf(neg,negated_conjecture,~p(f(a),b),file('input',neg)).
        cnf(def,definition,d=f(a),introduced(definition,[new_symbols(definition,[d])])).
        cnf(s,plain,p(d,X1),inference(superposition,[status(thm)],[def,ax])).
        cnf(expanded,plain,p(f(a),X1),inference(superposition,[status(thm)],[def,s])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[expanded,neg])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 7,
        "fresh alpha transport, two elaborated inferences, and refutation"
    );

    let forged = text.replace("p(d,X1)", "p(f(b),X1)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn equational_definition_eliminates_and_certifies() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(ax,axiom,p(f(a))). cnf(fe,axiom,f(a)=b). cnf(nc,negated_conjecture,~p(b)).",
    )
    .unwrap();
    // `d1` is a fresh-symbol equational definition with no file
    // provenance. The bridge eliminates `d` by substitution: `d1`
    // becomes the reflexivity `f(a)=f(a)`, `s1` collapses to an
    // identity transport of `ax`, and `s2` replays as demodulation by
    // `fe` alone (the cited definition parent is no longer needed).
    let text = "cnf(ax,axiom,p(f(a)),file('input',ax)).
        cnf(fe,axiom,f(a)=b,file('input',fe)).
        cnf(nc,negated_conjecture,~p(b),file('input',nc)).
        cnf(d1,definition,d=f(a),introduced(definition,[new_symbols(definition,[d])])).
        cnf(s1,plain,p(d),inference(demodulation,[status(thm)],[ax,d1])).
        cnf(s2,plain,p(b),inference(demodulation,[status(thm)],[s1,fe,d1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s2,nc])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr);
    // 7 proof nodes minus the definition node, pruned once elimination
    // disconnects it from the root.
    assert_eq!(report.checked_nodes, 6, "{report:?}");

    // Recursive definitions are rejected by the kernel's own freshness
    // checks and must not certify through the bridge either.
    let recursive = text.replace("d=f(a)", "d=g(d)");
    let proof = mrs_tptp::parse_tptp(&recursive).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );

    // A "definition" of a symbol the problem already uses is not fresh.
    let reused_problem = mrs_tptp::parse_tptp(
        "cnf(ax,axiom,p(f(a))). cnf(fe,axiom,f(a)=b). cnf(nc,negated_conjecture,~p(b)). cnf(extra,axiom,q(d)).",
    )
    .unwrap();
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&reused_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn forward_definition_dependencies_are_substituted_before_lowering() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,join(X,Y)=join(Y,X)). \
         cnf(neg,axiom,join(X,Y)!=join(Y,X)).",
    )
    .unwrap();
    let proof_text = "cnf(comm,axiom,join(X,Y)=join(Y,X),file('input',comm)).
        cnf(neg,axiom,join(X,Y)!=join(Y,X),file('input',neg)).
        cnf(d5,definition,join(d4,one)=d5,introduced(definition,[new_symbols(definition,[d5])])).
        cnf(d4,definition,composition(a,b)=d4,introduced(definition,[new_symbols(definition,[d4])])).
        cnf(ac,plain,d5=join(one,d4),inference(ac_normalization,[status(thm)],[d5,comm])).
        cnf(step,plain,join(d4,one)=join(one,d4),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0]))],[ac,d5])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 7,
        "forward definition dependency is globally expanded"
    );

    for forged in [
        proof_text.replace("join(d4,one)=join(one,d4)", "join(d4,one)=join(d4,one)"),
        proof_text.replace("[d5,comm]", "[d5,neg]"),
        proof_text.replace("cnf(d4,definition", "cnf(d4,axiom"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(
            report.verdict,
            ShadowVerdict::CertifiedDagIr,
            "{forged}: {report:?}"
        );
    }

    let cyclic = proof_text.replace("composition(a,b)=d4", "d5=d4");
    let proof = mrs_tptp::parse_tptp(&cyclic).unwrap();
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(ref detail) if detail.contains("cyclic definition expansion")),
        "{report:?}"
    );

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,join(X,Y)=join(Y,X)). \
         cnf(neg,axiom,join(X,Y)!=join(Y,X)). cnf(extra,axiom,r).",
    )
    .unwrap();
    let disconnected = format!("{proof_text}\ncnf(extra,axiom,r,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn definition_collapsed_demodulation_replays_instantiation_and_reflexivity() {
    let cfg = config();
    let limits = VerificationLimits::default();

    let problem =
        mrs_tptp::parse_tptp("cnf(rule,axiom,h(X)=q(X)). cnf(neg,axiom,h(a)!=q(a)).").unwrap();
    let text = "cnf(rule,axiom,h(X)=q(X),file('input',rule)).
        cnf(neg,axiom,h(a)!=q(a),file('input',neg)).
        cnf(d1,definition,d=h(a),introduced(definition,[new_symbols(definition,[d])])).
        cnf(step,plain,d=q(a),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[1]))],[d1,rule])).
        cnf(nstep,plain,d!=q(a),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0]))],[neg,d1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,nstep])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 6,
        "definition-free instantiation path"
    );

    for forged in [
        text.replace("d=q(a)", "d=q(b)"),
        text.replace("[d1,rule]", "[d1,neg]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let reflexive_problem = mrs_tptp::parse_tptp("cnf(neg,axiom,f(a)!=f(a)).").unwrap();
    let reflexive_text = "cnf(neg,axiom,f(a)!=f(a),file('input',neg)).
        cnf(d1,definition,d1=a,introduced(definition,[new_symbols(definition,[d1])])).
        cnf(d2,definition,f(d1)=d2,introduced(definition,[new_symbols(definition,[d2])])).
        cnf(step,plain,f(a)=d2,inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0,0]))],[d2,d1])).
        cnf(nstep,plain,f(a)!=d2,inference(demodulation,[status(thm),demodulation_steps(rule(2,0,[1,0]),rule(1,0,[1]))],[neg,d2,d1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,nstep])).";
    let proof = mrs_tptp::parse_tptp(reflexive_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&reflexive_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 5,
        "synthetic reflexivity chain prunes"
    );

    let forged = reflexive_text.replace("f(a)=d2", "f(b)=d2");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&reflexive_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(rule,axiom,h(X)=q(X)). cnf(neg,axiom,h(a)!=q(a)). cnf(extra,axiom,p).",
    )
    .unwrap();
    let disconnected = format!("{text}\ncnf(extra,axiom,p,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn definition_collapsed_recorded_demodulation_preserves_ordinary_ancestry() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(start,axiom,p(f(f(f(f(f(f(f(a))))))))). \
         cnf(rule,axiom,f(X)=g(X)). \
         cnf(neg,axiom,~p(g(g(g(g(g(g(g(a))))))))).",
    )
    .unwrap();
    let proof_text = "cnf(start,axiom,p(f(f(f(f(f(f(f(a)))))))),file('input',start)).
        cnf(rule,axiom,f(X)=g(X),file('input',rule)).
        cnf(neg,axiom,~p(g(g(g(g(g(g(g(a)))))))),file('input',neg)).
        cnf(d,definition,d=a,introduced(definition,[new_symbols(definition,[d])])).
        cnf(target,plain,p(f(f(f(f(f(f(f(d)))))))),inference(superposition,[status(thm)],[d,start])).
        cnf(step,plain,p(g(g(g(g(g(g(g(a)))))))),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0,0,0,0,0,0,0,0]),rule(2,0,[0,0,0,0,0,0,0]),rule(2,0,[0,0,0,0,0,0]),rule(2,0,[0,0,0,0,0]),rule(2,0,[0,0,0,0]),rule(2,0,[0,0,0]),rule(2,0,[0,0]),rule(2,0,[0]))],[target,d,rule])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 12,
        "collapsed definition step plus seven checked rewrites"
    );

    for forged in [
        proof_text.replace("p(g(g(g(g(g(g(g(a))))))))", "p(g(g(g(g(g(g(f(a))))))))"),
        proof_text.replace("[target,d,rule]", "[target,d,start]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let ordinary_problem = mrs_tptp::parse_tptp(
        "cnf(start,axiom,p(f(a))). cnf(id,axiom,a=a). \
         cnf(rule,axiom,f(X)=g(X)). cnf(neg,axiom,~p(g(a))).",
    )
    .unwrap();
    let ordinary_text = "cnf(start,axiom,p(f(a)),file('input',start)).
        cnf(id,axiom,a=a,file('input',id)).
        cnf(rule,axiom,f(X)=g(X),file('input',rule)).
        cnf(neg,axiom,~p(g(a)),file('input',neg)).
        cnf(step,plain,p(g(a)),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0,0]),rule(2,0,[0]))],[start,id,rule])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(ordinary_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&ordinary_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 7,
        "ordinary reflexive citation is retained as a checked no-op"
    );

    for forged in [
        ordinary_text.replace("rule(1,0,[0,0])", "rule(1,0,[1,0])"),
        ordinary_text.replace("cnf(id,axiom,a=a,", "cnf(id,axiom,b=b,"),
        ordinary_text.replace("cnf(step,plain,p(g(a)),", "cnf(step,plain,p(g(b)),"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&ordinary_problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let ordinary_disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(start,axiom,p(f(a))). cnf(id,axiom,a=a). \
         cnf(rule,axiom,f(X)=g(X)). cnf(neg,axiom,~p(g(a))). \
         cnf(extra,axiom,r).",
    )
    .unwrap();
    let ordinary_disconnected = format!("{ordinary_text}\ncnf(extra,axiom,r,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&ordinary_disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(
            &ordinary_disconnected_problem,
            &proof,
            Some("input"),
            limits,
        ),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(
        &ordinary_disconnected_problem,
        &proof,
        Some("input"),
        limits,
        &cfg,
    );
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(start,axiom,p(f(f(f(f(f(f(f(a))))))))). \
         cnf(rule,axiom,f(X)=g(X)). \
         cnf(neg,axiom,~p(g(g(g(g(g(g(g(a))))))))). \
         cnf(extra,axiom,r).",
    )
    .unwrap();
    let disconnected = format!("{proof_text}\ncnf(extra,axiom,r,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn fof_problem_clausifies_and_chain_certifies() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "fof(ax1,axiom,![X]:(p(X)=>q(X))). fof(ax2,axiom,p(a)). fof(goal,conjecture,q(a)).",
    )
    .unwrap();
    // FOF leaves feed an NNF/skolemisation/negated-conjecture chain
    // whose `cnf_transformation` outputs are exactly the clausified
    // problem clauses. The bridge clausifies the problem premises
    // (conjecture under negation) for its inputs, aliases the chain
    // nodes to those clauses, and elaborates each cnf_transformation
    // as an identity against the matched clausified clause.
    let text = "fof(l1,axiom,![X]:(p(X)=>q(X)),file('input',ax1)).
        fof(l2,axiom,p(a),file('input',ax2)).
        fof(l3,conjecture,q(a),file('input',goal)).
        fof(n1,plain,![X]:(~p(X)|q(X)),inference(fof_nnf_transformation,[status(thm)],[l1])).
        fof(n3,negated_conjecture,~q(a),inference(negated_conjecture,[status(cth)],[l3])).
        fof(s1,plain,![X]:(~p(X)|q(X)),inference(skolemisation,[status(esa)],[n1])).
        fof(s2,plain,p(a),inference(skolemisation,[status(esa)],[l2])).
        fof(s3,plain,~q(a),inference(skolemisation,[status(esa)],[n3])).
        cnf(c1,plain,~p(X)|q(X),inference(cnf_transformation,[status(thm)],[s1])).
        cnf(c2,plain,p(a),inference(cnf_transformation,[status(thm)],[s2])).
        cnf(c3,plain,~q(a),inference(cnf_transformation,[status(thm)],[s3])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[c1,c2])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c3])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr);
    assert_eq!(report.checked_nodes, 8, "{report:?}");

    // A cnf_transformation output that is not a clausified clause of
    // its source must not certify.
    let forged = text.replace("cnf(c3,plain,~q(a)", "cnf(c3,plain,~q(b)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn definition_renaming_reuses_exact_clausified_ancestry() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "fof(src,axiom,p<=>((q&r)|(s&t)|(u&v))). \
         fof(pos,axiom,p). fof(nq,axiom,~q). fof(ns,axiom,~s). fof(nu,axiom,~u).",
    )
    .unwrap();
    let text = "fof(c28,axiom,~s,file('input',ns)).
        fof(c24,axiom,~q,file('input',nq)).
        fof(c20,axiom,p,file('input',pos)).
        fof(c0,axiom,p<=>((q&r)|(s&t)|(u&v)),file('input',src)).
        fof(c32,axiom,~u,file('input',nu)).
        fof(c29,plain,~s,inference(fof_nnf_transformation,[status(thm)],[c28])).
        fof(c25,plain,~q,inference(fof_nnf_transformation,[status(thm)],[c24])).
        fof(c21,plain,p,inference(fof_nnf_transformation,[status(thm)],[c20])).
        fof(c1,definition,def_src_iff_0<=>((q&r)|(s&t)|(u&v)),introduced(definition,[new_symbols(definition,[def_src_iff_0])])).
        fof(c33,plain,~u,inference(fof_nnf_transformation,[status(thm)],[c32])).
        fof(c30,plain,~s,inference(skolemisation,[status(esa)],[c29])).
        fof(c26,plain,~q,inference(skolemisation,[status(esa)],[c25])).
        fof(c22,plain,p,inference(skolemisation,[status(esa)],[c21])).
        fof(c2,plain,p<=>def_src_iff_0,inference(definition_renaming,[status(thm)],[c0,c1])).
        fof(c5,plain,(~def_src_iff_0|((q&r)|(s&t)|(u&v)))&(def_src_iff_0|((~q|~r)&(~s|~t)&(~u|~v))),inference(fof_nnf_transformation,[status(thm)],[c1])).
        fof(c34,plain,~u,inference(skolemisation,[status(esa)],[c33])).
        cnf(c31,plain,~s,inference(cnf_transformation,[status(thm)],[c30])).
        cnf(c27,plain,~q,inference(cnf_transformation,[status(thm)],[c26])).
        cnf(c23,plain,p,inference(cnf_transformation,[status(thm)],[c22])).
        fof(c3,plain,(~p|def_src_iff_0)&(p|~def_src_iff_0),inference(fof_nnf_transformation,[status(thm)],[c2])).
        fof(c6,plain,(~def_src_iff_0|((q&r)|(s&t)|(u&v)))&(def_src_iff_0|((~q|~r)&(~s|~t)&(~u|~v))),inference(skolemisation,[status(esa)],[c5])).
        cnf(c35,plain,~u,inference(cnf_transformation,[status(thm)],[c34])).
        fof(c4,plain,(~p|def_src_iff_0)&(p|~def_src_iff_0),inference(skolemisation,[status(esa)],[c3])).
        cnf(c7,plain,~def_src_iff_0|q|s|u,inference(cnf_transformation,[status(thm)],[c6])).
        cnf(c18,plain,~p|def_src_iff_0,inference(cnf_transformation,[status(thm)],[c4])).
        cnf(c36,plain,def_src_iff_0,inference(resolution,[status(thm)],[c18,c23])).
        cnf(c37,plain,q|s|u,inference(resolution,[status(thm)],[c7,c36])).
        cnf(c38,plain,s|u,inference(resolution,[status(thm)],[c37,c27])).
        cnf(c39,plain,u,inference(resolution,[status(thm)],[c38,c31])).
        cnf(c40,plain,$false,inference(resolution,[status(thm)],[c35,c39])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 17, "definition-renaming ancestry");

    let forged_parents = text.replace("[c0,c1]", "[c1,c0]");
    let proof = mrs_tptp::parse_tptp(&forged_parents).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let forged_conclusion = text.replace(
        "fof(c2,plain,p<=>def_src_iff_0",
        "fof(c2,plain,~p<=>def_src_iff_0",
    );
    let proof = mrs_tptp::parse_tptp(&forged_conclusion).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let unrepresented_parent = text.replace(
        "fof(c2,plain,p<=>def_src_iff_0,inference(definition_renaming,[status(thm)],[c0,c1]))",
        "fof(extra,definition,extra<=>q,introduced(definition,[new_symbols(definition,[extra])])).\n         fof(c2,plain,p<=>def_src_iff_0,inference(definition_renaming,[status(thm)],[c0,c1,extra]))",
    );
    let proof = mrs_tptp::parse_tptp(&unrepresented_parent).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );

    let zero_definition_budget = VerificationLimits {
        max_definition_steps: 0,
        max_unfold_steps: 0,
        ..limits
    };
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(
        &problem,
        &proof,
        Some("input"),
        zero_definition_budget,
        &cfg,
    );
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_problem = mrs_tptp::parse_tptp(
        "fof(src,axiom,p<=>((q&r)|(s&t)|(u&v))). \
         fof(pos,axiom,p). fof(nq,axiom,~q). fof(ns,axiom,~s). \
         fof(nu,axiom,~u). fof(extra,axiom,z).",
    )
    .unwrap();
    let disconnected = format!("{text}\nfof(extra,axiom,z,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn fof_cnf_transformation_replays_permuted_candidate_transport() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "fof(comm,axiom,![X,Y]:(f(X,Y)=f(Y,X))). \
         cnf(neg,negated_conjecture,f(b,a)!=f(a,b)).",
    )
    .unwrap();
    let text = "fof(lcomm,axiom,![X,Y]:(f(X,Y)=f(Y,X)),file('input',comm)).
        cnf(neg,negated_conjecture,f(b,a)!=f(a,b),file('input',neg)).
        fof(nn,plain,![X,Y]:(f(X,Y)=f(Y,X)),inference(fof_nnf_transformation,[status(thm)],[lcomm])).
        fof(sk,plain,![X,Y]:(f(X,Y)=f(Y,X)),inference(skolemisation,[status(esa)],[nn])).
        cnf(c,plain,f(Y,X)=f(X,Y),inference(cnf_transformation,[status(thm)],[sk])).
        cnf(i,plain,f(b,a)=f(a,b),inference(instantiate,[status(thm)],[c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[i,neg])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5, "checked alpha transport");

    let forged = text.replace("f(Y,X)=f(X,Y)", "f(Y,X)=f(X,Z)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let problem = mrs_tptp::parse_tptp(
        "fof(disj,axiom,p(a)|q(a)). \
         cnf(notp,negated_conjecture,~p(a)). \
         cnf(notq,negated_conjecture,~q(a)).",
    )
    .unwrap();
    let text = "fof(ldisj,axiom,p(a)|q(a),file('input',disj)).
        cnf(notp,negated_conjecture,~p(a),file('input',notp)).
        cnf(notq,negated_conjecture,~q(a),file('input',notq)).
        fof(nn,plain,p(a)|q(a),inference(fof_nnf_transformation,[status(thm)],[ldisj])).
        fof(sk,plain,p(a)|q(a),inference(skolemisation,[status(esa)],[nn])).
        cnf(c,plain,q(a)|p(a),inference(cnf_transformation,[status(thm)],[sk])).
        cnf(r,plain,q(a),inference(resolution,[status(thm)],[c,notp])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r,notq])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6, "checked literal transport");

    let forged = text.replace("q(a)|p(a)", "q(a)|r(a)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn fof_multi_parent_cnf_transformation_replays_candidate_sets() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "fof(src,axiom,((g&![X]:h(X))|![Y]:(k&m(Y)))). \
         fof(ng,axiom,~g). fof(nk,axiom,~k).",
    )
    .unwrap();
    let text = "fof(src,axiom,((g&![X]:h(X))|![Y]:(k&m(Y))),file('input',src)).
        fof(ng,axiom,~g,file('input',ng)).
        fof(nk,axiom,~k,file('input',nk)).
        fof(d1,definition,![X]:(def_src_0(X)<=>(g&h(X))),introduced(definition,[new_symbols(definition,[def_src_0])])).
        fof(d2,definition,![Y]:(def_src_1(Y)<=>(k&m(Y))),introduced(definition,[new_symbols(definition,[def_src_1])])).
        cnf(main,plain,def_src_0(X)|def_src_1(Y),inference(cnf_transformation,[status(thm)],[src,d2,d1])).
        cnf(w1,plain,~def_src_0(X)|g,inference(cnf_transformation,[status(thm)],[src,d2,d1])).
        cnf(w2,plain,~def_src_1(Y)|k,inference(cnf_transformation,[status(thm)],[src,d2,d1])).
        cnf(r1,plain,~def_src_0(X),inference(resolution,[status(thm)],[w1,ng])).
        cnf(r2,plain,~def_src_1(Y),inference(resolution,[status(thm)],[w2,nk])).
        cnf(m1,plain,def_src_1(Y),inference(resolution,[status(thm)],[main,r1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[m1,r2])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 13, "three-parent CNF transport");

    let forged = text.replace("def_src_0(X)|def_src_1(Y)", "def_src_0(X)|def_src_2(Y)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn goal_guided_condensation_replays_independent_identifications() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,~a(X0,X1)|~a(X2,X3)|~a(X4,X5)|~b(X1)|~c(X3)|~c(X1)|~b(X3)|~d(X6,X0)). \
         cnf(a1,axiom,a(k,l)). cnf(a2,axiom,a(m,n)). cnf(b,axiom,b(l)). \
         cnf(c,axiom,c(l)). cnf(d,axiom,d(o,k)).",
    )
    .unwrap();
    let text = "cnf(src,axiom,~a(X0,X1)|~a(X2,X3)|~a(X4,X5)|~b(X1)|~c(X3)|~c(X1)|~b(X3)|~d(X6,X0),file('input',src)).
        cnf(a1,axiom,a(k,l),file('input',a1)).
        cnf(a2,axiom,a(m,n),file('input',a2)).
        cnf(b,axiom,b(l),file('input',b)).
        cnf(c,axiom,c(l),file('input',c)).
        cnf(d,axiom,d(o,k),file('input',d)).
        cnf(cond,plain,~a(X3,X2)|~a(X5,X6)|~b(X2)|~c(X2)|~c(X2)|~b(X2)|~d(X4,X3),inference(condensation,[status(thm)],[src])).
        cnf(r1,plain,~a(X5,X6)|~b(l)|~c(l)|~d(X4,k),inference(resolution,[status(thm)],[cond,a1])).
        cnf(r2,plain,~b(l)|~c(l)|~d(X4,k),inference(resolution,[status(thm)],[r1,a2])).
        cnf(r3,plain,~c(l)|~d(X4,k),inference(resolution,[status(thm)],[r2,b])).
        cnf(r4,plain,~d(X4,k),inference(resolution,[status(thm)],[r3,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r4,d])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 15, "fresh-goal alpha transport");

    for forged in [
        text.replace("~c(X2)|~c(X2)|~b(X2)", "~c(X2)|~r(X2)|~b(X2)"),
        text.replace(
            "~a(X5,X6)|~b(l)|~c(l)|~d(X4,k)",
            "~a(X5,X6)|~b(l)|~r(l)|~d(X4,k)",
        ),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn superposition_condensation_replays_exact_then_contracted_conclusion() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(eq,axiom,f(a)=b|~s1|~s2). \
         cnf(target,axiom,p(f(a))|~s1). \
         cnf(neg,axiom,~p(b)). \
         cnf(a1,axiom,s1). cnf(a2,axiom,s2).",
    )
    .unwrap();
    let text = "cnf(eq,axiom,f(a)=b|~s1|~s2,file('input',eq)).
        cnf(target,axiom,p(f(a))|~s1,file('input',target)).
        cnf(neg,axiom,~p(b),file('input',neg)).
        cnf(a1,axiom,s1,file('input',a1)).
        cnf(a2,axiom,s2,file('input',a2)).
        cnf(step,plain,p(b)|~s1|~s2,inference(superposition,[status(thm)],[eq,target])).
        cnf(mid,plain,~s1|~s2,inference(resolution,[status(thm)],[step,neg])).
        cnf(mid2,plain,~s2,inference(resolution,[status(thm)],[mid,a1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[mid2,a2])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 10,
        "exact superposition plus condensation"
    );

    for forged in [
        text.replace("p(b)|~s1|~s2", "p(b)|~s1|~s3"),
        text.replace("[eq,target]", "[eq,a1]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(eq,axiom,f(a)=b|~s1|~s2). \
         cnf(target,axiom,p(f(a))|~s1). \
         cnf(neg,axiom,~p(b)). \
         cnf(a1,axiom,s1). cnf(a2,axiom,s2). cnf(extra,axiom,q).",
    )
    .unwrap();
    let disconnected = format!("{text}\ncnf(extra,axiom,q,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn ac_normalization_search_elaborates_checked_demodulation_chain() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(other,axiom,g(X,Y)=g(Y,X)). \
         cnf(src,axiom,f(f(a,b),f(c,d))=z). \
         cnf(neg,axiom,f(d,f(c,f(b,a)))!=z).",
    )
    .unwrap();
    let proof_text = "cnf(comm,axiom,f(X,Y)=f(Y,X),file('input',comm)).
        cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)).
        cnf(src,axiom,f(f(a,b),f(c,d))=z,file('input',src)).
        cnf(neg,axiom,f(d,f(c,f(b,a)))!=z,file('input',neg)).
        cnf(step,plain,f(d,f(c,f(b,a)))=z,inference(ac_normalization,[status(thm)],[src,comm,assoc])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 9, "four checked AC rewrites");

    let alpha_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(src,axiom,f(f(X,Y),f(Z,W))=g(f(X,Y),f(Z,W))). \
         cnf(neg,axiom,f(W,f(Z,f(Y,X)))!=g(f(X,Y),f(Z,W))).",
    )
    .unwrap();
    let alpha_text = "cnf(comm,axiom,f(X,Y)=f(Y,X),file('input',comm)).
        cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)).
        cnf(src,axiom,f(f(X,Y),f(Z,W))=g(f(X,Y),f(Z,W)),file('input',src)).
        cnf(neg,axiom,f(W,f(Z,f(Y,X)))!=g(f(X,Y),f(Z,W)),file('input',neg)).
        cnf(step,plain,f(W,f(Z,f(Y,X)))=g(f(X,Y),f(Z,W)),inference(ac_normalization,[status(thm)],[src,comm,assoc])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(alpha_text).unwrap();
    let bounded = VerificationLimits {
        max_rewrite_states: 64,
        ..limits
    };
    let report = check_tptp_dag(&alpha_problem, &proof, Some("input"), bounded, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 10, "alpha-insensitive state ordering");

    let (strict, report) =
        verify_with_verus_gate(&alpha_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 10, "alpha-insensitive state ordering");

    for bounded in [
        VerificationLimits {
            max_comparison_steps: 0,
            ..limits
        },
        VerificationLimits {
            max_rewrite_states: 0,
            ..limits
        },
    ] {
        let report = check_tptp_dag(&problem, &proof, Some("input"), bounded, &cfg);
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    }

    let uncovered = proof_text
        .replace(
            "cnf(src,",
            "cnf(other,axiom,g(X,Y)=g(Y,X),file('input',other)).\n        cnf(src,",
        )
        .replace("[src,comm,assoc]", "[src,comm,other,assoc]");
    let proof = mrs_tptp::parse_tptp(&uncovered).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    for forged in [
        proof_text.replace("f(d,f(c,f(b,a)))=z", "f(d,f(c,f(a,b)))=z"),
        proof_text.replace("[src,comm,assoc]", "[src,neg,assoc]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(src,axiom,f(f(a,b),f(c,d))=z). \
         cnf(neg,axiom,f(d,f(c,f(b,a)))!=z). cnf(extra,axiom,r).",
    )
    .unwrap();
    let disconnected = format!("{proof_text}\ncnf(extra,axiom,r,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn ac_superposition_symmetry_transport_requires_citation_ancestry() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,join(a,b)=c). \
         cnf(comm,axiom,join(X,Y)=join(Y,X)). \
         cnf(other,axiom,meet(X,Y)=meet(Y,X)). \
         cnf(neg,axiom,join(b,a)!=c).",
    )
    .unwrap();
    let text = "cnf(src,axiom,join(a,b)=c,file('input',src)).
        cnf(comm,axiom,join(X,Y)=join(Y,X),file('input',comm)).
        cnf(neg,axiom,join(b,a)!=c,file('input',neg)).
        cnf(comm2,plain,join(X,Y)=join(Y,X),inference(symmetry,[status(thm)],[comm])).
        cnf(step,plain,join(b,a)=c,inference(ac_superposition,[status(thm)],[src,comm2,comm])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 7, "AC ancestry-preserving transport");

    let uncovered = text
        .replace(
            "cnf(neg,",
            "cnf(other,axiom,meet(X,Y)=meet(Y,X),file('input',other)).\n        cnf(neg,",
        )
        .replace("[src,comm2,comm]", "[src,comm2,other]");
    let proof = mrs_tptp::parse_tptp(&uncovered).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert!(matches!(report.verdict, ShadowVerdict::Unknown(_)));
    assert_eq!(
        report.checked_nodes, 0,
        "uncovered citation fails before IR"
    );

    for forged in [
        text.replace("join(b,a)=c", "join(a,b)=c"),
        text.replace("[src,comm2,comm]", "[src,neg,neg]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,join(a,b)=c). \
         cnf(comm,axiom,join(X,Y)=join(Y,X)). \
         cnf(other,axiom,meet(X,Y)=meet(Y,X)). \
         cnf(neg,axiom,join(b,a)!=c). cnf(extra,axiom,q).",
    )
    .unwrap();
    let disconnected = format!("{text}\ncnf(extra,axiom,q,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn uncited_fof_background_ac_replays_plain_superposition() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem_text = "fof(plus_commutative,axiom,![X,Y]:plus(X,Y)=plus(Y,X)).\n\
         fof(one,axiom,plus(int_one,K)=K).\n\
         fof(target,axiom,p(plus(K,int_one))|q).\n\
         fof(np,axiom,~p(K)).\n\
         fof(nq,axiom,~q).";
    let proof_text = "fof(one,axiom,plus(int_one,K)=K,file('input',one)).\n\
         fof(target,axiom,p(plus(K,int_one))|q,file('input',target)).\n\
         fof(np,axiom,~p(K),file('input',np)).\n\
         fof(nq,axiom,~q,file('input',nq)).\n\
         cnf(sp,plain,p(K)|q,inference(superposition,[status(thm)],[one,target])).\n\
         cnf(r1,plain,q,inference(resolution,[status(thm)],[sp,np])).\n\
         cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,nq])).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert!(report.checked_nodes > proof.formulas.len());

    let missing = mrs_tptp::parse_tptp(
        "fof(one,axiom,plus(int_one,K)=K).\n\
         fof(target,axiom,p(plus(K,int_one))|q).\n\
         fof(np,axiom,~p(K)).\n\
         fof(nq,axiom,~q).",
    )
    .unwrap();
    let (strict, report) = verify_with_verus_gate(&missing, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn background_ac_problem_premises_preserve_genuine_root_closure() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem_text = "cnf(src,axiom,f(a,f(b,c))=d). \
         cnf(target,axiom,p(f(f(a,c),b))). \
         cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(neg,axiom,~p(d)).";
    let proof_text = "cnf(src,axiom,f(a,f(b,c))=d,file('input',src)). \
         cnf(target,axiom,p(f(f(a,c),b)),file('input',target)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)). \
         cnf(neg,axiom,~p(d),file('input',neg)). \
         cnf(step,plain,p(d),inference(ac_superposition,[status(thm)],[src,target,assoc])). \
         cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 9,
        "background premise is checked ancestry"
    );

    let unused_text =
        problem_text.replace("cnf(assoc,", "cnf(unused,axiom,g(X,Y)=g(Y,X)). cnf(assoc,");
    let unused_problem = mrs_tptp::parse_tptp(&unused_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&unused_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 9, "unused background node is pruned");

    let missing_text = problem_text.replace(" cnf(comm,axiom,f(X,Y)=f(Y,X)).", "");
    let missing_problem = mrs_tptp::parse_tptp(&missing_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&missing_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );
    assert_eq!(report.checked_nodes, 0);

    let forged_text = proof_text.replace("cnf(step,plain,p(d),", "cnf(step,plain,p(e),");
    let forged = mrs_tptp::parse_tptp(&forged_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &forged, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_text = format!("{problem_text} cnf(extra,axiom,q).");
    let disconnected_problem = mrs_tptp::parse_tptp(&disconnected_text).unwrap();
    let disconnected_proof_text = format!("{proof_text} cnf(extra,axiom,q,file('input',extra)).");
    let disconnected = mrs_tptp::parse_tptp(&disconnected_proof_text).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &disconnected, Some("input"), limits,),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(
        &disconnected_problem,
        &disconnected,
        Some("input"),
        limits,
        &cfg,
    );
    assert_eq!(
        report.verdict,
        ShadowVerdict::Unknown("background AC replay leaves a genuine disconnected node".into()),
        "{report:?}"
    );
    assert_eq!(report.checked_nodes, 0);
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn symmetry_alpha_conclusion_transport_replays_checked_edges() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,f(X)=a). \
         cnf(target,axiom,g(f(X),Y)=h(Y)). \
         cnf(neg,axiom,h(Z)!=g(a,Z)).",
    )
    .unwrap();
    let proof_text = "cnf(src,axiom,f(X)=a,file('input',src)).
        cnf(target,axiom,g(f(X),Y)=h(Y),file('input',target)).
        cnf(neg,axiom,h(Z)!=g(a,Z),file('input',neg)).
        cnf(step,plain,h(Z)=g(a,Z),inference(superposition,[status(thm)],[src,target])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,neg])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 7, "symmetry plus alpha transport");

    for forged in [
        proof_text.replace("h(Z)=g(a,Z)", "h(Z)=g(b,Z)"),
        proof_text.replace("[src,target]", "[src,neg]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(strict, KernelVerdict::Certified, "{forged}: {report:?}");
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,f(X)=a). \
         cnf(target,axiom,g(f(X),Y)=h(Y)). \
         cnf(neg,axiom,h(Z)!=g(a,Z)). \
         cnf(extra,axiom,f(c)=d).",
    )
    .unwrap();
    let disconnected = format!("{proof_text}\ncnf(extra,axiom,f(c)=d,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn avatar_split_branches_elaborate_and_forged_structure_fails_closed() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem =
        mrs_tptp::parse_tptp("cnf(top,axiom,p|q). cnf(np,axiom,~p). cnf(nq,axiom,~q).").unwrap();
    let proof_text = "cnf(top,axiom,p|q,file('input',top)).
        cnf(np,axiom,~p,file('input',np)).
        cnf(nq,axiom,~q,file('input',nq)).
        cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[top])).
        cnf(cp,plain,p|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
        cnf(cq,plain,q|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
        cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
        cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
        cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
        cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
        cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq])],[split,bp,bq])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5, "{report:?}");

    for forged in [
        proof_text.replace("branch(1,spl0_2,[1])", "branch(1,spl0_1,[1])"),
        proof_text.replace("plain,p|~spl0_1", "plain,q|~spl0_1"),
        proof_text
            .replace(
                "avatar_sat_refutation([split],[bp,bq])",
                "avatar_sat_refutation([split],[bp])",
            )
            .replace("[split,bp,bq]", "[split,bp]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{forged}");
    }

    let collision_problem = mrs_tptp::parse_tptp(
        "cnf(source,axiom,~p(X)|q(f(Y))). cnf(np,axiom,p(a)). \
         cnf(nq,axiom,~q(f(b))).",
    )
    .unwrap();
    let collision_text = "cnf(source,axiom,~p(X)|q(f(Y)),file('input',source)).
        cnf(np,axiom,p(a),file('input',np)).
        cnf(nq,axiom,~q(f(b)),file('input',nq)).
        cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
        cnf(cp,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
        cnf(cq,plain,q(f(Y))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
        cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
        cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
        cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
        cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
        cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq])],[split,bp,bq])).";
    let collision = mrs_tptp::parse_tptp(collision_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&collision_problem, &collision, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 6,
        "inserted AVATAR complement variables are fresh"
    );
    for forged in [
        collision_text.replace("q(f(Y))|~spl0_2", "q(g(Y))|~spl0_2"),
        collision_text.replace("branch(1,spl0_2,[1])", "branch(1,spl0_2,[0])"),
    ] {
        let proof = mrs_tptp::parse_tptp(&forged).unwrap();
        assert_ne!(
            check_tptp_dag(&collision_problem, &proof, Some("input"), limits, &cfg).verdict,
            ShadowVerdict::CertifiedDagIr,
            "{forged}"
        );
    }

    let reused_problem = mrs_tptp::parse_tptp(
        "cnf(top1,axiom,p(X)|f(X)=a|f(X)=a|q). \
         cnf(top2,axiom,p(Y)|f(Y)=a|a=f(Y)|r). \
         cnf(np,axiom,~p(X)). cnf(nfa,axiom,f(X)!=a). \
         cnf(nq,axiom,~q). cnf(nr,axiom,~r).",
    )
    .unwrap();
    let reused_text = "cnf(top1,axiom,p(X)|f(X)=a|f(X)=a|q,file('input',top1)).
        cnf(top2,axiom,p(Y)|f(Y)=a|a=f(Y)|r,file('input',top2)).
        cnf(np,axiom,~p(X),file('input',np)).
        cnf(nfa,axiom,f(X)!=a,file('input',nfa)).
        cnf(nq,axiom,~q,file('input',nq)).
        cnf(nr,axiom,~r,file('input',nr)).
        cnf(s1,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0,1,2]),branch(1,spl0_2,[3])],[])],[top1])).
        cnf(s2,plain,spl0_1|spl0_3,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0,1,2]),branch(1,spl0_3,[3])],[])],[top2])).
        cnf(c1,plain,p(X)|f(X)=a|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(s1,0,spl0_1)],[s1])).
        cnf(c2,plain,q|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(s1,1,spl0_2)],[s1])).
        cnf(c3,plain,r|~spl0_3,inference(avatar_component_clause,[status(esa),avatar_component(s2,1,spl0_3)],[s2])).
        cnf(r1,plain,f(X)=a|~spl0_1,inference(resolution,[status(thm)],[c1,np])).
        cnf(r2,plain,~spl0_1,inference(resolution,[status(thm)],[r1,nfa])).
        cnf(r3,plain,~spl0_2,inference(resolution,[status(thm)],[c2,nq])).
        cnf(r4,plain,~spl0_3,inference(resolution,[status(thm)],[c3,nr])).
        cnf(b1,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[r2])).
        cnf(b2,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[r3])).
        cnf(b3,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_3])],[r4])).
        cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([s1,s2],[b1,b2,b3])],[s1,s2,b1,b2,b3])).";
    let reused = mrs_tptp::parse_tptp(reused_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&reused_problem, &reused, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 8, "reused marker freshening");

    let forged_reuse = reused_text.replace("branch(0,spl0_1,[0,1,2])", "branch(0,spl0_1,[0])");
    let proof = mrs_tptp::parse_tptp(&forged_reuse).unwrap();
    assert_ne!(
        check_tptp_dag(&reused_problem, &proof, Some("input"), limits, &cfg).verdict,
        ShadowVerdict::CertifiedDagIr
    );

    let disconnected_avatar = proof_text.replace(
        "cnf(bot,plain,$false",
        "cnf(orphan_split,plain,spl0_10|spl0_11,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_10,[0]),branch(1,spl0_11,[1])],[])],[top])).\ncnf(bot,plain,$false",
    );
    let proof = mrs_tptp::parse_tptp(&disconnected_avatar).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    assert_ne!(
        check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg).verdict,
        ShadowVerdict::CertifiedDagIr
    );

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(top,axiom,p|q). cnf(np,axiom,~p). cnf(nq,axiom,~q). cnf(extra,axiom,r).",
    )
    .unwrap();
    let disconnected = proof_text.replace(
        "cnf(bot,plain,$false",
        "cnf(extra,axiom,r,file('input',extra)).\ncnf(bot,plain,$false",
    );
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    assert_eq!(
        check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg,).verdict,
        ShadowVerdict::RejectedIr
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn subsumption_resolution_replays_symmetric_equalities() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(target,axiom,a=b|c=d|p(e)). \
         cnf(active,axiom,b!=a|d=c). \
         cnf(nc,axiom,c!=d). \
         cnf(np,axiom,~p(e)).",
    )
    .unwrap();
    let text = "cnf(target,axiom,a=b|c=d|p(e),file('input',target)).
        cnf(active,axiom,b!=a|d=c,file('input',active)).
        cnf(nc,axiom,c!=d,file('input',nc)).
        cnf(np,axiom,~p(e),file('input',np)).
        cnf(sr,plain,c=d|p(e),inference(subsumption_resolution,[status(thm)],[target,active])).
        cnf(r,plain,p(e),inference(resolution,[status(thm)],[sr,nc])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r,np])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 9, "two checked symmetry transports");

    let forged = text.replace("c=d|p(e)", "c=x|p(e)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn subsumption_pivot_weakening_preserves_both_cited_parents() {
    let cfg = config();
    let problem_text = "cnf(target,axiom,~d|q(a)|r(a)). \
        cnf(active,axiom,r(X)|q(X)). cnf(nq,axiom,~q(a)). cnf(nr,axiom,~r(a)).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof_text = "cnf(target,axiom,~d|q(a)|r(a),file('input',target)).
        cnf(active,axiom,r(X)|q(X),file('input',active)).
        cnf(nq,axiom,~q(a),file('input',nq)).
        cnf(nr,axiom,~r(a),file('input',nr)).
        cnf(cut,plain,q(a)|r(a),inference(subsumption_resolution,[status(thm)],[target,active])).
        cnf(step,plain,r(a),inference(resolution,[status(thm)],[cut,nq])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[step,nr])).";
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let unpruned = VerificationLimits::default();
    let sliced = VerificationLimits {
        prune_unreferenced: true,
        ..unpruned
    };
    for limits in [unpruned, sliced] {
        let (strict, report) =
            verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
        assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
        assert_eq!(
            report.checked_nodes, 8,
            "checked weakening retains both cited parents"
        );
    }

    let forged = proof_text.replace("cnf(cut,plain,q(a)|r(a),", "cnf(cut,plain,q(a)|r(b),");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), sliced, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_problem_text = format!("{problem_text} cnf(extra,axiom,s).");
    let disconnected_problem = mrs_tptp::parse_tptp(&disconnected_problem_text).unwrap();
    let disconnected_proof_text = format!("{proof_text} cnf(extra,axiom,s,file('input',extra)).");
    let disconnected_proof = mrs_tptp::parse_tptp(&disconnected_proof_text).unwrap();
    let report = check_tptp_dag(
        &disconnected_problem,
        &disconnected_proof,
        Some("input"),
        unpruned,
        &cfg,
    );
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn fof_unused_clausified_siblings_prune_without_dropping_genuine_nodes() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem_text = "fof(ax,axiom,q(a)). fof(goal,conjecture,(p(a)=>q(a))).";
    let proof_text = "fof(lax,axiom,q(a),file('input',ax)).
        fof(lgoal,conjecture,(p(a)=>q(a)),file('input',goal)).
        fof(neg,negated_conjecture,~((p(a)=>q(a))),inference(negated_conjecture,[status(cth)],[lgoal])).
        fof(nnf,plain,(p(a)&~q(a)),inference(fof_nnf_transformation,[status(thm)],[neg])).
        fof(sk,plain,(p(a)&~q(a)),inference(skolemisation,[status(esa)],[nnf])).
        cnf(notq,plain,~q(a),inference(cnf_transformation,[status(thm)],[sk])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[lax,notq])).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4, "one unused synthetic FOF clause");

    let forged = proof_text.replace("cnf(notq,plain,~q(a)", "cnf(notq,plain,~p(a)");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_clause = proof_text.replace(
        "cnf(bot,plain,$false",
        "cnf(disconnected,plain,p(a),inference(cnf_transformation,[status(thm)],[sk])).\ncnf(bot,plain,$false",
    );
    let proof = mrs_tptp::parse_tptp(&disconnected_clause).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    let disconnected_problem = format!("{problem_text}\ncnf(extra,axiom,r).");
    let disconnected_proof = proof_text.replace(
        "cnf(bot,plain,$false",
        "cnf(extra,axiom,r,file('input',extra)).\ncnf(bot,plain,$false",
    );
    let problem = mrs_tptp::parse_tptp(&disconnected_problem).unwrap();
    let proof = mrs_tptp::parse_tptp(&disconnected_proof).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    let disconnected_problem = format!("{problem_text}\nfof(extra,axiom,(r&s)).");
    let disconnected_proof = proof_text.replace(
        "cnf(bot,plain,$false",
        "fof(extra,axiom,(r&s),file('input',extra)).\ncnf(bot,plain,$false",
    );
    let problem = mrs_tptp::parse_tptp(&disconnected_problem).unwrap();
    let proof = mrs_tptp::parse_tptp(&disconnected_proof).unwrap();
    assert_eq!(
        verify_strict_with_source(&problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn recorded_demodulation_trace_elaborates_beyond_search_cap() {
    let cfg = config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(rule,axiom,f(X)=g(X)). \
         cnf(target,axiom,p(f(a),f(f(f(f(f(f(b)))))))). \
         cnf(neg,negated_conjecture,~p(g(a),g(g(g(g(g(g(b)))))))).",
    )
    .unwrap();
    let text = "cnf(rule,axiom,f(X)=g(X),file('input',rule)).
        cnf(target,axiom,p(f(a),f(f(f(f(f(f(b))))))),file('input',target)).
        cnf(neg,negated_conjecture,~p(g(a),g(g(g(g(g(g(b))))))),file('input',neg)).
        cnf(rewritten,plain,p(g(a),g(g(g(g(g(g(b))))))),inference(demodulation,[status(thm),demodulation_steps(rule(1,0,[0]),rule(1,0,[1]),rule(1,0,[1,0]),rule(1,0,[1,0,0]),rule(1,0,[1,0,0,0]),rule(1,0,[1,0,0,0,0]),rule(1,0,[1,0,0,0,0,0]))],[target,rule])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[rewritten,neg])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 11, "seven-recorded-step transport");

    let forged = text.replace("p(g(a),g(g(g(g(g(g(b)))))))", "p(g(a),g(g(g(g(g(f(b)))))))");
    let proof = mrs_tptp::parse_tptp(&forged).unwrap();
    let (strict, report) = verify_with_verus_gate(&problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let mut ranked_target = "a".to_string();
    for _ in 0..12 {
        ranked_target = format!("f({ranked_target})");
    }
    let ranked_problem_text = format!(
        "cnf(rule,axiom,f(X)=X). cnf(target,axiom,p({ranked_target})). \
         cnf(neg,negated_conjecture,~p(a))."
    );
    let ranked_problem = mrs_tptp::parse_tptp(&ranked_problem_text).unwrap();
    let ranked_steps = (0..12)
        .map(|_| "rule(1,0,[0])")
        .collect::<Vec<_>>()
        .join(",");
    let ranked_text = format!(
        "cnf(rule,axiom,f(X)=X,file('input',rule)). \
         cnf(target,axiom,p({ranked_target}),file('input',target)). \
         cnf(neg,negated_conjecture,~p(a),file('input',neg)). \
         cnf(rewritten,plain,p(a),inference(demodulation,[status(thm),demodulation_steps({ranked_steps})],[target,rule])). \
         cnf(bot,plain,$false,inference(resolution,[status(thm)],[rewritten,neg]))."
    );
    let proof = mrs_tptp::parse_tptp(&ranked_text).unwrap();
    let bounded = VerificationLimits {
        max_comparison_steps: 64,
        max_rewrite_states: 1,
        ..limits
    };
    let (strict, report) =
        verify_with_verus_gate(&ranked_problem, &proof, Some("input"), bounded, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 16, "ranked recorded transport");

    let ranked_forged =
        ranked_text.replace("cnf(rewritten,plain,p(a)", "cnf(rewritten,plain,p(f(a))");
    let proof = mrs_tptp::parse_tptp(&ranked_forged).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&ranked_problem, &proof, Some("input"), bounded, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let zero_work = VerificationLimits {
        max_comparison_steps: 0,
        ..limits
    };
    let proof = mrs_tptp::parse_tptp(&ranked_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&ranked_problem, &proof, Some("input"), zero_work, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let disconnected_problem_text = format!(
        "cnf(rule,axiom,f(X)=X). cnf(target,axiom,p({ranked_target})). \
         cnf(neg,negated_conjecture,~p(a)). cnf(extra,axiom,q)."
    );
    let disconnected_problem = mrs_tptp::parse_tptp(&disconnected_problem_text).unwrap();
    let disconnected = format!("{ranked_text}\ncnf(extra,axiom,q,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn multi_parent_ac_steps_elaborate_to_checked_nodes() {
    let cfg = config();
    let limits = VerificationLimits::default();

    let norm_problem = mrs_tptp::parse_tptp(
        "cnf(src,axiom,f(a,b)=g(c,d)). \
         cnf(cf,axiom,f(X,Y)=f(Y,X)). \
         cnf(cg,axiom,g(X,Y)=g(Y,X)). \
         cnf(neg,axiom,g(d,c)!=f(b,a)).",
    )
    .unwrap();
    let norm_text = "cnf(src,axiom,f(a,b)=g(c,d),file('input',src)).
        cnf(cf,axiom,f(X,Y)=f(Y,X),file('input',cf)).
        cnf(cg,axiom,g(X,Y)=g(Y,X),file('input',cg)).
        cnf(neg,axiom,g(d,c)!=f(b,a),file('input',neg)).
        cnf(norm,plain,g(d,c)=f(b,a),inference(ac_normalization,[status(thm)],[src,cf,cg])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[norm,neg])).";
    let norm_proof = mrs_tptp::parse_tptp(norm_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&norm_problem, &norm_proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 8, "two rewrites plus symmetry");

    let forged_norm = norm_text.replace(
        "cnf(norm,plain,g(d,c)=f(b,a)",
        "cnf(norm,plain,g(c,d)=f(b,a)",
    );
    let proof = mrs_tptp::parse_tptp(&forged_norm).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&norm_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let sp_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). cnf(eq,axiom,f(a,X)=d). \
         cnf(target,axiom,p(f(f(a,b),c))). cnf(negp,axiom,~p(f(c,d))).",
    )
    .unwrap();
    let sp_text = "cnf(comm,axiom,f(X,Y)=f(Y,X),file('input',comm)).
        cnf(eq,axiom,f(a,X)=d,file('input',eq)).
        cnf(target,axiom,p(f(f(a,b),c)),file('input',target)).
        cnf(negp,axiom,~p(f(c,d)),file('input',negp)).
        cnf(sp,plain,p(f(c,d)),inference(ac_superposition,[status(thm)],[eq,target,comm])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[sp,negp])).";
    let proof = mrs_tptp::parse_tptp(sp_text).unwrap();
    let (strict, report) = verify_with_verus_gate(&sp_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 7,
        "AC target normalization and replay"
    );

    let forged_sp = sp_text.replace("cnf(sp,plain,p(f(c,d))", "cnf(sp,plain,p(f(d,c))");
    let proof = mrs_tptp::parse_tptp(&forged_sp).unwrap();
    let (strict, report) = verify_with_verus_gate(&sp_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let ranked_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(eq,axiom,f(a,b)=d). \
         cnf(target,axiom,p(f(f(f(f(f(f(f(a,b),c),e),g),h),i),j))). \
         cnf(neg,axiom,~p(f(j,f(i,f(h,f(g,f(e,f(c,d)))))))).",
    )
    .unwrap();
    let ranked_text = "cnf(comm,axiom,f(X,Y)=f(Y,X),file('input',comm)).
        cnf(eq,axiom,f(a,b)=d,file('input',eq)).
        cnf(target,axiom,p(f(f(f(f(f(f(f(a,b),c),e),g),h),i),j)),file('input',target)).
        cnf(neg,axiom,~p(f(j,f(i,f(h,f(g,f(e,f(c,d))))))),file('input',neg)).
        cnf(sp,plain,p(f(j,f(i,f(h,f(g,f(e,f(c,d))))))),inference(ac_superposition,[status(thm)],[eq,target,comm])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[sp,neg])).";
    let proof = mrs_tptp::parse_tptp(ranked_text).unwrap();
    let bounded = VerificationLimits {
        max_rewrite_states: 128,
        ..limits
    };
    let (strict, report) =
        verify_with_verus_gate(&ranked_problem, &proof, Some("input"), bounded, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 12, "ranked deep target variants");

    let ranked_forged = ranked_text.replace(
        "cnf(sp,plain,p(f(j,f(i,f(h,f(g,f(e,f(c,d)))))))",
        "cnf(sp,plain,p(f(j,f(i,f(h,f(g,f(e,f(d,c)))))))",
    );
    let proof = mrs_tptp::parse_tptp(&ranked_forged).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&ranked_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let unused_ranked = ranked_text
        .replace(
            "cnf(eq,axiom,f(a,b)=d",
            "cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)).\n        cnf(eq,axiom,f(a,b)=d",
        )
        .replace("[eq,target,comm]", "[eq,target,comm,assoc]");
    let proof = mrs_tptp::parse_tptp(&unused_ranked).unwrap();
    assert_eq!(
        verify_strict_with_source(&ranked_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&ranked_problem, &proof, Some("input"), limits, &cfg);
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );

    let disconnected_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(eq,axiom,f(a,b)=d). \
         cnf(target,axiom,p(f(f(f(f(f(f(f(a,b),c),e),g),h),i),j))). \
         cnf(neg,axiom,~p(f(j,f(i,f(h,f(g,f(e,f(c,d)))))))). cnf(extra,axiom,q).",
    )
    .unwrap();
    let disconnected = format!("{ranked_text}\ncnf(extra,axiom,q,file('input',extra)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    assert_eq!(
        verify_strict_with_source(&disconnected_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&disconnected_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    let unused_context_problem = mrs_tptp::parse_tptp(
        "cnf(comm,axiom,f(X,Y)=f(Y,X)). \
         cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z))). \
         cnf(eq,axiom,f(a,X)=d). cnf(target,axiom,p(f(f(a,b),c))). \
         cnf(negp,axiom,~p(f(c,d))).",
    )
    .unwrap();
    let unused_context = sp_text
        .replace(
            "cnf(eq,axiom,f(a,X)=d",
            "cnf(assoc,axiom,f(f(X,Y),Z)=f(X,f(Y,Z)),file('input',assoc)).\n        cnf(eq,axiom,f(a,X)=d",
        )
        .replace("[eq,target,comm]", "[eq,target,comm,assoc]");
    let proof = mrs_tptp::parse_tptp(&unused_context).unwrap();
    assert_eq!(
        verify_strict_with_source(&unused_context_problem, &proof, Some("input"), limits),
        KernelVerdict::Certified
    );
    let report = check_tptp_dag(&unused_context_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::RejectedIr, "{report:?}");

    let resolution_problem = mrs_tptp::parse_tptp(
        "cnf(left,axiom,~p(f(a,b))|~q). cnf(right,axiom,p(f(b,a))). \
         cnf(comm,axiom,f(X,Y)=f(Y,X)). cnf(q,axiom,q).",
    )
    .unwrap();
    let resolution_text = "cnf(left,axiom,~p(f(a,b))|~q,file('input',left)).
        cnf(right,axiom,p(f(b,a)),file('input',right)).
        cnf(comm,axiom,f(X,Y)=f(Y,X),file('input',comm)).
        cnf(q,axiom,q,file('input',q)).
        cnf(res,plain,~q,inference(ac_resolution,[status(thm)],[left,right,comm])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[res,q])).";
    let proof = mrs_tptp::parse_tptp(resolution_text).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&resolution_problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(strict, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        report.checked_nodes, 7,
        "AC resolution parent normalization"
    );

    let forged_resolution = resolution_text.replace("cnf(res,plain,~q", "cnf(res,plain,~r");
    let proof = mrs_tptp::parse_tptp(&forged_resolution).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&resolution_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    let forged_context_problem = mrs_tptp::parse_tptp(
        "cnf(left,axiom,~p(f(a,b))|~q). cnf(right,axiom,p(f(b,a))). \
         cnf(comm,axiom,a=b). cnf(q,axiom,q).",
    )
    .unwrap();
    let forged_context =
        resolution_text.replace("cnf(comm,axiom,f(X,Y)=f(Y,X)", "cnf(comm,axiom,a=b");
    let proof = mrs_tptp::parse_tptp(&forged_context).unwrap();
    let (strict, report) =
        verify_with_verus_gate(&forged_context_problem, &proof, Some("input"), limits, &cfg);
    assert_ne!(strict, KernelVerdict::Certified, "{report:?}");
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
}

fn first_input_name(tptp: &str) -> Option<&str> {
    tptp.lines().find_map(|line| {
        let declaration = line
            .trim()
            .strip_prefix("cnf(")
            .or_else(|| line.trim().strip_prefix("fof("))?;
        let (name, rest) = declaration.split_once(',')?;
        let (role, _) = rest.split_once(',')?;
        matches!(role.trim(), "axiom" | "negated_conjecture").then_some(name.trim())
    })
}

fn is_empty_cnf_clause(formula: &mrs_tptp::AnnotatedFormula<'_>) -> bool {
    fn empty_body(formula: &mrs_tptp::CNFFormula<'_>) -> bool {
        match formula {
            mrs_tptp::CNFFormula::Parens(inner) => empty_body(inner),
            mrs_tptp::CNFFormula::Disjunction(literals) => {
                literals.len() == 1
                    && matches!(
                        literals.first(),
                        Some(mrs_tptp::CNFLiteral::Positive(
                            mrs_tptp::CNFAtomicFormula::False
                        ))
                    )
            }
        }
    }

    formula.as_cnf().is_some_and(|cnf| match &cnf.formula {
        mrs_tptp::CNFStatement::Logical(body) => empty_body(body),
    })
}

fn first_cited_parent_range(tptp: &str) -> Option<(usize, usize)> {
    let inference_start = tptp.find("inference(")?;
    let status_close = inference_start + tptp[inference_start..].find(']')?;
    let parents_open = status_close + 1 + tptp[status_close + 1..].find('[')?;
    let first_parent = parents_open + 1;
    let first_parent = first_parent
        + tptp[first_parent..]
            .char_indices()
            .find(|(_, character)| !character.is_whitespace())?
            .0;
    let parent_end = first_parent + tptp[first_parent..].find([',', ']'])?;
    (first_parent < parent_end).then_some((first_parent, parent_end))
}

fn replace_first_cited_parent(tptp: &str, replacement: &str) -> String {
    let (start, end) = first_cited_parent_range(tptp).expect("first inference has a cited parent");
    format!("{}{}{}", &tptp[..start], replacement, &tptp[end..])
}

fn replace_first_inference_rule(tptp: &str, replacement: &str) -> String {
    let rule_start = tptp
        .find("inference(")
        .map(|start| start + "inference(".len())
        .expect("proof has an inference");
    let rule_end = rule_start
        + tptp[rule_start..]
            .find([',', ')'])
            .expect("inference has a rule");
    format!(
        "{}{}{}",
        &tptp[..rule_start],
        replacement,
        &tptp[rule_end..]
    )
}

#[test]
fn archived_prover9_syn343_proof_certifies_in_the_strict_kernel() {
    let problem_text = include_str!("../../../formal/superposition-checker/fixtures/SYN343-1.p");
    let proof_text =
        include_str!("../../../formal/superposition-checker/fixtures/SYN343-1-Prover9-2026-6A.s");
    let actual_sha256 = Sha256::digest(proof_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../formal/superposition-checker/supported-rules.json"
    ))
    .unwrap();
    let archive_case = &manifest["limits"]["supported_dag_fixture_corpus_archived_positive_proofs"]
        ["SYN343-1-Prover9-2026-6A.s"];
    assert_eq!(
        archive_case["fixture_sha256"].as_str(),
        Some(actual_sha256.as_str())
    );
    assert_eq!(
        archive_case["archive_sha256"],
        "a39372f9b113e504401adb071a32940660919e7f0f86ddd1423004e8ae890df9"
    );
    assert_eq!(
        archive_case["fixture_normalization"],
        "remove_trailing_ascii_horizontal_whitespace_per_line"
    );
    assert!(proof_text.contains("% Archive SHA-256 before repository normalization:"));
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let verdict = verify_strict_with_source(
        &problem,
        &proof,
        Some("theBenchmark.p"),
        VerificationLimits::default(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn archived_prover9_puz001_proof_certifies_in_the_strict_kernel() {
    let problem_text = include_str!("../../../formal/superposition-checker/fixtures/PUZ001-1.p");
    let proof_text =
        include_str!("../../../formal/superposition-checker/fixtures/PUZ001-1-Prover9-2026-6A.s");
    let actual_sha256 = Sha256::digest(proof_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../formal/superposition-checker/supported-rules.json"
    ))
    .unwrap();
    let archive_case = &manifest["limits"]["supported_dag_fixture_corpus_archived_positive_proofs"]
        ["PUZ001-1-Prover9-2026-6A.s"];
    assert_eq!(
        archive_case["fixture_sha256"].as_str(),
        Some(actual_sha256.as_str())
    );
    assert_eq!(
        archive_case["archive_sha256"],
        "64ad5924638b8b900b9d4d453d5a9b32fa92891688b7eed5cf5f2b746f964be0"
    );
    assert!(proof_text.contains("% Archive SHA-256 before repository normalization:"));
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let verdict = verify_strict_with_source(
        &problem,
        &proof,
        Some("theBenchmark.p"),
        VerificationLimits::default(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn archived_prover9_puz001_equality_proof_certifies_in_the_strict_kernel() {
    let problem_text = include_str!("../../../formal/superposition-checker/fixtures/PUZ001-2.p");
    let proof_text =
        include_str!("../../../formal/superposition-checker/fixtures/PUZ001-2-Prover9-2026-6A.s");
    let actual_sha256 = Sha256::digest(proof_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../formal/superposition-checker/supported-rules.json"
    ))
    .unwrap();
    let archive_case = &manifest["limits"]["supported_dag_fixture_corpus_archived_positive_proofs"]
        ["PUZ001-2-Prover9-2026-6A.s"];
    assert_eq!(
        archive_case["fixture_sha256"].as_str(),
        Some(actual_sha256.as_str())
    );
    assert_eq!(
        archive_case["archive_sha256"],
        "abfd0d5bfb9139930972d6aac3e391f25db7269841ba3799cb82b22abe2cb3be"
    );
    assert!(proof_text.contains("% Archive SHA-256 before repository normalization:"));
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let verdict = verify_strict_with_source(
        &problem,
        &proof,
        Some("theBenchmark.p"),
        VerificationLimits::default(),
    );
    assert_eq!(verdict, KernelVerdict::Certified);
}

#[test]
fn archived_spass_syn343_proof_fails_closed_on_lowercase_tptp_constants() {
    const MANIFEST: &str = include_str!(
        "../../../formal/superposition-checker/fixtures/archived-unsupported-proofs.tsv"
    );
    const SCREEN: &str = include_str!("../../../formal/superposition-checker/supported-rules.json");

    let problem_text = include_str!("../../../formal/superposition-checker/fixtures/SYN343-1.p");
    let proof_text =
        include_str!("../../../formal/superposition-checker/fixtures/SYN343-1-SPASS-3.9.s");
    let rows = MANIFEST
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>();
    assert_eq!(
        rows.len(),
        2,
        "archived unsupported-proof inventory changed"
    );
    let fields = rows
        .iter()
        .copied()
        .find(|row| row.starts_with("spass-syn343 "))
        .expect("SPASS negative archive is indexed")
        .split_whitespace()
        .collect::<Vec<_>>();
    assert_eq!(fields.len(), 7, "malformed archived proof row");
    assert_eq!(fields[0], "spass-syn343");
    assert_eq!(fields[1], "SYN343-1-SPASS-3.9.s");
    assert_eq!(
        fields[2],
        "https://seetptp.tptp.org/file/TPTPWorld/TSTP/Solutions/SYN/SYN343-1/SPASS---3.9.UNS-Ref.s"
    );
    assert_eq!(
        fields[3],
        "cd59bc9a093e83fb9547716a46a3f90fd6e44c4dae0a345750d6a9f9cbf55d09"
    );
    assert_eq!(fields[4], "5");
    assert_eq!(fields[5], "0");
    assert_eq!(fields[6], "tptp-lowercase-constant-mismatch-fail-closed");

    let actual_sha256 = Sha256::digest(proof_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(actual_sha256, fields[3]);
    assert!(proof_text.contains(
        "% Archive SHA-256 before repository normalization: cd932cd27d76ab28ffcbacbf8ecb0941965e60aef524aeac6e1a4c83f23ce436"
    ));

    let manifest: serde_json::Value = serde_json::from_str(SCREEN).unwrap();
    let screen = &manifest["limits"]["archived_spass_syn343_fail_closed_screen"];
    assert_eq!(manifest["limits"]["archived_unsupported_proof_entries"], 2);
    assert_eq!(screen["problem_file"], "SYN343-1.p");
    assert_eq!(
        screen["problem_sha256"],
        "1a810c7b105d3722330ff49771ed3c01350c048b93b7c1c51b6403222101fcb8"
    );
    assert_eq!(
        screen["archive_sha256"],
        "cd932cd27d76ab28ffcbacbf8ecb0941965e60aef524aeac6e1a4c83f23ce436"
    );
    assert_eq!(
        screen["fixture_sha256"].as_str(),
        Some(actual_sha256.as_str())
    );
    assert_eq!(screen["system"], "SPASS");
    assert_eq!(screen["system_version"], "3.9");
    assert_eq!(screen["proof_metadata_tptp_release"], "8.1.0");
    assert_eq!(screen["checked_nodes"], 5);
    assert_eq!(
        screen["adapter_normalizations"].as_array().unwrap().len(),
        0
    );
    assert!(!screen["strict_kernel_certified"].as_bool().unwrap());
    assert!(!screen["formal_dual_gate_certified"].as_bool().unwrap());

    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let actual_problem_sha256 = Sha256::digest(problem_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(actual_problem_sha256, screen["problem_sha256"]);
    assert_eq!(proof.formulas.len(), 5);
    let first = proof.formulas[0]
        .as_cnf()
        .expect("SPASS archived clause parses as CNF");
    let mrs_tptp::CNFStatement::Logical(body) = &first.formula;
    let body = match body {
        mrs_tptp::CNFFormula::Parens(inner) => inner.as_ref(),
        other => other,
    };
    let mrs_tptp::CNFFormula::Disjunction(literals) = body else {
        panic!("SPASS archived clause must be a disjunction")
    };
    let mrs_tptp::CNFLiteral::Positive(mrs_tptp::CNFAtomicFormula::Plain(_, terms)) = &literals[0]
    else {
        panic!("first SPASS literal must be a positive plain predicate")
    };
    let mrs_tptp::FOFTerm::Function(name, arguments) = &terms[1] else {
        panic!("lowercase TPTP word `u` must parse as a function term")
    };
    assert_eq!(name.as_str(), "u");
    assert!(
        arguments.is_empty(),
        "lowercase `u` is parsed as a constant"
    );
    let strict = verify_strict_with_source(
        &problem,
        &proof,
        Some("SYN343-1.p"),
        VerificationLimits::default(),
    );
    assert!(
        matches!(&strict, KernelVerdict::Rejected(reason) if reason.contains("anonymous provenance")),
        "the raw TPTP proof must not treat lowercase constants as variables: {strict:?}"
    );

    let cfg = VerusConfig::new(
        "unused-checker".into(),
        "0".repeat(64),
        Duration::from_secs(1),
    );
    let report = check_tptp_dag(
        &problem,
        &proof,
        Some("SYN343-1.p"),
        VerificationLimits::default(),
        &cfg,
    );
    assert!(
        matches!(&report.verdict, ShadowVerdict::Unknown(reason) if reason.contains("leaf")),
        "the adapter must reject before invoking Verus: {report:?}"
    );
    assert_eq!(report.artifact_sha256, None);
}

#[test]
fn strict_leaf_role_mapping_accepts_negated_conjectures_but_not_goals() {
    let proof = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p,file('input',a)). \
         cnf(b,axiom,~p,file('input',b)). \
         cnf(bot,plain,$false,inference(resolve,[status(thm)],[a,b])).",
    )
    .unwrap();
    let negated_conjecture =
        mrs_tptp::parse_tptp("cnf(a,negated_conjecture,p). cnf(b,axiom,~p).").unwrap();
    assert_eq!(
        verify_strict_with_source(
            &negated_conjecture,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );

    let conjecture = mrs_tptp::parse_tptp("cnf(a,conjecture,p). cnf(b,axiom,~p).").unwrap();
    assert_ne!(
        verify_strict_with_source(
            &conjecture,
            &proof,
            Some("input"),
            VerificationLimits::default(),
        ),
        KernelVerdict::Certified
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn archived_step_and_real_tptp_dags_traverse_compiled_checker() {
    let cfg = config();
    let archived_context = include_str!(
        "../../../formal/superposition-checker/fixtures/SWV406+1-c502-proof-context.p"
    );
    let archived_context_sha256 = Sha256::digest(archived_context.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(
        archived_context_sha256, "5710ac765546ac4f889430dc4fe9bbfdf0cb15cc24e3340e38ce4420959baaf4",
        "archived c502 context fixture changed"
    );
    let support_manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../formal/superposition-checker/supported-rules.json"
    ))
    .unwrap();
    let limits = &support_manifest["limits"];
    assert_eq!(
        limits["archived_c502_context_fixture_sha256"].as_str(),
        Some(archived_context_sha256.as_str())
    );
    assert_eq!(
        limits["archived_c502_context_source_sha256"].as_str(),
        Some("5a8ea239cc6ef13d630bdfdfaa319c48b10785fad58e0238178ce5675646e822")
    );
    let parsed_context = mrs_tptp::parse_tptp(archived_context).unwrap();
    assert_eq!(parsed_context.formulas.len(), 9);
    let context_names: Vec<_> = parsed_context
        .formulas
        .iter()
        .map(|formula| formula.name())
        .collect();
    assert_eq!(
        context_names,
        [
            "c24", "c36", "c25", "c37", "c26", "c38", "c27", "c39", "c502"
        ]
    );
    let archived_report = check_tptp_step(archived_context, "c27", "c39", "c502", &cfg);
    assert_eq!(
        archived_report.verdict,
        ShadowVerdict::AcceptedStepIr,
        "{archived_report:?}"
    );
    assert!(!archived_report.production_certification);
    let forged_context = archived_context.replace(
        "X2 = X5 | remove_slb(remove_slb",
        "X2 = bogus | remove_slb(remove_slb",
    );
    assert!(matches!(
        check_tptp_step(&forged_context, "c27", "c39", "c502", &cfg).verdict,
        ShadowVerdict::Unknown(_)
    ));

    let fixture =
        include_str!("../../../formal/superposition-checker/fixtures/SWV406+1-c502-clauses.p");
    let report = check_tptp_step(fixture, "c27", "c39", "c502_candidate", &cfg);
    assert_eq!(report.verdict, ShadowVerdict::AcceptedStepIr, "{report:?}");
    assert!(!report.production_certification);
    let forged = fixture.replace("X2 = X5", "X2 = bogus");
    assert!(matches!(
        check_tptp_step(&forged, "c27", "c39", "c502_candidate", &cfg).verdict,
        ShadowVerdict::Unknown(_)
    ));

    let problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p|q). cnf(b,axiom,~p). cnf(c,axiom,~q).").unwrap();
    let text = "cnf(a,axiom,p|q,file('input',a)). cnf(b,axiom,~p,file('input',b)).
        cnf(c,axiom,~q,file('input',c)).
        cnf(d,plain,q,inference(resolution,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,c])).";
    let proof = mrs_tptp::parse_tptp(text).unwrap();
    let (kernel, shadow) = verify_with_shadow(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(shadow.verdict, ShadowVerdict::CertifiedDagIr, "{shadow:?}");
    assert_eq!(shadow.checked_nodes, 5);
    let repeated = verify_with_shadow(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    )
    .1;
    assert_eq!(shadow.request_sha256, repeated.request_sha256);
    assert_eq!(shadow.artifact_sha256, repeated.artifact_sha256);
    let permutation_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(a)|q(a)). cnf(notp,axiom,~p(a)). cnf(notq,axiom,~q(a)).",
    )
    .unwrap();
    let permutation_proof = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(a)|q(a),file('input',a)). \
         cnf(notp,axiom,~p(a),file('input',notp)). \
         cnf(notq,axiom,~q(a),file('input',notq)). \
         cnf(copy,plain,q(a)|p(a),inference(copy,[status(thm)],[a])). \
         cnf(resolved,plain,q(a),inference(resolution,[status(thm)],[copy,notp])). \
         cnf(bot,plain,$false,inference(resolution,[status(thm)],[resolved,notq])).",
    )
    .unwrap();
    let (permutation_kernel, permutation_report) = verify_with_shadow(
        &permutation_problem,
        &permutation_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(permutation_kernel, KernelVerdict::Certified);
    assert_eq!(
        permutation_report.verdict,
        ShadowVerdict::CertifiedDagIr,
        "{permutation_report:?}"
    );
    assert_eq!(permutation_report.checked_nodes, 6);
    let alpha_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(X)|q(Y)). cnf(notp,axiom,~p(a)). cnf(notq,axiom,~q(a)).",
    )
    .unwrap();
    let alpha_proof = mrs_tptp::parse_tptp(
        "cnf(a,axiom,q(U)|p(V),file('input',a)). \
         cnf(notp,axiom,~p(a),file('input',notp)). \
         cnf(notq,axiom,~q(a),file('input',notq)). \
         cnf(resolved,plain,q(W),inference(resolution,[status(thm)],[a,notp])). \
         cnf(bot,plain,$false,inference(resolution,[status(thm)],[resolved,notq])).",
    )
    .unwrap();
    let (alpha_kernel, alpha_report) = verify_with_shadow(
        &alpha_problem,
        &alpha_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(alpha_kernel, KernelVerdict::Certified);
    assert_eq!(
        alpha_report.verdict,
        ShadowVerdict::CertifiedDagIr,
        "{alpha_report:?}"
    );
    assert_eq!(alpha_report.checked_nodes, 7);
    // A complete proof where the superposition conclusion is essential, then
    // exact-atom resolution closes the refutation. No derived clause is an input.
    let sp_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,f(a)=b). cnf(t,axiom,p(f(a))). cnf(n,axiom,~p(b)).")
            .unwrap();
    let sp_text = "cnf(a,axiom,f(a)=b,file('input',a)).
        cnf(t,axiom,p(f(a)),file('input',t)). cnf(n,axiom,~p(b),file('input',n)).
        cnf(s,plain,p(b),inference(superposition,[status(thm)],[a,t])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,n])).";
    let sp_proof = mrs_tptp::parse_tptp(sp_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &sp_problem,
        &sp_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(
        verify_with_verus_gate(
            &sp_problem,
            &sp_proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg
        )
        .0,
        KernelVerdict::Certified
    );
    for altered in [
        sp_text.replace("[s,n]", "[t,n]"),
        sp_text.replace("plain,p(b)", "plain,p(a)"),
        sp_text.replace("[a,t]", "[inference(copy,[status(thm)],[a]),t]"),
    ] {
        let proof = mrs_tptp::parse_tptp(&altered).unwrap();
        let (verdict, _) = verify_with_verus_gate(
            &sp_problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(verdict, KernelVerdict::Certified);
    }
    // Equality and binary-predicate exact pivots use the same proved rule.
    for (atom, negative) in [
        ("a=b", "a!=b"),
        ("p(a,b)", "~p(a,b)"),
        ("p(X,X)", "~p(X,X)"),
    ] {
        let ptext = format!("cnf(a,axiom,{atom}). cnf(b,axiom,{negative}).");
        let qtext = format!(
            "cnf(a,axiom,{atom},file('input',a)). cnf(b,axiom,{negative},file('input',b)).
            cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b]))."
        );
        let (p, q) = (
            mrs_tptp::parse_tptp(&ptext).unwrap(),
            mrs_tptp::parse_tptp(&qtext).unwrap(),
        );
        let (_, report) =
            verify_with_shadow(&p, &q, Some("input"), VerificationLimits::default(), &cfg);
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    }
    for mutation in [
        text.replace("[d,c]", "[a,c]"),
        text.replace("[d,c]", "[bot,c]"),
        text.replace("plain,q,inference", "plain,p,inference"),
        text.replace("resolution", "untrusted_rule"),
    ] {
        let proof = mrs_tptp::parse_tptp(&mutation).unwrap();
        let (_, report) = verify_with_shadow(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    }
    let disconnected = format!("{text} cnf(extra,axiom,p|q,file('input',a)).");
    let proof = mrs_tptp::parse_tptp(&disconnected).unwrap();
    let (_, report) = verify_with_shadow(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr);

    // First-order resolution with variable unification across standardized parents:
    // a: p(X) | q(X)
    // b: ~p(a)
    // c: ~q(a)
    // r1: q(a) by resolution([a, b])
    // bot: $false by resolution([r1, c])
    let fo_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(X)|q(X)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).")
            .unwrap();
    let fo_text = "cnf(a,axiom,p(X)|q(X),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let fo_proof = mrs_tptp::parse_tptp(fo_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &fo_problem,
        &fo_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Equality resolution (reflexivity resolution) on a negative equality literal:
    // a: X != a | p(X)
    // b: ~p(a)
    // r1: p(a) by equality_resolution([a])
    // bot: $false by resolution([r1, b])
    let eq_problem = mrs_tptp::parse_tptp("cnf(a,axiom,X!=a|p(X)). cnf(b,axiom,~p(a)).").unwrap();
    let eq_text = "cnf(a,axiom,X!=a|p(X),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(r1,plain,p(a),inference(equality_resolution,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,b])).";
    let eq_proof = mrs_tptp::parse_tptp(eq_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &eq_problem,
        &eq_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    // Clause factoring on same-polarity literals under a unifier:
    // a: p(X) | p(a) | q(X)
    // b: ~p(a)
    // c: ~q(a)
    // f1: p(a) | q(a) by factoring([a])
    // r1: q(a) by resolution([f1, b])
    // bot: $false by resolution([r1, c])
    let fact_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(X)|p(a)|q(X)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).",
    )
    .unwrap();
    let fact_text = "cnf(a,axiom,p(X)|p(a)|q(X),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(f1,plain,p(a)|q(a),inference(factoring,[status(thm)],[a])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[f1,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let fact_proof = mrs_tptp::parse_tptp(fact_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &fact_problem,
        &fact_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Equality factoring on positive equality literals under a unifier:
    // a: f(X) = a | f(b) = c | p(X)
    // b: ~(f(b) = a)
    // c: a = c
    // d: ~p(b)
    // ef: f(b) = a | ~(a = c) | p(b) by equality_factoring([a])
    // r1: ~(a = c) | p(b) by resolution([ef, b])
    // r2: p(b) by resolution([c, r1])
    // bot: $false by resolution([r2, d])
    let eq_fact_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,f(X)=a|f(b)=c|p(X)). cnf(b,axiom,f(b)!=a). cnf(c,axiom,a=c). cnf(d,axiom,~p(b)).",
    )
    .unwrap();
    let eq_fact_text = "cnf(a,axiom,f(X)=a|f(b)=c|p(X),file('input',a)).
        cnf(b,axiom,f(b)!=a,file('input',b)).
        cnf(c,axiom,a=c,file('input',c)).
        cnf(d,axiom,~p(b),file('input',d)).
        cnf(ef,plain,f(b)=a|a!=c|p(b),inference(equality_factoring,[status(thm)],[a])).
        cnf(r1,plain,a!=c|p(b),inference(resolution,[status(thm)],[ef,b])).
        cnf(r2,plain,p(b),inference(resolution,[status(thm)],[c,r1])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r2,d])).";
    let eq_fact_proof = mrs_tptp::parse_tptp(eq_fact_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &eq_fact_problem,
        &eq_fact_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 8);

    // Subsumption resolution:
    // target (a): ~p(a) | q(a) | r(a)
    // active (b): p(X) | q(X)
    // c: ~q(a)
    // d: ~r(a)
    // sr: q(a) | r(a) by subsumption_resolution([a, b])
    // r1: r(a) by resolution([sr, c])
    // bot: $false by resolution([r1, d])
    let sr_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,~p(a)|q(a)|r(a)). cnf(b,axiom,p(X)|q(X)). cnf(c,axiom,~q(a)). cnf(d,axiom,~r(a)).",
    )
    .unwrap();
    let sr_text = "cnf(a,axiom,~p(a)|q(a)|r(a),file('input',a)).
        cnf(b,axiom,p(X)|q(X),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(d,axiom,~r(a),file('input',d)).
        cnf(sr,plain,q(a)|r(a),inference(subsumption_resolution,[status(thm)],[a,b])).
        cnf(r1,plain,r(a),inference(resolution,[status(thm)],[sr,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,d])).";
    let sr_proof = mrs_tptp::parse_tptp(sr_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &sr_problem,
        &sr_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 7);

    // Paramodulation (bidirectional superposition):
    let pm_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,f(a)=b). cnf(t,axiom,p(f(a))). cnf(n,axiom,~p(b)).")
            .unwrap();
    let pm_text = "cnf(a,axiom,f(a)=b,file('input',a)).
        cnf(t,axiom,p(f(a)),file('input',t)). cnf(n,axiom,~p(b),file('input',n)).
        cnf(s,plain,p(b),inference(paramodulation,[status(thm)],[t,a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,n])).";
    let pm_proof = mrs_tptp::parse_tptp(pm_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &pm_problem,
        &pm_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Demodulation (unit rewriting):
    let dm_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,f(a)=b). cnf(t,axiom,p(f(a))). cnf(n,axiom,~p(b)).")
            .unwrap();
    let dm_text = "cnf(a,axiom,f(a)=b,file('input',a)).
        cnf(t,axiom,p(f(a)),file('input',t)). cnf(n,axiom,~p(b),file('input',n)).
        cnf(s,plain,p(b),inference(demodulation,[status(thm)],[t,a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,n])).";
    let dm_proof = mrs_tptp::parse_tptp(dm_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &dm_problem,
        &dm_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Condensation (factoring):
    let cond_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(X)|q(X)|p(Y)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).",
    )
    .unwrap();
    let cond_text = "cnf(a,axiom,p(X)|q(X)|p(Y),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(f1,plain,p(X)|q(X),inference(condensation,[status(thm)],[a])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[f1,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let cond_proof = mrs_tptp::parse_tptp(cond_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &cond_problem,
        &cond_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Destructive equality resolution (equality resolution on reflexive inequality):
    let ineq_problem = mrs_tptp::parse_tptp("cnf(a,axiom,a!=a|p(a)). cnf(b,axiom,~p(a)).").unwrap();
    let ineq_text = "cnf(a,axiom,a!=a|p(a),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(s,plain,p(a),inference(destructive_equality_resolution,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,b])).";
    let ineq_proof = mrs_tptp::parse_tptp(ineq_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &ineq_problem,
        &ineq_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    // Clause weakening:
    let wk_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(a)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).").unwrap();
    let wk_text = "cnf(a,axiom,p(a),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(w,plain,p(a)|q(a),inference(weaken,[status(thm)],[a])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[w,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let wk_proof = mrs_tptp::parse_tptp(wk_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &wk_problem,
        &wk_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Demodulation:
    let dmod_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(f(a))). cnf(b,axiom,a=b). cnf(c,axiom,~p(f(b))).")
            .unwrap();
    let dmod_text = "cnf(a,axiom,p(f(a)),file('input',a)).
        cnf(b,axiom,a=b,file('input',b)).
        cnf(c,axiom,~p(f(b)),file('input',c)).
        cnf(d,plain,p(f(b)),inference(demodulation,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,c])).";
    let dmod_proof = mrs_tptp::parse_tptp(dmod_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &dmod_problem,
        &dmod_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Instantiation:
    let inst_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(X)|q(X)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).")
            .unwrap();
    let inst_text = "cnf(a,axiom,p(X)|q(X),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(i,plain,p(a)|q(a),inference(instantiate,[status(thm)],[a])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[i,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let inst_proof = mrs_tptp::parse_tptp(inst_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &inst_problem,
        &inst_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Instantiation may rename a universally quantified variable to another
    // variable; the rule is not limited to grounding substitutions.
    let variable_inst_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(X)|q(Z)). cnf(b,axiom,~p(Y)). cnf(c,axiom,~q(Y)).")
            .unwrap();
    let variable_inst_text = "cnf(a,axiom,p(X)|q(Z),file('input',a)).
        cnf(b,axiom,~p(Y),file('input',b)).
        cnf(c,axiom,~q(Y),file('input',c)).
        cnf(i,plain,p(Y)|q(Y),inference(instantiate,[status(thm)],[a])).
        cnf(r1,plain,q(Y),inference(resolution,[status(thm)],[i,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let variable_inst_proof = mrs_tptp::parse_tptp(variable_inst_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &variable_inst_problem,
        &variable_inst_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Condensation:
    let cond_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(X)|q(X)|p(Y)). cnf(b,axiom,~p(a)). cnf(c,axiom,~q(a)).",
    )
    .unwrap();
    let cond_text = "cnf(a,axiom,p(X)|q(X)|p(Y),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(c,axiom,~q(a),file('input',c)).
        cnf(cond,plain,p(X)|q(X),inference(condensation,[status(thm)],[a])).
        cnf(r1,plain,q(a),inference(resolution,[status(thm)],[cond,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let cond_proof = mrs_tptp::parse_tptp(cond_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &cond_problem,
        &cond_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 6);

    // Duplicate literal removal via condensation:
    let dup_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p(a)|p(a)). cnf(b,axiom,~p(a)).").unwrap();
    let dup_text = "cnf(a,axiom,p(a)|p(a),file('input',a)).
        cnf(b,axiom,~p(a),file('input',b)).
        cnf(cond,plain,p(a),inference(condensation,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[cond,b])).";
    let dup_proof = mrs_tptp::parse_tptp(dup_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &dup_problem,
        &dup_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    // Reflexivity:
    let refl_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p(a)). cnf(b,axiom,a!=a|~p(a)).").unwrap();
    let refl_text = "cnf(a,axiom,p(a),file('input',a)).
        cnf(b,axiom,a!=a|~p(a),file('input',b)).
        cnf(r,plain,a=a,inference(reflexivity,[status(thm)],[a])).
        cnf(m1,plain,~p(a),inference(resolution,[status(thm)],[r,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[m1,a])).";
    let refl_proof = mrs_tptp::parse_tptp(refl_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &refl_problem,
        &refl_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Transitivity:
    let trans_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,a=b). cnf(b,axiom,b=c). cnf(c,axiom,a!=c).").unwrap();
    let trans_text = "cnf(a,axiom,a=b,file('input',a)).
        cnf(b,axiom,b=c,file('input',b)).
        cnf(c,axiom,a!=c,file('input',c)).
        cnf(t,plain,a=c,inference(transitivity,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[t,c])).";
    let trans_proof = mrs_tptp::parse_tptp(trans_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &trans_problem,
        &trans_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Symmetry:
    let symm_problem = mrs_tptp::parse_tptp("cnf(a,axiom,a=b). cnf(b,axiom,b!=a).").unwrap();
    let symm_text = "cnf(a,axiom,a=b,file('input',a)).
        cnf(b,axiom,b!=a,file('input',b)).
        cnf(s,plain,b=a,inference(symmetry,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[s,b])).";
    let symm_proof = mrs_tptp::parse_tptp(symm_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &symm_problem,
        &symm_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    // Multi-literal clause symmetry:
    let multi_symm_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(c)|a=b). cnf(b,axiom,~p(c)). cnf(c,axiom,b!=a).")
            .unwrap();
    let multi_symm_text = "cnf(a,axiom,p(c)|a=b,file('input',a)).
        cnf(b,axiom,~p(c),file('input',b)).
        cnf(c,axiom,b!=a,file('input',c)).
        cnf(s,plain,p(c)|b=a,inference(symmetry,[status(thm)],[a])).
        cnf(r1,plain,b=a,inference(resolution,[status(thm)],[s,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let multi_symm_proof = mrs_tptp::parse_tptp(multi_symm_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &multi_symm_problem,
        &multi_symm_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // Multi-literal clause congruence:
    let multi_cong_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(c)|a=b). cnf(b,axiom,~p(c)). cnf(c,axiom,f(a)!=f(b)).")
            .unwrap();
    let multi_cong_text = "cnf(a,axiom,p(c)|a=b,file('input',a)).
        cnf(b,axiom,~p(c),file('input',b)).
        cnf(c,axiom,f(a)!=f(b),file('input',c)).
        cnf(cg,plain,p(c)|f(a)=f(b),inference(congruence,[status(thm)],[a])).
        cnf(r1,plain,f(a)=f(b),inference(resolution,[status(thm)],[cg,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,c])).";
    let multi_cong_proof = mrs_tptp::parse_tptp(multi_cong_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &multi_cong_problem,
        &multi_cong_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    let rename_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p(X)). cnf(b,axiom,~p(Y)).").unwrap();
    let rename_text = "cnf(a,axiom,p(X),file('input',a)).
        cnf(b,axiom,~p(Y),file('input',b)).
        cnf(r,plain,p(Z),inference(copy,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r,b])).";
    let rename_proof = mrs_tptp::parse_tptp(rename_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &rename_problem,
        &rename_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    // Disjunctive syllogism via resolution:
    let ds_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p|q). cnf(b,axiom,~p). cnf(c,axiom,~q).").unwrap();
    let ds_text = "cnf(a,axiom,p|q,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(c,axiom,~q,file('input',c)).
        cnf(d,plain,q,inference(disjunctive_syllogism,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,c])).";
    let ds_proof = mrs_tptp::parse_tptp(ds_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &ds_problem,
        &ds_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Excluded middle:
    let em_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
    let em_text = "cnf(a,axiom,p,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(em,plain,p|~p,inference(excluded_middle,[status(thm)],[a])).
        cnf(m1,plain,~p,inference(resolution,[status(thm)],[em,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,m1])).";
    let em_proof = mrs_tptp::parse_tptp(em_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &em_problem,
        &em_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Tautology alias:
    let tau_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
    let tau_text = "cnf(a,axiom,p,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(tau,plain,p|~p,inference(tautology,[status(thm)],[a])).
        cnf(m1,plain,~p,inference(resolution,[status(thm)],[tau,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,m1])).";
    let tau_proof = mrs_tptp::parse_tptp(tau_text).unwrap();
    let (_, report) = verify_with_shadow(
        &tau_problem,
        &tau_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // Resolve and consequence aliases:
    let res_alias_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p|q). cnf(b,axiom,~p). cnf(c,axiom,~q).").unwrap();
    let res_alias_text = "cnf(a,axiom,p|q,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(c,axiom,~q,file('input',c)).
        cnf(d,plain,q,inference(resolve,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(consequence,[status(thm)],[d,c])).";
    let res_alias_proof = mrs_tptp::parse_tptp(res_alias_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &res_alias_problem,
        &res_alias_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 5);

    // Congruence:
    let cong_problem = mrs_tptp::parse_tptp("cnf(a,axiom,a=b). cnf(b,axiom,f(a)!=f(b)).").unwrap();
    let cong_text = "cnf(a,axiom,a=b,file('input',a)).
        cnf(b,axiom,f(a)!=f(b),file('input',b)).
        cnf(c,plain,f(a)=f(b),inference(congruence,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b])).";
    let cong_proof = mrs_tptp::parse_tptp(cong_text).unwrap();
    let (kernel, report) = verify_with_shadow(
        &cong_problem,
        &cong_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert_eq!(report.checked_nodes, 4);

    let mut bad = cfg.clone();
    bad.expected_sha256 = "0".repeat(64);
    assert!(matches!(
        check_tptp_step(fixture, "c27", "c39", "c502_candidate", &bad).verdict,
        ShadowVerdict::Unknown(_)
    ));
}

#[test]
fn archived_swv406_leo_iii_thf_proof_fails_closed_before_lowering() {
    const MANIFEST: &str = include_str!(
        "../../../formal/superposition-checker/fixtures/archived-unsupported-proofs.tsv"
    );
    let rows = MANIFEST
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>();
    assert_eq!(
        rows.len(),
        2,
        "archived unsupported-proof inventory changed"
    );
    let row = rows
        .iter()
        .copied()
        .find(|row| row.starts_with("swv406-leo-iii "))
        .expect("archived Leo-III negative proof is indexed");
    let fields = row.split_whitespace().collect::<Vec<_>>();
    assert_eq!(fields.len(), 7, "malformed archived proof row");
    let [
        id,
        proof_file,
        source_url,
        expected_sha256,
        expected_formulas,
        expected_types,
        outcome,
    ] = fields.as_slice()
    else {
        unreachable!("field count checked above")
    };
    assert_eq!(*id, "swv406-leo-iii");
    assert!(source_url.starts_with("https://seetptp.tptp.org/"));
    assert_eq!(*outcome, "type-declaration-fail-closed");

    let path = std::path::Path::new(proof_file);
    assert_eq!(path.components().count(), 1, "unsafe archive fixture path");
    let fixture_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../formal/superposition-checker/fixtures");
    let proof_text = std::fs::read_to_string(fixture_dir.join(path)).unwrap();
    let actual_sha256 = Sha256::digest(proof_text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    assert_eq!(actual_sha256, *expected_sha256, "{id} source drifted");

    let proof = mrs_tptp::parse_tptp(&proof_text)
        .unwrap_or_else(|error| panic!("{id} archived proof did not parse: {error}"));
    assert_eq!(
        proof.formulas.len(),
        expected_formulas.parse::<usize>().unwrap()
    );
    assert_eq!(
        proof
            .formulas
            .iter()
            .filter(|formula| formula.role().is_type_declaration())
            .count(),
        expected_types.parse::<usize>().unwrap()
    );

    // The full independent THF proof is deliberately rejected at the explicit
    // typed-syntax boundary, before any input-leaf or inference lowering.
    let empty_problem = mrs_tptp::parse_tptp("").unwrap();
    let cfg = VerusConfig::new(
        "unused-checker".into(),
        "0".repeat(64),
        Duration::from_secs(1),
    );
    let report = check_tptp_dag(
        &empty_problem,
        &proof,
        None,
        VerificationLimits::default(),
        &cfg,
    );
    assert!(
        matches!(&report.verdict, ShadowVerdict::Unknown(reason)
            if reason.contains("type declarations in proofs are unsupported")),
        "{id}: {report:?}"
    );
    assert_eq!(
        report.artifact_sha256, None,
        "{id} must fail before runtime"
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn supported_dag_fixture_corpus_certifies_with_both_checkers() {
    const CORPUS: &str =
        include_str!("../../../formal/superposition-checker/fixtures/supported-dag-corpus.tsv");

    let cfg = config();
    let fixture_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../formal/superposition-checker/fixtures");
    let assert_mutation_rejected =
        |name: &str, problem_text: &str, proof_text: &str, source: Option<&str>| {
            let problem = mrs_tptp::parse_tptp(problem_text)
                .unwrap_or_else(|error| panic!("{name} mutated problem did not parse: {error}"));
            let proof = mrs_tptp::parse_tptp(proof_text)
                .unwrap_or_else(|error| panic!("{name} mutated proof did not parse: {error}"));
            let (verdict, report) = verify_with_verus_gate(
                &problem,
                &proof,
                source,
                VerificationLimits::default(),
                &cfg,
            );
            assert_ne!(
                verdict,
                KernelVerdict::Certified,
                "{name} mutation must not certify: {report:?}"
            );
            assert_ne!(
                report.verdict,
                ShadowVerdict::CertifiedDagIr,
                "{name} mutation must not pass the Verus DAG gate: {report:?}"
            );
        };
    let load_fixture = |name: &str| {
        let path = std::path::Path::new(name);
        assert_eq!(path.components().count(), 1, "unsafe corpus path: {name}");
        std::fs::read_to_string(fixture_dir.join(path))
            .unwrap_or_else(|error| panic!("failed to read corpus fixture {name}: {error}"))
    };

    let corpus_manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../formal/superposition-checker/supported-rules.json"
    ))
    .expect("supported-rules manifest should be valid JSON");
    let mut cases = 0;
    let mut hand_authored_cases = 0;
    let mut synthetic_generated_cases = 0;
    let mut tptp_generated_cases = 0;
    let mut archived_positive_cases = 0;
    for (line_number, line) in CORPUS.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields = line.split_whitespace().collect::<Vec<_>>();
        assert_eq!(fields.len(), 6, "malformed corpus row {}", line_number + 1);
        let [
            name,
            origin,
            problem_file,
            proof_file,
            source,
            expected_nodes,
        ] = fields.as_slice()
        else {
            unreachable!("field count checked above")
        };
        match *origin {
            "hand-authored" => hand_authored_cases += 1,
            "mrs-generated-synthetic-0.3.0" => synthetic_generated_cases += 1,
            "mrs-generated-tptp-v10.0.0" => tptp_generated_cases += 1,
            "tptp-archive-prover9-2026-6a" => archived_positive_cases += 1,
            other => panic!("{name} has unrecognized corpus origin {other:?}"),
        }
        let problem_text = load_fixture(problem_file);
        let proof_text = load_fixture(proof_file);
        if *name == "multi-step-demodulation" {
            let demod_case =
                &corpus_manifest["limits"]["supported_dag_fixture_corpus_multi_step_demodulation"];
            assert_eq!(demod_case["problem_file"], *problem_file);
            assert_eq!(
                demod_case["problem_sha256"],
                sha256_hex(problem_text.as_bytes())
            );
            assert_eq!(demod_case["proof_file"], *proof_file);
            assert_eq!(
                demod_case["proof_sha256"],
                sha256_hex(proof_text.as_bytes())
            );
            assert_eq!(demod_case["demodulation_steps"], 2);
            assert_eq!(demod_case["checked_nodes"], 7);
        }
        if *origin == "mrs-generated-tptp-v10.0.0" {
            let tptp_case = &corpus_manifest["limits"]["supported_dag_fixture_corpus_real_tptp_problems"]
                [*problem_file];
            let expected_sha256 = tptp_case["sha256"]
                .as_str()
                .expect("manifest should pin each generated TPTP problem hash");
            let actual_sha256 = Sha256::digest(problem_text.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            assert_eq!(
                actual_sha256, expected_sha256,
                "{name} problem source drifted"
            );
            let expected_proof_sha256 = tptp_case["proof_sha256"]
                .as_str()
                .expect("manifest should pin each generated TPTP proof hash");
            let actual_proof_sha256 = Sha256::digest(proof_text.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            assert_eq!(
                actual_proof_sha256, expected_proof_sha256,
                "{name} generated proof source drifted"
            );
            assert_eq!(tptp_case["tptp_release"], "10.0.0", "{name}");
            assert_eq!(
                tptp_case["checked_nodes"],
                expected_nodes.parse::<usize>().unwrap(),
                "{name} node-count manifest drifted"
            );
        } else if *origin == "tptp-archive-prover9-2026-6a" {
            let archive_case = &corpus_manifest["limits"]["supported_dag_fixture_corpus_archived_positive_proofs"]
                [*proof_file];
            let (expected_archive_sha256, expected_proof_url) = match *proof_file {
                "SYN343-1-Prover9-2026-6A.s" => (
                    "a39372f9b113e504401adb071a32940660919e7f0f86ddd1423004e8ae890df9",
                    "https://seetptp.tptp.org/file/TPTPWorld/TSTP/Solutions/SYN/SYN343-1/Prover9---2026-6A.UNS-CRf.s",
                ),
                "SYN052-1-Prover9-2026-6A.s" => (
                    "39ac7bfda61201f47924cf9a6e800df9ff8dcb0f7f7eb59334eff5a386389a86",
                    "https://seetptp.tptp.org/file/TPTPWorld/TSTP/Solutions/SYN/SYN052-1/Prover9---2026-6A.UNS-CRf.s",
                ),
                "PUZ001-1-Prover9-2026-6A.s" => (
                    "64ad5924638b8b900b9d4d453d5a9b32fa92891688b7eed5cf5f2b746f964be0",
                    "https://seetptp.tptp.org/file/TPTPWorld/TSTP/Solutions/PUZ/PUZ001-1/Prover9---2026-6A.UNS-CRf.s",
                ),
                "PUZ001-2-Prover9-2026-6A.s" => (
                    "abfd0d5bfb9139930972d6aac3e391f25db7269841ba3799cb82b22abe2cb3be",
                    "https://seetptp.tptp.org/file/TPTPWorld/TSTP/Solutions/PUZ/PUZ001-2/Prover9---2026-6A.UNS-CRf.s",
                ),
                other => panic!("{name} has no pinned archive source for {other}"),
            };
            let expected_normalizations: &[&str] = match *proof_file {
                "SYN343-1-Prover9-2026-6A.s" => &[
                    "input_clause_alpha_literal_permutation",
                    "clausify_clause_permutation",
                ],
                "SYN052-1-Prover9-2026-6A.s" => &[
                    "input_clause_alpha_literal_permutation",
                    "clausify_clause_permutation",
                    "copy_clause_condensation",
                ],
                "PUZ001-1-Prover9-2026-6A.s" => &[
                    "input_clause_alpha_literal_permutation",
                    "clausify_clause_permutation",
                    "resolution_resolvent_literal_permutation",
                ],
                "PUZ001-2-Prover9-2026-6A.s" => &[
                    "input_clause_alpha_literal_permutation",
                    "clausify_clause_permutation",
                    "copy_equality_symmetry",
                    "paramod_alias_to_superposition",
                    "resolution_resolvent_literal_permutation",
                ],
                _ => unreachable!("archive file was validated above"),
            };
            let actual_problem_sha256 = Sha256::digest(problem_text.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            let actual_proof_sha256 = Sha256::digest(proof_text.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            assert_eq!(archive_case["problem_file"], *problem_file, "{name}");
            assert_eq!(
                archive_case["problem_sha256"], actual_problem_sha256,
                "{name}"
            );
            assert_eq!(
                archive_case["fixture_sha256"], actual_proof_sha256,
                "{name}"
            );
            assert_eq!(
                archive_case["archive_sha256"], expected_archive_sha256,
                "{name} raw archive hash drifted"
            );
            assert_eq!(
                archive_case["fixture_normalization"],
                "remove_trailing_ascii_horizontal_whitespace_per_line",
                "{name} fixture normalization drifted"
            );
            let adapter_normalizations = archive_case["adapter_normalizations"]
                .as_array()
                .unwrap()
                .iter()
                .map(|normalization| normalization.as_str().unwrap())
                .collect::<Vec<_>>();
            assert_eq!(adapter_normalizations.as_slice(), expected_normalizations);
            assert_eq!(archive_case["system"], "Prover9", "{name}");
            assert_eq!(archive_case["system_version"], "2026-6A", "{name}");
            assert_eq!(
                archive_case["proof_metadata_tptp_release"], "9.3.1",
                "{name}"
            );
            assert_eq!(
                archive_case["problem_fixture_tptp_release"], "10.0.0",
                "{name}"
            );
            assert_eq!(
                archive_case["checked_nodes"],
                expected_nodes.parse::<usize>().unwrap(),
                "{name} node-count manifest drifted"
            );
            assert_eq!(
                archive_case["proof_url"], expected_proof_url,
                "{name} archive provenance drifted"
            );
        }
        let problem = mrs_tptp::parse_tptp(&problem_text)
            .unwrap_or_else(|error| panic!("{name} problem did not parse: {error}"));
        let proof = mrs_tptp::parse_tptp(&proof_text)
            .unwrap_or_else(|error| panic!("{name} proof did not parse: {error}"));
        let expected_nodes = expected_nodes
            .parse::<usize>()
            .unwrap_or_else(|error| panic!("{name} has invalid node count: {error}"));
        let source = (*source != "-").then_some(*source);
        let (verdict, report) = verify_with_verus_gate(
            &problem,
            &proof,
            source,
            VerificationLimits::default(),
            &cfg,
        );
        assert_eq!(verdict, KernelVerdict::Certified, "{name}: {report:?}");
        assert_eq!(
            report.verdict,
            ShadowVerdict::CertifiedDagIr,
            "{name}: {report:?}"
        );
        assert_eq!(report.checked_nodes, expected_nodes, "{name}: {report:?}");
        assert!(!report.production_certification);
        let support_manifest = report
            .support_manifest
            .as_ref()
            .unwrap_or_else(|| panic!("{name} report omitted support manifest: {report:?}"));
        assert_eq!(support_manifest["schema_version"], 1, "{name}: {report:?}");
        assert_eq!(
            support_manifest["checker_status"], "verified_decoded_ir_not_end_to_end_tptp",
            "{name}: {report:?}"
        );
        assert_eq!(
            report.support_manifest_sha256.as_deref().map(str::len),
            Some(64),
            "{name}: {report:?}"
        );
        assert_eq!(
            report.build_evidence_sha256.as_deref().map(str::len),
            Some(64),
            "{name}: {report:?}"
        );
        let serialized_report = serde_json::to_value(&report).unwrap();
        assert_eq!(
            serialized_report["support_manifest"]["checker_status"],
            "verified_decoded_ir_not_end_to_end_tptp"
        );
        assert_eq!(support_manifest["semantic_carrier"]["domain"], "ISet<D>");
        assert_eq!(
            support_manifest["semantic_carrier"]["countably_infinite_domains"],
            true
        );
        assert_eq!(
            support_manifest["semantic_carrier"]["arbitrary_carrier_types"],
            true
        );
        assert_eq!(
            support_manifest["semantic_carrier"]["standard_fol_all_models_transport_verified"],
            false
        );
        assert_eq!(
            support_manifest["semantic_carrier"]["generic_local_replay_and_dag_soundness"],
            true
        );
        assert_eq!(
            support_manifest["semantic_carrier"]["requires_countable_model_transport"],
            false
        );
        assert_eq!(
            support_manifest["standalone_guarantees"][0]["dag_dispatch"],
            true
        );
        assert_eq!(
            support_manifest["standalone_guarantees"][0]["wire_dispatch"],
            true
        );
        assert_eq!(
            support_manifest["standalone_guarantees"][0]["wire_kind_tag"],
            19
        );

        let empty_roots = proof
            .formulas
            .iter()
            .filter(|formula| {
                formula.role() == mrs_tptp::FormulaRole::Plain && is_empty_cnf_clause(formula)
            })
            .count();
        assert_eq!(
            empty_roots, 1,
            "{name} must have exactly one empty-clause root"
        );
        assert_eq!(
            proof_text.matches("$false").count(),
            1,
            "{name} must have a unique textual empty-clause token for mutation"
        );
        let forged_root_text = proof_text.replacen("$false", "p", 1);
        let forged_root = mrs_tptp::parse_tptp(&forged_root_text)
            .unwrap_or_else(|error| panic!("{name} forged root did not parse: {error}"));
        let (forged_verdict, forged_report) = verify_with_verus_gate(
            &problem,
            &forged_root,
            source,
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(
            forged_verdict,
            KernelVerdict::Certified,
            "{name} forged root: {forged_report:?}"
        );
        assert_ne!(
            forged_report.verdict,
            ShadowVerdict::CertifiedDagIr,
            "{name} forged root: {forged_report:?}"
        );

        let unsupported_rule_proof =
            replace_first_inference_rule(&proof_text, "unsupported_formal_corpus_rule");
        assert_mutation_rejected(
            &format!("{name} unsupported rule"),
            &problem_text,
            &unsupported_rule_proof,
            source,
        );

        let (parent_start, parent_end) = first_cited_parent_range(&proof_text)
            .unwrap_or_else(|| panic!("{name} has no cited inference parent"));
        let original_parent = &proof_text[parent_start..parent_end];
        let wrong_parent = proof_text
            .lines()
            .filter_map(first_input_name)
            .find(|candidate| *candidate != original_parent)
            .unwrap_or_else(|| panic!("{name} has no alternate input parent"));
        let wrong_parent_proof = replace_first_cited_parent(&proof_text, wrong_parent);
        assert_mutation_rejected(
            &format!("{name} wrong parent"),
            &problem_text,
            &wrong_parent_proof,
            source,
        );

        let disconnected_problem_line =
            "cnf(mrs_formal_disconnected,axiom,mrs_formal_disconnected_pred).";
        let disconnected_proof_line = format!(
            "cnf(mrs_formal_disconnected,axiom,mrs_formal_disconnected_pred,file('{}',mrs_formal_disconnected)).",
            source.unwrap_or("input")
        );
        assert!(
            !problem_text.contains("mrs_formal_disconnected")
                && !proof_text.contains("mrs_formal_disconnected"),
            "{name} collides with the disconnected-node mutation"
        );
        let disconnected_problem = format!("{problem_text}\n{disconnected_problem_line}\n");
        let first_inference = proof_text
            .find("inference(")
            .unwrap_or_else(|| panic!("{name} has no inference to anchor the inserted input"));
        let insertion = [
            proof_text[..first_inference]
                .rfind("\ncnf(")
                .map(|start| start + 1)
                .or_else(|| proof_text.starts_with("cnf(").then_some(0)),
            proof_text[..first_inference]
                .rfind("\nfof(")
                .map(|start| start + 1)
                .or_else(|| proof_text.starts_with("fof(").then_some(0)),
        ]
        .into_iter()
        .flatten()
        .max()
        .unwrap_or_else(|| panic!("{name} has no annotated formula before its first inference"));
        let disconnected_proof = format!(
            "{}{}\n{}",
            &proof_text[..insertion],
            disconnected_proof_line,
            &proof_text[insertion..]
        );
        assert_mutation_rejected(
            &format!("{name} disconnected input"),
            &disconnected_problem,
            &disconnected_proof,
            source,
        );
        if *name == "multi-step-demodulation" {
            let truncated_chain = proof_text.replacen(
                "cnf(demodulated,plain,p(f(c)),",
                "cnf(demodulated,plain,p(f(b)),",
                1,
            );
            assert_ne!(truncated_chain, proof_text);
            let truncated_problem = mrs_tptp::parse_tptp(&problem_text)
                .expect("multi-step demodulation problem parses");
            let truncated_proof = mrs_tptp::parse_tptp(&truncated_chain)
                .expect("truncated demodulation proof parses");
            let report = check_tptp_dag(
                &truncated_problem,
                &truncated_proof,
                source,
                VerificationLimits::default(),
                &cfg,
            );
            assert_ne!(
                report.verdict,
                ShadowVerdict::CertifiedDagIr,
                "multi-step demodulation mutation skipped a cited rewrite: {report:?}"
            );
        }
        if *name == "archived-prover9-syn052" {
            let forged_contraction =
                proof_text.replacen("cnf(c_6,plain,\n    p,", "cnf(c_6,plain,\n    q,", 1);
            assert_ne!(forged_contraction, proof_text);
            assert_mutation_rejected(
                "archived-prover9-syn052 forged copy contraction",
                &problem_text,
                &forged_contraction,
                source,
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 14, "supported DAG corpus inventory changed");
    assert_eq!(
        hand_authored_cases, 6,
        "hand-authored corpus inventory changed"
    );
    assert_eq!(
        synthetic_generated_cases, 1,
        "synthetic generated corpus inventory changed"
    );
    assert_eq!(
        tptp_generated_cases, 3,
        "TPTP generated corpus inventory changed"
    );
    assert_eq!(
        archived_positive_cases, 4,
        "archived positive inventory changed"
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_entries"],
        cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_hand_authored_cases"],
        hand_authored_cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_synthetic_generated_cases"],
        synthetic_generated_cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_mrs_generated_cases"],
        synthetic_generated_cases + tptp_generated_cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_real_tptp_generated_cases"],
        tptp_generated_cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_archived_positive_cases"],
        archived_positive_cases
    );
    assert_eq!(
        corpus_manifest["limits"]["supported_dag_fixture_corpus_has_external_archived_positive"],
        true
    );
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn tptp_10_type_declaration_roles_fail_closed_in_problem_and_proof() {
    let cfg = config();
    let problem_text = "cnf(a,axiom,p). cnf(b,axiom,~p).";
    let proof_text = "cnf(a,axiom,p,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b])).";
    let problem = mrs_tptp::parse_tptp(problem_text).unwrap();
    let proof = mrs_tptp::parse_tptp(proof_text).unwrap();
    let declarations = [
        "tff(type_decl,type,nat: $tType).",
        "tff(datatype_decl,type-datatype,nat: $tType).",
        "tff(codatatype_decl,type-codatatype,stream: $tType).",
        "tff(datatype_constructor,type-datatype_constructor,s: nat > nat).",
        "tff(codatatype_constructor,type-codatatype_constructor,stream_cons: $i > stream).",
    ];

    for declaration in declarations {
        let typed_proof_text = format!("{proof_text} {declaration}");
        let typed_proof = mrs_tptp::parse_tptp(&typed_proof_text)
            .expect("TPTP 10 type declaration in proof should parse");
        let (verdict, report) = verify_with_verus_gate(
            &problem,
            &typed_proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(
            verdict,
            KernelVerdict::Certified,
            "{declaration}: {report:?}"
        );
        assert!(
            matches!(report.verdict, ShadowVerdict::Unknown(_)),
            "proof-side {declaration} must be unsupported: {report:?}"
        );
        assert!(!report.production_certification);

        let typed_problem_text = format!("{problem_text} {declaration}");
        let typed_problem = mrs_tptp::parse_tptp(&typed_problem_text)
            .expect("TPTP 10 type declaration in problem should parse");
        let (verdict, report) = verify_with_verus_gate(
            &typed_problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(
            verdict,
            KernelVerdict::Certified,
            "{declaration}: {report:?}"
        );
        assert!(
            matches!(report.verdict, ShadowVerdict::Unknown(_)),
            "problem-side {declaration} must be unsupported: {report:?}"
        );
        assert!(!report.production_certification);
    }
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn nested_congruence_refutations_and_deep_mutations() {
    let cfg = config();
    for (parent, left, right) in [
        ("a=b", "h(g(c,f(a)),d)", "h(g(c,f(b)),d)"),
        ("b=a", "h(g(c,f(a)),d)", "h(g(c,f(b)),d)"),
        ("a=b", "h(g(c,f(b)),d)", "h(g(c,f(a)),d)"),
        ("f(X)=g(X)", "h(k(f(X),c))", "h(k(g(X),c))"),
    ] {
        let problem_text = format!("cnf(a,axiom,{parent}). cnf(b,axiom,{left}!={right}).");
        let problem = mrs_tptp::parse_tptp(&problem_text).unwrap();
        for rule in ["congruence", "equality_congruence"] {
            let text = format!(
                "cnf(a,axiom,{parent},file('input',a)).
                 cnf(b,axiom,{left}!={right},file('input',b)).
                 cnf(c,plain,{left}={right},inference({rule},[status(thm)],[a])).
                 cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b]))."
            );
            let proof = mrs_tptp::parse_tptp(&text).unwrap();
            let (kernel, report) = verify_with_verus_gate(
                &problem,
                &proof,
                Some("input"),
                VerificationLimits::default(),
                &cfg,
            );
            assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
            assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
        }
    }

    for right in [
        "h(g(c,f(e)),d)", // Deep replacement not justified by a=b.
        "h(g(c,k(b)),d)", // Deep function symbol mismatch.
        "h(g(e,f(b)),d)", // Inner sibling changed.
        "h(g(c,f(b)),e)", // Outer sibling changed.
        "h(g(b,f(b)),d)", // Two holes require separate replay steps.
    ] {
        let problem_text = format!("cnf(a,axiom,a=b). cnf(b,axiom,h(g(c,f(a)),d)!={right}).");
        let problem = mrs_tptp::parse_tptp(&problem_text).unwrap();
        let text = format!(
            "cnf(a,axiom,a=b,file('input',a)).
             cnf(b,axiom,h(g(c,f(a)),d)!={right},file('input',b)).
             cnf(c,plain,h(g(c,f(a)),d)={right},inference(congruence,[status(thm)],[a])).
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,b]))."
        );
        let proof = mrs_tptp::parse_tptp(&text).unwrap();
        let (kernel, report) = verify_with_verus_gate(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(kernel, KernelVerdict::Certified);
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr);
    }
}

#[test]
fn unsupported_and_missing_checker_never_upgrade_kernel() {
    let problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
    let proof = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p,file('input',a)). cnf(b,axiom,~p,file('input',b)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b])).",
    )
    .unwrap();
    let cfg = VerusConfig::new(
        "/nonexistent/mrs-verus".into(),
        "0".repeat(64),
        Duration::from_millis(100),
    );
    let (kernel, shadow) = verify_with_shadow(
        &problem,
        &proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified);
    assert!(matches!(shadow.verdict, ShadowVerdict::Unknown(_)));
    assert!(matches!(
        verify_with_verus_gate(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg
        )
        .0,
        KernelVerdict::Inconclusive(_)
    ));
}

#[test]
fn unsupported_tptp_constructs_are_not_erased_by_lowering() {
    let cfg = VerusConfig::new(
        "/nonexistent/mrs-verus".into(),
        "0".repeat(64),
        Duration::from_millis(100),
    );
    for atom in [
        "p(a,b,c)",
        "p($sum(a,b))",
        "p(1)",
        "p(\"object\")",
        "p|$false",
    ] {
        let text = format!("cnf(a,axiom,f(a)=b). cnf(t,axiom,{atom}). cnf(c,plain,p(b)).");
        let report = check_tptp_step(&text, "a", "t", "c", &cfg);
        assert!(matches!(report.verdict, ShadowVerdict::Unknown(_)));
        assert_eq!(
            report.request_sha256, None,
            "must decline before launching decoder"
        );
    }
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn clause_tautology_refutations_and_mutations() {
    let cfg = config();
    for rule in ["tautology", "clause_tautology"] {
        // Complementary pair tautology:
        let tau_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
        let tau_text = format!(
            "cnf(a,axiom,p,file('input',a)).
             cnf(b,axiom,~p,file('input',b)).
             cnf(tau,plain,p|~p,inference({rule},[status(thm)],[a])).
             cnf(m1,plain,~p,inference(resolution,[status(thm)],[tau,b])).
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,m1]))."
        );
        let tau_proof = mrs_tptp::parse_tptp(&tau_text).unwrap();
        let (kernel, report) = verify_with_verus_gate(
            &tau_problem,
            &tau_proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

        // Multi-literal tautology with reflexive equality:
        let eq_problem =
            mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p). cnf(c,axiom,a!=a).").unwrap();
        let eq_text = format!(
            "cnf(a,axiom,p,file('input',a)).
             cnf(b,axiom,~p,file('input',b)).
             cnf(c,axiom,a!=a,file('input',c)).
             cnf(tau,plain,a=a|p,inference({rule},[status(thm)],[a])).
             cnf(res1,plain,p,inference(resolution,[status(thm)],[tau,c])).
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[res1,b]))."
        );
        let eq_proof = mrs_tptp::parse_tptp(&eq_text).unwrap();
        let (kernel, report) = verify_with_verus_gate(
            &eq_problem,
            &eq_proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
        assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    }

    // Fail-closed mutations: non-tautology clauses
    for non_tau in ["p|q", "a=b", "p|p"] {
        let problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
        let text = format!(
            "cnf(a,axiom,p,file('input',a)).
             cnf(b,axiom,~p,file('input',b)).
             cnf(tau,plain,{non_tau},inference(tautology,[status(thm)],[a])).
             cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,b]))."
        );
        let proof = mrs_tptp::parse_tptp(&text).unwrap();
        let (kernel, report) = verify_with_verus_gate(
            &problem,
            &proof,
            Some("input"),
            VerificationLimits::default(),
            &cfg,
        );
        assert_ne!(kernel, KernelVerdict::Certified);
        assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr);
    }
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn multi_step_and_multi_parent_demodulation_refutations() {
    let cfg = config();

    // 1. Multi-step demodulation with single equality parent rewriting 2 positions:
    let multi_step_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,f(a)=b). cnf(t,axiom,p(f(a),f(a))). cnf(n,axiom,~p(b,b)).",
    )
    .unwrap();
    let multi_step_text = "cnf(a,axiom,f(a)=b,file('input',a)).
        cnf(t,axiom,p(f(a),f(a)),file('input',t)).
        cnf(n,axiom,~p(b,b),file('input',n)).
        cnf(d,plain,p(b,b),inference(demodulation,[status(thm)],[t,a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,n])).";
    let multi_step_proof = mrs_tptp::parse_tptp(multi_step_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &multi_step_problem,
        &multi_step_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 2. Multi-parent demodulation with 2 equality parents (3 parents total):
    let multi_parent_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,f(a)=b). cnf(c,axiom,g(c)=d). cnf(t,axiom,p(f(a),g(c))). cnf(n,axiom,~p(b,d)).").unwrap();
    let multi_parent_text = "cnf(a,axiom,f(a)=b,file('input',a)).
        cnf(c,axiom,g(c)=d,file('input',c)).
        cnf(t,axiom,p(f(a),g(c)),file('input',t)).
        cnf(n,axiom,~p(b,d),file('input',n)).
        cnf(d,plain,p(b,d),inference(demodulation,[status(thm)],[t,a,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,n])).";
    let multi_parent_proof = mrs_tptp::parse_tptp(multi_parent_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &multi_parent_problem,
        &multi_parent_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 3. Equality normalization with multiple equality parents:
    let eq_norm_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,a=b). cnf(c,axiom,c=d). cnf(t,axiom,p(a,c)). cnf(n,axiom,~p(b,d)).",
    )
    .unwrap();
    let eq_norm_text = "cnf(a,axiom,a=b,file('input',a)).
        cnf(c,axiom,c=d,file('input',c)).
        cnf(t,axiom,p(a,c),file('input',t)).
        cnf(n,axiom,~p(b,d),file('input',n)).
        cnf(d,plain,p(b,d),inference(equality_normalization,[status(thm)],[t,a,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d,n])).";
    let eq_norm_proof = mrs_tptp::parse_tptp(eq_norm_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &eq_norm_problem,
        &eq_norm_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 4. Equality normalization to empty clause via demodulation + equality resolution:
    let eq_norm_empty_problem =
        mrs_tptp::parse_tptp("cnf(ab,axiom,a=b). cnf(neq,axiom,a!=b).").unwrap();
    let eq_norm_empty_text = "cnf(ab,axiom,a=b,file('input',ab)).
        cnf(neq,axiom,a!=b,file('input',neq)).
        cnf(bot,plain,$false,inference(equality_normalization,[status(thm)],[neq,ab])).";
    let eq_norm_empty_proof = mrs_tptp::parse_tptp(eq_norm_empty_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &eq_norm_empty_problem,
        &eq_norm_empty_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 5. Ex falso and disjunctive syllogism rule aliases routed to resolution:
    let mp_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p|q). cnf(b,axiom,~p). cnf(c,axiom,~q).").unwrap();
    let mp_text = "cnf(a,axiom,p|q,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(c,axiom,~q,file('input',c)).
        cnf(d,plain,q,inference(disjunctive_syllogism,[status(thm)],[a,b])).
        cnf(bot,plain,$false,inference(ex_falso,[status(thm)],[d,c])).";
    let mp_proof = mrs_tptp::parse_tptp(mp_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &mp_problem,
        &mp_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 6. Multi-parent consequence with redundant parent:
    let conseq_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p|q). cnf(b,axiom,~p). cnf(c,axiom,r). cnf(d,axiom,~q|~r).",
    )
    .unwrap();
    let conseq_text = "cnf(a,axiom,p|q,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(c,axiom,r,file('input',c)).
        cnf(d,axiom,~q|~r,file('input',d)).
        cnf(q_clause,plain,q,inference(consequence,[status(thm)],[a,b,c])).
        cnf(d2,plain,~r,inference(resolution,[status(thm)],[q_clause,d])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[d2,c])).";
    let conseq_proof = mrs_tptp::parse_tptp(conseq_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &conseq_problem,
        &conseq_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 7. cnf_transformation via instantiation:
    let cnf_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p(X)). cnf(b,axiom,~p(c)).").unwrap();
    let cnf_text = "cnf(a,axiom,p(X),file('input',a)).
        cnf(b,axiom,~p(c),file('input',b)).
        cnf(c1,plain,p(X),inference(cnf_transformation,[status(thm)],[a])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[c1,b])).";
    let cnf_proof = mrs_tptp::parse_tptp(cnf_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &cnf_problem,
        &cnf_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 8. Multi-literal clause transitivity:
    let multi_trans_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(c)|a=b). cnf(b,axiom,b=d). cnf(c,axiom,~p(c)). cnf(d,axiom,a!=d).",
    )
    .unwrap();
    let multi_trans_text = "cnf(a,axiom,p(c)|a=b,file('input',a)).
        cnf(b,axiom,b=d,file('input',b)).
        cnf(c,axiom,~p(c),file('input',c)).
        cnf(d,axiom,a!=d,file('input',d)).
        cnf(tr,plain,p(c)|a=d,inference(transitivity,[status(thm)],[a,b])).
        cnf(r1,plain,a=d,inference(resolution,[status(thm)],[tr,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[r1,d])).";
    let multi_trans_proof = mrs_tptp::parse_tptp(multi_trans_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &multi_trans_problem,
        &multi_trans_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 9. Multi-parent transitivity chain (3 parents: a=b, b=c, c=d -> a=d):
    let chain_trans_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,a=b). cnf(b,axiom,b=c). cnf(c,axiom,c=d). cnf(d,axiom,a!=d).",
    )
    .unwrap();
    let chain_trans_text = "cnf(a,axiom,a=b,file('input',a)).
        cnf(b,axiom,b=c,file('input',b)).
        cnf(c,axiom,c=d,file('input',c)).
        cnf(d,axiom,a!=d,file('input',d)).
        cnf(tr,plain,a=d,inference(transitivity,[status(thm)],[a,b,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[tr,d])).";
    let chain_trans_proof = mrs_tptp::parse_tptp(chain_trans_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &chain_trans_problem,
        &chain_trans_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 10. Zero-parent reflexivity inference:
    let zero_refl_problem =
        mrs_tptp::parse_tptp("cnf(a,axiom,p(a)). cnf(b,axiom,a!=a|~p(a)).").unwrap();
    let zero_refl_text = "cnf(r,plain,a=a,inference(reflexivity,[status(thm)],[])).
        cnf(a,axiom,p(a),file('input',a)).
        cnf(b,axiom,a!=a|~p(a),file('input',b)).
        cnf(m1,plain,~p(a),inference(resolution,[status(thm)],[r,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[m1,a])).";
    let zero_refl_proof = mrs_tptp::parse_tptp(zero_refl_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &zero_refl_problem,
        &zero_refl_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 11. Zero-parent excluded middle inference:
    let zero_em_problem = mrs_tptp::parse_tptp("cnf(a,axiom,p). cnf(b,axiom,~p).").unwrap();
    let zero_em_text = "cnf(em,plain,p|~p,inference(excluded_middle,[status(thm)],[])).
        cnf(a,axiom,p,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(m1,plain,~p,inference(resolution,[status(thm)],[em,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,m1])).";
    let zero_em_proof = mrs_tptp::parse_tptp(zero_em_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &zero_em_problem,
        &zero_em_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 12. A zero-parent tautology is also certified by both independent paths.
    let zero_taut_text = "cnf(tau,plain,p|~p,inference(tautology,[status(thm)],[])).
        cnf(a,axiom,p,file('input',a)).
        cnf(b,axiom,~p,file('input',b)).
        cnf(m1,plain,~p,inference(resolution,[status(thm)],[tau,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[a,m1])).";
    let zero_taut_proof = mrs_tptp::parse_tptp(zero_taut_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &zero_em_problem,
        &zero_taut_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 13. Multi-parent Horn forward chain (3 parents: r2, fact, r1 -> r(a)):
    let horn_problem = mrs_tptp::parse_tptp(
        "cnf(r1,axiom,~p(X)|q(X)). cnf(r2,axiom,~q(X)|r(X)). cnf(fact,axiom,p(a)). cnf(nr,axiom,~r(a)).",
    )
    .unwrap();
    let horn_text = "cnf(r1,axiom,~p(X)|q(X),file('input',r1)).
        cnf(r2,axiom,~q(X)|r(X),file('input',r2)).
        cnf(fact,axiom,p(a),file('input',fact)).
        cnf(h,plain,r(a),inference(horn,[status(thm)],[r2,fact,r1])).
        cnf(nr,axiom,~r(a),file('input',nr)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[h,nr])).";
    let horn_proof = mrs_tptp::parse_tptp(horn_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &horn_problem,
        &horn_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 14. Multi-parent Horn chaining standardizes variables apart and accepts
    // an alpha-renamed universally quantified conclusion.
    let horn_alpha_problem = mrs_tptp::parse_tptp(
        "cnf(r1,axiom,~p(X)|q(X)). cnf(r2,axiom,~q(X)|r(X)). cnf(fact,axiom,p(Y)). cnf(nr,axiom,~r(Y)).",
    )
    .unwrap();
    let horn_alpha_text = "cnf(r1,axiom,~p(X)|q(X),file('input',r1)).
        cnf(r2,axiom,~q(X)|r(X),file('input',r2)).
        cnf(fact,axiom,p(Y),file('input',fact)).
        cnf(h,plain,r(Y),inference(horn,[status(thm)],[r2,fact,r1])).
        cnf(nr,axiom,~r(Y),file('input',nr)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[h,nr])).";
    let horn_alpha_proof = mrs_tptp::parse_tptp(horn_alpha_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &horn_alpha_problem,
        &horn_alpha_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    let contra_alpha_text = horn_alpha_text.replace("inference(horn,", "inference(contrapositive,");
    let contra_alpha_proof = mrs_tptp::parse_tptp(&contra_alpha_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &horn_alpha_problem,
        &contra_alpha_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 15. Multi-parent consequence resolution chain (3 parents: a, b, c -> r):
    let conseq_chain_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,~p|~q|r). cnf(b,axiom,p). cnf(c,axiom,q). cnf(d,axiom,~r).",
    )
    .unwrap();
    let conseq_chain_text = "cnf(a,axiom,~p|~q|r,file('input',a)).
        cnf(b,axiom,p,file('input',b)).
        cnf(c,axiom,q,file('input',c)).
        cnf(d,axiom,~r,file('input',d)).
        cnf(res,plain,r,inference(consequence,[status(thm)],[a,b,c])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[res,d])).";
    let conseq_chain_proof = mrs_tptp::parse_tptp(conseq_chain_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &conseq_chain_problem,
        &conseq_chain_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 16. Contrapositive rule alias:
    let contra_problem =
        mrs_tptp::parse_tptp("cnf(rule,axiom,~p(X)|q(X)). cnf(nq,axiom,~q(a)). cnf(p,axiom,p(a)).")
            .unwrap();
    let contra_text = "cnf(rule,axiom,~p(X)|q(X),file('input',rule)).
        cnf(nq,axiom,~q(a),file('input',nq)).
        cnf(p,axiom,p(a),file('input',p)).
        cnf(np,plain,~p(a),inference(contrapositive,[status(thm)],[rule,nq])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[np,p])).";
    let contra_proof = mrs_tptp::parse_tptp(contra_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &contra_problem,
        &contra_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 17. Equality factoring with commuted literal:
    let eq_fact_commuted_problem = mrs_tptp::parse_tptp(
        "cnf(a,axiom,p(a)=p(b)|q(c)=p(a)). cnf(b,axiom,p(a)!=p(b)). cnf(c,axiom,p(b)=q(c)).",
    )
    .unwrap();
    let eq_fact_commuted_text = "cnf(a,axiom,p(a)=p(b)|q(c)=p(a),file('input',a)).
        cnf(b,axiom,p(a)!=p(b),file('input',b)).
        cnf(c,axiom,p(b)=q(c),file('input',c)).
        cnf(ef,plain,p(a)=p(b)|p(b)!=q(c),inference(equality_factoring,[status(thm)],[a])).
        cnf(r1,plain,p(b)!=q(c),inference(resolution,[status(thm)],[ef,b])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[c,r1])).";
    let eq_fact_commuted_proof = mrs_tptp::parse_tptp(eq_fact_commuted_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &eq_fact_commuted_problem,
        &eq_fact_commuted_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 18. Exact resolution accepts equality pivots modulo equality symmetry.
    let symmetric_eq_problem =
        mrs_tptp::parse_tptp("cnf(eq,axiom,a=b). cnf(neq,axiom,b!=a).").unwrap();
    let symmetric_eq_text = "cnf(eq,axiom,a=b,file('input',eq)).
        cnf(neq,axiom,b!=a,file('input',neq)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[eq,neq])).";
    let symmetric_eq_proof = mrs_tptp::parse_tptp(symmetric_eq_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &symmetric_eq_problem,
        &symmetric_eq_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 19. Standardized first-order resolution also unifies swapped equality
    // pivots, then the ordinary resolution tail closes the refutation.
    let symmetric_fo_problem = mrs_tptp::parse_tptp(
        "cnf(eq,axiom,f(X)=a|p(X)). cnf(neq,axiom,a!=f(a)). cnf(np,axiom,~p(a)).",
    )
    .unwrap();
    let symmetric_fo_text = "cnf(eq,axiom,f(X)=a|p(X),file('input',eq)).
        cnf(neq,axiom,a!=f(a),file('input',neq)).
        cnf(np,axiom,~p(a),file('input',np)).
        cnf(pos,plain,p(a),inference(resolution,[status(thm)],[eq,neq])).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[pos,np])).";
    let symmetric_fo_proof = mrs_tptp::parse_tptp(symmetric_fo_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &symmetric_fo_problem,
        &symmetric_fo_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_eq!(kernel, KernelVerdict::Certified, "{report:?}");
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");

    // 20. Forged Horn conclusion fail-closed regression:
    let forged_horn_text = "cnf(r1,axiom,~p(X)|q(X),file('input',r1)).
        cnf(r2,axiom,~q(X)|r(X),file('input',r2)).
        cnf(fact,axiom,p(a),file('input',fact)).
        cnf(h,plain,s(a),inference(horn,[status(thm)],[r2,fact,r1])).
        cnf(nr,axiom,~r(a),file('input',nr)).
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[h,nr])).";
    let forged_horn_proof = mrs_tptp::parse_tptp(forged_horn_text).unwrap();
    let (kernel, report) = verify_with_verus_gate(
        &horn_problem,
        &forged_horn_proof,
        Some("input"),
        VerificationLimits::default(),
        &cfg,
    );
    assert_ne!(kernel, KernelVerdict::Certified);
    assert_ne!(report.verdict, ShadowVerdict::CertifiedDagIr);
}
