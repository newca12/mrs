#!/usr/bin/env bash
# Build the pinned Verus and Z3 versions natively on the current host.
#
# This is the portable-host path for RHEL and other Linux systems whose glibc
# cannot execute the published Ubuntu Verus/Z3 binaries. It deliberately uses
# the repository's pinned source commits and the pinned Rust toolchain. Python
# is used only by upstream Z3's own build generator; it is not repository
# tooling and is not needed to run mrs or the benchmark afterward.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=formal/superposition-checker/tools.sh
source "$SCRIPT_DIR/tools.sh"

PIN_FILE="${VERUS_TOOLCHAIN_FILE:-$SCRIPT_DIR/verus-toolchain.json}"
VSTD_LOCK="$SCRIPT_DIR/verus-vstd-Cargo.lock"
DESTINATION_ROOT="${VERUS_INSTALL_DIR:-$HOME/.local/opt/mrs-verus}"
TOOLCHAIN_HOME="${RUSTUP_HOME:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/rustup}"
SOURCE_CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"

FORCE=0
JOBS="${VERUS_BUILD_JOBS:-}"
VERUS_SOURCE_DIR="${VERUS_SOURCE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/source/verus}"
Z3_SOURCE_DIR="${Z3_SOURCE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mrs-verus/source/z3}"

usage() {
  cat <<'EOF'
Usage: install-verus-source.sh [OPTIONS]

Build the pinned Verus and Z3 sources on this host and install the resulting
runtime under $VERUS_INSTALL_DIR/<verus-version>-source (or the default root).

Options:
  --force           Rebuild Verus and Z3 after toolchain/compiler changes
  --jobs N          Parallel build jobs (default: min(nproc, 8))
  --source-dir DIR  Verus source checkout/cache directory
  --z3-source-dir DIR
                    Z3 source checkout/cache directory
  -h, --help        Show this help

Environment:
  VERUS_TOOLCHAIN_FILE
  VERUS_INSTALL_DIR
  VERUS_BUILD_JOBS
  VERUS_SOURCE_DIR
  Z3_SOURCE_DIR
  RUSTUP_HOME
  CARGO_HOME
  CC, CXX, CMAKE
EOF
}

fail() {
  printf 'install-verus-source: %s\n' "$*" >&2
  exit 2
}

