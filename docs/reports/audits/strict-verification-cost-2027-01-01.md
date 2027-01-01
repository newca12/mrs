# Strict verification cost on large proofs: architecture, scaling, and opportunity map

- **Date**: 2027-01-01
- **Status**: completed branch-local performance and architecture study; no production optimization
- **Branch**: `study/strict-large-proof-cost-2027-01-01`
- **Base commit**: `6ebf6185f360981b850e24ec746e17536636b0f5` (current `main` at study start)
- **Target subsystems**: strict loader, proof-kernel replay, coordinator staging, TPTP-to-Verus bridge, and compiled Verus DAG checker
- **Evidence directory**: [`docs/results/strict-large-proof-cost-20270101/`](../../results/strict-large-proof-cost-20270101/)

## Scope and trust statement

This study changes no production verifier behavior. It adds only a branch-local
Rust example, shell measurement drivers, and dated evidence. It does **not**
change formal rules, supported wire versions, resource ceilings, fail-closed
behavior, proof acceptance, or campaign policy.

The results are warm-filesystem verifier observations on named archived proofs.
They are not CASC scores, campaign gains, statistical portfolio evidence, a
resource theorem, or evidence that any proposed representation would preserve
verification semantics. Strict `Inconclusive` controls remain inconclusive.
Verus `unknown` is not converted to strict or formal success.

## Executive findings

1. **Node count alone predicts neither load nor replay cost.**
   `SWV380+1` (61,115 proof formulas) took 37.800 s per ordinary strict replay,
   whereas the larger 120,550-formula `SWV486+1` replay took 2.081 s. The former
   is term/rule-shape dominated; the latter is parse/load dominated.
2. **Loading is the largest fresh-process component for several large archives.**
   Load contributed 72.74% of internal load-plus-replay time for `SWV486+1`,
   74.54% for `MED007+1`, and 68.60% for `HWV078-1`. `BIO005+1` and
   `CSR025+5` are each roughly split between a 27–74 MB included problem closure
   and strict replay.
3. **A small proof can be replay-heavy.** `LAT096-1` contains 142 proof formulas
   and a 2-formula problem, yet took 1.423 s to replay. It has 76 superposition
   steps, 58 demodulations, 12,016 attributed formula nodes, and a maximum
   single-step formula size of 2,124 nodes. Callgrind attributes the visible
   instruction concentration to recursive term substitution and matching.
4. **Repeated loading is measurable and avoidable only if a future design safely
   reuses an immutable prepared input.** Two `SWV486+1` fresh processes used
   15.514 s in aggregate versus 9.490 s for one process with one load and two
   replays. Setup-heavy `HWV078-1`, `MED007+1`, `BIO005+1`, and `CSR025+5` also
   showed visible saved time. `LAT096-1`, where load is 0.5% of the measured cost,
   did not benefit. `EEE001+1`'s tiny shared run was slower, showing that this
   is not a universal effect.
5. **Coordinator file staging is not the main wall-clock cost in the tested
   shape.** An emulation took 20 ms to stage a 29.5 MB no-include proof and 37 ms
   to stage the 74.2 MB CSR include snapshot; real private-worker elapsed time
   was 6.853 s and 2.523 s, respectively. Parsing, graph preparation, replay, and
   retained AST/term memory dominate.
6. **The current bridge no longer exhibits the historical BIO clausification
   tail.** `BIO005+1` bridge preparation averaged 0.685 s and the compiled checker
   0.078 s, versus the historical 84.876 s eager-clausification observation.
   The current bridge does, however, spend an unlabelled 0.478–4.778 s snapshot
   interval in the contrast cases and duplicates substantial memory before
   request lowering.
7. **The compiled checker is fast on the supported bridge subset.** It checked
   `REL027-3`'s 1,191 encoded DAG nodes in 76.5 ms, plus 28.5 ms request-search
   preparation and 8 ms encoding. It certified BIO and CSR, while LAT (wire token
   ceiling), SWV380 (arity-filtered premise), and ALG049 (unsupported certificate)
   stayed formal `unknown` despite strict success.
8. **The strongest research directions are not resource-limit changes.** The
   ranked candidates are immutable problem preparation reuse, eliminating parent
   formula clones, copy-conscious term substitution/matching, exact premise
   indexes, and avoiding bridge AST re-snapshotting. Each needs a stronger
   equivalence/isolation argument than the present cost data can supply.

## Method

### Ordinary strict path

