# CASC-30 FNE CD handoff campaigns (2026-11-30)

Both runs completed the packaged 100-problem FNE roster through `mrs-starexec`
with a 240-second limit, eight workers, one job, sharing off and CD enabled.
CD had a 3-second budget; the optional handoff had a 1-second selection cap.

| Outcome | Count 0 | Count 25 |
|---|---:|---:|
| Raw `Theorem` | 46 | 44 |
| `GaveUp` | 13 | 11 |
| `Timeout` | 41 | 45 |
| Bundled strict `VerifiedGood` | 15 | 14 |
| Bundled strict `Unknown` (missing includes) | 31 | 29 |
| Proof omitted | 0 | 1 |

CD matched 26 problems in each arm and directly refuted none. Count 0 stopped
at the deadline 13 times, the fact cap 12 times, and exhausted its facts once.
Count 25 stopped at the deadline 25 times and exhausted its facts once. It
selected lemmas on 22 rows: three `Theorem` and 19 `Timeout`.

The arms shared 43 raw theorems. Count 0 alone solved `CSR116+39`, `CSR116+6`,
and `LCL390+2`. Count 25 alone returned `Theorem` on `KRS261+1`, whose proof
was omitted. Only `LCL390+2` among these four matched CD; its count-25 run
timed out after selecting 25 lemmas. The other three flips occurred outside
the CD fragment.

The runs used different dirty binaries at `446fcb1` and different hosts:
count 0 ran on `tlpnf9701` (16 physical cores, 54,198 MB effective memory);
count 25 ran on `mtsdev01` (8 physical cores, 81,897 MB effective memory).
Both fell short of the 131,072 MB allowance. The bundled audit corpus digests
also differ despite the common problem names; identical input bytes across
arms have not been established. These are unpaired observations;
the two-theorem difference does not isolate a handoff effect. There is no
handoff-only solve in the matched fragment, so this screen gives no reason
to promote flat handoff or raise the CD budget.

Archives: `~/campaign-casc-30-fne-c1-cd1000-cdlemma0-J1-97-20261130`
and `~/campaign-casc-30-fne-c1-cd1000-cdlemma25-J1-01-20261130`.

## Packaged-root strict replay

The bundled `Unknown` rows were all missing-include errors. The local replay
uses `crates/mrs-bench/problems/casc-30` for both problem lookup and `TPTP`,
with a 240-second verifier cap, two audit jobs, and outputs under
`/tmp/opencode/c30-cd-audit.9Kwlqb/`. The remote archives are unchanged.
Count 0 replayed **46/46 `VerifiedGood`**. Count 25 replayed **43/44
`VerifiedGood`**; `KRS261+1` remained proof-omitted. Both replays had zero
`Unknown`, `VerifiedBad`, or verifier timeouts. The local problem-corpus digest
matches the bundled count-0 audit but differs from the bundled count-25 audit,
so the count-25 replay certifies the available proofs against the local
packaged corpus without establishing byte identity with the remote sources.
