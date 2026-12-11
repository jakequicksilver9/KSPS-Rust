# Engine-split readiness audit

Date: 2026-12-10. Tree: `ab01fea` (branch `graphics-match`). Read-only audit
against `docs/superpowers/specs/2026-12-08-engine-separation-design.md`
(spec commit `2248630`, 36 commits ago). No code was moved or changed.

Effort: S = under an hour, mechanical. M = a session, needs 1:1 score check.
L = several sessions or a design call.

## Summary

- The engine still lives in `crates/ksps-formats/src/engine` (22.4k lines
  incl. tests). None of the spec's preparation has started: no `ksps-engine`
  crate, no loader crate, no `tools/clean_audit.py`, no `docs/clean-copy.md`.
- Hard blockers for "engine depends on nothing" are concentrated in four
  files: `surface.rs`, `takeoff.rs`, `trick.rs`, `state.rs`, plus two
  executable readers (`limits.rs`, `trick.rs`) the spec does not mention.
- Annotations (copy-time strip, not a change here): 695 binary addresses and
  579 `FUN_`/`DAT_` names in non-test engine code; 57 `ORACLE-FED`, 8 `FITTED`.
  Viewer: 62 addresses, 241 `FUN_`/`DAT_` names (116 lines in `surf.rs`).
- Since the spec: the engine got slightly worse (one new format call, two new
  format-typed/asset-named fields in `WaveSetup`); the viewer got clearly
  worse in one respect (the new `look/` modules key look tuning on original
  beach names and mix DDS decoding and engine/format types into look code),
  and better in another (`look/` gives a natural seam for the shell).

## 1. Engine -> format readers (compile-time dependency)

| Where | What | Split needs | Effort |
|---|---|---|---|
| `engine/surface.rs:17-18` | `breakfile::{BreakScript, MODE_PARAMS, MULTIPLIERS}`, `wave::{BeachWave, Wave}` | engine-owned break-script and wave-grid types; tables move to the original data set | L |
| `engine/surface.rs:325,341,349` | `WaveSetup` holds `beachdata::Beach`, `anmx::Stream` map, `wavedata::Record` | typed engine fields (beach params, pelvis streams, wavedata values) | L |
| `engine/surface.rs:370-460` | `WaveSetup::load`: reads stashes, `st2::Stash::parse`, `wave::parse_beach`, `beachdata::parse/find`, `wave::resolve_wave_file`, `wavedata::parse/find` | move whole function to loader | M |
| `engine/surface.rs:549,871-873` | `wavemode::RIPPLE_SAMPLE_AT`, `wavemode::sine_table` | pass in tuning; sine table is the midpoint formula except near zero (`wavemode.rs:832-837`), so the engine can own the formula and take the exception as data | S |
| `engine/surface.rs:639-650` | `stashes_under` directory walk | move to loader | S |
| `engine/timeline.rs:36` | `breakfile::{Keyframe, Lcg, ROLL_SCALE}` | `Lcg` and `Keyframe` become engine types; `ROLL_SCALE` becomes tuning | M |
| `engine/session.rs:36,102,329-400` | `Session::new/with_seed(game_dir, beach)` take a path and a beach name and call `WaveSetup::load` | constructor takes prebuilt setups; path variant moves to loader | M |
| `engine/session.rs:152-154,524` | `wavedata::Value`, `breakfile::Lcg` | follows from the two rows above | S |
| `engine/ride.rs:341` | `Beach::from_row(&beachdata::Beach)` by column number | move the conversion to the loader (the engine `Beach` struct already exists) | S |
| `engine/ride.rs:1141` | reads `beach_row.fields.get(40)` as `beachdata::Field` in the step path | add a `tube_table` field to engine `Beach` | S |
| `engine/limits.rs:1458` | `anmx::Value` | engine-owned stream type | S |
| `engine/takeoff.rs:230-370` | `load_clip_lengths/roots/pelvis`, `read_clips`: walks the install, `replay::parse`, `st2::Stash::parse`, `anmx::Animation::parse`, bone name `"PELVIS"` (`:336`), `"REPLAY8.RPL"` (`:300`) | move to loader; engine keeps `ClipInfo` with an engine stream type | M |
| `engine/trick.rs:199-240` | `trickdata()` reads `SYSTEM.ST2` (`:200`), `load_table` | move to loader; engine takes a `TrickTable` | M |
| `engine/state.rs:6,224` | `snapshot::{Header, Record, NO_RIDER}`, `frame_from` | 1:1 layer (spec already says so) | M |
| `engine/score.rs:10`, `engine/freerun.rs` | `snapshot::{DEMO, PAUSED, WRITTEN}`; scoreboard and free run | move both files to the 1:1 layer | M |
| `engine/testdata.rs` | install/captures paths, `"Kelly Slater's Pro Surfer"` (`:15`); used by 13 call sites in the viewer too | move to 1:1 layer | S |
| engine tests | 21 `crate::<format>` uses; `"SEBASTIAN"`/`"TEAEVE"`/`"TEAHUPOO"` loads (`surface.rs:1922-2165`, `ride.rs:2427,2632`, `limits.rs:1727`, `ride.rs:2666`) | install-backed tests move with the loader | M |

