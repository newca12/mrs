# Lazy input closure and transformation provenance — 2026-12-31

> **Study only.** This branch is based on `28b5700fc5eb1a1487f7918a6d3a0d9e44ab16a4`.
> It does not change production verification semantics, accepted formal rules,
> Wire v1/v2, checker dispatch, clausification, resource limits, or default
> inclusion behavior. Its Rust examples are synthetic diagnostics and a
> read-only static census bounded by audit rows and proof bytes. Problem and
> include-source bytes still have no aggregate loader cap. Neither the census
> nor a successful host request proves original TPTP-to-wire fidelity.

## Executive result

The host bridge has a **lazy, citation-sensitive input-selection policy**, not
a closed representation of every parsed problem formula. CNF inputs and goal
roles are admitted unconditionally; FOF premises are admitted through direct
name citation, original-name provenance fallback, a role-compatible anonymous
citation, or (only when a superposition-like proof rule appears) a narrow
uncited-FOF AC-shape prefilter. The resulting clauses are then filtered by the
Wire-v1 fragment and may be further pruned to the generated DAG's indexed-input
ancestry.

Proof-leaf binding and bridge binding are related but distinct. The strict
kernel returns an original problem-formula position after source, role, and
bounded formula-equivalence checks. Named lookup prefers a top-level formula
name and consults a formula's original-name source annotation only if **no**
top-level formula has that name. Duplicate names are existential candidates,
not unique identifiers. `file(_,unknown)` uses role plus full formula
equivalence. The bridge normally consumes the strict position, but its
host-only alternative search can try another encodable strict-matching
candidate if the primary position has no lowered input.

The historical 892-row audit is correctly parsed as **892 headerless rows**:
887 strict `VerifiedGood`, 5 strict `Unknown`; formal-shadow 426
`certified_dag_ir`, 0 `rejected_ir`, and 466 `unknown`. A `clausified premise has
no clauses` result is a bridge-preflight failure, not proof rejection and not
by itself evidence of a closure defect. Across those 202 recorded rows, the
failure may reflect zero generated clauses or a representational filter; the
class overlaps other first-failure classes and cannot be attributed to lazy
selection alone.

The 15 synthetic diagnostic rows exercise direct-name matching and mismatch,
original-name fallback and shadowing, anonymous matching and mismatch,
role-compatible and role-incompatible leaves, a duplicate-name candidate set,
an exercised alternative encodable alignment, uncited CNF-vs-FOF selection, a
cited two-clause FOF premise, a strict-valid arity-3 premise blocked by Wire v1,
and uncited FOF commutativity with and without the superposition-rule prefilter.
With the freshly built pinned Wire-v1 runtime, the rows report 11 strict
certifications and 4 strict rejections; 10 host requests succeed and 5 fail
before a formal request can be certified. The ten host-positive generated DAGs
are `certified_dag_ir`; the other five are formal-shadow `Unknown` due to
adapter preflight failure. There are no `rejected_ir` results in this fixture
set. These are formal results
about generated decoded DAGs only, **not proofs that the host translated the
original TPTP text correctly**.

## Evidence classes and reproduction

All outputs are under
[`docs/results/input-closure-provenance-20261231/`](../../results/input-closure-provenance-20261231/).
The named reproduction entry point is:

```sh
bash docs/results/input-closure-provenance-20261231/regenerate.sh
```

It uses the recorded audit plus external, read-only Dec-11 campaign and
edition-staged problem trees under `/mnt/data/EDLA`, resolves staged includes
with the supplied TPTP-v10 tree, runs the diagnostics, and writes hashes and
the census caps. It builds the pinned runtime if the configured executable and
sidecar do not exist; set `FORCE_BUILD_RUNTIME=1` to rebuild an existing path.
`FORMAL_BIN`, `FORMAL_BUILD_LOG`, `AUDIT_TSV`, `ARCHIVE_ROOT`,
`EDITION_PROBLEMS_ROOT`, `TPTP_ROOT`, `MAX_PROOF_BYTES`, and
`MAX_TOTAL_PROOF_BYTES` can override the defaults. The default census cap is
512 KiB per proof and 16 MiB of proof text total; the audit parser first
interleaves edition/division cohorts so the byte budget is not spent on the
first audit block alone. It records skipped oversized/budget-exceeding rows.
No proof or problem archive is copied into the repository.

| Evidence | Path | Establishes | Does not establish |
|---|---|---|---|
| Recorded audit | `docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv` | Historical strict/formal classifications and bridge first-failure details for 892 rows | Fresh certification on this study branch or end-to-end TPTP fidelity |
| Regenerated static proxy | `input_closure_census.tsv`, `input_closure_summary.tsv` | Formula/citation/role candidate counts, mirrored selection triggers, safe-shape FOF clause-count estimates, and recorded-detail overlap for the bounded sample | Exact per-run bridge trace for the archive, formal source fidelity, or formal certification |
| Synthetic | `input_closure_diagnostic.tsv`, `input_closure_diagnostic_summary.tsv`, `input_closure_trace.tsv` | Current strict result, host request outcome/profile, trace-derived selected formula count, per-formula/leaf trace, and optional formal-shadow verdict for the embedded examples | Archived-corpus completeness or a theorem about TPTP source translation |
| Formal build evidence | `formal-runtime-evidence.json`, `formal-runtime-build.log`, `source-identities.sha256` | Pinned runtime build identity and exact sidecar/binary hashes | Independent build attestation or source-to-wire correctness |
| Proposed | This report's F2/F4 sections | Bounded checked contracts and dependency-ordered slices | Implemented or verified production behavior |

