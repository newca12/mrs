# AGENTS.md

Repository-level instructions for AI agents. Keep this file short, stable, and
focused on workflow and policy; it is not a changelog, CLI reference, or archive
of benchmark results.

## 1. Authority and scope

Use evidence in this order when instructions or documentation disagree:

1. Current source code, tests, and executable behavior.
2. Current pages in `docs/reference/`, `docs/guides/`, and `docs/policies/`.
3. Dated material in `docs/reports/`.
4. Material in `docs/history/`, which is context rather than a current contract.

`AGENTS.md` is authoritative for agent workflow, validation, persistence, and
CASC policy. Use [`docs/README.md`](docs/README.md) as the documentation map.
For CLI and schedule details, inspect `src/main.rs` and
`crates/mrs-search/src/strategy/` and then consult
[`docs/reference/cli.md`](docs/reference/cli.md) and
[`docs/reference/schedules.md`](docs/reference/schedules.md). Do not copy exact
flag inventories, strategy orderings, or benchmark numbers into this file: they
drift independently of workflow policy.

When code behavior changes, update the relevant current-facing reference or guide
in the same change. Dated reports must not be rewritten to look current; add a
new report and link it from the durable documentation.

## 2. Agent workflow and source-editing rules

- Do not use the `explore` or `general` subagents in this repository; they may
  not terminate. Use bounded direct searches and file reads instead.
- Preserve unrelated tracked, staged, untracked, and ignored work. Inspect
  `git status --short --branch` before and after edits. Never use `git add -A`
  or reset/clean commands to absorb or delete work you did not create.
- Prefer focused changes. Do not delete, rename, or reformat files merely because
  they are old or unfamiliar; investigate first.
- Use dedicated file tools for reading, searching, and targeted edits. For shell
  discovery and search, prefer `fd` and `rg`. Use `jaq` for structured data.
- Avoid shell transforms for source edits when the edit tool is clearer. Do not
  use `sed`, `perl`, or generated rewrites as the default editing mechanism.
- This project intentionally has no Python tooling or runtime dependency. Do not
  add Python scripts or require Python in normal development or CI. The isolated
  Verus source-install path may use upstream Python only for its Z3 build; that
  is an exception, not repository tooling policy.
- Do not add Rust `mod.rs` files. Use `foo.rs` as the module root and
  `foo/bar.rs` for child modules.
- Never push. Do not run `git push`, create remote refs, publish releases, or
  upload artifacts without an explicit human request and review.
- Ask before destructive operations, history rewriting, forced worktree
  removal, dependency upgrades, or changing a policy in `docs/policies/`.

## 3. Persistent workspaces, Zed/OpenCode sessions, and temporary files

`/tmp`, `${TMPDIR}`, and runner scratch are disposable. On this NixOS WSL setup a
reboot can erase them. Conversation data may survive while the referenced
workspace does not; a Zed/OpenCode thread cannot be read usefully when its
underlying worktree or project directory has disappeared.

- Keep the main session rooted at this persistent checkout or at another
  persistent filesystem path.
- Never create the primary session, Git worktree, patch, checkpoint, benchmark
  archive, model, audit manifest, or required log under `/tmp`, `/var/tmp`,
  `/run/user`, or an automatically cleaned editor/agent directory.
- If a separate worktree is needed, place it beside the main checkout, for
  example `<repo-parent>/worktrees/<name>`, or under an explicitly persistent
  path in `$HOME`. If a session/worktree tool defaults to temporary storage,
  move or recreate it before doing consequential work.
- Before resuming a thread, verify that its session directory and Git worktree
  still exist. If a temp-backed workspace is gone, open the persistent checkout
  or recreate a persistent worktree; do not claim that the missing temp state
  was recovered.
- Use `/tmp/opencode` only for genuinely disposable scratch when a temporary
  location is required by the tool. Copy every result that must survive the
  command or session into persistent storage before finishing. Clean only files
  created by the current task.
- Durable local benchmark outputs belong in
  `crates/mrs-bench/results/<name>` (ignored by Git). Evidence intended for
  retention belongs in `docs/results/<dated-name>` or `docs/reports/...` with
  provenance. Do not commit machine-specific logs or large generated artifacts
  merely to make them persistent; archive them explicitly and intentionally.
- A script's `TMPDIR` output is not an archive. Pass an explicit persistent
  `--output`/destination when the result matters after the process exits.
- Remove worktrees only after checking their status and only when their changes
  are no longer needed. Never use forced removal for an uninspected worktree.

## 4. Environment and tools

