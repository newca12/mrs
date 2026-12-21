# CASC-J13 UEQ duplicate-s8 paired screen (2026-12-17)

> **Status:** rejected candidate. Two complete randomized pairs on 400 CASC-J13
> UEQ problems produced certified candidate-minus-baseline deltas of **−8** and
> **−7** (mean **−7.5**, observed range **−8 to −7**). Replacing strategy 2
> with a second strategy 8 is not a candidate for promotion.
>
> Artifacts: `/home/hack/results/paired-ueq-dups8-20261217/`. The manifest records
> their original path as `/mnt/sdd1/mrs/results/paired-ueq-dups8-20261217/`.

## Question and setup

The candidate tested one 8-worker portfolio change in the active pre-phase UEQ
route: replace the fifth slot's `s02_smallest_kbo_nocap` with another
`s08_goal10_lpo`.

| Arm | First eight slots in every UEQ row |
|---|---|
| Baseline | `4,8,12,11,2,14,15,1` |
| Candidate | `4,8,12,11,8,14,15,1` |

Goal transformations are assigned by worker slot. Zero-based slots 1 and 4
both use `RecursiveSubterms`, so the candidate's two strategy-8 entries are complete
configuration duplicates, not two differently transformed uses of the same ID.
The baseline strategy 2 and candidate strategy 8 differ in substantially more
than their term cap:

| Property | `s02_smallest_kbo_nocap` | `s08_goal10_lpo` |
|---|---|---|
| Selection | `SmallestFirst` | `GoalDirected(10)` |
| Ordering | KBO | LPO |
| Precedence | arity-minimum | goal boost |
| Symbol weight | uniform | conjecture bonus |
| Term-weight cap | none | 200 |
| AVATAR | off | on |

The portfolio still contained the uncapped s12 and s15 configurations, so this
was not an isolated test of whether *any* worker has an uncapped weight limit.
It was a test of replacing the distinct s2 search trajectory with a duplicate
s8 trajectory.

| Attribute | Value |
|---|---|
| Edition / division | CASC-J13 / UEQ, 400 problems |
| Search limit | 180 s (`--casc-times`) |
| Schedule selection | Default active pre-phase route (`ueq-completion`), no explicit schedule or portfolio |
| Hardware | `MRS_HARDWARE=casc`, 8 search workers, `jobs=1` |
| Shared equality pool | Disabled (`MRS_SHARED_POOL_INTERVAL=0`) |
| Host | `mtsdev04`, Intel Xeon E5-2407 @ 2.20 GHz, 8 physical cores |
| Host memory | 95,969 MB; `casc` reported 81,573 MB effective memory against the 131,072 MB allowance |
| Pair orders | Pair 1: candidate → baseline; pair 2: baseline → candidate |
| Seed / strict time | 20261217 / 240 s per applicable proof |

All 400 rows in the two baseline arms reported the baseline strategy vector and
all 400 rows in the candidate arms reported the duplicate-s8 vector. Both
binaries identify commit `30f498172a9b0be2444bf2a85f2a784e00f9ffa8` and
`git_dirty=true`. The baseline binary SHA-256 is
`36ad539b36902917e679ce9ea7df63c324578fe0b70edb2943fe043ab37a088f`; the
candidate is
`f5a324530c32da3c853e7614bda13ccf6a5105596528b0705aa0b30acf11df21`. The strict
auditor and ProoVer hashes are respectively
`adc189f55b06722f01942501554456d5fdae593f5c4a459b1d851ac53a94f9ac` and
`9fcc790d04de92b04ac48b811c44eeaef0ff169a1341047bf2c2ee0fc33ff2cc`.
All four audits record corpus SHA-256
`b74bdfad012a77cb9f16227a3478c8cbf710e53191a8327dc7d35ce4597f727b`.

## Paired outcomes

Every count in the score table is a strict `VerifiedGood` refutation.

| Pair | Order | Baseline | Candidate | Candidate gains / baseline-only losses | Delta |
|---:|:---:|---:|---:|---:|---:|
| 1 | C → B | 141 | 133 | 5 / 13 | **−8** |
| 2 | B → C | 142 | 135 | 5 / 12 | **−7** |

The paired mean is **−7.5 certified problems per 400-problem campaign**, with an
observed range of **[−8, −7]**. The negative result is present in both randomized
orders.

Raw generation status changed in the same direction:

| Pair / arm | `Unsatisfiable` | `GaveUp` | `Timeout` |
|---|---:|---:|---:|
| Pair 1 baseline | 141 | 11 | 248 |
| Pair 1 candidate | 133 | 24 | 243 |
| Pair 2 baseline | 142 | 11 | 247 |
| Pair 2 candidate | 135 | 24 | 241 |

There were no search errors. Across the four arms, all 551 emitted refutations
were `VerifiedGood`; there were 0 `VerifiedBad`, 0 `Unknown`, 0 verifier
timeouts, and 0 proof omissions. These are repeated run rows, not 551 distinct
problems.

