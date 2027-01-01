#!/usr/bin/env bash
# One uncontended structural pass per external case and endpoint synthetic case.
# Timings from this path include diagnostic rule/formula aggregation and are not
# substitutes for the ordinary strict-kernel rows in strict_measurements.tsv.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
manifest="$out/case_manifest.tsv"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
tptp_root="${TPTP_ROOT:-$archive_root/TPTP-v10.0.0}"

cd "$root"
cargo build --release -p mrs-proover --example strict_cost_diagnostic
probe="$root/target/release/examples/strict_cost_diagnostic"
raw="$out/structural_telemetry.tsv"

printf 'case_id\tmode\trepetition\tload_us\tverify_us\tproblem_main_source_bytes\tproblem_include_source_bytes\tproof_source_bytes\tproblem_formulas\tproof_formulas\tproof_clause_literals\ttotal_step_formula_nodes\ttotal_step_clause_literals\tmax_step_formula_nodes\trule_summary\tverdict\tdetail\n' > "$raw"

append_run() {
    local case_id="$1"
    shift
    "$probe" --case "$case_id" --telemetry --repeats 1 "$@" \
        | awk -F '\t' -v OFS='\t' 'NR > 1 { if ($17 == "") $17 = "-"; print }' >> "$raw"
}

while IFS=$'\t' read -r case_id edition division problem regime recorded_strict recorded_formal; do
    [[ "$case_id" == "case_id" ]] && continue
    append_run "$case_id" \
        --proof "$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s" \
        --problem "$archive_root/problems/$edition/$(printf '%s' "$division" | tr '[:lower:]' '[:upper:]')/$problem.p" \
        --problems-root "$tptp_root"
done < "$manifest"

append_run synthetic-linear-100000 --synthetic-linear-copies 100000
append_run synthetic-large-problem-100000 --synthetic-large-problem 100000

{
    printf 'field\tvalue\n'
    printf 'git_head\t%s\n' "$(git rev-parse HEAD)"
    printf 'probe_sha256\t%s\n' "$(sha256sum "$probe" | awk '{print $1}')"
    printf 'purpose\tstructural_only_timings_include_aggregation_overhead\n'
} > "$out/structural_telemetry_environment.tsv"
