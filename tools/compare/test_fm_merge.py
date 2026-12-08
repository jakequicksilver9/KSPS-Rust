import json, os, shutil, tempfile, unittest
import fm_merge

HERE = os.path.dirname(os.path.abspath(__file__))
ENGINE = os.path.join(HERE, "..", "..", "crates", "ksps-formats", "src", "engine", "field_map.json")


def ent(region, off, name, **kw):
    e = {"region": region, "offset": off, "type": "f32", "name": name, "role": "unknown",
         "confidence": "inferred", "evidence": "e"}
    e.update(kw)
    return e


class T(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.d)
        self.a = os.path.join(self.d, "a.json")
        self.b = os.path.join(self.d, "b.json")
        self.fd = os.path.join(self.d, "frag")
        os.mkdir(self.fd)
        base = [ent("player", 0, "known"), ent("player", 4, "unk_player_4")]
        for p in (self.a, self.b):
            with open(p, "wb") as f:
                f.write(fm_merge.dump(base))

    def frag(self, name, entries):
        with open(os.path.join(self.fd, name), "w") as f:
            json.dump(entries, f)

    def read(self, p):
        with open(p, "rb") as f:
            return json.loads(f.read())

    def test_zero_fragments_reproduces_real_file(self):
        with open(os.path.join(HERE, "field_map.json"), "rb") as f:
            raw = f.read()
        self.assertEqual(fm_merge.dump(json.loads(raw)), raw)
        self.assertEqual(fm_merge.merge(json.loads(raw), []), json.loads(raw))

    def test_merge_renames_unk_and_appends_new(self):
        self.frag("x.json", [ent("player", 4, "speed_x"), ent("player", 8, "fresh")])
        fm_merge.run([self.a, self.b], self.fd)
        got = self.read(self.a)
        self.assertEqual([e["name"] for e in got], ["known", "speed_x", "fresh"])

    def test_conflict_with_existing_name_fails_and_writes_nothing(self):
        self.frag("x.json", [ent("player", 0, "other")])
        before = open(self.a, "rb").read()
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)
        self.assertEqual(open(self.a, "rb").read(), before)

    def test_name_reused_at_another_offset_is_a_conflict(self):
        self.frag("x.json", [ent("player", 8, "known")])        # base has it at +0
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)
        self.frag("x.json", [ent("player", 8, "dup"), ent("ball", 0, "dup")])
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)

    def test_renames_changes_a_name_and_is_not_written(self):
        self.frag("x.json", [ent("player", 4, "first")])
        fm_merge.run([self.a, self.b], self.fd)
        self.frag("x.json", [ent("player", 4, "second", renames="first")])
        fm_merge.run([self.a, self.b], self.fd)
        got = self.read(self.a)
        self.assertEqual([e["name"] for e in got], ["known", "second"])
        self.assertNotIn("renames", got[1])
        self.frag("x.json", [ent("player", 4, "third", renames="wrong")])
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)

    def test_conflict_between_two_fragments(self):
        self.frag("x.json", [ent("player", 4, "n1")])
        self.frag("y.json", [ent("player", 4, "n2")])
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)

    def test_idempotent(self):
        self.frag("x.json", [ent("player", 4, "speed_x"), ent("player", 8, "fresh")])
        fm_merge.run([self.a, self.b], self.fd)
        once = open(self.a, "rb").read()
        fm_merge.run([self.a, self.b], self.fd)
        self.assertEqual(open(self.a, "rb").read(), once)

    def test_both_copies_identical(self):
        self.frag("x.json", [ent("player", 8, "fresh")])
        fm_merge.run([self.a, self.b], self.fd)
        self.assertEqual(open(self.a, "rb").read(), open(self.b, "rb").read())

    def test_diverged_copies_rejected(self):
        with open(self.b, "wb") as f:
            f.write(fm_merge.dump([ent("player", 0, "zzz")]))
        with self.assertRaises(fm_merge.Conflict):
            fm_merge.run([self.a, self.b], self.fd)

    def test_repo_copies_identical_and_check_clean(self):
        with open(os.path.join(HERE, "field_map.json"), "rb") as f1, open(ENGINE, "rb") as f2:
            self.assertEqual(f1.read(), f2.read())
        fm_merge.run([os.path.join(HERE, "field_map.json"), ENGINE],
                     os.path.join(HERE, "field_map.d"), check=True)


if __name__ == "__main__":
    unittest.main()
