#!/usr/bin/env python3
"""lease.py: acquire, refuse, release runs recover, stale break, tool guard.

python3 -m unittest test_lease, in WSL. The game is never touched: recover is a
recording stub, and the Game.attach test stops at the guard.
"""
import datetime
import json
import os
import signal
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lease  # noqa: E402

NOW = datetime.datetime(2026, 12, 6, 12, 0, tzinfo=datetime.timezone.utc)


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
        return lease.acquire(owner, lease_dir=self.d, **kw)

    def test_acquire_writes_holder(self):
        h = self.acquire("agent-a", task="T4", minutes=5, pid=os.getpid())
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
        self.acquire("a", now=NOW)
        with self.assertRaises(lease.LeaseError):
            lease.release("b", lease_dir=self.d, recover=self.recover)
        self.assertEqual(self.calls, [])
        # --force is for stale leases only: a live holder is never released by another
        with self.assertRaises(lease.LeaseError):
            lease.release("b", lease_dir=self.d, recover=self.recover, force=True, now=NOW)
        self.assertEqual(self.calls, [])
        lease.release("b", lease_dir=self.d, recover=self.recover, force=True,
                      now=NOW + datetime.timedelta(minutes=60))
        self.assertFalse(os.path.exists(self.d))

    def test_release_without_lease_is_an_error(self):
        with self.assertRaises(lease.LeaseError):
            lease.release("a", lease_dir=self.d, recover=self.recover)

    # --- staleness: time, not pid -------------------------------------------
    def ago(self, minutes):
        return NOW - datetime.timedelta(minutes=minutes)

    def test_dead_pid_within_time_is_not_stale(self):
        self.acquire("a", pid=2 ** 22 + 12345, minutes=30, now=self.ago(5))
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=NOW)
        self.assertEqual(self.calls, [])
        self.assertTrue(os.path.isdir(self.d))

    def test_no_pid_by_default(self):
        h = self.acquire("a", pid=None)
        self.assertIsNone(h["pid"])

    def test_expired_lease_needs_force(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        with self.assertRaises(lease.LeaseError):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append, now=NOW)
        self.assertEqual(self.calls, [])

    def test_expired_lease_broken_with_log_and_recover(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                          force=True, now=NOW)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))
        self.assertEqual(os.listdir(os.path.dirname(self.d)), [])   # no tombstone
        self.assertEqual(len(self.log), 1)
        self.assertIn("stale", self.log[0])
        self.assertIn("'a'", self.log[0])

    def test_grace_period_is_ten_minutes_past_expected(self):
        self.acquire("a", minutes=30, now=self.ago(39))
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=NOW)

    def test_live_explicit_pid_blocks_break_even_when_expired(self):
        self.acquire("a", minutes=1, pid=os.getpid(), now=self.ago(60))
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=NOW)

    def test_renew_pushes_expiry_out(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        lease.renew("a", lease_dir=self.d, now=self.ago(2))
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=NOW)
        with self.assertRaises(lease.LeaseError):
            lease.renew("b", lease_dir=self.d)

    def test_acquire_can_break_expired_on_request(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        with self.assertRaises(lease.LeaseHeld):
            self.acquire("b", now=NOW)
        with self.assertRaises(lease.LeaseError):       # needs force as well
            self.acquire("b", break_stale=True, recover=self.recover, log=self.log.append, now=NOW)
        h = self.acquire("b", break_stale=True, force=True, recover=self.recover,
                         log=self.log.append, now=NOW)
        self.assertEqual(h["owner"], "b")
        self.assertEqual(self.calls, ["recover"])
        self.assertEqual(len(self.log), 1)

    def test_breaker_holds_the_lease_while_it_recovers(self):
        """Two breakers: the second meets the first's claim, not a free slot,
        and a new acquirer cannot slip in under the recover."""
        self.acquire("a", minutes=30, now=self.ago(41))
        seen = []

        def recover_probe():
            self.calls.append("recover")
            for f in (lambda: lease.break_stale(lease_dir=self.d, recover=self.recover,
                                                log=self.log.append, force=True, now=NOW),
                      lambda: self.acquire("c", now=NOW)):
                try:
                    f()
                except lease.LeaseHeld as e:
                    seen.append(str(e))
        lease.break_stale(lease_dir=self.d, recover=recover_probe, log=self.log.append,
                          force=True, now=NOW)
        self.assertEqual(self.calls, ["recover"])       # the probes recovered nothing
        self.assertEqual(len(seen), 2)

    def test_second_breaker_after_the_first_finds_nothing(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                          force=True, now=NOW)
        with self.assertRaises(lease.LeaseError):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=NOW)
        self.assertEqual(self.calls, ["recover"])

    def test_break_recover_failure_keeps_the_lease(self):
        self.acquire("a", minutes=30, now=self.ago(41))

        def bad():
            raise RuntimeError("no")
        with self.assertRaises(RuntimeError):
            lease.break_stale(lease_dir=self.d, recover=bad, log=self.log.append,
                              force=True, now=NOW)
        self.assertEqual(lease.read_holder(self.d)["owner"], "a")

    def test_missing_holder_is_not_stale_inside_the_grace(self):
        os.makedirs(self.d)                     # as if mid-creation by another process
        with self.assertRaises(lease.LeaseHeld):
            lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                              force=True, now=datetime.datetime.now(datetime.timezone.utc))
        old = datetime.datetime.now(datetime.timezone.utc) + datetime.timedelta(minutes=5)
        lease.break_stale(lease_dir=self.d, recover=self.recover, log=self.log.append,
                          force=True, now=old)
        self.assertFalse(os.path.exists(self.d))

    def test_acquire_never_exposes_a_dir_without_holder(self):
        seen = []
        real = lease._write_holder

        def spy(path, holder):
            real(path, holder)
            seen.append(os.path.exists(self.d))      # lock dir not there yet
        lease._write_holder = spy
        try:
            self.acquire("a")
        finally:
            lease._write_holder = real
        self.assertEqual(seen, [False])
        self.assertTrue(os.path.exists(os.path.join(self.d, "holder.json")))

    def test_writes_runs_backup_and_records_path(self):
        h = self.acquire("a", writes=True, backup=lambda: "/tmp/bk1")
        self.assertEqual(h["backup"], "/tmp/bk1")
        self.assertEqual(lease.read_holder(self.d)["backup"], "/tmp/bk1")

    def test_no_backup_without_writes(self):
        def boom():
            raise AssertionError("backup run")
        self.assertNotIn("backup", self.acquire("a", backup=boom))

    def test_backup_failure_leaves_no_lease(self):
        def bad():
            raise RuntimeError("disk")
        with self.assertRaises(RuntimeError):
            self.acquire("a", writes=True, backup=bad)
        self.assertFalse(os.path.exists(self.d))

    def test_default_dir_fallback_is_fixed_not_the_worktree(self):
        import dataroot
        real = dataroot.main_checkout
        dataroot.main_checkout = lambda *a, **k: None
        try:
            self.assertEqual(lease.default_dir({}), lease.FALLBACK_DIR)
        finally:
            dataroot.main_checkout = real

    def test_log_file_beside_the_lease(self):
        self.acquire("a", minutes=30, now=self.ago(41))
        lease.break_stale(lease_dir=self.d, recover=self.recover, force=True, now=NOW)
        with open(self.d + ".log", encoding="utf-8") as f:
            self.assertIn("stale", f.read())

    def test_warn_names_a_foreign_holder(self):
        self.assertIsNone(lease.foreign_holder_warning(lease_dir=self.d, env={}))
        self.acquire("a")
        w = lease.foreign_holder_warning(lease_dir=self.d, env={"KSPS_LEASE_OWNER": "b"})
        self.assertIn("'a'", w)
        self.assertIsNone(lease.foreign_holder_warning(lease_dir=self.d,
                                                       env={"KSPS_LEASE_OWNER": "a"}))

    def test_require_needs_lease_and_matching_owner(self):
        with self.assertRaises(lease.LeaseError):
            lease.require("snap_real", lease_dir=self.d, env={"KSPS_LEASE_OWNER": "a"})
        self.acquire("a")
        with self.assertRaises(lease.LeaseError):
            lease.require("snap_real", lease_dir=self.d, env={})
        with self.assertRaises(lease.LeaseError) as cm:
            lease.require("snap_real", lease_dir=self.d, env={"KSPS_LEASE_OWNER": "b"})
        self.assertIn("a", str(cm.exception))
        lease.require("snap_real", lease_dir=self.d, env={"KSPS_LEASE_OWNER": "a"})

    def test_leased_releases_after_error(self):
        with self.assertRaises(ValueError):
            with lease.leased("a", lease_dir=self.d, recover=self.recover, ):
                self.assertTrue(os.path.isdir(self.d))
                raise ValueError("boom")
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_leased_failed_acquire_does_not_release_the_holder(self):
        self.acquire("a")
        with self.assertRaises(lease.LeaseHeld):
            with lease.leased("b", lease_dir=self.d, recover=self.recover):
                self.fail("entered")
        self.assertEqual(self.calls, [])
        self.assertEqual(lease.read_holder(self.d)["owner"], "a")

    def test_leased_works_off_the_main_thread(self):
        import threading
        out = []

        def run():
            try:
                with lease.leased("t", lease_dir=self.d, recover=self.recover):
                    out.append(os.path.isdir(self.d))
            except Exception as e:      # noqa
                out.append(repr(e))
        t = threading.Thread(target=run)
        t.start()
        t.join()
        self.assertEqual(out, [True])
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_leased_releases_on_sigterm(self):
        with self.assertRaises(SystemExit) as cm:
            with lease.leased("a", lease_dir=self.d, recover=self.recover):
                os.kill(os.getpid(), signal.SIGTERM)
                self.fail("signal not delivered")
        self.assertEqual(cm.exception.code, 128 + signal.SIGTERM)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_remove_reports_a_lease_someone_else_changed(self):
        self.acquire("a")
        with open(os.path.join(self.d, "other"), "w") as f:     # a racer's file
            f.write("x")
        with self.assertRaises(lease.LeaseError):
            lease.release("a", lease_dir=self.d, recover=self.recover)

    def test_renew_leaves_no_temp_file_and_rechecks_owner(self):
        self.acquire("a")
        lease.renew("a", lease_dir=self.d)
        self.assertEqual(sorted(os.listdir(self.d)), ["holder.json"])
        with self.assertRaises(lease.LeaseError):
            lease.renew("b", lease_dir=self.d)

    def test_renew_does_not_write_over_a_lease_taken_meanwhile(self):
        self.acquire("a")
        real = lease._write_holder
        def swap(d, holder, name=lease.HOLDER):
            real(d, {"owner": "c"})              # someone took it before our write landed
            return real(d, holder, name)
        lease._write_holder = swap
        try:
            with self.assertRaises(lease.LeaseError):
                lease.renew("a", lease_dir=self.d)
        finally:
            lease._write_holder = real
        self.assertEqual(lease.read_holder(self.d)["owner"], "c")

    def test_break_logs_loudly_when_the_tombstone_cannot_go_back(self):
        self.acquire("a", minutes=30, now=self.ago(41))

        def bad():
            raise RuntimeError("no")
        real = os.rename
        def rename(a, b):
            if ".broken." in a:
                raise OSError("denied")
            return real(a, b)
        os.rename = rename
        try:
            with self.assertRaises(RuntimeError):
                lease.break_stale(lease_dir=self.d, recover=bad, log=self.log.append,
                                  force=True, now=NOW)
        finally:
            os.rename = real
        self.assertTrue(any("broken" in m and "restore" in m for m in self.log), self.log)

    def test_default_recover_child_does_not_warn_about_the_breaker(self):
        self.acquire("breaker")
        self.assertIsNone(lease.foreign_holder_warning(
            lease_dir=self.d, env={"KSPS_LEASE_OWNER": "zz", "KSPS_LEASE_NOWARN": "1"}))

    def test_cli_oserror_is_a_clean_failure(self):
        env = {"KSPS_LEASE_DIR": os.path.join(self.tmp.name, "nodir", "x", "live.lease")}
        real = os.makedirs
        os.makedirs = lambda *a, **k: (_ for _ in ()).throw(PermissionError("no"))
        try:
            self.assertEqual(lease.main(["acquire", "--owner", "x"], env=env), 1)
        finally:
            os.makedirs = real

    def test_leased_signal_right_after_claim_still_releases(self):
        real = lease.acquire
        def acq(*a, **k):
            h = real(*a, **k)
            os.kill(os.getpid(), signal.SIGTERM)    # lands before leased() sees the return
            return h
        lease.acquire = acq
        try:
            with self.assertRaises(SystemExit):
                with lease.leased("a", lease_dir=self.d, recover=self.recover):
                    self.fail("entered after the signal")
        finally:
            lease.acquire = real
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))

    def test_cli_acquire_status_release(self):
        env = {"KSPS_LEASE_DIR": self.d}
        rc = lease.main(["acquire", "--owner", "cli"], env=env)
        self.assertEqual(rc, 0)
        self.assertEqual(lease.main(["acquire", "--owner", "x"], env=env), 1)
        self.assertEqual(lease.main(["renew", "--owner", "cli"], env=env), 0)
        self.assertEqual(lease.main(["break-stale"], env=env), 1)
        self.assertEqual(lease.main(["status"], env=env), 0)
        rc = lease.main(["release", "--owner", "cli"], env=env, recover=self.recover)
        self.assertEqual(rc, 0)
        self.assertEqual(self.calls, ["recover"])
        self.assertFalse(os.path.exists(self.d))


