#!/usr/bin/env bash
# Regenerate the proof-elaboration/AVATAR static census and bounded diagnostics.
#
# The TSV measurements are derived from the recorded 892-row audit, archived
# Dec-11 proof trees, and edition-staged problems under /mnt/data/EDLA. This
# The census is not certification. The focused diagnostic runs AVATAR host
# preflight but does not invoke the final verifier or the Verus theorem. When
# an explicit resolution witness is present, saturation-only TSV counters are
# blank and the outcome is `witness_refuted:chain_steps=N`.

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
cargo build --release -p mrs-proover \
  --example avatar_elaboration_census \
  --example avatar_saturation_diagnostic
build_elapsed_ms="$(( $(date +%s%3N) - build_started ))"

census_started="$(date +%s%3N)"
target/release/examples/avatar_elaboration_census \
  --audit "$audit" --out "$out_dir" \
  --casc30-proofs "$campaign_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec" \
  --casc30-problems "$problems_root/casc-30" \
  --casc-j12-proofs "$campaign_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec" \
  --casc-j12-problems "$problems_root/casc-j12" \
  --casc-j13-proofs "$campaign_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec" \
  --casc-j13-problems "$problems_root/casc-j13"
census_elapsed_ms="$(( $(date +%s%3N) - census_started ))"

diagnostic_started="$(date +%s%3N)"
target/release/examples/avatar_saturation_diagnostic \
  --campaign-root "$campaign_root" \
  --problems-root "$problems_root" \
  --out "$out_dir/saturation_diagnostics.tsv"
diagnostic_elapsed_ms="$(( $(date +%s%3N) - diagnostic_started ))"

awk -F '\t' -v OFS='\t' '
BEGIN {
  print "edition", "division", "problem", "strict_verdict", "formal_status", "audit_class", \
    "avatar_rule_nodes", "avatar_split_nodes", "avatar_component_nodes", "avatar_branch_nodes", \
    "avatar_sat_nodes", "avatar_ancestor_nodes", "avatar_unreachable_rule_nodes", \
    "duplicate_proof_node_names", "avatar_ancestor_parent_refs", \
    "avatar_ancestor_missing_parent_refs"
}
FNR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
{
  print $(col["edition"]), $(col["division"]), $(col["problem"]), \
    $(col["strict_verdict"]), $(col["formal_status"]), $(col["audit_class"]), \
    $(col["avatar_rule_nodes"]), $(col["avatar_split_nodes"]), \
    $(col["avatar_component_nodes"]), $(col["avatar_branch_nodes"]), \
    $(col["avatar_sat_nodes"]), $(col["avatar_ancestor_nodes"]), \
    $(col["avatar_unreachable_rule_nodes"]), $(col["duplicate_proof_node_names"]), \
    $(col["avatar_ancestor_parent_refs"]), $(col["avatar_ancestor_missing_parent_refs"])
}' "$out_dir/avatar_census.tsv" > "$out_dir/avatar_classification.tsv"

awk -F '\t' -v OFS='\t' '
FNR == 1 {
  for (i = 1; i <= NF; i++) col[$i] = i
  next
}
{
  group = $(col["audit_class"])
  proofs[group]++
  total["avatar_rule_nodes", group] += $(col["avatar_rule_nodes"])
  total["avatar_split_nodes", group] += $(col["avatar_split_nodes"])
  total["avatar_component_nodes", group] += $(col["avatar_component_nodes"])
  total["avatar_branch_nodes", group] += $(col["avatar_branch_nodes"])
  total["avatar_sat_nodes", group] += $(col["avatar_sat_nodes"])
  total["avatar_ancestor_nodes", group] += $(col["avatar_ancestor_nodes"])
  total["avatar_ancestor_parent_refs", group] += $(col["avatar_ancestor_parent_refs"])
}
END {
  print "audit_class", "proofs", "avatar_rule_nodes", "avatar_split_nodes", \
    "avatar_component_nodes", "avatar_branch_nodes", "avatar_sat_nodes", \
    "avatar_ancestor_nodes", "avatar_ancestor_parent_refs"
  order[1] = "strict_verified_certified_dag_ir"
  order[2] = "strict_verified_formal_unknown"
  order[3] = "strict_unknown_formal_unknown"
  for (i = 1; i <= 3; i++) {
    group = order[i]
    print group, proofs[group] + 0, total["avatar_rule_nodes", group] + 0, \
      total["avatar_split_nodes", group] + 0, total["avatar_component_nodes", group] + 0, \
      total["avatar_branch_nodes", group] + 0, total["avatar_sat_nodes", group] + 0, \
      total["avatar_ancestor_nodes", group] + 0, \
      total["avatar_ancestor_parent_refs", group] + 0
  }
}' "$out_dir/avatar_census.tsv" > "$out_dir/avatar_exposure.tsv"

