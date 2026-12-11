# Verus superposition checker: development plan

## Active cross-project roadmap (2026-11-21)

Use the [actual guarantee inventory](../../docs/reference/formal-guarantees.md)
and [formal assurance implementation roadmap](../../docs/research/formal-assurance-roadmap.md)
for current F0–F8 status and acceptance gates. The older M0–M7 checkpoints
below are history, not a blanket current guarantee. The first new repair widens
the main carrier from `Set<u64>`/`u64` to `ISet<int>`/mathematical integers and
adds an infinite successor model regression. Full gate evidence belongs in the
dated audit. The following F1 slice now parameterizes the semantic/replay/DAG
core by arbitrary `D`, with opaque and integer-set carrier regressions and no
assumed countable-model transport. The narrower pilot modules remain a separate
alignment/retirement task. The current F3 implementation now has explicit
kind-19 literal permutation and kind-20 alpha/permutation DAG nodes; host witness
discovery and production TPTP lowering remain trusted. F2 input/closure fidelity,
FOF conservative extensions, AVATAR/SAT and finite-model assurance remain
distinct open work packages.

## Integration implementation update (2026-10-20)

The bounded **M5 interchange and MRS integration implementation now exists**.
[`INTERCHANGE.md`](INTERCHANGE.md) is the normative protocol/rollout guide.
The older milestone narrative below records the prototype's history; statements
that no interchange or caller exists are superseded by this update.

### 2026-11-20 literal-permutation and alpha-renaming semantics checkpoint

- **DONE (M2/M3 foundation):** add a bounded
  executable clause comparator driven by explicit forward and inverse literal
  index vectors. It checks every literal occurrence, preserves duplicate
  multiplicity, validates that the two vectors are inverses, and uses the
  caller-owned work counter for structure comparison and inverse validation.
- **DONE:** prove that a checked literal permutation preserves universal
  clause validity. Positive reordering, duplicate and out-of-range witnesses,
  mismatched clauses, zero work, and exact/one-short work cutoffs have runtime
  regressions; the 50-case compiled-runtime mutation gate rejects a mutant that
  removes the inverse-scan charge.
- **DONE (M1/M3 semantic composition):** compose the
  bijective variable-renaming validity theorem with the certified literal
  permutation theorem, so alpha-renaming followed by reordering preserves
  universal clause validity. Executable alpha-renaming discovery is still
  unimplemented.
- **Verification:** the pinned gate passes with 577 first-order-core checks,
  58 verifier-negative mutations, 50 compiled-runtime mutations, and
  `VERUS_MUTATION_WORKERS=4`.
- **Scope:** these are verified standalone primitives, not a new wire command or
  DAG acceptance path. Existing replay continues to require exact literal order;
  executable alpha-renaming discovery and trusted TPTP normalization remain
  open M3/M5 work.

### 2026-11-14 archived Prover9 positive-proof checkpoint

- **DONE (M4/M5/M7 corpus slice):** add the complete public TPTP solution
  `Prover9---2026-6A.UNS-CRf.s` for `SYN343-1` to the strict/Verus dual-check
  corpus. The 7-node archive artifact, source URL, raw-archive and normalized-
  fixture SHA-256 values, system version and problem-release metadata are pinned
  in `supported-rules.json`; trailing horizontal whitespace alone is removed
  from the vendored fixture. The per-case
  forged-root, wrong-parent, unsupported-rule and disconnected-input mutations
  apply unchanged.
- **DONE:** the archive expresses two input clauses and their `clausify` steps
  as restricted FOF formulas. The host bridge accepts only outer-universal
  disjunctions of ordinary literals for proof formulas, leaves problem input
  syntax CNF-only, requires strict source/name/formula plus compatible-role
  matching, and
  normalizes accepted leaves/clausify edges to the exact input-clause IR.
  The strict kernel independently checks the original FOF/CNF proof artifact.
- **Version note:** the archived proof header identifies TPTP v9.3.1; the
  checked-in `SYN343-1` problem is TPTP v10.0.0. The archive clauses are
  validated against that vendored input by the strict kernel. Do not describe
  these as byte-identical release artifacts.
- **Scope:** this is one public archived positive derivation, not a
  representative competition corpus, verified TPTP lowering, formal proof of
  the host normalizer, independent theorem review, or default certification.

### 2026-11-14 second archived Prover9 resolution-order checkpoint

- **DONE (M4/M5/M7 corpus slice):** add the 31-node public Prover9 2026-6A
  `PUZ001-1` TSTP solution from the TPTP v9.3.1 archive. Pin the source URL,
  raw archive SHA-256, whitespace-normalized fixture SHA-256, and vendored
  TPTP v10.0.0 problem SHA-256. Strict and Verus checks accept it with the
  existing forged-root, wrong-parent, unsupported-rule and disconnected-input
  mutations.
- **DONE:** bounded resolution-certificate discovery compares a producer's
  clause to the exact ordered resolvent modulo variable alpha-renaming and
  literal permutation, charging that comparison against the same search-fuel
  counter. The wire DAG retains the checker-produced order; the strict kernel
  independently checks the original TSTP conclusion. The adapter normalization
  remains trusted host code.
- **Scope:** two public Prover9 proofs are now in the corpus, but this remains a
  small fixture set, not representative competition coverage, verified TPTP
  lowering, independent theorem review, or default certification.

### 2026-11-14 archived Prover9 equality/paramodulation checkpoint

- **DONE (M4/M5/M7 corpus slice):** add the 42-node archived Prover9 2026-6A
  equality refutation for `PUZ001-2`. It includes TPTP `copy` equality-symmetry
  steps and `paramod` inferences, and is checked against the vendored v10.0.0
  problem through strict/Verus dual certification plus all per-case mutations.
- **DONE:** the host bridge limits `copy` to clause identity modulo bounded
  alpha/literal permutation or one checked equality-symmetry step with unchanged
  context; `paramod` selects a verified superposition replay and may orient its
  cited source equality in either direction. Superposition
  conclusion literal permutations are alpha-matched under the same bounded
  search fuel before the exact ordered IR conclusion is encoded. The strict
  kernel checks each unmodified archived step.
- **Scope:** three public Prover9 fixtures improve rule-shape coverage but remain
  one prover family, not a representative archive or competition campaign.
  TPTP lowering and these host normalizations remain trusted.

### 2026-11-14 anonymous leaves and SPASS archive screen

- **DONE (M4/M5/M7 bounded provenance slice):** an anonymous `file(...,unknown)`
  leaf is accepted only when its complete formula matches a role-compatible
  supplied premise under bounded leaf equivalence. Exact anonymous leaves now
  have a strict-positive and strict/Verus corpus case; the usual corpus
  mutations also apply. Source-path-only matching and one-way premise-instance
  matching are not enabled.
- **DONE (M5 negative archive screen):** retain the complete public SPASS 3.9
  `SYN343-1` artifact with source URL, raw archive hash, normalized fixture hash,
  and the v8.1.0 proof/v10.0.0 problem version distinction. The strict kernel
  rejects its anonymous leaves because the terms do not match a supplied clause
  under the supported equivalence.
- **FAIL-CLOSED:** under standard TPTP syntax, lowercase `u` and `v` are constant
  words, while the archived `con` steps require variable-like unification. No
  source-specific recasing or unchecked rule aliases were added; the archive is
  indexed as unsupported, not counted as an external positive proof. A bounded
  one-way premise-instance check would not repair that lexical/rule mismatch.
- **Scope:** no SPASS proof has been admitted, and no claim is made that the
  archived output is a valid TPTP derivation or that its variable convention has
  been independently established. The trusted adapter and TPTP lowering remain
  outside the Verus theorem.

### 2026-11-13 MRS-generated TPTP proof checkpoint

- **DONE (M4/M7 generated positive slice):** run MRS 0.3.0 on real TPTP v10.0.0
  problems and retain their complete CNF refutations: 28 nodes for `PUZ001-1`
  (Dreadbury Mansion, clause instantiation/resolution) and five nodes for
  `SYN343-1` (condensation/subsumption resolution), plus a 29-node `PUZ001-2`
  equality proof exercising superposition, equality resolution, demodulation
  and subsumption resolution. Its proof expands source equality symmetry
  explicitly before superposition. The vendored inputs and generated proofs are
  checked against their SHA-256 and node-count records. One `PUZ001-1`
  conclusion has a literal-order normalization to the exact ordered-resolvent
  contract; all three real-problem proofs avoid AVATAR and unsupported rules.
- **DONE:** retain a separate seven-node synthetic function-bearing Horn-chain
  proof to exercise variable/function unification across intermediate clauses.
  The corpus records origins for the six hand-authored, one synthetic-generated
  and three real-TPTP-generated cases.
- **DONE:** the formal bridge corpus requires strict-kernel and Verus
  certification, exact node counts, and the existing forged-root, wrong-parent,
  unsupported-rule and disconnected-input mutations for all four generated
  cases. Its six hand-authored proofs also include a hash-pinned two-equality
  demodulation chain and a mutation that removes its final rewrite.
- **Scope:** the real benchmark input is TPTP, but its proof was generated by
  MRS, not retrieved from an archived competition system. This does not close
  representative archived-positive-proof coverage, independent theorem review,
  formal replay of the c502 ancestry or broader threat-model work.

### 2026-11-13 supplied SWV406+1 MRS c502 context recovery checkpoint

- **DONE (M3/M5 provenance and local-adapter slice):** recover the supplied
  MRS 0.2.3 transcript at `/mnt/sdd/SWV406+1.stdout` (SHA-256
  `5a8ea239cc6ef13d630bdfdfaa319c48b10785fad58e0238178ce5675646e822`,
  657,464 lines, 169,922,819 bytes). The output header reports `Theorem`,
  `Refutation`, 171.746 seconds, and 21,130 MB peak memory.
- The TSTP proof annotations report a source path under
  `/DATA/ai/mrs/crates/mrs-bench/problems/casc-j13/FEQ/`; no campaign archive
  metadata was supplied, so this is not described as an official competition
  proof or result.
- **DONE:** retain a compact, verbatim nine-formula ancestor slice in
  `fixtures/SWV406+1-c502-proof-context.p`: `c24 -> c25 -> c26 -> c27`,
  `c36 -> c37 -> c38 -> c39`, then `c27,c39 -> c502`. Source line numbers and
  whole-transcript hash are recorded in the fixture and support manifest; the
  170 MB complete transcript is not copied into the repository.
- **DONE:** the formal bridge test parses that context and passes its actual
  `c27`/`c39`/`c502` clauses through `check_tptp_step`; a forged c502 conclusion
  remains rejected. This is a local-step replay, not certification of the
  ancestry edges: the adapter treats c27 and c39 as supplied clauses and does
  not formally replay the preceding FOF NNF, skolemisation or CNF steps.
- **Scope:** the complete transcript ends in an `avatar_sat_refutation` and
  includes AVATAR branch/split rules outside the current verified whitelist.
  The full SWV406+1 refutation is not certified, and the recovered context does
  not close the independent-review or representative archived-corpus gates.

### 2026-11-13 auto-detected Verus parallelism checkpoint

- **DONE (M0/M7 execution reproducibility slice):** `verify.sh` auto-detects
  available CPU parallelism for each proof module, compiled-runtime check, and
  concurrent verifier-negative mutation pool. `VERUS_THREADS` and
  `VERUS_MUTATION_WORKERS` are validated positive-integer overrides; the
  machine-readable support manifest records the policies. This 2×4-core host
  detected eight available threads during this run.
- **Scope:** this controls verification parallelism only. It does not alter SMT
  limits, proof semantics, or the statement that cumulative checker work units
  are not an instruction-count model.

### 2026-11-13 independent-runner runtime reproducibility gate

- **IMPLEMENTED, awaiting CI evidence (M7):** `.github/workflows/ci.yml` builds
  the pinned verified runtime and its evidence sidecar on two independent
  GitHub-hosted Ubuntu 24.04 runners, then requires byte-for-byte equality.
- **Scope:** this tests independent hosts under the same OS image, Verus release
  and Rust toolchain. It does not establish cross-distribution or reproducible
  Verus-release builds; the manifest's `cross_host_artifact_reproducibility_checked`
  remains false until the new CI comparison has passed.

### 2026-12-11 duplicate-ID trigger A/B checkpoint

- **REJECTED:** the proof-only trigger
  `#![trigger dag.nodes[j].id]` on the inner duplicate-ID invariant reduced the
  focused `check_dag_structure_with_work` root from 44.0–44.8 s to 26.7–27.6 s
  on the pinned NixOS verifier, and made that focused root pass at Verus's
  default rlimit after the unchanged root exhausted it. Explicit triggers on
  the final pairwise uniqueness quantifier added no benefit.
- **Gate regression:** the strict 727-item file still passed at rlimit 60, but
  the trigger was about 6% slower over two whole-file runs. More decisively, the
  `first_order_core_resets_work_at_dag_first_order_resolution` runtime mutant
  compiled twice at rlimit 60 without the trigger (62.8/73.2 s), then exhausted
  the outer duplicate-ID loop twice with the trigger (129.7/129.8 s; 726/727
  verified).
- **Structural fix:** after rejecting the trigger, carrying pairwise node-ID
  uniqueness for the checked prefix in the outer loop invariant made the strict
  727-item source pass at rlimit 60 and the exact first-order-resolution work-reset
  mutant compile and reject at runtime in three consecutive runs (94.1–98.8 s),
  without changing executable code, work charges, limits, scheduling or the
  mutation manifest.
- **Methodology:** `--verify-root --verify-function` is only an advisory screen
  for this quantified proof; its 39% focused improvement was a false positive
  for the whole-file mutation context. The exact affected mutation at rlimit 60
  is required before accepting a proof-structure performance change. The
  trigger was reverted. Ubuntu CI remains the cross-host release confirmation.
  Full commands, results and scope are recorded in
  `docs/reports/audits/verus-duplicate-id-trigger-ab-2026-12-11.md`.

### 2026-11-13 RHEL 8 Verus compatibility note

- **DONE (local M0 verification environment):** this session ran on RHEL 8.10
  with glibc 2.28 and no Nix/direnv executable; the pinned Verus ELF requires
  newer glibc. `install-verus.sh` downloaded and checksum-verified the pinned
  release archive and installed Rust 1.99.1 under a separate `RUSTUP_HOME`.
- **Workaround used:** an ephemeral copy under `/tmp/opencode` used the
  Ubuntu 24.04 `libc6_2.39-0ubuntu8.12` and
  `libstdc++6_14.2.0-4ubuntu2~24.04.1` packages, extracted without installing
  them system-wide. A local `patchelf` 0.18 build changed PT_INTERP/RPATH only
  in that Verus copy. Its `rust_verify` wrapper supplied the private library
  path, and a temporary host-tool shim cleared that path before invoking RHEL's
  linker. The pinned Rust toolchain, downloaded Verus tree and repository
  sources were not modified.
- **Evidence limit:** the full verifier/runtime/bridge/mutation gate passed at
  the pinned Verus version/toolchain, with auto-detected eight-way Z3 mutation
  parallelism observed across CPU IDs 0–7. The checksum-verified original Verus
  executable hash was `1208c995c8e5244577693eba311d34bc2050c4acf984e10c4c7baf2003abff14`;
  the interpreter-adjusted temporary copy's hash was
  `3572987b8129a65bbc10f718905667d7e5703941b3863fae0d90543f8e9d6c65`. The
  latter is not the official release hash. This is a one-off compatibility run,
  not a RHEL 8 support or release-binary reproducibility claim. Use
  `nix develop .#verus` or the Ubuntu 24.04 CI job for the standard gate.

### 2026-11-13 per-call support-manifest evidence checkpoint

- **DONE (M7 evidence slice):** every successful runtime bridge report now
  contains the machine-readable supported-rules/limits manifest, its exact
  source SHA-256, and the build-evidence sidecar SHA-256.
- **DONE:** the report loader requires a bounded sidecar whose artifact hash
  matches the exact executable snapshot. Missing, malformed, mismatched, or
  inconsistent manifest evidence returns `Unknown`; formal CI creates the same
  sidecar for its temporary verified runtime.
- **DONE:** a positive-response peer without a sidecar is rejected before the
  process can certify, directly testing the missing-evidence fail-closed path.
- **DONE:** ProoVer's opt-in CLI and the `verus_shadow` example emit the report
  as one-line JSON. The manifest and sidecar remain trusted build metadata, not
  additional Verus theorem premises or proof of TPTP lowering.

### 2026-11-13 archived THF proof fail-closed checkpoint

- **DONE (M5/M7 negative archive slice):** preserve the full public Leo-III
  `SWV406+1` THF TSTP solution with a source URL and normalized fixture SHA-256
  in `fixtures/archived-unsupported-proofs.tsv`.
- **DONE:** the normal integration test parses all 113 formulae, verifies the
  27 type declarations and source hash, then requires `check_tptp_dag` to return
  `Unknown` at the unsupported-type guard before invoking the checker.
- **Scope:** this is a full archived negative regression, not supported-proof
  coverage or certification of the archived proof. Formal replay of the recovered
  MRS c502 ancestry/full proof, a representative positive archive corpus, and
  independent theorem review remain open.

### 2026-11-13 supported DAG corpus adversarial-mutation checkpoint

- **DONE (M4/M7 corpus gate):** the indexed four-case CNF smoke corpus still
  requires both strict and Verus certification with exact node counts.
- **DONE:** each case now also mutates the first cited parent to a different
  existing input, replaces its first inference with an unsupported rule, and
  adds a valid, disconnected input node to both the problem and proof. None of
  these mutations may produce a certified result through the dual-check API;
  the existing forged-nonempty-root mutation remains required.
