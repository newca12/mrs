# CASC full-campaign reference point (2026-12-11, historical)

> **Historical reference:** these three campaigns document the last complete
> raw-emission benchmark point at producer commit
> `0dc4c46721e39fa73e872a63b4d1c55f9287872c` (Rust 1.100.1). They were
> superseded as the production/self-check reference by the
> [December 14/16 reference set](casc-2026-12-16-reference.md), but remain
> relevant raw-coverage and same-artifact comparison data. They are not official
> CASC scores or exact clean-worktree measurements: each campaign metadata
> record marks the producer tree as dirty. Report raw and strictly audited
> counts separately.

## Executive scorecard

| Campaign | Host / memory | Rows | Raw decisive answers | Strict `VerifiedGood` refutations | Residual strict results |
|:---|:---|---:|---:|---:|:---|
| CASC-J12 | `mtsdev02`, 8 physical cores, 95,979 MB RAM, 81,582 MB effective | 880 | **307** | **304** | 3 `Unknown`, 0 `VerifiedBad`, 6 ICU `ResourceOut`, 1 ICU `Error` |
| CASC-J13 | `mtsdev01`, 8 physical cores, 96,350 MB RAM, 81,897 MB effective | 800 | **252** | **243** | 8 `VerifiedBad`, 1 proof omitted, 0 `Unknown` |
| CASC-30 | `teenf9901`, 16 physical cores / 8 workers, 128,019 MB RAM, 108,816 MB effective | 1,101 | **336** | **333** | 1 `Unknown`, 0 `VerifiedBad`, 2 EPS `Satisfiable`/uncertified models, 3 ICU `ResourceOut` |

The CASC-J12 result includes FEQ, FNE, UEQ, and ICU. Its 800-problem core
(FEQ/FNE/UEQ) generated 303 raw refutations and 300 strict `VerifiedGood`
refutations, with 3 `Unknown`; the 80-row ICU division adds 4 raw/4 strict
refutations.

The CASC-J13 result includes FEQ, FNE, and UEQ only; EPU/EPS/ICU directories
are not part of this edition in the harness corpus.

The CASC-30 result includes all 6 divisions. It has 334 raw refutations plus 2
raw EPS satisfiable answers. The 334 refutations yielded 333 strict
`VerifiedGood` results and 1 `Unknown`.

## Division results

### CASC-J12 (`campaign-casc-j12-20261211`)

| Division | Rows | Raw decisive | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof omitted | Other |
|:---|---:|---:|---:|---:|---:|---:|:---|
| FEQ | 425 | 112 `Theorem` | 109 | 0 | 3 | 0 | 54 `GaveUp`, 259 `Timeout` |
| FNE | 75 | 48 `Theorem` | 48 | 0 | 0 | 0 | 11 `GaveUp`, 16 `Timeout` |
| UEQ | 300 | 143 `Unsatisfiable` | 143 | 0 | 0 | 0 | 8 `GaveUp`, 149 `Timeout` |
| ICU | 80 | 4 `Theorem` | 4 | 0 | 0 | 0 | 17 `GaveUp`, 52 `Timeout`, 1 `Error`, 6 `ResourceOut` |
| **Total** | **880** | **307** | **304** | **0** | **3** | **0** | |

The 3 FEQ `Unknown` rows are `GEO271+1`, `GEO275+1`, and `NUM842+2`. The ICU
`ResourceOut` rows are `CSE003+1`, `CSI007+1`, `EEE001+1`, `EEE003+1`,
`EEE009+1`, and `IPR003+1`; `IPR008+1` ended with a cause-unconfirmed SIGKILL.

### CASC-J13 (`campaign-casc-j13-20261211`)

| Division | Rows | Raw decisive | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof omitted | Other |
|:---|---:|---:|---:|---:|---:|---:|:---|
| FEQ | 300 | 70 `Theorem` | 62 | 8 | 0 | 0 | 55 `GaveUp`, 175 `Timeout` |
| FNE | 100 | 38 `Theorem` | 37 | 0 | 0 | 1 | 14 `GaveUp`, 48 `Timeout` |
| UEQ | 400 | 144 `Unsatisfiable` | 144 | 0 | 0 | 0 | 13 `GaveUp`, 243 `Timeout` |
| **Total** | **800** | **252** | **243** | **8** | **0** | **1** | |

