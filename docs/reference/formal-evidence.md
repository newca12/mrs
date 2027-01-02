# Formal assurance evidence

<!-- Generated from formal-claims.json by `mrs-tools audit-formal-claims --write-summary`. Do not edit by hand. -->

Ledger updated: `2027-01-02`.

This is a current evidence index, not a proof artifact or self-authenticating attestation. The checker verifies the pinned files, declarations, manifest assertions, gate-log markers, and corpus digests. Only `proved + integrated` and `proved standalone` statuses carry formal proof evidence; runtime checks and finite corpora do not establish universal soundness.

## Status counts

| Status | Claims |
|---|---:|
| proved + integrated | 7 |
| proved standalone | 10 |
| runtime checked | 2 |
| implemented/pending verification | 1 |
| open | 3 |

## Claims

### decoded-ir-dag-soundness — Generic decoded-IR refutation soundness

- **Status:** proved + integrated
- **Scope:** For arbitrary carrier D, a well-formed Interpretation<D> with nonempty ISet<D> domain, and the declared bounded ProofDag contract, certify_dag returning Certified implies dag_inputs_unsatisfiable<D> for the supplied decoded input clauses. Certification computes a backward-closed marked root cone with the empty root bounded by MAX_ROOT_CLOSURE_NODES = 1,048,576, validates every marked node, and retains the full received-buffer closure policy; validated_proof_dag_cone_has_no_model derives cone soundness over the actual decoded IR.
- **Trust boundary:** Verus/vstd/SMT, Rust/LLVM runtime compilation, syntax-ID assumptions, trusted host root selection and cone slicing/remapping, and the trusted TPTP-to-IR bridge remain in the TCB. This is not a theorem about original TPTP bytes.
- **Dispatch:** integrated — The bounded executable node dispatcher is used by the whole-DAG certifier whose postcondition states the no-model result.
- **Sources:** `formal/superposition-checker/first_order_core.rs::Interpretation`, `formal/superposition-checker/first_order_core.rs::Valuation`, `formal/superposition-checker/first_order_core.rs::dag_inputs_unsatisfiable`, `formal/superposition-checker/first_order_core.rs::validated_proof_dag_cone_has_no_model`, `formal/superposition-checker/first_order_core.rs::check_root_ancestor_closure_with_work`, `formal/superposition-checker/first_order_core.rs::certify_dag`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime), `pinned-verus-release-2027-01-01-actual-ir-cone` (formal)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; The theorem is universally quantified over its declared semantics and is not inferred from a finite proof corpus; the corpus is only executable bridge regression evidence.
- **Support-manifest assertions:**
  - `/checker_status = "verified_decoded_ir_not_end_to_end_tptp"`
  - `/semantic_carrier/arbitrary_carrier_types = true`
  - `/semantic_carrier/generic_local_replay_and_dag_soundness = true`
  - `/semantic_carrier/generic_certifier = "certify_dag<D>"`
  - `/limits/proof_dag_certification = true`
  - `/limits/first_order_core_smt_rlimit_per_query = 60`
  - `rule[proof-dag-refutation].status = "verified_ir_dag_certification"`
  - `rule[proof-dag-refutation].production_certification = false`
- **Limitation:** The theorem covers supported decoded clauses and supported DAG rules, not parser/lowering fidelity, FOF conservative transformations, AVATAR, model evaluation, or dynamic search completeness.

### actual-ir-root-cone-closure — Actual decoded-IR backward cone and bounded root closure

- **Status:** proved + integrated
- **Scope:** For the executable ProofDag, check_root_ancestor_closure_with_work returns a marked backward-closed cone containing the empty root, charged to the shared work counter and bounded by MAX_ROOT_CLOSURE_NODES = 1,048,576. validated_proof_dag_cone_has_no_model proves that locally validating every marked node while satisfying the supplied decoded input clauses contradicts the marked empty root. certify_dag validates every marked node and, under the retained full-buffer policy, requires every received node to be marked before returning Certified with dag_inputs_unsatisfiable<D>.
- **Trust boundary:** Verus/vstd/SMT, Rust/LLVM runtime compilation, syntax-ID assumptions, host root selection, host cone construction/slicing/remapping, the TPTP-to-IR bridge, binary process and original proof identity remain in the TCB. V1/TSTP syntax and acceptance policy are unchanged; off-cone nodes are not accepted by the production certifier, and the standalone abstract cone pilot is not a host construction proof.
- **Dispatch:** integrated — certify_dag invokes the bounded closure checker, validates every node under the shared work counter, and concludes through the actual-IR marked-cone theorem while still rejecting any unmarked received node.
- **Sources:** `formal/superposition-checker/first_order_core.rs::RootClosureResult`, `formal/superposition-checker/first_order_core.rs::validated_proof_dag_cone_has_no_model`, `formal/superposition-checker/first_order_core.rs::check_root_ancestor_closure_with_work`, `formal/superposition-checker/first_order_core.rs::certify_dag`
- **Gate evidence:** `pinned-verus-release-2027-01-01-actual-ir-cone` (formal)
- **Corpus evidence:** not_applicable — no corpus; This actual-IR theorem is proved for arbitrary decoded DAGs and exercised by executable synthetic controls; the finite bridge corpus is not needed to establish the cone contract, and host cone correspondence remains outside it.
- **Support-manifest assertions:**
  - `standalone[actual-ir-root-cone-closure].status = "verified_executable_dag_dispatch"`
  - `standalone[actual-ir-root-cone-closure].backward_closed_cone = true`
  - `standalone[actual-ir-root-cone-closure].empty_root_required = true`
  - `standalone[actual-ir-root-cone-closure].max_closure_nodes = 1048576`
  - `standalone[actual-ir-root-cone-closure].full_received_buffer_acceptance_policy = true`
  - `standalone[actual-ir-root-cone-closure].global_work_metered = true`
  - `standalone[actual-ir-root-cone-closure].host_cone_construction_verified = false`
  - `standalone[actual-ir-root-cone-closure].production_certification = false`
  - `/limits/dag_root_closure_actual_ir_soundness = true`
  - `/limits/dag_root_closure_max_nodes = 1048576`
  - `/limits/dag_root_closure_full_received_buffer_acceptance_policy = true`
  - `/limits/dag_root_closure_work_components = ["initialization","cursor_traversal","parent_edges","coverage"]`
  - `/limits/dag_closure_work_charged_to_shared_global_budget = true`
  - `/limits/dag_exact_cumulative_replay_work = true`
- **Limitation:** Host root selection, cone construction, slicing/remapping and correspondence to the original TPTP proof are not verified; C2 remains a separate projected slice.

### verified-wire-tokenizer — Bounded wire tokenization and span correspondence

- **Status:** proved + integrated
- **Scope:** The verified ASCII decimal tokenizer and wire-v1 token checker enforce the declared token/value and byte-span contracts and reject malformed or out-of-bound requests.
- **Trust boundary:** The host bridge still acquires bytes, encodes requests, supervises the process, and handles responses. The complete wire decoder is not claimed fully verified.
- **Dispatch:** integrated — The verified wire runtime calls the tokenizer and then the bounded token-level command checker.
- **Sources:** `formal/superposition-checker/first_order_core.rs::wire_tokens_span_correspondence`, `formal/superposition-checker/first_order_core.rs::check_wire_tokens`, `formal/superposition-checker/first_order_core.rs::wire_tokenize`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime)
- **Corpus evidence:** not_applicable — no corpus; The token/span theorem is established by Verus obligations and malformed-wire runtime mutations, not by archived TPTP proof inputs.
- **Support-manifest assertions:**
  - `/limits/wire_structural_decoder_verified = true`
  - `/limits/wire_byte_tokenizer_verified = true`
  - `/limits/wire_token_value_correspondence_postcondition = true`
  - `/limits/wire_decoder_fully_verified = false`
  - `/limits/tptp_bridge_verified = false`
- **Limitation:** Verified tokenization and bounded structural decoding do not verify host byte acquisition, request encoding, TPTP parsing, or the full adapter.

### literal-permutation-validity — Literal permutation validity preservation

- **Status:** proved + integrated
- **Scope:** A bounded comparator with checked forward/inverse index witnesses preserves literal multiplicity and universal clause validity. A one-parent kind-19 DAG node dispatches the relation through the verified wire checker under the cumulative work meter; the host emits it for exact-ID literal-order transports.
- **Trust boundary:** The Verus DAG/wire checker validates both occurrence-index witnesses and every literal match. Host witness discovery remains unverified, but an incorrect witness cannot pass decoded-IR replay. Alpha-renaming has its own composed kind-20 node. This does not certify original TPTP bytes.
- **Dispatch:** integrated — Wire kind 19 decodes explicit forward/inverse occurrence maps, and the DAG validator checks them under the cumulative work meter. The host emits this node for exact-ID literal-order transports; alpha-renaming plus permutation uses the separate kind-20 node.
- **Sources:** `formal/superposition-checker/first_order_core.rs::same_clause_permutation_with_work`, `formal/superposition-checker/first_order_core.rs::accepted_exec_clause_permutation_preserves_validity`, `formal/superposition-checker/first_order_core.rs::check_dag_literal_permutation_step_with_work`, `formal/superposition-checker/first_order_core.rs::wire_indices`, `formal/superposition-checker/first_order_core.rs::wire_dag`, `crates/mrs-proof-kernel/src/verus.rs::literal_permutation_witness_with_fuel`, `crates/mrs-proof-kernel/src/verus.rs::dag_request`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime)
- **Corpus evidence:** not_applicable — no corpus; the finite bridge fixture only exercises wire/DAG dispatch and does not establish host witness discovery or original TPTP-input fidelity.
- **Support-manifest assertions:**
  - `rule[literal-permutation-normalization].status = "verified_executable_step_and_dag_dispatch"`
  - `rule[literal-permutation-normalization].production_certification = false`
  - `standalone[literal-permutation-validity].dag_dispatch = true`
  - `standalone[literal-permutation-validity].preserves_duplicate_occurrences = true`
  - `standalone[literal-permutation-validity].wire_dispatch = true`
  - `standalone[literal-permutation-validity].wire_kind_tag = 19`
  - `/limits/dag_literal_permutation_forward_inverse_witnesses_checked = true`
  - `/limits/dag_literal_permutation_global_work_metered = true`
- **Limitation:** The host supplies the exact-ID permutation witness and the TPTP adapter remains trusted; alpha-renaming and permutation/renaming transport are not integrated.

### alpha-permutation-validity — Witnessed alpha-renaming and literal-permutation validity

- **Status:** proved + integrated
- **Scope:** A one-parent kind-20 DAG node applies a bounded sequence of bijective variable transpositions and checks exact forward/inverse occurrence maps against the decoded conclusion. Successful replay preserves universal clause validity over arbitrary carrier D under the declared IR semantics.
- **Trust boundary:** The host discovers and encodes witnesses, parses and lowers TPTP, and binds source provenance. The decoded-IR node checks the exact parent and conclusion rather than trusting a host clause rewrite.
- **Dispatch:** integrated — Wire kind 20 decodes transpositions and occurrence maps. The DAG replays both under one work meter. The adapter emits explicit normalization nodes for supported input leaves, copy/clausify edges and replayed conclusions.
- **Sources:** `formal/superposition-checker/first_order_core.rs::variable_swap_is_self_inverse`, `formal/superposition-checker/first_order_core.rs::alpha_swap_and_literal_permutation_preserve_clause_validity`, `formal/superposition-checker/first_order_core.rs::same_clause_alpha_permutation_with_work`, `crates/mrs-proof-kernel/src/verus.rs::alpha_permutation_witness_with_fuel`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; Corpus replay checks the bridge and expanded node counts, not the general validity theorem.
- **Support-manifest assertions:**
  - `rule[alpha-permutation-normalization].status = "verified_executable_step_and_dag_dispatch"`
  - `/limits/wire_dag_alpha_permutation_kind_tag = 20`
  - `/limits/dag_alpha_permutation_global_work_metered = true`
  - `/limits/tptp_host_alpha_witness_discovery_verified = false`
- **Limitation:** The rule checks alpha-renaming and literal order, not equality orientation, host witness search, TPTP lowering, or original problem provenance.

### reverse-paramod-source-orientation — Explicit source-equality symmetry before reverse paramodulation

- **Status:** proved + integrated
- **Scope:** The decoded DAG checks a one-parent equality-symmetry step from the original source, then checks superposition against that oriented source and the actual target. The paramodulation aliases can emit this explicit edge; ordinary superposition still requires the source equality as written.
- **Trust boundary:** The bridge discovers the orientation and encodes the certificate; the decoded checker verifies symmetry, exact parent clauses and the superposition conclusion. This is not a theorem about TPTP parsing, rule labels or source provenance.
- **Dispatch:** integrated — The bridge inserts a symmetry node if the discovered paramodulation certificate changes the source orientation; ordinary verified replay checks both edges.
- **Sources:** `formal/superposition-checker/first_order_core.rs::check_dag_symmetry_step_with_work`, `formal/superposition-checker/first_order_core.rs::check_dag_superposition_step_with_work`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime)
- **Corpus evidence:** not_applicable — no corpus; A targeted compiled synthetic bridge test covers the reversed source in both parent orders; the semantic claim follows from the existing decoded rules.
- **Support-manifest assertions:**
  - `/limits/tptp_reverse_paramod_source_orientation_uses_checked_symmetry = true`
  - `rule[equality-symmetry].production_certification = false`
- **Limitation:** This does not add general equality-orientation transport for inferred conclusions or prove certificate discovery complete.

### narrow-superposition-pilots — Retired legacy ground and fixed-schema superposition pilots

