# 1:1 Graphics Implementation Plan (plan 8, fourth lane plan)

> **For agentic workers:** REQUIRED SUB-SKILL: Use the `ksps-lanes` skill (it runs superpowers:subagent-driven-development with lane rules). Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the viewer's in-session 3D scene (water, wave, spray, rider, sky/beach) match the real game, with every rendering choice traced to a captured D3D8 call or a recovered function, and measured by frame match.

**Architecture:** First a foundation: unlock the profile, choose a D3D8 capture method, capture one batch of traced frames across four beaches, and build a frame-match harness that puts the viewer in a traced frame's state and scores it per draw region. Then shared render plumbing (a D3D-style custom material in WGSL). Then five system lanes, each account → review → port → frame match: water shading (first), wave geometry, spray/whitewater, rider/board, sky/beach/distance. Accounts run in parallel; viewer ports run one at a time.

**Tech Stack:** Rust, Bevy 0.20 (`crates/ksps-viewer`, WGSL materials), Python 3 (`tools/gfx/`, `tools/compare/`; `python` on Windows, `python3` in WSL), Wine 11 Staging in WSL (`/root/kspswine`), Ghidra export in `captures/re/`.

**Spec:** `docs/superpowers/specs/2026-12-08-graphics-one-to-one-design.md`. Lane method: `.superpowers/agent-structure-design.md` §7.5, §8; `.claude/skills/ksps-lanes/SKILL.md`.

## Global Constraints

- Plans 2-7's constraints apply: clean-room (never the leaked PS2 source; no recordings, install data, traces, texture dumps or game imagery in tracked paths or binaries; all of it under `captures/`); `// FITTED:` / `// ORACLE-FED:` labels; measured vs inference; no workspace `cargo fmt`; stage by name (never `git add -A`); commit trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Scope is the in-session 3D scene only. No HUD, menus, front end, audio.
- The recipe is the definition of done; pixels are the check. Every pass the viewer draws for a system cites the traced draw(s) it reproduces (`// TRACE: <inventory row>`), or a binary function, or is labelled `// FITTED:`.
- Pixel reference: Wine in WSL on this machine via `/dev/dxg` OpenGL (`tools/play.sh`), 640x480, mirror on. No lane sets a tolerance below the noise floor measured in Task 5.
- Each port lane states its frame-match target per region before it starts and reports before/after numbers on all four beaches: **Sebastian, Bells, Trestles, Wave House**.
- Gameplay must not regress: `cargo test -p ksps-formats` and `-p ksps-viewer` pass; anything touching `crates/ksps-formats/src/engine` lands through `tools/lane-land.sh` with the recording scores unchanged or better.
- Only `ksps-live` drives the real game, under the lease; never `gamectl` writes without `backup_profile` first for non-restart-reversible changes. Viewer ports go through `ksps-viewer-dev`, one at a time.
- New rendering code takes plain types and adds no new engine imports of format readers (keeps the future surf-game split cheap; see the draft engine-separation spec).
- Subagents return reports in their reply; the controller writes `<workspace>/task-N-report.md`.

## Review Focus

1. **Menus shift after the unlock.** Newly opened beaches move the beach list, so `drive_real.py --to-freesurf --beach-keys` can land on the wrong beach. Expected: it reaches the asked beach on all four. Pinned in Task 2 (the live check reads the beach row from memory after each of the four walks and asserts the name).
2. **Animated textures out of step.** Normal-map and foam sequence frames left to wall-clock time make every water region differ. Expected: the viewer binds the traced frame index. Pinned in Task 5 (`frame_state_sets_sequence_frames`).
3. **The mirror.** A frame match run with the viewer unmirrored scores near-random but still produces numbers. Expected: the harness refuses a frame whose mirror flag disagrees with the trace's. Pinned in Task 5 (`framematch.py` test `test_refuses_mirror_mismatch`).
4. **Window size.** A viewer frame taken at a size other than 640x480 compares wrongly scaled masks. Expected: frame mode forces 640x480 and the harness rejects other sizes. Pinned in Task 5 (`test_rejects_wrong_size`).
5. **A beach without a demo or a stage the batch missed.** Expected: the join reports which beach/region has no traced frame instead of silently skipping it. Pinned in Task 17 (`framematch.py --all` lists missing (beach, region) pairs and exits non-zero if any of the four beaches has none).

## Lanes

