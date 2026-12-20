//! Dump the pre-phase feature vector for every `.p` file under a corpus root.
//!
//! One CSV row per problem, columns fixed by
//! [`mrs_prephase::Analysis::columns`]. A problem that fails to parse or fails to
//! lower gets a row with `parse_status` explaining why rather than being
//! silently dropped: "we cannot even represent this input" is itself a routing
//! decision, and the size of that class is a result of the study.
//!
//! ```text
//! prephase_dump --root ~/TPTP-v9.3.0/Problems --out features.csv
//! prephase_dump --root crates/mrs-bench/problems/casc-30 --out casc30.csv --jobs 2
//! ```
//!
//! `%include` resolution follows `$TPTP` exactly as `mrs` does, so the clause
//! view matches a real run.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Parsing and clausification recurse to the depth of the input; the prover
/// sizes its own threads for exactly this reason.
const RECURSION_STACK_BYTES: usize = mrs_core::RECURSION_STACK_BYTES;

struct Row {
    path: String,
    /// One of `ok`, `empty_after_lowering`, `parse_error`, `unreadable`,
    /// `over_size_limit`, `resource_limit`, `isolated_spawn_failed`,
    /// `isolated_wait_failed`.
    status: String,
    detail: String,
    /// The static analysis row, or `None` when the problem could not be
    /// analysed.
    csv: Option<String>,
    /// The probe columns, appended when `--probe` is set.
    probe: Option<String>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut root: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut jobs = num_cpus::get().max(1);
    let mut limit: Option<usize> = None;
    let mut filter: Option<String> = None;
    // Per-file address-space ceiling. `None` means analyse in-process.
    let mut rlimit_mb: Option<u64> = None;
    let mut child: Option<String> = None;
    // Also run the bounded search-behaviour probe and append its numbers. The
    // static analysis says what a problem looks like; the probe says what the
    // search does on it. Keeping both in one row is what lets the study ask
    // whether the trajectory predicts the outcome better than the syntax does.
    let mut with_probe = false;
    // Inputs above this size are recorded as skipped rather than analysed. A
    // 13 MB TPTP file expands to millions of subterms, and the analysis is
    // O(subterms) in time; without a ceiling one such file decides whether the
    // whole corpus dump finishes. The refusals are reported, so the ceiling
    // cannot silently hide a class of problems.
    let mut max_bytes: u64 = 64 * 1024 * 1024;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--root" => {
                root = Some(PathBuf::from(
                    args.get(index + 1).expect("--root needs a path"),
                ));
                index += 2;
            }
            "--out" => {
                out = Some(PathBuf::from(
                    args.get(index + 1).expect("--out needs a path"),
                ));
                index += 2;
            }
            "--jobs" => {
                jobs = args
                    .get(index + 1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1);
                index += 2;
            }
            "--limit" => {
                limit = args.get(index + 1).and_then(|v| v.parse().ok());
                index += 2;
            }
            "--max-bytes" => {
                max_bytes = args[index + 1].parse().expect("--max-bytes needs a number");
                index += 2;
            }
            "--rlimit-mb" => {
                rlimit_mb = Some(args[index + 1].parse().expect("--rlimit-mb needs a number"));
                index += 2;
            }
            "--probe" => {
                with_probe = true;
                index += 1;
            }
            "--child" => {
                child = Some(args[index + 1].clone());
                index += 2;
            }
            "--filter" => {
                filter = args.get(index + 1).cloned();
                index += 2;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: prephase_dump --root <DIR|FILE> --out <CSV>\n\
                     \x20         [--jobs N] [--limit N] [--filter SUBSTR] [--max-bytes N] [--probe]"
                );
                return;
            }
            other => {
                eprintln!("Unknown argument {other}");
                process_exit(1);
            }
        }
    }
    // Child mode: analyse exactly one file, print one CSV row, exit. The parent
    // runs this under an address-space ceiling so that a problem too large for
    // this host is *recorded* as a resource limit instead of taking the whole
    // corpus dump down with it — which is exactly what happens otherwise: the
    // 2026 CASC-J13 `FNQ/HWV062+1` needs ~6 GiB to clausify, so an in-process
    // dump of that division dies at the OOM killer with no output at all.
    if let Some(path) = child {
        let row = analyze_file(Path::new(&path));
        let empty_probe = if std::env::var_os("PREPHASE_PROBE").is_some() {
            ",".repeat(
                mrs_search::prephase::probe_columns()
                    .len()
                    .saturating_sub(1),
            )
        } else {
            String::new()
        };
        // NUL-delimited fields preserve commas in the analysis CSV while keeping
        // path, status, detail, analysis, and probe rows unambiguous. The former
        // comma-based protocol silently shifted columns when detail was omitted.
        println!(
            "{}\0{}\0{}\0{}\0{}",
            row.path,
            row.status,
            row.detail,
            row.csv.unwrap_or_else(empty_row),
            row.probe.unwrap_or(empty_probe)
        );
        return;
    }

    let Some(root) = root else {
        eprintln!("--root is required");
        process_exit(1);
    };
    let Some(out) = out else {
        eprintln!("--out is required");
        process_exit(1);
    };

    let mut files = collect(&root);
    files.sort();
    if let Some(filter) = &filter {
        files.retain(|path| path.to_string_lossy().contains(filter.as_str()));
    }
    if let Some(limit) = limit {
        files.truncate(limit);
    }
    eprintln!(
        "[dump] {} problem files under {}",
        files.len(),
        root.display()
    );

    // `--probe` is published through the environment rather than threaded
    // through `analyze_file`, because the isolated path re-executes this binary
    // as a child and the child has to make the same decision.
    if with_probe {
        unsafe { std::env::set_var("PREPHASE_PROBE", "1") };
    }

    // A hand-rolled pool rather than rayon: parsing and clausification recurse
    // to the depth of the input, and the stack size has to be guaranteed on
    // whichever thread a file lands on. Rayon is free to run work on the
    // *calling* thread when the pool has one worker, and that thread carries
    // the default 8 MiB stack — which aborts the whole dump on a 2 MB TFF input
    // (`mrs` needs `ulimit -s unlimited` for the same reason). Owning the spawn
    // sites is what makes the size a guarantee instead of a hint.
    let next = AtomicUsize::new(0);
    let rows: Arc<Mutex<Vec<(usize, Row)>>> = Arc::new(Mutex::new(Vec::with_capacity(files.len())));
    let files = Arc::new(files);
    let max_bytes = Arc::new(max_bytes);
    let rlimit_mb = Arc::new(rlimit_mb);
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            let next = &next;
            let rows = Arc::clone(&rows);
            let files = Arc::clone(&files);
            let max_bytes = Arc::clone(&max_bytes);
            let rlimit_mb = Arc::clone(&rlimit_mb);
            let builder = std::thread::Builder::new().stack_size(RECURSION_STACK_BYTES);
            let spawned = builder.spawn_scoped(scope, move || {
                loop {
                    let position = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(position) else {
                        return;
                    };
                    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                    let row = if size > *max_bytes {
                        Row {
                            path: path.to_string_lossy().into_owned(),
                            status: "over_size_limit".to_string(),
                            detail: format!("{size} bytes"),
                            csv: None,
                            probe: None,
                        }
                    } else if let Some(cap_mb) = *rlimit_mb {
                        analyze_isolated(path, cap_mb, jobs)
                    } else {
                        analyze_file(path)
                    };
                    rows.lock().unwrap().push((position, row));
                }
            });
            if spawned.is_err() {
                eprintln!("[dump] could not spawn a worker thread");
            }
        }
    });

    let mut rows = match Arc::try_unwrap(rows) {
        Ok(rows) => rows.into_inner().expect("row mutex is not poisoned"),
        Err(_) => unreachable!("every dump thread has joined, so the Arc is unique"),
    };
    rows.sort_by_key(|(position, _)| *position);

    if let Some(parent) = out.parent() {
        fs::create_dir_all(parent).ok();
    }
    let mut file = fs::File::create(&out).expect("cannot create output file");
    writeln!(
        file,
        "path,parse_status,parse_detail,{}{}",
        mrs_prephase::Analysis::columns().join(","),
        if with_probe {
            format!(",{}", mrs_search::prephase::probe_columns().join(","))
        } else {
            String::new()
        }
    )
    .expect("cannot header");

    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    for (_, row) in &rows {
        *counts.entry(row.status.clone()).or_default() += 1;
        let csv = append_probe_columns(
            &row.csv.clone().unwrap_or_else(empty_row),
            row.probe.as_deref(),
            with_probe,
        );
        let _ = writeln!(
            file,
            "{},{},{},{}",
            csv_field(&row.path),
            csv_field(&row.status),
            csv_field(&row.detail),
            csv
        );
    }
    eprintln!("[dump] wrote {} rows to {}", rows.len(), out.display());
    for (status, count) in counts {
        eprintln!("[dump]   {status}: {count}");
    }
}

