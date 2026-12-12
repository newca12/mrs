use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn preparation_stages_are_visible_before_search() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/socrates.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--time", "5", "--workers", "1", "--schedule", "fast"])
        .arg(problem)
        .output()
        .unwrap();
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    let parse = stderr.find("% Stage complete: parse").unwrap();
    let prepare = stderr.find("% Stage complete: prepare").unwrap();
    let search = stderr.find("% Stage complete: search").unwrap();
    assert!(parse < prepare);
    assert!(prepare < search);
    assert!(stderr.contains("lowering_us="));
    assert!(stderr.contains("clausification_us="));
}

#[test]
fn self_check_tight_budget_attempts_small_proof_and_certifies() {
    // Regression for the pathological-verification study: with a one-second
    // budget the old fixed 2s admission reserve rejected the candidate
    // sight-unseen (SZS GaveUp despite a refutation found in milliseconds).
    // Admission is now scaled to proof size (100ms floor here), so the
    // candidate is attempted and certifies; telemetry still preserves the
    // underlying search result (`result=Refutation`). The fail-closed path
    // for a candidate discovered inside even the scaled reserve, and for
    // kernel rejections, is pinned in the coordinator unit tests and the
    // isolated-checker forged-proof test.
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/socrates.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--self-check",
            "--time",
            "1",
            "--workers",
            "1",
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
    assert!(stderr.contains("result=Refutation"));
    assert!(stderr.contains("self_check=Certified"));
}

#[test]
fn self_check_is_default_and_no_self_check_opts_out() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/socrates.p");
    let default_output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--time", "5", "--workers", "1", "--schedule", "fast"])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");
    assert!(default_output.status.success());
    let default_stdout = String::from_utf8_lossy(&default_output.stdout);
    let default_stderr = String::from_utf8_lossy(&default_output.stderr);
    assert!(default_stdout.contains("% SZS status Theorem for socrates"));
    assert!(
        default_stderr.contains("self_check=Certified"),
        "default run must strict-check: {default_stderr}"
    );

    let raw_output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--no-self-check",
            "--time",
            "5",
            "--workers",
            "1",
            "--schedule",
            "fast",
        ])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");
    assert!(raw_output.status.success());
    let raw_stdout = String::from_utf8_lossy(&raw_output.stdout);
    let raw_stderr = String::from_utf8_lossy(&raw_output.stderr);
    assert!(raw_stdout.contains("% SZS status Theorem for socrates"));
    assert!(
        !raw_stderr.contains("self_check=Certified"),
        "--no-self-check must skip certification telemetry: {raw_stderr}"
    );
}

#[test]
fn unsupported_formula_in_include_is_not_reported_satisfiable() {
    let root = std::env::temp_dir().join(format!(
        "mrs-unsupported-include-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after the Unix epoch")
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).expect("temporary include directory should be created");
    let problem = root.join("problem.p");
    let included = root.join("unsupported.ax");
    std::fs::write(&problem, "include('unsupported.ax').\n")
        .expect("temporary problem should be written");
    std::fs::write(&included, "thf(unsupported, axiom, $true).\n")
        .expect("temporary include should be written");

    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--time", "1", "--workers", "1"])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");
    let _ = std::fs::remove_dir_all(&root);

    assert!(
        output.status.success(),
        "mrs exited with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("% SZS status GaveUp for problem"),
        "unsupported included formulas must not be reported satisfiable: {stdout}"
    );
    assert!(!stdout.contains("% SZS status Satisfiable"));
}

#[test]
fn ordinary_search_proves_ground_unit_equality() {
    // Regression test: BCE once deleted `p(a)` as "blocked" (a and b do not
    // unify, so no binary resolvent exists), ignoring the paramodulation
    // step through `a = b`. Ordinary search then gave up with generated=0.
    // BCE is now skipped whenever equality is present.
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/eq_unit_ground.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--workers", "1", "--strategy", "1", "--time", "10"])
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
    assert!(
        stdout.contains("% SZS status Theorem for eq_unit_ground"),
        "stdout: {stdout}"
    );
}