The static census deliberately does **not** call the private bridge lowering
maps. The pre-existing `diagnostic_dag_request_profile` API returns only a
request/profile and AVATAR observations, not per-premise selection or skip
maps; the census therefore labels role/name candidate counts as candidates,
not strict bindings. The new additive
`diagnostic_dag_request_profile_with_input_trace` API exposes those details for
explicit diagnostic callers only. The synthetic trace rows exercise that API;
the 389-row static census remains a mirror, not a bulk traced run. The trace
contains formula positions, source annotations, trigger reasons, clausified /
wire-supported / filtered counts, provisional and post-prune input positions,
successful or failed strict-to-bridge leaf alignment, alternative-candidate
use, and background-AC candidate/selection/root-use flags. Its source path and
original-name fields come from AST annotations plus the resolved formula
ordinal, not a content-digest-bound include-edge identity. A regression checks
that the opt-in trace API returns the same request bytes and node count as the
ordinary `dag_request`; other regressions check selected-but-pruned CNF versus
unselected FOF, selected zero clauses versus arity-filtered clauses, strict
formula index 0 versus bridge alternative index 1, and an uncited AC input
reaching root ancestry. Production request functions pass `None` and do not
populate trace records. The census's simple FOF clause estimates use
`mrs-proover::lower` plus `mrs-cnf`, a separate lightweight lowerer rather than
the exact verified-bridge lowering. A zero-clause estimate is not a closure
diagnosis; complex shapes are marked unestimated.

## Current contract trace

### Input loading, includes, and source identity

`mrs-proover::load::{load_with_problem,load_text}` resolves the linked problem,
recursively resolves include edges, applies each include's selected-name list
to that target, and appends included formulas to the problem AST. The retained
`IncludeSourceIdentity` records including/requested/resolved/canonical paths,
selection names, and a source SHA-256. `strict::input_identity` includes those
identities. The self-check path can instead consume snapshots captured during
preparation, avoiding a second read of selected include files.

The current preparation/self-check plumbing is split across `src/pipeline.rs`,
`src/include.rs`, `src/coordinator.rs`, `crates/mrs-proover/src/strict.rs`, and
`crates/mrs-proover/src/load.rs`: preparation lowers the main formulas before
include resolution, optionally captures each selected include edge/source,
and the private self-check request later reconstructs the loaded problem from
the original main text plus those snapshots. The loader appends imported
formulas after the main formulas and clears the include directives before the
bridge. This reduces check-time include-file reopening, but does not prove that
the parser, source-selection resolver, lowering pass, or snapshot handoff
refines the same bytes. Existing loader limits are 64 active include levels
and 1,024 include files; the support ledger records no per-file or aggregate
include-byte ceiling. The census's 16 MiB budget caps proof text only; it is
not a hard bound on selected problem/include-source memory.

These are useful runtime provenance controls, not F2 theorems. Path resolution,
initial byte acquisition, filesystem authenticity/races, parser behavior,
selection application, AST lowering, and the relation between the resulting
formulas and formal inputs remain trusted Rust behavior. The include identity
is edge/source metadata; it is not a verified per-formula origin manifest or a
formal proof that selected clauses refine the source bytes.

### Lazy inclusion and skip reasons

`mrs-proof-kernel/src/verus.rs` first builds a proof DAG and scans every proof
formula's `file(...)` annotation into three role-indexed sources:

1. direct citations for names found among the problem's top-level formula
   names;
2. original-name/provenance citations only when that top-level name is absent;
3. anonymous citation roles for the literal name `unknown`.

For each problem formula, the bridge's ordinary inclusion condition is:

* CNF input, `conjecture`, or `negated_conjecture` role;
* a role-compatible anonymous citation;
* a role-compatible direct-name citation; or
* a role-compatible cited original name from the formula's own file annotation.

Problem roles outside the bridge's premise/conjecture/negated-conjecture set
fail closed, and unresolved include directives are rejected before request
lowering; they are not classified as ordinary lazy-premise skips.

If none applies, a non-CNF FOF premise is skipped. CNF entries are still
lowered even when uncited; however, unused indexed inputs may later be pruned.
This means “scanned/included” and “present in the final root-closed request”
are different observables.

The special uncited-FOF path is gated first by the **proof-rule-name
heuristic** `superposition | paramodulation | paramodulate | paramod |
ac_superposition`. Then an AST prefilter recognizes only exact quantified
commutativity/associativity equality shapes. Selected clauses still have to
pass `classify_ac_axiom` before entering `background_ac_inputs`. A later
fallback searches AC/demodulation variants and emits existing checked nodes;
unused synthetic background nodes can be pruned. If that path is used, every
genuine original node must remain in the final root closure or the bridge
fails with `background AC replay leaves a genuine disconnected node`.

This is a completeness heuristic, not a soundness axiom: any emitted input
still originates in the problem AST, and the generated DAG is checked against
the supplied input vector. But the selection predicate, AC classification,
host search, synthetic ancestry, pruning, and source-to-vector link are not
proved from original bytes.

