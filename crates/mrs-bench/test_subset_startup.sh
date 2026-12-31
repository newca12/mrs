#!/usr/bin/env bash
# Regression coverage for casc.sh subset resolution and remote campaign inputs.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/mrs-subset-startup.XXXXXX")"
trap 'rm -rf -- "${TMP_DIR}"' EXIT

TOOLS_BIN="${MRS_TOOLS_BIN:-${ROOT}/target/release/mrs_tools}"
if [[ ! -x "${TOOLS_BIN}" ]]; then
    echo "Build mrs_tools first: cargo build --release -p mrs-bench --bin mrs_tools" >&2
    exit 2
fi
export MRS_TOOLS_BIN="${TOOLS_BIN}"

FULL_ROOT="${TMP_DIR}/tptp"
mkdir -p "${FULL_ROOT}/Problems/EPS" "${FULL_ROOT}/Problems/EPU" "${FULL_ROOT}/Axioms"
printf '%s\n' 'fof(test_axiom, axiom, p(a)).' > "${FULL_ROOT}/Axioms/test.ax"

write_problem() {
    local path="$1"
    printf 'fof(%s, axiom, p(a)).\n' "${path##*/}" > "${path}"
}

for division in EPS EPU; do
    for problem in FAIL_01 FAIL_02 FAIL_03 SOLVED_01 ALPHA001-1 SHARED001-1; do
        write_problem "${FULL_ROOT}/Problems/${division}/${problem}.p"
    done
done
write_problem "${FULL_ROOT}/Problems/EPU/EPU_ONLY001-1.p"
mkdir -p "${FULL_ROOT}/Problems/EPU/archive/deeper"
write_problem "${FULL_ROOT}/Problems/EPU/archive/deeper/DEEP001-1.p"
mkdir -p "${FULL_ROOT}/Problems/EPS/EPSProblemFiles"
write_problem "${FULL_ROOT}/Problems/EPS/EPSProblemFiles/WRAPPED001-1.p"
cat > "${FULL_ROOT}/Problems/EPS/INCLUDE001-1.p" <<'PROBLEM'
include('Axioms/test.ax').
fof(include_goal, conjecture, p(a)).
PROBLEM

cat > "${TMP_DIR}/r1.csv" <<'CSV'
edition,division,problem,system,timeout,szs_status
fixture,eps,FAIL_01,mrs-certify,10,GaveUp
fixture,eps,FAIL_02,mrs-certify,10,Timeout
fixture,eps,FAIL_03,mrs-certify,10,GaveUp
fixture,eps,SOLVED_01,mrs-certify,10,Unsatisfiable
fixture,epu,FAIL_01,mrs-certify,10,GaveUp
fixture,epu,FAIL_02,mrs-certify,10,Timeout
fixture,epu,FAIL_03,mrs-certify,10,GaveUp
fixture,epu,SOLVED_01,mrs-certify,10,Unsatisfiable
CSV
: > "${TMP_DIR}/answers.tsv"

