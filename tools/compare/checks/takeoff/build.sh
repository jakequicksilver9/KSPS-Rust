#!/bin/bash
# Build the TAKEOFF.md checkers. They need the take-off handlers, which are
# not in crates/ksps-formats yet (plan step 3 ports them), so this copies the
# crate's sources to a work directory, applies ride_takeoff.patch to its
# ride.rs, adds the examples and builds them there. Nothing under crates/
# is changed. The sources are taken from commit $BASE (default below, the
# tree the patch was made against), not the working copy, so work in
# progress under crates/ does not break the patch.
#
#   bash tools/compare/checks/takeoff/build.sh [WORKDIR]
#   WORKDIR/target/release/examples/takeoff_onestep FILE.snap ...
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
work="${1:-${TMPDIR:-/tmp}/ksps-takeoff-checks}"
rm -rf "$work/src" "$work/examples"
mkdir -p "$work"
base="${BASE:-f7b6a61}"
git -C "$root" archive "$base" crates/ksps-formats/src | tar -x -C "$work" --strip-components=2
cat > "$work/Cargo.toml" <<'TOML'
[package]
name = "ksps-formats"
version = "0.1.0"
edition = "2024"

[workspace]
TOML
sed -i 's/\r$//' "$work/src/engine/ride.rs"
patch -p3 -d "$work" --no-backup-if-mismatch < "$here/ride_takeoff.patch" >/dev/null
cp -r "$here/examples" "$work/examples"
(cd "$work" && cargo build --release --examples)
echo "built in $work/target/release/examples"
