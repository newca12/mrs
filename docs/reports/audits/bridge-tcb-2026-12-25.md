# Verus Proof-Bridge TCB Study #1 — 2026-12-25

> **Study and diagnostic audit only.** This report documents the trusted computing
> base (TCB) ledger, static AST census, and runtime request exposure across the
> 389 proofs certified by the Verus shadow bridge in the V27 release gate. It does
> not alter production verification behavior, does not implement new formal rules,
> and proposes one bounded, unimplemented first reduction slice.

---

## 1. Executive Summary

In the published Verus V27 release gate (`docs/results/verus-release-20261224-recorded-reflexive-demod/`),
the formal shadow bridge certified **389 proof refutations** as `certified_dag_ir`
out of the 892-proof December 11, 2026 campaign corpus. All 389 proofs are strictly
verified by the MRS kernel (`VerifiedGood`).

This study establishes a complete **trusted-step ledger** for the TPTP-to-Verus
proof bridge, quantifies the exact static and runtime exposure of each bridge
operation across all 389 certified proofs using the preserved campaign proof trees,
inspects producer annotation handling, ranks five TCB reduction candidates, and
proposes one bounded first slice without implementing it.

### Key Empirical Findings
- **Cohort Population**: Exactly 389 proofs across CASC-30 (145), CASC-J12 (130),
  and CASC-J13 (114), spanning UEQ (283), FEQ (61), FNE (40), EPU (4), and ICU (1).
- **Proof Volume**: 57,289 total proof formulas (54,220 CNF, 3,069 FOF, 0 other
  dialects, 0 type declarations) spanning 13,134,771 bytes of proof text and
  182,679,024 bytes of linked TPTP problem text.
- **Request Expansion Overhead**: The bridge synthesized and transmitted **84,401
  wire-v1 request nodes** to the Verus child checker (+27,112 intermediate nodes
  over the 57,289 proof formulas; a 47.3% expansion overhead), accounting for
  explicit equality symmetry (kind 15), literal permutations (kind 19), alpha-renaming
  permutations (kind 20), multi-step demodulation chains (kind 10), and background AC inputs.
- **Inference Composition**: Exactly 53,121 inference steps across 20 distinct rules;
  3,321 `file(...)` leaves; 847 `introduced(definition, ...)` formulas; and 0 ill-formed
  parent references (`parent_refs_illformed = 0`).
- **Demodulation Dominance**: Demodulation is by far the largest single heuristic
  bridge component, occurring in **319 of 389 proofs (82.0%)**, accounting for
  13,263 demodulation nodes and 22,037 total rewrite steps.
- **Equational Definitions**: Introduced definitions appear in **244 of 389 proofs
  (62.7%)**, accounting for 847 definition formulas precollected and topologically
  substituted by host bridge logic.
- **Background AC Reasoning**: AC superposition occurs in **124 of 389 proofs
  (31.9%)** (9,949 steps), and AC normalization occurs in **124 proofs** (5,533 steps).
  Crucially, **0 proofs carried producer `ac_witness` annotations**, meaning 100% of
  AC superposition and normalization steps relied on trusted host-side search.
- **AVATAR Replay**: AVATAR clause splitting occurs in **11 proofs (2.8%)**,
  accounting for 3,115 split clauses, 103 components, 58 branch refutations, and
  11 SAT refutations rolled up via host resolution saturation.

---

## 2. Verified Scope vs Trusted Boundaries (TCB Accounting)

MRS theorem proving and certification operate under a strict separation of
guarantees:

```
[TPTP Proof & Problem Bytes]
            │
            ▼ (Trusted Host Step TS-01: winnow parser)
   [TPTP Problem AST]
            │
            ▼ (Trusted Host Steps TS-03..TS-05: lowering & clausification)
   [mrs_core::Formula / Clauses]
            │
            ▼ (Trusted Host Steps TS-06..TS-21: leaf matching, definition precollection,
            │  demodulation trace interpretation, AC search, AVATAR marker erasure)
   [Synthesized Wire-v1 Request Nodes]
            │
            ▼ (Trusted Host Step TS-22: wire serializer & subprocess runner)
   [IPC Pipe: Wire Tokens]
═══════════════════════════════════════════════════════════════════════════
   [Verus Compiled Checker Subprocess (`--wire-v1`)]
            │
            ▼ (VERIFIED: wire_byte_tokenizer, wire_structural_decoder)
   [Decoded IR Proof DAG]
            │
            ▼ (VERIFIED THEOREM: certify_dag<D> / first_order_core.rs)
   [Mathematical Soundness Verdict: CertifiedIR]
```

