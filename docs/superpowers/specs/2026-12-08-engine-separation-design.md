# Engine separation: preparing KSPS-Rust for a clean fork

Date: 2026-12-08. Status: draft, deferred until KSPS-Rust is further along.

## Intent

Two projects will come out of this work:

- **KSPS-Rust** (this repo, `github.com/jakequicksilver9/KSPS-Rust`) stays the
  1:1 Rust rewrite of Kelly Slater's Pro Surfer (PC, 2003). It runs on the
  original game's files from the user's own install, and it keeps everything
  that serves faithfulness: the format readers, recordings of the real game,
  scoring against them, reverse-engineering notes and binary addresses.
- **The surf game repo** (working name; final name to be chosen) is a separate
  repository that takes **one copy** of the engine and then diverges on its
  own: improved graphics, new gameplay mechanics, new wave shapes, all-new
  assets. It must never contain copyrighted material from the original game,
  so it can be published and stand on its own.

This design covers only the preparation inside KSPS-Rust, so that the copy can
be taken cleanly, plus the checklist for taking it. Building the surf game
itself is out of scope.

## Goals

1. The engine compiles and runs with **no dependency on the original game's
   files, formats or values**. The compiler, not discipline, enforces this:
   the engine crate does not depend on the format crate.
2. Everything the engine needs from outside arrives as **engine-owned plain
   data types** (wave shape, beach, break script, clip roles, tuning). In this
   repo a loader fills them from the original files; in the surf game a new
   loader fills them from new assets.
3. Values recovered from the original game (tuning tables, the sine table,
   mode parameters, multipliers, the field map) live **outside the engine**, in
   KSPS-Rust's loader, as one "original game" data set.
4. The viewer is split so its rendering and input shell is separable from its
   original-asset loading and its 1:1 debugging tools.
5. A **clean-copy checklist and an automated audit** say exactly what to strip
   or replace when the copy is taken, and confirm nothing was missed.
6. 1:1 behaviour is unchanged: every existing test and recording score passes
   with the same numbers before and after.

## Non-goals

- No new gameplay, wave shapes or graphics here. Those belong to the surf game.
- No ongoing sync. After the copy, the two repos share nothing; fixes found
  later in KSPS-Rust are carried over by hand if wanted.
- No extension points or plugin system for future mechanics. The fork edits
  its copy directly.
- No change to how KSPS-Rust loads or renders the original assets, beyond
  moving code behind the new boundary.

## Anti-goals (failure even if it compiles)

- Any 1:1 regression: a recording score that changes, a state that behaves
  differently.
- An "engine" crate that still smuggles original data in: a table copied from
  the binary, an original clip name, a file name like `SYSTEM.ST2`, an
  `include_str!` of recovered data.
- Making KSPS-Rust worse to work on: the reverse-engineering annotations
  (addresses, `// FITTED:` / `// ORACLE-FED:` labels, function names from the
  binary) stay in this repo's engine. Stripping them is a copy-time step, not
  a change here.

## Constraints

- The existing clean-room rule stands: never consult the leaked PS2 source;
  no game data, recordings or install-derived values in tracked paths or
  compiled binaries.
- The engine stays dependency-free (no Bevy, no I/O), as `ksps-formats` is now.
- Existing project conventions: stage by name, no workspace `cargo fmt`,
  `cargo test -p <crate>` must pass for every crate, commit trailer.
- Lane agents and their docs (`.claude/agents`, `ksps-lanes` skill) reference
  `crates/ksps-formats/src/engine`; they must be updated to the new paths.

## What exists today

- `crates/ksps-formats` (~30k lines) holds both the format readers (`st2`,
  `anmx`, `xbmesh`, `beachdata`, `wavedata`, `breakfile`, `wavemode`,
  `snapshot`, `replay`, ...) and the engine (`src/engine`, ~20k lines incl.
  tests). It is dependency-free.
- The engine imports the readers directly:
  - `surface.rs` opens `.ST2` stashes, parses the beach and wavedata text
    tables, holds `beachdata::Beach`, `wavedata::Record` and
    `anmx::Stream` in `WaveSetup`, and uses `breakfile::{BreakScript,
    MODE_PARAMS, MULTIPLIERS}` and `wavemode::sine_table`.
  - `takeoff.rs` and `trick.rs` open `.ST2` stashes to read animation clips.
  - `timeline.rs` uses `breakfile::{Keyframe, Lcg, ROLL_SCALE}`;
    `session.rs` uses `wavedata::Value` and `breakfile::Lcg`.
  - `ride.rs` builds its `Beach` from a `beachdata::Beach` row.
  - `state.rs` and `score.rs` use `snapshot` (the recorder format) to build
    frames and score them; `state.rs` embeds `field_map.json`.
  - `step.rs` carries `oracle_reads`: values fed from the live game.
- About 600 binary-address references (`0x4d00e3` style) appear in engine
  comments and names; clip ids such as `0x4a` and names such as
  `ALL_IDLE_LAYING` identify the original animation set.
