# Verus superposition checker

The cross-project [guarantee audit](../../docs/reference/formal-guarantees.md)
and [formal roadmap](../../docs/research/formal-assurance-roadmap.md) distinguish
machine-checked IR theorems from ordinary kernel checks and trusted TPTP input.
The main core uses arbitrary semantic carrier **`D`** with nonempty `ISet<D>`
domains; interpretation, substitution/equality, all local replay and the DAG
certifier are generic. No numeric/countability or `Copy`/`Clone`/Rust `Eq`
restriction is assumed. Syntax identifiers remain `u64` and model values are
ghost-only; the wire host instantiates `int` without model-valued inputs.
Opaque enum and integer-set carriers have semantic proofs and compiled runtime
regressions. The earlier `Set<u64>` and subsequent `ISet<int>` steps are recorded
by the [initial audit](../../docs/reports/audits/formal-guarantees-2026-11-21.md)
and [generic follow-up](../../docs/reports/audits/arbitrary-carriers-2026-11-21.md).
Direct generic semantics needs no unproved countable-model transport and does
not establish end-to-end TPTP fidelity or verify the compiler/erasure TCB.

## TPTP interchange and MRS integration

The compiled checker now exposes bounded wire v1 for local steps and complete
proof DAGs. `mrs-proof-kernel::verus` and `mrs-proover::strict` provide opt-in
shadow and dual-check APIs; a CLI example and formal-CI integration tests run
actual parsed supported proof artifacts, the fourteen-entry corpus in
`fixtures/supported-dag-corpus.tsv`, and the archived c502 local-step fixture
through the artifact. Each corpus entry also has wrong-parent, unsupported-rule,
disconnected-input, and forged-root negative variants. The corpus contains six
hand-authored smoke proofs (including exact anonymous input leaves and a
multi-step unit-demodulation chain), one
synthetic MRS 0.3.0 Horn-chain proof, and three
MRS 0.3.0 proofs generated from real TPTP v10.0.0 problems: the 28-node
`PUZ001-1` Dreadbury Mansion refutation, five-node `SYN343-1`, and 30-node
`PUZ001-2` equality refutation. `PUZ001-1` has one literal-order normalization
at `c54`; `PUZ001-2` expands a symmetric source equality into an explicit
symmetry node before superposition, and exercises equality resolution,
demodulation and subsumption resolution. It also includes complete public
Prover9 2026-6A archive proofs for `SYN343-1`, `SYN052-1`, `PUZ001-1`, and
`PUZ001-2`. `SYN052-1` exercises a `copy` step that the adapter lowers to the
verified clause-condensation rule.
Their metadata names TPTP v9.3.1; the strict/Verus gate checks them against the
vendored v10.0.0 problem fixtures using restricted FOF-clause proof input. The
`PUZ001-1` proof exercises resolution-order normalization; the equality proof
also covers Prover9 `paramod` and equality-symmetry `copy`. Raw archive,
normalized proof fixture and problem hashes are recorded. These four archived
solutions do not constitute a representative competition corpus.
The separately archived SPASS 3.9 `SYN343-1` proof is retained as a fail-closed
negative: its lowercase `u`/`v` are TPTP constants, so no variable recasing or
positive SPASS claim is made.
The first-order core contains a verified, work-metered literal-permutation
comparator with explicit forward/inverse witnesses and a universal-validity
preservation lemma. It preserves duplicate-literal multiplicity. The comparator
is now dispatched by the DAG/wire checker as one-parent kind 19; the host emits
it for exact-ID literal-order transports. Kind 20 composes that node's checked
occurrence maps with a bounded sequence of bijective variable transpositions;
the verifier applies the swaps to the complete clause before checking the exact
literal order. The host can emit explicit kind-19/kind-20 nodes for input,
`copy`/`clausify`, and replayed inference conclusion normalization. Its witness
discovery remains trusted host code, but an incorrect witness cannot pass the
decoded-IR replay. Positive and forged-witness, duplicate-occurrence, exact-
cutoff and compiled shared-meter mutation regressions cover both paths.
See **[`INTERCHANGE.md`](INTERCHANGE.md)** for build/run commands, wire grammar,
limits, support and provenance. The dual gate requires both the independent
strict kernel and Verus IR certifier to accept. Wire-v1 structural decoding and
ASCII decimal tokenization are verified in Verus; bounded byte acquisition and
TPTP lowering remain
unverified, so this is a trusted-adapter integration rather than an
end-to-end formally verified TPTP certifier. Older prototype limitations below
that say no adapter/caller exists are superseded by this section.
Separately, restricted annotated-CNF byte parsing, multi-statement document
syntax, shared-symbol lowering, and standalone axiom-document-to-DAG binding
are implemented as standalone F2 slices; they do not replace or refine the
production TPTP parser and are not dispatched by the bridge. Their local pinned
full gates and exact source identities are recorded in the dated audits under
`docs/reports/audits/`.
Reports from an invoked runtime are JSON and carry the full support manifest
plus hashes for the manifest and matching build-evidence sidecar. Missing or
mismatched sidecars fail closed; adapter preflight `Unknown` results may precede
a runtime report. Sidecar metadata remains in the trusted computing base.
The complete public Leo-III THF proof for SWV406+1 is retained separately as a
negative-only unsupported-type regression, not as certified proof coverage.

