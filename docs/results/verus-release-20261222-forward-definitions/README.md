# Verus published release gate — 2026-12-22 (forward definition dependencies)

Bridge-only coverage for equational definitions whose right-hand side mentions a
fresh definition introduced later in the proof. No Verus rule or wire kind is added.

The bridge precollects supported equational definition substitutions before
lowering ordinary proof clauses. The map is used consistently by earlier and
later clauses, so a synthetic definition node and the producer conclusion expand
the same forward dependency. Strict definition validation still runs in proof
order. Dependency cycles fail closed before expansion; recursive expansion also
has a 512-depth guard and the existing work meter.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `b8e9f5d27f00f51b559787b1b584fe01bd3b5660`
- Exact implementation/tests commit: `2f14140dab4d7e18bc4d4392706f2c3293790a1b`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a definition that references a later-introduced symbol, then
exercises forged conclusion/parent/role negatives, a cyclic definition graph and
genuine disconnected-input rejection. All 25 ignored bridge tests and 369
proof-kernel unit tests pass. Direct-Cargo `check`, `clippy --all -- -D warnings`,
`cargo fmt --all --check`, and `cargo test --workspace` also pass.

The full Dec-11 audit is `audit-v20.tsv`, compared with v19 using the same
888-proof eligibility convention. V20 is **342 `certified_dag_ir`, 31
`rejected_ir`, 515 `unknown`**, versus v19's 339 / 31 / 518. The three new
certifications are:

- CASC-30 UEQ `REL031-2` — 159 checked nodes
- CASC-30 UEQ `REL032-1` — 551 checked nodes
- CASC-J12 UEQ `REL043-2` — 365 checked nodes

There are no certification regressions and no new rejected rows. The 892-row raw
rerun has 887 strict `VerifiedGood` and 5 `Unknown`; its raw formal totals are
342 certified, 31 rejected and 519 unknown. `LAT168-1`, `LAT171-1` and related
rows advance to later fail-closed AC barriers and are not credited.

Evidence hashes:

- `verus-verification.log`: `f847124b827c36468c4c54424d21ca6299069403fc8fef6f52466449aaa29d33`
- `source-identities.sha256`: `2344cc511edad239f43aed5663a88a091a5cfc8d761954bf500a907e7950e151`
- `audit-v20.tsv`: `ffb732a770607fc63ef78dc01bc89d9d9c4d830d5f6d7386d83f27d091eeaf24`
- release `mrs-proover`: `ee6d7797ac3662e7d12211dd7edad2265ff1e9bc763b9c07bc8da3c13bd8b75b`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, definition precollection, cycle/depth policy and host
witness selection remain trusted; the checked theorem covers only the resulting
decoded IR DAG.
