#!/usr/bin/env bash
# Reprofile strict plus the opt-in Verus shadow stages on a small contrast set.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
tptp_root="${TPTP_ROOT:-$archive_root/TPTP-v10.0.0}"
runtime="${FORMAL_BIN:-/tmp/opencode/mrs-verus-strict-study6}"
repeats="${BRIDGE_REPEATS:-2}"
time_bin="${TIME_BIN:-$(type -P time || true)}"
manifest="$out/bridge_case_manifest.tsv"

[[ -x "$runtime" && -f "$runtime.json" ]] || {
    echo "measure-bridge: missing built runtime and sidecar: $runtime" >&2
    exit 1
}
[[ -n "$time_bin" ]] || { echo "measure-bridge: GNU time not found" >&2; exit 1; }
[[ "$repeats" =~ ^[1-9][0-9]*$ ]] || { echo "measure-bridge: invalid BRIDGE_REPEATS" >&2; exit 1; }

cd "$root"
cargo build --release -p mrs-proover --bin mrs-proover
proover="$root/target/release/mrs-proover"
runtime_sha="$(sha256sum "$runtime" | awk '{print $1}')"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/bridge-cost.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
raw="$out/bridge_contrast.tsv"

printf 'case_id\trepetition\tload_ms\tstrict_ms\tbridge_prep_ms\tbridge_search_ms\tencode_ms\tverus_ms\tbridge_total_ms\ttotal_ms\twire_tokens\twire_bytes\tdag_nodes\tstrict_verdict\tshadow_verdict\tshadow_detail\tprocess_elapsed_s\tprocess_user_s\tprocess_system_s\tprocess_max_rss_kb\texit\n' > "$raw"

while IFS=$'\t' read -r case_id edition division problem; do
    [[ "$case_id" == "case_id" ]] && continue
    proof="$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s"
    problem_path="$archive_root/problems/$edition/$(printf '%s' "$division" | tr '[:lower:]' '[:upper:]')/$problem.p"
    for ((rep = 1; rep <= repeats; rep++)); do
        stdout="$tmp/stdout"
        stderr="$tmp/stderr"
        timing="$tmp/timing"
        TPTP="$tptp_root" "$time_bin" -f '%e\t%U\t%S\t%M\t%x' -o "$timing" \
            "$proover" --strict --trace-stages --verus-shadow "$runtime" \
            --verus-sha256 "$runtime_sha" --time 300 --problem "$problem_path" "$proof" \
            > "$stdout" 2> "$stderr"
        strict_verdict="$(awk '/^% SZS status / {sub(/^% SZS status /, ""); print; exit}' "$stdout")"
        trace_json="$(awk '/^% Verus trace: / {sub(/^% Verus trace: /, ""); print; exit}' "$stderr")"
        shadow_json="$(awk '/^% Verus shadow: / {sub(/^% Verus shadow: /, ""); print; exit}' "$stderr")"
        trace="$(printf '%s' "$trace_json" | jaq -r '[.t_load_ms,.t_strict_ms,.t_bridge_prep_ms,.t_bridge_search_ms,.t_encode_ms,.t_verus_ms,.t_bridge_total_ms,.t_total_ms,.wire_tokens,.wire_bytes,.dag_nodes] | @tsv')"
        shadow="$(printf '%s' "$shadow_json" | jaq -r '[.verdict.kind,(.verdict.detail // "")] | @tsv')"
        IFS=$'\t' read -r shadow_verdict shadow_detail <<< "$shadow"
        metrics="$(cat "$timing")"
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
            "$case_id" "$rep" "$trace" "$strict_verdict" "$shadow_verdict" \
            "$(printf '%s' "$shadow_detail" | tr '\t\n\r' '   ')" "$metrics" >> "$raw"
    done
done < "$manifest"

{
  printf 'case_id\truns\tmean_load_ms\tmean_strict_ms\tmean_bridge_prep_ms\tmean_bridge_search_ms\tmean_encode_ms\tmean_verus_ms\tmean_bridge_total_ms\tmean_total_ms\tmean_process_elapsed_s\tmax_rss_kb\tlast_strict_verdict\tlast_shadow_verdict\n'
  awk -F '\t' -v OFS='\t' '
  NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
  {
    key = $1; n[key]++
    for (field in col) if (field ~ /_ms$/ || field ~ /^process_elapsed_s$/ || field ~ /^process_user_s$/ || field ~ /^process_system_s$/) sum[key,field] += $(col[field])
    if ($(col["process_max_rss_kb"]) > rss[key]) rss[key] = $(col["process_max_rss_kb"])
    strict[key] = $(col["strict_verdict"]); shadow[key] = $(col["shadow_verdict"])
  }
  END {
    for (key in n) print key, n[key],
      sprintf("%.3f", sum[key,"load_ms"] / n[key]),
      sprintf("%.3f", sum[key,"strict_ms"] / n[key]),
      sprintf("%.3f", sum[key,"bridge_prep_ms"] / n[key]),
      sprintf("%.3f", sum[key,"bridge_search_ms"] / n[key]),
      sprintf("%.3f", sum[key,"encode_ms"] / n[key]),
      sprintf("%.3f", sum[key,"verus_ms"] / n[key]),
      sprintf("%.3f", sum[key,"bridge_total_ms"] / n[key]),
      sprintf("%.3f", sum[key,"total_ms"] / n[key]),
      sprintf("%.3f", sum[key,"process_elapsed_s"] / n[key]),
      rss[key], strict[key], shadow[key]
  }' "$raw" | sort -t $'\t' -k1,1
} > "$out/bridge_contrast_summary.tsv"

printf 'runtime_sha256\t%s\nruntime_path\t%s\nverus_version\t%s\ncore_sha256\t%s\nsource_commit\t%s\nsource_dirty\t%s\nchecker_status\t%s\nir_schema_status\t%s\n' \
    "$runtime_sha" "$runtime" "$(jaq -r .verus_version "$runtime.json")" \
    "$(jaq -r .core_sha256 "$runtime.json")" \
    "$(jaq -r .source_commit "$runtime.json")" \
    "$(jaq -r .source_dirty "$runtime.json")" \
    "$(jaq -r .supported_rules.checker_status "$runtime.json")" \
    "$(jaq -r .supported_rules.ir_schema_status "$runtime.json")" > "$out/bridge_environment.tsv"
