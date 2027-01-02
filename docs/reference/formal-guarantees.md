# Actual formal guarantees

Reviewed 2026-11-23, starting from `bd04ae44`; updated 2027-01-02 for the
actual-IR root-cone slice. This is the source-derived
assurance inventory, not a benchmark score. Read it together with the normative
[Verus assurance note](../../formal/superposition-checker/ASSURANCE.md),
[support manifest](../../formal/superposition-checker/supported-rules.json), and
[implementation roadmap](../research/formal-assurance-roadmap.md).
The machine-readable [claim ledger](formal-claims.json) binds headline claims to
source symbols, dispatch, manifest assertions, gate logs and exact regression
corpus identities. Its generated [current evidence summary](formal-evidence.md)
is checked by `mrs-tools audit-formal-claims`; neither file is a self-authenticating
attestation or an expansion of the theorem's scope.

## Bottom line

**MRS is not an end-to-end formally verified theorem prover.** It has:

1. a proof-producing, heuristic Rust search engine;
2. a separate **ordinary Rust** proof/model kernel with runtime checks and
   adversarial regression evidence;
3. a Verus-verified **decoded-IR** inference/DAG checker, verified wire decoding
   and decimal tokenization, explicitly invoked through a **trusted TPTP bridge**;
4. standalone mathematical lemmas not all connected to that executable DAG path.

These are different assurance levels. A checked proof does not prove search
completeness; a Verus theorem about decoded clauses does not verify the input
parser; tests and accepted archives are not universal soundness proofs.

## Which result did the user actually request?

| Mode / result | What is checked | What it does **not** establish |
|---|---|---|
| Ordinary `mrs problem.p`, `Theorem` / `Unsatisfiable` | Search finds a candidate refutation and may emit a TSTP proof. | Strict acceptance is not required by default; no end-to-end formal guarantee. Proof output can also be omitted by output limits. |
| `mrs --self-check problem.p` (default; `--no-self-check` opts out) | Refutation candidates pass the ordinary strict kernel before theorem output; failure, inconclusive checks and late candidates fail closed. | The kernel, parser, preparation and coordinator are not Verus-verified. This flag does not invoke the Verus artifact. |
| `mrs-proover --strict proof.p` | Full ordinary-kernel replay against a loaded problem/include closure. | Not a formal proof of that Rust implementation; not the broader competition-mode policy. |
| Ordinary `Satisfiable` / `CounterSatisfiable` | Separate bounded ground/EPR routes, with checked grounding/closure or finite-model evidence; heuristic saturation is demoted. | Not whole-engine completeness. Some ground-closure results carry no emitted model. |
| Model result under `--self-check` | A present finite certificate is independently evaluated against the original problem and conjecture polarity; unsupported/incomplete input cannot earn model credit. | A missing model is not silently replaced by a formal model theorem: supported ground-closure witnesses may still supply the claim. Neither route is Verus-verified. |
| `mrs-proover --verus-shadow PATH --verus-sha256 HASH proof.p` | Ordinary strict verdict plus separate formal IR evidence. | Formal Unknown does not suppress a successful strict verdict; `production_certification=false` remains explicit. |
| `mrs-proover --verus-gate PATH --verus-sha256 HASH proof.p` | Both strict replay and the supplied, hash-checked formal runtime must accept. | TPTP parsing/lowering and host certificate/witness discovery remain trusted. Literal/alpha-permutation transports are replayed as kind-19/kind-20 nodes; equality and other unsupported conclusion transports remain separate or fail closed. This is not direct formal certification of arbitrary original TPTP bytes. |
| Competition / ATP-assisted verifier | Broader step checks, external ATPs and the proof-wide assumption/AVATAR gate. | Not strict-kernel-only verification, not Verus certification, and not independent when a diagnostic invokes MRS search itself. |

Sources: `src/main.rs`, `src/coordinator.rs`,
`crates/mrs-search/src/strategy.rs`, `certified.rs`, `certified_sat.rs`,
`crates/mrs-proover/src/{strict,verify}.rs`, and
`crates/mrs-proof-kernel/src/{lib,model,verus}.rs`.

