# Verus verification hardware bank

> Status: measurement records for **Verus verification cost on a fixed, pinned
> workload**. These are not CASC results and not proof-search results. Use
> [`docs/results/perf/`](../perf/README.md) for `mrs` search throughput and the
> CASC harness for solving capability.

This directory answers one question: **how much wall time, CPU and memory does
the formal verification gate need on this machine, and how does that scale
across physical cores?**

The workload is pinned so that the logical work is identical on every host:

- the Verus version and effective Rust toolchain are checked against the
  selected
  [`verus-toolchain.json`](../../../formal/superposition-checker/verus-toolchain.json),
  and the actual binary SHA-256 is recorded per row;
- the proof sources are the checked-in `formal/superposition-checker/*.rs`
  files;
- the exact selected mutation names are fingerprinted into `workload_id` (the
  names themselves are retained in the raw `mutations.txt` artifact), and the
  `mrs_tools` runner binary SHA-256 is recorded;
- SMT resource limits are fixed: `--rlimit 1000` for the focused single-core
  baseline, `--rlimit 60` for the module baseline and runtime mutants, and
  Verus's default limit for verifier-negative mutants.

Only elapsed time, CPU utilization and memory vary between equivalent hosts.
A row is comparable with another row only when `mode`, `phase`, `workload_id`
and `verus_sha256` match, the worktree was clean, and the source commit is
equivalent; the script records all of them.

## Phases

| Phase | What it measures | Workload |
|---|---|---|
| `smt1` | Single-core SMT latency | Focused verification of `check_dag_structure_with_work` in `first_order_core.rs`, `--num-threads 1`, `--rlimit 1000`. Advisory workload, not the gate limit. |
| `mut1` | Serial mutation throughput | The fixed 8-mutation probe subset with `VERUS_MUTATION_WORKERS=1`. |
| `mutN` | All-core mutation throughput | The same subset with `VERUS_MUTATION_WORKERS=<process-usable physical cores>` (or the requested `--workers` value). |
| `full` | Complete release gate | `formal/superposition-checker/verify.sh`: four proof modules, two reproducible runtime builds, 76 verifier-negative and 57 compiled-runtime mutations at full physical-core concurrency. |

The default probe subset covers superposition, first-order resolution, equality
resolution, demodulation, transitivity, congruence, DAG parent validation and
indexed-input binding. It is a *sample* of the verifier-negative inventory, not
the release gate; `--full` is the gate.

## Comparability rules

1. **Same Verus release and toolchain.** Compare rows with the same
   `verus_version` and `verus_sha256`. The script rejects a Verus binary whose
   reported version or effective toolchain differs from the selected manifest.
   A different Verus binary is a different workload. `mrs_tools_sha256` is also
   recorded for audit, but is not a cross-host identity: debug binaries built
   in different checkout paths need not be byte-identical.
2. **Same mode, phase and workload.** A `mutN` row from probe mode is not
   comparable with a `full` row, and `smt1` is a single-thread sample, not a
   gate measurement. A custom `--mutation` or `--core-module` selection has a
   different `workload_id` and cannot enter the default cross-host table.
3. **Same clean source identity.** Cross-host reports include only clean rows
   from the same short source commit as the current run. Dirty rows remain
   useful diagnostics but are never silently ranked with clean measurements.
4. **Speedup is within a run.** `Speedup` in a report is `mut1 wall / mutN wall`
   for the same run, so it isolates core scaling from machine speed. The bank
   stores both phases, which is why a run must include a one-worker phase to
   produce a speedup.
5. **Efficiency is `speedup / workers`.** Sub-linear efficiency is expected:
   mutation jobs each use one Verus thread, but they share memory bandwidth,
   the Z3 allocator and the kernel scheduler.
6. **Repeats are recorded.** With `--repeat N` the fastest repeat is banked and
   the report shows the spread across all repeats. Any failed repeat marks the
   phase failed, so failed repetitions cannot create a benchmark speedup.
   A difference between hosts smaller than their combined spread is not a
   result.
7. **Memory is part of the result.** The recommendation uses a conservative
   1,536 MiB per mutation worker and process-available memory, including
   cgroup limits where readable. The script warns when a requested worker
   count exceeds it. Runtime mutants are larger than verifier-negative mutants
   (the study measured about 3.5 GiB peak for a single runtime-mutant compile),
   so a host that passes the verifier-negative pool can still be constrained
   in `--full` mode.
