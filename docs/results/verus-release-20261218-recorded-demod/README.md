# Verus published release gate — 2026-12-18 (recorded demodulation trace)

Bridge-only gate for replaying MRS `demodulation_steps(...)` traces as existing
verified Demodulation DAG nodes. `source-identities.sha256` binds the exact
adapter, tests, formal sources, manifests and tooling at this slice. The gate ran
from dirty parent `497e317dc0011cbd5be5ce7aee8efb858a7d1fd2`; the exact checked
sources were subsequently committed as `2be6c2b595d20fdb03235ef6d03847f2533cf600`.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus source commit: `d8ac11accc6e2977d3f2b528d81cca437b47f18f`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Patched RHEL launcher SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

Each recorded trace entry names a cited equality, literal and exact term path.
The bridge backtracks only over the two orientations of that equality, applies
the rewrite to an owned intermediate clause, and emits a checked Demodulation
node for every resulting step. It does not trust the trace: malformed paths,
invalid parent indices, unsupported non-unit equalities, work/size overflows,
and nonmatching endpoints fall back to the bounded search path and then fail
closed. Final literal/alpha normalization remains a separate checked transport.

The new ignored bridge regression uses seven recorded rewrites, beyond the old
six-step host search cap, and includes a forged conclusion. All ignored bridge
tests pass, and the 14-case corpus retains exact node counts and disconnected
input negatives.

`verus-verification.log` records zero errors for module counts
`5 / 729 / 5 / 5`, reproducible runtime/DAG regressions, and the complete
mutation inventory (`verifier_negative=76 compiled_runtime=57`) in one run.
On the Dec-11 shadow corpus, v9 certifies 171 of 888 eligible proofs; the 192
v8 demodulation-discovery first failures become 81 certifications, 8 genuine
disconnected-node rejections, and 103 later first failures.

Source identity manifest SHA-256:
`5357c9a68ffb32e560512bd32e5f45d6839093a1bbb0b4ff778b79ecb266ad5f`.
Independent-runner reproduction was not run.
