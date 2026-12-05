# LCL002-1: team challenge for a verified refutation

> **Challenge baseline:** `challenge/lcl002-1`
> **State:** no MRS configuration in the consolidated study has proved the
> problem. This is a research challenge, not a result claim.

## Mission

Find a search configuration or a sound implementation improvement that makes
MRS refute `LCL002-1`, then validate the emitted proof independently. Teams can
also make a measurable step toward the proof by safely improving memory
behavior, isolating an avoidable search cost, or advancing the tracked proof
chain. A raw SZS status or a larger processed-clause count alone is not a
solution.

## The problem and current evidence

`LCL002-1` is the three-clause, equality-free Meredith problem
`AN-CAMeredith => AN-1`, rated 0.00 in TPTP v9.3.0. The standalone TPTP
v10.0.0 input is committed at
`docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p` (SHA-256
`1e60ce318bcec34ae62e068a53e0a3b43953c546fcb4877a2e06e120ecb2ed08`). E and
Vampire solve it quickly; E's archived derivation has 132 clauses on the path to
the empty clause.

What the studies establish so far:

- E's `SelectMaxLComplex`-family selection makes the problem tractable for E;
  selection-less and `SelectComplex` ablations do not. The exact counts depend
  on the E weight function; the ablations and their commands are in
  `docs/research/lcl002-s8-experiments.md` and the archived remediation study.
- MRS can derive supplied local parent pairs from E's derivation in
  milliseconds (`pair22.p`, `pair26.p`). The unresolved gap is the search
  trajectory, not those individual inference steps.
- No MRS run in the study has emitted a refutation. The best WSL dump contains
  96/132 E clauses; its first missing exact clause is `c_0_41`, which has more
  general subsumers in the generated set. Thus exact-clause coverage can hide
  useful generalizations.
- MaxLComplex and its active-partner positive-literal experiment are present
  but opt-in. The 240 s asymmetric s1 run timed out at 2,064 processed /
  176,950 generated; it did not improve on the earlier no-asymmetry mixed-queue
  observation (4,265 / 135,990). Do not treat the asymmetry as established or
  enable it by default.
- An 18-problem CASC-30 default-path screen (six each from FNE, FEQ, and UEQ)
  matched the pre-change binary's raw statuses exactly: 2 `Theorem`, 16
  `Timeout`. Its mean processed rates were also effectively identical. The
  local harness had no answer table, so this was not certification evidence.
- Remediation experiments show potentially useful instrumentation, but not a
  finished fix. Their current, bounded results are summarized below and in the
  experiment log.

`docs/research/lcl002-tools/reference/LCL002-1.p` is E's annotated TSTP proof
transcript, including input and derived clauses; it is not the standalone
benchmark input (SHA-256
`bbb12be06e6a813286aa797ce579e97ef92aef2d75d3c4a7546b49f2b51ae8bf`). The E
derivation is also preserved as `reference/LCL002-1.s` (SHA-256
`4fb5f03168ae9d785442749e49432110536c2de4b35aadb003cdc48842e5472f2`).
`chainmatch`, `ancestry`, `order`, and `subsumers2` in the same directory help
measure progress and distinguish a missing exact clause from a selected
subsuming clause.

## Baseline branch and contents

This branch was created from the local `main` at `bfb28a3` (then three commits
ahead of `origin/main`) and consolidates the LCL002 work from the prior branches:

| Source work | Included material |
|---|---|
| `2f6127c` | renamed-pattern cache for subsumption |
| `888cce8` | opt-in stored open steps; remains off by default |
| `975865a` (integrating the diagnostic work from `d89dab0`–`af1d2ec`) | selection/AVATAR overrides, clause dumps, and experiment log |
| `c46128c` | standalone chain tools, engine-check problems, E proof |
| `0267929`, `8462d44` | MaxLComplex study plan and selection implementation/tests |
| `8a005ea` | opt-in active-partner resolution-asymmetry diagnostic |
| `7080427` | pattern-cache bound, generated-SR hook, LRS age-reserve change, review |

The old feature, diagnostic, research, and remediation branches are preserved;
they were not deleted or rewritten. This branch is the single source of truth
for team work. The original remediation-branch experiment log is retained as a
historical snapshot in `docs/research/archive/`.

