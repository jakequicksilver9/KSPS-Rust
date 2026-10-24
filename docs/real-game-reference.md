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
