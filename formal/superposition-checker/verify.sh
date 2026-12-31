#!/usr/bin/env bash
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
source "$ROOT/formal/superposition-checker/tools.sh"
formal_tools_setup
TOOLCHAIN_FILE="${VERUS_TOOLCHAIN_FILE:-$(dirname "$0")/verus-toolchain.json}"

if [[ -n "${VERUS:-}" ]]; then
  VERUS_BIN="$VERUS"
else
  VERUS_VERSION="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" verus)"
  VERUS_BIN="${VERUS_INSTALL_DIR:-$HOME/.local/opt/mrs-verus}/$VERUS_VERSION/verus"
fi

TOOLCHAIN_HOME="${RUSTUP_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/rustup}"
export RUSTUP_HOME="$TOOLCHAIN_HOME"
export RUSTUP_TOOLCHAIN="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" rust_toolchain)"
CORE_SMT_RLIMIT=60
detect_available_physical_cores() {
  local count
  if command -v lscpu >/dev/null 2>&1; then
    count="$(lscpu -p=CORE,SOCKET | awk -F, '!/^#/ {print $1 "-" $2}' | sort -u | wc -l)"
  elif command -v nproc >/dev/null 2>&1; then
    count="$(nproc)"
  elif command -v getconf >/dev/null 2>&1; then
    count="$(getconf _NPROCESSORS_ONLN)"
  else
    count=1
  fi
  if [[ ! "$count" =~ ^[1-9][0-9]*$ ]]; then
    count=1
  fi
  printf '%s' "$count"
}

DETECTED_THREADS="$(detect_available_physical_cores)"
VERUS_THREADS="${VERUS_THREADS:-$DETECTED_THREADS}"
VERUS_MUTATION_WORKERS="${VERUS_MUTATION_WORKERS:-$DETECTED_THREADS}"
for setting in VERUS_THREADS VERUS_MUTATION_WORKERS; do
  value="${!setting}"
  if [[ ! "$value" =~ ^[1-9][0-9]*$ ]]; then
    echo "$setting must be a positive integer, got: $value" >&2
    exit 2
  fi
done
export VERUS_NUM_THREADS="$VERUS_THREADS"
export VERUS_MUTATION_WORKERS
AVAILABLE_MEMORY_MB="$(awk '/^MemAvailable:/ {printf "%d", $2 / 1024; exit}' /proc/meminfo 2>/dev/null || true)"
MUTATION_WORKER_BUDGET_MB=1536
if [[ ! "$AVAILABLE_MEMORY_MB" =~ ^[0-9]+$ ]]; then
  AVAILABLE_MEMORY_MB=0
fi
RECOMMENDED_MUTATION_WORKERS=0
if [[ "$AVAILABLE_MEMORY_MB" -gt 0 ]]; then
  RECOMMENDED_MUTATION_WORKERS=$((AVAILABLE_MEMORY_MB / MUTATION_WORKER_BUDGET_MB))
  if [[ "$RECOMMENDED_MUTATION_WORKERS" -lt 1 ]]; then
    RECOMMENDED_MUTATION_WORKERS=1
  elif [[ "$RECOMMENDED_MUTATION_WORKERS" -gt "$DETECTED_THREADS" ]]; then
    RECOMMENDED_MUTATION_WORKERS="$DETECTED_THREADS"
  fi
fi
printf 'available_physical_cores=%s verus_threads=%s mutation_workers=%s available_memory_mb=%s recommended_mutation_workers=%s\n' \
  "$DETECTED_THREADS" "$VERUS_THREADS" "$VERUS_MUTATION_WORKERS" \
  "$AVAILABLE_MEMORY_MB" "$RECOMMENDED_MUTATION_WORKERS"
if [[ "$RECOMMENDED_MUTATION_WORKERS" -gt 0 && "$VERUS_MUTATION_WORKERS" -gt "$RECOMMENDED_MUTATION_WORKERS" ]]; then
  printf 'warning: VERUS_MUTATION_WORKERS=%s exceeds the measured memory recommendation of %s; set it explicitly only with sufficient RAM\n' \
    "$VERUS_MUTATION_WORKERS" "$RECOMMENDED_MUTATION_WORKERS" >&2
