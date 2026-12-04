# One-to-one play feel: design

## Intent

The rebuild should feel the same in the hands as the real game: every control,
including airs and tricks. The owner judges by playing, and has said many
times that the rebuild "still doesn't feel like the original". Months of
fitting a hand-built model to summary statistics have not closed that gap.
This design replaces "tune until it feels closer" with a test that says
exactly which piece of logic is wrong.

Proof comes on keyboard first. Controller support follows, either by tuning
or by feeding the real game a virtual controller so analogue input can be
recorded like everything else.

## Where things stand (2026-11-13)

- A comparison rig exists under `tools/compare/` (see its `README.md`,
  `TELEMETRY.md`, `REAL_TAP.md`, `PROBES.md`). It can launch the real game
  under Wine, drive its menus and ride it with injected keys, read the rider
  out of its memory every frame, replay those inputs through the rebuild, and
  diff the two with one formula.
- Replaying real inputs at Sebastian, the rebuild parts from the real rider by
  1 unit in a median 0.52 s. Known causes: turn direction and rate, no speed
  gained from the wave, too little lost in turns, too much board slip, a
  launch that fires on any hard climb, no limits at the back of the wave or in
  the flat, a wave that loops every 60 s, and a picture mirrored left to
  right.
- An agent is part-way through fixing the first few of those by fitting. Its
  work is kept where it passes the test below and replaced where it does not.

## Goals

1. Every state the real rider enters, under every control, is reproduced by
   the rebuild: paddling, take-off, standing, turning, carving, crouching,
   snaps, tail slides, floaters, tube riding, launching, airs, grabs, spins,
   landings, bogging, wipe-outs and respawn.
2. The edges behave as the real game's do: over the back, into the flat, and
   at each end of the wave.
3. The wave matches: the surface the rider is queried against (height and
   tangent at any point and time), and its timeline — life, build, break
   stages and phase. The rebuild's surface currently needs a fitted 0.87
   height offset and is up to 1.2 units out over part of the face, so the
   surface is a port in its own right. *(My call: it cannot be left out,
   because free-running play has to compute it.)*
4. What the player sees that bears on feel matches: the picture is not
   mirrored, the camera follows as the real one does, and the rider stays
   attached to the board in every state.
5. A finish line that can be checked before anyone picks up a controller.

## Non-goals

