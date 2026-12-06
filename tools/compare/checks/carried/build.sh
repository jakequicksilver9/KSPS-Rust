#!/bin/bash
# Build the CARRIED.md probe (carried_probe) against the crate as committed at
# $BASE (default HEAD), and with FIX=1 against that crate with carried_fix.py
# applied to the copy: copies crates/ksp-formats/src to a work directory, adds
# examples/ and builds there. Nothing under crates/ changes.
#
#   bash tools/compare/checks/carried/build.sh [WORKDIR]          # as committed
#   FIX=1 bash tools/compare/checks/carried/build.sh [WORKDIR]    # with the fixes
#   WORKDIR/target/release/examples/carried_probe --game "$KSP_GAME/Game" SNAP...
#   (FIX=1: cd WORKDIR && KSP_REQUIRE_DATA=1 cargo test --release runs the
#   crate's own tests on the fixed copy.)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
work="${1:-${TMPDIR:-/tmp}/ksp-carried-${FIX:-0}}"
rm -rf "${work:?}/src" "${work:?}/examples"
mkdir -p "$work"
git -C "$root" archive "${BASE:-HEAD}" crates/ksp-formats/src | tar -x -C "$work" --strip-components=2
if [ "${FIX:-0}" = "1" ]; then
    python "$here/carried_fix.py" "$work/src"
fi
cat > "$work/Cargo.toml" <<'TOML'
[package]
name = "ksp-formats"
version = "0.1.0"
edition = "2024"

[workspace]
TOML
cp -r "$here/examples" "$work/examples"
(cd "$work" && cargo build -q --release --examples)
echo "built in $work/target/release/examples"
