# LCL002-1: s8 experiments, reference provers, and the chain analysis

> Status: diagnostic research log, December 2026. Nothing here is adopted into
> a shipped schedule. None of the MRS configurations tried solved `LCL002-1`:
> not within 10 minutes on the local 16 GB host, and not within one hour on the
> remote 128 GB host (single runs). Vampire and E both solve it.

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
- **The break is in selection.** In the weight-ordered search, `c_0_23`
  (weight 22) is generated but never selected, even in one hour with LRS off.
  LRS pruning is not the cause.
- **FIFO selection reaches further along the chain.** In 600 s it selects
  `c_0_23` and `c_0_26`, but the chain still breaks at `c_0_22`, whose parent
  `c_0_18` was generated but not yet selected.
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

- **Local:** 4 logical CPUs (`nproc`), 15.9 GB RAM, no swap, heuristic
  overcommit. Earlier notes said two cores; that was wrong.
- **Remote (`teenf9901`):** 16 physical cores, 128 GB RAM, watchdog budget
  97,867 MB. Used for CD-only runs, the Vampire reproduction, and the one-hour
  runs below.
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
  live in `docs/research/lcl002-tools/` (see its README). The earlier copies in
  `/tmp/opencode/` are superseded.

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

## Write-up: state of the investigation (December 2026)

**Result.** MRS does not refute `LCL002-1` in any configuration we have run.
That includes the default s8, the selection and precedence variants, LRS on and
off, subsumption off (corrected version), FIFO and mixed queues, and AVATAR on
and off. Every run ended on a time limit or on memory. The strongest runs
processed 5,000–10,000 clauses, which is more than the 2,770 activations of
Vampire's winning proof, so the number of clauses processed is not the blocker.

**The no-AVATAR run (valid).** On the 26 GB WSL machine, branch
`diag/lcl002-chain-dump` at `af1d2ec`, with the binary confirmed to take the
switch (`TRACE_AVATAR=1` gave 0 `split clause` lines):

| Setting | Value |
|---|---|
| Selection | `queue:weight=2,age=1` |
| AVATAR | off (`MRS_EXP_AVATAR=0`) |
| Stopped by | memory limit, 20,000 MB reached (rss 20,471 MB) at 1,972 s |
| Processed / generated | 10,424 / 333,951 |
| Passive at stop | 45,408 |
| LRS discarded | 245,657 |
| Empty clauses generated | 0 |
| E clauses present in dump | 96 of 132 (highest so far) |
| First missing clause | `c_0_41` = spm(`c_0_6`, `c_0_39`) |
| Subsumers of `c_0_41` in generated set | 2, both selected |

**What the earlier AVATAR-on runs showed.** With AVATAR on, the best mixed-queue
runs had 83–85 of 132 E clauses present, and the first missing step was
`c_0_27`. The first no-AVATAR run on this host (8 GB watchdog, 302 s) had 90
present and the same break, `c_0_41`. The valid WSL run extends that to 96.

**Why the coverage count stops being useful.** Each break so far (`c_0_26`,
`c_0_22`, `c_0_27`, `c_0_41`) has a selected, more general clause that
subsumes it. Forward subsumption removes the specific clause, so the chain
tool reports it as missing even though the more general clause could carry the
proof. The chain comparison can therefore show what was subsumed, but not
whether the empty clause is derivable. The number of present clauses rises as
the search goes on, but the empty clause never appears.

**Explanations checked and ruled out or narrowed.**
- The inference engine: given two parents of any step, MRS derives the step
  (`pair26.p`, `pair22.p`, both refuted in milliseconds).
- The candidate index: `c_0_22` is returned as a resolution partner of the
  negative unit `~is_a_theorem(X43)`, and resolution produces the empty clause
  (`[RES-OUT] ... resolvents=[0]`).
- Preprocessing (BCE and PLE): no clauses removed.
- Literal selection and precedence: no effect on this problem.
- LRS: turning it off changes nothing about the break.
- AVATAR splitting: it makes the empty clause conditional (`avatar=[1]`),
  and the negative unit is itself a split component. Turning splitting off
  lets the chain go further (96 present), but the run still reaches no
  refutation within the memory limit.

**What is not established.** Whether the search would refute the problem with
more memory, or with a different search order. The no-AVATAR run still ended
on the memory limit, with about 45k passive clauses, and the solver's memory
use is the constraint on every long run.

**Records.** The team-challenge branch `challenge/lcl002-1` consolidates the
search experiments, diagnostic hooks, reference proof/tools, MaxLComplex work,
and the remediation branch. The analysis tools, E proof, and engine-check
problems are in `docs/research/lcl002-tools/`. The companion
`lcl002-team-challenge-2026-12-05.tar.gz` contains only non-Git logs, dumps, and
the raw-data directories from the prior handoff; source and proofs stay in Git.
This workspace does not push.

## MaxLComplex selection (challenge/lcl002-1, December 2026)