## Repeated problem flips

Four problems became certified in the candidate arm in both pairs:

| Problem | Baseline pair 1 / 2 | Candidate pair 1 / 2 |
|---|---|---|
| `BOO014-10` | Timeout / Timeout | 154.903 s / 156.647 s |
| `NUN133-1` | Timeout / Timeout | 6.189 s / 6.146 s |
| `REL027-1` | Timeout / Timeout | 75.851 s / 75.152 s |
| `REL042-1` | Timeout / Timeout | 10.222 s / 10.912 s |

Twelve problems were certified by the baseline in both pairs but not by the
candidate:

| Problem | Baseline pair 1 / 2 | Candidate pair 1 / 2 |
|---|---:|---|
| `LAT018-1` | 22.646 s / 22.046 s | Timeout / Timeout |
| `LAT080-1` | 5.637 s / 5.661 s | `GaveUp` / `GaveUp` |
| `LAT081-1` | 130.949 s / 130.915 s | `GaveUp` / `GaveUp` |
| `LAT083-1` | 12.111 s / 12.201 s | `GaveUp` / `GaveUp` |
| `LAT084-1` | 136.305 s / 136.079 s | `GaveUp` / `GaveUp` |
| `LAT087-1` | 135.249 s / 136.002 s | `GaveUp` / `GaveUp` |
| `LAT092-1` | 3.430 s / 3.439 s | `GaveUp` / `GaveUp` |
| `LAT093-1` | 84.982 s / 84.907 s | `GaveUp` / `GaveUp` |
| `LAT094-1` | 6.942 s / 6.966 s | `GaveUp` / `GaveUp` |
| `LAT095-1` | 3.621 s / 3.400 s | `GaveUp` / `GaveUp` |
| `LAT096-1` | 178.039 s / 178.048 s | `GaveUp` / `GaveUp` |
| `LAT097-1` | 75.370 s / 75.434 s | `GaveUp` / `GaveUp` |

Thus the repeatable part of the tradeoff is **4 gains versus 12 losses**, net
**−8**. Three additional flips explain the remaining per-pair counts:

- `MVA011-1`: candidate-only in pair 1; both arms certified it in pair 2.
- `COL002-10`: candidate-only in pair 2; neither arm certified it in pair 1.
- `GRP681-1`: baseline-only in pair 1; both arms certified it in pair 2.

## Search observations

The eleven repeated `LAT080`–`LAT097` losses do not point to a correctness
problem: all baseline proofs pass strict replay. They point to loss of portfolio
coverage. Each candidate row ended in `GaveUp` after roughly 178 s, while the
corresponding baseline solves repeatedly within the same limit. Candidate
telemetry for these rows records between 40,474 and 175,607
`weight_discarded` clauses, and substantially more generated clauses than the
baseline on the same problem. `LAT018-1` instead changed to a timeout, with
about 2.5 million generated clauses versus about 0.35 million in the baseline.

The evidence is consistent with the removed s2 trajectory being load-bearing on
this lattice family, but the aggregate telemetry does not record which worker
produced a proof. It cannot prove that s2 emitted each baseline refutation, and
it would be incorrect to say that duplicating s8 left the portfolio with no
uncapped worker. s12 and s15 were still uncapped. The defensible observation is
that replacing s2's distinct `SmallestFirst`/KBO/no-AVATAR configuration with a
second s8 configuration repeatedly lost the lattice solves while adding four
repeatable solves elsewhere.

On 128 problem names solved in both arms of pair 1, aggregate `elapsed_ms` was
3,889.3 s for baseline and 4,649.5 s for candidate. On the 130 common names in
pair 2, it was 4,164.4 s and 4,918.0 s respectively. This is descriptive timing
evidence, secondary to certified coverage and subject to clock-sensitive worker
trajectories; it is not a speed ratio for an isolated strategy.

## Limitations and decision

- Two paired blocks meet the repository's initial screen, but remain
descriptive evidence rather than a confidence interval. The pair deltas agree,
and the principal losses repeat in every arm.
- The run used the correct 8 physical cores but the host's effective memory was
below the CASC 128-GiB allowance. No row ended in a resource error.
- Both producer metadata files are marked dirty. The exact source diff between
the frozen binaries is not archived; the binary hashes and per-row strategy
vectors establish what ran, but limit attribution beyond that observed change.
- Search is wall-clock-sensitive. The few one-pair flips are observations, not
stable problem classifications.
- All checks used the same strict auditor, ProoVer, corpus digest, environment,
and problem set. Strict audit supports the soundness of emitted refutations but
does not alter the coverage verdict.

Keep the existing UEQ slot 5 as strategy 2 and retain the current route. Do not
promote the duplicate-s8 candidate. Future replacement of that slot should be
measured as a full cooperative 8-worker portfolio and should preserve or
deliberately retest s2's repeated lattice-family coverage rather than infer
coverage from a solo union.
