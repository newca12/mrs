# From formal pilots to production-integrated, resource-bounded verification

Study branch: `study/formal-pilot-integration-2027-01-01`

Base checkout: `5b5893d08e6237dd203aede4b9727201773401b6`

Scope date: 2027-01-01

## Executive decision

This study does **not** integrate any pilot into production. No production verification semantics, accepted formal rule, Wire-v1 or Wire-v2 definition, checker dispatch, proof acceptance policy, resource limit, or status is changed.

The three pilots are mathematically useful but remain standalone abstract results:

- `nary_core_pilot.rs` proves preservation of evaluation for replacement at a valid position in one recursive, linked-list-shaped N-ary term model. It is not a theorem about a production term bank, decoder, unifier, superposition replay, allocation model or wire protocol.
- `ac_core_pilot.rs` proves fold invariance under an explicitly assumed associative/commutative operation and proves witnessed subset replacement. It is not a theorem about a concrete function symbol, a TPTP law clause, producer witness discovery, a decoded AC rule or a wire payload.
- `cone_slicing_pilot.rs` proves that a supplied, backward-closed abstract cone with locally validated nodes and an empty root contradicts any interpretation satisfying its cone inputs. It does not construct that cone, select the production root, preserve external node identities, validate real inference kinds or correspond to an original TSTP proof.

Recommended dependency order:

1. **C1 — actual-IR cone theorem and executable closure.** Refine the cone claim onto the real `ProofDag` and retain the current full-root-closure policy for every received V1 node.
2. **C2 — checked cone projection/remapping.** Prove that a host slice preserves every required node, parent, root and indexed-input identity. This is the smallest place to reduce sent-buffer work without weakening the checked closure condition.
3. **N1 — n-ary refinement of the existing V1 fragment.** Relate production `Term`/`TermBank` and the abstract N-ary view to the existing arity-0..2 formal decoder/IR. Do not require Wire v2 for soundness or for this slice.
4. **A1 — witnessed AC replay expanded to existing ordinary rules.** Add an independently checked transposition witness and elaborate each checked AC step to existing Demodulation/Resolution/Superposition edges. Keep the existing non-witnessed search as the compatibility fallback.
5. **A2 — optional native AC rule**, only if measured proof-size or checker cost justifies another dispatch kind.
6. **N2 — arbitrary-arity Wire v2 or equivalent**, only as a coverage project after the decoder and every affected rule are refined. Wire v2 is not a prerequisite for current soundness.

The shortest sound path is therefore **cone first, n-ary V1 refinement second, witnessed AC elaboration third**. A direct migration of `first_order_core.rs`, a native AC rule, or a Wire-v2 rollout would be a premature rewrite rather than the smallest proof-bearing slice.

## Scope, authorities and evidence boundary

The study uses the following current authority order:

- executable source and tests in `formal/superposition-checker/`, `crates/mrs-core/`, `crates/mrs-proof/`, `crates/mrs-proof-kernel/`, `crates/mrs-proover/`, and `crates/mrs-search/`;
- `formal/superposition-checker/ASSURANCE.md`, `DEVELOPMENT_PLAN.md`, `supported-rules.json`, and `INTERCHANGE.md`;
- `docs/reference/formal-claims.json`, generated `docs/reference/formal-evidence.md`, and the F1/F3/F8 obligations in `docs/research/formal-assurance-roadmap.md`;
- retained dated gate logs and source-identity manifests as historical evidence, not current source behavior.

The compact evidence is in `docs/results/formal-pilot-integration-20270101/`. The separate identity-hygiene, AVATAR and bounded-input/CNF pilots remain outside this study's claim scope. They matter only where production cone remapping or producer ancestry intersects those existing trust boundaries; this report does not re-audit or combine their theorems.

A Verus result in this report means only that the named Verus module passed its declared obligations under the named TCB. It does not mean that a host Rust executable refines the module, that a producer emits the relevant witness, that the wire protocol represents it, or that original TPTP meaning reaches that theorem.

## Production campaign evidence and prior-study reuse

This follow-up uses the three production campaign trees requested by the maintainer:

- `/mnt/data/EDLA/campaign-casc-30-20261211`;
- `/mnt/data/EDLA/campaign-casc-j12-20261211`;
- `/mnt/data/EDLA/campaign-casc-j13-20261211`.

Their committed `run_meta.json` files record producer source commit `0dc4c46721e39fa73e872a63b4d1c55f9287872c` with a dirty tree, Rust `1.100.1`, `MRS_HARDWARE=casc`, eight workers and no shared-pool exchange. The producer binaries differ by edition and are hash-recorded in `campaign_result_matrix.tsv`. This is production-campaign evidence, not a clean-HEAD or current-branch benchmark.

The original campaigns evaluated 2,781 rows and emitted 892 proof files totaling 614,111,501 bytes. Their original strict audit classified the emitted proofs as 880 `VerifiedGood`, eight `VerifiedBad` and four `Unknown`. That production audit must be kept distinct from the later Dec-28 current-verifier re-audit: its 892-row joined result is 887 strict `VerifiedGood`, five strict `Unknown`, 426 `certified_dag_ir` and 466 formal `Unknown`. The eight original CASC-J13 FEQ `VerifiedBad` rows became later strict `VerifiedGood`, while one original CASC-30 FNE `VerifiedGood` row later became strict `Unknown`; the committed table identifies the aggregate transition rather than silently treating campaign and re-audit verdicts as the same observation.

The external campaigns were also used before this study, and that reuse was checked directly against the committed previous-study artifacts:

| Previous study | Campaign use confirmed |
|---|---|
| Bridge TCB, 2026-12-25 | Read 389 V27 formally certified proof rows through a static AST/annotation census; 13,134,771 proof bytes, 57,289 proof formulas and 84,401 checked wire nodes are retained. |
| Proof elaboration / AVATAR, 2026-12-28 | Hashed and addressed all 892 campaign proofs, parsed the 184 AVATAR-bearing rows, and ran six host-only saturation diagnostics. |
| Clause identity / hygiene, 2026-12-30 | Parsed all 892 proof files and hashed both all proofs and 892 edition-staged problem inputs. |
| Input-closure provenance, 2026-12-31 | Inventoried all 892 proof files and parsed a 389-row, 16,775,981-byte round-robin subset under explicit proof-byte caps. |

`campaign_prior_study_reuse.tsv` records these cohorts and their claim boundaries. The previous studies did not all do the same thing: the 389-row bridge/input-closure cohorts differ from the full 892-row static identity/AVATAR inventories, and none is a fresh rerun of the 2,781 campaign solve rows.

### Pilot relevance of the campaign corpus

The campaign archives provide production shape and cost evidence, not a proof of any pilot integration:

- **N-ary / representation:** the full census covers 2,368,560 CNF clauses and 10,164,247 literal occurrences; observed maximum term depth is 21, but maximum clause width is 319. Five proofs exceed the current 64-literal wire width. The later re-audit has 127 primary `larger arity or interpreted` details and 34 primary predicate-arity details, while the 389-row bounded input sample counts 251,555 selected non-binary static shapes. These figures justify a conversion/refinement slice and explicit wide/arity bounds, but they do not prove a production n-ary decoder.
- **AC:** the full proof corpus contains 54,645 `ac_superposition`, 3 `ac_resolution` and 9,041 `ac_normalization` nodes across 200 AC-label-bearing proofs. It contains zero `ac_witness` annotations: emission of that witness landed after this Dec-11 archive. The corpus also contains 63,106 recorded demodulation steps, making ordinary-rule elaboration a realistic integration route. The AC cohort totals 40,238,315 proof bytes and has a single-proof maximum of 18,380,241 bytes. This is evidence of producer/rule exposure, not of transposition-witness replay.
- **Cone:** the 892 proofs contain 2,545,471 formula nodes and 4,877,447 parent references, with zero missing, forward or self-parent references in the static census. The largest proof has 120,550 formula nodes. The later formal re-audit certifies 426 generated decoded DAG requests containing 91,969 aggregate checked nodes; the largest certified request has 1,395 nodes. These are post-host-synthesis request sizes. No corresponding pre-slice wire count or host-map proof is recorded.
- **Producer/resource:** the largest archived proof is 29,518,335 bytes, leaving 4,036,097 bytes below the nominal 32-MiB proof cap; 83 proofs exceed 1 MiB. That margin cannot be used to infer witness overhead, heap consumption or verification time, and the production proof was generated under a dirty source commit.

`campaign_pilot_coverage.tsv` retains the exact aggregates and sources. The current study therefore uses the production campaigns to prioritize and bound proposed slices, while continuing to distinguish original production results, later re-audit evidence and standalone formal theorems.

## Current claim and gate status

### Support manifest

`supported-rules.json` classifies all three entries as `verified_abstract_pilot_soundness` with `production_certification=false`:

| Manifest entry | Module | Status relevant to this study |
|---|---|---|
| `nary-term-position-replacement` | `nary_core_pilot.rs` | Standalone arbitrary-carrier replacement theorem; no wire dispatch or host encoder proof |
| `native-ac-transposition-network-and-subset-replacement` | `ac_core_pilot.rs` | Abstract transposition/fold and witnessed prefix replacement; host discovery unverified |
| `cone-gated-dag-validation-and-slicing` | `cone_slicing_pilot.rs` | Supplied backward-closed cone soundness; host construction unverified |

The machine-readable formal claim ledger currently has **no first-class claim entry for any of these three modules** in the generated `formal-evidence.md`. They occur as checked sources and gate qualifications. This distinction matters: `supported-rules.json` records a manifest-level standalone theorem description, while the generated claim ledger/evidence summary does not promote any one of them to `proved standalone`, `proved + integrated`, or a production guarantee.

A fresh reproduction of the ledger check passed:

```text
formal_claim_ledger=valid claims=19 gates=41 corpora=1 checked_sources=41 checked_corpus_files=26 summary=up_to_date
```

That validates ledger consistency. It is not an integration check for these pilots.

### Recorded full-gate identity

The latest retained ledger gate that explicitly checks all three pilot sources is `pinned-verus-release-2026-12-28-sr-pivot-weakening`:

- source commit in the log: `15215569185e048f06fd23074519f19f5f38f6cd`;
- Verus: `0.2026.12.06.d8ac11a`;
- recorded Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`;
- effective toolchain: `1.100.1-x86_64-unknown-linux-gnu`;
- results corresponding to pilot order: 12 verified n-ary obligations, 3 cone obligations, 9 AC obligations, all with zero errors;
- first-order core: 729 verified, zero errors;
- mutation inventory: 76 verifier-negative and 57 compiled-runtime mutations;
- recorded source identity manifest SHA-256 in the ledger: `a481939dc04b21d2ad25e819d7cd0423e63d946fe9ff7a46ad87767fb19098f3`.

Current pilot source identities exactly match that retained manifest:

| Module | Current SHA-256 |
|---|---|
| `nary_core_pilot.rs` | `d891134d138165e7504e9b7bde9d8732131ccad7ac81492d95191beb01c0b6d2` |
| `ac_core_pilot.rs` | `57cca606e90b45d88e6534627f6059aa28d057a0ad7d868fbb8aaac3edacc791` |
| `cone_slicing_pilot.rs` | `4e3001177c2f438b86f6cb48f48ec13d4247262c0d8863d9ecb18ec69ab74e5f` |

The current `supported-rules.json` SHA-256 is `2aa1a0d972404e79e6705be49be1c9e981227c1627955832e4263934b2a5455c`, which matches the claim ledger.

The current `verify.sh` SHA-256 is `cf49ebd35a7be377b32e80697000f8e55868bf0cb7ef1ea653cffe782ca83bde`. It is later than the retained full-gate manifest because `identity_hygiene_pilot.rs` and `avatar_rollup_pilot.rs` invocations were added after that gate. The three pilot invocations and all three pilot file bytes are unchanged. This study does not claim that the later complete script has a newly retained full-gate record.

### Verification invocation and SMT rlimit

`verify.sh` invokes each of the three pilots with:

```sh
verus --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" PILOT.rs
```

None receives an explicit `--rlimit`. The installed Verus `--help` identifies the default as **10**. By contrast, `first_order_core.rs` is the only main module explicitly invoked with `--rlimit 60`, from `CORE_SMT_RLIMIT=60`.

There is a recorded metadata mismatch that this study did not edit: `supported-rules.json` still says `first_order_core_smt_rlimit_per_query: 30`, while current `verify.sh` and the latest full-gate log say 60. This affects the assurance description of the main core, not the three pilots and not their theorem statements. A future formal metadata maintenance change should repair it and rerun the applicable gates; this report only records the discrepancy.

## Pilot 1: N-ary term-position replacement

### Exact definitions and theorem

`nary_core_pilot.rs` defines:

- `TermList::{Nil, Cons(Box<Term>, Box<TermList>)}`;
- `Term::{Var(u64), App(u64, Box<TermList>)}`;
- finite substitution bindings `Seq<(u64, Term)>` with right-to-left lookup;
- `apply`/`apply_list`, both specification functions with structural termination;
- `Interpretation<D>` with a domain set and full maps from `(u64, Seq<D>)` to semantic values and predicates;
- `Valuation<D>` from `u64` to `D`;
- `eval`/`eval_list` using the arbitrary carrier;
- a term position as `Seq<nat>` of child indices;
- lookup and replacement over the linked argument list;
- an abstract N-ary predicate/equality `Atom` and `eval_atom`.

The central theorem is `position_replacement_preserves_evaluation` and its mutually recursive list helper. For a term `term`, position `position`, depth `depth`, replacement `replacement`, interpretation `interp`, and valuation `valuation`, it requires:

1. `interp.functions.is_full()`;
2. `depth <= position.path.len()`;
3. lookup at the position returns `Some(found)`;
4. `eval(found, interp, valuation) == eval(replacement, interp, valuation)`.

It ensures:

1. replacement at that position succeeds;
2. the replaced term evaluates identically to the original term under the same interpretation and valuation.

The proof is universally quantified over arbitrary `D`, arbitrary terms, positions, interpretations, valuations and replacements satisfying those preconditions. It proves one semantic congruence fact over the pilot's linked-list syntax.

### What is abstracted or unchecked

- The theorem assumes the selected and replacement terms have equal denotation. It does not derive that equality from a clause, equality premise, unifier, rewrite rule or producer certificate.
- `TermList` is a specification value. `Box` syntax does not establish heap behavior of any Rust executable.
- `apply` and `apply_list` are one-step simultaneous substitution specifications. Their transitive relation to production `HashMap`/`IdSubstitution` is not proved.
- `Atom` and `eval_atom` exist but the central proof is term-only. There is no clause, literal, rule, unifier or whole-DAG theorem in the pilot.
- The function interpretation is arbitrary and total over map keys. The theorem does not establish a signature map, arity consistency, symbol provenance or equivalence to TPTP names.
- Host terms, atom vectors, substitutions, positions, encoder, decoder, Wire v1 and Wire v2 are unrelated to this module unless a later refinement proves the relation.
- Recursion on a linked list can hide long-arity stack cost. The proof's structural decreases clause is not a stack-depth, allocation, byte or time bound.
- Sharing in a production term bank is not represented by the pilot. Unfolding a shared `TermId` DAG into a recursive Box/list model can be non-linear or exponential in path expansion if sharing is lost.

### Production representation wall

Current production terms have three distinct forms:

| Layer | Current representation |
|---|---|
| legacy `mrs_core::Term` | `Var(u32)` or `App(SymbolId, Vec<Term>)` |
| search `TermBank` | `TermId(u32)` into `TermNode::{Var, App(SymbolId, SmallVec<TermId,4>)}`; hash-consed sharing |
| decoded formal IR | `ExecTerm::{Var(u64), Const(u64), App1, App2}` |
| N-ary pilot | `Term::{Var(u64), App(u64, Box<TermList>)}` |

Atoms and clauses have the corresponding legacy vectors and term-bank small vectors. Positions are `&[usize]` paths over child indices. Substitution is more different than the syntax suggests:

- legacy and term-bank substitutions chase variable chains transitively;
- formal `Substitution` is a finite duplicate-free sequence with one-step RHS application as checked by the replay contract;
- a host conversion must normalize or explicitly prove the relation before a certificate is transported.

A production refinement must therefore prove all of:

1. exact symbol and variable ID correspondence, including the safe `u32 -> u64` injection;
2. separate symbol/function/predicate and variable namespaces;
3. repeated-name and arity consistency;
4. exact child order and multiplicity;
5. term-bank sharing does not change the denotation;
6. binary/constant formal cases correspond exactly to arity-0/1/2 host nodes;
7. variable-domain uniqueness and one-step or normalized substitution semantics;
8. atom-side slot and term-path semantics;
9. conversion of literals and clauses preserves polarity, order and duplicate occurrences;
10. executable conversion, lookup and replacement charge their complete traversal and construction cost;
11. no integer/length/parent overflow or partially decoded result is accepted.

The pilot's replacement theorem alone cannot discharge any of those obligations. The minimum executable refinement relation is more concrete than “same displayed term”:

```text
Rterm(host, pilot) :=
  (host = Var(hv) && pilot = Var(pv) && embedded_id(hv) = pv)
  || (host = App(hf, hs) && pilot = App(pf, pl)
       && hf.index() as u64 = pf
       && hs.len() = list_length(pl)
       && forall i < hs.len(), Rterm(hs[i], list_at(pl,i)))