### Verified Scope
The Verus mathematical theorem (`formal/superposition-checker/ASSURANCE.md`)
proves:
1. **Decoded-IR Semantic Soundness**: If the verified checker emits `CertifiedIR`,
   the decoded IR proof DAG represents a sound refutation of its decoded input
   clauses in first-order logic parameterized over an arbitrary nonempty semantic
   carrier domain `D` (`first_order_core.rs`).
2. **23 Registered Rules**: The manifest `supported-rules.json` registers 23 rules,
   including 19 active verified DAG dispatch rules, 1 verified replay soundness
   rule (`general-standardized-apart-superposition-semantics`), 2 retired machine-value
   prototypes, and 1 top-level DAG refutation specification (`proof-dag-refutation`).
3. **Verified Wire Tokenization**: The byte tokenizer and structural decoder are
   verified to correctly decode integer word sequences into AST data structures
   within bounded arithmetic limits (`wire_tokens_span_correspondence`).

### Trusted Scope (Out of Scope of the Formal Theorem)
The formal theorem explicitly does **not** cover:
1. **TPTP Syntax and Parsing**: Lexing and parsing of TPTP text into ASTs via
   `mrs-tptp` is unverified host Rust code.
2. **Formula Lowering and Clausification**: Transforming ASTs into `mrs_core`
   terms and clausifying problem premises or negated conjectures.
3. **Leaf Authentication**: Binding proof `file(...)` leaves to lowered problem
   clauses (`IndexedInput` tag 21).
4. **Equational Definition Substitution**: Precollecting introduced definitions and
   substituting them topologically before DAG emission.
5. **Heuristic Witness Discovery**: Discovering substitutions, variable freshenings,
   literal permutation orderings (kind 19), alpha-renaming swaps (kind 20),
   and equality orientations (kind 15).
6. **Demodulation Trace Interpretation & Search**: Parsing `demodulation_steps`
   and searching for multi-step rewrite chains.
7. **AVATAR Marker Erasure & SAT Roll-up**: Stripping branch markers in memory
   and synthesizing resolution saturation chains to discharge branch refutations.
8. **Host Process Runner & IPC**: Child process sandboxing, signal handling, and
   response parsing in `mrs-proof-kernel::verus`.

All shadow reports explicitly retain `production_certification = false`. Dual-check
certification relies on both the independent strict kernel and this shadow bridge.

---

## 3. Cohort Composition and Metadata Statistics

The 389 cohort proofs were extracted from `audit-v27.tsv` where `strict_verdict == "VerifiedGood"`
and `formal_status == "certified_dag_ir"`.

### Division and Edition Distribution

| Edition | Total | EPU | FEQ | FNE | ICU | UEQ |
|---|---:|---:|---:|---:|---:|---:|
| **CASC-30** | 145 | 4 | 22 | 18 | 1 | 100 |
| **CASC-J12** | 130 | 0 | 24 | 9 | 0 | 97 |
| **CASC-J13** | 114 | 0 | 15 | 13 | 0 | 86 |
| **Total** | **389** | **4** | **61** | **40** | **1** | **283** |

### Metadata Quantile Summary

Derived from `distributions.tsv` across all 389 cohort proofs:

| Dimension | Min | p25 | Median (p50) | p75 | p90 | Max | Mean | Sum |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **Checked Nodes** | 2 | 55 | 149 | 313 | 521 | 1,395 | 216.97 | 84,401 |
| **Elapsed Time (ms)** | 97 | 118 | 170 | 262 | 1,146 | 166,839 | 1,842.16 | 716,600 |
| **Proof Nodes** | 4 | 46 | 92 | 174 | 279 | 1,722 | 147.27 | 57,289 |
| **Proof Bytes** | 676 | 7,844 | 18,238 | 37,186 | 55,361 | 454,913 | 33,765.48 | 13,134,771 |
| **Problem Bytes** | 79 | 236 | 311 | 510 | 1,049 | 86,300,170 | 469,611.89 | 182,679,024 |
| **Demod Rewrites** | 0 | 10 | 29 | 81 | 150 | 526 | 56.65 | 22,037 |

