# Trusted Host Proof Elaboration and AVATAR Roll-up — 2026-12-28

> **Study only.** This branch-only study records the host transformations that
> elaborate producer AVATAR annotations into Wire-v1 and examines the SAT-root
> roll-up. It adds diagnostic-only observability and a standalone formal pilot;
> it does not change production certification behavior, add a decoded-IR rule,
> change a wire format, or enlarge a resource limit. Static counts and the
> standalone pilot are not production proof certification.

## 1. Executive result

The Verus theorem still begins **after** parsing, lowering and host proof
elaboration. Its conclusion is about the decoded Wire-v1 IR and its supported
inference rules—not about whether a TSTP `avatar_*` annotation was correctly
translated into that IR. In the AVATAR path, the host:

1. runs the strict host-kernel AVATAR structure/SAT gate;
2. aliases split/component/branch wrappers to ordinary clauses;
3. builds a branch-local marker-to-complement environment;
4. erases negative marker literals, freshens replacement variables and
   sometimes condenses duplicate literals;
5. discovers and emits ordinary checked transports/inferences; and
6. searches the resulting AVATAR-ancestor wire clauses for an explicit
   resolution chain to the empty clause.

The generated ordinary resolution chain—not CaDiCaL's `UNSAT` answer and not
the producer's SAT annotation—is what can become the formal empty-root proof.
When a generated request is checked, every materialized chain edge is replayed
by the existing decoded-IR checker.
The host's search is therefore a *proof-discovery* step: failure to find a
chain declines the bridge request; it does not accept the producer proof.
The marker-erasure relation and correspondence with the producer's AVATAR
semantics remain trusted host elaboration.

Static scanning of the 892-row recorded Dec-11 audit found **184
AVATAR-bearing proofs**: 11 strict `VerifiedGood` / `certified_dag_ir`, 168
strict `VerifiedGood` / formal `unknown`, and 5 strict `Unknown` / formal
`unknown`. Across those 184 proofs the TSTP files contain 923,591 split nodes,
85,902 component nodes, 70,644 branch-refutation nodes and 184 SAT roots. The
formal-certified subset accounts for 3,115 splits, 103 components, 58 branch
refutations and 11 SAT roots. None of the 184 parsed SAT roots carried a SAT
trace payload; two roots had no parseable AVATAR SAT metadata at all.

The recorded audit has six strict-good/formal-unknown failures at AVATAR
roll-up nodes. At default `max_comparison_steps=200,000`, five searches end by
queue exhaustion after their inner resolvent search depletes its shared fuel;
one hits the outer per-resolvent fuel check. The diagnostic does not conflate
those cases. None reaches the 4,096-clause state ceiling. All six still fail
closed with the existing “no supported AVATAR marker-erasure resolution chain”
error.

## 2. Scope, data identity and evidence classes

The study starts at base commit
`8102adcc0994c144a1288ae42a3d669b296d54b3`, on
`study/proof-elaboration-avatar-2026-12-28`. The reference audit is
`docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv`
(SHA-256 `69dfccacc6c1f132326e610fbf13bcc6edc341ebea9d3881cd3f6e0810349330`).
It contains 892 headerless data rows: 887 strict `VerifiedGood`, 5 strict
`Unknown`, 426 `certified_dag_ir`, 466 formal `unknown`, and 0 `rejected_ir`.
The census refuses a proof whose source byte length differs from its audit row;
the run checks all 892 proof files, including the 708 rows outside the AVATAR
cohort.

The AVATAR static census reads the archived proof files from
`/mnt/data/EDLA/campaign-casc-{30,j12,j13}-20261211/certification/proofs/mrs-starexec`
and problem-file sizes from `/mnt/data/EDLA/problems/<edition>/<DIV>/`. The
recorded `audit_harness` itself defaults to problem files under
`/mnt/data/EDLA/TPTP-v10.0.0/Problems/<domain>/`. The separate edition-staged
problem trees were deliberately used for the six focused diagnostic replays:
they reproduce the archived AVATAR roll-up nodes, whereas substituting the raw
v10 library can fail earlier in the bridge. Thus the six-case diagnostic is a
focused host replay, **not a rerun of the 892-row release audit**. Explicit
problem paths also make `expected_leaf_source()` return `None`; formula and
problem-leaf matching still execute.

