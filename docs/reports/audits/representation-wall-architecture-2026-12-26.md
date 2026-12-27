# Representation Wall Architectural Specification & Resolution Design — 2026-12-26

> **Architectural study, not a verified Wire-v2 cutover.** This document records
> the design obligations for resolving the representation wall. The branch adds
> a host-only V2 encoder, a test-local V2 codec, an abstract N-ary Verus pilot,
> and diagnostics. The hash-pinned production checker still verifies only Wire
> v1. Runtime V2 selection fails closed; the 403→643 audit measures host request
> synthesis, not certified proofs.

---

## 1. Executive Summary

In the published Verus V27 formal shadow audit (`audit-v27.tsv`), **389 proofs**
are formally certified (`certified_dag_ir`) and **34 proofs** are correctly rejected
(`rejected_ir`). Out of the 887 strictly verified proofs (`VerifiedGood`), **464 proofs
remain at `unknown`**. 

A critical finding of the V23 representation-wall census (`docs/reports/audits/representation-wall-2026-12-23.md`)
was that **423 of these 464 unknown rows (91.2%)** are blocked directly at representation
and clausification gates:
- **199 rows**: `clausified premise has no clauses`
- **127 rows**: `unsupported interpreted, distinct-object, numeric or larger-arity term` (100% contain raw proof function arity > 2)
- **54 rows**: `unsupported definition form in Verus bridge`
- **34 rows**: `predicate arity ceiling` (predicate arity > 2)
- **6 rows**: `wire token ceiling` (wire-v1 words > 400,000)
- **3 rows**: `clause width ceiling` (literals > 64)

The bridge-only releases (V24–V27: definition-renaming transport, ranked recorded
demodulation, exact background AC ancestry, and recorded reflexive demodulation)
have successfully exhausted shape-clean gains on binary/unary problems. Achieving
substantial further formal coverage across the remaining 464 proofs requires
crossing the representation boundary.

### Key Conclusions of this Study
1. **Root-Cause Equivalence of the 199 Leaf Rows**: Diagnostic analysis confirms that
   **100% of the 199 "clausified premise has no clauses" rows are arity > 2 failures
   in disguise**. Problem-premise formulas with predicates or functions of arity > 2
   have all their clausified clauses dropped by `check_supported_literal`. When a
   proof leaf binds to such a premise, `input_indices` is empty, throwing
   `"clausified premise has no clauses"`. Thus, resolving N-ary representation
   simultaneously unblocks the 199 leaf rows, the 127 function-arity rows, and the
   34 predicate-arity rows (**360 rows combined, or 85.1% of all unknown proofs**).
2. **Formal Core Representation**: Among three evaluated designs (Option A: `Seq<Term>`
   variable arity; Option B: bounded tuple wrappers; Option C: first-order currying),
   **Option A (`Term::App(u64, Seq<Term>)`) is the only sound and scalable architecture**.
   Option B is combinatorially unworkable (competition arities reach 54 for predicates
   and 140 for functions), and Option C alters superposition calculus semantics.
3. **Host Wire-v2 Prototype**: A native N-ary host schema (magic version 2)
   is denser than an applicative encoding in the local token study. There is no
   verified V2 decoder, no V2 semantic theorem, and therefore no backwards- or
   forwards-compatible runtime dispatch yet.
4. **Phased Roadmap**: Phases 1–3 establish host diagnostics, a host serializer,
   and an abstract formal pilot. Production cutover remains a future phase. The
   old projection of ~750 certified proofs is not a measured outcome and has no
   assurance value until V2 decoding and the complete N-ary calculus are verified.

---

## 2. Detailed Diagnosis of the 199 "Clausified Premise Has No Clauses" Rows

### 2.1 The Execution Flow Trace in `crates/mrs-proof-kernel/src/verus.rs`

The error message `"clausified premise has no clauses"` originates at line 5985 of
`crates/mrs-proof-kernel/src/verus.rs` during proof DAG request synthesis:

