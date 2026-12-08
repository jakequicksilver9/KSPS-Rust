#!/bin/bash
# Build the AIRFIX.md checker (examples/airfix.rs) against the crate as
# committed at $BASE (default HEAD): copies crates/ksps-formats/src to a work
# directory, adds examples/ and builds there. Nothing under crates/ changes.
#
# With OPEN_SPINS=1 the copy's Session leaves the spin starts open (the fix
# AIRFIX.md (a) proposes: `hold_spin_starts(false)` becomes `(true)` in
# session.rs's step), so the same checker scores the rule before and after.
#
#   bash tools/compare/checks/airfix/build.sh WORKDIR
#   WORKDIR/target/release/examples/airfix spin|slide|contact GAME ...
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../.." && pwd)"
work="${1:?WORKDIR}"
rm -rf "$work/src" "$work/examples"
mkdir -p "$work"
git -C "$root" archive "${BASE:-HEAD}" crates/ksps-formats/src | tar -x -C "$work" --strip-components=2
if [ "${OPEN_SPINS:-0}" = 1 ]; then
  f="$work/src/engine/session.rs"
  grep -q 'super::air::hold_spin_starts(false);' "$f"
  sed -i 's/super::air::hold_spin_starts(false);/super::air::hold_spin_starts(true);/' "$f"
fi
cat > "$work/Cargo.toml" <<'TOML'
[package]
name = "ksps-formats"
version = "0.1.0"
edition = "2024"

[workspace]
TOML
cp -r "$here/examples" "$work/examples"
(cd "$work" && cargo build -q --release --examples 2>&1 | tail -20)
echo "built in $work/target/release/examples"