- Menus, career mode, unlocks, HUD and scoring, except any meter or counter
  that gates a control (if a special meter decides whether a trick is
  available, the meter's logic is in scope; drawing it is not). *(My call.)*
- Visual parity beyond what bears on feel: water shading, spray, foam and
  scenery are separate work.
- Other surfers' stats, goofy stance, multiplayer. Default surfer first.
  *(My call; stance is the first thing to add after.)*
- The native-Windows invisible-wave fault.

## Anti-goals

- A fitted constant standing in for a mechanism that could have been
  recovered. Fitting is allowed only where the binary's logic is ported and a
  data value is genuinely missing, and it is labelled as fitted.
- Any comparison where the two sides are computed differently. This has
  happened eleven times (`docs/ride-reference.md`).
- Changing physics to make the screen look right. The physics lives in the
  wave grid's coordinates, where positions from both games overlay; the
  mirror is corrected once, where the world is drawn.
- Consulting leaked source code of the game in any form. Binary, data files
  and runtime observation only.
- Game assets, captures or recordings in tracked paths.

## Constraints

- Tap addresses are valid only for the Wine install's `ksps.exe`
  (SHA-256 `0e454e45…f5c6d`), the same image as the analysed `kspsOLD.exe`.
- The real game runs at 15–25 frames a second under Wine with a variable
  step, pauses when its window deactivates, and has exited unprompted several
  times. Anything that drives it must detect and recover.
- **Writing to the real game** *(owner's decision, 2026-11-13)*: anything may
  be done to the running game as long as restarting the game undoes it —
  pausing and single-stepping it, switching it to its fixed 1/60 step, placing
  the rider, changing values in memory. Anything a restart does not undo (the
  save profile, the registry, files in the Wine prefix, the exe on disk) is
  backed up first. This is what makes a gap-free, frame-by-frame oracle and
  direct coverage of the tube, the lip and the air possible.
- Real input so far is keyboard only: stick −1, 0 or +1. The tap does not read
  a joystick.
- Bells is locked on the Wine profile. Sebastian, Wave House and Trestles are
  open.
- The REA decompiler server is unreliable. Headless Ghidra dumps and capstone
  have been sufficient.
- Agents hit usage limits and session restarts mid-task. Work is cut into
  pieces that can be resumed from files on disk.

## Approaches considered

1. **Keep fitting the model to recordings.** Quick visible progress on basic
   riding, but errors compound within half a second so a mismatch does not say
   which piece is wrong, and there is no model of airs or tricks to fit.
2. **Port the real rider's update step, checked one frame at a time.** Slower
   to start and leans on disassembly, but every mismatch points at one piece
   of logic and "done" is checkable.
3. **Both, split by area** — *chosen by the owner.* The frame-by-frame check
   is the backbone for everything. The fitted model is kept wherever it
   already passes; logic is ported from the binary wherever it does not. Airs
   and tricks are ported outright.

## Design

### 1. The frame oracle (real side)

Extend the tap to write, for every simulation frame, a snapshot of everything
the rider's update reads and writes: the whole player object, its rigid body,
the outputs of the wave query at the rider, the wave's globals, the step
length, and the inputs as the engine read them. Snapshots go to a binary file
beside the telemetry CSV, with a small header naming the build and layout.
Frames where two engine steps fell between samples are marked, not guessed.

### 2. The single-step check (rebuild side)

A harness that, for each consecutive pair of snapshots, seeds the rebuild's
rider and wave from frame *n*, steps once with the inputs and step
length recorded in frame *n+1* (the step into a frame uses that frame's record), and compares the result with frame *n+1*. It reports error per field,
grouped by the state the rider was in, and whether the next state agrees. It
needs a written field map between the real object's offsets and the rebuild's
fields; an offset with no counterpart is a finding, listed as unmapped.

Output is a coverage table: one row per real state, with frames seen, share of
next-state agreement, and error percentiles for position, velocity and
heading. That table is the project's scoreboard and is regenerated, never
edited.

### 3. Coverage recordings

Scripted real sessions that press every action key in every situation — prone,
standing, turning, at low and high speed, at the lip, in the air, in the tube —
on each open beach. The seven action keys beyond stand-up have never been
pressed while riding. The census of states and transitions that results is the
list of what must be matched; a state with too few frames to judge gets more
recording, not a guess.

### 4. Port order

Each step is finished when its states pass the single-step check, then
confirmed by free-running replay.

0. The wave surface query, checked against the real query's recorded outputs
   at the rider, so later steps are not chasing a surface error.
1. Standing, turning and coasting, including the alternating re-pick state.
2. Limits: bogging, the back of the wave, the flat, both ends, wipe-out
   triggers and respawn.
3. Paddling and take-off.
4. The wave's timeline: life, build, stages, and a phase that runs as the real
   one does.
5. Launch and flight.
6. Tricks: face tricks, tube, grabs and spins, landing, and whatever gates
   them.

### The rider's state model

The real rider is a rigid body with full momentum and orientation. The
rebuild's rider is a projected model with one degree of freedom across the
face, so it cannot even hold a real frame's state and will fail the
single-step check by construction. *(My call:)* the rider core is rebuilt
around the real object's state as a new module beside the old one. The old
model stays playable until the new one passes step 1, then is removed. The
fitting agent's in-flight work is committed as it stands and not extended;
what it measured about the real game carries over, its constants do not.

### Step length

The rebuild runs a fixed 1/60 step, which is the engine's own fixed mode and
what real hardware gives. The single-step check runs at whatever step the
recording has, so dependence on step length is tested rather than assumed.
*(My call.)*

### 5. What the player sees

- One reflection at the render boundary so rights are rights; simulation,
  telemetry and replay positions stay in grid coordinates.
- The camera matched against the real view matrix, which the tap can read
  every frame.
- Rider pose and attachment chosen by the real state, so feet stay on the
  board in the air.

### 6. Finish lines

1. **Single step.** For every state in the census: next-state agreement at
   least 99%, and one-frame error at the 95th percentile under 0.02 units in
   position and 2% in speed. *(Tolerances are my call, to be tightened or
   loosened once the first table shows the real numbers.)*
2. **Free run.** Replaying real inputs from a ride's first standing frame, the
   rebuild stays with the real rider about as long as the real game stays with
   itself. Riding may be sensitive enough that tiny arithmetic differences
   grow, so the yardstick is measured, not assumed: the same inputs are run
   through the real game twice and the two real runs compared. If the real
   game cannot be made to repeat itself, the fallback target is within 1 unit
   for a median of 10 seconds. Single step is the hard requirement; emulating
   the original's floating-point evaluation order is taken on only if single
   step passes and free run still falls well short of the yardstick.
   *(My call.)*
3. **Hands, keyboard.** The owner plays both side by side and cannot tell the
   feel apart.
4. **Controller.** A virtual controller feeds the real game stick sweeps; the
   tap learns to read the joystick path; the same checks are repeated for
   analogue input.

### How the work is run

Planning stays with the main session; implementation goes to Opus agents. One
agent at a time owns `crates/`, one owns the real game process and the tap;
they share only files under `tools/compare/` and `captures/compare/`. The main
session reviews, runs the tests and commits. Every agent brief repeats the
clean-room rule and asks for measured facts to be kept apart from inference.

## Left to the builder

- The snapshot file's exact layout and how much of the player object to dump.
- The field map, and how to seed rebuild state that has no real counterpart.
- Which fitted pieces of the current model survive the single-step check.
- How to reach situations a script finds hard to hit (the tube, a clean lip
  launch), including whether to use the game's own replays as extra coverage.
- Which virtual-controller route works under Wine in WSL.