```rust
// verus.rs:5950-5985
if !is_definition
    && parents.is_empty()
    && node_formula.is_fof()
    && node_formula.annotations().is_some_and(|a| a.file_source().is_some())
    && (node.role == FormulaRole::Conjecture
        || supported_clause(&mut symbols.clone(), node_formula, limits).is_err())
{
    let premise = verify_leaf(node, problem, source, &mut symbols, limits)
        .map_err(|v| v.to_string())?;
    let input_indices = input_indices
        .get(premise)
        .ok_or("missing clausified premise")?;
    let mut wire_indices = Vec::new();
    for &input_idx in input_indices {
        wire_indices.push(nodes.len());
        nodes.push(WireNode {
            clause: inputs[input_idx].clone(),
            parents: vec![],
            kind: Kind::IndexedInput(input_idx),
        });
    }
    ...
    let first = *wire_indices
        .first()
        .ok_or("clausified premise has no clauses")?;
    ...
}
```

The sequence of events leading to this error is:
1. **Problem Lowering & Clausification (`verus.rs:5650-5735`)**:
   For each problem formula $f$, the bridge lowers $f$ to `mrs_core::Formula` and calls
   the definitional clausifier `mrs_cnf::clausify(&formula, &mut symbols, &mut id_gen, f.name(), "axiom")`.
2. **Wire-v1 Filtering (`check_supported_literal`)**:
   The bridge iterates over every clause produced by clausification and filters each
   literal with `check_supported_literal(&lit)`. This function rejects any term or atom
   where `args.len() > 2`:
   ```rust
   // verus.rs:4961-4987
   fn check_supported_literal(literal: &Literal) -> Result<(), String> {
       fn term(t: &Term) -> Result<(), String> {
           match t {
               Term::Var(_) => Ok(()),
               Term::App(_, args) => {
                   if args.len() > 2 {
                       Err("larger-arity term in clausified clause in Verus bridge".into())
                   } else {
                       args.iter().try_for_each(term)
                   }
               }
           }
       }
       match &literal.atom {
           Atom::Pred(_, args) => {
               if args.len() > 2 {
                   Err("predicate arity ceiling in clausified clause in Verus bridge".into())
               } else {
                   args.iter().try_for_each(term)
               }
           }
           Atom::Eq(left, right) => { term(left)?; term(right) }
       }
   }
   ```
   If any literal in a clause has arity > 2, the clause is marked unsupported and
   silently discarded (`if !supported { continue; }`).
3. **Empty Index Entry**:
   When all clauses for formula $f$ contain an arity > 2 term or atom, `indices` is empty.
   The bridge pushes an empty vector: `input_indices.push(vec![])`.
4. **Strict Leaf Matching Succeeds**:
   In the proof traversal, a leaf formula cites formula $f$ via `file('path', name)`.
   The bridge invokes `verify_leaf(node, problem, source, &mut symbols, limits)` from
   `crates/mrs-proof-kernel/src/leaf_matching.rs`.
   Crucially, **the strict kernel supports arbitrary arity**; it validates that the proof
   leaf formula matches the problem formula under first-order equivalence and returns
   the valid premise index `premise`.
5. **Lookup Failure & Rejection**:
   The bridge queries `input_indices[premise]`, which is empty (`vec![]`).
   `wire_indices` receives zero entries.
   The line `*wire_indices.first().ok_or("clausified premise has no clauses")?` aborts
   with the error `"clausified premise has no clauses"`.

### 2.2 Elimination of Competing Hypotheses

We evaluated four alternative hypotheses across the 199 rows:
- **Hypothesis 1: Conjecture Negation Mismatches**: Refuted. There are 101 conjecture
  proofs in the cohort, and all 101 correctly negate the conjecture. The 199 rows occur
  primarily on axiom premise leaves (e.g. `COM125+1` leaves `c8` citing `T-Weak-FreeVar-abs-2`).
- **Hypothesis 2: Introduced Definition Labeling**: Refuted. Introduced definitions in
  the proof are recognized by `is_introduced_definition` and diverted to `verify_definition`
  at line 5935; they do not enter the `file_source` leaf branch.
- **Hypothesis 3: Include Resolution Failure**: Refuted. The strict kernel's `verify_leaf`
  runs first and resolves includes via `IncludedJob`; all 199 proofs successfully locate
  the premise in the included AST.
