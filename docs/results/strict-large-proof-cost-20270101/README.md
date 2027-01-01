# Strict verification cost study (2027-01-01)

Dated evidence for the strict proof-kernel cost study on base commit
`6ebf6185f360981b850e24ec746e17536636b0f5`. The human-readable report is
[`docs/reports/audits/strict-verification-cost-2027-01-01.md`](../../reports/audits/strict-verification-cost-2027-01-01.md).

This is a verifier micro/case study, not a CASC campaign, resource theorem,
portfolio comparison, or proof of a future optimization. No production verifier
semantics, formal rules, wire limits, or acceptance policy changed.

## Inputs and reproduction

Expected external layout (the paths are recorded, not assumed to be archived in
Git):

- `CAMPAIGN_ROOT/campaign-{casc-30,casc-j12,casc-j13}-20261211/...`
- `CAMPAIGN_ROOT/problems/<edition>/<DIVISION>/<problem>.p`
- `TPTP_ROOT` pointing at `TPTP-v10.0.0`

Run from the repository root on an uncontended host:

```bash
export CAMPAIGN_ROOT=/mnt/data/EDLA
export TPTP_ROOT=/mnt/data/EDLA/TPTP-v10.0.0

# Retained proof/problem source identities.
docs/results/strict-large-proof-cost-20270101/derive_case_sources.sh

# Three warm-filesystem fresh processes plus two replays on one parsed job.
FRESH_REPS=3 SHARED_REPEATS=2 \
  nix develop -c bash docs/results/strict-large-proof-cost-20270101/measure_strict.sh

# Separate structural aggregation; not a baseline timing replacement.
nix develop -c bash \
  docs/results/strict-large-proof-cost-20270101/measure_structural_telemetry.sh

# Emulated coordinator staging and real private --internal-certify worker.
nix develop -c cargo build --release --features proover --bin mrs
ISOLATED_REPS=3 \
  bash docs/results/strict-large-proof-cost-20270101/measure_isolated_worker.sh

# Optional formal contrast; build the pinned runtime on persistent storage.
nix develop .#verus -c \
  formal/superposition-checker/build-runtime.sh /persistent/path/mrs-verus-runtime
FORMAL_BIN=/persistent/path/mrs-verus-runtime BRIDGE_REPEATS=2 \
  nix develop -c bash \
  docs/results/strict-large-proof-cost-20270101/measure_bridge_contrast.sh

# Compact joins and two-candidate comparison.
docs/results/strict-large-proof-cost-20270101/derive_summaries.sh
bash -n docs/results/strict-large-proof-cost-20270101/*.sh
```

The scripts use GNU `time`, Cargo, shell, `awk`, and `jaq`. The bridge command uses
the currently checked-in pinned Verus build path; it does not alter a formal
artifact, resource limit, or support manifest.

## Artifact map

| Artifact | Contents |
|---|---|
| `case_manifest.tsv` | Twelve named external regimes and controls. |
| `case_source_identities.tsv` | External paths, bytes, SHA-256 values, and prior audit labels. |
| `strict_measurements.tsv` | Raw warm fresh-process, load-only, and shared-input rows with RSS. |
| `strict_measurement_summary.tsv` | Means, ranges, RSS, and verdict spread. |
| `external_case_summary.tsv` | Joined cost/shape summary in manifest order. |
| `repeated_candidate_summary.tsv` | Observed two-candidate fresh-versus-shared process cost. |
| `structural_telemetry.tsv` | Formula/literal counts and rule histogram from the separate telemetry path. |
| `synthetic_scaling.tsv` | 100–100,000 linear proof nodes and 1,000–100,000 problem formulas. |
| `isolated_worker_*` | Real private-worker result plus emulated coordinator staging. |
| `bridge_contrast.tsv` | Strict, bridge, and compiled-runtime stage contrast. |
| `profile_evidence.tsv` | Compact Callgrind, `perf stat`, and heaptrack evidence. |
| `hotspot_ledger.tsv` | Source-level cost boundaries and candidate directions. |
| `optimization_matrix.tsv` | Ranked, unimplemented research candidates and validation burden. |
| `measurement_environment.tsv` / `bridge_environment.tsv` | Toolchain, host, binary, and formal-runtime identity. |

Raw Callgrind/perf/heaptrack traces, campaign archives, and large logs are not
committed. `profile_environment.tsv` records the exact regeneration shapes and
`perf_event_paranoid=2` sampling limitation.

## Important interpretation rules

- Strict measurements are warm-filesystem, single-process observations; no
  filesystem-cold run is claimed.
- Telemetry and profiler timings carry their own aggregation/instrumentation
  overhead and are not mixed into the ordinary strict baseline.
- Shared-input replay demonstrates repeated replay on one immutable parsed job;
  it is not a production candidate reuse design.
- Coordinator staging is an emulation around the real `--internal-certify`
  worker, not an end-to-end search/coordinator benchmark.
- Strict `Inconclusive` controls remain inconclusive. They do not establish a
  memory or deadline theorem and were not promoted to `VerifiedGood`.
- Verus `unknown` is distinct from strict success. A formal shadow result never
  upgrades unsupported host-bridge or strict cases.
- These 12 archived cases do not constitute campaign gain, official CASC score,
  held-out coverage, or a paired optimization evaluation.
