#!/usr/bin/env bash
# Rebuild exact identities for the named archived proof/problem cases.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
manifest="$out/case_manifest.tsv"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
latest_audit="$root/docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv"

printf 'case_id\tedition\tdivision\tproblem\tproof_path\tproblem_path\tproof_bytes\tproblem_bytes\tproof_sha256\tproblem_sha256\tlatest_strict\tlatest_formal\n' \
    > "$out/case_source_identities.tsv"

while IFS=$'\t' read -r case_id edition division problem regime recorded_strict recorded_formal; do
    [[ "$case_id" == "case_id" ]] && continue
    proof="$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec/$division/$problem.s"
    problem_path="$archive_root/problems/$edition/$(printf '%s' "$division" | tr '[:lower:]' '[:upper:]')/$problem.p"
    proof_sha="$(sha256sum "$proof" | awk '{print $1}')"
    problem_sha="$(sha256sum "$problem_path" | awk '{print $1}')"
    latest="$(awk -F '\t' -v edition="$edition" -v division="$division" -v problem="$problem" '$1 == edition && $2 == division && $3 == problem {print $4 "\t" $5; exit}' "$latest_audit")"
    [[ -n "$latest" ]] || { echo "identity: missing latest audit row: $case_id" >&2; exit 1; }
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
        "$case_id" "$edition" "$division" "$problem" "$proof" "$problem_path" \
        "$(stat -c %s "$proof")" "$(stat -c %s "$problem_path")" \
        "$proof_sha" "$problem_sha" "$latest" >> "$out/case_source_identities.tsv"
done < "$manifest"
