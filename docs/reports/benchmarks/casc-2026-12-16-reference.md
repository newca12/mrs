# CASC self-check reference point (2026-12-14/16)

> **Reference-policy status:** these three complete CASC campaigns are the
> current production/self-check benchmark reference set. They supersede the
> December 11 campaigns as the default reference for post-default-self-check
> raw and strict comparisons. They are not official CASC scores, clean-HEAD
> measurements, or paired performance evidence. All producer worktrees were
> dirty. The producer revision is shared by CASC-J12 and CASC-J13, while the
> CASC-30 archive was produced two days earlier at the `999ae4d` revision.

## Executive scorecard

| Campaign | Producer | Rows | Raw decisive refutations | Bundled strict result | Adopted strict result |
|:---|:---|---:|---:|:---|:---|
| CASC-J12 (`20261216`) | `30f498172a9b0be2444bf2a85f2a784e00f9ffa8` | 880 | **307** | 307 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown` | **307 `VerifiedGood`** |
| CASC-J13 (`20261216`) | `30f498172a9b0be2444bf2a85f2a784e00f9ffa8` | 800 | **248** | 239 `VerifiedGood`, 8 `VerifiedBad`, 1 `Unknown` | **248 `VerifiedGood`** after the 9 obsolete-checker outcomes were replayed with the current verifier |
| CASC-30 (`20261214`) | `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b` | 1,101 | **327** | 327 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown` | **327 `VerifiedGood`**; no EPS model/`Satisfiable` answer was emitted |
| **Total** | mixed, dated identities below | **2,781** | **882** | **873 `VerifiedGood`**, 8 `VerifiedBad`, 1 `Unknown` | **882 `VerifiedGood`** |

The adopted strict total is not a claim that the bundled CASC-J13 audit was
clean. Its eight MGT `$distinct` rejections and `LAT157-1` replay `Unknown` came
from the archived audit executable, which predates the proof-kernel fixes. Each
of those nine archived proof files was replayed with the current strict verifier
and returned `VerifiedGood`; the archived `audit.csv` is unchanged.

## Division results

### CASC-J12 (`campaign-casc-j12-20261216`)

| Division | Rows | Raw decisive | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof omitted | Other |
|:---|---:|---:|---:|---:|---:|---:|:---|
| FEQ | 425 | 110 `Theorem` | 110 | 0 | 0 | 0 | 53 `GaveUp`, 262 `Timeout` |
| FNE | 75 | 48 `Theorem` | 48 | 0 | 0 | 0 | 11 `GaveUp`, 16 `Timeout` |
| UEQ | 300 | 144 `Unsatisfiable` | 144 | 0 | 0 | 0 | 9 `GaveUp`, 147 `Timeout` |
| ICU | 80 | 5 `Theorem` | 5 | 0 | 0 | 0 | 16 `GaveUp`, 53 `Timeout`, 1 `Error`, 5 `ResourceOut` |
| **Total** | **880** | **307** | **307** | **0** | **0** | **0** | |

The ICU `Error` is `IPR008+1`, a cause-unconfirmed SIGKILL at prepare stage. The
five `ResourceOut` rows are `CSE003+1`, `CSI007+1`, `EEE003+1`, `EEE007+1`, and
`EEE009+1`.

### CASC-J13 (`campaign-casc-j13-20261216`)

| Division | Rows | Raw decisive | Bundled `VerifiedGood` | Adopted current strict | Other bundled outcomes |
|:---|---:|---:|---:|---:|:---|
| FEQ | 300 | 70 `Theorem` | 62 | **70** | 8 stale `$distinct` rejections |
| FNE | 100 | 37 `Theorem` | 37 | **37** | 12 `GaveUp`, 51 `Timeout` |
| UEQ | 400 | 141 `Unsatisfiable` | 140 | **141** | `LAT157-1` stale replay `Unknown` |
| **Total** | **800** | **248** | **239** | **248** | 8 stale rejections, 1 stale `Unknown` |

The FEQ rows are `MGT077+1`, `MGT078+1`, `MGT079+1`, `MGT080+1`, `MGT082+1`,
`MGT085+1`, `MGT086+1`, and `MGT090+1`. Their producer proofs contain the
pairwise-disequality expansion of symbolic FOF `$distinct`; the old bundled
audit lowered the source axiom as an opaque predicate. The producer and current
kernel both expand it. The current strict verifier accepted all eight archived
proofs. It also accepted `LAT157-1`, whose old audit reported an incomplete
`ac_superposition` replay.

`KRS234+1` is now an emitted 21,201,279-byte proof and verifies `VerifiedGood`;
it is no longer the proof omission present in the December 11 archive.

### CASC-30 (`campaign-casc-30-20261214`)