- **Status:** proved standalone
- **Scope:** The ground-unit rewrite and fixed two-literal variable-superposition schema remain verified only for their declared narrow pilot representations and are retired from active support.
- **Trust boundary:** These modules are retained as regression artifacts only; they are not the generic arbitrary-carrier DAG theorem and not a production TPTP certification path.
- **Dispatch:** standalone_not_dispatched — The two rules are retired from active support and are not DAG/wire dispatch alternatives in the generic core.
- **Sources:** `formal/superposition-checker/superposition_checker.rs::ground_unit_superposition_sound`, `formal/superposition-checker/superposition_checker.rs::check_ground_unit_superposition`, `formal/superposition-checker/variable_superposition.rs::variable_step_sound`, `formal/superposition-checker/variable_superposition.rs::check_variable_step`
- **Gate evidence:** `pinned-verus-f2-identifier-boundaries-4core-2026-11-22` (formal)
- **Corpus evidence:** not_applicable — no corpus; The pilot theorem scope comes from its own verification obligations, not the generic DAG regression corpus.
- **Support-manifest assertions:**
  - `rule[ground-unit-positive-equality-unary-predicate-whole-argument].status = "retired_verified_prototype"`
  - `rule[fixed-variable-two-literal-schema].status = "retired_verified_prototype"`
  - `rule[ground-unit-positive-equality-unary-predicate-whole-argument].retired_from_active_support = true`
  - `rule[fixed-variable-two-literal-schema].retired_from_active_support = true`
  - `rule[ground-unit-positive-equality-unary-predicate-whole-argument].retirement_reason = "The fixed machine-value pilot is superseded by the generic arbitrary-carrier core and is not dispatched by the active DAG or wire checker."`
  - `rule[fixed-variable-two-literal-schema].retirement_reason = "The fixed u64-denotation schema is superseded by the generic arbitrary-carrier core and is not dispatched by the active DAG or wire checker."`
  - `rule[ground-unit-positive-equality-unary-predicate-whole-argument].production_certification = false`
  - `rule[fixed-variable-two-literal-schema].production_certification = false`
- **Limitation:** The modules remain Verus-checked only to preserve regression coverage; target_rigidity.rs is a separate binding-domain policy pilot, not a general soundness theorem.

### cone-gated-dag-validation — Abstract backward-cone soundness for locally validated proof DAGs

- **Status:** proved standalone
- **Scope:** For a supplied DAG, a backward-closed cone containing the empty root, and nodes locally validated in that cone, no interpretation can satisfy the cone input leaves while validating the root. The theorem does not construct the cone or prove correspondence with production proof inputs.
- **Trust boundary:** Cone construction, host slicing and dependency remapping, production root selection, TPTP parsing/lowering, and the production checker remain outside this abstract theorem. The separate actual-IR root-cone theorem in first_order_core.rs is integrated and claimed separately; the production V1 path still enforces full received-buffer root-ancestor closure.
- **Dispatch:** standalone_not_dispatched — The abstract theorem is verified by the pinned Verus gate only; no production checker dispatches this abstract cone procedure. The actual decoded-IR cone theorem and closure checker are a separate integrated claim (actual-ir-root-cone-closure).
- **Sources:** `formal/superposition-checker/cone_slicing_pilot.rs::theorem_validated_cone_has_no_model`
- **Gate evidence:** `pinned-verus-release-2027-01-01-actual-ir-cone` (formal)
- **Corpus evidence:** not_applicable — no corpus; This is an abstract semantic theorem with no production dispatch or corpus-derived claim.
- **Support-manifest assertions:**
  - `standalone[cone-gated-dag-validation-and-slicing].status = "verified_abstract_pilot_soundness"`
  - `standalone[cone-gated-dag-validation-and-slicing].host_cone_construction_verified = false`
  - `standalone[cone-gated-dag-validation-and-slicing].production_certification = false`
- **Limitation:** Does not prove that a host computes the checked cone, preserves node and input identities while remapping, or corresponds to an original TPTP proof.

### nary-term-position-replacement — N-ary term-position replacement preserves evaluation

- **Status:** proved standalone
- **Scope:** For an arbitrary carrier and interpretation, replacing a subterm at a valid address in the abstract linked-list N-ary term representation preserves evaluation after recursive substitution. The module does not prove a wire decoder, host encoding, unification, superposition, or migration of the production term representation.
- **Trust boundary:** The theorem starts from the abstract syntax and semantics in the pilot. The production term bank, decoder, encoder, host conversion, and protocol remain outside its scope.
- **Dispatch:** standalone_not_dispatched — The module is verified by the pinned Verus gate only and is not a Wire-v2 decoder or production rule.
- **Sources:** `formal/superposition-checker/nary_core_pilot.rs::position_replacement_preserves_evaluation`
- **Gate evidence:** `pinned-verus-release-2027-01-01-claim-ledger-baseline` (formal)
- **Corpus evidence:** not_applicable — no corpus; This is an abstract semantic theorem with no wire dispatch or corpus-derived claim.
- **Support-manifest assertions:**
  - `standalone[nary-term-position-replacement].status = "verified_abstract_pilot_soundness"`
  - `standalone[nary-term-position-replacement].wire_dispatch = false`
  - `standalone[nary-term-position-replacement].host_encoder_verified = false`
  - `standalone[nary-term-position-replacement].production_certification = false`
- **Limitation:** Does not establish arbitrary-arity production coverage, a verified decoder, or a concrete allocation or runtime bound.

### native-ac-transposition-network-and-subset-replacement — Abstract AC transposition and witnessed subset replacement

- **Status:** proved standalone
- **Scope:** Under explicitly assumed associativity and commutativity, finite adjacent-transposition networks preserve evaluation, prefix subset replacement preserves the folded value, and a supplied transposition witness covers a non-prefix subset by composition. The unrestricted subset claim assumes the prefix decomposition.
- **Trust boundary:** The theorem does not identify concrete associative/commutative symbols, law clauses, producer witness discovery, TPTP annotations, a decoded AC rule, or host replay. Those remain outside the formal claim.
- **Dispatch:** standalone_not_dispatched — The module is verified by the pinned Verus gate only; the production checker has no native AC dispatch for this theorem.
- **Sources:** `formal/superposition-checker/ac_core_pilot.rs::theorem_ac_transposition_network_preserves_evaluation`, `formal/superposition-checker/ac_core_pilot.rs::theorem_ac_subset_replacement_preserves_evaluation`, `formal/superposition-checker/ac_core_pilot.rs::theorem_ac_witnessed_subset_replacement_preserves_evaluation`
- **Gate evidence:** `pinned-verus-release-2027-01-01-claim-ledger-baseline` (formal)
- **Corpus evidence:** not_applicable — no corpus; This is an abstract semantic theorem with no host witness replay or corpus-derived claim.
- **Support-manifest assertions:**
  - `standalone[native-ac-transposition-network-and-subset-replacement].status = "verified_abstract_pilot_soundness"`
  - `standalone[native-ac-transposition-network-and-subset-replacement].host_witness_discovery_verified = false`
  - `standalone[native-ac-transposition-network-and-subset-replacement].production_certification = false`
- **Limitation:** Does not verify producer witness generation, selected AC law identities, a wire representation, or a production AC rule.

### supported-dag-runtime-regressions — Exact 14-case strict/formal DAG bridge regression corpus

- **Status:** runtime checked
- **Scope:** The exact 14-row fixture corpus is exercised as positive and negative strict-kernel/compiled-Verus bridge regression coverage, including archived Prover9 examples.
- **Trust boundary:** This is finite runtime evidence for the adapter and fixtures. It is not a universal proof, a representative competition archive, or end-to-end TPTP-input certification.
- **Dispatch:** runtime_test_harness — The archived bridge gate runs the ignored corpus test against the compiled Verus runtime and ordinary strict checker.
- **Sources:** `crates/mrs-proof-kernel/tests/verus_bridge.rs::supported_dag_fixture_corpus_certifies_with_both_checkers`, `crates/mrs-proof-kernel/src/verus.rs::check_tptp_dag`, `formal/superposition-checker/first_order_core.rs::certify_dag`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime)
- **Corpus evidence:** exact_identity — `supported-dag-regressions-14`; The checker verifies the corpus TSV and every problem/proof member digest; the passed bridge marker establishes that this regression target ran.
- **Support-manifest assertions:**
  - `/limits/supported_dag_fixture_corpus_entries = 14`
  - `/limits/supported_dag_fixture_corpus_strict_and_verus_checked = true`
  - `/limits/supported_dag_fixture_corpus_is_competition_archive = false`
  - `/limits/supported_dag_fixture_corpus_wrong_parent_mutations_checked = true`
- **Limitation:** Fixture success and forged-certificate controls do not establish completeness, arbitrary input fidelity, or representative archived-proof coverage.
- **Not established by runtime evidence:** End-to-end source meaning and the full archived proof ancestry remain unverified.

### tptp-to-formal-ir-fidelity — Original TPTP bytes and selected closure to formal IR

- **Status:** open
- **Scope:** No end-to-end refinement covers the production TPTP parser, selected include closure, and clauses supplied to the decoded-IR checker. A narrow standalone one-statement annotated-CNF byte grammar is implemented separately and does not establish that production path.
- **Trust boundary:** Parsing, include resolution/selection, lowering, symbol assignment, proof discovery, and normalization are trusted host code.
- **Dispatch:** trusted_host_bridge — The host adapter constructs the production formal IR request. A restricted standalone annotated-CNF byte-to-clause checker is implemented but not dispatched by this TPTP path.
- **Sources:** `crates/mrs-tptp/src/parser/top.rs::parse_tptp`, `src/include.rs::resolve_and_lower`, `src/lowering.rs::lower_problem`, `crates/mrs-proof-kernel/src/verus.rs::check_tptp_dag`, `src/coordinator.rs::verify_candidate_in_process`, `formal/superposition-checker/first_order_core.rs::classify_cnf_identifier_span`, `formal/superposition-checker/first_order_core.rs::tokenize_bounded_cnf`, `formal/superposition-checker/first_order_core.rs::parse_bounded_annotated_cnf`, `formal/superposition-checker/first_order_core.rs::cnf_annotated_syntax_matches`, `formal/superposition-checker/first_order_core.rs::cnf_parsed_clause_refines_input`
- **Gate evidence:** `pinned-verus-pilot-retirement-4core-2026-11-22` (scope_only), `pinned-verus-f2-identifier-boundaries-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f3-literal-permutation-4core-2026-11-23` (scope_only)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; The corpus is exact and useful for adapter regression, but finite accepted fixtures do not prove parser or input-closure refinement.
- **Support-manifest assertions:**
  - `/checker_status = "verified_decoded_ir_not_end_to_end_tptp"`
  - `/limits/tptp_bridge_verified = false`
  - `/limits/include_resolver_verified = false`
- **Open evidence:** A bounded standalone lexer and restricted annotated-CNF byte-to-ExecClause parser are not dispatched by the production TPTP parser or proof bridge; their verification does not establish production input fidelity.
- **Open evidence:** Refine the production Winnow/TPTP AST, all supported input dialects, and selected include closure to the certified clauses; the standalone grammar does not establish that bridge.
- **Open evidence:** Establish a verified fail-closed contract for production include races, source provenance and roles, and the unsupported constructs of each supported TPTP dialect.

### bounded-cnf-identifier-span-classification — Bounded ASCII CNF identifier span classification

- **Status:** proved standalone
- **Scope:** For an in-memory byte vector and caller-supplied in-bounds span, the verified contract classifies a maximal 1–64-byte ASCII unquoted identifier starting with `a`–`z` as a symbol name or `A`–`Z` as a variable name, with remaining bytes limited to ASCII letters, digits, or underscore. Invalid, empty, overlong, or non-token spans classify as None.
- **Trust boundary:** The proof starts from an already acquired byte vector and supplied offsets. The helper is called only by the standalone bounded lexer, not by the TPTP parser or proof bridge, and it does not establish a TPTP formula or clause meaning.
- **Dispatch:** standalone_not_dispatched — The span classifier is used only by the standalone bounded lexer and is not dispatched by the TPTP parser, proof bridge, or production checker.
- **Sources:** `formal/superposition-checker/first_order_core.rs::classify_cnf_identifier_span`, `formal/superposition-checker/first_order_core.rs::cnf_identifier_span_valid`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; The claim is a bounded byte-span contract checked by synthetic positive and negative examples, not by an archived TPTP corpus.
- **Support-manifest assertions:**
  - `standalone[bounded-cnf-identifier-span-classification].status = "verified_standalone_not_dispatched"`
  - `standalone[bounded-cnf-identifier-span-classification].max_identifier_bytes = 64`
  - `standalone[bounded-cnf-identifier-span-classification].token_boundaries_both_sides_required = true`
  - `/limits/tptp_bridge_verified = false`
- **Limitation:** This validates a supplied identifier span only; it does not discover tokens, parse annotated CNF, assign symbol IDs, or construct clauses.
- **Limitation:** Quoted names, dollar words, non-ASCII identifiers, and names longer than 64 bytes are outside the pilot.

### bounded-cnf-lexical-tokenization — Bounded restricted CNF lexical tokenization

- **Status:** proved standalone
- **Scope:** For an already-acquired byte vector of at most 4 MiB, tokenize_bounded_cnf returns at most 100,000 exact spans covering every supported lower/upper word and clause punctuation byte; all gaps are ASCII whitespace or percent line comments. Words are maximal ASCII letter/digit/underscore identifiers of at most 64 bytes. Unsupported bytes return None.
- **Trust boundary:** The byte vector is supplied by the caller; acquisition, source identity, TPTP parsing, symbol/variable ID mapping, signature arity checks, token-to-clause conversion, and formula semantics remain outside this standalone lexical theorem.
- **Dispatch:** standalone_not_dispatched — The Verus/runtime regression calls this scanner directly; the TPTP parser, formal proof bridge, and production certification path do not dispatch it.
- **Sources:** `formal/superposition-checker/first_order_core.rs::tokenize_bounded_cnf`, `formal/superposition-checker/first_order_core.rs::cnf_token_sequence_span_correspondence`, `formal/superposition-checker/first_order_core.rs::cnf_token_span_matches`, `formal/superposition-checker/first_order_core.rs::cnf_trivia_after`
- **Gate evidence:** `pinned-verus-f2-cnf-lexer-4core-2026-11-22` (scope_only), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; The source/token correspondence is a bounded formal contract with synthetic positive/negative runtime controls, not an archived TPTP corpus claim.
- **Support-manifest assertions:**
  - `standalone[bounded-cnf-lexical-tokenization].status = "verified_standalone_not_dispatched"`
  - `standalone[bounded-cnf-lexical-tokenization].max_source_bytes = 4194304`
  - `standalone[bounded-cnf-lexical-tokenization].max_tokens = 100000`
  - `standalone[bounded-cnf-lexical-tokenization].max_identifier_bytes = 64`
  - `standalone[bounded-cnf-lexical-tokenization].supports_percent_line_comments = true`
  - `standalone[bounded-cnf-lexical-tokenization].proof_bridge_dispatch = false`
  - `/limits/bounded_cnf_lexical_tokenizer_verified = true`
  - `/limits/bounded_cnf_lexical_tokenizer_integrated = false`
