# Verus verification hardware bank

> Status: measurement records for **Verus verification cost on a fixed, pinned
> workload**. These are not CASC results and not proof-search results. Use
> [`docs/results/perf/`](../perf/README.md) for `mrs` search throughput and the
> CASC harness for solving capability.

This directory answers one question: **how much wall time, CPU and memory does
the formal verification gate need on this machine, and how does that scale
across physical cores?**

The workload is pinned so that the logical work is identical on every host:

- the Verus release and its required Rust toolchain come from the checked-in
  [`verus-toolchain.json`](../../../formal/superposition-checker/verus-toolchain.json),
  and the binary SHA-256 is recorded per row;
- the proof sources are the checked-in `formal/superposition-checker/*.rs`
  files;
- the mutation names are exact entries from the checked-in mutation inventory;
- SMT resource limits are fixed: `--rlimit 1000` for the focused single-core
  baseline, `--rlimit 60` for the module baseline and runtime mutants, and
  Verus's default limit for verifier-negative mutants.

Only elapsed time, CPU utilization and memory vary between hosts. A row is
comparable with another row only when `mode`, `phase` and `verus_sha256` match
and the source commit is equivalent; the script records all of them.

## Phases

| Phase | What it measures | Workload |
|---|---|---|
| `smt1` | Single-core SMT latency | Focused verification of `check_dag_structure_with_work` in `first_order_core.rs`, `--num-threads 1`, `--rlimit 1000`. Advisory workload, not the gate limit. |
| `mut1` | Serial mutation throughput | The fixed 8-mutation probe subset with `VERUS_MUTATION_WORKERS=1`. |
| `mutN` | All-core mutation throughput | The same subset with `VERUS_MUTATION_WORKERS=<physical cores>` (or the requested `--workers` value). |
| `full` | Complete release gate | `formal/superposition-checker/verify.sh`: four proof modules, two reproducible runtime builds, 76 verifier-negative and 57 compiled-runtime mutations at full physical-core concurrency. |

The default probe subset covers superposition, first-order resolution, equality
resolution, demodulation, transitivity, congruence, DAG parent validation and
indexed-input binding. It is a *sample* of the verifier-negative inventory, not
the release gate; `--full` is the gate.

## Comparability rules

1. **Same Verus release and toolchain.** Compare rows with the same
   `verus_version` and `verus_sha256`. A different Verus release is a different
   workload.
2. **Same mode and phase.** A `mutN` row from probe mode is not comparable with
   a `full` row, and `smt1` is a single-thread sample, not a gate measurement.
3. **Speedup is within a run.** `Speedup` in a report is `mut1 wall / mutN wall`
   for the same run, so it isolates core scaling from machine speed. The bank
   stores both phases, which is why a run must include a one-worker phase to
   produce a speedup.
4. **Efficiency is `speedup / workers`.** Sub-linear efficiency is expected:
   mutation jobs each use one Verus thread, but they share memory bandwidth,
   the Z3 allocator and the kernel scheduler.
5. **Repeats are recorded.** With `--repeat N` the fastest repeat is banked and
   the report shows the spread across all repeats. A difference between hosts
   smaller than their combined spread is not a result.
6. **Memory is part of the result.** The script prints a recommendation based
   on a conservative 1,536 MiB per mutation worker and warns when a requested
   worker count exceeds it. Runtime mutants are larger than verifier-negative
   mutants (the study measured about 3.5 GiB peak for a single runtime-mutant
   compile), so a host that passes the verifier-negative pool can still be
   constrained in `--full` mode.
7. **`full` includes compilation, not just SMT.** A `full` row measures the
   whole gate, including Rust compilation and executable regression runs; it is
   not directly comparable with the `mutN` SMT-only phases.

## Bank schema

`bank.tsv` is append-only, one row per phase per run:

```
date run_id host_slug cpu_model physical_cores logical_cpus ram_total_mb kernel arch
commit dirty verus_version verus_sha256 mode phase workers wall_s cpu_pct
peak_rss_mb rss_per_worker_mb status repeat spread_pct raw_dir
```

- `host_slug` folds the CPU model, physical core count and total RAM into the
  name (`<cpu>-x<cores>-<ram>mb`) so two machines of the same model are
  distinguishable. It is still not a machine identity: two hosts with the same
  CPU, core count and RAM share a slug. Use `kernel` and `raw_dir` to separate
  them.
- `wall_s` is the fastest repeat; `spread_pct` is `(max-min)/min` across the
  repeats.
- `cpu_pct` is GNU time's "Percent of CPU this job got" and is blank when GNU
  time is unavailable.
- `peak_rss_mb` is the peak **aggregate** resident set of the whole process
  session, sampled every 100 ms, so it includes all concurrent Verus children.
- `status` is the phase exit status; a non-zero `full` row is a failed gate, not
  a benchmark result.

A dated Markdown report is written beside the bank for each run, with the same
provenance, phase and scaling tables plus a cross-host table over the bank.

## Running it

```bash
# Probe on this host (default: 1 and all physical cores), bank the result.
nix develop .#verus -c formal/superposition-checker/bench_hardware.sh

# Probe only, touch nothing.
formal/superposition-checker/bench_hardware.sh --no-bank

# Worker scaling curve: 1, 2, 4 and all physical cores.
formal/superposition-checker/bench_hardware.sh --workers 1,2,4,8 --repeat 2

# The complete release gate at full physical-core concurrency.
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
Raw logs, GNU time output and `phases.tsv` are kept in `--out-dir`; they are
not committed by default.

## Known limitations

- `smt1` is a focused, advisory workload. The duplicate-ID A/B found that
  focused and whole-file verification can respond differently to proof
  structure, so do not treat `smt1` as a gate proxy.
- The probe subset is 8 of 76 verifier-negative mutations. It is a screening
  number, not coverage.
- The probe does not compile runtime mutants; only `--full` covers them.
- The bank has no machine ID. Two hosts with the same CPU model, core count and
  RAM share a `host_slug`; a dated report gets a `THHMMSS` suffix when one
  already exists for that date and is never overwritten.
- Cross-host comparisons are single runs unless the bank holds repeated runs.
  Treat a one-run difference smaller than the recorded spread as noise.
