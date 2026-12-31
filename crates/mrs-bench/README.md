# mrs-bench

CASC benchmark harness and report tool for `mrs`.

## Hardware profiles

A benchmark run has to say what it was measured under, or the number means
nothing. `MRS_HARDWARE` selects the profile for the whole run and the prover
prints the resolved one on its `% Hardware:` line, so an archived `run.csv` is
self-describing.

| `MRS_HARDWARE` | workers | memory | CPU set | wall clock |
|---|---|---|---|---|
| *(unset)* / `adaptive` | one per usable physical core, bounded by memory | 80 % of available RAM, cgroup-aware | unrestricted | `--time` |
| `casc` | **8** | **128 GB** | unrestricted | `--time` |
| `casc-sim` | **8** | **128 GB** + `RLIMIT_AS` | **pinned to 8 physical cores** | `--time` × `--sim-time-factor` (default 2), or unbounded |

Use `casc` for anything whose number will be compared against CASC results: it
never grows to the host, so a 64-core box cannot hand a schedule tuned for 8
cores sixteen workers. Use `casc-sim` to develop against a competition-shaped
constraint on a machine that is not the competition machine — it keeps searching
past the CASC wall clock so a memory-bound failure surfaces instead of being
recorded as a timeout, and reports where the run stood at the CASC limit
(`casc_limit_passed_ms=… state_at_casc_limit=…` in `% SZS detail`). Use the
default when the only question is whether a problem can be solved at all.

Notes:

- The core count is **physical** cores, detected from the kernel's affinity mask,
  the cgroup CPU quota and SMT topology. `num_cpus::get_physical()` reports the
  whole machine and is wrong inside a cpuset, so it is no longer the default.
- In `casc-sim` every job pins to the same 8 cores, so `--jobs N` means N problems
  sharing one CASC machine — which is what the archived `W8J2` runs did.
- Through `casc.sh`, the outer watchdog follows `MRS_SIM_TIME_FACTOR` for MRS
  runs. If MRS emits a definitive answer after the CASC wall limit, the CSV
  records `Timeout` and retains the late status in `failure_detail` as
  `casc_sim_post_limit_status=…`; the raw streams remain available for diagnosis.
- When the host cannot represent the profile (fewer than 8 physical cores, less
  RAM than 128 GB) the run continues and says so, rather than silently
  downgrading to something that only looks like a CASC entry.
- A run that stops on a resource ceiling reports which one:
  `% Resource limit: memory limit 131072 MB reached (rss …)`, and the same
  reason in `resource_reason=` for the grader. `bench_report` separates
  `resource_out_memory` from the clause-shaped ceilings.

## Contents

| Path | Purpose |
|------|---------|
| `casc.sh` | Run a full benchmark: invoke each system on each problem, collect SZS status and wall time, archive raw stdout/stderr and hashes, and write `results/<edition>/*/run.csv` |
| `certification_campaign.sh` | Run an MRS benchmark, strictly audit its proofs, summarize certification outcomes, and archive the complete output directory as `<output>.tar.bz2` (or `.tar.gz` with `--archive-format`) |
| `perf_probe.sh` | Measure search throughput on this host with a fixed amount of work, then append the result to the bank in `docs/results/perf/` |
| `enrich_codex_casc31.pl` | Stage and validate historical CASC-31 candidate-ranking SQL for an external Codex SQLite database; only `--apply` writes to the database |
| `throughput_probe.sh` / `throughput_probe_list.txt` | Compare two `mrs` builds on clauses retired out of a fixed per-problem budget; the corpus is a fixed stride over the checked-in editions, and each row records the binary sha |
| `setup.sh` | Download, normalize, and validate supported CASC problem archives from tptp.org |
| `validate_corpus_layout.sh` | Offline validation of the canonical local corpus layout and list/file bijection |
| `systems/` | Per-system `invoke.sh` scripts (add a new directory here to register a competitor) |
| `problems/` | Canonical local TPTP problems and axioms (gitignored, populated by `setup.sh`) |
| `results/` | CSV output from benchmark runs (gitignored) |
| `src/main.rs` | `bench_report` binary — summarises a `run.csv` file |
| `proover.sh` | Per-system harness for `mrs-proover` (CSV of verdicts per proof file) |
| `normalize_proover2026` / `validate_proover2026` / `score_proover2026` / `audit_proover` | Rust normalization, validation, scoring, and status/timing audit for the committed ProoVer corpus |
| `fuzz_proover.sh` | Generate proofs with eprover/vampire on a problem tree, then verify each with `mrs-proover`; surfaces unhandled inference rules and recurring failure reasons |
| `proover_compare.sh` | Run `mrs-proover` over a proof set with each ATP backend in isolation (`--only-mrs` / `--only-eprover` / `--only-vampire`); reports per-backend verdicts and wall times |
| `build_proover_corpus.sh` / `verify_proover_corpus.sh` | Build (network) and verify (offline) the committed deterministic E/Vampire regression corpus; see `docs/PROOVER_HARNESS.md` |
| `fetch_zenodo_corpus.sh` | Download + normalise the Zenodo 19792604 proof-checker benchmark (gitignored under `zenodo-corpus/`) |
| `zenodo_benchmark.sh` | Evaluate `mrs-proover` (optionally Nörgler, `--with-norgler`) on the Zenodo benchmark; checks the original→never-VerifiedBad / falsified→never-VerifiedGood invariants |
| `norgler_compare.sh` | Compare `mrs-proover` vs Nörgler on the committed deterministic corpus |
| `audit_casc_proofs` | Replay archived CASC prover output through strict, MRS-only, and full-ladder checks without rerunning MRS |
| `check_canary_drift.sh` / `mrs-tools check-canary-drift` | Audit canary outcomes and telemetry for include-drift contamination |
| `perf_probe` | The measurement tool behind `perf_probe.sh`: run a fixed-work search and emit a JSON row (`measure`), or append rows to the bank and render a report (`bank`) |
| `mrs_tools` | Shared Rust library/CLI for corpus manifests, paired and fixed-work analysis, clause-selection autosearch, certification summaries, pre-phase analysis, CSV repairs, and the Verus development gates |

