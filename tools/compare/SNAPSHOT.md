# Snapshot file format

One file records a run of the real game, one record per game frame: the inputs
plus raw memory regions of the rider. Written by `snapshot.py`, read by
`snapshot.py` and by `crates/ksp-formats/src/snapshot.rs`. Little-endian.

## Layout

- bytes 0-7: magic `KSPSNAP1`
- u32: header length *H*; then *H* bytes of UTF-8 JSON:
  `{"pe_timestamp": int, "beach": str, "fixed_step": bool, "regions": [{"name": str, "size": int}, ...], "notes": str}`
- then records until end of file: `u32 frame, f32 clock, f32 dt, u32 flags,
  f32 stick_x, f32 stick_y, u32 buttons`, followed by each region's bytes in
  header order.

Flags: bit 0 `NO_RIDER` (the record carries no region bytes), bit 1 `DEMO` (a
replay is playing), bit 2 `PAUSED`, bit 3 `WRITTEN` (the recorder wrote to game
memory since the previous record).

A trailing partial record is ignored by readers. The reader also rejects a
file whose `pe_timestamp` is not that of the build the regions were located in
(`0x3f40da1b`).

## Regions

| name | base | size | evidence |
|------|------|------|----------|
