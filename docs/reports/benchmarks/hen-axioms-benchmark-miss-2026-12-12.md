# HEN benchmark rows missed `Axioms/` includes (2026-12-12)

## Summary

A benchmark cluster reported 27 unsolved HEN (Henkin Models) problems —
pure Horn/equational, 8–16 clauses, tiny memory — that solve locally when
`Axioms/` is included. The mechanism is confirmed: in TPTP v10.0.0, 67 of
the 68 HEN problems consist of a single
`include('Axioms/HEN00{1,2,3}-0.ax')` plus a 1–4 clause goal. Only
HEN010-10 (the converted UEQ problem) is self-contained. A corpus copy
that carries only `Problems/HEN/*.p` therefore feeds mrs a 1–5 clause
truncation (the negated goal and hypotheses, without the axioms), the
search saturates instantly, partial-input demotion blocks any
satisfiability claim, and the row is recorded as `GaveUp` — indistinguishable
in `run.csv` from a genuine prover failure.

The number reconciled exactly on the pre-fix binary. Filtering TPTP
v10.0.0 HEN by header rating `0.00`, SPC containing `HRN`, and 8–16
syntax clauses gives 41 problems. With `Axioms/` present, 27 of those 41
were refuted within 10 s and 14 were not. The missing-include artifact
therefore explained the 27 reported misses; the other 14 exposed genuine
search weakness in the relational Henkin encoding. A follow-up
functional-relation normalization below converts 9 of those 14 to
finite-budget solves.

> **2026-12-18 confirmation:** the fixed-runner system-10 240-second Codex rerun
> reproduced the long full-route goals as strict `VerifiedGood`: `HEN010-1` in
> 139.492 s and `HEN011-4` in 173.037 s. Of the rating-0 HEN names in that
> cohort, only `HEN010-5` and `HEN011-1` remain unresolved by the default route.
> See [the Codex recovery report](codex-tptp-v10-pipefix-recovery-2026-12-18.md).

## Reproduction

Same binary, same flags (`--time 10 --workers 8 --hardware casc`),
HEN001-1 (`include('Axioms/HEN001-0.ax')` + one negated conjecture):

| Input | Clauses after prepare | Status | Elapsed |
|---|---:|---|---:|
| `Problems/HEN/HEN001-1.p` with `TPTP=/mnt/data/EDLA/TPTP-v10.0.0` | 10 | `Unsatisfiable` | 0.010 s |
| File copied alone to a directory with no `Axioms/` ancestor, `TPTP` unset | 1 | `GaveUp` | 0.002 s |

The alone run logs `Warning: include resolution failed: Include file not
found: 'Axioms/HEN001-0.ax'` and `% Warning: input was only partly
lowered; no satisfiability claim is made`. The with-`Axioms/` proof was
spot-checked strict: `mrs-proover --strict` returns `VerifiedGood`.
Peak memory reported by mrs itself was 2,319 MB for the instant
8-worker casc run (portfolio footprint, not search growth).

Copied-alone sweep of all 68 HEN files (5 s budget): 64 instant
`GaveUp`, 4 `Timeout` (HEN008-4, HEN010-2, HEN011-2 body-only searches
that do not saturate quickly, and the genuinely include-free
HEN010-10).

## With `Axioms/` present

All 68 HEN problems, `TPTP` set to the full v10.0.0 root, 10 s budget,
8 workers, `casc` hardware profile. This host offers 4 usable physical
cores, so the run is oversubscribed and not CASC-representative; times
are indicative only.

- 37 refuted `Unsatisfiable` (slowest: HEN003-2 at 6.4 s).
- 31 `Timeout`, including all of HEN010/011/013 at this budget.

Within the 41-problem Horn/8–16-clause/rating-0 subset:

- **Refuted ≤10 s (27):** HEN001-1, HEN001-3, HEN002-1, HEN002-2,
  HEN002-3, HEN002-4, HEN003-1, HEN003-2, HEN003-3, HEN003-4, HEN004-3,
  HEN004-4, HEN004-6, HEN005-3, HEN005-4, HEN005-6, HEN006-3, HEN006-4,
  HEN006-6, HEN007-4, HEN008-1, HEN008-3, HEN008-4, HEN008-6, HEN009-3,
  HEN009-4, HEN012-3.
