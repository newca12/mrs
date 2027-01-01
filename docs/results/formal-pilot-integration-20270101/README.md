# Formal-pilot integration study evidence (2027-01-01)

These files support `docs/reports/audits/formal-pilot-integration-2027-01-01.md`. The study changes no production path, formal module, support manifest, claim ledger, gate record, accepted rule, wire definition, dispatch, resource limit, or status policy.

## Tables

| File | Meaning |
|---|---|
| `source_identities.tsv` | SHA-256 identities of the three pilots, support manifest, current verification script and focused local Verus binary. The note distinguishes recorded-gate evidence from the local measurement artifact. |
| `pilot_claim_status.tsv` | Current support-manifest status and the important fact that no first-class pilot claim appears in the generated formal-claims evidence summary. |
| `verification_commands.tsv` | Current `verify.sh` command shapes, explicit rlimit use and the focused claim-ledger command. |
| `verifier_measurements.tsv` | Single-run local Verus timing/RSS and low-`rlimit` observations. These are not formal resource bounds, stability claims or gate replacements. |
| `pilot_obligation_ledger.tsv` | Per-pilot obligations grouped as verified, executable refinement, host work, producer/protocol work, rule extension or fail-closed boundary. |
| `resource_bound_matrix.tsv` | Current/proposed verification, runtime, producer and host-process resource obligations, including exact-limit and exhaustion behavior. |
| `integration_slices.tsv` | Dependency-ordered vertical slices, tests and evidence required for any future claim transition. |
| `campaign_result_matrix.tsv` | Direct original Dec-11 production-run/audit totals, hashes and original strict statuses, joined to the later recorded strict/formal re-audit. |
| `campaign_prior_study_reuse.tsv` | Verification that the same external campaign proof trees were previously consumed by the bridge-TCB, AVATAR, clause-identity and input-closure studies. |
| `campaign_pilot_coverage.tsv` | Campaign-scale evidence relevant to cone traversal, n-ary shape pressure, AC exposure, producer proof size and current formal request volume. |

## Deterministic checks

Run from the repository root:

```sh
nix develop -c bash docs/results/formal-pilot-integration-20270101/regenerate.sh
```

On an ordinary host with the required toolchain and native dependencies already installed, `bash .../regenerate.sh` is the direct equivalent. The script uses shell, `awk`, `rg`, `sha256sum`, `jaq` and direct Cargo. It verifies that the pilot bytes still match the latest recorded gate identity, that the support manifest still matches the claim-ledger hash, that current pilot invocations omit an explicit `--rlimit`, and that every table has a stable TSV width. `verify_campaign_evidence.sh` additionally recomputes the three campaign inventories from `/mnt/data/EDLA`, validates their run/audit hashes, joins them to the committed Dec-28 re-audit, cross-checks pilot-relevant metrics against earlier study tables, and checks the four prior campaign-study cohort sizes. `mrs_tools audit-formal-claims` must also remain valid. The script intentionally does not rewrite the recorded local timing table. `CAMPAIGN_ROOT` can point to an equivalent external archive root.

The focused pilot commands used for local measurements were:

```sh
nix develop .#verus -c /nix/store/5im0l96vm9b901ilmnqy9vbd4ssphd3y-time-1.10/bin/time -f 'elapsed_s=%e max_rss_kb=%M exit=%x' \
  /home/fr22192/.local/opt/mrs-verus/0.2026.12.06.d8ac11a/verus \
  --no-cheating --triggers-mode silent --num-threads 4 \
  formal/superposition-checker/nary_core_pilot.rs

nix develop .#verus -c /nix/store/5im0l96vm9b901ilmnqy9vbd4ssphd3y-time-1.10/bin/time -f 'elapsed_s=%e max_rss_kb=%M exit=%x' \
  /home/fr22192/.local/opt/mrs-verus/0.2026.12.06.d8ac11a/verus \
  --no-cheating --triggers-mode silent --num-threads 4 \
  formal/superposition-checker/cone_slicing_pilot.rs

nix develop .#verus -c /nix/store/5im0l96vm9b901ilmnqy9vbd4ssphd3y-time-1.10/bin/time -f 'elapsed_s=%e max_rss_kb=%M exit=%x' \
  /home/fr22192/.local/opt/mrs-verus/0.2026.12.06.d8ac11a/verus \
  --no-cheating --triggers-mode silent --num-threads 4 \
  formal/superposition-checker/ac_core_pilot.rs
```

GNU time was 1.10. The low-`rlimit` observations add `--rlimit 0.1`, `--rlimit 0.01` or `--rlimit 0.001` to the same command. Verus describes the rlimit as an SMT resource limit, not wall seconds. The default used by this Verus binary is 10 when `--rlimit` is omitted.

## Recorded gate fact vs local measurement

The latest ledger-recorded full gate is `pinned-verus-release-2026-12-28-sr-pivot-weakening`. Its retained source identities bind exact bytes for the three pilots, the support manifest and the formal sources. That run reported 12 n-ary, 3 cone and 9 AC verified obligations and a pinned Verus binary SHA-256 of `37c9eeca4eadd8543fc44b315ed8d6883bc7e577337efed42033d81faa1b830c`. The current local focused executable used for one-run measurements has the same reported version/toolchain but a different launcher binary SHA-256. Do not substitute the local measurements for the recorded full gate.

No pilot file or formal manifest was changed in this study. If a future implementation changes either, the full isolated Verus gate and formal claim-ledger checks are required again. The campaign artifacts are named external inputs, not vendored proof archives; a later reproduction must retain this distinction.