`source-corpus.sha256` binds all 892 archived proof texts (including those
without AVATAR annotations) and the 184 edition-staged main problem files used
for problem-size measurements. The six diagnostic rows include the exact
proof/problem hashes and
the resolved include paths with their content hashes. The complete 892-row
audit is retained as the classification reference; this study did not rerun or
recertify all 892 rows. The distinction is intentional:

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| Recorded audit TSV | Historical strict/formal classifications and exact recorded details | A clean-HEAD or independently repeated full-campaign result |
| Static AVATAR census | Producer annotation counts and source-proof parent-closure sizes | Strict validity, Verus replay, or actual emitted wire-node counts |
| Six saturation diagnostics | Current host bridge outcome/reason on six archived node cases at the default bound | A formal proof, a source-to-wire correctness theorem, or a new coverage score |
| `avatar_rollup_pilot.rs` | Three small Boolean/one-step resolution facts checked by pinned Verus | Production AVATAR rule certification or a proof of host marker erasure |
| `certified_dag_ir` rows | Existing audit's Verus result for the generated decoded IR DAG | Certification of TPTP parsing, lowering, host elaboration, or the archived proof text as such |

## 3. Mathematical transformation ledger

The row-wise ledger is
[`docs/results/proof-elaboration-avatar-20261228/transformation_ledger.tsv`](../../results/proof-elaboration-avatar-20261228/transformation_ledger.tsv).
The central clause transformation can be stated precisely. A lowered clause
is a multiset-like vector of signed atoms. For a clause `C`, marker environment
`E`, and freshening mode `f`, the host operation `erase_avatar_markers(C,E,f)`
does the following:

* An ordinary literal is retained unchanged.
* A negative, nullary predicate recognized as an AVATAR marker `m` is removed
  and replaced by the stored literals in `E[m]`, retaining each replacement
  literal's stored sign; every other literal is retained with its original sign.
* A positive AVATAR marker outside the split-clause case is an error, and a
  negative marker absent from `E` is an error.
* If `f` is true, all variables occurring in replacements for markers
  referenced by `C` receive a common deterministic fresh renaming above the
  maximum variable ID in `C` and in those replacements.
* If `C` referenced at least one marker, the expanded vector is condensed by
  deleting exact syntactic duplicate literals only; it does not merge
  unifiable/alpha-variant literals. If no marker was referenced, the function
  returns the original vector without condensation.

This is a trusted syntactic elaboration, not an equality proven by Verus.
Freshening avoids local `VarId` capture; condensation and every later
transport are replayed as their own existing checked IR rules where they are
materialized. The choice of the environment and its relation to the original
TSTP proof is still outside the theorem.

### Split and component construction

For the currently lowered `source_raw` split clause (after any earlier
definition substitution), `ordinary_mask` numbers its non-marker literals in
source order. For branch `i`, let `I_i` be the annotation's assigned literal
indices. The host constructs a replacement from (a) marker literals already
on the source clause and (b) ordinary source literals whose index is not in
`I_i`, then erases inherited markers under the source environment without
freshening. It stores the result as the replacement for that branch's SAT
marker. The split node itself aliases its already-lowered source parent; it
does not emit a new `avatar_split` wire rule.

At a component node, the raw producer clause is erased under that environment
with freshening enabled. If it differs from the aliased split-parent clause,
the host must find one of three checked transports: literal permutation,
alpha permutation, or condensation. A failed witness or unsupported clause
fails closed. The host chooses the witness; the decoded-IR checker replays the
selected edge.

### Ordinary branch steps and branch roots

