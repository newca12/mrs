#!/usr/bin/env bash
# Reproduce and cross-check the production-campaign aggregates used by this study.
# No external proof or campaign artifact is modified.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/formal-pilot-integration-20270101"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
identity_root="/mnt/data/EDLA"
latest_audit="$root/docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv"
clause_summary="$root/docs/results/clause-identity-20261230/summary.tsv"
clause_census="$root/docs/results/clause-identity-20261230/proof_identity_census.tsv"
rule_exposure="$root/docs/results/clause-identity-20261230/rule_exposure.tsv"
input_summary="$root/docs/results/input-closure-provenance-20261231/input_closure_summary.tsv"
coverage="$out/campaign_pilot_coverage.tsv"

fail() {
    printf 'campaign-evidence: %s\n' "$*" >&2
    exit 1
}

for path in "$latest_audit" "$clause_summary" "$clause_census" "$rule_exposure" "$input_summary"; do
    [[ -f "$path" ]] || fail "missing committed input: $path"
done
for edition in casc-30 casc-j12 casc-j13; do
    for path in \
        "$archive_root/campaign-$edition-20261211/run_meta.json" \
        "$archive_root/campaign-$edition-20261211/run.csv" \
        "$archive_root/campaign-$edition-20261211/certification/audit.csv" \
        "$archive_root/campaign-$edition-20261211/certification/audit-identity.json" \
        "$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec"; do
        [[ -e "$path" ]] || fail "missing external campaign input: $path"
    done
done

committed_matrix="$out/campaign_result_matrix.tsv"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/pilot-campaign-evidence.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
matrix="$tmp/campaign_result_matrix.tsv"

printf 'edition\tcampaign_root\trun_rows\temitted_proof_files\tproof_bytes\toriginal_strict_verified_good\toriginal_strict_verified_bad\toriginal_strict_unknown\tlatest_reaudit_strict_verified_good\tlatest_reaudit_strict_unknown\tlatest_formal_certified_dag_ir\tlatest_formal_unknown\tproducer_commit\tproducer_tree_dirty\tproducer_binary_sha256\thardware_workers\trun_csv_sha256\taudit_csv_sha256\n' > "$matrix"

total_runs=0
total_proofs=0
total_bytes=0
total_orig_good=0
total_orig_bad=0
total_orig_unknown=0
total_latest_good=0
total_latest_unknown=0
total_formal_certified=0
total_formal_unknown=0

for edition in casc-30 casc-j12 casc-j13; do
    campaign="$archive_root/campaign-$edition-20261211"
    audit="$campaign/certification/audit.csv"
    proofs="$campaign/certification/proofs/mrs-starexec"
    run_rows="$(( $(wc -l < "$campaign/run.csv") - 1 ))"
    proof_inventory="$(find "$proofs" -type f -name '*.s' -printf '%s\n' | awk '{n++; b += $1} END {printf "%d\t%.0f", n, b}')"
    IFS=$'\t' read -r proof_files proof_bytes <<< "$proof_inventory"
    original="$(awk -F, 'FNR > 1 && $10 != "" { count[$14]++ } END {printf "%d\t%d\t%d", count["VerifiedGood"]+0, count["VerifiedBad"]+0, count["Unknown"]+0}' "$audit")"
    IFS=$'\t' read -r orig_good orig_bad orig_unknown <<< "$original"
    latest="$(awk -F '\t' -v edition="$edition" '$1 == edition { strict[$4]++; formal[$5]++ } END {printf "%d\t%d\t%d\t%d", strict["VerifiedGood"]+0, strict["Unknown"]+0, formal["certified_dag_ir"]+0, formal["unknown"]+0}' "$latest_audit")"
    IFS=$'\t' read -r latest_good latest_unknown formal_certified formal_unknown <<< "$latest"
    producer_commit="$(jaq -r .git_commit "$campaign/run_meta.json")"
    producer_dirty="$(jaq -r .git_dirty "$campaign/run_meta.json")"
    producer_binary="$(jaq -r .binary_sha256 "$campaign/run_meta.json")"
    workers="$(jaq -r .prover_env.MRS_WORKERS "$campaign/run_meta.json")"
    run_sha="$(sha256sum "$campaign/run.csv" | awk '{print $1}')"
    audit_sha="$(sha256sum "$audit" | awk '{print $1}')"
    identity_run_sha="$(jaq -r .run_csv_sha256 "$campaign/certification/audit-identity.json")"
    [[ "$run_sha" == "$identity_run_sha" ]] || fail "$edition run.csv hash differs from audit identity"

    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$edition" "$identity_root/campaign-$edition-20261211" "$run_rows" "$proof_files" "$proof_bytes" \
        "$orig_good" "$orig_bad" "$orig_unknown" "$latest_good" "$latest_unknown" \
        "$formal_certified" "$formal_unknown" "$producer_commit" "$producer_dirty" \
        "$producer_binary" "$workers" "$run_sha" "$audit_sha" >> "$matrix"

    total_runs=$((total_runs + run_rows))
    total_proofs=$((total_proofs + proof_files))
    total_bytes=$((total_bytes + proof_bytes))
    total_orig_good=$((total_orig_good + orig_good))
    total_orig_bad=$((total_orig_bad + orig_bad))
    total_orig_unknown=$((total_orig_unknown + orig_unknown))
    total_latest_good=$((total_latest_good + latest_good))
    total_latest_unknown=$((total_latest_unknown + latest_unknown))
    total_formal_certified=$((total_formal_certified + formal_certified))
    total_formal_unknown=$((total_formal_unknown + formal_unknown))
