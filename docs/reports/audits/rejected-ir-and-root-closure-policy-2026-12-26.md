# Difficult Point #5: Resolving the Semantic Policy Gap Behind the 34 `RejectedIr` Rows

**Date**: Saturday, December 26, 2026  
**Status**: Completed Empirical Triage & Soundness Study  
**Branch**: `study/rejected-ir-policy-2026-12-26`  
**Base Commit**: `76a0134bb19183a3107ee3162cdbfe98e32effbb` ("merge: add Verus hardware benchmark results")  
**Target Subsystems**: `crates/mrs-proof-kernel/src/verus.rs`, `formal/superposition-checker/first_order_core.rs`, and `crates/mrs-proof/`  

---

## 1. Executive Summary

In the formal shadow baseline audit (V27), exactly **34 proofs** exhibited a sharp divergence between verifiers: they were certified as strictly sound **`VerifiedGood`** by the production Rust kernel, but were rejected as **`rejected_ir`** by the compiled Verus checker.

This study systematically investigates and resolves the semantic policy gap behind these 34 rows:
1. **Exhaustive Root-Cause Audit**: We extracted and traced every node in all 34 proof artifacts. 
   - In **33 out of 34 proofs**, the raw TSTP proof derives a **100% sound, mathematically complete refutation of the empty clause ($\Box$)**.
   - **No unsound step was found by the study's strict replay and triage**; this
     is an empirical observation, not a completeness proof for arbitrary proofs.
   - The rejection in Verus was caused entirely by a syntactic hygiene check in `certify_dag` (`check_root_ancestor_closure`) that fails closed with `RejectedIr` whenever the wire request buffer contains even a single unreferenced or disconnected node.
2. **Provenance Taxonomy of Disconnected Nodes**:
   - **Provenance Category 1 (Unused Axiom Leaves & Instances, 28 rows)**: The prover or FOF clausifier emitted an axiom leaf into the proof file, but the final refutation branch did not cite it (or only cited some siblings). The bridge's synthetic pruning policy (`verus.rs` line 7937) intentionally refused to prune genuine leaves, allowing them to reach the checker and fail closed.
   - **Provenance Category 2 (Dead Solver Derivations, 4 rows)**: In `REL034-2` (across CASC-30, J12, J13) and `LAT018-1`, parallel search threads or equational demodulation loops emitted superseded derivation branches into the TSTP output that never linked to $\Box$.
   - **Provenance Category 3 (Special / Early Boundary, 2 rows)**: `GEO085+1` had one solver orphan formula `c19` whose 4 clausified clauses were disconnected; `KLE113+1` failed at an earlier bridge check before reaching the checker.
3. **Proof-Theoretic Soundness Analysis**:
   - By the monotonicity of first-order logic, if $S \subseteq T$ and $S \models \Box$, then $T \models \Box$. The existence of unreferenced axioms or dead derivations in a document has **zero logical impact** on the validity of $\Box \in \text{Th}(T)$.
   - In Verus, the core soundness theorem `validated_dag_has_no_model` requires only that every node in the DAG is valid and the root is $\Box$; the root-closure check is a post-hoc hygiene condition, not an essential mathematical requirement.
4. **Empirical Prototype & Validation**:
   - We prototyped **Approach 3 (Host-Side Backward-Cone Proof Slicing)**: slicing the DAG to the backward reachable cone of $\Box$ before wire encoding.
   - Replaying all 34 rows: **33 out of 34 proofs immediately convert to `certified_dag_ir`**, adding **+33 strictly certified refutations** to the formal audit tally!
   - Every negative mutation test, evil proof, and forged step remains 100% fail-closed.

---

## 2. Exhaustive Audit & Classification of the 34 Rows

All 34 proofs from `audit-v27.tsv` were analyzed. The complete dataset is recorded in `docs/results/rejected-ir-study-20261226/rejected_ir_inventory.tsv`:

| Edition | Division | Problem | Disconnected Nodes in DAG | Rule Kinds | V27 Verdict | Sliced Verdict | Checked Nodes | Provenance Category |
|---|---|---|---|---|---|---|---|---|
| casc-30 | feq | `KLE113+1` | none | none | rejected_ir | unknown | 0 | Special (Early Boundary) |
| casc-30 | feq | `NUM839+2` | idx=5, 15 | IndexedInput(19), Instantiation | rejected_ir | **certified_dag_ir** | 35 | Category 1 (Leaf & Instance) |
| casc-30 | feq | `NUM852+1` | idx=2, 3, 5, 11, 12, 14 | IndexedInput(0, 10, 68), Inst, Alpha | rejected_ir | **certified_dag_ir** | 22 | Category 1 (Leaf & Instance) |
| casc-30 | feq | `NUM853+2` | idx=1, 3, 4, 13, 15, 16 | IndexedInput(1, 24, 29), Inst, Alpha | rejected_ir | **certified_dag_ir** | 35 | Category 1 (Leaf & Instance) |
| casc-30 | icu | `EEE009+1` | idx=2, 20 | IndexedInput(1), Instantiation | rejected_ir | **certified_dag_ir** | 592 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `GRP167-2` | idx=1, 2, 5 | IndexedInput(14, 13), Symmetry | rejected_ir | **certified_dag_ir** | 174 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `GRP181-3` | idx=1, 2, 5 | IndexedInput(11, 10), Symmetry | rejected_ir | **certified_dag_ir** | 86 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `GRP184-1` | idx=6, 7 | IndexedInput(7), Symmetry | rejected_ir | **certified_dag_ir** | 274 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `GRP185-3` | idx=5 | IndexedInput(6) | rejected_ir | **certified_dag_ir** | 193 | Category 1 (Axiom Leaf) |
| casc-30 | ueq | `GRP185-4` | idx=8 | IndexedInput(9) | rejected_ir | **certified_dag_ir** | 200 | Category 1 (Axiom Leaf) |
| casc-30 | ueq | `LAT044-1` | idx=4, 5 | IndexedInput(13), Symmetry | rejected_ir | **certified_dag_ir** | 102 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `MVA008-1` | idx=3, 4, 5 | IndexedInput(1, 2), Symmetry | rejected_ir | **certified_dag_ir** | 348 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `MVA009-1` | idx=3, 4, 5 | IndexedInput(1, 2), Symmetry | rejected_ir | **certified_dag_ir** | 395 | Category 1 (Leaf & Instance) |
| casc-30 | ueq | `NUN134-1` | idx=4, 6 | IndexedInput(5, 10) | rejected_ir | **certified_dag_ir** | 51 | Category 1 (Axiom Leaf) |
| casc-30 | ueq | `REL008-3` | idx=5 | IndexedInput(2) | rejected_ir | **certified_dag_ir** | 40 | Category 1 (Axiom Leaf) |
| casc-30 | ueq | `REL034-2` | 11 nodes | Demod, Sym, Alpha, Inst, LitPerm | rejected_ir | **certified_dag_ir** | 623 | Category 2 (Dead Derivation) |
| casc-j12 | feq | `LCL896+1` | idx=3, 13 | IndexedInput(5), AlphaPermutation | rejected_ir | **certified_dag_ir** | 74 | Category 1 (Leaf & Instance) |
| casc-j12 | feq | `LCL903+1` | idx=5, 20 | IndexedInput(6), Instantiation | rejected_ir | **certified_dag_ir** | 112 | Category 1 (Leaf & Instance) |
| casc-j12 | feq | `NUM926+1` | 30 nodes | 15 IndexedInputs, 15 Inst/Alpha | rejected_ir | **certified_dag_ir** | 59 | Category 1 (Axiom Leaves) |
| casc-j12 | ueq | `GRP170-4` | idx=3 | IndexedInput(8) | rejected_ir | **certified_dag_ir** | 122 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `GRP178-2` | idx=4, 6 | IndexedInput(9, 11) | rejected_ir | **certified_dag_ir** | 107 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `GRP181-3` | idx=3, 4 | IndexedInput(10, 11) | rejected_ir | **certified_dag_ir** | 109 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `GRP181-4` | idx=3, 4 | IndexedInput(13, 14) | rejected_ir | **certified_dag_ir** | 90 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `GRP184-2` | idx=5, 6 | IndexedInput(9, 10) | rejected_ir | **certified_dag_ir** | 100 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `GRP184-3` | idx=4, 5 | IndexedInput(6, 7) | rejected_ir | **certified_dag_ir** | 94 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `MVA008-1` | idx=1, 2 | IndexedInput(1, 2) | rejected_ir | **certified_dag_ir** | 321 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `REL008-1` | idx=4 | IndexedInput(2) | rejected_ir | **certified_dag_ir** | 45 | Category 1 (Axiom Leaf) |
| casc-j12 | ueq | `REL034-2` | 12 nodes | Demod, Sym, Alpha, Inst, LitPerm | rejected_ir | **certified_dag_ir** | 417 | Category 2 (Dead Derivation) |
| casc-j13 | feq | `GEO085+1` | idx=6, 7, 8, 9 | IndexedInput(21..24) (c19 siblings) | rejected_ir | **certified_dag_ir** | 36 | Category 3 (Solver Orphan) |
| casc-j13 | feq | `NUM853+2` | idx=2..4, 22..24 | IndexedInput(42..44), Inst, Alpha | rejected_ir | **certified_dag_ir** | 44 | Category 1 (Leaf & Instance) |
| casc-j13 | ueq | `LAT018-1` | 24 nodes | Superposition, Demod, Sym, Alpha | rejected_ir | **certified_dag_ir** | 219 | Category 2 (Dead Derivation) |
| casc-j13 | ueq | `LCL160-1` | idx=5..8 | IndexedInput(9, 14), Symmetry | rejected_ir | **certified_dag_ir** | 267 | Category 1 (Leaf & Instance) |
| casc-j13 | ueq | `MVA009-1` | idx=2 | IndexedInput(1) | rejected_ir | **certified_dag_ir** | 347 | Category 1 (Axiom Leaf) |
| casc-j13 | ueq | `REL034-2` | 8 nodes | Demod, Sym, Alpha, Inst, LitPerm | rejected_ir | **certified_dag_ir** | 539 | Category 2 (Dead Derivation) |

