# Telemetry contract

Both sides of the comparison — the real `ksps.exe` and the Rust viewer — write
the same CSV, so one tool can diff them. One row per simulation frame.

```
t,frame,x,y,z,vx,vy,vz,state,zone,airborne,stick_x,stick_y,buttons
```

| column | meaning |
| --- | --- |
| `t` | seconds since the recording started |
| `frame` | simulation frame counter, monotonic |
| `x,y,z` | rider position in the wave grid's own frame, game units — the same frame the `.RPL` demo replays record |
| `vx,vy,vz` | rider velocity, game units per second; empty if the side cannot supply it (the diff tool then differentiates position) |
| `state` | the engine's rider state id, hex without prefix (`4a`, `12`, `57`) |
| `zone` | wave zone under the rider, hex without prefix; empty if unknown |
| `airborne` | `1` clear of the water, `0` on it |
| `stick_x,stick_y` | steering input after the engine's own dead-zone, -1..1. `stick_x` is -1 for left on both sides. **`stick_y`'s sign differs**: the real tap writes the engine's control 3, -1 for up (paddle, gain speed); the rebuild writes its thrust, +1 for up. Each file's header says which (`-1 for up`); `diff.py` and `KSPS_INPUT_REPLAY` read it from there |
| `buttons` | bitmask of held action inputs, hex; bit meanings listed in the file's header comment |

Lines starting with `#` are comments. The first comment line names the source
(`# source: real` or `# source: rebuild`), the beach, and the frame rate.

A field a side cannot supply is left empty, never guessed.

## Optional trailing columns

Columns after the fourteen above are optional, found by name, and ignored by
readers that do not know them. The ones both sides agree on:

| column | meaning |
| --- | --- |
| `yaw` | heading of the board's nose projected onto the x–z plane, radians, `atan2(nose_z, nose_x)`: 0 along +x, +π/2 along +z |
| `dt` | the simulation step that produced this row, seconds, when it is not a fixed 1/60 |

The rebuild's own `wave_clock`, `wave_phase` and `m_*` columns are described
in `TELEMETRY.md`; only the rebuild writes those.
