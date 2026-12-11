#!/usr/bin/env bash
# Record identity, resource usage, and command output for a formal-verification experiment.
set -euo pipefail

TIME_BIN="${GNU_TIME_BIN:-}"
if [[ -z "$TIME_BIN" && -x /usr/bin/time ]]; then
  TIME_BIN=/usr/bin/time
elif [[ -z "$TIME_BIN" ]]; then
  TIME_BIN="$(type -P time 2>/dev/null || true)"
fi
if [[ $# -lt 2 || ! -x "$TIME_BIN" ]] || ! command -v setsid >/dev/null 2>&1 \
  || ! command -v ps >/dev/null 2>&1; then
  printf 'usage: %s OUTPUT_DIR -- COMMAND [ARG ...]\n' "$0" >&2
  printf 'GNU time, setsid, and ps are required\n' >&2
  exit 2
fi

ROOT="$(git rev-parse --show-toplevel)"
OUTPUT_DIR="$1"
shift
if [[ "${1:-}" == "--" ]]; then
  shift
fi
if [[ $# -eq 0 ]]; then
  printf 'missing command\n' >&2
  exit 2
fi
mkdir -p "$OUTPUT_DIR"

{
  printf 'timestamp_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'source_commit=%s\n' "$(git -C "$ROOT" rev-parse HEAD)"
  printf 'source_branch=%s\n' "$(git -C "$ROOT" branch --show-current)"
  printf 'workspace=%s\n' "$ROOT"
  if [[ -n "${VERUS:-}" ]]; then
    printf 'verus_binary=%s\n' "$VERUS"
    if [[ -x "$VERUS" ]]; then
      printf 'verus_binary_sha256=%s\n' "$(sha256sum "$VERUS" | awk '{print $1}')"
    fi
  fi
  if [[ -n "${RUSTUP_TOOLCHAIN:-}" ]]; then
    printf 'rustup_toolchain=%s\n' "$RUSTUP_TOOLCHAIN"
  fi
  printf 'command='
  printf '%q ' "$@"
  printf '\n'
  printf 'git_status_begin\n'
  git -C "$ROOT" status --short --branch
  printf 'git_status_end\n'
  printf 'logical_cpus=%s\n' "$(getconf _NPROCESSORS_ONLN)"
  if command -v nproc >/dev/null 2>&1; then
    printf 'available_cpus=%s\n' "$(nproc)"
  fi
  if command -v lscpu >/dev/null 2>&1; then
    printf 'cpu_model=%s\n' "$(lscpu | awk -F: '/^Model name:/ {sub(/^[[:space:]]+/, "", $2); print $2; exit}')"
    printf 'physical_cores=%s\n' "$(lscpu -p=CORE,SOCKET | awk -F, '!/^#/ {print $1 "-" $2}' | sort -u | wc -l)"
  fi
  if command -v free >/dev/null 2>&1; then
    free -b
  fi
  uname -a
} >"$OUTPUT_DIR/metadata.txt"

(
  cd "$ROOT"
  git ls-files --modified --others --exclude-standard -z \
    | sort -z \
    | xargs -0 -r sha256sum
) >"$OUTPUT_DIR/dirty-source.sha256"
sha256sum "$OUTPUT_DIR/dirty-source.sha256" >"$OUTPUT_DIR/dirty-source.digest"

set +e
MRS_VERUS_TIMING=1 setsid "$TIME_BIN" -v -o "$OUTPUT_DIR/time.txt" \
  "$@" >"$OUTPUT_DIR/output.txt" 2>&1 &
child=$!
peak_rss_kib=0
samples=0
while kill -0 "$child" 2>/dev/null; do
  rss_kib="$(ps -eo sid=,rss= 2>/dev/null | awk -v sid="$child" \
    '$1 == sid {sum += $2} END {print sum + 0}')"
  if [[ "$rss_kib" -gt "$peak_rss_kib" ]]; then
    peak_rss_kib="$rss_kib"
  fi
  samples=$((samples + 1))
  sleep 0.1
done
wait "$child"
status=$?
set -e
cat "$OUTPUT_DIR/output.txt"
{
  printf 'peak_session_rss_kib=%s\n' "$peak_rss_kib"
  printf 'rss_samples=%s\n' "$samples"
} >"$OUTPUT_DIR/rss-samples.txt"
printf 'exit_status=%s\n' "$status" >>"$OUTPUT_DIR/metadata.txt"
exit "$status"
