# Research Study: Proof Verification, Semantic Consequence, and Proof DAG Robustness

> **Status:** Active research study and design blueprint (January 2027).  
> **Related Crates:** `crates/mrs-proover`, `crates/mrs-proof`, `crates/mrs-proof-kernel`, `formal/superposition-checker`  
> **Primary Source:** Geoff Sutcliffe, *EuroProofNet WG2: Proof Verification & GDV* (see [full transcript](europroofnet-wg2-geoff-sutcliffe-transcript.md)).

---

## 1. Executive Summary

Automated theorem provers (ATPs) are increasingly relied upon for mission-critical software verification, mathematical certification, and neuro-symbolic alignment (e.g., verifying sub-symbolic LLM derivations against Aunt Agatha-style formal puzzles). However, modern ATPs are complex, highly optimized C++/Rust engines whose internal codebases are prone to incompleteness, subtle soundness bugs, and divergence between emitted status lines (`% SZS status Theorem`) and the actual proof DAG.

Historically, the ATP community sought proof validation through **inference rule replay** (syntactically matching and replaying every deduction rule inside an LCF-style trusted kernel). As highlighted by Geoff Sutcliffe at EuroProofNet WG2, this paradigm has largely collapsed in practice due to rapid rule churn across modern saturation and SMT solvers ("Andy Reynolds inventing a new rule every Tuesday morning").

Instead, the modern proof-verification paradigm championed by **GDV**, **GDV-LP**, and **`mrs-proover`** relies on a dual architecture:
1. **Strict Structural Verification:** Graph-theoretic validation of the proof DAG (acyclicity, refutation termination at `$false`, isolation of negated conjectures, discharged hypotheses, and $\alpha$-equivalent leaf linkage to input axioms).
2. **Semantic Consequence Verification:** Independent semantic obligation checking ($P_1, \dots, P_n \models C$) governed by the TPTP/TSTP semantic status ontology (`theorem`, `counter_theorem`, `esa`), combined with targeted equisatisfiability checkers for Skolemization and definition introduction.

This study formulates an active research program for MRS around proof verification. It investigates:
- Why modern provers output structurally degraded proofs with massive parent bloat (e.g., Drodi listing 1,219 parents where only 63 are required, or Leo-III listing 950 parents where 14 suffice);
- How black-box solver delegation (e.g., `inference(e, ...)` without sub-proof grafting) undermines verification granularity;
- How `mrs-proover` achieves state-of-the-art verification performance on the ProoVer 2026 corpus; and
- How MRS can bridge the gap between high-level semantic consequence checking and machine-checked formal replay in Verus and Dedukti/Lambdapi.

---

## 2. Core Concepts: Status Correctness vs. Artifact Correctness

When an ATP executes on a problem $T \vdash \phi$, validation divides into two orthogonal obligations:

```text
               ┌──────────────────────────────┐
               │         Problem Input        │
               └──────────────┬───────────────┘
                              │
                      [ATP Execution]
                              │
               ┌──────────────┴───────────────┐
               │                              │
     [Status Correctness]           [Artifact Correctness]
     Does % SZS status match        Is the emitted DAG syntactically
     semantic truth?                sound, minimal, and verifiable?
     (Theorem / Unsatisfiable)      (Leaves ⊆ Axioms, Steps valid)
```

1. **Status Correctness:** The solver outputs the mathematically correct SZS status code. In empirical benchmarking (e.g. CASC), status correctness is traditionally assessed through cross-solver consensus ("democratic truth") and known ground-truth problem corpora.
2. **Artifact Correctness:** The solver outputs an independently checkable mathematical object (a refutation DAG terminating in `$false`, or a finite model certificate). 

A critical failure mode identified across competition benchmarks is **correct status for the wrong reason**: a solver correctly identifies a theorem, but its emitted proof DAG contains invalid inference steps, ungrounded leaves, circular dependencies, or bogus Skolem arities.

---

## 3. Semantic Consequence vs. Inference Rule Replay

### 3.1 The Rule Replay Bottleneck
In classic proof-carrying architectures (e.g., Isabelle, Coq, or dedicated reconstruction checkers for SMT solvers), verification is performed by matching each step against a hard-coded set of formal inference rules. 

In practice, this approach faces severe obstacles:
- **Calculus Churn:** Modern provers frequently introduce solver-specific macro-rules, optimized simplifications, or hybrid rules (AVATAR assertion splits, clause-deletion optimizations, contextual literal factoring). Maintaining external replay rules requires perpetual catch-up.
- **Implementation Divergence:** Subtle differences in tie-breaking, term orderings (KBO/LPO parameterizations), or normalization phases mean that two implementations of "superposition" rarely match step-for-step without massive side-data logging.
- **The Self-Verification Paradox:** As observed by Sutcliffe and confirmed by Stephan Schulz, **E cannot reliably verify its own inference steps** when posed as independent isolated lemmas, because E's search heuristics and term orderings dynamically adapt to the smaller sub-problem, causing it to diverge and fail to find the original derivation.

