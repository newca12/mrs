# Codex TPTP v10.0.0 pipe-fix recovery and residual resweep (2026-12-18)

## Summary

The fixed `mrs-codex` runner recovered a large, previously hidden result set
from TPTP v10.0.0. The old runner waited for a child to exit before reading its
stdout/stderr pipes. A proof larger than the operating-system pipe capacity
blocked the child in `write` until `mrs-codex` killed it at the external timeout
and recorded `Timeout`, despite search and self-check having completed.
Commit `b5a42e710cede7b3d3c7f7ce3679c82cb7cfe9dd` drains both pipes concurrently
with the wait and is pinned by tests for both a >64 KiB output regression and the
timeout-kill path.

The December 18 Codex snapshot is:

```text
/home/hack/CODEX/codex-tptp-v10.0.0.db
SHA-256: 9324948de15a650ab5ffdbf2a0c68b8fb9ab1dea8c3f92ac296b54b0264a2e64
```

It contains the following production results from a freshly built
`2792fe1` prover plus the fixed `mrs-codex` runner (`b5a42e7`):

- On the **2,641-problem classical rating-0.0 CNF/FOF cohort**, the 30-second
  system-9 run plus the 240-second rerun of its 617 misses now gives **2,434
  unique raw refutations (92.16%)** and **2,413 problems with at least one
  `VerifiedGood` row (91.37%)**. This is an assembled coverage union, not one
  complete 240-second run of all 2,641 problems.
- The fixed-runner campaigns emitted **1,076 proof rows larger than 64 KiB**,
  reaching **32,621,018 bytes**. Before the fix, every pre-fix row with
  `proof_emitted=true` was at most 62,917 bytes; the 11 apparent larger historical
  proofs were explicitly `proof_emitted=false` and therefore did not cross the
  pipe.
- The 10,325 system-1 timeout rows that had never been solved in systems 1–9
  were followed up with the 240-second rating-0 residual run and the three
  residual-recovery campaigns. The new campaigns recovered **1,540 names from
  that timeout residual (14.91%)**. Two more names that were old system-1
  `GaveUp` rows (`ALG032+1`, `ALG033+1`) were recovered by the 240-second run.
- The database's unique raw refutation-name union therefore rose from **5,546
  before the fixed-runner campaigns to 7,088 (+1,542)**. Its any-row
  `VerifiedGood` union is **6,635**; 453 raw-refuted names still have no
  `VerifiedGood` row. No `VerifiedBad` row is present in the December follow-up.

This is strong evidence that the old Codex runner substantially undercounted
completed proofs. It is not a source-only speedup claim: the follow-up changed
time budgets, source revisions, routing/sharing behaviour, and the external
runner. The corpus-wide result is also not an official CASC score.

## Campaign inventory and provenance

All four new campaigns used the 64 GiB host profile recorded as
`16 physical / 32 logical CPUs, 64G RAM; 8 workers/job`, eight MRS workers,
`MRS_HARDWARE=casc`, two concurrent jobs, the default routed pre-phase, and
strict kernel verification. The runner's 2-second soft margin means the
recorded 30-second rows give MRS an effective 28-second budget, while the
240-second rows give it 238 seconds.

| System | Recorded name | Purpose | Timeout | Attempted |
|---|---|---|---:|---:|
| 10 | `mrs-0.3.0-2792fe1-t240-fixed` | rerun the 617 system-9 rating-0 misses | 240 s | 617 |
| 11 | `mrs-0.3.1-g2792fe1-pipefix-t1` | archive-evidence Tier-1 suspects | 30 s | 135 |
| 12 | `mrs-0.3.1-g2792fe1-pipefix-sample` | deterministic residual control sample | 30 s | 192 |
| 13 | `mrs-0.3.1-g2792fe1-pipefix-full` | remaining 9,664-name timeout residual | 30 s | 9,664 |

The system labels name the prover checkout (`2792fe1`); the Codex executable used
the additional `b5a42e7` pipe-drain fix. The SQLite schema stores the text
label and command parameters, not the executable SHA-256, so that label alone is
not sufficient provenance. The nonzero large-proof emission and the runtime
self-check telemetry are the direct fingerprints of the fixed runner.

## Campaign results

| System | Raw refutations | `VerifiedGood` | `Unknown` | `VerifiedBad` | Timeout | GaveUp | Error | Emitted proofs >64 KiB | Largest emitted proof |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 | 410 | 390 | 20 | 0 | 173 | 30 | 4 | 355 | 32,621,018 B |
| 11 | 99 | 99 | 0 | 0 | 30 | 6 | 0 | 71 | 21,781,784 B |
| 12 | 30 | 29 | 1 | 0 | 136 | 26 | 0 | 16 | 9,761,168 B |
| 13 | 1,075 | 1,036 | 39 | 0 | 7,341 | 1,248 | 0 | 634 | 12,053,792 B |
| **Total rows** | **1,614** | **1,554** | **60** | **0** | **7,680** | **1,310** | **4** | **1,076** | **32,621,018 B** |

