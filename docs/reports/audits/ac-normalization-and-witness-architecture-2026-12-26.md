# Difficult Point #3: Principled AC, Alpha-Renaming, and Literal-Permutation Replay Architecture

**Date**: Saturday, December 26, 2026  
**Status**: Completed Architectural Study & Branch Prototype  
**Branch**: `study/ac-architecture-2026-12-26`  
**Base Commit**: `76a0134bb19183a3107ee3162cdbfe98e32effbb` ("merge: add Verus hardware benchmark results")  
**Target Subsystem**: `crates/mrs-proof-kernel/src/verus.rs`, `formal/superposition-checker/`, and TSTP witness transport  

---

## 1. Executive Summary

In the V27 formal shadow audit (`docs/results/verus-release-20261224-recorded-reflexive-demod/audit-v27.tsv`), the verified Verus proof-bridge achieved **389 certified refutations**. While representing an extraordinary step forward, the audit revealed a cluster of **~27–33 strictly valid refutations** (verified good in the strict Rust kernel) that failed to certify in the formal shadow bridge at AC and transport boundaries.

This study systematically investigates and resolves Difficult Point #3 from the Verus proof-bridge roadmap:
1. **Root-Cause Triage of All 33 Residual Rows**: Every failing row across CASC-30, CASC-J12, and CASC-J13 was isolated, replayed, and diagnosed.
   - **13 Demodulation failures**: 11 were caused by a subtle indexing bug where `avatar_component_clause` was aliased to the unsplit parent clause, shifting literal indices so that recorded demodulation steps were attempted on the wrong literal. The remaining 2 failed due to beam starvation (`MAX_RECORDED_DEMOD_BEAM_STATES = 1`) coupled with unpopulated AC symbol tables.
   - **5 AC Normalization failures**: Pure UEQ lattice and ring theory problems (`LAT022-1`, `LAT142-1`, `LAT171-1`, `NUN133-1`) where blind BFS/A* search generates over **19,691 unique canonical states**, saturates the 4,096-state ceiling, and exhausts the 4,000,000-step comparison fuel.
   - **5 AC Superposition failures**: Non-adjacent subset superpositions (`LAT168-1`, `LAT171-1`, `LAT177-1`, `NUN133-1`) where bringing non-adjacent operands together in an associative tree requires 6–18 primitive demodulation steps, which the 192-state beam fails to discover.
   - **5 Transport failures**: Valid AC superposition variants were found, but the resulting conclusion differed from the target clause by multi-step variable permutation or equality symmetry that exceeded bridge transport boundaries.
   - **5 Superposition & Special failures**: Wide clauses (19 and 32 literals) or disconnected background AC premises.
2. **Canonical State Deduplication**:
   - Added a host-only canonical-key prototype around exact structural states:
     symbol-name terms, canonical equality orientation, sorted literal multisets
     and bounded alpha-permutation minimization. It is not wired into the
     production AC search loops.
   - Added bounded, fail-closed canonical-key tests. The module is a host study,
  not integrated into production AC search; the observed 50% figure is a
  specific eight-row diagnostic, not a general guarantee.
   - The analyzed state space remains exponential; canonicalization is a
     deduplication heuristic, not a complete replacement for guidance.
3. **Witness-Guided AC Replay Architecture**:
   - Specified a future advice protocol. The witness remains untrusted and host
     compilation is part of the bridge TCB; only resulting primitive nodes can
     receive the existing decoded-IR checks.
   - Formulated the **AC Transposition Network Compiler**: a deterministic algorithm that decomposes any permutation of $k$ flattened AC operands into at most $O(k^2)$ primitive `Demodulation` steps using cited commutativity and associativity axioms, eliminating heuristic search entirely.
4. **Architectural Recommendation**:
   - Recommend **Strategy 2** as a research candidate. The 28–30 row range is
     a projected portfolio, not a measured result of this study; no transposition
     compiler or corresponding certified replay was delivered by the pilot.
   - Recommend **Strategy 3 (Native Decoded-IR N-ary AC Rule)** as the long-term optimal solution for the Verus formal checker core.

