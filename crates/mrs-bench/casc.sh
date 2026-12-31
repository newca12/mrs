#!/usr/bin/env bash
# crates/mrs-bench/casc.sh
# Run a CASC benchmark: invoke each registered system on each selected problem,
# collect SZS status + wall time, and write a CSV.
#
# Usage:
#   crates/mrs-bench/casc.sh [OPTIONS]
#
# Options:
#   --edition     <name>         Competition edition directory (default: casc-30)
#   --systems     <s1,s2,...>    Comma-separated system names (default: all in
#                                crates/mrs-bench/systems/ EXCEPT `reference`)
#   --divisions   <d1,d2,...>    Comma-separated division names
#                                (default: fne,feq,epu,eps,ueq,icu; historical
#                                CASC-J12 and CASC-29 default to all divisions)
#   --time        <secs>         Per-problem time limit for ALL divisions (default: 120)
#                                Overridden per-division by --casc-times or --time-DIV.
#   --schedule    <name>         Override the mrs named schedule (default: infer
#                                casc_<division> in systems/mrs/invoke.sh)
#   --casc-times                 Use official per-edition times:
#                                  fne/feq/ueq → 240s, eps/epu → 120s,
#                                  icu → 480s, slh → 15s
#                                CASC-J13: fne/feq/ueq/fnn/fnq/tne/teq/prv → 180s
#                                CASC-J12/CASC-29: TPTP theorem/non-theorem
#                                divisions → 180s, slh → 30s (CPU budget
#                                approximated as wall time; see metadata),
#                                CASC-J12 icu → 600s
#                                (overrides --time for the named divisions)
#   --time-DIV    <secs>         Override time limit for a specific division, e.g.
#                                --time-feq 120  --time-ueq 240
#                                (takes precedence over both --time and --casc-times)
#   --sanity-check               Run dual_run_sanity_check on division canaries
#                                before starting benchmark; aborts if any invariant fails.
#   --jobs        <N>            Parallel jobs (default: 1)
#   --output      <dir>          Output directory
#                                (default: crates/mrs-bench/results/<edition>/TIMESTAMP)
#   --subset      <file>         Restrict the run to the problems named in
#                                <file>, one per line. Blank lines and lines
#                                starting with '#' are ignored; a line may be a
#                                bare problem name or "<DIVISION>/<problem>".
#                                Names not present in the division are reported
#                                and skipped. The default run remains exhaustive.
#   --subset-list-out <file>     Write the subset of names that actually
#                                resolved, for feeding back into --subset.
#   --allow-empty-subset         Treat a zero-entry subset as an intentional
#                                zero-job run; unmatched nonempty subset names
#                                still fail.
#   --manifest-out <file>        Write all benchmark-list entries that resolved
#                                to an existing problem path, before subset
#                                filtering. Useful for generating subsets from a
#                                complete local edition without running systems.
#
# Environment:
#   CASC_PROBLEMS_ROOT  Override the problem corpus root (default:
#                       crates/mrs-bench/problems/<edition>). Division
#                       discovery accepts both EPS/ and Problems/EPS/ layouts.
#                       For --subset runs, a recognized full TPTP root may also
#                       use its native Problems/<domain>/<id>.p layout. That
#                       mode requires qualified DIVISION/problem entries when
#                       more than one CASC division is selected.
#                       TPTP defaults to this root for %include resolution;
#                       for CASC-J12, set TPTP separately to the full
#                       TPTP-v9.0.0 root while keeping this pointed at the
#                       official obfuscated selected-problem archive. setup.sh
#                       installs CASC-29 at the canonical root; externally supplied
#                       nested Problems/ trees remain accepted.
#   CASC_ANSWERS_FILE   Override the reference-answers TSV (default:
#                       systems/reference/answers_<edition>.tsv, fallback
#                       answers.tsv). Needed when the corpus root holds
#                       problems the shipped answers files do not cover.
#   MRS_HARDWARE        Hardware profile for the prover (default: adaptive).
#                       casc       exactly a CASC entry: 8 workers, 128 GB
#                                 allowance, never auto-adapted. The honest
#                                 setting for anything meant to be compared
#                                 against CASC numbers.
#                       casc-sim   simulate that entry on this host: same workers
#                                 and allowance, CPU set pinned to 8 physical
#                                 cores, address space capped, and the wall clock
#                                 extended past the CASC limit so a memory-bound
#                                 failure surfaces instead of reading as a
#                                 timeout. Use when the host is not the
#                                 competition machine.
#                       adaptive   fit the host (default).
#                       Concurrent jobs in casc-sim all pin to the same 8 cores,
#                       so --jobs N behaves like N problems sharing one CASC
#                       machine -- which is what the W8J2 runs did.
#   MRS_MAX_MEMORY_MB   Explicit per-run memory ceiling; in EPS dual-search mode
#                       this total is divided across the certifier and portfolio.
#   MRS_SIM_TIME_FACTOR casc-sim wall-clock multiplier (default 2); 0 means
#                       continue until a resource cap.
#
# Output:
#   <output>/run.csv    — one row per (problem, system)
#   <output>/run.log    — harness stderr
#
# CSV schema: edition,division,problem,system,timeout,szs_status,expected,verdict,wall_time_s,peak_memory_mb,failure_detail,processed_per_s,raw_stdout_path,raw_stderr_path,raw_stdout_sha256,raw_stderr_sha256
#   verdict ∈ {ok, ko, unknown}
#     ok      — system status agrees with the reference answer
#     ko      — system status disagrees with the reference answer
#     unknown — system gave up / timed out, or no reference answer exists
#
# Requires: bash >= 4, bc, timeout (GNU coreutils), Cargo/Rust if mrs_tools is not built.
# For --jobs > 1 also requires: GNU parallel OR xargs -P
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "${SCRIPT_DIR}/tools.sh"
mrs_tools --help >/dev/null

# ---------- defaults ----------
EDITION="casc-30"
SYSTEMS=""          # empty = auto-discover
DIVISIONS="fne,feq,epu,eps,ueq,icu"
DIVISIONS_EXPLICIT=0
TIME_LIMIT=120      # global fallback (seconds)
JOBS=1
OUTPUT=""
USE_CASC_TIMES=0    # 0 = use TIME_LIMIT for all; 1 = use edition official times
RUN_SANITY_CHECK=0  # 1 = run pre-flight dual_run_sanity_check on canaries
SUBSET_FILE=""      # optional path to a newline-separated problem subset
SUBSET_LIST_OUT=""  # optional path to write the resolved subset back out
ALLOW_EMPTY_SUBSET=0 # internal campaigns may preserve an intentional empty selection
MANIFEST_OUT=""     # optional full set of paths resolved from division lists

# Official CASC-30 wall-clock time limits per division (seconds).
# SLH is CPU-time limited but we approximate with wall clock here.
declare -A CASC30_TIMES=(
    [fne]=240   # FOF, no equality
    [feq]=240   # FOF, with equality
    [eps]=120   # EPR, satisfiable
    [epu]=120   # EPR, unsatisfiable
    [ueq]=240   # unit equality
    [icu]=480   # ICU
    [slh]=15    # SLH (CPU time at competition; wall clock approximation here)
    [tne]=240   # THF, no equality
    [teq]=240   # THF, with equality
    [tfi]=120   # TFA, integer arithmetic
    [tfe]=120   # TFA, real arithmetic
    [tfn]=120   # TFN (typed first-order non-theorems)
)

# Official CASC-J13 wall-clock time limits per division (seconds).
declare -A CASCJ13_TIMES=(
    [fne]=180   # FOF, no equality
    [feq]=180   # FOF, with equality
    [ueq]=180   # unit equality
    [fnn]=180   # FNT, no equality
    [fnq]=180   # FNT, with equality
    [tne]=180   # THF, no equality
    [teq]=180   # THF, with equality
    [prv]=180   # PRV
)

# Official CASC-J12 limits. SLH is CPU-time limited by the competition, while
# casc.sh currently enforces wall time. Its 30-second value is therefore an
# explicit wall-time proxy, not a faithful reproduction of the SLH limit.
declare -A CASCJ12_TIMES=(
    [tne]=180   # THF, no equality
    [teq]=180   # THF, with equality
    [tfi]=180   # TFA, integer arithmetic
    [tfe]=180   # TFA, real arithmetic
    [tfn]=180   # typed first-order non-theorems
    [fne]=180   # FOF, no equality
    [feq]=180   # FOF, with equality
    [ueq]=180   # unit equality
    [slh]=30    # SLH CPU-time budget; wall-time proxy only
    [icu]=600   # ICU
)