- **DONE:** the machine-readable support manifest records all four per-case
  negative mutation classes.
- **Scope:** this strengthens structural mutation coverage of the four-case
  hand-authored smoke corpus only. The wider corpus is not representative, and
  the broader threat-model audit remains open.

### 2026-11-11 pinned runtime-artifact evidence checkpoint

- **DONE (M0/M7 release-gate slice):** `verify.sh` and `build-runtime.sh` now
  reject a Verus executable whose reported release or effective Rust toolchain
  differs from the selected manifest (the checked-in `verus-toolchain.json` by
  default, or `VERUS_TOOLCHAIN_FILE` when overridden).
- **DONE:** runtime compilation uses the same explicit SMT `--rlimit 60` as the
  first-order-core verification gate. Its sidecar records the Verus executable
  hash/version, effective Rust toolchain, compiled artifact/source hashes,
  source commit/dirty state, and exact build flags.
- **DONE:** evidence now separates the Verus-checked wire-v1 decoder and
  tokenizer from the remaining host trust boundary. The prior sidecar incorrectly
  listed the verified wire decoder as unverified.
- **DONE:** tooling unit tests cover version/toolchain mismatch rejection and
  ensure the evidence boundary keeps wire decoding on the verified side.
- **Scope:** this improves pinned-build provenance and claim accuracy only. It
  does not verify TPTP parsing/lowering or establish cross-host bit reproducibility.

### 2026-11-11 TPTP 10 type-role fail-closed regression checkpoint

- **DONE (M5 adapter guard):** the compiled-checker bridge integration suite now
  tests all five parser-recognized type declaration roles: `type`,
  `type-datatype`, `type-codatatype`, `type-datatype_constructor`, and
  `type-codatatype_constructor`.
- **DONE:** each role is injected independently into both the problem and proof
  snapshots. The dual-check API must return an `Unknown` formal report and may
  not return `Certified`; all ten cases run in formal CI against the pinned
  artifact.
- **Scope:** this exercises the host adapter's fail-closed role check. It does
  not add typed TPTP support or verify parsing/type-declaration lowering.

### 2026-11-11 supported DAG fixture-corpus checkpoint

- **DONE (M7 corpus-gate slice):** `fixtures/supported-dag-corpus.tsv` indexes
  four complete TPTP problem/proof pairs covering superposition, first-order
  resolution, unit demodulation, and equality transitivity.
- **DONE:** formal CI parses every indexed artifact, requires both the strict
  kernel and Verus DAG checker to certify it, and checks its exact node count.
  A per-case mutation replaces the empty-clause root with a nonempty conclusion
  and must fail closed in both paths. `supported-rules.json` records the corpus
  inventory and explicitly marks it as a non-competition fixture corpus.
- **Scope:** this is a small hand-authored smoke corpus, not an archived or
  representative TPTP competition corpus; broader corpus and threat-model work
  remains open.

### 2026-10-21 cumulative accounting and adversarial hygiene checkpoint

- **DONE:** unified DAG exact-resolution node accounting with resolution and
  superposition by charging cited parent and conclusion structures before
  passing the remaining share to the step checker.
- **DONE:** propagated net remaining work in `check_superposition_and_replay`
  to `check_superposition_certificate` and the bounded variable collection and
  freshening replay phases, preventing traversals from evading the caller's net limit.
- **DONE:** extended the adversarial unifier and hygiene corpus to cover
  repeated-variable pattern conflicts and matches, variable-to-variable
  mappings, target variables below function symbols with simultaneous bindings,
  pre-existing variable ID collisions across parents, out-of-range literal and
  equality indices, negative source equalities, non-equality literals, and
  variable-LHS rewrite rejection.
- **DONE:** enabled `executable_unifier_certificate_examples` in `run_examples()`
  so the adversarial suite is verified at proof time and executed in runtime regressions.

### 2026-10-29 multi-parent Horn chains and symmetric equality checkpoint

- **DONE:** proved and dispatched `exact_resolution_symmetric_sound` and `standardized_first_order_resolution_symmetric_sound` in `first_order_core.rs`: exact and first-order binary resolution with symmetric equality pivots ($s = t$ resolving with $t \neq s$) preserves universal clause validity without requiring explicit antecedent symmetry conversions. Runtime regressions cover accepted exact/first-order pivots and a forged first-order pivot.
- **DONE:** implemented `find_resolution_chain` in `mrs-proof-kernel::verus`: bounded forward chain discovery with a shared comparison-work budget, searching across multiple parents for multi-step resolution derivations (via exact pivot resolution or first-order binary resolution with unifier) reaching the goal clause, and elaborating only the final derivation's ancestors into topologically ordered intermediate `Kind::Resolution` and `Kind::FirstOrderResolution` DAG nodes.
- **DONE:** expanded proof DAG inference routing in `mrs-proof-kernel::verus` to recognize `horn`, `consequence`, and `contrapositive` rule annotations for binary (2-parent direct resolution) and bounded multi-parent (>2-parent resolution-chain) inferences. A cited parent not used by the chain remains a disconnected proof node and is rejected by the whole-DAG root-closure check; unused source nodes are not pruned.
- **DONE:** implemented `equality_factoring_with_symmetry` in `mrs-proof-kernel::verus`: discovers symmetric orientations in equality factoring by commuting the second, first, or both equality literals via verified intermediate `Kind::Symmetry` steps when direct left-left unification does not immediately match.
- **DONE:** expanded 1-parent formula equivalence and simplification aliases in `mrs-proof-kernel::verus` to recognize `double_negation`, `remove_double_negation`, `simplification`, `fof_simplification`, and `flattening`.
- **DONE:** generalized `verify_horn` in `mrs-proof-kernel::lib` to support clausal implications and intermediate derived implication rules during forward chaining.
- **DONE:** unit tests in `resolution_chain_tests` and integration tests in `verus_bridge.rs` certify refutations with multi-parent Horn forward chains (including alpha-renamed variables), multi-parent consequence resolution chains, contrapositive inferences, exact and first-order resolution with symmetric equality pivots, and commuted equality factoring through the formal dual-check gate; forged pivots/conclusions fail closed.
- **Scope:** expands multi-parent resolution forward chaining, Horn clause inference, contrapositive deduction, and symmetric equality resolution/factoring under M6.

### 2026-10-30 target-parent freshening mutation checkpoint

- **DONE:** added a positive disjoint-parent-freshening control and a matching superposition certificate whose target freshening reuses a source-fresh variable ID; the checker accepts the control and rejects the collision.
- **DONE:** added a compiled-runtime mutation that omits source-fresh variable images from the target avoid sets in both certificate validation and replay. The mutant must still pass Verus `--no-cheating` verification, then fail at the collision-specific runtime assertion.
- **DONE:** the mutation gate now enforces its expected inventory of 58 verifier-negative and six compiled-runtime mutations, so deleting a gate cannot silently reduce coverage.
- **Scope:** this tests the standardized-apart representation policy, not a premise of the universal-validity soundness theorem. End-to-end cumulative work accounting remains open.

### 2026-10-31 bounded superposition work-meter checkpoint

- **DONE:** `collect_clause_variables_bounded_with_work` meters recursive collection, coverage checking, and variable-membership scans on the caller's counter. `freshen_clause_apart_with_work` carries that counter through domain uniqueness, binding lookups/copies, avoid scans, injectivity checks and freshened-clause materialization.
- **DONE:** one local counter now spans the standalone superposition check's outer structural charge, certificate preflight and replay. It includes both parents' variable collection, freshening validation, avoid-set construction and freshened-clause materialization, plus preflight unifier domain validation, substitution application and term comparison.
- **DONE:** exact boundary regressions cover 4-unit/3-unit validation, sequential checks sharing 7 units, 21-unit collection/freshening/materialization success versus rejection at 20, and unifier success at 11 versus failure at 10. Compiled mutations removing collection-literal, materialization and term-comparison charges must fail those cutoff tests.
- **DONE:** the superposition preflight meter now includes duplicate-domain validation, term substitution application and the final term-node comparison for the supplied unifier.
- **DONE:** the same preflight counter charges path-sequence equality, selected-atom structure/path traversal and the repeated term-application/comparison checks. Exact 4/3 path-sequence and 5/4 selected-term cutoffs have compiled charge-removal mutants.
- **DONE:** the replay-local counter now continues through substitution materialization for both freshened parents. A shared 12-unit success / 11-unit rejection regression and a compiled mutation that bypasses parent substitution metering guard the boundary.
- **DONE:** replay output work now shares that replay-local counter through target replacement, resolvent construction and exact comparison. Structure charges are tested at 23 units versus rejection at 22, with a compiled charge-removal mutant for each phase.
- **DONE:** a cutoff computed as exactly the outer structural plus standalone preflight work rejects at replay entry; a compiled mutant resetting the meter at that boundary must fail.
- **DONE:** the DAG superposition-step wrapper and `validate_dag_node_with_work` carry per-node parent-order/node-clause charges, certificate structure and three cited-clause comparisons into the same local preflight/replay meter. The exact composed cutoff and a compiled mutant isolating replay's counter guard this handoff.
- **DONE:** first-order binary-resolution replay now uses one local meter for certificate structure, both parents' collection/freshening/substitution, unifier domain checks, pivot atom comparison, resolvent construction and exact conclusion comparison. The pivot atom comparator has a 4/3 cutoff and compiled charge-removal mutant.
- **DONE:** the first-order-resolution DAG wrapper carries per-node structure, cited-parent comparisons and local replay work on one meter; a computed composed cutoff and compiled reset mutant cover that handoff.
- **DONE:** equality-resolution replay now shares work across unifier checks, substitution, pivot deletion and conclusion comparison. Its clause-deletion phase has a 4/3 exact cutoff with a compiled charge-removal mutant; the equality-resolution DAG path carries its per-node checks into replay.
- **DONE:** clause factoring replay now meters certificate structure, domain uniqueness, substitution, pivot-atom comparison, deletion and exact conclusion comparison. Its DAG path shares parent checks through replay and passes an exact composed-cutoff/reset-mutant test.
- **DONE:** equality factoring replay shares work across domain validation, selected-term applications/comparison, whole-clause substitution, resolvent construction and exact conclusion comparison. Its selected left-term check has a 5-unit/4-unit cutoff and compiled charge-removal mutant; its DAG path shares parent checks through replay with an exact composed-cutoff/reset-mutant test.
- **DONE:** subsumption-resolution replay shares work across collection, active-parent freshening, unifier application, pivot and mapped-literal comparisons, deletion and exact conclusion comparison. Literal comparison has a 3-unit/2-unit cutoff and compiled charge-removal mutant; its DAG path shares cited-parent checks with replay under an exact composed cutoff/reset mutant.
- **DONE:** weakening replay meters each inclusion-literal match, and its DAG path shares per-node charges through parent/conclusion comparison and replay. A composed exact cutoff plus DAG counter-reset mutation checks the boundary.
- **DONE:** instantiation and condensation replay use one meter for substitution/inclusion work and exact conclusion checks; both DAG wrappers carry parent comparisons into replay and have exact composed cutoffs with counter-reset mutants.
- **DONE:** demodulation replay meters path equality, target/equality collection and freshening, unifier application, selected-term matching, replacement and conclusion comparison. Its DAG parent checks share the replay counter and use an exact composed cutoff/reset mutant.
- **DONE:** nullary and exact-atom resolution replay share a meter through clause charging, resolvent construction and conclusion comparison; their DAG wrappers carry parent/node work into replay with separate exact-cutoff/reset mutants.
- **DONE:** reflexivity replay meters its term-equality comparison and carries the node counter through the DAG wrapper; a fixed 5-unit/4-unit local cutoff and compiled reset mutant check the boundary.
- **DONE:** transitivity shares work across changed-literal matching, candidate orientation checks and nested equality-term comparisons. Its 12-unit/11-unit local cutoff and exact composed DAG cutoff pass compiled comparison-charge and counter-reset mutations.
- **DONE:** symmetry carries one meter through candidate orientation, unchanged-literal matching and its DAG parent/node checks. A 3-unit/2-unit local cutoff, independently measured per-node cutoff and compiled charge-removal/counter-reset mutants pass.
- **DONE:** excluded middle meters polarity and atom equality and shares the node counter through its DAG wrapper. Its 3-unit/2-unit comparison cutoff and independently computed per-node cutoff reject compiled charge-removal and counter-reset mutants.
- **DONE:** congruence meters recursive unary/binary orientation checks, unchanged siblings, clause candidate scanning and its DAG handoff. Its 5-unit/4-unit local cutoff and exact composed DAG cutoff pass compiled charge-removal and reset mutations.
- **DONE:** tautology meters reflexive-equality and complementary-literal scans, including the structural preflight. Its 4-unit/3-unit local cutoff and exact composed DAG cutoff pass compiled charge-removal and counter-reset mutations.
- **Scope:** `certify_dag` now threads one work counter across shape preflight, root closure and all node validations. At this checkpoint, exact work-unit completeness remained under audit; the 2026-11-07 completion checkpoint below supersedes that status.

### 2026-11-06 DAG structural certificate-comparison checkpoint

- **DONE:** DAG shape preflight now routes each exact comparison between a
  certificate clause and its cited parent or node conclusion through the shared
  work counter. The comparison charges both complete clause structures on every
  call; this covers superposition, first-order resolution, equality resolution,
  factoring, subsumption resolution, weakening, demodulation, instantiation and
  condensation certificates. Existing repeated input-leaf comparisons continue
  to charge both operands.
- **DONE:** the superposition structural-preflight fixture accepts at its exact
  128-unit ceiling and rejects at 127. A compiled mutation bypassing the source
  parent comparison charge must fail this boundary regression.
- **Scope:** closes the cited-clause comparison undercount in structural
  preflight only. Nested helper and derived-replay accounting remained under audit at this checkpoint; the completion checkpoint below supersedes that status.

### 2026-11-07 transitivity fallback-scan checkpoint

- **DONE:** the unchanged-clause transitivity fallback now charges each candidate
  literal scan before checking whether it can be an equality pivot. This covers
  the path that previously skipped work on non-equality literals.
- **DONE:** a one-literal negative-equality fixture accepts the exact scan budget
  of 8 work units and exhausts at 7; a compiled mutation removing the scan charge
  must fail this regression.
- **Scope:** closes this nested replay scan undercount. The global exact-work audit
  is recorded in the completion checkpoint below.

### 2026-11-07 Verus gate resource and parallelism checkpoint

- **DONE:** the first-order core and its reproducible/runtime mutation builds now
  use Verus SMT `--rlimit 60`. The default limit of 10 reproducibly exhausted
  resources in the structural-preflight loop; the same source verifies at 60.
  The verification log and support manifest record the setting. This raises only
  the solver resource allowance; it does not change the checked specification.
- **DONE:** verifier-negative and compiled-runtime mutations share the configurable
  `VERUS_MUTATION_WORKERS` Rayon pool, with one Verus solver thread per job. Runtime
  mutations also have unique temporary source/binary names, enforced by a unit test.
  The four-worker run passed all 58 verifier-negative and 49 compiled-runtime cases.
- **Scope:** reduces serial mutation-gate time and prevents solver-limit false
  positives; the completed work-accounting scope is stated below.

### 2026-11-07 cumulative replay work audit completion

- **DONE (M2–M4 checker boundary):** audited the executable paths from
  `certify_dag_with_work` and `check_superposition_and_replay_with_work` through
  nested replay helpers. One caller-owned counter covers DAG structural
  preflight, root closure, topological node validation, local rule replay and
  derived DAG nodes. No `_with_work` helper resets it.
- **DONE:** every data-dependent recursive traversal/materialization, collection
  scan, graph edge/node pass and repeated exact comparison is charged in the
  checker-defined work-unit model. Repeated certificate comparisons charge both
  full operands; input-leaf candidate scans do likewise. The 128/127 structural,
  8/7 transitivity fallback, local rule cutoffs, composed DAG cutoffs and compiled
  charge-removal/counter-reset mutations exercise these boundaries.
- **Scope:** `dag_exact_cumulative_replay_work=true` covers this bounded IR checker
  in its defined work units. It is not a machine-instruction cost model and does
  not include the trusted TPTP lowering/process bridge or establish completeness.

### 2026-11-07 formal source verification-coverage checkpoint

- **DONE:** the source audit recursively enumerates `.rs` files under
  `formal/superposition-checker`, retains the escape-hatch scan, and requires a
  strict `--no-cheating` `verify.sh` invocation for every discovered source.
- **DONE:** a unit test adds a nested unverified file, requires audit failure, then
  passes after the matching strict verification command is added.
- **Scope:** closes the formal-directory ignored-module gap; workspace Rust modules
  and intentionally unverified MRS adapter code remain outside the Verus source
  coverage claim.

### 2026-11-07 TPTP proof-snapshot consistency checkpoint

- **DONE (M5 host-side guard):** the owned proof snapshot now checks that AST
  serialization and reparsing preserve every formula's count, name, role and
  canonical text, including inference annotations. It also rejects any residual
  or newly introduced include directives. The problem snapshot uses the same
  shared formula-preservation check.
- **DONE:** a unit regression confirms that changing an inference parent while
  preserving formula name/role is rejected, as is dropping a formula; an
  unchanged proof snapshot round-trips successfully.
- **Scope:** this narrows one lossy-snapshot risk in the trusted host bridge. It
  does not verify TPTP parsing, source-byte-to-AST lowering, include resolution,
  certificate discovery or process orchestration.

### 2026-11-07 TPTP unsupported-type fail-closed checkpoint