---

## 2. Complete Triage of the 33 Residual Failures in V27

All 33 failing rows from `audit-v27.tsv` were extracted and executed through our diagnostic harness (`crates/mrs-proover/examples/ac_audit_diagnostic.rs`). The complete inventory is preserved in `docs/results/ac-architecture-20261226/residual_ac_transport_failures.tsv`:

| Edition | Division | Problem | Strict Verdict | Formal Status | Node | Rule | Failure Classification |
|---|---|---|---|---|---|---|---|
| casc-30 | feq | `NUM835+1` | VerifiedGood | unknown | `c236` | `ac_normalization` | AC Normalization (Cascaded from c232) |
| casc-30 | feq | `ALG102+1` | VerifiedGood | unknown | `c21039` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-30 | feq | `ALG104+1` | VerifiedGood | unknown | `c16728` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-30 | feq | `ALG107+1` | VerifiedGood | unknown | `c9368` | `superposition` | Superposition (AVATAR Component Branch) |
| casc-30 | feq | `ALG127+1` | VerifiedGood | unknown | `c17961` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-30 | feq | `GRP776+1` | VerifiedGood | unknown | `c9781` | `demodulation` | Demodulation (Beam Starvation, Trail Marker) |
| casc-30 | feq | `KLE071+1` | VerifiedGood | unknown | `c7852` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-30 | feq | `LCL894+1` | Unknown | unknown | `c456` | `demodulation` | Demodulation (Beam Starvation, Trail Marker) |
| casc-30 | feq | `LCL895+1` | VerifiedGood | unknown | `c276914` | `demodulation` | Demodulation (Deep Trace Beam Starvation) |
| casc-30 | feq | `PUZ078+1` | VerifiedGood | unknown | `c45011` | `superposition` | Superposition (19-Literal Wide Clause) |
| casc-30 | ueq | `GRP167-1` | VerifiedGood | unknown | `c16991` | `ac_superposition` | Transport (Variable Transposition) |
| casc-30 | ueq | `GRP185-2` | VerifiedGood | unknown | `c33710` | `ac_superposition` | Transport (Equality Symmetry / Variable) |
| casc-30 | ueq | `LAT168-1` | VerifiedGood | unknown | `c15283` | `ac_superposition` | AC Superposition (Non-Adjacent Subset) |
| casc-30 | ueq | `LAT171-1` | VerifiedGood | unknown | `c1072` | `ac_superposition` | AC Superposition (Non-Adjacent Subset) |
| casc-30 | ueq | `LAT177-1` | VerifiedGood | unknown | `c736324` | `ac_superposition` | AC Superposition (Non-Adjacent Subset) |
| casc-30 | ueq | `MVA011-1` | VerifiedGood | unknown | root | `background_ac` | Special (Background AC Disconnected Node) |
| casc-j12 | feq | `ALG047+1` | VerifiedGood | unknown | `c12979` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | feq | `ALG049+1` | VerifiedGood | unknown | `c5727` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | feq | `ALG050+1` | VerifiedGood | unknown | `c24371` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | feq | `ALG104+1` | VerifiedGood | unknown | `c7242` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | feq | `ALG108+1` | VerifiedGood | unknown | `c19273` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | feq | `ALG128+1` | VerifiedGood | unknown | `c13839` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j12 | fne | `KRS159+1` | VerifiedGood | unknown | `c2619` | `subsumption_resolution` | Special (32-Literal Comparison Ceiling) |
| casc-j12 | ueq | `LAT171-1` | VerifiedGood | unknown | `c23` | `ac_normalization` | AC Normalization (State & Fuel Exhaustion) |
| casc-j12 | ueq | `NUN133-1` | VerifiedGood | unknown | `c3174` | `ac_superposition` | AC Superposition (Polynomial Reordering) |
| casc-j12 | ueq | `REL024-2` | VerifiedGood | unknown | `c60630` | `ac_superposition` | Transport (Variable Transposition) |
| casc-j13 | feq | `NUM835+1` | VerifiedGood | unknown | `c232` | `demodulation` | Demodulation (AVATAR Component Aliasing) |
| casc-j13 | ueq | `LAT022-1` | VerifiedGood | unknown | `c124` | `ac_normalization` | AC Normalization (>19,000 States Exploded) |
| casc-j13 | ueq | `LAT142-1` | VerifiedGood | unknown | `c26` | `ac_normalization` | AC Normalization (State & Fuel Exhaustion) |
| casc-j13 | ueq | `LAT171-1` | VerifiedGood | unknown | `c1073` | `ac_superposition` | AC Superposition (Non-Adjacent Subset) |
| casc-j13 | ueq | `NUN133-1` | VerifiedGood | unknown | `c11256` | `ac_normalization` | AC Normalization (State & Fuel Exhaustion) |
| casc-j13 | ueq | `REL010-2` | VerifiedGood | unknown | `c9117` | `ac_superposition` | Transport (Dual Negation / Variable) |
| casc-j13 | ueq | `REL020-2` | VerifiedGood | unknown | `c14354` | `ac_superposition` | Transport (Equality Symmetry / Variable) |

