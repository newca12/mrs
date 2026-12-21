# Certification status

## Current assurance versus historical scores (2026-12-19)

The [formal guarantee inventory](reference/formal-guarantees.md) is the current
source-derived assurance contract; the [formal roadmap](research/formal-assurance-roadmap.md)
tracks missing proofs. The ordinary strict kernel and finite-model evaluator
are not formally verified. The Verus theorem covers its declared decoded IR
and semantic carrier through a trusted input bridge, not whole-prover or
original-TPTP soundness/completeness.

The numeric tables below remain **historical artifact/mode/budget observations**,
including the older ProoVer competition-mode scores. They must not be presented
as current HEAD results or formal guarantees without a fresh identity-bound
replay. The November 21 paper repair replay is separately recorded in
`reports/audits/paper-implementation-repairs-2026-11.md`: it does not revise
the competition-mode score table by comparing a different strict-mode run.

> Interpretation policy (2026-10-25): the dated tables below describe their
> named producer/checker revisions and budgets; they are not a single HEAD
> baseline. Later re-audits supersede earlier interpretations only for the same
> retained artifacts. Zero `VerifiedBad` means no rejection observed in that set,
> not zero possible unsoundness. Cross-host/build comparisons are observational.
> Establish a fresh paired baseline before performance promotion; see
> [`methodology`](policies/methodology.md#85-experimental-design-and-evidence-strength)
> and the active [`roadmap`](../ROADMAP.md).
>
> Producer default change (2026-12-12): `mrs` now strict-checks candidate
> refutations in-run by default (`--no-self-check` restores raw emission; the
> CASC EPS harness opts out to preserve its dual track). Campaigns before
> that change emitted uncertified candidates for post-hoc audit here; do not
> compare raw counts across the change without naming the mode. The
> archive simulation behind the change estimated 862–864 of 868 auditable
> solves retained under in-run certification across casc-j12/j13/30.

This page records historical `mrs-proover` scores and what fraction of
`mrs`'s own proofs its strict kernel can certify, with the hardware each number
was measured on. Older status notes are kept for history but are not
authoritative. Current source and scope contracts take precedence; only exact
artifact re-audits can supersede a historical verdict.

## 2026-12-14/16 full-CASC self-check reference point

The complete campaigns archived on December 14 and 16 are now the production
reference set. CASC-J12 and CASC-J13 use producer commit
`30f498172a9b0be2444bf2a85f2a784e00f9ffa8`; CASC-30 uses the earlier producer
commit `999ae4dd5f7d43ba2b4d0259f6fe5e07a4a89c8b`.

| Campaign | Rows | Raw decisive refutations | Bundled strict result | Adopted strict result |
|:---|---:|---:|---:|---:|
| CASC-J12 (`20261216`) | 880 | 307 | 307 `VerifiedGood` | 307 `VerifiedGood` |
| CASC-J13 (`20261216`) | 800 | 248 | 239 `VerifiedGood`, 8 `VerifiedBad`, 1 `Unknown` | 248 `VerifiedGood` after 9 targeted current-verifier replays |
| CASC-30 (`20261214`) | 1,101 | 327 | 327 `VerifiedGood` | 327 `VerifiedGood` |

Across the adopted set there are **882 retained, strictly accepted
refutations**. The distinction in the CASC-J13 row matters: its archived audit
binary predates the kernel `$distinct` fix and has older AC replay behavior.
The 8 MGT rejections and the `LAT157-1` `Unknown` were each replayed with the current
strict verifier; all 9 returned `VerifiedGood`. The bundled `audit.csv` remains
unchanged, so do not describe it as a clean 248/248 audit manifest.

Division details:

- **CASC-J12:** FEQ 110/110 emitted proofs strict, FNE 48/48, UEQ 144/144,
  ICU 5/5.
- **CASC-J13:** FEQ 70/70 adopted strict, FNE 37/37, UEQ 141/141 adopted strict
  after the `LAT157-1` replay. `KRS234+1` now emits a 21.2 MB proof and verifies.
- **CASC-30:** FEQ 110/110 emitted proofs strict, FNE 48/48, EPU 17/17, UEQ
  148/148, ICU 4/4. EPS
  emitted no `Satisfiable` status and no model in this producer run.

These runs are the current production/self-check reference, not official CASC
scores or evidence of a clean-source/paired improvement. Every producer tree
was dirty. CASC-J12 and CASC-J13 ran on 8-physical-core hosts; CASC-30 used 8
workers on a 16-physical-core host. All hosts were below the 131,072 MB memory
allowance. The December 11 raw-emission campaigns remain historical comparison
data; their bundled strict totals of 304/243/333 are not the active reference.
Exact artifact hashes, audit qualifications, residual resource rows, and the
December 11 deltas are recorded in
[`reports/benchmarks/casc-2026-12-16-reference.md`](reports/benchmarks/casc-2026-12-16-reference.md).

## CASC-29 complete archive (2026-12-18)

The separate historical CASC-29 campaign completed all 2,800 rows on producer
commit `9c5e1b96aab16cd40cdac5bb852c06fc03dac0e1` (dirty). Its supported
refutational subset produced **300/800 results: FEQ 111/425, FNE 37/75, and
UEQ 152/300**. All 300 emitted proofs passed the bundled strict audit, with 0
`VerifiedBad`, 0 `Unknown`, 0 omissions, and 0 verifier timeouts. The remaining
2,000 rows cover typed/higher-order and countermodel divisions outside the
ordinary MRS first-order refutation path; they yielded no decisive certified
answer.

The run also exposed 35 THF parse errors (16 TEQ and 19 SLH) and 22 final
fail-closed self-check rejections; it did not emit those candidates as solves.
It used eight workers on a 16-physical-core host with less effective memory than
the 128-GiB allowance, so it is not a canonical CASC measurement or a
replacement for the December 14/16 reference. See the complete
[CASC-29 campaign report](reports/benchmarks/casc-29-20261218.md) for the
identity-bound division table, timing, and scope observations.

Two questions, kept separate on purpose:

- **ProoVer 2026** — how well does the *verifier* score against a fixed corpus
  of foreign proofs? Scored, and the ceiling is the corpus's own wall-clock
  behaviour, not the verifier's judgement.
- **Self-certification** — can `mrs` certify the proofs `mrs` produces? This is
  an offline invariant measured by replaying a benchmark run's own output
  through the kernel.

---

## 1. ProoVer 2026

**Historical competition-mode measurement, not a current source-bound score.**
The producer/checker identity must be established by a fresh replay before
these numbers are attributed to today's source.

Corpus: `crates/mrs-bench/proover-corpus/Proover2026` — the 100 CASC-J13
problems `PRV000+1` … `PRV099+1`, 50 valid / 40 evil / 10 locally-sound evil,
150 points available, 138 after the panel's nine removals.

Gate: `crates/mrs-bench/certification_gate.sh` (default 20 s per proof,
`--time` overridable with `GATE_TIME`).

| measurement | result |
|---|---|
| full corpus, 20 s/proof, 4 workers, 4-core WSL box | **150 / 150** |
| official panel subset of 91 (138 available) | **138 / 138** |
| `VerifiedGood` on a valid proof (false rejection, −1) | **0** |
| `VerifiedGood` on an evil proof (−10) | **0** |
| `Unknown` | 0 |

Reproduce with the canonical scorer:

```bash
nix develop -c cargo run --release -p mrs-bench --bin score_proover2026 -- \
    crates/mrs-bench/proover-corpus/Proover2026 --competition \
    --proover target/release/mrs-proover --time 20 --workers 4 \
    --output reports/proover-2026.tsv
# score=150 good=60 bad=40 unknown=0 false_rejection=0 unsound=0
```

Getting the last point took a real fix rather than more time: `PRV043+1` used
to hang. It is a valid five-step proof whose axiom and conjecture are 100-term
right-nested `<=>` chains, and NNF *distributes* nested biconditionals, so
normalising one is exponential in the chain depth. Both the kernel and the
competition verifier normalised such formulas unconditionally — in the kernel's
case in its own problem preparation, before any step was examined — so the
verifier ran past 90 s under `--time 20` and returned nothing. Every NNF
conversion in both crates is now bounded (`mrs_cnf::nnf::to_nnf_bounded`), and
the shape decides in 0.0 s. The same class of input is a denial-of-service
vector for anything that normalises proof or problem text, so
`deep_biconditional_chain_is_decided_within_budget` pins it.

At this level the corpus is the ceiling, not the verifier. The remaining work is
therefore not score: it is robustness on proofs the corpus does not contain
(§3), and the three problems that need 8-core hardware to decide inside a
tighter budget.

### Scoring policy, and one change worth knowing about

An unresolvable `% Proof :` link used to leave every leaf unchecked — the
verifier answered `Sound` for provenance it could not confirm, i.e. it verified
the proof *modulo assumptions*. Combined with a resolution order that tried the
header path against the *process working directory* first, that turned
`PRV051+1` and `PRV074+1` from `VerifiedBad` into `VerifiedGood` whenever the
binary was run without `--problems-dir` from an unrelated directory: −20 on a
100-problem corpus, and the competition's worst outcome.

Both modes now fail closed: a leaf whose provenance cannot be checked is
`Unknown`, and the aggregation pins the invariant that a proof with no loaded
problem can never be `VerifiedGood` regardless of how individual checks treat
their steps. The competition wrappers pass `--problems-dir`, so this costs
nothing there; it costs coverage only on proof sets that ship no problem file
(the Zenodo Otter half), where the previous behaviour was a free pass for every
axiom. See [Trust and verification](reference/trust-and-verification.md) §2
and the regression tests in
`crates/mrs-proover/tests/corpus_regressions.rs`.

---

## 2. Self-certification

Definition: of the refutations `mrs` produced in a benchmark run, how many does
`mrs-proof-kernel` certify? Other outcomes include `Unknown`, timeout, omitted
proofs and `VerifiedBad`. A rejection requires investigation: the producer,
exporter or checker may be defective. Originating from `mrs` does not establish
that a proof is valid.

Campaign: `crates/mrs-bench/certification_campaign.sh` — runs the normal
competition route and then replays the archived proofs through the kernel with
a reason histogram. The `audit_casc_proofs` report is the raw data.

The current December 18 Codex coverage union for the 2,641 TPTP v10.0.0 CNF/FOF
rating-0.0 names spans a complete fresh-binary 30-second system-9 run plus a fixed-runner
240-second rerun of its 617 misses. It contains **2,434 raw refutations**,
**2,413 problems with at least one `VerifiedGood` row**, 21 `Unknown` rows, and
zero `VerifiedBad`. The remaining 207 rows are 173 `Timeout`, 30 `GaveUp`, and
four `Error`. This is not one homogeneous 2,641-row campaign: the 240-second arm
ran only the prior misses, so report it as an assembled coverage union rather
than a single-run solve rate. The earlier December 11 `0dc4c46` result remains
useful historical evidence but is superseded for current coverage. See the
[pipe-fix recovery report](reports/benchmarks/codex-tptp-v10-pipefix-recovery-2026-12-18.md).

The fixed-runner residual sweep also demonstrates why historical Codex timeout
counts were not trustworthy as search-failure counts: every pre-fix row with a
true emitted proof was at most 62,917 bytes, while the corrected runner emitted
1,076 proof rows above 64 KiB, including a 32,621,018-byte proof, without a
`VerifiedBad` verdict. The whole-corpus raw refutation-name union rose from 5,546
to 7,088 across the pipe-fix campaigns; this is residual-recovery evidence, not a
CASC promotion or an isolated speed comparison.

### Archived CASC-J13 run `casc-j13-W8J2-nosharing-20260923` (180 s, 8 workers)

215 refutations, re-verified on a dev box. **The re-audit figure is 193
`VerifiedGood` (89.8 %), 22 `Unknown`, 0 `VerifiedBad`** — see "The residual 22"
below for the node-limit fix that moved 189 to 193. This is not a fresh campaign
measurement.

| strict verdict | 2026-09-23 (build of that day) | before proof-node limit fix | after proof-node limit fix |
|---|---:|---:|---:|
| `Certified` | 152 | 189 (87.9 %) | **193** (89.8 %) |
| `Unknown` | 57 | 25 | **22** |
| `VerifiedBad` | 5 | **0** | **0** |
| killed (wall clock) | 0 | 1 | **0** |

The 2026-09-23 column is what the run's own audit recorded. The five
kernel-side rejections it reported (CSR117+1, GEO111+1, MGT005+1, SEV606+1,
SWX217+1 — equality resolution, condensation, subsumption resolution and
superposition shapes) are all fixed at HEAD; SWX217+1 had also been reported
`VerifiedBad` by the ATP ladder, and now passes both.

`GEO111+1` is specifically a false rejection in the historical
subsumption-resolution check: current strict replay of its archived proof
returns `VerifiedGood`. The old table above remains the audit output from
2026-09-23; do not treat its `VerifiedBad` count as a current re-audit. The
duplicate-target-literal issue and regression are recorded in UI-1 of
[`policies/unresolved-issues.md`](policies/unresolved-issues.md#ui-1--ac_superposition-conclusions-that-are-not-a-superposition-of-their-cited-parents).

An earlier revision of this table claimed 192 at HEAD. That figure predates the
bounded-NNF work, which moved 3 problems from `Certified` to `Unknown` by design
— the trade is named below, and the honest total is 189, not 192.

Every number in this section is a re-audit of an *archived search* on different
hardware than the search itself. That is legitimate — nothing in the kernel
depends on where the proof was produced — but it is not the same as a fresh
campaign, and for the 18 demodulation rows the difference is decisive.

### UEQ CASC-J13 campaign `campaign-ueq-W8C16J1-20260930` (historical, 180 s, 8 workers, `c07cac9`)

A single-division UEQ campaign answers **107 refutations, 107 `VerifiedGood` of
107 applicable, 0 `VerifiedBad`, 0 `Unknown`, 0 `Error`** under `--checks
strict` — clean on every row that produced a proof, against 87.9 % on the W8J2
run above. The certification gap that dominates that table (the 18
`demodulation` rows) is therefore not what limits this division; the 293
remaining rows are `N/A: Incomplete`, i.e. they produced no proof to check.

The stored `codex.db` CASC-J13 UEQ run reported 257/400 raw `Unsatisfiable`
statuses, but its legacy engine used an AC fallback now known to permit invalid
substitutions. A separate strict audit of the archived
`campaign-cascj13-clean-unsound` run found 82 `VerifiedBad` among its 114
proofs. That audit does not classify the specific 257/400 `codex.db` rows or
establish a corrected full-division count. The archived overlap (96 shared raw
labels, 161 legacy-only, 11 current-only) and throughput figures are not a
verified coverage delta. Do not describe 107/400 as a 150-problem regression or
use 257/400 as a valid score.
See [`reports/benchmarks/ueq-2026-09.md`](reports/benchmarks/ueq-2026-09.md).

### Fresh UEQ syntactic-recovery campaign (2026-10-16)

The full-division follow-up at
`~/crates/mrs-bench/results/ueq-syntactic-recovery-j13` generated 112
refutations on all 400 CASC-J13 UEQ problems. Strict audit returned **111
`VerifiedGood`, 0 `VerifiedBad`, 1 `Unknown`, and 0 errors**. For this October 16
recovery campaign, the strict result was **111/400 (27.75%)**, four certified
problems above the 107/400 campaign above; the raw refutation count was 112/400
(28.00%). The remaining `Unknown` is `RNG009-7`, an incomplete `ac_superposition` replay at
node `c3774551` (“superposition conclusion is not a valid rewrite”). This is
the known AC replay gap; no proof was classified `VerifiedBad`.

The recovery run used the shipped portfolio, eight workers on eight physical
cores, and `MRS_SHARED_POOL_INTERVAL=0`. Its host had 96,350 MB RAM, below the
128 GB CASC allowance; the run reported 81,897 MB effective memory. No row
stopped for a resource limit. The 107-to-111 strict-score comparison is
descriptive, not a controlled code-only comparison: it is one run against a
different binary, toolchain and host, and the problem sets differ (101 common,
11 recovery-only, 6 baseline-only). The four-solve increase needs repeated
measurement before it is treated as stable. See the
[`UEQ recovery report`](reports/benchmarks/ueq-soundness-regression-2026-10.md)
for run provenance and the comparison details.

### The residual 22, and what closes them

One ceiling had been doing two jobs: bounding the proof's DAG and bounding
per-step CNF expansion. A long-but-honest proof was refused outright —
`SET017+1`'s 119 335 formulas drew `proof has 119335 formulas, exceeding limit
100000` — which reads in a report exactly like the checker giving up.
`VerificationLimits::max_proof_nodes` (1 000 000) now bounds the input DAG and
`max_nodes` stays at 100 000 for expansion. This fix is included on `main`.

Re-auditing all 215 archived refutations of this run on a 2-core dev box,
`--strict-time 120`, `--jobs 1`:

| | 2026-09-23 kernel | before proof-node limit fix | after proof-node limit fix, pre-target-rigidity kernel |
|---|---:|---:|---:|
| `VerifiedGood` | 152 | 189 | **193** (89.8 %) |
| `Unknown` | 57 | 25 | **22** |
| `VerifiedBad` | 5 | 0 | **0** |
| killed (wall clock) | 0 | 1 | **0** |

The four that moved in that audit were exactly the three node-limit rows plus
the killed one. **This is a historical result from the pre-target-rigidity
kernel and is superseded for `SWV406+1`:** its archived proof contains
superposition node `c502`, which the current kernel rejects because it
specializes a target-clause variable. The 98.9 s / 4.8 GB run established only
that the older kernel accepted the archived artifact; it is not current
certification evidence. `MGT079+1` (227 551 formulas) certified in 26.4 s /
970 MB, `SET017+1` (119 335) in 14.4 s / 660 MB, and `KRS234+1` (103 464) in
13.8 s / 531 MB in that historical audit; those verdicts also refer to the
kernel revision used for that audit.
Cost of the whole re-audit: **310 s wall, 4.77 GB peak RSS** — re-auditing an
archived run is not remote work.

Reasons for the residual 22 (one row per proof):

| count | reason | status |
|---:|---|---|
| 10 | `demodulation` node exceeds the strict rewrite-step limit | **fixed, awaiting re-measurement** |
| 5 | `demodulation` replay could not reach the conclusion within the implemented search | **fixed, awaiting re-measurement** |
| 3 | `demodulation` intermediate clause exceeds the strict size bound | **fixed, awaiting re-measurement** |
| 3 | a `fof_nnf` step whose parent's NNF exceeds the 100 000-node budget (`BIO006+1`, `CSR115+8`, `CSR116+19`) | open, deliberate |
| 1 | `ac_superposition` replay incomplete | **AC matcher defect identified; producer/replay correction and coverage recovery open** |

**Update, 2026-10-15:** restoring ordinary syntactic superposition replay while
retaining restricted AC replay certifies 91 of the old campaign's 114 UEQ
proofs, rejects zero, and leaves 23 inconclusive. The previous 1/82/31 audit
below describes the over-restrictive target-rigid checker, not the repaired
checker. The c26/c502 and small lattice-shaped refusal tests encoded valid
ordinary instances and have been corrected. See the
[recovery report](reports/benchmarks/ueq-soundness-regression-2026-10.md).
The historical fallback diagnosis below is not established solely by observing
target bindings or unequal pre-substitution flattened arities.

The `ac_superposition` row is the one `Unknown` in that table. The archived
replay finding was incomplete: reproducing a conclusion does not validate the
substitution, and target-variable binding alone is not a superposition
soundness violation. Superposition standardizes parents apart, applies a genuine
unifier to both parents, and emits the corresponding resolvent. The old
assoc/comm fallback could instead return a positional substitution after
flattened arities differed without establishing that it unified the terms.
`unify_ac_rigid_id` prevents those matches but also excludes valid standardized-
apart MGUs, so target rigidity is a current completeness restriction, not the
formal soundness criterion. The strict checker must validate the actual unifier
and full resolvent independently.

Two consequences for this file's numbers, stated plainly:

- **The archived old proofs fail current replay.** `VerifiedBad` means the
  archived derivation does not check; it does not classify each failure's
  specific matcher defect. A kernel must not accept a candidate merely because
  the producer emitted it.
- **The archived figures do not change; their interpretation does.** A current
  strict re-audit of the 114 archived CASC-J13 UEQ proofs gives 1
  `VerifiedGood`, 82 `VerifiedBad`, and 31 `Unknown`. This is not a sound 114
  solve baseline, nor does it show that all rejected proofs fail for the same
  reason. Only fresh inference generation measures recovered coverage. Full
  details and the corrected unifier/replay requirements are in
  [`policies/unresolved-issues.md`](policies/unresolved-issues.md) UI-1.

Re-auditing the *archived* proofs cannot close the 18 demodulation rows, and
the reason matters: those proofs predate the `demodulation_steps(...)`
annotation, so replaying them exercises the fallback search path. Only a fresh
search emits the annotation the new replay path consumes. That is why a fresh
campaign is a remote item and the re-audit above is not — see
[`guides/remote-only-work.md`](guides/remote-only-work.md) R1.

The 18 demodulation rows are one gap seen three ways: the trace-replay work
lands them in a bounded search, and the bounds added afterwards (rewrite steps,
intermediate clause size) then split the residue by which bound fired first.
They are fixed in code and unmeasured, which is exactly why the next step is a
fresh campaign rather than another edit.

The NNF-budget row is the price of bounding that conversion, and it is a price
worth paying: those three problems have IFF structures whose unbounded NNF was
large but finite, while an unbounded conversion on a slightly deeper chain is
what made `PRV043+1` undecidable in any budget. A fixed bound fails closed and
fast; an adaptive one is possible later if those three are ever worth it.

The same bounded-NNF work also removes a hang class that no corpus score would
have shown: any proof or problem containing a long biconditional chain used to
be undecidable in any budget. `PRV043+1` is the committed example.

The demodulation gap was 75 % of everything the kernel could not certify, and
it was not a budget problem: raising `max_rewrite_steps` from 64 to 10⁶ and the
rule-set cap from 16 to 4096 converted 2 of 18 and hung the rest. A demodulation
step collapses a whole fixpoint of unit-equality rewriting into one node citing
every equality it used, so the kernel had to *search* for a rewrite order, with
a greedy first-match walker and no backtracking across positions.

The prover already knows the answer, so it now records it: `demodulate_id`
writes every rewrite it applies into the `ProofWitness::Demodulation.steps`
field that was always present and always empty, and `mrs-proof` emits it as
`demodulation_steps(rule(<parent>, <literal>, [<path>]), …)`. The kernel
replays the trace — recomputing each rewrite by matching the cited equality
against the named subterm, backtracking over the two orientations, since a step
is contracting under one and expanding under the other — and accepts only when
the replay reproduces the exported conclusion. A trace that does not replay
falls back to the bounded search, so a foreign prover's annotation or a recorder
defect costs speed, never certification.

Those archived proofs predate the annotation, so they still exercise the search
path and the 193/215 re-audit figure is the *fallback* number after the
proof-node-limit fix. The post-annotation figure needs a fresh run on 8-core
hardware:

```bash
MRS_WORKERS=8 crates/mrs-bench/certification_campaign.sh \
    --edition casc-j13 --systems mrs --divisions fne,feq,ueq \
    --casc-times --jobs 2 --output crates/mrs-bench/results/cert-j13-$(date +%Y%m%d)
```

Expect the 18 demodulation rows to move to `Certified`; if they do not, the
reason histogram names the shape that still fails. `--subset <file>` restricts a
campaign to named problems when only a division or a regression is being
re-measured, and the campaign resolves the corpus from the run's own
`run_meta.txt` rather than from `--output`.

To re-audit a run that already exists without paying for the search again:

```bash
crates/mrs-bench/certification_campaign.sh --audit-only \
    crates/mrs-bench/results/cert-j13-20261002
```

Phase 1 is the expensive half — every problem at the full wall clock — and
nothing in the audit depends on the search having just finished, so a run
directory is enough to re-audit against the current kernel.

### FEQ campaigns of 2026-10-02, and the kernel-limit work

Two FEQ campaigns were audited on 2026-10-02 and, unlike the runs above, they
were audited *twice*: once by the build of that day and once after the
kernel-limit work on `cert/feq-kernel-limits`. Both audits replay the same
retained proofs, so the comparison is like for like.

| campaign | audited before | audited now |
|---|---:|---:|
| `campaign-cascj13-feq-W8C8J1-20261002` | 47 `VerifiedGood`, **16 `VerifiedBad`**, 3 `Unknown` | **64 `VerifiedGood`, 0 `VerifiedBad`**, 2 `Unknown` |
| `campaign-casc30-feq-W8C8J1-20261002` | 90 `VerifiedGood`, 8 `Unknown`, 1 `Timeout` | **92 `VerifiedGood`**, 6 `Unknown`, 1 `Timeout` |

Both columns are the official harness (`audit_casc_proofs --checks strict
--strict-time 120`) over the campaigns' own retained proofs, so they are like for
like; the proofs are not re-searched. Re-audit with
`crates/mrs-bench/certification_campaign.sh --audit-only <run-dir>`; the archived
run directories record the *producing* machine's absolute paths, so they need
`CASC_PROBLEMS_ROOT` or `--edition` pointed at the local corpus.

The casc-j13 `VerifiedBad` column is the point. Sixteen refutations were being
reported as **broken proofs** when they are sound, and the cause was one
comparison: `alpha_equiv` pairs `And`/`Or` operands without flattening the
connective, so `A & B & C` and `C & B & A` compare unequal. A proof leaf is a
re-serialisation of its cited axiom, not a copy of it, so every `%include`
problem whose axiom grouped its conjuncts differently was refused. All 16 were
confirmed to be AC-permutations of their cited axioms by a canonicaliser written
independently of the kernel before the comparison changed, and the fix adds the
AC laws of `&`/`|` — valid in every model — at named-leaf matching only. The
global `alpha_equiv` contract is unchanged and a test pins it. Full write-up,
including why this was not a limit and why widening here is sound:
[`policies/unresolved-issues.md`](policies/unresolved-issues.md) UI-4.

Eight rows remained undecided across the two campaigns after that work, in two
families, and neither was a ceiling that could be raised:

* **Five** were `cnf_transformation` steps whose cited definitions have bodies
  over blocks the greedy fold could not tell apart. The discriminator is which
  source variables each block uses, and the kernel's variable model does not
  carry that: `LowerCtx` numbers variables per formula, so two definitions over
  the same block shape get identical `VarId`s.
* **Three** were `ALG102+1` c391, `ALG104+1` c281 and `ALG127+1` c199, whose
  sources expand combinatorially into clauses, so no ceiling helps; the
  whole-source expansion is the wrong algorithm for them.

Both families are now decided by complementary bounded kernel checks. The
goal-directed residue check (`goal_directed_cnf_entailment`) distributes the
goal clause over the source instead of expanding the entire source. The
variable-name-aware definition matcher uses original per-formula names without
changing `VarId` scopes, and the conjunct-local path expands only the relevant
top-level conjunct when that suffices. The residue check remains as a fast path;
all checks fail closed when their bounds or matching preconditions are not met.
On a 16-core, 128-GB host, the strict audit of the same retained FEQ proofs
improved from 94 to 100 `VerifiedGood` out of 109 applicable refutations, with
no `VerifiedBad`. Two `Unknown`, one timeout, and six withheld proofs remain for
other reasons.

Details, the per-proof before/after verdicts, and the soundness argument:
UI-7.

### CASC-J13 combined campaign (2026-10-16)

The combined run
`~/crates/mrs-bench/results/campaign-casc-j13-W8C8J1-20261016` covered all 800
problems in FEQ, FNE, and UEQ, sequentially with eight workers, `MRS_HARDWARE=casc`,
and official 180-second limits. Its strict audit certified **221/800**:
**FEQ 72/300, FNE 36/100, and UEQ 113/400**. The 114 UEQ refutations included
113 `VerifiedGood` and one `Unknown` (`RNG009-7`, the unresolved AC-superposition
replay issue); no proof was `VerifiedBad`. Other run outcomes: 505 `Timeout` and
73 `GaveUp`, with zero resource-outs, errors, or `Other` statuses.

This full-division measurement is CASC-mode shaped: eight workers on a host with
16 physical cores and 128,019 MB RAM. It is still a single run, and its dirty
tree/build identity is pinned by binary SHA-256
`b551916d3d379087fdb99ef0486d7fc98430e54146e8943960346a662d4a5069` (recorded
commit `dfef326c`, `git_dirty=true`). It should not be treated as a reproducible
score delta against runs with different binaries or hardware modes.

Against the closest standalone measurements, the combined campaign certified
two additional UEQ problems net (109 common, four combined-only, two
recovery-only), five additional FNE problems (31 common, five combined-only),
and one additional FEQ problem net (70 common, two combined-only, one
standalone-only). The FEQ standalone run was adaptive mode; the FNE run was an
earlier adaptive run; the UEQ recovery run used another CASC-mode binary and
host. These differences belong in the intermittency inventory, not as causal
claims about the source change.

The standalone FEQ run `campaign-cascj13-feq-W8C8J1-20261016` is a distinct
measurement: it certified 71/300 under adaptive mode and a much smaller memory
budget. See [`results/README.md`](results/README.md) for its comparison and the
per-problem [`intermittency inventory`](results/intermittency.md).

### FEQ CASC-J13 standalone campaign (2026-10-16)

The standalone run
`~/crates/mrs-bench/results/campaign-cascj13-feq-W8C8J1-20261016` completed
all 300 FEQ problems and generated **71 theorems**. Strict replay certified
**all 71 (`VerifiedGood`), with 0 `VerifiedBad`, 0 `Unknown`, and 0 errors**.
The other outcomes were 184 `Timeout`, 42 `GaveUp`, and three `ResourceOut`.
The resource-outs were `CSR036+5`, `CSR050+5`, and `CSR066+5`, each with
540,249 axioms; they reached adaptive per-run memory limits around 44 GB.

This run is not a canonical CASC-hardware score despite its directory name:
`run_meta.json` has no `MRS_HARDWARE=casc`, and per-problem hardware lines say
`adaptive` on a host with 16 physical cores and about 44 GB per-run memory. It
used eight workers and `jobs=1`, but its 71/300 result should be read as an
adaptive-host measurement. The same-day combined FEQ/FNE/UEQ campaign ran in
`casc` mode with eight workers and a 128-GB host; its FEQ slice produced 72
theorems, all `VerifiedGood`. The standalone and combined campaigns share 70
FEQ solves: the combined run additionally solved `GEO277+1` and `SWB073+1`,
while the standalone run additionally solved `SWW298+1`. These are separate
single measurements with different binaries and hardware configurations, not a
controlled A/B comparison.

The standalone metadata records commit
`abeda8c53aab2d96e7f42c10969bb569e45e1646` with a dirty tree, binary SHA-256
`76ee80a58a71dd0e2956df70dca8ed35687e21861a115f96c3ffa4474ccbc8f1`, and
Rust 1.99.1. The harness host had 63,763 MB RAM; adaptive per-problem budgets
were approximately 44 GB. The official FEQ wall clock was 180 seconds; the
metadata's 120-second default was overridden by `use_casc_times=1`.

The fresh standalone audit also certifies `GEO111+1`; its `VerifiedBad` in the
October 15 archived audit was a kernel comparison false rejection, as described
under UI-4 below. The old audit artifact remains a historical record.

### CASC-30 combined FEQ/UEQ campaign (2026-10-16)

The 700-problem run
`~/crates/mrs-bench/results/campaign-casc30-ueq-feq-W8CASCHJ1-20261016` used
the CASC hardware profile, eight workers, `jobs=1`, and official 240-second
division limits. The strict audit certifies **105 FEQ proofs** and **118 UEQ
proofs**. The other emitted results require care: FEQ has 2 `VerifiedBad`, 1
`Unknown`, and 1 verifier `Timeout`; UEQ has 5 `VerifiedBad` and 1 malformed
proof artifact. Thus this is 223 certified proofs, not the 233 raw refutations.

The FEQ rejections are `KLE071+1` (inconsistent symbol arity) and `SWV486+2`
(invalid `ac_superposition` rewrite). `LCL894+1` remains inconclusive at AC
superposition replay; `ALG049+1` exceeded the strict verifier's 120-second
budget. UEQ rejections are `MVA008-1` and `MVA009-1` (cited leaf mismatches),
`REL034-2` and `RNG009-5` (inconsistent symbol arities), and `RNG009-7` (cited
leaf mismatch). `REL045-2` has a refutation status but no `$false` proof root
and no explicit proof-omission marker; it is not certified.

Against the October 12 CASC-mode clean FEQ campaign, this run certifies 39
additional problems and loses 4, with 66 in common (70 → 105 certified).
Against the October 7 audited CASC-30 UEQ run, it gains 5 and loses 14, with
113 in common (127 → 118 certified). The latter result is a regression in
strictly certified coverage, and its five rejected proofs preclude treating
raw refutations as a sound score. These comparisons are observational across
different campaign builds, not a controlled A/B. See
[`results/README.md`](results/README.md) for the evidence, per-problem status
sets, and provenance.

At the time of this October 16 review, keep **127/300** from the October 7
audited campaign as the CASC-30 UEQ comparison baseline. The October 16 result of 118
`VerifiedGood` is lower and carries five `VerifiedBad` proofs plus one
refutation without a proof root; it is not a replacement baseline. The five
rejected UEQ proofs span mismatched cited leaves (`MVA008-1`, `MVA009-1`,
`RNG009-7`) and contradictory symbol-arity signatures (`REL034-2`,
`RNG009-5`). The raw 124 UEQ refutations must not be reported as a sound solve
count until those derivations are resolved and the archived proofs pass strict
re-audit. None of these rows stopped at a resource limit.

The host had 95,969 MB RAM, below the 128-GiB CASC allowance; the effective
budget reported by the prover was 81,897 MB. No run ended for a resource limit.
The highest observed per-problem peaks were 64,650 MB (`CSR037+5`, FEQ) and
61,248 MB (`ROB005-1`, UEQ). Metadata records dirty commit `dfef326c`, Rust
1.99.1, and binary SHA-256
`7c9230d46623933a5ab7885d0e42bc6c9b2c02ddd4021af064da1e22bb39eb4f`.

The stricter FEQ and UEQ comparisons are recorded per problem in the
[`intermittency inventory`](results/intermittency.md). FEQ's 105 certified
proofs are 35 above the October 12 clean campaign; UEQ's 118 are nine below the
October 7 audited run. Because the latter has five `VerifiedBad` proofs, treat
the October 16 UEQ result as a proof-generation/audit regression to investigate,
not a new score baseline.

`ALG049+1` deserves its own line because "certifies" and "certifies in budget"
are different claims. It is the casc-30 `Timeout` in the table above, and given
900 s it certifies — in **396 s** and 777 MB, down from over 900 s before this
work. The audit's per-proof kernel budget is `--strict-time 120`, so at the
campaign's own budget it is still a `Timeout`. Two of the eleven rows in the
"not certified" column are therefore not the same kind of thing: eight are
`Unknown` and one is over budget.

### Fast invariant

`crates/mrs-proover/tests/mutation_sweep.rs` keeps seven real `mrs` proofs
(`tests/resources/mrs_proofs/`) as canaries: each must certify, and none of 66
mechanical mutations of them may. That is the always-on regression net for
this section, in under a second, with no ATP.

### Satisfiability (EPS) is a separate axis

A `Satisfiable` claim is credited only with a model. The certifier verified a
solver model clause by clause and then discarded it, so every EPS result was
`Satisfiable` with nothing checkable — the audit's model path read 0 certified
models across the whole corpus and the kernel's 1 188-line validator was never
fed. The model now travels with the verdict: the SAT-backed tier turns its
re-verified assignment into a complete `ModelCertificate`, the ordered-closure
tier recovers one from the same grounded set, and `mrs` prints it in an SZS
`FiniteInterpretation` block that `mrs-proover` validates as `VerifiedGood`.
Under `--self-check` the kernel re-validates it before the status line stands.

That model is only sound if the certificate reads the constants the way the
equality pass wrote them, and it did not. `build_model_certificate` gave every
constant its own domain element, so for a clause set containing a unit
equation `a = b` — consumed by the union-find pass, which rewrites every
occurrence to one class representative — it emitted a certificate asserting
`a != b`. The verdict was right and the model backing it was wrong. The class
map is now threaded to the builder, and the builder re-derives the requirement
from the originals itself rather than trusting its caller, since this failure
mode is a silent wrong answer on a `Satisfiable` verdict.

The status/polarity convention matters here, and a first implementation got it
wrong in the direction that hides results. A problem supplied directly as
`negated_conjecture` clauses — the shape the CASC EPR divisions are made of —
has no conjecture to falsify, so a model of it is a `Satisfiable` answer, not a
counter-model. The kernel's per-formula checks always had that right; its
summary check for the status did not, and treated any `negated_conjecture` role
as a conjecture. `mrs --self-check` on `EPS/SYN322-1.p` therefore reported
`GaveUp` for a model that `mrs-proover` independently accepted, and a campaign
reported every EPS model as `invalid_model` — indistinguishable from "the prover
emitted no models". Now: `Satisfiable` requires no `conjecture` role,
`CounterSatisfiable` requires one, and the same problem under `--self-check`
answers `Satisfiable` with a kernel-certified model. `crates/mrs-proover/tests/model_certification.rs`
pins all four cells of that matrix.

### Fresh CASC-30 EPS campaign (2026-10-19)

The full-division run
`~/crates/mrs-bench/results/campaign-casc30-eps-W8CASCHJ1-01-20261019`
returned 44 `Satisfiable` answers on 100 problems. The strict model audit
certified **40**, found **0 invalid**, and marked **4 inconclusive**; the other
56 problems were 10 `GaveUp` and 46 `Timeout`. The inconclusive models are
`NLP115-1`, `NLP118-1`, `NLP120-1`, and `NLP123-1`—the same four that remained
inconclusive in the September 28 audit.

Against `cert-eps-20260928`, all 38 previously certified models remain
`VerifiedGood`, with two added: **`SYN441-1` and `SYN529-1`**. There are no
certified-model losses. This moves both raw `Satisfiable` coverage and certified
model coverage from 42/38 to 44/40. Both new model rows were present as
inconclusive model answers in September; the change is certification recovery
as well as solve coverage. Against `cert-eps-20260926`, all four previously
certified models remain certified and 36 more are added. This is a comparison
of archived campaigns, not a matched A/B.

The run used `MRS_HARDWARE=casc`, eight workers in the certified/portfolio
7+1 split, `jobs=1`, and the official 120-second EPS limit. The host had eight
physical cores and 96,350 MB RAM, less than the nominal 128-GiB CASC allowance;
per-problem logs report an effective memory budget of 81,897 MB. The maximum
observed row peak was 33,731 MB (`SYN888-1`), with no resource-limit result.
For `SYN441-1` and `SYN529-1`, the portfolio worker was terminated at the
118-second division budget after the certified worker had already returned a
model. Both model certificates passed the strict checker; this is not a failed
or invalid answer.

Provenance: commit `40278337`, dirty tree, Rust 1.99.1, binary SHA-256
`a2f8178145f688bdf1deeb47648938d88d7d0039a19d8754237901aa458b046d`. Full
row-level outcome and comparison detail is in
[`results/README.md`](results/README.md), and the certified-model signatures
are in [`results/intermittency.md`](results/intermittency.md).

### Fresh CASC-30 EPU campaign (2026-10-19)

The full 100-problem run
`~/crates/mrs-bench/results/campaign-casc30-epu-W8CASCHJ1-02-20261019`
returned 11 refutations, all **strict `VerifiedGood`**, with no `VerifiedBad`,
`Unknown`, or proof-audit timeout. The other rows were 27 `GaveUp` and 62
`Timeout`. Compared with both the September 26 certified run and the October 2
EPU campaign, the certified set retains all nine existing solves and adds
`HWV078-1` and `MSC024-1` (+2, no regressions). This is one full-division
measurement, not a replicated coverage estimate or a matched grounding A/B.

Both new refutations used the `epr_equality` route. `HWV078-1` emitted a
52,857-node, 13,382,823-byte proof via `derivation_loop` in 53.4 s;
`MSC024-1` emitted a 26,189-node, 8,057,596-byte proof via `lrat_lift` in 4.5 s.
The larger proof exceeds the old 8-MiB output cap but fits the current 32-MiB
limit and strictly replays. These outcomes address the previously observed
`proof_extraction_failed` cases; see UI-5 for the earlier diagnosis and the
paired EPU measurements.

The CASC-mode host had eight physical cores and 95,979 MB RAM, below the
128-GiB allowance; effective memory was 81,582 MB. Peak observed memory was
25,692 MB (`HWV081-1`), with no resource-limit exit. Provenance: commit
`40278337`, dirty tree, Rust 1.99.1, binary SHA-256
`947aba9b604307f33e86d595b6112def78b42925f3a6ebeefac114aaf7cb9c96`.

This establishes an observed increase from 9 to 11 strict-certified EPU solves
against the two archived CASC-shaped runs; both new solves are `HWV078-1` and
`MSC024-1`, and all prior nine remain. It does **not** yet establish a replicated
rate gain attributable to the EPR grounding route: this is one post-change run,
not a paired off/on measurement with the same build and environment. Repeat
matched grounding-off/on CASC-mode full-division runs before making that causal
claim.

### CASC-30 EPU follow-up (2026-10-26, adaptive mode)

The full-division campaign `campaign-casc30-epu-W8C8J1-20261026` also returned
11 refutations, all **strict `VerifiedGood`**, with zero `VerifiedBad` or audit
timeouts; the remaining rows were 27 `GaveUp` and 62 `Timeout`. Its certified
set is unchanged from October 19. `HWV064-1` and `SYO589-1` are the only
status flips, both between unsolved outcomes.

This is not a second canonical CASC-mode run: although it used eight requested
workers and the official 120-second limit, the archived per-problem logs report
`hardware=adaptive` on a host with 16 physical cores. The solve-set repeat is
useful outcome evidence, but it does not establish a CASC-shaped replication or
a causal timing improvement. See the [archived campaign results](results/README.md)
and the [EPU telemetry follow-up in UI-5](policies/unresolved-issues.md).

### Fresh CASC-30 ICU campaign (2026-10-19)

The full 101-problem run
`~/crates/mrs-bench/results/campaign-casc30-icu-W8CASCHJ1-97-20261019`
returned 4 refutations, all **strict `VerifiedGood`**, with zero `VerifiedBad`,
`Unknown`, or checker timeouts. The remaining rows were 18 `GaveUp`, 78 `Timeout`,
and 1 `Error` (`CSI008+1`, killed by OS OOM killer on a 2,004,866-axiom input).

Compared with `campaign-casc30-icu-W8C8J1-20261002`, the strict certification
rate on refutations rose from 3/5 (60.0%) to **4/4 (100.0%)**. Both `CSE007+1`
and `EEE001+1`—which previously returned `Unknown` under strict formula-size
limits on NNF and negated conjecture expansion—certified cleanly (`VerifiedGood`
in 1.92 s and 0.49 s, respectively) following commit `13653b9`. `EEE009+1`
(certified in October 2 in 45.7 s) timed out at 480 s on the 1.80 GHz host,
establishing it as an intermittent solve under parallel 8-worker search.
`CSI007+1` and `EEE007+1` certified in both campaigns.

Because 44 of the 101 ICU problems carry non-decisive reference statuses
(`expected=GaveUp`), `casc.sh` grades `CSE007+1` as `verdict=unknown` despite its
verified proof. On decisive references alone (`expected=Theorem`), the score is
3/55 (5.5%).

The CASC-mode host had 16 physical cores and 63,763 MB RAM, below the nominal
128-GiB CASC allowance; effective memory was 54,198 MB. Peak observed memory
among completed jobs was 53,772 MB (`EEE009+1`). Provenance: commit `40278337`,
dirty tree, Rust 1.99.1, binary SHA-256
`2982908b6da78fd0c791a171f4e47af6207c93b80512befcae271caf46537865`. Full
row-level outcome detail is in [`results/README.md`](results/README.md), the
[ICU certification report](reports/benchmarks/icu-2026-10.md), and the
[`intermittency inventory`](results/intermittency.md).

### Fresh CASC-30 FEQ campaigns (2026-10-20 and 2026-10-21)

Two consecutive full 400-problem runs were evaluated on canonical 8-core hardware (`mtsdev01`):
- `~/crates/mrs-bench/results/campaign-casc30-feq-W8CASCHJ1-01-20261020` (Oct 20)
- `~/crates/mrs-bench/results/campaign-casc30-feq-W8CASCHJ1-01-20261021` (Oct 21)

Both runs produced identical certification outcomes: exactly **108 refutations (`Theorem`)**,
**103 `VerifiedGood` (95.4%)**, **0 `VerifiedBad` observed**, 2 `Unknown`,
1 verifier `Timeout`, and 2 `Proof Omitted`. Oct 20 returned 249 `Timeout` and 43 `GaveUp`;
Oct 21 returned 244 `Timeout` and 48 `GaveUp`. Zero process errors, crashes, or silent kills
occurred in either campaign.

Compared with `campaign-casc30-ueq-feq-W8CASCHJ1-20261016`, strict unsoundness dropped from
2 `VerifiedBad` to **0**: both `KLE071+1` (fixed symbol signature arity) and `SWV486+2` (fixed AC
superposition validation) certify strictly as `VerifiedGood` across both runs. Two residual
proofs remain `Unknown` at incomplete AC superposition replay (`KLE132+1` and `LCL894+1`),
`ALG049+1` timed out in the verifier (>120 s) on an 8.2k-node proof in both runs, and two
refutations (`SET017+1` and `SET072+1`) were withheld exceeding the 32 MB proof limit.

Across the two runs, 107 of 108 solved problems are identical. Exactly one borderline problem
pair swapped near the 240 s horizon due to thread racing under 8-worker concurrency: `SWV458+1`
solved in 28.4 s on Oct 20 (`VerifiedGood`) but timed out on Oct 21; `SWV457+1` timed out on Oct 20
but solved in 153.4 s on Oct 21 (`VerifiedGood`).

Both runs establish production confirmation of the quadratic SOS pre-flight fix (UI-10 / UI-2)
on 96 GB hardware: previously hung problems terminated cleanly, with `BIO005+1` and `BIO006+1`
both solving in ~157 s and strictly certifying in both runs.

Hardware: `mtsdev01` (8 physical cores, 96,350 MB RAM, effective memory ceiling 81,897 MB).
Peak observed memory was 64,651 MB (`CSR037+5`). Provenance: commit `a38c8bc8` (binary SHA-256
`8029b1d6c1fee6b5b533365823755a659bca31eb33e9d4e1e92e3e23cf48f762`) on Oct 20; commit
`c45227ff` (binary SHA-256 `fd60bd269efe77c249ba2531605b6223fed510df275e0446008c9cf0fd106d19`)
on Oct 21. Detailed telemetry and domain breakdowns are in the
[FEQ campaign report](reports/benchmarks/feq-2026-10.md) and
[`results/README.md`](results/README.md).

### Supplemental CASC-30 FEQ run (2026-10-29)

`~/crates/mrs-bench/results/campaign-casc30-feq-02-20261029-123324` completed
all 400 problems at the official 240-second FEQ limit. It returned **109
`Theorem`**, 219 `Timeout`, and 72 `GaveUp`. Strict audit certified **104/109
proofs as `VerifiedGood`**, with **0 `VerifiedBad`**, 3 `Unknown`, 1 verifier
timeout, and 1 proof omitted. The strict verified count is **104/400 (26.0%)**;
the raw theorem count is 109/400 (27.25%). No process errors or resource-outs
were recorded.

The non-`VerifiedGood` refutations are `COM149+1`, `GEO340+1`, and `KLE071+1`
(`Unknown`); `ALG049+1` (verification exceeded the 120-second limit); and
`GEO559+1` (57.46 MB proof omitted at 137,948 nodes). All 92 `VerifiedGood`
proofs from the Oct 28 FEQ artifact on `mtsdev02` re-certified. Eleven of its
12 `no_proof` rows now pass strict audit; `KLE071+1` emitted a proof but remains
`Unknown`. `SWV458+1` is one new raw theorem and is `VerifiedGood`. This is a
notable proof-output improvement across the two artifacts, not a controlled
source-change attribution: both builds are dirty and have different binary
hashes. The new 104/109 result is also two strict solves below the earlier
8-core candidate observation (106/111), so it does not replace that baseline.

The run used the automatic FEQ order `12,11,10,6,8,1,4,13`, eight workers,
`jobs=1`, and `MRS_HARDWARE=casc`. Host `mtsdev02` has 8 physical cores and
95,979 MB RAM; the effective memory limit was 81,582 MB, below the configured
131,072 MB allowance. No job reached that limit; maximum RSS was 65,174 MB
(`CSR037+5`). Provenance: run ID `mrs_bench_20261029_123429_6cc4f7d9`, commit
`3bb872130a77ea2f1586ff89ab69082fd14c09ff` (`git_dirty=true`), binary SHA-256
`2681fbf48120e1d619fcf60f3f12fa85f3ae25ffa0bcd821c0f5993fa0c0c1a7`. All 400
problem rows are unique; raw output and present proof hashes match, and the
`run.csv` digest matches the audit identity. Full observations are in the
[FEQ candidate report](reports/benchmarks/feq-candidate-portfolio-2026-10.md)
and [`results/README.md`](results/README.md).

### Supplemental CASC-30 FEQ explicit-portfolio run (2026-11-05)

The complete 400-row run used `[1,2,6,8,10,11,12,15]`, eight workers,
`MRS_HARDWARE=casc`, no cross-strategy sharing, and the official 240-second
limit. It returned 110 raw `Theorem` statuses, 238 `Timeout`, 49 `GaveUp`, and
3 `Error` rows. The bundled strict audit recorded **96 `VerifiedGood`**,
0 `VerifiedBad`, one `Unknown` (`COM149+1`), one verifier timeout (`ALG049+1`
under its 120-second limit), and 12 `no_proof` outputs. The run log warns that
the release binary was older than sources; the three errors were exit 137 /
`SIGKILL` with unconfirmed cause. The 8-core host had 95,969 MB RAM and
81,573 MB effective memory, below the 128-GiB CASC allowance.

A November 6 review-time replay with the current checker and a 240-second
strict limit verified 98 proofs, including `COM149+1` and `ALG049+1`. However,
the replay's corpus digest (`9a9cabd1…77570a`) differs from the bundled audit's
(`bb153a22…b6f16`), so this is not an identity-matched re-audit and does not
replace the archive's 96/400 count. By raw problem-name sets, the Nov 5 run
shares 107 theorems with the Nov 3 full-run FEQ rows (3 Nov 5-only, 5 Nov
3-only), and 105 with the October 8-core candidate (5 candidate-only, 6
October-only). The portfolios were run on different dirty builds; these are
not controlled estimates or grounds to promote the candidate. See the
[campaign report](reports/benchmarks/feq-casc30-explicit-portfolio-2026-11-05.md)
and [`results/README.md`](results/README.md).

### Full CASC-30 FEQ campaign on 16-core host and strict re-audit (2026-11-23; supplemental)

The complete 400-problem CASC-30 FEQ campaign `~/campaign-casc-30-feq-J1-97-20261123` evaluated
all 400 rows on `tlpnf9701` (Intel Xeon Silver 4108 @ 1.80 GHz, 16 physical cores, 63,763 MB RAM,
54,198 MB effective memory under `casc`) with eight workers, disabled sharing, `jobs=1`, and
official 240-second limits (`--casc-times`). It returned **115 raw `Theorem` answers** (28.75% solve rate,
setting a new CASC-30 FEQ high-water mark, +1 over Nov 7), **62 `GaveUp`**, **222 `Timeout`**, **1 `ResourceOut`**
(`NUM925+3` hit the 54,198 MB effective memory ceiling at 211.8 s), and **0 `Error`** (all 400 processes
exited cleanly with code 0).

The bundled strict audit recorded 41 `VerifiedGood`, 3 `VerifiedBad`, 70 `Unknown`, and 1 `Proof Omitted`
(`GEO559+1`). 69 of the 70 `Unknown` results were missing-`Axioms/` load errors caused by the campaign audit
environment setting `tptp_root` to `problems/casc-30`. The 3 `VerifiedBad` rejections (`GEO340+1`, `NUM926+2`,
`PUZ078+1`) failed on the strict syntactic SAT-variable equality check. A full-library strict re-audit with
`TPTP=/home/hack/TPTP-v10.0.0` and the equality-symmetry fix in commit `77abfb2`
certified **111 / 114 proofs as `VerifiedGood` (97.4%)**, with **0 `VerifiedBad`**, **3 `Unknown`**
(`BIO005+1` and `ITP019+5` on non-ground arithmetic formulas, and `LCL894+1` on AC-equivalence search limit),
and **1 `Proof Omitted`** (`GEO559+1`, proof withheld at 72.6 MB > 32 MiB emission limit).

The producer tree was dirty at commit `cef44237029c7ffe436b640553627c882c000bca`
(binary SHA-256 `6d1d3b071d14e7fddb75bb57a3c1005a8b55cc9881d154418e4252fd482c34d9`).
This is a supplemental observation on an unpinned 16-physical-core host with 64 GB RAM. See the
[full FEQ report](reports/benchmarks/cert-30-feq-2026-11-23.md).

### Fresh CASC-30 UEQ campaigns (2026-10-20 and 2026-10-21)

Two consecutive full 300-problem runs were evaluated on canonical 8-core hardware (`mtsdev02`):
- `~/crates/mrs-bench/results/campaign-casc30-ueq-W8CASCHJ1-02-20261020` (Oct 20)
  returned 124 refutations (`Unsatisfiable`), 167 `Timeout`, and 9 `GaveUp`.
  Strict audit certified **120 `VerifiedGood` (96.8%)**, with **0 `VerifiedBad`**,
  4 `Unknown`, 0 checker timeouts, and 0 omitted proofs.
- `~/crates/mrs-bench/results/campaign-casc30-ueq-W8CASCHJ1-02-20261021` (Oct 21)
  returned 123 refutations (`Unsatisfiable`), 166 `Timeout`, and 11 `GaveUp`.
  Strict audit certified **119 `VerifiedGood` (96.8%)**, with **0 `VerifiedBad`**,
  4 `Unknown`, 0 checker timeouts, and 0 omitted proofs.

Both runs observed zero rejected proofs (`VerifiedBad = 0`) across 247 total evaluated refutations,
reproducing the complete resolution of the 5 false rejections and 1 missing root from the
2026-10-16 campaign:
- `MVA008-1` and `MVA009-1` (leaf matching with residual axioms) certify strictly as `VerifiedGood` in both runs.
- `REL034-2` (symbol arity conflict) certified strictly as `VerifiedGood` on Oct 20 (timed out at 238.8 s on Oct 21).
- `REL045-2` (previously omitted proof root) certifies strictly as `VerifiedGood` in both runs.
- `RNG009-5` and `RNG009-7` properly fail closed as `Unknown` due to incomplete AC rewrite replay in both runs.

Together with `GRP179-2` and `REL027-3`, exactly the same 4 residual proofs remain `Unknown`
due to incomplete AC superposition rewrite replay across both campaigns. Across both runs, 123 of 124
refutations re-solved identically (>99% replicate consistency).

Hardware: `mtsdev02` (8 physical cores, 95,979 MB RAM, effective memory ceiling 81,897 MB).
Peak observed memory among completed jobs was 63,428 MB on Oct 20 and 67,525 MB on Oct 21
(both on `ROB005-1`). Provenance: commit `a38c8bc8` (binary SHA-256
`21e72729ecf09c86b78f35caa56d91a9b06c969771988fac806dcc68d3987ecb`) on Oct 20; commit
`c45227ff` (binary SHA-256 `eb9a70780d9249618e62468501ebc56bce280f53a0051570fde2f0e0d2a99435`)
on Oct 21. Detailed telemetry and domain breakdowns are in the
[UEQ campaign report](reports/benchmarks/ueq-2026-10.md) and
[`results/README.md`](results/README.md).

### Supplemental CASC-30 UEQ follow-up (2026-10-28)

`campaign-casc30-ueq-W8CASCHJ1-01-20261028` returned 124 raw refutations on
all 300 problems. Strict audit certified **124/124 `VerifiedGood`**, with
**0 `VerifiedBad`** and no proof omissions. This is a supplemental single run,
not a baseline update: its build metadata is dirty, and the 8-core host had
96,350 MB RAM, below the configured 128 GB CASC allowance. The maximum recorded
RSS was 32,016 MB (`LAT150-1`); the maximum virtual peak was 51,946 MB
(`ROB005-1`). See the [October 28 UEQ follow-up report](reports/benchmarks/ueq-follow-up-2026-10-28.md).

### Supplemental CASC-30 UEQ follow-up (2026-10-29)

`~/crates/mrs-bench/results/campaign-casc-30-ueq-CASCHJ1-97-20261029` ran all
300 CASC-30 UEQ problems with eight workers, `jobs=1`, automatic UEQ schedule,
and `use_casc_times=1` (the official 240-second UEQ limit; the recorded 120 s
is only the harness default). It returned **149 `Unsatisfiable`**, 118
`Timeout`, 25 `ResourceOut`, and 8 `GaveUp`. Strict proof audit certified
**149/149 `VerifiedGood`**, with **0 `VerifiedBad`**, no omitted proofs, and no
checker errors. Thus **149/300 (49.7%) is a valid strictly verified count for
this artifact**; it does not validate the historical, unsound 222/300 UEQ
snapshot.

This is a supplemental observation, not a controlled comparison or replacement
for the established CASC-30 baseline. The build was dirty, this was one run,
and the host (`tlpnf9701`, Xeon Silver 4108) reported 16 physical cores and
63,763 MB RAM. It used eight search workers, but the host was not an 8-core
machine or CPU-pinned. Although `MRS_HARDWARE=casc` configured the 131,072 MB
allowance, the effective memory limit was only 54,198 MB
(`mem_unrepresentable=1`). All 25 `ResourceOut` rows hit that memory ceiling:
7 GRP, 11 LAT, 4 REL, 2 RNG, and 1 MVA. The resource-limited problems were
`GRP164-1`, `GRP164-2`, `GRP177-1`, `GRP180-1`, `GRP180-2`, `GRP181-1`,
`GRP181-2`, `LAT139-1`, `LAT141-1`, `LAT149-1`, `LAT150-1`, `LAT151-1`,
`LAT154-1`, `LAT155-1`, `LAT162-1`, `LAT186-10`, `LAT206-10`, `LAT223-10`,
`MVA003-1`, `REL016-10`, `REL016-3`, `REL017-1`, `REL044-1`, `RNG019-7`, and
`RNG020-7`.

The `peak_rss_mb` column is empty for this campaign. Its 299 recorded
`peak_virtual_mb` values are virtual address-space peaks, not RSS; the maximum
was 94,366 MB (`GRP181-2`). Each resource-out detail records the 54,198 MB
limit and RSS at or above that threshold. The 149 emitted proofs are present
and all pass their recorded SHA-256 checks; raw stdout/stderr hashes agree with
`run.csv`, and its hash agrees with `certification/audit-identity.json`.

Provenance: run ID `mrs_bench_20261029_193614_f1f40707`, commit
`31b81f32e312f2fb9f142d79a95d163056356b29` (`git_dirty=true`), binary SHA-256
`f7735b2c1578e5e9e0fd10f953615da541c0f469c693d0d61e7f22d358c7ac26`. The 149
count is higher than prior audited CASC-30 runs, but the dirty binary, smaller
memory envelope, different host, and single replicate prevent attributing that
difference to a code or portfolio change. Full observations are in the
[October UEQ campaign report](reports/benchmarks/ueq-2026-10.md) and
[`results/README.md`](results/README.md).

### CASC-30 UEQ explicit-portfolio observation (2026-11-05, supplemental)

The complete 300-problem campaign
`campaign-casc-30-ueq-W8CASCHJ1-02-1_2_3_6_7_8_11_12_20261105` used portfolio
`[1,2,3,6,7,8,11,12]`, eight workers, `MRS_HARDWARE=casc`, disabled sharing,
`jobs=1`, and the official 240-second limit. It returned **142
`Unsatisfiable`**, 148 `Timeout`, and 10 `GaveUp`. The archived strict audit
certified **142/142 `VerifiedGood`**, with 0 `VerifiedBad`, `Unknown`, verifier
timeouts, or proof omissions; there were no process errors or resource-outs.

Against the November 3 shipped-`casc_ueq` observation, which had 144 strictly
certified UEQ refutations and was the latest available when this November 5
campaign was run, the sets have 132 solves in common, ten November 5-only and
twelve November 3-only. The 154-problem union is not a tested
portfolio. These were single runs from different dirty producer trees and
different hosts; the count difference is not a causal schedule comparison.
The November 5 host (`mtsdev02`) had eight physical cores and 95,979 MB RAM,
below the 128-GiB allowance (`effective_mem_mb=81582`), though no resource-out
was recorded. The November 3 report notes that byte identity between its
original host-side corpus and the local re-audit corpus was not independently
established; see that report before interpreting the set comparison.

A separate November 5 portfolio, `[1,2,5,6,7,8,11,12]`, strictly certified
148/300. It ran on an unpinned 16-physical-core host with 54,198 MB effective
memory and had 22 memory `ResourceOut`s. The two November 5 portfolios differ
by strategy 3 versus 5, but their producer binaries and audited corpus digests
differ; the result is not a controlled strategy comparison.

The **124/300** October 28 result is an older supplemental run on `mtsdev01`,
not the November 5 host and not the established comparison reference. The
repository retains October 7's **127/300** as that historical comparison
reference. November 3's 144/300 was the comparator used for this November 5
report; a later November 7–10 all-division run observed **146/300** strictly
certified UEQ results (see the [full campaign report](reports/benchmarks/cert-30-2026-11-07.md)).
That is a separate single-run observation, not a matched comparison. The **149/300** October
29 artifact is strictly verified but was run on an unpinned 16-physical-core
host with 25 memory resource-outs, so it remains non-canonical supplemental
evidence. The November 5 run is not a promotion result. See the [full
campaign report](reports/benchmarks/ueq-casc30-explicit-portfolio-2026-11-05.md)
for per-problem differences, hashes, and complete provenance.

### CASC-30 UEQ shipped-order run on 8-core host and strict re-audit (2026-11-23; supplemental)

The complete 300-problem campaign `~/campaign-casc-30-ueq-J1-02-20261123` evaluated
the shipped `casc_ueq` order (`[4,8,12,11,2,14,15,1]`) on `mtsdev02` (8 physical cores,
81,582 MB effective memory under `casc` mode) with eight workers, disabled sharing,
`jobs=1`, and the official 240-second limit. It returned **145 `Unsatisfiable`**,
10 `GaveUp`, and 145 `Timeout`, with **0 `ResourceOut`** and **0 `Error`** (all 300
rows exited cleanly with code 0).

The bundled strict audit verified 90 `VerifiedGood`, 0 `VerifiedBad`, and 55 `Unknown`.
All 55 `Unknown` outcomes were missing-`Axioms/` load errors caused by the campaign
environment setting `tptp_root` to `problems/casc-30` (which lacks the `Axioms/` tree).
A full-library strict replay with `TPTP=/home/hack/TPTP-v10.0.0` certified all 55 proofs
as `VerifiedGood` (55/55, 100.0%). The true verification count is **145 / 145 `VerifiedGood`
(100.0%)**, with **0 `Unknown`** and **0 `VerifiedBad`**.

Against the November 7 reference baseline (146 solves on `teenf9901`), 144 solves are
common (98.6% overlap). The three by-name flips were `LAT157-1` (Nov 7 timeout at 239.491 s,
solved here at 235.512 s), `LCL400-10` (Nov 7 solve at 109.782 s, timeout here at 235.757 s),
and `REL020-2` (Nov 7 solve at 181.195 s, timeout here at 237.414 s). Only `LAT157-1` was
near the Nov 7 deadline. The producer tree was
dirty at commit `f028182991b60e346d142606062833c94b5dd81c` (binary SHA-256
`7ab7987b14019a861f7be123af12fb6bed4fb7e090d570fb34f626e4386abfba`). This is an unpaired
name-level comparison between a 16-core baseline and this 8-core run; it does not
establish solve-set stability or isolate a hardware, source, or schedule effect. This run had
no memory aborts. See the
[November 23 UEQ report](reports/benchmarks/cert-30-ueq-2026-11-23.md).

### Fresh CASC-J13 FEQ standalone campaigns (2026-10-20 and 2026-10-21)

Two consecutive full 300-problem runs were evaluated on canonical 8-core hardware (`mtsdev03`):
- `~/crates/mrs-bench/results/campaign-casc-j13-03-feq-CASCHJ1-20261020` (Oct 20)
  returned 68 refutations (`Theorem`), 193 `Timeout`, and 39 `GaveUp`.
  Strict audit certified **all 68 (`VerifiedGood`, 100.0%)**, with **0 `VerifiedBad`**,
  **0 `Unknown`**, 0 checker timeouts, and 0 omitted proofs.
- `~/crates/mrs-bench/results/campaign-casc-j13-03-feq-CASCHJ1-20261021` (Oct 21)
  returned 69 refutations (`Theorem`), 194 `Timeout`, and 37 `GaveUp`.
  Strict audit certified **68 `VerifiedGood` (98.6%)**, **0 `VerifiedBad`**,
  **0 `Unknown`**, 0 checker timeouts, and 1 `Proof Omitted` (`SWV406+1`, 83.4 MB proof).

Both standalone runs used canonical CASC constraints: eight workers, `MRS_HARDWARE=casc`,
`jobs=1`, and the official 180-second clock on the physical 8-core Xeon E5-2407 host `mtsdev03`.
Across both runs, 100% of emitted proofs certified strictly as `VerifiedGood`. All 68
`VerifiedGood` refutations from Oct 20 re-solved and re-certified on Oct 21, including
`MGT091+1` (89.96 s on Oct 20; 89.28 s on Oct 21) and `SET101+1` (0.44 s both runs).
The 69th solve on Oct 21, `SWV406+1` (162.75 s wall time), derived an 83.4 MB proof (319k nodes)
withheld under the 32 MB `--proof-bytes-limit`.

Hardware: `mtsdev03` (8 physical cores, 95,969 MB RAM, effective memory ceiling 81,897 MB).
Peak observed memory was 65,040 MB on Oct 20 (`CSR025+5`) and 64,650 MB on Oct 21 (`CSR036+5`).
Provenance: commit `a38c8bc8` (binary SHA-256 `f1c84643ab459fca2f4b29b8def0fbbd9418559b271eadb178aedcf6e5a65bc5`)
on Oct 20; commit `c45227ff` (binary SHA-256 `53e2c5a6071ddd912b65e497ca455effb5e39ea813085f25a3d4a0708560effc`)
on Oct 21. Full details are in the [CASC-J13 FEQ report](reports/benchmarks/feq-j13-2026-10.md)
and [`results/README.md`](results/README.md).

### Fresh CASC-J13 UEQ standalone campaigns (2026-10-20 and 2026-10-21)

Two consecutive full 400-problem runs were evaluated on canonical 8-core hardware (`mtsdev04`):
- `~/crates/mrs-bench/results/campaign-casc-j13-04-ueq-CASCHJ1-20261020` (Oct 20)
  returned 120 refutations (`Unsatisfiable`), 266 `Timeout`, and 14 `GaveUp`.
  Initial audit certified 112 `VerifiedGood`, 6 `VerifiedBad` (leaf equality orientation flips),
  and 2 `Unknown`. Following the kernel symmetry fix (`b1033d3`), post-hoc re-audit certified
  118 of 120 (0 `VerifiedBad`).
- `~/crates/mrs-bench/results/campaign-casc-j13-04-ueq-CASCHJ1-20261021` (Oct 21)
  returned 119 refutations (`Unsatisfiable`), 267 `Timeout`, and 14 `GaveUp`.
  Strict audit certified **117 `VerifiedGood` (98.32%)**, **0 `VerifiedBad` observed**,
  2 `Unknown`, 0 checker timeouts, and 0 omitted proofs.

Crucially, the Oct 21 campaign was executed with the `b1033d3` kernel fix integrated into the binary,
confirming natively in live production that all six previously rejected leaf symmetry problems
(`GRP178-1`, `GRP183-3`, `GRP186-1`, `REL026-3`, `REL041-2`, `REL045-2`) certify cleanly as
`VerifiedGood` with zero false rejections. Additionally, `REL027-3` solved in 84.78 s on Oct 21
(timed out on Oct 20) and certified as `VerifiedGood`, while `ALG240-1` and `NUN133-1` timed out
near the 180 s limit.

Across both runs, exactly the same two `Unknown` proofs (`RNG009-5` and `RNG009-7`) remain incomplete
at AC superposition rewrite replay.

Hardware: `mtsdev04` (8 physical cores, 95,969 MB RAM, effective memory ceiling 81,897 MB).
Peak observed memory was 57,732 MB (`ROB015-10`) in both campaigns. Provenance: commit `a38c8bc8`
(binary SHA-256 `c881d56f47b848d507017f4f3a4cb58fa24da0c4e3d8e267c45bc6c0d4e7ae94`) on Oct 20;
commit `c45227ff` (binary SHA-256 `088f4b1e613660d094e20185b0dd23e3ce73f70c7fdaee710b4e91cc6cf5da63`)
on Oct 21. Detailed telemetry and domain breakdown are in the
[CASC-J13 UEQ report](reports/benchmarks/ueq-j13-2026-10.md) and
[`results/README.md`](results/README.md).

### Supplemental CASC-J13 UEQ follow-up (2026-10-28)

`campaign-cascj13-ueq-W8C8J1-97-20261028` returned 121 raw refutations across
all 400 problems. Strict audit certified **120 `VerifiedGood`**, with
**0 `VerifiedBad`** and one `no_proof` (`REL045-2`). Do not count that raw
status as a certified solve. `MRS_WORKERS=8` was set; the prover's report of 16
physical cores describes the host, not 16 search workers. The run is
supplemental because it used `adaptive` rather than `casc` hardware mode, was a
single run, and records a dirty build; it does not change the baseline. Its
79,521 MB maximum is `VmPeak`, not resident memory; no RSS data was recorded.
See the [October 28 UEQ follow-up report](reports/benchmarks/ueq-follow-up-2026-10-28.md)
and [UI-12](policies/unresolved-issues.md).

### Supplemental combined CASC-J13 certification campaign (2026-10-28)

The separate 800-problem campaign
`~/crates/mrs-bench/results/cert-j13-20261028-093240` generated 232 raw
refutations: 74 FEQ, 39 FNE, and 119 UEQ. Its original strict audit recorded
189 `VerifiedGood`, 1 `VerifiedBad` (`GEO526+1`), 41 `no_proof`, and 1
`proof_omitted`. A strict re-audit at `31b81f3` moved `GEO526+1` to
`VerifiedGood` after the condensation-kernel correction, yielding **190
`VerifiedGood`, 0 `VerifiedBad`, 41 `no_proof`, and 1 `proof_omitted`**.
The 41 missing derivations are not certified; the large `SWV406+1` proof also
remains omitted. Do not treat the 232 raw SZS refutations as verified coverage.

This is not a replacement baseline. The producer metadata records a dirty
`df40f564` tree, and `run.log` explicitly warns that its binary was older than
the sources. It ran with eight requested workers on a 16-physical-core host;
`casc` did not pin the process to eight cores. Forty refutations had empty SZS
proof envelopes, consistent with the pre-`c619394` AC-citation serialization
failure, but the archived DAGs are unavailable and the individual causes are
not proven. `REL045-2` had a separate header-only proof-output failure tracked
in UI-12. Full provenance, the current re-audit, and targeted replay limits are
in the [campaign report](reports/benchmarks/cert-j13-2026-10-28.md); the
serialization evidence is tracked in [UI-11](policies/unresolved-issues.md).

### Canonical full CASC-J13 certification campaign (2026-10-30)

The full 800-problem campaign
`~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261030`
evaluated FEQ, FNE, and UEQ under canonical CASC constraints: eight workers,
`MRS_HARDWARE=casc`, `jobs=1`, and official 180-second limits on the dedicated
8-physical-core host `mtsdev02`. It generated **249 raw refutations**:
- **FEQ:** 70 / 300 `Theorem`
- **FNE:** 38 / 100 `Theorem`
- **UEQ:** 141 / 400 `Unsatisfiable`

Archived strict audit certified **248 `VerifiedGood`, 0 `VerifiedBad`, 1 `Unknown`,
0 `no_proof`, 0 `proof_omitted`**. All 70 FEQ and 38 FNE refutations certified
cleanly (100.0%). In UEQ, 140 of 141 certified strictly, representing an increase
of +27 certified problems over the October 16 combined baseline (113). The sole
initial `Unknown`, `LAT142-1` (node `c26184`), failed due to an incomplete AC
rewrite replay when an unbound pattern variable needed to absorb multiple target
operands. Extending `mrs-proof-kernel` to permit variable operand absorption under
AC certifies `LAT142-1`, achieving **249/249 strictly certified (100.0%)** on
re-audit with zero `VerifiedBad`.

Crucially, **`no_proof` is 0**: all 40 empty envelopes from the pre-`c619394`
October 28 run are resolved, and `REL045-2` derived a complete 25.8 KB proof that
certified strictly as `VerifiedGood` (confirming UI-12 under live campaign
conditions). Full details, per-division solve times, and memory envelopes are in
the [October 30 campaign report](reports/benchmarks/cert-j13-2026-10-30.md).

### Full CASC-J13 follow-up campaign (2026-11-03)

The full 800-problem campaign
`~/crates/mrs-bench/results/campaign-casc-j13-full-W8CASCHJ1-01-20261103`
generated **253 refutations**: **72/300 FEQ**, **38/100 FNE**, and **143/400
UEQ**. The archived strict audit certified **all 253 as `VerifiedGood`**, with
0 `VerifiedBad`, `Unknown`, verifier timeouts, proof omissions, or missing-proof
rows. All processes exited successfully; no `ResourceOut` was recorded.

Compared with the October 30 full campaign, the new run refuted four additional
problems (`GEO277+1`, `SWB073+1`, `KLE108-10`, `REL024-2`) and lost none of its
249 solved problems. The October 30 result is 249/249 only after its subsequent
strict re-audit; the original archived audit had 248 `VerifiedGood` and one
`Unknown` (`LAT142-1`). Thus the comparable strict delta is +4, not +5. This is
an observational comparison between different dirty producer builds, not a
paired or causal estimate.

The campaign used the `casc` profile, eight workers, sequential `jobs=1`, and
official 180-second CASC-J13 limits on the same eight-core host as October 30.
The host had 95,979 MB RAM; the run warned that this was below the profile's
128 GiB allowance and reported 81,582 MB effective memory. No resource-out was
recorded, but the memory difference is a comparability caveat. The full report,
including provenance, per-division timing/memory, and the status flips among
unsolved problems, is at
[`reports/benchmarks/cert-j13-2026-11-03.md`](reports/benchmarks/cert-j13-2026-11-03.md).

### Full CASC-J13 campaign on 16-core host and AVATAR strict audit (2026-11-23; supplemental)

The complete 800-problem campaign `~/campaign-casc-j13-full-J1-99-20261123` evaluated
all three divisions on `teenf9901` (16 physical cores, 128,019 MB RAM, 108,816 MB
effective memory under `casc` mode) with eight workers, disabled sharing, `jobs=1`, and
official 180-second limits (`--casc-times`). It generated **255 raw decisive answers**
(up +2 from 253 on Nov 3): **75/300 FEQ**, **36/100 FNE**, and **144/400 UEQ**, with
**0 `Error`** (all 800 rows exited cleanly with code 0).

The bundled strict audit verified **229 `VerifiedGood`**, **18 `Unknown`** (14 FEQ proofs
with unsupported interpreted formulas and 4 FNE proofs hitting arithmetic-evaluation resource
limits), **2 `Proof Omitted`**
(`SWV406+1` at 95.1 MB and `KRS261+1` at 67.2 MB, both exceeding the 32-MiB proof emission cap),
and **6 `VerifiedBad`** in FEQ. All 6 `VerifiedBad` rejections occurred on the strict AVATAR
validation check introduced in commit `4ee6d9e` (`avatar_split_clause reuses a SAT variable for
non-equivalent components`). After the equality-symmetry fix in commit `77abfb2`, targeted strict
replays of these 6 proofs returned **6/6 `VerifiedGood`**. The bundled audit remains unchanged;
combining its other classifications with the targeted replays yields **235 `VerifiedGood`**,
**18 `Unknown`**, **2 `Proof Omitted`**, and **0 `VerifiedBad`**. This is not a full-campaign
re-audit. In FEQ, the combined tally is **60 / 75 `VerifiedGood`** (with 0 `VerifiedBad`).
In UEQ, all **144 / 144 refutations verified strictly as `VerifiedGood` (100.0%)**, with 0
`Unknown` and 0 `VerifiedBad`.

The producer tree was dirty at commit `f028182991b60e346d142606062833c94b5dd81c`
(binary SHA-256 `fefeee2010972bafb8e939b56c58878c01990516a937d805d8a5323f97f909e7`).
This is a supplemental observation on a 16-physical-core host. See the [full CASC-J13 report](reports/benchmarks/cert-j13-full-2026-11-23.md).

### Active pre-phase UEQ observation (2026-12-09; supplemental)

The 400-problem campaign
`~/campaign-casc-j13-fne-prephase-lcl-ueq-route-active-J1-99-20261209` used the
local `mrs` adapter with `MRS_PREPHASE=1`, no explicit schedule, and active
per-problem routing. All 400 rows selected `ueq-completion` and reported the
strategy order `[4,8,12,11,2,14,15,1]`. It generated **149 `Unsatisfiable`** and
the bundled strict audit returned **149/149 `VerifiedGood`**, with 0 `VerifiedBad`,
0 `Unknown`, 0 verifier timeouts, and 0 proof omissions.

The run used the same `teenf9901` host and the same audited corpus digest as the
November 23 run, but different producer and audit binaries: the dirty producer
was `16e7e12c`, with binary SHA-256
`9dae6c84dc16c26c69ccf7268985cec5de00a50a92e20fac2ce62f142e511af8`.
The solve sets are not nested: 138 problems are common, 11 are December-only,
and 6 November-only, for +5 net. This is a descriptive high-water observation,
not a paired estimate of pre-phase or any single implementation change. See the
[active pre-phase UEQ report](reports/benchmarks/ueq-j13-prephase-active-2026-12-09.md).

### CASC-J13 UEQ duplicate-s8 paired screen (2026-12-17; rejected)

The two-pair campaign
`/home/hack/results/paired-ueq-dups8-20261217` compared the current
8-worker `ueq-completion` prefix with a candidate that duplicated s8 in the s2
slot. The baseline/candidate strict results were **141/133** in pair 1 and
**142/135** in pair 2, so the certified candidate deltas were **−8** and **−7**
(mean −7.5). Four candidate-only solves repeated, while twelve baseline solves
were lost in both pairs; eleven repeatedly lost lattice rows ended as candidate
`GaveUp` results. All 551 refutations emitted across the four arms were
`VerifiedGood`, with 0 `VerifiedBad`, 0 `Unknown`, and 0 proof omissions.

All four arms ran on `mtsdev04` with eight physical cores, no sharing, and the
official 180-second UEQ limit. The host had 81,573 MB effective memory against
the 128-GiB `casc` allowance. Both frozen binaries reported dirty commit
`30f498172a9b0be2444bf2a85f2a784e00f9ffa8`; exact source attribution is therefore
limited, although all rows record the intended strategy-vector difference. The
candidate is rejected: keep the existing s2 slot until a different cooperative
portfolio retains this lattice coverage in randomized pairs. See the
[duplicate-s8 paired report](reports/benchmarks/ueq-j13-dups8-paired-2026-12-17.md).

### CASC-J13 UEQ explicit-portfolio experiment (2026-11-04)

The complete 400-problem UEQ campaign
`~/campaign-casc-j13-ueq-W8CASCHJ1-04-1_2_3_5_7_8_12_15_20261104` tested the
explicit no-sharing portfolio `[1,2,3,5,7,8,12,15]` with eight workers and the
official 180-second limit. It produced 106 `Unsatisfiable` results, and the
strict audit certified all **106 as `VerifiedGood`**, with 0 `VerifiedBad`,
`Unknown`, verifier timeouts, or proof omissions. The other outcomes were 19
`GaveUp` and 275 `Timeout`; there were no process errors or resource-outs.

Against the November 3 full UEQ run (143 `VerifiedGood`), 101 certified
problems were common, five were unique to this run, and 42 November 3 solves
were not reproduced: a net difference of −37. This is a single exploratory
comparison, not a controlled or randomized schedule test, and it does not
support changing the shipped schedule. The producer tree was dirty; the run
used a different producer binary and host from November 3. The host reported
95,969 MB RAM and 81,573 MB effective memory against the 128 GiB `casc`
allowance. Full provenance, the strict-set comparison, and solve/memory
measurements are in the
[`UEQ explicit-portfolio report`](reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-04.md).

### CASC-J13 UEQ explicit-portfolio follow-up (2026-11-05, supplemental)

The complete 400-problem campaign
`~/campaign-casc-j13-ueq-W8CASCHJ1-01-1_2_5_7_8_12_14_15_20261105` used the
no-sharing portfolio `[1,2,5,7,8,12,14,15]`, eight workers, and the official
180-second CASC-J13 limit. It returned **119 `Unsatisfiable`**, 15 `GaveUp`, and
266 `Timeout`; the archived strict audit certified **all 119 refutations as
`VerifiedGood`**, with no `VerifiedBad`, `Unknown`, verifier timeouts, or proof
omissions. There were no process errors or resource-outs.

Against the November 3 full UEQ observation (143/400 under the shipped order),
116 certified solves are common, three are November 5-only, and 27 November
3-only; the observed net difference is −24. Against the November 4 explicit
portfolio `[1,2,3,5,7,8,12,15]` (106/400), 100 are common, 19 are November
5-only, and six November 4-only. These are single-run set comparisons, not
causal portfolio tests; the November 3 full-campaign observation remains the
latest full J13 result.

The producer tree was dirty at `c021be580651c0bbf1cefdf3c56f05081eb6610e`.
More importantly, `run.log` warns that the release binary was older than the
sources. The run used `mtsdev01` (eight reported physical cores, 96,350 MB RAM)
and reported 81,897 MB effective memory against the 131,072 MB CASC allowance.
No resource-out occurred, but the memory and stale-binary caveats preclude
treating this as a source-revision or schedule-promotion result. The full audit,
problem-set comparisons, hashes, and follow-up recommendation are in the
[`November 5 UEQ report`](reports/benchmarks/ueq-j13-explicit-portfolio-2026-11-05.md).

### CASC-J13 FNE explicit-portfolio experiments (2026-11-04)

The full 100-problem FNE run
`~/campaign-casc-j13-W8CASCHJ1-04-1_2_3_4_6_11_13_15_20261104` tested the
explicit no-sharing portfolio `[1,2,3,4,6,11,13,15]` with eight workers and the
official 180-second limit. It generated **37 theorems**, all **37 `VerifiedGood`**,
with 0 `VerifiedBad`, `Unknown`, verifier timeouts, or proof omissions. Three
other rows (`NLP260+1`, `NLP261+1`, `NLP262+1`) ended in exit-137 `SIGKILL`
errors. The archived run records the cause as unconfirmed; do not label them
OOMs without host/cgroup evidence.

The November 3 full `casc_fne` campaign had 38/100 `VerifiedGood`: this run
missed `CSR116+19` and added no solve against it. The October 22 candidate
portfolio had 39 `VerifiedGood` plus one proof omission; 34 certified problems
are common with this run. These are single-run comparisons across dirty builds
and different hosts, not evidence to change the shipped schedule. `KRS261+1`,
whose 55.6 MB proof was omitted in the October 22 run, emitted a 10.17 MB proof
here and certified `VerifiedGood`.

The producer used commit `c021be5` with a dirty tree on `mtsdev04`; the host
reported 95,969 MB RAM and 81,573 MB effective memory against the 128 GiB `casc`
allowance. Peak RSS on the three `SIGKILL` rows was 59.5–60.8 GB. Those values
and the prior run's different outcomes do not establish the kill cause. Full
provenance, exact per-problem flips, and the portfolio comparison are in the
[`FNE explicit-portfolio report`](reports/benchmarks/fne-j13-explicit-portfolio-2026-11-04.md).

A second full FNE run on the same date used the explicit no-sharing portfolio
`[1,2,3,4,11,12,13,15]` on `mtsdev02`. It also produced 37 theorems, all 37
strictly `VerifiedGood`, with no process errors; its theorem set is exactly the
same as the `[1,2,3,4,6,11,13,15]` run above. Against the November 3 full FNE
run, it again misses only `CSR116+19` and adds no solve. The run used the same
producer-binary SHA-256 as November 3, but `run.log` warns that this binary was
older than its sources; treat this as an observation about the binary digest,
not a clean build of commit `c021be5`. The two November 4 portfolio runs differ
in host and binary, and their matching solve set does not isolate a strategy
effect. See the [second explicit-portfolio report](reports/benchmarks/fne-j13-explicit-portfolio-s12-2026-11-04.md).

### CASC-J13 FEQ explicit-portfolio observation (2026-11-05, supplemental)

The complete 300-row FEQ campaign
`~/campaign-casc-j13-feq-W8CASCHJ1-04-1_2_3_4_6_8_12_13_20261105` used the
explicit portfolio `[1,2,3,4,6,8,12,13]`, eight workers, disabled sharing,
`jobs=1`, and the official 180-second CASC-J13 limit. It generated **69
theorems**, all **69 `VerifiedGood`**. The other outcomes were 160 `Timeout`,
68 `GaveUp`, and three `Error`; the strict audit reports 0 `VerifiedBad`,
`Unknown`, verifier timeouts, or proof omissions.

The three errors (`CSR036+5`, `SWX209+1`, `SWX211+1`) were exit-137 / signal-9
`SIGKILL`s with cause unconfirmed. The host had 95,969 MB RAM and reported
81,573 MB effective memory against the 128-GiB `casc` allowance. The campaign
does not contain kernel or cgroup evidence proving these were OOM kills.

Against the November 3 full `casc_feq` observation (72/300), 68 solves are
common, this run adds `GEO494+1`, and four November 3 solves are not reproduced:
`GEO277+1`, `GEO526+1`, `GEO535+1`, and `SEV677+1`. Against the earlier 8-core
candidate portfolio `[12,11,10,6,8,1,4,13]` (69/300), 66 are common; this run
adds `SWW298+1`, `SWB073+1`, and `SET101+1`, while six earlier candidate solves
are absent. These are by-name comparisons between dirty builds on different
hosts, not a paired portfolio estimate. The count delta does not justify
changing the shipped schedule. See the [full FEQ report](reports/benchmarks/feq-j13-explicit-portfolio-2026-11-05.md)
for the full set lists, run identity, and timing/memory details.

### CASC-30 FNE explicit-portfolio swap experiment (2026-11-05)

Two complete 100-problem campaigns compared portfolios
`[1,2,3,4,8,12,14,15]` and `[1,2,3,4,11,12,14,15]`, swapping strategy 8 for
strategy 11 in the same slot. The first generated 39 theorems, all 39
`VerifiedGood`; the second generated 37, all 37 `VerifiedGood`. Both strict
audits reported 0 `VerifiedBad`, `Unknown`, verifier timeouts, or proof
omissions. Their solve sets have 36 problems in common: `LCL390+1`,
`MED007+1`, and `MED009+1` are first-run-only, while `KRS234+1` is
second-run-only. Their observed union of 40 names is not a measured result for
one portfolio.

The portfolios also had three `Timeout`→`GaveUp` status changes in the second
run (`LCL682+1.015`, `NUN057+1`, `SYN986+1.004`); the archived telemetry does
not establish their cause. Both runs had exit-137 / signal-9 `SIGKILL` errors on
`NLP260+1`, `NLP261+1`, and `NLP262+1`, with cause unconfirmed. The hosts
reported 95,969 MB RAM and 81,573 MB effective memory against the 131,072 MB
nominal `casc` allowance. Do not label the signals as confirmed OOMs.

This is not a controlled strategy-only result: the runs were on `mtsdev03` and
`mtsdev04`, both producer trees were dirty, and the binary hashes differ despite
the common source commit. The per-problem telemetry is aggregate and does not
identify the worker that found each proof. Treat the observed +2 theorem count
for the strategy-8 portfolio and the solve-set flips as candidate-generation
evidence only; do not promote or infer that including both s8 and s11 would
retain the 40-problem union. Repeat with randomized paired campaigns on the
same host and binary, then check selected portfolios on held-out problems or
families. See the [full comparison report](reports/benchmarks/fne-casc30-portfolio-s8-vs-s11-2026-11-05.md)
and [methodology §8.5](policies/methodology.md#85-experimental-design-and-evidence-strength).

### CASC-30 FNE campaign on 8-core host and strict re-audit (2026-11-23; supplemental)

The archive `~/campaign-casc-30-fne-J1-03-20261123` evaluated all 100 CASC-30 FNE
problems under the official 240-second limit with `mrs-starexec`, eight workers,
`MRS_HARDWARE=casc`, disabled sharing, and `jobs=1` on `mtsdev03` (8 physical cores,
81,573 MB effective memory). It reported **41 `Theorem`**, **11 `GaveUp`**, **45 `Timeout`**,
and **3 `Error`** (cause-unconfirmed exit-137 / signal-9 `SIGKILL` on `NLP260+1`, `NLP261+1`, and `NLP262+1`
during prepare stage at ~42 GB RSS). All 41 solves are an exact subset of the 46 solves
from the November 6 `teenf9901` baseline. The 5 November 6-only problems were `CSR115+31`,
`CSR115+6`, `CSR115+91`, `CSR116+39`, and `CSR116+6`; their baseline wall times ranged from
1.110 s to 225.516 s, so not all were near the deadline. They were not reproduced on `mtsdev03`.
This is an unpaired comparison across hosts and dirty builds and does not isolate the cause.

The bundled strict audit verified 15 `VerifiedGood`, 0 `VerifiedBad`, and 26 `Unknown`.
All 26 `Unknown` results were missing-`Axioms/` load errors caused by the campaign environment
setting `tptp_root` to `problems/casc-30` (which lacks the `Axioms/` tree). A full-library
strict replay with `TPTP=/home/hack/TPTP-v10.0.0` certified 25 of those 26 as `VerifiedGood`
(with `MED007+1` verifying 106,103 proof nodes in 38.4 s), leaving only `CSR115+98` as
`Unknown` on an arithmetic evaluation resource limit. The true verification count is
**40 / 41 `VerifiedGood` (97.6%)**, **1 `Unknown`**, and **0 `VerifiedBad`**.

The producer tree was dirty at commit `cef44237029c7ffe436b640553627c882c000bca`
(binary SHA-256 `b9d895a2bd82b3ce95d79e16b910fe65d108ca26746d9c146ebb74c539986772`).
This is a supplemental observation on 8-core hardware. The cross-host solve-set difference is
unpaired and does not isolate its cause or establish a schedule effect. See the [full FNE report](reports/benchmarks/cert-30-fne-2026-11-23.md).

### CASC-30 FNE active pre-phase routing pair (2026-12-09–10; supplemental)

Two sequential campaigns on `mtsdev02` used `--systems mrs`, active
`MRS_PREPHASE=1`, eight workers, and the official 240-second limit. The first
dirty build (`16e7e12c`) returned **42 `Theorem`**, all strictly `VerifiedGood`.
The second dirty build (`1aaa8e81`, including the FNE routing guard in
`e867022`) returned **46 `Theorem`**, again **46/46 `VerifiedGood`**, with 0
`VerifiedBad`, `Unknown`, proof omission, or process error.

The 42 first-run solves were all reproduced. Four prior timeouts converted:
`CSR060+2`, `CSR115+6`, `CSR115+31`, and `CSR115+98`. All four moved from the
generic `forward-chaining` route to `fne-resolution`; the compact-CD route and
its eight solved cases were unchanged. Both audits used the same corpus digest
and checker binaries. This is one same-host sequential source/build comparison,
not the required randomized two-pair replication, and the producer trees were
dirty. See the [active pre-phase comparison](reports/benchmarks/fne-casc30-prephase-active-2026-12-10.md).
Follow-up (2026-12-16): targeted paired routing subsequently gained
`LCL368+2` in both pairs (+1, +1 on 6 problems, no losses), but the held-out
compact check showed no flips in its completed pair (pair 2 incomplete) and
no generalization; promotion remains blocked. See the
[paired A/B summary](reports/benchmarks/paired-ab-summary-2026-12-16.md).

### CASC-30 EPU explicit-portfolio screen (2026-11-05, supplemental)

The 100-row run
`campaign-casc-30-epu-W8CASCHJ2-99-1_2_3_4_5_6_7_8_20261105` used the explicit
portfolio `[1,2,3,4,5,6,7,8]`, eight workers, `MRS_HARDWARE=casc`, disabled
sharing, the official 120-second limit, and `jobs=2`. It returned **12
`Unsatisfiable`**, 27 `GaveUp`, and 61 `Timeout`. A separate post-hoc strict
replay of the archived raw outputs found **12/12 `VerifiedGood`**, 0
`VerifiedBad`, and no verifier `Unknown`, timeouts, or omitted proofs; the 88
non-refutations were `N/A: Incomplete`.

Compared with the Nov 3 full EPU result (11/100, all `VerifiedGood`), ten solves
are common: Nov 5 adds `PUZ037-2` and `PUZ037-3`, and does not reproduce
`HWV107-1`. The two audited sets therefore have a 13-problem union, not a
13/100 result. This is a supplemental single-run portfolio observation, not a
controlled gain or a replacement for the 11/100 reference result.

The campaign's `certification/` directory is empty, so this audit was not
bundled as a row-level `certification/audit.csv`. Provenance is a dirty tree at
commit `c021be580651c0bbf1cefdf3c56f05081eb6610e`, binary SHA-256
`efb06b302c61a7127d6560dc5d6522549b35753ba3ece40c160acf63872180ff`, Rust
1.99.1, on `teenf9901` (Xeon Silver 4108, 16 physical / 32 logical CPUs). Two
8-worker jobs ran concurrently; per-run logs report 108,816 MB effective memory
on a 128,019 MB host against the 131,072 MB `casc` allowance. These host,
concurrency, portfolio, and dirty-build differences preclude attributing the
solve-set flips to a strategy. Do not promote the candidate without at least
two randomized paired blocks, strict audits, and a held-out check. See the
[EPU report](reports/benchmarks/epu-2026-09.md#2026-11-05-explicit-portfolio-screen-supplemental)
for the solve times, EPR fallbacks, and audit details.

### CASC-30 EPU explicit-portfolio screen (2026-11-06, supplemental)

The archive
`campaign-casc-30-epu-W8CASCHJ1-04-1_6_5_11_4_2_3_7_20261106` completed all
100 EPU rows with portfolio `[1,6,5,11,4,2,3,7]`, eight workers,
`MRS_HARDWARE=casc`, sharing disabled, `jobs=1`, and the official 120-second
limit. It reported **13 `Unsatisfiable`**, 27 `GaveUp`, and 60 `Timeout`; its
bundled strict audit verified **13/13** proofs, with 0 `VerifiedBad`, `Unknown`,
verifier timeouts, or omitted proofs. There were no `Error` rows. The 13
certified problem names are recorded in the [EPU report](reports/benchmarks/epu-2026-09.md#2026-11-06-explicit-portfolio-screen-supplemental).

The producer was a dirty `main` tree at
`c021be580651c0bbf1cefdf3c56f05081eb6610e`, binary SHA-256
`5b5637d8c0d77f3feb9be5f61dab5b583f822038679425ddf8c70c70300fd3e9`, on
`mtsdev04` (Xeon E5-2407, 8 physical cores, 95,969 MB RAM). The hardware lines
report 81,573 MB effective memory against the 131,072 MB `casc` allowance, with
`mem_unrepresentable=1`. The archived audit records corpus SHA-256
`bb153a22fd4e330e035386104d3cecfea03d998e224282795f83ef51233b6f16`.

A second complete Nov 6 EPU archive,
`campaign-casc-30-epu-W8CASCHJ1-97-1_6_14_5_11_4_2_3_20261106`, used
`[1,6,14,5,11,4,2,3]` and returned 12 `Unsatisfiable`, 27 `GaveUp`, and 61
`Timeout`; its bundled strict audit verified all 12 proofs. By problem name,
those 12 are common with the 13-result run and `HWV107-1` is candidate-only.
The 12-name set also matches the Nov 5 `[1,2,3,4,5,6,7,8]` result by name.
Because this archive's corpus digest matches Nov 3, its set comparison with that
reference is on the same recorded input/include tree: 10 solves are common,
`PUZ037-2` and `PUZ037-3` are Nov 6-only, and `HWV107-1` is Nov 3-only.
This is **not a matched portfolio comparison**: the second audit records corpus
SHA-256 `9a9cabd1a059f737c56353e01f7008597b96de7a312d0fb69559d8e15d77570a`,
which matches the Nov 3 full-campaign audit, while the 13-result archive records
a different complete input/include tree. The producer binaries also differ
(`6f771df032287a9ab022904356ac35b11c4eb1da4668d0008b720180478d65b7` versus
`5b5637d8c0d77f3feb9be5f61dab5b583f822038679425ddf8c70c70300fd3e9`), both
trees are dirty, and the second host (`tlpnf9701`) reports 16 physical / 32
logical CPUs, 63,763 MB RAM, and 54,198 MB effective memory. The audit
identities also record different verifier binaries.

Both Nov 6 results are supplemental observations, not evidence that changing a
strategy caused a coverage gain. The 13/100 run is on a different audited corpus;
the 12/100 run matches Nov 3's recorded corpus but is still a single run from a
dirty producer tree on a 16-physical-core host below the 128-GiB memory
allowance. Neither replaces the 11/100 reference. Before changing `casc_epu`,
reconcile the candidate corpus and use randomized paired blocks on a clean,
common binary and canonical 8-core host, with `jobs=1`, strict audits, and a
held-out check. See the
[EPU report](reports/benchmarks/epu-2026-09.md#2026-11-06-explicit-portfolio-screen-supplemental)
for telemetry and the detailed set comparison.

### CASC-30 EPU auto-routed campaign (2026-11-19, supplemental)

The archive `~/campaign-casc-30-epu-J1-02-20261119` completed all 100 CASC-30
EPU rows under the official 120-second CASC limit with `mrs_schedule=auto`, eight
workers, `MRS_HARDWARE=casc`, disabled sharing, and `jobs=1`. It returned
**17 `Unsatisfiable`**, 24 `GaveUp`, and 59 `Timeout` (all 17 raw answers had
`verdict=ok`). The original bundled strict audit verified **15 `VerifiedGood`**
and 2 input-size `Unknown` (no `VerifiedBad`, verifier timeouts, or omitted
proofs). Both `Unknown` rows (`HWV092-1` [82.3 MiB] and `HWV094-1` [41.1 MiB])
hit the audit tool's 32-MiB source file ceiling. Following removal of that ceiling,
a targeted strict replay of all 17 archived proofs using the uncapped loader certified
**17/17 `VerifiedGood`**, with 0 `VerifiedBad`, 0 `Unknown`, and 0 verifier timeouts.

Content-based auto-routing partitioned the division into:
- 6 problems routed to `casc_fne` (`LAT260-2`, `LAT261-2`, `LAT264-2`, `LAT265-2`,
  `PUZ008-2`, `SET856-2`), all solved in < 0.1 s;
- 94 problems routed to `casc_epr`, solving 11 problems: 6 through direct EPR
  grounding/SAT refutation (`HWV078-1` via `derivation_loop`, `MSC024-1` via
  `lrat_lift`, and `HWV089-1`, `HWV090-1`, `HWV092-1`, `HWV094-1` via `bfs_lift`)
  and 5 through the superposition portfolio after grounding/InstGen fallback
  (`HWV107-1`, `PUZ036-1.005`, `PUZ037-2`, `PUZ037-3`, `SYN837-1`).

By problem name, this run reproduces all 13 certified names from the Nov 6
`[1,6,5,11,4,2,3,7]` candidate (both share audit corpus SHA-256
`bb153a22fd4e330e035386104d3cecfea03d998e224282795f83ef51233b6f16`) and adds
`HWV089-1`, `HWV090-1`, `HWV092-1`, and `HWV094-1`. Compared with the Nov 7
complete all-division reference (11/100 certified, corpus `9a9cabd1…77570a`), it
shares 10 solves, omits no grounding solves, and adds 7 names.

This remains a supplemental observation, not a canonical score or promotion evidence:
the producer tree was dirty at commit `b005b3568ae12385247b105c0b3f9faf9e09ea43`
(binary SHA-256 `b47951323a1d2f7c37a6679fd1cf4201547730ccf2cbd1af604522e6fa5071bc`),
the host `mtsdev02` had 81,582 MB effective memory against the 128-GiB allowance,
it used automatic schedule routing rather than an explicit `casc_epu` portfolio,
and the audit corpus differs from the Nov 7 reference. See the
[CASC-30 EPU campaign report](reports/benchmarks/cert-30-epu-2026-11-19.md) and
the [EPU report](reports/benchmarks/epu-2026-09.md#2026-11-19-auto-routed-run-supplemental).

### CASC-30 EPU replicate campaign (2026-11-23, supplemental)

The replicate archive `~/campaign-casc-30-epu-J1-02-20261123` completed all 100
CASC-30 EPU rows on `mtsdev02` with `mrs_schedule=auto`, eight workers,
`MRS_HARDWARE=casc`, disabled sharing, `jobs=1`, and the official 120-second
limit. It generated **17 `Unsatisfiable`**, 25 `GaveUp`, and 58 `Timeout` (all
17 raw answers had `verdict=ok`). The solve set is **100% identical** to the
Nov 19 campaign (`HWV078-1`, `HWV089-1`, `HWV090-1`, `HWV092-1`, `HWV094-1`,
`HWV107-1`, `LAT260-2`, `LAT261-2`, `LAT264-2`, `LAT265-2`, `MSC024-1`,
`PUZ008-2`, `PUZ036-1.005`, `PUZ037-2`, `PUZ037-3`, `SET856-2`, `SYN837-1`),
with aggregate solve time differing by 0.146 s (421.454 s vs. 421.308 s). Three
borderline problems flipped between `GaveUp` and `Timeout` (`HWV064-1` and
`MSC015-1.030` flipped to GaveUp; `SYO589-1` flipped to Timeout).

Because this run post-dates the verifier's uncapped source loader (`c6cb630`),
its bundled strict audit verified **17 / 17 refutations as `VerifiedGood` (100.0%)**
directly on the first pass, with **0 `Unknown`**, **0 `VerifiedBad`**, and 0 verifier
timeouts. `HWV092-1` and `HWV094-1` verified cleanly in 6.95 s and 3.52 s.

The producer was a dirty `main` tree at commit `f028182991b60e346d142606062833c94b5dd81c`
(binary SHA-256 `7ab7987b14019a861f7be123af12fb6bed4fb7e090d570fb34f626e4386abfba`),
and the host was `mtsdev02` (8 physical cores, 81,582 MB effective memory). The audit
corpus SHA-256 matches the Nov 19 and Nov 6 candidate audits (`bb153a22…b6f16`).
This confirms the reproducibility of the 17-problem EPU solve set on this host and
establishes direct bundled verification. See the [November 23 EPU report](reports/benchmarks/cert-30-epu-2026-11-23.md).

### CASC-30 EPS rerun with portfolio launch failures (2026-11-06; supplemental)

The archive `campaign-casc-30-eps-W8CASCHJ1-01-1_6_5_11_4_2_3_7_20261106`
completed all 100 rows: **44 `Satisfiable`, 56 `GaveUp`**. Its original strict
audit reports 40/44 certified models, 0 invalid, and 4 inconclusive checks.

This was not a portfolio measurement. The EPS wrapper reserves one of the eight
total workers for certification and starts the ordinary portfolio with seven,
but `MRS_PORTFOLIO` contained eight IDs. All 100 portfolio subprocesses exited
before search with the CLI's portfolio validation error; the recorded statuses
came from the certified track. The producer tree was dirty at `c021be5`, the
run log warns that its binary was stale, and the 96,350 MB host could not meet
the 128-GiB `casc` memory allowance.

A full current-kernel audit at `8d10380` accepted all 44 model files with no
invalid models when run against the local CASC-30 corpus. This is not an
identity-matched replacement for the archive's 40/44 count: the archive audit
records corpus SHA-256 `bb153a22…b6f16`, while the local follow-up used
`9a9cabd1…77570a`. Retain the archive's own audit result until its producer
corpus is available for a matching re-audit. This supplemental run neither
changes the EPS portfolio policy nor establishes a new baseline. See the
[EPS report](reports/benchmarks/eps-2026-09.md#casc-30-eps-run-with-portfolio-validation-failures-2026-11-06-supplemental).

#### Second 2026-11-06 run on `mtsdev02`

The archive `campaign-casc-30-eps-W8CASCHJ1-02-1_6_14_5_11_4_2_3_20261106`
also completed all 100 rows with **44 `Satisfiable` and 56 `GaveUp`**. Its
archived strict audit reports 40/44 certified models, 0 invalid, and the same
four inconclusive model-work-limit checks (`NLP115-1`, `NLP118-1`, `NLP120-1`,
`NLP123-1`). Its 44 `Satisfiable` problems are exactly the same set as the
first Nov 6 archive.

This is a second certifier-only observation, not a portfolio measurement. It
requested `MRS_PORTFOLIO=1,6,14,5,11,4,2,3` with `MRS_WORKERS=8`; the EPS wrapper
reserved one worker for the certifier and launched the portfolio with seven.
All 100 portfolio children exited before search because the eight IDs did not
match the seven portfolio workers. Thus the identical solve set does not show
anything about either requested portfolio. The existing 44/44 local-corpus
follow-up above audited the first archive's models only; it is not an
identity-matched re-audit of this archive, whose own recorded result remains
40/44.

The producer tree was dirty at `c021be580651c0bbf1cefdf3c56f05081eb6610e`,
the run log warns that the binary was stale, and the `mtsdev02` host (95,979 MB
RAM) reported 81,582 MB effective memory against the 114,688 MB portfolio
allowance. This and the first Nov 6 run are supplemental observations, not a
matched replication or a new EPS baseline. Commit `2532363` subsequently added
worker-count preflight checks to the campaign and invocation scripts, with a
regression test for this mismatch; that guard does not change the archived
results. See the [second-run details](reports/benchmarks/eps-2026-09.md#second-casc-30-eps-run-with-portfolio-validation-failures-2026-11-06-supplemental).

### CASC-30 EPS StarExec run without dedicated certifier worker (2026-11-23; supplemental)

The archive `~/campaign-casc-30-eps-J1-02-20261123` evaluated all 100 CASC-30 EPS
problems under `mrs_schedule=auto`, eight workers, `MRS_HARDWARE=casc`, disabled
sharing, `jobs=1`, and the official 120-second limit using the `mrs-starexec` adapter.
It reported **2 raw `Satisfiable` statuses**, **51 `GaveUp`**, and **47 `Timeout`**, with 0 `Error`
(all 100 problems exited with code 0).

Because `mrs-starexec` executes `starexec_run_default` (running `mrs --auto-schedule`)
directly, it does not employ the benchmark harness wrapper's (`invoke.sh`) multi-process
logic that reserves a dedicated worker for the certified finite-model track. The two raw
`Satisfiable` statuses (`PUZ028-3` in 0.124 s and `PUZ028-4` in 0.092 s) came from InstGen
ground saturation before the full given-clause loop. Neither emitted an SZS finite-model
certificate; stderr explicitly noted that each result earns no model credit. The bundled
strict audit reported 0 applicable refutations and 2 uncertified model outcomes (`N/A: Model`).

This run documents the StarExec entrypoint's behavior without concurrent certifier tracking:
2 raw `Satisfiable` statuses and 0 certified models. It adds no certified/model-credited EPS
answer and is not a portfolio-coverage experiment; it does not change the EPS policy in
`AGENTS.md` §11 to focus on the certified path and grounding tiers. The producer tree was dirty
at commit `f028182991b60e346d142606062833c94b5dd81c`
(binary SHA-256 `7ab7987b14019a861f7be123af12fb6bed4fb7e090d570fb34f626e4386abfba`) on `mtsdev02`
(8 physical cores, 81,582 MB effective memory). See the
[StarExec EPS report](reports/benchmarks/cert-30-eps-2026-11-23.md).

### CASC-J12 UEQ campaign (2026-11-17; exact strict re-audit 2026-11-19)

The UEQ-only run returned **147/300 raw `Unsatisfiable` answers**. Its archived
strict audit reports **97 `VerifiedGood`, 50 `Unknown`, and 0 `VerifiedBad`**.
All 50 `Unknown` results are missing-`Axioms/` include errors. At producer
commit `9c10581`, the audit child overrode the recorded
`TPTP=/DATA/ai/TPTP-v9.0.0` with the selected-problem directory, which has no
`Axioms/` tree. The saved audit predates commit `637f396` (19:47 vs. 17:54),
which removes that override; the archived audit was saved before that fix was
rerun.

A first local replay of those 50 proofs used a different `mrs-proover` binary
and TPTP v9.3.1: 49 returned `VerifiedGood`, while `LAT171-1` remained `Unknown`
on an incomplete AC-superposition replay. The kernel now has a regression-tested
associative fallback for that AC subset shape; a fresh local build verifies all
50 on TPTP v9.3.1. That replay was diagnostic. The fixed audit was subsequently
rerun on 2026-11-19 with the exact J12 problem corpus and TPTP v9.0.0; its
identity matches the archived `run.csv` and corpus digests. The exact strict
result is **147/147 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown`, and 0 verifier
timeouts**. This supersedes the archived 97/50 audit split for proof
certification, but it does not change the raw campaign result or make it a
canonical CASC score.

The producer tree was dirty. The run used eight workers on a 16-physical-core
host with 108,816 MB effective memory against the 131,072 MB allowance. It is a
single raw campaign observation, **not** a canonical CASC measurement, a
schedule comparison, or official score. The archived proofs are now all
strictly verified, but the producer tree was dirty and the host did not match
the canonical eight-physical-core/full-memory CASC machine. See the [full J12
UEQ report](reports/benchmarks/cert-j12-ueq-2026-11-17.md) for both audit
identities, archive hashes, run details, and the diagnostic replay command.

### Separate CASC-J12 UEQ campaign (2026-11-18)

The next-day, separate UEQ campaign returned **144/300 raw `Unsatisfiable`**
answers. Its bundled strict audit reports **144 `VerifiedGood`, 0
`VerifiedBad`, and 0 `Unknown`**. One additional row, `LAT183-10`, ended as
`ResourceOut` at the host's 54,198 MB effective-memory limit. `run.log` confirms
the official 180-second UEQ limit despite the metadata's 120-second default.

This is not a matched replication of the November 17 campaign: both used eight
workers and the same `casc_ueq` order with sharing disabled, but the producer
trees and hosts differ. The solve sets share 143 problems (four November 17-only
and one November 18-only); these single-run differences do not establish a
source or schedule effect. The November 18 host had 16 physical cores and
54,198 MB effective memory against the 131,072 MB allowance. Its strict audit
records TPTP v10.0.0, not the J12 v9.0.0 release used for the exact November 17
re-audit, and the TPTP library tree is not hash-bound. Treat this as a separate
strictly audited observation, not an official score or a replacement for the
November 17 result. See the [November 18 report](reports/benchmarks/cert-j12-ueq-2026-11-18.md)
for status changes, memory caveats, hashes, and full provenance.

### CASC-J12 FNE campaign (2026-11-17; fixed replay used TPTP v10.0.0)

The 75-row FNE campaign produced **46 raw `Theorem` answers**. Its original
strict audit reported 9 `VerifiedGood`, 37 `Unknown`, and 0 `VerifiedBad`; 36
Unknowns were missing-`Axioms/` include errors. At producer commit `9c10581`,
the audit child replaced the recorded TPTP root with the selected-problem
directory. Commit `637f396` removes that override.

A first fixed replay of the same `run.csv` and problem-corpus digests, using
local TPTP v10.0.0 and a newly built verifier, reported 40/46 `VerifiedGood`, 6
`Unknown`, and 0 `VerifiedBad`; `LCL660+1.005` remained Unknown on CNF definition
matching. Investigation found that the mode-major citation-order fold let a
smaller overlapping definition consume a block before the target's larger
definition reached its permutation fallback. A goal-rooted dependency fold
with bounded per-definition and citation-order fallbacks now certifies c162 and
retains the previously certified `LCL642+1.010` and `SYN938+1`. The final full
replay reports **41/46 `VerifiedGood`, 5 `Unknown`, and 0 `VerifiedBad`**; all
five remaining Unknowns are arithmetic evaluation resource limits. This is not
an exact J12 TPTP v9.0.0 audit: the local library tree used for replay is not
hash-bound by the audit identity. Do not treat 41/46 as a canonical J12 score.
The producer tree was dirty, and its 16-physical-core host reported 54,198 MB
effective memory against the 128 GiB allowance. See the [FNE
report](reports/benchmarks/cert-j12-fne-2026-11-17.md) for the c162 root cause,
fix details, final audit identity, and non-matched comparison caveat.

### Complete CASC-J12 campaign across FEQ, FNE, and UEQ (2026-11-18–19)

The archive `~/campaign-casc-j12-full-J1-01-20261118` completed all **800 scheduled
problems** across all three entered CASC-J12 divisions (FEQ: 425, FNE: 75, UEQ: 300)
under official 180-second budgets (`--casc-times`). The campaign ran sequentially
(`jobs=1`) on `mtsdev01` (8 physical cores, 96,350 MB RAM, 81,897 MB effective memory
under `casc` mode) over 94,202.8 seconds (~26.2 hours). It generated **302 raw decisive
answers**:
- **FEQ:** 116 `Theorem` (27.3%), 60 `GaveUp`, 249 `Timeout`, 0 `Error`
- **FNE:** 45 `Theorem` (60.0%), 11 `GaveUp`, 19 `Timeout`, 0 `Error`
- **UEQ:** 141 `Unsatisfiable` (47.0%), 11 `GaveUp`, 148 `Timeout`, 0 `Error`

The bundled strict audit verified **293 / 302 refutations as `VerifiedGood` (97.0%)**,
with **9 `Unknown`**, **0 `VerifiedBad`**, 0 verifier timeouts, and 0 omitted proofs.
By division:
- **FEQ:** 111 `VerifiedGood`, 5 `Unknown` (one arithmetic expression limit on `BIO005+1`,
  three proof-matching search limits on large derivations in `GEO271+1`, `GEO275+1`,
  `GEO343+1`, and one AC-normalization replay limit on `NUM842+2`), 0 `VerifiedBad`.
- **FNE:** 41 `VerifiedGood`, 4 `Unknown` (all four are arithmetic evaluation limits on
  `c0` in `CSR113+11`, `CSR113+5`, `CSR115+3`, and `CSR116+4`), 0 `VerifiedBad`.
- **UEQ:** 141 / 141 `VerifiedGood` (100.0%), 0 `Unknown`, 0 `VerifiedBad`.

Every process exited cleanly: 799 exited with code 0 and 1 exited with code 124 (prepare-stage
timeout on `fne/NLP260+1`). Unlike the Nov 17 FNE run on `tlpnf9701`, no problem was terminated
by SIGKILL.

This is the first complete multi-division CASC-J12 campaign in the repository and provides
the initial baseline for J12 FEQ. The host `mtsdev01` has the canonical 8 physical cores
(Intel Xeon E5-2407 @ 2.20 GHz), but its effective memory was 81,897 MB against the 128 GiB
allowance, and the producer tree was dirty at commit `d35fc0a521cc654023aff9085303831ce6c25a69`
(binary SHA-256 `e3399d1ab04df2469b300ca97feb5af28a6868313aac95cae3d229d172c6bf0c`). The audit
used TPTP v10.0.0; exact comparison against official CASC-J12 scores requires an exact v9.0.0
re-audit. See the [full CASC-J12 campaign report](reports/benchmarks/cert-j12-full-2026-11-18.md).

### Complete CASC-J12 replicate campaign across FEQ, FNE, and UEQ (2026-11-23–24)

The replicate archive `~/campaign-casc-j12-full-J1-01-20261123` evaluated all
**800 scheduled problems** across FEQ (425), FNE (75), and UEQ (300) on `mtsdev01`
(8 physical cores, 81,897 MB effective memory) under official 180-second budgets
(`--casc-times`). The campaign ran sequentially (`jobs=1`) over 94,212.4 seconds
(~26.2 hours). It generated **304 raw decisive answers** (up +2 from 302 on Nov 18):
- **FEQ:** 117 `Theorem` (27.5%), 57 `GaveUp`, 251 `Timeout`, 0 `Error`
- **FNE:** 45 `Theorem` (60.0%), 11 `GaveUp`, 19 `Timeout`, 0 `Error`
- **UEQ:** 142 `Unsatisfiable` (47.3%), 8 `GaveUp`, 150 `Timeout`, 0 `Error`

The bundled strict audit verified **292 `VerifiedGood`**, **9 `Unknown`**, and
**3 `VerifiedBad`** (all in FEQ: `GEO112+1`, `PUZ078+1`, `SWV459+1`). All three
rejections occurred on the strict AVATAR validation check introduced in commit
`4ee6d9e` (`avatar_split_clause reuses a SAT variable for non-equivalent components`).
Tracing identified this as a checker-side equality symmetry limitation: the producer's
component canonicalization normalizes equality orientation (`a = b` vs. `b = a`) before
deduplication, while the kernel's `condense_clause` at that revision used syntactic deduplication
only, resulting in unequal component literal counts for symmetric duplicate equalities.
In UEQ, all 142 refutations verified as `VerifiedGood` directly in the bundled audit
(100.0%). In FNE, 41/45 verified as `VerifiedGood`, with the same 4 arithmetic limits as Nov 18.

After the checker-side equality-symmetry fix in commit `77abfb2`, targeted strict replays
of the three archived FEQ proofs that the bundled audit had classified as `VerifiedBad`
(`GEO112+1`, `PUZ078+1`, and `SWV459+1`) returned `VerifiedGood` for all three. This is a
targeted replay, not a replacement full-campaign audit: the archived bundled audit remains
292 `VerifiedGood`, 9 `Unknown`, and 3 `VerifiedBad`. Combining those targeted results with
the unchanged classifications for the remaining proofs gives 295 `VerifiedGood`, 9
`Unknown`, and 0 `VerifiedBad` across the 304 proofs.

The producer tree was dirty at commit `f028182991b60e346d142606062833c94b5dd81c`
(binary SHA-256 `03970150ff14117e12ade8465cf121473803af176e8337a90941b2ce10a955e0`).
See the [CASC-J12 replicate report](reports/benchmarks/cert-j12-full-2026-11-23.md).

### CASC-30 complete all-division campaign (2026-11-07–10)

The archive `~/crates/mrs-bench/results/campaign-casc30-full-W8CASCHJ1-99-20261107`
contains rows for all **1,101 scheduled problems**, including all 101 ICU rows.
The post-hoc strict audit certifies **319 refutations + 43 EPS models = 362
results**, with **0 `VerifiedBad` proofs and 0 invalid models**. The division
counts are:

| Division | Rows / planned | Raw decisive results | Strict result |
|:---|---:|:---|:---|
| FNE | 100 / 100 | 46 `Theorem` | 46 `VerifiedGood` |
| FEQ | 400 / 400 | 114 `Theorem` | 112 `VerifiedGood`, 1 `Unknown`, 1 proof omitted |
| EPU | 100 / 100 | 11 `Unsatisfiable` | 11 `VerifiedGood` |
| EPS | 100 / 100 | 44 `Satisfiable` | 43 certified models, 1 inconclusive |
| UEQ | 300 / 300 | 146 `Unsatisfiable` | 146 `VerifiedGood` |
| ICU | 101 / 101 | 4 `Theorem` | 4 `VerifiedGood`; 1 search `Error` |
| **Total** | **1,101 / 1,101** | **365** (321 refutations + 44 models) | **362** (319 refutations + 43 models) |

The three non-certified raw answers are `FEQ/LCL894+1` (`Unknown` in bounded
AC-equivalence replay), `FEQ/GEO559+1` (proof withheld at 68.5 MB, above the
32-MiB emission limit), and `EPS/SYN720-1` (model check inconclusive because of
unresolved `%include` files). There are no strict verifier timeouts. The sole
search error is `ICU/CSI008+1`: exit-137 `SIGKILL` at 125,269 MB RSS, with cause
unconfirmed. Do not call this run's kill an OOM. The campaign continued and
recorded the remaining ICU rows.

The run used eight workers with `MRS_HARDWARE=casc`, automatic division
schedules, sharing disabled, and `jobs=1`. Although the producer metadata says
32 CPUs, the row's hardware telemetry reports 16 physical cores. The configured
131,072-MB memory allowance exceeded the host's 128,019 MB; effective memory was
108,816 MB. Thus this is a complete all-division archive, **not** a canonical
eight-physical-core CASC measurement or an official score. The producer commit
was `8d10380cc1938af85070b0f533e00a64dc0135e3`, with a dirty tree.

The strict audit was run after extraction against the local CASC-30 corpus with
`strict_time=240` and four audit jobs. Its local corpus digest is
`9a9cabd1a059f737c56353e01f7008597b96de7a312d0fb69559d8e15d77570a`; the
producer metadata points to an unavailable `/DATA/...` path and does not record
a corpus digest, so identity with the producer's exact corpus is not established.
The Nov 3 saved archive reports 350 strict results among 1,032 rows, but its
audit used a 120-second proof budget and the earlier EPS model-work ceiling. The
12-result difference is not a matched performance or certification gain. See
the [full campaign report](reports/benchmarks/cert-30-2026-11-07.md) for all
hashes, detailed outcome counts, artifact location, and the comparison caveats.

### CASC-30 all-division attempt interrupted during ICU (2026-11-03)

The archive
`~/crates/mrs-bench/results/campaign-casc30-full-W8CASCHJ1-01-20261103`
planned 1,101 jobs across all six divisions. Its `.jobs` manifest and run log
show that only **1,032 rows** completed: all 1,000 FNE/FEQ/EPU/EPS/UEQ jobs and
the first 32 of 101 ICU jobs. The last row is `CSI007+1`; the next manifest
entry is `CSI008+1`, followed by 68 more ICU jobs. Both this archive and the
October 30 attempt stopped at that same point. These are not full-division ICU
or full-CASC-30 campaign results.

The saved rows generated **357 raw solves** (313 refutations and 44 models). A
strict audit of those rows certifies **310 refutations + 40 EPS models = 350
strictly verified results**, with **0 `VerifiedBad`**. FEQ has 2 `Unknown` and 1
strict verifier timeout; 4 EPS model checks were inconclusive. The per-division
results are:

| Division | Saved rows / planned | Raw solves | Strict result |
|:---|---:|---:|:---|
| UEQ | 300 / 300 | 144 `Unsatisfiable` | 144 `VerifiedGood` |
| FNE | 100 / 100 | 44 `Theorem` | 44 `VerifiedGood` |
| FEQ | 400 / 400 | 112 `Theorem` | 109 `VerifiedGood`, 2 `Unknown`, 1 `Timeout` |
| EPU | 100 / 100 | 11 `Unsatisfiable` | 11 `VerifiedGood` |
| EPS | 100 / 100 | 44 `Satisfiable` | 40 certified models, 4 inconclusive |
| ICU | 32 / 101 | 2 `Theorem` | 2 `VerifiedGood`; 69 jobs missing |

The EPS model-checking outcomes above are from the recorded audit before the
2026-11-06 increase of the model-work ceiling to 10⁹. The four model files from
this Nov 3 archive have not been re-audited against an identity-matched copy of
its corpus; retain 40/44 for this archive's recorded audit. The separate Nov 6
follow-up above concerns another run archive and a local corpus with a different
digest, so it does not revise this table. See the [campaign report](reports/benchmarks/cert-30-2026-11-03.md)
and the [model-work policy update](reports/benchmarks/eps-2026-09.md).

Compared with a current-kernel re-audit of the October 30 saved proofs (308
refutations + 40 models), this run has three new certified problems
(`SWV459+1`, `LAT230-10`, `REL036-2`) and one prior certified problem not
reproduced (`LCL416-10`), for a net +2. This is a single archive comparison
between dirty producer builds, not a paired or causal result. The host reported
96,350 MB RAM and 81,897 MB effective memory against the 128-GiB CASC budget;
the recorded search time is 162,841.5 seconds. The certification artifacts and
provenance are in the [November 3 campaign report](reports/benchmarks/cert-30-2026-11-03.md).

The operator reports that the remote host rebooted during ICU. The local
artifacts identify the interruption point but cannot diagnose the reset; see
the [remote-host reboot investigation guide](guides/remote-only-work.md#investigating-a-campaign-host-reboot).

### CASC-30 all-division attempt interrupted during ICU (2026-10-30)

The archive
`~/crates/mrs-bench/results/campaign-casc30-full-W8CASCHJ1-01-20261030` has the
same completeness issue: 1,101 manifest jobs, 1,032 saved rows, and no results
for the 69 ICU jobs after `CSI007+1`. The previously used “full” label and
1,032-problem denominator were incorrect; the first five divisions completed,
but ICU did not. The settings for the recorded jobs were canonical CASC mode
(eight workers, `jobs=1`, official limits) on `mtsdev01`.

The saved archive generated 356 raw solves. The archived audit had 307
`VerifiedGood` refutations + 40 certified models; the current-kernel re-audit
certifies **308 refutations + 40 models (348 total)**, with **0 `VerifiedBad`**.
It resolves `KLE071+1` (node `c11506`), bringing FEQ to 108 `VerifiedGood`.
The recorded result details are in the [corrected October 30 report](reports/benchmarks/cert-30-2026-10-30.md).

### Cooperative FNE candidate portfolio campaigns (2026-10-21 and 2026-10-22)

The candidate 8-strategy FNE portfolio `MRS_PORTFOLIO=11,13,4,8,15,7,3,1` (derived
from full-time solo sweeps and greedy set cover to promote Strategy 13 and eliminate
redundant Strategies 10 and 12) was validated cooperatively with 8 workers and no
shared equality pool across three full-division campaigns:

1. **CASC-30 (`casc-30/coop-fne-candidate-20261021`)**:
   Evaluated on `teenf9901` at 240 s limit. Generated **45 refutations (`Theorem`)**,
   all **45 certified strictly as `VerifiedGood` (100.0%)**, with **0 `VerifiedBad`**
   and **0 `Unknown`**. Retains 100% of the 41 solves from the shipped baseline
   (`campaign-casc30-fne-W8CASCHJ1-99-20261019`) and adds **+4 newly solved theorems**
   unlocked by Strategy 13: `LCL370+2` (61.0 s), `LCL373+2` (66.6 s), `LCL390+2` (91.7 s),
   and `LCL403+2` (92.7 s).

2. **CASC-J13 on Canonical 8-Core Hardware (`casc-j13/coop-fne-candidate-03-20261022`)**:
   Evaluated on `mtsdev03` (8 physical cores, 96 GB RAM) at official 180 s limit.
   Generated **40 refutations (`Theorem`)**, up from 36 in the shipped baseline.
   Strict audit (with HEAD) certified **39 `VerifiedGood`**, **0 `VerifiedBad`**,
   **0 `Unknown`**, and **1 `Proof Omitted`** (`KRS261+1`, 55.6 MB proof exceeding 32 MB limit).
   Achieves +4 refutations / +3 verified over the shipped baseline (36).

3. **CASC-J13 Comparator (`casc-j13/coop-fne-candidate-20261021`)**:
   Evaluated on `tlpnf9701` at 180 s limit. Generated **38 refutations (`Theorem`)**,
   all **38 certified strictly as `VerifiedGood` (100.0%)**, with **0 `VerifiedBad`**
   and **0 `Unknown`**.

Across all three campaigns, 100% of emitted refutations passed strict kernel verification
without a single unsound inference. Full details are in the
[FNE candidate portfolio report](reports/benchmarks/fne-candidate-portfolio-2026-10.md) and
[`results/README.md`](results/README.md).

### Cooperative MultiQueue hybrid FNE campaigns (2026-10-22)

The hybrid portfolio `MRS_SCHEDULE=casc_fne_mq_hybrid` (`[11, 13, 4, 15]` base strategies
combined with `[mq_0, mq_1, mq_2, mq_5]` multi-queue archetypes) was evaluated with
8 workers and no shared equality pool across three full-division campaigns:

1. **CASC-30 (`cooperative-fne-mq-hybrid-no-sharing`)**:
   Evaluated on `teenf9901` at 240 s limit. Generated **45 refutations (`Theorem`)**.
   Strict audit (with HEAD) certified **42 `VerifiedGood` (93.3%)**, **0 `VerifiedBad`**,
   **2 `Unknown`** (`LCL642+1.015`, `LCL660+1.015` on factoring step limit), and
   **1 `Proof Omitted`** (`KRS261+1`, 62.8 MB proof exceeding 32 MB limit).

2. **CASC-J13 on Canonical 8-Core Hardware (`cooperative-fne-j13-04-mq-hybrid-no-sharing`)**:
   Evaluated on `mtsdev04` (8 physical cores, 96 GB RAM) at official 180 s limit.
   Generated **37 refutations (`Theorem`)**, all **37 certified strictly as `VerifiedGood` (100.0%)**,
   with **0 `VerifiedBad`** and **0 `Unknown`**.

3. **CASC-J13 on 32-Core Host (`cooperative-fne-j13-mq-hybrid-no-sharing`)**:
   Evaluated on `tlpnf9701` at 180 s limit. Generated **41 refutations (`Theorem`)**,
   all **41 certified strictly as `VerifiedGood` (100.0%)**, with **0 `VerifiedBad`**
   and **0 `Unknown`**.

Comparing against the pure base candidate portfolio on canonical 8-core hardware shows that
while MultiQueue selection scales well on uncongested 32-core systems, the pure base candidate
portfolio achieves higher certified solve counts on 8 cores (39 vs 37 on J13; 45 vs 42 on C30)
with cleaner kernel replay. Full details are in the
[FNE MultiQueue report](reports/benchmarks/fne-multiqueue-2026-10.md).

### Cooperative FEQ Candidate Portfolio Campaigns (2026-10-23 and 2026-10-24)

The FEQ candidate portfolio $\mathbf{P}_{\text{FEQ}} = [12, 11, 10, 6, 8, 1, 4, 13]$ (promotes $s12$ Horn heuristic anchor to worker 0, retains $s11/s10/s06/s08/s01$, retains $s04$ based on observed CASC-J13 coverage, and substitutes $s13$ for $s14$) was evaluated with 8 workers and no shared equality pool across four standalone full-division campaigns. The CASC-J13 runs used a historical 180 s limit, not the current canonical 240 s FEQ limit.

1. **CASC-30 on Canonical 8-Core Hardware (`cooperative-feq-equal-candidate-casc30`)**:
   Evaluated on `mtsdev01` (8 physical cores, 96 GB RAM) at the canonical 240 s limit. This run generated **111 refutations (`Theorem`)**, strictly certifying **106 `VerifiedGood` (97.25% of emitted)**, **0 `VerifiedBad`**, 2 `Unknown`, 1 verifier timeout (`ALG049+1` > 120 s), and 2 `Proof Omitted` (`SET017+1`, `SET072+1` > 32 MB). It observed zero regressions vs. the shipped 108 baseline; this is a single-run result, not a replicated comparison.

2. **CASC-30 on 32-Core Host (`cooperative-feq-equal-candidate-casc30-x`)**:
   Evaluated on `tlpnf9701` at 240 s limit. Generated **113 refutations (`Theorem`)**, strictly certifying **107 `VerifiedGood`**, **0 `VerifiedBad`**, 3 `Unknown`, 1 timeout (`ALG049+1`), and 2 `Proof Omitted`.

3. **CASC-J13 on Canonical 8-Core Hardware (`cooperative-feq-equal-candidate-casc-j13`)**:
   Evaluated on `mtsdev01` at a historical 180 s limit (supplemental; current canonical FEQ limit is 240 s). Generated **69 refutations (`Theorem`)**, with **69 of 69 `VerifiedGood` (100.0%)**, **0 `VerifiedBad`**, and 0 `Unknown`.

4. **CASC-J13 on 32-Core Host (`cooperative-feq-equal-candidate-casc-j13-x`)**:
   Evaluated on `tlpnf9701` at a historical 180 s limit (supplemental; current canonical FEQ limit is 240 s). Generated **72 refutations (`Theorem`)**, strictly certifying **71 `VerifiedGood` (100.0% of emitted)**, **0 `VerifiedBad`**, 0 `Unknown`, and 1 `Proof Omitted` (`SWV406+1` > 32 MB).

Across all 365 refutations evaluated across the four campaigns, **0 `VerifiedBad`** were detected. Full details are in the [FEQ candidate portfolio report](reports/benchmarks/feq-candidate-portfolio-2026-10.md).

### Later paired CASC-30 screen (2026-10-28–11-05)

The four single full-division campaign observations above are not paired
comparisons; their totals are not estimates of means or statistically
significant gains. A subsequent four-completed-pair CASC-30 screen is now
available; it observed FEQ certified deltas of **+2, +1, 0, +1** (mean +1,
range 0–2), with no FNE flips because both arms used the same FNE schedule.
This small, concentrated result is descriptive rather than a promotion or
optimality claim: the candidate was selected using CASC-30 data, the frozen
producer trees were dirty, and the host was below the configured memory
allowance. The planned fifth pair is incomplete. See the [paired FEQ/FNE
report](reports/benchmarks/paired-feq-fne-2026-10-28.md) for per-pair results,
strict-audit accounting, and provenance.

### LCL-202 condensed-detachment campaign (2026-11-27)

Evaluation of the weight-guided condensed detachment engine with generalized
implication syntax on the curated 202-problem LCL corpus (`lcl-202`, 111 FNE, 91 FEQ)
under CASC wall clocks (240 s) on `mtsdev01` (8 cores, Xeon E5-2407 @ 2.20 GHz,
96,350 MB RAM).

Archive: `campaign-lcl-202-condensed-detachment-searc-J1-01-20261127` (commit `bef271d`
on branch `feat/condensed-detachment-search`).

Strict post-hoc audit (`audit_casc_proofs`, `checks=[strict]`, `strict_time=240`,
TPTP v10.0.0 axioms) results:

| Division | Rows | Raw refutations | Strict result |
|:---|---:|:---|:---|
| FEQ | 91 / 91 | 25 (1 `Theorem`, 24 `Unsatisfiable`) | **25 `VerifiedGood`** (100.0%) |
| FNE | 111 / 111 | 65 (13 `Theorem`, 52 `Unsatisfiable`) | **59 `VerifiedGood`** (90.8%), 6 `Unknown` |
| **Total** | **202 / 202** | **90** | **84 `VerifiedGood`, 0 `VerifiedBad`, 6 `Unknown`** (93.3%) |

Against baseline `main` (`campaign-lcl-202-J1-01-20261126`), this run observed:
- **Two additional certified solves**: `LCL381-1` (`VerifiedGood`, 68 nodes, 1.71 s) and `LCL384-1` (`VerifiedGood`, 44 nodes, 1.12 s).
- A **424× wall-time difference** on retained solve `LCL097-1` (116.78 s and 21.6 GB RAM in the baseline; 0.275 s and 30 MB RAM in the candidate run).
- Zero `VerifiedBad` across all 202 problems. The 6 `Unknown` FNE rows are modal logic relational encodings (`LCL636`–`LCL686`).
See the [full campaign report](reports/benchmarks/lcl-202-condensed-detachment-2026-11-27.md).

This is a single exploratory comparison, not a controlled source effect: all three run
manifests record `git_dirty=true`, the old-prototype run used another host, and the new
engine host reported 81,897 MB effective memory against the 128-GiB allowance. The
pre-pass remains opt-in pending clean, paired measurements on its intended target corpus.

---

## 3. Robustness beyond the corpus

The corpus is 100 proofs, and a perfect score on it says little about the 100
that were not in it. Three mechanisms cover the difference:

| mechanism | where | what it pins |
|---|---|---|
| committed exploits | `evil-proofs/exploits/` (20 cases) | `mrs-proof-kernel/tests/evil_proofs.rs` |
| hand-written mutations | `crates/mrs-proof-kernel/tests/mutations.rs` | specific attacks: formula, sign, term, parents, rule, status, role, provenance, conclusion, root |
| systematic sweep | `crates/mrs-proover/tests/mutation_sweep.rs` | breadth over real `mrs` proofs |

`crates/mrs-bench/fuzz_proover.sh` extends this to proofs from external provers
by mining the rule frequency the verifier could not handle, which is how the
`skolemize` coverage work was found.

The ProoVer scoring asymmetry is the reason for the absolute bar: a valid proof
rejected costs 1, an evil proof accepted costs 10, so the only acceptable
failure mode is `Unknown`.

---

## 4. Proof size

Median 17 KB, p90 1.0 MB, max 170 MB over 215 archived refutations; three
proofs exceed the 10 MB output floor the CASC rules state. The tail is
AVATAR-dominated — about half those nodes are `avatar_split_clause`
certificates. `--proof-bytes-limit` (default 32 MiB) omits an over-budget proof
with a diagnostic instead of letting it be killed, and proof size is now in the
`% SZS detail` telemetry. The default has never been measured against the real
CASC allowance on the real hardware, and proof size depends on portfolio width
as well as on the problem: `MGT079+1`'s 8-worker proof was 38.6 MB in this run
and 21.2 MB in the 2026-09-30 FEQ campaign, while a fresh 2-worker run on the
same problem yields 2.8 MB. Full analysis and the reduction options:
`docs/PROOF_SIZE_BUDGET.md`; the outstanding measurement:
[`guides/remote-only-work.md`](guides/remote-only-work.md) R4.

---

## 5. Superseded claims

Corrected here so they are not read as current:

- **`campaign-feq-W8C16J2-20260930` produced no measurement.** Two `casc.sh`
  processes were launched concurrently — one `--edition casc-30`, one
  `--edition casc-j13` — into the same `--output` directory. They overwrote each
  other's `run.csv` (both truncate with `>`), `run_meta.*`, raw artifacts and
  archived proofs, so 256 of 600 rows collided and 78 of 144 refutations were
  never checked at all. `run_meta.txt` was won by the `casc-j13` process, so the
  audit resolved every row against the `casc-j13` corpus: the five
  `VerifiedBad` are `casc-30` leaves checked against `casc-j13` problems, and
  every leaf reproduces its own edition's text exactly. The campaign summary's
  `88.1 % certified` also divided by only the five statuses it knew about; over
  all refutations the figure was 41.0 %. Treat the directory as void and re-run
  FEQ as one edition per directory. Diagnostic: `casc.sh` does not refuse a
  non-empty `--output`, and `audit_casc_proofs::find_problem` ignores the
  per-row `edition` column. Both are unfixed. See
  [`guides/remote-only-work.md`](guides/remote-only-work.md).
- `docs/PROOVER_2026.md` claims `138/138` and `150/150`. Both figures are now
  reproduced on a 4-core box at 20 s per proof, but the earlier ones were
  measured on 8-core competition hardware; treat the hardware line in §1 as part
  of the number.
- `docs/AUTO_PROOF_REVIEW.md` names `PRV067+1` as the last 2-point gap. It is
  `VerifiedBad` at HEAD, and that document's `max_equivalence_steps` figure
  (200 000) is wrong: the default is 5 000.
- `docs/SOUNDNESS_STATUS.md` reports 834 verified of 3 180 over the whole TPTP
  FOF/UEQ set. That is a competition-mode audit of an older build; §2 above is
  the current strict-kernel measurement.
- `crates/mrs-bench/proover-corpus/Proover2026/metadata.toml` carries
  `expected_score = 148` from one historical 8-core run. Nothing asserts it:
  the values are hard-coded in `normalize_proover2026.rs` and written out, while
  `validate_proover2026` only checks counts and checksums, and
  `certification_gate.sh` recomputes the score from the manifest every time. So
  the field is documentation, not a gate — do not read a stale 148 as a
  regression, and do not treat a fresh run's number as a mismatch against it.
