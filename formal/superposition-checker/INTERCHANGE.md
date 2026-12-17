# Wire v1 and MRS integration

## Running the integration

Build the **same source verified by Verus** into a standalone checker:

```sh
nix develop .#verus -c bash formal/superposition-checker/build-runtime.sh /tmp/opencode/mrs-verus-checker
```

The command first requires the selected Verus binary to report the pinned Verus
version and effective Rust toolchain, then compiles with `--no-cheating` and the
same SMT resource limit as `verify.sh`. It prints the artifact SHA-256 and writes
`OUTPUT.json` containing the artifact/source hashes, source commit/dirty state,
Verus binary hash/version, toolchain, support manifest and exact source hash,
verified build flags, and the verified versus unverified boundary. The runtime
bridge requires this adjacent sidecar to match the executable hash; a missing or
inconsistent sidecar returns `Unknown`. On ordinary Linux run the script with
`bash` directly. Use an existing output directory. Verification never
downloads/builds a checker implicitly. The caller explicitly supplies the
expected artifact SHA-256.

```sh
nix develop -c cargo run -p mrs-proof-kernel --example verus_shadow -- \
    shadow /tmp/opencode/mrs-verus-checker SHA256 problem.p proof.p
# Replace shadow with gate to require BOTH independent checkers to accept.
```

The production ProoVer CLI also accepts these opt-in modes (both imply strict):

```sh
nix develop -c cargo run -p mrs-proover --bin mrs-proover -- \
    --verus-gate /tmp/opencode/mrs-verus-checker --verus-sha256 SHA256 \
    formal/superposition-checker/fixtures/superposition-refutation-proof.p
```

`--verus-shadow PATH` reports formal evidence while retaining the independent
strict verdict. `--verus-gate PATH` suppresses `VerifiedGood` unless both checks
accept. Both require `--verus-sha256 HASH`; `--time` sets the subprocess deadline
(10 s default, capped at 60 s). Formal telemetry is written to stderr.
Reports from an invoked runtime are serialized as JSON and include the
supported-rule/limits manifest, manifest SHA-256 and build-evidence SHA-256.
Adapter preflight `Unknown` results may precede any runtime report. These hashes
and manifest are trusted build metadata, not additional verified theorem
premises.

APIs:

* `mrs_proof_kernel::verus::check_tptp_step`: parse a real TPTP artifact, discover
  a certificate for its named parents/conclusion, invoke local verified replay.
  The archived c502 fixture traverses this path in CI.
* `check_tptp_dag`: lower the problem and entire proof, bind input leaves to the
  problem, reconstruct inference certificates, invoke `certify_dag`.
* `verify_with_shadow`: return the independent strict verdict and formal IR
  evidence separately. Formal Unknown does not affect the strict verdict.
* `verify_with_verus_gate`: explicit opt-in gate requiring strict `Certified`
  **and** formal `CertifiedDagIr`. Any failure, mismatch, unsupported construct,
  timeout, process error or malformed response suppresses certification.
* `mrs_proover::strict::{verify_loaded_job_with_verus_shadow,
  verify_loaded_job_with_verus_gate}`: loaded-job integration, including linked
  problem provenance. The loader recursively resolves includes and applies each
  include selection only to formulas imported from that target file, then merges
  the selected closure and clears directives before formal-adapter entry. Loader
  tests cover nested selection. The resolver/parser remain trusted host code;
  the Verus bridge itself rejects residual include directives. Before lowering,
  both problem and proof snapshots now check formula count, name, role, and full
  canonical formula text (including inference annotations) after AST serialization
  and reparsing. This is a fail-closed host-side consistency check, not a verified
  refinement from original input bytes.

The CLI example reads standalone files; unresolved includes return Unknown.
These APIs do not change the default strict kernel or prover output behavior.

## Trust boundary and supported subset

The main theorem and supported rule/DAG checks are generic over arbitrary
semantic carrier `D`, with nonempty `ISet<D>` domains and total interpretation
maps. No numeric/cardinality/`Copy`/`Clone`/Rust `Eq` bound is imposed. The wire's
`u64` values identify symbols/variables, not denotations. The native host uses
the `int` specialization of the same generic functions, but no semantic model
values occur in executable inputs. Nonnumeric enum and integer-set carriers run
the regression aggregation and dispatch tests. Direct parametric semantics
requires no countable-model transport; original TPTP/signature lowering remains
trusted. No wire tag or runtime syntax support is added.

