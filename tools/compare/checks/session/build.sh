#!/bin/bash
# Build the session-start example (session_wave) against the crate as
# committed at $BASE (default HEAD): copies crates/ksp-formats/src to a work
# directory, adds examples/ and builds there. Nothing under crates/ changes.
#
#   bash tools/compare/checks/session/build.sh [WORKDIR]
#   WORKDIR/target/release/examples/session_wave --game GAME SEBASTIAN:0,1,2 > shipped_terms.jsonl
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
work="${1:-${TMPDIR:-/tmp}/ksp-session-checks}"
rm -rf "$work/src" "$work/examples"
mkdir -p "$work"
git -C "$root" archive "${BASE:-HEAD}" crates/ksp-formats/src | tar -x -C "$work" --strip-components=2
cat > "$work/Cargo.toml" <<'TOML'
[package]
name = "ksp-formats"
version = "0.1.0"
edition = "2024"

[workspace]
TOML
cp -r "$here/examples" "$work/examples"
(cd "$work" && cargo build --release --examples)
echo "built in $work/target/release/examples"
