# Formal shadow baseline over the December 11 campaigns (2026-12-17)

Step 0 of the proved-and-competitive strict-checker plan: replay every
retained refutation proof from the 2026-12-11 CASC campaigns through
`mrs-proover --verus-shadow` and record, per proof, the strict-kernel
verdict, the formal shadow verdict/reason, checked nodes, wall time, and
proof size. This replaces speculation about where the formal path loses
proofs with a first-failure funnel over the full current corpus.

## Method and identities

- Corpus: all 892 emitted refutation proofs in
  `~/campaign-casc-{30,j12,j13}-20261211/certification/proofs/mrs-starexec/`
  (CASC-30 334, CASC-J12 307, CASC-J13 251). The one omitted proof
  (`KRS234+1`) and the two uncertified EPS model answers have no `.s`
  refutation artifact and are out of scope.
- Checker binary: `target/release/mrs-proover` at HEAD
  `c2fde5e025bf4de65166043dd3854d0f619c7d73`,
  SHA-256 `e83a1a9b76e94f91bb8acd06e97c4ba045395befaa6a00f2f97341896a736f8a`
  (rebuilt and confirmed current before the run).
- Formal runtime: built 2026-12-17 by
  `formal/superposition-checker/build-runtime.sh` under the pinned
  Verus `0.2026.12.06.d8ac11a` / Rust `1.100.1` manifest; the gate
  re-verified the core (727 verified, 0 errors). Artifact SHA-256
  `4942a00737933792c1e6cfc1aa6df08f12b83eb8e15d4bfdc129e41a8dcd5ff0`,
  sidecar adjacent (`verus-runtime.json`).
- Invocation per proof:
  `mrs-proover --verus-shadow <runtime> --verus-sha256 <hash>
   --problems-dir crates/mrs-bench/problems/<edition> --time 120 <proof>.s`,
  outer `timeout 200`, 3-way parallel on a 4-vCPU host. Total wall
  5m10s for 892 proofs.
- CASC-J12 load fix: the edition corpus nests `Axioms/` under
  `Problems/`, which the CLI include resolver cannot reach from the
  corpus root (166 load failures, 0 timed-out proofs). Those 166 were
  re-run with `TPTP=/home/hack/TPTP-v10.0.0` additionally set (edition
  corpus candidates still take precedence for the problem file; Axioms
  fall back to the v10 tree). All other rows are from the first pass.

Raw per-proof results: `docs/results/formal-shadow-baseline-20261217/audit.tsv`
(columns: edition, division, problem, strict verdict, formal kind,
formal detail, checked nodes, elapsed ms, proof nodes, proof bytes).

## Strict-kernel replication check

The paired strict rerun reproduces the archived December 11 audit:
887 `VerifiedGood`, 5 `Unknown`, 0 `VerifiedBad` in the parallel pass.
The 5 Unknowns are the four archived ones (`GEO271+1`, `GEO275+1`,
`NUM842+2`, `LCL894+1`) plus `ALG049+1` (J12), the known slow-verifier
outlier, which exceeded the 120 s kernel deadline under 3-way
contention on this host. A solo rerun with a 1200 s budget certified it
strict-`VerifiedGood` with formal verdict `DAG node ceiling`
(5,976 proof nodes); that superseding row is not in the raw TSV (which
preserves the contended attempt) but is included in the counts below.
Eligibility is therefore the 888 strict-`VerifiedGood` proofs
(887 in-rerun + solo `ALG049+1`); size/elapsed statistics are over the
887 in-rerun rows.

## Headline result

**Formal certification: 3 of 888 eligible proofs (0.3%).** All three are
small UEQ proofs (10–15 nodes, 2–5 KB, 197–225 ms total invocation):

| edition | problem | checked nodes | proof nodes | bytes |
|---|---|---:|---:|---:|
| casc-30 | COL063-1 | 19 | 12 | 4761 |
| casc-j12 | COL042-6 | 20 | 15 | 3040 |
| casc-j13 | COL002-5 | 11 | 10 | 2110 |

Only these 3 proofs reached the Verus runtime (`checked_nodes > 0`); the
other 885 fail closed in the host bridge *before* encoding, and **zero**
strict-`VerifiedGood` proofs were formally *rejected* (`rejected_ir`:
none). The bottleneck today is entirely bridge eligibility and ceilings,
not the verified core and not concurrent formal/strict disagreement.

Proof-size context for the eligible set: median 109 proof nodes (p90
3319, max 120550), median 21.8 KB (p90 701 KB, max 29.5 MB); 732 of 887
fit the 512-node cap on proof nodes alone and 855 fit 4 MiB, though the
node ceiling also counts problem formulas (see funnel).

Invocation elapsed (strict replay + bridge, formal runtime only on the
3 above): median 45 ms, p90 1.5 s, p99 15.5 s, max 92.6 s. No formal
performance conclusion is possible yet — the runtime is almost never
reached — only that bridge rejection is fast.

## First-failure funnel (888 strict-Good proofs)

Reasons are the bridge's first-failure strings, normalized only by
collapsing node ids. Order is pipeline order, not importance: fixing an
early gate exposes the next layer underneath for the same proofs.

| count | % | first-failure reason | source |
|---:|---:|---|---|
| 190 | 21.4 | `Inconclusive: leaf has no file provenance` | `leaf_matching.rs:18` (`verify_leaf_impl` requires a `file(...)` source annotation) |
| 170 | 19.1 | `DAG node ceiling` | `verus.rs:3611` (`MAX_NODES = 512`, `verus.rs:19`; counts problem *and* proof formulas; includes solo `ALG049+1`) |
| 122 | 13.8 | `unsupported problem role or conjecture transformation` | `verus.rs:3626` (only premise roles / `negated_conjecture` problem clauses) |
| 117 | 13.2 | `only CNF problem clauses are supported by the Verus bridge` | `verus.rs:3630` |
| 91 | 10.3 | `unsupported interpreted, distinct-object, numeric or larger-arity term` | `verus.rs:2448` (term fragment gate) |
| 78 | 8.8 | `node X: no supported superposition/paramodulation certificate` | bridge certificate discovery/elaboration |
| 50 | 5.6 | `unsupported parent count` | `verus.rs:4490` (multi-parent steps) |
| 31 | 3.5 | `proof snapshot byte ceiling` | `verus.rs:4711` (4 MiB request cap) |
| 24 | 2.7 | `resolved problem snapshot byte ceiling` | `verus.rs:4662` |
| 9 | 1.0 | `predicate arity ceiling` | `verus.rs:2483` |
| 1 | 0.1 | `no supported subsumption resolution certificate` | bridge certificate discovery |
| 1 | 0.1 | `node X conclusion requires an unsupported or unverified transport` | bridge transport |
| 1 | 0.1 | `duplicate formula name in resolved problem closure` | loader |
| 3 | 0.3 | **certified_dag_ir** | reached and passed the Verus runtime |

By division, the dominant first failure differs (counts ≥10 across
editions): UEQ — leaf provenance 190, term fragment 91, superposition
certificate 78, parent count 50; FEQ — CNF-only 103, problem role 86,
DAG ceiling 71; FNE — DAG ceiling 76, problem role 36. These numbers
are first-failure only; e.g. UEQ proofs passing leaf binding will next
hit term-fragment and certificate-discovery gates at unknown rates.

## Interpretation and recommended slice order

1. **Leaf binding (190).** The bridge reuses `verify_leaf_impl`, which
   requires the proof leaf itself to carry `file(...)` provenance, while
   the production strict path certifies these same proofs through its
   clausify/copy ancestry. Next slice: make the bridge consume the
   strict-matched premise position for such leaves (the mechanism
   behind kind-21 indexed inputs) instead of re-demanding annotation
   presence, guarded by the existing forged-leaf mutations. This is
   adapter work, no new Verus theorem.
2. **Scale ceilings (170 + 55).** `MAX_NODES = 512` in both the adapter
   (`verus.rs:19`) and the wire manifest, plus 4 MiB snapshot caps.
   Lifting requires wire-format work (streaming/chunked certification
   or higher caps) with the cumulative work meter re-verified — the
   formal runtime, not the adapter, must remain the authority. This
   slice also unlocks the first meaningful formal-vs-strict timing
   comparison at scale.
3. **Problem-form eligibility (122 + 117).** The bridge accepts only
   CNF premise-form problems (`verus.rs:3625-3631`); FOF problems with a
   `conjecture` role fail before CNF-ness is even tested. This is the
   FEQ/FNE gate and is the F2/F4-lite slice: lower FOF problem premises
   and the negated conjecture in the adapter, elaborating
   clausification steps to verified nodes where the ancestry is
   asserted (full F4 conservative-extension proofs remain the deeper
   version of this slice).
4. **Term fragment (91 + 9).** Arity >2 and interpreted/distinct-object
   symbols dominate UEQ losses after leaf binding. Generalizing the
   core term constructors beyond unary/binary is a Verus-core change
   with retiring-wire-version consequences; sequence it after 1–2 have
   re-measured how many proofs actually remain blocked here.
5. **Certificate discovery (78 + 50 + 2).** Superposition/paramodulation
   elaboration failures and multi-parent steps. The registered
   `ac_witness` annotations (2026-12-13) are not yet consumed by the
   Verus bridge; consuming them is the obvious first sub-slice, with
   the budgeted search as fallback exactly as in the strict kernel.

Re-run this audit after each slice: the funnel moving down one layer
at a time — and certified count rising — is the progress metric. Only
when the eligible-set certification rate approaches the strict rate
(~99%) does the paired-campaign competitiveness gate (roadmap F8)
become meaningful.

## Caveats

- First-failure attribution understates later gates; counts are a
  lower bound per layer, not independent populations.
- Strict verdicts here are a same-binary rerun on a slower, shared
  host; eligibility matches the archived audit exactly once the solo
  `ALG049+1` rerun is included (see replication check above).
- Shadow mode only: formal `Unknown` never suppresses a strict verdict
  in this measurement, and no production-certification claim is made
  for any row (`production_certification=false` throughout).

## Addendum 2026-12-17 — equational-definition elimination (slice 1)

