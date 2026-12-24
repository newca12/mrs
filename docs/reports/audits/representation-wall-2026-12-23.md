# Verus proof-bridge representation wall — 2026-12-23

> **Study only.** This is a syntactic census and a set of static, relaxed-gate
> projections over archived proofs. It is not a Verus replay, a proof
> certification result, or evidence that any relaxed projection would certify.
> No production verification behavior or limit is changed by this study.

## Executive result

The V23 formal-shadow audit leaves **503 eligible proof rows at `unknown`**
after applying the documented strict-verdict eligibility convention. The
cohort contains 502 strict-kernel `VerifiedGood` results and one strict-kernel
`Unknown` result. A boundary-shape classifier finds at least one syntax-shape
failure in 458 rows; 45 are clean under that classifier. The
largest recurring representation dimension is function/predicate arity above
two, followed by the restricted FOF-clause and definition boundaries. But these
are not independent causes: all 273 rows with a definition-shape failure also
have a nondefinition shape failure, and 199 rows first fail while trying to
bind a proof leaf to clausified premise input.

The current host bridge and wire encode only nullary, unary, and binary
functions/predicates, restricted clause-shaped FOF proof formulas, and bounded
clauses/terms. This study quantifies the scale of those boundaries and the
input-volume they expose; it does **not** show that broadening them is sound,
easy, or sufficient to turn a row into a formal certificate. The formal theorem
continues to cover decoded IR only. TPTP parsing/lowering, definition handling,
and host-side witness discovery remain trusted boundaries (see
`formal/superposition-checker/ASSURANCE.md` and
`formal/superposition-checker/supported-rules.json`).

## Population and denominator

The source audit is `docs/results/verus-release-20261223-ranked-ac-variants/audit-v23.tsv`
(892 rows; SHA-256
`5f8284349212c7ffe423173caad6d959c5ba782fc95ebdca5e499b15a56949fd`). It
records 887 strict `VerifiedGood`, 5 strict `Unknown`, and a V23 formal split of
353 `certified_dag_ir`, 32 `rejected_ir`, and 507 `unknown`.

For this census, the 888-row eligibility convention removes the four strict
`Unknown` / formal-`unknown` rows `casc-30 feq LCL894+1` and `casc-j12 feq
GEO271+1`, `GEO275+1`, and `NUM842+2`. It retains the fifth strict-`Unknown`
row, `casc-30 fne LCL660+1.020`. The resulting 888 rows are 353 formally
certified, 32 formally rejected, and **503 formal-`unknown` census rows**. Thus
the census is not the entire 892-row audit and does not imply that all 503
census rows are strict-kernel verified.

| Cohort dimension | Rows |
|---|---:|
| CASC-30 / CASC-J12 / CASC-J13 | 183 / 174 / 146 |
| FEQ / FNE / UEQ / EPU / ICU | 234 / 93 / 157 / 13 / 6 |
| Strict `VerifiedGood` / strict `Unknown` within census | 502 / 1 |

These are archived 2026-12-11 campaign proof artifacts, not new solver runs,
competition scores, or a representative sample of every TPTP problem. Solver
coverage and strict proof validity remain separate from formal-shadow outcomes.

## Method and reproduction

The branch-only tool `crates/mrs-proover/examples/representation_census.rs`
loads the archived proof with `mrs_proover::load::load_with_problem`, follows
its `% Proof : Problems/<problem>.p` header to the sibling problem file, walks
proof/problem ASTs, applies a static first-failing-shape classifier, and
recomputes a limited clause/input-volume census. It does not invoke the Verus
runtime or certify any proof. `cohort.tsv` is reproduced from the V23 audit and
validated by `regenerate.sh`; that script also checks row-key equality,
definition/shape partitions, semantic-gate zeros, and cross-table accounting
before atomically regenerating the summary tables.

The recorded roots are the campaign proof trees (proofs and sibling
`Problems/` directories are both under each `mrs-starexec` root):

