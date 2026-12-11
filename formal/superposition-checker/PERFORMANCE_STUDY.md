# Verus verification performance and methodology study

This document records the investigation originated on the
`study/verus-verification-performance` branch. It is concerned with developer
feedback time and verification methodology, not with expanding the prover's
supported rule set.

## Problem statement

The release gate verifies every proof module, builds the verified runtime twice,
runs the runtime regressions, and executes the complete verifier-negative and
compiled-runtime mutation inventory. That is the right release boundary, but it
is too expensive for the feedback loop needed after each local proof edit.

The study must therefore separate three questions that the current monolithic
gate combines:

1. Which checks are necessary to catch a particular class of change?
2. Which commands consume the wall time, CPU time, and memory?
3. Which checks can be made incremental without weakening the final release
gate or its fail-closed behavior?

The study must not solve the performance problem by lowering solver resource
limits, skipping negative tests, replacing full verification with runtime tests,
or treating a cached result as current without binding it to all relevant inputs.

## Baseline inventory

The current full gate includes:

- source escape-hatch and manifest audits;
- strict Verus checks for four modules, including the 727-item first-order core;
- two verified runtime compilations followed by a byte comparison;
- runtime, wire-decoder, and optional bridge regressions;
- 76 verifier-negative mutations;
- 57 compiled-runtime mutations.

The runtime-mutant group recompiles and verifies the source for each mutant.
This is deliberately expensive: a successful compile is part of the mutation's
setup, after which its executable behavior must fail for the expected reason.

## Measurement methodology

Record every experiment with:

- source commit and dirty-state fingerprint;
- Verus binary SHA-256, version, and effective Rust toolchain;
- physical-core/logical-CPU counts and CPU model;
- command, verification roots/modules, SMT resource limit, Verus thread count,
  and mutation worker count;
- wall time, CPU time, peak RSS, and exit status for each phase;
- verifier proof counts and mutation outcome counts;
- whether the result is a baseline, isolated rerun, or complete gate.

Use `/usr/bin/time -v` (or an equivalent per-process sampler) around complete
phases. Mutation phase totals must also be decomposed per mutation; an average
alone can hide one pathological compile. Repeated measurements should be run on
an otherwise idle host. Each optimization must be compared against an unchanged
baseline under the same toolchain, affinity, and thread budget.

Start with bounded comparisons rather than a Cartesian product of thread counts:

1. The four proof modules independently at 1, 2, and the detected physical-core
   thread count.
2. The first-order core runtime build once and twice, to separate proof cost
   from the reproducibility requirement.
3. Verifier-negative mutations with 1, 2, and 4 workers.
4. Runtime mutations in the same worker sweep, with the known 240-limit case
   recorded separately rather than allowed to dominate every run.
5. Complete-gate repetitions only after the phase profile is stable.

Timing under full concurrency is not enough. Report CPU utilization and peak
memory to detect oversubscription, and pin experiments to the same physical
cores when the host permits it. A wall-time improvement caused by unavailable
background load must not be counted as an optimization.

## Current recommendations

Preliminary evidence suggests three methodology directions:

- Keep each verifier mutation at one Verus thread and use independent mutation
  workers. A two-worker pilot used both CPUs with near-ideal scaling and no
  per-mutation slow-down.
- Use one Verus thread for the current monolithic `first_order_core.rs` proof
  phase until a supported-host repeat shows otherwise. Eight threads provided no
  wall-time gain and increased the measured peak RSS.
- Use trigger/proof-structure investigation before adding solver parallelism.
  Function-level profiling found a 34–81 million instantiation-cost local
  hotspot, while complete SMT work remained serial.

These recommendations do not change the release gate yet. The complete
76+57-mutation run, aggregate-memory measurement, and supported-host repetitions
remain required.

## Optimization hypotheses

Investigate, in priority order:

1. **Parallelism placement:** the current script does not overlap the all-module
   phase with mutations. Main modules run sequentially with `VERUS_THREADS`,
   while mutation workers run afterward and each child is explicitly assigned
   one Verus thread. The relevant experiments are therefore solver-thread
   scaling inside the 727-item module and worker scaling across independent
   one-thread mutants, not generic nested-parallelism removal.
