#!/usr/bin/env python3
"""One owner at a time for the live game: a lease directory the attaching tools check.

    python3 lease.py acquire --owner NAME [--task T] [--minutes N] [--pid PID]
    export KSP_LEASE_OWNER=NAME            # acquire prints this line
    ... gamectl / snap_real / coverage_real / drive_real / tap_real ...
    python3 lease.py release --owner NAME  # runs gamectl --recover, then frees it
    python3 lease.py status
    python3 lease.py break-stale           # holder pid dead: recover, remove, log

The lock is the directory <main checkout>/captures/live.lease (KSP_LEASE_DIR
overrides): mkdir succeeds for exactly one caller. holder.json inside has
owner, pid (the process whose death makes the lease stale; default the
caller's parent, normally the shell), task, acquired_utc, expect_minutes.

Tools call require(): without the lease, held by KSP_LEASE_OWNER, they exit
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
import signal
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
HOLDER = "holder.json"
ENV_OWNER = "KSP_LEASE_OWNER"
ENV_DIR = "KSP_LEASE_DIR"


class LeaseError(RuntimeError):
    pass


class LeaseHeld(LeaseError):
    pass


def default_dir(env=None):
    env = os.environ if env is None else env
    if env.get(ENV_DIR):
        return env[ENV_DIR]
    import dataroot
    root = dataroot.main_checkout() or dataroot.REPO
    return os.path.join(root, "captures", "live.lease")


def pid_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def read_holder(d):
    try:
        with open(os.path.join(d, HOLDER), encoding="utf-8") as f:
            return json.load(f)
    except FileNotFoundError:
        return {} if os.path.isdir(d) else None
    except ValueError:
        return {"owner": "?"}          # directory present, holder unreadable


def _describe(h):
    return "held by %r (pid %s, task %r, since %s)" % (
        h.get("owner"), h.get("pid"), h.get("task"), h.get("acquired_utc"))


def default_recover():
    """gamectl --recover, in a fresh process (a clean tracer). Nothing to undo
    when the game is not running."""
    import tap_real
    if not tap_real.find_pid():
        return
    r = subprocess.run([sys.executable, os.path.join(HERE, "gamectl.py"), "--recover"])
    if r.returncode:
        raise LeaseError("gamectl --recover failed (exit %d); lease kept" % r.returncode)


def _remove(d):
    try:
        os.remove(os.path.join(d, HOLDER))
    except FileNotFoundError:
        pass
    os.rmdir(d)


def acquire(owner, task="", minutes=30, note="", pid=None, lease_dir=None,
            break_stale=False, recover=None, log=None):
    d = lease_dir or default_dir()
    pid = os.getppid() if pid is None else pid
    os.makedirs(os.path.dirname(d), exist_ok=True)
    try:
        os.mkdir(d)
    except FileExistsError:
        h = read_holder(d) or {}
        if break_stale:
            do_break_stale(d, recover or default_recover, log or _log)
            return acquire(owner, task, minutes, note, pid, d)
        raise LeaseHeld("live game lease %s" % _describe(h))
    holder = {"owner": owner, "pid": pid, "task": task, "note": note,
              "expect_minutes": minutes,
              "acquired_utc": datetime.datetime.now(datetime.timezone.utc)
              .strftime("%Y-%m-%dT%H:%M:%SZ")}
    try:
        with open(os.path.join(d, HOLDER), "w", encoding="utf-8") as f:
            json.dump(holder, f)
    except BaseException:
        os.rmdir(d)
        raise
    return holder


def release(owner, lease_dir=None, recover=None, force=False):
    d = lease_dir or default_dir()
    h = read_holder(d)
    if h is None:
        raise LeaseError("no lease at %s" % d)
    if not force and h.get("owner") != owner:
        raise LeaseError("lease %s; not yours (%r)" % (_describe(h), owner))
    (recover or default_recover)()       # a failure leaves the lease in place
    _remove(d)


def do_break_stale(d, recover, log):
    h = read_holder(d)
    if h is None:
        raise LeaseError("no lease at %s" % d)
    pid = h.get("pid")
    if isinstance(pid, int) and pid_alive(pid):
        raise LeaseHeld("lease %s: pid is alive, not stale" % _describe(h))
    recover()
    _remove(d)
    log("lease: broke stale lease %s (pid not running)" % _describe(h))


def break_stale(lease_dir=None, recover=None, log=None):
    do_break_stale(lease_dir or default_dir(), recover or default_recover,
                   log or _log)


def _log(msg):
    print(msg, file=sys.stderr)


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
    acquire(owner, task=task, minutes=minutes, pid=pid, lease_dir=lease_dir)

    def on_signal(signum, frame):
        sys.exit(128 + signum)
    old = {s: signal.signal(s, on_signal) for s in (signal.SIGINT, signal.SIGTERM)}
    try:
        yield
    finally:
        for s, h in old.items():
            signal.signal(s, h)
        release(owner, lease_dir=lease_dir, recover=recover)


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
                   help="process whose death marks the lease stale (default: parent)")
    a.add_argument("--break-stale", action="store_true")
    r = sub.add_parser("release")
    r.add_argument("--owner", default=None)
    r.add_argument("--force", action="store_true")
    sub.add_parser("status")
    sub.add_parser("break-stale")
    args = ap.parse_args(argv)
    d = default_dir(env)
    try:
        if args.cmd == "acquire":
            acquire(args.owner, args.task, args.minutes, args.note, args.pid, d,
                    break_stale=args.break_stale, recover=recover)
            print("lease acquired at %s\nexport %s=%s" % (d, ENV_OWNER, args.owner))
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
                alive = pid_alive(h["pid"]) if isinstance(h.get("pid"), int) else False
                print("%s%s" % (_describe(h), "" if alive else "; pid not running: stale"))
        else:
            break_stale(d, recover=recover)
    except LeaseError as e:
        print("lease: %s" % e, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
