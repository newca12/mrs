# CASC-30 FNE active pre-phase comparison (2026-12-09–10)

> Two sequential 100-problem CASC-30 FNE campaigns used the same 8-core host,
> corpus, active pre-phase mode, hardware profile, limits, and audit identities.
> The first, at `16e7e12c`, returned 42/100 `Theorem`; the second, after the FNE
> routing guard in `e867022`, returned 46/100 `Theorem`. All 46 proofs in the
> second run and all 42 proofs in the first run strictly verified. This is one
> same-host sequential pair with four conversions and no regressions, not a
> randomized two-pair replication or a schedule-promotion result.

## Comparison

| Attribute | 2026-12-09 run | 2026-12-10 run |
|---|---|---|
| Artifact | `~/campaign-casc-30-fne-prephase-lcl-fne-route-active-J1-01-20261209` | `~/campaign-casc-30-fne-prephase-lcl-fne-route-active-J1-01-20261210` |
| Producer revision | `16e7e12c`, dirty | `1aaa8e81`, dirty (includes `e867022`) |
| Producer binary SHA-256 | `e5ad54ae79c4433b858ee87527833e12c6fbdf2f3245f3eb5242be19e3bf9dac` | `20ffd31724daf5ee8ce9cd23abe91818ea44f9f040d0b454c9bb762b46cf58c8` |
| Run CSV SHA-256 | `611dc52debae54fbc26ce27d76efd817a822b5d8826b3b83adc66e308dd01fbe` | `a5d0e1b69b31c702368a389d8c819c94c240e23e146cfe3f486c976cbea229ac` |
| `Theorem` | 42 | **46** |
| `GaveUp` | 13 | 12 |
| `Timeout` | 45 | 42 |
| `Error` | 0 | 0 |
| Strict `VerifiedGood` | 42 / 42 | **46 / 46** |
| `VerifiedBad` / `Unknown` | 0 / 0 | 0 / 0 |
| Proof omissions | 0 | 0 |

Both runs used `systems=mrs`, `MRS_PREPHASE=1`, `MRS_HARDWARE=casc`, eight
workers, disabled sharing, `jobs=1`, and CASC-30's 240-second wall limit. Both
ran on `mtsdev02` (8 physical cores, 95,979 MB RAM, 81,582 MB effective memory
reported under `casc`). Both audits used the same checker binaries and corpus
identity (`bb153a22fd4e330e035386104d3cecfea03d998e224282795f83ef51233b6f16`).

The producer commits differ and both trees were dirty, so this is not a clean
single-commit laboratory pair in the strict sense. The relevant executable
routing change in `e867022` is nevertheless isolated in the archived route
telemetry below.

## Routing change

The pre-phase table assigned:

| Rule | 2026-12-09 | 2026-12-10 |
|---|---:|---:|
| `compact-condensed-detachment` | 26 | 26 |
| `fne-resolution` | 43 | **67** |
| `forward-chaining` | 24 | **0** |
| `epr-refutation` | 4 | 4 |
| `far-goal` | 3 | 3 |

Before the fix, 24 FNE problems used the generic `forward-chaining` portfolio
`[2,14,4,5,12,8,10]`, which omitted the established FNE strategies `s11` and
`s13`. After the fix, those problems used the `fne-resolution` order
`[11,13,4,8,15,7,3,1]`.

The compact-condensed-detachment cases remained unchanged by the rule-order
fix: the same 26 problems selected `s16` plus the established FNE alternatives,
and all 8 solved CD cases in the first run solved again in the second.

## Solve-set result

All 42 first-run solves were reproduced. Four first-run timeouts became strict
refutations:

| Problem | 2026-12-09 | 2026-12-10 | Route after fix |
|---|---:|---:|---|
| `CSR060+2` | `Timeout` at 238.475 s | `Theorem` at 7.345 s | `fne-resolution` |
| `CSR115+6` | `Timeout` at 238.640 s | `Theorem` at 1.856 s | `fne-resolution` |
| `CSR115+31` | `Timeout` at 238.568 s | `Theorem` at 102.136 s | `fne-resolution` |
| `CSR115+98` | `Timeout` at 238.620 s | `Theorem` at 1.992 s | `fne-resolution` |

There were zero lost first-run solves. The only other raw-status change was
`CSR036+3`, from `GaveUp` to `Timeout`; it remained non-decisive in both runs.

The four conversions match the route defect's mechanism: each was selected by
`forward-chaining` in the first run and `fne-resolution` in the second. They are
candidate-generation evidence that the FNE guard recovers established portfolio
coverage; this single sequential pair is not sufficient by itself for promotion.

## Active-routing observations

The December 10 run solved 46/100 overall, all strictly. Relative to the
November 23 `mtsdev03` run, it retained all 41 solves and added
`CSR115+31`, `CSR115+6`, `CSR115+91`, `LCL368+1`, and `LCL368+2`. That
cross-date comparison is confounded by host, producer revision, wrapper mode,
and active versus static routing and must not be treated as a five-solve causal
delta.

For the active compact route, `LCL368+1` and `LCL368+2` solved in both December
runs and verified strictly. The December-only evidence for `LCL368+1/+2` is
consistent with the earlier LCL-202 and CASC-J13 CD observations, but it remains
an unpaired specialist-route observation until paired campaigns isolate the
CD path.

## Evidence limit

This comparison supports retaining the FNE guard for the next paired benchmark:

- preserving the established FNE portfolio restored four known solves with no
  solve regression in this same-host comparison;
- active compact-CD routing remained stable on all 26 matched cases;
- the 46/100 total is a supplemental observation, not a new canonical score.

Promotion would have required the randomized paired blocks with the same binary
controls, reported pair deltas and flips, and held-out problems/families where
appropriate. (Those paired and held-out screens have now been run; see the
follow-up below.)

## Follow-up: targeted paired routing and held-out check (2026-12-16)

See the [paired A/B summary](paired-ab-summary-2026-12-16.md). The targeted
paired screen gave deltas +1, +1 on 6 problems with no losses: routed gain
`LCL368+2` in 2/2 pairs (static timed out twice; routed solved at ~178 s
both times), and `LCL368+1` routed ~36–39 seconds faster. The 3-second
condensed-detachment pre-pass emitted no lemmas in these runs; the gain
came from the routed portfolio, not the pre-pass.

The held-out compact check did not reproduce that gain: pair 1 was 0 on 6
problems with no flips, and pair 2 was incomplete — no generalization
demonstrated. Promotion therefore remains blocked, and no experiment so far
justifies a division-wide schedule promotion.