- **Timeout at 10 s (14):** HEN004-1, HEN004-2, HEN005-1, HEN005-2,
  HEN006-1, HEN007-1, HEN007-3, HEN009-1, HEN010-1, HEN010-3, HEN010-6,
  HEN011-1, HEN011-3, HEN012-1.

The pre-fix timeouts were not only a budget artifact of this host.
HEN004-1 — 9 axiom clauses plus `~ quotient(x,zero,x)` — timed out at
180 s with 4 workers (peak 4,880 MB) and under every solo strategy 1–15
at 8 s: retaining `quotient/3` alongside the closure-generated `divide/2`
terms drowned the given-clause loop before it reached the small
functional proof.

### Follow-up: normalize total functional relations

The 67 include-dependent HEN files declare a total, uniquely-valued
operation in relational form:

```text
quotient(X,Y,divide(X,Y))
~quotient(X,Y,Z) | ~quotient(X,Y,W) | Z = W
```

TPTP's HEN002/HEN003 files are equivalent, pre-functionalized encodings,
and mrs solves HEN004-3 with strategy 12 in 0.25 s. The relational HEN001
version needlessly spends its search deriving the same equality bridge.

`mrs-search` now recognizes only the narrow syntactic shape above and
normalizes each occurrence to `divide(X,Y) = Z` with ordinary
resolution/superposition proof edges. Concrete negative occurrences use
an `excluded_middle` equality tautology, followed by superposition and
resolution; both are supported strict-kernel rules. Closure and
uniqueness remain active (so the normalized presentation is
satisfiability-equivalent), while original transformed roots and every
intermediate clause remain in proof provenance. This is generic
functionality elimination, not a HEN/problem-name rule.

Results on the fixed candidate binary, one worker, strategy 12,
`--hardware casc`:

- HEN004-1: **`Unsatisfiable` in 5.319 s**, 48 proof nodes, with one
  worker and a 30 s budget; the default 8-worker route found it in
  0.259–0.388 s across two runs (618 nodes). The slower fixed-work solo
  result keeps the two functionality anchors active to preserve
  equisatisfiability. As an explicit control,
  `MRS_FUNCTIONAL_RELATIONS=0` times out at 10.078 s with 8 workers.
- Both the in-process candidate checker and external
  `mrs-proover --strict` return `VerifiedGood` for the solo and default
  proofs checked.
- The static (pre-phase disabled) 8-worker route also solves HEN004-1,
  in 10.739 s, so the result is not a routing-only effect.
- Of the pre-fix 14 timeouts, 9 now refute within 11.392 s in a single
  15 s/strategy-12 diagnostic run: HEN004-1/2, HEN005-1/2, HEN006-1,
  HEN007-1/3, HEN009-1, and HEN012-1.
- Five deeper goals remain outside that solo result: HEN010-1 (timeout
  at 30 s under the default 8-worker route), HEN010-3, HEN010-6,
  HEN011-1, and HEN011-3. They need a separate full-budget
  investigation.

### Follow-up: the disequality-goal Horn cluster

The four goals above are not one pre-phase label — every FEQ HEN problem
shares `FEQ/HORN/TINY/TIGHT/CONNECTED`. Their distinguishing syntactic
shape is a unit negative-equality goal (`s != t`): HEN010 asks for the
inversion identity `X' = X'/(identity/X')`, HEN011 for commutativity of
the defined operation. External Prover9 proofs (SEETPTP) are short
(43–131 steps) chains of derived `divide` lemmas:
`divide(A,A)=zero`, `divide(A,zero)=A`, an associativity-like rewrite,
and inversion instances — but mrs's solo strategies either lose those
lemmas in term explosion (12.5M retained terms in 60 s on HEN011-3) or
prune them with LRS.

