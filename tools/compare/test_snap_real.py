"""Offline tests of snap_real's checks on synthetic records (no game needed).

    python3 -m unittest test_snap_real      # in tools/compare, inside WSL
"""
import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snap_real  # noqa: E402
import snapshot   # noqa: E402

HEADER = {"pe_timestamp": 0x3F40DA1B, "beach": "TEST", "fixed_step": True,
          "regions": [{"name": n, "size": s} for n, s in snap_real.REGIONS], "notes": ""}
DT = 1.0 / 60
VEL = (3.0, 0.0, -1.5)
MASS = 2.0


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def truth(frame):
    """Position and state of the synthetic rider at a frame: steady motion."""
    return tuple(f32(10.0 + v * DT * frame) for v in VEL), 4 + frame % 3


def rec(frame, at=None):
    """The record taken at `frame`; its node/player bytes are those of frame `at`."""
    pos, state = truth(frame if at is None else at)
    player = bytearray(0x2000)
    struct.pack_into("<I", player, 0x2C, state)
    node = bytearray(0x40)
    struct.pack_into("<3f", node, 0x30, *pos)
    body = bytearray(0x100)
    struct.pack_into("<f", body, 0, MASS)
    struct.pack_into("<3f", body, 0x6C, *(v * MASS for v in VEL))
    regions = {"player": bytes(player), "node": bytes(node), "node2": bytes(0x40),
               "body": bytes(body), "wave": bytes(52), "view": bytes(0x80),
               "wave2": bytes(snap_real.WAVE2_SIZE), "timers": bytes(snap_real.TIMERS_SIZE)}
    return snapshot.Record(frame, frame * DT, f32(DT), 0, 0.0, 0.0, 0, regions)


def run(recs, tap):
    return {what.split(" (")[0]: (ok, of) for what, ok, of in snap_real.check(HEADER, recs, tap)}


class CheckTest(unittest.TestCase):
    def setUp(self):
        self.tap = {f: truth(f) for f in range(100, 110)}

    def test_consistent_recording_passes(self):
        res = run([rec(f) for f in range(100, 110)], self.tap)
        for what, (ok, of) in res.items():
            self.assertEqual(ok, of, what)

    def test_region_one_frame_stale_fails_position_and_state(self):
        recs = [rec(f) for f in range(100, 110)]
        recs[5] = rec(105, at=104)
        res = run(recs, self.tap)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (9, 10))
        self.assertEqual(res["player[0x2c] == tap_real's state at the same stop"], (9, 10))

    def test_whole_recording_shifted_by_a_stop_fails_everywhere(self):
        res = run([rec(f, at=f + 1) for f in range(100, 110)], self.tap)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (0, 10))

    def test_other_player_slot_fails(self):
        other = {f: ((0.0, 0.0, 0.0), 99) for f in range(100, 110)}
        res = run([rec(f) for f in range(100, 110)], other)
        self.assertEqual(res["node+0x30 position == tap_real's at the same stop"], (0, 10))
        self.assertEqual(res["player[0x2c] == tap_real's state at the same stop"], (0, 10))

    def test_gap_and_short_region_fail(self):
        recs = [rec(f) for f in range(100, 110) if f != 104]
        r = recs[0]
        recs[0] = r._replace(regions=dict(r.regions, body=bytes(0x80)))
        res = run(recs, self.tap)
        self.assertEqual(res["frames strictly consecutive"], (7, 8))
        self.assertEqual(res["rider records carry every region at its size"], (8, 9))

    def test_motion_residuals_zero_for_steady_motion(self):
        before, after, ratio = snap_real.motion_residuals([rec(f) for f in range(100, 110)])
        self.assertEqual(len(before), 9)
        self.assertLess(max(before + after), 1e-4)
        for x in ratio:
            self.assertAlmostEqual(x, 1.0, places=3)

    def test_motion_residuals_show_a_stale_position(self):
        recs = [rec(f) for f in range(100, 110)]
        recs[5] = rec(105, at=104)
        before, _, _ = snap_real.motion_residuals(recs)
        step = DT * (VEL[0] ** 2 + VEL[2] ** 2) ** 0.5
        self.assertAlmostEqual(max(before), step, places=4)

    def test_motion_skips_flagged_pairs(self):
        recs = [rec(f) for f in range(100, 103)]
        recs[1] = recs[1]._replace(flags=snapshot.WRITTEN)
        self.assertEqual(snap_real.motion_residuals(recs), ([], [], []))