For selected CNF premises, bridge-specific `supported_clause_versioned`
rejects unsupported clauses and records an empty `input_indices` vector with
`ArityCeiling` or `UnencodableCnf`. For selected FOF premises/conjectures, the
host lowerer and `mrs_cnf::clausify` may produce **zero, one, or many** clauses;
unsupported Wire-v1 clauses are filtered and the skip record may be
`ArityCeiling` or `ZeroClauses`. The latter also covers “uncited FOF was never
selected,” so that enum alone is not a semantic reason. If a cited, non-clausal
FOF proof leaf binds to several clauses, the bridge emits one `IndexedInput`
per clause and tracks the group so unused siblings can be pruned without
pruning the entire leaf. A cited leaf with no indexed clause fails preflight;
the diagnostic distinguishes an arity-filtered premise from an actual
zero-clause estimate when the host recorded that reason.

### Leaf names, roles, and alignment

`leaf_matching::verify_leaf_impl_filtered` checks the expected file source
path first. When a job is bound through the proof header, that path is the
header's problem source; an explicit problem override makes the stale header
path non-authoritative (`expected_leaf_source() == None`) while name, role, and
formula matching remain active. For `unknown`, the matcher existentially searches role-compatible problem
formulas and requires full bounded formula equivalence. For a named source, it
searches all same-top-level-name formulas; any one role/formula match suffices.
Only if there is no top-level formula with that cited name does it search
formula annotations whose original source name matches. Thus a wrong
same-named formula shadows an otherwise matching original-name annotation.
`roles_compatible` allows proof `Plain` or premise roles to match a problem
premise or `NegatedConjecture`; other roles must match exactly. Formula
comparison may return `Inconclusive` on its budget, not a mismatch.

The strict checker returns the original positional premise index. The host
bridge normally uses that position to refer to its lowered `input_indices`
entry. If it is empty, `find_alternative_encodable_premise` can search another
candidate using the same name/provenance/role/formula relation while filtering
for a nonempty index set. This is a trusted host-side alignment fallback; it
does not change strict-kernel acceptance and is not exposed as a public
strict-binding map. A positional kind-21 decoded input proves only membership
at the supplied decoded input index, not the original TPTP source/name/role.

### FOF-to-CNF and transformation ancestry

`lower_annotated` plus `mrs_cnf::clausify` is the production adapter path for
FOF problem formulas. Conjectures are negated before clausification. The bridge
aliases `fof_nnf_transformation`, `skolemisation`/`skolemize`, and
`negated_conjecture` nodes to the parent's clause set; `cnf_transformation`
selects a candidate from the source clause set and emits checked identity or
other supported transport nodes. A FOF source can map to a set of input indices,
not a unique clause. Generated definitions, source-to-clause mapping, symbol
IDs, clause filtering, candidate selection, and ancestry tracking remain
trusted host transformations.

`mrs_proof_kernel::classify_ac_axiom` is a public shape classifier used in the
study to describe AC forms. `mrs-proover::lower` is not the verified bridge's
exact lowerer and is used only for safe-shape static estimates, never as
certification evidence.

### Strict, host-request, and formal-shadow status

The strict Rust kernel checks the input proof using its own TPTP/FOF semantics.
`dag_request` / `diagnostic_dag_request_profile` synthesize host Wire-v1
requests. `check_tptp_dag` may then report `CertifiedDagIr`, `RejectedIr`, or
`Unknown`. A bridge/preflight failure is `Unknown`; it is not a rejection by
the formal theorem. The Verus theorem checks the decoded IR DAG and exact
indexed-input membership in the supplied vector. It does not establish that
the vector is the selected closure, that an input index came from the cited
TPTP formula, or that a clausification/normalization transform preserved the
original FOF meaning.

The fresh runtime was built with:

```sh
nix develop .#verus -c bash formal/superposition-checker/build-runtime.sh \
  /tmp/opencode/mrs-verus-checker
```

The build used pinned Verus `0.2026.12.06.d8ac11a`, Rust
`1.100.1-x86_64-unknown-linux-gnu`, 4 physical cores / 4 Verus threads, and
reported 729 verified items, zero errors. Runtime SHA-256:
`b24df0275bda9f3aa3f522ef7d8784d0e21aa338f17ff4d049e2d8e7f8c125a3`;
Verus executable SHA-256:
`e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`.
The adjacent evidence sidecar reports source commit `28b5700f` and
`source_dirty=false` for the formal source set. This fresh runtime is only used
for the synthetic Wire-v1 shadow rows; the archived 426/0/466 classifications
remain recorded baseline data, not a fresh 892-proof formal replay.

## Recorded baseline and regenerated measurements

The audit TSV has 10 tab-separated columns, no header, and 892 rows. Its
recorded counts are:

| Scope | Metric | Count | Evidence |
|---|---|---:|---|
| recorded audit | strict `VerifiedGood` | 887 | recorded |
| recorded audit | strict `Unknown` | 5 | recorded |
| recorded audit | formal `certified_dag_ir` | 426 | recorded |
| recorded audit | formal `rejected_ir` | 0 | recorded |
| recorded audit | formal `unknown` | 466 | recorded |
| recorded audit | “clausified premise has no clauses” detail | 202 | recorded; overlaps representation causes |
| recorded audit | interpreted/distinct/numeric/larger-arity term | 127 | recorded |
| recorded audit | unsupported definition form | 55 | recorded |
| recorded audit | predicate arity ceiling | 34 | recorded |
| recorded audit | wire-token ceiling | 6 | recorded |
| recorded audit | clause-width ceiling | 3 | recorded overlap flag |
| recorded audit | AC-superposition / AC-normalization detail | 10 | recorded overlap flag |
| recorded audit | other first-failure details | 42 | recorded primary residual |

