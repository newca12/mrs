# Banked benchmark results

Dated, per-run artefacts. The December 14/16 matrix below is the current
production/self-check reference artifact set. It is not an official CASC score
or a clean-HEAD replay; older/newer rows describe their own commits and
configurations. Re-measure before promotion claims.

## Canonical CASC Results & Trust Status

> **Reporting Rule:** Never quote unverified historical solve counts without stating
> their audit status. Superseded runs that permitted unsound inferences must not be
> presented as valid CASC scores.
>
> **FEQ candidate evidence caveat:** the October standalone candidate runs are
> single-run observations. A later CASC-30 comparison completed four of five
> planned paired blocks: the certified deltas were **+2, +1, 0, +1** (mean +1,
> range 0–2), with the churn concentrated in three FEQ problems. The candidate
> was selected using CASC-30 evidence, the frozen binaries came from dirty
> trees, and the host was below the 128-GB memory allowance; treat this as a
> descriptive screen, not a held-out or official score. Pair 5 is incomplete.
> The CASC-J13 runs used 180 s and remain supplemental. See the [paired
> FEQ/FNE report](../reports/benchmarks/paired-feq-fne-2026-10-28.md).

> **Reference update (2026-12-14/16):** the production/self-check scorecard is
> anchored by CASC-J12 307/307, CASC-J13 248/248 after 9 targeted replays of
> obsolete bundled-audit decisions, and CASC-30 327/327 refutations. J12/J13 were
> produced at `30f4981`; C30 was produced at `999ae4d`. All worktrees were dirty.
> The J13 archive's `audit.csv` still contains 8 MGT `VerifiedBad` rows and one
> `LAT157-1` `Unknown`, so preserve the qualification from the new report.
> None of these runs is an official CASC score. See the
> [2026-12-14/16 reference report](../reports/benchmarks/casc-2026-12-16-reference.md).
>
> **CASC-29 historical archive (2026-12-18):** the complete 2,800-row run
> produced 300 supported-division refutations: FEQ 111/425, FNE 37/75, and UEQ
> 152/300. All 300 passed the bundled strict audit. The remaining 2,000 rows are
> typed/higher-order or countermodel divisions and are reported as scope/parser
> observations, not folded into the first-order score. The run used a dirty
> producer and eight workers on a 16-physical-core host, so it does not replace
> the December 14/16 reference set. See the
> [CASC-29 campaign report](../reports/benchmarks/casc-29-20261218.md).
>
> **UEQ paired schedule guard (2026-12-17):** replacing the 8-worker route's s2
> slot with a duplicate s8 produced certified CASC-J13 UEQ deltas of **−8** and
> **−7** over two randomized 400-problem pairs (133/135 candidate versus
> 141/142 baseline). Four candidate gains repeated, but twelve baseline solves
> were lost in both pairs; eleven of those losses became candidate `GaveUp`
> results. All 551 emitted refutations across the four arms verified strictly.
> The candidate is rejected and does not revise the reference score. See the
> [duplicate-s8 paired report](../reports/benchmarks/ueq-j13-dups8-paired-2026-12-17.md).

| Reference campaign | Edition | Rows | Raw decisive refutations | Adopted strict `VerifiedGood` |
|:---|:---|---:|---:|:---:|
| `campaign-casc-j12-20261216` | CASC-J12 | 880 | 307 | 307 refutations |
| `campaign-casc-j13-20261216` | CASC-J13 | 800 | 248 | 248 refutations after targeted current-verifier replays |
| `campaign-casc-30-20261214` | CASC-30 | 1,101 | 327 | 327 refutations |

