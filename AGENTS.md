# AGENTS.md

Quick-start context for AI agents working in this repo.

## Agent Workflow Constraint
Do not use the `explore` or `general` subagents (`subagent_type: "explore"` or
`subagent_type: "general"`) in this repository; they may not terminate. Use
bounded direct searches and file reads, or another explicitly requested tool,
instead.

This project intentionally has no Python tooling/runtime dependency. Do not add
Python scripts or require Python in CI; implement repository tooling with the
existing Rust tools or shell utilities unless the user explicitly approves a
change to this policy.

## Rust Module Layout
Do not add `mod.rs` files. Use `foo.rs` as a module root and `foo/bar.rs` for
its child modules (for example, `src/tooling.rs` with
`src/tooling/prephase.rs`).

## 1. NixOS WSL Development Environment (SOTA)
The host environment is **NixOS running inside Windows Subsystem for Linux (WSL)**.
- Traditional FHS assumptions do NOT apply. Files and libraries are versioned under `/nix/store/` instead of `/lib` or `/usr/include`.
- This project uses **Nix Flakes** (`flake.nix`) and **direnv** (`.envrc`) to declare its development dependencies (including Rust compiler stable 1.100.1, cargo, clippy, rustfmt, rust-analyzer, pkg-config, git, cargo-nextest, `ripgrep`, `fd`, and `jaq`).

### Tooling Preferences
- Prefer the harness's dedicated file tools (`glob`, `grep`, `read`, and `patch`) for repository search, inspection, and edits when they fit the task.
- For shell-based file discovery and content search, use `fd` and `rg` (`ripgrep`). Use `jaq` for ad hoc structured-data queries over JSON, YAML, TOML, CBOR, or XML.
- Keep `jq` for existing commands that explicitly invoke it; check compatibility before replacing `jq` in scripts with `jaq`.
- Avoid defaulting to `sed` or `perl` for source edits when a patch or purpose-built tool is clearer. Use shell transformations when they are the simplest fit for a one-off task.

### Execution Rule (Critical)
Because your native agent `bash` or terminal execution tool starts in a raw shell that does not automatically load `direnv`, prefer wrapping compilation, testing, and development commands in the Nix environment when `nix` or `direnv` is available.

- **Preferred:** Nest commands inside `nix develop` or `direnv exec`:
  ```bash
  # Option A (Preferred):
  nix develop -c cargo check
  
  # Option B:
  direnv exec . cargo check
  ```

- **Fallback:** If neither `nix` nor `direnv` is installed or available in the
  execution environment, use the installed Rust toolchain directly (for
  example, `cargo check`, `cargo clippy --all -- -D warnings`,
  `cargo fmt --all --check`, and `cargo test --workspace`). Do not treat the
  missing wrappers alone as a reason to skip verification or block a commit.
  Report that the direct-Cargo fallback was used, and resolve any missing
  toolchain or dependency errors normally.

### Non-NixOS systems
When working on a non-NixOS host that has the project's Rust toolchain and
dependencies installed directly, use Cargo commands without the Nix wrapper
(for example, `cargo check` and `cargo test --workspace`). The Nix wrappers
above are required for this NixOS WSL environment; they are not a requirement
for ordinary Linux/macOS development hosts.

---

## 2. Commit and Verification Policy (Strictly Enforced)
To maintain the highest repository standards, any AI agent working in this workspace must adhere to the following rules:

1. **Pre-Commit Verification**: Every single code change and commit must be completely clean and fully validated. Before creating any commit, run and pass the following checks with zero errors or warnings. Use the Nix-wrapped form when available; if neither `nix` nor `direnv` is available, run the equivalent direct Cargo command:
   - **Check**: `nix develop -c cargo check`
   - **Lints**: `nix develop -c cargo clippy --all -- -D warnings`
   - **Format**: `nix develop -c cargo fmt --all --check`
   - **Tests**: `nix develop -c cargo test --workspace`

   Direct-Cargo fallback forms:
   - `cargo check`
   - `cargo clippy --all -- -D warnings`
   - `cargo fmt --all --check`
   - `cargo test --workspace`

   These wrappers are local developer/CI verification commands. Do not add
   `nix develop` invocations to runtime or benchmark scripts: those scripts
   must work on ordinary Linux hosts that provide Cargo/Rust but do not install
   Nix. Script-triggered builds should invoke `cargo` directly; developers in
   this NixOS WSL workspace can source `.envrc`/use `direnv` before running them.

2. **Git Commits**: You are permitted to create Git commits autonomously to checkpoint stable stages of development. Ensure the commit messages conform to the repository's convention (e.g., `feat: ...`, `fix: ...`, `refactor: ...`).

3. **No Pushing**: You are **strictly forbidden from pushing** commits to the remote tracking branch or any remote repositories. Never run `git push`.

4. **Permission Model**: OpenCode permissions are set to `"allow"` inside `~/.config/opencode/opencode.json` to streamline the agent flow. You do not need to ask for permission before running wrapped bash commands.

---

## 3. What this is

`mrs` is an automated theorem prover in Rust targeting the CASC competition. It reads **TPTP** problem files and outputs **SZS/TSTP**-formatted results. It employs a **parallel strategy portfolio scheduler** running a **superposition calculus** within a **given-clause loop**, augmented by **AVATAR** (using CaDiCaL) for advanced clause splitting and **cross-strategy clause sharing**.

### Formal superposition checker

The Verus project is a first-class component at
`formal/superposition-checker/`, developed alongside the Rust workspace and
checked by regular CI. It is not a Cargo crate. Its verified scope includes
first-order inference replay and supported CNF proof DAGs. The bounded adapter
in `mrs-proof-kernel::verus` supports shadow and opt-in dual checking; it does
not replace default certification. The theorem covers decoded IR, while TPTP
lowering and the host bridge remain trusted. The c502 fixture is a local-step
regression, not certification of the complete archived proof. Current scope is
defined by `formal/superposition-checker/ASSURANCE.md` and `supported-rules.json`.
The checked-in `formal/superposition-checker/verus-toolchain.json` records the
reproducible Verus version/toolchain and asset checksum. CI uses that same
checked-in pin for verification and runtime-build jobs; it does not resolve a
release dynamically or generate a per-run manifest.

Use the isolated Verus Nix shell (separate from the workspace Rust 1.100.1
toolchain):

```bash
nix develop .#verus -c formal/superposition-checker/install-verus.sh  # one-time install
nix develop .#verus -c formal/superposition-checker/verify.sh
```

`VERUS=/path/to/verus formal/superposition-checker/verify.sh` can select an
already installed binary. The `verus` shell uses a separate `RUSTUP_HOME` and
`CARGO_HOME` by default, so installing Verus's required Rust 1.100.1 toolchain
does not alter the workspace Rust 1.100.1 toolchain. The verifier release and its
required Rust toolchain are pinned separately. Changes to the formal
specification, executable checker, toolchain pins, or archived fixtures must
keep this verification gate passing.

GitHub Actions runs on ordinary Ubuntu runners: workspace Rust checks use
installed Cargo directly, and the Verus installer/verifier scripts run without
Nix there. Set `VERUS_TOOLCHAIN_FILE` to select a manifest other than the
checked-in default.

## 4. mrs-tptp