- **DONE (M5 host-side guard):** the Verus DAG adapter rejects any proof containing
  a TPTP `type`-role formula before the shared strict-kernel DAG builder can skip
  it as metadata. This keeps the adapter's documented CNF-only subset fail-closed.
- **DONE:** a direct `dag_request` regression supplies a valid CNF refutation plus
  a TFF type declaration and requires an unsupported result instead of an IR DAG
  that silently omits the declaration.
- **Scope:** this guard does not verify the parser or lowering; typed inputs remain
  unsupported and the TPTP bridge remains trusted.

### 2026-10-27 multi-literal clause equality transitivity and zero-parent inference checkpoint

- **DONE:** proved `clause_transitivity_sound` in `first_order_core.rs`: from any universally valid parent
  clause $C$ with a positive equality literal $s_1 = s_2$ at index $k$ and universally valid unit positive equality
  parent $t_1 = t_2$, replacing $s_1 = s_2$ with any transitive equality consequence $u_1 = u_2$ matching
  `valid_transitivity_step(s1, s2, t1, t2, u1, u2)` while preserving all other literals derives a universally valid
  conclusion clause.
- **DONE:** implemented `check_clause_transitivity_exec` and updated `check_transitivity_and_replay` and
  `check_dag_structure` to support multi-literal clauses when either parent is a unit equality (or both).
- **DONE:** added multi-literal clause transitivity examples and forged regression cases in `executable_transitivity_examples`.
- **DONE:** extended the verifier-negative mutation gate to cover clause transitivity orientation and DAG replay dispatch.
- **DONE:** updated `mrs-proof-kernel::verus` and `mrs-proof-kernel::lib` to recognize and certify
  multi-literal clause transitivity, multi-parent transitivity chains via intermediate DAG step elaboration,
  and zero-parent reflexivity, excluded middle, and tautology inferences.
- **DONE:** verified by integration tests in `verus_bridge.rs` certifying refutations with multi-literal transitivity,
  multi-parent transitivity chains, and zero-parent tautological inferences through the formal dual-check gate.
- **Scope:** generalizes equality transitivity to multi-literal clauses, supports multi-parent transitivity chains, and completes zero-parent tautology inference handling under M6.

### 2026-10-27 multi-literal clause equality congruence and multi-parent consequence checkpoint

- **DONE:** proved `clause_congruence_sound` in `first_order_core.rs`: from any universally valid parent
  clause $C$, replacing a positive equality literal $s = t$ at index $k$ with a congruent equality
  $C[s] = C[t]$ (or $C[t] = C[s]$) through any nonempty single-hole term context while preserving all other
  literals derives a universally valid conclusion clause.
- **DONE:** implemented `check_clause_congruence_exec` and updated `check_congruence_and_replay` and
  `check_dag_structure` to support multi-literal clauses in addition to unit equality clauses.
- **DONE:** added multi-literal clause congruence examples and forged regression cases in `executable_congruence_examples`.
- **DONE:** extended the verifier-negative mutation gate to cover equality congruence orientation and DAG replay dispatch.
- **DONE:** updated `mrs-proof-kernel::verus` and `mrs-proof-kernel::lib` to recognize and certify
  multi-literal clause congruence, added pairwise resolution discovery for multi-parent consequence steps,
  multi-inequality reduction in equality resolution via intermediate DAG steps, and cnf_transformation via instantiation.
- **DONE:** verified by integration tests in `verus_bridge.rs` certifying refutations with multi-literal congruence,
  multi-parent consequence, and cnf_transformation through the formal dual-check gate.
- **Scope:** generalizes equality congruence to arbitrary multi-literal clauses and supports multi-parent consequence resolution, multi-inequality reduction, and cnf_transformation aliases under M6.

### 2026-10-26 multi-literal clause equality symmetry checkpoint

- **DONE:** proved `clause_symmetry_sound` in `first_order_core.rs`: from any universally valid parent
  clause $C$, commuting an equality literal $s = t$ (or $s \neq t$) at index $k$ to $t = s$ (or $t \neq s$)
  while preserving all other literals derives a universally valid conclusion clause.
- **DONE:** implemented `check_clause_symmetry_exec` and updated `check_symmetry_and_replay` and
  `check_dag_structure` to support multi-literal clauses in addition to unit equality clauses.
- **DONE:** added multi-literal clause symmetry examples and forged regression cases in `executable_symmetry_examples`.
- **DONE:** added verifier-negative mutations covering equality symmetry orientation and DAG replay dispatch.
- **DONE:** updated `mrs-proof-kernel::verus` and `mrs-proof-kernel::lib` to recognize and certify
  multi-literal clause symmetry, verified by integration tests in `verus_bridge.rs` through the formal dual-check gate.
- **Scope:** generalizes equality symmetry to arbitrary multi-literal clauses under M6.

### 2026-10-26 equality normalization reduction and resolution alias checkpoint

- **DONE:** implemented negative reflexive equality elimination chain reduction in `mrs-proof-kernel::verus`:
  `reduce_via_equality_resolution` resolves negative reflexive equalities ($s \neq s$) appearing after
  ground term demodulation chains into verified `Kind::EqualityResolution` DAG steps.
- **DONE:** expanded equality normalization in `find_demod_chain` and proof DAG construction to support
  normalization to the empty clause `$false` and clauses of reduced length, creating topologically sound
  chains combining intermediate demodulations and equality resolutions.
- **DONE:** expanded resolution and instantiation rule aliases in `mrs-proof-kernel::verus` to recognize
  `ex_falso`, `modus_ponens`, `instantiate_mp`, and `rewrite`.
- **DONE:** unit tests in `demod_chain_tests` and integration tests in `verus_bridge.rs` certify refutations
  with equality normalization reducing to empty clause and ex_falso / disjunctive syllogism resolution
  aliases through the formal dual-check gate.
- **Scope:** completes the equality normalization reduction slice of M6.

### 2026-10-25 multi-step and multi-parent demodulation checkpoint

- **DONE:** implemented multi-step and multi-parent demodulation and equality normalization
  chain discovery in `mrs-proof-kernel::verus`: `find_demod_rewrites` and `find_demod_chain`
  search shortest rewrite chains across multiple equality parents and multiple subterm positions,
  elaborating them into topologically sound chains of verified `Kind::Demodulation` intermediate nodes.
- **DONE:** resolved process descriptor release in `snapshot_artifact` ensuring immediate closure
  of write handles before permission setup and process execution.
- **DONE:** integration tests in `verus_bridge.rs` certify multi-step demodulation rewriting
  multiple subterm positions, multi-parent demodulation with 3 parents, and multi-parent equality normalization
  through the opt-in dual-check gate.
- **Scope:** completes the multi-step and multi-parent demodulation chain slice of M6.

### 2026-10-25 clause tautology checkpoint

- **DONE:** clause tautology is proved sound in `clause_tautology_sound`:
  any first-order clause containing a reflexive equality literal $s = s$ or a complementary
  pair of literals $A$ and $\neg A$ is universally valid in every interpretation.
- **DONE:** implemented `check_clause_tautology_exec` and `check_tautology_and_replay`
  with bounded syntax charging, reflexive equality detection, and complementary polarity / atom agreement.
- **DONE:** integrated clause tautology into the proof DAG via `ProofNodeKind::Tautology`
  and `check_dag_tautology_step`.
- **DONE:** wire v1 tag 18 and command 17 decoded and dispatched.
- **DONE:** added tautology and clause_tautology in `mrs-proof-kernel::lib` and `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying refutation DAGs through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_tautology_examples` and `executable_tautology_dag_examples`
  verify positive refutations (including unit reflexive equality, multi-literal reflexive equality,
  binary complementary literals, multi-literal complementary literals) and fail-closed behavior for
  non-tautology clauses, same-polarity literals, and zero budget.
- **DONE:** 2 verifier-negative mutations covering clause validation
  and DAG replay dispatch.
- **DONE:** expanded instantiation rule aliases in `mrs-proof-kernel::verus` covering
  `assume`, `duplicate`, and `alpha`.

### 2026-10-24 nested equality congruence checkpoint

- **DONE:** extended equality congruence to arbitrary-depth nonempty single-hole
  unary/binary function contexts, with either parent/conclusion orientation.
  `oriented_congruence_preserves_value` proves the recursive semantic bridge;
  executable recursion has a structural termination proof.
- **DONE:** strict-kernel and trusted-adapter discovery recognize the same nested
  contexts; existing wire v1 tag 17 and command 16 remain sufficient.
- **DONE:** compiled local and refutation-DAG examples exercise mixed nested
  contexts, zero-budget rejection, deep forged replacements, inner function
  symbols, sibling changes, and negative equality rejection. Bridge regressions
  cover both aliases, commuted orientations, variable-bearing terms, and
  fail-closed deep mutations through the opt-in dual-check gate.
- **DONE:** verifier-negative mutations independently remove the inner unary
  symbol guard and the unchanged binary sibling guard.
- **Scope:** this completes the nested-context congruence slice of M6. General
  multi-step equality normalization/rewrite traces, verified TPTP refinement,
  and the other open M0–M7 gates remain open.

### 2026-10-24 equality congruence checkpoint

- **DONE:** equality congruence is proved sound in `equality_congruence_sound`:
  from universally valid unit equality parent $s = t$, any congruent conclusion
  $f(s) = f(t)$ or $f(s, w) = f(t, w)$ or $f(w, s) = f(w, t)$ is universally valid in every interpretation.
- **DONE:** implemented `same_or_commuted_exec`, `check_oriented_congruence_exec`,
  `check_congruence_step_exec`, and `check_congruence_and_replay` with bounded syntax charging,
  function symbol equality, and argument agreement.
- **DONE:** integrated congruence into the proof DAG via `ProofNodeKind::Congruence`
  and `check_dag_congruence_step`.
- **DONE:** wire v1 tag 17 and command 16 decoded and dispatched.
- **DONE:** added congruence and equality_congruence in `mrs-proof-kernel::lib` and `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying refutation DAGs through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_congruence_examples` and `executable_congruence_dag_examples`
  verify positive refutations (including unary, binary arg 1, binary arg 2, commuted parents, commuted conclusions)
  and fail-closed behavior for forged function symbols, forged terms, and negative equalities.
- **DONE:** 2 verifier-negative mutations covering function/argument agreement
  and DAG replay dispatch.

### 2026-10-24 clause excluded middle checkpoint

- **DONE:** law of excluded middle is proved sound in `excluded_middle_sound`:
  for any first-order atom $A$, the binary complementary clause $A \lor \neg A$ (or $\neg A \lor A$)
  is universally valid in every interpretation.
- **DONE:** implemented `check_excluded_middle_step_exec` and `check_excluded_middle_and_replay`
  with bounded syntax charging, complementary polarity check, and exact atom comparison.
- **DONE:** integrated excluded middle into the proof DAG via `ProofNodeKind::ExcludedMiddle`
  and `check_dag_excluded_middle_step`.
- **DONE:** wire v1 tag 16 and command 15 decoded and dispatched.
- **DONE:** added excluded middle and tautology discovery in `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying refutation DAGs through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_excluded_middle_examples` and `executable_excluded_middle_dag_examples`
  verify positive refutations and fail-closed behavior for forged atoms, polarity agreements,
  unit clauses, and non-binary clauses.
- **DONE:** 2 verifier-negative mutations covering complementary polarity / atom agreement
  and DAG replay dispatch.
- **DONE:** expanded resolution and paramodulation rule aliases in `mrs-proof-kernel::verus` and `mrs-proof-kernel::lib`
  covering `resolve`, `consequence` (with 2 parents), and `paramodulate`, with integration tests certifying refutation DAGs.

### 2026-10-24 equality symmetry checkpoint

- **DONE:** equality symmetry is proved sound in `equality_symmetry_sound`:
  from universally valid unit equality parent $s = t$ (or $s \neq t$), the commuted
  conclusion $t = s$ (or $t \neq s$) is universally valid in every interpretation.
- **DONE:** implemented `check_symmetry_step_exec` and `check_symmetry_and_replay`
  with bounded syntax charging, polarity preservation, and exact term comparison.
- **DONE:** integrated symmetry into the proof DAG via `ProofNodeKind::Symmetry`
  and `check_dag_symmetry_step`.
- **DONE:** wire v1 tag 15 and command 14 decoded and dispatched.
- **DONE:** added symmetry and equality_symmetry discovery in `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying refutation DAGs through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_symmetry_examples` and `executable_symmetry_dag_examples`
  verify positive refutations and fail-closed behavior for forged terms, polarity mismatches,
  and non-equality atoms.
- **DONE:** 2 verifier-negative mutations covering symmetry term agreement
  and DAG replay dispatch.
- **DONE:** expanded resolution and instantiation rule aliases in `mrs-proof-kernel::verus`
  covering `disjunctive_syllogism`, `copy`, `rename`, `variable_rename`, `rename_variable`,
  and `rectify`, with integration tests certifying refutation DAGs.

### 2026-10-24 equality reflexivity and transitivity checkpoint

- **DONE:** equality reflexivity is proved sound in `equality_reflexivity_sound`:
  for any term $t$, the unit equality clause $t = t$ is universally valid in every interpretation.
- **DONE:** equality transitivity is proved sound in `equality_transitivity_sound`:
  from universally valid unit equality parents $s_1 = s_2$ and $t_1 = t_2$, any chained
  conclusion $u_1 = u_2$ matching one of the transitive orientations is universally valid.
- **DONE:** implemented `check_reflexivity_and_replay`, `check_transitivity_step_exec`,
  and `check_transitivity_and_replay` with bounded syntax charging and exact term comparison.
- **DONE:** integrated reflexivity and transitivity into the proof DAG via
  `ProofNodeKind::Reflexivity`, `ProofNodeKind::Transitivity`, `check_dag_reflexivity_step`,
  and `check_dag_transitivity_step`.
- **DONE:** wire v1 tags 13 and 14, and commands 12 and 13 decoded and dispatched.
- **DONE:** added reflexivity and transitivity discovery in `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying both refutation DAGs through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_reflexivity_examples`, `executable_reflexivity_dag_examples`,
  `executable_transitivity_examples`, and `executable_transitivity_dag_examples`
  verify positive refutations and fail-closed behavior for forged terms and non-matching chains.
- **DONE:** 2 verifier-negative mutations covering reflexivity term agreement
  and transitivity orientation matching.

### 2026-10-24 clause condensation checkpoint

- **DONE:** clause condensation is proved sound in `condensation_sound`:
  from universally valid parent clause $C$, simultaneous substitution $\sigma$,
  and conclusion clause $D$ containing all literals of $C\sigma$ (witnessed by
  explicit inclusion mapping from parent literals to conclusion literal indices),
  $D$ is universally valid.
- **DONE:** implemented `CondensationCertificate` and `check_condensation_and_replay`
  with bounded syntax charging, substitution domain-uniqueness validation,
  exact literal substitution and inclusion verification, and exact conclusion comparison.
- **DONE:** integrated condensation into the proof DAG via `ProofNodeKind::Condensation`
  and `check_dag_condensation_step`.
- **DONE:** wire v1 tag 12 and command 11 decoded via `wire_condensation_certificate`.
- **DONE:** added condensation certificate discovery in `mrs-proof-kernel::verus`
  and integration tests in `verus_bridge.rs` certifying condensation refutations
  (including variable condensation and duplicate-literal removal) through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_condensation_examples` and `executable_condensation_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions,
  out-of-bounds inclusions, mismatched literals, and duplicate substitution domains.
- **DONE:** 2 verifier-negative mutations covering literal
  agreement and DAG replay dispatch.

### 2026-10-23 clause instantiation checkpoint

- **DONE:** clause instantiation is proved sound in `instantiation_sound` (via `clause_valid_after_substitution`):
  from universally valid parent clause $C$ and arbitrary simultaneous substitution $\sigma$,
  the instantiated clause $C\sigma$ is universally valid.
- **DONE:** implemented `InstantiationCertificate` and `check_instantiation_and_replay`
  with bounded syntax charging, substitution domain-uniqueness validation,
  exact clause substitution execution, and conclusion comparison.
- **DONE:** integrated instantiation into the proof DAG via `ProofNodeKind::Instantiation`
  and `check_dag_instantiation_step`.
- **DONE:** wire v1 tag 11 and command 10 decoded via `wire_instantiation_certificate`.
- **DONE:** added instantiation certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying an instantiation refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_instantiation_examples` and `executable_instantiation_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions and duplicate domains.
- **DONE:** 2 verifier-negative mutations covering conclusion agreement
  and DAG replay dispatch.

### 2026-10-22 demodulation checkpoint

- **DONE:** demodulation (unit equality rewriting) is proved sound in `demodulation_sound`:
  from universally valid target clause $C$ and universally valid unit positive equality
  clause $s = t$ (or $t = s$), replacing an occurrence of $s\sigma$ (or $t\sigma$) at position
  $p$ in literal $k$ of $C$ by $t\sigma$ (or $s\sigma$) derives $C$ with literal $k$ rewritten,
  preserving all other literals and their positions without instantiating $C$.
- **DONE:** implemented `DemodulationCertificate` and `check_demodulation_and_replay`
  with bounded syntax charging, unit positive equality verification, parent variable collection,
  freshening apart, unifier domain-uniqueness validation, subterm position lookup, equality orientation,
  exact clause replacement, and conclusion comparison.
- **DONE:** integrated demodulation into the proof DAG via `ProofNodeKind::Demodulation`
  and `check_dag_demodulation_step`.
