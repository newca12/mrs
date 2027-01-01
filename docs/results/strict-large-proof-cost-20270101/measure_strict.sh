#!/usr/bin/env bash
# Fresh process and shared-loaded-input strict replay measurements.
# External campaign proofs/problems are read-only. Raw command output stays in TMPDIR.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
manifest="$out/case_manifest.tsv"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
problems_root="$archive_root/problems"
tptp_root="${TPTP_ROOT:-$archive_root/TPTP-v10.0.0}"
fresh_reps="${FRESH_REPS:-3}"
shared_repeats="${SHARED_REPEATS:-2}"
time_bin="${TIME_BIN:-$(type -P time || true)}"

if [[ -z "$time_bin" ]]; then
    echo "measure: GNU time executable not found; set TIME_BIN" >&2
    exit 1
fi
if [[ ! "$fresh_reps" =~ ^[1-9][0-9]*$ || ! "$shared_repeats" =~ ^[1-9][0-9]*$ ]]; then
    echo "measure: FRESH_REPS and SHARED_REPEATS must be positive" >&2
    exit 1
fi

cd "$root"
cargo build --release -p mrs-proover --example strict_cost_diagnostic --bin mrs-proover
probe="$root/target/release/examples/strict_cost_diagnostic"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/strict-cost.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
raw="$out/strict_measurements.tsv"

printf 'case_id\tprocess_kind\tprocess_run\trepetition\tload_us\tverify_us\tproblem_main_source_bytes\tproblem_include_source_bytes\tproof_source_bytes\tproblem_formulas\tproof_formulas\tproof_clause_literals\ttotal_step_formula_nodes\ttotal_step_clause_literals\tmax_step_formula_nodes\trule_summary\tverdict\tdetail\telapsed_s\tuser_s\tsystem_s\tmax_rss_kb\texit\n' > "$raw"

append_run() {
    local case_id="$1"
    local process_kind="$2"
    local process_run="$3"
    shift 3
    local stdout="$tmp/stdout.tsv"
    local timing="$tmp/time.tsv"
    "$time_bin" -f '%e\t%U\t%S\t%M\t%x' -o "$timing" \
        "$probe" --case "$case_id" "$@" > "$stdout"
    local metrics
    metrics="$(cat "$timing")"
    awk -F '\t' -v OFS='\t' -v case_id="$case_id" -v kind="$process_kind" \
        -v run="$process_run" -v metrics="$metrics" '
        NR == 1 { next }
        {
            print case_id, kind, run, $3, $4, $5, $6, $7, $8, $9, $10,
                  $11, $12, $13, $14, $15, $16, $17,
                  metrics
        }
    ' "$stdout" >> "$raw"
}

while IFS=$'\t' read -r case_id edition division problem regime recorded_strict recorded_formal; do
    [[ "$case_id" == "case_id" ]] && continue
    proof="$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s"
    problem_path="$problems_root/$edition/$(printf '%s' "$division" | tr '[:lower:]' '[:upper:]')/$problem.p"
    [[ -f "$proof" ]] || { echo "measure: missing proof $proof" >&2; exit 1; }
    [[ -f "$problem_path" ]] || { echo "measure: missing problem $problem_path" >&2; exit 1; }

    # Warm the named external inputs once. This run is deliberately discarded;
    # all retained fresh-process rows are warm-filesystem measurements.
    "$probe" --case "$case_id" --proof "$proof" --problem "$problem_path" \
        --problems-root "$tptp_root" --load-only >/dev/null

    append_run "$case_id" load_only 1 \
        --proof "$proof" --problem "$problem_path" --problems-root "$tptp_root" --load-only
    for ((run = 1; run <= fresh_reps; run++)); do
        append_run "$case_id" fresh_verify "$run" \
            --proof "$proof" --problem "$problem_path" --problems-root "$tptp_root" --repeats 1
    done
    append_run "$case_id" shared_replay 1 \
        --proof "$proof" --problem "$problem_path" --problems-root "$tptp_root" \
        --repeats "$shared_repeats"
done < "$manifest"