2. **Repeated monolithic verification:** each runtime compile may re-establish
   unrelated proof obligations. Determine whether Verus supports sound proof or
   compilation caching for identical inputs without changing trust semantics.
3. **Mutation inventory design:** distinguish semantic mutants requiring a full
   compile from guards caught by a small verification root. Preserve every threat
   model entry, but avoid unnecessary work per entry.
4. **Long-tail cases:** identify whether cost is broad or concentrated in a few
   difficult proofs and mutations. Optimize the long tail before adding global
   parallelism.
5. **Incremental developer targets:** derive a dependency map from changed files
   and proof roots. A local target may check only the affected root/module, but
   promotion and release remain conditioned on the full gate.
6. **Duplicate runtime work:** the second build is an intentional reproducibility
   check. Study whether it can be moved to a release-only lane and whether
   cheaper artifact provenance gives equivalent development-time value.

## Proposed verification tiers

The study should evaluate, not silently adopt, this model:

- **T0 — edit check:** formatting, lexical/manifest audits, and ordinary Rust
  tests affected by the bridge.
- **T1 — focused proof check:** the exact Verus function or proof module touched
  by the edit, with normal solver settings plus the source escape-hatch audit.
  Verus currently rejects `--no-cheating` in the relevant verification-root/
  function combinations, so strict mode remains a T3 property until the tool or
  invocation supports the focused case. A focused success must not be described
  as strict Verus evidence.
- **T2 — formal smoke gate:** all formal modules and a bounded representative
  subset of mutations, with the selection policy checked in and documented.
- **T3 — promotion/release gate:** the current complete gate, including every
  mutation and deterministic runtime build. Runtime reproducibility evidence may
  consume a development cache only if the complete release command rebuilds and
  compares both artifacts for the exact verifier/source identity.

T1 and T2 may provide development feedback, but neither may be reported as a
substitute for T3. Any cache key or affected-check selection must include the
source, imported files, verifier pin, toolchain, flags, solver limit, and strict
mode settings used to establish the result.

## Required evidence before adopting a change

An optimization is promotable only if it demonstrates all of the following:

- a material wall-time reduction on at least three stable repetitions;
- unchanged success/failure classification on the full positive and negative
  inventories;
- no increase in ignored, unsupported, timed-out, or resource-exhausted cases;
- no weakening of `--no-cheating`, source auditing, runtime behavior checks, or
  artifact identity checks;
- peak memory and failure behavior under the new default; and
- a documented fast path and an unchanged explicit command for the full release
  gate.

A target of at least 50% lower edit-to-feedback time for the common single-file
proof change would be useful, but this is a measurement goal rather than a
reason to relax correctness. Release-gate wall time may improve by a smaller
amount.

## Initial instrumentation

`verify.sh` now emits indexed phase wall times when `MRS_VERUS_TIMING=1` is set.
`mrs-tools verus-runtime-check` and `verus-mutation-check` additionally emit per
runtime-build, verifier-mutation, and runtime-mutation timings under the same
environment variable. These records are disabled by default and do not alter
verification status or command arguments.

`profile-command.sh` wraps an arbitrary experiment with `/usr/bin/time -v`, and
captures source commit/status, dirty-source hashes, hardware, output, wall time,
CPU utilization, command RSS, and sampled aggregate process-session RSS. This supplies the process-level metrics that are
not available from Verus's own counters.

The initial host is RHEL 8.10 with glibc 2.28, eight physical/logical CPUs, and
an Intel Xeon E5-2407. It is an older, slow CPU; absolute values are useful for
this study's same-host comparisons but not as upstream performance targets. The pinned release was installed and checksum-verified,
but the stock executable cannot run on this host because its ELF requires glibc
through 2.39. An ephemeral, interpreter-adjusted copy was therefore used for
initial feasibility measurements. This copy is not a supported release binary
or a portable baseline mechanism.