Not in the spec's inventory:

| Where | What | Split needs | Effort |
|---|---|---|---|
| `engine/limits.rs:186-215` | `load_crash_table` opens `kspsOLD.exe`/`ksps.exe` and reads a table at VA `0x66fa38` out of the PE image | loader; engine takes the crash table as tuning | M |
| `engine/trick.rs:235-270` | same pattern: trick table read from the executable | loader | M |
| `engine/state.rs:9` | `include_str!("field_map.json")`, 376 KB, full of addresses and recording names; this is the spec's named anti-goal and the bulk of any audit hit count | moves with `frame_from` | S once `frame_from` moves |
| `engine/limits.rs:2329`, `ride.rs:2705`, `takeoff/tests.rs:403` | `include_str!` of the module's own source for label-lint tests | harmless, but the audit tool must whitelist or these move to the 1:1 layer | S |

## 2. Recovered data compiled into the engine

Scalar `const`s in non-test engine code: about 530 (ride 129, takeoff 55,
air/flight 54, limits 50, trick 39, air/flip 38, surface 33, air/landing 28,
face 24, leftover 21, timeline 18, jturn 14, fturn 11). The spec's
"per-constant data-vs-logic call" applies to all of them. Effort L overall.

Tables that are plainly original data:

| Where | Table | Effort |
|---|---|---|
| `engine/session.rs:193` | `PRESETS: [f32; 45]` (immediates from the binary) | S |
| `engine/timeline.rs:46,55` | `DURATIONS[6][6]`, `COL_WEIGHTS[16]` | S |
| `engine/surface.rs:356,364` | `MARKER_COLUMNS`, `MARKER_FOAM_BOX` (the second is new since the spec) | S |
| `engine/takeoff.rs:182`, `limits.rs:157` | `TAKEOFF_MARKERS`, `LIMIT_MARKERS` | S |
| `engine/air/flight.rs:114` | `STAT_K` | S |
| `engine/trick.rs:81,323,328` | `KEY_NAMES` (names from `TRICKDATA.DAT`), `DIRS`, `BUTTON_KEYS` | S |
| `breakfile.rs:205,261,359`, `wavemode.rs:280` | `MULTIPLIERS`, `MODE_PARAMS`, `ROLL_SCALE`, `RIPPLE_SAMPLE_AT`: live in the format crate today, consumed by the engine; belong in the original data set | S |

State ids: each family has `pub const STATES: [u32; N]` of raw hex ids
(`air.rs:28`, `face.rs:42`, `fturn.rs:26`, `jturn.rs:33`, `leftover.rs:34`,
`limits.rs:57`, `ride.rs:31`, `takeoff.rs:50`) and there are about 115 lines
with raw hex ids in `match` arms or comparisons (ride 37, face 20, limits 12,
takeoff 9, air/flight 8, jturn 7, air/flip 6). Only 13 named
`STATE_/EV_/CLIP_` constants exist. The spec's one-table-per-kind
(`states.rs`) is not started. Effort M, mechanical, zero behaviour risk.