Zero-copy TPTP parser built with [winnow](https://crates.io/crates/winnow). Lives at `crates/mrs-tptp/`; crate name `mrs-tptp`. The AST borrows `&str` slices directly from the input — no per-token allocation. Single library crate, edition 2024.

**Supported dialects:** CNF, FOF, TFF, TCF, THF, TXF, NXF/NHF.

**Feature flags** (both off by default; `mrs` uses neither):

| Flag | Effect |
|------|--------|
| `cancellation` | Cooperative parse cancellation via `set_cancel_flag` / `clear_cancel_flag` |
| `owned` | `OwnedTPTPProblem` / `parse_tptp_file` — owns its data, no lifetime parameter |

**Key public API used by `mrs`:**

| Symbol | Description |
|--------|-------------|
| `parse_tptp(input: &str)` | Parse a full problem into `TPTPProblem<'_>` |
| `TPTPIterator::new(input)` | Streaming iterator, one `TPTPInput` per item |
| `TPTPInput::{Formula, Include}` | Variants yielded by the iterator |
| `AnnotatedFormula::{FOF, CNF, TFF, …}` | Enum over dialect-specific annotated formulas |
| `FormulaRole` | `Axiom`, `Conjecture`, `NegatedConjecture`, `Type`, `Definition`, … |
| `ParseError` | Carries byte offset; `.line()`, `.column()`, `.snippet()` helpers |

**Testing:**

```bash
nix develop -c cargo test -p mrs-tptp                    # unit + integration tests
nix develop -c cargo test -p mrs-tptp parser_tests       # integration tests only
nix develop -c cargo test -p mrs-tptp -- --nocapture     # see stdout

nix develop -c cargo run -p mrs-tptp --example parse_file
nix develop -c cargo run --release -p mrs-tptp --example parse_folder -- /path/to/TPTP --timeout 5000 --threads 4
```

Integration tests live in `crates/mrs-tptp/tests/`: `parser_tests.rs`, `non_classical_tests.rs`, `syn000_tests.rs`, plus `tests/resources/` fixtures.

## 5. Toolchain

- Rust edition **2024**, resolver **3** — requires stable ≥ 1.85.
- Check version: `nix develop -c rustup show`. Update if needed: `nix develop -c rustup update stable`.

## 6. Developer commands

```bash
nix develop -c cargo build                          # debug build
nix develop -c cargo build --release                # release (use for benchmarking)
nix develop -c cargo check                          # fast type-check, no output
nix develop -c cargo clippy --all                   # lint (always run before committing)
nix develop -c cargo fmt --all                      # format (always run before committing)
nix develop -c cargo fmt --all --check              # CI-style format check

nix develop -c cargo test --workspace               # all tests
nix develop -c cargo test -p mrs-search             # single crate
nix develop -c cargo test -p mrs-calculus resolution  # single test (substring match)
nix develop -c cargo test -p mrs-search -- --nocapture  # show stdout

# Run the binary on a TPTP problem file
nix develop -c cargo run -- problems/socrates.p
nix develop -c cargo run --release -- problems/pel1.p
# Expected output: lines starting with "% SZS status ..."

# Pick a non-default strategy schedule
nix develop -c cargo run --release -- --schedule fast problems/socrates.p
nix develop -c cargo run --release -- --list-schedules
```

### Measure search speed on this host

`crates/mrs-bench/perf_probe.sh` runs a **fixed amount of work** (an
iteration-counted clause ceiling, not a wall clock) on a generated clause set,
for both a `native` and a `haswell` build, and appends the result to
`docs/results/perf/bank.tsv` with a dated report. Work is what makes two hosts
comparable: a "run it for 30 s and count clauses" number is not, because the
search is wall-clock sensitive. The whole probe is capped at 12 GiB. A CPU that
cannot run the `haswell` build (pre-Haswell) measures `native` only, and the
probe **refuses** a worker count the 12 GiB ceiling cannot hold — 24 workers
under the default `rlimit-as` — so a wide host needs an explicit `--workers`.

```bash
crates/mrs-bench/perf_probe.sh              # measure, bank, and report (~3 min)
crates/mrs-bench/perf_probe.sh --no-bank    # measure only
crates/mrs-bench/perf_probe.sh --help
```

It calls `cargo` directly rather than through `nix develop`, so `direnv exec .`
(or a loaded shell) must already provide the toolchain. Method and comparability
rules: `docs/results/perf/README.md`.

---

## 7. CLI flags

| Flag | Default | Description |
|------|---------|-------------|
| `--time <seconds>` | `30` | Wall-clock time limit |
| `--hardware <mode>` | `adaptive` | Hardware profile: `casc` (8 workers, 128 GB, never auto-adapted), `casc-sim` (that plus a CPU pin to 8 physical cores, an `RLIMIT_AS` ceiling, and a wall clock extended past the CASC limit), or `adaptive` (fit the host). `MRS_HARDWARE` sets it for a whole harness run. See §11 for what each is for and what its numbers mean. |
| `--sim-time-factor <mult\|0\|unbounded>` | `2` | casc-sim only: multiple of the CASC wall clock to keep searching after, or `0`/`unbounded` to drop the wall clock and let the resource ceilings decide. The run records where it stood at the CASC limit either way. |
| `--workers <N>` | per hardware mode | Max parallel search threads. Overrides the mode, so `casc --workers 2` really runs 2 workers. Sharing is disabled unless `MRS_SHARED_POOL_INTERVAL` is positive. Use `--workers 1` to isolate a sequential strategy without sibling contention or sharing. This is not a determinism guarantee: wall-clock LRS and deadlines still depend on host timing. Fixed-work diagnostics require fixed pruning budgets, stable tie-breaking/seeds and trajectory comparison. |
| `--strategy <N>` | — | Run exact base strategy `N` (1–15) from the selected CASC division schedule for the full budget; diagnostic solo coverage only. |
| `--portfolio <IDs>` | — | Run an explicit cooperative portfolio, e.g. `12,11,10,6,8,1,4,13`; one ID is required per worker. Set `MRS_SHARED_POOL_INTERVAL` to a positive value to enable shared equality exchange. |
| `--schedule <name>` | `casc` | Strategy schedule; see registry below |
| `--auto-schedule` | — | Rule-based division detection (EPR/UEQ/FNE/FEQ) picks the matching `casc_*` portfolio; an explicit `--schedule` wins. Replaces the retired ML schedule classifier (`--ml-schedule` is a deprecated alias). |
| `--list-schedules` | — | Print known schedule names and exit |
| `--fast` | — | Deprecated alias for `--schedule fast` |
| `--log-ml-data <dir>` | — | Write labeled clause traces after a refutation; **needs `ml` feature build** to actually log |
| `--ml-log-csv` | — | Trace format: CSV instead of wincode |
| `--ml-weights <file>` | — | Load Burn model weights for ML-guided selection; **needs `ml-guidance`**, defaults schedule to `ml` |
| `--quiet` | — | Suppress non-SZS stderr; **requires `proover` feature** |
| `-` (positional) | — | Read TPTP from stdin; **requires `proover` feature** |
| `--certify-ordered` | — | Diagnostic bounded function-free EPR ordered-resolution certification; use with `--workers 1 --strategy N`; unsupported inputs return `GaveUp` |
| `--self-check` / `--no-self-check` | on | Strict kernel certification of candidate refutations is the **default** (async, oversubscribed; no reserve worker). Up to 2 isolated checkers race (smallest queued proof first, first certified wins, losers cancelled) so one pathological candidate cannot FIFO-block sibling proofs; admission reserve scales with proof size (100 ms + bytes/32 MiB, capped at 2 s) instead of a fixed 2 s. Archive simulation over the latest casc-j12/j13/30 campaigns estimated ~0.5% of strictly auditable solves lost to deadline truncation; the local recomputation and tail anatomy are in `docs/reports/benchmarks/pathological-verification-casc-2026-12-13.md` (~1% of solves pre-fix on casc-30/j13, ~1 point/division/campaign). Raw-emission campaigns must pass `--no-self-check` explicitly. The CASC EPS harness (`invoke.sh` EPS branch) passes `--no-self-check` to preserve its dual-track behaviour; `MRS_SELF_CHECK=0` selects the raw control arm in `invoke.sh` |
| `--pre-phase` | — | Force-enable the default pre-phase router if `MRS_PREPHASE=0` was set. It measures the problem and — **only when no explicit `--schedule`/`--strategy`/`--portfolio` was named** — lets the routed plan replace the portfolio; `--auto-schedule` does not block it. |
| `--pre-phase-only` | — | Analyse, print, and exit without searching. For auditing a routing decision |
| `--pre-phase-probe` | — | Also run the bounded search-behaviour probe and print its trajectory; report-only unless probe modulation is explicitly enabled |
| `--pre-phase-probe-modulate` | — | Run the bounded probe and let its fixed-work queue trajectory refine only the routed LRS profile. Structural boundary modulation is default-on for active pre-phase routes (`MRS_PREPHASE_MODULATION=0` restores historical boundaries); explicit schedules remain report-only. `MRS_PREPHASE_PROBE_MODULATION=1` is equivalent, and `MRS_PREPHASE_PROBE_SPREAD=uniform\|single\|alternating` controls worker distribution |
| `--list-rules` | — | Print the pre-phase routing table, one row per rule, with each row's conditions, order and a calibrated/prior flag |

Named schedules live in `mrs_search::strategy::named` (`crates/mrs-search/src/strategy/named.rs`):

| Name | Strategies | Use case |
|------|------------|----------|
| `casc` (aliases `default`, `casc_feq`) | 16-strategy portfolio (15 active + 1 diagnostic) | CASC competition; default behavior |
| `casc_fne` / `casc_feq` / `casc_ueq` / `casc_epr` / `casc_eps` / `casc_epu` / `casc_icu` | one strategy per worker (scales with `--workers`); candidate orders informed by solo sweeps and validated cooperatively | division-tuned portfolios; see §"CASC Hardware & --casc Decision Rule" for how to optimise |
| `fast` | 1 KBO `AgeWeight(5)+AllNegative` | Sub-second ATP queries (e.g. `mrs-proover` backend) |
| `mini` | 3-strategy compact portfolio | 1–5 s budgets |
| `ml` (alias `ml_feq`), `ml_fne`, `ml_ueq`, `ml_epr` | ML-guided variants | require `ml-guidance` build + `--ml-weights`; degrade to weight-based selection otherwise |

The `casc` portfolio runs strategies 1–9 (KBO/LPO baseline, ~88% of budget) and 10–15 (new heuristic strategies, ~12% combined).  A 16th diagnostic strategy is always present but gets `Duration::ZERO` in
normal runs; use `MRS_SINGLE_STRATEGY=16` to run it alone for the full budget.

Strategies 10–15 use the `ClauseWeightFn` and `sos_depth` fields of `SearchConfig`:
- **s10**: SOS (selection + inference level, `sos_depth=100`) + AgeWeight(12) + AllNegative + KBO
- **s11**: `ConjSymbolBoost` + AgeWeight(6) + AllNegative + KBO
- **s12**: `HornHeuristic` + AgeWeight(5) + AllNegative + KBO (no AVATAR, no weight cap)
- **s13**: `FunctionWeightPenalty` + SOS + AgeWeight(5) + AllNegative + KBO
- **s14**: `ConjSymbolBoost` + SmallestFirst + All + KBO (no AVATAR, weight cap 100)
- **s15**: `SymbolWeight` + AgeWeight(4) + AllNegative + KBO (no AVATAR, no weight cap)

The `AgeWeight(n)` ratio means: every n-th iteration picks by age (FIFO), all others by weight.
Higher n = more weight-biased; lower n = more age-inclusive (broader exploration).

To add a new schedule: implement a constructor in `strategy::named`, then add its name to `ALL` and the `by_name` match. `default_schedule()` must stay synonymous with `casc` so unflagged CASC runs are unaffected.

---

## 8. Root crate features

| Feature | Off-by-default | Effect |
|---------|----------------|--------|
| `proover` | yes | Enables `--quiet` and stdin (`-`); used by `mrs-proover`'s in-process `MrsAtp` backend. Build with `nix develop -c cargo build --release --features proover --bin mrs`. |
| `ml` | yes | Enables ML trace logging (`--log-ml-data`); pulls `mrs-core/ml` + `mrs-search/ml-guidance` (Burn, wincode). Used by `crates/mrs-bench/collect_ml_data.sh`. |
| `ml-guidance` | yes | Same flags as `ml`; enables in-process inference with `--ml-weights`. |

`--schedule`, `--list-schedules`, `--workers`, and `--fast` are **unconditional** — they work in any build. The `--log-ml-data`/`--ml-weights` flags parse in any build but are no-ops (with a warning for `--ml-weights`) without the `ml`/`ml-guidance` features.

---

## 9. Workspace layout

```
mrs/                  ← workspace root AND the binary crate (src/main.rs)
├── src/
│   ├── main.rs       ← CLI entrypoint; orchestrates the full pipeline
│   ├── lowering.rs   ← TPTP AST → mrs-core types
│   └── include.rs    ← resolves TPTP %include directives
├── crates/
│   ├── mrs-core/     ← Term, Formula, Clause, Literal, Substitution, SymbolTable
│   ├── mrs-szs/      ← SZS status enum + formatting
│   ├── mrs-cnf/      ← clausification: NNF, Skolemization, definitional CNF
│   ├── mrs-unify/    ← Robinson unification + matching
│   ├── mrs-calculus/ ← inference rules, KBO/LPO ordering, literal selection
│   ├── mrs-index/    ← discrimination tree indexing (indirect dep via mrs-search)
│   ├── mrs-proof/    ← proof extraction + TSTP output
│   ├── mrs-search/   ← given-clause loop, clause weighting, strategy scheduler
│   ├── mrs-tptp/     ← TPTP parser
│   ├── mrs-proover/  ← TSTP proof verifier (ProoVer 2026 entry); see crates/mrs-proover/README.md
│   ├── mrs-train/    ← offline GPU training for ML-guided clause selection (Burn); see crates/mrs-train/README.md
│   └── mrs-bench/    ← CASC benchmark harness (casc.sh, setup.sh) + bench_report and categorize_tptp binaries
└── problems/         ← curated TPTP .p files for manual testing (not wired into cargo test)
```

The root `Cargo.toml` is both `[workspace]` and `[package]` — valid but unusual.

---

## 10. Architecture notes

- **Strategy portfolio:** 15 active strategies run **in parallel**. When `MRS_SHARED_POOL_INTERVAL` is positive they share a pool of derived unit equalities; sharing is disabled by default. A 16th diagnostic strategy (`MRS_SINGLE_STRATEGY=16`) gets `Duration::ZERO` in normal runs.
- **Pre-phase:** on by default. It replaces the portfolio with the routed plan unless an explicit `--schedule`, `--strategy`, or `--portfolio` is named. `--auto-schedule` is compatible with active routing. Set `MRS_PREPHASE=0` for the legacy static default schedule; `--pre-phase` forces it back on for a particular run. See §12.
- **Default time budget:** 30 seconds; overridable with `--time <seconds>`.
- **LRS (Limited Resource Strategy):** every 100 given-clause iterations, the prover estimates the remaining iteration budget from `elapsed/iteration` and prunes the passive queue to that size (min 2000). This prevents memory explosion and teardown latency on hard problems. Set `TRACE_LRS=1` to see per-prune log lines on stderr.
- **Refutation-based:** conjectures are negated before search. A problem with no `conjecture` role checks satisfiability (outputs `Unsatisfiable`/`Satisfiable`).
- **TSTP proof output** only on `Refutation`; other statuses produce only the SZS status line.

---

## 11. CASC Hardware & `--casc` Decision Rule

> **This section is permanent policy. Do not remove or weaken it.**

**CASC competition hardware is exactly 8 CPU cores.** Every entry at CASC runs
with a wall-clock time limit (240 s for FEQ/FNE/UEQ, 120 s for EPS/EPU) on a
machine with 8 physical cores. All portfolio design, strategy selection, and
time-budget arithmetic **must treat 8 as the canonical core count**.

### Canonical hardware, and the modes that reproduce it

| | CASC entry | `--hardware casc` | `--hardware casc-sim` | `--hardware adaptive` (default) |
|---|---|---|---|---|
| workers | 8 | **8**, never auto-adapted | **8** | one per usable physical core, bounded by memory |
| memory allowance | 128 GB | **128 GB** | **128 GB**, plus `RLIMIT_AS` | 80 % of currently available RAM, cgroup-aware |
| CPU set | 8 physical cores | unrestricted | **pinned to 8 physical cores** (all SMT siblings of each) | unrestricted |
| wall clock | the per-division limit | the per-division limit | the limit, then **2× longer** (`--sim-time-factor`, `0` = until a resource cap) | the caller's `--time` |

- **`casc` is the honest setting for any number meant to be compared against
  CASC results.** It never grows to the host, so a 64-core box cannot quietly
  hand a schedule tuned for 8 cores sixteen workers. On a host with fewer than 8
  usable physical cores it warns and continues, and says so on the `% Hardware:`
  line, which every run prints.
- **`casc-sim` is for developing away from the competition machine.** It makes
  the constraint real rather than nominal: the process is pinned, its address
  space is capped, and it keeps searching past the CASC wall clock so a
  memory-bound failure surfaces instead of being recorded as a timeout. Each run
  reports where it stood when it crossed the CASC limit
  (`casc_limit_passed_ms=… state_at_casc_limit=…`), which is what separates "would
  have timed out at CASC" from "got past the CASC limit and then ran out of
  memory". Concurrent jobs all pin to the same 8 cores, so `--jobs N` behaves like
  N problems sharing one CASC machine — which is what the W8J2 runs did.
- **`adaptive` is for development and for benchmarking on a large box**, where
  the only question is whether a problem can be solved at all. It is not a CASC
  number and must never be reported as one.

Physical cores, not logical CPUs, throughout: SMT siblings add no capacity, so
pinning 8 logical CPUs would be simulating 4 cores. `casc` and `casc-sim` also
report `effective_mem_mb` and warn when the host has less RAM than the allowance,
because a limit above what the box can supply is not a limit.

A run that stops on a resource ceiling says which one — memory, term bank,
processed clauses or passive queue — in `% Resource limit:` and in the
`resource_reason=` field of the `% SZS detail` line the harness grades.

### Goal

Maximize the number of CASC problems solved across all entered divisions
(FEQ, FNE, UEQ, EPS/EPU). The competition `invoke.sh` already routes each
problem to the correct per-division schedule (`casc_feq/fne/ueq/epr`).
The question is whether those division schedules are optimal for 8 cores.

> **EPS exception — do not run the portfolio-optimisation workflow.** EPS asks
> for `Satisfiable`; the ordinary portfolio cannot make that claim, even when
> its clause set saturates, because completeness of the general search path is
> not established. EPS results come from the certified track. On the canonical
> shape (8 workers, 8 physical cores, `jobs=1`, campaign at `c07cac9`), the
> portfolio produced a definitive status on only 2 of 100 problems, both also
> answered by the certified track, and added 0 unique solves. A Nov 23 StarExec
> auto-schedule run (`~/campaign-casc-30-eps-J1-02-20261123`) emitted two raw
> `Satisfiable` statuses without concurrent certifier tracking, but neither emitted
> a model certificate or earned model credit. This is a raw-status observation, not
> EPS portfolio coverage evidence or a theoretical ceiling. Thus
> solo set-cover and the ordinary cooperative portfolio do not optimize EPS
> coverage. Focus EPS work on the certified path and grounding tiers; see
> `docs/reports/benchmarks/eps-2026-09.md` and
> `docs/reports/benchmarks/cert-30-eps-2026-11-23.md`.

> **December 14/16, 2026 benchmark reference point:** use the complete
> `campaign-casc-j12-20261216`, `campaign-casc-j13-20261216`, and
> `campaign-casc-30-20261214` archives for production/self-check raw and strict
> comparisons. J12/J13 use dirty producer commit
> `30f498172a9b0be2444bf2a85f2a784e00f9ffa8`; C30 uses dirty producer commit
> `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b`. The current accepted totals are
> J12 307/307 (FEQ 110, FNE 48, UEQ 144, ICU 5), J13 248/248 (FEQ 70, FNE 37,
> UEQ 141), and C30 327/327 refutations (FEQ 110, FNE 48, EPU 17, UEQ 148,
> ICU 4; EPS emitted no decisive model answer). The J12 and C30 bundled audits
> are clean. The J13 bundled audit used a pre-fix checker and records 8 MGT
> `$distinct` `VerifiedBad` rows plus one `LAT157-1` `Unknown`; targeted current
> strict replay accepts all 9, so preserve this audit qualification rather than
> treating the archived CSV as a clean manifest. J12/J13 ran on 8 physical
> cores; C30 ran 8 workers on a 16-physical-core host. None is a clean-HEAD or
> official CASC score. The December 11 raw-emission set remains historical
> high-water/comparison evidence, not the active reference. See
> `docs/reports/benchmarks/casc-2026-12-16-reference.md`.
>
> **UEQ historical numbers — do not quote superseded/unsound runs as current scores.**
> Historical unverified snapshots in `codex.db` (such as 257/400 for CASC-J13
> and 222/300 for CASC-30) were derived from an older engine whose AC fallback
> permitted invalid substitutions. A separate strict audit of the archived
> `campaign-cascj13-clean-unsound` run rejected 82 of its 114 proofs as
> `VerifiedBad`; this does not audit the specific `codex.db` 257/400 or 222/300
> snapshots and supplies no corrected score (see UI-1 in
> `docs/policies/unresolved-issues.md`, `docs/CERTIFICATION_STATUS.md`, and
> `docs/reports/benchmarks/ueq-soundness-regression-2026-10.md`). **CASC-J12
> UEQ observations:** the 2026-11-17 campaign returned 147/300 raw
> `Unsatisfiable`; its original strict audit had 97 `VerifiedGood` and 50
> `Unknown` from missing TPTP `Axioms/` includes. At producer commit `9c10581`
> the audit child overrode `TPTP` with the selected-problem directory; commit
> `637f396` fixes the override. A kernel fallback also closed the `LAT171-1`
> c379 replay gap: an initial TPTP v9.3.1 replay verified 49/50, then a fresh
> checker replayed all 50 after the regression-tested fallback. The fixed audit
> was rerun on 2026-11-19 against the exact J12 corpus and TPTP v9.0.0: all
> **147/147** proofs are `VerifiedGood`, with 0 `VerifiedBad`, 0 `Unknown`, and
> 0 verifier timeouts. Its identity's run-CSV and problem-corpus digests match
> the archived run.
>
> A separate 2026-11-18 UEQ run returned **144/300 raw `Unsatisfiable`**, and
> its bundled strict audit reports **144/144 `VerifiedGood`**, 0 `VerifiedBad`,
> and 0 `Unknown`. It had one `ResourceOut` (`LAT183-10`) at 54,198 MB effective
> memory. The audit used TPTP v10.0.0 (the library tree is not hash-bound), not
> an exact J12 v9.0.0 re-audit. Compared with November 17, 143 solves are
> common, four are November 17-only, and one is November 18-only; the six row
> status changes are an unpaired observation, not a schedule or source effect.
> Both producer trees were dirty and both 16-physical-core hosts were below the
> 131,072 MB allowance: November 17 had 108,816 MB effective memory, while
> November 18 had 54,198 MB. Neither campaign is a canonical CASC score. See
> `docs/reports/benchmarks/cert-j12-ueq-2026-11-17.md` and
> `docs/reports/benchmarks/cert-j12-ueq-2026-11-18.md`. These separate J12
> observations do not replace the CASC-J13 observations below.
> **Separate CASC-J12 FNE observation (2026-11-17):** the 75-row run produced
> 46 raw `Theorem` answers. The archived audit had 9 `VerifiedGood` and 37
> `Unknown` because the audit child lost its `TPTP` library root; commit
> `637f396` removes that override. The first local TPTP v10.0.0 replay had
> 40/46 `VerifiedGood`, with `LCL660+1.005` still Unknown on CNF definition
> matching. The mode-major fold let the smaller `c28` definition mask the
> overlapping `c21` body needed by `c162`. The kernel's goal-rooted dependency
> fold plus bounded citation-order fallbacks now certifies that step; the final
> replay has 41/46 `VerifiedGood`, 5 `Unknown` (all arithmetic evaluation
> resource limits), and 0 `VerifiedBad`; it also retains `LCL642+1.010` and
> `SYN938+1` as `VerifiedGood`. This is not an exact J12 v9.0.0 audit
> or a canonical score: the
> producer was dirty, and its 16-physical-core host had 54,198 MB effective
> memory against the 128 GiB allowance. See
> `docs/reports/benchmarks/cert-j12-fne-2026-11-17.md`; the raw November 13 vs.
> November 17 solve-time comparison is not a matched speedup measurement.
> **Complete CASC-J12 campaign observation (2026-11-18–19):** the complete 800-row
> campaign across FEQ (425), FNE (75), and UEQ (300) completed with 302 raw solves
> (FEQ 116, FNE 45, UEQ 141) and 293 strictly verified refutations (FEQ 111,
> FNE 41, UEQ 141), with 9 `Unknown` and 0 `VerifiedBad`. All 302 refutations emitted
> proof bodies; zero rows ended in SIGKILL or search error. This provides the first
> FEQ baseline on CASC-J12. The dirty producer ran on an 8-core host (`mtsdev01`,
> 81,897 MB effective memory vs 128 GiB allowance). The strict audit used TPTP
> v10.0.0, so this is not an exact J12 v9.0.0 re-audit. See
> `docs/reports/benchmarks/cert-j12-full-2026-11-18.md`.
> **November 23 full CASC-J12 replicate observation:** the complete 800-row campaign
> produced 304 raw solves (FEQ 117, FNE 45, UEQ 142). Its bundled strict audit reported
> 292 `VerifiedGood`, 9 `Unknown`, and 3 `VerifiedBad` in FEQ (`GEO112+1`, `PUZ078+1`,
> `SWV459+1`), all rejected by the AVATAR equality-symmetry check. Targeted strict
> replays after the equality-symmetry fix in commit `77abfb2` accepted all three archived
> proofs. Combining with unchanged classifications for the other proofs gives 295
> `VerifiedGood`, 9 `Unknown`, and 0 `VerifiedBad`. Bundled-audit counts remain unchanged;
> this is not a full-campaign re-audit. See
> `docs/reports/benchmarks/cert-j12-full-2026-11-23.md`.
> **The November 3 CASC-J13 full-campaign observation** is **143/400 UEQ**, all 143
> kernel-certified `VerifiedGood`, within **253/800** strictly verified
> refutations across FEQ/FNE/UEQ. This was a single run from a dirty producer
> tree on an 8-core host with 95,979 MB RAM (81,582 MB reported effective
> memory, below the 128 GiB allowance); it is not an official score or a
> standardized baseline. The 2026-10-30 full campaign re-audited to 141/400
> strict UEQ `VerifiedGood`. The Sep 30 `c07cac9` result of 107/400 is an
> earlier adaptive-mode historical result. See
> `docs/reports/benchmarks/cert-j13-2026-11-03.md`.
> **November 23 full CASC-J13 campaign** on `teenf9901` (`~/campaign-casc-j13-full-J1-99-20261123`)
> produced 255 raw refutations (FEQ 75, FNE 36, UEQ 144). Its bundled audit reported
> 229 `VerifiedGood`, 18 `Unknown` (14 unsupported interpreted formulas and 4 arithmetic
> evaluation limits), 2 `Proof Omitted` (>32 MB), and 6 `VerifiedBad`. Targeted strict
> replays after the equality-symmetry fix in commit `77abfb2` accepted all six rejected
> proofs; the combined tally is 235 `VerifiedGood`, 18 `Unknown`, 2 `Proof Omitted`, and
> 0 `VerifiedBad`. The bundled audit remains unchanged, and this is not a full-campaign
> re-audit. The run used a 16-physical-core host with 108,816 MB effective memory; it is
> supplemental, not a standardized CASC score. See
> `docs/reports/benchmarks/cert-j13-full-2026-11-23.md`. A later Dec 9 active
> pre-phase UEQ-only run on the same host
> (`campaign-casc-j13-fne-prephase-lcl-ueq-route-active-J1-99-20261209`) returned
> 149/400 strict `VerifiedGood` with 0 `Unknown` or `VerifiedBad`. Its audit corpus
> digest matches Nov 23, but the dirty producer/audit revisions differ; 138 solves
> are common, 11 are Dec-only, and 6 Nov-only. The +5 net count is an unpaired
> high-water observation, not a causal pre-phase result. See
> `docs/reports/benchmarks/ueq-j13-prephase-active-2026-12-09.md`. A
> November 5 CASC-J13 UEQ explicit portfolio `[1,2,5,7,8,12,14,15]` strictly
> certified 119/400. Against the November 3 shipped-order observation, 116
> solves are common, three are candidate-only, and 27 were not reproduced; this
> is supplemental and does not replace the November 3 baseline or provide a
> matched comparison with the November 23 campaign.
> The producer tree was dirty and `run.log` warns that its release binary was
> older than the sources. The 8-core `mtsdev01` host reported 96,350 MB RAM and
> 81,897 MB effective memory, below the 128-GiB allowance. Do not treat this as
> a source-revision or schedule-promotion result; see
> `docs/reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-05.md`.
> A November 5 CASC-J13 FEQ explicit portfolio `[1,2,3,4,6,8,12,13]` strictly
> certified 69/300. Against the November 3 full FEQ result (72/300), 68 solves
> are common, this run adds `GEO494+1`, and it does not reproduce four November 3
> solves. The earlier 8-core candidate also strictly certified 69/300, but only
> 66 solves are common; the candidate-only and prior-only problems are listed in
> `docs/reports/benchmarks/feq-j13-explicit-portfolio-2026-11-05.md`. The
> producer tree was dirty on `mtsdev04`; three other processes ended in
> cause-unconfirmed `SIGKILL`s. The host had 95,969 MB RAM and 81,573 MB effective
> memory, below the 128-GiB allowance. This is a supplemental single-run
> observation, not a schedule-promotion result. A November 3 CASC-30 all-division
> run completed all 300 UEQ rows and strictly
> certified 144 under the shipped `casc_ueq` order; the campaign later stopped
> during ICU. This was the latest shipped-order observation at the time; the
> November 7–10 all-division campaign is now the newest complete all-division
> observation, but not a standardized baseline (see below). The November 3
> producer tree was dirty and its 8-core host had 96,350 MB RAM, below the
> 128-GiB allowance. A November 5 explicit portfolio
> `[1,2,3,6,7,8,11,12]` certified 142/300; it shares 132 solves with November 3,
> has 10 candidate-only and 12 November 3-only. These are single runs from
> different dirty builds and hosts, not a causal portfolio comparison. The
> separate November 5 portfolio `[1,2,5,6,7,8,11,12]` scored 148/300, all strict,
> but used an unpinned 16-core host with 54,198 MB effective memory and had 22
> memory resource-outs; its binary and audited corpus digest differ from the
> 142/300 run, so do not treat it as a matched s3-versus-s5 test. The
> established historical comparison reference remains October 7's 127/300.
> October 28's 124/300 is supplemental, and its metadata names `mtsdev01` (the
> November 5 run used `mtsdev02`), so it is not a same-host comparator for that
> candidate. See `docs/reports/benchmarks/ueq-casc30-explicit-portfolio-2026-11-05.md`
> and `docs/reports/benchmarks/cert-30-2026-11-03.md`. A
> 2026-10-29 CASC-30 run produced 149/300 strict `VerifiedGood`, but is a dirty
> single-run result on an unpinned 16-core host (54,198 MB effective memory,
> 25 memory resource-outs); it is supplemental, not a standardized baseline (see
> `docs/reports/benchmarks/ueq-2026-10.md`).
> A November 5 CASC-30 FEQ explicit portfolio `[1,2,6,8,10,11,12,15]` returned
> 110 raw theorems, but its bundled audit certified 96; 12 outputs have no proof
> body, one is `Unknown`, and one hit the archived 120-second verifier limit.
> A November 6 current-checker replay certified 98 against a different corpus
> digest, so it does not revise the archive's 96/400 result. The producer
> binary was reported stale, the tree was dirty, three jobs ended in
> cause-unconfirmed `SIGKILL`s, and the 8-core host had less than the 128-GiB
> allowance. Raw solve-set differences from Nov 3 and the October 8-core
> candidate are single-run observations, not schedule effects or promotion
> evidence. See
> `docs/reports/benchmarks/feq-casc30-explicit-portfolio-2026-11-05.md`.
> A November 23 CASC-30 FEQ campaign on `tlpnf9701` (`~/campaign-casc-30-feq-J1-97-20261123`)
> completed all 400 rows and returned 115 raw theorems (setting a new high-water mark, +1 over Nov 7),
> Its bundled audit recorded 41 `VerifiedGood`, 3 `VerifiedBad`, 70 `Unknown`, and 1 `Proof Omitted`.
> A full-library strict re-audit with fix `77abfb2` yielded 111 `VerifiedGood`, 3 `Unknown`,
> 1 `Proof Omitted`, and 0 `VerifiedBad`; the run also had 1 `ResourceOut`. The host had 64 GB RAM
> (54,198 MB effective memory). See `docs/reports/benchmarks/cert-30-feq-2026-11-23.md`.
> A November 7–10 CASC-30 all-division campaign saved all 1,101 rows and
> recorded 365 raw solves; its post-hoc strict audit reports 319 refutations +
> 43 certified EPS models = 362 results, with 0 `VerifiedBad`. By division it
> certified FNE 46, FEQ 112/114 theorems (one `Unknown`, one proof omitted), EPU
> 11, EPS 43/44 models, UEQ 146, and ICU 4. This is not a canonical score: the
> dirty producer (`8d10380`) ran eight workers on `teenf9901` (16 physical
> cores, 108,816 MB effective memory). `CSI008+1` ended in a cause-unconfirmed
> `SIGKILL`. The Nov 3 audit used a different proof-time budget and EPS model
> ceiling, so the 12-result difference is not a matched gain. The local audit
> corpus digest is recorded, but the remote producer corpus identity is not
> established. See
> `docs/reports/benchmarks/cert-30-2026-11-07.md`. A November 23 CASC-30 FNE run
> on `mtsdev03` (`~/campaign-casc-30-fne-J1-03-20261123`) produced 41 raw theorems
> (40 strictly `VerifiedGood` under full-library replay, 1 arithmetic `Unknown`,
> 0 `VerifiedBad`). All 41 solves are an exact subset of the 46 solves on `teenf9901`;
> the 5 Nov 6-only solves were not reproduced here. Their Nov 6 wall times ranged from 1.110
> to 225.516 s, so the difference is not explained solely by near-deadline truncation. This
> cross-host, different-build observation does not isolate the cause of the solve-set difference.
> See
> `docs/reports/benchmarks/cert-30-fne-2026-11-23.md`. Two sequential CASC-30 FNE
> active-routing runs on `mtsdev02` then measured 42/100 strict `VerifiedGood` at
> `16e7e12c` and 46/100 at the later build containing the FNE `e867022` guard;
> all 42 first-run solves were retained and four `forward-chaining` timeouts
> converted to `fne-resolution` theorems. Both trees were dirty, so this is one
> supplemental pair rather than promotion evidence. See
> `docs/reports/benchmarks/fne-casc30-prephase-active-2026-12-10.md`.
> **November 23 CASC-30 UEQ run** on `mtsdev02` (`~/campaign-casc-30-ueq-J1-02-20261123`)
> returned 145 raw refutations; full-library replay certified all 145 `VerifiedGood`, with
> 0 `Unknown`, 0 `VerifiedBad`, and 0 memory resource-outs. It shares 144 solves by name with
> the November 7 reference. The three flips were `LAT157-1` (Nov 7 timeout at 239.491 s,
> solved Nov 23 at 235.512 s), `LCL400-10` (Nov 7 solve at 109.782 s, Nov 23 timeout at
> 235.757 s), and `REL020-2` (Nov 7 solve at 181.195 s, Nov 23 timeout at 237.414 s).
> This is an unpaired comparison across a 16-core baseline and an 8-core run from different
> dirty builds; it does not establish a stability estimate or causal hardware/source effect.
> See `docs/reports/benchmarks/cert-30-ueq-2026-11-23.md`.
>
> **Separate CASC-30 EPU observation (2026-11-19):** The complete 100-row
> auto-routed run returned 17 raw `Unsatisfiable`. The bundled audit had 15
> `VerifiedGood` and 2 input-size `Unknown`; after removing the TPTP source byte
> ceilings, a targeted strict replay of all 17 archived proofs returned 17
> `VerifiedGood`, 0 `VerifiedBad`, and 0 `Unknown`. It reproduces all 13 certified
> names from the Nov 6 explicit candidate on the same audit corpus digest and
> adds `HWV089-1`, `HWV090-1`, `HWV092-1`, and `HWV094-1`. It is a different dirty
> build/host and used auto routing (94 `casc_epr`, 6 `casc_fne`), not an explicit
> `casc_epu` or paired result. The 8-core host reported 81,582 MB effective
> memory against 131,072 MB. This is supplemental, not a promotion or replacement
> for the Nov 7 11/100 reference; its audit corpus differs from the Nov 7 audit.
> A Nov 23 replicate on `mtsdev02` (`~/campaign-casc-30-epu-J1-02-20261123`) reproduced
> all 17 solves (421.454 s vs. 421.308 s; +0.146 s) and verified all 17/17
> `VerifiedGood` directly in its bundled strict audit. See
> `docs/reports/benchmarks/epu-2026-09.md`,
> `docs/reports/benchmarks/cert-30-epu-2026-11-19.md`,
> `docs/reports/benchmarks/cert-30-epu-2026-11-23.md`, and the EPU row in
> `docs/results/intermittency.md`.
> Never present the raw 257/400 or 222/300 figures as valid scores: they are
> unsound/unverified legacy status counts and are superseded.

