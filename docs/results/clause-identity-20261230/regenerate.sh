#!/usr/bin/env bash
# Regenerate the clause-identity and hygiene static census artifacts.
#
# The row-wise census parses the archived Dec-11 proof texts named by the
# recorded 892-row audit TSV and reads edition-staged problem sizes. It is a
# static producer-surface measurement, not proof certification and not a rerun
# of the Verus bridge. Derived TSVs are computed with awk from the census; no
# Python is used. External proof/problem trees are not vendored.

set -euo pipefail
export LC_ALL=C

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$here/../../.." && pwd)"
cd "$repo_root"

audit="${AUDIT_TSV:-docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv}"
campaign_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
problems_root="${EDITION_PROBLEMS_ROOT:-/mnt/data/EDLA/problems}"
verus_bin="${VERUS:-/home/fr22192/.local/opt/mrs-verus/0.2026.12.06.d8ac11a/verus}"
out_dir="$here"

for path in "$audit" \
  "$campaign_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec" \
  "$campaign_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec" \
  "$campaign_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec" \
  "$problems_root/casc-30" "$problems_root/casc-j12" "$problems_root/casc-j13"; do
  if [[ ! -e "$path" ]]; then
    echo "regenerate: missing input: $path" >&2
    exit 1
  fi
done

build_started="$(date +%s%3N)"
cargo build --release -p mrs-proover --example clause_identity_census
build_elapsed_ms="$(( $(date +%s%3N) - build_started ))"

census_started="$(date +%s%3N)"
target/release/examples/clause_identity_census \
  --audit "$audit" --out "$out_dir" \
  --casc30-proofs "$campaign_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec" \
  --casc30-problems "$problems_root/casc-30" \
  --casc-j12-proofs "$campaign_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec" \
  --casc-j12-problems "$problems_root/casc-j12" \
  --casc-j13-proofs "$campaign_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec" \
  --casc-j13-problems "$problems_root/casc-j13"
census_elapsed_ms="$(( $(date +%s%3N) - census_started ))"

census="$out_dir/proof_identity_census.tsv"

# Rule exposure table: node total and number of proofs with at least one node.
awk -F '\t' -v OFS='\t' '
FNR == 1 {
  for (i = 1; i <= NF; i++) {
    col[$i] = i
    if ($i ~ /^rule_.*_nodes$/) order[++n] = $i
  }
  print "rule", "proof_nodes", "proofs"
  next
}
{
  for (j = 1; j <= n; j++) {
    f = order[j]
    v = $(col[f])
    total[f] += v
    if (v > 0) proofs[f]++
  }
}
END {
  for (j = 1; j <= n; j++) {
    f = order[j]
    name = f
    sub(/^rule_/, "", name)
    sub(/_nodes$/, "", name)
    print name, total[f] + 0, proofs[f] + 0
  }
}' "$census" > "$out_dir/rule_exposure.tsv"

# Audit-class exposure of the identity surfaces.
awk -F '\t' -v OFS='\t' '
FNR == 1 {
  for (i = 1; i <= NF; i++) col[$i] = i
  print "audit_class", "proofs", "formula_nodes", "inference_nodes", \
    "duplicate_literal_proofs", "complementary_literal_proofs", \
    "variable_share_proofs", "parent_pair_share_proofs", \
    "duplicate_parent_proofs", "avatar_proofs", \
    "ac_witness_missing_proofs", "demodulation_proofs", \
    "instantiation_proofs", "condensation_proofs", \
    "subsumption_resolution_proofs"
  next
}
{
  g = $(col["audit_class"])
  proofs[g]++
  formulas[g] += $(col["proof_formula_nodes"])
  inferences[g] += $(col["proof_inference_nodes"])
  if ($(col["cnf_clauses_with_duplicate_literals"]) > 0) dup[g]++
  if ($(col["cnf_clauses_with_complementary_literals"]) > 0) comp[g]++
  if ($(col["cnf_nodes_sharing_var_with_parent"]) > 0) vs[g]++
  if ($(col["cnf_parent_pair_nodes_sharing_var"]) > 0) ps[g]++
  if ($(col["nodes_with_duplicate_parent_refs"]) > 0) dp[g]++
  if ($(col["avatar_split_nodes"]) > 0 || $(col["avatar_component_nodes"]) > 0 || \
      $(col["avatar_branch_nodes"]) > 0 || $(col["avatar_sat_nodes"]) > 0) av[g]++
  if ($(col["ac_witness_missing_required"]) > 0) ac[g]++
  if ($(col["demodulation_nodes"]) > 0) dm[g]++
  if ($(col["rule_instantiation_nodes"]) > 0) ins[g]++
  if ($(col["rule_condensation_nodes"]) > 0) con[g]++
  if ($(col["rule_subsumption_resolution_nodes"]) > 0) sr[g]++
}
END {
  split("strict_verified_certified_dag_ir strict_verified_formal_unknown strict_unknown_formal_unknown", order, " ")
  for (i = 1; i <= 3; i++) {
    g = order[i]
    print g, proofs[g] + 0, formulas[g] + 0, inferences[g] + 0, \
      dup[g] + 0, comp[g] + 0, vs[g] + 0, ps[g] + 0, dp[g] + 0, \
      av[g] + 0, ac[g] + 0, dm[g] + 0, ins[g] + 0, con[g] + 0, sr[g] + 0
  }
}' "$census" > "$out_dir/audit_class_exposure.tsv"