Clip identity: the engine keys clips by the original `u16` clip id
(`BTreeMap<u16, ClipInfo>`, `takeoff.rs:230-283`, `surface.rs:341`); no role
enum yet. Effort M.

Oracle reads: `step.rs:24-30` (`World::oracle`), per-family `ORACLE_READS`
(`air.rs:32`, `limits.rs:84`, `ride.rs:58`; takeoff and trick are empty).
Already a plain engine-defined input; the split only needs the scoring side
moved. Effort S.

## 3. Annotations, names, trademarks (copy-time strip)

Per the spec these stay here. Counts for sizing the scrub:

- Addresses, non-test engine: ride 117 lines, takeoff 57, limits 54,
  air/flip 47, air/flight 46, timeline 26, air/landing 26, jturn 24, face 20,
  surface 19, trick 17, leftover 16.
- Every family's module doc names `kspsOLD.exe` and its `tools/compare/*.md`
  account (`air.rs:1`, `face.rs:1`, `fturn.rs:3`, `jturn.rs:3`,
  `leftover.rs:2`, `limits.rs:4`, `ride.rs:3`, `takeoff.rs:5`,
  `timeline.rs:2`, `trick.rs:2`).
- Beach names in non-test engine code: only comments (`surface.rs` 15,
  `ride.rs` 3, `session.rs` 1) plus the string literals in section 1.
- Original identifiers in engine code: `TRICK_*` slot names (`air/flip.rs`,
  35), `PAD_*` key names (`trick.rs:81`), bone `"PELVIS"`.
- Trademark: `crates/ksps-formats/Cargo.toml:3`, `lib.rs:1`,
  `engine/testdata.rs:15`, `crates/ksps-viewer/Cargo.toml:3`,
  `ksps-viewer/src/main.rs:11,362-367` (`KELLYSLATER.XBMESH/.ENT`); the rest
  are in format readers, examples and `tests/corpus.rs`, which never copy.

## 4. Per-system modularity

Imports between engine modules (non-test):

- `ride` is imported by 13 modules, `limits` by 11, `takeoff` by 9. These
  three act as the shared layer; the spec wants shared types instead.
- `trick` is reached from `air/flip.rs` and `surface.rs`; `surface` imports
  `takeoff` and `trick`, so the wave surface is not independent of rider
  families.
- `face`, `jturn`, `fturn`, `leftover`, `air` are imported only by `step`
  (and `session` for `air`): already clean leaves.

Needs: lift the helpers other families use out of `ride`/`limits`/`takeoff`
into a shared module. Effort L; no urgency, but each new family that imports
`ride::` internals adds to it.

## 5. Viewer

Module map against the spec's three groups (lines; `ksps_formats` refs;
address/`FUN_` lines):

| File | Lines | Group | Notes |
|---|---|---|---|
| `main.rs` | 4889 | all three mixed | 26 format refs, 60 asset-name lines; clip names `:208,481-504,2432`; `SURFERDATA.DAT :357`, `TRICKDATA.DAT :533`, `BEACHDATA.DAT :3392`, `SYSTEM.ST2 :3424`, `WAVEDATA.DAT :3437`; `beach_lights/camera/handling/breaks_right` `:3236-3370`. Not broken up. L |
| `surf.rs`, `fall.rs` | 3468, 352 | legacy rider | 116 + 13 annotation lines; `look/rider.rs:23` now imports `surf`. Mark legacy. S to mark |
| `engine_mode.rs` | 1374 | shell + 1:1 | `Session::with_seed(root, &beach, ..)` `:179-180` (path + beach name); tests use `engine::testdata`. M |
| `wave.rs` | 1590 | shell + original | 35 annotation lines, 11 asset-name lines; calls `look::water::set_beach(label)` `:1450`. M |
| `level.rs`, `textures.rs`, `anim.rs` | 687, 348, 361 | original assets | already cohesive. S |
| `chase_cam.rs` (new) | 802 | shell + original data | recovered camera constants `:16-93` (`DAT_006355b0` etc.), 30 annotation lines, tests against `captures/` and `snapshot` `:620-684`. Pure functions, so the constants lift into a `CameraTuning` struct easily. M |
| `telemetry.rs`, `demo.rs`, `mirror.rs`, `wavefit.rs` | 1310, 354, 188, 722 | 1:1 tools | fine as is. S |
| `pad.rs`, `spray.rs`, `pause.rs` | 665, 180, 102 | shell | `pad.rs` 12 and `spray.rs` 10 annotation lines. S |