### Decision rule for implementing `--casc`

A dedicated `--casc` flag (hard-coded 8-strategy per-division portfolio,
possibly with in-binary division detection) is **only worth implementing if**
data from the greedy set-cover analysis shows a meaningful gap between the
current generic schedule and the data-driven optimal portfolio.

| Condition | Action |
|-----------|--------|
| `greedy_set_cover --division X run.csv 8` gives same coverage as `--workers 8 --schedule casc_X` | No `--casc` flag needed; update `casc_X` with the greedy-selected strategies |
| Greedy portfolio covers >5% more problems per division | Replace loop-generated `casc_X` with a fixed 8-strategy hand-crafted portfolio; still no `--casc` flag needed |
| Greedy portfolio covers materially more problems AND requires division auto-detection inside the binary (not just invoke.sh) | Implement `--casc` flag that auto-detects division from TPTP problem path and selects the matching optimal 8-strategy schedule |

### Workflow: Per-Division Portfolio Optimisation

**Step 1 — Generate optional solo diagnostic coverage data (run once per TPTP release):**

```bash
# Run every mrs strategy solo on one division (30 s per problem, 4 parallel jobs).
# Requires: nix develop -c cargo build --release
export TPTP=/path/to/TPTP-v9.x.x
./crates/mrs-bench/run_strategy_sweep.sh --divisions fne --time 30 --jobs 4 \
    --output results/sweep-fne-$(date +%Y%m%d)
```