done
printf 'aggregate\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "$identity_root/campaign-{casc-30,casc-j12,casc-j13}-20261211" \
    "$total_runs" "$total_proofs" "$total_bytes" "$total_orig_good" "$total_orig_bad" \
    "$total_orig_unknown" "$total_latest_good" "$total_latest_unknown" \
    "$total_formal_certified" "$total_formal_unknown" \
    per-edition true per-edition 8 per-edition per-edition >> "$matrix"

cmp -s "$matrix" "$committed_matrix" \
    || { diff -u "$committed_matrix" "$matrix" >&2 || true; fail 'campaign_result_matrix.tsv drift'; }

coverage_value() {
    awk -F '\t' -v metric="$1" '$2 == metric {print $3; found=1; exit} END {if (!found) exit 1}' "$coverage"
}
summary_value() {
    awk -F '\t' -v metric="$1" '$2 == metric {print $3; found=1; exit} END {if (!found) exit 1}' "$2"
}
assert_coverage() {
    local metric="$1"
    local expected="$2"
    local actual
    actual="$(coverage_value "$metric")" || fail "coverage metric missing: $metric"
    [[ "$actual" == "$expected" ]] || fail "coverage metric $metric expected $expected got $actual"
}

assert_coverage production_run_rows "$total_runs"
assert_coverage emitted_proof_files "$total_proofs"
assert_coverage proof_bytes "$total_bytes"
assert_coverage proof_formula_nodes "$(summary_value proof_formula_nodes "$clause_summary")"
assert_coverage parent_references "$(summary_value parent_refs_total "$clause_summary")"
assert_coverage maximum_proof_formula_nodes "$(summary_value max_proof_formula_nodes "$clause_summary")"
assert_coverage cnf_literal_occurrences "$(summary_value cnf_literal_occurrences "$clause_summary")"
assert_coverage maximum_cnf_term_depth "$(summary_value max_cnf_term_depth "$clause_summary")"
assert_coverage maximum_cnf_literal_width "$(summary_value max_cnf_literal_width "$clause_summary")"
assert_coverage maximum_proof_bytes "$(summary_value max_proof_bytes "$clause_summary")"
assert_coverage proofs_over_1_mib "$(summary_value proofs_over_1_mib "$clause_summary")"
assert_coverage ac_superposition_nodes "$(summary_value ac_superposition_nodes "$clause_summary")"
assert_coverage ac_resolution_nodes "$(summary_value ac_resolution_nodes "$clause_summary")"
assert_coverage ac_witness_annotations "$(summary_value ac_witness_nodes "$clause_summary")"
assert_coverage demodulation_steps "$(summary_value demodulation_steps_total "$clause_summary")"
assert_coverage ac_normalization_nodes "$(awk -F '\t' '$1 == "ac_normalization" {print $2; found=1; exit} END {if (!found) exit 1}' "$rule_exposure")"
assert_coverage latest_primary_larger_arity_or_interpreted_details "$(summary_value detail_larger_arity_or_interpreted "$input_summary")"
assert_coverage latest_primary_predicate_arity_details "$(summary_value detail_predicate_arity "$input_summary")"
assert_coverage selected_nonbinary_shapes_in_bounded_sample "$(summary_value selected_nonbinary_shapes "$input_summary")"
assert_coverage latest_formal_certified_requests "$total_formal_certified"

