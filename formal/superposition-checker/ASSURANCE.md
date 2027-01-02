# Superposition-checker assurance note

## Current guarantee inventory and semantic carrier (2026-11-21)

The current cross-project [guarantee inventory](../../docs/reference/formal-guarantees.md)
and [formal implementation roadmap](../../docs/research/formal-assurance-roadmap.md)
separate formal theorems, ordinary runtime checks, standalone lemmas, trusted
input/build boundaries and unsupported claims. MRS itself is not end-to-end
formally verified. Default theorem output is runtime self-checked; `--no-self-check`
is the explicit raw-emission opt-out.

The audit baseline (`bd04ae44`) modeled semantic domains as `Set<u64>` and
denotations as `u64`: its no-model theorem quantified over finite,
machine-bounded carriers. The first repair used **`ISet<int>`** and
mathematical integer denotations, retaining `u64` syntax identifiers. Its domain
may be an arbitrarily large finite or countably infinite nonempty subset.
`infinite_semantic_carrier_regression` constructs a successor model for the
injectivity / omitted-range-element clauses and proves membership beyond
`u64::MAX`. The full pinned gate passes: 578 main-core checks, zero errors in
all modules, reproducible-runtime/DAG and actual bridge checks, and all 58/50
mutations. The exact log and checked-source identities are retained in
`docs/results/formal-audit-20261121/`; the dated audit records the dirty-tree
identity and unchanged limits.

The following F1 slice now parameterizes the main semantic core by arbitrary
carrier **`D`**, including interpretation/valuation, substitution, equality,
local replay, DAG induction and `certify_dag<D>`. Domains are nonempty `ISet<D>`;
total interpretation maps and identity equality remain required. There is no
numeric, ordering, `Copy`, `Clone` or Rust `Eq` bound on denotations. The declared
Verus datatype-recursion restrictions prevent inadmissible recursive type use,
not infinite or nonnumeric carriers.

Opaque enum and integer-set denotations have semantic regression proofs; both
also execute the full regression aggregation and wire dispatch controls. The
native wire host uses `int` as a phantom semantic specialization and transmits
no model values. Generic source verification uses arbitrary `D`, not an
unproved countable-model/Löwenheim–Skolem transport. The full follow-up gate
passes with 581 main-core checks, zero module errors, reproducible runtime,
actual bridge controls and all 59/50 mutations. Evidence is recorded separately
in the dated arbitrary-carrier report. The original
578/58/50 evidence above remains the first repair's history.

This does **not** verify original TPTP/model-signature lowering or the compiler /
erasure boundary, nor implement new FOF/AVATAR/model rules.
The older ground/schema modules are retired from active support and retained as
narrow machine-denotation regression examples; they are not dispatched by the
generic DAG/wire checker. `target_rigidity.rs` remains a separate binding-domain
policy pilot, not a general soundness theorem. The core's
`dag_inputs_unsatisfiable` statement is relative to its declared semantic
universe and supplied decoded clauses, not to arbitrary TPTP input or models by
an unstated external theorem.

## Integration boundary (2026-10-20)

The bounded wire-v1 checker and CNF-problem/restricted-FOF-clause proof adapter are implemented; see
[`INTERCHANGE.md`](INTERCHANGE.md). `mrs-proof-kernel::verus` and
`mrs-proover::strict` call the compiled artifact in explicit shadow or opt-in
dual-check mode. The latter certifies only when both independent paths accept.
Crashes, timeouts, unsupported syntax, malformed/version-mismatched responses,
hash mismatches and disagreements suppress certification in that gate.

### Trusted AVATAR bridge boundary (2026-12-21, refreshed 2026-12-28)

The TPTP bridge now recognizes the producer's explicit
`avatar_split_clause`, `avatar_component_clause`, `avatar_branch_refutation` and
`avatar_sat_refutation` nodes without adding an AVATAR node kind to wire v1 or to
the Verus core. Before lowering, it runs the strict host-side
`check_avatar_structure` gate, which remains the authority for split metadata,
component variable independence, branch-local SAT contexts, marker reuse and the
SAT refutation. That structural check is trusted host logic, not a Verus theorem.

After that gate, the adapter carries a branch-local marker-to-component-complement
environment through the cited proof ancestry. Split/component/branch wrappers
alias their already-checked ordinary source clauses; marker occurrences in later
ordinary conclusions are expanded and freshened only in host memory. When a
component clause erases a marker, the complement inserted from the split
environment is freshly renamed away from every local component variable before
the reconstructed clause is transported to the ordinary source. This prevents
host-local VarId collisions between independently lowered component domains. The
transport must still be an exact checked permutation/alpha edge or condensation.
Those ordinary steps must then replay as existing checked resolution, subsumption
resolution, condensation, weakening, permutation or other supported DAG nodes.
The final SAT roll-up is attempted with bounded resolution saturation over the
original AVATAR SAT-root ancestor closure. Any unexplained component, marker,
branch, inference or roll-up fails closed. No n-ary AVATAR theorem, SAT trace or
marker semantics are sent across the wire.

The narrow AVATAR-specific pruning rules remain distinct from marker erasure.
Independently, an enabled caller may ask the host bridge to slice the complete
backward cone of the selected empty root. `mrs-proover` enables that limit by
default; `--no-prune` preserves the historical full-buffer policy. The off-cone
set is remapped by host code, while every retained parent dependency remains in
the emitted buffer and the production Verus checker now derives its no-model
conclusion through the actual decoded-IR cone theorem while retaining its
complete received-buffer root-ancestor-closure acceptance policy. In the
full-buffer policy, a disconnected AVATAR or non-AVATAR proof node therefore
remains fail-closed. In the sliced policy, that node is outside the checked root
cone rather than hidden inside the emitted DAG. Host cone selection, remapping
and correspondence to the original TPTP proof remain trusted; the standalone
cone pilot remains abstract, while the C1 actual-IR theorem in
`first_order_core.rs` operates on the real `ProofDag` and executable closure
marking without broadening acceptance. TPTP lowering, marker erasure,
branch-environment selection and SAT metadata validation also remain trusted.

### Trusted condensation transport boundary (2026-12-21)

Clause condensation remains an existing verified DAG rule. The adapter may now
perform bounded goal-guided witness discovery for a simultaneous parent
substitution and one goal inclusion for every parent literal. It validates that
normalization locally, but it is still host logic: the certificate is sent to the
existing decoded-IR Condensation checker, which independently replays the whole
parent instance and inclusion map. A 4,096-state frontier, the bounded comparison
meter and the 64-literal wire ceiling fail closed when discovery cannot finish.

When a producer's resolution conclusion is the condensation of the exact
resolvent, the adapter emits the verified exact first-order resolution node
first and a separate checked Condensation node. It does not treat the TPTP
resolution label as evidence for both operations. Separately lowered variable
IDs can collide; in that case the adapter freshens the goal and the exact producer
conclusion is restored by an explicit checked alpha/permutation node. This work
extends host witness discovery only. Original TPTP lowering, goal selection,
freshening and certificate search remain trusted, and no rule or wire extension
is introduced.