# Aggregate summary derived only from the validated census rows.
awk -F '\t' -v OFS='\t' '
function row(scope, metric, value, unit) {
  printf "%s\t%s\t%s\t%s\n", scope, metric, value, unit
}
FNR == 1 {
  for (i = 1; i <= NF; i++) {
    col[$i] = i
    hdr[i] = $i
  }
  next
}
{
  rows++
  strict[$(col["strict_verdict"])]++
  formal[$(col["formal_status"])]++
  cls[$(col["audit_class"])]++
  edition[$(col["edition"])]++
  division[$(col["division"])]++
  proof_bytes += $(col["proof_bytes"])
  problem_bytes += $(col["problem_bytes"])
  if ($(col["proof_bytes"]) > max_proof_bytes) {
    max_proof_bytes = $(col["proof_bytes"])
    max_proof_bytes_problem = $(col["edition"]) " " $(col["division"]) " " $(col["problem"])
  }
  if ($(col["proof_formula_nodes"]) > max_proof_formulas) {
    max_proof_formulas = $(col["proof_formula_nodes"])
    max_proof_formulas_problem = $(col["edition"]) " " $(col["division"]) " " $(col["problem"])
  }
  if ($(col["cnf_max_literal_width"]) > max_width) {
    max_width = $(col["cnf_max_literal_width"])
    max_width_problem = $(col["edition"]) " " $(col["division"]) " " $(col["problem"])
  }
  if ($(col["cnf_max_distinct_vars_per_clause"]) > max_distinct_vars)
    max_distinct_vars = $(col["cnf_max_distinct_vars_per_clause"])
  if ($(col["cnf_max_term_depth"]) > max_term_depth)
    max_term_depth = $(col["cnf_max_term_depth"])
  if ($(col["cnf_max_variable_index"]) > max_var_index)
    max_var_index = $(col["cnf_max_variable_index"])

  for (i = 10; i <= 150; i++) {
    name = hdr[i]
    if (name ~ /^(proof_|parent_refs_|nodes_with_|duplicate_parent_|cnf_|demodulation_|ac_|superposition_with_|avatar_|rule_|identity_sensitive_nodes$)/)
      total[name] += $(i)
  }

  if ($(col["proof_node_count_matches_audit"]) == 1) matched++
  if ($(col["cnf_clauses_with_duplicate_literals"]) > 0) dup_proofs++
  if ($(col["cnf_clauses_with_complementary_literals"]) > 0) comp_proofs++
  if ($(col["cnf_nodes_sharing_var_with_parent"]) > 0) vs_proofs++
  if ($(col["cnf_parent_pair_nodes_sharing_var"]) > 0) ps_proofs++
  if ($(col["nodes_with_duplicate_parent_refs"]) > 0) dp_proofs++
  if ($(col["avatar_split_nodes"]) > 0 || $(col["avatar_component_nodes"]) > 0 || \
      $(col["avatar_branch_nodes"]) > 0 || $(col["avatar_sat_nodes"]) > 0) avatar_proofs++
  if ($(col["avatar_split_nodes"]) > 0) split_proofs++
  if ($(col["avatar_sat_metadata_missing"]) > 0) sat_missing_proofs++
  if ($(col["ac_witness_missing_required"]) > 0) ac_missing_proofs++
  if ($(col["demodulation_nodes"]) > 0) demod_proofs++
  if ($(col["rule_instantiation_nodes"]) > 0) instantiation_proofs++
  if ($(col["rule_condensation_nodes"]) > 0) condensation_proofs++
  if ($(col["rule_subsumption_resolution_nodes"]) > 0) sr_proofs++
  if ($(col["proof_introduced_definition_nodes"]) > 0) introduced_proofs++
  if ($(col["cnf_marker_literal_occurrences"]) > 0) marker_proofs++
  if ($(col["proof_bytes"]) > 1048576) big_proofs++
}
END {
  row("recorded_audit", "rows", rows, "proofs")
  row("recorded_audit", "strict_verified_good", strict["VerifiedGood"] + 0, "proofs")
  row("recorded_audit", "strict_unknown", strict["Unknown"] + 0, "proofs")
  row("recorded_audit", "formal_certified_dag_ir", formal["certified_dag_ir"] + 0, "proofs")
  row("recorded_audit", "formal_unknown", formal["unknown"] + 0, "proofs")
  row("recorded_audit", "edition_casc_30", edition["casc-30"] + 0, "proofs")
  row("recorded_audit", "edition_casc_j12", edition["casc-j12"] + 0, "proofs")
  row("recorded_audit", "edition_casc_j13", edition["casc-j13"] + 0, "proofs")
  row("recorded_audit", "division_epu", division["epu"] + 0, "proofs")
  row("recorded_audit", "division_feq", division["feq"] + 0, "proofs")
  row("recorded_audit", "division_fne", division["fne"] + 0, "proofs")
  row("recorded_audit", "division_icu", division["icu"] + 0, "proofs")
  row("recorded_audit", "division_ueq", division["ueq"] + 0, "proofs")
  row("audit_class", "strict_verified_certified_dag_ir", cls["strict_verified_certified_dag_ir"] + 0, "proofs")
  row("audit_class", "strict_verified_formal_unknown", cls["strict_verified_formal_unknown"] + 0, "proofs")
  row("audit_class", "strict_unknown_formal_unknown", cls["strict_unknown_formal_unknown"] + 0, "proofs")
  row("source_identity", "proof_bytes_total", proof_bytes, "bytes")
  row("source_identity", "problem_bytes_total", problem_bytes, "bytes")
  row("source_identity", "proof_node_count_matches_audit", matched + 0, "proofs")
  row("source_identity", "proofs_over_1_mib", big_proofs + 0, "proofs")
  row("source_corpus", "proof_formula_nodes", total["proof_formula_nodes"] + 0, "nodes")
  row("source_corpus", "proof_cnf_formulas", total["proof_cnf_formulas"] + 0, "nodes")
  row("source_corpus", "proof_fof_formulas", total["proof_fof_formulas"] + 0, "nodes")
  row("source_corpus", "proof_other_formulas", total["proof_other_formulas"] + 0, "nodes")
  row("source_corpus", "proof_inference_nodes", total["proof_inference_nodes"] + 0, "nodes")
  row("source_corpus", "proof_file_leaf_nodes", total["proof_file_leaf_nodes"] + 0, "nodes")
  row("source_corpus", "proof_introduced_definition_nodes", total["proof_introduced_definition_nodes"] + 0, "nodes")
  row("source_corpus", "proof_unclassified_source_nodes", total["proof_unclassified_source_nodes"] + 0, "nodes")
  row("source_corpus", "duplicate_proof_node_names", total["duplicate_proof_node_names"] + 0, "names")
  row("source_corpus", "identity_sensitive_nodes", total["identity_sensitive_nodes"] + 0, "nodes")
  row("source_corpus", "rule_other_nodes", total["rule_other_nodes"] + 0, "nodes")
  row("parent_hygiene", "parent_refs_total", total["parent_refs_total"] + 0, "references")
  row("parent_hygiene", "parent_refs_duplicate_within_node", total["parent_refs_duplicate_within_node"] + 0, "references")
  row("parent_hygiene", "nodes_with_duplicate_parent_refs", total["nodes_with_duplicate_parent_refs"] + 0, "nodes")
  row("parent_hygiene", "duplicate_parent_first_two_same_nodes", total["duplicate_parent_first_two_same_nodes"] + 0, "nodes")
  row("parent_hygiene", "duplicate_parent_superposition_nodes", total["duplicate_parent_superposition_nodes"] + 0, "nodes")
  row("parent_hygiene", "duplicate_parent_ac_superposition_nodes", total["duplicate_parent_ac_superposition_nodes"] + 0, "nodes")
  row("parent_hygiene", "duplicate_parent_resolution_nodes", total["duplicate_parent_resolution_nodes"] + 0, "nodes")
  row("parent_hygiene", "parent_refs_missing", total["parent_refs_missing"] + 0, "references")
  row("parent_hygiene", "parent_refs_forward", total["parent_refs_forward"] + 0, "references")
  row("parent_hygiene", "parent_refs_self", total["parent_refs_self"] + 0, "references")
  row("parent_hygiene", "inference_nodes_zero_parents", total["inference_nodes_zero_parents"] + 0, "nodes")
  row("parent_hygiene", "proofs_with_duplicate_parent_refs", dp_proofs + 0, "proofs")
  row("clause_surface", "cnf_clauses", total["cnf_clauses"] + 0, "clauses")
  row("clause_surface", "cnf_literal_occurrences", total["cnf_literal_occurrences"] + 0, "literal_occurrences")
  row("clause_surface", "cnf_variable_occurrences", total["cnf_variable_occurrences"] + 0, "variable_occurrences")
  row("clause_surface", "cnf_noncanonical_variable_occurrences", total["cnf_noncanonical_variable_occurrences"] + 0, "variable_occurrences")
  row("clause_surface", "cnf_clauses_with_variables", total["cnf_clauses_with_variables"] + 0, "clauses")
  row("clause_surface", "cnf_clauses_with_duplicate_literals", total["cnf_clauses_with_duplicate_literals"] + 0, "clauses")
  row("clause_surface", "cnf_duplicate_literal_occurrences", total["cnf_duplicate_literal_occurrences"] + 0, "occurrence_pairs")
  row("clause_surface", "cnf_clauses_with_complementary_literals", total["cnf_clauses_with_complementary_literals"] + 0, "clauses")
  row("clause_surface", "cnf_complementary_literal_pairs", total["cnf_complementary_literal_pairs"] + 0, "literal_pairs")
  row("clause_surface", "proofs_with_duplicate_literals", dup_proofs + 0, "proofs")
  row("clause_surface", "proofs_with_complementary_literals", comp_proofs + 0, "proofs")
  row("clause_surface", "proofs_with_shared_parent_variable_spelling", vs_proofs + 0, "proofs")
  row("clause_surface", "proofs_with_two_parent_shared_variable_spelling", ps_proofs + 0, "proofs")
  row("clause_surface", "cnf_nodes_with_cnf_parent", total["cnf_nodes_with_cnf_parent"] + 0, "nodes")
  row("clause_surface", "cnf_nodes_sharing_var_with_parent", total["cnf_nodes_sharing_var_with_parent"] + 0, "nodes")
  row("clause_surface", "cnf_shared_var_names_with_parent", total["cnf_shared_var_names_with_parent"] + 0, "name_matches")
  row("clause_surface", "cnf_nodes_with_two_cnf_parents", total["cnf_nodes_with_two_cnf_parents"] + 0, "nodes")
  row("clause_surface", "cnf_parent_pair_nodes_sharing_var", total["cnf_parent_pair_nodes_sharing_var"] + 0, "nodes")
  row("clause_surface", "cnf_parent_pair_shared_var_names", total["cnf_parent_pair_shared_var_names"] + 0, "name_matches")
  row("clause_surface", "cnf_marker_literal_occurrences", total["cnf_marker_literal_occurrences"] + 0, "literal_occurrences")
  row("clause_surface", "cnf_positive_marker_occurrences", total["cnf_positive_marker_occurrences"] + 0, "literal_occurrences")
  row("clause_surface", "cnf_negative_marker_occurrences", total["cnf_negative_marker_occurrences"] + 0, "literal_occurrences")
  row("clause_surface", "cnf_bad_avatar_marker_names", total["cnf_bad_avatar_marker_names"] + 0, "names")
  row("clause_surface", "proofs_with_marker_literals", marker_proofs + 0, "proofs")
  row("extremum", "max_proof_bytes", max_proof_bytes + 0, "bytes")
  row("extremum", "max_proof_formula_nodes", max_proof_formulas + 0, "nodes")
  row("extremum", "max_cnf_literal_width", max_width + 0, "literals")
  row("extremum", "max_cnf_distinct_vars_per_clause", max_distinct_vars + 0, "variables")
  row("extremum", "max_cnf_term_depth", max_term_depth + 0, "depth")
  row("extremum", "max_cnf_variable_index", max_var_index + 0, "index")
  row("extremum", "max_proof_bytes_problem", max_proof_bytes_problem, "key")
  row("extremum", "max_proof_formula_nodes_problem", max_proof_formulas_problem, "key")
  row("extremum", "max_cnf_literal_width_problem", max_width_problem, "key")
  row("demodulation", "demodulation_nodes", total["demodulation_nodes"] + 0, "nodes")
  row("demodulation", "demodulation_annotated_nodes", total["demodulation_annotated_nodes"] + 0, "nodes")
  row("demodulation", "demodulation_missing_annotation_nodes", total["demodulation_missing_annotation_nodes"] + 0, "nodes")
  row("demodulation", "demodulation_steps_total", total["demodulation_steps_total"] + 0, "steps")
  row("demodulation", "demodulation_rule_parent_zero", total["demodulation_rule_parent_zero"] + 0, "steps")
  row("demodulation", "demodulation_rule_parent_out_of_range", total["demodulation_rule_parent_out_of_range"] + 0, "steps")
  row("demodulation", "demodulation_literal_out_of_range", total["demodulation_literal_out_of_range"] + 0, "steps")
  row("demodulation", "demodulation_empty_term_path", total["demodulation_empty_term_path"] + 0, "steps")
  row("demodulation", "demodulation_term_path_top_slot_invalid", total["demodulation_term_path_top_slot_invalid"] + 0, "steps")
  row("demodulation", "proofs_with_demodulation", demod_proofs + 0, "proofs")
  row("ac_reasoning", "ac_superposition_nodes", total["ac_superposition_nodes"] + 0, "nodes")
  row("ac_reasoning", "ac_resolution_nodes", total["ac_resolution_nodes"] + 0, "nodes")
  row("ac_reasoning", "ac_witness_nodes", total["ac_witness_nodes"] + 0, "nodes")
  row("ac_reasoning", "ac_witness_missing_required", total["ac_witness_missing_required"] + 0, "nodes")
  row("ac_reasoning", "proofs_missing_required_ac_witness", ac_missing_proofs + 0, "proofs")
  row("avatar", "proofs_with_avatar_nodes", avatar_proofs + 0, "proofs")
  row("avatar", "proofs_with_avatar_split_nodes", split_proofs + 0, "proofs")
  row("avatar", "avatar_split_nodes", total["avatar_split_nodes"] + 0, "nodes")
  row("avatar", "avatar_component_nodes", total["avatar_component_nodes"] + 0, "nodes")
  row("avatar", "avatar_branch_nodes", total["avatar_branch_nodes"] + 0, "nodes")
  row("avatar", "avatar_sat_nodes", total["avatar_sat_nodes"] + 0, "nodes")
  row("avatar", "avatar_split_metadata_missing", total["avatar_split_metadata_missing"] + 0, "nodes")
  row("avatar", "avatar_component_metadata_missing", total["avatar_component_metadata_missing"] + 0, "nodes")
  row("avatar", "avatar_branch_metadata_missing", total["avatar_branch_metadata_missing"] + 0, "nodes")
  row("avatar", "avatar_sat_metadata_missing", total["avatar_sat_metadata_missing"] + 0, "nodes")
  row("avatar", "proofs_with_missing_sat_metadata", sat_missing_proofs + 0, "proofs")
  row("avatar", "avatar_split_components_total", total["avatar_split_components_total"] + 0, "components")
  row("avatar", "avatar_split_inherited_total", total["avatar_split_inherited_total"] + 0, "marker_entries")
  row("avatar", "avatar_split_literal_indices_total", total["avatar_split_literal_indices_total"] + 0, "literal_indices")
  row("avatar", "avatar_split_empty_component_indices", total["avatar_split_empty_component_indices"] + 0, "components")
  row("avatar", "avatar_split_literal_index_out_of_range", total["avatar_split_literal_index_out_of_range"] + 0, "indices")
  row("avatar", "avatar_split_literal_index_unknown", total["avatar_split_literal_index_unknown"] + 0, "indices")
  row("avatar", "avatar_split_literal_coverage_gaps", total["avatar_split_literal_coverage_gaps"] + 0, "literals")
  row("avatar", "avatar_split_duplicate_literal_assignments", total["avatar_split_duplicate_literal_assignments"] + 0, "indices")
  row("avatar", "avatar_split_branch_index_bad", total["avatar_split_branch_index_bad"] + 0, "branches")
  row("avatar", "avatar_split_duplicate_component_markers", total["avatar_split_duplicate_component_markers"] + 0, "markers")
  row("avatar", "avatar_split_bad_marker_names", total["avatar_split_bad_marker_names"] + 0, "markers")
  row("avatar", "avatar_split_parent_context_mismatch", total["avatar_split_parent_context_mismatch"] + 0, "nodes")
  row("avatar", "avatar_split_split_context_mismatch", total["avatar_split_split_context_mismatch"] + 0, "nodes")
  row("avatar", "avatar_split_positive_marker_mismatch", total["avatar_split_positive_marker_mismatch"] + 0, "nodes")
  row("avatar", "avatar_split_parent_ordinary_too_small", total["avatar_split_parent_ordinary_too_small"] + 0, "nodes")
  row("avatar", "avatar_split_branch_inherited_overlap", total["avatar_split_branch_inherited_overlap"] + 0, "nodes")
  row("avatar", "avatar_split_shared_variable_names", total["avatar_split_shared_variable_names"] + 0, "name_matches")
  row("avatar", "avatar_component_bad_marker_names", total["avatar_component_bad_marker_names"] + 0, "markers")
  row("avatar", "avatar_component_split_parent_mismatch", total["avatar_component_split_parent_mismatch"] + 0, "nodes")
  row("avatar", "avatar_component_branch_index_bad", total["avatar_component_branch_index_bad"] + 0, "nodes")
  row("avatar", "avatar_component_marker_mismatch", total["avatar_component_marker_mismatch"] + 0, "nodes")
  row("avatar", "avatar_component_context_mismatch", total["avatar_component_context_mismatch"] + 0, "nodes")
  row("avatar", "avatar_component_positive_marker_literals", total["avatar_component_positive_marker_literals"] + 0, "literals")
  row("avatar", "avatar_component_unresolved_split", total["avatar_component_unresolved_split"] + 0, "nodes")
  row("avatar", "avatar_branch_context_total", total["avatar_branch_context_total"] + 0, "marker_entries")
  row("avatar", "avatar_branch_context_duplicate_markers", total["avatar_branch_context_duplicate_markers"] + 0, "entries")
  row("avatar", "avatar_branch_bad_marker_names", total["avatar_branch_bad_marker_names"] + 0, "markers")
  row("avatar", "avatar_branch_clause_mismatch", total["avatar_branch_clause_mismatch"] + 0, "nodes")
  row("avatar", "avatar_sat_split_refs_total", total["avatar_sat_split_refs_total"] + 0, "references")
  row("avatar", "avatar_sat_branch_refs_total", total["avatar_sat_branch_refs_total"] + 0, "references")
  row("avatar", "avatar_sat_missing_refs", total["avatar_sat_missing_refs"] + 0, "references")
  row("avatar", "avatar_markers_distinct_sum", total["avatar_markers_distinct"] + 0, "marker_names")
  row("rule_exposure", "proofs_with_instantiation", instantiation_proofs + 0, "proofs")
  row("rule_exposure", "proofs_with_condensation", condensation_proofs + 0, "proofs")
  row("rule_exposure", "proofs_with_subsumption_resolution", sr_proofs + 0, "proofs")
  row("rule_exposure", "proofs_with_introduced_definition", introduced_proofs + 0, "proofs")
}' "$census" > "$out_dir/summary.tsv"