- **Limitation:** The lexer does not parse annotated CNF or construct terms, atoms, literals, or clauses.
- **Limitation:** Quoted/dollar name tokens, numeric tokens, and non-ASCII token bytes are unsupported; comment contents are discarded as trivia. Symbol/variable identity, arity consistency, and formula denotation are not established.

### bounded-annotated-cnf-clause-parser — Restricted annotated-CNF bytes to exact decoded clause

- **Status:** proved standalone
- **Scope:** The standalone parser accepts one bounded annotated CNF statement in the declared untyped grammar, retains exact formula-name/role/token spans, rejects unsupported syntax and arity conflicts, and lowers names, variables, polarity, equality and literals into an ExecClause whose view is related to that syntax by cnf_parsed_clause_refines_input.
- **Trust boundary:** The parser begins from a caller-owned byte vector and is not dispatched by Winnow, production lowering, include loading, the proof bridge, or certification. The local pinned full formal/runtime/bridge/mutation gate passes with exact source identities; its source-built Verus binary is not claimed byte-identical to the published release binary.
- **Dispatch:** standalone_not_dispatched — The verified byte grammar and IR mapping are exercised by the formal regression executable only; no production parser, bridge or certification path calls them.
- **Sources:** `formal/superposition-checker/first_order_core.rs::parse_bounded_annotated_cnf`, `formal/superposition-checker/first_order_core.rs::tokenize_bounded_cnf`, `formal/superposition-checker/first_order_core.rs::cnf_annotated_syntax_matches`, `formal/superposition-checker/first_order_core.rs::cnf_parsed_clause_refines_input`, `formal/superposition-checker/first_order_core.rs::cnf_clause_syntax_maps_to_ir`, `formal/superposition-checker/first_order_core.rs::intern_cnf_symbol`, `formal/superposition-checker/first_order_core.rs::intern_cnf_variable`, `formal/superposition-checker/first_order_core.rs::cnf_token_names_equal`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; This is a bounded grammar/refinement contract with synthetic positive and malformed-input controls, not an archived TPTP proof-corpus claim.
- **Support-manifest assertions:**
  - `standalone[bounded-annotated-cnf-clause-parser].status = "verified_standalone_not_dispatched"`
  - `standalone[bounded-annotated-cnf-clause-parser].semantic_postcondition = "cnf_parsed_clause_refines_input"`
  - `/limits/bounded_annotated_cnf_parser_verified = true`
  - `/limits/bounded_annotated_cnf_parser_integrated = false`
- **Limitation:** Only one untyped annotated CNF statement with predicate/function arity at most two is accepted; the formula name and role are retained but no role policy is proved.
- **Limitation:** This caller-byte parser is not integrated with production TPTP parsing, include closure, source provenance, host lowering, the proof bridge, or certification; the accepted-data caps are not verified heap, instruction, or wall-clock bounds.

### prepared-input-closure-snapshot — Self-check consumes the prepared selected input closure

- **Status:** implemented/pending verification
- **Scope:** For file-mode and rooted-stdin candidate checking with includes, preparation captures the original main text plus each selected include's resolved path, selection list, and source text; the isolated strict checker consumes those snapshots instead of reopening the included files.
- **Trust boundary:** Snapshot capture, serialization, path identity, and TPTP parsing/lowering are trusted Rust behavior. This runtime closure handoff does not establish a formal input refinement or a verified aggregate memory bound.
- **Dispatch:** runtime_input_closure_snapshot — The private checker consumes file-mode or rooted-stdin source/selection snapshots captured by the same preparation pass that lowered the clauses.
- **Sources:** `src/pipeline.rs::prepare_until_with_include_snapshots`, `src/include.rs::resolve_and_lower_with_snapshot_until`, `src/coordinator.rs::verify_candidate_in_process`, `crates/mrs-proover/src/strict.rs::verify_text_with_include_snapshots`, `crates/mrs-proover/src/load.rs::load_text_with_include_snapshots`, `crates/mrs-proover/src/strict.rs::input_identity`
- **Gate evidence:** `pinned-verus-pilot-retirement-4core-2026-11-22` (scope_only)
- **Corpus evidence:** not_applicable — no corpus; These are synthetic temporary-directory and CLI regressions; no archived corpus establishes immutable problem-closure semantics.
- **Support-manifest assertions:**
  - `/checker_status = "verified_decoded_ir_not_end_to_end_tptp"`
  - `/limits/tptp_bridge_verified = false`
  - `/limits/include_resolver_verified = false`
- **Limitation:** Stdin snapshot checking requires --include-root; path selection, initial reads and filesystem authenticity remain trusted boundaries.
- **Open evidence:** The restricted standalone annotated-CNF parser is not integrated into production TPTP parsing/lowering; exact host-AST, input-closure and byte-acquisition refinement remain open.
- **Open evidence:** Add explicit resource accounting for source/AST/bridge memory and a verified selected-include/byte grammar contract.

### strict-matched-premise-binding — Host bridge retains the strict-matched premise position

- **Status:** runtime checked
- **Scope:** The ordinary strict leaf check returns the index of the problem formula that passed source, role and formula matching. The Verus bridge obtains the decoded input for that exact position and uses explicit normalization, when needed, to reach the original decoded proof leaf.
- **Trust boundary:** The matching, problem formula order and lowering remain trusted Rust. The Verus input rule checks syntactic membership, not source names or roles.
- **Dispatch:** trusted_host_bridge — The bridge uses the strict match index rather than searching all lowered clauses for an equivalent one.
- **Sources:** `crates/mrs-proof-kernel/src/lib.rs::verify_leaf`, `crates/mrs-proof-kernel/src/verus.rs::dag_request`, `crates/mrs-proof-kernel/tests/verus_bridge.rs::named_leaf_uses_the_matched_premise_not_an_equivalent_neighbor`
- **Gate evidence:** `pinned-verus-f2-indexed-input-4core-2026-11-24` (runtime)
- **Corpus evidence:** not_applicable — no corpus; The targeted controlled test distinguishes two equivalent clauses by the normalized DAG shape.
- **Support-manifest assertions:**
  - `/limits/tptp_bridge_uses_exact_strict_matched_premise_position = true`
  - `/limits/tptp_bridge_verified = false`
- **Limitation:** Anonymous leaves retain the strict kernel's first compatible match policy. Unsupported normalization cannot certify.
- **Not established by runtime evidence:** No verified link makes the matched position, role, source, or selected include closure a premise of the decoded-IR theorem.

### decoded-indexed-input-membership — Exact indexed input membership in the decoded proof DAG

- **Status:** proved + integrated
- **Scope:** A kind-21 node has no parents and must match exactly the decoded clause at its declared position. A Certified DAG result ensures this relation for every indexed input node. Legacy kind 0 retains unindexed exact membership.
- **Trust boundary:** The host chooses and encodes the input position. The decoded checker validates that position against the supplied clause vector, not against original TPTP provenance.
- **Dispatch:** integrated — The bridge encodes the strict match position. Kind 21 checks exact equality at that index under the cumulative meter; no alternative input is searched.
- **Sources:** `formal/superposition-checker/first_order_core.rs::input_leaf_is_validated`, `formal/superposition-checker/first_order_core.rs::check_indexed_input_with_work`, `formal/superposition-checker/first_order_core.rs::certify_dag`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal), `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (runtime), `pinned-verus-release-2027-01-01-actual-ir-cone` (formal)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; Corpus replay covers the new host dispatch; the general positional guarantee follows from the verifier contract.
- **Support-manifest assertions:**
  - `/limits/wire_dag_indexed_input_kind_tag = 21`
  - `/limits/dag_indexed_input_exact_position_checked = true`
  - `/limits/dag_indexed_input_global_work_metered = true`
- **Limitation:** The supplied input vector is not verified to correspond to original TPTP bytes, source names, premise roles or a selected include closure.

### single-cnf-axiom-dag-binding — Restricted single CNF axiom to decoded DAG soundness

- **Status:** proved standalone
- **Scope:** If certify_single_cnf_axiom returns Certified, the caller-owned bytes refine a single restricted annotated CNF statement with the exact axiom role, and its clause is unsatisfiable in the declared arbitrary-carrier IR semantics. Its clause equals the only supplied DAG input as checked before replay.
- **Trust boundary:** The byte vector and decoded DAG are caller-owned. Filesystem authenticity, source selection, proof parsing and status emission are outside this theorem.
- **Dispatch:** standalone_not_dispatched — The wrapper is invoked by the compiled regression executable only. No wire command or production TPTP path calls it.
- **Sources:** `formal/superposition-checker/first_order_core.rs::certify_single_cnf_axiom`, `formal/superposition-checker/first_order_core.rs::cnf_parsed_clause_refines_input`, `formal/superposition-checker/first_order_core.rs::cnf_axiom_role`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; The singleton byte path is tested with synthetic controls and is not dispatched for the TPTP fixture corpus.
- **Support-manifest assertions:**
  - `/limits/single_cnf_axiom_dag_binding_verified_standalone = true`
  - `/limits/single_cnf_axiom_dag_binding_wire_dispatched = false`
- **Limitation:** No multi-statement signature, include closure, role other than axiom, or production byte provenance is verified. Parser bounds are separate from the DAG work meter.

### bounded-cnf-document-syntax — Complete token coverage for restricted multi-statement CNF syntax

- **Status:** proved standalone
- **Scope:** Successful document parsing returns a nonempty sequence of at most 512 restricted annotated-CNF statements whose contiguous nonempty token intervals cover the entire lexed source. Each statement is checked against the existing single-statement grammar and retains its exact original name and role tokens.
- **Trust boundary:** The input is a caller-owned byte vector. The theorem covers lexing and syntax, not bytes acquired through filesystem paths, premise selection, shared symbol lowering or replay.
- **Dispatch:** standalone_not_dispatched — The batch syntax parser is exercised by the compiled regression, not by a wire command or host adapter.
- **Sources:** `formal/superposition-checker/first_order_core.rs::parse_bounded_cnf_document_syntax`, `formal/superposition-checker/first_order_core.rs::cnf_document_syntax_matches`, `formal/superposition-checker/first_order_core.rs::cnf_statement_span_matches`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; This syntax path has synthetic controls and no production dispatch.
- **Support-manifest assertions:**
  - `/limits/bounded_cnf_document_syntax_verified_standalone = true`
  - `/limits/bounded_cnf_document_max_statements = 512`
- **Limitation:** No shared symbol or arity checks, duplicate statement name policy, role policy, include closure, or multiple-clause IR replay is established here.

### bounded-cnf-axiom-document-dag-binding — Restricted CNF axiom document to decoded DAG soundness

- **Status:** proved standalone
- **Scope:** The whole caller-owned byte vector is parsed as a restricted CNF document and lowered under shared function and predicate tables and clause-local variable tables. Every statement must be an axiom and its decoded clause must equal the corresponding DAG input. Certified implies unsatisfiability of the complete lowered document in the declared arbitrary-carrier IR semantics.
- **Trust boundary:** The certificate DAG is already decoded and the immutable source vector is supplied by the caller. Original path identity, file acquisition, closure selection, proof parsing and status emission are not proved.
- **Dispatch:** standalone_not_dispatched — The compiled regression calls the wrapper directly; there is no wire command or production TPTP path.
- **Sources:** `formal/superposition-checker/first_order_core.rs::lower_cnf_document_syntax`, `formal/superposition-checker/first_order_core.rs::cnf_document_lowering_matches`, `formal/superposition-checker/first_order_core.rs::bind_cnf_axiom_inputs_with_work`, `formal/superposition-checker/first_order_core.rs::certify_cnf_axiom_document`
- **Gate evidence:** `pinned-verus-f2-cnf-axiom-document-4core-2026-11-24` (formal)
- **Corpus evidence:** not_applicable — no corpus; The standalone document path uses synthetic controls, including a two-axiom refutation. It is not dispatched for the TPTP corpus.
- **Support-manifest assertions:**
  - `/limits/bounded_cnf_document_shared_symbol_lowering_verified = true`
  - `/limits/bounded_cnf_axiom_document_dag_binding_verified_standalone = true`
  - `/limits/bounded_cnf_axiom_document_dag_binding_wire_dispatched = false`
- **Limitation:** One restricted source buffer, axiom role only, no includes or statement-name uniqueness policy. Parsing/lowering bounds are separate from the input-binding and replay counter.

### end-to-end-tptp-refutation-status — End-to-end refutation soundness for emitted TPTP results

- **Status:** open
- **Scope:** There is no end-to-end theorem from immutable original TPTP bytes through a selected closure and certificate bytes to an emitted theorem/unsatisfiable status.
- **Trust boundary:** The opt-in Verus gate is layered under a trusted TPTP adapter; ordinary defaults and the strict Rust kernel are not Verus-verified.
- **Dispatch:** opt_in_trusted_bridge_only — An opt-in dual-check mode exists, but its trusted bridge and non-formal CLI/coordinator path prevent an end-to-end TPTP theorem.
- **Sources:** `src/main.rs::run`, `crates/mrs-proover/src/strict.rs::verify_loaded_job_with_verus_gate`, `crates/mrs-proof-kernel/src/verus.rs::verify_with_verus_gate`
- **Gate evidence:** `pinned-verus-pilot-retirement-4core-2026-11-22` (scope_only)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; A finite decoded-DAG/bridge regression corpus is not end-to-end coverage of arbitrary original TPTP claims or a full archived proof.
- **Support-manifest assertions:**
  - `/checker_status = "verified_decoded_ir_not_end_to_end_tptp"`
  - `/limits/tptp_bridge_verified = false`
  - `/limits/mrs_integration_modes = ["shadow","opt_in_dual_check_trusted_adapter"]`
  - `rule[proof-dag-refutation].production_certification = false`
- **Open evidence:** F2 input/closure fidelity and F3 verified normalization/certificate transport are not complete.
- **Open evidence:** The required supported FOF, AVATAR/SAT, and original-problem model slices have not passed their formal gates.
- **Open evidence:** The current default/competition certification policy must not be relabeled as end-to-end verified.

### dynamic-search-completeness — Dynamic search completeness

- **Status:** open
- **Scope:** No theorem currently proves fairness, saturation, or refutational completeness of the executable dynamic given-clause/search procedure.
- **Trust boundary:** Search scheduling, pruning, deletion, AVATAR lifecycle, sharing, and resource limits are outside the decoded-IR proof kernel.
- **Dispatch:** unproved_search_policy — The executable search has runtime configuration checks, but no verified fair-procedure or search-refinement theorem is dispatched.
- **Sources:** `crates/mrs-search/src/lib.rs::check_completeness`, `crates/mrs-search/src/given_clause.rs::search`
- **Gate evidence:** `pinned-verus-pilot-retirement-4core-2026-11-22` (scope_only)
- **Corpus evidence:** scope_only — `supported-dag-regressions-14`; Proof replay fixtures do not establish completeness of the producer search procedure.
- **Support-manifest assertions:**
  - `/limits/ordered_calculus_conditions = false`
  - `/limits/proof_dag_certification = true`
- **Open evidence:** Define and prove an abstract fair unpruned procedure with immutable inference/history invariants.
- **Open evidence:** Prove indexing recall and redundancy/deletion contracts, then establish executable refinement separately.

## Pinned gates

### pinned-verus-pilot-retirement-4core-2026-11-22

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `5fdd65ec8c38395342b213ec60bc1b2cffa8fc9d` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-pilot-retirement-20261122/verus-verification.log`](../../docs/results/formal-pilot-retirement-20261122/verus-verification.log) — SHA-256 `bbab67f69f923c478db6544103afe17a8f6bcf41dae94ec418676cb3a435ffd0`
- **Source identity file:** [`docs/results/formal-pilot-retirement-20261122/source-identities.sha256`](../../docs/results/formal-pilot-retirement-20261122/source-identities.sha256) — SHA-256 `99f033db7d9f140a73878988326dbc1d9623e085274f66ee279b504730644361`
- **Checked source paths:** 5
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** Historical local full gate after explicitly retiring the narrow ground/schema pilots. Its original source identity manifest preserves the full run snapshot; this ledger cross-checks the still-identical source subset, while later formal-source and manifest revisions are bound by subsequent gates. Four physical cores were selected by affinity. Independent-runner reproduction was not run; this gate does not certify original TPTP bytes or production certification policy.