This is MRS's Verus superposition-checker project. It contains the original
target-rigidity policy pilot, first-order substitution model, and an initial
checker for one ground-unit fragment. The pilot tests a chosen policy; it does
not establish that target rigidity is a soundness requirement.

## Verify

In this repository's NixOS/WSL development environment:

```sh
nix develop .#verus -c formal/superposition-checker/install-verus.sh  # once per selected manifest
nix develop .#verus -c formal/superposition-checker/verify.sh
```

On ordinary Linux x86_64 hosts with the workspace Rust toolchain, Cargo, `rustup`,
`curl`, `unzip`, and `sha256sum`, run the scripts directly (CI uses this path):

```sh
formal/superposition-checker/install-verus.sh  # checksum-pinned release
formal/superposition-checker/verify.sh
```

Older-glibc campaign hosts can instead build the exact pinned Verus and Z3
commits locally, without a container or loader override:

```sh
formal/superposition-checker/install-verus.sh --from-source
VERUS="$HOME/.local/opt/mrs-verus/0.2026.12.06.d8ac11a-source/verus" \
  formal/superposition-checker/verify.sh
```

The source installer requires `rustup`, Cargo, Git, CMake, Python 3, `make`, and
a C++20-capable compiler. Set `CMAKE=cmake3` on older RHEL installations that
provide CMake 3 under that name, and set `CXX` to a suitable Software
Collections/devtoolset compiler. Python is used only by upstream Z3's own build
generator for this one-time install; it is not repository or CI tooling.

The verification gate detects the available CPU count and uses it for Verus
verification threads and concurrent single-threaded mutation checks by default.
Override those counts with `VERUS_THREADS` and `VERUS_MUTATION_WORKERS` when
needed. The gate also prints a memory-based mutation-worker recommendation using
the study's conservative 1536 MiB per worker bound and warns, without changing an
explicit/default selection, when the selected count exceeds available host RAM.
Cgroup limits can be lower than host `MemAvailable`, so constrained runners must
still set `VERUS_MUTATION_WORKERS` deliberately.

For the performance study, set `MRS_VERUS_TIMING=1` to emit phase and mutation
wall times without changing pass/fail behavior. [`profile-command.sh`](profile-command.sh)
records host/source identity, dirty-source hashes, command output, CPU time,
per-command peak RSS, sampled aggregate session RSS and wall time for any complete
experiment, for example:

```sh
formal/superposition-checker/profile-command.sh /tmp/opencode/verus-baseline -- \
  env VERUS_THREADS=1 VERUS_MUTATION_WORKERS=1 \
  formal/superposition-checker/verify.sh
```

For an isolated negative-control measurement, repeat `--mutation NAME` on
`mrs-tools verus-mutation-check`; the option selects exact inventory names only.
It reports a **profile** result and must never be used as a release gate, while
omitting it continues to require all 77 verifier-negative and 60 runtime
mutations.