class FakeProc:
    """Stands in for tap_real.Proc: a dict of bytes, clean by default."""

    def __init__(self):
        import coverage_real
        import gamectl
        import snap_real
        import tap_real
        self.m = {}
        self.cr, self.gc, self.sr, self.tr = coverage_real, gamectl, snap_real, tap_real
        self.put(gamectl.BP_ADDR, bytes.fromhex(tap_real.CODE_SIGNATURES[gamectl.BP_ADDR][:2]))
        self.put(gamectl.G_FIXED, b"\0")
        for a, (orig, _) in coverage_real.H_PATCH.items():
            self.put(a, bytes.fromhex(orig))
        self.put(snap_real.TAP_SITE, bytes.fromhex(snap_real.TAP_SITE_ORIG))

    def put(self, a, b):
        for i, x in enumerate(b):
            self.m[a + i] = x

    def read(self, a, n):
        return bytes(self.m.get(a + i, 0) for i in range(n))


class VerifyTest(unittest.TestCase):
    def test_clean_game_has_no_problems(self):
        self.assertEqual(lease.verify_clean(FakeProc()), [])

    def test_breakpoint_left_in(self):
        p = FakeProc()
        p.put(p.gc.BP_ADDR, b"\xcc")
        self.assertTrue(any("breakpoint" in x for x in lease.verify_clean(p)))

    def test_fixed_step_bit_left_on(self):
        p = FakeProc()
        p.put(p.gc.G_FIXED, b"\x01")
        self.assertTrue(any("fixed-step" in x for x in lease.verify_clean(p)))

    def test_pin_left_in(self):
        p = FakeProc()
        a, (_, new) = next(iter(p.cr.H_PATCH.items()))
        p.put(a, bytes.fromhex(new))
        self.assertTrue(any("pin" in x for x in lease.verify_clean(p)))

    def test_tap_left_in(self):
        p = FakeProc()
        p.put(p.sr.TAP_SITE, p.sr.tap_call())
        self.assertTrue(any("tap" in x for x in lease.verify_clean(p)))

    def test_default_recover_keeps_the_lease_when_verification_fails(self):
        p = FakeProc()
        p.put(p.gc.BP_ADDR, b"\xcc")
        with self.assertRaises(lease.LeaseError) as cm:
            lease.default_recover(find_pid=lambda: [4242], run=lambda cmd: 0,
                                  open_proc=lambda pid: p)
        self.assertIn("breakpoint", str(cm.exception))

    def test_default_recover_passes_when_clean_and_skips_without_game(self):
        calls = []
        lease.default_recover(find_pid=lambda: [4242], run=lambda cmd: calls.append(cmd) or 0,
                              open_proc=lambda pid: FakeProc())
        self.assertEqual(len(calls), 1)
        lease.default_recover(find_pid=lambda: [], run=lambda cmd: self.fail("ran"),
                              open_proc=lambda pid: self.fail("opened"))


class AttachGuardTest(unittest.TestCase):
    def test_game_attach_refuses_without_lease(self):
        import gamectl
        with tempfile.TemporaryDirectory() as t:
            old = os.environ.get("KSPS_LEASE_DIR")
            os.environ["KSPS_LEASE_DIR"] = os.path.join(t, "none")
            os.environ.pop("KSPS_LEASE_OWNER", None)
            try:
                # The guard comes before any /proc access: nothing is attached.
                with self.assertRaises(lease.LeaseError):
                    gamectl.Game().attach()
            finally:
                if old is None:
                    os.environ.pop("KSPS_LEASE_DIR")
                else:
                    os.environ["KSPS_LEASE_DIR"] = old

    def test_every_live_tool_calls_the_guard(self):
        here = os.path.dirname(os.path.abspath(__file__))
        for name in ("snap_real", "coverage_real", "drive_real", "tap_real",
                     "probe_real", "repeat_real", "cam_scan", "view_scan"):
            with open(os.path.join(here, name + ".py"), encoding="utf-8") as f:
                self.assertRegex(f.read(), r"lease\.(guard|require)\(", name)


if __name__ == "__main__":
    unittest.main()
