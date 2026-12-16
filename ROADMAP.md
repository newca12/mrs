# MRS performance and assurance roadmap

Active plan, 2026-10-25. Starting review: `030e423`. Preserve the crate-level
architecture and worker-local search; refactor boundaries incrementally.
Objective: **independently certified problems solved inside eight physical cores
and the applicable official division budget**. Targets below are research goals,
not measured gains. EPS is a certified-model objective, not a portfolio set-cover
objective. Historical plans remain evidence, not current implementation status.

## Landed foundations

- [x] Reachability-first interned proof extraction, including AVATAR roots.
- [x] Dependency-topological extraction with missing-parent/cycle refusal.
- [x] Preserve refutations from incomplete parent-guidance workers.
- [x] Stable proof identities independent of arena allocation/hash iteration.
- [x] First-registration semantics shared by clause/proof registration.
- [x] Correct solo-union, determinism and variance interpretation policies.

These fixes pass the Nix-wrapped workspace gates. They establish regression
quality, not a measured throughput or certified-coverage gain.

Additional landed runtime/evidence work: explicit pipeline-thread stack;
cooperative strict-kernel deadlines propagated from the certification coordinator;
bounded candidate backpressure; identity-bound audit caches with fresh-directory
re-audits; separate actual time/RSS/address-space fields; profiling build;
optional-feature and paired-analysis CI gates. Deadline checks are between kernel
stages/nodes, not hard preemption of a long rule or parser operation.

## P0 — Reproducible baseline and experiment ledger (weeks 1–3)

Owners: benchmark/runtime maintainers. Paths: `crates/mrs-bench/`, `docs/results/`.

- [ ] Freeze clean producer binaries, checker binaries, toolchains and corpus/include hashes.
- [ ] Append audit records keyed by producer, checker, corpus, configuration and budgets.
  Completed audits now publish immutable content-addressed CSV/identity/summary
  snapshots. Producer `run_meta.json` is now hashed when present as well as the run CSV;
  consolidating a full producer/checker ledger is still open.
- [ ] Generate the current certification dashboard from records; retain old audits unchanged.
  `mrs-tools certification-dashboard` renders selected immutable snapshots and preserves
  all outcomes. Selecting/re-auditing the authoritative current baseline is open.
- [x] Separate actual/credited time and RSS/address-space in new harness rows;
  retain signal/status evidence without inferring OOM from SIGKILL alone.
- [x] Add paired, order-randomized strictly audited baseline/candidate campaigns
  and paired descriptive outcome analysis (`mrs-tools paired-campaign`).
- [ ] Freeze stratified profiling fixtures and family-disjoint development/holdout sets.
  `mrs-tools freeze-corpus` records all file/include hashes and stable family-disjoint
  assignments (conservative domain-prefix or explicit reviewed map). Selecting
  representative profiling fixtures and freezing the competition corpus remain open.

Gate: a third party can reconstruct every headline number from immutable
artifacts. Use >=5 paired replicates as a starting screen; increase replication
when uncertainty exceeds the proposed effect. Never extrapolate a subset range.

## P1 — Representation and proof contracts (weeks 3–8)

Owners: core/search/proof maintainers. Paths: `mrs-core`, `mrs-search`, `mrs-proof`.

- [ ] Separate formula provenance from live search clauses at the type boundary.
  Landed first slice: immutable validated `SearchClauseRef`, typed passive
  insertion, unconditional active/passive compatibility-boundary validation,
  and formula steps no longer report `is_empty()`. Active-index storage now owns
  immutable validated `SearchClause` values, with a typed insertion API and
  checked legacy adapters. Separate owning formula storage (`FormulaStep`,
  `IdFormulaStep`, `SearchState::formula_store`) is established; remaining
  legacy search API migration is open.
- [ ] Replace mutable duplicate clause content with immutable per-worker storage and ID postings.
  Superposition target/source candidate passes, backward subsumption, and
  backward demodulation candidate evaluation now borrow clauses directly without
  per-candidate cloning; `LiteralIndex` provides typed `SearchClause` and borrowed
  `SearchClauseRef` accessors.