The branch-local example
[`strict_cost_diagnostic.rs`](../../../crates/mrs-proover/examples/strict_cost_diagnostic.rs)
loads exactly one proof/problem pair, then invokes the public
`verify_strict_with_source` function on the immutable parsed job. It does not
instrument or route production verification.

For every external case, the retained run:

1. performs one discarded load-only warmup to populate filesystem caches;
2. records one measured load-only process;
3. records three fresh processes, one strict replay each;
4. records one process that loads once and performs two replays on the same
   parsed job;
5. records GNU `time` elapsed/user/system/max-RSS values for every process.

This is a **warm-filesystem** study. It contains no claim about a cold page cache,
remote filesystem, or first-boot disk behavior. The repeated shared `load_us`
field is the same one-time load measurement and must not be summed across
internal replay rows.

The ordinary path deliberately avoids structural telemetry. A separate
telemetry process invokes `verify_strict_with_telemetry_and_source` and emits
formula/literal/rule counts; its timing includes telemetry aggregation and is
never mixed into the ordinary baseline.

### Cases

The manifest contains twelve external regimes:

- three very large proofs (`SWV486+1`, `SWV380+1`, `MED007+1`);
- two sizes of `ALG049+1` with large source formulas;
- two setup-dominated include-heavy cases (`CSR025+5`, `BIO005+1`);
- an AC/superposition family (`LAT096-1`);
- AVATAR (`HWV078-1`) and wide-clause (`EEE001+1`) families;
- two explicit strict-resource controls (`LCL660+1.020`, `GEO271+1`).

Source byte counts and SHA-256 identities are retained in
`case_source_identities.tsv`. Synthetic cases separately test 100 to 100,000
linear copy nodes and 1,000 to 100,000 simple problem formulas. The synthetic
TPTP is intentionally much simpler than archive formulas.

### Environment

The retained `measurement_environment.tsv` records:

- Linux 6.18.58 WSL2, x86-64;
- Intel Core i7-10610U at 1.80 GHz;
- 26,676,888 KiB total memory and 16,079,124 KiB available at record time;
- Rust/Cargo 1.100.1;
- probe and `mrs-proover` binary hashes;
- three external fresh-process repetitions and two shared replays;
- an uncontended warm-filesystem policy.

This 1.80 GHz development host is not the canonical CASC 8-physical-core,
128-GiB environment. No CASC hardware or portfolio conclusion follows.

## Cost regimes in the external cases

All times below are means. Ranges, individual rows, and RSS are in the TSV files.
`load share` means the percentage of measured `load_us + verify_us`, not search,
proof generation, queue wait, or whole campaign time.

| Case | Proof formulas | Load ms | Fresh replay ms | Shared replay ms | Load share | Max RSS MiB | Verdict |
|---|---:|---:|---:|---:|---:|---:|---|
| C30 FEQ `SWV486+1` | 120,550 | 5,552.102 | 2,081.037 | 1,907.110 | 72.74% | 834.0 | Certified |
| J12 FEQ `SWV380+1` | 61,115 | 2,535.571 | 37,800.107 | 36,611.323 | 6.29% | 631.4 | Certified |
| C30 FNE `MED007+1` | 104,859 | 4,704.904 | 1,607.023 | 1,818.622 | 74.54% | 733.7 | Certified |
| J12 FEQ `ALG049+1` | 5,976 | 171.016 | 565.074 | 557.750 | 23.23% | 42.9 | Certified |
| C30 FEQ `ALG049+1` | 894 | 24.980 | 98.109 | 96.379 | 20.29% | 21.2 | Certified |
| J13 FEQ `CSR025+5` | 10 | 1,101.148 | 1,373.296 | 1,611.895 | 44.50% | 1,109.8 | Certified |
| C30 FEQ `BIO005+1` | 49 | 544.325 | 563.481 | 534.133 | 49.14% | 486.6 | Certified |
| C30 UEQ `LAT096-1` | 142 | 7.530 | 1,423.325 | 1,425.683 | 0.53% | 19.8 | Certified |
| C30 EPU `HWV078-1` | 52,857 | 3,876.087 | 1,773.980 | 1,635.649 | 68.60% | 347.3 | Certified |
| C30 ICU `EEE001+1` | 506 | 34.297 | 172.917 | 243.263 | 16.55% | 28.3 | Certified |
| C30 FNE `LCL660+1.020` | 16,678 | 616.314 | 282.536 | 255.070 | 68.57% | 102.7 | Inconclusive |
| J12 FEQ `GEO271+1` | 36,455 | 2,983.978 | 1,496.933 | 1,411.146 | 66.59% | 360.2 | Inconclusive |

