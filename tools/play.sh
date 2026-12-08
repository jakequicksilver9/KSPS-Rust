#!/bin/bash
# Launch Kelly Slater's Pro Surfer under Wine in WSL.
#
#   wsl -d Ubuntu -- bash /mnt/c/Projs/KSPS/tools/play.sh
#
# What had to be true to get here, in the order the game checks it:
#   1. Wine 11.20 Staging from the WineHQ repo. Ubuntu's 6.0.3 was too old.
#   2. A win32 prefix at /root/kspswine.
#   3. The prefix reporting Windows XP (5.1.2600), or the 2003 installer
#      refuses with "the operating system is not adequate".
#   4. Disc 2 mapped as D: with the volume label "KSPS CD2" and serial
#      980FEB13, via .windows-label / .windows-serial in the disc folder.
#      Wine reads those for GetVolumeInformation.
#   5. The game installed by its own setup.exe inside the prefix. Hand-copying
#      the registry Install\Key was not enough -- the serial check reads more
#      than that, and letting setup.exe do its job is what finally passed it.
#
# Graphics: WSL gives hardware OpenGL 4.2 through /dev/dxg (Mesa on D3D12), so
# WineD3D runs the D3D8 calls accelerated. Vulkan in WSL is llvmpipe only, so
# DXVK is not worth using here.
set -u
export WINEPREFIX=/root/kspswine
export WINEARCH=win32
export WINEDLLOVERRIDES="mscoree,mshtml="
export DISPLAY=:0
export WINEDEBUG=-all

GAME="/root/kspswine/drive_c/Program Files/Aspyr/Kelly Slater's Pro Surfer/Game"

# Keep the disc mappings fresh in case the prefix was rebuilt.
printf 'KSPS CD2' > "/mnt/c/Projs/KSPS/DISC 2/.windows-label" 2>/dev/null
printf '980FEB13' > "/mnt/c/Projs/KSPS/DISC 2/.windows-serial" 2>/dev/null
ln -sfn "/mnt/c/Projs/KSPS/DISC 2" "$WINEPREFIX/dosdevices/d:" 2>/dev/null
ln -sfn "/mnt/c/Projs/KSPS/DISC 1" "$WINEPREFIX/dosdevices/e:" 2>/dev/null

# Windowed, via Wine's virtual desktop. Without this the game takes the whole
# WSLg output at its own 640x480 and sits in a corner of a black field, because
# a fullscreen mode change has nowhere sensible to go under Wayland. A virtual
# desktop the same size as the game's mode gives a clean 1:1 window.
#
# Pass a size as the first argument to override, e.g. `play.sh 1280x960`.
DESKTOP="${1:-640x480}"

cd "$GAME" || { echo "game not found at $GAME"; exit 1; }
pkill -f 'ksps' 2>/dev/null
sleep 1
exec wine explorer /desktop=ksps,"$DESKTOP" ksps.exe
