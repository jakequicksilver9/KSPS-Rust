"""tools/clean_audit.py on small synthetic trees."""
import contextlib
import io
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import clean_audit as ca  # noqa: E402

ENGINE_RS = """\
//! Port of kspsOLD.exe FUN_004d00e3, see DAT_0066fa38.
use crate::beachdata::Beach;
// FITTED: 0.5 from the recording.  ORACLE-FED: speed
const K: u32 = 0x4d00e3; // float bits 0x3f800000, flag 0x200000, mask 0xffffff
const MAP: &str = include_str!("field_map.json");
fn load() { let b = std::fs::read("SYSTEM.ST2"); }

#[cfg(test)]
mod tests {
    #[test]
    fn t() { load("TEAHUPOO"); let a = 0x4d1000; }
}
"""

LOOK_RS = """\
// Teahupoo palette; the render pipeline is ours.
const P: &[(&str, f32)] = &[("PIPELINE", 1.0), ("MAVERICK", 2.0)];
"""


def run(argv):
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
        code = ca.main(argv)
    return code, out.getvalue()


class Patterns(unittest.TestCase):
    def count(self, text):
        return ca.count_text(text)

    def test_address_range_only(self):
        c = self.count("0x4d00e3 0x0066fa38 0x3f800000 0x200000 0xffffff 0x9812 0x4d00e3a")
        self.assertEqual(c["address"], 2)

    def test_fun_dat(self):
        c = self.count("FUN_005bf230 DAT_006355b0 PTR_DAT_00684178 FUN_x DATA_1")
        self.assertEqual(c["fun_dat"], 3)
        self.assertEqual(c["address"], 0)

    def test_tags(self):
        self.assertEqual(self.count("// FITTED: a\n// ORACLE-FED: b\nUNFITTED")["re_tag"], 2)

    def test_beach_names(self):
        c = self.count('"TEAHUPOO" Mundaka pipeline RenderPipeline bells "BELLS" jaws')
        self.assertEqual(c["beach_name"], 3)

    def test_format_and_asset_names(self):
        c = self.count('st2::Stash wavedata::Value "SYSTEM.ST2" a .ST2 stash, bone "PELVIS", TRICK_SLOT_1')
        self.assertEqual(c["format_name"], 3)
        self.assertEqual(c["asset_name"], 3)

    def test_trademark_and_names(self):
        c = self.count("Kelly Slater's Pro Surfer by Treyarch; ksps_viewer runs ksps.exe / kspsOLD.exe")
        self.assertEqual(c["trademark"], 3)
        self.assertEqual(c["exe_name"], 2)
        self.assertEqual(c["project_name"], 1)

    def test_include_and_io(self):
        c = self.count('include_str!("a") include_bytes!("b") fs::read(p) File::open(p) Stash::parse(b)')
        self.assertEqual(c["include"], 2)
        self.assertEqual(c["io_read"], 3)


class Scopes(unittest.TestCase):
    def test_inline_test_module_is_split(self):
        c = ca.scan_text("crates/a/src/engine/x.rs", ENGINE_RS)
        self.assertEqual(c["code"]["address"], 1)
        self.assertEqual(c["test"]["address"], 1)
        self.assertEqual(c["code"]["beach_name"], 0)
        self.assertEqual(c["test"]["beach_name"], 1)
        self.assertEqual(c["code"]["fun_dat"], 2)
        self.assertEqual(c["code"]["re_tag"], 2)
        self.assertEqual(c["code"]["include"], 1)
        self.assertEqual(c["code"]["exe_name"], 1)
        self.assertEqual(c["code"]["io_read"], 1)

    def test_cfg_test_on_an_item_does_not_split(self):
        text = "#[cfg(test)]\nuse x;\nconst A: u32 = 0x4d00e3;\n"
        c = ca.scan_text("a/engine/x.rs", text)
        self.assertEqual(c["code"]["address"], 1)
        self.assertEqual(c["test"]["address"], 0)

    def test_test_files(self):
        for rel in ("a/engine/takeoff/tests.rs", "a/tests/corpus.rs", "tools/test_x.py"):
            c = ca.scan_text(rel, "0x4d00e3")
            self.assertEqual((c["code"]["address"], c["test"]["address"]), (0, 1), rel)


