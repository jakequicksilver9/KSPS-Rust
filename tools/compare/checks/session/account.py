"""SESSION_START.md as data: the first rider frame of a free-surf session.

Every player (0x1a54 bytes) and body (0xc0) field the engine reads, with
its value at the session start and where the value comes from. Read by
check_session.py; Task 3's `Session::new` builds the same frame.

Two branches share the routine (FUN_004b0110 + FUN_004cbf80, LIMITS.md 4.1,
TAKEOFF.md 3.5):
- fresh: FUN_00514420 starts the session (state 5, lying still);
- respawn: the wiped board update respawns the rider (state 4).
`fresh` and `respawn` give the value in each; `None` means "same as fresh";
a callable takes the last 0x54 record's player bytes.

kind:
  EXACT     bit-exact in both branches (floats too).
  POS       the respawn point from the wave's shipped tables (x, z).
  AXIS      M+0xa94 / M+0xaa0 from markers 0x17 and 0x1d (FUN_004ae080).
  STEP      the value FUN_004b0110/FUN_004cbf80 write; the h = 0 update and,
            in a respawn record, the frame's own board update move it.
            Compared within `tol` in the fresh branch, reported otherwise.
  LEFTOVER  the fresh value is the account's; a respawn record holds what
            the previous ride left (not compared as an error).

label: BINARY (read in kspsOLD.exe), SHIPPED (shipped data files), FITTED
(no source found: the value the recordings show), MEASURED (seen in the
recordings, the writer read in the binary but the value computed at run
time by the step).
"""
from collections import namedtuple

Field = namedtuple("Field", "region off width kind fresh respawn tol label source")


def F(region, off, width, kind, fresh, respawn=None, tol=0.0, label="BINARY", source=""):
    return Field(region, off, width, kind, fresh, respawn, tol, label, source)


B, P = "body", "player"
RESPAWN = "FUN_004b0110 (respawn)"
CBF80 = "FUN_004cbf80"
MINIT = "M init FUN_004adb50 (M = P+0x36c)"
CTOR = "constructor FUN_004c91b0"
H0 = "h = 0 player update in FUN_004cbf80 (0x4cc12b)"
SURFER = ("FUN_004cba60, surfer table cursor 0x66a4c4 + 0x28c*i (names at cursor-0x20 and cursor), "
          "surfer i = 3 (MEASURED: P+0x1598 = 3 in every recording)")

