# F2 indexed decoded-IR inputs — 2026-11-24

Kind 21 takes one input position and no parents. Its clause must match the
supplied decoded clause at that position exactly, including order and
multiplicity; the checker does not search for an alternate matching input.
The host emits the position identified by the strict premise check. Kind 0
remains supported for existing callers and checks ordinary exact membership.
An older checker rejects the new tag rather than treating it as generic
membership.

Structural preflight and node validation check the declared position and the
candidate clause using the cumulative work meter. The DAG certifier's
postcondition ties every kind-21 node to its declared position. A wire
regression substitutes a different existing index, an index outside the
supplied clause vector, and an index outside the wire bound. A local regression
checks the exact budget, and mutations exercise the equality premise and
the position charge.

The guarantee begins with the **supplied decoded input vector**. Neither
the wire tag nor the DAG theorem authenticates a name, formula role, byte
offset, file path, or include selection in the original problem. Those
bindings, TPTP lowering and request encoding remain trusted host work.

## Gate diagnostics

The first full run did not pass: a legacy cumulative-work mutant exhausted
its SMT limit during compilation. A decision-only permutation preflight helper
keeps quantified replay facts out of the structural loop without changing its
checks or metered work. After that change, four other legacy runtime mutants
still needed a compile-only SMT limit of 60 instead of 30: condensation,
equality factoring, nullary resolution, and freshening materialization. Each
compiled and then failed at its original expected runtime assertion in an
isolated run. The unmodified checker keeps the pinned limit of 30. The replay
comparison mutant also reached its original assertion after the new
indexed-input budget assertion was moved after the existing assertions.

## Passed gate

Verus `0.2026.11.22.1ce6a59` reported 691 main-core checks, zero errors, and
five verified checks in each of the other three modules. The reproducible
runtime, all bridge suites, 71 verifier-negative mutations and 57 compiled
runtime mutations passed on CPUs `0,2,4,6`, with four Verus threads and four
mutation workers. This is same-host reproduction.

- [Passed gate log](../../results/formal-f2-indexed-input-20261124/verus-verification.log)
- [Exact checked source identities](../../results/formal-f2-indexed-input-20261124/source-identities.sha256)