One isolated `first_order_core.rs` run at one Verus thread completed in
136.53 s, used 135.59 s of aggregate CPU, and peaked at about 1.03 GiB RSS. The
five-function `target_rigidity.rs` module completed in 2.14 s at one thread, so
the first-order core dominates the four-module proof phase. A single selected
verifier-negative mutation needed 21.809 s for Verus itself and 25.36 s
end-to-end, peaking at about 0.81 GiB RSS. These are one-run RHEL-compatibility
pilots, not stable performance comparisons: they establish that timing is now
observable and that a small mutation can be substantially more expensive than
a small proof module.

The eight-thread core pilot completed in 136.68 s with 135.78 s aggregate CPU
and 1.13 GiB peak RSS, versus 136.53 s, 135.59 s, and 1.03 GiB at one thread.
Thus `--num-threads 8` provided no observed wall-time benefit for this module
while increasing peak RSS by about 11%. The command used only about one CPU in
both measurements. This is preliminary evidence that parallel SMT verification
is blocked by the source's dependency shape or by a long serial critical path;
it is not yet evidence that every host or proof change will behave identically.

A Verus-expanded timing run confirms the shape: 133.152 s total comprised
10.254 s of Rust work and 120.473 s of verification. Within verification, AIR
used 12.635 s and SMT used 94.866 s; the SMT breakdown reports 94.735 s in the
single-threaded solver run. The only explicit progress warning is the DAG loop
at `first_order_core.rs:14986`, which reported about 24 s by itself; detailed
profiling below isolated the associated duplicate-ID invariant.

The isolated compiled-runtime mutation
`first_order_core_accepts_duplicate_node_ids` completed in 151.52 s end to end,
with 147.835 s inside the selected mutation, about 3.5 GiB process peak RSS, and
only about one CPU utilized. It is a compile-failure mutation verified with a narrow
root, yet it still spends longer than the normal 727-item module run. This is
strong preliminary evidence that mutation execution dominates release-gate
wall time and that worker parallelism—not increasing each Verus mutation's
thread count—is the relevant mutation concurrency strategy.

A paired two-mutation pilot isolates the mutation pool: with one worker the two
verifier-negative checks required 48.19 s end to end (44.426 s of mutation Verus
time); with two workers they required 25.69 s (43.549 s total mutation Verus
time) and 183% CPU. The per-mutation times were effectively unchanged, so worker
parallelism delivered near-ideal 1.88x speedup without increasing verifier
work. This supports retaining independent mutation concurrency while avoiding
speculative solver threads per mutation.

`/usr/bin/time`'s reported maximum RSS is a per-command/process maximum rather
than a reliable sum of simultaneous descendants. The process-session sampler
recorded about 1.85 GiB aggregate RSS for the two concurrent verifier-negative
mutants, approximately the sum of two ~0.81–0.85 GiB children. This host therefore
has ample memory for the eight default verifier-negative workers, but runtime
mutants can be substantially larger. A full-inventory aggregate-memory run is
still required before changing worker defaults.

Function-level `--verify-root --profile-all` instrumentation is too expensive
to use for normal development: one run took 354.307 s reported by Verus, emitted
parser errors for a large Z3 trace, and peaked near 12.3 GiB RSS for the Verus
process, despite the ordinary strict run taking about 136 s and 1.03 GiB. It is
useful as a one-off diagnostic, not as a default tier. The profile observed
81,942 user-quantifier instantiations. Its highest local contributor is the
binding uniqueness condition at `first_order_core.rs:20722` (84,215,052
cost-times-instantiations), followed by the DAG duplicate-ID loop invariant at
`first_order_core.rs:15009` (81,386,640), then a universal validity quantifier at
`first_order_core.rs:1619` (19,954,957). The duplicate-ID loop itself runs for
24–48 s depending on instrumentation and was a concrete follow-up target.
A temporary candidate adds an explicit trigger on `dag.nodes[j].id` without
changing executable code or the invariant. Focused verification of
`check_dag_structure_with_work` fell from 70.987 s to 46.904 s; loop progress
fell from about 39 s to 14 s; SMT time fell from 40.512 s to 15.675 s; all eight
selected proof items still verified. This is the first measured proof-level
optimization candidate. A full strict 727-item verification confirmed 0 errors in 132.70 s, and two
subsequent candidate repeats took 141.02 s and 141.24 s. Three unchanged-source
baseline repeats then took 148.10 s, 148.66 s and 146.36 s. The candidate's latter
pair was about 4.3% faster than the baseline mean, with disjoint ranges but a
small sample on an ad-hoc RHEL runtime. The trigger was reverted: the complete mutation run showed
`first_order_core_resets_work_at_dag_first_order_resolution` exceeding its
existing 60 SMT resource limit during the duplicate-ID loop, despite the
positive module verifying. A baseline control without the trigger repeated the
same failure (233.185 s), so this host has not isolated the trigger as causal.
It has, however, shown that focused and full positive verification are
insufficient to establish mutation-gate viability, and that this runtime mutant
is unstable or insufficiently budgeted relative to the existing local gate. The
unmodified source remains the branch baseline. Vstd array/sequence quantifiers
still account for several top profile entries, so future trigger experiments
must include affected mutation families before being retained.