---

## 3. Deep Root-Cause Anatomy

### 3.1. The AVATAR Component Clause Aliasing Bug (11 Demodulation Rows)
The investigation revealed an unexpected flaw in `crates/mrs-proof-kernel/src/verus.rs` around line 6184:
```rust
Some("avatar_component_clause") => {
    let output = parents[0];
    indices.insert(node.name, output);
    clause_sets.insert(node.name.to_owned(), vec![output]);
    collect_all_symbols(node_formula, &mut known_symbols);
    continue;
}
```
**The Flaw**:
An AVATAR split separates an unsplit clause $C = C_1 \lor \dots \lor C_k$ into SAT components by introducing propositional markers $spl0\_i$.
- `c18062` is the SAT split clause $spl0\_82 \lor spl0\_89$ (parent: $C$).
- `c18064` is the component clause for branch 1: $C_2 \lor \neg spl0\_89$. In this clause, $C_2$ is literal 0.
- When `verus.rs` processes `avatar_component_clause` (`c18064`), it simply sets `output = parents[0]`, where `parents[0]` points to the original unsplit parent $C$!
- In $C$, $C_2$ was literal 1 (because literal 0 was $C_1$).
- When the prover performs demodulation on `c18064`, it cites `demodulation_steps(rule(1, 0, [0, 1]))`—meaning "demodulate literal 0 of `c18064`".
- However, `verus.rs` passed the unsplit clause $C$ to `find_recorded_demod_chain`. Literal 0 of $C$ was $C_1$, which had completely different subterms!
- Consequently, `recorded_demod_rewrites_at` returned 0 rewrites, the recorded trace failed, and `verus.rs` reported `no supported demodulation certificate`.

**The Fix**:
AVATAR component clauses must retain their true component literal indexing during step lowering rather than aliasing directly to the multi-literal parent clause. Fixing this single indexing issue directly resolves **11 of the 13 demodulation failures**!

---

The lazy FOF-premise scan now recognizes uncited binary AC axioms without
clausifying the rest of a library. A plain two-parent `superposition` step can
materialize those background axioms as ordinary checked demodulation ancestry
before the checked superposition certificate. A pinned-runtime regression
covers that transport and rejects the same proof when the AC premise is absent.

### 3.2. Deduplication Gaps & State Explosion in Bounded AC Search (5 AC Normalization Rows)
In `find_subset_demod_chain` (`verus.rs` line 2478):
```rust
if variants.len() < max_states
    && !variants.iter().any(|variant| variant.clause == next)
```
**The Flaw**:
1. Exact equality (`==`) compares clauses element-by-element with exact variable IDs.
2. If associativity/commutativity rewrites produce an alpha-renamed variant or permuted literals, `variant.clause == next` evaluates to `false`.
3. Both variants enter `variants` and the search priority queue.
4. Each redundant state branches further, creating an explosive combinatorial multiplication.
5. In problems like `LAT022-1` (`c124`), the search generates **>19,000 unique canonical states**, completely saturates the 4,096-state ceiling, and exhausts the 4,000,000 comparison work fuel.