# CASC-29 used the same 180-second theorem/counter-theorem budget shape as the
# following CASC-J12 edition. SLH's CPU limit is represented by a wall-time proxy
# for the same reason documented above.
declare -A CASC29_TIMES=(
    [tne]=180   # THF, no equality
    [teq]=180   # THF, with equality
    [tfi]=180   # TFA, integer arithmetic
    [tfe]=180   # TFA, real arithmetic
    [tfn]=180   # typed first-order non-theorems
    [fne]=180   # FOF, no equality
    [feq]=180   # FOF, with equality
    [fnn]=180   # FOF non-theorems, no equality
    [fnq]=180   # FOF non-theorems, with equality
    [ueq]=180   # unit equality
    [slh]=30    # SLH CPU-time budget; wall-time proxy only
)

# Per-division overrides set via --time-DIV flags; populated during arg parsing.
declare -A DIV_OVERRIDE=()

# ---------- arg parsing ----------
while [[ $# -gt 0 ]]; do
    case "$1" in
        --edition)    EDITION="$2";    shift 2 ;;
        --systems)    SYSTEMS="$2";    shift 2 ;;
        --divisions)  DIVISIONS="$2"; DIVISIONS_EXPLICIT=1; shift 2 ;;
        --time)       TIME_LIMIT="$2"; shift 2 ;;
        --schedule)   MRS_SCHEDULE="$2"; export MRS_SCHEDULE; shift 2 ;;
        --casc-times) USE_CASC_TIMES=1; shift ;;
        --sanity-check) RUN_SANITY_CHECK=1; shift ;;
        --jobs)       JOBS="$2";       shift 2 ;;
        --output)     OUTPUT="$2";     shift 2 ;;
        --subset)    SUBSET_FILE="$2"; shift 2 ;;
        --subset-list-out) SUBSET_LIST_OUT="$2"; shift 2 ;;
        --allow-empty-subset) ALLOW_EMPTY_SUBSET=1; shift ;;
        --manifest-out) MANIFEST_OUT="$2"; shift 2 ;;
        --time-*)
            # --time-DIV N  e.g. --time-feq 240
            div_key="${1#--time-}"   # strip "--time-"
            DIV_OVERRIDE["${div_key}"]="$2"
            shift 2
            ;;
        *) echo "Unknown argument: $1" >&2; exit 1 ;;
    esac
done

# Historical rosters differ from CASC-30. Keep the legacy CASC-30 default for
# existing users, but make edition-only historical runs cover every selected
# division rather than silently benchmarking the wrong EPR portfolio.
if [[ "${DIVISIONS_EXPLICIT}" -eq 0 ]]; then
    case "${EDITION}" in
        casc-j12)
            DIVISIONS="tne,teq,tfi,tfe,tfn,fne,feq,ueq,slh,icu"
            ;;
        casc-29)
            DIVISIONS="tne,teq,tfi,tfe,tfn,fne,feq,fnn,fnq,ueq,slh"
            ;;
    esac
fi

SLH_CPU_APPROXIMATED=false
J12_SLH_CPU_APPROXIMATED=false
if [[ ( "${EDITION}" == "casc-j12" || "${EDITION}" == "casc-29" ) && ",${DIVISIONS,,}," == *,slh,* ]]; then
    SLH_CPU_APPROXIMATED=true
    if [[ "${EDITION}" == "casc-j12" ]]; then
        J12_SLH_CPU_APPROXIMATED=true
    fi
fi

# The selected J12 problems are obfuscated and may include TPTP axiom files.
# Refuse to benchmark against a missing or newer-by-default include root: a
# partial input can still produce misleading coverage numbers.
if [[ "${EDITION}" == "casc-j12" ]]; then
    if [[ -z "${TPTP:-}" ]]; then
        echo "CASC-J12 requires TPTP to point at the full TPTP-v9.0.0 root (with Problems/ and Axioms/)." >&2
        echo "Set TPTP=/path/to/TPTP-v9.0.0 and retry." >&2
        exit 2
    fi
    if [[ ! -d "${TPTP}/Problems" || ! -d "${TPTP}/Axioms" ]]; then
        echo "Invalid TPTP root for CASC-J12: ${TPTP}" >&2
        echo "Expected the full TPTP-v9.0.0 tree with Problems/ and Axioms/." >&2
        exit 2
    fi
fi

# ---------- resolve per-division time limit ----------
# Priority (highest to lowest):
#   1. --time-DIV N  (explicit per-division override)
#   2. --casc-times  (official per-edition limits for the active edition)
#   3. --time N      (global fallback)
div_time() {
    local div="$1"
    if [[ -n "${DIV_OVERRIDE[${div}]+x}" ]]; then
        echo "${DIV_OVERRIDE[${div}]}"
    elif [[ "${USE_CASC_TIMES}" -eq 1 ]]; then
        case "${EDITION}" in
            casc-j12)
                if [[ -n "${CASCJ12_TIMES[${div}]+x}" ]]; then
                    echo "${CASCJ12_TIMES[${div}]}"
                else
                    echo "${TIME_LIMIT}"
                fi
                ;;
            casc-j13)
                if [[ -n "${CASCJ13_TIMES[${div}]+x}" ]]; then
                    echo "${CASCJ13_TIMES[${div}]}"
                else
                    echo "${TIME_LIMIT}"
                fi
                ;;
            casc-29)
                if [[ -n "${CASC29_TIMES[${div}]+x}" ]]; then
                    echo "${CASC29_TIMES[${div}]}"
                else
                    echo "${TIME_LIMIT}"
                fi
                ;;
            *)
                if [[ -n "${CASC30_TIMES[${div}]+x}" ]]; then
                    echo "${CASC30_TIMES[${div}]}"
                else
                    echo "${TIME_LIMIT}"
                fi
                ;;
        esac
    else
        echo "${TIME_LIMIT}"
    fi
}
TIMESTAMP="$(date +%Y%m%d_%H%M%S)"
if [[ -z "${OUTPUT}" ]]; then
    OUTPUT="${SCRIPT_DIR}/results/${EDITION}/${TIMESTAMP}"
fi
if [[ "${OUTPUT}" != /* ]]; then
    OUTPUT="${PWD}/${OUTPUT}"
fi
if [[ -n "${SUBSET_FILE}" && "${SUBSET_FILE}" != /* ]]; then
    SUBSET_FILE="${PWD}/${SUBSET_FILE}"
fi
if [[ -n "${SUBSET_LIST_OUT}" && "${SUBSET_LIST_OUT}" != /* ]]; then
    SUBSET_LIST_OUT="${PWD}/${SUBSET_LIST_OUT}"
fi
if [[ -n "${MANIFEST_OUT}" && "${MANIFEST_OUT}" != /* ]]; then
    MANIFEST_OUT="${PWD}/${MANIFEST_OUT}"
fi
mkdir -p "${OUTPUT}"
# A run directory is a write-once artifact. Refuse to overwrite an existing
# run, and atomically claim an empty/new directory so concurrent invocations
# cannot both truncate run.csv or overwrite each other's raw artifacts.
if [[ -n "$(ls -A -- "${OUTPUT}")" ]]; then
    echo "Output directory is not empty: ${OUTPUT}" >&2
    echo "Choose a new --output directory; benchmark runs are never overwritten." >&2
    exit 2
fi
if ! mkdir "${OUTPUT}/.mrs-casc-lock" 2>/dev/null; then
    echo "Output directory is already claimed by another run: ${OUTPUT}" >&2
    exit 2
fi
trap 'rmdir "${OUTPUT}/.mrs-casc-lock" 2>/dev/null || true' EXIT
RAW_ROOT="${OUTPUT}/raw"
mkdir -p "${RAW_ROOT}"

if ! command -v sha256sum >/dev/null 2>&1; then
    echo "sha256sum is required to archive benchmark artifacts." >&2
    exit 1
fi

RUN_ID="mrs_bench_${TIMESTAMP}_$(head -c 4 /dev/urandom 2>/dev/null | xxd -p 2>/dev/null || od -N 4 -t x4 /dev/urandom 2>/dev/null | head -n1 | awk '{print $2}' || echo $$)"
GIT_COMMIT="$(git rev-parse HEAD 2>/dev/null || echo "unknown")"
GIT_BRANCH="$(git rev-parse --abbrev-ref HEAD 2>/dev/null || echo "unknown")"
GIT_DIRTY="$(git status --porcelain 2>/dev/null | grep -q . && echo "true" || echo "false")"
CPU_MODEL="$(lscpu 2>/dev/null | awk -F: '$1 == "Model name" { sub(/^[ \t]*/, "", $2); print $2; exit }')"
if [[ -z "${CPU_MODEL}" ]]; then
    CPU_MODEL="$(grep -m1 "model name" /proc/cpuinfo 2>/dev/null | cut -d: -f2 | xargs || true)"
