# Verus published release gate — 2026-12-17 (multi-parent AC elaboration)

Adapter-only formal gate for elaborating multi-parent AC-labelled proof steps
into the existing verified DAG rules. The final gate ran at source commit
`cc8a63b55a6c3c7746cf99e9b6e7d2860eee10c5`; `source-identities.sha256` binds
the exact adapter, test, formal, and tool files checked here.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

`verus-verification.log` records zero errors for module counts
`5 / 729 / 5 / 5`, reproducible runtime/DAG regressions, and the complete
mutation inventory (`verifier_negative=76 compiled_runtime=57`) in one run.
All 12 ignored `mrs-proof-kernel` bridge tests passed separately, including the
new AC normalization/superposition/resolution transport and its forged
conclusion/context negatives. The 14-case corpus retained exact node counts and
its genuine disconnected-input mutations remained rejected.

The multi-parent bridge accepts only kernel-verified AC axiom shapes and emits
only existing checked nodes (demodulation, symmetry, instantiation, alpha/literal
normalization, superposition and first-order resolution). Bounded host search
and witness discovery do not themselves constitute evidence. Genuine cited
AC-context premises that remain outside the root ancestor closure are retained
and fail the compiled checker.

On the Dec-11 shadow corpus, this clears the `unsupported parent count` layer
(156 → 0) and raises formal certification from 39 to 51 of 888 eligible proofs;
11 proofs move to `RejectedIr` for genuine disconnected AC-context inputs.
The full raw result is `audit-v7.tsv` in the baseline result directory.

Source identity manifest SHA-256:
`e0e092848049bf22dfebe10de6576c3674fce1fcec2de7ab2eb606f183d0d15d`.
Independent-runner reproduction was not run.
