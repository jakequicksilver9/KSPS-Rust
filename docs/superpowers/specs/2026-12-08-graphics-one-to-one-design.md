# 1:1 graphics for the surfing scene

Date: 2026-12-08. Status: approved 2026-12-08.

## Intent

Gameplay is now usable, so the next goal is that the viewer **looks** like the
real game while surfing. "1:1" here means the same thing it means for the
rider physics: the result is recovered from the real game and measured
against it, not tuned by eye to look close.

Reference comparison (2026-12-08, Sebastian, real game vs viewer, frames in
`captures/compare/gfx-sebastian/`, gitignored) showed, largest first:

1. **Water colour and lighting**: real is deep teal-green, darker in the
   trough; ours is bright washed-out cyan.
2. **Wave shape**: real pitches a lip that curls into a translucent barrel;
   ours stands up as a block with a hard vertical edge on the shoulder.
   Partly geometry: the viewer builds its own mesh from the `.WAVE` grid
   (`crates/ksps-viewer/src/wave.rs`, `surface`/`warped_mesh`) rather than
   drawing the surface the ported engine computes.
3. **Spray**: real throws a large carve spray fan and a spray line off the
   lip; ours shows none.
4. **Rider lighting**: real rider is lit, with a soft reflection under the
   board; ours renders nearly black and the board washed out.
5. **Distance**: shoreline and horizon detail thinner in ours.

Already built (the October reference doc in `docs/real-game-reference.md` is
out of date on these): the animated `wtcnormal` water normal map (110
frames), the foam sequence (`FomE`, 51 frames), zone-based whitewater bands,
the recovered camera, rider and board models and animation from game data.

## Goals

- The in-session 3D scene matches the real game: water and wave surface
  shading, wave geometry (lip, barrel, translucency), spray and whitewater,
  rider and board lighting (and the under-board reflection/shadow), sky,
  beach/terrain, fog and distance.
- Every rendering choice is traced to the real game: a captured draw call,
  render state or value, or a recovered function in the binary.
- A repeatable **frame match** shows how close each system is, so "done" is
  a measurement.

## Non-goals

- HUD, menus, front end, loading screens: out of scope (user decision).
- Audio.
- Gameplay changes, except where wave geometry is shared with the engine
  (see below); those follow the existing gameplay rules (recordings scores
  must not regress).
- The Windows-native invisible-wave bug (the memory's `D3DLOCK_DISCARD`
  candidate). Not needed: the reference is Wine.

## Anti-goals

- Tuning by eye to "look right" where a trace or the binary can say what the
  value is. Eye-tuning is allowed only where neither can settle a value, and
  then it is labelled `// FITTED:` like gameplay fits.
- Game imagery, traces or texture dumps committed to the repo. Everything
  captured goes under `captures/` (gitignored), as now.
- Regressing gameplay: every engine test and recording score stays where it
  is.
- New coupling that makes the future surf-game split harder (see the draft
  `2026-12-08-engine-separation-design.md`): new rendering code takes plain
  types; it does not push format-reader types into the engine.

## Constraints

- Clean-room rule as for all KSPS work: the leaked PS2 source is never
  consulted; facts come from the owned binary (static analysis cites
  `kspsOLD.exe`) and from running `ksps.exe` under Wine.
- The real game runs only under Wine in WSL (`tools/play.sh`,
  `/root/kspswine`). Only the `ksps-live` agent drives it, under the lease
  (`tools/compare/lease.py`).
- Viewer is Bevy 0.20 (`crates/ksps-viewer`). Bevy's renderer is PBR and
  modern; the game is D3D8 fixed-function plus a few vertex/pixel shaders.
  Matching means reproducing the game's per-pass blend/texture/lighting
  recipe with custom Bevy materials (WGSL) where `StandardMaterial` cannot
  express it, not approximating it with PBR parameters.
- The rendering is globally mirrored relative to the world
  (`tools/compare/REAL_TAP.md`, "Is the picture mirrored?"); the viewer
  already accounts for this and frame matches must too.
- Project conventions: lanes in worktrees (`ksps-lanes` skill), stage by
  name, no workspace `cargo fmt`, `cargo test -p ksps-formats` and
  `-p ksps-viewer` pass, commit trailer.