| Division | Rows | Raw decisive | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof omitted | Other |
|:---|---:|---:|---:|---:|---:|---:|:---|
| FEQ | 400 | 110 `Theorem` | 110 | 0 | 0 | 0 | 42 `GaveUp`, 248 `Timeout` |
| FNE | 100 | 48 `Theorem` | 48 | 0 | 0 | 0 | 12 `GaveUp`, 40 `Timeout` |
| EPU | 100 | 17 `Unsatisfiable` | 17 | 0 | 0 | 0 | 24 `GaveUp`, 59 `Timeout` |
| UEQ | 300 | 148 `Unsatisfiable` | 148 | 0 | 0 | 0 | 9 `GaveUp`, 143 `Timeout` |
| ICU | 101 | 4 `Theorem` | 4 | 0 | 0 | 0 | 26 `GaveUp`, 68 `Timeout`, 1 `Error`, 2 `ResourceOut` |
| EPS | 100 | 0 | 0 | 0 | 0 | 0 | 55 `GaveUp`, 45 `Timeout`; no raw `Satisfiable` |
| **Total** | **1,101** | **327** | **327** | **0** | **0** | **0** | |

The ICU `Error` is `CSI008+1`, a cause-unconfirmed SIGKILL at prepare stage. The
resource-limit rows are `CPP012+1` and `DRO009+1`.

## Default self-check observations

The reference campaigns were run after strict in-process certification became the
producer default. The emitted refutation set therefore differs from the older
raw-emission campaigns: an internally rejected candidate is not counted as a
solve merely because search found an empty clause. The EPS harness branch remains
the documented exception: it passes `--no-self-check` and handles model evidence
separately; this CASC-30 run emitted no EPS `Satisfiable` status.

Notable fail-closed outcomes:

- CASC-J12: `GEO271+1`, `GEO275+1`, and `NUM842+2` reached refutations but were
  rejected by the in-process checker, so the run ended `GaveUp` without emitting
  a proof.
- CASC-30: `LCL894+1` rejected three candidates and ended `GaveUp` without a
  proof.
- CASC-J13: the `$distinct` fix let the producer certify all eight MGT proofs;
  the December 14 predecessor had held `MGT079+1`, `MGT085+1`, and `MGT090+1`
  back as `GaveUp` because their candidates were rejected.

The December 14 and 16 CASC-J12 archives solve exactly the same 307 problems.
The aggregate wall time for those solved rows differs by only 31.21 s (8,355.08
s versus 8,323.87 s), but this is a sequential same-host observation, not a
variance or performance claim. CASC-J13 December 14 and 16 solve the same 245
problems, with the December 16 run adding only `MGT079+1`, `MGT085+1`, and
`MGT090+1` after the checker fix.

## Comparison with the December 11 reference

The December 11 set remains the historical raw-emission comparison point and is
not deleted. The new set changes the producer mode as well as containing a later
kernel fix, so count deltas are descriptive, not source-effect estimates.

| Campaign | Dec 11 raw | Dec 11 bundled strict | Dec 11 after exact same-artifact fixes | Dec 14/16 raw / adopted strict |
|:---|---:|---:|---:|---:|
| CASC-J12 | 307 | 304 | 304 | **307 / 307** |
| CASC-J13 | 252 | 243 | 251, with `KRS234+1` still omitted | **248 / 248** |
| CASC-30 | 336 decisive: 334 refutations + 2 uncertified EPS models | 333 refutations | 333 refutations | **327 / 327** |
| **Total** | **895 decisive** | **880 refutations** | **888 refutations** | **882 refutations** |

Key differences:

- **CASC-J12:** the same 307 raw-refutation count is now 307/307 strict. Six
  strict solves are added and three strict December 11 solves are lost; the
  latter are `LAT230-10`, `NUN133-1`, and `REL042-1`. The retained six gains are
  `KLE170+1.002`, `IPR003+1`, `BOO073-1`, `GRP508-1`, `REL034-1`, and
  `RNG017-6`.
- **CASC-J13:** the adopted strict count is three below the corrected December
  11 set. The later producer gains a verifiable `KRS234+1` proof and all MGT
  fixes, but run-to-run problem churn lowers UEQ from 144 to 141 and FNE from 38
  raw to 37. This is not a paired performance result.
- **CASC-30:** FNE 48, EPU 17, and ICU 4 are unchanged. FEQ is 110 rather than
  111 strict; UEQ is 148 rather than 153 strict. EPS moves from two raw,
  uncertified `Satisfiable` statuses to no decisive answer. The new reference is
  therefore cleaner, not a raw-coverage high-water mark.

## Re-audit qualifications

1. The CASC-J13 bundled audit used binary SHA-256
   `cbcde54ccb2819c161286af07bfa5b0334448c6477e568055d9fa6f3312c6591`.
   It classified the eight MGT proofs as `VerifiedBad` and `LAT157-1` as
   `Unknown`. Those nine retained files were replayed against the same
   archived problem corpus with the local current verifier
   (`mrs-proover` SHA-256
   `6b5d2cb1cb5e71c8afaae944905cbd07dff9e1e1934e985855b115f86a697916`), and
   all returned `VerifiedGood`. No archived audit row was edited.
