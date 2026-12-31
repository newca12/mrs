#!/usr/bin/env bash
# crates/mrs-bench/systems/mrs/invoke.sh
# Usage: invoke.sh <problem_path> <time_limit_secs>
# Writes all output to stdout; exits with any code.
set -euo pipefail

PROBLEM="${1:?Usage: invoke.sh <problem_path> <time_limit_secs>}"
TIME_LIMIT="${2:?Usage: invoke.sh <problem_path> <time_limit_secs>}"

# Resolve workspace root: four levels above this script
# (crates/mrs-bench/systems/mrs/ -> systems/ -> mrs-bench/ -> crates/ -> root)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORKSPACE_ROOT="$(cd "${SCRIPT_DIR}/../../../.." && pwd)"

BINARY="${MRS_BINARY:-${WORKSPACE_ROOT}/target/release/mrs}"
if [[ ! -x "${BINARY}" ]]; then
    echo "% SZS status Error (mrs binary not found; run: cargo build --release)"
    exit 1
fi

# casc.sh hashes the resolved prover before scheduling jobs. Check the file at
# invocation too, so run_meta.json identifies the executable the worker starts.
if [[ -n "${CASC_EXPECTED_BINARY_SHA256:-}" ]]; then
    ACTUAL_BINARY_SHA256="$(sha256sum "${BINARY}" | cut -d' ' -f1)"
    if [[ "${ACTUAL_BINARY_SHA256}" != "${CASC_EXPECTED_BINARY_SHA256}" ]]; then
        echo "% SZS status Error (mrs binary changed after benchmark provenance was recorded)"
        exit 1
    fi
fi

# Set TPTP root so %include directives resolve.
# Prefer an already-set TPTP env var; otherwise derive the root from the
# problem path (first ancestor containing Axioms/); last resort is the
# CASC-30 extracted archive.  The ancestor rule keeps include-dependent
# domains (e.g. HEN, whose files are mostly just an include plus a goal)
# resolvable when invoked directly on a full-library tree.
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

# Determine the CASC division from casc.sh's job metadata when available,
# otherwise infer it from a flat path or historical <DIV>ProblemFiles archive.
if [[ -n "${CASC_DIVISION:-}" ]]; then
    DIVISION="${CASC_DIVISION}"
else
    DIVISION=$(basename "$(dirname "${PROBLEM}")")
    if [[ "${DIVISION,,}" == *problemfiles ]]; then
        DIVISION=$(basename "$(dirname "$(dirname "${PROBLEM}")")")
    fi
fi
DIV_LOWER="${DIVISION,,}"

# Respect an explicit schedule (e.g. `mq`) without rewriting it as `casc`.
# Otherwise select the division-specific schedule when available, falling back
# to the generic CASC schedule for divisions without a dedicated portfolio.
if [[ -n "${MRS_SCHEDULE:-}" ]]; then
    SCHEDULE="${MRS_SCHEDULE}"
else
    SCHEDULE="casc_${DIV_LOWER}"
    case "${SCHEDULE}" in
        casc_feq|casc_fne|casc_ueq|casc_icu|casc_eps|casc_epu|casc_epr) ;;
        *) SCHEDULE="casc" ;;
    esac
fi

# Run with an internal deadline slightly below the harness limit so mrs's
# own time-check fires and prints its SZS status line (Refutation/GaveUp/
# Timeout) before an external SIGALRM/SIGXCPU could kill it mid-search
# with no output at all.
SOFT_TIME=$(( TIME_LIMIT > 2 ? TIME_LIMIT - 2 : TIME_LIMIT ))

# Compatibility for older binaries: current mrs runs parsing/clausification on
# an explicitly sized pipeline thread, so it does not rely on this limit.
ulimit -s unlimited 2>/dev/null || true