Keep the output directory outside the repository so the dirty-source identity
remains stable. The full command remains the release gate; focused profile runs
are development evidence, not substitutes for the complete mutation inventory.
See [`PERFORMANCE_STUDY.md`](PERFORMANCE_STUDY.md) for the comparison protocol.

## Compare hardware

[`bench_hardware.sh`](bench_hardware.sh) runs a fixed, pinned Verus workload
and banks the result in [`docs/results/verus-perf/`](../../docs/results/verus-perf/README.md)
for cross-host comparison:

```sh
# Published release on a glibc-2.39-compatible host.
nix develop .#verus -c formal/superposition-checker/bench_hardware.sh --repeat 3

# Native build, matching the direct-Cargo campaign workflow on RHEL/older hosts.
# A missing install is built automatically; the explicit installer is reusable
# when provisioning several benchmark runs.
formal/superposition-checker/bench_hardware.sh --verus-build source --repeat 3
formal/superposition-checker/install-verus.sh --from-source
```

The default probe runs the single-core SMT baseline and the fixed 8-mutation
verifier-negative subset at one worker and at all process-usable physical
cores, then reports wall time, speedup, parallel efficiency, CPU utilization
and peak session RSS. `--full` runs the complete `verify.sh` gate instead, and
`--workers 1,2,4,8` produces a scaling curve. The selected Verus is checked
against the toolchain manifest, while its build kind, Verus and `rust_verify`
hashes, Z3 version and hash, Verus/Z3 source commits, Rust/C++ compilers,
glibc, the mrs-tools hash, workload fingerprint and clean/dirty state are
recorded. Release results require
identical Verus/Z3 binaries; native source results require the same pinned
source commits and Rust toolchain and remain explicitly separate from the
published-release family.

Older RHEL/GLIBC hosts should use `install-verus.sh --from-source` rather than a
loader/RPATH override. It checks out the exact commits from
`verus-toolchain.json`, builds Z3 and Verus on that host with the checked-in
vstd Cargo lockfile, and records a `source-build.txt` sidecar. Historical records that used patched launchers
remain labeled as ad-hoc compatibility evidence; new benchmark rows use either
the official release identity or the verified native-source identity.

The release installer checksum-verifies the selected Linux x86_64 archive.
`--from-source` instead checks out the pinned Verus and Z3 commits and builds
both locally. Both modes install the required Rust toolchain under the isolated
`RUSTUP_HOME` and store Verus beneath `$HOME/.local/opt/mrs-verus/`. By default,
the scripts use the checked-in `verus-toolchain.json`; set
`VERUS_TOOLCHAIN_FILE=/path/to/manifest.json` to use another manifest. Override
the binary location with
`VERUS_INSTALL_DIR=/path/to/install`. The dedicated Nix shell isolates its
`RUSTUP_HOME` and `CARGO_HOME` under the user cache; override them if needed.
Set `VERUS=/path/to/verus` to verify with an already installed binary.
The scripts build the shared `mrs-tools` binary with Cargo when it is not already
available; set `MRS_TOOLS_BIN` to reuse a prebuilt binary.

The verification script also runs `mrs-tools audit-verus-source`; it recursively
checks formal Rust sources for `assume`, `admit`, `external_body`, and verifier
allow attributes, and fails if any `.rs` file under the checker directory is absent
from the strict `verify.sh` module list. Each proof module is additionally verified with Verus's
`--no-cheating` option, which rejects verifier-recognized escape hatches
including `assume_specification`, even if they evade a lexical audit. See
[`ASSURANCE.md`](ASSURANCE.md) and
[`supported-rules.json`](supported-rules.json) for the current trust boundary
and machine-readable supported-slice declaration.

