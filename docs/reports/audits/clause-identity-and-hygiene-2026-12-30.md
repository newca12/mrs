# Clause identity and hygiene — 2026-12-30

> **Study only.** This branch-only audit covers variable, literal, clause,
> parent-reference and annotation identity across TPTP lowering, the strict host
> kernel, the host Verus bridge, and the wire/decoded-IR boundary. It adds a
> static diagnostic example, focused host regression tests, a standalone formal
> pilot, and reproducible census artifacts. It does not change production wire
> formats, inference rules, resource limits, certification policy or default
> verification behavior. The formal theorem still begins at the decoded Wire-v1
> IR; host lowering, witness discovery, marker erasure and canonicalization are
> not formally verified by this study.

## 1. Executive result

The archived 892-proof December 11 corpus is structurally clean on every static
identity-hygiene surface measured, with two counted historical metadata-less
SAT nodes noted below, but it has high **exposure** to identity-sensitive host
transitions and annotation conventions:

- **Source and parent identity is closed.** 2,545,471 formulas partition
  exactly into 2,477,146 inference nodes, 63,400 file leaves, 4,925 introduced
  definition nodes and 0 unclassified nodes, with 0 duplicate proof-node names.
  4,877,447 parent references have 0 missing, forward, self, negated or
  zero-parent inference cases. There are 1,125 repeated parent slots in 1,125
  nodes across 260 proofs; all repeat the first two slots and all occur in
  superposition (787) or AC superposition (338), never resolution or other
  rules.
- **Clause-surface identity is highly exercised.** The census sees 10,164,247
  CNF literal occurrences, 3,810,517 variable occurrences and 23,074 distinct
  variable spellings. 595,435 clauses contain variables; 447,128 nodes in 800
  proofs share a variable spelling with a parent, and 147,090 two-parent nodes
  in 734 proofs share a spelling across their two CNF parents. Zero variable
  spellings are noncanonical. 27,182 clauses in 112 proofs contain duplicate
  literals (1,156,184 duplicate occurrence pairs; `casc-30 icu EEE001+1` has
  the largest duplicate-literal count, 584,215 occurrences across 275 clauses,
  and the overall maximum literal width of 319) and 3,200 clauses in 78 proofs
  contain complementary literal pairs (3,234 pairs; `casc-30 feq PUZ078+1` has
  566 pairs in 554 clauses).
- **Demodulation annotations are complete and statically index-clean.** 647
  proofs contain 39,062 demodulation nodes with 39,062 annotations and 63,106
  recorded steps. There are 0 rule-parent zero/out-of-range, unknown target
  width, literal-out-of-range, empty-path or invalid parent-top-slot indices.
  The recorded `term_path` is relative to the evolving intermediate clause;
  the static census deliberately checks only the first slot against the parent
  and leaves full path replay to the kernel.
- **The Dec-11 corpus predates AC witness emission.** It contains 54,645
  `ac_superposition` and 3 `ac_resolution` nodes across 199 proofs, all with
  `ac_witness_missing_required` (54,648 nodes total; maximum 27,104 in
  `casc-30 feq LCL894+1`) and zero `ac_witness(...)` annotations. Witness
  emission landed on 2026-12-13 in commit `76643c77`, after this archive. This
  is a historical annotation-form observation, not proof corruption: malformed
  or absent advice falls back to bounded host search, and every materialized
  step still has to replay through ordinary checked rules.
- **AVATAR identity surfaces are clean except two metadata-less SAT nodes.**
  184 proofs contain AVATAR nodes (182 split-bearing plus two SAT-only rows);
  there are 923,591 split, 85,902 component, 70,644 branch and 184 SAT nodes.
  Marker literal occurrences total 5,842,373 (3,468,325 negative and 2,374,048
  positive, matching the 2,374,048 split components), with 0 malformed marker
  names. All static split/component/branch/SAT structure, literal-index,
  context, coverage and reference checks report 0 anomalies except
  `avatar_sat_metadata_missing=2` in `KRS133+1` (one `casc-30` and one
  `casc-j12` row), each having a SAT node and no split nodes.