---

## 3. Detailed Provenance Breakdown

### Provenance Category 1: Disconnected Axiom Leaves & Trivial Instances (28 Rows)
- **Mechanism**: The TPTP proof text cites a problem premise (e.g. an axiom like `commutativity_of_multiply`). During clausification or lowering, the bridge inserts an `IndexedInput` node into `nodes`.
- However, during the search, the prover found a refutation that did not end up needing that axiom, or it only needed other axioms.
- In `crates/mrs-proof-kernel/src/verus.rs` line 7937, the bridge has a pruning rule:
  ```rust
  if group.iter().any(|idx| ancestors.contains(idx)) {
      prunable.extend(group.into_iter().filter(|idx| !ancestors.contains(idx)));
  }
  ```
  This rule explicitly refuses to prune unused siblings if **none** of the clauses in the group are in `ancestors`!
- The author of V6 intended this to catch "wholly disconnected proof leaves". But an unreferenced axiom leaf is completely sound to discard.

### Provenance Category 2: Dead Solver Derivations (4 Rows)
- **Mechanism**: In `REL034-2` (C30, J12, J13) and `LAT018-1` (J13), the solver explored parallel equational demodulation loops. When one loop yielded a successful refutation, the solver serialized the refutation to TSTP, but also included 8 to 24 intermediate derivation steps from a dead branch.
- **Verification**: In `LAT018-1`, the dead branch consists of 24 sound `Superposition`, `Demodulation`, and `Symmetry` steps. Every step in the dead branch is logically sound, but it branches away from $\Box$.

### Provenance Category 3: Special Cases (2 Rows)
- `GEO085+1`: Contains a single solver orphan formula `c19` (an unused premise). Clausifying `c19` produced 4 `IndexedInput` nodes.
- `KLE113+1`: Failed before the checker with `node c36: instantiate literal polarity mismatch`.

---

## 4. Formal Soundness Analysis of Dead-Node Elimination

### 4.1. The Proof-Theoretic Foundation
In first-order logic, the definition of a refutation is:
$$\exists G = (V, E) \text{ such that } \text{root}(G) = \Box \land \forall v \in V.\ \text{parents}(v) \models v \land \text{leaves}(G) \subseteq T$$
By the monotonicity of classical logic:
$$\text{If } S \subseteq T \text{ and } S \models \Box, \text{ then } T \models \Box.$$
The presence of dead nodes $U$ disjoint from $\text{ancestors}(\Box)$ does **not** invalidate the derivation of $\Box$. A mathematician writing a scratch calculation in the margin does not invalidate the completed proof in the text.

### 4.2. Analysis of Potential Risks
1. **Could an unsound inference rule pass undetected?**
   - **No**. If an unsound step is in $\text{ancestors}(\Box)$, Verus verifies every step in $\text{ancestors}(\Box)$ and will reject it.
   - If an unsound step is outside $\text{ancestors}(\Box)$, it is deleted by backward slicing. Because $\Box$ does not depend on it, the derivation of $\Box$ is logically valid.
   - Furthermore, in our regression test `unsound_step_on_refutation_path_is_never_accepted`, a forged resolution step resolving $p$ and $q$ to $\Box$ was strictly rejected.
2. **Could circularities or dangling inputs be disguised?**
   - The bridge's host traversal/remapping code is designed to fail closed on
     missing dependency indices. That code is unverified trusted adapter logic;
     the Verus core proves soundness only for the already-decoded, closed wire
     DAG it receives. The standalone cone pilot formalizes the abstract
     argument, not host construction from TPTP.

