# LCL-202 Condensed Detachment Benchmark Campaign (2026-11-27)

> **Summary:** One exploratory evaluation of the weight-guided condensed detachment engine with
> generalized shape recognition and fast forward subsumption on the curated
> 202-problem LCL corpus (`lcl-202`). Across 202 problems (111 FNE, 91 FEQ) under
> official CASC wall clocks (240 s) and competition resource ceilings on 8 physical
> cores (`mtsdev01`), this run observed 90 raw refutations versus 88 in the baseline
> and 84 `VerifiedGood` versus 82 (0 `VerifiedBad`, 6 `Unknown`). The solve-set difference
> is an observation, not a causal or promotion result. It included two newly certified solves
> (`LCL381-1`, `LCL384-1`) and showed a **424× wall-time difference** on retained solve
> `LCL097-1` (116.78 s and 21.6 GB RAM in the baseline; 0.275 s and 30 MB RAM in the candidate run).

---

## 1. Experimental Setup and Artifact Provenance

The report compares three archived runs on the 202-problem LCL benchmark corpus
(`lcl-202`, consisting of 111 FNE and 91 FEQ problems). These are not randomized,
paired campaign arms:

1. **Baseline (`main` @ `8341856`)**:
   - Directory: `campaign-lcl-202-J1-01-20261126`
   - Host: `mtsdev01` (8 cores, Intel Xeon E5-2407 @ 2.20 GHz, 96,350 MB RAM)
   - Configuration: `MRS_HARDWARE=casc`, `MRS_WORKERS=8`, `jobs=1`, `use_casc_times=1` (240 s)
   - Condensed detachment: disabled (default)
2. **Old Prototype (`main` @ `8341856`)**:
   - Directory: `campaign-lcl-202-condensed-2000-J1-03-20261126`
   - Host: `mtsdev03` (8 cores, Intel Xeon E5-2407 @ 2.20 GHz, 95,969 MB RAM)
   - Configuration: `MRS_HARDWARE=casc`, `MRS_WORKERS=8`, `jobs=1`, `MRS_CONDENSED_DETACHMENT=1`, `MRS_CD_BUDGET_MS=2000`
3. **New Engine (`feat/condensed-detachment-search` @ `bef271d`)**:
   - Directory: `campaign-lcl-202-condensed-detachment-searc-J1-01-20261127`
   - Host: `mtsdev01` (8 cores, Intel Xeon E5-2407 @ 2.20 GHz, 96,350 MB RAM)
   - Configuration: `MRS_HARDWARE=casc`, `MRS_WORKERS=8`, `jobs=1`, automatic pre-pass activation on compact Horn inputs
   - Binary SHA-256: `68d23d3a521524f4987a30b48ba46e704054b195f5c8e51ed78c8be2c4f8c8b1`
   - `run_meta.json`: `git_dirty=true`

All three campaigns were post-hoc audited using `audit_casc_proofs` with `--checks strict`,
`--strict-time 240`, and four audit jobs. The first local replay accidentally used TPTP v9.3.1
problem-file copies; it has been superseded. The counts below are from reruns against a
materialized set of the exact 202 problem files from TPTP v10.0.0, with
`TPTP=/home/hack/TPTP-v10.0.0`.

All three `run_meta.json` files mark their producer trees dirty. The baseline and new-engine
runs used the same host, but were separate single runs; the old-prototype run used another
host. The candidate run also reported 81,897 MB effective memory against the 128-GiB CASC
allowance. Its v10 strict-audit identity binds the run CSV
(`9b6b38dfcf1db42c05ac51f6243c294f28d9f0d88d704b8f386ce18ed6a3961`) and the materialized
202-problem corpus (`0d41519cea6b2e9b0901b27b166b989d05433f8265271b2571c248c939287be5`). The
producer metadata points to `/mnt/sdf1/mrs/lcl-202/corpus`, which is unavailable here, and
does not record a digest for that copied problem tree. Thus the strict results below are
identity-bound to the archived outputs and the upstream TPTP v10 sources used for replay,
but byte identity with the producer's copied corpus is not established. Treat coverage and
timing differences as exploratory observations, not a controlled source effect or a CASC
score.

The exact-v10 rerun audit identities and CSVs from this analysis session are under
`/tmp/opencode/lcl-202/audit-{baseline,prototype,candidate}-v10/`; the `certification/`
directories originally stored inside the campaign directories are the superseded v9.3.1
replay. The audit identity records the TPTP path, but not a digest of the complete
`Axioms/` library tree.

---

## 2. Search and Verification Outcomes

### Comparative Summary Table

| Metric | Baseline (`main` @ `8341856`) | Old Prototype (`main` @ `8341856`) | New Engine (`bef271d`) | Delta (vs. Baseline) |
|---|:---:|:---:|:---:|:---:|
| **Raw Solves** | **88 / 202** (43.6%) | **88 / 202** (43.6%) | **90 / 202** (44.6%) | **+2** |
| — FEQ | 25 / 91 | 24 / 91 | 25 / 91 | ±0 |
| — FNE | 63 / 111 | 64 / 111 | **65 / 111** | **+2** |
| **Strict `VerifiedGood`** | **82 / 88** (93.2%) | **82 / 88** (93.2%) | **84 / 90** (93.3%) | **+2** |
| — FEQ Certified | 25 / 25 (100.0%) | 24 / 24 (100.0%) | 25 / 25 (100.0%) | ±0 |
| — FNE Certified | 57 / 63 (90.5%) | 58 / 64 (90.6%) | **59 / 65** (90.8%) | **+2** |
| **`VerifiedBad`** | **0** | **0** | **0** | **0** |
| **`Unknown`** | 6 | 6 | 6 | ±0 |
| **GaveUp** | 4 | 4 | 4 | ±0 |
| **Timeout** | 110 | 110 | 108 | −2 |