- **DONE:** wire v1 tag 10 and command 9 decoded via `wire_demodulation_certificate`.
- **DONE:** added demodulation certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying a demodulation refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_demodulation_examples` and `executable_demodulation_dag_examples`
  verify positive refutations (including both orientations) and fail-closed behavior
  for forged conclusions, negative equalities, out-of-bounds indices, and mismatched paths.
- **DONE:** 3 verifier-negative mutations covering equality polarity,
  unified term agreement, and DAG replay dispatch.

### 2026-10-21 clause weakening checkpoint

- **DONE:** clause weakening is proved sound in `clause_weakening_sound`: from
  universally valid clause $C$, any superset clause $D$ containing all literals
  of $C$ is universally valid.
- **DONE:** implemented `WeakeningCertificate` and `check_weakening_and_replay`
  with bounded syntax charging, literal inclusion verification, and exact
  conclusion comparison.
- **DONE:** integrated weakening into the proof DAG via `ProofNodeKind::Weakening`
  and `check_dag_weakening_step`.
- **DONE:** wire v1 tag 9 and command 8 decoded via `wire_weakening_certificate`.
- **DONE:** added weakening certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying a weakening refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_weakening_examples` and `executable_weakening_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions
  and out-of-bounds inclusion indices.
- **DONE:** 2 verifier-negative mutations covering literal
  agreement and DAG replay dispatch.

### 2026-10-21 subsumption resolution checkpoint

- **DONE:** subsumption resolution (contextual literal elimination) is proved sound in
  `subsumption_resolution_sound`: from universally valid target clause $C \lor L$
  and active clause $A \lor \neg L\sigma$ where $A\sigma$ is a subset of $C$, the conclusion
  $C$ is universally valid without instantiating $C$.
- **DONE:** implemented `SubsumptionResolutionCertificate` and
  `check_subsumption_resolution_and_replay` with bounded syntax charging, active
  clause standardization-apart and freshening, unifier domain-uniqueness validation,
  pivot complement verification, non-pivot literal matching, and exact conclusion
  comparison.
- **DONE:** integrated subsumption resolution into the proof DAG via
  `ProofNodeKind::SubsumptionResolution` and `check_dag_subsumption_resolution_step`.
- **DONE:** wire v1 tag 8 and command 7 decoded via `wire_subsumption_resolution_certificate`.
- **DONE:** added subsumption resolution certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying a subsumption resolution refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_subsumption_resolution_examples` and `executable_subsumption_resolution_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions,
  pivot polarity agreement, pivot atom mismatch, non-pivot literal mismatch, and out-of-order/out-of-bounds indices.
- **DONE:** 4 verifier-negative mutations covering pivot polarity,
  pivot atom equality, non-pivot match equality, and DAG replay dispatch.

### 2026-10-21 equality factoring checkpoint

- **DONE:** equality factoring on positive equality literals is proved sound in
  `equality_factoring_sound`: from universally valid clause $C \lor s = t \lor u = v$
  where $s$ and $u$ unify under $\sigma$, the factored clause $(C \lor t \neq v \lor s = t)\sigma$
  is universally valid.
- **DONE:** implemented `EqualityFactoringCertificate` and
  `check_equality_factoring_and_replay` with bounded syntax charging, unifier
  validation, positive equality verification, and exact conclusion comparison.
- **DONE:** integrated equality factoring into the proof DAG via
  `ProofNodeKind::EqualityFactoring` and `check_dag_equality_factoring_step`.
- **DONE:** wire v1 tag 7 and command 6 decoded via `wire_equality_factoring_certificate`.
- **DONE:** added equality factoring certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying an equality factoring refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_equality_factoring_examples` and `executable_equality_factoring_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions,
  negative literals, term mismatches, non-equality literals, and out-of-order indices.

### 2026-10-21 clause factoring checkpoint

- **DONE:** first-order clause factoring is proved sound in
  `clause_factoring_sound`: from universally valid clause $C \lor L_1 \lor L_2$
  where $L_1$ and $L_2$ have the same polarity and their atoms unify under $\sigma$,
  the factored clause $(C \lor L_1)\sigma$ is universally valid.
- **DONE:** implemented `ClauseFactoringCertificate` and
  `check_clause_factoring_and_replay` with bounded syntax charging, unifier
  validation, polarity checking, and exact conclusion comparison.
- **DONE:** integrated factoring into the proof DAG via
  `ProofNodeKind::Factoring` and `check_dag_factoring_step`.
- **DONE:** wire v1 tag 6 and command 5 decoded via `wire_clause_factoring_certificate`.
- **DONE:** added factoring certificate discovery in `mrs-proof-kernel::verus`
  and an integration test in `verus_bridge.rs` certifying a factoring refutation
  through the formal dual-check gate.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_clause_factoring_examples` and `executable_clause_factoring_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions,
  opposite polarities, predicate mismatches, and non-unifying substitutions.

### 2026-10-21 equality resolution checkpoint

- **DONE:** equality resolution (reflexivity resolution) is proved sound in
  `equality_resolution_sound`: from universally valid clause $C \lor s \neq t$
  where $s\sigma = t\sigma$, the resolvent $C\sigma$ is universally valid.
- **DONE:** implemented `delete_clause_literal_exec`, `EqualityResolutionCertificate`,
  and `check_equality_resolution_and_replay` with bounded syntax charging, unifier
  validation, negative equality pivot verification, and exact conclusion comparison.
- **DONE:** integrated equality resolution into the proof DAG via
  `ProofNodeKind::EqualityResolution` and `check_dag_equality_resolution_step`,
  supporting unary inference nodes.
- **DONE:** wire v1 tag 5 and command 4 decoded via `wire_equality_resolution_certificate`.
- **DONE:** executable examples and refutation DAG regressions in
  `executable_equality_resolution_examples` and `executable_equality_resolution_dag_examples`
  verify positive refutations and fail-closed behavior for forged conclusions,
  positive pivots, non-equality pivots, and non-unifying substitutions.

### 2026-10-21 first-order resolution DAG integration checkpoint

- **DONE:** integrated first-order resolution with unifier into the verified
  proof DAG via `ProofNodeKind::FirstOrderResolution` and `check_dag_first_order_resolution_step`.
- **DONE:** `check_dag_structure` and `validate_dag_node` validate and dispatch
  first-order resolution nodes, charging parent/conclusion syntax and verifying
  local entailment.
- **DONE:** decoded wire v1 tag 4 and command 3 via
  `wire_first_order_resolution_certificate` and dispatched to the certifier.
- **DONE:** `executable_first_order_resolution_dag_examples` compiles and certifies
  a complete refutation DAG with a first-order resolution node and exact-atom
  resolution refutation.

### 2026-10-21 first-order resolution with unifier checkpoint

- **DONE:** standardized first-order resolution is proved sound in
  `standardized_first_order_resolution_sound`, connecting independent parent
  freshenings and a common simultaneous unifier to `exact_atom_resolution_sound`.
- **DONE:** executable `FirstOrderResolutionCertificate` and verified step
  checker `check_first_order_resolution_and_replay` implement bounded syntax
  charging, parent variable collection, freshening-apart validation, unifier
  domain-uniqueness checking, pivot polarity verification, atom unification
  matching, and exact conclusion comparison with universal validity preservation.
- **DONE:** runtime regressions in `executable_first_order_resolution_examples`
  exercise a valid variable-bearing resolution step with surviving contexts,
  and verify fail-closed behavior for forged conclusions, atom predicate mismatches,
  and wrong pivot polarities.
- **DONE:** added rule specification in `RULE_CONTRACT.md` and updated
  `supported-rules.json`.

### 2026-10-21 tokenizer span correspondence checkpoint

- **DONE:** `wire_tokenize` now carries a verified ghost span sequence
  and proves `wire_tokens_span_correspondence`: for every emitted token, there
  exists an exact source byte span `[start, end)` within bounds such that all
  bytes are ASCII digits and the decoded token equals `decimal_digits_value(bytes[start..end])`.
- **DONE:** `lemma_decimal_digits_value_append`, `lemma_all_ascii_digits_append`,
  and `lemma_subrange_extend_one` establish the inductive step of the loop
  invariant relating checked decimal accumulation to the exact slice values.
- **DONE:** updated `supported-rules.json` with
  `"wire_token_value_correspondence_postcondition": true`.

### 2026-10-21 tokenizer proof boundary correction (superseded by span correspondence)

The tokenizer audit now distinguishes executable checks from the theorem
postcondition. `wire_tokenize` verifies bounds, ASCII decimal syntax, checked
u64 accumulation and limits, with exact-ceiling runtime cases. It does **not**
yet prove a quantified relation from each output value to the exact source byte
span. An attempted recursive span specification was removed when the pinned
Verus/SMT check could not establish termination/composition reliably. The
manifest records `wire_token_value_correspondence_postcondition=false`; tests
are retained as regression evidence, not promoted to a theorem. Closing this
M5 item needs a span-carrying parser state/invariant proof or a formally refined
byte lexer.

### 2026-10-21 decimal accumulation refinement checkpoint

- **DONE:** checked decimal accumulation is factored into
  `wire_decimal_append`. Its Verus postcondition states the exact
  multiply-by-ten/add-digit relation whenever the checked operations succeed.
  Runtime regressions exercise the exact `u64::MAX` boundary and both
  multiplication/addition overflow failures.
- **REMAINING:** `wire_tokenize` does not yet carry source spans or prove that
  its emitted values correspond to those spans. This primitive theorem is a
  composable step toward the loop invariant, not closure of the tokenizer
  correspondence obligation.

### 2026-10-21 include-closure bridge checkpoint

- **DONE:** `mrs-proover::load` now applies every TPTP include selection to the
  formulas imported from that file, recursively at each include level, and
  clears include directives only after the resolved closure is merged. This
  prevents unselected formulas from silently becoming problem premises.
- **DONE:** the Verus TPTP bridge accepts only a fully resolved problem AST;
  the normal `LoadedJob` entry path now passes the loader's selected closure to
  the bridge. A loaded-job integration test certifies an included two-clause
  refutation through both strict and formal paths and checks that an injected
  unselected premise causes the formal bridge to fail closed.
- **DONE:** include selection is applied to only the formulas imported from
  each target file, after recursively resolving that file's own includes.
  Regression tests cover direct selection, nested selection and clearing the
  resolved directive list before adapter entry.
- **DONE (local containment guard, still trusted code):** the loader detects
  include cycles using canonicalized active paths and caps nesting at 64 active
  included files and total include occurrences at 1,024; regressions exercise
  cycle, depth, and count failures. Proof-DAG inputs retain a 32-MiB file cap,
  while TPTP problem/include source bytes have no per-file or aggregate cap.
  Regressions cover problem sources larger than the proof-file cap and the
  separate proof cap.
- **REMAINING:** path resolution, canonicalization, include selection, and
  parsing remain unverified host behavior. Uncapped source loading does not bound
  parser/AST memory. An independently reviewed, verified include resolver is
  still needed before the boundary can be considered end-to-end verified.

- **DONE:** wire v1 for superposition steps and complete proof DAGs; bounded
  decoder invokes the same compiled Verus-verified replay/certifier.
- **DONE:** bounded CNF TPTP-to-IR adapter in `mrs-proof-kernel::verus`, exact
  problem/input binding, topological parent binding, strict supported-rule
  dispatch and certificate discovery; unsupported syntax is inconclusive.
- **DONE:** resolved TPTP include closures are consumed from `LoadedJob`, and
  include selections are honored recursively before formula merging; see the
  include-closure test and source/location boundary notes above.
- **DONE:** archived c27/c39/c502 is parsed from the actual fixture and replayed
  through the subprocess adapter, rather than hand-encoded IR only.
- **DONE:** complete CNF refutations traverse the adapter, including an essential
  superposition followed by exact-atom resolution. The added resolution rule has
  its own semantic theorem, executable refinement and verifier-negative tests.
- **DONE:** explicit shadow and opt-in dual-check APIs in `mrs-proof-kernel` and
  `mrs-proover::strict`, plus a CLI example. The dual gate requires independent
  strict certification and formal IR-DAG certification; every Unknown/error or
  disagreement suppresses certification in that gate.
- **DONE:** artifact/request SHA-256, protocol version, checked-node telemetry,
  pinned verified build with JSON provenance, deadline/output limits, subprocess
  group cleanup, malformed/truncated protocol regressions, a compiled tokenizer
  mutation, and formal CI bridge tests using the exact artifact that passed
  Verus verification.
- **REMAINING M5 assurance gate:** parser/lowering/alpha-orientation conversion
  and process orchestration are unverified trusted boundaries. This is a supported-subset
  shadow/dual-check integration, **not end-to-end verified TPTP certification**.
  Default enablement requires a refined input bridge and independent review.
  The original local c502 step fixture has only three clauses. A supplied MRS
  0.2.3 stdout is now preserved as a nine-node c502 ancestor slice and replayed
  through the local-step adapter, but the ancestry transformations and full
  SWV406+1 refutation are not certified. General first-order resolution, proof
  transformations and unrestricted TPTP remain separate milestones.

### M5 trusted-boundary refinement checkpoint

- **DONE:** wire v1 structural decoding is now inside `verus!`. Verified
  functions decode numbers from a bounded token vector, validate tags/counts,
  recursively construct terms/atoms/clauses/substitutions/paths, construct step
  certificates and complete DAGs, reject unknown commands and trailing tokens,
  and dispatch fully decoded requests to the local step/DAG checker.
- **DONE:** decimal byte tokenization is now inside `verus!`; `wire_tokenize`
  verifies ASCII whitespace, digit-only tokens, maximum token length, checked
  u64 accumulation and the 500,000-token cap. Runtime cases cover exact-u64,
  exact-byte and exact-token ceilings. The tokenizer postcondition proves both
  the output-count limit and the quantified byte-span-to-token-value
  correspondence (`wire_tokens_span_correspondence`). `supported-rules.json`
  records `wire_token_value_correspondence_postcondition=true`.
- **DONE:** the host shim only acquires at most 4 MiB of bytes and performs
  process I/O/result formatting. `wire_tokenize`, inside `verus!`, verifies
  Runtime tests cover every request prefix, malformed version/tag/count input,
  malformed literal records, numeric overflow/nondecimal bytes and oversized
  input.
- **DONE:** root interpretation is now part of the verified DAG semantic
  contract: `certify_dag` only accepts empty-clause roots. Per-node validation
  also enforces the exact two-parent shape consumed by the supported inference
  rules, rather than relying on producer-side parent counts.
- **DONE:** decoder bounds are postconditions/invariants: term depth, clause
  width and term depth, binding/path sizes, node/input counts, root range, parent
  count and parent-index range.
- **DONE:** the Rust runner copies the bounded caller artifact into a private
  snapshot, hashes that exact snapshot and launches it; process-group cleanup
  handles timeouts and leaked pipe descriptors.
- **DONE:** the child process starts with a cleared environment and `/` working
  directory, a private process group, `NO_NEW_PRIVS` on Linux, and fixed CPU
  (60 s), address-space (768 MiB), file-size (1 MiB), and core-dump (0) limits.
  These are in force before exec. Peer regressions confirm environment and cwd
  isolation, limits, malformed responses, nonzero exits, hangs, output floods and
  descendants retaining pipes all fail closed.
- **DONE (trusted host limits only):** the wire runner bounds requests to 4 MiB;
  the ProoVer loader caps proof-DAG inputs at 32 MiB but leaves TPTP
  problem/include source bytes uncapped. These are not verified refinements and
  do not bound parser/AST memory exactly.
- **REMAINING:** TPTP parser/lowering, certificate
  discovery, alpha/equality normalization and the process supervisor's host
  implementation remain
  trusted/unverified. M5 remains partial pending verified TPTP lowering or a
  refinement proof from original bytes to the verified IR.

The mutation gate is repaired: removing a redundant freshness check did not
invalidate the original code. The gate now removes the actual forbidden-image
check and requires Verus to reject that mutation. The no-cheating self-test first
accepts a valid assumption probe without the flag, then requires rejection with
the flag; the earlier malformed `assume_specification` probe was not evidence.
The current 2026-11-21 pin-specific full-run module counts are **5 / 581 / 5 / 5**,
with **59 verifier-negative mutations, fifty compiled-runtime mutations, and one
no-cheating probe**. The tokenizer
mutation is rejected at compile time because the weakened source no longer proves
the tokenizer invariant. The compiled-runtime mutations cover root closure,
repeated input, DAG structural certificate comparisons and transitivity fallback
scan accounting, duplicate node IDs, decimal-token
validation, target-parent freshening collisions, freshening lookup accounting,
the clause-collection, materialization, unifier-comparison, path comparison,
selected-term lookup, replay parent substitution, target replacement, conclusion
assembly/comparison, the preflight/replay handoff, both DAG/replay handoffs, and
the first-order resolution atom-comparison and equality-resolution clause-deletion
charges, clause factoring, equality factoring, subsumption-resolution literal
comparison, weakening literal matching, instantiation/condensation, demodulation,
nullary/exact resolution, reflexivity, transitivity, symmetry, excluded middle,
congruence, tautology, and the structural/closure/node counter handoffs
(see `mrs-tools verus-mutation-check`).

## Implementation status (historical 2026-10-18 ledger, updated where indicated)

**Status key:** `DONE` = deliverable and its stated acceptance gate are complete;
`PARTIAL` = an explicitly narrower slice exists and verifies, but the milestone
gate is not complete; `TODO` = work remains active and unimplemented; `DIFFICULT`
is a TODO modifier for an identified substantial obstacle or research task;
`ABANDONED` marks a specific approach deliberately stopped, with its reason
recorded. Abandoning an approach does not abandon the underlying TODO unless
the item itself is explicitly marked `ABANDONED`.

| Milestone | Status | Implemented evidence / remaining gate |
|---|---|---|
| M0 — Verus baseline and environment | **PARTIAL** | The checked-in manifest pins published release `0.2026.12.06.d8ac11a`, source commit `d8ac11accc6e2977d3f2b528d81cca437b47f18f`, the Linux x86_64 asset SHA-256, and release-declared Rust `1.100.1-x86_64-unknown-linux-gnu` toolchain. CI uses this checked-in manifest directly for formal verification and runtime builds; it does not resolve releases dynamically or generate per-run manifests. The prior `0.2026.11.22.1ce6a59` pin's full local source/runtime/bridge/mutation gate passed on 2026-11-23 and is archived in `docs/results/verus-release-20261123/`; the prior 2026-11-21 rolling-release pin's gate remains archived in `docs/results/verus-release-asset-404-20261121/`. `verify.sh` records requested/effective tools. The current pin's full local gate passed on 2026-12-10/11 and is archived in `docs/results/verus-release-20261210/`; the slow closure-composition runtime mutant required a split rerun at SMT rlimit 240. Remaining: broader mutation/TCB coverage and successful independent-runner evidence for the current pin. |
| M1 — Superposition semantics | **PARTIAL** | `first_order_core.rs` proves parent validity survives independent standardization substitutions and connects accepted general replay to `standardized_superposition_sound` through `accepted_replay_preserves_validity`. Arbitrary selected indices and duplicate-preserving contexts are covered. `RULE_CONTRACT.md` specifies the prototype's unordered rule, whole-parent simultaneous one-step substitution and selected position. Remaining: independent review of the calculus/interchange boundary. |
| M2 — Replay primitives | **PARTIAL** | Recursive substitution, term/atom/literal/clause replay and term-position replacement are refined. Collector exactness now composes with independent freshening-scan postconditions to prove variable-valued images throughout each parent, and accepted certificates expose `renames_variables_on` for every parent literal. One standalone superposition counter spans structure, preflight and replay work: clause-variable collection, coverage/membership, domain uniqueness, binding lookups/copies, avoid scans, injectivity, freshened-clause materialization, both-parent substitution, target replacement, conclusion construction/comparison, path equality, selected-term lookup and unifier application/comparison. Nullary/exact-atom and first-order resolution meters include DAG node/parent work, resolvent construction and conclusion comparison. Reflexivity meters its term-equality test; transitivity shares work across changed-literal matching, orientation candidates and equality-term comparisons; symmetry meters candidate orientation and unchanged-literal matching; excluded middle meters polarity and atom equality. Equality resolution and clause factoring share local replay meters through substitution, pivot checks, deletion and conclusion comparison. Equality factoring meters selected-term applications/comparison, clause substitution, conclusion construction and comparison. Subsumption resolution meters collection, active-parent freshening, unifier application, pivot and mapped-literal comparisons, deletion and conclusion comparison. Weakening meters inclusion-literal matching; instantiation and condensation meter substitution/inclusion and exact conclusion checks; demodulation meters freshening, term application, selected-position matching, replacement and exact conclusion comparison; congruence meters recursive orientation checks, sibling comparisons and clause scanning; tautology meters reflexive-equality and complementary-literal scans, also in structural preflight. These inference DAG paths pass per-node checks into local replay meters. The per-node validator's superposition parent checks also flow through its replay meter. Adversarial unifier conflict/match, var-to-var, subterm variable and parent avoid-set cases are verified. Remaining: larger-arity generalization, other inference-family helpers, and other unifier callers; the checker-defined cumulative work accounting audit is complete. |
| M3 — Superposition checker | **PARTIAL: general replay soundness proved** | `check_superposition_and_replay` postconditions both exact ordered conclusion equality and universal validity preservation for accepted general certificates. `replay_semantic_premises` connects checked source equality, selected target occurrence, unifier equation and replacement to `standardized_superposition_sound`. Context deletion/substitution and exact conclusion-order composition are proved. Bounded executable certificates accept archived `SWV406+1:c502` and a source-variable binding case, rejecting forged conclusions. The supported CNF adapter and proof-DAG bridge are exercised by integration fixtures; full MRS archived SWV406+1 TSTP translation/proof-DAG replay, broader equivalence modulo literal order/renaming, instruction-level resource-cost refinement, and independent calculus review remain. A separate complete Leo-III THF artifact is tested only as unsupported negative input.
| M4 — Proof-DAG validation | **PARTIAL** | `certify_dag` returns `Certified` with `dag_inputs_unsatisfiable`, proving no well-formed interpretation satisfies the supplied universally closed IR inputs. DAG dispatch supports input, superposition, positive-left/negative-right nullary/exact-atom resolution (including symmetric equality pivots), first-order binary resolution (including symmetric equality pivots), unary equality resolution, unary clause factoring, unary equality factoring, subsumption resolution, clause weakening, demodulation, instantiation, condensation, reflexivity, transitivity, symmetry, excluded middle, equality congruence, and clause tautology nodes. Reflexivity, excluded-middle, and tautology introductions accept zero-parent nodes. Accepted replay postconditions prove universal validity preservation; the generic induction consumes local entailment. The certified root is required empty by the semantic specification; each supported inference's declared parent arity is checked. Compiled refutations certify without empty inputs. Root-ancestor closure rejects disconnected nodes and returns `Unknown` on bounded traversal exhaustion. The certifier carries one shared work counter across structural preflight, closure and per-node validation; input-leaf membership charges both clauses for every repeated candidate comparison. For superposition, nullary/exact-atom and first-order resolution, equality resolution, clause factoring, equality factoring, subsumption resolution, weakening, instantiation, condensation, demodulation, reflexivity, transitivity, symmetry, excluded middle, congruence and tautology, `validate_dag_node_with_work` carries per-node parent/node-clause charges through cited-parent comparison and local replay. The certifier now shares one mutable meter across phases and nodes; a three-node exact cutoff and structural/closure/node reset mutants cover the handoffs. Checker-defined work-unit completeness is audited (see the completion checkpoint); instruction-level resource-cost refinement, verified TPTP input bridge refinement and broader fixtures remain. |
| M5 — MRS integration | **PARTIAL: verified wire decoder, trusted TPTP bridge** | Wire v1 structural decoding and decimal byte tokenization with verified span correspondence are verified in Verus; bounded byte acquisition shim, CNF-problem/restricted-FOF-clause proof adapter, certificate discovery, kernel/ProoVer shadow and opt-in dual-check APIs, archived local c502 translation, complete supported DAG integration, artifact provenance and CI boundary tests exist. The restricted FOF path accepts four archived Prover9 proofs; problem/proof AST snapshots and clause normalization remain trusted host-side guards. TPTP bridge refinement, independent review and default-enable gate remain. See `INTERCHANGE.md`. |
| M6 — Broader rules | **PARTIAL** | Nullary-predicate, exact-atom (including symmetric equality pivots), first-order resolution with unifier (including symmetric equality pivots), equality resolution, clause factoring, equality factoring, subsumption resolution, clause weakening, demodulation, clause instantiation, clause condensation, equality reflexivity, equality transitivity, equality symmetry, clause excluded middle, equality congruence, and clause tautology are verified and DAG-dispatched; AC, transformations, and AVATAR/LRAT remain unimplemented. |
| M7 — Assurance/release gates | **PARTIAL** | Added a machine-readable supported-rule/limits manifest, a TCB/re-audit note, a CI audit for `assume`, `admit`, and external-body/allow escape hatches, per-call reports carrying the manifest plus artifact/evidence hashes, archived THF and SPASS proofs rejected by fail-closed guards, and four complete archived Prover9 proofs accepted through the strict/Verus dual-check corpus. CI uploads a Verus evidence log with source commit, binary hash, toolchain, and proof output. A two-runner Ubuntu 24.04 runtime/evidence byte-comparison job is configured, but has no successful CI evidence recorded yet. A representative positive archive corpus, independent theorem review, and default-enable release gates remain. |

**M2–M4 resource-accounting completion (2026-11-07):** the source-level audit and
the successful full verification/mutation gate discharge the table's earlier exact
cumulative work-meter remaining-gate statements. The manifest now records this as
complete in checker-defined work units, not machine instructions. Other M2–M4
limitations in the table remain open.

**M0 source-coverage update (2026-11-07):** `audit-verus-source` now recursively
checks every Rust file under `formal/superposition-checker` for escape hatches and
requires a matching `--no-cheating` invocation in `verify.sh`. Its unit test shows
that a nested source omitted from the script is rejected. Workspace-wide auditing
outside this Verus directory remains open.

**Pin-specific full run (2026-11-21 artifact):** the local command
`formal/superposition-checker/verify.sh` passed all four Verus files (`5`, `581`,
`5`, and `5` verified functions respectively), the compiled runtime fixtures,
real bridge/CLI controls, and all mutation gates. The run used two Verus threads,
two mutation workers and the bounded runtime-mutation compile allowance; see the
archived log and identity ledger in `docs/results/verus-release-asset-404-20261121/`.
The general replay accepts the manually encoded local c502 step with its semantic
validity-preservation theorem. The trusted adapter also parses and dual-checks the
indexed TSTP fixtures; this does not verify TPTP parsing/lowering or establish a
default production certification path.

The detailed milestone text below is the target specification. A milestone is
not complete merely because a related prototype exists; update this ledger and
its acceptance checkboxes as each gate is actually met.

## Executive objective

Generalize the target-rigidity pilot into a small, fail-closed **superposition
step checker** whose acceptance decisions are backed by explicit first-order
semantics, a proved superposition soundness theorem, and Verus verification of
the executable checker against that specification. The primary deliverable is
the checker for individual superposition certificates—not a general-purpose
proof kernel. Establish exactly which ordinary superposition steps are sound,
including the conditions on standardization apart, unification, substitution
application, equality orientation, and target-variable instantiation. Then
connect this verified checker to MRS's strict kernel and certification path.

The goal is **not** to verify the search engine, its heuristics, completeness,
or every feature of TSTP. The first formal claim is local and precise: every
superposition step accepted by the checker is entailed by its cited parent
clauses under the declared first-order semantics. The first integration claim
is that this checker—not a parallel reimplementation—decides superposition
steps in MRS proofs. Proof-DAG certification follows after the local rule
checker is established. Unsupported shapes, malformed certificates, exceeded
resource bounds, and inconclusive checks must fail closed.

## Read this correctly: pilot status

The original [`target_rigidity.rs`](target_rigidity.rs) verifies that a small
loop accepts exactly when no proposed substitution binding has a domain
variable in the supplied target-variable list. Its RHS is an opaque `u64`; it
does not define substitutions over terms or establish the guard as a soundness
condition. [`first_order_core.rs`](first_order_core.rs) now adds recursive
first-order term and substitution specifications plus executable lookup and
application refinement checks, a duplicate-domain validation check, a
universal-instance lemma, and a small superposition-shaped entailment example
with target-variable substitution. The executable/model bridge is not yet
completely refined; the model does not prove general superposition soundness,
full clause semantics, or a connection to `mrs-proof-kernel`.

The current results (`5 verified, 0 errors` for the original policy pilot;
`19 verified, 0 errors` for first-order core; `5 verified, 0 errors` for the
ground unit-superposition checker; `5 verified, 0 errors` for the variable
two-literal schema) are successful early proof steps. The ground checker proves
only the stated positive, ground, unit-clause rule; the variable checker covers
one fixed multi-literal schema. Neither is a general superposition checker,
proof kernel, or prover. Keep that distinction in
release notes and certification reports until the relevant gates below are
passed.

The pilot verifies an implementation of a chosen guard; it does not prove that
the guard is mathematically necessary or sufficient for superposition. The
formalization must not promote the guard into an axiom merely because both MRS
implementations and current documentation state it. In standard first-order
semantics, a universally closed clause entails each of its instances. Therefore
an MGU may bind variables from either standardized-apart parent, provided the
substitution is applied consistently to the entire inference conclusion. A
“target variables are always rigid” policy may be an implementation restriction
or a special matching discipline; it is not automatically a soundness
requirement. Derive the exact rule from clause semantics and investigate c502
as a semantic counterexample rather than choosing its verdict in advance.

## Intended trust boundary

The first deliverable checks one inference certificate:

```text
two cited parent clauses + superposition certificate
  -> validated supported-rule IR
  -> verified executable superposition replay
  -> Certified / Rejected / Unknown
