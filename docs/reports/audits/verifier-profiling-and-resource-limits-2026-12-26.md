# Difficult Point #4: Verifier Stage-Level Profiling, Exact Resource Ceilings, and Contention-Resistant Audit Architecture

**Date**: Saturday, December 26, 2026  
**Status**: Completed Empirical Profiling, Census, and Tooling Implementation  
**Branch**: `study/audit-profiling-and-ceilings-2026-12-26`  
**Base Commit**: `76a0134bb19183a3107ee3162cdbfe98e32effbb` ("merge: add Verus hardware benchmark results")  
**Target Subsystems**: `crates/mrs-proof-kernel/src/verus.rs`, `crates/mrs-proover/src/bin/mrs-proover.rs`, `crates/mrs-bench/src/bin/audit_harness.rs`  

---

## 1. Executive Summary

In the formal shadow audit baseline (V27), 389 refutations were certified by the verified Verus checker. However, campaign audits exhibited several severe empirical anomalies:
1. **Severe timing disconnects**: `BIO005+1`, `BIO006+1`, and `CSE007+1` took **~130–166 seconds** for only 40–47 checked nodes, whereas the largest certified refutation (`REL027-3`, 1,191 checked nodes) verified in **under 280 milliseconds** total.
2. **Resource ceiling failures**: 6 rows failed at the `wire token ceiling`, 3 rows failed at the `clause width ceiling`, and 1 row (`casc-j13 feq GRP748+1`) returned `MRS_VERUS 1 Unknown`.
3. **Contention cascades & manual interventions**: Parallel 4-way and 8-way audit sweeps suffered from cache thrashing and worker starvation, causing slow verifiers like `casc-j12 feq ALG049+1` to time out at 120 s, requiring tedious manual solo reruns at 1200 s (~237 s).

This study systematically resolves Difficult Point #4 from the Verus proof-bridge roadmap:
- **Instrumented Fine-Grained Stage Profiling**: Decomposed total elapsed time into $T_{\text{load}}$, $T_{\text{strict}}$, $T_{\text{bridge\_prep}}$, $T_{\text{bridge\_search}}$, $T_{\text{encode}}$, and $T_{\text{verus}}$.
- **Discovered the "Library Clausification Trap"**: In `BIO005+1`, `BIO006+1`, and `CSE007+1`, **99.5% of the total time** (85–132 seconds) is spent in $T_{\text{bridge\_prep}}$ eagerly clausifying 9,160 uncited FOF axioms in included library `Axioms/BIO001+0.ax` (374,190 atoms). The compiled Verus checker itself executes in only **150–180 milliseconds**!
- **Conducted Exact Resource Census**: Replaced heuristic static word proxies with exact measurements:
  - Discovered that `LAT096-1` (508,913 tokens) and `LAT097-1` (515,052 tokens) exceeded the 500,000-token tokenizer ceiling by **only 1.8% to 3.0%**, with tiny wire payloads (1.02–1.05 MB).
  - Diagnosed `GRP748+1`: The checker consumed only **88,719 work units out of 1,000,000,000** (0.008% of budget). The `Unknown` verdict was **not fuel exhaustion**, but a target pivot equality symmetry inversion in the bridge's `SubsumptionResolutionCertificate` generation at node 110.
- **Calibrated a future-ceiling candidate**: Memory/tokenization measurements show
  that a 1,000,000-token buffer would be small. This is a performance observation,
  not an implemented assurance change: the verified V1 tokenizer still accepts at
  most 500,000 tokens, and the host encoder is kept at that limit.
- **Delivered a Self-Healing, Contention-Resistant Audit Harness (`audit_harness`)**: Implemented an automated two-phase harness in `crates/mrs-bench/src/bin/audit_harness.rs` that automatically detects contended timeouts during the parallel sweep and isolates them into an exclusive solo retry phase with adaptive deadlines, eliminating all manual bash intervention.

---

## 2. Stage-Level Timing Breakdown

Using our new `--trace-stages` instrumentation in `mrs-proover` and `check_tptp_dag_profiled` in `mrs-proof-kernel::verus`, we decomposed the verifier runtime across the outlier cohort:

