#!/usr/bin/env python3
"""One owner at a time for the live game: a lease directory the attaching tools check.

    python3 lease.py acquire --owner NAME [--task T] [--minutes N] [--writes] [--pid PID]
    export KSPS_LEASE_OWNER=NAME            # acquire prints this line
    ... gamectl / snap_real / coverage_real / drive_real / tap_real ...
    python3 lease.py release --owner NAME  # runs gamectl --recover, then frees it
    python3 lease.py renew --owner NAME    # restart the expiry clock
    python3 lease.py status
    python3 lease.py break-stale --force   # controller only: expired + 10 min: recover, remove, log

The lock is the directory <main checkout>/captures/live.lease (KSPS_LEASE_DIR
overrides): the holder is written into a
temp directory that is renamed to the lock, which succeeds for exactly one caller. holder.json inside has
owner, task, acquired_utc, renewed_utc, expect_minutes, optional pid and backup.
Stale = now > last acquire/renew + expect_minutes + 10 min (no pid check unless
--pid was given and is alive); breaking needs --force, claims the lease by an
atomic rename and holds it while recovering.

Tools call require(): without the lease, held by KSPS_LEASE_OWNER, they exit
before touching the game. release() always runs the recover path first and
keeps the lease if that fails (the game may still be patched). From Python,
`with leased(owner):` acquires, releases on error, SIGINT and SIGTERM.

Needs no ptrace itself; Linux only because of the pid check and gamectl.
"""
import argparse
import contextlib
import datetime
import json
import os
import shutil
import signal
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
HOLDER = "holder.json"
ENV_OWNER = "KSPS_LEASE_OWNER"
ENV_DIR = "KSPS_LEASE_DIR"


class LeaseError(RuntimeError):
    pass


class LeaseHeld(LeaseError):
    pass


FALLBACK_DIR = "/mnt/c/Projs/KSPS/captures/live.lease"
GRACE_MINUTES = 10          # past expect_minutes before a lease counts as stale
HOLDER_GRACE_S = 60         # a directory with no readable holder.json: its age
TS = "%Y-%m-%dT%H:%M:%SZ"


def default_dir(env=None):
    """The same directory from every worktree: the main checkout's, else a fixed path."""
    env = os.environ if env is None else env
    if env.get(ENV_DIR):
        return env[ENV_DIR]
    import dataroot
    root = dataroot.main_checkout()
    return os.path.join(root, "captures", "live.lease") if root else FALLBACK_DIR


def _now():
    return datetime.datetime.now(datetime.timezone.utc)


def _stamp(t):
    return t.strftime(TS)


