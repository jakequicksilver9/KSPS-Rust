#!/usr/bin/env python3
"""lease.py: acquire, refuse, release runs recover, stale break, tool guard.

python3 -m unittest test_lease, in WSL. The game is never touched: recover is a
recording stub, and the Game.attach test stops at the guard.
"""
import json
import os
import signal
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lease  # noqa: E402


class LeaseTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.d = os.path.join(self.tmp.name, "captures", "live.lease")
        self.calls = []
        self.log = []

    def recover(self):
        self.calls.append("recover")

    def acquire(self, owner="a", **kw):
        kw.setdefault("pid", os.getpid())
        return lease.acquire(owner, lease_dir=self.d, **kw)

    def test_acquire_writes_holder(self):
        h = self.acquire("agent-a", task="T4", minutes=5)
        self.assertEqual(h["owner"], "agent-a")
        with open(os.path.join(self.d, "holder.json")) as f:
            on_disk = json.load(f)
        self.assertEqual(on_disk["pid"], os.getpid())
        self.assertEqual(on_disk["task"], "T4")
        self.assertEqual(on_disk["expect_minutes"], 5)
        self.assertIn("acquired_utc", on_disk)

    def test_second_acquire_refused_with_holder_named(self):
        self.acquire("agent-a")
        with self.assertRaises(lease.LeaseHeld) as cm:
            self.acquire("agent-b")
        self.assertIn("agent-a", str(cm.exception))

    def test_release_runs_recover_then_removes(self):
        self.acquire("a")
        lease.release("a", lease_dir=self.d, recover=self.recover)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))
        self.acquire("b")               # free again

    def test_release_keeps_lease_when_recover_fails(self):
        self.acquire("a")

        def bad():
            raise RuntimeError("recover failed")
        with self.assertRaises(RuntimeError):
            lease.release("a", lease_dir=self.d, recover=bad)
        self.assertTrue(os.path.isdir(self.d))   # the game may still be patched

    def test_release_by_other_owner_refused_unless_forced(self):
        self.acquire("a")
        with self.assertRaises(lease.LeaseError):
            lease.release("b", lease_dir=self.d, recover=self.recover)
        self.assertEqual(self.calls, [])
        lease.release("b", lease_dir=self.d, recover=self.recover, force=True)
        self.assertFalse(os.path.exists(self.d))

    def test_release_without_lease_is_an_error(self):
        with self.assertRaises(lease.LeaseError):
            lease.release("a", lease_dir=self.d, recover=self.recover)

    def test_stale_lease_not_broken_while_pid_alive(self):
        self.acquire("a")
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append)
        self.assertEqual(self.calls, [])

    def test_stale_lease_broken_with_log_and_recover(self):
        self.acquire("a", pid=2 ** 22 + 12345)       # no such process
        lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))
        self.assertEqual(len(self.log), 1)
        self.assertIn("stale", self.log[0])
        self.assertIn("a", self.log[0])

    def test_acquire_can_break_stale_on_request(self):
        self.acquire("a", pid=2 ** 22 + 12345)
        with self.assertRaises(lease.LeaseHeld):
            self.acquire("b")
        h = self.acquire("b", break_stale=True, recover=self.recover, log=self.log.append)
        self.assertEqual(h["owner"], "b")
        self.assertEqual(self.calls, ["recover"])
        self.assertEqual(len(self.log), 1)

    def test_require_needs_lease_and_matching_owner(self):
        with self.assertRaises(lease.LeaseError):
            lease.require("snap_real", lease_dir=self.d, env={"KSP_LEASE_OWNER": "a"})
        self.acquire("a")
        with self.assertRaises(lease.LeaseError):
            lease.require("snap_real", lease_dir=self.d, env={})
        with self.assertRaises(lease.LeaseError) as cm:
            lease.require("snap_real", lease_dir=self.d, env={"KSP_LEASE_OWNER": "b"})
        self.assertIn("a", str(cm.exception))
        lease.require("snap_real", lease_dir=self.d, env={"KSP_LEASE_OWNER": "a"})

    def test_leased_releases_after_error(self):
        with self.assertRaises(ValueError):
            with lease.leased("a", lease_dir=self.d, recover=self.recover, pid=os.getpid()):
                self.assertTrue(os.path.isdir(self.d))
                raise ValueError("boom")
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_leased_releases_on_sigterm(self):
        with self.assertRaises(SystemExit) as cm:
            with lease.leased("a", lease_dir=self.d, recover=self.recover, pid=os.getpid()):
                os.kill(os.getpid(), signal.SIGTERM)
                self.fail("signal not delivered")
        self.assertEqual(cm.exception.code, 128 + signal.SIGTERM)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_cli_acquire_status_release(self):
        env = {"KSP_LEASE_DIR": self.d}
        rc = lease.main(["acquire", "--owner", "cli", "--pid", str(os.getpid())], env=env)
        self.assertEqual(rc, 0)
        self.assertEqual(lease.main(["acquire", "--owner", "x", "--pid", "1"], env=env), 1)
        self.assertEqual(lease.main(["status"], env=env), 0)
        rc = lease.main(["release", "--owner", "cli"], env=env, recover=self.recover)
        self.assertEqual(rc, 0)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))


class AttachGuardTest(unittest.TestCase):
    def test_game_attach_refuses_without_lease(self):
        import gamectl
        with tempfile.TemporaryDirectory() as t:
            old = os.environ.get("KSP_LEASE_DIR")
            os.environ["KSP_LEASE_DIR"] = os.path.join(t, "none")
            os.environ.pop("KSP_LEASE_OWNER", None)
            try:
                # The guard comes before any /proc access: nothing is attached.
                with self.assertRaises(lease.LeaseError):
                    gamectl.Game().attach()
            finally:
                if old is None:
                    os.environ.pop("KSP_LEASE_DIR")
                else:
                    os.environ["KSP_LEASE_DIR"] = old

    def test_every_live_tool_calls_the_guard(self):
        here = os.path.dirname(os.path.abspath(__file__))
        for name in ("snap_real", "coverage_real", "drive_real", "tap_real",
                     "probe_real", "repeat_real"):
            with open(os.path.join(here, name + ".py"), encoding="utf-8") as f:
                self.assertRegex(f.read(), r"lease\.(guard|require)\(", name)


if __name__ == "__main__":
    unittest.main()
