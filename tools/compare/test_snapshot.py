import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import snapshot  # noqa: E402

HEADER = {
    "pe_timestamp": 0x3F40DA1B,
    "beach": "TEST",
    "fixed_step": True,
    "regions": [{"name": "a", "size": 16}, {"name": "b", "size": 8}],
    "notes": "",
}


def write_three(path):
    w = snapshot.Writer(path, HEADER)
    for i in range(3):
        w.write(i, i * 0.5, 0.25, snapshot.WRITTEN, 0.5, -1.0, i,
                [bytes([i]) * 16, bytes([i + 10]) * 8])
    w.close()


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, "s.snap")

    def tearDown(self):
        self.dir.cleanup()

    def test_roundtrip(self):
        write_three(self.path)
        header, it = snapshot.read(self.path)
        recs = list(it)
        self.assertEqual(header, HEADER)
        self.assertEqual(len(recs), 3)
        for i, r in enumerate(recs):
            self.assertEqual((r.frame, r.clock, r.dt, r.flags), (i, i * 0.5, 0.25, 8))
            self.assertEqual((r.stick_x, r.stick_y, r.buttons), (0.5, -1.0, i))
            self.assertEqual(r.regions, {"a": bytes([i]) * 16, "b": bytes([i + 10]) * 8})

    def test_no_rider_frame_roundtrip(self):
        w = snapshot.Writer(self.path, HEADER)
        w.write(0, 0.0, 0.1, snapshot.NO_RIDER, 0.0, 0.0, 0, None)
        w.write(1, 0.1, 0.1, 0, 0.0, 0.0, 0, [b"x" * 16, b"y" * 8])
        w.close()
        _, it = snapshot.read(self.path)
        recs = list(it)
        self.assertEqual(recs[0].regions, {})
        self.assertEqual(recs[0].flags, snapshot.NO_RIDER)
        self.assertEqual(recs[1].regions["b"], b"y" * 8)

    def test_truncated_file_reads_whole_frames(self):
        write_three(self.path)
        with open(self.path, "rb") as f:
            data = f.read()
        with open(self.path, "wb") as f:
            f.write(data[:-5])
        _, it = snapshot.read(self.path)
        self.assertEqual([r.frame for r in it], [0, 1])

    def test_flush_makes_records_readable_before_close(self):
        w = snapshot.Writer(self.path, HEADER)
        try:
            w.write(7, 0.0, 0.25, snapshot.NO_RIDER, 0.0, 0.0, 0)
            w.flush()
            _, it = snapshot.read(self.path)
            self.assertEqual([r.frame for r in it], [7])
        finally:
            w.close()


if __name__ == "__main__":
    unittest.main()