```

The checker recomputes the inference from parent clauses and certificate
fields. Its specification covers terms, clauses, substitutions, parent
standardization, selected equality/literal/position, unification, replacement,
whole-clause substitution, and conclusion comparison. It does not trust
producer metadata that can be independently recomputed. Resource limits can
reject or return `Unknown`; they cannot cause acceptance. Proof-DAG closure and
empty-clause certification are later layers over the verified step checker.

Verus verification itself has a trusted computing base: the Verus tool,
verification condition generation, SMT solver, Rust/LLVM toolchain, and any
unverified input-decoding boundary. Verus explicitly does not aim to verify
its own verifier or the Rust/LLVM compilers. The project must publish this
boundary; “verified in Verus” must not be described as a proof with no trusted
tools.

## Architecture decision

Maintain a small Verus crate/project under `formal/`, centered on a callable
superposition-step checker, with:

1. mathematical specification functions/types for first-order syntax and
   semantics;
2. executable, bounded checking functions written in Verus-supported Rust;
3. refinement/postcondition proofs that executable checks implement their
   specifications; and
4. a narrow, versioned superposition-certificate IR with explicit limits and
   fail-closed verdicts; and
5. a thin adapter so the verified step checker can replace or gate the existing
   Rust replay for that rule.

Do not assume that verifying a separate model verifies the existing Rust
kernel. The integration target is one of:

- **Preferred:** compile the Verus-verified executable superposition checker and
  invoke that artifact at the superposition-check boundary (in-process or as a deterministic
  subprocess), retiring duplicate implementations for the covered rules; or
- **Transitional:** independently compare it against the Rust strict kernel,
  while continuing to call the Rust kernel authoritative. Differential
  agreement is useful evidence, but is not a proof of correspondence and must
  not be advertised as formal verification of that Rust code.

Before production integration, specify and test the input bridge. Any Rust
lowering/serialization adapter that can turn an invalid proof into a valid IR
is in the trusted boundary unless it is itself verified or the verified side
independently validates a lossless canonical encoding of the original proof.
Avoid relying on a parser that silently drops unsupported constructs.

## Workstreams and milestones

### M0 — Freeze the pilot baseline and verification environment (**PARTIAL**)

**Deliverables**

- Keep the original domain-check example, recursive substitution slice, and
  ground superposition checker as distinct smoke tests; report proof counts
  separately.
- Pin the Verus release, required Rust toolchain, Z3/tool versions, and command
  in a reproducible Nix dev shell or a dedicated lock/installer script.
- Add CI that runs the Verus verifier and fails on either verification errors
  or unreviewed assumptions/ignored proof obligations.
- Record tool versions and the verifier output as build artifacts.

**Acceptance gate**

- A clean checkout can run one documented command and reproduce each proof
  result; changing any verified executable/specification relationship makes CI
  fail.
- Documentation labels the original file as a guard pilot and the extended
  deliverable as a superposition-step-checker prototype, not a proof-DAG kernel.

### M1 — Define the mathematical contract for superposition (**PARTIAL**)

**Current status**

- **DONE:** first-order term/atom/clause data types, interpretation and valuation
  declarations, semantic evaluation/holding definitions, a non-empty carrier
  and total interpretation well-formedness predicate, and bounded instance
  examples exist in `first_order_core.rs`.
- **DONE:** a substitution/evaluation theorem is now proved for recursive term
  substitution, assuming the interpretation function and valuation have full
  domains. It establishes the semantic bridge used by clause-instantiation
  proofs.
- **DONE:** a variable-bearing two-literal superposition schema proves the
  target-side substitution must also be applied to the other target literal;
  its model-level soundness theorem verifies, and the partial-substitution
  mutation is rejected by the executable shape checker.
- **DONE:** define universal clause validity over valuations into a non-empty
  carrier and provide a total function/predicate interpretation interface.
- **DONE:** prove atom, literal, and clause truth preservation under simultaneous
  substitution, and prove that every substitution instance of a universally
  valid clause is valid. This resolves the prior undefined-predicate-lookup
  blocker by making totality explicit in the model contract.
- **DONE:** prove clause validity invariant in both directions under
  substitutions whose composition acts as the identity on every variable; this
  covers bijective variable renamings. The theorem takes the inverse pair as a
  premise, while executable freshness/injectivity checking remains M2 work.
- **DONE:** prove independent standardization substitutions preserve each
  universally closed parent, and lift the position-specific superposition
  soundness theorem to parent clauses standardized separately before a shared
  unifier is applied to both.
- **DONE:** define recursive first-occurrence replacement and prove equality
  congruence through arbitrary unary/binary term contexts and predicate/equality
  atoms; a replaced literal preserves truth when the replaced and replacement
  terms have equal denotation.
- **PARTIAL:** `superposition_context_sound` combines a positive source equality,
  equal-valued selected source/target terms, and source/target clause contexts
  to prove the context-preserving conclusion is entailed. The missing bridge is
  a checked standardized-parent substitution/unifier certificate and the exact
  rule contract (including ordering/selection if required).
- **DONE:** `standardized_superposition_sound` composes parent validity,
  independent freshening instances, common-unifier substitution, and selected
  literal replacement semantically. Its premises state the exact substitution
  and position equations; the executable checker’s finite renaming maps and
  term paths still need refinement lemmas into those premises.
- **DONE:** derive validity of the ordinary binary resolvent clause by
  concatenating the source context, target context, and rewritten selected
  literal from the standardized-parent semantic theorem.
- **DONE, semantic theorem slice:** `universally_closed_superposition_sound`
  assumes both universally valid parent clauses and one simultaneous
  substitution applied to each whole parent. It accepts the explicit syntactic
  unification equation for the source side and target subterm, and proves the
  rewritten-target resolvent clause holds in every well-formed interpretation
  and valuation. The selected occurrence is now identified by argument slot
  plus an explicit binary child-index path. This is specification-level; bounded
  executable parsing/refinement remains M2 work.
- **DONE, mathematical rule/soundness slice:** `RULE_CONTRACT.md` defines the
  prototype's unordered ordinary superposition rule; `standardized_superposition_sound`
  and `universally_closed_superposition_sound` establish universal validity
  preservation under separate parent freshenings, a common simultaneous
  substitution and selected-position replacement. Executable certificate
  connection exists; independent review of the calculus/interchange boundary,
  complete hygiene/resource proof and broader conclusion equivalences remain.

**Deliverables completed to the current prototype boundary:** recursive bounded
terms/atoms/literals/clauses, universal-closure semantics, a non-empty model
contract with total interpretations, simultaneous one-step substitutions,
explicit selected positions, independent parent freshenings, whole-parent
unification application, exact ordered resolvent replay, and a theorem proving
accepted replay preserves universal validity. Literal permutation/alpha
normalization, larger arities, a reviewed calculus boundary, and a byte-level
input format remain outside the current support claim.

**Deliverables**

- Recursive terms: variables, constants, and unary/binary function
  applications, with symbols and arities represented explicitly; generalize to
  arbitrary arity after the structural recursion proof patterns are stable.
- Atoms: predicates and equality; literals: polarity plus atom; clauses as
  finite disjunctions whose free variables are universally quantified.
- A semantic domain consisting of a non-empty carrier, total function and
  predicate interpretations, equality as identity, and a valuation from
  variables to domain elements.
- Recursive term evaluation and clause satisfaction.
- Definitions/lemmas for free variables, substitution domains/ranges,
  renaming, positions/subterms, and equality of clauses modulo variable
  renaming and literal permutation.
- A written, independently reviewed choice of clause semantics (including
  universal closure), substitution convention, and the exact superposition
  rule being formalized; compare target-rigid matching with ordinary
  standardized-apart unification.

**Proof obligations**

- Evaluation respects structural recursion and arity.
- A clause’s universal-closure semantics agrees with the defined valuation
  semantics.
- **DONE:** a variable renaming with a two-sided substitution inverse preserves
  clause validity in both directions. Checking the finite renaming certificate
  and freshness policy remains an executable M2 obligation.
- **DONE:** substitution application/evaluation lemma: evaluating `t[σ]` under a
  valuation agrees with evaluating `t` under the valuation updated by `σ`,
  under stated freshness/domain assumptions.
- **DONE:** a formal lemma that universal closure entails simultaneous
  substitution instances, with the same substitution reflected across every
  literal of the clause.
- **DONE:** prove clause validity invariant under a substitution with a
  two-sided variable-renaming inverse.
- **DONE:** prove first-order congruence for replacing an equal-valued subterm
  in a literal, both structurally and using an explicit argument slot and term
  path; the clause theorem uses the latter.
- **DONE, partial rule contract:** prove the universally closed parent-clause
  entailment theorem for a proposed simultaneous unifier and explicit target
  argument slot/path. Executable path validation, unifier checking, and
  variable standardization remain outstanding.
- **DONE for prototype contract:** independent renamings are variable-valued on
  all variables of their respective parents, injective on those domains, and
  have disjoint image sets; the supplied common one-step substitution must
  unify the selected terms and is applied to both whole parents. The selected
  source equality is positive with a non-variable left side. Ordered-calculus
  selection/maximality restrictions are deliberately excluded from this
  unordered soundness rule. Independent calculus review and complete executable
  refinement remain open.
- The proposed-unifier checker uses the declared simultaneous one-step
  substitution convention and therefore intentionally does not require an
  occurs check or recursively closed MGU. Cycle rejection is not a soundness
  premise for this prototype rule.
- First-order core now includes universal-clause instance and
  atom/literal/clause substitution-preservation lemmas, plus a small
  ground-source, target-variable superposition-shaped entailment example. It
  proves entailment for that explicitly constrained case. The new theorem lifts
  the semantic argument to universally valid source/target clauses and arbitrary
  clause contexts, but position checking and the certificate bridge remain
  before claiming a general verified checker.
- A separate `superposition_checker.rs` now verifies executable acceptance and
  a semantic soundness theorem for positive ground unit equalities rewriting
  whole unary-predicate unit arguments. It is the first actual checker slice;
  it does not yet cover variable-bearing or multi-literal clauses.
- `variable_superposition.rs` verifies the specific `f(a)=b`,
  `q(X) | p(f(X))` to `q(a) | p(b)` schema, including a model soundness proof
  and rejection of forged partial-substitution/wrong-rewrite conclusions. It is
  still a fixed schema checker, not general superposition replay.

**Acceptance gate**

- These definitions are independent of `mrs-core` data structures and do not
  appeal to MRS tests as semantic axioms.
- Finite executable examples plus quantified lemmas cover constants,
  repeated variables, nested terms, empty clauses, and alpha-renaming.

### M2 — Verify the superposition replay primitives (**PARTIAL**)

**Current status**

- **DONE:** recursive substitution application, executable lookup/copy,
  duplicate-domain validation, general term substitution/evaluation
  correspondence, and a finite proposed-unifier checker (domain uniqueness plus
  post-substitution equality) have Verus postconditions/proofs in
  `first_order_core.rs`.
- **DONE, theorem interface:** `proposed_unifier_certificate_sound` packages the
  exact mathematical premise established by `check_unifier`: duplicate-free
  finite simultaneous substitution and equality of the two instantiated terms.
  The general certificate checker now also postconditions that the source and
  target selected terms are equal after the supplied unifier, that the selected
  target position exists, that the target freshening is applied to that raw
  selected term, and that the selected source literal is a positive equality
  with a non-variable left side. The accepted selected-term equation is exposed
  under explicit semantic aliases for the freshened source equality side and
  the target term at the raw selected path. The relation now includes the
  unifier on both sides: accepted certificates prove equality of the source
  left side and selected target term after freshening and unification. Accepted
  certificates also state the exact source-left term after freshening and
  unification and equate the raw/fresh target terms with their executable-view
  aliases, making these refinements directly composable. A successful target
  position is now proved to survive both the target freshening and common
  unifier, with its final selected term equal to the certificate's semantic
  alias. The remaining bridge is the replayed replacement/resolvent sequence
  into the semantic theorem call.
- **DONE:** define path-based term lookup/replacement, argument-slot literal
  lookup/replacement, and prove evaluation/truth preservation at a selected
  position.
- **DONE:** implement executable term path lookup/replacement and verify their
  results refine the mathematical path operations; malformed child indices and
  paths continuing below leaves fail with `None`.
- **PARTIAL, semantic bridge:** the general selected-position renaming lemma
  now accepts a variable-only-on-the-clause-variables premise and proves that
  the selected argument-slot/path traversal commutes with substitution. An
  explicit wrapper packages this as the executable freshening position lemma.
  Certificate replay now separately checks that the target freshening mapping
  is variable-valued on the selected target literal's variables and exposes
  that as an accepted-checker postcondition. Replay also exposes that the
  selected literal's variables are a subset of its whole target clause's
  variables, matching the collector's whole-clause freshness domain.
  The checker requires raw and freshened path sequences to be identical, but
  the executable certificate has not yet been proved to supply all lemma
  premises end to end; this is not the general checker theorem.
- **DONE:** add executable atom/literal views, refine whole-literal simultaneous
  substitution, and refine selected argument-slot/path replacement. A regression
  exercises a literal with a non-selected argument and rejects an invalid slot.
- **DONE:** add an executable clause vector/view, refine simultaneous
  substitution over every literal, and add clause-level selected literal/path
  replacement. Out-of-range literal indexes and invalid atom slots fail closed.
- **DONE, pointwise replacement contract:** `replace_clause_literal_exec` now
  postconditions that the resulting clause has the same literal count, the
  selected literal is exactly the position-rewritten literal, and every other
  literal is preserved in order. The separate relational lemma records the same
  pointwise shape at the mathematical clause layer.
- **DONE, local work bound:** successful recursive term/atom/clause variable
  collection requires the incoming shared work counter to be at most its limit
  and returns with it still at most the limit. Each visited term and the clause
  traversal charge through the shared counter; cumulative budgets across
  separate collector invocations and other certificate loops remain open.
- **DONE, variable-map acceptance contract:** `is_variable_renaming` now has an
  exact postcondition relating success to the model predicate that every
  variable in the supplied sequence receives a variable-valued substitution
  image; absent bindings and non-variable images both map to failure.
- **DONE, freshening scan postcondition:** successful `check_freshening` now
  directly states that every variable present in its finite input sequence has
  a lookup to a variable term. Its sequence-validity, variable-image, and
  membership guarantees are independent comma-separated `ensures` clauses.
  Chaining implications with `&&` previously nested these guarantees under
  earlier implications, preventing callers from obtaining the intended facts.
- **DONE, freshening representation bridge:**
  `renaming_images_cover_clause_variables` composes the collector's
  `clause_collection_exact` postcondition with the finite renaming-image
  predicate to prove that every model-level clause variable has a variable
  image. `freshen_clause_apart` now obtains the lemma's premises directly from
  the bounded collector and successful freshening scan, without repeating the
  variable-renaming scan. `collected_renaming_covers_selected_literal` lifts
  this to `renames_variables_on` for every literal. The certificate checker
  exposes that property for both parents as independent acceptance
  postconditions. The compatibility wrapper delegates to this same verified
  freshening path. This resolves the finite-map/collector caller blocker;
  the accepted position/unifier and local-soundness bridge is now proved below.
- **PARTIAL:** bounded variable collection and finite freshening checks now
  exist. They reject absent/non-variable mappings, mapped IDs in the avoid set,
  non-injective images, mismatched raw/freshened target paths, and explicit work
  exhaustion. The successful freshening check has a postcondition characterizing
  mappings over the supplied variable list. The bounded collector proves exact
  variable-set membership against `literal_variables(view_clause(...))`; its
  bridge to the parallel executable `exec_clause_variables` set, first-occurrence
  ordering and successful variable-only binding postconditions are proved.
  Cumulative work accounting is completed by the 2026-11-07 audit below.
  Successful freshening also directly guarantees that every
  variable in the supplied list has a variable-valued lookup result.
- **PARTIAL, executable slice:** the step-certificate IR requires independent
  source/target variable maps. It checks bounded freshening and unifier
  conditions, replays the selected target slot/path, forms a binary resolvent,
  and compares ordered literals. Whole-clause substitution now also postconditions
  literal-count preservation and a pointwise correspondence for every literal;
  selected-clause replacement directly postconditions that it changes exactly
  the selected literal and preserves all other literals. The certificate checker now postconditions that
  every variable occurring in either parent is mapped to a variable term by its
  corresponding freshening. The replay-and-conclusion comparison wrapper also
  postconditions that an accepted conclusion's literal sequence agrees with
  executable replay in the mathematical literal view. The specification
  `expected_superposition_conclusion` describes the selected source equality
  removal and rewritten target literal in order, and replay-to-specification is
  proved. The certificate checker rejects before path comparison when
  the aggregate sizes of its parent literal vectors, freshening maps, unifier,
  and raw/fresh paths exceed the work limit, and successful acceptance exposes
  that bound as a postcondition. Duplicate-domain validation rejects before
  its quadratic pair scan when `n²` exceeds the supplied work limit, and
  unifier acceptance exposes that guard. Replay also caps the combined parent
  and conclusion literal counts before materializing standardized clauses and
  its output. A structural traversal additionally caps the aggregate nodes in
  parent/conclusion terms and substitution replacements before replay. This
  earlier status predates the 2026-11-07 audit, which now composes work across
  nested replay and derived DAG nodes. Local semantic soundness and whole-DAG IR
  certification are proved.
- **DONE, semantic proof connection:** the replay refuses target paths that differ
  before/after standardization. `replay_semantic_premises` connects checked
  unifier application and replacement to the theorem. Arbitrary-index parent
  contexts and exact resolvent composition complete accepted-result soundness.
  Comparison modulo additional clause equivalences remains unsupported.
- **DONE, ordered binary-clause contract:** the semantic theorem proves validity
  of the exact concatenation `source-context ++ target-context ++ rewritten
  target-literal`. The current checker compares this literal sequence exactly;
  clause permutation and alpha-equivalence normalization are unsupported rather
  than silently assumed.
- **DONE for the bounded certificate path:** the proposed-unifier checker and
  executable term/literal/clause operations are refined through complete
  superposition replay, including checked standardization-apart. Verified
  examples cover successful and forged substitutions, symbol-shape mismatch,
  duplicate domains, and cyclic RHS terms under the documented simultaneous
  one-step semantics. The checker validates a supplied substitution rather than
  computing an MGU; broader clause-equivalence support and independent review of
  the calculus boundary remain open.

**Deliverables**

- Bounded executable term traversal: variable collection, occurrence checks,
  subterm-at-position, replacement-at-position, and selected-position
  validation. Variable collection, occurrence checks, and hard resource ceilings
  are implemented; cumulative checker-defined work accounting was completed in
  the 2026-11-07 M2–M4 audit below.
- A finite substitution representation with explicit duplicate-key policy,
  lookup, application to terms/atoms/literals/clauses, and a well-formedness
  predicate (including acyclicity or a clearly specified one-step/idempotent
  convention).
- A proposed-substitution checker for the supported syntactic fragment:
  duplicate-free domain, simultaneous application, occurs-check/acyclicity as
  required by its representation, repeated-variable consistency, and a
  fail-closed resource budget. Start by validating supplied unifiers; computing
  complete MGUs is a later optimization, not a requirement for sound replay.
- Standardization-apart and certificate-side conditions: source equality
  orientation, positive polarity, non-variable rewrite side, target literal,
  term path, and any ordered-calculus restrictions selected by M1.

**Proof obligations**

- Each executable traversal refines its recursive specification.
- Applying a substitution preserves the expected syntax and has the stated
  evaluation property.
- A concrete duplicate-domain detector refines the mathematical
  `domain_unique` predicate and rejects ambiguous finite substitutions.
- A successful unifier certificate makes the two selected terms equal after
  substitution, and the same substitution is applied to all required literals
  of both parents.
- A successful one-way match binds pattern/source variables only. For general
  unification, prove the MGU properties and semantic soundness when variables
  from either parent are instantiated and the substitution is applied to both
  parent clauses as specified.
- Failure, budget exhaustion, or unsupported terms cannot return success.

**Acceptance gate**

- Universal proofs are not replaced by bounded enumeration. Bounded enumeration
  is supplementary regression testing only.
- Adversarial lemmas/tests include repeated versus distinct variables, target
  variables occurring below function symbols, variable-to-variable matches,
  cycles/occurs-check failures, and variable-ID collisions before/after
  standardization apart.

### M3 — Prove and implement the superposition checker (**PARTIAL: general replay soundness proved**)

**Current status**

- **DONE:** `superposition_checker.rs` checks and proves soundness for its
  positive ground unit fragment. `variable_superposition.rs` verifies a
  variable-bearing two-literal schema and rejects leaving the non-selected
  target literal unsubstituted.
- **DONE:** both checker modules are run by the pinned Verus verification
  script/CI gate as distinct modules.
- **PARTIAL:** executable term trees, supplied unifiers, non-unit clauses,
  arbitrary selected target paths, whole-clause substitution and conclusion
  construction now exist, with an end-to-end validity-preservation postcondition
  proved via `standardized_superposition_sound`. Still needed: full hygiene and
  cumulative resource refinement, calculus boundary review, comparison modulo
  permitted clause equivalences, broader certificate fixtures, and full
  archived proof-context translation.

**Deliverables**

- A declarative definition of the exact ordinary superposition rule supported
  by the checker: choose a positive source equality, orientation, non-variable
  source side, target literal and term position; standardize parents apart;
  specify whether matching or general unification is used and exactly which
  substitutions apply to each parent; replace the selected target subterm and
  form the resolvent/union of remaining literals. The base rule should use
  standardized-apart unification; a rigid-target variant, if retained, is a
  separately specified restricted rule.
- A central soundness theorem for that exact rule: in every interpretation,
  universal validity of both parents implies validity of the checked conclusion.
- Verified executable replay for superposition certificates, including checks for
  parent roles, selected literals, positions, polarity, orientation, variable
  hygiene, conclusion construction, and exact comparison modulo the explicitly
  permitted clause equivalences.

**Central theorem**

For every interpretation, if both universally closed parent clauses are valid,
then the clause produced by an accepted superposition step is valid. Parent
truth at just one valuation is insufficient when the supplied unifier
instantiates variables.
Prove this from the semantic definitions; do not
encode it as an assumption or restate an implementation guard as the theorem.
The proof must explicitly settle whether target variables may be instantiated
under the selected calculus and ensure that the computed substitution is
applied to all relevant literals of both parents. For standard universally
closed clauses, general standardized-apart unification is expected to be
sound; prove the theorem rather than assume either this expectation or the
current rigid-target policy. If a restricted rigid-target mode is retained,
document whether it is merely a completeness/performance restriction and prove
that every inference it does accept is sound. Any ordering, selection, and
freshness conditions must also be justified by the calculus contract.

**Acceptance gate**

- Positive valid steps and negative forged steps are both covered.
- **DONE for the ground unit fragment:** the checker accepts a correctly
  shaped step and rejects forged predicate/target fields; its executable
  postcondition and local model-soundness lemma verify.
- **DONE for general semantic soundness:** accepted exact replay preserves
  universal validity, including whole-parent substitution and arbitrary positions.
- **DONE for core fixtures:** c502 exercises variable-bearing multi-literal
  replay and target-side bindings; a separate fixture exercises a source-side
  variable binding; both exact accepted and forged-conclusion behavior run in
  the compiled core. Broader adversarial term/renaming corpus, complete
  hygiene/resource refinement, and full c502 proof-context analysis remain.
- The superposition checker is the named primary artifact: the specification,
  proof obligations, executable API, and test suite are all organized around
  accepting/rejecting one superposition step.
- **DONE, local step replay:** `c502_exec_certificate` reconstructs the exact
  archived c27/c39/c502 clauses as executable IR, supplies disjoint parent
  freshenings and a unifier that maps target variables to source-side terms,
  rewrites the selected nested occurrence, and compares the full ordered
  conclusion. `executable_c502_certificate_example` accepts the step and rejects
  a forged conclusion; accepted replay's semantic postcondition proves validity
  preservation. The exact source clauses remain archived in the fixture; the
  verified regression uses a manually encoded executable certificate rather
  than parsing that TPTP fixture.
- **DONE, target-variable binding:** this archived replay binds standardized
  c39 variables from the target parent and applies the substitution to both
  complete parent clauses before the selected rewrite. In particular, c27's
  surviving `X2 = X1` and predicate context become `X2 = X5` and
  `~contains_slb(X0,X2)` exactly as in c502.
- **DONE, source-variable binding:** a separate positive certificate binds a
  freshened source equality variable to a ground target subterm and replays the
  resulting exact conclusion. The central accepted-replay postcondition applies
  to this case as well.
- **PARTIAL (2026-11-13):** retain the complete nine-node TSTP ancestor slice
  for c502 and exercise `check_tptp_step` on its exact `c27`, `c39`, and `c502`
  nodes. The full stdout's source hash and extracted line numbers are recorded.
  This verifies the c502 local inference only; the FOF NNF/skolemisation/CNF
  ancestry is parsed but not checked by the Verus IR, and c502 is not the empty
  root of the complete refutation.
- **SCOPE DECISION (2026-11-19):** retain the source-to-c27/c39 ancestry as a
  clearly trusted input boundary for this bounded checker. The verified result
  is the local c502 step only; it is not full SWV406+1 proof certification. The
  full archived proof also uses AVATAR/SAT rules outside the verified whitelist.
  Reopen this item only when expanding the supported transformation/SAT scope.
- **DONE, source-variable substitution fixture:** the compiled runtime regression
  accepts a step whose unifier binds a standardized source variable to a target
  ground term. Equivalent conclusion literal permutations and alpha-equivalence
  remain unsupported.
- Mutate the checker to apply a unifier to only the selected term/literal while
  leaving other parent literals untouched; show that the refinement or
  semantic soundness theorem fails. Separately confirm that merely removing an
  optional rigid-target restriction does not invalidate the general
  whole-clause soundness theorem. These mutation checks are diagnostic, not a
  replacement for theorem review.

### M4 — Wrap the verified step checker in proof-DAG validation (**PARTIAL — DIFFICULT**)

**Current status**

- **DONE, fail-closed preflight:** `check_dag_structure` rejects graphs over
  the node/input limit, aggregate parent-edge and literal limits, and aggregate
  clause-term structure limit, including each superposition certificate's
  clauses, substitutions, and paths. It requires exactly two parent edges for
  superposition, checks parent references are in-range and topologically
  earlier, rejects unsupported node shapes, and runs the verified local checker
  for each superposition. The legacy preflight returns `Unknown`; certification
  is provided separately by `certify_dag`.
- **DONE, conditional semantic theorem:** induction over topologically ordered
  nodes proves validity from valid inputs given `local_node_entails_from_parents`
  for every inference node; an empty root then implies unsatisfiability.
- **DONE:** `check_dag_superposition_step` binds source/target/conclusion to cited
  nodes, runs verified replay, and proves `local_node_entails_from_parents`.
  The local contract uses universal validity, matching the induction hypothesis.
  Mutation gates reject skipping replay and ignoring the cited source parent.
- **DONE, whole-DAG semantic acceptance:** `certify_dag` validates every node via
  `validate_dag_node`, whose independent postcondition exposes exact input
  membership, topological references and universal local entailment. The loop
  preserves `validated_dag_node`; `validated_dag_has_no_model` invokes induction
  and constructs a total valuation in the nonempty carrier to contradict the
  empty root. `Certified` implies no model of the supplied IR input clauses,
  without semantic preconditions or interpretation arguments at the API.
  Four new verifier-negative mutations and compiled DAG regressions pass.
- **DONE, nullary resolution DAG integration:** complementary 0-ary predicate
  pivots (left positive, right negative) are proved sound;
  `check_nullary_resolution` validates bounded inputs, this oriented polarity,
  pivot symbol and exact ordered resolvent construction. Runtime
  regressions cover valid, wrong-pivot, forged-conclusion, out-of-range and
  exhausted-budget certificates. `Resolution(lp, rp)` stores the two pivot
  indices directly in the node kind. `check_dag_resolution_step` proves local
  entailment from accepted replay; `supported_inference` generalizes the DAG
  induction without reconstructing rule-specific premises inside it.
  Compiled `p, ~p -> empty` and `p | q, ~p, ~q -> q -> empty` graphs certify
  without empty input clauses. Forged context deletion, duplicate-pivot deletion,
  wrong symbols, wrong orientation, self-parent and invalid pivot regressions
  fail closed. Mutations reject skipped replay, wrong checked conclusion and
  omitted oriented polarity.
- **DONE, root ancestor closure:** certification now runs a bounded reverse
  topological traversal from the root and rejects every supplied node outside
  its dependency closure. Initialization, parent-edge traversal and final
  coverage validation share the explicit work counter; exhaustion is
  inconclusive at the closure API and cannot lead to certification. Runtime
  regressions cover a disconnected but otherwise valid input leaf and
  zero-budget exhaustion.
- **PARTIAL, phase budget partition:** `certify_dag` reserves disjoint portions
  one caller-owned work counter through structural preflight, root-closure
  checking and per-node replay rather than reserving replenishable phase shares.
  The 2026-11-07 completion audit confirms exact cumulative use of the checker-
  defined units across those phases and nested helpers.
- **DONE, within-node composition:** `validate_dag_node_with_work` charges
  parent-edge checks, node structure, cited-parent comparisons and local replay
  on the same caller-owned meter. No nested replay helper resets it.
- **DONE, repeated input-membership comparisons:** both structural preflight and
  per-node validation charge the node clause and each candidate input clause
  before every exact leaf-membership comparison. A runtime regression exercises
  three candidates, proves the exact 15-unit threshold, and fails at 14; a
  compiled mutation that removes the repeated node-clause charge is rejected.
  This closes the repeated input-membership comparison undercount; the full
  comparison and nested-replay audit is recorded below.
- **DONE, adversarial hygiene/position runtime cases:** standardized parent
  variable-ID collision is explicitly rejected; malformed descendant paths,
  mismatched raw/fresh paths, out-of-range atom slots and forged conclusions
  are also runtime-tested. A compiled mutation that removes the target-side
  standardization-apart freshness check fails the collision case. This is
  targeted hygiene/position coverage; the resource meter is completed below, while
  a broader adversarial corpus remains open.
- **DONE, parent and comparison charges:** superposition DAG replay charges the
  node and cited parent structures before replay, then passes the remainder to
  `check_superposition_and_replay`. Resolution replay similarly charges the
  node and both parent structures before exact replay. Every exact structural
  comparison now charges both operands on each invocation, with a dedicated
  structural-preflight cutoff and compiled mutation.
- **DONE, zero-share fail-closed guard:** if integer budget partitioning would
  assign no work to a node, `certify_dag` returns `Unknown` before validation.
  Runtime cases exercise zero-work exhaustion and non-certification.
- **DONE, bounded closure regression:** the runtime suite asserts the exact
  closure work threshold for a one-node root graph: budgets below the complete
  traversal return `None`, and the exact complete budget returns `Some(true)`.
- **DONE, strict connected-graph regression:** a complete `p, ~p -> empty`
  proof certifies; appending an otherwise-valid unrelated input node is rejected;
  removing it restores certification. This directly exercises the runtime
  regression used by the root-closure mutation gate.
- **Remaining:** production TPTP-to-IR validation and broader supported-rule
  fixtures remain separate gates. M4 is still partial for those integration and
  coverage obligations, not for cumulative work accounting.

**M4 resource-accounting completion (2026-11-07):** the exact cumulative work audit
supersedes the earlier phase-partition, within-node, and remaining-accounting notes
above. The gate is complete in checker-defined work units; it is not an
instruction-level cost model.

**Deliverables**

- A finite proof graph model with input leaves, inference nodes, parent IDs,
  root selection, and an explicit input problem.
- A verified DAG/parent-closure traversal (or a decreasing topological-order
  certificate checker) that rejects missing parents, cycles, disconnected or
  forged leaves, duplicate/ambiguous IDs, and a non-empty claimed root.
  **DONE:** root ancestor closure is explicitly checked; disconnected nodes are
  rejected and work exhaustion cannot certify.
- A verified dispatcher that invokes the superposition checker for every such
  node. Any other inference rule is unsupported and returns `Unknown` until
  separately specified and verified.
- A three-way result contract: `Certified`, `Rejected`, `Unknown`; only
  `Certified` follows from complete checks, and unsupported rules/limits yield
  `Unknown`.

**Proof obligation**

Induction over the verified DAG establishes that every certified node is
entailed by the original input; therefore a certified empty-clause node proves
the input unsatisfiable. Clarify the theorem/conjecture-negation pipeline: the
checker certifies the actual clause problem it receives, and any preprocessing
or negated-conjecture transformation must be either part of this verified
front-end or a separately justified premise transformation.

**Acceptance gate**

- Test small complete TSTP proofs and malformed/mutated variants, including
  missing parent, wrong parent, changed conclusion, wrong root, forged leaf,
  cycle, unsupported rule, and resource cutoff.
- Every unknown/rejected outcome suppresses certification in the caller.

### M5 — Integrate the verified superposition checker with MRS (**PARTIAL: implementation complete, verified input boundary remains DIFFICULT**)

**Current status**

- **Superseded prototype baseline:** originally no Rust code called the
  Verus-verified executable. `mrs-proof-kernel` handles
  full parsed FOF/CNF TSTP proofs and many transformations; the current Verus
  IR handles bounded clauses, superposition and nullary-predicate resolution.
  A direct replacement would either reject supported kernel cases or risk
  claiming more coverage than the Verus checker establishes.
- The Rust strict kernel already independently accepts the archived c502
  inference as an ordinary whole-parent syntactic superposition instance. The
  Verus core now also accepts its manually constructed local IR certificate.
  Neither result means the archived TSTP proof passed through a production
  adapter.
- Implementing an adapter in Rust alone would remain a trusted bridge. The
  initial safe integration target must be shadow/differential reporting only;
  it cannot upgrade the kernel's theorem verdict until original proof data is
  losslessly decoded and verified or the adapter is separately refined.

**Deliverables**

- A canonical, versioned interchange format for supported proof steps, with
  bounds on bytes, nodes, term depth, arguments, literals, variables, parents,
  and traversal work.
- **PARTIAL, design contract:** the root Verus IR currently uses only numeric
  symbol/variable IDs and the bounded constructors declared in
  `supported-rules.json`; its checker validates the semantic data after
  decoding. No byte-level protocol/schema or production lowering exists yet.
- Parsing and decoding that preserve every construct relevant to the checking
  theorem. Preferred: parse the original TSTP/proof IR inside the verified
  checker for its initial supported subset. Otherwise provide a separately
  verified refinement bridge from MRS AST to verified IR.
- A production adapter that calls the compiled verified superposition checker,
  handles
  process errors/timeouts as `Unknown`, and records tool/build/version
  provenance in telemetry.
- An explicit rollout mode: shadow/differential first, opt-in certification
  second, default only after the gates below.

**Acceptance gate**

- Actual archived proof artifacts (including c502) traverse the production
  adapter; the test does not hand-construct an already-trusted verified IR.
- Mutations at the serialized-input boundary cannot be silently dropped or
  reinterpreted into acceptance.
- The same executable artifact whose Verus proof passes is the artifact used in
  certification; record its hash and verification build identity.
- On Verus crash, version mismatch, timeout, parse error, panic, resource bound,
  or protocol violation, return `Unknown` and suppress theorem output.
- Existing strict kernel remains an independent secondary checker through the
  initial rollout. Disagreement blocks certification and is retained for
  diagnosis; agreement alone is not described as a formal proof.

### M6 — Expand beyond the superposition checker (**PARTIAL**)

**Current status**

- **DONE, verified inference families:** universally closed nullary-predicate resolution,
  exact-atom resolution, standardized-apart first-order binary resolution with unifier,
  unary equality resolution (reflexivity resolution), first-order clause factoring,
  positive equality factoring, subsumption resolution (contextual literal elimination),
  clause weakening, demodulation (unit equality rewriting), clause instantiation,
  clause condensation, equality reflexivity, equality transitivity, equality symmetry, clause excluded middle, equality congruence, and clause tautology are specified, proved sound for universal validity preservation,
  have bounded exact executable checkers, and are dispatched in the verified proof DAG with wire v1 protocol decoding.
- **DONE, bounded unit-equality demodulation:** each discovered rewrite is
  expanded into a binary node and checked independently. The 14-case indexed
  corpus now includes a two-equality chain with an exact seven-node assertion,
  raw fixture hashes, and a mutation that removes the final rewrite. Discovery
  remains bounded to at most six rewrites, 128 states, and 50,000 comparisons.
- **NOT IMPLEMENTED:** broader equality simplification/rewrite traces, AC
  reasoning, formula/proof transformations, AVATAR/LRAT, and additional rules.
  These remain separate formalization projects, not an open TODO for the
  current bounded unit-demodulation slice.

Only expand after M1–M5 are stable. Each family gets a written rule contract,
semantic theorem, verified executable replay, positive/negative mutations,
archived cases, and a versioned support declaration.

1. **Additional clause inference:** resolution, factoring, equality resolution,
   equality factoring, subsumption resolution, weakening/condensation, with
   precise set-versus-multiset and variable-renaming semantics.
2. **Equality simplification:** ground equality normalization, demodulation,
   unit rewriting and recorded rewrite traces. Prove orientation/position and
   every intermediate state; resource exhaustion is `Unknown`.
3. **Associative/commutative reasoning:** first define the equivalence relation
   and what an AC unifier/match means, then prove replay soundness and the
   applicable variable conditions. Do not inherit the prover’s AC matching
   algorithm by assumption.
4. **Formula/proof transformations:** NNF, Skolemization, CNF/Tseitin
   definitions, instantiation, existential generalization, and other currently
   supported non-clausal rules. Keep freshness, quantifier scope, and introduced
   symbol provenance explicit.
5. **AVATAR/CWA certificates:** split coverage, branch assumptions, SAT/LRAT
   traces, branch roots and roll-up. Treat the SAT proof checker as a distinct
   verified/refined component and prove certificate closure across branches.
6. **Additional TSTP dialect/rules:** add only when a rule’s semantics and
   input representation are specified. Unsupported dialect/rule forms remain
   visibly inconclusive.

### M7 — Release, audit, and maintain the assurance case (**PARTIAL — DIFFICULT**)

**Current status**

- **DONE, documentation slice:** `ASSURANCE.md` records the current bounded
  claims, trusted computing base, unverified adapter boundary, and re-audit
  triggers. `supported-rules.json` declares current verified slices and limits.
- **DONE, CI audit slice:** `verify.sh` runs `mrs-tools audit-verus-source`, which fails
  on unreviewed `assume`, `admit`, `external_body`, and verifier-allow escapes.
- **DONE, evidence slice:** CI stores the verification log, including source
  commit, Verus binary SHA-256, Rust toolchain, verifier version, and per-module
  proof output.
- **DONE, mutation gates:** `verify.sh` enforces 58 verifier-negative mutations
  and fifty compiled-runtime mutations; this is a targeted set, not a
  complete threat-model proof.
- **DONE, no-cheating self-test:** each module is checked with Verus
  `--no-cheating`, and the mutation gate injects an
  `#[verifier::assume_specification]` probe and requires that strict option to
  reject it. Broader escape-hatch and ignored-module audits remain part of M0.
