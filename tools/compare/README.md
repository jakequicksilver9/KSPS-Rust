# Side-by-side capture: real game vs rebuild

Puts the real `ksps.exe` (under Wine in WSL) and `ksps-viewer` next to each
other, grabs both on one clock, and builds a page for flipping between them.
Python 3 standard library plus ctypes on both sides. Nothing to install.

Everything a run produces goes under `captures/compare/<run>/`, which is
gitignored. Game imagery must never be committed, so don't move it anywhere else.

## Index of accounts

This folder also holds the accounts of the real game (read from `kspsOLD.exe`,
checked by the scripts in `checks/`). Start with `PRIMER.md`: it says which
heading of which account answers what, so nobody has to read them whole.

| document | what it covers |
| --- | --- |
| `PRIMER.md` | frame order, the engine step API, label rules, which document holds what |
| `SNAPSHOT.md`, `FIELD_MAP.md`, `SCHEMA.md`, `TELEMETRY.md` | the recording format and its regions (`wave`, `wave2`, `timers`); the rider's field names; the telemetry contract and the rebuild's side of it |
| `REAL_TAP.md`, `PROBES.md`, `LIVE_NOTES.md` | the real-game tap and its evidence; the probe recordings; the runbook of the agent that drives the real game |
| `SESSION_START.md` | how a free-surf session starts: seed, spawn, default controls |
| `RIDER_STEP.md`, `LIMITS.md`, `TAKEOFF.md` | the rider update (standing, turning, coasting); bog, wipe-out, respawn, duck dive, tube; prone, paddling, stand-up, the jump |
| `JTURN.md`, `FTURN.md`, `SETTLE.md`, `EXTRA.md` | the J-turn; the F-turn and rail grab; the settle state `0x23`; duck dive `0x07`, late take-off `0x56`, rail grab `0x2c` |
| `AIR.md`, `FLIP.md`, `LANDING.md`, `TRICK.md`, `FACETRICK.md`, `LEFTOVER.md` | mode 6 in the air; the upside-down and landing arms; what makes a touchdown clean; the trick input and state 1; face and lip tricks; states `0x57` and `0xf` |
| `CARRIED.md`, `AIRFIX.md` | items carried between plans and their fixes |
| `WAVE_QUERY.md`, `WAVE_TIMELINE.md` | the wave surface query; the wave's clock, life, break stages and render columns |
| `WAVEMESH.md` | the drawn wave: it is the gameplay section; column and row tables, the ring, vertex colour, translucency mask, foam weight, the two-pass shader |
| `CAMERA.md` | the player's chase camera (BEACH_CAM: default, curl and prone branches, the spring), the wipe-out camera WIPEOUT_CAM_2, left-breaking waves, where TEAEVE's wave file comes from |
| `VISUALS.md` | the board spray sheet, particles, wake, sky and distance, fog, the CubeEnv reflection, the board shadow, rider lighting by day and night |

## Run it

From the repo root, in PowerShell:

```powershell
# 1. Start whatever isn't running yet and place the windows side by side.
python tools/compare/launch.py --demo            # --release for the faster build

# 2. Grab both, 10 times a second for 10 seconds.
python tools/compare/capture.py --run bells-1 --interval 0.1 --duration 10

# 3. Make pairs/*.png and index.html.
python tools/compare/compose.py bells-1
start captures/compare/bells-1/index.html
```

The real game boots to its menus. Getting it onto Bells is still something you
do by hand. Its attract-mode demo plays if you leave it on the title screen.

## What each piece does