```sh
nix develop -c cargo build --release -p mrs-proover --example representation_census

TPTP=/home/hack/TPTP-v10.0.0 nix develop -c target/release/examples/representation_census \
  --cohort docs/results/representation-wall-20261223/cohort.tsv \
  --out docs/results/representation-wall-20261223 \
  --casc30-proofs /home/hack/campaign-casc-30-20261211/certification/proofs/mrs-starexec \
  --casc30-problems /home/hack/campaign-casc-30-20261211/certification/proofs/mrs-starexec \
  --casc-j12-proofs /home/hack/campaign-casc-j12-20261211/certification/proofs/mrs-starexec \
  --casc-j12-problems /home/hack/campaign-casc-j12-20261211/certification/proofs/mrs-starexec \
  --casc-j13-proofs /home/hack/campaign-casc-j13-20261211/certification/proofs/mrs-starexec \
  --casc-j13-problems /home/hack/campaign-casc-j13-20261211/certification/proofs/mrs-starexec

TMPDIR=/tmp/opencode bash docs/results/representation-wall-20261223/regenerate.sh
```

The committed `census.log` records the pinned TPTP root, source/binary/cohort
hashes, output hash, and run timing/progress. The loader searches relative to
the proof first, then the archive root, then the specified `TPTP` fallback for
problem/includes. The proof/problem corpora and TPTP tree are external local
inputs and are not recursively content-hashed by the census; pin the library
deliberately rather than silently substituting a different release. The V23
audit and generated measurements are hash-identified below.

The logged v10.0.0 census took 3m49.418s (2026-12-24 10:10:15–10:14:04 UTC). It
produced 503 census rows, 2,119 per-proof shape-category rows, and 4,021
definition-node rows. The derived files are in
`docs/results/representation-wall-20261223/`:

| File | Contents |
|---|---|
| `cohort.tsv` | Exact 503-row V23 selection, including strict verdict/detail |
| `census.tsv` | Per-proof AST, bridge-input, byte, and first-failure features |
| `node_shapes.tsv` | Formula-node counts by classifier category and proof |
| `definition_nodes.tsv` | One row per proof definition/introduced-definition node |
| `summary.tsv` | Validated aggregates and normalized first-failure counts |
| `histograms.tsv` | Proof/problem bytes, proof nodes, proxy, and input-size buckets |
| `feature_overlaps.tsv` | Mutually exclusive E/F/W/D row combinations and wire columns |
| `definition_nodes_summary.tsv` | Definition-node summaries by form/head/support category |
| `projections.tsv` | Static shape-screen relaxations; not replay outcomes |
| `regenerate.sh` | POSIX shell/awk table regeneration and consistency gates |
| `census.log` | Pinned replay timing/progress and source, binary, cohort, and output hashes |

## What the current representation supports

The host `Wire` encoder in `crates/mrs-proof-kernel/src/verus.rs` accepts terms
of arity at most two and predicates of arity at most two, clauses at most 64
literals, term depth below 64, substitutions at most 256 bindings, and at most
400,000 serialized integer tokens. It caps encoded bytes at 256 MiB and the
bridge DAG at 1,048,576 nodes. The strict TPTP loader also caps an input proof
file at 32 MiB. Corresponding wire bounds are recorded in
`supported-rules.json`. In the verified core,
`formal/superposition-checker/first_order_core.rs` uses fixed constructors
`Term::{Var, Const, App1, App2}` and `Atom::{Pred0, Pred1, Pred2, Eq}`. The
registered contract is for a bounded decoded-IR checker; it explicitly says
the complete wire decoder and TPTP bridge are not fully verified.

The adapter accepts CNF proof clauses and only restricted FOF proof clauses:
outer universal quantifiers, a disjunction of literals, supported polarity,
and equality, with bounded clause/depth. The problem side is different: the
host adapter can clausify FOF problem formulas and negate conjectures, but that
TPTP-to-clause path is still outside the formal theorem. General FOF proof
formula support is not implied by that problem-side lowering.

## Census findings

