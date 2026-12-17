# Verus published release gate — 2026-12-17 (synthetic-node pruning)

Adapter-only formal gate for the explicit pruning of disconnected synthetic
Verus DAG nodes. The gate ran from dirty parent
`795c02583cde2bf9dae661a170dfea4dc1c0ae95`; the retained source identity
manifest binds the complete adapter/test implementation subsequently committed
as `d694192`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

This host is RHEL 8 with GLIBC 2.28 and did not expose `nix` or `direnv`.
Cargo used the documented direct-Rust 1.100.1 fallback. The pinned Verus
release executable was copied into an RHEL-compatible launcher layout with an
absolute GLIBC 2.41 loader/tool wrapper for host compatibility; the version,
effective toolchain, and runtime evidence were checked by `mrs_tools`.

`verus-verification.log` records zero errors for module counts
`5 / 729 / 5 / 5`, reproducible runtime/DAG regressions, and the complete
mutation inventory (`verifier_negative=76 compiled_runtime=57`) in one run.
All 11 ignored `mrs-proof-kernel` bridge tests also passed separately against
the pinned runtime, including the 14-case corpus at exact node counts and every
forged/disconnected negative. `source-identities.sha256` binds the exact
formal and bridge sources; its SHA-256 is
`ab40f6b8256c8dcdf3b064eece5de20dfd9db582a3a9ad756051f3b3948f9847`.
Independent-runner reproduction was not run.