def _parse(s):
    try:
        return datetime.datetime.strptime(s, TS).replace(tzinfo=datetime.timezone.utc)
    except (TypeError, ValueError):
        return None


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def read_holder(d):
    """The holder dict; {} when the directory has none (yet) and {"owner": "?"}
    when it is unreadable; None when there is no lease."""
    try:
        with open(os.path.join(d, HOLDER), encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return {} if os.path.isdir(d) else None
    except ValueError:
        return {"owner": "?"}


def _describe(h):
    s = "held by %r (task %r, since %s, expects %s min" % (
        h.get("owner"), h.get("task"), h.get("acquired_utc"), h.get("expect_minutes"))
    if h.get("renewed_utc"):
        s += ", renewed %s" % h["renewed_utc"]
    if h.get("pid") is not None:
        s += ", pid %s" % h["pid"]
    return s + ")"


def is_stale(h, d, now):
    """Past expect_minutes + 10 since the last acquire/renew, and no explicit pid
    alive. A dead pid alone is never enough (a shell's pid is not the agent's).
    A holder-less directory is stale only after HOLDER_GRACE_S (it may be mid-creation)."""
    when = _parse(h.get("renewed_utc")) or _parse(h.get("acquired_utc"))
    if when is None:
        try:
            age = now.timestamp() - os.stat(d).st_mtime
        except OSError:
            return False
        return age > HOLDER_GRACE_S
    limit = when + datetime.timedelta(minutes=(h.get("expect_minutes") or 0) + GRACE_MINUTES)
    if now <= limit:
        return False
    pid = h.get("pid")
    return not (isinstance(pid, int) and pid_alive(pid))


def verify_clean(p):
    """Problems left in the game's memory (design 4.1): the frame breakpoint, the
    fixed-step bit, coverage_real's step pin, snap_real's query tap. p reads bytes."""
    import coverage_real
    import gamectl
    import snap_real
    import tap_real
    bad = []
    want = bytes.fromhex(tap_real.CODE_SIGNATURES[gamectl.BP_ADDR][:2])
    got = p.read(gamectl.BP_ADDR, 1)
    if got != want:
        bad.append("breakpoint byte at %#x is %s, original %s" % (
            gamectl.BP_ADDR, got.hex(), want.hex()))
    if p.read(gamectl.G_FIXED, 1)[0] & 1:
        bad.append("fixed-step bit at %#x still set" % gamectl.G_FIXED)
    for a, (_, new) in coverage_real.H_PATCH.items():
        if p.read(a, len(new) // 2).hex() == new:
            bad.append("step pin patch still in at %#x" % a)
    if p.read(snap_real.TAP_SITE, 5) == snap_real.tap_call():
        bad.append("query tap still in at %#x" % snap_real.TAP_SITE)
    return bad


def default_recover(find_pid=None, run=None, open_proc=None):
    """gamectl --recover in a fresh process (a clean tracer), then verify memory.
    Nothing to undo when the game is not running. Raises LeaseError (lease kept)
    if recover fails or leaves anything patched."""
    import tap_real
    pids = (find_pid or tap_real.find_pid)()
    if not pids:
        return
    run = run or (lambda cmd: subprocess.run(
        cmd, env=dict(os.environ, KSPS_LEASE_NOWARN="1")).returncode)
    rc = run([sys.executable, os.path.join(HERE, "gamectl.py"), "--recover"])
    if rc:
        raise LeaseError("gamectl --recover failed (exit %d); lease kept" % rc)
    if len(pids) > 1:
        raise LeaseError("several ksps.exe processes %s; cannot verify; lease kept" % pids)
    bad = verify_clean((open_proc or tap_real.Proc)(pids[0]))
    if bad:
        raise LeaseError("recover left the game patched (%s); lease kept" % "; ".join(bad))


def default_backup():
    r = subprocess.run([sys.executable, os.path.join(HERE, "gamectl.py"), "--backup"],
                       stdout=subprocess.PIPE, universal_newlines=True)
    if r.returncode:
        raise LeaseError("gamectl --backup failed (exit %d)" % r.returncode)
    return r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""


def _remove(d):
    try:
        os.remove(os.path.join(d, HOLDER))
    except FileNotFoundError:
        pass
    except OSError as e:
        raise LeaseError("cannot remove the lease at %s: %s" % (d, e))
    try:
        os.rmdir(d)
    except OSError as e:     # e.g. another acquirer renamed a new lease onto the empty dir
        raise LeaseError("lease at %s changed while removing it (%s); check "
                         "`lease.py status`" % (d, e))


def _write_holder(d, holder, name=HOLDER):
    with open(os.path.join(d, name), "w", encoding="utf-8") as f:
        json.dump(holder, f)


def _claim(d, holder):
    """Create the lease dir with its holder already inside: build it beside the
    lock and rename it in (rename onto a non-empty directory fails)."""
    tmp = "%s.new.%d.%d" % (d, os.getpid(), time.monotonic_ns())
    os.mkdir(tmp)
    try:
        _write_holder(tmp, holder)
        os.rename(tmp, d)
    except OSError:
        shutil.rmtree(tmp, ignore_errors=True)
        raise


def acquire(owner, task="", minutes=30, note="", pid=None, lease_dir=None,
            break_stale=False, force=False, recover=None, log=None, now=None,
            writes=False, backup=None):
    """pid: optional, only when it is a long-lived process of this machine's
    pid space; staleness is the clock (see is_stale)."""
    d = lease_dir or default_dir()
    now = now or _now()
    os.makedirs(os.path.dirname(d), exist_ok=True)
    holder = {"owner": owner, "pid": pid, "task": task, "note": note,
              "expect_minutes": minutes, "acquired_utc": _stamp(now)}
    try:
        _claim(d, holder)
    except OSError:
        if not os.path.isdir(d):
            raise
        if break_stale:
            _break(d, recover or default_recover, log or default_log(d), force, now)
            return acquire(owner, task, minutes, note, pid, d, writes=writes,
                           backup=backup, now=now)
        raise LeaseHeld("live game lease %s" % _describe(read_holder(d) or {}))
    if writes:
        try:
            holder["backup"] = (backup or default_backup)()
            _write_holder(d, holder)
        except BaseException:
            _remove(d)
            raise
    return holder


def renew(owner, lease_dir=None, now=None):
    """Restart the expiry clock of a lease you hold."""
    d = lease_dir or default_dir()
    h = read_holder(d)
    if h is None or h.get("owner") != owner:
        raise LeaseError("no lease of %r at %s" % (owner, d))
    h["renewed_utc"] = _stamp(now or _now())
    tmp = "%s.%d.tmp" % (HOLDER, os.getpid())
    try:
        _write_holder(d, h, tmp)
        again = read_holder(d)               # the owner may have changed meanwhile
        if again is None or again.get("owner") != owner:
            raise LeaseError("lease at %s changed while renewing; not renewed" % d)
        os.replace(os.path.join(d, tmp), os.path.join(d, HOLDER))
    except OSError as e:
        raise LeaseError("cannot renew the lease at %s: %s" % (d, e))
    finally:
        try:
            os.remove(os.path.join(d, tmp))
        except OSError:
            pass
    return h


def release(owner, lease_dir=None, recover=None, force=False, now=None):
    """force: the controller releasing someone else's lease; only once it is stale."""
    d = lease_dir or default_dir()
    h = read_holder(d)
    if h is None:
        raise LeaseError("no lease at %s" % d)
    if h.get("owner") != owner:
        if not force:
            raise LeaseError("lease %s; not yours (%r)" % (_describe(h), owner))
        if not is_stale(h, d, now or _now()):
            raise LeaseError("lease %s is not stale; --force releases only an expired "
                             "lease (the holder releases its own)" % _describe(h))
    (recover or default_recover)()       # a failure leaves the lease in place
    _remove(d)


def _restore(tomb, d, log):
    """Put the old holder's lease back; if that fails, say so loudly (the lease is
    then gone from its place and the game may still be patched)."""
    try:
        os.rename(tomb, d)
    except OSError as e:
        log("LEASE LOST: could not restore the old lease from %s to %s (%s); restore it "
            "by hand (rename the directory back) before anyone acquires" % (tomb, d, e))


def _break(d, recover, log, force, now):
    if not force:
        raise LeaseError("breaking a lease needs --force (the controller's call)")
    judged = read_holder(d)
    if judged is None:
        raise LeaseError("no lease at %s" % d)
    if not is_stale(judged, d, now):
        raise LeaseHeld("lease %s is not stale (expiry + %d min, not reached)"
                        % (_describe(judged), GRACE_MINUTES))
    tomb = "%s.broken.%d.%d" % (d, os.getpid(), time.monotonic_ns())
    try:
        os.rename(d, tomb)                   # exactly one breaker wins
    except OSError:
        raise LeaseError("lease at %s was released or broken by someone else" % d)
    try:
        if read_holder(tomb) != judged:      # replaced between the look and the claim
            raise LeaseHeld("lease changed while breaking it")
        # Hold the lease ourselves while recover runs: nobody acquires under it.
        _claim(d, {"owner": "breaker", "pid": os.getpid(), "task": "break stale lease",
                   "expect_minutes": GRACE_MINUTES, "acquired_utc": _stamp(now)})
    except BaseException:
        _restore(tomb, d, log)
        raise
    try:
        recover()
    except BaseException:
        try:
            _remove(d)
        finally:
            _restore(tomb, d, log)           # still the old holder's: game may be patched
        raise
    _remove(d)
    shutil.rmtree(tomb, ignore_errors=True)
    log("lease: broke stale lease %s" % _describe(judged))


def break_stale(lease_dir=None, recover=None, log=None, force=False, now=None):
    d = lease_dir or default_dir()
    _break(d, recover or default_recover, log or default_log(d), force, now or _now())


def default_log(d):
    def log(msg):
        line = "%s %s" % (_stamp(_now()), msg)
        print(line, file=sys.stderr)
        try:
            with open(d + ".log", "a", encoding="utf-8") as f:
                f.write(line + "\n")
        except OSError:
            pass
    return log


def foreign_holder_warning(lease_dir=None, env=None):
    """For the unguarded recovery commands: a message when someone else holds the lease."""
    env = os.environ if env is None else env
    if env.get("KSPS_LEASE_NOWARN"):      # set by default_recover: the lease's own recover
        return None
    h = read_holder(lease_dir or default_dir(env))
    if h is None or h.get("owner") == env.get(ENV_OWNER):
        return None
    return ("warning: the live game lease is %s; recovering now undoes that holder's "
            "pins and taps" % _describe(h))


def warn_foreign_holder():
    w = foreign_holder_warning()
    if w:
        print(w, file=sys.stderr)


def require(tool, lease_dir=None, env=None):
    """Guard for the tools that attach to, or send input to, the live game."""
    env = os.environ if env is None else env
    d = lease_dir or default_dir(env)
    h = read_holder(d)
    if h is None:
        raise LeaseError("%s: the live game needs the lease: python3 lease.py acquire "
                         "--owner NAME, then export %s=NAME" % (tool, ENV_OWNER))
    me = env.get(ENV_OWNER)
    if not me or h.get("owner") != me:
        raise LeaseError("%s: live game lease %s; %s is %r, so this process may not use "
                         "the game" % (tool, _describe(h), ENV_OWNER, me))


def guard(tool):
    """require(), as an exit with the message for a command-line tool."""
    try:
        require(tool)
    except LeaseError as e:
        sys.exit(str(e))


@contextlib.contextmanager
def leased(owner, task="", minutes=30, lease_dir=None, recover=None, pid=None):
    """Acquire, and release (recover first) on exit, error, SIGINT, SIGTERM."""
    state = {"acquiring": True, "pending": None}

    def on_signal(signum, frame):
        if state["acquiring"]:   # defer until got is set: no window with the lease held
            state["pending"] = signum
            return
        sys.exit(128 + signum)
    old = {}
    try:                       # handlers first: no gap with the lease held and no handler
        for s in (signal.SIGINT, signal.SIGTERM):
            old[s] = signal.signal(s, on_signal)
    except ValueError:         # not the main thread: no signal handling, still released
        pass
    got = False
    try:
        acquire(owner, task=task, minutes=minutes, pid=pid, lease_dir=lease_dir)
        got = True
        state["acquiring"] = False
        if state["pending"]:
            sys.exit(128 + state["pending"])
        yield
    finally:
        try:
            if got:
                release(owner, lease_dir=lease_dir, recover=recover)
        finally:
            for s, h in old.items():
                signal.signal(s, h)


def main(argv=None, env=None, recover=None):
    env = os.environ if env is None else env
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("acquire")
    a.add_argument("--owner", required=True)
    a.add_argument("--task", default="")
    a.add_argument("--note", default="")
    a.add_argument("--minutes", type=int, default=30)
    a.add_argument("--pid", type=int, default=None,
                   help="optional long-lived pid of this machine; a live pid blocks a break")
    a.add_argument("--writes", action="store_true",
                   help="the task writes what a restart does not undo: gamectl --backup first")
    a.add_argument("--break-stale", action="store_true",
                   help="break an expired lease first (needs --force)")
    a.add_argument("--force", action="store_true")
    n = sub.add_parser("renew")
    n.add_argument("--owner", required=True)
    r = sub.add_parser("release")
    r.add_argument("--owner", default=None)
    r.add_argument("--force", action="store_true")
    sub.add_parser("status")
    b = sub.add_parser("break-stale")
    b.add_argument("--force", action="store_true", help="the controller's decision")
    args = ap.parse_args(argv)
    d = default_dir(env)
    try:
        if args.cmd == "acquire":
            acquire(args.owner, args.task, args.minutes, args.note, args.pid, d,
                    break_stale=args.break_stale, force=args.force, recover=recover,
                    writes=args.writes)
            print("lease acquired at %s\nexport %s=%s" % (d, ENV_OWNER, args.owner))
        elif args.cmd == "renew":
            renew(args.owner, d)
            print("lease renewed")
        elif args.cmd == "release":
            if not args.owner and not args.force:
                sys.exit("release needs --owner NAME (or --force)")
            release(args.owner, d, recover=recover, force=args.force)
            print("lease released (game recovered)")
        elif args.cmd == "status":
            h = read_holder(d)
            if h is None:
                print("free")
            else:
                print("%s%s" % (_describe(h), "; EXPIRED (breakable with --force)"
                                if is_stale(h, d, _now()) else ""))
        else:
            break_stale(d, recover=recover, force=args.force)
    except (LeaseError, OSError) as e:
        print("lease: %s" % e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