This maintainer environment is NixOS under WSL, so traditional FHS library paths
must not be assumed. The flake provides the pinned Rust toolchain and native build
dependencies. `Cargo.toml` currently pins Rust `1.100.1`; `flake.nix` reads that
value. Do not silently run `rustup update stable` to change the workspace
contract.

For compilation, linting, formatting, tests, and development Cargo commands on
this host, prefer one of:

```bash
nix develop -c cargo check
direnv exec . cargo check
```

If neither `nix` nor `direnv` is available, use Cargo directly and report that the
fallback was used. On ordinary Linux/macOS hosts with the required toolchain
already installed, direct Cargo commands are expected.

Do not add `nix develop` or `direnv` calls to runtime or benchmark scripts. Those
scripts must work on ordinary hosts with Cargo/Rust available. The agent or
developer wraps the invocation when this NixOS environment requires it. Scripts
that invoke Cargo should continue to invoke `cargo` directly.

The Verus toolchain is intentionally isolated from the workspace toolchain; use
the `.#verus` commands in section 8 rather than changing the normal shell.

## 5. Verification, commits, and release work

### Mandatory base gate

Before committing a code change, and before creating a stable checkpoint commit,
run and pass all four commands with zero errors or warnings:

```bash
nix develop -c cargo check
nix develop -c cargo clippy --all -- -D warnings
nix develop -c cargo fmt --all --check
nix develop -c cargo test --workspace
```

Use the equivalent direct Cargo commands when the Nix wrappers are unavailable:

```bash
cargo check
cargo clippy --all -- -D warnings
cargo fmt --all --check
cargo test --workspace
```

For source work, also inspect `git diff --check` and run the narrowest relevant
focused test while iterating. A green focused test is not a substitute for the
base gate.

### Conditional gates

Use the current `.github/workflows/ci.yml` as a checklist, not a frozen command
inventory. Currently relevant additions include:

- Parent-guidance work:
  `nix develop -c cargo test -p mrs-search --features parent-guidance`
- Root feature wiring:
  `nix develop -c cargo check --features proover,ml-guidance,parent-guidance`
- Changed shell scripts: run `bash -n` on every changed or newly referenced
  script.
- Harness wrapper changes: run the affected contract tests; the CI EPS worker
  contract is `crates/mrs-bench/test_eps_portfolio_workers.sh`.
- Formal/checker changes: run the isolated Verus gate in section 8.
- Benchmark or performance claims: run the actual documented workload and retain
  provenance; a normal unit-test result is not benchmark evidence.
- Documentation-only work: validate changed paths and commands and run
  `git diff --check`. A documentation commit still follows the mandatory base
  gate unless a maintainer explicitly waives it.

### Git policy

- Create commits only for a coherent, verified stage.
- Use the repository convention, for example `feat: ...`, `fix: ...`,
  `refactor: ...`, `test: ...`, or `docs: ...`.
- Stage explicit files; review both staged and unstaged diffs.
- Do not include databases, `.direnv/`, `target/`, local logs, downloaded
  corpora, model outputs, benchmark runs, or machine-specific configuration
  unless an approved, reproducible artifact belongs in the change.
- Read [`docs/policies/release.md`](docs/policies/release.md) before release or
  publication work. The release gate is not permission to publish or push.

## 6. Workspace and architecture map

`Cargo.toml` is both the root package and the Cargo workspace. Workspace members
are `crates/*`; verify the actual member list in `Cargo.toml` instead of relying
on a copied list.

Key areas:

| Path | Purpose |
|---|---|
| `src/` | CLI, preparation/lowering/includes, pre-phase integration, certification coordination |
| `crates/mrs-core/` | Terms, clauses, symbol tables, term banks, shared models |
| `crates/mrs-tptp/` | Zero-copy TPTP/TSTP parser and AST |
| `crates/mrs-cnf/` | NNF, Skolemization, definitional CNF, goal transformation |
| `crates/mrs-unify/`, `crates/mrs-calculus/` | Unification, inference, orderings, literal selection |
| `crates/mrs-index/`, `crates/mrs-search/` | Indexing, given-clause search, schedules, prepasses |
| `crates/mrs-proof/`, `crates/mrs-proof-kernel/` | Proof extraction and strict runtime checking |
| `crates/mrs-proover/` | Standalone proof/model verifier and ATP ladder |
| `crates/mrs-prephase/` | Structural analysis and routing plans |
| `crates/mrs-bench/` | Benchmark, campaign, audit, and corpus tooling |
| `crates/mrs-cadical*/` | CaDiCaL integration and vendored native solver |
| `formal/superposition-checker/` | Verus project; not a Cargo crate |