The bridge now eliminates kernel-verified equational definitions
(`introduced(definition, [new_symbols(...)])` nodes of the form
`d = rhs` / `f(vars) = rhs`) by substitution during lowering:
`verify_definition` is reused verbatim (including its
`known_symbols` bookkeeping, mirrored exactly), the defined symbol is
substituted in every subsequent clause, the definition node itself
becomes the reflexivity `rhs = rhs`, demodulation chains may cite the
(now trivial) definition parent without using it, steps collapsing to
a parent identity emit a checked kind-19 transport, and definition
nodes disconnected by those shortcuts are pruned (only definition
nodes; other disconnected nodes still fail closed in the checker).
Two defects found by the subset rerun were fixed before the full
rerun: chained goal definitions falsely rejected as symbol reuse
(kernel does not add a definition node's symbols to `known_symbols`),
and a remap panic when a disconnected non-definition node cited a
pruned definition node.

Evidence: new ignored bridge test
`equational_definition_eliminates_and_certifies` (positive elimination
plus recursive/reused-symbol negatives) passes against the pinned
artifact; all 9 ignored `verus_bridge` tests pass (including the
14-case corpus at exact node counts); 360 `mrs-proof-kernel` unit
tests pass; `cargo clippy -p mrs-proof-kernel --all-targets --
-D warnings` and `cargo fmt --all --check` clean. Full rerun binary:
`mrs-proover` SHA-256 `cdb17ca3711524de8db731eae93e88efd212e597a30a932ca2f7486ad4f7b53c`
(the 190-proof subset was measured with the pre-`cargo fmt` binary
`56aa1fc23b8d72e13e96090e25cbc27fbee7f0f779b2991ca066695ca2b02bc8`;
same code). Raw v2 results:
`docs/results/formal-shadow-baseline-20261217/audit-v2.tsv`.

Updated funnel (888 eligible incl. solo `ALG049+1`; in-rerun strict
replication unchanged): **certified 4**, rejected_ir 2, unknown 882.

| count | first-failure reason |
|---:|---|
| 170 | `DAG node ceiling` |
| 148 | `unsupported parent count` |
| 144 | `node X: no supported superposition/paramodulation certificate` |
| 122 | `unsupported problem role or conjecture transformation` |
| 117 | `only CNF problem clauses are supported by the Verus bridge` |
| 91 | `unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 31 + 24 | snapshot byte ceilings |
| 21 | `node X: no supported demodulation certificate` |
| 9 + 3 | predicate arity ceiling; subsumption certificate |
| 2 | misc transport / duplicate formula name |

The leaf-provenance layer (190) is fully cleared: those proofs moved
down to parent-count (+98), superposition-certificate (+66), and
demodulation-certificate (+21) failures. The one newly certified proof
is `COL002-5` (casc-j12, 16 checked nodes); the two `rejected_ir` rows
are `COL006-6` (casc-30 and casc-j12 copies, 29 checked nodes) —
encoded DAGs the verified checker itself rejects, fail-closed, root
cause not yet isolated. Next slice by funnel weight is scale ceilings
(170), followed by multi-parent AC-superposition elaboration (148)
and superposition certificate discovery (144), which dominate UEQ.

## Addendum 2026-12-17 (2) — wire ceiling raise (slice 2)

The node/byte/work ceilings are raised end-to-end: Verus wire decoder
bound 512 → 1,048,576 nodes/inputs (`WIRE_MAX_NODES`, indexed-input
and parent indices to match), wire stdin shim and adapter snapshot
caps 4 MiB → 256 MiB, work bound 10,000,000 → 1,000,000,000, adapter
child limits 60 s / 768 MiB → 600 s / 4 GiB, and the CLI timeout cap
aligned to the child CPU limit (the adapter's timeout validation now
reads `CHILD_CPU_SECONDS` instead of a hardcoded 60 s — a mismatch
found by the v3 audit, which initially showed zero certifications).
Bench runtime regressions pinning the old bounds (work 10,000,001,
node count 513, 4 MiB+1 payload) were updated to the new bounds; the
first gate attempt caught the work-bound regression, which certified
under the raised bound. The 500,000-token wire tokenizer ceiling and
the adapter's 400,000-word encoder cap are unchanged and are the next
encoding limit once proofs actually reach encoding at scale — no
eligible proof does yet (max `checked_nodes` in v4 is still 29), so
formal runtime cost at large node counts remains unmeasured.

Full pinned gate re-run at `f9a97dc` passes in a single run
(`5 / 729 / 5 / 5`, zero errors, 76 verifier-negative + 57
compiled-runtime mutations, bridge suites green); evidence in
`docs/results/verus-release-20261217/`, ledger updated to 16 gates
(`audit-formal-claims` valid, summary regenerated). Raw v4 results:
`docs/results/formal-shadow-baseline-20261217/audit-v4.tsv`
(binary SHA-256 `5e7592093d78e9312f8ca8c45282e687cc4e489667800b0a418ccda10961c32d`,
runtime `327a41fe651e445985bdbeafc24457ab56485972d64464e2e895d0d8943d1fd7`).

Updated funnel (888 eligible incl. solo `ALG049+1`, whose first
failure is now CNF-only): **certified 4**, rejected_ir 2, unknown 882.

| count | first-failure reason |
|---:|---|
| 228 | `unsupported problem role or conjecture transformation` |
| 203 | `only CNF problem clauses are supported by the Verus bridge` |
| 150 | `unsupported parent count` |
| 144 | `node X: no supported superposition/paramodulation certificate` |
| 115 | `unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 21 | `node X: no supported demodulation certificate` |
| 16 | `predicate arity ceiling` |
| 3 | `no supported subsumption resolution certificate` |
| 1 + 1 + 1 | transport; duplicate formula name; clause width ceiling |

DAG-node and byte ceilings are cleared (170 + 55 → 0; 155 eligible
proofs have >512 proof nodes and now pass that gate). Problem-form
eligibility (role + CNF-only = 431) is now the dominant layer and is
checked before per-node elaboration, so it is the next slice; fixing
it will expose the parent-count and superposition-certificate layers
underneath for FEQ/FNE proofs.

## Addendum 2026-12-17 (3) — FOF problem clausification (slice 3)

The bridge now clausifies FOF problem premises (and the conjecture
under negation) for its inputs, reusing the producer's own clausifier
(`mrs_cnf::clausify`) on kernel-lowered formulas in problem order.
`fof_nnf_transformation` / `skolemisation` / `negated_conjecture`
chain nodes alias their parent's clausified clause set; non-clause-
shaped FOF leaves (and conjecture leaves) bind to the clausified
input clauses of the strict-matched premise as IndexedInput nodes;
the `cnf_transformation` arm tries identity and weakening against
every candidate clause of the aliased parent before falling back to
instantiation. Clauses outside the encodable fragment (arity > 2)
are skipped at input build and fail closed only if a leaf actually
binds to them; inputs no IndexedInput node references are pruned
before encoding (the checked theorem over the referenced subset
implies unsatisfiability of the full clausified premise set).
Predicate (Tseitin) definition nodes bind to the input clauses
mentioning the declared predicate, which the clausifier already
introduced. This is a bridge-only change; the Verus core is
untouched. New bridge test
`fof_problem_clausifies_and_chain_certifies` (positive chain plus
forged-clausification negative) passes; all 10 ignored bridge tests
pass at exact corpus counts (clause-shaped FOF leaves keep the
pre-existing path), 360 kernel unit tests pass, clippy/fmt clean.
One pre-existing unit expectation was updated: an FOF problem now
fails at leaf binding (missing premise) instead of the old CNF-only
gate — still fail-closed.

Full pinned gate re-run for this bridge change at `bd108d5` passes
(`5 / 729 / 5 / 5`, zero errors, 76 + 57 mutations, bridge suites
including the new FOF test); evidence in
`docs/results/verus-release-20261217-fof/`, ledger updated to 17
gates (`audit-formal-claims` valid). The checked Verus sources are
identical to the ceiling gate's (same source-identities hash); this
slice is adapter-side only.

Updated funnel (884 eligible in-rerun; 3 further proofs timed out
under audit contention and 5 replicate the archived strict
`Unknown`s): **certified 20**, rejected_ir 19, unknown 845. Raw v5
results: `docs/results/formal-shadow-baseline-20261217/audit-v5.tsv`
(binary SHA-256 `6b5d2cb1cb5e71c8afaae944905cbd07dff9e1e1934e985855b115f86a697916`,
runtime `327a41fe651e445985bdbeafc24457ab56485972d64464e2e895d0d8943d1fd7`).
Certified proofs now span UEQ (3), FEQ (5), FNE (7), and EPU (4), with
up to 192 checked nodes.

| count | first-failure reason |
|---:|---|
| 199 | `clausified premise has no clauses` (all clauses of the matched premise are outside the arity-≤2 wire fragment) |
| 156 | `unsupported parent count` |
| 145 | `node X: no supported superposition/paramodulation certificate` |
| 120 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 73 | `instantiate conclusion mismatch` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 28 | `unsupported definition form in Verus bridge` |
| 23 | `unsupported inference rule` |
| 21 | `node X: no supported demodulation certificate` |
| 19 | `rejected_ir` (encoded DAG rejected by the verified checker; likely disconnected synthetic leaf-clause nodes — next slice candidate is pruning unused synthetic nodes) |
| 15 + 9 | predicate arity ceiling; misc |

Problem-role and CNF-only layers are cleared (431 → 0). The next
layers are term-fragment generality (199 + 120 + 15: the wire format
encodes only unary/binary applications), multi-parent elaboration
(156 + 23), and superposition certificate discovery (145).

## Addendum 2026-12-17 (4) — disconnected synthetic DAG nodes (slice 4)

The `rejected_ir` layer was checked before changing the bridge. Both the
small `COL006-6` case and the large `CSR039+2` case failed the verified
DAG's root-ancestor-closure condition rather than a local replay check.
`COL006-6` contained a disconnected definition-elimination reflexivity
and its identity transport; `CSR039+2` contained one disconnected
kind-21 IndexedInput for the unused antecedent clause of the negated
conjecture. A diagnostic pass over all 19 v5 rejections found no replay
mismatch: 17 cases had only unused synthetic FOF-clausification inputs,
and the two `COL006-6` copies had the same two-node definition-elimination
chain.

The bridge now records synthetic IndexedInput expansion groups and the
synthetic definition/identity chain explicitly. It prunes only disconnected
synthetic siblings when another member of that same FOF expansion is in the
root closure; a wholly disconnected genuine proof leaf is retained and still
fails the checker. Definition-elimination nodes are also removable only when
they are outside the root closure. Every root/parent remap is checked and an
inconsistent remap returns `Err` rather than indexing or panicking. Unrelated
disconnected proof nodes therefore still fail closed, as required by the
corpus disconnected-input mutation. The new ignored bridge regression
covers the positive multi-clause FOF case, a forged `cnf_transformation`
conclusion, and genuine disconnected CNF and multi-clause FOF inputs.

Full rerun method: the three supplied campaign archives were extracted
unchanged, all 892 retained refutation artifacts were replayed with four-way
parallelism, the outer timeout was 200 s, and `--time 120` was used for every
strict replay except the known `ALG049+1` outlier. The four-problem contention
screened in v5 was not reproduced; `BIO005+1`, `BIO006+1`, `CSE007+1`, and
`ALG049+1` now receive complete strict SZS results. `ALG049+1` was rerun alone
with `--time 1200` and supersedes its contended 120 s row. The edition corpus
remains the first problem lookup, with `TPTP=/mnt/sdd/TPTP-v10.0.0` as the
CASC-J12 include fallback.

Build identities for this run:

- `mrs-proover` SHA-256 `a963ca92129dd067169c76a8cb8fc802062a648c9d5cb5ff6d43598dd400d688`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- compiled formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

This shell exposed RHEL 8's GLIBC 2.28 and did not provide `nix` or `direnv`.
Cargo therefore used the documented direct-Rust fallback (Rust 1.100.1), and
the pinned Verus `0.2026.12.06.d8ac11a` launcher ran with a local GLIBC 2.41
loader bundle. The Verus version/toolchain are checked by `mrs_tools`; the
runtime build and its evidence sidecar are bound by the runtime hash above.

Raw v6 results:
`docs/results/formal-shadow-baseline-20261217/audit-v6.tsv` (892 rows, no
header, SHA-256
`4c6fca5ebce4bd14978d3d2ed95f670493a92941819b37a6c86a445e25c3528c`). Strict
replication is 888 `VerifiedGood` and the four archived `Unknown` rows, with no
`VerifiedBad`. Formal results over the 888 eligible proofs are **39
`certified_dag_ir`, 0 `rejected_ir`, 849 `unknown`**. Against v5, all 19
`rejected_ir` rows become certified; the four previously non-complete rows
(three v5 outer-timeout rows plus the contended `ALG049+1` row) are now
strict-`VerifiedGood` and all reach the existing `unsupported inference rule`
formal failure. No v5 certified row regressed.

Representative node-count changes are `COL006-6` 29 → 27 and `CSR039+2`
143 → 142. The updated eligible-proof funnel is:

| count | first-failure reason |
|---:|---|
| 39 | `certified_dag_ir` |
| 199 | `clausified premise has no clauses` |
| 156 | `unsupported parent count` |
| 145 | `node X: no supported superposition/paramodulation certificate` |
| 120 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 73 | `instantiate conclusion mismatch` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 28 | `unsupported definition form in Verus bridge` |
| 27 | `unsupported inference rule` |
| 21 | `node X: no supported demodulation certificate` |
| 15 | `node X: predicate arity ceiling` |
| 7 | instantiate parent/conclusion literal-count mismatch |
| 3 | `no supported subsumption resolution certificate` |
| 8 | other first-failure forms (each count ≤3) |

The `rejected_ir` layer is cleared. It exposed a bridge closure defect, not a
counterexample to a replayed inference: after pruning, every newly certified
row reaches the checked runtime. The next bridge slice is multi-parent
elaboration (`unsupported parent count`, 156); the n-ary wire-fragment change
(199 + 120) remains deferred pending the separately costed Verus-core plan.

## Addendum 2026-12-17 (5) — multi-parent AC elaboration (slice 5)

The 156 `unsupported parent count` rows are all first blocked by
multi-parent AC-labelled steps: 126 `ac_normalization` and 30
`ac_superposition`. The bridge now lowers these labels only into already
verified decoded-IR rules. `ac_normalization` discovers a bounded sequence of
unit-equality demodulations, then checked literal/alpha transport and, when
needed, equality symmetry. `ac_superposition` first reuses a checked direct
instantiation/ordinary superposition; otherwise it enumerates bounded AC-axiom
rewrite variants and replays the resulting pair with checked superposition.
`ac_resolution` follows the same principle for resolution after normalizing
one or both cited clauses. Every AC context parent must have the kernel's
commutativity/associativity shape. Host discovery never becomes evidence:
each generated step is encoded as Demodulation, Instantiation,
AlphaPermutation, Symmetry, Superposition, or FirstOrderResolution and is
checked by the compiled artifact. Forged conclusion controls cover all three
multi-parent entry points.

The fresh bridge regression also checks the hard fail-closed boundary: a
strict-kernel-certified AC superposition that cites an unused but genuine
associativity leaf deliberately remains `RejectedIr` in shadow mode because
that proof input is not allowed to be pruned. The existing 14-case corpus's
exact node counts and disconnected-input mutations are unchanged.

The v7 replay used eight-way parallelism on all eight physical cores. Of 892
rows, 887 completed the strict check in parallel; the known `ALG049+1` J12
outlier timed out at 120 s and was rerun alone at 1200 s (237,668 ms), as in the
previous slice. Final strict replication is 888 `VerifiedGood`, 4 archived
`Unknown`, and 0 `VerifiedBad`. `ALG049+1` itself remains formal-Unknown at
`unsupported inference rule`.

Run identities: `mrs-proover` SHA-256
`31de161c7d7e41b14cc23d1860ae901cd5276c80b1a7985bddefd8633f76fc38`,
`mrs_tools` SHA-256
`7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`, and
formal runtime SHA-256
`b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`.
Raw v7 results are
`docs/results/formal-shadow-baseline-20261217/audit-v7.tsv` (SHA-256
`8c9360b59fb08e6042043f184318537eca03b64a6561386bc27640951ff5b531`).

Across the 888 eligible proofs, v7 is **51 `certified_dag_ir`, 11
`rejected_ir`, 826 `unknown`**. Every one of the 156 old parent-count rows
leaves that layer: 12 certify, 133 become a later `Unknown` failure, and 11
reach the verifier and fail its root-ancestor closure because genuine cited AC
context inputs remain disconnected. This is intentionally fail closed rather
than weakening the DAG-closure contract. No v6 certified row regressed. The
12 newly certified rows are `GRP167-4`, `GRP179-1`, `GRP183-4`, `REL012-1`,
`REL012-2`, `REL050-3`, `LAT018-1`, `LAT038-1`, `LAT044-1` (J13), `REL031-1`
(J13), `REL043-2` (J13), and `REL044-2` (J13).

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 51 | `certified_dag_ir` |
| 11 | `rejected_ir` (genuine disconnected AC-context input; fail closed) |
| 199 | `clausified premise has no clauses` |
| 145 | `node X: no supported superposition/paramodulation certificate` |
| 120 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 81 | `node X: no supported demodulation chain` |
| 73 | `instantiate conclusion mismatch` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 36 | `node X: no supported demodulation certificate` |
| 28 | `unsupported definition form in Verus bridge` |
| 28 | `unsupported inference rule` |
| 16 | `node X: no supported AC-normalization rewrite chain` |
| 15 | `node X: predicate arity ceiling` |
| 7 | `node X: no supported ordinary AC-superposition replay` |
| 7 | instantiate parent/conclusion literal-count mismatch |
| 4 | `no supported subsumption resolution certificate` |
| 20 | other singleton/miscellaneous first-failure forms |

`unsupported parent count` is now cleared (156 → 0), so this slice meets the
parent-count objective without a Verus-core or wire change. The remaining
AC-specific failures are bounded discovery gaps, not a rejection of the
verified replay rules. The n-ary wire-fragment generalization remains deferred.

## Addendum 2026-12-17 (6) — superposition orientation and fresh instantiation

The 145 remaining `no supported superposition/paramodulation certificate`
rows were all ordinary two-parent `superposition` steps. The strict kernel
permits either orientation of a cited unit equality; the bridge previously
admitted a reversed source equality only for the `paramod*` aliases. The
ordinary-superposition path now uses the same checked source-orientation
transport: a Kind-15 `Symmetry` node is emitted and then cited by the verified
superposition node, so reversed equality support is not a host shortcut.

A second gap appeared after that fix. Definition elimination can turn the
source equality into reflexivity; the resulting proof step is then an
instantiation of the other parent, but the host matcher reused variable IDs
from that parent and from the conclusion. A retained conclusion variable could
therefore collide with a parent variable and be over-specialized. The fallback
now alpha-freshens the parent with an explicit Kind-20 witness before applying
the verified Instantiation rule. Thus the bridge either replays an exact
superposition (with checked symmetry if needed), or proves that the conclusion
is an instantiated fresh parent; it never trusts the original rule label.

The ignored bridge suite gained two controls: ordinary `superposition` uses the
same reversed-source symmetry path as `paramod`, and a definition-collapsing
superposition with colliding parent/conclusion variable IDs must freshen and
instantiate. Each positive has a forged-conclusion negative. The existing
14-case corpus and its exact node counts remain unchanged, as do all
disconnected-genuine-node fail-closed controls.

V8 replay used eight-way parallelism on all eight physical cores. The known
`ALG049+1` J12 row again exceeded the 120 s contended budget and was rerun alone
at 1200 s (237,501 ms), with strict-`VerifiedGood` and formal-Unknown
`unsupported inference rule`. Final strict replication is 888 `VerifiedGood`,
4 archived `Unknown`, and 0 `VerifiedBad`.

Build identities:

- `mrs-proover` SHA-256 `aab1639cb246df6677503276bd68dc355cf5e2fd22bddced4369bd31c7dc435f`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

Raw v8 results are
`docs/results/formal-shadow-baseline-20261217/audit-v8.tsv` (SHA-256
`5d4f4abc86760f09166b0126d7bf246040963d7865af5818cd9b9075c4559603`).
Across the 888 eligible proofs, v8 is **70 `certified_dag_ir`, 11
`rejected_ir`, 807 `unknown`**. Every one of the 145 original superposition-
certificate rows leaves that first-failure layer: 19 certify and 126 expose a
later first failure. No v7 certified row regressed, and the 11 genuine
disconnected AC-context rejections are unchanged.

The 19 additional certifications are all UEQ: CASC-30 `COL042-6`, `COL042-7`,
`COL042-9`, `COL060-1`, `COL064-1`; CASC-J12 `COL003-17`, `COL003-18`,
`COL003-20`, `COL023-1`, `COL062-1`, `GRP202-1`, `GRP403-1`, `GRP415-1`,
`GRP421-1`, `GRP439-1`, `GRP699-1`; CASC-J13 `GRP439-1`, `GRP557-1`,
`LAT070-1`.

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 70 | `certified_dag_ir` |
| 11 | `rejected_ir` (genuine disconnected AC-context input; fail closed) |
| 199 | `clausified premise has no clauses` |
| 125 | `node X: no supported demodulation chain` |
| 120 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 73 | `instantiate conclusion mismatch` |
| 67 | `node X: no supported demodulation certificate` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 28 | `unsupported definition form in Verus bridge` |
| 27 | `unsupported inference rule` |
| 17 | `no supported subsumption resolution certificate` |
| 16 | `node X: no supported AC-normalization rewrite chain` |
| 15 | `node X: predicate arity ceiling` |
| 7 | `node X: no supported ordinary AC-superposition replay` |
| 7 | instantiate parent/conclusion literal-count mismatch |
| 59 | other singleton/miscellaneous first-failure forms |

The `no supported superposition/paramodulation certificate` layer is now
cleared (145 → 0). The next dominant bridge layer after the deferred n-ary
term-fragment work is demodulation discovery (125 + 67), which is larger than
the remaining AC-specific replay layer. The n-ary wire change remains deferred
pending the separately costed Verus-core plan.

## Addendum 2026-12-18 — recorded demodulation elaboration

All 192 v8 demodulation first failures contain a complete
`demodulation_steps(...)` trace in the TSTP node. The bridge nevertheless
ignored that trace and attempted a 6-step, 128-state rewrite search. The
new path consumes each recorded parent index, literal index and term position,
backtracks only over the two checked orientations of the cited equality, and
emits one verified Demodulation node per replayed rewrite. Discovery still is
not evidence: if a trace is incomplete, malformed, over budget, or ends at a
nonmatching clause, lowering falls back to the existing bounded search and
then fails closed. A final literal/alpha transport remains checked by the
normal output-normalization path.

The trace replay preserves the bridge's unit-equality restriction: a cited
parent with unsupported condition literals is not silently split into a rule.
Every intermediate clause must fit the existing term-depth/work bounds, and
every remap/parent reference is checked. The new ignored bridge regression is
a seven-rewrite trace (beyond the former six-step search cap), with an exact
11-node result and a forged final-clause negative. The full 14-entry corpus
retains exact node counts and its genuine disconnected-input mutations.

V9 used eight-way parallelism on all eight physical cores. The known
`ALG049+1` J12 outlier timed out in the contended 120 s pass and was rerun
alone at 1200 s (236,045 ms): strict-`VerifiedGood`, formal-Unknown
`unsupported inference rule`. Final strict replication is 888 `VerifiedGood`,
4 archived `Unknown`, and 0 `VerifiedBad`.

Build identities:

- `mrs-proover` SHA-256 `cd74d0686e1ff1d0020eb1545c6baf85fb676155d6a8297ab17e934dfed730eb`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

Raw v9 results are
`docs/results/formal-shadow-baseline-20261217/audit-v9.tsv` (SHA-256
`dcc6c024560e7e7a0a993ad61e748b44254b64e068ed4694783db495fcddb39f`).
Across 888 eligible proofs, v9 is **171 `certified_dag_ir`, 19
`rejected_ir`, 698 `unknown`**. Versus v8 this is +101 certifications; no v8
certified row regressed. Of the 192 proofs whose v8 first failure was a
demodulation discovery error, 81 certify, 8 reach the runtime and fail closed
because genuine ancestors remain outside the root closure, and 103 expose a
later first failure. The 101 total new certifications comprise 37 CASC-30
UEQ, 2 CASC-J12 FEQ, 36 CASC-J12 UEQ, and 26 CASC-J13 UEQ proofs.

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 171 | `certified_dag_ir` |
| 19 | `rejected_ir` (genuine disconnected proof/context nodes; fail closed) |
| 199 | `clausified premise has no clauses` |
| 120 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 73 | `instantiate conclusion mismatch` |
| 63 | `no supported subsumption resolution certificate` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 36 | `node X: no supported demodulation chain` |
| 28 | `unsupported inference rule` |
| 28 | `unsupported definition form in Verus bridge` |
| 21 | `node X: no supported AC-normalization rewrite chain` |
| 17 | `substitution work ceiling` |
| 15 | `node X: predicate arity ceiling` |
| 13 | `node X: no supported ordinary AC-superposition replay` |
| 7 | instantiate parent/conclusion literal-count mismatch |
| 4 | `node X: no supported demodulation certificate` |
| 2 | wire token ceiling |
| 2 | `inconsistent synthetic-node remap` |
| 23 | other singleton/miscellaneous first-failure forms |

The broad demodulation discovery layer falls from 192 to 40 (36 chain + 4
certificate), exposing subsumption-resolution discovery (63) as the next
ordinary-clause bridge layer. The n-ary wire-fragment block (199 + 120) remains
deferred pending the separately costed Verus-core plan; the 17 substitution
work-ceiling cases and 2 wire-token cases likewise remain bounded-resource
failures rather than evidence of replay disagreement.

## Addendum 2026-12-18 — FOF CNF candidate alpha/literal transport

The v9 `instantiate conclusion mismatch` population is not a collection of
ordinary `instantiate` proof nodes: all 73 eligible rows first fail in a
one-parent `cnf_transformation`. The aliased FOF clausifier parent has a valid
candidate clause, but the exported clause differs by a global variable rename
and/or literal permutation. The bridge previously accepted only exact candidate
identity or weakening before falling back to instantiation. The correction tries
the existing checked LiteralPermutation and AlphaPermutation witnesses on every
candidate; only if those fail does it fall through to weakening/instantiation.
This preserves the trust boundary because the emitted kind-19/kind-20 node is
validated by the compiled checker. The gate ran at dirty parent
`ed75c279d74fa19f1186fae88589956d6dea02ce`; the exact checked implementation
and tests were subsequently committed as
`80f261680a20b5a3aa12aede1f71d050fb1d06c6`.

The new ignored bridge regression uses a commutativity premise whose CNF
candidate is exported with `X` and `Y` swapped, then completes the refutation.
It also covers a ground two-literal FOF clause exported in reverse order. Both
positive paths are checked (five alpha-transport nodes and six literal-
transport nodes), and forged conclusions fail closed. All 15 ignored bridge
tests, including the exact 14-case corpus and disconnected-input mutation,
remain green.

V10 again used all eight physical cores. The known `ALG049+1` J12 contention
outlier was rerun alone at 1200 s (238,980 ms), with strict-`VerifiedGood` and
formal-Unknown `unsupported inference rule`. Final strict replication is 888
`VerifiedGood`, 4 archived `Unknown`, and 0 `VerifiedBad`.

Build identities:

- `mrs-proover` SHA-256 `d95d73ed9cf97eade159f8867df1af8d75511bb905919dde5fe6697a686fe540`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

Raw v10 results are
`docs/results/formal-shadow-baseline-20261217/audit-v10.tsv` (SHA-256
`e621b934cdbc53970d667ad65503ee34ea6ef9e6fdd35258c2dec5a07117f0cc`).
Across 888 eligible proofs, v10 is **189 `certified_dag_ir`, 26
`rejected_ir`, 673 `unknown`**. Versus v9 this is +18 certifications and no
regression. Of the 73 eligible instantiation-mismatch rows, 15 certify, 7 are
`RejectedIr` because genuine proof ancestry remains disconnected, and 51 move
to later first failures. The 18 total new certifications are
CASC-30 FEQ `KLE170+1.002`, `NUM293+1`, `REL021+1`, `REL035+1`; CASC-30 FNE
`CSR052+3`, `LCL982+1`; CASC-J12 FEQ `COM146+1`, `NUM293+1`, `SWV464+1`,
`SWW302+1`; CASC-J12 FNE `LCL414+1`; CASC-J13 FEQ `KLE170+1.002`, `NUM292+1`,
`REL021+1`, `SWV041+1`, `SWW961+1`; CASC-J13 FNE `GEO260+1`, `LCL982+1`.

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 189 | `certified_dag_ir` |
| 26 | `rejected_ir` (genuine disconnected proof/context nodes; fail closed) |
| 199 | `clausified premise has no clauses` |
| 125 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 68 | `no supported subsumption resolution certificate` |
| 53 | `unsupported inference rule` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 42 | `unsupported definition form in Verus bridge` |
| 36 | `node X: no supported demodulation chain` |
| 21 | `node X: no supported AC-normalization rewrite chain` |
| 17 | `substitution work ceiling` |
| 16 | `node X: predicate arity ceiling` |
| 13 | `node X: no supported ordinary AC-superposition replay` |
| 4 | `node X: no supported demodulation certificate` |
| 2 | wire token ceiling |
| 2 | `node X: no supported superposition/paramodulation certificate` |
| 2 | `c23910` conclusion transport failure (edition copies) |
| 26 | other singleton/miscellaneous first-failure forms |

The `instantiate conclusion mismatch` layer is cleared (73 → 0), as are the
related instantiation count/polarity first failures affected by the same FOF
transport path. The next ordinary-clause bridge layer is subsumption-resolution
certificate discovery (68). The larger term-fragment block (199 + 125) remains
deferred pending the separately costed n-ary Verus-core plan. The formal claim
ledger is updated to 22 gates; `audit-formal-claims` validates the manifest and
the regenerated evidence summary.

## Addendum 2026-12-18 — Subsumption-resolution equality symmetry

The v10 `no supported subsumption resolution certificate` population is not a
missing Verus rule. The verifier already accepts SubsumptionResolution, but
its certificate replays active equality atoms in exact orientation. The strict
kernel's subsumption matcher treats equality symmetrically, while the bridge
only tried the recorded orientation. The v11 bridge discovers the pivot and
context matches with bounded equality-orientation search, emits a separate
checked Symmetry node for every reversed active-clause equality, and cites the
final oriented clause in the SR certificate. The original rule's polarity,
active-to-target matches, freshening, unifier, and exact single-literal deletion
remain independently checked by the compiled runtime. The gate ran at dirty
parent `69aee54684b930aa8442d17c1f4e7a98bc2e4452`; the exact checked
implementation and tests were subsequently committed as
`9b2c0d78e7c600c047c2bf0300ee925f0cf32e54`.

The positive ignored bridge regression requires two active-clause equality
reversals (the SR pivot and a remaining context literal), then checks a
nine-node refutation. A forged conclusion fails closed. The pruning regression
also supplies a genuinely disconnected CNF proof node whose ancestry is a
synthetic FOF-clausification sibling: the bridge retains that dependency and
the compiled runtime returns `RejectedIr` instead of producing an invalid host
remap. All 16 ignored bridge tests, including the exact 14-case corpus and
forged/disconnected controls, pass.

V11 again used all eight physical cores. The known `ALG049+1` J12 contention
outlier was rerun alone at 1200 s (239,003 ms), with strict-`VerifiedGood` and
formal-Unknown `unsupported inference rule`. Final strict replication is 888
`VerifiedGood`, 4 archived `Unknown`, and 0 `VerifiedBad`.

Build identities:

- `mrs-proover` SHA-256 `fa6410a2bd5e7b3c84966ade9f21757525d18fdefecaaaeb9e79dc29173919e1`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

Raw v11 results are
`docs/results/formal-shadow-baseline-20261217/audit-v11.tsv` (SHA-256
`6a1385f99b7828642bb6fecf006dbde122591597ccd60bfb71c9d7932130c890`).
Across 888 eligible proofs, v11 is **254 `certified_dag_ir`, 30
`rejected_ir`, 604 `unknown`**. Versus v10 this is +65 certifications, four
additional genuine disconnected/proof-context rejections, 0 certification
regressions, and 69 fewer unknown rows. The 68 v10 SR-certificate rows split
as 65 certifications, two genuine disconnected-DAG rejections, and one
`wire token ceiling` (`LAT097-1` in CASC-J12). The separate dependency-retention
fix exposes two old `inconsistent synthetic-node remap` rows as `RejectedIr`:
CASC-J12 and CASC-J13 `REL034-2`. The 65 new certifications distribute as
CASC-30 FEQ 1 / UEQ 20, CASC-J12 FEQ 3 / UEQ 18, and CASC-J13 FEQ 2 / UEQ 21.

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 254 | `certified_dag_ir` |
| 30 | `rejected_ir` (genuine disconnected proof/context nodes; fail closed) |
| 199 | `clausified premise has no clauses` |
| 125 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 53 | `unsupported inference rule` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 42 | `unsupported definition form in Verus bridge` |
| 36 | `node X: no supported demodulation chain` |
| 21 | `node X: no supported AC-normalization rewrite chain` |
| 17 | `substitution work ceiling` |
| 16 | `node X: predicate arity ceiling` |
| 13 | `node X: no supported ordinary AC-superposition replay` |
| 4 | `node X: no supported demodulation certificate` |
| 3 | wire token ceiling |
| 2 | `node X: no supported superposition/paramodulation certificate` |
| 2 | `c23910` conclusion transport failure (edition copies) |
| 24 | other singleton/miscellaneous first-failure forms |

The `no supported subsumption resolution certificate` layer is cleared
(68 → 0), and the two old inconsistent-remap bridge errors are also cleared.
The next diagnosis target is the 53-row `unsupported inference rule` population;
the larger term-fragment block (199 + 125) remains deferred pending the
separately costed n-ary Verus-core plan.

## Addendum 2026-12-18 — Multi-parent CNF candidate transport

The v11 53-row `unsupported inference rule` bucket has two concrete shapes once
qualified by node name and rule: 34 multi-parent FOF `cnf_transformation` nodes
and 19 `avatar_split_clause` nodes. The former cite a source transformation
plus one or more definition parents. The bridge only searched the first
parent's aliased clausifier candidates and therefore could not dispatch any
larger parent count, even though the Verus request needed just an existing
one-parent IndexedInput, identity/alpha/literal-permutation, or weakening node.

V12 performs candidate-set union only in the bridge. Every cited parent must
have a recorded clausified clause set; the union is deduplicated, searched with
the same bounded transport witnesses as a one-parent transformation, and emits
a single checked one-parent node from the exact candidate. Predicate-definition
input aliases are now tracked as synthetic definition-lowering nodes. They are
pruned when wholly disconnected from the root, but remain present whenever a
retained genuine proof node references them. Thus the change preserves
fail-closed rejection for real disconnected FOF proof ancestry without forcing
unused definition aliases into the closed DAG. No n-ary Verus proof node or wire
format is introduced. The gate ran at dirty parent
`7ef4b10e4bef392bf794e0a888e8b568042a2867`; the exact checked implementation
and tests were subsequently committed as
`1af8f98e5836aa2f2ec51e021a3046aa0ddab292`.

The new ignored bridge regression has one FOF source plus two definition
parents, checks a 13-node refutation, and forges the exported definition symbol
in the negative. All 17 ignored bridge tests, including the exact 14-case
corpus and disconnected controls, pass.

V12 again used all eight physical cores. The known `ALG049+1` J12 contention
outlier was rerun alone at 1200 s (238,541 ms), with strict-`VerifiedGood` and
formal-Unknown at an `avatar_split_clause` node. Final strict replication is 888
`VerifiedGood`, 4 archived `Unknown`, and 0 `VerifiedBad`.

Build identities:

- `mrs-proover` SHA-256 `88b924f438274ca53db8f80947119e461538e11c22887eb944c811bd6852d730`
- `mrs_tools` SHA-256 `7eb75b333b723268f6b8c909fd5d51c5039e5c2136c26952ae102446cadcc92c`
- formal runtime SHA-256 `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`

Raw v12 results are
`docs/results/formal-shadow-baseline-20261217/audit-v12.tsv` (SHA-256
`0fbeba6574d59e26be4fd7a072d157e598e5916b5cc625f75ea17c9724d6184f`).
Across 888 eligible proofs, v12 is **270 `certified_dag_ir`, 30
`rejected_ir`, 588 `unknown`**. Versus v11 this is +16 certifications, 0
rejections or certification regressions, and 16 fewer unknown rows. The 34
multi-parent CNF rows split as 16 certifications and 18 later first failures:
9 reach `avatar_split_clause`, 3 reach `no supported condensation certificate`,
2 reach unsupported-definition handling, 2 reach the clause-width ceiling, one
reaches superposition discovery, and one reaches a conclusion transport error.
The 16 new certifications are CASC-30 FEQ `BIO005+1`, `BIO006+1`, `GEO274+1`,
`SET090+1`, `SEU025+1`, `SWC386+1`; CASC-30 FNE `NUN066+1`; CASC-30 ICU
`CSE007+1`; CASC-J12 FEQ `NUM291+1`, `NUM303+1`, `NUN065+2`, `NUN068+2`;
CASC-J12 FNE `CSR113+5`; CASC-J13 FEQ `ALG040+1`; CASC-J13 FNE `NUN065+1`,
`NUN066+1`.

Updated eligible-proof funnel:

| count | first-failure reason |
|---:|---|
| 270 | `certified_dag_ir` |
| 30 | `rejected_ir` (genuine disconnected proof/context nodes; fail closed) |
| 199 | `clausified premise has no clauses` |
| 125 | `node X: unsupported interpreted, distinct-object, numeric or larger-arity term` |
| 47 | `node X: FOF proof formula is not a restricted clause` |
| 44 | `unsupported definition form in Verus bridge` |
| 36 | `node X: no supported demodulation chain` |
| 28 | `node X: unsupported inference rule 'avatar_split_clause'` |
| 21 | `node X: no supported AC-normalization rewrite chain` |
| 17 | `substitution work ceiling` |
| 16 | `node X: predicate arity ceiling` |
| 13 | `node X: no supported ordinary AC-superposition replay` |
| 4 | `node X: no supported demodulation certificate` |
| 3 | wire token ceiling |
| 3 | `no supported condensation certificate` |
| 3 | `node X: no supported superposition/paramodulation certificate` |
| 2 | `node X: clause width ceiling` |
| 2 | `c23910` conclusion transport failure (edition copies) |
| 25 | other singleton/miscellaneous first-failure forms |

The multi-parent CNF layer is cleared (34 → 0). The former generic 53-row
`unsupported inference rule` bucket is now exposed as 28 eligible AVATAR
`avatar_split_clause` first failures plus unrelated downstream AVATAR-free
reasons. AVATAR splitting is not generalized into the Verus core in this slice;
the bridge remains fail-closed at that semantic boundary.

## Addendum 2026-12-21 — AVATAR branch elaboration

The 28-row AVATAR slice is handled only in the trusted adapter. It first runs
`check_avatar_structure`, preserving the strict host gate for split metadata,
component variable independence, marker reuse, branch context and SAT evidence.
No AVATAR or SAT rule is added to Verus or wire v1.

For a validated proof, marker names carry branch-local component complements.
Split/component/branch wrappers alias their checked ordinary source ancestry;
later marker occurrences are erased into fresh ordinary clauses. Ordinary
resolution and subsumption steps replay with the existing checked DAG rules,
while duplicate AVATAR residual contexts use checked condensation, weakening,
literal/alpha permutation or other existing one-parent transports. The final
SAT root is discharged by bounded resolution saturation over the original
AVATAR SAT-root ancestor closure. Any component, marker, branch inference or
final roll-up that cannot be replayed fails closed.

Pruning remains narrow. Only synthetic ordinary nodes whose original ancestry is
inside an AVATAR SAT root may be removed when the synthesized refutation makes
them redundant. Any AVATAR node disconnected from every SAT root is rejected;
genuine disconnected ordinary proof nodes remain in the checked DAG for the
root-closure contract to reject. Reused marker names are compared by the strict
AVATAR component validator, and marker expansion uses a fresh variable map per
ordinary clause so identities remain consistent across multiple markers in that
clause.

The focused ignored regression certifies a complete two-branch discharge and a
reused-marker case (8 checked nodes), then rejects forged split markers, forged
component clauses, missing SAT branches, disconnected AVATAR splits and
disconnected ordinary inputs. All 18 ignored bridge tests, 369 kernel tests, the
full direct-Cargo battery and the exact pinned gate pass. The latter records
`5 / 729 / 5 / 5`, a reproducible runtime, and all 76 verifier-negative plus 57
compiled-runtime mutations rejected.

The 8-worker raw rerun has 887 strict `VerifiedGood` and 5 `Unknown`; the known
J12 `ALG049+1` contention outlier was rerun alone at 1200 s and returned strict
`VerifiedGood` with formal-Unknown at a downstream demodulation step. Restoring
that solo row gives the comparable 888-proof eligible set. Build identities are:

- release `mrs-proover` SHA-256
  `b61089a1f50a1011fd2777860e1bbedcfcecd6dcda8226725696b73363466f10`
- formal runtime SHA-256
  `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- exact implementation/test commit `4f6365f155068c224594571914667c0caaebdecd`

Raw v13 results are
`docs/results/formal-shadow-baseline-20261217/audit-v13.tsv` (SHA-256
`1b49e2a3c289fd16f5cb1804aff307e0403cfc8575ba75d3673ce943f8026eb6`). Across
888 eligible proofs, v13 is **280 `certified_dag_ir`, 30 `rejected_ir`, 578
`unknown`**: +10 certifications, 10 fewer unknown rows, and no rejected-row or
certification regressions versus v12. All 10 changes are former
`avatar_split_clause` first failures:

- CASC-30 FNE: `LCL370+2`, `LCL373+2`, `LCL390+2`, `LCL403+2`
- CASC-J12 FEQ: `SWV237+1`
- CASC-J13 FNE: `CSR113+30`, `CSR113+4`, `CSR114+8`, `LCL373+2`, `LCL390+2`

The remaining 18 AVATAR rows move downstream rather than being accepted blindly:
five reach superposition/paramodulation discovery, four demodulation discovery,
two ordinary AC-superposition replay, five fixed conclusion-transport points,
one the bounded marker-erasure roll-up, and one ordinary factoring discovery
(`SYO605+1`). The solo strict-eligible `ALG049+1` rerun is one of the four
demodulation cases. The full 28-row slice
therefore has no remaining `avatar_split_clause` first failure. The bridge does
not claim n-ary AVATAR theorem support, and the remaining ordinary barriers are
separate follow-up slices.

## Addendum 2026-12-21 — goal-guided condensation transport

The remaining three `no supported condensation certificate` first failures are
handled only in the trusted adapter. The host now searches for a simultaneous
substitution that maps every parent literal to some conclusion literal while
covering every conclusion occurrence. Discovery is bounded by the existing
comparison budget and a 4,096-state frontier; the only emitted evidence is the
existing Condensation certificate with the complete substitution and explicit
inclusion map. A freshened goal is used when separately lowered variable IDs
collide, and the exact producer conclusion is restored by an independently
checked alpha/permutation node. Neither Verus nor wire v1 gains a rule.

The ordinary resolution path likewise accepts a candidate pivot when the exact
resolvent and the stored conclusion are connected by an existing checked
Condensation certificate. The bridge emits the exact `FirstOrderResolution` node
first, then emits the separate Condensation normalization; it does not trust the
producer's `resolution` label to cover both operations. Forged conclusion
mutations therefore remain fail-closed, and the existing genuine disconnected-
node regressions remain unchanged.

The focused ignored bridge regression covers a source condensation with
independent literal identifications, a resolution whose exact resolvent contains
contractible duplicates, fresh-goal alpha transport, and forged condensation and
resolution conclusions. All 19 ignored bridge tests, 369 kernel tests, the exact
pinned formal gate, and the direct-Cargo battery pass. The pinned core remains
`5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime
mutations rejected.

The exact implementation/test commit is
`8d96b440c2a0d12024bcb416d4745e5e11b3e030`. The 8-worker release audit is bound
to `mrs-proover` SHA-256
`bd4a82369f4c023d1982e0e37a5d980a646c5b7edacd962c70f5b866b341ee55`. Raw v14
results are
`docs/results/formal-shadow-baseline-20261217/audit-v14.tsv` (SHA-256
`30aa91cb2da9a75997744f4c18ff687ab1207bd3a8fa5774c1924b19732ce3e3`). The
raw 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v13, v14 is **283
`certified_dag_ir`, 30 `rejected_ir`, 575 `unknown`**, versus v13's 280 / 30 /
578. The only status changes are:

- CASC-30 FNE `CSR115+6` — 34 checked nodes
- CASC-30 FNE `CSR115+98` — 41 checked nodes
- CASC-J12 FNE `CSR115+3` — 39 checked nodes

There are no certification regressions or new `rejected_ir` rows. The
`HWV107-1` experiment moves from resolution-certificate discovery to the later
`c1697755: clause width ceiling`: its 65-literal intermediate still exceeds the
64-literal wire limit, so it remains Unknown and is not credited.

## Addendum 2026-12-21 — ordinary symmetry/alpha conclusion transport

Ordinary inference conclusions are sometimes the result of one equality
orientation flip followed by alpha/literal permutation. The host bridge now
discovers this as two explicit ordinary DAG edges: one exact `Symmetry` node and
one existing kind-19 or kind-20 permutation node. The symmetry witness search is
bounded by the 64-literal wire width and the existing comparison budget; if no
exact single-literal flip followed by a checked alpha/permutation exists, the
bridge fails closed. It never rewrites the conclusion directly in trusted host
code. The multi-parent `ac_normalization` and `ac_superposition` labels remain on
their dedicated replay paths and are excluded from this one-edge transport.

The focused ignored bridge regression certifies a superposition result whose
producer conclusion is equality-reversed and alpha-renamed, then rejects a forged
conclusion, wrong cited parents and a genuinely disconnected input. All 20
ignored bridge tests, 369 kernel tests, the exact pinned formal gate, and the full
direct-Cargo battery pass. The pinned core remains `5 / 729 / 5 / 5` with all 76
verifier-negative and 57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`d00a5ca257b93d9e7218f3be9f896863f1e3a923`. The release audit binary is
`mrs-proover` SHA-256
`010e7fa9f2774cf2fec85292210081fc55c5ac037a41d2e4647ebf592bf730a4`. Raw v15
results are `docs/results/formal-shadow-baseline-20261217/audit-v15.tsv`
(SHA-256 `fb45ee870029d7cf179ce9362ffbe55110a84f477c7d63167199a943771a5e74`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v14, v15 is **295 `certified_dag_ir`,
30 `rejected_ir`, 563 `unknown`**, versus v14's 283 / 30 / 575. The 12 new
certifications are:

- CASC-30 FEQ: `LCL896+1`, `LCL901+1`
- CASC-30 UEQ: `GRP508-1`, `GRP654-12`, `GRP655-11`, `LCL109-2`
- CASC-J12 UEQ: `GRP655-11`, `LCL109-2`, `LCL138-1`
- CASC-J13 FEQ: `LCL901+1`
- CASC-J13 UEQ: `GRP654-12`, `LCL109-2`

There are no certification regressions or new `rejected_ir` rows. The other
ordinary rows in the transport bucket move to later fail-closed barriers; the
six remaining transport failures are multi-parent AC cases and stay excluded
from this slice.

## Addendum 2026-12-21 — definition-collapsed demodulation residuals

Equational-definition substitution can make a producer-labelled demodulation
step collapse before the verified DAG is constructed. The bridge now handles two
existing-rule residuals. If the substituted conclusion is an instance of one
non-synthetic cited parent, it emits a checked parent freshening followed by the
existing `Instantiation` rule. If every cited parent is synthetic definition
ancestry and the substituted conclusion is a unit reflexivity, it emits the
existing zero-parent `Reflexivity` rule. The latter nodes stay in the narrow
synthetic-definition pruning set; a genuine disconnected ordinary node remains
in the DAG and is rejected by root closure.

The focused ignored bridge regression covers both residual forms, then rejects
forged conclusions, wrong cited parents and a genuinely disconnected input. All
21 ignored bridge tests, 369 kernel tests, the exact pinned formal gate, and the
full direct-Cargo battery pass. The pinned core remains `5 / 729 / 5 / 5` with
all 76 verifier-negative and 57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`87698d05624af80ecedd3ad70c20fbec5e8177fe`. The release audit binary is
`mrs-proover` SHA-256
`10720787eadd2ae732686948c05abb2975cc140c49aa77373901bf06b681ecc0`. Raw v16
results are `docs/results/formal-shadow-baseline-20261217/audit-v16.tsv`
(SHA-256 `fbc0d8b157bd273345c9e39eeb0c0ad4d62da40ce501c84a3d1a569f1037d65e`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v15, v16 is **300 `certified_dag_ir`,
30 `rejected_ir`, 558 `unknown`**, versus v15's 295 / 30 / 563. The five new
certifications are:

- CASC-J12 UEQ: `GRP470-1` (321 checked nodes), `GRP479-1` (249),
  `REL042-1` (238)
- CASC-J13 UEQ: `REL012-2` (243), `REL042-1` (476)

There are no certification regressions or new `rejected_ir` rows. The two
`GRP422-1` copies move past their former failure to a later unsupported
multi-parent demodulation chain; they are not credited.

## Addendum 2026-12-22 — superposition condensation transport

Exact superposition certificate discovery may now admit a producer conclusion
when the exact inferred clause has a checked existing condensation to that
conclusion. The bridge still emits the exact Superposition certificate first;
normalization emits a separate checked Condensation node to reach the proof
conclusion. It never treats the producer's `superposition` label as evidence for
both operations and never directly rewrites the conclusion in trusted host code.

The focused ignored bridge regression certifies a shared-context superposition
whose exact resolvent contains a duplicate literal and whose producer conclusion
contracts it, then rejects a forged conclusion, wrong cited parents and a
genuinely disconnected input. All 22 ignored bridge tests, 369 kernel tests, the
exact pinned formal gate, and the full direct-Cargo battery pass. The pinned core
remains `5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime
mutations rejected.

The exact implementation/test commit is
`1466a075fee0bd8559d02ab5455ed71b585e463b`, and the release audit binary is `mrs-proover` SHA-256
`de95b61ceb859452c79d06866e53889135ee1a8b3c2d75d8a9b7193ce3405964`. Raw v17
results are `docs/results/formal-shadow-baseline-20261217/audit-v17.tsv`
(SHA-256 `1b6044fe2b9e136b22465210ab4cf8a9ebe1d4735bf24083a671e559711c5694`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v16, v17 is **302
`certified_dag_ir`, 30 `rejected_ir`, 556 `unknown`**, versus v16's 300 / 30 /
558. The two new certifications are:

- CASC-30 FEQ `ALG049+1` — 1,395 checked nodes
- CASC-J13 FEQ `SWX187+1` — 116 checked nodes

There are no certification regressions or new `rejected_ir` rows. Other former
superposition-certificate rows move to later fail-closed barriers; `GRP748+1`
reaches the compiled checker but remains `Unknown`.

## Addendum 2026-12-22 — AC citation ancestry for output transport

The dedicated `ac_superposition` replay path may now normalize an exact replayed
conclusion through the existing checked equality-symmetry and alpha/permutation
edges when its replay node transitively contains every AC parent cited by the
producer. A missing context citation keeps the case fail-closed; the bridge does
not drop the citation or trust the n-ary TSTP label to justify the transport.
The ancestry calculation and witness search remain host logic, while the exact
ordinary Symmetry and permutation nodes are independently checked in decoded IR.

The focused ignored bridge regression certifies a producer AC step with all
citations retained, then exercises an uncovered AC citation, forged conclusion
and parents, and a genuine disconnected input. All 23 ignored bridge tests, 369
kernel tests, the exact pinned formal gate, and the full direct-Cargo battery
pass. The pinned core remains `5 / 729 / 5 / 5` with all 76 verifier-negative
and 57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`f882f4e96c2178df9e1ee6594d7dc22c0ea64b09`, and the release audit binary is
`mrs-proover` SHA-256
`d7a12aa1f646471c41c7d1a162ffd08741e52c8ee9bf6a1011c36303ac38ba84`. Raw v18
results are `docs/results/formal-shadow-baseline-20261217/audit-v18.tsv`
(SHA-256 `3549221e08961d3c10a6a8a608f45ed32f6ade35fb34d23b47b1fb3667c06cd5`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v17, v18 is **303
`certified_dag_ir`, 30 `rejected_ir`, 555 `unknown`**, versus v17's 302 / 30 /
556. The new certification is:

- CASC-30 FEQ `REL020+2` — 880 checked nodes

There are no certification regressions or new `rejected_ir` rows. `REL021-1`
advances past the former transport barrier to a later fail-closed demodulation
chain and is not credited.

## Addendum 2026-12-22 — definition-collapsed recorded demodulation traces

A recorded demodulation trace may still cite an equational definition after the
bridge has substituted the definition and reduced that equality to reflexivity.
For those traced steps, the bridge now omits the zero-effect entry only when the
cited wire node belongs to tracked definition or synthetic-definition ancestry.
Every remaining rewrite is independently materialized as an existing checked
Demodulation node. A trace with no real rewrite is not accepted by this path, and
an ordinary reflexive citation is never erased; genuine disconnected ordinary
nodes remain fail-closed under the decoded-DAG root-closure check.

The focused ignored bridge regression certifies a synthetic no-op followed by
seven checked rewrites, then exercises forged conclusion/parent mutations, an
ordinary reflexive citation and a genuine disconnected input. All 24 ignored
bridge tests, 369 kernel tests, the exact pinned formal gate, and the full
direct-Cargo battery pass. The pinned core remains `5 / 729 / 5 / 5` with all 76
verifier-negative and 57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`bef1adb168f8c5a6dc24935bffc89bb3a0fdb9ef`, and the release audit binary is
`mrs-proover` SHA-256
`5199e32e9f024831f90a6fda0c61e9b99a1d26cb857706894c3244c7384fb607`. Raw v19
results are `docs/results/formal-shadow-baseline-20261217/audit-v19.tsv`
(SHA-256 `b52ece0d03c58436454db26783f1fa57707a73c8fd0b0b2472fbe0f326ebf2d6`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v18, v19 is **339
`certified_dag_ir`, 31 `rejected_ir`, 518 `unknown`**, versus v18's 303 / 30 /
555. The 36 new certifications are all UEQ demodulation-chain rows; the full list
is retained in the dated evidence directory.

There are no certification regressions. CASC-J12 `GRP184-3` newly reaches the
checker and is rejected because ordinary AC axioms `c6` and `c7` are disconnected
from the root closure, confirming that synthetic definition skipping does not
silence genuine ordinary ancestry. `REL027-3` advances to a later unsupported
ordinary AC-superposition replay and is not credited.

## Addendum 2026-12-22 — forward equational definition dependencies

The bridge now precollects supported parentless equational definitions before
lowering ordinary proof clauses. This makes substitution consistent when an
earlier definition's right-hand side mentions a fresh symbol declared by a
later definition. Strict `verify_definition` checks still run in original proof
order; forward precollection is only host-side witness selection. A dependency
walk rejects cycles, recursive substitution is capped at depth 512, and the
existing work meter bounds expansion. Synthetic definitions retain the existing
narrow reflexivity/pruning treatment, while genuine ordinary disconnected nodes
remain rejected by decoded-DAG root closure.

The focused ignored bridge regression certifies a forward definition dependency,
then exercises forged conclusion/parent/role mutations, a cycle and a genuine
disconnected input. All 25 ignored bridge tests, 369 kernel tests, the exact
pinned formal gate, and the full direct-Cargo battery pass. The pinned core
remains `5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime
mutations rejected.

The exact implementation/test commit is
`2f14140dab4d7e18bc4d4392706f2c3293790a1b`, and the release audit binary is
`mrs-proover` SHA-256
`ee6d7797ac3662e7d12211dd7edad2265ff1e9bc763b9c07bc8da3c13bd8b75b`. Raw v20
results are `docs/results/formal-shadow-baseline-20261217/audit-v20.tsv`
(SHA-256 `ffb732a770607fc63ef78dc01bc89d9d9c4d830d5f6d7386d83f27d091eeaf24`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v19, v20 is **342
`certified_dag_ir`, 31 `rejected_ir`, 515 `unknown`**, versus v19's 339 / 31 /
518. The three new certifications are:

- CASC-30 UEQ `REL031-2` — 159 checked nodes
- CASC-30 UEQ `REL032-1` — 551 checked nodes
- CASC-J12 UEQ `REL043-2` — 365 checked nodes

There are no certification regressions or new rejected rows. Other definition
rows advance to later fail-closed AC barriers and are not credited.

## Addendum 2026-12-22 — directed AC-normalization elaboration

The dedicated `ac_normalization` path now ranks candidate rewrite states with a
trusted structural distance over the cited commutativity/associativity symbols.
The score only controls exploration: each retained transition is generated by
an existing unit-equality demodulation, and the final clause must reach the
producer conclusion through checked output transport. Search is bounded by 64
rewrites, 4,096 states and 4,000,000 rewrite-work units. Every cited AC parent
must remain in the checked ancestry; an unrelated or unused citation stays
disconnected and is rejected by decoded-DAG root closure.

The focused ignored bridge regression certifies a four-rewrite normalization,
then exercises zero-work and zero-state limits, forged conclusion/parent
mutations, an unrelated cited AC axiom and a genuine disconnected input. All 26
ignored bridge tests, 369 kernel tests, the exact pinned formal gate, and the full
direct-Cargo battery pass. The pinned core remains `5 / 729 / 5 / 5` with all 76
verifier-negative and 57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`1e0aaa9cbef964ea5350d2e988ab3b62312a852f`, and the release audit binary is `mrs-proover` SHA-256
`7791898dc2ff3a522a7c310edc4ef768df52904aa9b4fe59383f70d330d1ca50`. Raw v21
results are `docs/results/formal-shadow-baseline-20261217/audit-v21.tsv`
(SHA-256 `e90948e0dc5927744d5858fb67b42c7add86e85a7f5db34f207e4539816e8465`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v20, v21 is **345
`certified_dag_ir`, 32 `rejected_ir`, 511 `unknown`**, versus v20's 342 / 31 /
515. The three new certifications are:

- CASC-J12 UEQ `LAT044-1` — 290 checked nodes
- CASC-J13 UEQ `LAT152-1` — 121 checked nodes
- CASC-J13 UEQ `LAT153-1` — 263 checked nodes

There are no certification regressions. CASC-J13 `LAT018-1` newly reaches the
checker and is rejected because the decoded DAG exposes genuine disconnected
ordinary proof nodes (`c36`, `c118`, `c144` and descendants). The 8-way audit hit
the 200 s outer ceiling on the already-slow `BIO005+1`, `BIO006+1` and `CSE007+1`
rows and strict contention timing on `SWV380+1`; these four rows were superseded
with clean solo reruns at the exact final binary, restoring the unchanged prior
outcomes. Other AC rows advance to later fail-closed superposition barriers and
are not credited.

## Addendum 2026-12-23 — alpha-insensitive AC-normalization ordering

The directed `ac_normalization` search now treats variable IDs as one
alpha-equivalence class in its structural ordering key. This is a heuristic-only
change: it can reduce the number of explored states, but every retained edge
still requires an exact existing Demodulation certificate and final acceptance
still requires checked alpha/permutation output transport. The search limits and
cited-parent closure rules are unchanged.

The focused ignored bridge regression certifies an alpha-renamed four-rewrite
normalization under a 64-state cap; V21's variable-ID-sensitive key fails that
bounded case. The existing forged, zero-budget, unrelated-citation and
disconnected-input cases remain fail-closed. All 26 ignored bridge tests, 374
kernel tests, the exact pinned formal gate, and the full direct-Cargo battery
pass. The pinned core remains `5 / 729 / 5 / 5` with all 76 verifier-negative and
57 compiled-runtime mutations rejected.

The exact implementation/test commit is
`db913d376c46427f286e57a83fc228bae3089a10`, and the release audit binary is
`mrs-proover` SHA-256
`fcedb2618392905c8a2c207cdbcc26e07a60a08859006b28d2c3a570c92325e6`. Raw v22
results are `docs/results/formal-shadow-baseline-20261217/audit-v22.tsv`
(SHA-256 `fd8169cbe91b18a89eb05b9c798b58a9560d816e11b14df051ab5d5773b0a1be`).
The 892-row rerun retains 887 strict `VerifiedGood` and 5 `Unknown`. Under the
same 888-proof eligibility convention as v21, v22 is **346
`certified_dag_ir`, 32 `rejected_ir`, 510 `unknown`**, versus v21's 345 / 32 /
511. The one new certification is:

- CASC-J12 UEQ `LAT153-1` — 227 checked nodes

There are no certification regressions or new rejected rows. The 8-way audit hit
the 200 s outer ceiling on the already-slow `BIO005+1`, `BIO006+1` and
`CSE007+1` rows, and strict contention timing on `SWV380+1`; solo reruns at the
exact final binary restored their unchanged outcomes. Other residual AC rows
advance to later fail-closed barriers and are not credited.

## Addendum 2026-12-23 — goal-ranked AC parent variants

The dedicated `ac_resolution` and `ac_superposition` paths now preserve the
V22 breadth-first parent-variant search first, then try a bounded goal-ranked
best-first fallback when no exact pair was found. The fallback ranks rewrite
variants with the existing alpha-insensitive AC structural distance and is
bounded by 16 rewrites, 192 states and 750,000 rewrite-work units. Candidate pair
indices are bounded by 128. Every retained transition is replayed as an exact
existing Demodulation node; the selected rewrite chains are materialized before
the existing Resolution or Superposition replay. Direct conclusions and
V22-ordered replay remain preferred, so the change does not replace the
established search order.

The focused ignored bridge regression certifies a deep ranked
AC-superposition path with a 128-state cap and 12 checked nodes. It also keeps a
forged conclusion, an unused cited AC parent, and a genuine disconnected input
fail-closed. All 26 ignored bridge tests, 374 kernel tests, the exact pinned
formal gate, and the full direct-Cargo battery pass. The pinned core remains
`5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime mutations
rejected.

The exact implementation/test commit is
`1e8cf335d70777c4511ef02cdc5ba2c30ae083a6`, and the release audit binary is
`mrs-proover` SHA-256
`681da2429ecb4df0e9e55ff0282c87f4748d7aa2877b0fef3f18ca0b91d17516`. Raw v23
results are `docs/results/verus-release-20261223-ranked-ac-variants/audit-v23.tsv`
(SHA-256 `5f8284349212c7ffe423173caad6d959c5ba782fc95ebdca5e499b15a56949fd`).
The 892-row replay retained 887 strict `VerifiedGood` and the same 5 `Unknown`
rows, used four-way parallelism, and completed with no outer-timeout or exit rows.
Under the same 888-proof eligibility convention as v22, v23 is **353
`certified_dag_ir`, 32 `rejected_ir`, 503 `unknown`**, versus v22's 346 / 32 /
510. The seven new certifications are:

- CASC-30 UEQ `LAT022-1` — 585 checked nodes
- CASC-30 UEQ `LAT023-1` — 127 checked nodes
- CASC-30 UEQ `LAT174-1` — 327 checked nodes
- CASC-J12 UEQ `GRP184-1` — 639 checked nodes
- CASC-J13 UEQ `LAT017-1` — 192 checked nodes
- CASC-J13 UEQ `LAT157-1` — 741 checked nodes
- CASC-J13 UEQ `LAT174-1` — 301 checked nodes

There are zero certification regressions and no new rejected rows; the 32-row
`rejected_ir` problem set is exactly unchanged. Three non-certified rows expose
different downstream first failures rather than a new status. This is a host
witness-discovery refinement only: every accepted transition is checked in
decoded IR, cited-parent ancestry remains fail-closed, and no n-ary AC rule or
wire extension is
introduced.

## Addendum 2026-12-24 — FOF definition-renaming transport

The bridge now rechecks producer `definition_renaming` nodes with the strict
kernel's exact bounded formula rule, including its definition/unfold budgets and
all cited introduced-definition parents. A successful relation aliases the node
to the original FOF premise's exact clausified IndexedInput candidate set and
requires every cited definition's nonempty candidate set to be entirely contained
in that source set. The alias does not create a decoded-IR inference rule:
downstream `cnf_transformation`, resolution and instantiation edges remain
existing checked DAG nodes. Synthetic definition inputs retain the prior narrow
pruning treatment, while genuine ordinary nodes are retained so the verified
DAG root-closure contract rejects them when outside the final root closure.

The focused ignored bridge regression certifies a producer-style complex-Iff
renaming chain at 17 checked nodes. It also keeps forged parent order, forged
conclusion, zero definition/unfold budgets and a genuine disconnected input
fail-closed. All 27 ignored bridge tests, 374 kernel tests, the exact pinned
formal gate, and the full direct-Cargo battery pass. The pinned core remains
`5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime mutations
rejected.

The exact implementation/test commit is
`eed853f5128a204d9581302569ac1c0521e3e7ff`, and the release audit binary is
`mrs-proover` SHA-256
`625b13698937b9eeb1c93212e81a98536e23325552ef7627f0460565255aa008`. Raw v24
results are `docs/results/verus-release-20261224-definition-renaming/audit-v24.tsv`
(SHA-256 `2cefaebfb86fa4e063e8528adb5efba4c3c864ad5249f1a50aa0d0a54afe8724`). The
892-row replay retained 887 strict `VerifiedGood` and the same 5 `Unknown`
rows, used four-way parallelism, and completed with no outer-timeout or exit
rows. Among the 887 strict-`VerifiedGood` rows, v24 is **365
`certified_dag_ir`, 34 `rejected_ir`, 488 `unknown`**, versus v23's 353 / 32 /
502. The 12 new certifications are:

- CASC-30 FEQ `ALG210+2` — 76 checked nodes
- CASC-30 FEQ `NUM587+1` — 26 checked nodes
- CASC-30 FEQ `SWW102+1` — 156 checked nodes
- CASC-J12 FEQ `ALG210+2` — 81 checked nodes
- CASC-J12 FEQ `LCL510+1` — 155 checked nodes
- CASC-J12 FEQ `LCL519+1` — 158 checked nodes
- CASC-J12 FEQ `LCL538+1` — 43 checked nodes
- CASC-J12 FEQ `SWC092+1` — 70 checked nodes
- CASC-J12 FEQ `SWC101+1` — 57 checked nodes
- CASC-J12 FEQ `SWC258+1` — 28 checked nodes
- CASC-J13 FEQ `LCL484+1` — 24 checked nodes
- CASC-J13 FEQ `SWW102+1` — 149 checked nodes

There are zero certification regressions. Two rows newly reach and fail the
verified DAG root-closure contract: CASC-J13 FEQ `GEO085+1` and `NUM853+2`.
Their disconnected nodes are retained rather than silently pruned, so the
`rejected_ir` set grows from 32 to 34. Of the remaining 33 non-certified rows in
the former restricted-FOF bucket, 18 reach predicate/term fragment ceilings, 11
remain unsupported definition shapes, and four advance to later replay barriers.
This is a host witness-transport refinement only: no n-ary rule or wire extension
is introduced.

## Addendum 2026-12-24 — ranked recorded-demodulation traces

The bridge keeps the V24 breadth-first producer-recorded demodulation trace
search first. If that exact legacy search fails to reach the producer goal, a
fallback preserves one goal-nearest state per recorded step. The ranked path is
bounded by 750,000 work units per recorded step and 4,000,000 total units. Each
candidate retains the exact Demodulation certificate constructed at the recorded
literal/path position; materialization verifies that its target, equality and
conclusion match the DAG edge, then emits the existing checked Demodulation
node. The representation-wall census selected this as a shape-clean slice: the
17 affected rows were blocked by substitution work rather than n-ary syntax.

The focused ignored bridge regression certifies a 12-rewrite recorded trace with
`max_comparison_steps=64` and a one-state fallback, producing 16 checked nodes.
Forged conclusion, zero-work and genuine disconnected-input mutations remain
fail-closed. All 27 ignored bridge tests, 374 kernel tests, the exact pinned
formal gate, and the full direct-Cargo battery pass. The pinned core remains
`5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime mutations
rejected.

The exact implementation/test commit is
`084a19f7a963e6912d59d124068876744ddecfcc`, and the release audit binary is
`mrs-proover` SHA-256
`27daad49a656f75ae225fa5f1af85416724123ce1c7a6f2084262b330fb91a0b`. Raw v25
results are `docs/results/verus-release-20261224-ranked-recorded-demod/audit-v25.tsv`
(SHA-256 `c938bd7c1573e4feeb1c6bffe5184bb84712f5ce580c82aa0e707c422bf3c502`). The
892-row replay retained 887 strict `VerifiedGood` and the same 5 `Unknown` rows,
used four-way parallelism, and completed with no outer-timeout or exit rows.
Among the 887 strict-`VerifiedGood` rows, v25 is **379 `certified_dag_ir`, 34
`rejected_ir`, 474 `unknown`**, versus v24's 365 / 34 / 488. The 14 new
certifications are:

- CASC-30 UEQ `LAT080-1` — 160 checked nodes
- CASC-30 UEQ `LAT085-1` — 326 checked nodes
- CASC-J12 UEQ `LAT093-1` — 320 checked nodes
- CASC-J12 UEQ `LAT094-1` — 146 checked nodes
- CASC-J12 UEQ `LAT095-1` — 261 checked nodes
- CASC-J12 UEQ `LAT390-1` — 158 checked nodes
- CASC-J13 UEQ `LAT083-1` — 213 checked nodes
- CASC-J13 UEQ `LAT085-1` — 326 checked nodes
- CASC-J13 UEQ `LAT092-1` — 116 checked nodes
- CASC-J13 UEQ `LAT093-1` — 332 checked nodes
- CASC-J13 UEQ `LAT094-1` — 146 checked nodes
- CASC-J13 UEQ `LAT095-1` — 272 checked nodes
- CASC-J13 UEQ `LAT389-1` — 140 checked nodes
- CASC-J13 UEQ `LAT390-1` — 163 checked nodes

There are zero certification regressions and zero rejection-set changes. The
three remaining rows (`LAT096-1` in CASC-30 and CASC-J13, plus `LAT085-1` in
CASC-J12) advance from substitution-work failure to the existing wire-token
ceiling. This is trusted search-order/witness transport only; every accepted
rewrite is replayed as an exact existing Demodulation node, and no n-ary rule or
wire extension is introduced.

## Addendum 2026-12-24 — exact problem-background AC ancestry

The bridge keeps the V25 direct and cited-parent `ac_superposition` search first.
Only after that path fails may it enumerate commutativity or associativity clauses
from the exact lowered problem input set. Selected omitted premises become
`IndexedInput` nodes at their original problem positions and are replayed through
existing checked Demodulation edges; unrelated synthetic background inputs are
pruned. Once a background input is used, every genuine source proof node must be in
the completed root ancestor closure. A disconnected genuine node therefore
declines the request before the Verus call rather than being hidden by synthetic
node pruning.

The focused ignored bridge regression certifies the omitted-premise case in nine
checked nodes, verifies that an unrelated AC input is pruned, and keeps missing,
forged and genuine-disconnected variants fail-closed. All 38 bridge tests (28
formerly ignored), 375 proof-kernel unit tests, the loaded-job bridge test, the
exact pinned formal gate, and the full direct-Cargo battery pass. The pinned core
remains `5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime
mutations rejected.

The exact implementation/test commit is
`6b05d7edaab290f3af110f1593a4c38b1221316e`, and the release audit binary is
`mrs-proover` SHA-256
`fc431e798e305d86effef211feb79a95e4714300ec6969090805a1e212b7f884`. Raw v26
results are
`docs/results/verus-release-20261224-background-ac-ancestry/audit-v26.tsv`
(SHA-256 `219aa49dcf4d53dafd271f57534950e7726912a2e9386cd76b0e90339e774063`).
The 892-row replay retained 887 strict `VerifiedGood` and the same 5 `Unknown`
rows, used four-way parallelism, and completed with no outer-timeout or exit rows.
Among the 887 strict-`VerifiedGood` rows, v26 is **388 `certified_dag_ir`, 34
`rejected_ir`, 465 `unknown`**, versus v25's 379 / 34 / 474. The nine new
certifications are:

- CASC-30 UEQ `GRP179-2` — 289 checked nodes
- CASC-30 UEQ `LCL109-6` — 327 checked nodes
- CASC-30 UEQ `REL020-2` — 999 checked nodes
- CASC-30 UEQ `RNG009-5` — 229 checked nodes
- CASC-30 UEQ `RNG009-7` — 419 checked nodes
- CASC-J12 UEQ `RNG009-7` — 459 checked nodes
- CASC-J13 UEQ `REL027-3` — 1185 checked nodes
- CASC-J13 UEQ `RNG009-5` — 244 checked nodes
- CASC-J13 UEQ `RNG009-7` — 405 checked nodes

There are zero certification regressions and zero rejection-set changes.
`MVA011-1` remains Unknown because the background-assisted candidate leaves one
genuine original input outside final root closure; the global guard rejects that
adapter path. This is trusted exact-input selection and demodulation-witness
transport only: every accepted premise and transition reaches an existing verified
wire rule, and no n-ary AC rule or wire extension is introduced.

## Addendum 2026-12-24 — exact recorded reflexive demodulation edges

The bridge now retains a producer-recorded `demodulation_steps(...)` transition
even when substitution or definition collapse makes the resulting clause
identical. It does not silently drop that citation: it emits an exact existing
Demodulation node with the target and conclusion equal, binding the cited
reflexive equality through the normal freshening/unifier witness. The compiled
checker replays the no-op edge, so the original parent remains in root ancestry.
Ordinary reflexive equalities are not classified as synthetic or pruned.

The focused ignored bridge regression certifies a trace containing one ordinary
reflexive no-op in seven checked nodes and keeps forged path, equality-parent and
conclusion mutations plus a genuine disconnected leaf fail-closed. All 38 bridge
tests, 376 proof-kernel unit tests, the loaded-job bridge test, the exact pinned
formal gate, and the full direct-Cargo battery pass. The pinned core remains
`5 / 729 / 5 / 5` with all 76 verifier-negative and 57 compiled-runtime mutations
rejected.

The exact implementation/test commit is
`661b7b56f9f726e2b0af45af0c91d7b3fb654a00`, and the release audit binary is
`mrs-proover` SHA-256
`ce484f516c5cfbb28155e9fe05e3c8bdbc6f00ada037f8ad92d38f3a93d2f2b0`. Raw v27
results are
`docs/results/verus-release-20261224-recorded-reflexive-demod/audit-v27.tsv`
(SHA-256 `c1704f3d483a1951793d3fde05bfb53913132a76bc53d1cbf35748f3588a8aa0`).
The 892-row replay retained 887 strict `VerifiedGood` and the same 5 `Unknown`
rows, used four-way parallelism, and completed with no outer-timeout or exit rows.
Among the 887 strict-`VerifiedGood` rows, v27 is **389 `certified_dag_ir`, 34
`rejected_ir`, 464 `unknown`**, versus v26's 388 / 34 / 465. The one new
certification is CASC-30 UEQ `GRP179-3` with 283 checked nodes.

There are zero certification regressions, zero rejection-set changes, and no
other audit-detail changes. This is trusted exact trace interpretation and
witness discovery only: every retained no-op reaches an existing checked
Demodulation node, and no n-ary rule or wire extension is introduced.

## Addendum 2026-12-28 — refreshed cone audit and AVATAR freshening

The refreshed bridge enables host backward-cone slicing by default in
`mrs-proover`, while retaining the compiled Wire-v1 checker's full root-closure
contract on the emitted buffer. Lazy premise inclusion avoids clausifying uncited
library theories, exact producer demodulation certificates are retained, and
AVATAR component clauses are transported in producer-visible literal order. One
compatibility correction freshens variables in an inserted marker complement away
from local component variables before transport. The strict AVATAR validator still
requires disjoint source components, and the reconstructed clause must replay by
an existing checked permutation, alpha or condensation edge.

The exact refreshed replay used the V27 892-row manifest and the same pinned
Wire-v1 runtime. It moved raw totals from **389 certified / 34 rejected / 469
Unknown** to **425 certified / 0 rejected / 467 Unknown**. Strict status remains
887 `VerifiedGood` and 5 `Unknown`. All 389 V27-certified proofs remain certified;
all 34 prior `rejected_ir` rows become `certified_dag_ir`; V27 Unknown rows
CASC-30 UEQ `MVA011-1` and CASC-30 FEQ `LCL518+1` also certify. There are zero
certification regressions, outer exits, or audit timeouts.

All 39 bridge tests, 386 proof-kernel unit tests, the loaded-job bridge test,
full direct-Cargo battery, and refreshed formal gate pass. The latter verifies
`5 / 12 / 729 / 5 / 5 / 3 / 9`, reproduces the Wire-v1 runtime/DAG regressions, and
rejects all 76 verifier-negative plus 57 compiled-runtime mutations. The exact
compatibility implementation/test commit is
`277131e59273e9f1cd344d76b4f15500beed8345`. Raw results are
`docs/results/verus-release-20261228-refreshed-cone-audit/audit-refresh.tsv`
(SHA-256 `46d0202bf39eab5ae5ff2c01686f04d74f2b785ae16919091140ffc569aeff3d`),
and the release audit binary is SHA-256
`70058ba24ca81a3b3b1a888a5b20e31eff9c4f7e8d166fb607d95ea4db506068`.

The 34 rejection transitions are host backward-cone selection, not a relaxation
of the decoded-IR checker: the emitted root cone is fully closed and checked.
Host cone construction/remapping, AVATAR marker-environment construction,
freshening and original TPTP lowering remain trusted. The standalone cone pilot
proves the abstract cone soundness condition only. Wire-v2 remains fail-closed in
production; its 240 V2-only host serializations are not counted as formal
certifications.

## Addendum 2026-12-28 — subsumption pivot weakening

A producer `subsumption_resolution` node can use an active clause that subsumes
the target after the target pivot is complemented without already containing the
complementary active pivot. The bridge now adds that freshly separated literal
through an existing checked Weakening edge, then replays the ordinary checked SR
node. Both original citations remain in the final ancestry with or without cone
slicing. Focused forged-conclusion and genuinely disconnected-buffer regressions
remain fail-closed.

The exact replay of the refreshed 892-row corpus moves **425 certified / 0
rejected / 467 Unknown** to **426 certified / 0 rejected / 466 Unknown**. The
only transition is CASC-J12 FEQ `PUZ078+1`, which now certifies with 356 checked
nodes while retaining both `c93300` and `c469`. All prior certifications, strict
statuses and all other row details are unchanged, with no outer exit or audit
timeout. The same row certifies under `--no-prune`; this adds no Verus rule or
wire extension and does not promote any host-only V2 row.
