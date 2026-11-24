# F3 explicit source-equality orientation for `paramod` — 2026-11-23

For `paramod`, `paramodulate`, and `paramodulation`, the bounded host search can
find a certificate that uses a source equality right-to-left. Previously it
could serialize this reversed clause as a certificate parent while citing the
original source node; the checker correctly rejected that mismatch. The bridge
now inserts a one-parent equality-symmetry node with the original source as
parent. The superposition node cites the symmetry result and the original
target. The decoded checker still verifies both inferences and their exact
edges. Ordinary `superposition` does not gain reverse-orientation discovery.

A synthetic refutation with `a = f(a)`, `p(f(a))`, and `~p(a)` requires the
reverse orientation. The targeted compiled bridge test certifies it in both
parent orders and checks that the wire DAG has exactly one additional node.
Wrong-parent and forged-conclusion variants, and the same reversed step
labelled `superposition` instead of `paramod`, cannot certify.

This changes trusted certificate elaboration, not the formal calculus or the
wire format. The existing verified equality-symmetry rule checks the proposed
orientation; TPTP lowering, provenance, and certificate search remain trusted.
This does not complete F3 or change default certification policy.

## Verification

The full pinned gate passed on four cores (`taskset -c 0,2,4,6`), with four
Verus threads and four mutation workers: 687 main-core checks, zero errors,
matching runtime builds, all three bridge suites, and 70 verifier-negative
plus 56 compiled-runtime mutations. This is same-host evidence, not an
independent build attestation.

- [Passed gate log](../../results/formal-f3-paramod-orientation-20261123/verus-verification.log)
- [Exact checked source identities](../../results/formal-f3-paramod-orientation-20261123/source-identities.sha256)
