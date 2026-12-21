# Verus published release gate — 2026-12-21 (condensation transport)

Bridge-only coverage for the three December 11 proofs whose v13 first failure was
`no supported condensation certificate`. No Verus rule or wire kind is added.
The host performs bounded, goal-guided witness discovery for the existing
Condensation certificate, including substitutions that identify independent
literal families. The resulting simultaneous substitution and explicit
inclusion for every parent literal are checked by the existing verified DAG rule.

When a proof stores a resolution conclusion modulo contraction, the bridge now
emits the exact first-order resolvent first and a separate checked Condensation
node to the producer's conclusion. A freshened condensation goal is transported
back with an explicit checked alpha/permutation node so numeric variable-ID
collisions in separately lowered clauses cannot become a trusted bridge rewrite.
All three transports fail closed when no exact certificate is found.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `eae89235237609f53b000de1ac9594019b912059`
- Exact implementation/tests commit: `8d96b440c2a0d12024bcb416d4745e5e11b3e030`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a condensed source plus a resolution-followed-by-condensation
chain, then rejects forged condensation and resolution conclusions. All 19
ignored bridge tests and 369 proof-kernel unit tests pass.

The full Dec-11 audit is `audit-v14.tsv`, compared with v13 using the same
888-proof eligibility convention. V14 is **283 `certified_dag_ir`, 30
`rejected_ir`, 575 `unknown`**, versus v13's 280 / 30 / 578. The only status
changes are:

- CASC-30 FNE `CSR115+6`: 34 checked nodes
- CASC-30 FNE `CSR115+98`: 41 checked nodes
- CASC-J12 FNE `CSR115+3`: 39 checked nodes

There are no certification regressions and no new rejected rows. The larger
`HWV107-1` experiment now passes ordinary first-order resolution discovery and
stops later at the 64-literal wire width ceiling; it remains Unknown and is not
credited. The 892-row raw rerun has 887 strict `VerifiedGood` and 5 `Unknown`,
matching the v13 rerun shape.

Evidence hashes:

- `verus-verification.log`: `b4d084a7dbec477d4c1025de65b00992aecaa7ce200dd7a56275f6eaf42c1352`
- `source-identities.sha256`: `a0376c1ed1289259a563ebec50631bc090e10ac8a36d1678ec4eaac5298efb0c`
- `audit-v14.tsv`: `30aa91cb2da9a75997744f4c18ff687ab1207bd3a8fa5774c1924b19732ce3e3`
- release `mrs-proover`: `bd4a82369f4c023d1982e0e37a5d980a646c5b7edacd962c70f5b866b341ee55`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering and all host witness discovery remain trusted; the
checked theorem covers only the resulting decoded IR DAG.