### 1. Arity is a large, concrete syntax mismatch

Among proof formulas in the 503-row set, **317,479 formula nodes** contain at
least one predicate of arity above two (276 rows); **98,996** contain a function
of arity above two (250 rows); 416 rows contain one or both. Maxima are
predicate arity 54 (`casc-30 epu PUZ037-2`) and function arity 140 (`casc-30
ueq TOP052-1`). These raw AST features include definitions and are not
occurrence counts of individual term constructors.

The shape classifier excludes definition-like nodes and records the first
shape category per formula node. In that nondefinition partition, predicate
arity accounts for 304,771 nodes in 275 rows and function arity for 83,075
nodes in 225 rows. Its row union is 415; it is deliberately not the same
quantity as raw AST feature incidence. The single raw-only proof row is
`casc-30 feq SWV199+1`; 25 raw function-arity rows are not counted as
nondefinition function-arity failures because of first-category/definition
classification. Do not add these classifier totals as independent rows.

The 127 rows whose audit first-failure text is “unsupported interpreted,
distinct-object, numeric or larger-arity term” all contain a raw proof
function of arity above two; none contains a proof-side defined/system/numeric/
distinct-object/distinct-predicate feature. This strongly identifies ordinary
n-ary function syntax as the common signature in that first-failure bucket,
but the detail string is a broad bridge error and the census is not a replay.

### 2. Restricted FOF and width/depth screens

The proof corpus has 2,285,710 formula nodes: 2,112,370 CNF and 173,340 FOF.
The classifier counts 1,736,318 CNF and 131,018 FOF nodes as shape-supported.
It marks 414,740 nondefinition nodes in 458 rows as failing; the remaining
definition failures add 3,634 nodes, giving 418,374 failing nodes overall.
There are 45 rows with no shape failure. The classifier’s nondefinition
first-category partition is:

| First shape category | Formula nodes | Rows with category |
|---|---:|---:|
| Predicate arity > 2 | 304,771 | 275 |
| Function arity > 2 | 83,075 | 225 |
| FOF connective outside restricted clause shape | 24,814 | 331 |
| Existential FOF quantifier | 529 | 238 |
| Quantifier in clause body | 1,020 | 253 |
| FOF depth > 64 | 21 | 11 |
| CNF/FOF clause width > 64 | 510 | 5 |

The node categories partition failing nodes, but rows overlap across
categories. The maximum observed proof clause width is 319 (`casc-30 icu
EEE001+1`); 3 rows first fail specifically at the clause-width gate. Maximum
term depth is only 20 (`casc-30 ueq LAT080-1`), while maximum FOF formula depth
is 894 (`casc-j12 fne CSR116+12`). The depth counts are maxima, not claims that
the full-depth formula can be lowered. The classifier rejects general FOF
connectives and quantifier placement outside its narrow clause grammar; it does
not estimate the cost or soundness of a verified clausifier.

For row-level overlap, the script defines E = nondefinition arity failure,
F = nondefinition FOF shape/depth failure, W = nondefinition width failure,
and D = any failing definition formula:

| Combination | Rows | Proof proxy > 400k | Bridge input empty |
|---|---:|---:|---:|
| none | 45 | 0 | 0 |
| E | 106 | 1 | 16 |
| ED | 20 | 0 | 3 |
| EF | 73 | 1 | 7 |
| EFD | 214 | 25 | 4 |
| EFWD | 2 | 0 | 0 |
| F | 5 | 0 | 0 |
| FD | 35 | 3 | 0 |
| FWD | 2 | 0 | 0 |
| W | 1 | 0 | 0 |

“Bridge input empty” is a separate measured problem-input property; it is not
equivalent to a proof-shape failure. The complete proxy columns and exact
definitions of E/F/W/D are in `feature_overlaps.tsv`.

### 3. Definitions: broad classifier failure, narrower observed first failure

There are 4,021 definition-role or introduced-definition proof nodes in 360
proofs; 4,020 are introduced definitions and one is not. The static classifier
marks 3,634 nodes in 273 rows as failing and 387 as shape-supported. The
definition-node breakdown is:

| Definition form | Nodes | Classifier-supported | Main classifier category |
|---|---:|---:|---|
| FOF iff predicate definition | 3,576 | 0 | 3,575 connective; 1 prefix-depth |
| CNF equality function definition | 444 | 387 | 57 function-arity failures; 387 supported CNF |
| Other FOF definition form | 1 | 0 | connective |

This is a known classifier limitation: the bridge has a dedicated fallback for
introduced predicate/Tseitin definitions, matching their declared predicate
against clauses in the supported problem input. A shape failure on an FOF iff
definition therefore does **not** mean that the bridge necessarily rejects
that definition. Across all definition nodes, 761 definition formulas declare
a symbol of arity above two (167 proofs); 2,809 nodes mention their declared
symbol in supported input clauses, 1,435 mention it in skipped clauses, and
zero declared symbols are found in the raw problem-symbol set. These mention
counts can overlap.

The audit’s first-failure bucket “unsupported definition form in Verus bridge”
contains 44 proofs / 464 definition nodes. All 464 are FOF iff predicate
definitions classified as `fof_connective`; 169 have declared arity above two,
295 mention supported input clauses, 302 mention skipped clauses, and none
mention raw problem symbols. Again, supported/skipped mentions overlap. All 44
proofs also have nondefinition shape failures, as do all 273 rows with any
definition-shape failure. Consequently, the definition-only projection adds
zero rows over the 45 shape-clean rows. Definition handling is a real adapter
boundary, but this dataset does not support treating predicate-definition
shape relaxation alone as a stand-alone coverage gain.

### 4. Problem-side clausification and proof-leaf transfer

The resolved problem ASTs contain 909,902 formulas (405,921 FOF and 503,981
CNF), including 908,113 premise formulas and 333 conjectures. The diagnostic
clausification of eligible FOF/CNF formulas produces 469,479 raw clauses;
404,611 pass the census’s arity screen and 64,868 are skipped. The skip
reasons are 43,768 predicate-arity and 34,038 function-arity clauses, with
12,938 counted in both reason sets. There are 38,546 formulas whose raw
clauses are all skipped and 131 that yield zero raw clauses. Of the 503,981
CNF premise formulas, 260,604 contribute supported clauses and 243,377 are
skipped.

The resulting measured bridge-input approximation is 665,215 clauses and
9,015,805 words over 473 rows; 30 rows have no input clauses. Three rows exceed
400,000 input words, with a maximum of 776,081 words (`casc-30 epu HWV107-1`).
These are static counts of the clause forms the host bridge can encode, not
exact wire requests after proof-DAG expansion.

There are 59,717 proof `file(...)` leaves, including 22,282 “special” leaves
(nondefinition conjecture or shape-unsupported file leaf) across 457 rows. All
special leaves match a problem formula name. Of these, 14,156 have at least one
supported raw clause (304 proofs); 8,126 have raw clauses but no supported raw
clause. In 199 proofs no special leaf has supported input clauses. This is useful
transfer evidence: some unsupported FOF leaves can bind through problem-side
clausification, while others have no supported clause to transfer.

The first-failure bucket “clausified premise has no clauses” is also 199 rows,
but it is not the same as the 30 rows with zero total bridge input: 188 of
those 199 have nonzero bridge input elsewhere in the problem and 11 have none.
First failure is a proof-path audit observation, not a count of all later
failing gates.

Problem-side semantic syntax occurs in nine rows, all in CASC-J13 FEQ:
`MGT077+1`, `MGT078+1`, `MGT079+1`, `MGT080+1`, `MGT082+1`, `MGT085+1`,
`MGT086+1`, `MGT088+1`, and `MGT090+1`. Each is recorded with `$defined` and
`$distinct` predicate features. These are problem-side observations, not
proof-side features. Each has 40–75 supported bridge-input clauses overall,
but its first failure is still “clausified premise has no clauses”; the
problem-level totals do not identify which matched premise caused that empty
input set. The projection table reports these rows separately and does not
silently count them as proof-side syntax relaxation.

