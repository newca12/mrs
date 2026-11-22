# Formal pilot-retirement gate evidence — 2026-11-22

This local full gate verifies the support-manifest retirement of the ground-unit
and fixed-variable-schema pilots. The pilots remain checked examples but are
not active DAG/wire support. No generic-core proof source or inference behavior
changed.

- `verus-verification.log` records Verus `0.2026.11.21.cc615f2`, Rust
  `1.100.0-x86_64-unknown-linux-gnu`, zero module errors, reproducible runtime,
  bridge/CLI controls, and the 59/50 mutation pass.
- `source-identities.sha256` binds the formal sources, changed support manifest,
  bridge code/tests, verifier scripts, Cargo inputs, and formal fixtures. The
  parent commit is `5fdd65ec8c38395342b213ec60bc1b2cffa8fc9d`; the dirty working
  tree is identified by the file hashes.
- The run used CPU affinity `0,2,4,6` (one logical CPU per physical core), four
  verifier threads, four mutation workers, first-order-core SMT rlimit 30, and
  the 900-second runtime-mutation compile limit.
- Results: module checks `5 / 581 / 5 / 5`, actual kernel/ProoVer/CLI bridge
  tests, reproducible runtime/DAG regressions, and 59 verifier-negative plus 50
  compiled-runtime mutations passed. Runtime SHA-256:
  `f04b9495c87b57e548294bf1958f24ff2aea7c64b44b75474c2df555e65a6ccf`.

The gate used a cached Verus executable only after its SHA-256 and pinned version
were confirmed. Independent-runner reproduction was not performed. This record
does not establish end-to-end TPTP soundness or production certification.
