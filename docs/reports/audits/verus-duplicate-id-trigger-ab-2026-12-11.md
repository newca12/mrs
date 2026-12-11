# Verus duplicate-ID trigger A/B

Date: 2026-12-11

Source: `d1d02f0e` (`main`)

Pinned verifier: `0.2026.12.06.d8ac11a`

Pinned Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`

## Question

Can an explicit trigger on the duplicate-node-ID invariant in
`check_dag_structure_with_work` reduce Verus verification cost without
weakening the negative mutation gate?

The candidate is proof-only. It changes no executable code, work-meter charge,
DAG decision, or mutation manifest.

## Environment and method

The experiment ran on the NixOS WSL development host (Intel i7-10610U, four
physical cores/eight logical CPUs). The checksum-verified pinned Verus Linux
asset was installed manually because the install script's rustup network fetch
was refused by the environment proxy. The Nix-provided Rust 1.100.1 installation
was registered under the Verus rustup toolchain name; `verus --version` reported
the pinned version and toolchain.

Focused runs used one CPU via `taskset -c 0`, Verus 1 thread, and a 300-second
process timeout:

```sh
verus --triggers-mode silent --num-threads 1 --rlimit 1000 \
  --verify-root --verify-function check_dag_structure_with_work \
  formal/superposition-checker/first_order_core.rs
```

The unchanged focused baseline failed at Verus's default rlimit, so rlimit 1000
was fixed for the three-repeat focused comparisons. This is a measurement
limit, not a proposed gate limit. An elapsed time below includes Verus startup
and verification; it is not Z3's reported CPU time.

Whole-file checks used the gate-style strict command:

```sh
verus --no-cheating --triggers-mode silent --num-threads 4 \
  --rlimit 60 formal/superposition-checker/first_order_core.rs
```

The runtime mutation check compiled an exact copy of the selected source with
the `first_order_core_resets_work_at_dag_first_order_resolution` edit already
recorded in `runtime_mutations.json`:

```sh
verus --no-cheating --triggers-mode silent --rlimit 60 \
  --num-threads 1 --compile MUTATED_SOURCE -o MUTANT_BINARY
```

A passing mutation compile is expected for this case; its executable must then
fail at the expected runtime assertion. The experiment stopped at compile when
Verus rejected the candidate source.

## Variants and focused results

| Variant | Change | Focused result |
|---|---|---|
| Baseline | Unchanged source | 44.018 / 44.781 / 44.091 s; loop note 27–28 s |
| B | Pairwise ensures quantifier with `#![trigger dag.nodes[j].id]` | Invalid trigger: `trigger group 0 does not cover variable i` |
| C | Pairwise ensures quantifier with triggers `dag.nodes[i].id, dag.nodes[j].id` | 44.720 / 42.519 / 43.475 s; no material improvement |
| D | Inner-loop invariant with `#![trigger dag.nodes[j].id]` | 26.745 / 27.623 / 27.211 s; loop note 10 s |
| E | D plus the valid pairwise-ensures trigger C | 26.521 / 26.490 / 26.874 s; no gain beyond D |
| F | D with `#![trigger dag.nodes[j]]`, omitting `.id` | 41.303 / 41.120 / 39.212 s; most of D's gain disappears |

D changed exactly this invariant in the duplicate-ID inner loop:

```diff
- forall|j: int| 0 <= j < prior as int
+ forall|j: int| #![trigger dag.nodes[j].id] 0 <= j < prior as int
```

D reduced focused wall time by approximately 39%, with disjoint baseline and
candidate ranges. It also made the focused command pass at Verus's default
rlimit (25.522 s), whereas the unchanged focused command exhausted its rlimit.
The `.id` projection is significant; triggering on the whole node is much less
effective.

## Promotion checks

Focused `--verify-root` results were not used as promotion evidence. The
candidate was checked against strict whole-file verification and the exact
runtime mutant that had motivated the investigation.

| Check | Baseline | D |
|---|---|---|
| Strict 727-item file, 4 threads, rlimit 60, two sequential runs | 69.196 / 70.621 s; 727/727 pass | 72.497 / 76.466 s; 727/727 pass |
| First-order-resolution work-reset mutant compile, 1 thread, rlimit 60, two sequential runs | 62.830 / 73.244 s; 727/727 verified, compile succeeded | 129.699 / 129.833 s; 726/727, outer duplicate-ID loop exhausted rlimit |

The D mutant failed at `check_dag_structure_with_work`'s outer loop. D's focused
loop finished in about 10 seconds, but in the mutant compile the same outer
obligation took roughly 79 seconds before exhausting its rlimit. Both baseline
mutant repetitions passed. Thus the focused success was not merely a small or
noisy win: the trigger worsened the whole-file mutation context enough to break
the negative gate.

## Decision

**Do not merge the trigger.** Variant D is rejected despite its strong focused
result because it makes the exact runtime mutation fail verification at the
existing rlimit, while the unchanged source compiles the mutant twice.

The experiment demonstrates a context-sensitive trigger anti-pattern:
`--verify-root --verify-function` does not faithfully represent the quantified
context of the complete mutant compile for this proof. It may be useful as a
cheap screen, but a candidate must be accepted or rejected by the strict
whole-file and affected-mutation checks.

This host did not reproduce the RHEL study host's baseline mutant instability:
the unchanged mutant passed 2/2 at rlimit 60. That result is local evidence,
not a claim that the RHEL observations were incorrect or that every host has
the same solver trajectory.

## Structural follow-up

The rejected trigger showed that the robust fix should preserve and reuse the
proof fact rather than add solver guidance. A later proof-only change carried
pairwise node-ID uniqueness for the already-checked prefix in the outer loop
invariant:

```verus
forall|left: int, right: int| 0 <= left < right < i as int
    ==> dag.nodes[left].id != dag.nodes[right].id
```

No executable code, work charge, solver limit, scheduler, or mutation manifest
changed. With that invariant:

- focused `check_dag_structure_with_work` at default rlimit passed in 29.885 s;
- the strict 727-item file passed at rlimit 60 in 85.801 s;
- the exact `first_order_core_resets_work_at_dag_first_order_resolution`
  mutation completed compilation and reached the expected runtime rejection at
  rlimit 60 in three consecutive runs: 98.750 / 94.142 / 96.983 s process wall.

This meets the local promotion criterion that the affected mutation pass at the
release limit without a trigger, limit increase, or isolation. It still requires
the Ubuntu CI gate to provide cross-host release evidence.

The trigger implementation was evaluated in a detached worktree and reverted.
The invariant-only structural fix remains as the candidate production proof
change; no solver limit, isolation policy, or mutation inventory changed.