- **Hypothesis 4: Symbol Renaming Inconsistency**: Refuted. `leaf_formula_equiv` in the
  strict kernel successfully matches the symbol signatures.

### 2.3 Empirical Proof: Arity > 2 is 100% Ubiquitous

Cross-referencing the 199 target rows against `docs/results/representation-wall-20261223/census.tsv`
yields the following exact counts:

```
Total "clausified premise has no clauses" rows:  199
Matched in census:                              199 (100.0%)
Rows with proof max predicate arity > 2:        187 (94.0%)
Rows with proof max function arity > 2:         121 (60.8%)
Rows with proof pred OR func arity > 2:         199 (100.0%)
Rows with problem clauses skipped by arity:     199 (100.0%)
Rows with ALL problem clauses skipped by arity: 199 (100.0%)
```

In **every single one of the 199 rows**, problem-side clausification dropped 100% of the
premise clauses because of the wire-v1 arity <= 2 filter.

### 2.4 Why this Boundary Cannot be Bridged Without Core N-ary Support

It is impossible to resolve the 199 rows purely by modifying host adapter leaf matching:
1. If the host adapter did not skip arity > 2 clauses, it would push them into `inputs`.
2. As soon as the bridge attempts to serialize those clauses to wire v1 in `Wire::clause`
   (`verus.rs:305`), the encoder aborts:
   - `if args.len() > 2 { return Err("predicate arity ceiling".into()); }`
   - `if args.len() > 2 { return Err("function arity exceeds two".into()); }`
3. Even if the wire encoder were bypassed, the Verus compiled checker's binary decoder
   `wire_clause` (`first_order_core.rs:18980`) enforces `match tag { 0 => Pred0, 1 => Pred1, 2 => Pred2, 3 => Eq, _ => None }`. Any tag above 3 causes a decode failure.
4. Finally, the verified mathematical core `first_order_core.rs` has no constructors for
   `Pred3` or `App3`.

Therefore, **premise clausification transport and N-ary representation are inextricably
linked**: unblocking premise clausification requires N-ary term and atom representation in
the verified core.

---

## 3. N-ary Core Representation: Formal Design Options in Verus

We evaluated three architectural options for extending `formal/superposition-checker/first_order_core.rs`
beyond binary arity:

```
                      ┌──────────────────────────────────────┐
                      │ N-ary Core Architectural Options     │
                      └──────────────────┬───────────────────┘
                                         │
         ┌───────────────────────────────┼───────────────────────────────┐
         ▼                               ▼                               ▼
  ┌──────────────┐               ┌──────────────┐                ┌──────────────┐
  │   Option A   │               │   Option B   │                │   Option C   │
  │ Variable Seq │               │ Bounded Arity│                │  Curried /   │
  │  Seq<Term>   │               │  Constructors│                │  Applicative │
  └──────────────┘               └──────────────┘                └──────────────┘
```

### 3.1 Option A: Variable-Arity Sequence Representation (`Term::App(u64, Seq<Term>)`)

In Option A, `Term` and `Atom` are refactored to native variable-length sequences:

```rust
pub enum Term {
    Var(u64),
    App(u64, Seq<Term>), // Arity 0 represents constants
}

pub enum Atom {
    Pred(u64, Seq<Term>), // Arity 0 represents propositional atoms
    Eq(Term, Term),
}
```

#### Verus Proof Burden & Termination Metrics
- **Recursive Datatypes with `Seq`**: In Verus, a recursive enum containing `Seq<Self>`
  cannot use the simple `decreases term` annotation directly, because `term` does not
  structurally contain `args[i]`.
  Instead, termination requires an explicit structural measure:
  ```rust
  spec fn term_size(term: Term) -> nat
      decreases term
  {
      match term {
          Term::Var(_) => 1,
          Term::App(_, args) => 1 + seq_term_size(args, args.len()),
      }
  }
  spec fn seq_term_size(args: Seq<Term>, n: nat) -> nat
      decreases n
  {
      if n == 0 || n > args.len() { 0 }
      else { term_size(args[n - 1 as int]) + seq_term_size(args, (n - 1) as nat) }
  }
  ```
  Every recursive function (`apply`, `eval`, `replace_at_position`, `occurs_check`) must
  specify `decreases term_size(term)` and provide a small helper lemma proving that
  `i < args.len() ==> term_size(args[i]) < term_size(Term::App(f, args))`.
