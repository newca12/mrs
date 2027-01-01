#!/usr/bin/env bash
# Rebuild compact joins after the raw measurement scripts complete.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
manifest="$out/case_manifest.tsv"
strict="$out/strict_measurement_summary.tsv"
telemetry="$out/structural_telemetry.tsv"

awk -F '\t' -v OFS='\t' '
FILENAME == ARGV[1] {
  if (FNR == 1) next
  ids[++count] = $1; regime[$1] = $5
  next
}
FILENAME == ARGV[2] {
  if (FNR == 1) { for (i = 1; i <= NF; i++) s[$i] = i; next }
  id = $(s["case_id"]); kind = $(s["process_kind"])
  if (kind == "fresh_verify") {
    load[id] = $(s["mean_load_ms"]); load_min[id] = $(s["min_load_ms"]); load_max[id] = $(s["max_load_ms"])
    replay[id] = $(s["mean_verify_ms"]); replay_min[id] = $(s["min_verify_ms"]); replay_max[id] = $(s["max_verify_ms"])
    verdict[id] = $(s["last_verdict"])
  } else if (kind == "shared_replay") {
    shared[id] = $(s["mean_verify_ms"]); shared_min[id] = $(s["min_verify_ms"]); shared_max[id] = $(s["max_verify_ms"])
  }
  if ($(s["max_rss_kb"]) > rss[id]) rss[id] = $(s["max_rss_kb"])
  next
}
FILENAME == ARGV[3] {
  if (FNR == 1) { for (i = 1; i <= NF; i++) t[$i] = i; next }
  id = $(t["case_id"])
  main_bytes[id] = $(t["problem_main_source_bytes"]); include_bytes[id] = $(t["problem_include_source_bytes"])
  proof_bytes[id] = $(t["proof_source_bytes"]); problem_formulas[id] = $(t["problem_formulas"])
  proof_formulas[id] = $(t["proof_formulas"]); proof_literals[id] = $(t["proof_clause_literals"])
  nodes[id] = $(t["total_step_formula_nodes"]); literals[id] = $(t["total_step_clause_literals"])
  max_nodes[id] = $(t["max_step_formula_nodes"]); rules[id] = $(t["rule_summary"]); detail[id] = $(t["detail"])
}
END {
  print "case_id", "regime", "mean_load_ms", "load_range_ms", "mean_fresh_replay_ms", "fresh_replay_range_ms", "mean_shared_replay_ms", "shared_replay_range_ms", "load_share_pct", "max_rss_mb", "main_problem_bytes", "include_source_bytes", "proof_bytes", "problem_formulas", "proof_formulas", "proof_clause_literals", "total_formula_nodes", "total_clause_literals", "max_step_formula_nodes", "verdict", "detail", "rule_summary"
  for (i = 1; i <= count; i++) {
    id = ids[i]
    total = load[id] + replay[id]
    share = total > 0 ? 100 * load[id] / total : 0
    print id, regime[id], load[id], sprintf("%.3f..%.3f", load_min[id], load_max[id]), replay[id],
      sprintf("%.3f..%.3f", replay_min[id], replay_max[id]), shared[id],
      sprintf("%.3f..%.3f", shared_min[id], shared_max[id]), sprintf("%.2f", share),
      sprintf("%.1f", rss[id] / 1024), main_bytes[id], include_bytes[id], proof_bytes[id],
      problem_formulas[id], proof_formulas[id], proof_literals[id], nodes[id], literals[id], max_nodes[id],
      verdict[id], detail[id], rules[id]
  }
}' "$manifest" "$strict" "$telemetry" > "$out/external_case_summary.tsv"

{
  printf 'case_id\tseries\tsize\tmean_load_ms\tmean_fresh_replay_ms\tmean_shared_replay_ms\tfresh_total_ms\tmax_rss_mb\n'
  awk -F '\t' -v OFS='\t' '
  NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
  $col["case_id"] ~ /^synthetic-(linear|large-problem)-/ {
    if ($col["process_kind"] == "fresh_verify") {
      load[$col["case_id"]] = $col["mean_load_ms"]
      replay[$col["case_id"]] = $col["mean_verify_ms"]
      rss[$col["case_id"]] = $col["max_rss_kb"]
    } else if ($col["process_kind"] == "shared_replay") {
      shared[$col["case_id"]] = $col["mean_verify_ms"]
    }
  }
  END {
    for (id in load) {
      size = id; sub(/^.*-/, "", size)
      series = id ~ /^synthetic-linear-/ ? "linear-proof" : "large-problem"
      print id, series, size, load[id], replay[id], shared[id], sprintf("%.3f", load[id] + replay[id]), sprintf("%.1f", rss[id] / 1024)
    }
  }' "$strict" | sort -t $'\t' -k2,2 -k3,3n
} > "$out/synthetic_scaling.tsv"

shared_repetitions="$(awk -F '\t' '$1 == "shared_process_repetitions" {print $2}' "$out/measurement_environment.tsv")"
awk -F '\t' -v OFS='\t' -v shared_repetitions="$shared_repetitions" '
FILENAME == ARGV[1] {
  if (FNR == 1) next
  ids[++count] = $1
  next
}
FILENAME == ARGV[2] {
  if (FNR == 1) { for (i = 1; i <= NF; i++) col[$i] = i; next }
  id = $(col["case_id"]); kind = $(col["process_kind"])
  if (kind == "fresh_verify") fresh[id] = $(col["mean_process_elapsed_s"])
  if (kind == "shared_replay") shared[id] = $(col["mean_process_elapsed_s"])
}
END {
  print "case_id", "fresh_processes", "mean_fresh_elapsed_s", "fresh_baseline_s", "shared_process_elapsed_s", "observed_saved_s", "observed_saved_pct"
  for (i = 1; i <= count; i++) {
    id = ids[i]
    baseline = fresh[id] * shared_repetitions
    saved = baseline - shared[id]
    print id, shared_repetitions, fresh[id], sprintf("%.3f", baseline), shared[id], sprintf("%.3f", saved), sprintf("%.2f", 100 * saved / baseline)
  }
}' "$manifest" "$strict" > "$out/repeated_candidate_summary.tsv"