It also runs `mrs-tools verus-mutation-check`, which mutates replay and DAG-validation
conditions across superposition, resolution, equality resolution, factoring,
subsumption resolution, weakening, demodulation, instantiation, condensation,
reflexivity, transitivity, wire tokenization, and bounded CNF lexical tokenization.
It now also checks the standalone annotated-CNF grammar, signature interning and
exact syntax-to-IR mapping, including name/role spans, polarity and equality.
The verification gate requires Verus to reject all 77 broken
refinements, including skipped node validation, forged input membership,
forward parents, nonempty-root acceptance, omission of the actual-IR cone
empty-root obligation, forged literal-permutation witnesses,
wrong CNF polarity/identity/arity, and false-keyword/token-boundary mutations.
Sixty compiled-runtime mutations
remove the root-ancestor closure guard, closure-to-node counter reset, closure
coverage or parent-edge work charge, repeated input-comparison node charge,
duplicate-ID rejection, decimal-token guard, or target-parent freshening avoid
set, freshening lookup-work charge, clause-collection literal charge, or
freshening materialization term charge, unifier term-comparison charge, replay
parent-substitution meter, replay output replacement/build/comparison charge,
path-sequence comparison charge, selected-term lookup charge, preflight/replay
counter reset, DAG-superposition/replay reset, first-order-resolution atom
comparison charge, DAG first-order-resolution/replay reset, equality-resolution
clause-deletion charge, DAG equality-resolution/replay reset, clause-factoring
DAG/replay reset, equality-factoring pivot-comparison charge, DAG
equality-factoring/replay reset, subsumption literal-comparison charge, DAG
subsumption/replay reset, DAG weakening/replay reset, DAG instantiation and
condensation replay resets, DAG demodulation/replay reset, nullary/exact-resolution
DAG replay resets, reflexivity comparison charge, DAG reflexivity/replay reset,
transitivity comparison and fallback-scan charges, DAG transitivity/replay reset,
symmetry comparison charge, DAG symmetry/replay reset, excluded-middle atom charge,
or DAG excluded-middle/replay reset, congruence term-comparison charge, DAG
congruence/replay reset, tautology atom-comparison charge, DAG tautology/replay reset,
the DAG literal-permutation shared-meter reset, or the CNF lexer's invalid-
inequality and unsupported-byte guards;
the structural-to-closure, closure-to-node, and between-node global-counter resets
are checked by the composed multi-node regression as well, and the closure
coverage and parent-edge charge mutants fail the shared-ancestry closure
regression. Each mutation must fail its corresponding regression. The mutation runner enforces
the expected counts, so deleting a gate cannot silently shrink the inventory.
The structural preflight also has a fixed 128-unit superposition fixture (127 is
rejected); its compiled mutant bypasses the cited-source comparison charge.
The gate auto-detects available CPU parallelism for both Verus module checks and
the single-threaded mutation-worker pool. `VERUS_THREADS` and
`VERUS_MUTATION_WORKERS` are positive-integer overrides; each defaults to the
available CPU count. Mutation jobs use one Verus thread apiece, so the worker
setting controls their concurrency.
Two verifier-negative congruence mutations also remove the unchanged binary-sibling
and nested unary function-symbol checks; Verus must reject both.
The
source tree is not modified by these negative checks.

The added semantic-scope mutation restricts domains to singletons. It verifies
the opaque-carrier regression caller explicitly so a changed spec definition
without postconditions cannot evade the negative gate. The earlier verifier-negative
and compiled-runtime mutations remain required alongside the semantic-scope and
CNF-lexer controls.
The mutation inventory is declarative data in
`crates/mrs-bench/src/tooling/verifier_mutations.json` and
`runtime_mutations.json`; the Rust runner validates the inventory size and each
unique source anchor before execution.
`mrs-tools verus-runtime-check` compiles the verified core and runs DAG regressions in a
temporary directory. It performs the compile twice and requires byte-identical
runtime artifacts before executing the regressions; this is a same-host
determinism check. CI also builds the runtime and evidence sidecar on two
independent GitHub-hosted Ubuntu 24.04 runners and compares both files byte for
byte. That is a cross-host check within the same pinned OS/toolchain, not a
cross-distribution reproducibility claim; the first successful CI comparison is
still required before treating it as established evidence.
The mutation gate first verifies a valid assumption probe without strict mode,
then requires Verus `--no-cheating` to reject it. It also rejects the actual
forbidden-image freshness mutation; removing a redundant check alone is not a
valid negative test. Separately, the compiled target-parent collision mutant
must fail the collision-specific runtime assertion.

