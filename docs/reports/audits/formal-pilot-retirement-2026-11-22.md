# Retiring the narrow formal superposition pilots — 2026-11-22

This completes the remaining F1 pilot-alignment item in the
[formal assurance roadmap](../../research/formal-assurance-roadmap.md). It is a
scope clarification, not a new inference rule or a change to the generic
arbitrary-carrier theorem.

## Decision

The ground-unit and fixed-variable-schema modules remain in
`formal/superposition-checker/` and in `verify.sh` as verifier-checked regression
examples. The support manifest now marks both as
`retired_verified_prototype`, sets `retired_from_active_support=true`, records a
retirement reason, and keeps `production_certification=false`. They are not
dispatched by the generic DAG or wire checker and must not be read as support for
the active arbitrary-carrier theorem.

`target_rigidity.rs` remains a separate binding-domain policy pilot. It is not a
superposition soundness theorem, and the retirement does not make target
rigidity a semantic premise of the generic checker. The generic core's accepted
replay soundness remains the authoritative claim.

No proof source, search strategy, inference-acceptance algorithm, wire tag,
certification default, or production policy changed in this retirement.

## Verification

The full pinned `verify.sh` gate passed at
`5 / 581 / 5 / 5` verified checks with zero module errors. It also passed the
reproducible runtime/DAG controls, actual kernel/ProoVer/CLI bridge tests, 59
verifier-negative mutations, and 50 compiled-runtime mutations. The run used
CPUs `0,2,4,6` (one logical CPU per physical core), four verifier threads, four
mutation workers, SMT rlimit 30, and the existing 900-second runtime-mutation
compile bound.

The full log and source identities are in
[`docs/results/formal-pilot-retirement-20261122/`](../../results/formal-pilot-retirement-20261122/).
The run used the pinned Verus binary after confirming its version and SHA-256;
an installer attempt in this session received an HTTP 404 before verification.
Independent-runner reproduction was not performed. The required Nix-wrapped
workspace Cargo checks are recorded by the commit gate, not inferred from this
formal log.

The retired pilot theorems remain historically true for their narrow declared
models. Their retirement from active support does not erase their archived
proof obligations or promote finite/runtime evidence to a broader theorem.
