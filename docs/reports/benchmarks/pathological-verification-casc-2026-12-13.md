# Pathological verification and CASC points at risk under the self-check default

**Study branch:** `study/pathological-verification-casc` (from `main` @ `db93c68`, which
includes `ed2000e` "make strict self-check the default").
**Question:** now that strict self-check is the binary default, how many CASC points
does in-run certification put at risk through pathological verification — candidates
whose kernel replay is slow, late, or queued behind a slow candidate — and what
mechanism fixes bound that loss without weakening the fail-closed default?

## TL;DR

- Recomputing the deadline simulation over the two complete local campaigns
  (CASC-30 2026-11-07 and CASC-J13 2026-11-03; 574 refutations, 572 `VerifiedGood`):
  the pre-fix coordinator was expected to lose **6 of 572 solves (1.05%)** —
  5 to deadline truncation and 1 (`LAT142-1`) to the fixed 2 s admission reserve
  rejecting a candidate that needed 48 ms. That is roughly **1 point per division
  per campaign** at current solve counts, not the ~0.5% headline of `ed2000e`
  (which used a wider 868-solve denominator including CASC-J12; see Method).
- The tail is concentrated: median verification is 21 ms, but 11 proofs (1.9%)
  take >10 s, 3 take >30 s, and one (`ALG049+1`, solve 3.7 s, verify 202.6 s in
  audit; **209 s rechecked at HEAD** with `mrs-proover --strict` on this host)
  is a 55× verify/search outlier. Verification cost is also proof-shape
  dependent: on this host a sibling strategy's 894-node `ALG049+1` proof
  certified in 13.6 s.
- Three mechanism defects made the tail worse than the kernel alone requires:
  (1) a **single FIFO certification thread**, so one pathological candidate
  blocked every later candidate until the deadline; (2) a **fixed 2 s reserve**
  that rejected candidates which would certainly have certified in time;
  (3) no cancellation of losing checkers. This branch fixes all three:
  bounded **racing** (2 concurrent isolated checkers, smallest queued proof
  first, first certified wins, losers killed and reaped) and a **size-scaled
  admission reserve** (100 ms + proof_bytes/32 MiB, capped at the configured
  2 s). Fail-closed semantics, the EPS dual track, and the `--no-self-check`
  opt-out are unchanged.
- Residual risk after the fix, on this dataset, is the 5 deadline-truncated
  solves whose candidates were discovered after the internal budget expired
  (proof extraction crossed it) or needed more kernel time than remained
  (`CSR116+39`: 3.9 s left, 8.8 s verify). Those need kernel speedups or
  proof-shape diversity, not coordinator policy. Two deliberate
  non-changes, with reasoning in §5: no raw-emission fallback near the
  deadline (CASC ranks by *acceptable* proof and can disqualify unsound
  systems), and no search-budget verification reserve (it cannot help any
  candidate: certification starts at discovery either way).

## 1. Why the default stays

CASC ranks systems by problems solved **with an acceptable proof/model**, and a
system shown unsound can be disqualified retrospectively. The strict kernel is
therefore not optional ceremony for a competition entry: raw emission risks
emitting a `VerifiedBad` proof (recent campaigns: a handful per division even
after fixes) for the sake of the ~1% deadline/reserve tail below. The EPS
harness already opts out explicitly (`invoke.sh` passes `--no-self-check` to
both EPS tracks) because satisfiability credit runs through model
certificates, a separate path; this study does not change that.

So the CASC-points question is narrower: *within* fail-closed certification,
how much of the tail is mechanism (fixable) versus kernel time (needs kernel
work)?

## 2. Method and data

Joined, per problem, `run.csv` (raw-mode solve wall time, search `elapsed_ms`,
proof nodes/bytes) with `certification/audit.csv` (`strict_status`,
`strict_time_s`) for:

| campaign | refutations | VerifiedGood | Unknown / omitted |
|---|---:|---:|---:|
| casc-30 full 2026-11-07 | 321 | 319 | 1 Unknown (`LCL894+1`), 1 proof omitted (`GEO559+1`, 72 MB) |
| casc-j13 full 2026-11-03 | 253 | 253 | 0 |

