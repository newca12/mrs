#!/usr/bin/env bash
# formal/superposition-checker/bench_hardware.sh
#
# Compare hosts on the Verus verification gate. The default workload is fixed
# and pinned (checked-in Verus/Z3 versions, fixed proof sources, exact mutation
# names and fixed SMT resource limits). Release and native source builds are
# recorded as separate identities.
#
# Two modes:
#
#   probe (default, a few minutes)
#     - smt1: single-CPU focused verification of check_dag_structure_with_work
#       (advisory workload, rlimit 1000, one Verus thread). This is the
#       single-core SMT latency sample, not a release gate.
#     - mut1, mutN: a fixed subset of 8 verifier-negative mutations run with
#       VERUS_MUTATION_WORKERS=1 and then with all process-usable physical
#       cores. The speedup is computed only when every repeat succeeds.
#
#   full (release gate, roughly 45 minutes on an 8-core host)
#     - full: the complete formal/superposition-checker/verify.sh gate (4 proof
#       modules, reproducible runtime builds, 76 verifier-negative mutations and
#       57 compiled-runtime mutations) at full process-usable physical-core
#       concurrency.
#
# Results are appended to docs/results/verus-perf/bank.tsv and a dated Markdown
# report is written beside it, following the method of the mrs search probe
# (crates/mrs-bench/perf_probe.sh, docs/results/perf/README.md).
#
# Usage:
#   bench_hardware.sh [OPTIONS]
#
# Options:
#   --full               Run the complete verify.sh gate instead of the probe
#   --verus-build KIND   Verus binary kind: release or source (default: auto);
#                        a missing default source install is built automatically
#   --workers LIST       Comma-separated unique mutation worker counts in probe
#                        mode (default: 1,<process-usable physical cores>)
#   --repeat N           Repeats per phase; the fastest is banked, any failure
#                        fails the phase and spread is recorded (default: 1)
#   --mutation NAME      Use an exact mutation name from the inventory instead
#                        of the default probe subset (repeatable)
#   --core-module        Use the whole first_order_core.rs module for the
#                        single-core baseline instead of the focused root
#   --skip-smt-baseline  Skip the single-core SMT baseline phase
#   --no-bank            Measure and write a report only; do not touch docs/
#   --bank-dir DIR       Result bank directory (default: docs/results/verus-perf)
#   --out-dir DIR        Raw artifacts and logs directory (default:
#                        ${TMPDIR:-/tmp}/verus-perf-<timestamp>)
#   -h, --help           Show this help
#
# Environment:
#   VERUS                Use an already installed Verus binary
#   VERUS_BUILD          Verus build kind: release or source (default: auto)
#   VERUS_BUILD_JOBS     Native source-build jobs (default: min(host CPUs, 8))
#   VERUS_TOOLCHAIN_FILE Override the checked-in toolchain manifest
#   VERUS_INSTALL_DIR    Override the default Verus install root
#   VERUS_THREADS        Verus threads and mutation workers in --full mode
#   MRS_TOOLS_BIN        Reuse a prebuilt mrs_tools binary
#
# The script works with either `nix develop .#verus -c bench_hardware.sh` or a
# plain host that has a compatible release or native source-built Verus,
# Cargo and standard Linux tools; GNU time is optional and only controls
# whether CPU percentage is recorded.
set -euo pipefail

# Numeric formatting must not follow the host locale (e.g. a decimal comma
# would corrupt the TSV bank).
export LC_ALL=C

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(git -C "$SCRIPT_DIR/../.." rev-parse --show-toplevel)"

# The default probe subset. These are exact verifier-negative mutation names
# from crates/mrs-bench/src/tooling/verifier_mutations.json, chosen to cover
# superposition, first-order resolution, equality, transitivity, congruence and
# DAG/input validation with eight independent one-thread Verus checks.
DEFAULT_PROBE_MUTATIONS=(
  "superposition resolvent drops the target clause"
  "DAG first-order resolution skips rule replay"
  "equality resolution ignores pivot polarity"
  "demodulation ignores unified term equality"
  "DAG transitivity skips rule replay"
  "congruence ignores function symbol or argument agreement"
  "node validator admits forward parents"
  "indexed input accepts the wrong clause at the cited position"
)

# Conservative measured memory bound from PERFORMANCE_STUDY.md (the 8-worker
# run peaked at about 11.14 GiB aggregate RSS).
MUTATION_WORKER_BUDGET_MB=1536
FOCUSED_SMT_RLIMIT=1000
MODULE_SMT_RLIMIT=60
BANK_HEADER=$'date\trun_id\thost_slug\tcpu_model\tphysical_cores\tlogical_cpus\tram_total_mb\tkernel\tarch\tcommit\tdirty\tverus_build\tverus_version\tverus_sha256\trust_verify_sha256\tverus_source_commit\tz3_version\tz3_sha256\tz3_source_commit\trustc\tcxx\tglibc\tmrs_tools_sha256\tmode\tphase\tworkload_id\tworkers\twall_s\tcpu_pct\tpeak_rss_mb\trss_per_worker_mb\tstatus\trepeat\tspread_pct\traw_dir'

MODE=probe
WORKERS_LIST=""
REPEAT=1
DO_BANK=1
OUT_DIR=""
BANK_DIR=""
CORE_MODE=focused
DO_SMT_BASELINE=1
MUTATIONS=()
VERUS_BUILD_REQUEST="${VERUS_BUILD:-auto}"
WORKERS_EXPLICIT=0
CORE_MODE_EXPLICIT=0
SKIP_SMT_EXPLICIT=0

die() {
  echo "bench_hardware: $*" >&2
  exit 2
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --full) MODE=full; shift ;;
    --verus-build) [[ $# -ge 2 ]] || die "--verus-build needs a value"; VERUS_BUILD_REQUEST="$2"; shift 2 ;;
    --workers) [[ $# -ge 2 ]] || die "--workers needs a value"; WORKERS_LIST="$2"; WORKERS_EXPLICIT=1; shift 2 ;;
    --repeat) [[ $# -ge 2 ]] || die "--repeat needs a value"; REPEAT="$2"; shift 2 ;;
    --mutation) [[ $# -ge 2 ]] || die "--mutation needs a value"; MUTATIONS+=("$2"); shift 2 ;;
    --core-module) CORE_MODE=module; CORE_MODE_EXPLICIT=1; shift ;;
    --skip-smt-baseline) DO_SMT_BASELINE=0; SKIP_SMT_EXPLICIT=1; shift ;;
    --no-bank) DO_BANK=0; shift ;;
    --bank-dir) [[ $# -ge 2 ]] || die "--bank-dir needs a value"; BANK_DIR="$2"; shift 2 ;;
    --out-dir) [[ $# -ge 2 ]] || die "--out-dir needs a value"; OUT_DIR="$2"; shift 2 ;;
    -h|--help) awk 'NR > 1 { if ($0 !~ /^#/) exit; sub(/^# ?/, ""); print }' "${BASH_SOURCE[0]}"; exit 0 ;;
    *) die "unknown option: $1 (try --help)" ;;
  esac
done

if [[ ! "$REPEAT" =~ ^[1-9][0-9]*$ ]]; then
  die "--repeat must be a positive integer, got: $REPEAT"
fi
case "$VERUS_BUILD_REQUEST" in
  auto|release|source) ;;
  *) die "--verus-build must be auto, release, or source, got: $VERUS_BUILD_REQUEST" ;;