need() {
  command -v "$1" >/dev/null 2>&1 || fail "required command not found: $1"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --force) FORCE=1; shift ;;
    --jobs)
      [[ $# -ge 2 ]] || fail "--jobs needs a value"
      JOBS="$2"
      shift 2
      ;;
    --source-dir)
      [[ $# -ge 2 ]] || fail "--source-dir needs a value"
      VERUS_SOURCE_DIR="$2"
      shift 2
      ;;
    --z3-source-dir)
      [[ $# -ge 2 ]] || fail "--z3-source-dir needs a value"
      Z3_SOURCE_DIR="$2"
      shift 2
      ;;
    -h|--help) usage; exit 0 ;;
    *) fail "unknown option: $1 (try --help)" ;;
  esac
done

formal_tools_setup
if [[ -z "$JOBS" ]]; then
  JOBS="$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || printf '1')"
  if [[ "$JOBS" -gt 8 ]]; then
    JOBS=8
  fi
fi
[[ "$JOBS" =~ ^[1-9][0-9]*$ ]] || fail "--jobs must be a positive integer, got: $JOBS"
[[ "$(uname -s)" == Linux && "$(uname -m)" == x86_64 ]] \
  || fail "native source installation currently supports Linux x86_64 only"

for command in rustup sha256sum; do
  need "$command"
done

VERSION="$(mrs_tools verus-pin-field "$PIN_FILE" verus)"
RUST_TOOLCHAIN="$(mrs_tools verus-pin-field "$PIN_FILE" rust_toolchain)"
VERUS_COMMIT="$(mrs_tools verus-pin-field "$PIN_FILE" release_commit)"
Z3_VERSION="$(mrs_tools verus-pin-field "$PIN_FILE" z3_version)"
Z3_TAG="$(mrs_tools verus-pin-field "$PIN_FILE" z3_release_tag)"
Z3_COMMIT="$(mrs_tools verus-pin-field "$PIN_FILE" z3_source_commit)"
[[ -f "$VSTD_LOCK" ]] || fail "missing pinned vstd lockfile: $VSTD_LOCK"
VSTD_LOCK_SHA256="$(sha256sum "$VSTD_LOCK" | awk '{print $1}')"
HOST_GLIBC_VERSION="$(ldd --version 2>/dev/null \
  | awk 'NR == 1 {for (i = 1; i <= NF; i++) if ($i ~ /^[0-9]+\.[0-9]+/) {print $i; exit}}')"
[[ -n "$HOST_GLIBC_VERSION" ]] || HOST_GLIBC_VERSION=unknown
export RUSTUP_HOME="$TOOLCHAIN_HOME"
export CARGO_HOME="$SOURCE_CARGO_HOME"
VERUS_REPOSITORY="${VERUS_SOURCE_REPOSITORY:-https://github.com/verus-lang/verus.git}"
Z3_REPOSITORY="${Z3_SOURCE_REPOSITORY:-https://github.com/Z3Prover/z3.git}"
DESTINATION="$DESTINATION_ROOT/${VERSION}-source"
METADATA="$DESTINATION/source-build.txt"
ARTIFACTS=(
  verus
  rust_verify
  cargo-verus
  z3
  libverus_builtin.rlib
  libverus_builtin_macros.so
  libverus_state_machines_macros.so
  libvstd.rlib
  vstd.vir
)

metadata_value() {
  local file="$1" key="$2"
  awk -F= -v key="$key" '$1 == key { sub(/^[^=]*=/, ""); print; found=1; exit } END { if (!found) exit 1 }' "$file"
}

current_install_is_usable() {
  [[ "$FORCE" -eq 0 && -f "$METADATA" && -x "$DESTINATION/verus" && -x "$DESTINATION/z3" ]] || return 1
  [[ "$(metadata_value "$METADATA" build_kind 2>/dev/null || true)" == source ]] || return 1
  [[ "$(metadata_value "$METADATA" verus_version 2>/dev/null || true)" == "$VERSION" ]] || return 1
  [[ "$(metadata_value "$METADATA" verus_source_commit 2>/dev/null || true)" == "$VERUS_COMMIT" ]] || return 1
  [[ "$(metadata_value "$METADATA" rust_toolchain 2>/dev/null || true)" == "$RUST_TOOLCHAIN" ]] || return 1
  [[ "$(metadata_value "$METADATA" z3_version 2>/dev/null || true)" == "$Z3_VERSION" ]] || return 1
  [[ "$(metadata_value "$METADATA" z3_source_commit 2>/dev/null || true)" == "$Z3_COMMIT" ]] || return 1
  [[ "$(metadata_value "$METADATA" glibc 2>/dev/null || true)" == "$HOST_GLIBC_VERSION" ]] || return 1
  [[ "$(metadata_value "$METADATA" vstd_lock_sha256 2>/dev/null || true)" == "$VSTD_LOCK_SHA256" ]] || return 1
  local artifact
  for artifact in "${ARTIFACTS[@]}"; do
    [[ -f "$DESTINATION/$artifact" ]] || return 1
  done
  mrs_tools verus-check-version "$PIN_FILE" "$DESTINATION/verus" >/dev/null 2>&1 || return 1
  local z3_output expected_verus_sha expected_rust_verify_sha expected_z3_sha
  z3_output="$("$DESTINATION/z3" -version 2>/dev/null || true)"
  [[ "$z3_output" == *"Z3 version $Z3_VERSION"* ]] || return 1
  [[ "$z3_output" == *"$Z3_COMMIT"* ]] || return 1
  expected_verus_sha="$(metadata_value "$METADATA" verus_sha256 2>/dev/null || true)"
  expected_rust_verify_sha="$(metadata_value "$METADATA" rust_verify_sha256 2>/dev/null || true)"
  expected_z3_sha="$(metadata_value "$METADATA" z3_sha256 2>/dev/null || true)"
  [[ "$(sha256sum "$DESTINATION/verus" | awk '{print $1}')" == "$expected_verus_sha" ]] || return 1
  [[ "$(sha256sum "$DESTINATION/rust_verify" | awk '{print $1}')" == "$expected_rust_verify_sha" ]] || return 1
  [[ "$(sha256sum "$DESTINATION/z3" | awk '{print $1}')" == "$expected_z3_sha" ]] || return 1
  return 0
}

if current_install_is_usable; then
  printf 'Pinned native Verus build already exists: %s\n' "$DESTINATION"
  printf 'Run with: VERUS="%s/verus" formal/superposition-checker/bench_hardware.sh --verus-build source\n' \
    "$DESTINATION"
  exit 0
fi

for command in git cargo python3 make; do
  need "$command"
done
CXX_BIN="${CXX:-g++}"
if [[ -n "${CMAKE:-}" ]]; then
  CMAKE_BIN="$CMAKE"
elif command -v cmake >/dev/null 2>&1; then
  CMAKE_BIN=cmake
elif command -v cmake3 >/dev/null 2>&1; then
  CMAKE_BIN=cmake3
else
  fail "required command not found: cmake (or cmake3)"
fi
need "$CXX_BIN"
need "$CMAKE_BIN"

# The upstream Z3 build uses C++20. Fail early with an actionable message on
# older RHEL installations instead of spending several minutes generating and
# compiling before the first unsupported language feature is reached.
CXX_PROBE="$(mktemp "${TMPDIR:-/tmp}/mrs-z3-cxx.XXXXXXXX.cpp")"
CXX_PROBE_OUT="${CXX_PROBE%.cpp}"
trap 'rm -f "$CXX_PROBE" "$CXX_PROBE_OUT"' EXIT
printf '#include <format>\nint main() { return 0; }\n' >"$CXX_PROBE"
if ! "$CXX_BIN" -std=c++20 "$CXX_PROBE" -o "$CXX_PROBE_OUT" >/dev/null 2>&1; then
  fail "$CXX_BIN cannot compile C++20 with <format>; install a newer GCC/devtoolset (e.g. gcc-toolset-13 or 14) or set CXX to a suitable compiler"
fi
rm -f "$CXX_PROBE" "$CXX_PROBE_OUT"
trap - EXIT

prepare_checkout() {
  local repository="$1" directory="$2" commit="$3" label="$4"
  if [[ -e "$directory" && ! -d "$directory/.git" ]]; then
    fail "$label cache exists but is not a Git checkout: $directory"
  fi
  mkdir -p "$(dirname "$directory")"
  if [[ ! -d "$directory/.git" ]]; then
    git init -q "$directory"
    git -C "$directory" remote add origin "$repository"
  fi
  if [[ -n "$(git -C "$directory" status --porcelain 2>/dev/null || true)" && "$FORCE" -eq 0 ]]; then
    fail "$label cache is dirty: $directory (rerun with --force or remove it)"
  fi
  printf 'Fetching %s commit %s...\n' "$label" "$commit"
  git -C "$directory" fetch --depth 1 origin "$commit"
  git -C "$directory" checkout -q --detach "$commit"
  git -C "$directory" reset -q --hard "$commit"
  if [[ "$FORCE" -eq 1 ]]; then
    git -C "$directory" clean -ffdx
  fi
  [[ "$(git -C "$directory" rev-parse HEAD)" == "$commit" ]] \
    || fail "$label checkout is not at the expected commit"
}

prepare_checkout "$VERUS_REPOSITORY" "$VERUS_SOURCE_DIR" "$VERUS_COMMIT" Verus
prepare_checkout "$Z3_REPOSITORY" "$Z3_SOURCE_DIR" "$Z3_COMMIT" Z3
git -C "$Z3_SOURCE_DIR" fetch -q --depth 1 origin "refs/tags/$Z3_TAG"
[[ "$(git -C "$Z3_SOURCE_DIR" rev-parse 'FETCH_HEAD^{commit}')" == "$Z3_COMMIT" ]] \
  || fail "Z3 tag $Z3_TAG does not resolve to pinned commit $Z3_COMMIT"

printf 'Installing pinned Rust components in %s...\n' "$RUSTUP_HOME"
mkdir -p "$RUSTUP_HOME" "$CARGO_HOME"
rustup toolchain install "$RUST_TOOLCHAIN" \
  --profile minimal \
  --component rustc-dev \
  --component llvm-tools
export RUSTUP_TOOLCHAIN="$RUST_TOOLCHAIN"
RUSTC_VERSION="$(rustc --version)"
CXX_VERSION="$("$CXX_BIN" --version 2>&1 | awk 'NR == 1 {print; exit}')"
PYTHON_VERSION="$(python3 --version 2>&1 | awk 'NR == 1 {print; exit}')"
CMAKE_VERSION="$("$CMAKE_BIN" --version 2>/dev/null | awk 'NR == 1 {print; exit}')"
GLIBC_VERSION="$HOST_GLIBC_VERSION"

Z3_BUILD_DIR="$Z3_SOURCE_DIR/build-native"
Z3_BIN="$Z3_BUILD_DIR/z3"
if [[ "$FORCE" -eq 1 || ! -x "$Z3_BIN" ]]; then
  printf 'Configuring and compiling Z3 %s locally (jobs=%s)...\n' "$Z3_VERSION" "$JOBS"
  rm -rf "$Z3_BUILD_DIR"
  CC="${CC:-cc}" CXX="$CXX_BIN" "$CMAKE_BIN" \
    -G "Unix Makefiles" \
    -S "$Z3_SOURCE_DIR" \
    -B "$Z3_BUILD_DIR" \
    -DCMAKE_BUILD_TYPE=Release \
    -DZ3_BUILD_LIBZ3_SHARED=OFF \
    -DZ3_BUILD_TEST_EXECUTABLES=OFF \
    -DZ3_BUILD_PYTHON_BINDINGS=OFF \
    -DZ3_BUILD_DOCUMENTATION=OFF \
    -DZ3_ENABLE_EXAMPLE_TARGETS=OFF \
    -DZ3_BUILD_EXECUTABLE=ON
  CMAKE_BUILD_PARALLEL_LEVEL="$JOBS" "$CMAKE_BIN" --build "$Z3_BUILD_DIR"
fi
Z3_VERSION_OUTPUT="$("$Z3_BIN" -version 2>&1)"
[[ "$Z3_VERSION_OUTPUT" == *"Z3 version $Z3_VERSION"* ]] \
  || fail "built Z3 version mismatch: expected $Z3_VERSION, got $Z3_VERSION_OUTPUT"
[[ "$Z3_VERSION_OUTPUT" == *"$Z3_COMMIT"* ]] \
  || fail "built Z3 does not report pinned source commit $Z3_COMMIT: $Z3_VERSION_OUTPUT"
Z3_SHA256="$(sha256sum "$Z3_BIN" | awk '{print $1}')"

printf 'Compiling Verus %s at %s (jobs=%s)...\n' "$VERSION" "$VERUS_COMMIT" "$JOBS"
(
  cd "$VERUS_SOURCE_DIR/source"
  cp "$Z3_BIN" z3
  cp "$VSTD_LOCK" vstd/Cargo.lock
  export VERUS_Z3_PATH="$VERUS_SOURCE_DIR/source/z3"
  export CARGO_BUILD_JOBS="$JOBS"
  cargo build --release --locked
  # vstd is deliberately outside Verus's Cargo workspace, so install the
  # repository-pinned lockfile beside its manifest before the locked build.
  target-verus/release/cargo-verus build --release --locked --manifest-path vstd/Cargo.toml
)

VERUS_BUILD_DIR="$VERUS_SOURCE_DIR/source/target-verus/release"
cp "$Z3_BIN" "$VERUS_BUILD_DIR/z3"
for artifact in "${ARTIFACTS[@]}"; do
  [[ -f "$VERUS_BUILD_DIR/$artifact" ]] \
    || fail "missing Verus build artifact: $VERUS_BUILD_DIR/$artifact"
done

mkdir -p "$DESTINATION_ROOT"
STAGE="$(mktemp -d "$DESTINATION_ROOT/.${VERSION}-source.XXXXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
for artifact in "${ARTIFACTS[@]}"; do
  cp -a "$VERUS_BUILD_DIR/$artifact" "$STAGE/$artifact"
done

VERUS_SHA256="$(sha256sum "$STAGE/verus" | awk '{print $1}')"
RUST_VERIFY_SHA256="$(sha256sum "$STAGE/rust_verify" | awk '{print $1}')"
STAGED_Z3_SHA256="$(sha256sum "$STAGE/z3" | awk '{print $1}')"
[[ "$STAGED_Z3_SHA256" == "$Z3_SHA256" ]] || fail "staged Z3 hash changed during installation"

mrs_tools verus-check-version "$PIN_FILE" "$STAGE/verus" >/dev/null
[[ "$("$STAGE/verus" --version 2>/dev/null | awk '/Version:/ {print $2; exit}')" == "$VERSION" ]] \
  || fail "staged Verus failed its version check"
[[ "$("$STAGE/z3" -version 2>/dev/null)" == *"Z3 version $Z3_VERSION"* ]] \
  || fail "staged Z3 failed its version check"

cat >"$STAGE/source-build.txt" <<EOF
build_kind=source
verus_version=$VERSION
verus_source_commit=$VERUS_COMMIT
rust_toolchain=$RUST_TOOLCHAIN
rustc=$RUSTC_VERSION
vstd_lock_sha256=$VSTD_LOCK_SHA256
verus_sha256=$VERUS_SHA256
rust_verify_sha256=$RUST_VERIFY_SHA256
z3_version=$Z3_VERSION
z3_release_tag=$Z3_TAG
z3_source_commit=$Z3_COMMIT
z3_sha256=$STAGED_Z3_SHA256
cc=${CC:-cc}
cxx=$CXX_VERSION
python=$PYTHON_VERSION
cmake=$CMAKE_VERSION
glibc=$GLIBC_VERSION
build_jobs=$JOBS
EOF

if [[ -e "$DESTINATION" ]]; then
  rm -rf "$DESTINATION"
fi
mv "$STAGE" "$DESTINATION"
trap - EXIT

printf 'Installed native Verus build at %s\n' "$DESTINATION/verus"
printf 'verus_sha256=%s\n' "$VERUS_SHA256"
printf 'z3_sha256=%s\n' "$STAGED_Z3_SHA256"
printf 'Run with: VERUS="%s/verus" formal/superposition-checker/bench_hardware.sh --verus-build source --repeat 3\n' \
  "$DESTINATION"