awk -F '\t' -v OFS='\t' '
FILENAME == ARGV[1] {
  total++
  strict[$4]++
  formal[$5]++
  next
}
FNR == 1 {
  for (i = 1; i <= NF; i++) col[$i] = i
  next
}
{
  group = $(col["audit_class"])
  class_count[group]++
  edition_count[$(col["edition"])]++
  division_count[$(col["division"])]++
  split_nodes += $(col["avatar_split_nodes"])
  component_nodes += $(col["avatar_component_nodes"])
  branch_nodes += $(col["avatar_branch_nodes"])
  sat_nodes += $(col["avatar_sat_nodes"])
  rules += $(col["avatar_rule_nodes"])
  avatar_rows++
  ancestors += $(col["avatar_ancestor_nodes"])
  unreachable += $(col["avatar_unreachable_rule_nodes"])
  duplicate_names += $(col["duplicate_proof_node_names"])
  ancestor_parent_refs += $(col["avatar_ancestor_parent_refs"])
  ancestor_missing_parent_refs += $(col["avatar_ancestor_missing_parent_refs"])
  split_assignments += $(col["avatar_split_literal_assignments_total"])
  split_metadata_missing += $(col["avatar_split_metadata_missing"])
  component_metadata_missing += $(col["avatar_component_metadata_missing"])
  branch_metadata_missing += $(col["avatar_branch_metadata_missing"])
  sat_metadata_missing += $(col["avatar_sat_metadata_missing"])
  trace_roots += $(col["avatar_sat_with_trace_nodes"])
  no_trace_roots += $(col["avatar_sat_without_trace_nodes"])
  if ($(col["avatar_ancestor_nodes"]) > 0) {
    ancestor_values[++ancestor_n] = $(col["avatar_ancestor_nodes"])
    if ($(col["avatar_ancestor_nodes"]) > ancestor_max)
      ancestor_max = $(col["avatar_ancestor_nodes"])
  }
}
END {
  for (i = 1; i <= ancestor_n; i++)
    for (j = i + 1; j <= ancestor_n; j++)
      if (ancestor_values[j] < ancestor_values[i]) {
        temp = ancestor_values[i]
        ancestor_values[i] = ancestor_values[j]
        ancestor_values[j] = temp
      }
  if (ancestor_n % 2 == 0)
    ancestor_median = (ancestor_values[ancestor_n / 2] + ancestor_values[ancestor_n / 2 + 1]) / 2
  else
    ancestor_median = ancestor_values[(ancestor_n + 1) / 2]
  print "scope", "metric", "value", "unit"
  print "recorded_audit", "rows", total, "proofs"
  print "recorded_audit", "strict_verified_good", strict["VerifiedGood"] + 0, "proofs"
  print "recorded_audit", "strict_unknown", strict["Unknown"] + 0, "proofs"
  print "recorded_audit", "formal_certified_dag_ir", formal["certified_dag_ir"] + 0, "proofs"
  print "recorded_audit", "formal_rejected_ir", formal["rejected_ir"] + 0, "proofs"
  print "recorded_audit", "formal_unknown", formal["unknown"] + 0, "proofs"
  print "avatar_cohort", "proofs", avatar_rows, "proofs"
  print "avatar_cohort", "edition_casc_30", edition_count["casc-30"] + 0, "proofs"
  print "avatar_cohort", "edition_casc_j12", edition_count["casc-j12"] + 0, "proofs"
  print "avatar_cohort", "edition_casc_j13", edition_count["casc-j13"] + 0, "proofs"
  print "avatar_cohort", "division_epu", division_count["epu"] + 0, "proofs"
  print "avatar_cohort", "division_feq", division_count["feq"] + 0, "proofs"
  print "avatar_cohort", "division_fne", division_count["fne"] + 0, "proofs"
  print "avatar_cohort", "strict_verified_certified_dag_ir", class_count["strict_verified_certified_dag_ir"] + 0, "proofs"
  print "avatar_cohort", "strict_verified_formal_unknown", class_count["strict_verified_formal_unknown"] + 0, "proofs"
  print "avatar_cohort", "strict_unknown_formal_unknown", class_count["strict_unknown_formal_unknown"] + 0, "proofs"
  print "avatar_exposure", "rule_nodes", rules, "proof_nodes"
  print "avatar_exposure", "split_nodes", split_nodes, "proof_nodes"
  print "avatar_exposure", "component_nodes", component_nodes, "proof_nodes"
  print "avatar_exposure", "branch_refutation_nodes", branch_nodes, "proof_nodes"
  print "avatar_exposure", "sat_refutation_nodes", sat_nodes, "proof_nodes"
  print "avatar_exposure", "split_literal_assignments", split_assignments, "literal_assignments"
  print "avatar_exposure", "sat_roots_with_trace_payload", trace_roots, "roots"
  print "avatar_exposure", "sat_roots_without_trace_payload", no_trace_roots, "roots"
  print "avatar_exposure", "split_metadata_missing", split_metadata_missing, "nodes"
  print "avatar_exposure", "component_metadata_missing", component_metadata_missing, "nodes"
  print "avatar_exposure", "branch_metadata_missing", branch_metadata_missing, "nodes"
  print "avatar_exposure", "sat_metadata_missing", sat_metadata_missing, "nodes"
  print "source_proof_dag", "ancestor_nodes_total", ancestors, "nodes"
  print "source_proof_dag", "ancestor_nodes_median", ancestor_median, "nodes"
  print "source_proof_dag", "ancestor_nodes_max", ancestor_max, "nodes"
  print "source_proof_dag", "unreachable_avatar_rule_nodes", unreachable, "nodes"
  print "source_proof_dag", "duplicate_proof_node_names", duplicate_names, "names"
  print "source_proof_dag", "ancestor_parent_refs", ancestor_parent_refs, "references"
  print "source_proof_dag", "ancestor_missing_parent_refs", ancestor_missing_parent_refs, "references"
}' "$audit" "$out_dir/avatar_census.tsv" > "$out_dir/summary.tsv"