### 5. Proof volume, wire proxy, and resource limits

The 503 proof files total 547,316,711 bytes (maximum 29,518,335 bytes,
`casc-30 feq SWV486+1`); 32 exceed 4 MiB, 8 exceed 16 MiB, and none exceeds
256 MiB. The linked problem sources total 78,476,320 bytes (maximum 5,706,937
bytes, `casc-j12 ueq CSR068-10`); 9 exceed 4 MiB and none exceeds 16 MiB.
Proofs contain 2,285,710 formula nodes total (maximum 120,550); 129 rows exceed
1,000 nodes and 46 exceed 10,000.

For scale screening only, `proof_wire_min_words_proxy` is computed as
supported-clause words plus four words per proof formula node. It totals
44,677,823 words, has maximum 2,954,217 (`casc-j12 feq SWV459+1`), and exceeds
400,000 in 30 rows. Adding measured problem bridge-input words puts 32 rows
over 400,000; two of those cross the threshold only after adding problem input.
This is **not** the exact wire token count or a reliable estimator of it:
unsupported proof nodes contribute no supported-clause words, and the proxy
does not account for each wire node’s actual indices, substitutions, or
certificate expansion. In particular, all three audit rows whose first
failure is the actual “wire token ceiling” have proxies of only about 97,000
words (`LAT097-1` in each edition). The proxy is not evidence that a row passes
or fails the real token, byte, node, or work ceiling.

The sample’s maximum term depth (20) is below the host/wire depth limit 64, and
the maximum proof node count (120,550) is below the nominal wire node cap of
1,048,576 when considered alone. This does not establish that the complete
expanded request is below the cap. The proof-byte maximum is below the loader’s
32 MiB input cap; the three actual wire-token failures demonstrate that source
bytes and this proxy cannot replace measuring the generated request.

## First-failure funnel

Normalized audit first-failure counts partition all 503 census rows. The order
is the first observed failure for each row; fixing one layer can reveal a later
failure, so these counts are not independent populations or expected gains.

| Rows | First failure |
|---:|---|
| 199 | Clausified premise has no clauses |
| 127 | Unsupported interpreted/distinct/numeric/larger-arity term |
| 47 | FOF proof formula is not a restricted clause |
| 44 | Unsupported definition form in Verus bridge |
| 17 | Substitution work ceiling |
| 16 | Predicate arity ceiling |
| 15 | No supported ordinary AC-superposition replay |
| 12 | No supported demodulation certificate |
| 5 | Conclusion requires unsupported or unverified transport |
| 4 | No supported AVATAR marker-erasure resolution chain |
| 4 | No supported AC-normalization rewrite chain |
| 3 | Wire token ceiling |
| 3 | Clause width ceiling |
| 2 | No supported superposition/paramodulation certificate |
| 1 | Verified checker returned `Unknown` |
| 1 | No supported subsumption-resolution certificate |
| 1 | No supported demodulation chain |
| 1 | No supported clause-factoring certificate |
| 1 | Duplicate formula name |

This funnel separates representation from inference discovery and transfer.
Even a representation-compatible proof can still fail at substitution work,
AC/superposition/demodulation discovery, AVATAR handling, output transport, or
formal checking. Conversely, an earlier first failure masks those later
requirements.

## Static projections — eligibility screens, not relaxed-gate results

`projections.tsv` holds the proof-side semantic/other-unsupported features at
zero and progressively treats selected shape categories as if they were
open. `eligible_rows` means only “passes this static screen”; it says nothing
about a changed implementation, generated wire request, verified rule, or
certification result. Problem-side semantic rows are reported as a separate
column and are not a proof-side gate in these projections.

