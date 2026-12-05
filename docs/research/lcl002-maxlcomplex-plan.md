# Implementation Plan: Literal Selection (`MaxLComplex`) & Retention Unblock for `LCL002-1`

> Status: Consolidated into the team challenge branch `challenge/lcl002-1` from
> local `main` (`bfb28a3`). MaxLComplex, the opt-in resolution-asymmetry
> diagnostic, remediation experiments, and bounded default-regression screen
> are recorded; `LCL002-1` remains unproved. The full Phase 2 configuration grid
> and Phase 3 retention work remain open.
> Branch: `challenge/lcl002-1`
> Objective: Evaluate an E-style literal-selection strategy in MRS, address memory-retention constraints, and validate whether `LCL002-1` can be solved or advanced beyond the previous search frontier.

---

## 1. Problem Statement & Findings Recap

Controlled E 3.2.5 ablations on the standalone TPTP-v10.0.0 input committed at
`docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p` confirmed:
- **Literal selection is decisive:** Plain weight ordering (`Clauseweight(ConstPrio,1,1,1)` or `-x Weight`) with no selection or with `SelectComplex` results in `ResourceOut` at 60 s+. With `SelectMaxLComplex` or `SelectMaxLComplexAvoidPosPred`, E refutes in **~1.2 s / 4,952 processed clauses**.
- **MRS lacks ordering-based selection:** Existing variants (`All`, `AllNegative`, `MaxNegative`, `MaxNegativeOrMaxPositive`) only use symbol-count weight or polarity, never KBO/LPO ordering maximality. Furthermore, `apply_max_neg` in `strategy.rs` silently rewrites `AllNegative` to `MaxNegative` on all equality-free problems unless `MRS_NO_SINGLE_NEG=1` is set.
- **Base strategy clarification:** MRS base `s8` is `LPO + GoalDirected(10)`, not KBO weight. The real E-like KBO base strategies are `s1` (`AgeWeight(3) + KBO`) and `s11` (`ConjSymbolBoost + KBO`).
- **Memory retention is a co-equal blocker:** `SearchState::clause_store` and `proof_arena` are append-only. Under the local 5,192 MB budget, MRS runs out of memory around 1,500 processed clauses. Validating an E-like solve point (~5,000 processed) locally requires mitigating clause/term retention.

---

## 2. Phase Breakdown

### Phase 1: Port E's `SelectMaxLComplex` into `mrs-calculus`

1. **Add Enum Variant:**
   - In `crates/mrs-calculus/src/literal_selection.rs`:
     ```rust
     pub enum LiteralSelection {
         All,
         AllNegative,
         MaxNegative,
         MaxNegativeOrMaxPositive,
         MaxLComplex, // E-style maximal negative literal selection
     }
     ```

2. **Core Selection Logic (`selected_literals_max_lcomplex_id`):**
   - Signature:
     ```rust
     pub fn selected_literals_max_lcomplex_id(
         clause: &IdClause,
         ordering: &TermOrdering,
         bank: &mut TermBank,
     ) -> Vec<usize>
     ```
   - **Step 1: Compute maximal literals under `ordering`.**
     - For each literal, convert/intern its atom into a synthetic term (matching the logic in `restrict_to_maximal_id`).
     - A literal index `i` is maximal iff no literal `j != i` has `ordering.compare_id(atom_j, atom_i, bank) == TermComparison::Greater`.
   - **Step 2: Rule evaluation matching E's `SelectMaxLComplex`:**
     - If `maximal_indices.len() <= 1`:
       Return `maximal_indices` (or `(0..clause.literals.len()).collect()` if empty). In E, "no selection" means ordered resolution on maximal literals.
     - If `maximal_indices.len() > 1`:
       - Check for maximal negative literals (`maximal_indices.iter().filter(|&&i| !clause.literals[i].positive)`):
         1. *Pure variable:* negative literal where LHS and RHS are free variables (`X != Y`). For predicate `p(...)`, not applicable.
         2. *Ground maximal negative:* maximal negative literal with no free variables, highest `diff_weight` (atom symbol weight).
         3. *General maximal negative:* maximal negative literal with highest `diff_weight`.
         - If any maximal negative literal matches, return `vec![best_idx]`.
       - If all maximal literals are positive:
         - Fallback to `SelectLComplex`: pick the best negative literal across the entire clause (pure variable -> ground highest weight -> general highest weight).
         - If clause is all-positive, return `maximal_indices`.