Caveats, stated once and applying throughout:

- **Clocks.** The harness runs the binary with `--time = limit−2`
  (`invoke.sh` SOFT_TIME). Archived `wall_time_s` includes startup, printing
  and teardown, so wall-based margins are pessimistic for late candidates.
  The authoritative clock for admission is the binary's own (`start_time` +
  budget); where it matters below, margins are recomputed on that clock from
  the archived per-stage stderr (`search start elapsed` + schedule
  `elapsed_ms`).
- **Audit times** (`strict_time_s`) were measured post-hoc, 4 jobs on a
  16-core host, with `--strict-time 240` (values at the cap are censored
  lower bounds). In-run isolated verification additionally stages the problem
  text and spawns a child process per candidate; for small problems that is
  tens of milliseconds, for 540k-axiom problems it is the whole verify time
  (see CSR025+5 in §4).
- **Alternates are unobservable in raw-mode archives.** Raw runs stop at the
  first refutation, so whether a sibling strategy would have produced a
  cheaper proof during a pathological certification cannot be read off the
  campaigns. It can only be measured in self-check mode (where siblings keep
  searching), which is why §6 reports a local self-check experiment.
- The CASC-J12 audit behind the `ed2000e` 868-solve simulation is not present
  locally (that campaign directory has `run.csv` only), so this study's
  denominator is the 572-solve local recomputation, not a reproduction of
  862–864/868. The two estimates are consistent once denominators and the
  reserve rule are accounted for: deadline-only loss here is 5/572 (0.87%).

## 3. Headline recomputation

A `VerifiedGood` solve is lost in-run iff
`discovery_time + verify_time > internal_budget`, with the additional pre-fix
rule `remaining_at_discovery < 2s ⇒ reject without attempting`.

| category | count | problems |
|---|---:|---|
| deadline truncation (verify does not fit) | 5 | `GEO278+1` (casc-30 FEQ), `CSR116+39` (casc-30 FNE), `LAT096-1` (both campaigns, UEQ), `SEV644+1` (casc-j13 FEQ) |
| fixed-reserve rejection (would have fit) | 1 | `LAT142-1` (casc-j13 UEQ): 1.73 s left on the coordinator clock, 0.048 s verify |
| **pre-fix expected loss** | **6 / 572 (1.05%)** | ≈1 point per division per campaign at current solve counts |
| retained with <30 s margin (at-risk tail) | 12 | incl. `ALG049+1` at +31.8 s on audit-host numbers |

Per-candidate detail (coordinator clock where available):

- `LAT096-1` (both campaigns): refutation extracted 20–33 ms **after** the
  internal budget expired (`elapsed_ms` 238018/178030 against budgets
  238000/178000). Lost before admission is even consulted; its 3.0–4.8 s
  verify (142 nodes — LAT AC replay, §4) would not have fit regardless.
- `GEO278+1`: extracted 79 ms after expiry; verify 6.7 s. Lost.
- `CSR116+39`: discovered with 3.9 s remaining; verify 8.8 s (38 771 nodes,
  10 MB proof). Lost to the deadline kill. This is the one case a
  *shorter-proof sibling* (racing) could plausibly have saved; the archive
  cannot show whether one existed.
- `SEV644+1`: discovered ≈0.1 s after expiry on the coordinator clock
  (1.37 s of clausification precedes search); verify 0.13 s. Lost by a hair
  under either clock.
- `LAT142-1`: discovered with 1.73 s remaining, verify 0.048 s. The old
  reserve rejected it sight-unseen. **Recovered by the size-scaled admission
  on this branch** (floor for its 66 KB proof ≈0.1 s).

Kernel-incompleteness losses are a separate category and are *not* counted
above: in these two campaigns they are 2/574 (the `LCL894+1` Unknown and the
72 MB omitted `GEO559+1` proof, which earns no acceptable-proof credit in
either mode). Historically that category has been larger (10% in the
2026-09-23 re-audit) than the deadline tail; it is kernel-completeness work,
not coordinator policy, and racing does not address it.

## 4. Anatomy of the tail

