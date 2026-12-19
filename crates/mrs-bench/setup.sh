#!/usr/bin/env bash
# crates/mrs-bench/setup.sh
# Downloads and extracts a CASC problem archive.
#
# Usage: crates/mrs-bench/setup.sh [--edition casc-30|casc-j13|casc-j12|casc-29]
#                                  [--problems-archive <Problems.tgz>]
#
# --problems-archive installs an already-downloaded Problems.tgz without
# replacing it. By default, the script downloads the official edition archive.
# Official archives use different wrappers, but this script normalizes every
# local installation to <edition>/<DIV>/*.p plus <edition>/Axioms/. CASC-29
# bundles its Axioms/ tree inside Problems.tgz; CASC-30 and CASC-J13 publish a
# separate Axioms.tgz.
#
# CASC-J12 uses TPTP v9.0.0 and publishes no edition-local Axioms.tgz. Download
# the full TPTP-v9.0.0 distribution separately and set TPTP to that extracted
# root when running the benchmark, so %include directives resolve against the
# same library release used by the competition.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

EDITION="casc-30"
PROBLEMS_ARCHIVE="${CASC_PROBLEMS_ARCHIVE:-}"
while [[ $# -gt 0 ]]; do
    case "$1" in
        --edition)
            [[ $# -ge 2 ]] || { echo "--edition requires a value" >&2; exit 2; }
            EDITION="$2"
            shift 2
            ;;
        --problems-archive)
            [[ $# -ge 2 ]] || { echo "--problems-archive requires a file" >&2; exit 2; }
            PROBLEMS_ARCHIVE="$2"
            shift 2
            ;;
        *) echo "Unknown argument: $1" >&2; exit 1 ;;
    esac
done

case "${EDITION}" in
    casc-30)
        BASE_URL="https://tptp.org/CASC/30"
        DEST="${SCRIPT_DIR}/problems/casc-30"
        ;;
    casc-j13)
        BASE_URL="https://tptp.org/CASC/J13"
        DEST="${SCRIPT_DIR}/problems/casc-j13"
        DOWNLOAD_AXIOMS=1
        ;;
    casc-j12)
        BASE_URL="https://tptp.org/CASC/J12"
        DEST="${SCRIPT_DIR}/problems/casc-j12"
        DOWNLOAD_AXIOMS=0
        ;;
    casc-29)
        BASE_URL="https://tptp.org/CASC/29"
        DEST="${SCRIPT_DIR}/problems/casc-29"
        DOWNLOAD_AXIOMS=0
        ;;
    *)
        echo "Unknown edition: ${EDITION}" >&2
        echo "Supported: casc-30, casc-j13, casc-j12, casc-29" >&2
        exit 1
        ;;
esac

if [[ "${EDITION}" == "casc-30" ]]; then
    DOWNLOAD_AXIOMS=1
fi
if [[ -n "${PROBLEMS_ARCHIVE}" && ! -f "${PROBLEMS_ARCHIVE}" ]]; then
    echo "Problems archive not found: ${PROBLEMS_ARCHIVE}" >&2
    exit 2
fi
if [[ -n "${PROBLEMS_ARCHIVE}" ]]; then
    PROBLEMS_ARCHIVE="$(cd "$(dirname "${PROBLEMS_ARCHIVE}")" && pwd -P)/$(basename "${PROBLEMS_ARCHIVE}")"
fi

mkdir -p "${DEST}"

download_and_extract() {
    local name="$1"          # e.g. Problems or Axioms
    local url="${BASE_URL}/${name}.tgz"
    local archive="${DEST}/${name}.tgz"
    local dest_check

    # Archives have used both direct division directories and a Problems/
    # prefix. Count recursively so either layout is recognized as already
    # installed.
    if [[ "${name}" == "Problems" ]]; then
        dest_check="${DEST}"
    else
        dest_check="${DEST}/${name}"
    fi

    local count=0
    if [[ -d "${dest_check}" ]]; then
        if [[ "${name}" == "Problems" ]]; then
            count=$(find -L "${dest_check}" -type f -name "*.p" 2>/dev/null | wc -l)
        else
            count=$(find -L "${dest_check}" -type f -name "*.ax" 2>/dev/null | wc -l)
        fi
    fi

    if [[ "${count}" -gt 0 ]]; then
        echo "[setup] ${name} already present (${count} files) — skipping download."
        return
    fi

    local remove_archive=0
    if [[ "${name}" == "Problems" && -n "${PROBLEMS_ARCHIVE}" ]]; then
        archive="${PROBLEMS_ARCHIVE}"
        echo "[setup] Using local ${archive} ..."
    else
        echo "[setup] Downloading ${url} ..."
        curl --fail --location --continue-at - --progress-bar \
             --output "${archive}" "${url}"
        remove_archive=1
    fi

    echo "[setup] Extracting ${archive} ..."
    # Show the top-level entries so we know the archive layout. Old official
    # CASC archives can carry macOS xattrs that GNU tar warns about; stderr from
    # this listing is deliberately hidden because extraction errors still fail
    # below and are not suppressed.
    echo "[setup] Archive top-level entries:"
    tar -tzf "${archive}" 2>/dev/null | awk -F'/' '{print $1}' | sort -u | head -20 | sed 's/^/[setup]   /'
    tar -xzf "${archive}" -C "${DEST}" 2> >(grep -v 'LIBARCHIVE\.xattr' >&2)
    if [[ "${remove_archive}" -eq 1 ]]; then
        rm -f "${archive}"
    fi

    local count
    count=$(find -L "${dest_check}" \( -name "*.p" -o -name "*.ax" \) 2>/dev/null | wc -l) || true
    if [[ "${count:-0}" -gt 0 ]]; then
        echo "[setup] ${name}/ extracted: ${count} files."
    else
        echo "[setup] WARNING: ${dest_check}/ not found after extraction."
        echo "[setup]          The archive may use a different layout — check entries above."
    fi
}