esac
if [[ "$WORKERS_EXPLICIT" -eq 1 && -z "$WORKERS_LIST" ]]; then
  die "--workers cannot be empty"
fi
if [[ "$MODE" == full ]]; then
  [[ "$WORKERS_EXPLICIT" -eq 0 ]] || die "--workers is probe-only; use VERUS_THREADS in --full mode"
  [[ "${#MUTATIONS[@]}" -eq 0 ]] || die "--mutation is probe-only"
  [[ "$CORE_MODE_EXPLICIT" -eq 0 ]] || die "--core-module is probe-only"
  [[ "$SKIP_SMT_EXPLICIT" -eq 0 ]] || die "--skip-smt-baseline is probe-only"
fi

# shellcheck source=formal/superposition-checker/tools.sh
source "$SCRIPT_DIR/tools.sh"
formal_tools_setup
TOOLCHAIN_FILE="${VERUS_TOOLCHAIN_FILE:-$SCRIPT_DIR/verus-toolchain.json}"
VSTD_LOCK="$SCRIPT_DIR/verus-vstd-Cargo.lock"
[[ -f "$VSTD_LOCK" ]] || die "pinned vstd lockfile not found: $VSTD_LOCK"
VSTD_LOCK_SHA256="$(sha256sum "$VSTD_LOCK" | cut -d' ' -f1)"
VERUS_VERSION="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" verus)"
VERUS_SOURCE_COMMIT="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" release_commit)"
Z3_EXPECTED_VERSION="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" z3_version)"
Z3_SOURCE_COMMIT="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" z3_source_commit)"

metadata_value() {
  local file="$1" key="$2"
  awk -F= -v key="$key" \
    '$1 == key { sub(/^[^=]*=/, ""); print; found=1; exit } END { if (!found) exit 1 }' \
    "$file"
}

if [[ -n "${VERUS:-}" ]]; then
  VERUS_BIN="$VERUS"
  if [[ "$VERUS_BUILD_REQUEST" == auto && -f "$(dirname "$VERUS")/source-build.txt" ]]; then
    VERUS_BUILD=source
  else
    VERUS_BUILD="${VERUS_BUILD_REQUEST/auto/release}"
  fi
else
  VERUS_BUILD="${VERUS_BUILD_REQUEST/auto/release}"
  if [[ "$VERUS_BUILD" == source ]]; then
    VERUS_BIN="${VERUS_INSTALL_DIR:-$HOME/.local/opt/mrs-verus}/${VERUS_VERSION}-source/verus"
  else
    VERUS_BIN="${VERUS_INSTALL_DIR:-$HOME/.local/opt/mrs-verus}/$VERUS_VERSION/verus"
  fi
fi
if [[ ! -x "$VERUS_BIN" && "$VERUS_BUILD" == source && -z "${VERUS:-}" ]]; then
  printf 'native Verus source build not found; building it from the pinned commits...\n' >&2
  "$SCRIPT_DIR/install-verus.sh" --from-source
fi
if [[ ! -x "$VERUS_BIN" ]]; then
  echo "verus binary not found: $VERUS_BIN" >&2
  if [[ "$VERUS_BUILD" == source ]]; then
    echo "build it with: formal/superposition-checker/install-verus.sh --from-source" >&2
  else
    echo "install it with: formal/superposition-checker/install-verus.sh" >&2
  fi
  exit 2
fi
VERUS_BIN="$(cd "$(dirname "$VERUS_BIN")" && pwd)/$(basename "$VERUS_BIN")"
VERUS_ROOT="$(dirname "$VERUS_BIN")"
SOURCE_BUILD_METADATA="$VERUS_ROOT/source-build.txt"
if [[ "$VERUS_BUILD" == source ]]; then
  [[ -f "$SOURCE_BUILD_METADATA" ]] \
    || die "source build metadata not found beside $VERUS_BIN: $SOURCE_BUILD_METADATA"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" build_kind)" == source ]] \
    || die "source build metadata has the wrong build_kind"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" verus_version)" == "$VERUS_VERSION" ]] \
    || die "source build metadata has the wrong Verus version"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" verus_source_commit)" == "$VERUS_SOURCE_COMMIT" ]] \
    || die "source build metadata has the wrong Verus source commit"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" z3_source_commit)" == "$Z3_SOURCE_COMMIT" ]] \
    || die "source build metadata has the wrong Z3 source commit"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" z3_version)" == "$Z3_EXPECTED_VERSION" ]] \
    || die "source build metadata has the wrong Z3 version"
fi

TOOLCHAIN_HOME="${RUSTUP_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/rustup}"
export RUSTUP_HOME="$TOOLCHAIN_HOME"
RUSTUP_TOOLCHAIN="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" rust_toolchain)"
export RUSTUP_TOOLCHAIN
if ! mrs_tools verus-check-version "$TOOLCHAIN_FILE" "$VERUS_BIN" >/dev/null; then
  printf 'error: Verus binary does not match the selected toolchain manifest: %s\n' \
    "$TOOLCHAIN_FILE" >&2
  exit 2
fi

VERUS_SHA256="$(sha256sum "$VERUS_BIN" | cut -d' ' -f1)"
RUST_VERIFY_BIN="$VERUS_ROOT/rust_verify"
[[ -x "$RUST_VERIFY_BIN" ]] || die "rust_verify binary not found beside Verus: $RUST_VERIFY_BIN"
RUST_VERIFY_SHA256="$(sha256sum "$RUST_VERIFY_BIN" | cut -d' ' -f1)"
Z3_BIN="$VERUS_ROOT/z3"
[[ -x "$Z3_BIN" ]] || die "Z3 binary not found beside Verus: $Z3_BIN"
Z3_SHA256="$(sha256sum "$Z3_BIN" | cut -d' ' -f1)"
Z3_VERSION_OUTPUT="$("$Z3_BIN" -version 2>&1)"
Z3_VERSION="$(printf '%s\n' "$Z3_VERSION_OUTPUT" \
  | awk '/Z3 version/ {for (i = 1; i <= NF; i++) if ($i == "version") {print $(i + 1); exit}}')"
[[ "$Z3_VERSION" == "$Z3_EXPECTED_VERSION" ]] \
  || die "Z3 version mismatch: expected $Z3_EXPECTED_VERSION, got ${Z3_VERSION:-unknown}"
