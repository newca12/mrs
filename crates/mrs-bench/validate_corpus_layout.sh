#!/usr/bin/env bash
# Validate the canonical layout produced by setup.sh.
#
# Usage: validate_corpus_layout.sh [--edition EDITION] <corpus-root>
set -euo pipefail
export LC_ALL=C

usage() {
    echo "Usage: $0 [--edition EDITION] <corpus-root>" >&2
    exit 2
}

EDITION=""
ROOT=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --edition)
            [[ $# -ge 2 ]] || usage
            EDITION="$2"
            shift 2
            ;;
        -*) usage ;;
        *)
            [[ -z "${ROOT}" ]] || usage
            ROOT="$1"
            shift
            ;;
    esac
done

[[ -n "${ROOT}" ]] || usage
if [[ ! -d "${ROOT}" ]]; then
    echo "Corpus root is not a directory: ${ROOT}" >&2
    exit 1
fi
ROOT="$(cd "${ROOT}" && pwd -P)"

errors=0
report() {
    echo "ERROR: $*" >&2
    errors=$((errors + 1))
}

if [[ -e "${ROOT}/Problems" ]]; then
    report "legacy Problems/ wrapper remains under ${ROOT}"
fi

if [[ ! -d "${ROOT}/lists" ]]; then
    report "missing lists/ directory"
fi

while IFS= read -r -d '' symlink; do
    report "canonical corpus contains symlink: ${symlink#"${ROOT}/"}"
done < <(find "${ROOT}" -type l -print0 2>/dev/null)

# Every problem must be at exactly <DIV>/<problem>.p. This also rejects
# <DIV>/<DIV>ProblemFiles archives and the old edition-level Problems/ root.
while IFS= read -r -d '' problem_file; do
    relative="${problem_file#"${ROOT}/"}"
    division="${relative%%/*}"
    filename="${relative#*/}"
    if [[ "${relative}" != */* || "${filename}" == */* ]]; then
        report "problem is not at <DIV>/<name>.p: ${relative}"
        continue
    fi
    case "${division}" in
        Axioms|lists|Problems)
            report "problem is below reserved directory ${division}/: ${relative}"
            continue
            ;;
    esac
    if [[ "${division}" != "${division^^}" || "${filename}" != *.p ]]; then
        report "non-canonical problem path: ${relative}"
    fi
done < <(find -L "${ROOT}" -type f -name '*.p' -print0 2>/dev/null)

# Axiom directories are never nested below a division or Problems/ in the
# normalized local corpus. CASC-J12 deliberately has no local Axioms tree.
while IFS= read -r -d '' axioms_dir; do
    if [[ "${axioms_dir}" != "${ROOT}/Axioms" ]]; then
        report "non-canonical Axioms directory: ${axioms_dir#"${ROOT}/"}"
    fi
done < <(find -L "${ROOT}" -type d -name Axioms -print0 2>/dev/null)

case "${EDITION}" in
    casc-j12)
        if [[ -d "${ROOT}/Axioms" ]]; then
            report "CASC-J12 must use the external TPTP Axioms tree"
        fi
        ;;
    casc-29|casc-30|casc-j13)
        if [[ ! -d "${ROOT}/Axioms" ]] ||
           ! find -L "${ROOT}/Axioms" -type f -name '*.ax' -print -quit 2>/dev/null | grep -q .; then
            report "${EDITION} requires a canonical Axioms/ tree"
        fi
        ;;
esac

problem_dirs=()
if [[ -d "${ROOT}" ]]; then
    shopt -s nullglob
    for directory in "${ROOT}"/*/; do
        division="$(basename "${directory%/}")"
        case "${division}" in
            Axioms|lists|Problems) continue ;;
        esac
        if find -L "${directory}" -maxdepth 1 -type f -name '*.p' -print -quit 2>/dev/null | grep -q .; then
            problem_dirs+=("${division}")
        else
            report "unexpected top-level directory without direct problem files: ${division}/"
        fi
    done
    shopt -u nullglob
fi

if [[ ${#problem_dirs[@]} -eq 0 ]]; then
    report "no canonical division problem directories found"
fi

for division in "${problem_dirs[@]}"; do
    if [[ "${division}" != "${division^^}" ]]; then
        report "division directory must be uppercase: ${division}"
        continue
    fi

    list="${ROOT}/lists/${division,,}.list"
    if [[ ! -f "${list}" || ! -s "${list}" ]]; then
        report "missing or empty list for ${division}: lists/${division,,}.list"
        continue
    fi

    declare -A listed=()
    line_number=0
    previous=""
    while IFS= read -r problem || [[ -n "${problem}" ]]; do
        line_number=$((line_number + 1))
        if [[ -z "${problem}" || "${problem}" == *[[:space:]]* || "${problem}" == */* || "${problem}" == \#* || "${problem}" == *.p ]]; then
            report "invalid entry at ${list#"${ROOT}/"}:${line_number}: '${problem}'"
            continue
        fi
        if [[ -n "${listed[${problem}]+x}" ]]; then
            report "duplicate entry ${problem} at ${list#"${ROOT}/"}:${line_number}"
            continue
        fi
        if [[ -n "${previous}" && "${previous}" > "${problem}" ]]; then
            report "list is not LC_ALL=C sorted: ${list#"${ROOT}/"}:${line_number}"
        fi
        previous="${problem}"
        listed["${problem}"]=1
        if [[ ! -f "${ROOT}/${division}/${problem}.p" ]]; then
            report "list entry has no problem file: ${division}/${problem}.p"
        fi
    done < "${list}"

    while IFS= read -r -d '' problem_file; do
        problem="$(basename "${problem_file}" .p)"
        if [[ -z "${listed[${problem}]+x}" ]]; then
            report "problem file is missing from lists/${division,,}.list: ${division}/${problem}.p"
        fi
    done < <(find -L "${ROOT}/${division}" -maxdepth 1 -type f -name '*.p' -print0 2>/dev/null)
    unset listed previous line_number
done

if [[ -d "${ROOT}/lists" ]]; then
    while IFS= read -r -d '' nested_list; do
        report "list is not directly below lists/: ${nested_list#"${ROOT}/"}"
    done < <(find -L "${ROOT}/lists" -mindepth 2 -type f -name '*.list' -print0 2>/dev/null)

    shopt -s nullglob
    for list in "${ROOT}/lists"/*.list; do
        name="$(basename "${list}" .list)"
        if [[ "${name}" != "${name,,}" || ! -d "${ROOT}/${name^^}" ]]; then
            report "list has no canonical division directory: ${list#"${ROOT}/"}"
            continue
        fi
        if [[ ! -s "${list}" ]]; then
            report "empty list: ${list#"${ROOT}/"}"
        fi
        if ! find -L "${ROOT}/${name^^}" -maxdepth 1 -type f -name '*.p' -print -quit 2>/dev/null | grep -q .; then
            report "list has no direct problem files: ${list#"${ROOT}/"}"
        fi
    done
    shopt -u nullglob
fi

if ((errors > 0)); then
    echo "Corpus layout validation failed with ${errors} error(s)." >&2
    exit 1
fi

echo "Corpus layout is canonical: ${ROOT}"
