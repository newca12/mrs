# Online search control: paired screen and targeted replay

**Decision: do not merge or enable the current active controller.** In two
counterbalanced 60-problem screens, `MRS_ONLINE_CONTROL=active` strictly
certified two fewer refutations than HEAD in both pairs, with no
candidate-only solves. The targeted 300-second replay recovered the FEQ loss
but took about twice as long as HEAD; the FNE loss persisted through the
300-second harness limit while HEAD proved the problem in about 16 seconds.

This is a bounded screening result, not an official CASC score or a
division-wide estimate.

## Refreshed candidate

The remote feature ref at experiment time was
`be5303f7fe12f65a997ad9ff9296fb025975ec01`. It was based on
`4cde46d51ada5dcc04f2a78bac2be0e3eaf03a72`, 75 commits behind the tested HEAD
`8102adcc0994c144a1288ae42a3d669b296d54b3`. For the A/B, the feature was
forward-ported onto that HEAD, keeping the current pre-phase defaults. The
candidate treatment was active online control; HEAD ran without online
control. Online control remains opt-in by default.

The refreshed candidate binary SHA-256 was
`aa1b63f9ccfc000d18b1abc93aa85c2621e190c353fe8e823a34b05ed9726647`; the
HEAD binary SHA-256 was
`2b049cd46b748dfd0a6f9aeeac44d7b6f4508dff4230d466851d2dc5dd50d722`. Both
were built with Rust 1.100.1.

## Paired screen

- Corpus: 20 SHA-256-ordered problems each from CASC-30 FNE, FEQ, and UEQ (60
  per arm). Subset SHA-256:
  `a028da74ea1ed75885648fd2d5309403b0b4b423d2029cdca46abab6db8cc5e1`.
- Two counterbalanced pairs: HEAD→candidate, then candidate→HEAD.
- 20-second harness limit per problem (18-second internal search budget), 8
  workers, one problem at a time. `MRS_SHARED_POOL_INTERVAL=0` and
  `MRS_PREPHASE=1` in both arms.
- Search emitted raw results with in-process self-check off; the same strict
  auditor and ProoVer binaries then audited each arm (60-second per-proof
  limit, 4 audit jobs). All audits used corpus digest
  `9a9cabd1a059f737c56353e01f7008597b96de7a312d0fb69559d8e15d77570a`.

| Pair | HEAD `VerifiedGood` | Active `VerifiedGood` | Candidate-only | HEAD-only | Delta |
|---|---:|---:|---:|---:|---:|
| 1 | 16/60 | 14/60 | 0 | 2 | −2 |
| 2 | 16/60 | 14/60 | 0 | 2 | −2 |

The per-division delta repeated in both pairs: FEQ −1 (6→5), FNE −1 (5→4),
UEQ 0 (5→5). The same two HEAD-only problems repeated in both pairs:
`FEQ/SET095+1` and `FNE/LCL660+1.015`. Every emitted proof was
`VerifiedGood`; there were no `VerifiedBad` or `Unknown` proof audits.

The controller was active in every candidate problem: pair 1 recorded 10,805
observations and 738 redirects; pair 2 recorded 10,696 observations and 745
redirects.

## Targeted 300-second replay

At the user's request, the two HEAD-only problems were rerun once at a
300-second harness limit, with one HEAD and one active-control run per problem.
Order was counterbalanced: FEQ HEAD→active, FNE active→HEAD. Strict audits used
the same corpus and a 120-second per-proof limit.

| Problem | HEAD | Active online control | Active redirects |
|---|---|---|---:|
| `FEQ/SET095+1` | Theorem, 12.560 s, `VerifiedGood` | Theorem, 24.697 s, `VerifiedGood` | 12 |
| `FNE/LCL660+1.015` | Theorem, 16.277 s, `VerifiedGood` | `GaveUp` at 298.498 s; no proof | 61 |

The FEQ result suggests that its 20-second loss was budget-sensitive, although
the active run remained slower on this replay. The FNE result is a persistent
active-control failure at the longer limit. This targeted replay is one
observation per condition and problem, not a new variance estimate.

## Qualifications and recommendation

The paired screen took about 81 minutes end-to-end. The host had 8 physical
cores but only about 81.6 GiB effective memory against the 128 GiB CASC
allowance. The local CASC answer table was absent, so `run.csv` grading verdicts
are unknown; strict proof audits, rather than those verdicts, determine the
solve counts here.

The first HEAD arm's metadata reports a dirty main checkout and ambient Rust
1.101.0 because that harness run was launched from the main workspace, which
had pre-existing untracked files. Its prover binary is hash-pinned above and
was built from HEAD with Rust 1.100.1; the later HEAD arm used a clean detached
HEAD worktree. The first-arm "binary is older than sources" warning was a
timestamp false-positive from the newly created detached worktree.

The evidence supports a no-go for the current active heuristic: it lost the
same two verified refutations in both 20-second pairs, made no unique solves,
and still failed on the FNE regression with a 300-second budget. Since active
control is opt-in, this does not establish a regression in the disabled code
path; it does not provide a case for merging or enabling the current policy.
Revise the controller and retest on held-out problems before reconsidering it.

Raw runs, audits, and detailed summaries were retained locally under
`/mnt/sdd/ab-online-search-control/experiment-20261228/`.