if [[ "$VERUS_BUILD" == source && "$Z3_VERSION_OUTPUT" != *"$Z3_SOURCE_COMMIT"* ]]; then
  die "native Z3 output does not report pinned source commit $Z3_SOURCE_COMMIT: $Z3_VERSION_OUTPUT"
fi

GLIBC_VERSION="$(ldd --version 2>/dev/null \
  | awk 'NR == 1 {for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+\.[0-9]+/) {print $i; exit}}')"
[[ -n "$GLIBC_VERSION" ]] || GLIBC_VERSION=unknown
RUSTC_VERSION="$(rustup run "$RUSTUP_TOOLCHAIN" rustc --version 2>/dev/null || printf 'unknown')"
CXX_VERSION=unknown
if [[ "$VERUS_BUILD" == source ]]; then
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" rust_toolchain)" == "$RUSTUP_TOOLCHAIN" ]] \
    || die "source build metadata has the wrong Rust toolchain"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" vstd_lock_sha256)" == "$VSTD_LOCK_SHA256" ]] \
    || die "source build metadata has the wrong vstd lockfile"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" verus_sha256)" == "$VERUS_SHA256" ]] \
    || die "source build Verus hash no longer matches its metadata"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" rust_verify_sha256)" == "$RUST_VERIFY_SHA256" ]] \
    || die "source build rust_verify hash no longer matches its metadata"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" z3_sha256)" == "$Z3_SHA256" ]] \
    || die "source build Z3 hash no longer matches its metadata"
  RUSTC_VERSION="$(metadata_value "$SOURCE_BUILD_METADATA" rustc)"
  CXX_VERSION="$(metadata_value "$SOURCE_BUILD_METADATA" cxx)"
  [[ "$(metadata_value "$SOURCE_BUILD_METADATA" glibc)" == "$GLIBC_VERSION" ]] \
    || die "source build was produced with a different host glibc"
fi

# Count the physical cores this process can actually use.  Counting host-wide
# logical CPUs is wrong in taskset/cgroup containers, and counting only
# lscpu CORE/SOCKET pairs can include CPUs outside the process affinity mask.
detect_physical_cores() {
  local cpu_list cpu sibling first path count=0 part lo hi quota period quota_cores
  local sibling_part sibling_cpu sibling_lo sibling_hi
  local saved_ifs="$IFS"
  declare -A allowed=()
  declare -A seen=()
  cpu_list="$(awk '/^Cpus_allowed_list:/ {print $2; exit}' /proc/self/status 2>/dev/null || true)"
  if [[ -n "$cpu_list" ]]; then
    local -a parts=()
    IFS=',' read -r -a parts <<<"$cpu_list"
    IFS="$saved_ifs"
    for part in "${parts[@]}"; do
      if [[ "$part" =~ ^([0-9]+)-([0-9]+)$ ]]; then
        lo="${BASH_REMATCH[1]}"
        hi="${BASH_REMATCH[2]}"
        for ((cpu = lo; cpu <= hi; cpu++)); do
          allowed["$cpu"]=1
        done
      elif [[ "$part" =~ ^[0-9]+$ ]]; then
        allowed["$part"]=1
      fi
    done
  fi
  for cpu in "${!allowed[@]}"; do
    path="/sys/devices/system/cpu/cpu${cpu}/topology/thread_siblings_list"
    if [[ -r "$path" ]]; then
      sibling="$(<"$path")"
      first=""
      local -a sibling_parts=()
      IFS=',' read -r -a sibling_parts <<<"$sibling"
      IFS="$saved_ifs"
      for sibling_part in "${sibling_parts[@]}"; do
        if [[ "$sibling_part" =~ ^([0-9]+)-([0-9]+)$ ]]; then
          sibling_lo="${BASH_REMATCH[1]}"
          sibling_hi="${BASH_REMATCH[2]}"
          for ((sibling_cpu = sibling_lo; sibling_cpu <= sibling_hi; sibling_cpu++)); do
            if [[ -n "${allowed[${sibling_cpu}]:-}" ]]; then
              first="$sibling_cpu"
              break
            fi
          done
        elif [[ "$sibling_part" =~ ^[0-9]+$ ]] \
          && [[ -n "${allowed[${sibling_part}]:-}" ]]; then
          first="$sibling_part"
        fi
        [[ -n "$first" ]] && break
      done
      [[ -n "$first" ]] || first="$cpu"
    else
      first="$cpu"
    fi
    if [[ -z "${seen[${first}]:-}" ]]; then
      seen["$first"]=1
      ((count += 1))
    fi
  done
  if ((count == 0)); then
    count="$(nproc 2>/dev/null || printf '1')"
  fi

  if [[ -r /sys/fs/cgroup/cpu.max ]]; then
    read -r quota period < /sys/fs/cgroup/cpu.max
    if [[ "${quota}" =~ ^[0-9]+$ && "${period:-0}" =~ ^[0-9]+$ ]] && ((period > 0)); then
      quota_cores=$(((quota + period - 1) / period))
      ((quota_cores > 0 && quota_cores < count)) && count="$quota_cores"
    fi
  elif [[ -r /sys/fs/cgroup/cpu/cpu.cfs_quota_us && -r /sys/fs/cgroup/cpu/cpu.cfs_period_us ]]; then
    read -r quota < /sys/fs/cgroup/cpu/cpu.cfs_quota_us
    read -r period < /sys/fs/cgroup/cpu/cpu.cfs_period_us
    if [[ "${quota}" =~ ^[0-9]+$ && "${period}" =~ ^[0-9]+$ ]] && ((quota > 0 && period > 0)); then
      quota_cores=$(((quota + period - 1) / period))
      ((quota_cores > 0 && quota_cores < count)) && count="$quota_cores"
    fi
  fi
  local nproc_count
  nproc_count="$(nproc 2>/dev/null || printf '0')"
  if ((nproc_count > 0 && count > nproc_count)); then
    count="$nproc_count"
  fi
  ((count > 0)) || count=1
  printf '%s' "$count"
}

PHYSICAL_CORES="$(detect_physical_cores)"
if [[ -z "$WORKERS_LIST" ]]; then
  if [[ "$PHYSICAL_CORES" -eq 1 ]]; then
    WORKERS_LIST="1"
  else
    WORKERS_LIST="1,$PHYSICAL_CORES"
  fi
fi
[[ "$WORKERS_LIST" =~ ^[1-9][0-9]*(,[1-9][0-9]*)*$ ]] \
  || die "--workers must be a comma-separated list of positive integers, got: $WORKERS_LIST"
saved_workers_ifs="$IFS"
IFS=',' read -r -a WORKERS <<<"$WORKERS_LIST"
IFS="$saved_workers_ifs"
unset saved_workers_ifs
declare -A SEEN_WORKERS=()
for worker_count in "${WORKERS[@]}"; do
  [[ "$worker_count" =~ ^[1-9][0-9]*$ ]] \
    || die "--workers entries must be positive integers, got: $worker_count"
  if [[ -n "${SEEN_WORKERS[$worker_count]:-}" ]]; then
    die "--workers contains a duplicate entry: $worker_count"
  fi
  SEEN_WORKERS[$worker_count]=1