## Approaches

- **Chosen: trace the real game's Direct3D 8 calls under Wine, then recover
  from the binary what the trace cannot explain.** A trace of one frame gives
  the exact per-pass recipe: textures bound per stage, texture-stage ops,
  render states (blend, alpha test, fog, z, cull, lighting), materials,
  lights, transforms, shader constants and vertex data. Where a traced value
  varies (per beach, per wave stage, per frame), the binary says where it
  comes from. Work runs as lanes, one per graphics system, each scored by
  frame match.
- Rejected: recover the renderer entirely from the binary. Faithful but
  slow; renderer code is mostly state setup that a trace reads off directly.
- Rejected: tune by eye against screenshots. Never reaches 1:1 and breaks
  the measured-facts rule.

## Design

### 1. Trace capture (foundation)

A tool, run by the `ksps-live` agent under the lease, that captures one or
more complete frames of the real game's D3D8 activity while surfing and
writes them under `captures/gfx/<run>/`:

- the call stream per frame (device calls with arguments), split into draw
  calls with the full state in force at each draw;
- textures referenced, identified by their source in the game data (stash
  and name) where possible rather than dumped as pixels; dumped only into
  `captures/` when an identity cannot be found;
- the vertex/index data of selected draws (wave surface, spray, rider);
- the game's own view/projection matrices for the frame (already readable,
  see `view_scan.py`) and the rider/wave state from the existing tap, so the
  frame can be reproduced.

**How** the calls are captured is the first task's to settle, by a short
spike comparing: Wine's own `d3d8`/`d3d` debug channels (`WINEDEBUG`),
apitrace's D3D8 wrapper run under Wine, and a small proxy `d3d8.dll`. Pick
the one that gives complete state per draw at a usable cost. Whichever
wins, the output is the same documented format, so lanes never depend on
the capture method.

Output also includes a **pass inventory**: a human-readable table of every
draw in the frame (what it draws, which pass, which textures and states),
written to `docs/` with no game imagery, as the map the lanes divide up.

### 2. Frame match (scoring)

A way to put the viewer in the same situation as a traced real frame and
compare:

- same beach, wave stage/clock, rider pose and position, camera matrices,
  resolution (640x480), and the global mirror;
- the viewer renders that one frame and saves it under `captures/`;
- a comparison reports per-region differences (water, wave face, lip,
  spray, rider, sky, beach), using masks taken from the trace's draw calls
  (which pixels each draw covered) rather than hand-drawn regions.

The metric and tolerance per system are the builder's call, but each lane
states its target before it starts and reports the before/after numbers.
A side-by-side page (like `compose.py`) is produced for the user to look at.

Where the viewer cannot yet reproduce the exact rider pose or wave stage,
the frame match uses the closest available state and the report says so.

### 3. Lanes (one per graphics system)

Each lane: read the pass inventory for its draws, write an account (what the
game does, from the trace, with the binary consulted where values vary or
are computed), get it reviewed, port it into the viewer, score by frame
match. Same RE → review → port shape as the gameplay lanes.

- **Water shading**: base water and wave surface passes: colour source,
  vertex colour/tint use, normal map and `CubeEnv` environment pass, specular
  (`wtcspecular`), fog, per-beach light and material values.