# Validate the recorded audit identity, census identities, expected counts and
# static anomaly-free surfaces. Any drift fails the regeneration.
awk -F '\t' '
FILENAME == ARGV[1] {
  audit_rows++
  strict[$4]++
  formal[$5]++
  key = $1 SUBSEP $2 SUBSEP $3
  audit[key] = $0
  next
}
FNR == 1 {
  for (i = 1; i <= NF; i++) {
    col[$i] = i
    hdr[i] = $i
  }
  next
}
{
  census_rows++
  key = $(col["edition"]) SUBSEP $(col["division"]) SUBSEP $(col["problem"])
  if (!(key in audit)) {
    print "regenerate: census key absent from reference audit: " key > "/dev/stderr"
    bad = 1
    next
  }
  split(audit[key], fields, FS)
  if ($(col["strict_verdict"]) != fields[4] ||
      $(col["formal_status"]) != fields[5] ||
      $(col["audit_detail"]) != fields[6] ||
      $(col["proof_bytes"]) != fields[10]) {
    print "regenerate: census metadata/proof-byte mismatch for " key > "/dev/stderr"
    bad = 1
  }
  matched++
  cls[$(col["audit_class"])]++

  if ($(col["proof_node_count_matches_audit"]) != 1) bad = 1
  if ($(col["proof_formula_nodes"]) != \
      $(col["proof_cnf_formulas"]) + $(col["proof_fof_formulas"]) + $(col["proof_other_formulas"]))
    bad = 1
  if ($(col["proof_formula_nodes"]) != \
      $(col["proof_inference_nodes"]) + $(col["proof_file_leaf_nodes"]) + \
      $(col["proof_introduced_definition_nodes"]) + $(col["proof_unclassified_source_nodes"]))
    bad = 1
  if ($(col["cnf_positive_marker_occurrences"]) != $(col["avatar_split_components_total"]))
    bad = 1

  for (i = 10; i <= 150; i++) {
    name = hdr[i]
    if (name ~ /^(proof_|parent_refs_|nodes_with_|duplicate_parent_|cnf_|demodulation_|ac_|superposition_with_|avatar_|rule_|identity_sensitive_nodes$)/)
      total[name] += $(i)
  }

  if ($(col["cnf_clauses_with_duplicate_literals"]) > 0) dup_proofs++
  if ($(col["cnf_clauses_with_complementary_literals"]) > 0) comp_proofs++
  if ($(col["cnf_nodes_sharing_var_with_parent"]) > 0) vs_proofs++
  if ($(col["cnf_parent_pair_nodes_sharing_var"]) > 0) ps_proofs++
  if ($(col["nodes_with_duplicate_parent_refs"]) > 0) dp_proofs++
  if ($(col["avatar_split_nodes"]) > 0 || $(col["avatar_component_nodes"]) > 0 ||
      $(col["avatar_branch_nodes"]) > 0 || $(col["avatar_sat_nodes"]) > 0) avatar_proofs++
  if ($(col["avatar_split_nodes"]) > 0) split_proofs++
  if ($(col["avatar_sat_metadata_missing"]) > 0) sat_missing_proofs++
  if ($(col["ac_witness_missing_required"]) > 0) ac_missing_proofs++
  if ($(col["demodulation_nodes"]) > 0) demod_proofs++
  if ($(col["rule_instantiation_nodes"]) > 0) instantiation_proofs++
  if ($(col["rule_condensation_nodes"]) > 0) condensation_proofs++
  if ($(col["rule_subsumption_resolution_nodes"]) > 0) sr_proofs++
  if ($(col["proof_introduced_definition_nodes"]) > 0) introduced_proofs++
}
END {
  if (audit_rows != 892 || strict["VerifiedGood"] != 887 || strict["Unknown"] != 5 ||
      formal["certified_dag_ir"] != 426 || formal["rejected_ir"] != 0 ||
      formal["unknown"] != 466 || census_rows != 892 || matched != 892 ||
      cls["strict_verified_certified_dag_ir"] != 426 ||
      cls["strict_verified_formal_unknown"] != 461 ||
      cls["strict_unknown_formal_unknown"] != 5) {
    print "regenerate: recorded audit or census class identity changed" > "/dev/stderr"
    bad = 1
  }
  if (total["proof_formula_nodes"] != 2545471 ||
      total["proof_inference_nodes"] != 2477146 ||
      total["proof_file_leaf_nodes"] != 63400 ||
      total["proof_introduced_definition_nodes"] != 4925 ||
      total["proof_unclassified_source_nodes"] != 0 ||
      total["duplicate_proof_node_names"] != 0 ||
      total["identity_sensitive_nodes"] != 2477146 ||
      total["rule_other_nodes"] != 0 ||
      total["parent_refs_total"] != 4877447 ||
      total["parent_refs_duplicate_within_node"] != 1125 ||
      total["nodes_with_duplicate_parent_refs"] != 1125 ||
      total["duplicate_parent_first_two_same_nodes"] != 1125 ||
      total["duplicate_parent_other_nodes"] != 0 ||
      total["duplicate_parent_resolution_nodes"] != 0 ||
      total["duplicate_parent_superposition_nodes"] != 787 ||
      total["duplicate_parent_ac_superposition_nodes"] != 338 ||
      total["duplicate_parent_other_rule_nodes"] != 0 ||
      total["parent_refs_missing"] != 0 || total["parent_refs_forward"] != 0 ||
      total["parent_refs_self"] != 0 || total["inference_nodes_zero_parents"] != 0) {
    print "regenerate: source or parent-reference totals changed" > "/dev/stderr"
    bad = 1
  }
  if (total["cnf_literal_occurrences"] != 10164247 ||
      total["cnf_variable_occurrences"] != 3810517 ||
      total["cnf_noncanonical_variable_occurrences"] != 0 ||
      total["cnf_clauses_with_duplicate_literals"] != 27182 ||
      total["cnf_duplicate_literal_occurrences"] != 1156184 ||
      total["cnf_clauses_with_complementary_literals"] != 3200 ||
      total["cnf_nodes_with_cnf_parent"] != 2289998 ||
      total["cnf_nodes_sharing_var_with_parent"] != 447128 ||
      total["cnf_nodes_with_two_cnf_parents"] != 1153392 ||
      total["cnf_parent_pair_nodes_sharing_var"] != 147090 ||
      total["cnf_marker_literal_occurrences"] != 5842373 ||
      total["cnf_positive_marker_occurrences"] != 2374048 ||
      total["cnf_negative_marker_occurrences"] != 3468325 ||
      total["cnf_bad_avatar_marker_names"] != 0 ||
      dup_proofs != 112 || comp_proofs != 78 || vs_proofs != 800 ||
      ps_proofs != 734 || dp_proofs != 260) {
    print "regenerate: clause identity surface totals changed" > "/dev/stderr"
    bad = 1
  }
  if (total["demodulation_nodes"] != 39062 ||
      total["demodulation_annotated_nodes"] != 39062 ||
      total["demodulation_missing_annotation_nodes"] != 0 ||
      total["demodulation_steps_total"] != 63106 ||
      total["demodulation_rule_parent_zero"] != 0 ||
      total["demodulation_rule_parent_out_of_range"] != 0 ||
      total["demodulation_literal_out_of_range"] != 0 ||
      total["demodulation_empty_term_path"] != 0 ||
      total["demodulation_term_path_top_slot_invalid"] != 0 ||
      demod_proofs != 647) {
    print "regenerate: demodulation static totals changed" > "/dev/stderr"
    bad = 1
  }
  if (total["ac_superposition_nodes"] != 54645 ||
      total["ac_resolution_nodes"] != 3 ||
      total["ac_witness_nodes"] != 0 ||
      total["ac_witness_missing_required"] != 54648 ||
      ac_missing_proofs != 199) {
    print "regenerate: AC witness static totals changed" > "/dev/stderr"
    bad = 1
  }
  if (avatar_proofs != 184 || split_proofs != 182 ||
      sat_missing_proofs != 2 ||
      total["avatar_split_nodes"] != 923591 ||
      total["avatar_component_nodes"] != 85902 ||
      total["avatar_branch_nodes"] != 70644 ||
      total["avatar_sat_nodes"] != 184 ||
      total["avatar_split_metadata_missing"] != 0 ||
      total["avatar_component_metadata_missing"] != 0 ||
      total["avatar_branch_metadata_missing"] != 0 ||
      total["avatar_sat_metadata_missing"] != 2 ||
      total["avatar_split_components_total"] != 2374048 ||
      total["avatar_split_inherited_total"] != 1395036 ||
      total["avatar_split_literal_indices_total"] != 3439632 ||
      total["avatar_split_empty_component_indices"] != 0 ||
      total["avatar_split_literal_index_out_of_range"] != 0 ||
      total["avatar_split_literal_index_unknown"] != 0 ||
      total["avatar_split_literal_coverage_gaps"] != 0 ||
      total["avatar_split_duplicate_literal_assignments"] != 0 ||
      total["avatar_split_branch_index_bad"] != 0 ||
      total["avatar_split_duplicate_component_markers"] != 0 ||
      total["avatar_split_bad_marker_names"] != 0 ||
      total["avatar_split_parent_context_mismatch"] != 0 ||
      total["avatar_split_split_context_mismatch"] != 0 ||
      total["avatar_split_positive_marker_mismatch"] != 0 ||
      total["avatar_split_parent_ordinary_too_small"] != 0 ||
      total["avatar_split_branch_inherited_overlap"] != 0 ||
      total["avatar_split_shared_variable_names"] != 0 ||
      total["avatar_component_bad_marker_names"] != 0 ||
      total["avatar_component_split_parent_mismatch"] != 0 ||
      total["avatar_component_branch_index_bad"] != 0 ||
      total["avatar_component_marker_mismatch"] != 0 ||
      total["avatar_component_context_mismatch"] != 0 ||
      total["avatar_component_positive_marker_literals"] != 0 ||
      total["avatar_component_unresolved_split"] != 0 ||
      total["avatar_branch_context_total"] != 220466 ||
      total["avatar_branch_context_duplicate_markers"] != 0 ||
      total["avatar_branch_bad_marker_names"] != 0 ||
      total["avatar_branch_clause_mismatch"] != 0 ||
      total["avatar_sat_split_refs_total"] != 923591 ||
      total["avatar_sat_branch_refs_total"] != 70644 ||
      total["avatar_sat_missing_refs"] != 0) {
    print "regenerate: AVATAR static structure totals changed" > "/dev/stderr"
    bad = 1
  }
  if (instantiation_proofs != 2 || condensation_proofs != 89 ||
      sr_proofs != 727 || introduced_proofs != 585) {
    print "regenerate: rule proof-exposure totals changed" > "/dev/stderr"
    bad = 1
  }
  if (bad) exit 1
}' "$audit" "$census"

