# Verus published release gate — 2026-12-23 (alpha-insensitive AC search ordering)

Bridge-only refinement of the V21 directed `ac_normalization` replay. No Verus
rule or wire kind is added.

The structural key used to order AC rewrite states now treats all lowered
variable IDs as one alpha-equivalence class. This affects search ordering only:
every retained transition still requires an exact existing Demodulation
certificate, and the producer conclusion still reaches the wire checker through
checked alpha/permutation transport. The 64-depth, 4,096-state and 4,000,000-work
caps remain unchanged.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `7b6821ef6678ac1f68cb8ba99aaf3c071dfa8eba`
- Exact implementation/tests commit: `db913d376c46427f286e57a83fc228bae3089a10`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies an alpha-renamed four-rewrite normalization with a 64-state
cap; the V21 variable-ID-sensitive ordering fails that bounded case. Existing
zero-work/state, forged-parent/conclusion, unrelated-citation and
disconnected-input negatives remain intact. All 26 ignored bridge tests and 374
proof-kernel unit tests pass. Direct-Cargo `check`, `clippy --all --
-D warnings`, `cargo fmt --all --check`, and `cargo test --workspace` also pass.

The full Dec-11 audit is `audit-v22.tsv`, compared with v21 using the same
888-proof eligibility convention. V22 is **346 `certified_dag_ir`, 32
`rejected_ir`, 510 `unknown`**, versus v21's 345 / 32 / 511. The one new
certification is:

- CASC-J12 UEQ `LAT153-1` — 227 checked nodes

There are no certification regressions and no new rejected rows. The 892-row raw
totals are 346 certified, 32 rejected and 514 unknown, with 887 strict
`VerifiedGood` and 5 `Unknown`. The 8-way audit hit the 200 s outer ceiling on
the already-slow `BIO005+1`, `BIO006+1` and `CSE007+1` rows and strict contention
timing on `SWV380+1`; solo reruns at the exact final binary restored their prior
outcomes.

Evidence hashes:

- `verus-verification.log`: `1a468689668406095c1e214d69e48b17567b9063d23ce2f7d572d31606709c2f`
- `source-identities.sha256`: `4edf31ed356c3c41fe74c5abe4953bfaf1e8acd5a0ca1f2090fdcf39c15c2289`
- `audit-v22.tsv`: `fd8169cbe91b18a89eb05b9c798b58a9560d816e11b14df051ab5d5773b0a1be`
- release `mrs-proover`: `fcedb2618392905c8a2c207cdbcc26e07a60a08859006b28d2c3a570c92325e6`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, search ordering, AC-symbol classification and witness
selection remain trusted; the checked theorem covers only the resulting decoded
IR Demodulation DAG.
