#!/usr/bin/env bash
# Compare boundary modulation on archived TPTP rating-0 misses.
#
# Candidates are selected from a Codex SQLite snapshot: the selected full-corpus
# MRS run must have timed out/given up, the 30/240-second reference union must
# contain no raw solve, the TPTP header must say Theorem/Unsatisfiable with
# rating 0.0, and the current modulation thresholds must match the problem. One
# representative is retained per division,
# modulation profile, and TPTP domain so related variants do not dominate.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"

DB_PATH="${CODEX_DB_PATH:-/mnt/data/EDLA/codex-tptp-v10.0.0.db}"
TPTP_ROOT="${TPTP:-/mnt/data/EDLA/TPTP-v10.0.0}"
BINARY="${MRS_BINARY:-${ROOT}/target/release/mrs}"
SYSTEM_ID="${CODEX_SYSTEM_ID:-13}"
REFERENCE_SYSTEMS="${CODEX_REFERENCE_SYSTEMS:-9,10}"
TIME_LIMIT="${TIME_LIMIT:-10}"
WORKERS="${WORKERS:-4}"
REPS="${REPS:-2}"
SELECT_ONLY="${SELECT_ONLY:-0}"
PROBE_REFINEMENT="${PROBE_REFINEMENT:-0}"
PROBE_SPREAD="${PROBE_SPREAD:-uniform}"
OUTPUT="${OUTPUT:-${ROOT}/results/prephase/rating0-misses-$(date +%Y%m%d-%H%M%S)}"

if [[ "${1:-}" == "--help" || "${1:-}" == "-h" ]]; then
    cat <<'EOF'
Usage: prephase/rating_zero_misses.sh

Environment overrides:
  CODEX_DB_PATH         Codex database (read-only)
  CODEX_SYSTEM_ID       archived 30 s miss system (default 13)
  CODEX_REFERENCE_SYSTEMS  comma-separated 30/240 s reference union (default 9,10)
  TPTP                  TPTP v10.0.0 root
  MRS_BINARY            release prover binary
  TIME_LIMIT            seconds per problem (default 10)
  WORKERS               search workers (default 4)
  REPS                  alternating arm repetitions (default 2)
  PROBE_REFINEMENT      compare probe refinement only; both arms run the probe (default 0)
  PROBE_SPREAD          uniform, single, or alternating refined-slot distribution
  SELECT_ONLY           print the selected manifest and exit (default 0)
  OUTPUT                results directory
EOF
    exit 0
fi
if [[ ! "${SYSTEM_ID}" =~ ^[0-9]+$ ||
      ! "${REFERENCE_SYSTEMS}" =~ ^[0-9]+(,[0-9]+)*$ ||
      ! "${TIME_LIMIT}" =~ ^[0-9]+$ ||
      ! "${WORKERS}" =~ ^[0-9]+$ || ! "${REPS}" =~ ^[0-9]+$ ]]; then
    echo "system, time, worker, and repetition values must be positive integers" >&2
    exit 1
fi
if [[ "${PROBE_REFINEMENT}" != "0" && "${PROBE_REFINEMENT}" != "1" ]]; then
    echo "PROBE_REFINEMENT must be 0 or 1" >&2
    exit 1
fi
case "${PROBE_SPREAD}" in
    uniform|single|alternating) ;;
    *) echo "PROBE_SPREAD must be uniform, single, or alternating" >&2; exit 1 ;;
esac
if [[ "${SYSTEM_ID}" -le 0 || "${TIME_LIMIT}" -le 0 || "${WORKERS}" -le 0 || "${REPS}" -le 0 ]]; then
    echo "system, time, worker, and repetition values must be positive integers" >&2
    exit 1
fi

for executable in sqlite3 awk sha256sum; do
    if ! command -v "${executable}" >/dev/null 2>&1; then
        echo "missing required command: ${executable}" >&2
        exit 1
    fi
done
if [[ ! -f "${DB_PATH}" ]]; then
    echo "Codex database not found: ${DB_PATH}" >&2
    exit 1