This is a 252-raw/243-strict campaign, not a 251-raw/251-strict claim. The 8
FEQ `VerifiedBad` proofs are `MGT077+1`, `MGT078+1`, `MGT079+1`, `MGT080+1`,
`MGT082+1`, `MGT085+1`, `MGT086+1`, and `MGT090+1`. Each audit rejection is
leaf `cNN` does not match problem formula `distinct`: the source formula uses
`$distinct(...)`, while the proof leaves the expanded pairwise-inequality
conjunction. `KRS234+1` in FNE is a proof omission.

**Follow-up (2026-12-14).** The 8 rejections were a kernel/prover lowering
divergence, not unsound proofs. Commit `2ad7b2b0` (2026-11-25) made the
prover expand symbolic `$distinct(...)` to the pairwise-disequality conjunction
(`src/lowering.rs`) and exempted it from arithmetic interpretation
(`mrs-arithmetic`), but did not update the proof kernel, which kept lowering
`$distinct` to an opaque `$distinct` predicate atom
(`crates/mrs-proof-kernel/src/lowering.rs`). The expanded leaf therefore never
matched the cited problem formula. The kernel now expands FOF `$distinct` the
same way, charging each generated conjunct against `max_formula_nodes`.
Re-auditing the 8 archived proofs with the fixed strict checker
(`--strict --time 240`, the campaign audit budget) gives `VerifiedGood` for
all 8, including `MGT079+1` (~9 s); the two MGT controls that never cited
`distinct` (`MGT076+1`, `MGT088+1`) are unchanged. The November 23 campaign's
11 MGT proofs, classified `Unknown` then because the kernel refused to lower
the `$distinct` problem formula at all, also re-audit `VerifiedGood`. The
bundled `audit.csv` counts above are historical and unchanged; the post-fix
combined tally for this campaign is 251 `VerifiedGood` (243 + 8), with
`KRS234+1` still a proof omission. A fresh default-self-check run on
`MGT078+1` reports `self_check=Certified` and its proof re-audits
`VerifiedGood`. Regression tests: `symbolic_distinct_matches_its_pairwise_expansion`,
`certifies_symbolic_distinct_leaf_expansion`, and
`rejects_distinct_leaf_missing_a_pair` (UI-13).

Three FNE preparation jobs (`NLP260+1`, `NLP261+1`, `NLP262+1`) exited 124 at
prepare stage; they are not counted as strict proof failures.

### CASC-30 (`campaign-casc-30-20261211`)

| Division | Rows | Raw decisive | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof omitted | Other |
|:---|---:|---:|---:|---:|---:|---:|:---|
| FEQ | 400 | 112 `Theorem` | 111 | 0 | 1 | 0 | 43 `GaveUp`, 245 `Timeout` |
| FNE | 100 | 48 `Theorem` | 48 | 0 | 0 | 0 | 13 `GaveUp`, 39 `Timeout` |
| EPU | 100 | 17 `Unsatisfiable` | 17 | 0 | 0 | 0 | 23 `GaveUp`, 60 `Timeout` |
| EPS | 100 | 2 `Satisfiable` | 0 certified models | 0 | 0 | 0 | 52 `GaveUp`, 46 `Timeout` |
| UEQ | 300 | 153 `Unsatisfiable` | 153 | 0 | 0 | 0 | 8 `GaveUp`, 139 `Timeout` |
| ICU | 101 | 4 `Theorem` | 4 | 0 | 0 | 0 | 25 `GaveUp`, 69 `Timeout`, 3 `ResourceOut` |
| **Total** | **1,101** | **336** | **333 refutations** | **0** | **1** | **0** | 2 uncertified EPS models |

The sole refutation `Unknown` is `LCL894+1` in FEQ (AC-normalization replay
search limit). The EPS model answers are `PUZ028-3` and `PUZ028-4`; neither is
certified at the recorded strict audit. The 3 ICU `ResourceOut` rows are
`CSI008+1`, `CSI009+1`, and `DRO009+1`.

## Comparison with previous complete campaigns

The 2026-12-11 campaigns are reference observations, not paired or randomized
replications. Their score changes should not be attributed to a source change
or route change merely by comparing names and counts.