A producer `subsumption_resolution` annotation can use an active clause that
subsumes the target after the target pivot is complemented without the active
clause already containing that complementary pivot. The verified SR checker
requires an explicit active pivot, so the adapter may construct a fresh,
variable-separated complement and derive the augmented active clause through
the existing checked Weakening rule. It then emits the ordinary checked SR node.
Target/active selection, freshening and witness discovery remain host logic,
but both resulting decoded-IR nodes are replayed independently. Both original
cited parents remain in final root ancestry, including in `--no-prune` mode;
an unrelated disconnected proof node is still rejected by the verified
root-closure contract. No citation is erased and no producer label is treated as
a certificate.

### Trusted symmetry/alpha output transport boundary (2026-12-21)

For ordinary inference labels, a replayed conclusion may differ from the
producer clause by one equality orientation plus a checked variable/literal
permutation. The bridge can search for one exact equality flip whose resulting
clause is alpha/permutation-equivalent to the producer conclusion. It emits the
exact flipped clause as the existing verified `Symmetry` node, then a separate
kind-19 or kind-20 checked permutation node to the exact producer clause. This
search is host-side, bounded by the wire width and comparison meter, and never
rewrites the conclusion directly in trusted host code. The verified checker
replays both edges.

The multi-parent `ac_normalization` and `ac_superposition` labels continue
through their dedicated replay paths. For `ac_normalization`, the bridge may
search for an exact ordinary demodulation chain using the cited commutativity and
associativity axioms. A host-computed canonical-structure distance only orders
states; every retained transition must have an existing checked Demodulation
certificate. Search is bounded by 64 rewrites, 4,096 states and 4,000,000
rewrite-work units, and acceptance still requires the exact producer conclusion
through checked transport. Its structural key deliberately treats all lowered
variable IDs as one alpha-equivalence class while ordering states; this can change
which bounded path is explored, but not whether a clause is accepted, because
exact checked alpha/permutation nodes still validate the conclusion. The search
score, AC-symbol classification and witness selection are trusted host logic.

For ordinary multi-parent `ac_resolution` and `ac_superposition`, the bridge
first preserves the established breadth-first variant ordering (at most 8
rewrites, 128 states, 200,000 rewrite-work units and a pair-index sum of 32).
Only if no exact pair is found does a host-side goal-ranked best-first fallback
explore to depth 16, with at most 192 states, 750,000 rewrite-work units and a
pair-index sum of 128. Its priority score uses the same alpha-insensitive AC
structural distance. Every retained transition is replayed as an exact existing
Demodulation certificate, and selected chains are materialized as checked
Demodulation nodes before the existing Resolution or Superposition rule. The
producer conclusion and full cited-parent ancestry remain required. Direct
replay and legacy ordering are therefore unchanged, while the fallback can only
change discovery order or expose a later fail-closed boundary. No n-ary AC rule,
new wire kind or host acceptance shortcut is introduced.

### Trusted FOF definition-renaming transport boundary (2026-12-24)

For a producer `definition_renaming` node, the bridge re-lowers the source and
every cited introduced definition and replays the exact strict-kernel bounded
formula check (`max_definition_steps` and `max_unfold_steps` included). It then
aliases the renamed node to the original source premise's already matched
clausified IndexedInput candidate set, and requires every cited definition
parent to have a nonempty represented clausified candidate set entirely
contained in the source set. The aliases do not add a new decoded-IR inference:
downstream CNF, resolution and instantiation edges are still existing checked
DAG nodes. Generated definition inputs remain explicitly synthetic, so only the
existing narrow pruning rules may remove them. Genuine ordinary nodes are
retained. If any remain outside the final root closure, the verified DAG
root-closure contract rejects the request. Forged formula relations, forged
parent order and exhausted host matching budgets cannot certify. Original TPTP
lowering, renaming witness selection, FOF clausification and synthetic-input
classification remain trusted; no Verus rule or wire extension is introduced.

### Trusted recorded-demodulation ranking boundary (2026-12-24)

For producer `demodulation_steps(...)` traces, the bridge first preserves the
historical breadth-first exact search and ordering. If that path does not reach
the producer conclusion, a host-side fallback keeps one goal-nearest clause per
recorded step. It has a 750,000-unit per-step budget and a 4,000,000-unit total
budget. Both the breadth-first path and the ranked fallback retain the exact
Demodulation certificate constructed at each recorded literal/path position.
Before materialization, the adapter requires that the retained certificate's
target, cited equality and conclusion equal the current DAG edge; it then emits
the existing decoded-IR Demodulation rule. The compiled checker independently
replays every certificate. The ranking heuristic, beam, trace interpretation and
candidate discovery remain trusted host logic; forged or mismatched witnesses
cannot be accepted by the checker. No Verus rule, n-ary representation, or wire
extension is introduced.

### Trusted recorded reflexive-demodulation boundary (2026-12-24)

Producer `demodulation_steps(...)` entries remain exact. If substitution or
previous definition substitution makes one recorded rewrite clause-identical, the
bridge materializes the step as an existing checked no-op Demodulation edge rather
than discarding the equality. The certificate still binds the original target,
equality and conclusion, position, freshening and unifier; the checked rule
independently permits a reflexive replacement of `t` by the same instantiated `t`.
Thus the cited equality remains in final root ancestry. Ordinary reflexive
equalities are not classified as synthetic definition entries and are not pruned.
Forged positions, equalities or conclusions fail before the IR request or at
decoded-IR replay. Trace interpretation and witness discovery remain trusted host
logic; no Verus rule or wire extension is introduced.

### Trusted background-AC ancestry boundary (2026-12-24)

The multi-parent `ac_superposition` bridge remains compatibility-first: direct
and cited-parent replays run before any problem-background search. Only on
failure may the adapter enumerate commutativity or associativity clauses already
present in the exact lowered problem input set. Each selected background premise
is emitted with its original `IndexedInput` position and is replayed through the
existing checked Demodulation rule; an omitted producer citation is therefore not
a permit to invent an axiom or use an anonymous/equivalent neighbor. Unused
synthetic background input nodes are pruned. If a background input occurs in the
root ancestry, the adapter requires every genuine proof node to belong to the
final root closure; otherwise it declines the replay before Verus execution. The
nine-row V26 gain is bounded by this global ancestry guard, including the negative
`MVA011-1` case with one genuine disconnected original input. Background-input
selection, AC search ordering and witness discovery remain trusted host logic;
the verified theorem covers only the resulting exact decoded-IR DAG. No n-ary AC
rule or wire extension is introduced.

After either dedicated AC path finds an exact ordinary decoded-IR replay, the
bridge may use the checked symmetry/alpha output transport only if that replay
node transitively contains every original cited parent. The citation-ancestry test
is trusted host-side work: omitting or failing to use a cited parent remains
fail-closed, while a replay that preserves it sends separate checked `Symmetry`
and permutation edges over wire v1. No n-ary AC rule, output transport theorem or
wire extension is introduced. Original TPTP lowering, ancestry selection and all
host witness discovery remain trusted.

### Trusted definition-collapsed demodulation boundary (2026-12-21)

