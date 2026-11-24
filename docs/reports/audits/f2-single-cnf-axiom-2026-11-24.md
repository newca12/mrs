# F2 single CNF axiom to decoded DAG — 2026-11-24

`certify_single_cnf_axiom` takes a caller-owned byte vector and a decoded DAG.
It parses the entire vector with the restricted annotated-CNF parser, admits
only the exact role `axiom`, and checks that the DAG has exactly one input
clause and that it equals the parsed clause. It then runs the verified DAG
checker. `Certified` implies that the clause described by the parsed bytes has
no well-formed interpretation in the core's generic carrier semantics.

The integration checks source-to-IR equality and DAG replay on the same work
counter. Parsing retains its own existing bounds and is not covered by that
counter. Tests exercise a `$false` axiom, conjecture and other role rejection,
wrong input clauses, extra inputs, a second statement, and zero work. Verifier
mutants remove a role-byte check or omit the clause comparison.

This is a standalone executable composition, not a wire command or a change to
default certification. It neither authenticates byte acquisition nor checks
includes, multiple statements, source citations, or the mainstream Winnow
parser. The positive control is deliberately narrow: the single-statement
fragment does not yet demonstrate certification of a multi-clause refutation.

## Verification

The full pinned gate passed on CPUs `0,2,4,6` with four Verus threads and four
mutation workers: 694 main-core checks, zero errors, matching runtime builds,
all three bridge suites, 73 verifier-negative and 57 compiled-runtime
mutations. The unchanged checker uses SMT limit 30; the existing superposition
meter-reset and excluded-middle charge mutants needed a compile-only limit of
60 and still failed at their expected assertions.

- [Passed gate log](../../results/formal-f2-single-axiom-20261124/verus-verification.log)
- [Exact checked source identities](../../results/formal-f2-single-axiom-20261124/source-identities.sha256)