- **CASC-J12:** the 800-problem core generated 303 raw refutations versus 304
  in the November 23 replicate; strict `VerifiedGood` rose from the November 23
  post-fix combined 295 to 300, with 3 remaining `Unknown`. Including ICU gives
  307 raw/304 strict for the December 11 880-row campaign.
- **CASC-J13:** UEQ is 144/400 strict, unchanged by the active-pre-phase
  campaign, and FEQ/FNE retain 99 strict results total (62 FEQ, 37 FNE). The
  243-total strict count is lower than the November 3 253/253 count because of
  the 8 MGT `$distinct` audit rejections and 1 FNE omission; it is not a
  clean-quality gain over November 3.
- **CASC-30:** UEQ reached 153/300, FNE reached 48/100, and EPU reached
  17/100. Across refutations, December 11 has 333 strict `VerifiedGood` versus
  319 in the November 7–10 1,101-row campaign. EPS models are not included in
  that refutation comparison, and FEQ is 111 strict in December versus 112 in
  November 7.

## Provenance

| Campaign | Run ID | Producer binary SHA-256 | `run_meta.json` SHA-256 | `run.csv` SHA-256 | Audit CSV SHA-256 | Audit corpus SHA-256 |
|:---|:---|:---|:---|:---|:---|:---|
| J12 | `mrs_bench_20261211_104421_8184695d` | `f25a50b63c1abdd6a872711272a311ff5b3b6f34a9e41903ed0d341562d9ffc1` | `d796dff0fef4cc4e92504ae2fda9570d10ce003f081af66495f80a0cf368ade6` | `5e3562921bef95ec6a71921116b4f931fe116bb46015d851da8bd85e27687e65` | `7b8d71563c991c9451b4bbc125b9b655c135c0045cc8b2e48affce9c2223e388` | `1e1af6f42d180ccc56f92596632cb12790ad1d1779224bce93e0c09101228d3b` |
| J13 | `mrs_bench_20261211_103435_aefd6491` | `23067a1177033f3372abef9a78fd7fc602a0180cf6fc36f85f0cc2c9c6b8c424` | `83617b22bcd55c446bd9dc02f1238b5cee6b8fc03e2a1aca479ff55cee68e1c8` | `0e22ae2ea0d6d9f5bb60bd067501f81683ded38887b48c5a12768f91ef2e8f41` | `e95276ed946686f17e2bbfe470a3151e9cb59e239ad8c2778d430c4eb8993606` | `b74bdfad012a77cb9f16227a3478c8cbf710e53191a8327dc7d35ce4597f727b` |
| C30 | `mrs_bench_20261211_102301_ea47cb7b` | `d06980d507f89ff767c8ad06ee30f3326087c2fe514a2abfda02cfb75d3a9326` | `45535190dd61a020f9a2d43d6679ac62cc943fb2ceb74b9fa601935131a034f7` | `d78fb7ce9028d96bb112041131fc4c2241efec220c00829ca099e11f707d87d3` | `9d823d0ddc808be66ed75b8b86263941f58b27dcd2ca7775a26a66233c1b88e0` | `9a9cabd1a059f737c56353e01f7008597b96de7a312d0fb69559d8e15d77570a` |

Strict audit binaries: J12 `b4c86d7c0017bd20b5d68a7a1a3e89d47a52f24376832fd42b6582f7bfcc93ef`
(240 s, 4 jobs), J13 `5890512770ee9ec808855377f5416eeaf1e340b6ea8d00c9e71f0348686fb114`
(240 s, 4 jobs), C30 `a31e396ba38499557811c2dfb57414f2972ba8c710327cefc69a7ead7ae218d1`
(120 s, 8 jobs).

Local artifact directories:

- `/home/hack/campaign-casc-j12-20261211`
- `/home/hack/campaign-casc-j13-20261211`
- `/home/hack/campaign-casc-30-20261211`

All three campaigns used `mrs-starexec`, `MRS_HARDWARE=casc`, 8 search workers,
`MRS_SHARED_POOL_INTERVAL=0`, `jobs=1`, and active pre-phase routing as reported
by each problem's stderr. J12 and J13 used official 180-second budgets for
FEQ/FNE/UEQ; CASC-30 used 240 seconds for FEQ/FNE/UEQ, 120 seconds for
EPU/EPS, and 480 seconds for ICU. J12 ICU also used an official 600-second
wall approximation as recorded in `run.log`.
