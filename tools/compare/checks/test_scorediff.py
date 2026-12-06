"""scorediff.py: the landing gate's exit code.

    python tools/compare/checks/test_scorediff.py
"""
import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "scorediff.py")

HEAD = """# Rider step scoreboard

## All files

| state | frames | next-state % | pos p50 | pos p95 | speed p95 | yaw p95 | verdict |
|---|---|---|---|---|---|---|---|
"""
TAIL = """
pairs scored: 1, pairs skipped: 0, states passing: 1 of 3 judged

## SEBASTIAN

| state | frames | next-state % | pos p50 | pos p95 | speed p95 | yaw p95 | verdict |
|---|---|---|---|---|---|---|---|
| 0x4a | 10 | 0.0 | 9.0000 | 9.0000 | 9.0000 | 9.0000 | too few to judge |
"""
BASE = {
    "0x4a": "| 0x4a | 38563 | 99.9 | 0.0000 | 0.0000 | 0.0000 | 0.0000 | pass |",
    "0x29": "| 0x29 | 1191 | 93.8 | 0.1496 | 0.2353 | 0.0676 | 0.1245 | fail |",
    "0x2a": "| 0x2a | 1251 | 94.2 | 0.1318 | 0.2304 | 0.0698 | 0.1310 | fail |",
}


def board(rows):
    return HEAD + "\n".join(rows.values()) + "\n" + TAIL


class ScoreDiff(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.base = self.write("base.md", BASE)

    def write(self, name, rows):
        p = os.path.join(self.dir, name)
        with open(p, "w", encoding="utf-8") as f:
            f.write(board(rows))
        return p

    def run_diff(self, rows, family="0x29,0x2a"):
        new = self.write("new.md", rows)
        r = subprocess.run([sys.executable, SCRIPT, self.base, new, "--family", family],
                           capture_output=True, text=True)
        return r.returncode, r.stdout

    def test_unchanged_passes(self):
        code, out = self.run_diff(dict(BASE))
        self.assertEqual(code, 0, out)
        self.assertIn("family 0x29:", out)
        self.assertIn("family 0x2a:", out)
        self.assertIn("below finish line 1", out)
        self.assertTrue(out.strip().splitlines()[-1].startswith("scorediff: OK"), out)

    def test_worse_other_row_fails(self):
        rows = dict(BASE)
        rows["0x4a"] = "| 0x4a | 38563 | 99.9 | 0.0000 | 0.0010 | 0.0000 | 0.0000 | pass |"
        code, out = self.run_diff(rows)
        self.assertEqual(code, 1, out)
        self.assertIn("REGRESSION 0x4a: pos p95", out)

    def test_other_row_next_state_slack(self):
        rows = dict(BASE)
        rows["0x4a"] = "| 0x4a | 38563 | 99.8 | 0.0000 | 0.0000 | 0.0000 | 0.0000 | pass |"
        self.assertEqual(self.run_diff(rows)[0], 0)
        rows["0x4a"] = "| 0x4a | 38563 | 99.7 | 0.0000 | 0.0000 | 0.0000 | 0.0000 | pass |"
        self.assertEqual(self.run_diff(rows)[0], 1)

    def test_family_row_better_passes(self):
        rows = dict(BASE)
        rows["0x29"] = "| 0x29 | 1191 | 99.5 | 0.0000 | 0.0100 | 0.0100 | 0.0000 | pass |"
        code, out = self.run_diff(rows)
        self.assertEqual(code, 0, out)
        self.assertIn("family 0x29: 1191 frames, next 99.5", out)
        self.assertIn("meets finish line 1", out)

    def test_family_row_next_state_lower_fails(self):
        rows = dict(BASE)
        rows["0x29"] = "| 0x29 | 1191 | 93.7 | 0.0000 | 0.0100 | 0.0100 | 0.0000 | fail |"
        code, out = self.run_diff(rows)
        self.assertEqual(code, 1, out)
        self.assertIn("REGRESSION 0x29 (family)", out)

    def test_other_row_gone_fails(self):
        rows = dict(BASE)
        del rows["0x4a"]
        self.assertEqual(self.run_diff(rows)[0], 1)

    def test_family_errors_may_rise(self):
        rows = dict(BASE)
        rows["0x2a"] = "| 0x2a | 1251 | 94.2 | 0.1318 | 0.9000 | 0.0698 | 0.1310 | fail |"
        self.assertEqual(self.run_diff(rows)[0], 0)


if __name__ == "__main__":
    unittest.main()