For each ordinary node, the host merges marker environments from its parents
in parent order using first-wins insertion. It erases markers from the raw
conclusion, registers the resulting signatures and performs the original
rule-specific lowering. All generated resolution, first-order resolution,
weakening, condensation, permutation and other supported edges must pass the
existing IR rule checker. `avatar_branch_refutation` carries the validated
context and aliases its one false parent; the host does not add an AVATAR
branch rule to Wire V1.

### SAT root

The strict host preflight validates SAT-root metadata against the checked split
and branch contexts. If a bound FRAT/LRAT trace is present, it replays that
trace; otherwise it reconstructs the Boolean split/context clauses and asks
CaDiCaL. This is a host-side gate and is not a Verus theorem. In this census,
no parsed AVATAR SAT root had a trace payload, and two roots lacked parseable
SAT metadata.

When a SAT root has no explicit resolution witness, the bridge gathers
synthetic wire nodes in that root's own source-DAG ancestor closure, sorts and
deduplicates their indices, and runs shortest-clause-first resolution
saturation. The bounded search tries exact propositional resolution and
freshened first-order resolution. It uses shared fuel
`min(max_comparison_steps, 2,000,000)` and a 4,096-clause frontier. On an
empty-clause discovery, `compact_resolution_chain` retains only the ancestors
of the final step and remaps step indices; the bridge materializes those steps
as ordinary `Resolution` / `FirstOrderResolution` nodes. A supplied explicit
witness takes this search out of the path: the bridge validates its syntax,
parents and pivots, computes any first-order unifier, and replays the resulting
chain through those same ordinary inference kinds. In either path, the empty
root is eligible for checking by the decoded-IR proof-DAG theorem; failure to
find or replay a chain returns no bridge request.

The strict SAT gate and the formal roll-up have different jobs. A CaDiCaL
`UNSAT` answer alone is not the formal proof. For the 11 AVATAR-bearing
`certified_dag_ir` rows, the recorded formal result means the generated
ordinary decoded-IR DAG was accepted; every one of those rows has no recorded
SAT trace payload.

### Invariants and residual trust

**Locally checked or enforced:** branch indices are unique/in-range, component
literal assignments cover the source clause without overlap, components pass
the strict disjointness check, inherited context agrees with the parent,
component metadata names the actual split/marker, branch false roots are false
under their context, SAT-root metadata references validated split and branch
nodes, marker errors fail closed, component transports are existing checked
rules, and the emitted resolution DAG must reach a checked empty root.

**Still trusted by the host:** TPTP parsing and include selection; AST lowering
and symbol/variable ID assignment; the relation of producer split metadata to
the lowered source clause; construction and first-wins propagation of marker
environments; marker erasure and freshening; candidate/witness selection;
SAT-manifest/trace plumbing; saturation order and chain discovery;
synthetic-node classification, pruning and parent-index remapping; and wire
serialization/process handling. A correct rule replay after elaboration does
not prove that the elaboration preserved the original TPTP proof's meaning.

No new AVATAR wire rule is introduced. No SAT trace, producer marker, or
`avatar_*` node kind is sent to the Verus core. The final formal theorem remains
relative to the exact decoded input clauses and rules, as specified in
[`formal/superposition-checker/ASSURANCE.md`](../../../formal/superposition-checker/ASSURANCE.md)
and [`supported-rules.json`](../../../formal/superposition-checker/supported-rules.json).

## 4. Static AVATAR census

The table contains 184 AVATAR-bearing rows among all 892 audit rows:

| Edition / division | EPU | FEQ | FNE | Total |
|---|---:|---:|---:|---:|
| CASC-30 | 2 | 38 | 29 | 69 |
| CASC-J12 | 0 | 45 | 26 | 71 |
| CASC-J13 | 0 | 24 | 20 | 44 |
| **Total** | **2** | **107** | **75** | **184** |

There are no AVATAR-bearing rows in UEQ or ICU in this recorded cohort.

