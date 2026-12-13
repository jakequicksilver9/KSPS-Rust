#!/usr/bin/env python3
"""Hold the real ksps.exe at every frame boundary, and write to its memory.

    python3 /mnt/c/Projs/KSPS/tools/compare/gamectl.py --selftest [--frames N]
    python3 /mnt/c/Projs/KSPS/tools/compare/gamectl.py --recover

    from gamectl import Game
    g = Game(); g.attach(); g.set_fixed_step(True)
    for _ in range(600):
        frame = g.step()            # the game is now held at a frame boundary
        data = g.read(addr, size)   # every thread is stopped while you read
    g.detach()

The frame boundary is a software breakpoint (0xCC) on the frame-begin
function FUN_005f7a10, which increments the frame counter G_FRAME. Each
step() lets the game run until one of its threads hits it, stops every other
thread, puts the original byte back, single-steps the trapping thread over the
instruction, re-inserts the breakpoint and returns with the game held. The
caller sees G_FRAME before this frame's increment, with the previous frame's
simulation finished and this frame's render not begun.

The ptrace side runs in a helper process (`--tracer PID`, started by
attach()), so that a `kill -9` of the caller still gets the breakpoint
removed: the helper sees its command pipe close and detaches cleanly. If the
helper itself dies, the caller removes the byte. If both die at once, the
game's next frame hits the int3 with no tracer and Wine's crash handler takes
the game (measured: it has to be restarted); `--recover` takes the byte out of
a game that has not reached that point yet. Reads and writes go through /proc/<pid>/mem from the caller.

Every change made here is undone by restarting the game: the breakpoint byte
and the fixed-step bit live in the process's memory only. Anything a restart
does not undo is backed up first (backup_profile()).

Python 3 standard library plus ctypes. Root inside WSL. See REAL_TAP.md,
"Stepping and writing".
"""

import argparse
import atexit
import ctypes
import errno
import os
import shutil
import signal
import struct
import subprocess
import sys
import time
import traceback

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import lease     # noqa: E402
import tap_real  # noqa: E402

G_FRAME = tap_real.G_FRAME
G_DT = tap_real.G_DT
G_FIXED = 0x71C088          # bit 0: FUN_00577840 steps the clock by 1/60, not its argument
BP_ADDR = 0x5F7A10          # FUN_005f7a10, frame begin: mov ecx,[G_FRAME] (8b 0d ...)
BP_ORIG = int(tap_real.CODE_SIGNATURES[BP_ADDR][:2], 16)
W_CLOCK = 0x949840          # the wave clock, += G_DT per wave tick (FUN_005bb5d0)
# The rider's idle timer, player + 0x18e0 (float, seconds): += the step unless
# the byte player + 0x1001 is set; at 180.0 (0x669f78) in a free surf FUN_004cc400 zeroes
# it and opens the pause menu (REAL_TAP.md, "Stepping and writing").
P_IDLE = 0x18E0
STALL_S = 5.0

WINE_PREFIX = "/root/kspswine"
BACKUP_ROOT = "/root/kspswine-backups"
GAME_DIR = WINE_PREFIX + "/drive_c/Program Files/Aspyr/Kelly Slater's Pro Surfer/Game"

# --- ptrace (x86-64 tracer; a 32-bit tracee's eip comes back in rip) ---------
PTRACE_CONT, PTRACE_SINGLESTEP = 7, 9
PTRACE_GETREGS, PTRACE_SETREGS, PTRACE_DETACH = 12, 13, 17
PTRACE_GETEVENTMSG, PTRACE_SEIZE, PTRACE_INTERRUPT = 0x4201, 0x4206, 0x4207
PTRACE_O_TRACECLONE = 0x08
PTRACE_EVENT_CLONE = 3
WALL = 0x40000000
RIP = 16                    # index of rip in struct user_regs_struct

_libc = ctypes.CDLL(None, use_errno=True)
_libc.ptrace.argtypes = [ctypes.c_long, ctypes.c_int, ctypes.c_void_p, ctypes.c_void_p]
_libc.ptrace.restype = ctypes.c_long
Regs = ctypes.c_ulonglong * 27


def ptrace(req, tid, addr=0, data=0):
    if _libc.ptrace(req, tid, addr, data) == -1:
        e = ctypes.get_errno()
        raise OSError(e, "ptrace(%#x, %d): %s" % (req, tid, os.strerror(e)))


class GameGone(Exception):
    pass


class GameStalled(Exception):
    pass


