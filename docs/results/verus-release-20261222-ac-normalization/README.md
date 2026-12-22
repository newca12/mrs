# Verus published release gate — 2026-12-22 (directed AC normalization)

Bridge-only coverage for multi-parent `ac_normalization` conclusions that can be
elaborated into a sequence of existing checked Demodulation edges from the cited
commutativity/associativity axioms. No Verus rule or wire kind is added.

The host ranks AC rewrite states with a structural canonicalization heuristic.
The score only orders search: a state is retained only when every transition is
an exact locally discovered Demodulation step, and the final clause must reach
the producer conclusion through the existing checked output transport. Search is
bounded by depth 64, 4,096 states and 4,000,000 rewrite-comparison work units.
Every cited AC parent must remain in the checked ancestry; an unused citation is
left disconnected and rejected by the Verus root-closure contract.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `27885d2495a6e329e2dc8dd035975fb8be044bda`
- Exact implementation/tests commit: `1e0aaa9cbef964ea5350d2e988ab3b62312a852f`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a four-rewrite AC normalization, then exercises zero-work /
zero-state limits, forged conclusion and parent mutations, an unrelated cited AC
axiom and genuine disconnected-input rejection. All 26 ignored bridge tests and
369 proof-kernel unit tests pass. Direct-Cargo `check`, `clippy --all --
-D warnings`, `cargo fmt --all --check`, and `cargo test --workspace` also pass.

The full Dec-11 audit is `audit-v21.tsv`, compared with v20 using the same
888-proof eligibility convention. V21 is **345 `certified_dag_ir`, 32
`rejected_ir`, 511 `unknown`**, versus v20's 342 / 31 / 515. The three new
certifications are:

- CASC-J12 UEQ `LAT044-1` — 290 checked nodes
- CASC-J13 UEQ `LAT152-1` — 121 checked nodes
- CASC-J13 UEQ `LAT153-1` — 263 checked nodes

There are no certification regressions. CASC-J13 `LAT018-1` newly reaches the
checker and is rejected because the search-exposed decoded DAG retains genuine
ordinary disconnected proof nodes (`c36`, `c118`, `c144` and descendants). This is
the intended fail-closed root-closure result, not a soundness regression. The
892-row raw totals are 345 certified, 32 rejected and 515 unknown, with 887 strict
`VerifiedGood` and 5 `Unknown`. Other normalization rows advance to later
fail-closed AC-superposition barriers and are not credited. The 8-way audit pass
hit the 200 s outer ceiling on the already-slow `BIO005+1`, `BIO006+1` and
`CSE007+1` rows (V20 elapsed about 172–174 s), and strict `SWV380+1` timed out
under contention. Their rows were superseded by solo reruns at the same final
binary: the three BIO/CSE rows remain certified and `SWV380+1` reproduces its
`clausified premise has no clauses` result.

Evidence hashes:

- `verus-verification.log`: `2de65b365453b838d74269447c47550b686ad2110ff14f8918acbde511d585b2`
- `source-identities.sha256`: `61609fc85fee0ff14203fb303dbec8ae671d94ab63439658bfa2f614b90c0151`
- `audit-v21.tsv`: `e90948e0dc5927744d5858fb67b42c7add86e85a7f5db34f207e4539816e8465`
- release `mrs-proover`: `7791898dc2ff3a522a7c310edc4ef768df52904aa9b4fe59383f70d330d1ca50`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, search heuristics, AC-symbol classification and witness
selection remain trusted; the checked theorem covers only the resulting decoded
IR Demodulation DAG.