- [ ] Validate witness parent identities against source/certificate closure at registration/export.
  Export now refuses mismatched proof IDs, uncited witness references, and
  citation-cardinality mismatches for unary and binary inference rules;
  shared derivation imports remap typed witness references (including nested
  rewrite steps). Demodulation annotations resolve actual citation identities,
  not deduplicated-list offsets. Rule/metadata validation is complete at
  export: `validate_witness_against_source` in `mrs-proof` refuses typed
  witnesses incompatible with their source rule (producer-verified pairing,
  `Legacy` only when it restates the cited rule/parents exactly), input and
  definition witness/source mismatches, demodulation witnesses whose target
  is not the first cited parent or whose steps name uncited rule parents,
  AC-normalization witnesses whose axioms differ from the cited axioms, and
  avatar split/component witness shapes that do not match their parents.
  Goal-term definitions now depend on the original goal clause for proof order,
  preserving Skolem freshness before introduced definitions in shared proofs.
  The two-worker sharing-on `group.p` regression certifies through isolated replay.
- [ ] Migrate rule families to authoritative typed witnesses with exact replay.
  Subsumption resolution (forward and backward), condensation, AC normalization
  and trivial-contradiction DER now emit typed `ProofWitness` structures alongside
  resolution, factoring, superposition, demodulation, avatar and equality resolution.
  Export-time witness parent closure checks ensure exact citation correspondence.
  Direct checker consumption of the typed witness arena is open.
- [ ] Add bounded streaming output and measure proof-finalization latency/peak memory.
  `write_tstp` now serializes to a caller-owned sink without a proof-sized line
  vector; `format_tstp_bounded` enforces an exact byte ceiling and returns no
  partial proof. CLI cap integration landed across producers:
  `SearchConfig.proof_bytes_limit` (set from `--proof-bytes-limit` on every
  schedule config in `main`) bounds formatting in the given-clause finish
  paths, the strategy shared finish, and every schedule-level
  pre-pass/certified producer (EPR grounding on both arms including the
  ground given-clause fallback config, InstGen, condensed detachment,
  combinator reduction, FVO, CWA, and all certified tiers via
  `certify_ground_ordered_resolution_with_proof_limit`), so an over-ceiling
  proof is omitted as empty text instead of retained proof-sized and dropped
  at print time (telemetry still reports `proof_emitted=false`). Public
  pre-pass signatures are unchanged via `None`-delegating wrappers.
  Elaboration/per-node allocations and production latency/memory
  measurements remain open.
- [x] Make incomplete-search reasons explicit without discarding valid refutations.
  `SearchStats::incompleteness_reason` records the explicit completeness audit
  failure or pruning condition (LRS, weight, selection, guidance) on GaveUp
  or non-certified saturation without altering refutation handling, and surfaces
  in schedule failure diagnostics.

Gate: mutation/certificate-closure canaries and archived replay comparisons pass;
every changed verdict is explained. Preserve independent kernel semantics.

## P2 — Bounded, measurable runtime (weeks 6–12)

Owners: runtime/search maintainers. Paths: `src/pipeline.rs`, `src/coordinator.rs`,
`mrs-cnf`, `mrs-search`, `mrs-proof-kernel`.

- [ ] Propagate run-level cancellation/deadlines through preparation, setup,
  SAT, inference, simplification, elaboration, verification and shutdown.
  Search-local time now starts before AC detection/normalization and cancelled
  searches refuse setup immediately. All given-clause AVATAR SAT calls use
  the same worker deadline through CaDiCaL's terminator. Inner setup traversals and front-end
  traversals remain open. Shared `prepare_until`/`clausify_until` check between
  stages/formulas and return no partial clause set on expiry; normal CLI runs
  propagate their existing process deadline. Preparation, search and candidate
  certification now share one allowance, including extended casc-sim budgets.
  CaDiCaL's CDCL terminator now observes portfolio stop flags during an AVATAR
  solve as well as the deadline, so sibling completion need not wait for expiry.
  Lowering is deadline-checked per formula (`lower_problem_until` /
  `lower_into_until`, used by preparation and include resolution; expiry
  returns no partial problem). Clausification is deadline-checked between
  pipeline stages, per definition/clause, and inside the distributive CNF
  cross-product (`clausify_with_provenance_until` + `cnf::to_cnf_until`, used
  by the shared pipeline; expiry returns no partial clause set). Worker
  setup re-checks the schedule deadline between its whole-set stages (after
  SInE/premise pruning and after goal/functional-relation transforms,
  before state construction). Remaining: linear single-stage internals
  (equivalence renaming, NNF, skolemization, single-formula lowering,
  SInE/state internals) and inner search-setup traversals.
