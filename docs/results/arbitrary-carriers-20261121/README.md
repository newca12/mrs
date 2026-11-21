# Arbitrary-carrier verification evidence

Source baseline: `1d096129`. See the
[F1 follow-up report](../../reports/audits/arbitrary-carriers-2026-11-21.md) and
[current guarantee inventory](../../reference/formal-guarantees.md).

- `source-identities.sha256`: exact generic core, support manifest, pin/gate,
  changed mutation tooling/data, bridge assertions and lockfile.
- `focused-core-verification.log`: pinned `--no-cheating --rlimit 30` core
  verification/compilation, **581 verified, 0 errors**, followed by successful
  execution of the original and nonnumeric/powerset regression aggregation.
- `cargo-verification.log.gz`: passed check, Clippy with warnings denied,
  format check and workspace tests including doctests.
- `cargo-final-verification.log.gz`: the same required gates rerun successfully
  after the proof-visibility-only structural change.
- `verus-initial-failure.log`: the unsuccessful first full gate; SMT exhaustion
  on the symmetry runtime mutant is not counted as rejection evidence.
- `symmetry-targeted-verification.log`: the final mutant verifies at the unchanged
  SMT rlimit and then fails at its required runtime symmetry-meter assertion.
- `verus-verification.log`: the final complete gate pass, with zero module
  errors, runtime reproduction/real bridge controls and all 59/50 mutations.
  Runtime SHA-256:
  `e58105c775d8304b091e71b09c9058d50b4f033584b42e6373907edb9c1b59bd`.

The full pinned runtime, real-bridge and mutation gate passes. It preserves
all earlier 58 verifier-negative and 50 compiled
runtime checks and adds a singleton-domain semantic-scope mutation, for **59/50**.
The semantic definition mutation verifies its explicit opaque-carrier caller;
a missing explicit root aborts the gate rather than earning rejection credit.

The final gate used the unchanged pinned verifier/toolchain and SMT/work
budgets, two verifier threads, two mutation workers and the existing bounded
900-second compile allowance. Its source commit is the dirty parent `1d096129`;
the SHA-256 ledger identifies the checked files. Independent-runner CI was not
run by this local verification.

The proof is parameterized by arbitrary semantic `D` and nonempty `ISet<D>`,
with no numeric/countability/Copy/Clone/Rust-Eq restriction. The wire host's
`int` type argument is ghost-only, not a model-valued executable input. This
does not verify TPTP/signature lowering, the compiler/erasure TCB, arithmetic,
FOF/AVATAR/model certification or search completeness. Older evidence is not
overwritten or reclassified as this generic-carrier proof.