fi
CPU_MODEL="${CPU_MODEL:-unknown}"
CPU_CORES="$(nproc 2>/dev/null || echo "8")"
KERNEL_VER="$(uname -r 2>/dev/null || echo "unknown")"
HOSTNAME_STR="$(hostname 2>/dev/null || echo "unknown")"
TOTAL_RAM_MB="$(free -m 2>/dev/null | awk '/^Mem:/{print $2}' || echo "0")"
RUSTC_VER="$(rustc --version 2>/dev/null || /home/fr22192/.cargo/bin/rustc --version 2>/dev/null || echo "unknown")"
MRS_BIN="${MRS_BINARY:-${SCRIPT_DIR}/../../target/release/mrs}"
if command -v realpath >/dev/null 2>&1; then
    MRS_BIN="$(realpath -m "${MRS_BIN}")"
fi
MRS_BIN_SHA256="unknown"

# Record every MRS_* variable in the run's own metadata.
#
# These knobs change what the prover does: MRS_CONDENSED_DETACHMENT and its
# bounds, MRS_SHARED_POOL_INTERVAL, MRS_SINGLE_STRATEGY, MRS_PORTFOLIO,
# MRS_EPR_MODEL, MRS_WORKERS, MRS_HARDWARE. A run that does not record them
# cannot be told apart from a run with them set, which is exactly the ambiguity
# that made the 2026-10-01 FNE condensed/ref pair unreadable: the two arms shared
# a commit and a binary sha, and the only evidence of the on/off state was a ~1 s
# shift in mrs's own elapsed_ms that had to be inferred from the raw stderr.
#
# Recording the whole MRS_ prefix rather than a hand-picked list is deliberate:
# a new knob is self-documenting from the day it lands, instead of becoming
# invisible until someone remembers to add it here.
MRS_ENV_JSON=""
while IFS='=' read -r mrskey mrsval; do
    [[ -z "${mrskey}" ]] && continue
    # JSON-escape backslash and double quote; no other escaping is needed for
    # the numeric sizes, schedule names and paths these variables carry.
    mrsval="${mrsval//\\/\\\\}"
    mrsval="${mrsval//\"/\\\"}"
    MRS_ENV_JSON+="${MRS_ENV_JSON:+,$'\n'    }\"${mrskey}\": \"${mrsval}\""
done < <(env | grep '^MRS_' | sort || true)
if [[ -z "${MRS_ENV_JSON}" ]]; then
    MRS_ENV_JSON_JSON='{}'
else
    MRS_ENV_JSON_JSON="{
    ${MRS_ENV_JSON}
  }"
fi

cat <<EOF > "${OUTPUT}/run_meta.json"
{
  "run_id": "${RUN_ID}",
  "timestamp": "${TIMESTAMP}",
  "git_commit": "${GIT_COMMIT}",
  "git_branch": "${GIT_BRANCH}",
  "git_dirty": ${GIT_DIRTY},
  "binary_path": "${MRS_BIN}",
  "binary_sha256": "${MRS_BIN_SHA256}",
  "edition": "${EDITION}",
  "systems": "${SYSTEMS:-all}",
  "divisions": "${DIVISIONS:-all}",
  "jobs": ${JOBS},
  "default_time_limit": ${TIME_LIMIT},
  "use_casc_times": ${USE_CASC_TIMES},
  "slh_cpu_limit_approximated_as_wall": ${SLH_CPU_APPROXIMATED},
  "j12_slh_cpu_limit_approximated_as_wall": ${J12_SLH_CPU_APPROXIMATED},
  "prover_env": ${MRS_ENV_JSON_JSON},
  "host": {
    "hostname": "${HOSTNAME_STR}",
    "kernel": "${KERNEL_VER}",
    "cpu_model": "${CPU_MODEL}",
    "cpu_cores": ${CPU_CORES},
    "memory_mb": ${TOTAL_RAM_MB}
  },
  "toolchain": {
    "rustc": "${RUSTC_VER}"
  }
}
EOF

# Hash the resolved executable immediately before the run starts. This makes
# run_meta identify the exact artifact available to the worker invocation, not
# merely the file state from initial harness setup.
if [[ -f "${MRS_BIN}" && -r "${MRS_BIN}" ]]; then
    MRS_BIN_SHA256="$(sha256sum "${MRS_BIN}" | awk '{print $1}')"
    mrs_tools record-binary-hash "${OUTPUT}/run_meta.json" "${MRS_BIN_SHA256}"
fi
export CASC_EXPECTED_BINARY_SHA256="${MRS_BIN_SHA256}"

# Redirect harness stderr to run.log (tee so it still shows on terminal)
exec 2> >(tee -a "${OUTPUT}/run.log" >&2)

PROBLEMS_DIR="${CASC_PROBLEMS_ROOT:-${SCRIPT_DIR}/problems/${EDITION}}"
if [[ -d "${PROBLEMS_DIR}" ]]; then
    PROBLEMS_DIR="$(cd "${PROBLEMS_DIR}" && pwd -P)"
fi
LISTS_DIR="${PROBLEMS_DIR}/lists"
PROBLEMS_ROOT="${PROBLEMS_DIR}"

# Set TPTP so %include directives resolve (can be overridden by caller).
# Some historical archives keep the Axioms/ tree below Problems/; competitors
# receiving only the TPTP root need that inner directory, not the edition root.
if [[ -z "${TPTP:-}" ]]; then
    if [[ -d "${PROBLEMS_DIR}/Axioms" ]]; then
        export TPTP="${PROBLEMS_DIR}"
    elif [[ -d "${PROBLEMS_DIR}/Problems/Axioms" ]]; then
        export TPTP="${PROBLEMS_DIR}/Problems"
    else
        export TPTP="${PROBLEMS_DIR}"
    fi
fi

