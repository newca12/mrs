# Paired A/B summary: checker allocation, AC witness, and pre-phase routing (2026-12-16)

> All runs used 8-core `casc` mode, but the host has ~96 GB total RAM versus
> CASC's 128 GiB allowance. They are near-CASC screens, not canonical score
> claims.

This summary records the remote paired A/B screens for the experiments that
earlier reports left as pending measurements or promotion gates. The
experiments are recorded here as run; see [Additional observations](#additional-observations)
and [Overall interpretation](#overall-interpretation) for the limits on each
verdict.

| Experiment | Pair results | Flips | Verdict |
|---|---|---|---|
| Checker allocation: 8 search + racing checkers vs 7 search + reserved checker | 0, 0 on 7 problems | none | Keep oversubscribed default |
| AC witness, broad: witness off vs on | +1, 0 on 30 problems | Pair 1 gained `GRP776+1` | Inconclusive |
| AC witness, focused follow-up | 0, 0 on 6 problems | none; `GRP776+1` gain not reproduced | No coverage benefit |
| TPTP HEN pre-phase routing | 0, +1 on 5 problems | Routed gain `HEN010-3` 2/2; routed loss `HEN011-3` in pair 1 | Mixed; retain rule as uncalibrated |
| Targeted FNE pre-phase routing | +1, +1 on 6 problems | Routed gain `LCL368+2` 2/2; no losses | Positive targeted evidence |
| Held-out compact FNE routing | Pair 1: 0 on 6 problems; pair 2 incomplete | no flips in completed pair | No generalization demonstrated |

Related earlier reports:
[eight-core allocation screen](eight-core-allocation-2026-12-13.md),
[pathological verification](pathological-verification-casc-2026-12-13.md),
[HEN `Axioms/` benchmark miss](hen-axioms-benchmark-miss-2026-12-12.md), and
[CASC-30 FNE active pre-phase comparison](fne-casc30-prephase-active-2026-12-10.md).

## Additional observations

- **HEN:** `HEN011-1` and `HEN011-5` remained unsolved.
- **FNE targeted route:**
  - `LCL368+2`: static timed out twice; routed solved at ~178 s both times.
  - `LCL368+1`: routed was ~36–39 seconds faster.
  - The 3-second condensed-detachment pre-pass emitted no lemmas; the gain
    came from the routed portfolio.
- **AC witnesses:**
  - Broad run's single gain did not reproduce.
  - Unit-level AC-witness replay tests still pass.
- **Checker reserve:**
  - No solve or certification gain from reserving a worker.
- Across completed refutations in these runs, strict audits reported no
  `VerifiedBad` and no `Unknown`.

## Overall interpretation

- **Reliable positive:** targeted FNE compact routing (`LCL368+2`).
- **Mixed:** HEN routing; useful for `HEN010-3`, potentially harmful for
  `HEN011-3`.
- **No demonstrated benefit:** reserved checker worker.
- **No repeatable benefit:** AC witness emission.
- **Promotion still blocked:** the targeted FNE gain did not reproduce on the
  held-out compact set, although that campaign's second pair was incomplete.
- No experiment so far justifies a division-wide schedule promotion.
