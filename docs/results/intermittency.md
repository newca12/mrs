# Intermittent certified solves by competition division

This is an inventory of problems that have a **strictly certified
solve in at least one complete division campaign and no certified solve in at
least one other included campaign** for the same competition edition/division.
For EPS, a certified solve means a `VerifiedGood` model certificate. A dash in
the `Certified in`/`Not certified in` sense does not mean a failed proof: it
means that campaign did not produce a strict `VerifiedGood` answer (or checked
EPS model) for that problem.

Only complete division runs with archived `certification/audit.csv` data are
considered. A solve counts only when that row is `VerifiedGood`; raw `Theorem`,
`Unsatisfiable`, or `Satisfiable` without a strict good audit is not enough.
Thus historical unsound refutations and old audit rows marked `VerifiedBad` are
not counted as solves. The 2026-10-02 CASC-30 FEQ campaign is omitted because
its archived audit is stale and contains `VerifiedBad` rows; the later
per-proof re-audit has not been materialized as a row-level campaign audit in
this inventory. The incomplete FEQ campaign at
`campaign-feq-W8C16J2-20260930` is also omitted because it evaluated 600 rows
with artifact-mismatch entries, rather than one auditable 300-problem division
run. The October 30 and November 3 CASC-30 all-division attempts are omitted
as complete division campaigns as well: each manifest has 1,101 jobs, but each
archive stops after 1,032 rows, at ICU `CSI007+1`, before `CSI008+1` and 68
other ICU jobs. Their saved proofs have strict audits, but the incomplete ICU
outcome does not qualify them as full CASC-30/ICU campaigns for this inventory.

> **CASC-J13 refresh pending (2026-11-06):** The J13 campaign keys and
> signatures below do not yet include the complete October 30 and November 3
> full campaigns, the two November 4 explicit FNE portfolio runs, the November 4
> and November 5 explicit UEQ portfolio runs, or the November 5 explicit FEQ
> run. The November 4 UEQ run strictly certified 106 problems; against the
> November 3 full UEQ run, 101 were common, five were November 4-only, and 42
> November 3 solves were not reproduced. The November 5 UEQ portfolio
> `[1,2,5,7,8,12,14,15]` strictly certified 119/400; against November 3, 116
> were common, three were November 5-only, and 27 November 3 solves were not
> reproduced. Its complete row-level audit has not yet been folded into the
> signature table; its `run.log` warns that the release binary was older than
> sources. The November 3 full run strictly certified 253/253 refutations and
> retained all 249 problems refuted on October 30, adding four. Both November 4
> portfolios strictly certified the same 37 FNE problems; the
> `[1,2,3,4,6,11,13,15]` run had three
> cause-unconfirmed `SIGKILL` errors, while the `[1,2,3,4,11,12,13,15]` run had
> no process errors but warned that its binary was older than sources. The
> November 5 FEQ portfolio strictly certified 69/69 proofs and had three
> cause-unconfirmed `SIGKILL` errors; it shares 68 solves with November 3, adds
> `GEO494+1`, and does not reproduce four November 3 solves. These observations
> do not recompute signatures against every older campaign; do not treat the J13
> tables below as a complete current inventory. See the [November 3 report](../reports/benchmarks/cert-j13-2026-11-03.md),
> [November 4 portfolio-6 report](../reports/benchmarks/fne-j13-explicit-portfolio-2026-11-04.md),
> [November 4 portfolio-12 report](../reports/benchmarks/fne-j13-explicit-portfolio-s12-2026-11-04.md),
> [November 4 UEQ report](../reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-04.md),
> [November 5 UEQ report](../reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-05.md),
> and [November 5 FEQ report](../reports/benchmarks/feq-j13-explicit-portfolio-2026-11-05.md).

> **CASC-30 UEQ refresh pending (2026-11-06):** Two complete November 5
> explicit-portfolio artifacts have row-level strict audits: `[1,2,3,6,7,8,11,12]`
> (142 `VerifiedGood`) and `[1,2,5,6,7,8,11,12]` (148 `VerifiedGood`, 22 memory
> resource-outs). Their comparison with the November 3 shipped-schedule results
> is documented in the [campaign report](../reports/benchmarks/ueq-casc30-explicit-portfolio-2026-11-05.md).
> They have not yet been folded into the signature table; the table below is
> not a complete current inventory for these runs. Recompute full signatures
> before adding campaign keys, rather than appending only pairwise differences.

