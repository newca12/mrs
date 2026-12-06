# Reproducible verified solution for LCL002-1

Branch: `team/mai-code-2-lcl002-1`  
Baseline: `challenge/lcl002-1` at `e169b3c1`

## Result

The standalone input is
`docs/research/lcl002-tools/input/Problems/LCL/LCL002-1.p` (SHA-256
`1e60ce318bcec34ae62e068a53e0a3b43953c546fcb4877a2e06e120ecb2ed08`).

MRS derives an unconditional empty clause, emits a complete 147-node ordinary
resolution/condensation proof, and reports:

```text
% SZS status Theorem for LCL002-1
```

The proof passes the independent verifier:

```text
% SZS status VerifiedGood
```

## Reproduction

Build the binary:

```sh
git submodule update --init --recursive
nix develop -c cargo build --release --bin mrs
```

Run one worker under the challenge's memory/address-space backstops:

```sh
export TPTP="$PWD/docs/research/lcl002-tools/input"
P="$TPTP/Problems/LCL/LCL002-1.p"

(ulimit -v 20485760
 MRS_MAX_MEMORY_MB=12000 \
 MRS_EPR_GROUND=0 \
 MRS_EXP_LITERAL_SELECTION=max_lcomplex \
 MRS_NO_LRS=1 \
 MRS_EXP_SELECTION=queue:weight=1 \
 MRS_EXP_AVATAR=0 \
 MRS_EXP_NO_GEN_SR=1 \
   target/release/mrs --strategy 11 --workers 1 --time 180 "$P"
) > LCL002-1.mrs.out 2> LCL002-1.mrs.err < /dev/null
```

The required strict check is:

```sh
target/release/mrs-proover --strict \
  --problems-dir "$TPTP/Problems" LCL002-1.mrs.out
```

## Reproduced run

The second, dump-free reproduction on the local WSL host used four physical
cores visible to the adaptive profile, one search worker, the 12,000 MB MRS
ceiling, and the 20 GiB address-space ceiling above. Its binary SHA-256 was
`4b520e189b84e421fa7a776f5d9c1225df3d451186a9b1f08595b1f204f413ef`.

```text
status:                  Theorem
elapsed_ms:              117414
processed:               1586
generated:               51980
passive:                 26569
forward_subsumed:        64086
peak_memory_mb:          8367
retained_terms:          16871757
retained_proof_clauses:  94652
proof_nodes:             147
proof_bytes:             22670
proof_emitted:           true
strict verifier:         VerifiedGood
```

A first run with the generated/given dumps enabled found the same 147-node proof
in 123.755 s and was also `VerifiedGood`. Its generated set contained 120/132
exact E derivation clauses; the emitted proof is a different but complete
ordinary-resolution DAG, not E's transcript.

## Changes and rationale

- Increase the still-bounded `pattern_renames` cache to 1,048,576 entries. This
  avoids the 32,768-entry clear-all thrashing seen in the challenge baseline
  while retaining a hard cap before cache growth can become unbounded. The
  successful run stayed at 8,367 MB peak RSS, below the explicit 12,000 MB
  ceiling; no cache-related allocator abort occurred.
- Determine the theorem/unsatisfiability SZS distinction from the role-aware
  `input_conjectures_count`. A CNF goal is stored in `cnf_clauses`, so checking
  only the lowered FOF `conjectures` vector incorrectly labelled this proof
  `Unsatisfiable` instead of `Theorem`.

The search configuration is intentionally experimental. In particular,
`MRS_EXP_NO_GEN_SR=1` currently implements the broader existing
`max_subsumption_resolution_literals=0` override; this result does not claim
that its effect is isolated to generated-clause subsumption resolution.
`MaxLComplex`, AVATAR-off, LRS-off, and pure-weight selection remain opt-in.
