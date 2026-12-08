#!/bin/bash
# Record one live free-surf session: the tap and the feedback ride together.
# Run inside WSL as root, with the game already in a free surf
# (drive_real.py --to-freesurf).
#
#   bash record_live.sh NAME [SECONDS] [extra drive_real.py ride options...]
#
# writes captures/compare/NAME.csv, NAME.err (tap summary) and NAME_keys.csv
# (the injector's key log).
set -u
name="$1"; secs="${2:-320}"; shift; shift || true
here="$(cd "$(dirname "$0")" && pwd)"
out=/mnt/c/Projs/KSPS/captures/compare
cd "$here"
python3 tap_real.py -o "$out/$name.csv" --duration "$((secs + 10))" 2>"$out/$name.err" &
tap=$!
DISPLAY="${DISPLAY:-:0}" python3 drive_real.py ride --seconds "$secs" --log "$out/${name}_keys.csv" "$@"
wait "$tap"
cat "$out/$name.err"
