# TPTP Rating-0 Problems Not Solved by MRS

> **Status:** historical snapshot research note with a candidate-driven method
> and a current December 18 coverage update. The 3,432-miss table in the original
> analysis is the 2026-11-29 system-1 snapshot; it is not the latest score. The
> December 18 update below is an assembled 30-second baseline plus a 240-second
> residual-rerun union, not one homogeneous campaign. Section 11 remains the
> separately scoped 202-problem LCL study.
>
> **Original analysis date:** 2026-11-29
>
> **Current coverage update:** 2026-12-18
>
> **Source database:** `/home/hack/CODEX/codex-tptp-v10.0.0.db`
>
> **Original snapshot SHA-256:** `ede727ca94627d84d1af5e7fbf57ceccc00550265713d6497a7fd225b00446c6`
>
> **Current snapshot SHA-256:** `9324948de15a650ab5ffdbf2a0c68b8fb9ab1dea8c3f92ac296b54b0264a2e64`

## 1. Research question and scope

The immediate question is: **which TPTP problems rated 0.00 have not been solved
by MRS, including the recorded all-TPTP run and prior MRS campaigns, and what
explains those misses?** This is a diagnostic study before schedule-routing ML.

`problem_profiles.campaign_solved = 1` is an imported historical signal that a
prior campaign reported a solve. It has no campaign/run identity and does not
encode strict proof-audit status, so use it as a coarse history flag—not as a
proof of certification or a complete campaign result matrix. The original
all-TPTP run is kept separate so a problem solved only in that run is not
mistaken for a prior-campaign solve; later December rows are identified by their
system IDs rather than folded into this flag.

The scope excludes higher-order THF problems. In the result-division classifier,
these appear as `TEQ` or `TNE`; the current database has 986 rating-0 such
problems. TFF is retained as a separate, partially supported typed-first-order
bucket. MRS has a TFF lowering path, but it does not support every TFF construct.

This rating-0 cohort is **not the CASC-31 candidate pool**. The separate
historical CASC candidate valuation uses ratings in `[0.21, 0.99]` and status/
division filters, so rating-0 problems are generally outside the standard
anti-triviality selection window. Rating drift means an old competition problem
can now have rating 0.00, but that does not make every rating-0 problem likely to
recur. See [the CASC-31 candidate valuation](../reports/benchmarks/casc31-candidate-valuation-2026-11.md).

## 2. Meaning of rating 0

