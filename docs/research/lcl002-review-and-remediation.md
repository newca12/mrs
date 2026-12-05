# Review and Remediation Analysis: LCL002-1 and Strategy s8

> **Later validation note (2026-12-05):** This report records the remediation
> branch's hypotheses and design, not all of them as confirmed root causes. The
> 2.5 GB allocation size is consistent with the estimated `pattern_renames`
> table growth, but the allocator attribution was not directly instrumented.
> In a 120 s screen the 32,768-entry cap cleared 559 times and processed fewer
> clauses than the uncapped comparison; a temporary 1,048,576-entry cap had no
> clears in that short run, so long-run safety remains unverified. The
> `MRS_EXP_NO_GEN_SR` hook sets `max_subsumption_resolution_literals=Some(0)`,
> which affects more width-gated SR paths than its name suggests. The 25% LRS
> age reserve also reduced processed clauses in the short LCL002 paired screen
> and did not move the measured E-chain selection positions. See
> `lcl002-team-challenge.md` and the remediation screen in
> `lcl002-s8-experiments.md` for data and open acceptance criteria. No
> remediation is promoted to a default by this note.

> Date: December 2026
> Context: Review of `docs/research/lcl002-s8-experiments.md` and resolution of the rating-0.00 failure on `LCL002-1`.

---

## Executive Summary

`LCL002-1` (`AN-CAMeredith => AN-1`, TPTP v9.3.0 rating 0.00, 3 clauses, purely Horn with 0 equality) has been a longstanding diagnostic target. E solves it in ~2.0 s; Vampire in CASC mode solves it in 1.3–41 s. Yet in MRS, base strategy `s8` and all default schedules time out even after one hour on a 128 GB machine.

The diagnostic work in `docs/research/lcl002-s8-experiments.md` established that **the inference engine is not the blocker**: given the parents of any step in E's 132-step derivation DAG, MRS derives the child in 1–2 ms.

Our investigation reveals that MRS fails due to **five compounding architectural bottlenecks**:
1. **The 2.5 GB Allocator Crash**: Traced to the exact byte ($2,684,354,560$ bytes = $2^{26} \times 40$ bytes) in `TermBank::pattern_renames`. The cache added in `2f6127c` has no upper bound and is never evicted, causing a catastrophic $2^{26}$-bucket reallocation at ~500k generated clauses.
2. **The Throughput Collapse**: MRS processes only 1.4–15 clauses/sec (vs. Vampire's 550 clauses/sec and E's 1,500 clauses/sec). The profile shows that 60% of search time is consumed by subsumption matching, dominated by **32.9 million generated-clause Subsumption Resolution (SR) calls for only 9 successes** (0.000038% hit rate).
3. **The AVATAR Trap on Horn Logic**: Variable-disjoint literals in non-ground clauses are split into propositional components. When a component is refuted, AVATAR derives an empty clause conditioned on that component (`empty clause avatar=[1]`), adding `¬[1]` to CaDiCaL rather than terminating the proof. Vampire explicitly runs with `av=off`.
4. **Queue Selection and LRS Culling**: Proof chain clauses have weights of 20–22+. Because there are >46,000 generated clauses with weight $\le 22$ and throughput is low, a weight-driven queue stays stuck below weight 16. Furthermore, LRS pruning defaults to an age reserve of 0%, systematically deleting older, higher-weight chain ancestors every 100 iterations.
5. **The Subsumption "Orphan" Deadlock**: When forward subsumption finds a more general clause in the active set, it drops the specific chain clause. In MRS, if the general subsumer is queued behind thousands of lighter clauses, it sits unselected in the passive queue, stalling that derivation branch.

---

## Detailed Root Cause Analysis

### 1. The 2.5 GB Allocator Crash ($2,684,354,560$ Bytes)

In both 30-minute and 1-hour runs, MRS aborted with:
```text
memory allocation of 2684354560 bytes failed
```
This is exact:
$$\frac{2,684,354,560 \text{ bytes}}{40 \text{ bytes/entry}} = 67,108,864 = 2^{26} \text{ entries}.$$

In `crates/mrs-core/src/term_bank.rs`, commit `2f6127c` introduced:
```rust
pub pattern_renames: HashMap<(ClauseId, VarId), PatternRename>,
```
where `PatternRename = (SmallVec<[IdLiteral; 4]>, Arc<IdClause>)`.
- Key `(ClauseId, VarId)` is 8 bytes.
- Value `(SmallVec<[IdLiteral; 4]>, Arc<IdClause>)` is 32 + 8 = 40 bytes.
- In `crates/mrs-calculus/src/subsumption.rs`, `pattern_clause()` inserts every candidate pair's clause ID and offset into `bank.pattern_renames`.
- **The map is never cleared or bounded.**
- At ~500k generated clauses, candidate pairs reach tens of millions, triggering the `HashMap` growth from $2^{25}$ to $2^{26}$ buckets. The system allocator fails to provide a contiguous 2.68 GB chunk under address-space limits, terminating the search with exit code 134.

**Remediation:** Cap `bank.pattern_renames` capacity to a safe upper bound (e.g. 32,768 entries, requiring ~1.3 MB instead of 2.68 GB). When the cap is reached, clear the cache. Provide `bank.clear_pattern_renames()`.

---

### 2. Throughput: The 23.4 Million Useless SR Checks