Data-oriented tools share the `mrs-bench` library and the `mrs_tools`
subcommands. Bash scripts keep process and campaign orchestration; their shared
`tools.sh` launcher uses `MRS_TOOLS_BIN` when set; otherwise it checks/builds
the release CLI with Cargo when available, falling back to standard target paths
on cargo-less hosts. Benchmark analysis and reporting are built and tested
through the workspace's Rust toolchain.

## Quick start

```bash
# 1. Build mrs and the shared Rust tools in release mode
cargo build --release
cargo build --release -p mrs-bench --bin mrs_tools

# 2. Download problems and axioms (~500 MB)
crates/mrs-bench/setup.sh

# 3. (Optional) Add a competitor binary, e.g. Vampire
cp /path/to/vampire crates/mrs-bench/systems/vampire/bin/vampire

# 4. Run the benchmark (12 s per problem, all default divisions)
crates/mrs-bench/casc.sh --systems mrs,vampire --time 12  # omit ,vampire if not installed

# Use one named mrs schedule across the selected divisions (for example, mq)
MRS_WORKERS=8 MRS_HARDWARE=casc \
  crates/mrs-bench/casc.sh --edition casc-30 --systems mrs --divisions fne \
    --schedule mq --casc-times --jobs 1 \
    --output crates/mrs-bench/results/casc30-fne-mq-240s

# 5. Summarise the latest run
cargo run -p mrs-bench --bin bench_report -- crates/mrs-bench/results/casc-30/<timestamp>/run.csv
```

### Local corpus layout

`setup.sh` normalizes the different upstream archive wrappers into one local
layout, regardless of edition:

```text
problems/<edition>/
├── Axioms/             # edition-local, except for CASC-J12
├── <DIV>/
│   └── <problem>.p
└── lists/
    └── <division>.list
```

Division directories are uppercase; list files are lowercase. Each list is
regenerated from the files directly below its division directory, so setup
also repairs stale or partially migrated local installations. Identical files
from an interrupted migration are deduplicated; conflicting files make setup
fail instead of silently choosing one version. Recreate any path-sensitive corpus
manifest after migrating an already-installed legacy tree.

The harness still accepts legacy `Problems/<DIV>/<DIV>ProblemFiles` layouts
when a caller supplies an external corpus through `CASC_PROBLEMS_ROOT`. Only
corpora installed by `setup.sh` are normalized in place. To check an installed
corpus without running or downloading anything:

```bash
crates/mrs-bench/validate_corpus_layout.sh \
  --edition casc-30 crates/mrs-bench/problems/casc-30
```