# Validate the derived rule-exposure table and summary identity.
awk -F '\t' '
FNR == 1 { next }
{
  rows++
  if (seen[$1]++) bad = 1
  total += $2
}
END {
  if (rows == 0 || bad || total != 2477146) {
    print "regenerate: rule_exposure.tsv validation failed" > "/dev/stderr"
    exit 1
  }
}' "$out_dir/rule_exposure.tsv"

awk -F '\t' '
$1 == "recorded_audit" && $2 == "rows" && $3 == 892 { ok++ }
$1 == "recorded_audit" && $2 == "strict_verified_good" && $3 == 887 { ok++ }
$1 == "recorded_audit" && $2 == "strict_unknown" && $3 == 5 { ok++ }
$1 == "recorded_audit" && $2 == "formal_certified_dag_ir" && $3 == 426 { ok++ }
$1 == "source_corpus" && $2 == "proof_formula_nodes" && $3 == 2545471 { ok++ }
$1 == "source_corpus" && $2 == "proof_inference_nodes" && $3 == 2477146 { ok++ }
$1 == "source_corpus" && $2 == "proof_introduced_definition_nodes" && $3 == 4925 { ok++ }
$1 == "parent_hygiene" && $2 == "nodes_with_duplicate_parent_refs" && $3 == 1125 { ok++ }
$1 == "clause_surface" && $2 == "cnf_literal_occurrences" && $3 == 10164247 { ok++ }
$1 == "avatar" && $2 == "avatar_split_nodes" && $3 == 923591 { ok++ }
$1 == "avatar" && $2 == "avatar_component_nodes" && $3 == 85902 { ok++ }
$1 == "avatar" && $2 == "avatar_branch_nodes" && $3 == 70644 { ok++ }
$1 == "avatar" && $2 == "avatar_sat_nodes" && $3 == 184 { ok++ }
$1 == "avatar" && $2 == "avatar_sat_metadata_missing" && $3 == 2 { ok++ }
$1 == "ac_reasoning" && $2 == "ac_witness_missing_required" && $3 == 54648 { ok++ }
$1 == "extremum" && $2 == "max_proof_bytes" && $3 == 29518335 { ok++ }
$1 == "extremum" && $2 == "max_cnf_literal_width" && $3 == 319 { ok++ }
END {
  if (ok != 17) {
    print "regenerate: summary.tsv identity rows changed: found " ok " of 17" > "/dev/stderr"
    exit 1
  }
}' "$out_dir/summary.tsv"