FAKE_BIN="${TMP_DIR}/fake-mrs"
cat > "${FAKE_BIN}" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
problem="${!#}"
args="$*"
soft_time=""
while (($#)); do
    if [[ "$1" == --time && $# -ge 2 ]]; then
        soft_time="$2"
        shift 2
    else
        shift
    fi
done
if [[ -n "${MRS_TEST_FIRST_INVOKE_FILE:-}" && ! -e "${MRS_TEST_FIRST_INVOKE_FILE}" ]]; then
    date +%s%N > "${MRS_TEST_FIRST_INVOKE_FILE}"
fi
printf '%s\t%s\t%s\t%s\t%s\n' \
    "${problem}" "${TPTP:-}" "${soft_time}" "${CASC_DIVISION:-}" "${args}" \
    >> "${MRS_TEST_INVOCATION_LOG}"
if [[ "${MRS_TEST_CHECK_INCLUDE:-0}" == 1 ]]; then
    [[ "${TPTP:-}" == "${MRS_TEST_EXPECT_TPTP}" ]]
    [[ "${problem}" == "${MRS_TEST_EXPECT_PROBLEM}" ]]
    [[ ! -L "${problem}" ]]
    grep -Fq "include('Axioms/test.ax')." "${problem}"
    [[ -f "${TPTP}/Axioms/test.ax" ]]
fi
echo "% SZS status GaveUp for ${problem##*/}"
FAKE
chmod +x "${FAKE_BIN}"

TEST_BIN="${TMP_DIR}/bin"
mkdir -p "${TEST_BIN}"
REAL_FIND="$(command -v find)"
cat > "${TEST_BIN}/find" <<'FIND_WRAPPER'
#!/usr/bin/env bash
set -euo pipefail
for arg in "$@"; do
    case "${arg}" in
        "${MRS_TEST_CORPUS_ROOT}"/*)
            printf '%s\n' "$*" >> "${MRS_TEST_FIND_LOG}"
            break
            ;;
    esac
done
exec "${MRS_TEST_REAL_FIND}" "$@"
FIND_WRAPPER
chmod +x "${TEST_BIN}/find"
export PATH="${TEST_BIN}:${PATH}"
export MRS_TEST_REAL_FIND="${REAL_FIND}"
export MRS_TEST_CORPUS_ROOT="${FULL_ROOT}"
export MRS_TEST_FIND_LOG="${TMP_DIR}/corpus-finds.log"
export MRS_TEST_INVOCATION_LOG="${TMP_DIR}/invocations.log"
export MRS_BINARY="${FAKE_BIN}"
export MRS_EPS_CERTIFY=0

run_casc() {
    local label="$1" root="$2" output="$3" divisions="$4" time_limit="$5"
    local tptp_root="${MRS_TEST_TPTP_ROOT:-${FULL_ROOT}}"
    shift 5
    : > "${MRS_TEST_INVOCATION_LOG}"
    : > "${MRS_TEST_FIND_LOG}"
    if ! env CASC_PROBLEMS_ROOT="${root}" TPTP="${tptp_root}" \
        CASC_ANSWERS_FILE="${TMP_DIR}/answers.tsv" \
        "${SCRIPT_DIR}/casc.sh" --edition fixture --systems mrs \
        --divisions "${divisions}" --time "${time_limit}" --jobs 1 \
        --output "${output}" "$@" > /dev/null 2> "${TMP_DIR}/${label}.log"; then
        cat "${TMP_DIR}/${label}.log" >&2
        return 1
    fi
}

jobs_projection() {
    awk -F, 'NR > 1 { print $2 "\t" $3 "\t" $5 }' "$1"
}

assert_jobs_equal() {
    local old_csv="$1" new_csv="$2" label="$3"
    if ! diff -u <(jobs_projection "${old_csv}") <(jobs_projection "${new_csv}"); then
        echo "${label}: old staged jobs differ from --subset jobs" >&2
        return 1
    fi
}

# Test-only temporary old-behavior oracle; the EXIT trap removes this fixture.
legacy_stage() {
    local subset_file="$1" default_division="$2" stage="$3"
    local entry division problem
    mkdir -p "${stage}"
    while IFS= read -r entry || [[ -n "${entry}" ]]; do
        [[ -n "${entry}" ]] || continue
        if [[ "${entry}" == */* ]]; then
            division="${entry%%/*}"
            problem="${entry##*/}"
        else
            division="${default_division}"
            problem="${entry}"
        fi
        division="${division^^}"
        mkdir -p "${stage}/${division}"
        ln -sf -- "${FULL_ROOT}/Problems/${division}/${problem}.p" \
            "${stage}/${division}/${problem}.p"
    done < "${subset_file}"
}

# Match remote-cert-campaign.sh's seeded R2 sampler exactly.
subset_problems() {
    awk -F, -v div="$2" 'NR>1 && $2==div && ($6=="GaveUp" || $6=="Timeout") {print $3}' "$1" \
        | shuf --random-source=<(yes "$4") -n "$3" 2>/dev/null \
        || awk -F, -v div="$2" 'NR>1 && $2==div && ($6=="GaveUp" || $6=="Timeout") {print $3}' "$1" | head -n "$3"
}

run_phase_pair() {
    local label="$1" divisions="$2" subset_file="$3" default_division="$4" time_limit="$5"
    local stage="${TMP_DIR}/${label}-stage"
    local old_out="${TMP_DIR}/${label}-old" new_out="${TMP_DIR}/${label}-new"
    local old_first="${TMP_DIR}/${label}-old-first" new_first="${TMP_DIR}/${label}-new-first"
    local start_ns old_ms new_ms

    start_ns="$(date +%s%N)"
    legacy_stage "${subset_file}" "${default_division}" "${stage}"
    export MRS_TEST_FIRST_INVOKE_FILE="${old_first}"
    run_casc "${label}-old" "${stage}" "${old_out}" "${divisions}" "${time_limit}"
    old_ms=$(( ($(cat "${old_first}") - start_ns) / 1000000 ))

    start_ns="$(date +%s%N)"
    export MRS_TEST_FIRST_INVOKE_FILE="${new_first}"
    run_casc "${label}-new" "${FULL_ROOT}" "${new_out}" "${divisions}" "${time_limit}" \
        --subset "${subset_file}"
    new_ms=$(( ($(cat "${new_first}") - start_ns) / 1000000 ))

    assert_jobs_equal "${old_out}/run.csv" "${new_out}/run.csv" "${label}"
    printf 'ms-to-first-invocation %-8s old-stage=%d ms new-direct=%d ms\n' \
        "${label}" "${old_ms}" "${new_ms}"
}

# R2: only fail-closed rows, sampled with seed 42, separately per division.
subset_problems "${TMP_DIR}/r1.csv" eps 2 42 > "${TMP_DIR}/r2-eps.txt"
subset_problems "${TMP_DIR}/r1.csv" epu 2 42 > "${TMP_DIR}/r2-epu.txt"
run_phase_pair R2-eps eps "${TMP_DIR}/r2-eps.txt" eps 60
run_phase_pair R2-epu epu "${TMP_DIR}/r2-epu.txt" epu 300

# R4: every fail-closed EPU row, without sampling.
awk -F, 'NR>1 && $2=="epu" && ($6=="GaveUp" || $6=="Timeout") {print $3}' \
    "${TMP_DIR}/r1.csv" > "${TMP_DIR}/r4-epu.txt"
run_phase_pair R4-epu epu "${TMP_DIR}/r4-epu.txt" epu 300

# R6: sample all statuses separately by division and qualify each request so
# duplicate problem IDs across divisions cannot broaden the staged selection.
: > "${TMP_DIR}/r6.txt"
for division in eps epu; do
    awk -F, -v div="${division}" 'NR>1 && $2==div {print $3}' "${TMP_DIR}/r1.csv" \
        | shuf -n 2 2>/dev/null \
        | awk -v div="${division}" 'NF {print div "/" $0}' \
        >> "${TMP_DIR}/r6.txt"
done
run_phase_pair R6-both eps,epu "${TMP_DIR}/r6.txt" eps 10

# Qualified and unqualified membership, case-folding, duplicate requests,
# unresolved-name warnings, resolved-file output, and a nested Problems/DIV root.
cat > "${TMP_DIR}/membership.txt" <<'SUBSET'
eps/alpha001-1
EPS/ALPHA001-1
ALPHA001-1
shared001-1
epu/EPU_ONLY001-1
eps/NOPE001-1
SUBSET
export MRS_TEST_FIRST_INVOKE_FILE=""
membership_out="${TMP_DIR}/membership-out"
run_casc membership "${FULL_ROOT}" "${membership_out}" eps,epu 5 \
    --subset "${TMP_DIR}/membership.txt" \
    --subset-list-out "${TMP_DIR}/membership-resolved.txt"
[[ "$(wc -l < "${MRS_TEST_INVOCATION_LOG}")" -eq 5 ]]
grep -Fq "subset: 5 problem name(s)" "${TMP_DIR}/membership.log"
grep -Fq "subset entry 'eps/NOPE001-1'" "${TMP_DIR}/membership.log"
cmp "${membership_out}/subset_resolved.txt" "${TMP_DIR}/membership-resolved.txt"
cat > "${TMP_DIR}/expected-resolved.txt" <<'RESOLVED'
eps/ALPHA001-1
eps/SHARED001-1
epu/ALPHA001-1
epu/EPU_ONLY001-1
epu/SHARED001-1
RESOLVED
cmp "${TMP_DIR}/expected-resolved.txt" "${TMP_DIR}/membership-resolved.txt"

# A qualified request stays in its named division even when the same ID exists
# in another division; the historical DIVProblemFiles layout remains resolvable.
printf '%s\n' 'eps/ALPHA001-1' 'eps/WRAPPED001-1' 'epu/EPU_ONLY001-1' \
    > "${TMP_DIR}/qualified.txt"
export MRS_TEST_FIRST_INVOKE_FILE=""
qualified_out="${TMP_DIR}/qualified-out"
run_casc qualified "${FULL_ROOT}" "${qualified_out}" eps,epu 5 \
    --subset "${TMP_DIR}/qualified.txt"
[[ "$(awk 'NR > 1 { count++ } END { print count+0 }' "${qualified_out}/run.csv")" -eq 3 ]]
if awk -F, 'NR > 1 && $2=="epu" && $3=="ALPHA001-1" { found=1 } END { exit !found }' \
    "${qualified_out}/run.csv"; then
    echo "qualified eps request leaked into epu" >&2
    exit 1
fi
grep -Fq "/Problems/EPS/EPSProblemFiles/WRAPPED001-1.p" "${MRS_TEST_INVOCATION_LOG}"
printf '%s\n' 'eps/ALPHA001-1' > "${TMP_DIR}/qualified-eps-only.txt"
export MRS_TEST_FIRST_INVOKE_FILE=""
qualified_eps_out="${TMP_DIR}/qualified-eps-out"
run_casc qualified-eps-only "${FULL_ROOT}" "${qualified_eps_out}" eps,epu 5 \
    --subset "${TMP_DIR}/qualified-eps-only.txt"
[[ "$(awk 'NR > 1 { count++ } END { print count+0 }' "${qualified_eps_out}/run.csv")" -eq 1 ]]
! grep -Fq "no list or problem directory for division 'epu'" \
    "${TMP_DIR}/qualified-eps-only.log"
[[ ! -s "${MRS_TEST_FIND_LOG}" ]]

# Deep wrappers and case-only path differences use one lazy division index;
# they still resolve to the original path and do not lose absent-name warnings.
printf '%s\n' 'deep001-1' 'eps/include001-1' > "${TMP_DIR}/fallback.txt"
export MRS_TEST_FIRST_INVOKE_FILE=""
fallback_out="${TMP_DIR}/fallback-out"
run_casc fallback "${FULL_ROOT}" "${fallback_out}" eps,epu 5 \
    --subset "${TMP_DIR}/fallback.txt"
[[ "$(wc -l < "${MRS_TEST_FIND_LOG}")" -eq 2 ]]
grep -Fq "Problems/EPU" "${MRS_TEST_FIND_LOG}"
grep -Fq "/Problems/EPU/archive/deeper/DEEP001-1.p" "${MRS_TEST_INVOCATION_LOG}"
[[ -f "${fallback_out}/.requested-eps.list" && -f "${fallback_out}/.requested-epu.list" ]]

# A directly addressable include-dependent problem must reach the invocation
# from the original TPTP tree with the complete Axioms root still exported.
printf '%s\n' 'EPS/INCLUDE001-1' 'INCLUDE001-1' > "${TMP_DIR}/include-subset.txt"
export MRS_TEST_CHECK_INCLUDE=1
export MRS_TEST_EXPECT_TPTP="${FULL_ROOT}"
export MRS_TEST_EXPECT_PROBLEM="${FULL_ROOT}/Problems/EPS/INCLUDE001-1.p"
include_out="${TMP_DIR}/include-out"
run_casc include "${FULL_ROOT}" "${include_out}" eps 5 \
    --subset "${TMP_DIR}/include-subset.txt"
[[ ! -s "${MRS_TEST_FIND_LOG}" ]]
[[ "$(wc -l < "${MRS_TEST_INVOCATION_LOG}")" -eq 1 ]]
grep -Fq "${MRS_TEST_EXPECT_PROBLEM}" "${MRS_TEST_INVOCATION_LOG}"
unset MRS_TEST_CHECK_INCLUDE MRS_TEST_EXPECT_TPTP MRS_TEST_EXPECT_PROBLEM

# A full TPTP tree uses native domains rather than CASC division folders. The
# subset's division qualifier must still control job metadata, timeout, and the
# MRS schedule while original native-domain paths retain the include root.
GENERIC_ROOT="${TMP_DIR}/generic-tptp"
mkdir -p "${GENERIC_ROOT}/Problems/GRP" "${GENERIC_ROOT}/Problems/HWV" \
    "${GENERIC_ROOT}/Problems/ALT" "${GENERIC_ROOT}/Axioms" "${GENERIC_ROOT}/Scripts"
write_problem "${GENERIC_ROOT}/Problems/GRP/GRP001-1.p"
write_problem "${GENERIC_ROOT}/Problems/HWV/HWV002-1.p"
write_problem "${GENERIC_ROOT}/Problems/ALT/ODD003-1.p"
cat > "${TMP_DIR}/generic-subset.txt" <<'GENERIC_SUBSET'
feq/grp001-1
fne/GRP001-1
ueq/ODD003-1
eps/MISSING999-1
GENERIC_SUBSET
export MRS_TEST_TPTP_ROOT="${GENERIC_ROOT}"
export MRS_TEST_CORPUS_ROOT="${GENERIC_ROOT}"
export MRS_PREPHASE=0
generic_out="${TMP_DIR}/generic-out"
run_casc generic-tptp "${GENERIC_ROOT}" "${generic_out}" feq,fne,ueq,eps 5 \
    --subset "${TMP_DIR}/generic-subset.txt" \
    --time-feq 7 --time-fne 9 --time-ueq 11 --time-eps 13
[[ "$(awk 'NR > 1 { count++ } END { print count+0 }' "${generic_out}/run.csv")" -eq 3 ]]
[[ "$(wc -l < "${generic_out}/subset_resolved.txt")" -eq 3 ]]
grep -Fq "subset entry 'eps/MISSING999-1'" "${TMP_DIR}/generic-tptp.log"
grep -Fq "${GENERIC_ROOT}/Problems/ALT/ODD003-1.p" "${MRS_TEST_INVOCATION_LOG}"
awk -F, '
    NR > 1 {
        expected = ($2 == "feq" ? 7 : $2 == "fne" ? 9 : $2 == "ueq" ? 11 : -1)
        if ($5 != expected) exit 1
        count[$2]++
    }
    END { exit !(count["feq"] == 1 && count["fne"] == 1 && count["ueq"] == 1) }
' "${generic_out}/run.csv"
awk -F '\t' '
    $4 == "feq" && $3 == 5 && $5 ~ /--schedule casc_feq/ { feq=1 }
    $4 == "fne" && $3 == 7 && $5 ~ /--schedule casc_fne/ { fne=1 }
    $4 == "ueq" && $3 == 9 && $5 ~ /--schedule casc_ueq/ { ueq=1 }
    END { exit !(NR == 3 && feq && fne && ueq) }
' "${MRS_TEST_INVOCATION_LOG}"
[[ ! -s "${MRS_TEST_FIND_LOG}" ]]
unset MRS_TEST_TPTP_ROOT MRS_PREPHASE
export MRS_TEST_CORPUS_ROOT="${FULL_ROOT}"

# An all-missing subset warns and fails closed instead of reporting an empty run.
printf '%s\n' 'eps/ABSENT001-1' > "${TMP_DIR}/missing.txt"
missing_out="${TMP_DIR}/missing-out"
if run_casc missing "${FULL_ROOT}" "${missing_out}" eps 5 \
    --subset "${TMP_DIR}/missing.txt" --allow-empty-subset; then
    echo "all-missing subset unexpectedly succeeded" >&2
    exit 1
fi
grep -Fq "matched no problem" "${TMP_DIR}/missing.log"
grep -Fq "ERROR: no problem in --subset" "${TMP_DIR}/missing.log"

# The campaign's explicit empty-selection mode retains the old staged-run
# behavior without masking a nonempty all-missing subset.
: > "${TMP_DIR}/empty.txt"
empty_reject_out="${TMP_DIR}/empty-reject-out"
if run_casc empty-reject "${FULL_ROOT}" "${empty_reject_out}" eps 5 \
    --subset "${TMP_DIR}/empty.txt"; then
    echo "empty subset unexpectedly succeeded without the explicit opt-in" >&2
    exit 1
fi
grep -Fq "ERROR: no problem in --subset" "${TMP_DIR}/empty-reject.log"
empty_out="${TMP_DIR}/empty-out"
export MRS_TEST_FIRST_INVOKE_FILE=""
run_casc empty "${FULL_ROOT}" "${empty_out}" eps 5 \
    --subset "${TMP_DIR}/empty.txt" --allow-empty-subset
[[ "$(wc -l < "${empty_out}/run.csv")" -eq 1 ]]
[[ ! -s "${empty_out}/subset_resolved.txt" ]]

echo "casc subset startup and selection contract: ok"
