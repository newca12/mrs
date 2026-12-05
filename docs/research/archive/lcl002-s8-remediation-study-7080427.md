> Archived study-log snapshot from `origin/fix/lcl002-s8-remediation` at
> `7080427`, preserved for provenance. Read the current challenge brief and
> `../lcl002-s8-experiments.md` for later qualifications and experiments.

# LCL002-1: experiments, E ablations, and the selector gap

> Status: diagnostic research log, December 2026. Nothing here is adopted into
> a shipped schedule. No MRS configuration tried has solved `LCL002-1`: not
> within 10 minutes on the local host, and not within one hour on the remote
> 128 GB host (single runs). Vampire and E both solve it. The December 2026 E
> ablations isolate literal selection as the decisive difference; the
> implementation plan is in
> [`lcl002-maxlcomplex-plan.md`](lcl002-maxlcomplex-plan.md).

## Summary

- **Reference provers solve it quickly.** E solves it in about 2 s wall clock
  with `--auto-schedule`. Vampire in CASC mode solves it in 1–41 s depending on
  the host and on which portfolio process wins.
- **The proof is long.** E's derivation has 132 steps, and every one of them is
  an ancestor of the empty clause. MRS's search has to generate and select about
  130 specific clauses.
- **The configuration changes tried do not solve it.** Precedence, AVATAR,
  literal selection, selection strategies, subsumption, LRS, and the
  throughput fixes were all tried; none solved it.
- **The inference engine is not the blocker.** Given the two parents of E's
  step `c_0_26`, MRS derives it in 2 ms. The chain's first step also matches
  MRS's own condensed-detachment output.
- **E's literal selection is decisive.** With the same weight function, no
  selection and `SelectComplex` are `ResourceOut`; `SelectMaxLComplex` refutes
  in about 1.2 s. Weight tuning and `split_clauses=0` do not flip the result.
- **MRS has no equivalent selector.** `AllNegative` selects every negative
  literal; `MaxNegative` selects the heaviest negative by symbol count, even
  when it is not maximal under the term ordering. Neither computes ordering
  maximality.
- **The FNE override hides the difference.** `run_schedule` rewrites
  `AllNegative` to `MaxNegative` on equality-free problems unless
  `MRS_NO_SINGLE_NEG` is set, so the default runs are not the configuration the
  selector comparison needs.
- **The E-like MRS strategies are s1 and s11, not s8.** Base s8 is
  `LPO + GoalDirected(10)`, not a KBO weight strategy. The 60 s comparisons
  below use s1 (`AgeWeight(3) + KBO`) and s11 (`ConjSymbolBoost + KBO`).
- **The break is in selection.** In the weight-ordered search, `c_0_23`
  (weight 22) is generated but never selected, even in one hour with LRS off.
  LRS pruning is not the cause.
- **FIFO selection reaches further along the chain.** In 600 s it selects
  `c_0_23` and `c_0_26`, but the chain still breaks at `c_0_22`, whose parent
  `c_0_18` was generated but not yet selected.
- **Retention is a co-equal blocker.** `clause_store` and `proof_arena` are
  append-only. A 60 s run can retain millions of terms and tens of thousands of
  proof clauses, so the local 5.2 GB budget stops near 1,500 processed clauses,
  well before E's 4,952–8,877 solve point.
- **Throughput falls over a run.** About 15 processed clauses per second in the
  first minute, about 1.4 per second after an hour. Memory grows to about 25 GB
  on the remote host.

## Question and target

`LCL002-1` (`AN-CAMeredith => AN-1`, `Status : Unsatisfiable`, 3 clauses,
rating 0.00 in TPTP v9.3.0) is one of the rating-0 misses that MRS does not
prove. The question is whether MRS can reach the proof by changing its search,
and if not, where the gap lies.

The target is base strategy **s8**: `LPO` ordering, `GoalDirected(10)`
selection, `GoalBoost` precedence, `ConjectureBonus` weights, AVATAR on, run
with `--strategy 8 --workers 1`.

**Literal selection.** For a problem with no equality, `run_schedule`
rewrites every `AllNegative` in a strategy to `MaxNegative` (`apply_max_neg`
in `crates/mrs-search/src/strategy.rs`). So the default s8 on this problem runs
`MaxNegative`. Earlier text in this note said `AllNegative`, which was wrong.

**Goal distance.** Every generated clause has goal distance 1 on this problem,
so goal-directed selection reduces to weight ordering.

## Hosts, budgets, and memory safety

- **Local:** earlier runs in this note used a 16 GB, 4-logical-CPU
  configuration. The December 2026 host reports 12 logical CPUs and 7.9 GB
  total RAM, which gives a 5,192 MB adaptive solver budget. Treat 5.2 GB as
  the current ceiling; the earlier runs above were made on the larger
  configuration.
- **Remote (`teenf9901`):** 16 physical cores, 128 GB RAM, watchdog budget
  97,867 MB. Used for CD-only runs, the Vampire reproduction, and the one-hour
  runs below. It was not resolvable from the December 2026 environment.