The TPTP difficulty rating is empirical and relative to state-of-the-art ATP
systems in a specialist problem class: 0.00 means those systems solved the
problem, not that every prover is expected to solve it. See the
[TPTP Problem Library Manual](https://tptp.org/UserDocs/ProblemLibraryManual/TPTPTR.shtml)
and the repository's [competition-selection notes](competition-selection.md).

The Codex stores one numeric `header_rating`. Its current parser takes the first
numeric token on the `% Rating` line and does not retain the rating's TPTP release
or the full rating history. Some TPTP v10 files' first rating is labelled v9.3.0;
therefore these counts mean **the stored first rating is 0.00**, not necessarily
that a rating was recalculated for TPTP v10.0.0. Profiles with no parsed rating
are not included.

## 3. Dataset and run snapshot

The original snapshot contained 27,053 problem profiles and one primary result
row per profile. Of those, 6,730 have a stored rating of 0.00; 664 profiles have
no parsed rating. Excluding the 986 THF
(`TEQ`/`TNE`) problems leaves **5,744** rating-0 problems in scope.

The recorded run is:

| Item | Recorded value |
|---|---|
| MRS system | `mrs-0.2.3-gca16b8f` |
| Configuration | Generic CASC schedule, adaptive hardware, 8 workers, 48,000 MB per process |
| Timeout | 30 seconds per problem |
| Host | 16 physical / 32 logical CPUs, 128 GB RAM; 2 jobs |
| No-conclusion statuses | `GaveUp` or `Timeout` |

These are one run's observations. A `GaveUp` or `Timeout` here means no answer in
this recorded run, not that MRS can never solve the problem. The historical
counts in §4 below remain pinned to this system-1 row rather than the later
multi-system database.

### Current classical CNF/FOF coverage (2026-12-18)

The later campaigns restrict the refutation benchmark to the 2,641 names in
`results.division` EPR, EPU, FEQ, FNE, or UEQ. A complete fresh-binary 30-second
run (`system_id=9`) solved 2,024; the fixed-runner system 10 then reran only its
617 misses at a 240-second external timeout and solved another 410. The resulting
coverage union is:

| Measure | Count |
|---|---:|
| Rating-0 CNF/FOF cohort | 2,641 |
| Unique raw refutations (`Theorem`/`Unsatisfiable`) | **2,434 (92.16%)** |
| Problems with a `VerifiedGood` row | **2,413 (91.37%)** |
| Kernel `Unknown` rows | 21 |
| `VerifiedBad` rows | 0 |
| Still unresolved in system 10 | **207**: 173 `Timeout`, 30 `GaveUp`, 4 `Error` |

This is **not** one 2,641-row 240-second campaign. It is the union of a complete
30-second run with a 240-second rerun of only the misses. Its division split uses
the result classifier from the run:

| Division | Cohort | Raw coverage union | `VerifiedGood` union | Unresolved |
|---|---:|---:|---:|---:|
| EPR | 3 | 3 | 3 | 0 |
| EPU | 907 | 849 | 846 | 58 |
| FEQ | 463 | 439 | 422 | 24 |
| FNE | 999 | 881 | 880 | 118 |
| UEQ | 269 | 262 | 262 | 7 |

The residual is dominated by LCL (116), SYN (34), SWV (10), ALG (8), BOO/LAT
(7 each), and isolated small groups in other domains. Systems 11–13 did not add
any rating-0 solve beyond this system-9/system-10 union. Two HEN rows remain under
the default 240-second route (`HEN010-5`, `HEN011-1`); the prior HEN report also
records `HEN010-5` as a solo-s15 refutation at about 52 seconds, so that row is a
portfolio/default-route miss, not evidence that MRS has no solving path.

The runner fix is material: old Codex solved rows with `proof_emitted=true`
never exceeded 62,917 bytes, while the corrected runs emitted 1,076 proof rows
above 64 KiB, reaching 32.6 MB, and recorded no `VerifiedBad`. This explains why
many old `Timeout` rows represented an output deadlock after successful proof
construction. It does not make every newly solved row a pipe-victim: changed
routing, sharing, source revision and longer budgets also matter. See the
[December 18 pipe-fix recovery report](../reports/benchmarks/codex-tptp-v10-pipefix-recovery-2026-12-18.md).

## 4. Historical rating-0 results by inferred division (system 1)

The table uses `results.division`, which Codex infers from the parsed problem and
TPTP header status. It is not the same as official CASC-list membership. The
“combined miss” column means `campaign_solved = 0` **and** the historical system-1
30-second run returned `GaveUp` or `Timeout`.

| Inferred division | Rating-0 problems | `campaign_solved = 1` | Historical `GaveUp` | Historical `Timeout` | Combined misses |
|---|---:|---:|---:|---:|---:|
| EPR | 3 | 0 | 0 | 0 | 0 |
| EPS† | 831 | 0 | 539 | 281 | 820 |
| EPU | 907 | 3 | 9 | 205 | 212 |
| FEQ | 482 | 9 | 52 | 194 | 237 |
| FNE | 999 | 0 | 3 | 270 | 273 |
| FNN† | 275 | 0 | 212 | 63 | 275 |
| FNQ† | 267 | 0 | 166 | 101 | 267 |
| TFF* | 1,613 | 0 | 991 | 234 | 1,225 |
| UEQ | 367 | 1 | 109 | 14 | 123 |
| **Total (THF excluded)** | **5,744** | **13** | **2,081** | **1,362** | **3,432** |

Thus, in the historical system-1 snapshot, **3,432** in-scope rating-0 problems
were both not marked as solved in prior campaigns and had no conclusion in that
run. Another 2,299 have
`campaign_solved = 0` but returned a non-`GaveUp`/non-`Timeout` SZS status in that
historical run; those raw statuses should not automatically be treated as certified.
Conversely, 11 of the 13 problems marked campaign-solved still ended in
`GaveUp`/`Timeout` in that particular historical 30-second run.

† EPS, FNN, and FNQ are expected satisfiable/counter-satisfiable tasks, not
ordinary refutation targets. They should be analyzed separately when measuring
MRS refutation performance. The inferred division alone is not always enough to
identify the expected result: inspect `problem_profiles.header_status` as well.
* TFF is typed first-order and is retained here, but should be stratified by
supported constructs before treating every TFF miss as a search failure.

The excluded THF `TEQ`/`TNE` rows account for 986 more rating-0 problems; all 986
returned `GaveUp` in roughly 20 ms in this run. They are outside this study's MRS
performance cohort, not missed theorem-proving opportunities for the current
first-order system.

## 5. Evidence limits and interpretation

- The 3,432 historical combined misses remain a useful **investigation cohort**, not a
  homogeneous class of search failures. Separate early `GaveUp`, timeout,
  resource-limit, unsupported-construct, and expected-model cases.
- The division classifier uses TPTP header status as well as formula structure.
  TFF and UEQ buckets contain mixed expected statuses; use `header_status` when
  separating theorem/refutation tasks from model-finding tasks.
- The Codex has a structured `failure_detail` for 2,472 of the 3,432 combined
  misses, but no raw stdout/stderr path for any of them. Missing details and
  output evidence will require targeted reruns with captured logs.
- `campaign_solved` is a boolean history signal, not a per-campaign result
  matrix. A separate scan of available campaign audit artifacts can produce a
  different count because it has different coverage. Future strategy
  comparisons need run-level outcomes, hardware/time metadata, and verification
  evidence rather than this flag alone. In particular, the CASC-31 candidate
  pool's `campaign_solved` counts below differ from the union of archived
  strict-audit rows; neither should silently replace the other.
- Do not infer a routing advantage from this cohort alone. First determine why
  MRS misses these cases; then evaluate candidate routes against the same
  policies, time limits, and hardware on held-out problem families.

## 6. Reproduction query

The following query is the historical snapshot query. Run it against the
2026-11-29 database digest, not the current multi-system file: the current
`problem_profiles.campaign_solved` flags no longer match that snapshot, so the
current file reproduces the system-1 raw status counts but returns 3,443 combined
misses rather than the archived 3,432. The explicit system/timeout filter is
still required to avoid multiplying one problem by later result rows:

```sql
SELECT r.division,
       COUNT(*) AS rating0_problems,
       SUM(CASE WHEN p.campaign_solved = 1 THEN 1 ELSE 0 END) AS campaign_solved,
       SUM(CASE WHEN r.status = 'GaveUp' THEN 1 ELSE 0 END) AS gaveup,
       SUM(CASE WHEN r.status = 'Timeout' THEN 1 ELSE 0 END) AS timeout,
       SUM(CASE WHEN p.campaign_solved = 0
                 AND r.status IN ('GaveUp', 'Timeout')
                THEN 1 ELSE 0 END) AS combined_misses
FROM results r
JOIN problem_profiles p ON p.problem_name = r.problem_name
WHERE r.system_id = 1
  AND r.timeout = 30
  AND p.header_rating = 0.0
  AND r.division NOT IN ('TEQ', 'TNE')
GROUP BY r.division
ORDER BY r.division;
```

To inspect individual combined misses, order complete profiles by their
clausified size first. Incomplete profiles sort after measured profiles rather
than appearing artificially smallest:

```sql
SELECT p.problem_name,
       r.division,
       p.dialect,
       p.header_status,
       p.domain,
       p.profile_complete,
       p.num_axioms,
       p.num_clauses,
       p.num_literals,
       p.header_rating,
       r.status,
       r.failure_detail
FROM results r
JOIN problem_profiles p ON p.problem_name = r.problem_name
WHERE r.system_id = 1
  AND r.timeout = 30
  AND p.header_rating = 0.0
  AND r.division NOT IN ('TEQ', 'TNE')
  AND p.campaign_solved = 0
  AND r.status IN ('GaveUp', 'Timeout')
ORDER BY CASE WHEN p.profile_complete = 1 AND p.num_clauses > 0 THEN 0 ELSE 1 END,
         p.num_clauses,
         p.num_literals,
         p.num_axioms,
         p.problem_name
LIMIT 100;
```

## 7. Next research steps

1. Split the 3,432 combined misses by expected TPTP status, dialect, domain,
   profile completeness, and whether the result was an early `GaveUp` or timeout.
2. Triage TFF and other partially supported inputs separately from supported
   CNF/FOF search failures.
3. Use available telemetry to distinguish front-end/lowering limits, saturation
   behavior, resource pressure, and strategy sensitivity. Rerun a representative
   sample with stdout/stderr capture where the Codex has no diagnostic detail.
4. Only after the failure modes are understood, form a routing-training dataset
   with one outcome per problem/policy/run and evaluate on held-out problem
   families. See [ML research status](ml.md) for the existing evaluation rule.
5. Treat the LCL-202 results below as a family-specific lead, not a result for the
   5,744-problem global cohort. The next comparison should use a clean producer
   tree and randomized paired baseline/candidate runs on this fixed subset; keep
   the 3-second pre-pass cost and strict proof verdicts in the objective.

## 8. Connection to the CASC-31 candidate study

The Codex database also contains the separate candidate set
`casc31-tptp-v10-history-v1`, built from historical CASC lists and TPTP v10.0.0
profiles. Its eligibility rule is rating `[0.21, 0.99]`, the target division's
expected status, and non-propositional input; it is a forecast pool, not an
official CASC-31 list. The pool contains 404 UEQ, 1,834 FEQ, and 398 FNE
problems. Therefore, do not equate this pool with the 5,744 rating-0 problems
in this note.

For context, the Codex 30-second run produced the following results within that
candidate pool. `Raw decisive` counts a status answer; `VerifiedGood` is the
Codex kernel-validation field. The `campaign_solved` values are the imported
boolean described above. A scan of the available decompressed campaign
artifacts under `/home/hack/campaign-*` and
`/home/hack/crates/mrs-bench/results/campaign-*` found candidates with at least
one strict `VerifiedGood` result. At the time of this scan, that covered 64
`run.csv` files and 116 `certification*/audit.csv` files, deduplicated by
division and problem ID. Campaigns used different editions, budgets, builds,
and hosts, so these are historical coverage counts, not matched performance
comparisons. The exact certification-audit union is distinct from the Codex
`campaign_solved` flag and from raw campaign SZS statuses.

| Division | Candidates | Codex raw decisive | Codex `VerifiedGood` | Codex `campaign_solved` flag | Strictly verified in ≥1 scanned campaign audit |
|:---|---:|---:|---:|---:|---:|
| UEQ | 404 | 55 | 55 | 155 | 188 |
| FEQ | 1,834 | 223 | 219 | 152 | 211 |
| FNE | 398 | 47 | 43 | 55 | 79 |

The difference between the boolean flag and the audit-file scan is intentional
to preserve: they are different sources with different coverage. Do not add
these columns together or call every raw SZS answer a certified solve. The
complete ranked candidate list and SQL export instructions are in the linked
CASC-31 report.

## 9. Diagnostic example: `COL044-1`

`COL044-1` illustrates how to investigate a rating-low miss without assuming a
cause from the rating. It is a TPTP v10.0.0 UEQ problem rated **0.22**, has three
unit equality clauses, and is candidate rank **366** in the separate historical
CASC-31 UEQ pool. The Codex run returned `GaveUp` after 28.1 seconds. A recorded
180-second CASC-J13 attempt timed out after about 178 seconds with 1,875,118
generated clauses, 1,676,960 LRS discards, 1,976 processed clauses, and about
60 million retained terms. These figures support a search-growth/resource
hypothesis; they do not prove that the target proof path was specifically
discarded.

The TPTP v10.0.0 `ProblemAndSolutionStatistics` records external decisive
results for this problem, including Drodi (0.10 s), E (0.50 s), Waldmeister
(0.57 s), and Vampire (6.10 s). These are library-reported observations, not
matched local runs, and the local archive does not include those provers'
proofs or enough configuration detail to explain their success.

The Codex failure detail for the 30-second run records 8 workers, 1,450
processed clauses, 680,856 generated clauses, 426,928 LRS discards, and about
7.7 million retained terms. In the archived 180-second campaign
`crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103/`,
`COL044-1` timed out after about 178.6 seconds with 1,875,118 generated clauses,
1,676,960 LRS discards, and about 60.0 million retained terms. These are
consistent with expensive search, but neither log identifies a specific
discarded proof ancestor or proves that LRS is the sole cause.

### Ordering check and correction

The problem's `N` axiom is
`apply(apply(apply(n,X),Y),Z) = apply(apply(apply(X,Z),Y),Z)`. I checked these
terms directly with MRS's default KBO and LPO implementations: both report
`Incomparable` in both directions. Under default unit weights the two sides
have equal total weight; the right side's extra `Z` also makes the left-to-right
KBO variable condition fail. Thus the earlier claim that the RHS is heavier
was incorrect. The superposition search only inserts a unit equality into the
demodulation index when one side compares strictly greater, so this `N` equality
does not become a demodulator under those defaults (see the comparison in
`crates/mrs-calculus/src/ordering.rs` and insertion gate in
`crates/mrs-search/src/given_clause.rs`). **That does not mean the equality is
unavailable to superposition or that refutation is impossible.** Strategy
configurations with custom orderings still need to be checked separately.

The current evidence points to a useful investigation—how orientation,
superposition eligibility, term growth, clause selection, and LRS interact on
this combinator family—but has not isolated a single missing inference or
heuristic. The next step is to capture a competing prover's proof/trace and
compare its inference path with an MRS run under fixed, reproducible limits.

## 10. Candidate-driven improvement loop

The rating-zero misses and CASC-31 candidates can support a systematic
development loop, with these safeguards:

1. **Keep the populations distinct.** Use rating 0.00 as a diagnostic set; use
   the historically ranked, currently eligible pool as a CASC-31 forecast.
   A low rating is evidence that other ATPs have solved the problem, not that
   MRS should solve it easily or that CASC-31 will select it.
2. **Confirm the gap under comparable conditions.** Check the exact input and
   TPTP release; record MRS binary, schedule, workers, hardware, timeout, result,
   and strict-audit status. Do not compare the 30-second adaptive Codex sweep
   directly with 180/240-second eight-worker campaigns as if they were a
   controlled speedup test.
3. **Establish the competing-prover evidence.** Prefer archived proofs or
   reproducible E/Vampire runs with the same input. Problem-library status/time
   records identify useful targets, but do not by themselves explain an
   algorithmic advantage.
4. **Classify the failure before changing code.** Distinguish unsupported input
   or lowering, ordering/inference eligibility, unproductive search, pruning or
   resource exhaustion, and proof-generation/certification failures. Use logs
   and targeted traces; do not infer a cause solely from `GaveUp` or a large
   generated-clause count.
5. **Implement a general mechanism, then test it broadly.** Add a minimal
   regression and negative controls, require sound/strictly checkable proofs,
   and evaluate by problem family or held-out set. Avoid rules keyed to a known
   problem or stored solutions; CASC requires general-purpose methods.
6. **Promote only with controlled evidence.** Follow the repository's paired
   campaign policy (at least two randomized pairs for a screen), use canonical
   CASC hardware and limits for CASC comparisons, report per-problem flips and
   strict-audit outcomes, and keep a single-run result as an observation rather
   than a schedule-promotion claim.

## 11. Follow-up: the curated LCL-202 rating-0 subset

> **Current status (2026-11-30):** The earlier 90/202 result remains an
> exploratory single-run observation, not a current score. A later
> `LCL002-1` test with 25-lemma handoff timed out without a proof; handoff is now
> disabled by default, and no new full-cohort score was produced. See the
> follow-up below.

### Inventory and prephase profile

The follow-up started from the supplied
`/tmp/opencode/lcl-202/inventory.tsv`, a curated list of **202 LCL problems**:
111 FNE and 91 FEQ. The list is a targeted historical-miss cohort, not a random
sample of all rating-0 TPTP problems. Running `prephase_dump` on the corresponding
materialized **TPTP v10.0.0** problem files parsed and lowered all 202. The
TPTP-v10 headers report rating `0.00` for all 202 entries. The first
exploratory feature export used TPTP v9.3.1 and counted 194/202 as rating 0;
the follow-up below uses the v10.0.0 corpus recorded by the campaign.
These later campaign results do not update the older Codex
`problem_profiles.campaign_solved` flag or retroactively change Sections 3–4.

The dominant prephase label is strikingly uniform:

| Prephase label | Count | Share |
|:---|---:|---:|
| `FNE/HORN/TINY/TIGHT/CONNECTED` | 97 | 48.0% |
| `FEQ/HORN/TINY/TIGHT/CONNECTED` | 90 | 44.6% |
| `FNE/NON_HORN/SMALL/TIGHT/CONNECTED` | 6 | 3.0% |
| `FNE/NON_HORN/SMALL/BACKGROUND/CONNECTED` | 3 | 1.5% |
| `FNE/NON_HORN/MEDIUM/TIGHT/CONNECTED` | 2 | 1.0% |
| `FNE/NON_HORN/MEDIUM/BACKGROUND/CONNECTED` | 2 | 1.0% |
| `FNE/NON_HORN/TINY/TIGHT/CONNECTED` | 1 | 0.5% |
| `FEQ/NON_HORN/SMALL/TIGHT/CONNECTED` | 1 | 0.5% |
| **Total** | **202** | **100%** |

Thus **187/202 (92.6%)** have the same coarse shape: Horn, tiny, tight-goal,
connected. In that 187-problem cluster, the clausified set has 3–15 clauses
(mean 7.65, median 9), mean 10.42 literals, mean unit ratio 0.769, and Horn
ratio 1.00. The mean maximum term depth is 4.72 and the average distinct
predicate count is 1.56. Predicate arity is at most one in 182 of the 187; four
also use a binary predicate, and one uses only nullary predicates. All 202 are
one connected component, and the measured tautology/PLE/BCE preprocessing
removes zero clauses. The remaining 15 are non-Horn; 14 are modal relational
encodings and one is `LCL491+1`.

Prephase assigns `feasibility=LIKELY` to 188 and `UNLIKELY` to 14. This is a
structural estimate, not a claim that this prover or any particular strategy
will solve a given item. In particular, small clause count and a low community
rating do not imply that the proof is short in the term algebra explored by
condensed detachment.

### What the condensed-detachment run actually did

The inventory exposed a failure mode that clause-level prephase features alone
do not capture. Many of the Horn cases encode sentential calculi through a
theoremhood predicate and a detachment rule; implication appears both as
`implies(X,Y)` and as `or(not(X),Y)`, and some inputs separate `axiom(X)` from
`theorem(X)` with an inclusion clause. General superposition sees these as
first-order terms and can generate a large closure even when the input has only
a handful of clauses.

The candidate implementation on branch `feat/condensed-detachment-search`,
commit `bef271d`, generalized the rule recognition and axiom lifting, replaced
the old FIFO closure with a weight-guided given-clause loop, and added indexed
pairing/forward subsumption plus minimal proof-DAG extraction. The campaign log
shows that the pre-pass was attempted on 187 compact-Horn rows: 182 matched a
recognized detachment shape and 5 returned `no_fragment`; among the matched
rows, **178 stopped at the 3-second deadline and 4 returned a refutation**:
`LCL097-1`, `LCL381-1`, `LCL384-1`, and `LCL416-1`. The 4 pre-pass refutations
are not 4 new campaign solves: `LCL097-1` and `LCL416-1` were already solved by
the baseline portfolio. `LCL002-1` is a useful counterexample to equating
`LIKELY` with “easy for MRS”: it has 3 clauses and the dominant Horn label, yet
the pre-pass used its full 3-second budget and the complete CASC run timed out.

### Campaign outcomes and strict replay

Three one-run campaigns covered the same 202 names with 8 workers and the CASC
240-second per-problem limits:

| Campaign | Producer | Raw solves | Strict `VerifiedGood` | `Unknown` | `VerifiedBad` |
|:---|:---|---:|---:|---:|---:|
| `campaign-lcl-202-J1-01-20261126` | `main`, `8341856` | 88/202 (FEQ 25, FNE 63) | 82 | 6 | 0 |
| `campaign-lcl-202-condensed-2000-J1-03-20261126` | `main`, `8341856`, old opt-in prototype | 88/202 (FEQ 24, FNE 64) | 82 | 6 | 0 |
| `campaign-lcl-202-condensed-detachment-searc-J1-01-20261127` | candidate branch, `bef271d` | **90/202** (FEQ 25, FNE 65) | **84** | 6 | 0 |

Against the baseline solve set, the candidate run has **two candidate-only names**
(`LCL381-1`, `LCL384-1`) and no baseline-only names. Both candidate-only proofs
are `VerifiedGood` under strict replay. `LCL381-1` refuted in 1.715 s and
`LCL384-1` in 1.122 s, versus baseline timeouts near the 240-second limit.
For a retained solve, `LCL097-1` changed from 116.784 s and 21,661 MB peak RSS
to 0.275 s and about 30 MB: an observed 424x wall-time ratio, not a paired
speedup estimate.

The six candidate `Unknown` results are `LCL668+1.001`, `LCL674+1.010`,
`LCL674+1.015`, `LCL686+1.010`, `LCL686+1.015`, and `LCL686+1.020`. The strict
checker reports that CNF definition bodies could not be matched against the
source. They are inconclusive certification results—not `VerifiedBad` proofs.
The exact-v10 strict audit reported 84 `VerifiedGood`, 0 `VerifiedBad`, and 6
`Unknown` among the 90 emitted refutations.

The producer metadata marks all three trees dirty. Baseline and candidate ran
on `mtsdev01` with the same nominal 8-core CASC settings; the old prototype ran
on `mtsdev03`. These were not randomized paired arms, so the two-solve delta and
large per-problem timing difference are exploratory observations, not causal
source effects, a stable gain estimate, or a schedule-promotion result. The
candidate had 81,897 MB effective memory against the 128-GiB CASC allowance,
so this is not a full-memory canonical CASC measurement.

The strict replay was repeated against materialized TPTP v10.0.0 files for the
202 problems (`TPTP=/home/hack/TPTP-v10.0.0`), with `--checks strict`,
`--strict-time 240`, and four audit jobs. For the candidate, the audit identity
records `corpus_sha256=0d41519cea6b2e9b0901b27b166b989d05433f8265271b2571c248c939287be5`
and `run_csv_sha256=9b6b38dfcf1db42c05ac51f6243c294f28d9f0d88d704b8f386ce18ed6a3961`.
This corrects the first local replay, which used v9.3.1 problem files; the
TPTP-v9 and v10 bytes differ. The campaign recorded its producer problem path
under `/mnt/.../lcl-202/corpus` but did not record a digest for that copied
tree, and that path is unavailable here. Therefore the strict results are
identity-bound to the archived run CSV and the materialized v10 source set, but
the producer's copy cannot be proven byte-identical from its metadata. The
identity records the TPTP environment path, not a digest of the complete
`Axioms/` tree. The original 202-entry inventory and feature export were
session-local files under `/tmp/opencode/lcl-202/`, not checked-in corpus
artifacts. See the campaign report for the remaining run identities and result
details:
[LCL-202 condensed-detachment campaign](../reports/benchmarks/lcl-202-condensed-detachment-2026-11-27.md).

### Follow-up: the handoff screen and `LCL002-1` (2026-11-30)

The 2026-11-27 result is not evidence that MRS is competitive with the systems
whose historical successes drive a TPTP rating of 0.00. It is **90/202 raw
refutations (44.6%) and 84/202 strictly verified proofs (41.6%)**: 112 rows had
no refutation, and another six emitted proofs remain `Unknown`. Most of this
curated cohort is still unsolved or not strictly certified by MRS.

A same-binary, one-run six-problem screen on the current branch compared CD off,
CD on with no handoff, and CD on with 25 handoff lemmas. The set was
`LCL025-1`, `LCL026-1`, `LCL040-1`, `LCL059-1`, `LCL381-1`, and `LCL384-1`;
all emitted proofs were `VerifiedGood`. The raw solve counts were respectively
**4/6, 6/6, and 3/6**. The two direct CD refutations (`LCL381-1` and
`LCL384-1`) explain the count-0 arm's two additional solves. With 25 lemmas,
`LCL026-1`, `LCL040-1`, and `LCL059-1` timed out where the count-0 arm refuted.
This fixed-order, single-run screen is race-sensitive and is not a causal
estimate, but it gave no reason to retain a 25-lemma default. The earlier
two-physical-core screen is documented in
[`lcl-lemma-handoff-screen-2026-11-30.md`](../reports/benchmarks/lcl-lemma-handoff-screen-2026-11-30.md).

The highest-value follow-up was a full-limit `LCL002-1` test. The count-0 and
symbol-only runs used the same `feat/cd-lemma-handoff` release binary at
`14a3e3f` (SHA-256
`a4ce1c9e3d694a0a3962afe369f9fe4df1b468313ba56699208f5e938439a09c`). Subsequent
binaries tested raw aligned-node overlap
(`af3f160a72bfe937a684cceea3d96ea0827fde8a2eaada2278f459eadf4ef667`),
size-normalized fit
(`9a1e5587f5f25fa181455178d81a1b517e7f67c33da1f72707c94678bb99801a`), and
one-step backward-support roles
(`e02f6b19b9d98521d6309f733a5f5d57d72526534ac561175fc01c165ff32194`). All
used the same materialized TPTP v10.0.0 problem and included-axiom bytes, the
FNE CASC-30 240-second limit, eight workers, one job, sharing disabled, and
`MRS_CONDENSED_DETACHMENT=1`:

| Handoff policy | Result | CD telemetry | Strict audit |
|---|---|---|---|
| Disabled (`count=0`) | Timeout at 235.545 s | 9,392 facts; 67,471 inferences; 0 lemmas | No proof emitted |
| Symbol-only rank (`count=25`) | Timeout at 235.458 s | 9,237 facts; 66,534 inferences; 25 lemmas / 105 provenance clauses | No proof emitted; audit `non_refutation` |
| Raw structural overlap (`count=25`) | Timeout at 235.415 s | 9,362 facts; 67,088 inferences; 25 lemmas / 99 provenance clauses | No proof emitted; audit `non_refutation` |
| Normalized structural fit (`count=25`) | Timeout at 235.444 s | 9,378 facts; 67,132 inferences; 25 lemmas / 81 provenance clauses | No proof emitted; audit `non_refutation` |
| One-step backward support (`count=25`, 1 s handoff cap) | Timeout at 235.417 s | 9,411 facts; 67,786 inferences; 25 lemmas / 113 provenance clauses | No proof emitted; audit `non_refutation` |

The pre-pass hit its 3-second deadline in all five arms; none produced a proof.
The structural scores did not help. A direct unification filter found no
candidate theorem unit unifiable with a goal subterm. With a one-second
post-pass cap, the backward-support trace classified **4 major** facts (their
consequent unified with a goal subterm) and **21 minor** facts (their formula
unified with one of those majors' antecedents). The full-limit portfolio still
timed out. At the normal 50 ms handoff cap, the unification/backward scan
selected zero lemmas; the targeted full run therefore used
`MRS_CD_LEMMA_HANDOFF_MS=1000`. This is diagnostic evidence for a possible
deeper backward search, not a verified coverage gain. The wall-clock-capped CD
closure supplied different fact pools across arms, so the one-run timing and
provenance differences do not isolate a causal selector effect. Raw runs and
audits are under
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/lcl002-handoff-25/`,
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/lcl002-handoff-structural-25/`,
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/lcl002-handoff-normalized-25/`,
and `/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/lcl002-handoff-backward-25/`.
The formula traces are under the `diagnostics-*` subdirectories of
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/`.

The one-step backward-support policy was also tried on `LCL003-1`, another
count-0 timeout. It timed out at 235.469 s with 25 lemmas / 109 provenance
clauses; strict audit returned `non_refutation`. In a CD-only role screen with
`MRS_CD_LEMMA_HANDOFF_MS=1000`:
`LCL003-1` had 1 major / 24 minor candidates, `LCL012-1` had 25 major / 0
minor, `LCL005-1` and `LCL015-1` had no selected major/minor roles, and the
direct controls `LCL381-1`/`LCL384-1` refuted inside the CD pass. These are
bounded diagnostic outcomes, not portfolio coverage. The major and minor roles
are checked with separate unifiers; the trace does not compose the major's
consequent-to-goal substitution through its antecedent and into the minor fact.
Thus a role count is not evidence that a valid CD chain exists. `LCL003-1` artifacts are
under `/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/lcl003-handoff-backward-25/`;
the six CD-only traces are under
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/diagnostics-backward-sample/`.

A separate count-0 CASC-limit run was stopped at 7/202 after its first rows
reproduced known misses and were no longer useful for deciding whether to keep
handoff. Those seven raw rows contain two `Unsatisfiable` statuses
(`LCL006-1`, `LCL014-1`) and five `Timeout` statuses, including `LCL002-1`.
The partial run was not strictly audited and is **not a cohort score**; its raw
CSV, logs, and outputs were preserved at
`/tmp/opencode/lcl-202-rating0-cd0-campaign-20261130/run-full/`. The experiment
host had eight physical cores but only 81,573 MB effective memory against the
131,072 MB CASC allowance, so none of these new results is a canonical CASC
measurement.

### Interpretation

The established 2026-11-27 full-run observation remains narrow: the redesigned
CD engine accompanied two additional strictly verified refutations and a large
timing change on one retained solve, in unpaired single runs. The follow-up
does not validate the lemma handoff; `LCL002-1` remains a miss with and without
it. CD itself still looks useful on the two direct-refutation cases, but neither
the partial count-0 slice nor the six-case screen establishes a cohort-wide
effect. Do not present any of these observations as a new score or as proof that
MRS matches the majority of ATPs on rating-0 problems.

### Next research plan

1. **Keep the safe configuration:** CD remains opt-in, its production budget
   remains 3 seconds, and lemma handoff defaults to disabled. Do not spend a
   full 202-problem campaign on 25-lemma handoff without a verified targeted win.
   Do not raise the global CD budget: the earlier 60-second/100,000-fact wide
   probe found no refutations among 26 recognized LCL cases, and the local
   10-second CD-only `LCL002-1` probe also did not close its goal.
2. **Stop tuning flat seed rankings.** Raw/normalized overlap and direct
   goal-subterm unification did not solve `LCL002-1`; one-step backward support
   found major/minor candidates on `LCL002-1`, `LCL003-1`, and `LCL012-1`, but
   the full `LCL002-1` and `LCL003-1` portfolios still timed out. The next
   distinct algorithmic hypothesis is a bounded, goal-directed CD proof search
   that composes the major-to-goal and minor-to-antecedent substitutions, then
   recursively expands obligations against known theorem facts rather than
   handing a flat lemma batch to superposition. The one-step role counts are not
   proof witnesses because their substitutions are currently independent.
3. **Gate another search experiment on proof chains.** First test recursive
   obligation expansion under the existing 3-second CD budget with proof replay
   in unit tests. Run a full-limit target only if the bounded trace shows a
   plausible closing chain; require `VerifiedGood` on `LCL002-1` or a held-out
   miss before adding more target runs.
4. **Gate the expensive campaign.** Only after that screen produces a clear
   strictly verified gain without repeated retained-solve losses should a clean,
   paired 202-problem comparison be considered. Keep the 14 modal non-Horn
   outliers separate, materialize and hash the TPTP v10 inputs/includes, use
   `jobs=1`, and report both raw and strict counts. Do not extrapolate this
   curated LCL family to the global 5,744-problem cohort or CASC-31 candidate
   pool.

A separate 100-row CASC-J13 FNE count-0 campaign and its packaged-root strict
re-audit are documented in the [CASC-J13 FNE report](../reports/benchmarks/cert-j13-fne-cd-count0-2026-11-30.md).
That J13 roster and its 180-second limit are distinct from the LCL-202 subset
above; do not merge their counts.

## 12. Rating-0 follow-up: diagnose misses before tuning search

The [CASC-30 FNE handoff runs](../reports/benchmarks/cert-30-fne-cd-handoff-2026-11-30.md)
found no handoff-only solve in the CD fragment. Keep flat handoff disabled and
retain the 3-second CD cap. Treat the historical rating as a triage signal;
measure progress against a fresh, strictly audited MRS baseline.

1. Freeze a clean MRS build and a materialized TPTP v10 diagnostic cohort.
   Start with known misses, retained-solve controls and held-out families.
   Separate supported refutation tasks, expected-model tasks and unsupported
   constructs. Record both raw outcomes and proof/model verification.
2. Obtain reference proofs for a small slice. Start with `LCL002-1` and
   `LCL003-1`: replay the proofs against the same inputs, then identify the
   earliest useful detachment step MRS fails to derive or select. For non-LCL
   cases, distinguish lowering, search and certification failures before
   proposing a change. Use fixed-work traces for local diagnosis.
3. If the reference traces support backward search, prototype bounded
   recursive CD obligations with shared, composed substitutions and replayable
   resolution ancestry. Test on a tiny fixture and then the known misses;
   require a strict solve on a held-out miss before expanding the screen.
4. Run two same-host randomized pairs at fixed total budgets on eight physical
   cores, with retained-solve controls and strict audits. Report gains and
   losses by family. Expand only policies that recover verified misses without
   repeated losses. Use packaged inputs and axioms for CASC-30/J13 comparisons.
