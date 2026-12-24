# Pre-phase boundary modulation

This policy lets a structural pre-phase plan adjust **working bounds** used by the search. It does not let the pre-phase change hard safety limits, protocol limits, proof-kernel limits, or limits shared between producers and checkers.

Structural boundary modulation is **enabled by default** for active pre-phase-routed runs. `MRS_PREPHASE_MODULATION=0` restores historical search boundaries for controlled comparisons or rollback; `--pre-phase-probe-modulate` and `MRS_PREPHASE_PROBE_MODULATION=1` additionally run the bounded probe and may refine only the LRS profile. Explicit `--schedule`, `--strategy`, and `--portfolio` runs remain unaffected.

## Design

`mrs-prephase` produces semantic policy data in `BoundaryModulation`. `mrs-search::prephase::schedule_from_plan_with_modulation_spread` converts that data into concrete `SearchConfig` values for production-routed plans. `schedule_from_plan` preserves historical search boundaries for lower-level control runs, while `schedule_from_plan_with_modulation` exposes the boolean switch used for paired comparisons.

This separation matters:

- the router can describe a policy without depending on `mrs-search`;
- base strategies retain their catalogue identity;
- route-level width bounds can only tighten strategy-specific caps;
- explicit `--schedule`, `--strategy`, and `--portfolio` runs are not modulated;
- `MRS_PREPHASE=0` preserves the previous static behavior;
- structural modulation is enabled when `MRS_PREPHASE_MODULATION` is unset or `1`; `0` preserves the historical search boundaries;
- probe modulation also forces that structural policy on for the run, while explicit schedules remain report-only;
- every resolved value is printed in `% Pre-phase boundaries:` for archived runs.

The policy currently adjusts only:

1. the width ceiling for classical subsumption resolution;
2. the width ceiling for condensation;
3. LRS cadence, target floor, queue-growth threshold, pruning margin, memory-pressure threshold, and age reserve;
4. condensed-detachment fact, inference, and wall-budget working ceilings.

These choices can make the search abandon more work, but they cannot produce an unsound refutation. A positive saturation result remains unavailable after LRS discards under the existing completeness audit.

## Optional probe refinement

`--pre-phase-probe` measures and prints a report-only trajectory; because structural modulation is default-on, probe-only reporting does not itself restore historical boundaries. `--pre-phase-probe-modulate` (or `MRS_PREPHASE_PROBE_MODULATION=1`) forces structural boundary modulation for that run, runs the same fixed-work reference probe, and may refine only the LRS profile. It leaves strategy order, pre-passes, width caps, proof limits, and hard resource ceilings unchanged. The probe-modulation request takes precedence over `MRS_PREPHASE_MODULATION=0`; explicit schedules still remain report-only.

A probe supplies evidence only when it reached its fixed 2,000-processed-clause ceiling with a live passive queue of at least 2,000 clauses. A wall timeout, terminal trajectory, or low-backlog trajectory therefore leaves the structural profile untouched; the probe never exposes its terminal verdict. The current prior is:

- moderate backlog: the work-limited probe leaves at least 2,000 live passive clauses;
- explosive backlog: at least 4,000 passive clauses plus either sixteen passive clauses per processed clause, or at least ten generated clauses per iteration together with at least 0.5 forward-subsumption events per generated clause;
- a moderate backlog moves `standard` to `early`, `early` to `aggressive`, and `retentive` to `retentive-early`;
- an explosive backlog moves `standard` or `early` to `aggressive`;
- either retentive pressure class becomes `retentive-early`, preserving its 25% age reserve instead of switching to the lower-floor aggressive profile.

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
| Equality-only, non-unit clause set | PEQ superposition with interleaved goal-subterm transforms |
| Compact condensed-detachment signature | Historical standard LRS plus the pre-pass table below |

| Otherwise | historical strategy boundaries and LRS defaults |

The condensed-detachment signature is the existing structural route predicate: non-equational or equational Horn logic, at most 32 clauses, one goal clause, one or two unary predicate symbols, at least one non-nullary function with maximum arity two, at least two unit clauses and one ternary clause, and maximum width three. It accepts a single binary connective, such as `equivalent(X,Y)`, because the specialist matches the rule's generic binary functor rather than a fixed symbol name. It does not use a problem name or source domain.

| Compact-CD shape | Facts | Inferences | Budget | Absolute budget cap |
|---|---:|---:|---:|---:|
| One predicate | 100,000 | 2,000,000 | 10% of total schedule | 15,000 ms |
| Two predicates | 50,000 | 1,000,000 | 5% of total schedule | 15,000 ms |
| Any other input | historical default | historical default | 3,000 ms fallback | existing schedule/process caps |

`mrs-search` resolves the percentage into `SearchConfig.cd_budget_ms` when the schedule is constructed. At execution time the precedence is: a valid positive `MRS_CD_*` environment value, the modulated `SearchConfig` value, then `condensed_detachment::BUDGET`, `MAX_FACTS`, or `MAX_INFERENCES`. The existing total-schedule, remaining-time, and process-wide ceilings still apply, so pre-phase modulation cannot extend the run or bypass them.

