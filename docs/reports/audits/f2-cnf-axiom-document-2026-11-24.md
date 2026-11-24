# F2 restricted CNF axiom document to decoded DAG — 2026-11-24

The document lowerer shares the function and predicate tables across the
entire verified statement sequence. Each clause gets its own variable table.
The lowering theorem relates every clause to its original statement under the
final document signature: adding later symbols cannot invalidate earlier
lowering. Repeated names keep their IDs in their respective namespaces and
cross-statement arity conflicts fail closed.

`certify_cnf_axiom_document` then requires the exact `axiom` role on every
statement and positional equality of the entire lowered clause sequence with
the entire supplied decoded DAG input vector. It shares a work counter across
input binding and DAG replay. `Certified` implies no model of the complete
parsed axiom document in the declared arbitrary-carrier IR semantics. Parsing
and lowering use the existing independent data bounds, not replay fuel.

The compiled positive control replays a two-input refutation of `p` and `~p`.
Other controls check symbol reuse, clause-local variables, function and
predicate arity conflicts, a forged role or clause, an extra clause on either
side of the binding, and work exhaustion. The added verifier mutations remove
the role or equality check.

The scope is one caller-owned file's bytes in the restricted grammar and a
caller-supplied decoded DAG. It does not authenticate bytes, interpret includes,
check source citations or unique statement names, or provide a production wire
or status path. No default certification policy changes.

## Verification

The full pinned verification passed on CPUs `0,2,4,6` with four Verus threads
and four mutation workers: 708 main-core checks, zero errors, matching runtime
builds, all three bridge suites, 76 verifier-negative and 57 compiled-runtime
mutations. This is same-host reproduction.

- [Passed gate log](../../results/formal-f2-cnf-axiom-document-20261124/verus-verification.log)
- [Exact checked source identities](../../results/formal-f2-cnf-axiom-document-20261124/source-identities.sha256)
