# Condensed-Detachment Lemma-Handoff Screen (2026-11-30)

> **Summary:** The proof-backed handoff was exercised against a small LCL-202
> subset. The six-case 30-second screen had the same solve set with handoff off
> and on: two direct CD refutations, both strictly certified, and four timeouts.
> A two-block paired run on `LCL025-1` also had no certified-coverage delta
> (both arms solved and strictly certified it in both pairs). The handoff arm
> was slower in both observed pairs on this two-physical-core host. This is a
> narrow development screen, not CASC coverage or evidence for a division-wide
> effect.

## Setup

- Branch: `feat/cd-lemma-handoff`, source tree dirty; HEAD at `4516e5f`.
- Prover binary SHA-256: `0af515ddd1b0795507f2d15c21dc026ef197c0d6871b3a2392cb3c9d53c2efd8`.
- Rust: `1.100.0`; TPTP inputs were materialized from TPTP v10.0.0.
- The paired campaign's materialized one-problem corpus SHA-256 was
  `5c249eb4108c0bf5d08c0f95bcf6f6856cbe1c9539f8a5a3c11ec7e3a9348ba4`.
- Both arms enabled `MRS_CONDENSED_DETACHMENT=1`, used
  `MRS_SHARED_POOL_INTERVAL=0`, and differed only in
  `MRS_CD_LEMMA_COUNT` (`0` control, `25` handoff). The six-case screen used
  30 seconds per problem. The paired `LCL025-1` campaign used the FNE CASC-30
  240-second limit, two paired blocks, seed `731`, and strict audits.
- Host: `nuc`, Intel Core i3-5010U, 4 logical CPUs / 2 physical cores, 15,880 MB
  RAM. The harness was set to `MRS_HARDWARE=casc`, 8 workers, and one job, but
  this host is below canonical CASC hardware and oversubscribes its physical
  cores. Do not compare these results as a CASC score.
- The local CASC-30 answer file was unavailable, so the harness marked expected
  answers unknown. The reported certification counts below come from the
  independent `checks=[strict]` proof audit.

## Six-case fixed-budget screen

The four timeout cases had reached `stop=deadline` in the 2026-11-27 LCL-202
run; `LCL381-1` and `LCL384-1` were known direct CD refutations. Under the
30-second limit on this host:

| Problem | No handoff (time, status) | 25-lemma handoff (time, status) | Handoff telemetry |
|---|---:|---:|---:|
| `LCL025-1` | 25.203 s, Timeout | 25.192 s, Timeout | 25 lemmas / 85 provenance clauses |
| `LCL026-1` | 25.113 s, Timeout | 25.201 s, Timeout | 25 / 87 |
| `LCL040-1` | 25.076 s, Timeout | 25.080 s, Timeout | 25 / 47 |
| `LCL059-1` | 25.123 s, Timeout | 25.588 s, Timeout | 25 / 113 |
| `LCL381-1` | 1.587 s, Unsatisfiable | 1.717 s, Unsatisfiable | CD refutation; no handoff |
| `LCL384-1` | 1.049 s, Unsatisfiable | 1.053 s, Unsatisfiable | CD refutation; no handoff |

Both arms had **2 `VerifiedGood`, 0 `VerifiedBad`, 0 `Unknown`** among their
two emitted refutations. The four timeouts had no proof to audit. This short
screen showed no coverage change; it did confirm that the handoff batch was
produced on all four non-refuting CD attempts.

## Paired `LCL025-1` screen

`mrs-tools paired-campaign --reps 2 --seed 731` ran the baseline and handoff
arms in counterbalanced order. Each arm solved `LCL025-1`; every one of the four
proofs was `VerifiedGood` under strict replay. The per-problem certified deltas
were `0` and `0` (mean `0`, range `[0, 0]`).

| Pair | Order | No-handoff time | Handoff time | Candidate − control |
|---|---|---:|---:|---:|
| 1 | baseline, candidate | 34.253 s | 57.608 s | +23.355 s |
| 2 | candidate, baseline | 33.904 s | 55.276 s | +21.372 s |

The handoff arm selected 25 units with 85 provenance clauses in each run. Its
per-problem timing was slower in both observations (mean difference +22.364 s),
while both arms retained a strictly certified solve. This two-pair result is a
screen only: the sample is one problem on an overcommitted, non-canonical host,
and the search is portfolio/race sensitive. It is not a causal speed estimate.

A separate fixed-90-second pair of `certification_campaign.sh` runs also solved
`LCL025-1` in both arms: 32.601 s without handoff and 59.873 s with handoff.
Both proofs were `VerifiedGood`; the handoff proof had 39 proof-DAG nodes versus
43 in the control. Its TSTP DAG included the CD-derived theorem unit `c153099`
and its resolution ancestry (including `c152359`), absent from the control
proof. This confirms that an ordinary portfolio refutation can depend on a
handed-off lemma while still passing strict replay; it does not establish a
coverage or speed benefit.

## Interpretation and artifacts

The implementation remains opt-in behind `MRS_CONDENSED_DETACHMENT=1`. This
screen supports keeping the handoff experimental; it does not justify changing
the shipped portfolio or generalizing from one LCL problem. After the later
`LCL002-1` follow-up documented in
`docs/research/rating-zero-misses.md`, `MRS_CD_LEMMA_COUNT` defaults to `0`;
the 25-lemma arms in this report explicitly enabled handoff. The paired campaign
manifest and raw, audited outputs were written under
`/tmp/opencode/cd-lemma-handoff-screen-20261130/paired-lcl025/`; the six-case
arms are under the sibling `no-handoff/` and `with-handoff/` directories.
