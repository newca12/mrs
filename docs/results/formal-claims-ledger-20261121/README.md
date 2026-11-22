# Formal claim-ledger gate evidence — 2026-11-21

This local full gate accompanies the first machine-readable assurance ledger at
[`docs/reference/formal-claims.json`](../../reference/formal-claims.json) and its
[generated evidence summary](../../reference/formal-evidence.md). It does not
expand the decoded-IR theorem or certify the original TPTP input path.

- `verus-verification.log` records the successful pinned verification/runtime/
  bridge/mutation gate.
- `source-identities.sha256` binds the formal sources, support manifest, bridge
  code/tests, verifier scripts, Cargo inputs, and formal fixtures used by the
  run. The gate's parent commit is `41df100d24ee5c0795c03dca695ed2029fa30cff`;
  the working tree was dirty, so the file identities—not the parent commit
  alone—identify the checked inputs.
- Verus `0.2026.11.21.cc615f2` binary SHA-256:
  `c2ba0b04a0195bb76c25e340f3bc3eb5691a268056a733965d2fdf107a89d4d0`.
- The run used CPUs `0,2,4,6`, one logical CPU from each of four physical cores;
  the verifier detected four available CPUs and ran with four verifier threads
  and four mutation workers. The first-order core SMT rlimit was 30, and the
  runtime-mutation compile timeout was 900 seconds.
- Results: module checks `5 / 581 / 5 / 5`, reproducible runtime and DAG
  regressions passed, kernel/ProoVer/CLI bridge controls passed, and all 59
  verifier-negative plus 50 compiled-runtime mutations passed.
- Verified runtime SHA-256:
  `f04b9495c87b57e548294bf1958f24ff2aea7c64b44b75474c2df555e65a6ccf`.
- The ledger audit passed with eight claims, one gate, one exact corpus, 16
  source paths, and 26 corpus identities checked. All four required Nix-wrapped
  Cargo gates passed: `cargo check`, Clippy with warnings denied, format check,
  and `cargo test --workspace` (including the ledger drift/forgery controls).

The installer attempt in this session received an HTTP 404 before verification.
The gate therefore used an already-cached executable only after confirming its
SHA-256 and pinned version/toolchain; it did not treat the failed download as
verification evidence. Independent-runner reproduction was not performed.

This artifact is local gate evidence, not a self-authenticating attestation.
The separate 14-row corpus identity is recorded in the machine-readable ledger;
that finite regression corpus is not representative competition coverage.