- **SMT Trigger Control**: Universal quantifiers over sequence elements
  (`forall|i: int| 0 <= i < args.len() ==> P(args[i])`) require trigger discipline.
  Triggering on `args[i]` can cause quantifier loops if sequences are concatenated.
  The proven mitigation (already used in `seq_equal` in `first_order_core.rs:35`) is to
  wrap sequence-wide property checks in dedicated `spec fn`s with opaque boundary lemmas.
- **Calculus Soundness**: 100% faithful to standard first-order superposition calculus.
  Subterms $t|_p$ are standard; unification between $f(s_1..s_k)$ and $g(t_1..t_m)$ fails
  immediately if $f \neq g$ or $k \neq m$.

### 3.2 Option B: Bounded Arity Extension (e.g. Adding `App3`..`AppN`)

In Option B, `Term` is extended with discrete constructors:
`Term::{Var, Const, App1, App2, App3, App4, ...}` and `Atom::{Pred0, Pred1, Pred2, Pred3, ...}`.

#### Feasibility & Scalability Analysis
- The representation-wall census established that competition problems reach:
  - Maximum predicate arity: **54** (`casc-30 epu PUZ037-2`).
  - Maximum function arity: **140** (`casc-30 ueq TOP052-1`).
- Adding fixed constructors up to arity 140 would require:
  - 140 `Term` enum variants.
  - 55 `Atom` enum variants.
  - $140\times$ expansion of every `match` statement in `eval`, `apply`, `replace_at_position`,
    and all 19 verified rule dispatchers.
- Even extending to a "modest" bound of arity 6 would only unblock 12 additional proofs,
  leaving the majority of the 127 + 34 arity proofs unsupported.
- **Verdict**: **Rejected**. Option B is unmaintainable and fails to resolve the hard tail.

### 3.3 Option C: First-Order Currying / Applicative Encoding

In Option C, terms of arity $> 2$ are encoded into binary terms via an application
operator `@` (App2) and constant symbols:
$f(x, y, z) \implies @(@(@(f, x), y), z)$.

#### Calculus Soundness and Extensionality Dilemma
- **Altered Superposition Semantics**: In standard first-order superposition, the
  rewritable subterms of $f(a, b, c)$ are $\{f(a, b, c), a, b, c\}$.
  Under currying, the subterms include the partial applications:
  $\{@(@(@(f, a), b), c), @(@(f, a), b), @(f, a), f, a, b, c\}$.
  Standard superposition does not allow rewriting partial applications without either
  explicit combinator axioms or non-extensional applicative superposition calculus
  rules (as in Zipperposition).
- **Proof Replay Failure**: The producer ATP (MRS) proved the theorem in standard FOL
  without applicative rules. If the bridge curries the terms, the replayed steps
  would fail to match the producer's exact resolvents, requiring non-trivial proof
  re-elaboration.
- **Token Inefficiency**: As proved in Section 4, currying an arity-140 function requires
  562 tokens per term application, compared to 283 tokens in native N-ary.
- **Verdict**: **Rejected**. Currying creates sound proof-translation barriers.

### 3.4 Comparative Architecture Matrix

| Dimension | Option A: Native `Seq<Term>` | Option B: Bounded Constructors | Option C: Curried Applicative |
|---|---|---|---|
| **Expressiveness** | Unbounded ($\mathbb{N}$) | Capped at fixed $k$ (e.g. 6) | Unbounded |
| **CASC Tail Coverage** | **100% of arities (up to 140)** | <10% of tail | 100% of arities |
| **Calculus Soundness** | Standard FOL Superposition | Standard FOL Superposition | Applicative / Non-standard |
| **Verus Proof Burden** | Medium (requires `term_size` metric) | Very High (code bloat $140\times$) | Low initially; High on replay |
| **SMT Trigger Stability**| Requires trigger discipline | Stable (finite match arms) | Stable |
| **Wire Token Density** | **Optimal ($3 + 2k$ tokens)** | Optimal | Poor ($4k + 2$ tokens; $2\times$ blowup) |
| **Recommendation** | **SELECTED ARCHITECTURE** | Rejected | Rejected |

