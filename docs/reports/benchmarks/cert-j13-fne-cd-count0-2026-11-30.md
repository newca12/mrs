# CASC-J13 FNE CD count-0 campaign (2026-11-30)

> **Summary:** A 100-problem CASC-J13 FNE run with condensed detachment enabled
> and lemma handoff disabled produced 39 raw `Theorem` results. A strict audit
> first reported 30 `Unknown` results because its TPTP include root was missing.
> Re-auditing the same run against the packaged CASC-J13 problem/Axioms tree
> certified all 39 proofs: 39 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown`.
> This is a no-handoff control, not a result for the 25-lemma policy or a
> comparison against CD-off.

## Search results

The campaign covered the full 100-row FNE roster from `casc-j13`, using its
official 180-second limit, one job, eight workers, and disabled cross-strategy
sharing:

| Raw outcome | Count |
|:---|---:|
| `Theorem` | 39 |
| `GaveUp` | 16 |
| `Timeout` | 45 |
| **Total** | **100** |

The environment enabled `MRS_CONDENSED_DETACHMENT=1` with
`MRS_CD_LEMMA_COUNT=0`. Thus CD ran, but no lemmas were selected or transferred;
`MRS_CD_LEMMA_HANDOFF_MS=1000` had no effect with the count set to zero.

The CD pre-pass recognized 26 problem shapes. Its stop reasons were:

| Stop reason | Count |
|:---|---:|
| `deadline` | 23 |
| `max_facts` | 1 |
| `facts_exhausted` | 2 |
| `refutation` | 0 |

Therefore none of the 39 refutations came directly from CD. They were found by
the later search pipeline after the pre-pass. In the 37 LCL rows, six were
strictly verified: `LCL370+1`, `LCL373+2`, `LCL382+1`, `LCL390+2`,
`LCL688+1.001`, and `LCL982+1`.

## Strict-audit correction

The campaign's original audit reported 9 `VerifiedGood` and 30 `Unknown`. Those
30 rows all had include-load errors: 10 referenced `CSR002+2.ax`, 7
`CSR004+0.ax`, 1 `GEO007+0.ax`, 7 `KRS001+0.ax`, and 5 `NUM009+0.ax`. The audit
process did not receive the campaign's packaged TPTP root.

I reran **only the strict audit**, using the same archived `run.csv` and the
packaged tree at `crates/mrs-bench/problems/casc-j13` for both problem and
include lookup. The corrected result is:

| Applicable refutations | `VerifiedGood` | `VerifiedBad` | `Unknown` |
|---:|---:|---:|---:|
| 39 | **39** | 0 | 0 |

The re-audit identity records `run_csv_sha256` `c8fc41ebe473436cd04049e8251ba046a59bd3ac4dc3d83baa8e5c9b82520ef9` and problem-corpus SHA-256
`b74bdfad012a77cb9f16227a3478c8cbf710e53191a8327dc7d35ce4597f727b`. The
identity records the packaged TPTP path, but not a separate digest of its full
`Axioms/` tree. The producer did not record a digest for its copied problem
tree, so byte identity with the remote producer copy is not established by this
re-audit. The corrected audit artifacts are under
`/tmp/opencode/casc-j13-fne-cd0-reaudit-packaged-20261130/`; the campaign's
original artifacts were not modified.

## Configuration and limitations

| Attribute | Value |
|:---|:---|
| Campaign artifact | `~/campaign-casc-j13-fne-c1-cd1000-cdlemma0-J1-99-20261130` |
| Run ID | `mrs_bench_20261130_155821_c016bdc3` |
| Producer commit / tree | `446fcb1`, `main`, dirty |
| Producer binary SHA-256 | `95a477f2dc82c1ba30f098e95fa77cc1be062a90ad6f440a9e8d17175dacb933` |
| Edition / limit | CASC-J13 FNE, official 180 seconds per problem |
| Search mode | `mrs-starexec`, `MRS_HARDWARE=casc`, 8 workers, `jobs=1` |
| Sharing / CD handoff | `MRS_SHARED_POOL_INTERVAL=0`, `MRS_CD_LEMMA_COUNT=0` |
| Host | `teenf9901`, Xeon Silver 4108, 32 logical CPUs, 128,019 MB RAM |

This is a single count-0 run, not a paired handoff comparison. The host reports
32 logical CPUs (16 physical in prior host records), rather than the canonical
eight physical CASC cores; its 128,019 MB RAM is also below the 128 GiB
allowance. Treat it as a strictly audited CASC-J13 observation, not a canonical
CASC score. Do not combine its 100 rows with the separate 202-problem LCL-202
cohort.