- **Local memory controls:** the solver's resident-memory watchdog
  (`MRS_MAX_MEMORY_MB`) plus a shell `ulimit -v` backstop.
- **Watchdog overshoot.** The watchdog samples between given clauses and can
  overshoot its ceiling. One AVATAR-off run reached a 15.7 GB peak under an 11 GB
  watchdog.
- **Address-space aborts.** One-hour local runs aborted with
  `memory allocation of 2684354560 bytes failed` under caps of 13 GB and 14.5 GB,
  at about 530k generated clauses. The resident-memory watchdog did not fire
  before the abort. A 2.5 GB single allocation is the failing request in both
  cases.
- **Other processes.** `rust-analyzer` started by the editor used about 6.6 GB
  and was stopped twice at the operator's request. Anything above about 9 GB
  for the solver has to run with that process stopped.
- **Stdin.** A background run launched without `< /dev/null` was stopped at
  search start. Always redirect stdin.

## Reference provers

| Run | Result |
|---|---|
| Vampire default single process, 60 s, local | Timeout (saturation) |
| Vampire `--mode casc --cores 7 -t 300`, TSTP solution file (`5.0.1`, StarExec E5-2620 v4) | Unsatisfiable, 13.02 s |
| Same CASC command, remote, build `cb4838130` | Refutation, 1.3 s |
| Same CASC command, local, 3 cores | Refutation, 39 s wall |
| `crates/mrs-bench/systems/vampire/invoke.sh` (CASC, 7 cores), local, 300 s | Unsatisfiable, 41.3 s wall |
| `crates/mrs-bench/systems/eprover/invoke.sh` (`--auto-schedule`), local, 300 s | Unsatisfiable, about 2.0 s wall |

The winning Vampire process changes between runs, because the portfolio races.
Winners seen: `lrs-1011_8_to=lpo:...:sp=unary_frequency:spb=goal:...:av=off`
(remote), and `lrs+10_4_sil=128000:...:gtgl=4:fgj=on:bd=preordered:gtg=exists_sym`
(local). The second one used 7.7 s of its own CPU and 12,234M instructions.

Statistics for the local winner (`--statistics full`):

| Measure | Count |
|---|---|
| Given clauses activated | 2,770 |
| Passive clauses | 24,950 |
| Resolution inferences generated | 303,741 |
| Forward subsumptions | 282,085 |
| AVATAR split clauses | 6,614 |
| SAT solver clauses | 12,161 |

Vampire's activation rate was about 550 per second and its generation rate
about 60k per second. Its proof has 191 formulas and 101 first-order
resolution steps, and it uses AVATAR splitting. E's proof uses no splitting; it
has 132 steps, 129 of them inferences (`spm` and `rw`).

## E 3.2.5 ablations (December 2026)

Reference binary:
`/nix/store/fa2fqixnh9n3xfis0ip2x8a4ghqryz65-eprover-3.2/bin/eprover`.
Source: `/tmp/opencode/eprover-src`. Input:
`/tmp/opencode/LCL002-1-original.p`, the true three-clause problem. The earlier
`/tmp/opencode/lcl-reference.lfnAqR/LCL002-1.p` is a 135-clause
lemma-augmented copy, so a fast run on it does not measure the search.

The winning E schedule entry is `G----_0019_C18_F1_PI_SE_CS_SP_S0Y`:

- search: `ConjectureGeneralSymbolWeight(ConstPrio,1,1,1,3,3,3,0,1,1,1)`,
  `prefer_initial_clauses=true`, `SelectMaxLComplexAvoidPosPred`
- preprocessing: the C18 expansion; `split_clauses=0`.

The ablations separate the weight function from the selector. `-x Weight` is
`weight21_ugg = Clauseweight(PreferUnitGroundGoals,2,1,1)` from E's
`DefaultWeightFunctions`, not plain `Clauseweight(ConstPrio,1,1,1)`.

| Weight function | Selection | Result | Processed | Generated |
|---|---|---|---|---|
| `-x Weight` | none | ResourceOut | — | — |
| `-x Weight` | `SelectMaxLComplex` | Unsatisfiable | 8,877 | 227,701 |
| `-x Weight --split-clauses=0` | none | ResourceOut | — | — |
| `-x Weight --split-clauses=0` | `SelectMaxLComplex` | Unsatisfiable | — | — |
| `Clauseweight(ConstPrio,1,1,1)` | none | ResourceOut | — | — |
| `Clauseweight(ConstPrio,1,1,1)` | `SelectMaxLComplex` | Unsatisfiable | 4,952 | 102,379 |
| `Clauseweight(ConstPrio,3,0,1)` | `SelectMaxLComplex` | Unsatisfiable | 5,061 | 125,964 |
| C18 `ConjectureGeneralSymbolWeight(...)` | `SelectMaxLComplexAvoidPosPred` | Unsatisfiable | 8,687 | 343,403 |
| `-x Weight` | `NoSelection` | ResourceOut | — | — |
| `-x Weight` | `SelectComplex` | ResourceOut | — | — |

Notes:

- **Selection alone flips the result.** Weight tuning, `split_clauses=0`, and
  the C18 expansion do not. Both `SelectMaxLComplex` and
  `SelectMaxLComplexAvoidPosPred` work, so the `AvoidPosPred` refinement is not
  required for this problem.
- **The selector changes the generated set.** The three weight functions need
  different numbers of processed clauses, but all refute once the selector is
  present. It is not merely a different choice from the same queue.
- **`SelectComplex` is not the rule.** It selects a non-maximal negative
  literal, and `NoSelection` leaves the search unrestricted; both fail. The
  useful rule is specifically "select a maximal negative literal".

## What E's `SelectMaxLComplex` actually does

Source: `HEURISTICS/che_litselection.c`. `SelectMaxLComplex` first calls
`ClauseCondMarkMaximalTerms`, then counts the maximal literals.

1. If the clause has **at most one** maximal literal, select nothing.
   Ordered resolution/superposition then works on the maximal literal.
2. If it has **more than one** maximal literal and **at least one maximal
   negative** literal, select one maximal negative:
   - first a maximal negative literal with both sides free variables
     (`X != Y`);
   - otherwise the ground maximal negative with the largest
     `100*diff + weight`;
   - otherwise any maximal negative with the largest `100*diff + weight`.
   For predicate literals `diff` is constant, so this is the **heaviest
   maximal negative**.
3. If it has more than one maximal literal and **all maximal literals are
   positive**, fall back to `SelectLComplex`: select a negative literal,
   preferring a pure-variable negative, then a ground negative with the
   largest diff, then the largest-diff negative. If the clause has no negative
   literal, select nothing.

The `lit_no <= 1` and "no negative" cases are not "no inference" in E:
ordered inferences still run on the maximal literals. MRS represents selection
as an eligibility list, so the port must return the maximal literal set in
those cases, not an empty list.

`SelectMaxLComplexAvoidPosPred` starts from the same rule and prefers a
selected literal that does not share its predicate symbol with a positive
literal. It is a refinement, not the core behavior.

## MRS selector gap

`LiteralSelection` has four variants, none of which computes ordering
maximality:

| Variant | Behavior |
|---|---|
| `All` | every literal eligible |
| `AllNegative` | every negative literal eligible (all literals if none) |
| `MaxNegative` | the single heaviest negative by symbol count |
| `MaxNegativeOrMaxPositive` | the heaviest negative; if none, all heaviest positives |

`restrict_to_maximal_id` is not a replacement. It only restricts clauses that
have no negative literal and no equality; for everything else it returns the
base selection unchanged. It computes the full maximal set, whereas
`SelectMaxLComplex` needs to choose one maximal negative in a mixed clause.

On an equality-free (FNE) problem, `run_schedule` rewrites `AllNegative` to
`MaxNegative` unless `MRS_NO_SINGLE_NEG` is set (`apply_max_neg` in
`crates/mrs-search/src/strategy.rs`). So a default run is never the
`AllNegative` configuration the selector comparison needs.

## MRS baseline

- **Strategy scan, 60 s, one worker, base strategies 1–15 (casc):** every
  strategy timed out.
- **s1 with and without LRS, 60 s:** LRS on processed 668 clauses, LRS off 746.
  Both timed out.
- **s8, default, 60 s:** about 850–920 clauses processed, about 100k generated.
- **s8, default, 240 s:** 1,642 processed, 261,150 generated, 248,193 discarded
  by LRS. Timeout.
- **s8, LRS off, 240 s:** 1,519 processed, 208,891 generated, passive queue
  205,003, peak 5,391 MB. Timeout.
- **s8, default, 600 s:** 2,390 processed, 479,877 generated, peak 9,391 MB.
  Timeout.

Turning LRS off does not help this strategy. LRS discards most generated
clauses, but the proof is not among the ones it keeps.

## Correction: the E-like MRS strategies are s1 and s11

Base strategy s8 is `LPO + GoalDirected(10) + GoalBoost + ConjectureBonus +
AVATAR`, not a KBO weight strategy. On this problem every generated clause has
goal distance 1, so goal-directed selection reduces to weight ordering, but the
term ordering is still LPO. E's winning configuration is KBO6. The comparable
MRS strategies are:

- **s1:** `AgeWeight(3) + AllNegative + KBO`
- **s11:** `ConjSymbolBoost + AgeWeight(6) + AllNegative + KBO`

Sixty-second runs, one worker, `MRS_EPR_GROUND=0`, true input
(`/tmp/opencode/LCL002-1-original.p`). "default" means the FNE override has
rewritten `AllNegative` to `MaxNegative`; "allneg" sets
`MRS_NO_SINGLE_NEG=1`.

| Strategy / selection | Processed | Generated | Peak memory | Outcome |
|---|---|---|---|---|
| s1 default | 954 | 96,219 | 2,319 MB | Timeout |
| s1 allneg | 1,728 | 96,032 | 4,367 MB | Timeout |
| s11 default | 998 | 98,851 | 3,343 MB | Timeout |
| s11 allneg | 1,442 | 72,755 | 6,415 MB | Timeout |
| s1 `queue:weight=1` allneg | 1,181 | 43,143 | 4,367 MB | Timeout |
| s1 `queue:weight=1` MaxNegative | 1,044 | 94,501 | 2,319 MB | Timeout |
| s1 FIFO allneg | 2,024 | 101,395 | 1,359 MB | Timeout |

