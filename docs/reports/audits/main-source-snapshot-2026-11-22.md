# Selected input-closure snapshot in strict self-check — 2026-11-22

This is a bounded runtime F2 slice, not verified input fidelity.

## Change

Search parses the main problem from the `input_text` buffer read at run start.
During file-mode preparation, the include resolver records each selected include
edge, resolved path, selection list, and exact source text while lowering that
include. Stdin preparation does the same against the virtual `stdin.p` identity
under the required `--include-root`. The candidate coordinator stages these
snapshots into its private checker request. The strict loader reconstructs the
problem from the original main text plus those snapshots and rejects missing,
extra, or mismatched include edges; it does not reopen the included source paths.

The focused regression changes both the on-disk main problem and a selected
include after constructing the search snapshot, then requires strict
certification to accept the refutation using the captured bytes and selection.
Separate tests check that preparation records the selected source and that the
private checker staging round-trips the bytes and identity metadata. The
ProoVer input-identity report now includes path, selection, and SHA-256 for each
retained include source. Loader tests cover nested snapshots and reject missing,
extra, or mismatched include edges; an end-to-end CLI regression certifies an
included contradiction through the private checker for both file input and
stdin with `--include-root`.

## Remaining F2 boundary

This implements the file-mode and rooted-stdin runtime closure handoff, but it
does not prove that the bytes, parser, include resolver, AST lowering, symbol mapping, or
TPTP-to-formal-IR bridge preserve the original problem's meaning. Filesystem
authenticity and initial reads are trusted; source aggregation and temporary
snapshot storage do not have a verified aggregate memory bound. The claim remains
**implemented/pending verification**, not a soundness theorem. F2's formal byte
grammar, parser refinement, and verified selected-include contract remain open.

No formal source, support manifest, fixture, search rule, or default
certification policy changed in this slice. The Nix-wrapped workspace `check`,
Clippy (`-D warnings`), format check, full workspace tests, and `proover` feature
check pass. The full Verus gate is not a dependency of this ordinary Rust
change.