#[test]
fn certify_ordered_ground_eq_self_check_certifies() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/eq_unit_ground.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--self-check",
            "--certify-ordered",
            "--workers",
            "1",
            "--strategy",
            "1",
            "--time",
            "10",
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

    assert!(
        stdout.contains("% SZS status Theorem for eq_unit_ground"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("equality_normalization"),
        "proof must contain equality_normalization step: {stdout}"
    );
    assert!(
        stdout.contains("% SZS output start Proof for eq_unit_ground"),
        "stdout: {stdout}"
    );
    assert!(stderr.contains("result=Refutation"), "stderr: {stderr}");
    assert!(stderr.contains("self_check=Certified"), "stderr: {stderr}");
    assert!(stderr.contains("cert_idx=1"), "stderr: {stderr}");
}

#[test]
fn ordered_certifier_accepts_ground_sat_and_rejects_equality() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let sat = root.join("problems/certified_epr_sat.p");
    let sat_output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--certify-ordered", "--workers", "1", "--strategy", "1"])
        .arg(&sat)
        .output()
        .expect("mrs CLI should run");
    assert!(sat_output.status.success());
    assert!(
        String::from_utf8_lossy(&sat_output.stdout)
            .contains("% SZS status Satisfiable for certified_epr_sat")
    );

    let equality = root.join("problems/eq_simple.p");
    let equality_output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--certify-ordered", "--workers", "1", "--strategy", "1"])
        .arg(&equality)
        .output()
        .expect("mrs CLI should run");
    assert!(equality_output.status.success());
    assert!(
        String::from_utf8_lossy(&equality_output.stdout)
            .contains("% SZS status GaveUp for eq_simple")
    );
}

#[test]
fn raw_epr_sat_gives_up_only_after_instgen_falls_through() {
    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/certified_epr_sat.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args(["--workers", "1", "--schedule", "casc_eps", "--time", "1"])
        .env("MRS_NO_BCE", "1")
        .env("MRS_NO_PLE", "1")
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("% SZS status GaveUp for certified_epr_sat"));
    assert!(stderr.contains("instgen_result=gaveup_variable_model"));
    assert!(stderr.contains("processed="));
}

/// A `Satisfiable` verdict is only worth anything if the model behind it
/// satisfies the problem, and nothing in `mrs-search` can check that: the
/// independent model checker lives in `mrs-proof-kernel`, which does not
/// depend on the search crate. This closes the loop from the outside.
///
/// It is the guard for a real defect. Restricted variable renaming was
/// implemented, measured as a large EPS win, and rejected here: it keeps one
/// representative per orbit of the variable-renaming group, but a variable
/// permutation generally induces a *different* clause, so the ground set ends
/// up weaker than the problem and the emitted model does not satisfy it. The
/// verdict was right and the model was wrong, which the reference-answer check
/// passes because the problem really is satisfiable. Only the kernel catches
/// it.
#[test]
fn satisfied_model_is_certified_by_the_kernel() {
    use mrs_core::model::ModelCertificate;
    use mrs_proof_kernel::model::{ModelEvaluation, ModelVerdict};

    let problem = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("problems/epr_ground_sat.p");
    let output = Command::new(env!("CARGO_BIN_EXE_mrs"))
        .args([
            "--certify-ordered",
            "--workers",
            "1",
            "--strategy",
            "1",
            "--schedule",
            "casc_eps",
            "--time",
            "60",
        ])
        .arg(&problem)
        .output()
        .expect("mrs CLI should run");
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("% SZS status Satisfiable for epr_ground_sat"),
        "stdout: {stdout}"
    );
    let certificate = ModelCertificate::extract_from_text(&stdout)
        .unwrap_or_else(|reason| panic!("a Satisfiable verdict must carry a model: {reason}"));
    match certificate.validate_file(&problem, Some("Satisfiable")) {
        ModelVerdict::Certified {
            domain_size,
            formulas_evaluated,
            ground_clauses_evaluated,
            ..
        } => {
            assert_eq!(domain_size, 4, "four constants need four domain elements");
            assert!(formulas_evaluated > 0, "no formula was evaluated");
            assert!(
                ground_clauses_evaluated > 0,
                "no ground clause was evaluated"
            );
        }
        ModelVerdict::Rejected(reason) => {
            panic!("the model does not satisfy the problem: {reason}")
        }
        ModelVerdict::Inconclusive(reason) => {
            panic!("the kernel could not decide the model: {reason}")
        }
    }
}