---

## 4. Wire v2 Protocol Specification & Token Economics

### 4.1 Wire v2 Grammar Specification

Wire v2 introduces protocol version `2`, distinguished by the header token:
`[version = 2, command = 2, work_budget]`.

#### Term Serialization Grammar (Wire v2)
```text
term := 0 <var_id>                         (Variable: 2 tokens)
      | 1 <symbol_id> <arity> <term>*      (Application / Constant: 3 + sum(terms) tokens)
```
- Constants are encoded uniformly as arity `0`: `[1, symbol_id, 0]` (3 tokens).
- Unary functions: `[1, symbol_id, 1, <arg>]` (3 + arg tokens).
- Binary functions: `[1, symbol_id, 2, <left>, <right>]` (3 + left + right tokens).
- $k$-ary functions: `[1, symbol_id, k, <arg_1>, ..., <arg_k>]` ($3 + \sum \text{args}$ tokens).

#### Atom Serialization Grammar (Wire v2)
```text
atom := 0 <pred_id> <arity> <term>*        (Predicate: 3 + sum(terms) tokens)
      | 1 <term_left> <term_right>         (Equality: 1 + left + right tokens)
```
- Propositional atoms are encoded as predicate arity `0`: `[0, pred_id, 0]` (3 tokens).
- Unary predicates: `[0, pred_id, 1, <arg>]`.
- $k$-ary predicates: `[0, pred_id, k, <arg_1>, ..., <arg_k>]`.
- Equality atoms retain Tag `1` with two term subtrees.

### 4.2 Token Density & Economics

We benchmarked the exact token footprint across competition arities (verified by
`token_economics_demonstrates_nary_vs_curried_compaction` in `representation_wall_pilot.rs`):

| Arity ($k$) | Wire v1 (Binary) | Native Wire v2 ($3 + 2k$) | Curried Applicative ($4k + 2$) | Wire v2 Compaction Savings |
|---:|:---:|:---:|:---:|:---:|
| **3** | *Unsupported* | 9 tokens | 14 tokens | **1.56× more compact** |
| **4** | *Unsupported* | 11 tokens | 18 tokens | **1.64× more compact** |
| **10** | *Unsupported* | 23 tokens | 42 tokens | **1.83× more compact** |
| **54** | *Unsupported* | 111 tokens | 218 tokens | **1.96× more compact** |
| **140** | *Unsupported* | 283 tokens | 562 tokens | **1.99× more compact** |

For high-arity formulas, the host V2 encoding avoids the applicative token
expansion measured in this study. That does not change the checked V1
500,000-token ceiling.

### 4.3 Safe Resource Ceilings

The checked V1 tokenizer currently caps requests at **500,000 integer tokens**.
The host V1 encoder and `VerificationLimits` are therefore capped at the same
value; a larger configured host value is clamped, not sent to a decoder that will
reject it. Memory arithmetic alone is not sufficient reason to raise a verified
parser bound: the bound, its proof and mutation tests must change together.

The **1,000,000-token** and **512-binding** figures in this study belong only to
the unverified V2 host experiment. Term depth remains 64 and clause width remains
64 in the host prototype. Raising production bounds requires a new verified
Wire-v2 (or V1) decoder, re-verification, artifact pinning and formal/runtime
regression gates.

---

## 5. Formal Proof Obligation Analysis in `first_order_core.rs`

Migrating `first_order_core.rs` to Option A requires adapting approximately
**4,500 lines of proof code** across 6 key lemma clusters:

### 5.1 Lemma Adaptation Inventory

