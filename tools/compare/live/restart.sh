#!/bin/bash
# Restart the real game and drive it to a free surf. Usage: restart.sh "<beach keys>"
# ("" Sebastian, "Right" Wave House, "Right Right" Trestles on this profile).
# Needs KSPS_LEASE_OWNER set by the caller.
cd "$(dirname "$0")/.."
WINEPREFIX=/root/kspswine wineserver -k
sleep 3
setsid bash launch_real.sh > /tmp/launch_real.log 2>&1 < /dev/null &
sleep 25
python3 drive_real.py --to-freesurf --beach-keys "$1"
