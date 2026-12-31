#!/usr/bin/env bash
# crates/mrs-bench/systems/mrs-strategy/invoke.sh
#
# Parametric single-strategy mrs invocation for per-strategy benchmarking.
#
# The strategy number is embedded in the system name passed by casc.sh.
# Name the system "mrs-s01" through "mrs-s15" and this script derives
# `--strategy N` from the division-specific CASC schedule.
#
# Usage (via casc.sh):
#   casc.sh --systems mrs-s01,mrs-s02,...,mrs-s15 --divisions fne --time 30 ...
#
# The resulting run.csv has each strategy as a distinct "system" column value,
# which greedy_set_cover can use directly:
#   greedy_set_cover run.csv 8 --division fne
#
# Usage (direct):
#   invoke.sh <problem_path> <time_limit_secs>
#
# Writes all output to stdout; exits with any code.
set -euo pipefail

PROBLEM="${1:?Usage: invoke.sh <problem_path> <time_limit_secs>}"
TIME_LIMIT="${2:?Usage: invoke.sh <problem_path> <time_limit_secs>}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/../../../.." && pwd)"

BINARY="${MRS_BINARY:-${WORKSPACE_ROOT}/target/release/mrs}"
if [[ ! -x "${BINARY}" ]]; then
    echo "% SZS status Error (mrs binary not found; run: cargo build --release)"
    exit 1
fi

# Derive strategy number from the name of this script's parent directory.
# casc.sh invokes systems/<system>/invoke.sh, so the directory name IS the system name.
# Expected format: mrs-sNN  (e.g. mrs-s01, mrs-s10, mrs-s15)
SYSTEM_NAME="$(basename "${SCRIPT_DIR}")"
STRATEGY_NUM="${SYSTEM_NAME##mrs-s}"  # strip leading "mrs-s"
# Strip leading zeros so e.g. "01" becomes "1" (shell arithmetic)
STRATEGY_NUM="${STRATEGY_NUM#0}"

# Validate: must be a number in [1..15]
if ! [[ "${STRATEGY_NUM}" =~ ^[0-9]+$ ]] || (( STRATEGY_NUM < 1 || STRATEGY_NUM > 15 )); then
    echo "% SZS status Error (mrs-strategy: cannot determine strategy number from directory '${SYSTEM_NAME}')"
    exit 1
fi

# Set TPTP root so %include directives resolve.
# Prefer an already-set TPTP env var; otherwise derive the root from the
# problem path (first ancestor containing Axioms/); last resort is the
# CASC-30 extracted archive.
if [[ -z "${TPTP:-}" ]]; then
    _tptp_dir="$(cd "$(dirname "${PROBLEM}")" 2>/dev/null && pwd || true)"
    while [[ -n "${_tptp_dir}" && "${_tptp_dir}" != "/" ]]; do
        if [[ -d "${_tptp_dir}/Axioms" ]]; then
            export TPTP="${_tptp_dir}"
            break
        fi
        _tptp_dir="$(dirname "${_tptp_dir}")"
    done
fi
if [[ -z "${TPTP:-}" ]]; then
    export TPTP="${SCRIPT_DIR}/../../problems/casc-30"
fi

# Run the exact base strategy from the CASC division schedule supplied by the
# harness (or inferred from the path for direct invocations). This is different
# from MRS_SINGLE_STRATEGY, which selects from the generic default schedule.
if [[ -n "${CASC_DIVISION:-}" ]]; then
    DIVISION="${CASC_DIVISION}"
else
    DIVISION=$(basename "$(dirname "${PROBLEM}")")
    if [[ "${DIVISION,,}" == *problemfiles ]]; then
        DIVISION=$(basename "$(dirname "$(dirname "${PROBLEM}")")")
    fi
fi
DIV_LOWER="${DIVISION,,}"
case "${DIV_LOWER}" in
    feq|fne|ueq|epr|eps|epu|icu) SCHEDULE="casc_${DIV_LOWER}" ;;
    *) SCHEDULE="casc" ;;
esac

# EPS solo-strategy measurements use the bounded ordered certifier for every
# strategy ID. This makes the EPS greedy set-cover input count only positive
# Satisfiable results certified for the full instance. Other divisions retain
# the ordinary strategy-sweep behavior.
CERTIFY_ARGS=()
if [[ "${DIV_LOWER}" == "eps" ]]; then
    CERTIFY_ARGS+=(--certify-ordered)
fi

exec "${BINARY}" --time "${TIME_LIMIT}" --workers 1 \
    --schedule "${SCHEDULE}" --strategy "${STRATEGY_NUM}" \
    "${CERTIFY_ARGS[@]+"${CERTIFY_ARGS[@]}"}" "${PROBLEM}"