download_and_extract "Problems"
if [[ "${DOWNLOAD_AXIOMS}" -eq 1 ]]; then
    download_and_extract "Axioms"
elif [[ "${EDITION}" == "casc-29" ]]; then
    echo "[setup] CASC-29 bundles its Axioms/ tree inside Problems.tgz."
else
    echo "[setup] CASC-J12 has no Axioms.tgz; use the full TPTP v9.0.0 library for includes."
fi

setup_error() {
    echo "[setup] ERROR: $*" >&2
    exit 1
}

move_unique_file() {
    local source_file="$1" target_file="$2"
    [[ "${source_file}" != "${target_file}" ]] || return 0
    mkdir -p "$(dirname "${target_file}")"
    if [[ -e "${target_file}" || -L "${target_file}" ]]; then
        if [[ -f "${source_file}" && -f "${target_file}" ]] &&
           cmp -s -- "${source_file}" "${target_file}"; then
            rm -f -- "${source_file}"
        else
            setup_error "conflicting files while normalizing corpus: ${source_file} and ${target_file}"
        fi
    else
        mv -- "${source_file}" "${target_file}"
    fi
}

# Merge a legacy tree without overwriting a distinct canonical file. Identical
# duplicates are removed, which also makes interrupted/partially migrated
# installations safe to rerun.
merge_tree() {
    local source_root="$1" target_root="$2" relative source_file target_file
    [[ -d "${source_root}" ]] || return 0
    [[ "${source_root}" != "${target_root}" ]] || return 0

    local unexpected
    unexpected="$(find "${source_root}" -mindepth 1 -not -type f -not -type d -print -quit 2>/dev/null)"
    [[ -z "${unexpected}" ]] || setup_error "unsupported entry in ${source_root}: ${unexpected}"

    if [[ ! -e "${target_root}" && ! -L "${target_root}" ]]; then
        mkdir -p "$(dirname "${target_root}")"
        mv -- "${source_root}" "${target_root}"
        return 0
    fi

    mkdir -p "${target_root}"
    while IFS= read -r -d '' source_file; do
        relative="${source_file#"${source_root}/"}"
        target_file="${target_root}/${relative}"
        move_unique_file "${source_file}" "${target_file}"
    done < <(find "${source_root}" -type f -print0)

    find "${source_root}" -depth -type d -empty -delete
    if [[ -e "${source_root}" ]]; then
        setup_error "could not finish merging ${source_root} into ${target_root}"
    fi
}

# Flatten every problem file in an archive division to <edition>/<DIV>/<name>.p.
# All known archive variants use either direct files or a DIVProblemFiles child.
normalize_division() {
    local source_root="$1" division="$2"
    local target_root="${DEST}/${division^^}" unexpected problem_file filename target_file

    unexpected="$(find "${source_root}" -mindepth 1 -not -type f -not -type d -print -quit 2>/dev/null)"
    [[ -z "${unexpected}" ]] || setup_error "unsupported entry in ${source_root}: ${unexpected}"
    unexpected="$(find "${source_root}" -type f ! -name '*.p' -print -quit 2>/dev/null)"
    [[ -z "${unexpected}" ]] || setup_error "non-problem file in division ${source_root}: ${unexpected}"

    if [[ ! -e "${target_root}" && ! -L "${target_root}" ]]; then
        local wrapper="${source_root}/${division^^}ProblemFiles"
        if [[ ! -d "${wrapper}" ]]; then
            wrapper="${source_root}/${division,,}ProblemFiles"
        fi
        local direct_problem other_directory wrapper_problem nested_problem
        direct_problem="$(find "${source_root}" -mindepth 1 -maxdepth 1 -type f -name '*.p' -print -quit 2>/dev/null)"
        if [[ -d "${wrapper}" ]] && [[ -z "${direct_problem}" ]]; then
            other_directory="$(find "${source_root}" -mindepth 1 -maxdepth 1 -type d ! -path "${wrapper}" -print -quit 2>/dev/null)"
            wrapper_problem="$(find "${wrapper}" -mindepth 1 -maxdepth 1 -type f -name '*.p' -print -quit 2>/dev/null)"
            nested_problem="$(find "${wrapper}" -mindepth 2 -type f -name '*.p' -print -quit 2>/dev/null)"
            if [[ -z "${other_directory}" && -n "${wrapper_problem}" && -z "${nested_problem}" ]]; then
                mkdir -p "$(dirname "${target_root}")"
                mv -- "${wrapper}" "${target_root}"
                rmdir "${source_root}"
                return 0
            fi
        elif [[ -z "$(find "${source_root}" -mindepth 1 -maxdepth 1 -type d -print -quit 2>/dev/null)" ]] &&
             [[ -n "${direct_problem}" ]]; then
            mkdir -p "$(dirname "${target_root}")"
            mv -- "${source_root}" "${target_root}"
            return 0
        fi
    fi

    mkdir -p "${target_root}"
    while IFS= read -r -d '' problem_file; do
        filename="$(basename "${problem_file}")"
        target_file="${target_root}/${filename}"
        move_unique_file "${problem_file}" "${target_file}"
    done < <(find "${source_root}" -type f -name '*.p' -print0)

    find "${source_root}" -depth -type d -empty -delete
}

