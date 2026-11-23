# Verus published release gate — 2026-11-23

This directory records the full local verification gate for the checked-in
Verus release pin `0.2026.11.22.1ce6a59`.

- Release tag: `release/0.2026.11.22.1ce6a59`
- Source commit: `1ce6a59bd72713cf486a7660097fe5ac57519617`
- Linux x86_64 archive: `verus-0.2026.11.22.1ce6a59-x86-linux.zip`
- Archive SHA-256: `c955d5958877f4f907cce80aa996d4239a481984829d82e325938c7bf242b0db`
- Requested/effective Rust toolchain: `1.100.0-x86_64-unknown-linux-gnu`
- Verus executable SHA-256: `c2ba0b04a0195bb76c25e340f3bc3eb5691a268056a733965d2fdf107a89d4d0`
- Verified runtime SHA-256: `6abb934d648415e4d5a991ef4ae71196cb06ffe327e4dc8fc8a172c96a7bca27`

`verus-version.json` is the metadata distributed with the downloaded release.
`verus-verification.log` records all four zero-error module runs (`5 / 668 / 5 / 5`),
reproducible runtime and DAG regressions, the kernel, ProoVer, and CLI
bridge suites, and the mutation gate (`69` verifier-negative and `55`
compiled-runtime cases). All mutations were rejected as expected.

The run used the isolated Verus Nix shell, four Verus threads, four mutation
workers, first-order-core SMT rlimit 30, and a 900-second runtime-mutation
compile ceiling. The worktree was dirty at source commit
`90945bf637884e5d49934ea571755bbb6add8709`; `source-identities.sha256` binds the
exact formal sources, installer, tooling, mutation inventories, and bridge
inputs checked by the run. A full independent-runner verification has not been
recorded.
