# Verus published release gate — 2026-12-21 (definition-collapsed demodulation)

Bridge-only coverage for demodulation conclusions that collapse under the
adapter's existing equational-definition substitution. No Verus rule or wire kind
is added.

When a cited synthetic definition reduces an ordinary demodulation step to an
instance of one non-synthetic parent, the host emits that exact parent through
the existing checked `Instantiation` rule, with a checked kind-20 parent
freshening edge when needed. When every cited parent is synthetic definition
ancestry and the substituted conclusion is a unit reflexivity, the adapter emits
the existing zero-parent `Reflexivity` rule. The resulting reflexive nodes are
marked as synthetic definition ancestry and are pruned only if the final root no
longer depends on them; genuine ordinary disconnected nodes remain fail-closed.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `a49f42c44fadf6de77596b3c5176fe7781c9fbb9`
- Exact implementation/tests commit: `87698d05624af80ecedd3ad70c20fbec5e8177fe`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression covers the checked instantiation residual, the synthetic reflexivity
collapse, forged conclusions/parents, and genuine disconnected-node rejection.
All 21 ignored bridge tests and 369 proof-kernel unit tests pass.

The full Dec-11 audit is `audit-v16.tsv`, compared with v15 using the same
888-proof eligibility convention. V16 is **300 `certified_dag_ir`, 30
`rejected_ir`, 558 `unknown`**, versus v15's 295 / 30 / 563. The five new
certifications are:

- CASC-J12 UEQ: `GRP470-1` (321 checked nodes), `GRP479-1` (249),
  `REL042-1` (238)
- CASC-J13 UEQ: `REL012-2` (243), `REL042-1` (476)

There are no certification regressions and no new rejected rows. The two
`GRP422-1` rows pass the former first failure and stop later at another
unsupported demodulation chain. The 892-row raw rerun has 887 strict
`VerifiedGood` and 5 `Unknown`, matching v15.

Evidence hashes:

- `verus-verification.log`: `1ab36c0dd504f3b5f33457dfa032af188f079a5043253c78e25281ec65af6640`
- `source-identities.sha256`: `e26916d1791ecd12893b51c9f0de01d99f02f0ce3c8bd4db1a4521191986bd7c`
- `audit-v16.tsv`: `fbc0d8b157bd273345c9e39eeb0c0ad4d62da40ce501c84a3d1a569f1037d65e`
- release `mrs-proover`: `10720787eadd2ae732686948c05abb2975cc140c49aa77373901bf06b681ecc0`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, definition elimination and all host witness discovery
remain trusted; the checked theorem covers only the resulting decoded IR DAG.