Verification-time distribution over the 572 `VerifiedGood` proofs:
median 0.021 s, p90 1.6 s, p95 4.8 s, p99 21 s, max 202.6 s.
64 proofs (11%) verify in >1 s, 28 (4.9%) in >5 s, 11 (1.9%) in >10 s.

| problem | solve | verify | nodes | verify/solve | character |
|---|---:|---:|---:|---:|---|
| `ALG049+1` feq | 3.7 s | 202.6 s | 6 058 | 55× | pathological per-node (≈33 ms/node) |
| `ITP019+5` feq | 17.9 s | 80.5 s | 2 536 | 4.5× | pathological per-node (≈32 ms/node) |
| `LCL660+1.020` fne | 17.5 s | 35.8 s | 19 943 | 2.0× | slow |
| `SWV486+1` feq | 142.6 s | 25.1 s | 122 553 | 0.18× | large but linear |
| `GEO340+1` feq | 163.8 s | 22.6 s | 25 153 | 0.14× | large, late solve |
| `HWV078-1` epu | 29.1 s | 21.1 s | 52 857 | 0.73× | large |

Families, by archived proof inspection:

- **`ALG049+1` / `ITP019+5` (≈32 ms/node).** Giant table-valued axioms;
  931 `cnf_transformation` + 927 `avatar_branch_refutation` nodes
  (`ALG049+1`). Per-node replay repeatedly expands/matches over the large
  source formulas. Total is a proof-shape lottery, however: locally at HEAD
  (`--workers 4`, generic schedule) a sibling strategy produced an 894-node
  proof certifying in 13.6 s, while the archived casc_feq proof needs
  ~203–209 s (audit 202.6 s; HEAD recheck 209 s single-job on a 4-core WSL
  host, `mrs-proover --strict --time 900`). Kernel-side optimisation of this
  family is the largest single recurring point at risk (the same problem
  headlines every FEQ campaign), but it is kernel work, not coordinator work;
  this branch does not attempt it.
- **LAT family (≈10–34 ms/node on tiny proofs).** `LAT096-1`: 142 nodes,
  3.0–4.8 s across both campaigns; 76 superposition + 58 demodulation
  (trace-annotated) nodes over lattice AC symbols. Small-proof latency
  matters exactly when LAT solves arrive at the deadline (`LAT096-1` twice,
  `LAT142-1` once).
- **Setup-dominated.** `CSR025+5`: 10 proof nodes, 6.6 s verify — the
  problem has ~540k axioms and verification is problem loading/lowering.
  In-run, the isolated checker re-stages and re-parses the problem for
  *every* candidate. A warm checker that stages once is the obvious follow-up
  (§7), deliberately not bundled here: process isolation (deadline kill,
  OOM containment, panic containment) is retained.
- **Large-but-linear.** `SWV486+1` (122k nodes, 30 MB, 25 s ≈ 0.2 ms/node)
  is healthy per-node; it only endangers the deadline when its solve is late.

## 5. Mechanism defects and the non-fixes

Code as of `db93c68` (`src/coordinator.rs`, `crates/mrs-search/src/strategy.rs`):

1. **FIFO head-of-line blocking.** One coordinator thread verified
   candidates strictly in arrival order (`mpsc::sync_channel(8)`), each
   blocking until its isolated checker returned. A pathological first
   candidate (discovered at 3.7 s, verify 200 s) occupied the only slot for
   the rest of the run; sibling candidates discovered meanwhile (each search
   worker yields at most one candidate, then exits; siblings keep searching
   after submitting) queued behind it and were admission-rejected or
   deadline-killed when finally reached. This converts "one strategy found
   an expensive proof" into "the run finds no certifiable proof", even when
   a cheap sibling proof exists. Unobservable in raw archives (§2);
   demonstrated live in §6.
2. **Fixed 2 s admission reserve.** `remaining < 2s ⇒ reject`, regardless of
   proof size. Cost: `LAT142-1` above. A candidate that misses the deadline
   anyway costs the same lost point whether rejected early or killed at the
   deadline, so attempting small proofs in the last 2 s is weakly dominant.
3. **No loser cancellation.** A certified winner stopped search workers but
   in-flight checkers ran to the deadline (relevant once racing exists).

Deliberate non-fixes:

- **No raw-emission fallback near the deadline.** Printing an uncertified
  `Theorem` at 239 s would recover `CSR116+39`-style points only by risking
  unacceptable/unsound proofs — the disqualification side of CASC scoring
  (§1). The expected value is negative unless the uncertified-proof rate is
  exactly zero, which the campaign history does not support.
- **No search-side verification reserve** (stopping search at
  `budget − R`): certification starts at discovery under both policies, so
  a candidate found at `budget − R` has the same `R` seconds either way.
  The reserve only deletes solves discovered inside the window. The sole
  benefit would be checker CPU contention (~1 core), which racing already
  bounds better.
- **No warm/persistent checker** (yet): staging the problem once would cut
  setup-dominated costs (`CSR025+5` class) but changes the isolation
  argument for the checker process. Listed as follow-up with its risk.

## 6. Fixes implemented on this branch

`src/coordinator.rs` (dispatcher + checker threads):

- **Racing:** up to `MAX_CONCURRENT_CERTIFIERS = 2` isolated checkers run
  concurrently; the first `Certified` wins, sets the stop flag, cancels the
  loser (killed and reaped in `wait_for_checker`, never orphaned) and joins
  all checker threads before the dispatcher exits. With a single candidate
  — the common case — behaviour is identical to before; the second slot
  only engages when ≥2 candidates exist, i.e. exactly when head-of-line
  blocking was possible. Oversubscription on an 8-core entry: 8 search +
  ≤2 checkers, and only after a worker has finished and submitted.
- **Smallest-queued-first:** freed slots start the smallest waiting proof
  (arrival tie-break). This only reorders already-queued work; a lone
  candidate still starts immediately. Proof size is a weak cost proxy
  (§4 families), but with racing it is a free tie-break, not a correctness
  or admission decision.
