# Telemetry: the rebuild's side, the demos, and the diff

Everything here writes or reads the CSV in [`SCHEMA.md`](SCHEMA.md). Run
from the repository root. Outputs go under `captures/compare/`, which is
gitignored: the files carry positions on the shipped `.WAVE` grids and fall
under the clean-room rule.

cargo is at `C:\Users\jakeq\.cargo\bin`. If a viewer is already running and
holding `target\debug\ksp-viewer.exe`, build to another directory with
`--target-dir target\telemetry` and run the exe from there.

## 1. The rebuild's telemetry: `KSP_TELEMETRY`

```powershell
cargo build -p ksp-viewer
$env:KSP_TELEMETRY = "captures/compare/rebuild_bells.csv"
$env:KSP_RIDESTATS = "180"          # optional: the scripted pilot, fixed 1/60 step
target\debug\ksp-viewer.exe "Kelly Slater's Pro Surfer/Game/Data/BEACHES/BELLS.ST2"
```

One row per simulation frame, in play and under `KSP_RIDESTATS` alike. In
play the step is the real frame time (capped at 0.05 s, as the viewer always
has), so `t` is the sum of those steps; under the harness it is exactly 1/60.
Unset, nothing is written and nothing changes.

What each column holds on this side:

| column | from |
| --- | --- |
| `x,y,z` | `Surfer::at`, the board, in the wave grid's own frame (the warped surface is built from the grid with an identity transform; the demo player puts recorded positions into the same world). Empty on the single frame between a fall ending and the next ride being placed. |
| `vx,vy,vz` | the model's state velocity, not a derivative: on the water `vel.x` along the crest and `vel.y` along the cross-section's tangent; in the air `(vel.x, vertical, vel.y)`. Empty during a fall. |
| `state` | `surf::Rider::state` |
| `zone` | the authored zone under him through the warped column, the lookup `surf::drive` gates on. Empty during a fall. |
| `airborne` | `Surfer::airborne`. Empty during a fall: he is off the board, neither riding nor flying. |
| `stick_x`, `stick_y` | the turn and the thrust the model was given, after the 0.2 dead zone. The thrust already has Cross folded in (pad up or Cross, whichever is more). Under the harness these are the pilot's. |
| `buttons` | bit0 cross, bit1 square, bit2 circle, bit3 triangle -- the face buttons the model reads. Written into the header as `# buttons: bit0=cross ...`. |

`t` is written to nine places and the sticks in shortest round-trip form.
At five places the steps a reader differentiates over jitter by 0.06%,
enough to move a printed percentile's last digit against the harness's exact
1/60; at four, a pilot stick of 0.8333333 reads back as 0.8333, which was
the first thing to part a replay from the run that wrote it.

### Extra columns, after the schema's fourteen

`SCHEMA.md` fixes the fourteen columns and their order. This side appends
more after them, named in the header line and described in a `#` comment.
A reader that does not know a column ignores it (`diff.py` and
`KSP_INPUT_REPLAY` look columns up by name), and a file without them, such
as the real game's, works exactly as before.

| column | from |
| --- | --- |
| `wave_clock` | `wave::Timeline::clock`, seconds, as the frame was stepped on it |
| `wave_phase` | `wave::Timeline::phase`, the phase accumulator (`DAT_00938758`) that drives the oscillators and the ripple |
| `m_*` (36 of them) | the rider model's whole carried state after the step: every `surf::Surfer` field the next step reads (`m_x`, `m_row`, `m_off_line`, `m_speed`, `m_heading`, `m_travel`, `m_vel_x/y`, `m_lean`, `m_lean_step`, `m_bucket`, `m_prelaunch`, `m_landing`, `m_sliding`, `m_rose`, `m_behind`, `m_under`, `m_turn_dir/rate/turned/abs`, `m_at_x/y/z`, `m_vertical`, `m_was_x/row`, `m_ridden`, `m_off_wave`, `m_facing`, `m_up_x/y/z`, `m_tubed`, `m_on_the_lip`) and `surf::Rider::frames` as `m_state_frames`. Empty during a fall. |

| `yaw` | last, `SCHEMA.md`'s optional column: the board's heading in the x-z plane, `atan2(nose_z, nose_x)`, from the model's heading through the cross-section tangent (`telemetry::yaw_of`). Empty during a fall. |

All are written in shortest round-trip form, so they read back bit for bit.
The `m_*` columns are this rebuild's internals and only this side can write
them; they exist so a replay of the rebuild's own file starts from exactly
the recorded state.