### pinned-verus-f2-identifier-span-4core-2026-11-22

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `f090237993c0ff6d0a029841b20bb813b9000976` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-name-span-2026-11-22/verus-verification.log`](../../docs/results/formal-f2-name-span-2026-11-22/verus-verification.log) — SHA-256 `7a93ec63edf5a9c97f0be3c6c498c1a931007450155b1bf9855db5ff814a0813`
- **Source identity file:** [`docs/results/formal-f2-name-span-2026-11-22/source-identities.sha256`](../../docs/results/formal-f2-name-span-2026-11-22/source-identities.sha256) — SHA-256 `af4a1e4ba7aeddd2817e88360107a0220b8415d8ae9187498b92924d2a99cf25`
- **Checked source paths:** 11
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** Initial local full pinned Verus/runtime/bridge/mutation gate for the standalone F2 identifier-span pilot, before the left token-boundary condition and its mutation control were added. Its original source identity manifest preserves that run; the ledger cross-checks only the still-identical source subset. The boundary-complete result is recorded in the subsequent gate. Four physical cores were selected by affinity; independent-runner reproduction was not run.

### pinned-verus-f2-identifier-boundaries-4core-2026-11-22

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `f090237993c0ff6d0a029841b20bb813b9000976` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-name-boundaries-2026-11-22/verus-verification.log`](../../docs/results/formal-f2-name-boundaries-2026-11-22/verus-verification.log) — SHA-256 `7bde3295b92accbfc5879a82c985ac7cc3f86848b4f13b36bd26a2e54229dc28`
- **Source identity file:** [`docs/results/formal-f2-name-boundaries-2026-11-22/source-identities.sha256`](../../docs/results/formal-f2-name-boundaries-2026-11-22/source-identities.sha256) — SHA-256 `41fc680c20b87849fb25cf8f62c8612ef9f107e0ddd87ac486e51619d56a4682`
- **Checked source paths:** 11
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** Historical boundary-complete local full pinned Verus/runtime/bridge/mutation gate for the standalone bounded F2 identifier-span pilot. Its source-identity manifest preserves the exact run snapshot; the ledger cross-checks only the still-identical source subset, with later changes re-bound by subsequent gates. Four physical cores were selected by affinity. The helper is not dispatched by the TPTP parser or production certification path; independent-runner reproduction was not run.

### pinned-verus-f2-cnf-lexer-4core-2026-11-22

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `2c87ec4eac4de7a922defd2c4ea8d2bef033592c` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-cnf-lexer-2026-11-22/verus-verification.log`](../../docs/results/formal-f2-cnf-lexer-2026-11-22/verus-verification.log) — SHA-256 `e584a5dd4b9dbf016b388560608b9d30e9b9db6786c39ce5b60052633b03cd6f`
- **Source identity file:** [`docs/results/formal-f2-cnf-lexer-2026-11-22/source-identities.sha256`](../../docs/results/formal-f2-cnf-lexer-2026-11-22/source-identities.sha256) — SHA-256 `da459fd891caf5b26317b8556c2efb2312e06d054e2a8c6b85e5b3f30d08a76e`
- **Checked source paths:** 11
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** Historical local full pinned Verus/runtime/bridge/mutation gate for the standalone bounded F2 lexical scanner. The worktree was dirty at its declared parent commit; the retained source-identity manifest preserves the full run snapshot, while this ledger cross-checks only the still-identical source subset. Later changes are bound by subsequent gates. Four physical cores were selected by affinity. The pinned-version Verus executable was supplied from the local cache after the release URL returned HTTP 404; its version, effective toolchain, and executable SHA are logged. Independent-runner reproduction was not run. The scanner is not dispatched by the TPTP parser or production certification path.

### pinned-verus-f2-cnf-parser-4core-2026-11-22

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `9bf962661076086a02be6592764dd5e72a1001af` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-cnf-parser-20261122/verus-verification.log`](../../docs/results/formal-f2-cnf-parser-20261122/verus-verification.log) — SHA-256 `19d47220536601ac224aa4fe123bc9ed63a9e19e4a9d0d075f8d9104100baeb5`
- **Source identity file:** [`docs/results/formal-f2-cnf-parser-20261122/source-identities.sha256`](../../docs/results/formal-f2-cnf-parser-20261122/source-identities.sha256) — SHA-256 `2e2c3fc859298467782dafe6d3156fbea4b7c9e61d8c9fd35fd046a625555a0e`
- **Checked source paths:** 11
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds; Runtime-mutation SMT rlimit: 30 default; 60 for first_order_core_resets_work_before_replay
- **Qualification:** Historical local pinned Verus/runtime/bridge/mutation gate for the standalone restricted annotated-CNF parser. The worktree was dirty at source commit 9bf962661076086a02be6592764dd5e72a1001af; the retained source-identity manifest preserves the full run snapshot, while this ledger cross-checks only the still-identical source subset. Later changes are bound by subsequent gates. Four physical cores were selected by affinity. The release-asset download attempt for this run returned HTTP 404, so Verus was built from exact pinned source commit cc615f27c3d3dec80a83324ed333e48f32d8686c; binary SHA-256 2d590f0e67e7dfc1f49829ec4cd1f254e50e6ad186f4b19fc0fa6cbf2d862420 is recorded and is not claimed to match the published release binary. The gate passed all four modules, runtime/bridge regressions, 68 verifier-negative mutations and 54 compiled-runtime mutations. Independent-runner reproduction was not run. The parser is not dispatched by production TPTP parsing, include handling or certification.

### pinned-verus-f3-literal-permutation-4core-2026-11-23

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `f028182991b60e346d142606062833c94b5dd81c` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f3-literal-permutation-20261123/verus-verification.log`](../../docs/results/formal-f3-literal-permutation-20261123/verus-verification.log) — SHA-256 `a44a60f407de2f687964e726543762038cd96ddb2f966975ea1b62b67fbdc9cc`
- **Source identity file:** [`docs/results/formal-f3-literal-permutation-20261123/source-identities.sha256`](../../docs/results/formal-f3-literal-permutation-20261123/source-identities.sha256) — SHA-256 `5581a3d471115c7710f83f8edcba3fa27a813d0234fbb2ed4eac34322f1ad9c6`
- **Checked source paths:** 13
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads: 4; Mutation workers: 4; Cargo build jobs: 4; First-order core SMT rlimit: 30; Runtime mutation compile timeout: 900 seconds; Runtime mutation SMT rlimit: 30 default; 60 for first_order_core_resets_work_at_dag_tautology, first_order_core_resets_work_before_replay, and first_order_core_without_clause_literal_charge
- **Qualification:** Passed local full pinned Verus/runtime/bridge/mutation gate for the initial F3 exact-ID literal-permutation DAG/wire slice. Verification used the cached pinned Verus 0.2026.11.21.cc615f2 binary because the release-asset URL returned HTTP 404; version, toolchain and executable hash are logged. The worktree was dirty at source commit f028182991b60e346d142606062833c94b5dd81c; the checked-source identity manifest binds the exact implementation, support manifest, mutation inventory and bridge tests. Four physical cores were selected by affinity. The gate passed all four formal modules (668 main-core checks), reproducible runtime, both bridge suites, 69 verifier-negative mutations and 55 compiled-runtime mutations. No independent-runner reproduction was run. This proves decoded-IR normalization only; host witness discovery and original TPTP fidelity remain trusted.

### pinned-verus-release-2026-11-23

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `90945bf637884e5d49934ea571755bbb6add8709` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261123/verus-verification.log`](../../docs/results/verus-release-20261123/verus-verification.log) — SHA-256 `43efc3309b3da367a740f9ad8a1bb7dab42fcd18e04f4a5665c069c96e514c03`
- **Source identity file:** [`docs/results/verus-release-20261123/source-identities.sha256`](../../docs/results/verus-release-20261123/source-identities.sha256) — SHA-256 `a8341071bc8739bc0b64db394323226d81b55fa46cdce23264ed1804ca848400`
- **Checked source paths:** 16
- **Gate configuration:** Available CPU threads: 8 (four physical cores); Verus threads: 4; Mutation workers: 4; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** Full local verification gate for published Verus 0.2026.11.22.1ce6a59 using the SHA-256-verified Linux x86_64 release asset. All four modules, runtime/DAG regressions, bridge suites, and the complete verifier-negative/compiled-runtime mutation inventories passed. The worktree was dirty at source commit 90945bf637884e5d49934ea571755bbb6add8709; the source identity manifest binds the exact checked files. Four physical cores were available, with no CPU affinity set. Full independent-runner verification was not run.

### pinned-verus-f3-alpha-permutation-4core-2026-11-23

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `cef44237029c7ffe436b640553627c882c000bca` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f3-alpha-permutation-20261123/verus-verification-commit.log`](../../docs/results/formal-f3-alpha-permutation-20261123/verus-verification-commit.log) — SHA-256 `fa033cf64442e062afc0c8fd54d4b514f6299e92562107fdfb1dd7aa8802865b`
- **Source identity file:** [`docs/results/formal-f3-alpha-permutation-20261123/source-identities-commit.sha256`](../../docs/results/formal-f3-alpha-permutation-20261123/source-identities-commit.sha256) — SHA-256 `5348d2c49e6530bf2ae079a76bb5241adb9ed6faa9cfb9fbcf07adcb1110a699`
- **Checked source paths:** 10
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads, mutation workers and Cargo jobs: 4 each; First-order core SMT rlimit: 30; Runtime-mutation compile timeout: 900 seconds
- **Qualification:** The complete pinned local gate passed against the dirty source tree at the declared parent commit. Its retained source manifest binds the checked implementation and corpus; this ledger cross-checks the still-identical source subset. Runtime reproducibility was checked on this host only; the guarantee is for decoded IR, not original TPTP bytes.

### pinned-verus-f3-paramod-orientation-4core-2026-11-23

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `722b4b32c3bc7e52d783187b1782e779fc01d5de` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f3-paramod-orientation-20261123/verus-verification.log`](../../docs/results/formal-f3-paramod-orientation-20261123/verus-verification.log) — SHA-256 `a3eac4da7f2965049ab960dd907ad471db8d83e859df31c07e184b3d759645f7`
- **Source identity file:** [`docs/results/formal-f3-paramod-orientation-20261123/source-identities.sha256`](../../docs/results/formal-f3-paramod-orientation-20261123/source-identities.sha256) — SHA-256 `2c964036c5201a7f5aced2ea285d7aad952039b46b733e2c25ae8f988a996e9e`
- **Checked source paths:** 1
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads, mutation workers and Cargo jobs: 4 each
- **Qualification:** The retained local gate source manifest binds the host orientation elaboration and bridge test at the time of the run. The ledger cross-checks the still-identical source subset. Runtime reproducibility is same-host only; original TPTP lowering and provenance remain trusted.

### pinned-verus-f2-premise-binding-4core-2026-11-24

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `a6c7ad1eac8d47a2177f94922980f86da7f31c13` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-premise-binding-20261124/verus-verification.log`](../../docs/results/formal-f2-premise-binding-20261124/verus-verification.log) — SHA-256 `80fd72e9968d21b2eb4e673415ffd7b1eeb3ccf15bc9d15259bc5e1f3fc6c11a`
- **Source identity file:** [`docs/results/formal-f2-premise-binding-20261124/source-identities.sha256`](../../docs/results/formal-f2-premise-binding-20261124/source-identities.sha256) — SHA-256 `a7ad03c6f23f6c02f19bbfbadc633f6271a9feda0df60172b95b4579891428b8`
- **Checked source paths:** 3
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads, mutation workers and Cargo jobs: 4 each
- **Qualification:** Its retained identity manifest binds the strict leaf index handoff and regression tests to that revision of the decoded-IR checker; the ledger cross-checks the still-identical source subset. Same-host reproduction is not an independent build attestation or formal verification of provenance.

### pinned-verus-f2-indexed-input-4core-2026-11-24

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `cfe5b7d8269fa6b03e52e425c5061b65453dde11` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-indexed-input-20261124/verus-verification.log`](../../docs/results/formal-f2-indexed-input-20261124/verus-verification.log) — SHA-256 `c105be5cb99fd1dc8fc17b538c98e48f36560d972da352f3e30d8eb4de170718`
- **Source identity file:** [`docs/results/formal-f2-indexed-input-20261124/source-identities.sha256`](../../docs/results/formal-f2-indexed-input-20261124/source-identities.sha256) — SHA-256 `e32b64c38a8171a9acecba096afc263b750983e89bc684224a8c4cb5fe1e655e`
- **Checked source paths:** 4
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6 (one logical CPU per physical core); Verus threads, mutation workers and Cargo jobs: 4 each; Main checker SMT limit: 30; seven compiled mutants use the per-case limit of 60
- **Qualification:** The full local pinned gate binds kind-21 decoding, exact positional replay, and bridge dispatch to the retained source identities. The ledger cross-checks the still-identical source subset. Reproduction is same-host; this does not verify TPTP byte provenance.

