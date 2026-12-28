# CLI Reference

This page describes the `mrs` binary in the current workspace. The parser is a
small hand-written CLI in `src/main.rs`; there is no generated `--help` output.

## Invocation

```text
mrs [options] <file.p>
```

The positional path may be `-` only in a build with the `proover` feature. The
default time limit is 30 seconds. If `--workers` is omitted, MRS chooses a
memory-aware count based on physical CPUs.

## Search and scheduling

| Option | Meaning |
|---|---|
| `--time SECONDS` | Positive wall-clock budget. |
| `--workers N` | Positive number of search workers. |
| `--schedule NAME` | Select a named schedule and make pre-phase report-only for this run. Set `MRS_PREPHASE=0` to use `casc` as the static default when no schedule is named. |
| `--auto-schedule` | Detect the division as a fallback hint. With default pre-phase routing, the detected division does not block active replacement; with `MRS_PREPHASE=0`, select `casc_ueq`, `casc_epr`, `casc_fne`, or `casc_feq`. An explicit `--schedule` wins. |
| `--pre-phase` | Force-enable structural routing, overriding `MRS_PREPHASE=0` for that invocation. It is already on by default. |
| `--pre-phase-only` | Analyze and print the routed plan, then exit without search. |
| `--pre-phase-probe` | Also run the bounded pre-phase behavior probe and print its trajectory. It remains report-only unless probe modulation is explicitly enabled. |
| `--pre-phase-probe-modulate` | Run the bounded probe and let its fixed-work passive-queue trajectory refine only the routed plan's LRS profile. Structural boundary modulation is already default-on for active pre-phase routes; this option forces it on even when `MRS_PREPHASE_MODULATION=0`. No effect on explicit schedules. `MRS_PREPHASE_PROBE_MODULATION=1` has the same effect. |
| `--strategy N` | Run one base strategy for the full budget. Valid IDs are 1 through 15 and require a CASC schedule. |
| `--portfolio IDS` | Run an explicit cooperative portfolio such as `12,11,10,6,8,1,4,13`; supply one ID per worker. |
| `--list-schedules` | Print registered schedule names and exit. |
| `--fast` | Deprecated alias for `--schedule fast`. |
| `--goal-transform MODE` | Override goal transformation: `recursive`/`all`, `maximal`/`top`, or `none`/`off`. |

Named schedules are documented in [Schedules](schedules.md).

## Trust and diagnostics

| Option | Meaning |
|---|---|
| `--self-check` / `--certified` (default) / `--no-self-check` | Asynchronously strict-check candidate refutations and fail closed if certification is rejected or inconclusive. `--no-self-check` disables certification and emits raw uncertified candidates (measurement/control runs). |
| `--cert-reserve-worker` | Reserve one worker for strict certification when using `--self-check`. |
| `--certify-ordered` | Run the bounded ordered-resolution certifier. Requires `--workers 1 --strategy N`. Unsupported inputs return `GaveUp`. |
| `--stats`, `--info`, `--analyze`, `--profile` | Print the textual structural problem profile and exit. |
| `--profile-json` | Print the structural problem profile as JSON and exit. |
| `--include-root DIR` | Include root used by strict checking of stdin or external includes. |
| `--quiet` | Suppress non-SZS output in a `proover` feature build. |

Strict self-checking validates refutations, not arbitrary heuristic saturation.
See [Trust and verification](trust-and-verification.md).

## Search controls

| Option | Effect |
|---|---|
| `--no-bce` | Disable blocked-clause elimination. |
| `--no-ple` | Disable pure-literal elimination. |
| `--no-instgen` | Disable the EPR InstGen prepass. |
| `--no-lrs` | Disable limited-resource passive pruning. |
| `--trace-lrs` | Emit LRS pruning diagnostics. |
| `--online-control-observe` | Classify live search windows without changing the search. `MRS_ONLINE_CONTROL=observe` is equivalent. |
| `--online-control` | Enable bounded online LRS/selection redirects after fixed-work evidence. `MRS_ONLINE_CONTROL=active` is equivalent. |
| `--no-online-control` | Disable online control for this invocation, overriding `MRS_ONLINE_CONTROL`. |
| `--no-sharing` | Set `MRS_SHARED_POOL_INTERVAL=0`. |
| `--trace-bce` | Emit preprocessing diagnostics. |
| `--trace-instgen` | Emit InstGen diagnostics. |

Online control observes 100-iteration windows. Active mode acts immediately on
explosive pressure or an SOS stall, but requires confirmation for backlog and
selection redirects, restores temporary selection/LRS changes after three
healthy windows, and defaults to an eight-transition cap per worker. Set
`TRACE_ONLINE=1` for per-window diagnostics. The `% SZS detail` line records the
requested mode, observation count, final regime, redirect count, and each
applied transition. It does not alter term ordering, calculus rules, or the
active clause/proof state.

