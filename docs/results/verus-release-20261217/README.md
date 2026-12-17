# Verus published release gate — 2026-12-17

Full formal gate for Verus release `0.2026.12.06.d8ac11a` at source
commit `f9a97dc2671e4191af27e7888d939c7e61005e01`, recorded after the
wire-ceiling raise (1,048,576 nodes/inputs, 256 MiB request cap,
1,000,000,000 work bound, 600 s / 4 GiB child limits) and the matching
runtime-regression bound updates in the bench tooling.

- Release tag: `release/0.2026.12.06.d8ac11a`
- Source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Linux x86_64 archive: `verus-0.2026.12.06.d8ac11a-x86-linux.zip`
- Archive SHA-256: `48b15010f46aa5a8f9bf3452dd8729643db2b99bd536dc74367310e15a156d0e`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Verus executable SHA-256: `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`

`verus-version.json` is the metadata distributed with the release asset
(same pin as the 2026-12-10 gate). `verus-verification.log` records the
zero-error specification checks (729 first-order-core items; module
counts `5 / 729 / 5 / 5`), reproducible runtime and DAG regressions,
bridge suites, and the complete mutation inventory
(`verifier_negative=76 compiled_runtime=57`) in a single gate run.
`source-identities.sha256` binds the exact checked files at the gate
commit. This is local same-host evidence at the same Verus pin; the
December 10 archive remains the previous gate record, and independent
runner verification was not run for this gate.
