# LCL002-1 analysis tools and reference

Standalone Rust tools (not part of the Cargo workspace) for the chain analysis
described in `docs/research/lcl002-s8-experiments.md`. Compile each with
`rustc -O`, for example:

```bash
rustc -O -o chainmatch docs/research/lcl002-tools/chainmatch.rs
```

## Inputs

- **E proof** `reference/LCL002-1.s`: E 3.2.5 derivation, 132 steps
  `c_0_3`…`c_0_134`, with parents. `reference/LCL002-1.p` is E's annotated
  TSTP proof transcript, including the input clauses and derived steps; it is
  not the standalone benchmark input. The original problem is included at
  `input/Problems/LCL/LCL002-1.p` (TPTP v10.0.0); use `input/` as `TPTP` for
  the challenge's standalone runs, or point at a full TPTP-v10.0.0 tree.
- **Generated dump** from `MRS_DUMP_GENERATED=<file>`: one line per clause
  pushed to the queue, `weight<TAB>goal distance<TAB>id<TAB>clause`.
- **Given dump** from `MRS_DUMP_GIVEN=<file>`: one line per clause selected as
  the given clause, `id<TAB>clause`.

Both dumps come from `diag/lcl002-chain-dump` (`af1d2ec` or later) or from the
same hooks on `perf/subsumption-pattern-cache`.

## Tools

- `chainmatch <E.s> <gen.tsv> <given.tsv>`: how many E clauses were generated,
  the first missing clause whose parents were generated, and the weight and
  goal distance of the chain clauses.
- `ancestry <E.s> <gen.tsv> <given.tsv>`: the ancestors of the empty clause
  `c_0_134` and which of them are missing.
- `subsumers2 <E.s> <clause name> <gen.tsv> [given.tsv]`: the generated clauses
  that subsume the named E clause, with a flag for whether each was selected.
  Use it to check whether a "missing" step was really subsumed.
- `order <E.s> <given.tsv>`: the first line of the given dump where each E
  clause is selected.
- `prio <E.s> <gen.tsv>`: rank of E's clauses under several priorities
  (weight, generation order, size measures), about 30 s on a 500k-clause dump.

The tools compare clauses up to variable renaming and literal order. Anything
else, such as subsumption, must be checked separately with `subsumers2`.

## Engine checks

`pair22.p` and `pair26.p` give two parents of an E step as axioms, with the
negated conclusion as the conjecture. MRS refutes both in milliseconds:

```bash
target/release/mrs --strategy 8 --time 60 --workers 1 docs/research/lcl002-tools/pair22.p
```

## Notes

- Dumps are large (tens of MB to a few hundred MB). They are not stored in
  this repository. Regenerate them with the commands in the research note, or
  use the archive described in the handover.
- Every long MRS run on the 16 GB local host ends on the memory limit near
  10,000 processed clauses. Use `MRS_MAX_MEMORY_MB` and a machine with more
  memory for runs over an hour.
