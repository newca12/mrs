#!/usr/bin/env bash
# Regenerate the derived representation-wall tables from the census artifacts.
#
# Inputs (committed in this directory and its sibling V23 result directory):
#   cohort.tsv           503-row V23 formal-Unknown eligibility cohort
#   census.tsv           per-proof features (503 rows)
#   node_shapes.tsv      first-shape-category counts per proof/formula
#   definition_nodes.tsv one row per proof formula carrying a definition role
#                        or introduced-definition marker
#   ../verus-release-20261223-ranked-ac-variants/audit-v23.tsv
#
# Outputs (replaced atomically after all validation passes):
#   summary.tsv
#   histograms.tsv
#   feature_overlaps.tsv
#   definition_nodes_summary.tsv
#   projections.tsv
#
# Only POSIX shell, awk, and sort are used. This script does not certify any
# proof; it only summarizes static diagnostic measurements.

set -euo pipefail
export LC_ALL=C

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$here/../../.." && pwd)"
artifact_dir="$here"

cohort="$artifact_dir/cohort.tsv"
census="$artifact_dir/census.tsv"
shapes="$artifact_dir/node_shapes.tsv"
defs="$artifact_dir/definition_nodes.tsv"
audit="$repo_root/docs/results/verus-release-20261223-ranked-ac-variants/audit-v23.tsv"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/representation-wall.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
out="$tmp/out"
mkdir -p "$out"

for path in "$cohort" "$census" "$shapes" "$defs" "$audit"; do
    if [[ ! -f "$path" ]]; then
        echo "regenerate: missing input: $path" >&2
        exit 1
    fi
done

# Reproduce the cohort exactly from the committed V23 audit. The V23 eligibility
# convention removes the four strict-Unknown formal-Unknown rows and retains the
# fifth strict-Unknown row, LCL660+1.020; the remaining 503 rows have formal
# verdict unknown (502 strict VerifiedGood + 1 strict Unknown).
awk -F '\t' -v OFS='\t' '
BEGIN {
    print "edition", "division", "problem", "v23_verdict", "v23_detail"
}
$5 == "unknown" {
    if (($1 == "casc-30" && $2 == "feq" && $3 == "LCL894+1") ||
        ($1 == "casc-j12" && $2 == "feq" && $3 == "GEO271+1") ||
        ($1 == "casc-j12" && $2 == "feq" && $3 == "GEO275+1") ||
        ($1 == "casc-j12" && $2 == "feq" && $3 == "NUM842+2")) {
        next
    }
    print $1, $2, $3, $4, $6
}' "$audit" > "$tmp/cohort.expected.tsv"

if ! cmp -s "$tmp/cohort.expected.tsv" "$cohort"; then
    echo "regenerate: cohort.tsv does not match the V23 audit selection" >&2
    diff -u "$tmp/cohort.expected.tsv" "$cohort" >&2 || true
    exit 1
fi

# Cross-check the cohort against census.tsv: identical key sets, exact header,
# 503 rows, and the expected 502 VerifiedGood / 1 Unknown strict split.
awk -F '\t' '
FILENAME == ARGV[1] {
    if (FNR == 1) {
        if ($0 != "edition\tdivision\tproblem\tv23_verdict\tv23_detail") {
            print "cohort: unexpected header" > "/dev/stderr"
            bad = 1
        }
        next
    }
    key = $1 SUBSEP $2 SUBSEP $3
    if (key in ckeys) {
        print "cohort: duplicate key " key > "/dev/stderr"
        bad = 1
    }
    ckeys[key] = 1
    crows++
    cverdict[$4]++
    next
}
FILENAME == ARGV[2] {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) h[$i] = i
        next
    }
    key = $1 SUBSEP $2 SUBSEP $3
    if (!(key in ckeys)) {
        print "census: key absent from cohort " key > "/dev/stderr"
        bad = 1
    }
    if (key in nkeys) {
        print "census: duplicate key " key > "/dev/stderr"
        bad = 1
    }
    nkeys[key] = 1
    nrows++
    next
}
END {
    if (crows != 503 || nrows != 503) {
        print "cohort/census: expected 503 rows each" > "/dev/stderr"
        bad = 1
    }
    for (key in ckeys) {
        if (!(key in nkeys)) {
            print "cohort: key absent from census " key > "/dev/stderr"
            bad = 1
        }
    }
    if (cverdict["VerifiedGood"] != 502 || cverdict["Unknown"] != 1) {
        print "cohort: unexpected strict verdict split" > "/dev/stderr"
        bad = 1
    }
    if (bad) exit 1
}' "$cohort" "$census"

# Validate node_shapes.tsv against census per proof: every proof's sum of
# first-category counts must equal proof_nodes, supported categories must equal
# proof_shape_supported_nodes, and failing categories must equal
# proof_shape_fail_nodes.
awk -F '\t' \
    -v census="$census" \
    -v shapes="$shapes" '
FILENAME == census {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) ch[$i] = i
        next
    }
    key = $1 SUBSEP $2 SUBSEP $3
    ckeys[key] = 1
    crows++
    c_nodes[key] = $(ch["proof_nodes"]) + 0
    c_supported[key] = $(ch["proof_shape_supported_nodes"]) + 0
    c_fail[key] = $(ch["proof_shape_fail_nodes"]) + 0
    next
}
FILENAME == shapes {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) sh[$i] = i
        next
    }
    key = $1 SUBSEP $2 SUBSEP $3
    if (!(key in ckeys)) {
        print "node_shapes: unknown proof key " key > "/dev/stderr"
        bad = 1
        next
    }
    category = $(sh["category"])
    count = $(sh["count"]) + 0
    total[key] += count
    if (category ~ /^supported_/) {
        supported[key] += count
    } else {
        failing[key] += count
    }
    srows++
    next
}
END {
    if (bad || crows != 503 || srows == 0) {
        exit 1
    }
    for (key in ckeys) {
        if (!(key in total)) {
            print "node_shapes: missing proof " key > "/dev/stderr"
            bad = 1
        }
        if (total[key] + 0 != c_nodes[key] ||
            supported[key] + 0 != c_supported[key] ||
            failing[key] + 0 != c_fail[key]) {
            print "node_shapes: count mismatch for " key > "/dev/stderr"
            bad = 1
        }
    }
    if (bad) {
        exit 1
    }
}' "$census" "$shapes"

# Generate summary.tsv and validate cross-table/census invariants.
awk -F '\t' \
    -v census="$census" \
    -v defs="$defs" '