### Extremal Proof Cases
- **Maximum Checked Nodes**: `casc-30 feq ALG049+1` (1,395 checked nodes, 894 proof formulas, 335,049 bytes, 785 ms).
- **Maximum Elapsed Time**: `casc-30 feq BIO005+1` (166,839 ms elapsed, 40 checked nodes, 49 proof formulas, 454,913 bytes).
- **Maximum Proof Formulas**: `casc-30 fne LCL403+2` (1,722 proof formulas, 122 checked nodes, 365,356 bytes, 1,545 ms).
- **Maximum Proof Bytes**: `casc-30 icu CSE007+1` (454,913 bytes, 40 checked nodes, 49 proof formulas, 165,892 ms).
- **Minimum Proof Size**: `casc-30 epu HWV089-1` (2 checked nodes, 4 proof formulas, 676 bytes, 401 ms).

---

## 4. Trusted-Step Ledger & Static Exposure Analysis

The trusted-step ledger (`trusted_step_ledger.tsv`) catalogs 22 distinct operations
performed by host bridge code before the Verus verified theorem takes effect.

| Step ID | Subsystem | Description | Cohort Exposure (Proofs) | Cohort Exposure (Steps) | Active Mitigation Guard |
|---|---|---|---:|---:|---|
| **TS-01** | `tptp_parser` | Parses raw TPTP text into `AnnotatedFormula` AST | 389 (100.0%) | 57,289 formulas | Grammar checks; malformed syntax fails closed |
| **TS-02** | `include_resolver` | Resolves `%include` problem directives | Varies | Varies | Canonical path cycle check, max depth 64 |
| **TS-03** | `formula_lowering` | Lowers AST terms/atoms to `mrs_core::Formula` | 389 (100.0%) | 57,289 formulas | Arity ceiling <=2; fail-closed on unsupported |
| **TS-04** | `conjecture_clausifier` | Negates and clausifies conjecture formulas | 101 (26.0%) | 101 conjectures | Strict leaf matching requires premise match |
| **TS-05** | `premise_input_mapper` | Indexes lowered problem clauses to `input_indices` | 389 (100.0%) | 3,321 leaves | Unencodable premises map to empty index set |
| **TS-06** | `leaf_matcher` | Matches `file(...)` leaves to problem premises | 389 (100.0%) | 3,321 leaves | Emits `IndexedInput(idx)`; strict formula check |
| **TS-07** | `alpha_permutation` | Discovers variable swaps & literal order | 389 (100.0%) | Intermediate | Emits verified kind-19 / kind-20 DAG nodes |
| **TS-08** | `equality_symmetry` | Discovers equality flip for symmetric step | 389 (100.0%) | Intermediate | Emits verified kind-15 `Symmetry` DAG node |
| **TS-09** | `definition_precollection`| Precollects equational defs & substitutes terms | 244 (62.7%) | 847 definitions | Strict `verify_definition`; max depth 512 |
| **TS-10** | `definition_renaming` | Unfolds FOF definitions; aliases candidate sets | 12 (3.1%) | 26 steps | Source candidate containment; root closure check |
| **TS-11** | `avatar_preflight` | Host `check_avatar_structure` validation | 11 (2.8%) | 3,115 split clauses | Strict kernel checks disjointness & SAT trace |
| **TS-12** | `avatar_marker_expansion`| Erases branch markers in host memory | 11 (2.8%) | 3,115 split clauses | Ordinary steps must replay as verified rules |
| **TS-13** | `avatar_sat_rollup` | Host resolution saturation over branch refutations | 11 (2.8%) | 11 SAT refutations | Emits explicit verified resolution chain |
| **TS-14** | `demodulation_trace` | Interprets `demodulation_steps` annotations | 319 (82.0%) | 13,263 nodes | Emits verified kind-10 `Demodulation` certificate |
| **TS-15** | `demodulation_fallback` | Goal-ranked best-first search fallback (beam 1) | Subset | Subset | 750k step / 4M total work bound; verified rule |
| **TS-16** | `reflexive_demodulation`| Emits no-op Demodulation for reflexive rewrite | 1 (0.3%) | 1 step (GRP179-3) | Emits checked Demodulation preserving parent |
| **TS-17** | `background_ac_enum` | Enumerates problem AC premises for AC steps | 124 (31.9%) | 9,949 steps | Global ancestry guard rejects disconnected input |
| **TS-18** | `ac_normalization` | Searches bounded rewrite chain for AC normalization | 124 (31.9%) | 5,533 steps | Materialized as checked kind-10 Demodulation |
| **TS-19** | `sup_res_discovery` | Discovers unifiers & paths for sup/res steps | 389 (100.0%) | 16,467 steps | Emits verified Certificate / ResolutionCertificate |
| **TS-20** | `condensation_transport`| Connects superposition resolvent to conclusion | 8 (2.1%) | 11 steps | Emits exact Superposition then Condensation |
| **TS-21** | `synthetic_pruning` | Prunes tracked synthetic def/AVATAR/AC nodes | 244 (62.7%) | Tracked set | Strictly restricted to tracked set; others fail |
| **TS-22** | `wire_encoder_runner` | Serializes wire words; sandboxes child process | 389 (100.0%) | 84,401 request nodes | Verified V1 ceiling (500k tokens, 256 MiB); JSON sidecar |