- **Every inference node is in the identity-sensitive rule map.** All
  2,477,146 inference nodes map to a known rule; `rule_other_nodes=0` and
  `identity_sensitive_nodes=2,477,146`. The largest exposures are resolution
  (841,182 nodes in 415 proofs), AVATAR split (923,591 nodes in 182 proofs),
  superposition (147,856 in 473), AC superposition (54,645 in 199),
  subsumption resolution (61,019 in 727) and demodulation (39,062 in 647).
  Instantiation is exposed on only two proofs (`HWV078-1`: 21,666;
  `MSC024-1`: 5,378), both `casc-30 epu`.
- **Strict-certified vs formal-unknown exposure differs sharply.** The 426
  `strict_verified_certified_dag_ir` proofs cover 61,932 formulas and 57,140
  inference nodes with 0 complementary-literal clauses and 0 instantiation
  nodes; the 461 `strict_verified_formal_unknown` proofs cover 2,262,841
  formulas and 2,199,641 inference nodes and carry most of the AVATAR, AC,
  duplicate-literal and complementary-literal exposure. The five
  `strict_unknown_formal_unknown` rows cover 220,698 formulas and 220,365
  inference nodes.
- **Host controls are regression-pinned, not formally proved.** Ten new tests
  cover variable freshening and overflow, parent-clause freshening, target
  rigidity, explicit equality-symmetry transport, duplicate-aware literal and
  alpha permutations, forged condensation/weakening/pivot-weakening rejection,
  AVATAR marker erasure freshness/rejection, and fail-closed substitution depth
  at 64. The standalone pinned-Verus pilot verifies 17 obligations with 0
  errors for two small identity invariants (injective renaming and adjacent
  transpositions). Neither narrows the decoded-IR assurance boundary.

## 2. Scope, data identity and evidence classes

The study starts at base commit `28b5700f` on branch
`study/clause-identity-hygiene-2026-12-30`. The reference audit is
`docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv`
(SHA-256 `69dfccacc6c1f132326e610fbf13bcc6edc341ebea9d3881cd3f6e0810349330`).
It contains 892 headerless data rows: 887 strict `VerifiedGood`, 5 strict
`Unknown`, 426 formal `certified_dag_ir`, 466 formal `unknown` and 0
`rejected_ir`. The 892 archived proofs total 614,111,501 bytes; the
edition-staged main problem files total 261,284,359 bytes. The census checks
every proof against its recorded byte length and proof-node count (892/892
match) and refuses to proceed on any mismatch.

External corpus roots are not vendored:

- proofs: `/mnt/data/EDLA/campaign-casc-{30,j12,j13}-20261211/certification/proofs/mrs-starexec/<division>/<problem>.s`
- edition-staged problem sizes: `/mnt/data/EDLA/problems/casc-{30,j12,j13}/<DIV>/<problem>.p`
- reference audit: checked into this repository as above

Evidence classes are kept separate:

| Evidence | Establishes | Does not establish |
|---|---|---|
| Recorded audit TSV | Historical strict/formal classification and recorded node/byte metadata | A clean-HEAD rerun, current campaign score, or independent certification |
| `clause_identity_census` static census | Producer-text syntactic counts, parent closure and annotation index surfaces over all 892 proofs | Strict validity, bridge acceptance, wire-node counts, or proof replay |
| 10 host regression tests | Identity-preserving / fail-closed behavior of the current host bridge helpers on focused fixtures | A formal proof, end-to-end TPTP correctness, or production coverage |
| `identity_hygiene_pilot.rs` | Two small quantified invariants checked by pinned Verus | Host witness discovery, substitution ceilings, marker erasure, decoded-IR transport or production checker equivalence |
| `certified_dag_ir` audit rows | Existing formal checker result for the generated decoded Wire-v1 DAG | Correctness of TPTP parsing, lowering, host elaboration, or the archived TSTP text itself |

The static census is diagnostic and failure-neutral: it does not invoke the
Verus bridge, does not run the `mrs` prover, and does not alter production
verification paths.

## 3. Identity-boundary ledger

The complete 20-row ledger is
[`docs/results/clause-identity-20261230/identity_boundary_ledger.tsv`](../../results/clause-identity-20261230/identity_boundary_ledger.tsv).
It records, for each boundary, the representation, identity handling, guarantee
class, enforcing mechanism and fail-closed behavior. The main division is:

- **Trusted host boundary:** TPTP lexing/parsing (`IB-01`), lowering name and
  scope handling (`IB-02`, `IB-03`), TSTP serialization (`IB-04`), AVATAR
  structure/SAT preflight (`IB-14`), AVATAR marker erasure (`IB-15`), SAT
  roll-up chain search (`IB-16`), definition freshness/precollection (`IB-17`),
  structural ordering (`IB-18`) and the decoded-IR assurance boundary (`IB-20`).
- **Checked decoded-IR boundary:** wire tokenization/decode (`IB-05`), decoded
  clause occurrence identity (`IB-06`), resolution/superposition freshening and
  replay (`IB-07`), subsumption target rigidity (`IB-08`), alpha/literal
  permutations (`IB-09`), equality symmetry as a separate checked step
  (`IB-10`), condensation/weakening (`IB-11`), demodulation trace lowering
  (`IB-12`), AC materialization (`IB-13`), parent closure/root closure
  (`IB-19`), and marker-erasure transports that are materialized as checked
  rules (`IB-15`).

The host bridge never accepts a clause merely because a canonical or heuristic
key matches. Host `freshen` shifts colliding `VarId`s above both parent maxima
and rejects overflow; target matching treats target variables as rigid;
equality flips are emitted as explicit checked symmetry transports; literal and
alpha permutations are occurrence-aware and bijective; condensation/weakening
reject forged conclusions; subsumption pivot weakening only materializes a
checked weakening when the cited parent consequences hold; AVATAR marker
erasure freshens replacements and rejects positive/undefined markers; and
substitution stops fail-closed at depth 64. All of these remain host-side
proof-discovery/elaboration functions until their emitted steps are replayed by
the decoded-IR checker.

## 4. Bug-family taxonomy

The complete 20-family taxonomy is
[`docs/results/clause-identity-20261230/bug_family_taxonomy.tsv`](../../results/clause-identity-20261230/bug_family_taxonomy.tsv).
It maps each family to its identity surface, symptom, existing guard, evidence
and corpus exposure. The families cover:

1. `BF-01` variable capture on parent freshening;
2. `BF-02` target variables erroneously treated as bindable in subsumption;
3. `BF-03` equality orientation conflated with alpha renaming;
4. `BF-04` duplicate-literal multiplicity collapse;
5. `BF-05` complementary-literal polarity confusion;
6. `BF-06` forged condensation or weakening conclusions;
7. `BF-07` forged subsumption pivot weakening;
8. `BF-08` AVATAR marker-erasure variable capture and bad marker acceptance;
9. `BF-09` marker-name normalization / context-order identity;
10. `BF-10` AVATAR literal-index drift after marker stripping;
11. `BF-11` AVATAR component aliasing shifting demodulation indices;
12. `BF-12` AVATAR SAT metadata absence or forged references;
13. `BF-13` demodulation `term_path` scope against an evolving clause;
14. `BF-14` missing or forged AC match witnesses;
15. `BF-15` duplicate parent-reference slots;
16. `BF-16` introduced-definition symbol/source identity;
17. `BF-17` assuming canonical variable spelling instead of `VarId`;
18. `BF-18` substitution depth/fuel exhaustion;
19. `BF-19` wire-width, byte/token ceiling and proof-size truncation;
20. `BF-20` treating host canonicalization/heuristics as acceptance.

Representative exposure and disposition: variable-spelling overlap is abundant
(`BF-01`, 447,128 nodes / 800 proofs), reinforcing that spelling is not a
semantic identifier; duplicate literals are material (`BF-04`, 27,182 clauses /
112 proofs / 1,156,184 duplicate occurrences); equality and subsumption rules
are heavily exposed (`BF-03`, `BF-07`); AVATAR marker erasure has 923,591 split
nodes of exposure with 0 malformed marker names (`BF-08`, `BF-09`); AC witness
absence is a corpus-version artifact (`BF-14`); duplicate parent slots are
exclusively superposition-family (`BF-15`); and every inference node is mapped
to an identity-sensitive rule with no `other` bucket (`BF-20`). Guards for
`BF-01`–`BF-04`, `BF-06`–`BF-08` and `BF-18` are regression-pinned in §6;
`BF-05` is measured exposure without a dedicated forged-complement regression,
and the remaining families are pinned by the census or the assurance boundary.

