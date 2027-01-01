#!/usr/bin/env bash
# Emulate the coordinator's private isolated-checker request for two named cases.
# The emulation separates request staging, child process load/parse/replay, and RSS.
# It is a measurement, not a production path and does not change isolation policy.
set -euo pipefail
export LC_ALL=C

root="$(git rev-parse --show-toplevel)"
out="$root/docs/results/strict-large-proof-cost-20270101"
archive_root="${CAMPAIGN_ROOT:-/mnt/data/EDLA}"
repeats="${ISOLATED_REPS:-2}"
time_bin="${TIME_BIN:-$(type -P time || true)}"
worker="$root/target/release/mrs"

[[ -x "$worker" ]] || { echo "isolated: build target/release/mrs with --features proover" >&2; exit 1; }
[[ -n "$time_bin" ]] || { echo "isolated: GNU time not found" >&2; exit 1; }
[[ "$repeats" =~ ^[1-9][0-9]*$ ]] || { echo "isolated: invalid ISOLATED_REPS" >&2; exit 1; }

results="$out/isolated_worker_measurements.tsv"
printf 'case_id\trepetition\tstage_main_problem_bytes\tstage_proof_bytes\tstage_include_bytes\tstage_ms\tworker_elapsed_s\tworker_user_s\tworker_system_s\tworker_max_rss_kb\tworker_exit\tverdict\n' > "$results"

run_case() {
    local case_id="$1"
    local problem="$2"
    local proof="$3"
    local include_source="${4:-}"
    local including_path="${5:-}"
    local requested_path="${6:-}"

    for ((rep = 1; rep <= repeats; rep++)); do
        local directory="$tmp/isolated-${case_id}-${rep}"
        rm -rf "$directory"
        mkdir -p "$directory"
        local stage_start stage_end stage_ms
        stage_start="$(date +%s%N)"
        cp "$problem" "$directory/problem.p"
        cp "$proof" "$directory/proof.p"
        local include_bytes=0
        local snapshots='[]'
        if [[ -n "$include_source" ]]; then
            mkdir -p "$directory/include-snapshots"
            cp "$include_source" "$directory/include-snapshots/0.p"
            include_bytes="$(stat -c %s "$include_source")"
            snapshots="$(jaq -cn --arg including "$including_path" --arg requested "$requested_path" --arg resolved "$include_source" --arg canonical "$(realpath "$include_source")" '[{including_path:$including,requested_path:$requested,resolved_path:$resolved,canonical_path:$canonical,selection:null}]')"
        fi
        local request_problem_path="$problem"
        if [[ -z "$include_source" ]]; then
            request_problem_path="$(awk '/^% Proof : / {sub(/^% Proof : /, ""); print; exit}' "$proof")"
            [[ -n "$request_problem_path" ]] || request_problem_path="$problem"
        fi
        jaq -cn --arg problem_path "$request_problem_path" --arg root "$archive_root/TPTP-v10.0.0" \
            --argjson has_includes "$([[ -n "$include_source" ]] && printf true || printf false)" \
            --argjson include_snapshots "$snapshots" \
            '{problem_path:$problem_path,include_root:$root,has_includes:$has_includes,include_snapshots:$include_snapshots,budget_ms:600000}' \
            > "$directory/request.json"
        : > "$directory/response.json"
        stage_end="$(date +%s%N)"
        stage_ms=$(( (stage_end - stage_start) / 1000000 ))

        local output="$tmp/worker.out"
        local timing="$tmp/worker.time"
        "$time_bin" -f '%e\t%U\t%S\t%M\t%x' -o "$timing" \
            "$worker" --internal-certify "$directory" > "$output"
        local verdict
        verdict="$(cat "$output" | jaq -r 'if . == "Certified" then "certified" elif type == "object" and has("Rejected") then ("rejected:"+.Rejected) elif type == "object" and has("Inconclusive") then ("inconclusive:"+.Inconclusive) else "unknown" end' | tr -d '\t\n\r')"
        printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
            "$case_id" "$rep" "$(stat -c %s "$problem")" "$(stat -c %s "$proof")" \
            "$include_bytes" "$stage_ms" "$(cat "$timing")" "$verdict" >> "$results"
        rm -rf "$directory"
    done
}

tmp="$(mktemp -d "${TMPDIR:-/tmp}/isolated-worker.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

run_case \
    casc-30-feq-SWV486+1 \
    "$archive_root/problems/casc-30/FEQ/SWV486+1.p" \
    "$archive_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec/feq/SWV486+1.s"
run_case \
    casc-j13-feq-CSR025+5 \
    "$archive_root/problems/casc-j13/FEQ/CSR025+5.p" \
    "$archive_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec/feq/CSR025+5.s" \
    "$archive_root/TPTP-v10.0.0/Axioms/CSR002+4.ax" \
    "$archive_root/problems/casc-j13/FEQ/CSR025+5.p" \
    'Axioms/CSR002+4.ax'

{
  printf 'case_id\truns\tmean_stage_ms\tmean_worker_elapsed_s\tmax_worker_rss_kb\tlast_verdict\n'
  awk -F '\t' -v OFS='\t' '
  NR == 1 { for (i=1;i<=NF;i++) col[$i]=i; next }
  {
    key=$1; n[key]++; stage[key]+=$col["stage_ms"];
    elapsed[key]+=$col["worker_elapsed_s"]; rss[key]=($col["worker_max_rss_kb"]>rss[key]?$col["worker_max_rss_kb"]:rss[key]);
    verdict[key]=$col["verdict"];
  }
  END {
    for (key in n) print key, n[key], sprintf("%.3f", stage[key]/n[key]), sprintf("%.3f", elapsed[key]/n[key]), rss[key], verdict[key]
  }' "$results" | sort -t $'\t' -k1,1
} > "$out/isolated_worker_summary.tsv"
