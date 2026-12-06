# Live notes: the runbook of the agent that drives the real game

Short, practical, kept current by the live agent. Evidence lives in REAL_TAP.md,
PROBES.md, TAKEOFF.md, LIMITS.md; this file is what to type and what bites.

## Lease

- `python3 tools/compare/lease.py acquire --owner NAME --task T --minutes N [--writes]`
  (in WSL, from the repo). Every attaching command then needs
  `KSP_LEASE_OWNER=NAME` inside the same `bash -c`.
- `renew` takes **only** `--owner` (no `--minutes`; with `--minutes` it exits 2
  with "unrecognized arguments", and a `&&` chain behind it never runs).
- `release --owner NAME` runs the recover path first.

## Where recordings go

- New recordings: `captures/compare/plan5_*.snap` (+ `.log`, `.cells.json`).
  New recordings go to `captures/compare/`, never `captures/compare/snap/`: that
  folder is the gate's input set and is read-only. (The first
  plan-5 Sebastian files, `snap/plan5_{duck,spin,bog30,e30,late}_*`, went
  there before this rule; they were left in place. The `e30` and `late`
  files hold a header and no records: those runs never reached their target.)

## Switching beach

Restart, then drive the menus: `WINEPREFIX=/root/kspwine wineserver -k`,
`setsid bash tools/compare/launch_real.sh &`, wait ~20 s, then
`drive_real.py --to-freesurf --beach-keys "..."`. On this profile the map cursor
starts on Sebastian: `"Right"` -> INDOOR (Wave House), `"Right Right"` -> TRESTLES.
A restart also undoes every live write.

## Shell pitfall

`wsl.exe -d Ubuntu -- bash -c '...'` from Git Bash: shell variables set inside
the string (`S=...; $S`, `for` loop variables) came through empty. Put
multi-step jobs in a script file and run `wsl.exe -d Ubuntu -- bash file.sh`.

## Driving

- The game runs at Sebastian on this profile unless switched; `tap_real.beach_name`
  reads the beach. Keys are X keysyms: `f`, `g`, `j`, `Left`, `Right`, `Up`, `Down`.
- `coverage_real.Rig` = attach + fixed step + h pin + query tap + key injector;
  `Rig.keys([...])` holds exactly that set. A key is seen one record later.
- Holding F continuously from state 4 does **not** stand the rider up: 4 -> 6
  (with an arrow) and he washes in to 0x54. Tap F (a few frames down, then up).
- State 4 (get-up clip) lasts ~141 frames at Sebastian; the respawn glide
  carries the rider from z -8.7 to -5.2 meanwhile and nothing steers it.
- Prone, Up paddles toward +z (the face); Down does not move him back
  (he drifts to z ~4.9 and sticks); turning 180 deg prone takes ~90 frames.

## Reaching rare states (plan 5, measured at Sebastian)

| state | how | dwell |
|---|---|---|
| 0x07 | prone (5/6), G held, Left until the board heading has z > 0.707, Up to paddle; needs body z > marker 0x2b z | ~166 records, ends back in 5 near the spawn |
| 0x2c (0x2b) | standing (4a/1c/3d/32), G + F + Right (Left) pressed in the same frame and held: class 0x15b8 = 5 -> 0x31 -> 0x2c. 0x31 never shows at a stop; in 8 of 18 entries the records go straight 0x4a -> 0x2c | 50+ records, ends by release or the 14.45 rad crash |
| 0x30 | bogged: Down + Left held (4a -> 47 -> 53); in 0x53 add F (F + stick while the backward timer is past 0.65 X) | exactly 1 record per entry, always followed by 0x32 (0x29 never seen) |
| 0x30 via 0xe | not visible: 0xe -> 0x30 -> 29 chains inside one frame | 0 |
| J during an F-turn or rail grab | 0x2a / 0x2c, then J | 0x3e (mode 5) on the J record in every trial |
| 0x56 (forced) | `lease`-backed write `P+0x2c := 0x56` 10 records into state 2 (after `gamectl.py --backup`) | 51 records, then 0x54 |
| 0x56 | not reached naturally: needs trunc(3 ratio) >= 5 at take-off **and** at the end of the stand-up clip; the ratio falls ~1.1 over the clip and is at most ~2.15 when state 4 ends | - |

The ratio (TAKEOFF.md 2.1) can be read live: `sp.z = f32[P+0xdfc]`,
`node.z = f32[*(*(P+0xe18)+0x4c)+0x38]`, marker z = `f32[0x952268 + 32 idx + 0x10]`;
it reproduced 0x168 on every take-off tried.

The restart-gate test needs `0x71c084 := 0` as well as `0x71c07c > 0x71c080`:
the byte `0x71c084` appears to be set in free surf.

State 7 and the clock `0x71c07c`: it read 4401 s before any write and rose
with the game; on a 0x07 entry it jumps by +5.0 and then holds for the
state's ~166 records. `0x71c080` read 0.0 throughout. Writing `0x71c07c` to
1.0 mid-state did not change the dwell (166 records either way).

## Scratch drivers

The plan-5 drivers (`l1.py`, `trials.py`) were scratch scripts, not committed:
per-frame policies on top of `coverage_real.Rig`/`Recorder`, recording only
around the target states (30 stops before, 20 after) so frames have gaps.