After the existing equational-definition substitution, a producer demodulation
step can collapse into an existing checked rule without a real rewrite remaining
in decoded IR. If one cited non-synthetic parent instantiates the substituted
conclusion, the adapter emits the existing `Instantiation` rule, using an
explicit checked alpha-permutation edge when freshening is required. If every
cited parent belongs to synthetic definition ancestry and the substituted
conclusion is exactly a positive unit reflexivity, the adapter emits the existing
zero-parent `Reflexivity` rule and tracks that output in the synthetic-definition
pruning set.

This is host witness selection, not a new Verus theorem. The verified checker
replays the emitted instantiation or reflexivity node. Synthetic pruning remains
restricted to these tracked definition-elimination outputs that are absent from
the final root closure; genuine ordinary disconnected nodes are retained and
rejected. No new inference rule or wire extension is introduced, and original
TPTP lowering plus definition substitution remain trusted.

Recorded demodulation traces receive the same narrow treatment. If a cited
rewrite equality has become a unit reflexivity and its wire node belongs to the
tracked definition or synthetic-definition ancestry, the host omits that
zero-effect trace entry. At least one real rewrite must remain, and every such
rewrite is materialized as an existing checked Demodulation node. A trace made
entirely of collapsed definition entries falls through to the existing
instantiation/reflexivity paths. An ordinary reflexive equality is never omitted
under this rule; an uncovered ordinary citation remains disconnected and is
rejected by the decoded-DAG root-closure contract. Trace selection and ancestry
classification remain trusted host logic, not a Verus theorem.

### Trusted forward-definition substitution boundary (2026-12-22)

The bridge precollects supported parentless equational definitions before it
lowers ordinary proof clauses, so a right-hand side may name another fresh symbol
introduced later in proof order. The strict kernel's `verify_definition` still
runs in original proof order and remains the authority for role, freshness,
head variables, recursive bodies and every definition validity condition.

Precollection is host-only witness selection. A dependency walk rejects cycles
before expansion, the recursive expansion depth is capped at 512 and the existing
substitution work meter remains fail-closed. Every later definition still passes
the ordinary strict validation and becomes its existing synthetic reflexivity;
only definition-tracked nodes retain the narrow pruning policy. Forward
precollection does not add a definition theorem, wire rule or ordinary citation
exception. Original TPTP lowering, definition ordering, dependency classification
and substitution remain trusted.

### Trusted superposition-condensation boundary (2026-12-22)

The bridge may discover that the exact resolvent of an existing verified
Superposition certificate is connected to the producer conclusion by the
existing checked Condensation rule. It emits the exact Superposition node first,
then a separate Condensation node with an explicit substitution and inclusion
map. It does not rewrite the producer conclusion directly in trusted host code and
does not treat the TSTP `superposition` label as covering both operations.

Condensation discovery remains bounded host-side work. The verified checker
independently replays both decoded-IR edges. No new inference rule, theorem or
wire extension is introduced; original TPTP lowering and all host witness
discovery remain trusted.

The mathematical theorem still covers **decoded IR**, not the TPTP bytes.
Production parsing, syntax lowering, symbol assignment, host equality-orientation
discovery, alpha/permutation witness discovery, certificate discovery and
subprocess orchestration are unverified. The decoded-IR checker now validates
explicit kind-19 literal permutations and kind-20 alpha-renaming/permutation
transport; this does not verify how the host found those witnesses. Wire-v1 structural decoding and the tokenizer's limits, checked
arithmetic, and exact decimal-value/byte-span correspondence are verified by
`wire_*` with quantified postcondition `wire_tokens_span_correspondence`;
bounded byte acquisition and response I/O are still host shims. Reports explicitly retain
`production_certification=false` for
formal evidence; the dual gate relies on both this trusted bridge and the
independent strict kernel. No default certification path has been replaced.
The verified DAG contract requires an empty root and checks the declared parent
arity for each supported rule. Reflexivity, excluded-middle, and tautology
introductions may have zero parents; the adapter preserves that shape rather
than inventing dependencies. Legacy one-parent annotations remain accepted for
these rules, but their optional parent is not used by the inference.

A bounded F2 lexical pilot now verifies exact classification of a
caller-supplied ASCII unquoted identifier span: lowercase words are classified
as symbol names, uppercase words as variable names, continuation bytes are
restricted to ASCII letters/digits/underscore, and the span must begin and end at
token boundaries and be at most 64 bytes. This helper is a standalone refinement
regression only; it is not called by the TPTP parser or proof bridge. It does not
parse annotated CNF, assign symbol/variable identities, construct clauses, or
establish a byte-to-clause denotation. Quoted and non-ASCII identifiers remain
outside this pilot.

A second standalone F2 slice verifies a bounded whole-source lexical scanner.
`tokenize_bounded_cnf` accepts at most 4 MiB and 100,000 tokens, retains exact
byte spans for maximal 1–64-byte lowercase/uppercase words and the declared
parenthesis/comma/dot/disjunction/negation/equality punctuation, and skips ASCII
whitespace plus `%` line comments. Its contract establishes that every accepted
byte is either in one of those token spans or in trivia; unsupported bytes,
including quoted names, dollar words other than the exact `$false` keyword,
numbers, and non-ASCII token bytes, fail closed. Comment contents are discarded
as trivia. `$false` is retained as a distinct token for the restricted empty
clause grammar below.
The scanner is still a standalone regression: the TPTP parser and proof bridge
do not call it. It does not parse annotated CNF, assign symbol/variable IDs,
check arities, convert tokens to clauses, or establish formula denotation.
See the [lexical-tokenizer audit](../../docs/reports/audits/cnf-lexical-tokenizer-2026-11-22.md).

A third standalone F2 slice implements one **restricted annotated CNF** byte
grammar with `parse_bounded_annotated_cnf`; the local pinned full
formal/runtime/bridge/mutation gate passed on 2026-11-22.
It accepts exactly one
`cnf(lower_name, lower_role, clause).` statement (optional whitespace and `%`
line comments are lexer trivia), where a clause is `$false` or a disjunction of
at most 64 literals. Terms are upper-word variables, lower-word constants, or
unary/binary lower-word function applications; atoms are nullary/unary/binary
predicates or equality/inequality between terms. One optional `~` is supported;
its polarity composes with `!=`. Function and predicate arities are consistent
within their respective namespaces. Name and role token spans are preserved.
Repeated variable/function/predicate names map to the same `u64` IDs, and a
collision or arity conflict fails closed.

The parser rejects multiple statements, TPTP source/annotation fields,
parenthesized formulae, empty argument lists, arity above two, double negation,
`$true`, quoted or numeric names, and every other unsupported token. It caps the
source at 4 MiB, the scanner at 100,000 tokens, this parser at 1,024 tokens, each
name at 64 bytes, clause literals at 64, recursive parser depth at 64, and each
signature namespace at 512 distinct names. The verified postcondition
`cnf_parsed_clause_refines_input` combines complete lexical span correspondence,
the annotated grammar relation, exact name/role spans, signature tables, and
structural equality between the parsed clause and `view_clause` of the lowered
IR. This is a byte-grammar-to-IR theorem over a caller-supplied byte vector; it
does not verify host byte acquisition, the production TPTP AST/parser or its
lowering, include selection, or the formula emitted by MRS. It is not called by
the TPTP parser, proof bridge, or certification path. These bounds constrain
accepted inputs and checker data structures, not actual heap use, instruction
count, wall time, or OS resources.
The 2026-11-22 full gate verified the first-order core with 659 checks, reproduced
the runtime, passed all three bridge controls, and rejected all 68
verifier-negative and 54 compiled-runtime mutations (one runtime mutant uses the
per-case `rlimit 60` documented above). See the
[annotated-CNF parser audit](../../docs/reports/audits/annotated-cnf-parser-2026-11-22.md)
and the exact gate record in `docs/reference/formal-claims.json`. This gate used a
locally source-built Verus executable from pinned source commit
`cc615f27c3d3dec80a83324ed333e48f32d8686c` after the release-asset download
attempt for this run returned HTTP 404. Its binary SHA-256 is recorded in the
gate log; this does not assert byte identity with the published release binary.
Independent-runner reproduction was not run.