The Verus theorem covers the **decoded IR**. Wire-v1 version/tag/field/count
validation, recursive term/clause/certificate/DAG decoding, command dispatch,
and ASCII whitespace/unsigned-decimal tokenization are Verus-verified by
`check_wire_tokens` and `wire_tokenize`, including digit limits and checked
`u64` accumulation. The host shim only acquires a bounded byte buffer and
performs process I/O/response formatting. Production TPTP parsing and lowering,
numeric symbol assignment, wire request encoding, certificate discovery,
equality orientation, ordered alpha matching, and subprocess orchestration
remain unverified. Build-time evidence records the pinned Verus executable and
labels the verified decoder separately from these host-side boundaries. The opt-in
gate remains a trusted-adapter dual-check, not an end-to-end verified TPTP
certifier. Its positive result requires the independently implemented strict
kernel. Shadow results always carry `production_certification=false` to prevent
mistaking them for an independent formal certification of the original proof.
A separate F2 lexical pilot verifies classification of a supplied bounded
ASCII unquoted-identifier span, but the TPTP parser does not call it; it does not
parse annotated CNF or establish symbol identity or clause meaning.
A second standalone F2 slice verifies `tokenize_bounded_cnf`: for inputs up to
4 MiB it emits at most 100,000 exact spans for the restricted lower/upper-word
and clause-punctuation vocabulary, with ASCII whitespace and `%` line comments
as trivia. Quoted and dollar-word tokens other than the exact `$false` keyword,
numbers, non-ASCII token bytes, and all other unsupported token bytes fail closed;
comment contents are skipped.
It is not called by the TPTP parser or proof
bridge, and does not parse clauses, assign IDs, check arities, or establish
formula denotation.
See the [lexical-tokenizer audit](../../docs/reports/audits/cnf-lexical-tokenizer-2026-11-22.md).
A third standalone F2 slice has passed the local pinned full gate:
`parse_bounded_annotated_cnf` accepts one
restricted `cnf(name, role, clause).` statement and returns its exact name/role
spans, token stream, syntax tree, signature tables and lowered `ExecClause`.
It verifies lexical coverage through the exact token-to-clause relation
`cnf_parsed_clause_refines_input`; repeated names share collision-checked IDs,
arity conflicts fail closed, and polarity covers both `~` and `!=`. The accepted
grammar is capped at 1,024 parser tokens, 64 literals, recursion depth 64, 512
names in each signature namespace, function/predicate arity two, 64-byte names,
and the lexer's 4-MiB byte ceiling. It accepts `$false` as the empty clause and
rejects source annotations, multiple statements, quoted/numeric/typed names,
`$true`, parenthesized formulae, empty argument lists and all other unsupported
syntax. This formal parser is still a standalone regression: it is not the
Winnow parser and is not dispatched by TPTP parsing, lowering, include loading,
the proof bridge or certification. Its byte input is caller-supplied; acquisition,
closure authenticity and production status are unchanged. The bounds constrain
accepted data, not a verified heap, instruction or wall-clock budget. See the
[annotated-CNF parser audit](../../docs/reports/audits/annotated-cnf-parser-2026-11-22.md)
for the source-built Verus binary qualification and exact gate identities.
Further standalone F2 slices implement complete multi-statement document
syntax partitioning (`parse_bounded_cnf_document_syntax`), document-level
shared symbol lowering with clause-local variables (`lower_cnf_document_syntax`),
and a standalone byte-to-DAG composition (`certify_cnf_axiom_document`) that
requires all statements to be axioms and positionally matches the lowered
clauses to the decoded DAG inputs before replay. These slices remain standalone
verification regressions: they do not replace Winnow, resolve includes, or
certify production TPTP proofs.
The ProoVer proof-DAG loader retains a 32-MiB input cap for proof files, but
imposes no per-file or aggregate byte cap on TPTP problem and included-source
files. Include depth, occurrence count, and cycle checks remain. These trusted
host behaviors do not prove parser/AST memory use or include-path correctness.