E 3.2.5 on `LCL002-1`, default options except the literal selection, 60 s:
`SelectMaxLComplex` and `SelectMaxLComplexAvoidPosPred` refute it after 3,883
processed and 80,135 generated clauses. `SelectComplex` and `NoSelection` both
hit ResourceOut.

MRS now has `LiteralSelection::MaxLComplex`
(`crates/mrs-calculus/src/literal_selection.rs`): literals maximal under the
ordering are computed, the heaviest maximal negative literal is selected, and
the heaviest negative literal of the clause is the fallback. It is applied in
the four search-loop sites through `selected_literals_for_search`, and enabled
with `MRS_EXP_LITERAL_SELECTION=max_lcomplex`. Default schedules are unchanged.

| Configuration | Budget | Processed | Generated | Outcome |
|---|---|---|---|---|
| s1 (KBO, AgeWeight(3)), max_lcomplex | 60 s | 1,485 | 58k | Timeout |
| s8 (LPO), max_lcomplex | 60 s | 1,859 | 69k | Timeout |
| s1, max_lcomplex | 240 s | 2,911 | 142k | Timeout (LRS discarded 115k) |
| s1, max_lcomplex, `MRS_NO_LRS=1` | 240 s | 3,842 | 135k | Timeout |
| s1, max_lcomplex, LRS off, `queue:weight=2,age=1` | 240 s | 4,265 | 136k | Timeout |

- The selection cuts generation sharply: about 35–40 generated clauses per
  processed clause, against about 120 with the default s8 selection.
- With LRS off the processed count reaches E's 3,883 at refutation, but MRS
  still does not refute the problem. This prompted the Phase 4 hypothesis that
  MRS's symmetric selected-literal restriction may block maximal positive
  "from" literals; the bounded test below evaluates that hypothesis but does
  not establish it as the sole remaining difference.

## MaxLComplex resolution asymmetry and regression (December 2026)

The focused Phase 4 check confirmed that a mixed clause with selected negative
literal `~p(X)` and maximal positive `p(Y)` cannot resolve through `p(Y)` when
the active partner is restricted to the same selected set as the given clause.
MRS now has the diagnostic switch `MRS_EXP_RESOLUTION_ASYMMETRY=1`, effective
only with `MRS_EXP_LITERAL_SELECTION=max_lcomplex`. It leaves the given-side
selection unchanged and adds the active partner's maximal positive predicate
literals as eligible "from" literals. Equality-containing clauses keep the
conservative existing behavior. The default is off. Four MaxLComplex selection
unit tests and one search-level test for the blocked/allowed resolution step
cover the implementation.

The LCL002 trials used s1, one worker, `MRS_NO_LRS=1`,
`MRS_EXP_SELECTION=queue:weight=2,age=1`, and the MaxLComplex selection. The
60-second control and asymmetric arm used a 6,000 MB MRS ceiling and 12 GiB
address-space limit; the longer asymmetric arm used an 8,000 MB ceiling and the
same address-space limit. No run hit its resource limit.

| Asymmetry | AVATAR | Budget | Processed | Generated | Outcome |
|---|---|---:|---:|---:|---|
| off (control, pre-change binary) | on | 60 s | 2,144 | 63,383 | Timeout |
| on | on | 60 s | 1,209 | 68,102 | Timeout |
| on | on | 180 s | 1,829 | 143,182 | Timeout |
| on | off | 180 s | 1,638 | 130,545 | Timeout |
| on | on | 240 s | 2,064 | 176,950 | Timeout |
| off (previous mixed-queue run) | on | 240 s | 4,265 | 135,990 | Timeout |

The one-run observations do not establish a causal or stable rate difference,
but the asymmetric runs did not refute `LCL002-1`; the 60 s and 240 s runs
processed fewer clauses than the available no-asymmetry controls while
generating more. Keep the switch diagnostic-only; do not promote it to a default
or claim it closes the proof gap.

For default-path regression, the checked-in CASC-30 lists supplied a sequential
18-problem screen: six problems each from FNE, FEQ, and UEQ, one worker, 3 s
internal time, and a 3,000 MB MRS ceiling. The pre-change binary
(`f57a7c5a…`) and current binary (`f077e1a3…`) emitted identical SZS statuses:
2 raw `Theorem` answers and 16 `Timeout`s. Aggregate processed counts were
74,054 vs. 74,562; mean processed rates were 1,788.4 vs. 1,787.9 clauses/s.
The harness had no local answer table, so its verdicts are `unknown`; this is a
status/throughput smoke test, not strict certification or a CASC score.

The broader Phase 2 s1/s11 configuration grid and Phase 3 retention mitigation
remain open. The full workspace verification results are recorded in the plan.

## Remediation-branch experiment screen (December 2026)

The code from `origin/fix/lcl002-s8-remediation` was exercised in an isolated
worktree with one worker, a 4,000 MB MRS ceiling, and a 10 GiB address-space
limit. All runs timed out; none proved `LCL002-1`.