## 5. Static corpus census

### 5.1 Source, parent and rule identity

The full 892-row, 151-column census is
[`docs/results/clause-identity-20261230/proof_identity_census.tsv`](../../results/clause-identity-20261230/proof_identity_census.tsv)
(893 lines including header, SHA-256
`7a2975584fb63c379edf67a475cb5929e6a7c9605b785cbe96fba667fe07c6a7`).
Aggregates are in [`summary.tsv`](../../results/clause-identity-20261230/summary.tsv);
the rule table is in
[`rule_exposure.tsv`](../../results/clause-identity-20261230/rule_exposure.tsv);
audit-class cross-tabs are in
[`audit_class_exposure.tsv`](../../results/clause-identity-20261230/audit_class_exposure.tsv).

| Surface | Count |
|---|---:|
| Recorded audit rows | 892 |
| Proofs by edition (casc-30 / casc-j12 / casc-j13) | 334 / 307 / 251 |
| Proofs by division (epu / feq / fne / icu / ueq) | 17 / 294 / 133 / 8 / 440 |
| Proof formula nodes (CNF / FOF / other) | 2,545,471 (2,368,560 / 176,911 / 0) |
| Inference nodes | 2,477,146 |
| File leaves | 63,400 |
| Introduced definitions | 4,925 |
| Unclassified source nodes / duplicate names | 0 / 0 |
| Identity-sensitive nodes / `rule_other_nodes` | 2,477,146 / 0 |
| Parent references (total / missing / forward / self / negated / zero-parent inference) | 4,877,447 / 0 / 0 / 0 / 0 / 0 |
| Nodes with duplicate parent refs (all first-two-same; proofs) | 1,125 (1,125; 260) |
| Duplicate-parent rule split (superposition / AC superposition / resolution / other) | 787 / 338 / 0 / 0 |

Rule exposure over all inference nodes (also see `rule_exposure.tsv`):

| Rule | Nodes | Proofs |
|---|---:|---:|
| resolution | 841,182 | 415 |
| factoring | 15,836 | 106 |
| superposition | 147,856 | 473 |
| paramodulation | 0 | 0 |
| ac_superposition | 54,645 | 199 |
| ac_resolution | 3 | 3 |
| ac_normalization | 9,041 | 200 |
| equality_resolution | 9,358 | 344 |
| equality_factoring | 3,547 | 39 |
| equality_normalization | 0 | 0 |
| subsumption_resolution | 61,019 | 727 |
| condensation | 546 | 89 |
| demodulation | 39,062 | 647 |
| instantiation | 27,044 | 2 |
| definition_renaming | 422 | 107 |
| negated_conjecture | 434 | 434 |
| alpha_identity | 0 | 0 |
| cnf_transformation | 71,134 | 439 |
| skolemisation | 57,579 | 439 |
| fof_nnf_transformation | 57,579 | 439 |
| goal_transformation | 400 | 305 |
| split_component | 138 | 2 |
| avatar_split_clause | 923,591 | 182 |
| avatar_component_clause | 85,902 | 182 |
| avatar_branch_refutation | 70,644 | 182 |
| avatar_sat_refutation | 184 | 184 |
| sat_backed_refutation | 0 | 0 |
| other | 0 | 0 |

### 5.2 Clause, variable and marker surface

| Surface | Count |
|---|---:|
| CNF clauses | 2,368,560 |
| CNF literal occurrences | 10,164,247 |
| Maximum CNF literal width | 319 (`casc-30 icu EEE001+1`) |
| CNF variable occurrences | 3,810,517 |
| CNF distinct variable names (sum) / max per proof | 23,074 / 5,325 (`casc-30 epu SYN837-1`) |
| Maximum distinct variables per clause | 78 (`casc-30 fne SYN938+1`) |
| Maximum variable index | 68,717 (`casc-30 epu SYN837-1`) |
| Maximum term depth | 21 (`casc-30 ueq GRP419-1`) |
| Noncanonical variable occurrences | 0 |
| Clauses with variables | 595,435 |
| Clauses with duplicate literals (proofs; duplicate occurrence pairs) | 27,182 (112; 1,156,184) |
| Clauses with complementary literals (proofs; pairs) | 3,200 (78; 3,234) |
| CNF nodes with CNF parent / two CNF parents | 2,289,998 / 1,153,392 |
| CNF nodes sharing a variable spelling with a parent (proofs) | 447,128 (800) |
| Two-parent CNF nodes sharing spelling (proofs) | 147,090 (734) |
| Marker literal occurrences (positive / negative) | 5,842,373 (2,374,048 / 3,468,325) |
| Bad AVATAR marker names | 0 |
| Proofs with marker literals | 182 |