This produces `run.csv` where each `system` column is `mrs-s01..mrs-s15`.
These runs measure individual strategies with one worker and no cross-strategy
shared equality pool. Their set-cover output is diagnostic only, not the final
cooperative portfolio objective.

**Step 2 — Use solo set-cover only to generate candidate portfolios:**

```bash
nix develop -c cargo run --release --bin greedy_set_cover -- results/sweep-fne-*/run.csv 8 --division fne
nix develop -c cargo run --release --bin greedy_set_cover -- results/sweep-fne-*/run.csv 8 --division ueq
nix develop -c cargo run --release --bin greedy_set_cover -- results/sweep-fne-*/run.csv 8 --division eps
```

**Step 3 — Measure the actual cooperative portfolio:**

```bash
# One mrs process per problem, eight workers, shared equality pool enabled.
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=500 \
./crates/mrs-bench/certification_campaign.sh \
    --edition casc-30 --systems mrs --divisions fne \
    --portfolio 11,4,12,1,6,8,2,3 --time 30 --jobs 4 \
    --output results/cooperative-fne-$(date +%Y%m%d)

# Control: same portfolio with sharing disabled.
MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=0 \
./crates/mrs-bench/certification_campaign.sh \
    --edition casc-30 --systems mrs --divisions fne \
    --portfolio 11,4,12,1,6,8,2,3 --time 30 --jobs 4 \
    --output results/cooperative-fne-no-sharing-$(date +%Y%m%d)
```

