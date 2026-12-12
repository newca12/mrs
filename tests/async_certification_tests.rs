#[cfg(feature = "proover")]
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
#[cfg(feature = "proover")]
use std::process::Stdio;

#[test]
fn shared_goal_definitions_preserve_skolem_introduction_order() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/group.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--self-check",
            "--time",
            "10",
            "--workers",
            "2",
            "--schedule",
            "casc_ueq",
        ])
        .env("MRS_SHARED_POOL_INTERVAL", "1")
        .arg(problem)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stdout.contains("% SZS status Theorem for group"),
        "{stdout}\n{stderr}"
    );
    assert!(stderr.contains("self_check=Certified"), "{stderr}");
}

#[test]
fn isolated_checker_replays_actual_parents_and_refuses_forged_conclusion() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("problem.p"),
        "cnf(a,axiom,p). cnf(b,axiom,~p).",
    )
    .unwrap();
    std::fs::write(
        directory.path().join("request.json"),
        serde_json::to_vec(&serde_json::json!({
            "problem_path": "problem.p", "include_root": null, "has_includes": false,
            "include_snapshots": [], "budget_ms": 5000,
        }))
        .unwrap(),
    )
    .unwrap();
    let proof = "cnf(a,axiom,p,file('problem.p',a)). cnf(b,axiom,~p,file('problem.p',b)). cnf(c,plain,$false,inference(resolution,[status(thm)],[a,b])).";
    std::fs::write(directory.path().join("proof.p"), proof).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_mrs"))
            .arg("--internal-certify")
            .arg(directory.path())
            .output()
            .unwrap()
    };
    let good = run();
    assert!(good.status.success());
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&good.stdout).unwrap(),
        "Certified"
    );
    std::fs::write(
        directory.path().join("proof.p"),
        proof.replace("[a,b]", "[a,a]"),
    )
    .unwrap();
    let bad = run();
    assert!(bad.status.success());
    assert_ne!(
        serde_json::from_slice::<serde_json::Value>(&bad.stdout).unwrap(),
        "Certified"
    );
}

#[test]
fn included_problem_self_check_certifies_from_prepared_include_sources() {
    let directory = tempfile::tempdir().unwrap();
    let problem = directory.path().join("included.p");
    std::fs::write(&problem, "include('axioms.p').\n").unwrap();
    std::fs::write(
        directory.path().join("axioms.p"),
        "cnf(p,axiom,p(a)).\ncnf(not_p,axiom,~p(a)).\n",
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--self-check",
            "--time",
            "10",
            "--workers",
            "1",
            "--schedule",
            "fast",
        ])
        .arg(&problem)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("% SZS status Unsatisfiable for included"),
        "{stdout}\n{stderr}"
    );
    assert!(stderr.contains("self_check=Certified"), "{stderr}");
}

#[test]
#[cfg(feature = "proover")]
fn stdin_include_self_check_certifies_with_prepared_include_sources() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("axioms.p"),
        "cnf(p,axiom,p(a)).\ncnf(not_p,axiom,~p(a)).\n",
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--self-check",
            "--time",
            "10",
            "--workers",
            "1",
            "--schedule",
            "fast",
            "--include-root",
        ])
        .arg(directory.path())
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"include('axioms.p').\n")
        .unwrap();
    drop(child.stdin.take());

    let output = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("% SZS status Unsatisfiable for stdin"),
        "{stdout}\n{stderr}"
    );
    assert!(stderr.contains("self_check=Certified"), "{stderr}");
}

#[test]
fn async_certified_flag_with_adequate_budget_certifies() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/socrates.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--certified",
            "--time",
            "10",
            "--workers",
            "2",
            "--cert-reserve-worker",
            "--schedule",
            "fast",
        ])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");

    assert!(
        output.status.success(),
        "mrs exited with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stdout.contains("% SZS status Theorem for socrates"));
    assert!(stdout.contains("% SZS output start Proof for socrates"));
    assert!(stdout.contains("% Candidate certification audit:"));
    assert!(stdout.contains("Candidates received:"));
    // Several pre-pass candidates race for the two checker slots, so which
    // one certifies first (and therefore the certified index) is legitimately
    // nondeterministic — the old FIFO coordinator made it always 1.
    assert!(stdout.contains("Certified candidate index: "));

    assert!(
        stderr.contains("self_check=Certified"),
        "stderr did not contain self_check=Certified:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stderr.contains("cert_oversubscribed=false"));
    assert!(stderr.contains("cert_search_workers=1"));
    // Two checker slots may race; only one candidate exists here, so one runs.
    assert!(stderr.contains("cert_workers=2"));
    assert!(stderr.contains("cert_idx=") && !stderr.contains("cert_idx=0"));
}

#[test]
fn async_certified_tight_budget_attempts_small_proof_instead_of_reserve_rejecting() {
    // A 2s budget leaves < 2s after search finds the refutation, so the old
    // fixed 2s admission reserve rejected every candidate sight-unseen and
    // the run ended GaveUp. Admission is now size-scaled (100ms floor for a
    // tiny proof): the candidate is attempted and certifies well inside the
    // budget. Fail-closed rejection when remaining time is below the scaled
    // reserve is pinned deterministically in the coordinator unit tests.
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/socrates.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--certified",
            "--time",
            "2",
            "--workers",
            "2",
            "--schedule",
            "fast",
        ])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");

    assert!(
        output.status.success(),
        "mrs exited with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stdout.contains("% SZS status Theorem for socrates"));
    assert!(stdout.contains("% Candidate certification audit:"));
    assert!(stdout.contains("Candidates received:"));

    assert!(stderr.contains("result=Refutation"));
    assert!(stderr.contains("self_check=Certified"));
    assert!(stderr.contains("candidates="));
    assert!(stderr.contains("rejections=0"));
    assert!(stderr.contains("cert_oversubscribed=true"));
}