# Validate the two 20-row narrative tables (8 columns, one header, 20 rows).
for table in identity_boundary_ledger.tsv bug_family_taxonomy.tsv; do
  awk -F '\t' '
  NR == 1 { if (NF != 8) bad = 1; next }
  { rows++; if (NF != 8) bad = 1 }
  END {
    if (rows != 20 || bad) {
      print "regenerate: " FILENAME " must have 8 columns and 20 data rows" > "/dev/stderr"
      exit 1
    }
  }' "$out_dir/$table"
done

# Bind the census to every archived proof and edition-staged problem file.
: > "$out_dir/source-corpus.sha256"
while IFS=$'\t' read -r edition division problem _; do
  proof="$campaign_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s"
  sha256sum "$proof"
done < "$audit" > "$out_dir/source-corpus.sha256"
while IFS=$'\t' read -r edition division problem _; do
  problem_file="$problems_root/$edition/${division^^}/$problem.p"
  sha256sum "$problem_file"
done < "$audit" >> "$out_dir/source-corpus.sha256"

sha256sum \
  crates/mrs-proover/examples/clause_identity_census.rs \
  crates/mrs-proof-kernel/src/verus.rs \
  crates/mrs-proof-kernel/src/verus/identity_hygiene_tests.rs \
  crates/mrs-proof-kernel/src/avatar_sat.rs \
  crates/mrs-proof-kernel/src/ac_replay.rs \
  crates/mrs-proof-kernel/src/clause_rules.rs \
  crates/mrs-proof-kernel/src/formula_rules.rs \
  crates/mrs-proof-kernel/src/cnf_dag.rs \
  crates/mrs-proof-kernel/src/lib.rs \
  crates/mrs-proof/src/tstp.rs \
  crates/mrs-proof/src/elaborate.rs \
  crates/mrs-tptp/src/proover.rs \
  crates/mrs-tptp/src/ast.rs \
  crates/mrs-tptp/src/ast/common.rs \
  crates/mrs-core/src/clause.rs \
  crates/mrs-core/src/term.rs \
  src/lowering.rs \
  formal/superposition-checker/identity_hygiene_pilot.rs \
  formal/superposition-checker/verify.sh \
  formal/superposition-checker/ASSURANCE.md \
  formal/superposition-checker/supported-rules.json \
  formal/superposition-checker/verus-toolchain.json \
  "$audit" \
  "$here/regenerate.sh" \
  "$out_dir/identity_boundary_ledger.tsv" \
  "$out_dir/bug_family_taxonomy.tsv" > "$out_dir/source-identities.sha256"