| Lemma Cluster | Affected Specifications / Proofs | Mathematical Invariant | Proof Strategy in Verus |
|---|---|---|---|
| **1. Term Measures** | `term_size`, `term_depth`, `seq_term_size` | Well-founded induction metric | Define `term_size` as sum of child sizes + 1; prove strictly positive and monotonic. |
| **2. Substitution** | `apply`, `lookup`, `apply_apply` | $(t\sigma)\theta = t(\sigma \circ \theta)$ | Induction on `term_size(t)`; inner lemma distributing substitution across `Seq<Term>`. |
| **3. Valuation & Evaluation** | `eval`, `eval_apply`, `interpretation_well_formed` | $\mathcal{I}_\nu(t\sigma) = \mathcal{I}_{\nu \circ \sigma}(t)$ | Distribute `eval` over `Seq<Term>` argument denotations `Seq<D>`. |
| **4. Subterm Positions** | `term_at_position`, `replace_at_position`, `position_replacement_preserves_evaluation` | $\mathcal{I}_\nu(s|_p) = \mathcal{I}_\nu(r) \implies \mathcal{I}_\nu(s[r]_p) = \mathcal{I}_\nu(s)$ | Position path becomes sequence of child indices `0..k-1`; induction on path length. |
| **5. Superposition Soundness** | `standardized_superposition_sound` | Soundness of $C\sigma \lor D\sigma[r\sigma]_p$ | Replays existing equality replacement theorem; relies directly on adapted Cluster 4. |
| **6. Resolution & Factoring** | `standardized_first_order_resolution_sound`, `clause_factoring_sound` | Entailment preservation of resolvents | Unification of atom argument sequences `Seq<Term>`; pairwise unifier application lemma. |

### 5.2 SMT Resource Management
- **SMT rlimit per query**: Currently pinned to `rlimit = 60` in `verify.sh` and
  `rlimit = 30` in `supported-rules.json`.
- By establishing standalone sequence helper lemmas (e.g. `eval_seq_congruence`), the SMT
  solver does not attempt to unroll sequence evaluation inside the main superposition
  theorems, keeping query times well below 10 seconds.

---

## 6. Four-Phase Phased Migration Roadmap

To ensure continuous CI green status and zero regressions across the existing
389 certified proofs, we define a non-breaking 4-phase rollout:

```
┌─────────────────────────────────────────────────────────────────────────┐
│ Phase 1: Bridge Diagnostic & Premise Alignment (Non-breaking)          │
│ • Align verify_leaf candidate extraction in verus.rs                   │
│ • Add diagnostic telemetry distinguishing genuine missing vs arity skips│
└────────────────────────────────────┬────────────────────────────────────┘
                                     │
┌────────────────────────────────────▼────────────────────────────────────┐
│ Phase 2: Host Wire-v2 Serializer Experiment                            │
│ • Implement and measure a host encoder                                  │
│ • Do not dispatch V2 to the V1-only runtime                              │
│ • Develop and verify a V2 decoder as an explicit future obligation      │
└────────────────────────────────────┬────────────────────────────────────┘
                                     │
┌────────────────────────────────────▼────────────────────────────────────┐
│ Phase 3: Core N-ary Representation (Pilot only)                        │
│ • Standalone linked-list replacement pilot is verified                  │
│ • Production migration and every active rule remain outstanding         │
│ • Decoder, proof replay and mutation checks remain mandatory             │
└────────────────────────────────────┬────────────────────────────────────┘
                                     │
┌────────────────────────────────────▼────────────────────────────────────┐
│ Phase 4: Verified Cutover & Campaign Re-audit (Not implemented)         │
│ • Verify V2 decoding plus the complete N-ary calculus                   │
│ • Pin and mutation-test the new runtime                                  │
│ • Only then run a certified campaign comparison                           │
└─────────────────────────────────────────────────────────────────────────┘
```

