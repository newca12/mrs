#!/usr/bin/env bash
# formal/superposition-checker/bench_hardware.sh
#
# Compare hosts on the Verus verification gate. The workload is fixed and
# pinned (checked-in Verus release, fixed proof sources, fixed mutation names,
# fixed SMT resource limits), so the logical work is identical on every machine
# and wall time, CPU utilization and memory are the only variables.
#
# Two modes:
#
#   probe (default, a few minutes)
#     - smt1: single-CPU focused verification of check_dag_structure_with_work
#       (advisory workload, rlimit 1000, one Verus thread). This is the
#       single-core SMT latency sample, not a release gate.
#     - mut1, mutN: a fixed subset of 8 verifier-negative mutations run with
#       VERUS_MUTATION_WORKERS=1 and then with all detected physical cores.
#       The speedup between those two phases is the all-core scaling number.
#
#   full (release gate, roughly 45 minutes on an 8-core host)
#     - full: the complete formal/superposition-checker/verify.sh gate (4 proof
#       modules, reproducible runtime builds, 76 verifier-negative mutations and
#       57 compiled-runtime mutations) at full physical-core concurrency.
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
#   --workers LIST       Comma-separated mutation worker counts in probe mode
#                        (default: 1,<detected physical cores>)
#   --repeat N           Repeats per phase; the fastest is banked and the spread
#                        across repeats is recorded (default: 1)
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
#   VERUS_TOOLCHAIN_FILE Override the checked-in toolchain manifest
#   VERUS_INSTALL_DIR    Override the default Verus install root
#   VERUS_THREADS        Verus threads and mutation workers in --full mode
#   MRS_TOOLS_BIN        Reuse a prebuilt mrs_tools binary
#
# The script works with either `nix develop .#verus -c bench_hardware.sh` or a
# plain host that has the pinned Verus binary, cargo and GNU time installed.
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

MODE=probe
WORKERS_LIST=""
REPEAT=1
DO_BANK=1
OUT_DIR=""
BANK_DIR=""
CORE_MODE=focused
DO_SMT_BASELINE=1
MUTATIONS=()

