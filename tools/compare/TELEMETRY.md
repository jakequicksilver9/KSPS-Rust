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

**What it cannot:**

- the wave's phase and break stage. They are not columns. A rebuild file
  replayed into a fresh run shares the wave clock only because both runs
  start at clock 0 and step it identically; a real-game file starts on
  whatever wave this viewer's clock has at frame 0;
- the board's own yaw (not in the file; a sliding board's heading is not its
  travel), and everything internal to the model: the turn's ramp state, the
  lean and its clip step, the landing and pre-launch timers, how long the
  ride has lasted. All start from rest;
- a state id this model's machine has no arm for: it is held until something
  the machine does handle moves it on;
- inputs the file does not have. A shipped demo has none (see 3), so a demo
  CSV replays as a centred stick from the demo's starting position.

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