None solved. `AllNegative` roughly doubles processed clauses at 60 s but also
increases retained memory; `MaxNegative` is cheaper. FIFO processes the most
clauses and uses the least memory, consistent with the earlier finding that it
reaches further along the chain.

## Throughput

### Profile

`perf` on a symbolised release build, s8, 30 s:

| Cost centre | Share |
|---|---|
| `subsumption::pattern_clause` | 12.2% |
| `apply_subst_flat_id` | 11.3% |
| Clock reads (`clock_gettime`, `Timespec::now`) | about 22% |
| `IdSubstitution::bind` | 5.4% |
| `SmallVec<TermId>` clone | 4.9% |
| Matcher core (`match_*`, `apply_subst_chain_id`) | about 11% |
| Search loop | about 4% |

Subsumption and its helpers account for about 60% of samples. The profile
attributes time to partly inlined functions, so self-time shares overstate what
is removable. The changes below tested that directly.

### Changes

- **Committed: subsumption pattern cache (`2f6127c`).** Renamed clause copies
  are cached per bank, keyed by clause id and renaming offset, with the source
  literals stored so a rewritten clause cannot reuse a stale copy. `s1`,
  `LCL002-1`, 30 s: processed 590 → 797 (+35%). Verdicts on a 16-problem
  FNE/UEQ/FEQ sample at 10 s are unchanged.
- **Reverted: clock reads removed from the substitution recursion.** 60 s, s8:
  processed 918 → 972, inside run-to-run noise. Paired fixed-work
  (`mrs_tools fixed-work-compare`, 1000 processed, 3 repetitions): elapsed
  ratios 1.030, 0.918, 1.036. No gain.
- **Upper bound: source-literal check removed from the pattern cache.** Paired
  fixed-work ratios 0.993, 1.009, 1.012. No gain. The 12% attributed to
  `pattern_clause` is not avoidable at that point in the code.

### Where the matcher work goes

Counters, s8, 60 s, one worker (temporary, reverted):

| Counter | Total | Per processed given clause |
|---|---|---|
| `subsumes` calls | 22,496,885 | about 24,600 |
| Subsumption-resolution (SR) calls | 23,335,311 | about 25,500 |
| Given-clause forward SR candidates | 87,383 | about 96 |
| Given-clause backward candidates | 150,276 | about 164 |
| Generated-clause SR candidates | 32,966,173 | about 36,000 (about 300 per generated clause) |

The generated-clause SR path does almost all the matcher work. **Its success
rate is tiny:** 23,460,341 SR calls gave 9 successes.

Removing that scan (temporary build, `/tmp/opencode/mrs-no-gen-sr`): 60 s
processed 911 → 1,040 (+14%), generated 109.6k → 138.5k (+26%). The paired
fixed-work tool refused the comparison, because the arms follow different
trajectories. 240 s: 1,878 processed, 327,012 generated, peak 7,343 MB,
timeout. 600 s: crashed on a 2.5 GB allocation under a 14 GB address-space cap.

## Configuration experiments

These are diagnostic environment variables read only by `--strategy N`
(`apply_experiment_overrides` in `crates/mrs-search/src/strategy/named.rs`).

### Precedence (`MRS_EXP_PRECEDENCE`)

`UnaryFreq` (unary symbols greatest, then frequency) and `UnaryFreqLow` (unary
least). Both were tested because Vampire's documentation does not say which end
is greater.

- 60 s: 730 and 729 processed, both timeouts.
- 600 s: `unary_freq` 2,309, `unary_freq_low` 2,321 processed, both timeouts.

The problem has no equality (`0 equ`), so the term ordering has nothing to
orient. The precedence change cannot affect this search, which the flat
counters confirm.

### AVATAR (`MRS_EXP_AVATAR=0`)

- 60 s: 1,393 processed, timeout. Clause count rose by about half.
- 600 s: ResourceOut at 318 s with 2,524 processed. Peak 15,752 MB, far above
  the 11 GB watchdog.

### Literal selection (`MRS_EXP_LITERAL_SELECTION`)

| Selection | 60 s processed | 600 s processed | Outcome |
|---|---|---|---|
| `max_neg` (same as default) | 853 | 2,336 | Timeout |
| `max_neg_or_max_pos` | 857 | 2,345 | Timeout |
| `all` | 669 | 2,422 | Timeout (peak 11.5 GB) |

### Selection (`MRS_EXP_SELECTION`)

| Selection | 60 s processed | 600 s processed | Outcome |
|---|---|---|---|
| `smallest` | 1,175 | 2,220 | Timeout (240 s: 1,736) |
| `age:3` | 974 | 2,835 | Timeout (peak 14.1 GB) |
| `age:5` | 947 | 2,707 | Timeout |
| `goal:3` | 979 | 2,865 | Timeout (peak 14.1 GB) |
| `goal:30` | 813 | 1,914 | Timeout (peak 13.1 GB) |
| `fifo` (local, 600 s) | 5,713 | 5,713 (160k generated) | Timeout, but selects `c_0_23` and `c_0_26` |