The variable-spelling overlap counters do not claim alpha-equivalence or a
capture bug; they quantify how often raw producer spellings recur across
independently lowered clauses, which is why the kernel uses numeric `VarId`
domains and fresh parent maps instead of names. Negative marker literals are
the AVATAR split contexts; positive marker count equals split-component count
for every one of the 182 split-bearing proofs. Marker name strings are checked
against the strict `spl0_<n>` / `spl_<n>` syntax; 0 names are malformed.

### 5.3 Demodulation, AC and AVATAR annotation surfaces

**Demodulation:** 647 proofs contain 39,062 demodulation nodes; all 39,062 are
annotated and 63,106 recorded rewrite steps are present. Static checks report 0
rule-parent zero, rule-parent out-of-range, target-width-unknown,
literal-out-of-range, empty-`term_path` and parent-top-slot-invalid steps
(maximum steps 5,272 in `casc-30 feq GRP776+1`). The `term_path` in the TSTP
annotation refers to the evolving intermediate clause: the first index selects
the source-parent literal's top slot (atom argument or equality side), while
later indices descend through clauses produced by earlier rewrite steps. The
static census therefore verifies only the top-slot invariant; the kernel's
demodulation replay verifies the full path against the evolving term. An
earlier diagnostic that checked all path indices against the original target
was an obsolete false positive (for example on the intermediate-rewrite case
`NUM926+2`).

**AC reasoning:** 54,645 `ac_superposition` nodes (199 proofs) and 3
`ac_resolution` nodes exist: `casc-30 feq NUM839+2` (1), `casc-30 feq
NUM853+2` (1) and `casc-j13 feq NUM853+2` (1). No proof has an
`ac_witness(...)` annotation, so all 54,648 AC nodes are counted as missing
required witness; maximum is 27,104 in `casc-30 feq LCL894+1`. The exact-witness emission path was introduced by
commit `76643c77` on 2026-12-13, two days after the Dec-11 campaign archive.
In the current host bridge, witness text is untrusted advice: a malformed or
missing witness falls back to bounded host AC search, and every accepted
demodulation/resolution/superposition transition still requires checked
decoded-IR replay. Thus zero witnesses in this corpus is expected historical
form, not evidence of proof damage or a current checker failure.

**AVATAR:** 184 proofs contain AVATAR nodes (182 split-bearing plus the two
`KRS133+1` SAT-only rows): 923,591 split nodes, 85,902 component nodes, 70,644
branch-refutation nodes and 184 SAT nodes. Split metadata carries 2,374,048
components, 1,395,036 inherited marker entries and 3,439,632 literal indices.
The static checks report 0 anomalies for empty component indices, out-of-range
or unknown literal indices, coverage gaps, duplicate literal assignments,
branch-index errors, duplicate component markers, bad marker names, context
mismatches, positive-marker mismatches, parent ordinary width, inherited
overlap, split shared variable names, component bad markers, split-parent
mismatches, component marker/context mismatches, positive marker literals in
components or unresolved splits, and duplicate/malformed branch contexts. The
182 metadata-bearing SAT nodes reference 923,591 split nodes and 70,644 branch
nodes with 0 missing references. Two SAT nodes lack metadata (`KRS133+1` in
both `casc-30` and `casc-j12`, each with 0 split nodes and 1 SAT node); the host
path handles that historical absence through the existing fail-closed/fallback
gate, and the census counts it explicitly rather than hiding it.

### 5.4 Audit-class exposure

The audit-class cross-tab is reproduced in
`audit_class_exposure.tsv`; the table below uses the generated file (its
`avatar_proofs` column counts any split/component/branch/SAT AVATAR node, so
it includes the two SAT-only `KRS133+1` rows; split-bearing totals are
11/166/5 in the same class order):