### pinned-verus-f2-single-axiom-4core-2026-11-24

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `c7d2bd4a7189cd8676c481516846d22026702e9d` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-single-axiom-20261124/verus-verification.log`](../../docs/results/formal-f2-single-axiom-20261124/verus-verification.log) — SHA-256 `65e3632e6501fb3e1479d10bed4ab64cb383357339fd2b99b513ef26fe7344b6`
- **Source identity file:** [`docs/results/formal-f2-single-axiom-20261124/source-identities.sha256`](../../docs/results/formal-f2-single-axiom-20261124/source-identities.sha256) — SHA-256 `4bd2aa0e8729bc7a5d8e79403a467eb93fcb1d0acb36b4afd375f04d6981e24b`
- **Checked source paths:** 4
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6; Verus threads, mutation workers and Cargo jobs: 4 each; Checker SMT limit 30; nine legacy runtime mutants use the case-specific compile limit 60
- **Qualification:** The retained pinned local run binds the standalone singleton byte-to-DAG composition and its negative controls. The ledger cross-checks the still-identical source subset. Matching runtime builds establish same-host reproduction only. The singleton checker is not a wire or production path.

### pinned-verus-f2-cnf-document-4core-2026-11-24

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `16beb97dad2a7b98ef7f150fa9dc12904c0256a5` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-cnf-document-20261124/verus-verification.log`](../../docs/results/formal-f2-cnf-document-20261124/verus-verification.log) — SHA-256 `f555df6dfcd5ce22dd28b2df1a6978437b731ab470df0ace1935885faa4dc7c7`
- **Source identity file:** [`docs/results/formal-f2-cnf-document-20261124/source-identities.sha256`](../../docs/results/formal-f2-cnf-document-20261124/source-identities.sha256) — SHA-256 `f2bb2ac1e25d6f21a20bb09c6a58939c516abafbcce62a135e6c3a12ca80593c`
- **Checked source paths:** 4
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6; Verus threads, mutation workers and Cargo jobs: 4 each; Checker SMT limit 30; thirteen runtime mutants use the case-specific compile limit 60
- **Qualification:** The retained pinned local run binds the standalone document-syntax parser and its coverage mutation to its checked source. The ledger cross-checks the still-identical source subset. Runtime build reproduction is same-host only.

### pinned-verus-f2-cnf-axiom-document-4core-2026-11-24

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `1d4e2e3be7e1231c01d13247ecf6da6106d34278` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/formal-f2-cnf-axiom-document-20261124/verus-verification.log`](../../docs/results/formal-f2-cnf-axiom-document-20261124/verus-verification.log) — SHA-256 `e8a1a6cf52a75d1feb92a60d0609e5169e3d72f8a07390d2120ab40bd2896596`
- **Source identity file:** [`docs/results/formal-f2-cnf-axiom-document-20261124/source-identities.sha256`](../../docs/results/formal-f2-cnf-axiom-document-20261124/source-identities.sha256) — SHA-256 `90719d6d2be6cc93a9c35e8953f9c45987a9f7819724afde3889f4aaa0aa6189`
- **Checked source paths:** 9
- **Gate configuration:** CPU affinity: taskset -c 0,2,4,6; Verus threads, mutation workers and Cargo jobs: 4 each; Checker SMT limit 30; seventeen runtime mutants use the case-specific compile limit 60
- **Qualification:** The complete pinned local run binds the multi-clause document-level lowering and axiom-document binding to the checked source. Runtime build reproduction is same-host only. No production wire command, include-closure proof, or end-to-end status guarantee is established.

### pinned-verus-release-2026-12-10

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `c4d2cb66df8dda3a40e6d714f23a246aba680d93` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261210/verus-verification.log`](../../docs/results/verus-release-20261210/verus-verification.log) — SHA-256 `d16739ad1cca8ecdccb4b954b32fe06814a81bdc453418786a688365ed0eec0b`
- **Source identity file:** [`docs/results/verus-release-20261210/source-identities.sha256`](../../docs/results/verus-release-20261210/source-identities.sha256) — SHA-256 `616a17dd4ebde717174cfe0dfac544a312787483c0f477b1feebcd46c2824d64`
- **Checked source paths:** 18
- **Gate configuration:** Detected physical cores: 2; default Verus/mutation workers: 2; First-order core SMT rlimit: 60; Slow closure-composition runtime mutant SMT rlimit: 240; compile ceiling: 900 seconds; The bulk mutation inventory was observed before the physical-core default fix; the slow mutant was rerun alone
- **Qualification:** Full pinned-gate evidence for Verus 0.2026.12.06.d8ac11a under Rust 1.100.1: 727 first-order-core items, all four module checks, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations passed. The worktree was dirty at parent commit c4d2cb66df8dda3a40e6d714f23a246aba680d93. The closure-composition runtime mutant required rlimit 240 and was verified in a split rerun after the bulk mutation inventory hit its former 300-second compile ceiling.

