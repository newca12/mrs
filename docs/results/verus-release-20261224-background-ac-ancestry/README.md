# Verus published release gate — 2026-12-24 (background AC ancestry)

Bridge-only refinement of the V25 shadow adapter. No Verus rule or wire kind is
added, and the verified core is unchanged.

For `ac_superposition`, the bridge preserves the previous direct and cited-parent
replay path first. Only when that path cannot produce an exact transportable
ordinary replay does it add commutativity or associativity clauses from the exact
problem input set to the demodulation-equality corpus. Each added premise is emitted
as the existing `IndexedInput` kind at its exact lowered problem position; no
invented or anonymous AC premise is admitted. Selected equalities are materialized
as checked Demodulation edges before the existing ordinary Superposition replay.
Unused synthetic background inputs are pruned. If any background input is used,
the completed adapter DAG must contain every genuine proof node in the final root
ancestor closure; the adapter declines the replay rather than pruning or hiding a
disconnected original node. Cited-parent replay, AC witness discovery and the
bounded search order remain trusted host logic; acceptance remains decoded-IR
checking. This is a shape-clean ancestry slice and does not change n-ary AC syntax.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `d78937a2584e0db04f24ff7f38aefd621a1f9ce9`
- Exact implementation/tests commit: `6b05d7edaab290f3af110f1593a4c38b1221316e`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored bridge
regression certifies an exact omitted commutativity premise as checked ancestry in
nine nodes, prunes an unrelated background AC premise, and rejects a missing,
forged or genuine-disconnected proof. All 38 bridge tests (28 formerly ignored),
375 proof-kernel unit tests, the loaded-job bridge test, and the full direct-Cargo
battery pass.

The full 892-proof Dec-11 audit is `audit-v26.tsv`, compared with V25. Raw formal
results improve from 379 certified / 34 rejected / 479 unknown to **388
certified / 34 rejected / 470 unknown**; strict results remain 887 `VerifiedGood`
and 5 `Unknown`. Among the 887 strict-`VerifiedGood` rows, V26 certifies **388**,
rejects 34 and leaves 465 Unknown, versus V25's 379 / 34 / 474. The nine gains are:

- CASC-30 UEQ `GRP179-2` — 289 checked nodes
- CASC-30 UEQ `LCL109-6` — 327 checked nodes
- CASC-30 UEQ `REL020-2` — 999 checked nodes
- CASC-30 UEQ `RNG009-5` — 229 checked nodes
- CASC-30 UEQ `RNG009-7` — 419 checked nodes
- CASC-J12 UEQ `RNG009-7` — 459 checked nodes
- CASC-J13 UEQ `REL027-3` — 1185 checked nodes
- CASC-J13 UEQ `RNG009-5` — 244 checked nodes
- CASC-J13 UEQ `RNG009-7` — 405 checked nodes

There are zero certification regressions, zero rejection-set changes and no audit
timeouts. `MVA011-1` remains `Unknown`: its candidate background-assisted replay
connects the added premise but leaves a genuine original `IndexedInput` outside the
root closure, so the adapter declines it. No disconnected proof is converted into
an accepted result.

Evidence hashes:

- `verus-verification.log`: `97fa5d2d9964ea46e0e5787047991a243c9a9247c9876ff988f16615d5a0d5e2`
- `source-identities.sha256`: `d16243d96c775265558fb41b0689c96b2c0c19c5e3a9c326f0f50abae82f2baa`
- `audit-v26.tsv`: `219aa49dcf4d53dafd271f57534950e7726912a2e9386cd76b0e90339e774063`
- release `mrs-proover`: `fc431e798e305d86effef211feb79a95e4714300ec6969090805a1e212b7f884`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor
direnv. The pinned Verus executable and host linker used the prepared
GLIBC-compatible loader/linker wrapper. Independent-runner reproduction was not
run. Original TPTP lowering, AC ranking, trace interpretation and witness
discovery remain trusted; the checked theorem covers only the resulting decoded IR
DAG. N-ary AC rules and wire changes remain deferred.