done
FULL_WORKERS="${VERUS_THREADS:-$PHYSICAL_CORES}"
if [[ "$MODE" == full && ! "$FULL_WORKERS" =~ ^[1-9][0-9]*$ ]]; then
  die "VERUS_THREADS must be a positive integer, got: $FULL_WORKERS"
fi

effective_available_memory_mb() {
  local host_mb limit_bytes usage_bytes host_bytes candidate_mb
  host_mb="$(awk '/^MemAvailable:/ {printf "%d", $2 / 1024; exit}' /proc/meminfo 2>/dev/null || printf '0')"
  [[ "$host_mb" =~ ^[0-9]+$ ]] || host_mb=0
  limit_bytes=""
  usage_bytes=0
  if [[ -r /sys/fs/cgroup/memory.max ]]; then
    read -r limit_bytes < /sys/fs/cgroup/memory.max
    [[ -r /sys/fs/cgroup/memory.current ]] && read -r usage_bytes < /sys/fs/cgroup/memory.current
  elif [[ -r /sys/fs/cgroup/memory/memory.limit_in_bytes ]]; then
    read -r limit_bytes < /sys/fs/cgroup/memory/memory.limit_in_bytes
    [[ -r /sys/fs/cgroup/memory/memory.usage_in_bytes ]] \
      && read -r usage_bytes < /sys/fs/cgroup/memory/memory.usage_in_bytes
  fi
  host_bytes=$((host_mb * 1024 * 1024))
  if [[ "$limit_bytes" =~ ^[0-9]+$ && "$usage_bytes" =~ ^[0-9]+$ ]] \
    && ((limit_bytes > 0 && limit_bytes < host_bytes)); then
    if ((usage_bytes >= limit_bytes)); then
      host_mb=0
    else
      candidate_mb=$(((limit_bytes - usage_bytes) / 1024 / 1024))
      ((candidate_mb < host_mb)) && host_mb="$candidate_mb"
    fi
  fi
  printf '%s' "$host_mb"
}

# ---------------------------------------------------------------------------
# Host identity
# ---------------------------------------------------------------------------
cpu_model_raw="$(lscpu 2>/dev/null | awk -F: '/^Model name:/ {sub(/^[[:space:]]+/, "", $2); print $2; exit}' || true)"
CPU_MODEL="${cpu_model_raw:-unknown-cpu}"
CPU_MODEL="${CPU_MODEL//$'\t'/ }"
LOGICAL_CPUS="$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo "$PHYSICAL_CORES")"
RAM_TOTAL_MB="$(awk '/^MemTotal:/ {printf "%d", $2 / 1024; exit}' /proc/meminfo 2>/dev/null || echo 0)"
AVAILABLE_MEMORY_MB="$(effective_available_memory_mb)"
KERNEL="$(uname -r)"
ARCH="$(uname -m)"
COMMIT="$(git -C "$ROOT" rev-parse --short HEAD)"
if [[ -n "$(git -C "$ROOT" status --porcelain)" ]]; then
  DIRTY=dirty
else
  DIRTY=clean
fi
MRS_TOOLS_SHA256="$(sha256sum "$MRS_TOOLS_BIN" | cut -d' ' -f1)"
if ! VERUS_VERSION_RAW="$("$VERUS_BIN" --version 2>&1)"; then
  printf 'error: %s --version failed:\n%s\n' "$VERUS_BIN" "$VERUS_VERSION_RAW" >&2
  exit 2
fi
VERUS_VERSION_RAW="$(printf '%s\n' "$VERUS_VERSION_RAW" | sed -E $'s/\x1b\\[[0-9;]*m//g')"
VERUS_VERSION_LINE="$(printf '%s\n' "$VERUS_VERSION_RAW" \
  | awk '/Version:/ {sub(/^[[:space:]]*Version:[[:space:]]*/, ""); print; exit}')"
if [[ -z "$VERUS_VERSION_LINE" ]]; then
  printf 'error: could not parse a Verus version from %s --version:\n%s\n' \
    "$VERUS_BIN" "$VERUS_VERSION_RAW" >&2
  exit 2
fi
VERUS_VERSION_LINE="Verus ${VERUS_VERSION_LINE//$'\t'/ }"

slugify() {
  printf '%s' "$1" | tr '[:upper:]' '[:lower:]' \
    | sed -E 's/[^a-z0-9]+/-/g; s/^-+//; s/-+$//'
}
HOST_SLUG="$(slugify "$CPU_MODEL")-x${PHYSICAL_CORES}-${RAM_TOTAL_MB}mb"

RECOMMENDED_WORKERS=1
if [[ "$AVAILABLE_MEMORY_MB" =~ ^[0-9]+$ && "$AVAILABLE_MEMORY_MB" -gt 0 ]]; then
  RECOMMENDED_WORKERS=$((AVAILABLE_MEMORY_MB / MUTATION_WORKER_BUDGET_MB))
  if [[ "$RECOMMENDED_WORKERS" -lt 1 ]]; then
    RECOMMENDED_WORKERS=1
  elif [[ "$RECOMMENDED_WORKERS" -gt "$PHYSICAL_CORES" ]]; then
    RECOMMENDED_WORKERS="$PHYSICAL_CORES"
  fi
fi

probe_mutations=("${MUTATIONS[@]}")
if [[ "${#probe_mutations[@]}" -eq 0 ]]; then
  probe_mutations=("${DEFAULT_PROBE_MUTATIONS[@]}")
fi
declare -A SEEN_MUTATIONS=()
for mutation in "${probe_mutations[@]}"; do
  [[ -n "$mutation" ]] || die "--mutation cannot be empty"
  if [[ -n "${SEEN_MUTATIONS[$mutation]:-}" ]]; then
    die "--mutation contains a duplicate selection: $mutation"
  fi
  SEEN_MUTATIONS["$mutation"]=1
done
mutation_digest="$(printf '%s\n' "${probe_mutations[@]}" | sort | sha256sum | awk '{print $1}')"
MUTATION_WORKLOAD_ID="mutations-${mutation_digest:0:16}"
if [[ "$CORE_MODE" == module ]]; then
  SMT_WORKLOAD_ID="smt-module-v1"
else
  SMT_WORKLOAD_ID="smt-focused-v1"
