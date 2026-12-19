# Codex TPTP v10.0.0 rating-0.0 follow-up (2026-12-11)

## Summary

A filtered Codex rerun at producer commit `0dc4c46` processed the 2,641 TPTP
v10.0.0 problems that met all of the following conditions:

- current header rating exactly `0.0`;
- declared status `Theorem`, `Unsatisfiable`, or `ContradictoryAxioms`;
- Codex result division `EPR`, `EPU`, `FEQ`, `FNE`, or `UEQ`;
- dialect `CNF` or `FOF`.

The new system was recorded as `mrs-0.3.0-g0dc4c46`. It returned **1,951 decisive
answers**, of which **1,944 strictly verified as `VerifiedGood`**. There were
seven `Unknown` kernel verdicts and **zero `VerifiedBad`**. Relative to the
retained `mrs-0.2.3-gca16b8f` rows for the exact same problem-name set, the raw
solve count rose by 49 (+2.58 percentage points) and the strictly verified count
rose by 47. These are observational results, not a paired or randomized
code-only estimate.

> **2026-12-14 update:** A later rerun at producer commit
> `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b` was recorded as
> `mrs-0.3.0-g999ae4d`. It returned **2,022 raw decisive answers** and
> **2,020 `VerifiedGood`** rows on the same 2,641-problem subset, versus
> 1,951 raw and 1,944 `VerifiedGood` for this report's `g0dc4c46` run: **+71
> raw solves, +76 strict solves, 85 gross gains / 14 gross losses**. It is a
> major absolute coverage improvement, but the comparison remains unpaired and
> configuration-changing. See the
> [2026-12-14 30-second rerun report](codex-tptp-v10-rating0-30s-2026-12-14.md).
>
> **2026-12-18 update:** the fresh system-9 result plus a fixed-runner 240-second
> rerun of its 617 misses raises the assembled rating-0 coverage union to
> **2,434 raw / 2,413 `VerifiedGood`**, with 207 residual rows. These are not a
> single 2,641-row campaign and should not replace a paired comparison. See the
> [pipe-fix recovery report](codex-tptp-v10-pipefix-recovery-2026-12-18.md).

## Method

The source database was the external
`/home/hack/CODEX/codex-tptp-v10.0.0.db`; it is not a checked-in artifact. The
run was performed on `tlpnf9701` (16 physical / 32 logical CPUs, 64 GiB RAM) with
two concurrent problems, eight workers per problem, a 30-second timeout, the
`casc` hardware profile, disabled shared equality exchange, direct invocation of
`target/release/mrs`, and the strict kernel verification mode:

```bash
TPTP="/DATA/ai/fr22192/TPTP-v10.0.0" \
  target/release/mrs-codex tptp_rating0/Problems \
  --db codex-tptp-v10.0.0.db \
  --corpus tptp-v10.0.0 \
  --system mrs-0.3.0-g0dc4c46 \
  --hardware "16 physical / 32 logical CPUs, 64G RAM; 8 workers/job" \
  --timeout 30 --jobs 2 \
  --cmd "env MRS_WORKERS=8 MRS_HARDWARE=casc MRS_SHARED_POOL_INTERVAL=0 /DATA/ai/fr22192/mrs/target/release/mrs --time {timeout} --auto-schedule {file}" \
  --params "TPTP v10; casc divisions CNF/FOF; casc; 8 workers; jobs=2 [verify-mode=kernel]" \
  --verify-mode kernel
```

The selected set excludes THF, unknown divisions, and TFF problems. TFF is not
being claimed as unsupported wholesale, but mixed typed/arithmetic problems were
excluded so that this follow-up isolates the ordinary classical first-order
CNF/FOF path. The database's rating-0 population contained 6,730 problems
before this filter; the initial 5,053-problem selection was also unsuitable
because it included 855 THF and 734 unknown-division TFF problems.

The baseline configuration differs from this rerun. The retained
`mrs-0.2.3-gca16b8f` rows came from a full TPTP sweep using the local `mrs`
adapter, `adaptive` hardware mode, and a 48,000 MB per-process allowance. The new
run used `casc` mode and a direct-binary `--auto-schedule` command. The comparison
therefore does not isolate the source revision from wrapper and resource-policy
changes.

## Overall comparison

| Metric | `mrs-0.2.3-gca16b8f` | `mrs-0.3.0-g0dc4c46` | Delta |
|---|---:|---:|---:|
| Attempted | 2,641 | 2,641 | 0 |
| Decisive raw answers | 1,902 (72.0%) | **1,951 (73.9%)** | **+49** |
| `VerifiedGood` | 1,897 | **1,944** | **+47** |
| `VerifiedBad` | 0 | **0** | 0 |
| Kernel `Unknown` among decisive rows | 5 | 7 | +2 |
| Timeout | 680 | 688 | +8 |
| GaveUp | 59 | 2 | -57 |
| Mean solve time among decisive rows | 0.698 s | **0.623 s** | -0.075 s (-10.7%) |

The new run's status/verdict inventory was:

