# What the real game looks like

Reference frames live in `captures/` (gitignored — game imagery is never
committed). They were taken from the real game running under Wine in WSL; see
`tools/play.sh` and the `running-the-real-game` memory for how that is set up.

The frame this is written from is a tailslide at Sebastian Inlet, score 17336,
captured at the game's own 640x480.

## What the real game does that this rebuild does not

**The water has a surface.** Both the flat water in front and the wave's own
face carry a fine ripple texture that catches the light and breaks up the
colour. Our water is a flat colour gradient with nothing on it. This is the
`wtcnormal` animated normal map (110 frames) plus the `CubeEnv` reflection,
recovered but never built. It is the single largest visual difference and it
is not subtle — it is the difference between water and a painted surface.

**The wave has a crest line and a pitching lip.** The real wave reads as a
wall with a sharp top edge, and where it breaks the lip throws forward and
over, trailing a volumetric plume of spray. Our wave is a smooth rounded dune:
the cross-section carries the right heights but nothing sharpens the crest, so
there is no edge for a lip to pitch from. Worth checking whether the authored
profile really is that smooth or whether our spline fit is rounding a corner
the data has.

**The lip is translucent.** Light comes through the back of the wave where it
is thin, which is most of what makes it read as water rather than a green
wall. We render the surface opaque.

**Whitewater is volumetric.** The real break throws a three-dimensional plume
and leaves a foam trail on the surface. Ours draws a flat white sliver, and
the spray sheet renders as a detached polygon beside the rider -- a bug in
`spray.rs`, whose `HALF_WIDTH` is invented because we sample the board's centre
line rather than its rails.

**Scale.** The wave stands about twice the rider's height here, with the rider
on the face and the crest well above him. Ours fills a third of the frame as
an undifferentiated mass. Our measured ride heights are in the recordings'
range, so this is likely about the *shape* reading flat rather than the
geometry being wrong.

**Colour.** Teal-green at Sebastian against our saturated blue. Per-beach, so
it probably comes from the beach's own material or light, not a global.

## What matches already

The camera. Close behind, slightly above, looking along the line of the wave —
our recovered camera (`CAM_BACK` 5.8, `CAM_HEIGHT` 1.0, 72 degrees, the
two-pole smoothing from `FUN_004df3e0`) puts the view in the same place.

The rider and board models and their animation, which come from the game's own
data.


## The speed comparison may not be comparing the same thing

Our rider's speed on the water runs p50 13.2, p90 14.5, max 18.3. The
Bells recording runs p50 10.5, p90 18.5, max 32.3, and splitting it by
whether the rider is clear of the surface shows the fast frames are **on
the water**, not airborne -- so tricks do not explain it.

Several candidates have been ruled out by measurement: there is no speed
clamp binding (`top_speed` is 30 and we peak at 18.3); in-plane gravity is
applied in full; the grab rail is not what real riders use, because states
0x30 and 0x31 never appear in the demo state census; and the on-water
height range matches, so they are not taking deeper drops.

What is left is a frame of reference. The recordings' speed is computed
from **world position deltas** between samples, so it includes any motion
the wave itself gives the rider. Our figure is the length of `surfer.vel`,
which is his velocity across a wave this project holds still -- the break
travels through the geometry but the grid does not translate. `SpeedX` is
12 at Bells, and a rider carried at even half of that would account for
most of the gap at both the median and the top end.

Measured, and it matters more than expected. Taking `SpeedX` off the x
component of the recordings' world velocity gives

```text
speed on the water   p50 10.51  p90 18.45  max 32.25
speed vs the wave    p50 16.50  p90 25.10  max 34.95
```

so the frame changes the median by sixty percent -- and it changes the
*direction* of our error. Against the world figure ours is too fast at
13.2; against the wave-relative one it is too slow. The sign of the
correction is not settled either: subtracting the wave's travel raises the
figure rather than lowering it, which means the recorded riders are moving
against `+x` on this beach, and the crest mirroring makes that easy to get
backwards.

Before tuning any force constant to close this, that has to be settled:
either measure the recordings' speed *relative to the wave*, or establish
whether the engine's grid translates. Tuning against a number that
includes a carry we do not model would push every constant the wrong way,
which is the same mistake as the four metrics that have already had to be
corrected.