function emit(section, metric, value, unit) {
    printf "%s\t%s\t%d\t%s\n", section, metric, value, unit
}
function v(name) {
    return $(h[name]) + 0
}
function dv(name) {
    return $(dh[name]) + 0
}
FILENAME == census {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) h[$i] = i
        next
    }
    rows++
    key = $1 SUBSEP $2 SUBSEP $3
    if (key in ckeys) {
        print "census: duplicate proof key " key > "/dev/stderr"
        bad = 1
    }
    ckeys[key] = 1

    edition[$1]++
    division[$2]++
    verdict[$(h["v23_verdict"])]++
    first_failure[$(h["first_failure"])]++

    pb = v("proof_bytes")
    qb = v("problem_bytes")
    pn = v("proof_nodes")
    total_proof_bytes += pb
    total_problem_bytes += qb
    total_nodes += pn
    total_fof_nodes += v("proof_fof_nodes")
    total_cnf_nodes += v("proof_cnf_nodes")
    total_other_dialect_nodes += v("proof_other_dialect_nodes")
    total_type_nodes += v("proof_type_nodes")
    total_logical_nodes += v("proof_logical_nodes")
    total_premise_nodes += v("proof_premise_nodes")
    total_conjecture_nodes += v("proof_conjecture_nodes")
    total_def_role_nodes += v("proof_definition_role_nodes")
    total_intro_def_nodes += v("proof_introduced_definition_nodes")
    if (pb > max_proof_bytes) max_proof_bytes = pb
    if (qb > max_problem_bytes) max_problem_bytes = qb
    if (pn > max_nodes) max_nodes = pn
    if (pb > 4 * 1024 * 1024) proof_bytes_gt_4mib++
    if (pb > 16 * 1024 * 1024) proof_bytes_gt_16mib++
    if (pb > 256 * 1024 * 1024) proof_bytes_gt_256mib++
    if (qb > 4 * 1024 * 1024) problem_bytes_gt_4mib++
    if (qb > 16 * 1024 * 1024) problem_bytes_gt_16mib++
    if (pn > 1000) nodes_gt_1000++
    if (pn > 10000) nodes_gt_10000++

    total_proof_defined_atom += v("proof_nodes_defined_atom")
    total_proof_defined_func += v("proof_nodes_defined_func")
    total_proof_defined_symbol += v("proof_nodes_defined_symbol")
    total_proof_system += v("proof_nodes_system")
    total_proof_numeric += v("proof_nodes_numeric")
    total_proof_distinct_object += v("proof_nodes_distinct_object")
    total_proof_distinct_pred += v("proof_nodes_distinct_pred")
    total_proof_fof_sequent += v("proof_nodes_fof_sequent")
    total_proof_fof_other_connective += v("proof_nodes_fof_other_connective")
    total_proof_semantic_nodes += v("proof_nodes_defined_atom") + v("proof_nodes_defined_func") + v("proof_nodes_defined_symbol") + v("proof_nodes_system") + v("proof_nodes_numeric") + v("proof_nodes_distinct_object") + v("proof_nodes_distinct_pred")
    if (v("proof_nodes_defined_atom") + v("proof_nodes_defined_func") + v("proof_nodes_defined_symbol") + v("proof_nodes_system") + v("proof_nodes_numeric") + v("proof_nodes_distinct_object") + v("proof_nodes_distinct_pred") + v("proof_nodes_fof_sequent") + v("proof_nodes_fof_other_connective") + v("proof_other_dialect_nodes") + v("proof_type_nodes") > 0) proof_unsupported_semantic_rows++
    if (v("proof_fof_leaves_special") != v("proof_fof_leaves_special_matched") + v("proof_fof_leaves_special_missing")) {
        print "census: special leaf matched/missing mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("proof_fof_leaves_special_raw_clauses") < v("proof_fof_leaves_special_supported_clauses") ||
        v("proof_fof_leaves_special_raw_clauses") > v("proof_fof_leaves_special_supported_clauses") + v("proof_fof_leaves_special_skipped_pred_clauses") + v("proof_fof_leaves_special_skipped_func_clauses")) {
        print "census: special leaf raw-clause bounds mismatch for " key > "/dev/stderr"
        bad = 1
    }

    supported = v("proof_shape_supported_nodes")
    failing = v("proof_shape_fail_nodes")
    def_failing_nodes = v("proof_def_shape_fail_nodes")
    nondef_failing_nodes = v("proof_nondef_shape_fail_nodes")
    total_supported += supported
    total_shape_fail += failing
    total_def_fail_nodes += def_failing_nodes
    total_nondef_fail_nodes += nondef_failing_nodes
    if (failing > 0) shape_fail_rows++
    if (nondef_failing_nodes > 0) nondef_fail_rows++
    if (v("proof_def_shape_fail_rows") > 0) def_fail_rows++
    if (v("proof_def_shape_fail_rows") > 0 &&
        nondef_failing_nodes == 0) def_only_rows++
    if (failing == 0) clean_rows++

    if (supported + failing != pn) {
        print "census: shape accounting mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("proof_def_shape_fail_nodes") != v("proof_def_shape_fail_rows")) {
        print "census: definition fail nodes/rows mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (failing != def_failing_nodes + nondef_failing_nodes) {
        print "census: nondefinition fail accounting mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("proof_wire_min_words_proxy") != v("proof_supported_clause_words") + 4 * pn) {
        print "census: wire proxy equation mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("problem_bridge_input_clauses") != v("problem_cnf_premise_supported_clauses") + v("problem_clausified_supported_clauses")) {
        print "census: bridge clause equation mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("problem_total_formulas") != v("problem_fof_formulas") + v("problem_cnf_formulas") + v("problem_other_dialect_formulas")) {
        print "census: problem formula partition mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("proof_nodes") != v("proof_fof_nodes") + v("proof_cnf_nodes") + v("proof_other_dialect_nodes")) {
        print "census: proof dialect partition mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("proof_nodes") != v("proof_logical_nodes") + v("proof_type_nodes")) {
        print "census: proof logical/type partition mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("problem_cnf_premise_formulas") != v("problem_cnf_premise_supported_clauses") + v("problem_cnf_premise_skipped_formulas")) {
        print "census: cnf premise accounting mismatch for " key > "/dev/stderr"
        bad = 1
    }
    if (v("problem_clausified_raw_clauses") != v("problem_clausified_supported_clauses") + v("problem_clausified_skipped_clauses")) {
        print "census: clausified clause accounting mismatch for " key > "/dev/stderr"
        bad = 1
    }

    nondef_sum = v("proof_nondef_fail_pred_arity") + v("proof_nondef_fail_func_arity") + v("proof_nondef_fail_interpreted_term") + v("proof_nondef_fail_width") + v("proof_nondef_fail_fof_sequent") + v("proof_nondef_fail_fof_existential") + v("proof_nondef_fail_fof_connective") + v("proof_nondef_fail_fof_quantifier_body") + v("proof_nondef_fail_fof_defined_system_atom") + v("proof_nondef_fail_fof_truth") + v("proof_nondef_fail_fof_var") + v("proof_nondef_fail_fof_depth") + v("proof_nondef_fail_cnf_atom") + v("proof_nondef_fail_non_fof_cnf") + v("proof_nondef_fail_other")
    if (nondef_sum != nondef_failing_nodes) {
        print "census: nondefinition category sum mismatch for " key > "/dev/stderr"
        bad = 1
    }
    total_nondef_semantic_or_other += v("proof_nondef_fail_interpreted_term") + v("proof_nondef_fail_fof_sequent") + v("proof_nondef_fail_fof_defined_system_atom") + v("proof_nondef_fail_fof_truth") + v("proof_nondef_fail_fof_var") + v("proof_nondef_fail_cnf_atom") + v("proof_nondef_fail_non_fof_cnf") + v("proof_nondef_fail_other")

    # Per-proof definition-node linkage to definition_nodes.tsv.
    p_def_rows[key] = v("proof_def_rows")
    p_def_supported[key] = v("proof_def_shape_supported_rows")
    total_def_supported += v("proof_def_shape_supported_rows")
    p_def_fail[key] = v("proof_def_shape_fail_rows")
    p_intro[key] = v("proof_introduced_definition_nodes")
    if (p_def_rows[key] > 0) def_problem_rows++

    shape_categories_node["pred_arity_gt2"] += v("proof_nondef_fail_pred_arity")
    shape_categories_row["pred_arity_gt2"] += (v("proof_nondef_fail_pred_arity") > 0)
    shape_categories_node["func_arity_gt2"] += v("proof_nondef_fail_func_arity")
    shape_categories_row["func_arity_gt2"] += (v("proof_nondef_fail_func_arity") > 0)
    shape_categories_node["fof_connective"] += v("proof_nondef_fail_fof_connective")
    shape_categories_row["fof_connective"] += (v("proof_nondef_fail_fof_connective") > 0)
    shape_categories_node["fof_existential"] += v("proof_nondef_fail_fof_existential")
    shape_categories_row["fof_existential"] += (v("proof_nondef_fail_fof_existential") > 0)
    shape_categories_node["fof_quantifier_body"] += v("proof_nondef_fail_fof_quantifier_body")
    shape_categories_row["fof_quantifier_body"] += (v("proof_nondef_fail_fof_quantifier_body") > 0)
    shape_categories_node["fof_depth"] += v("proof_nondef_fail_fof_depth")
    shape_categories_row["fof_depth"] += (v("proof_nondef_fail_fof_depth") > 0)
    shape_categories_node["width"] += v("proof_nondef_fail_width")
    shape_categories_row["width"] += (v("proof_nondef_fail_width") > 0)

    proxy = v("proof_wire_min_words_proxy")
    total_proxy += proxy
    total_supported_words += v("proof_supported_clause_words")
    if (proxy > max_proxy) max_proxy = proxy
    if (proxy > 400000) proxy_gt_400k++
    if (proxy + v("problem_bridge_input_words") > 400000) combined_proxy_gt_400k++

    total_problem_formulas += v("problem_total_formulas")
    total_problem_fof += v("problem_fof_formulas")
    total_problem_cnf += v("problem_cnf_formulas")
    total_problem_other += v("problem_other_dialect_formulas")
    total_problem_type += v("problem_type_formulas")
    total_problem_premise += v("problem_premise_formulas")
    total_problem_conjecture += v("problem_conjecture_formulas")
    total_problem_def_role += v("problem_definition_role_formulas")
    total_problem_intro_def += v("problem_introduced_definition_formulas")
    if (v("problem_duplicate_names") > 0) duplicate_name_rows++
    total_problem_defined_atom += v("problem_nodes_defined_atom")
    if (v("problem_nodes_defined_atom") > 0) problem_defined_atom_rows++
    total_problem_defined_func += v("problem_nodes_defined_func")
    if (v("problem_nodes_defined_func") > 0) problem_defined_func_rows++
    total_problem_defined_nodes += v("problem_nodes_defined_symbol")
    if (v("problem_nodes_defined_symbol") > 0) problem_defined_rows++
    total_problem_distinct_pred_nodes += v("problem_nodes_distinct_pred")
    if (v("problem_nodes_distinct_pred") > 0) problem_distinct_pred_rows++
    total_problem_numeric_nodes += v("problem_nodes_numeric")
    if (v("problem_nodes_numeric") > 0) problem_numeric_rows++
    total_problem_system_nodes += v("problem_nodes_system")
    if (v("problem_nodes_system") > 0) problem_system_rows++
    total_problem_distinct_object_nodes += v("problem_nodes_distinct_object")
    if (v("problem_nodes_distinct_object") > 0) problem_distinct_object_rows++
    if (v("problem_nodes_defined_atom") + v("problem_nodes_defined_func") + v("problem_nodes_defined_symbol") + v("problem_nodes_distinct_pred") + v("problem_nodes_numeric") + v("problem_nodes_system") + v("problem_nodes_distinct_object") > 0) problem_any_semantic_rows++
    if (v("problem_raw_has_defined") > 0) problem_raw_has_defined_rows++
    if (v("problem_raw_has_numeric") > 0) problem_raw_has_numeric_rows++
    if (v("problem_raw_has_distinct_object") > 0) problem_raw_has_distinct_object_rows++
    if (v("problem_raw_has_distinct_pred") > 0) problem_raw_has_distinct_pred_rows++
    if (v("problem_raw_has_system") > 0) problem_raw_has_system_rows++
    total_problem_fof_exists += v("problem_nodes_fof_exists")
    total_problem_fof_impl += v("problem_nodes_fof_impl")
    total_problem_fof_iff += v("problem_nodes_fof_iff")
    total_problem_fof_true_false += v("problem_nodes_true_false")
    total_problem_clausify += v("problem_clausify_formulas")
    total_clausified_raw += v("problem_clausified_raw_clauses")
    total_clausified_supported += v("problem_clausified_supported_clauses")
    total_clausified_skipped += v("problem_clausified_skipped_clauses")
    total_clausified_skip_pred += v("problem_clausified_skipped_pred_clauses")
    total_clausified_skip_func += v("problem_clausified_skipped_func_clauses")
    total_clausified_zero += v("problem_clausified_zero_clause_formulas")
    total_clausified_all_skipped += v("problem_clausified_all_skipped_formulas")
    total_clausified_words += v("problem_clausified_supported_words")
    total_cnf_premise_formulas += v("problem_cnf_premise_formulas")
    total_cnf_premise_supported += v("problem_cnf_premise_supported_clauses")
    total_cnf_premise_skipped += v("problem_cnf_premise_skipped_formulas")
    br_clauses = v("problem_bridge_input_clauses")
    br_words = v("problem_bridge_input_words")
    total_bridge_clauses += br_clauses
    total_bridge_words += br_words
    if (br_clauses > 0) bridge_nonzero_rows++
    if (br_clauses == 0) bridge_zero_rows++
    if (br_words > 400000) bridge_words_gt_400k_rows++
    if (br_words > max_bridge_words) max_bridge_words = br_words

    total_leaves += v("proof_fof_file_leaves")
    total_special_leaves += v("proof_fof_leaves_special")
    if (v("proof_fof_leaves_special") > 0) rows_with_special_leaves++
    total_special_matched += v("proof_fof_leaves_special_matched")
    total_special_raw_clauses += v("proof_fof_leaves_special_raw_clauses")
    total_special_supported_clauses += v("proof_fof_leaves_special_supported_clauses")
    total_special_skip_pred += v("proof_fof_leaves_special_skipped_pred_clauses")
    total_special_skip_func += v("proof_fof_leaves_special_skipped_func_clauses")
    total_special_raw_zero += v("proof_fof_leaves_special_raw_zero")
    total_special_missing += v("proof_fof_leaves_special_missing")
    total_special_supported_leaves += v("proof_fof_leaves_special_supported_gt0")
    total_special_raw_unsupported_leaves += v("proof_fof_leaves_special_raw_gt0_supported0")
    if (v("proof_fof_leaves_special_supported_gt0") > 0) rows_special_supported_gt0++
    else no_supported_special_rows++
    if (v("proof_fof_leaves_special") == 0) rows_no_special_leaves++
    next
}
FILENAME == defs {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) dh[$i] = i
        next
    }
    d_rows++
    dkey = $1 SUBSEP $2 SUBSEP $3
    if (!(dkey in ckeys)) {
        print "definition_nodes: unknown proof key " dkey > "/dev/stderr"
        bad = 1
    }
    d_rows_by_key[dkey]++
    d_all_problems[dkey] = 1
    d_supported_by_key[dkey] += dv("shape_supported")
    if (dv("shape_supported")) {
        d_supported_nodes++
        d_supported_problems[dkey] = 1
    } else {
        d_failing_nodes++
        d_failing_problems[dkey] = 1
        d_fail_by_key[dkey]++
    }
    d_intro_by_key[dkey] += dv("introduced_definition")
    d_intro_nodes += dv("introduced_definition")
    if (dv("introduced_definition") == 0) d_nonintro_nodes++
    if (dv("raw_problem_mentions")) d_raw_mention_nodes++
    if (dv("supported_input_mentions")) d_supported_input_mention_nodes++
    if (dv("skipped_clause_mentions")) d_skipped_clause_mention_nodes++
    if (dv("first_failure_is_definition")) {
        d_first_fail_def_nodes++
        d_first_fail_def_keys[dkey] = 1
    }
    if (dv("node_uses_defined_symbol")) d_use_defined_nodes++
    if (dv("node_uses_numeric")) d_use_numeric_nodes++
    if (dv("node_uses_distinct_object")) d_use_distinct_object_nodes++
    if (dv("node_uses_distinct_pred")) d_use_distinct_pred_nodes++
    if ($(dh["declared_arity"]) == "none") {
        d_missing_arity_nodes++
    } else if ($(dh["declared_arity"]) + 0 > 2) {
        d_arity_gt2_nodes++
        d_arity_gt2_problems[dkey] = 1
    }
    next
}
END {
    if (rows != 503) {
        print "census: expected 503 rows, got " rows > "/dev/stderr"
        bad = 1
    }
    if (d_rows != total_def_role_nodes || d_rows != 4021) {
        print "definition_nodes: total row count mismatch" > "/dev/stderr"
        bad = 1
    }
    if (total_def_role_nodes != 4021 || total_intro_def_nodes != 4020) {
        print "census: definition role/introduced totals mismatch" > "/dev/stderr"
        bad = 1
    }
    if (d_intro_nodes != total_intro_def_nodes) {
        print "definition_nodes: introduced node total mismatch" > "/dev/stderr"
        bad = 1
    }
    if (d_supported_nodes != total_def_supported || d_failing_nodes != total_def_fail_nodes) {
        print "definition_nodes: supported/failing total mismatch" > "/dev/stderr"
        bad = 1
    }
    if (length(d_all_problems) + 0 != def_problem_rows) {
        print "definition_nodes: definition-bearing problem count mismatch" > "/dev/stderr"
        bad = 1
    }
    if (d_first_fail_def_nodes != 464 ||
        length(d_first_fail_def_keys) + 0 != (first_failure["unsupported definition form in Verus bridge"] + 0)) {
        print "definition_nodes: first-failure definition linkage mismatch" > "/dev/stderr"
        bad = 1
    }
    if (d_use_defined_nodes + d_use_numeric_nodes + d_use_distinct_object_nodes + d_use_distinct_pred_nodes != 0) {
        print "definition_nodes: nonzero semantic node flag" > "/dev/stderr"
        bad = 1
    }
    if (total_proof_defined_atom + total_proof_defined_func + total_proof_defined_symbol + total_proof_system + total_proof_numeric + total_proof_distinct_object + total_proof_distinct_pred + total_proof_fof_sequent + total_proof_fof_other_connective + total_other_dialect_nodes + total_type_nodes != 0 ||
        proof_unsupported_semantic_rows != 0) {
        print "census: proof semantic/other unsupported gate is nonzero" > "/dev/stderr"
        bad = 1
    }
    if (total_nondef_semantic_or_other != 0) {
        print "census: nondefinition semantic/other shape-failure gate is nonzero" > "/dev/stderr"
        bad = 1
    }
    if (total_nodes != total_logical_nodes + total_type_nodes ||
        total_nodes != total_fof_nodes + total_cnf_nodes + total_other_dialect_nodes) {
        print "census: proof node partition mismatch" > "/dev/stderr"
        bad = 1
    }
    if (total_shape_fail != total_def_fail_nodes + total_nondef_fail_nodes ||
        total_nodes != total_supported + total_shape_fail) {
        print "census: shape failure partition mismatch" > "/dev/stderr"
        bad = 1
    }
    if (total_nondef_fail_nodes != shape_categories_node["pred_arity_gt2"] + shape_categories_node["func_arity_gt2"] + shape_categories_node["fof_connective"] + shape_categories_node["fof_existential"] + shape_categories_node["fof_quantifier_body"] + shape_categories_node["fof_depth"] + shape_categories_node["width"]) {
        print "census: shape category total mismatch" > "/dev/stderr"
        bad = 1
    }
    ff_total = 0
    for (bucket in first_failure) ff_total += first_failure[bucket]
    if (ff_total != rows) {
        print "census: first-failure bucket total mismatch" > "/dev/stderr"
        bad = 1
    }
    if (total_special_leaves != total_special_matched + total_special_missing) {
        print "census: special leaf matched/missing total mismatch" > "/dev/stderr"
        bad = 1
    }
    for (key in ckeys) {
        if (d_rows_by_key[key] + 0 != p_def_rows[key] ||
            d_supported_by_key[key] + 0 != p_def_supported[key] ||
            d_fail_by_key[key] + 0 != p_def_fail[key] ||
            d_intro_by_key[key] + 0 != p_intro[key]) {
            print "definition_nodes: per-proof linkage mismatch for " key > "/dev/stderr"
            bad = 1
        }
        if (!(key in d_rows_by_key) && p_def_rows[key] != 0) {
            print "definition_nodes: missing proof " key > "/dev/stderr"
            bad = 1
        }
    }
    for (key in d_rows_by_key) {
        if (!(key in ckeys)) {
            print "definition_nodes: extra proof " key > "/dev/stderr"
            bad = 1
        }
    }
    if (bad) exit 1

    emit("cohort", "rows", rows, "rows")
    emit("cohort", "strict_verified_good", verdict["VerifiedGood"] + 0, "rows")
    emit("cohort", "strict_unknown", verdict["Unknown"] + 0, "rows")
    emit("cohort", "edition_casc_30", edition["casc-30"] + 0, "rows")
    emit("cohort", "edition_casc_j12", edition["casc-j12"] + 0, "rows")
    emit("cohort", "edition_casc_j13", edition["casc-j13"] + 0, "rows")
    emit("cohort", "division_feq", division["feq"] + 0, "rows")
    emit("cohort", "division_fne", division["fne"] + 0, "rows")
    emit("cohort", "division_ueq", division["ueq"] + 0, "rows")
    emit("cohort", "division_epu", division["epu"] + 0, "rows")
    emit("cohort", "division_icu", division["icu"] + 0, "rows")

    emit("proof_volume", "proof_bytes_total", total_proof_bytes, "bytes")
    emit("proof_volume", "proof_bytes_max", max_proof_bytes, "bytes")
    emit("proof_volume", "proof_bytes_gt_4mib", proof_bytes_gt_4mib, "rows")
    emit("proof_volume", "proof_bytes_gt_16mib", proof_bytes_gt_16mib, "rows")
    emit("proof_volume", "proof_bytes_gt_256mib", proof_bytes_gt_256mib, "rows")
    emit("proof_volume", "problem_bytes_total", total_problem_bytes, "bytes")
    emit("proof_volume", "problem_bytes_max", max_problem_bytes, "bytes")
    emit("proof_volume", "problem_bytes_gt_4mib", problem_bytes_gt_4mib, "rows")
    emit("proof_volume", "problem_bytes_gt_16mib", problem_bytes_gt_16mib, "rows")
    emit("proof_volume", "proof_nodes_total", total_nodes, "nodes")
    emit("proof_volume", "proof_nodes_max", max_nodes, "nodes")
    emit("proof_volume", "proof_nodes_gt_1000", nodes_gt_1000, "rows")
    emit("proof_volume", "proof_nodes_gt_10000", nodes_gt_10000, "rows")
    emit("proof_volume", "proof_logical_nodes_total", total_logical_nodes, "nodes")
    emit("proof_volume", "proof_fof_nodes_total", total_fof_nodes, "nodes")
    emit("proof_volume", "proof_cnf_nodes_total", total_cnf_nodes, "nodes")
    emit("proof_volume", "proof_other_dialect_nodes_total",
         total_other_dialect_nodes, "nodes")
    emit("proof_volume", "proof_type_nodes_total",
         total_type_nodes, "nodes")
    emit("proof_volume", "proof_premise_nodes_total", total_premise_nodes, "nodes")
    emit("proof_volume", "proof_conjecture_nodes_total", total_conjecture_nodes, "nodes")
    emit("proof_volume", "proof_definition_role_nodes_total", total_def_role_nodes, "nodes")
    emit("proof_volume", "proof_introduced_definition_nodes_total",
         total_intro_def_nodes, "nodes")
    emit("proof_volume", "proof_wire_min_words_proxy_total", total_proxy, "words")
    emit("proof_volume", "proof_wire_min_words_proxy_max", max_proxy, "words")
    emit("proof_volume", "proof_wire_min_words_proxy_gt_400k", proxy_gt_400k, "rows")
    emit("proof_volume", "combined_wire_min_words_proxy_gt_400k",
         combined_proxy_gt_400k, "rows")
    emit("proof_volume", "proof_supported_clause_words_total",
         total_supported_words, "words")

    emit("shape", "supported_nodes", total_supported, "nodes")
    emit("shape", "failing_nodes", total_shape_fail, "nodes")
    emit("shape", "failing_rows", shape_fail_rows, "rows")
    emit("shape", "nondefinition_failing_nodes", total_nondef_fail_nodes, "nodes")
    emit("shape", "nondefinition_failing_rows", nondef_fail_rows, "rows")
    emit("shape", "definition_failing_nodes", total_def_fail_nodes, "nodes")
    emit("shape", "definition_failing_rows", def_fail_rows, "rows")
    emit("shape", "definition_only_failing_rows", def_only_rows, "rows")
    emit("shape", "clean_rows", clean_rows, "rows")
    emit("shape", "definition_bearing_rows", def_problem_rows, "rows")

    split("pred_arity_gt2 func_arity_gt2 fof_connective fof_existential fof_quantifier_body fof_depth width",
          cat_names, " ")
    for (i = 1; i <= 7; i++) {
        c = cat_names[i]
        emit("shape_failure_category", c "_nodes", shape_categories_node[c] + 0, "nodes")
        emit("shape_failure_category", c "_rows", shape_categories_row[c] + 0, "rows")
    }

    emit("definitions", "nodes", d_rows, "nodes")
    emit("definitions", "problems", length(d_all_problems) + 0, "rows")
    # Number of distinct definition-bearing proofs is tracked directly from the
    # definition node table, independently of any shape bucket.
    emit("definitions", "introduced_nodes", d_intro_nodes, "nodes")
    emit("definitions", "nonintroduced_nodes", d_nonintro_nodes, "nodes")
    emit("definitions", "supported_nodes", d_supported_nodes, "nodes")
    emit("definitions", "supported_problems", length(d_supported_problems) + 0, "rows")
    emit("definitions", "failing_nodes", d_failing_nodes, "nodes")
    emit("definitions", "failing_problems", length(d_failing_problems) + 0, "rows")
    emit("definitions", "first_failure_definition_nodes", d_first_fail_def_nodes, "nodes")
    emit("definitions", "first_failure_definition_problems",
         length(d_first_fail_def_keys) + 0, "rows")
    emit("definitions", "declared_arity_gt2_nodes", d_arity_gt2_nodes, "nodes")
    emit("definitions", "declared_arity_gt2_problems", length(d_arity_gt2_problems) + 0, "rows")
    emit("definitions", "declared_arity_missing_nodes", d_missing_arity_nodes, "nodes")
    emit("definitions", "raw_problem_mention_nodes", d_raw_mention_nodes, "nodes")
    emit("definitions", "supported_input_mention_nodes",
         d_supported_input_mention_nodes, "nodes")
    emit("definitions", "skipped_clause_mention_nodes",
         d_skipped_clause_mention_nodes, "nodes")
    emit("definitions", "node_uses_defined_symbol", d_use_defined_nodes, "nodes")
    emit("definitions", "node_uses_numeric", d_use_numeric_nodes, "nodes")
    emit("definitions", "node_uses_distinct_object", d_use_distinct_object_nodes, "nodes")
    emit("definitions", "node_uses_distinct_pred", d_use_distinct_pred_nodes, "nodes")

    emit("problem", "total_formulas", total_problem_formulas, "formulas")
    emit("problem", "fof_formulas", total_problem_fof, "formulas")
    emit("problem", "cnf_formulas", total_problem_cnf, "formulas")
    emit("problem", "other_dialect_formulas", total_problem_other, "formulas")
    emit("problem", "type_formulas", total_problem_type, "formulas")
    emit("problem", "premise_formulas", total_problem_premise, "formulas")
    emit("problem", "conjecture_formulas", total_problem_conjecture, "formulas")
    emit("problem", "definition_role_formulas", total_problem_def_role, "formulas")
    emit("problem", "introduced_definition_formulas", total_problem_intro_def, "formulas")
    emit("problem", "duplicate_name_rows", duplicate_name_rows, "rows")
    emit("problem", "defined_atom_nodes", total_problem_defined_atom, "nodes")
    emit("problem", "defined_atom_rows", problem_defined_atom_rows, "rows")
    emit("problem", "defined_func_nodes", total_problem_defined_func, "nodes")
    emit("problem", "defined_func_rows", problem_defined_func_rows, "rows")
    emit("problem", "defined_symbol_nodes", total_problem_defined_nodes, "nodes")
    emit("problem", "defined_symbol_rows", problem_defined_rows, "rows")
    emit("problem", "distinct_pred_nodes", total_problem_distinct_pred_nodes, "nodes")
    emit("problem", "distinct_pred_rows", problem_distinct_pred_rows, "rows")
    emit("problem", "numeric_nodes", total_problem_numeric_nodes, "nodes")
    emit("problem", "numeric_rows", problem_numeric_rows, "rows")
    emit("problem", "system_nodes", total_problem_system_nodes, "nodes")
    emit("problem", "system_rows", problem_system_rows, "rows")
    emit("problem", "distinct_object_nodes", total_problem_distinct_object_nodes, "nodes")
    emit("problem", "distinct_object_rows", problem_distinct_object_rows, "rows")
    emit("problem", "any_semantic_rows", problem_any_semantic_rows, "rows")
    emit("problem", "raw_has_defined_rows", problem_raw_has_defined_rows, "rows")
    emit("problem", "raw_has_numeric_rows", problem_raw_has_numeric_rows, "rows")
    emit("problem", "raw_has_distinct_object_rows",
         problem_raw_has_distinct_object_rows, "rows")
    emit("problem", "raw_has_distinct_pred_rows",
         problem_raw_has_distinct_pred_rows, "rows")
    emit("problem", "raw_has_system_rows", problem_raw_has_system_rows, "rows")
    emit("problem", "fof_exists_nodes", total_problem_fof_exists, "nodes")
    emit("problem", "fof_impl_nodes", total_problem_fof_impl, "nodes")
    emit("problem", "fof_iff_nodes", total_problem_fof_iff, "nodes")
    emit("problem", "fof_true_false_nodes", total_problem_fof_true_false, "nodes")
    emit("problem", "clausify_formulas", total_problem_clausify, "formulas")
    emit("problem", "clausified_raw_clauses", total_clausified_raw, "clauses")
    emit("problem", "clausified_supported_clauses", total_clausified_supported, "clauses")
    emit("problem", "clausified_skipped_clauses", total_clausified_skipped, "clauses")
    emit("problem", "clausified_skip_predicate_reason_clauses",
         total_clausified_skip_pred, "clauses")
    emit("problem", "clausified_skip_function_reason_clauses",
         total_clausified_skip_func, "clauses")
    emit("problem", "clausified_skip_both_reasons_overlap_clauses",
         total_clausified_skip_pred + total_clausified_skip_func - total_clausified_skipped,
         "clauses")
    emit("problem", "clausified_zero_clause_formulas",
         total_clausified_zero, "formulas")
    emit("problem", "clausified_all_skipped_formulas",
         total_clausified_all_skipped, "formulas")
    emit("problem", "clausified_supported_words", total_clausified_words, "words")
    emit("problem", "cnf_premise_formulas", total_cnf_premise_formulas, "formulas")
    emit("problem", "cnf_premise_supported_clauses",
         total_cnf_premise_supported, "clauses")
    emit("problem", "cnf_premise_skipped_formulas",
         total_cnf_premise_skipped, "formulas")
    emit("problem", "derived_cnf_premise_supported_words",
         total_bridge_words - total_clausified_words, "words")
    emit("problem", "bridge_input_clauses", total_bridge_clauses, "clauses")
    emit("problem", "bridge_input_words", total_bridge_words, "words")
    emit("problem", "bridge_input_problems", bridge_nonzero_rows, "rows")
    emit("problem", "bridge_input_zero_rows", bridge_zero_rows, "rows")
    emit("problem", "bridge_input_words_gt_400k", bridge_words_gt_400k_rows, "rows")
    emit("problem", "bridge_input_words_max", max_bridge_words, "words")

    emit("special_leaves", "file_leaves", total_leaves, "leaves")
    emit("special_leaves", "special_leaves", total_special_leaves, "leaves")
    emit("special_leaves", "special_rows", rows_with_special_leaves, "rows")
    emit("special_leaves", "special_matched", total_special_matched, "leaves")
    emit("special_leaves", "special_raw_clauses", total_special_raw_clauses, "clauses")
    emit("special_leaves", "special_supported_clauses",
         total_special_supported_clauses, "clauses")
    emit("special_leaves", "special_skipped_predicate_clauses",
         total_special_skip_pred, "clauses")
    emit("special_leaves", "special_skipped_function_clauses",
         total_special_skip_func, "clauses")
    emit("special_leaves", "special_raw_zero_leaves",
         total_special_raw_zero, "leaves")
    emit("special_leaves", "special_missing_leaves",
         total_special_missing, "leaves")
    emit("special_leaves", "special_supported_gt0_leaves",
         total_special_supported_leaves, "leaves")
    emit("special_leaves", "special_supported_gt0_rows",
         rows_special_supported_gt0, "rows")
    emit("special_leaves", "special_raw_gt0_supported0_leaves",
         total_special_raw_unsupported_leaves, "leaves")
    emit("special_leaves", "rows_without_supported_special_leaf",
         no_supported_special_rows, "rows")
    emit("special_leaves", "rows_with_special_leaves_but_no_supported",
         rows_with_special_leaves - rows_special_supported_gt0, "rows")
    emit("special_leaves", "rows_with_no_special_leaves",
         rows_no_special_leaves, "rows")

    emit("semantic_gates", "proof_defined_atom_nodes", total_proof_defined_atom, "nodes")
    emit("semantic_gates", "proof_defined_func_nodes", total_proof_defined_func, "nodes")
    emit("semantic_gates", "proof_defined_symbol_nodes", total_proof_defined_symbol, "nodes")
    emit("semantic_gates", "proof_system_nodes", total_proof_system, "nodes")
    emit("semantic_gates", "proof_numeric_nodes", total_proof_numeric, "nodes")
    emit("semantic_gates", "proof_distinct_object_nodes",
         total_proof_distinct_object, "nodes")
    emit("semantic_gates", "proof_distinct_pred_nodes", total_proof_distinct_pred, "nodes")
    emit("semantic_gates", "proof_fof_sequent_nodes", total_proof_fof_sequent, "nodes")
    emit("semantic_gates", "proof_fof_other_connective_nodes",
         total_proof_fof_other_connective, "nodes")
    emit("semantic_gates", "proof_nondef_semantic_or_other_nodes",
         total_nondef_semantic_or_other, "nodes")
    emit("semantic_gates", "proof_unsupported_semantic_rows",
         proof_unsupported_semantic_rows, "rows")

    for (bucket in first_failure) {
        emit("first_failure", bucket, first_failure[bucket], "rows")
    }
}' "$census" "$defs" > "$tmp/summary.body"