| Raw status | Kernel verdict | Count | Mean solve time | Mean kernel time |
|---|---|---:|---:|---:|
| `Unsatisfiable` | `VerifiedGood` | 1,261 | 0.870 s | 0.008 s |
| `Theorem` | `VerifiedGood` | 683 | 0.171 s | 0.010 s |
| `Theorem` | `Unknown` | 7 | 0.376 s | 3.091 s |
| `Timeout` | none | 688 | 30.000 s | — |
| `GaveUp` | none | 2 | 0.031 s | — |

## Division result

The exact division/status inventory supplied by the run is:

| Division | `Theorem` / `Unsatisfiable` | Timeout | GaveUp | Selected problems |
|---|---:|---:|---:|---:|
| EPR | 185 / 143 (=328 `VerifiedGood`), plus 3 `Theorem`/`Unknown` | 127 | 0 | 458 |
| FEQ | 100 / 333 (=433 `VerifiedGood`) | 362 | 0 | 795 |
| FNE | 375 / 565 (=940 `VerifiedGood`), plus 4 `Theorem`/`Unknown` | 191 | 0 | 1,135 |
| UEQ | 23 / 220 (=243 `VerifiedGood`) | 8 | 2 | 253 |

These rows reconcile to 2,641 selected problems and 1,951 decisive answers after
the 688 timeout and two `GaveUp` rows are excluded. They use the Codex profile
classification; the EPR group is the effectively-propositional subset selected
from CNF/FOF problems. A separate division-only query produced no additional
`Unknown` UEQ row, so the overall seven-`Unknown` total comes from the three EPR
and four FNE rows shown above.

## Solve-set flips

Matching both system rows by exact `problem_name` produced 88 baseline failures
that became decisive on HEAD and 39 baseline solves that failed to reproduce, for
a net gain of 49. All 88 new decisive rows have a refutation to check; 87 were
`VerifiedGood` and one (`LCL668+1.001`) was `Unknown`.

Prominent gains include:

- a cluster of `LCL` logic-calculus problems, including `LCL199-3`, `LCL201-1`
  through `LCL217-1`, and `LCL370-1`, `LCL371-1`, `LCL373-1`, `LCL381-1`,
  `LCL384-1`, `LCL385-1`, `LCL386-1`, `LCL390-1`, `LCL401-1`, and `LCL416-1`;
- `CAT001-1`, `CAT002-1`, `CAT003-1`, `CAT004-1`, and `CAT018-4`;
- `FLD033-3`, `FLD055-3`, `FLD058-3`, `FLD067-4`, `FLD069-3`, and `FLD070-4`;
- several `HEN` and algebra/ring cases; and
- five former `GaveUp` rows that became decisive: `REL024+2`, `ANA031-2`,
  `BOO022-1`, `LAT027-1`, and `LAT043-1`.

The 39 losses are distributed across families rather than concentrated in one
known unsoundness result. Notable names include `ALG002-1`, `ALG014+1`,
`ALG036+1`, `ALG067+1`; a geometry sequence from `GEO177+3` and `GEO191+3` to
`GEO204+3`; `PUZ031+1`, `COM003+1/+2`, `KRS256+1`, `LCL034-1`, `LCL090-1`,
`LCL095-1`, `LCL145-1`, `LCL656+1.010`, and `NLP122+1`.

A concentration of fast baseline-only solves deserves investigation rather than
an immediate regression attribution: many of the `GEO` and `ALG` losses solved
in under one second in the baseline. The exact cause may be route selection,
worker contention, or binary/configuration drift; the observed wall times alone
do not distinguish those explanations.

## Observations

1. The follow-up removes the prior broad-corpus noise from THF, typed arithmetic,
   and unknown-division profiles. It is a useful early first-order coverage
   sweep, not a CASC score.
2. `GaveUp` fell from 59 to 2, while the timeout count rose by 8. The net result
   is positive, but this also means 57 rows moved from immediate refusal to full
   30-second searches; the dominant operational change is not visible in the
   raw solve count alone.
3. Strict certification remained clean: no `VerifiedBad` appeared. Seven
   decisive proofs remain `Unknown`, so the raw 1,951 score must not be reported
   as 1,951 certified refutations.
4. The large `LCL` conversion cluster is consistent with the active pre-phase and
   condensed-detachment routing work documented in the December 2026 reports,
   but this unpaired Codex comparison does not identify the causal route for
   individual rows.
5. The 88/39 flip matrix and the 39 fast baseline regressions are better
   candidate inputs for a targeted rerun than evidence for immediate promotion.
   The next diagnostic should preserve the exact problem subset and use frozen
   binaries with identical wrapper, hardware profile, jobs, and memory controls.

## Evidence limits and next run

This report records database query results from a single remote run. No Codex
SQLite digest, binary digest, command-log checksum, generated subset manifest,
or corpus digest was supplied with the conversation record, and the external
database is not checked in. Reproduction should therefore begin by querying the
two named system rows and hashing the generated list before another comparison.

For a causal follow-up, freeze the baseline and HEAD binaries, generate one
manifest for the 2,641 names, and run randomized baseline/candidate pairs under
one hardware profile and one invocation path. Separate the 88 gains and 39
losses into a diagnostic regression corpus while retaining a held-out portion
for validation.