See [`docs/reference/architecture.md`](docs/reference/architecture.md) for the
current pipeline. In brief: parse with `mrs-tptp`, lower and clausify, run
prepasses and the given-clause portfolio, then extract and format a proof DAG.
Conjectures are negated for refutation-oriented proving.

`mrs-tptp` parses TPTP v10 syntax, including CNF, FOF, TFF/TCF, THF, TXF/FOOL,
and NXF/NHF extensions. Parser support is not a promise that the prover can
lower and reason in every fragment: unsupported logical input must fail closed,
normally with `GaveUp`. Parser API and feature details live in
`crates/mrs-tptp/README.md`.

Tests exist both inline and under several `tests/` directories, with fixtures in
multiple crates. Do not assume `mrs-tptp` is the only integration-test crate.
Focused commands are in [`docs/guides/development.md`](docs/guides/development.md).
The root `problems/` directory is manual smoke-test input, not the Cargo test
corpus.

## 7. Stable behavior constraints

- **Pre-phase routing is on by default.** It may replace the schedule only when no
  explicit `--schedule`, `--strategy`, or `--portfolio` was supplied.
  `MRS_PREPHASE=0` selects the static fallback; `--pre-phase` forces routing back
  on. `--auto-schedule` remains a deterministic division hint, not the active
  authority when structural routing is allowed.
- **Do not describe all base strategies as running simultaneously.** The
  scheduler uses at most the configured worker count; each worker claims
  configurations from the schedule as prior work finishes. The generic `casc`
  registry contains 15 active base strategies plus zero-time diagnostic strategy
  16. Division schedules build one configuration per requested worker.
- **Clause sharing is opt-in.** A positive `MRS_SHARED_POOL_INTERVAL` enables
  derived unit-equality exchange; `0` is the no-sharing control. `--workers 1`
  removes sibling contention but does not make wall-clock/LRS behavior
  deterministic.
- **Strict candidate self-checking is on by default.** `--no-self-check` is a
  raw-emission control, not an equivalent certified result. Current certification
  uses bounded private checker processes and fails closed on rejection or
  inconclusive checks. `--cert-reserve-worker` is an opt-in allocation policy;
  it is not the default.
- **Heuristic saturation is not a satisfiability proof.** Ordinary pruning,
  SInE, SOS, LRS, ML premise pruning, resource limits, or timeout do not justify a
  positive `Satisfiable`/`CounterSatisfiable` claim. Such statuses require the
  bounded certified/model paths documented in the trust reference.
- **Proof output is bounded.** The default `--proof-bytes-limit` is 32 MiB and
  `MRS_PROOF_BYTES_LIMIT` supplies a run-wide default. Keep generation and
  verification accounting separate when comparing proof omission to solving.
- **Feature-gated work must be tested in the feature build.** Current root
  features are `proover`, `ml`, `ml-guidance`, and `parent-guidance`; inspect
  `Cargo.toml` before relying on any flag that is a no-op in another build.
- Set `TPTP=/path/to/TPTP` for standard `%include` resolution when the problem or
  benchmark corpus does not provide a resolvable root. A benchmark wrapper may
  derive or override it; record the exact root in run provenance.

The trust and status contract is in
[`docs/reference/trust-and-verification.md`](docs/reference/trust-and-verification.md).
Keep strict/refutation evidence distinct from broader ProoVer competition-mode
checks, finite-model certificates, raw search statuses, and externally supplied
ATP evidence.

## 8. Formal superposition checker

The Verus project under `formal/superposition-checker/` is first-class, but it is
not a Cargo crate. The machine-checked scope covers the declared decoded-IR
replay and supported proof DAGs. TPTP parsing/lowering, witness discovery, the
host bridge, and build/compiler boundaries remain trusted unless the normative
assurance documents say otherwise. MRS is not end-to-end formally verified, and
the local `c502` fixture is not certification of the complete archived proof.

Read [`formal/superposition-checker/ASSURANCE.md`](formal/superposition-checker/ASSURANCE.md)
and its `supported-rules.json` before changing that area.

Use the isolated shell:

```bash
nix develop .#verus -c formal/superposition-checker/install-verus.sh
nix develop .#verus -c formal/superposition-checker/verify.sh
```

An existing executable can be selected with
`VERUS=/path/to/verus formal/superposition-checker/verify.sh`; use
`VERUS_TOOLCHAIN_FILE` only for an intentional alternate manifest. Changes to the
formal specifications, executable checker, bridge, toolchain pins, support
manifest, or archived fixtures must pass this gate. CI uses the checked-in
manifest and runs the scripts without Nix on ordinary Ubuntu runners.

