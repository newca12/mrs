# Verus published release gate — 2026-12-17 (FOF bridge slice)

Full formal gate for Verus release `0.2026.12.06.d8ac11a` at source
commit `bd108d58a42b08cb488949d8c39f089a4aa14f9f`, recorded after the
bridge gained FOF problem clausification (inputs clausified with the
producer's clausifier, transformation-chain aliasing, predicate-
definition binding, unused-input pruning). The Verus core is unchanged
from the 2026-12-17 ceiling gate; this run re-verifies it together
with the enlarged bridge test suite.

- Release tag: `release/0.2026.12.06.d8ac11a`
- Source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Linux x86_64 archive: `verus-0.2026.12.06.d8ac11a-x86-linux.zip`
- Archive SHA-256: `48b15010f46aa5a8f9bf3452dd8729643db2b99bd536dc74367310e15a156d0e`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Verus executable SHA-256: `e3ae645e2621ca57ad29425dbd440fde8ea6e9616b051daf8d08951849530cb8`

`verus-version.json` is the metadata distributed with the release asset
(same pin as the earlier 2026-12-17 gate). `verus-verification.log`
records the zero-error specification checks (729 first-order-core
items; module counts `5 / 729 / 5 / 5`), reproducible runtime and DAG
regressions, bridge suites (including the new FOF clausification
test), and the complete mutation inventory
(`verifier_negative=76 compiled_runtime=57`) in a single gate run.
`source-identities.sha256` binds the exact checked files; it is
identical to the earlier 2026-12-17 gate's manifest because the
checked Verus sources did not change between the two runs (the FOF
slice is adapter-side). Independent runner verification was not run
for this gate.