The campaign's `run.csv` is the portfolio-selection objective; it also runs the
strict proof audit and archives the complete output directory as
`<output>.tar.bz2`. The difference between shared and no-sharing runs measures
cooperation gain separately from strategy diversity. Compare manually selected
candidate portfolios with paired campaigns and held-out problems before
changing a shipped schedule.

> **Replication policy (updated 2026-10-30).** Two randomized paired blocks are
> the minimum screen, not proof that variance is low. `mrs-tools paired-campaign --reps 2`
> runs two baseline/candidate pairs (four full arms) in randomized order on the
> same host. Report both pair deltas, per-problem flips, the mean and range, and
> strict-audit outcomes. A single run remains only an observation.
>
> Start with two pairs. Add pairs when the pair deltas disagree, the effect is
> small relative to observed problem churn, or a result is being selected from
> many portfolio candidates. Use held-out problems/families for candidates
> selected during portfolio exploration; do not promote a selected-subset result
> alone. A two-pair result is a screening result, not a significance claim.
> `MRS_SHARED_POOL_INTERVAL=0` removes clause sharing, not worker races, CPU or
> memory contention, or clock-sensitive LRS behavior.
>
> Five historical replicates of an identical configuration over a fixed
> 25-problem casc-30 UEQ subset solved 21 / 20 / 19 / 21 / 20. This demonstrates
> variability on that subset only, not a division-wide ±12 noise floor; do not
> extrapolate it linearly.
>
> ```bash
> nix develop -c env MRS_SHARED_POOL_INTERVAL=0 \
>     ./crates/mrs-bench/run_variance.sh 2 \
>     --edition casc-30 --systems mrs --divisions ueq --casc-times --jobs 1 \
>     --output crates/mrs-bench/results/variance-ueq-$(date +%Y%m%d)
> ```
>
> `run_variance.sh` measures repeated runs of one configuration; use
> `mrs-tools paired-campaign` for paired baseline/candidate comparisons. Variance is
> bimodal per problem, not uniform jitter: `KLE152-10` takes ~118 s or
> ~217 s with nothing between, because concurrent strategies race and contention
> picks the winner. `run_variance.sh` reports per-problem spread for that reason.
> See `docs/policies/unresolved-issues.md` UI-8.