# Validate exact source audit counts and the census classifications/exposures.
awk -F '\t' '
  FILENAME == ARGV[1] {
  audit_rows++
  strict[$4]++
  formal[$5]++
}
FILENAME == ARGV[2] {
  if (FNR == 1) {
    for (i = 1; i <= NF; i++) col[$i] = i
    next
  }
  census_rows++
  class[$(col["audit_class"])]++
  if ($(col["avatar_ancestor_nodes"]) > 0) ancestor_rows++
  if ($(col["avatar_unreachable_rule_nodes"]) != 0) bad_unreachable++
  split_missing += $(col["avatar_split_metadata_missing"])
  component_missing += $(col["avatar_component_metadata_missing"])
  branch_missing += $(col["avatar_branch_metadata_missing"])
  sat_missing += $(col["avatar_sat_metadata_missing"])
  trace_roots += $(col["avatar_sat_with_trace_nodes"])
  duplicate_names += $(col["duplicate_proof_node_names"])
  missing_parent_refs += $(col["avatar_ancestor_missing_parent_refs"])
}
END {
  if (audit_rows != 892 || strict["VerifiedGood"] != 887 || strict["Unknown"] != 5 ||
      formal["certified_dag_ir"] != 426 || formal["rejected_ir"] != 0 ||
      formal["unknown"] != 466) {
    print "regenerate: recorded audit counts differ from the established 892-row identity" > "/dev/stderr"
    exit 1
  }
  if (census_rows != 184 || ancestor_rows != 184 ||
      class["strict_verified_certified_dag_ir"] != 11 ||
      class["strict_verified_formal_unknown"] != 168 ||
      class["strict_unknown_formal_unknown"] != 5) {
    print "regenerate: AVATAR classification counts differ from 184 / 11 / 168 / 5" > "/dev/stderr"
    exit 1
  }
  if (bad_unreachable || duplicate_names || missing_parent_refs || split_missing ||
      component_missing || branch_missing || sat_missing != 2 || trace_roots) {
    print "regenerate: AVATAR metadata/closure census changed; review before accepting" > "/dev/stderr"
    exit 1
  }
}' "$audit" "$out_dir/avatar_census.tsv"

awk -F '\t' '
FILENAME == ARGV[1] {
  key = $1 SUBSEP $2 SUBSEP $3
  source[key] = $0
  next
}
FNR == 1 {
  for (i = 1; i <= NF; i++) col[$i] = i
  next
}
{
  key = $(col["edition"]) SUBSEP $(col["division"]) SUBSEP $(col["problem"])
  if (!(key in source)) {
    print "regenerate: census key absent from reference audit: " key > "/dev/stderr"
    bad = 1
    next
  }
  split(source[key], fields, FS)
  if ($(col["strict_verdict"]) != fields[4] || $(col["formal_status"]) != fields[5] ||
      $(col["audit_detail"]) != fields[6] || $(col["proof_bytes"]) != fields[10]) {
    print "regenerate: census metadata/proof-byte mismatch for " key > "/dev/stderr"
    bad = 1
  }
  matched++
}
END {
  if (matched != 184 || bad) exit 1
}' "$audit" "$out_dir/avatar_census.tsv"

