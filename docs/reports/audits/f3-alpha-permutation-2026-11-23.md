# F3 witnessed alpha-renaming and literal permutation — 2026-11-23

## Contract

Wire v1 DAG kind 20 carries one cited parent, an ordered sequence of at most
512 variable transpositions, and forward/inverse literal-occurrence maps.
Each transposition simultaneously exchanges two variable IDs throughout the
clause and is its own inverse. The sequence therefore cannot identify distinct
variables. The occurrence maps preserve literal multiplicity; replay compares
the exact renamed literals, including their polarity, symbols and ordered
equality arguments. Swapping equality arguments is not an implicit part of
this rule.

`alpha_swap_and_literal_permutation_preserve_clause_validity` composes the
permutation theorem with the validity equivalence for each transposition, over
the arbitrary carrier `D`. `check_dag_alpha_permutation_step_with_work` binds
that equivalence to the cited parent and the original decoded conclusion. The
same caller-owned work counter accounts for materialization, substitution,
literal matching and witness checks. The counter measures checker-defined
units, not instructions, heap usage or elapsed time.

## Controls and trust boundary

The compiled regression includes an entire wire refutation through a
three-variable cycle and literal reorder. It rejects forged swaps and
occurrence maps, excessive swap counts and zero work. Local replay exercises
the exact/one-short work boundary; a runtime mutation removes the per-swap
charge, and a verifier-negative mutation breaks the inverse of a transposition.

The host still discovers witnesses and lowers TPTP into IR. Where the bridge
emits a normalization node instead of rewriting a clause, replay validates
the witness, not how the host found it. This slice does not establish original
TPTP byte meaning, source/name/role binding, include fidelity, general FOF or
an end-to-end status guarantee. No default certification policy changes.

## Corpus effect

The 14 problem/proof pairs are unchanged. The replay now reports 30 rather than
29 checked nodes for generated `PUZ001-2`; the four Prover9 counts change from
7/13/31/42 to 9/17/39/53 respectively (`SYN343-1`, `SYN052-1`, `PUZ001-1`,
`PUZ001-2`). The other nine counts are unchanged. Checked-node counts describe
the expanded wire DAG, not the number of source proof statements.

## Verification evidence

The full pinned gate passed with Verus `0.2026.11.22.1ce6a59`, Rust `1.100.0`,
CPU affinity `0,2,4,6`, four verifier threads and four mutation workers. The
main core reported 687 verified and zero errors; the other three modules
reported five verified each. Both runtime builds matched, the compiled
regression and all three TPTP bridge suites passed, and the gate rejected
all 70 verifier-negative and 56 compiled-runtime mutations. This is local
same-host evidence, not independent-runner reproducibility.

- [Passed gate log](../../results/formal-f3-alpha-permutation-20261123/verus-verification-commit.log)
- [Exact checked source identities](../../results/formal-f3-alpha-permutation-20261123/source-identities-commit.sha256)

Earlier wire-fixture and mutation-target failures and formal passes preceding
host unit-test corrections are retained separately. The final gate used the
checked sources on top of `cef44237`.