| lane | system | account | viewer files |
| --- | --- | --- | --- |
| G | trace + frame match + plumbing | tools/gfx/TRACE.md, docs/gfx-passes.md | gfx/mod.rs, gfx/frame.rs, gfx/material.rs, gfx/d3d.wgsl |
| W | water shading | tools/gfx/WATER.md | gfx/water.rs |
| V | wave geometry | tools/gfx/WAVEGEO.md | gfx/wavegeo.rs (+ engine/surface.rs if the account says so) |
| P | spray, whitewater | tools/gfx/SPRAY.md | gfx/spray.rs (absorbs spray.rs) |
| R | rider, board | tools/gfx/RIDER.md | gfx/rider.rs |
| K | sky, beach, distance | tools/gfx/SKY.md | gfx/sky.rs |
| L | live | tools/compare/LIVE_NOTES.md | - |

Tasks 1 (S0) and 2 (L0) start at once. Task 2 pauses for the owner. W1, V1, P1, R1, K1 start when Task 4's inventory exists. Ports run one at a time in order W2, V2, P2, R2, K2, each after its account is reviewed and Tasks 5 and 6 have landed. Lane cap 4.

---

### Task 1 (S0): Seam — the gfx module
**Lane:** G  **Kind:** port  **Needs:** -  **Review:** no
**Owns:** crates/ksps-viewer/src/gfx/ (new: mod.rs, water.rs, wavegeo.rs, spray.rs, rider.rs, sky.rs), main.rs (one `mod gfx;` and one plugin line)

- [ ] `gfx/mod.rs` declares a `GfxPlugin` that adds each system's plugin; each system file has an empty `pub struct <System>Plugin` with a module doc naming its account file. Behaviour unchanged.
- [ ] `cargo test -p ksps-viewer` passes; the viewer starts on BELLS and draws as before (one frame grab compared by eye to a pre-change grab, both under `captures/`). Commit.

### Task 2 (L0): Live — back up, unlock, re-check the menu walk
**Lane:** L  **Kind:** live  **Needs:** -  **Review:** yes  **Live:** owns the lease

- [ ] `gamectl.py` `backup_profile()`; record the backup path in the report.
- [ ] **Pause for the owner:** ask them to enter the cheat code that unlocks all beaches and tricks; wait for their confirmation. Do not enter it yourself.
- [ ] Run `drive_real.py --to-freesurf` with `--beach-keys` for each of Sebastian, Bells, Trestles, Wave House; after each, read the beach row from memory (as `--to-freesurf` already prints) and confirm the name. Fix the beach-key table in `drive_real.py` if the unlock moved entries. Note new beach rows in LIVE_NOTES.md (row numbers only, no install strings).
- [ ] Release the lease with recovery. Report: backup path, four beach checks, any driver change.

### Task 3 (G1): Spike — how to capture D3D8 calls
**Lane:** G  **Kind:** live  **Needs:** L0  **Review:** yes  **Live:** owns the lease

- [ ] Try, on one free-surf frame at Sebastian: (a) `WINEDEBUG=+d3d8,+d3d` (and `+d3d_draw` if present) with the trace redirected to a file under `captures/gfx/spike/`; (b) apitrace's D3D8 wrapper under Wine; (c) only if both fail, a proxy `d3d8.dll`. For each: does it give every device call with arguments, the full render/texture-stage state per draw, vertex/index data for chosen draws, and a frame boundary? Cost in fps and file size per frame.
- [ ] Choose one. Write `tools/gfx/TRACE.md`: the method, how to run it, and the **trace format** every later task reads: per frame, a JSONL of draws, each `{draw, pass_hint, prim, count, textures:[{stage, source}], tss:{...}, rs:{...}, material, lights, world, view, proj, vs, ps, consts}`, with `source` as stash+name when the texture is identifiable from game data (else a hash and a dump path under `captures/`).
- [ ] Write `tools/gfx/trace_frames.py` (runs in WSL): captures N frames to `captures/gfx/<run>/frame-NNNN.jsonl` plus a grab `frame-NNNN.png`, the game's view/projection matrices (`view_scan.py`'s reads) and the tap's rider/wave state to `frame-NNNN.state.json`. Tested with `python3 -m unittest tools/gfx/test_trace_frames.py` on the format parser using a hand-written two-draw sample.
- [ ] Report: method chosen and why, cost, one frame's draw count. Commit tools/gfx/TRACE.md, trace_frames.py and its test.

### Task 4 (G2): Live — the trace batch and the pass inventory
**Lane:** L  **Kind:** live  **Needs:** G1 reviewed  **Review:** yes  **Live:** owns the lease