### 3.2 Semantic Consequence Verification
In contrast, GDV and `mrs-proover` abstract away the solver's internal rule name and verify semantic relationships:

$$\text{Parents}(S) \models \text{Conclusion}(S)$$

In TPTP/TSTP format, this is governed by the semantic status annotation:
- `status(thm)`: The conclusion is a semantic logical consequence of its parents.
- `status(cth)`: The conclusion is a counter-theorem (used when negating the conjecture).
- `status(esa)`: Equisatisfiable step (used for Skolemization, NNF translation, and definition introduction).

Verification for `status(thm)` steps reduces to generating a proof obligation:

$$\bigwedge_{p \in \text{Parents}(S)} p \implies \text{Conclusion}(S)$$

and discharging it using an independent, trusted automated reasoning ladder (in-process superposition, CaDiCaL SAT, E, or Vampire).

---

## 4. Empirical Pathologies in Modern Prover Outputs

Evidence collected from CASC and the ProoVer 2026 suite reveals widespread structural and semantic pathologies in modern ATP proof outputs:

### 4.1 Massive Parent Bloat & Premise Redundancy
When provers delegate sub-problems to SAT solvers (e.g., AVATAR in Vampire or Drodi) or external first-order provers (e.g., Leo-III delegating to E), they frequently dump their entire active clause pool into the parent list rather than extracting an **UNSAT core**:

| Solver | Problem / Context | Reported Parents | True Required Parents | Redundancy Ratio |
|---|---|---|---|---|
| **Drodi** | AVATAR SAT Step | 1,219 | 63 | **19.3x** |
| **Leo-III** | Higher-Order External Step | 950 | 14 | **67.8x** |

**Consequences of Premise Bloat:**
- Verification engines waste bounded time budgets re-solving oversized sub-problems.
- Human auditability is destroyed: an inference with 1,200 premises cannot be understood or inspected.
- Downstream lemma reuse and proof compression algorithms become intractable.

### 4.2 Black-Box External Solver Delegation
In provers like Leo-III, proof steps often record:
```tptp
thf(step_42, plain, ..., inference(e, [status(thm)], [parent_1, ..., parent_950])).
```
This represents an extreme loss of granularity. The external solver (E) performed hundreds or thousands of internal inference steps, but the host prover collapses the entire derivation into a single atomic leap labeled `e`. 

The desired architecture is **sub-proof grafting**: the host prover must parse the external solver's TSTP proof output, extract its minimal premise set, and graft the intermediate proof DAG directly into the parent proof.

### 4.3 Structural Syntactic Deficiencies
In the official CASC-J13 ProoVer evaluation, **9 out of 100 benchmark problems were formally disqualified** by the panel due to syntactic and structural non-conformities:
1. **Variable Shadowing:** Reusing bound variable names inside nested quantifiers (e.g. `! [X]: ? [Y]: (s(X, Y) & ! [X]: t(X, Y))`).
2. **Invalid Source Identifiers:** Emitting uppercase identifiers (e.g., parent `S0`) violating TPTP token grammar.
3. **Non-Standard Skolem Arity:** Skolem functions failing to take exactly the in-scope universal variables.
4. **Hypothesis Leaks:** Non-standard formula roles (`hypothesis`) that break refutation assumptions.

---

## 5. Architectural Blueprint: `mrs-proover`

To address these challenges, `mrs-proover` implements a high-throughput, multi-stage verification pipeline:

```text
               ┌──────────────────────────────────────┐
               │ TSTP Proof File + Input Problem File │
               └──────────────────┬───────────────────┘
                                  │
                                  ▼
               ┌──────────────────────────────────────┐
               │ Pass 1: Syntax & DAG Construction    │
               │ - Acyclicity check                   │
               │ - $false refutation root validation  │
               │ - Leaf α/AC-equivalence to problem   │
               │ - Negated conjecture check           │
               └──────────────────┬───────────────────┘
                                  │
                                  ▼
               ┌──────────────────────────────────────┐
               │ Pass 2: Fast-Path Kernel Checks      │
               │ - check_mp (Syntactic Modus Ponens)  │
               │ - check_skolemize (In-scope universals, fresh symbol hash) │
               │ - check_trivial (Reflexivity, tautologies) │
               │ - check_sat (Propositional CaDiCaL)  │
               └──────────────────┬───────────────────┘
                                  │ (Unresolved steps)
                                  ▼
               ┌──────────────────────────────────────┐
               │ Pass 3: Parallel ATP Escalation Ladder│
               │ Rung 0: mrs in-process (fast KBO/AgeWeight) │
               │ Rung 1: E Prover (parallel race)     │
               │ Rung 2: Vampire (parallel race)      │
               │ Rung 3: Vampire-FMB (Counter-model)  │
               └──────────────────┬───────────────────┘
                                  │
                                  ▼
               ┌──────────────────────────────────────┐
               │ Aggregation & Conservative Verdict   │
               │ VerifiedGood | VerifiedBad | Unknown │
               └──────────────────────────────────────┘
```