class Groups(unittest.TestCase):
    def test_classify(self):
        self.assertEqual(ca.classify("crates/ksps-formats/src/engine/air/flip.rs"),
                         ("crates/ksps-formats/src/engine", "engine"))
        self.assertEqual(ca.classify("crates/ksps-engine/src/ride.rs"),
                         ("crates/ksps-engine", "engine"))
        self.assertEqual(ca.classify("crates/ksps-viewer/src/look/water.rs"),
                         ("crates/ksps-viewer/src/look", "look"))
        self.assertEqual(ca.classify("crates/ksps-viewer/src/main.rs"),
                         ("crates/ksps-viewer", "other"))
        self.assertEqual(ca.classify("crates/ksps-viewer/src/engine_mode.rs"),
                         ("crates/ksps-viewer", "other"))
        self.assertEqual(ca.classify("docs/a/b.md"), ("docs", "other"))
        self.assertEqual(ca.classify("Cargo.toml"), (".", "other"))


class Tree(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = os.path.join(self.tmp.name, "tree")
        self.base = os.path.join(self.tmp.name, "baseline.json")
        self.put("crates/fmt/src/engine/x.rs", ENGINE_RS)
        self.put("crates/view/src/look/water.rs", LOOK_RS)
        self.put("crates/view/src/main.rs", "// DAT_006355b0\n")
        self.put("crates/view/target/debug/junk.rs", "FUN_005bf230\n")
        self.put("crates/view/src/blob.bin", "FUN_005bf230\n")

    def tearDown(self):
        self.tmp.cleanup()

    def put(self, rel, text):
        path = os.path.join(self.root, *rel.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write(text)

    def args(self, mode, *more):
        return [mode, self.root, "--baseline", self.base, "--walk", *more]

    def test_scan_groups_and_skips(self):
        files = ca.scan_tree(self.root, walk=True)
        self.assertEqual(sorted(files), ["crates/fmt/src/engine/x.rs",
                                         "crates/view/src/look/water.rs",
                                         "crates/view/src/main.rs"])
        groups = ca.by_group(files)
        self.assertEqual(groups["crates/view/src/look"]["kind"], "look")
        self.assertEqual(groups["crates/view/src/look"]["code"]["beach_name"], 3)
        self.assertEqual(groups["crates/view"]["code"]["fun_dat"], 1)

    def test_check_passes_at_baseline_and_when_counts_fall(self):
        self.assertEqual(run(self.args("--update-baseline"))[0], 0)
        self.assertEqual(run(self.args("--check"))[0], 0)
        self.put("crates/view/src/look/water.rs", "// clean\n")
        self.assertEqual(run(self.args("--check"))[0], 0)

    def test_check_fails_on_growth_in_look(self):
        run(self.args("--update-baseline"))
        self.put("crates/view/src/look/rider.rs", 'const N: &str = "TEANIGHT";\n')
        code, out = run(self.args("--check"))
        self.assertEqual(code, 1)
        self.assertIn("look", out)
        self.assertIn("beach_name", out)
        self.assertIn("3 -> 4", out)

    def test_check_fails_on_growth_in_engine_tests(self):
        run(self.args("--update-baseline"))
        self.put("crates/fmt/src/engine/air/tests.rs", "// FUN_005bf230\n")
        code, out = run(self.args("--check"))
        self.assertEqual(code, 1)
        self.assertIn("engine test fun_dat", " ".join(out.split()))

    def test_growth_outside_engine_and_look_is_not_checked(self):
        run(self.args("--update-baseline"))
        self.put("crates/view/src/wave.rs", '// FUN_005bf230 "TEAHUPOO"\n')
        self.assertEqual(run(self.args("--check"))[0], 0)

    def test_moving_the_engine_keeps_the_total(self):
        run(self.args("--update-baseline"))
        os.remove(os.path.join(self.root, "crates", "fmt", "src", "engine", "x.rs"))
        self.put("crates/ksps-engine/src/x.rs", ENGINE_RS)
        self.assertEqual(run(self.args("--check"))[0], 0)

    def test_only_restricts_the_check(self):
        run(self.args("--update-baseline"))
        self.put("crates/fmt/src/engine/y.rs", "// 0x4d00e3\n")
        self.assertEqual(run(self.args("--check"))[0], 1)
        self.assertEqual(run(self.args("--check", "--only", "beach_name,asset_name"))[0], 0)

    def test_missing_baseline_is_an_error(self):
        self.assertEqual(run(self.args("--check"))[0], 2)

    def test_report_lists_groups(self):
        code, out = run(self.args("--report"))
        self.assertEqual(code, 0)
        self.assertIn("crates/fmt/src/engine *", out)
        self.assertIn("crates/fmt/src/engine [test] *", out)
        code, out = run(self.args("--report", "--by-file"))
        self.assertIn("crates/view/src/look/water.rs", out)


if __name__ == "__main__":
    unittest.main()