fi
FULL_WORKLOAD_ID="verify-gate-v1"

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
DATE_UTC="$(date -u +%Y-%m-%d)"
RUN_ID="${STAMP}-p$$-${HOST_SLUG}"
OUT_DIR="${OUT_DIR:-${TMPDIR:-/tmp}/verus-perf-${STAMP}-$$}"
BANK_DIR="${BANK_DIR:-$ROOT/docs/results/verus-perf}"
if [[ "$DO_BANK" -eq 1 && -f "$BANK_DIR/bank.tsv" ]]; then
  saved_header_ifs="$IFS"
  IFS= read -r existing_bank_header < "$BANK_DIR/bank.tsv" || true
  IFS="$saved_header_ifs"
  unset saved_header_ifs
  if [[ "$existing_bank_header" != "$BANK_HEADER" ]]; then
    die "bank schema mismatch in $BANK_DIR/bank.tsv; migrate or select a new --bank-dir"
  fi
fi
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
if [[ "$VERUS_BUILD" == source ]]; then
  cp "$SOURCE_BUILD_METADATA" "$OUT_DIR/source-build.txt"
fi
printf 'phase\tworkload_id\n' >"$OUT_DIR/workloads.tsv"
printf 'smt1\t%s\nmutation\t%s\nfull\t%s\n' \
  "$SMT_WORKLOAD_ID" "$MUTATION_WORKLOAD_ID" "$FULL_WORKLOAD_ID" >>"$OUT_DIR/workloads.tsv"
printf '%s\n' "${probe_mutations[@]}" >"$OUT_DIR/mutations.txt"

# GNU time is optional; without it CPU percentage is left blank.
TIME_BIN="${GNU_TIME_BIN:-}"
if [[ -z "$TIME_BIN" ]]; then
  if [[ -x /usr/bin/time ]]; then
    TIME_BIN=/usr/bin/time
  else
    TIME_BIN="$(type -P time 2>/dev/null || true)"
  fi
elif [[ ! -x "$TIME_BIN" ]]; then
  die "GNU_TIME_BIN is not executable: $TIME_BIN"
fi
for required in setsid ps awk sort sha256sum; do
  command -v "$required" >/dev/null 2>&1 || die "required command not found: $required"
done

RAW_TSV="$OUT_DIR/phases.tsv"
printf 'phase\tworkers\trepeat\twall_s\tcpu_pct\tpeak_rss_mb\trss_per_worker_mb\tstatus\n' >"$RAW_TSV"

printf 'host_slug=%s cpu_model=%s physical_cores=%s logical_cpus=%s ram_total_mb=%s ram_available_mb=%s\n' \
  "$HOST_SLUG" "$CPU_MODEL" "$PHYSICAL_CORES" "$LOGICAL_CPUS" "$RAM_TOTAL_MB" "$AVAILABLE_MEMORY_MB"
printf 'verus_binary=%s verus_build=%s verus_sha256=%s rust_verify_sha256=%s verus_source_commit=%s verus_version=%s\n' \
  "$VERUS_BIN" "$VERUS_BUILD" "$VERUS_SHA256" "$RUST_VERIFY_SHA256" \
  "$VERUS_SOURCE_COMMIT" "$VERUS_VERSION_LINE"
printf 'z3_version=%s z3_sha256=%s z3_source_commit=%s rustc=%s cxx=%s glibc=%s mrs_tools_sha256=%s\n' \
  "$Z3_VERSION" "$Z3_SHA256" "$Z3_SOURCE_COMMIT" "$RUSTC_VERSION" \
  "$CXX_VERSION" "$GLIBC_VERSION" "$MRS_TOOLS_SHA256"
if [[ "$MODE" == probe ]]; then
  phase_workers="$WORKERS_LIST"
else
  phase_workers="$FULL_WORKERS"
fi
printf 'mode=%s workers=%s repeat=%s recommended_workers=%s out_dir=%s\n' \
  "$MODE" "$phase_workers" "$REPEAT" "$RECOMMENDED_WORKERS" "$OUT_DIR"
if [[ "$MODE" == probe ]]; then
  printf 'smt_workload=%s mutation_workload=%s\n' "$SMT_WORKLOAD_ID" "$MUTATION_WORKLOAD_ID"
else
  printf 'full_workload=%s\n' "$FULL_WORKLOAD_ID"
fi
if [[ "$MODE" == probe ]]; then
  for worker_count in "${WORKERS[@]}"; do
    if [[ "$worker_count" -gt "$RECOMMENDED_WORKERS" ]]; then
      printf 'warning: workers=%s exceeds the memory recommendation of %s (%s MiB per worker); set --workers explicitly only with sufficient RAM\n' \
        "$worker_count" "$RECOMMENDED_WORKERS" "$MUTATION_WORKER_BUDGET_MB" >&2
    fi
  done
fi

# ---------------------------------------------------------------------------
# Timed phase runner
# ---------------------------------------------------------------------------
LAST_WALL_MS=0
LAST_PEAK_KIB=0
LAST_CPU_PCT=""
LAST_STATUS=0
ACTIVE_CHILD=""

cleanup_active_phase() {
  if [[ -n "$ACTIVE_CHILD" ]]; then
    kill -TERM -- "-$ACTIVE_CHILD" 2>/dev/null || true
    wait "$ACTIVE_CHILD" 2>/dev/null || true
    ACTIVE_CHILD=""
  fi
}
trap cleanup_active_phase EXIT
trap 'cleanup_active_phase; exit 130' HUP INT TERM

run_phase() {
  local phase="$1" workers="$2" repeat_index="$3"
  shift 3
  local log="$OUT_DIR/${phase}.r${repeat_index}.log"
  local time_file="$OUT_DIR/${phase}.r${repeat_index}.time"
  local started finished status peak_kib rss_line
  started="$(date +%s%3N)"
  set +e
  if [[ -n "$TIME_BIN" ]]; then
    setsid "$TIME_BIN" -v -o "$time_file" "$@" >"$log" 2>&1 &
  else
    setsid "$@" >"$log" 2>&1 &
  fi
  local child=$!
  ACTIVE_CHILD="$child"
  peak_kib=0
  while kill -0 "$child" 2>/dev/null; do
    rss_line="$(ps -eo sid=,rss= 2>/dev/null | awk -v sid="$child" '$1 == sid {sum += $2} END {print sum + 0}')"
    if [[ "$rss_line" =~ ^[0-9]+$ ]] && ((rss_line > peak_kib)); then
      peak_kib="$rss_line"
    fi
    sleep 0.1
  done
  wait "$child"
  status=$?
  ACTIVE_CHILD=""
  set -e
  finished="$(date +%s%3N)"
  LAST_WALL_MS=$((finished - started))
  LAST_PEAK_KIB="$peak_kib"
  LAST_STATUS="$status"
  LAST_CPU_PCT=""
  if [[ -f "$time_file" ]]; then
    LAST_CPU_PCT="$(awk -F': ' '/Percent of CPU this job got/ {gsub(/%/, "", $2); gsub(/[[:space:]]/, "", $2); print $2; exit}' "$time_file" || true)"
  fi
  local wall_s peak_mb rss_per_worker
  wall_s="$(awk -v ms="$LAST_WALL_MS" 'BEGIN {printf "%.3f", ms / 1000}')"
  peak_mb=$(( (LAST_PEAK_KIB + 1023) / 1024 ))
  rss_per_worker=$(( peak_mb / workers ))
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$phase" "$workers" "$repeat_index" "$wall_s" "$LAST_CPU_PCT" \
    "$peak_mb" "$rss_per_worker" "$LAST_STATUS" >>"$RAW_TSV"
  printf 'phase=%s repeat=%s workers=%s wall_s=%s cpu_pct=%s peak_rss_mb=%s status=%s\n' \
    "$phase" "$repeat_index" "$workers" "$wall_s" "${LAST_CPU_PCT:-n/a}" "$peak_mb" "$LAST_STATUS"
}