### Long-Term Formal Core Pilot: Cone-Gated DAG Validation (2026-12-26)

A standalone formal pilot in `cone_slicing_pilot.rs` formally proves the semantic soundness theorem
for backward-cone DAG validation without requiring 100% root-closure across unreferenced buffer nodes:
1. **Backward-Cone Reachability Specification**: Formally defines `cone_well_formed(dag, in_cone)`,
   establishing that the root empty clause $\Box$ is in the cone, and the cone is backward-closed
   under parent references ($p < i \land \text{in\_cone}[p]$).
2. **Inductive Soundness Lemma**: Proves `lemma_cone_nodes_valid<D>`, demonstrating by induction
   on topological order that all nodes marked reachable in the cone are valid in any model of the inputs.
3. **The Cone-Gated Soundness Theorem**: Proves `theorem_validated_cone_has_no_model<D>`:
   ```rust
   pub proof fn theorem_validated_cone_has_no_model<D>(
       dag: Dag,
       in_cone: Seq<bool>,
       interp: Interpretation<D>,
   )
       requires
           dag_proves_empty(dag),
           cone_well_formed(dag, in_cone),
           forall|i: int| 0 <= i < dag.nodes.len() && in_cone[i] ==> node_validated(dag, i, interp),
           (interp.clause_valid)(Clause { literals: Seq::empty() }) == false,
       ensures false
   ```
   This abstract theorem proves that, given a correctly constructed and
   backward-closed cone and locally sound nodes in that cone, the cone cannot
   have a model satisfying its input leaves. It does **not** verify that the
   Rust host adapter computes the same cone, remaps every dependency, or
   corresponds to the original TPTP proof. Host slicing and producer-side
   pruning therefore remain part of the trusted bridge TCB. The production
   Verus DAG checker still enforces its root-ancestor-closure contract on the
   wire buffer it receives.
   The later C1 actual-IR cone slice in `first_order_core.rs` lifts this
   semantic shape onto the real decoded `ProofDag`, validates every marked node,
   and bounds closure marking under the shared work meter while retaining the
   full-buffer acceptance policy. It still does not verify host cone
   construction, slicing/remapping, parser/lowering, or original proof identity;
   this abstract pilot remains a separate standalone guarantee.

### Wire-v2 / N-ary Representation Pilot (2026-12-26)

The standalone `nary_core_pilot.rs` Verus module proves an arbitrary-carrier
semantic replacement theorem for a mutually recursive, linked-list-shaped
N-ary term representation. It specifies N-ary terms/atoms, substitution and
evaluation functions, position lookup, and
`position_replacement_preserves_evaluation`. It does not verify a wire decoder,
unification or superposition rules, host encoding, or migration of
`first_order_core.rs`. The recursive `TermList` pilot is proof-of-concept
evidence for termination and replacement semantics, not the production N-ary
decoded IR or a Wire-v2 protocol theorem.

### Abstract AC Transposition and Witnessed Subset-Replacement Pilot (2026-12-26)

A standalone formal pilot in `ac_core_pilot.rs` proves abstract fold-invariance
and witness-gated subset-replacement lemmas over an arbitrary semantic domain
`D`. It is not a native production AC rule:
1. **Semantic AC Operator Axiomatization**: Evaluates arbitrary interpretations where binary
   operator `op` satisfies `is_associative` and `is_commutative`.
2. **Associative Fold Invariance**: Proves `lemma_ac_swap_head`, `lemma_ac_adjacent_transposition`,
   and `lemma_ac_fold_append`.
3. **The Transposition Network Theorem**: Proves `theorem_ac_transposition_network_preserves_evaluation`,
   establishing that any sequence of domain elements obtained by finite adjacent transposition
   networks evaluates to the exact same domain element under any interpretation satisfying the AC axioms.
4. **Prefix Subset Replacement**: Proves
   `theorem_ac_subset_replacement_preserves_evaluation`, whose pre/postcondition
   explicitly requires the consumed operands to be a prefix followed by the
   `remaining_operands` sequence. It is not a theorem about an arbitrary set
   chosen from the middle of a sequence without a reordering witness.
5. **Witness-Gated Non-Adjacent Replacement**: Proves
   `theorem_ac_witnessed_subset_replacement_preserves_evaluation`. A caller must
   supply a finite `TranspositionList` whose application exactly produces the
   prefix decomposition `consumed.add(remaining)`. Under that precondition the
   transposition theorem and prefix replacement theorem compose, so a
   non-adjacent subset is covered only with an explicit checked witness.

These modules are standalone abstract semantic pilots verified with
`--no-cheating`. They do not verify host witness discovery, TPTP annotations,
concrete term/atom decoding, or an executable AC rule in the production checker.
The production decoded-IR checker (`first_order_core.rs`) remains hash-pinned
and dispatches primitive first-order steps over wire v1.