## 2. Driving the rebuild with recorded inputs: `KSP_INPUT_REPLAY`

```powershell
$env:KSP_INPUT_REPLAY = "captures/compare/rebuild_bells.csv"
$env:KSP_TELEMETRY    = "captures/compare/replayed_bells.csv"
Remove-Item Env:KSP_RIDESTATS -ErrorAction SilentlyContinue
target\debug\ksp-viewer.exe "Kelly Slater's Pro Surfer/Game/Data/BEACHES/BELLS.ST2"
```

It runs the `KSP_RIDESTATS` harness -- the same fixed 1/60 step, the same
report at the end -- with the file's `stick_x, stick_y, buttons` in place of
the pilot and the controller, for as long as the file lasts (or for
`KSP_RIDESTATS` seconds, if that is set and shorter). Inputs are placed by
the `frame` column, so a frame missing from the file holds the one before.
The button bits are read by name from the file's `# buttons:` header
(`bitN=cross|square|circle|triangle`); bits it does not name are ignored,
and with no such header the rebuild's own layout is assumed.

**Alignment.** A row records the inputs a frame was stepped with and the
state that step produced. So the file's first row with a position is the
initial condition: the first frame seeds the rider from it and does not
simulate, and frame `n` after that is stepped with row `n`'s inputs. Output
row `n` is then comparable with input row `n`.

**What the seed reproduces:**

- the wave, exactly, when the row has `wave_clock` and `wave_phase`: until
  the seed frame is taken the timeline is held at them instead of advancing,
  so the seed frame rides the recorded surface (the surface is a pure
  function of those two and the fixed roll seed). Without them the replay's
  wave is whatever its own clock has, as before;
- the whole model state, exactly, when the row has every `m_*` column: it is
  put back field for field after the rest of the seed, so it overrides what
  follows;
- position, exactly, as `Surfer::at` and `Surfer::x`; the row is re-solved
  from it with the projection `drive` uses, so on the water y and z snap onto
  this model's surface at that x;
- velocity, when the row has one: along the crest exactly; across the face,
  on the water, only the component along the cross-section's tangent (the
  model's rider has no other across-wave degree of freedom); in the air all
  three, the vertical as `Surfer::vertical`;
- heading and direction of travel, both from the velocity's direction in
  the (x, z) plane;
- the state id, and airborne from the row's flag.

**What it cannot, from the schema's fourteen columns alone** (that is, from
a real-game file):

- the wave's phase and break stage. A real-game file starts on whatever wave
  this viewer's clock has at frame 0 unless the tap writes the two wave
  columns in this viewer's terms, which would mean mapping the engine's own
  clock and accumulator onto them;
- the board's own yaw (a sliding board's heading is not its travel), and
  everything internal to the model: the turn's ramp state, the lean and its
  clip step, the landing and pre-launch timers, how long the ride has lasted.
  All start from rest;
- a state id this model's machine has no arm for: it is held until something
  the machine does handle moves it on;
- inputs the file does not have. A shipped demo has none (see 3), so a demo
  CSV replays as a centred stick from the demo's starting position.

### Self-replay: what it took to track

Replaying one of this viewer's own `KSP_RIDESTATS` files into a fresh run,
then `diff.py A.csv B.csv --stride 1` (it detects the shared inputs and
prints the divergence). Measured on 60-second Bells runs; the harness itself
is deterministic (two runs of it are byte-identical).

| seed | past 0.1 unit | past 1 | past 10 | at 10 s | at 30 s |
| --- | --- | --- | --- | --- | --- |
| the fourteen columns (as first committed) | 0.37 s | 5.17 s | 8.57 s | 24.8 | 59.8 |
| plus `wave_clock`, `wave_phase` | 0.37 s | 5.17 s | 8.57 s | 24.8 | 59.8 |
| plus every `m_*`, sticks at 4 places | 37.7 s | 39.8 s | 42.4 s | 0.000 | 0.031 |
| plus every `m_*`, sticks round-trip | never | never | never | 0.000 | 0.000 |

The last row is byte-identical to the recording in every column, all 3601
frames. The wave columns change nothing for a rebuild file, because the
harness's ride starts on the timeline's first frame in every run (row 0's
`wave_clock` is 1/60), so both runs were already on the same wave; they
matter for any file that does not start there.

