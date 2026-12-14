#!/usr/bin/env python
"""Write the drift guard's three scripted inputs into tools/drift/inputs/.

Each is 45 s at 60 Hz, 2700 rows, in SCHEMA.md's input columns
(stick_x, stick_y, buttons) in the engine's own form: stick_y -1 is up
(paddle), buttons is hex, bit i = REAL_BUTTONS[i] in crates/ksps-game/src/input.rs.
The scripts are synthetic, made up here from fixed rules, so they are ours.

    py tools/drift/gen_inputs.py
"""
import pathlib

TICKS = 2700
HZ = 60
JUMP = 1  # bit 1 is Jump (REAL_BUTTONS[1])
FACE_BUTTONS = list(range(8))  # REAL_BUTTONS order


def sec(s):
    return int(round(s * HZ))


def carve():
    """Paddle in for 8 s, then alternate turns every 2 s with a short
    pause of the stick between them."""
    rows = []
    for i in range(TICKS):
        t = i / HZ
        if t < 8:
            rows.append((0.0, -1.0, 0))
            continue
        k = int((t - 8) // 2)
        phase = (t - 8) % 2
        x = (1.0 if k % 2 == 0 else -1.0) if phase < 1.6 else 0.0
        rows.append((x, -0.5, 0))
    return rows


def tricks():
    """Paddle in for 8 s, carve, then every button in REAL_BUTTONS order:
    held 0.5 s on the face, then a jump, and held 0.5 s again in the air."""
    rows = []
    for i in range(TICKS):
        t = i / HZ
        if t < 8:
            rows.append((0.0, -1.0, 0))
            continue
        # one 4 s slot per button, 8 slots from 8 s to 40 s
        slot = int((t - 8) // 4)
        phase = (t - 8) % 4
        if slot >= len(FACE_BUTTONS):
            rows.append((0.0, -0.5, 0))
            continue
        b = 1 << FACE_BUTTONS[slot]
        x = 1.0 if slot % 2 == 0 else -1.0
        if phase < 1.0:
            rows.append((x, -0.5, 0))
        elif phase < 1.5:
            rows.append((x, -0.5, b))  # on the face
        elif phase < 2.0:
            rows.append((0.0, -0.5, 0))
        elif phase < 2.2:
            rows.append((0.0, -0.5, 1 << JUMP))  # leave the water
        elif phase < 2.7:
            rows.append((0.0, 0.0, b))  # in the air
        else:
            rows.append((0.0, 0.0, 0))
    return rows


def wipeout():
    """Paddle in for 6 s, then the stick held hard to one side with the
    thrust off, into the lip, for the rest of the run."""
    rows = []
    for i in range(TICKS):
        t = i / HZ
        if t < 6:
            rows.append((0.0, -1.0, 0))
        else:
            rows.append((1.0, 0.0, 0))
    return rows


def keys_carve():
    """Key events for the key-level replay: W held to paddle in for 8 s, then
    W held with D and A taken in turn every 2 s (down at 0, up at 1.6 s), and
    Floater (Up arrow) tapped for half a second at 30 s. Returns
    (tick, KeyCode name, down|up) rows."""
    ev = [(0, "KeyW", "down")]
    for k in range(int((TICKS / HZ - 8) // 2)):
        key = "KeyD" if k % 2 == 0 else "KeyA"
        ev.append((sec(8 + 2 * k), key, "down"))
        ev.append((sec(8 + 2 * k + 1.6), key, "up"))
    ev.append((sec(30), "ArrowUp", "down"))
    ev.append((sec(30.5), "ArrowUp", "up"))
    return sorted(ev, key=lambda e: e[0])


def write_keys(path, events):
    with open(path, "w", newline="\n") as f:
        f.write("tick,key,dir\n")
        for t, k, d in events:
            f.write(f"{t},{k},{d}\n")


def write(path, rows):
    with open(path, "w", newline="\n") as f:
        f.write("stick_x,stick_y,buttons\n")
        for x, y, b in rows:
            f.write(f"{x:g},{y:g},{b:x}\n")


def main():
    out = pathlib.Path(__file__).resolve().parent / "inputs"
    out.mkdir(exist_ok=True)
    for name, fn in (("carve", carve), ("tricks", tricks), ("wipeout", wipeout)):
        rows = fn()
        assert len(rows) == TICKS
        write(out / f"{name}.csv", rows)
        print(f"{name}.csv: {len(rows)} rows")
    ev = keys_carve()
    write_keys(out / "keys_carve.csv", ev)
    print(f"keys_carve.csv: {len(ev)} events")


if __name__ == "__main__":
    main()