---

## 5. Producer Annotation Field Disposition

Every producer annotation parser method in `crates/mrs-tptp/src/proover.rs` was
evaluated against the 389 cohort proofs:

| Field / Method | Producer Syntax | Bridge Handling | Strict Kernel Handling | Malformed Behavior | Cohort Frequency |
|---|---|---|---|---|---:|
| `inference_rule` | `inference(Rule, _, [P])` | Dispatches certificate discovery | Dispatches rule verification | `None`; rejected or treated as leaf | 53,121 steps (389 proofs) |
| `parent_refs` | `[P1, P2, ...]` | Constructs DAG order in `build_dag` | Constructs edges & polarity | `None`; `build_dag` fails closed | 53,121 steps (389 proofs) |
| `parent_refs_well_formed`| Valid parent terms | Rejects proof if false (`verus.rs:5812`) | Rejects if false | Returns false; fails closed | 0 illformed in 389 proofs |
| `status` | `status(thm\|esa\|cth)` | Preserved during DAG normalization | Enforced against expected status | `None`; fails if status expected | 53,121 steps (389 proofs) |
| `file_source` | `file('path', name)` | Binds leaf to `IndexedInput` | Matches problem AST & source | `None`; cannot act as leaf | 3,321 leaves (389 proofs) |
| `demodulation_steps` | `demodulation_steps(...)`| Drives Demodulation certificate discovery | Drives exact rewrite replay | `None`; falls back to search | 13,263 nodes (319 proofs) |
| `ac_witness` | `ac_witness(...)` | Ignored (uses host AC search) | Translated to standardized frame | `None`; falls back to search | **0 steps (0 proofs)** |
| `introduced_definition`| `introduced(definition, ...)`| Precollected for term substitution | Checked for freshness/role | `None`; definition skipped | 847 nodes (244 proofs) |
| `avatar_split` | `avatar_split(...)` | Checked by `check_avatar_structure` | Validates variable disjointness | `None`; rejected as invalid split | 3,115 steps (11 proofs) |
| `avatar_component` | `avatar_component(...)`| Sets component clause | Checked against split parent | `None`; rejected as invalid component| 103 steps (11 proofs) |
| `avatar_branch` | `avatar_context(...)` | Tracks branch context in pedigree | Validates branch assumptions | `None`; rejected as invalid branch | 58 steps (11 proofs) |
| `avatar_sat` | `avatar_sat_refutation(...)`| Triggers AVATAR roll-up saturation | Validates SAT refutation trace | `None`; rejected without roll-up | 11 steps (11 proofs) |
| `sat_backed` | `sat_backed_refutation(...)`| Unsupported in bridge; fails closed | Validates FRAT/LRAT trace | `None`; rejected as unsupported | **0 steps (0 proofs)** |
| `new_symbols` | `new_symbols(kind, [...])`| Checked in definition matching | Tracked in Skolemization/defs | Empty list; fails if needed | **0 steps (0 proofs)** |
| `skolemize_info` | `skolemize(Var, sk(...))` | Ignored (replays inference rule) | Used by `checks/skolemize.rs` | `None`; falls back to structural | **0 steps (0 proofs)** |
| `declared_definition_symbol`| Head symbol in def | Head symbol for substitution | Checked for non-recursion | `None`; precollection skips | 847 nodes (244 proofs) |