**Step 4 — Act on cooperative results:**

- If greedy FNE portfolio = strategies `[s3, s7, s11, s1, s12, s6, s2, s10]` (example),
  replace the `casc_fne` loop-generated body in `named.rs` with those 8 explicit
  `SearchConfig` entries.
- Use the strategy descriptions in `strategy.rs` as reference for what each Sn is.
- Only add `--casc` to the binary if required (see decision rule above).

### Current status

The `casc_feq`, `casc_fne`, `casc_ueq`, `casc_epr`, `casc_eps`, `casc_epu`, and
`casc_icu` schedules have candidate priority orders derived from solo
strategy-sweep data. Solo coverage is diagnostic only; when enabled, the
cooperative portfolio can also share derived unit equalities through a
cross-strategy pool. Use `certification_campaign.sh --portfolio IDS` with the
intended sharing interval to validate candidate orders against the actual
8-worker objective. See `docs/reports/benchmarks/divisions-2026-09.md` for the
historical workflow and telemetry details.

---

## 12. Pre-phase (experimental, `exp/prephase-study`)

`mrs-prephase` holds the pre-phase: a bounded analysis of a problem run before
the first inference, whose output is a class label, a feasibility estimate, and a
routing plan. It is **on by default**. Set `MRS_PREPHASE=0` to use the static
schedule, or name an explicit schedule/strategy/portfolio to keep pre-phase
report-only. Every routing rule is marked `calibrated` or `prior` in
`mrs --list-rules`.

