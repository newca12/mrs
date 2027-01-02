# Verus release gate on the C1 actual-IR root-cone slice — 2027-01-02

Complete pinned formal gate for the C1 actual-IR root-cone slice and the
tooling budget fix at committed source `7c630b479e7f7e7a965ee3096e9ddd3f28d0200e`
(`fix(formal): raise subsumption mutation SMT budget`). The C1 proof, executable
cone closure, and tests are in `formal/superposition-checker/first_order_core.rs`
from `e22ffba8213316ee95751940dbef1c3abc8798f0`. The gate run also exercised the
pending `formal/superposition-checker/supported-rules.json` metadata update in
the working tree; the 42-file source identity manifest binds the exact source
inputs present during the run, including `crates/mrs-bench/src/tooling.rs` and
both mutation inventories.

- Verus release: `0.2026.12.06.d8ac11a` (pinned manifest)
- Verus binary SHA-256: `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Gate source commit: `7c630b479e7f7e7a965ee3096e9ddd3f28d0200e`
- Detected physical cores / Verus threads / mutation workers: `2 / 2 / 2`
- Environment: NixOS WSL, `nix develop .#verus -c env VERUS_LOG=... formal/superposition-checker/verify.sh`
- First-order core SMT rlimit: `60`

Module results in invocation order, all with zero errors:

| Module | Verified |
|---|---:|
| `target_rigidity.rs` | 5 |
| `nary_core_pilot.rs` | 12 |
| `identity_hygiene_pilot.rs` | 17 |
| `first_order_core.rs` | 737 |
| `superposition_checker.rs` | 5 |
| `variable_superposition.rs` | 5 |
| `cone_slicing_pilot.rs` | 3 |
| `ac_core_pilot.rs` | 9 |
| `avatar_rollup_pilot.rs` | 3 |

The gate passed the reproducible verified runtime and DAG regressions
(`verified_runtime_sha256=747f09feff16d3a64c5341a108470c9e3b668bf237943069fae782928547a041`)
and the complete mutation gate in one run: 77 verifier-negative mutations plus 60
compiled-runtime mutations rejected. Two slow compiled-runtime mutants use
case-specific compile SMT rlimit 240: the closure-composition reset
(`first_order_core_resets_work_after_dag_closure`) and the subsumption
literal-comparison charge (`first_order_core_without_subsumption_literal_charge`).
All other compiled-runtime cases in this run used rlimit 60. The gate includes
the new verifier-negative control
`mutation rejected: actual-IR cone theorem drops empty-root obligation` and the
C1 closure runtime controls, including root closure, closure-to-node reset,
coverage charge, and parent-edge charge rejections.

Evidence hashes:

- `verus-verification.log`: `1d74ccc14f7e68570db6ec93b35b0aa0bf16f69e8306e78a4ba5a7bef3eef75b`
- `source-identities.sha256`: `4e6124b0cb2fe533b857cb0a123919fdd5a39af1aef24ff23803ffe6837ee279`

The source identity manifest binds 42 relevant Rust, formal, harness, mutation
inventory, and script inputs, including all nine verified modules, both
`tools.sh` helpers, `crates/mrs-bench/src/tooling.rs`, and both mutation JSON
inventories. The log records the nine module results, runtime
regression line, per-case rlimits, and mutation result; it does not contain a
full workspace test transcript or an independent-runner reproduction. TPTP
parsing/lowering, host root selection and cone construction/remapping, the
original proof identity, and production certification remain outside the formal
gate. The gate retains the full received-buffer acceptance policy and does not
promote host cone slicing or C2.