# A full TPTP distribution organizes files by native domain (Problems/GRP,
# Problems/HWV, ...), not by CASC division. Enable direct domain lookup only for
# a recognizable full-library root, and only subset runs can use this layout:
# an exhaustive CASC division roster cannot be inferred from native domains.
TPTP_DOMAIN_ROOT=""
TPTP_DOMAIN_DIRS=()
if [[ -d "${PROBLEMS_ROOT}/Problems" && -d "${PROBLEMS_ROOT}/Axioms" ]] \
   && { [[ -d "${PROBLEMS_ROOT}/Scripts" ]] \
        || [[ -d "${PROBLEMS_ROOT}/TPTP2X" ]] \
        || [[ -d "${PROBLEMS_ROOT}/Generators" ]]; }; then
    TPTP_DOMAIN_ROOT="${PROBLEMS_ROOT}/Problems"
    shopt -s nullglob
    _tptp_domain_paths=("${TPTP_DOMAIN_ROOT}"/*/)
    shopt -u nullglob
    if ((${#_tptp_domain_paths[@]} > 0)); then
        mapfile -t TPTP_DOMAIN_DIRS < <(printf '%s\n' "${_tptp_domain_paths[@]%/}" | LC_ALL=C sort)
    else
        TPTP_DOMAIN_ROOT=""
    fi
    unset _tptp_domain_paths
fi

# Fail fast when the corpus uses Axioms/ includes but no include root has
# an Axioms/ directory.  A Problems-only copy (e.g. a filtered subset that
# copied only *.p files) otherwise records every include-dependent problem
# — the whole HEN domain except HEN010-10 — as an instant GaveUp on a
# 1-clause truncation, which reads as prover coverage loss in run.csv.
# Resolution mirrors mrs: $TPTP first, then an ancestor of the problem
# file that contains Axioms/.
if [[ ! -d "${TPTP}/Axioms" ]]; then
    _include_sample="$(grep -rl --include='*.p' -m1 "include('Axioms/" "${PROBLEMS_DIR}" 2>/dev/null | head -n 1 || true)"
    if [[ -n "${_include_sample}" ]]; then
        _sample_dir="$(dirname "${_include_sample}")"
        _include_resolved=0
        while true; do
            if [[ -d "${_sample_dir}/Axioms" ]]; then
                _include_resolved=1
                break
            fi
            [[ "${_sample_dir}" == "/" ]] && break
            _sample_dir="$(dirname "${_sample_dir}")"
        done
        if [[ "${_include_resolved}" -eq 0 ]]; then
            echo "Problems under ${PROBLEMS_DIR} use Axioms/ includes, but no include root contains Axioms/ (TPTP=${TPTP})." >&2
            echo "Run $(dirname "${BASH_SOURCE[0]}")/setup.sh for this edition, or set TPTP to the full TPTP library root, and retry." >&2
            exit 2
        fi
    fi
    unset _include_sample _sample_dir _include_resolved
fi

# ---------- optional pre-flight dual-run canary sanity check ----------
if [[ "${RUN_SANITY_CHECK}" -eq 1 ]]; then
    echo "Running pre-flight canary dual-run sanity check..."
    "${SCRIPT_DIR}/dual_run_sanity_check.sh" --canaries --time 5
    echo "Pre-flight sanity check passed."
fi

# ---------- discover systems ----------
# `reference` is a stub system (it just echoes the TPTP-library answer);
# scheduling it as a benchmark target wastes a run slot per problem and
# clutters results with rows whose verdict is tautologically correct.
# Skip it during auto-discovery. Users who explicitly pass
# `--systems reference` still get it (handy for verifying answers.tsv).
if [[ -z "${SYSTEMS}" ]]; then
    SYSTEMS_LIST=()
    for d in "${SCRIPT_DIR}/systems"/*/; do
        name="$(basename "${d}")"
        [[ "${name}" == "reference" ]] && continue
        if [[ -x "${d}invoke.sh" ]]; then
            SYSTEMS_LIST+=("${name}")
        fi
    done
else
    IFS=',' read -ra SYSTEMS_LIST <<< "${SYSTEMS}"
fi

if [[ ${#SYSTEMS_LIST[@]} -eq 0 ]]; then
    echo "No systems found. Add a directory under crates/mrs-bench/systems/ with an invoke.sh." >&2
    exit 1
fi

# ---------- validate systems ----------
for sys in "${SYSTEMS_LIST[@]}"; do
    invoke="${SCRIPT_DIR}/systems/${sys}/invoke.sh"
    if [[ ! -x "${invoke}" ]]; then
        echo "System '${sys}' has no executable invoke.sh at ${invoke}" >&2
        exit 1
    fi
done

# ---------- build job list ----------
IFS=',' read -ra DIVISION_LIST <<< "${DIVISIONS}"

# Resolve a listed problem in either a flat division directory or historical
# <DIV>/<DIV>ProblemFiles layouts. Keep the recursive fallback for archives that
# add another directory wrapper.
resolve_problem_path_direct() {
    local division_root="$1" div_upper="$2" div_lower="$3" problem="$4"
    local candidate
    RESOLVED_PROBLEM_PATH=""
    for candidate in \
        "${division_root}/${problem}.p" \
        "${division_root}/${div_upper}ProblemFiles/${problem}.p" \
        "${division_root}/${div_lower}ProblemFiles/${problem}.p"; do
        if [[ -f "${candidate}" ]]; then
            RESOLVED_PROBLEM_PATH="${candidate}"
            return 0
        fi
    done
    return 1
}

resolve_problem_path() {
    local division_root="$1" div_upper="$2" div_lower="$3" problem="$4"
    local candidate
    for candidate in \
        "${division_root}/${problem}.p" \
        "${division_root}/${div_upper}ProblemFiles/${problem}.p" \
        "${division_root}/${div_lower}ProblemFiles/${problem}.p"; do
        if [[ -f "${candidate}" ]]; then
            printf '%s' "${candidate}"
            return 0
        fi
    done
    find -L "${division_root}" -type f -name "${problem}.p" -print -quit 2>/dev/null || true
}
export -f resolve_problem_path_direct resolve_problem_path

# Resolve a subset ID against a full TPTP Problems/<domain>/<id>.p tree. TPTP
# IDs conventionally start with their three-character domain, so exact subset
# matches take one stat in the prefix directory. A bounded fallback over only
# the native-domain directories handles non-prefix IDs without walking files.
resolve_tptp_domain_problem() {
    local problem="$1" upper="${1^^}" lower="${1,,}"
    local prefix="${upper:0:3}" variant domain_dir candidate
    local -a variants=("${problem}" "${upper}" "${lower}")
    TPTP_RESOLVED_PROBLEM_PATH=""

    if [[ -d "${TPTP_DOMAIN_ROOT}/${prefix}" ]]; then
        for variant in "${variants[@]}"; do
            candidate="${TPTP_DOMAIN_ROOT}/${prefix}/${variant}.p"
            if [[ -f "${candidate}" ]]; then
                TPTP_RESOLVED_PROBLEM_PATH="${candidate}"
                return 0
            fi
        done
    fi

    for domain_dir in "${TPTP_DOMAIN_DIRS[@]}"; do
        [[ "${domain_dir##*/}" == "${prefix}" ]] && continue
        for variant in "${variants[@]}"; do
            candidate="${domain_dir}/${variant}.p"
            if [[ -f "${candidate}" ]]; then
                TPTP_RESOLVED_PROBLEM_PATH="${candidate}"
                return 0
            fi
        done
    done
    return 1
}

build_tptp_subset_problem_list() {
    local div="$1" list_path="$2" div_upper="${1^^}"
    local wanted wanted_div path base indexed_key
    local -A direct_seen=()
    local -a found_names=()

    for ((subset_index = 0; subset_index < ${#SUBSET_WANT[@]}; subset_index++)); do
        wanted_div="${SUBSET_WANT_BY_DIV[subset_index]}"
        if [[ -n "${wanted_div}" && "${wanted_div^^}" != "${div_upper}" ]]; then
            continue
        fi
        wanted="${SUBSET_WANT[subset_index]}"
        if resolve_tptp_domain_problem "${wanted}"; then
            path="${TPTP_RESOLVED_PROBLEM_PATH}"
            base="${path##*/}"
            base="${base%.p}"
            indexed_key="${div_upper}/${base}"
            SUBSET_CACHED_PATHS["${indexed_key}"]="${path}"
            if [[ -z "${direct_seen[${base}]+x}" ]]; then
                direct_seen["${base}"]=1
                found_names+=("${base}")
            fi
        fi
    done

    if ((${#found_names[@]} == 0)); then
        : > "${list_path}"
    else
        printf '%s\n' "${found_names[@]}" | LC_ALL=C sort > "${list_path}"
    fi
}

# Reference answers file. Used inline by the worker to grade each
# system run. Missing file → every verdict is `unknown`.
ANSWERS="${CASC_ANSWERS_FILE:-${SCRIPT_DIR}/systems/reference/answers_${EDITION}.tsv}"
if [[ ! -f "${ANSWERS}" ]]; then
    ANSWERS="${SCRIPT_DIR}/systems/reference/answers.tsv"
fi
if [[ ! -f "${ANSWERS}" ]]; then
    echo "WARNING: reference answers not found at ${SCRIPT_DIR}/systems/reference/answers_${EDITION}.tsv or answers.tsv" >&2
    echo "         all verdicts will be reported as 'unknown'." >&2
    echo "         Run: crates/mrs-bench/systems/reference/fetch_answers.sh --edition ${EDITION}" >&2
fi

CSV="${OUTPUT}/run.csv"
echo "edition,division,problem,system,timeout,szs_status,expected,verdict,wall_time_s,peak_memory_mb,failure_detail,processed_per_s,raw_stdout_path,raw_stderr_path,raw_stdout_sha256,raw_stderr_sha256,actual_wall_time_s,peak_rss_mb,peak_virtual_mb,exit_code,termination_signal,szs_emitted,last_completed_stage" > "${CSV}"

# Warn on a stale `mrs`. The run itself is unaffected, but a run.csv from an
# out-of-date prover looks exactly like a measurement of the current one.
if [[ -e "${MRS_BIN}" ]] \
   && [[ -n "$(find "${SCRIPT_DIR}/../.." -path '*/target' -prune -o \
                       -name '*.rs' -newer "${MRS_BIN}" -print -quit 2>/dev/null)" ]]; then
    echo "WARNING: ${MRS_BIN} is older than the sources; run 'cargo build --release'" >&2
    echo "         or the results below describe a stale prover." >&2
fi

# Record how this run was resolved, so a post-hoc tool (certification_campaign.sh
# in particular) can find the corpus it used instead of guessing from the output
# path. The output path says nothing about the problems root: an audit pointed at
# a directory derived from it silently replays the wrong corpus, or none at all.
{
    echo "edition=${EDITION}"
    echo "problems_dir=${PROBLEMS_DIR}"
    echo "tptp_root=${TPTP}"
    echo "answers_file=${ANSWERS}"
    echo "divisions=${DIVISIONS}"
    echo "systems=${SYSTEMS}"
    echo "mrs_binary_path=${MRS_BIN}"
    echo "mrs_binary_sha256=${MRS_BIN_SHA256}"
    echo "time_limit=${TIME_LIMIT}"
    echo "use_casc_times=${USE_CASC_TIMES}"
    echo "slh_cpu_limit_approximated_as_wall=${SLH_CPU_APPROXIMATED}"
    echo "j12_slh_cpu_limit_approximated_as_wall=${J12_SLH_CPU_APPROXIMATED}"
    echo "mrs_schedule=${MRS_SCHEDULE:-auto}"
    echo "subset_file=${SUBSET_FILE}"
    echo "allow_empty_subset=${ALLOW_EMPTY_SUBSET}"
} > "${OUTPUT}/run_meta.txt"

JOBS_FILE="${OUTPUT}/.jobs"
> "${JOBS_FILE}"

# ---------- optional subset filter ----------
# Keep the first spelling/source line for each normalized request. Separate
# maps make both name membership and qualified-division checks constant-time.
SUBSET_WANT=()
SUBSET_WANT_BY_DIV=()
SUBSET_REQUEST_RESOLVED=()
SUBSET_REQUEST_PATHS=()
declare -A SUBSET_UNQUALIFIED_INDEX=()
declare -A SUBSET_QUALIFIED_INDEX=()
declare -A SUBSET_QUALIFIED_DIVISIONS=()
declare -A SUBSET_CACHED_PATHS=()
SUBSET_HAS_UNQUALIFIED=0
if [[ -n "${SUBSET_FILE}" ]]; then
    if [[ ! -f "${SUBSET_FILE}" ]]; then
        echo "ERROR: --subset file not found: ${SUBSET_FILE}" >&2
        exit 1
    fi
    subset_line_number=0
    while IFS= read -r entry || [[ -n "${entry}" ]]; do
        subset_line_number=$((subset_line_number + 1))
        entry="${entry#"${entry%%[![:space:]]*}"}"
        entry="${entry%"${entry##*[![:space:]]}"}"
        [[ "${entry}" == \#* ]] && continue
        [[ -z "${entry}" ]] && continue
        wanted_div=""
        if [[ "${entry}" == */* ]]; then
            wanted_div="${entry%%/*}"
            entry="${entry##*/}"
        fi
        entry="${entry%.p}"
        key="${entry^^}"
        [[ -z "${key}" ]] && continue
        wanted_div_key="${wanted_div^^}"
        if [[ -z "${wanted_div_key}" ]]; then
            [[ -n "${SUBSET_UNQUALIFIED_INDEX[${key}]+x}" ]] && continue
        else
            qualified_key="${wanted_div_key}/${key}"
            [[ -n "${SUBSET_QUALIFIED_INDEX[${qualified_key}]+x}" ]] && continue
        fi
        subset_index="${#SUBSET_WANT[@]}"
        SUBSET_WANT+=("${entry}")
        SUBSET_WANT_BY_DIV+=("${wanted_div}")
        SUBSET_REQUEST_RESOLVED+=(0)
        SUBSET_REQUEST_PATHS+=("${SUBSET_FILE}:${subset_line_number}")
        if [[ -z "${wanted_div_key}" ]]; then
            SUBSET_UNQUALIFIED_INDEX["${key}"]="${subset_index}"
            SUBSET_HAS_UNQUALIFIED=1
        else
            SUBSET_QUALIFIED_INDEX["${qualified_key}"]="${subset_index}"
            SUBSET_QUALIFIED_DIVISIONS["${wanted_div_key}"]=1
        fi
    done < "${SUBSET_FILE}"
    echo "[casc] subset: ${#SUBSET_WANT[@]} problem name(s) from ${SUBSET_FILE}" >&2
fi

if [[ -n "${TPTP_DOMAIN_ROOT}" && "${SUBSET_HAS_UNQUALIFIED}" -eq 1 \
      && ${#DIVISION_LIST[@]} -gt 1 ]]; then
    echo "ERROR: unqualified --subset names are ambiguous for a native TPTP domain root" >&2
    echo "       Use DIVISION/problem entries in ${SUBSET_FILE}, or pass one value to --divisions." >&2
    exit 2
fi

# Did the caller ask for this problem, in this division?
subset_wants() {
    local div="$1" problem="$2"
    SUBSET_MATCH_INDICES=()
    [[ -z "${SUBSET_FILE}" ]] && return 0
    local key="${problem%.p}" div_key="${div^^}" qualified_key
    key="${key^^}"
    if [[ -n "${SUBSET_UNQUALIFIED_INDEX[${key}]+x}" ]]; then
        SUBSET_MATCH_INDICES+=("${SUBSET_UNQUALIFIED_INDEX[${key}]}")
    fi
    qualified_key="${div_key}/${key}"
    if [[ -n "${SUBSET_QUALIFIED_INDEX[${qualified_key}]+x}" ]]; then
        SUBSET_MATCH_INDICES+=("${SUBSET_QUALIFIED_INDEX[${qualified_key}]}")
    fi
    ((${#SUBSET_MATCH_INDICES[@]} > 0))
}

subset_division_requested() {
    local div_key="${1^^}"
    (( SUBSET_HAS_UNQUALIFIED == 1 )) \
        || [[ -n "${SUBSET_QUALIFIED_DIVISIONS[${div_key}]+x}" ]]
}

# When a list is missing but the caller supplied a subset, resolve just those
# requested names. The common TPTP and normalized edition layouts are checked
# directly without walking the corpus. If any direct lookup misses, make one
# lazy index of this division only; it handles case-only filename differences
# and archive-specific nested wrappers while preserving missing-name detection.
build_subset_problem_list() {
    local div="$1" division_root="$2" list_path="$3"
    local div_upper="${div^^}" div_lower="${div,,}"
    local wanted wanted_div key path base indexed_key index_file="${list_path}.index"
    local need_index=0
    local -A requested_keys=()
    local -A direct_seen=()
    local -a found_names=()

    for ((subset_index = 0; subset_index < ${#SUBSET_WANT[@]}; subset_index++)); do
        wanted_div="${SUBSET_WANT_BY_DIV[subset_index]}"
        if [[ -n "${wanted_div}" && "${wanted_div^^}" != "${div_upper}" ]]; then
            continue
        fi
        wanted="${SUBSET_WANT[subset_index]}"
        key="${wanted^^}"
        requested_keys["${key}"]=1
        if resolve_problem_path_direct "${division_root}" "${div_upper}" "${div_lower}" "${wanted}"; then
            path="${RESOLVED_PROBLEM_PATH}"
            base="${path##*/}"
            base="${base%.p}"
            indexed_key="${div_upper}/${base}"
            if [[ -z "${SUBSET_CACHED_PATHS[${indexed_key}]+x}" ]]; then
                SUBSET_CACHED_PATHS["${indexed_key}"]="${path}"
            fi
            if [[ -z "${direct_seen[${base}]+x}" ]]; then
                direct_seen["${base}"]=1
                found_names+=("${base}")
            fi
        else
            need_index=1
        fi
    done

    if (( need_index )); then
        found_names=()
        if ! find -L "${division_root}" -type f -name '*.p' -print0 > "${index_file}"; then
            rm -f -- "${index_file}"
            return 1
        fi
        while IFS= read -r -d '' path; do
            base="${path##*/}"
            base="${base%.p}"
            key="${base^^}"
            indexed_key="${div_upper}/${base}"
            if [[ -z "${SUBSET_CACHED_PATHS[${indexed_key}]+x}" ]]; then
                SUBSET_CACHED_PATHS["${indexed_key}"]="${path}"
            fi
            if [[ -n "${requested_keys[${key}]+x}" ]]; then
                found_names+=("${base}")
            fi
        done < "${index_file}"
        rm -f -- "${index_file}"
    fi

    if ((${#found_names[@]} == 0)); then
        : > "${list_path}"
    else
        printf '%s\n' "${found_names[@]}" | LC_ALL=C sort > "${list_path}"
    fi
}

SUBSET_RESOLVED=()
MANIFEST_RESOLVED=()
SUBSET_MATCH_INDICES=()

total_problems=0
for div in "${DIVISION_LIST[@]}"; do
    div_lower="${div,,}"
    div_upper="${div^^}"

    if [[ -n "${SUBSET_FILE}" && -z "${MANIFEST_OUT}" ]] \
       && ! subset_division_requested "${div}"; then
        continue
    fi

    # setup.sh normally writes lowercase lists, but remote benchmark archives
    # are often copied without the generated lists directory. Accept either
    # list casing. Exhaustive runs enumerate a missing list; subset runs resolve
    # only requested names first so a small sample does not walk the whole tree.
    list=""
    requested_list=0
    for candidate in \
        "${LISTS_DIR}/${div_lower}.list" \
        "${LISTS_DIR}/${div_upper}.list" \
        "${PROBLEMS_ROOT}/lists/${div_lower}.list" \
        "${PROBLEMS_ROOT}/lists/${div_upper}.list"; do
        if [[ -f "${candidate}" ]]; then
            list="${candidate}"
            break
        fi
    done

    division_root=""
    for candidate in \
        "${PROBLEMS_ROOT}/${div_upper}" \
        "${PROBLEMS_ROOT}/${div_lower}" \
        "${PROBLEMS_ROOT}/Problems/${div_upper}" \
        "${PROBLEMS_ROOT}/Problems/${div_lower}"; do
        if [[ -d "${candidate}" ]]; then
            division_root="${candidate}"
            break
        fi
    done

    if [[ -z "${division_root}" && -n "${TPTP_DOMAIN_ROOT}" && -n "${SUBSET_FILE}" ]]; then
        # A TPTP distribution has native domain directories instead of CASC
        # division roots. Its subset already carries the CASC division label;
        # resolve only those requested IDs across the immediate domain dirs.
        division_root="${TPTP_DOMAIN_ROOT}"
        list="${OUTPUT}/.requested-${div_lower}.list"
        requested_list=1
        build_tptp_subset_problem_list "${div}" "${list}"
        if [[ -s "${list}" ]]; then
            echo "[casc] resolved TPTP-domain subset names for '${div}' under ${TPTP_DOMAIN_ROOT}" >&2
        fi
    elif [[ -z "${list}" && -n "${division_root}" ]]; then
        if [[ -n "${SUBSET_FILE}" ]]; then
            list="${OUTPUT}/.requested-${div_lower}.list"
            requested_list=1
            build_subset_problem_list "${div}" "${division_root}" "${list}"
            if [[ -s "${list}" ]]; then
                echo "[casc] resolved subset names for '${div}' under ${division_root}" >&2
            fi
        else
            list="${OUTPUT}/.generated-${div_lower}.list"
            find -L "${division_root}" -type f -name "*.p" -exec basename {} .p \; \
                | LC_ALL=C sort > "${list}"
            if [[ -s "${list}" ]]; then
                echo "[casc] generated missing list for '${div}' from ${division_root}" >&2
            fi
        fi
    fi

    # A pre-existing list may be present even when the archive uses a nested
    # Problems/ directory. Resolve the problem root independently of list
    # discovery so both paths work.
    if [[ -z "${division_root}" ]]; then
        division_root="${PROBLEMS_ROOT}/${div_upper}"
    fi

    if [[ -n "${MANIFEST_OUT}" && "${requested_list}" -eq 0 \
          && ( -z "${list}" || ! -s "${list}" ) && -n "${division_root}" ]]; then
        while IFS= read -r problem_path; do
            problem="$(basename "${problem_path}" .p)"
            MANIFEST_RESOLVED+=("${div}/${problem}")
        done < <(find -L "${division_root}" -type f -name "*.p" -print | LC_ALL=C sort)
        continue
    fi
    if [[ -n "${SUBSET_FILE}" ]] && ! subset_division_requested "${div}"; then
        continue
    fi
    if [[ -z "${list}" || ! -s "${list}" ]]; then
        echo "WARNING: no list or problem directory for division '${div}' under ${PROBLEMS_ROOT}" >&2
        continue
    fi
    t="$(div_time "${div}")"
    while IFS= read -r problem || [[ -n "${problem}" ]]; do
        [[ -z "${problem}" ]] && continue
        # A subset entry may name a problem that this edition does not carry.
        if ! subset_wants "${div}" "${problem}"; then
            continue
        fi
        if [[ -n "${SUBSET_FILE}" ]]; then
            indexed_key="${div_upper}/${problem}"
            prob_path="${SUBSET_CACHED_PATHS[${indexed_key}]:-}"
            if [[ -z "${prob_path}" ]]; then
                if resolve_problem_path_direct "${division_root}" "${div_upper}" "${div_lower}" "${problem}"; then
                    prob_path="${RESOLVED_PROBLEM_PATH}"
                fi
            fi
            if [[ -z "${prob_path}" ]]; then
                prob_path="$(resolve_problem_path "${division_root}" "${div_upper}" "${div_lower}" "${problem}")"
            fi
        else
            prob_path="$(resolve_problem_path "${division_root}" "${div_upper}" "${div_lower}" "${problem}")"
        fi
        if [[ -z "${prob_path}" ]]; then
            echo "WARNING: ${div}/${problem}: listed but no matching .p file exists under ${division_root}" >&2
            continue
        fi
        MANIFEST_RESOLVED+=("${div}/${problem%.p}")
        if [[ -n "${SUBSET_FILE}" ]]; then
            for match_index in "${SUBSET_MATCH_INDICES[@]}"; do
                SUBSET_REQUEST_RESOLVED[${match_index}]=1
            done
            SUBSET_RESOLVED+=("${div}/${problem%.p}")
        fi
        for sys in "${SYSTEMS_LIST[@]}"; do
            # Fields: div  problem  prob_path  sys  time_limit
            printf '%s\t%s\t%s\t%s\t%s\n' \
                "${div}" "${problem}" "${prob_path}" "${sys}" "${t}" >> "${JOBS_FILE}"
            (( total_problems++ )) || true
        done
    done < "${list}"
done

if [[ -n "${MANIFEST_OUT}" ]]; then
    manifest_parent="$(dirname "${MANIFEST_OUT}")"
    mkdir -p "${manifest_parent}"
    printf '%s\n' "${MANIFEST_RESOLVED[@]+"${MANIFEST_RESOLVED[@]}"}" | sort -u > "${MANIFEST_OUT}"
fi

# Report subset names that never matched, so a typo cannot quietly shrink a
# run to zero problems and look like "nothing to do".
if [[ -n "${SUBSET_FILE}" ]]; then
    missing=()
    index=0
    for name in "${SUBSET_WANT[@]}"; do
        if (( SUBSET_REQUEST_RESOLVED[index] == 0 )); then
            [[ -n "${SUBSET_WANT_BY_DIV[index]}" ]] && name="${SUBSET_WANT_BY_DIV[index]}/${name}"
            missing+=("${name}")
            echo "WARNING: subset entry '${name}' from ${SUBSET_REQUEST_PATHS[index]} matched no" \
                "problem in --edition ${EDITION} --divisions ${DIVISIONS}" >&2
        fi
        index=$((index + 1))
    done
    # Every requested name missing means the run is not the one that was asked
    # for. Proceeding would write a run.csv with no rows, which reads as a
    # successful measurement of nothing.
    if (( total_problems == 0 )) \
       && { [[ "${ALLOW_EMPTY_SUBSET}" -ne 1 ]] || ((${#SUBSET_WANT[@]} > 0)); }; then
        echo "ERROR: no problem in --subset ${SUBSET_FILE} matched a problem in" >&2
        echo "       --edition ${EDITION} --divisions ${DIVISIONS}." >&2
        echo "       Check the problem names, or widen --divisions/--edition." >&2
        exit 1
    fi
    resolved_file="${OUTPUT}/subset_resolved.txt"
    if ((${#SUBSET_RESOLVED[@]} == 0)); then
        : > "${resolved_file}"
    else
        printf '%s\n' "${SUBSET_RESOLVED[@]}" | sort -u > "${resolved_file}"
    fi
    resolved_count="$(wc -l < "${resolved_file}")"
    echo "[casc] subset: ${resolved_count} of ${#SUBSET_WANT[@]} name(s) resolved, ${total_problems} job(s)" >&2
    if [[ -n "${SUBSET_LIST_OUT}" ]]; then
        if [[ "${SUBSET_LIST_OUT}" != "${resolved_file}" ]]; then
            subset_list_parent="$(dirname "${SUBSET_LIST_OUT}")"
            mkdir -p "${subset_list_parent}"
            cp -- "${resolved_file}" "${SUBSET_LIST_OUT}"
        fi
        echo "[casc] subset: resolved names written to ${SUBSET_LIST_OUT}" >&2
    fi
    echo "subset_resolved=${resolved_file}" >> "${OUTPUT}/run_meta.txt"
fi

# Build a human-readable summary of per-division times for the log.
div_times_summary=""
for div in "${DIVISION_LIST[@]}"; do
    t="$(div_time "${div}")"
    div_times_summary+="${div}=${t}s "
done

echo "[casc] Edition:     ${EDITION}" >&2
echo "[casc] Systems:     ${SYSTEMS_LIST[*]}" >&2
echo "[casc] Divisions:   ${DIVISION_LIST[*]}" >&2
echo "[casc] Time limits: ${div_times_summary% }" >&2
if [[ "${USE_CASC_TIMES}" -eq 1 ]]; then
    case "${EDITION}" in
        casc-j12)
            echo "[casc] Mode:        --casc-times (official CASC-J12 budgets; SLH CPU limit is approximated as wall time)" >&2
            ;;
        casc-j13)
            echo "[casc] Mode:        --casc-times (official CASC-J13 wall-clock limits)" >&2
            ;;
        casc-29)
            echo "[casc] Mode:        --casc-times (official CASC-29 limits; SLH CPU limit is approximated as wall time)" >&2
            ;;
        *)
            echo "[casc] Mode:        --casc-times (official CASC-30 wall-clock limits)" >&2
            ;;
    esac
else
    echo "[casc] Mode:        --time ${TIME_LIMIT} (uniform, all divisions)" >&2
fi
echo "[casc] Jobs:        ${JOBS} (parallel)" >&2
echo "[casc] Output:      ${OUTPUT}" >&2
echo "[casc] TPTP:        ${TPTP}" >&2
echo "[casc] Total jobs:  ${total_problems}" >&2
if [[ "${SLH_CPU_APPROXIMATED}" == true ]]; then
    slh_wall_limit="$(div_time slh)"
    echo "[casc] WARNING: ${EDITION} SLH has a 30-second CPU limit; casc.sh enforces wall time, so SLH uses a ${slh_wall_limit}-second wall-time limit instead." >&2
fi

# ---------- worker function ----------
# Arguments: div  problem  prob_path  sys  time_limit
#
# Emits one CSV row:
#   edition,division,problem,system,timeout,szs_status,expected,verdict,wall_time_s,peak_memory_mb,failure_detail,processed_per_s,raw_stdout_path,raw_stderr_path,raw_stdout_sha256,raw_stderr_sha256
#
# `verdict` compares the system's SZS status against the reference
# answer for `problem` (from systems/reference/answers.tsv):
#   ok      — both map to the same provability class (provable /
#             counter-provable)
#   ko      — system disagrees with the reference (potential soundness
#             bug, mis-configuration, or a genuine reference error)
#   unknown — system gave up / timed out, or no reference answer
#             exists for this problem
run_one() {
    local div="$1" problem="$2" prob_path="$3" sys="$4" tlimit="$5"
    local invoke="${SCRIPT_DIR}/systems/${sys}/invoke.sh"
    local tmp tmp_err tmp_mem
    tmp="$(mktemp)"
    tmp_err="$(mktemp)"
    tmp_mem="$(mktemp)"

    # Keep the raw prover streams outside temporary files. Relative paths are
    # stable within a run directory and can be resolved by later audits.
    local raw_rel_dir="raw/${sys}/${div}"
    local raw_stdout_rel="${raw_rel_dir}/${problem}.stdout"
    local raw_stderr_rel="${raw_rel_dir}/${problem}.stderr"
    local raw_stdout="${OUTPUT}/${raw_stdout_rel}"
    local raw_stderr="${OUTPUT}/${raw_stderr_rel}"
    mkdir -p "${OUTPUT}/${raw_rel_dir}"

    local start_ms end_ms wall_s szs exit_code
    local outer_timeout=$(( tlimit + 10 )) sim_factor=""

    # casc-sim intentionally lets MRS search beyond the competition wall
    # clock. Give that MRS child enough time to finish its configured
    # simulation budget; the ordinary timeout+tolerance wrapper would kill it
    # at the CASC limit and hide the resource-out diagnostics casc-sim exists
    # to collect.
    if [[ "${sys}" == "mrs" ]]; then
        case "${MRS_HARDWARE:-}" in
            casc-sim|casc_sim|sim)
                sim_factor="${MRS_SIM_TIME_FACTOR:-2}"
                case "${sim_factor,,}" in
                    0|unbounded|none|inf)
                        # mrs represents an unbounded simulation budget as one
                        # year internally; leave a small outer grace period.
                        outer_timeout=31536010
                        ;;
                    *)
                        if [[ "${sim_factor}" =~ ^[0-9]+([.][0-9]*)?$ || "${sim_factor}" =~ ^[.][0-9]+$ ]] \
                            && awk -v factor="${sim_factor}" 'BEGIN { exit !(factor > 0) }'; then
                            outer_timeout="$(awk -v limit="${tlimit}" -v factor="${sim_factor}" \
                                'BEGIN { scaled = limit * factor; print int(scaled) + (scaled > int(scaled)) + 10 }')"
                        fi
                        ;;
                esac
                ;;
        esac
    fi
    start_ms=$(date +%s%3N)

    # Locate GNU time binary
    local time_bin=""
    if which time &>/dev/null; then
        time_bin=$(which time 2>/dev/null)
    elif [[ -x "/usr/bin/time" ]]; then
        time_bin="/usr/bin/time"
    elif [[ -x "/run/current-system/sw/bin/time" ]]; then
        time_bin="/run/current-system/sw/bin/time"
    fi

    # The internal prover deadline is the requested tlimit; the outer timeout
    # allows the system 10s to flush output, or casc-sim's configured extension.
    if [[ -n "${time_bin}" ]]; then
        set +e
        CASC_DIVISION="${div}" "${time_bin}" -o "${tmp_mem}" -f "%M" timeout "${outer_timeout}" "${invoke}" "${prob_path}" "${tlimit}" \
            > "${tmp}" 2>"${tmp_err}"
        exit_code=$?
        set -e
    else
        set +e
        CASC_DIVISION="${div}" timeout "${outer_timeout}" "${invoke}" "${prob_path}" "${tlimit}" \
            > "${tmp}" 2>"${tmp_err}"
        exit_code=$?
        set -e
    fi
    end_ms=$(date +%s%3N)

    wall_s=$(echo "scale=3; (${end_ms} - ${start_ms}) / 1000" | bc)
    local actual_wall_s="${wall_s}"

    # If the OS timeout fired, cap wall time to the stated limit (the +10s
    # grace period would otherwise make it appear as tlimit+10).
    if [[ ${exit_code} -eq 124 ]]; then
        wall_s=$(printf '%.3f' "${tlimit}")
    fi

    # Extract SZS status from stdout.
    # Vampire: "% SZS status Theorem for ..."
    # mrs:     "% SZS status Theorem for ..."
    szs=$(grep -m1 '% SZS status' "${tmp}" 2>/dev/null | awk '{print $4}' || true)
    local szs_emitted=0 termination_signal=""
    local last_completed_stage=""
    last_completed_stage=$(awk '$1 == "%" && $2 == "Stage" && $3 == "complete:" { stage=$4 } END { print stage }' "${tmp_err}")
    [[ -n "${szs}" ]] && szs_emitted=1
    if (( exit_code > 128 && exit_code <= 192 )); then
        termination_signal=$(( exit_code - 128 ))
    fi

    # Extract structured failure detail from stderr ("% SZS detail ...").
    # Stores the key=value portion; empty string if not present.
    local failure_detail=""
    failure_detail=$(grep -m1 '% SZS detail' "${tmp_err}" 2>/dev/null | sed 's/^% SZS detail //' || true)

    # Derive a work rate from the detail line. `processed_per_s` is the single
    # number that makes two runs of the same commit comparable: the FNE score
    # moves by +-4 problems between hosts purely because one host retires
    # fewer clauses per second, and `processed_per_s` is what shows that
    # directly. Empty when the prover reported no search telemetry (a
    # parse-only, model, or immediate verdict), so a blank cell always means
    # "not measured", never "measured as zero".
    local processed_per_s=""
    local _proc="" _elapsed_ms=""
    _proc=$(printf '%s' "${failure_detail}" | grep -oE '(^| )processed=[0-9]+' | head -1 | cut -d= -f2 || true)
    _elapsed_ms=$(printf '%s' "${failure_detail}" | grep -oE '(^| )elapsed_ms=[0-9]+' | head -1 | cut -d= -f2 || true)
    if [[ -n "${_proc}" && -n "${_elapsed_ms}" ]] && (( ${_elapsed_ms} > 0 )); then
        processed_per_s=$(awk -v p="${_proc}" -v ms="${_elapsed_ms}" \
            'BEGIN { printf "%.1f", p * 1000 / ms }')
    fi

    if [[ -z "${szs}" ]]; then
        if [[ ${exit_code} -eq 124 ]]; then
            szs="Timeout"
        elif [[ ${exit_code} -eq 137 ]]; then
            # SIGKILL alone cannot establish OOM; preserve the evidence.
            if (( $(echo "${wall_s} < ${tlimit}" | bc -l) )); then
                szs="Error"
                failure_detail="SIGKILL: cause unconfirmed"
            else
                szs="Timeout"
            fi
        elif [[ ${exit_code} -ne 0 ]]; then
            szs="Error"
        else
            szs="GaveUp"
        fi
    fi

    # casc-sim's final answer may arrive after the official CASC wall clock.
    # Preserve it in the archived streams and failure detail, but do not count
    # it as a solve in the CASC-limited CSV verdict.
    if [[ "${sys}" == "mrs" ]] \
        && [[ "${MRS_HARDWARE:-}" == casc-sim || "${MRS_HARDWARE:-}" == casc_sim || "${MRS_HARDWARE:-}" == sim ]]; then
        case "${szs}" in
            Theorem|Unsatisfiable|ContradictoryAxioms|Satisfiable|CounterSatisfiable)
                if (( $(echo "${actual_wall_s} > ${tlimit}" | bc -l) )); then
                    local post_limit_status="${szs}"
                    szs="Timeout"
                    wall_s="$(printf '%.3f' "${tlimit}")"
                    failure_detail="${failure_detail}${failure_detail:+ }casc_sim_post_limit_status=${post_limit_status}"
                fi
                ;;
        esac
    fi

    # Extract MRS's reported peak virtual memory from stdout. MRS currently
    # formats this as "% Peak memory usage: N MB" from /proc/self/status.
    local peak_memory_mb=""
    peak_memory_mb=$(awk '
        $1 == "%" && $2 == "Peak" && $3 == "memory" && $4 == "usage:" && $6 == "MB" {
            print $5
            exit
        }
    ' "${tmp}" 2>/dev/null || true)

    local peak_virtual_mb="${peak_memory_mb}" peak_rss_mb=""
    # Always retain RSS independently. The legacy peak_memory_mb column remains
    # mixed for old consumers; new analyses must use the explicit columns.
    if [[ -f "${tmp_mem}" ]]; then
        local raw_kb
        raw_kb=$(tail -n 1 "${tmp_mem}" 2>/dev/null | awk '{print $1}' || echo "0")
        # Ensure raw_kb is a valid integer before doing arithmetic
        if [[ "${raw_kb}" =~ ^[0-9]+$ && "${raw_kb}" -gt 0 ]]; then
            peak_rss_mb=$(( raw_kb / 1024 ))
        fi
    fi
    if [[ -z "${peak_memory_mb}" ]]; then
        peak_memory_mb="${peak_rss_mb}"
    fi

    if [[ -z "${failure_detail}" && ${exit_code} -ne 0 && ${exit_code} -ne 124 ]]; then
        if grep -qE "memory allocation.*failed" "${tmp_err}" 2>/dev/null; then
            failure_detail="OOM: Rust memory allocation failed"
            szs="Error"
        elif grep -q "panicked at" "${tmp_err}" 2>/dev/null; then
            local panic_msg
            panic_msg=$(grep "panicked at" "${tmp_err}" 2>/dev/null | head -n 1)
            failure_detail="panic: $(echo "${panic_msg}" | tr -d ',\r\n' | xargs)"
        elif [[ ${exit_code} -eq 137 && "${szs}" == "Error" ]]; then
            failure_detail="SIGKILL: cause unconfirmed"
        else
            failure_detail="exit_code=${exit_code}"
        fi
    fi

    # Archive both streams for every outcome, including timeout and error
    # rows, before removing the temporary files.
    cp -- "${tmp}" "${raw_stdout}"
    cp -- "${tmp_err}" "${raw_stderr}"
    local raw_stdout_sha256 raw_stderr_sha256
    raw_stdout_sha256=$(sha256sum "${raw_stdout}" | cut -d ' ' -f 1)
    raw_stderr_sha256=$(sha256sum "${raw_stderr}" | cut -d ' ' -f 1)

    rm -f "${tmp}" "${tmp_err}" "${tmp_mem}"

    # Look up reference answer and grade.
    local expected="" verdict="unknown"
    if [[ -f "${ANSWERS}" ]]; then
        expected=$(awk -F'\t' -v p="${problem}" '$1 == p { print $2; exit }' "${ANSWERS}")
    fi
    if [[ -n "${expected}" ]]; then
        local sys_class ref_class
        sys_class=$(szs_class "${szs}")
        ref_class=$(szs_class "${expected}")
        if [[ "${sys_class}" == "inconclusive" ]]; then
            verdict="unknown"
        elif [[ "${ref_class}" == "inconclusive" ]]; then
            # Reference itself is non-committal; we cannot grade.
            verdict="unknown"
        elif [[ "${sys_class}" == "${ref_class}" ]]; then
            verdict="ok"
        else
            verdict="ko"
        fi
    fi

    printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' \
        "${EDITION}" "${div}" "${problem}" "${sys}" "${tlimit}" \
        "${szs}" "${expected}" "${verdict}" "${wall_s}" "${peak_memory_mb}" "${failure_detail}" \
        "${processed_per_s}" \
        "${raw_stdout_rel}" "${raw_stderr_rel}" "${raw_stdout_sha256}" "${raw_stderr_sha256}" \
        "${actual_wall_s}" "${peak_rss_mb}" "${peak_virtual_mb}" "${exit_code}" "${termination_signal}" "${szs_emitted}" "${last_completed_stage}"
}

# Map an SZS status to a coarse provability class so different
# successful statuses (Theorem vs Unsatisfiable vs ContradictoryAxioms)
# compare equal. Anything we don't recognise as a definitive verdict
# (Timeout, GaveUp, ResourceOut, Unknown, …) maps to `inconclusive`.
szs_class() {
    case "$1" in
        Theorem|Unsatisfiable|ContradictoryAxioms)
            echo "provable" ;;
        CounterSatisfiable|Satisfiable)
            echo "counter" ;;
        *)
            echo "inconclusive" ;;
    esac
}
export -f run_one szs_class
export SCRIPT_DIR EDITION CASC_EDITION="${EDITION}" ANSWERS OUTPUT RAW_ROOT

# ---------- execute ----------

# Worker shared by both serial and parallel paths. Appends one CSV row
# (under flock so concurrent writers don't interleave) and refreshes a
# single-line carriage-return progress counter. Progress is computed
# by counting CSV lines so it works whether one or many workers are
# active. Per-row grading is recorded in the CSV (`verdict` column)
# rather than printed, to keep the live output a single line.
run_and_append() {
    local line="$1"
    IFS=$'\t' read -r div problem prob_path sys tlimit <<< "${line}"
    local row
    row=$(run_one "${div}" "${problem}" "${prob_path}" "${sys}" "${tlimit}")
    local completed
    (
        flock 9
        printf '%s\n' "${row}" >> "${CSV}"
        # Subtract 1 for the header.
        completed=$(($(wc -l < "${CSV}") - 1))
        printf '\r[casc] %d/%d completed' "${completed}" "${total_problems}" >&2
    ) 9>>"${CSV}.lock"
}
export -f run_and_append
export CSV total_problems

if [[ "${JOBS}" -le 1 ]]; then
    while IFS= read -r line; do
        run_and_append "${line}"
    done < "${JOBS_FILE}"
else
    # Parallel execution. Each worker calls run_and_append directly so the
    # progress counter advances in real time (instead of only at the end).
    if command -v parallel &>/dev/null && parallel --version 2>/dev/null | grep -q "GNU"; then
        parallel --jobs "${JOBS}" --will-cite \
            'run_and_append {}' :::: "${JOBS_FILE}"
    else
        # xargs -P launches fresh bash subprocesses that don't inherit exported
        # bash functions (export -f is a bashism that doesn't cross process
        # boundaries via xargs).  Work around this by passing the worker body
        # as a here-string that sources the required functions inline.
        xargs -P "${JOBS}" -I '{}' bash -c "$(declare -f run_one szs_class run_and_append); run_and_append \"{}\""  < "${JOBS_FILE}"
    fi
fi

printf '\n' >&2
rm -f "${JOBS_FILE}" "${CSV}.lock"
echo "[casc] Done. Results: ${CSV}" >&2