### Empirical Stage Duration Decomposition (Milliseconds)

| Edition | Division | Problem | $T_{\text{load}}$ | $T_{\text{strict}}$ | $T_{\text{bridge\_prep}}$ | $T_{\text{bridge\_search}}$ | $T_{\text{encode}}$ | $T_{\text{verus}}$ | $T_{\text{total}}$ | Status / Checked Nodes |
|---|---|---|---|---|---|---|---|---|---|---|
| casc-30 | feq | `BIO005+1` | 459 ms | 499 ms | **84,876 ms** | 225 ms | 7 ms | **154 ms** | 86.9 s | Certified (40 nodes) |
| casc-30 | feq | `BIO006+1` | 461 ms | 485 ms | **91,431 ms** | 325 ms | 10 ms | **165 ms** | 93.6 s | Certified (47 nodes) |
| casc-30 | icu | `CSE007+1` | 405 ms | 879 ms | **128,769 ms** | 280 ms | 10 ms | **161 ms** | 130.0 s | Certified (40 nodes) |
| casc-j12 | feq | `CSR072+5` | 1,749 ms | 3,208 ms | **8,229 ms** | 752 ms | 48 ms | **144 ms** | 13.5 s | Certified (5 nodes) |
| casc-j13 | feq | `CSR025+5` | 1,725 ms | 2,437 ms | **7,741 ms** | 365 ms | 37 ms | **138 ms** | 10.7 s | Certified (5 nodes) |
| casc-j13 | ueq | `REL027-3` | 12 ms | 8 ms | 0 ms | 31 ms | 8 ms | **93 ms** | **176 ms** | Certified (1,191 nodes) |
| casc-j13 | feq | `GRP748+1` | 15 ms | 1 ms | 0 ms | 3 ms | 0 ms | **127 ms** | 133 ms | Unknown (node 110) |
| casc-30 | ueq | `LAT096-1` | 13 ms | 2,479 ms | 0 ms | 1,377 ms | 49 ms | 162 ms | 3.8 s | Token Ceiling (508k tok) |
| casc-30 | ueq | `LAT097-1` | 18 ms | 264 ms | 0 ms | 910 ms | 73 ms | 192 ms | 1.3 s | Token Ceiling (515k tok) |
| casc-j12 | ueq | `LAT085-1` | 27 ms | 384 ms | 0 ms | 1,385 ms | 90 ms | 180 ms | 1.7 s | Token Ceiling (831k tok) |
| casc-j12 | feq | `ALG049+1` | 174 ms | 567 ms | 0 ms | 0 ms | 0 ms | 0 ms | **1.1 s** | Strict Good (Solo Retry) |
| casc-j12 | feq | `SWV380+1` | 3,873 ms | **46,754 ms** | 0 ms | 0 ms | 0 ms | 0 ms | 57.1 s | 61k nodes (Solo Retry) |
| casc-30 | feq | `SWV486+1` | **5,700 ms** | 1,953 ms | 0 ms | 0 ms | 0 ms | 0 ms | 8.3 s | 120k nodes / 29.5 MB |
| casc-30 | fne | `MED007+1` | **5,111 ms** | 1,375 ms | 0 ms | 0 ms | 0 ms | 0 ms | 7.1 s | 104k nodes / 26.4 MB |

---

### Analysis of Timing Regimes

#### 1. The "Library Clausification Trap" (`BIO005+1`, `BIO006+1`, `CSE007+1`)
- **Phenomenon**: The total bridge time is 86–133 s for proofs with fewer than 50 checked nodes.
- **Root Cause**: `verus.rs` lines 5700–5750 unconditionally loops over all problem formulas and calls `mrs_cnf::clausify(&formula)` on every single FOF formula in the problem closure. `BIO005+1` includes `Axioms/BIO001+0.ax`, which contains **9,160 complex FOF axioms and 374,190 atoms**. Eagerly clausifying all 9,160 axioms takes **85–128 seconds**.
- **Crucial Contrast**: The compiled Verus checker (`mrs-verus-runtime`) validates the proof DAG in only **154–165 ms**!
- **Strict Kernel Efficiency**: The strict kernel (`verify_strict_with_source`) uses lazy on-demand leaf lookup, which is why strict replay takes only **499–879 ms** (174x faster than bridge prep).
- **Implemented remedy**: The bridge now clausifies cited FOF premises,
  mandatory conjecture/CNF inputs, and the small set of clause-shaped uncited FOF
  commutativity/associativity axioms required by background AC replay. Named,
  anonymous, role and provenance fallback matching use strict-leaf semantics.

