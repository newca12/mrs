#!/usr/bin/env bash
# Regenerate the derived bridge TCB tables from the census artifacts.
#
# Inputs (committed in this directory and its sibling V27 result directory):
#   cohort.tsv           389-row V27 certified-DAG cohort
#   census.tsv           per-proof features (389 rows)
#   ../verus-release-20261224-recorded-reflexive-demod/audit-v27.tsv
#
# Outputs (replaced atomically after all validation passes):
#   summary.tsv
#   distributions.tsv
#
# Only POSIX shell, awk, and sort are used. This script does not certify any
# proof; it only summarizes and derives static and request diagnostic measurements.

set -euo pipefail
export LC_ALL=C

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$here/../../.." && pwd)"
artifact_dir="$here"

cohort="$artifact_dir/cohort.tsv"
census="$artifact_dir/census.tsv"
audit="$repo_root/docs/results/verus-release-20261224-recorded-reflexive-demod/audit-v27.tsv"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/bridge-tcb.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
out="$tmp/out"
mkdir -p "$out"

for path in "$cohort" "$census" "$audit"; do
    if [[ ! -f "$path" ]]; then
        echo "regenerate: missing input: $path" >&2
        exit 1
    fi
done

# Reproduce cohort.tsv exactly from the committed V27 audit.
awk -F '\t' -v OFS='\t' '
BEGIN {
    print "edition", "division", "problem", "strict_verdict", "formal_status", "audit_detail", "checked_nodes", "elapsed_ms", "proof_nodes", "proof_bytes"
}
$4 == "VerifiedGood" && $5 == "certified_dag_ir" {
    print $1, $2, $3, $4, $5, $6, $7, $8, $9, $10
}' "$audit" > "$tmp/cohort.expected.tsv"

if ! cmp -s "$tmp/cohort.expected.tsv" "$cohort"; then
    echo "regenerate: cohort.tsv does not match the V27 audit selection" >&2
    diff -u "$tmp/cohort.expected.tsv" "$cohort" >&2 || true
    exit 1
fi

