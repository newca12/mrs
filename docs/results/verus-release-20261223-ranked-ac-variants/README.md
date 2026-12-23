# Verus published release gate — 2026-12-23 (ranked AC parent variants)

Bridge-only refinement of the V22 AC replay paths. No Verus rule or wire kind is
added, and the verified core is unchanged.

For `ac_resolution` and `ac_superposition`, the bridge first preserves the prior
breadth-first parent-variant search and its 32-index pair window. Only when that
path cannot produce an exact certificate does it run a goal-ranked best-first
rewrite search: 16 depth, 192 states and 750,000 rewrite-work units, with a
128-index pair window. Every selected transition is replayed as an existing
checked Demodulation node. The resulting chains are materialized before the
existing Resolution or Superposition node, the producer conclusion still requires
exact checked transport, and every cited AC parent must remain in the checked
root ancestry. Search ordering and witness selection remain trusted host logic;
acceptance remains decoded-IR checking.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `ad42de2ce902b0fd2c0bba4a330c4d6cef4af635`
- Exact implementation/tests commit: `1e8cf335d70777c4511ef02cdc5ba2c30ae083a6`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a deep ranked AC-superposition path with a 128-state limit
and 12 checked nodes; its forged conclusion, unused-citation and genuine
disconnected-input cases remain fail-closed. All 26 ignored bridge tests, 374
proof-kernel unit tests, and the full direct-Cargo battery pass.

The full 892-proof Dec-11 audit is `audit-v23.tsv`, compared with V22. Raw formal
results improve from 346 certified / 32 rejected / 514 unknown to **353
certified / 32 rejected / 507 unknown**; strict results remain 887 `VerifiedGood`
and 5 `Unknown`. Under the same 888-proof eligibility convention, V23 certifies
**353**, rejects 32 and leaves 503 Unknown, versus V22's 346 / 32 / 510. The
seven gains are:

- CASC-30 UEQ `LAT022-1` — 585 checked nodes
- CASC-30 UEQ `LAT023-1` — 127 checked nodes
- CASC-30 UEQ `LAT174-1` — 327 checked nodes
- CASC-J12 UEQ `GRP184-1` — 639 checked nodes
- CASC-J13 UEQ `LAT017-1` — 192 checked nodes
- CASC-J13 UEQ `LAT157-1` — 741 checked nodes
- CASC-J13 UEQ `LAT174-1` — 301 checked nodes

There are zero certification regressions, zero new rejected rows and no audit
timeouts. Three residual rows move only to different downstream `unknown`
failures. The full
replay used four-way parallelism with a 360 s outer timeout and the final release
binary.

Evidence hashes:

- `verus-verification.log`: `9b6fde3a71c0ec02d3e6f1b3a0c67bc0310a8d126431288a1b5db7d3663a9da9`
- `source-identities.sha256`: `fbf50ceba87fc5b9bfcfe1900432b1197d7cbbcc964fd8979ad54089492728d6`
- `audit-v23.tsv`: `5f8284349212c7ffe423173caad6d959c5ba782fc95ebdca5e499b15a56949fd`
- release `mrs-proover`: `681da2429ecb4df0e9e55ff0282c87f4748d7aa2877b0fef3f18ca0b91d17516`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, search ordering, AC-symbol classification and witness
selection remain trusted; the checked theorem covers only the resulting decoded
IR DAG. N-ary AC rules and wire changes remain deferred.