- **PARTIAL, reproducibility gate:** `mrs-tools verus-runtime-check` compiles the checked
  Verus core twice and requires byte-identical executable hashes before
  running the fixtures. This currently establishes same-host reproducibility,
  not cross-host or release-artifact determinism. The new CI job builds on two
  independent Ubuntu 24.04 runners and compares the runtime plus evidence
  sidecar; no successful result from that job is yet recorded.
- **DONE, pinned artifact provenance slice (2026-11-11):** verification and
  runtime-build commands reject Verus version/toolchain drift; the runtime
  sidecar records verifier, source and artifact hashes, pinned toolchain,
  support manifest and exact compile flags. This is stronger build identity,
  not cross-host reproducibility.
- **DONE, per-call support-manifest slice (2026-11-13):** `ShadowReport` carries
  the supported-rule/limits JSON, exact manifest-source SHA-256, and build
  sidecar SHA-256. The bridge checks that the bounded sidecar names the actual
  artifact hash and fails closed if its manifest copies disagree. This metadata
  comes from the trusted build sidecar; it is not part of the IR soundness proof.
- **TODO — DIFFICULT:** expand beyond the current fourteen-case corpus (six
  hand-authored cases, one synthetic MRS proof, three MRS-generated proofs from
  real TPTP inputs, and four archived Prover9 proofs) to a representative
  archived positive corpus, and obtain independent theorem review. The complete
  Leo-III THF and SPASS 3.9 `SYN343-1` archives are negative-only fail-closed
  regressions. Cross-host artifact reproducibility also remains open.

