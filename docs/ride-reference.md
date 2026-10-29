# What a real ride measures

Every number here is produced by `cargo run --example takeoff -p ksp-formats`
from the shipped demo replays, and the viewer's `KSP_RIDESTATS` harness prints
its own figures in the same units beside them. **Compare Bells against Bells.**

## Why this file exists

Six of the reference numbers this project tuned against were measuring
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

The pattern in all six: a figure quoted from one measurement and compared
against a differently-computed one. The rule that follows is the first line of
this file — one wave, one formula, both sides.

## The Bells recording (REPLAY8, wave `bells` at scale 0.95)

On-water frames, teleports over 60 units a second rejected, same as the
harness.

| | value |
| --- | --- |
| speed (displacement rate) | p50 10.51, p90 18.45 |
| along-crest rate | p10 1.50, p50 7.12, p90 15.49 |
| crossing rate | p10 1.14, p50 6.48, p90 13.19 |
| change in height | p10 0.07, p50 1.44, p90 5.54 |
| dy/dz | 0.22 |
| path turn | p50 94.5 on water, 85.6 every frame, p90 245.8 |
| path radius | p50 6.89 on water, 6.55 every frame |
| board yaw | p50 124–150, p90 217–235, max 494–500 |
| rider x | min 21.9, p10 40.5, p50 63.1, p90 82.3, max 96.1 |
| row | min 0.59, p50 3.11, p90 7.90, max 10.73 |
| covered, one ride | 78 x 29 units, path 669 |
| reverses across the face every | p10 0.33s, p50 0.60s, p90 1.27s |
| off the face | 0.0% |
| behind the wave (zone 0) | 2.0% of frames, 2 visits, 0.13s and 0.73s |

Zone shares, pooled across the replays: 0x0e 31%, 0x06 28%, 0x03 17%,
0x0b 13%. Zone 1 — under the lip — never appears, and zone 9 is under 2%.

## Take-offs and airs

56 take-offs across the three replays; 39.2% of frames clear of the water.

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

A 180-second `KSP_RIDESTATS` run on Bells, against the REPLAY8 column above.
Updated when it moves; the commits carry the detail.

| | ours | the demo | |
| --- | --- | --- | --- |
| crossing rate (steering frames) | 5.88 | 6.48 | 9% low |
| path radius | 5.88 | 6.55 | 10% low |
| along-crest rate | 6.71 | 7.12 | 6% low |
| off the face | 1.7% | 0.0% | ok |
| path turn | 75.9 | 85.6 | 11% low |
| board yaw | 184.8 | 124–150 | 25% high |
| speed (displacement) | 12.04 | 10.51 | 15% high |
| reverses across the face | 0.93s | 0.60s | 55% slow |
| airborne | 29.8% | 39.2% | 24% low |
| zone 0x06 | 33.5% | 28% | ok |
| zone 0x0e | 45.8% | 31% | high |
| zone 0x03 | 2.3% | 17% | low |
| zone 0x0b | 5.1% | 13% | low |
| change in height | 0.36 | 1.44 | 75% low |
| covered per ride | 133 | 78 | 70% wide |

Two rides in three minutes, both over fifty seconds.

### What the remaining gaps are known to be

**The air share is the tail of the launch.** Launches match (60 in three
minutes against 54) and the median air duration matches (0.99s against 1.00s),
but every air of ours is the same parabola, because the launch rise is the
constant 7.125 of the row Bells picks out. Theirs reach 2.27s at p90, and
54 x 1.31 mean is their 39.2%. The tail is the other arm of the same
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