Problem inputs remain CNF with uninterpreted first-order predicates/functions of
arity at most two, equality, variables and a singleton positive `$false` empty
clause. Proof nodes may also use a restricted FOF clause representation: an outer
universal prefix followed by a disjunction of ordinary predicate/equality
literals. Existentials, other connectives, FOF sequents, defined/system symbols,
interpreted functions, numbers, distinct objects, larger arities, typed
declarations, unimplemented rules and conjecture transformations return
Unknown. Literal order and multiplicity are preserved except at the explicitly
checked input, clausify, resolution and superposition normalizations described
below, and by explicit kind-19 literal-permutation or kind-20
alpha/permutation DAG nodes. No unsupported literal is silently dropped. A
shared signature check rejects inconsistent symbol arities.

Input leaves require `file(...)` provenance and a strict-kernel match on source,
compatible role and formula. Named sources must also match the problem formula
name. If a producer writes the formula name as `unknown`, the complete leaf
formula must instead match at least one role-compatible premise under bounded
leaf equivalence; the source path alone never identifies a premise. This accepts
equivalent anonymous leaves, not one-way premise instances or a reinterpretation
of TPTP constants as variables. A producer may label a source
`negated_conjecture` clause as an axiom/premise; an unnegated `conjecture` is
never admitted as a premise. The trusted adapter uses the exact position
returned by the strict provenance and formula check, not a second search for an
equivalent clause elsewhere in the input. It inserts a kind-21 indexed input node
followed, when needed, by explicit literal-permutation or alpha/permutation
nodes. Kind 21 checks exact clause equality at the supplied position, not TPTP
source names or roles. A `clausify` edge is supported
only when its restricted FOF clause and CNF conclusion are the same under those
equivalences; the adapter emits the checked normalization rather than replacing
the raw conclusion in host code, and the strict kernel independently checks the
original annotation. For `resolve` and superposition/`paramod`, bounded host
search discovers the ordered inference result and any needed explicit
alpha/permutation node; the strict kernel checks the unmodified TSTP step. The
`paramod` aliases search both equality orientations. When a certificate uses
the reverse source orientation, the bridge inserts a one-parent equality
symmetry node citing the original source. Superposition cites that new node and
the original target. A `copy` edge is limited to clause identity modulo alpha/literal
permutation, checked clause condensation, or one equality-symmetry step with
unchanged context. When a `copy` conclusion is an exact-ID literal permutation,
the adapter now emits a one-parent kind-19 normalization node with explicit
forward and inverse occurrence-index witnesses. The Verus checker verifies both
maps and the literal matches under the cumulative DAG work meter, preserving
duplicate multiplicity. For alpha-renamed clauses it emits kind 20: a bounded
left-to-right sequence of variable transpositions plus the same forward and
inverse literal-occurrence witnesses. Each transposition is a bijection by
construction; the checker applies every swap to the whole parent clause and
checks the reordered result under the same cumulative work meter. Explicit
normalization nodes are also inserted when input leaves or replayed inference
conclusions need alpha/permutation transport. Host witness discovery remains
unverified, but an incorrect witness cannot pass decoded-IR replay. Equality
orientation and unsupported conclusion transports remain separate and fail
closed. Proof
names must be unique; missing parents, cycles, nonempty roots and disconnected
nodes cannot obtain a formal positive result. The whole DAG is transmitted;
unused proof nodes are not silently deleted to obtain closure.

Rules include ordinary superposition; exact complementary-atom resolution;
standardized-apart first-order resolution; equality resolution; clause and
equality factoring; subsumption resolution; weakening; unit-equality
demodulation; clause instantiation; clause condensation; equality reflexivity;
equality transitivity; equality symmetry; clause excluded middle; equality congruence;
clause tautology; witnessed literal-permutation normalization; and witnessed
alpha/permutation normalization. The executable checker validates each
certificate and its exact cited parents and conclusion. Superposition and
first-order resolution discovery independently freshen the parents and find a
bounded syntactic unifier. Superposition preserves both complete contexts and
the wire certificate uses its exact ordered conclusion. The trusted adapter
compares a raw conclusion modulo literal permutation and bijective variable
renaming, then emits the reconstructed inference followed by an explicit
normalization node when the raw representation differs. Ordinary whole-DAG
`superposition` still requires the source equality's original orientation;
the `paramod` aliases can reverse it only through the explicit symmetry edge.
Exact-ID literal permutation and alpha-renaming plus literal permutation are
explicit kind-19/kind-20 nodes, including when a replayed conclusion needs a
different variable or literal order. The host still discovers witnesses, but
the checker replays them rather than trusting the rewrite. Equality orientation,
AC reasoning, ordered-calculus conditions and broader transformations remain
unsupported unless handled by their separate checked rule.

