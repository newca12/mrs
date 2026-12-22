# Verus published release gate — 2026-12-22 (definition-collapsed demodulation traces)

Bridge-only coverage for recorded demodulation traces that cite an equational
definition after definition substitution has collapsed that parent to reflexivity.
No Verus rule or wire kind is added.

The bridge skips a recorded no-op entry only when the cited equality is a unit
reflexivity and its wire node belongs to tracked definition or synthetic-definition
ancestry. Every remaining rewrite is materialized as an existing checked
Demodulation node. A trace with no real rewrite is not accepted by this path.
Ordinary reflexive citations are never erased; if disconnected, the exact Verus
root-closure contract rejects them.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `43a26671cef173398686377b8abd5444578a0485`
- Exact implementation/tests commit: `bef1adb168f8c5a6dc24935bffc89bb3a0fdb9ef`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a synthetic-definition no-op followed by seven checked
rewrites, then exercises forged conclusion/parent negatives, an ordinary
reflexive citation that is not erased, and genuine disconnected-input rejection.
All 24 ignored bridge tests and 369 proof-kernel unit tests pass. Direct-Cargo
`check`, `clippy --all -- -D warnings`, `cargo fmt --all --check`, and
`cargo test --workspace` also pass.

The full Dec-11 audit is `audit-v19.tsv`, compared with v18 using the same
888-proof eligibility convention. V19 is **339 `certified_dag_ir`, 31
`rejected_ir`, 518 `unknown`**, versus v18's 303 / 30 / 555. The 36 new
certifications are all UEQ demodulation-chain rows exposed after definition
substitution; the raw 892-row totals are 339 / 31 / 522, with 887 strict
`VerifiedGood` and 5 `Unknown`.

New certifications by edition:

- CASC-30: `ALG245-1`, `GRP419-1`, `GRP422-1`, `GRP655-12`, `GRP655-13`,
  `GRP655-14`, `GRP681-1`, `GRP688-1`, `REL021-1`, `REL026-3`, `REL027-1`,
  `REL031-1`, `REL045-2`
- CASC-J12: `ALG245-1`, `GRP442-1`, `GRP655-12`, `GRP660-13`, `LAT007-1`,
  `REL019-1`, `REL019-2`, `REL031-1`, `REL031-2`, `REL045-2`, `REL047-1`,
  `REL050-1`
- CASC-J13: `ALG245-1`, `GRP422-1`, `GRP442-1`, `GRP654-11`, `GRP655-12`,
  `GRP655-13`, `GRP681-1`, `LCL897-10`, `REL019-1`, `REL045-2`, `REL050-3`

There are no certification regressions. CASC-J12 `GRP184-3` newly reaches the
checker and is rejected because ordinary AC axioms `c6` and `c7` are disconnected
from the root closure; this is the intended fail-closed result, not a soundness
regression. `REL027-3` advances to a later unsupported ordinary AC-superposition
replay and is not credited.

Evidence hashes:

- `verus-verification.log`: `20eefff17d2d89bfba89ced8e1b606158fa7301f46588fd98f2328308046159d`
- `source-identities.sha256`: `1b84c574939ff42e34b806dd0f14950342b573c7261c1e5f5ef3cf6bd7290a28`
- `audit-v19.tsv`: `b52ece0d03c58436454db26783f1fa57707a73c8fd0b0b2472fbe0f326ebf2d6`
- release `mrs-proover`: `5199e32e9f024831f90a6fda0c61e9b99a1d26cb857706894c3244c7384fb607`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, definition ancestry tracking and recorded-trace selection
remain trusted; the checked theorem covers only the resulting decoded IR DAG.
