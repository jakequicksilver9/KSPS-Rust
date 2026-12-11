# All-beach graphics gap audit (2026-12-10)

Viewer built from `lane/gap-audit` at ab01fea (no source edits), run once per beach stash (25) with
`KSPS_SEED=1 KSPS_NO_OVERLAY=1 KSPS_WINDOW=640x480 KSPS_CAPTURE_EVERY=0.75 KSPS_CAPTURE_COUNT=28` and
`KSPS_INPUT_REPLAY=ride.csv` (paddle 4 s, stand, lean right 1 s, lean left 1 s, neutral).
Real frames are the free-surf gameplay grabs in `captures/compare/gfx-ref/<dir>/` (no demo frames).

Everything is under `C:\Projs\KSPS\captures\compare\gfx-audit\`:

- `sheets/all_beaches.png` : one real | ours pair per beach (real riding frame, ours `frame_08`).
- `sheets/pair_<STASH>.png` : top row six real frames, bottom row ours frames 05 07 08 09 10 18.
- `ours/<STASH>/frame_NN.png` : the 28 raw frames; `ours/<STASH>.log` : the viewer log.
- `runall.sh`, `pairs.sh`, `sheet.py`, `ride.csv` : how it was made.

Limits of this audit: the ride script is one fixed input, so our ride lasts about 3 s (stand at 5.4 s,
wiped out or bogging by 7 to 8.4 s on most beaches) and the camera poses are not matched to the real
frames. Comparisons are by eye on similar situations, not pixel measurements. The real frames use
several surfers (wetsuits on the cold beaches); ours always shows the default surfer, so "rider" rows
below are about lighting and scale, not outfit.

## Crashes, missing assets, beaches that do not run

No panics; all 25 runs exited 0 with 28 frames. But four beaches do not give a rideable scene:

| Stash | Symptom | Log line |
|---|---|---|
| TEAEVE | No water and no wave at all: sky dome over a grey void with a tiny island | `TEA EVE.BEACH names TEAEVE.WAVE, which is not in this stash` |
| OPENSEA | Same grey void, a small blue blob; no session | `no session on OPENSEA (OPENSEA.BEACH has no wave row 0)` |
| GLAND | Wave draws, but no engine session: old rider stands still on the flat, input replay rejected | `no session on GLAND (no GLAND.BEACH under ...)` then `KSPS_INPUT_REPLAY: ... no row with a position to start from` |
| GLAND2 | Same as GLAND | `no session on GLAND2 (no GLAND2.BEACH ...)` |

Other asset warnings:

- COSMOS: `SKY.DDS: unsupported texture format: R5G6B5` (the galaxy sky is missing, see below) and `CubeEnv: none readable`.
- CURRENSP: `DOCK.DDS: unsupported texture format: R5G6B5`.
- MAVERICK, MAVBIG, OPENSEA: `CubeEnv: none readable for this beach`.
- Every beach: one `Mesh ... contains no vertices` and one `Mipmap levels for texture are 0` warning (harmless as far as seen).

## Gaps common to nearly every beach, most visible first

1. **No spray, wake or carve trail.** Every real riding frame has a white wake line behind the board and
   a translucent spray fan on turns; ours has none on any beach. This is the single most consistent
   difference. (`sheets/all_beaches.png`, any pair.)
2. **Wave is too small and the lip is a thin blade.** Real waves stand well over the rider with a thick
   pitching lip and a round barrel; ours is about rider height, the lip is a thin sheet, often with a
   saw-tooth edge (`ours/KIRRA/frame_09.png`, `ours/KIRRA2/frame_10.png`, `ours/INDOOR/frame_09.png`,
   `ours/PIPELINE/frame_08.png`). No in-tube view is reachable.
3. **The wave's open end is visible.** After the rider passes the curl the camera looks at the end of
   the wave as a cut-off hollow shell with a hard grey rim (`ours/MUNDAKA/frame_09.png`,
   `ours/MUNDAKA2/frame_09.png`, `ours/JAWS/frame_10.png`, `ours/JAWSBIG/frame_08.png`).
4. **Face colour is one saturated teal on most beaches**, where the real face takes the beach's own tone
   (grey-green, olive, navy, near black). Worst on CURRENSP, CORTESBA, MAVERICK, BELLSNIG, TEANIGHT, KIRRA.
5. **No sun, moon or sky glitter on the flat water.** Real flat water carries strong specular ripples in
   the light's colour (orange at Currens and Kirra dusk, white at Bells night, purple at Cosmos, yellow
   at Trestles); ours is an evenly lit ripple texture.
6. **Flat stray polygons.** A flat teal or blue quad sits beside the wave or at the shoreline on
   JEFFERSO (`frame_05`, `frame_09`), KIRRA2 (`frame_05`), TEAHUPOO (`frame_08`, `frame_18`), MUNDAKA2
   (`frame_09`), PIPELINE (`frame_08`), JAWSBIG (`frame_05`, `frame_08`); a dark slab crosses the sky
   on MAVERICK (`frame_05`, `frame_07`) and MAVBIG (`frame_05`, `frame_07`).
7. **Camera after the ride.** Once the rider bogs or falls the camera ends up over the back of the wave,
   inside it, or pointed at the shore scenery (`ours/CURRENSP/frame_09.png`, `ours/JAWS/frame_08.png`,
   `ours/CORTESBA/frame_08.png`, `ours/JEFFERSO/frame_10.png`). Real keeps the rider low on the face
   with the wave filling the frame. Part of this is the ride itself going wrong (bogging at ~7.5 s).
8. **Foam.** The curl foam is a blown-out white patch (BELLSNIG, ANTARCTI, KIRRA); the real white-water
   line along the broken section and the foam streaks up the face are missing.
9. **Weather.** No rain on JEFFERSO and CORTESBA.
10. **Rider scale and light.** The rider is drawn smaller in frame than real (camera sits further back)
    and is nearly unlit on the night beaches (COSMOS, TEANIGHT). The board shows a teal tint or dark
    disc under it on several beaches (`ours/SEBASTIA/frame_09.png`, `ours/INDOOR/frame_10.png`).
11. **Underwater wipe-out view** exists and is close in kind; it lacks the real one's bubbles, fish and
    caustic brightness (`ours/SEBASTIA/frame_10.png` vs `gfx-ref/sebastian/real-02.png`).

## Per beach, worst first

Each line: sheet, then differences in order of visibility.

1. **TEAEVE** (`sheets/pair_TEAEVE.png`): no water or wave drawn at all. Sky is right.
2. **OPENSEA** (`sheets/pair_OPENSEA.png`, no real ref): no water, no session.
3. **GLAND, GLAND2** (`sheets/pair_GLAND.png`, `sheets/pair_GLAND2.png`): no session, so no ride. Water is a
   pale cyan where real is deep blue (GLAND) or dark teal (GLAND2); palm beach not in view; a curtain-like
   sprite beside the rider in `ours/GLAND2/frame_05.png`; streaked face in `frame_18`.
4. **CURRENSP** (`sheets/pair_CURRENSP.png`): flat water is near-white pale blue, real is dark teal with
   orange sun glitter; face is mint green, real dark teal; camera ends over the back looking at the hills.
5. **CORTESBA** (`sheets/pair_CORTESBA.png`): water bright cyan, real is dark navy storm water; no rain;
   frames 08 to 10 show stretched dark streaks where the camera sits in the fold of the wave.
6. **COSMOS** (`sheets/pair_COSMOS.png`): galaxy sky missing (only the star field), so the purple
   reflections that define the real water are gone; rider unlit; no glowing spray.
7. **TEANIGHT** (`sheets/pair_TEANIGHT.png`): bright line squiggles cover the whole sky (real shows only
   stars and a red horizon glow); no fire trail or lava lip; face is teal, real is near black; rider black.
8. **MAVERICK** (`sheets/pair_MAVERICK.png`), **MAVBIG** (`sheets/pair_MAVBIG.png`): face bright teal, real
   is almost black-green; dark slab across the sky; wave far smaller than the real wall; MAVBIG never
   reaches riding (state 0x56 then wipe-out at 6.2 s).
9. **JAWS** (`sheets/pair_JAWS.png`), **JAWSBIG** (`sheets/pair_JAWSBIG.png`): real face is covered in bold
   light ripples, ours is flat teal; camera goes under and behind the wave; JAWSBIG has a large flat dark
   quad and washed-out white flat water, and never reaches riding (0x56 then wipe-out).
10. **PIPELINE** (`sheets/pair_PIPELINE.png`): water is smooth untextured light blue (ripples barely show);
    wave is a low bump with a thin blade lip, real is a tall hollow barrel with foam; blue box at the horizon.
11. **BELLSNIG** (`sheets/pair_BELLSNIG.png`): water glows teal, real is dark navy with white moon glitter;
    foam blown out; wave small.
12. **KIRRA** (dusk, `sheets/pair_KIRRA.png`): real face is olive with gold reflections, ours teal over grey
    flat water; saw-tooth lip; rider goes over the back at frame 07.
13. **JEFFERSO** (`sheets/pair_JEFFERSO.png`): no rain; flat teal quad beside the wave; lumpy low wave; camera
    ends on the hillside; face a lighter green than real.
14. **TEAHUPOO** (`sheets/pair_TEAHUPOO.png`): flat water tone is close; face lacks the bright translucent
    cyan and foam streaks; dark hole at the curl (`frame_05`, `frame_07`); blue box near the shore.
15. **KIRRA2** (`sheets/pair_KIRRA2.png`): colours close; saw-tooth lip, blue quad at `frame_05`, no spray.
16. **MUNDAKA2** (`sheets/pair_MUNDAKA2.png`): face too saturated teal against real grey-green; blue box at
    the shore; open wave end.
17. **TRESTLES** (`sheets/pair_TRESTLES.png`): face mint green, real grey-green with a warm sun glow on the
    water; flat water too pale; ride bogs immediately.
18. **BELLS** (`sheets/pair_BELLS.png`): flat water grey, real is blue-green with the seabed showing
    through; white-water line missing; face colour close.
19. **ANTARCTI** (`sheets/pair_ANTARCTI.png`): face close; flat water lighter than real; foam blown out.
20. **MUNDAKA** (`sheets/pair_MUNDAKA.png`): colours close; open wave end, small lip, no spray.
21. **INDOOR** (`sheets/pair_INDOOR.png`): colours and scenery close; thin blade lip; no spray plume.
22. **SEBASTIA** (`sheets/pair_SEBASTIA.png`): closest match. Missing spray trail; tinted board.

## Suggested order of work

1. Draw TEAEVE and OPENSEA water (wave file lookup), and give GLAND/GLAND2 a session (BEACH file name).
2. Spray and wake, which is missing everywhere.
3. Wave height and lip thickness, plus closing or hiding the wave's open end.
4. Per-beach face colour and light-coloured specular on the dark, dusk and storm beaches.
5. Stray quads and the sky slab; COSMOS R5G6B5 sky; TEANIGHT squiggle strength.