8. **`full` includes compilation, not just SMT.** A `full` row measures the
   whole gate, including Rust compilation and executable regression runs; it is
   not directly comparable with the `mutN` SMT-only phases.

## Bank schema

`bank.tsv` is append-only, one row per phase per run:

```
date run_id host_slug cpu_model physical_cores logical_cpus ram_total_mb kernel arch
commit dirty verus_version verus_sha256 mrs_tools_sha256 mode phase workload_id workers
wall_s cpu_pct
peak_rss_mb rss_per_worker_mb status repeat spread_pct raw_dir
```

- `host_slug` folds the CPU model, process-usable physical core count and total
  RAM into the name (`<cpu>-x<cores>-<ram>mb`) so two machines of the same
  model are distinguishable. `logical_cpus` is the process-allowed logical CPU
  count. The slug is still not a machine identity: two hosts with the same CPU,
  core count and RAM share a slug. Use `kernel` and `raw_dir` to separate them.
- `workload_id` distinguishes the focused and whole-module SMT baselines, the
  exact mutation selection, and the full gate. The selected names are retained
  in the raw `mutations.txt` file. `mrs_tools_sha256` records the local runner
  artifact so a reused prebuilt binary can be audited; the initial hand-recorded
  rows predating that field use `unknown`. Cross-host ranking relies on the
  clean source commit, not this path-sensitive binary hash.
- `wall_s` is the fastest repeat; `spread_pct` is `(max-min)/min` across the
  repeats. A run with any failed repetition has a non-zero phase status and is
  excluded from scaling and cross-host comparisons.
- `cpu_pct` is GNU time's "Percent of CPU this job got" and is blank when GNU
  time is unavailable.
- `peak_rss_mb` is the peak **aggregate** resident set of the whole process
  session, sampled every 100 ms, so it includes all concurrent Verus children.
- `status` is the aggregate phase exit status; a non-zero `full` row is a
  failed gate, not a benchmark result.

A dated Markdown report is written beside the bank for each run, with the same
provenance, phase and scaling tables plus a cross-host table over the bank.

## Running it

```bash
# Probe on this host (default: 1 and all process-usable physical cores), bank the result.
nix develop .#verus -c formal/superposition-checker/bench_hardware.sh

# Probe only, touch nothing.
formal/superposition-checker/bench_hardware.sh --no-bank

# Worker scaling curve: 1, 2, 4 and 8 workers.
formal/superposition-checker/bench_hardware.sh --workers 1,2,4,8 --repeat 2

# The complete release gate at full process-usable physical-core concurrency.
formal/superposition-checker/bench_hardware.sh --full

# Use an already installed Verus and keep raw artifacts.
VERUS=/path/to/verus formal/superposition-checker/bench_hardware.sh \
    --out-dir /tmp/opencode/verus-perf-run

# Write to a separate bank (for testing) or see all options.
formal/superposition-checker/bench_hardware.sh --bank-dir /tmp/verus-perf-bank
formal/superposition-checker/bench_hardware.sh --help
```

The script builds `mrs_tools` if needed (set `MRS_TOOLS_BIN` to reuse one), and
honours `VERUS`, `VERUS_TOOLCHAIN_FILE`, `VERUS_INSTALL_DIR` and
`VERUS_THREADS` exactly like `verify.sh`. On a host where Verus needs `rustup`,
run inside `nix develop .#verus` (or otherwise provide a `rustup` on `PATH`);
the script itself exports the pinned `RUSTUP_HOME` and `RUSTUP_TOOLCHAIN`.
Raw logs, GNU time output, `phases.tsv`, workload IDs and the exact mutation
selection are kept in `--out-dir`; they are not committed by default.

## Known limitations

- `smt1` is a focused, advisory workload. The duplicate-ID A/B found that
  focused and whole-file verification can respond differently to proof
  structure, so do not treat `smt1` as a gate proxy.
- The default probe subset is 8 of 76 verifier-negative mutations. It is a
  screening number, not coverage. A custom `--mutation` selection has a
  separate workload ID.
- The default probe does not compile runtime mutants; only `--full` covers the
  complete runtime-mutant inventory.
- The bank has no machine ID. Two hosts with the same CPU model, core count and
  RAM share a `host_slug`; once that date's report name exists, later reports
  use the unique run ID (and a numeric suffix if necessary) and are never
  overwritten.
- Cross-host comparisons are single runs unless the bank holds repeated runs.
  Treat a one-run difference smaller than the recorded spread as noise.