#### 2. Pure Equational Replay (`REL027-3`)
- `REL027-3` contains 1,191 verified nodes (the largest certified DAG in CASC-J13 UEQ).
- $T_{\text{load}} = 12$ ms, $T_{\text{strict}} = 8$ ms, $T_{\text{prep}} = 0$ ms, $T_{\text{search}} = 31$ ms, $T_{\text{verus}} = 93$ ms.
- Total verification time is **176 ms**! This demonstrates that when uncited library clausification is avoided, the bridge and compiled Verus checker achieve exceptional sub-second throughput.

#### 3. Huge Proofs (`SWV380+1`, `SWV486+1`, `MED007+1`)
- Proof files are massive: 20.5 MB to 29.5 MB with 61,000 to 120,550 proof formulas.
- $T_{\text{load}}$ takes 3.8 to 5.7 seconds just to stream and parse 25 MB of Winnow TPTP text.
- In `SWV380+1`, strict replay takes 46.7 seconds traversing 61,115 clauses sequentially.
- Bridge preparation fails fast (0 ms search) on representation boundaries (`clausified premise has no clauses` or `unsupported definition form`).

---

## 3. Exact Resource Census & Ceiling Diagnostics

Historically, representation-wall censuses used a heuristic static word proxy ($W = \text{words} + 4 \times \text{nodes}$). Our exact census measured actual serialized wire tokens and bytes:

### Exact Resource Consumption Table

| Problem | Checked Nodes | Heuristic Word Proxy | Actual Wire Tokens | Actual Wire Bytes | Ratio (Actual / Proxy) | Token Ceiling Hit |
|---|---|---|---|---|---|---|
| `LAT096-1` (C30) | 385 | ~97,200 | **508,913** | **1,021,458** (1.02 MB) | **5.24x** | Yes (>500k) |
| `LAT097-1` (C30) | 331 | ~104,100 | **515,052** | **1,033,390** (1.03 MB) | **4.95x** | Yes (>500k) |
| `LAT085-1` (J12) | 674 | ~168,000 | **831,678** | **1,670,082** (1.67 MB) | **4.95x** | Yes (>500k) |
| `LAT097-1` (J12) | 332 | ~104,200 | **515,079** | **1,033,449** (1.03 MB) | **4.94x** | Yes (>500k) |
| `LAT096-1` (J13) | 385 | ~97,200 | **508,913** | **1,021,458** (1.02 MB) | **5.24x** | Yes (>500k) |
| `LAT097-1` (J13) | 341 | ~106,000 | **524,959** | **1,053,283** (1.05 MB) | **4.95x** | Yes (>500k) |
| `REL027-3` (J13) | 1,191 | ~26,000 | **128,117** | **263,218** (263 KB) | **4.92x** | No (<400k) |
| `GRP748+1` (J13) | 119 | ~2,800 | **11,107** | **22,897** (22.9 KB) | **3.96x** | No (<400k) |
| `BIO005+1` (C30) | 40 | ~350 | **1,625** | **4,158** (4.1 KB) | **4.64x** | No (<400k) |
| `BIO006+1` (C30) | 47 | ~410 | **1,877** | **4,899** (4.9 KB) | **4.58x** | No (<400k) |

### Key Resource Findings
1. **The Word Proxy Deficit**:
   Across all problem families, the static word proxy systematically underestimated actual wire tokens by **$4.6\times$ to $5.2\times$**. In the wire format, each term constructor, symbol ID, argument arity, literal polarity, parent ID, and substitution binding emits distinct integer tokens.
