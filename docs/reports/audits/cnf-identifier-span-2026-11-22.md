# Bounded CNF identifier-span classifier — 2026-11-22

This is the first formal lexical slice of F2. It proves a small token-span
contract; it does not prove TPTP input fidelity.

## Contract

`classify_cnf_identifier_span` accepts an already-acquired byte vector and a
caller-supplied `[start, end)` range. It returns:

- `LowerWord` for a maximal 1–64-byte unquoted identifier starting with ASCII
  `a`–`z`; or
- `UpperWord` for the same continuation grammar starting with ASCII `A`–`Z`.

Continuation bytes are ASCII letters, digits, or underscore. A valid span must
begin at the buffer boundary or immediately after a non-continuation byte, and
end at the buffer boundary or immediately before one.
Empty, overlong, incorrectly bounded, quoted, dollar-prefixed, numeric-start,
and non-ASCII-start spans return `None`.

The Verus postcondition defines the exact span/classification predicate and the
executable function returns exactly that classification. Runtime regressions
cover lower/upper words, premature and mid-word span boundaries, the 64-byte
limit, invalid starts, unsupported interior punctuation, and the empty span.
Source mutations of the lowercase-start and left-boundary checks must be rejected
by the formal postcondition in the runtime-mutation gate.

## Boundary

This helper validates a supplied identifier span; it does not find tokens in a
whole source. It is not called by the TPTP parser, include resolver, clause
lowerer, wire bridge, or production certifier. It establishes no formula
denotation, symbol-ID/variable-ID correspondence, polarity/equality parsing,
arity consistency, or complete CNF conversion. In particular, a non-identifier
byte after a valid word is only a token boundary here; an enclosing grammar must
decide whether that byte is permitted.

## Verification evidence

The full pinned gate passed with 587 verified first-order-core checks and zero
errors; target-rigidity, superposition-checker, and variable-superposition each
reported five checks with zero errors. The compiled runtime and all three
formal-bridge test targets passed. The mutation gate passed 59 verifier-negative
and 52 runtime-mutation cases, including classifier start/boundary mutations.
Four physical cores were selected with `taskset -c 0,2,4,6`, with four
Verus threads and four mutation workers.

- Gate log: [`verus-verification.log`](../../results/formal-f2-name-boundaries-2026-11-22/verus-verification.log) — SHA-256 `7bde3295b92accbfc5879a82c985ac7cc3f86848b4f13b36bd26a2e54229dc28`
- Source identities: [`source-identities.sha256`](../../results/formal-f2-name-boundaries-2026-11-22/source-identities.sha256) — SHA-256 `41fc680c20b87849fb25cf8f62c8612ef9f107e0ddd87ac486e51619d56a4682`

This is a local single-host gate over the exact source identities in that
manifest. It does not certify the TPTP parser, whole-source grammar, production
input path, or end-to-end TPTP meaning.