normalize_corpus_layout() {
    local legacy_root="${DEST}/Problems" source_root division
    if [[ -d "${legacy_root}/Axioms" ]]; then
        merge_tree "${legacy_root}/Axioms" "${DEST}/Axioms"
    fi
    if [[ -d "${legacy_root}/lists" ]]; then
        merge_tree "${legacy_root}/lists" "${DEST}/lists"
    fi

    if [[ -d "${legacy_root}" ]]; then
        shopt -s nullglob
        local legacy_divisions=("${legacy_root}"/*/)
        shopt -u nullglob
        for source_root in "${legacy_divisions[@]}"; do
            division="$(basename "${source_root%/}")"
            normalize_division "${source_root%/}" "${division}"
        done
        find "${legacy_root}" -depth -type d -empty -delete
        if [[ -e "${legacy_root}" ]]; then
            setup_error "legacy wrapper remains after normalization: ${legacy_root}"
        fi
    fi

    # Revisit direct roots as well. This handles a flat archive that still uses
    # <DIV>/<DIV>ProblemFiles, lowercase division names, or a previous partial
    # migration mixed with canonical files.
    shopt -s nullglob
    local direct_divisions=("${DEST}"/*/)
    shopt -u nullglob
    for source_root in "${direct_divisions[@]}"; do
        source_root="${source_root%/}"
        division="$(basename "${source_root}")"
        case "${division}" in
            Axioms|lists|Problems) continue ;;
        esac
        normalize_division "${source_root}" "${division}"
    done
}

normalize_corpus_layout
echo "[setup] Normalized corpus layout under ${DEST}"

# Rebuild lists from the canonical division files. This removes stale entries
# from interrupted installations and guarantees a list/file bijection.
mkdir -p "${DEST}/lists"
shopt -s nullglob
old_lists=("${DEST}/lists"/*.list)
shopt -u nullglob
rm -f -- "${old_lists[@]}"

shopt -s nullglob
division_dirs=("${DEST}"/*/)
shopt -u nullglob
for d_path in "${division_dirs[@]}"; do
    d="$(basename "${d_path%/}")"
    case "${d}" in
        Axioms|lists|Problems) continue ;;
    esac

    list_file="${DEST}/lists/${d,,}.list"
    find -L "${d_path}" -maxdepth 1 -type f -name '*.p' -exec basename {} .p \; \
        | LC_ALL=C sort > "${list_file}"
    if [[ -s "${list_file}" ]]; then
        echo "[setup] Generated list for division '${d,,}' with $(wc -l < "${list_file}") problems."
    else
        rm -f -- "${list_file}"
    fi
done

bash "${SCRIPT_DIR}/validate_corpus_layout.sh" --edition "${EDITION}" "${DEST}"

echo ""
echo "[setup] Done. Problem corpus: ${DEST}"
if [[ "${EDITION}" == "casc-j12" ]]; then
    echo "[setup] CASC-J12 used TPTP v9.0.0 (the full distribution expands to about 9.8 GB):"
    echo "        https://tptp.org/TPTP/Distribution/TPTP-v9.0.0.tgz"
    echo "        TPTP=/path/to/TPTP-v9.0.0 CASC_PROBLEMS_ROOT=${DEST} crates/mrs-bench/casc.sh --edition casc-j12 --systems mrs --casc-times --jobs 1"
else
    echo "[setup] Set TPTP=${DEST} before running mrs so %include resolves."
    echo "        Example: TPTP=${DEST} crates/mrs-bench/casc.sh --edition ${EDITION} --systems mrs --divisions fne"
fi