{
    printf 'section\tmetric\tvalue\tunit\n'
    sort -t $'\t' -k1,1 -k2,2 "$tmp/summary.body"
} > "$out/summary.tsv"

# Histogram buckets. Every feature's buckets must account for all 503 rows.
awk -F '\t' '
function emit(feature, bucket, value) {
    printf "%s\t%s\t%d\n", feature, bucket, value
}
function v(name) {
    return $(h[name]) + 0
}
FILENAME == ARGV[1] {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) h[$i] = i
        next
    }
    rows++
    pb = v("proof_bytes")
    if (pb <= 4096) pb1++
    else if (pb <= 65536) pb2++
    else if (pb <= 1048576) pb3++
    else if (pb <= 4194304) pb4++
    else if (pb <= 16777216) pb5++
    else if (pb <= 67108864) pb6++
    else if (pb <= 268435456) pb7++
    else pb8++

    qb = v("problem_bytes")
    if (qb <= 4096) qb1++
    else if (qb <= 65536) qb2++
    else if (qb <= 1048576) qb3++
    else if (qb <= 4194304) qb4++
    else if (qb <= 16777216) qb5++
    else if (qb <= 67108864) qb6++
    else if (qb <= 268435456) qb7++
    else qb8++

    pn = v("proof_nodes")
    if (pn <= 100) pn1++
    else if (pn <= 1000) pn2++
    else if (pn <= 10000) pn3++
    else if (pn <= 100000) pn4++
    else pn5++

    pw = v("proof_wire_min_words_proxy")
    if (pw <= 10000) pw1++
    else if (pw <= 100000) pw2++
    else if (pw <= 400000) pw3++
    else pw4++

    bc = v("problem_bridge_input_clauses")
    if (bc == 0) bc1++
    else if (bc <= 10) bc2++
    else if (bc <= 100) bc3++
    else if (bc <= 1000) bc4++
    else if (bc <= 10000) bc5++
    else bc6++

    bw = v("problem_bridge_input_words")
    if (bw <= 1000) bw1++
    else if (bw <= 10000) bw2++
    else if (bw <= 100000) bw3++
    else if (bw <= 400000) bw4++
    else bw5++
    next
}
END {
    if (rows != 503) {
        print "histograms: expected 503 rows, got " rows > "/dev/stderr"
        exit 1
    }
    if (pb1 + pb2 + pb3 + pb4 + pb5 + pb6 + pb7 + pb8 != rows ||
        qb1 + qb2 + qb3 + qb4 + qb5 + qb6 + qb7 + qb8 != rows ||
        pn1 + pn2 + pn3 + pn4 + pn5 != rows ||
        pw1 + pw2 + pw3 + pw4 != rows ||
        bc1 + bc2 + bc3 + bc4 + bc5 + bc6 != rows ||
        bw1 + bw2 + bw3 + bw4 + bw5 != rows) {
        print "histograms: bucket sum mismatch" > "/dev/stderr"
        exit 1
    }
    emit("proof_bytes", "<=4KiB", pb1)
    emit("proof_bytes", ">4KiB..<=64KiB", pb2)
    emit("proof_bytes", ">64KiB..<=1MiB", pb3)
    emit("proof_bytes", ">1MiB..<=4MiB", pb4)
    emit("proof_bytes", ">4MiB..<=16MiB", pb5)
    emit("proof_bytes", ">16MiB..<=64MiB", pb6)
    emit("proof_bytes", ">64MiB..<=256MiB", pb7)
    emit("proof_bytes", ">256MiB", pb8)

    emit("problem_bytes", "<=4KiB", qb1)
    emit("problem_bytes", ">4KiB..<=64KiB", qb2)
    emit("problem_bytes", ">64KiB..<=1MiB", qb3)
    emit("problem_bytes", ">1MiB..<=4MiB", qb4)
    emit("problem_bytes", ">4MiB..<=16MiB", qb5)
    emit("problem_bytes", ">16MiB..<=64MiB", qb6)
    emit("problem_bytes", ">64MiB..<=256MiB", qb7)
    emit("problem_bytes", ">256MiB", qb8)

    emit("proof_nodes", "<=100", pn1)
    emit("proof_nodes", "101..1000", pn2)
    emit("proof_nodes", "1001..10000", pn3)
    emit("proof_nodes", "10001..100000", pn4)
    emit("proof_nodes", ">100000", pn5)

    emit("proof_wire_min_words_proxy", "0..10000", pw1)
    emit("proof_wire_min_words_proxy", "10001..100000", pw2)
    emit("proof_wire_min_words_proxy", "100001..400000", pw3)
    emit("proof_wire_min_words_proxy", ">400000", pw4)

    emit("problem_bridge_input_clauses", "0", bc1)
    emit("problem_bridge_input_clauses", "1..10", bc2)
    emit("problem_bridge_input_clauses", "11..100", bc3)
    emit("problem_bridge_input_clauses", "101..1000", bc4)
    emit("problem_bridge_input_clauses", "1001..10000", bc5)
    emit("problem_bridge_input_clauses", ">10000", bc6)

    emit("problem_bridge_input_words", "0..1000", bw1)
    emit("problem_bridge_input_words", "1001..10000", bw2)
    emit("problem_bridge_input_words", "10001..100000", bw3)
    emit("problem_bridge_input_words", "100001..400000", bw4)
    emit("problem_bridge_input_words", ">400000", bw5)
}' "$census" > "$tmp/histograms.body"