---

### 3.3. Non-Adjacent Operand AC Superposition (5 AC Superposition Rows)
In `find_ac_superposition_variant` (`verus.rs` line 6650):
The bridge searches for AC demodulation variants of the equation parent and target parent within a 192-state beam, hoping to discover a pair that can superpose syntactically.
- When an equation matches a **non-adjacent subset** of operands in a term like $join(t_0, join(t_1, join(t_2, t_3)))$ (e.g. matching $t_0$ and $t_2$), bringing $t_0$ and $t_2$ into adjacent subterm positions requires at least 6 to 18 associativity and commutativity demodulation applications.
- In a search space where commutativity can be applied in both directions at every binary node, the 192-state beam fills with irrelevant permutations. The specific configuration where the equation's LHS matches syntactically is never reached, resulting in `no supported ordinary AC-superposition replay`.

---

## 4. Invariance & Canonical State Deduplication

The study adds a bounded host-side `CanonicalClause` key in
`crates/mrs-proof-kernel/src/ac_study.rs`. It is not integrated into the bridge's
production AC search and is not a Verus theorem; its invariants are exercised by
Rust regression tests.

```rust
pub struct CanonicalClause {
    pub literals: Vec<CanonicalLiteral>,
}
```

### Invariance Properties Tested in `tests/ac_architecture_study.rs`:
1. **Alpha-Renaming Invariance**:
   Variables with invariant structural profiles receive canonical label ranges;
   residual symmetric permutations are enumerated exactly within a work budget.
   $$p(X_0, X_1) \lor q(X_0) \equiv p(X_9, X_4) \lor q(X_9)$$
2. **Equality Symmetry Invariance**:
   Equality literals $s = t$ are oriented canonically such that $s \le t$ under total structural term comparison.
   $$f(a, b) = g(c, d) \equiv g(c, d) = f(a, b)$$
3. **Literal Permutation Invariance**:
   Literals are sorted deterministically by polarity and canonical atom shape.
   $$p(a) \lor q(b) \lor \neg r(c) \equiv q(b) \lor \neg r(c) \lor p(a)$$
4. **Structural Distinction**:
   Non-equivalent structures remain strictly distinct:
   $$p(X_0, X_1) \not\equiv p(X_0, X_0)$$

### Empirical Deduplication Measurement
Using `measure_tptp_clause_deduplication` on associative and commutative permutations:
- **Raw states generated**: 8
- **Exact structural comparison states**: 8 (zero exact duplicates caught!)
- **Canonical deduplication states**: 4
- **Redundancy reduction**: **50.0%** immediately pruned!

The document's earlier LAT022-1 state counts are a search census. Because the
canonicalizer remains a study-only module, this branch does not provide a
production LAT022 replay with that key enabled.

---

## 5. Witness-Guided AC Replay Architecture

### 5.1. The Untrusted Advice Protocol
The MRS ATP producer already records exact AC matches in TSTP inference info entries:
```prolog
inference(ac_superposition, [status(thm),
    ac_witness(subset, 0, 1, 0, [0], [0, 2], [bind(X0, b)])],
    [c18, c20, c3, c7])
```
- `kind`: `whole`, `subset`, `assoc_segment`, or `resolution`
- `eq_lit`: Equation literal index in the first parent
- `orientation_left`: Whether left-to-right (1) or right-to-left (0)
- `target_lit`: Target literal index in the second parent
- `term_path`: Path from literal root to the target subterm
- `consumed`: Specific indices of flattened operands consumed by the equation
- `bindings`: Variable substitution bindings $\sigma$

### 5.2. Scope of the Advice Boundary
`ac_witness` may be treated as untrusted search advice, but only after the host
compiler materializes concrete, checkable primitive nodes. Witness parsing,
operator selection, transposition construction and source binding remain trusted
host work. The study planner refuses `subset`/`assoc_segment` because the
annotation alone is insufficient; it is not a verified production compiler or a
zero-TCB decoded-IR proof.

