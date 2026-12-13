# Web game: zero-click KSPS in the browser — design

Date: 2026-12-13. Status: draft for approval.

## Intent

Anyone opens one URL and is surfing within seconds: no install, no menu, no
file to supply. They land on a wave at Sebastian Inlet with keyboard and
controller working, see a short hint that Esc / Start pauses and that the
pause menu switches beaches, and can switch to any other break from there.

The web build is also the occasion to give the rebuild a proper game crate:
today the playable game lives inside `ksps-viewer`, a 24k-line tool whose
`main.rs` alone is ~5k lines and mixes the game with format-checking,
telemetry, demo playback and diagnostics. The user chose to refactor the game
out (approach B below) to make it faster and cleaner, on the condition that
the result **does not drift** from what the viewer shows today.

## Goals

1. **Zero-click play.** Visiting the URL downloads the engine and the assets
   for Sebastian plus the default surfer, then starts a ride. No click is
   needed to start (browsers may need one input before a gamepad is reported;
   that is acceptable).
2. **Keyboard and controller.** The controller mapping is unchanged
   (`pad.rs`). The keyboard is remapped for modern keyboards without a numpad
   (user's decision), see *Input*.
3. **On-screen controls guide:** a small, collapsed panel in a screen corner
   that expands to show every key and pad button. On first load it shows,
   expanded or as a one-line hint, which button pauses (Esc / Start) and that
   beaches can be switched from the pause menu; it collapses after a few
   seconds or on the first pause, and the player can open it again at any time
   (a key and a click both work).
4. **Every beach from the original game, all working well** (user's
   decision). The pause menu lists all of `BEACHDATA.DAT`'s beaches, each
   downloaded only when chosen. "Working well" means: the engine starts a
   session on every one (no fallback to the old rider model exists in the
   game crate), and each beach's wave timeline is checked against the real
   game the way Sebastian, Trestles and Indoor already are
   (`engine_mode.rs` `CHECKED_BEACHES`). Today the other beaches are
   "timeline UNCHECKED", and some may not start an engine session at all, so
   this is real reverse-engineering work, not packaging: see *Every beach*.
5. **A shared game crate** that both the viewer and the web build run, so the
   game exists in one place.
6. **No drift:** the ride (engine state each tick) is bit-identical to today's
   viewer in engine mode, and the picture matches today's viewer at fixed
   frames (see *Drift guard*).
7. **Faster:** measured frame time and beach load time no worse than today
   natively, with the gains the refactor makes possible taken (see
   *Performance*).
8. **Input designed for touch later:** gameplay reads an abstract input
   (stick, buttons), so mobile touch controls can be added as one more source.

## Non-goals

- Sound and music. The pack carries no `SOUNDS/` (264 MB of the 505 MB).
- Touch / mobile controls (later; goal 8 only keeps the door open).
- The front end, career, challenges, menus beyond the pause menu.
- WebGL2 fallback. Target is WebGPU (current Chrome, Edge, Safari, Firefox).
- The old rider model (`surf.rs`, `KSPS_OLD_RIDER`) in the game crate. It
  stays in the viewer only, untouched (see *Open for the user*).

## Anti-goals (failure even if it works)

- Any engine or presentation number changing as a side effect of the
  refactor. Behaviour changes are separate commits with their own evidence.
- Any original game file, or anything derived from one, in a git repository.
  The `.gitignore` clean-room rule holds; the asset pack lives only on its
  host.
- Two copies of any gameplay or look code (one for the viewer, one for web).

## Constraints

- **Browsers have no filesystem and no `std::thread`.** The viewer reads files
  synchronously in ~27 places and prepares beaches on worker threads
  (`beach_switch/prepare.rs`). The game crate must do neither directly.
- **`ksps-formats` stays dependency-free and unchanged in behaviour.** It is the
  deterministic core the differential harness compares against the original.
  It does, however, need **new API** (decided while writing this, as the
  builder's call): `Session::new` takes a game directory and reads with
  `std::fs` (walking every `.ST2`, `scoring::read_tuning`,
  `levelobj::LevelData::load`), reads the crash table and trick lists out of
  `kspsOLD.exe` / `ksps.exe` (`limits::load_crash_table`, `trick::find_exe`),
  and seeds from `SystemTime::now()`, which panics on wasm. It gains a
  constructor over a file source (a small trait of its own, no dependencies)
  and an explicit seed; the existing path-based constructor becomes a thin
  wrapper over it, so native behaviour is unchanged, and the engine tests
  prove it.
- **Bevy 0.20**, as today. The custom shader (`look/ripple_fade.wesl`) must run
  under WebGPU.
- **Engine timing:** 60 Hz fixed tick, at most 4 ticks per frame, as
  `engine_mode.rs` does now.

## Approaches considered

- **A. Compile the existing viewer for the web** behind an in-memory file
  store, beach preparation on the main thread, debug features switched off.
  Least new code and no drift risk, but keeps the game buried in the viewer
  and leaves the viewer's weight in the web build.
- **B. Refactor the game out into its own crate (chosen).** The game —
  engine session, presentation, input, pause, beach switch — moves into a
  shared crate; the viewer becomes that crate plus its tools; the web build is
  that crate plus a thin browser shell. More work and real drift risk, which
  the drift guard below exists to contain. Chosen by the user for performance
  and cleanliness.
- **C. Move all loading onto Bevy's async asset system.** Idiomatic, but touches
  every loader for no player-visible gain and the most regression risk.

## Design

### Crates

```
ksps-formats   (unchanged)  parsers + engine::Session, no deps
ksps-game      (new)        the game as Bevy plugins; no std::fs, no threads
ksps-viewer    (slimmed)    ksps-game + dev tools; native only
ksps-web       (new)        wasm entry point + browser shell; tiny
tools/pack     (new)        builds the asset pack from a local install
```

**`ksps-game`** holds everything a player sees and touches in engine mode,
moved from the viewer, not rewritten:

| from the viewer | into `ksps-game` |
| --- | --- |
| `engine_mode.rs` (engine-mode parts) | session driving, fixed tick |
| `chase_cam.rs` + the orbit/chase code in `main.rs` | camera |
| `anim.rs`, `board_anim.rs`, `fall.rs` | rider and board animation, falls |
| `level.rs`, `textures.rs`, mesh loading in `main.rs` | level assembly |
| `look/` (minus `animcheck`, `clipcheck`) | water, sky, spray, shadow, ripple |
| `spray.rs`, `underwater.rs`, `mirror.rs`, `wave.rs` (drawing) | effects, render boundary |
| `pad.rs` | input, behind the abstract input below |
| `pause.rs`, `beach_switch/` | pause menu and beach switch |

What stays in the viewer: format inspection (stash browsing, isolate piece,
texture/unlit toggles), the old rider model (`surf.rs` and its systems),
`telemetry.rs`, `demo.rs`, `wavefit.rs`, `look/animcheck.rs`,
`look/clipcheck.rs`, `beach_switch/measure.rs`, frame capture, and the
`KSPS_*` diagnostic variables. Where a diagnostic needs to observe the game,
the game exposes it (a resource or an event), and the viewer reads it; the
game never reads `KSPS_*` itself.

The split is done by **moving code and changing nothing else**, one module at
a time, each move a commit that passes the drift guard. Cleanups come after
the move, also guarded.

### Data access

`ksps-game` reads game files only through one resource:

```rust
trait GameData: Send + Sync {
    fn read(&self, path: &str) -> Option<Arc<[u8]>>;   // ready bytes, or None
    fn request(&self, path: &str);                       // start fetching
    fn list(&self, dir: &str) -> Vec<String>;            // from a manifest
}
```

- **Native (viewer):** backed by the install folder (`KSPS_DATA` / the test
  data lookup, as today). `request` is a no-op, `read` reads the file.
- **Web:** backed by an in-memory map filled by `fetch` from the pack host.
  `list` comes from the pack's manifest, so the beach menu works without a
  directory listing.

Startup waits (behind a small loading screen) until the first beach's files
and the shared files are `read`-able, then runs the existing first-load path.

### Beach preparation without threads

`beach_switch/prepare.rs` does its work in a background thread today. In the
game crate, preparation becomes a function of `(bytes in) → prepared beach`
with no thread of its own, and the caller decides where it runs:

- **Native:** Bevy's `AsyncComputeTaskPool`, i.e. off the main thread as now.
- **Web:** the same task pool, which on wasm runs on the main thread between
  frames; the existing spinner covers the wait. Prefetching neighbours while
  the menu is open still applies, but on web it is limited to downloading
  (not preparing) them, so the menu stays responsive.

### The pack

`tools/pack` reads a local install and writes:

```
manifest.json            every file in the pack, its size and hash
shared/…                 the small files every beach needs (BEACHDATA.DAT,
                         COMMON.ST2, SYSTEM.ST2, interface/, …)
surfers/KELLYSLA.ST2 …   surfers
beaches/SEBASTIA.ST2 …   one file per beach, as shipped
```

**No executable is published** (user's decision). The engine's crash table
and trick lists, which it reads from `kspsOLD.exe` / `ksps.exe` today, are
extracted by `tools/pack` into one small data file (`shared/tables.bin` or
similar) in a format `ksps-formats` defines and reads through its file
source. Native keeps reading the exe as now; a test proves the extracted
tables equal what the exe yields.

Files are the original bytes (no conversion) at first; the host serves them
brotli-compressed with long cache lifetimes, named by hash so a new pack
never serves stale files. The tool reports which files the game actually
opened during a scripted run of every beach, so nothing unused ships. No
`SOUNDS/`, no `DEMOS/`, no front end, no `CHALLENG/`.

Expected first load: the wasm build (budget ≤ 15 MB compressed) + shared files
+ Sebastian (~7 MB) + one surfer (~2–3 MB).

The pack URL is one constant in `ksps-web`'s config, overridable by a query
parameter for testing.

### The web shell (`ksps-web`)

A `cdylib` built with `wasm-bindgen` (via Trunk or `wasm-bindgen-cli`; the
builder's choice), producing `index.html`, the JS glue and the `.wasm`. It:

- creates the canvas full-window and starts `ksps-game` with the web
  `GameData` pointed at the pack;
- shows a loading bar driven by the bytes fetched;
- shows a plain error if WebGPU is missing or the pack cannot be reached;
- shows the controls hint (goal 3) once the ride starts.

It is deployed as static files (Cloudflare Pages or GitHub Pages) from this
repo, by CI or by hand.

### Input

Gameplay reads one `PlayerInput` resource per frame: stick (x, y), and the
buttons the engine knows. Keyboard and gamepad are two systems that write it.
The gamepad mapping and dead zones move unchanged from `pad.rs`. Touch,
later, is a third. Pause and the beach menu read the same resource.

**Keyboard, remapped** (user's decision: WASD and arrows, no numpad). The
proposal, which mirrors the pad's diamond so the guide reads the same for
both:

| action | engine button | new key | old key | pad |
| --- | --- | --- | --- | --- |
| steer / paddle (the stick) | — | W A S D | arrows | left stick |
| Floater | Triangle | ↑ | KP8 | Y |
| Jump | Cross | ↓ | KP2 | A |
| Grab turns | Circle | → | KP6 | B |
| Carve / snaps | Square | ← | KP4 | X |
| Spin left | L1 | Q | Del | LB |
| Spin right | R1 | E | PgDn | RB |
| Camera mode | — | C | KP7 | — |
| Rear view | — | V | KP9 | — |
| Pause / beach menu | — | Esc (also P) | Esc | Start |
| Controls guide | — | H (or click) | F1 | — |

The old numpad keys stay bound as well, so nothing that worked stops
working. In the pause menu, W/S and the arrows move, Enter / Space select.
P is offered next to Esc because the browser takes Esc to leave fullscreen.
The exact keys may be adjusted once played; the guide is generated from the
same table, so it can never disagree with the bindings.

### Every beach

Goal 4 is a work stream of its own, run in the existing RE/port lanes, not
part of the refactor:

1. A scripted run tries `Session` on every `BEACHDATA.DAT` beach and lists
   which start and which fail, and why.
2. Each failing beach is fixed in `ksps-formats` (RE account, port, check)
   until it starts.
3. Each unchecked beach gets its wave timeline checked against a real-game
   recording, as the three checked beaches were, and joins
   `CHECKED_BEACHES`.

The web game can ship before step 3 finishes for every beach; until then the
menu marks unchecked beaches "beta". A beach that does not start is not
listed (and shows as a failing item in step 1's report) — it is never
silently replaced by anything else.

### What the player gets, and what stays developer-only

Builder's call, recorded here: the game crate shows no debug overlay (the
engine-mode text — state, zone, seed, notes — and the F1 key table stay in
the viewer). The camera is the chase camera with right-stick look; the
orbit toggle, mouse orbit, and the format-inspection keys (t, u, n, b, w, m,
k, h, -/=, F2–F4) stay in the viewer. Reference frames for the drift guard are
captured with the overlay off (`KSPS_NO_OVERLAY=1`).

### Drift guard

The guard runs **locally**, not in CI: its reference frames are pictures of
original assets, which the clean-room rule keeps out of git. A script in
`tools/` runs it; each move commit's message records that it passed. Replay
input files are ours (stick and button streams, no game data) and are
committed. Before any move, one commit adds what the checks need to today's
viewer: engine-mode telemetry in the `SCHEMA.md` format (today it is ignored
in engine mode), and repeatable capture by fixed tick
(`TimeUpdateStrategy::ManualDuration`) instead of wall-clock seconds. The
baselines are recorded from that commit.

Drift is checked before and after every move commit:

1. **Engine:** scripted inputs (`KSPS_INPUT_REPLAY` files that already exist
   for the ride comparisons) run through today's viewer and through
   `ksps-game`, writing the `tools/compare/SCHEMA.md` telemetry. The two CSVs
   must be **identical**. This should hold trivially (the engine is
   `ksps-formats` either way) and catches input or tick-loop changes.
2. **Presentation:** the same replays with frame capture (`KSPS_CAPTURE`) at a
   fixed set of frames on three beaches (Sebastian, Pipeline, one night
   break), at a fixed window size. Before the refactor, today's viewer records
   the reference frames once; after each move the frames must match within a
   small per-pixel tolerance (GPU nondeterminism only). Camera traces
   (`KSPS_CAMTRACE`) must be identical.
3. **Web vs native:** the same capture run through the web build (headless
   browser) must match the native frames within the same tolerance, once the
   web build exists.

A reference frame or trace is only re-recorded in a commit that says why the
picture is meant to change.

### Performance

The refactor itself must not slow anything. Measurements, taken before and
after with the existing `KSPS_FRAMETIME` and `measure_beach_load`:

- frame time (mean and 99th percentile) on a scripted ride at Sebastian,
  native release;
- beach load time, native;
- on web: time to first ride frame on a clean cache, frame time.

Targets: native no worse than today; web holds 60 fps at 1080p on a
mid-range laptop's integrated GPU, and reaches the first ride frame in under
10 s on a 50 Mbit connection with a clean cache.

Gains to take once things are separated, each guarded by the drift checks:
removing per-frame work that only the viewer's tools need (debug views,
overlay text rebuilt every frame, the old model's run conditions), and
whatever the frame-time profile shows. The builder profiles first and picks.

## Left to the builder

- The order the modules move in, and how `main.rs` is cut up.
- Trunk vs `wasm-bindgen-cli`; CI layout; Pages host.
- The exact tolerance for frame comparison, and the frames chosen.
- Loading-screen and hint styling (plain is fine).
- Whether the wasm build needs `wasm-opt` and which Bevy features to drop to
  meet the size budget.

## Open for the user

- **The old rider model** (`surf.rs`, 3.5k lines, `KSPS_OLD_RIDER`). The design
  leaves it in the viewer, unchanged. If it is no longer needed, deleting it is
  the biggest single cleanup available.
- **Site name and domains** (site, and the separate pack domain). Not needed
  until deployment.