fi

VERIFY_PHASE=0
run_check() {
  VERIFY_PHASE=$((VERIFY_PHASE + 1))
  local phase="$VERIFY_PHASE"
  local started=0
  if [[ "${MRS_VERUS_TIMING:-}" == 1 ]] && command -v date >/dev/null 2>&1; then
    started="$(date +%s%3N)"
  fi
  local status
  set +e
  if [[ -n "${VERUS_LOG:-}" ]]; then
    "$@" 2>&1 | tee -a "$VERUS_LOG"
    status=${PIPESTATUS[0]}
  else
    "$@"
    status=$?
  fi
  set -e
  if [[ "$started" -ne 0 ]]; then
    local finished
    finished="$(date +%s%3N)"
    local timing
    printf -v timing 'verify_phase_ms=%s phase=%s status=%s command=%q' \
      "$((finished - started))" "$phase" "$status" "$1"
    printf '%s\n' "$timing"
    if [[ -n "${VERUS_LOG:-}" ]]; then
      printf '%s\n' "$timing" >> "$VERUS_LOG"
    fi
  fi
  return "$status"
}

requested_rust_toolchain() {
  printf '%s' "$RUSTUP_TOOLCHAIN"
}

effective_rust_toolchain() {
  local output
  output="$("$VERUS_BIN" --version 2>&1)"
  printf '%s\n' "$output" | mrs_tools verus-effective-toolchain
}

if [[ -n "${VERUS_LOG:-}" ]]; then
  : > "$VERUS_LOG"
  printf 'verification_source_commit=%s\n' "$(git -C "$(dirname "$0")/../.." rev-parse HEAD)" | tee -a "$VERUS_LOG"
  printf 'verus_binary_sha256=%s\n' "$(sha256sum "$VERUS_BIN" | cut -d' ' -f1)" | tee -a "$VERUS_LOG"
  printf 'rust_toolchain_requested=%s\n' "$(requested_rust_toolchain)" | tee -a "$VERUS_LOG"
  printf 'rust_toolchain_effective=%s\n' "$(effective_rust_toolchain)" | tee -a "$VERUS_LOG"
  printf 'first_order_core_smt_rlimit=%s\n' "$CORE_SMT_RLIMIT" | tee -a "$VERUS_LOG"
  printf 'available_physical_cores=%s\n' "$DETECTED_THREADS" | tee -a "$VERUS_LOG"
  printf 'verus_num_threads=%s\n' "$VERUS_THREADS" | tee -a "$VERUS_LOG"
  printf 'verus_mutation_workers=%s\n' "$VERUS_MUTATION_WORKERS" | tee -a "$VERUS_LOG"
fi

run_check "$VERUS_BIN" --version
run_check mrs_tools verus-check-version "$TOOLCHAIN_FILE" "$VERUS_BIN"
run_check mrs_tools audit-verus-source --source-dir "$(dirname "$0")"
run_check mrs_tools validate-json "$(dirname "$0")/supported-rules.json"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/target_rigidity.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/nary_core_pilot.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/identity_hygiene_pilot.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  --rlimit "$CORE_SMT_RLIMIT" \
  "$(dirname "$0")/first_order_core.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/superposition_checker.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/variable_superposition.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/cone_slicing_pilot.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/ac_core_pilot.rs"
run_check "$VERUS_BIN" --no-cheating --triggers-mode silent --num-threads "$VERUS_THREADS" \
  "$(dirname "$0")/avatar_rollup_pilot.rs"
run_check mrs_tools verus-runtime-check "$VERUS_BIN" \
  "$(dirname "$0")/first_order_core.rs" --manifest "$TOOLCHAIN_FILE"
run_check mrs_tools verus-mutation-check "$VERUS_BIN" \
  "$(dirname "$0")/first_order_core.rs"