## 1. Machine-checked semantic results

### Main decoded-IR theorem

`formal/superposition-checker/first_order_core.rs` defines terms, atoms, literal
sequences, interpretations, valuations and simultaneous substitutions. Its
`certify_dag` postcondition is:

> `certify_dag<D>` returning `Certified` implies `dag_inputs_unsatisfiable<D>`: no well-formed interpretation
> satisfies every supplied input clause under universal closure.

The executable API takes syntax/certificates/bounds, not a supplied model or a
Boolean asserting semantic validity. Proof induction uses the actual cited
parents. It checks exact input membership, an empty root, topological parents,
unique node identities and root-ancestor closure. The bounded reverse closure
walk marks a root cone in `RootClosureResult` (capped by
`MAX_ROOT_CLOSURE_NODES = 1_048_576`) and charges initialization, cursor visits,
parent-edge processing and coverage to the shared work counter; production
acceptance requires every received node to be marked, so disconnected nodes
cannot be silently dropped to obtain a formal positive result. The actual-IR
theorem `validated_proof_dag_cone_has_no_model` proves soundness for the marked
backward-closed cone over real decoded nodes and their executable local
validation. This is stricter than the ordinary Rust kernel, which checks extra
nodes but permits harmless unused ones. Host root selection, cone construction
and slicer remapping remain trusted and are not covered by this theorem; the
abstract `cone_slicing_pilot.rs` result remains separate.

A local `AcceptedStepIr` result is conditional validity preservation from the
supplied parent clauses. It does not establish that those parents follow from
a loaded original problem or that a full refutation exists. Only the whole-DAG
contract establishes unsatisfiability of the supplied decoded input set.

**Carrier qualification matters.** At the audit baseline, semantic domains were
`Set<u64>` and values were `u64`: only finite machine-bounded carriers were
represented. That theorem alone was not an unrestricted first-order no-model
theorem. The first repair changed the main semantics to **`ISet<int>`**, with
mathematical integer values and unchanged `u64` syntax identifiers. It admits
arbitrarily large finite and countably infinite domains. An infinite successor
model and values above `u64::MAX` are explicit semantic regression obligations.
The next F1 slice parameterizes `Interpretation<D>`, `Valuation<D>`, semantic
evaluation, local replay, DAG induction and certification by **arbitrary carrier
type `D`** and nonempty `ISet<D>` domains. No numeric, ordering, `Copy`, `Clone`
or Rust `Eq` bound is assumed. Verus's datatype-recursion admissibility is
declared explicitly; it is not a domain-cardinality restriction. The proof is
generic, not obtained by embedding every model into integers or assuming a
Löwenheim–Skolem theorem. The dated follow-up records the complete gate result.

The native wire shim instantiates the generic functions with `int` solely for
code generation; semantic values/models are never executable arguments or wire
fields. The generic verified core and regression aggregation also compile/run
with a nonnumeric enum and `ISet<int>` as denotation types. This removes the
hard-coded semantic carrier limit, **not** the trusted TPTP/model-signature
lowering boundary or the compiler/erasure TCB.

Equality is identity on the semantic carrier. Function/predicate interpretations
are total; functions return carrier elements. Valuations are total and range
over the nonempty domain. Names/variable IDs are syntax, not domain elements.
The calculus uses a simultaneous **one-step** substitution; it does not require
an MGU, recursive substitution closure, KBO/LPO maximality, or target-variable
rigidity to justify individual steps.

Denotations are **model values**, not syntax IDs or an implementation of TPTP
integer arithmetic. The integer-successor, nonnumeric and powerset examples
are ghost semantic witnesses, not runtime model generators or new search
algorithms.

### Verified executable rule families

