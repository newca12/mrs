# Verus published release gate — 2026-12-22 (AC citation ancestry)

Bridge-only coverage for multi-parent `ac_superposition` conclusions whose exact
replay differs from the producer clause by checked equality-symmetry/alpha
transport. No Verus rule or wire kind is added.

The bridge now permits that transport only when the exact replay node transitively
contains every cited AC parent. The existing `Symmetry`, literal-permutation and
alpha-permutation nodes still perform the decoded-IR check. If an AC citation is
not retained in ancestry, the bridge fails closed instead of silently dropping
the citation or treating the n-ary TSTP label as proof of the output transport.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `58a3bc28c8dc0b18cd08fa539a0db6854d61a086`
- Exact implementation/tests commit: `f882f4e96c2178df9e1ee6594d7dc22c0ea64b09`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies an AC replay only when all cited parents are retained, then
checks the uncovered-citation `Unknown`, forged-proof negatives and genuine
disconnected-input rejection. All 23 ignored bridge tests and 369 proof-kernel
unit tests pass. Direct-Cargo `check`, `clippy --all -- -D warnings`,
`cargo fmt --all --check`, and `cargo test --workspace` also pass.

The full Dec-11 audit is `audit-v18.tsv`, compared with v17 using the same
888-proof eligibility convention. V18 is **303 `certified_dag_ir`, 30
`rejected_ir`, 555 `unknown`**, versus v17's 302 / 30 / 556. The new
certification is:

- CASC-30 FEQ `REL020+2` (880 checked nodes)

There are no certification regressions and no new rejected rows. The 892-row raw
rerun has 887 strict `VerifiedGood` and 5 `Unknown`; its raw formal totals are
303 certified, 30 rejected and 559 unknown. `REL021-1` advances from the former
AC transport barrier to a later fail-closed demodulation-chain result and is not
credited.

Evidence hashes:

- `verus-verification.log`: `03d02b6f201828c4832d0292f26bb20e4652584d21839fe674eb3e2c95edb6bc`
- `source-identities.sha256`: `402696c73f27811dd36fb2f99f85d57ba826cfd31e37498ea120bcb8bd85144f`
- `audit-v18.tsv`: `3549221e08961d3c10a6a8a608f45ed32f6ade35fb34d23b47b1fb3667c06cd5`
- release `mrs-proover`: `d7a12aa1f646471c41c7d1a162ffd08741e52c8ee9bf6a1011c36303ac38ba84`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering and all host ancestry/witness discovery remain trusted;
the checked theorem covers only the resulting decoded IR DAG.
