# Arbitrary-carrier semantic verification — 2026-11-21

Source baseline: `1d096129`. This implements the next F1 semantic-carrier item
and its necessary local-replay/DAG re-proof from the
[formal roadmap](../../research/formal-assurance-roadmap.md). The
[initial audit](formal-guarantees-2026-11-21.md) and its integer-carrier evidence
remain historical. This is not a search-performance, campaign-score or
end-to-end TPTP certification result.

## Implemented contract

The main semantic types are now `Interpretation<D>` and `Valuation<D>`, with a
nonempty `ISet<D>` domain, total `IMap` interpretation tables, domain-valued
function results, total valuations and identity equality. Symbol/variable IDs
remain `u64`; denotations have **no numeric, ordering, Copy, Clone or Rust Eq
bound**. Verus datatype-recursion admissibility is explicit, not a cardinality
or countability restriction.

Semantic evaluation, simultaneous substitution, standardization/renaming,
equality replacement/congruence, all supported local replay contracts, DAG node
validity and induction, and `certify_dag<D>` are generic. Successful
certification implies `dag_inputs_unsatisfiable<D>` for the supplied decoded
inputs and declared carrier. Existing structural checks, cumulative work
handoffs, exact replay and rejection behavior are retained. The refactor changes
type annotations and inferred/explicit generic calls, not the inference
acceptance algorithms or numeric wire grammar.

This is direct parametric verification—not a theorem that every model can be
encoded by integers and not an assumed Löwenheim–Skolem/model-transport step.
The native wire host chooses `int` as a phantom semantic specialization for
code generation, while model values are absent from executable arguments and
wire payloads. The same generic checker also compiles/runs with the additional
carrier specializations below. Compiler/erasure correctness stays in the TCB;
TPTP/source/signature lowering remains trusted and no end-to-end claim is added.

## Semantic and runtime regressions

- The preceding infinite-successor interpretation remains an `int`
  specialization, including the denotation above `u64::MAX`.
- `OpaqueCarrier::{Left,Right}` deliberately has no numeric/order/Copy/Clone/Eq
  trait requirements. Its full-domain interpretation checks evaluation and
  substitution with constructor-valued denotations and rejects the empty domain.
- `D = ISet<int>` admits every integer set as a denotation; its semantic proof
  checks totality, valuations and substitution. No cardinal-arithmetic theorem
  is assumed or advertised by this regression.
- Both nonnumeric specializations execute the complete existing inference /
  exact-cutoff regression aggregation and wire-dispatch controls. They run after
  the original diagnostic assertions so historical mutants still fail at their
  expected regression, rather than being masked by a new aggregate error.

## Mutation and tooling changes

All original 58 verifier-negative and 50 compiled-runtime cases are retained.
Their snippets were adapted only where generic call syntax changed. Inventory
size/unique-anchor tests remain required. An additional verifier-negative case
silently constrains domains to singletons; it must invalidate the opaque
semantic regression's nonsingleton-model obligation.

That definition-level mutation has an explicit semantic-caller verification
root. Checking only the changed postcondition-free spec definition would not
test the promised model scope. The runner validates that an explicit root is a
declared function; tests cover generic declarations, default roots, explicit
semantic roots and missing-root refusal. The required inventory is now **59
verifier-negative / 50 compiled-runtime**, with no old check removed.

The support manifest and bridge corpus assertions publish `ISet<D>` and generic
local/DAG soundness, preserve `production_certification=false`, and leave
literal-permutation dispatch and TPTP transport unclaimed. No default, schedule,
SAT/resource/work limit, verifier pin or archived fixture was changed.

## Verification

The focused generic core compiles and runs with **581 verified checks, zero
errors**, at pinned Verus `--no-cheating --rlimit 30`. All required Nix-wrapped
Cargo gates (check, Clippy, format and workspace tests including doctests) pass,
including the final rerun after the proof-visibility change. The complete
pinned gate also passes: all four modules have zero errors; same-host runtime
reproducibility, original/nonnumeric/powerset runtime controls, real kernel /
loaded-job / CLI bridge tests, and all **59 verifier-negative + 50 compiled-runtime**
mutation cases pass. The fourteen-case dual-check corpus exercised the current
generic manifest assertions. Nothing was removed from the original inventories.

The verified runtime SHA-256 is
`e58105c775d8304b091e71b09c9058d50b4f033584b42e6373907edb9c1b59bd`.
Final logs and exact source/manifest identities are banked in
`docs/results/arbitrary-carriers-20261121/`. The log names parent commit
`1d096129`; the tree contained the uncommitted generic refactor, so that parent
alone does not identify the checked files. The SHA-256 ledger does. Verus
`0.2026.11.18.a95764f`, Rust 1.100.0, SMT rlimit 30, two verifier threads,
two mutation workers, and the existing bounded 900-second mutation compile
allowance were retained. Independent-runner CI reproduction was not run here.

The first full formal run reached the symmetry counter-reset mutant but its
structural preflight proof exhausted SMT rlimit 30 before runtime testing.
An isolated reproduction failed at the same limit; neither failure counted as
a passed negative test. The final source keeps `valid_clause_symmetry` opaque
at the structural-preflight function header, preventing unnecessary unfolding
of that detailed clause relation in unrelated node branches. Local semantic
replay and all executable checks, charges and contracts are unchanged. At the
same rlimit 30, the mutant then verified with 581 checks and zero errors and
failed precisely at `DAG symmetry shared work regression failed`. The full
gate passed against this final source; the initial failure and targeted success
are retained separately. Neither SMT exhaustion nor compilation failure was
substituted for the required runtime rejection.

## Remaining boundaries

The narrow ground/schema pilots are still not the generic main DAG theorem;
their explicit alignment/retirement is the next remaining F1 task. F0's claim
ledger, F2 immutable input/byte fidelity, F3 verified normalization dispatch,
FOF conservative extensions, AVATAR/SAT, model evaluation/grounding and dynamic
completeness remain open. Generic carrier soundness does not prove those paths
or the compiler/OS, and it does not turn an ordinary self-check into formal
verification of the Rust kernel.