| Audit class | Proofs | Formula nodes | Inference nodes | Dup-lit | Compl. | Var share | Pair share | Dup-parent | AVATAR any | AC missing | Demod | Inst. | Cond. | SR |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `strict_verified_certified_dag_ir` | 426 | 61,932 | 57,140 | 9 | 0 | 400 | 380 | 205 | 11 | 157 | 353 | 0 | 8 | 322 |
| `strict_verified_formal_unknown` | 461 | 2,262,841 | 2,199,641 | 98 | 74 | 395 | 349 | 53 | 168 | 40 | 290 | 2 | 78 | 400 |
| `strict_unknown_formal_unknown` | 5 | 220,698 | 220,365 | 5 | 4 | 5 | 5 | 2 | 5 | 2 | 4 | 0 | 3 | 5 |

The two `KRS133+1` rows are in `casc-30 feq` and `casc-j12 feq`, both
`strict_verified_formal_unknown`; subtracting them from `avatar_proofs`
gives the 182 split-bearing distribution (11 / 166 / 5).

### 5.5 Extremal cases

| Extremum | Value | Key |
|---|---:|---|
| Maximum proof bytes | 29,518,335 | `casc-30 feq SWV486+1` |
| Maximum proof formula nodes | 120,550 | `casc-30 feq SWV486+1` |
| Maximum CNF literal width | 319 | `casc-30 icu EEE001+1` |
| Maximum distinct vars per clause | 78 | `casc-30 fne SYN938+1` |
| Maximum term depth | 21 | `casc-30 ueq GRP419-1` |
| Maximum variable index | 68,717 | `casc-30 epu SYN837-1` |
| Maximum duplicate-literal occurrences / clauses | 584,215 / 275 | `casc-30 icu EEE001+1` |
| Maximum complementary pairs / clauses | 566 / 554 | `casc-30 feq PUZ078+1` |
| Maximum duplicate-parent superposition nodes | 80 | `casc-j12 feq SWV380+1` |
| Maximum duplicate-parent AC superposition nodes | 23 | `casc-30 feq LCL894+1` |
| Maximum AC missing-required nodes | 27,104 | `casc-30 feq LCL894+1` |
| Maximum AVATAR split nodes | 54,845 | `casc-30 feq SWV486+1` |
| Maximum marker literal occurrences | 432,734 | `casc-j12 fne MED009+1` |
| Maximum demodulation steps | 5,272 | `casc-30 feq GRP776+1` |
| Proofs larger than 1 MiB | 83 | — |

## 6. Focused host regression tests

The branch adds
[`crates/mrs-proof-kernel/src/verus/identity_hygiene_tests.rs`](../../../crates/mrs-proof-kernel/src/verus/identity_hygiene_tests.rs)
and wires it from `verus.rs` only under `#[cfg(test)]`. Ten focused tests
exercise the existing host bridge helpers without invoking the compiled Verus
checker or changing production behavior:

1. `freshen_moves_colliding_parent_variable_ids_above_both_clauses` — freshened
   parent variables are disjoint and above both parent maxima; `VarId::MAX`
   overflow returns `"variable-id overflow"` rather than wrapping.
2. `resolution_certificate_freshens_colliding_parent_ids` — two parents that
   both use `VarId 0` avoid occurs-invalid `X0 -> f(X0)` by receiving distinct
   fresh IDs; the resolution certificate closes to the empty clause.
3. `subsumption_matching_treats_target_variables_as_rigid` — a target variable
   cannot be bound by an active `f(X)` pattern; the valid direction binds only
   a fresh active variable.
4. `subsumption_equality_symmetry_is_emitted_as_an_explicit_orientation` —
   matching an equality with reversed sides produces one explicit symmetry
   snapshot whose active clause equals the target, not an implicit alpha flip.
5. `literal_permutation_witness_is_bijective_and_duplicate_aware` — duplicate
   `p, p, q` occurrences get a bijection obeying `inverse(order) = id` and
   literal equality; multiplicity loss and a 65-literal wire width fail closed.
6. `alpha_permutation_keeps_equality_orientation_and_duplicate_multiplicity` —
   constant/variable equality reversal is not alpha renaming but is accepted
   through a separate checked symmetry transport; repeated `p(X3), p(X3)` is
   alpha-renamable bijectively; splitting into `p(X3), p(X4)` is rejected.
