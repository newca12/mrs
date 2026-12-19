# Pre-phase boundary modulation

This experiment lets a structural pre-phase plan adjust **working bounds** used by the search. It does not let the pre-phase change hard safety limits, protocol limits, proof-kernel limits, or limits shared between producers and checkers.

The current implementation is an uncalibrated structural prior. It is not evidence that the selected values improve CASC coverage.

## Design

`mrs-prephase` produces semantic policy data in `BoundaryModulation`. `mrs-search::prephase::schedule_from_plan` is the only adapter that converts that data into concrete `SearchConfig` values.

This separation matters:

- the router can describe a policy without depending on `mrs-search`;
- base strategies retain their catalogue identity;
- route-level width bounds can only tighten strategy-specific caps;
- explicit `--schedule`, `--strategy`, and `--portfolio` runs are not modulated;
- `MRS_PREPHASE=0` preserves the previous static behavior;
- every resolved value is printed in `% Pre-phase boundaries:` for archived runs.

The policy currently adjusts only:

1. the width ceiling for classical subsumption resolution;
2. the width ceiling for condensation;
3. LRS cadence, target floor, queue-growth threshold, pruning margin, memory-pressure threshold, and age reserve.

These choices can make the search abandon more work, but they cannot produce an unsound refutation. A positive saturation result remains unavailable after LRS discards under the existing completeness audit.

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

The standard profile exactly matches the previous hard-coded LRS behavior.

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

Before promotion, compare this branch with pre-phase modulation disabled under the repository's paired-campaign policy. The minimum screen is two randomized baseline/candidate pairs. Capture and compare:

- strict solve totals by division;
- per-problem flips and time-to-solution;
- passive queue growth and `lrs_discarded`;
- weight-discard, subsumption, and condensation telemetry;
- proof verification outcomes and resource stops;
- all `% Pre-phase:` and `% Pre-phase boundaries:` lines.

Prefer a narrow held-out corpus first. Do not report a selected-subset result alone as a causal gain.

## Extension points

The next implementation step should add optional probe-driven refinement after the current static policy. Candidate signals are generation rate, redundancy rate, passive-queue growth, and weight-discard rate. A probe must remain a bounded trajectory measurement and must not emit a verdict.

After width and LRS behavior have paired-campaign evidence, the next safe candidates are per-strategy pre-pass budgets and SAT-simplification query budgets. Correctness-sensitive limits should remain fixed.