Primary detail counts are not all mutually exclusive: width and AC are
overlap flags. The `other` residual comprises unsupported ordinary
superposition/paramodulation, AVATAR marker-erasure, transport, AC-superposition,
demodulation, AC-normalization, first-order resolution, and substitution-depth
failures. A no-clause result can overlap representation limits; it is not
evidence that selection omitted a premise.

### Synthetic diagnostics

The exact row-wise output (including input hashes, strict detail, host request
detail, and formal-shadow detail) is in `input_closure_diagnostic.tsv`. A compact
reading of the positive/negative controls:

| Fixture behavior | Strict | Host request | Formal shadow | Observation |
|---|---|---|---|---|
| direct top-level name | certified | 3 nodes / 46 tokens | certified DAG | exact name/formula case |
| same name, wrong formula | rejected | error | unknown | formula mismatch is not converted into shadow rejection |
| original-name fallback | certified | 3 / 46 | certified DAG | no top-level `cited_ax`; annotation original name matches |
| top-level name shadows original-name fallback | rejected | error | unknown | named formula exists but has wrong formula |
| anonymous `unknown` formula match | certified | 3 / 46 | certified DAG | role + formula match |
| anonymous mismatch | rejected | error | unknown | no anonymous formula match |
| premise role matches problem negated-conjecture role | certified | 3 / 46 | certified DAG | allowed assumption-role mapping |
| same name/formula but incompatible role | rejected | error | unknown | role is still authoritative |
| duplicate top-level name, one match | certified | 3 / 46 | certified DAG | duplicate names are existential candidates |
| strict FOF match has zero clauses; same-name CNF alternative is encodable | certified | 5 / 85 | certified DAG | trace records strict index 0, bridge index 1, alternative flag true |
| uncited CNF versus uncited non-AC FOF | certified | 3 / 46 | certified DAG | trigger model counts unused CNF, omits unused FOF; final DAG prunes unused input |
| cited FOF `p(a) & q(a)` | certified | 7 / 131 | certified DAG | two source clauses are used in a single refutation |
| cited FOF arity-3 premise | certified | error: all clauses arity-filtered | unknown | strict proof is valid; Wire-v1 bridge cannot encode premise |
| uncited commutativity plus `superposition` | certified | 10 / 307 | certified DAG | one AC candidate is admitted by the rule prefilter and needed by the host replay |
| uncited commutativity without superposition-like rule | certified | 3 / 46 | certified DAG | AC candidate is not admitted; proof does not depend on it |

`input_closure_trace.tsv` is generated by the new opt-in bridge trace API. In the
CNF/FOF contrast it records the unused CNF as selected with a provisional input
position that is absent after final pruning, while the uncited non-AC FOF is
`NotSelected`. The duplicate-name alternative fixture records strict formula
index 0 and bridge-selected index 1. The AC fixture records the background
candidate, clause selection, and input in root ancestry. These are host
observations: the formally checked result is still only the generated DAG, not
a source-to-clause proof for the original FOF commutativity axiom.

### Bounded archive census

The audit contains 892 proof files. The read-only static census parsed **389**
of them (43.6%) under a 16 MiB total proof-text cap and 512 KiB per-proof cap,
interleaved round-robin by edition/division. It skipped 106 proofs above the
per-proof cap and 397 more after the total-byte budget was reached. It consumed
16,775,981 proof bytes. The separately generated archive inventory confirms
334 / 307 / 251 proof files for CASC-30 / J12 / J13 and 614,111,501 proof-text
bytes total. This is a bounded census sample, not a full parser pass or
recertification of the archive.

| Regenerated static proxy over the 389-row sample | Count | Interpretation |
|---|---:|---|
| Parsed proof formulas / `file(...)` citations / leaf citations | 81,657 / 5,708 / 5,708 | Static parse counts |
| Direct-name leaf citations / original-name fallback / anonymous | 5,708 / 0 / 0 | This sample used direct names; no fallback or anonymous leaves observed |
| Role-compatible direct candidate entries / zero-role candidates / multi-candidate leaves | 5,708 / 0 / 0 | Name/role candidates only; not formula-equivalence matches |
| Problem formulas including loaded include formulas | 3,267,075 | 1,724,374 CNF + 1,542,701 FOF |
| Include source edges | 426 | Each parsed proof's resolved loader edges |
| Unconditional CNF trigger / goal-role trigger / direct-name trigger | 1,724,374 / 465 / 5,708 | Overlapping formula-level triggers |
| Anonymous-role / original-name / uncited-background-AC trigger | 0 / 0 / 4 | Background AC is the modeled rule-prefilter + shape candidate |
| Uncited non-AC FOF premise skips | 1,538,568 | Static selection mirror; not the private bridge skip vector |
| Selected FOF / safe-clause-shape estimate | 4,133 / 2,117 | `mrs-proover::lower` + `mrs-cnf`, restricted safe shapes |
| Estimated safe-shape zero / one / many clause FOFs | 0 / 2,056 / 61 | Zero count is only for the restricted estimate; complex rows are not expanded |
| Complex FOF shapes left unestimated | 2,016 | No unbounded general clausification in the census |
| Selected CNF / FOF nonbinary-shape candidates | 250,652 / 903 | Separate lightweight lowerer; not exact bridge skip reasons |
| Duplicate problem-name formulas / duplicate-name groups / citations to duplicates | 2 / 1 / 0 | No duplicated cited name in this sample |

