"""Lookup order for the untracked data (recordings, game folder)."""
import os
import subprocess
import tempfile
import unittest

import dataroot


class Resolve(unittest.TestCase):
    def setUp(self):
        self.t = tempfile.mkdtemp()
        self.ws = os.path.join(self.t, "ws")
        self.main = os.path.join(self.t, "main")
        os.makedirs(self.ws)
        os.makedirs(self.main)

    def test_env_wins(self):
        os.makedirs(os.path.join(self.ws, "captures"))
        self.assertEqual(dataroot.resolve("/x", self.ws, "captures", self.main), "/x")

    def test_workspace_before_main(self):
        os.makedirs(os.path.join(self.ws, "captures"))
        os.makedirs(os.path.join(self.main, "captures"))
        self.assertEqual(dataroot.resolve(None, self.ws, "captures", self.main),
                         os.path.join(self.ws, "captures"))

    def test_worktree_finds_main(self):
        os.makedirs(os.path.join(self.main, "captures"))
        self.assertEqual(dataroot.resolve(None, self.ws, "captures", self.main),
                         os.path.join(self.main, "captures"))

    def test_default_when_nothing(self):
        self.assertEqual(dataroot.resolve(None, self.ws, "captures", None),
                         os.path.join(self.ws, "captures"))

    def test_main_checkout_from_a_real_worktree(self):
        main = os.path.join(self.t, "repo")
        os.makedirs(main)
        git = ["git", "-c", "user.name=t", "-c", "user.email=t@t"]
        subprocess.run(git + ["init", "-q"], cwd=main, check=True)
        subprocess.run(git + ["commit", "-q", "--allow-empty", "-m", "x"], cwd=main, check=True)
        wt = os.path.join(self.t, "wt")
        subprocess.run(git + ["worktree", "add", "-q", wt, "-b", "lane"], cwd=main, check=True)
        self.assertEqual(os.path.realpath(dataroot.main_checkout(wt)), os.path.realpath(main))
        self.assertEqual(os.path.realpath(dataroot.main_checkout(main)), os.path.realpath(main))


class Require(unittest.TestCase):
    def test_skip_fails_when_required(self):
        with self.assertRaises(dataroot.DataMissing):
            dataroot.skip("no game", require=True)

    def test_skip_prints_when_not_required(self):
        dataroot.skip("no game", require=False)

    def test_require_reads_the_env(self):
        old = os.environ.get("KSP_REQUIRE_DATA")
        try:
            os.environ["KSP_REQUIRE_DATA"] = "1"
            self.assertTrue(dataroot.require_data())
            os.environ["KSP_REQUIRE_DATA"] = "0"
            self.assertFalse(dataroot.require_data())
        finally:
            if old is None:
                os.environ.pop("KSP_REQUIRE_DATA", None)
            else:
                os.environ["KSP_REQUIRE_DATA"] = old


if __name__ == "__main__":
    unittest.main()
