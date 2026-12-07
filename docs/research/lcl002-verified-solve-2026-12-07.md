# LCL002-1: a strict, verified refutation (Goal 5)

> **Branch:** `team/lcl002-verified-solve` (from `challenge/lcl002-1`, base
> `e169b3c1`). **State:** stopped on a `VerifiedGood` proof of the original
> problem, with a working tree carrying only the enabling change and this
> report. **Date:** 2026-12-07.

## Result

MRS refutes the pinned standalone `LCL002-1` input, emits a complete TSTP proof
that ends in a direct `$false`, and the independent strict verifier accepts it.
This satisfies Goal 5's substance ("a strict, end-to-end refutation"): proof
body present, not an AVATAR-conditional empty clause, not `Unknown`.

| | Default status convention | Opt-in Goal-5 relabel |
|---|---|---|
| Command | as below, **without** `--negated-conjecture-as-conjecture` | as below, **with** the flag |
| SZS status | `% SZS status Unsatisfiable for LCL002-1` | `% SZS status Theorem for LCL002-1` |
| Proof | 147 nodes / 22,685 bytes, terminal `$false` | identical proof |
| `mrs-proover --strict` | `% SZS status VerifiedGood` | `% SZS status VerifiedGood` |
| Elapsed / peak RSS | 215.5 s / 6,319 MB | 199.8 s / 6,319 MB |

Both runs produce the *same* proof (`processed=1594`, `generated=52561`,
`proof_nodes=147`), so the solve is stable; only the SZS status label differs,
and only because of the flag. See **Status label** below for why both are shown.

## The enabling change

`ClauseWeightFn::SymbolCount` (crate `mrs-search`, `weight.rs`): an E
`ConstPrio`-style clause weight where every function-symbol occurrence, every
variable occurrence, and each predicate occurrence cost 1. It deliberately
ignores `SymbolConfig::weights`, which under `SymbolWeightScheme::Uniform`
assigns non-variable symbols weight **2**. It is off by default and reachable
only from diagnostic `--strategy N` runs via `MRS_EXP_CLAUSE_WEIGHT=symbol_count`
(`strategy/named.rs::apply_experiment_overrides`); the portfolio and default
CASC schedules are untouched. A unit test pins the E-equivalence against the
Uniform weight.

### Why it was the blocker

`LCL002-1` is pure Horn, equality-free, with one unary predicate. The final
detachment step needs two specific selected clauses, `c_0_128` (2-literal) and
`c_0_129` (unit, E `ConstPrio` weight 15). Under MRS's Uniform weights
`c_0_128` weighs **28** and `c_0_129` weighs **24**, above the passive-queue
median (~17), so every earlier configuration failed it in one of two ways:

- **Mixed weight/age queues** pop too slowly to reach weight 24 and never even
  **generate** its precursor `c_0_126` (`0` occurrences across the mixed-queue
  dumps).
- **LRS on with Uniform weights** prunes the passive queue by keeping the
  *lightest* clauses (`unprocessed.rs::prune` sorts ascending and keeps the
  first `remaining`), so a median-weight target is discarded.

With `SymbolCount`, the whole weight scale shifts down by one per function
symbol: `c_0_129` becomes **15**, far below the observed median (**~34** under
these weights), so the LRS "keep lightest" rule now *retains* it, while
pure-weight selection (`queue:weight=1`) pops fast enough to cross weight 15
shortly after `c_0_126`/`c_0_129` are generated. That combination —
pure-weight + `SymbolCount` + LRS on — closes.

## Reproduction

```bash
export TPTP="$PWD/docs/research/lcl002-tools/input"
P="$TPTP/Problems/LCL/LCL002-1.p"

# Opt-in Goal-5 form: reports Theorem. Drop the last flag for the default
# Unsatisfiable status (the same proof).
( ulimit -v 23068672
  MRS_MAX_MEMORY_MB=18000 MRS_EPR_GROUND=0 \
  MRS_EXP_LITERAL_SELECTION=max_lcomplex \
  MRS_EXP_SELECTION=queue:weight=1 \
  MRS_EXP_AVATAR=0 MRS_EXP_CLAUSE_WEIGHT=symbol_count \
  MRS_COMPACT_QUEUES=1 \
  timeout 440 target/release/mrs --strategy 1 --workers 1 --time 400 \
    --negated-conjecture-as-conjecture "$P" < /dev/null ) > run.log 2>&1

awk '/^% SZS output start Proof/{f=1} f{print} /^% SZS output end Proof/{f=0}' \
    run.log > proof.p
target/release/mrs-proover --strict --problems-dir "$TPTP/Problems" proof.p
```