A Codex scan sizes the cluster beyond HEN: of the 690 rating-0.0
`mrs-0.3.0` Timeout/GaveUp rows, 187 are FEQ PureHorn, and 44 of those
have a unit disequality goal (HEN, RNG, BOO, CAT, ROB, LCL, GRP, LAT,
SWX). Solo strategy 15 refutes 10 of the 44 within 15 s (HEN004-3/6,
HEN005-5, HEN007-5, HEN009-4, HEN010-2/3/4/6, CAT001-4). The remaining
HEN011 commutativity variants need lemma sharing: with
`MRS_SHARED_POOL_INTERVAL=500` and a mixed portfolio led by s15,
HEN011-3 refutes in 11.8 s (strict `VerifiedGood`), HEN011-2 in 15 s,
and HEN010-7 in 0.5 s — all timeouts for every solo strategy at 60 s.
With the normalization disabled (`MRS_FUNCTIONAL_RELATIONS=0`),
HEN004-1 still times out, so the two fixes compose rather than overlap.

Pre-phase now routes this shape explicitly (rule
`disequality-goal-horn`, uncalibrated prior): FEQ + Horn + unit
negative-equality goal + ≤32 clauses → two s15 slots, diverse
followers, and `shared_pool(250)`. End-to-end default runs:
HEN010-3 `Unsatisfiable` in 9.652 s and HEN011-3 in 18.847 s, both
strict `VerifiedGood`; HEN004-1 and HEN001-1 controls still solve
immediately, and RNG004-1 (a cluster member outside HEN) solves routed
in 6.0 s. At the full CASC budget (240 s, 8 workers, `--hardware
casc`, sequential runs on this 4-physical-core host — pessimistic
versus 8 physical CASC cores), HEN010-1 refutes in 210.574 s and
HEN011-4 in 227.960 s, both strict `VerifiedGood`; HEN011-1 and
HEN011-5 still timeout at 240 s (HEN010-5 refutes under solo s15 at
~52 s). At the time, no paired campaign had validated the rule
cluster-wide, so it stayed marked prior rather than calibrated.

**Follow-up (2026-12-16):** the paired HEN routing screen has now been run
(see the [paired A/B summary](paired-ab-summary-2026-12-16.md)): deltas
0, +1 on 5 problems — routed gain `HEN010-3` in 2/2 pairs, routed loss
`HEN011-3` in pair 1, and `HEN011-1`/`HEN011-5` remained unsolved. The
result is mixed (useful for `HEN010-3`, potentially harmful for
`HEN011-3`), so the rule is retained as uncalibrated; no cluster-wide
validation or coverage claim is made.

## Fixes

So this failure mode cannot silently recur in repo campaigns:

- `crates/mrs-bench/casc.sh` now fails fast (exit 2) when selected
  problems use `Axioms/` includes but neither `$TPTP` nor any problem
  ancestor contains an `Axioms/` directory, instead of recording
  truncated-input `GaveUp` rows. Verified on a synthetic Problems-only
  corpus (exit 2 with the include-root message) and on the same corpus
  with an `Axioms/` directory added (guard passes).
- `systems/mrs/invoke.sh`, `systems/mrs-certify/invoke.sh`, and
  `systems/mrs-strategy/invoke.sh` derive `TPTP` from the problem
  path's ancestors when unset, before the casc-30 fallback.
- `audit_casc_proofs` derives the verifier's `TPTP` from corpus
  ancestors when the caller did not set it. The audit stages each
  problem alone under `proofs/.../Problems/`, which has no `Axioms/`
  ancestor, so include-dependent proofs previously audited as
  `Unknown` whenever the invoker forgot `TPTP`.
- `mrs-search::functional_relations` derives the equality encoding from
  exact closure/uniqueness input anchors before the given-clause loop.
  It is narrow by construction, provenance-preserving, disabled by
  syntax when either anchor is absent, and can be disabled for A/B runs
  with `MRS_FUNCTIONAL_RELATIONS=0`.

## Limits

- The original benchmark that produced the cluster row is not in this
  repo, so its exact subset file cannot be re-identified; the
  reconciliation above (27 = Horn/8–16/rating-0 refuted ≤10 s with
  `Axioms/`) is computed from TPTP v10.0.0 headers and this host's runs.
- No campaign numbers in existing reports change: CASC edition runs
  extract `Axioms/` beside `Problems/` via `setup.sh` and set `TPTP`
  accordingly, and the one HEN problem in the CASC rosters
  (HEN010-10) is include-free. At 240 s on this host HEN010-1 and
  HEN011-4 also refute (strict `VerifiedGood`); HEN011-1 and HEN011-5
  remained unsolved in the 2026-12-16 paired screen as well (see the
  follow-up above), and no coverage claim is made for them.