`input_closure_summary.tsv` keeps full-audit recorded classifications/details
separate from the 389-row static sample aggregates. The sample counters
distinguish inclusion triggers, representation-shape proxies,
original-name/role candidate counts, safe zero/one/many-clause estimates, and
duplicate-name ambiguity. The audit table retains every recorded 892-row
result; the parsed sample does not claim per-proof strict binding or bridge
selection internals.

The census leaf columns measure role-compatible name/provenance candidates
only, not formula equivalence; a strict verdict alone returns no leaf-index
map. The new bridge trace records strict/bridge indices only for explicit
diagnostic requests. FOF
zero/one/many counts cover only selected formulas that reduce to a safe
conjunction-of-literals/clauses shape. Complex FOF rows are marked
`fof_complex_unestimated`; no general expansion is run. AC candidate counts
are shape/heuristic selection proxies. The new trace also records whether a
candidate's input reaches the background-AC ancestry for one diagnostic run;
this is not a formal source-to-clause proof, and the original
`DagRequestProfile` remains unchanged.

The recorded cohort is 892 proof files across CASC-30/J12/J13, totaling
614,111,501 proof-text bytes from the audit and approximately 841 MB on disk.
`archive-inventory.tsv` re-counts the read-only staged trees; the census
validates each parsed proof's byte length against its recorded audit row and
emits a SHA-256 per parsed proof and main problem. The census is not a replay of
all 892 strict proofs or formal DAGs.

The associated read-only TPTP-v10 path inventory found 27,053 `.p` files
(9,041,319,450 bytes; largest 278,765,564 bytes) and 2,414 `.ax` files
(1,044,530,563 bytes; largest 477,265,781 bytes). These are filesystem
inventory facts, not parsed formula counts: this study did **not** parse the
entire approximately 10 GB TPTP library. The parser-based sample follows only
include edges reachable from the selected edition-staged problems.

## Proposed checked contracts

### F2 — original bytes, selected closure, and exact input binding

F2 should establish a checked relation, not merely a trustworthy-looking
metadata record:

1. **Immutable closure package.** Inputs are the exact main-problem bytes plus
   an ordered include-edge package. Each edge binds the including source
   identity, requested path, selected names, resolved source bytes/hash, and
   the exact formulas imported from that source. Filesystem authenticity and
   acquisition are either an explicit trusted boundary or replaced by a
   caller-provided immutable byte package; never silently reopen a source
   after preparation.
2. **Formula identity survives selection.** Give each formula a stable source
   identity `(source_digest, include_edge_ordinal, formula_ordinal)` alongside
   top-level and original names, role, and dialect. Duplicate names remain
   distinct identities. Name/provenance resolution returns a set of exact
   identities or a checked ambiguity result; names alone are not keys.
3. **Exact clause provenance.** Every decoded indexed input either refines an
   exact source CNF clause, or has a checked F4 transformation object that
   maps one source formula identity to the ordered clause set. Clause ordinal,
   role, symbol signature, and generated-symbol provenance are part of that
   mapping. The formal theorem may accept a refutation using a subset of the
   problem closure, but every used input must be justified by this relation.
4. **Selection is not a soundness premise.** Omitting irrelevant premises is
   allowed if every used clause is justified and the checked DAG refutes those
   clauses. If an API promises exact selected-closure identity or reproduces
   strict matching, then the omitted/selected set itself must also be bound;
   do not infer it from final DAG node counts after pruning.
5. **Explicit fail-closed distinctions.** Missing source, top-level-name
   shadowing, role mismatch, formula mismatch, undecided comparison, zero
   clausification, representation filtering, and unselected FOF are separate
   outcomes. A budget/unsupported representation is not proof rejection.

### F4 — FOF transformation provenance and conservative extension

F4 must not assert that a host clausifier's output is “the FOF meaning.” Its
contract should separate transformations:

* NNF and propositional equivalences preserve the formula in the same
  signature; each checked step relates exact source and target ASTs.
* Skolemization is a satisfiability-preserving transformation into a fresh
  expanded signature, not same-signature logical equivalence. Freshness,
  variable scope, dependency arguments, and the direction needed by
  refutation must be explicit.
* Definitional/Tseitin CNF introduces fresh predicates with a model-extension
  or conservative-extension theorem. Every definition symbol is fresh for the
  exact selected closure and its emitted clauses are linked to that definition.
* Clause extraction, tautology/duplicate simplification, and clause ordering
  preserve the specified satisfiability relation. The proof carries a
  transformation DAG from one source-formula identity to zero/one/many exact
  clauses; an empty output set is not silently treated as a proved input.
* A refutation can consume any checked subset of that clause set, but the
  indexed-input positions must bind to the exact clause ordinals and retain
  ancestry through all FOF transformation nodes.

### Dependency-ordered implementation slices

Each slice below is a proposal, not evidence that the theorem/invariant
already exists. Initial byte acquisition and OS/filesystem authenticity remain
explicit trusted assumptions unless a slice takes caller-owned bytes directly.
The pilot caps are local proof-size bounds, not proposed replacements for
production resource limits.