## 9. Everyday development commands

```bash
# Build and focused tests
nix develop -c cargo build
nix develop -c cargo build --release
nix develop -c cargo test -p mrs-tptp
nix develop -c cargo test -p mrs-search
nix develop -c cargo test -p mrs-calculus resolution

# Smoke run
nix develop -c cargo run -- problems/socrates.p
nix develop -c cargo run --release -- problems/pel1.p
nix develop -c cargo run --release -- --schedule fast problems/socrates.p
nix develop -c cargo run --release -- --list-schedules
```

The parser is a small hand-written CLI, so `src/main.rs` and
`docs/reference/cli.md` are the interface reference; do not assume `--help` is a
generated, exhaustive help command.

For fixed-work host-speed measurement use `crates/mrs-bench/perf_probe.sh` and
read `docs/results/perf/README.md`. The script intentionally invokes Cargo
directly, caps the entire probe, and must not receive a `nix develop` wrapper
inside the script. A fixed-work iteration budget is comparable across hosts;
wall-clock “clauses in 30 s” is not.

## 10. Pre-phase and empirical evidence

The default pre-phase analyzes the prepared clause set, assigns its taxonomy and
feasibility estimate, and produces a routing plan. `mrs --list-rules` is the
current rule inventory. Plan conversion is in `crates/mrs-search/src/prephase.rs`;
analysis and rule definitions are in `crates/mrs-prephase/`.

Do not summarize experimental results with a single solve count in policy.
Existing evidence is mixed and includes solo-matrix simulations and unpaired
runs. Treat the following as research evidence, not a guaranteed route gain:

- `docs/reports/prephase/2026-10-prephase-study.md`
- `docs/reports/prephase/2026-11-prephase-240s-sweep.md`
- `docs/reports/prephase/2026-11-prephase-cooperative-ab.md`

Routing-rule or modulation changes must be evaluated against the intended
cooperative configuration, with a strict audit and the replication policy in
section 11. Solo set-cover and label simulations are candidate generators only.
The benchmark instruments live under `crates/mrs-bench/prephase/`; do not copy
their volatile feature counts, sample sizes, or historical measurements here.

## 11. CASC hardware and portfolio policy

> **Permanent policy. Do not remove or weaken this section.**

### Canonical competition shape

CASC portfolio design, schedule selection, concurrency, and time-budget
arithmetic must treat **8 physical CPU cores** as canonical. SMT siblings are
not additional capacity. The nominal per-run memory allowance is **128 GiB**.
Use the selected edition's `--casc-times` table in `crates/mrs-bench/casc.sh`
instead of hard-coding one edition's wall clocks; for example, CASC-30 uses
240 s for FEQ/FNE/UEQ, 120 s for EPS/EPU, and 480 s for ICU, while J12/J13 have
different edition-specific limits.

| Mode | Worker/memory shape | Use |
|---|---|---|
| `--hardware casc` | 8 workers and 128 GiB nominal allowance, unless explicitly overridden; no CPU pin | Honest CASC-shaped setting for comparable producer runs |
| `--hardware casc-sim` | CASC shape plus affinity to 8 physical cores, an address-space ceiling, and an extended diagnostic clock | Simulate the constraint on a development host, expose memory failures hidden by the CASC deadline, and retain state-at-limit telemetry |
| `--hardware adaptive` | Fits usable physical cores and a host-aware memory budget | Development and “can it solve this?” exploration; never report as a CASC number |

An explicit `--workers` overrides the mode. A `casc --workers 2` run is therefore
not canonical. On a host with fewer than 8 usable physical cores, or less than the
nominal memory allowance, the run warns and records the constraint in its
`% Hardware:` line; do not suppress that caveat. For `casc-sim`, concurrent jobs
pin to the same CPU set, so `--jobs N` represents contention rather than N
independent eight-core machines. A resource stop must retain its `ResourceOut`
reason and specific ceiling.

### Trust, divisions, and EPS

- Maximize independently supportable solves, not raw status counts.
- Separate raw search, in-process self-check, and post-hoc strict-audit totals.
  Never convert a raw `Theorem`/`Unsatisfiable` status into a certified score.
- **EPS is an exception to portfolio optimization.** Ordinary saturation cannot
  establish general `Satisfiable`; EPS work belongs to the certified grounding
  and validated-model paths. Do not run solo set-cover or ordinary
  cooperative-portfolio promotion workflows for EPS coverage. The EPS harness's
  dual track intentionally uses explicit `--no-self-check` for both child
  searches; preserve its disagreement checks and keep raw portfolio statuses
  separate from certified model credit.