**Deliverables**

- CI gates for Verus verification, mutation-negative checks, supported proof
  corpus, formatting, and deterministic build/hash recording.
- A machine-readable list of certified rules and limits emitted with each run.
- An assurance note listing definitions/theorems, verified functions, trusted
  tools, unverified adapters, assumptions, unsupported cases, and known
  limitations.
- A re-audit policy: a semantic theorem, verifier version, IR format, rule
  implementation, or trusted bridge change invalidates affected historical
  certification totals until rechecked.

**Default-enable gate**

- The initial supported corpus is accepted/rejected exactly as specified and
  all archived soundness regressions—including c502—behave correctly.
- No mutation in the threat model produces a certified result.
- Every feature outside the verified whitelist fails closed.
- Proof reviewers independently inspect the definitions and central soundness
  theorems; automated verification success is necessary, not sufficient review.
- The formal checker is integrated into the actual certification path and its
  binary/source provenance is reproducible.

## Cross-cutting test and review strategy

For every inference rule, retain both sides of the boundary:

- valid positive certificate(s), including renaming/permutation variants;
- forged conclusion, wrong parent, wrong position, invalid polarity/orientation;
- target-variable-binding cases on both sides: sound whole-clause MGU instances
  must be accepted where the rule permits them; genuinely invalid partial
  substitutions must be rejected;