FIELDS = [
    # ---- body
    F(B, 0x00, "f32", "EXACT", 1.0, source=MINIT + ": body+0 := 1"),
    F(B, 0x20, "f32", "POS", None, label="SHIPPED", source=RESPAWN + ": marker 0x33, WAVEDATA +0x10/+0x14, grid box, BEACHDATA col 7"),
    F(B, 0x24, "f32", "STEP", 0.0, tol=1e-4, label="MEASURED",
      source=RESPAWN + " keeps marker 0x33's y; the board update solves the surface"),
    F(B, 0x28, "f32", "POS", None, label="SHIPPED", source=RESPAWN + ": as x"),
    # Orientation rows 1 and 2 (row 0 is not read): R = Ry(pi) times the
    # matrix at 0x6e6668 (the identity, read live; TAKEOFF.md 3.5).
    F(B, 0x3c, "f32", "STEP", 0.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    F(B, 0x40, "f32", "STEP", 1.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    F(B, 0x44, "f32", "STEP", 0.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    F(B, 0x4c, "f32", "STEP", 0.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    F(B, 0x50, "f32", "STEP", 0.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    F(B, 0x54, "f32", "STEP", -1.0, tol=1e-5, source=RESPAWN + ": R := Ry(pi)"),
    # Momentum: 0 at a session start; a respawn record already holds one
    # mode-4 force step (TAKEOFF.md 3.5).
    F(B, 0x6c, "f32", "STEP", 0.0, source=RESPAWN + ": momentum := 0"),
    F(B, 0x70, "f32", "STEP", 0.0, source=RESPAWN + ": momentum := 0"),
    F(B, 0x74, "f32", "STEP", 0.0, source=RESPAWN + ": momentum := 0"),
    # ---- player: the state words
    F(P, 0x2c, "u32", "EXACT", 5, 4, source="FUN_004cbf10: state := wiped(0xd74) ? 4 : 5 (ctor, then respawn)"),
    F(P, 0x30, "u32", "EXACT", 5, 4, source="FUN_004cbf10 := 0, then the state entry of the " + H0),
    F(P, 0x34, "u32", "EXACT", 4, source="FUN_004cbf10: mode := 4"),
    F(P, 0x38, "u32", "EXACT", 4, source="FUN_004cbf10 := 0, then the prone handler's 0x38 := mode (" + H0 + ")"),
    # ---- the surfer
    F(P, 0x54, "u32", "EXACT", 0x16a, source=SURFER + ": clip base [cursor-0x18c] + 0"),
    F(P, 0x58, "u32", "EXACT", 0x16b, source=SURFER + ": base + 1"),
    F(P, 0x5c, "u32", "EXACT", 0x16c, source=SURFER + ": base + 2"),
    F(P, 0x60, "u32", "EXACT", 0x16d, source=SURFER + ": base + 3"),
    F(P, 0x64, "u32", "EXACT", 0x16e, source=SURFER + ": base + 4"),
    F(P, 0x68, "u32", "EXACT", 0x16f, source=SURFER + ": base + 5"),
    F(P, 0x1dc, "u8", "EXACT", 0, label="FITTED",
      source=SURFER + ": stance := [cursor+0x94] != 0; that column holds 0 in the static .data and is filled at run time (inference)"),
    F(P, 0x19f8, "f32", "EXACT", 0.93, label="FITTED", source="FUN_004cb740 (called from FUN_004cba60 at 0x4cbc7a): "
      "0.85 + 0.15*(a+b)/30 from the surfer's run-time stats (0x66a568.., 0 in the file) and a board row of 0x6a7460 "
      "picked by the profile; not derived, the recorded value"),
    # ---- M (P+0x36c) presets
    F(P, 0x370, "f32", "EXACT", 17.0, source=MINIT + ": M+4 := 17"),
    # The whole preset table M+0x34..=0xe4 (0x4adbc1..0x4add08), but for
    # M+0xa4/0xa8 (no writer) and M+0xdc/0xe0 (the live lean_max/turn_scale,
    # which the h = 0 update's prone lean set overwrites).
    *[F(P, 0x36c + m, "f32", "EXACT", v, source=MINIT + ": M+%#x" % m + note)
      for m, v, note in [
          (0x34, 45.0, ""), (0x38, 4.0, ""), (0x3c, 52.0, ""), (0x40, 6.0, ""),
          (0x44, 50.0, " (0x26 lean_max)"), (0x48, 9.5, " (0x26 turn_scale)"),
          (0x4c, 60.0, ""), (0x50, 6.5, ""), (0x54, 3.0, ""), (0x58, 12.0, ""),
          (0x5c, 3.0, " (0x31)"), (0x60, 12.0, " (0x31)"), (0x64, 3.0, ""), (0x68, 8.0, ""),
          (0x6c, 0.0, ""), (0x70, 9.5, ""), (0x74, 65.0, ""), (0x78, 12.0, ""),
          (0x7c, 0.0, ""), (0x80, 13.0, ""), (0x84, 0.0, ""), (0x88, 9.5, ""),
          (0x8c, 0.0, ""), (0x90, 11.0, ""), (0x94, 0.0, ""), (0x98, 11.0, ""),
          (0x9c, 0.0, ""), (0xa0, 9.5, ""),
          (0xac, 59.0, " (0x27 lean_max)"), (0xb0, 7.5, " (0x27 turn_scale)"),
          (0xb4, 8.0, " (lean set 0x10, 0x47)"), (0xb8, 2.5, " (lean set 0x10, 0x47)"),
          (0xbc, 8.0, ""), (0xc0, 3.0, ""), (0xc4, 16.5, ""), (0xc8, 15.0, ""),
          (0xcc, 33.0, ""), (0xd0, 16.0, ""),
          (0xd4, 20.0, " (prone lean_max)"), (0xd8, 5.0, " (prone turn_scale)"),
          (0xe4, 20.0, ""),
      ]],
    F(P, 0x458, "u32", "EXACT", 0xffffffff, source="M ctor FUN_004ad940 (M+0xec := -1); " + RESPAWN),
    F(P, 0x464, "f32", "EXACT", 0.0, source=MINIT + ": M+0xf8..0x100 := (0,0,1)"),
    F(P, 0x468, "f32", "EXACT", 0.0, source=MINIT),
    F(P, 0x46c, "f32", "EXACT", 1.0, source=MINIT),
    # ---- the respawn's resets (LIMITS.md 4.1)
    F(P, 0x454, "u8", "EXACT", 0, source=RESPAWN + ": airborne := 0"),
    F(P, 0x455, "u8", "EXACT", 0, source=RESPAWN + ": airborne_prev := 0"),
    F(P, 0x470, "u8", "EXACT", 0, source=RESPAWN + ": tube_refused := 0"),
    F(P, 0x474, "u8", "EXACT", 0, source=RESPAWN + " := 0; the h = 0 board update copies the break state (0 at the start)"),
    F(P, 0xd18, "f32", "EXACT", 0.0, source=RESPAWN + ": steer_amount := 0"),
    F(P, 0xd20, "f32", "EXACT", 0.0, source=RESPAWN + ": lean := 0"),
    F(P, 0xd74, "u8", "EXACT", 0, source=RESPAWN + ": wiped := 0"),
    F(P, 0xda4, "f32", "EXACT", 0.0, source=RESPAWN + ": backward_timer := 0"),
    F(P, 0xda8, "f32", "EXACT", 0.0, source=RESPAWN + ": wipe_timer := 0"),
    F(P, 0xdb0, "f32", "EXACT", 0.0, source=RESPAWN + ": respawn_clock := 0"),
    F(P, 0xddc, "f32", "EXACT", 1.0, source=RESPAWN + ": lean_integral := 1"),
    F(P, 0x1a04, "u8", "EXACT", 0, source=RESPAWN + " and " + CBF80 + ": zone_exit := 0"),
    # ---- FUN_004cbf80 and the constructor
    F(P, 0x182c, "f32", "EXACT", 0.0, source=CBF80 + ": 0x182c..0x1840 := up, up"),
    F(P, 0x1830, "f32", "STEP", 1.0, tol=1e-5, source=CBF80 + ": := up.y; the h = 0 update's surface normal"),
    F(P, 0x1834, "f32", "STEP", 0.0, tol=1e-5, source=CBF80 + ": := up.z; the h = 0 update's surface normal"),
    F(P, 0x1910, "u8", "EXACT", 1, source=CBF80 + ": bytes 0x1910..0x1912 := 1"),
    F(P, 0x1824, "u8", "EXACT", 0, source=CTOR + " (0x4ca1d6)"),
    F(P, 0x190c, "u32", "EXACT", 0, source=CTOR + ": 0, 1 only with the stance byte set"),
    F(P, 0x18e0, "f32", "LEFTOVER", 0.0, source=CTOR + " (0x4c9475) := 0; not reset by the respawn"),
    F(P, 0x19cc, "u32", "LEFTOVER", 0, source=CTOR + " (0x4ca228) := 0; the stand clip cycles, not reset by the respawn"),
    # ---- the h = 0 update (the state entry, the prone handler, the query)
    F(P, 0x210, "u16", "EXACT", 0xff, 0x144,
      source=CBF80 + " writes the label 0x144 (0x4cc0a4) before its h = 0 update (0x4cc12b); fresh: that update's "
      "state-5 entry sets clip 0xff; respawn: the last " + CBF80 + " call's update finds 0x30 = 4 and leaves 0x144"),
    F(P, 0x15b0, "u8", "EXACT", 0, source="the state-4/5 entry: 0x15b0 := 0 (" + H0 + ")"),
    F(P, 0x18e4, "u8", "EXACT", 1, lambda prev: 1 - (prev[0x1001] != 0),
      source="the prone handler FUN_004cdd00: its mode change (0x38 = 0 != 4) sets it in the h = 0 update, and clears it "
      "when byte 0x1001 is set: fresh 1; respawn 1 - (0x1001 of the last 0x54 record)"),
    F(P, 0xcf8, "u8", "STEP", 1, label="MEASURED", source=RESPAWN + " := 0, then the h = 0 board update's query succeeds"),
    F(P, 0xcf9, "u8", "STEP", 1, label="MEASURED", source=RESPAWN + " := 0, then the h = 0 board update's query succeeds"),
    F(P, 0xdb4, "u32", "STEP", 0xe, label="MEASURED", source=RESPAWN + ": zone := 4, then the h = 0 board update's query (0xe)"),
    F(P, 0x48c, "f32", "STEP", None, label="MEASURED", source="query2_t: the h = 0 board update's query (computed by the port)"),
    F(P, 0x6a8, "f32", "STEP", None, label="MEASURED", source="query_t: the h = 0 board update's query (computed by the port)"),
    F(P, 0x6b8, "u32", "STEP", 4, label="MEASURED", source="render column of the h = 0 query"),
    F(P, 0x6bc, "u32", "STEP", 1, label="MEASURED", source="render row of the h = 0 query"),
    # ---- per beach
    F(P, 0xe00, "f32", "AXIS", None, label="SHIPPED", source="FUN_004ae080 (wave start): M+0xa94 := unit(m1d - m17, minus its up part), x"),
    F(P, 0xe14, "f32", "AXIS", None, label="SHIPPED", source="FUN_004ae080: M+0xaa0 := +-(M+0xa94 x up), z; sign from the beach row 0x6e9910"),
    # ---- no writer before the first read: uninitialised heap in the game
    F(P, 0x16c, "u8", "LEFTOVER", 0, label="FITTED", source="takeoff_late: written at the take-off before the stand-up reads it"),
    F(P, 0x180, "u8", "LEFTOVER", 0, label="FITTED", source="written by the take-off prologue (:= 1) and the mode change"),
    F(P, 0x181, "u8", "LEFTOVER", 1, label="FITTED", source="written by the take-off prologue (:= 1) and the mode change"),
    F(P, 0x218, "u8", "LEFTOVER", 0, label="FITTED", source="written 0 by the take-off prologue"),
    F(P, 0x45c, "u8", "LEFTOVER", 0, label="FITTED", source="M+0xf0: no writer found in the constructors"),
    F(P, 0x460, "u8", "LEFTOVER", 0, label="FITTED", source="written by the take-off prologue"),
    F(P, 0x1001, "u8", "LEFTOVER", 0, label="FITTED", source="no writer found in the constructors"),
    F(P, 0x15b8, "u32", "LEFTOVER", 1, label="FITTED", source="input_class: the ride's class update"),
    F(P, 0x15d4, "u32", "LEFTOVER", 9, label="FITTED", source="class_zone: the ride's class update"),
    F(P, 0x15d8, "u8", "LEFTOVER", 0, label="FITTED", source="written 0 by the take-off prologue"),
    F(P, 0x1810, "u8", "LEFTOVER", 1, label="FITTED", source="pelvis_warm: set by the wipe-out's pelvis query"),
    F(P, 0xdd8, "f32", "LEFTOVER", 0.0, label="MEASURED", source="turn_rate: 0 at the session start (nullrider); the last turn otherwise"),
]