The `% Pre-phase boundaries:` line records the resolved configuration as `cd{facts=…,inferences=…,budget_ms=…}`. `default` means no modulated value was supplied and the strategy fallback will be used. A run of the pre-pass reports the final environment/modulation-resolved values in its existing `max_facts` and `max_inferences` telemetry fields and the actual bounded `budget_ms` allocation.

Concrete LRS profiles are:

| Profile | Check interval | Target floor | Active threshold | Margin | Memory % | RSS fallback | Age reserve |
|---|---:|---:|---:|---:|---:|---:|---:|
| standard | 100 | 2,000 | 10,000 | 1,000 | 80% | 1,024 MiB | 0% |
| early | 50 | 2,000 | 5,000 | 500 | 75% | 1,024 MiB | 10% |
| aggressive | 25 | 1,000 | 2,500 | 250 | 60% | 768 MiB | 10% |
| retentive | 200 | 4,000 | 20,000 | 2,000 | 85% | 1,024 MiB | 25% |
| retentive-early | 100 | 4,000 | 10,000 | 1,000 | 80% | 1,024 MiB | 25% |

The standard profile exactly matches the previous hard-coded LRS behavior. `retentive-early` is available only through probe refinement; it retains the age reserve and target floor of the deep-term policy but reacts sooner to a measured live backlog.

### LCL routing follow-up (2026-12-20)

Relaxing the compact-CD signature to one non-nullary function admits 15 additional single-connective theoremhood encodings. A local 4-worker screen forced a 12-second, 100,000-fact, 2,000,000-inference CD envelope over that cohort: `LCL123-1` produced a strictly certified refutation, while the other 14 stopped at a deadline or bound. The matcher itself already accepted `equivalent(X,Y)` and `implies(X,Y)`; this was a routing-signature correction, not a new detachment rule.

Compact condensed-detachment plans retain their widened pre-pass ceilings but use the historical standard LRS profile even when the term-depth rule would otherwise select retentive LRS. On the 45-problem CASC-shaped screen, the candidate's retentive profile turned the reproducible baseline `LCL390+2` refutation into a timeout; widening CD while retaining standard LRS restored the strict-certified proof in 82.2 s. This isolates the loss to LRS rather than CD's larger budget.

### Promotion evidence (2026-12-22–23)

The corrected compact-CD policy was compared with historical boundaries under CASC hardware policy: 8 workers, 240 s FNE runs, sharing disabled, no `MRS_CD_*` overrides, and strict post-hoc certification. Both campaigns used opposite arm orders in their two pairs and the frozen binaries recorded in their experiments.

- The selected 45-problem development cohort measured **10 → 18** strictly certified refutations in both pairs (`+8`, zero losses). The gain set was stable across both pairs.
- The problem-name-disjoint 73-problem CASC-30 FNE holdout measured **39 → 45** and **39 → 46** (`+6`, `+7`; zero losses; mean `+6.5`). Six gains appeared in both pairs: `CSR027+3`, `CSR116+27`, `KRS189+1`, `NLP260+1`, `NLP261+1`, and `NLP262+1`. `CSR036+3` appeared in pair 2 only and remains an intermittent gain.

This evidence supports enabling structural boundary modulation for active pre-phase routes by default. The holdout is problem-disjoint, not family-disjoint, so this is not a division-wide variance estimate. `MRS_PREPHASE_MODULATION=0` remains the historical-boundary control for replication and rollback; explicit schedules continue to bypass modulation.

Equality-only non-unit inputs are now classified as `PEQ` rather than `FEQ`, and a dedicated uncalibrated superposition route interleaves goal-subterm transforms. On `LCL109-3`, one 120-second local run timed out under both the new route and the prior `2,12,4,5` hyper-resolution order; no coverage gain is claimed.

SInE seed detection now recognizes FOF-to-CNF goal clauses by `distance == 0`, matching the pre-phase goal test. Trace checks on eight large modal LCL misses then showed that 43/44 through 357/359 clauses were already goal-derived; one case had 204/204 goal-derived clauses. The remaining one or two clauses supplied no removable theory. Every SInE application still removed zero clauses, so no modal-specific SInE rule or aggressive LRS profile was added.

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

Condensed-detachment modulation changes only the pre-pass's bounded working allocation. The shared schedule deadline, remaining-time check, process-wide condensed-detachment ceiling, memory watchdog, proof-byte ceilings, and verifier budgets remain unchanged. A route may select a stricter or wider operational allocation only inside these hard envelopes; it must not raise those envelopes.

## Controlled comparisons and rollback

To compare the promoted policy with historical boundaries, use `MRS_PREPHASE_MODULATION=0` for the control and `MRS_PREPHASE_MODULATION=1` for the candidate. Keep the route, pre-passes, worker count, corpus, binary, and wall budget identical. A minimum smoke screen is 5–10 problems, 3 repetitions per problem, and a 5–10 second budget, with run order alternated. Start with problems whose pre-phase CSV selects `early`, `aggressive`, or `retentive`, or whose maximum clause width crosses 32 or 64.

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

