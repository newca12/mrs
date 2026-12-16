# Eight-core allocation including checker cost (screen, 2026-12-13)

**Question:** now that strict self-check is the default, how should exactly
8 physical cores be spent — 8 search workers plus oversubscribed checker
children (current default: up to 2 racing isolated checkers on top of the
search workers), or 7 search workers plus 1 reserved checker
(`--cert-reserve-worker`, the split the EPS harness already runs as two
processes)? The checker's time, memory, and the portfolio diversity it
displaces all count against the official limit, so the comparison has to be
made on *certified* outcomes within the same wall budget, not on raw
search throughput.

**Status:** screening evidence at a scaled shape (4 cores — see Caveats).
The reserve allocation is the leading candidate; the oversubscribed
default is **not** changed on this evidence. Promotion requires the
8-core randomized paired campaign specified at the end. (That canonical
campaign was run on 2026-12-16: deltas 0, 0 on 7 problems, no flips, and
no solve or certification gain from reserving a worker, so the
oversubscribed default is retained — see the
[paired A/B summary](paired-ab-summary-2026-12-16.md).)

## Arms

Same binary, same problems, same wall budget, sequential runs, balanced
pair orders (pair 1 oversubscribed-first, pair 2 reserve-first, pairs 3–4
on the signal problems with orders swapped again):

| arm | invocation (scaled) | threads at candidate time |
|---|---|---|
| oversubscribed (current default semantics) | `--workers 4` | 4 search + ≤2 checker children |
| reserve | `--workers 4 --cert-reserve-worker` | 3 search + 1 checker |

Canonical equivalents: `--workers 8` (8 search + ≤2 checkers, 10 runnable
threads) vs `--workers 8 --cert-reserve-worker` (7 search + 1 checker, 8
runnable threads). Support is already implemented (`src/main.rs` allocation
split, `src/coordinator.rs` racing with `cert_workers` bound, telemetry
`cert_oversubscribed=`, `candidates=`, `rejections=`, `cert_kernel_ms=`).

Problems: the pathological-verification tail (`ALG049+1` FEQ — kernel replay
11–209 s depending on proof shape; `CSR116+39` FNE — 38,771-node proof,
discovered 3.9 s before the deadline in archives; `LAT096-1` UEQ) plus fast
controls (`group`, `lattice_absorb`, `ring_idem`). Budgets: 240 s for the
tail problems (CASC FNE/FEQ/UEQ wall), 30 s for controls. Host: 4 physical
cores, ~7 GB available RAM, `MRS_MAX_MEMORY_MB=8000` guard, load checked
low during the runs. Raw rows: `/tmp/opencode/alloc-screen/results.tsv`
(external, not archived).

## Results

Certified outcomes (self-check `Certified`, 0 rejections in every run):

| problem | oversubscribed | reserve | reading |
|---|---|---|---|
| `ALG049+1` (4 pairs) | 4/4 certified, wall 19–25 s, `cert_kernel_ms` 13.0–19.0 s | 4/4 certified, wall 16–18 s, `cert_kernel_ms` 12.2–12.8 s | same winning sibling proof (`cert_idx=1`); reserve faster in 4/4 pairs |
| `CSR116+39` (4 pairs) | 0/4 (Timeout, 0 candidates) | 3/4 certified (184–230 s, kernel 5.6–8.3 s) | paired deltas +1, +1, 0, +1; no reverse flip |
| `LAT096-1` (2 pairs) | 0/2 GaveUp | 0/2 GaveUp | no signal locally (portfolio does not reach a candidate) |
| controls (2 pairs each) | 4/4 certified each, kernel ≤19 ms | 4/4 certified each, kernel ≤19 ms | allocation-insensitive, as expected |

Mean wall-to-certificate on `ALG049+1`: reserve 17.0 s vs oversubscribed
23.3 s. Mean kernel time: 12.4 s vs 16.3 s.

### Mechanisms observed

- **Checker contention is real and priced in kernel time.** On `ALG049+1`
  the *same* winning proof replays in ~12.2–12.8 s with a dedicated core
  and 13.0–19.0 s when racing checkers share cores with four search
  workers. At canonical shape the oversubscribed arm runs 10 threads on 8
  cores; the dedicated-checker core removes that contention and the
  duplicate staging of a second racing checker.