{
    printf 'feature\tbucket\trows\n'
    cat "$tmp/histograms.body"
} > "$out/histograms.tsv"

# Exact row-bucket decomposition:
#   E = any nondefinition predicate/function arity classifier failure
#   F = any nondefinition FOF shape failure including depth
#   W = nondefinition clause-width failure
#   D = any failing definition formula
awk -F '\t' '
function v(name) {
    return $(h[name]) + 0
}
FILENAME == ARGV[1] {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) h[$i] = i
        next
    }
    rows++
    e = v("proof_nondef_fail_pred_arity") + v("proof_nondef_fail_func_arity") > 0
    f = v("proof_nondef_fail_fof_connective") + v("proof_nondef_fail_fof_existential") + v("proof_nondef_fail_fof_sequent") + v("proof_nondef_fail_fof_quantifier_body") + v("proof_nondef_fail_fof_defined_system_atom") + v("proof_nondef_fail_fof_truth") + v("proof_nondef_fail_fof_var") + v("proof_nondef_fail_fof_depth") > 0
    w = v("proof_nondef_fail_width") > 0
    d = v("proof_def_shape_fail_rows") > 0
    combo = (e ? "E" : "") (f ? "F" : "") (w ? "W" : "") (d ? "D" : "")
    if (combo == "") combo = "none"
    known[combo] = 1
    count[combo]++
    if (v("proof_wire_min_words_proxy") <= 400000) lo[combo]++
    else hi[combo]++
    if (v("problem_bridge_input_clauses") == 0) zero[combo]++
    if (v("proof_wire_min_words_proxy") + v("problem_bridge_input_words") > 400000) combined[combo]++
    next
}
END {
    split("none E ED EF EFD EFWD F FD FWD W", order, " ")
    total = 0
    for (i = 1; i <= 10; i++) {
        combo = order[i]
        total += count[combo] + 0
        printf "%s\t%d\t%d\t%d\t%d\t%d\n",
            combo,
            count[combo] + 0,
            lo[combo] + 0,
            hi[combo] + 0,
            zero[combo] + 0,
            combined[combo] + 0
    }
    if (total != rows || rows != 503) {
        print "feature_overlaps: bucket sum mismatch" > "/dev/stderr"
        exit 1
    }
    for (combo in known) {
        matched = 0
        for (i = 1; i <= 10; i++) {
            if (order[i] == combo) matched = 1
        }
        if (!matched) {
            print "feature_overlaps: unknown combination " combo > "/dev/stderr"
            exit 1
        }
    }
}' "$census" > "$tmp/feature_overlaps.body"