A recognized full TPTP distribution can also be used as `CASC_PROBLEMS_ROOT`
for `--subset` runs. Its native `Problems/<domain>/<problem>.p` layout is
resolved by problem ID, while the subset's `DIVISION/problem` label remains the
CASC division used for timeout and MRS schedule selection. Use qualified entries
when selecting more than one division; an unqualified list is ambiguous in this
layout. This mode does not infer an exhaustive CASC division roster from TPTP's
native domains, so supply `--subset`.

`--subset` runs one job per distinct `(division, problem_id)` in the list. It
does not expand historical appearances or preserve edition-specific problem
and axiom variants or per-appearance timeouts. The provisional
`all_casc_*.list` inventories are therefore useful for candidate-ID exploration,
not a validated all-edition campaign; use their appearance and timeout metadata
for an edition-aware run plan.

Among the archive editions supported by `setup.sh`, CASC-J12 is the axiom
exception: it has no edition-local `Axioms/` and requires `TPTP` to point at the
full matching TPTP-v9.0.0 release. Historical all-CASC subset lists can cover
older source editions too. Their roster/manifest does not pin one TPTP release
for every problem, so when a selected problem depends on external `Axioms/`, set
`TPTP` to the full release matching the problem files being resolved; a single
TPTP-v10 root should not be assumed to reproduce every older edition's axiom
version.

## Re-running CASC-29

CASC-29 is the 2023 edition. Its official `Problems.tgz` contains 2,800
selected problems and 2,421 axiom files. The divisions are TNE (100), TEQ
(400), TFI (175), TFE (25), TFN (150), FNE (75), FEQ (425), FNN (100), FNQ
(50), UEQ (300), and SLH (1,000). The archive keeps its divisions and bundled
`Axioms/` tree under `Problems/`; `setup.sh` flattens that historical wrapper to
the canonical local layout described above. Benchmark tools also continue to
accept an externally supplied unmodified historical archive.

Install from the official site, or reuse an existing archive without copying it:

```bash
crates/mrs-bench/setup.sh --edition casc-29

# For an already-downloaded copy:
crates/mrs-bench/setup.sh --edition casc-29 \
  --problems-archive /path/to/Problems.tgz
```

Generate a pinned local answer table from the division classes (the selected
problem files are obfuscated and have no TPTP status headers):

```bash
crates/mrs-bench/systems/reference/fetch_answers.sh --edition casc-29
```

An edition-only `casc.sh` or `certification_campaign.sh` invocation defaults to
the complete 11-division CASC-29 roster. `--casc-times` uses 180 seconds for the
theorem, non-theorem, and equality divisions. CASC-29 SLH has a 30-second CPU
budget; as with CASC-J12, the local harness records and enforces that as a
30-second wall-time proxy. For example:

```bash
MRS_WORKERS=8 MRS_HARDWARE=casc \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-29 --systems mrs --divisions fne,feq,ueq --jobs 1 \
  --output crates/mrs-bench/results/casc-29/mrs-fof-certified
```

MRS supports the FNE/FEQ/UEQ paths directly; THF, TFF arithmetic, and model
finding coverage should be reported separately rather than counted as ordinary
MRS first-order coverage. The complete 2026-12-18 archive is documented in the
[CASC-29 campaign report](../../docs/reports/benchmarks/casc-29-20261218.md):
2,800 rows completed, with 111 FEQ, 37 FNE, and 152 UEQ refutations, all strict
`VerifiedGood`, plus parser and fail-closed self-check observations for the
unsupported divisions.

## Re-running CASC-J12