The checked-in manifest pins Verus release `0.2026.12.06.d8ac11a` (tag
`release/0.2026.12.06.d8ac11a`) and its Linux x86_64 asset, SHA-256, source
commit, and Rust toolchain in [`verus-toolchain.json`](verus-toolchain.json). The
pin requests Rust `1.100.1-x86_64-unknown-linux-gnu`, as declared by the
release's
[`rust-toolchain.toml`](https://github.com/verus-lang/verus/blob/release/0.2026.12.06.d8ac11a/rust-toolchain.toml).
CI uses this exact checked-in manifest for installation, verification, and the
independent runtime builds. It does not discover releases or generate a
per-workflow pin; updating Verus is an explicit manifest change. The installer
downloads the pinned release asset and verifies its recorded checksum before
extraction. The verification log records requested and effective toolchains.
The first-order core, reproducible runtime builds, and compiled-runtime mutants
use `--rlimit 60` by default; the two slow runtime mutants (closure-composition
and subsumption literal-comparison charge) use `--rlimit 240`. Verifier-negative
mutants keep Verus's default limit so they
reject promptly. Mutation jobs use one solver thread each and share the
`VERUS_MUTATION_WORKERS` Rayon pool. Verus uses its bundled Z3. The earlier
2026-11-21 rolling-release verification is historical evidence for that pin,
archived at
[`docs/results/verus-release-asset-404-20261121/`](../../docs/results/verus-release-asset-404-20261121/).
The full local gate for the current release passed on 2026-11-23: module counts
were `5 / 668 / 5 / 5` with zero errors, the runtime and DAG regressions and all
three bridge suites passed, and all 69 verifier-negative plus 55 compiled-runtime
mutations were rejected. Its log, release metadata, and source identities are
archived at
[`docs/results/verus-release-20261123/`](../../docs/results/verus-release-20261123/).
This is local verification evidence; a full independent-runner verification has
not been recorded.

## Scope and limitations

The current general replay prototype's intended rule is stated explicitly in
[`RULE_CONTRACT.md`](RULE_CONTRACT.md). It uses unordered superposition with
independent standardization-apart maps, a supplied simultaneous one-step
unifier, whole-parent substitution, and exact ordered conclusion comparison.
`check_superposition_and_replay` now proves that acceptance preserves universal
clause validity, through `accepted_replay_preserves_validity` and
`standardized_superposition_sound`. The bridge removes the selected literal at
arbitrary parent indices, preserves both substituted contexts, and transfers
their truth into the exact executable conclusion order, including duplicates.
`check_dag_superposition_step` binds the certificate to its actual two cited
parents and conclusion and proves `local_node_entails_from_parents`.

The local DAG contract consumes universally valid parents: truth at a single
valuation is insufficient for an inference that instantiates variables.
`certify_dag` returns `Certified` with the proved postcondition
`dag_inputs_unsatisfiable`: no well-formed interpretation satisfies all supplied
input clauses under universal closure. `validate_dag_node` checks exact input
membership, earlier parents and local replay, exposing `validated_dag_node`.
Before node validation, certification rejects nodes outside the empty root's
ancestor closure; the bounded closure walk returns `Unknown` on work exhaustion.
The actual-IR cone theorem `validated_proof_dag_cone_has_no_model` proves that
locally validated nodes in a backward-closed cone marked with the empty root
have no model satisfying the cone input leaves. The executable closure returns
that marked cone in `RootClosureResult`, bounded by
`MAX_ROOT_CLOSURE_NODES = 1_048_576` (equal to `WIRE_MAX_NODES`), and production
acceptance retains the full-buffer policy: every received node must be marked,
so a disconnected node is still rejected. Closure initialization, cursor visits,
parent-edge processing and coverage are charged to the shared work counter; the
8-node, 8-parent-edge shared-ancestry fixture has exact closure work
`3*N + E = 32` and fails one unit short. Dedicated executable tests cover shared
ancestry, missing/out-of-range/forward parents, forged conclusions, nonempty
roots, invalid local nodes, disconnected nodes, exact node/input/work limits,
zero work, and closure counter-reset/charge mutations. This lifts cone
soundness from the abstract pilot onto the actual decoded IR without changing
V1/TSTP syntax, acceptance policy, parser/lowering, host root selection, or
proof identity.
`certify_dag` carries one caller-owned work counter through structural preflight,
root-ancestor closure, and every node validation; phases and nodes cannot replenish
the budget. Supported rule paths carry parent/structure and replay charges into this
same counter. Structural preflight charges both complete operands for every exact
certificate-clause comparison against a cited parent or node conclusion. A fixed
superposition preflight regression checks its exact 128-unit cutoff and rejects at
127; a compiled mutation that bypasses the source-parent comparison charge must fail.
A multi-node refutation regression checks the exact whole-DAG cutoff,
and compiled mutants reset the counter at each phase/node handoff. This establishes
exact cumulative use of the checker's bounded work units, not an instruction-level
cost model. The M2–M4 traversal audit is complete and
`dag_exact_cumulative_replay_work` is true for supported DAG certification.
The standalone superposition checker
now carries one counter from its structural charge through certificate preflight
and replay: collection, freshening, unifier checks, both-parent substitution,
target replacement, resolvent construction and exact output comparison. Exact
4/3 freshening/path, sequential 7, 5/4 selected term, 21/20, 11/10, 12/11 and
23/22 unit regressions exercise local boundaries. A computed cutoff that exactly
funds outer structure plus preflight must fail when replay begins; a compiled
counter-reset mutant checks that handoff. The per-node validator carries the shared
counter through parent/index checks and local replay for superposition, nullary/exact
and first-order resolution, equality resolution, factoring, subsumption resolution,
weakening, instantiation, condensation, demodulation, reflexivity, transitivity,
symmetry, excluded middle, congruence and tautology. First-order binary-resolution
replay meters collection, freshening, unifier application, pivot comparison,
resolvent construction and exact conclusion comparison; its 4/3 atom cutoff and DAG
reset mutant test that handoff. Equality-resolution replay meters unification, clause
substitution, pivot deletion and conclusion comparison; its DAG path also has a
composed-cutoff/reset test.
Clause factoring replay meters substitution, pivot comparison, deletion and exact
conclusion comparison; its DAG path also has composed-cutoff/reset-mutant coverage.
Equality factoring replay meters both sides' unifier application/comparison, clause
substitution, resolvent construction and exact conclusion comparison. Its selected
left-term check is tested at 5 units/4 units, and its DAG path has composed-cutoff
and reset-mutant coverage.
Subsumption-resolution replay shares work across collection, freshening, unifier
application, pivot and mapped-literal comparisons, deletion and exact conclusion
comparison. A nullary literal comparison is tested at 3 units/2 units; the DAG path
also has an exact composed node cutoff and reset mutation.
Weakening replay meters inclusion-literal matching and its DAG path shares the
per-node work counter through parent/conclusion comparisons; an exact composed node
cutoff and reset mutant guard that handoff.
Reflexivity meters its equality comparison at a 5-unit/4-unit cutoff; its DAG path
also carries the node work through the check under an exact cutoff/reset mutation.
Transitivity meters its equality-term comparisons at 12 units/11 units; the DAG path
also carries parent/node work through replay under an exact composed cutoff/reset test.
Its unchanged-clause fallback scan also has an 8/7 exact cutoff and compiled
charge-removal mutation, covering non-equality literals that skip term comparison.
Symmetry meters its orientation comparisons at 3 units/2 units; its DAG path carries
parent/node charges into replay under an exact composed cutoff and reset mutation.
Excluded middle meters polarity and atom equality at 3 units/2 units; the DAG wrapper
shares node work through replay under an exact composed cutoff and reset mutation.
Congruence meters recursive unary/binary argument matching and unchanged siblings;
its local comparison cutoff is 5 units/4 units, and its DAG handoff has an exact
composed cutoff/reset test.
Tautology meters reflexive-equality and complementary-literal scans, including the
structural preflight. Its 4/3 local comparison cutoff and independently computed DAG
cutoff/reset test guard the replay handoff.
Instantiation and condensation carry shared meters through substitution/inclusion
checks, parent comparisons and replay; each has an exact composed node cutoff and
reset mutant. Demodulation meters freshening, term application, selected-position
lookup/comparison, replacement and conclusion matching, including its DAG handoff.
DAG input-leaf
validation charges both the node clause and each candidate input clause for every
repeated exact membership comparison. A runtime regression checks the exact 15-unit threshold
for three candidates, and a compiled mutation that removes the repeated node
charge must fail. The shared global work counter is checked across structural
preflight, closure and every node; reaching its ceiling cannot certify.
Runtime adversarial cases also reject standardized variable-ID collisions,
malformed/deep positions, mismatched raw/fresh paths, invalid argument slots and
forged conclusions. A target-parent collision fixture has a disjoint positive
control; the compiled mutation that omits source-fresh images from both target
avoid sets must fail that specific rejection regression. A separate mutant
omitting the freshening lookup charge must fail the exact work-boundary test.
`validated_dag_has_no_model` composes these facts with topological induction and
a total valuation into the nonempty carrier. No interpretation or assumed input
validity is supplied to the executable API.

This certifies the supplied wire-decoded IR input clauses, not a parsed TPTP
problem. Wire-v1 structural decoding and decimal tokenization are verified; the
TPTP/MRS lowering remains trusted adapter code. The DAG dispatch includes
first-order resolution, equality resolution, clause and equality factoring,
subsumption resolution, weakening, demodulation, clause instantiation,
clause condensation, equality reflexivity, equality transitivity, equality symmetry, clause excluded middle, equality congruence, and clause tautology in
addition to superposition and exact-atom resolution. Every accepted replay is
bound to its cited parents and conclusion and proves local universal-validity
preservation. Compiled refutations certify from nonempty inputs. The cumulative
work claim is exact in checker-defined units; it is not a machine-instruction cost
model, and broader inference rules remain open.
Exact and standardized first-order resolution also accept equality pivots in
either ordered or swapped orientation.

`first_order_core.rs` adds recursive first-order terms and formal,
simultaneous-substitution semantics. It includes executable term copying,
lookup, substitution application, and duplicate-domain detection with
refinement postconditions, plus the general term-level substitution/evaluation
lemma under full-domain interpretation assumptions. Its mathematical lemmas
demonstrate an individual target-variable substitution instance and a
superposition-shaped entailment where unification instantiates a target
variable while consistently substituting the other target literal.
It also proves nullary-predicate resolution soundness and verifies the bounded
`check_nullary_resolution` exact-resolvent checker with positive/negative runtime
examples. Its semantic postcondition is composed into DAG certification through
`check_dag_resolution_step`.
`superposition_checker.rs` defines an
executable certificate checker and soundness theorem for a much narrower ground
fragment: positive unit equality rewrites the whole argument of a
positive unary-predicate unit clause. It uses opaque term IDs and a supplied
interpretation. It is not yet a general superposition checker: no
variables/MGUs, recursive term checker, nested positions, multi-literal clauses,
ordering, AC, proof-DAG replay, c502 audit, or integration with
`mrs-proof-kernel`. It also does not establish that Verus, its SMT solver,
Rust/LLVM, or any future input adapter is verified.

`variable_superposition.rs` now checks and proves one variable-bearing,
two-literal superposition schema (`f(a)=b`, `q(X) | p(f(X))` deriving
`q(a) | p(b)`). Its verifier rejects a forged partial target substitution that
leaves `q(X)` unchanged, and a forged rewrite conclusion; the model-level
soundness proof for the schema also verifies. This confirms whole-clause target
instantiation is sound in that constrained case; it is not a general unifier
or clause checker. The checks use a fixed schema certificate, not a parser/replay
implementation for arbitrary clauses.

The archived c502 clauses are kept in
[`fixtures/SWV406+1-c502-clauses.p`](fixtures/SWV406+1-c502-clauses.p). The
general executable checker now reconstructs the archived `c27`, `c39`, and
`c502` clauses with independent standardization-apart maps, the supplied
whole-parent unifier, the nested target path, and exact ordered conclusion.
`executable_c502_certificate_example` accepts that step and rejects a forged
conclusion. The supplied 657,464-line MRS 0.2.3 output is recorded by SHA-256;
its complete nine-node ancestor slice for c502 is preserved in
[`fixtures/SWV406+1-c502-proof-context.p`](fixtures/SWV406+1-c502-proof-context.p).
Its reported `/DATA/ai/.../casc-j13/FEQ/` path is not independent campaign
provenance, so this is not counted as an official competition proof.
Formal CI parses that context and runs the actual `c27`/`c39`/`c502` clauses
through `check_tptp_step`, including a forged-conclusion rejection. This remains
a local-step verdict: the adapter does not certify the FOF NNF/skolemisation/CNF
ancestry, nor the full refutation, whose final proof uses unsupported AVATAR/SAT
rules. The compiled runtime suite also accepts a distinct certificate that
binds a freshened source variable to a ground target subterm.

The checked-in [`verus-toolchain.json`](verus-toolchain.json) is the shared local
and CI pin. CI verifies its recorded archive SHA-256 before extraction and uses
the same release for the formal check and both runtime builds. CI runs this as a
regular required project check. See [`DEVELOPMENT_PLAN.md`](DEVELOPMENT_PLAN.md)
for the staged scope.
Remaining obligations include complete hygiene/resource
refinement, broader calculus coverage, independent adapter review, and a
default-certification enablement gate.
The supplied substitution checker establishes equality of instances, not MGU
computation.
In standard first-order semantics, target variables may be
instantiated as part of a general unifier if the substitution is consistently
applied to all relevant parent literals. Any stricter policy must be justified
as a rule restriction, not assumed to be necessary for soundness.

## Is target-variable rigidity required for soundness?

No—not for ordinary first-order superposition on universally closed clauses.
Standardize the two parents apart, unify the source equality side with the
selected target subterm, and apply the resulting substitution to the *entire*
resolvent: all non-selected literals from both parents, as well as the rewritten
target literal. A binding for a target-clause variable then selects an instance
of that universally quantified parent clause. Since a universally closed clause
entails each of its instances, this is sound. Rigidity is a restriction on
which otherwise-valid inferences the implementation attempts, not a general
semantic requirement.

For example, take the universally closed clauses

```text
f(a) = b
q(x) | p(f(x))
```

Superpose `f(a) = b` into `p(f(x))`. The unifier binds the target variable
`x := a`, and the whole-clause conclusion is

```text
q(a) | p(b)
```

This follows directly by instantiating the target clause at `a` and using
`f(a) = b`. The binding is therefore not itself unsound.

What is unsound is applying that substitution only to the selected target
literal while leaving other target literals unchanged. The same parents would
then yield `q(x) | p(b)`, which is not entailed. A countermodel has domain
`{0,1,2}`, `a=0`, `b=1`, `f(0)=1`, `f(2)=2`, `p(1)=false`, `p(2)=true`,
`q(0)=q(1)=true`, and `q(2)=false` (choose `f(1)` and remaining predicate
values arbitrarily to satisfy the target). Both parents hold, but the proposed
conclusion is false at `x=2`. This distinguishes inconsistent substitution
application—which is unsound—from target-variable instantiation itself.

This semantic observation does not certify every AC or archived inference in
MRS: the unifier must be valid for the declared theory, the substitution must
be applied consistently, and all other rule conditions must hold. The current
general replay theorem in `first_order_core.rs` now proves the ordinary
substitution/valuation argument; the status of archived c502 still requires
formal analysis. The production implementation may
retain rigidity as a conservative rule restriction, but its justification
should be completeness/coverage or implementation scope—not necessity for
soundness of ordinary superposition.