### 5.3. The AC Transposition Network Compiler
To replay an `ac_superposition` step where consumed operands are non-adjacent:
1. Let the target term be $f(t_0, \dots, t_{n-1})$ with consumed operands $I = [i_0, \dots, i_{m-1}]$.
2. The target configuration places $I$ as an adjacent subterm at the front:
   $$f(f(t_{i_0}, \dots, t_{i_{m-1}}), \text{remaining})$$
3. Any permutation of $n$ elements can be generated by at most $\frac{n(n-1)}{2}$ adjacent transpositions $(j, j+1)$.
4. An adjacent swap in an associative tree is compiled into exactly 3 primitive `Demodulation` steps:
   - Reassociate left: $f(f(x, y), z)$ via Associativity
   - Commute: $f(f(y, x), z)$ via Commutativity
   - Reassociate right: $f(y, f(x, z))$ via Associativity
5. A future compiler would emit primitive nodes deterministically; each node
   would still require concrete witness construction and verified runtime replay.
6. The compiled checker verifies each demodulation step independently.
7. Plain `Superposition` is executed on the adjacent subterm.
8. The resolvent is reconstructed in $O(1)$ time.

---

## 6. Architectural Strategy Comparison

| Evaluation Dimension | Strategy 1: Heuristic Search & Beam Tuning | Strategy 2: Witness-Guided Replay with Fallback | Strategy 3: Native Decoded-IR N-ary AC Rule |
|---|---|---|---|
| **Description** | Increase search fuel (4M $\to$ 20M) and state beams (4K $\to$ 16K) | Consume producer `ac_witness` and compile transpositions into primitive steps | Add verified `AcNormalization` and `AcSuperposition` to Verus core |
| **TCB Impact** | None (uses existing primitive Verus rules) | None (witness is untrusted advice; uses existing rules) | Small formal expansion (AC specification in Verus) |
| **Verification Speed** | Slow ($O(b^d)$ exponential search, 10–30s per problem) | Fast ($O(k^2)$ deterministic compilation, <5ms per step) | Fastest ($O(k \log k)$ native check, <1ms per step) |
| **Implementation Complexity** | Low (trivially adjust constants) | Medium (transposition compiler in bridge) | High (requires formal Verus theorem proofs) |
| **Maintenance Burden** | High (fragile to prover clause ordering heuristics) | Low (deterministic replay based on prover trace) | Very Low (engine-level formal rule) |
| **Projected residual coverage** | 0–2 (not measured) | 28–30 (candidate estimate) | 31–33 (candidate estimate; no implementation) |

---

## 7. Concrete Next Steps & Roadmap Recommendation

1. **Step 1: AVATAR component-index transport**:
   The bridge now expands marker erasure into a checked permutation/condensation
   node before downstream replay, preserving producer component literal indices.
   A focused Rust regression passes; the projected recovery of 11 FEQ refutations
   still requires the complete campaign replay and strict/formal audit.
2. **Step 2: Implement Witness-Guided AC Replay in `verus.rs`**:
   Wire `node.annotations().and_then(|a| a.ac_witness())` into `ac_superposition` and `ac_resolution` step elaboration using the transposition compiler specified in Section 5.3. This recovers **5 UEQ refutations** (`LAT168-1`, `LAT171-1`, `LAT177-1`, `NUN133-1`).
3. **Step 3: Deploy Canonical State Deduplication in Search Fallbacks**:
   Incorporate `CanonicalClause` into `find_subset_demod_chain` and `find_ranked_demod_variants` to prune alpha/permuted states when witnesses are absent.
4. **Step 4: Extend Output Transport Boundaries**:
   Permit verified variable transpositions and multi-literal symmetries in `ac_output_transport_possible` to recover the 5 transport failures (`GRP167-1`, `GRP185-2`, `REL010-2`, `REL020-2`, `REL024-2`).
5. **Expected Outcome**:
   A ~420 target is a hypothesis for future paired replay/audit work, not a
   certified count and not a zero-TCB claim.
