# Pre-phase boundary modulation

This experiment lets a structural pre-phase plan adjust **working bounds** used by the search. It does not let the pre-phase change hard safety limits, protocol limits, proof-kernel limits, or limits shared between producers and checkers.

The current implementation is an uncalibrated structural prior. It is not evidence that the selected values improve CASC coverage.

## Design

`mrs-prephase` produces semantic policy data in `BoundaryModulation`. `mrs-search::prephase::schedule_from_plan_with_modulation` is the only adapter that converts that data into concrete `SearchConfig` values; `schedule_from_plan` is its enabled-by-default wrapper.

This separation matters:

- the router can describe a policy without depending on `mrs-search`;
- base strategies retain their catalogue identity;
- route-level width bounds can only tighten strategy-specific caps;
- explicit `--schedule`, `--strategy`, and `--portfolio` runs are not modulated;
- `MRS_PREPHASE=0` preserves the previous static behavior;
- `MRS_PREPHASE_MODULATION=0` keeps the same routed plan and pre-passes but supplies a same-binary control arm;
- every resolved value is printed in `% Pre-phase boundaries:` for archived runs.

The policy currently adjusts only:

1. the width ceiling for classical subsumption resolution;
2. the width ceiling for condensation;
3. LRS cadence, target floor, queue-growth threshold, pruning margin, memory-pressure threshold, and age reserve.

These choices can make the search abandon more work, but they cannot produce an unsound refutation. A positive saturation result remains unavailable after LRS discards under the existing completeness audit.

## Optional probe refinement

`--pre-phase-probe` remains report-only. `--pre-phase-probe-modulate` (or `MRS_PREPHASE_PROBE_MODULATION=1`) runs the same fixed-work reference probe and may refine only the LRS profile. It leaves strategy order, pre-passes, width caps, proof limits, and hard resource ceilings unchanged.

A probe supplies evidence only when it reached its fixed 2,000-processed-clause ceiling with a live passive queue of at least 2,000 clauses. A wall timeout, terminal trajectory, or low-backlog trajectory therefore leaves the structural profile untouched; the probe never exposes its terminal verdict. The current prior is:

- moderate backlog: the work-limited probe leaves at least 2,000 live passive clauses;
- explosive backlog: at least 4,000 passive clauses plus either sixteen passive clauses per processed clause, or at least ten generated clauses per iteration together with at least 0.5 forward-subsumption events per generated clause;
- a moderate backlog moves `standard` to `early` and `early` to `aggressive`;
- an explosive backlog moves `standard` or `early` to `aggressive`;
- the `retentive` deep-term profile is deliberately left unchanged. A long-solve regression screen found that earlier pruning can lose a certified solve, so probe pressure alone is not sufficient evidence to retime it.

The `% Pre-phase probe refinement:` line records the pressure class, before/after profile, passive growth, generation rate, and redundancy rate. The plan summary then identifies the result as `probe-refined`; otherwise it remains `structural prior`.

## Structural profiles

The thresholds below are intentionally named in `mrs-prephase` and separate from the main routing-rule calibration.

| Input shape | Modulation |
|---|---|
| Maximum clause width ≥ 32 | SR width ≤ 12; condensation width ≤ 6 |
| Maximum clause width ≥ 64 | SR width ≤ 8; condensation width ≤ 4 |
| Clause count > 2,048, or maximum width ≥ 64 | `early` LRS |
| Clause count > 16,384, or pre-phase analysis capped | `aggressive` LRS |
| Maximum term depth ≥ 7, when the above size profiles do not apply | `retentive` LRS |
| Otherwise | historical strategy boundaries and LRS defaults |

Concrete LRS profiles are:

| Profile | Check interval | Target floor | Active threshold | Margin | Memory % | RSS fallback | Age reserve |
|---|---:|---:|---:|---:|---:|---:|---:|
| standard | 100 | 2,000 | 10,000 | 1,000 | 80% | 1,024 MiB | 0% |
| early | 50 | 2,000 | 5,000 | 500 | 75% | 1,024 MiB | 10% |
| aggressive | 25 | 1,000 | 2,500 | 250 | 60% | 768 MiB | 10% |
| retentive | 200 | 4,000 | 20,000 | 2,000 | 85% | 1,024 MiB | 25% |

The standard profile exactly matches the previous hard-coded LRS behavior. Retentive remains probe-ineligible after the 30-second solved-problem screen; its policy is not retimed merely because a reference run accumulates a backlog.

## Boundaries intentionally excluded

