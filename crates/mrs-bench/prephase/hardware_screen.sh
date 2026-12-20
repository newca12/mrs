#!/usr/bin/env bash
# Repeated, pinned CASC-shaped screen for boundary modulation on the local host.
#
# Manifest format (tab-separated):
#   absolute_problem_path<TAB>division<TAB>expected_SZS_status
#
# The default affinity uses one logical CPU from each of this host's four
# physical cores. That makes the primary measurement comparable within this
# host; it is not a representation of CASC's eight physical cores. The CASC
# hardware mode still records the nominal allowance and marks the memory budget
# unrepresentable where appropriate.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"

MANIFEST="${MANIFEST:-${1:-}}"
BINARY="${MRS_BINARY:-${ROOT}/target/release/mrs}"
TPTP_ROOT="${TPTP:-/mnt/data/EDLA/problems/casc-29}"
OUTPUT="${OUTPUT:-${ROOT}/results/prephase/hardware-screen-$(date +%Y%m%d-%H%M%S)}"
CPU_SET="${CPU_SET:-0,2,4,6}"
WORKERS="${WORKERS:-4}"
TIME_LIMIT="${TIME_LIMIT:-30}"
REPS="${REPS:-5}"
MEMORY_MB="${MEMORY_MB:-18432}"
ARMS="${ARMS:-control,uniform,single,alternating}"
SELF_CHECK="${SELF_CHECK:-1}"

if [[ -z "${MANIFEST}" || "${1:-}" == "--help" || "${1:-}" == "-h" ]]; then
    cat <<'EOF'
Usage: hardware_screen.sh MANIFEST.tsv

Manifest columns, tab-separated:
  absolute_problem_path  division  expected_SZS_status

Environment overrides:
  MRS_BINARY      prover binary (default target/release/mrs)
  TPTP            include root (default CASC-29 problem root)
  OUTPUT          result directory
  CPU_SET         pinned logical CPUs (default 0,2,4,6: one per physical core)
  WORKERS         search workers (default 4; keep equal to physical CPUs for primary screen)
  TIME_LIMIT      seconds per run (default 30)
  MEMORY_MB       RSS watchdog ceiling (default 18432)
  REPS            alternating repetitions (default 5)
  ARMS            control,uniform,single,alternating subset/order
  SELF_CHECK      1 for strict certification, 0 for raw timing
EOF
    exit 0
fi

for executable in taskset awk sha256sum; do
    if ! command -v "${executable}" >/dev/null 2>&1; then
        echo "missing required command: ${executable}" >&2
        exit 1
    fi
done
if [[ ! -f "${MANIFEST}" ]]; then
    echo "manifest not found: ${MANIFEST}" >&2
    exit 1
fi
if [[ ! -x "${BINARY}" ]]; then
    echo "MRS binary not found: ${BINARY}" >&2
    exit 1
fi
if [[ ! "${WORKERS}" =~ ^[0-9]+$ || ! "${TIME_LIMIT}" =~ ^[0-9]+$ ||
      ! "${REPS}" =~ ^[0-9]+$ || ! "${MEMORY_MB}" =~ ^[0-9]+$ ]]; then
    echo "WORKERS, TIME_LIMIT, REPS, and MEMORY_MB must be integers" >&2
    exit 1
fi
if [[ "${WORKERS}" -le 0 || "${TIME_LIMIT}" -le 0 || "${REPS}" -le 0 || "${MEMORY_MB}" -le 0 ]]; then
    echo "WORKERS, TIME_LIMIT, REPS, and MEMORY_MB must be positive" >&2
    exit 1
fi
if [[ "${SELF_CHECK}" != "0" && "${SELF_CHECK}" != "1" ]]; then
    echo "SELF_CHECK must be 0 or 1" >&2
    exit 1
fi

IFS=, read -ra ARM_LIST <<<"${ARMS}"
if [[ "${#ARM_LIST[@]}" -eq 0 ]]; then
    echo "ARMS cannot be empty" >&2
    exit 1
fi
for arm in "${ARM_LIST[@]}"; do
    case "${arm}" in
        control|uniform|single|alternating) ;;
        *) echo "unknown arm ${arm:?}" >&2; exit 1 ;;
    esac
done

mkdir -p "${OUTPUT}"
cp "${MANIFEST}" "${OUTPUT}/manifest.tsv"
{
    printf 'binary=%s\ntptp=%s\ncpu_set=%s\nworkers=%s\ntime_limit=%s\nmemory_mb=%s\nreps=%s\narms=%s\nself_check=%s\n' \
        "${BINARY}" "${TPTP_ROOT}" "${CPU_SET}" "${WORKERS}" "${TIME_LIMIT}" \
        "${MEMORY_MB}" "${REPS}" "${ARMS}" "${SELF_CHECK}"
    printf 'control arm: static structural modulation + diagnostic probe\n'
    printf 'candidate arms: probe refinement with selected spread\n'
    printf '\nCPU topology:\n'
    lscpu | awk '/^(CPU\(s\)|On-line CPU|Thread\(s\) per core|Core\(s\) per socket|Model name):/'
    printf '\nMemory:\n'
    awk '/MemTotal|MemAvailable/ {print}' /proc/meminfo
    printf '\nBinary SHA-256: '
    sha256sum "${BINARY}" | awk '{print $1}'
    printf 'Git HEAD: '
    git -C "${ROOT}" rev-parse HEAD 2>/dev/null || printf 'unknown\n'
    if [[ -n "$(git -C "${ROOT}" status --porcelain 2>/dev/null)" ]]; then
        printf 'Git tree: dirty\n'
    else
        printf 'Git tree: clean\n'
    fi
} >"${OUTPUT}/experiment.txt"