### Key Parser Observation
- **Zero Illformed Citations**: All 53,121 inference parent citations in the certified
  cohort were well-formed; none bypassed the kernel via malformed terms.
- **Missing Explicit Witnesses**: Neither `ac_witness` nor explicit `skolemize(...)`
  or `new_symbols(...)` annotations were present in the certified cohort. Prover
  output relied on standard rule names (`ac_superposition`, `skolemisation`) and
  structural recomputation.

---

## 6. Runtime Coverage vs Request Metadata vs Static Census

It is critical to distinguish three layers of measurement across the cohort:

1. **Static AST Census**:
   - 57,289 proof formulas (54,220 CNF, 3,069 FOF).
   - 53,121 inference steps + 3,321 file leaves + 847 introduced definitions = 57,289.
2. **Adapter Request Metadata (`checked_nodes`)**:
   - 84,401 wire-v1 nodes transmitted to the Verus child process.
   - The +27,112 node expansion represents synthesized intermediate steps:
     - Verified equality symmetry steps (kind 15).
     - Verified literal permutations (kind 19) and alpha-renaming permutations (kind 20).
     - Intermediate demodulation rewrite chain nodes (kind 10).
     - Explicit background AC axioms (kind 21).
   - Note: In `verus.rs:8444`, `report.checked_nodes = nodes` is assigned from the
     adapter's synthesized request node count before child execution.
3. **Subprocess Runtime Execution**:
   - The compiled Verus binary runs with sandboxed resource limits (4 GiB memory,
     600 s CPU, 1 MiB file limit).
   - The binary verifies the DAG topologically and emits `MRS_VERUS 1 CertifiedIR\n`.
   - The compiled binary does not log individual per-rule dispatches to stdout.
     Therefore, exact runtime rule firings inside the verified checker are bounded
     between the lower bound of 57,289 proof formulas and the upper bound of
     84,401 wire request nodes.

---

## 7. Ranked TCB Reduction Candidates

Based on the static exposure and trusted-step ledger, we rank five candidates
for reducing the bridge TCB:

| Rank | ID | Candidate Name | Cohort Exposure | Complexity | TCB Reduction Impact |
|---|---|---|---:|---|---|
| **1** | **RC-01** | Proof-Carrying Demodulation Trace Materialization | 319 proofs (82.0%)<br>13,263 nodes (22,037 rewrites) | Medium | Eliminates host demodulation unifier search, direction guessing, and beam search fallback from trusted host code. |
| **2** | **RC-02** | Formalized Leaf Binding via Verified CNF Parser | 389 proofs (100.0%)<br>3,321 file leaves | High | Connects verified bounded CNF parser and signature checker directly to wire input, eliminating trusted host leaf matching. |
| **3** | **RC-03** | Explicit AVATAR SAT Resolution Tree Emission | 11 proofs (2.8%)<br>3,115 split clauses | Medium | Emits explicit resolution tree from CaDiCaL SAT trace, eliminating unverified host resolution saturation (`find_avatar_resolution_saturation`). |
| **4** | **RC-04** | Producer AC Superposition Witness Emission | 124 proofs (31.9%)<br>9,949 AC steps | Medium | Producer exports `ac_witness` annotations; eliminates host AC background axiom enumeration and heuristic BFS/ranked search. |
| **5** | **RC-05** | Direct AST-to-Wire Encoder | 389 proofs (100.0%)<br>57,289 formulas | Low | Translates directly from validated AST to wire format without intermediate `mrs_core` allocations, shrinking memory and code footprint. |

---

## 8. Proposed Bounded First Slice: Proof-Carrying Demodulation Trace Materialization

> **Status: `proposed_not_implemented`**. This slice is specified here for future
> implementation. No production code or Verus rules are modified in this study.