### Redundancy-elimination telemetry

The aggregate `% SZS detail` line carries three counters for the demodulation
memo, which remembers terms the unit-equality index has already been shown not to
rewrite:

| Field | Meaning |
|---|---|
| `demod_memo_lookups` | Times the memo was asked whether a term is irreducible. |
| `demod_memo_hits` | Of those, the ones it already knew. `hits / lookups` is the hit rate. |
| `demod_memo_evictions` | Times the memo reached its entry cap and was cleared. Non-zero means the cap, not the hit rate, is the limit. |

The rate is the reading that matters, and it is worth checking on any equational
problem before believing that demodulation is cheap: a memo invalidated as fast
as it is filled has a low rate and no effect, which looks identical to a
memoisation that was never consulted. `demod_memo_evictions=0` with a low rate
means the index is growing faster than the memo can be reused, not that the
memo is broken. See
[Redundancy elimination was 47% of the search](../reports/benchmarks/redundancy-throughput-2026-10.md)
for the profile that motivated it and the measured rates.

## Experimental pre-passes

| Environment variable | Effect |
|---|---|
| `MRS_PREPHASE=0` | Disable the default structural router and use the static schedule. Explicit schedules remain authoritative either way. |
| `MRS_PREPHASE_MODULATION=0` | Restore historical search boundaries for active pre-phase routes. Boundary modulation is enabled by default; `1` explicitly keeps it enabled. |
| `MRS_PREPHASE_PROBE_MODULATION=1` | Run the bounded probe and allow it to refine only the routed LRS profile when the trajectory shows live passive-queue pressure. It also forces structural modulation on for that run. |
| `MRS_PREPHASE_PROBE_SPREAD=uniform\|single\|alternating` | Spread a probe-refined profile to all slots, only slot 0, or alternating even slots while the remaining slots preserve the structural profile. Applies only when probe modulation is active. |
| `MRS_PREPHASE_PROBE_MODULATION=0` | Disable probe-based refinement. The `--pre-phase-probe` trajectory remains diagnostic-only, while structural modulation retains its default policy. |
| `MRS_CONDENSED_DETACHMENT=1` | Force-enable the bounded, proof-producing pre-pass for compact theoremhood encodings. It recognizes the single `is_a_theorem` shape and the two-predicate `axiom`/`theorem` shape, including proof-backed expansion of a definitional `implies(X,Y) = or(not(X),Y)`. It remains disabled as a global override by default, but the default structural route requests it for matched compact FNE and FEQ inputs. |

When the pre-pass runs it prints one line to stderr, whether or not it finds
anything:

```
% SZS detail condensed_detachment=ran shape=matched stop=deadline facts=4358 \
  inferences=35724 elapsed_ms=3000 budget_ms=3000 max_facts=20000 \
  max_inferences=500000 normalized=7 lemmas=25 lemma_provenance=115
```

`shape` says whether the input carried the detachment rule at all. `normalized`
counts proof-backed expansions of an equational connective definition; those
clauses replace the corresponding positive live inputs and expanding definition
for the remaining portfolio. The original negated goal stays as a goal-role
anchor, and all originals stay available as proof leaves. `stop` is the reading
that matters: `refutation` is the only positive, `deadline` /
`max_facts` / `max_inferences` mean a bound stopped the closure while it was
still making progress, and `facts_exhausted` means the closure ran out of
detachments to make — the one verdict a wider bound cannot change. Without this
line a null result is indistinguishable from a pre-pass that never ran, which is
what made the 2026-10-01 FNE campaigns unreadable; see
[Condensed detachment](../research/condensed-detachment.md).

When the pre-pass does not refute, it can hand a small set of proved theorem
units to the ordinary portfolio. The experimental ranker prioritizes direct
goal-subterm matches, then one-step major facts whose consequent unifies with a
goal subterm, then minor facts that unify with a corresponding antecedent.
Within each role it uses a unification-filtered rigid symbol/arity fit normalized
by candidate and goal-subterm size, then matched-node count, goal-symbol overlap,
reuse count, formula size, and age. This target heuristic does not establish
that a lemma will help search; the major/minor role tests use independent
substitutions and are not a proof witness. Each seed is passed with its ordinary
resolution ancestors in provenance; this adds no trusted inference rule. Handoff is
disabled by default: symbol-only and structural overlap rankers did not solve
their targeted `LCL002-1` case, and the one-step backward-support ranker also
timed out there. Set a positive count explicitly for policy experiments. When
enabled, it is bounded to 5,000 proof nodes and 50 ms within
the shared schedule deadline. This remains an experimental deterministic
utility proxy, not the learned utility model from the CD lemma-generation
literature.