`smallest` had the lowest generated-to-processed ratio at 60 s (about 49,
against about 120 for the default), but that did not lead to a proof.

### Grid at 600 s (one worker, `MRS_MAX_MEMORY_MB=11000`)

| Configuration | Processed | Peak memory | Outcome |
|---|---|---|---|
| s8 default | 2,390 | 9.4 GB | Timeout |
| AVATAR off | 2,524 | 15.7 GB | ResourceOut at 318 s |
| `unary_freq` | 2,309 | 9.4 GB | Timeout |
| `unary_freq_low` | 2,321 | 9.4 GB | Timeout |
| `max_neg` | 2,336 | 9.4 GB | Timeout |
| `max_neg_or_max_pos` | 2,345 | 9.4 GB | Timeout |
| `all` | 2,422 | 11.5 GB | Timeout |
| `smallest` | 2,220 | 11.5 GB | Timeout |
| `age:5` | 2,707 | 9.4 GB | Timeout |
| `goal:30` | 1,914 | 13.1 GB | Timeout |
| `age:3` (rerun, 14 GB cap) | 2,835 | 14.1 GB | Timeout |
| `goal:3` (rerun, 14 GB cap) | 2,865 | 14.1 GB | Timeout |
| No-scan build | — | — | Crashed on a 2.5 GB allocation |

No configuration refuted `LCL002-1` at 600 s. The closest processed counts,
about 2,700–2,900, are close to Vampire's winning count of 2,770, but MRS does
not reach the proof with them.

## Subsumption

- **Corrected experiment.** `MRS_EXP_NO_SUBSUMPTION` (temporary) now removes
  only non-variant subsumption and subsumption resolution, and keeps the variant
  check that detects duplicates.
- **Earlier result was invalid.** The first version returned "no" for every
  subsumption check, including the variant check. The search then re-derived
  the same clauses: 339k queue pushes but only 2,418 distinct clauses. The
  240 s run that suggested subsumption was not the blocker is therefore void.
- **Corrected 600 s run.** 1,746 processed, 438k generated, 166,620 distinct,
  peak 10.5 GB, timeout. Fewer chain clauses are generated (56 of 132), so
  subsumption helps search efficiency. Removing it does not expose the proof.

## Engine and chain analysis

### What we compare

- **E's derivation** (`/tmp/opencode/lcl-reference.lfnAqR/LCL002-1.s`):
  132 clauses `c_0_3`…`c_0_134`, each with its parents.
- **Generated dump** (`MRS_DUMP_GENERATED`): one line per clause pushed to the
  queue, `weight\tgoal\tid\tclause`.
- **Given dump** (`MRS_DUMP_GIVEN`): one line per clause selected as the given
  clause, `id\tclause`.
- **Normaliser:** renames variables and sorts literals, so clauses compare up to
  renaming. Tools: `chainmatch` (coverage and first break), `prio` (offline
  priority ranks), `ancestry` (ancestors of `c_0_134` and their status). These
  live in `/tmp/opencode/` and are not in the repository.

### Engine check

`/tmp/opencode/pair26.p` gives E's parents of `c_0_26` (`c_0_6`, `c_0_23`) as
axioms, with `~c_0_26` as the conjecture. MRS refutes it in 2 ms with 3 clauses
processed, and E refutes it too. The engine derives `c_0_26` correctly.

The chain's first step `c_0_6` matches MRS's own condensed-detachment output
exactly, modulo renaming.

### Coverage

| Run | Dump lines | Distinct clauses | E clauses present | First break |
|---|---|---|---|---|
| s8, 600 s, default | 413,276–419,889 | 256,152–258,407 | 68–69 of 132 | `c_0_26` = spm(`c_0_6`, `c_0_23`) |
| s8, 600 s, non-variant subsumption off | 438,383 | 166,620 | 56 of 132 | `c_0_27` = spm(`c_0_4`, `c_0_24`) |
| s8, 1 h, LRS on (remote) | 1,275,205 | 540,272 | 80 of 132 | `c_0_26` |
| s8, 1 h, LRS off (remote) | 1,545,084 | 476,855 | 63 of 132 | `c_0_26` |
| s8, 600 s, FIFO selection (local) | 160,111 | 138,901 | 29 of 132 | `c_0_22` = spm(`c_0_6`, `c_0_18`) |

Counts differ by a few clauses between tools, because some tools count
input-derived copies and others don't.

### Selection

- **Weight-ordered runs never select `c_0_23`.** Local 600 s: `c_0_6` is selected,
  `c_0_23` is not. Remote 1 h with LRS on: 4,940 distinct given clauses,
  `c_0_23` absent. Remote 1 h with LRS off: 4,138 distinct, `c_0_23` absent.
  So LRS pruning is not the cause.