The actual archived c502 fixture is now parsed, translated and accepted as a
local step through the subprocess boundary. Complete supported CNF DAGs,
including an essential superposition plus exact-atom-resolution refutation,
are checked against the actual artifact built and verified in formal CI.
The indexed fourteen-entry corpus also exercises full parsed TPTP refutations
through the strict/Verus dual-check path with exact node-count checks. It has
six hand-authored smoke proofs, including exact anonymous input-leaf matching
and a two-equality demodulation chain expanded into seven checked nodes, a
seven-node synthetic MRS 0.3.0
function-bearing Horn-resolution chain, and three MRS 0.3.0 proofs generated
from real TPTP v10.0.0 CNF problems: a 28-node `PUZ001-1` Dreadbury Mansion
proof using instantiation/resolution, a five-node `SYN343-1` proof using
condensation/subsumption resolution, and a 30-node `PUZ001-2` equality proof
using superposition, equality resolution, demodulation and subsumption
resolution. The `PUZ001-2` proof expands a symmetric source equality into an
explicit symmetry node before superposition. One `PUZ001-1` conclusion has its
literal order normalized to the exact ordered-resolvent contract. The corpus
also includes four archived Prover9 2026-6A proofs from the public TPTP
solution archive: `SYN343-1` (9 checked nodes), `SYN052-1` (17, including
first-order resolution and copy condensation), `PUZ001-1` (39), and
`PUZ001-2` (53, equality/paramodulation). Their v9.3.1 proofs are checked
against the vendored v10.0.0 problems after strict source/formula validation and
bounded adapter normalization of FOF universal clauses, condensation in
`copy`, equality symmetry in `copy`, Prover9 `paramod`, and
resolution/superposition literal order. All vendored
problems and proof fixtures match their
SHA-256 and node-count records in `supported-rules.json`. For
each case, formal CI mutates the first cited parent to a different existing
input, replaces its first inference with an unsupported rule, adds an
otherwise-valid but disconnected input node, and forges a nonempty root; none
may produce a certified result. The corpus is not a representative competition
archive; these four external Prover9 solutions do not establish campaign
provenance or representative archived coverage.
Exact-atom resolution has a separate semantic theorem and executable checker;
it removes one occurrence per parent with identical complementary atoms and
does not implement pivot unification. The three-clause c502 fixture is not the
complete MRS refutation. A supplied MRS 0.2.3 stdout transcript is recorded by
SHA-256, with its nine-node c502 ancestor closure retained as
`fixtures/SWV406+1-c502-proof-context.p`. The bridge runs the exact archived
c27/c39/c502 step through `check_tptp_step` and rejects a forged conclusion.
The transcript's reported local benchmark path does not independently establish
official competition provenance.
This does not formally check the FOF NNF/skolemisation/CNF ancestry of c27 and
c39 or certify the complete refutation; the full transcript includes AVATAR/SAT
rules outside the verified whitelist.
Separately, `fixtures/` preserves a complete public Leo-III THF TSTP solution for
SWV406+1; the adapter parses it and returns `Unknown` at the unsupported-type
guard before lowering. That is a negative fail-closed regression, not
supported-proof coverage or certification.
The public SPASS 3.9 `SYN343-1` archive is also retained as an unsupported negative
screen with both raw-archive and normalized-fixture hashes. Its lowercase `u` and
`v` parse as TPTP constants, so anonymous leaves do not match the supplied clauses
under the accepted equivalence, and its contraction steps receive no source-specific
recasing. The adapter rejects before invoking the Verus runtime; this is not a
positive SPASS proof or evidence for a SPASS variable convention.
Loaded-job bridge tests also resolve selected and nested includes through the
ProoVer loader, then require the same formal DAG gate to accept; introducing an
unselected premise into the resolved problem is rejected by the adapter. Include
path resolution and selection filtering remain trusted loader behavior. The
loader rejects cycles found on a canonicalized active path and limits one job to
64 active include files and 1,024 include occurrences. Proof-DAG file input
remains capped at 32 MiB. TPTP problem and included-source files have no
per-file or aggregate byte ceiling. These are ordinary trusted Rust bounds, not
a verified include resolver or an exact parser/AST-memory ceiling; path
resolution, selection filtering, parsing, and lowering remain trusted behavior.

Build evidence records source commit/dirty state/hash, artifact SHA-256, Verus
binary SHA-256/version, effective Rust toolchain, support manifest and exact
strict verification flags. The sidecar also records the exact support-manifest
source hash. The build rejects a Verus release or effective toolchain that
differs from the checked-in pin. Artifact execution uses a private read-only byte
snapshot of the hash-checked caller binary, reducing check/launch replacement
risk. The bridge requires the adjacent bounded sidecar to name that artifact
hash and checks the manifest copy/hash before execution. Reports from an invoked
runtime include the full supported-rules manifest and both manifest and
build-evidence hashes; an adapter preflight `Unknown` may precede any runtime
report. The sidecar is trusted build metadata, not part of the Verus theorem or
evidence that TPTP lowering is verified. On Unix, the child has a cleared
environment, `/` cwd, a private process group, 600 s CPU, 4 GiB address-space,
1 MiB file-size and zero core-dump limits; Linux also sets `NO_NEW_PRIVS`.
Startup or rlimit failures cannot certify. Same-host double compilation is
checked. A two-independent-runner same-image comparison is configured, but its
result is pending; cross-distribution reproducibility and verified TPTP lowering
remain open.

The current mutation inventory has 77 verifier-negative checks and 60
compiled-runtime checks plus one valid assumption probe (accepted without strict mode,
rejected with `--no-cheating`). The added verifier-negative mutation drops the
actual-IR cone empty-root obligation; compiled-runtime mutations cover the
closure-to-node counter reset, closure coverage charge and closure parent-edge
charge. Prior claims that the redundant target-freshening guard mutation failed
were incorrect; the actual forbidden-image check is now mutated and rejected by
Verus. The detailed historical notes below are superseded where they describe
no serialized interchange or MRS caller.
The additional runtime mutation weakens decimal-digit validation and maps a
non-ASCII byte to a digit; its malformed-request response regression must fail.

## Claim currently supported

