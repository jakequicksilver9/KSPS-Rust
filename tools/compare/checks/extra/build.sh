#!/bin/bash
# Build the EXTRA.md example (extra_clips) against the crate as committed at
# $BASE (default HEAD): copies crates/ksps-formats/src to a work directory,
# adds examples/ and builds there. Nothing under crates/ changes.
#
#   bash tools/compare/checks/extra/build.sh [WORKDIR]
#   WORKDIR/target/release/examples/extra_clips "$KSPS_GAME/Game"
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
work="${1:-${TMPDIR:-/tmp}/ksps-extra-checks}"
rm -rf "$work/src" "$work/examples"
mkdir -p "$work"
git -C "$root" archive "${BASE:-HEAD}" crates/ksps-formats/src | tar -x -C "$work" --strip-components=2
cat > "$work/Cargo.toml" <<'TOML'
[package]
name = "ksps-formats"
version = "0.1.0"
edition = "2024"

[workspace]
TOML
cp -r "$here/examples" "$work/examples"
(cd "$work" && cargo build -q --release --examples)
echo "built in $work/target/release/examples"