At preparation time the challenge branch is local and unpushed. To make it
available to other machines, the repository maintainer must publish
`challenge/lcl002-1` and distribute the companion non-Git resource archive.

This is an experimental challenge baseline, not a production/default schedule.
It includes the remediation branch's LRS age-reserve defaults (20% for
`AgeWeight`, 25% for `MultiQueue` with an age queue). Set
`MRS_LRS_AGE_RESERVE=0` when a team needs the old zero-reserve control; record
the variable in every run.

## What the remediation screen found

These are short local diagnostics, not paired promotion evidence. All LCL002
runs below ended in `Timeout`; none reached the memory ceiling in the stated
4,000 MB profile.

### Pattern-cache bound

The remediation branch's 32,768-entry clear-all policy cleared the
`pattern_renames` cache **559 times in 120 seconds** in an s8 run: 992 processed
/ 126,516 generated. An uncapped comparison processed 1,224 / 164,464; that
comparison was a single screen, not a matched replicate. A temporary
1,048,576-entry cap had no clears in 120 seconds and processed 1,250 / 168,040.
It did not reach the larger cap, so it does not establish long-run memory
safety. The exact historical 2.5 GB allocation has not been traced directly to
this cache; the size arithmetic is a hypothesis, not proof of attribution.

**Challenge implication:** test the cap invariant and cache-clear correctness,
instrument high-water marks/hit rate, and compare a bounded policy with the
32K, 1M, and uncapped screens. A larger cap or an eviction policy may preserve
reuse while still preventing unbounded growth.

### Generated-clause subsumption resolution

Two same-binary 60-second s8 pairs measured the remediation hook off vs. on:
mean 756 vs. 804 processed and 76,304 vs. 84,224 generated (+6.3% / +10.4%).
Retained terms rose by about 16% with it. An s1 mixed-queue screen also showed
more processed clauses with the hook on, but the inspected E-chain clauses were
selected at the same positions and the run still timed out.

**Implementation caveat:** `MRS_EXP_NO_GEN_SR=1` currently sets
`max_subsumption_resolution_literals=Some(0)`. Other width-gated SR paths read
that value too, so this is broader than a generated-clause-only bypass. Goal 2
asks teams to separate those effects before interpreting the gain.

### LRS age reserve

For s1 with a 2:1 weight/age queue and AVATAR off, two 60-second pairs averaged
1,427 processed / 47.5k generated with the default 25% age reserve, versus
1,538 / 57.7k with `MRS_LRS_AGE_RESERVE=0`. A dump-based check selected
`c_0_18`, `c_0_22`, `c_0_23`, and `c_0_26` at the same given-clause positions
under both settings. This screen found no chain advance from the reserve and
lower throughput; it does not justify a default change.

## Testable goals

Each goal is an independent milestone. Teams should state which goal their
submission addresses and attach evidence for that goal.

### Goal 0 — Reproducible baseline

**Task:** Rebuild this branch, run the control configuration, and record the
exact TPTP input, binary, host, memory limit, and experiment environment.

**Done when:** another team can run the same command and identify the same SZS
outcome and the same resource stop. Use at least two randomized paired blocks
for a candidate/control comparison; a single run is only a diagnostic.

### Goal 1 — Bound memory without cache-thrash

**Task:** Test `pattern_renames` bounds or eviction strategies. Add a test that
forces eviction/clear and proves the subsumption answer is unchanged. Record
cache size, hit/miss/clear counts, peak RSS, and processed/generated clauses.

**Done when:** the cache has a tested hard bound, a 10-minute run stays within
the declared resource profile without allocator abort, and the selected policy
avoids the repeated-clear behavior of the 32K screen. Compare throughput on
the same host; explain any material tradeoff rather than hiding it.

### Goal 2 — Isolate generated-clause SR

**Task:** Make any generated-clause SR bypass independent of the global SR
width cap. Add tests proving that disabling this one path leaves given-side,
backward, and other SR paths unchanged. Measure the path on LCL002 with paired
runs and record memory as well as throughput.

**Done when:** the effect is attributable to generated-clause SR alone, is
repeatable across two paired blocks, and does not lose proof-chain coverage.
Do not promote a generated-clause SR default from the short throughput screen.

### Goal 3 — Explain or advance the search frontier

