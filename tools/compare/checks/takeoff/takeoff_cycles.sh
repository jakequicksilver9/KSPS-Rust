#!/bin/bash
# Whole respawn -> stand-up cycles (TAKEOFF.md section 8): one chain per
# respawn record of FILE, carried to the first 0x4a record.
#   [RESPAWN=1] bash takeoff_cycles.sh BUILD_DIR FILE.snap > cycles.txt
# RESPAWN=1 starts each chain from the predicted respawn (takeoff_trace.rs).
#   python3 takeoff_cycsum.py cycles.txt
here="$(cd "$(dirname "$0")" && pwd)"
bin="$1/target/release/examples/takeoff_trace"
PY=$(command -v python3 >/dev/null 2>&1 && python3 -c "" 2>/dev/null && echo python3 || echo python)
for f in $($PY "$here/takeoff_respawns.py" "$2" | tr -d "\r"); do
    SUM=1 "$bin" "$2" "$f" 2000 | grep -E "SUMMARY|diverged|^RESPAWN"
done
