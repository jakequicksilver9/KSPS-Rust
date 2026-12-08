# What a real ride measures

Every number here is produced by `cargo run --example takeoff -p ksps-formats`
from the shipped demo replays, and the viewer's `KSPS_RIDESTATS` harness prints
its own figures in the same units beside them. **Compare Bells against Bells.**

## Why this file exists

Eleven of the reference numbers this project tuned against were measuring
something other than what they were compared to. Each one sent work in the
wrong direction for a while, and three of them were quoted in commit messages
as settled facts. They are listed here so the mistake is not repeated.

| the reference | what it actually was | the real figure |
| --- | --- | --- |
| `\|change in height\| p50 2.1..3.6` | pooled over three waves, counting airborne frames | Bells, on water: **1.44** |
| `off the face`, 20–33% | a slope test — `slope < 0.15`, which the trough passes | the real test: **1.7%** against their 0.0% |
| `covered 167 x 29` | a bounding box over four rides and three minutes | per ride: **91** against their 78 |
| `crossing rate 3.45` vs 6.48 | ours counted airborne frames, where `0x12` zeroes the across velocity | on water both sides: **6.22** against 6.48 |
| `path turn p50 26-72` | a hardcoded string from another example | Bells: **94.5** on water, 85.6 every frame |
| `turn rate p50 172-293` | pooled, and not the board's own yaw | Bells board yaw: **124–150** |
| demo speed `p50 10.51` | `demozones`' **mirrored** pass, the column order this file's own frame-of-reference section rejects | as recorded, on-water pairs: **11.55** (p90 18.98) |
| airborne `39.2%` | pooled over the three replays | Bells: **37.2%** |
| zone shares `0x0e 31%, 0x06 28%, 0x03 17%, 0x0b 13%` | pooled over the three replays | Bells: **0x06 36.4, 0x0e 34.1, 0x03 15.1, 0x0b 11.4** |
| the rebuild's rates in "Where the rebuild stands" | measured per frame by the harness, against the demo's one sample per four frames | both every fourth frame, through `diff.py` |
| crossing rate `5.88` vs 6.48 | ours over steering frames only (landing timer run out), theirs over every on-water pair | both over every on-water pair |

The pattern in all eleven: a figure quoted from one measurement and compared
against a differently-computed one. The rule that follows is the first line of
this file — one wave, one formula, both sides. The last five were found by
`tools/compare/diff.py`, which runs one function over both sides' telemetry,
and the table in "Where the rebuild stands" is now that tool's output rather
than figures copied from two programs.

## The Bells recording (REPLAY8, wave `bells` at scale 0.95)

On-water frames, teleports over 60 units a second rejected, same as the
harness. Every rate here is over the recording's own interval, one sample per
four frames; `diff.py` reproduces each of them to the printed digit from
`rpl2csv`'s CSV with `--clock frames`.