| Rule family | Formal contract / dispatch |
|---|---|
| Superposition | Independent checked parent freshening, a common substitution that equates the selected terms, whole-parent instantiation, checked target position and exact resolvent; `accepted_replay_preserves_validity`. |
| Nullary and exact-atom resolution | Complementary pivots, one occurrence deleted per parent, exact ordered residual contexts; equality pivots may be symmetric. |
| First-order binary resolution | Checked standardization apart and common pivot unifier; exact two-parent resolvent; `standardized_first_order_resolution_sound`. |
| Equality resolution | Negative equality becomes reflexive under the supplied substitution; exact deletion/instantiation. |
| Clause factoring / equality factoring | Checked polarity/equality premises, common substitution and exact retained/introduced literals. |
| Subsumption resolution | Checked standardized matching of active literals into the flipped target; exact target deletion, without arbitrary target instantiation. |
| Weakening | Explicit literal inclusion from the parent into the conclusion. |
| Demodulation | A cited positive unit equality, checked matching/substitution/path and exact replacement; chains are elaborated to binary nodes. |
| Instantiation / condensation | Simultaneous instance of the parent, with checked inclusion into the conclusion for condensation. |
| Reflexivity / excluded middle / tautology | Checked universally valid clauses; zero-parent introductions are supported, as are declared legacy one-parent annotations. |
| Transitivity / symmetry | Checked equality orientation/chaining and unchanged residual literals. |
| Congruence | A checked nonempty unary/binary single-hole function context, including unchanged siblings and symbols. |
| Literal-permutation normalization | One-parent, exact-literal reordering with checked forward/inverse occurrence-index witnesses; the work-metered kind-19 DAG node preserves duplicate multiplicity. |
| Alpha-renaming plus literal-permutation normalization | A one-parent kind-20 node replays a bounded sequence of bijective variable transpositions, then checks both literal-occurrence maps and exact literals under the shared work meter. |

The support manifest and [rule contract](../../formal/superposition-checker/RULE_CONTRACT.md)
are authoritative for exact premises. The currently dispatched syntax supports
variables/constants/unary/binary functions, predicates of arity 0–2 and equality.
It does not silently admit arbitrary arity, interpreted arithmetic, typed or
higher-order semantics, AC reasoning, FOF Skolemization or AVATAR.

### Standalone results and retired pilots

- `same_clause_permutation_with_work` checks forward/inverse literal-index
  witnesses and preserves duplicate occurrences. Its semantic theorem proves
  validity preservation, and the DAG/wire checker dispatches it as a
  one-parent kind-19 node under the shared work meter. The adapter can emit this
  node for exact-ID literal-order transports, including normalized conclusions;
  host witness discovery remains unverified, but the witness is replay-checked.
- `same_clause_alpha_permutation_with_work` applies a bounded sequence of
  variable transpositions, then invokes the same occurrence-preserving literal
  comparator. The kind-20 checker is work-metered and its semantic theorem
  composes each transposition's inverse proof with literal-permutation validity.
  The adapter emits this node for alpha/permutation transports on input leaves,
  `copy`/`clausify` edges and inference conclusions. The finite permutation
  discovery and serialization are trusted host computations; an incorrect
  witness cannot be accepted by the decoded-IR checker. Equality orientation
  remains a separate transformation.

The support manifest marks `superposition_checker.rs` and
`variable_superposition.rs` as **retired verified prototypes**. Their narrow
machine-value theorems remain checked as regression examples, but neither pilot
is active support or dispatched by the generic DAG/wire checker. They are not
the arbitrary-carrier theorem. `target_rigidity.rs` remains a separate
binding-domain policy proof, not a theorem that target rigidity is necessary for
superposition soundness.

## 2. Verified representation and resource properties

The **formal runtime**, not the host bridge, verifies wire-v1 tags, counts,
recursive decoded structures and command dispatch. Its decimal tokenizer proves
unsigned-value/byte-span correspondence, digit limits and checked accumulation.
Unknown tags, malformed/trailing fields and exhausted bounds cannot certify.

The caller-owned work counter is carried across structural preflight,
root-ancestor closure, input comparisons, node validation and nested supported
rule replay. It cannot be replenished by a later phase/node. Closure marking
stores at most `MAX_ROOT_CLOSURE_NODES = 1_048_576` bools; the shared-ancestry
fixture has 8 nodes and 8 parent edges, with exact closure work `3*N + E = 32`
and one-short failure at 31. Exact/one-short cutoff and counter-reset/charge-
removal mutations exercise these obligations. These are **checker-defined work
units**, not CPU instructions, wall-clock time, heap allocation totals or a
proof of OS resource containment. The decoder remains separately bounded until
a future checked cumulative decode-plus-replay contract; decode bounds and the
replay meter are distinct contracts.