| Recorded strict/formal class | Proofs | Split nodes | Components | Branch roots | SAT roots |
|---|---:|---:|---:|---:|---:|
| `VerifiedGood / certified_dag_ir` | 11 | 3,115 | 103 | 58 | 11 |
| `VerifiedGood / unknown` | 168 | 827,908 | 77,125 | 63,722 | 168 |
| `Unknown / unknown` | 5 | 92,568 | 8,674 | 6,864 | 5 |
| **All AVATAR rows** | **184** | **923,591** | **85,902** | **70,644** | **184** |

The 11 recorded `VerifiedGood / certified_dag_ir` AVATAR proofs are CASC-30
FNE `LCL370+2`, `LCL373+2`, `LCL390+2`, `LCL403+2`; CASC-J12 FEQ
`SWC258+1`, `SWV237+1`; and CASC-J13 FNE `CSR113+30`, `CSR113+4`,
`CSR114+8`, `LCL373+2`, `LCL390+2`.

Across all AVATAR rows, the split annotations assign 3,439,632 source
literal positions to components. The source proof-DAG ancestor closure rooted
at the AVATAR SAT roots contains 2,429,711 producer nodes in total (median
3,510.5, max 120,550); this is a **source TSTP closure count**, not a count of
the final emitted wire DAG. All 184 AVATAR rule nodes are in the counted SAT
root closures. There are no unreachable AVATAR rule nodes in this static
walk; the 184 traversals also found no duplicate formula names and no
unresolved parent references in those SAT-root closures.

All split, component and branch annotations parsed in the census. Two SAT
roots—the repeated CASC-30 and CASC-J12 FEQ `KRS133+1` rows—have no parseable
AVATAR SAT metadata; their recorded formal unknown is an earlier arity-ceiling
failure (`axiom_32`, predicate arity 3). The other 182 roots have metadata but
no SAT trace. There are zero producer-carried AVATAR SAT trace clauses, bytes
or original IDs in this cohort.

`avatar_census.tsv` retains per-proof annotation counts, rule totals, metadata
completeness, SAT payload fields, source-closure size, and audit detail.
`avatar_classification.tsv` and `avatar_exposure.tsv` are convenient views of
that same population; `cohort.tsv` is its exact key/class selection from the
recorded audit.

## 5. Six bounded roll-up failures

The six recorded diagnostics exercise the no-witness fallback with the
recorded `VerificationLimits::default()` fuel of 200,000; they do not raise
limits or alter acceptance. `parent_count` is the number of candidate
synthetic wire clauses given to saturation. `clause_count` includes original
candidates and generated nonduplicate clauses. “Resolver fuel depleted” means
an inner `find_all_resolvents` call consumed the shared fuel down to zero; that
helper may return partial/empty results without propagating an error. “Outer
fuel exhausted” means the subsequent per-resolvent acceptance check itself
failed. Hence zero fuel does not imply the outer `FuelExhausted` outcome.

| Edition / problem | Node | Parents | Clauses | Generated steps | Active | Final fuel | Inner fuel depleted | Outcome |
|---|---|---:|---:|---:|---:|---:|---|---|
| CASC-30 `KLE071+1` | `c11667` | 2,416 | 2,416 | 0 | 2,416 | 0 | yes | queue exhausted |
| CASC-30 `SWV199+1` | `c1863` | 350 | 671 | 321 | 166 | 0 | yes | outer fuel exhausted |
| CASC-30 `SWW963+1` | `c58503` | 208 | 327 | 119 | 327 | 0 | yes | queue exhausted |
| CASC-J12 `SEU387+1` | `c3504` | 859 | 1,285 | 426 | 1,285 | 0 | yes | queue exhausted |
| CASC-J12 `SWW963+1` | `c22075` | 50 | 1,464 | 1,414 | 1,464 | 0 | yes | queue exhausted |
| CASC-J13 `SYN077+1` | `c3012` | 1,146 | 1,677 | 531 | 1,677 | 0 | yes | queue exhausted |

No case hit the state ceiling. Five cases consumed all inner fuel and then
exhausted the pending queue because no returned resolvent reached the outer
acceptance check; `SWV199+1` generated a candidate step but failed the outer
fuel check. Each request ends with the same fail-closed bridge error. These
measurements are explanation of a bounded host search, not evidence that a
producer SAT proof is invalid.