awk -F '\t' '
FNR == 1 { next }
{
  key = $1 "/" $2 "/" $3
  if (key in seen) {
    print "regenerate: duplicate saturation case " key > "/dev/stderr"
    bad = 1
  }
  seen[key] = 1
  if ($15 ~ /^witness_refuted:chain_steps=[1-9][0-9]*$/) {
    witness_outcome++
    if ($8 != 200000 || ($16 != "ok" && $16 != "error") ||
        $10 != "" || $11 != "" ||
        $12 != "" || $13 != "" || $14 != "") bad = 1
  } else if ($15 == "queue_exhausted" || $15 == "fuel_exhausted" ||
             $15 == "state_ceiling" || $15 == "chain_compaction_failed" ||
             $15 ~ /^refuted:chain_steps=[1-9][0-9]*$/) {
    saturation_outcome[$15]++
    if ($8 != 200000 || ($16 != "ok" && $16 != "error") ||
        (!($15 ~ /^refuted:/) && $16 != "error") ||
        ($14 != "true" && $14 != "false") ||
        $10 == "" || $11 == "" || $12 == "" || $13 == "") bad = 1
  } else {
    bad = 1
  }
  node[key] = $7
  parent_count[key] = $9
  clause_count[key] = $10
  generated[key] = $11
  active[key] = $12
  fuel[key] = $13
  diagnostic_outcome[key] = $15
}
END {
  expected["casc-30/feq/KLE071+1"] = "c11667 2416 2416 0 2416 0 queue_exhausted"
  expected["casc-30/feq/SWV199+1"] = "c1863 350 671 321 166 0 fuel_exhausted"
  expected["casc-30/feq/SWW963+1"] = "c58503 208 327 119 327 0 queue_exhausted"
  expected["casc-j12/feq/SEU387+1"] = "c3504 859 1285 426 1285 0 queue_exhausted"
  expected["casc-j12/feq/SWW963+1"] = "c22075 50 1464 1414 1464 0 queue_exhausted"
  expected["casc-j13/feq/SYN077+1"] = "c3012 1146 1677 531 1677 0 queue_exhausted"
  for (key in expected) {
    split(expected[key], values, " ")
    if (!(key in seen) || node[key] != values[1] || parent_count[key] != values[2] ||
        clause_count[key] != values[3] || generated[key] != values[4] ||
        active[key] != values[5] || fuel[key] != values[6] ||
        diagnostic_outcome[key] != values[7]) bad = 1
  }
  if (length(seen) != 6 || witness_outcome != 0 ||
      saturation_outcome["queue_exhausted"] != 5 ||
      saturation_outcome["fuel_exhausted"] != 1) bad = 1
  if (bad) {
    print "regenerate: default-limit AVATAR saturation diagnostics changed; review before accepting" > "/dev/stderr"
    exit 1
  }
}' "$out_dir/saturation_diagnostics.tsv"

# Bind the selection to every archived proof in the recorded audit and bind the
# measured problem sizes to the 184 edition-staged main problem files. Include
# files used by the six diagnostic replays are hashed in their TSV rows.
: > "$out_dir/source-corpus.sha256"
while IFS=$'\t' read -r edition division problem _; do
  proof="$campaign_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s"
  sha256sum "$proof"
done < "$audit" > "$out_dir/source-corpus.sha256"
tail -n +2 "$out_dir/cohort.tsv" | while IFS=$'\t' read -r edition division problem _; do
  problem_file="$problems_root/$edition/${division^^}/$problem.p"
  sha256sum "$problem_file"
done >> "$out_dir/source-corpus.sha256"