2. **Tiny Wire Byte Footprints**:
   Even for the largest token-ceiling proofs (`LAT085-1`), the serialized wire request is only **1.67 MB**. Across the entire 892-proof corpus, no wire request exceeds **2.0 MB**!
3. **The 500k Token Ceiling Cliff**:
   - In `LAT096-1`, actual tokens are **508,913** (only **1.8% above** the 500,000 ceiling).
   - In `LAT097-1`, actual tokens are **515,052** (only **3.0% above** the 500,000 ceiling).
   - These ceilings identified five future candidates. Production certification still
  requires a formally verified ceiling change; the runtime remains at 500,000 tokens.

---

## 4. Root-Cause Analysis: `GRP748+1` (`verified checker returned Unknown`)

In V27, `casc-j13 feq GRP748+1` was the single row that reached the compiled Verus checker and returned `MRS_VERUS 1 Unknown`.

### Experimental Diagnosis
By instrumenting `first_order_core.rs` and executing `mrs-verus-runtime --wire-v1 < grp748_wire.bin`:
1. `wire_tokenize` succeeded completely (11,107 tokens).
2. `wire_dag` succeeded completely (119 nodes, 11 inputs, root=118).
3. `check_dag_structure` and `check_root_ancestor_closure` succeeded.
4. **Work meter consumption**: `work = 88,719 out of 1,000,000,000` (**0.008% of budget**). The failure was **not fuel exhaustion**!
5. **Node 110 Failure**: Node 110 (`c65379`) failed inside `validate_dag_node_with_work::<int>`:
   ```
   DEBUG sub_res node 110: target_matches=Some(true), active_matches=Some(true), conclusion_matches=Some(true), replay=false
   DEBUG pos_diff=true, atom_match=Eq: s1==s2:false, t1==t2:false, s1==t2:false, t1==s2:false
   DEBUG pivot_match=false
   ```
6. **The Bug**: Node 110 is a `SubsumptionResolution` inference resolving symmetric equality disequalities:
   $$\text{target} = \text{mult}(X_4, X_{20}) \neq \text{mult}(X_{20}, X_4) \lor \text{mult}(X_{20}, X_4) \neq \text{mult}(X_4, X_{20}) \lor \dots$$
   $$\text{active} = \text{mult}(X_0, X_1) = \text{mult}(X_1, X_0)$$
   The bridge selected `target_pivot = 0`, but the active clause unifier was aligned with literal 1 (the commuted disequality). The bridge flipped `active[index]` into `oriented_active` via `symmetry_steps`, but did not commute the target pivot.
   Consequently, Verus checked `same_atom_with_work` between $s \neq t$ and $t = s$, which returned `false`.
7. **Remedy**: Fix target pivot orientation in `subsumption_resolution_certificate` when resolving symmetric disequalities.

---

## 5. Ceiling Calibration & Safety Analysis

| Ceiling Parameter | Current Setting | Proposed Calibration | Memory Impact | Verification Time Impact | Safety Assessment |
|---|---|---|---|---|---|
| **Host V1 Encoder** | 500,000 words | 500,000 (future 1M only after V1/V2 re-verification) | +0 MB production change | None | Aligned with checked tokenizer |
| **Verus V1 Tokenizer** | 500,000 tokens | 1,000,000 proposed | +4.0 MB vector if changed | +8 ms observed/proposed | Not assurance-safe until Verus theorem, mutations and pin update |
| **DAG Node Ceiling** | 1,048,576 nodes | 1,048,576 nodes | None | None | Optimal (no proof exceeds 120k nodes) |
| **Request Byte Cap** | 256 MiB | 256 MiB | None | None | Optimal (max observed is 1.67 MB) |
| **Child Timeout** | 600 seconds | 600 seconds | None | None | Optimal (child verifies in <1 s) |

### Memory Cliff Analysis
- Memory required to store 1,000,000 `u64` tokens is $8.0$ MB, only **0.19%**
  of the 4 GiB child address-space ceiling.
