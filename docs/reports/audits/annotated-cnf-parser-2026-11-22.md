# Restricted annotated-CNF byte parser — 2026-11-22

This is the next standalone F2 slice after the bounded lexical scanner. It is
deliberately narrower than TPTP: one annotated CNF statement, one restricted
untyped clause grammar, and a checked lowering into the existing executable
first-order IR. It does **not** close production input fidelity.
The lexer was extended only for the exact `$false` keyword needed by the empty
clause grammar; the earlier lexical-tokenizer report remains a historical record
of the pre-extension scanner.

## Accepted grammar and denotation

```text
statement   := `cnf` `(` lower `,` lower `,` clause `)` `.` EOF
clause      := `$false` | literal (`|` literal)*
literal     := [`~`] atom
atom        := predicate | term `=` term | term `!=` term
predicate   := lower | lower `(` term [`,` term] `)`
term        := upper | lower | lower `(` term [`,` term] `)`
```

The first lower word is the formula name and the second is the role. Both exact
source spans are retained; this parser preserves a role but does not impose a
role policy. A lower-word call followed by `=`/`!=` is parsed as an equality
left-hand term; otherwise it is a predicate. Bare lower words are nullary
predicates in atom position and constants in term position. `!=` denotes negative
equality, and the optional `~` composes with that polarity. `$false` denotes the
empty clause. A missing or extra token, a second statement, or any unsupported
construct returns `None`.

Lowercase function and predicate names use separate signature namespaces;
variables are clause-local. Within each namespace, byte-equal names reuse one
ID, arity disagreement is rejected, and an ID collision is rejected. The
returned signature tables retain the original name tokens. The verified
`cnf_parsed_clause_refines_input` relation combines the lexer's exact token-span
cover, the annotated grammar relation, the preserved name/role spans, the
signature tables, and a structural mapping from every source term/atom/literal
to the `view_clause` of the lowered `ExecClause`.
That mapping is the declared grammar's denotation in this slice: evaluation and
clause validity are inherited from the existing core `Term`/`Atom`/`Clause`
semantics, rather than from a separately implemented Rust evaluator.

## Bounds and unsupported input

- Original byte vector: at most 4 MiB (caller-acquired; acquisition is not
  verified).
- Lexer: at most 100,000 tokens; parser: at most 1,024 tokens.
- Identifiers: 1–64 ASCII bytes, lower-word symbols/names and upper-word
  variables.
- Clause: at most 64 literals; term/function/predicate arity at most two;
  recursive parser call depth at most 64.
- Each of the function, predicate and variable signature tables has at most 512
  distinct names.
- `$false` is the only supported dollar token. `$true`, other dollar words,
  quoted/numeric names, types, interpreted symbols, source/annotation fields,
  parenthesized formulae, zero-argument call syntax, and multiple statements are
  rejected.

These are accepted-input and data-structure caps, not a verified heap, runtime
instruction, or wall-clock bound. The signature interning and token scans are
bounded by the declared caps but do not use the proof checker's cumulative
inference work meter.

## Trust boundary and integration

The input is a caller-owned `Vec<u8>`. The parser uses only the standalone
verified lexer; it is not called by `mrs-tptp`, the production lowering, include
loader, ProoVer, the wire bridge, or certification. It does not authenticate
files, prove include closure/selection, refine a host TPTP AST, or establish that
the production IR request has these bytes' meaning. FOF, typing, arithmetic,
AVATAR, model evaluation and proof ancestry remain outside this slice. No
default or opt-in certification policy changes.

## Verification status

The implementation and its compiled positive/negative runtime controls are in
`formal/superposition-checker/first_order_core.rs` and are wired into the
regression executable. The controls exercise repeated `X`, `f` and `a` name
identity, unary/binary functions, unary/binary/nullary predicates, role/name
spans, `=`, `!=` with and without `~`, `$false`, comments, inconsistent predicate
and function arities, zero-argument calls, excess arity, unsupported names,
double negation, extra annotations and trailing statements.

The local pinned full gate passed on four cores:

- Verus `0.2026.11.21.cc615f2` verified module counts `5 / 659 / 5 / 5`, with
  zero errors. The compiled runtime passed twice-build reproducibility and its
  regressions; runtime SHA-256 is
  `824a7a5341c1ef67c157732a41e7f6e85fd394ff813085535d690c8211797e72`.
- The strict/formal bridge, loaded-job bridge and CLI bridge tests passed.
- All 68 verifier-negative and 54 compiled-runtime mutations passed. One runtime
  mutation, `first_order_core_resets_work_before_replay`, uses a per-case SMT
  `rlimit` of 60; the other runtime mutations default to 30. Its compile timeout
  was 900 seconds.
- Gate log:
  [`verus-verification.log`](../../results/formal-f2-cnf-parser-20261122/verus-verification.log)
  (SHA-256 `e2cc3f2a7b830beb31cf65f2e6d585f016a07ff4daaa3a4c64f511fbc277ff1a`).
  Checked-source identities:
  [`source-identities.sha256`](../../results/formal-f2-cnf-parser-20261122/source-identities.sha256)
  (SHA-256 `3869ffcdeb91228b2fe18c2c66e83804db005e73b7b40549f4cc08eeac2d8b9d`).
  The ledger gate ID is `pinned-verus-f2-cnf-parser-4core-2026-11-22`.
- The source tree was dirty at parent commit
  `9bf962661076086a02be6592764dd5e72a1001af`; the identity manifest binds the
  exact checked sources. The release-asset download attempt for this run returned
  HTTP 404. Verus was built from exact pinned source commit
  `cc615f27c3d3dec80a83324ed333e48f32d8686c`, with Rust 1.100.0. The logged
  executable SHA-256 is
  `2d590f0e67e7dfc1f49829ec4cd1f254e50e6ad186f4b19fc0fa6cbf2d862420`; this does
  not assert byte identity with the published release binary.
- Two failed attempts are retained as diagnostics: the first timed out during
  bridge testing under concurrent Cargo lock contention
  (`verus-verification-blocked-cargo-lock.log`); the second reached the mutation
  gate but its runtime mutant hit `rlimit 30`
  (`verus-verification-rlimit30.log`). Neither is treated as passing evidence.

The support manifest and claim ledger record this slice as `proved standalone`.
No independent-runner reproduction was run. This status is limited to the caller-
owned byte vector and the declared grammar/refinement; it does not verify
production TPTP parsing, include closure, host lowering, or certification.