A first complete-gate attempt reached the end of the 144.462 s first-order-core
phase, then aborted because `verify.sh` itself was edited while Bash was parsing
later lines in that already-running script. This is an invalid run, not a gate
failure. A frozen rerun completed the four source modules, then exposed an RHEL
compatibility issue in the runtime link step: Verus's ephemeral new-glibc
environment leaked into the host `cc` shim. After correcting the ad-hoc shim to
clear `LD_LIBRARY_PATH` and preserve GCC's compiler identity, the runtime gate
passed. Its two compile passes took 146.847 s and 145.481 s, the byte-stable
runtime regression took 1.218 s, and total phase time was 295.72 s at one Verus
thread and about 1.14 GiB sampled aggregate RSS. Thus the two identical verified
runtime builds alone consume almost five minutes on this host and are a clear
candidate for development-versus-release tier separation, not release removal.
Long experiments must freeze the worktree (or copy the script) before starting;
no source edits may occur during the run.

The full eight-worker mutation run is the main result so far. It used 746% CPU,
1,358.07 s wall time, 10,139.87 aggregate CPU seconds, and peaked at about
11.14 GiB sampled session RSS (about 3.47 GiB maximum for the top command). All
76 verifier-negative mutants rejected in roughly 21.5–24.8 s each. Fifty-six of
57 runtime mutants rejected; the remaining first-order-resolution mutant exhausted
the 60 SMT limit instead of compiling for its executable regression. A subsequent
unmodified-source control reproduced that failure at 233.185 s, so it is not
attributed to the trigger experiment. Typical runtime compile/mutation cases
required 127–190 s, while the
240-limit closure case took 483.285 s and the indexed-input and first-order-
resolution cases took 213.452 s and 261.830 s respectively. The data supports
retaining eight workers on this 8-core host only with at least 12 GiB of RAM
available; worker count should be bounded by memory and not just physical cores.
`verify.sh` now reports a recommendation based on a conservative 1536 MiB per
mutation worker and warns if the selected count exceeds host `MemAvailable`.
It intentionally does not override the user's/default setting yet; cgroup-aware
limiting remains a separate implementation requirement. Solver stability is a
second independent scheduler constraint. A transient study-branch experiment
ran the resource-sensitive case outside the Rayon pool, but that scheduler
change was not adopted on `main`. The 240-to-1000 comparison still shows that
this obligation has nondeterministic search cost; the next methodology step is
to simplify/stabilize the proof or its mutation-specific verification root
rather than accept higher limits or permanent isolation as the release policy.