- A `Satisfiable`/`CounterSatisfiable` claim requires a certified complete path or
  validated model evidence; never treat a stopped clause set or timeout as a
  model.
- Current benchmark artifacts are not automatically clean-HEAD or official CASC
  scores. Record commit/dirty state, binary hash, corpus and include root,
  edition, command, worker/job counts, hardware, memory, environment variables,
  output hashes, and raw-versus-strict status.

The current self-check reference entry point is
`docs/reports/benchmarks/casc-2026-12-16-reference.md`. Read it together with
`docs/CERTIFICATION_STATUS.md`; preserve every qualification on obsolete
checkers or targeted replays. Do not quote the historical unsound UEQ snapshots
257/400 or 222/300 as valid scores; see
`docs/reports/benchmarks/ueq-soundness-regression-2026-10.md` and
`docs/policies/unresolved-issues.md`.

### Portfolio selection workflow

1. Build the required benchmark tools, then generate solo coverage only as a
   diagnostic candidate generator:

   ```bash
   nix develop -c cargo build --release --bin mrs
   nix develop -c cargo build --release -p mrs-bench \
       --bin greedy_set_cover --bin mrs_tools

   ./crates/mrs-bench/run_strategy_sweep.sh \
       --divisions fne --time 30 --jobs 1 \
       --output crates/mrs-bench/results/sweep-fne-$(date +%Y%m%d)

   target/release/greedy_set_cover path/to/run.csv 8 --division fne
   ```

2. Treat the greedy union as a list of candidates, not as cooperative coverage.
   Solo runs have one worker and no sibling sharing or contention.
3. Measure the actual cooperative portfolio with the same edition, corpus,
   binary, worker count, deadline, hardware mode, and sharing policy:

   ```bash
   MRS_WORKERS=8 MRS_HARDWARE=casc MRS_SHARED_POOL_INTERVAL=500 \
       ./crates/mrs-bench/certification_campaign.sh \
       --edition casc-30 --systems mrs --divisions fne \
       --portfolio 11,4,12,1,6,8,2,3 --casc-times --jobs 1 \
       --output crates/mrs-bench/results/cooperative-fne-$(date +%Y%m%d)
   ```

   Run the corresponding no-sharing control with
   `MRS_SHARED_POOL_INTERVAL=0` when clause-sharing gain is part of the question.
4. A `--portfolio` list has exactly one strategy ID per effective portfolio
   worker. Keep the EPS reservation exception in the harness in mind.
5. Do not change a shipped schedule from a solo greedy count. Promotion requires
   cooperative, strictly audited evidence plus held-out problems/families when
   the candidate was selected on the same corpus.

`certification_campaign.sh` invokes the search and strict audit and archives the
complete output by default. Use persistent output paths and retain the archive,
`run.csv`, audit CSV, metadata, command, and corpus identity.

### Paired screening and the `--casc` decision rule

Two randomized paired baseline/candidate blocks are the minimum screen: two
pairs, four arms, same host and corpus, with both arm order and per-problem flips
reported. A disagreement between pairs, a small effect relative to churn, or
selection from many candidates requires more pairs. `MRS_SHARED_POOL_INTERVAL=0`
removes sharing, not worker races, contention, or timing-sensitive LRS behavior.
Do not extrapolate the historical 25-problem variance sample into a division-wide
error bar or call a two-pair result statistically significant. Use the tested
`target/release/mrs_tools paired-campaign` command after building `mrs-bench`;
inspect its current `--help` before use.

A >5% paired cooperative strict-audit gain over the shipped baseline is the
existing promotion threshold; solo greedy coverage never satisfies it. If the
gain is material but no more than 5%, or pair deltas disagree, keep the result as
evidence and collect more pairs rather than promoting it. A dedicated `--casc`
flag is justified only if that threshold is crossed and the improvement requires
division detection inside the binary that the benchmark wrapper cannot provide.
Otherwise:

- if the selected cooperative portfolio has no material gain, keep the shipped
  schedule;
- if an eight-worker cooperative portfolio crosses the threshold but can use
  an existing per-division schedule, update the appropriate `casc_*` schedule
  through the normal source and schedule tests; no new top-level flag is needed;
- do not implement a new top-level flag from solo set-cover alone, and do not
  weaken the 8-core/128-GiB policy to make adaptive runs look like a promotion.

Canonical details and experimental boundaries live in
`docs/guides/benchmarking.md`, `crates/mrs-bench/README.md`, and the dated reports
they cite. Keep those reports current by adding evidence, not by embedding a new
leaderboard into `AGENTS.md`.