- **`CSR116+39` flipped without any checker involvement.** Oversubscribed
  runs emitted *zero* candidates — the loss is search-side trajectory
  divergence: 4 workers on 4 cores (plus coordinator/elaboration threads)
  each progress slower, wall-clock LRS prunes differently
  (`lrs_discarded=6483`, `fwd_subsumed=512` vs reserve's 0/6200 in pair 1),
  and no worker reaches the refutation in 240 s, while 3 workers at one
  core each do (184–230 s). This is the known wall-clock sensitivity of the
  portfolio (`--workers` is not a determinism guarantee), not a checker
  effect — but it is an *allocation* effect: how many search threads share
  the cores changes trajectories, for better or worse per problem.
- **Diversity cost is the reserve arm's price.** At canonical shape the
  reserve portfolio fields 7 strategies instead of 8; the displaced 8th
  slot is the cost the other side of the ledger must beat. On `CSR116+39`
  the winning strategies were the first three of the FNE order in both
  arms, so no diversity was lost there; on other problems the 8th slot may
  be the winner. This screen does not measure that cost at 8 strategies.

## Caveats (why this does not flip the default)

1. **Scaled, not canonical.** The oversubscription ratio here is worse
   than canonical: 6 runnable threads / 4 cores = 1.5× vs 10/8 = 1.25× at
   CASC shape. The screen is therefore biased *against* oversubscribed.
   At exactly 8 threads on 8 cores the reserve arm's contention advantage
   should shrink (though the dedicated-checker kernel-time effect on
   `ALG049+1` should persist whenever search saturates all cores).
2. **One flipping problem.** `CSR116+39` is a single problem observed in
   4 pairs; trajectory divergence is bimodal per problem in this engine
   (cf. UI-8), so a 3/4-vs-0/4 split on one problem is screening evidence,
   not a coverage estimate.
3. **Host noise.** Other tenants share this host; pair orders were
   balanced, but absolute times vary (cf. pair-4 oversubscribed kernel
   13.0 s vs pair-1 18.6 s on the same proof).

## Recommendation and next step

Keep the oversubscribed default for the competition entry until the
canonical-shape measurement exists; carry `--cert-reserve-worker` as the
candidate to test. The EPS harness already operating the 1+7 split as two
processes is precedent that the split is operationally sound.

Canonical measurement (promotion gate, per AGENTS.md §11 replication
policy): randomized paired blocks on an 8-physical-core host, same binary,
`--workers 8` vs `--workers 8 --cert-reserve-worker`, `MRS_HARDWARE=casc`,
jobs=1, CASC wall limits, on FEQ+FNE+UEQ subsets that include the
verification tail (`ALG049+1`, `CSR116+39`, `LAT096-1`, `LAT142-1` class)
plus a held-out slice; report both pair deltas, per-problem flips,
`candidates/rejections/cert_kernel_ms` telemetry, and strict-audit
outcomes. `mrs-tools paired-campaign` compares *binaries* under one shared
environment, so allocation arms of one binary need the manual paired
screen used here (or a tool extension to vary one flag per arm).

**Tooling follow-up (2026-12-14):** the extension now exists —
`systems/mrs/invoke.sh` honors `MRS_CERT_RESERVE_WORKER=1`, and
`mrs-tools paired-campaign` accepts repeatable per-arm `--baseline-env` /
`--candidate-env` `KEY=VALUE` overlays (same binary in both arms, overlays
recorded in the manifest's `arm_environment`; see
[benchmarking.md](../../guides/benchmarking.md)). Verified on a control
problem through `invoke.sh`: reserve arm reports
`cert_oversubscribed=false` with a 3+1 worker split, control
`cert_oversubscribed=true`. At that point the canonical campaign was still
owed — it needed an 8-physical-core host and was a measurement run, not
further tooling.

**Canonical follow-up (2026-12-16):** the canonical 8-core campaign has
now been run (see the [paired A/B summary](paired-ab-summary-2026-12-16.md)):
pair deltas 0, 0 on 7 problems, no flips, and no solve or certification
gain from reserving a worker. The oversubscribed default is retained, and
that earlier outstanding measurement is discharged. Portfolio
re-optimization, if pursued, proceeds under the oversubscribed allocation.

## Strategy re-optimization (cooperative, not solo)

Which 8 strategies per division should be re-optimized only from
cooperative 8-worker campaigns (`certification_campaign.sh --portfolio
IDS` under the *chosen* allocation, sharing interval as entered), with
solo set-cover used solely to nominate candidates:

1. Nominate candidate portfolios per division from solo sweeps
   (`run_strategy_sweep.sh` + `greedy_set_cover`) — diagnostic only.
2. Screen candidates vs the shipped order in randomized paired blocks
   (≥2 pairs) at canonical shape/allocation; add pairs when deltas
   disagree or churn is large relative to the effect.
3. Confirm on held-out problems/families before promoting; archive
   `run.csv` + strict audit per arm and report flips, not just totals.

No portfolio change is made from this screen: at 4 workers the shipped
orders are truncated differently than at 8, so no signal here transfers
to the 8-strategy question. The allocation decision and the portfolio
decision interact (a reserve core removes one strategy slot), so the
canonical paired campaign above should be run *before* portfolio
re-optimization, and portfolio screens should use whichever allocation
wins there.

## Reproduction (scaled screen)

```bash
TPTP=$PWD/crates/mrs-bench/problems/casc-30 MRS_MAX_MEMORY_MB=8000 \
  target/release/mrs --time 240 --workers 4 \
  crates/mrs-bench/problems/casc-30/FEQ/ALG049+1.p            # oversubscribed
TPTP=$PWD/crates/mrs-bench/problems/casc-30 MRS_MAX_MEMORY_MB=8000 \
  target/release/mrs --time 240 --workers 4 --cert-reserve-worker \
  crates/mrs-bench/problems/casc-30/FEQ/ALG049+1.p            # reserve
```