{
    printf 'shape_combination\trows\tproof_wire_proxy_le_400k\tproof_wire_proxy_gt_400k\tproblem_bridge_zero\tcombined_wire_proxy_gt_400k\n'
    cat "$tmp/feature_overlaps.body"
} > "$out/feature_overlaps.tsv"

# Definition-node summary grouped by definition shape/head/kind/support.
awk -F '\t' '
function dv(name) {
    return $(dh[name]) + 0
}
FILENAME == ARGV[1] {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) dh[$i] = i
        next
    }
    rows++
    key = $1 SUBSEP $2 SUBSEP $3
    group = $(dh["definition_shape"]) SUBSEP $(dh["head_kind"]) SUBSEP $(dh["shape_supported"]) SUBSEP $(dh["shape_category"])
    nodes[group]++
    problems[group SUBSEP key] = 1
    introduced[group] += dv("introduced_definition")
    if ($(dh["declared_arity"]) != "none" && $(dh["declared_arity"]) + 0 > 2) {
        arity_gt2[group]++
        arity_gt2_problems[group SUBSEP key] = 1
    }
    raw[group] += dv("raw_problem_mentions")
    supported_mentions[group] += dv("supported_input_mentions")
    skipped[group] += dv("skipped_clause_mentions")
    first_fail[group] += dv("first_failure_is_definition")
    next
}
END {
    if (rows != 4021) {
        print "definition_nodes_summary: expected 4021 rows, got " rows > "/dev/stderr"
        exit 1
    }
    for (group in nodes) {
        np = 0
        for (pk in problems) {
            split(pk, parts, SUBSEP)
            if (parts[1] SUBSEP parts[2] SUBSEP parts[3] SUBSEP parts[4] == group) np++
        }
        ap = 0
        for (pk in arity_gt2_problems) {
            split(pk, parts, SUBSEP)
            if (parts[1] SUBSEP parts[2] SUBSEP parts[3] SUBSEP parts[4] == group) ap++
        }
        split(group, g, SUBSEP)
        printf "%s\t%s\t%s\t%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n",
            g[1], g[2], g[3], g[4],
            nodes[group], np, introduced[group] + 0,
            arity_gt2[group] + 0, ap,
            raw[group] + 0, supported_mentions[group] + 0,
            skipped[group] + 0, first_fail[group] + 0
    }
}' "$defs" | sort -t $'\t' -k1,1 -k2,2 -k3,3 -k4,4 > "$tmp/definition_nodes_summary.body"