2. The December 14 CASC-J12 bundled audit timed out on `ALG049+1` at
   242.017252 s under a 240 s checker limit. A current `--strict --time 300`
   replay returned `VerifiedGood`. The December 16 archive independently
   verifies the same problem in its bundled audit (237.332153 s).
3. The adopted count combines the unchanged bundled decisions with only the
   explicitly named exception replays. It is not represented as a single new
   full-audit manifest generated from one checker binary.

## Hardware and control limits

All campaigns used `mrs-starexec`, `MRS_HARDWARE=casc`, eight search workers,
`MRS_SHARED_POOL_INTERVAL=0`, and one problem at a time. Pre-phase was active by
default; the per-problem stderr records the resulting route and strategy IDs.

| Campaign | Host | Physical cores | Reported memory | Limits |
|:---|:---|---:|---:|:---|
| CASC-J12 | `mtsdev02`, Xeon E5-2407 @ 2.20 GHz | 8 | 95,979 MB total / 81,582 MB effective | 180 s FEQ/FNE/UEQ; 600 s ICU |
| CASC-J13 | `mtsdev01`, Xeon E5-2407 @ 2.20 GHz | 8 | 96,350 MB total / 81,897 MB effective | 180 s FEQ/FNE/UEQ |
| CASC-30 | `teenf9901`, Xeon Silver 4108 @ 1.80 GHz | 16 host cores, 8 workers | 128,019 MB total / 108,816 MB effective | 240 s FEQ/FNE/UEQ; 120 s EPU/EPS; 480 s ICU |

Every host was below the 131,072 MB CASC memory allowance. CASC-J12 and CASC-J13
are 8-core/8-worker observations; CASC-30 used eight workers on a 16-physical-core
host. These runs are reference artifacts, not canonical score claims.

## Provenance

| Campaign | Run ID | Producer binary SHA-256 | `run_meta.json` SHA-256 | `run.csv` SHA-256 | Audit CSV SHA-256 | Audit corpus SHA-256 |
|:---|:---|:---|:---|:---|:---|:---|
| J12 | `mrs_bench_20261216_141100_791bc999` | `046b04d29a5e42c8e29910b4820a7293ea432294661c2d753fb47c892a74c776` | `3263c1027a527fd7631e9a86588b0f058b0fbea41095e17d12f1313903e9be9d` | `f22c4956e8bf93d9c08b47f52da2337ce47fef14b98516092ebfc1d219583b1b` | `2d744341e74d8910b043c25bf5d22009040ace48f5716bd8a7b2d4b8c7398c99` | `1e1af6f42d180ccc56f92596632cb12790ad1d1779224bce93e0c09101228d3b` |
| J13 | `mrs_bench_20261216_094611_48d14935` | `6d2f2b37e43fce3dc70470fb86b98fd557bd593e0077f56e2b6124a0e263ca81` | `37337112ba901ed24667c3a2e782f95e21f0e819a124f2cb60de5fdc6b0f9d85` | `05e0df8568b915607c385e44736c584ec391bae158e56cd9528ece5321b81bc4` | `451b8f9e4565dce84dc430b07881783b68a0f191ea8b7f341b9fe177f8d8a7cf` | `b74bdfad012a77cb9f16227a3478c8cbf710e53191a8327dc7d35ce4597f727b` |
| C30 | `mrs_bench_20261214_192539_3abcf1f9` | `0375f97234338fcd13cfe4f6a46f1a842354104f3344b12866c3fdc3fc59202c` | `6fe125b43d12551f1513389444b52b4e1ed6551a8686b9be83a4b03942dfbe11` | `c964c49574ab8b15a64411027907ac09db55d0cb0c8545db47ee3a18fb8fbf40` | `23b5052a1a897abddf3124003045ede5013a19c01febcf062c4abeda1253253a` | `9a9cabd1a059f737c56353e01f7008597b96de7a312d0fb69559d8e15d77570a` |

Bundled strict audit identities:

- CASC-J12: audit executable `3822e57b911d47740238a936687e7298de42a76c8a3325ede2b35a8c33b20e55`, 240 s, 4 jobs.
- CASC-J13: audit executable `cbcde54ccb2819c161286af07bfa5b0334448c6477e568055d9fa6f3312c6591`, 240 s, 4 jobs; obsolete for the nine corrected rows named above.
- CASC-30: audit executable `31ea588dbe7da25d543267c8f7f8a2736c87d84587541aca6b27959679c67704`, 240 s, 4 jobs.

Local artifacts:

- `/home/hack/campaign-casc-j12-20261216`
- `/home/hack/campaign-casc-j13-20261216`
- `/home/hack/campaign-casc-30-20261214`
- Replicate controls: `/home/hack/campaign-casc-j12-20261214` and
  `/home/hack/campaign-casc-j13-20261214`.

The historical December 11 run identities and old residuals remain documented in
[`casc-2026-12-11-reference.md`](casc-2026-12-11-reference.md).