```

For a hash-consed `TermId`, the same relation uses the term bank's exact `TermNode` reached through the ID. It must additionally prove that equivalent IDs expose equivalent structures and that no conversion unfolds a shared DAG into an unbounded duplicate tree. The position relation maps a production child-index path to the same indices in `TermList`; the atom/clause relations compose `Rterm` over every argument, polarity and literal in exact order. Successful decoded-IR conversion must then prove `eval(pilot(term)) == decode_semantics(exec(term))` and the same postcondition after position replacement/substitution.

### Wire question

Wire v1 genuinely cannot encode predicate/function arity above two. Its term tags are variable, constant, unary and binary; its atom tags are predicate arity 0, 1, 2 or equality. The host V2 encoder can emit an arity count for an N-ary term or predicate, but current runtime dispatch deliberately returns `Unknown` before invoking a V1-only checker. V2 is a host-only prototype, not a verified protocol.

A verified refinement of the existing V1 fragment does **not** require Wire v2. It can relate host N-ary values of arity 0, 1 and 2 to `ExecTerm`, then migrate internal operations behind an unchanged protocol. A conversion or execution refinement can therefore be verified before any wire migration.

A new wire is genuinely required only for the **coverage objective** of transmitting arity-3-or-higher constructors. It is not required by soundness of current supported proofs. Any such protocol must define and prove:

- an explicit argument count;
- exact limits on arity, term nodes, path entries, clause width and token count;
- absence of truncated or extra children;
- overflow-safe accumulation;
- complete encode/decode correspondence;
- n-ary rule semantics and positions for every supported rule;
- producer and host symbol/arity identity.

Changing only storage from `Vec` to `Box<TermList>` is an implementation choice, not a soundness or protocol necessity.

## Pilot 2: abstract AC transposition and witnessed subset replacement

### Exact definitions and theorems

`ac_core_pilot.rs` defines a semantic operation `AcInterpretation<D>.op: spec_fn(D,D) -> D`, with:

- `is_associative`: for all `x,y,z`, `op(op(x,y),z) == op(x,op(y,z))`;
- `is_commutative`: for all `x,y`, `op(x,y) == op(y,x)`;
- `is_ac`: both.

`eval_ac_fold` is a right fold over `Seq<D>`. The empty sequence evaluates to `default_val`, one element to itself, and longer sequences recursively apply `op`.

The proved abstract results are:

1. `lemma_ac_swap_head`: swapping the first two operands preserves fold evaluation;
2. `lemma_ac_adjacent_transposition`: swapping adjacent operands at a valid index preserves fold evaluation;
3. `theorem_ac_transposition_network_preserves_evaluation`: any finite `TranspositionList` preserves fold evaluation;
4. `lemma_ac_fold_append`: for nonempty prefix and suffix, the fold of concatenation equals the operation on their folds;
5. `theorem_ac_subset_replacement_preserves_evaluation`: if consumed and remaining lists are nonempty and `replacement` is equal to the consumed fold, replacing the exact prefix `consumed` by `replacement` preserves evaluation;
6. `theorem_ac_witnessed_subset_replacement_preserves_evaluation`: if applying the supplied finite transposition list to `operands` equals `consumed.add(remaining)` and the consumed fold equals `replacement`, replacing that selected prefix is semantically sound.

### Preconditions, abstraction and applicability

The associativity and commutativity are **assumed preconditions** in every nontrivial theorem. They are not proved for a production function symbol. `AcInterpretation` has no relation to TPTP formulae, term syntax, symbol IDs, equality literals or selected problem inputs.

The production context must discharge this abstract premise by showing that the represented operator has been justified by:

- exact commutativity and associativity premises already present in the checked theory/DAG, or
- a separately declared and formally supported theory whose axioms are made explicit.

Shape matching alone does not discharge the premise. A future checker may inspect the exact shape of a unit equality, but it must first establish that the equality is a checked premise or a checked derived consequence in the supplied root ancestry.

The transposition list is also caller-provided. `apply_transpositions` treats out-of-range indices as no-ops in the specification. That is convenient for the semantic theorem, but a production executable should reject malformed/out-of-range indices rather than silently treating them as a “valid witness that happened to do nothing”. The witnessed subset theorem's exact prefix equation still has to be checked even if some malformed steps are no-ops.

For a concrete term, the missing refinement is a `flatten(op, term)`/`refold(op, operands)` relation: flattening a binary decoded term must yield the exact operand sequence used by the pilot, refolding that sequence must produce the corresponding binary tree modulo the checked associativity relation, and every semantic term denotation must equal `eval_ac_fold` over its flattened operands. The replacement certificate then has to identify an exact occurrence at which the original subterm's sequence is transformed to `consumed.add(remaining)`, not merely a multiset with the same displayed terms. These structural facts are absent from the abstract fold theorem.

### Current producer, strict-kernel and formal-bridge paths

AC reasoning already exists in production, but in separate ordinary paths:

- the search engine recognizes exact commutativity/associativity clause shapes, records the matching AC symbols, and can remove/retain/cite the relevant axiom clauses;
- `mrs-calculus` records `AcMatchWitness` data for `Whole`, `Subset` or `AssocSegment` superposition: kind, selected term path, consumed flattened-operand indices, and substitution;
- the TSTP emitter serializes this as optional `ac_witness(...)` metadata;
- the ordinary strict kernel translates producer variable names and, when a witness is valid, deterministically recomputes an AC/associative result; invalid or missing witnesses fall back to bounded AC search;
- the strict kernel also accepts bounded AC replay using exact problem-premise law shapes, including selected background AC axioms in ordinary `superposition` paths;
- the formal Verus bridge does **not** add a native AC rule. It uses host search to expand AC normalization/resolution/superposition into existing checked Demodulation, FirstOrderResolution and Superposition nodes, plus checked transport;
- AC laws used in that expansion are represented as actual `IndexedInput`/ordinary parent nodes and remain in final ancestry when the replay uses them.

Thus the current formal path is not a native-AC theorem. The accepted decoded DAG contains ordinary, already supported edges. Host witness discovery and ordering remain trusted, and an incorrect elaborated edge cannot pass decoded-IR replay.

### Exact future witness obligations

A narrow pilot-backed witness should contain or deterministically define:

- both inference parents and exact positions;
- the exact positive-equality law input(s), with their selected problem/DAG identities;
- the AC symbol;
- the target term path and equation orientation;
- the finite operand sequence before replacement;
- the substitution and, where relevant, standardized-apart variable frame;
- the consumed operand relation;
- the ordered adjacent-transposition network;
- the remaining operand sequence;
- the replacement term and exact recomputed output clause.

The checker must independently:

1. validate that every cited law clause is an ancestor and has the exact commutative/associative shape;
2. validate the law's symbol and the target term's symbol;
3. validate every transposition index;
4. apply the witness and prove the exact prefix decomposition;
5. apply the substitution and prove the consumed fold/equation match;
6. rebuild the result and replace the exact selected occurrence;
7. compare the exact conclusion, including unchanged context and duplicate literals;
8. keep every operation on the cumulative resource meter.

The current MRS witness is not the proposed witness: it has no adjacent-transposition sequence, and its exact consumed indices are verified by the ordinary Rust kernel rather than by Verus. It is an accelerator, not a premise in the current formal claim.

A feasible executable refinement does **not** need to trust host discovery. The host may propose a witness; the checker must replay it. A wrong witness cannot certify. Missing witnesses must retain the existing fallback and therefore need not make currently accepted paths disappear. A newly introduced native AC node with an explicitly mandatory witness can fail closed, but only that new dispatch path; it must not change ordinary `ac_*` compatibility or the current strict policy.

## Pilot 3: cone-gated DAG validation

### Exact definitions and theorem

`cone_slicing_pilot.rs` uses an abstract `Dag` with:

- `input_clauses`;
- vector-ordered `nodes`;
- a node clause, parent-index vector and `Input(idx) | Inference` kind;
- one `root` vector index.

`dag_proves_empty` means the root is in range and its clause literal sequence is empty. `cone_well_formed` means:

- the membership vector has exactly one entry per node;
- the root is in range and marked in the cone;
- every parent of a marked node is in range, strictly earlier, and marked in the cone.

`local_step_sound` is an abstract semantic relation: if every parent clause is valid, the node clause is valid. `node_validated` means:

- an input node names an in-range input, has exactly the same abstract literal sequence, and that input and node clause are semantically valid;
- an inference node satisfies `local_step_sound`.

`lemma_cone_nodes_valid` inducts in topological index order and proves that every marked node before a boundary is valid in a satisfying interpretation. `theorem_validated_cone_has_no_model` adds the empty-root and explicitly empty-clause-false premises and proves `false`.

The theorem is universally quantified over arbitrary semantic carrier `D`, abstract DAGs, arbitrary boolean membership vectors satisfying the cone specification, and arbitrary `clause_valid` interpretation functions. `D` and `clause_valid` are abstract. The theorem does not define first-order syntax or execute a real rule.

### What it does not define

The pilot does not define:

- how a proof root is selected among empty clauses;
- whether a root is a sink, final clause or contradiction with producer role;
- TSTP names or stable external node IDs;
- input formula source/name/role or selected include closure;
- rule kinds/certificates;
- how parent indices are computed or remapped;
- how a host decides that a node is synthetic and may be removed;
- whether an off-cone node is malicious, redundant or a genuine proof node;
- correspondence between a host slice and an original TSTP buffer.

`node_validated` for an input includes semantic input validity as a premise. A production interpretation cannot receive a Boolean model of that premise as trusted certificate data; the executable checker must derive it from exact decoded input membership.

### Production cone construction and current checker relation

There are already several host cone operations:

- `mrs-proof::extract` walks dependencies from a supplied contradiction through source and certificate edges and emits a topologically ordered cone;
- TSTP formatting may prune unreachable clauses after dependency validation/elaboration;
- the Verus adapter `dag_request` builds a separate wire DAG, computes its unique empty sink's ancestors, and tracks node/input groups;
- it always prunes some explicitly tracked synthetic auxiliaries when disconnected;
- if `prune_unreferenced` is enabled, it may prune every off-cone wire node;
- `mrs-proover` strict mode enables that programmatic limit unless `--no-prune` is selected, while bare `VerificationLimits::default()` disables broad pruning.

After host pruning, all parent indices, the root, and `IndexedInput` positions are remapped. External TSTP names and original clause IDs are not preserved across this wire buffer as theorem premises. The resulting vector uses sequential wire IDs and references vector positions.

The decoded formal checker then requires **all received nodes** to be in the root's ancestor closure. It initializes a reachability vector, walks parents, checks that every supplied node is reachable, and validates every node. Therefore, for a pre-sliced V1 request, the actual production invariant is stronger than the abstract pilot's “only the marked cone matters” formulation: the received cone is the entire buffer, and any disconnected received node is rejected.

The only mechanism preventing a necessary premise from being pruned is the host's parent-closure computation plus the exact decoded-node ancestry that follows from replay. If a premise was never represented as an `IndexedInput`/parent of the proof, the cone pilot provides no way to recover it; the current adapter must fail while discovering/replaying the conclusion or retain it as a genuine disconnected node. A future refinement must prove that, through every host elaboration and remap, each rule's required parent/index appears in the root closure. The theorem cannot be inferred from a final slice that already looks closed.

This is the key policy relationship:

- A sound host slice can reduce wire bytes, decoded nodes and checker rule work.
- It must not use the pilot to admit an off-cone genuine proof node in the same received buffer.
- The host operation that decides membership remains trusted until a refinement proves the mapping.
- If a future checker accepts dead off-cone nodes, that is an acceptance-policy change and cannot be justified by the pilot theorem alone.

The adapter currently defines candidate roots as empty wire clauses that no wire node cites as a parent and requires exactly one candidate. The formal pilot itself knows only `dag.root`; it does not require uniqueness or sink-ness.

### Root, reachability and identity safeguards

A production cone integration must distinguish:

- **Root:** a selected, in-range, empty-clause node whose identity is bound to the unique contradiction policy used by the host.
- **Reachability:** backward parent closure, independent of row order.
- **Topological order:** every parent precedes its child and is remapped monotonically.
- **Identity:** a checked bijection between retained old positions and new positions; root and input positions are part of the map.
- **Completeness of dependencies:** no necessary premise, normalization, synthetic bridge node or rule parent is deleted.
- **Non-root empty node:** an empty node that is not the selected root cannot be silently substituted as the contradiction.

Current tests reject disconnected input nodes and background-AC paths with genuine disconnected nodes. They are runtime controls, not a verified host-map theorem.

## Production obligation ledger

`pilot_obligation_ledger.tsv` classifies each obligation as one of:

- already stated/proved in a pilot;
- requiring an executable refinement;
- requiring an untrusted host operation whose result must be checked;
- requiring producer or protocol representation;
- requiring a formal rule/semantic extension;
- remaining deliberately fail-closed.

The most important conclusions are:

- N-ary's semantic congruence is verified, but representation conversion, allocation, substitutions and all supported rules are not.
- AC's transposition/fold theorems are verified, but law provenance, concrete flatten/refold and witness replay are not.
- Cone's abstract conditional soundness is verified, but root selection, host computation, remapping and real local-node validity are not.

No pilot's current status becomes `proved + integrated` merely by adding it to `verify.sh`.

## F1, F3 and F8 gate interpretation

- **F1 semantic carrier and model transport.** The pilots all use arbitrary abstract carriers, but the n-ary and AC pilots lack a production representation/refinement, and the cone pilot abstracts `clause_valid`. They therefore do not transport the main formal theorem to production syntax. A slice must state and prove the actual representation/semantic relation before using a carrier-general theorem.
- **F3 normalization and certificate transport.** The AC witness and cone remap are untrusted host transformations unless they become explicit checked certificates or are proved executable refinements. Current literal/alpha kind-19/20 transport is an example of the required pattern: a host can discover, but the decoded checker must replay exact data.
- **F8 integration, budgets, TCB and reproduction.** Every proposed slice needs source/tool identities, a cumulative meter policy, exact bounds, exact-limit and exhaustion controls, producer-size analysis, and a full pinned gate before its status changes. `proved standalone` is not an integration status.

This study does not claim that F1, F3 or F8 is complete. It identifies the narrow obligations needed to use these three pilots under those gates.

## “Resource-verified” definition

Three unrelated questions must stay separate.

### 1. Verification cost

Verification cost is the time, memory and SMT resource needed for Verus to prove the source. Current pilot invocations have no explicit SMT rlimit, so Verus uses the installed default of 10. A passed Verus run and a low wall-clock time do not establish a runtime resource theorem.

The formal gate has recorded solver limits and module counts, but the retained log has no per-pilot timing lines. The local focused measurements in `verifier_measurements.tsv` are one-run observations only. They are useful for current feasibility and show rlimit sensitivity, not a verified resource upper bound.

A future integrated module should record:

- exact Verus version, binary SHA-256 and toolchain;
- exact pilot/core rlimit per invocation;
- thread count and host conditions;
- per-module wall/RSS measurements if claimed as performance evidence;
- pass/fail at a deliberately chosen rlimit and a lower-rlimit negative control;
- source identity and a full-gate result.

No rlimit can be called a deterministic instruction count or a guarantee against verifier regressions on another host.

### 2. Runtime checking cost

The current formal runtime distinguishes structural decode ceilings from a cumulative checker-defined work meter:

- the outer executable reads at most 256 MiB plus one sentinel byte;
- the **verified tokenizer** accepts at most 4 MiB and 500,000 tokens;
- the decoded DAG has at most 1,048,576 nodes and inputs, with at most two parents per node;
- terms are below depth 64;
- clauses have at most 64 literals;
- substitutions have at most 256 bindings;
- paths have at most 64 entries;
- permutation indices are in `0..63` and alpha-permutation swaps are at most 512;
- the request supplies at most 1,000,000,000 checker work units.

The replay meter is defined by explicit `consume_work` calls. A work unit counts one checker-defined operation/charge, such as one traversal step or structure comparison. It is not an instruction, cycle, heap byte or wall-clock unit. Existing supported-rule paths carry one mutable counter through structural preflight, root closure and node replay, and reset mutations guard the handoff boundaries.

**Current decoding is not charged to that replay meter.** Tokenization and recursive decoding happen before `certify_dag` receives its work limit. They are separately bounded by verified byte/token/count/depth contracts. A future resource theorem that says “decode + dependency map + cone + replay” is one cumulative bound must either:

- meter verified decoding with the same mutable counter, or
- prove a separate fixed decode bound and an exact total composed bound.

No phase may reset fuel while claiming a single cumulative budget. Current host discovery, parser/lowering, input filtering and request construction are separate and trusted, so the formal 1,000,000,000-unit meter does not bound them.

Exact-limit behavior is fail closed:

- 4 MiB / 500,000 tokenizer boundaries are accepted; one extra byte/token is rejected;
- 1,048,576 nodes/inputs and a maximum parent index of 1,048,575 are representable;
- a term that reaches decoded depth 64 is rejected;
- 64 literals, 64 path entries and 512 alpha swaps are accepted by the structural ceiling, with `> limit` rejected;
- a meter permits an operation only if it can increment while staying at or below the limit; the next attempted charge exhausts;
- meter exhaustion returns `Unknown`, not `Certified`;
- malformed/unsupported data returns `Unknown` at the protocol/host boundary or `Rejected` for a structurally decided decoded graph;
- none of these paths emits a model or a theorem.

### 3. Producer cost and proof size

The producer has a different set of resource limits:

- MRS default serialized proof output is bounded to 32 MiB;
- ProoVer proof-DAG file input is capped at 32 MiB;
- proof extraction and TSTP formatting still need to hold/visit their Rust structures;
- transient formatting of the largest node is not covered by a formal allocation theorem;
- AC witnesses add term paths, consumed indices and serialized substitutions;
- AC elaboration can add multiple ordinary demodulation nodes, so its proof/DAG expansion must stay under the proof-byte and 1,048,576-node ceilings;
- campaign wall and memory limits remain operational campaign constraints, not formal theorems.

A producer that cannot emit a complete witness fails to extend coverage. It does not turn a missing witness into an acceptance claim.

## Resource obligations by integration slice

The exact matrix is `resource_bound_matrix.tsv`. The intended interpretation is:

### Cone

- Host cone projection is at worst `O(N+E)` with `E <= 2N` under V1 parent limits.
- It currently allocates ancestor/prunable maps and a final remap of order `O(N)`; this cost is outside Verus replay metering.
- A pre-sliced buffer of size `K` reduces decoded and replayed nodes to `K`, but does not prove how the host selected `K`.
- A checked remap must charge node marking, parent traversal, each map insertion/lookup, final copy, root remap and input-index remap. The exact same fuel/counter policy must continue into formal cone and rule replay if the claim is cumulative.
- Current full closure prevents pruning a disconnected genuine node in the received request. The projection code must preserve that policy or explicitly fail earlier.

### N-ary

- Position lookup costs depth plus skipped siblings: `O(path length + sum of skipped child-list prefixes)`.
- Replacement constructs a new path and may copy every skipped sibling/list node. A wide linked list is not bounded by term depth; arity or total list length needs a separate cap.
- Production `TermBank` sharing means a conversion can be `O(unique nodes + edges)` only if a mapping/interning relation is retained. Naively unfolding a DAG can be exponential in expanded occurrences.
- The pilot's recursive Box representation can consume one allocation per list/application node and one stack frame per recursive list step. Those costs are absent from the abstract theorem.
- For N1, no new allocation limit is required beyond the V1 token/node-depth/width envelope if the checker proves an exact linear relation to decoded syntax and a bounded iterative executable. The proposed resource theorem must name that inferred node cap instead of relying on “tokens imply something small”.

### AC

- The pilot's spec applies a sequence by repeatedly updating an immutable `Seq`; an executable implementation can instead validate and swap array elements in `O(1)` per step after an `O(n)` operand copy.
- Checked replay of `T` transpositions is `O(n + T + selected-term construction + clause recomputation)` with exact unit charges for every operation.
- A deliberately narrow first slice is **at most 32 flattened operands and 512 adjacent swaps**. Any permutation of 32 operands needs at most `32*31/2 = 496` adjacent transpositions, so 512 has an explicit margin. It is a proposal, not a current limit.
- A witness outside those bounds is unsupported and yields no formal positive.
- The current host AC normalization search has separate 64-rewrite, 4,096-state and 4,000,000-work caps. Variant searches use 8/128/200,000 and 16/192/750,000 profiles plus bounded pair sums. Those are ordinary host budgets, not formal work units and not implied by the AC pilot.
- The producer's witness generation can be more expensive than replay; campaign resource and proof-size limits govern it.

## Smallest sound integration slices

The machine-readable plan is `integration_slices.tsv`. The following is the decision detail.

### Slice C1: lift cone soundness onto the actual decoded DAG

**Fragment.** `first_order_core.rs::ProofDag`, `ExecClause`, actual local `ProofNodeKind` validation and root-closure checker.

**Invariant.** For the received decoded DAG, the formal cone is exactly the backward closure of the selected root. Each cone node passes the executable local validation. Every parent precedes the child. If current acceptance policy is retained, every received node is marked, so `cone == received buffer`.

**Operations.** Verified decode structural checks, executable closure walk, existing local rule validation, exact indexed-input membership, empty root check and the existing whole-DAG induction.

**Protocol/producer.** No change. A V1 root is already carried. The producer need not emit a cone certificate.

**Meter/allocation.** Closure is `O(N+E)`. Every node initialization, node visit, parent edge and final coverage comparison must consume the same counter continued by local replay. Decoder cost remains separately bounded unless it is integrated too. A `Vec<bool>` and stack of at most `N` require an explicit allocation bound even if node count is capped.

**Tests.** Positive DAG with shared ancestry; missing parent, forward parent, forged conclusion, nonempty root and invalid local node; a disconnected node outside the root; exact `N`, `N+1`, zero, exact and one-short work; reset mutations at closure-to-replay and closure-to-input handoffs.

**Remains trusted/unsupported.** Production TSTP parsing/lowering, host root-selection relation, original proof identity, I/O and build toolchain. The existing policy still rejects disconnected received nodes.

**Claim transition evidence.** Actual-IR theorem and executable postcondition, not an abstract pilot type; positive/forged runtime controls; exact-cutoff/reset mutants; a full pinned formal gate and unchanged ordinary policy evidence. Only then may a claim say more than standalone cone soundness.

### Slice C2: verify the cone projection and remap

**Fragment.** The cone projection immediately before V1 request encoding in `mrs-proof-kernel::verus`.

**Invariant.** There is an injective, monotonic old-to-new map for every retained node. All retained parents exist and are remapped. The root maps to a retained empty contradiction. Every retained `IndexedInput` still names the exact remapped decoded input. No genuine disconnected source-proof node is authorized for deletion.

**Operations.** Host ancestry traversal, synthetic-group classification, pruning, node copy, parent remap and input remap; comparison with independent strict replay is a runtime oracle, not a proof.

**Protocol/producer.** None. Existing V1 carries the remapped buffer. A map certificate may be a diagnostic aid, but it should not be trusted as a protocol field until checked.

**Meter/allocation.** Current host sets/maps are `O(N)`. A production-integrated formal claim either verifies an executable equivalent or gives a separately proved fixed graph bound. To claim one total formal budget, feed decode, map, closure and replay without resetting the counter.

**Tests.** Positive full/pruned equivalence; drop a needed input, parent or root; duplicate remap; stale indexed-input value; non-monotonic map; forged disconnected node; exact max nodes/tokens/bytes; exhaustion before, during and after remap. Every resource stop yields `Unknown`.

**Remains trusted/unsupported.** Mapping external TSTP names/source annotations and original byte identity; filesystem; parser/lowering; process orchestration. This slice must not broaden the current set of accepted rule labels.

**Claim transition evidence.** Verified executable projection refinement, exact map postcondition, remap-forging mutants, bridge/corpus mutation results, and no acceptance-set expansion unless independently reviewed.

### Slice N1: n-ary executable refinement of the existing V1 fragment

**Fragment.** `mrs-core::Term`, `TermBank::TermNode`/`IdAtom`, legacy/formal conversions, and one existing position-based rule such as demodulation replacement.

**Invariant.** For a host term of arity 0, 1 or 2, its packed/hashed representation and abstract n-ary view convert to the same `ExecTerm`; symbol and variable IDs, arity, child order and depth are preserved. Atom and clause conversion preserves polarity and multiplicity. Lookup and replacement preserve evaluation, and the supplied substitution has exact checked one-step semantics.

**Operations.** Interning/conversion, term-bank sharing map, list/vector traversal, position lookup, executable replacement, term construction, and one existing decoded rule that consumes the result.

**Protocol/producer.** None for soundness. V1 remains. The producer does not have to change. V2 is not dispatched.

**Meter/allocation.** Total decoded syntax nodes receive a named cap; conversion and construction are linear in represented nodes/edges without exponential unfolding of shared terms. Every list/node visit and output copy is charged. Existing depth `<64`, width `<=64`, binding `<=256` and path `<=64` controls remain. Iterative traversal is preferred over recursive linked-list execution, or recursion must have an explicit allocation/stack proof.

**Tests.** Constants, unary/binary functions, shared term-bank nodes, equality and predicate positions; forged symbol ID, arity, child order, position or substitution domain; depth 63 versus 64, path 64, exact token/work/binding limits; zero and one-short work. All exhaustion paths are `Unknown`.

**Remains trusted/unsupported.** TPTP symbol identity, parser/lowering, variable discovery, unifier search and the rest of the production rules until separately migrated. Arity above two stays fail-closed.

**Claim transition evidence.** Proof of executable conversion on real formal types, integration into one rule, then every affected rule; full source identity and mutation gate. A host conversion test alone cannot promote the pilot.

### Slice A1: witnessed AC replay expanded to ordinary V1 rules

**Fragment.** The existing AC search bridge and producer `ac_witness`, but with an independently checkable adjacent-transposition witness and existing ordinary-rule elaboration.

**Invariant.** For exact, selected law ancestors and a narrow operand sequence, the checker verifies every index, transposition, prefix relation, substitution and fold replacement, then reconstructs exact clauses. The accepted wire DAG still contains ordinary checked Demodulation/Resolution/Superposition/transport nodes.

**Operations.** Producer witness emission, TPTP witness parsing, variable-frame translation, exact law lookup, flatten/refold, transposition application, substitution, ordinary certificate materialization and final conclusion comparison.

**Protocol/producer.** A producer annotation may be extended to carry the adjacent network. This is an optional accelerator, not a new native AC kind. Missing witness data retains the current bounded search path; malformed optional data may also fall back as today. A future proof node that explicitly requires the witness must fail closed on its absence without changing legacy labels.

**Meter/allocation.** Proposed first bounds are 32 operands and 512 swaps. Charge witness decode/allocation, operand copying, each swap, selected law validation, fold/rebuild and final clause comparison. Producer proof bytes remain 32 MiB and expanded nodes remain at most 1,048,576. Host discovery remains outside the formal replay cost unless an executable host refinement is separately proved.

**Tests.** Whole, subset and associative-segment matches; wrong or missing commutativity/associativity input, wrong symbol, out-of-range swap, non-prefix result, bad substitution, changed context and wrong conclusion; 32/33 operands, 512/513 swaps, zero and exact work; counter reset between witness and ordinary-rule replay. Exhaustion is `Unknown`, never a positive result.

**Remains trusted/unsupported.** Producer discovery, parser and selected input fidelity, proof naming and ordinary strict fallback. Native AC ordering/completeness is not claimed.

**Claim transition evidence.** Verified executable witness replay and complete ordinary-rule expansion, source/citation identity, positive/forged corpus, unchanged compatibility and full pinned gate. The current host search can then be removed as a *requirement* for that narrow emitted witness, but remains a search/coverage feature.

### Slice A2: optional native AC rule

Do not start here. A native rule is a coverage/performance optimization, not required for soundness. It would require a formal semantic relation from concrete terms to the abstract fold, exact checked law ancestors, a new executable rule, a protocol tag if dispatched, and producer support. It must carry the same cumulative meter and bounds as A1. Missing/unsupported witnesses fail closed, while current ordinary elaboration remains unchanged.

Evidence for claim transition is an independently reviewed rule theorem, wire decode/dispatch proof, positive and forged corpus, producer controls and unchanged ordinary strict policy.

### Slice N2: arbitrary-arity protocol coverage

Do not start this by designing Wire v2. It is justified only if arity-above-two coverage is required. The implementation must migrate the decoder and every affected formal rule, choose explicit arity/argument/total-node bounds, and verify complete encode/decode semantics. It must not assume binary currying, flattening or symbol-name identity. Current V1 behavior remains stable for accepted proofs.

## Soundness, coverage and performance decisions

| Goal | Decision |
|---|---|
| Soundness of existing decoded-IR fragment | None of the three pilots is currently necessary; the active core already has its own verified rules and root closure. |
| N-ary coverage above arity two | Requires a new verified decoder and complete rule migration; Wire v2 or an equivalent extension is genuinely required. |
| AC coverage without a native rule | Current formal bridge can elaborate AC proof steps into existing ordinary rules; pilot-backed witness replay is an accelerator/refinement opportunity. |
| Cone memory/throughput | A host-sliced, fully root-closed V1 request can reduce bytes/nodes/rule work. The soundness benefit is conditional on a proved/checked host slice. |
| Cone acceptance broadening | Not justified. The pilot permits dead nodes outside its marked cone, but current formal policy rejects disconnected nodes in the received buffer. |
| Internal representation change | A Vec, SmallVec, linked list or term bank is not a soundness protocol. Select it only after a refinement and allocation/stack obligation exists. |
| Native AC wire tag | Optional and later. It is not required for soundness or for existing V1 elaboration. |

## Current measurements and blocked measurements

### Focused Verus measurements

The three pilot sources were verified locally without modifying them, under NixOS/WSL2 with:

- Linux `6.18.58.1-microsoft-standard-WSL2` x86_64;
- Intel Core i7-10610U, four physical cores/eight logical CPUs;
- 26,676,888 kB `MemTotal` and 24,178,652 kB `MemAvailable` at the environment capture;
- Verus `0.2026.12.06.d8ac11a`;
- toolchain reported by Verus: `1.100.1-x86_64-unknown-linux-gnu`;
- local Verus launcher SHA-256 `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`;
- GNU time 1.10;
- four Verus threads.

The exact default commands are recorded in `verification_commands.tsv` and `README.md`. One default-rlimit run produced:

| Pilot | Checked | Errors | Elapsed | Max RSS |
|---|---:|---:|---:|---:|
| N-ary | 12 | 0 | 1.06 s | 355,832 kB |
| Cone | 3 | 0 | 0.72 s | 352,316 kB |
| AC | 9 | 0 | 0.81 s | 355,316 kB |

All three passed a single explicit `--rlimit 0.1` run. At `--rlimit 0.01`, N-ary passed, while cone and AC hit resource limits in proof obligations. At `--rlimit 0.001`, all three had verifier resource-limit errors. These are single-run sensitivity observations only. They do not establish a minimum rlimit, a stable threshold, a worst-case time, a memory bound or an integration budget.

The local Verus launcher hash differs from the latest recorded full-gate binary hash even though the reported version/toolchain are the same. The local runs therefore supplement, but do not replace, the retained full-gate evidence.

### Unmeasured or blocked production dimensions

The 2,781-row production campaigns were not rerun in this follow-up. Their run CSVs, strict audit CSVs, proof trees and later committed re-audit were read and aggregated, and the external corpus use in previous studies was checked. Those records are production evidence for shape, volume and historical outcome, not a new solve or certification campaign.

No synthetic production-runtime worst-case checker benchmark was run because no production-integrated executable for n-ary or AC exists and the cone pilot is spec-only. Such a benchmark is blocked by the absent integration artifact, not by the pinned Verus environment.

The retained gate logs do not provide per-pilot timings or heap figures. The current study therefore reports those values as absent and supplies only bounded local focused measurements. The campaign records likewise do not contain a pre-slice wire-node count, executable allocation count or per-internal-rule formal replay trace for these pilots. No production heap, stack, instruction or wall-time bound is inferred from them.

## Remaining trusted computing base and unsupported boundary

Even after a future pilot integration, at minimum the current TCB includes:

- original TPTP acquisition, filesystem/include resolution and source identity;
- Winnow/TPTP parsing, AST construction, roles, symbol naming and lowering;
- FOF clausification and proof transformation correspondence where not separately verified;
- producer inference search, witness discovery, ordering and serialization;
- host request construction and protocol/version selection;
- subprocess orchestration, deadlines, process limits, response handling and build evidence;
- Verus VC generation, vstd, SMT/Z3, pinned Rust and LLVM/compiler behavior;
- the host OS and build commands.

Still unsupported for any stronger claim:

- decoded N-ary arbitrary-arity terms or a verified Wire v2;
- a production native AC rule merely because the abstract AC theorem exists;
- host cone construction/remapping as a formal refinement;
- the identity of the emitted decoded DAG with original TSTP proof bytes;
- verified resource behavior of producer search, parser/AST memory or host mapping;
- instruction-level, heap-byte or wall-clock bounds from work-unit counts;
- end-to-end theorem status for original TPTP input;
- completeness or ordered-calculus completeness.

## Reproducibility and study changes

No formal module, formal fixture, support manifest, claim ledger or production Rust path is changed by this study. The committed artifacts are documentation, static design/resource tables, source identities and one shell reproduction checker. The shell script uses Cargo, `awk`, `rg`, `jaq`, SHA-256 and the claim-ledger tool; it requires no Python.

Run:

```sh
nix develop -c bash docs/results/formal-pilot-integration-20270101/regenerate.sh
```

Focused Verus commands are in the result directory README. `verify_campaign_evidence.sh` is invoked by the same reproduction script: it recomputes the three external campaign inventories, validates run/audit hashes, joins original campaign strict statuses to the later re-audit, rechecks the pilot-relevant static metrics, and confirms the four prior-study cohort sizes. The formal claim-ledger drift check is also part of that command. Because no formal input or generated ledger summary changed, this study does not add a new full formal gate record or modify the claim ledger.

The final study tree passed `nix develop -c cargo check`, `cargo clippy --all -- -D warnings`, `cargo fmt --all --check`, and `cargo test --workspace`. The reproduction script and formal claim-ledger audit also passed before the commit.

## Conclusion

The pilots establish three narrow conditional theorems, not three production components:

- N-ary: equal-denotation subterm replacement in an abstract linked N-ary syntax;
- AC: finite transposition preservation and witnessed prefix replacement under explicit AC laws;
- cone: soundness of a supplied, backward-closed abstract cone with locally validated nodes.

The smallest sound progression is to prove an actual-IR cone contract, prove the host projection/remap, refine the current binary V1 representation and selected rule into an executable N-ary view, and then make AC witnesses replayable into ordinary checked edges. Wire v2 and native AC dispatch are optional coverage/performance projects, not prerequisites for soundness.

No pilot, prototype, timing, design proposal or benchmark in this report is a production-integrated verified artifact.