| Static screen | Eligible | Change from current shape-clean 45 |
|---|---:|---:|
| Current classifier shape-clean | 45 | 0 |
| Predicate arity only relaxed | 57 | +12 |
| Function arity only relaxed | 139 | +94 |
| Both arity limits relaxed | 151 | +106 |
| FOF non-depth shape only relaxed | 50 | +5 |
| Clause width only relaxed | 46 | +1 |
| Both arities + FOF non-depth shape | 229 | +184 |
| Both arities + FOF shape + width | 230 | +185 |
| Both arities + FOF shape + width + definition shape | 492 | +447 |
| All listed syntactic screens, including FOF depth | 503 | +458 |

The final two rows are deliberately broad upper-bound screens, not plausible
near-term certification rates: 9 have problem-side semantic syntax; 29 of the
492 and 30 of the 503 have proof proxy above 400,000; and 31/32 respectively
exceed 400,000 after adding problem bridge words. The definition-shape jump
does not isolate definition support: those rows already combine arity and FOF
shape relaxations. The static screen that relaxes definition shape alone
remains at 45.

## Interpretation and study-only recommendation

1. **Treat n-ary first-order representation as the main syntactic research
   slice, not as an arity-guard edit.** The largest named term-failure bucket
   (127 rows) is uniformly associated with raw proof function arity above two,
   and arity relaxation is the biggest isolated static projection. The formal
   syntax currently has fixed unary/binary constructors. A sound extension
   would require coordinated representation, wire, decoder, work-meter,
   verification, mutation, and compatibility design; merely raising a host
   limit would not establish a theorem.
2. **Measure proof-leaf input transfer separately from proof syntax.** The
   199 no-clause first failures and the special-leaf census show that problem
   clausification and leaf-to-input binding account for a large, separate
   boundary. Preserve the distinction between raw clauses, supported clauses,
   total bridge input, and the exact matched premise used by the proof.
3. **Keep definition handling a dedicated case.** The classifier flags most
   FOF iff definitions, while the bridge has a special Tseitin-definition
   path. The observed 44 definition first failures are much narrower than the
   273 rows with any classifier definition failure, and none is definition-only
   under the classifier. A definition change should therefore be validated by
   bridge replay, not inferred from a shape projection.
4. **Instrument exact requests before changing resource ceilings.** Thirty
   rows exceed the study proxy and three actually hit the wire-token gate, but
   their proxy is far below the threshold. Record actual encoded tokens/bytes,
   expanded DAG nodes, and bounded-work exits in a future diagnostic run before
   proposing wire limit changes.
5. **Do not translate any projection into a solve or certification claim.**
   These are archived proofs from a fixed campaign, not an intervention or
   cooperative solver comparison. Keep strict proof counts, formal-shadow
   counts, solver outcomes, and static eligibility numbers as separate
   quantities.

This study measures implementation scope in affected rows, formula nodes,
clauses, words, bytes, and first-failure categories. It does not estimate
engineering person-time or predict certification gains.

## Evidence hashes

| Artifact | SHA-256 |
|---|---|
| V23 source audit `audit-v23.tsv` | `5f8284349212c7ffe423173caad6d959c5ba782fc95ebdca5e499b15a56949fd` |
| Census implementation | `18b597b23339d90b779a74dd40d3d00978fc4a641696930415d21721885d0839` |
| `cohort.tsv` | `f57ebd38940a95cf88f85d4f1fae1fb9900ad389149383cb1c70d1d0dc657e0b` |
| `census.tsv` | `d3226668576fc821a665a96b88745d96058a0e5b8953e7c4b834aa8cbb503012` |
| `node_shapes.tsv` | `28d15f203d0693a3f8e30a5589a2292a2d9b6337ba2dc8b6ea11029a789cb493` |
| `definition_nodes.tsv` | `89fbcdfb114e7698d34233e0c0e4792db1fe645dbb0f75ca3c4de2b443a463f3` |
| `regenerate.sh` | `ab4ab22245d81570765cca26a37cb5b86a52266ba69d7cfec26ff2448a00fd57` |

After regeneration, hash-compare the TSV artifacts with
`sha256sum docs/results/representation-wall-20261223/*.tsv`.
