# Verus published release gate — 2026-12-22 (superposition condensation transport)

Bridge-only coverage for ordinary superposition conclusions that are the checked
condensation of the exact inferred resolvent. No Verus rule or wire kind is added.
Certificate discovery may now accept the exact superposition result when the
existing Condensation certificate connects it to the producer conclusion. The
first DAG node is the exact verified Superposition step, and conclusion
normalization emits a separate verified Condensation node. The host does not
collapse or rewrite the producer conclusion into the inference certificate.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `c0965f284abf91254794c32b67ae900868b170d4`
- Exact implementation/tests commit: `1466a075fee0bd8559d02ab5455ed71b585e463b`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies the exact superposition followed by a separate checked
condensation, then rejects forged conclusions/parents and a genuinely disconnected
input. All 22 ignored bridge tests and 369 proof-kernel unit tests pass.

The full Dec-11 audit is `audit-v17.tsv`, compared with v16 using the same
888-proof eligibility convention. V17 is **302 `certified_dag_ir`, 30
`rejected_ir`, 556 `unknown`**, versus v16's 300 / 30 / 558. The two new
certifications are:

- CASC-30 FEQ `ALG049+1` (1,395 checked nodes)
- CASC-J13 FEQ `SWX187+1` (116 checked nodes)

There are no certification regressions and no new rejected rows. The 892-row raw
rerun has 887 strict `VerifiedGood` and 5 `Unknown`, matching v16. Several other
superposition-certificate rows move downstream to fail-closed demodulation or
AVATAR barriers; `GRP748+1` reaches the compiled checker but remains `Unknown`.

Evidence hashes:

- `verus-verification.log`: `031173b9a7048e11d291896f2641c0b08fda8b4efcb19d78cda11ef5eb2dedc2`
- `source-identities.sha256`: `94a25953e18e7305d88acaa04071e2b1fef92479174d4e1a0f4248a8c24abaef`
- `audit-v17.tsv`: `1b6044fe2b9e136b22465210ab4cf8a9ebe1d4735bf24083a671e559711c5694`
- release `mrs-proover`: `de95b61ceb859452c79d06866e53889135ee1a8b3c2d75d8a9b7193ce3405964`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering and all host witness discovery remain trusted; the checked
theorem covers only the resulting decoded IR DAG.