def check_build(p):
    """tap_real.check_build, except that a breakpoint we left at BP_ADDR is
    allowed for (it is the only byte that differs)."""
    bad = tap_real.check_build(p)
    if bad and p.read(BP_ADDR, 1)[0] == 0xCC:
        sig = tap_real.CODE_SIGNATURES[BP_ADDR]
        if p.read(BP_ADDR + 1, len(sig) // 2 - 1).hex() == sig[2:]:
            saved = tap_real.CODE_SIGNATURES
            tap_real.CODE_SIGNATURES = {a: s for a, s in saved.items() if a != BP_ADDR}
            try:
                bad = tap_real.check_build(p)
            finally:
                tap_real.CODE_SIGNATURES = saved
    return bad


def one_pid(pid):
    pids = [pid] if pid else tap_real.find_pid()
    if not pids:
        raise GameGone("ksps.exe is not running")
    if len(pids) > 1:
        raise RuntimeError("several ksps.exe processes: %s; pass a pid" % pids)
    return pids[0]


class Tracer:
    """The ptrace side. Runs in the helper process. state[tid] is None while
    the thread runs, else the signal to hand it when it is resumed (0 = none)."""

    def __init__(self, pid):
        self.pid = pid
        self.mem = open("/proc/%d/mem" % pid, "r+b", 0)
        self.state = {}
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGCHLD})

    def poke(self, addr, b):
        self.mem.seek(addr)
        self.mem.write(bytes([b]))

    def peek(self, addr):
        self.mem.seek(addr)
        return self.mem.read(1)[0]

    def rip(self, tid, new=None):
        r = Regs()
        ptrace(PTRACE_GETREGS, tid, 0, ctypes.addressof(r))
        if new is not None:
            r[RIP] = new
            ptrace(PTRACE_SETREGS, tid, 0, ctypes.addressof(r))
        return r[RIP]

    def seize_all(self):
        while True:
            try:
                tids = [int(t) for t in os.listdir("/proc/%d/task" % self.pid)]
            except OSError:
                raise GameGone("process %d is gone" % self.pid)
            new = [t for t in tids if t not in self.state]
            if not new:
                return
            for t in new:
                try:
                    ptrace(PTRACE_SEIZE, t, 0, PTRACE_O_TRACECLONE)
                except OSError as e:
                    if e.errno == errno.ESRCH:
                        continue
                    if not self.state:
                        raise
                    # EPERM on a thread a traced thread just cloned: it is
                    # already ours, and its first stop is on its way.
                self.state[t] = None

    def wait(self, deadline):
        """One stop/exit from any tracee: (tid, kind) with kind 'bp', 'step',
        'stop', 'exit'; None at the deadline."""
        while True:
            try:
                tid, st = os.waitpid(-1, os.WNOHANG | WALL)
            except ChildProcessError:
                raise GameGone("no threads left")
            if tid == 0:
                left = deadline - time.monotonic()
                if left <= 0:
                    return None
                signal.sigtimedwait({signal.SIGCHLD}, min(left, 0.5))
                continue
            if os.WIFEXITED(st) or os.WIFSIGNALED(st):
                self.state.pop(tid, None)
                if not self.state:
                    raise GameGone("every thread exited")
                return tid, "exit"
            sig, event = os.WSTOPSIG(st), st >> 16
            self.state[tid] = 0
            if event == PTRACE_EVENT_CLONE:
                msg = ctypes.c_ulong()
                ptrace(PTRACE_GETEVENTMSG, tid, 0, ctypes.addressof(msg))
                self.state.setdefault(msg.value, None)
                return tid, "stop"
            if event:                        # PTRACE_EVENT_STOP: interrupt, group
                return tid, "stop"           # stop, or a new thread's first stop
            if sig == signal.SIGTRAP:
                eip = self.rip(tid)
                if eip == BP_ADDR + 1 and self.peek(BP_ADDR) == 0xCC:
                    # Back onto the instruction at once: a thread left at
                    # BP_ADDR+1 would run the middle of `mov ecx,[G_FRAME]`.
                    self.rip(tid, BP_ADDR)
                    return tid, "bp"
                return tid, "step"
            self.state[tid] = sig            # a real signal: hand it on at resume
            return tid, "stop"

    def resume(self, tid):
        sig, self.state[tid] = self.state[tid], None
        try:
            ptrace(PTRACE_CONT, tid, 0, sig)
        except OSError as e:
            if e.errno != errno.ESRCH:
                raise

    def stop_all(self, deadline):
        """Interrupt every running thread and wait until all are stopped. A
        thread that hits the breakpoint meanwhile is rewound to it."""
        for t, s in list(self.state.items()):
            if s is None:
                try:
                    ptrace(PTRACE_INTERRUPT, t)
                except OSError as e:
                    if e.errno != errno.ESRCH:
                        raise
        while any(s is None for s in self.state.values()):
            ev = self.wait(deadline)
            if ev is None:
                raise GameStalled("threads did not stop: %s" %
                                  [t for t, s in self.state.items() if s is None])
            tid, kind = ev
            if kind == "step":
                self.state[tid] = signal.SIGTRAP   # not ours: hand it on

    def step(self):
        """Run to the next breakpoint hit and hold the game there."""
        for t, s in list(self.state.items()):
            if s is not None:
                self.resume(t)
        deadline = time.monotonic() + STALL_S
        while True:
            ev = self.wait(deadline)
            if ev is None:
                self.stop_all(time.monotonic() + STALL_S)
                raise GameStalled("no frame in %.0f s" % STALL_S)
            tid, kind = ev
            if kind == "bp":
                break                        # wait() has put eip back on BP_ADDR
            if kind in ("stop", "step"):
                if kind == "step":
                    self.state[tid] = signal.SIGTRAP   # not ours
                self.resume(tid)
        if os.environ.get("GAMECTL_FAULT") == "after-trap":
            raise RuntimeError("GAMECTL_FAULT=after-trap (test hook)")
        self.stop_all(time.monotonic() + STALL_S)
        # Over the instruction with the original byte in, then the trap back.
        self.poke(BP_ADDR, BP_ORIG)
        pending = 0
        ptrace(PTRACE_SINGLESTEP, tid, 0, 0)
        while True:
            ev = self.wait(time.monotonic() + STALL_S)
            if ev is None:
                # The breakpoint is out and the thread is somewhere in the
                # step: not a state to carry on from. The helper detaches.
                raise RuntimeError("single step did not return in %.0f s" % STALL_S)
            t, kind = ev
            if t != tid:
                continue                     # every other thread is stopped already
            if kind == "exit":
                raise GameGone("the frame thread exited")
            if kind == "step" and self.rip(tid) != BP_ADDR:
                break
            # A signal arrived before the step: keep it for the resume, step again.
            pending = self.state[tid] or pending
            ptrace(PTRACE_SINGLESTEP, tid, 0, 0)
        self.state[tid] = pending
        self.poke(BP_ADDR, 0xCC)

    def detach(self):
        try:
            self.stop_all(time.monotonic() + STALL_S)
        finally:
            if self.peek(BP_ADDR) == 0xCC:
                # A stopped thread just past our int3 goes back onto it first.
                for t, s in self.state.items():
                    try:
                        if s is not None and self.rip(t) == BP_ADDR + 1:
                            self.rip(t, BP_ADDR)
                    except OSError:
                        pass
                self.poke(BP_ADDR, BP_ORIG)
            for t, s in list(self.state.items()):
                try:
                    ptrace(PTRACE_DETACH, t, 0, s or 0)
                except OSError:
                    pass
            self.state.clear()