Source: `wire_*`, `check_wire_tokens`, `*_with_work` and `certify_dag_with_work`
in `first_order_core.rs`. Acquiring input bytes, encoding requests, process I/O,
runtime response formatting and watchdog cleanup remain ordinary host code.

## 3. Ordinary Rust checks: useful, but not formal theorems

The strict kernel is a separate inference implementation: it does not depend
on `mrs-search`, `mrs-calculus` or `mrs-unify`. It **does** share `mrs-core`,
`mrs-tptp`, `mrs-cnf`, `mrs-arithmetic` and CaDiCaL-related infrastructure with
the workspace. “Independent kernel” does not mean an independent parser,
compiler, operating system or every preprocessing library.

Runtime contracts include:

- loaded leaf/source/formula/role matching, unique proof names, resolved parents
  and cycle detection; duplicate problem names use existential exact matching;
- original positive conjectures cannot justify the final contradiction;
  negation must be checked and tied to the original conjecture, and unsupported
  roles/multiple positive conjectures fail closed;
- fresh Skolem/definition scopes and supported conservative CNF transformations;
- independent supported first-order inference recomputation, including bounded
  theory-specific AC fallback, not acceptance by rule label alone;
- AVATAR component variable independence, global name consistency, inherited
  contexts, source-bound SAT manifest and an unconditional discharged false
  root; structural-only `check_avatar_structure` is **not** a proof verdict;
- SAT-trace replay for supported payloads; a trace-free AVATAR roll-up instead
  trusts in-process CaDiCaL unsatisfiability after structure/instance checks;
- complete finite interpretation tables, identity equality, original formula /
  selected-include evaluation, correct conjecture polarity and supported closed
  arithmetic in its separate infinite integer/rational sorts.

These implementations have tests, mutation canaries and archived replays.
Their complete correctness is **not** proved in Verus. SAT/RUP/LRAT replay and
model-table evaluation do not acquire a formal theorem merely because the
general first-order replay has one. Likewise, agreement of the ordered ground
closure with its unrestricted reference is runtime differential evidence;
formal grounding/closure completeness is not implemented.

## 4. Trusted boundaries and assumptions

| Boundary | Current status / consequence |
|---|---|
| Original TPTP bytes → AST | Winnow/parser behavior is tested, not verified. Standalone bounded identifier/lexer helpers and a restricted single-annotated-CNF byte-to-`ExecClause` refinement are formally checked in Verus, but are not dispatched by the TPTP parser or proof bridge (see the [implementation and gate audit](../reports/audits/annotated-cnf-parser-2026-11-22.md)). This does not refine the production Winnow AST, includes, or broader dialects. |
| Include paths/selections/roles | File-mode and stdin-with-`--include-root` self-check now reuse the main input buffer and selected include-source snapshots captured during preparation, including paths/selections. Snapshot capture and file resolution remain trusted Rust; no verified selected-closure semantics or production byte-to-clause bridge exists. The standalone restricted-CNF slice is separate and does not resolve or authenticate includes. |
| AST → clauses / fresh symbols | Trusted lowering, type/role handling and clausification; normal strict replay checks supported transformations, but Verus does not cover the full FOF ancestry. |
| TPTP → formal IR/certificates | Parsing, symbol assignment, root selection, cone slicing/remapping, certificate discovery and witness discovery remain trusted host code. Exact-ID literal permutations and alpha-renaming plus literal permutation are emitted as explicit kind-19/kind-20 nodes and replay-checked; unsupported equality/other conclusion transports fail closed. Formal acceptance applies to the resulting IR, not automatically to the original TPTP claim. |
| Executable/evidence identity | Explicit artifact hash, adjacent manifest/evidence checks and private executable byte snapshot on the formal bridge; metadata is trusted build evidence, not cryptographic proof that a verifier/compiler produced the binary. |
| Runtime containment | Formal bridge has private process group, OS limits and Linux `NO_NEW_PRIVS`; the self-check coordinator kills/reaps its child at its original deadline. Neither is a formal sandbox theorem. Synchronous model/parser/host operations can overrun cooperative budgets. |
| Toolchain | Pinned Verus and Rust, Verus VC generation, bundled SMT solver, vstd specifications, compiler/LLVM, build commands and host OS remain in the TCB. `--no-cheating` and source audit are safeguards, not verification of that TCB. |