### pinned-verus-release-2026-12-17

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `f9a97dc2671e4191af27e7888d939c7e61005e01` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261217/verus-verification.log`](../../docs/results/verus-release-20261217/verus-verification.log) — SHA-256 `af1184c7e1d702f9f5cc15e4310a57fe7154c37f26d514cb4913a989a1b4ffe4`
- **Source identity file:** [`docs/results/verus-release-20261217/source-identities.sha256`](../../docs/results/verus-release-20261217/source-identities.sha256) — SHA-256 `ca0984493065da24af4e8b256fc06abb3543a03e86d692dfbd823ecb4b8a4e73`
- **Checked source paths:** 18
- **Gate configuration:** Detected physical cores: 2; default Verus/mutation workers: 2; First-order core SMT rlimit: 60; Slow closure-composition runtime mutant SMT rlimit: 240; compile ceiling: 900 seconds; Single complete gate run (no split rerun required)
- **Qualification:** Full pinned-gate evidence for Verus 0.2026.12.06.d8ac11a at source commit f9a97dc2671e4191af27e7888d939c7e61005e01, after raising the wire ceilings (1,048,576 nodes/inputs, 256 MiB request, 1,000,000,000 work bound, 600 s / 4 GiB child limits) and updating the runtime regressions to the new bounds: 729 first-order-core items (module counts 5 / 729 / 5 / 5), zero errors, reproducible runtime/DAG regressions and bridge suites, and 76 verifier-negative plus 57 compiled-runtime mutations passed in a single run. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-17-fof

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `bd108d58a42b08cb488949d8c39f089a4aa14f9f` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261217-fof/verus-verification.log`](../../docs/results/verus-release-20261217-fof/verus-verification.log) — SHA-256 `2d83bf17728ab71fc619fac5beb9cfc8d5df23ec4590cd7e4d6ee157a569ae15`
- **Source identity file:** [`docs/results/verus-release-20261217-fof/source-identities.sha256`](../../docs/results/verus-release-20261217-fof/source-identities.sha256) — SHA-256 `ca0984493065da24af4e8b256fc06abb3543a03e86d692dfbd823ecb4b8a4e73`
- **Checked source paths:** 18
- **Gate configuration:** Detected physical cores: 2; default Verus/mutation workers: 2; First-order core SMT rlimit: 60; Slow closure-composition runtime mutant SMT rlimit: 240; compile ceiling: 900 seconds; Single complete gate run (no split rerun required)
- **Qualification:** Full pinned-gate evidence for Verus 0.2026.12.06.d8ac11a at source commit bd108d58a42b08cb488949d8c39f089a4aa14f9f, after the bridge gained FOF problem clausification (producer clausifier for inputs, transformation-chain aliasing, predicate-definition binding, unused-input pruning). The checked Verus sources are identical to the earlier 2026-12-17 ceiling gate (same source-identities manifest hash); 729 first-order-core items (module counts 5 / 729 / 5 / 5), zero errors, reproducible runtime/DAG regressions and bridge suites including the new FOF clausification test, and 76 verifier-negative plus 57 compiled-runtime mutations passed in a single run. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-17-synthetic-prune

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `795c02583cde2bf9dae661a170dfea4dc1c0ae95` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261217-synthetic-prune/verus-verification.log`](../../docs/results/verus-release-20261217-synthetic-prune/verus-verification.log) — SHA-256 `f5e4d8cd4785c52f6dc283d39a54b18de11a2c6e669e1cb05db07636527b0442`
- **Source identity file:** [`docs/results/verus-release-20261217-synthetic-prune/source-identities.sha256`](../../docs/results/verus-release-20261217-synthetic-prune/source-identities.sha256) — SHA-256 `ab40f6b8256c8dcdf3b064eece5de20dfd9db582a3a9ad756051f3b3948f9847`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete gate run (no split rerun required); all 11 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-tree gate for explicit synthetic-node pruning at parent 795c02583cde2bf9dae661a170dfea4dc1c0ae95, subsequently committed as d694192. Disconnected synthetic IndexedInput siblings from FOF clausification and disconnected definition-elimination/reflexivity chains are tracked and pruned with checked root/parent remapping; genuine disconnected proof nodes remain fail-closed. The pinned Verus core is unchanged: module counts 5 / 729 / 5 / 5, zero errors, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations passed. All 11 ignored bridge tests, including the exact 14-case corpus and disconnected-input negatives, passed separately. The v6 Dec-11 shadow audit certified 39/888 eligible proofs and eliminated all 19 rejected_ir rows. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-17-multiparent-ac

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `cc8a63b55a6c3c7746cf99e9b6e7d2860eee10c5` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261217-multiparent-ac/verus-verification.log`](../../docs/results/verus-release-20261217-multiparent-ac/verus-verification.log) — SHA-256 `cd4833735baa4996f22e22411f8824c6b4eeff42900db140c580a17cc31c821d`
- **Source identity file:** [`docs/results/verus-release-20261217-multiparent-ac/source-identities.sha256`](../../docs/results/verus-release-20261217-multiparent-ac/source-identities.sha256) — SHA-256 `e0e092848049bf22dfebe10de6576c3674fce1fcec2de7ab2eb606f183d0d15d`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete gate run (no split rerun required); all 12 ignored bridge tests passed separately
- **Qualification:** Adapter-only gate at source commit cc8a63b55a6c3c7746cf99e9b6e7d2860eee10c5 for bounded multi-parent AC elaboration. ac_normalization, ac_superposition, and ac_resolution are translated only into existing checked DAG rules after validating every cited AC context axiom; host rewrite discovery is not evidence. Genuine disconnected proof/context nodes remain fail-closed. The pinned core passed module counts 5 / 729 / 5 / 5, zero errors, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 12 ignored bridge tests, including exact 14-case corpus counts and forged/disconnected controls, passed separately. The v7 Dec-11 audit clears all 156 unsupported-parent-count rows: 51/888 eligible proofs certify, 11 reject for genuine disconnected AC context, and 826 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-17-superposition

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `57fb5c3b37d529c7a82a3b1cd1b6e1dc548c2956` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261217-superposition/verus-verification.log`](../../docs/results/verus-release-20261217-superposition/verus-verification.log) — SHA-256 `a3212e3d6b856a3eccc5907a7b0459c098cd9594b01a43cb7629c86eb30a4d15`
- **Source identity file:** [`docs/results/verus-release-20261217-superposition/source-identities.sha256`](../../docs/results/verus-release-20261217-superposition/source-identities.sha256) — SHA-256 `717033ac7578edf1249b5560c863037566f8a8b3258c1882bebe6c14e4ed7b08`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete gate run (no split rerun required); all 13 ignored bridge tests passed separately
- **Qualification:** Adapter-only source-commit gate for ordinary superposition orientation and definition-collapse instantiation. Reverse source equality is admitted only through an explicit checked symmetry node; the definition-collapse fallback alpha-freshens its parent and emits a checked Instantiation node. Forged conclusion controls and genuine disconnected-input controls remain fail-closed. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 13 ignored bridge tests and the exact 14-case corpus pass. V8 clears all 145 original superposition-certificate failures: 70/888 eligible proofs certify, 11 genuine disconnected AC-context inputs reject, and 807 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-18-recorded-demod

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `497e317dc0011cbd5be5ce7aee8efb858a7d1fd2` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261218-recorded-demod/verus-verification.log`](../../docs/results/verus-release-20261218-recorded-demod/verus-verification.log) — SHA-256 `4c822912fb4c7a8bc52726d7fc3fa78847ef541c78329bedb68ceaf965213cff`
- **Source identity file:** [`docs/results/verus-release-20261218-recorded-demod/source-identities.sha256`](../../docs/results/verus-release-20261218-recorded-demod/source-identities.sha256) — SHA-256 `5357c9a68ffb32e560512bd32e5f45d6839093a1bbb0b4ff778b79ecb266ad5f`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact checked sources subsequently committed as 2be6c2b; all 14 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 497e317dc0011cbd5be5ce7aee8efb858a7d1fd2 for recorded demodulation-trace replay. The source identity manifest binds the exact implementation subsequently committed as 2be6c2b: each recorded literal/path/parent index is re-applied through checked Demodulation nodes, with bounded intermediate clauses and fail-closed fallback. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 14 ignored bridge tests and the exact 14-case corpus pass. V9 moves 81 of 192 former demodulation failures directly to certification and reaches 171/888 eligible certifications, 19 genuine disconnected-input rejections, and 698 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-18-cnf-alpha

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `ed75c279d74fa19f1186fae88589956d6dea02ce` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261218-cnf-alpha/verus-verification.log`](../../docs/results/verus-release-20261218-cnf-alpha/verus-verification.log) — SHA-256 `46f4dd419f3f0ab7dd35dd001d8b74756401911f2781641ff54a47eb6df81196`
- **Source identity file:** [`docs/results/verus-release-20261218-cnf-alpha/source-identities.sha256`](../../docs/results/verus-release-20261218-cnf-alpha/source-identities.sha256) — SHA-256 `cda2c2b30a18f9c16e3c4e7af427ce6fa4217b122ec0e1ee5e81ade5ce9bd13b`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact checked sources subsequently committed as 80f2616; all 15 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at ed75c279d74fa19f1186fae88589956d6dea02ce for FOF cnf_transformation candidate alpha/literal transport; the exact checked sources were subsequently committed as 80f261680a20b5a3aa12aede1f71d050fb1d06c6. Candidate clauses are connected to exported clauses only through checked LiteralPermutation or AlphaPermutation nodes before the existing weakening/instantiation fallback. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 15 ignored bridge tests and the exact 14-case corpus pass. V10 clears all 73 eligible instantiate-conclusion-mismatch rows: 189/888 proofs certify, 26 genuine disconnected/proof-context rows reject, and 673 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-18-sr-symmetry

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `69aee54684b930aa8442d17c1f4e7a98bc2e4452` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261218-sr-symmetry/verus-verification.log`](../../docs/results/verus-release-20261218-sr-symmetry/verus-verification.log) — SHA-256 `66eaa5a002bbcf2cb6eefcd44d9cd896f355513bc64ebdc52f52ca1c5b551491`
- **Source identity file:** [`docs/results/verus-release-20261218-sr-symmetry/source-identities.sha256`](../../docs/results/verus-release-20261218-sr-symmetry/source-identities.sha256) — SHA-256 `c0c8f624cd33f547d2f71b3c1690a7761f8e89085f4a70d6a28b13cbb5342942`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact checked sources subsequently committed as 9b2c0d7; all 16 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 69aee54684b930aa8442d17c1f4e7a98bc2e4452 for subsumption-resolution equality-orientation elaboration; the exact checked sources were subsequently committed as 9b2c0d78e7c600c047c2bf0300ee925f0cf32e54. Every active-clause reversal is emitted as a checked Symmetry node before the verified SubsumptionResolution certificate, and synthetic ancestry referenced by retained disconnected proof nodes is preserved for fail-closed DAG closure rejection. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 16 ignored bridge tests and the exact 14-case corpus pass. V11 clears all 68 eligible subsumption-resolution-certificate rows: 254/888 proofs certify, 30 genuine disconnected/proof-context rows reject, and 604 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-18-multiparent-cnf

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `7ef4b10e4bef392bf794e0a888e8b568042a2867` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261218-multiparent-cnf/verus-verification.log`](../../docs/results/verus-release-20261218-multiparent-cnf/verus-verification.log) — SHA-256 `9f266238cb1486d768a37e58a4b4737a9fd4987ac1d1a2482df0b15ce41c7298`
- **Source identity file:** [`docs/results/verus-release-20261218-multiparent-cnf/source-identities.sha256`](../../docs/results/verus-release-20261218-multiparent-cnf/source-identities.sha256) — SHA-256 `5b0fc9eb89b0eb38e9dea2cecb7caa28bb326a1c02e2297cb10a6b17509e1cda`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC 2.41 loader/tool wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact checked sources subsequently committed as 1af8f98; all 17 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 7ef4b10e4bef392bf794e0a888e8b568042a2867 for multi-parent FOF cnf_transformation candidate transport; the exact checked sources were subsequently committed as 1af8f98e5836aa2f2ec51e021a3046aa0ddab292. Every cited source/definition parent must have a clausified candidate set; the bounded union is connected to the exported clause only through an existing checked IndexedInput transport, literal/alpha permutation, or weakening node. Synthetic definition-input aliases are pruned only when disconnected, while genuine retained ancestry remains fail-closed. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 17 ignored bridge tests and the exact 14-case corpus pass. V12 moves 16 of 34 multi-parent CNF rows to certification: 270/888 proofs certify, 30 genuine disconnected/proof-context rows reject, and 588 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-21-avatar-split

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `80c5603e89e5549191906353c4869ee7f8eb1564` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261221-avatar-split/verus-verification.log`](../../docs/results/verus-release-20261221-avatar-split/verus-verification.log) — SHA-256 `9fab1b0f1a27b6b382a6ec03614b7b21560736d4e406380703643c1061f88bae`
- **Source identity file:** [`docs/results/verus-release-20261221-avatar-split/source-identities.sha256`](../../docs/results/verus-release-20261221-avatar-split/source-identities.sha256) — SHA-256 `ac5631e1bc3aeae882016224882f3acd741b3f9094169c508d6039669e171515`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 4f6365f1; all 18 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate for explicit AVATAR split/component/branch/SAT elaboration. check_avatar_structure remains the trusted metadata and SAT-structure authority. Marker erasure is branch-local, ordinary steps are emitted only as existing checked DAG rules, and the final SAT roll-up is bounded resolution saturation over the original AVATAR ancestor closure. No n-ary AVATAR rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 18 ignored bridge tests and the exact 14-case corpus pass. V13 moves 10 of 28 avatar_split_clause rows to certification: 280/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 578 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-21-condensation-transport

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `eae89235237609f53b000de1ac9594019b912059` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261221-condensation-transport/verus-verification.log`](../../docs/results/verus-release-20261221-condensation-transport/verus-verification.log) — SHA-256 `b4d084a7dbec477d4c1025de65b00992aecaa7ce200dd7a56275f6eaf42c1352`
- **Source identity file:** [`docs/results/verus-release-20261221-condensation-transport/source-identities.sha256`](../../docs/results/verus-release-20261221-condensation-transport/source-identities.sha256) — SHA-256 `a0376c1ed1289259a563ebec50631bc090e10ac8a36d1678ec4eaac5298efb0c`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 8d96b440; all 19 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at eae89235237609f53b000de1ac9594019b912059 for goal-guided condensation discovery and resolution-plus-condensation transport; the exact checked sources were subsequently committed as 8d96b440c2a0d12024bcb416d4745e5e11b3e030. The host discovers only a complete substitution and explicit inclusion map for the existing verified Condensation rule. A producer resolution conclusion reached by contraction is elaborated as the exact FirstOrderResolution node followed by a checked Condensation node, and fresh variable-ID transport uses a checked alpha/permutation node. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 19 ignored bridge tests and the exact 14-case corpus pass. V14 moves all three remaining no-supported-condensation rows to certification: 283/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 575 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-21-symmetry-alpha-transport

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `46c7caef9f3da5a933f92feda54442d160c4b102` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261221-symmetry-alpha/verus-verification.log`](../../docs/results/verus-release-20261221-symmetry-alpha/verus-verification.log) — SHA-256 `9e8de9f54d2b76a88a11bf57cc2793dbfa9696c59ad72d5167732772e61afb59`
- **Source identity file:** [`docs/results/verus-release-20261221-symmetry-alpha/source-identities.sha256`](../../docs/results/verus-release-20261221-symmetry-alpha/source-identities.sha256) — SHA-256 `e03bc393ff5e5ee7d8b5969c946dfa689483dc8825eb473081abe5156bc9c853`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as d00a5ca2; all 20 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 46c7caef9f3da5a933f92feda54442d160c4b102 for ordinary conclusion transport decomposed into one exact equality Symmetry node followed by a checked literal/alpha permutation. The exact checked sources were subsequently committed as d00a5ca257b93d9e7218f3be9f896863f1e3a923. Multi-parent ac_normalization and ac_superposition labels remain outside this sequence and on their dedicated replay paths. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 20 ignored bridge tests and the exact 14-case corpus pass. V15 moves 12 ordinary conclusion-transport rows to certification: 295/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 563 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-21-definition-collapsed-demodulation

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `a49f42c44fadf6de77596b3c5176fe7781c9fbb9` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261221-definition-collapse/verus-verification.log`](../../docs/results/verus-release-20261221-definition-collapse/verus-verification.log) — SHA-256 `1ab36c0dd504f3b5f33457dfa032af188f079a5043253c78e25281ec65af6640`
- **Source identity file:** [`docs/results/verus-release-20261221-definition-collapse/source-identities.sha256`](../../docs/results/verus-release-20261221-definition-collapse/source-identities.sha256) — SHA-256 `e26916d1791ecd12893b51c9f0de01d99f02f0ce3c8bd4db1a4521191986bd7c`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 87698d05; all 21 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at a49f42c44fadf6de77596b3c5176fe7781c9fbb9 for demodulation residuals after equational-definition substitution. A non-synthetic parent instance is emitted through the existing checked Instantiation rule; a reflexive conclusion whose cited ancestry is wholly synthetic definition nodes is emitted as checked Reflexivity and remains eligible for narrow root-disconnected pruning. The exact checked sources were subsequently committed as 87698d05624af80ecedd3ad70c20fbec5e8177fe. Genuine ordinary disconnected nodes remain fail-closed. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 21 ignored bridge tests and the exact 14-case corpus pass. V16 moves five definition-collapse rows to certification: 300/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 558 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-22-superposition-condensation

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `c0965f284abf91254794c32b67ae900868b170d4` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261222-superposition-condensation/verus-verification.log`](../../docs/results/verus-release-20261222-superposition-condensation/verus-verification.log) — SHA-256 `031173b9a7048e11d291896f2641c0b08fda8b4efcb19d78cda11ef5eb2dedc2`
- **Source identity file:** [`docs/results/verus-release-20261222-superposition-condensation/source-identities.sha256`](../../docs/results/verus-release-20261222-superposition-condensation/source-identities.sha256) — SHA-256 `94a25953e18e7305d88acaa04071e2b1fef92479174d4e1a0f4248a8c24abaef`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 1466a075; all 22 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at c0965f284abf91254794c32b67ae900868b170d4 for exact Superposition certificates whose producer conclusion is reached through the existing checked Condensation rule. The exact checked sources were subsequently committed as 1466a075fee0bd8559d02ab5455ed71b585e463b. The bridge emits the exact Superposition node first and a separate Condensation node; it does not trust the TSTP label to cover both operations. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 22 ignored bridge tests and the exact 14-case corpus pass. V17 adds two superposition-condensation certifications: 302/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 556 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-22-ac-citation-ancestry

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `58a3bc28c8dc0b18cd08fa539a0db6854d61a086` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261222-ac-citation-ancestry/verus-verification.log`](../../docs/results/verus-release-20261222-ac-citation-ancestry/verus-verification.log) — SHA-256 `03d02b6f201828c4832d0292f26bb20e4652584d21839fe674eb3e2c95edb6bc`
- **Source identity file:** [`docs/results/verus-release-20261222-ac-citation-ancestry/source-identities.sha256`](../../docs/results/verus-release-20261222-ac-citation-ancestry/source-identities.sha256) — SHA-256 `402696c73f27811dd36fb2f99f85d57ba826cfd31e37498ea120bcb8bd85144f`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as f882f4e9; all 23 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 58a3bc28c8dc0b18cd08fa539a0db6854d61a086 for symmetry/alpha transport of exact multi-parent AC replays that retain every cited parent. The exact checked sources were subsequently committed as f882f4e96c2178df9e1ee6594d7dc22c0ea64b09. The bridge permits the existing checked Symmetry and permutation edges only when a host-side ancestry walk covers all original citations; uncovered citations remain fail-closed. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 23 ignored bridge tests and the exact 14-case corpus pass. V18 adds one ancestry-preserving AC transport certification: 303/888 eligible proofs certify, 30 genuine disconnected/proof-context rows reject, and 555 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-22-definition-demod-traces

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `43a26671cef173398686377b8abd5444578a0485` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261222-definition-demod-traces/verus-verification.log`](../../docs/results/verus-release-20261222-definition-demod-traces/verus-verification.log) — SHA-256 `20eefff17d2d89bfba89ced8e1b606158fa7301f46588fd98f2328308046159d`
- **Source identity file:** [`docs/results/verus-release-20261222-definition-demod-traces/source-identities.sha256`](../../docs/results/verus-release-20261222-definition-demod-traces/source-identities.sha256) — SHA-256 `1b84c574939ff42e34b806dd0f14950342b573c7261c1e5f5ef3cf6bd7290a28`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as bef1adb1; all 24 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 43a26671cef173398686377b8abd5444578a0485 for recorded demodulation traces whose cited equational-definition parent collapses to reflexivity. The exact checked sources were subsequently committed as bef1adb168f8c5a6dc24935bffc89bb3a0fdb9ef. The host skips only zero-effect entries tracked in definition or synthetic-definition ancestry; every remaining rewrite is emitted through the existing checked Demodulation rule, while ordinary reflexive citations and disconnected nodes remain fail-closed. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 24 ignored bridge tests and the exact 14-case corpus pass. V19 adds 36 definition-trace certifications with zero certification regressions: 339/888 eligible proofs certify, 31 reject, and 518 remain Unknown. The one additional rejection is a genuine decoded-DAG root-closure failure for disconnected ordinary AC axioms in GRP184-3. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-22-forward-definitions

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `b8e9f5d27f00f51b559787b1b584fe01bd3b5660` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261222-forward-definitions/verus-verification.log`](../../docs/results/verus-release-20261222-forward-definitions/verus-verification.log) — SHA-256 `f847124b827c36468c4c54424d21ca6299069403fc8fef6f52466449aaa29d33`
- **Source identity file:** [`docs/results/verus-release-20261222-forward-definitions/source-identities.sha256`](../../docs/results/verus-release-20261222-forward-definitions/source-identities.sha256) — SHA-256 `2344cc511edad239f43aed5663a88a091a5cfc8d761954bf500a907e7950e151`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 2f14140d; all 25 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at b8e9f5d27f00f51b559787b1b584fe01bd3b5660 for equational definitions whose right-hand side depends on a fresh symbol introduced later in proof order. The exact checked sources were subsequently committed as 2f14140dab4d7e18bc4d4392706f2c3293790a1b. Strict definition validation remains in original proof order, while a host precollection pass supplies the complete substitution map to every lowered clause; cycles fail closed before expansion and recursive depth is capped. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 25 ignored bridge tests and the exact 14-case corpus pass. V20 adds three forward-definition certifications with zero certification regressions: 342/888 eligible proofs certify, 31 reject, and 515 remain Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-22-ac-normalization

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `27885d2495a6e329e2dc8dd035975fb8be044bda` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261222-ac-normalization/verus-verification.log`](../../docs/results/verus-release-20261222-ac-normalization/verus-verification.log) — SHA-256 `2de65b365453b838d74269447c47550b686ad2110ff14f8918acbde511d585b2`
- **Source identity file:** [`docs/results/verus-release-20261222-ac-normalization/source-identities.sha256`](../../docs/results/verus-release-20261222-ac-normalization/source-identities.sha256) — SHA-256 `61609fc85fee0ff14203fb303dbec8ae671d94ab63439658bfa2f614b90c0151`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 1e0aaa9c; all 26 ignored bridge tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 27885d2495a6e329e2dc8dd035975fb8be044bda for ac_normalization conclusions elaborated into exact existing Demodulation nodes. The exact checked sources were subsequently committed as 1e0aaa9cbef964ea5350d2e988ab3b62312a852f. A trusted structural-distance heuristic orders bounded search only; every transition has a checked certificate, final output transport remains checked, and cited-parent closure stays fail-closed. Limits are 64 depth, 4,096 states and 4,000,000 rewrite-work units. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 26 ignored bridge tests and the exact 14-case corpus pass. V21 adds three directed AC-normalization certifications with zero certification regressions: 345/888 eligible proofs certify, 32 reject, and 511 remain Unknown. The additional rejection is a genuine root-closure failure for disconnected ordinary nodes in LAT018-1. Four near-deadline rows were superseded by clean solo reruns at the exact final binary. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-23-alpha-ac-normalization

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `7b6821ef6678ac1f68cb8ba99aaf3c071dfa8eba` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261223-alpha-ac-normalization/verus-verification.log`](../../docs/results/verus-release-20261223-alpha-ac-normalization/verus-verification.log) — SHA-256 `1a468689668406095c1e214d69e48b17567b9063d23ce2f7d572d31606709c2f`
- **Source identity file:** [`docs/results/verus-release-20261223-alpha-ac-normalization/source-identities.sha256`](../../docs/results/verus-release-20261223-alpha-ac-normalization/source-identities.sha256) — SHA-256 `4edf31ed356c3c41fe74c5abe4953bfaf1e8acd5a0ca1f2090fdcf39c15c2289`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as db913d37; all 26 ignored bridge tests and 374 kernel tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at 7b6821ef6678ac1f68cb8ba99aaf3c071dfa8eba for an alpha-insensitive structural key ordering the existing bounded AC-normalization Demodulation search. The exact checked sources were subsequently committed as db913d376c46427f286e57a83fc228bae3089a10. Variable IDs are conflated only by the trusted search-order heuristic; every retained transition and the final alpha/permutation output remain exactly checked, with unchanged 64-depth, 4,096-state, 4,000,000-work and cited-parent-closure limits. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 26 ignored bridge tests and the exact 14-case corpus pass. V22 adds one alpha-ordering certification with zero certification regressions: 346/888 eligible proofs certify, 32 reject, and 510 remain Unknown. Four near-deadline rows were superseded by clean solo reruns at the exact final binary. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-23-ranked-ac-variants

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `ad42de2ce902b0fd2c0bba4a330c4d6cef4af635` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261223-ranked-ac-variants/verus-verification.log`](../../docs/results/verus-release-20261223-ranked-ac-variants/verus-verification.log) — SHA-256 `9b6fde3a71c0ec02d3e6f1b3a0c67bc0310a8d126431288a1b5db7d3663a9da9`
- **Source identity file:** [`docs/results/verus-release-20261223-ranked-ac-variants/source-identities.sha256`](../../docs/results/verus-release-20261223-ranked-ac-variants/source-identities.sha256) — SHA-256 `fbf50ceba87fc5b9bfcfe1900432b1197d7cbbcc964fd8979ad54089492728d6`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 1e8cf335; all 26 ignored bridge tests and 374 kernel tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at ad42de2ce902b0fd2c0bba4a330c4d6cef4af635 for goal-ranked parent-variant discovery in the existing ac_resolution/ac_superposition replay paths. The exact checked sources were subsequently committed as 1e8cf335d70777c4511ef02cdc5ba2c30ae083a6. Legacy breadth-first search is tried unchanged first; only then does a host-side alpha-insensitive structural ranking explore at most 16 rewrites, 192 states and 750,000 rewrite-work units with a 128 pair-index budget. Every selected transition is replayed as an exact existing Demodulation node, the existing Resolution or Superposition rule rechecks the conclusion, and cited-parent ancestry remains fail-closed. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 26 ignored bridge tests, 374 kernel tests and the exact 14-case corpus pass. Under the same 888-proof eligibility convention as V22, V23 adds seven AC-superposition certifications with zero certification regressions or new rejected rows: 353 certify, 32 reject and 503 remain Unknown. The full 892-row audit has 353 certified, 32 rejected and 507 Unknown, with 887 strict VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-24-definition-renaming

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `c22dc4d556ee6d1ae9e4d8a94d9f818d491d9a24` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261224-definition-renaming/verus-verification.log`](../../docs/results/verus-release-20261224-definition-renaming/verus-verification.log) — SHA-256 `e81d43c24a5475937275fa6aa1cec256ccd18374778f64b42709be7ffaf2fad3`
- **Source identity file:** [`docs/results/verus-release-20261224-definition-renaming/source-identities.sha256`](../../docs/results/verus-release-20261224-definition-renaming/source-identities.sha256) — SHA-256 `b2889112b26973c4eb2940f044b31652d2aa827cc35cbb42c24aa760129484da`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as eed853f5; all 27 ignored bridge tests and 374 kernel tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at c22dc4d556ee6d1ae9e4d8a94d9f818d491d9a24 for strict-checked FOF definition_renaming transport into the exact source premise's existing clausified candidate set. The exact checked sources were subsequently committed as eed853f5128a204d9581302569ac1c0521e3e7ff. The host replays the strict bounded formula relation for every cited introduced definition, reuses only nonempty definition clause sets entirely represented in the source candidate set, preserves synthetic definition-node pruning, and retains genuine ordinary nodes for the verified root-closure check. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 27 ignored bridge tests, 374 kernel tests and the exact 14-case corpus pass. Among the 887 strict-VerifiedGood rows, V24 adds 12 definition-renaming certifications with zero certification regressions: 365 certify, 34 reject and 488 remain Unknown, versus V23's 353 / 32 / 502. The two additional rejected rows, CASC-J13 FEQ GEO085+1 and NUM853+2, expose genuine disconnected ordinary nodes and are rejected by the verified DAG root-closure contract rather than being pruned. The full 892-row audit has 365 certified, 34 rejected and 493 Unknown, with 887 strict VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-24-ranked-recorded-demod

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `dc3e0207060bccc0aabb3ab4fe23d3150141db47` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261224-ranked-recorded-demod/verus-verification.log`](../../docs/results/verus-release-20261224-ranked-recorded-demod/verus-verification.log) — SHA-256 `f72b18c9247bf1563b865fc7fe5a232acb502f0bf7507628e19cb9a15013cc7f`
- **Source identity file:** [`docs/results/verus-release-20261224-ranked-recorded-demod/source-identities.sha256`](../../docs/results/verus-release-20261224-ranked-recorded-demod/source-identities.sha256) — SHA-256 `03c55c5b739136a02cc1cd9540f73752df43ec7f6097a43b8178fdb981ba5c64`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 084a19f7; all 27 ignored bridge tests and 374 kernel tests passed separately
- **Qualification:** Adapter-only dirty-parent gate at dc3e0207060bccc0aabb3ab4fe23d3150141db47 for compatibility-first goal-ranked producer-recorded demodulation trace discovery. The exact checked sources were subsequently committed as 084a19f7a963e6912d59d124068876744ddecfcc. The legacy breadth-first exact trace search runs first; only then does a one-state fallback rank candidates by goal shape, with 750,000 work units per recorded step and 4,000,000 total. Retained candidates carry the exact Demodulation certificate constructed at the recorded literal/path, and materialization requires target/equality/conclusion identity before the existing checked rule is emitted. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 27 ignored bridge tests, 374 kernel tests and the exact 14-case corpus pass. Among the 887 strict-VerifiedGood rows, V25 adds 14 certifications with zero certification regressions or rejection-set changes: 379 certify, 34 reject and 474 remain Unknown, versus V24's 365 / 34 / 488. Three other substitution-work rows advance to the independent wire-token ceiling. The full 892-row audit has 379 certified, 34 rejected and 479 Unknown, with 887 strict VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-24-background-ac-ancestry

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `d78937a2584e0db04f24ff7f38aefd621a1f9ce9` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261224-background-ac-ancestry/verus-verification.log`](../../docs/results/verus-release-20261224-background-ac-ancestry/verus-verification.log) — SHA-256 `97fa5d2d9964ea46e0e5787047991a243c9a9247c9876ff988f16615d5a0d5e2`
- **Source identity file:** [`docs/results/verus-release-20261224-background-ac-ancestry/source-identities.sha256`](../../docs/results/verus-release-20261224-background-ac-ancestry/source-identities.sha256) — SHA-256 `d16243d96c775265558fb41b0689c96b2c0c19c5e3a9c326f0f50abae82f2baa`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 6b05d7ed; all 28 ignored bridge tests, 375 kernel tests and the loaded-job bridge test passed separately
- **Qualification:** Adapter-only dirty-parent gate at d78937a2584e0db04f24ff7f38aefd621a1f9ce9 for compatibility-first exact problem-background AC ancestry. The exact checked sources were subsequently committed as 6b05d7edaab290f3af110f1593a4c38b1221316e. Direct and cited-parent replay remain first; only on failure can the adapter enumerate commutativity or associativity premises from the exact lowered problem input set. Selected omitted premises use their original IndexedInput position and existing checked Demodulation edges, unrelated synthetic background inputs are pruned, and any background-assisted DAG must retain every genuine source node in final root closure. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 38 bridge tests, 375 kernel tests and the exact 14-case corpus pass. Among the 887 strict-VerifiedGood rows, V26 adds 9 certifications with zero certification regressions or rejection-set changes: 388 certify, 34 reject and 465 remain Unknown, versus V25's 379 / 34 / 474. MVA011-1 remains Unknown because its background-assisted candidate leaves a genuine original input disconnected. The full 892-row audit has 388 certified, 34 rejected and 470 Unknown, with 887 strict VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-24-recorded-reflexive-demod

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `92b5e30860a074f9f68e710ba9fca58d7f75b73a` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261224-recorded-reflexive-demod/verus-verification.log`](../../docs/results/verus-release-20261224-recorded-reflexive-demod/verus-verification.log) — SHA-256 `447d48d5212b6964e4d343940a1b5504633d45ba41e5c5f5cfcbe0ced6dd3b53`
- **Source identity file:** [`docs/results/verus-release-20261224-recorded-reflexive-demod/source-identities.sha256`](../../docs/results/verus-release-20261224-recorded-reflexive-demod/source-identities.sha256) — SHA-256 `7f5b95f8d6b9cf701a6334ade2d62b5b66a506e7552ac252ea16aeb5242240ed`
- **Checked source paths:** 20
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 661b7b56; all 28 ignored bridge tests, 376 kernel tests and the loaded-job bridge test passed separately
- **Qualification:** Adapter-only dirty-parent gate at 92b5e30860a074f9f68e710ba9fca58d7f75b73a for exact producer-recorded reflexive demodulation ancestry. The exact checked sources were subsequently committed as 661b7b56f9f726e2b0af45af0c91d7b3fb654a00. A recorded rewrite whose instantiated conclusion is clause-identical is no longer discarded: it becomes an exact existing Demodulation edge with target, equality, conclusion, position, freshening and unifier unchanged, preserving the cited equality in final root ancestry. Ordinary reflexive equalities remain genuine nodes and are not pruned. No Verus rule or wire extension is introduced. The pinned core passes module counts 5 / 729 / 5 / 5, reproducible runtime/DAG regressions, and 76 verifier-negative plus 57 compiled-runtime mutations. All 38 bridge tests, 376 kernel tests and the exact 14-case corpus pass. Among the 887 strict-VerifiedGood rows, V27 adds one certification with zero regressions or rejection-set changes: 389 certify, 34 reject and 464 remain Unknown, versus V26's 388 / 34 / 465. CASC-30 UEQ GRP179-3 certifies with 283 checked nodes. The full 892-row audit has 389 certified, 34 rejected and 469 Unknown, with 887 strict VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-28-refreshed-cone-audit

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `a80eb3c3680d81ed4d19d79193999424a384f0d9` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261228-refreshed-cone-audit/verus-verification.log`](../../docs/results/verus-release-20261228-refreshed-cone-audit/verus-verification.log) — SHA-256 `58545fa940f50fdb07906cd73db97adeaa24aa3e160c7cca6b8d5a6a27a163ac`
- **Source identity file:** [`docs/results/verus-release-20261228-refreshed-cone-audit/source-identities.sha256`](../../docs/results/verus-release-20261228-refreshed-cone-audit/source-identities.sha256) — SHA-256 `833f92c46831bc4c65c0362c89b6b38b352c8c1a559df861b0be1bd85b16f24a`
- **Checked source paths:** 35
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent refresh gate; exact compatibility fix committed as 277131e5; all 29 ignored bridge tests, 386 kernel unit tests and the loaded-job bridge test passed separately
- **Qualification:** Refreshed dirty-parent gate at a80eb3c3680d81ed4d19d79193999424a384f0d9 for production backward-cone Wire-v1 request slicing, lazy premise inclusion, exact demodulation retention, AVATAR producer-order transport and the compatibility correction committed as 277131e59273e9f1cd344d76b4f15500beed8345. The correction freshens AVATAR marker-complement variables against local component VarIds before exact checked permutation/alpha/condensation transport. Host cone construction/remapping, premise selection, marker environments, freshening and TPTP lowering remain trusted; the runtime still receives a fully root-closed V1 DAG. The standalone n-ary, AC and cone modules are formal pilots, not production N-ary or Wire-v2 certification, and V2 dispatch remains fail-closed. The formal gate verifies 5 / 12 / 729 / 5 / 5 / 3 / 9 checks, reproduces the Wire-v1 runtime/DAG regressions, and rejects 76 verifier-negative plus 57 compiled-runtime mutations. All 39 bridge tests, 386 kernel unit tests and the exact 14-case corpus pass. Against V27's 389 certified / 34 rejected / 469 Unknown, the exact 892-row refreshed audit yields 425 certified / 0 rejected / 467 Unknown with no certification regression. All 389 V27 certifications survive, all 34 rejected rows certify, and V27 Unknown rows MVA011-1 and LCL518+1 certify. Strict status remains 887 VerifiedGood and 5 Unknown. Independent-runner reproduction was not run.

### pinned-verus-release-2026-12-28-sr-pivot-weakening

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `15215569185e048f06fd23074519f19f5f38f6cd` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20261228-sr-pivot-weakening/verus-verification.log`](../../docs/results/verus-release-20261228-sr-pivot-weakening/verus-verification.log) — SHA-256 `f249f3b7cdcbc686c1a1e4c9581cd4531aa8f6ec60983afd42b4c4a8e1b1d6b6`
- **Source identity file:** [`docs/results/verus-release-20261228-sr-pivot-weakening/source-identities.sha256`](../../docs/results/verus-release-20261228-sr-pivot-weakening/source-identities.sha256) — SHA-256 `a481939dc04b21d2ad25e819d7cd0423e63d946fe9ff7a46ad87767fb19098f3`
- **Checked source paths:** 35
- **Gate configuration:** Detected physical cores: 8; Verus and mutation workers: 8; RHEL 8 direct-Cargo fallback with Rust 1.100.1; GLIBC-compatible loader/linker wrapper for the pinned Verus executable; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Single complete dirty-parent gate; exact implementation/tests committed as 2120832ff5b449418bcb035965d5b01dcae60859; all 40 bridge tests, 387 kernel unit tests and the loaded-job bridge test passed
- **Qualification:** Adapter-only dirty-parent gate at 15215569185e048f06fd23074519f19f5f38f6cd for ancestry-preserving pivot weakening under subsumption_resolution labels. The exact implementation and tests were committed as 2120832ff5b449418bcb035965d5b01dcae60859. When an active clause subsumes the target only after the removed target pivot is complemented, the host adapter freshens that complement, emits an existing checked Weakening edge from the cited active parent, and replays the ordinary checked SR node with the cited target. Pivot selection, freshening and witness discovery remain trusted host logic; the checker independently replays both decoded-IR nodes. Both cited parents remain in final ancestry in sliced and no-prune modes. An unrelated disconnected proof node still fails the verified root-closure contract, and no Verus rule or wire extension is introduced. The formal gate verifies 5 / 12 / 729 / 5 / 5 / 3 / 9 checks, reproduces the Wire-v1 runtime/DAG regressions, rejects 76 verifier-negative plus 57 compiled-runtime mutations, and passes all 40 bridge tests plus the loaded-job/CLI bridges. The exact 892-row audit moves 425 certified / 0 rejected / 467 Unknown to 426 / 0 / 466: only CASC-J12 FEQ PUZ078+1 changes from Unknown to certified with 356 checked nodes, strict status remains 887 VerifiedGood and 5 Unknown, and there are no same-status detail changes, outer exits or audit timeouts. PUZ078+1 also certifies under no-prune with both c93300 and c469 retained. Wire-v2 remains fail-closed and contributes no certification. Independent-runner reproduction was not run.