The pre-phase cannot modulate:

- CASC core and memory policy;
- thread stack size or process resource limits;
- proof and model byte ceilings;
- proof-kernel and Verus verification budgets;
- include/proof input limits;
- SAT proof manifest, event, and trace ceilings shared with certification;
- finite-model table entry ceilings;
- ML feature dimensions or schema versions.

A route may select a stricter operational budget inside one of these envelopes, but it must not raise the envelope.

## Next measurement

For an inexpensive first taste, use one release binary with `MRS_PREPHASE_MODULATION=0` for the control and `MRS_PREPHASE_MODULATION=1` for the candidate. Keep the route, pre-passes, worker count, corpus, binary, and wall budget identical. A minimum smoke screen is 5–10 problems, 3 repetitions per problem, and a 5–10 second budget, with run order alternated. Start with problems whose pre-phase CSV selects `early`, `aggressive`, or `retentive`, or whose maximum clause width crosses 32 or 64.

```bash
MRS_PREPHASE=1 MRS_PREPHASE_MODULATION=0 ./target/release/mrs \
    --time 10 --workers 4 --no-self-check problem.p
MRS_PREPHASE=1 MRS_PREPHASE_MODULATION=1 ./target/release/mrs \
    --time 10 --workers 4 --no-self-check problem.p

# Isolate probe refinement while paying the same probe cost in both arms:
MRS_PREPHASE=1 MRS_PREPHASE_MODULATION=1 MRS_PREPHASE_PROBE_MODULATION=0 \
    ./target/release/mrs --time 10 --workers 4 --no-self-check --pre-phase-probe problem.p
MRS_PREPHASE=1 MRS_PREPHASE_MODULATION=1 MRS_PREPHASE_PROBE_MODULATION=1 \
    ./target/release/mrs --time 10 --workers 4 --no-self-check --pre-phase-probe problem.p
```

Use `--no-self-check` only for the initial timing signal. Re-run any apparent solve gain with the default strict self-check enabled.

For archived TPTP rating-0 misses, use the read-only Codex selector in `crates/mrs-bench/prephase/rating_zero_misses.sh`. It keeps one representative per division, selected modulation profile, and source domain, then alternates same-binary control/candidate order. Defaults match the supplied v10.0.0 database and require the TPTP problem tree:

```bash
OUTPUT=/tmp/opencode/rating-zero-misses \
TIME_LIMIT=10 WORKERS=4 REPS=2 \
crates/mrs-bench/prephase/rating_zero_misses.sh

# Isolate the newly added probe refinement; both arms run the same probe:
PROBE_REFINEMENT=1 OUTPUT=/tmp/opencode/rating-zero-probe \
TIME_LIMIT=10 WORKERS=4 REPS=2 \
crates/mrs-bench/prephase/rating_zero_misses.sh
```

In probe mode the CSV keeps `probe_pressure`, `probe_from`, and `probe_to`, and `probe-refinements.csv` counts the policy transitions.

To inspect only the selected cohort, run `SELECT_ONLY=1 crates/mrs-bench/prephase/rating_zero_misses.sh`.

The candidate query excludes archived raw solves from the selected full-corpus system and from the 30/240-second system 9/10 reference union, and requires header rating 0.0 plus a currently modulated clause-count, width, or term-depth threshold. The current binary is still rerun as `MRS_PREPHASE_MODULATION=0`, so the report distinguishes an archived miss from a miss on this checkout.

With the supplied database defaults, the selector currently yields ten representatives:

| Division/profile | Problems |
|---|---|
| EPR early | `SWV424-1.500` |
| EPR width-only | `SWV418-1.060`, `SYN898-1` |
| FEQ early | `ALG196+1` |
| FEQ retentive | `ROB014-2` |
| FEQ width-only | `ALG035+1` |
| FNE retentive | `LCL099-1`, `NUM284-1.014`, `SYN605-1` |
| UEQ retentive | `ROB014-1` |

All ten timed out or gave up in the selected 30-second system and remained unresolved in the system 9/30-second plus system 10/240-second union.

### Verified Codex solve regression smoke (2026-12-20)

To check for an evident regression on problems MRS had already solved, the Codex system-13 snapshot was filtered to FOF/CNF rows with status `Theorem`/`Unsatisfiable`, `kernel_validated=VerifiedGood`, `time_to_solve <= 5 s`, and a static boundary-modulation trigger (large clause count, wide clauses, or term depth ≥ 7). This yielded 48 candidates.

