# Verus published release gate — 2026-12-18 (multi-parent CNF transport)

Bridge-only gate for FOF `cnf_transformation` nodes with a source plus one or
more cited definition parents. The previous bridge only searched the first
parent's aliased clause set and otherwise dispatched unsupported parent counts.
This slice collects a bounded candidate-index union from every cited parent's
clausified set, requires a valid set for every parent, and emits only the
existing checked identity, literal-permutation, alpha-permutation, or weakening
node from one exact IndexedInput candidate. The Verus core and wire remain
binary/one-parent; no n-ary proof node is introduced. The gate ran at dirty
parent `7ef4b10e4bef392bf794e0a888e8b568042a2867`; the exact checked
implementation and tests were subsequently committed as
`1af8f98e5836aa2f2ec51e021a3046aa0ddab292`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

Definition-input aliases are tracked as synthetic nodes and pruned only when
disconnected; genuine FOF proof leaves and any synthetic ancestry required by a
genuine disconnected proof node remain fail-closed. The new ignored bridge
regression cites source plus two definitions, checks a 13-node refutation, and
rejects a forged definition symbol. All 17 ignored bridge tests and the exact
14-case corpus pass.

The Dec-11 v12 audit moves all 34 eligible multi-parent CNF first failures: 16
certify and 18 advance to later unsupported shapes. Overall formal certification
is 270 of 888 eligible proofs; the full result is `audit-v12.tsv` in the
baseline result directory. The formal log records `5 / 729 / 5 / 5` at zero
errors, reproducible runtime/DAG regressions, and `76 + 57` rejected mutations.

Source identity manifest SHA-256:
`5b0fc9eb89b0eb38e9dea2cecb7caa28bb326a1c02e2297cb10a6b17509e1cda`.
Independent-runner reproduction was not run.