fi
if [[ ! -x "${BINARY}" ]]; then
    echo "MRS binary not found: ${BINARY}; build target/release/mrs first" >&2
    exit 1
fi
if [[ ! -d "${TPTP_ROOT}/Problems" ]]; then
    echo "TPTP problem root not found: ${TPTP_ROOT}/Problems" >&2
    exit 1
fi

mkdir -p "${OUTPUT}"
MANIFEST="${OUTPUT}/candidates.tsv"
RUN_CSV="${OUTPUT}/run.csv"

sqlite3 -readonly -tabs "file:${DB_PATH}?immutable=1" >"${MANIFEST}" <<SQL
WITH misses AS (
    SELECT
        p.canonical_name,
        substr(p.canonical_name, 1, instr(p.canonical_name, '/') - 1) AS domain,
        p.casc_division,
        p.dialect,
        p.header_status,
        p.num_clauses,
        p.max_clause_len,
        p.max_term_depth,
        r.status AS archived_status,
        CASE
            WHEN p.num_clauses > 16384 THEN 'aggressive'
            WHEN p.num_clauses > 2048 OR p.max_clause_len >= 64 THEN 'early'
            WHEN p.max_term_depth >= 7 THEN 'retentive'
            WHEN p.max_clause_len >= 32 THEN 'width-only'
        END AS modulation
    FROM problem_profiles AS p
    JOIN results AS r
      ON r.problem_name = p.problem_name
     AND r.corpus = p.corpus
    WHERE r.system_id = ${SYSTEM_ID}
      AND p.header_rating = 0.0
      AND p.header_status IN ('Theorem', 'Unsatisfiable')
      AND p.dialect IN ('FOF', 'CNF')
      AND r.status NOT IN ('Theorem', 'Unsatisfiable')
      AND NOT EXISTS (
          SELECT 1
          FROM results AS solved
          WHERE solved.problem_name = p.problem_name
            AND solved.corpus = p.corpus
            AND solved.system_id IN (${REFERENCE_SYSTEMS})
            AND solved.status IN ('Theorem', 'Unsatisfiable')
      )
      AND (p.num_clauses > 2048 OR p.max_clause_len >= 32 OR p.max_term_depth >= 7)
), ranked AS (
    SELECT
        *,
        ROW_NUMBER() OVER (
            PARTITION BY casc_division, modulation, domain
            ORDER BY num_clauses DESC, max_term_depth DESC, canonical_name
        ) AS family_rank
    FROM misses
)
SELECT canonical_name, casc_division, dialect, header_status, num_clauses,
       max_clause_len, max_term_depth, archived_status, modulation
FROM ranked
WHERE family_rank = 1
ORDER BY casc_division, modulation, domain, canonical_name;
SQL

if [[ ! -s "${MANIFEST}" ]]; then
    echo "no rating-0 misses matched the selection query for system ${SYSTEM_ID}" >&2
    exit 1
fi

while IFS=$'\t' read -r canonical _; do
    problem="${TPTP_ROOT}/Problems/${canonical}"
    if [[ ! -f "${problem}" ]]; then
        echo "selected problem is missing from TPTP: ${problem}" >&2
        exit 1
    fi
done <"${MANIFEST}"

if [[ "${SELECT_ONLY}" == "1" ]]; then
    cat "${MANIFEST}"
    exit 0
fi

{
    printf 'db=%s\nsystem_id=%s\nreference_systems=%s\ntptp=%s\nbinary=%s\ntime_limit=%s\nworkers=%s\nreps=%s\nprobe_refinement=%s\nprobe_spread=%s\n' \
        "${DB_PATH}" "${SYSTEM_ID}" "${REFERENCE_SYSTEMS}" "${TPTP_ROOT}" \
        "${BINARY}" "${TIME_LIMIT}" "${WORKERS}" "${REPS}" \
        "${PROBE_REFINEMENT}" "${PROBE_SPREAD}"
    printf '\nBinary SHA-256: '
    sha256sum "${BINARY}" | awk '{print $1}'
    printf 'Git HEAD: '
    git -C "${ROOT}" rev-parse HEAD 2>/dev/null || printf 'unknown\n'
    if git -C "${ROOT}" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        if [[ -n "$(git -C "${ROOT}" status --porcelain)" ]]; then
            printf 'Git tree: dirty\n'
        else
            printf 'Git tree: clean\n'
        fi
    fi
    if [[ "${PROBE_REFINEMENT}" == "1" ]]; then
        printf '\nComparison: control=static modulation + diagnostic probe; candidate=probe-refined LRS\n'
    else
        printf '\nComparison: control=unmodulated route; candidate=static boundary modulation\n'
    fi
    printf '\nRelevant environment:\n'
    env | awk -F= '$1 ~ /^MRS_/ || $1 == "TPTP" {print}' | sort
} >"${OUTPUT}/experiment.txt"