class Wave2Test(unittest.TestCase):
    def test_wave2_region_roundtrip(self):
        """A record carrying wave2 writes and reads back byte for byte."""
        import random
        import tempfile
        rnd = random.Random(7)
        wave2 = bytes(rnd.randrange(256) for _ in range(snap_real.WAVE2_SIZE))
        r = rec(100)
        regions = [r.regions[n] if n != "wave2" else wave2 for n, _ in snap_real.REGIONS]
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "w2.snap")
            w = snapshot.Writer(path, HEADER)
            w.write(r.frame, r.clock, r.dt, 0, 0.0, 0.0, 0, regions)
            w.write(r.frame + 1, r.clock, r.dt, snapshot.NO_RIDER, 0.0, 0.0, 0, None)
            w.close()
            header, recs = snapshot.read(path)
            recs = list(recs)
        self.assertEqual([x["name"] for x in header["regions"]][-2], "wave2")
        self.assertEqual(recs[0].regions["wave2"], wave2)
        for n, _ in snap_real.REGIONS:
            self.assertEqual(recs[0].regions[n], r.regions[n] if n != "wave2" else wave2)
        self.assertEqual(len(recs), 2)

    def test_layout_is_contiguous_and_in_order(self):
        lay = snap_real.wave2_layout()
        self.assertEqual(list(lay)[:3], ["c", "iter_cap", "render_cols"])
        self.assertEqual(list(lay)[-1], "request")
        o = 0
        for name, (off, n) in lay.items():
            self.assertEqual(off, o, name)
            o += n
        self.assertEqual(o, snap_real.WAVE2_SIZE)


class TimersTest(unittest.TestCase):
    def test_timers_region_roundtrip(self):
        """A record carrying timers writes and reads back byte for byte, after
        wave2; a file without the region (written before it) still reads."""
        import random
        import tempfile
        rnd = random.Random(11)
        timers = bytes(rnd.randrange(256) for _ in range(snap_real.TIMERS_SIZE))
        r = rec(100)
        regions = [r.regions[n] if n != "timers" else timers for n, _ in snap_real.REGIONS]
        old = dict(HEADER, regions=[x for x in HEADER["regions"] if x["name"] != "timers"])
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "t.snap")
            w = snapshot.Writer(path, HEADER)
            w.write(r.frame, r.clock, r.dt, 0, 0.0, 0.0, 0, regions)
            w.close()
            header, recs = snapshot.read(path)
            recs = list(recs)
            path = os.path.join(d, "old.snap")
            w = snapshot.Writer(path, old)
            w.write(r.frame, r.clock, r.dt, 0, 0.0, 0.0, 0, regions[:-1])
            w.close()
            _, olds = snapshot.read(path)
            olds = list(olds)
        self.assertEqual([x["name"] for x in header["regions"]][-1], "timers")
        self.assertEqual(recs[0].regions["timers"], timers)
        self.assertEqual(recs[0].regions["wave2"], r.regions["wave2"])
        self.assertNotIn("timers", olds[0].regions)
        self.assertEqual(olds[0].regions["wave2"], r.regions["wave2"])

    def test_layout(self):
        lay = snap_real.timers_layout()
        self.assertEqual(list(lay), ["node_ptr", "track_ptr", "track", "board_ptr",
                                     "board_track_ptr", "board_track"])
        o = 0
        for name, (off, n) in lay.items():
            self.assertEqual(off, o, name)
            o += n
        self.assertEqual(o, snap_real.TIMERS_SIZE)

    def test_read_timers_follows_pointers(self):
        from test_hpin import game
        g, m = game()
        player = bytearray(0x2000)
        struct.pack_into("<I", player, 0x08, 0x500000)        # the rider node
        struct.pack_into("<I", player, 0xE1C, 0)              # no board object
        m.put(0x500000 + 0xDC, struct.pack("<I", 0x510000))   # its track 0
        m.put(0x510000 + 0x48, struct.pack("<3f", 0.5, 1 / 60, 1.25))
        b = snap_real.read_timers(g, bytes(player))
        lay = snap_real.timers_layout()
        at = lambda n: b[lay[n][0]:lay[n][0] + lay[n][1]]
        self.assertEqual(struct.unpack("<2I", b[:8]), (0x500000, 0x510000))
        self.assertEqual(struct.unpack_from("<3f", at("track"), 0x48), (0.5, f32(1 / 60), 1.25))
        self.assertEqual(at("board_ptr") + at("board_track_ptr"), bytes(8))
        self.assertEqual(at("board_track"), bytes(snap_real.TRACK_SIZE))   # null: zeros