3. **Wire into Given-Clause Loop:**
   - In `crates/mrs-search/src/given_clause.rs`:
     - Update the 4 call sites where `selected_literals_id` is called for `given` and active partner clauses:
       - Lines ~2258, ~2345, ~2461, ~2502.
     - When `config.literal_selection == LiteralSelection::MaxLComplex`, invoke `selected_literals_max_lcomplex_id(&clause, &ordering, &mut state.term_bank)`.
   - In `crates/mrs-search/src/strategy/named.rs`:
     - In `apply_experiment_overrides`, support `MRS_EXP_LITERAL_SELECTION=max_lcomplex`.
   - In `crates/mrs-search/src/strategy.rs`:
     - Ensure `apply_max_neg` does not overwrite `LiteralSelection::MaxLComplex`.

4. **Unit Tests in `mrs-calculus`:**
   - Test clause with 1 maximal positive, 1 non-maximal negative -> returns maximal positive.
   - Test clause with 1 maximal positive, 1 maximal negative -> selects the maximal negative.
   - Test clause with 2 maximal negatives of different weights -> selects the heavier maximal negative.
   - Test clause with 2 maximal positives and 1 non-maximal negative -> selects the non-maximal negative (fallback `SelectLComplex`).

   Implemented as four tests in `literal_selection.rs`; the maximal-positive
   partner path also has a focused resolution regression in `mrs-search`.

---

### Phase 2: Experimental Evaluation on KBO Strategies (`s1` & `s11`)

1. **Test Configurations on `$TPTP/Problems/LCL/LCL002-1.p` (60 s & 180 s):**
   - Base Strategy `s1` (`AgeWeight(3) + KBO`) with:
     - `MRS_EXP_LITERAL_SELECTION=max_lcomplex`
     - Compare queue variants:
       - `MRS_EXP_SELECTION=queue:weight=1` (pure weight)
       - `MRS_EXP_SELECTION=fifo`
       - `MRS_EXP_SELECTION=queue:weight=2,age=1` (mixed)
     - Test both `MRS_EXP_AVATAR=0` and default AVATAR.
     - Set `MRS_EPR_GROUND=0` to avoid EPR pre-pass overhead.
   - Base Strategy `s11` (`ConjSymbolBoost + KBO`) with the same grid.

2. **Telemetry & Verification:**
   - Record `processed`, `generated`, `passive`, `Peak memory`, and SZS status.
   - Check generated and selected dumps (`MRS_DUMP_GENERATED`, `MRS_DUMP_GIVEN`).
   - Monitor key derivation steps from E's reference proof:
     - `c_0_6` (axiom resolvent)
     - `c_0_8` (weight 21)
     - `c_0_18`, `c_0_22`, `c_0_23`, `c_0_26`
   - Specifically measure whether `c_0_8` and `c_0_23` are selected early instead of being buried behind thousands of lighter non-maximal resolvents.

---

### Phase 3: Address Memory Retention (Local Search Unblock)

If Phase 2 runs show dramatic queue filtering but still hit the 5,192 MB memory wall before reaching 5,000 processed clauses:

1. **Diagnostic Proof Store Bypass (`MRS_NO_PROOF_STORE=1`):**
   - For diagnostic and experiment runs where proof extraction is not required, avoid inserting discarded/simplified passive clauses into `SearchState::clause_store` and `proof_arena`.
   - Only retain active processed clauses and clauses currently in `unprocessed`.
2. **Term Bank Hygiene:**
   - Evaluate whether terms from clauses discarded during LRS pruning can be dereferenced or whether a periodic GC/compacting step is viable for long runs.
3. **Remote Validation:**
   - If the 128 GB remote host (`teenf9901`) becomes reachable, execute the 1–2 hour verification run under full capacity.