### Motivation
Demodulation is by far the largest heuristic consumer in the bridge:
- Present in **319 of 389 certified proofs (82.0%)**.
- Encompasses **13,263 demodulation nodes** and **22,037 individual rewrite steps**.
- Currently, producer `demodulation_steps` annotations provide only `rule(parent_idx, lit_idx, [term_path])`.
- The bridge must discover variable freshening, simultaneous substitution unifiers,
  and rewrite orientations, falling back to a 4,000,000-work-unit ranked beam search
  when exact matching fails.

### Scope & Specification
1. **Target**: `crates/mrs-proof-kernel/src/verus.rs` (demodulation certificate synthesis).
2. **Design**:
   - Provide an exact, deterministic certificate translator that consumes complete
     rewrite witnesses (parent clause, equality clause, exact variable substitutions,
     and direction) directly from producer output or an offline proof elaborator.
   - The translator populates `DemodulationCertificate` in $O(1)$ without calling
     `find_demod_chain`, `find_subset_demod_chain`, or `find_ranked_recorded_demod_chain`.
   - The emitted wire representation remains kind-10 `Demodulation`.
3. **Acceptance Criteria**:
   - All 13,263 demodulation steps in the 389 cohort proofs materialize with **0 search fuel consumed**.
   - 100% agreement with existing Verus `CertifiedDagIr` outcomes across all 389 proofs.
   - Zero regressions in the strict kernel test suite (376 unit tests) or formal bridge suite.
4. **Out of Scope / Non-Goals**:
   - Modifying the Verus verified `demodulation_sound` theorem or adding new wire tags.
   - Changing the strict kernel's `verify_demodulation` implementation.
   - Addressing AC superposition or AVATAR SAT roll-up in this slice.

---

## 9. Artifacts and Deterministic Reproduction

All study artifacts are maintained in `docs/results/bridge-tcb-20261225/`:

| Artifact | Description | Rows / Entries |
|---|---|---:|
| `cohort.tsv` | Exact 389-row V27 `certified_dag_ir` cohort | 389 |
| `census.tsv` | Per-proof AST, annotation, and rule features | 389 |
| `summary.tsv` | Validated aggregates across cohort, volume, annotations, and rules | 58 |
| `distributions.tsv` | Distribution quantiles and histogram buckets | 62 |
| `trusted_step_ledger.tsv` | Complete 22-step bridge TCB ledger | 22 |
| `producer_field_disposition.tsv`| Catalog of 16 producer annotation parser methods | 16 |
| `static_exposure.tsv` | Static exposure of trusted steps across cohort | 15 |
| `runtime_coverage.tsv` | Disambiguation of runtime vs request vs static layers | 14 |
| `reduction_candidates.tsv` | Ranked TCB reduction candidates | 5 |
| `first_slice.tsv` | Proposed bounded first slice specification | 11 |
| `regenerate.sh` | Deterministic POSIX shell / awk table regenerator | — |
| `census.log` | Execution log with hashes, roots, and timing | — |

### Deterministic Reproduction Command

```sh
# 1. Build release census tool
nix develop -c cargo build --release -p mrs-proover --example bridge_tcb_census

# 2. Run census across Dec-11 campaign proof trees
TPTP=/mnt/data/EDLA/TPTP-v10.0.0 target/release/examples/bridge_tcb_census \
  --cohort docs/results/bridge-tcb-20261225/cohort.tsv \
  --out docs/results/bridge-tcb-20261225 \
  --casc30-proofs /mnt/data/EDLA/campaign-casc-30-20261211/certification/proofs/mrs-starexec \
  --casc30-problems /mnt/data/EDLA/campaign-casc-30-20261211/certification/proofs/mrs-starexec \
  --casc-j12-proofs /mnt/data/EDLA/campaign-casc-j12-20261211/certification/proofs/mrs-starexec \
  --casc-j12-problems /mnt/data/EDLA/campaign-casc-j12-20261211/certification/proofs/mrs-starexec \
  --casc-j13-proofs /mnt/data/EDLA/campaign-casc-j13-20261211/certification/proofs/mrs-starexec \
  --casc-j13-problems /mnt/data/EDLA/campaign-casc-j13-20261211/certification/proofs/mrs-starexec

# 3. Validate invariants and regenerate derived summary/distribution tables
bash docs/results/bridge-tcb-20261225/regenerate.sh
```
