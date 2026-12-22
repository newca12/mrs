# Verus verification hardware bank

> Status: measurement records for **Verus verification cost on a fixed, pinned
> workload**. These are not CASC results and not proof-search results. Use
> [`docs/results/perf/`](../perf/README.md) for `mrs` search throughput and the
> CASC harness for solving capability.

This directory answers one question: **how much wall time, CPU and memory does
the formal verification gate need on this machine, and how does that scale
across physical cores?**

The workload is pinned so that the logical work is identical on every host:

- the Verus version, source commit, effective Rust toolchain and Z3 version are
  checked against the selected
  [`verus-toolchain.json`](../../../formal/superposition-checker/verus-toolchain.json);
  the actual Verus launcher, `rust_verify` and Z3 SHA-256 values are recorded
  per row;
- the verifier is either the published Ubuntu release or a native `--from-source`
  build, and `verus_build` keeps those result families separate. Source builds
  also consume the checked-in `verus-vstd-Cargo.lock` so vstd dependencies are
  fixed across hosts;
- the proof sources are the checked-in `formal/superposition-checker/*.rs`
  files;
- the exact selected mutation names are fingerprinted into `workload_id` (the
  names themselves are retained in the raw `mutations.txt` artifact), and the
  `mrs_tools` runner binary SHA-256 is recorded;
- SMT resource limits are fixed: `--rlimit 1000` for the focused single-core
  baseline, `--rlimit 60` for the module baseline and runtime mutants, and
  Verus's default limit for verifier-negative mutants.

The bank supports two build identities. Published-release rows require equal
Verus, `rust_verify` and Z3 binary hashes. Native source rows are built on each campaign-style
host from the same pinned Verus/Z3 commits and Rust toolchain; their local binary
hashes, C++ compiler and glibc are recorded, but hash equality is not required.
Build-kind identity is never mixed in a cross-host table.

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

1. **Same Verus/Z3 build identity.** Release rows are comparable only with the
   same `verus_sha256`, `rust_verify_sha256` and `z3_sha256`. Source rows are
   comparable when
   `verus_build=source`, the pinned Verus/Z3 source commits and versions match,
   and the recorded `rustc` matches. Source-built binary hashes remain audit
   evidence, but host-specific paths, linkers and compilers can change them.
   The runner rejects a binary whose Verus version/toolchain or Z3 version
   differs from the manifest. `mrs_tools_sha256` is recorded for audit but is
   not a cross-host identity.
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
   phase failed; no failed phase is appended to the bank, and a failed required
   mutation phase prevents the whole run from being banked. A difference between
   hosts smaller than their combined spread is not a result.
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
commit dirty verus_build verus_version verus_sha256 rust_verify_sha256
verus_source_commit z3_version z3_sha256 z3_source_commit rustc cxx glibc
mrs_tools_sha256 mode phase
workload_id workers wall_s cpu_pct peak_rss_mb rss_per_worker_mb status repeat
spread_pct raw_dir
```

- `host_slug` folds the CPU model, process-usable physical core count and total
  RAM into the name (`<cpu>-x<cores>-<ram>mb`) so two machines of the same
  model are distinguishable. `logical_cpus` is the process-allowed logical CPU
  count. The slug is still not a machine identity: two hosts with the same CPU,
  core count and RAM share a slug. Use `kernel` and `raw_dir` to separate them.
- `verus_build` is `release` for the checksum-pinned Linux asset and `source`
  for `install-verus.sh --from-source`. A source row's build metadata is checked
  beside the executable before any measurement, including a same-host glibc
  check. `verus_source_commit`, `z3_source_commit`, `rustc`, `cxx` and `glibc`
  bind the host-native build.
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
- Existing release rows were migrated when the build-identity columns were
  added. Their current-pinned Verus, `rust_verify` and Z3 hashes and source
  commits are backfilled from the same official release, while unavailable
  historical compiler/glibc details remain `unknown`.
- `status` is the aggregate phase exit status. Failed phases and failed
  required mutation runs are left only in raw artifacts; they are not appended
  to the bank or rendered as a benchmark result.

A successful, complete run writes a dated Markdown report beside the bank with
the same provenance, phase and scaling tables plus a cross-host table. Failed
runs still produce their raw report under `--out-dir` but do not create a bank
report.

## Running it

```bash
# Release binary (Ubuntu 24.04-compatible host), installed once.
formal/superposition-checker/install-verus.sh
formal/superposition-checker/bench_hardware.sh --repeat 3

# Native host build: automatically build missing pinned Verus/Z3 sources on
# RHEL/older glibc. Requires Rust/Cargo, git, CMake, Python 3, make, and C++20.
formal/superposition-checker/bench_hardware.sh --verus-build source --repeat 3

# Reuse or refresh the install separately when desired.
formal/superposition-checker/install-verus.sh --from-source
formal/superposition-checker/install-verus.sh --from-source --force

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

The benchmark builds `mrs_tools` if needed (set `MRS_TOOLS_BIN` to reuse one),
and honours `VERUS`, `VERUS_BUILD`, `VERUS_TOOLCHAIN_FILE`, `VERUS_INSTALL_DIR`
and `VERUS_THREADS`. `--verus-build source` selects the sibling
`<version>-source/verus` install and requires its `source-build.txt` identity
sidecar. The installer caches the exact Verus and Z3 source checkouts, copies
the checked-in vstd lockfile, builds
Z3 4.16.0 with the host's C++20 toolchain, then builds Verus with pinned Rust
1.100.1. Python is used only by upstream Z3's generator during installation;
neither benchmark execution nor any project CI command adds Python tooling.

On Nix hosts, `nix develop .#verus` supplies all source-build prerequisites.
On ordinary campaign hosts, provide `rustup`, `cargo`, `git`, `cmake`,
`python3`, `make` and a C++20 compiler directly. RHEL installations that expose
`cmake3` or a Software Collections C++ compiler can select them with
`CMAKE=cmake3` and `CXX=/path/to/g++`. Raw logs, GNU time output,
`phases.tsv`, `source-build.txt` (for native builds), workload IDs and exact
mutation selection are kept in `--out-dir`; they are not committed by default.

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
- Native source builds intentionally link against each host's glibc and C++
  runtime. The source commits and tool versions are fixed, but C++/glibc are part
  of the recorded host identity, as with locally built campaign binaries.
- Cross-host comparisons are single runs unless the bank holds repeated runs.
  Treat a one-run difference smaller than the recorded spread as noise.