| file | job |
| --- | --- |
| `launch.py` | Starts the real game through `launch_real.sh` only if `pgrep` finds no `ksps.exe` in WSL. It never kills anything. Starts the viewer on `--beach` (default BELLS) only if no "KSPS viewer" window is open. `--demo` sets `KSPS_DEMO=1`. Then it moves the real window so its 640x480 picture sits at (16,64) and sizes the viewer's client area to match beside it. `--arrange-only` just re-places the windows. |
| `launch_real.sh` | `play.sh` without the `pkill`: if the game is already running it exits. |
| `capture.py` | Writes `real/NNNNN.png` and `ours/NNNNN.png` for each tick (same index means same tick), plus `frames.csv` (grab times in seconds from tick 0, real-vs-ours skew, lateness) and `meta.json`. |
| `xgrab.py` | Runs inside WSL. Reads the game's window straight out of the X server. `capture.py` drives it. `python3 xgrab.py --probe` lists X windows. |
| `compose.py` | Builds `pairs/NNNNN.png` (real on the left, ours on the right) and `index.html`. |
| `wincap.py` | Shared Win32 code: finding windows, placing them, grabbing, and PNG read/write. |
| `demo_snaps.py` | Runs inside WSL. While the real game's attract mode plays a demo, grabs its window every N s, named by replay time and cursor, with an index of the rider's position (pair with the viewer's `KSPS_DEMO_START`). |
| `view_scan.py`, `mirror_live.py`, `cam_scan.py` | Run inside WSL. Find the real game's view and projection matrices in memory, and project the rider into live grabs through them; the "Is the picture mirrored?" evidence in `REAL_TAP.md`. |
| `probe_real.py`, `record_probe.sh`, `probe_summary.py` | Scripted probes of the real rider (coast, held turns, launches, limits) with the tap running, and their summaries: `PROBES.md`. |

### Where the real game's pixels come from

`capture.py --real-source x11` is the default. On the Windows desktop the game is
a WSLg RAIL window, titled `[WARN:COPY MODE] ksps - Wine Desktop (Ubuntu)`, and
how often it repaints is erratic. Measured a few minutes apart, it ran anywhere
from about 1 to 28 updates/s, while reading the same window from the X server
inside WSL gave 30-34 changes/s every time. So `xgrab.py` reads it there and
ticks on wall-clock time. `capture.py` waits for xgrab to report it is ready,
measures the WSL-to-Windows clock offset over a pipe (it has been 0.0 ms, with a
0.5 ms round trip), and records the offset in `meta.json`. In tests the real and
ours grabs landed within 8–30 ms of each other at worst. Per-tick skew is in
`frames.csv`.

`--real-source window` grabs the WSLg window on Windows instead. With the
default `--method screen`, one screen copy covers both pictures, so the two
sides are exactly the same instant. The catch is that the real side may repeat
frames. `capture.py` reports how many ticks were unchanged on each side, so you
can see when that happens.

### How the rebuild is grabbed

`--method screen` (default) copies the screen region. Both windows are pinned
topmost for the run, but don't drag anything over them or move them during a
run. `--method print` uses PrintWindow, which works even when the window is
covered, but it takes about 90 ms per grab of the Bevy window, so keep the
interval at 0.2 s or more.

The debug viewer draws only about 9 fps, so at 10 ticks/s some "ours" frames
repeat. `launch.py --release` uses the release build and builds it if it's missing.

## Viewer options

Environment variables the viewer reads for captures. All are off by default:
with none of them set, the viewer behaves as it always has, except that its
picture is now mirrored left to right to match the real game, which renders
left-handed (`REAL_TAP.md`, "Is the picture mirrored?"). The flip is applied to
the finished picture only: the 3D camera draws into an offscreen image, shown
flipped behind the debug text, so the text reads normally and `KSPS_CAPTURE`
frames are what the window shows. The world, physics, telemetry and replays
are unchanged.

| variable | effect |
| --- | --- |
| `KSPS_DEMO=1` | starts the beach's demo playing (what `launch.py --demo` sets) |
| `KSPS_DEMO_START=<seconds>` | starts demo playback that far into the recording, clamped to its length. Only the demo's clock moves; the wave timeline still starts at 0 |
| `KSPS_NO_OVERLAY=1` | hides the debug text panel, which the real game has no counterpart to |
| `KSPS_NO_MIRROR=1` | draws the picture unmirrored, the way the viewer did before the flip (right-handed, every wave the other way round from the real game's), for comparing against older captures |
| `KSPS_WINDOW=WxH+X+Y` | client area W x H physical pixels with its top-left at screen (X, Y); `WxH` alone sets the size only, and offsets may be negative (`+-8+0`). Pins the scale factor to 1 and makes the window frameless, because winit places a window by its outer frame and only a frameless one puts the client corner exactly where asked. A spec it cannot read is reported and ignored |

For example, a frameless 640x480 viewer at (672, 64) with no overlay, playing
the Bells demo from 20 s in:

```powershell
$env:KSPS_WINDOW = "640x480+672+64"; $env:KSPS_NO_OVERLAY = "1"
$env:KSPS_DEMO = "1"; $env:KSPS_DEMO_START = "20"
target\release\ksps-viewer.exe "Kelly Slater's Pro Surfer/Game/Data/BEACHES/BELLS.ST2"
```

Build the release viewer with `cargo build --release -p ksps-viewer`. On a
60-second `KSPS_RIDESTATS` run on Bells (3601 frames, one simulation step per
drawn frame, so the wall time gives the frame rate; start-up included) the
release build took 142 s, about 25 fps, against the debug build's 312 s,
about 11.5 fps. The release
build roughly doubles the rate, but it still draws fewer than 30 frames a
second.

## The page

`index.html` has a scrubber, Play/Pause, and five modes: side by side,
difference (`|real − ours|` via CSS `mix-blend-mode`, so it works from
`file://`), blink (adjustable period), real alone, and ours alone. Keys:
←/→ step, Shift+←/→ step by 10, Space plays, 1–5 switch modes. Add
`#i=40&m=diff` to the URL to open on a given frame and mode.

The page loads frames by relative path, so keep it in the run folder.
`compose.py --embed` inlines everything into one movable file, but at
roughly 1 MB per pair.

## Sizes

PNGs are written with fast compression and run about 0.5 MB per frame per side.
A 20 s run at 10/s comes to roughly 440 MB including the pairs (skip them
with `--no-pairs`). Delete old runs.

## Known failure modes

- **Capturing a WSLg window through its window DC** returns black or stale
  pixels. That's why grabs are screen copies, PrintWindow, or X-side reads.
- **The real window's frame.** The RAIL window has a transparent shadow
  margin plus Wine's grey title bar. `wincap.find_framed_content` finds
  the 640x480 picture inside by looking for the grey (191,191,191) frame. If
  WSLg changes its decorations, that detection will fail with a clear error.
- **Windows 11 rounded corners** clip the viewer's bottom corners. Both scripts
  switch rounding off for that window (`DWMWA_WINDOW_CORNER_PREFERENCE`).
- **Window titles** are what the scripts look for: `Wine desktop` and
  `KSPS viewer`. Another window with those words in its title would confuse them.
