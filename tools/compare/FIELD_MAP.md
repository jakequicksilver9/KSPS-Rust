# The rider's field map

`field_map.json` names the words of the snapshot regions (`SNAPSHOT.md`):
one entry per field, `{region, offset, type, name, role, confidence, evidence}`.
Names are the ones `engine::RiderState` uses. `confidence: confirmed` means
observed tracking ground truth (the `.RPL` demos, the telemetry, or an exact
measured identity over the recordings below, together with the code that
writes it); `inferred` means read from code or from a partial measurement.
Every word `fieldscan` saw change while riding is in the map: named if its
meaning is established, `role: "unknown"` (name `unk_<region>_<offset>`) if
not. An unknown changing word is a finding.

`type: "mat3"` is three rows of a row-major 4x4 matrix; such entries carry
`"stride": 16`, the bytes between rows (rows
at `+0x00`, `+0x10`, `+0x20`; the matrix's row 3 is the translation). `M` below
is the motion object at `player+0x36c` (rider.rs); `M+x` is `player+0x36c+x`.

## Inputs (gitignored, `captures/compare/snap/`)

| file | records | contents |
| --- | --- | --- |
| `fm_coast.snap` / `.csv` | 7200 (120 s) | free surf, Sebastian, prone only: Up held 5 s of every 10 s, no F. 16 wipe-outs (0x54) and respawns |
| `fm_ride.snap` / `.csv` | 18000 (300 s) | steered riding: `drive_real`'s feedback heading policy evaluated at every held frame (scratch driver around `snap_real.record(on_stop=...)`); 11 wipe-outs and respawns |
| `fm_demo.snap`, `fm_demo2.snap`, `fm_demo3.snap` / `.csv` | 16000 + 14000 + 12000 (15,828 `DEMO` records) | the attract mode from a freshly launched game's title screen: break flag 0 plays of 1748 (fm_demo) and 2728 (start of fm_demo2; probably the same play, across the gap) and 4095 records, a flag-1 play (Bells, 2436), then the next cycle's first demo (flag 0, 4821). The header's `beach` is read once per file, so fm_demo/fm_demo2 say MUNDAKA2 for every demo in them; which flag-0 demo is Mundaka and which Pipeline is not established. ~770 and ~5000 frames between the files were not recorded |
| `fm_maps.txt` | | `/proc/<pid>/maps` of the game, for `fieldscan --maps` |

```sh
python3 tools/compare/fieldscan.py captures/compare/snap/fm_coast.snap captures/compare/snap/fm_ride.snap \
    --maps captures/compare/snap/fm_maps.txt --out captures/compare/snap/fm_scan.md --json captures/compare/snap/fm_scan.json
python3 tools/compare/fieldscan.py --verify tools/compare/field_map.json captures/compare/snap/fm_ride.snap
```

`fieldscan` scans `player` over `0x0..0x1a53` only (the object is `0x1a54`
bytes; the recorded `0x1a54..0x1fff` is heap past it, masked) and `body` over
its `0x100` recorded bytes, of which the body itself ends before `+0xc0`
(`+0xc0` holds a heap block header, `0x50`; `+0xd0..0xd8` is a neighbouring
RK4 scratch array that equals the velocity).

Live scan (coast + ride, 25,200 records): `player` 1685 words, 961 constant,
724 changing, 561 of them while riding (a state other than 4, 5, 6, 0x54);
`body` 64 words, 40 constant, 24 changing, all 24 while riding. Demo scan
(the three demo files): `player` 1099 changing, 485 while riding; `body` 34
changing, 24 while riding; 41 words change while riding only in the demos
(trick and tube states the live rides never reached). The map has 461 named
entries and 157 unknown ones. It had 54 and 564 (520 from the live scan, 41
demo-only, and the bytes 0x455..0x457 beside `airborne`) before the query
records and flags were named from `WAVE_QUERY.md`.

## The player's step is not `G_DT` (the 1.13–1.22x gap)

The real rider's position moves 1.13–1.22x `momentum/mass * dt` per frame
under the fixed-step recorder. Explained, measured and read from code:

- **The body is a generic RK4 rigid body.** `FUN_004eff90(h)` (called at
  `0x4cc503` from the player update `FUN_004cc3d0`, vtable `0x633880` slot 1)
  packs the state `(position +0x20, momentum +0x6c)` (`FUN_004f0000`), calls
  the integrator object at `body+0x78` (vtable `0x6374d0`: `+0x10` =
  `FUN_004efee0` stores `h`, `h/2`, `h/6` at `body+0x80/0x88/0x8c`; `+0x0c` =
  `FUN_004efbc0`, the RK4 step) with the derivative `FUN_004f00a0`, which
  returns `(velocity, force)` = `(momentum * inv_mass, body+0x08)`, and writes
  the result back with `FUN_004f0040`, which also stores the velocity at
  `body+0x14`.
- **`h` is the wall-clock frame time, not `G_DT`.** In the function around
  `0x510080` the step is a stack argument (`[esp+0x10]`); `0x5100e4..0x51010e`
  loads 0.1 (`0x62e344`; 1/30, `0x62f948`, when `*(0x71bea8)+0x5c` is set),
  compares the argument with it (`fcomp` / `and eax, 0x4100` / `jne`) and, only
  when the argument is larger, stores the limit over it: a clamp to at most
  0.1 s. `0x510119` puts the result in `ebx`, which is pushed to
  `FUN_004a3390` at `0x510149` and on to the session dispatch (e.g. `push ebx`
  at `0x51018f`, `call 0x516840`). `FUN_004a3390` stores it to `0x6e222c` at
  `0x4a33a5` and counts calls at `0x6e2230`. **A full scan of the image**
  (every section, raw bytes `2c 22 6e 00`, and every operand of a resyncing
  linear disassembly of `.text` for an absolute in `0x6e2100..0x6e222c`) finds
  exactly one reference to `0x6e222c`: that store. Nothing reads it by
  address; the rider receives `h` as the argument, not from the global. So
  writing `0x6e222c` would not change the rider's step: pinning it means
  changing the argument or the clamp (e.g. the limit constant), which is the
  next task's call. (A pointer-based access cannot be excluded statically; no
  base address in that range appears either.) The fixed-step bit `0x71c088`
  governs `G_DT` only. Measured: `body+0x80` equalled
  `0x6e222c` on 6/6 held frames, and grew from 0.018 to 0.051 when the stepper
  was slowed between frames, with `G_DT` 1/60 throughout; the idle timer
  `player+0x18e0` rises by `h` per update. Under the recorder (~48 steps/s wall)
  `h / G_DT` is 1.14..1.42 (deciles; ride: 1.16..1.40).