The pinned `verify.sh` run verifies the listed Verus specifications, proofs, and
executable refinements. `first_order_core.rs` includes a universally closed
semantic superposition theorem for standardized parents and a proposed common
unifier. Successful `check_superposition_and_replay` now establishes the semantic
premises and proves universal validity preservation for its exact conclusion.
It also contains a bounded literal-permutation comparator, whose
forward/inverse witness preserves duplicate occurrences and whose verified
semantic lemma preserves clause validity. A one-parent kind-19 node dispatches
the comparator through the DAG and wire checker under the cumulative work meter.
Kind 20 composes that exact occurrence map with a bounded sequence of variable
transpositions. Each transposition is bijective by construction; the checker
replays the whole clause through every swap and the combined semantic lemma proves
validity preservation. The host now emits explicit kind-19/kind-20 nodes instead
of rewriting alpha/permutation-normalized input leaves or replayed conclusions
into a different IR clause. Host witness discovery, parsing, lowering and the
other transformations remain outside the verified contract.
`check_dag_superposition_step` checks the certificate against its cited parent
nodes and conclusion and proves local entailment from universally valid parents.
The ground-unit checker and fixed two-literal schema are narrower verified
artifacts. `certify_dag` connects executable per-node validation to topological
induction. Its `Certified` result proves `dag_inputs_unsatisfiable`: no
well-formed interpretation satisfies every supplied input clause under universal
closure. Exact leaf membership is checked, not assumed; the API takes no model
or semantic-validity arguments. The legacy structural entry point still returns
`Unknown` for valid graphs. The reverse topological closure traversal computes
a marked root cone in `RootClosureResult` bounded by
`MAX_ROOT_CLOSURE_NODES = 1_048_576`; the actual-IR theorem
`validated_proof_dag_cone_has_no_model` proves that when every marked node is
locally validated and every parent of a marked node is marked, no interpretation
satisfies the cone input leaves and validates the empty root. `certify_dag`
still requires every received node to be marked, retaining the full-buffer
closure policy and rejecting a disconnected off-cone node. Closure
initialization, cursor visits, parent-edge processing and final coverage all
charge the shared work counter; the 8-node, 8-parent-edge shared-ancestry DAG
accepts at exact closure work 32 and returns `Unknown` one unit short.
Executable controls cover shared ancestry, missing/out-of-range/forward
parents, forged conclusions, nonempty roots, invalid local nodes, disconnected
nodes, exact node/input/work cutoffs, zero work, and closure counter-reset,
coverage-charge and parent-charge mutants. Host root selection, parser,
lowering, binary process and original proof identity remain outside this slice.
The complete C1 gate is archived in
[`docs/results/verus-release-20270101-actual-ir-cone/`](../../docs/results/verus-release-20270101-actual-ir-cone/README.md).
`certify_dag` now threads one mutable counter through structural preflight,
root-ancestor closure and every node validation; no phase or node replenishes the
caller’s ceiling. Supported inference branches pass that same counter through
parent/structure charges and local replay. A multi-node exact-cutoff regression
and compiled resets at the structural, closure and node-validation handoffs test
the composition. The source audit confirms that no `_with_work` helper resets the
caller-owned meter and that the certified path uses those shared-counter variants.
`dag_exact_cumulative_replay_work` is true in checker-defined work units across
structural preflight, closure, node replay and nested helpers. These units are not
an instruction-level or cycle-accurate cost model.
Input-leaf validation charges both clause structures for every candidate in its
repeated exact-membership scan, with a runtime regression for the exact cutoff;
structural preflight charges both operands on every exact
certificate-clause comparison against a cited parent or the node conclusion for
superposition, first-order resolution, equality resolution, factoring, subsumption
resolution, weakening, demodulation, instantiation and condensation. A fixed
superposition DAG accepts at the exact 128-unit structural cutoff and rejects at
127; a compiled mutation that bypasses the source-parent comparison charge must
fail that regression. The runtime suite also exercises standardized-parent collision
rejection, malformed/deep target paths, mismatched pre/post-freshening paths,
out-of-range atom slots and forged conclusions. A superposition certificate
with a target freshening that collides with a source-fresh variable is rejected,
alongside a disjoint positive control. A compiled-runtime mutation removes
source-fresh images from both target avoid sets; the mutant still passes
`--no-cheating` verification but must fail at the collision-specific runtime
assertion. This checks the standardized-apart representation policy, not an
extra premise of the semantic soundness theorem.
The standalone superposition check carries one counter from outer structure
charges through certificate preflight and replay: clause-variable collection,
coverage/membership scans, domain uniqueness, binding lookups/copies, avoid scans,
injectivity, freshened-clause materialization, unifier application/comparison,
path equality, selected-subterm lookup, both-parent substitution, target
replacement, resolvent construction and exact output comparison.
Exact 4/3 freshening/path, sequential 7-unit, 5/4 selected-term, 21/20-unit,
11/10-unit, 12/11-unit and 23/22-unit regressions exercise these boundaries;
compiled mutations remove lookup, clause-literal, materialization,
unifier-comparison, path-comparison, selected-term, replay substitution,
replacement, build, comparison, preflight/replay handoff, DAG-superposition handoff,
first-order-resolution DAG handoff, equality-resolution deletion/DAG,
clause-factoring DAG, equality-factoring pivot/DAG, subsumption literal/DAG,
weakening DAG, instantiation/condensation DAG, demodulation DAG, nullary/exact-
resolution DAG handoffs, reflexivity comparison/DAG charges, transitivity
comparison/DAG charges, excluded-middle atom/DAG charges, congruence comparison/DAG
charges, tautology atom/DAG charges, literal-permutation witness/DAG charges,
and resets at the three outer DAG handoffs.
A computed boundary
funds exactly the standalone structure/preflight work and requires replay to fail
closed at its first charge. The DAG per-node validator carries parent-index,
node-clause and cited-parent comparison work into local replay meters for
superposition, nullary/exact and first-order resolution, equality resolution,
clause factoring, equality factoring, subsumption resolution, weakening,
instantiation, condensation, demodulation, reflexivity, transitivity, symmetry,
excluded middle, congruence and tautology.
The global meter now covers the outer DAG phases, supported rule paths, and
repeated exact certificate-to-parent/conclusion comparisons in structural
preflight. The 8/7 transitivity fallback scan regression and compiled mutant
complete the last identified conditional-scan gap; supported local cutoffs and
the whole-DAG composed cutoff exercise the accounting boundaries.
First-order binary-resolution replay also has a shared local work counter for
collection, freshening, unifier application, pivot comparison, resolvent
construction and conclusion comparison; its pivot atom meter has a 4/3 cutoff
mutation test. The first-order resolution DAG wrapper carries its per-node work
into this meter; an exact composed node cutoff and reset mutant guard the handoff.
Equality-resolution replay also shares its local meter across unification,
substitution, pivot deletion and conclusion comparison; a 4/3 deletion cutoff
and compiled mutation test the work charge. Its DAG node path has the exact
composed-cutoff and counter-reset mutation checks.
Clause factoring replay shares work across domain validation, substitution,
pivot comparison, deletion and exact conclusion comparison; the DAG node path
has a composed-cutoff/reset-mutant test as well.
Equality factoring replay shares a meter across unifier application and left-pivot
comparison, substitution of the clause, resolvent construction and exact comparison.
The 5/4 pivot cutoff and its compiled charge-removal mutant exercise that meter; the
DAG node path also has an exact composed cutoff and reset mutation.
Subsumption-resolution replay shares work across collection, freshening, unifier
application, pivot and mapped-literal comparisons, deletion and exact comparison.
Its literal comparator has a 3/2 cutoff mutation test, and the DAG node path carries
parent comparisons into replay under an exact composed cutoff/reset mutant.
Weakening replay meters its inclusion-literal matching; the DAG wrapper's shared
counter is checked by an exact composed cutoff and reset mutation.
Instantiation and condensation also share work across local substitution/inclusion
checks, cited-parent comparisons and replay. Their per-node exact cutoffs and
counter-reset mutants check each DAG handoff.
Demodulation shares work across path comparison, target/equality collection and
freshening, unifier application, selected-term matching, replacement and conclusion
comparison; its DAG wrapper has an exact composed cutoff and reset mutation.
Nullary and exact-atom resolution DAG checks share node/parent structure work with
resolvent construction and conclusion comparison; both handoffs have exact composed
cutoffs and counter-reset mutations.
Reflexivity meters its term-equality comparison and carries the node counter through
its DAG wrapper; a 5/4 local cutoff and compiled reset mutant test the boundary.
Transitivity shares its meter across clause matching, candidate orientation checks
and equality-term comparisons. Its 12/11 local cutoff and exact composed DAG cutoff
are protected by comparison-charge and counter-reset mutations.
The unchanged-clause transitivity fallback now charges each candidate-scan iteration;
its 8/7 exact cutoff and compiled charge-removal mutation guard the otherwise skipped
non-equality-literal scan.
Symmetry shares work across candidate equality orientation and unchanged-literal
matching. Its 3/2 local comparison cutoff and independently computed DAG cutoff are
guarded by charge-removal and counter-reset mutations.
Excluded middle shares work across polarity and atom checks, including the DAG node
wrapper. A 3/2 local cutoff and exact composed cutoff/reset mutation cover both charges.
Congruence shares work across recursive orientation checks, unchanged binary siblings,
and the clause/DAG wrappers. The 5/4 local cutoff and exact composed node cutoff have
compiled charge-removal and counter-reset mutations. Verifier-negative mutations that
remove the unchanged-sibling or nested unary function-symbol check are rejected too.
Tautology meters reflexive-equality and complementary-literal scans, also in structural
preflight. Its 4/3 local comparison cutoff and exact DAG cutoff have charge-removal and
counter-reset mutations.
Exhaustion of the shared global counter in any phase or node fails closed; no
phase or node receives a replenished budget share.

