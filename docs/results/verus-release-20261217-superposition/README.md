# Verus published release gate — 2026-12-17 (superposition orientation)

Bridge-only gate for ordinary-superposition equality orientation and the
variable-fresh instantiation fallback after definition elimination. The exact
implementation is identity-bound by `source-identities.sha256`; the final gate
ran at source commit `57fb5c3b37d529c7a82a3b1cd1b6e1dc548c2956`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The bridge now treats ordinary `superposition` exactly like the supported
paramodulation aliases for source equality orientation, but only after emitting
a checked equality-symmetry node. When definition elimination makes a cited
source equality reflexive, the fallback first alpha-freshens the other parent,
then emits a checked Instantiation node. No conclusion or parent is rewritten
directly at the wire boundary without a verified node.

`verus-verification.log` records module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and the complete mutation inventory. All 13 ignored
`mrs-proof-kernel` bridge tests pass, including forged reverse-superposition and
definition-collapse controls. The 14-case corpus retains exact node counts and
its disconnected-input mutations remain rejected.

On the Dec-11 shadow corpus this clears the entire 145-row
`no supported superposition/paramodulation certificate` layer: 19 additional
proofs certify and the other 126 move to later first failures. The full result
is `audit-v8.tsv` in the baseline result directory.

Source identity manifest SHA-256:
`717033ac7578edf1249b5560c863037566f8a8b3258c1882bebe6c14e4ed7b08`.
Independent-runner reproduction was not run.