**Task:** Vary one factor at a time: queue policy, LRS age reserve, AVATAR, and
literal selection. Use `MRS_DUMP_GENERATED` / `MRS_DUMP_GIVEN` and the bundled
chain tools to identify whether an E step was never generated, not selected,
removed by subsumption, or replaced by a useful generalization.

**Done when:** a run advances beyond the known `c_0_41` break, or supplies a
replayable explanation showing how a selected general clause continues that
proof path. Clause count alone is not chain progress.

### Goal 4 — Validate MaxLComplex semantics and asymmetry

**Task:** Compare MRS's `MaxLComplex` decisions against E's documented/source
semantics, including maximality, pure-variable/ground preferences, and
all-positive fallback. Test `MRS_EXP_RESOLUTION_ASYMMETRY=1` separately from
selection, then together, with paired runs.

**Done when:** tests establish the intended inference side conditions and
repeated runs show a real chain or solve improvement without altering default
schedules. The current implementation is experimental; it is not yet a full
claim of E equivalence.

### Goal 5 — Produce a strict, end-to-end refutation

**Task:** Derive an empty clause for the original problem, emit its complete
proof, and validate it with the independent strict verifier against the same
TPTP library.

**Done when:** MRS emits `% SZS status Theorem for LCL002-1`, the proof body is
present, and `mrs-proover --strict --problems-dir "$TPTP/Problems" proof.p`
returns `VerifiedGood`. A raw status, an omitted proof, an AVATAR-conditional
empty clause, or `Unknown` does not count.

## Safe and comparable run protocol

The WSL host reported about 7.9 GB available during the remediation screen. To
avoid OOM, run one search at a time with the safe screen profile below; reduce
the cap if the host has less headroom. Extended runs must still have an explicit
resource limit.

```bash
git submodule update --init --recursive
nix develop -c cargo build --release --bin mrs

# The challenge branch includes this single problem; set TPTP to its root.
export TPTP="$PWD/docs/research/lcl002-tools/input"
P="$TPTP/Problems/LCL/LCL002-1.p"
(ulimit -v 10485760
 MRS_MAX_MEMORY_MB=4000 MRS_EPR_GROUND=0 \
   target/release/mrs --strategy 8 --workers 1 --time 60 "$P")
```

For chain diagnostics, add explicit dump paths:

```bash
(ulimit -v 10485760
 MRS_MAX_MEMORY_MB=4000 \
 MRS_DUMP_GENERATED=/tmp/lcl002-generated.tsv \
 MRS_DUMP_GIVEN=/tmp/lcl002-given.tsv \
 target/release/mrs --strategy 8 --workers 1 --time 60 "$P")
```

Every submission should retain the raw stdout/stderr and report:

- branch/commit and clean/dirty state;
- SHA-256 of the binary and input problem; TPTP release;
- host, worker count, time/memory/address-space limits, and all `MRS_*` flags;
- SZS status, proof presence, processed/generated/passive counts, retained
  terms/proof clauses, peak memory, and resource reason;
- paired arm order, each replicate's result, mean/range, and chain coverage;
- strict proof-verification output for every purported solution.

Use the strict verifier, not raw SZS output, for the solution leaderboard. Keep
all strategy changes experimental until paired evidence and the workspace gates
support promotion. `cargo check`, Clippy with `-D warnings`, `cargo fmt --all
--check`, and `cargo test --workspace` are required for code submissions.

## Team submission and scoring

Teams should branch from `challenge/lcl002-1`, keep one hypothesis per change,
and submit a commit plus a short report and a `tar.gz` of non-git run artifacts.
Do not rewrite or delete the preserved source branches. The repository branch
contains the source, input, proof, tools, study, and acceptance criteria. The
companion `lcl002-team-challenge-2026-12-05.tar.gz` carries non-Git run artifacts
and historical raw data; it contains no Git bundle.

Priority order:

1. **Verified solution:** strict `VerifiedGood` proof of the original problem.
2. **Proof-path progress:** generated/selected a later ancestor or demonstrated
   the sound use of a general subsumer, with reproducible logs.
3. **Safe search improvement:** bounded memory or attributable throughput gain
   without a chain-coverage loss.

Raw statuses and single-run throughput are useful diagnostics, not challenge
wins or CASC score evidence.