- **Size-scaled admission:** reserve =
  `min(configured_cap, 100ms + proof_bytes / 32 MiB)` (cap remains the
  caller's 2 s). Tiny proofs are attempted down to ~0.1 s remaining;
  32 MiB proofs must leave ~1.1 s. The deadline kill in the isolated
  checker is unchanged, so a futile attempt costs only otherwise-idle
  checker time in its final seconds.
- Cost of racing: a second checker duplicates the problem+proof load
  (setup-dominated on CSR-class problems, §4). That is bounded by the
  8-candidate/64 MiB waiting admission and only paid when ≥2 candidates
  exist; on a 128 GiB CASC allowance it is noise next to search RSS, but
  it is the reason the bound is 2 and not more.
- Telemetry: `cert_workers=2` reports the default racing bound
  (`src/main.rs`), while `--cert-reserve-worker` reports and enforces one
  checker so the reserved core is genuine; `candidates=`/`rejections=`/
  `cert_idx=` semantics are unchanged except that `cert_idx` is whichever
  candidate certified first.

Tests: new coordinator unit tests (scaled-reserve values, heap ordering,
deterministic reserve rejection via a backdated run clock, cancelled-checker
kill/reap, updated backpressure accounting); `async_certification_tests`
and `cli_telemetry` updated for the two deliberate semantic changes
(tight-budget small proofs now attempt and certify instead of
reserve-rejecting; oversubscribed runs may race, while reserve-worker runs
remain single-checker). The
`self_check=Rejected` CLI demotion path formerly manufactured via the
reserve is now covered at coordinator level (rejection telemetry) plus the
isolated-checker forged-proof test (verdict rejection).

Live behaviour (this 4-core host, release binary):

- `ALG049+1`, generic schedule, `--workers 4 --time 240` (self-check
  default): raw mode solves in 6.1 s; self-check mode emitted `Theorem`
  at 19.5 s wall — candidate 1 (894-node sibling proof, kernel 13.6 s)
  certified while siblings were still searching. Proof-shape diversity,
  exploited by not stopping at the first candidate, is worth more here
  than any queue policy.
- `ALG049+1`, `--schedule casc_feq --workers 4 --time 240` (the schedule
  family that produced the archived 202 s proof): `Theorem` at 215.6 s
  wall, kernel 207.4 s for a 6 825-node proof, 2 candidates received with
  both checker slots occupied concurrently during the run (loser cancelled
  on the win, no orphans after exit). Certified, but with only ~24 s of
  margin on this 4-core host — on CASC hardware `ALG049+1` remains a coin
  flip that kernel work (§7), not coordinator policy, has to fix.
- `socrates`, 15 repeated self-check runs with `--workers 2`: 3 pre-pass
  candidates race for 2 slots; `cert_idx=1` in 11 runs, `cert_idx=2` in 4 —
  racing is observable and the winner is legitimately schedule-dependent.
  A separate `--cert-reserve-worker` run correctly limits the coordinator to
  one checker and reports `cert_workers=1`.

## 7. Residual risk and recommendations

After this branch, the measured residual on the 572-solve dataset is
5/572 (0.87%) deadline truncation, all candidates discovered at/after the
internal budget or needing more verify time than remained. In CASC-entry
terms: expect on the order of **1 lost point per division per campaign**
(≈3 per 1 101-problem CASC-30-shaped entry, ≈0.3% of problems, ≈1% of
solves), down from ≈1.05%. The unmeasured upside is head-of-line recovery
inside self-check runs (sibling proofs racing a pathological first
candidate), which raw archives cannot quantify.

Recommended next steps, in order:

1. **Paired campaign before entry** (§11 of AGENTS.md): same build,
   `MRS_SELF_CHECK=1` vs `0` on FEQ+UEQ subsets, reporting
   `candidates/rejections/cert_kernel_ms` telemetry alongside score. Two
   randomized pairs minimum; this measures both the contention cost of
   checkers on 8 cores and sliver flips near the deadline that archives
   cannot see.
2. **Kernel profiling of the ALG/ITP family** with the archived proof
   (reproducible locally: `mrs-proover --strict` on the preserved
   `ALG049+1.s`, currently ~209 s). A `perf` profile over
   `cnf_transformation`/definition matching on table-valued axioms is the
   highest-value kernel target this study found; it recurs in every FEQ
   campaign.
3. **Warm checker staging** if setup-dominated verification (CSR-class,
   540k axioms) grows: stage problem + include snapshots once per run,
   per-candidate proof/request only, keeping per-candidate process
   isolation. Saves re-staging bytes, not re-parsing; a persistent checker
   process would save both but needs a fresh isolation argument.
4. **LAT AC replay cost** (10–34 ms/node on ≤250-node proofs): worth a
   profile; LAT late solves are exactly where verify latency converts to
   lost points.

## 8. Reproduction

```bash
# HEAD recheck of the pathological archived proof (~209 s on a 4-core WSL host)
target/release/mrs-proover --strict --time 900 \
    --problems-dir crates/mrs-bench/problems/casc-30/FEQ \
    <campaign>/certification/proofs/mrs/feq/ALG049+1.s

# Live self-check behaviour on this branch
TPTP=$PWD/crates/mrs-bench/problems/casc-30 \
  target/release/mrs --time 240 --workers 4 \
  crates/mrs-bench/problems/casc-30/FEQ/ALG049+1.p        # Theorem ~19.5 s here
TPTP=$PWD/crates/mrs-bench/problems/casc-30 \
  target/release/mrs --time 240 --workers 4 --schedule casc_feq \
  crates/mrs-bench/problems/casc-30/FEQ/ALG049+1.p        # Theorem ~215.6 s here (kernel 207.4 s)
TPTP=$PWD/crates/mrs-bench/problems/casc-30 \
  target/release/mrs --no-self-check --time 55 --workers 4 \
  crates/mrs-bench/problems/casc-30/FEQ/ALG049+1.p        # Theorem ~6.1 s here
```

Campaign join used for §3–§4: `run.csv` × `certification/audit.csv` on
`(division, problem)` for `campaign-casc30-full-W8CASCHJ1-99-20261107` and
`campaign-casc-j13-full-W8CASCHJ1-01-20261103` (local archives, not in-repo);
coordinator-clock margins from the corresponding `raw/mrs/<div>/<problem>.stderr`
stage lines. Hosts/builds for those campaigns are recorded in their
`run_meta.json`/`audit-identity.json` and in `docs/CERTIFICATION_STATUS.md`;
they are not canonical CASC hardware, and no number here is a CASC score.
