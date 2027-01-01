#!/usr/bin/env bash
set -euo pipefail

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/formal-pilot-integration-20270101"
manifest="$root/formal/superposition-checker/supported-rules.json"
verify="$root/formal/superposition-checker/verify.sh"
recorded="$root/docs/results/verus-release-20261228-sr-pivot-weakening/source-identities.sha256"

cd "$root"

fail() {
    printf 'regenerate: %s\n' "$*" >&2
    exit 1
}

assert_hash() {
    local path="$1"
    local expected="$(awk -v p="$path" '$2 == p {print $1; exit}' "$recorded")"
    local actual="$(sha256sum "$path" | awk '{print $1}')"
    [[ -n "$expected" ]] || fail "recorded hash missing for $path"
    [[ "$actual" == "$expected" ]] || fail "$path changed since recorded gate: $actual"
    local table_hash="$(awk -F '\t' -v p="$path" 'NR > 1 && $1 == p {print $2; exit}' "$out/source_identities.tsv")"
    [[ "$table_hash" == "$actual" ]] || fail "source_identities.tsv drift for $path"
}

assert_hash formal/superposition-checker/nary_core_pilot.rs
assert_hash formal/superposition-checker/ac_core_pilot.rs
assert_hash formal/superposition-checker/cone_slicing_pilot.rs

manifest_hash="$(sha256sum "$manifest" | awk '{print $1}')"
[[ "$manifest_hash" == "2aa1a0d972404e79e6705be49be1c9e981227c1627955832e4263934b2a5455c" ]] \
    || fail "support manifest no longer matches claim-ledger identity"

verify_hash="$(sha256sum "$verify" | awk '{print $1}')"
[[ "$verify_hash" == "$(awk -F '\t' '$1 == "formal/superposition-checker/verify.sh" {print $2}' "$out/source_identities.tsv")" ]] \
    || fail "current verify.sh hash drift"

for pilot in nary_core_pilot.rs ac_core_pilot.rs cone_slicing_pilot.rs; do
    block="$(awk -v p="$pilot" '
        /^run_check / { current=$0; next }
        { current=current " " $0 }
        $0 ~ p { print current; exit }
    ' "$verify")"
    [[ "$block" == *"--no-cheating"* ]] || fail "$pilot is not strictly verified"
    [[ "$block" != *"--rlimit"* ]] || fail "$pilot unexpectedly gained an explicit rlimit"
done
rg -F -- 'CORE_SMT_RLIMIT=60' "$verify" >/dev/null
rg -F -- '--rlimit "$CORE_SMT_RLIMIT"' "$verify" >/dev/null

jaq -e '
  .standalone_guarantees
  | map(select(.module == "nary_core_pilot.rs" or .module == "ac_core_pilot.rs" or .module == "cone_slicing_pilot.rs"))
  | length == 3
    and all(.[]; .status == "verified_abstract_pilot_soundness" and .production_certification == false)
' "$manifest" >/dev/null

if rg -q 'nary_core_pilot|ac_core_pilot|cone_slicing_pilot' docs/reference/formal-evidence.md; then
    fail "generated formal evidence unexpectedly contains a promoted pilot claim; review the ledger"
fi

for table in \
    source_identities.tsv \
    pilot_claim_status.tsv \
    verification_commands.tsv \
    verifier_measurements.tsv \
    pilot_obligation_ledger.tsv \
    resource_bound_matrix.tsv \
    integration_slices.tsv \
    campaign_result_matrix.tsv \
    campaign_prior_study_reuse.tsv \
    campaign_pilot_coverage.tsv; do
    awk -F '\t' -v file="$table" '
        NR == 1 { width = NF; if (width < 2) exit 1; next }
        NF != width { printf "%s:%d expected %d fields, got %d\n", file, NR, width, NF > "/dev/stderr"; exit 1 }
    ' "$out/$table" || fail "malformed TSV: $table"
done

"$out/verify_campaign_evidence.sh"
cargo run -p mrs-bench --bin mrs_tools -- audit-formal-claims
git diff --check

printf 'regenerate: source identities, invocation bounds, campaign evidence, manifest status, TSV shape and claim ledger are current\n'
printf 'focused Verus reproduction commands (omit --rlimit to reproduce verify.sh):\n'
printf '  nix develop .#verus -c VERUS --no-cheating --triggers-mode silent --num-threads 4 FORMAL_MODULE\n'
printf 'low-rlimit probes: add --rlimit 0.1, 0.01 or 0.001; they are measurements, not proof requirements\n'
