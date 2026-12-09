# Graphics Match Implementation Plan (plan 8)

> **For agentic workers:** Tasks run one at a time: the controller dispatches `ksps-live` for live tasks and `ksps-viewer-dev` (one at a time) for viewer tasks, each in a worktree the controller creates. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Make the viewer's surfing scene look very close to the real game, by eye, on Sebastian, Bells, Trestles and Wave House.

**Architecture:** Unlock the profile, then tune one system at a time against side-by-side screenshots from the existing compare rig, largest difference first. Game data the viewer already loads is used as-is; everything set by eye is labelled `// TUNED:`. The owner signs off each system.

**Tech Stack:** Rust, Bevy 0.20 (`crates/ksps-viewer`), Python 3 (`tools/compare/`), Wine in WSL.

**Spec:** `docs/superpowers/specs/2026-12-08-graphics-match-design.md`.

## Global Constraints

- Clean-room and repo rules as before: no game imagery or install data in tracked paths (screenshots under `captures/`); stage by name; no workspace `cargo fmt`; commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Scope: in-session 3D scene only. No HUD, menus, audio.
- Every value set by eye carries `// TUNED: <what it was matched against>`.
- `cargo test -p ksps-formats` and `-p ksps-viewer` pass. No change under `crates/ksps-formats` without asking the owner.
- Each viewer task: before/after pairs on all four beaches under `captures/compare/gfx-<task>/`, and a side-by-side page for the owner.
- Only `ksps-live` drives the real game, under the lease; back up before anything a restart does not undo.
- New look code in focused modules under `crates/ksps-viewer/src/look/`, not in `main.rs`; plain types in, no new engine imports of format readers.

## Review Focus

1. **Menus shift after the unlock.** Expected: `drive_real.py --to-freesurf` still reaches each of the four beaches. Pinned in Task 1 (the walk is run for each and the beach row read back).
2. **A beach whose look differs.** Tuning on Sebastian alone can wreck Wave House (indoor) or Bells. Expected: every pair set covers all four beaches. Pinned in every viewer task's capture step.
3. **The old rider model** (`KSPS_OLD_RIDER=1`) and the orbit camera still draw. Expected: no panic, sensible look. Checked in Task 7.
4. **Gameplay untouched.** Expected: tests pass and ride stats unchanged. Checked in Task 7 with `KSPS_RIDESTATS` on Bells before/after.

---

### Task 1 (L0): Back up, unlock, re-check the menu walk
**Kind:** live  **Needs:** -
- [ ] `gamectl.py` `backup_profile()`; note the path.
- [ ] Pause for the owner to type the cheat code; wait for their confirmation.
- [ ] `drive_real.py --to-freesurf` (with `--beach-keys`) for Sebastian, Bells, Trestles, Wave House; confirm the beach row each time; fix the beach-key table if entries moved. Release the lease with recovery.

### Task 2 (V0): Module seam and baseline pairs
**Kind:** viewer  **Needs:** -
- [ ] Create `crates/ksps-viewer/src/look/mod.rs` with a `LookPlugin` and empty submodules `water.rs`, `wavemesh.rs`, `rider.rs`, `spray.rs`, `sky.rs`; registered in `main.rs` with one line each. No behaviour change; tests pass.
- [ ] Baseline pairs on the four beaches (after Task 1) to `captures/compare/gfx-baseline/`. Commit.

### Task 3 (V1): Water colour and lighting
**Kind:** viewer  **Needs:** V0, L0
- [ ] Find why the water is washed-out cyan (vertex tint, base colour, light, tone mapping, exposure, PBR roughness/metallic) and move the water material into `look/water.rs`. Match the real teal-green, darker trough, and the ripple highlights. Per-beach where the real game differs per beach. Iterate on pairs; owner sign-off. Commit.
- [ ] **Added 2026-12-09 (owner review):** colour-match **every** beach, not only the four: `ksps-live` captures reference shots of each remaining beach (face and wide shot) into `captures/compare/gfx-ref/<beach>/`; each beach gets its own palette in `look/water.rs` (no beach silently falling back to Sebastian's). A sheet with one row per beach for sign-off.
- [ ] **Added 2026-12-09:** the water must be opaque: the sea floor (sand) shows through along the bottom edge of the frame (owner's paused frame, `captures/compare/user-paused4.png`). Find why (mesh edge short of the camera, a gap between wave grid and flat sea, alpha blending, or the depth/draw order) and close it; the real game never shows the floor through open water.

### Task 4 (V2): Wave shape
**Kind:** viewer  **Needs:** V1 signed off
- [ ] Check whether `ksps_formats::engine` surface (`engine::query` / `WaveSetup`) already gives the lip and curl. If yes, build the in-session wave mesh from it in `look/wavemesh.rs` (no hard shoulder edge), with a translucent lip. If no, stop and report to the controller (the owner decides). **Foam placement (added 2026-12-09, from the owner's review against `gfx-ref/sebastian/real-01, -06, -08`):** the open face carries no whitewater, even under the crest; whitewater sits on the underside of the pitching lip and in the barrel where it falls, the outer lip stays green; the white streaks on the face are the rider's spray (Task 6), not water foam. Foam is white to pale blue (ours is pinkish: fix the tint). Until the lip curls, the crest foam from `look::water::foam_weight` is a stand-in to be replaced here. Pairs on four beaches, including a barrel moment; owner sign-off. Commit.

### Task 5 (V3): Rider and board lighting
**Kind:** viewer  **Needs:** V2 signed off
- [ ] Why the rider renders near-black (lights, normals, material, skinning); fix in `look/rider.rs`; board not washed out; a soft reflection/shadow under the board. Pairs; sign-off. Commit.

### Task 6 (V4): Spray, then sky and distance
**Kind:** viewer  **Needs:** V3 signed off
- [ ] `spray.rs` into `look/spray.rs`: carve spray fan and lip spray line visible and sized like the real game; fix `HALF_WIDTH` (sample the rails, not the centre line). Pairs; sign-off. Commit.
- [ ] `look/sky.rs`: sky, fog, horizon and distant shoreline per beach. Pairs; sign-off. Commit.

### Task 7 (J1): Join and docs
**Kind:** viewer  **Needs:** V4 signed off
- [ ] Final pairs on four beaches; `KSPS_OLD_RIDER=1` and `KSPS_ORBIT` still draw; `KSPS_RIDESTATS` on Bells unchanged vs before Task 3; tests pass.
- [ ] Rewrite the graphics part of `docs/real-game-reference.md`. Launch both games side by side for the owner's play look. Commit.