### 5.1 Key Verification Invariants
1. **Axiom Leaf Grounding:** Every leaf in the derivation must match an original axiom from the input problem modulo $\alpha$-equivalence and AC-matching (`crates/mrs-proover/src/checks/axiom_leaf.rs`). Anonymous `file(_, unknown)` leaves are clausified and verified against problem formulas.
2. **Fresh Skolem Registry:** Skolemization steps (`status(esa)`) enforce that the Skolem function is globally fresh, arity matches universal quantifiers in scope, and conclusion replaces the quantified variable with the Skolem term.
3. **Conservative Refutation Gate:** The ProoVer scoring model penalizes false positives (`Bad -> Good`) by $-10$ points while false rejections (`Good -> Bad`) cost $-1$ point. Consequently, `VerifiedGood` is emitted strictly when 100% of steps are positively confirmed; any unverified step immediately falls back to `Unknown` or `VerifiedBad`.

---

## 6. Active Research Workstreams

### Workstream 1: Automated Parent Pruning & UNSAT Core Extraction
- **Objective:** Quantify and eliminate parent bloat in TSTP proofs before or during verification.
- **Action:**
  - Build an offline diagnostic tool in `crates/mrs-bench` (`mrs-tools audit-parents`) that extracts multi-parent inference steps ($>20$ parents), queries an in-process CaDiCaL instance or E with `--record-parents`, and calculates the minimal UNSAT core.
  - Implement dynamic parent pruning in `mrs-proover`: when a step exceeds a threshold of premises, run a fast UNSAT-core pass to drop inactive premises before spawning external ATP ladder rungs.

### Workstream 2: Sub-Proof Expansion and Proof Grafting
- **Objective:** Eliminate black-box solver calls (`inference(e, ...)` or AVATAR SAT steps) by expanding their internal proof trees into the main DAG.
- **Action:**
  - Define a standardized TSTP sub-proof embedding convention.
  - In `mrs-proover`, implement sub-proof grafting for MRS's own AVATAR derivations: ensure CaDiCaL propositional unsatisfiability certificates (DRAT/LRAT) and first-order sub-refutations are spliced seamlessly into the emitted proof object.

### Workstream 3: Closing the Standalone `mrs` Verifier Gap
- **Objective:** Eliminate dependence on external provers (`eprover`, `vampire`) and model finders (`vampire-fmb`) for standalone verification.
- **Context:** Standalone `mrs-proover --only-mrs` achieves 95.3% on valid proofs but drops from 97.1% to 22.9% on falsified proofs because MRS lacks finite model building (FMB). Mutated invalid steps time out or saturate instead of being refuted, causing `VerifiedBad` to degrade to `Unknown`.
- **Action:**
  - Implement a bounded EPR/finite-domain model generator in `mrs-core`/`mrs-search` to quickly search for small counter-models ($|D| \le 4$) for individual invalid inference steps.
  - Expand `MrsAtp` strategy selection: replace the single `fast` schedule with a 2-worker portfolio interleaving a lightweight superposition search with an equational counter-model search.

### Workstream 4: Formal Assurance Bridge (Verus & Lambdapi)
- **Objective:** Connect MRS's semantic consequence verifier with machine-checked proof kernels.
- **Action:**
  - Evaluate GDV-LP's approach of emitting Lambdapi terms via Zenon Modulo for Dedukti verification.
  - Advance the formal superposition checker in `formal/superposition-checker/` to verify decoded IR proof segments generated by MRS's strict kernel, extending the scope from unit equalities to full superposition with redundancy elimination.

---

## 7. Study Milestones & Artifact Inventory

| Phase | Target Date | Deliverables | Success Criteria |
|---|---|---|---|
| **Phase A** | Q1 2027 | Parent bloat census across TPTP v10 & CASC-30 corpus | Quantify parent redundancy ratios across all major provers |
| **Phase B** | Q2 2027 | UNSAT core minimization integrated into `mrs-proover` | $>30\%$ reduction in verification time on AVATAR/heavy-parent proofs |
| **Phase C** | Q3 2027 | Finite counter-model builder for standalone `mrs-proover` | Standalone detection rate on mutated proofs improves from 22.9% to $>85\%$ |
| **Phase D** | Q4 2027 | ProoVer 2027 evaluation and formal Verus bridge | Maintain $100\%$ precision with zero unsound verdicts on official corpora |

---

## 8. References & Related Documentation

- [Full Transcript: EuroProofNet WG2 (Geoff Sutcliffe)](europroofnet-wg2-geoff-sutcliffe-transcript.md)
- [ProoVer Guide (`docs/guides/proover.md`)](../guides/proover.md)
- [Trust and Verification Reference (`docs/reference/trust-and-verification.md`)](../reference/trust-and-verification.md)
- [Formal Assurance Implementation Roadmap (`docs/research/formal-assurance-roadmap.md`)](formal-assurance-roadmap.md)
- [ProoVer 2026 Benchmark Report (`docs/reports/proover/proover-2026.md`)](../reports/proover/proover-2026.md)
- [Standalone vs. Ladder Verifier Study (`docs/reports/proover/study1-standalone-vs-ladder.md`)](../reports/proover/study1-standalone-vs-ladder.md)