### Parse/load-dominated cases

`SWV486+1` has 29.5 MB of proof text, 120,550 formulas, 561,341 clause literals,
and 2.05 million attributed formula nodes, yet its rule replay is relatively
cheap: 54,027 resolution and 2,393 superposition steps in about 2.081 s. The
5.552 s load cost dominates. `MED007+1` similarly has 26.5 MB of proof text and
104,859 formulas, with 47,179 AVATAR split and 50,743 resolution steps, but takes
1.607 s after a 4.705 s load.

`HWV078-1` shows a different large-proof mixture: 13.4 MB, 52,857 formulas,
21,666 instantiation steps, 21,820 AVATAR split steps, and 347.3 MiB peak RSS.
Parsing remains 68.60% of fresh internal strict time.

`CSR025+5` is the strongest setup example. Its main problem is only 152 bytes,
but `Axioms/CSR002+4.ax` contributes 74,192,283 include-source bytes and 540,250
merged formulas. Its proof is 1,734 bytes and 10 formulas. The load and strict
replay both traverse problem-wide state; load-only RSS reaches 1.00 GiB and
fresh verification reaches 1.11 GiB. `BIO005+1` repeats the shape at 27.45 MB
and 9,161 merged formulas, but with a 49-formula proof.

### Replay-dominated cases

`SWV380+1` is the opposite regime. It is smaller on bytes and node count than
SWV486 but contains 18,832 superposition steps with 846,612 attributed formula
nodes. Strict replay varied from 35.950 to 39.665 s across the three ordinary
fresh runs. A 2.536 s load is material in absolute terms but only 6.29% of fresh
internal time.

`LAT096-1` demonstrates why a small proof is not necessarily cheap. Its
12,016-attributed-node proof has 76 superposition and 58 demodulation steps,
with a 2,124-node maximum step. The mean replay was 1.423 s despite a 7.530 ms
load. Callgrind is consistent with the static path: repeated recursive term
substitution, term-position enumeration, and clause alpha matching dominate the
instruction trace.

`ALG049+1`'s J12 proof is not a current multi-minute outlier: 5,976 formulas
replay in 0.565 s on this tree. Its source transformations still include
individual 8,000–9,000-node formulas. The C30 sibling has only 894 formulas and
replays in 0.098 s, illustrating proof-shape spread even for the same named
problem.

### Wide clauses and resource controls

`EEE001+1` has 506 formulas and 51,532 aggregate proof clause literals, with a
5,069-node maximum attributed step. It certified in 0.173 s. Width and formula
size therefore matter, but this case is far cheaper than either SWV superposition
replay or setup-heavy include loading.

`LCL660+1.020` returned `Inconclusive` in every fresh/shared run at node
`c701`: quantified CNF normalization exceeded the strict matching-step limit.
`GEO271+1` likewise returned `Inconclusive` at node `c88757` after its
`subsumption_resolution` matching limit. These rows preserve fail-closed limit
behavior; they are not converted to errors, rejection, or a memory theorem.

## Repeated candidates and shared input

The experiment compares **two fresh isolated processes** with **one process that
loads once and replays twice**. A future production cache would still need to
preserve candidate isolation, deadlines, cancellation, and all input identities.
The table is descriptive, not a speedup promise.

| Case | 2 fresh-process mean | 1 process / 2 shared replays | Observed saving | Meaning |
|---|---:|---:|---:|---|
| `SWV486+1` | 15.514 s | 9.490 s | 38.83% | Large repeated-load component |
| `MED007+1` | 12.834 s | 8.570 s | 33.22% | Large repeated-load component |
| `HWV078-1` | 11.406 s | 7.160 s | 37.23% | Large repeated-load component |
| `BIO005+1` | 2.526 s | 1.630 s | 35.47% | Include/setup component |
| `CSR025+5` | 5.360 s | 4.540 s | 15.30% | One 74 MB parse still required |
| `SWV380+1` | 80.854 s | 75.600 s | 6.50% | Small relative gain; replay dominates |
| `LAT096-1` | 2.860 s | 2.860 s | 0.00% | Load is irrelevant |
| `EEE001+1` | 0.414 s | 0.530 s | −28.02% | Tiny sample; no universal reuse benefit |

The one-run shared series also has all of the normal single-host timing variance;
there was no randomized pairing. The useful invariant is architectural: once
input is parsed, additional replays avoid another fresh loader pass without
changing the strict kernel result in these cases.

