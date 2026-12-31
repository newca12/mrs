#!/usr/bin/env bash
# Regenerate the synthetic bridge diagnostics and bounded archived-input census.
# No archive proof or problem is modified; the source trees are read-only inputs.

set -euo pipefail
export LC_ALL=C

here="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd -- "$here/../../.." && pwd)"
cd "$repo_root"

audit="${AUDIT_TSV:-docs/results/verus-release-20261228-sr-pivot-weakening/audit-sr-pivot-weakening.tsv}"
archive_root="${ARCHIVE_ROOT:-/mnt/data/EDLA}"
problems_root="${EDITION_PROBLEMS_ROOT:-$archive_root/problems}"
tptp_root="${TPTP_ROOT:-$archive_root/TPTP-v10.0.0}"
formal_bin="${FORMAL_BIN:-/tmp/opencode/mrs-verus-checker-study4}"
max_proof_bytes="${MAX_PROOF_BYTES:-524288}"
max_total_proof_bytes="${MAX_TOTAL_PROOF_BYTES:-16777216}"

casc30_proofs="$archive_root/campaign-casc-30-20261211/certification/proofs/mrs-starexec"
cascj12_proofs="$archive_root/campaign-casc-j12-20261211/certification/proofs/mrs-starexec"
cascj13_proofs="$archive_root/campaign-casc-j13-20261211/certification/proofs/mrs-starexec"

for path in "$audit" "$casc30_proofs" "$cascj12_proofs" "$cascj13_proofs" \
  "$problems_root/casc-30" "$problems_root/casc-j12" "$problems_root/casc-j13" "$tptp_root"; do
  if [[ ! -e "$path" ]]; then
    echo "regenerate: missing input: $path" >&2
    exit 1
  fi
done

if [[ "${FORCE_BUILD_RUNTIME:-0}" == "1" || ! -x "$formal_bin" || ! -f "$formal_bin.json" ]]; then
  nix develop .#verus -c bash formal/superposition-checker/build-runtime.sh "$formal_bin" \
    > "$here/formal-runtime-build.log" 2>&1
elif [[ -n "${FORMAL_BUILD_LOG:-}" && -f "${FORMAL_BUILD_LOG}" ]]; then
  cp "$FORMAL_BUILD_LOG" "$here/formal-runtime-build.log"
else
  printf 'Reused pre-existing runtime %s; its adjacent evidence sidecar is copied separately.\n' \
    "$formal_bin" > "$here/formal-runtime-build.log"
fi

nix develop .#default -c cargo run -p mrs-proover --example input_closure_diagnostic -- \
  --formal-bin "$formal_bin" \
  --out "$here/input_closure_diagnostic.tsv" \
  --trace-out "$here/input_closure_trace.tsv"

awk -F '\t' -v OFS='\t' '
  FNR == 1 { for (i = 1; i <= NF; i++) col[$i] = i; next }
  {
    strict[$(col["strict_kernel"])]++
    host[$(col["host_request"])]++
    shadow[$(col["formal_shadow"])]++
  }
  END {
    print "scope", "result", "count", "evidence_kind"
    print "synthetic_strict", "certified", strict["certified"] + 0, "strict_kernel"
    print "synthetic_strict", "rejected", strict["rejected"] + 0, "strict_kernel"
    print "synthetic_host", "request_ok", host["request_ok"] + 0, "host_request_only"
    print "synthetic_host", "request_error", host["request_error"] + 0, "host_preflight_not_rejection"
    print "synthetic_shadow", "certified_dag_ir", shadow["certified_dag_ir"] + 0, "generated_ir_shadow"
    print "synthetic_shadow", "rejected_ir", shadow["rejected_ir"] + 0, "generated_ir_shadow"
    print "synthetic_shadow", "unknown", shadow["unknown"] + 0, "unknown_not_rejection"
  }
' "$here/input_closure_diagnostic.tsv" > "$here/input_closure_diagnostic_summary.tsv"

TPTP="$tptp_root" nix develop .#default -c cargo run -p mrs-proover --example input_closure_census -- \
  --audit "$audit" \
  --out "$here" \
  --max-proof-bytes "$max_proof_bytes" \
  --max-total-proof-bytes "$max_total_proof_bytes" \
  --casc30-proofs "$casc30_proofs" --casc30-problems "$problems_root/casc-30" \
  --casc-j12-proofs "$cascj12_proofs" --casc-j12-problems "$problems_root/casc-j12" \
  --casc-j13-proofs "$cascj13_proofs" --casc-j13-problems "$problems_root/casc-j13"

cp "$formal_bin.json" "$here/formal-runtime-evidence.json"
sha256sum "$audit" "$formal_bin" "$formal_bin.json" > "$here/source-identities.sha256"

{
  printf 'edition\tarchived_proof_files\tarchived_proof_bytes\n'
  for edition in casc-30 casc-j12 casc-j13; do
    proof_root="$archive_root/campaign-$edition-20261211/certification/proofs/mrs-starexec"
    find "$proof_root" -type f -name '*.s' -printf '%s\n' |
      awk -v edition="$edition" 'BEGIN { count = 0; bytes = 0 }
        { count++; bytes += $1 }
        END { printf "%s\t%d\t%.0f\n", edition, count, bytes }'
  done
} > "$here/archive-inventory.tsv"

{
  printf 'tptp_extension\ttptp_files\ttptp_bytes\tmax_file_bytes\n'
  for extension in p ax; do
    find "$tptp_root" -type f -name "*.$extension" -printf '%s\n' |
      awk -v extension="$extension" 'BEGIN { count = 0; bytes = 0; largest = 0 }
        { count++; bytes += $1; if ($1 > largest) largest = $1 }
        END { printf "%s\t%d\t%.0f\t%.0f\n", extension, count, bytes, largest }'
  done
} > "$here/tptp-library-inventory.tsv"

echo "regenerate: wrote results under $here"