The proof-DAG loader has a 32-MiB proof input limit but no per-file/aggregate
problem-source byte ceiling; its include depth/occurrence guards are not an AST
memory bound. Model-file checking has its separate bounded loader/evaluation
contract. Do not substitute one path's bounds for another's.

An explicit Verus configuration can select an older hash-pinned artifact. Its
own support/evidence sidecar, not today's source tree, defines that artifact's
scope. In particular, a historical finite-carrier artifact must not be relabeled
as an infinite-carrier or end-to-end certifier by the calling CLI.

## 5. Guarantees MRS does not currently have

- end-to-end formal soundness from original selected TPTP bytes to emitted SZS;
- verified transport from original TPTP/model-signature meaning to the generic
  decoded-IR semantics (generic carrier soundness alone does not prove it);
- complete formal verification of the ordinary Rust proof/model kernel;
- verified general FOF clausification/Skolem extension, AVATAR/SAT roll-up,
  arithmetic, typed/higher-order/nonclassical input or general AC calculus;
- verified input retrieval/index completeness, all preprocessing deletions,
  dynamic given-clause fairness or portfolio/shared-clause lifecycle;
- refutational completeness of shipped resource-pruned/heuristic schedules;
- guaranteed first-order decision termination, deterministic wall-clock search,
  or an instruction/heap/wall-time cost theorem for the complete process;
- blanket certification of archived campaigns, representative formal rule
  coverage, or compiler/Verus/SMT correctness/reproducibility across systems.

An unrestricted fair first-order procedure could at most supply a
refutation-semi-decision completeness theorem; bounded heuristics cannot be
promoted to a complete decision procedure by removing one guard or passing a
configuration audit. `SearchConfig::check_completeness` explicitly disclaims
such a proof.

## 6. Evidence and maintenance

The pinned formal gate checks all nine formal `.rs` modules, strict escape-hatch
rejection, same-host reproducible runtime builds, runtime/wire/DAG fixtures, and
77 verifier-negative plus 60 compiled-runtime mutation cases. The C1 actual-IR
root-cone gate verifies module counts `5 / 12 / 17 / 737 / 5 / 5 / 3 / 9 / 3`
and includes shared-ancestry closure cutoffs, missing/forward/forged/nonempty-
root controls, exact node/input/work limits, closure charge/reset mutants, and
forged literal-permutation witness rejection. The extra semantic scope mutation
rejects a silent singleton-only carrier restriction at its semantic caller.
The 14-case strict/formal bridge corpus is separate runtime evidence: a gate
that enables the opt-in bridge tests records explicit bridge pass markers. It
includes small generated and four public Prover9 proofs; it is **not** a
representative competition archive. c502 is a local-step regression, not
certification of the full SWV406+1 proof. The current C1 gate log and source
identities are retained in
[`docs/results/verus-release-20270101-actual-ir-cone/`](../results/verus-release-20270101-actual-ir-cone/README.md).

CI configures two independent same-image runner builds, but configuration alone
does not establish a successful comparison. Tests, rule counts, zero rejection
counts, historical ProoVer scores and historical campaign audits are evidence
for their exact artifacts/modes/budgets—not proof of universal correctness.
Fresh replays must preserve checker/input identities and explain every changed
verdict; old results remain historical.

For every assurance change, update the support manifest, assurance note, this
inventory and the roadmap. Verify before promoting a claim. The dated
[audit](../reports/audits/formal-guarantees-2026-11-21.md) records the initial
finding and the first repair's exact gate results.
The [arbitrary-carrier follow-up](../reports/audits/arbitrary-carriers-2026-11-21.md)
records the next F1 slice without rewriting that historical audit.
