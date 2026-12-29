use mrs_proof_kernel::verus::{
    AvatarSaturationOutcome, ShadowVerdict, VerusConfig, check_tptp_dag,
    diagnostic_dag_request_profile,
};
use mrs_proof_kernel::{KernelVerdict, VerificationLimits};

fn runtime_config() -> VerusConfig {
    VerusConfig::new(
        std::env::var_os("MRS_VERUS_TEST_BINARY")
            .expect("compiled Verus binary")
            .into(),
        std::env::var("MRS_VERUS_TEST_SHA256").expect("artifact SHA-256"),
        std::time::Duration::from_secs(10),
    )
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn loaded_job_with_selected_include_closure_reaches_the_formal_checker() {
    use mrs_proover::load::load_text;
    use std::path::Path;

    let root = std::env::temp_dir().join(format!("mrs-verus-include-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("selected.p"),
        "cnf(left,axiom,p). cnf(right,axiom,~p). cnf(unselected,axiom,q).\n",
    )
    .unwrap();
    std::fs::write(
        root.join("included.p"),
        "%include('selected.p',[left,right]).\n",
    )
    .unwrap();
    let problem = "include('selected.p',[left,right]).\n".to_owned();
    let proof = "% Proof : included.p\n\
        cnf(left,axiom,p,file('included.p',left)).\n\
        cnf(right,axiom,~p,file('included.p',right)).\n\
        cnf(bot,plain,$false,inference(resolution,[status(thm)],[left,right])).\n"
        .to_owned();
    let job = load_text(problem, proof, Path::new(&root)).unwrap();
    let loaded_problem = job.problem.as_ref().unwrap().problem();
    assert!(loaded_problem.includes.is_empty());
    assert!(
        !loaded_problem
            .formulas
            .iter()
            .any(|f| f.name() == "unselected")
    );
    let config = runtime_config();
    let (kernel, report) = mrs_proover::strict::verify_loaded_job_with_verus_gate(
        &job,
        VerificationLimits::default(),
        &config,
    )
    .unwrap();
    assert_eq!(kernel, KernelVerdict::Certified);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    let tampered = format!(
        "{} cnf(unselected,axiom,q).",
        job.problem.as_ref().unwrap().source()
    );
    let tampered = mrs_tptp::parse_tptp(&tampered).unwrap();
    let proof = job.proof.problem();
    let report = mrs_proof_kernel::verus::check_tptp_dag(
        &tampered,
        proof,
        Some("included.p"),
        VerificationLimits::default(),
        &config,
    );
    assert!(
        matches!(report.verdict, ShadowVerdict::Unknown(_)),
        "{report:?}"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "requires the pinned compiled Verus artifact; run by formal CI"]
fn explicit_avatar_resolution_witness_reaches_the_formal_checker() {
    let cfg = runtime_config();
    let limits = VerificationLimits::default();
    let problem = mrs_tptp::parse_tptp(
        "cnf(source,axiom,~p(X)|q(f(b))). cnf(np,axiom,p(a)). cnf(nq,axiom,~q(f(b))).",
    )
    .expect("AVATAR witness problem parses");
    let proof = mrs_tptp::parse_tptp(
        "cnf(source,axiom,~p(X)|q(f(b)),file('input',source)).
         cnf(np,axiom,p(a),file('input',np)).
         cnf(nq,axiom,~q(f(b)),file('input',nq)).
         cnf(split,plain,spl0_1|spl0_2,inference(avatar_split_clause,[status(esa),avatar_split([branch(0,spl0_1,[0]),branch(1,spl0_2,[1])],[])],[source])).
         cnf(cp,plain,~p(X)|~spl0_1,inference(avatar_component_clause,[status(esa),avatar_component(split,0,spl0_1)],[split])).
         cnf(cq,plain,q(f(b))|~spl0_2,inference(avatar_component_clause,[status(esa),avatar_component(split,1,spl0_2)],[split])).
         cnf(ep,plain,~spl0_1,inference(resolution,[status(thm)],[cp,np])).
         cnf(eq,plain,~spl0_2,inference(resolution,[status(thm)],[cq,nq])).
         cnf(bp,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_1])],[ep])).
         cnf(bq,plain,$false,inference(avatar_branch_refutation,[status(esa),avatar_context([spl0_2])],[eq])).
         cnf(bot,plain,$false,inference(avatar_sat_refutation,[status(thm),avatar_sat_refutation([split],[bp,bq]),avatar_resolution_chain([step(np,split,0,0),step(step(0),nq,0,0)])],[split,bp,bq])).",
    )
    .expect("AVATAR witness proof parses");

    let diagnostics = diagnostic_dag_request_profile(&problem, &proof, Some("input"), limits);
    assert!(
        diagnostics.result.is_ok(),
        "{:?}",
        diagnostics.result.as_ref().err()
    );
    assert_eq!(diagnostics.avatar_saturations.len(), 1);
    assert_eq!(
        diagnostics.avatar_saturations[0].outcome,
        AvatarSaturationOutcome::WitnessRefuted { chain_steps: 2 }
    );

    let report = check_tptp_dag(&problem, &proof, Some("input"), limits, &cfg);
    assert_eq!(report.verdict, ShadowVerdict::CertifiedDagIr, "{report:?}");
    assert!(report.request_sha256.is_some());
}