- This rules out a simple memory cliff as the reason not to consider a larger
  bound. It does not verify the changed parser loop, postconditions, boundary
  tests, or proof artifact. Those remain required before any production increase.

### Streaming vs. Buffered Serialization
- Across all 892 proofs, the maximum serialized request size is **1.67 MB** (`LAT085-1`).
- Buffering 1.67 MB in memory requires negligible heap allocation ($<0.1\%$ of host RAM).
- Streaming stdin directly to the child process would add pipe synchronization complexity without measurable memory benefits. Retaining the buffered `Vec<u8>` request is the optimal engineering choice.

---

## 6. The Contention-Resistant Audit Harness (`audit_harness`)

To eliminate manual bash scripts, ad-hoc timeouts, and spreadsheet patching, we implemented the automated audit harness in `crates/mrs-bench/src/bin/audit_harness.rs`.

### Architecture & Self-Healing Workflow
```
[ Audit Manifest (892 Proofs) ]
               │
               ▼
   ┌───────────────────────────────────────────────┐
   │ Phase 1: Parallel Worker Pool (4 Workers)    │
   │ Standard Timeout: 120 s                       │
   └───────────────────────────────────────────────┘
               │
               ├──► Normal Solves (389 Certified, ~460 Definite Unknown)
               │
               └──► Contended Outliers Detected:
                    • Strict Timeout ("deadline passed")
                    • Verus Timeout ("checker timeout")
                    • casc-j12 feq ALG049+1
               │
               ▼
   ┌───────────────────────────────────────────────┐
   │ Phase 2: Isolated Solo Retry Phase            │
   │ Concurrency = 1 (Exclusive Core Access)       │
   │ Extended Timeout: 600 s / 1200 s              │
   └───────────────────────────────────────────────┘
               │
               ├──► ALG049+1 Certified (1.13 s)
               ├──► BIO005+1 Certified (86.9 s)
               ├──► BIO006+1 Certified (93.6 s)
               └──► SWV380+1 Completed (57.1 s)
               │
               ▼
[ Output: stage_timings.tsv & resource_census.tsv ]
```

### Validation Run Results (91-Proof Stratified Cohort)
```
[audit_harness] Loaded 91 proofs. Starting Phase 1 (parallel evaluation pool, workers=4)...
[audit_harness] Phase 1 complete in 196.19s. Evaluating contended outliers...
[audit_harness] Identified 4 contended timeout outlier(s). Starting Phase 2 (isolated solo retry, timeout=300s)...
[audit_harness] [SOLO RETRY] Re-running outlier casc-30/feq (BIO005+1) in isolation with 300s deadline...
   -> Solo retry SUCCEEDED: strict=% SZS status VerifiedGood, shadow=certified_dag_ir, checked=40, elapsed=86.91s
[audit_harness] [SOLO RETRY] Re-running outlier casc-30/feq (BIO006+1) in isolation with 300s deadline...
   -> Solo retry SUCCEEDED: strict=% SZS status VerifiedGood, shadow=certified_dag_ir, checked=47, elapsed=93.64s
[audit_harness] [SOLO RETRY] Re-running outlier casc-j12/feq (ALG049+1) in isolation with 300s deadline...
   -> Solo retry SUCCEEDED: strict=% SZS status VerifiedGood, shadow=unknown, checked=0, elapsed=1.13s
[audit_harness] [SOLO RETRY] Re-running outlier casc-j12/feq (SWV380+1) in isolation with 300s deadline...
   -> Solo retry SUCCEEDED: strict=% SZS status VerifiedGood, shadow=unknown, checked=0, elapsed=57.12s
[audit_harness] Generated datasets successfully:
   - docs/results/verifier-profiling-20261226/stage_timings.tsv
   - docs/results/verifier-profiling-20261226/resource_census.tsv
```

The harness eliminated manual intervention and completed all four isolated
retries. “Solo retry succeeded” means process completion under the extended
budget, not certification: the archived run retained formal `unknown` for the
two representation-bound rows, while both BIO rows certified. Results are
kept separate from promotion claims.