| Division | Edition | Evaluated | Verified Result / Comparison Reference | Audit & Trust Notes |
|:---|:---|---:|---:|:---|
| **UEQ** | CASC-J13 | 400 | **141/400 (Dec 16 production/self-check reference; bundled 140/141, current replay accepts `LAT157-1`) / 149/400 (Dec 9 active pre-phase, all strict; supplemental) / 144/400 (Nov 23 full campaign, all strict; supplemental) / 143/400 (35.75%; Nov 3 full campaign) / 141/400 (35.25%; Oct 30 strict re-audit) / 119/400 (Nov 5 explicit portfolio, all strict; supplemental)** | The Dec 9 active pre-phase run certified all 149 refutations, but is an unpaired dirty-tree observation rather than a controlled routing estimate: relative to Nov 23, it shares 138 solves, gains 11, and misses 6. The audit corpus digest matches Nov 23; producer and audit binaries differ. See the [active pre-phase report](../reports/benchmarks/ueq-j13-prephase-active-2026-12-09.md). The Nov 3 full run strictly certified all 143 UEQ refutations; its Oct 30 same-host predecessor strictly certified 141 after re-audit. Both producer trees were dirty. Nov 3 used the `casc` profile and official limits, but the host had 95,979 MB RAM and reported 81,582 MB effective memory, below the 128 GiB allowance. The Nov 4 explicit no-sharing run `[1,2,3,5,7,8,12,15]` certified 106/400; 101 were also solved Nov 3, five were Nov 4-only, and 42 Nov 3 solves were not reproduced. The Nov 5 no-sharing portfolio `[1,2,5,7,8,12,14,15]` certified 119/400; 116 were common with Nov 3, three were Nov 5-only, and 27 Nov 3 solves were not reproduced. It exceeded the Nov 4 observation by 13, but that comparison is also a single run across dirty binaries and different hosts; Nov 5's run log warns the producer binary was stale relative to sources. These portfolio observations do not replace the Nov 3 full-campaign result or support a schedule change. The Nov 3 result remains a single-run observation, not an official score or standardized baseline. The Sep 30 `c07cac9` run's 107/400 is an earlier adaptive-mode development result. See the [Nov 5 explicit-portfolio report](../reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-05.md), [Nov 3 campaign report](../reports/benchmarks/cert-j13-2026-11-03.md), [Nov 4 explicit-portfolio report](../reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-04.md), [Oct 30 report](../reports/benchmarks/cert-j13-2026-10-30.md), and [CASC-J13 UEQ report](../reports/benchmarks/ueq-j13-2026-10.md). |
| **UEQ** | CASC-30 | 300 | **148/300 (49.3%; Dec 14 production/self-check reference) / 146/300 (48.7%; Nov 7 all-division run, all strict `VerifiedGood`) / 144/300 (48.0%; Nov 3 shipped schedule, all strict `VerifiedGood`) / 142/300 (47.3%; Nov 5 explicit portfolio, all strict `VerifiedGood`) / 148/300 (49.3%; Nov 5 alternate explicit portfolio, all strict `VerifiedGood`, supplemental) / 127/300 (42.3%; established comparison reference) / 149/300 (49.7%; Oct 29 supplemental)** | Nov 7 completed all 300 UEQ jobs with automatic division scheduling; it observed 146 `VerifiedGood`. Against the Nov 3 set, it adds `LCL400-10` and `MVA011-1` and reproduces all 144 Nov 3 raw solves by name. This is a cross-run observation, not a schedule effect or official score: the producer tree was dirty, the 16-physical-core host was not the canonical 8-core setup, and the reported effective memory was below the 128-GiB allowance. Nov 3 completed all 300 UEQ jobs within an all-division run that later stopped during ICU; it is an earlier shipped-`casc_ueq` observation. The Nov 5 `[1,2,3,6,7,8,11,12]` portfolio shares 132 solves with Nov 3 (10 candidate-only, 12 Nov 3-only); this is a single comparison across dirty builds and hosts, not a schedule effect. A second Nov 5 portfolio `[1,2,5,6,7,8,11,12]` returned 148/300, but ran on an unpinned 16-physical-core host with 54,198 MB effective memory and 22 memory `ResourceOut`s; it is not a canonical 8-core comparison. The two Nov 5 portfolios have different producer binaries and audited corpus digests, so their problem-name overlap is not a controlled strategy swap. Oct 28 recorded 124/124 `VerifiedGood` on `mtsdev01`; it is an older supplemental run, not a same-host comparison for Nov 5 (`mtsdev02`) or the established baseline. Keep Oct 7's 127 as the documented comparison reference. Oct 29's 149/149 proofs are strictly verified, but that dirty single run used an unpinned 16-physical-core host, only 54,198 MB effective memory, and had 25 memory `ResourceOut`s; it is not a canonical comparison. See the [Nov 7 full campaign report](../reports/benchmarks/cert-30-2026-11-07.md), [Nov 5 explicit-portfolio report](../reports/benchmarks/ueq-casc30-explicit-portfolio-2026-11-05.md), [Nov 3 interrupted campaign report](../reports/benchmarks/cert-30-2026-11-03.md), [October UEQ report](../reports/benchmarks/ueq-2026-10.md), and [certification status](../CERTIFICATION_STATUS.md). |
| **FEQ** | CASC-J13 | 300 | **70/300 current strict (Dec 16 production/self-check reference; bundled audit has 62 `VerifiedGood` / 8 obsolete MGT rejections) / 72/300 `VerifiedGood` (Nov 3 full campaign; 180 s) / 69/300 `VerifiedGood` (Nov 5 explicit portfolio; supplemental)** | Nov 5 used `[1,2,3,4,6,8,12,13]`; all 69 refutations passed strict audit, while three other processes ended in cause-unconfirmed `SIGKILL`. By problem name, 68 solves overlap Nov 3, this run adds `GEO494+1`, and Nov 3 has four solves not reproduced. The dirty builds and hosts differ, so the −3 count is not a schedule effect. The 8-core host had 95,969 MB RAM and 81,573 MB effective memory, below the 128-GiB allowance. The earlier 8-core candidate portfolio also had 69/300, but its solve set differs. See the [Nov 5 FEQ report](../reports/benchmarks/feq-j13-explicit-portfolio-2026-11-05.md), [Nov 3 campaign report](../reports/benchmarks/cert-j13-2026-11-03.md), and [candidate FEQ report](../reports/benchmarks/feq-candidate-portfolio-2026-10.md). |
| **FEQ** | CASC-30 | 400 | **110/400 `VerifiedGood` (27.5%; 110 raw, Dec 14 production/self-check reference) / 112/114 `VerifiedGood` (Nov 7 all-division; 28.0%) / 109/112 `VerifiedGood` (Nov 3; 27.25%) / 96/110 `VerifiedGood` (24.0%; Nov 5 candidate's bundled audit) / 106/111 `VerifiedGood` (26.50%; 8-core candidate) / 107/113 `VerifiedGood` (26.75%; 32-core candidate) / 103 (old baseline)** | Nov 3 completed all 400 FEQ jobs in the interrupted all-division attempt: 112 theorems, 109 `VerifiedGood`, 2 `Unknown`, 1 verifier timeout. `SWV459+1` is newly certified versus the Oct 30 re-audit; `GEO559+1` was a raw theorem then but its proof was omitted and the Nov 3 attempt timed out. The Nov 5 explicit portfolio `[1,2,6,8,10,11,12,15]` returned 110 raw theorems, but its bundled audit certifies 96; 12 outputs have no proof body, one is `Unknown` (`COM149+1`), and one timed out verification (`ALG049+1`, under the archived 120-second limit). A Nov 6 current-checker replay returned 98 `VerifiedGood`, but used corpus digest `9a9cabd1…77570a` rather than the bundled audit's `bb153a22…b6f16`; it does not revise the archived 96/110 result. The Nov 5 run was a dirty build with an explicit stale-binary warning, and three jobs ended in cause-unconfirmed `SIGKILL`s on a host below the 128-GiB allowance. Its raw solve set shares 107 with Nov 3 (3 Nov 5-only, 5 Nov 3-only); against the October 8-core candidate it shares 105 (5 Nov 5-only, 6 October-only). These are single-run raw-set observations, not strict-certified comparisons or schedule effects. The Oct 29 supplemental run on `mtsdev02` returned 109 theorems, 104 `VerifiedGood`, 0 `VerifiedBad`, 3 `Unknown`, 1 verifier timeout, and 1 omitted proof, with no resource-outs. Relative to the Oct 28 run on the same host/order, all 92 prior `VerifiedGood` were retained; 11 old `no_proof` rows now verify and `SWV458+1` is a new solve. The later paired CASC-30 screen found FEQ deltas of +2, +1, 0, +1 over four completed pairs (mean +1; pair 5 incomplete); its candidate gained `GRP776+1` in all four pairs and `SWV459+1` in three, while losing `SWV458+1` in three. See the [Nov 5 explicit-portfolio report](../reports/benchmarks/feq-casc30-explicit-portfolio-2026-11-05.md), [Nov 3 interrupted campaign report](../reports/benchmarks/cert-30-2026-11-03.md), [paired screen](../reports/benchmarks/paired-feq-fne-2026-10-28.md), and [candidate FEQ report](../reports/benchmarks/feq-candidate-portfolio-2026-10.md). |
| **FNE** | CASC-J13 | 100 | **37/100 `VerifiedGood`, 0 proof omissions (Dec 16 production/self-check reference) / 37/100 `VerifiedGood` (each of two Nov 4 explicit runs) / 38/100 (Nov 3 full `casc_fne`) / 39/100 (Oct 22 candidate)** | The Nov 4 no-sharing portfolios `[1,2,3,4,6,11,13,15]` (`mtsdev04`) and `[1,2,3,4,11,12,13,15]` (`mtsdev02`) produced the same 37-problem theorem set; all 74 emitted proofs across the two runs passed their respective strict audits. Both miss `CSR116+19` and add no solve versus Nov 3. The first run had three `SIGKILL` errors of unconfirmed cause; the second had no process errors, but its run log warns that the producer binary was older than sources. The second run's binary SHA matches Nov 3, and both were on `mtsdev02`; nevertheless these are single, chronological runs, not a randomized paired portfolio test. The Oct 22 candidate comparison (34 common, five Oct 22-only, three Nov 4-only) applies to the `[1,2,3,4,6,11,13,15]` run. Do not infer strategy equivalence or promote from these observations. See the [Nov 4 portfolio-6 report](../reports/benchmarks/fne-j13-explicit-portfolio-2026-11-04.md), [Nov 4 portfolio-12 report](../reports/benchmarks/fne-j13-explicit-portfolio-s12-2026-11-04.md), [Nov 3 full campaign report](../reports/benchmarks/cert-j13-2026-11-03.md), and [October candidate report](../reports/benchmarks/fne-candidate-portfolio-2026-10.md). |
| **FNE** | CASC-30 | 100 | **48/100 `VerifiedGood` (Dec 14 production/self-check reference) / 46/100 `VerifiedGood` (Dec 10 active pre-phase; supplemental) / 46/100 `VerifiedGood` (Nov 7 all-division) / 39/100 and 37/100 `VerifiedGood` (Nov 5 s8/s11 swap) / 44/100 (Nov 3 and Oct 30 saved rows) / 46/100 `VerifiedGood` (Oct 26) / 45/100 `VerifiedGood` (Oct 21 candidate) / 41/100 (Oct 19 shipped baseline)** | The Dec 10 active pre-phase run is one sequential same-host arm after the FNE routing guard: 42/42 solved on Dec 9 were retained and four `forward-chaining` timeouts converted to `fne-resolution` refutations. Both producer trees were dirty and this was not a randomized two-pair replication, so the 46/100 count is supplemental. See the [active pre-phase comparison](../reports/benchmarks/fne-casc30-prephase-active-2026-12-10.md). The Nov 5 explicit portfolios `[1,2,3,4,8,12,14,15]` (`mtsdev03`) and `[1,2,3,4,11,12,14,15]` (`mtsdev04`) differ by s8 versus s11 and produced 39 and 37 theorems; all 76 emitted proofs passed their respective strict audits. They share 36 solved problems, with three first-run-only and one second-run-only; their 40-problem union is not a tested portfolio. These were single runs on different hosts with dirty trees and distinct producer binary hashes, not a randomized paired comparison or strategy attribution. Each had three `SIGKILL` errors of unconfirmed cause on `NLP260+1`–`NLP262+1`; do not label them confirmed OOMs. The Nov 3 and Oct 30 all-division attempts both completed all 100 FNE jobs and certified the same 44 theorems, then stopped during ICU. The Oct 26 campaign certified 46 proofs (`VerifiedBad` 0); one additional refutation was proof-omitted and three problems ended in `Error` (`SIGKILL`, cause unconfirmed). The later FEQ paired screen used the same FNE order in both arms and certified the same 44 problems in each arm for all four completed pairs; this is a control, not an FNE candidate-versus-shipped comparison. See the [Nov 5 s8/s11 comparison](../reports/benchmarks/fne-casc30-portfolio-s8-vs-s11-2026-11-05.md), [Nov 3 interrupted campaign report](../reports/benchmarks/cert-30-2026-11-03.md), [paired screen](../reports/benchmarks/paired-feq-fne-2026-10-28.md), and [candidate FNE report](../reports/benchmarks/fne-candidate-portfolio-2026-10.md). |
| **EPS** | CASC-30 | 100 | **0 decisive EPS answers (Dec 14 production/self-check reference) / 2 raw `Satisfiable`, 0 certified models (Dec 11 historical) / 44 `Satisfiable`, 43/44 models certified (Nov 7 all-division) / 44 `Satisfiable` (Nov 6: two supplemental certifier-only runs; each archive audit 40/44) / 44 (Nov 3 saved division and Oct 19)** | Both Nov 6 runs completed all 100 rows with the same 44 `Satisfiable` problems and 56 `GaveUp`. Neither is a portfolio result: each requested eight portfolio IDs while the EPS wrapper launched seven portfolio workers plus one certifier, so all portfolio children exited before search. Each archived strict audit certified 40/44 models, with 4 inconclusive work-limit checks and 0 invalid. The 44/44 current-kernel follow-up described for the first archive used a different local corpus digest and does not replace either archive's recorded audit result; it did not audit the second archive. Both producer trees were dirty, both run logs warn that the binaries were stale, and both hosts were below the 128-GiB `casc` allowance. These repeat only the certifier result; they are not portfolio comparisons or a new baseline. Nov 3 also had 44 `Satisfiable`, 40 certified models, 4 inconclusive checks, and 0 invalid; Oct 19 had the same counts. See the [EPS report](../reports/benchmarks/eps-2026-09.md#second-casc-30-eps-run-with-portfolio-validation-failures-2026-11-06-supplemental) for the second run, audit identities, and caveats. |
| **EPU** | CASC-30 | 100 | **17/100 `VerifiedGood` (Dec 14 production/self-check reference) / 17/100 `VerifiedGood` (Nov 19 current-loader strict re-audit; supplemental; bundled audit was 15/17) / 11/100 reference (Nov 7 all-division, Nov 3, Oct 19) / 13/100 (Nov 6 explicit candidate) / 12/100 (Nov 5 and second Nov 6 explicit)** | The Nov 19 campaign returned 17 raw `Unsatisfiable`; its bundled audit certified 15 and recorded `HWV092-1`/`HWV094-1` as `Unknown` because their 86.3-MiB/41.1-MiB TPTP files exceeded the old 32-MiB loader cap. After removing TPTP source byte ceilings, a targeted strict re-audit of all 17 archived proof/problem snapshots returned 17 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown`, and 0 verifier timeouts. The original bundled `certification/audit.csv` is unchanged. The re-audit reproduces all 13 certified names from the Nov 6 `[1,6,5,11,4,2,3,7]` candidate and adds `HWV089-1`, `HWV090-1`, `HWV092-1`, and `HWV094-1`; no Nov 6 certified name is absent. Their archived audit corpus digest matches (`bb153a22…b6f16`), but builds, hosts, and schedules differ; Nov 19 used `auto` (94 `casc_epr`, 6 `casc_fne`), not an explicit `casc_epu` order. This same-corpus set comparison is not paired portfolio evidence. The 11/100 result remains a historical comparison point; the production/self-check reference is 17/100. Nov 7's audit corpus differs. Nov 5's explicit `[1,2,3,4,5,6,7,8]` replay certified 12, sharing 10 with Nov 3, adding `PUZ037-2`/`PUZ037-3`, and missing `HWV107-1`; the second Nov 6 portfolio certified the same 12 names. See the [EPU report](../reports/benchmarks/epu-2026-09.md#2026-11-19-auto-routed-run-supplemental) for audit identities and caveats. |
| **ICU** | CASC-30 | 101 | **4/101 `VerifiedGood` (Dec 14 production/self-check reference) / 4/101 `VerifiedGood` (Nov 7 all-division run) / 4/101 (Oct 19 standalone)** | The Nov 7 all-division run saved all 101 ICU rows and strictly certified its four theorems; `CSI008+1` was recorded as `Error`/exit-137 `SIGKILL`, cause unconfirmed, not a confirmed OOM. The Oct 30 and Nov 3 all-division attempts each stopped after 32 ICU rows, before `CSI008+1`. In the complete Oct 19 run, 4/4 refutations were `VerifiedGood`; `EEE009+1` (certified Oct 2 in 45.7 s) timed out, establishing intermittency. Forty-four problems have non-decisive `expected=GaveUp` references; Oct 19 scored 3/55 on decisive references. An earlier smaller-memory-host OOM on `CSI008+1` is a separate observation and does not diagnose the Nov 7 kill. See the [Nov 7 campaign report](../reports/benchmarks/cert-30-2026-11-07.md), [Nov 3 interrupted campaign report](../reports/benchmarks/cert-30-2026-11-03.md), UI-6, and the [ICU report](../reports/benchmarks/icu-2026-10.md). |

---

## December 14/16, 2026 production reference campaigns

J12 and J13 use producer commit `30f498172a9b0be2444bf2a85f2a784e00f9ffa8`;
C30 uses `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b`. All use
`mrs-starexec`, `MRS_HARDWARE=casc`, 8 search workers,
`MRS_SHARED_POOL_INTERVAL=0`, and `jobs=1`. The producer worktrees were dirty;
these are production/self-check reference artifacts, not clean-HEAD or official
CASC scores.

| Campaign | Rows | Raw decisive refutations | Bundled strict result | Adopted strict result |
|:---|---:|---:|---:|---:|
| CASC-J12 | 880 | 307 | 307 `VerifiedGood` | 307 `VerifiedGood` |
| CASC-J13 | 800 | 248 | 239 `VerifiedGood`, 8 `VerifiedBad`, 1 `Unknown` | 248 `VerifiedGood` after 9 targeted replays |
| CASC-30 | 1,101 | 327 | 327 `VerifiedGood` | 327 `VerifiedGood` |

By division:

| Edition | FEQ | FNE | UEQ | EPU | EPS | ICU |
|:---|---:|---:|---:|---:|---:|---:|
| CASC-J12 | 110 VG | 48 VG | 144 VG | — | — | 5 VG |
| CASC-J13 | 70 adopted VG | 37 VG | 141 adopted VG | — | — | — |
| CASC-30 | 110 VG | 48 VG | 148 VG | 17 VG | 0 decisive | 4 VG |

The J13 bundled audit executable predates the proof-kernel `$distinct` and AC
replay fixes. Its 8 MGT rejections and `LAT157-1` `Unknown` were all accepted
by targeted current-verifier replay; the original CSV is unchanged. Exact
artifact identities, resource rows, replicates, and comparison with the
historical December 11 raw-emission point are recorded in
[`casc-2026-12-16-reference.md`](../reports/benchmarks/casc-2026-12-16-reference.md).

---

## CASC-30 complete all-division campaign (2026-11-07–10)

The November 7 campaign completed all **1,101 scheduled rows**. The strict
post-hoc audit certifies **319 refutations + 43 EPS models = 362 results**, with
0 `VerifiedBad` proofs and 0 invalid models. Division results:

| Division | Rows | Raw decisive results | Strictly certified |
|:---|---:|:---|:---|
| FNE | 100 / 100 | 46 `Theorem` | 46 `VerifiedGood` |
| FEQ | 400 / 400 | 114 `Theorem` | 112 `VerifiedGood` |
| EPU | 100 / 100 | 11 `Unsatisfiable` | 11 `VerifiedGood` |
| EPS | 100 / 100 | 44 `Satisfiable` | 43 models (1 inconclusive) |
| UEQ | 300 / 300 | 146 `Unsatisfiable` | 146 `VerifiedGood` |
| ICU | 101 / 101 | 4 `Theorem` | 4 `VerifiedGood` |
| **Total** | **1,101 / 1,101** | **365** (321 refutations + 44 models) | **362** |

The other audit exceptions are one FEQ `Unknown` (`LCL894+1`), one withheld
FEQ proof (`GEO559+1`, 68.5 MB above the 32-MiB byte limit), and one inconclusive
EPS model (`SYN720-1`, unresolved `%include`). The run had one search `Error`:
`ICU/CSI008+1` received `SIGKILL` at 125,269 MB RSS, with cause unconfirmed.
It is not a confirmed OOM. This complete archive is not a canonical CASC
measurement: the dirty producer used eight workers on a 16-physical-core host,
and the reported effective memory was 108,816 MB against a 131,072-MB allowance.
The run, audit identities, corpus-identity caveat, and cross-run limits are in
the [full campaign report](../reports/benchmarks/cert-30-2026-11-07.md).

## Intermittent certified solves

Per-problem list of division/edition results that are strictly certified in
some full-division campaigns and not certified in others:
[`intermittency.md`](intermittency.md). The inventory groups problems by their
run-to-run outcome signature and names the campaign keys, excludes historical
`VerifiedBad` results, and is maintained from audited campaign artifacts. CASC-30
ICU is included with 3 intermittent problems between the October 2 and October 19
campaigns (`c30-icu-02` and `c30-icu-19`). The complete November 7 all-division
campaign is not yet incorporated into that inventory; see its pending-refresh
note in [`intermittency.md`](intermittency.md).

The CASC-J13 signatures in that file have not yet been refreshed for the October
30 and November 3 full campaigns, the November 4 explicit FNE portfolio runs,
the November 4 and November 5 explicit UEQ portfolio runs, or the November 5
explicit FEQ portfolio run; use the linked campaign reports for those newer
results rather than treating the older J13 inventory as complete.

---

## CASC-J13 combined full-division campaign, 2026-10-16

`campaign-casc-j13-W8C8J1-20261016` ran all three CASC-J13 divisions in one
campaign: 800 problems total, sequential jobs, eight workers, `MRS_HARDWARE=casc`,
and official 180-second division limits. Its strict audit certified **221/800**
results: **FEQ 72/300, FNE 36/100, UEQ 113/400**. All 72 FEQ and 36 FNE
refutations passed strict verification; UEQ had 113 `VerifiedGood`, one
`Unknown`, and no `VerifiedBad`. The remaining outcomes were 505 timeouts and
73 `GaveUp`; there were no resource-outs, errors, or other results.

| Division | Strict `VerifiedGood` | Comparison campaign | Common | Combined-only | Comparison-only |
|---|---:|---|---:|---|---|
| FEQ | 72/300 | `campaign-cascj13-feq-W8C8J1-20261016` (adaptive mode) | 70 | `GEO277+1`, `SWB073+1` | `SWW298+1` |
| FNE | 36/100 | `campaign-cascj13-fne-W8C8J1-20261002` | 31 | `CSR115+8`, `CSR116+19`, `KRS234+1`, `KRS261+1`, `SYO605+1` | — |
| UEQ | 113/400 | `ueq-syntactic-recovery-j13` (CASC mode, no sharing) | 109 | `ALG240-1`, `KLE145-10`, `KLE147-10`, `LAT222-10` | `REL019-1`, `REL026-3` |

These are solve-set comparisons, not controlled A/B estimates. The FEQ standalone
run used the same eight strategies but a different binary and adaptive mode; its
host had 16 physical cores and about 44 GB per-run memory, versus the combined
run's CASC-mode host. The FNE comparator is an earlier adaptive, 8-worker run;
the UEQ comparator is the separate CASC-mode recovery run on a different binary
and host. Portfolio search is timing-sensitive, so repeat matched runs before
assigning these deltas to a source change. The combined campaign is also dirty
tree evidence: `run_meta.json` records commit `dfef326c`, `git_dirty=true`,
binary SHA-256 `b551916d3d379087fdb99ef0486d7fc98430e54146e8943960346a662d4a5069`,
and Rust 1.99.1. The host had 128,019 MB RAM; `casc` therefore reported a
128-GB allowance with an effective budget below the allowance. The metadata's
120-second default was overridden by `use_casc_times=1`; the run log and rows
show the official 180-second clocks.

Full per-problem intermittency signatures are in
[`intermittency.md`](intermittency.md); campaign-level strict totals are in
[`CERTIFICATION_STATUS.md`](../CERTIFICATION_STATUS.md).

---

## CASC-30 combined FEQ/UEQ full-division campaign, 2026-10-16

`campaign-casc30-ueq-feq-W8CASCHJ1-20261016` ran both divisions sequentially
with eight workers, `MRS_HARDWARE=casc`, and the official 240-second limits on
the 8-core Xeon E5-2407 host. It covered all 700 problems. Strict audit gives:

| Division | Generated refutations | `VerifiedGood` | `VerifiedBad` | Other proof-audit results |
|---|---:|---:|---:|---|
| FEQ (400) | 109 | **105** | 2 | 1 `Unknown`, 1 `Timeout` |
| UEQ (300) | 124 | **118** | 5 | 1 refutation had no `$false` root and no omission marker |

Therefore the audited total is **223 strictly certified refutations**. Do not
report 233 raw refutation statuses (109+124) as certified: seven generated
proofs were rejected, the FEQ audit has one `Unknown` and one checker timeout,
and the UEQ audit has one malformed/incomplete proof artifact. No rows ended in
`ResourceOut`, process `Error`, or `Other`.

The rejection reasons are specific and should remain visible pending
investigation:

- **FEQ:** `KLE071+1` has inconsistent symbol arity in the proof signature;
  `SWV486+2` has an `ac_superposition` conclusion the checker cannot validate
  as a rewrite. `LCL894+1` is `Unknown` at an incomplete AC-superposition
  replay, and `ALG049+1` exceeded the strict verifier's 120-second limit.
- **UEQ:** `MVA008-1` and `MVA009-1` have cited axiom leaves that do not match
  `residual_b` / `residual_c`; `REL034-2` and `RNG009-5` have inconsistent
  symbol arities; `RNG009-7` has a cited `distribute2` leaf mismatch.
  `REL045-2` reports refutation but its proof has no `$false` root and no
  proof-omission marker, so it is not counted as a certified solve.

Compared with the October 12 CASC-mode FEQ campaign
(`campaign-casc30-feq-clean`), the new run has **66 certified problems in
common, 39 new, and 4 no longer certified**, raising strict coverage from 70 to
105. Compared with the October 7 audited CASC-30 UEQ run, it has **113 in
common, 5 new, and 14 no longer certified**, lowering strict coverage from 127
to 118. These are separate campaigns and binaries, not a controlled A/B; in
UEQ, the five rejected derivations mean the run must not be read as proof that
all emitted refutations are valid. Per-problem outcome signatures are tracked in
[`intermittency.md`](intermittency.md).

The host had 95,969 MB RAM, below the nominal 128-GiB allowance; per-problem
hardware records show an effective memory budget of 81,897 MB. Maximum observed
row peaks were 64,650 MB in FEQ (`CSR037+5`) and 61,248 MB in UEQ (`ROB005-1`),
with no memory-limit exit. Provenance is commit `dfef326c`, dirty tree, Rust
1.99.1, binary SHA-256
`7c9230d46623933a5ab7885d0e42bc6c9b2c02ddd4021af064da1e22bb39eb4f`; the run
used TPTP v9.3.0. Keep the strict certified counts distinct from raw search
coverage when quoting this campaign.

For context, the October 12 CASC-mode FEQ campaign certified 70, so the new
run has 39 certified solves not in that set and four no longer certified (66
common). The October 7 UEQ audit certified 127; this campaign has five certified
solves not in that set and 14 prior certified solves absent (113 common), for a
net decrease of nine. The FEQ result is an encouraging measured increase, but
both runs are single measurements with different binaries/hosts. The UEQ result
is not an acceptable score improvement: its five rejected derivations must be
resolved, and the 118 current `VerifiedGood` is below the 127 trusted campaign.
The problem-level signatures in [`intermittency.md`](intermittency.md) include
only strictly certified results, not the rejected raw refutations.

The current verified UEQ CASC-30 score remains the **127/300** result from the
October 7 audited campaign. The October 16 audit's five `VerifiedBad` outcomes
are specifically `MVA008-1`, `MVA009-1`, `REL034-2`, `RNG009-5`, and `RNG009-7`;
the separate missing-proof-root row is `REL045-2`. `VerifiedBad` records that
the archived derivation failed strict replay; it is not, by itself, a diagnosis
that all five are the same producer defect. The two MVA proof leaves do not
match the named residual axioms, two proofs use conflicting symbol arities,
and the RNG009-7 leaf does not match `distribute2`. Preserve these as audit
failures until their cause is resolved and the derivations are re-audited.

**HEAD re-audit (2026-10-20):** the seven archived proofs above were rechecked
individually with a fresh release `mrs-proover --strict --no-atp` built from
HEAD `070c7800fed2e7c34500f1e492f8c7553b125649`, against the CASC-30 corpus.
All seven reproduced as `VerifiedBad` with the same rejection reasons recorded
in the campaign audit. The verifier binary SHA-256 was
`f06c373901fd8620071a164e71a74f0217f5f60a70fe95c9160ac8c07448087d`. This
confirms the failures reproduce on current HEAD; it does not classify all of
them as one defect or change the trusted 127/300 UEQ baseline.

---

## CASC-30 FEQ standalone full-division campaigns, 2026-10-20 and 2026-10-21

Two consecutive campaigns evaluated all 400 problems in FEQ sequentially (`jobs=1`) with eight workers,
`MRS_HARDWARE=casc`, and official 240-second division limits on the 8-core Xeon E5-2407 host (`mtsdev01`):
- `campaign-casc30-feq-W8CASCHJ1-01-20261020` (Oct 20)
- `campaign-casc30-feq-W8CASCHJ1-01-20261021` (Oct 21)

| Campaign | Total | Refutations (`Theorem`) | `VerifiedGood` | `VerifiedBad` | `Unknown` | Verifier Timeout | Proof Omitted |
|:---|---:|---:|---:|---:|---:|---:|---:|
| **2026-10-20** | 400 | 108 | **103** | **0** | 2 | 1 | 2 |
| **2026-10-21** | 400 | 108 | **103** | **0** | 2 | 1 | 2 |

Key takeaways:
- **Zero Unsound Proofs (`VerifiedBad = 0`)**: Replicated across both consecutive runs, resolving
  both false/invalid proof rejections from the 2026-10-16 campaign (`KLE071+1` and `SWV486+2`),
  which now certify strictly as `VerifiedGood`.
- **Replicate Stability**: 107 of 108 solved problems are identical. Exactly one borderline pair
  swapped under concurrent thread racing near 240 s: `SWV458+1` solved in 28.4 s on Oct 20 but
  timed out on Oct 21; `SWV457+1` timed out on Oct 20 but solved in 153.4 s on Oct 21 (`VerifiedGood`).
- **Production Resolution of Quadratic SOS Pre-flight**: Problems that previously hung silently
  (`BIO005+1`, `BIO006+1`, `CSR047+5`, `CSR052+4`, etc.) completed cleanly; `BIO005+1` and `BIO006+1`
  both solved as strictly certified theorems in both campaigns.
- **Proof-size limits**: `SET017+1` (49.3 MB on Oct 20; 38.2 MB on Oct 21) and `SET072+1`
  (45.2 MB on Oct 20; 38.1 MB on Oct 21) derived refutations in both runs but withheld proof
  text exceeding 32 MB.
- **Residual gaps**: `KLE132+1` and `LCL894+1` remain `Unknown` on incomplete AC-superposition replay
  in both runs; `ALG049+1` (8.2k nodes) timed out in the verifier (125 s vs. 120 s limit).

Provenance: Oct 20 commit `a38c8bc8` (SHA-256 `8029b1d6c1fee6b5b533365823755a659bca31eb33e9d4e1e92e3e23cf48f762`);
Oct 21 commit `c45227ff` (SHA-256 `fd60bd269efe77c249ba2531605b6223fed510df275e0446008c9cf0fd106d19`). Detailed
analysis and domain breakdowns are in [`reports/benchmarks/feq-2026-10.md`](../reports/benchmarks/feq-2026-10.md).

### Supplemental FEQ run, 2026-10-29

`~/crates/mrs-bench/results/campaign-casc30-feq-02-20261029-123324` completed
all 400 problems with the adopted candidate order `12,11,10,6,8,1,4,13`, eight
workers, `jobs=1`, and the official 240 s limit.

| Raw outcome | Count | Strict audit |
|:---|---:|:---|
| `Theorem` | 109 | 104 `VerifiedGood`, 0 `VerifiedBad` |
| `Timeout` | 219 | no proof to check |
| `GaveUp` | 72 | no proof to check |

The five generated proofs not strictly `VerifiedGood` were 3 `Unknown`
(`COM149+1`, `GEO340+1`, `KLE071+1`), one verifier timeout (`ALG049+1`), and
one omitted proof (`GEO559+1`, 57.46 MB). Thus the raw result is 109/400; the
strictly verified count is **104/400 (26.0%)**, with no errors or resource-outs.

On the same host and order, the Oct 28 FEQ artifact had 108 raw theorems but
only 92 `VerifiedGood`, including 12 rows classified `no_proof`. This run
retained all 92 and strictly verified 11 of those 12 rows; `KLE071+1` now has a
proof but remains `Unknown`, and `SWV458+1` is one new verified theorem. The
observed increase to 104 strict proofs is not a controlled source-change result:
both builds are dirty and have different binary hashes. It is also two below
the previously documented 8-core candidate run (106 `VerifiedGood` / 111 raw
theorems), so it does not replace that observation.

The host was `mtsdev02` (8 physical cores, 95,979 MB RAM); effective memory was
81,582 MB, below the configured 131,072 MB CASC allowance. No job reached the
memory limit. Peak RSS was 65,174 MB (`CSR037+5`); peak virtual memory was
79,607 MB on the same row. The dirty-tree provenance is commit
`3bb872130a77ea2f1586ff89ab69082fd14c09ff`, binary SHA-256
`2681fbf48120e1d619fcf60f3f12fa85f3ae25ffa0bcd821c0f5993fa0c0c1a7`. All
400 problem rows are unique and the raw/proof hashes match the audit bundle.
See the [FEQ candidate report](../reports/benchmarks/feq-candidate-portfolio-2026-10.md#5-supplemental-casc-30-feq-run-2026-10-29)
and [certification record](../CERTIFICATION_STATUS.md).

---

## CASC-30 UEQ standalone full-division campaigns, 2026-10-20 and 2026-10-21

Two consecutive campaigns evaluated all 300 problems in UEQ sequentially (`jobs=1`) with eight workers,
`MRS_HARDWARE=casc`, and official 240-second division limits on the 8-core Xeon E5-2407 host (`mtsdev02`):
- `campaign-casc30-ueq-W8CASCHJ1-02-20261020` (Oct 20)
- `campaign-casc30-ueq-W8CASCHJ1-02-20261021` (Oct 21)

| Campaign | Total problems | Refutations (`Unsatisfiable`) | `VerifiedGood` | `VerifiedBad` | `Unknown` | Verifier Timeout | Proof Omitted |
|:---|---:|---:|---:|---:|---:|---:|---:|
| **2026-10-20** | 300 | 124 | **120** | **0** | 4 | 0 | 0 |
| **2026-10-21** | 300 | 123 | **119** | **0** | 4 | 0 | 0 |

Key takeaways:
- **Zero Unsound Proofs (`VerifiedBad = 0`)**: Replicated across both runs, confirming the
  elimination of the 5 rejection bugs and 1 missing root from the 2026-10-16 campaign:
  `MVA008-1`, `MVA009-1`, `REL034-2` (on Oct 20), and `REL045-2` certify strictly as `VerifiedGood`,
  while `RNG009-5` and `RNG009-7` properly fail closed as `Unknown`.
- **Replicate Consistency**: 123 of 124 solves from Oct 20 re-solved identically on Oct 21 (>99%
  solve overlap). Only `REL034-2` timed out (206.0 s on Oct 20 vs 238.8 s timeout on Oct 21).
- **Residual AC replay barrier**: Exactly the same 4 proofs return `Unknown` across both runs
  (`GRP179-2`, `REL027-3`, `RNG009-5`, `RNG009-7`), all due to incomplete AC superposition rewrite replay.
- **Canonical hardware baseline**: On the physical 8-core host, mrs reliably achieves
  119–120 strictly verified refutations within 7–8 solves of the 16-core ceiling (127).

Provenance: Oct 20 commit `a38c8bc8` (binary SHA-256 `21e72729ecf09c86b78f35caa56d91a9b06c969771988fac806dcc68d3987ecb`);
Oct 21 commit `c45227ff` (binary SHA-256 `eb9a70780d9249618e62468501ebc56bce280f53a0051570fde2f0e0d2a99435`). Detailed
analysis and domain breakdowns are in [`reports/benchmarks/ueq-2026-10.md`](../reports/benchmarks/ueq-2026-10.md).

---

## CASC-J13 FEQ standalone full-division campaigns, 2026-10-20 and 2026-10-21

Two consecutive campaigns evaluated all 300 problems in CASC-J13 FEQ sequentially (`jobs=1`) with
eight workers, `MRS_HARDWARE=casc`, and official 180-second division limits on `mtsdev03`:
- `campaign-casc-j13-03-feq-CASCHJ1-20261020` (Oct 20)
- `campaign-casc-j13-03-feq-CASCHJ1-20261021` (Oct 21)

| Campaign | Total | Refutations (`Theorem`) | `VerifiedGood` | `VerifiedBad` | `Unknown` | Verifier Timeout | Proof Omitted |
|:---|---:|---:|---:|---:|---:|---:|---:|
| **2026-10-20** | 300 | 68 | **68** | **0** | 0 | 0 | 0 |
| **2026-10-21** | 300 | 69 | **68** | **0** | 0 | 0 | 1 |

Key takeaways:
- **100% Strict Certification on Emitted Proofs**: Every single emitted refutation passed
  strict verification without exception across both runs (0 `VerifiedBad`, 0 `Unknown`).
- **All 68 Oct 20 Solves Replicated**: All 68 `VerifiedGood` refutations from Oct 20 re-solved
  and certified on Oct 21, including `MGT091+1` (89.96 s / 89.28 s) and `SET101+1` (0.44 s).
- **New Solve `SWV406+1`**: Solved on Oct 21 in 162.75 s wall time (vs 178.84 s timeout on Oct 20),
  deriving an 83.4 MB proof (319,894 nodes) that was withheld under `--proof-bytes-limit 32000000`.
- **Speed**: Solves in this division are predominantly sub-second or single-digit seconds,
  with median solve times under 1.9 s (over 46% solved in < 1 s, over 60% in < 5 s).
- **Large proofs verified**: Multiple proofs exceeded 8 MB (`MGT005+1` at 8.3 MB, `SEV677+1` at 16.9 MB,
  `MGT079+1` at 23.1 MB with 137k nodes), all certifying strictly in under 3 seconds verifier time.

Provenance: Oct 20 commit `a38c8bc8` (SHA-256 `f1c84643ab459fca2f4b29b8def0fbbd9418559b271eadb178aedcf6e5a65bc5`);
Oct 21 commit `c45227ff` (SHA-256 `53e2c5a6071ddd912b65e497ca455effb5e39ea813085f25a3d4a0708560effc`). Detailed
analysis and domain breakdowns are in [`reports/benchmarks/feq-j13-2026-10.md`](../reports/benchmarks/feq-j13-2026-10.md).

---

## CASC-J13 UEQ standalone full-division campaigns, 2026-10-20 and 2026-10-21

Two consecutive campaigns evaluated all 400 problems in CASC-J13 UEQ sequentially (`jobs=1`) with
eight workers, `MRS_HARDWARE=casc`, and official 180-second division limits on the 8-core Xeon host (`mtsdev04`):
- `campaign-casc-j13-04-ueq-CASCHJ1-20261020` (Oct 20)
- `campaign-casc-j13-04-ueq-CASCHJ1-20261021` (Oct 21)

| Campaign | Total problems | Refutations (`Unsatisfiable`) | `VerifiedGood` | `VerifiedBad` | `Unknown` | Verifier Timeout | Proof Omitted |
|:---|---:|---:|---:|---:|---:|---:|---:|
| **2026-10-20** | 400 | 120 | **112** (re-audited 118) | 6 | 2 | 0 | 0 |
| **2026-10-21** | 400 | 119 | **117** | **0** | 2 | 0 | 0 |

Key takeaways:
- **Production Confirmation of Leaf Symmetry Fix (`b1033d3`)**: In the Oct 20 run, 6 refutations
  failed strict audit due to equality literal orientation flips in cited problem leaves (`GRP178-1`,
  `GRP183-3`, `GRP186-1`, `REL026-3`, `REL041-2`, `REL045-2`). In the Oct 21 campaign, with the fix
  integrated into the binary, **all six problems certified natively as `VerifiedGood`**, achieving
  **117 `VerifiedGood`** and **0 `VerifiedBad`**.
- **Solve set delta**: `REL027-3` solved in 84.8 s on Oct 21 (timed out on Oct 20) and certified as `VerifiedGood`.
  Two borderline problems near 180 s (`ALG240-1` at 178.3 s and `NUN133-1` at 159.5 s on Oct 20) timed out on Oct 21.
- **Residual AC replay barrier**: Only `RNG009-5` and `RNG009-7` return `Unknown` across both runs due
  to incomplete AC superposition rewrite replay.
- **Zero process errors or memory blowups**: Both runs completed 100% of jobs with clean telemetry.

Provenance: Oct 20 commit `a38c8bc8` (binary SHA-256 `c881d56f47b848d507017f4f3a4cb58fa24da0c4e3d8e267c45bc6c0d4e7ae94`);
Oct 21 commit `c45227ff` (binary SHA-256 `088f4b1e613660d094e20185b0dd23e3ce73f70c7fdaee710b4e91cc6cf5da63`). Detailed
analysis and domain breakdowns are in [`reports/benchmarks/ueq-j13-2026-10.md`](../reports/benchmarks/ueq-j13-2026-10.md).

---

## Cooperative UEQ greedy candidate portfolio (2026-10-26)

The solo-derived candidate portfolio `6,12,2,11,1,8,7,15` was evaluated once
on each edition with eight workers, `MRS_HARDWARE=casc`, and sharing disabled.
These are raw SZS results, not a strict audit or a replacement for the verified
baselines above:

| Edition | Total | SZS `Unsatisfiable` | `Timeout` | `GaveUp` | Nonempty proof blocks | Empty proof blocks | Oct 21 raw refutations | Raw delta |
|:---|---:|---:|---:|---:|---:|---:|---:|---:|
| CASC-30 | 300 | 128 | 166 | 6 | 79 | **49** | 123 | +5 |
| CASC-J13 | 400 | 117 | 269 | 14 | 81 | **36** | 119 | −2 |

No strict proof audit is recorded for either candidate artifact. A nonempty
proof block is not necessarily a valid proof, and the empty blocks are not
counted as certified results. In CASC-J13, 47 of the 117 raw `Unsatisfiable`
rows have no expected reference label and consequently have `verdict=unknown`;
the SZS count, rather than the harness verdict, is shown here. The candidate
runs are single observations on dirty builds with distinct binary hashes and
are not controlled comparisons against the October 21 runs. Do not promote the
candidate order from these results. Full solve-set deltas, provenance, and the
proof-output investigation are in the
[`UEQ candidate report`](../reports/benchmarks/ueq-candidate-portfolio-2026-10.md)
and [UI-11](../policies/unresolved-issues.md#ui-11--ueq-candidate-refutations-have-empty-tstp-proof-blocks).

---

## UEQ shipped-schedule follow-up campaigns (2026-10-28)

Two later full-division runs used the shipped `casc_ueq` order with eight
workers and `jobs=1`. They are supplemental results, not replacements for the
canonical baselines above: both metadata files record `git_dirty=true` and
distinct binary hashes. The J13 run explicitly used eight workers (`MRS_WORKERS=8`)
on a host reporting 16 physical cores; that host count does not mean the run
used 16 workers. The J13 run used the `adaptive` profile rather than `casc`.
The CASC-30 host had 96,350 MB RAM rather than the full 128 GB CASC allowance.

| Edition | Total | Raw SZS `Unsatisfiable` | Strict `VerifiedGood` | Other refutation audit | `Timeout` | `GaveUp` |
|:---|---:|---:|---:|:---|---:|---:|
| CASC-J13 | 400 | 121 | **120** | 1 `no_proof` (`REL045-2`) | 260 | 19 |
| CASC-30 | 300 | 124 | **124** | none | 166 | 10 |

There were no `VerifiedBad` proofs. CASC-30's 124 refutations all passed the
strict audit; the J13 `REL045-2` raw status is not a certified solve because
its output contained no TSTP derivation. The recorded J13 maximum of 79,521 MB
is **virtual memory**, not RSS; no RSS measurements were archived for that run.
For CASC-30, the maximum recorded RSS was 32,016 MB and the maximum virtual
peak was 51,946 MB. Full provenance, timing and memory details, and the J13
proof-output anomaly are in the
[`October 28 UEQ follow-up report`](../reports/benchmarks/ueq-follow-up-2026-10-28.md)
and [UI-12](../policies/unresolved-issues.md).

---

## Supplemental combined CASC-J13 certification campaign (2026-10-28)

`~/crates/mrs-bench/results/cert-j13-20261028-093240` covered all 800 FEQ,
FNE, and UEQ problems with eight workers and `jobs=1`. It generated 232 raw
refutations: FEQ 74/300, FNE 39/100, and UEQ 119/400. The archived audit had
189 `VerifiedGood`, 1 `VerifiedBad` (`GEO526+1`), 41 `no_proof`, and 1
`proof_omitted`. A strict re-audit at HEAD `31b81f3` certifies **190/232**:
`GEO526+1` now passes following the strict condensation fix, for 190
`VerifiedGood`, 0 `VerifiedBad`, 41 `no_proof`, and 1 `proof_omitted` overall.

This does not replace a baseline. The producer binary (SHA-256
`222464664d2bad81393aafa09f5514ac824a8ce86434c1bfe6762532a35bbc76`) was
stale relative to its dirty `df40f564` source tree, as the run log warns. Forty
refutations had empty proof envelopes (5 FEQ, 35 UEQ); the 41st `no_proof` row,
`REL045-2`, had a header-only proof and is tracked separately in UI-12. Current
source spot checks generate strictly verified proofs for `NUM853+2` and
`REL024-1`, but do not certify the old archive or establish a full-division
re-run. The host had 16 physical cores, so `MRS_HARDWARE=casc`'s eight workers
were not CPU-pinned to an eight-core simulation. See the [full report](../reports/benchmarks/cert-j13-2026-10-28.md),
[certification status](../CERTIFICATION_STATUS.md), and
[UI-11](../policies/unresolved-issues.md#ui-11--ueq-candidate-refutations-have-empty-tstp-proof-blocks).

---

## Canonical full CASC-J13 certification campaign (2026-10-30)

`~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261030`
covered the complete 800-problem CASC-J13 corpus (FEQ, FNE, and UEQ) under
canonical competition constraints: eight workers, `MRS_HARDWARE=casc`,
sequential `jobs=1`, and official 180 s limits on the dedicated 8-physical-core
host `mtsdev02`. It generated **249 raw refutations**:
- **FEQ:** 70 / 300 `Theorem`
- **FNE:** 38 / 100 `Theorem`
- **UEQ:** 141 / 400 `Unsatisfiable`

Archived strict audit certified **248 `VerifiedGood`, 0 `VerifiedBad`, 1 `Unknown`,
0 `no_proof`, 0 `proof_omitted`**. All 70 FEQ and 38 FNE refutations certified
cleanly (100.0%). UEQ achieved **140 `VerifiedGood`** (+27 over the October 16
combined baseline of 113). Re-audit with the AC multiset operand absorption fix
in `mrs-proof-kernel` strictly certifies the remaining `Unknown` (`LAT142-1`),
achieving **249/249 strictly certified (100.0%)** with zero `VerifiedBad`.
Zero `no_proof` rows occurred across the 800 problems, and `REL045-2` derived a
complete 25.8 KB proof and certified `VerifiedGood` (confirming UI-12 under live
campaign conditions). See the [campaign report](../reports/benchmarks/cert-j13-2026-10-30.md).

---

## Full CASC-J13 follow-up campaign (2026-11-03)

`~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103`
evaluated all 800 CASC-J13 FEQ, FNE, and UEQ problems with eight workers,
`MRS_HARDWARE=casc`, `jobs=1`, auto schedule, and official 180 s limits. It
generated **253 refutations**: FEQ 72/300, FNE 38/100, and UEQ 143/400. The
archived strict audit certified **253/253 `VerifiedGood`**, with 0 `VerifiedBad`,
`Unknown`, proof omissions, or missing proofs. There were no process errors or
resource-outs.

Against the October 30 full campaign, this is +4 raw and strictly certified
refutations after re-auditing the October 30 `LAT142-1` proof: +2 FEQ (`GEO277+1`,
`SWB073+1`), no FNE change, and +2 UEQ (`KLE108-10`, `REL024-2`). All 249
October 30 solved problems were retained. Twelve other changed SZS statuses
were `GaveUp`/`Timeout` flips among unsolved problems. The producers were
different dirty builds, so this single-run delta is observational, not causal.

The run used the same eight-core host and CASC profile, but that host had 95,979
MB RAM and reported only 81,582 MB effective memory against the 128 GiB
allowance. This is the latest full-campaign observation, not a standardized
baseline or official competition result. See the [full report](../reports/benchmarks/cert-j13-2026-11-03.md)
for timing, memory, checksums, and detailed provenance.

---

## CASC-J13 FNE explicit-portfolio experiment (2026-11-04)

`~/campaign-casc-j13-W8CASCHJ1-04-1_2_3_4_6_11_13_15_20261104` evaluated all
100 FNE problems with `MRS_HARDWARE=casc`, eight workers, explicit portfolio
`1,2,3,4,6,11,13,15`, `MRS_SHARED_POOL_INTERVAL=0`, sequential `jobs=1`, and
the official 180 s limit. It generated **37 theorems**, all **37 `VerifiedGood`**.
Three other rows (`NLP260+1`, `NLP261+1`, `NLP262+1`) ended in exit-137
`SIGKILL` errors, cause unconfirmed; they must not be reported as confirmed
OOMs. No proof was rejected, unknown, or omitted.

The run strictly certified one fewer problem than the November 3 full
`casc_fne` campaign (37 vs 38), losing `CSR116+19` and adding no solve. It had
37 rather than the October 22 candidate run's 39 `VerifiedGood`; 34 certified
problems were common. `KRS261+1`, whose October 22 proof was omitted at 55.6 MB,
emitted a 10.17 MB proof and verified here. All are single-run observations
across different dirty builds/hosts. See the [full report](../reports/benchmarks/fne-j13-explicit-portfolio-2026-11-04.md)
for the solve-set differences, kill telemetry, audit identity, and provenance.

---

## CASC-J13 FEQ explicit-portfolio campaign (2026-11-05)

The explicit portfolio `[1,2,3,4,6,8,12,13]` evaluated all 300 FEQ problems
with eight workers, sharing disabled, sequential `jobs=1`, and the official
180-second CASC-J13 limit. It returned **69 theorems**, all **69
`VerifiedGood`**; the other outcomes were 160 `Timeout`, 68 `GaveUp`, and three
`Error`. The strict audit found no `VerifiedBad`, `Unknown`, verifier timeout,
or proof omission.

Three rows (`CSR036+5`, `SWX209+1`, `SWX211+1`) ended in exit-137 `SIGKILL`
errors with cause unconfirmed; they are not confirmed OOMs. The host had 95,969
MB RAM and reported 81,573 MB effective memory against the 128-GiB `casc`
allowance. This is another single dirty-build observation, not a basis to
change the FEQ schedule. Against Nov 3, 68 solves are common, the Nov 5 run adds
`GEO494+1`, and Nov 3 has four solves not reproduced. Against the earlier
8-core candidate, 66 are common; its six unique solves are not reproduced here.
See the [full report](../reports/benchmarks/feq-j13-explicit-portfolio-2026-11-05.md)
for the solve-set lists, timing, memory, audit identity, and provenance.

---

## CASC-30 all-division attempt interrupted during ICU (2026-11-03)

`~/crates/mrs-bench/results/campaign-casc30-full-W8CASCHJ1-01-20261103` was
launched with canonical settings on `mtsdev01` (8 physical cores, 8 workers,
`MRS_HARDWARE=casc`, `jobs=1`, official limits). Its manifest contains **1,101
jobs**, but `run.csv` contains **1,032 rows**: the first five divisions
completed, then only 32 of 101 ICU jobs. The log stops at `1032/1101` after
`CSI007+1`; `CSI008+1` is the next manifest entry, with 69 ICU rows absent.
The saved search rows produced **357 raw solves**:

| Division | Saved / planned | Raw solves | Strict audit |
|:---|---:|---:|:---|
| UEQ | 300 / 300 | 144 `Unsatisfiable` | 144 `VerifiedGood` |
| FNE | 100 / 100 | 44 `Theorem` | 44 `VerifiedGood` |
| FEQ | 400 / 400 | 112 `Theorem` | 109 `VerifiedGood`, 2 `Unknown`, 1 verifier timeout |
| EPU | 100 / 100 | 11 `Unsatisfiable` | 11 `VerifiedGood` |
| EPS | 100 / 100 | 44 `Satisfiable` | 40 certified models, 4 inconclusive |
| ICU | 32 / 101 | 2 `Theorem` | 2 `VerifiedGood`; 69 jobs missing |

Among the saved rows, the audit therefore certifies **310 refutations + 40
models = 350 results**, with **0 `VerifiedBad`**. There were no recorded
`Error`/`ResourceOut` rows, but the missing ICU tasks have no outcome. The
strictly certified set has three additions (`SWV459+1`, `LAT230-10`,
`REL036-2`) and one loss (`LCL416-10`) versus a current-kernel re-audit of the
October 30 saved proofs: +2 net. This is a single comparison between dirty
producer builds, not a paired or causal estimate. The operator reports a host
reboot during ICU; the archive locates the stop but cannot establish its cause.
See the [campaign report](../reports/benchmarks/cert-30-2026-11-03.md) and the
[remote reboot investigation guide](../guides/remote-only-work.md#investigating-a-campaign-host-reboot).

## CASC-30 UEQ explicit-portfolio campaign (2026-11-05)

The explicit portfolio `[1,2,3,6,7,8,11,12]` completed all 300 UEQ problems
with eight workers, `MRS_HARDWARE=casc`, `jobs=1`, sharing disabled, and the
official 240-second limit. It returned **142 `Unsatisfiable`**, 148 `Timeout`,
and 10 `GaveUp`; all 142 refutations passed the archived strict audit as
`VerifiedGood`, with no `VerifiedBad`, `Unknown`, proof omissions, errors, or
resource-outs.

Against the November 3 shipped-schedule observation (144/300), 132 certified
problems are common, the candidate has 10 unique solves, and November 3 has 12
unique solves. The two observed sets have a 154-problem union; this is not a
tested 154/300 portfolio. The runs used different dirty builds and hosts, so
the −2 count difference and per-problem flips do not establish a schedule
effect. The October 28 124/300 run is an older supplemental observation from
`mtsdev01`, not the same host as this November 5 run (`mtsdev02`) and not the
repository's established 127/300 October 7 reference. October 29's 149/300
strict result remains supplemental because it came from an unpinned 16-core
host with 25 memory resource-outs. See the [full November 5 report](../reports/benchmarks/ueq-casc30-explicit-portfolio-2026-11-05.md)
for the solve-set lists, audit identity, memory caveat, and provenance.

A second November 5 explicit run used `[1,2,5,6,7,8,11,12]` and strictly
verified **148/300**. Its 22 `ResourceOut` rows all cite memory, and it ran on
an unpinned 16-physical-core host with 54,198 MB effective memory. Although the
two portfolios differ by strategy 3 versus 5, they used different producer
binaries and have different audited corpus digests; do not read 148 versus 142
as a causal strategy effect. The full report records the ID-level overlap and
the sibling run's provenance.

## CASC-30 all-division attempt interrupted during ICU (2026-10-30)

The October 30 archive
`~/crates/mrs-bench/results/campaign-casc30-full-W8CASCHJ1-01-20261030` has the
same completeness signature: 1,101 manifest jobs, 1,032 rows, and a stop after
`CSI007+1` before the next ICU job, `CSI008+1`. The previously used “full” and
1,032-problem descriptions were incorrect; 69 ICU jobs have no result row.
Among the saved rows, the current-kernel re-audit certifies **308 refutations
+ 40 EPS models (348 results)**, with **0 `VerifiedBad`**; it resolves
`KLE071+1` (node `c11506`). See the [corrected October 30 report](../reports/benchmarks/cert-30-2026-10-30.md).

---

## Cooperative FNE candidate portfolio campaigns (2026-10-21 and 2026-10-22)

Following solo strategy sweeps and greedy set-cover analysis, the candidate 8-strategy
portfolio `[s11, s13, s04, s08, s15, s07, s03, s01]` was evaluated cooperatively across three campaigns:
- `casc-30/coop-fne-candidate-20261021` on `teenf9901` (240 s official limit)
- `casc-j13/coop-fne-candidate-20261021` on `tlpnf9701` (180 s official limit)
- `casc-j13/coop-fne-candidate-03-20261022` on canonical 8-core host `mtsdev03` (180 s official limit)

| Campaign | Edition | Host | Total | Refutations (`Theorem`) | `VerifiedGood` | `VerifiedBad` | `Unknown` | Proof Omitted |
|:---|:---|:---|---:|---:|---:|---:|---:|---:|
| **`coop-fne-candidate-20261021`** | CASC-30 | `teenf9901` (32c) | 100 | **45** | **45** | **0** | 0 | 0 |
| **`coop-fne-candidate-20261021`** | CASC-J13 | `tlpnf9701` (32c) | 100 | **38** | **38** | **0** | 0 | 0 |
| **`coop-fne-candidate-03-20261022`** | CASC-J13 | `mtsdev03` (8c) | 100 | **40** | **39** | **0** | 0 | 1 |

Key takeaways:
- **CASC-30 Breakthrough (+4 verified)**: Solves 45/100, retaining all 41 baseline solves and
  adding four hard logic calculi theorems via Strategy 13: `LCL370+2` (61.0 s), `LCL373+2` (66.6 s),
  `LCL390+2` (91.7 s), and `LCL403+2` (92.7 s).
- **CASC-J13 Breakthrough (+4 refutations / +3 verified)**: On canonical 8-core hardware (`mtsdev03`),
  derives 40 refutations (39 `VerifiedGood`, 1 `proof_omitted` `KRS261+1`), adding `LCL373+2`, `LCL382+1`,
  `LCL390+2`, `CSR116+8`, `CSR116+38`, and `PRD001+1`.
- **Flawless Strict Soundness**: 100% of emitted proofs certified strictly with zero `VerifiedBad`.
- Detailed report: [`reports/benchmarks/fne-candidate-portfolio-2026-10.md`](../reports/benchmarks/fne-candidate-portfolio-2026-10.md).

### MultiQueue hybrid campaigns (`casc_fne_mq_hybrid`, 2026-10-22)

The hybrid portfolio combining four base strategies (`[s11, s13, s04, s15]`) and four MultiQueue
archetypes (`[mq_0, mq_1, mq_2, mq_5]`) was evaluated with 8 workers across three campaigns:
- `cooperative-fne-mq-hybrid-no-sharing` on `teenf9901` (240 s): **45 Theorems** (42 `VerifiedGood`, 0 `VerifiedBad`, 2 `Unknown`, 1 `proof_omitted`).
- `cooperative-fne-j13-04-mq-hybrid-no-sharing` on `mtsdev04` (180 s, 8 cores): **37 Theorems** (all 37 `VerifiedGood`, 100%).
- `cooperative-fne-j13-mq-hybrid-no-sharing` on `tlpnf9701` (180 s, 32 cores): **41 Theorems** (all 41 `VerifiedGood`, 100%).

While MQ-hybrid reaches 41 solves on uncongested 32-core systems, on canonical 8-core hardware (`mtsdev03`/`mtsdev04`)
the pure base candidate portfolio `[11, 13, 4, 8, 15, 7, 3, 1]` achieves higher certified yield (39 VG / 40 thm vs 37 VG)
and avoids strict factoring step limits. Full report: [`reports/benchmarks/fne-multiqueue-2026-10.md`](../reports/benchmarks/fne-multiqueue-2026-10.md).

---

## Peak memory and large proofs by division

The table reports the maximum per-problem `peak_memory_mb` in the listed
campaign and the count of emitted proofs whose `proof_bytes` is **greater than
8 MB (8,000,000 bytes)**. This is the campaign row's observed per-problem peak,
not the host's installed RAM or configured ceiling. Where available, distinguish
`peak_virtual_mb` (VmPeak) from `peak_rss_mb`; a virtual peak is not resident
memory. EPS produces model certificates rather than refutation proofs, so a
proof-size count does not apply.

| Edition | Division | Campaign | Max per-problem peak memory | Emitted proofs >8 MB |
|:---|:---|:---|---:|---:|
| CASC-J13 | FEQ | `~/crates/mrs-bench/results/campaign-casc-j13-W8C8J1-20261016` | 70,108 MB (`CSR025+5`) | 7 |
| CASC-J13 | FEQ | `~/crates/mrs-bench/results/campaign-casc-j13-03-feq-CASCHJ1-20261021` | 64,650 MB (`CSR036+5`) | 3 (+ 1 omitted >32 MB) |
| CASC-J13 | FEQ | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261030` | 75,511 MB (`CSR066+5`) | 6 |
| CASC-J13 | FEQ | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103` | 75,511 MB virtual (`CSR025+5`; RSS 65,252 MB at `CSR036+5`) | 6 |
| CASC-J13 | FEQ | `~/campaign-casc-j13-feq-W8CASCHJ1-04-1_2_3_4_6_8_12_13_20261105` | 79,137 MB virtual (`SWX210+1`; RSS max 58,593 MB at `CSR025+5`) | 1 |
| CASC-J13 | FNE | `~/crates/mrs-bench/results/campaign-casc-j13-W8C8J1-20261016` | 66,771 MB (`NLP261+1`) | 3 |
| CASC-J13 | FNE | `~/crates/mrs-bench/results/casc-j13/coop-fne-candidate-03-20261022` | 58,864 MB (`NLP261+1`) | 3 (+ 1 omitted >32 MB) |
| CASC-J13 | FNE | `~/crates/mrs-bench/results/cooperative-fne-j13-04-mq-hybrid-no-sharing` | 61,461 MB (`NLP260+1`) | 3 |
| CASC-J13 | FNE | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261030` | 89,262 MB (`NLP261+1`) | 3 |
| CASC-J13 | FNE | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103` | 89,262 MB virtual / 76,227 MB RSS (`NLP260+1`) | 3 |
| CASC-J13 | FNE | `~/campaign-casc-j13-W8CASCHJ1-04-1_2_3_4_6_11_13_15_20261104` | 60,758 MB RSS (`NLP260+1`, `SIGKILL`; VmPeak unavailable) | 3 |
| CASC-J13 | UEQ | `~/crates/mrs-bench/results/campaign-casc-j13-W8C8J1-20261016` | 73,685 MB (`ROB015-10`) | 0 |
| CASC-J13 | UEQ | `~/crates/mrs-bench/results/campaign-casc-j13-04-ueq-CASCHJ1-20261021` | 57,732 MB (`ROB015-10`) | 0 |
| CASC-J13 | UEQ | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261030` | 77,830 MB (`GRP181-1`) | 0 |
| CASC-J13 | UEQ | `~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103` | 75,266 MB virtual (`GRP181-1`; RSS 47,881 MB at `RNG021-6`) | 0 |
| CASC-30 | FEQ | `~/crates/mrs-bench/results/campaign-casc30-feq-W8CASCHJ1-01-20261020` | 64,651 MB (`CSR037+5`) | 5 |
| CASC-30 | FEQ | `~/crates/mrs-bench/results/campaign-casc30-feq-W8CASCHJ1-01-20261021` | 64,651 MB (`CSR037+5`) | 5 (+ 2 omitted >32 MB) |
| CASC-30 | FEQ | `~/crates/mrs-bench/results/campaign-casc30-feq-02-20261029-123324` | 79,607 MB virtual (`CSR037+5`; RSS 65,174 MB) | 5 (+ 1 omitted >32 MB) |
| CASC-30 | UEQ | `~/crates/mrs-bench/results/campaign-casc30-ueq-W8CASCHJ1-02-20261020` | 63,428 MB (`ROB005-1`) | 0 |
| CASC-30 | UEQ | `~/crates/mrs-bench/results/campaign-casc30-ueq-W8CASCHJ1-02-20261021` | 67,525 MB (`ROB005-1`) | 0 |
| CASC-30 | UEQ | `~/crates/mrs-bench/results/campaign-casc-30-ueq-CASCHJ1-97-20261029` | 94,366 MB virtual (`GRP181-2`; RSS unavailable) | 0 |
| CASC-30 | FNE | `~/crates/mrs-bench/results/campaign-casc30-fne-W8CASCHJ1-99-20261019` | 69,716 MB (`BOO109+1`) | 4 |
| CASC-30 | FNE | `~/crates/mrs-bench/results/casc-30/coop-fne-candidate-20261021` | 70,669 MB (`BOO109+1`) | 5 |
| CASC-30 | FNE | `~/crates/mrs-bench/results/cooperative-fne-mq-hybrid-no-sharing` | 64,723 MB (`NLP260+1`) | 4 (+ 1 omitted >32 MB) |
| CASC-30 | EPS | `~/crates/mrs-bench/results/campaign-casc30-eps-W8CASCHJ1-01-20261019` | 33,731 MB (`SYN888-1`) | N/A (model certificates; no `proof_bytes`) |
| CASC-30 | EPS | `~/crates/mrs-bench/results/campaign-casc30-eps-W8CASCHJ1-99-20261026` | 66,644 MB (`SYN888-1`; 34,002 MB RSS) | N/A (model certificates; no `proof_bytes`) |
| CASC-30 | EPU | `~/crates/mrs-bench/results/campaign-casc30-epu-W8CASCHJ1-02-20261019` | 25,692 MB (`HWV081-1`) | 2 |
| CASC-30 | ICU | `~/crates/mrs-bench/results/campaign-casc30-icu-W8CASCHJ1-97-20261019` | 53,772 MB (`EEE009+1`) | 0 |

These are the largest observed values and large-proof counts in the named
campaigns, not cross-run maxima or stable properties of each division. The
CASC-J13 UEQ row uses the combined 2026-10-16 campaign (114 generated
refutations, 113 strict `VerifiedGood`, one `Unknown`); the separate
syntactic-recovery run has its own artifacts and slightly different peak.
Campaign metadata and per-row output contain the hardware, binary hash and
raw `proof_bytes`/`proof_emitted` values used to derive the table.

---

## `casc-30` EPS, before and after the 2026-09 tier-routing work

| file | what |
|---|---|
| `eps-casc-sim-20260928-run.csv` | `casc-30` EPS through `casc.sh --divisions eps --casc-times`, 120 s, CASC 8-worker dual split (`workers=7+1`), 32-core Xeon / 128 GB. **42/100 solved, 0 reference violations, 0 invalid models.** |
| `eps-casc-sim-20260928-audit-summary.txt` | The `audit_casc_proofs` report for that run: 38 of the 42 models kernel-certified, 0 invalid, 4 `Inconclusive` on the kernel's evaluation work cap. |
| `eps-casc-sim-20260928-summary.tsv` | A local re-measurement of the same division, certified track alone, on a 2-core host under `casc-sim`. Same 42 solved. Kept because it carries the refusal-reason telemetry (`cert_tier`) per problem. |
| `eps-lowram-20260928-summary.tsv` | The same 42 on the same 2-core / 15 GB host after the grounding budget was changed to track memory. Confirms the memory work is coverage-neutral on the box that motivated it, and is the reference for what the box can now afford. |

The baseline for comparison is `cert-eps-20260926` in the same results tree; the
comparison table, including the +30 / 0 gained-versus-lost split and the
10× drop in mean time on solved rows, is in
[`../reports/benchmarks/eps-2026-09.md`](../reports/benchmarks/eps-2026-09.md).

Provenance: `cert-eps-20260928/run_meta.json` records `git_commit 95f7984e`,
branch `main` — the merge of `feat/eps-casc-sim-exploration` into `main`, with
all six of that branch's commits as ancestors. So this run measures the merged
result. `95f7984` also carries intervening mainline work beyond the branch tip,
and `git_dirty: true` records an incidental local modification, so the number
belongs to the merge rather than to the branch tip in isolation. The archived
streams confirm which changes ran: every solved row carries `cert_tier=2` and
`stopped=portfolio`.

## `casc-30` EPS, 2026-10-19 CASC-mode campaign

`campaign-casc30-eps-W8CASCHJ1-01-20261019` ran the complete 100-problem EPS
division with `MRS_HARDWARE=casc`, eight workers, `jobs=1`, and the official
120-second clock. It returned **44 `Satisfiable` answers**; strict model audit
certified **40**, found **0 invalid models**, and left **4 inconclusive**. The
remaining 56 problems returned no model answer (10 `GaveUp`, 46 `Timeout`).
The four inconclusive model checks are `NLP115-1`, `NLP118-1`, `NLP120-1`, and
`NLP123-1`.

Compared with `cert-eps-20260928`, all 38 previously certified models are
retained, and `SYN441-1` and `SYN529-1` are newly certified: **+2 certified
models, no certified-model regressions**. The four inconclusive model checks are
unchanged. Thus raw and certified coverage both rise from 42/38 to 44/40. The
models for `SYN441-1` and `SYN529-1` were inconclusive in the September run, so
these are also two model-checking recoveries, not merely new solver answers.
Compared with `cert-eps-20260926`, the run retains all four previously
certified models and adds 36, with no losses. These are archived model-set
comparisons across different builds and campaigns, not a matched A/B.

The run used an 8-physical-core Xeon E5-2407 host with 96,350 MB RAM, below the
nominal 128-GiB CASC allowance; the prover reported 81,897 MB effective memory.
The maximum observed per-problem peak was 33,731 MB (`SYN888-1`), and no problem
ended at a resource limit. On `SYN441-1` and `SYN529-1`, the portfolio worker was
terminated at the 118-second division budget after the certification worker had
already returned a verified model. The certified `Satisfiable` result remained
valid in both cases.

Provenance: `run_meta.json` records commit `40278337`, `git_dirty=true`, Rust
1.99.1, and binary SHA-256
`a2f8178145f688bdf1deeb47648938d88d7d0039a19d8754237901aa458b046d`. See the
[EPS certification summary](../CERTIFICATION_STATUS.md) and the EPS
[intermittency list](intermittency.md).

## `casc-30` EPS, 2026-10-26 CASC-profile rerun

`campaign-casc30-eps-W8CASCHJ1-99-20261026` reran all 100 problems with
`MRS_HARDWARE=casc`, eight workers, `jobs=1`, and the official 120-second limit.
It returned **44 reference-matched `Satisfiable` answers**, 13 `GaveUp`, and 43
`Timeout`, with no `Error` or `ko` rows. The solved problem set is identical to
the 2026-10-19 campaign; `HWV063-1`, `HWV077-1`, and `HWV080-1` changed only
from `Timeout` to `GaveUp`. These are still unsolved rows, not coverage changes.

This was a `casc` profile run on a host with 128,019 MB RAM; the engine detected
16 physical cores and the run metadata reports 32 CPUs. The profile uses the
fixed CASC worker/memory allowances but does not pin CPUs, so this is not an
eight-physical-core simulation. All 44 answers selected the Tier-2 certifier;
the ordinary portfolio produced no unique solve. The archived `certification/`
directory is empty, however, so this run has no independent strict-kernel model
audit and does not establish 44 kernel-certified models.

The run metadata records commit `ff316de52f297c5014722ef04efc594d3b1bb1a`, a
dirty worktree, Rust 1.99.1, and binary SHA-256
`222464664d2bad81393aafa09f5514ac824a8ce86434c1bfe6762532a35bbc76`. For the
timings, track split, audit caveat, and stage-marker interpretation, see the
[EPS benchmark report](../reports/benchmarks/eps-2026-09.md#full-casc-profile-rerun-2026-10-26-ff316de).

## `casc-30` EPU, 2026-10-19 CASC-mode campaign

`campaign-casc30-epu-W8CASCHJ1-02-20261019` ran all 100 EPU problems with
`MRS_HARDWARE=casc`, eight workers, `jobs=1`, and the official 120-second
clock. It generated **11 refutations**; all **11 are strict `VerifiedGood`**,
with zero `VerifiedBad`, checker timeouts, or inconclusive proofs. The other
89 rows were 27 `GaveUp` and 62 `Timeout`.

This is **two more strictly certified solves** than both `cert-epu-20260926`
and `campaign-casc30-epu-W8C8J1-20261002`: all nine previously certified
problems remain certified, and `HWV078-1` and `MSC024-1` are new. Neither
earlier audit contained a `VerifiedBad` proof. This is a genuine full-division
gain in the archived strict solve set, not yet a replicated estimate of the
coverage rate.

Both new proofs came from the bounded EPR equality route (`epr_route=epr_equality`):
`HWV078-1` refuted in 53.4 s with a 52,857-node, 13,382,823-byte proof emitted
by `derivation_loop`; `MSC024-1` refuted in 4.5 s with a 26,189-node,
8,057,596-byte proof emitted by `lrat_lift`. The former 8-MiB proof-output cap
would have omitted `HWV078-1`; the current 32-MiB default allowed strict
replay. These successes address two earlier failure modes: the HWV078-1
ground-fallback proof extraction failure and the MSC024-1 grounding/LRAT
reconstruction gap. See UI-5 in
[`policies/unresolved-issues.md`](../policies/unresolved-issues.md).

The eight-physical-core host had 95,979 MB RAM, below the nominal 128-GiB CASC
allowance; the prover reported 81,582 MB effective memory. Peak observed
per-problem memory was 25,692 MB (`HWV081-1`); no problem hit a resource limit.
Provenance: commit `40278337`, dirty tree, Rust 1.99.1, binary SHA-256
`947aba9b604307f33e86d595b6112def78b42925f3a6ebeefac114aaf7cb9c96`. This is
one CASC-shaped measurement, so repeat the paired grounding-off/on comparison
at the same 8-core, `jobs=1` shape before attributing the gain causally to the
EPR grounding change. Per-problem solve signatures are in
[`intermittency.md`](intermittency.md).

## `casc-30` EPU, 2026-10-26 adaptive-mode follow-up

`campaign-casc30-epu-W8C8J1-20261026` completed all 100 problems with the
official 120-second limit, eight requested workers, and `jobs=1`. It returned
**11 `Unsatisfiable`**, all **11 strict `VerifiedGood`**, with zero
`VerifiedBad`, checker timeouts, or inconclusive proofs; the other 89 were 27
`GaveUp` and 62 `Timeout`. All 100 processes exited successfully and emitted an
SZS status.

The certified solve set is exactly the same 11 as in the October 19 campaign:
there are no additions or losses. Two unsolved statuses flipped:
`HWV064-1` (`Timeout` → `GaveUp`) and `SYO589-1` (`GaveUp` → `Timeout`).
Per-problem wall times for the common solve set were:

| Problem | 2026-10-19 (s) | 2026-10-26 (s) |
|---|---:|---:|
| `HWV078-1` | 53.425 | 24.884 |
| `HWV107-1` | 85.554 | 72.075 |
| `LAT260-2` | 0.142 | 0.129 |
| `LAT261-2` | 0.136 | 0.103 |
| `LAT264-2` | 0.140 | 0.120 |
| `LAT265-2` | 0.136 | 0.111 |
| `MSC024-1` | 4.463 | 3.123 |
| `PUZ008-2` | 0.159 | 0.142 |
| `PUZ036-1.005` | 41.180 | 39.066 |
| `SET856-2` | 0.136 | 0.110 |
| `SYN837-1` | 83.958 | 73.968 |

These are raw observations, not a controlled speed comparison. Despite the
campaign directory name, per-problem stderr records `hardware=adaptive` and
`host_physical_cores=16`; `run_meta.json` records 32 CPUs and 63,763 MB of RAM.
Only `MRS_WORKERS=8` was set, and `MRS_HARDWARE=casc` was not. This is therefore
not a canonical 8-physical-core CASC-mode run or a matched replication of
October 19. The different host, hardware mode, dirty build, and binary also
prevent attributing the lower observed solve times to a code change.

The two direct EPR-grounding refutations were `HWV078-1` (24.884 s, 52,857
proof nodes, 13,385,966 bytes, `derivation_loop`; strict check 6.820 s) and
`MSC024-1` (3.123 s, 26,189 nodes, 8,063,098 bytes, `lrat_lift`; strict check
0.937 s). The other nine proofs came from the ordinary portfolio/search path.
In particular, `HWV107-1`, `PUZ036-1.005`, and `SYN837-1` were solved after the
EPR pre-pass fell back. The EPR/InstGen telemetry and the notable extraction and
early-`GaveUp` cases are recorded in [UI-5](../policies/unresolved-issues.md).

The campaign's recorded per-problem peak memory was 39,150 MB (`HWV081-1`); no
row was reported as a resource-limit result. Provenance: commit `ff316de5`,
dirty tree, Rust 1.99.1, binary SHA-256
`bb13b614e303aece759880faa090f0d6ab2074d9fa8376edb6e174d41259b070`.

## `casc-30` FNE, 2026-10-19 CASC-mode campaign

`campaign-casc30-fne-W8CASCHJ1-99-20261019` completed the full 100-problem
division using eight workers, `MRS_HARDWARE=casc`, `jobs=1`, and the official
240-second clock. It generated **41 theorems**, and strict audit certified
**all 41 `VerifiedGood`**, with no `VerifiedBad`, `Unknown`, or audit timeout.
The other outcomes were 10 `GaveUp` and 49 `Timeout`; no resource limits or
process errors were recorded.

Compared with `campaign-casc30-fne-W8C8J1-20261002`, all 30 previously
certified problems are retained and **11 are newly certified**, with no losses.
Compared with the October 1 concurrent `condensed` and `ref` measurements, all
29–30 certified problems from those audits are included in the new 41. Those
October 1 measurements ran with two jobs and share the same build but not the
same resource conditions; they are context, not matched controls.

The per-problem telemetry shows the EPR/InstGen pre-pass ran on only four
`pure_relational_epr` rows; all four fell back after `grounding_exhausted`.
Across these four it generated 1,338,617 grounded clauses in total (maximum
442,641). The additional certified solves therefore cannot be attributed to
EPR grounding from this run’s telemetry. This is a single full-division result,
not a replicated estimate or a paired pre-pass A/B.

Provenance: commit `40278337`, dirty tree, Rust 1.99.1, binary SHA-256
`edd0ccdeadc5f8d1d2dc764c83057b851cbb45def4d64ad7ca5663c1af1133aa`. The
8-physical-core host had 128,019 MB RAM; maximum observed per-problem peak was
69,716 MB (`BOO109+1`). See UI-5 and the per-problem
[`intermittency inventory`](intermittency.md).

## `casc-30` FNE, 2026-10-26 CASC-mode campaign

`campaign-casc-30-03-fne-CASCHJ1-20261026` evaluated all 100 CASC-30 FNE
problems with eight workers, `MRS_HARDWARE=casc`, `jobs=1`, and the official
240-second limit on `mtsdev03` (8-core Xeon E5-2407, 95,969 MB RAM). The strict
audit certified **46 `VerifiedGood`**, with **0 `VerifiedBad`**. The campaign
generated 47 raw theorem statuses; one additional refutation was
**proof-omitted** (`KRS261+1`, 65.4 MB), and three rows ended in **`Error`** from
unconfirmed `SIGKILL`s (`NLP260+1`, `NLP261+1`, `NLP262+1`). The remaining rows
were 9 `GaveUp` and 41 `Timeout`. The process errors are retained as outcomes;
they do not disqualify the 46 individually certified proofs.

The November 4 CASC-J13 explicit-portfolio run also recorded `SIGKILL` errors
for the same three `NLP26*` problems, at 59.5–60.8 GB RSS on `mtsdev04`. Its
artifacts likewise leave the cause unconfirmed; this recurrence is not proof of
OOM. See the [November 4 FNE report](../reports/benchmarks/fne-j13-explicit-portfolio-2026-11-04.md).

This is one full-division result, not a paired comparison. The FNE segment of
the October 30 all-division attempt recorded 44 theorems, all strictly
`VerifiedGood`; that larger attempt later stopped during ICU and was not a full
six-division campaign.
The October 26 and October 30 counts are distinct observations; neither should
be interpreted as a controlled gain or regression. Provenance: run ID
`mrs_bench_20261026_191059_96b01a22`, commit `ff316de52f297c5014722ef04efec594d3b1bb1a`,
dirty tree, binary SHA-256
`90b72f3a39c00961d0e2c42b2316208277c9f892d0f2aab97af01ce37a67112e`.

## `casc-30` ICU, 2026-10-19 CASC-mode campaign

`campaign-casc30-icu-W8CASCHJ1-97-20261019` completed the full 101-problem
ICU division using eight workers, `MRS_HARDWARE=casc`, `jobs=1`, and the official
480-second clock. It generated **4 theorems**, and strict audit certified
**all 4 `VerifiedGood`**, with zero `VerifiedBad`, `Unknown`, or audit timeouts.
The other outcomes were 18 `GaveUp`, 78 `Timeout`, and 1 `Error` (`CSI008+1`,
killed by the OS OOM killer at 68.1 s on 2,004,866 axioms).

Compared with `campaign-casc30-icu-W8C8J1-20261002`, the strict certification rate
rose from 3/5 (60.0%) to **4/4 (100.0%)**. Both `CSE007+1` and `EEE001+1`—which
returned `Unknown` in the October 2 audit due to strict formula-size limits on NNF
and negated conjecture expansion—certified cleanly (`VerifiedGood` in 1.92 s and
0.49 s, respectively) following commit `13653b9`. `EEE009+1` (certified in October 2
in 45.7 s) timed out at 480 s on the 1.80 GHz host, establishing it as an
intermittent problem under parallel 8-worker search. `CSI007+1` and `EEE007+1`
certified in both campaigns.

Because 44 of the 101 ICU problems carry non-decisive reference statuses
(`expected=GaveUp`), `casc.sh` grades `CSE007+1` as `verdict=unknown` despite its
verified proof. On decisive references alone (`expected=Theorem`), the score is
3/55 (5.5%).

Provenance: commit `40278337`, dirty tree, Rust 1.99.1, binary SHA-256
`2982908b6da78fd0c791a171f4e47af6207c93b80512befcae271caf46537865`. The
16-physical-core Xeon Silver 4108 host had 63,763 MB RAM; effective memory was
54,198 MB. Maximum observed per-problem peak memory among completing jobs was
53,772 MB (`EEE009+1`). See UI-6 in
[`policies/unresolved-issues.md`](../policies/unresolved-issues.md), the
[ICU certification report](../reports/benchmarks/icu-2026-10.md), and the
[`intermittency inventory`](intermittency.md).

## `casc-j13` UEQ strict result and invalidated historical comparison

| file | what |
|---|---|
| `ueq-casc-j13-20260930-run.csv` | `casc-j13` UEQ, all 400 problems, official CASC-J13 180 s, 8 workers, `jobs=1`, Xeon Silver 4108 / 16 cores / `hardware=adaptive`. **107/400 solved, 107 kernel-certified, 0 reference or polarity violations.** |
| `ueq-casc-j13-20260930-audit-summary.txt` | Strict proof audit of that run: 107 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown`, 0 `Error`. |
| `ueq-casc-j13-20260930-summary.tsv` | Derived per-family table and a row-by-row comparison with legacy raw status labels; the comparison is not a verified coverage delta. |
| `ueq-casc-j13-20260930-run_meta.json` | Provenance as recorded by the harness. Note it says `time_limit=120` while the run used 180 s — the `--casc-times` override won and the metadata field was not updated. |

The legacy `codex.db` run reported 257/400 raw `Unsatisfiable` labels, but its
AC fallback was unsound: it permitted invalid substitutions. A separate strict
audit of `campaign-cascj13-clean-unsound` found 82 `VerifiedBad` among its 114
proofs; it does not audit the specific `codex.db` run. The exact valid subset
of 257 is unknown. The archived overlap (96 shared labels, 161 legacy-only, 11
current-only) and
throughput figures in the `.tsv` are raw-data comparisons only. Do **not** call
them 161 lost valid solves or a 150-problem regression, and do not infer a
sharing or portfolio cause. See the [UEQ report](../reports/benchmarks/ueq-2026-09.md)
for the correction.

Provenance: `git_commit c07cac9` (merge of the FNE casc-sim exploration),
branch `main`, `git_dirty: true`, `binary_sha256 1a88a581…`. The dirty tree
means the SHA, not the commit, identifies the binary. The 107/400 is a
development number — `hardware=adaptive` on 16 cores is not CASC-shaped — and
must not be compared against a published CASC score.

Only the CSV, the audit summary, `run_meta.json`, and the derived `.tsv` are
banked here. The 6 MB of raw stdout/stderr under the run's `raw/mrs/ueq/` is
not, so re-running `audit_casc_proofs` against these artefacts needs the
original run directory, which lives outside any git repository. Each row's
`raw_stdout_sha256` pins the copy that was audited.

## CASC-30 UEQ supplemental campaign, 2026-10-29

The external artifact directory is
`~/crates/mrs-bench/results/campaign-casc-30-ueq-CASCHJ1-97-20261029`. It
contains `run.csv`, `run_meta.json`, raw stdout/stderr, and the strict audit
bundle. The run completed all 300 problems at the official 240 s UEQ limit:

| Raw outcome | Count | Strict audit |
|:---|---:|:---|
| `Unsatisfiable` | 149 | 149 `VerifiedGood`, 0 `VerifiedBad` |
| `Timeout` | 118 | no proof to check |
| `ResourceOut` | 25 | no proof to check; all memory-limited |
| `GaveUp` | 8 | no proof to check |

The **149/300 (49.7%)** is a valid strictly verified count for this artifact,
but it is not a controlled improvement over earlier campaigns. Metadata records
`git_dirty=true`, eight workers, `jobs=1`, `MRS_HARDWARE=casc`, and a 63,763 MB
host. The nominal CASC allowance was 131,072 MB; the actual effective limit was
54,198 MB, and all 25 resource exits cite that cap. Keep the 2026-10-07 127/300
result as the established comparison baseline and treat 149/300 as a
memory-constrained supplemental observation. The report's 94,366 MB peak for
`GRP181-2` is virtual address space (`peak_virtual_mb`), not RSS; this campaign
has no populated `peak_rss_mb` values.

The campaign has 300 unique problem rows; all captured stdout/stderr and the
149 proof files match their recorded SHA-256 values, and the run CSV digest
matches `certification/audit-identity.json`. See the
[October UEQ report](../reports/benchmarks/ueq-2026-10.md#11-supplemental-casc-30-run-2026-10-29)
and [certification record](../CERTIFICATION_STATUS.md).

## LCL condensed-detachment pre-pass, FNE `casc-30`, 2026-10-01

Two measurements of the same pre-pass, written up in
[`../research/condensed-detachment.md`](../research/condensed-detachment.md).

| file | what |
|---|---|
| `cd-fne-casc30-condensed-20261001-run.csv` | The `condensed` arm of the FNE CASC-30 campaign: 100 problems, `MRS_CONDENSED_DETACHMENT=1`, 8 workers, 2 jobs, official 240 s CASC clock. **42 solved, 0 of them by the pre-pass.** |
| `cd-fne-casc30-ref-20261001-run.csv` | The matched `ref` arm, pre-pass off. **42 solved**, the same 42 problems. |
| `cd-fne-casc30-{condensed,ref}-20261001-run_meta.json` | Harness provenance. **Both record the same `git_commit 38e1f85` and the same `binary_sha256` — and neither records the environment, which is the whole reason the pair is hard to read.** `casc.sh` now writes a `prover_env` block for exactly this reason. |
| `cd-fne-casc30-20261001-run.csv` | `cd_bound_probe.sh` over the 37 `LCL*` problems, at production bounds (`prod`) and at 60x/20x widened bounds (`wide`). **0 pre-pass refutations in either arm.** |
| `cd-fne-casc30-20261001-summary.tsv` | The per-problem reading: stop reason, derived-fact count, inference count and elapsed time for both arms side by side. This is the table the conclusion is read off. |
| `cd-fne-casc30-20261001-probe.log` | Probe configuration header. |

Provenance: campaign arms at `git_commit 38e1f85`, `git_dirty: true`, Xeon Silver
4108 / 32 cores / 128 GB, `jobs=2`. The probe was run later from a 2-physical-core
/ 16 GB host, which does not affect its readings — the pre-pass is single-threaded
and the probe pins `--workers 1` — but it does cap how wide the wide arm could
afford to go.

Two caveats that belong with these files rather than in a report:

- **The campaign pair is not a clean A/B and was never going to be one.** Both
  editions ran two campaigns concurrently on one 128 GB box: 4 jobs x 8 workers on
  16 cores, with up to 4 x ~59 GB of memory demand. `NLP260+1`, `NLP261+1` and
  `NLP262+1` were OOM-killed or stopped at `resource_reason=memory` in the casc-j13
  arms. The pre-pass conclusion does not depend on those rows; the 42/36 headline
  does not survive them.
- **The campaign number cannot be compared to the casc-j13 number.** CASC-30 FNE
  and CASC-j13 FNE share only 34 of 100 problems, and the two editions ran
  different binary SHAs from two different dirty working trees.

The 73 MB of raw streams under the original campaign directories is not banked.
The probe's stop reasons were reconstructed from them and are now in the summary
`.tsv`, which is why that file exists rather than being derived on demand.

## Redundancy-elimination throughput, UEQ, 2026-10-02

Two fixed-wall-clock probes of the same binary pair, written up in
[`../reports/benchmarks/redundancy-throughput-2026-10.md`](../reports/benchmarks/redundancy-throughput-2026-10.md).
The unit of measurement is clauses retired out of a fixed budget, not
clauses-per-second: see `docs/results/perf/README.md` for why, and
`fne-2026-09.md` §1 for the host band that makes the wall-clock reading
untrustworthy. Both probes ran strictly sequentially, one worker, sharing off,
on one 2-physical-core / 15 GB host in one session.

| file | what |
|---|---|
| `throughput-probe-12s-{base,fixed}.csv` | 45 problems (30 UEQ, 15 FNE) at 12 s each. **UEQ `processed` 13 222 → 16 386 (1.24x), `generated` 521 233 → 704 523 (1.35x); FNE 1.02x / 1.10x. No status change on any row.** |
| `throughput-probe-12s-summary.tsv` | The per-problem reading of that pair, both arms side by side with the ratio. |
| `throughput-probe-ueq30s-{base,fixed}.csv` | 60 `casc-30` UEQ problems at 30 s each, one strategy. **10 refuted → 11; 2 gained, 1 lost; total wall on the 9 commonly-solved rows 130.9 s → 84.7 s; `processed` on the 50 timing-out rows 1.27x.** |
| `throughput-probe-ueq30s-summary.tsv` | The per-problem reading of that pair. |

Provenance: base binary built from `233e0d8` (sha256 `d12c0dd774f965a5…`),
fixed from this branch's release build (sha256 `16c38c223c6453c8…`). The
`base`/`fixed` CSVs carry the binary sha in every row, so an arm cannot be
silently swapped.

The branch-tip binary hashes to `546188b63d433fad…`, not `16c38c223c6453c8…`:
a few cosmetic refactors landed after the measurement (an early return folded
into one call in `subsumes_id`, two `let mut` bindings that no longer need to be
mutable, and comment wording). Re-running the 8-row UEQ subset on the branch-tip
binary reproduces the banked arm — 156 / 136 / 1181 / 598 / 579 / 78 / 444 / 743
`processed` against the banked 156 / 136 / 1183 / 598 / 579 / 78 / 444 / 742 — so
the two shas are the same engine. The banked numbers are still the ones the
recorded sha produced.

Two caveats that belong with these files:

- **These are single-strategy numbers, not division scores.** `--workers 1`
  against `casc_ueq` runs one strategy; the banked division runs eight
  cooperatively at 240 s. The 60-problem set was chosen from the problems
  `codex.db` records as solved, but at 30 s with one strategy only 10 of the
  60 are actually refuted in either arm, so the refuted-count column is a
  regression check and not a score.
- **`BOO017-10` is a real, reproducible flip and is not explained.** It is
  `Unsatisfiable` at 30 s on the base arm and `Timeout` at 30 s on the fixed
  arm — and `Timeout` at 60 s on base and `Unsatisfiable` at 60 s on fixed, so
  neither arm is monotone in its own budget. Three repeats of each reproduce
  it. It is reported rather than dropped; see the report §4.
