# Verus subsumption pivot-weakening audit — 2026-12-28

Bridge release audit over the refreshed `main` cone-slicing baseline. This is a
narrow adapter correction using existing checked Wire-v1 inference paths; it is
not a Wire-v2, n-ary, AC, or production AVATAR-semantics expansion.

A `subsumption_resolution` proof node can use an active clause that subsumes the
target after the removed target pivot is complemented, without that complement
already appearing in the active clause. The verified SR certificate requires an
explicit complementary active pivot. The host adapter therefore synthesizes a
freshly variable-separated complement, proves the augmented active clause by the
existing checked Weakening rule, and then replays the ordinary checked
Subsumption-Resolution certificate. The producer label is not trusted, and both
original cited parents remain in the final root ancestry.

This path preserves the full producer citation cone with or without host backward
cone slicing. A focused positive test certifies both pruning modes with one
synthetic Weakening edge, a forged conclusion fails, and a separate genuinely
unrelated proof node is rejected by the compiled checker's root-closure contract
when pruning is disabled.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled Wire-v1 runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `15215569185e048f06fd23074519f19f5f38f6cd`
- Exact implementation/tests commit: `2120832ff5b449418bcb035965d5b01dcae60859`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes the refreshed module set (`target_rigidity`, N-ary
pilot, first-order core, superposition checker, variable superposition, cone pilot,
AC pilot), reproducible Wire-v1 runtime/DAG regressions, and all mutations. All 40
proof-kernel bridge tests, 387 proof-kernel unit tests, the loaded-job bridge test,
and the full direct-Cargo battery pass.

The exact 892-proof Dec-11 replay is `audit-sr-pivot-weakening.tsv`, compared directly
with the preceding refreshed cone audit. Raw formal results move from **425
certified / 0 rejected / 467 unknown** to **426 certified / 0 rejected / 466
unknown**. Strict results remain 887 `VerifiedGood` and 5 `Unknown`.

The transition is exact and compatibility-safe:

- all 425 preceding certifications remain certified;
- only CASC-J12 FEQ `PUZ078+1` changes, from Unknown at `c93361` to
  `certified_dag_ir` with 356 checked nodes;
- no `certified_dag_ir` row regresses;
- no Unknown detail changes for the remaining 466 rows;
- there are no outer exits or audit timeouts.

For `PUZ078+1`, cited target `c93300` and cited active parent `c469` remain in the
root closure. A checked Weakening edge materializes the missing complement of
the deleted `~def_statement3_0` pivot, and the following checked SR node derives
the producer conclusion. The same row certifies with `--no-prune`, so this gain
does not depend on dropping the other citation. No V2 serialization or host-only
proof-shape witness is counted as certification evidence.

Evidence hashes:

- `verus-verification.log`: `f249f3b7cdcbc686c1a1e4c9581cd4531aa8f6ec60983afd42b4c4a8e1b1d6b6`
- `source-identities.sha256`: `a481939dc04b21d2ad25e819d7cd0423e63d946fe9ff7a46ad87767fb19098f3`
- `audit-sr-pivot-weakening.tsv`: `69dfccacc6c1f132326e610fbf13bcc6edc341ebea9d3881cd3f6e0810349330`
- release `mrs-proover`: `dca5ab0e9095f8bd0283652b5fecf2a510c0f555d71af72bade11b1718f463d5`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor direnv.
The pinned Verus executable and host linker used the prepared GLIBC-compatible
loader/linker wrapper. Independent-runner reproduction was not run. TPTP parsing,
lowering, pivot selection, freshening and witness discovery remain trusted; the
checked theorem covers only the resulting decoded IR DAG.