All 48 were pre-phase-probe screened. Sixteen reached the fixed 2,000-clause probe ceiling with a live backlog and changed LRS policy. Those sixteen were run as a same-binary, alternating-order A/B with strict self-check enabled:

- control: static modulation + diagnostic probe;
- candidate: the same static modulation + probe-driven LRS refinement;
- 8-worker CASC portfolio shape, 10-second budget, two repetitions.

The sixteen names were `SEU354+2`, `SWV286-1`, `SWV287-1`, `SWV313-1`, `SWV331-1`, `SWV341-1`, `SWV345-1`, `SWV346-1`, `SWV347-1`, `SWV353-1`, `SWV360-1`, `SWV362-1`, `SWW216+1`, `SWW271+1`, `SWW272+1`, and `SWW288+1`.

The local host has four physical cores, so the eight-worker run is an oversubscribed CASC-shape screen, not a hardware-faithful CASC measurement.

| Arm | Certified solves | Runs | Mean wall time | Mean search time |
|---|---:|---:|---:|---:|
| Control | 32 | 32 | 2.570 s | 1.197 s |
| Candidate | 32 | 32 | 2.668 s | 1.281 s |

There were 0 solve losses, 0 proof-certification failures, and 0 SZS status flips across 32 pairs. All 64 emitted results were strict `Certified`.

Timing evidence is mixed: the candidate was faster on 9 of 16 problems and slower on 7. Its aggregate wall time was 3.8% higher; search time was 7.0% higher. The two largest mean slowdowns were `SEU354+2` (+23.9%) and `SWV287-1` (+23.3%), while several problems improved by 5–14%. With two repetitions and an oversubscribed host, these are timing signals rather than stable performance claims. There was no evident solve regression.

A separate four-worker, three-repetition screen on 13 of the same solved problems also returned 39/39 `Certified` solves in both arms, with no loss or SZS change. Three other historical quick solves timed out at four workers in both static and refined modes but solved 2/2 with the canonical eight-strategy shape, confirming that worker/portfolio shape, not refinement, caused that discrepancy.

### 30-second solved-problem follow-up (2026-12-20)

The three long historical solves whose probe changed the retentive profile—`SWV302-1`, `SWV756-1`, and `SWV763-1`, archived at 8.7 s, 6.9 s, and 9.6 s with `VerifiedGood`—were retested at 8 workers with a 30-second timeout and strict self-check, three alternating pairs per problem.

| Problem | Control | Probe-refined | Mean wall |
|---|---:|---:|---:|
| `SWV302-1` | 3/3 | 3/3 | 17.7 s → 19.4 s (+9.5%) |
| `SWV756-1` | 3/3 | 3/3 | 14.4 s → 14.3 s (−0.5%) |
| `SWV763-1` | 3/3 | **2/3** | 23.4 s → 25.4 s (+8.7%) |

The candidate lost `SWV763-1` in repetition 1 (`Timeout` at 30.24 s while control certified in 23.31 s), then solved in repetitions 2 and 3. Candidate peak RSS was equal or lower on these runs, so the failure is not evidence of a memory ceiling; the earlier 100-iteration pruning cadence appears to have changed the proof trajectory. Overall the control certified 9/9 and the probe-refined arm 8/9.

This is a concrete regression signal. The safe response is to stop probe-retiming the `retentive` profile. The implementation now permits probe refinement of `standard`/`early` only and records a retentive probe as unchanged. After that guard, two fresh `SWV763-1` runs at 30 s with probe modulation enabled both certified in 23.72 s and 27.37 s; the route reported no policy refinement.

### Probe-refinement rating-0 smoke (2026-12-20)

A 10-second, one-repetition screen paid the same bounded probe cost in both arms. The control kept static modulation while the candidate applied a refinement only when the probe reached its fixed work ceiling with a live backlog.

| Arm | Solves | Runs | Mean wall time |
|---|---:|---:|---:|
| Static + probe | 0 | 10 | 10.037 s |
| Probe-refined | 0 | 10 | 10.036 s |

There were 0 gains, 0 losses, and 10 unchanged SZS statuses. Only two probes reached the full-work gate and changed policy:

- `SWV424-1.500`: `early` → `aggressive`; candidate passive clauses 10,421 → 5,341 and LRS discards 42,408 → 46,900;
- `SWV418-1.060`: `standard` → `early`; candidate passive clauses 13,757 → 11,194 and LRS discards 12,042 → 19,639.