7. `condensation_and_weakening_reject_forged_conclusions` — valid duplicate-
   literal condensation and weakening certificates pass; forged `q(a)` and
   swapped weakening goals fail closed.
8. `subsumption_pivot_weakening_preserves_cited_parent_consequences` — direct
   SR rejects a missing complemented pivot; the checked pivot-weakening path
   emits the active parent plus complement and rejects a forged second side.
9. `avatar_marker_erasure_freshens_replacements_and_rejects_bad_markers` —
   replacement variables are freshened above local and replacement maxima
   (unfreshened erasure demonstrably collapses distinct variables), positive
   markers and undefined negative markers are rejected, and duplicate
   condensation runs only when a marker was actually referenced.
10. `substitution_depth_ceiling_fails_closed_at_64` — a 64-link substitution
    chain fails with `"substitution depth ceiling"`; a 63-link chain terminates
    at the unbound variable.

Command and result:
`nix develop -c cargo test -p mrs-proof-kernel identity_hygiene_tests` — 10
passed, 0 failed (also exercised by the full workspace test run). These tests
pin the host-side guards; they are not a substitute for the decoded-IR theorem.

## 7. Standalone formal pilot

[`formal/superposition-checker/identity_hygiene_pilot.rs`](../../../formal/superposition-checker/identity_hygiene_pilot.rs)
is a standalone Verus file, deliberately outside the production checker. It
verifies two small design invariants:

1. **Injective renaming preserves term/literal identity and polarity.**
   `rename_term_injective`, `rename_term_has_var`,
   `rename_literal_preserves_polarity` and `rename_literal_injective` prove
   that an injective variable map preserves term equality iff, preserves
   variable-occurrence membership under the image variable, and preserves
   literal polarity and equality iff on literals.
2. **Finite adjacent transpositions preserve literal occurrence multiplicity
   and membership.** `occurrence_count` is defined recursively over literal
   sequences; `occurrence_count_append`, `occurrence_count_swap_pair`,
   `occurrence_count_transposed`, `occurrence_count_transpositions_preserved`
   and `theorem_transpositions_preserve_literal_identity` prove that any finite
   transposition-list network preserves occurrence count and sequence
   membership. This is the formal counterpart of multiplicity-aware literal
   matching, not a proof that a host discovers the right network.

The pinned Verus run (binary
`/home/fr22192/.local/opt/mrs-verus/0.2026.12.06.d8ac11a/verus`, version
`0.2026.12.06.d8ac11a`) reports **17 verified, 0 errors** for the pilot; see
`verus-pilot.log` for the exact command and transcript. The strict
`formal/superposition-checker/verify.sh` gate now contains a checked
`run_check "$VERUS_BIN" ... "$(dirname "$0")/identity_hygiene_pilot.rs"` line
immediately after `nary_core_pilot.rs`, and `mrs_tools audit-verus-source`
reports no source-audit violation.

**Pilot limits.** The pilot does not verify host witness discovery, variable-
freshening implementation, substitution depth ceilings, decoded Wire-v1
transport, AVATAR marker erasure, wire decoding, TPTP lowering, or the
production proof checker. It is not a change to the formal theorem scope defined
by `formal/superposition-checker/ASSURANCE.md`.

## 8. Assurance boundary, residual trust and follow-up

The decoded-IR theorem remains the formal assurance boundary. Specifically:

- Host canonicalizers and heuristic structural ordering may choose which
  candidate path is searched, but acceptance requires an exact checked
  decoded-IR witness. They are not proof certificates.
- Host witness discovery, parent freshening, target rigidity, equality-symmetry
  emission, literal/alpha permutation discovery, condensation/weakening
  certificate discovery, AVATAR marker erasure, AVATAR SAT roll-up chain search
  and definition precollection remain trusted host steps outside the Verus
  theorem. The branch adds regression tests and a narrow formal pilot; it does
  not turn them into verified transformations.
- The Dec-11 archive cannot test emitted AC witnesses (the feature landed
  Dec-13); a future census over post-`76643c77` proofs is needed if witness-form
  coverage is desired. This study does not rerun or re-certify the 892-row
  campaign.
