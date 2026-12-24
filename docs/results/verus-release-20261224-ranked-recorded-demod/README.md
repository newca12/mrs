# Verus published release gate — 2026-12-24 (ranked recorded-demodulation traces)

Bridge-only refinement of the V24 shadow adapter. No Verus rule or wire kind is
added, and the verified core is unchanged.

The producer-recorded `demodulation_steps(...)` path first retains the previous
breadth-first trace search and ordering. Only if that exact legacy search fails to
reach the producer conclusion does a goal-ranked fallback keep one closest state
per recorded step. The fallback has a 750,000-unit per-step work cap and a
4,000,000-unit total cap. Every retained transition carries the exact
Demodulation certificate discovered at that trace position. Materialization
checks that the certificate's target, equality and conclusion still match the
current DAG edge, then emits the existing checked Demodulation rule. Search order
and the one-state beam remain trusted host logic; acceptance remains decoded-IR
checking. The representation-wall census identified this slice as entirely
shape-clean: the affected rows fail on host substitution work, not on n-ary
syntax.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `dc3e0207060bccc0aabb3ab4fe23d3150141db47`
- Exact implementation/tests commit: `084a19f7a963e6912d59d124068876744ddecfcc`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a 12-rewrite recorded trace with `max_comparison_steps=64`,
a one-state fallback and 16 checked nodes. Forged conclusion, zero-work and
genuine disconnected-input mutations remain fail-closed. All 27 ignored bridge
tests, 374 proof-kernel unit tests, and the full direct-Cargo battery pass.

The full 892-proof Dec-11 audit is `audit-v25.tsv`, compared with V24. Raw formal
results improve from 365 certified / 34 rejected / 493 unknown to **379
certified / 34 rejected / 479 unknown**; strict results remain 887 `VerifiedGood`
and 5 `Unknown`. Among the 887 strict-`VerifiedGood` rows, V25 certifies **379**,
rejects 34 and leaves 474 Unknown, versus V24's 365 / 34 / 488. The 14 gains are:

- CASC-30 UEQ `LAT080-1` — 160 checked nodes
- CASC-30 UEQ `LAT085-1` — 326 checked nodes
- CASC-J12 UEQ `LAT093-1` — 320 checked nodes
- CASC-J12 UEQ `LAT094-1` — 146 checked nodes
- CASC-J12 UEQ `LAT095-1` — 261 checked nodes
- CASC-J12 UEQ `LAT390-1` — 158 checked nodes
- CASC-J13 UEQ `LAT083-1` — 213 checked nodes
- CASC-J13 UEQ `LAT085-1` — 326 checked nodes
- CASC-J13 UEQ `LAT092-1` — 116 checked nodes
- CASC-J13 UEQ `LAT093-1` — 332 checked nodes
- CASC-J13 UEQ `LAT094-1` — 146 checked nodes
- CASC-J13 UEQ `LAT095-1` — 272 checked nodes
- CASC-J13 UEQ `LAT389-1` — 140 checked nodes
- CASC-J13 UEQ `LAT390-1` — 163 checked nodes

There are zero certification regressions, zero rejection-set changes and no audit
timeouts. Three remaining rows (`LAT096-1` in CASC-30 and CASC-J13, plus
`LAT085-1` in CASC-J12) advance from the substitution-work ceiling to the
existing wire-token ceiling. The 34 V24 verifier rejections are unchanged.

Evidence hashes:

- `verus-verification.log`: `f72b18c9247bf1563b865fc7fe5a232acb502f0bf7507628e19cb9a15013cc7f`
- `source-identities.sha256`: `03c55c5b739136a02cc1cd9540f73752df43ec7f6097a43b8178fdb981ba5c64`
- `audit-v25.tsv`: `c938bd7c1573e4feeb1c6bffe5184bb84712f5ce580c82aa0e707c422bf3c502`
- release `mrs-proover`: `27daad49a656f75ae225fa5f1af85416724123ce1c7a6f2084262b330fb91a0b`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, ranking, trace interpretation and witness discovery
remain trusted; the checked theorem covers only the resulting decoded IR DAG.
N-ary AC rules and wire changes remain deferred.