{
  printf 'study_date_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'git_head=%s\n' "$(git rev-parse HEAD)"
  printf 'git_branch=%s\n' "$(git branch --show-current)"
  printf 'base_commit=28b5700fc5eb1a1487f7918a6d3a0d9e44ab16a4\n'
  printf 'working_tree_state=study changes recorded in source-identities.sha256; vendor submodule excluded\n'
  printf 'audit_path=%s\n' "$audit"
  printf 'audit_sha256=%s\n' "$(sha256sum "$audit" | awk '{print $1}')"
  printf 'proof_root=%s/campaign-{casc-30,casc-j12,casc-j13}-20261211/certification/proofs/mrs-starexec\n' "$campaign_root"
  printf 'static_problem_root=%s/{casc-30,casc-j12,casc-j13}/<DIV>/<problem>.p\n' "$problems_root"
  printf 'cargo_toolchain=%s\n' "$(rustc --version)"
  printf 'census_binary_sha256=%s\n' "$(sha256sum target/release/examples/clause_identity_census | awk '{print $1}')"
  printf 'build_elapsed_ms=%s\n' "$build_elapsed_ms"
  printf 'static_census_elapsed_ms=%s\n' "$census_elapsed_ms"
  printf 'verus_binary=%s\n' "$verus_bin"
  if [[ -f "$verus_bin" ]]; then
    printf 'verus_binary_sha256=%s\n' "$(sha256sum "$verus_bin" | awk '{print $1}')"
  else
    printf 'verus_binary_sha256=unavailable\n'
  fi
  printf 'command=cargo build --release -p mrs-proover --example clause_identity_census\n'
  printf 'command=target/release/examples/clause_identity_census --audit %q --out %q --casc30-proofs %q --casc30-problems %q --casc-j12-proofs %q --casc-j12-problems %q --casc-j13-proofs %q --casc-j13-problems %q\n' \
    "$audit" "$out_dir" \
    "$campaign_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-30" \
    "$campaign_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-j12" \
    "$campaign_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-j13"
  printf 'formal_pilot_command=nix develop .#verus -c %s --no-cheating --triggers-mode silent --num-threads 4 formal/superposition-checker/identity_hygiene_pilot.rs\n' "$verus_bin"
  printf 'formal_pilot_note=pinned Verus pilot and formal source-audit transcript in verus-pilot.log; full verify.sh runtime/mutation phases not rerun\n'
  printf 'classification=static producer-surface census; not proof certification\n'
  printf 'note=demodulation term_path is validated only at the parent top slot; full path replay is kernel work\n'
} > "$out_dir/census.log"

(
  cd "$out_dir"
  artifacts=(proof_identity_census.tsv summary.tsv rule_exposure.tsv
    audit_class_exposure.tsv identity_boundary_ledger.tsv bug_family_taxonomy.tsv
    source-corpus.sha256 source-identities.sha256 census.log)
  if [[ -f ../../reports/audits/clause-identity-and-hygiene-2026-12-30.md ]]; then
    artifacts+=(../../reports/audits/clause-identity-and-hygiene-2026-12-30.md)
  else
    echo "regenerate: warning: audit report not present yet; artifact hash excludes it" >&2
  fi
  if [[ -f verus-pilot.log ]]; then
    artifacts+=(verus-pilot.log)
  else
    echo "regenerate: warning: verus-pilot.log not present yet; artifact hash excludes it" >&2
  fi
  sha256sum "${artifacts[@]}" > artifact-hashes.sha256
)

echo "regenerate: wrote deterministic clause-identity census artifacts to $out_dir"
