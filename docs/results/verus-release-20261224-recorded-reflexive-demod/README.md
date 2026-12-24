# Verus published release gate — 2026-12-24 (recorded reflexive demodulation)

Bridge-only refinement of the V26 shadow adapter. No Verus rule or wire kind is
added, and the verified core is unchanged.

A producer `demodulation_steps(...)` entry can become clause-identical after local
substitution or definition collapse. The adapter now retains that entry and emits
an exact no-op Demodulation certificate instead of discarding the recorded rewrite
as ineffective. The checked DAG therefore preserves the cited equality parent and
the full recorded ancestry. The target, equality, conclusion, position and
freshening/unifier witness are still checked by the existing decoded-IR
Demodulation rule; discovery and trace interpretation remain trusted host logic.
Ordinary reflexive inputs are not treated as synthetic and are not pruned. No
n-ary representation or wire extension is introduced.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `92b5e30860a074f9f68e710ba9fca58d7f75b73a`
- Exact implementation/tests commit: `661b7b56f9f726e2b0af45af0c91d7b3fb654a00`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies a trace containing a clause-identical ordinary reflexive
rewrite in seven checked nodes. Forged path, parent and conclusion mutations and a
genuine disconnected input remain fail-closed. All 38 bridge tests, 376
proof-kernel unit tests, the loaded-job bridge test, and the full direct-Cargo
battery pass.

The full 892-proof Dec-11 audit is `audit-v27.tsv`, compared with V26. Raw formal
results improve from 388 certified / 34 rejected / 470 unknown to **389
certified / 34 rejected / 469 unknown**; strict results remain 887 `VerifiedGood`
and 5 `Unknown`. Among the 887 strict-`VerifiedGood` rows, V27 certifies **389**,
rejects 34 and leaves 464 Unknown, versus V26's 388 / 34 / 465. The one gain is:

- CASC-30 UEQ `GRP179-3` — 283 checked nodes

There are zero certification regressions, zero rejection-set changes, no other
audit-detail changes, and no audit timeouts. The remaining shape-clean transport,
AC-search and wire-ceiling rows remain fail-closed.

Evidence hashes:

- `verus-verification.log`: `447d48d5212b6964e4d343940a1b5504633d45ba41e5c5f5cfcbe0ced6dd3b53`
- `source-identities.sha256`: `7f5b95f8d6b9cf701a6334ade2d62b5b66a506e7552ac252ea16aeb5242240ed`
- `audit-v27.tsv`: `c1704f3d483a1951793d3fde05bfb53913132a76bc53d1cbf35748f3588a8aa0`
- release `mrs-proover`: `ce484f516c5cfbb28155e9fe05e3c8bdbc6f00ada037f8ad92d38f3a93d2f2b0`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader/linker wrapper. Independent-runner reproduction was not
run. Original TPTP lowering, definition substitution, trace interpretation and
witness discovery remain trusted; the checked theorem covers only the resulting
decoded IR DAG. N-ary AC rules and wire changes remain deferred.
