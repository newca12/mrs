# CASC-J13 UEQ active pre-phase campaign (2026-12-09)

> A supplemental 400-problem CASC-J13 UEQ campaign ran with active pre-phase
> routing on 2026-12-09–10. The dirty producer was
> `prephase-lcl-fne-route` at `16e7e12c`; the bundled strict audit recorded
> **149 `Unsatisfiable`**, **149 `VerifiedGood`**, 0 `VerifiedBad`, 0 `Unknown`,
> and 0 proof omissions. This is a same-host, different-build observation, not a
> paired estimate of the pre-phase effect: 11 problems were gained and 6 were
> missed relative to the November 23 run, for a net +5 solves.

## Configuration and provenance

| Attribute | Value |
|---|---|
| Artifact | `~/campaign-casc-j13-fne-prephase-lcl-ueq-route-active-J1-99-20261209` |
| Producer run | `mrs_bench_20261209_194414_d24446e7` |
| Edition / division | CASC-J13 / UEQ, 400 problems |
| Prover adapter | `mrs` (`--systems mrs`), not `mrs-starexec` |
| Routing | Active (`MRS_PREPHASE=1`, no `--auto-schedule`, no explicit schedule) |
| Hardware profile | `MRS_HARDWARE=casc`, 8 requested workers, 180 s CASC-J13 limit |
| Host | `teenf9901`, 16 physical cores, 128,019 MB RAM |
| Effective memory | 108,816 MB reported under `casc` (`mem_unrepresentable=1`) |
| Sharing / jobs | disabled / `jobs=1` |
| Producer revision | `16e7e12cb7536f7af140e7585f8b14d7223cd43f`, dirty tree |
| Producer binary SHA-256 | `9dae6c84dc16c26c69ccf7268985cec5de00a50a92e20fac2ce62f142e511af8` |
| Run CSV SHA-256 | `a9ae11679b0721ff910dba5358c32ea19adfdaca94ce5d6f0f0d24fbd633d3d9` |
| Audit corpus SHA-256 | `b74bdfad012a77cb9f16227a3478c8cbf710e53191a8327dc7d35ce4597f727b` |

The corpus digest matches the November 23 CASC-J13 full-campaign audit identity.
The local `mrs` adapter omitted a schedule when `MRS_PREPHASE=1`, so all 400
rows replaced their initial schedule with the routed plan. Every row selected
`ueq-completion` and reported:

```text
strategy_ids=0:4;1:8;2:12;3:11;4:2;5:14;6:15;7:1
```

## Results

| Raw status | Count |
|---|---:|
| `Unsatisfiable` | 149 |
| `GaveUp` | 16 |
| `Timeout` | 235 |
| `Error` | 0 |

The strict audit applied to all 149 refutations and returned 149 `VerifiedGood`,
0 `VerifiedBad`, 0 `Unknown`, 0 verifier timeouts, and 0 proof omissions.

## Comparison with the November 23 run

The November 23 campaign on the same host produced 144 `Unsatisfiable` and
strictly verified all 144. Both archives use the same audited corpus digest, but
the producer revisions, wrapper, audit binaries, and intervening engine changes
differ. This is therefore an unpaired observation, not a controlled attribution
to active routing.

| Outcome | Count |
|---|---:|
| Common solves | 138 |
| December-only solves | 11 |
| November-only solves | 6 |
| Net | +5 |
| December `VerifiedGood` | 149 |

December-only solves:

- `GRP181-2`
- `LAT152-1`
- `LAT154-1`
- `LAT157-1`
- `LCL024-10`
- `REL027-1`
- `REL032-2`
- `REL034-1`
- `REL035-1`
- `REL036-1`
- `REL044-1`

November-only solves not reproduced:

- `GRP178-2`
- `GRP181-1`
- `LAT168-1`
- `REL016-10`
- `REL022-2`
- `REL024-2`

Across the 138 common solves, aggregate archived wall time changed from
4,652.589 s in November to 4,303.580 s in December. This is descriptive timing
evidence only; the runs were not paired and the problem-level schedule behavior
is clock-sensitive.

## Interpretation

The result establishes that active routing through `ueq-completion` is viable on
all 400 CASC-J13 UEQ problems and that every emitted refutation in this run
passed strict verification. It does not establish that pre-phase caused the
+5 total: the branch also changed subsumption internals and was audited with
newer tooling, while 17 problem names changed status across the two runs.

Promotion requires paired cooperative runs under the repository replication
policy, with the same producer and audit artifacts and randomized arm order.
The 149/400 result is a supplemental high-water observation, not a replacement
canonical 8-core baseline or a causal schedule-performance claim.