The other eight probes produced large-looking intermediate queues but did not reach 2,000 fixed-work iterations, so they correctly remained structural rather than becoming host-wall-clock evidence. Probe refinement changed queue trajectories but found no additional refutation in this cohort. This is a useful gate check, not promotion evidence.

### Rating-0 miss smoke (2026-12-19)

A 10-second, two-repetition run on the ten representatives used four workers and the same release binary. Arm order alternated. Control and candidate were the current routed plan with `MRS_PREPHASE_MODULATION` respectively 0 and 1.

| Arm | Solves | Runs | Mean wall time |
|---|---:|---:|---:|
| Control | 0 | 20 | 10.049 s |
| Candidate | 0 | 20 | 10.048 s |

There were 0 solve gains, 0 solve losses, and 19 unchanged SZS statuses across 20 pairs. One candidate `ALG196+1` run changed from `Timeout` to `GaveUp`; it did not solve. A focused 30-second screen on `SWV424-1.500`, `ALG196+1`, `LCL099-1`, and `ROB014-1` also produced 0/8 solves across both arms.

The modulation did change trajectories as intended:

- early `ALG196+1`: LRS discards 10,511 → 62,110, while passive clauses fell 22,029 → 13,449;
- retentive `LCL099-1`: LRS discards 107,820 → 91,883, while passive clauses rose 23,039 → 38,755;
- retentive `ROB014-1`: LRS discards 94,862 → 43,872, while passive clauses rose 35,385 → 86,049.

No selected archived miss converted, so this screen does **not** support the current profiles as a general rating-0 remedy. It does provide a useful negative result: changing LRS retention alone is not enough for this family, despite the `SWW478+5` smoke success. The next experiment should keep the selector but vary portfolio diversity or pre-pass allocation, and should inspect memory/term-bank pressure before increasing the retentive profile's passive allowance.

Before promotion, compare under the repository's paired-campaign policy. The minimum screen is two randomized baseline/candidate pairs. Capture and compare:

- strict solve totals by division;
- per-problem flips and time-to-solution;
- passive queue growth and `lrs_discarded`;
- weight-discard, subsumption, and condensation telemetry;
- proof verification outcomes and resource stops;
- all `% Pre-phase:` and `% Pre-phase boundaries:` lines.

Prefer a narrow held-out corpus first. Do not report a selected-subset result alone as a causal gain.

## First local smoke observation (2026-12-19)

The local 4-physical-core development host has no full CASC corpus, so this is a smoke test rather than competition evidence. A `prephase_dump --probe` pass over the checked-in problems selected one clearly relevant case: `SWW478+5` has 220 clauses and maximum term depth 19, selecting the `retentive` LRS profile. The probe processed 500 clauses and generated 24,848 within 3.1 s.

Using one release binary, the same route and pre-passes, four workers, and alternating control/candidate order:

| Test | Control (`MODULATION=0`) | Candidate (`MODULATION=1`) |
|---|---:|---:|
| Seven selected problems, 3 s, 3 repetitions | 18/21 decisive outcomes | 18/21 decisive outcomes |
| `SWW478+5`, 10 s, 3 raw repetitions | 0/3 solves; 0:10.0–10.1 s | 3/3 solves; 3.38–4.00 s |

On the 10 s `SWW478+5` runs, the standard profile discarded 110k–136k clauses while the retentive profile discarded 23,778. The candidate also generated 81k–85k clauses before solving; the control generated 164k–206k before timing out. One additional candidate run with the default self-check enabled was `Certified` in 3.30 s, with a 64 kB proof and a 37 ms strict-kernel replay.

This is encouraging because it demonstrates the intended mechanism on a real checked-in problem: retaining old clauses can avoid LRS churn and expose a short proof. It is **not** a performance claim. The comparison is one selected problem on one host, and the shorter 3 s smoke showed unchanged outcomes plus mixed sub-second timing noise on the other six problems. Next, widen the problem-family set, run held-out paired repetitions, and check memory as well as solve time before changing the profile.

## Extension points

Probe-driven LRS refinement is implemented as an explicit opt-in. It uses generation, redundancy, and passive-queue growth; weight-discard rate is recorded for diagnosis but does not yet change a boundary because the probe does not identify which portfolio slot should receive a looser term cap. The probe remains a bounded trajectory measurement and does not expose a verdict.

After width and LRS behavior have paired-campaign evidence, the next safe candidates are per-strategy pre-pass budgets and SAT-simplification query budgets. Correctness-sensitive limits should remain fixed.
