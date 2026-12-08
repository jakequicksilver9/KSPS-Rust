#!/bin/bash
# Record one probe (probe_real.py) with the tap running beside it.
# Run inside WSL as root, with the game in a free surf.
#
#   bash record_probe.sh WHAT [probe_real.py options...]
#
# WHAT is coast | turn | launch | limits. Writes, under captures/compare/:
#   real_sebastian_probe_WHAT.csv        the tap (all optional columns)
#   real_sebastian_probe_WHAT.err        the tap's summary
#   real_sebastian_probe_WHAT_keys.csv   every injected key event
#   real_sebastian_probe_WHAT_marks.csv  trial starts/ends (frame, game clock)
#   real_sebastian_probe_WHAT_snaps/     window grabs, if --snaps is passed
set -u
what="$1"; shift
here="$(cd "$(dirname "$0")" && pwd)"
out=/mnt/c/Projs/KSPS/captures/compare
base="$out/real_sebastian_probe_$what"
cd "$here"
# A background job of a non-interactive shell starts with SIGINT ignored;
# put Python's handler back so the kill below ends the tap cleanly.
python3 -c 'import signal, runpy, sys
signal.signal(signal.SIGINT, signal.default_int_handler)
sys.argv = ["tap_real.py"] + sys.argv[1:]
runpy.run_path("tap_real.py", run_name="__main__")' -o "$base.csv" --duration 100000 \
    2>"$base.err" &
tap=$!
sleep 1
DISPLAY="${DISPLAY:-:0}" python3 probe_real.py "$what" --log "${base}_keys.csv" \
    --marks "${base}_marks.csv" "$@"
kill -INT "$tap"
wait "$tap"
cat "$base.err"