The diagnostic API is explicitly opt-in. Normal production calls use the
same `Option<Vec<ChainStep>>` decision path without allocating observations.
Focused tests cover success, queue exhaustion, inner fuel depletion, outer
fuel exhaustion, the state ceiling, and recording a successful SAT-root
roll-up. They compare the diagnostic result's success/failure with the
production wrapper and preserve the existing AVATAR forged/missing-branch
regressions.

## 6. Standalone formal pilot

`formal/superposition-checker/avatar_rollup_pilot.rs` is included in
`formal/superposition-checker/verify.sh` and checked by the pinned Verus
release. It proves:

1. In a two-marker abstraction, if `p | q`, `C_p | ~p`, and `C_q | ~q` all
   hold under a Boolean valuation, then `C_p | C_q` holds.
2. If both parent clauses of a selected binary resolution step are false,
   every literal in the corresponding resolvent is false.
3. The two-branch SAT instance `(p | q) & ~p & ~q` is unsatisfiable.

The isolated pilot produced **3 verified, 0 errors** with the pinned Verus
toolchain. It is an abstract semantic illustration, not a new production rule
or proof of the host bridge. It does not verify the marker parser, nullary
predicate recognition, source literal-index partition, `erase_avatar_markers`,
variable freshening/renaming, inherited environment merge, producer-parent
mapping, generated Wire DAG construction, SAT trace binding, or root-DAG
selection. Those remain in the trusted boundary above. The full strict gate
passed with Rust `1.100.1` and Verus `0.2026.12.06.d8ac11a`: 729 first-order
core checks, all strict-module checks (including the pilot), reproducible
runtime/DAG regressions, and the mutation gate (`76` verifier mutations plus
`57` compiled-runtime mutations) passed. The full log, including timings and
the actual executable hash, is stored with the artifacts.

## 7. Making AVATAR reconstruction more explicit and checkable

The current endpoint already has a valuable separation: an untrusted search
must return a concrete ordinary resolution chain, and the decoded-IR checker
replays the chain. Improving the proof interface should preserve that
fail-closed design rather than treating a SAT status or producer rule label as
a certificate.

| Option | Change | Benefit | Remaining trust / cost |
|---|---|---|---|
| **A — diagnostic elaboration record** | Emit a sidecar with source node IDs, each marker replacement, freshening map, selected parent pair/pivot/unifier, derived clause, and final compacted-chain remap. | Makes the current host search reproducible and failures inspectable; no wire or certification change. | Still entirely diagnostic/trusted host data; not itself a proof. |
| **B — explicit ordinary proof witness** | Persist or accept the exact ordinary resolution/first-order-resolution chain as a witness and replay it through existing rules, without rerunning host saturation for that certificate. | Removes heuristic search from the proof-generation path for a supplied chain; decoded-IR certification remains unchanged. | Source marker erasure and producer-to-wire correspondence remain trusted. A raw FRAT/LRAT trace is not a substitute unless it is bound to the same clauses and assumptions. |
| **C — proof-carrying bridge elaboration** | Add a separate elaboration certificate: source-clause identity, complete disjoint partition, marker-to-complement clauses, variable renaming, literal-origin map, context lineage and exact ordinary inference witnesses. Independently validate each relation before producing ordinary wire nodes. | Turns the trusted derivation into a bounded, inspectable witness; supports mutation tests at every AVATAR mapping boundary while retaining the existing IR calculus. | The validator is still host Rust unless its checks are moved into Verus; TPTP syntax/lowering remains trusted. |
| **D — native formal AVATAR calculus** | Extend decoded IR with checked split/component/branch/SAT rules, including a formal relation from split markers to source components and a checked SAT proof object. | Can bring marker semantics and roll-up under the formal theorem instead of elaborating them away. | Largest scope: prove variable/partition/context semantics, bind SAT proof clauses to first-order components, validate trace or a proof DAG, then revise the assurance inventory and supported-rules manifest. |