while IFS=$'\t' read -r problem division expected; do
    [[ -n "${problem}" && -n "${division}" && -n "${expected}" ]] || continue
    if [[ ! -f "${problem}" ]]; then
        echo "problem not found: ${problem}" >&2
        exit 1
    fi
done <"${MANIFEST}"

RUN_CSV="${OUTPUT}/run.csv"
printf 'problem,division,expected,rep,arm,status,run_ms,search_ms,processed,generated,passive,lrs_discarded,self_check,probe_pressure,probe_from,probe_to,hardware,peak_mb\n' >"${RUN_CSV}"

arm_order() {
    local rep="$1"
    if ((rep % 2 == 1)); then
        printf '%s\n' "${ARM_LIST[@]}"
    else
        local i
        for ((i = ${#ARM_LIST[@]} - 1; i >= 0; i--)); do
            printf '%s\n' "${ARM_LIST[i]}"
        done
    fi
}

for ((rep = 1; rep <= REPS; rep++)); do
    mapfile -t order < <(arm_order "${rep}")
    for arm in "${order[@]}"; do
        while IFS=$'\t' read -r problem division expected; do
            [[ -n "${problem}" ]] || continue
            local_name="${problem//\//_}"
            local_name="${local_name%.p}"
            probe_modulation=1
            spread=uniform
            if [[ "${arm}" == control ]]; then
                probe_modulation=0
            else
                spread="${arm}"
            fi
            self_args=(--no-self-check)
            if [[ "${SELF_CHECK}" == "1" ]]; then
                self_args=(--self-check)
            fi

            printf '[screen] rep=%s arm=%s problem=%s\n' "${rep}" "${arm}" "${problem}"
            start="$(date +%s%3N)"
            taskset -c "${CPU_SET}" env \
                MRS_PREPHASE=1 \
                MRS_PREPHASE_MODULATION=1 \
                MRS_PREPHASE_PROBE_MODULATION="${probe_modulation}" \
                MRS_PREPHASE_PROBE_SPREAD="${spread}" \
                MRS_HARDWARE=casc \
                MRS_WORKERS="${WORKERS}" \
                MRS_MAX_MEMORY_MB="${MEMORY_MB}" \
                TPTP="${TPTP_ROOT}" \
                "${BINARY}" \
                --time "${TIME_LIMIT}" \
                --workers "${WORKERS}" \
                --pre-phase-probe \
                "${self_args[@]}" \
                "${problem}" \
                >"${OUTPUT}/${rep}-${local_name}-${arm}.stdout" \
                2>"${OUTPUT}/${rep}-${local_name}-${arm}.stderr"
            end="$(date +%s%3N)"

            stdout="${OUTPUT}/${rep}-${local_name}-${arm}.stdout"
            stderr="${OUTPUT}/${rep}-${local_name}-${arm}.stderr"
            status="$(awk '/^% SZS status / {print $4; exit}' "${stdout}" "${stderr}")"
            detail="$(awk '/^% SZS detail / {sub(/^% SZS detail /, ""); print; exit}' "${stdout}" "${stderr}")"
            refinement="$(awk '/^% Pre-phase probe refinement: pressure=/{sub(/^% Pre-phase probe refinement: /, ""); print; exit}' "${stderr}")"
            hardware="$(awk '/^% Hardware:/{sub(/^% Hardware: /, ""); gsub(/,/, ";"); print; exit}' "${stderr}")"
            peak="$(awk '/^% Peak memory usage:/{print $5; exit}' "${stdout}")"

            search_ms=0
            processed=0
            generated=0
            passive=0
            lrs=0
            self_check=''
            probe_pressure=''
            probe_from=''
            probe_to=''
            for token in ${detail}; do
                key="${token%%=*}"
                value="${token#*=}"
                case "${key}" in
                    elapsed_ms) search_ms="${value}" ;;
                    processed) processed="${value}" ;;
                    generated) generated="${value}" ;;
                    passive) passive="${value}" ;;
                    lrs_discarded) lrs="${value}" ;;
                    self_check) self_check="${value}" ;;
                esac
            done
            for token in ${refinement}; do
                key="${token%%=*}"
                value="${token#*=}"
                value="${value%,}"
                case "${key}" in
                    pressure) probe_pressure="${value}" ;;
                    lrs)
                        probe_from="${value%%->*}"
                        probe_to="${value#*->}"
                        ;;
                esac
            done

            printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,"%s",%s\n' \
                "${problem}" "${division}" "${expected}" "${rep}" "${arm}" \
                "${status}" "$((end - start))" "${search_ms}" "${processed}" \
                "${generated}" "${passive}" "${lrs}" "${self_check}" \
                "${probe_pressure}" "${probe_from}" "${probe_to}" "${hardware}" "${peak}" \
                >>"${RUN_CSV}"
        done <"${MANIFEST}"
    done
done

{
    printf 'arm,solves,certified,runs,mean_run_ms,mean_search_ms,refined\n'
    awk -F, '
        NR == 1 { next }
        {
            arm = $5;
            runs[arm]++;
            solved[arm] += ($6 == $3);
            wall[arm] += $7;
            search[arm] += $8;
            certified[arm] += ($13 == "Certified");
            refined[arm] += ($14 != "");
        }
        END {
            for (arm in runs) {
                print arm "," solved[arm] "," certified[arm] "," runs[arm] "," \
                      wall[arm] / runs[arm] "," search[arm] / runs[arm] "," refined[arm];
            }
        }
    ' "${RUN_CSV}" | sort
} >"${OUTPUT}/summary.csv"

printf '[screen] raw results: %s\n' "${RUN_CSV}"
printf '[screen] summary:\n'
cat "${OUTPUT}/summary.csv"