**What it does**

| Symbol | Role |
|--------|------|
| `mrs_prephase::analyze` | ~80 structural features over the *clausified* clause set: scale, polarity shape, equality/variable structure, symbol and term shape, goal reachability under the engine's own symbol-distance BFS, clause-graph decomposition, measured redundancy (it runs the real PLE/BCE reducer), algebraic signature, propositional-abstraction size |
| `mrs_prephase::Analysis::label` | the class taxonomy: `logic/shape/scale/goal/decomposition`. 172 distinct values over the 26,990-problem TPTP distribution; 54 of them cover 95.9% of it |
| `mrs_prephase::Analysis::feasibility` | `LIKELY`/`UNKNOWN`/`UNLIKELY` — the one prediction the sweep supports, with a 5x spread between the extremes |
| `mrs_prephase::plan::rules` | the routing table: conditions → algorithm → priority order → pre-passes, each row with its own evidence string and calibrated/prior flag |
| `mrs_search::prephase::schedule_from_plan` | plan → `StrategySchedule`, one strategy per worker, cycled from the plan's priority order |
| `mrs_search::prephase::probe` | bounded reference search on a fixed *clause* budget, reporting generation/redundancy rates. Its verdict is deliberately discarded |
| `mrs_prephase::preprocessing` | the tautology / pure-literal / blocked-clause reducer, moved here from `mrs-search` so the analysis can measure the redundancy the engine actually removes |

