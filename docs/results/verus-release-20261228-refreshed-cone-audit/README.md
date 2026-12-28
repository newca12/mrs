# Verus refreshed formal audit — 2026-12-28 (cone slicing and AVATAR transport compatibility)

Bridge release audit over the refreshed `main` branch, compared with V27. This is
not a Wire-v2 or production N-ary cutover. The installed runtime remains the
verified Wire-v1 checker. The host-only V2 serializer and the standalone n-ary,
AC and cone pilots are diagnostic/formal study artifacts, not runtime certification
paths.

The refresh enables backward-cone proof slicing by default in `mrs-proover` while
preserving the compiled checker's full root-closure requirement on the sliced
wire buffer. Off-root proof nodes are removed and all dependencies are remapped by
the trusted host adapter; the standalone cone pilot proves the abstract cone
soundness condition, not host TPTP-to-wire construction. `--no-prune` keeps the
historical full-buffer policy available. The bridge also performs lazy premise
inclusion, exact producer demodulation-certificate retention and stricter AVATAR
component transport.

This release adds one compatibility correction to that refresh: variables from an
AVATAR marker replacement are freshened against the locally lowered component
before marker erasure. Split components are already required by the strict AVATAR
gate to be variable-disjoint. This avoids a local Var-ID collision without merging
the component and complement variable domains; the resulting reconstructed clause
must still transport to the source by an exact checked literal/alpha permutation or
condensation. Forged component shape and branch metadata remain fail-closed.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled Wire-v1 runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `a80eb3c3680d81ed4d19d79193999424a384f0d9`
- Exact implementation/tests compatibility commit: `277131e59273e9f1cd344d76b4f15500beed8345` after parent `a80eb3c3680d81ed4d19d79193999424a384f0d9`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes the refreshed module set (`target_rigidity`, N-ary
pilot, first-order core, superposition checker, variable superposition, cone pilot,
AC pilot), reproducible Wire-v1 runtime/DAG regressions, and all mutations. Focused
and full bridge regressions include the AVATAR variable-collision positive, forged
component/metadata negatives, root-cone slicing, exact demodulation certificates,
and lazy premise controls. All 39 proof-kernel bridge tests, 386 proof-kernel unit
tests, the loaded-job bridge test, and the full direct-Cargo battery pass.

The full 892-proof Dec-11 audit is `audit-refresh.tsv`, compared directly with V27.
Raw formal results move from **389 certified / 34 rejected / 469 unknown** to
**425 certified / 0 rejected / 467 unknown**. Strict results remain 887
`VerifiedGood` and 5 `Unknown`. Among the 887 strict-`VerifiedGood` rows, the new
result is 425 certified and 462 Unknown, versus V27's 389 certified, 34 rejected and
464 Unknown.

The transition is exact and compatibility-safe:

- all 389 V27-certified proofs remain certified;
- all 34 V27 `rejected_ir` rows become `certified_dag_ir`;
- two V27 Unknown rows become certified: `casc-30 ueq MVA011-1` and
  `casc-30 feq LCL518+1`;
- zero V27-certified proof regresses;
- strict statuses are unchanged;
- there are no outer exits or audit timeouts.

The 34 rejection recoveries are due to host backward-cone slicing, not removal of
the decoded-IR checker requirement: each emitted wire buffer is still fully
root-closed and every retained node is replayed. The MVA row's formerly disconnected
background-AC ancestry is off the selected refutation cone. The two non-rejection
gains come from the refreshed exact certificate/lazy-premise work. The current
AVATAR freshening correction preserves the ten V27 certifications that the initial
refreshed transport otherwise lost to local Var-ID collisions.

The remaining 467 Unknown rows are not an assurance claim for the host-only V2
work. The V2 audit synthesizes 643 host requests versus 403 V1 requests (240 V2-only
rows), but V2 runtime dispatch remains fail-closed because no verified V2 decoder
or full n-ary calculus exists. No n-ary row is counted as certified.

Evidence hashes:

- `verus-verification.log`: `58545fa940f50fdb07906cd73db97adeaa24aa3e160c7cca6b8d5a6a27a163ac`
- `source-identities.sha256`: `833f92c46831bc4c65c0362c89b6b38b352c8c1a559df861b0be1bd85b16f24a`
- `audit-refresh.tsv`: `46d0202bf39eab5ae5ff2c01686f04d74f2b785ae16919091140ffc569aeff3d`
- release `mrs-proover`: `70058ba24ca81a3b3b1a888a5b20e31eff9c4f7e8d166fb607d95ea4db506068`

RHEL 8 direct-Cargo fallback was used because this host has neither Nix nor direnv.
The pinned Verus executable and host linker used the prepared GLIBC-compatible
loader/linker wrapper. Independent-runner reproduction was not run. TPTP parsing,
lowering, host cone construction/remapping, AVATAR environment construction,
marker erasure and witness discovery remain trusted; the checked theorem covers
only the resulting decoded IR DAG (plus the separate standalone pilots).