# Cross-check cohort against census.tsv: identical keys, exact header, 389 rows.
awk -F '\t' '
FILENAME == ARGV[1] {
    if (FNR == 1) {
        if ($0 != "edition\tdivision\tproblem\tstrict_verdict\tformal_status\taudit_detail\tchecked_nodes\telapsed_ms\tproof_nodes\tproof_bytes") {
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
    if (crows != 389 || nrows != 389) {
        print "cohort/census: expected 389 rows each, got " crows " / " nrows > "/dev/stderr"
        bad = 1
    }
    if (bad) exit 1
}' "$cohort" "$census"

# Generate summary.tsv
awk -F '\t' -v OFS='\t' '
function emit(sec, met, val, un) {
    print sec, met, val, un
}
BEGIN {
    print "section", "metric", "value", "unit"
}
FILENAME ~ /cohort.tsv$/ {
    if (FNR == 1) next
    c_rows++
    c_ed[$1]++
    c_div[$2]++
    c_strict[$4]++
    c_formal[$5]++
    next
}
FILENAME ~ /census.tsv$/ {
    if (FNR == 1) {
        for (i=1; i<=NF; i++) col[$i] = i
        next
    }
    rows++
    status = $(col["census_status"])
    c_status[status]++
    
    pb = $(col["proof_bytes"]) + 0
    qb = $(col["problem_bytes"]) + 0
    pf = $(col["proof_formulas"]) + 0
    fof = $(col["proof_fof_formulas"]) + 0
    cnf = $(col["proof_cnf_formulas"]) + 0
    oth = $(col["proof_other_formulas"]) + 0
    typ = $(col["proof_type_formulas"]) + 0
    ann = $(col["annotated_formulas"]) + 0
    inf_s = $(col["inference_source_formulas"]) + 0
    inf_r = $(col["inference_rule_formulas"]) + 0
    ill_p = $(col["parent_refs_illformed_formulas"]) + 0
    fil_s = $(col["file_source_formulas"]) + 0
    st_ann = $(col["status_annotations"]) + 0
    new_sym = $(col["new_symbols_annotations"]) + 0
    av_ctx = $(col["avatar_context_annotations"]) + 0
    av_spl = $(col["avatar_split_annotations"]) + 0
    av_cmp = $(col["avatar_component_annotations"]) + 0
    av_brn = $(col["avatar_branch_annotations"]) + 0
    av_sat = $(col["avatar_sat_annotations"]) + 0
    sat_bck = $(col["sat_backed_annotations"]) + 0
    dem_ann = $(col["demodulation_steps_annotations"]) + 0
    dem_stp = $(col["demodulation_steps_total"]) + 0
    ac_wit = $(col["ac_witness_annotations"]) + 0
    skol = $(col["skolemize_annotations"]) + 0
    intro_s = $(col["introduced_source_formulas"]) + 0
    intro_d = $(col["introduced_definition_formulas"]) + 0
    oth_s = $(col["other_source_formulas"]) + 0

    tot_pb += pb; if (pb > max_pb) max_pb = pb
    tot_qb += qb; if (qb > max_qb) max_qb = qb
    tot_pf += pf; if (pf > max_pf) max_pf = pf
    tot_fof += fof; tot_cnf += cnf; tot_oth += oth; tot_typ += typ
    tot_ann += ann; tot_inf_s += inf_s; tot_inf_r += inf_r; tot_ill_p += ill_p
    tot_fil_s += fil_s; tot_st_ann += st_ann; tot_new_sym += new_sym
    tot_av_ctx += av_ctx; tot_av_spl += av_spl; tot_av_cmp += av_cmp
    tot_av_brn += av_brn; tot_av_sat += av_sat; tot_sat_bck += sat_bck
    tot_dem_ann += dem_ann; tot_dem_stp += dem_stp; tot_ac_wit += ac_wit
    tot_skol += skol; tot_intro_s += intro_s; tot_intro_d += intro_d; tot_oth_s += oth_s

    r_dem += $(col["rule_demodulation"]) + 0
    r_res += $(col["rule_resolution"]) + 0
    r_sup += $(col["rule_superposition"]) + 0
    r_eqr += $(col["rule_equality_resolution"]) + 0
    r_fac += $(col["rule_factoring"]) + 0
    r_eqf += $(col["rule_equality_factoring"]) + 0
    r_sub += $(col["rule_subsumption_resolution"]) + 0
    r_cnf += $(col["rule_cnf_transformation"]) + 0
    r_nnf += $(col["rule_fof_nnf_transformation"]) + 0
    r_skl += $(col["rule_skolemisation"]) + 0
    r_neg += $(col["rule_negated_conjecture"]) + 0
    r_ass += $(col["rule_assume_negation"]) + 0
    r_aspl += $(col["rule_avatar_split"]) + 0
    r_acmp += $(col["rule_avatar_component"]) + 0
    r_abrn += $(col["rule_avatar_branch"]) + 0
    r_asat += $(col["rule_avatar_sat"]) + 0
    r_asb += $(col["rule_sat_backed"]) + 0
    r_acsup += $(col["rule_ac_superposition"]) + 0
    r_acres += $(col["rule_ac_resolution"]) + 0
    r_acn += $(col["rule_ac_normalization"]) + 0
    r_def += $(col["rule_definition_renaming"]) + 0
    r_cnd += $(col["rule_condensation"]) + 0
    r_gt += $(col["rule_goal_transformation"]) + 0
    r_oth += $(col["rule_other"]) + 0

    if (dem_ann > 0) proofs_dem++
    if (intro_d > 0) proofs_def++
    if ($(col["rule_ac_superposition"]) > 0) proofs_acsup++
    if ($(col["rule_ac_normalization"]) > 0) proofs_acnorm++
    if (av_sat > 0) proofs_avatar++
    if ($(col["rule_definition_renaming"]) > 0) proofs_defrename++
    if ($(col["rule_condensation"]) > 0) proofs_condensation++
}
END {
    emit("cohort", "total_proofs", rows, "proofs")
    emit("cohort", "edition_casc_30", c_ed["casc-30"], "proofs")
    emit("cohort", "edition_casc_j12", c_ed["casc-j12"], "proofs")
    emit("cohort", "edition_casc_j13", c_ed["casc-j13"], "proofs")
    emit("cohort", "division_epu", c_div["epu"], "proofs")
    emit("cohort", "division_feq", c_div["feq"], "proofs")
    emit("cohort", "division_fne", c_div["fne"], "proofs")
    emit("cohort", "division_icu", c_div["icu"], "proofs")
    emit("cohort", "division_ueq", c_div["ueq"], "proofs")
    emit("cohort", "strict_verified_good", c_strict["VerifiedGood"], "proofs")
    emit("cohort", "formal_certified_dag_ir", c_formal["certified_dag_ir"], "proofs")
    emit("cohort", "census_measured", c_status["measured"], "proofs")
    emit("cohort", "census_unmeasured", c_status["unmeasured"] + 0, "proofs")

    emit("proof_volume", "total_proof_bytes", tot_pb, "bytes")
    emit("proof_volume", "max_proof_bytes", max_pb, "bytes")
    emit("proof_volume", "total_problem_bytes", tot_qb, "bytes")
    emit("proof_volume", "max_problem_bytes", max_qb, "bytes")
    emit("proof_volume", "total_proof_formulas", tot_pf, "formulas")
    emit("proof_volume", "max_proof_formulas", max_pf, "formulas")
    emit("proof_volume", "proof_fof_formulas", tot_fof, "formulas")
    emit("proof_volume", "proof_cnf_formulas", tot_cnf, "formulas")
    emit("proof_volume", "proof_other_dialect_formulas", tot_oth, "formulas")
    emit("proof_volume", "proof_type_formulas", tot_typ, "formulas")

    emit("annotation_sources", "inference_source_formulas", tot_inf_s, "formulas")
    emit("annotation_sources", "file_source_formulas", tot_fil_s, "formulas")
    emit("annotation_sources", "introduced_source_formulas", tot_intro_s, "formulas")
    emit("annotation_sources", "introduced_definition_formulas", tot_intro_d, "formulas")
    emit("annotation_sources", "other_source_formulas", tot_oth_s, "formulas")
    emit("annotation_sources", "parent_refs_illformed_formulas", tot_ill_p, "formulas")

    emit("producer_features", "status_annotations", tot_st_ann, "annotations")
    emit("producer_features", "demodulation_steps_annotations", tot_dem_ann, "annotations")
    emit("producer_features", "demodulation_steps_total", tot_dem_stp, "steps")
    emit("producer_features", "avatar_split_annotations", tot_av_spl, "annotations")
    emit("producer_features", "avatar_component_annotations", tot_av_cmp, "annotations")
    emit("producer_features", "avatar_branch_annotations", tot_av_brn, "annotations")
    emit("producer_features", "avatar_sat_annotations", tot_av_sat, "annotations")
    emit("producer_features", "sat_backed_annotations", tot_sat_bck, "annotations")
    emit("producer_features", "ac_witness_annotations", tot_ac_wit, "annotations")
    emit("producer_features", "skolemize_annotations", tot_skol, "annotations")
    emit("producer_features", "new_symbols_annotations", tot_new_sym, "annotations")

    emit("rules", "demodulation", r_dem, "inferences")
    emit("rules", "ac_superposition", r_acsup, "inferences")
    emit("rules", "superposition", r_sup, "inferences")
    emit("rules", "resolution", r_res, "inferences")
    emit("rules", "ac_normalization", r_acn, "inferences")
    emit("rules", "avatar_split_clause", r_aspl, "inferences")
    emit("rules", "cnf_transformation", r_cnf, "inferences")
    emit("rules", "skolemisation", r_skl, "inferences")
    emit("rules", "fof_nnf_transformation", r_nnf, "inferences")
    emit("rules", "subsumption_resolution", r_sub, "inferences")
    emit("rules", "goal_transformation", r_gt, "inferences")
    emit("rules", "equality_resolution", r_eqr, "inferences")
    emit("rules", "avatar_component_clause", r_acmp, "inferences")
    emit("rules", "negated_conjecture", r_neg, "inferences")
    emit("rules", "avatar_branch_refutation", r_abrn, "inferences")
    emit("rules", "definition_renaming", r_def, "inferences")
    emit("rules", "condensation", r_cnd, "inferences")
    emit("rules", "avatar_sat_refutation", r_asat, "inferences")
    emit("rules", "factoring", r_fac, "inferences")
    emit("rules", "equality_factoring", r_eqf, "inferences")
    emit("rules", "assume_negation", r_ass, "inferences")
    emit("rules", "sat_backed_refutation", r_asb, "inferences")
    emit("rules", "ac_resolution", r_acres, "inferences")
    emit("rules", "other", r_oth, "inferences")

    emit("proof_incidence", "proofs_using_demodulation_steps", proofs_dem, "proofs")
    emit("proof_incidence", "proofs_using_introduced_definitions", proofs_def, "proofs")
    emit("proof_incidence", "proofs_using_ac_superposition", proofs_acsup, "proofs")
    emit("proof_incidence", "proofs_using_ac_normalization", proofs_acnorm, "proofs")
    emit("proof_incidence", "proofs_using_avatar", proofs_avatar, "proofs")
    emit("proof_incidence", "proofs_using_definition_renaming", proofs_defrename, "proofs")
    emit("proof_incidence", "proofs_using_condensation", proofs_condensation, "proofs")
}' "$cohort" "$census" > "$out/summary.tsv"

# Generate distributions.tsv
awk -F '\t' -v OFS='\t' '
function sort_arr(a, n,   i, j, t) {
    for (i=1; i<=n; i++) {
        for (j=i+1; j<=n; j++) {
            if (a[j] < a[i]) {
                t = a[i]; a[i] = a[j]; a[j] = t;
            }
        }
    }
}
function pct(a, n, p) {
    idx = int((n * p + 99) / 100)
    return a[idx]
}
function emit_quantiles(metric, a, n, unit,   i, sum, mean) {
    sort_arr(a, n)
    sum = 0
    for (i=1; i<=n; i++) sum += a[i]
    mean = sum / n
    print "quantile", metric, "min", a[1], unit
    print "quantile", metric, "p25", pct(a, n, 25), unit
    print "quantile", metric, "p50", pct(a, n, 50), unit
    print "quantile", metric, "p75", pct(a, n, 75), unit
    print "quantile", metric, "p90", pct(a, n, 90), unit
    print "quantile", metric, "max", a[n], unit
    printf "quantile\t%s\tmean\t%.2f\t%s\n", metric, mean, unit
    print "quantile", metric, "sum", sum, unit
}
BEGIN {
    print "type", "dimension", "bucket", "count", "unit"
}
FILENAME ~ /cohort.tsv$/ {
    if (FNR == 1) next
    n++
    cn[n] = $7 + 0
    em[n] = $8 + 0
    pn[n] = $9 + 0
    pb[n] = $10 + 0
    next
}
FILENAME ~ /census.tsv$/ {
    if (FNR == 1) {
        for (i=1; i<=NF; i++) col[$i] = i
        next
    }
    m++
    qb[m] = $(col["problem_bytes"]) + 0
    ds[m] = $(col["demodulation_steps_total"]) + 0
    next
}
END {
    emit_quantiles("checked_nodes", cn, n, "nodes")
    emit_quantiles("elapsed_ms", em, n, "ms")
    emit_quantiles("proof_nodes", pn, n, "nodes")
    emit_quantiles("proof_bytes", pb, n, "bytes")
    emit_quantiles("problem_bytes", qb, m, "bytes")
    emit_quantiles("demodulation_steps", ds, m, "steps")

    for (i=1; i<=n; i++) {
        c = cn[i]
        if (c <= 10) ch10++; else if (c <= 100) ch100++; else if (c <= 500) ch500++; else if (c <= 1000) ch1000++; else chgt1000++;

        e = em[i]
        if (e <= 500) eh500++; else if (e <= 2000) eh2000++; else if (e <= 10000) eh10000++; else if (e <= 60000) eh60000++; else if (e <= 120000) eh120000++; else ehgt120000++;

        p = pn[i]
        if (p <= 10) ph10++; else if (p <= 100) ph100++; else if (p <= 1000) ph1000++; else phgt1000++;

        b = pb[i]
        if (b <= 4096) bh4096++; else if (b <= 65536) bh65536++; else if (b <= 1048576) bh1m++; else bhgt1m++;
    }

    print "histogram", "checked_nodes", "<=10", ch10, "proofs"
    print "histogram", "checked_nodes", "11-100", ch100, "proofs"
    print "histogram", "checked_nodes", "101-500", ch500, "proofs"
    print "histogram", "checked_nodes", "501-1000", ch1000, "proofs"
    print "histogram", "checked_nodes", ">1000", chgt1000, "proofs"

    print "histogram", "elapsed_ms", "<=500", eh500, "proofs"
    print "histogram", "elapsed_ms", "501-2000", eh2000, "proofs"
    print "histogram", "elapsed_ms", "2001-10000", eh10000, "proofs"
    print "histogram", "elapsed_ms", "10001-60000", eh60000, "proofs"
    print "histogram", "elapsed_ms", "60001-120000", eh120000 + 0, "proofs"
    print "histogram", "elapsed_ms", ">120000", ehgt120000, "proofs"

    print "histogram", "proof_nodes", "<=10", ph10, "proofs"
    print "histogram", "proof_nodes", "11-100", ph100, "proofs"
    print "histogram", "proof_nodes", "101-1000", ph1000, "proofs"
    print "histogram", "proof_nodes", ">1000", phgt1000, "proofs"

    print "histogram", "proof_bytes", "<=4096", bh4096, "proofs"
    print "histogram", "proof_bytes", "4097-65536", bh65536, "proofs"
    print "histogram", "proof_bytes", "65537-1048576", bh1m, "proofs"
    print "histogram", "proof_bytes", ">1048576", bhgt1m + 0, "proofs"
}' "$cohort" "$census" > "$out/distributions.tsv"

# Atomically replace outputs
mv "$out/summary.tsv" "$artifact_dir/summary.tsv"
mv "$out/distributions.tsv" "$artifact_dir/distributions.tsv"
echo "regenerate: summary.tsv and distributions.tsv successfully updated"
