# Verus release asset 404 repair evidence

See the [audit report](../../reports/audits/verus-release-asset-404-2026-11-21.md)
for the root cause and fix. This directory records the pin-specific validation
for the historical rolling release `0.2026.11.21.cc615f2`; it is not the
current pin (`0.2026.11.22.1ce6a59`).

- `verus-version.json`: metadata emitted by the downloaded verifier; it reports
  source commit `cc615f27c3d3dec80a83324ed333e48f32d8686c` and Rust
  `1.100.0-x86_64-unknown-linux-gnu`.
- Release archive: `verus-0.2026.11.21.cc615f2-x86-linux.zip`, SHA-256
  `4b0b59b00050413d9c7bd96246ff6ddb3b1981c3390c28d8ed02f9bdc1aa0e97`.
  The installer downloaded the asset through the encoded release URL, verified
  this digest, extracted it, and installed the declared Rust toolchain in an
  isolated `RUSTUP_HOME`.
- `verus-verification.log`: full successful `verify.sh` log, including source
  commit, verifier hash, requested/effective Rust toolchain, four Verus module
  results, deterministic runtime result, and all mutation outcomes.
- `source-identities.sha256`: hashes of the checked formal sources, manifests,
  relevant tooling, bridge tests, and Cargo workspace lock/configuration. The
  verification log's parent commit is `e9587ce1e7a9d1a67144448fe5afebd882277468`;
  this ledger binds the dirty working tree tested at that commit.

The full gate used two Verus threads, two mutation workers, first-order-core SMT
rlimit 30, and the existing 900-second runtime-mutation compile ceiling. It
passed with module counts `5 / 581 / 5 / 5`, runtime reproducibility and DAG
regressions, real kernel and ProoVer/CLI bridge controls, and all 59
verifier-negative plus 50 compiled-runtime mutations. The verified runtime hash
is `f04b9495c87b57e548294bf1958f24ff2aea7c64b44b75474c2df555e65a6ccf`.

This is local evidence; independent-runner CI reproduction has not been run.
The required Nix-wrapped Cargo `check`, Clippy (`-D warnings`), format-check, and
workspace-test gates also passed, including doctests.