- explicit semantic decision for disputed rule side conditions, independently
  reviewed rather than inherited from the producer, kernel, or existing docs;
- resource and malformed-input cases that must return `Unknown` or `Rejected`;
- archived real proof nodes plus minimized synthetic cases;
- mutations that remove one guard or alter one premise, to establish that the
  acceptance result depends on the intended checks.

Use the existing strict Rust kernel and external proof tools as differential
oracles during development, never as axioms for the Verus semantic theorems.
Keep bounded testing distinct from unbounded universal proof obligations.

## Initial supported-core target

**Status: PARTIAL.** The list below is the intended first release target. The
general local superposition checker now accepts bounded supported executable
certificates, including c502, but equivalence normalization, exact cumulative
resource accounting, full fixture decoding and the production interchange
boundary remain.

The first meaningful release target is a **verified superposition step checker**.
It does not need to verify an entire prover proof DAG to demonstrate the core
claim. Its intended supported input is:

- two already-lowered first-order clauses with predicates, equality, literals,
  and universal-closure semantics;
- an explicit certificate naming the source equality/orientation, target
  literal/position, and proposed unifier;
- standardized-apart parents and whole-clause substitution semantics;
- recomputed conclusion equality modulo only proved variable-renaming and
  literal-order equivalences; and
- bounded syntax/certificate sizes with fail-closed `Unknown` behavior.

**Implemented slices:** the ground unit checker and fixed variable schema remain
separate smoke-test modules. The general executable replay supports bounded
recursive terms, supplied substitutions, multi-literal clauses and arbitrary
selected positions, with exact ordered conclusion comparison and a universal
validity-preservation theorem. It does not yet accept literal permutation or
alpha-renamed conclusions or parse archived fixtures. Its accepted replay now
shares the audited checker-defined cumulative work meter across helper traversals.

The source implementation is broader than the Verus track: the MRS strict Rust
kernel parses TPTP and checks many rules, but it is independently implemented
and not covered by these Verus proofs. Keep the two coverage claims separate
until the M5 adapter is implemented and its trust boundary is addressed.

The first end-to-end proof-DAG/refutation checker is a follow-on milestone that
uses this verified step checker and adds validated input leaves, parent closure,
and empty-clause root checking. Explicitly defer AC superposition,
demodulation, ordered-calculus side conditions until specified, Skolemization/
CNF proof transformations, other inference rules, AVATAR/LRAT,
satisfiability/model claims, and unrestricted full TSTP.

## Immediate next tasks

- [x] Pin Verus/toolchain and add the verification script plus CI workflow (M0
  partial; fresh installation and all-module verification reproduce in a
  detached clean worktree; the recursive source audit requires every formal
  `.rs` module in `verify.sh`, and the `--no-cheating` gate rejects
  verifier-recognized escape hatches, including a negative self-test for
  `assume_specification`; representative-corpus and broader mutation gates remain
  open under M7).
- [x] Implement and verify the restricted ground unit-superposition checker,
  soundness lemma, and forged-field examples (M3 partial).
- [x] Preserve the archived c502 clauses as a fixture and verify a manually
  encoded local whole-parent superposition certificate; fixture parsing and full
  proof translation remain open.
- [x] Specify the prototype's unordered superposition rule and required
  freshness conditions in `RULE_CONTRACT.md` (M1; the production calculus
  boundary still needs independent review).
- [x] Add a proposed finite-unifier checker that requires a duplicate-free
  domain and equal terms after simultaneous substitution (M2 initial slice).
- [x] Exercise positive/negative unifier certificates, including duplicate
  domains, wrong instances, and cyclic RHS terms under the explicit one-step
  policy. This is evidence for the supplied-substitution checker, not MGU
  computation or an occurs-check theorem.
- [x] Finish constructor-wide executable/model refinement for the supported
  recursive terms, positions, replacement, and standardization-apart (M2). The
  collector-exactness to model-variable freshening bridge composes with the
  executable scan, and accepted certificates expose the domain-restricted
  renaming premise for every parent literal. The semantic position/resolvent
  soundness bridge is proved.
- [x] Complete exact cumulative resource accounting across nested replay
  helpers, repeated comparisons and derived replay (M2–M4). The DAG meter is
  caller-owned from structural preflight through closure and every derived node;
  nested replay helpers share it. The audit covers per-operand repeated comparison
  charges, input-candidate scans, fallback scans, all supported local rule paths,
  and compiled charge-removal/counter-reset mutations. Exactness is in
  checker-defined work units, not machine instructions.
- [x] Establish a shared local work counter within freshening validation for
  domain uniqueness, binding lookups/copies, avoid scans and injectivity checks;
  accept at 4 units and reject at 3, with a compiled mutation that removes the
  lookup charge. These operations are included in the completed cumulative
  checker work-unit audit above.
- [x] Extend that counter through clause-variable collection, coverage/membership
  scans, and source/target freshening in both superposition preflight and replay.
  The one-variable clause case accepts at 21 units and fails at 20 after metered
  freshening materialization; compiled mutations omitting literal-iteration or
  materialization work must fail that boundary regression. Replay substitution
  of both freshened parents also shares a counter (12 units accepted, 11 rejected),
  with a compiled mutation guarding the source-parent substitution charge. Replay
  replacement, conclusion assembly and exact comparison share the counter as well;
  the structural charges accept at 23 and fail at 22, with separate compiled
  mutants for each removed phase charge.
- [x] Add targeted adversarial unifier and hygiene regressions. Occurs-check is
  not needed for the declared simultaneous one-step substitution semantics; it
  is not an M2 soundness gate.
- [x] Meter preflight path-sequence equality and selected target subterm lookup;
  test the 4/3 and 5/4 cutoffs and compile mutants that remove those charges.
- [x] Charge both the DAG input leaf and each candidate input clause on every
  repeated exact membership comparison in structural preflight and per-node
  validation; test the exact cutoff and a runtime mutation (M4 local accounting).
- [x] Turn standardized-apart variable collisions and malformed/mismatched
  selected paths, bad slots, and forged conclusions into executable runtime
  rejection cases. The disjoint superposition control is accepted; a target map
  colliding with a source-fresh variable is rejected, and a compiled mutation
  omitting the source-image avoid set in certificate validation and replay is
  required to fail that exact regression.
- [x] Exercise the proof-DAG duplicate-node-ID rejection path with an otherwise
  valid refutation: changing one input ID to collide is rejected, and restoring
  the unique ID certifies again. The structural loop already proves ID
  uniqueness; this adds a direct runtime boundary regression.
- [x] Specify and prove recursive term substitution/evaluation and lift it to
  atom/literal/clause preservation under total interpretation/valuation domains
  (M1 semantic foundation).
- [x] Connect accepted replay end-to-end to the existing general ordinary
  superposition soundness theorem and extend the checker beyond ground-unit
  clauses (M1–M3). `accepted_replay_preserves_validity` composes the checked
  premises and arbitrary-index contexts with the general semantic theorem.
- [x] Prove the general replay constructor's exact ordered resolvent shape and
  expose equality with `expected_superposition_conclusion` on successful
  replay. This connects the executable construction and conclusion comparison;
  the selected-path/unifier-to-semantic-premise connection is now proved.
- [x] Prove that a successful explicit term position remains valid after an
  arbitrary simultaneous substitution and that the selected term is transformed
  by that substitution. This removes the false assumption that position
  preservation requires variable-only renaming; the lemma is now lifted through
  atoms and polarity-preserving literal substitution. Certificate-to-theorem
  composition is now proved.
- [x] Expose certificate source/target term aliases on successful checker
  acceptance, including the freshened source equality argument, the raw target
  occurrence, and its unifier instance. These postconditions connect executable
  selected-term and freshening facts to their mathematical expressions.
- [x] Compose the successful-position substitution theorem with accepted
  certificate premises, exposing the selected target occurrence after both
  freshening and the supplied unifier.
- [x] Prove that replacing the instantiated selected occurrence with the
  identically instantiated source right side is structurally defined for every
  accepted valid position, by lifting path stability and replacement existence
  through atom slots.
- [x] Prove pointwise term replacement commutes with simultaneous substitution
  along a valid path, then lift this equality through predicate/equality atom
  slots and literal polarity. General certificate acceptance now exposes the
  semantic selected occurrence and successfully constructed rewrite as explicit
  postconditions. Parent-context/resolvent theorem composition is now proved.
- [x] Expose the accepted rewritten literal itself in the semantic views of the
  certificate source equality and target clause, so the right-side instantiation
  used by executable replay is tied to the theorem-facing selected literal.
- [x] Refine the source equality's right-hand side through executable freshening
  and unifier replay to the theorem-level `certificate_selected_source_right`
  term.
- [x] Add a semantic-context split lemma for any accepted exact resolvent
  sequence, exposing the non-equality source context and non-selected target
  context lengths. `parent_context_facts` and explicit index witnesses now
  connect these contexts to the exact conclusion.
- [x] Prove that each parent-context concatenation is a subsequence of the
  exact executable conclusion and compose that decomposition with clause
  validity to invoke the general semantic superposition theorem. Explicit index
  witnesses transfer both contexts and the rewritten literal to the conclusion.
- [x] Prove the clause validity disjunction principle for context concatenation
  under universal valuations, and add an executable-refinement lemma that a
  successfully replayed literal replacement is defined in the mathematical
  target literal after whole-literal substitution.
- [x] Derive exact rewrite-term agreement from the accepted source equality's
  executable RHS mapping. (Replacement existence is covered by the checker
  postcondition; semantic clause entailment is now proved.)
- [x] Prove the singleton rewrite consequence from positive source and target
  unit clauses for the ground identity-unifier case. This confirms the local
  semantic basis, but does not yet handle non-empty contexts or checked
  substitutions.
- [x] Prove clause validity invariant under a bijective literal-position
  permutation, and provide an exact equality between selected-literal-update
  and prefix/rewritten-literal/suffix resolvent encodings. This discharges the
  calculus's sequence-order conversion without assuming clause order is
  semantically significant.
- [x] Postcondition the exact binary resolvent literal count from successful
  replay (`source width - selected equality + target width`) to make the
  constructor's structural relation explicit.
- [x] Prove the sequence identity for deleting one indexed source literal and
  reinserting the target clause with one selected literal rewritten (the
  rewrite's contents are abstracted in this width/decomposition helper).
- [x] Connect the fully replayed resolvent to `standardized_superposition_sound`
  and prove `local_node_entails_from_parents` for a successful DAG step. This is
  discharged by `accepted_replay_preserves_validity` and the executable
  `check_dag_superposition_step`. The local contract now correctly consumes
  universally valid parent clauses, rather than parent truth at one valuation.
  Whole-DAG acceptance-loop integration is now proved by `certify_dag`.
- [x] Add a verifier-negative mutation that omits the rewritten target clause
  from the executable resolvent builder; the central constructor postcondition
  makes Verus reject the mutation.
- [x] Define universally closed nullary-predicate resolution soundness and a
  bounded executable checker that reconstructs the exact ordered resolvent.
  Standalone and DAG regression cases exercise positive and forged steps.
- [x] Compose accepted resolution replay with local DAG entailment and the
  generic induction, certifying nontrivial empty-root IR refutations with
  nullary-predicate resolution. Production TPTP integration remains open.
- [x] Require every proof-DAG node to be in the root's ancestor closure, with
  bounded traversal work and rejection/inconclusive runtime regressions (M4).
- [x] Encode the exact `SWV406+1:c502` parents/conclusion as a verified local
  certificate; establish that the whole-parent substitution is consistent and
  the conclusion is entailed by the proved superposition theorem (M3).
- [x] Parse and translate archived c27/c39/c502 through the interchange adapter
  and accept its local step. Full MRS archived proof-context certification
  remains open because the fixture contains only those three clauses; the
  separate Leo-III THF archive is a fail-closed negative, not certification
  (M3/M5/M7).
- [x] Decide the initial interchange boundary and integrate the compiled checker
  with the strict kernel/ProoVer as shadow and opt-in trusted-adapter dual-check
  APIs (M5 architecture implementation). Verified input refinement and default
  enablement remain open.

- [x] Run verifier-negative mutations omitting substitution, ignoring polarity,
  replacing selected-position lookup, dropping replayed context, skipping local
  or DAG replay, bypassing cited parents/conclusions, and forging DAG structural
  guards. The compiled-runtime root-closure mutation is also required to fail.
  Broader corpus and threat-model coverage remain open under M7.
- [x] Make the TPTP 10 type-declaration guard a dual-check integration regression
  for all five parser roles, in both problem and proof inputs. The formal report
  must remain `Unknown` and the opt-in gate must not certify any of the ten cases;
  typed syntax remains unsupported.
- [x] Add a machine-readable supported-DAG smoke corpus and formal-CI harness for
  four complete TPTP proof artifacts, requiring strict-kernel and Verus
  certification plus exact node counts. Per case, reject a forged nonempty root,
  a wrong existing cited parent, an unsupported rule, and an otherwise-valid
  disconnected input. The corpus is explicitly not represented as archived
  competition coverage; broader corpus and threat-model coverage remain open
  under M7.
- [x] Require verification/runtime-build commands to match the pinned Verus
  release and effective Rust toolchain, use the verification gate's SMT limit
  for runtime compilation, and record verifier identity, exact flags, artifact
  provenance, and the accurate verified/unverified boundary in the sidecar.
  Unit tests reject version/toolchain drift and guard the wire-decoder claim.
- [x] Include the machine-readable supported-rule/limits manifest and its
  identity in every report from an invoked checker. Reject missing or mismatched
  artifact sidecars; a positive fake peer without evidence cannot certify.
  Label the sidecar as trusted build metadata, not theorem evidence. Adapter
  preflight `Unknown` reports precede runtime evidence.
- [x] Add an archived full THF TSTP solution as a negative-only fixture; require
  fail-closed `Unknown` before lowering on its unsupported type declarations.
  It does not expand the accepted proof corpus.
- [x] Add an MRS 0.3.0-generated complete CNF Horn-chain refutation as a fifth
  end-to-end corpus case. It exercises function-bearing first-order resolution
  across multiple intermediate clauses and the existing per-case adversarial
  mutations. This is generated regression coverage only; archived positive
  proof coverage and independent theorem review remain open.
- [x] Generate complete proofs with MRS 0.3.0 from the real TPTP v10.0.0
  `PUZ001-1`, `PUZ001-2`, and `SYN343-1` CNF problems. Retain the original
  problem files and problem/proof SHA-256 values, and add all three proofs to the
  strict/Verus dual-check corpus with the existing per-case mutations. This is
  real-input generated coverage, not archived output from independent provers.
- [x] Add the complete public Prover9 2026-6A `SYN343-1` TSTP solution as a
  first archived positive corpus case. Pin the source URL, proof/problem hashes,
  archive and vendored problem releases, and exact node count; require strict and
  Verus dual certification plus forged-root, wrong-parent, unsupported-rule and
  disconnected-input mutations. Support only restricted outer-universal FOF
  proof clauses and clause-preserving `clausify`; problem input remains CNF.
  This is one archive-derived fixture, not representative competition coverage,
  verified TPTP lowering, or completion of independent theorem review.
- [x] Add the public Prover9 2026-6A `PUZ001-1` refutation as a second archived
  positive corpus case. Pin both raw-archive and normalized-fixture hashes and
  exercise strict/Verus dual certification plus the same four per-case mutations.
  Allow only bounded alpha/literal-permutation normalization of resolved clauses
  before encoding the exact wire resolvent; charge it to the shared certificate
  search budget and independently check the original TSTP proof in the strict
  kernel. This remains trusted bridge logic, not a representative archive or a
  verified TPTP lowering.
- [x] Add the public Prover9 2026-6A `PUZ001-2` equality refutation as a third
  archived corpus case. Pin raw and normalized proof hashes, the source URL,
  problem hash/releases, and 42-node count. Exercise the existing four mutations.
  Add narrowly checked `copy` equality symmetry and `paramod` alias normalization
  to verified replay, with literal-order comparison charged to shared discovery
  fuel. This remains trusted adapter logic, not complete TPTP lowering or a
  representative multi-prover archive corpus.