---

### Phase 4: Resolution Asymmetry & Subsumption Checks

1. **Check Resolution Eligibility Asymmetry:**
   - In MRS `resolve_selected_id_until`, both parents' resolving literals must be in `sel1` and `sel2`.
   - E's selection only restricts negative literals ("into" position), allowing all maximal positive literals to act as "from" clauses.
   - Verify if any mixed clause is blocked from resolving its positive literal because a negative literal was selected. If so, evaluate making positive literals in active clauses eligible for resolution even when a negative literal is selected.
2. **Subsumption & Generalization Check:**
   - If the chain breaks at `c_0_27` or `c_0_41`, inspect whether a more general subsuming clause was generated and whether it was selected.

3. **Opt-in diagnostic implemented:**
   - `MRS_EXP_RESOLUTION_ASYMMETRY=1` is honored only when the strategy also
     uses `MRS_EXP_LITERAL_SELECTION=max_lcomplex`.
   - The given-side selection stays unchanged. For an active partner, selected
     negative literals remain eligible and maximal positive predicate literals
     are added as "from" literals. Equality-containing clauses retain the
     existing conservative behavior. The default is off.
   - Unit coverage confirms that the mixed-clause positive is blocked without
     the extension and produces a resolution inference with it.
   - On `LCL002-1`, the mixed-queue s1 run with LRS disabled timed out after
     240 s with 2,064 processed / 176,950 generated; the matching no-asymmetry
     240 s observation recorded 4,265 / 135,990. A separate 180 s run with
     AVATAR disabled timed out at 1,638 / 130,545. These are single-run
     diagnostics, not a paired promotion result; the asymmetry did not refute
     `LCL002-1` and reduced processed throughput in the observed run.

---

### Phase 5: Regression Validation & Portfolio Promotion Policy

1. **Run Full Verification Suite:**
   - `cargo check`
   - `cargo clippy --all -- -D warnings`
   - `cargo fmt --all --check`
   - `cargo test --workspace`
2. **Regression Check on FNE / UEQ / FEQ Samples:**
   - Run standard benchmark subset (16–30 problems) to verify no performance or completeness regressions when `MaxLComplex` is not explicitly enabled.
3. **Update Research Documentation:**
   - Record all empirical results, processed counts, and memory numbers in `docs/research/lcl002-s8-experiments.md`.

The consolidated challenge branch passed all four workspace gates in the Nix
development shell. A sequential 18-problem CASC-30 smoke
(`6` each from FNE, FEQ, and UEQ; one worker; 3 s internal limit; 3,000 MB
memory cap) had identical SZS statuses between the pre-change binary and the
current binary: 2 raw `Theorem`, 16 `Timeout`. Total processed clauses were
74,054 vs. 74,562, and mean processed rate was 1,788.4 vs. 1,787.9 clauses/s.
The local corpus has no reference-answer table, so these rows are status and
throughput regression observations, not certified score evidence.

The remediation-branch screen is in
`docs/research/lcl002-s8-experiments.md` §"Remediation-branch experiment
screen". Its current findings do not justify promoting the 32K cache cap, the
global SR-width override, or the default LRS age reserve as-is. The team
challenge defines follow-up acceptance tests for each.

---

## 3. Risk Assessment & Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Computing KBO maximality per literal is computationally expensive | Slower inference generation rate | Restrict atom comparison to syntactic terms; memoize or filter identical atoms; only run on clauses with >1 literal |
| Memory watchdog overshoot on 8 GB host | Process killed by OOM killer or address-space abort | Keep individual test runs bounded at 60 s–120 s; use `MRS_NO_PROOF_STORE=1` if testing higher clause counts |
| Asymmetric resolution eligibility discrepancy with E | MRS fails to find refutation despite selecting the same negative literal | Trace exact resolvents against E's `c_0_6` ladder; adjust `resolve_selected_id_until` eligibility if needed |
| Unintended changes to existing CASC schedules | Score regression on other divisions | Keep `MaxLComplex` behind experimental flags and explicit opt-in until validated via paired campaigns |