die() {
  echo "bench_hardware: $*" >&2
  exit 2
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --full) MODE=full; shift ;;
    --workers) [[ $# -ge 2 ]] || die "--workers needs a value"; WORKERS_LIST="$2"; shift 2 ;;
    --repeat) [[ $# -ge 2 ]] || die "--repeat needs a value"; REPEAT="$2"; shift 2 ;;
    --mutation) [[ $# -ge 2 ]] || die "--mutation needs a value"; MUTATIONS+=("$2"); shift 2 ;;
    --core-module) CORE_MODE=module; shift ;;
    --skip-smt-baseline) DO_SMT_BASELINE=0; shift ;;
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

# shellcheck source=formal/superposition-checker/tools.sh
source "$SCRIPT_DIR/tools.sh"
formal_tools_setup
TOOLCHAIN_FILE="${VERUS_TOOLCHAIN_FILE:-$SCRIPT_DIR/verus-toolchain.json}"

if [[ -n "${VERUS:-}" ]]; then
  VERUS_BIN="$VERUS"
else
  VERUS_VERSION="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" verus)"
  VERUS_BIN="${VERUS_INSTALL_DIR:-$HOME/.local/opt/mrs-verus}/$VERUS_VERSION/verus"
fi
if [[ ! -x "$VERUS_BIN" ]]; then
  echo "verus binary not found: $VERUS_BIN" >&2
  echo "install it with: formal/superposition-checker/install-verus.sh" >&2
  exit 2
fi
VERUS_BIN="$(cd "$(dirname "$VERUS_BIN")" && pwd)/$(basename "$VERUS_BIN")"

TOOLCHAIN_HOME="${RUSTUP_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/rustup}"
export RUSTUP_HOME="$TOOLCHAIN_HOME"
export RUSTUP_TOOLCHAIN="$(mrs_tools verus-pin-field "$TOOLCHAIN_FILE" rust_toolchain)"

detect_physical_cores() {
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

PHYSICAL_CORES="$(detect_physical_cores)"
if [[ -z "$WORKERS_LIST" ]]; then
  if [[ "$PHYSICAL_CORES" -eq 1 ]]; then
    WORKERS_LIST="1"
  else
    WORKERS_LIST="1,$PHYSICAL_CORES"
  fi
fi
IFS=',' read -r -a WORKERS <<<"$WORKERS_LIST"
for worker_count in "${WORKERS[@]}"; do
  [[ "$worker_count" =~ ^[1-9][0-9]*$ ]] \
    || die "--workers entries must be positive integers, got: $worker_count"
done

# ---------------------------------------------------------------------------
# Host identity
# ---------------------------------------------------------------------------
cpu_model_raw="$(lscpu 2>/dev/null | awk -F: '/^Model name:/ {sub(/^[[:space:]]+/, "", $2); print $2; exit}' || true)"
CPU_MODEL="${cpu_model_raw:-unknown-cpu}"
CPU_MODEL="${CPU_MODEL//$'\t'/ }"
LOGICAL_CPUS="$(getconf _NPROCESSORS_ONLN 2>/dev/null || nproc 2>/dev/null || echo "$PHYSICAL_CORES")"
RAM_TOTAL_MB="$(awk '/^MemTotal:/ {printf "%d", $2 / 1024; exit}' /proc/meminfo 2>/dev/null || echo 0)"
AVAILABLE_MEMORY_MB="$(awk '/^MemAvailable:/ {printf "%d", $2 / 1024; exit}' /proc/meminfo 2>/dev/null || echo 0)"
KERNEL="$(uname -r)"
ARCH="$(uname -m)"
COMMIT="$(git -C "$ROOT" rev-parse --short HEAD)"
if [[ -n "$(git -C "$ROOT" status --porcelain)" ]]; then
  DIRTY=dirty
else
  DIRTY=clean
fi
VERUS_SHA256="$(sha256sum "$VERUS_BIN" | cut -d' ' -f1)"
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

STAMP="$(date -u +%Y%m%dT%H%M%SZ)"
DATE_UTC="$(date -u +%Y-%m-%d)"
RUN_ID="${STAMP}-${HOST_SLUG}"
OUT_DIR="${OUT_DIR:-${TMPDIR:-/tmp}/verus-perf-${STAMP}}"
BANK_DIR="${BANK_DIR:-$ROOT/docs/results/verus-perf}"
mkdir -p "$OUT_DIR"

# GNU time is optional; without it CPU percentage is left blank.
TIME_BIN="${GNU_TIME_BIN:-}"
if [[ -z "$TIME_BIN" ]]; then
  if [[ -x /usr/bin/time ]]; then
    TIME_BIN=/usr/bin/time
  else
    TIME_BIN="$(type -P time 2>/dev/null || true)"
  fi
fi

RAW_TSV="$OUT_DIR/phases.tsv"
printf 'phase\tworkers\trepeat\twall_s\tcpu_pct\tpeak_rss_mb\trss_per_worker_mb\tstatus\n' >"$RAW_TSV"

printf 'host_slug=%s cpu_model=%s physical_cores=%s logical_cpus=%s ram_total_mb=%s ram_available_mb=%s\n' \
  "$HOST_SLUG" "$CPU_MODEL" "$PHYSICAL_CORES" "$LOGICAL_CPUS" "$RAM_TOTAL_MB" "$AVAILABLE_MEMORY_MB"
printf 'verus_binary=%s verus_sha256=%s verus_version=%s\n' \
  "$VERUS_BIN" "$VERUS_SHA256" "$VERUS_VERSION_LINE"
printf 'mode=%s workers=%s repeat=%s recommended_workers=%s out_dir=%s\n' \
  "$MODE" "$WORKERS_LIST" "$REPEAT" "$RECOMMENDED_WORKERS" "$OUT_DIR"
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
  peak_kib=0
  while kill -0 "$child" 2>/dev/null; do
    rss_line="$(ps -eo sid=,rss= 2>/dev/null | awk -v sid="$child" '$1 == sid {sum += $2} END {print sum + 0}')"
    if [[ "$rss_line" =~ ^[0-9]+$ ]] && (( rss_line > peak_kib )); then
      peak_kib="$rss_line"
    fi
    sleep 0.1
  done
  wait "$child"
  status=$?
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
  local min_ms="" max_ms="" best_ms="" repeat_index
  for ((repeat_index = 1; repeat_index <= REPEAT; repeat_index++)); do
    run_phase "$phase" "$workers" "$repeat_index" "$@"
    if [[ -z "$min_ms" || "$LAST_WALL_MS" -lt "$min_ms" ]]; then min_ms="$LAST_WALL_MS"; fi
    if [[ -z "$max_ms" || "$LAST_WALL_MS" -gt "$max_ms" ]]; then max_ms="$LAST_WALL_MS"; fi
    if [[ -z "$best_ms" || "$LAST_WALL_MS" -lt "$best_ms" ]]; then
      best_ms="$LAST_WALL_MS"
      BEST_WALL_MS="$LAST_WALL_MS"
      BEST_PEAK_KIB="$LAST_PEAK_KIB"
      BEST_CPU_PCT="$LAST_CPU_PCT"
      BEST_STATUS="$LAST_STATUS"
    fi
  done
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
  printf '%s\0' env "VERUS_MUTATION_WORKERS=$workers" "$MRS_TOOLS_BIN" \
    verus-mutation-check "$VERUS_BIN" "$SCRIPT_DIR/first_order_core.rs" "$@"
}

declare -a BANK_ROWS=()
bank_phase() {
  local phase="$1" workers="$2"
  local wall_s peak_mb rss_per_worker
  wall_s="$(awk -v ms="$BEST_WALL_MS" 'BEGIN {printf "%.3f", ms / 1000}')"
  peak_mb=$(( (BEST_PEAK_KIB + 1023) / 1024 ))
  rss_per_worker=$(( peak_mb / workers ))
  BANK_ROWS+=("$(printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s' \
    "$DATE_UTC" "$RUN_ID" "$HOST_SLUG" "$CPU_MODEL" "$PHYSICAL_CORES" "$LOGICAL_CPUS" \
    "$RAM_TOTAL_MB" "$KERNEL" "$ARCH" "$COMMIT" "$DIRTY" "$VERUS_VERSION_LINE" \
    "$VERUS_SHA256" "$MODE" "$phase" "$workers" "$wall_s" "${BEST_CPU_PCT:-}" \
    "$peak_mb" "$rss_per_worker" "$BEST_STATUS" "$REPEAT" "$BEST_SPREAD_PCT" "$OUT_DIR")")
}

FAILED=0
if [[ "$MODE" == full ]]; then
  full_workers="${VERUS_THREADS:-$PHYSICAL_CORES}"
  if [[ ! "$full_workers" =~ ^[1-9][0-9]*$ ]]; then
    die "VERUS_THREADS must be a positive integer, got: $full_workers"
  fi
  run_phase_repeated full "$full_workers" env \
    "VERUS_THREADS=$full_workers" \
    "VERUS_MUTATION_WORKERS=$full_workers" \
    "VERUS_LOG=$OUT_DIR/verus-verification.log" \
    "$SCRIPT_DIR/verify.sh"
  bank_phase full "$full_workers"
  if [[ "$BEST_STATUS" -ne 0 ]]; then
    FAILED=1
  fi
else
  if [[ "$DO_SMT_BASELINE" -eq 1 ]]; then
    mapfile -d '' -t smt_cmd < <(smt_baseline_command)
    run_phase_repeated smt1 1 "${smt_cmd[@]}"
    bank_phase smt1 1
    if [[ "$BEST_STATUS" -ne 0 ]]; then
      printf 'warning: smt1 baseline failed (status %s); continuing with mutation phases\n' "$BEST_STATUS" >&2
    fi
  fi
  probe_mutations=("${MUTATIONS[@]}")
  if [[ "${#probe_mutations[@]}" -eq 0 ]]; then
    probe_mutations=("${DEFAULT_PROBE_MUTATIONS[@]}")
  fi
  mutation_args=()
  for mutation in "${probe_mutations[@]}"; do
    mutation_args+=(--mutation "$mutation")
  done
  for worker_count in "${WORKERS[@]}"; do
    mapfile -d '' -t mut_cmd < <(mutation_phase_command "$worker_count" "${mutation_args[@]}")
    run_phase_repeated "mut${worker_count}" "$worker_count" "${mut_cmd[@]}"
    bank_phase "mut${worker_count}" "$worker_count"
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
  local bank="$1"
  if [[ ! -f "$bank" ]] || [[ "$(awk -F'\t' '
    NR == 1 {
      for (i = 1; i <= NF; i++) col[$i] = i
      next
    }
    $(col["mode"]) == "probe" && $(col["phase"]) ~ /^mut/ { n++ }
    END { print n + 0 }
  ' "$bank")" -eq 0 ]]; then
    printf '_(no banked probe rows yet)_\n'
    return
  fi
  awk -F'\t' '
    NR == 1 {
      for (i = 1; i <= NF; i++) col[$i] = i
      next
    }
    {
      mode = $(col["mode"])
      phase = $(col["phase"])
      if (mode != "probe" || phase !~ /^mut/) next
      h = $(col["host_slug"])
      run = $(col["run_id"])
      w = $(col["workers"]) + 0
      wall = $(col["wall_s"]) + 0
      if (!(h in last_run) || last_run[h] != run) {
        # A new run starts: reset the baseline so a run is compared with its
        # own one-worker phase, never with an older run on the same host.
        last_run[h] = run
        delete base[h]
        delete topw[h]
      }
      hosts[h] = 1
      cores[h] = $(col["physical_cores"])
      if (w == 1) base[h] = wall
      if (!(h in topw) || w > topw[h]) {
        topw[h] = w
        topwall[h] = wall
        toprss[h] = $(col["peak_rss_mb"])
      }
    }
    END {
      for (h in hosts) {
        speedup = "-"
        efficiency = "-"
        if (h in base && base[h] > 0) {
          speedup = sprintf("%.2fx", base[h] / topwall[h])
          efficiency = sprintf("%.0f", (base[h] / topwall[h]) * 100 / topw[h])
        }
        printf "%s\t%s\t%s\t%.3f\t%s\t%s\t%s\n", h, cores[h], topw[h], topwall[h], speedup, efficiency, toprss[h]
      }
    }
  ' "$bank" | sort -t$'\t' -k4,4n | awk -F'\t' '
    BEGIN {
      print "| Host | Cores | Workers | Mutation wall (s) | Speedup | Efficiency (%) | Peak RSS (MB) |"
      print "|---|---:|---:|---:|---:|---:|---:|"
    }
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
    printf '> Status: measurement record, generated by `formal/superposition-checker/bench_hardware.sh`.\n'
    printf '> This measures Verus verification cost on a fixed, pinned workload; it is not a release gate\n'
    printf '> result unless `mode=full` and exit status is 0. See [`README.md`](README.md) for the method.\n\n'
    printf '## Provenance\n\n'
    printf '| Field | Value |\n|---|---|\n'
    printf '| Date | %s |\n' "$DATE_UTC"
    printf '| Host | `%s` |\n' "$HOST_SLUG"
    printf '| CPU | %s |\n' "$CPU_MODEL"
    printf '| Cores | %s physical / %s logical |\n' "$PHYSICAL_CORES" "$LOGICAL_CPUS"
    printf '| RAM | %s MB total, %s MB available |\n' "$RAM_TOTAL_MB" "$AVAILABLE_MEMORY_MB"
    printf '| Kernel | %s (%s) |\n' "$KERNEL" "$ARCH"
    printf '| Commit | `%s` (worktree: %s) |\n' "$COMMIT" "$DIRTY"
    printf '| Verus | %s |\n' "$VERUS_VERSION_LINE"
    printf '| Verus SHA-256 | `%s` |\n' "$VERUS_SHA256"
    printf '| Rust toolchain | `%s` |\n' "$RUSTUP_TOOLCHAIN"
    printf '| Mode | %s |\n' "$MODE"
    printf '| Repeats | %s |\n' "$REPEAT"
    printf '| Raw artifacts | `%s` |\n\n' "$OUT_DIR"

    printf '## Phases\n\n'
    printf '| Phase | Workers | Wall (s) | CPU (%%) | Peak session RSS (MB) | RSS / worker (MB) | Spread | Status |\n'
    printf '|---|---:|---:|---:|---:|---:|---:|---:|\n'
    awk -F'\t' -v repeats="$REPEAT" '
      NR == 1 { next }
      {
        phase = $1
        if (!(phase in seen)) {
          order[++n] = phase
          seen[phase] = 1
          best[phase] = $0
          bestwall[phase] = $4 + 0
        } else if ($4 + 0 < bestwall[phase]) {
          best[phase] = $0
          bestwall[phase] = $4 + 0
        }
        if ($4 + 0 > maxwall[phase]) maxwall[phase] = $4 + 0
        if (!(phase in minwall) || $4 + 0 < minwall[phase]) minwall[phase] = $4 + 0
      }
      END {
        for (i = 1; i <= n; i++) {
          p = order[i]
          split(best[p], f, "\t")
          spread = "0.0"
          if (repeats > 1 && minwall[p] > 0) {
            spread = sprintf("%.1f", (maxwall[p] - minwall[p]) * 100 / minwall[p])
          }
          printf "| %s | %s | %s | %s | %s | %s | %s%% | %s |\n", f[1], f[2], f[4], (f[5] == "" ? "-" : f[5]), f[6], f[7], spread, f[8]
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
          if (!(w in best) || $4 + 0 < bestwall[w]) {
            best[w] = $0
            bestwall[w] = $4 + 0
          }
          workers[w] = 1
        }
        END {
          base = bestwall[1]
          for (w in workers) {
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
    printf 'Banked probe runs, latest run per host; speedup is the all-core mutation phase against that same run\x27s one-worker phase.\n\n'
    cross_host_table "$bank"
  } >"$report_file"
}

REPORT_FILE="$OUT_DIR/report.md"
BANK_REPORT=""
if [[ "$DO_BANK" -eq 1 ]]; then
  mkdir -p "$BANK_DIR"
  BANK="$BANK_DIR/bank.tsv"
  if [[ ! -f "$BANK" ]]; then
    printf 'date\trun_id\thost_slug\tcpu_model\tphysical_cores\tlogical_cpus\tram_total_mb\tkernel\tarch\tcommit\tdirty\tverus_version\tverus_sha256\tmode\tphase\tworkers\twall_s\tcpu_pct\tpeak_rss_mb\trss_per_worker_mb\tstatus\trepeat\tspread_pct\traw_dir\n' >"$BANK"
  fi
  for row in "${BANK_ROWS[@]}"; do
    printf '%s\n' "$row" >>"$BANK"
  done
  BANK_REPORT="$BANK_DIR/${DATE_UTC}-${HOST_SLUG}.md"
  if [[ -e "$BANK_REPORT" ]]; then
    BANK_REPORT="$BANK_DIR/${DATE_UTC}T$(date -u +%H%M%S)-${HOST_SLUG}.md"
  fi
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