### pinned-verus-release-2027-01-01-claim-ledger-baseline

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `d068759a330b06870ba837113ebdc9bdbb297541` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20270101-claim-ledger-baseline/verus-verification.log`](../../docs/results/verus-release-20270101-claim-ledger-baseline/verus-verification.log) — SHA-256 `dcf1e1242cf981d374b7a72c3c48878801836ca955def281fec3524ed892aa3e`
- **Source identity file:** [`docs/results/verus-release-20270101-claim-ledger-baseline/source-identities.sha256`](../../docs/results/verus-release-20270101-claim-ledger-baseline/source-identities.sha256) — SHA-256 `dc0da4912fef0b09641d791c75dc5c035999d6113e1e9bf55423d697c1c0e2e7`
- **Checked source paths:** 39
- **Gate configuration:** Detected physical cores: 2; Verus threads: 2; mutation workers: 2; available memory report 14464 MiB (recommended mutation workers: 2); NixOS WSL Nix dev shell (`nix develop .#verus`) with pinned Rust 1.100.1 and Verus 0.2026.12.06.d8ac11a; First-order core SMT rlimit: 60; slow closure-composition runtime mutation rlimit: 240; compile ceiling: 900 seconds; Clean committed source baseline d068759a330b06870ba837113ebdc9bdbb297541; cargo check, cargo clippy --all -- -D warnings, cargo fmt --all --check and cargo test --workspace passed before commit
- **Qualification:** Fresh complete pinned gate at committed source baseline d068759a330b06870ba837113ebdc9bdbb297541 for the assurance-metadata repair that added first-class ledger entries for the cone, n-ary and AC pilots, corrected supported-rules.json first_order_core_smt_rlimit_per_query from 30 to 60, and regenerated formal-evidence.md. Current verify.sh verifies nine modules in order with counts 5 / 12 / 17 / 729 / 5 / 5 / 3 / 9 / 3 (target_rigidity, n-ary, identity-hygiene, first-order core, superposition checker, variable superposition, cone, AC, AVATAR roll-up), passes reproducible verified runtime and DAG regressions, and rejects 76 verifier-negative plus 57 compiled-runtime mutations. The three pilot claims remain proved standalone with no production dispatch or protocol, resource, certificate-policy or acceptance change; the two newer pilots are checked by this gate but are not promoted as production claims. Host cone construction/remapping, parser/lowering, AVATAR marker erasure and production certification remain trusted/outside these theorems. The base gate passed before commit; independent-runner reproduction was not run.