Exact and standardized first-order resolution accept equality pivots in either
ordered or swapped orientation. Multi-parent Horn, consequence and contrapositive
citations are lowered to bounded binary resolution chains (at most six steps and
128 discovered states, within the caller's comparison budget). Only intermediate
steps on the final derivation are emitted; original proof nodes are retained, so
an unused cited parent still fails the whole-DAG root-closure check. Alpha-renamed
conclusions use the generated clause representation for subsequent nodes.

Multi-step demodulation and ground equality normalization are expanded into
binary demodulation nodes, each replayed by the verified checker. Discovery uses
a shared 50,000-comparison ceiling and at most six rewrites and 128 states,
further bounded by the caller's limits. Target variables remain rigid, every
cited equality must occur in the discovered chain, and the expanded DAG must
still fit the 1,048,576-node ceiling. Unsupported or exhausted searches return Unknown.

The full supplied MRS 0.2.3 stdout transcript is recorded by SHA-256 in
`supported-rules.json`; the repository keeps only the nine-node ancestor slice
for c502 in `fixtures/SWV406+1-c502-proof-context.p`. It contains the exact
input/NNF/skolemisation/CNF chains `c24 -> c25 -> c26 -> c27` and
`c36 -> c37 -> c38 -> c39`, followed by the archived `c27,c39 -> c502` step.
CI parses the slice and replays c502 through `check_tptp_step`, rejecting a forged
conclusion. This local-step adapter treats c27 and c39 as supplied clauses; it
does not certify their transformation ancestry or the full refutation. The
complete stdout ends in an AVATAR SAT refutation, whose branch/splitting rules
are outside the whitelist, so **full SWV406+1 proof certification remains
unsupported**. The transcript's reported CASC-J13 path is not independent
campaign provenance. A separate complete public Leo-III THF TSTP solution is preserved in
`fixtures/archived-unsupported-proofs.tsv` and must fail closed at the unsupported
type-declaration guard; it is not certified. CI also checks actual supported CNF
complete refutations, including one with an essential superposition followed by
exact unary-predicate resolution. The fourteen-entry dual-check corpus now
includes an exact anonymous-leaf case and four complete public Prover9 2026-6A
proofs: `SYN343-1` (9 checked nodes), `SYN052-1` (17, including `copy` clause
condensation), `PUZ001-1` (39), and equality `PUZ001-2` (53). Their archive headers name TPTP
v9.3.1; each is checked against its vendored TPTP v10.0.0 problem fixture. The
vendored proofs remove only trailing horizontal whitespace; raw archive and
normalized fixture hashes are both recorded in the support manifest. These
examples do not form a representative competition corpus or verify the
FOF-to-clause adapter.
The SPASS 3.9 `SYN343-1` archive is separately retained as a negative screen:
under standard TPTP parsing, its lowercase `u` and `v` are constants, and the
proof is rejected without source-specific recasing.

## Protocol grammar

The executable accepts exactly `--wire-v1`. One request is read from stdin until
EOF, then exactly one response is written. Tokens are unsigned decimal `u64`
integers separated by whitespace; no negative/signed integers, nondecimal data,
unknown tags, trailing fields or partially decoded requests are accepted.

```text
request       := 1 command work payload
command       := 0 (identity) | 1 (superposition step) | 2 (DAG)
               | 3 (first-order resolution step) | 4 (equality resolution step)
               | 5 (clause factoring step) | 6 (equality factoring step)
               | 7 (subsumption resolution step) | 8 (clause weakening step)
               | 9 (demodulation step) | 10 (instantiation step) | 11 (condensation step)
               | 12 (reflexivity step) | 13 (transitivity step)
               | 14 (symmetry step) | 15 (excluded middle step) | 16 (congruence step)
               | 17 (tautology step)
step payload  := certificate | resolution_certificate | eq_resolution_certificate
               | factoring_certificate | eq_factoring_certificate
               | subsumption_resolution_certificate | weakening_certificate
               | demodulation_certificate | instantiation_certificate | condensation_certificate
               | clause | clause clause clause
DAG payload   := node_count root input_count clause* node*
node          := id clause kind parent_count parent_index* rule_payload
kind          := 0 (input) | 1 (superposition) | 2 (nullary resolution)
               | 3 (exact atom resolution) | 4 (first-order resolution)
               | 5 (equality resolution) | 6 (clause factoring)
               | 7 (equality factoring) | 8 (subsumption resolution)
               | 9 (clause weakening) | 10 (demodulation) | 11 (instantiation)
               | 12 (condensation) | 13 (reflexivity) | 14 (transitivity)
               | 15 (symmetry) | 16 (excluded middle) | 17 (congruence)
                | 18 (tautology) | 19 (literal permutation normalization)
                | 20 (alpha-renaming plus literal permutation normalization)
                | 21 (indexed input)
rule_payload  := empty | certificate | resolution_certificate | eq_resolution_certificate
               | factoring_certificate | eq_factoring_certificate
               | subsumption_resolution_certificate | weakening_certificate
               | demodulation_certificate | instantiation_certificate | condensation_certificate
                | left_pivot right_pivot | literal_permutation_witness
                | variable_swap_sequence literal_permutation_witness
                | input_index
certificate   := source_clause target_clause conclusion_clause
                 source_freshening target_freshening unifier
                 source_equality_index target_literal_index argument_slot
                 raw_path fresh_path
resolution_certificate := left_clause right_clause conclusion_clause
                          left_freshening right_freshening unifier
                          left_pivot right_pivot
eq_resolution_certificate := clause conclusion unifier pivot
factoring_certificate := clause conclusion unifier first second
eq_factoring_certificate := clause conclusion unifier first second
subsumption_resolution_certificate := target_clause active_clause conclusion_clause
                                      active_freshening unifier
                                      target_pivot active_pivot matches_count match_index*
weakening_certificate := parent_clause conclusion_clause
                         inclusions_count inclusion_index*
demodulation_certificate := target_clause equality_clause conclusion_clause
                            equality_freshening unifier
                            target_literal_index argument_slot
                            raw_path fresh_path reversed
instantiation_certificate := parent_clause substitution conclusion_clause
condensation_certificate := parent_clause substitution conclusion_clause
                            inclusions_count inclusion_index*
literal_permutation_witness := order_count order_index*
                                inverse_count inverse_index*
variable_swap_sequence := swap_count (left_variable right_variable)*
clause        := literal_count (polarity atom)*
polarity      := 0 (negative) | 1 (positive)
atom          := 0 symbol | 1 symbol term | 2 symbol term term | 3 term term
term          := 0 variable | 1 constant | 2 function term | 3 function term term
bindings      := count (variable term)*
path          := count child_index*
order_index   := 0..63
inverse_index := 0..63
input_index   := 0..511
```

Each `*` repeats its preceding count; all collections and fields are positional.
Both raw/fresh paths are supplied and independently checked by replay. Symbols
and variables are separate numeric namespaces. DAG references are zero-based
vector indices, not producer IDs. Duplicate node IDs and forward/self parents
are rejected by verified structural checks. A valid empty-input clause is not
implicit; it must occur in the input problem and match an input node.
Kind 21 has zero parents and compares only against the declared input position
in the supplied clause vector under the shared work meter. Legacy kind 0
continues to check exact membership without a declared position. A checker
built before kind 21 fails closed on new host-generated DAG requests containing
it; use a runtime with the indexed-input support declaration.

Limits: 256 MiB request, 500,000 decoded numeric tokens (the producer uses at most
400,000), 1,048,576 nodes/inputs, two parents, 64 literals per clause, term depth below
64, 256 substitution bindings, 64 path entries, work at most 1,000,000,000. The work
ceiling is cumulative across DAG structural preflight, root closure and nested
node replay in checker-defined work units; it is not an instruction-level cost
model or a completeness claim. A kind-19 node has exactly one parent and two
index vectors, each with at most 64 entries; the verified checker requires equal
clause/vector lengths and checks both witness directions using that same
cumulative work counter. A kind-20 node has exactly one parent, at most 512
variable transpositions, and the same two bounded index vectors. The decoded
checker defines each transposition as a simultaneous two-variable swap and
checks the fully transformed clause under the shared work counter. A sequence
of swaps is bijective, including the empty sequence; excess swap count or work
fails closed.
The tokenizer's Verus postcondition proves both the output token-count ceiling
and the quantified byte-span-to-token-value correspondence (`wire_tokens_span_correspondence`).
The MRS subprocess runner bounds output to 1 KiB and the wall clock to the
explicit configuration (maximum 600 s). Exceeded limits cannot certify.
On Unix, the runner snapshots and hashes the binary, clears the child's
environment, sets its cwd to `/`, starts a private process group, and installs
CPU (600 s), address-space (4 GiB), file-size (1 MiB), and zero core-dump
limits before exec. Linux additionally sets `NO_NEW_PRIVS`. Timeouts and
descendants holding pipes trigger process-group termination. Startup or limit
setup failures return Unknown.

Responses:

```text
MRS_VERUS 1 Ready
MRS_VERUS 1 Accepted
MRS_VERUS 1 CertifiedIR
MRS_VERUS 1 Rejected
MRS_VERUS 1 Unknown
```

`Accepted` is only a local step result; `CertifiedIR` is only a DAG result. The
caller checks the exact version/response shape and requested command. Artifact
and request SHA-256 values, protocol version and checked node count accompany
the report. A hash supplied by the user identifies a trusted artifact; hashing
alone does not prove provenance. Keep the artifact immutable between hash
validation and launch.

## Verification

```sh
nix develop .#verus -c env MRS_VERUS_BRIDGE_TESTS=1 formal/superposition-checker/verify.sh
```

CI enables this bridge gate. It verifies the core with `--no-cheating`, compiles
it twice, compares hashes, runs runtime regressions and wire malformed/truncated
request tests, then runs Rust integration tests against that exact temporary
artifact/hash. Rust tests requiring the artifact are explicitly ignored in
ordinary `cargo test`; they are mandatory in the formal CI job.
The bridge suite also reads `fixtures/supported-dag-corpus.tsv` and requires all
fourteen indexed full TPTP refutations to pass the strict/Verus dual-check path
with their recorded node counts. The set includes six hand-authored smoke proofs
(one with exact anonymous input leaves and a two-step unit-demodulation chain), a synthetic MRS 0.3.0 seven-node
function-bearing Horn chain, three MRS 0.3.0
proofs generated from real TPTP v10.0.0 problems, and four complete archived
Prover9 2026-6A proofs: `SYN343-1` (9 checked nodes), `SYN052-1` (17), `PUZ001-1` (39) and
`PUZ001-2` (53). Their archive headers name TPTP v9.3.1; their proof nodes
are checked against the vendored v10.0.0 problem fixtures. The equality proof
exercises the restricted `copy` symmetry and `paramod` adapter paths.
The generated cases are `PUZ001-1` (28 nodes,
instantiation/resolution), `SYN343-1` (5 nodes, condensation/subsumption
resolution), and `PUZ001-2` (30 nodes, equality and superposition rules).
`PUZ001-2` expands a symmetric source equality into an explicit symmetry node;
`PUZ001-1` normalizes one conclusion's literal order to the exact ordered-
resolvent contract. For every case, formal CI also changes the first cited
parent to a different existing input, replaces the first inference with an
unsupported rule, adds an otherwise-valid but disconnected input node, and
mutates the root to a nonempty clause; neither checker may certify these
variants. The TPTP problem and proof SHA-256 values are retained in the support
manifest. This is a small fixture set, not a representative competition archive;
three archived TSTP solutions do not establish campaign provenance or
representative archived coverage.
Both `verify.sh` and `build-runtime.sh` reject a Verus executable whose reported
release or effective Rust toolchain differs from the selected manifest. The
checked-in `verus-toolchain.json` is the default local pin and the exact pin used
by CI; CI does not generate a per-run manifest.
The compiled-runtime mutation gate weakens the tokenizer's digit guard and maps
a non-ASCII byte into a digit, then requires the malformed request to remain
rejected. It also removes the source-fresh variable images from both target
avoid sets; that mutant must pass Verus verification but fail the dedicated
superposition parent-variable collision regression. A second runtime mutant
omits the freshening binding-lookup charge and must fail the 4-unit/3-unit
freshening work-boundary regression. A third omits clause-literal collection
work and must fail the collection-plus-freshening boundary. A fourth omits the
freshened-clause materialization charge and must fail the 21-unit/20-unit
collection-plus-freshening regression. A fifth mutant omits the unifier's
term-comparison charge and must fail the 11-unit/10-unit unifier work regression.
A mutant bypasses the source-parent replay substitution meter and must fail the
12-unit/11-unit shared parent-instantiation regression. Three replay-output
mutants remove the target-replacement, conclusion-build or exact-comparison
structure charge; each must fail the 23-unit/22-unit output-work regression.
The path-sequence comparison and selected-term lookup mutants must fail their
4-unit/3-unit and 5-unit/4-unit preflight regressions.
A final mutant resets the standalone superposition meter before replay and must
fail the computed structural-plus-preflight cutoff regression.
A DAG-node mutant isolates local replay after the per-node parent-index,
node-clause and cited-parent checks; it must fail the exact composed
DAG-superposition work regression.
The first-order-resolution atom comparison charge has its own 4-unit/3-unit
cutoff regression and compiled charge-removal mutant.
The first-order-resolution DAG handoff mutant isolates replay after node and
cited-parent charges; it must fail the exact composed node-work regression.
Equality-resolution clause deletion is tested at 4 units/3 units, with a compiled
charge-removal mutant. Its DAG handoff also has a composed-cutoff reset mutant.
Clause factoring now shares work through substitution, pivot comparison, deletion
and exact conclusion matching; its DAG path has a composed-cutoff reset mutant too.
Equality factoring's selected left-term unification accepts at 5 units and rejects
at 4; a compiled mutant removes only the comparison charge. Its DAG parent checks
and replay share one counter, tested by an exact composed cutoff and reset mutant.
Subsumption-resolution literal comparison accepts at 3 units and rejects at 2; a
compiled mutant removes the literal charge. Its DAG parent comparisons and replay
also share one counter, guarded by an exact composed cutoff and reset mutant.
Weakening inclusion matching uses the metered literal comparator; its DAG parent
and conclusion charges share the replay counter and are covered by an exact composed
cutoff/reset mutant.
Instantiation and condensation each carry their DAG parent/conclusion charges into
replay; exact composed cutoffs and separate counter-reset mutants guard both paths.
Demodulation carries cited target/equality checks into replay and shares the meter
through freshening, selected-position comparison and replacement; its DAG path has
an exact composed cutoff and counter-reset mutation.
Nullary and exact-atom resolution DAG steps carry cited-parent and node charges into
resolvent construction and conclusion comparison; each has a composed-cutoff reset
mutant.
Reflexivity accepts at 5 units and rejects at 4; a compiled mutant removes the term
comparison charge. Its DAG wrapper also has an exact composed cutoff/reset mutant.
Transitivity's term-comparison helper accepts at 12 units and rejects at 11; a
compiled mutant removes one comparison charge. Its DAG parent and node work share
the replay meter under an exact composed cutoff/reset mutant.
Symmetry's orientation comparison accepts at 3 units and rejects at 2; a compiled
mutant removes one term charge. Its DAG work-sharing cutoff is computed independently
from the wrapper handoff, with a compiled counter-reset mutant.
Excluded-middle polarity and atom comparison accepts at 3 units and rejects at 2;
the compiled atom-charge and DAG counter-reset mutants must fail the exact regressions.
Congruence argument comparison accepts at 5 units and rejects at 4; its compiled
charge-removal mutant is paired with an independently measured DAG cutoff/reset test.
Verifier-negative mutations that bypass the unchanged binary sibling or nested unary
function-symbol check must fail the congruence proof.
Tautology's complementary-literal comparison accepts at 4 units and rejects at 3;
a compiled mutant removes the atom charge, while a separate DAG reset mutant checks
the node-meter handoff. Structural preflight uses the same bounded tautology scan.
Literal-permutation DAG replay has a computed exact/one-short work cutoff with
repeated literal occurrences; a compiled mutant that resets the meter at its
node handoff must fail that regression. The wire dispatch fixture also certifies
a complete refutation through kind 19 and rejects malformed forward/inverse
witnesses, out-of-range indices and zero work. The kind-20 fixture certifies a
complete refutation through a nontrivial three-variable cycle plus literal
reordering, and rejects forged swap sequences and either malformed occurrence
map, an excessive swap count and zero work. Its standalone DAG check has an
exact/one-short cutoff, guarded by a compiled mutation that removes the
per-swap work charge.
`certify_dag` uses one mutable work counter across shape preflight, root closure and
the topological node loop. A three-node refutation tests the exact composed cutoff;
compiled mutants that reset the counter at each of those three handoffs must fail.
This is exact cumulative use of checker-defined work units, not an
instruction-count refinement. The claim is limited to the verified IR DAG
checker; TPTP lowering and the host bridge remain separate trust boundaries.