class QueryTapTest(unittest.TestCase):
    """The query tap against a fake /proc/<pid>/mem (test_hpin's)."""

    def game(self, site=None):
        from test_hpin import game
        g, m = game()
        m.put(snap_real.TAP_SITE, site or bytes.fromhex(snap_real.TAP_SITE_ORIG))
        return g, m

    def test_tap_and_off(self):
        g, m = self.game()
        tap = snap_real.QueryTap(g).__enter__()
        self.assertEqual(m.get(snap_real.TAP_SITE, 5), snap_real.tap_call())
        cave = snap_real.tap_cave()
        self.assertEqual(m.get(snap_real.TAP_CAVE, len(cave)), cave)
        self.assertLess(snap_real.TAP_CAVE + len(cave), 0x62E000)   # .rdata starts there
        tap.off()
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)
        # the stub stays (never cleared under a thread); the next tap accepts it
        self.assertEqual(m.get(snap_real.TAP_CAVE, len(cave)), cave)
        self.assertEqual(g.on_detach, [])
        m.put(snap_real.TAP_OUT, b"\x07" * 8)      # the old copy
        tap = snap_real.QueryTap(g).__enter__()
        self.assertFalse(tap.leftover)
        self.assertEqual(m.get(snap_real.TAP_OUT, 8), bytes(8))
        self.assertEqual(m.get(snap_real.TAP_SITE, 5), snap_real.tap_call())

    def test_not_held(self):
        g, m = self.game()
        g.held = False
        with self.assertRaises(RuntimeError):
            snap_real.QueryTap(g).__enter__()
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)
        g.held = True
        tap = snap_real.QueryTap(g).__enter__()
        g.held = False                          # the tracer died: game running
        tap.off()
        self.assertEqual(m.get(snap_real.TAP_SITE, 5), snap_real.tap_call())

    def test_record_taps_after_the_first_step(self):
        """record() patches nothing before the game is first held."""
        import tempfile
        g, m = self.game()
        g.held = False
        events = []
        real_write = g.write

        def write(a, d):
            if a == snap_real.TAP_SITE:
                events.append(("tap", g.held))
            return real_write(a, d)
        g.write = write

        def step():
            events.append(("step",))
            if len([e for e in events if e[0] == "step"]) > 1:
                raise snap_real.gamectl.GameGone("end of test")
            g.held = True
            return 1
        g.step = step

        class Proc:
            def __init__(self, pid):
                pass

            def u32(self, a):
                return 0

            def read(self, a, n):
                return m.get(a, n)
        saved = snap_real.tap_real.Proc, snap_real.gamectl.check_build
        snap_real.tap_real.Proc = Proc
        snap_real.gamectl.check_build = lambda p: None
        try:
            with tempfile.TemporaryDirectory() as d:
                with self.assertRaises(snap_real.gamectl.GameGone):
                    snap_real.record(g, os.path.join(d, "t.snap"), 5)
        finally:
            snap_real.tap_real.Proc, snap_real.gamectl.check_build = saved
        self.assertEqual(events[0], ("step",))
        self.assertEqual(events[1], ("tap", True))
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)

    def test_detach_removes_it(self):
        g, m = self.game()
        snap_real.QueryTap(g).__enter__()
        g.detach()
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)

    def test_leftover_and_foreign(self):
        g, m = self.game()
        snap_real.QueryTap(g).__enter__()
        g.on_detach.clear()                   # a killed run: the tap stays in
        tap = snap_real.QueryTap(g).__enter__()
        self.assertTrue(tap.leftover)
        self.assertEqual(snap_real.untap_query(g), 1)
        self.assertEqual(m.get(snap_real.TAP_SITE, 5).hex(), snap_real.TAP_SITE_ORIG)
        g, m = self.game(site=bytes([0x90] * 5))
        with self.assertRaises(RuntimeError):
            snap_real.QueryTap(g).__enter__()
        g, m = self.game()
        m.put(snap_real.TAP_CAVE + 8, bytes([1]))
        with self.assertRaises(RuntimeError):
            snap_real.QueryTap(g).__enter__()

    def test_read_wave2_follows_pointers(self):
        g, m = self.game()
        m.put(0x6840F4, struct.pack("<I", 0x930DB0 + 0x2808))
        m.put(0x930DB0 + 0x2808, b"slot1")
        m.put(snap_real.RW_WAVE, struct.pack("<I", 2))
        m.put(snap_real.WAVE_INDEX + 4 + 40, struct.pack("<I", 3))
        m.put(snap_real.WAVEDATA + 3 * 0x248, b"wd3")
        m.put(snap_real.MODE_PTRS + 4, struct.pack("<I", 0x90D5F0))
        m.put(0x90D5F0, b"mode1")
        m.put(0x6841E0, bytes([1]))
        b = snap_real.read_wave2(g)
        lay = snap_real.wave2_layout()
        at = lambda n, k: b[lay[n][0]:lay[n][0] + k]
        self.assertEqual(at("slot", 5), b"slot1")
        self.assertEqual(at("wavedata", 3), b"wd3")
        self.assertEqual(at("mode_1", 5), b"mode1")
        self.assertEqual(at("mode_0", 4), bytes(4))           # null pointer: zeros
        self.assertEqual(at("mode_enables", 8)[4], 1)


class DetachTest(unittest.TestCase):
    def test_detach_of_a_dead_game_does_not_raise(self):
        for exc in (IndexError("index out of range"), OSError("short read"),
                    snap_real.gamectl.GameGone("gone")):
            class Dead:
                def detach(self, exc=exc):
                    raise exc
            snap_real.safe_detach(Dead())


class SelftestPath(unittest.TestCase):
    def test_fresh_name_each_time_never_the_read_only_old_one(self):
        import datetime
        t1 = datetime.datetime(2026, 12, 6, 1, 2, 3)
        a = snap_real.selftest_path(now=t1)
        b = snap_real.selftest_path(now=t1 + datetime.timedelta(seconds=1))
        self.assertNotEqual(a, b)
        self.assertEqual(os.path.basename(a), "selftest-20261206-010203.snap")
        self.assertNotEqual(os.path.basename(a), "selftest.snap")
        self.assertEqual(os.path.dirname(a), snap_real.SNAP_DIR)


if __name__ == "__main__":
    unittest.main()