In probe mode the CSV keeps `probe_pressure`, `probe_from`, and `probe_to`, and `probe-refinements.csv` counts the policy transitions. `MRS_PREPHASE_PROBE_SPREAD` controls distribution across workers: `uniform` applies the refinement to all slots (default), `single` refines slot 0 only, and `alternating` refines even-numbered slots. The remaining slots retain the structural LRS profile, enabling heterogeneous portfolio experiments.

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

### Four-physical-core heterogeneous spread screen (2026-12-20)

`hardware_screen.sh` pins one logical CPU from each physical-core pair (`0,2,4,6`), runs four workers under CASC hardware mode, fixes an 18 GiB RSS ceiling, and alternates strict arm order. The host is four physical cores/eight SMT threads with 26 GB RAM, so this is a CASC-shaped local screen, not a CASC-equivalent measurement.

The CASC-29 problem `SWW272+1` reaches the fixed probe work limit and changes `retentive` to `retentive-early`. Three 30-second repetitions compared static retentive, one refined slot, alternating refined slots, and all slots refined:

| Arm | Certified solves | Mean wall |
|---|---:|---:|
| Static retentive | 2/3 | 26.10 s |
| One refined slot | 1/3 | 27.84 s |
| Alternating slots | 2/3 | 28.30 s |
| Uniform refinement | 0/3 | 30.22 s |

A 60-second follow-up using control, alternating, and uniform ran three strict pairs (the third pair was an added block):

| Arm | Certified solves | Mean wall | Mean search |
|---|---:|---:|---:|
| Static retentive | 3/3 | 24.11 s | 21.62 s |
| Alternating | 3/3 | 27.00 s | 24.14 s |
| Uniform | 3/3 | 32.33 s | 29.09 s |

The 30-second all-refined timeouts were therefore a deadline-tail effect, not a complete failure: uniform refinement eventually certified all three longer runs. The trajectory was consistently slower, however. Alternating refinement preserved the control arm's 30-second solve count while reducing the policy footprint to two of four slots, but it still showed no speed gain. Refining only slot 0 was less stable. On this sample, heterogeneous alternating spread is preferable to uniform, while static retentive remains the fastest control; neither candidate is promotion evidence yet.

A neighboring CASC-29 problem, `SWV122+1`, had a terminal/short probe and therefore did not trigger refinement. It certified 3/3 under both static and probe-enabled runs (2.98 s versus 3.22 s mean wall time), supplying a no-change control with the same CASC-shaped harness.

A 20-problem CASC-29 probe screen found only `SWW272+1` and `NUM926+7` eligible for retentive refinement: the other 18 stopped before the fixed-work gate and correctly remained structural. A one-repetition 30-second `NUM926+7` screen timed out in all four arms (static control, single, alternating, and uniform); the alternating and uniform runs reached the explosive gate and still produced no solve. This is one hard-miss observation, not a solve-rate estimate.

A broader 60-second confirmation followed. Seven CASC-29 retentive hard misses were screened first (`SWW180+1`, `SCT152+1`, `NUM697+4`, `NUM701+4`, `SWW470+2`, `NUM653+4`, `NUM703+4`), then a held-out set of four (`NUM924+7`, `SWW284+1`, `SWW473+1`, `SCT170+2`). Every problem had two alternating-order runs under each of static control, alternating refinement, and uniform refinement. Ten of the eleven problems passed the fixed-work gate in all four candidate runs; `NUM924+7` missed that gate during this paired block and therefore supplies no spread comparison there.

The matched table excludes `NUM924+7` so every listed candidate run actually applied a refinement:

| Arm | Runs | Certified solves | Valid refined runs | Mean wall | Mean passive | Mean LRS discarded |
|---|---:|---:|---:|---:|---:|---:|
| Static control | 20 | 0 | 0 | 60.229 s | 70,176 | 743,228 |
| Alternating | 20 | 0 | 20 | 60.279 s | 49,398 | 758,885 |
| Uniform | 20 | 0 | 20 | 60.264 s | 40,415 | 754,409 |

All 66 runs timed out at approximately the 60-second cap. `NUM924+7` contributed the other six runs outside this matched table; its four candidate runs missed the fixed-work gate. Refinement changed the intended trajectory—alternating and uniform left 30% and 42% fewer passive clauses, respectively—but converted no hard miss and changed no SZS status. The earlier `SWW272+1` result remains the only deadline-sensitive solve signal in this physical-core screen, and its static arm was faster. On the broader corpus the mechanism is observable but the coverage hypothesis is not supported.

`NUM926+7` was also run at 60 seconds as a separate two-pair hard-miss check and was 0/2 in all arms; it is excluded from the table because its candidate probes subsequently missed the fixed-work gate. A 60-second `SWV763-1` experiment on the full TPTP tree independently certified 3/3 with all-refined `retentive-early`, but it did not include a paired static control and is not used as a spread result.

An 8-worker run on all eight SMT threads is included only as a portfolio-shape stress test. Control, alternating, and uniform all timed out 0/2 at 30 s on `SWW272+1`; it is not used for timing comparison because it oversubscribes this four-core host.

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
