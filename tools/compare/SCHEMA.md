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
| `stick_x,stick_y` | steering input after the engine's own dead-zone, -1..1 |
| `buttons` | bitmask of held action inputs, hex; bit meanings listed in the file's header comment |

Lines starting with `#` are comments. The first comment line names the source
(`# source: real` or `# source: rebuild`), the beach, and the frame rate.

A field a side cannot supply is left empty, never guessed.
