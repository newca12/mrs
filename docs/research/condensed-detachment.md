# LCL Condensed-Detachment Pre-pass

The bounded `MRS_CONDENSED_DETACHMENT=1` pre-pass targets compact LCL theoremhood
encodings. It recognizes the single-predicate form `is_a_theorem(F)` and the
two-predicate form with `axiom(F)` premises lifted by `theorem(X) | ~axiom(X)`.
A typical detachment rule is

```text
~theorem(X) | theorem(Y) | ~theorem(implies(X,Y))
```

For encodings that define `implies(X,Y) = or(not(X),Y)`, the specialist expands
that definition before search. Rewrite-rule variables are standardized apart
from target variables, and each expansion is recorded as an ordinary
`demodulation` proof step. The normalized clauses replace the corresponding
positive live inputs and the expanding definition for the remaining portfolio.
The original negated goal stays as a goal-role anchor, and all originals remain
available as proof ancestors.

Detachment is replayed as two ordinary binary-resolution steps against the
actual input rule clause. Derived theorem units are retained and may be reused.
The emitted TSTP graph is therefore an ordinary resolution DAG, not a trusted
special inference. Input-shape recognition remains structural and narrow; an
unsupported shape or exhausted bound falls through to the standard portfolio.

The default pre-phase router requests this pre-pass and puts a
Mai-Code-2-derived specialist first for a **structural** compact-CD signature:
small Horn FNE or FEQ clause sets with one or two unary predicates,
unary/binary operators, unit facts/goals, and a width-three rule. It does not
inspect the problem name, TPTP source-domain prefix, or header rating. The route is marked an uncalibrated
prior. Its candidate strategy strictly solved LCL002-1 on teenf9901 in 151.6 s;
subsequent active campaigns also retained solved compact cases and converted
several prior timeouts, but the specialist has not yet passed randomized paired
replication. Other inputs retain the existing pre-phase routes. The specialist
preserves the measured `MRS_NO_LRS=1` and `MRS_EXP_NO_GEN_SR=1` effects per
worker; the latter also changes other width-gated SR paths, so the profile is
experimental rather than a generally recommended default.

`crates/mrs-bench/systems/mrs/invoke.sh` enables this active route by default;
leave `MRS_SCHEDULE` unset. Set `MRS_PREPHASE=0` for static division scheduling.
An explicit `MRS_SCHEDULE` remains authoritative and makes pre-phase report-only.