### `look/*` (new since the spec, 1550 lines)

| Where | Category | What | Split needs | Effort |
|---|---|---|---|---|
| `look/water.rs:42-93` | beach names + look tuning | `PALETTES`: 25 rows keyed by original stash stems (`"PIPELINE"`, `"TEAHUPOO"`, `"MAVERICK"`...), values fitted to real-game frames (`gfx-ref/...` in 41 `// TUNED:` comments) | palette becomes a value the original-asset module hands the shell per beach; table moves to that module. It is real-game-derived, so it never copies | S |
| `look/water.rs:142-175` | global state | `LABEL`/`BEACH` statics set by `set_beach(label)` from `wave.rs:1450` | pass `WaterPalette` as a resource, no name lookup in the shell | S |
| `look/water.rs:230-331` | asset loading in look code | `CubeEnv::from_dds` (DXT1/DXT3 cube decoder) and a `CUBE_ENV` static | decoder is format-neutral and can stay in the shell; only the file name is original (next row) | S |
| `look/sky.rs:97-147` | original asset names | `fix_sky` matches piece names `"SKYCLOUDS"`, `"ANIMCLOUDS"`, `"STARFIELD"`, uses `crate::AssetIndex`, cites material flags `0x9812`, `0x200000` | split: sky material rules (shell) vs name matching (original). Tag pieces with a role enum at load time in `level.rs` | M |
| `look/sky.rs:163-177` | original asset names | `load_cube_env` asks the index for `"CUBEENV.DDS"` | move the lookup to the original-asset module | S |
| `look/sky.rs:63-95` | format code | `decode_dds16` | neutral; belongs beside `textures.rs` decoders | S |
| `look/rider.rs:49-52` | beach names | `NIGHT` table keyed `"BELLSNIG"`, `"TEANIGHT"` | fold into the per-beach look value above | S |
| `look/rider.rs:23` | dependency | imports legacy `surf` | route through a marker component | S |
| `look/gamemesh.rs:7-10` | engine + format types | `beachdata::Field`, `engine::surface::{Globals, WaveSetup}`, `timeline::w2`; reads `setup.beach_row` by column (`:81-84,146,174,192`) and `setup.wavedata.float(2/3)` (`:316`) | this is the most entangled look file: it is a port of the original's mesh builder, not look tuning. Give it a render-facing input struct (colour ramp, bump falloff, alpha, foam mode, tiling) filled by the original module | M |
| `look/gamemesh.rs:13-27,172` | addresses, recovered table | `ROW_MASSES` (`0x684178`), `COLS/ROWS` (`0x6840c4/c8`), `FUN_005bf230`, `FUN_004a8410` | table to original data set; strip at copy | S |
| `look/gamemesh.rs:185-187,371-391` | look tuning | `CUBE_GAIN`, `BASE_DIM`, `FOAM_MAX`, `LIP`, `REFLECT*`, `SEE_THROUGH` sit in the same file as the ported builder; `FOAM_MAX` and `LIP` are duplicated from `wavemesh.rs:107,179` | move the tuned constants to `wavemesh.rs`/`water.rs`, single definition | S |
| `look/wavemesh.rs` | clean | pure look maths on `(y, z)` columns; only beach names in comments (7) | none: this is the model for the others | - |
| `look/mod.rs`, `look/spray.rs` | clean | empty plugins | none | - |