- [x] Isolate strict candidate verification in a private same-binary subprocess;
  parent enforces the original deadline, kills/reaps stalled checkers, bounds
  response bytes and refuses crash/malformed/late responses. Request-file I/O,
  global memory partitioning and OS process-launch latency remain separate limits.
- [x] Bound candidate queues by bytes as well as count: eight queued candidates,
  64 MiB queued proof text, nonblocking rejection with telemetry. Up to two
  in-flight proofs and producer-owned payloads are additional memory; verification
  itself still needs an interruptible budget boundary.
- [ ] Add stage completion telemetry, phase costs and memory-by-subsystem accounting.
  CLI emits parse/preparation start/completion markers, shared-pipeline
  lowering/include/clausification costs, and search/verify stage completion
  telemetry with durations and candidate counts; harness retains `last_completed_stage`.
  Per-subsystem memory accounting remains open.
- [ ] Add fixed-work diagnostic configuration, stable tie-breaking/seeds and trajectory digests.
  Opt-in `MRS_TRAJECTORY_DIGEST=1` hashes selected logical clauses/metadata in
  order, independent of term-interning IDs, and is retained by `repeat_search`.
  It is a selection digest, not a complete inference/pruning trace. Unified
  fixed-work configuration and remaining unstable traversal audits are open.
  `mrs-tools fixed-work-compare` now archives paired arms and refuses elapsed-time
  ratios unless ceiling, selection digest and work counters match.
  Portfolio strategy counters are now forked into worker-local ID namespaces,
  avoiding sibling allocation timing in clause-ID tie-breaking. Imported chains
  still remap IDs; shared-generator clone semantics remain for single-pipeline users.
  AC removal, backward-demodulation candidates and AVATAR reactivation use stable
  clause-ID order rather than hash traversal when order affects selection/IDs.
- [ ] Extract selection, simplification, inference, AVATAR and sharing modules
  behind concrete contracts; avoid dynamic dispatch/allocation in hot loops.

Gate: adversarial/deep inputs stop within a declared grace period; fixed-work
trajectories reproduce. Profile representative FEQ/FNE/UEQ/EPR classes before
choosing optimization work. Shared CI timings are not performance evidence.

## P3 — Engine efficiency (months 3–5)

Prerequisites: P0/P2 measurements and P1 identity contract.

- [ ] Measure ID-only retrieval and reduced clause cloning.
  Landed ID-only resolution/superposition query APIs and migrated the main loop
  and backward-demodulation discovery. Compatibility APIs remain; differential
  recall/removal tests cover both. Fixed-work timing and memory measurements open.
- [ ] Improve subsumption filter selectivity and repeated-variable matching costs.
  Subsumption checks now feature polarity presence pre-filtering to fail fast
  before subterm interning or renaming. Subsumption resolution matching now
  uses in-place index flipping without cloning target literal vectors.
- [ ] Measure corrected demodulation memo hit rates and invalidation cost.
- [ ] Allocate only selected passive queues; compact tombstones by measured thresholds.
  Opt-in `MRS_SPECIALIZE_QUEUES=1` retains only selector-needed optional heaps,
  preserving age/weight fallbacks and LRS behavior; queue rebuilds retain the
  policy. Differential selector/pruning tests pass. `passive_queue_entries`
  records actual retained entries including tombstones. Promotion/compaction
  thresholds require fixed-work memory/trajectory measurements. Experimental
  `MRS_COMPACT_QUEUES=1` removes only tombstones above a declared storage ratio;
  differential selector tests cover FIFO/priority preservation. Term/proof
  retention counts and removed-tombstone totals are exposed alongside queue size.