# Run a phase REPEAT times and track the best (minimum) wall time.
BEST_WALL_MS=0
BEST_PEAK_KIB=0
BEST_CPU_PCT=""
BEST_STATUS=0
BEST_SPREAD_PCT="0.0"

run_phase_repeated() {
  local phase="$1" workers="$2"
  shift 2
  local min_ms="" max_ms="" best_ms="" repeat_index phase_failure_status=0
  BEST_WALL_MS=0
  BEST_PEAK_KIB=0
  BEST_CPU_PCT=""
  BEST_STATUS=0
  BEST_SPREAD_PCT="0.0"
  for ((repeat_index = 1; repeat_index <= REPEAT; repeat_index++)); do
    run_phase "$phase" "$workers" "$repeat_index" "$@"
    if [[ -z "$min_ms" || "$LAST_WALL_MS" -lt "$min_ms" ]]; then min_ms="$LAST_WALL_MS"; fi
    if [[ -z "$max_ms" || "$LAST_WALL_MS" -gt "$max_ms" ]]; then max_ms="$LAST_WALL_MS"; fi
    if [[ "$LAST_STATUS" -ne 0 && "$phase_failure_status" -eq 0 ]]; then
      phase_failure_status="$LAST_STATUS"
    fi
    if [[ -z "$best_ms" || "$LAST_WALL_MS" -lt "$best_ms" ]]; then
      best_ms="$LAST_WALL_MS"
      BEST_WALL_MS="$LAST_WALL_MS"
      BEST_PEAK_KIB="$LAST_PEAK_KIB"
      BEST_CPU_PCT="$LAST_CPU_PCT"
    fi
  done
  BEST_STATUS="$phase_failure_status"
  if [[ "$REPEAT" -gt 1 && "$min_ms" -gt 0 ]]; then
    BEST_SPREAD_PCT="$(awk -v lo="$min_ms" -v hi="$max_ms" 'BEGIN {printf "%.1f", (hi - lo) * 100 / lo}')"
  else
    BEST_SPREAD_PCT="0.0"
  fi
}

# ---------------------------------------------------------------------------
# Measurement phases
# ---------------------------------------------------------------------------
smt_baseline_command() {
  local -a cmd=("$VERUS_BIN" --triggers-mode silent --num-threads 1)
  if [[ "$CORE_MODE" == focused ]]; then
    # --no-cheating and --verify-root are mutually exclusive in Verus; the
    # focused root is an advisory benchmark workload, not a release gate.
    cmd+=(--rlimit "$FOCUSED_SMT_RLIMIT" --verify-root --verify-function check_dag_structure_with_work)
  else
    cmd+=(--no-cheating --rlimit "$MODULE_SMT_RLIMIT")
  fi
  cmd+=("$SCRIPT_DIR/first_order_core.rs")
  printf '%s\0' "${cmd[@]}"
}

mutation_phase_command() {
  local workers="$1"
  shift
  printf '%s\0' env "VERUS_NUM_THREADS=1" "VERUS_MUTATION_WORKERS=$workers" \
    "$MRS_TOOLS_BIN" verus-mutation-check "$VERUS_BIN" \
    "$SCRIPT_DIR/first_order_core.rs" "$@"
}

declare -a BANK_ROWS=()
bank_phase() {
  local phase="$1" workers="$2" workload_id="$3"
  local wall_s peak_mb rss_per_worker index
  local IFS=$'\t'
  if [[ "$BEST_STATUS" -ne 0 ]]; then
    return
  fi
  wall_s="$(awk -v ms="$BEST_WALL_MS" 'BEGIN {printf "%.3f", ms / 1000}')"
  peak_mb=$(((BEST_PEAK_KIB + 1023) / 1024))
  rss_per_worker=$((peak_mb / workers))
  local -a fields=(
    "$DATE_UTC" "$RUN_ID" "$HOST_SLUG" "$CPU_MODEL" "$PHYSICAL_CORES" "$LOGICAL_CPUS"
    "$RAM_TOTAL_MB" "$KERNEL" "$ARCH" "$COMMIT" "$DIRTY" "$VERUS_BUILD"
    "$VERUS_VERSION_LINE" "$VERUS_SHA256" "$RUST_VERIFY_SHA256" "$VERUS_SOURCE_COMMIT"
    "$Z3_VERSION" "$Z3_SHA256" "$Z3_SOURCE_COMMIT" "$RUSTC_VERSION"
    "$CXX_VERSION" "$GLIBC_VERSION" "$MRS_TOOLS_SHA256" "$MODE" "$phase"
    "$workload_id" "$workers" "$wall_s" "${BEST_CPU_PCT:-}" "$peak_mb"
    "$rss_per_worker" "$BEST_STATUS" "$REPEAT" "$BEST_SPREAD_PCT" "$OUT_DIR"
  )
  for index in "${!fields[@]}"; do
    fields[index]="${fields[index]//$'\t'/ }"
    fields[index]="${fields[index]//$'\r'/ }"
    fields[index]="${fields[index]//$'\n'/ }"
  done
  BANK_ROWS+=("${fields[*]}")
}

FAILED=0
if [[ "$MODE" == full ]]; then
  run_phase_repeated full "$FULL_WORKERS" env \
    "VERUS=$VERUS_BIN" \
    "VERUS_THREADS=$FULL_WORKERS" \
    "VERUS_MUTATION_WORKERS=$FULL_WORKERS" \
    "VERUS_LOG=$OUT_DIR/verus-verification.log" \
    "$SCRIPT_DIR/verify.sh"
  bank_phase full "$FULL_WORKERS" "$FULL_WORKLOAD_ID"
  if [[ "$BEST_STATUS" -ne 0 ]]; then
    FAILED=1
  fi
