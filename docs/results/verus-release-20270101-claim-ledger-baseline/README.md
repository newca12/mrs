# Verus release gate on the repaired claim-ledger baseline — 2027-01-01

Complete pinned formal gate on the committed assurance metadata repair at
`d068759a330b06870ba837113ebdc9bdbb297541`. The repair adds claim-ledger
entries for the cone, n-ary and AC pilots, corrects the recorded first-order
core SMT rlimit to 60, and regenerates `docs/reference/formal-evidence.md`.
This gate is the fresh full-script verification of the current nine-module
`verify.sh`; it is not a production-claim or pilot-dispatch promotion.

- Verus release: `0.2026.12.06.d8ac11a` (pinned manifest)
- Verus binary SHA-256: `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Gate source commit: `d068759a330b06870ba837113ebdc9bdbb297541`
- Detected physical cores / Verus threads / mutation workers: `2 / 2 / 2`
- Environment: NixOS WSL, `nix develop .#verus -c env VERUS_LOG=... formal/superposition-checker/verify.sh`
- First-order core SMT rlimit: `60`

Module results in invocation order, all with zero errors:

| Module | Verified |
|---|---:|
| `target_rigidity.rs` | 5 |
| `nary_core_pilot.rs` | 12 |
| `identity_hygiene_pilot.rs` | 17 |
| `first_order_core.rs` | 729 |
| `superposition_checker.rs` | 5 |
| `variable_superposition.rs` | 5 |
| `cone_slicing_pilot.rs` | 3 |
| `ac_core_pilot.rs` | 9 |
| `avatar_rollup_pilot.rs` | 3 |

The gate also passed the reproducible verified runtime and DAG regressions
(`verified_runtime_sha256=327a41fe651e445985bdbeafc24457ab56485972d64464e2e895d0d8943d1fd7`)
and the mutation gate: 76 verifier-negative mutations plus 57 compiled-runtime
mutations, all rejected.

Evidence hashes:

- `verus-verification.log`: `dcf1e1242cf981d374b7a72c3c48878801836ca955def281fec3524ed892aa3e`
- `source-identities.sha256`: `dc0da4912fef0b09641d791c75dc5c035999d6113e1e9bf55423d697c1c0e2e7`

The source identity manifest binds 39 relevant Rust, formal, harness and script
inputs, including both newer pilot modules and the two `tools.sh` helpers used
by the gate. The log records the nine module results, runtime regression line
and mutation result; it does not contain a full workspace test transcript or an
independent-runner reproduction. TPTP parsing/lowering, host cone construction
and remapping, pilot dispatch, and production proof identity remain outside the
formal gate.