**Why the fourteen columns diverge at once.** Seeding the full state and
then putting back, one at a time, what the fourteen-column seed gives
instead (5-decimal position and velocity, the state's frame counter, `rose`,
`ridden`, heading and travel) finds one culprit: the heading. The pilot's
ride starts pointed exactly along the crest, heading pi. The seed derives
heading from the velocity's direction, `atan2(-0.0, -0.73)` = -pi: the same
direction. But f32 pi is above true pi, so sin(+pi) = -8.7e-8 and
sin(-pi) = +8.7e-8, and that sign is all the board's nose has to go on
vertically when it points along a face that slopes only across.
`surf::drive`'s nose gate (`!prone && nose.y <= 0.0`, the engine's
`Y . h <= 0`) takes it: once he stands up at frame 4, the recording gets the
2.5 push along the board and the replay does not, which is the 0.04 of
speed that parts them at frame 5. Every other substitution, the rounding
included, leaves the replay exact for ten seconds; nudging the heading by
1e-6 on the same side does too.

So a fourteen-column seed is not sloppy in general; it is defeated by a
gate sitting exactly on the degenerate pose the pilot starts in. For a
real-game file the lesson is that the board's own yaw is the one piece of
state that has to be seeded rather than inferred: if the tap can write the
board's heading in the wave grid's (x, z) plane as an extra column, the
seed should take it in preference to the velocity's direction. The rest of
the internal state (turn ramp, lean, timers) was **not** tested by this: at
the start of a ride it is at rest in the recording too, so the seed's "from
rest" was right by coincidence. A seed taken mid-ride, or from a real-game
file whose rider is already turning, will start those from rest when they
are not, and how much that costs is still unmeasured.

### Replaying the real game's files

A file whose first comment says `# source: real` is replayed differently,
automatically:

- **On its own clock.** One input per row, each stepped with the row's `dt`
  column, or the difference of `t` from the row before (the live step is
  0.017-0.057 s). The wave timeline advances by the same dt. The copy written
  out carries the source's `t` and `frame`, so the two files line up row for
  row. A rebuild file is still placed by frame at a fixed 1/60, unless it has
  a `dt` column or says it was stepped on the real frame time.
- **stick_y negated**: the tap's is -1 for up, this model's thrust +1.
- **Buttons**: only bit0 (`triangle`, the PC's F, the game's `@T`) is named;
  J, G, C, N, M, KP7, KP9 are dropped. While the rider is down or taking off
  F is the stand-up press, which this model has no input for (its take-off
  is speed-gated; a replay re-seeds the state instead), so the modifier it
  would otherwise be read as is suppressed until the rider can turn.
- **Velocity** at a seed is the central difference of the recorded positions,
  not the tap's momentum (which is 5-6% larger; REAL_TAP.md).
- **State**: `0x04`, which the live game holds while the respawned rider
  paddles in prone, is seeded as `0x06` (`telemetry::real_state`); every
  other id as it is. Internal model state (turn ramp, lean, timers) starts
  from rest: a fresh `Surfer`.
- **Heading** from `yaw` when the file has it, else from the velocity, both
  converted into the model's own (x, across-tangent) plane.

Options, all needing `KSP_INPUT_REPLAY`:

| variable | does |
| --- | --- |
| `KSP_REPLAY_RESEED=02` | re-seed the rider from the file on every row whose state becomes 0x02 (each take-off); `02>4a` on the first standing frame; comma-separated |
| `KSP_REPLAY_WAVE=<offset>` | at each seed, wave clock = the row's `t` + offset |
| `KSP_REPLAY_WAVE=restart:<c>` | at each seed, wave clock = c. The live game starts a new wave at every respawn (`rw_clock` goes to 0 on each 0x54 -> 0x04 in `real_sebastian_live2.csv`) and the take-off comes ~2.5 s later, so `restart:2.5` with `KSP_REPLAY_RESEED=02` is the real clock for a file without `rw_clock` |
| (none, file has `rw_clock`) | the seed's wave clock is the real wave's own |
| `KSP_REPLAY_DATUM=0.8734` | lower real rows by this before seeding (see the wave fit below) |
| `KSP_NO_SECTION_CLAMP=1` | measurement only: lift `surf::drive`'s hold to `standing_section`, which while the rebuild's wave is building excludes the crest the real riders take off on |
| `KSP_TURN_SIGN=-1` | measurement only: turn the board the other way for the same stick |

The phase accumulator is integrated up to the seeded clock (`wave::phase_at`).

Then `diff.py REBUILD.csv REAL.csv --stride 1 --segments 02` reports the
divergence ride by ride (horizontal x-z distance, height separately), and
`response.py REAL.csv REBUILD.csv --segments 02` compares the responses term
by term over the same frames.

### Fitting the wave: `KSP_WAVE_FIT`