sha256sum \
  crates/mrs-proof-kernel/src/verus.rs \
  crates/mrs-proof-kernel/src/avatar_sat.rs \
  crates/mrs-proof-kernel/src/term_matching.rs \
  crates/mrs-proof-kernel/src/clause_rules.rs \
  crates/mrs-proof-kernel/src/lib.rs \
  crates/mrs-proover/src/load.rs \
  crates/mrs-tptp/src/lexer.rs \
  crates/mrs-tptp/src/parser.rs \
  crates/mrs-tptp/src/parser/top.rs \
  crates/mrs-tptp/src/ast.rs \
  crates/mrs-tptp/src/proover.rs \
  crates/mrs-tptp/src/owned.rs \
  crates/mrs-proover/examples/avatar_elaboration_census.rs \
  crates/mrs-proover/examples/avatar_saturation_diagnostic.rs \
  formal/superposition-checker/avatar_rollup_pilot.rs \
  formal/superposition-checker/first_order_core.rs \
  formal/superposition-checker/supported-rules.json \
  formal/superposition-checker/verus-toolchain.json \
  formal/superposition-checker/tools.sh \
  formal/superposition-checker/verify.sh \
  "$audit" \
  "$here/regenerate.sh" > "$out_dir/source-identities.sha256"

{
  printf 'study_date_utc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf 'git_head=%s\n' "$(git rev-parse HEAD)"
  printf 'git_branch=%s\n' "$(git branch --show-current)"
  printf 'base_commit=8102adcc0994c144a1288ae42a3d669b296d54b3\n'
  printf 'working_tree_state=study changes recorded in source-identities.sha256; vendor submodule excluded\n'
  printf 'audit_path=%s\n' "$audit"
  printf 'audit_sha256=%s\n' "$(sha256sum "$audit" | awk '{print $1}')"
  printf 'proof_root=%s/campaign-{casc-30,casc-j12,casc-j13}-20261211/certification/proofs/mrs-starexec\n' "$campaign_root"
  printf 'static_problem_root=%s/{casc-30,casc-j12,casc-j13}/<DIV>/<problem>.p\n' "$problems_root"
  printf 'recorded_audit_problem_root=/mnt/data/EDLA/TPTP-v10.0.0/Problems/<domain>/<problem>.p (audit_harness default)\n'
  printf 'cargo_toolchain=%s\n' "$(rustc --version)"
  printf 'census_binary_sha256=%s\n' "$(sha256sum target/release/examples/avatar_elaboration_census | awk '{print $1}')"
  printf 'diagnostic_binary_sha256=%s\n' "$(sha256sum target/release/examples/avatar_saturation_diagnostic | awk '{print $1}')"
  printf 'build_elapsed_ms=%s\n' "$build_elapsed_ms"
  printf 'static_census_elapsed_ms=%s\n' "$census_elapsed_ms"
  printf 'six_case_diagnostic_elapsed_ms=%s\n' "$diagnostic_elapsed_ms"
  printf 'verus_binary=%s\n' "$verus_bin"
  if [[ -f "$verus_bin" ]]; then
    printf 'verus_binary_sha256=%s\n' "$(sha256sum "$verus_bin" | awk '{print $1}')"
  else
    printf 'verus_binary_sha256=unavailable\n'
  fi
  printf 'command=cargo build --release -p mrs-proover --example avatar_elaboration_census --example avatar_saturation_diagnostic\n'
  printf 'command=target/release/examples/avatar_elaboration_census --audit %q --out %q --casc30-proofs %q --casc30-problems %q --casc-j12-proofs %q --casc-j12-problems %q --casc-j13-proofs %q --casc-j13-problems %q\n' \
    "$audit" "$out_dir" \
    "$campaign_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-30" \
    "$campaign_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-j12" \
    "$campaign_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec" "$problems_root/casc-j13"
  printf 'command=target/release/examples/avatar_saturation_diagnostic --campaign-root %q --problems-root %q --out %q\n' \
    "$campaign_root" "$problems_root" "$out_dir/saturation_diagnostics.tsv"
  printf 'formal_gate_command=nix develop .#verus -c env VERUS=%q VERUS_THREADS=1 VERUS_MUTATION_WORKERS=1 VERUS_LOG=%q MRS_VERUS_TIMING=1 formal/superposition-checker/verify.sh\n' \
    "$verus_bin" "$out_dir/verus-verification.log"
  printf 'classification=static producer annotation census; not proof certification\n'
  printf 'diagnostic=host bridge profile at max_comparison_steps=200000; not a Verus replay\n'
} > "$out_dir/census.log"

(
  cd "$out_dir"
  artifacts=(cohort.tsv avatar_census.tsv avatar_classification.tsv avatar_exposure.tsv
    summary.tsv saturation_diagnostics.tsv transformation_ledger.tsv source-corpus.sha256
    source-identities.sha256 census.log ../../reports/audits/proof-elaboration-and-avatar-2026-12-28.md)
  if [[ -f verus-verification.log ]]; then
    artifacts+=(verus-verification.log)
  fi
  sha256sum "${artifacts[@]}" > artifact-hashes.sha256
)

echo "regenerate: wrote deterministic census artifacts to $out_dir"