### Phase 1: Bridge Diagnostic & Premise Alignment (Implemented)
- **Objective**: Host-only preparation and diagnostic error enrichment.
- **Actions Implemented**:
  - Implemented `PremiseSkipReason` tracking in `crates/mrs-proof-kernel/src/verus.rs`:
    tracks maximum observed predicate/function arities on problem premises whose clauses
    were skipped by the wire-v1 arity filter.
  - Implemented `find_alternative_encodable_premise` to align candidate extraction across
    same-named duplicate problem premises (from includes) when one duplicate has arity $> 2$
    and another is encodable.
  - Enriched diagnostic error messages for FOF and clause-shaped leaves:
    reports formula name and exact arity ceilings (`max_pred_arity`, `max_func_arity`) while
    preserving the exact `"clausified premise has no clauses"` prefix for tooling compatibility.
  - Status: Fully implemented and verified with automated test cases in
    `crates/mrs-proof-kernel/tests/representation_wall_pilot.rs`.

### Phase 2: Host Wire-v2 Serializer Experiment (Implemented; not dispatchable)
- Implemented `WireVersion` and an N-ary host encoder for terms and predicates.
- `dag_request_v2` produces request bytes for census/testing only. The local
  V2 decoder in the Rust test file is also test code, not Verus source.
- Runtime dispatch rejects V2 with `Unknown`. The hash-pinned checker accepts
  only the verified V1 protocol, so the V2 word stream has no certificate or
  runtime meaning.

### Phase 3: Abstract N-ary Representation Pilot (Partially implemented)
- `nary_core_pilot.rs` is a standalone `--no-cheating` Verus model with a
  linked-list `TermList`, N-ary lookup/evaluation functions and a proved position
  replacement theorem. It is not the proposed recursive `Seq<Term>` Option A:
  the pilot deliberately uses a linked representation to simplify termination.
- The pilot does **not** migrate `first_order_core.rs`, prove a V2 wire decoder,
  prove substitution composition, verify unification or any inference rule, or
  provide production N-ary DAG replay. These remain Phase 3/4 obligations.

### Phase 4: Production Cutover & Re-Audit (Not implemented)
- `MRS_WIRE_VERSION=2` is intentionally fail-closed in the runtime because no
  verified V2 decoder exists.
- The corrected 2026-12-27 diagnostic
  (`docs/results/representation-v2-audit-20261226/`) processed all 892 rows in
  four deterministic 223-row shards. V1 host synthesis, clamped to the checked
  500,000-token boundary, succeeded on 403 rows; the unverified V2 host encoder
  succeeded on 643. There are 240 V2-only rows and zero V1-only rows. These are
  **host-encoder reachability** counts, not formal certifications, valid decoded
  IRs, or unblocked solves.
- The complete V2-only manifest categorizes 83 premise, 113 function-arity,
  22 predicate-arity and 22 other failures. Categories locate serialization
  opportunities only; they do not establish soundness or campaign score.

---

## 7. Pilot Implementation Summary

The companion diagnostic test suites and formal verification pilots are implemented in:
1. `crates/mrs-proof-kernel/tests/representation_wall_pilot.rs`:
   - Validates that arity $> 2$ causes the 199 empty-premise failures.
   - Exercises the host encoder and a test-local, unverified V2 decoder on extreme arities.
   - Validates Wire v2 token density compaction ($1.56\times$ to $1.99\times$ over currying).
   - Validates Phase 1 enriched diagnostic error reporting.
   - Validates Phase 1 duplicate same-named premise alignment.
   - Validates host-only `dag_request_v2` serialization and V1/V2 header selection.
2. `formal/superposition-checker/nary_core_pilot.rs`:
   - Standalone formal Verus proof module verified with `--no-cheating`.
   - Proves structural mutual recursion on `TermList` and `Term::App`.
   - Defines N-ary substitution/evaluation and proves the arbitrary-carrier
     position-replacement theorem; it does not prove those functions' composition
     properties or production replay/calculus integration.
   - Verified clean under `verify.sh` and `mrs-tools audit-verus-source`.
3. `crates/mrs-proover/examples/representation_v2_audit.rs`:
   - Campaign-wide host audit of V1/V2 request synthesis across 892 proof rows.
   - The corrected census reports **240 V2-only serializations** (403→643),
     with V1 clamped to its checked 500,000-token boundary. It is not a
     verified certification count or solved-problem count.

The pilot tests cover the host experiments; formal scope is limited to the
standalone theorem documented above.