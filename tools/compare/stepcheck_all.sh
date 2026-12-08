#!/usr/bin/env bash
# Score the step over every recording: the scoreboard a port lands against.
#
#   tools/compare/stepcheck_all.sh <out.md>
#
# Runs `stepcheck` (release) over captures/compare/snap/*.snap,
# captures/compare/repeat_*/run*.snap and captures/compare/repeat_*/condition.snap
# with --game, writing <out.md>; prints the out path.
#
# Data: the captures directory is $KSPS_CAPTURES, else the main checkout's
# captures/ (git rev-parse --git-common-dir); the game folder is $KSPS_GAME,
# else the main checkout's "Kelly Slater's Pro Surfer". Never a link.
# Files are passed relative to the captures directory's parent, so the
# scoreboard names them `captures/compare/...` wherever the lane runs.
set -euo pipefail

if [ $# -ne 1 ]; then
    echo "usage: $0 <out.md>" >&2
    exit 2
fi

repo=$(cd "$(dirname "$0")/../.." && pwd)
out_dir=$(cd "$(dirname "$1")" && pwd)
out="$out_dir/$(basename "$1")"

main=""
if common=$(git -C "$repo" rev-parse --path-format=absolute --git-common-dir 2>/dev/null); then
    main=$(dirname "$common")
fi
captures=${KSPS_CAPTURES:-}
if [ -z "$captures" ]; then
    [ -n "$main" ] || { echo "no KSPS_CAPTURES and git cannot name the main checkout" >&2; exit 1; }
    captures="$main/captures"
fi
game=${KSPS_GAME:-}
if [ -z "$game" ]; then
    [ -n "$main" ] || { echo "no KSPS_GAME and git cannot name the main checkout" >&2; exit 1; }
    game="$main/Kelly Slater's Pro Surfer"
fi
[ -d "$captures/compare" ] || { echo "no recordings at $captures/compare" >&2; exit 1; }
[ -d "$game" ] || { echo "no game folder at $game" >&2; exit 1; }

captures=${captures%/}
root=$(dirname "$captures")
name=$(basename "$captures")
cd "$root"
shopt -s nullglob
files=("$name"/compare/snap/*.snap "$name"/compare/repeat_*/run*.snap "$name"/compare/repeat_*/condition.snap)
[ ${#files[@]} -gt 0 ] || { echo "no .snap files under $captures/compare" >&2; exit 1; }

cargo run -q --release --manifest-path "$repo/Cargo.toml" -p ksps-formats --example stepcheck -- \
    "${files[@]}" --game "$game" --out "$out"
echo "$out"