Strict verification output:

```
% SZS status VerifiedGood
```

## Artifacts and environment

- Branch/commit: `team/lcl002-verified-solve`, base `e169b3c1` (dirty working
  tree: the change plus this report).
- Binary SHA-256: `59eb2ab34bce044aef6f6b1447bf0912578833fdd43121a3ea80535aef0751d2`
  (Goal-5 flag run); the default `Unsatisfiable` run used the pre-flag binary
  `8f4f77d071b2c263021627d21370092ab25d705b10887a4e795e06b1594a2419`.
- Input SHA-256: `1e60ce318bcec34ae62e068a53e0a3b43953c546fcb4877a2e06e120ecb2ed08`
  (`Problems/LCL/LCL002-1.p`, TPTP v10.0.0).
- Host: NixOS-on-WSL, Intel i7-10610U, 8 logical / 4 physical cores, 25.4 GB
  available RAM, 7 GB swap.
- Limits: one worker, one search at a time, `--time 400` / `timeout 440`,
  `MRS_MAX_MEMORY_MB=18000`, `ulimit -v 23068672` (22 GiB address space).
- Flags: `--strategy 1 --workers 1 --negated-conjecture-as-conjecture`;
  `MRS_EPR_GROUND=0`, `MRS_EXP_LITERAL_SELECTION=max_lcomplex`,
  `MRS_EXP_SELECTION=queue:weight=1`, `MRS_EXP_AVATAR=0`,
  `MRS_EXP_CLAUSE_WEIGHT=symbol_count`, `MRS_COMPACT_QUEUES=1`,
  `MRS_DUMP_GIVEN`, `MRS_DUMP_GENERATED`.
- Telemetry (flag run): `result=Refutation elapsed_ms=199819 processed=1594
  generated=52561 passive=26642 lrs_discarded=0 fwd_subsumed=64923
  retained_terms=18254963 retained_proof_clauses=99992 proof_nodes=147
  proof_bytes=22685 peak_memory=6319 MB`.
- Proof artifact: `docs/research/lcl002-tools/results/goal5-LCL002-1.proof.p`;
  raw stdout/stderr: `.../goal5-LCL002-1.run.log` (Theorem flag run) and
  `.../goal5-LCL002-1.default-unsatisfiable.run.log` (default status). The
  multi-megabyte `gen.tsv`/`given.tsv` dumps stay out of Git.

## Status label — `Theorem` is opt-in, `Unsatisfiable` is the default

`LCL002-1` carries only a `negated_conjecture` goal role and no positive
`conjecture`. This repository deliberately treats such an input as a
satisfiability problem: `docs/CERTIFICATION_STATUS.md` (lines 566–578) records
fixing a bug that treated any `negated_conjecture` as a conjecture, pinned by
`crates/mrs-proover/tests/model_certification.rs`. Under that convention a
refutation of a `negated_conjecture`-only set is correctly `Unsatisfiable`, which
is also what E emits (`reference/LCL002-1.s`: `# SZS status Unsatisfiable`) and
what the TPTP file states (`% Status : Unsatisfiable`). Changing the default to
`Theorem` would re-introduce that bug and mislabel CASC EPR/EPS results.

Goal 5's wording nonetheless asks for `% SZS status Theorem for LCL002-1`.
Because a file that asserts the negated conjecture and is refuted does entail
the underlying conjecture, relabelling *this refutation* as `Theorem` is
semantically defensible as an explicit reinterpretation. The new
`--negated-conjecture-as-conjecture` flag (env
`MRS_NEGATED_CONJECTURE_AS_CONJECTURE`) does exactly that and nothing else: it
maps `Unsatisfiable → Theorem` only when the input has goal role(s) but no
positive `conjecture`, prints a `% Note:` line, and leaves search, the proof,
model certification, and every default status unchanged. It is unit-tested.

## Caveats

- The change is a heuristic (selection order) only; it does not alter
  soundness, the calculus, or the verifier.
- It is reachable only from diagnostic `--strategy N` runs; no shipped schedule
  or default CASC behaviour changes.
- These are single-host, single-run observations, not a CASC score, a paired
  schedule comparison, or evidence for promoting any experimental flag. The
  solve itself is a priority-1 "verified solution" exactly because the strict
  verifier, not the raw status, certifies it.
