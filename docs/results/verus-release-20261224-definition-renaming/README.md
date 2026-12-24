# Verus published release gate — 2026-12-24 (definition-renaming transport)

Bridge-only refinement of the V23 FOF clausification path. No Verus rule or wire
kind is added, and the verified core is unchanged.

A multi-parent `definition_renaming` node is now rechecked with the strict
kernel's exact bounded formula rule. When that succeeds, the bridge aliases the
renamed node to the original premise's exact clausified IndexedInput candidate
set, after requiring every cited definition's nonempty candidate set to be
entirely represented within that source set. Generated definition inputs remain
synthetic. Existing synthetic pruning and root-closure checks are unchanged; if
the transported proof leaves any genuine ordinary node disconnected, the
verified checker rejects that DAG. No decoded-IR rule is invented for the FOF
label: downstream CNF/resolution steps still replay as existing checked nodes.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `c22dc4d556ee6d1ae9e4d8a94d9f818d491d9a24`
- Exact implementation/tests commit: `eed853f5128a204d9581302569ac1c0521e3e7ff`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a producer-style definition-renaming chain at 17 checked
nodes. Forged parent order, forged conclusion, zero definition/unfold budgets and
a genuine disconnected input all fail closed. All 27 ignored bridge tests, 374
proof-kernel unit tests, and the full direct-Cargo battery pass.

The full 892-proof Dec-11 audit is `audit-v24.tsv`, compared with V23. Raw formal
results improve from 353 certified / 32 rejected / 507 unknown to **365
certified / 34 rejected / 493 unknown**; strict results remain 887 `VerifiedGood`
and 5 `Unknown`. Among the 887 strict-`VerifiedGood` rows, V24 certifies **365**,
rejects 34 and leaves 488 Unknown, versus V23's 353 / 32 / 502. The 12 gains are:

- CASC-30 FEQ `ALG210+2` — 76 checked nodes
- CASC-30 FEQ `NUM587+1` — 26 checked nodes
- CASC-30 FEQ `SWW102+1` — 156 checked nodes
- CASC-J12 FEQ `ALG210+2` — 81 checked nodes
- CASC-J12 FEQ `LCL510+1` — 155 checked nodes
- CASC-J12 FEQ `LCL519+1` — 158 checked nodes
- CASC-J12 FEQ `LCL538+1` — 43 checked nodes
- CASC-J12 FEQ `SWC092+1` — 70 checked nodes
- CASC-J12 FEQ `SWC101+1` — 57 checked nodes
- CASC-J12 FEQ `SWC258+1` — 28 checked nodes
- CASC-J13 FEQ `LCL484+1` — 24 checked nodes
- CASC-J13 FEQ `SWW102+1` — 149 checked nodes

There are zero certification regressions and no audit timeouts. Two rows newly
reach the verified DAG root-closure rejection: CASC-J13 FEQ `GEO085+1` and
`NUM853+2`; the 32-row V23 `rejected_ir` set is otherwise unchanged. Their
genuine disconnected nodes are retained and rejected rather than silently
pruned. Of the other 33 residual rows, 18 reach arity/fragment limits, 11 remain
unsupported definition shapes, and four expose later replay barriers.

Evidence hashes:

- `verus-verification.log`: `e81d43c24a5475937275fa6aa1cec256ccd18374778f64b42709be7ffaf2fad3`
- `source-identities.sha256`: `b2889112b26973c4eb2940f044b31652d2aa827cc35cbb42c24aa760129484da`
- `audit-v24.tsv`: `2cefaebfb86fa4e063e8528adb5efba4c3c864ad5249f1a50aa0d0a54afe8724`
- release `mrs-proover`: `625b13698937b9eeb1c93212e81a98536e23325552ef7627f0460565255aa008`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader wrapper. Independent-runner reproduction was not run.
Original TPTP lowering, definition-renaming search/relation checking and FOF
clausification remain trusted; the checked theorem covers only the resulting
decoded IR DAG. N-ary AC rules and wire changes remain deferred.