### pinned-verus-release-2027-01-01-actual-ir-cone

- **Result:** passed (pinned_verus_gate)
- **Source commit:** `7c630b479e7f7e7a965ee3096e9ddd3f28d0200e` (the exact checked files are separately identity-bound)
- **Log:** [`docs/results/verus-release-20270101-actual-ir-cone/verus-verification.log`](../../docs/results/verus-release-20270101-actual-ir-cone/verus-verification.log) — SHA-256 `1d74ccc14f7e68570db6ec93b35b0aa0bf16f69e8306e78a4ba5a7bef3eef75b`
- **Source identity file:** [`docs/results/verus-release-20270101-actual-ir-cone/source-identities.sha256`](../../docs/results/verus-release-20270101-actual-ir-cone/source-identities.sha256) — SHA-256 `4e6124b0cb2fe533b857cb0a123919fdd5a39af1aef24ff23803ffe6837ee279`
- **Checked source paths:** 42
- **Gate configuration:** Detected physical cores: 2; Verus threads: 2; mutation workers: 2; available memory report: 14404 MiB; recommended mutation workers: 2; NixOS WSL Nix Verus shell (`nix develop .#verus`) with pinned Rust 1.100.1 and Verus 0.2026.12.06.d8ac11a; First-order core SMT rlimit: 60; closure-composition and subsumption literal-comparison runtime mutation SMT rlimit: 240; compile ceiling: 900 seconds; Committed source baseline 7c630b479e7f7e7a965ee3096e9ddd3f28d0200e; cargo check, cargo clippy --all -- -D warnings, cargo fmt --all --check and cargo test --workspace passed before its commit
- **Qualification:** Fresh complete pinned gate at source commit 7c630b479e7f7e7a965ee3096e9ddd3f28d0200e for the C1 actual decoded-IR root-cone implementation committed as e22ffba8213316ee95751940dbef1c3abc8798f0 plus the per-case SMT-budget fix for the subsumption literal-comparison runtime mutation. The run tree contained pending formal assurance metadata; the 42-file identity manifest binds the exact checked Rust, formal, support-manifest, mutation-inventory and script inputs present during verification. The nine modules verify in order at 5 / 12 / 17 / 737 / 5 / 5 / 3 / 9 / 3, the reproducible verified runtime and DAG regressions pass, and 77 verifier-negative plus 60 compiled-runtime mutations are rejected in one complete run. The C1 actual-IR theorem validates marked cone nodes, proves backward-closed root-cone soundness, and charges initialization, cursor traversal, parent edges and coverage to the shared work counter, capped by 1,048,576 nodes. Production acceptance still marks every received node and therefore retains the full-buffer closure policy. Host root selection, cone construction/slicing/remapping, parser/lowering, V1/TSTP syntax, binary process and original proof identity remain trusted and unchanged; the abstract cone pilot remains separate, and this gate does not promote C2 or establish end-to-end TPTP certification. The base gate passed before the tooling fix commit; independent-runner reproduction was not run.

## Exact corpus identities

### supported-dag-regressions-14

The 14-row strict/Verus bridge regression corpus: six hand-authored cases, four MRS-generated cases and four archived Prover9 proofs.

Manifest: [`formal/superposition-checker/fixtures/supported-dag-corpus.tsv`](../../formal/superposition-checker/fixtures/supported-dag-corpus.tsv) — SHA-256 `db4568ee13ac40051e223fa41f9fc1dba8a7e06749f74dc52cbcaf1e98518df4`; 14 rows.

Exact regression-corpus identity only. The corpus is not representative competition coverage, does not certify complete archived proofs, and does not prove original-input fidelity.

<details><summary>Exact member file hashes (25 files)</summary>

| Path | SHA-256 |
|---|---|
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_manifest = "fixtures/supported-dag-corpus.tsv"`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_entries = 14`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_hand_authored_cases = 6`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_mrs_generated_cases = 4`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_archived_positive_cases = 4`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_strict_and_verus_checked = true`
- Support-manifest assertion: `/limits/supported_dag_fixture_corpus_is_competition_archive = false`
| `formal/superposition-checker/fixtures/anonymous-leaf-problem.p` | `7f00cadea7bca2af4a1d2465b90b628c8a53ac8590f1ea08138d32a1bb9189d0` |
| `formal/superposition-checker/fixtures/anonymous-leaf-proof.p` | `efe80d13053742167c8bbd5fa8fcf07de2e0cad6d06b5cbe1eacd4f1361233e5` |
| `formal/superposition-checker/fixtures/equality-transitivity-problem.p` | `f8885040373280d965e02290054a48576cc573ff2025fc766ff522e2f31790bd` |
| `formal/superposition-checker/fixtures/equality-transitivity-proof.p` | `b6b5adc6e31deeff2900fb70d8716e303a9fb0913d7ba7398c981b8ad8527c2c` |
| `formal/superposition-checker/fixtures/first-order-resolution-problem.p` | `581d94d6082cbdba45fefb1a9e3b9c211372ebfb8aefb7d64d6fddd38ce80fb7` |
| `formal/superposition-checker/fixtures/first-order-resolution-proof.p` | `a8dc8c1550489433318a2d0b776b13d85028370c461bb1b2583ff9f99333df40` |
| `formal/superposition-checker/fixtures/generated-horn-chain-problem.p` | `5eb650b0f481f9c0860682db9821d0563dac375e92f5aaaadf9d789449b65891` |
| `formal/superposition-checker/fixtures/generated-horn-chain-proof.p` | `d171c444ab39bc30111de6d0c685e3ddd953fc95932ee4aac6d7f3549d7e9a6e` |
| `formal/superposition-checker/fixtures/multi-step-demodulation-problem.p` | `fe6ecceab8deb9c5115ce50754a521b5ba5a675d06d3c00627bff5e1121c920d` |
| `formal/superposition-checker/fixtures/multi-step-demodulation-proof.p` | `f8690b6152ee7b4b912ab29f5112195b3cec32816f475bf8e23b3e1247ad1877` |
| `formal/superposition-checker/fixtures/PUZ001-1-mrs-proof.p` | `afe3e9dba6481a4421840dd4479e1f652a8c746491ef4955664f79ecc6c5b8af` |
| `formal/superposition-checker/fixtures/PUZ001-1.p` | `ded0756eaa76228bdff450588f5ad553ee1eff8e14d611b5325e4004822e4aba` |
| `formal/superposition-checker/fixtures/PUZ001-1-Prover9-2026-6A.s` | `f7fbcbb08f6def7461d899c3ab948ec200ab1badabb5c1c9c0de8f1434720e66` |
| `formal/superposition-checker/fixtures/PUZ001-2-mrs-proof.p` | `267a6a00a494724b56b32e3d48a6376c8093cc2b44b150a3bccb93f9e51bfaac` |
| `formal/superposition-checker/fixtures/PUZ001-2.p` | `c127b474a1f6d5c6a0e9e9483b41c07a8e28be8af4c6c2a116d4e5dd3dc8135c` |
| `formal/superposition-checker/fixtures/PUZ001-2-Prover9-2026-6A.s` | `0e2be54a32dd0d627f9e2c40a8bdc0ece90df11c08327a773c77b0674d9ff8ed` |
| `formal/superposition-checker/fixtures/SYN052-1.p` | `0cd83dba30d871336b077d0605bf99b1ccd781535f7d060d3ca9f2ac1c764718` |
| `formal/superposition-checker/fixtures/SYN052-1-Prover9-2026-6A.s` | `4c808911c662fadcec3622ad9295d3857585d6ff840d507cd17ec693d4b75357` |
| `formal/superposition-checker/fixtures/SYN343-1-mrs-proof.p` | `dc9f141fdba542694e8e3ee8c2d51cc1e90af358c3aef7ce31240fd3e7ac6c2c` |
| `formal/superposition-checker/fixtures/SYN343-1.p` | `1a810c7b105d3722330ff49771ed3c01350c048b93b7c1c51b6403222101fcb8` |
| `formal/superposition-checker/fixtures/SYN343-1-Prover9-2026-6A.s` | `253f6d868e6de6d8041af685157b7e8c53ffa88fbe65decd8fd1b70aaf5c5f70` |
| `formal/superposition-checker/fixtures/superposition-refutation-problem.p` | `8d2fb87437665b2593033b628ce60f3312a7ab59db6eadff10e95eb14a0af7a8` |
| `formal/superposition-checker/fixtures/superposition-refutation-proof.p` | `7d831b542bdb60aba88c90af0ecc39cf31e6df8204f1645a9c2b0da68c4af65c` |
| `formal/superposition-checker/fixtures/unit-demodulation-problem.p` | `a9cfc4352da0a3b73304a1f0e16da4d72e919ccdab95f0a6f2860170f28909a6` |
| `formal/superposition-checker/fixtures/unit-demodulation-proof.p` | `48a60236bcb29470e9a1e64ab92996f5402fd2f917a11b5851c737b0d2f2e372` |

</details>

---

Generated summaries are deliberately evidence indexes only. Consult the [formal guarantee inventory](formal-guarantees.md) for user-visible policies and the [implementation roadmap](../research/formal-assurance-roadmap.md) for remaining work.