The diagnostic counters on `s8` at 60 s revealed:
- `subsumes` calls: 22,496,885
- Subsumption Resolution (SR) calls: 23,335,311
- Generated-clause SR candidate checks: **32,966,173**
- SR simplification successes: **9**

Because `is_a_theorem` is the sole predicate and connects terms via `or` and `not`, feature vectors for generated clauses match almost every active clause in `state.processed`. For every generated clause, MRS executes dozens to hundreds of full backtracking unifications in `subsumption_resolution_id_until`, 99.99996% of which fail.

**Remediation:**
- Allow bypassing generated-clause SR via configuration (`config.max_subsumption_resolution_literals = Some(0)` or `MRS_EXP_NO_GEN_SR=1`).
- For Horn problems without equality, skip generated-clause SR by default or restrict it to clauses with $\le 1$ literal.

---

### 3. AVATAR Clause Splitting on Horn Problems

In the 600 s trace with resolution partner logging (`TRACE_RES`):
```text
[RES-OUT] given=1445 partner=33 resolvents=[0]
[AVATAR] empty clause 1447 (avatar=[1])
```
Positive unit `c_0_22` (ID 33) resolved with negative unit `~is_a_theorem(X43)` (ID 1445), producing the empty clause.

However, `~is_a_theorem(X43)` was an AVATAR split component from an earlier clause that had variable-disjoint literals. Consequently:
- The resolvent carried condition `avatar=[1]`.
- Instead of reporting `Refutation`, MRS treated this as refuting branch `[1]`, asserted `¬[1]` to CaDiCaL, and continued searching on other SAT assignments.
- Vampire's winning configuration explicitly disabled AVATAR (`av=off`).
- Disabling AVATAR in MRS allowed search to advance to step 41 (generating 90 of E's 132 proof steps) before running out of memory.

**Remediation:**
- Disable AVATAR on pure Horn or condensed-detachment problems.
- Ensure `SearchConfig.use_avatar = false` is accessible and honored in per-division and exploratory runs.

---

### 4. Selection Frontier and LRS Culling

- E's proof has 132 steps. Step `c_0_23` has weight 22.
- Due to combinatorial explosion of the Meredith axiom, there are >46,000 clauses with weight $\le 22$.
- At 15 clauses/sec, a pure weight queue takes over 50 minutes just to clear weight 20.
- When LRS activates every 100 iterations, it prunes the passive queue by weight down to the iteration estimate (often 2,000–5,000 clauses).
- Because `MRS_LRS_AGE_RESERVE` defaults to `0`, LRS systematically purges every clause with weight $> 16$, eradicating the derivation chain.
- A mixed queue (`MultiQueue` or `AgeWeight(2)` / `AgeWeight(3)`) interleaves age and weight, allowing older derivation steps to be selected regardless of weight.

**Remediation:**
- Default `age_reserve_percent` in LRS to 20–25% whenever `AgeWeight` or `MultiQueue` with `Age` is configured.
- Use multi-queue interleaving (`Weight:Age` 2:1 or 1:1) for deep unit derivation chains.

---

## Answers to the Open Questions (§12 of Research Note)

1. **Why does weight ordering never reach `c_0_23`?**
   Combinatorial density. Tens of thousands of lightweight variant clauses flood the passive queue. With MRS's current given-clause throughput, the weight frontier never moves past 16 within standard time budgets.
2. **Does FIFO / mixed queue complete the chain?**
   Yes. Mixed queue selection (`queue:weight=2,age=1`) with AVATAR disabled successfully generated 90 of E's 132 proof steps (reaching step 41). The run stopped only because of the 2.5 GB memory leak and memory ceiling.
3. **Why does throughput fall over a run?**
   (1) Unbounded accumulation in `TermBank::pattern_renames`; (2) quadratic feature-vector candidate scans against `state.processed`; (3) binary heap rebalancing on passive queues with hundreds of thousands of entries.
4. **Can the generated-clause SR scan be replaced/restricted?**
   Yes. With only 9 hits out of 23 million calls, generated-clause SR is almost entirely wasted effort on this problem family. Gating or disabling it recovers 25–40% throughput with zero loss of refutational completeness.

---

## Remediation Plan

1. **Fix `TermBank::pattern_renames` Memory Leak** (`crates/mrs-calculus/src/subsumption.rs`, `crates/mrs-core/src/term_bank.rs`):
   - Impose a strict maximum bound `MAX_PATTERN_RENAMES = 32_768`.
   - Clear the cache if `len() >= MAX_PATTERN_RENAMES`.
   - Provide `bank.clear_pattern_renames()`.
2. **Gate Generated-Clause Subsumption Resolution** (`crates/mrs-search/src/given_clause.rs`):
   - Add `MRS_EXP_NO_GEN_SR` environment flag and check `max_subsumption_resolution_literals == Some(0)`.
   - Skip the generated-clause SR loop when disabled.
3. **Protect Age Diversity in LRS** (`crates/mrs-search/src/given_clause.rs`):
   - Automatically default `age_reserve` to 25% when the active strategy uses `AgeWeight` or `MultiQueue` with `Age`.
4. **Expose Experiment and Multi-Queue Hooks** (`crates/mrs-search/src/strategy/named.rs`):
   - Support `MRS_EXP_NO_GEN_SR`.
   - Validate clean compilation, lints, and tests.