The four campaigns contain 1,609 distinct solved problem names because five
Tier-1/control solves overlap. The 60 `Unknown` rows all contain
`self_check=Certified`; the external post-hoc verification step returned
`Unknown` on large proofs (its elapsed time ranged from about 10.0 to 39.8 s),
but no row was rejected as `VerifiedBad`.

### System 10: current rating-0.0 coverage

System 9, the preceding fresh-binary 30-second run, solved 2,024 of the 2,641
classical CNF/FOF rating-0.0 rows and strictly verified 2,023. System 10 reran
only system 9's 617 `Timeout`/`GaveUp` rows at 240 seconds. It converted 410 of
those rows to decisive answers.

| Division (`results.division`) | Cohort | Raw coverage union | `VerifiedGood` union | Still unresolved |
|---|---:|---:|---:|---:|
| EPR | 3 | 3 | 3 | 0 |
| EPU | 907 | 849 | 846 | 58 |
| FEQ | 463 | 439 | 422 | 24 |
| FNE | 999 | 881 | 880 | 118 |
| UEQ | 269 | 262 | 262 | 7 |
| **Total** | **2,641** | **2,434 (92.16%)** | **2,413 (91.37%)** | **207** |

Systems 11–13 later revisited part of this residual but added no rating-0
solve beyond the system-9/system-10 union. The 207 remaining rows in system 10
are 173 `Timeout`, 30 `GaveUp`, and four `Error`. The errors are three
OS-OOM/SIGKILL rows (`LCL015-1`, `LCL016-1`,
`LCL018-1`) and one `LCL369-1` row whose condensed-detachment pre-pass reached
its 20,000-fact cap without a final refutation. The remaining domain counts are:

| Domain | Remaining |
|---|---:|
| LCL | 116 |
| SYN | 34 |
| SWV | 10 |
| ALG | 8 |
| BOO / LAT | 7 each |
| HWV / ROB | 3 each |
| HEN / HWC / NUM / PLA / PUZ / SYO | 2 each |
| ANA / COL / COM / GEO / KRS / MSC / SWB | 1 each |

The long HEN targets are now confirmed at the longer-budget 8-worker run:

- `HEN010-1`: `Unsatisfiable` in 139.492 s, `VerifiedGood`;
- `HEN011-4`: `Unsatisfiable` in 173.037 s, `VerifiedGood`.

They replace the earlier 210.574 s and 227.960 s single-host observations on a
4-core host. The two rating-0 HEN rows still unresolved by this default
240-second Codex route are `HEN010-5` and `HEN011-1`. `HEN010-5` is not a wholly
unproven MRS capability miss: the prior HEN report records a solo-s15 refutation
at about 52 s, so this is a portfolio/default-route miss in the Codex run.

### Systems 11–13: residual timeout recovery

Before the new fixed-runner campaigns, 10,325 of system 1's `Timeout` names
had never been solved in any Codex system 1–9. System 10 recovered 341 of them
while rerunning the rating-0 residual. The remaining 9,984 distinct names were
covered by systems 11–13 (the Tier-1 and control lists overlap on seven names):

| Population | Attempted | Raw refutations | Recovery rate | Strict `VerifiedGood` rows |
|---|---:|---:|---:|---:|
| Archive-evidence Tier 1 | 135 | 99 | 73.33% | 99 |
| Deterministic control sample | 192 | 30 | 15.62% | 29 |
| Remaining residual | 9,664 | 1,075 | 11.12% | 1,036 |

Systems 11–13 recovered 1,199 distinct names (five solves overlap between Tier 1
and the control sample, so only 25 of the sample's 30 raw refutations are unique
to that arm). Together with the 341 original-residual names recovered
by system 10, they convert **1,540 of the 10,325 old timeout residual (14.91%)**.
The 9,664-row residual result contains 390 CNF and 685 FOF refutations; none of
its TFF, THF, EPS, FNN, FNQ, TEQ, or TNE rows produced a refutation status.

The control sample was a deterministic stride sample, not a randomized sample;
its 15.6% point estimate was above the 11.1% observed on the remaining residual.
The completed residual run, rather than extrapolation from the sample, is the
current corpus evidence.

## Direct evidence of the pipe defect

Across the old Codex systems 1, 2, 4, 7, and 9, there were zero solved rows with
both `proof_emitted=true` and `proof_bytes > 65,536`; the maximum emitted proof
was 62,917 bytes. The 11 historical rows with reported proof sizes above that
threshold all have `proof_emitted=false` because they exceeded the 32 MiB
producer limit, so they did not fill the child pipe.

