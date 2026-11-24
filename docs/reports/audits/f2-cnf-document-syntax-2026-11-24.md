# F2 restricted multi-statement CNF syntax — 2026-11-24

`parse_bounded_cnf_document_syntax` tokenizes a caller-owned byte vector once,
then parses successive token groups with the existing annotated-CNF grammar.
`cnf_document_syntax_matches` requires each statement interval to begin at the
end of its predecessor, with the first beginning at token zero and the last
ending at the length of the token vector. Each interval is nonempty and has a
grammar witness over that exact portion of the source token stream. Existing
lexical coverage and trivia rules apply to the entire byte vector.

The parser admits 1–512 statements, each bounded at 1024 tokens under the
lexer’s overall bounds. Controls cover two statements with comments between
them, trailing garbage, a missing terminator, an extra period, an include-like
statement and an empty token stream. The verifier mutation jumps directly to
end-of-stream after parsing one statement.

This syntax slice does not assign shared symbol IDs, check document-wide
arities, enforce roles or distinct statement names, or certify a multi-clause
DAG from original bytes. File acquisition, includes and the existing production
adapter are not changed.

## Gate diagnostics

The first full run verified the core, reproduced the runtime, passed the
bridge suites, and rejected the new parser mutation. It did not pass the
complete gate: a legacy runtime mutant exhausted its SMT budget while
compiling. The four legacy cases without a pass marker were retested with
case-specific compile limits of 60: DAG closure, DAG excluded middle,
equality-factoring pivot comparison, and transitivity term comparison. Each
then compiled and failed at its original expected runtime assertion. The
main checker remains at SMT limit 30.

The next lowering slice must carry a shared function table and a shared
predicate table across statement boundaries, with a fresh variable table per
clause. Each extension must preserve earlier clause mappings in the final
tables so equality of names and consistency of arities hold across the whole
document, not just within individual statements.

## Passed gate

The full pinned verification passed on CPUs `0,2,4,6` with four Verus threads
and four mutation workers: 700 main-core checks, zero errors, matching runtime
builds, all three bridge suites, 74 verifier-negative and 57 compiled-runtime
mutations. This is same-host reproduction.

- [Passed gate log](../../results/formal-f2-cnf-document-20261124/verus-verification.log)
- [Exact checked source identities](../../results/formal-f2-cnf-document-20261124/source-identities.sha256)