CASC-J12 is the 2024 edition. Its official selected set has 2,730 problems in
TNE, TEQ, TFI, TFE, TFN, FNE, FEQ, UEQ, SLH, and ICU. Use the official
[selected-problem archive](https://tptp.org/CASC/J12/Problems.tgz), not the
eligible-problems list. The archive is extracted and normalized under the
gitignored `crates/mrs-bench/problems/casc-j12/` directory; its upstream
`Problems/<DIV>/<DIV>ProblemFiles` wrapper is not retained locally:

```bash
crates/mrs-bench/setup.sh --edition casc-j12
```

J12 used **TPTP v9.0.0**. Its CASC directory does not publish an
`Axioms.tgz`; download and extract the full
[TPTP-v9.0.0 distribution](https://tptp.org/TPTP/Distribution/TPTP-v9.0.0.tgz)
separately (about 879 MB compressed / 9.8 GB expanded). Point the benchmark
corpus at the exact J12 archive and the include resolver at that release:

```bash
export CASC_PROBLEMS_ROOT="$PWD/crates/mrs-bench/problems/casc-j12"
export TPTP=/data/TPTP-v9.0.0

# Generate a pinned expected-answer table; local v9.0.0 statuses are preferred.
crates/mrs-bench/systems/reference/fetch_answers.sh \
  --edition casc-j12 --tptp-root "$TPTP"

# All ten selected divisions are the casc-j12 default.
MRS_WORKERS=8 MRS_HARDWARE=casc \
  crates/mrs-bench/casc.sh --edition casc-j12 --systems mrs \
    --casc-times --jobs 1 \
    --output crates/mrs-bench/results/casc-j12/mrs-all
```

`--casc-times` uses 180 s for TNE/TEQ/TFI/TFE/TFN/FNE/FEQ/UEQ, 600 s for ICU,
and the official 30 s CPU budget for SLH as a **30 s wall-time proxy**. The
local harness only enforces wall time, so J12 SLH rows are not directly
comparable to official SLH timing. The run log and metadata record this
limitation. The official time limits are documented in the
[J12 design](https://tptp.org/CASC/J12/Design.html).

This is a retrospective corpus benchmark, not an official CASC result. MRS has
FOF/CNF search paths for FNE/FEQ/UEQ/ICU; its TFF support is partial, including
type erasure, and TFN model finding is limited. THF lowering is not implemented,
so TNE/TEQ and SLH are expected to give up rather than solve their problems.
Report these divisions separately instead of presenting the full-roster count
as full CASC-J12 coverage. `certification_campaign.sh` defaults to the
competition entry point (`mrs-starexec`) and edition-specific CASC time limits;
its strict proof audit runs after search and does not change the search results.
The November 17, 2026 UEQ-only campaign and its include-resolution audit issue
are documented in the
[CASC-J12 UEQ report](../../docs/reports/benchmarks/cert-j12-ueq-2026-11-17.md);
its 147 raw answers should not be quoted as 147 certified proofs.
The separate November 17 FNE campaign produced 46 raw theorems; its latest
fixed local replay certified 41 of 46 under TPTP v10.0.0, with five arithmetic
resource-limit Unknowns and no `VerifiedBad`. The CNF definition-matching gap
at `LCL660+1.005` is fixed in the current kernel work. This is not an exact J12
v9.0.0 audit or canonical score; see the
[CASC-J12 FNE report](../../docs/reports/benchmarks/cert-j12-fne-2026-11-17.md).
For a local division-schedule experiment, explicitly pass `--systems mrs`.
Run the default competition-mode campaign with:

```bash
crates/mrs-bench/certification_campaign.sh \
  --edition casc-j12 --jobs 1 \
  --output crates/mrs-bench/results/casc-j12/mrs-all-certified
```

## `bench_report` binary

```
bench_report <run.csv> [--min-systems <N>]
```

Reads a `run.csv` produced by `casc.sh` and prints:
- Per-division solved count and average solve time per system
- Cross-system disagreements (contradictory SZS answers — soundness flag)
- Polarity violations (wrong SZS polarity for a known-polarity division)

## Portfolio Coverage

`run_strategy_sweep.sh` and `run_codex_sweep.sh` measure individual strategies
with one worker. Their union/set-cover output is diagnostic only: it does not
model the cross-strategy unit-equality pool used by `casc_*` schedules.

Measure the actual cooperative portfolio with the certification campaign. Use
`--portfolio` for explicit base-strategy IDs, or the existing `--schedule` option
for a named schedule. `MRS_SHARED_POOL_INTERVAL` enables equality exchange when
positive and disables it at `0`:

```bash
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=500 \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-30 --systems mrs --divisions feq \
  --portfolio 12,11,10,6,8,1,4,13 --time 30 --jobs 4 \
  --output results/cooperative-feq

# Control run with sharing disabled:
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=0 \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-30 --systems mrs --divisions feq \
  --portfolio 12,11,10,6,8,1,4,13 --time 30 --jobs 4 \
  --output results/cooperative-feq-no-sharing
```

The cooperative result is the portfolio-selection objective. Compare the
shared and no-sharing runs to quantify cooperation separately from strategy
diversity. `failure_detail` records `strategy_ids`, `shared_published`, and
`shared_imported` telemetry for each problem. Each campaign also produces a
strict certification report and `<output>.tar.bz2` archive by default. Pass
`--archive-format tar.gz` to create a gzip-compressed tarball instead.

Named schedules use `--schedule`:

```bash
# Eight-worker FNE/MultiQueue hybrid candidate; repeat with interval 0 as a control.
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=0 \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-30 --systems mrs --divisions fne \
  --schedule casc_fne_mq_hybrid --time-fne 240 --jobs 1 \
  --output results/cooperative-fne-mq-hybrid-no-sharing

# Eight-worker FEQ/MultiQueue hybrid candidate.
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=0 \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-30 --systems mrs --divisions feq \
  --schedule casc_feq_mq_hybrid --time-feq 240 --jobs 1 \
  --output results/cooperative-feq-mq-hybrid-no-sharing

# Diagnose one MultiQueue archetype across the corpus as one full-budget worker.
MRS_WORKERS=1 MRS_SHARED_POOL_INTERVAL=0 \
  crates/mrs-bench/certification_campaign.sh \
  --edition casc-30 --systems mrs --divisions fne \
  --schedule mq_1 --time-fne 240 --jobs 1 --output results/solo-mq-1
```

The `mq_1` … `mq_8` schedules repeat one archetype over the requested workers;
use one worker for an isolated full-budget diagnostic. Compare these diagnostic
results before changing which MultiQueue archetypes the hybrid contains. The
initial `casc_fne_mq_hybrid` composition is an experiment, not a fitted or
validated portfolio. For cooperative comparisons, start with at least two
paired replicates using an identical clean binary on canonical eight-worker
hardware. Add pairs if outcomes disagree or the effect is marginal; two pairs
are a screen, not a significance guarantee.

## Cross-build throughput probe

`throughput_probe.sh` answers "did that change make the engine faster?" without
answering "did that change make the division score better?", which is the
distinction `docs/reports/benchmarks/summary-2026-09.md` §1 insists on. It runs a
fixed problem list for a fixed wall clock per problem and records the search
telemetry the prover already reports, so the measurement is *clauses retired out
of a fixed budget* rather than clauses per second or elapsed time.

The unit matters. LRS prunes the passive queue against the clock, so a run's
clause count depends on how fast the host is, and `fne-2026-09.md` §1 measures a
+-4-problem host band on FNE from clock speed alone. `docs/results/perf/README.md`
makes the same argument for the fixed-work clause-count probe.

```bash
cargo build --release --bin mrs
crates/mrs-bench/throughput_probe.sh target/release/mrs head out.csv 12
```

The default list (`throughput_probe_list.txt`) is a fixed stride over the
checked-in `casc-30` and `casc-j13` UEQ and FNE directories, so it is stable when
the corpus grows and needs no RNG seed. Point the fifth argument at another list to
use a different corpus; each line is `edition/division/problem`, so a list may span
editions. `PROBE_JOBS=2` exists to make running the probe in parallel an explicit
choice — it is not comparable with a sequential run, because two jobs on one core
each retire fewer clauses for the same budget.

Run the probe strictly sequentially, both arms, on one host in one session, and
read the `shares_binary` column before comparing anything. The write-up for the
measurement this was built for is
`docs/reports/benchmarks/redundancy-throughput-2026-10.md`, and it is also where
the reason to run the strict proof checker on any arm whose *step count falls* is
written up: a throughput win that comes from steps the calculus does not license
is faster and unsound at the same time.

## Pre-pass bound probes

`cd_bound_probe.sh` measures a pre-pass in isolation, at its production bounds and
at bounds raised enough to tell "the closure cannot close this fragment" apart
from "the bound stopped it first". It runs the pre-pass alone over one cluster,
sequentially, and reads the pre-pass's own `% SZS detail condensed_detachment=`
line rather than the SZS status. It sets `MRS_CD_ONLY=1`, so the ordinary
portfolio cannot run afterward and be confused with a pre-pass result.

```bash
# Production bounds vs 60x the wall budget and 20x each structural bound.
crates/mrs-bench/cd_bound_probe.sh --div fne --edition casc-30 --time 60 \
    --max-facts 100000 --max-inferences 2000000
```

Any refutation is put through `mrs-proover --strict` with the selected division
as its problem directory before it is counted, and the summary separates
strictly verified pre-pass refutations from unverified claims and the
stop-reason distribution. See
`docs/research/condensed-detachment.md` for the FNE result and how to read it.

## Deferred CASC proof auditing

`casc.sh` preserves every prover stream below the run directory:

```text
raw/<system>/<division>/<problem>.stdout
raw/<system>/<division>/<problem>.stderr
```

The CSV records those paths and SHA-256 hashes. Use the archived output later
without contaminating CASC generation timing:

```bash
cargo run --release -p mrs-bench --bin audit_casc_proofs -- \
  --run crates/mrs-bench/results/casc-30/<run> \
  --problems-dir crates/mrs-bench/problems/casc-30 \
  --checks strict,mrs,ladder \
  --strict-time 30 --mrs-time 10 --ladder-time 30 \
  --ladder-workers 8 --jobs 1 \
  --output crates/mrs-bench/results/casc-30/<run>/proof-audit
```

`--checks` accepts any non-empty comma-separated subset of `strict`, `mrs`,
and `ladder`. The audit checks all selected policies against one normalized
proof and writes `proof-audit/audit.csv`. It never calls MRS. The report is
resumable, writes `proof-audit/audit-summary.txt` as a per-division ASCII
console report, and can be imported after the original CASC results:

```bash
cargo run --release -p mrs-codex -- \
  --db codex-casc30.db \
  --import-proof-audit crates/mrs-bench/results/casc-30/<run>/proof-audit/audit.csv
```

## Adding a new system

Create `crates/mrs-bench/systems/<name>/invoke.sh` with this interface:

```bash
# Usage: invoke.sh <problem_path> <time_limit_secs>
# Must print "% SZS status <Status> for <problem>" to stdout.
```

`casc.sh` auto-discovers all directories under `systems/` that contain an executable `invoke.sh`.

## Generating a proof corpus for `mrs-proover`

`fuzz_proover.sh` runs a proof generator (eprover or vampire) on every problem in a directory, then verifies each resulting proof with `mrs-proover`. Designed to scale from the tiny in-tree `problems/` directory to the full TPTP-v9 FOF library on a multi-core machine.

```bash
# Smoke test on the in-tree problems/ directory:
crates/mrs-bench/fuzz_proover.sh --jobs 8

# Full TPTP-v9 FOF library, 64 workers, with eprover:
crates/mrs-bench/fuzz_proover.sh \
    --problems-dir /data/TPTP-v9.0.0/Problems \
    --generator eprover --jobs 64 --time 30 \
    --output /data/proover-corpus-eprover

# Same with vampire:
crates/mrs-bench/fuzz_proover.sh \
    --problems-dir /data/TPTP-v9.0.0/Problems \
    --generator vampire --jobs 64 --time 30 \
    --output /data/proover-corpus-vampire
```

When `--problems-dir` is overridden, the default `--pattern` becomes `*+*.p` (TPTP's filename convention for FOF problems). Override with `--pattern '*.p'` for a flat directory of any-dialect problems.

The script writes a `run.csv` plus prints two summary tables at the end: top unhandled inference rules (`Unknown` rows) and top recurring `VerifiedBad` reasons. Both are the highest-leverage signals for prioritising verifier work.

## Reproducible ProoVer 2026 corpus

The committed `proover-corpus/Proover2026/` directory contains exactly 100
official PRV fixtures. Its `manifest.tsv` records the valid/evil classification
and scoring policy, `metadata.toml` records corpus/toolchain/reproduction
metadata, and `SHA256SUMS` covers all corpus and metadata files.

Normalize or refresh it with the parser-backed Rust tool, then validate it offline:

```bash
nix develop -c cargo run -p mrs-bench --bin normalize_proover2026 -- \
  crates/mrs-bench/proover-corpus/Proover2026 --restore-sources --clean-source
nix develop -c cargo run -p mrs-bench --bin validate_proover2026 -- \
  crates/mrs-bench/proover-corpus/Proover2026
```

The evaluator consumes that manifest rather than maintaining a second hardcoded
classification list:

```bash
nix develop -c cargo run -p mrs-bench --bin score_proover2026 -- \
  crates/mrs-bench/proover-corpus/Proover2026 \
  --proover target/release/mrs-proover \
  --output results/proover-2026.tsv
```

The Rust audit runner records separate MRS and verifier timings and exits with
distinct codes: `1` infrastructure failure, `2` confirmed bad proof, `3`
unknown/timeout, and `4` parse error.

```bash
nix develop -c cargo run -p mrs-bench --bin audit_proover -- \
  --list exhaustive_fof_non_theorems.list \
  --tptp "$TPTP" \
  --mrs target/release/mrs \
  --proover target/release/mrs-proover \
  --output reports/soundness-audit.csv
```