- **Weight frontier.** `c_0_23` has weight 22 and goal distance 1. About 46k
  generated clauses have weight 22 or less, and the 600 s run selected about
  6,450 clauses, with a median selected weight of 16. The frontier had not
  reached 22.
- **FIFO selection** (`MRS_EXP_SELECTION=fifo`, local 600 s): 5,713 processed,
  160k generated, peak 7.3 GB. `c_0_23` and `c_0_26` are both selected. The
  first missing ancestor is `c_0_22` = spm(`c_0_6`, `c_0_18`). `c_0_18` was
  generated but not yet selected.

### Offline priority ranks

On the 476,855 distinct clauses of the one-hour no-LRS dump, with `c_0_23`'s
rank and how many of E's chain clauses fall in the top 1,000:

| Priority | `c_0_23` rank | Chain clauses in top 1,000 |
|---|---|---|
| Current weight | 30,558 | 20 |
| Generation order (FIFO) | 7,276 | 31 |
| Symbol occurrences | 30,558 | 20 |
| Literals, then symbols | 30,140 | 17 |
| Term depth, then symbols | 91,420 | 20 |
| Goal distance, then weight | 30,558 | 20 |

The generation-order ranking is biased, because the dump was produced by a
weight-ordered search. The FIFO run above is the direct test.

### Ancestry

All 132 E clauses are ancestors of the empty clause `c_0_134`. The first
ancestors missing from each run:

- **FIFO, 600 s:** `c_0_22` (spm(`c_0_6`, `c_0_18`)), then `c_0_25`, `c_0_27`,
  `c_0_28`, and onward. 27 ancestors generated.
- **Weight, LRS on, 1 h:** `c_0_26`, `c_0_27`, `c_0_28`, and onward. 78
  generated.
- **Weight, LRS off, 1 h:** `c_0_26`, `c_0_27`, `c_0_28`, and onward. 61
  generated.

### Throughput and memory on the remote host

| Run | Processed | Generated | Passive at end | Peak memory | Outcome |
|---|---|---|---|---|---|
| 1 h, LRS on (first, no dumps) | 4,965 | 1,303,733 | 22,500 | 25,407 MB | Timeout |
| 1 h, LRS on (with dumps) | 4,867 | 1,274,232 | 30,772 | 25,407 MB | Timeout |
| 1 h, LRS off (with dumps) | 6,180 | 1,544,606 | 1,525,812 | 25,407 MB | Timeout |

The three peaks are identical, which may be coincidental; I haven't checked
the reporting. LRS discarded 1.26M of the generated clauses in the first run.

## Local FIFO runs (December 2026, after the remote was unavailable)

All on the local host (16 GB, 4 cores), s8, one worker, `MRS_EXP_SELECTION=fifo`,
with both dumps. The solver's resident-memory watchdog did not hold.

| Run | Processed | Generated | Peak memory | `c_0_18` | `c_0_22` | Outcome |
|---|---|---|---|---|---|---|
| FIFO, 600 s, subsumption on | 5,713 | 160k | 7.3 GB | generated, not selected | not generated | Timeout |
| FIFO, 30 min, subsumption on, 9 GB watchdog | 9,440 | 329k | 13.0 GB | selected (weight 20) | not generated | Timeout |
| FIFO, 600 s, non-variant subsumption off | 2,954 | 161k | 7.3 GB | not generated | not generated | Timeout |

- **Watchdog overshoot.** The 30-minute run was capped at 9 GB and peaked at
  13 GB. Watchdog limits are not reliable for runs this size on this host.
- **Trajectory dependence.** With subsumption off, FIFO processes about half as
  many clauses and never generates `c_0_18`, so that run cannot show whether
  subsumption drops `c_0_22`. The subsumption question is open.
- **Selection order (30-minute run).** `c_0_6` is selected at line 3 of the
  given dump and `c_0_18` at line 17,301. So `c_0_6` was processed before
  `c_0_18`, and the pair should have been inferred then.
- **Engine check on the pair.** Given the two parents as axioms
  (`/tmp/opencode/pair22.p`), MRS derives `c_0_22` in 1 ms (3 clauses processed),
  and E derives it too.
- **Subsumption explains the missing conclusion.** The 30-minute generated set
  contains a unit clause that subsumes `c_0_22`:
  `is_a_theorem(or(not(or(not(X58),X55)),or(or(not(X56),X52),or(or(X45,X56),X55))))`.
  It matches `c_0_22` with `X58 = or(not X1, X2)`, `X55 = X3`, `X56 = X4`,
  `X52 = X5`, `X45 = X6`. So forward subsumption drops `c_0_22`.
- **The subsuming clause is never selected.** It was generated but never
  selected in 30 minutes, the same pattern as `c_0_23` under weight ordering.
  The one-hour weight-ordered run with LRS off did generate and select
  `c_0_22` itself (weight 20), so the subsumption is specific to FIFO's
  trajectory.
  The chain analysis reads "missing" here as "subsumed by an unselected
  general clause", not as "never derived".
- **What remains open.** Whether a proof exists that uses the general clause in
  place of `c_0_22`, and whether selecting it would complete the chain. The
  tools can't answer that; it needs a run that selects the general clause.