else
  if [[ "$DO_SMT_BASELINE" -eq 1 ]]; then
    mapfile -d '' -t smt_cmd < <(smt_baseline_command)
    run_phase_repeated smt1 1 "${smt_cmd[@]}"
    bank_phase smt1 1 "$SMT_WORKLOAD_ID"
    if [[ "$BEST_STATUS" -ne 0 ]]; then
      printf 'warning: smt1 baseline failed (status %s); continuing with mutation phases\n' "$BEST_STATUS" >&2
    fi
  fi
  mutation_args=()
  for mutation in "${probe_mutations[@]}"; do
    mutation_args+=(--mutation "$mutation")
  done
  for worker_count in "${WORKERS[@]}"; do
    mapfile -d '' -t mut_cmd < <(mutation_phase_command "$worker_count" "${mutation_args[@]}")
    run_phase_repeated "mut${worker_count}" "$worker_count" "${mut_cmd[@]}"
    bank_phase "mut${worker_count}" "$worker_count" "$MUTATION_WORKLOAD_ID"
    if [[ "$BEST_STATUS" -ne 0 ]]; then
      printf 'error: mutation phase mut%s failed (status %s); see %s\n' \
        "$worker_count" "$BEST_STATUS" "$OUT_DIR" >&2
      FAILED=1
      break
    fi
  done
fi

# ---------------------------------------------------------------------------
# Cross-host comparison table over the existing bank
# ---------------------------------------------------------------------------
cross_host_table() {
  local bank="$1" rows
  if [[ ! -f "$bank" ]]; then
    printf '_(no comparable banked probe rows yet)_\n'
    return
  fi
  rows="$(awk -F'\t' \
    -v want_commit="$COMMIT" \
    -v want_build="$VERUS_BUILD" \
    -v want_verus="$VERUS_SHA256" \
    -v want_rust_verify="$RUST_VERIFY_SHA256" \
    -v want_verus_source="$VERUS_SOURCE_COMMIT" \
    -v want_z3="$Z3_SHA256" \
    -v want_z3_version="$Z3_VERSION" \
    -v want_z3_source="$Z3_SOURCE_COMMIT" \
    -v want_rustc="$RUSTC_VERSION" \
    -v want_workload="$MUTATION_WORKLOAD_ID" '
      NR == 1 {
        for (i = 1; i <= NF; i++) col[$i] = i
        next
      }
      {
        if ($(col["mode"]) != "probe" || $(col["phase"]) !~ /^mut/) next
        if ($(col["dirty"]) != "clean") next
        if ($(col["commit"]) != want_commit) next
        if ($(col["verus_build"]) != want_build) next
        if ($(col["workload_id"]) != want_workload) next
        if (want_build == "source") {
          if ($(col["verus_source_commit"]) != want_verus_source) next
          if ($(col["z3_version"]) != want_z3_version) next
          if ($(col["z3_source_commit"]) != want_z3_source) next
          if ($(col["rustc"]) != want_rustc) next
        } else {
          if ($(col["verus_sha256"]) != want_verus) next
          if ($(col["rust_verify_sha256"]) != want_rust_verify) next
          if ($(col["z3_sha256"]) != want_z3) next
        }

        h = $(col["host_slug"])
        run = $(col["run_id"])
        key = h SUBSEP run
        host[key] = h
        position[key] = NR
        cores[key] = $(col["physical_cores"])
        status = $(col["status"]) + 0
        if (status != 0) {
          failed[key] = 1
          next
        }
        succeeded[key] = 1
        w = $(col["workers"]) + 0
        wall = $(col["wall_s"]) + 0
        if (w == 1) base[key] = wall
        if (!(key in topw) || w > topw[key]) {
          topw[key] = w
          topwall[key] = wall
          toprss[key] = $(col["peak_rss_mb"])
        }
      }
      END {
        for (key in succeeded) {
          if (failed[key]) continue
          h = host[key]
          if (!(h in selected) || position[key] > position[selected[h]]) {
            selected[h] = key
          }
        }
        for (h in selected) {
          key = selected[h]
          speedup = "-"
          efficiency = "-"
          if (base[key] > 0 && topwall[key] > 0) {
            speedup = sprintf("%.2fx", base[key] / topwall[key])
            efficiency = sprintf("%.0f", (base[key] / topwall[key]) * 100 / topw[key])
          }
          printf "%s\t%s\t%s\t%.3f\t%s\t%s\t%s\n", \
            h, cores[key], topw[key], topwall[key], speedup, efficiency, toprss[key]
        }
      }
    ' "$bank" | sort -t$'\t' -k4,4n)"
  if [[ -z "$rows" ]]; then
    printf '_(no comparable banked probe rows yet)_\n'
    return
  fi
  printf '| Host | Cores | Workers | Mutation wall (s) | Speedup | Efficiency (%%) | Peak RSS (MB) |\n'
  printf '|---|---:|---:|---:|---:|---:|---:|\n'
  printf '%s\n' "$rows" | awk -F'\t' '
    { printf "| %s | %s | %s | %s | %s | %s | %s |\n", $1, $2, $3, $4, $5, $6, $7 }
  '
}