printf 'problem,division,profile,expected,rep,arm,status,run_ms,search_ms,processed,generated,passive,lrs_discarded,weight_discarded,resource_reason,probe_pressure,probe_from,probe_to\n' >"${RUN_CSV}"

run_one() {
    local canonical="$1"
    local division="$2"
    local modulation="$3"
    local expected="$4"
    local rep="$5"
    local arm="$6"
    local enabled probe_enabled
    local -a probe_args=()
    if [[ "${PROBE_REFINEMENT}" == "1" ]]; then
        # Both arms pay the same probe cost. Only applying the resulting
        # refinement differs.
        enabled=1
        probe_args=(--pre-phase-probe)
        if [[ "${arm}" == candidate ]]; then
            probe_enabled=1
        else
            probe_enabled=0
        fi
    elif [[ "${arm}" == control ]]; then
        enabled=0
        probe_enabled=0
    else
        enabled=1
        probe_enabled=0
    fi

    local problem="${TPTP_ROOT}/Problems/${canonical}"
    local name="${canonical//\//_}"
    name="${name%.p}"
    local stdout="${OUTPUT}/${rep}-${name}-${arm}.stdout"
    local stderr="${OUTPUT}/${rep}-${name}-${arm}.stderr"
    local start end run_ms status detail
    start="$(date +%s%3N)"
    env \
        MRS_PREPHASE=1 \
        MRS_PREPHASE_MODULATION="${enabled}" \
        MRS_PREPHASE_PROBE_MODULATION="${probe_enabled}" \
        MRS_PREPHASE_PROBE_SPREAD="${PROBE_SPREAD}" \
        MRS_HARDWARE=adaptive \
        MRS_WORKERS="${WORKERS}" \
        TPTP="${TPTP_ROOT}" \
        "${BINARY}" \
        --time "${TIME_LIMIT}" \
        --workers "${WORKERS}" \
        --no-self-check \
        "${probe_args[@]}" \
        "${problem}" >"${stdout}" 2>"${stderr}"
    end="$(date +%s%3N)"
    run_ms=$((end - start))
    status="$(awk '/^% SZS status / {print $4; exit}' "${stdout}" "${stderr}")"
    detail="$(awk '/^% SZS detail / {sub(/^% SZS detail /, ""); print; exit}' "${stdout}" "${stderr}")"
    local refinement
    refinement="$(awk '/^% Pre-phase probe refinement: pressure=/{sub(/^% Pre-phase probe refinement: /, ""); print; exit}' "${stderr}")"

    local search_ms=0 processed=0 generated=0 passive=0 lrs=0 weight=0 reason=''
    local probe_pressure='' probe_from='' probe_to=''
    local token key value
    for token in ${detail}; do
        key="${token%%=*}"
        value="${token#*=}"
        case "${key}" in
            elapsed_ms) search_ms="${value}" ;;
            processed) processed="${value}" ;;
            generated) generated="${value}" ;;
            passive) passive="${value}" ;;
            lrs_discarded) lrs="${value}" ;;
            weight_discarded) weight="${value}" ;;
            resource_reason) reason="${value}" ;;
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

    printf '%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s,%s\n' \
        "${canonical}" "${division}" "${modulation}" "${expected}" "${rep}" \
        "${arm}" "${status}" "${run_ms}" "${search_ms}" "${processed}" \
        "${generated}" "${passive}" "${lrs}" "${weight}" "${reason}" \
        "${probe_pressure}" "${probe_from}" "${probe_to}" >>"${RUN_CSV}"
}

