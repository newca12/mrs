# Rating-0 timeout re-baseline on current main (2026-12-13)

> **2026-12-18 update:** this was the targeted local rerun that preceded the
> pipe-drain fix. The fixed-runner Codex follow-up now has a current assembled
> rating-0 union of 2,434 raw / 2,413 strict refutations, with 207 residual rows;
> HEN010-1 and HEN011-4 are independently confirmed at 139.5 s and 173.0 s.
> See [the recovery/residual report](codex-tptp-v10-pipefix-recovery-2026-12-18.md).
> The single-host 30-second results below remain useful diagnostics, but are not
> the latest coverage baseline.

## Method

All 690 problems recorded `Timeout`/`GaveUp` for `mrs-0.3.0-g0dc4c46` in
`/mnt/data/EDLA/codex-tptp-v10.0.0.db` were rerun on current `main`
(after the functional-relation and disequality-goal pre-phase fixes,
including combinator routing): one process per problem, sequential,
`--time 30 --workers 8 --hardware casc`, default pre-phase route and
strict self-check, `TPTP` set to the full v10.0.0 library. This host
offers 4 usable physical cores, so 8 workers oversubscribe ~2x and
wall times are pessimistic versus both the Codex run (16 physical
cores) and a CASC machine. Raw rows: `/tmp/opencode/rerun690.tsv`
(external, not archived).

## Result

420 of 690 now return a decisive status within 30 s
(234 `Unsatisfiable`, 186 `Theorem`); 270 remain
(229 `Timeout`, 41 `GaveUp`). The Codex ALG/SYN/GEO/SWV clusters were
largely stale-binary artifacts: e.g. `ALG002-1` (0.105 s),
`ALG014+1` (0.076 s), `SYN015-2` (0.136 s), `GEO175+3` (0.099 s),
`SWV247-2` (1.297 s) all solve immediately now.

Remaining failures by domain: LCL 152, SYN 28, ALG 22, SWV 12, LAT 8,
BOO 7, PLA 6, HEN 5, SYO 3, ROB 3, NLP 3, HWV 3, and singles.

## LCL verdict: near-miss at 30 s, not a missing trick

LCL is 56% of the remaining failures, but representatives solve well
within the CASC budget on this same host at 240 s:

- `LCL201-1` (relational `LCL003` encoding): `Unsatisfiable` in
  30.651 s — just past the 30 s rerun cutoff. Strict `VerifiedGood`.
- `LCL201-3` (equational `LCL004` encoding): `Unsatisfiable` in
  134.962 s via the generic `horn` route. Strict `VerifiedGood`.

Condensed detachment is not the missing piece for these: its shape
matches both encodings directly, but the bounded closure hits its
deadline without closing (15 s: 16,859 facts on LCL201-1; raised to
120 s/200k facts: 39,184 facts, still deadline), and lemma handoff
(100 lemmas) also times out at 30 s. The s16 diagnostic profile solo
likewise timeouts at 30 s on this host. Conclusion: at CASC's 240 s
on 8 physical cores this cluster is expected to mostly clear; no
code change is justified by the 30 s rerun alone. A paired 240 s
campaign on an 8-physical-core host is the correct measuring tool.

## Still genuinely open

- `HEN011-1`, `HEN011-5`: timeout at 240 s (see the HEN report).
- SYN wide-clause subset (28 rows, e.g. `SYN311-1`…`SYN613-1`,
  `SYN884-1`…`SYN900-1`): still timeout at 30 s; profile shape is
  many-clause (avg ~197) with long clauses.
- ALG `+1` subset (22 rows): mostly `GaveUp` at exactly ~30 s, the
  signature of a refutation found at the deadline but refused by the
  strict-check admission reserve (see
  `pathological-verification-casc-2026-12-13.md`), not necessarily
  unsolved search.
- SWV424 family (6 rows) and misc singles: wide-clause/long-clause
  shapes, no common trick identified yet.

## Limits

- Single replicate, one host, 30 s budget, 4 physical cores with
  8 workers: counts are a screening baseline, not CASC estimates.
- The binary changed during the session (combinator routing landed
  before the restart); the rerun used one frozen release binary
  throughout.
