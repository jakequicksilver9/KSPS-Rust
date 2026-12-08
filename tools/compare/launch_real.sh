#!/bin/bash
# Start the real game under Wine for the compare rig -- but only if it is not
# already running. Unlike tools/play.sh this never kills anything: another
# tool may be attached to a running instance.
#
#   wsl -d Ubuntu -- bash /mnt/c/Projs/KSPS/tools/compare/launch_real.sh [WxH]
#
# Same environment as play.sh; see that file for why each piece is there.
set -u
export WINEPREFIX=/root/kspswine
export WINEARCH=win32
export WINEDLLOVERRIDES="mscoree,mshtml="
export DISPLAY=:0
export WINEDEBUG=-all

GAME="/root/kspswine/drive_c/Program Files/Aspyr/Kelly Slater's Pro Surfer/Game"
DESKTOP="${1:-640x480}"

if pgrep -f 'ksps\.exe' >/dev/null; then
    echo "real game already running; leaving it alone"
    exit 0
fi

printf 'KSPS CD2' > "/mnt/c/Projs/KSPS/DISC 2/.windows-label" 2>/dev/null
printf '980FEB13' > "/mnt/c/Projs/KSPS/DISC 2/.windows-serial" 2>/dev/null
ln -sfn "/mnt/c/Projs/KSPS/DISC 2" "$WINEPREFIX/dosdevices/d:" 2>/dev/null
ln -sfn "/mnt/c/Projs/KSPS/DISC 1" "$WINEPREFIX/dosdevices/e:" 2>/dev/null

cd "$GAME" || { echo "game not found at $GAME"; exit 1; }
echo "starting real game ($DESKTOP)"
# Foreground on purpose: the wsl.exe that runs this stays alive as long as the
# game does, which keeps the distro from being shut down underneath it.
exec wine explorer /desktop=ksps,"$DESKTOP" ksps.exe