for ((rep = 1; rep <= REPS; rep++)); do
    if ((rep % 2 == 1)); then
        arms=(control candidate)
    else
        arms=(candidate control)
    fi
    for arm in "${arms[@]}"; do
        while IFS=$'\t' read -r canonical division _dialect expected _clauses _width _depth _status modulation; do
            printf '[rating0] rep=%s arm=%s problem=%s profile=%s\n' \
                "${rep}" "${arm}" "${canonical}" "${modulation}"
            run_one "${canonical}" "${division}" "${modulation}" "${expected}" "${rep}" "${arm}"
        done <"${MANIFEST}"
    done
done

awk -F, '
    NR == 1 { next }
    {
        count[$6]++;
        run_ms[$6] += $8;
        search_ms[$6] += $9;
        if ($7 == $4) {
            solved[$6]++;
        }
    }
    END {
        printf "arm,solved,runs,mean_run_ms,mean_search_ms\n";
        print "control," solved["control"] + 0 "," count["control"] "," \
              (count["control"] ? run_ms["control"] / count["control"] : 0) "," \
              (count["control"] ? search_ms["control"] / count["control"] : 0);
        print "candidate," solved["candidate"] + 0 "," count["candidate"] "," \
              (count["candidate"] ? run_ms["candidate"] / count["candidate"] : 0) "," \
              (count["candidate"] ? search_ms["candidate"] / count["candidate"] : 0);
    }
' "${RUN_CSV}" >"${OUTPUT}/summary.csv"

{
    printf 'problem,rep,control_status,candidate_status,control_run_ms,candidate_run_ms,delta\n'
    awk -F, '
        NR == 1 { next }
        {
            pair = $1 SUBSEP $5;
            expected[pair] = $4;
            status[pair SUBSEP $6] = $7;
            run_ms[pair SUBSEP $6] = $8;
            problem[pair] = $1;
            rep[pair] = $5;
        }
        END {
            for (pair in problem) {
                control = status[pair SUBSEP "control"];
                candidate = status[pair SUBSEP "candidate"];
                control_ok = control == expected[pair];
                candidate_ok = candidate == expected[pair];
                print problem[pair] "," rep[pair] "," control "," candidate "," \
                      run_ms[pair SUBSEP "control"] "," run_ms[pair SUBSEP "candidate"] "," \
                      (candidate_ok - control_ok);
            }
        }
    ' "${RUN_CSV}" | sort
} >"${OUTPUT}/pairs.csv"

awk -F, '
    NR == 1 { next }
    {
        pairs++;
        if ($3 == $4) { same++; }
        if ($7 == 1) { gains++; }
        if ($7 == -1) { losses++; }
    }
    END {
        printf "pairs,solved_gains,solved_losses,unchanged_status\n";
        printf "%d,%d,%d,%d\n", pairs + 0, gains + 0, losses + 0,
               same + 0;
    }
' "${OUTPUT}/pairs.csv" >"${OUTPUT}/paired-summary.csv"

{
    printf 'pressure,from,to,count\n'
    awk -F, '
        NR == 1 { next }
        $6 == "candidate" && $16 != "" {
            key = $16 SUBSEP $17 SUBSEP $18;
            count[key]++;
        }
        END {
            for (key in count) {
                split(key, part, SUBSEP);
                print part[1] "," part[2] "," part[3] "," count[key];
            }
        }
    ' "${RUN_CSV}" | sort
} >"${OUTPUT}/probe-refinements.csv"

printf '\n[rating0] candidates: %s\n' "${MANIFEST}"
printf '[rating0] raw results: %s\n' "${RUN_CSV}"
printf '[rating0] summary:\n'
cat "${OUTPUT}/summary.csv"
printf '[rating0] paired summary:\n'
cat "${OUTPUT}/paired-summary.csv"
if [[ "${PROBE_REFINEMENT}" == "1" ]]; then
    printf '[rating0] probe refinements:\n'
    cat "${OUTPUT}/probe-refinements.csv"
fi
