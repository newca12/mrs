# Codex TPTP v10.0.0 rating-0.0 30-second rerun (2026-12-14)

> **2026-12-18 status update:** this page is a historical system-4 observation,
> not the current rating-0 coverage reference. A fresh-binary 30-second run plus
> a fixed-runner 240-second rerun of its 617 misses now gives 2,434 unique raw
> refutations and 2,413 strict `VerifiedGood` problems on the same 2,641 names;
> 207 remain unresolved in that residual run. See the
> [pipe-fix recovery and residual-resweep report](codex-tptp-v10-pipefix-recovery-2026-12-18.md).
>
> **Historical verdict:** major coverage improvement, but not yet a causal or
> competition claim.
> The new 30-second Codex run on the 2,641-problem classical CNF/FOF rating-0.0
> cohort found **2,022 raw decisive answers**, including **2,020 rows with
> `VerifiedGood` kernel verdicts**, with no `VerifiedBad` rows. Against the
> immediately preceding `mrs-0.3.0-g0dc4c46` 30-second run it gives **85 gross
> gains and 14 losses, for a net gain of 71 solves (+2.69 percentage points)**.
> Against the older `mrs-0.2.3-gca16b8f` run it gives a **+120 net solve gain**.

## Scope and provenance

The external source database was:

```text
/home/hack/CODEX/codex-tptp-v10.0.0.db
SHA-256: 395c34ea3d36b56b465a0ae976c7b8018566341dac1b4622
```

The exact run inventory is available in the database. The new campaign was
recorded as:

| Field | Value |
|---|---|
| System | `mrs-0.3.0-g999ae4d` |
| Producer commit | `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b` |
| Hardware | 16 physical / 32 logical CPUs, 128 GiB RAM; 8 workers/job |
| Parameters | `TPTP v10; generic casc schedule; casc; 8 workers; jobs=2 [verify-mode=kernel]` |
| Timeout | 30 seconds |
| Population | 2,641 classical CNF/FOF problems with TPTP header rating exactly `0.0` |
| Kernel mode | strict, with runtime proof self-check |

## Main result

The database inventory for `system_id = 4`, `timeout = 30` was:

| Raw status | Count | Kernel verdict | Count |
|---|---:|---|---:|
| `Unsatisfiable` | 1,332 | `VerifiedGood` | 1,332 |
| `Theorem` | 690 | `VerifiedGood` | 688 |
| `Theorem` | — | `Unknown` | 2 |
| `Timeout` | 574 | — | — |
| `GaveUp` | 45 | — | — |
| **Decisive raw answers** | **2,022** | **Strict `VerifiedGood`** | **2,020** |

The two remaining `Unknown` rows, `LCL674+1.005` and `LCL686+1.005`, were
runtime-certified by MRS self-check but timed out in the external kernel-audit
step. There were **zero `VerifiedBad`** decisive rows.

## Comparison with the preceding 30-second campaign

The immediate baseline is `mrs-0.3.0-g0dc4c46` (`system_id = 2`, timeout 30):

| Metric | `g0dc4c46` | `g999ae4d` | Delta |
|---|---:|---:|---:|
| Attempted | 2,641 | 2,641 | 0 |
| Raw decisive answers | 1,951 (73.87%) | **2,022 (76.56%)** | **+71 (+2.69 pp)** |
| Strict `VerifiedGood` | 1,944 | **2,020** | **+76** |
| Kernel `Unknown` | 7 | **2** | -5 |
| `VerifiedBad` | 0 | **0** | 0 |
| `Timeout` | 688 | 574 | -114 |
| `GaveUp` | 2 | 45 | +43 |

This is a major improvement in absolute coverage. It is also a match of **85
gross gains against 14 losses**, not a 71-row gain on its own:

| Status transition relative to `g0dc4c46` 30-second rows | Count |
|---|---:|
| Old `Timeout` -> new `Unsatisfiable` | 73 |
| Old `Timeout` -> new `Theorem` | 12 |
| Old solved -> new `Timeout` | 8 |
| Old solved -> new `GaveUp` | 6 |
| **Gross gains** | **85** |
| **Gross losses** | **14** |
| **Net gain** | **71** |

The division split of the 85 gains and 14 losses was:

| Division | Gains | Losses | Net |
|---|---:|---:|---:|
| FEQ | 35 | 2 | +33 |
| UEQ | 7 | 0 | +7 |
| EPU | 29 | 12 | +17 |
| FNE | 14 | 0 | +14 |
| EPR | 0 | 0 | 0 |

The largest gain clusters were:

| Domain | Gains | Main result of the gains |
|---|---:|---|
| COL | 19 | Combinator-reduction and combinatory-logic solve cluster |
| RNG | 18 | Ring-theory formulas |
| HEN | 17 | Henkin formulas |
| BOO | 7 | Boolean-algebra formulas |
| MGT | 6 | Management-formulas subset |
| LCL | 3 | Logic-calculus formulas |
| ALG | 3 | Algebra formulas |
| CAT | 2 | Category-theory formulas |
| NLP | 2 | Natural-language logic formulas |
| PUZ | 2 | PUZ formulas |
| Other | 6 | KRS, ANA, GRP, SWV, SWX, SYN |

The 14 losses were concentrated in SYN (7), with one loss each in GEO, KRS,
LCL, NUM, PUZ, REL, and SWB. The exact names are:

- SYN: `SYN063+1`, `SYN375+1`, `SYN377+1`, `SYN400+1`, `SYN917+1`,
  `SYN932+1`, `SYN933+1`
- Other: `GEO218+3`, `KRS168+1`, `LCL668+1.001`, `NUM017-2`, `PUZ030-2`,
  `REL009+2`, `SWB005+2`

## Comparison with the previous long-run baseline

The older `g0dc4c46` run at 600 seconds is not a speed baseline; it used the
same 30-second population but a 600-second limit. Nevertheless, its result gives
useful context:

| Metric | `g0dc4c46` 600 s | `g999ae4d` 30 s |
|---|---:|---:|
| Raw decisive answers | 2,036 | 2,022 |
| Raw solve rate | 77.09% | 76.56% |
| Strict `VerifiedGood` | 2,017 | 2,020 |
| Kernel `Unknown` | 19 | 2 |
| `VerifiedBad` | 0 | 0 |

The new 30-second campaign therefore reaches **99.31% of the old run's raw solve
count** and already exceeds it by **3 strict `VerifiedGood` rows**. By division,
the old 600-second row and new 30-second row are:

| Division | Old 600 s solved | New 30 s solved | Delta |
|---|---:|---:|---:|
| FEQ | 244 | 268 | +24 |
| UEQ | 249 | 254 | +5 |
| EPU | 723 | 722 | -1 |
| FNE | 817 | 775 | -42 |
| EPR | 3 | 3 | 0 |

This comparison is especially useful as a ceiling context, not as proof of a
30-second source-only speedup: the hardware and schedule parameters differ.

## Comparison with the older 0.2.3 sweep

The database also retains `mrs-0.2.3-gca16b8f` on the exact 2,641-name set:

| Metric | `mrs-0.2.3-gca16b8f` | `mrs-0.3.0-g999ae4d` | Delta |
|---|---:|---:|---:|
| Raw decisive answers | 1,902 | **2,022** | **+120** |
| Strict `VerifiedGood` | 1,897 | **2,020** | **+123** |
| Kernel `Unknown` | 5 | 2 | -3 |
| `VerifiedBad` | 0 | 0 | 0 |
| `Timeout` | 680 | 574 | -106 |
| `GaveUp` | 59 | 45 | -14 |

This sweep is the least controlled comparison: it differs in source build,
wrapper, hardware mode, memory policy, and schedule. The 157 gross gains and 37
losses against this row are descriptive evidence only.

## Solve-time distribution

Among the 2,022 new decisive answers:

| Time bucket | Solved rows | Share of solved rows |
|---|---:|---:|
| `< 100 ms` | 1,511 | 74.73% |
| `100 ms - 500 ms` | 250 | 12.36% |
| `500 ms - 1 s` | 69 | 3.41% |
| `1 - 5 s` | 98 | 4.85% |
| `5 - 10 s` | 37 | 1.83% |
| `10 - 30 s` | 57 | 2.82% |

The median was about **50.18 ms**. The mean was 0.800 s, showing that the bulk
of the coverage is very fast while a smaller tail reaches the deadline.

## GaveUp and self-check interpretation

The new campaign has 45 `GaveUp` rows, divided in the telemetry as:

- **26** refutation candidates found by search but rejected by runtime strict
  self-check (`self_check=Rejected`);
- **19** search/GaveUp outcomes with no admitted candidate
  (`self_check=Unchecked`).

The increase from 2 to 45 `GaveUp` rows against `g0dc4c46` must not be read as
proof of worse search by itself. It includes explicit certification rejection,
and 37 old `Timeout` rows became `GaveUp` in the new run while 85 old `Timeout`
rows became decisive. It does show that the new campaign cannot be reduced to a
simple raw solve-count gain: certificate admission and search admission are both
visible in the new telemetry.

## Methodological limits

1. **No causal code-only claim:** The `g0dc4c46` vs `g999ae4d` comparison is
   unpaired and also differs in hardware memory and schedule metadata.
2. **No official-score claim:** This is a rating-0 diagnostic subset of Codex,
   not a CASC division score and not the complete TPTP corpus.
3. **No promotion claim:** No randomized paired campaign, held-out set, or
   repeated replicate was used for schedule or route promotion.
4. **No complete audit claim:** Runtime strict self-check and 2,020 external
   `VerifiedGood` rows are strong, but two exact-name `Unknown` rows remain in
   the external audit inventory.
5. **No source-binary-only claim:** Hardware profile, job count, wrapper,
   memory policy, and binary revision all changed across the broad sweeps.

## Conclusion

Yes: for the 2,641-problem 30-second rating-0.0 cohort, the improvement is
massive in practical coverage terms: **71 net solves above the immediately
preceding 30-second campaign, 85 gross gains, +76 strict `VerifiedGood` rows,
and 2,020 strict solves**. The 30-second result also reaches the old
600-second campaign to within 14 raw solves and already exceeds that campaign's
strict `VerifiedGood` count.

The result is strong enough to justify promotion of this work as a likely
large search/route improvement, but it is not enough to declare causality or
CASC-wide superiority. The correct next test is one frozen-hardware,
frozen-binary randomized paired campaign using the same 2,641-name manifest,
with the baseline and candidate in randomized order, two or more pairs, and
strict proof outcomes retained for every row.
