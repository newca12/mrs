# Verus published release gate — 2026-12-18 (CNF candidate alpha/literal transport)

Bridge-only gate for FOF `cnf_transformation` conclusions that are alpha- or
literal-permuted forms of a clausifier candidate. The prior bridge accepted
only exact candidates or weakening, then fell back to strict instantiation.
This slice tries the existing checked LiteralPermutation and AlphaPermutation
transports before weakening/instantiation; no host-rewritten clause enters the
wire request as an unverified shortcut. The gate ran at dirty parent
`ed75c279d74fa19f1186fae88589956d6dea02ce`; the exact checked implementation and
tests were subsequently committed as
`80f261680a20b5a3aa12aede1f71d050fb1d06c6`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The positive ignored bridge regression exports a variable-swapped CNF conclusion
from a FOF commutativity premise and a ground two-literal clause in reverse
order, proving both through checked alpha and literal-permutation nodes. Forged
conclusions appear in both negatives. All 15 ignored bridge tests pass; the
full 14-case corpus retains exact node counts and disconnected genuine-input
failures. The formal log records `5 / 729 / 5 / 5` at zero errors, reproducible
runtime/DAG regressions, and `76 + 57` rejected mutations.

The Dec-11 v10 audit clears the 73 eligible
`instantiate conclusion mismatch` rows: 15 certify, 7 remain rejected for
genuine disconnected ancestry, and 51 move to later first failures. Overall
formal certification is 189 of 888 eligible proofs; the full result is
`audit-v10.tsv` in the baseline result directory.

Source identity manifest SHA-256:
`cda2c2b30a18f9c16e3c4e7af427ce6fa4217b122ec0e1ee5e81ade5ce9bd13b`.
Independent-runner reproduction was not run.