| Environment variable | Default | Effect |
|---|---:|---|
| `MRS_CD_LEMMA_COUNT` | `0` | Maximum proved theorem units to seed into the remaining portfolio. Set a positive value to enable handoff while leaving the CD attempt enabled. Values above 500 are capped. |
| `MRS_CD_LEMMA_PROOF_NODES` | `5000` | Maximum union size of proof nodes retained for the selected lemma batch; values above 50,000 are capped. |
| `MRS_CD_LEMMA_HANDOFF_MS` | `50` | Post-pass selection and proof-ancestor collection budget, capped at 1,000 ms and clamped to the overall schedule deadline. |
| `MRS_CD_LEMMA_TRACE` | unset | Set `1` to log each selected lemma, role, matched goal/antecedent term, and fit score. Diagnostic only; trace output can affect timing. |

### Widening the pre-pass bounds (diagnostic only)

| Environment variable | Default | Effect |
|---|---|---|
| `MRS_CD_BUDGET_MS` | `3000` fallback | Per-problem wall budget. Overrides any opt-in pre-phase-modulated value. |
| `MRS_CD_PROCESS_MS` | `15000` | Process-wide wall budget shared across repeated calls in a long-lived process. This still caps modulated allocations. |
| `MRS_CD_MAX_FACTS` | `20000` fallback | Total theorem-fact bound, including derived facts. Overrides any opt-in pre-phase-modulated value. |
| `MRS_CD_MAX_INFERENCES` | `500000` fallback | Resolution-step bound. Overrides any opt-in pre-phase-modulated value. |
| `MRS_CD_MAX_WEIGHT` | `auto` (largest input/goal formula plus 18 term nodes, minimum 36) | Maximum term-node weight of a derived formula. |
| `MRS_CD_ONLY=1` | — | Diagnostic harness mode: stop after the condensed-detachment attempt and return `GaveUp` if it did not refute, so a later portfolio result cannot be misattributed to the pre-pass. |

These exist so a measurement can tell "the closure cannot close this fragment"
apart from "the bound stopped it first". Precedence is a valid positive
environment override, then the opt-in pre-phase-modulated `SearchConfig` value,
then the fallback above. A malformed or zero environment value therefore falls
through to the modulated value or fallback rather than taking effect: zero would
turn a bounded pre-pass into unbounded closure, which is what the bounds exist
to prevent.

Widening them spends portfolio budget — the pre-pass runs first and
`total_budget` shrinks by whatever it used — so it is a measurement action, not
a tuning one. `crates/mrs-bench/cd_bound_probe.sh` runs both bound settings over
the LCL cluster and prints the two arms side by side.

## ML options

These options parse in all builds. Their active behavior requires the relevant
feature build.

| Option | Meaning |
|---|---|
| `--log-ml-data DIR` | Write successful-refutation feature traces. With `ml`, schedule traces are written under `DIR/schedule`; worker traces use the configured format. |
| `--ml-log-csv` | Use CSV instead of wincode for trace output. |
| `--ml-weights FILE` | Load clause-selection weights in an `ml-guidance` build and default to the `ml` schedule. |
| `--ml-prune RATIO` | Enable premise pruning in an `ml` build. Requires `--ml-premise-weights`. Pruned workers are not allowed to claim positive saturation. |
| `--ml-premise-weights FILE` | Premise-selector model used with `--ml-prune`. |
| `--ml-schedule` | Deprecated alias for rule-based `--auto-schedule`; the old learned schedule classifier is retired. |
| `--ml-schedule-weights FILE` | Deprecated and ignored. |
| `--parent-guidance-weights FILE` | Load a schema-checked parent-pair linear model in a `parent-guidance` build. Guidance is restricted to the final active strategy slot in multi-strategy portfolios. |
| `--parent-guidance-threshold LOGIT` | Reject candidate inference pairs with model scores below this finite logit. Requires compatible weights; without a threshold, logging remains observational. A worker that rejects pairs cannot claim a definitive refutation or saturation. |

## Features

| Feature | Effect |
|---|---|
| default | Static prover; no stdin or quiet mode. |
| `proover` | Enables stdin input, `--quiet`, and ProoVer-friendly behavior. |
| `ml` | Enables ML trace logging and premise-selection support. |
| `ml-guidance` | Enables in-process ML-guided selection and weight loading. |
| `parent-guidance` | Enables parent-pair feature collection and opt-in inference pruning. |

Examples:

```bash
nix develop -c cargo run -- problems/socrates.p
nix develop -c cargo run -- --workers 1 --schedule casc_fne --strategy 11 problem.p
nix develop -c cargo run -- --auto-schedule --workers 8 problem.p
nix develop -c cargo run -- --workers 8 --schedule casc_feq \
    --portfolio 12,11,10,6,8,1,4,13 problem.p
```

## Environment variables

| Variable | Meaning |
|---|---|
| `TPTP` | TPTP root used to resolve standard `%include` files. |
| `MRS_SHARED_POOL_INTERVAL` | Positive polling interval enables equality sharing; `0` disables it. Default is `0`. |
| `MRS_LRS_FIXED_ITERATIONS` | Replace wall-clock LRS estimation with a fixed logical budget. |
| `MRS_LRS_POLICY=disabled` | Disable LRS. |
| `MRS_SINGLE_STRATEGY=N` | Diagnostic override for the default schedule; `16` selects the zero-time diagnostic slot and gives it the full budget. |
| `MRS_ORDERED` | Diagnostic ordered inference override; positive saturation remains fail-closed unless the bounded certifier is used. |
| `MRS_SINE_MAX_REMOVED_PERCENT` | Refuse a SInE filter that removes more than this share of the clause set. Default `100`, which disables the guard: on 74 measured solved problems SInE removed up to 99.9 % of the clause set on rows `mrs` wins, so a lower threshold switches it off where it pays. Starvation is caught instead by the no-growth and minimum-premises criteria in [`sine.rs`](../../crates/mrs-search/src/sine.rs), which separate every measured case. Values outside `0..=100` and unparsable values keep the default. |
| `TRACE_SINE=1` | Print the SInE decision per worker: clause count before and after, conjecture seed count, removed share, tolerance, depth limit, whether the filter was applied, and the `SineSkip` reason when it was refused. Diagnostic. |
| `MRS_NO_BCE`, `MRS_NO_PLE`, `MRS_NO_INSTGEN`, `MRS_NO_LRS` | Disable the corresponding search mechanism. |
| `MRS_EPR_GROUND=0` | Disable the EPR grounding refutation pre-pass, which is enabled by default on EPR problems. `MRS_EPR_GROUND=1` explicitly enables it. A matched full-division CASC-30 EPU A/B at `3e9c004` measured 9 `VerifiedGood` proofs off and 10 on; the additional `HWV078-1` proof was omitted by the former 8 MiB cap and measured 13.38 MB. A subsequent bounded local run with a 32 MiB cap strict-certified it. The A/B is one replicate; see UI-5 before treating it as a stable coverage estimate. |
| `MRS_EPR_MODEL=1` | Also enable the bounded **model** route of that pre-pass, which can return a `Satisfiable` with a model certificate. Opt-in. Measured null on CASC-30 EPS at `8a1fdd0` — 44/100 with the flag on and off — so it buys latency on rows the cert track already solves, not coverage. See [`eps-2026-09.md`](../reports/benchmarks/eps-2026-09.md). |
| `MRS_EPR_SPLIT=1` | Per-clause equality splitting inside the EPR pre-pass. Measured negative; kept for the shape. |
| `MRS_EPR_EMATCH=1` | Complementary-unit E-matching in the EPR pre-pass. Bounded experiment, off by default. |
| `MRS_EPR_PROBE=1` | Re-decide the EPR pre-pass's ground instance set with the ordinary ground given-clause loop whatever the SAT verdict. Diagnostic. |
| `MRS_EPR_LRS=1` | Restore LRS passive-queue pruning in the EPR pre-pass's ground-derivation loop. Off by default: that loop runs only after CaDiCaL has certified the instance set unsatisfiable, so pruning there discards the clauses the derivation needs. Set it to reproduce the pre-fix behaviour. |
| `TRACE_EPR=1`, `TRACE_EPR_MODEL=1`, `TRACE_EPR_DUMP=<path>` | Per-round EPR pre-pass tracing, model-path tracing, and dumping the asserted ground instance set as TPTP. Diagnostic. |
| `MRS_EPS_CERTIFY` | Set to `0` to disable the benchmark wrapper's EPS certification worker. |
| `MRS_CERTIFY_STRATEGY` | EPS wrapper certifier strategy, `1` or `7`. |

## Status semantics

| SZS status | Meaning in the default binary |
|---|---|
| `Theorem` | A refutation of a conjecture was found. |
| `Unsatisfiable` | A refutation was found for a problem without a conjecture. |
| `Satisfiable` / `CounterSatisfiable` | Only a certified complete path or validated model path may emit this. |
| `GaveUp` | Search or verification was incomplete, restricted, unsupported, or fail-closed. |
| `Timeout` | The deadline expired without a definitive result. |
| `ResourceOut` | A resource containment limit was reached. |
| `Error` | Input, parsing, or infrastructure failure. |