| | value |
| --- | --- |
| speed (displacement rate) | p50 11.55, p90 18.98 |
| along-crest rate | p10 1.50, p50 7.12, p90 15.49 |
| crossing rate | p10 1.14, p50 6.48, p90 13.19 |
| change in height | p10 0.07, p50 1.44, p90 5.54 |
| dy/dz | 0.22 |
| path turn | p50 94.5 on water, 85.6 every frame, p90 245.8 |
| path radius | p50 6.89 on water, 6.55 every frame |
| board yaw | p50 124–150, p90 217–235, max 494–500 |
| rider x | min 21.9, p10 40.5, p50 63.1, p90 82.3, max 96.1 |
| row | min 0.59, p50 3.11, p90 7.90, max 10.73 -- **pooled over the three replays** (`takeoff`'s n=1602 on-water frames), not Bells alone; no Bells-only figure has been printed yet |
| covered, one ride | 78 x 29 units, path 669 |
| reverses across the face every | p10 0.33s, p50 0.60s, p90 1.27s |
| off the face | 0.0% |
| behind the wave (zone 0) | 2.0% of frames, 2 visits, 0.13s and 0.73s |

Zone shares on Bells, of on-water samples as recorded: 0x06 36.4%, 0x0e
34.1%, 0x03 15.1%, 0x0b 11.4%, 0x00 2.0%, 0x05 1.1% (`diff.py`, and
`demozones`' as-recorded pass agrees). Zone 1 — under the lip — never
appears. Airborne: 37.2% of Bells samples (389 of 1046).

## Take-offs and airs

56 take-offs across the three replays; 39.2% of their frames, **pooled**,
clear of the water (Bells alone: 37.2%). The zone and row of the take-off,
the rise and the speed as he leaves are pooled over the three as well.

| | value |
| --- | --- |
| take-offs, Bells | 21 in ~70s (54 per 180s) |
| zone taken off from | 0x0b 44.6% of take-offs on 12.9% of frames (3.47x), 0x03 1.50x, 0x06 0.84x, 0x0e **0.06x** |
| row taken off from | p10 2.98, p50 4.46, p90 6.08, max 9.01 |
| rise in the frame he leaves | p10 1.36, p50 10.21, p90 22.98 |
| speed as he leaves | p50 20.81, about twice cruising |
| apex above the take-off | Bells p50 2.17; Mundaka 5.11; Pipeline 5.82 |
| flight | Bells p50 1.00s; Mundaka 1.27s; Pipeline 1.53s |
| speed kept through a landing | Bells p50 **129%**, never below 97%; Pipeline 127% |

Two independent readings of the Bells launch agree on the rise: an apex of
2.17 needs 7.90 at the airborne gravity of 14.4, a flight of 1.00s needs 7.20.
That picks out the `VERTICAL_MODEL` row `y = 9.5, z = -1.4; z = min(z, 0),
y *= 0.75` — a fixed 7.125. Mundaka and Pipeline want 12.1 to 13.0 by both
readings, so they take a different arm of it.

Mundaka's replay drops frames (1.55 keys a frame, Pipeline 1.48), so its
speeds are not usable; its landing figure of 51% is an artefact of that.

## What the frame of reference is

The recordings' positions are in the wave grid's **own** frame, as recorded.
Tested by height residual: as recorded, the rider's y sits within one unit of
the cross-section at his x for 92% of samples (p50 0.26); reversing the column
order gives 60% (p50 0.66). Reversal does put the riders on the authored face
and is tempting for that reason — it moves the face-and-lip share from 7.4% to
70.7% — but scoring a mapping by how much face it finds assumes the answer,
since any transform landing the samples in columns 2..8 scores well. The
height is the test that does not assume it.

So the riders really are out on the shoulder, at columns 10.2 to 12.4 of
fifteen, and the authored lip zones are not where they ride.

## Where the rebuild stands

**This table is generated, not assembled.** Every figure in it comes from
one run of `tools/compare/diff.py` over a 180-second `KSPS_RIDESTATS` run's
telemetry and REPLAY8's: the same function, the same filters, both sides
decimated to one sample per four frames, on-water pairs only for rates, time
as frames at 60 (which is what reproduces `takeoff`'s figures above to the
digit). Regenerate it, from the repository root, with:

```powershell
cargo build --release -p ksps-viewer
cargo run -p ksps-formats --example rpl2csv -- "Kelly Slater's Pro Surfer/Game/Data/DEMOS/REPLAY8.RPL" captures/compare/demo_bells.csv
$env:KSPS_RIDESTATS = "180"; $env:KSPS_TELEMETRY = "captures/compare/rebuild_bells_180.csv"
target\release\ksps-viewer.exe "Kelly Slater's Pro Surfer/Game/Data/BEACHES/BELLS.ST2"
python -I tools/compare/diff.py captures/compare/rebuild_bells_180.csv captures/compare/demo_bells.csv --labels rebuild,demo --clock frames
```

and copy its rows across; do not edit a figure by hand. The harness's own
printout agrees with `diff.py --stride 1` on the same run to the printed digit,
but it is per frame, so it is not this table.

Generated 2026-11-12, at the code of that date.

| | ours | the demo | ours vs theirs |
| --- | --- | --- | --- |
| crossing rate p50 (on water) | 5.04 | 6.48 | -22% |
| crossing rate p10 | 0.96 | 1.14 | -16% |
| crossing rate p90 | 12.48 | 13.19 | -5% |
| path radius p50 (every frame) | 5.81 | 6.55 | -11% |
| path radius p50 (on water) | 6.25 | 6.89 | -9% |
| along-crest rate p50 | 6.50 | 7.12 | -9% |
| path turn p50 (every frame) | 78.92 | 85.64 | -8% |
| path turn p50 (on water) | 101.30 | 94.48 | +7% |
| path turn p90 (on water) | 227.38 | 245.76 | -7% |
| speed (displacement) p50 | 12.66 | 11.55 | +10% |
| speed (displacement) p90 | 13.84 | 18.98 | -27% |
| reverses across the face p50 | 0.87s | 0.60s | +44% |
| airborne share | 31.0% | 37.2% | -17% |
| take-offs per minute | 19.01 | 17.97 | +6% |
| flight p50 | 0.93s | 1.00s | -7% |
| change in height p50 | 0.37 | 1.44 | -74% |
| change in height p90 | 2.23 | 5.54 | -60% |
| dy/dz | 0.07 | 0.22 | -67% |
| covered per ride p50 (x span) | 144.33 | 77.87 | +85% |
| zone 0x06 (on-water samples) | 39.6% | 36.4% | +9% |
| zone 0x0e | 40.9% | 34.1% | +20% |
| zone 0x03 | 3.6% | 15.1% | -76% |
| zone 0x0b | 4.3% | 11.4% | -63% |
| zone 0x0d | 6.4% | 0.0% | |

Three rides in three minutes (the demo is one ride of 70 seconds).

Not in the table because the CSV cannot carry them on the demo's side: board
yaw (needs the rotation), off the face (needs the wave), and the crossing
rate on steering frames only (needs the landing timer). The harness still
prints its own versions of those, per frame; they are not comparable with
`takeoff`'s figures without the same care, and are not quoted here.

### What the remaining gaps are known to be

**The air share is the tail of the launch.** Launches match (19.0 a minute
against 18.0 in the table above) and the median flight nearly does (0.93s
against 1.00s), but every air of ours is the same parabola, because the
launch rise is the constant 7.125 of the row Bells picks out. Theirs reach
2.27s at p90, which is what carries their air share to 37.2% against our
31.0%. (This paragraph used to set 54 Bells take-offs against the pooled
39.2%; see the table at the top.) The tail is the other arm of the same
`VERTICAL_MODEL` row -- the one Mundaka and Pipeline take, wanting 12.1 to
13.0 -- and which arm fires is gated on a dot product against 0.93 and a test
not yet recovered.

**The height rate and the upper zones trade against the turn shape.** Fitting
`GRIP` to their crossing rate and radius (1.8 rather than 3.0) costs the
height rate, 1.19 down to 0.36, and the time spent in zones 0x03 and 0x0b. The
rider works a lower, flatter band than theirs while turning the right shape.

**The crest coverage is partly the pilot.** It is the pilot's station-keeping
tail, not the physics: the median distance from the break is 38.6 units
against an intended 32, and the p90 is 73.7, because an air carries him for a
second with no steering.