---

## 3. Detailed Audit Results by Division

### FEQ Division (91 Problems)
The 25 refutations in FEQ verify completely under strict kernel checking:
- **Generation:** 1 `Theorem` (`LCL491+1`), 24 `Unsatisfiable`, 4 `GaveUp`, 62 `Timeout`.
- **Strict Verification:** 25/25 **`VerifiedGood`** (100.0%), 0 `VerifiedBad`, 0 `Unknown`.

### FNE Division (111 Problems)
The 65 refutations in FNE show 59 strictly certified and 6 inconclusive:
- **Generation:** 13 `Theorem`, 52 `Unsatisfiable`, 0 `GaveUp`, 46 `Timeout`.
- **Strict Verification:** 59/65 **`VerifiedGood`** (90.8%), 0 `VerifiedBad`, 6 `Unknown`.
- **Unknown Breakdown:** The 6 `Unknown` rows are `LCL668+1.001`, `LCL674+1.010`,
  `LCL674+1.015`, `LCL686+1.010`, `LCL686+1.015`, and `LCL686+1.020`. The kernel reports
  that a cited CNF node's definition body could not be matched against the source. These
  are inconclusive proof replays, not `VerifiedBad` results.

---

## 4. Problem-Level Observations

### Observed Solve-Set Difference (Two Additional Names)

The two candidate-only names come from the intuitionistic and modal propositional deduction series:

1. **`LCL381-1` (FNE, Rating 0.00)**:
   - *Baseline:* `Timeout` at 236.2 s.
   - *New Engine:* `Unsatisfiable` in **1.715 s** via condensed detachment (`inferences=78633`, `facts=8808`).
   - *Strict Audit:* **`VerifiedGood`** (0.007 s audit time, 68 proof DAG nodes).
2. **`LCL384-1` (FNE, Rating 0.00)**:
   - *Baseline:* `Timeout` at 236.2 s.
   - *New Engine:* `Unsatisfiable` in **1.122 s** via condensed detachment (`inferences=58893`, `facts=6477`).
   - *Strict Audit:* **`VerifiedGood`** (0.006 s audit time, 44 proof DAG nodes).

### Observed Timing Difference on a Retained Solve

- **`LCL097-1` (FNE, Rating 0.00, Equivalential Calculus LG-4 from LG-2/LG-3)**:
  - *Baseline:* Took **116.784 s**, consumed **21,661 MB memory**, generated 392,440 clauses, and retained 72,149,352 terms before concluding.
    - *Candidate run:* Closed in **0.275 s**, consumed **30 MB memory**, deriving a minimal 17-node certified refutation DAG in 7,089 inferences.
    - *Observed difference:* **424× lower wall time** and 99.8% lower RSS in these two runs; this is not a controlled source-level speedup.

### Condensed-Detachment Pass Telemetry

The campaign recorded a condensed-detachment line on 187 compact-Horn rows: 182 matched a
recognized rule shape and 5 returned `no_fragment`. Of the 182 matches, **178 stopped at the
3-second deadline** and four returned a refutation: `LCL097-1`, `LCL381-1`, `LCL384-1`, and
`LCL416-1`. Only `LCL381-1` and `LCL384-1` were candidate-only solves; `LCL097-1` and
`LCL416-1` were already solved by the baseline portfolio. This is why the four pre-pass
refutations must not be reported as four new solves. The high deadline count also shows a
real cost: most recognized problems consume the full pre-pass allowance without a
pre-pass refutation.

---

## 5. Architectural Improvements in `condensed_detachment.rs`

The candidate implementation contains four algorithmic changes:

1. **Shape Generalization:**
   - In addition to standard `implies(X, Y)` and `equivalent(X, Y)`, the engine now parses Russell-Whitehead disjunctive implication $\text{or}(\text{not}(X), Y)$ and flipped operands.
   - Detects inclusion rules $\text{theorem}(X) \lor \neg \text{axiom}(X)$ to lift input axioms into theorem facts.
2. **Weight-Guided Given-Clause Search:**
   - Replaced level-by-level BFS with a dual priority-queue given-clause loop (`passive_weight` min-heap by symbol count + `passive_age` FIFO queue with an `AgeWeight(5)` 80/20 ratio).
   - Keeps search focused on small intermediate lemmas rather than expanding giant formulas.
3. **Symbol Indexing and Sorted Forward Subsumption:**
   - Active facts are partitioned by top-level connective, restricting major/minor premise pairing to compatible functors.
   - Unification pre-checks skip clause allocation on failed premise unifications.
   - Forward subsumption maintains weight-sorted symbol buckets, terminating checks immediately when active candidate weight exceeds the target term weight.
4. **Minimal Topological Proof DAG Extraction:**
   - A post-order depth-first traversal collects only the ancestors of the empty clause, producing compact, clean TSTP DAGs that verify rapidly in `mrs-proof-kernel`.

## 6. Interpretation and availability

The candidate build automatically enabled the pre-pass on compact Horn inputs for this
campaign. The result supports the algorithm's viability on this curated LCL corpus, but it
does not establish that enabling it globally helps other compact Horn problems or CASC
divisions. The production default therefore remains opt-in via
`MRS_CONDENSED_DETACHMENT=1`; unset or `0` leaves the pre-pass disabled. Reconsider a broader
default only after clean, paired measurements on the intended target corpus and hardware.