**Status: the early FIFO prototype was measured on the full FNE division in both CASC editions (2026-10-01)
and produced 0 refutations. A redesigned engine was then measured once on the curated
202-problem LCL corpus (2026-11-27): that run observed 84 `VerifiedGood` refutations
versus 82 in its baseline, including `LCL381-1` and `LCL384-1`, and a 424× timing
difference on retained solve `LCL097-1` (0.28 s vs 116.78 s, 30 MB vs 21.6 GB RAM).
The campaign's three producer trees were dirty and the runs were not paired, so these
are exploratory observations, not a causal effect or grounds to enable the pass globally.
See
[Measurement 3](#measurement-3--weight-guided-engine-and-lcl-202-campaign-2026-11-27)
and the [LCL-202 campaign report](../reports/benchmarks/lcl-202-condensed-detachment-2026-11-27.md).**

## Bounds and availability

- Historical fallback: at most 20,000 distinct theorem facts, 500,000 counted resolution steps, and three seconds per problem. With opt-in pre-phase modulation, the compact one-/two-predicate signature can instead request 50,000–100,000 facts, 1,000,000–2,000,000 inferences, and 5–10% of the total schedule budget, capped at 15,000 ms. See [Pre-phase boundary modulation](prephase-boundary-modulation.md).
- A 15-second process-wide ceiling remains, so a long-lived process handling
  multiple problems cannot repeatedly pay a fresh pre-pass ceiling.
- A derived formula may not exceed the largest input/goal formula plus 18 term
  nodes, with a minimum ceiling of 36; `MRS_CD_MAX_WEIGHT` can override it.
- Disabled as a global override unless `MRS_CONDENSED_DETACHMENT=1` is set, but
  requested by the default pre-phase route for the compact structural signature above.
- Receiver-aware under strict asynchronous self-check (like the combinator
  and InstGen pre-passes): a CD refutation is submitted to the certification
  coordinator, and the portfolio keeps racing if the coordinator does not
  stop the schedule. (It previously did not run at all when a coordinator
  was active, which — since strict self-check became the default — silently
  disabled the pass; the probe harness therefore still passes
  `--no-self-check` to measure the pre-pass alone.)
- A bounded no-result outcome is inconclusive; the regular schedule still runs.

The wall budgets and structural bounds are overridable —
`MRS_CD_BUDGET_MS`, `MRS_CD_PROCESS_MS`, `MRS_CD_MAX_FACTS`,
`MRS_CD_MAX_INFERENCES`, and `MRS_CD_MAX_WEIGHT`, listed in
`docs/reference/cli.md` — for exactly one purpose: telling "the closure cannot
close this fragment" apart from "the bound stopped it first". A valid positive
environment override wins over the opt-in modulated `SearchConfig` value; when
neither is present, the historical fallback applies. A malformed or zero value
falls through to that next bounded value rather than taking effect. Widening
these limits spends portfolio budget, so it is a measurement action, and
`crates/mrs-bench/cd_bound_probe.sh` is the harness for doing it.

## The pre-pass reports why it stopped

Every run with the pre-pass enabled prints one line to stderr, whether or not it
finds anything:

```text
% SZS detail condensed_detachment=ran shape=matched stop=deadline facts=12000 inferences=35724 elapsed_ms=3000 budget_ms=3000 max_facts=20000 max_inferences=500000 normalized=7 lemmas=0 lemma_provenance=0
```

`stop=refutation` is the only positive. `stop=deadline`, `stop=max_facts` and
`stop=max_inferences` mean a bound stopped the closure while it was still
deriving detachments, so a wider bound could change the answer. `stop=facts_exhausted`
means the closure ran out of detachments to make, which no wider bound can change.
`shape=unmatched` means the input did not carry the rule clause at all and the
pre-pass declined without working. `normalized` is the number of proof-backed
connective-definition expansions handed to the ordinary portfolio.

This line did not exist when the campaigns below ran, and its absence is the
main reason those runs are hard to read.

## Measurement 1 — the two FNE campaigns (2026-10-01)

Four campaigns, `results/campaign-{casc30,cascj13}-fne-{condensed,ref}-W8C16J2-20261001`,
each 100 FNE problems, 8 workers, two jobs at a time, official CASC wall clock
(FNE is 240 s on CASC-30 and 180 s on CASC-j13). "condensed" is
`MRS_CONDENSED_DETACHMENT=1`, "ref" is the flag off. Same commit
(`38e1f85`), same binary sha within each edition pair.

| arm | solved | refutations from the pre-pass |
|---|---|---|
| casc-30 condensed | 42 | **0** |
| casc-30 ref | 42 | — |
| cascj13 condensed | 36 | **0** |
| cascj13 ref | 35 | — |

The zero is not an inference, it is a count. A pre-pass refutation returns early
with a single-strategy report (`strategy_idx=0, strategy_id=0`,
`SearchStats::default()`), and all 155 solves across the four runs carry the
ordinary eight-strategy signature
`strategy_ids=0:11;1:8;2:4;3:15;4:10;5:3;6:12;7:1`. The `condensed_detachment`
string that does appear in the raw output is a TPTP `file(...)` provenance tag
inside `LCL982+1.p` itself, present identically in both arms.

Solve sets are otherwise indistinguishable: casc-30 solved the same 42 problems
in both arms, and casc-j13 differs by `SYO605+1`, which is not an LCL problem and
was lost in the arm that hit the OS OOM killer.

### What the campaigns cost

The pre-pass runs before the portfolio and shrinks `total_budget` by whatever it
used, so its cost is visible in mrs's own clock on deadline-bound rows. Across the
LCL cluster the condensed arm's `elapsed_ms` runs behind the ref arm's, by a mean
of 867 ms and by a full second on the worst rows — about 0.4 % of a CASC-30
limit, paid per problem, for nothing.

### Why the campaigns could not have concluded anything

This is the part that matters for reading the table above.

`cd_budget` is capped at one second, against a 238 s problem. The pre-pass was
being asked to close the fragment in 1/240th of the time the problem is allowed.
And it was not even finishing: of the LCL rows with a measurable budget shift,
29 of 48 hit the full 1 s wall cap rather than CD's own fact/step bound. Those
rows record a closure that was **cut off**, not a closure that **failed**.

So the honest statement of measurement 1 is *"the pre-pass does not close an LCL
problem in ≤1 s"*. It is not *"condensed detachment does not help on FNE"*, and
writing the second would have been a mistake.

### Two other things the campaigns were not measuring

- **Different problem sets.** CASC-30 FNE and CASC-j13 FNE share only 34 of 100
  problems, so 42 versus 36 is set composition, not a regression. On the shared
  34, casc-30 solves 9 in both arms and casc-j13 solves 10 in both.
- **The two campaigns overran each other.** Each pair ran concurrently: four jobs
  times eight workers on sixteen cores, and up to four times ~59 GB of memory
  demand on a 128 GB box. `NLP260+1`, `NLP261+1` and `NLP262+1` were SIGKILLed by
  the OS OOM killer or stopped at `resource_reason=memory` in the casc-j13 arms
  while surviving to a full 240 s Timeout in both casc-30 arms. 24 of 100 casc-30
  problems exceed 20 GB and one peaks at 59 GB, so W8 J2 is already at the memory
  ceiling and two campaigns at once is not a shape that exists.

Neither affects the condensed-detachment reading, but both mean the 42/36 headline
of these runs is not a number.

## Measurement 2 — is the bound what stops it? (`cd_bound_probe.sh`)

Runs the pre-pass alone, over the 37 `LCL*` problems of `casc-30/FNE`, at
production bounds and at bounds raised 60x on wall time and 20x on each
structural bound. Sequential, `--workers 1`, because the pre-pass is
single-threaded and its outcome does not depend on the worker count — which is
what makes the result comparable between the hosts this was run on.

`--time` tracks each arm's own budget. The harness sets `MRS_CD_ONLY=1`, so a
problem not refuted by the pre-pass stops before the ordinary portfolio can run
and cannot be mistaken for pre-pass coverage.

```bash
crates/mrs-bench/cd_bound_probe.sh --div fne --edition casc-30 --time 60 \
    --max-facts 100000 --max-inferences 2000000
```

### Production arm: what the campaign could not see

Of 37 problems:

| stop | count | meaning |
|---|---|---|
| `deadline` | 16 | cut off by the 1 s wall cap |
| `max_facts` | 8 | cut off by the 5,000-fact bound |
| `no_fragment` | 11 | input carries no detachment rule; declined without working |
| `facts_exhausted` | 2 | ran out of detachments — the method, not the bound |
| `refutation` | **0** | |

So 24 of 37 were cut off by a bound and only 2 were genuinely exhausted. That is
the campaign's "0 refutations" decomposed, and it is why the campaign could not
distinguish a weak bound from a weak method.

Two further readings worth keeping:

- **A third of the cluster does not engage the pre-pass at all.** 11 of 37 LCL
  problems carry no `is_a_theorem` detachment-rule clause. Any statement about
  "the LCL cluster" that does not separate these is averaging over problems the
  pre-pass never looks at.
- **`max_facts` is not a wall-clock bound.** Two problems hit the 5,000-fact cap
  in 353 ms and 651 ms, well inside the 1 s wall budget. The fact cap, not the
  wall clock, is the tightest production bound.

### Cross-check against the campaign

The probe is an independent measurement of the same quantity the campaign's raw
stderr implied, so the two should agree. Restricting to deadline-bound rows,
where `elapsed_ms` is the deadline and its delta is therefore the budget shift:

| | value |
|---|---|
| mean budget the probe says the pre-pass consumed | 678 ms |
| mean shift the campaign measured | −661 ms |
| correlation over 31 rows | r = −0.83 |

The magnitudes and the correlation agree, which does two things: it confirms the
"condensed" arms really did run with the pre-pass enabled at production bounds,
and it validates the budget-shift inference that was all the campaign data had.
Both are now recorded directly instead of inferred.

### Wide arm: 60 s, 100,000 facts, 2,000,000 inferences

Same 37 problems, 60x the wall budget and 20x each structural bound, sequential,
`--workers 1`, on a 2-physical-core / 16 GB laptop (`pve`, Core i3-5010U) — not
the 32-core Xeon the campaigns ran on. The pre-pass is single-threaded, so the
host does not affect the outcome; it only caps how wide the run could afford to
go, which is why the wide arm is 20x and not 200x.

| stop | prod arm | wide arm |
|---|---|---|
| `refutation` | **0** | **0** |
| `deadline` | 16 | 3 |
| `max_facts` | 8 | 10 |
| `max_inferences` | 0 | 9 |
| `facts_exhausted` | 2 | 2 |
| `no_fragment` | 11 | 11 |

Of the 26 problems the pre-pass engages: **zero refutations at either setting.**
The two arms agree problem for problem on `no_fragment` and on `facts_exhausted`,
and disagree only about *which* bound stopped the other 24.

### What 20x the bound actually bought

Nothing, and the way it bought nothing is the informative part. For example
`LCL062+1`:

| | facts derived | inferences | refutation |
|---|---|---|---|
| prod (1 s, 5 000 facts) | 4 359 | 35 736 | no — cut off at the deadline |
| wide (60 s, 100 000 facts) | 100 000 | 578 280 | no - cut off at the fact bound |

23x more intermediate theorems and 16x more resolution steps, and the goal is
still not closed. Across the wide arm the closure reaches between 15 404 and
100 000 derived facts and up to 2 000 002 inferences in 12–60 s without closing a
single goal.

The two problems that *do* exhaust, exhaust identically in both arms:
`LCL403+2` at 40 facts / 3 512 inferences in 25 ms, and `LCL982+1` at 2 facts /
10 inferences in under a millisecond. Those are complete closures with nothing
left to derive, and no bound can change them.

**So the bound is not why the pre-pass fails.** Going 20-60x larger on every bound
converted zero bound-stops into refutations, while the derived-fact count grew by
more than an order of magnitude without the goal ever closing. That is a closure
that does not converge on these goals, not one that is under-resourced.

### What is still not closed, stated plainly

21 of the 26 engaged problems are *still* cut off in the wide arm. So this
measurement does not prove that no bound can ever work, and the writeup should not
claim it. What it does establish is the direction: raising a bound has never once
produced a refutation, and the growth pattern — facts accumulating roughly
linearly in wall time with the goal never reached — does not point at a finite
bound that would. Each further doubling of the fact bound costs memory roughly
linearly too: 100 000 facts already needs most of an 8 GB budget, which is why the
wide arm is 20x and not 200x. The next informative step is a test of the
fragment's convergence, not of a bigger budget.

### A third of the cluster is out of scope anyway

11 of the 37 `LCL*` problems carry no `is_a_theorem` detachment-rule clause and
are declined in 0 ms — `LCL640+1.005`, `LCL642+1.010`, `LCL642+1.015`,
`LCL656+1.015`, `LCL660+1.015`, `LCL660+1.020`, `LCL670+1.010`, `LCL680+1.005`,
`LCL682+1.015`, `LCL682+1.020`, `LCL688+1.005`. The pre-pass's real addressable
set on `casc-30/FNE` is **26 problems**, not 37. Any statement about "the LCL
cluster" that does not separate these is averaging over problems the pre-pass
never reads.

Two of those 11 are solved by the *portfolio* inside the leftover budget
(`LCL642+1.010`, `LCL982+1`, both `szs_status=Theorem` with
`cd_stop!=refutation`). This is why the probe reads the `condensed_detachment=`
line rather than the SZS status: a `Theorem` with `stop!=refutation` is the
portfolio's work.

## Measurement 3 — Weight-guided engine and LCL-202 campaign (2026-11-27)

On 2026-11-27, the pre-pass was overhauled to address the architectural flaws
identified in Measurements 1 and 2:
1. **Given-Clause Priority Queue:** Replaced the unguided FIFO BFS with a dual
   queue given-clause loop (`AgeWeight(5)` ratio: 80% weight pops, 20% age pops),
   focusing search exclusively on small intermediate formulas.
2. **Shape Generalization:** Added support for Russell-Whitehead disjunctive
   implications $\text{or}(\neg X, Y)$ and inclusion rules ($\text{theorem}(X) \lor \neg\text{axiom}(X)$),
   activating the pre-pass on problems previously rejected with `shape=unmatched`
   or `stop=no_goals`.
3. **Symbol-Indexed Premise Pairing & Forward Subsumption:** Active facts are indexed
   by top connective to filter impossible unifications, and forward subsumption
   uses a weight-sorted symbol index with early termination.
4. **Minimal Proof DAGs:** A post-order DFS extracts strictly the derivation ancestors
   of the empty clause.

### Results on the Curated 202-Problem LCL Corpus (`lcl-202`)

Three archived runs were evaluated on the curated corpus using CASC 240 s wall clocks.
The baseline and new-engine runs were on `mtsdev01` (8 physical cores); the old-prototype
run was on a different host. These were separate, single runs, not randomized paired arms:

| Metric | Baseline (`main` @ `8341856`) | Old Prototype (`main` @ `8341856`) | New Engine (`bef271d`) | Delta |
|---|:---:|:---:|:---:|:---:|
| **Raw Solves** | 88 / 202 | 88 / 202 | **90 / 202** | **+2** |
| — FEQ | 25 / 91 | 24 / 91 | 25 / 91 | ±0 |
| — FNE | 63 / 111 | 64 / 111 | **65 / 111** | **+2** |
| **Strict `VerifiedGood`** | 82 / 88 | 82 / 88 | **84 / 90** | **+2** |
| — FEQ Certified | 25 / 25 | 24 / 24 | 25 / 25 | ±0 |
| — FNE Certified | 57 / 63 | 58 / 64 | **59 / 65** | **+2** |
| **`VerifiedBad`** | 0 | 0 | 0 | 0 |
| **`Unknown`** | 6 | 6 | 6 | 0 |

- **Observed solve-set difference:** The candidate run refuted two problems the baseline run did not:
  - `LCL381-1`: Refutation in 1.71 s (`VerifiedGood`, 68 proof DAG nodes).
  - `LCL384-1`: Refutation in 1.12 s (`VerifiedGood`, 44 proof DAG nodes).
- **Observed timing difference:** `LCL097-1` took **116.78 s** in the baseline run
  (21.6 GB RAM, 392,440 clauses) and **0.275 s** in the candidate run (30 MB RAM,
  17 proof nodes). This is not a controlled source-level speedup measurement.
- **Audit Verification:** All 90 refutations were re-audited by `audit_casc_proofs` with
   `checks=[strict]` against a materialized TPTP v10.0.0 source set; 84 are `VerifiedGood`,
   0 are `VerifiedBad`, and 6 are `Unknown` on CNF definition-body matching. The producer's
   copied problem tree is unavailable and has no recorded digest; see the full report for
   the audit identity and corpus caveats.
All three run manifests mark the producer tree dirty. The new-engine run used a binary with
SHA-256 `68d23d3a521524f4987a30b48ba46e704054b195f5c8e51ed78c8be2c4f8c8b1` and reported
81,897 MB effective memory against the 128-GiB allowance. See the full report for its
provenance and caveats.

Full details are documented in [LCL-202 campaign report](../reports/benchmarks/lcl-202-condensed-detachment-2026-11-27.md).

## Measurement 4 — FNE cluster recount, dead pre-pass gate, paired screens (2026-12-13)

Routing recount (`--pre-phase-only`, casc-30 FNE, current main) reproduces the
December telemetry exactly: 26 `compact-condensed-detachment`, 67
`fne-resolution`, 4 `epr-refutation`, 3 `far-goal`. The 37 LCL problems split
26 compact + 11 relational (`LCL640+1.005` … `LCL688+1.005`, the same 11
`no_fragment` problems as Measurement 2 — a direct quantified `r1`/`p1`
encoding the CD recognition correctly declines; they are not a missed CD
shape).

**The pre-pass did not engage at all under the default configuration.** The CD
block in `run_schedule` was gated on `candidate_receiver.is_none()`, a
leftover from the asynchronous-certification coordinator's introduction
(`e74a58b`); the later combinator pre-pass (`adad2aa`) adopted the
receiver-aware submit pattern but CD was never migrated. Since strict
self-check became the default (`ed2000e`), every routed compact problem
silently skipped the pre-pass: verified directly, `MRS_CONDENSED_DETACHMENT=1`
on `LCL062+1` prints no `condensed_detachment=` line under the default
self-check and prints `shape=matched stop=deadline facts=16144` with
`--no-self-check`. The December active-route campaigns therefore measured
the s16 specialist worker only. Fixed by making CD receiver-aware like the
combinator/InstGen pre-passes (submit the candidate; continue the portfolio
unless the coordinator stops the schedule), with a regression test
(`condensed_detachment_submits_through_candidate_receiver`). The probe
harness now passes `--no-self-check` explicitly, since under the coordinator
a CD refutation is a racing candidate whose attribution is admission-timing
dependent (proof strictness is still checked by `mrs-proover --strict`).

Re-probing the 26 compact problems at production bounds (3 s / 20,000 facts /
500,000 inferences, CD-only) with the current engine: **0 refutations** —
23 `deadline`, 2 `max_facts` (`LCL109+1`, `LCL876+1`), 1 `facts_exhausted`
(`LCL982+1`, 2 facts). A wide arm (20 s / 100,000 facts / 2,000,000
inferences) on six representatives refuted only `LCL368+1` (16.9 s, 65,395
facts, `VerifiedGood`); the other five were still deadline-bound at
43,000–82,000 facts. So on this cluster the limiter at production bounds is
closure convergence (the goal is not reached as facts accumulate roughly
linearly), not engagement — the same direction as Measurement 2, now with
the weight-guided engine. Raising the production budget to close `LCL368+1`
would need ~17 s and ~66k facts for a problem the portfolio already solves
at CASC limits, so no budget change is justified by this measurement.

**Paired validation attempts (screening evidence only).** `mrs-tools
paired-campaign` (forced 8 workers / CASC times) on a filtered 4-problem
compact corpus was invalid on this 4-core/15 GB host: every arm died at
~7.2 GB peak (`SIGKILL` cause-unconfirmed) or timed out, zero certified
outcomes in either arm. Manual randomized paired screens with frozen
baseline/candidate binaries (pre-/post-fix, the only code delta being the
receiver gate), 4 workers, `MRS_MAX_MEMORY_MB=6000`: at 45 s, six compact
representatives × 2 pairs all `Timeout` in both arms (CD stop lines present
in candidate arms, absent in baseline — engagement confirmed, outcomes
identical); at 180 s on `LCL368+1/+2` (both solved by the portfolio in the
December 8-core campaigns) all runs hit the memory cap (`ResourceOut` at
82–99 s) in both arms. Pair deltas 0/+0 with no flips, but no arm solved
anything, so the screens are **no-signal for portfolio outcomes** on this
host: they establish engagement and the absence of an observable regression
at these budgets, not a certified delta. The rule therefore stays an
uncalibrated prior; calibration requires the 8-core randomized paired
campaign on a host that can reproduce the December solves.

<a id="conclusion"></a>

## Conclusion

The LCL-202 run satisfies the earlier criterion for algorithmic viability: it produced
strictly verified refutations. Later active full-division observations retained the
matched compact cases and added refutations, so the narrow structural route is now part
of the default pre-phase router. These were single observations from dirty trees, not
paired promotion evidence; set `MRS_PREPHASE=0` to restore static routing for an A/B.
The global `MRS_CONDENSED_DETACHMENT=1` override remains available for other inputs. The
proof-backed lemma handoff is also disabled by default (`MRS_CD_LEMMA_COUNT=0`); the
2026-11-30 targeted `LCL002-1` run with 25 lemmas timed out without a proof. Use a positive
count only for an explicitly measured experiment. See the follow-up in
[rating-zero-misses](rating-zero-misses.md#follow-up-the-handoff-screen-and-lcl002-1).
Consider broader activation only after clean, paired measurements on the intended target
corpus and canonical hardware.

## Smoke check

```bash
nix develop -c cargo run -- problems/cd-prototype-smoke.p
MRS_CONDENSED_DETACHMENT=1 nix develop -c cargo run -- problems/cd-prototype-smoke.p
```

The force-enabled run emits the `condensed_detachment=ran ... stop=refutation`
line and the proof verifies under `mrs-proover --strict`.

Unit tests run generated proofs through the independent `mrs-proof-kernel`, and
`reports_why_it_stopped_so_a_null_result_is_readable` pins the stop reasons this
writeup reads off — `no_fragment`, `no_goals`, `facts_exhausted` and `max_facts`
on the same fragment, so a widened run cannot confuse a cut-off closure with an
exhausted one. Any wider benchmark should also use the linked problem source and
strict proof checking; a parseable TSTP string or successful pre-pass return
alone is not a proof-validation result.

## How to run this again

`casc.sh` now records every `MRS_*` variable in `run_meta.json` under
`prover_env`. That gap is what made the 2026-10-01 pair unreadable: both arms
shared a commit and a binary sha, and the only evidence of the on/off state was a
one-second shift in `elapsed_ms` that had to be recovered from raw stderr by
hand. A new arm should never need that.
