# Verus published release gate — 2026-12-18 (subsumption-resolution symmetry)

Bridge-only gate for `subsumption_resolution` witnesses that require equality
orientation on the active pivot or on a matching context literal. The strict
kernel accepts equality atoms in either orientation; the bridge previously
asked the verified SubsumptionResolution node to replay the original active
clause exactly. This slice records each required reversal as a checked Symmetry
DAG node, then cites the final oriented clause in the SR certificate. No core or
wire generalization is introduced. The gate ran at dirty parent
`69aee54684b930aa8442d17c1f4e7a98bc2e4452`; the exact checked implementation and
tests were subsequently committed as
`9b2c0d78e7c600c047c2bf0300ee925f0cf32e54`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The new ignored bridge regression requires two checked active-clause equality
reversals (pivot and context), reaches an exact checked root, and rejects a
forged conclusion. The disconnected-clausification negative now also verifies
that synthetic ancestry referenced by a genuinely disconnected proof node is
retained for the runtime closure check rather than producing an invalid remap.
All 16 ignored bridge tests and the exact 14-case corpus pass.

The Dec-11 v11 audit clears the 68 `no supported subsumption resolution
certificate` first failures: 65 certify, two reach genuine disconnected-DAG
rejection, and one advances to the existing wire-token ceiling. A separate
synthetic-remap closure fix exposes two earlier bridge errors as genuine
rejections. Overall formal certification is 254 of 888 eligible proofs; the
full result is `audit-v11.tsv` in the baseline result directory. The formal log
records `5 / 729 / 5 / 5` at zero errors, reproducible runtime/DAG regressions,
and `76 + 57` rejected mutations.

Source identity manifest SHA-256:
`c0c8f624cd33f547d2f71b3c1690a7761f8e89085f4a70d6a28b13cbb5342942`.
Independent-runner reproduction was not run.