#### F2-A — Caller-owned closure package and identity manifest

* **Exact fragment:** A caller supplies one main byte string plus an ordered
  vector of include members. Each member contains its source bytes, parent-edge
  ordinal, requested path string, and selected formula names. For the pilot,
  accept only UTF-8 restricted CNF/include syntax, at most 4 MiB total source
  bytes, 16 include edges, include depth 8, 100,000 source statements, 64
  literals per clause, formula/term depth 64, and binary/nullary symbols;
  namespaces and filesystem reads are absent from the verified function. A
  `SourceFormulaRef` is
  `(source_member_ordinal, formula_ordinal, role, name, byte_span)`; a digest
  is retained as audit metadata but identity is the supplied bytes/ordinal,
  not hash collision resistance.
* **Expected theorem/invariant:** Parsing emits only in-bounds, non-overlapping
  source spans; every emitted formula ref points into exactly one supplied
  member. The member/edge vector is immutable for the checker invocation.
  Selection metadata cannot add a source member or invent a formula span.
* **Trusted assumptions:** The caller's byte vector is the object being
  checked. Filesystem reads, path canonicalization, initial digest computation,
  and authenticity of a producer's claimed source remain outside this slice.
* **Positive tests:** Main-only CNF input, one selected include, nested include
  edges within caps, repeated source names at distinct ordinals, and a stable
  manifest round trip.
* **Negative tests:** Mutate a source byte after manifest construction, forge
  an offset/span, omit or add an include edge, select a missing name, create a
  cycle, exceed edge/depth/byte caps, or supply an unsupported namespace.
* **Outside scope:** Production Winnow/TPTP parsing, FOF semantics, actual OS
  include resolution, unbounded archive sizes, and the proof DAG.

#### F2-B — Checked include selection and formula import

* **Exact fragment:** The same bounded package, with include directives that
  select exact CNF formula names; whole-file selection is also allowed. Import
  order is the specified edge traversal order followed by source formula
  order. The selected closure contains no FOF transformation.
* **Expected theorem/invariant:** Every imported formula corresponds to exactly
  one selected formula ref from the target member; no unselected formula is
  imported. Repeated include edges remain distinct edge identities even if
  they name the same source member. A missing/extra edge or selection mismatch
  fails closed rather than changing the closure silently.
* **Trusted assumptions:** Source-member bytes are caller supplied as in
  F2-A. If a host resolves paths to bytes before constructing the package,
  that resolver and path authenticity remain trusted.
* **Positive tests:** Nested selected includes, two selections from one file,
  whole-file include, duplicate names from different members, and deterministic
  merge ordering.
* **Negative tests:** Wrong selection name, selection applied to the wrong
  edge, omitted/extra nested edge, path identity collision, cycle, and changed
  source bytes with an unchanged external manifest.
* **Outside scope:** Runtime filesystem snapshots, symlink/race handling,
  unsupported TPTP dialects, and full library traversal.

#### F2-C — Exact citation coverage for restricted CNF leaves

* **Exact fragment:** Proof leaves and source members use the bounded CNF
  clause grammar, with proof roles `plain` or premise roles and source roles
  for which `FormulaRole::is_premise()` is true or exactly
  `negated_conjecture`. Support `file(source,name)` for direct top-level names,
  original-name fallback only when no top-level name exists, and `unknown` as
  a role-compatible exact-clause search. Formula comparison is a bounded CNF
  literal-multiset match with a variable bijection, charged to a 200,000-step
  comparison budget; no FOF equivalence or general AC search.
* **Expected theorem/invariant:** For every accepted leaf, emit a
  `LeafBinding` witness to a stable `SourceFormulaRef`. The checker verifies
  source policy, role compatibility, and exact bounded clause equivalence.
  Duplicate names are not collapsed: any accepted candidate carries its own
  formula ordinal. A failed comparison, absent source, role mismatch, and
  undecided budget are distinct outcomes.
* **Trusted assumptions:** The F2-A/B source-span and selected-formula claims;
  any host path label used as the expected source remains a caller premise.
* **Positive tests:** Direct-name match, original-name fallback with no
  top-level collision, anonymous exact match, duplicate-name group with one
  matching member, accepted premise-to-negated-conjecture role mapping, and
  literal/variable reordering within the bounded CNF relation.
* **Negative tests:** Wrong formula under a direct name, top-level name
  shadowing a matching original-name annotation, no anonymous match, role
  mismatch, changed file source, and budget exhaustion reported as undecided.
* **Outside scope:** FOF leaf matching, quantified equivalence, existential
  logical equivalence, conjecture clausification, and arbitrary input names
  without a source identity.

#### F2-D — Compose source identity with decoded indexed inputs

* **Exact fragment:** Direct source CNF clauses of arity at most two and width
  at most 64; each checked IR input is one source clause with one stable
  formula/clause ordinal. Reuse the existing kind-21 zero-parent indexed-input
  check.
* **Expected theorem/invariant:** The composition states that every used
  `IndexedInput(i)` has zero parents, its decoded clause equals the exact
  source clause at the `LeafBinding` position, and every proof leaf binding
  used by the false-root ancestry is represented by that same position. An
  irrelevant source formula may be omitted if every used input is justified.
* **Trusted assumptions:** Wire acquisition/process I/O and any host symbol
  interning not yet refined by the source parser; the existing decoded-IR
  theorem itself remains the authority for inference replay.