## Isolated coordinator worker and staging

Production coordinator work has three materially different phases:

1. prepend the `% Proof : <problem>` source and measure this as **elaboration**;
2. stage `problem.p`, `proof.p`, exact include snapshots, metadata, and the
   response destination in a private request directory;
3. spawn the same-binary `--internal-certify` child and count all remaining load,
   process, strict replay, response, and wait time as coordinator **kernel
   time**.

The study emulates steps 2–3 for a no-include proof and an include-heavy one. It
uses the real private worker entry, not an external verifier.

| Case | Staged problem bytes | Staged proof bytes | Staged include bytes | Mean stage | Worker mean elapsed | Max worker RSS |
|---|---:|---:|---:|---:|---:|---:|
| `SWV486+1` | 1,811 | 29,518,335 | 0 | 20.0 ms | 6.853 s | 782,140 KiB |
| `CSR025+5` | 152 | 1,734 | 74,192,283 | 37.3 ms | 2.523 s | 1,109,692 KiB |

This does not instrument the production parent with an internal timer and does
not include search, queue wait, reserve-worker behavior, or proof formatting
from live term structures. It does establish that byte-copy staging is small in
these two tested shapes relative to worker preparation and replay. The much
larger concern is retained AST/term heap while the child parses and checks the
immutable input.

## Architecture and source-level cost boundaries

| Stage | Current path | Main cost and retained state | Candidate, not implemented change |
|---|---|---|---|
| Load | `load_with_problem` → owned TPTP parse → recursive includes → formula append | proof string + owned AST, problem string, each include source/AST, then appended formula ownership | prepare one exact immutable closure and avoid duplicate owned representations |
| DAG | `build_dag` → deterministic topological sort | name map, parent/child vectors, and heap ordering for every node | compact indexed DAG with the same duplicate/cycle/forward-parent checks |
| Lower | lower every proof formula before replay; retain formula and variable-name maps | full lowered graph plus symbol table for all proof nodes | arena/compact lowering and exact parent borrowing |
| Leaves | exact name/provenance and role scan over problem; lower matched formulas and compare bounded equivalence | large problem scan and repeated lowering; anonymous leaves intentionally scan all formulas | exact name/provenance index and immutable lowered-form cache |
| Replay | clone each `Formula` in `parent_formulas`, then dispatch rule verifier | edge-proportional owned parent formulas | borrow/COW/arena parents without mutating shared state |
| Matching | recursive substitution, term positions, clause alpha maps, unification, CNF/AC normalization | term/position/vector allocation and bounded backtracking | rollback maps, borrowed paths, and copy-conscious substitution |
| Coordinator | private temp files + child process + response | per-candidate re-read/parse of unchanged problem and include snapshot | reusable read-only preparation only if isolation and trust remain proven |
| Bridge | owned source snapshots → bridge DAG/lowering → wire encode → checker | a second problem/proof ownership and parse layer plus the strict invocation that precedes it | shared borrowed representation or one exact snapshot that satisfies the trusted bridge checks |

The complete source-level hypothesis and semantic validation list is in
`hotspot_ledger.tsv`; it is not an implementation plan or proof.

## Strict/bridge/formal contrast

The bridge run executes the strict kernel first, then constructs an independent
wire-v1 request and invokes the pinned compiled runtime. It uses two fresh
processes per case and a 300-second outer limit. The pinned runtime has artifact
SHA-256 `5fef003798ae062135e8a0352ee9b9f0f207d9d5851a68903ae749adeee5ca67`,
Verus version `0.2026.12.06.d8ac11a`, clean source commit
`6ebf6185f360981b850e24ec746e17536636b0f5`, and the checked support status
`verified_decoded_ir_not_end_to_end_tptp`.