The case-specific first-order-resolution runtime mutant was retested at rlimit
120. It compiled in 146.83 s with all 727 proof items and its runtime regression
failed for the expected `DAG first-order resolution shared work regression`
message. In the temporary study branch, the manifest ceiling was raised from
60 to 120 only for this case, with the failed 60-limit evidence retained above. This is not a solver shortcut: the
mutant still must verify, compile, and demonstrate the intended runtime panic.
The 120 ceiling was not stable: a direct compile succeeded once in 146.83 s, but
an exact rebuilt `mrs_tools` invocation later exhausted 120 after 242 s in the
same duplicate-ID loop (350.739 s end-to-end). At rlimit 240 the direct compile
passed in 147.97 s with all 727 items and the binary failed on the expected
runtime assertion. A second 240 repetition passed in 146.24 s and the binary
failed on the same expected assertion. A complete eight-worker rerun at 240
exhausted the solver after 550 s, and a subsequent isolated 240 run also
exhausted it after 465 s. Earlier isolated runs had passed around 147 s, so this
is not explained by sibling contention alone: the same proof obligation has a
highly variable Z3 search trajectory. In a transient study-branch configuration
at rlimit 1000, two isolated exact `mrs_tools` runs passed in 574.792 s and
585.037 s and produced the expected runtime panic. That configuration was not
adopted as release policy. It was a bounded availability experiment, not a speed
optimization: one local mutation alone added about 9.7 minutes. With that
temporary isolation/1000 configuration, the complete inventory passed in
2,201.51 s (36m41.51s), 10,811.00 aggregate CPU seconds, 491% CPU, and
11.253 GiB sampled peak RSS. All 76 verifier-negative and all 57 compiled-runtime
mutations rejected as required. Runtime mutation sum was 9,321.407 s, with
129.443–585.284 s per case and a 163.533 s mean. Because the JSON is embedded by
`include_str!`, `mrs_tools` must be rebuilt whenever the manifest changes.

A clean Ubuntu 24.04 host remains preferable for a promotion baseline. On the
NixOS WSL development host, a later proof-only duplicate-ID trigger A/B rejected
the candidate: it improved the focused root by about 39% but made the affected
runtime mutant exhaust rlimit 60 twice, while the unchanged mutant compiled
twice. See `docs/reports/audits/verus-duplicate-id-trigger-ab-2026-12-11.md`.

Combining the measured phases gives an approximate 44-minute full developer-gate
cost on this eight-core host even before optional bridge tests: about 2.5 minutes
for source modules, 4.9 minutes for deterministic runtime verification, and 36.7
minutes for mutations. These phases are sequential, so increasing module solver
threads does not shorten the mutation tail. The principal development-feedback
opportunity is therefore to avoid redoing the release-only runtime pair and
complete mutation inventory after edits that cannot affect them, while requiring
an explicit unchanged T3 release run before promotion.

## Immediate work

- [x] Add phase and per-mutation timing output without changing pass/fail semantics.
- [x] Add a repeatable process-level profiling wrapper.
- [x] Measure the full source/runtime/mutation cost and aggregate memory on the
  available host; supported-host release evidence remains a separate requirement.
- [x] Identify an initial critical module, a high-cost runtime mutation, and
  high-instantiation quantifiers; reject an incomplete trigger optimization using
  the full mutation inventory.
- [ ] Compare two and four mutation workers on a representative runtime subset;
  exclude the known scheduler-sensitive case from worker-scaling measurements.
- [x] Repeat the first-order-resolution mutation at rlimit 1000 in a transient
  isolated configuration; two runs completed in 574.792 s and 585.037 s with the
  expected runtime rejection.
- [x] Re-run the complete inventory with that temporary isolated/1000 branch
  configuration and an unchanged worktree: all 76 verifier-negative and 57
  runtime mutations passed the negative gate. This was not adopted as the
  `main` release manifest, and a supported Ubuntu rerun remains release evidence.
- [x] Carry duplicate-ID prefix uniqueness in the outer loop invariant. On the
  NixOS host, the exact affected mutation then compiled and rejected as expected
  at rlimit 60 in three consecutive runs, without weakening the negative check.
- [x] Add a memory-aware worker recommendation without weakening explicit
  `VERUS_MUTATION_WORKERS` overrides; cgroup-aware headroom remains open.
- [ ] Separate development-only commands from the complete release command in the
  README only after the measurements support a sound policy.
- Keep semantic TODO and new-rule implementation work off this branch unless it
  is necessary to test the verification methodology itself.