* **Positive tests:** One-clause refutation, duplicate source names with
  explicit ordinals, and a refutation using a proper subset of the selected
  closure.
* **Negative tests:** Swap the input index, mutate the clause but keep the
  index, add an unbound input, give an input a parent, use a missing source
  ordinal, and retain a disconnected genuine proof node.
* **Outside scope:** FOF-generated clauses, non-binary terms, definitions,
  arithmetic, and default checker dispatch.

#### F4-A — Quantifier-free FOF provenance without new symbols

* **Exact fragment:** One source formula built from uninterpreted binary or
  nullary atoms with `~`, `&`, and `|`; no quantifiers, interpreted/numeric or
  distinct-object terms, or generated definition symbols. Pilot caps are 256
  formula nodes, 1,024 distribution steps, clause width 64, and 256 output
  clauses; a cap hit is inconclusive, not a result.
* **Expected theorem/invariant:** The ordered clause set is equivalent in the
  same signature to the exact source formula. Every output clause carries the
  source formula ref and clause ordinal; zero clauses are accepted only with
  a proved tautology/true case, not as “no input.”
* **Trusted assumptions:** F2 source bytes/AST identity. No TPTP-to-formal
  equivalence is inferred from calling the production `mrs_cnf` function.
* **Positive tests:** A disjunction to one clause, `p & q` to two unit
  clauses, parenthesization variants, and a tautology whose clause set is
  empty for the expected semantic reason.
* **Negative tests:** Delete one conjunct's clause, flip a literal, forge a
  symbol, return zero clauses for a non-tautology, exceed the output cap, or
  mismatch the source ordinal.
* **Outside scope:** Quantifiers, Skolemization, Tseitin definitions,
  interpreted arithmetic, and the production parser.

#### F4-B — Skolemization as an expanded-signature satisfiability step

* **Exact fragment:** Prenex `forall* exists*` FOF over the F4-A matrix, with
  at most 16 universal and 16 existential binders, matrix size 256 nodes, and
  term depth 64. Each existential receives one fresh Skolem function whose
  arguments are exactly the preceding universal variables; constants are the
  zero-argument case.
* **Expected theorem/invariant:** The source and Skolemized matrix are
  equisatisfiable in the stated signatures, not logically equivalent in the
  original signature. Freshness, variable scope, argument order, and the
  model-extension/projection direction needed for refutation are explicit.
* **Trusted assumptions:** Classical first-order semantics over a nonempty
  carrier and any witness-selection/choice principle required by the formal
  model-extension proof; source formula identity comes from F2.
* **Positive tests:** `forall X exists Y. p(X,Y)` maps to `p(X,f(X))`, a
  constant Skolem for a closed existential, and multiple existential
  witnesses with their proper universal dependencies.
* **Negative tests:** Omit a dependency argument, add an out-of-scope variable,
  capture a bound variable, reuse a source symbol, change the Skolem clause,
  or use a symbol fresh only in one include but colliding elsewhere.
* **Outside scope:** Arbitrary quantifier alternation/miniscoping, higher-order
  formulas, and implementation-specific Skolem naming as a proof of freshness.

#### F4-C — Definitional CNF as a model extension

* **Exact fragment:** One bounded quantifier-free FOF source with a single
  explicitly introduced Tseitin predicate `d` (arity at most two) for one
  selected subformula `ψ`; the emitted clauses encode `d <=> ψ` plus the
  asserted polarity. Source size is at most 256 formula nodes, definition
  clauses at most 256, and clause width at most 64.
* **Expected theorem/invariant:** For every model of the original signature,
  there is an expanded interpretation of fresh `d` satisfying the definition
  clauses, and any satisfying expanded model projects to a model of the
  asserted source. Definitions are conservative/model-extending, not silently
  accepted as arbitrary new axioms.
* **Trusted assumptions:** F2 source identity and the prior F4-A formula
  semantics; the definition symbol supply must be related to the entire
  selected closure.
* **Positive tests:** Nested conjunction/disjunction with one fresh
  definition, model extension/projection checks, and exact output-clause
  provenance.
* **Negative tests:** Colliding fresh symbol, missing definition direction,
  wrong polarity, omitted definition clause, or a definition detached from
  the source formula.
* **Outside scope:** Unbounded definitional expansion, arbitrary Skolem
  interplay (until F4-B is composed), and production clausifier correspondence.

#### F4-D — Multi-clause lineage and root ancestry

* **Exact fragment:** A single FOF source mapped to an ordered group of at
  most 256 F4-A/B/C-verified clauses; each clause has a source formula ID and
  ordinal. A refutation may use multiple clauses from the group.
* **Expected theorem/invariant:** Each indexed input maps to the exact clause
  ordinal and a checked transformation DAG; unused siblings can be pruned
  only when another member of that same leaf group is in root ancestry. A
  whole disconnected source leaf is retained/rejected, not silently erased.
* **Trusted assumptions:** Source identity and the F4-A/B/C transformation
  theorems; wire request serialization remains trusted until separately
  refined.
* **Positive tests:** `p & q` with a root using both clauses, a case with one
  unused sibling, a duplicate source name with distinct ordinals, and
  end-to-end indexed-input ancestry.
* **Negative tests:** Swap clause ordinals, remove a used clause, prune an
  entire disconnected leaf, forge a transformation parent, or leave a genuine
  unrelated node disconnected.