Environment overrides (`KSPS_WATER_DEEP`, `KSPS_WATER_ALBEDO`,
`KSPS_RIDER_FLOOR`, `KSPS_NOCUBE`, `KSPS_CAMLOG`) are debugging hooks in
shell code; harmless, rename at copy.

## 6. What got worse since the spec

1. `engine/surface.rs`: `WaveSetup::load` gained a call to
   `wave::resolve_wave_file` and the `level_name()` fallback; `WaveSetup`
   gained `wave_file: String` (an original file name carried in an engine
   type) and `foam_markers`; `MARKER_FOAM_BOX` is a new recovered table in the
   engine. Small, but each is one more thing in the wrong layer.
2. `look/water.rs` and `look/rider.rs` introduced the first look values
   keyed by original beach names inside what should be shell code.
3. `look/gamemesh.rs` made viewer look code read `beachdata::Field` columns
   and `wavedata` values straight off `WaveSetup`, which gives the engine's
   `beach_row`/`wavedata` format fields a new consumer outside the engine.
4. `chase_cam.rs` put about 20 recovered camera constants in shell code, and
   the viewer went from 5 to 13 uses of `engine::testdata` (the 8 new ones are its tests).
5. Three process-wide statics (`water::LABEL`, `water::BEACH`,
   `water::CUBE_ENV`, plus `wavemesh::VIEW`, `gamemesh::LAST_FOLD`) carry
   original-asset state into mesh builders, hiding the dependency from
   function signatures.

Better: `main.rs` shrank by about 290 lines into `look/`, `pause.rs` and
`chase_cam.rs`; `look/wavemesh.rs` is install-independent.

## 7. Quick wins that cost nothing now

All are small, behaviour-neutral, and stop the debt growing while graphics
work continues:

1. Rule for new code: nothing new under `engine/` may name a `crate::<format>`
   type, a file name or a path; nothing new under `look/` may name a beach,
   an asset file or `ksps_formats`. Add both to the lane agents' briefs.
2. `look/water.rs`: have `wave.rs:1450` pass a `WaterPalette` (resource)
   instead of a label; move `PALETTES` and `rider.rs` `NIGHT` to one
   `look/original_beaches.rs` (or the level module). S.
3. `look/gamemesh.rs`: add a small `MeshLook` input struct filled once from
   `setup.beach_row`/`setup.wavedata`; the builder stops importing
   `beachdata::Field`. Dedupe `FOAM_MAX`/`LIP`. S.
4. `look/sky.rs`: move the `"CUBEENV.DDS"` lookup and the piece-name match
   into `level.rs`; keep material rules in `look`. S-M.
5. `engine/ride.rs:1141`: add `tube_table` to the engine `Beach` (filled in
   `from_row`) so the step path stops touching `beachdata::Field`. S.
6. `engine/surface.rs`: keep `wave_file` out of `WaveSetup` (return it from
   `load` beside the setup). S.
7. Write `tools/clean_audit.py` now with the patterns used for this report.
   Baseline numbers (non-test engine `.rs`): 695 addresses, 579
   `FUN_/DAT_` names, 65 `FITTED/ORACLE-FED`, 4 `include_str!`, 2 executable
   readers, 42 lines naming a format-crate module (some inside in-file test modules). A lane can then be told "do not
   raise the count".
8. Start `states.rs` with named ids and use it in new code only; convert
   old arms opportunistically.
9. Mark `surf.rs`/`fall.rs` legacy in their module docs and stop new modules
   importing them (`look/rider.rs:23` is the one new offender).

## 8. Suggested order when the split is taken up

1. Audit tool and baseline (S). 2. Move 1:1-only files: `score`, `freerun`,
`testdata`, `frame_from` + `field_map.json` (M). 3. Move all I/O:
`WaveSetup::load`, clip loading, trick table, crash table, `Session`
path constructors (M-L). 4. Engine-owned types for break script, wave grid,
beach, wavedata values, streams (L). 5. Tuning struct and state-id table
(L, mechanical). 6. Viewer `main.rs` break-up and shell types (L).
Steps 2 and 3 remove every file-system and snapshot dependency and are
low-risk; step 4 is where 1:1 scores need watching.