- [ ] Compare indexed backward rewriting policies, including requeue-to-passive.
- [ ] Prototype shared immutable prepared input with worker-local derived arenas.
- [ ] Bound inference batches and avoid avoidable intermediate collections.
  The 2026-11-21 slice shares lazy-copy term transformations across substitution,
  renaming and rewriting; literal rewriting avoids temporary argument vectors,
  and unification retrieval preserves order while skipping mismatching symbols.
  Oracle, recall/removal and proof replay tests pass. Local fixed-work profiles
  use 4.26% fewer instructions, but paired wall-clock timings are mixed; no
  general throughput or eight-worker coverage gain is established. See
  `docs/reports/benchmarks/term-transforms-2026-11-21.md`.

Targets: 1.5–2x fixed-work throughput on identified bottleneck classes and
25–40% lower large-input/history peak memory. Gate: repeated actual eight-worker
certified coverage plus proof audits; throughput alone cannot promote a default.

## P4 — Algorithmic power (months 4–8)

- [x] FEQ/UEQ: exact AC/associative witnesses (2026-12-13). Theory-aware
  superposition records kind/consumed operands/σ in
  `ProofWitness::Superposition.ac_match` and AC resolution records σ;
  `mrs-proof` emits `ac_witness(...)` (suppressed by `MRS_AC_WITNESS=0` for
  ablation) and the strict kernel recomputes that one match before falling
  back to its budgeted search. Forged-record and zero-budget regressions
  pin both directions.
- [x] FEQ/UEQ: exact AC-witness on/off campaign (2026-12-16; see
  [paired A/B summary](docs/reports/benchmarks/paired-ab-summary-2026-12-16.md)).
  Broad run +1, 0 on 30 problems (pair 1 gained `GRP776+1`, inconclusive);
  focused follow-up 0, 0 on 6 problems and did not reproduce that gain. No
  repeatable coverage benefit; unit-level AC-witness replay tests still pass
  and strict audits of completed refutations reported no `VerifiedBad` or
  `Unknown`. The Verus checker does not consume `ac_witness` yet.
- [ ] FEQ/UEQ: ordering/rewrite ablations and proof-aware algebraic search.
  Re-audit affected archived rule shapes before claiming a coverage gain.
- [ ] FNE: develop existing condensed-detachment search from current failure
  clusters; evaluate multi-queue complementarity against the shipped schedule.
- [ ] EPS/EPU: counterexample-guided instances, equality-aware grounding,
  original-problem model validation and compact independently replayable SAT certificates.
- [ ] Evaluate learned guidance only with family-disjoint data, inference overhead,
  certificate costs and paired portfolio coverage. Keep optional until promoted.

Target: 15–25% relative certified-coverage growth over P0 on entered divisions.
Gate: held-out improvements, mechanism ablations, no unexplained losses or false
definitive answers. A SAT abstraction is not a first-order model certificate.

## P5 — Actual eight-core portfolio (months 6–9)

- Adopted 2026-12-12: oversubscribed (no-reserve-worker) strict self-check
  became the binary default. Archive simulation over the latest complete
  casc-j12/j13/30 campaign per division estimated ~0.5% of strictly auditable
  solves lost to in-run deadline truncation (862–864 of 868 certified;
  892 raw). The canonical 8-core paired comparison below is now run and
  retains this default (2026-12-16).
- Study branch `study/pathological-verification-casc` (2026-12-13): recomputation
  over casc-30/j13 archives puts the pre-fix loss at 6/572 solves (1.05%,
  ~1 point/division/campaign) including fixed-reserve rejections; the coordinator
  now races 2 checkers (smallest-first, losers cancelled) with a size-scaled
  admission reserve. Residual is kernel-time-bound (ALG049-class replay ~200 s).
  See `docs/reports/benchmarks/pathological-verification-casc-2026-12-13.md`.
  The paired 8-core screen found no solve or certification gain from reserving
  a worker (see [paired A/B summary](docs/reports/benchmarks/paired-ab-summary-2026-12-16.md)).