**Instruments** (`crates/mrs-bench/prephase/`)

| Tool | Role |
|------|------|
| `prephase_dump` | one CSV row of features per `.p` file. `--rlimit-mb` isolates each file under an `RLIMIT_AS` ceiling, so a problem too large for the host is recorded as `resource_limit` instead of taking the run out with the OOM killer. `--probe` appends the probe's eleven columns, including whether its fixed work limit was reached |
| `hardware_screen.sh` | pinned, sequential, strict A/B/C runs for local hardware experiments; supports static control plus uniform, single-slot, and alternating probe-refinement arms while recording CASC-mode and physical-core caveats |
| `prephase_sweep` | the label: configuration × problem outcome matrix with time-to-solution and the engine's own telemetry. Stratified sampling, resumable |
| `mrs-tools analyze-prephase` | joins the two; coverage, greedy set cover, per-bucket conditional coverage, behavioral taxonomy, solo-matrix portfolio simulation, and deterministic alternating-name cross-validation. `--features-only` runs the label-free corpus taxonomy |
| `ab.sh` | cooperative A/B of the pre-phase against the shipped per-division portfolio |

```bash
nix develop -c cargo build --release -p mrs-bench --bin prephase_dump --bin prephase_sweep --bin mrs_tools

TPTP=~/TPTP-v9.3.0 ./target/release/prephase_dump \
    --root ~/TPTP-v9.3.0/Problems --out features.csv --jobs 2 --rlimit-mb 2500
TPTP=crates/mrs-bench/problems/casc-30 ./target/release/prephase_sweep \
    --features features.csv --sample 600 --time 3 --jobs 2 --out labels.csv
target/release/mrs_tools analyze-prephase features.csv labels.csv
```

**Results.** Read `docs/reports/prephase/2026-10-prephase-study.md` and the
corrected 240 s follow-up at `docs/reports/prephase/2026-11-prephase-240s-sweep.md`.
An order inversion in the original offline analyzer invalidated the 3 s routed-coverage
count and p-value; the archived probed feature CSVs also had a missing separator
that shifted their probe columns and appended a probe counter to `label`. The
dump writer is fixed; `mrs-tools repair-probe-columns` restores the archived rows.
The raw 3 s/30 s label matrices are not present for a rerun. With the corrected
analyzer and repaired 240 s features, one deterministic two-fold **solo-matrix
simulation** gives 246/991 vs 239/991 on CASC-30 (+7, with EPU censored at 120 s)
and 230/796 vs 236/796 on CASC-J13 (−6). This is a mixed, single-split result—not
a reliable route advantage. These are not actual concurrent 8-worker results
and do not evaluate the shipped `mrs_prephase::plan::rules`. The solo union is
candidate-generation evidence only; before changing a schedule or routing rule,
measure the intended configuration with paired cooperative campaigns under §11.
An initial CASC-30 cooperative screen is documented in
`docs/reports/prephase/2026-11-prephase-cooperative-ab.md`: FEQ was 114/400
static versus 111/400 routed, and UEQ was 150/300 versus 151/300. It is not a
clean pre-phase-off/on comparison because `ab.sh` passed `MRS_PREPHASE=baseline`,
which enables report-only analysis; FNE stopped before its routed arm. This is a
single fixed-order, unaudited observation on a host with 54,198 MB effective
memory against the 128 GiB allowance. Do not treat it as a verified score or a
promotion result; correct the harness and follow §11 before drawing a routing
conclusion.
Feasibility prediction remains the pre-phase study's strongest supported result
(5x spread). The proposed exact set-cover, cooperative-testing, and router
investigation sequence is in §7 of the 240 s follow-up.

---

## 13. Testing

- Most tests are `#[cfg(test)]` inline modules — no separate test directories, no fixtures.
- Exception: `mrs-tptp` has integration tests under `crates/mrs-tptp/tests/` with fixture files in `tests/resources/`.
- Some `mrs-search` and `mrs-calculus` tests run the full given-clause loop with real `Duration::from_secs(5)` timeouts.
- `problems/` is for manual binary runs only, not `nix develop -c cargo test`.

---

## 14. Runtime env var

`TPTP=/path/to/TPTP` — only needed at runtime when problems use `%include` pointing to the standard TPTP library. The benchmark harness (`crates/mrs-bench/systems/mrs/invoke.sh`) sets this automatically to `crates/mrs-bench/problems/casc-30`, so it is not required for normal benchmark runs. Only set it manually when running the binary directly on problems that use `%include`.