| Case | Load | Strict | Bridge prep | Search/lower | Encode | Verus | Bridge total | Trace total | Max RSS | Shadow |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| `BIO005+1` | 409.5 ms | 504.5 ms | 684.5 ms | 7.5 ms | <1 ms | 78.0 ms | 1,248.0 ms | 2,294.5 ms | 993.1 MiB | `certified_dag_ir` |
| `CSR025+5` | 1,085.0 ms | 1,435.0 ms | 429.5 ms | 3.0 ms | <1 ms | 97.0 ms | 2,322.0 ms | 5,083.5 ms | 1,638.8 MiB | `certified_dag_ir` |
| `LAT096-1` | 7.0 ms | 1,251.0 ms | 0 ms | 0 ms | 0 ms | 0 ms | 1,125.5 ms | 2,384.5 ms | 288.3 MiB | `unknown` (token ceiling) |
| `SWV380+1` | 2,468.5 ms | 42,107.0 ms | 0 ms | 0 ms | 0 ms | 0 ms | 4,777.5 ms | 49,411.5 ms | 906.1 MiB | `unknown` (filtered premise) |
| `REL027-3` | 17.0 ms | 7.0 ms | 0 ms | 28.5 ms | 8.0 ms | 76.5 ms | 131.0 ms | 157.0 ms | 26.5 MiB | `certified_dag_ir` (1,191 nodes) |
| J12 `ALG049+1` | 125.0 ms | 396.5 ms | 0 ms | 0 ms | 0 ms | 0 ms | 338.0 ms | 867.5 ms | 77.5 MiB | `unknown` (unsupported certificate) |

The named bridge stages do not fully account for `bridge_total`: snapshotting
occurs in `check_tptp_dag_profiled` before `dag_request_profiled` starts its prep
timer. The arithmetic gap is therefore a useful **snapshot/unlabelled host
bridge interval**: 478 ms for BIO, 1,793 ms for CSR, 1,126 ms for LAT, 338 ms for
ALG, and 4,778 ms for SWV380. REL has only an 18 ms residual. The exact work
inside that interval includes formatting/reparsing owned problem/proof
snapshots and pre-request setup; no part is assigned to the compiled checker.

Current bridge RSS is much larger than ordinary strict RSS: BIO 993.1 MiB
versus 486.6 MiB, CSR 1,638.8 MiB versus 1,109.8 MiB, and SWV380 906.1 MiB
versus 631.4 MiB. This is a reason to inspect ownership, not evidence for a
wire-size limit change.

The formal contrast also preserves scope boundaries:

- a strict certificate says the strict Rust kernel accepted the proof;
- a `certified_dag_ir` shadow checks only the decoded IR/selected supported DAG;
- `unknown` records representation or resource support boundaries;
- neither one certifies the trusted TPTP parser/lowering bridge end to end.

## Instruction and allocation profiles

`perf record` could not be used: `kernel.perf_event_paranoid=2` and the attempted
record was 0 bytes. `perf stat`, Callgrind, and heaptrack are kept separate from
ordinary strict times.

### `LAT096-1` Callgrind

The full strict `mrs-proover` profile recorded 11,857,475,597 instructions. The
visible self-attributed concentration is recursive
`apply_substitution_term`: 1,740,353,786 Ir (14.68%). Source annotation also
shows overlapping inclusive call-site work:

- 2.437 billion Ir from one substitution call site in atom/clauses and
  1.058 billion from its paired side;
- 966 million Ir through `clause_alpha_equiv::go`;
- 938 million Ir at recursive `collect_term_positions`;
- 199 million Ir cloning a term argument vector in `replace_term_at`.

These recursive inclusive totals overlap and must not be summed. They locate the
hot family rather than produce a unique call-tree percentage.

### `SWV380+1` perf counters

A profiling build completed the full load/strict path in 75.8877 instrumented
seconds and observed:

- 210.267 billion cycles;
- 369.590 billion instructions (about 1.758 instructions/cycle);
- 65.480 billion branches and 904.785 million branch misses (about 1.38%);
- 3.306 billion cache references and 358.028 million cache misses (about 10.83%
  of references in this event accounting);
- `VerifiedGood`.

`perf stat` does not assign these counters to functions. Structural telemetry
separately identifies 18,832 superposition, 28,630 AVATAR split, and 12,027
resolution nodes as the rule mix. The instrumented elapsed time is not used as
the strict performance baseline.

### `CSR025+5` heaptrack load-only

The release load-only path under heaptrack made 6,752,460 allocation calls,
reached 944.95 MiB peak tracked heap, and 1.03 GiB peak RSS including profiler
overhead. Its 4.60 s instrumented runtime is not compared with the 1.101 s
untraced load. The release trace did not retain useful source symbols, so the
source attribution is the loader's exact ownership graph: owned include source,
parsed include AST, merged formula sequence, problem AST, proof source, and
proof AST coexisting during load.

## Synthetic scaling