- [ ] Using fixed-step mode / step pin (`gamectl.py`) to hold frames still, capture on each of Sebastian, Bells, Trestles, Wave House: attract-demo frames (note demo id and replay time) and free-surf frames covering prone, carving on the face, near the lip, in the barrel if reachable, in the air with a trick, and a wipeout. At least 6 frames per beach. Under `captures/gfx/batch1/`.
- [ ] Write `docs/gfx-passes.md`: one row per distinct draw kind across the batch: what it draws, pass order, textures by source name, the states that differ from default, blend/alpha/fog/z/cull, lit or not, shader if any, which beaches show it. No pixels, no install strings beyond texture names already in tracked docs. This is the map the lanes divide.
- [ ] Report: frames captured per beach and state, inventory row count, anything the batch could not reach.

### Task 5 (F1): Frame match
**Lane:** G  **Kind:** port  **Needs:** G1 reviewed (format), G2 for real data  **Review:** no
**Owns:** crates/ksps-viewer/src/gfx/frame.rs, tools/gfx/framematch.py, tools/gfx/test_framematch.py

- [ ] Test first (`crates/ksps-viewer/src/gfx/frame.rs`): `frame_state_sets_sequence_frames` — loading a `FrameState` whose JSON names normal-map frame 37 and foam frame 12 binds those indices; `frame_state_camera_matches` — the camera transform built from traced view/proj reproduces a known point's screen position within 0.5 px.
- [ ] Implement `pub struct FrameState { beach: String, wave_clock: f32, wave_stage: u8, rider: RiderPose, view: [[f32;4];4], proj: [[f32;4];4], seq_frames: BTreeMap<String,u32>, mirror: bool }` with `pub fn load(path: &Path) -> Result<FrameState, String>`, and `KSPS_FRAME=<state.json>`: the viewer loads that state, forces 640x480 and mirror per the file, renders one frame to `<state.json>.ours.png`, exits. `RiderPose` uses the existing demo/replay pose path (closest available state when exact pose is unavailable; the output JSON says which).
- [ ] Tests first (`tools/gfx/test_framematch.py`): `test_refuses_mirror_mismatch`, `test_rejects_wrong_size`, `test_region_masks_from_trace` (masks built by rasterising the trace's draws by region tag), `test_identical_images_score_zero`.
- [ ] Implement `framematch.py <frame-NNNN> [--all]`: per region (water, wave face, lip, spray, rider, sky, beach) mean colour difference (CIE ΔE) and structural difference; writes `<frame>.match.json` and a side-by-side page. `--all` scores every batch frame and lists (beach, region) pairs with no frame.
- [ ] Noise floor: grab the same frozen real frame 10 times; record per-region ΔE spread in `tools/gfx/TRACE.md`. Commit.

### Task 6 (R0): Render plumbing — a D3D-style material
**Lane:** G  **Kind:** port  **Needs:** G2 (inventory)  **Review:** no
**Owns:** crates/ksps-viewer/src/gfx/material.rs, gfx/d3d.wgsl

- [ ] From `docs/gfx-passes.md`, list the texture-stage ops, blend modes, alpha test, fog modes and lighting the inventory uses. Implement only those.
- [ ] Test first: `stage_ops_from_trace` — a traced `tss` map converts to the material's stage key (e.g. `COLOROP=MODULATE, ARG1=TEXTURE, ARG2=DIFFUSE`); `blend_from_trace` — `SRCBLEND/DESTBLEND` map to the Bevy blend state; `fog_from_trace` — linear fog start/end/colour carried through.
- [ ] Implement `pub struct D3dMaterial` (Bevy `Material`, WGSL in `d3d.wgsl`): up to the stage count the inventory uses, vertex colour, per-stage ops, fog, alpha test, blend, cull, z-write, fixed-function directional + ambient lighting; `pub fn from_trace(draw: &TracedDraw) -> D3dMaterial`. A test scene draws one traced draw's state on a quad. Commit.

### Task 7 (W1): Account — water shading
**Lane:** W  **Kind:** RE  **Needs:** G2  **Review:** yes  **Live:** request only
- [ ] From the inventory rows for the water and wave surface passes: every pass, its textures (`wtc`, `wtcnormal`, `wtcspecular`, `CubeEnv`), stage ops, blend, fog, lighting, vertex colour use, and where each varying value comes from (per beach, per stage, per frame), using the binary for values the trace shows but does not explain. Explain the washed-out cyan: which traced value ours gets wrong. Write `tools/gfx/WATER.md`; reply under 20 lines with the target per region.

### Task 8 (W2): Port — water shading
**Lane:** W  **Kind:** port  **Needs:** W1 reviewed, F1, R0  **Review:** no
- [ ] Move the water/wave material setup from `wave.rs` into `gfx/water.rs` on `D3dMaterial`, pass by pass as WATER.md says, citing inventory rows. Frame-match all four beaches before and after; meet the stated target. Tests pass. Commit.

### Task 9 (V1): Account — wave geometry
**Lane:** V  **Kind:** RE  **Needs:** G2  **Review:** yes  **Live:** request only
- [ ] First question: does the engine's surface (`crates/ksps-formats/src/engine/surface.rs`) produce the lip and curl the traced wave mesh shows (compare traced wave vertices against `engine::query` at the same clock/stage)? If yes, the viewer must draw the engine's surface; if no, what the engine lacks. Then translucency: the lip's blend and draw order. Write `tools/gfx/WAVEGEO.md`; reply under 20 lines, saying viewer-only or engine-shared.

### Task 10 (V2): Port — wave geometry
**Lane:** V  **Kind:** port  **Needs:** V1 reviewed, W2 landed  **Review:** no
- [ ] Viewer: build the wave mesh in `gfx/wavegeo.rs` from what V1 names (replacing `wave.rs`'s `surface`/`warped_mesh` for in-session drawing); the hard vertical shoulder edge is gone; lip translucency per the trace. If engine-shared: the engine change lands first through `tools/lane-land.sh` with recording scores unchanged, then the viewer. Frame-match four beaches. Commit.

### Task 11 (P1): Account — spray and whitewater
**Lane:** P  **Kind:** RE  **Needs:** G2  **Review:** yes  **Live:** request only
- [ ] Carve spray fan, lip spray line, whitewater plume, foam trail: emitters (where spawned, how many, life, velocity, size over time), textures, blend. Use the binary for emitter logic the trace cannot show (it shows only the resulting quads). Include why `spray.rs` samples the board centre line (`HALF_WIDTH`) and where the rails are. Write `tools/gfx/SPRAY.md`.

### Task 12 (P2): Port — spray and whitewater
**Lane:** P  **Kind:** port  **Needs:** P1 reviewed, V2 landed  **Review:** no
- [ ] Move `spray.rs` into `gfx/spray.rs` and implement SPRAY.md's emitters on `D3dMaterial`. Frame-match the carve and lip frames on four beaches. Commit.

### Task 13 (R1): Account — rider and board
**Lane:** R  **Kind:** RE  **Needs:** G2  **Review:** yes  **Live:** request only
- [ ] Lights, ambient, materials and blend for the rider and board draws; the under-board reflection or shadow (what draws it). If the trace shows pre-skinned vertices, lighting only; pose stays with the animation path. Why ours renders near-black. Write `tools/gfx/RIDER.md`.

### Task 14 (R2): Port — rider and board
**Lane:** R  **Kind:** port  **Needs:** R1 reviewed, P2 landed  **Review:** no
- [ ] `gfx/rider.rs`: rider/board materials and lights per RIDER.md; the under-board reflection/shadow. Frame-match rider region on four beaches. Commit.

### Task 15 (K1): Account — sky, beach, distance
**Lane:** K  **Kind:** RE  **Needs:** G2  **Review:** yes  **Live:** request only
- [ ] Sky dome, terrain/beach meshes, fog colour and range, horizon and distant shoreline, per beach. Write `tools/gfx/SKY.md`.

### Task 16 (K2): Port — sky, beach, distance
**Lane:** K  **Kind:** port  **Needs:** K1 reviewed, R2 landed  **Review:** no
- [ ] `gfx/sky.rs` per SKY.md, fog through `D3dMaterial`. Frame-match sky and beach regions on four beaches. Commit.

### Task 17 (J1): Join — all beaches, all regions
**Lane:** G  **Kind:** port  **Needs:** W2, V2, P2, R2, K2 landed  **Review:** no
- [ ] `python tools/gfx/framematch.py --all` over the batch: every (beach, region) at or under its lane's target, no missing pairs; any miss is listed with its cause. A side-by-side page for the owner under `captures/gfx/`. Launch both games side by side (`tools/compare/launch.py`) for the owner's play look. Report.

### Task 18 (E1): Docs
**Lane:** G  **Kind:** docs  **Needs:** J1  **Review:** no
- [ ] Rewrite `docs/real-game-reference.md`'s graphics section: what now matches (with the frame-match numbers), what remains. Remove the stale claims (no surface texture, no foam). Commit.