**Pattern-renaming cache.** At the branch's 32,768-entry cap, a temporary trace
counted **559 clears in 120 s** on s8 (generated-SR gate off): 992 processed and
126,516 generated, with no resource stop. An uncapped comparison on the current
binary processed 1,224 / generated 164,464 in 120 s; this is a single, unpaired
screen. A temporary 1,048,576-entry cap had no clears in 120 s and reached
1,250 / 168,040, close to the uncapped run. This did not exercise the larger
cap, so it does not validate long-run memory safety. The exact 2.5 GB allocator
failure is still not proven to originate in this cache. Keep a bound as a
candidate, but retune or replace the 32K clear-all policy before promotion.

**Generated-clause subsumption resolution.** Two same-binary 60 s s8 pairs,
gate off vs. `MRS_EXP_NO_GEN_SR=1`, averaged 756 vs. 804 processed and 76,304
vs. 84,224 generated (+6.3% / +10.4%). Retained terms were about 16% higher
with the gate. A separate s1 mixed-queue pair (AVATAR off) moved 1,763 / 63,041
to 2,005 / 72,186, but the inspected E chain clauses were selected at the same
positions. The current override sets
`max_subsumption_resolution_literals=Some(0)`, affecting other width-gated SR
paths as well; it is not a generated-clause-only switch. Keep it diagnostic,
then split its scope and rerun paired tests before keeping it as a search option.

**LRS age reserve.** On s1 with a 2:1 weight/age queue and AVATAR off, two 60 s
pairs recorded means of 1,427 processed / 47.5k generated with the branch's
default 25% age reserve versus 1,538 / 57.7k with `MRS_LRS_AGE_RESERVE=0`.
The dump-based comparison in the 1M-cap variant selected `c_0_18`, `c_0_22`,
`c_0_23`, and `c_0_26` at the same given-dump positions for both settings. The
reserve did not show a chain advance in this screen and reduced throughput;
keep it configurable, not as a new default on this evidence.

Full commands, raw logs, and the two given-clause dumps are in
`lcl002-challenge-resources.tar.gz`. The exact experimental conditions and
limitations are described in `lcl002-team-challenge.md`.

## Open questions

1. **Why does the weight ordering never reach `c_0_23`?** It has weight 22, and
   the search processes only a few thousand clauses per hour, against about
   46k lighter ones.
2. **Does FIFO, or a priority between FIFO and weight, complete the chain?**
   The 600 s run stops at `c_0_22`, and `c_0_18` is not yet selected. A longer
   FIFO run is needed. It must be run on the remote host, since the generated
   set outgrows this one.
3. **Why does throughput fall over a run?** Passive growth and the retained term
   bank (about 100M terms at one hour) are the likely causes.
4. **Can the generated-clause SR scan be replaced by an index that returns
   fewer candidates?** Its success rate (9 hits in 23M calls) says it mostly
   returns clauses that are never useful.

## Code state and branches

- **`challenge/lcl002-1`** is the consolidated team baseline, branched from the
  local `main` at `bfb28a3`. It includes the pattern cache (`2f6127c`), opt-in
  stored open steps (`888cce8`), diagnostic hooks/research log (`975865a`),
  tools/reference (`c46128c`), MaxLComplex and its asymmetry experiment
  (`8462d44`, `8a005ea`), and the remediation changes from `7080427`.
- **Historical source branches remain preserved** (`diag/lcl002-chain-dump`,
  `perf/subsumption-pattern-cache`, `fix/lcl002-s8-remediation`, and
  `research/lcl002-maxlcomplex`). Their relevant code and findings are in the
  challenge branch; the remediation log snapshot is under
  `docs/research/archive/`.
- The challenge branch is local and unpushed. This consolidation does not delete
  or rewrite the original branches.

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
export TPTP="${TPTP:-$PWD/docs/research/lcl002-tools/input}"
P="$TPTP/Problems/LCL/LCL002-1.p"

# Vampire reference (CASC, 7 cores)
vampire --input_syntax tptp --output_axiom_names on --mode casc -m 16384 \
  --cores 7 -t 300 "$P"

# E reference
eprover --auto-schedule --cpu-limit=300 --tstp-format "$P"

# MRS s8 safe screen, one worker, with dumps
(ulimit -v 10485760; MRS_MAX_MEMORY_MB=4000 \
  MRS_DUMP_GENERATED=/tmp/gen.tsv MRS_DUMP_GIVEN=/tmp/given.tsv \
  target/release/mrs --strategy 8 --time 60 --workers 1 "$P" < /dev/null)

# FIFO selection (needs the MRS_EXP_SELECTION hook)
(ulimit -v 10485760; MRS_MAX_MEMORY_MB=4000 MRS_EXP_SELECTION=fifo \
  target/release/mrs --strategy 8 --time 60 --workers 1 "$P" < /dev/null)

# Chain comparison (compile the standalone tools from the challenge branch)
rustc -O -o /tmp/lcl-chainmatch docs/research/lcl002-tools/chainmatch.rs
/tmp/lcl-chainmatch docs/research/lcl002-tools/reference/LCL002-1.s gen.tsv given.tsv
```
