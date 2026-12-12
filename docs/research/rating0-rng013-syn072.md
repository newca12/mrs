# Rating-0 studies: RNG013-6 and SYN072-1

> **Status:** Diagnostic research note, December 2026.
> **Branch:** `research/rating0-rng013-syn072` (from `main` @ `6581a111`, which
> includes the COL003-2 ground-closure work)
> **Targets:** `RNG013-6` (alternative rings, rating 0.00) and `SYN072-1`
> (Pelletier 49, rating 0.00) — the two representatives proposed alongside
> COL003-2 in `rating-zero-misses.md` follow-ups.

---

## 1. SYN072-1: EPR grounding discards its own ground instances

### Problem

```tptp
cnf(clause_1,axiom, ( X = c | X = d )).
cnf(clause_2,axiom, big_p(a)).
cnf(clause_3,axiom, big_p(b)).
cnf(clause_4,axiom, a != b).
cnf(prove_this,negated_conjecture, ~big_p(e)).
```

`∀X. X=c ∨ X=d` says the domain has exactly the two elements `c,d`.  With
`P(a)`, `P(b)`, `a≠b`, every element satisfies `P`, in particular `e`.
Vampire refutes in 0.001 s; E's proof is 17 superposition steps.

### What MRS did (before this branch)

Timeout on every strategy, including AVATAR-free ones, with a pathological
throughput collapse: **~28 processed clauses in 3 s solo** (~130 generated/s
against a processed set of 27 clauses over a 27-term bank).  Telemetry:

```text
epr_attempted=true epr_route=epr_equality epr_domain=5 epr_est=9
epr_full_grounding=true epr_generated=4 epr_vars=13 epr_clauses=8
epr_rounds=5 epr_falsifying=0 epr_result=fallback epr_fallback=grounding_exhausted
instgen_fallback=unsupported_epr_profile
```

Two independent failures compound:

1. **The EPR pre-pass cannot refute it, by design.**  Whole-set grounding is
   taken (8 ground clauses over a 5-element domain — complete Herbrand
   expansion), but the SAT abstraction treats ground equality atoms as
   uninterpreted propositions (`epr_ground.rs` module docs: "does *not* do
   equality reasoning").  Propositionally the ground set *is* satisfiable
   (assign `a=c`, `b=d`, `e=d`, `P(e)=false`, `a=b=false` independently);
   only congruence/transitivity reasoning refutes it.  The ladder then
   exhausts and the pre-pass returns `fallback`, **discarding the ground
   instance set** and handing the original clauses to the portfolio.
2. **The portfolio then throughput-collapses** on wide equality clauses:
   trace-stage timing shows the condense stage alone taking 50–96 ms on
   individual clauses at iteration ~45, and `perf` attributes ~50% of CPU to
   `clock_gettime` from per-node deadline checks inside the matching
   backtracking of the simplification stages.  Disabling condensation
   (`MRS_NO_CONDENSE=1`, diagnostic added on this branch) barely helps
   (144 vs 132 processed in 10 s), so the cost is distributed across
   subsumption/SR/demodulation matching generally, not condense alone.

### The fix (this branch)

At the `grounding_exhausted` exit, when whole-set grounding was taken, run
the existing `ground_refutation_fallback` (given-clause search over the
ground instances only, inputs as provenance) instead of returning fallback.
This is exactly what the diagnostic `MRS_EPR_PROBE=1` path already did
when forced.  It is sound in both directions: instances are instances of
the inputs, and only an actual refutation is taken — satisfiable problems
still fall through (the fallback returns `None`; no model claim is made).

```text
$ mrs --time 10 SYN072-1.p     # before: Timeout (10 s, ~130 processed)
% SZS status Unsatisfiable for SYN072-1
% Time elapsed: 0.002 s
$ mrs-proover --strict --no-atp SYN072-1.p   # proof file
% SZS status VerifiedGood
```

A manually grounded instance file also refutes in 0.006 s through the
ordinary portfolio, confirming the diagnosis.  One existing test
(`epr_model_path_uses_real_equality_semantics`, fixture `P(a), ~P(b), a=b`)
encoded the old limitation; it now expects the (correct) refutation.

### Relevance beyond SYN072-1

The `epr_equality` profile is not a corner case: the `epr_ground` module
docs record it on 43 of 100 CASC-30 EPU problems.  Any such problem whose
refutation needs equality reasoning over a *small* complete grounding now
gets it from the ground loop instead of a portfolio stall.  Larger
groundings still fall back as before (byte/instance caps unchanged).

### Remaining SYN issue (not fixed here)

The portfolio throughput collapse on wide equality clauses (matching
backtracking × per-node clock checks) is untouched.  It matters whenever
the EPR route falls back for other reasons.  Likely directions: step-budget
the literal-matching backtracking in subsumption/SR/condense verification
(the way `certified_sat`/`epr_ground` already sample deadlines every
64–1024 nodes), and reconsider the condense width bound for
equality-heavy clauses.  `MRS_NO_CONDENSE=1` is kept as a diagnostic.

---

## 2. RNG013-6: distributed AC normalization erases the proof path

### Problem

Alternative-ring axioms (`Axioms/RNG003-0.ax`, 15 unit equations:
additive identity/inverse, commutativity/associativity of `add`,
distributivity, alternative laws, plus `associator`/`commutator`
definitions) plus the ground goal

```text
multiply(additive_inverse(a), b) != additive_inverse(multiply(a, b))
```

i.e. `-(a·b) = (-a)·b`.  Rating 0.00; E/Twee/Z3/Waldmeister solve in
0.07–0.5 s; cvc5 needs 15.3 s.

### What the successful proofs do

All fast proofs derive two *schematic* lemmas (E's `c_0_24`, `c_0_29`):

```text
additive_inverse(multiply(X,Y)) = multiply(X, additive_inverse(Y))
multiply(additive_inverse(X),Y) = multiply(X, additive_inverse(Y))
```

each by a short rewriting chain over associativity/commutativity/
distributivity/inverse/zero/identity (E: superposition of axioms plus `rw`
interreduction; Twee: substitution/symmetry/transitivity/congruence steps).
Instantiated at `(a,b)` they rewrite both goal sides to `a·(-b)`.

### Initial hypothesis (incorrect)

The original run did look like a guidance/completion problem: every solo
strategy timed out at 10 s, and s5 timed out at 60 s (1,177 processed, 228k
generated, 222k LRS-discarded).  The successful provers do derive
schematic lemmas, and both ground closure and an experimental KB-lite
closure failed to reach them.  That evidence was real but not causal.
The minimal cancellation fixture below disproved the completion hypothesis:
MRS derives the first needed lemma in milliseconds **unless** the `add`
commutativity axiom activates AC normalization.  The proof path was being
erased before search, not merely starved by selection.

### 2.1 Root cause: distributed AC normalization erases the proof path

The expensive lemma-closure work was unnecessary.  The decisive reduction is
much smaller and explains why a 0.00-rated problem defeated the main engine.

A 4-clause fixture containing only associativity, additive inverse and left
identity proves the exact missing cancellation lemma in **3 ms**:

```tptp
add(X, add(Y,Z)) = add(add(X,Y),Z)
add(X, additive_inverse(X)) = additive_identity
add(additive_identity,X) = X
add(a,add(additive_inverse(a),b)) != b
```

Adding one `commutativity_for_addition` axiom, which makes `add` detectable as
AC, changes that 3 ms refutation into a timeout.  On the full RNG013-6 input,
`MRS_NO_AC_NORMALIZE=1` refutes in **0.020–0.025 s** and strictly verifies
`VerifiedGood`; the default AC-normalized run times out past 240 s.

The mechanism is concrete: `ac_normalize_for_search` rewrites associativity
and other `add` terms to canonical AC form.  That is valid for a *closed AC
normalizer*, but here the `add` operator also occurs in distributivity
(`multiply(X,add(Y,Z)) = add(multiply(X,Y),multiply(X,Z))`).  Canonicalizing
the `add` terms removes the syntactic positions at which distributivity,
inverse and identity superposition derive the cancellation chain:

```text
add(A, add(-A, B)) = B
add(mul(A,B), mul(-A,B)) = 0
... -> mul(-A,B) = -(mul(A,B))
```

The fix is structural, not problem-specific: `distributed_ac_symbols`
scans unit equations for an AC-rooted side whose children share a distinct
binary outer operator while that outer operator contains an AC child on the
opposite side (the distributivity shape).  AC-aware matching and ordering
remain enabled, but clause AC normalization is skipped for those symbols.
Ordinary AC algebras (including Robbins algebra's unary `negate(add(...))`
axioms) still normalize exactly as before.

Validation:

- RNG013-6, RNG014-6, RNG015-6, RNG016-6, RNG017-6, RNG018-6: all refute in
  ~0.02–0.03 s under the default structurally-gated path; all six proofs
  are `VerifiedGood` under `mrs-proover --strict --no-atp`.
- The 131-problem rating-0 AC refutation cohort at 3 s (1 worker) gains 11
  solves versus the old baseline.  The five short-budget losses were
  timing-sensitive non-RNG cases: at 15 s / 4 workers they all solve in
  both modes; Robbins ROB002-1 and ROB021-1 retain their 0.004–0.005 s
  normalized-path solves because unary nesting is not classified as
  distributivity.
- A unit regression asserts distributivity marks `add` as non-normalizing,
  while Robbins-style unary `negate(add(...))` does not.

The portfolio now preserves **both** representations: alternating strategy
slots keep canonical AC normalization, and the others keep only distributed
AC operators syntactic while retaining AC matching/order and proof axiom
citations.  This matters at the competition shape.  On this 4-physical-core
host, `--workers 4` does not cover a syntactic duplicate of the strategy that
wins RNG016-6/RNG017-6; `--workers 8` (the CASC worker count) cycles the
strategy order and covers both representations.  At 8 workers, the complete
RNG013-6 through RNG018-6 family refutes in 0.03–0.10 s, all six strict
proofs are `VerifiedGood`, and the 36-problem rating-0 RNG cohort moves from
15 to 21 solves (+6, 0 regressions) at 5 s.  MRS's 8-worker setting is
therefore essential to the validation; a 4-worker local screen was not an
equivalent representation portfolio.

This is why the earlier 240-second KB-lite/ordering/parallel experiments
could not solve the target: they optimized a search over clauses that had
already lost the required AC-structural positions.  The prototype work
remains useful diagnostic evidence, but the production fix is the
normalization gate.

### 2.2 KB-lite prototype (`lemma_closure`, opt-in)

Implemented on this branch as `crates/mrs-search/src/lemma_closure.rs`
(`MRS_LEMMA_CLOSURE=1`): given-clause loop over unit equalities with
legacy ordered superposition, demodulation interreduction by orientable
processed rules (own bounded, variable-shifted implementation — the
legacy `demodulate()` has no pass cap and does not shift rule variables,
which loops/captures here), AC-aware canonical deduplication, two-tier
(weight) selection, and goal rewriting by each processed lemma.

**It does not yet close RNG013-6.**  At default bounds (1 s) it derives
hundreds of lemmas and processes ~40–170 without reaching the closing
lemmas; at 60 s / 200k lemmas (6,711 derived, 657 processed) it still has
not derived E's `c_0_24`/`c_0_29` shapes (Prover9-equivalent forms of the
early lemmas *are* derived and processed — see below).  Two bugs were
found and fixed in the process:

1. A hand-rolled superposition that applied the mgu only to the rewritten
   side produced false lemmas (e.g. `X0 = -X2`); replaced with the legacy
   calculus `superpose()` (mgu applied to the whole conclusion, witnessed).
2. Legacy `demodulate()` interreduction could loop forever through
   variable capture (no pass cap); replaced with a bounded, shifted,
   witnessed single-step interreduction.

The remaining gap is generation/selection volume: E reaches the proof
with 3,542 generated / 558 processed clauses via discrimination-indexed
ordered superposition, while this prototype generates ~10–45× more
candidates per processed lemma (identity/zero variants).  Closing that
gap (indexed candidate pairs, stricter ordering, AC-normalized *stored*
lemmas rather than dedup-only) is the follow-up if this route is pursued;
the module is kept opt-in and diagnostic in the meantime.  It also does
not close COL003-2 (2-rule gate now passes, but the schematic route
explodes there too — ground closure remains the right mechanism for COL).

Two further archived proofs sharpen the diagnosis:

- **Prover9 (0.01 s, 27 given clauses)** uses a different chain:
  `add(mul(A,B), mul(-A,B)) = 0` (via distributivity backwards +
  `mul(0,A)=0`), `add(A,add(-A,B)) = B` (via assoc + inverse + identity),
  commuted variants, then paramodulates the first into the second at a
  *variable* position to get `-(mul(-A,B)) = mul(A,B)`, hence
  `-(mul(A,B)) = mul(-A,B)` after inverse-inverse.  Paramodulation into
  variable positions is exactly what ordered superposition (ours and E's)
  excludes — legacy `superpose` only rewrites at non-variable positions.
- **Waldmeister/EQP (completion provers, ~0.4 s)** confirm the
  completion-shaped route: orient equations by a reduction ordering,
  generate critical pairs, simplify to interreduction.  Those provers
  also all use AC-aware handling for `add`.

Our closure *does* derive and process equivalents of the early lemmas
(`0 = add(mul(-X,Y), mul(X,Y))`, `add(-X,add(X,Y)) = Y` in variant forms),
but never reaches the closing pair within budget: at 60 s / 200k lemmas
it processes 657 lemmas with 6,711 derived and still has not derived a
goal-closing form.  A 2-level discrimination-signature index (root symbol
+ argument head symbols, wildcard-compatible) over processed subterms and
sides was then implemented for candidate-pair selection: at 60 s it
processes 587 lemmas / 5,393 derived — no material gain, because most
schematic patterns have variable arguments whose signatures are wildcards
compatible with nearly everything, while legacy `superpose()` per accepted
pair remains the dominant cost.  E's 3,755 unification attempts come from
a full discrimination-tree unification index, which this 2-level version
does not replicate.  The other candidate improvements with evidence
behind them are (b) AC-normalized *stored* lemmas (assoc/comm variants
currently flood the queue as distinct lemmas; dedup-only AC keys already
help but the stored forms still multiply superposition results), and
(c) variable-position paramodulation (Prover9's closing step), a riskier
addition.  At 240 s (235 s pre-pass budget) the closure processes 981
lemmas and still times out; per-given cost grows with the processed set,
so longer budgets buy little without indexed generation.  Strengthening
the signature to depth-3 truncated terms and restoring the (now sound,
mgu-to-whole-clause) hand-rolled superposition in place of legacy
`superpose()` changed throughput only modestly (~260 processed / 5 s, no
bogus lemmas), still with no close.  A full discrimination-tree unification
index over processed subterms (exact query, unit-tested against brute
force) plus AC-normalized *stored* lemmas (assoc/comm rewrites as
witnessed demodulation steps under a lexicographic termination measure)
were then implemented: 973 processed / 13,660 derived at 240 s, still no
close.  Two further candidates were measured and also do not close it
within 60 s: variable-position paramodulation (`MRS_LEMMA_VARPOS=1`,
Prover9-style: 373–384 processed, generation worse) and ordering variants
(`MRS_LEMMA_ORDERING=lpo|custom` with InvFreq/Freq/ArityMax precedences:
351–469 processed at 20 s, LPO generating 24k derived).  Backward
interreduction of pending lemmas remains untested; the generation-volume
gap to E (3,755 unification attempts, discrimination-indexed ordered
superposition) is the binding constraint, not budget.  Parallelizing the
superposition batch across scoped threads (DT-selected partners, cloned
id generators with remapping) was also measured: 609 processed / 60 s vs
629 sequential — phase timers show superpose is a minor share next to
sequential interreduction and canonicalization, so batch parallelism
alone does not move the needle on this host (4 physical cores).

---

## 3. Summary

| Problem | Mechanism | Status on this branch |
|---|---|---|
| SYN072-1 | EPR full grounding discarded; SAT abstraction has no equality reasoning | **Fixed**: ground fallback at grounding exhaustion; 0.002 s, `VerifiedGood` |
| SYN072-1 (secondary) | Portfolio matching/clock throughput collapse on wide equality clauses | Documented, not fixed; `MRS_NO_CONDENSE` diagnostic added |
| RNG013-6..RNG018-6 | AC normalization erases distributivity/cancellation positions | **Fixed structurally**: alternating AC-normalized and syntactic-distributed portfolio; 8-worker 0.03–0.10 s, all six `VerifiedGood` |