* **Outside scope:** Arbitrary proof-certificate discovery, unsupported
  encodings, and default certification-policy changes.

#### F2/F4-E — Explicit background-AC accounting

* **Exact fragment:** Unit binary commutativity/associativity source clauses
  with exact source refs; first direct CNF AC axioms, then FOF AC formulas only
  after F4 clause provenance. No new AC inference rule is introduced.
* **Expected theorem/invariant:** Every generated AC support node names an
  exact indexed input and formula/clause origin; if used, it is in the false
  root's ancestry. No context axiom is implicit. Unused synthetic candidates
  may be pruned only under the existing root-closure rule. The superposition
  rule-name prefilter may remain a completeness heuristic, but it must not
  create an untracked premise.
* **Trusted assumptions:** Proof rule labels, candidate ordering, AC
  classification before it is verified, background-variant discovery, and
  host pruning remain trusted. The existing decoded-IR checker validates the
  emitted ordinary inferences, not the prefilter's completeness.
* **Positive tests:** Uncited commutativity needed by a superposition fixture,
  the same axiom explicitly cited, associativity, and an unused AC candidate
  pruned without removing a used source.
* **Negative tests:** Missing AC source, wrong operator symbol, malformed
  commutativity/associativity shape, candidate admitted without a qualifying
  proof-rule trigger, wrong source ordinal, and a disconnected genuine
  original node.
* **Outside scope:** Completeness of the rule-name heuristic, arbitrary
  AC-aware superposition, new AC calculus rules, and FOF-origin soundness
  before F4 has established the source-to-clause relation.

These contracts are proposed; no standalone F2/F4 module or production path
was added here.

Existing F2 artifacts remain separate slices with different evidence levels:
the identifier-span, bounded lexer, annotated-CNF syntax/parser, and
single-axiom wrappers are verified standalone helpers; kind-21 indexed-input
membership is a decoded-IR theorem; strict-matched premise position is a
runtime-checked host binding; include snapshots are implemented/pending
verification. None establishes a production TPTP parser/include/source-byte
refinement. No external ATP/CaDiCaL solve, main prover search, benchmark, or
competition campaign was run. Synthetic host requests do exercise the bridge's
bounded certificate and AC-variant discovery.

Those standalone status labels are from the existing formal-evidence ledger
and their cited F2 reports; this study adds no standalone formal pilot and
extends none of their claims. The census, selection mirror, transformation
analysis, and new diagnostic program are not formally verified.

## Remaining heuristics and trusted steps

The following are still outside a verified original-TPTP-to-DAG theorem:

* original file acquisition, canonical-path resolution, include search order,
  recursive selection application, snapshot capture/serialization, and
  filesystem race/authenticity;
* TPTP parsing, dialect/role interpretation, source annotation parsing,
  main/include AST merge, proof-DAG parent-name resolution/topological order,
  formula and symbol IDs, and input identity;
* direct-name/provenance/anonymous candidate-map construction, duplicate-name
  existential policy, role matching, strict leaf formula comparison, and the
  bridge's alternative encodable-candidate search;
* lazy FOF inclusion policy, the rule-name AC prefilter, FOF AC AST-shape
  prefilter, actual host lowerer/clausifier, Wire-v1 arity/term filtering,
  zero/many clause grouping, and source-to-clause ancestry;
* certificate discovery, AC/background-AC variant search, equality
  orientation, witness selection, synthetic-node marking, pruning, remapping,
  and wire-v1 serialization;
* subprocess execution, runtime binary/sidecar provenance, build-tool chain,
  and the host process boundary. Verus proves its decoded-IR theorem under its
  model and the pinned verification toolchain; it does not verify the Rust
  adapter or TPTP parser.

The Rust strict kernel is an independent executable checker, not a Verus
theorem. The census's mirrored selection predicate and lowerer-based shape
counts are static diagnostic proxies. The formal-shadow fixture certifies only
the generated IR for host-positive cases. `Unknown` remains distinct from
`RejectedIr`, and neither a host request nor a recorded archive count is
promoted to production certification.

## Scope and verification

No changes were made to `main`, `first_order_core.rs`, Wire v1/v2, checker
dispatch, production verification semantics, accepted rules, clausification,
or resource limits. No push was performed.

| Check | Result | Wrapper / note |
|---|---|---|
| `cargo check` | passed | `nix develop .#default -c cargo check` |
| `cargo clippy --all -- -D warnings` | passed with no warnings | `nix develop .#default -c ...` |
| `cargo fmt --all --check` | passed | `nix develop .#default -c ...` |
| `cargo test --workspace` | passed | `nix develop .#default -c ...`; explicitly ignored runtime-only tests remain ignored |
| Pinned Verus runtime build | 729 verified items, zero errors | `nix develop .#verus -c bash formal/superposition-checker/build-runtime.sh ...`; 4 Verus threads |
| Synthetic diagnostics | 15 rows passed embedded expectations | 11 strict-certified / 4 rejected; 10 host requests succeeded and their generated DAG shadows certified; 5 adapter preflight errors remain shadow `Unknown` |
| Bounded census regeneration | passed | 389 parsed rows under caps; remaining rows explicitly counted as skipped |

The synthetic formal-shadow results certify generated decoded DAGs only. The
census, selection mirrors, and F2/F4 proposals are not formally verified, and
the archived 426/0/466 classifications are recorded rather than a fresh
full-corpus formal replay.