- `KRS133+1` has two historical metadata-less SAT nodes (one in each of
  `casc-30` and `casc-j12`). The strict host path must keep treating absent
  metadata fail-closed or through its existing supported fallback; the census
  records the count rather than assuming the two forms are identical.
- Demodulation static checks intentionally stop at the parent top slot; full
  `term_path` validation belongs to the kernel's evolving-clause replay. A
  static check of later path indices against the original parent would be
  unsound as a diagnostic.
- Duplicate parent references are retained as repeated ordered slots; 1,125
  such slots occur only on superposition-family nodes and are not collapsed or
  treated as self-loops.

Branch-only follow-up options (not implemented here): run the same census over
a post-witness-emission proof archive; add an explicit diagnostic row for the
two `KRS133+1` metadata-less SAT nodes when analyzing AVATAR roll-up coverage;
and expand formal pilots only if they remain standalone and preserve the
decoded-IR boundary.

## 9. Reproduction and artifact map

Regenerate the static census and derived artifacts with shell, Cargo, and
`awk` only (no Python):

```sh
nix develop -c bash docs/results/clause-identity-20261230/regenerate.sh
```

The script builds only `mrs-proover` example `clause_identity_census`, scans
all 892 archived proofs referenced by the audit TSV, validates the audit
identity, source partition, parent hygiene, clause surface, demodulation/AC/
AVATAR static counts and summary rows, writes SHA-256 manifests, and records
build/census timing in `census.log`. Inputs can be overridden with
`AUDIT_TSV`, `CAMPAIGN_ROOT`, `EDITION_PROBLEMS_ROOT` and `VERUS`; external
proof/problem trees are not vendored. The script does not run the production
prover or Verus; the standalone formal pilot is verified separately with the
pinned command recorded in `verus-pilot.log`.

| Artifact | Contents |
|---|---|
| `docs/results/clause-identity-20261230/proof_identity_census.tsv` | 892 rows × 151 columns; per-proof static identity/hygiene census |
| `docs/results/clause-identity-20261230/summary.tsv` | Validated aggregate identity, clause, demodulation, AC and AVATAR metrics |
| `docs/results/clause-identity-20261230/rule_exposure.tsv` | Inference-node and proof exposure by rule |
| `docs/results/clause-identity-20261230/audit_class_exposure.tsv` | Identity-surface exposure by strict/formal audit class |
| `docs/results/clause-identity-20261230/identity_boundary_ledger.tsv` | 20-boundary ledger (IB-01…IB-20) |
| `docs/results/clause-identity-20261230/bug_family_taxonomy.tsv` | 20-family taxonomy (BF-01…BF-20) |
| `docs/results/clause-identity-20261230/source-corpus.sha256` | SHA-256 of 892 archived proofs and 892 edition-staged problem files |
| `docs/results/clause-identity-20261230/source-identities.sha256` | SHA-256 of relevant Rust, formal, audit, script and narrative-table inputs |
| `docs/results/clause-identity-20261230/artifact-hashes.sha256` | SHA-256 of generated artifacts and this report (when present) |
| `docs/results/clause-identity-20261230/census.log` | Date, base/branch, roots, toolchain/binary hashes, timings and command summary |
| `docs/results/clause-identity-20261230/verus-pilot.log` | Pinned-Verus pilot and formal source-audit transcript; full mutation suite is not rerun by this study |
| `crates/mrs-proover/examples/clause_identity_census.rs` | Static census diagnostic example |
| `crates/mrs-proof-kernel/src/verus/identity_hygiene_tests.rs` | 10 focused host identity/hygiene regressions |
| `formal/superposition-checker/identity_hygiene_pilot.rs` | Standalone 17-obligation Verus pilot |
| `formal/superposition-checker/verify.sh` | Strict pilot `run_check` line added after `nary_core_pilot.rs` |

The regeneration script writes `verus-pilot.log` into `artifact-hashes.sha256`
when that file exists. `source-corpus.sha256` binds every archived proof and
problem file used by the census; `source-identities.sha256` binds the
diagnostic source, formal pilot, gate script and ledger/taxonomy inputs. All
hashes in the manifests are SHA-256; regenerate and compare them to detect
source or corpus drift.