- **With `h`, the scale error goes away; a small residual stays.**
  `position(t) - position(t-1)` against `velocity(t) * h(t)`: ratio median
  1.0000, residual median 0.00022, p99 0.25 (coast, 7199 pairs; the tail is
  presumably the respawn teleports and wipe-outs, not separated); ride (17999
  pairs): ratio 1.0002, residual median 0.0040 (2.2% of the median per-frame
  step, 0.181), p99 0.032, and only 2306/17999 (12.8%) close to 1e-4. Against
  `momentum * G_DT` it is the controller's 1.21–1.26x.
- **The telemetry position is the node, not the body.** `node+0x30` is the
  body position plus the posed rider node's offset (|node - body| deciles
  0.716..0.747 standing, 0.747 prone; 2.6..16.8 wiped out, mode 3, where the
  node no longer follows the body; `fm_ride`), written by the node mirror `FUN_004b4d50` inside the board update,
  before the body step; it is never equal to `body+0x20` (0/17999). Against
  `velocity * h` the node moves with ratio median 0.988 and residual median
  0.035 (ride). That extra is the pose (lean and node offset), not the
  integrator.

Consequences (inference): a frame-exact replay needs `h` per frame, and it is
already in every snapshot (`body+0x80`, previous frame's step). The rebuild's
rider core should integrate with that `h`, not with `dt`. Holding the game at
fixed step does not make the rider deterministic: `h` follows the stepper's
wall-clock pace. Making it so would need the step argument (or its clamp)
forced, not `0x6e222c` (above); not attempted here.

Remaining unexplained: the ride residual (median 0.004 per frame). It is not
the integrator: `velocity(t)` equals `momentum(t-1)` on 17988/17999 ride
records and `force` (`body+0x08`) is nonzero on 0 records, so within the step
the RK4 reduces to `position += momentum/mass * h` with zero force; the
residual must be a direct write to `body+0x20` elsewhere in the update. It is
larger in y (median |r_y| 0.00275) than in x,z (0.00156). Not
`FUN_004b5d40`'s 4/s x,z approach (`0x4b5e17..0x4b5e24`): the board update
calls it only when airborne (`0x4b2be4..0x4b2c00`), and its gate byte
`M+0xf0` (`player+0x45c`) reads 0 on every ride record. Not the ride-line
placement `FUN_004b50e0` (`0x4b565e`) or `FUN_004b58f0` (`0x4b5c66`): those
run in `steer_mode` 2 / 8; `steer_mode` 8 records (270) close exactly, the
residual is in modes 0/4/5. Other stores to `body+0x20..0x28` found by a scan
of `0x4a0000..0x4e0000` for a body pointer (`[x+8]` / `[x+0x374]`) plus `0x20`:
`0x4b0146` (rider.rs: the break-direction lateral offset at `0x4b0163`) and
`0x4b21e8` (writes a stack vector built through `0x403440`); which of them
runs on the water each frame was not traced.

## The wave query block

Each board update (`FUN_004b2480`, the general path) builds a request on the
stack and calls `FUN_005c25d0` at `0x4b2b08` with these out-pointers
(`0x4b26dd..0x4b270c`):

| field | offset | what |
| --- | --- | --- |
| `surface_normal` | `M+0x9f4` = `player+0xd60` | unit, x always 0 (profile in y,z) |
| `water_velocity` | `M+0x9e8` = `player+0xd54` | also .RPL floats 14..16; x == -`rw_rate` on 14557/14557 standing records |
| `zone` | `M+0xa48` = `player+0xdb4` | `zone_prev` `+0xdb8` saved first (`0x4b251a`) |
| main query record | `M+0x338` = `player+0x6a4..0x8bf` | 540 bytes; +0 = query x, +0x0c/+0x10 cell indices (`query_cell_a/b`) |
| `query_point` | `M+0x990` = `player+0xcfc` | the request point after the solve: position + 0.2 heading (95.5%) |

Then `FUN_005c22b0(…, &M+0x554 record, &point, &M+0xa88)` at `0x4b2bdf`
writes `surface_point` (`player+0xdf4`, the target; y = surface height) using
a third 540-byte record at `player+0x8c0..0xadb`. A second query
(`FUN_005c25d0` at `0x4b4595`, record `M+0x11c` = `player+0x488..0x6a3`) writes
`query2_point` (`player+0xd08`, `0x4b45e8`). In `steer_mode` 2 on the water the
board update instead calls `FUN_004b50e0` (ride-line placement, rider.rs),
which uses the same outputs and copies the main record to `M+0x11c`.
The three records share one layout (`WAVE_QUERY.md`), and their words carry
the prefixes `query_` (M+0x338), `query2_` (M+0x11c) and `line_query_`
(M+0x554): `+0x00` `x`, `+0x04` `t`, `+0x08` `line`, `+0x0c` `cell_a`,
`+0x10` `cell_b`, `+0x14` `render_col`, `+0x18` `render_row`, then
`y_c3_00..15`, `y_c2_*`, `y_c1_*`, `y_c0_*`, `z_c3_*` .. `z_c0_*` (the
cross-section spline coefficients, from `+0x1c`). The flags around them:
`query_ok_flags` (`player+0xcf8`), `tube_refused` (`0x470`, a byte), and the
break state `break_active` (`0x474`, a byte: `rw_stage != 0`), `break_mode`,
`break_time_left`, `break_stage`, `break_stage_k` (`0x474..0x484`), written
each board update by `FUN_005c23e0`. `break_stage_k` is not a copy of
`rw_stage_k`: `FUN_005c23e0` recomputes the progress through the stage and
writes 1.0 when the stage's duration is 0.

## The rider-update words (RIDER_STEP.md)

Named from the state handlers and the board update (role `state`;
RIDER_STEP.md has the code addresses and the measurements):

| offset | name | what |
| --- | --- | --- |
| `0x15b8` | `input_class` | class written by the classifier `FUN_004cd8c0` |
| `0x15bc` | `input_class_prev` | the class before reclassifying |
| `0x15c0` | `class_changed` | 1 when the class changed or the rider left zone `0xe`; sends `0x1c`/`0x3d` to `0x32` |
| `0x15cc` | `steer_abs` | `abs(steer_cached)`, the turn amount of `0x1c`/`0x3d` |
| `0x15d0` | `class_zone_prev` | the zone at the classification before last |
| `0x15d4` | `class_zone` | the zone at the last classification |
| `0x15dc` | `sm_clock` | `+= h` once per frame |
| `0x1844` | `sm_done` | frame-done byte of the state-machine loop |
| `0x1848` | `sm_pass_timer` | `+= h` per state-machine pass, 0 while `stick_y < -0.85` |
| `0x1a04` | `zone_exit_pending` | sends the rider to state `0x24` |
| `0xda4` | `backward_timer` | `M+0xa38`, the crash test's riding-backwards timer |
| `0xda8` | `wipe_timer` | `M+0xa3c`, time wiped before the respawn |
| `0xdb0` | `respawn_clock` | falls by h from 0 after a respawn |
| `0xddc` | `lean_integral` | `M+0xa70`, the denominator of the orientation's up-vector blend |

## The wipe-out words (LIMITS.md)

Named from the crash `FUN_004b0520`, the pelvis setup `FUN_004d8db0`, the
pelvis motion `FUN_004d7f70`, the mode-3 handler `FUN_004d6ae0` and the
respawn `FUN_004b0110` (role `state`; LIMITS.md has the code addresses and the
measurements):

| offset | name | what |
| --- | --- | --- |
| `0x455` | `airborne_prev` | `M+0xe9`, airborne of the previous board update (orientation fallback) |
| `0x458` | `fallback_counter` | `M+0xec`, the orientation fallback counter; -1 after a respawn |
| `0xda0` | `crash_code` | `M+0xa34`, indexes the crash table `0x66fa38` (stride `0x4c`) |
| `0xda8` | `wipe_timer` | `M+0xa3c`, `+= h` while wiped; respawn once it passes `wipe_limit` (was typed u32) |
| `0xdac` | `wipe_limit` | `M+0xa40`, 50 at the crash, 0 when the last clip ends or J is pressed |
| `0x1894` | `pelvis_velocity` | velocity of the wipe-out pelvis point |
| `0x18a0` | `pelvis_point` | the pelvis point; the node translation while wiped |
| `0x18ac` | `wipe_water_velocity` | spring target of phases 3..5 |
| `0x18b8` | `wipe_normal` | surface normal at the pelvis point |
| `0x18c4` | `wipe_zone` | zone at the crash |
| `0x18c8` | `wipe_phase` | wipe-out phase 0..5 |
| `0x18cc` | `wipe_code` | copy of `crash_code` |
| `0x18d0` | `pelvis_floor` | lowest pelvis height in phases 4/5 |
| `0x18e8`..`0x1908` | `wipe_clip_0`..`wipe_clip_8` | the crash row's nine clip ids |
| `0x1910` | `pelvis_in_air` | cleared when the pelvis point enters the water |
| `0x1960` | `settle_clock` | orientation settle clock after a crash, 0..`settle_time` |
| `0x1964` | `settle_time` | 0.3 |
| `0x197c` | `tube_balance` | the tube balance; crash at +-1 |

## Required entries

| required | entry | confidence |
| --- | --- | --- |
| position | `body+0x20` `position` (state); `node+0x30` `node_position` (telemetry) | confirmed, confirmed |
| orientation | `body+0x2c` `orientation` (mat3); `node+0x00` `node_orientation` | confirmed, confirmed |
| momentum | `body+0x6c` `momentum` | confirmed |
| mass | `body+0x00` `mass`, `body+0x04` `inv_mass` | confirmed, inferred |
| state id | `player+0x2c` `state` | confirmed |
| previous state | `player+0x30` `base_state`: the state latched when a state arm commits (57 sites copy +0x2c into it, mostly after an animation start; 0x4da539 saves the old state there before forcing 0x4a). Current state or the state before the last transition on 17987/17999 ride records; through 0x1c/0x3d -> 0x32 carves it holds 0x1c/0x3d. Not a one-frame-lagged copy (14900/17999). `player+0x38` `mode_copy` is the latched previous mode (0x4da529) | inferred |
| state timer / frame counter | **not found** in `player` or `body`: no word resets to <= 1.5 h at >50% of the 5522 state changes in `fm_ride` and otherwise rises by h (or by 1 per frame); only the idle timer `0x18e0` comes close. Timers that rise by h but do not reset on state changes: `0xfe0` (unknown), `0x15dc` `sm_clock`, `0x1848` `sm_pass_timer`; `0xdb0` `respawn_clock` falls by h from 0 after a respawn | — |
| airborne | `player+0x454` `airborne` (u8); bytes 0x455..0x457 listed unknown (0x455 changes in wipe-outs, 0x456/0x457 only in demos) | confirmed |
| zone and query block | `zone`, `zone_prev`, `surface_normal`, `water_velocity`, `query_point`, `query2_point`, `surface_point`, `query_cell_a/b`, `query_t`, `query_line`, record words (`query_*`, `query2_*`, `line_query_*`), `query_ok_flags` | zone/zone_prev confirmed; the rest inferred |
| lean / turn accumulators | `lean` `0xd20`, `lean_rate` `0xd1c`, `steer_amount` `0xd18`, `lean_max_deg` `0x448`, `turned` `0xdc4`, `turned_abs` `0xdc0`, `turn_scale` `0x44c`, `lean_step` `0x15c4` | inferred |
| cached steering `0x15c8` | `steer_cached` | inferred (equals stick_x 59%, the previous stick_x 53%) |
| input device key `0x19f0` | `device_key` | confirmed |
| angular velocity | `turn_rate` `player+0xdd8` (deg/s); the body has none (RK4 state is position and momentum only) | inferred |
| the step | `body+0x80` `step` (h), `half_step`, `sixth_step` | confirmed |

## Verify

`fieldscan.py --verify field_map.json <snap> [csv]` checks every confirmed
entry named `node_position`, `momentum` or `node_orientation` (yaw =
`atan2(-m02, -m00)`) against the CSV recorded beside the snapshot, matched by
frame, to 1e-5, and prints `SKIP` for confirmed position-like entries the CSV
does not carry (`position`, the body's). On `fm_ride.snap`: 18000/18000 pass
each, max error 5e-6 / 5e-6 / 5e-7 (the CSV's `%.5f` / `%.6f` rounding).
Also passes on `fm_coast` (7200/7200), `fm_demo2` (6938/6938) and `fm_demo3`
(7318/7318).
