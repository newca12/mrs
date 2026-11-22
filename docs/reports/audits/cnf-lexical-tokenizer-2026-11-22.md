# Bounded CNF lexical tokenizer — 2026-11-22

This is a standalone F2 lexical slice after the caller-supplied identifier-span
pilot. It advances from classifying one supplied word span to scanning a whole
bounded byte buffer. It does not close F2 input fidelity.

## Contract

`tokenize_bounded_cnf` accepts an already-acquired `Vec<u8>` of at most 4 MiB
and returns at most 100,000 tokens. Each token retains its exact half-open byte
span and one of these kinds:

- maximal lowercase or uppercase ASCII word (1–64 bytes; letters, digits and
  underscore after the initial letter);
- `(`, `)`, `,`, `.`, `|`, `~`, `=`, or adjacent `!=`.

The scanner treats ASCII whitespace and `%` line comments as trivia. Comments
end at CR, LF, or EOF; their contents are discarded. The span-correspondence
predicate requires each emitted token to match its exact source bytes, requires
the token sequence to be ordered and non-overlapping, and requires every gap
and trailing byte to be trivia. Quoted identifiers, dollar-word tokens,
numeric tokens, non-ASCII token bytes, a lone `!`, and all other unsupported
token bytes fail closed.

## Boundary

The input buffer and its authenticity are supplied by the caller. The lexer is
not called by the TPTP parser, include resolver, lowering code, proof bridge, or
production certifier. It does not parse an annotated CNF formula, bind source
names/roles, assign symbol or variable IDs, check arities, construct terms or
clauses, or establish formula denotation. In particular, recognizing `=` and
`!=` as tokens does not prove equality parsing or semantics. Comment bytes are
ignored as trivia and are not required to be ASCII.

The 4-MiB input and 100,000-token limits constrain successful scanner results;
they do not bound host byte acquisition, the runtime's actual heap use, or
operating-system resource consumption.

## Verification evidence

The full pinned `verify.sh` gate passed with Verus `0.2026.11.21.cc615f2` and
Rust `1.100.0-x86_64-unknown-linux-gnu`: module counts were **5 / 607 / 5 / 5**,
all with zero errors. The compiled runtime and DAG regressions passed, as did the
real proof-kernel, ProoVer loaded-job, and CLI bridge tests. The gate rejected all
59 verifier-negative and 54 compiled-runtime mutations, including forged
inequality and unsupported-token mutations for this lexer.

Four physical cores were selected with `taskset -c 0,2,4,6`; the log records
four available CPUs, four Verus threads, four mutation workers, and the core
SMT rlimit of 30. A fresh download attempt for the pinned release returned HTTP
404, so this run used the existing cached verifier; its version, effective
toolchain, and executable SHA-256 are recorded in the log. This is a local
single-host gate, not independent-runner reproducibility evidence.

- Gate log: [`verus-verification.log`](../../results/formal-f2-cnf-lexer-2026-11-22/verus-verification.log) — SHA-256 `e584a5dd4b9dbf016b388560608b9d30e9b9db6786c39ce5b60052633b03cd6f`
- Source identities: [`source-identities.sha256`](../../results/formal-f2-cnf-lexer-2026-11-22/source-identities.sha256) — SHA-256 `da459fd891caf5b26317b8556c2efb2312e06d054e2a8c6b85e5b3f30d08a76e`

The exact input identities bind the dirty-tree run to its declared parent
commit; no production parser, proof bridge, or default certification path calls
the standalone lexer.