- **Wave geometry**: the lip, curl, barrel and translucency. First question
  for this lane: does the engine's ported surface (`ksps-formats/src/engine/
  surface.rs`) already produce the curl and the viewer simply does not draw
  it, or is the engine missing it? If the viewer, draw the engine's surface.
  If the engine, the fix is gameplay-shared and follows the gameplay rules
  (no score regressions, recordings as the check).
- **Spray and whitewater**: the carve spray fan, lip spray line, whitewater
  plume, foam trail; particle emitters, textures, blending. Includes the
  existing `spray.rs` `HALF_WIDTH` bug (it samples the board's centre line,
  not its rails).
- **Rider and board**: lighting of skinned meshes (lights, materials,
  ambient), the under-board reflection or shadow, board material.
- **Sky, beach and distance**: sky dome, terrain and beach meshes, fog
  colour and range, horizon, distant shoreline.

Water shading goes first: it is the largest difference and its findings
(lights, fog, per-beach values) feed the other lanes. The others may run in
parallel once the pass inventory exists. Lane count follows the lane
structure rules (start at 3).

### 4. Checking across beaches

Per-beach values (the reference already suspected colour is per beach) are
checked on at least three beaches with different looks (e.g. Sebastian,
Bells, an indoor or pool beach) before a lane is called done.

### 5. Settled points (from the builder review; calls marked)

- **What "1:1" is measured against.** The trace is a record of the game's
  D3D8 calls, so the *recipe* (passes, states, textures, values) is
  independent of Wine's backend; matching the recipe is the primary
  definition of done. Pixels are the check. The pixel reference is Wine 11
  Staging in WSL on this machine, through the hardware OpenGL path
  (`/dev/dxg`, Mesa on D3D12) that `tools/play.sh` uses: pinned, and the
  frame-match task measures the run-to-run noise floor (same frame grabbed
  repeatedly) before any lane sets a tolerance. *(call)*
- **Reproducing a frame.** Use the game's attract-mode demos where possible:
  the real game replays a recorded run deterministically, and the viewer
  already replays the same demos (`demo.rs`, `KSPS_DEMO_START`,
  `demo_snaps.py`). For free-surf frames, the existing fixed-step mode and
  step pin (`drive_real.py`, `gamectl.py`) hold the game still while it is
  traced. Time-driven animation (normal-map and foam frame indices) is read
  from the trace (which frame of each sequence was bound) and set in the
  viewer, not left to wall-clock time. Injecting traced state into the
  viewer is part of the frame-match task and comes before any lane.
  *(call)*
- **Beaches.** On the Wine profile only Sebastian, Trestles and Wave House
  are open today, but **the user will enter the game's cheat code to unlock
  all beaches and all tricks** (user decision). Before that, the save profile
  and registry are backed up (`gamectl.py` `backup_profile`, to
  `/root/kspswine-backups/`), since the unlock does not undo on restart. The
  user types the code; the plan pauses for it before the trace batch. After
  the unlock, anything that walks the menus by position (`drive_real.py
  --to-freesurf` beach selection, `--beach-keys`) is re-checked, since
  newly opened beaches may shift the menu. The beaches for "done" are
  **Sebastian, Bells, Trestles and Wave House** (Bells because the gameplay
  recordings use it, Wave House as the indoor one), plus any further beach
  whose look differs markedly once all are visible. Unlocked tricks give the
  trace batch more rider states to capture (spray and lighting in the air
  and on the lip).
- **Engine changes.** The engine-separation design is a deferred draft and
  moves nothing now, so the wave-geometry lane may change `surface.rs`. The
  no-regression check is the existing gate that lanes land through
  (`tools/lane-land.sh`: tests plus the recording scores), not a new one.
- **One game owner.** Traces are batched: the first trace task captures a
  set of frames covering every lane's needs (all three beaches, demo and
  free-surf, several wave stages, rider carving / in air / in the barrel)
  in one pass. Lanes ask for more only when the batch cannot answer, and
  those requests queue for `ksps-live`. *(call)*
- **One viewer lane at a time.** Account (RE/trace-reading) work runs in
  parallel lanes; viewer ports run one at a time through `ksps-viewer-dev`,
  as the lane rules already require. To keep them from colliding, each
  system gets its own module and material/shader files in the viewer.
  *(call)*
- **Rendering infrastructure.** If a pass needs something `StandardMaterial`
  cannot express (per-stage texture ops, D3D fog, the translucent barrel's
  blend order), the custom-material and render-phase plumbing is built once
  as a shared task before the first port, not inside each lane. *(call)*
- **Rider lighting vs animation.** If the trace shows pre-skinned
  (software-skinned) vertices, the rider lane only takes lighting and
  material from the trace; pose comes from the existing animation path.
  *(call)*

## Left to the builder

- The capture method (after the spike) and the trace file format.
- The frame-match metric and per-system tolerances (stated before each lane).
- Whether custom WGSL materials or Bevy's built-ins fit each pass.
- Plan structure: tasks, order beyond "trace and frame match first, water
  shading first among lanes", lane count.
- Updating `docs/real-game-reference.md` to remove the stale claims.