- `crates/ksps-viewer` (~17k lines, Bevy 0.20): `main.rs` 5,000 lines,
  `surf.rs` 3,500 (the older rider model), `engine_mode.rs` 1,400 (drives
  the ported engine), plus `wave`, `level`, `textures`, `anim`, `telemetry`,
  `demo`, `mirror`, `wavefit`, `pad`, `spray`, `fall`.

## Approaches

The copy model was decided: **one copy, then the surf game diverges on its
own** (rejected: a shared engine crate both repos keep depending on, which
would force extension points and keep the engine clean forever at the cost of
KSPS-Rust's annotations).

How the copy is produced was decided: **a scrubbed copy of `ksps-engine`,
renamed `surf-engine`**, in a repo named `surf-game` (working name). Rejected:
re-authoring the surf engine from address-free behaviour specs by a writer
who never sees this code. That is the strongest defence against a
derivative-work claim, but the user judged the risk low for a 2003 game no
longer sold, and chose to keep the engine modular instead, so any one system
can be re-authored later if the risk changes. This is why per-system
modularity (below) is a goal in its own right.

For the preparation inside this repo there is one sensible approach:

- **Chosen: split into crates so the boundary is compiler-enforced.** A new
  `ksps-engine` crate that depends on nothing; `ksps-formats` keeps the
  readers; a new loader crate maps formats into engine types and holds the
  original data set; 1:1-only scoring lives beside the loader, not in the
  engine.
- Rejected: keep one crate and separate by module or Cargo feature. Nothing
  stops a later change from importing a reader into the engine again, and the
  copy would need careful hand-pruning instead of "take this crate".
- Rejected: defer separation to copy time. The engine/format tangle would be
  untangled under time pressure, with no 1:1 tests to catch regressions once
  the copy has left the repo.

## Design

### Crate layout after the change

```
crates/
  ksps-engine/      engine: state, step, surface/wave sim, all rider states.
                    Depends on nothing. Takes engine-owned data types.
                    (keeps RE annotations in this repo)
  ksps-formats/     readers for the original file formats (unchanged role,
                    engine removed)
  ksps-original/    loader: reads the install via ksps-formats and builds the
                    engine's data types; holds the original data set (tuning
                    tables, sine table, mode params, multipliers, field map,
                    clip-role mapping); 1:1-only code: snapshot frames,
                    scoring, oracle reads.   (name is the builder's call)
  ksps-viewer/      Bevy app, reorganised into modules (below)
```

Dependency direction: `viewer -> original -> {formats, engine}`;
`engine` depends on nothing; `formats` does not know the engine.

### Engine-owned data types

The engine defines plain structs for everything it receives, named for what
they mean in a surf game rather than after the original files:

- **Wave shape / beach**: today's `WaveSetup` content without the format
  types: the profile and break data the surface needs, beach parameters now
  read from a `beachdata::Beach` row, the wavedata record's values as typed
  fields rather than a `wavedata::Record`.
- **Break script**: the keyframes, random generator and roll scale timeline
  needs, as engine types; the `breakfile` parser converts into them.
- **Tuning**: one struct (or a few, per family) holding every value
  recovered from the original binary that the engine needs to behave 1:1:
  mode parameters, multipliers, the sine table, and the many `pub const`
  physics values where they are recovered data rather than engine logic.
  The builder decides per constant whether it is recovered data (moves to
  the original data set) or a structural fact of the algorithm (stays).
  When unclear, treat it as data.
- **Clips**: the engine refers to animation by **role** (an engine enum such
  as idle-prone, paddle, stand-up, carve-left ...), plus the per-clip data it
  actually reads (root-motion/pelvis streams, lengths). The loader maps
  original clip ids and names onto roles. No original clip id or name is a
  key inside the engine's types.
- **Frames for scoring**: the engine exposes its state; turning recorder
  snapshots into frames, `field_map.json`, `score.rs` and `oracle_reads`
  move out of the engine into the 1:1 layer. Where the step function today
  accepts oracle-fed values, it takes them through a plain input the engine
  defines, which the 1:1 layer fills and a standalone game leaves empty.

### Loading

All file I/O leaves the engine. `WaveSetup::load`, `load_clip_pelvis` and
the stash reading in `trick.rs` move to the loader crate, which returns the
engine types. The engine's tests that need real game data move with the
loader (they already skip when the install is missing); engine tests that are
pure logic stay in the engine.

### Viewer split

Reorganise `ksps-viewer` into modules along one line: what a surf game shell
needs versus what only serves the original assets or 1:1 checking.

- **Shell**: app setup, camera, input/pad, rendering of the wave surface,
  rider, spray, HUD plumbing, engine driving (`engine_mode` minus 1:1 checks).
- **Original assets**: `.ST2` indexing, texture/mesh/clip loading, the
  `SYSTEM.ST2` tables, beach-name mapping.
- **1:1 tools**: telemetry, demo replay, mirror, wavefit, recording
  comparison, checked-beaches lists.
- The older rider model (`surf.rs`, `fall.rs`) is kept or marked legacy as
  the builder sees fit, but it sits in neither shell nor engine.

`main.rs` is broken up along these lines; the viewer stays one crate. No
behaviour change.

### Clean-copy checklist and audit

A tool in `tools/` (e.g. `tools/clean_audit.py`) scans a directory tree and
reports every item that would contaminate a clean copy:

- binary-address patterns (`0x` followed by six or more hex digits in the
  original's code range), `FUN_`/`DAT_` names, `kspsOLD.exe` / `ksps.exe`
- original asset names and extensions (`.ST2`, `.XBMESH`, `ANMX`, beach and
  surfer names, clip names), the original game's and publishers' names
- `include_str!`/`include_bytes!`, numeric tables above a size threshold,
  `// FITTED:` / `// ORACLE-FED:` labels and references to recordings

It runs against `crates/ksps-engine` now (to measure what the copy will need)
and later against the surf repo (to prove the copy is clean). A checklist in
`docs/clean-copy.md` lists the copy-time steps: copy the engine crate and the
viewer shell, strip annotations, replace the original data set with original
values of the surf game's own, rename crates, run the audit to zero findings.

Exists as of 2026-12-10: `python tools/clean_audit.py --report | --check | --update-baseline`
(usage at the top of the script; `--check` fails if any count under `engine/` or
`look/` exceeds `tools/clean_audit_baseline.json`).

### Per-system modularity

Each rider-state family (takeoff, face, air, jturn, fturn, trick, leftover,
limits), the wave surface, the timeline and the session already sit in their
own modules. Keep each one replaceable on its own: it talks to the rest only
through the shared state types, the step dispatch and the engine data types,
never by reaching into another family's internals. Where a family does that
today, the builder routes it through a shared type. This is what lets the surf
game rewrite one system without touching the others.

### Calls made on the review's questions

- **Original state, event and sound ids.** In this repo they stay as the
  engine's identifiers (RE traceability matters here), but every raw hex id
  used in dispatch or tables is replaced by a named constant declared in one
  table per kind (e.g. `states.rs`: `pub const PRONE: StateId = 0x05;`).
  The copy-time scrub then renames and renumbers in one place instead of
  rewriting `match` arms across the engine.
- **Tuning in engine tests.** Pure-logic engine tests run on small synthetic
  fixture values defined in the test code. Tests that need the original
  values, and every test that scores against recordings, move to the loader
  crate. The engine crate contains no original data, not even in tests.
- **Oracle-fed inputs.** The viewer already runs the ported engine without
  the live game, so the engine computes its own value for each oracle read.
  The copy takes that computed path; feeding values from the live game stays
  in the 1:1 layer. Any oracle read that has no computed fallback today is
  listed in `docs/clean-copy.md` as a known gap rather than closed here.
- **Viewer shell without the install.** The shell gets its own render-facing
  types (wave mesh, rider pose, textures) that the original-asset module
  fills. A placeholder scene (a procedural wave and a simple rider body) lets
  the shell start with no install present, proving the separation. The
  placeholder contains nothing from the original.

## Copy-time steps (for `docs/clean-copy.md`)

Not done in this repo; written down here so the prep serves them.

1. Create `surf-game` with `git init` and one initial commit. Not a GitHub
   fork, no `filter-repo`, no shared remote or submodule, no reference to
   KSPS-Rust anywhere in it.
2. Copy `crates/ksps-engine` as `surf-engine` and the viewer shell. Do not
   copy `.claude/`, `tools/compare`, `docs/`, `captures/` or `Cargo.lock`.
3. Strip comments carrying addresses, `FUN_`/`DAT_` names, `// FITTED:` and
   `// ORACLE-FED:` labels, and the words "original", "real game", "oracle",
   "recovered". Rename the state/event/sound id tables and clip roles to the
   surf game's own names.
4. Supply new tuning values and regenerate the sine table mathematically
   rather than copying it. Retune by play-testing.
5. No trademarks or names: Kelly Slater, "Pro Surfer", Activision, Aspyr,
   Treyarch, Beenox, real pro surfers, board or apparel brands, look-alike
   logos, HUD or menus, in code, assets or store text.
6. All assets, animation and audio new or licensed; nothing traced,
   upscaled, retargeted or AI-generated from original assets or screenshots;
   new wave profiles and break timelines (never `wavefit` output). Keep a
   provenance ledger (author, tool, licence).
7. Choose the surf repo's licence fresh.
8. Run the clean audit to zero findings, including an exact-match check of
   numeric literals against the loader's original data set.

The audit's word list includes the trademarks in step 5 and the vocabulary in
step 3.

## Left to the builder

- Name of the loader crate.
- The exact data-type shapes, and the per-constant data-vs-logic call.
- The clip-role enum's members (derived from the roles the engine uses).
- The order of the work, provided every step keeps 1:1 scores identical.
- The audit's exact patterns and thresholds.

## Naming

The repo is `surf-game` until the user picks a name. Candidates with no
obvious conflict in a first web search (not a trademark search): Glass Off,
Long Period, Swell Line. Taken: Outer Reef, Duck Dive, Dawn Patrol.

## Accepted risk

A scrubbed copy still follows the original's structure (function
boundaries, state layout, order of operations), which an audit cannot
detect. The user accepts this. The mitigation kept open is per-system
modularity: any system can be re-authored from a behaviour description later.
A games/IP lawyer review before public release remains advisable.
