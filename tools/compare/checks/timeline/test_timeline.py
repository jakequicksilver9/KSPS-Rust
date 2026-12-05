"""Unit tests for timeline_model.py on synthetic cases (no game data).

    python3 -m unittest discover -s tools/compare/checks/timeline -p 'test_*.py'
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import timeline_model as tm   # noqa: E402
from timeline_model import f  # noqa: E402

DURS = [[3.0, 10.0, 2.5, 0.0, 0.0, 10.0], [3.0, 12.0, 2.5, 0.0, 0.0, 12.0],
        [3.0, 10.0, 2.5, 0.0, 0.0, 10.0], [3.0, 10.0, 2.5, 0.0, 0.0, 12.0],
        [2.0, 8.0, 1.0, 8.0, 1.0, 10.0], [2.0, 8.0, 1.0, 8.0, 1.0, 12.0]]


def wave(times, rolls, life=1000.0):
    w = tm.Wave()
    w.D = [list(d) for d in DURS]
    w.times = [times, times, times]
    w.lives = [life] * 3
    w.roll = lambda wv, j: rolls[j]
    tm.set_speeds(w, 2.0, 3.0, 0.5, 2.9, 5.0, 7.0, -40.0, 80.0, -10.0, 50.0)
    tm.wave_start(w)
    return w


class Tick(unittest.TestCase):
    def test_wave_start(self):
        w = wave([40.0, 70.0], [0, 4])
        self.assertEqual((w.clock, w.wphase, w.wk, w.stage, w.sk, w.mode, w.cursor), (0.0, 0, 0.0, 0, 0.0, 0, 0))
        self.assertEqual(w.pd, [5.0, 990.0, 5.0])
        self.assertEqual(w.S[0], [0.0, 40.0, 50.0, 52.5, 52.5, 52.5])

    def test_short_life_halves(self):
        w = wave([40.0], [0], life=12.0)    # floored at 15
        self.assertEqual(w.life, 15.0)
        self.assertEqual(w.pd, [5.0, 5.0, 5.0])
        w = tm.Wave(); w.life = 8.0; w.clock = 0.0
        tm.life_phases(w)
        self.assertEqual(w.pd, [4.0, 0.0, 4.0])

    def test_phase1_speed(self):
        w = wave([40.0], [0])
        w.wphase = 1; w.wk = 0.5
        tm.speeds(w, f(1 / 60))
        self.assertEqual(w.vel, f(-w.bc0))     # flip negates
        self.assertEqual(w.rate, f(w.vel / w.sx))
        self.assertEqual(w.c, f(w.bb8 / w.sz))

    def test_phase0_ramp(self):
        w = wave([40.0], [0])
        tm.tick(w, f(1 / 60))
        p = f(f(1 / 60) / 5.0)
        self.assertEqual(w.wk, p)
        self.assertEqual(w.sk, f(f(1 / 60) / 40.0))

    def test_stage_walk(self):
        w = wave([4.0], [4])    # Tongue at 4 s: stages 2, 8, 1, 8, 1, 10 after the build
        w.wphase = 1; w.pd = [5.0, 990.0, 5.0]; w.ps = [-5.0, 0.0, 990.0]
        seen = []
        dt = f(0.25)
        for _ in range(200):
            tm.tick(w, dt)
            if not seen or seen[-1] != w.stage:
                seen.append(w.stage)
        self.assertEqual(seen[:6], [0, 1, 2, 3, 4, 5])

    def test_none_rolls_reach_padding(self):
        # Every keyframe rolled none: the cursor walks into the zero slots
        # (Rush at time 0); time 0 - clock 0 = 0 installs a 1 s stage 0.
        w = wave([40.0, 70.0], [6, 6])
        self.assertEqual((w.cursor, w.mode), (2, 0))
        self.assertEqual(w.D[0][0], 1.0)
        # At the end of that second (still building), the next zero slot
        # installs time 0 - clock: a negative duration, so k runs negative.
        dt = f(1 / 60)
        while w.cursor == 2:
            tm.tick(w, dt)
        self.assertEqual(w.cursor, 3)
        self.assertLess(w.D[0][0], 0.0)
        tm.tick(w, dt)
        self.assertLess(w.sk, 0.0)
        for _ in range(1000):
            tm.tick(w, dt)
        self.assertEqual((w.cursor, w.stage), (3, 0))
        self.assertLess(w.sk, 0.0)

    def test_no_keyframes(self):
        w = wave([], [])
        self.assertEqual((w.cursor, w.mode, w.D[0][0]), (0, 0, 1.0))


class Columns(unittest.TestCase):
    def uniform(self, n):
        x = [float(i) for i in range(n)]
        return tm.Dist(x, [1.0] * (n - 1), [1.0] * (n - 1))

    def test_sample_uniform(self):
        out = tm.sample(self.uniform(11), 10)
        self.assertEqual(out, [float(i) for i in range(11)])

    def test_sample_weighted(self):
        d = tm.Dist([0.0, 1.0, 2.0], [1.0, 1.0], [3.0, 1.0])
        out = tm.sample(d, 4)
        self.assertEqual(out[0], 0.0); self.assertEqual(out[-1], 2.0)
        self.assertAlmostEqual(out[1], 1 / 3, places=6)
        self.assertAlmostEqual(out[3], 1.0, places=6)

    def test_clip_inside(self):
        d = self.uniform(5); tm.clip(d, 0.5, 2.5)
        self.assertEqual(d.x, [0.5, 1.0, 2.0, 2.5])
        self.assertEqual(d.v, [0.5, 1.0, 0.5])

    def test_clip_alias(self):
        d = tm.Dist([-3.0, -2.0], [5.0], [1.0]); tm.clip(d, 0.0, 9.0)
        self.assertEqual(d.x, [0.0])           # w[0] read as x[n]
        d = tm.Dist([-3.0, -2.0], [-1.0], [1.0]); tm.clip(d, 0.0, 9.0)
        self.assertEqual(d.x, [])

    def test_merge(self):
        a = self.uniform(3)
        b = tm.Dist([0.0, 0.5, 2.0], [0.5, 1.5], [1.0, 3.0])
        m = tm.merge(a, b, 0, 0.0)
        self.assertEqual(m.x, [0.0, 0.5, 1.0, 2.0])
        self.assertEqual(m.v, [0.5, 0.5, 1.0])
        m = tm.merge(a, b, 0, 1.0)
        self.assertEqual(m.v, [1.0, 1.0, 2.0])
        m = tm.merge(a, b, 2, 0.0)
        self.assertEqual(m.v, [0.5, 1.5, 3.0])

    def test_render_steady(self):
        base = self.uniform(11)
        out = tm.render_cols(base, 1, 0.5, 0, 0.0, base, None, 0.0, 10.0, 0, 10)
        self.assertEqual(out, [float(i) for i in range(11)])
        flipped = tm.render_cols(base, 1, 0.5, 0, 0.0, base, None, 0.0, 10.0, 1, 10)
        self.assertEqual(flipped, out)


if __name__ == "__main__":
    unittest.main()
