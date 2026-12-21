# Verus published release gate — 2026-12-21 (symmetry/alpha transport)

Bridge-only coverage for ordinary proof conclusions that differ from the exact
verified inference by both one equality orientation and an alpha/literal
permutation. No Verus rule or wire kind is added. For ordinary, non-AC labels,
the host discovers one exact equality flip whose flipped clause is
alpha/permutation-equivalent to the producer conclusion. It emits that exact
intermediate as a checked `Symmetry` node; the following normalization iteration
emits the existing
checked literal/alpha-permutation node to reach the exact proof conclusion.

The multi-parent `ac_normalization` and `ac_superposition` labels remain on their
dedicated replay paths. They are deliberately excluded from this one-edge
transport, and no n-ary AC theorem or wire extension is claimed.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `46c7caef9f3da5a933f92feda54442d160c4b102`
- Exact implementation/tests commit: `d00a5ca257b93d9e7218f3be9f896863f1e3a923`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a superposition conclusion transported by checked equality
symmetry followed by checked alpha renaming, then rejects forged conclusions,
wrong parents and a genuinely disconnected input. All 20 ignored bridge tests and
369 proof-kernel unit tests pass.

The full Dec-11 audit is `audit-v15.tsv`, compared with v14 using the same
888-proof eligibility convention. V15 is **295 `certified_dag_ir`, 30
`rejected_ir`, 563 `unknown`**, versus v14's 283 / 30 / 575. The only status
changes credited are 12 former ordinary conclusion-transport failures:

- CASC-30 FEQ: `LCL896+1` (96 nodes), `LCL901+1` (195)
- CASC-30 UEQ: `GRP508-1` (325), `GRP654-12` (253), `GRP655-11` (493), `LCL109-2` (152)
- CASC-J12 UEQ: `GRP655-11` (491), `LCL109-2` (149), `LCL138-1` (45)
- CASC-J13 FEQ: `LCL901+1` (200)
- CASC-J13 UEQ: `GRP654-12` (267), `LCL109-2` (174)

There are no certification regressions and no new rejected rows. Thirteen other
ordinary rows move to a later fail-closed barrier; the six rows still at this
transport point are multi-parent AC cases and remain deliberately excluded. The
892-row raw rerun has 887 strict `VerifiedGood` and 5 `Unknown`, matching v14.

Evidence hashes:

- `verus-verification.log`: `9e8de9f54d2b76a88a11bf57cc2793dbfa9696c59ad72d5167732772e61afb59`
- `source-identities.sha256`: `e03bc393ff5e5ee7d8b5969c946dfa689483dc8825eb473081abe5156bc9c853`
- `audit-v15.tsv`: `fb45ee870029d7cf179ce9362ffbe55110a84f477c7d63167199a943771a5e74`
- release `mrs-proover`: `010e7fa9f2774cf2fec85292210081fc55c5ac037a41d2e4647ebf592bf730a4`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering and all host witness discovery remain trusted; the checked
theorem covers only the resulting decoded IR DAG.