fn process_exit(code: i32) -> ! {
    std::process::exit(code);
}

fn empty_row() -> String {
    mrs_prephase::Analysis::columns()
        .iter()
        .map(|column| match *column {
            "label"
            | "logic_class"
            | "shape_class"
            | "scale_class"
            | "goal_class"
            | "decomposition_class" => "UNPARSED".to_string(),
            "n_clauses" => "0".to_string(),
            other if other.starts_with("n_") || other.starts_with("has_") => "0".to_string(),
            "name" | "dialect" | "source_domain" => String::new(),
            _ => "0".to_string(),
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

fn collect(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if root.is_file() {
        out.push(root.to_path_buf());
        return out;
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().and_then(|e| e.to_str()) == Some("p") {
                out.push(path);
            }
        }
    }
    out
}

/// Analyse one file in a child process under an address-space ceiling.
fn analyze_isolated(path: &Path, cap_mb: u64, _jobs: usize) -> Row {
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("prephase_dump"));
    let limit_bytes = cap_mb.saturating_mul(1024 * 1024);
    let tptp = std::env::var("TPTP").unwrap_or_default();
    let mut command = Command::new(exe);
    command
        .arg("--child")
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("TPTP", tptp);
    if std::env::var_os("PREPHASE_PROBE").is_some() {
        command.env("PREPHASE_PROBE", "1");
    }
    // `pre_exec` runs after fork and before exec, which is the only place an
    // address-space rlimit can be installed for this child alone.
    unsafe {
        use std::os::unix::process::CommandExt;
        command.pre_exec(move || {
            let limit = libc::rlimit {
                rlim_cur: limit_bytes,
                rlim_max: limit_bytes,
            };
            // RLIMIT_AS caps address space, which is what a runaway clausification
            // grows. RSS would be the wrong knob: the prover reserves worker
            // stacks up front and RLIMIT_AS charges the reservation.
            if libc::setrlimit(libc::RLIMIT_AS, &limit) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
    let output = match command.spawn().and_then(|child| child.wait_with_output()) {
        Ok(output) => output,
        Err(error) => {
            return Row {
                path: path.to_string_lossy().into_owned(),
                status: "isolated_spawn_failed".to_string(),
                detail: error.to_string().replace(',', ";"),
                csv: None,
                probe: None,
            };
        }
    };
    let mut fields = output.stdout.splitn(5, |byte| *byte == 0);
    let owned = match (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) {
        (Some(_path), Some(status), Some(detail), Some(csv), Some(probe)) => Some((
            String::from_utf8_lossy(status).into_owned(),
            String::from_utf8_lossy(detail).into_owned(),
            String::from_utf8_lossy(csv).into_owned(),
            String::from_utf8_lossy(probe).trim_end().to_string(),
        )),
        _ => None,
    };
    match owned {
        Some((status, detail, csv, probe)) => Row {
            path: path.to_string_lossy().into_owned(),
            // Preserve failures the child reported. Only a child that died
            // before it could produce a row is classified as a resource limit.
            status,
            detail,
            csv: Some(csv),
            probe: Some(probe),
        },
        None => Row {
            path: path.to_string_lossy().into_owned(),
            status: "resource_limit".to_string(),
            detail: format!("exit {:?} {}", output.status.code(), output.status),
            csv: None,
            probe: None,
        },
    }
}

fn analyze_file(path: &Path) -> Row {
    // `--probe` reaches this function through the environment rather than an
    // argument because the isolated path re-executes this binary as a child, and
    // the child would otherwise silently produce rows with no probe columns.
    let with_probe = std::env::var_os("PREPHASE_PROBE").is_some();
    if std::env::var_os("PREPHASE_TRACE_FILES").is_some() {
        eprintln!(
            "[file] {:?} {}",
            std::thread::current().name(),
            path.display()
        );
    }
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            return Row {
                path: path.to_string_lossy().into_owned(),
                status: "unreadable".to_string(),
                detail: error.to_string().replace(',', ";"),
                csv: None,
                probe: None,
            };
        }
    };
    let problem = match mrs_tptp::parse_tptp(&text) {
        Ok(problem) => problem,
        Err(error) => {
            return Row {
                path: path.to_string_lossy().into_owned(),
                status: "parse_error".to_string(),
                detail: format!("{error}").replace(',', ";"),
                csv: None,
                probe: None,
            };
        }
    };
    let input_bytes = fs::metadata(path).ok().map(|metadata| metadata.len());
    let prepared = mrs::pipeline::prepare(&problem, Some(&path.to_string_lossy()), input_bytes);
    let include_error = prepared.include_error.clone();
    let mut meta = prepared.meta;
    let (header_status, header_rating) = mrs_prephase::parse_header(&text);
    meta.header_status = header_status;
    meta.header_rating = header_rating;

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();
    let analysis =
        mrs_prephase::analyze(&name, &meta, &prepared.clauses, &prepared.lowered.symbols);
    let status = if include_error.is_some() {
        "include_error"
    } else if prepared.clauses.is_empty() {
        "empty_after_lowering"
    } else {
        "ok"
    };
    let probe = if with_probe {
        Some(mrs_search::prephase::probe(
            &prepared.clauses,
            prepared.lowered.id_gen.clone(),
            &prepared.lowered.symbols,
        ))
    } else {
        None
    };
    Row {
        path: path.to_string_lossy().into_owned(),
        status: status.to_string(),
        detail: include_error
            .unwrap_or_default()
            .replace(',', ";")
            .replace('\n', " "),
        csv: Some(analysis.csv_row()),
        probe: probe.as_ref().map(probe_columns_row),
    }
}

fn probe_columns_row(probe: &mrs_search::prephase::Probe) -> String {
    format!(
        "{},{},{},{},{},{},{},{:.4},{:.4},{:.2},{}",
        probe.iterations,
        probe.generated,
        probe.processed,
        probe.forward_subsumed,
        probe.weight_discarded,
        probe.passive,
        probe.elapsed_ms,
        probe.generation_rate(),
        probe.redundancy_rate(),
        probe.throughput_per_ms(),
        probe.work_limit_reached,
    )
}

fn append_probe_columns(csv: &str, probe: Option<&str>, enabled: bool) -> String {
    if !enabled {
        return csv.to_string();
    }
    let empty_probe = ",".repeat(
        mrs_search::prephase::probe_columns()
            .len()
            .saturating_sub(1),
    );
    format!("{csv},{}", probe.unwrap_or(&empty_probe))
}

#[cfg(test)]
mod tests {
    use super::append_probe_columns;
    use mrs_search::prephase::probe_columns;

    #[test]
    fn probe_columns_are_separated_from_the_analysis_label() {
        let csv = append_probe_columns("problem,label", Some("1,2,3,4,5,6,7,8,9,10,true"), true);
        let fields: Vec<_> = csv.split(',').collect();

        assert_eq!(fields.len(), 2 + probe_columns().len());
        assert_eq!(fields[1], "label");
        assert_eq!(fields[2], "1");
        assert_eq!(fields.last(), Some(&"true"));
    }

    #[test]
    fn missing_probe_keeps_the_declared_columns_empty() {
        let csv = append_probe_columns("problem,label", None, true);
        let fields: Vec<_> = csv.split(',').collect();

        assert_eq!(fields.len(), 2 + probe_columns().len());
        assert_eq!(fields[1], "label");
        assert!(fields[2..].iter().all(|field| field.is_empty()));
    }
}