def tracer_main(pid):
    """The helper: one command per line on stdin, one reply per line."""
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    tr = Tracer(pid)
    out = sys.stdout
    try:
        tr.seize_all()
        tr.poke(BP_ADDR, 0xCC)
        out.write("ready %d\n" % len(tr.state))
        out.flush()
        for line in sys.stdin:
            cmd = line.strip()
            if cmd == "detach":
                break
            # SIGTERM waits until the step is done, so it never lands between
            # a trap and the state the step leaves behind.
            signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM})
            try:
                tr.step()
                reply = "ok %d" % len(tr.state)
            except GameGone as e:
                reply = "gone %s" % e
            except GameStalled as e:
                reply = "stalled %s" % e
            except Exception as e:           # anything else: report, then let go
                traceback.print_exc()
                reply = "error %s" % e
            finally:
                signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGTERM})
            try:
                out.write(reply + "\n")
                out.flush()
            except BrokenPipeError:
                break                        # the caller is gone: let go
            if not reply.startswith(("ok", "stalled")):
                break
    except Exception:
        traceback.print_exc()
    finally:
        try:
            tr.detach()
        except (GameGone, OSError):
            pass
        os._exit(0)                          # nothing left to flush to a dead pipe


class Game:
    def __init__(self):
        self.pid = None
        self.helper = None
        self.mem = None
        self.original = None
        self.fixed_orig = None
        self.threads = 0
        self.old_handlers = {}
        # Callables detach() runs first, with /proc/<pid>/mem still open (a
        # signal goes through detach() too). The game is held then unless the
        # tracer died (self.held False): hooks must not patch code otherwise.
        self.on_detach = []
        # True while the game is held at a stop: after a step() whose reply
        # was ok or stalled (the helper holds it after a stall); False before
        # the first step, while a step runs, and once the tracer is gone.
        self.held = False
        self.stepping = False
        self.pending_signal = None

    def attach(self, pid=None):
        lease.require("gamectl")          # before anything is touched
        pid = one_pid(pid)
        p = tap_real.Proc(pid)
        bad = tap_real.check_build(p)
        if bad:
            if check_build(p) is None:
                raise RuntimeError("a breakpoint is already at %#x: another gamectl is "
                                   "attached, or run gamectl.py --recover" % BP_ADDR)
            raise RuntimeError("not the analysed build (%s)" % bad)
        self.pid = pid
        self.mem = open("/proc/%d/mem" % pid, "r+b", 0)
        self.original = self.read(BP_ADDR, 1)[0]
        self.helper = subprocess.Popen(
            [sys.executable, os.path.abspath(__file__), "--tracer", str(pid)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, universal_newlines=True,
            bufsize=1, start_new_session=True)
        reply = self.helper.stdout.readline()
        if not reply.startswith("ready"):
            self.detach()
            raise RuntimeError("tracer failed to attach: %r" % reply)
        self.threads = int(reply.split()[1])
        atexit.register(self.detach)
        self.old_handlers = {s: signal.signal(s, self._on_signal)
                             for s in (signal.SIGINT, signal.SIGTERM)}
        return self

    def _on_signal(self, signum, frame):
        if self.stepping:
            # Mid-step the game runs: let the step end (the helper finishes
            # it within STALL_S and holds the game), then detach held.
            self.pending_signal = signum
            return
        self.detach()
        sys.exit(128 + signum)

    def step(self):
        """Run the game to the next frame boundary and hold it there. Returns
        G_FRAME (not yet incremented for the frame about to render)."""
        self.held = False
        self.stepping = True
        try:
            self.helper.stdin.write("step\n")
            reply = self.helper.stdout.readline()
        except OSError:
            reply = ""
        finally:
            self.stepping = False
        word = reply.split(" ", 1)[0].strip()
        # "stalled" holds the game, unless the threads themselves did not stop
        self.held = word == "ok" or (word == "stalled" and "did not stop" not in reply)
        if self.pending_signal is not None:
            sig, self.pending_signal = self.pending_signal, None
            self.detach()
            sys.exit(128 + sig)
        if not reply:
            self._unbreak()
            if not os.path.exists("/proc/%d" % self.pid):
                raise GameGone("ksps.exe exited")
            raise RuntimeError("the tracer died; breakpoint removed")
        word, _, rest = reply.strip().partition(" ")
        if word == "gone":
            raise GameGone(rest)
        if word == "stalled":
            raise GameStalled(rest)
        if word != "ok":
            raise RuntimeError("tracer: %s" % reply.strip())
        self.threads = int(rest)
        return self.frame()

    def read(self, addr, size):
        self.mem.seek(addr)
        b = self.mem.read(size)
        if len(b) != size:
            raise OSError("short read at %#x" % addr)
        return b

    def write(self, addr, data):
        if addr <= BP_ADDR < addr + len(data):
            raise ValueError("the write covers the breakpoint at %#x" % BP_ADDR)
        self.mem.seek(addr)
        self.mem.write(bytes(data))

    def frame(self):
        return struct.unpack("<I", self.read(G_FRAME, 4))[0]

    def set_fixed_step(self, on):
        b = self.read(G_FIXED, 1)[0]
        if self.fixed_orig is None:
            self.fixed_orig = b
        self.write(G_FIXED, bytes([(b | 1) if on else (b & ~1)]))

    def _unbreak(self):
        try:
            if self.read(BP_ADDR, 1)[0] == 0xCC:
                self.mem.seek(BP_ADDR)
                self.mem.write(bytes([self.original]))
        except OSError:
            pass

    def detach(self):
        """Remove the breakpoint, put the fixed-step bit back as it was, let
        the game go. Safe to call twice."""
        hooks, self.on_detach = self.on_detach, []
        if self.mem is not None:
            for h in reversed(hooks):
                try:
                    h()
                except Exception as e:   # never let a hook keep the game stopped
                    print("gamectl: detach hook %r: %s" % (h, e), file=sys.stderr)
        if self.helper is not None:
            try:
                self.helper.stdin.write("detach\n")
                self.helper.stdin.close()
            except OSError:
                pass
            try:
                self.helper.wait(10)
            except subprocess.TimeoutExpired:
                self.helper.kill()
            self.helper = None
        self.held = False
        if self.mem is not None:
            self._unbreak()
            if self.fixed_orig is not None:
                try:
                    self.mem.seek(G_FIXED)
                    self.mem.write(bytes([self.fixed_orig]))
                except OSError:
                    pass
            self.mem.close()
            self.mem = None
        atexit.unregister(self.detach)
        for s, h in self.old_handlers.items():
            signal.signal(s, h)
        self.old_handlers = {}


def backup_profile():
    """Copy what a restart of the game does not undo -- the save folders,
    config.cfg and the prefix's *.reg (the profile and key bindings live in
    the registry) -- to /root/kspswine-backups/<YYYYMMDD-HHMMSS>/."""
    dest = os.path.join(BACKUP_ROOT, time.strftime("%Y%m%d-%H%M%S"))
    os.makedirs(dest)
    for name in sorted(os.listdir(WINE_PREFIX)):
        if name.endswith(".reg"):
            shutil.copy2(os.path.join(WINE_PREFIX, name), dest)
    for src, name in ((GAME_DIR + "/savegame", "savegame"),
                      (WINE_PREFIX + "/drive_c/users/root/Saved Games", "Saved Games")):
        if os.path.isdir(src):
            shutil.copytree(src, os.path.join(dest, name))
    if os.path.exists(GAME_DIR + "/config.cfg"):
        shutil.copy2(GAME_DIR + "/config.cfg", dest)
    return dest


def recover(pid=None):
    """After both gamectl processes died: take the breakpoint out (and the
    fixed-step bit, coverage_real's step pin and snap_real's query tap) of a
    game that is still running."""
    pid = one_pid(pid)
    p = tap_real.Proc(pid)
    bad = check_build(p)
    if bad:
        sys.exit("not the analysed build (%s)" % bad)
    with open("/proc/%d/status" % pid) as f:
        tracer = [ln.split()[1] for ln in f if ln.startswith("TracerPid")][0]
    if tracer != "0":
        sys.exit("ksps.exe is traced by pid %s; stop that first" % tracer)
    tr = Tracer(pid)
    tr.seize_all()
    had, fixed, unpinned, untapped = recover_held(tr)
    os.kill(pid, signal.SIGCONT)  # in case a group stop was left behind
    print("byte at %#x was %02x, now %02x; fixed-step byte %#x was %02x, now %02x; "
          "%d threads released; step pin: %d patch(es) undone; query tap: %d undone"
          % (BP_ADDR, had, p.read(BP_ADDR, 1)[0], G_FIXED, fixed, p.read(G_FIXED, 1)[0],
             len(os.listdir("/proc/%d/task" % pid)), unpinned, untapped))


def recover_held(tr):
    """recover() after the seize: stop every thread first, so that no code is
    patched under a running thread, then undo the fixed-step bit, the step pin,
    the query tap and the trick hooks (counted with the tap), and let go (tr.detach() takes the breakpoint out).
    Returns (breakpoint byte, fixed-step byte, pin patches undone, tap undone)."""
    try:
        tr.stop_all(time.monotonic() + STALL_S)
    except GameStalled:
        # Some thread would not stop: write nothing, but do not leave the
        # int3 in place either. detach() restores the breakpoint byte and
        # lets every thread go even when its own stop_all stalls again.
        try:
            tr.detach()
        except GameStalled:
            pass
        raise
    had = tr.peek(BP_ADDR)
    fixed = tr.peek(G_FIXED)
    if fixed & 1:                 # left on by the killed run; live play has it clear
        tr.mem.seek(G_FIXED)
        tr.mem.write(bytes([fixed & ~1]))
    import coverage_real          # the step pin a killed coverage/repeat run left
    import snap_real              # the query tap a killed recorder left
    import trickhook              # the trick hooks a killed tricks10 run left
    view = Game()
    view.mem = tr.mem
    view.held = True
    unpinned = coverage_real.unpin_h(view)
    untapped = snap_real.untap_query(view)
    untapped += trickhook.unhook(view)
    tr.detach()                   # stops every thread, restores the byte, lets go
    return had, fixed, unpinned, untapped


def f32(b):
    return struct.unpack("<f", b)[0]


def f32round(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def all_held(pid):
    """Every thread of pid in a tracing stop ('t')?"""
    for t in os.listdir("/proc/%d/task" % pid):
        try:
            with open("/proc/%d/task/%s/stat" % (pid, t)) as f:
                if f.read().rsplit(")", 1)[1].split()[0] != "t":
                    return False
        except OSError:
            pass
    return True


def selftest(frames):
    g = Game().attach()
    p = tap_real.Proc(g.pid)
    orig = g.original
    g.set_fixed_step(True)
    n_frame = n_dt = n_wave = n_held = n_held_of = resets = 0
    first = []
    prev = g.step()
    pclock = f32(g.read(W_CLOCK, 4))
    t0 = time.monotonic()
    for i in range(frames):
        # No keys are pressed here, so keep the idle pause away (a write the
        # next restart undoes, and one that exercises write()).
        pl = tap_real.player_ptr(p, None)
        if pl:
            g.write(pl + P_IDLE, b"\0\0\0\0")
        fr = g.step()
        dt = f32(g.read(G_DT, 4))
        clock = f32(g.read(W_CLOCK, 4))
        ok_f = fr == prev + 1
        ok_d = abs(dt - 1.0 / 60) <= 1e-6
        ok_w = clock == f32round(pclock + dt)
        if clock == 0.0 and pclock != 0.0:
            resets += 1          # a new wave: FUN_005bafc0 sets the clock to 0
            ok_w = True
        n_frame += ok_f
        n_dt += ok_d
        n_wave += ok_w
        if i % 500 == 0:
            n_held_of += 1
            n_held += all_held(g.pid)
        if not (ok_f and ok_d and ok_w) and len(first) < 8:
            pl = tap_real.player_ptr(p, None)
            state = struct.unpack("<I", g.read(pl + tap_real.P_STATE, 4))[0] if pl else -1
            first.append((i, prev, fr, dt, pclock, clock, state))
        prev, pclock = fr, clock
    wall = time.monotonic() - t0
    g.detach()
    byte = p.read(BP_ADDR, 1)[0]
    f0 = last = p.u32(G_FRAME)
    rises = 0
    for _ in range(4):
        time.sleep(0.5)
        f = p.u32(G_FRAME)
        rises += f > last
        last = f
    res = [
        ("frame counter +1 per step", n_frame, frames),
        ("G_DT == 1/60 (+-1e-6) with fixed step on", n_dt, frames),
        ("wave clock %#x advanced by exactly G_DT (float32 add), or was set to 0 by a new "
         "wave (%d times)" % (W_CLOCK, resets), n_wave, frames),
        ("every thread in a tracing stop while held (sampled every 500 steps)",
         n_held, n_held_of),
        ("byte at %#x after detach is %02x, original %02x" % (BP_ADDR, byte, orig),
         int(byte == orig), 1),
        ("frame counter rose unaided in each 0.5 s of 2 s after detach (%d -> %d)" % (f0, last),
         rises, 4),
    ]
    print("%d steps in %.1f s wall (%.1f steps/s), %d threads" %
          (frames, wall, frames / wall if wall else 0, g.threads))
    bad = 0
    for what, ok, n in res:
        print("%s %d/%d  %s" % ("PASS" if ok == n else "FAIL", ok, n, what))
        bad += ok != n
    for i, a, b, dt, c0, c1, st in first:
        print("  step %d: frame %d -> %d, dt %.9g, wave clock %.9g -> %.9g, rider state %#x"
              % (i, a, b, dt, c0, c1, st))
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--selftest", action="store_true",
                    help="step the live game --frames times and check every frame")
    ap.add_argument("--frames", type=int, default=2000)
    ap.add_argument("--recover", action="store_true",
                    help="remove a breakpoint (and step pin) left behind by a killed gamectl")
    ap.add_argument("--backup", action="store_true",
                    help="back up the profile (save files, *.reg) and print where")
    ap.add_argument("--pid", type=int, default=None)
    ap.add_argument("--tracer", type=int, metavar="PID", help=argparse.SUPPRESS)
    a = ap.parse_args()
    if a.tracer:
        tracer_main(a.tracer)
    elif a.selftest:
        sys.exit(selftest(a.frames))
    elif a.recover:
        lease.warn_foreign_holder()
        recover(a.pid)
    elif a.backup:
        print(backup_profile())
    else:
        ap.print_help()


if __name__ == "__main__":
    main()
