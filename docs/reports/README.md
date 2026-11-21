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
- [Term traversal and index cleanup](benchmarks/term-transforms-2026-11-21.md):
  lazy-copy transformations, exact-order retrieval tests and identity-bound
  fixed-work diagnostics; instruction reduction with mixed wall-clock results.
- [CASC-31 candidate problem valuation and codex enrichment](benchmarks/casc31-candidate-valuation-2026-11.md):
  historical CASC recurrence (28 editions), TPTP v10.0.0 difficulty filtering,
  and candidate ranking schema for UEQ, FEQ, and FNE.

| Area | Contents |
|---|---|
| `benchmarks/` | Dated division and benchmark summaries. |
| `audits/` | Soundness and methodology audits. |
| `prephase/` | Pre-phase studies and solo-matrix strategy sweeps. |
| `proover/` | ProoVer scores, verifier studies, and harness history. |
| `codex/` | Database/profile analyses. |
| [`../results/`](../results/) | Raw or summarized result artifacts. |