## Mixed queues (December 2026)

MRS's `queue:` selection mixes queues by frequency, so `queue:weight=2,age=1`
picks by weight two times in three and by age one time in three. These runs
use the local working-tree binary, s8, one worker, 600 s, with both dumps.

| Selection | Processed | Generated | Peak memory | Selected | Chain break | Subsumers of break |
|---|---|---|---|---|---|---|
| `queue:weight=2,age=1` | 2,521 | 452k | 11.5 GB | `c_0_18`, `c_0_22`, `c_0_23`, `c_0_26` | `c_0_27` = spm(`c_0_4`, `c_0_24`) | 658 in the generated set, many selected |
| `queue:weight=1,age=1` | 2,856 | 377k | 11.5 GB | same four | `c_0_27` | 658+ in the generated set |

- **The mix works where FIFO and pure weight did not.** `c_0_22` is generated
  and selected, and `c_0_26` is selected. Under pure FIFO `c_0_22` was never
  generated; under pure weight `c_0_23` was never selected.
- **The next break is again subsumption.** `c_0_27` has hundreds of general
  subsumers in the generated set, so the chain tool's "missing" label again
  does not mean "not derivable".
- **Neither run solves the problem.** Both time out at 600 s, with peaks above
  the 9 GB watchdog. The mixed-queue runs need a longer budget, which this
  host's memory does not allow comfortably.

**30-minute mixed run (`queue:weight=2,age=1`, local).** Aborted with
`memory allocation of 2684354560 bytes failed` (exit 134) at about 510k generated
clauses and 8,000 given clauses, under an 11 GB watchdog and a 14 GB
address-space cap. The same 2.5 GB allocation failed in each one-hour and
30-minute run, at a similar size, so the local limit is a fixed point in the
search, not a timing accident. The chain break is still `c_0_27`, with 83 of 132
E clauses present in the dump. No verdict.

## AVATAR split component and the missing refutation (December 2026)

The selection order showed that the positive unit `c_0_22` (id 33) was
selected at line 57 of the given dump and the negative unit
`~is_a_theorem(X43)` (id 1445) at line 160. Resolving them gives the empty
clause, so a refutation was expected.

A trace of resolution partners (`TRACE_RES`) showed that the index does return
`c_0_22` as a partner of the negative unit, and that resolution produces the
empty clause (`[RES-OUT] given=1445 partner=33 resolvents=[0]`). An earlier
reading of the trace in this note was wrong: a grep pattern missed the output
line, so it looked as if the pair was never resolved.

The empty clause is generated but not reported as a refutation, because it
carries an AVATAR condition: `[AVATAR] empty clause 1447 (avatar=[1])`. The
solver then records `¬[1]` and carries on. The negative unit is itself an
AVATAR split component (`component 1445 (1 lits, avatar=[1])`), so refuting it
removes the branch that contains it.

A 600 s run with AVATAR off (`MRS_EXP_AVATAR=0`, mixed queue, 8 GB watchdog) got
further: 90 of 132 E clauses present, with the first missing step `c_0_41`.
It stopped at 302 s on the watchdog (5,071 processed, 136k generated), so it
gives no verdict. Splitting is a real obstacle for this proof, but the run does
not show it is the only one.

## Retention and the local memory wall (December 2026)

`SearchState::clause_store` is a `HashMap<ClauseId, IdClause>` and
`SearchState::proof_arena` is append-only. There are no removal or
garbage-collection call sites for either. The engine reports
`retained_terms = term_bank.len()` and
`retained_proof_clauses = clause_store.len()` at shutdown.

| Run (60 s, one worker) | Processed | Generated | Retained terms | Retained proof clauses | Peak |
|---|---|---|---|---|---|
| s1 `queue:weight=1` allneg | 1,181 | 43,143 | 5,903,423 | 58,402 | 4,367 MB |
| s1 allneg | 1,728 | 96,032 | 7,628,228 | 154,473 | 4,367 MB |
| s1 FIFO allneg | 2,024 | 101,395 | 2,646,956 | 136,557 | 1,359 MB |
| s11 allneg | 1,442 | 72,755 | 8,749,701 | 98,795 | 6,415 MB |