This certifies the supplied wire-decoded IR input clauses, not a parsed TPTP
problem. Wire-v1 structural decoding and decimal tokenization are verified; the
TPTP/MRS lowering remains trusted adapter code. The bridge and runtime fixtures
exercise the interchange boundary. The DAG dispatch includes first-order
resolution, equality resolution, clause and equality factoring, subsumption
resolution, weakening, demodulation, clause instantiation, clause condensation,
equality reflexivity, equality transitivity, equality symmetry, clause excluded
middle, equality congruence, clause tautology, and witnessed literal-permutation
normalization in addition to superposition and exact-atom resolution. Each
accepted replay is bound to its declared parent
edges (or has no edges for a zero-parent tautology introduction) and its
conclusion, and proves local universal-validity preservation.
Exact and standardized first-order resolution accept equality pivots in either
ordered or swapped orientation; executable regressions cover both forms.
Compiled refutations certify from nonempty inputs with the audited cumulative
work-unit counter. Broader inference rules remain open.

The compiled runtime regression also exercises an exact `SWV406+1:c502` local
superposition certificate. It standardizes the c27 and c39 parents apart, binds
variables from the target parent, substitutes across the complete parents,
rewrites the nested selected occurrence and checks c502's exact ordered
conclusion; a forged conclusion is rejected. This local IR result does not
parse the archived TPTP fixture or certify the complete archived TSTP proof.
The runtime suite also accepts an independently constructed step in which the
unifier binds a freshened source variable to a ground target subterm.

The machine-readable support declaration is
[`supported-rules.json`](supported-rules.json). Unsupported rules and
unimplemented paths must not be treated as certified.
The intended rule premises and substitution convention are documented in
[`RULE_CONTRACT.md`](RULE_CONTRACT.md). Complete
hygiene/resource refinement, and production integration remain open; no
production-certification claim is made.

## Trusted computing base

The proof claim depends on:

- the pinned Verus binary and its verification-condition generation;
- the SMT solver bundled/used by Verus;
- the specifications/refinements supplied by the pinned vstd library;
- the Rust toolchain pinned by the Verus repository's `rust-toolchain.toml`;
- Rust/LLVM compilation of the checked Verus source;
- the shell/Nix/CI commands selecting source files, tools, and flags; and
- the current unverified TPTP adapter, request encoder, byte-acquisition /
  response host shims, and MRS integration boundary.

Verus does not prove its own verifier or the compiler. Until the input adapter is
verified or losslessly checked by the verified side, it remains trusted. A
successful verifier run is evidence about the checked source under this TCB; it
does not by itself certify arbitrary TSTP proofs or the MRS strict-kernel code.
The formal verification command enables Verus `--no-cheating` for every proof
module, so verifier-recognized escape hatches (including
`assume_specification`) fail verification in addition to the separate lexical
source audit. That audit recursively covers every `.rs` file under the checker
directory and requires a matching strict invocation in `verify.sh`; a unit
regression rejects a nested source omitted from the verification list. It does not
audit Rust modules outside this formal directory.

The CI-installable Verus executable is pinned to the published release
`0.2026.12.06.d8ac11a` (tag `release/0.2026.12.06.d8ac11a`), source commit
`d8ac11accc6e2977d3f2b528d81cca437b47f18f`, with a verified Linux x86_64 asset
SHA-256 recorded in `verus-toolchain.json`. Its `rust-toolchain.toml` declares
Rust `1.100.1-x86_64-unknown-linux-gnu`, matching the requested toolchain.
`verify.sh` records both requested and effective values. CI uses this checked-in
manifest directly for installation, verification, and runtime builds; there is
no rolling-release discovery or per-run manifest generation. The earlier
2026-11-21 rolling-release installer and verification evidence remains archived
at [`docs/results/verus-release-asset-404-20261121/`](../../docs/results/verus-release-asset-404-20261121/)
as history for that previous pin. Updating the current pin requires a fresh full
verification run and recorded evidence.
The full local source/runtime/bridge/mutation gate for the prior
`0.2026.11.22.1ce6a59` release passed on 2026-11-23 with module counts
`5 / 668 / 5 / 5`, zero errors, all bridge tests passing, and all 69
verifier-negative plus 55 compiled-runtime mutations rejected. The current
`0.2026.12.06.d8ac11a` pin passed `5 / 727 / 5 / 5`, plus 76 verifier-negative
and 57 compiled-runtime mutations on 2026-12-10/11. The slow closure-composition
mutant required a split rerun at SMT rlimit 240. Current evidence is archived in
[`docs/results/verus-release-20261210/`](../../docs/results/verus-release-20261210/).
The same pin re-verified at source commit `f9a97dc` on 2026-12-17, after
raising the wire ceilings (1,048,576 nodes/inputs, 256 MiB requests,
1,000,000,000 work bound, 600 s / 4 GiB child limits) and updating the
runtime regressions to the new bounds, passed `5 / 729 / 5 / 5`, plus 76
verifier-negative and 57 compiled-runtime mutations, in a single run;
evidence is archived in
[`docs/results/verus-release-20261217/`](../../docs/results/verus-release-20261217/).
The same pin re-verified at source commit `bd108d5` on 2026-12-17
after the bridge gained FOF problem clausification (producer
clausifier for inputs, transformation-chain aliasing, predicate-
definition binding, unused-input pruning) passed the same gate in a
single run; the checked Verus sources are unchanged from the ceiling
gate. Evidence is archived in
[`docs/results/verus-release-20261217-fof/`](../../docs/results/verus-release-20261217-fof/).
A further adapter-only bridge gate at dirty parent `795c025` pruned
explicitly tracked, disconnected synthetic FOF-clausification and
definition-elimination nodes. It passed `5 / 729 / 5 / 5`, 76 verifier-negative
and 57 compiled-runtime mutation controls, plus all 11 ignored bridge tests;
the 14-entry corpus retained exact node counts and its disconnected genuine-input
mutations remained rejected. Evidence is archived in
[`docs/results/verus-release-20261217-synthetic-prune/`](../../docs/results/verus-release-20261217-synthetic-prune/).
The next bridge-only gate at source commit `cc8a63b` elaborated multi-parent
`ac_normalization`, `ac_superposition`, and `ac_resolution` steps into bounded
checked demodulation, symmetry, instantiation, superposition, and resolution
nodes. It passed `5 / 729 / 5 / 5`, 76 verifier-negative and 57 compiled-runtime
mutation controls, all 12 ignored bridge tests, and the exact 14-entry corpus
with disconnected genuine-input mutations retained. The 2026-12-11 shadow
corpus's `unsupported parent count` layer fell from 156 to 0; 12 additional
proofs reached formal certification, while genuine disconnected AC-context
premises remain fail-closed rather than being pruned. Evidence is archived in
[`docs/results/verus-release-20261217-multiparent-ac/`](../../docs/results/verus-release-20261217-multiparent-ac/).
The subsequent superposition bridge slice at `57fb5c3` allowed ordinary
superposition to replay reverse source equality with an explicit checked
symmetry node and alpha-freshened definition-collapsing parents before checked
instantiation. Its pinned gate passed `5 / 729 / 5 / 5`, 76 verifier-negative and
57 compiled-runtime mutations, and all 13 ignored bridge tests while retaining
fail-closed forged and disconnected controls. The exact 14-entry corpus retained
its node counts and is recorded in
[`docs/results/verus-release-20261217-superposition/`](../../docs/results/verus-release-20261217-superposition/).
The recorded-demodulation bridge slice replays exact cited rewrite paths into
bounded, checked Demodulation nodes instead of discarding the producer's
`demodulation_steps(...)` witness. Its full gate evidence, forged seven-step
regression, and exact 14-entry corpus are archived in
[`docs/results/verus-release-20261218-recorded-demod/`](../../docs/results/verus-release-20261218-recorded-demod/).
The FOF CNF-candidate slice adds checked literal/alpha transport before the
existing weakening/instantiation fallback. Its gate and corpus evidence are
archived in
[`docs/results/verus-release-20261218-cnf-alpha/`](../../docs/results/verus-release-20261218-cnf-alpha/).
The subsumption-resolution equality-symmetry slice records each required active
orientation as a checked Symmetry node and retains synthetic ancestry needed to
reject disconnected proof DAGs. Its gate and corpus evidence are archived in
[`docs/results/verus-release-20261218-sr-symmetry/`](../../docs/results/verus-release-20261218-sr-symmetry/).
The multi-parent FOF CNF slice unions only the cited parents' clausified
candidate sets, then emits an existing checked one-parent transport from an
exact IndexedInput candidate; definition aliases are pruned as synthetic nodes
without weakening disconnected genuine-proof rejection. Its gate and corpus
evidence are archived in
[`docs/results/verus-release-20261218-multiparent-cnf/`](../../docs/results/verus-release-20261218-multiparent-cnf/).
The previous release metadata, verification log, and checked-source identities are archived at
[`docs/results/verus-release-20261123/`](../../docs/results/verus-release-20261123/).
This does not constitute a full independent-runner verification.
The first-order core and reproducible runtime builds use the explicit Verus SMT
`--rlimit 60`; the newer Verus release requires the higher bound for the CNF
lowering loop, while the default limit of 10 reproducibly exhausted resources in
the structural-preflight loop. Compiled-runtime mutations use `--rlimit 60` by default.
Sixteen targeted compiled-runtime mutations have per-case `--rlimit 60`
overrides, while two slow runtime mutants (closure-composition and subsumption
literal-comparison charge) use `--rlimit 240`. The mutation inventory and
[indexed-input audit](../../docs/reports/audits/f2-indexed-input-2026-11-24.md)
record them separately from the unmodified checker limit.
The gate records each exception. `verify.sh`
detects the available CPU count and uses it for Verus verification threads by
default (`VERUS_THREADS` overrides this); runtime compilation uses the same setting.
Verifier-negative mutations keep the default SMT limit and run as one-thread
Verus processes in a pool sized to the detected CPU count by default
(`VERUS_MUTATION_WORKERS` overrides the pool size). These settings change solver
resource use and scheduling, not the verified specification.

