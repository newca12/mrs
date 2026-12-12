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

The number also reconciles exactly. Filtering TPTP v10.0.0 HEN by header
rating `0.00`, SPC containing `HRN`, and 8–16 syntax clauses gives 41
problems. With `Axioms/` present (below), 27 of those 41 are refuted
within 10 s and 14 are not. So the missing-include artifact accounts for
the 27; the other 14 are genuine search difficulty at this budget and
must not be credited as solves without a rerun.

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

The timeouts are not only a budget artifact of this host. HEN004-1 —
9 axiom clauses plus `~ quotient(x,zero,x)`, a two-step derivation on
paper — times out at 180 s with 4 workers (peak 4,880 MB) and under
every solo strategy 1–15 at 8 s: the `divide/2` closure axiom generates
unbounded term nesting and drowns the given-clause loop. That is a real
search weakness to work on separately; it is not fixed by restoring
`Axioms/`.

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

## Limits

- The original benchmark that produced the cluster row is not in this
  repo, so its exact subset file cannot be re-identified; the
  reconciliation above (27 = Horn/8–16/rating-0 refuted ≤10 s with
  `Axioms/`) is computed from TPTP v10.0.0 headers and this host's runs.
- No campaign numbers in existing reports change: CASC edition runs
  extract `Axioms/` beside `Problems/` via `setup.sh` and set `TPTP`
  accordingly, and the one HEN problem in the CASC rosters
  (HEN010-10) is include-free. The 14 timeouts above need full-budget
  reruns before any coverage claim.