- [ ] Optimize certified outcomes including proof size and checking latency.
- [ ] FEQ MultiQueue / Strategy 15 retention: integrate Strategy 15's SymbolWeight
  heuristic into MultiQueue priority channels or a hybrid archetype (`casc_feq_mq_hybrid`)
  to capture dense geometry refutations (`GEO641+1` class) without displacing core
  eight-worker coverage (`s04`).
- [ ] Compare sharing off/on with identical portfolios and budgets.
- [x] Measure seven-search-plus-one-checker versus other within-eight-core
  allocations (canonical 8-core paired screen, 2026-12-16: deltas 0, 0 on 7
  problems, no flips; no solve or certification gain from reserving a worker,
  so the oversubscribed default is retained — see
  [paired A/B summary](docs/reports/benchmarks/paired-ab-summary-2026-12-16.md)).
  This discharges the earlier scaled 4-core screen (2026-12-13,
  `docs/reports/benchmarks/eight-core-allocation-2026-12-13.md`), where
  reserve (3+1) certified `CSR116+39` in 3/4 pairs vs oversubscribed 0/4 and
  `ALG049+1` was faster in 4/4 pairs (dedicated checker core: kernel 12.4 s vs
  16.3 s mean) but the screen was biased against oversubscribed (1.5× vs
  canonical 1.25× thread ratio) and single-problem. Tooling used:
  `invoke.sh` honors `MRS_CERT_RESERVE_WORKER=1` and `mrs-tools
  paired-campaign` accepts per-arm `--baseline-env`/`--candidate-env`
  overlays (same binary in both arms, recorded in the manifest).
- [ ] Try bounded behavioral probes only where their full overhead is recovered.
- [ ] Replace the global lemma vector with bounded ancestry-aware exchange only
  if controlled sharing experiments demonstrate value.

Gate: paired held-out concurrent campaigns, not solo-union simulation. Account
for multiple noisy portfolio selections using a fresh final holdout.

## P6 — Formal assurance integration (months 3–12)

The source-derived inventory is `docs/reference/formal-guarantees.md`; follow
the explicit F0–F8 packages in `docs/research/formal-assurance-roadmap.md` and
the normative `formal/superposition-checker/ASSURANCE.md`. The older development
plan retains milestone history. The first 2026-11-21 repair separates semantic
values from machine IDs and admits infinite main-core domains. The following
slice parameterizes all main semantic/replay/DAG contracts by arbitrary `D`,
with nonnumeric/powerset controls and no assumed countable-model transport.
Pilot alignment, verified TPTP/normalization, FOF signature extensions, AVATAR/SAT,
finite models/grounding and dynamic completeness remain separate open projects.
Prioritize real production rule frequency and replay cost, adapter fidelity,
resource accounting and dual-check disagreement analysis. Publish a rule/coverage
matrix with explicit trusted boundaries. Formal rule count is not production
certification; decoded-IR validity does not verify TPTP lowering.

## P7 — Competition freeze (months 9–12)

Freeze source/toolchains/binaries/models/schedules; run official-budget campaigns
on eight physical cores, resource/shutdown stress tests, proof-output compliance
checks and independent reproduction. Report raw, strict-certified and model
scores separately. Stretch target: 30–50% relative certified-coverage growth over
P0 with >=99% supported-refutation certification yield under the declared budget.

## Work-package and commit contract

Each package records affected statuses, invariants, reproduction, independent
semantic review, negative canaries, telemetry and a rollback criterion. Commit
stable stages after `cargo check`, `cargo clippy --all -- -D warnings`,
`cargo fmt --all --check`, and `cargo test --workspace` (Nix-wrapped locally).
Run affected optional-feature gates too. Formal changes require the isolated
Verus gate. Do not promote hypotheses as fixes or claim campaign gains from tests.
