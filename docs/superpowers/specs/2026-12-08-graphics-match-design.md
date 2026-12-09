# Graphics: getting the surfing scene very close to the original

Date: 2026-12-08. Status: approved 2026-12-08 (revised the same day: tuning
by eye replaced the trace-based 1:1 approach).

## Intent

Gameplay is usable, so the viewer should now **look** very close to the real
game while surfing. Not a measured 1:1: the user judged that overkill for
graphics. The bar is "very close to the original" by eye, judged by the user
on side-by-side screenshots.

Reference comparison (2026-12-08, Sebastian, real game vs viewer, frames in
`captures/compare/gfx-sebastian/`, gitignored) showed, largest first:

1. **Water colour and lighting**: real is deep teal-green, darker in the
   trough; ours is bright washed-out cyan.
2. **Wave shape**: real pitches a lip that curls into a translucent barrel;
   ours stands up as a block with a hard vertical edge on the shoulder.
   The viewer builds its own mesh from the `.WAVE` grid
   (`crates/ksps-viewer/src/wave.rs`, `surface`/`warped_mesh`) rather than
   drawing the surface the ported engine computes.
3. **Rider lighting**: real rider is lit with a soft reflection under the
   board; ours renders nearly black and the board washed out.
4. **Spray**: real throws a large carve spray fan and a spray line off the
   lip; ours shows none.
5. **Sky and distance**: shoreline and horizon detail thinner in ours.

Already built: the animated `wtcnormal` normal map (110 frames), the `FomE`
foam sequence, zone-based whitewater bands, the recovered camera, rider and
board models and animation from game data.

## Goals

- The in-session 3D scene looks very close to the real game on Sebastian,
  Bells, Trestles and Wave House: water, wave shape, rider and board, spray,
  sky and distance.
- The user signs off each system on a side-by-side page.

## Non-goals

- HUD, menus, front end, audio.
- A measured 1:1 match: no D3D tracing, no frame-match scoring, no
  reverse-engineering of the renderer.
- Gameplay changes.

## Anti-goals

- Passing off a tuned value as recovered data: every value set by eye is
  labelled `// TUNED:` with a line on what it was matched against.
- Throwing away game data the viewer already loads (textures, per-beach
  tints, sequences) in favour of an invented look.
- Regressing gameplay: `cargo test -p ksps-formats` and `-p ksps-viewer`
  pass; no engine change without asking the user first.
- Game imagery committed: all screenshots stay under `captures/`.

## Approaches

- **Chosen: tune by eye against side-by-side screenshots**, using game data
  wherever the viewer already loads it and tuning the rest.
- Dropped (was approved earlier the same day): trace the real game's D3D8
  calls under Wine, recover what the trace cannot explain from the binary,
  and score each system by frame match. Faithful, but more than the user
  wants for graphics.
- Rejected: recover the renderer entirely from the binary. Slowest.

## Design

- **Reference shots.** The existing rig: `tools/compare/launch.py` puts both
  games side by side, `capture.py` grabs both on one clock, `compose.py`
  builds the side-by-side page. Use the same attract-mode demo on both sides
  where possible (viewer `--demo`, `KSPS_DEMO_START`), otherwise comparable
  moments in free surf.
- **Unlock first.** Back up the save profile and registry
  (`tools/compare/gamectl.py` `backup_profile`), then the user types the
  cheat code that unlocks all beaches and tricks. Re-check that
  `drive_real.py --to-freesurf` still reaches each of the four beaches.
- **One system at a time**, largest difference first: water colour and
  lighting, wave shape, rider lighting, spray, sky and distance.
- **Per system:** one viewer agent edits, takes before/after pairs on all
  four beaches, and iterates; the controller checks each round of pairs;
  the user gets a side-by-side page and says when it is close enough.
- **Wave shape:** first check whether the engine's surface already has the
  lip and curl and the viewer just doesn't draw it. If so, the viewer draws
  the engine's surface. If the engine lacks it, stop and ask the user.
- **Code layout:** new look code goes in focused viewer modules (water,
  wave mesh, rider look, spray, sky) rather than growing `main.rs`, and takes
  plain types (keeps the future surf-game split cheap).
- **Docs:** at the end, rewrite the graphics part of
  `docs/real-game-reference.md` (it is out of date).