`KSP_WAVE_FIT=<real csv>` with a beach loads it, fits this rebuild's wave
clock to the real rider's on-water positions (every 4th row, states 04 05 06
02 4a 1c 3d 32 24), writes `<name>_wavefit.csv` (per-sample residuals) and
`<name>_wavefit_curves.csv` beside the input, prints its findings, and exits.
See `crates/ksp-viewer/src/wavefit.rs`.

## 3. A shipped demo as telemetry: `rpl2csv`

```powershell
cargo run -p ksp-formats --example rpl2csv -- "Kelly Slater's Pro Surfer/Game/Data/DEMOS/REPLAY8.RPL" captures/compare/demo_bells.csv
```

REPLAY8 is Bells, REPLAY0 Mundaka Cloudy, REPLAY4 Pipeline 2 (Mundaka's and
Pipeline's drop frames, so their rates are not usable). One row per recorded
frame: `t`, `frame` and `state` every frame; position (node B, the board,
floats 3..6) and velocity (momentum over the mass of 1.0) every fourth, the
one rider sample per four frames the file holds. `zone` and `airborne` are
not recorded; they are derived on the sample frames exactly as the `takeoff`
example derives them (the rider's z inverted onto the unwarped
cross-section, airborne when more than 1.0 above it). `stick_x`, `stick_y`
and `buttons` are always empty: the replay records the state machine's
output, not the controller.

## 4. The diff: `diff.py`

```powershell
python -I tools/compare/diff.py captures/compare/rebuild_bells.csv captures/compare/demo_bells.csv --labels rebuild,demo
```

With `--stride 1` on a rebuild file it reproduces what `KSP_RIDESTATS`
prints for the same run to the printed digit (speed, along, crossing,
height, reversals, airborne share). They used to disagree because the
harness counted a fall as riding on the water: a fall leaves
`Surfer::airborne` false, so the thrown rider's flight went into every
on-water rate and into the airborne share's denominator, while the CSV marks
those frames empty and `diff.py` skips them. On a 60-second run that was
speed 11.98 against 12.12, crossing 4.68 against 4.69, along 6.30 against
6.29 and airborne 32.5% against 33.3%, and emulating the harness's rule over
the CSV (fall frames as on water, every row in the denominator) reproduced
all four of the harness's figures exactly. The harness now applies the CSV's rule
(placed, no fall in progress, and both frames of a pair on the water) and
`takeoff`'s floor percentile. Its `was_airborne` flag was not the cause; it
was assigned on every frame.

Prints the figures of the "Where the rebuild stands" table in
`docs/ride-reference.md` that the columns support -- each side through the
same function, with the same filters -- plus zone and state shares, and
writes a self-contained HTML report (trajectories top-down and height
against time, state timelines, and divergence against time when the two
files share inputs) to `captures/compare/<A>_vs_<B>.html`, or `--html PATH`.
Python 3 standard library only.

The gap column is (A - B) / B: put the rebuild first.

How it measures:

- **One sampling interval.** Both files are decimated to the coarser of
  their position intervals -- every 4th frame against a demo -- before
  anything is measured, because a rate over four frames is not the same
  statistic as a rate over one. `--stride N` overrides; `--stride 1` on a
  rebuild file reproduces the per-frame figures `KSP_RIDESTATS` prints.
- **On-water pairs.** Rates (speed, along, crossing, height, reversals) use
  pairs of sampled rows both marked `airborne = 0`; a row with `airborne`
  empty counts as neither. Path turn and radius are given on water and over
  every sampled row.
- **Position only.** Every rate, speed included, is a difference of
  positions on both sides. `vx,vy,vz` are never used: the rebuild's are a
  state velocity, and the real-game tap's are about 0.94 of its position's
  derivative.
- **Teleports.** Any step faster than 60 units/s is dropped, and splits the
  rides for the per-ride x span.
- **Time.** `t` by default. `--clock frames` uses frames over the nominal 60
  instead, which is what `takeoff` does; REPLAY8's own clock runs at 59.7
  frames a second, so its rates come out 0.5 to 1.2% lower on `t` than in
  `takeoff`. With `--clock frames` the diff reproduces `takeoff`'s Bells
  figures to the printed digit.
- **Shared inputs.** Rows are matched by frame offset from each file's first
  row; if at least 99% of 60 or more matched frames carry identical
  `stick_x, stick_y, buttons`, the files are treated as sharing inputs and the
  report says how fast the positions diverge.

Not compared, because the columns cannot carry them: board yaw (needs the
rotation), off the face (needs the wave), and the crossing rate on steering
frames only (needs the landing timer).