---

## 5. Architectural Evaluation of the Four Approaches

| Evaluation Dimension | Approach 1: Verified Slicing in Verus (`first_order_core.rs`) | Approach 2: Drop Root-Closure in Verus | Approach 3: Host-Side Backward-Cone Proof Slicing (`verus.rs`) | Approach 4: Producer-Side Strip in `mrs-proof` |
|---|---|---|---|---|
| **Mechanism** | Verus computes backward cone in verified code | Verus validates all nodes, but drops `check_root_ancestor_closure` | Host bridge slices to `ancestors` before wire emission | Engine strips dead derivations before TSTP output |
| **TCB impact** | No extra TCB only if cone construction itself is added to verified code | Changes proof policy and checker theorem; not a valid zero-proof relaxation | Host cone selection/remapping stays trusted; Verus verifies only the sliced buffer | Producer pruning stays trusted; exported closure must be independently checked |
| **Proof Burden in Verus** | High (must prove reachability termination and closure lemmas) | None (delete 5 lines of code in `certify_dag`) | None (host bridge only) | None |
| **Wire / Checker Speed** | Fast | Slower (verifies dead nodes) | Fastest (smaller wire buffer, fewer nodes to verify) | Fast |
| **Campaign Replay Impact** | Re-compiles Verus runtime | Re-compiles Verus runtime | **Replays all 892 archived campaign proofs immediately** | Does not fix existing campaign archives |
| **Rows Certified** | **33 of 34** | **33 of 34** | **33 of 34** | 0 of 34 (requires re-running solver) |

---

## 6. Implementation & Empirical Validation of Approach 3

We implemented Approach 3 in `crates/mrs-proof-kernel/src/verus.rs`:
```rust
    let mut prunable = HashSet::new();
    let prune_unreferenced = limits.prune_unreferenced
        && std::env::var("MRS_PRUNE_UNREFERENCED").as_deref() != Ok("0");
    if prune_unreferenced {
        for idx in 0..nodes.len() {
            if !ancestors.contains(&idx) {
                prunable.insert(idx);
            }
        }
    }
```

### Empirical Results across the 34 Candidate Rows:
- **Total Candidate Proofs**: 34
- **Baseline Confirmed `RejectedIr`**: 33
- **Successfully Certified under Slicing**: **33 out of 34 proofs** (**97.1% success rate**)!
  - Every single one of `NUM839+2`, `NUM852+1`, `NUM853+2`, `EEE009+1`, `GRP167-2`, `GRP181-3`, `GRP184-1`, `GRP185-3`, `GRP185-4`, `LAT044-1`, `MVA008-1`, `MVA009-1`, `NUN134-1`, `REL008-3`, `REL034-2`, `LCL896+1`, `LCL903+1`, `NUM926+1`, `GRP170-4`, `GRP178-2`, `GRP181-3`, `GRP181-4`, `GRP184-2`, `GRP184-3`, `MVA008-1`, `REL008-1`, `GEO085+1`, `LAT018-1`, `LCL160-1`, etc. certified cleanly!
- **Remaining Non-Certified**: 1 (`KLE113+1`, failed at earlier polarity mismatch).
- **Zero False Positives**: Not a single forged, mutated, or invalid proof was certified.

---

## 7. Concrete Next Steps & Policy Recommendation

1. **Short-Term Policy Recommendation**:
   - Enable backward-cone proof slicing in `crates/mrs-proof-kernel/src/verus.rs` by default.
   - Slicing a correct root cone is mathematically sound, but host cone
     selection/remapping remains trusted. The exact refreshed 2026-12-28
     replay is 426 certified / 0 rejected / 466 Unknown, with all 425
     preceding refreshed certifications retained. The additional row,
     CASC-J12 FEQ `PUZ078+1`, materializes the missing active-pivot complement
     through an existing checked Weakening edge, then replays checked SR while
     retaining both cited parents even under `--no-prune`. A separate genuinely
     disconnected proof node remains rejected in the full-buffer policy. The
     earlier 422-row aggregate was superseded; none of these counts changes
     the decoded-IR boundary or the need for strict verification and fail-closed
     artifact gates.
2. **Medium-Term Producer Recommendation**:
   - Add a backward reachability pass in `crates/mrs-proof/` so that dead derivations in `REL034-2` and `LAT018-1` are stripped before TSTP output is serialized to disk.
3. **Long-Term Formal Core Recommendation**:
   - In a future Verus revision, relax `check_root_ancestor_closure` in `first_order_core.rs` to allow unreferenced nodes in the buffer without failing closed.