{
    printf 'definition_shape\thead_kind\tshape_supported\tshape_category\tnodes\tproblems\tintroduced_nodes\tdeclared_arity_gt2_nodes\tdeclared_arity_gt2_problems\traw_problem_mention_nodes\tsupported_input_mention_nodes\tskipped_clause_mention_nodes\tfirst_failure_definition_nodes\n'
    cat "$tmp/definition_nodes_summary.body"
} > "$out/definition_nodes_summary.tsv"

# Coarse static projections. Every scenario requires proof-side semantic and
# other unsupported gates to remain zero. The columns relax_pred_arity through
# relax_definition_shape identify which nondefinition shape gate is treated as
# open; eligible_rows is only a static shape screen, not a certification claim.
# No claim is made that an actual Verus replay would accept these rows.
awk -F '\t' '
function v(name) {
    return $(h[name]) + 0
}
function semantic_or_other_failure() {
    if (v("proof_nondef_fail_interpreted_term") + v("proof_nondef_fail_cnf_atom") + v("proof_nondef_fail_non_fof_cnf") + v("proof_nondef_fail_other") > 0) return 1
    if (v("proof_nodes_defined_atom") + v("proof_nodes_defined_func") + v("proof_nodes_defined_symbol") + v("proof_nodes_system") + v("proof_nodes_numeric") + v("proof_nodes_distinct_object") + v("proof_nodes_distinct_pred") > 0) return 1
    if (v("proof_nodes_fof_sequent") + v("proof_nodes_fof_other_connective") + v("proof_nondef_fail_fof_sequent") + v("proof_nondef_fail_fof_defined_system_atom") + v("proof_nondef_fail_fof_truth") + v("proof_nondef_fail_fof_var") > 0) return 1
    if (v("proof_other_dialect_nodes") + v("proof_type_nodes") > 0) return 1
    return 0
}
function pass(ap, af, ao, ad, aw, adf) {
    if (semantic_or_other_failure()) return 0
    if (!ap && v("proof_nondef_fail_pred_arity") > 0) return 0
    if (!af && v("proof_nondef_fail_func_arity") > 0) return 0
    if (!ao && (v("proof_nondef_fail_fof_connective") + v("proof_nondef_fail_fof_existential") + v("proof_nondef_fail_fof_quantifier_body")) > 0) return 0
    if (!ad && v("proof_nondef_fail_fof_depth") > 0) return 0
    if (!aw && v("proof_nondef_fail_width") > 0) return 0
    if (!adf && v("proof_def_shape_fail_rows") > 0) return 0
    return 1
}
BEGIN {
    ns = 14
    name[1] = "shape_clean_current"
    ap[1] = 0; af[1] = 0; ao[1] = 0; ad[1] = 0; aw[1] = 0; adf[1] = 0
    name[2] = "pred_arity_only"
    ap[2] = 1; af[2] = 0; ao[2] = 0; ad[2] = 0; aw[2] = 0; adf[2] = 0
    name[3] = "func_arity_only"
    ap[3] = 0; af[3] = 1; ao[3] = 0; ad[3] = 0; aw[3] = 0; adf[3] = 0
    name[4] = "both_arity"
    ap[4] = 1; af[4] = 1; ao[4] = 0; ad[4] = 0; aw[4] = 0; adf[4] = 0
    name[5] = "fof_shape_only"
    ap[5] = 0; af[5] = 0; ao[5] = 1; ad[5] = 0; aw[5] = 0; adf[5] = 0
    name[6] = "fof_depth_only"
    ap[6] = 0; af[6] = 0; ao[6] = 0; ad[6] = 1; aw[6] = 0; adf[6] = 0
    name[7] = "width_only"
    ap[7] = 0; af[7] = 0; ao[7] = 0; ad[7] = 0; aw[7] = 1; adf[7] = 0
    name[8] = "definition_shape_only"
    ap[8] = 0; af[8] = 0; ao[8] = 0; ad[8] = 0; aw[8] = 0; adf[8] = 1
    name[9] = "both_arity_plus_fof_shape"
    ap[9] = 1; af[9] = 1; ao[9] = 1; ad[9] = 0; aw[9] = 0; adf[9] = 0
    name[10] = "both_arity_plus_fof_shape_depth"
    ap[10] = 1; af[10] = 1; ao[10] = 1; ad[10] = 1; aw[10] = 0; adf[10] = 0
    name[11] = "both_arity_fof_shape_width"
    ap[11] = 1; af[11] = 1; ao[11] = 1; ad[11] = 0; aw[11] = 1; adf[11] = 0
    name[12] = "both_arity_fof_shape_depth_width"
    ap[12] = 1; af[12] = 1; ao[12] = 1; ad[12] = 1; aw[12] = 1; adf[12] = 0
    name[13] = "arity_fof_shape_width_def"
    ap[13] = 1; af[13] = 1; ao[13] = 1; ad[13] = 0; aw[13] = 1; adf[13] = 1
    name[14] = "all_syntactic_incl_depth"
    ap[14] = 1; af[14] = 1; ao[14] = 1; ad[14] = 1; aw[14] = 1; adf[14] = 1
}
FILENAME == ARGV[1] {
    if (FNR == 1) {
        for (i = 1; i <= NF; i++) h[$i] = i
        next
    }
    rows++
    for (i = 1; i <= ns; i++) {
        if (pass(ap[i], af[i], ao[i], ad[i], aw[i], adf[i])) {
            eligible[i]++
            if (v("proof_wire_min_words_proxy") <= 400000) lo[i]++
            else hi[i]++
            if (v("problem_bridge_input_clauses") == 0) zero[i]++
            if (v("proof_wire_min_words_proxy") + v("problem_bridge_input_words") > 400000) combined[i]++
            if (v("problem_nodes_defined_atom") + v("problem_nodes_defined_func") + v("problem_nodes_defined_symbol") + v("problem_nodes_distinct_pred") + v("problem_nodes_numeric") + v("problem_nodes_system") + v("problem_nodes_distinct_object") + v("problem_raw_has_defined") + v("problem_raw_has_numeric") + v("problem_raw_has_distinct_object") + v("problem_raw_has_distinct_pred") + v("problem_raw_has_system") > 0) problem_semantic[i]++
        }
    }
    next
}
END {
    if (rows != 503) {
        print "projections: expected 503 rows, got " rows > "/dev/stderr"
        exit 1
    }
    base = eligible[1] + 0
    for (i = 1; i <= ns; i++) {
        total = lo[i] + 0 + hi[i] + 0
        if (total != eligible[i]) {
            print "projections: wire split mismatch for " name[i] > "/dev/stderr"
            exit 1
        }
        printf "%s\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\t%d\n",
            name[i], ap[i], af[i], ao[i], ad[i], aw[i], adf[i],
            eligible[i] + 0, eligible[i] + 0 - base,
            lo[i] + 0, hi[i] + 0, zero[i] + 0, combined[i] + 0,
            problem_semantic[i] + 0
    }
}' "$census" > "$tmp/projections.body"

{
    printf 'scenario\trelax_pred_arity\trelax_func_arity\trelax_fof_non_depth_shape\trelax_fof_depth\trelax_width\trelax_definition_shape\teligible_rows\tdelta_vs_current\tproof_wire_proxy_le_400k\tproof_wire_proxy_gt_400k\tproblem_bridge_zero\tcombined_wire_proxy_gt_400k\tproblem_side_semantic_rows\n'
    cat "$tmp/projections.body"
} > "$out/projections.tsv"

# Publish only after every validation and table generation has succeeded.
for name in summary.tsv histograms.tsv feature_overlaps.tsv definition_nodes_summary.tsv projections.tsv; do
    cp "$out/$name" "$tmp/$name.final"
    mv -f "$tmp/$name.final" "$artifact_dir/$name"
done

echo "regenerate: wrote summary.tsv histograms.tsv feature_overlaps.tsv definition_nodes_summary.tsv projections.tsv"
