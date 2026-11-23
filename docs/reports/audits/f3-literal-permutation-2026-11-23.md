# F3 witnessed literal-permutation DAG node — 2026-11-23

This is the first executable F3 normalization/certificate-transport slice. It
connects the previously standalone, verified literal-permutation comparator to
explicit proof-DAG and wire-v1 dispatch. It does **not** close F3, F2 input
fidelity, or end-to-end TPTP certification.

## Contract and integration

`ProofNodeKind::LiteralPermutation(order, inverse)` is a one-parent DAG node.
For each conclusion position `j`, `order[j]` names the corresponding parent
literal occurrence; for each parent position `i`, `inverse[i]` names its
conclusion position. The verifier checks both maps and exact literal equality,
so duplicate occurrences cannot be added, removed or reused. A kind-19 wire
payload carries both bounded index vectors. Structural preflight and node replay
charge their comparisons to the certifier's shared cumulative work counter.
Universal clause validity is preserved by
`accepted_exec_clause_permutation_preserves_validity`.

The host bridge emits this node for exact-ID literal-order `copy` steps. It
discovers a bounded, duplicate-aware witness, but the witness itself is checked
by the Verus decoder/replay path. Variable alpha-renaming, equality rewrites,
resolution/superposition conclusion normalization and other adapter behavior
remain trusted. No default certification mode or production policy changed.

## Positive and negative controls

- The verified runtime certifies a complete wire-v1 refutation containing a
  kind-19 reorder of `P | P | Q`; the resolution tail confirms duplicate
  multiplicity is retained.
- Forged forward and inverse maps, an out-of-range index, and zero work all
  fail closed.
- A local DAG-node regression checks the exact work cutoff and its one-short
  failure; a compiled runtime mutant that resets the node meter is rejected.
- The strict/Verus bridge test certifies a parsed TPTP proof with an exact-ID
  literal-reordering `copy` step.
- A verifier-negative mutation forges the witness relation. The existing
  inverse-scan charge-removal mutation remains in the suite.

These are targeted regression controls. They do not prove host witness
discovery, alpha-renaming transport, production TPTP parsing, include closure,
or the other transformations still listed as open in the roadmap.

## Verification evidence

The complete pinned gate passed on four physical cores selected by
`taskset -c 0,2,4,6`, with four Verus threads and four single-threaded mutation
workers. It used the cached Linux x86_64 Verus `0.2026.11.21.cc615f2` binary
(SHA-256 `c2ba0b04a0195bb76c25e340f3bc3eb5691a268056a733965d2fdf107a89d4d0`)
and Rust `1.100.0-x86_64-unknown-linux-gnu`. The release-asset URL returned
HTTP 404; the cached binary's exact reported version, toolchain and hash were
checked by the gate.

- Verus module counts: `5 / 668 / 5 / 5`, all with zero errors.
- Reproducible compiled runtime: SHA-256
  `73eeb4f09dcea9d4a4cfcbe396599977f848ff3a712859fbf049d4b05fe897bf`.
- Strict/formal proof-kernel, ProoVer loaded-job and CLI bridge tests passed.
- All 69 verifier-negative and 55 compiled-runtime mutations passed. Runtime
  mutations used a 900-second compile timeout. The default mutation SMT `rlimit`
  is 30; `first_order_core_resets_work_before_replay`,
  `first_order_core_resets_work_at_dag_tautology`, and
  `first_order_core_without_clause_literal_charge` used per-case `rlimit 60`.
- The local gate did not run independent-runner reproduction.
- Gate log:
  [`verus-verification.log`](../../results/formal-f3-literal-permutation-20261123/verus-verification.log)
  (SHA-256 `a44a60f407de2f687964e726543762038cd96ddb2f966975ea1b62b67fbdc9cc`).
- Checked-source identities:
  [`source-identities.sha256`](../../results/formal-f3-literal-permutation-20261123/source-identities.sha256)
  (SHA-256 `5581a3d471115c7710f83f8edcba3fa27a813d0234fbb2ed4eac34322f1ad9c6`).
- Earlier failed attempts are retained in the same results directory as
  `verus-verification-attempt*-*.log`; none is treated as passing evidence.

The machine-readable claim ledger records the formal gate and this narrow
dispatch separately from the still-trusted TPTP bridge. Independent-runner
reproduction and the broader F2–F8 roadmap remain open.