# Pipeline, strategy portfolio and certifier threads set their stack in code -- see
# mrs_core::RECURSION_STACK_BYTES and the spawn sites in mrs-search's
# strategy.rs and certified.rs, src/coordinator.rs, and mrs-proover's
# verify.rs and atp/ladder.rs -- so nothing here needs to, and nothing should:
# an ambient RUST_MIN_STACK was previously the only thing sizing some of those
# threads, and three of the four scripts that drive the certification path never
# exported it.
#
# Why the size matters at all: the search recurses through mrs-unify, mrs-core
# and mrs-index for the whole given-clause loop, and the strict kernel replays a
# whole derivation, so recursion depth follows the depth of the input terms and
# nothing bounds it. A stack overflow on a worker thread triggers Rust's abort()
# handler, killing the process with zero output, which is worse than a clean
# timeout. 64 MiB is about 300,000 levels of headroom.
#
# A lazily committed stack is free against an RSS budget, which is why 8 workers
# cost nothing here, but it is NOT free against an address-space cap: RLIMIT_AS
# charges the whole reservation, so 64 workers reserve 4 GiB before a single
# clause is processed. Anything that caps address space has to budget for that
# (crates/mrs-bench/perf_probe.sh does, and refuses a worker count that would
# not fit).

# EPS is measured with both the fail-closed certified path and the ordinary
# cooperative portfolio. This dual track is intentionally unchanged by the
# binary-wide strict self-check default: both child processes below receive
# --no-self-check explicitly, preserving the pre-default EPS behaviour.
# Keep the normal worker allotment by running one
# certifier worker plus MRS_WORKERS-1 portfolio workers concurrently. Their
# memory ceilings partition the run-level allowance. The certified result can
# add sound EPS coverage while the established portfolio continues searching.
# An explicit MRS_PORTFOLIO therefore contains one ID per portfolio worker,
# not one per MRS_WORKERS slot; reject a mismatch before launching either child.
if [[ "${DIV_LOWER}" == "eps" && "${MRS_EPS_CERTIFY:-1}" != "0" ]]; then
    TOTAL_WORKERS="${MRS_WORKERS:-8}"
    if ! [[ "${TOTAL_WORKERS}" =~ ^[0-9]+$ ]] || (( TOTAL_WORKERS < 2 )); then
        echo "% SZS status Error (EPS certification requires MRS_WORKERS >= 2)"
        exit 1
    fi
    CERTIFY_STRATEGY="${MRS_CERTIFY_STRATEGY:-1}"
    if ! [[ "${CERTIFY_STRATEGY}" =~ ^(1|7)$ ]]; then
        echo "% SZS status Error (MRS_CERTIFY_STRATEGY must be 1 (KBO) or 7 (LPO))"
        exit 1
    fi

    TMP_DIR="$(mktemp -d)"
    trap 'rm -rf "${TMP_DIR}"' EXIT

    # The certified fragment's saturation now fans out across workers, so the
    # cert track no longer has to be single-threaded. Measured on the
    # 2026-09-26 casc-30/EPS run: 8 workers give 1.8-4.5x the closure
    # throughput, but they convert no additional problem — the closure-heavy
    # ones (GRP123-4, SYN056-1, PUZ028-3) are work-limited, not cap-limited,
    # and still miss the deadline with the caps raised 15x. So the default
    # stays at 1 and the portfolio keeps its threads; raise this on a box with
    # cores to spare (MRS_CERT_WORKERS=8 alongside a 7-worker portfolio is 15
    # threads) when the extra cert throughput is wanted for its own sake.
    CERT_WORKERS="${MRS_CERT_WORKERS:-1}"
    if ! [[ "${CERT_WORKERS}" =~ ^[0-9]+$ ]] || (( CERT_WORKERS < 1 )); then
        echo "% SZS status Error (MRS_CERT_WORKERS must be a positive integer)"
        exit 1
    fi
    PORTFOLIO_WORKERS=$((TOTAL_WORKERS - 1))
    if [[ -n "${MRS_PORTFOLIO:-}" ]]; then
        IFS=',' read -r -a PORTFOLIO_IDS <<< "${MRS_PORTFOLIO}"
        if (( ${#PORTFOLIO_IDS[@]} != PORTFOLIO_WORKERS )); then
            echo "% SZS status Error (EPS portfolio has ${#PORTFOLIO_IDS[@]} strategies for ${PORTFOLIO_WORKERS} workers; MRS_WORKERS=${TOTAL_WORKERS} reserves one slot for certification)"
            exit 1
        fi
    fi
    HARDWARE_ARGS=()
    if [[ -n "${MRS_HARDWARE:-}" ]]; then
        HARDWARE_ARGS+=(--hardware "${MRS_HARDWARE}")
    fi
    if [[ -n "${MRS_SIM_TIME_FACTOR:-}" ]]; then
        HARDWARE_ARGS+=(--sim-time-factor "${MRS_SIM_TIME_FACTOR}")
    fi
    # This is one logical run split across two processes. For fixed CASC-shaped
    # profiles, divide the run-level memory allowance in proportion to worker
    # count so the two independent RSS/RLIMIT_AS guards cannot each consume the
    # full allowance. An explicit MRS_MAX_MEMORY_MB remains the run-level cap.
    CERT_MEMORY_ENV=()
    PORTFOLIO_MEMORY_ENV=()
    case "${MRS_HARDWARE:-}" in
        casc|casc-sim|casc_sim|sim) FIXED_HARDWARE_MEMORY=1 ;;
        *) FIXED_HARDWARE_MEMORY=0 ;;
    esac
    if [[ -n "${MRS_MAX_MEMORY_MB:-}" || "${FIXED_HARDWARE_MEMORY}" -eq 1 ]]; then
        TOTAL_MEMORY_MB="${MRS_MAX_MEMORY_MB:-131072}"
        if [[ "${TOTAL_MEMORY_MB}" =~ ^[0-9]+$ ]]; then
            CONCURRENT_WORKERS=$(( CERT_WORKERS + PORTFOLIO_WORKERS ))
            CERT_MEMORY_MB=$(( TOTAL_MEMORY_MB * CERT_WORKERS / CONCURRENT_WORKERS ))
            PORTFOLIO_MEMORY_MB=$(( TOTAL_MEMORY_MB - CERT_MEMORY_MB ))
            CERT_MEMORY_ENV=(MRS_MAX_MEMORY_MB="${CERT_MEMORY_MB}")
            PORTFOLIO_MEMORY_ENV=(MRS_MAX_MEMORY_MB="${PORTFOLIO_MEMORY_MB}")
        fi
    fi
    env "${CERT_MEMORY_ENV[@]+"${CERT_MEMORY_ENV[@]}"}" "${BINARY}" --time "${SOFT_TIME}" --workers "${CERT_WORKERS}" \
        "${HARDWARE_ARGS[@]+"${HARDWARE_ARGS[@]}"}" --schedule casc_eps \
        --strategy "${CERTIFY_STRATEGY}" --no-self-check --certify-ordered "${PROBLEM}" \
        >"${TMP_DIR}/cert.stdout" 2>"${TMP_DIR}/cert.stderr" &
    CERT_PID=$!

    PORTFOLIO_ARGS=(--time "${SOFT_TIME}" --workers "${PORTFOLIO_WORKERS}" --schedule "${SCHEDULE}" --no-self-check)
    if [[ -n "${MRS_PORTFOLIO:-}" ]]; then
        PORTFOLIO_ARGS+=(--portfolio "${MRS_PORTFOLIO}")
    fi
    if [[ -n "${MRS_PROOF_BYTES_LIMIT:-}" ]]; then
        PORTFOLIO_ARGS+=(--proof-bytes-limit "${MRS_PROOF_BYTES_LIMIT}")
    fi
    env "${PORTFOLIO_MEMORY_ENV[@]+"${PORTFOLIO_MEMORY_ENV[@]}"}" "${BINARY}" "${PORTFOLIO_ARGS[@]}" \
        "${HARDWARE_ARGS[@]+"${HARDWARE_ARGS[@]}"}" "${PROBLEM}" \
        >"${TMP_DIR}/portfolio.stdout" 2>"${TMP_DIR}/portfolio.stderr" &
    PORTFOLIO_PID=$!

    status_from() {
        local status=""
        local line
        while IFS= read -r line || [[ -n "${line}" ]]; do
            case "${line}" in
                "% SZS status "*)
                    status="${line#% SZS status }"
                    status="${status%% *}"
                    ;;
            esac
        done <"$1"
        printf '%s' "${status}"
    }

    is_definitive() {
        case "$1" in
            Theorem|Unsatisfiable|Satisfiable|CounterSatisfiable) return 0 ;;
            *) return 1 ;;
        esac
    }

    # Stop the sibling as soon as one track has a definitive answer. The two
    # tracks run on the same budget, and the certified track now answers many
    # EPS problems in milliseconds while the portfolio track still spends the
    # whole limit; blocking on both turned a 0.1 s cert into a 110 s row and
    # cost the sweep a full budget per solved problem.
    #
    # A disagreement needs two answers, so terminating the loser after the
    # winner is definitive cannot hide one: the terminated track never produced
    # a status to disagree with. When both happen to answer inside one poll
    # interval both survive and the check below runs as before. `STOPPED` names
    # the track that was cut short so the archived stderr says the comparison
    # was not applicable rather than silently passing.
    STOPPED="none"
    while kill -0 "${CERT_PID}" 2>/dev/null || kill -0 "${PORTFOLIO_PID}" 2>/dev/null; do
        _cert_now="$(status_from "${TMP_DIR}/cert.stdout")"
        _port_now="$(status_from "${TMP_DIR}/portfolio.stdout")"
        if is_definitive "${_cert_now}" && kill -0 "${PORTFOLIO_PID}" 2>/dev/null; then
            kill -TERM "${PORTFOLIO_PID}" 2>/dev/null || true
            STOPPED="portfolio"
        elif is_definitive "${_port_now}" && kill -0 "${CERT_PID}" 2>/dev/null; then
            kill -TERM "${CERT_PID}" 2>/dev/null || true
            STOPPED="cert"
        fi
        kill -0 "${CERT_PID}" 2>/dev/null || \
            kill -0 "${PORTFOLIO_PID}" 2>/dev/null || break
        sleep 0.25
    done

    CERT_RC=0
    if wait "${CERT_PID}"; then CERT_RC=0; else CERT_RC=$?; fi
    PORTFOLIO_RC=0
    if wait "${PORTFOLIO_PID}"; then PORTFOLIO_RC=0; else PORTFOLIO_RC=$?; fi

    CERT_STATUS="$(status_from "${TMP_DIR}/cert.stdout")"
    PORTFOLIO_STATUS="$(status_from "${TMP_DIR}/portfolio.stdout")"
    CERT_TIER="$(grep -m1 -o 'cert_tier=[^ ]*' "${TMP_DIR}/cert.stderr" || true)"
    CERT_ORDERING="$(grep -m1 -o 'cert_ordering=[^ ]*' "${TMP_DIR}/cert.stderr" || true)"

    printf '%% mrs EPS dual search: certification status=%s exit=%s; portfolio status=%s exit=%s workers=%s+1 time=%ss stopped=%s\n' \
        "${CERT_STATUS:-missing}" "${CERT_RC}" "${PORTFOLIO_STATUS:-missing}" \
        "${PORTFOLIO_RC}" "${PORTFOLIO_WORKERS}" "${SOFT_TIME}" "${STOPPED}" >&2

    if is_definitive "${CERT_STATUS}" && is_definitive "${PORTFOLIO_STATUS}" \
        && [[ "${CERT_STATUS}" != "${PORTFOLIO_STATUS}" ]]; then
        printf '%% SZS detail eps_cert_status=%s eps_portfolio_status=%s selected=disagreement %s %s\n' \
            "${CERT_STATUS}" "${PORTFOLIO_STATUS}" "${CERT_TIER}" "${CERT_ORDERING}" >&2
        echo "% SZS status Error (certified and portfolio searches disagree: ${CERT_STATUS} vs ${PORTFOLIO_STATUS})"
        exit 0
    fi

    if is_definitive "${CERT_STATUS}"; then
        SELECTED="cert"
    elif is_definitive "${PORTFOLIO_STATUS}"; then
        SELECTED="portfolio"
    elif [[ -n "${PORTFOLIO_STATUS}" ]]; then
        SELECTED="portfolio"
    elif [[ -n "${CERT_STATUS}" ]]; then
        SELECTED="cert"
    else
        echo "% SZS status Error (neither EPS search emitted an SZS status)"
        exit 0
    fi

    printf '%% SZS detail eps_cert_status=%s eps_portfolio_status=%s selected=%s workers=%s+%s time=%ss stopped=%s %s %s\n' \
        "${CERT_STATUS:-missing}" "${PORTFOLIO_STATUS:-missing}" "${SELECTED}" \
        "${PORTFOLIO_WORKERS}" "${CERT_WORKERS}" "${SOFT_TIME}" "${STOPPED}" \
        "${CERT_TIER}" "${CERT_ORDERING}" >&2
    cat "${TMP_DIR}/cert.stderr" >&2
    cat "${TMP_DIR}/portfolio.stderr" >&2
    if [[ "${SELECTED}" == "cert" ]]; then
        cat "${TMP_DIR}/cert.stdout"
    else
        cat "${TMP_DIR}/portfolio.stdout"
    fi
    exit 0
