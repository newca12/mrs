# Main-source snapshot in strict self-check — 2026-11-22

This is a bounded runtime F2 slice, not verified input fidelity or immutable
include-closure certification.

## Change

Search parses the main problem from the `input_text` buffer read at run start.
For file-mode `--self-check` problems with `%include`, the coordinator used to
write a candidate proof to a temporary file and ask ProoVer's path loader to
reopen the main problem as well as its includes. The coordinator now passes the
original main text to `verify_text_with_include_root`, using the original
problem directory as the local include base. A changed main file can no longer
silently replace the main formulas between search preparation and candidate
checking.

The focused regression changes the on-disk main problem after constructing the
search snapshot, leaves a selected include available, and requires strict
certification to accept the refutation over the original main text. This makes
the previous reopen behavior fail the test.

## Remaining F2 boundary

Included files are still resolved and read from disk during candidate
certification. Their bytes, include selections, resolution paths, and source
identities are not captured as an immutable search-time closure. The parser,
include resolution, AST lowering, symbol mapping, and TPTP-to-formal-IR
refinement remain trusted. The change is therefore **implemented/pending
verification** at the end-to-end level, not a soundness proof. The F2 acceptance
gate remains open until the complete selected closure is shared by search and
certification and its supported byte-to-clause meaning is addressed.

No formal source, support manifest, fixture, search rule, or default
certification policy changed in this slice. The focused snapshot regression and
the required Nix-wrapped workspace `check`, Clippy (`-D warnings`), format check,
and workspace tests pass; the `proover` feature check passes as well. The full
Verus gate is not a dependency of this ordinary Rust change.