The study's recommended sequence was A for measurement, then B/C as
compatibility-preserving proof-carrying input, and only then evaluate D. The
existing FRAT/LRAT replay
path demonstrates how a SAT proof can be bound to an exact clause manifest;
however, an LRAT proof of the Boolean abstraction alone does not prove that
host marker erasure or source-clause partitioning was correct. The final
ordinary resolution chain is the closest existing artifact to an explicit,
checkable roll-up and should remain the acceptance witness.

**Bounded B slice on this branch.** The host bridge now accepts
`avatar_resolution_chain([step(Left,Right,LeftPivot,RightPivot), ...])` or
`avatar_resolution_steps([res(Left,Right,LeftPivot,RightPivot), ...])` on an
`avatar_sat_refutation` node. It replays each selected pivot against the
current root's own AVATAR source-DAG ancestor closure, computes any
first-order unifier itself, and materializes the resulting ordinary
resolution/first-order-resolution chain. A malformed or invalid supplied
witness fails closed; heuristic saturation remains the fallback only when no
witness is present. Every emitted edge is still replayed by the existing
decoded-IR checker. This changes neither Wire-v1 nor the formal rules and does
not verify marker erasure, environment construction, or source-to-wire
correspondence. The six-row saturation artifact remains a host-search baseline;
it does not measure witness coverage or establish certification of those six
failures, the 184-proof cohort, or any archived campaign.

## 8. Reproduction and artifact map

The artifact regeneration script uses shell, Rust and `awk` (no Python):

```sh
nix develop -c bash docs/results/proof-elaboration-avatar-20261228/regenerate.sh
```

It builds two branch-only `mrs-proover` examples; scans the 892 recorded rows
and parses only AVATAR-bearing proof files; reproduces the census and six
default-limit diagnostics; validates classifications, metadata completeness,
source audit counts and proof-byte identities; and writes SHA-256 manifests.
It does not run the full `mrs-proover` certification pipeline or invoke Verus;
the six-case host diagnostic does execute the bridge's AVATAR structure/SAT
preflight before measuring marker-erasure roll-up. The examples can be run
separately after building:

```sh
nix develop -c cargo build --release -p mrs-proover \
  --example avatar_elaboration_census --example avatar_saturation_diagnostic

# See the checked-in regenerate.sh for the complete roots and arguments.
```

| Artifact | Contents |
|---|---|
| `docs/results/proof-elaboration-avatar-20261228/cohort.tsv` | 184 exact audit rows selected for the AVATAR census |
| `.../avatar_census.tsv` | Per-proof static producer annotations and source proof-DAG exposure |
| `.../avatar_classification.tsv` | Compact per-proof class and AVATAR node counts |
| `.../avatar_exposure.tsv` | AVATAR occurrence totals by formal/strict class |
| `.../saturation_diagnostics.tsv` | Six host saturation outcomes and input hashes |
| `.../summary.tsv` | Audit identity, classifications, aggregate counts, source-closure distribution |
| `.../transformation_ledger.tsv` | Step-by-step host transformation/invariant/trust ledger |
| `.../source-corpus.sha256` | Hashes for all 892 archived proofs and 184 edition-staged main problems |
| `.../source-identities.sha256` | Relevant Rust, formal, harness and audit input identities |
| `.../artifact-hashes.sha256` | Hashes for generated TSVs, source manifests, this report and available evidence logs |
| `.../census.log` | Date, base/branch, input roots, tool versions, binary hashes, timings and command summary |
| `.../verus-verification.log` | Full pinned Verus strict-gate run (including the pilot) |

The external problem roots and campaigns are not vendored. The proof corpus,
measured main problem files, and focused include hashes are recorded; reproduce
the same paths or provide corresponding local roots through the script's
`CAMPAIGN_ROOT`, `EDITION_PROBLEMS_ROOT`, `AUDIT_TSV` and `VERUS` environment
variables. The formal guarantee remains limited to decoded IR. The host bridge,
TPTP lowering, marker erasure and root construction remain trusted.