## Verification evidence

`verify.sh` can write a CI artifact with `VERUS_LOG=/path/to/log`. The log
records the source commit, Verus binary SHA-256, requested and effective Rust
toolchains, verifier version/output, source-audit result, and per-module verification counts. CI
uploads that log even when a later gate fails. Local verification does not
retain a build artifact unless `VERUS_LOG` is set.
`mrs-tools verus-runtime-check` also compiles the core twice and compares executable SHA-256
values before running it; this currently checks byte reproducibility on one
host and toolchain only. CI additionally builds the runtime and evidence sidecar
on two independent GitHub-hosted Ubuntu 24.04 runners and requires byte equality
for both artifacts. This checks independent-host reproducibility for the same
pinned OS/toolchain, not cross-distribution reproducibility; it remains
unestablished until that CI comparison passes.

The verification gate enforces 77 verifier-negative mutations across inference
replay, DAG dispatch (including rejection of a forged permutation witness and
omission of the actual-IR cone empty-root obligation), wire tokenization,
bounded CNF lexical tokenization, and the restricted annotated-CNF parser. The
alpha-transposition case targets the lookup lemma that connects the executable
swap representation to its inverse proof.
Each mutated temporary source must fail Verus verification. This samples key
executable/model refinement contracts; it is not comprehensive threat-model
coverage. Sixty
compiled-runtime mutations cover root-ancestor closure and its coverage,
parent-edge and closure-to-node reset charges, input and node identity,
target-parent freshening, freshening and replay work charges, clause/term
comparison, and shared work across local inference replay and DAG nodes. Each
must fail its corresponding runtime regression. The gate also compiles and runs
positive and negative DAG and annotated-CNF parser examples via
`mrs-tools verus-runtime-check`; the ordinary Rust `main` assertion is a test
oracle outside the verified certification API. The new parser mutations target
negated-inequality polarity, exact formula name/role binding, inconsistent symbol
arity, repeated variable identity, byte-name comparison, function/variable
ID-collision rejection, exact `$false` token bytes/boundary, and the literal-
permutation shared-meter handoff.
The mutation suite injects `#[verifier::assume_specification]` into a temporary
source copy and requires `--no-cheating` to reject it.
Resolution-step fixtures additionally cover complementary pivots, wrong symbols,
forged conclusions, out-of-range pivots and work-limit exhaustion.
Resolution DAG fixtures cover unit and context-bearing refutations, omitted
contexts, duplicate pivot occurrences, wrong parents/orientation and self-parent
references. New mutations reject omitted oriented polarity, skipped DAG rule
replay and checking a parent instead of the claimed conclusion.
An additional runtime regression rejects a disconnected but valid input node
and exercises both zero-budget and exact-threshold closure exhaustion/success.
Input-leaf comparison regression exercises three candidates, accepts at the
exact 15-unit node budget and rejects at 14. A compiled-runtime mutation that
removes the repeated node-clause charge must fail this regression. The target
freshening mutation omits source-parent fresh images from both target avoid sets;
its compiled program must fail specifically at the parent-variable collision
assertion. Freshening-budget mutants remove the binding-lookup, collection-literal
or materialization charge and must fail their exact local meter regressions. The mutation runner enforces the
expected inventory counts so an accidental removal of either verifier-negative
or compiled-runtime coverage fails the gate.
The literal-permutation regression checks reordering with repeated literals,
duplicate and out-of-range witnesses, mismatched clauses, zero work, and the
exact standalone and DAG-node cutoffs; compiled mutants remove the inverse-
witness scan charge or reset the DAG node's shared meter. The wire dispatch
fixture also exercises a complete refutation through kind 19 and malformed
forward/inverse witnesses.

The semantic carrier guard additionally mutates well-formedness to require a
singleton domain. Its explicit verification root is the opaque-carrier semantic
regression, so the changed definition is tested through a caller that proves a
valid nonsingleton model, not only as a postcondition-free spec definition.

## Re-audit triggers

Changes to semantic definitions, the superposition theorem, verified replay,
toolchain pins, verifier invocation, support manifest, or any trusted input
bridge require review and re-verification. Historical certification counts
must not be attributed to this checker until a production integration gate is
passed.
