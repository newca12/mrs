#!/usr/bin/env bash
# crates/mrs-bench/run_strategy_sweep.sh
#
# Run all mrs strategies (s01–s15) as independent "systems" on a set of
# CASC problems and produce a diagnostic solo-coverage run.csv. EPS entries
# invoke the bounded ordered certifier, but EPS is excluded from portfolio
# set-cover promotion by AGENTS.md §11. Other divisions use ordinary search.
# This is useful for strategy profiling, but it does not model the cooperative
# shared-pool portfolio used by competition runs.
#
# This is the first step in the per-division portfolio optimisation workflow:
#
#   Step 1 — Generate per-strategy coverage data (this script):
#     ./crates/mrs-bench/run_strategy_sweep.sh --divisions fne --time 30
#
#   Step 2 — Optional solo diagnostic set cover (not final portfolio scoring):
#     ./target/release/greedy_set_cover results/.../run.csv 8 --division fne
#
#   Step 3 — Compare with the generic casc portfolio:
#     casc.sh --systems mrs --divisions fne --casc-times ...
#
#   Step 4 — Test any candidate cooperatively; never promote a solo greedy union.
#            See AGENTS.md §11 for the paired strict-audit decision rule.
#
# Usage:
#   run_strategy_sweep.sh [OPTIONS]
#
# Options are forwarded to casc.sh.  The --systems argument is fixed to
# mrs-s01 through mrs-s15 and must not be specified separately.
#
# Example:
#   # FNE at 30 s, 4 parallel jobs:
#   ./crates/mrs-bench/run_strategy_sweep.sh \
#       --divisions fne --time 30 --jobs 4
#
#   # All main divisions at CASC times (EPS rows use --certify-ordered):
#   ./crates/mrs-bench/run_strategy_sweep.sh \
#       --divisions fne,feq,ueq,eps --casc-times --jobs 4
#
# The output directory is printed at the end; pass its run.csv to
# greedy_set_cover.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Build the strategy system list (s01..s15)
SYSTEMS=$(seq 1 15 | awk '{printf "mrs-s%02d%s", $1, (NR<15?",":"")}')

# Solo sweeps measure raw per-strategy coverage; strict kernel yield is
# measured separately by certification campaigns. Opt out of the binary's
# self-check default unless the caller explicitly sets MRS_SELF_CHECK.
export MRS_SELF_CHECK="${MRS_SELF_CHECK:-0}"

exec bash "${SCRIPT_DIR}/casc.sh" --systems "${SYSTEMS}" "$@"