latest_runtime="$(awk -F '\t' '$5 == "certified_dag_ir" {count++; checked += $7; producer += $9; if ($7 > maximum) {maximum=$7}} END {printf "%d\t%d\t%d\t%d", count, checked, producer, maximum}' "$latest_audit")"
IFS=$'\t' read -r certified_requests checked_nodes producer_nodes max_checked <<< "$latest_runtime"
assert_coverage latest_formal_checked_nodes "$checked_nodes"
assert_coverage latest_max_checked_nodes_one_request "$max_checked"
[[ "$(coverage_value missing_forward_self_parent_references)" == "0" ]] || fail 'parent violation coverage changed'

ac_stats="$(awk -F '\t' 'NR == 1 {for (i=1;i<=NF;i++) c[$i]=i; next} ($(c["ac_superposition_nodes"])+$(c["ac_resolution_nodes"])+$(c["rule_ac_normalization_nodes"])) > 0 {proofs++; bytes += $(c["proof_bytes"]); if ($(c["proof_bytes"]) > maximum) maximum=$(c["proof_bytes"])} END {printf "%d\t%.0f\t%.0f", proofs, bytes, maximum}' "$clause_census")"
IFS=$'\t' read -r ac_proofs ac_bytes ac_max <<< "$ac_stats"
assert_coverage proofs_with_ac_labels "$ac_proofs"
assert_coverage ac_cohort_proof_bytes "$ac_bytes"
assert_coverage ac_cohort_max_proof_bytes "$ac_max"

wide_proofs="$(awk -F '\t' 'NR == 1 {for (i=1;i<=NF;i++) c[$i]=i; next} $(c["cnf_max_literal_width"]) > 64 {count++} END {print count+0}' "$clause_census")"
assert_coverage proofs_with_cnf_width_over_64 "$wide_proofs"

[[ "$(wc -l < "$root/docs/results/bridge-tcb-20261225/census.tsv")" -eq 390 ]] || fail 'bridge TCB census row count changed'
[[ "$(wc -l < "$root/docs/results/proof-elaboration-avatar-20261228/avatar_census.tsv")" -eq 185 ]] || fail 'AVATAR census row count changed'
[[ "$(wc -l < "$root/docs/results/clause-identity-20261230/proof_identity_census.tsv")" -eq 893 ]] || fail 'clause-identity census row count changed'
[[ "$(wc -l < "$root/docs/results/input-closure-provenance-20261231/input_closure_census.tsv")" -eq 390 ]] || fail 'input-closure census row count changed'

for table in campaign_result_matrix.tsv campaign_prior_study_reuse.tsv campaign_pilot_coverage.tsv; do
    awk -F '\t' -v file="$table" 'NR == 1 {width=NF; next} NF != width {printf "%s:%d expected %d fields, got %d\n", file, NR, width, NF > "/dev/stderr"; exit 1}' "$out/$table" || fail "malformed TSV: $table"
done

printf 'campaign-evidence: %d run rows, %d emitted proofs, %d proof bytes; prior-study cohorts and pilot metrics are current\n' "$total_runs" "$total_proofs" "$total_bytes"