> **CASC-30 FEQ refresh pending (2026-11-06):** The complete November 5
> portfolio `[1,2,6,8,10,11,12,15]` is not folded into the signature table.
> Its bundled audit records 96 `VerifiedGood` proofs, 12 `no_proof` outputs,
> one `Unknown`, and one verifier timeout. A review-time replay returned 98
> `VerifiedGood`, but its corpus digest differs from the bundled audit's, so it
> does not repair the campaign's input identity. Raw problem-name comparisons
> are documented in the [campaign report](../reports/benchmarks/feq-casc30-explicit-portfolio-2026-11-05.md);
> recompute full signatures after reconciling corpus identity rather than
> appending only those pairwise differences.

> **CASC-30 EPU refresh pending (2026-11-19):** The two complete Nov 6 EPU
> archives have bundled row-level strict audits: `[1,6,5,11,4,2,3,7]` certified
> 13/100, and `[1,6,14,5,11,4,2,3]` certified 12/100. The complete Nov 19
> auto-routed campaign returned 17 raw `Unsatisfiable`. Its original bundled
> audit had 15 `VerifiedGood` and 2 input-size `Unknown`; after removing the
> TPTP source byte ceilings, a targeted strict replay of all 17 archived
> problem/proof pairs returned **17 `VerifiedGood`**, 0 `VerifiedBad`, 0
> `Unknown`, and 0 verifier timeouts. It reproduces all 13 certified names from
> the Nov 6 13-result run and adds `HWV089-1`, `HWV090-1`, `HWV092-1`, and
> `HWV094-1`. The original Nov 19 `certification/audit.csv` remains unchanged.
> Its bundled audit corpus SHA matches the Nov 6 candidate (`bb153a22…b6f16`),
> but not the other Nov 6 archive or the Nov 3 audit (`9a9cabd1…77570a`). The
> `[1,6,14,5,11,4,2,3]` run's 12-name set also matches Nov 5 by name; against
> Nov 3 it shares 10 certified names, adds `PUZ037-2` and `PUZ037-3`, and does
> not reproduce `HWV107-1`. These are cross-run observations, not paired
> portfolio effects; producer binaries and hosts differ, and Nov 19 used auto
> routing rather than an explicit `casc_epu` order. The 17-problem solve set was
> confirmed on Nov 23 by a full replicate (`~/campaign-casc-30-epu-J1-02-20261123`),
> whose bundled strict audit verified all 17 refutations directly. Do not fold these
> campaigns into the EPU signature table yet: reconcile corpus identity and recompute full
> EPU signatures before adding campaign keys. See the [EPU report](../reports/benchmarks/epu-2026-09.md#2026-11-19-auto-routed-run-supplemental),
> the [Nov 19 campaign report](../reports/benchmarks/cert-30-epu-2026-11-19.md),
> and the [Nov 23 replicate report](../reports/benchmarks/cert-30-epu-2026-11-23.md)
> for provenance and audit identities.

> **CASC-30 full-campaign refresh pending (2026-11-11):** The Nov 7–10 archive
> now has a complete 1,101-row strict audit: 319 certified refutations and 43
> certified EPS models (362 results), with 0 `VerifiedBad`. It is not yet folded
> into the per-problem signature tables below; recompute the full CASC-30
> signatures before treating this inventory as current for that campaign. The
> local audit used corpus digest `9a9cabd1…77570a`; the producer's exact corpus
> identity is unavailable. See the [full campaign report](../reports/benchmarks/cert-30-2026-11-07.md).
>
> **2026-12-14/16 reference refresh pending:**
> `campaign-casc-j12-20261216`, `campaign-casc-j13-20261216`, and
> `campaign-casc-30-20261214` are the current production/self-check reference
> artifacts, but their row-level signatures are not yet recomputed into this
> older inventory. The J13 archive's 8 MGT `$distinct` rejections and one
> `LAT157-1` `Unknown` are obsolete bundled-audit outcomes; all 9 retained proofs
> were accepted by targeted current-verifier replay. See the
> [reference report](../reports/benchmarks/casc-2026-12-16-reference.md).

This inventory is an **observed run-to-run difference list**, not a claim that
the prover is nondeterministic under a fixed binary and configuration. Included
runs differ in binary, host, hardware mode, strategy schedule, or other settings;
the list is useful for targeting matched repeated measurements. A new complete,
strictly audited run should be added to the campaign key below and the signatures
recomputed.

## Included campaign keys

`+` means the problem is certified in that run; `-` means it is not.
In the tables, each row groups problem names with the same certified/not-
certified signature.

| Key | Edition / division | Campaign |
|---|---|---|
| `j13-16c` | CASC-J13 FEQ | `campaign-casc-j13-W8C8J1-20261016` (combined CASC-mode run) |
| `j13-16a` | CASC-J13 FEQ | `campaign-cascj13-feq-W8C8J1-20261016` (standalone adaptive-mode run) |
| `j13-20` | CASC-J13 FEQ, UEQ | `campaign-casc-j13-03-feq-CASCHJ1-20261020`; `campaign-casc-j13-04-ueq-CASCHJ1-20261020` |
| `j13-21` | CASC-J13 FEQ, UEQ | `campaign-casc-j13-03-feq-CASCHJ1-20261021`; `campaign-casc-j13-04-ueq-CASCHJ1-20261021` |
| `j13-cand-21`, `j13-cand-22` | CASC-J13 FNE | `casc-j13/coop-fne-candidate-20261021`; `casc-j13/coop-fne-candidate-03-20261022` |
| `j13-16` | CASC-J13 FNE, UEQ | `campaign-casc-j13-W8C8J1-20261016` (combined CASC-mode run) |
| `j13-02` | CASC-J13 FNE, UEQ | `campaign-cascj13-fne-W8C8J1-20261002`; `campaign-cascj13-ueq-W8C8J1-20261002` |
| `j13-01c`, `j13-01r` | CASC-J13 FNE | `campaign-cascj13-fne-condensed-W8C16J2-20261001`; `campaign-cascj13-fne-ref-W8C16J2-20261001` |
| `j13-clean` | CASC-J13 FEQ, FNE, UEQ | `campaign-cascj13-clean` (strict-audited clean run) |
| `j13-recov` | CASC-J13 UEQ | `ueq-syntactic-recovery-j13` |
| `j13-09` | CASC-J13 UEQ | `campaign-ueq-W8C16J1-20260930` |
| `c30-16` | CASC-30 FEQ, UEQ | `campaign-casc30-ueq-feq-W8CASCHJ1-20261016` (combined CASC-mode run) |
| `c30-20` | CASC-30 FEQ, UEQ | `campaign-casc30-feq-W8CASCHJ1-01-20261020`; `campaign-casc30-ueq-W8CASCHJ1-02-20261020` |
| `c30-21` | CASC-30 FEQ, UEQ | `campaign-casc30-feq-W8CASCHJ1-01-20261021`; `campaign-casc30-ueq-W8CASCHJ1-02-20261021` |
| `c30-feq-28` | CASC-30 FEQ | `campaign-casc30-feq-20261028-093955` |
| `c30-feq-29` | CASC-30 FEQ | `campaign-casc30-feq-02-20261029-123324` |
| `c30-cand-21` | CASC-30 FNE | `casc-30/coop-fne-candidate-20261021` |
| `c30-clean` | CASC-30 FEQ | `campaign-casc30-feq-clean` |
| `c30-19` | CASC-30 FNE, EPS, EPU | `campaign-casc30-fne-W8CASCHJ1-99-20261019`; `campaign-casc30-eps-W8CASCHJ1-01-20261019`; `campaign-casc30-epu-W8CASCHJ1-02-20261019` |
| `c30-02` | CASC-30 FNE, EPU | `campaign-casc30-fne-W8C8J1-20261002`; `campaign-casc30-epu-W8C8J1-20261002` |
| `c30-01c`, `c30-01r` | CASC-30 FNE | `campaign-casc30-fne-condensed-W8C16J2-20261001`; `campaign-casc30-fne-ref-W8C16J2-20261001` |
| `c30-07`, `c30-02`, `c30-05`, `c30-16`, `c30-20`, `c30-21` | CASC-30 UEQ | `campaign-casc30-ueq-W8C8J1-20261007`; `campaign-casc30-ueq-W8C8J1-20261002`; `campaign-casc30-ueq-W8P8J1-NOLRS-MB90G-20261005`; `campaign-casc30-ueq-feq-W8CASCHJ1-20261016`; `campaign-casc30-ueq-W8CASCHJ1-02-20261020`; `campaign-casc30-ueq-W8CASCHJ1-02-20261021` |
| `c30-28`, `c30-26` | CASC-30 EPS | `cert-eps-20260928`; `cert-eps-20260926` |
| `c30-26` | CASC-30 EPU | `cert-epu-20260926` |
| `c30-icu-19`, `c30-icu-02` | CASC-30 ICU | `campaign-casc30-icu-W8CASCHJ1-97-20261019`; `campaign-casc30-icu-W8C8J1-20261002` |

## CASC-J13

### FEQ — 9 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `j13-16c`, `j13-16a` | `j13-20`, `j13-21` | `BIO006+1`, `GEO494+1`, `SWB053+1`, `SWW186+1` |
| `j13-16c` | `j13-20`, `j13-21`, `j13-16a` | `GEO277+1`, `SWB073+1` |
| `j13-20`, `j13-21` | `j13-16c`, `j13-16a` | `MGT091+1`, `SET101+1` |
| `j13-16a` | `j13-20`, `j13-21`, `j13-16c` | `SWW298+1` |

*(Note: `SWV406+1` derived a raw refutation on `j13-21` in 162.8 s, but its 83.4 MB proof was withheld under `--proof-bytes-limit 32000000`, so it is classified as `proof_omitted` rather than certified.)*

### FNE — 5 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `j13-16` | `j13-02`, `j13-01c`, `j13-01r`, `j13-clean` | `KRS234+1`, `KRS261+1`, `SYO605+1` |
| `j13-16`, `j13-clean` | `j13-02`, `j13-01c`, `j13-01r` | `CSR115+8`, `CSR116+19` |

*(Note on candidate portfolio `j13-cand-21` and `j13-cand-22`: Evaluated candidate portfolio `[11, 13, 4, 8, 15, 7, 3, 1]`. On `mtsdev03` (`j13-cand-22`), 40 refutations were derived with 39 `VerifiedGood` and 1 `proof_omitted` (`KRS261+1`, 55.6 MB proof). Newly certified problems include `LCL373+2`, `LCL382+1`, `LCL390+2`, `CSR116+8`, `CSR116+38`, and `PRD001+1`.)*

### UEQ — 125 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `j13-20, j13-16, j13-recov, j13-02, j13-09` | `j13-clean` | `ALG245-1`, `ANA034-10`, `BOO017-10`, `COL002-4`, `COL003-10`, `COL006-6`, `COL042-10`, `CSR034-10`, `CSR044-10`, `CSR051-10`, `CSR057-10`, `CSR059-10`, `CSR068-10`, `CSR073-10`, `DAT436-1`, `DAT436-2`, `GRP002-10`, `GRP048-10`, `GRP404-1`, `GRP416-1`, `GRP419-1`, `GRP422-1`, `GRP439-1`, `GRP442-1`, `GRP469-1`, `GRP472-1`, `GRP557-1`, `GRP597-1`, `GRP655-11`, `GRP655-12`, `GRP655-14`, `GRP656-10`, `GRP696-1`, `GRP697-1`, `GRP751-1`, `GRP752-1`, `GRP753-1`, `GRP766-1`, `GRP772-1`, `HEN010-10`, `KLE044-10`, `KLE084-10`, `KLE152-10`, `KLE169-10`, `LAT017-1`, `LAT018-1`, `LAT070-1`, `LAT072-1`, `LAT076-1`, `LAT078-1`, `LAT080-1`, `LAT081-1`, `LAT083-1`, `LAT084-1`, `LAT085-1`, `LAT092-1`, `LAT093-1`, `LAT094-1`, `LAT095-1`, `LAT171-1`, `LAT389-1`, `LAT390-1`, `LAT393-2`, `LCL026-10`, `LCL042-10`, `LCL050-10`, `LCL109-2`, `LCL160-1`, `LCL203-10`, `LCL218-10`, `LCL265-10`, `LCL890-10`, `LCL897-10`, `MVA009-1`, `NUN135-1.006`, `PLA017-10`, `PUZ164-1`, `REL010-2`, `REL012-2`, `REL024-1`, `REL031-1`, `REL042-1`, `REL042-2`, `REL043-2`, `REL044-2`, `REL050-1`, `REL050-3`, `RNG006-10`, `SWX203-1`, `SWX239-1`, `SYN563-10`, `SYN598-10`, `SYN708-10`, `TOP052-1` |
| `j13-20, j13-16, j13-recov` | `j13-02, j13-09, j13-clean` | `GRP654-11`, `GRP654-12`, `GRP655-13`, `GRP705-1` |
| `j13-16, j13-recov, j13-02, j13-09` | `j13-20, j13-clean` | `GRP183-3`, `GRP186-1`, `REL045-2` |
| `j13-20, j13-16, j13-recov, j13-02` | `j13-09, j13-clean` | `GRP660-10`, `LAT096-1`, `LAT097-1` |
| `j13-20` | `j13-16, j13-recov, j13-02, j13-09, j13-clean` | `LAT022-1`, `NUN133-1`, `REL024-2` |
| `j13-02, j13-09` | `j13-20, j13-16, j13-recov, j13-clean` | `LAT174-1`, `RNG009-5`, `RNG009-7` |
| `j13-clean` | `j13-20, j13-16, j13-recov, j13-02, j13-09` | `RNG019-7`, `RNG020-7`, `RNG021-7` |
| `j13-20, j13-16, j13-02, j13-09` | `j13-recov, j13-clean` | `ALG240-1`, `KLE145-10` |
| `j13-16, j13-recov` | `j13-20, j13-02, j13-09, j13-clean` | `LAT157-1`, `REL041-2` |
| `j13-16` | `j13-20, j13-recov, j13-02, j13-09, j13-clean` | `KLE147-10` |
| `j13-20, j13-16, j13-recov, j13-09` | `j13-02, j13-clean` | `LAT044-1` |
| `j13-20, j13-16` | `j13-recov, j13-02, j13-09, j13-clean` | `LAT222-10` |
| `j13-09` | `j13-20, j13-16, j13-recov, j13-02, j13-clean` | `LCL220-10` |
| `j13-20, j13-02, j13-09` | `j13-16, j13-recov, j13-clean` | `REL012-1` |
| `j13-20, j13-recov, j13-02` | `j13-16, j13-09, j13-clean` | `REL019-1` |
| `j13-02` | `j13-20, j13-16, j13-recov, j13-09, j13-clean` | `REL021-1` |
| `j13-recov` | `j13-20, j13-16, j13-02, j13-09, j13-clean` | `REL026-3` |

*(Note on `j13-21`: The October 21 campaign certified 117 refutations with 0 `VerifiedBad`. With the leaf symmetry orientation fix (`b1033d3`) active in the binary, `GRP178-1`, `GRP183-3`, `GRP186-1`, `REL026-3`, `REL041-2`, and `REL045-2` all certified natively as `VerifiedGood`. Additionally, `REL027-3` solved in 84.8 s and certified, while `ALG240-1` and `NUN133-1` timed out near the 180 s limit.)*

## CASC-30

### FEQ — 58 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-16`, `c30-20`, `c30-21`, `c30-feq-28`, `c30-feq-29` | `c30-clean` | `ALG210+2`, `GEO126+1`, `GEO331+1`, `GEO499+1`, `GEO524+1`, `ITP013+1`, `LCL518+1`, `MGT054+1`, `SET090+1`, `SET637+3`, `SWV449+1`, `SWV451+1`, `SWV452+1`, `SWV453+1`, `SWV455+1`, `SWV460+1`, `SWV462+1`, `SWV466+1`, `SWV468+1`, `SWV471+1`, `SWV473+1`, `SWV476+1`, `SWV480+1`, `SWV487+1`, `SWW383+1` |
| `c30-16` | `c30-20`, `c30-21`, `c30-clean`, `c30-feq-28`, `c30-feq-29` | `GEO559+1`, `GEO641+1`, `NUN086+2`, `SET017+1`, `SET072+1`, `SWV459+1` |
| `c30-16`, `c30-20`, `c30-21`, `c30-feq-29` | `c30-clean`, `c30-feq-28` | `KLE113+1`, `LCL895+1`, `LCL896+1`, `LCL901+1`, `NUM835+1`, `NUM852+1` |
| `c30-16`, `c30-20`, `c30-21`, `c30-clean` | `c30-feq-28`, `c30-feq-29` | `BIO005+1`, `BIO006+1`, `COM149+1` |
| `c30-20`, `c30-21`, `c30-feq-28`, `c30-feq-29` | `c30-16`, `c30-clean` | `COM135+1`, `SWV472+1`, `SWV486+2` |
| `c30-16`, `c30-20`, `c30-21`, `c30-clean`, `c30-feq-29` | `c30-feq-28` | `NUM839+2`, `NUM853+2` |
| `c30-20`, `c30-21`, `c30-clean`, `c30-feq-28`, `c30-feq-29` | `c30-16` | `GEO625+1`, `SWB073+1` |
| `c30-clean` | `c30-16`, `c30-20`, `c30-21`, `c30-feq-28`, `c30-feq-29` | `GRA009+1`, `SWW313+1` |
| `c30-feq-28`, `c30-feq-29` | `c30-16`, `c30-20`, `c30-21`, `c30-clean` | `GRP776+1`, `PRO012+1` |
| `c30-feq-29` | `c30-16`, `c30-20`, `c30-21`, `c30-clean`, `c30-feq-28` | `KLE132+1`, `LCL894+1` |
| `c30-16`, `c30-21` | `c30-20`, `c30-clean`, `c30-feq-28`, `c30-feq-29` | `SWV457+1` |
| `c30-16`, `c30-clean` | `c30-20`, `c30-21`, `c30-feq-28`, `c30-feq-29` | `SET095+1` |
| `c30-16`, `c30-feq-29` | `c30-20`, `c30-21`, `c30-clean`, `c30-feq-28` | `NUM926+2` |
| `c30-20`, `c30-21` | `c30-16`, `c30-clean`, `c30-feq-28`, `c30-feq-29` | `KLE071+1` |
| `c30-20`, `c30-feq-29` | `c30-16`, `c30-21`, `c30-clean`, `c30-feq-28` | `SWV458+1` |

The Oct 28 and Oct 29 FEQ runs used the same host and strategy order but
different dirty binaries. The later run re-certified all 92 `VerifiedGood`
proofs from Oct 28, strictly verified 11 of its 12 `no_proof` rows, and added
`SWV458+1`; `KLE071+1` emitted a proof but remained `Unknown`. Treat the change
as an observed cross-build difference, not a replicated same-binary result.

**Paired FEQ portfolio screen (separate comparison):** Across four completed
baseline/candidate blocks, `GRP776+1` was candidate-only in 4/4 pairs,
`SWV459+1` was candidate-only in 3/4, and `SWV458+1` was baseline-only in 3/4.
The paired FNE control had no certified flips. These comparison outcomes are
not folded into the single-campaign signature table above; see the [paired
FEQ/FNE report](../reports/benchmarks/paired-feq-fne-2026-10-28.md) for the
per-pair counts and audit details.

### FNE — 12 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-19` | `c30-02`, `c30-01c`, `c30-01r` | `CSR115+31`, `CSR115+6`, `CSR115+91`, `CSR116+6`, `KRS203+1`, `LCL390+1`, `LCL642+1.015`, `LCL660+1.020`, `MED007+1`, `MED009+1`, `SYN938+1` |
| `c30-19`, `c30-02`, `c30-01c` | `c30-01r` | `LCL660+1.015` |

*(Note on candidate portfolio `c30-cand-21`: Candidate portfolio `[11, 13, 4, 8, 15, 7, 3, 1]` certified all 41 baseline problems solved in `c30-19` (including all 12 intermittent problems above) and additionally certified four new theorems: `LCL370+2`, `LCL373+2`, `LCL390+2`, and `LCL403+2`.)*

### UEQ — 42 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-20`, `c30-21`, `c30-16`, `c30-07`, `c30-02` | `c30-05` | `GRP167-4`, `GRP185-3`, `GRP423-1`, `GRP667-3`, `GRP766-1`, `KLE152-10`, `REL019-2`, `REL031-2`, `TOP052-1` |
| `c30-20`, `c30-21`, `c30-16`, `c30-07` | `c30-05`, `c30-02` | `GRP654-12`, `GRP655-13`, `GRP655-14`, `GRP667-10`, `LAT022-1` |
| `c30-05` | `c30-20`, `c30-21`, `c30-16`, `c30-07`, `c30-02` | `COL009-1`, `COL057-1`, `LCL400-10`, `SYN615-10` |
| `c30-07`, `c30-05`, `c30-02` | `c30-20`, `c30-21`, `c30-16` | `LAT174-1`, `RNG006-10`, `RNG009-5`, `RNG009-7` |
| `c30-16` | `c30-20`, `c30-21`, `c30-07`, `c30-05`, `c30-02` | `GRP167-3`, `GRP184-1`, `REL021-1` |
| `c30-07`, `c30-02` | `c30-20`, `c30-21`, `c30-16`, `c30-05` | `LAT241-10`, `REL027-3`, `REL035-1` |
| `c30-20`, `c30-21`, `c30-16` | `c30-07`, `c30-05`, `c30-02` | `KLE145-10`, `LAT168-1` |
| `c30-20`, `c30-21`, `c30-07`, `c30-02` | `c30-16`, `c30-05` | `MVA008-1`, `REL005-3` |
| `c30-20`, `c30-21`, `c30-07`, `c30-05`, `c30-02` | `c30-16` | `MVA009-1`, `REL045-2` |
| `c30-07` | `c30-20`, `c30-21`, `c30-16`, `c30-05`, `c30-02` | `MVA011-1`, `REL032-1` |
| `c30-02` | `c30-20`, `c30-21`, `c30-16`, `c30-07`, `c30-05` | `REL028-2`, `REL034-1` |
| `c30-20` | `c30-21`, `c30-16`, `c30-07`, `c30-05`, `c30-02` | `REL034-2` |
| `c30-20`, `c30-21` | `c30-16`, `c30-07`, `c30-05`, `c30-02` | `RNG001-10` |
| `c30-16`, `c30-07`, `c30-05`, `c30-02` | `c30-20`, `c30-21` | `GRP179-2` |
| `c30-07`, `c30-05` | `c30-20`, `c30-21`, `c30-16`, `c30-02` | `LCL211-10` |

### EPS — 36 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-19`, `c30-28` | `c30-26` | `GRP123-4.004`, `GRP123-6.005`, `GRP123-8.004`, `GRP124-3.005`, `GRP124-4.005`, `GRP124-9.005`, `GRP125-2.004`, `GRP125-3.004`, `GRP125-4.004`, `GRP126-2.005`, `GRP126-4.005`, `GRP128-3.004`, `GRP128-4.004`, `GRP129-3.005`, `GRP129-4.005`, `GRP130-3.004`, `GRP132-1.005`, `NLP116-1`, `NLP121-1`, `PUZ001-3`, `PUZ018-2`, `PUZ028-1`, `PUZ028-2`, `PUZ028-3`, `PUZ028-4`, `SYN056-1`, `SYN059-1`, `SYN438-1`, `SYN446-1`, `SYN490-1`, `SYN494-1`, `SYN515-1`, `SYN527-1`, `SYN720-1` |
| `c30-19` | `c30-28`, `c30-26` | `SYN441-1`, `SYN529-1` |

The October 19 campaign is the current addition to this signature: its models
for both `SYN441-1` and `SYN529-1` are now strict `VerifiedGood`; their earlier
September 28 results were `inconclusive_model`. The two problems were already
raw `Satisfiable` in September, so this is a model-certification recovery, not a
new raw solver answer.

### EPU — 2 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-19` | `c30-02`, `c30-26` | `HWV078-1`, `MSC024-1` |

The October 19 EPU campaign certified both intermittent problems. Their earlier
audited runs returned `Timeout`; the new `HWV078-1` proof uses the
`derivation_loop` extractor and `MSC024-1` uses `lrat_lift`.

### ICU — 3 intermittent problems

| Certified in | Not certified in | Problems |
|---|---|---|
| `c30-icu-19` | `c30-icu-02` | `CSE007+1`, `EEE001+1` |
| `c30-icu-02` | `c30-icu-19` | `EEE009+1` |

`CSE007+1` and `EEE001+1` generated refutations in both campaigns, but their
October 2 strict audits were `Unknown` under strict formula-size limits on NNF
and negated conjecture expansion. The October 19 campaign (`c30-icu-19`)
certified both as strict `VerifiedGood` following the deep NNF kernel
verification fix (`13653b9`). Conversely, `EEE009+1` was certified in the
October 2 campaign (`VerifiedGood` in 45.7 s) but timed out at 480 s in the
October 19 campaign on `tlpnf9701`. `CSI007+1` and `EEE007+1` certified
`VerifiedGood` in both campaigns.
