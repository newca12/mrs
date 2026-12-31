# Input-closure/provenance study results — 2026-12-31

These are study-only measurements from embedded synthetic fixtures and a
bounded static scan of external archived proof/problem trees. No archive is
stored here. Regenerate with:

```sh
bash docs/results/input-closure-provenance-20261231/regenerate.sh
```

The script uses Nix wrappers for Cargo and the pinned Verus runtime build,
`/mnt/data/EDLA/campaign-casc-{30,j12,j13}-20261211`,
`/mnt/data/EDLA/problems`, and `/mnt/data/EDLA/TPTP-v10.0.0`. It verifies
archived proof byte lengths against the recorded headerless 892-row audit.
The default census is round-robin by edition/division, at most 512 KiB per
proof and 16 MiB total proof text. Its run is reproducible from the named
command and those external paths; per-row hashes identify the rows actually
parsed. The remaining rows are counted as cap-skipped, not imputed.
The proof-byte budget does not cap problem/include-source bytes: the existing
loader has depth/file-count limits but no aggregate source-byte ceiling. This
is a bounded census over these specified archives, not a general memory bound.

| File | Evidence class | Contents / limits |
|---|---|---|
| `input_closure_diagnostic.tsv` | synthetic; strict + host + formal-shadow separated | 15 embedded diagnostic cases. Host `request_ok` is request synthesis only; formal `certified_dag_ir` applies to the generated decoded DAG, not the original TPTP text. |
| `input_closure_trace.tsv` | synthetic; opt-in host diagnostics | Per-problem-formula triggers, selected/skipped status, produced/supported/filtered clause counts, provisional/final input positions, background-AC candidate/selection/root-use flags, plus strict-vs-bridge leaf alignment and alternative-match records. `-` denotes a non-applicable field. |
| `input_closure_diagnostic_summary.tsv` | synthetic summary | Strict certified/rejected, host request success/error, and formal-shadow certified/rejected/unknown counts. Host preflight errors are not formal rejections. |
| `input_closure_census.tsv` | regenerated static proxy | Per parsed archived row with audit label, proof/problem counts and hashes, name/role candidate counts, modeled selection triggers, safe-shape clause estimates, and representation-shape proxies. Exact leaf positions and skip maps are not collected by this static pass; the new trace API reports them for explicit per-run diagnostics. |
| `input_closure_summary.tsv` | mixed recorded + regenerated static | Full recorded 892-row audit classifications/details are separated from the bounded sample totals and its byte caps. Detail flags for clause-width and AC/transport overlap primary residual categories. |
| `archive-inventory.tsv` | regenerated input inventory | Read-only `.s` proof-file counts and bytes by campaign edition. |
| `tptp-library-inventory.tsv` | regenerated input inventory | Read-only TPTP-v10 `.p`/`.ax` file counts, aggregate bytes, and per-extension maximum file size; it does not parse the entire library. |
| `formal-runtime-evidence.json` | recorded build sidecar | Hash-pinned Wire-v1 runtime evidence. The binary is not committed. |
| `formal-runtime-build.log` | recorded build log | Pinned Verus version/toolchain, 729 verified items, zero errors, and runtime hash. |
| `source-identities.sha256` | regenerated identity record | Recorded audit, external runtime executable, and its sidecar. |
| `regenerate.sh` | reproduction command | Runs the diagnostics, bounded census, runtime setup when needed, summary, and inventory. |

The census's FOF clause-count numbers are generated only for a safe
conjunction-of-literals/clauses subset using the separate lightweight
`mrs-proover::lower` + `mrs-cnf` path. They are not exact verified-bridge
lowering results. Empty estimates, unselected formulas, arity-filtered clauses,
and formal-shadow `Unknown` must not be conflated. The opt-in input-trace API
has a regression proving that tracing preserves the ordinary request bytes and
node count; its source annotations and formula ordinals are diagnostic metadata,
not an immutable byte/include identity theorem.
