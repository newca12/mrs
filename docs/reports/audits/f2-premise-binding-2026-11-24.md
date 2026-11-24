# F2 exact strict-matched premise binding — 2026-11-24

The strict leaf check now returns the position of the original problem formula
that passed its provenance, role and formula checks. The bridge lowers all
admitted problem formulas in that same order, uses the returned position for
the exact input node, and emits a checked normalization to the decoded proof
leaf if needed. Previously it reran an equivalence search across all lowered
clauses and could pick a different, earlier equivalent premise. The ordinary
strict verdict and its anonymous first-compatible-match policy do not change.

The compiled regression distinguishes equivalent named premises with different
literal order: naming the exact ordered premise requires five nodes; naming
the other premise or using anonymous provenance requires six, including the
explicit permutation. A nonequivalent named premise fails before a wire
request is issued. The existing 14-case corpus and its expanded node counts
are unchanged.

This is a runtime-checked host binding, not a byte-to-IR proof. The decoded
Verus input rule still checks syntactic input membership; it does not validate
TPTP source paths, formula names, premise roles, or include selections. No
verification policy changes.

## Verification

The pinned four-core gate (`taskset -c 0,2,4,6`, four Verus threads and four
mutation workers) passed: 687 main-core checks, zero errors, matching compiled
runtime builds, all three bridge suites, and 70 verifier-negative plus 56
compiled-runtime mutations. This is same-host evidence.

- [Passed gate log](../../results/formal-f2-premise-binding-20261124/verus-verification.log)
- [Exact checked source identities](../../results/formal-f2-premise-binding-20261124/source-identities.sha256)
