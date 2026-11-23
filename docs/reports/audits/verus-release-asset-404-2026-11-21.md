# Verus CI installer 404 — 2026-11-21

> **Superseded on 2026-11-23:** the active pin is now the published Verus
> release `0.2026.11.22.1ce6a59`. CI consumes the checked-in manifest directly;
> the rolling-release resolver and release-URL encoding helper described below
> have been removed. This report remains the historical record for the 2026-11-21
> pin and its verification run.

## Finding

The failing CI step ran `formal/superposition-checker/install-verus.sh`. Its
`curl` returned HTTP 404 before checksum verification, extraction or Verus
verification, so the failing job produced no evidence about the formal source.

Two pin/URL issues were identified:

1. The pin targeted rolling tag `release/rolling/0.2026.11.18.a95764f`, whose
   GitHub release page had only GitHub-generated source archives, not the pinned
   `verus-...-x86-linux.zip` binary asset.
2. The installer interpolated a slash-containing tag as multiple URL path
   segments. GitHub's release download links encode the tag as one component
   (`release%2F...`). Correct URL encoding alone could not supply the missing
   11/18 asset.

## Fix

The checked-in pin now uses the published **rolling release**
`0.2026.11.21.cc615f2`, source commit
`cc615f27c3d3dec80a83324ed333e48f32d8686c`, with its Linux x86_64 archive
`verus-0.2026.11.21.cc615f2-x86-linux.zip`, checksum
`4b0b59b00050413d9c7bd96246ff6ddb3b1981c3390c28d8ed02f9bdc1aa0e97`, and
release-declared Rust `1.100.0-x86_64-unknown-linux-gnu` toolchain.

`install-verus.sh` obtains the URL from a tested `mrs-tools verus-release-url`
helper. It percent-encodes each tag/asset path component from the raw pin, so the
human-readable manifest remains the actual GitHub tag. The implementation and
unit test correctly encode multiple slashes, spaces and percent signs rather
than special-casing one version.

## Evidence

- The old raw and encoded 11/18 release-asset URLs both returned 404; the tag
  page/expanded asset list exposed source archives only.
- The new helper produces
  `https://github.com/verus-lang/verus/releases/download/release%2Frolling%2F0.2026.11.21.cc615f2/verus-0.2026.11.21.cc615f2-x86-linux.zip`.
- That URL downloaded successfully. The archive SHA-256 matched the pin. The
  actual installer completed extraction and installed the declared Rust
  toolchain in an isolated `RUSTUP_HOME`.
- `mrs-tools verus-check-version` accepted the installed executable as Verus
  0.2026.11.21.cc615f2 / Rust 1.100.0. The archive's `version.json` identifies
  the pinned full commit.
- The core's focused pinned Verus run reported 581 verified / 0 errors. The full
  gate then passed on this release: module counts were 5 / 581 / 5 / 5, runtime
  reproducibility and DAG regressions passed, and all 59 verifier-negative plus
  50 compiled-runtime mutations were rejected as expected. The run enabled
  `MRS_VERUS_BRIDGE_TESTS=1`, so the kernel bridge, ProoVer loaded-job bridge,
  and CLI shadow/gate controls passed as part of the gate.
- The gate recorded Verus binary SHA-256
  `c2ba0b04a0195bb76c25e340f3bc3eb5691a268056a733965d2fdf107a89d4d0` and
  verified-runtime SHA-256
  `f04b9495c87b57e548294bf1958f24ff2aea7c64b44b75474c2df555e65a6ccf`.
  Its full log and `version.json` are archived at
  [`docs/results/verus-release-asset-404-20261121/`](../../results/verus-release-asset-404-20261121/);
  the source-identity ledger binds the dirty working tree to the run. The gate
  used two Verus threads, two mutation workers, SMT rlimit 30 for the first-order
  core and the existing 900-second runtime-mutation compile ceiling. Independent
  runner CI reproduction was not performed.
- The required Nix-wrapped workspace gates also passed: `cargo check`,
  `cargo clippy --all -- -D warnings`, `cargo fmt --all --check`, and
  `cargo test --workspace` (including doctests).

This is an installer/toolchain correction, not a change to formal semantics or
an inference claim. No formal scope or limitations changed, and nothing was
pushed.