The current host has 7.9 GB RAM and a 5,192 MB adaptive budget (the earlier
notes' 15.9 GB figure no longer applies). Under that budget, s8 + AllNegative
reaches 1,502 processed at 111 s and stops when the 5,192 MB ceiling is
exhausted. E's solve point is 4,952 processed with
`Clauseweight(ConstPrio,1,1,1)`, so the local runs cannot validate a selector
port unless retention is reduced or the selector cuts generation enough to
stay under the ceiling.

`retained_terms` is several million by 60 s even when only a few thousand
clauses are processed. Every generated clause's terms stay in the bank after
LRS, subsumption, or weight filtering discards the clause, so memory grows with
the total work, not the live search state. This is a co-equal blocker with the
selector, not a side issue.

## Open questions

1. **Does a maximal-literal selector move the chain?** The E ablation says it
   should, but MRS's queue and retention differ. The first test is whether
   `c_0_8`, `c_0_18`, `c_0_23`, and `c_0_26` enter the selected set earlier
   under `MaxLComplex` than under `MaxNegative`/`AllNegative`.
2. **Does the symmetric MRS resolution eligibility block E's asymmetric
   selection?** `resolve_selected_id_until` requires a selected literal in both
   parents. E marks only the negative literal; the positive side of a mixed
   clause may still be usable in E. If the selector alone does not reproduce
   E's trajectory, this is the next difference to isolate.
3. **Can the local host reach E's solve point after retention is fixed?** E
   needs 4,952 processed with the cheap weight function. The current append-only
   store cannot get there under 5.2 GB. A no-proof-store diagnostic or
   discarded-clause pruning is required before a long local validation.
4. **Does the chain still break at `c_0_27`/`c_0_41`?** Mixed queues and
   AVATAR-off runs got past the early breaks but not to a verdict; subsumption
   replaces exact lemmas with more general clauses. The selector changes the
   generated set, so this must be re-measured, not assumed.
5. **Why does throughput fall over a run?** Passive growth and the retained
   term bank (about 100M terms at one hour in the earlier notes) remain the
   likely causes; the retention numbers above make this more concrete.
6. **Can the generated-clause SR scan be replaced by an index that returns
   fewer candidates?** Its success rate (9 hits in 23M calls) says it mostly
   returns clauses that are never useful. This is independent of the selector.

## Code state and branches

- **`perf/subsumption-pattern-cache`** (checked out in the main worktree):
  `2f6127c` (pattern cache), `888cce8` (opt-in stored open steps, default off).
  Uncommitted experiment hooks in the working tree, not committed here:
  `symbol_config.rs` (`UnaryFreq`, `UnaryFreqLow`), `strategy/named.rs`
  (`apply_experiment_overrides` with `MRS_EXP_PRECEDENCE`, `MRS_EXP_AVATAR`,
  `MRS_EXP_LITERAL_SELECTION`, `MRS_EXP_SELECTION`), `subsumption.rs`
  (`MRS_EXP_NO_SUBSUMPTION`, temporary), `state.rs` and `given_clause.rs` (dump
  hooks, same as the diagnostic branch).
- **`diag/lcl002-chain-dump`** (for the remote host): `d89dab0` adds the two
  dump hooks, `MRS_DUMP_GENERATED` and `MRS_DUMP_GIVEN`, both off unless set.
  A second commit adds the `MRS_EXP_SELECTION` override (only that override,
  no others), so the remote build matches the local FIFO test. The commit was
  verified in a clean worktree with fmt, clippy `-D warnings`, and the workspace
  tests. Commit `d96d83b`.
- **Pushing.** This workspace does not push. The remote host fetches
  `diag/lcl002-chain-dump` from GitHub. CaDiCaL is a git submodule
  (`crates/mrs-cadical-sys/vendor/cadical`, `rel-3.0.1`, commit `c607304`), and
  it must be initialised before building.

## Caveats

- Single runs throughout. Identical 60 s runs on this host differ by about 8%
  in processed count.
- Budgets are wall-clock. Contention from other processes changes results.
- The RSS watchdog overshoots its limit, and ulimit aborts are not reported as
  timeouts. Abort and crash lines are only in the logs.
- The fixed-work tool cannot compare arms whose trajectories differ, so
  configuration changes are compared by rate, which is noisier.
- The chain comparison relies on the normaliser. Clauses that differ only in
  literal order and variable names match; anything else doesn't.

## Reproduction

```bash
# Vampire reference (CASC, 7 cores)
vampire --input_syntax tptp --output_axiom_names on --mode casc -m 16384 \
  --cores 7 -t 300 /home/hack/TPTP-v10.0.0/Problems/LCL/LCL002-1.p

# E reference
eprover --auto-schedule --cpu-limit=300 --tstp-format /home/hack/TPTP-v10.0.0/Problems/LCL/LCL002-1.p

# MRS s8, one worker, with dumps (diagnostic branch)
MRS_DUMP_GENERATED=/tmp/gen.tsv MRS_DUMP_GIVEN=/tmp/given.tsv \
  target/release/mrs --strategy 8 --time 600 --workers 1 \
  /home/hack/TPTP-v10.0.0/Problems/LCL/LCL002-1.p < /dev/null

# FIFO selection (needs the MRS_EXP_SELECTION hook)
MRS_EXP_SELECTION=fifo target/release/mrs --strategy 8 --time 600 --workers 1 \
  /home/hack/TPTP-v10.0.0/Problems/LCL/LCL002-1.p < /dev/null

# Chain comparison (tools in /tmp/opencode)
chainmatch <E proof .s> <gen.tsv> <given.tsv>
ancestry   <E proof .s> <gen.tsv> <given.tsv>
```

## Post-investigation Review and Remediation (December 2026)

See `docs/research/lcl002-review-and-remediation.md` for the complete review, root cause dissection (including the exact 2.5 GB allocator panic mechanism in `TermBank::pattern_renames`, the 23M SR candidate throughput sink, and the AVATAR component refutation trap), and the code remediations.