fi

ARGS=(--time "${SOFT_TIME}" --workers "${MRS_WORKERS:-8}")
# The binary defaults to strict self-check (oversubscribed async certification;
# no --cert-reserve-worker). MRS_SELF_CHECK=0 is the raw-emission control arm
# for paired campaigns and solo diagnostic sweeps.
if [[ "${MRS_SELF_CHECK:-1}" == "0" ]]; then
    ARGS+=(--no-self-check)
fi
# Reserve one of the requested workers for strict certification instead of
# oversubscribing checker children on top of all search workers. This is the
# allocation arm of the eight-core paired comparison (see
# docs/reports/benchmarks/eight-core-allocation-2026-12-13.md).
if [[ "${MRS_CERT_RESERVE_WORKER:-0}" == "1" ]]; then
    ARGS+=(--cert-reserve-worker)
fi
# An explicit schedule remains authoritative. Otherwise, when the experimental
# pre-phase router is enabled, omit the division schedule so mrs can replace it
# with the structurally routed plan. Passing the inferred division schedule
# here would make --pre-phase report-only and silently prevent routing.
if [[ -n "${MRS_SCHEDULE:-}" || "${MRS_PREPHASE:-1}" == "0" ]]; then
    ARGS+=(--schedule "${SCHEDULE}")
fi
# Hardware profile: casc for a real competition-shaped run, casc-sim to simulate
# one on a development host, adaptive (the default) to fit whatever this is.
if [[ -n "${MRS_HARDWARE:-}" ]]; then
    ARGS+=(--hardware "${MRS_HARDWARE}")
fi
if [[ -n "${MRS_SIM_TIME_FACTOR:-}" ]]; then
    ARGS+=(--sim-time-factor "${MRS_SIM_TIME_FACTOR}")
fi
if [[ -n "${MRS_PORTFOLIO:-}" ]]; then
    ARGS+=(--portfolio "${MRS_PORTFOLIO}")
fi
if [[ -n "${MRS_PROOF_BYTES_LIMIT:-}" ]]; then
    ARGS+=(--proof-bytes-limit "${MRS_PROOF_BYTES_LIMIT}")
fi

exec "${BINARY}" "${ARGS[@]}" "${PROBLEM}"