The fixed campaigns contain 1,076 emitted proof rows above 64 KiB, of which
1,072 are distinct problem names. Representative consequences are:

- `LCL145-1` — the process originally observed sleeping at 0% CPU — now records
  `Unsatisfiable` in 25.573 s with a **5,089,951-byte** `VerifiedGood` proof.
- `LCL145-1` was one of 312 system-10 solves completed in at most 30 seconds;
  301 of those 312 rows emitted a proof larger than 64 KiB. Their old `Timeout`
  classifications were strongly consistent with completed-search output
  deadlock, although a longer deadline can also change search trajectories.
- The fixed residual campaigns contain 721 emitted >64 KiB rows among 1,204
  solved campaign rows, despite all 1,204 searches completing in 28.306 s or
  less.

This establishes that the old output-capture path could not record large proofs.
It does not permit assigning every historical timeout to the pipe defect: small
proofs, changed binaries, routing/sharing, memory and longer budgets remain
additional explanations for many newly decisive rows.

## Method and evidence limits

1. **External database:** the source SQLite file and raw runner stdout are not
   checked in. This report records exact queries over the stated database digest;
   archive binaries, command logs and corpus digests are not all recoverable from
   the repository.
2. **No single-run 2,641-row 240-second claim:** the current rating-0 score is an
   assembled union of a complete 30-second run and a 240-second rerun of only its
   617 misses.
3. **No CASC score claim:** these Codex rows are an unpaired diagnostic corpus on a
   16-physical-core host with 64 GiB RAM, `jobs=2`, and `casc`-mode worker count.
   They do not replace the repository's production CASC reference campaigns.
4. **Residual sweep, not an all-profile rerun:** system 13 attempted only the
   9,664 remaining names from the old never-solved `Timeout` residual. The 7,088
   raw-refutation union is assembled across the retained old sweeps plus the new
   targeted campaigns; it is not one fresh run of all 27,053 profiles.
5. **Runner and producer changed together:** system 1–9 history was produced with
   the old pipe handling and several older prover revisions. System 10–13 use the
   fixed runner and current routed/sharing code. The result is coverage evidence,
   not a controlled code-only A/B of `b5a42e7` versus its parent.
6. **Strict verdict boundary:** the 60 `Unknown` rows are not counted as
   `VerifiedGood`; their runtime `self_check=Certified` fingerprint is supporting
   evidence only. No `Unknown` is silently promoted to strict certification.

## Reproduction queries

```sql
-- New campaign inventory
SELECT system_id, timeout, COUNT(*) AS attempted,
       SUM(status IN ('Theorem', 'Unsatisfiable')) AS raw_solved,
       SUM(kernel_validated = 'VerifiedGood') AS verified_good,
       SUM(kernel_validated = 'Unknown') AS unknown,
       SUM(kernel_validated = 'VerifiedBad') AS verified_bad
FROM results
WHERE system_id IN (10, 11, 12, 13)
GROUP BY system_id, timeout
ORDER BY system_id;

-- Current rating-0 raw / strict coverage union (system 9 + residual 10)
WITH cohort AS (
    SELECT problem_name FROM results WHERE system_id = 9
), raw AS (
    SELECT DISTINCT r.problem_name
    FROM results r JOIN cohort c USING (problem_name)
    WHERE r.system_id IN (9, 10)
      AND r.status IN ('Theorem', 'Unsatisfiable')
), vg AS (
    SELECT DISTINCT r.problem_name
    FROM results r JOIN cohort c USING (problem_name)
    WHERE r.system_id IN (9, 10)
      AND r.kernel_validated = 'VerifiedGood'
      AND r.status IN ('Theorem', 'Unsatisfiable')
)
SELECT (SELECT COUNT(*) FROM cohort) AS cohort_size,
       (SELECT COUNT(*) FROM raw) AS raw_coverage,
       (SELECT COUNT(*) FROM vg) AS strict_coverage;

-- All-name refutation union before and after the fixed-runner campaigns
SELECT
    COUNT(DISTINCT CASE WHEN system_id <= 9
        AND status IN ('Theorem', 'Unsatisfiable') THEN problem_name END) AS before,
    COUNT(DISTINCT CASE WHEN status IN ('Theorem', 'Unsatisfiable')
                         THEN problem_name END) AS after
FROM results;

-- Large emitted proofs (not merely a large producer-side `proof_bytes` report)
SELECT system_id, COUNT(*)
FROM results
WHERE system_id IN (10, 11, 12, 13)
  AND failure_detail LIKE '%proof_emitted=true%'
  AND CAST(substr(failure_detail,
                  instr(failure_detail, ' proof_bytes=') + 13, 15) AS INTEGER) > 65536
GROUP BY system_id;
```
