# Reports

Reports are dated evidence. They are useful for understanding decisions and
regressions, but no report is the current performance baseline unless it names
the current commit and has been rerun under current controls.

- [Paper implementation repairs](audits/paper-implementation-repairs-2026-11.md):
  AVATAR/conjecture assumption soundness, BCE/index repairs and stored-proof
  re-audits; no whole-prover completeness or score-promotion claim.
- [Formal guarantee audit](audits/formal-guarantees-2026-11-21.md):
  actual semantic scope, runtime-check versus formal-proof boundaries, full
  implementation roadmap, and the first infinite-carrier repair.
- [Arbitrary-carrier verification](audits/arbitrary-carriers-2026-11-21.md):
  generic semantic/replay/DAG contracts, nonnumeric carrier regressions and
  the complete pinned verification gate, without changing the TPTP trust boundary.
- [Verus release asset 404](audits/verus-release-asset-404-2026-11-21.md):
  failed CI installer root cause, pinned published binary correction and URL
  path-encoding fix; the new pin's full verification/runtime/bridge/mutation
  gate passed and its evidence is archived.
- [Verus duplicate-ID trigger A/B](audits/verus-duplicate-id-trigger-ab-2026-12-11.md):
  a proof-only trigger sped the focused verification root by 39% but made the
  first-order-resolution work-reset mutant exhaust rlimit 60; the trigger was
  rejected and focused-only verification is recorded as an unreliable proxy for
  whole-file mutation compilation.
- [Term traversal and index cleanup](benchmarks/term-transforms-2026-11-21.md):
  lazy-copy transformations, exact-order retrieval tests and identity-bound
  fixed-work diagnostics; instruction reduction with mixed wall-clock results.
- [CASC-31 candidate problem valuation and codex enrichment](benchmarks/casc31-candidate-valuation-2026-11.md):
  historical CASC recurrence (28 editions), TPTP v10.0.0 difficulty filtering,
  candidate ranking schema, and read-only Codex SQL queries to generate
  disposable UEQ, FEQ, and FNE campaign lists.
- [TPTP v10.0.0 rating-0.0 Codex follow-up](benchmarks/codex-tptp-v10-rating0-followup-2026-12-11.md):
  a 2,641-problem classical first-order rerun at `0dc4c46`, with 1,951 raw
  solves, 1,944 strict `VerifiedGood`, zero `VerifiedBad`, and 88 gains / 39
  losses versus the retained 0.2.3 rows; one unpaired cross-configuration
  observation, not a causal code comparison.
- [TPTP v10.0.0 rating-0.0 30-second rerun](benchmarks/codex-tptp-v10-rating0-30s-2026-12-14.md):
  producer-commit `999ae4d` returned 2,022 raw decisive answers and 2,020 strict
  `VerifiedGood` rows, a major **+71 net / 85 gains / 14 losses** result against
  the preceding `g0dc4c46` 30-second run; historical, unpaired, and not a
  CASC-score claim.
- [Codex pipe-fix recovery and residual resweep](benchmarks/codex-tptp-v10-pipefix-recovery-2026-12-18.md):
  the fixed `mrs-codex` runner recovered large emitted proofs and 1,542 unique
  refutation names across all TPTP v10.0.0 profiles; the rating-0.0 coverage
  union is 2,434 raw / 2,413 strict, and the whole-corpus raw refutation union
  rises from 5,546 to 7,088. This is a non-CASC residual-recovery study, not a
  single-run or clean-HEAD score.
- [CASC-29 complete all-division campaign](benchmarks/casc-29-20261218.md):
  2,800 completed rows with 300 FEQ/FNE/UEQ refutations, all strictly verified;
  records THF/typed/model-finding scope limits, 35 parse errors, and fail-closed
  self-check outcomes without treating unsupported divisions as a score.
- [CASC 2026-12-14/16 self-check reference](benchmarks/casc-2026-12-16-reference.md):
  the current production/self-check reference for CASC-J12, CASC-J13, and
  CASC-30, with 882 retained refutations, exact provenance, replicate controls,
  and the separately documented stale-audit replays for CASC-J13.
- [CASC 2026-12-11 full-campaign reference](benchmarks/casc-2026-12-11-reference.md):
  the superseded raw-emission matrix retained for historical raw-coverage and
  same-artifact comparison, including its original audit residuals.
- [LCL-202 condensed detachment campaign](benchmarks/lcl-202-condensed-detachment-2026-11-27.md):
  weight-guided given-clause search, generalized shape recognition, and fast
  subsumption on 202 logic-calculus problems; one dirty-tree run observed two
  additional certified solves and a 424× wall-time difference on a retained solve.
- [CASC-J13 UEQ active pre-phase campaign](benchmarks/ueq-j13-prephase-active-2026-12-09.md):
  one same-host supplemental run with active `ueq-completion`, 149/400 strictly
  verified refutations, and 11 gains / 6 losses against the November 23 run;
  descriptive evidence only, not a paired routing estimate.
- [CASC-J13 UEQ duplicate-s8 paired screen](benchmarks/ueq-j13-dups8-paired-2026-12-17.md):
  replacing s2 with a duplicate s8 in the active 8-worker route lost 8 and 7
  certified solves in two randomized pairs; four gains repeated, while twelve
  baseline solves did not, including eleven lattice `GaveUp` regressions.
- [CASC-30 FNE active pre-phase comparison](benchmarks/fne-casc30-prephase-active-2026-12-10.md):
  two sequential same-host active-routing runs observed 42/100 to 46/100 after
  preserving `casc_fne` ahead of generic chaining/hyper-resolution rules; all
  46 second-run proofs verified, but this is one pair, not promotion evidence.
- [Paired A/B summary](benchmarks/paired-ab-summary-2026-12-16.md):
  canonical 8-core `casc`-mode screens (host ~96 GB vs the 128 GiB allowance)
  for checker allocation, AC-witness emission, HEN routing, and targeted vs
  held-out compact FNE routing; targeted FNE routing is the one reliable
  positive, no reserved-checker or repeatable AC-witness benefit, and no
  division-wide promotion is justified.

| Area | Contents |
|---|---|
| `benchmarks/` | Dated division and benchmark summaries. |
| `audits/` | Soundness and methodology audits. |
| `prephase/` | Pre-phase studies and solo-matrix strategy sweeps. |
| `proover/` | ProoVer scores, verifier studies, and harness history. |
| `codex/` | Database/profile analyses. |
| [`../results/`](../results/) | Raw or summarized result artifacts. |
