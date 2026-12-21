# Verus published release gate — 2026-12-21 (AVATAR split elaboration)

Bridge-only gate for the 28 Dec-11 proofs whose v12 first failure was
`avatar_split_clause`. The host continues to run `check_avatar_structure` as
the trusted authority for split metadata, component variable independence,
marker/component equivalence, branch contexts and SAT discharge. No AVATAR rule,
SAT trace or n-ary proof node is added to Verus or wire v1.

The adapter records a branch-local marker-to-component-complement environment
through the validated ancestry. Split/component/branch wrappers alias checked
ordinary source nodes, and later marker occurrences are erased into fresh
ordinary clauses. Resolution and subsumption steps replay with the existing
checked DAG rules; duplicate residual contexts use checked condensation,
weakening or permutation transports. The final SAT root is discharged by a
bounded resolution chain over the original AVATAR SAT-root ancestor closure.
Every emitted node is a pre-existing checked wire kind. Pruning is restricted to
that original closure, while AVATAR nodes disconnected from every SAT root and
genuine disconnected ordinary nodes remain fail-closed.

- Verus release: `0.2026.12.06.d8ac11a`
- Verus binary SHA-256: `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`
- Requested/effective Rust toolchain: `1.100.1-x86_64-unknown-linux-gnu`
- Compiled runtime SHA-256: `b42ed67996ffe40b87ab8cf64a978ce811dda83cc7990afafc3552b67853ceaa`
- Gate source parent: `80c5603e89e5549191906353c4869ee7f8eb1564`
- Exact implementation/tests commit: `4f6365f155068c224594571914667c0caaebdecd`
- Detected physical cores / Verus threads / mutation workers: `8 / 8 / 8`

The exact formal gate passes module counts `5 / 729 / 5 / 5`, reproducible
runtime/DAG regressions, and all `76 + 57` mutations. The focused ignored AVATAR
bridge test certifies a complete two-branch discharge and a reused-marker case,
then rejects forged split/component/SAT metadata plus disconnected AVATAR and
ordinary nodes. All 18 ignored bridge tests and 369 proof-kernel unit tests pass.

The final Dec-11 audit uses `audit-v13.tsv` in the baseline result directory.
Across 888 eligible proofs (including the solo `ALG049+1` rerun), v13 is
**280 `certified_dag_ir`, 30 `rejected_ir`, 578 `unknown`**, versus v12's
270 / 30 / 588. All 10 new certifications are former `avatar_split_clause`
first failures; there are no certification regressions and no new rejected rows:

- CASC-30 FNE: `LCL370+2`, `LCL373+2`, `LCL390+2`, `LCL403+2`
- CASC-J12 FEQ: `SWV237+1`
- CASC-J13 FNE: `CSR113+30`, `CSR113+4`, `CSR114+8`, `LCL373+2`, `LCL390+2`

Evidence hashes:

- `verus-verification.log`: `9fab1b0f1a27b6b382a6ec03614b7b21560736d4e406380703643c1061f88bae`
- `source-identities.sha256`: `ac5631e1bc3aeae882016224882f3acd741b3f9094169c508d6039669e171515`
- `audit-v13.tsv`: `1b49e2a3c289fd16f5cb1804aff307e0403cfc8575ba75d3673ce943f8026eb6`
- release `mrs-proover`: `b61089a1f50a1011fd2777860e1bbedcfcecd6dcda8226725696b73363466f10`

Independent-runner reproduction was not run. Original TPTP lowering, marker
elaboration and SAT metadata validation remain trusted bridge behavior; the
checked theorem covers only the resulting decoded IR DAG.