for size in 100 1000 10000 30000 100000; do
    case_id="synthetic-linear-$size"
    append_run "$case_id" load_only 1 --synthetic-linear-copies "$size" --load-only
    append_run "$case_id" fresh_verify 1 --synthetic-linear-copies "$size" --repeats 1
    append_run "$case_id" shared_replay 1 --synthetic-linear-copies "$size" \
        --repeats "$shared_repeats"
done
for size in 1000 10000 50000 100000; do
    case_id="synthetic-large-problem-$size"
    append_run "$case_id" load_only 1 --synthetic-large-problem "$size" --load-only
    append_run "$case_id" fresh_verify 1 --synthetic-large-problem "$size" --repeats 1
    append_run "$case_id" shared_replay 1 --synthetic-large-problem "$size" \
        --repeats "$shared_repeats"
done

{
  printf 'case_id\tprocess_kind\trows\tmean_load_ms\tmin_load_ms\tmax_load_ms\tmean_verify_ms\tmin_verify_ms\tmax_verify_ms\tmean_process_elapsed_s\tmax_rss_kb\tlast_verdict\tnon_certified_rows\n'
  awk -F '\t' -v OFS='\t' '
  NR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
  {
    key = $col["case_id"] SUBSEP $col["process_kind"]
    n[key]++
    load[key] += $col["load_us"]
    verify[key] += $col["verify_us"]
    if (!(key in min_verify) || $col["verify_us"] < min_verify[key]) min_verify[key] = $col["verify_us"]
    if (!(key in max_verify) || $col["verify_us"] > max_verify[key]) max_verify[key] = $col["verify_us"]
    if (!(key in min_load) || $col["load_us"] < min_load[key]) min_load[key] = $col["load_us"]
    if (!(key in max_load) || $col["load_us"] > max_load[key]) max_load[key] = $col["load_us"]
    rss[key] = ($col["max_rss_kb"] > rss[key] ? $col["max_rss_kb"] : rss[key])
    elapsed[key] += $col["elapsed_s"]
    verdict[key] = $col["verdict"]
    if ($col["verdict"] != "not_run" && $col["verdict"] != "certified") non_certified[key]++
  }
  END {
    for (key in n) {
      split(key, part, SUBSEP)
      print part[1], part[2], n[key], sprintf("%.3f", load[key] / n[key] / 1000),
            sprintf("%.3f", min_load[key] / 1000), sprintf("%.3f", max_load[key] / 1000),
            sprintf("%.3f", verify[key] / n[key] / 1000), sprintf("%.3f", min_verify[key] / 1000),
            sprintf("%.3f", max_verify[key] / 1000), sprintf("%.3f", elapsed[key] / n[key]),
            rss[key], verdict[key], non_certified[key] + 0
    }
  }' "$raw" | sort -t $'\t' -k1,1 -k2,2
} > "$out/strict_measurement_summary.tsv"

{
    printf 'field\tvalue\n'
    printf 'git_head\t%s\n' "$(git rev-parse HEAD)"
    printf 'git_branch\t%s\n' "$(git branch --show-current)"
    printf 'rustc\t%s\n' "$(rustc --version)"
    printf 'cargo\t%s\n' "$(cargo --version)"
    printf 'probe_sha256\t%s\n' "$(sha256sum "$probe" | awk '{print $1}')"
    printf 'proover_sha256\t%s\n' "$(sha256sum "$root/target/release/mrs-proover" | awk '{print $1}')"
    printf 'time_tool\t%s\n' "$time_bin"
    printf 'filesystem_cache\twarm_after_unmeasured_load_only_prefetch\n'
    printf 'fresh_process_repetitions\t%s\n' "$fresh_reps"
    printf 'shared_process_repetitions\t%s\n' "$shared_repeats"
    printf 'kernel\t%s\n' "$(uname -srmo)"
    printf 'cpu_model\t%s\n' "$(lscpu | awk -F: '/Model name/ {$1=""; sub(/^ +/,""); print; exit}')"
    awk '/MemTotal:|MemAvailable:/ {printf "%s\t%s\n", tolower($1), $2}' /proc/meminfo
} > "$out/measurement_environment.tsv"

printf 'measure: wrote %s and %s\n' "$raw" "$out/strict_measurement_summary.tsv"