| Series | Size | Load ms | Fresh replay ms | Shared replay ms | Max RSS MiB |
|---|---:|---:|---:|---:|---:|
| Linear proof copies | 100 | 0.397 | 0.133 | 0.095 | 6.0 |
| Linear proof copies | 1,000 | 3.307 | 0.830 | 1.280 | 7.9 |
| Linear proof copies | 10,000 | 35.579 | 12.503 | 14.214 | 25.2 |
| Linear proof copies | 30,000 | 110.083 | 47.440 | 42.679 | 66.7 |
| Linear proof copies | 100,000 | 349.794 | 146.847 | 152.760 | 196.1 |
| Simple large problem | 1,000 | 0.502 | 0.310 | 0.252 | 6.5 |
| Simple large problem | 10,000 | 3.884 | 2.985 | 2.583 | 11.5 |
| Simple large problem | 50,000 | 22.305 | 16.169 | 14.728 | 35.3 |
| Simple large problem | 100,000 | 48.654 | 37.131 | 36.362 | 64.9 |

The simple DAG and problem series are approximately linear in this observed
range, but their per-formula complexity is deliberately low. At 100,000 linear
copies, the 6.48 MB generated proof reaches 196.1 MiB RSS. At 100,000 simple
problem formulas, the 2.89 MB generated problem reaches 64.9 MiB RSS. These
factors cannot be extrapolated directly to 74 MB CSR terms, 8,000-node ALG
formulas, AC search, or AVATAR state.

## Ranked optimization matrix

The matrix ranks **where to investigate**, not what to ship. A production change
requires focused differential tests, the mandatory workspace gates, and any
additional formal/assurance work implied by the trust boundary.

| Rank | Candidate | Expected target | Risk / prerequisite |
|---:|---|---|---|
| 1 | Reuse one exact immutable problem preparation across multiple private candidates | Setup-dominated SWV486/MED/HWV/CSR/BIO | High: candidate-state noninterference, immutable hashes, cancellation/deadline, and process-isolation equivalence |
| 2 | Borrow/COW/arena parent formulas | Large DAGs and all replay rules | Medium-high: no aliasing/mutation leakage; exact fresh-symbol and pedigree behavior |
| 3 | Copy-conscious recursive substitution and position matching | LAT, AC and superposition | High: orientation, alpha hygiene, AC fallback, exact bounded-step exhaustion |
| 4 | Exact premise-name/provenance index and lowered-form cache | Large problem closures | Medium: duplicate names, anonymous fallback, role and selection-order equivalence |
| 5 | Remove bridge re-snapshot/reparse while retaining an exact trusted snapshot | BIO/CSR/SWV/ALG bridge contrast | High: this is in the unverified TPTP bridge and affects formal request identity |
| 6 | Fuse DAG/lowering/symbol walks into compact indexed structures | Very large proof archives | Medium: deterministic order, cycle/duplicate/forward-parent rejection, symbol arity checks |
| 7 | Exact normalization/AC setup memoization | LCL, GEO and AC families | High: cache key, variable hygiene, stale-state and step-budget equivalence |
| 8 | Reduce staging duplication/copies | Candidate handoff | Low-medium: current 20–37 ms staging is secondary; preserve hashes, cleanup and read-only lifetime |
| 9 | Producer-emitted exact superposition/AC replay witnesses | Difficult term search | Medium-high: witnesses are hints only; invalid evidence must fall back or fail under the same policy |
| 10 | Raise verifier resource ceilings | None supported by this study | Not recommended: an acceptance/assurance policy change, not a demonstrated optimization |

`optimization_matrix.tsv` contains the full evidence and required differential
validation for each row.

## Validation and reproduction

The result README contains the exact command sequence, external archive layout,
artifact map, and pinned-runtime build command. Raw external archives and large
profiler traces are intentionally not committed. Each retained input source has
a byte size and SHA-256 digest, and the bridge/measurement binaries and formal
runtime have hashes in their environment files.

This report does not establish that a candidate optimization is faster in a
cooperative campaign, under CASC hardware, or across a held-out corpus. Any such
claim requires a separate paired, strictly audited experiment and the repository
CASC policy. No resource limit, wire limit, supported-rule set, or formal support
manifest was changed as part of this study.

For the final study stage, the following Nix-wrapped gates passed with no Cargo
warnings or errors: `cargo check`, `cargo clippy --all -- -D warnings`,
`cargo fmt --all --check`, and `cargo test --workspace`. The diagnostic also
passed its focused Clippy build, all changed shell scripts passed `bash -n`, and
the retained TSV files have consistent per-file field counts. Focused checks
were recorded as supplemental evidence, not substitutes for the base gate.
