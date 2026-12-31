#!/usr/bin/env bash
# Competition-mode search and strict self-certification campaign.
#
# Thin launcher: all orchestration logic (argument/plan validation, corpus
# and TPTP-root resolution from run_meta.txt, subprocess staging, atomic
# archiving) lives in the tested Rust implementation behind
# `mrs-tools certification-campaign`
# (crates/mrs-bench/src/tooling/campaign.rs). This script only locates and
# invokes that binary through the shared tools.sh launcher.
#
# Two phases, because they have very different costs:
#
#   search  by default, run the competition entry point through
#           `mrs-starexec` with CASC time limits and hardware settings.
#           The binary defaults to strict self-check; MRS_SELF_CHECK=0
#           selects raw emission (the paired-campaign control arm).
#   audit   replay the archived proofs through the strict kernel
#           (`audit_casc_proofs --checks strict`) and summarise the outcome
#           per division with a reason histogram.
#
# The reason histogram is the point: "18 demodulation steps could not be
# replayed" is actionable, "certification is 89%" is not.
#
# By default this selects `--systems mrs-starexec` and `--casc-times`. Use
# `--systems mrs` with `--schedule` or `--portfolio` for local portfolio
# experiments; those are not the competition entry-point measurement.
#
# Usage:
#   crates/mrs-bench/certification_campaign.sh <casc-args...>
#
# For a pinned local corpus, `--manifest-out FILE` to `casc.sh` writes the
# division/name inventory without running any systems. Pass that inventory as
# `--subset FILE` here to run only a selected set; the campaign audits exactly
# the names resolved by phase 1.
#
# `--audit-only RUN_DIR` skips the search and audits a run directory that
# already exists. Phase 1 is the expensive half (every problem, full wall
# clock); re-running a campaign to reach the audit repeats all of it.
#
# `--portfolio IDS` selects one base strategy per portfolio worker (IDs 1..15)
# when using the local `mrs` adapter.
# It is checked against `MRS_WORKERS` (default 8), except EPS with certification
# enabled, where one base slot is reserved for the certifier and the portfolio
# needs `MRS_WORKERS-1` IDs. An explicit portfolio cannot cover EPS and other
# divisions in one campaign; split the divisions. `--schedule NAME` remains the
# `casc.sh` option for selecting a named schedule. `MRS_SHARED_POOL_INTERVAL`
# is inherited (default 0); 0 disables cross-strategy equality sharing.
#
# Every successful run archives its complete output directory as a sibling
# `<output>.tar.bz2` by default. Pass `--archive-format tar.gz` to produce a
# gzip archive instead. `--audit-only` archives the audited run directory too.
#
# Examples:
#   # Default: competition entry point, CASC limits, 8 workers, one job.
#   crates/mrs-bench/certification_campaign.sh \
#       --edition casc-j13 --divisions fne,feq,ueq \
#       --output results/cert-j13
#   TPTP=/data/TPTP-v10.0.0 CASC_PROBLEMS_ROOT=/data/TPTP-v10.0.0 MRS_PREPHASE=0 \
#   crates/mrs-bench/certification_campaign.sh \
#       --edition tptp-v10-candidates --systems mrs --divisions feq \
#       --subset /data/subsets/all_casc_feq.list --archive-format tar.gz \
#       --output results/cert-tptp-v10-feq
#
#   # Explicit local portfolio experiment (not the competition entry point).
#   MRS_WORKERS=8 MRS_SHARED_POOL_INTERVAL=0 \
#   crates/mrs-bench/certification_campaign.sh \
#       --edition casc-30 --systems mrs --divisions feq --portfolio 12,11,10,6,8,1,4,13 \
#       --time-feq 240 --jobs 1 --output results/coop-feq-no-sharing
#   crates/mrs-bench/certification_campaign.sh --audit-only results/cert-j13
#
# Environment:
#   MRS_WORKERS             worker count for mrs (default 8)
#   MRS_HARDWARE            hardware profile (default casc)
#   MRS_PORTFOLIO           explicit portfolio (alternative to --portfolio)
#   MRS_EPS_CERTIFY         EPS certification track toggle (default 1)
#   MRS_SHARED_POOL_INTERVAL equality-sharing poll interval (default 0)
#   MRS_PROOF_BYTES_LIMIT   proof bytes limit (default 32MB)
#   MRS_SELF_CHECK          0 selects raw emission in phase 1 (default: on)
#   CERT_STRICT_TIME        per-proof kernel budget   (default 240)
#   CERT_JOBS               audit parallelism        (default 4)
#   CERT_OUT                report directory         (default <output>/certification)

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=tools.sh
source "${SCRIPT_DIR}/tools.sh"

mrs_tools certification-campaign "$@"
