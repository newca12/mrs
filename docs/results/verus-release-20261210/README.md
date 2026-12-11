# Verus published release gate — 2026-12-10

This directory records the current toolchain and full formal gate for Verus
release `0.2026.12.06.d8ac11a`.

- Release tag: `release/0.2026.12.06.d8ac11a`
- Source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Linux x86_64 archive: `verus-0.2026.12.06.d8ac11a-x86-linux.zip`
- Archive SHA-256: `48b15010f46aa5a8f9bf3452dd8729643db2b99bd536dc74367310e15a156d0e`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Verus executable SHA-256: `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`

`verus-version.json` is the metadata distributed with the release asset.
`verus-verification.log` records the zero-error specification checks, runtime
and DAG checks, bridge suites, and the complete mutation inventory. The current
Verus release verifies 727 first-order-core proof items and requires an SMT
resource limit of 60 for the main checker. One runtime mutation needs a 240
SMT limit and a 900-second compile ceiling on this host; the remaining runtime
mutants use the 60 limit.

The mutation inventory was completed in split form: the bulk verifier/runtime
mutants ran with four workers, and the one slow runtime mutant was rerun alone
with an SMT limit of 240 and a 900-second ceiling. The current scripts now
select one worker per physical core by default; on this two-core/four-thread
host that is two workers rather than four. The producer worktree was dirty at
source commit `c4d2cb66df8dda3a40e6d714f23a246aba680d93`;
`source-identities.sha256` binds the exact checked files. This is the current
release pin, while the November 23 archive remains historical evidence for the
previous Verus release.