# ---------------------------------------------------------------------------
# Report
# ---------------------------------------------------------------------------
write_report() {
  local report_file="$1"
  local bank="$BANK_DIR/bank.tsv"
  {
    printf '# Verus verification hardware benchmark — %s on `%s`\n\n' "$DATE_UTC" "$HOST_SLUG"
    if [[ "$FAILED" -ne 0 ]]; then
      printf '> Status: failed measurement; not banked. Generated by `formal/superposition-checker/bench_hardware.sh`.\n'
    else
      printf '> Status: measurement record, generated by `formal/superposition-checker/bench_hardware.sh`.\n'
    fi
    printf '> This measures Verus verification cost on a fixed, pinned workload; it is not a release gate\n'
    printf '> result unless `mode=full` and exit status is 0. See [`README.md`](README.md) for the method.\n\n'
    printf '## Provenance\n\n'
    printf '| Field | Value |\n|---|---|\n'
    printf '| Date | %s |\n' "$DATE_UTC"
    printf '| Host | `%s` |\n' "$HOST_SLUG"
    printf '| CPU | %s |\n' "$CPU_MODEL"
    printf '| Cores | %s usable physical / %s allowed logical |\n' "$PHYSICAL_CORES" "$LOGICAL_CPUS"
    printf '| RAM | %s MB host total, %s MB process-available |\n' "$RAM_TOTAL_MB" "$AVAILABLE_MEMORY_MB"
    printf '| Kernel | %s (%s) |\n' "$KERNEL" "$ARCH"
    printf '| Commit | `%s` (worktree: %s) |\n' "$COMMIT" "$DIRTY"
    printf '| Verus build | %s |\n' "$VERUS_BUILD"
    printf '| Verus | %s |\n' "$VERUS_VERSION_LINE"
    printf '| Verus source commit | `%s` |\n' "$VERUS_SOURCE_COMMIT"
    printf '| Verus SHA-256 | `%s` |\n' "$VERUS_SHA256"
    printf '| rust_verify SHA-256 | `%s` |\n' "$RUST_VERIFY_SHA256"
    printf '| Z3 | %s (`%s`) |\n' "$Z3_VERSION" "$Z3_SHA256"
    printf '| Z3 source commit | `%s` |\n' "$Z3_SOURCE_COMMIT"
    printf '| mrs-tools SHA-256 | `%s` |\n' "$MRS_TOOLS_SHA256"
    printf '| Rust toolchain | `%s` |\n' "$RUSTUP_TOOLCHAIN"
    if [[ "$VERUS_BUILD" == source ]]; then
      printf '| vstd lock SHA-256 | `%s` |\n' "$VSTD_LOCK_SHA256"
    fi
    printf '| rustc | %s |\n' "$RUSTC_VERSION"
    printf '| C++ compiler | %s |\n' "$CXX_VERSION"
    printf '| glibc | %s |\n' "$GLIBC_VERSION"
    printf '| Mode | %s |\n' "$MODE"
    if [[ "$MODE" == probe ]]; then
      printf '| SMT workload | `%s` |\n' "$SMT_WORKLOAD_ID"
      printf '| Mutation workload | `%s` (%s selected) |\n' \
        "$MUTATION_WORKLOAD_ID" "${#probe_mutations[@]}"
    else
      printf '| Full workload | `%s` |\n' "$FULL_WORKLOAD_ID"
    fi
    printf '| Repeats | %s |\n' "$REPEAT"
    printf '| Raw artifacts | `%s` |\n\n' "$OUT_DIR"

    printf '## Phases\n\n'
    printf '| Phase | Workload | Workers | Wall (s) | CPU (%%) | Peak session RSS (MB) | RSS / worker (MB) | Spread | Status |\n'
    printf '|---|---|---:|---:|---:|---:|---:|---:|---:|\n'
    awk -F'\t' -v repeats="$REPEAT" \
      -v smt_workload="$SMT_WORKLOAD_ID" \
      -v mutation_workload="$MUTATION_WORKLOAD_ID" \
      -v full_workload="$FULL_WORKLOAD_ID" '
        NR == 1 { next }
        {
          phase = $1
          if (!(phase in seen)) {
            order[++n] = phase
            seen[phase] = 1
            phase_status[phase] = 0
            best[phase] = $0
            bestwall[phase] = $4 + 0
          } else if ($4 + 0 < bestwall[phase]) {
            best[phase] = $0
            bestwall[phase] = $4 + 0
          }
          if ($8 + 0 != 0 && phase_status[phase] == 0) phase_status[phase] = $8 + 0
          if ($4 + 0 > maxwall[phase]) maxwall[phase] = $4 + 0
          if (!(phase in minwall) || $4 + 0 < minwall[phase]) minwall[phase] = $4 + 0
        }
        END {
          for (i = 1; i <= n; i++) {
            p = order[i]
            split(best[p], f, "\t")
            workload = full_workload
            if (p == "smt1") workload = smt_workload
            else if (p ~ /^mut/) workload = mutation_workload
            spread = "0.0"
            if (repeats > 1 && minwall[p] > 0) {
              spread = sprintf("%.1f", (maxwall[p] - minwall[p]) * 100 / minwall[p])
            }
            printf "| %s | `%s` | %s | %s | %s | %s | %s | %s%% | %s |\n", \
              f[1], workload, f[2], f[4], (f[5] == "" ? "-" : f[5]), \
              f[6], f[7], spread, phase_status[p]
          }
        }
      ' "$RAW_TSV"

    if [[ "$MODE" == probe ]]; then
      printf '\n## Scaling within this run\n\n'
      printf '| Workers | Wall (s) | Speedup | Efficiency | CPU (%%) | Peak RSS (MB) |\n'
      printf '|---:|---:|---:|---:|---:|---:|\n'
      awk -F'\t' '
        NR == 1 { next }
        $1 ~ /^mut/ {
          w = $2 + 0
          if ($8 + 0 != 0) failed[w] = 1
          if (!(w in best) || $4 + 0 < bestwall[w]) {
            best[w] = $0
            bestwall[w] = $4 + 0
          }
          workers[w] = 1
        }
        END {
          base = failed[1] ? 0 : bestwall[1]
          for (w in workers) {
            if (failed[w]) continue
            split(best[w], f, "\t")
            if (base > 0) {
              speedup = base / f[4]
              efficiency = speedup * 100 / w
              printf "| %d | %s | %.2fx | %.0f%% | %s | %s |\n", w, f[4], speedup, efficiency, (f[5] == "" ? "-" : f[5]), f[6]
            } else {
              printf "| %d | %s | - | - | %s | %s |\n", w, f[4], (f[5] == "" ? "-" : f[5]), f[6]
            }
          }
        }
      ' "$RAW_TSV" | sort -t'|' -k2,2n
    fi

    printf '\n## Cross-host comparison\n\n'
    printf 'Latest successful clean probe run per host with matching source commit, build kind and mutation workload. Release rows require identical Verus/Z3 binaries; source rows require matching pinned Verus/Z3 commits and Rust toolchain. Speedup is the widest mutation phase against that run\x27s one-worker phase.\n\n'
    printf 'Verus build: `%s`. Mutation workload: `%s`.\n\n' "$VERUS_BUILD" "$MUTATION_WORKLOAD_ID"
    cross_host_table "$bank"
  } >"$report_file"
}

REPORT_FILE="$OUT_DIR/report.md"
BANK_REPORT=""
if [[ "$DO_BANK" -eq 1 && "$FAILED" -eq 0 && "${#BANK_ROWS[@]}" -gt 0 ]]; then
  mkdir -p "$BANK_DIR"
  BANK="$BANK_DIR/bank.tsv"
  if [[ ! -f "$BANK" ]]; then
    printf '%s\n' "$BANK_HEADER" >"$BANK"
  fi
  for row in "${BANK_ROWS[@]}"; do
    printf '%s\n' "$row" >>"$BANK"
  done
  BANK_REPORT="$BANK_DIR/${DATE_UTC}-${HOST_SLUG}.md"
  if [[ -e "$BANK_REPORT" ]]; then
    BANK_REPORT="$BANK_DIR/${RUN_ID}.md"
  fi
  report_suffix=2
  while [[ -e "$BANK_REPORT" ]]; do
    BANK_REPORT="$BANK_DIR/${RUN_ID}.${report_suffix}.md"
    report_suffix=$((report_suffix + 1))
  done
elif [[ "$DO_BANK" -eq 1 && "$FAILED" -ne 0 ]]; then
  printf 'not banked: failed run; raw artifacts remain in %s\n' "$OUT_DIR" >&2
fi

# Both reports are written after banking so the cross-host table includes this
# run.
write_report "$REPORT_FILE"
if [[ -n "$BANK_REPORT" ]]; then
  write_report "$BANK_REPORT"
  printf 'banked: %s\n' "$BANK"
  printf 'report: %s\n' "$BANK_REPORT"
fi
printf 'report: %s\n' "$REPORT_FILE"

if [[ "$FAILED" -ne 0 ]]; then
  exit 1
fi
