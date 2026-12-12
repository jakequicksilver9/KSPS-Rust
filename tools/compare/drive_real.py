#!/usr/bin/env python3
"""Key injector and menu driver for the real ksps.exe under Wine (WSLg).

Runs *inside WSL* as root. Python 3 standard library + ctypes against libX11
and libXtst (both present in the distro because Wine pulls them in).

    python3 drive_real.py probe                 # windows, focus, XTest version
    python3 drive_real.py snap OUT.png          # one frame of the game window
    python3 drive_real.py key RETURN [--hold 0.15] [--times N] [--gap 0.4]
    python3 drive_real.py seq "RETURN RETURN DOWN*2 RETURN" [--gap 0.6]
    python3 drive_real.py --to-freesurf         # title screen -> free surf at Bells

Key names are X keysym names (Return, Up, KP_0, w, ...), case-insensitive for
the common ones; see KEYSYMS. Keys are sent with XTEST (XTestFakeKeyEvent),
which the X server delivers as real device input; `--method sendevent` uses
XSendEvent to the game window instead. Which one actually reaches the game's
DirectInput keyboard is recorded in REAL_TAP.md ("Input injection").

The game's bindings (Wine registry, HKCU\\Software\\Aspyr Media\\Kelly Slaters
Pro Surfer\\Settings, k0_N primary / k1_N alternate, DirectInput scan codes)
are read by `bindings` and printed with their X key names.

Read-only with respect to the game: it only sends key events and reads
/proc/<pid>/mem (for the waits in --to-freesurf).
"""

import argparse
import ctypes
import ctypes.util
import math
import os
import re
import struct
import sys
import time
import zlib

try:
    X = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
except OSError:
    X = None                          # no X here (the offline tests, on Windows)
try:
    XT = ctypes.CDLL(ctypes.util.find_library("Xtst") or "libXtst.so.6")
except OSError:
    XT = None

vp, ul, ci, cu = ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_uint
if X is not None:
    X.XOpenDisplay.restype = vp
    X.XOpenDisplay.argtypes = [ctypes.c_char_p]
    X.XDefaultRootWindow.restype = ul
    X.XDefaultRootWindow.argtypes = [vp]
    X.XQueryTree.argtypes = [vp, ul, ctypes.POINTER(ul), ctypes.POINTER(ul),
                             ctypes.POINTER(ctypes.POINTER(ul)), ctypes.POINTER(cu)]
    X.XFetchName.argtypes = [vp, ul, ctypes.POINTER(ctypes.c_char_p)]
    X.XGetImage.restype = vp
    X.XGetImage.argtypes = [vp, ul, ci, ci, cu, cu, ul, ci]
    X.XFree.argtypes = [vp]
    X.XGetGeometry.argtypes = [vp, ul, ctypes.POINTER(ul)] + [ctypes.POINTER(ci)] * 2 + \
        [ctypes.POINTER(cu)] * 4
    X.XStringToKeysym.restype = ul
    X.XStringToKeysym.argtypes = [ctypes.c_char_p]
    X.XKeysymToKeycode.restype = ctypes.c_ubyte
    X.XKeysymToKeycode.argtypes = [vp, ul]
    X.XFlush.argtypes = [vp]
    X.XSync.argtypes = [vp, ci]
    X.XGetInputFocus.argtypes = [vp, ctypes.POINTER(ul), ctypes.POINTER(ci)]
    X.XSetInputFocus.argtypes = [vp, ul, ci, ul]
    X.XRaiseWindow.argtypes = [vp, ul]
    X.XSendEvent.argtypes = [vp, ul, ci, ctypes.c_long, vp]
    X.XTranslateCoordinates.argtypes = [vp, ul, ul, ci, ci, ctypes.POINTER(ci), ctypes.POINTER(ci),
                                        ctypes.POINTER(ul)]
if XT is not None:
    XT.XTestFakeKeyEvent.argtypes = [vp, cu, ci, ul]
    XT.XTestQueryExtension.argtypes = [vp] + [ctypes.POINTER(ci)] * 4
ZPIXMAP = 2
KEYPRESS, KEYRELEASE = 2, 3
DESKTOP = "ksps - Wine Desktop"


class XImage(ctypes.Structure):
    _fields_ = [("width", ci), ("height", ci), ("xoffset", ci), ("format", ci),
                ("data", vp), ("byte_order", ci), ("bitmap_unit", ci),
                ("bitmap_bit_order", ci), ("bitmap_pad", ci), ("depth", ci),
                ("bytes_per_line", ci), ("bits_per_pixel", ci)]


class XKeyEvent(ctypes.Structure):
    _fields_ = [("type", ci), ("serial", ul), ("send_event", ci), ("display", vp),
                ("window", ul), ("root", ul), ("subwindow", ul), ("time", ul),
                ("x", ci), ("y", ci), ("x_root", ci), ("y_root", ci),
                ("state", cu), ("keycode", cu), ("same_screen", ci)]


class XEvent(ctypes.Union):
    _fields_ = [("xkey", XKeyEvent), ("pad", ctypes.c_long * 24)]


# DirectInput scan code (DIK_*) -> X keysym name, for the codes the game's
# registry bindings use plus the menu keys.
DIK_TO_KEYSYM = {
    0x01: "Escape", 0x10: "q", 0x11: "w", 0x12: "e", 0x16: "u", 0x17: "i", 0x18: "o",
    0x19: "p", 0x1C: "Return", 0x1E: "a", 0x1F: "s", 0x20: "d", 0x21: "f", 0x22: "g",
    0x24: "j", 0x25: "k", 0x26: "l", 0x29: "grave", 0x2E: "c", 0x31: "n", 0x32: "m",
    0x39: "space", 0x47: "KP_Home", 0x48: "KP_Up", 0x49: "KP_Prior", 0x4B: "KP_Left",
    0x4C: "KP_Begin", 0x4D: "KP_Right", 0x4F: "KP_End", 0x50: "KP_Down",
    0x51: "KP_Next", 0x52: "KP_Insert", 0x53: "KP_Delete", 0x9C: "KP_Enter",
    0xC8: "Up", 0xCB: "Left", 0xCD: "Right", 0xD0: "Down",
}

REG = "/root/kspswine/user.reg"
REG_KEY = r"[Software\\Aspyr Media\\Kelly Slaters Pro Surfer\\Settings]"


def read_bindings(path=REG):
    """{(set, slot): dik} from the Wine prefix's user.reg (k0_N, k1_N)."""
    out = {}
    inside = False
    for line in open(path, encoding="latin-1"):
        if line.startswith("["):
            inside = line.startswith(REG_KEY)
            continue
        if inside:
            m = re.match(r'"k(\d)_(\d+)"=dword:([0-9a-f]+)', line)
            if m:
                out[(int(m.group(1)), int(m.group(2)))] = int(m.group(3), 16)
    return out


# --- X plumbing ---------------------------------------------------------------

class Display:
    def __init__(self, name=None):
        if X is None:
            sys.exit("libX11 not found (run inside WSL)")
        name = name or os.environ.get("DISPLAY", ":0")
        self.d = X.XOpenDisplay(name.encode())
        if not self.d:
            sys.exit("cannot open X display %s" % name)
        self.root = X.XDefaultRootWindow(self.d)

    def windows(self):
        out = []

        def walk(w, depth):
            name = ctypes.c_char_p()
            n = None
            if X.XFetchName(self.d, w, ctypes.byref(name)) and name.value:
                n = name.value.decode("latin-1")
            out.append((w, n, depth))
            r, p, cnt = ul(), ul(), cu()
            ch = ctypes.POINTER(ul)()
            if X.XQueryTree(self.d, w, ctypes.byref(r), ctypes.byref(p), ctypes.byref(ch),
                            ctypes.byref(cnt)):
                kids = [ch[i] for i in range(cnt.value)]
                if ch:
                    X.XFree(ch)
                for k in kids:
                    walk(k, depth + 1)

        walk(self.root, 0)
        return out

    def find(self, name):
        ws = [(w, n) for w, n, _ in self.windows() if n]
        for w, n in ws:
            if n == name:
                return w
        for w, n in ws:
            if name.lower() in n.lower():
                return w
        return None

    def geometry(self, w):
        root = ul()
        x, y = ci(), ci()
        ww, hh, bw, depth = cu(), cu(), cu(), cu()
        X.XGetGeometry(self.d, w, ctypes.byref(root), ctypes.byref(x), ctypes.byref(y),
                       ctypes.byref(ww), ctypes.byref(hh), ctypes.byref(bw), ctypes.byref(depth))
        return ww.value, hh.value

    def focus(self):
        w, rev = ul(), ci()
        X.XGetInputFocus(self.d, ctypes.byref(w), ctypes.byref(rev))
        return w.value

    def keycode(self, keysym_name):
        ks = X.XStringToKeysym(keysym_name.encode())
        if not ks:
            raise ValueError("unknown keysym %r" % keysym_name)
        kc = X.XKeysymToKeycode(self.d, ks)
        if not kc:
            raise ValueError("keysym %r has no keycode in this keymap" % keysym_name)
        return kc

    def grab_rgb(self, w):
        gw, gh = self.geometry(w)
        p = X.XGetImage(self.d, w, 0, 0, gw, gh, 0xFFFFFFFF, ZPIXMAP)
        if not p:
            return None, gw, gh
        im = XImage.from_address(p)
        bpl = im.bytes_per_line
        raw = ctypes.string_at(im.data, bpl * gh)
        X.XFree(ctypes.c_void_p(im.data))
        X.XFree(ctypes.c_void_p(p))
        if bpl != gw * 4:
            raw = b"".join(raw[y * bpl:y * bpl + gw * 4] for y in range(gh))
        rgb = bytearray(gw * gh * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = raw[2::4], raw[1::4], raw[0::4]
        return bytes(rgb), gw, gh


def write_png(path, rgb, w, h):
    stride = w * 3
    raw = b"".join(b"\x00" + rgb[i * stride:(i + 1) * stride] for i in range(h))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + \
            struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, 1)) + chunk(b"IEND", b""))


class Injector:
    """Presses keys into the Wine desktop. method: 'xtest' or 'sendevent'."""

    def __init__(self, disp, method="sendevent", window=DESKTOP):
        self.x = disp
        self.method = method
        self.win = disp.find(window)
        self.game = disp.find("Kelly Slater's Pro Surfer")
        if method == "xtest" and XT is None:
            sys.exit("libXtst not found; use --method sendevent or apt install libxtst6")
        self.ensure_focus()

    def ensure_focus(self):
        """XTEST input goes to the X input focus. Under WSLg nothing holds it
        unless the Windows-side window is active, so give it to the Wine
        desktop window when the focus is elsewhere."""
        if self.method != "xtest" or not self.win:
            return
        f = self.x.focus()
        if f not in (self.win, self.game):
            X.XRaiseWindow(self.x.d, self.win)
            X.XSetInputFocus(self.x.d, self.win, 2, 0)  # RevertToParent, CurrentTime
            X.XSync(self.x.d, 0)
            time.sleep(0.05)

    def _send(self, kc, down):
        if self.method == "xtest":
            XT.XTestFakeKeyEvent(self.x.d, kc, 1 if down else 0, 0)
        else:
            target = self.game or self.win
            ev = XEvent()
            k = ev.xkey
            k.type = KEYPRESS if down else KEYRELEASE
            k.display = self.x.d
            k.window = target
            k.root = self.x.root
            k.time = 0
            k.x = k.y = k.x_root = k.y_root = 1
            k.keycode = kc
            k.same_screen = 1
            X.XSendEvent(self.x.d, target, 1, 3, ctypes.byref(ev))  # Key{Press,Release}Mask
        X.XFlush(self.x.d)

    def down(self, name):
        self._send(self.x.keycode(name), True)

    def up(self, name):
        self._send(self.x.keycode(name), False)

    def tap(self, name, hold=0.15):
        self.down(name)
        time.sleep(hold)
        self.up(name)


# --- game memory (read-only), for waits -------------------------------------

G_SESSION = 0x71BFF4
G_GAME = 0x6EE5D0
G_CLOCK = 0x71C074
G_FRAME = 0xB7CF88
REPLAY_MODE = 0x6E3078 + 0x14


def find_pid():
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                with open("/proc/%s/comm" % d) as f:
                    if f.read().strip().lower() == "ksps.exe":
                        return int(d)
            except OSError:
                pass
    return None


class Mem:
    def __init__(self, pid):
        self.f = open("/proc/%d/mem" % pid, "rb", 0)

    def u32(self, a):
        self.f.seek(a)
        return struct.unpack("<I", self.f.read(4))[0]

    def f32(self, a):
        self.f.seek(a)
        return struct.unpack("<f", self.f.read(4))[0]

    def floats(self, a, n):
        self.f.seek(a)
        return struct.unpack("<%df" % n, self.f.read(4 * n))

    def read_u8(self, a):
        self.f.seek(a)
        return self.f.read(1)[0]


# --- CLI ------------------------------------------------------------------------

def parse_seq(s):
    """'Return Down*2 Return wait:1.5' -> [('key','Return'),('key','Down'),...]"""
    out = []
    for tok in s.split():
        if tok.startswith("wait:"):
            out.append(("wait", float(tok[5:])))
            continue
        n = 1
        if "*" in tok:
            tok, n = tok.split("*")
            n = int(n)
        out += [("key", tok)] * n
    return out


def snap_to(disp, path):
    rgb, gw, gh = disp.grab_rgb(disp.find(DESKTOP))
    if rgb:
        write_png(path, rgb, gw, gh)


def run_seq(inj, s, gap, hold, snapdir=None):
    for i, (kind, v) in enumerate(parse_seq(s)):
        if kind == "wait":
            time.sleep(v)
        else:
            inj.tap(v, hold)
            time.sleep(gap)
        if snapdir:
            snap_to(inj.x, os.path.join(snapdir, "step%02d_%s.png" % (i, v)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("cmd", nargs="?", default="probe")
    ap.add_argument("args", nargs="*")
    ap.add_argument("--method", choices=["xtest", "sendevent"], default="sendevent")
    ap.add_argument("--hold", type=float, default=0.15)
    ap.add_argument("--gap", type=float, default=0.5)
    ap.add_argument("--times", type=int, default=1)
    ap.add_argument("--to-freesurf", action="store_true")
    ap.add_argument("--beach-keys", default="",
                    help="--to-freesurf: keys to tap on the beach map before J, e.g. 'Right Right'")
    ap.add_argument("--beach", default="",
                    help="--to-freesurf: tap Right on the beach map until NAME is highlighted "
                         "(map names, see MAP_SPOTS; e.g. Sebastian, Bells, Trestles, 'Wave House')")
    ap.add_argument("--surfer-keys", default="",
                    help="--to-freesurf: Left/Right taps on surfer select before the driver's "
                         "own J (they switch surfer; the session's P+0x1598 says which was "
                         "ridden). J or any other key here is refused")
    ap.add_argument("--stop-at-surfer", action="store_true",
                    help="--to-freesurf: stop on surfer select (run again to go on from there)")
    ap.add_argument("--snapdir", default=None, help="save a frame after each step")
    ap.add_argument("--seconds", type=float, default=60, help="ride: how long")
    ap.add_argument("--seed", type=int, default=1, help="ride: steering schedule seed")
    ap.add_argument("--log", default=None, help="ride: key-event log (CSV)")
    ap.add_argument("--policy", choices=["feedback", "random"], default="feedback",
                    help="ride: steer on telemetry (default) or the old seeded random holds")
    ap.add_argument("--z-target", type=float, default=5.8, help="ride: z to hold on the face")
    ap.add_argument("--gain", type=float, default=0.5, help="ride: tilt per unit of z error")
    ap.add_argument("--max-tilt", type=float, default=0.7, help="ride: radians off the crest line")
    ap.add_argument("--deadband", type=float, default=0.12, help="ride: heading error, radians")
    ap.add_argument("--x-min", type=float, default=-1.0, help="ride: turn back toward +x here")
    ap.add_argument("--x-max", type=float, default=20.0, help="ride: turn back toward -x here")
    ap.add_argument("--left-sign", type=float, default=1.0,
                    help="ride: +1 if Left raises yaw (measured), -1 to flip")
    a = ap.parse_args()
    try:
        surfer_keys(a.surfer_keys)
    except ValueError as e:
        ap.error(str(e))
    import lease
    lease.guard("drive_real")

    disp = Display()
    if a.to_freesurf:
        sys.exit(to_freesurf(disp, a))
    if a.cmd == "ride":
        sys.exit(ride(disp, a))
    if a.cmd == "probe":
        for w, n, dep in disp.windows():
            if n:
                print("  " * dep + hex(w), repr(n), disp.geometry(w))
        print("focus", hex(disp.focus()))
    elif a.cmd == "focus":
        Injector(disp, a.method)
        print("focus now", hex(disp.focus()))
        if XT is not None:
            ev, er, mj, mn = ci(), ci(), ci(), ci()
            ok = XT.XTestQueryExtension(disp.d, ctypes.byref(ev), ctypes.byref(er),
                                        ctypes.byref(mj), ctypes.byref(mn))
            print("XTEST", "yes %d.%d" % (mj.value, mn.value) if ok else "no")
        else:
            print("XTEST library missing")
    elif a.cmd == "bindings":
        b = read_bindings()
        for (s, slot), dik in sorted(b.items(), key=lambda kv: (kv[0][1], kv[0][0])):
            print("slot %2d set %d: DIK %#04x  %s" % (slot, s, dik,
                                                       DIK_TO_KEYSYM.get(dik, "?")))
    elif a.cmd == "snap":
        w = disp.find(DESKTOP)
        rgb, gw, gh = disp.grab_rgb(w)
        write_png(a.args[0], rgb, gw, gh)
    elif a.cmd == "key":
        inj = Injector(disp, a.method)
        for i in range(a.times):
            for k in a.args:
                inj.tap(k, a.hold)
            time.sleep(a.gap)
    elif a.cmd == "down":
        inj = Injector(disp, a.method)
        for k in a.args:
            inj.down(k)
    elif a.cmd == "up":
        inj = Injector(disp, a.method)
        for k in a.args:
            inj.up(k)
    elif a.cmd == "seq":
        inj = Injector(disp, a.method)
        if a.snapdir:
            os.makedirs(a.snapdir, exist_ok=True)
        run_seq(inj, " ".join(a.args), a.gap, a.hold, a.snapdir)
    else:
        sys.exit("unknown command %s" % a.cmd)


PRONE = {0x04, 0x05, 0x06}     # lying / paddling, before the take-off


def ride(disp, a):
    if a.policy == "random":
        return ride_random(disp, a)
    return ride_feedback(disp, a)


def ride_random(disp, a):
    """Ride for --seconds with a simple policy, logging every key event.

    Prone: hold Up (paddle) and tap F (the key the game prompts as @T, "PRESS
    @T TO STAND") every 0.4 s. Standing: alternate Left and Right holds of
    random length (seeded), so steering is not locked to the wave's period.
    Wiped out or in the air: let go of everything. Each key event is written
    to --log as `wall_time,frame,event,key`, the injector's own ground truth.
    """
    import random
    rng = random.Random(a.seed)
    inj = Injector(disp, a.method)
    pid = find_pid()
    if not pid:
        return "ksps.exe is not running"
    m = Mem(pid)
    log = open(a.log, "w", buffering=1) if a.log else None
    held = set()

    def player():
        game = m.u32(G_GAME)
        return m.u32(game + 0x140) if game else 0

    def ev(kind, k):
        (inj.down if kind == "down" else inj.up)(k)
        if kind == "down":
            held.add(k)
        else:
            held.discard(k)
        if log:
            log.write("%.4f,%d,%s,%s\n" % (time.time(), m.u32(G_FRAME), kind, k))

    def hold_only(keys):
        for k in list(held):
            if k not in keys:
                ev("up", k)
        for k in keys:
            if k not in held:
                ev("down", k)

    if log:
        log.write("wall,frame,event,key\n")
    t_end = time.time() + a.seconds
    next_f = 0.0
    steer, steer_until = "Left", 0.0
    last_clock, clock_since = None, time.time()
    try:
        while time.time() < t_end:
            now = time.time()
            # The game pauses itself (pause menu, CONTINUE highlighted) when
            # its window is deactivated: frames keep coming, the clock stops.
            clock = m.f32(G_CLOCK)
            if clock != last_clock:
                last_clock, clock_since = clock, now
            elif now - clock_since > 1.5:
                hold_only(set())
                if log:
                    log.write("%.4f,%d,paused,\n" % (now, m.u32(G_FRAME)))
                ev("down", "j")
                time.sleep(0.4)
                ev("up", "j")
                clock_since = time.time()
                continue
            pl = player()
            st = m.u32(pl + 0x2C) if pl else None
            air = (m.read_u8(pl + 0x454) if pl else 0)
            if st in PRONE:
                hold_only({"Up"})
                if now >= next_f:
                    ev("down", "f")
                    time.sleep(0.08)
                    ev("up", "f")
                    next_f = now + 0.4
            elif st is None or air or st in (0x54, 0x0B, 0x57):
                hold_only(set())
            else:
                if now >= steer_until:
                    steer = "Right" if steer == "Left" else "Left"
                    steer_until = now + rng.uniform(0.5, 1.6)
                    if rng.random() < 0.2:      # sometimes a straight stretch
                        steer = None
                hold_only({steer} if steer else set())
            time.sleep(0.02)
    finally:
        hold_only(set())
        if log:
            log.close()
    return None


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


def ride_feedback(disp, a):
    """Ride for --seconds steering on live telemetry, logging every key event.

    Not a physics model: a heading controller on the tap's own fields.

    - Prone: hold Up (paddle) and tap F every 0.4 s, as `ride_random` does.
    - Standing on the water: pick a direction along the crest (+x or -x:
      whichever way the rider is already heading when he stands up), and a
      desired heading that points that way, tilted toward +z (up the face)
      when the rider is below --z-target and toward -z when above it, by up
      to --max-tilt radians. The face rises with +z at Sebastian (REAL_TAP.md:
      zone 14 at z ~0, 6 at ~4, 3 at ~5.4, 11 at ~6.3, 5 at ~7). Zones 14 and
      9 (the flat, where the rider bogs down: state 0x53, then the wipe-out)
      force a full climb; zone 5 (the top) forces a descent. Past --x-max /
      --x-min the direction along the crest is reversed.
    - The heading is the board's yaw (tap_real: nose = -X of the position
      node). Left raises yaw and Right lowers it (REAL_TAP.md, "Left and
      Right"); `--left-sign -1` flips that if it is ever wrong. A heading
      error beyond --deadband holds the matching arrow.
    - In the air or wiped out: let go of everything.
    """
    inj = Injector(disp, a.method)
    pid = find_pid()
    if not pid:
        return "ksps.exe is not running"
    m = Mem(pid)
    log = open(a.log, "w", buffering=1) if a.log else None
    held = set()

    def ev(kind, k, why=""):
        (inj.down if kind == "down" else inj.up)(k)
        if kind == "down":
            held.add(k)
        else:
            held.discard(k)
        if log:
            log.write("%.4f,%d,%s,%s\n" % (time.time(), m.u32(G_FRAME), kind, k))

    def hold_only(keys):
        for k in list(held):
            if k not in keys:
                ev("up", k)
        for k in keys:
            if k not in held:
                ev("down", k)

    if log:
        log.write("wall,frame,event,key\n")
    t_end = time.time() + a.seconds
    next_f = 0.0
    direction = None            # +1 / -1 along x, chosen at stand-up
    last_clock, clock_since = None, time.time()
    rides = []                  # (start wall, end wall) of each stand-up
    stood = None
    try:
        while time.time() < t_end:
            now = time.time()
            clock = m.f32(G_CLOCK)
            if clock != last_clock:
                last_clock, clock_since = clock, now
            elif now - clock_since > 1.5:
                hold_only(set())
                if log:
                    log.write("%.4f,%d,paused,\n" % (now, m.u32(G_FRAME)))
                ev("down", "j")
                time.sleep(0.4)
                ev("up", "j")
                clock_since = time.time()
                continue
            game = m.u32(G_GAME)
            pl = m.u32(game + 0x140) if game else 0
            if not pl:
                time.sleep(0.05)
                continue
            st = m.u32(pl + 0x2C)
            air = m.read_u8(pl + 0x454)
            zone = m.u32(pl + 0xDB4)
            mat = m.floats(m.u32(pl + 0x08) + 0x0C, 16)
            x, y, z = mat[12:15]
            yaw = math.atan2(-mat[2], -mat[0])
            if st in PRONE or st == 0x54 or st is None:
                if stood is not None:
                    rides.append((stood, now))
                    stood = None
                direction = None
            if st in PRONE:
                hold_only({"Up"})
                if now >= next_f:
                    ev("down", "f")
                    time.sleep(0.08)
                    ev("up", "f")
                    next_f = now + 0.4
            elif air or st in (0x54, 0x0B, 0x57, 0x02):
                hold_only(set())
                if st == 0x02 and stood is None:
                    stood = now
            else:
                if stood is None:
                    stood = now
                if direction is None:
                    # Toward the middle of the usable face (x_min..x_max).
                    direction = -1 if x > (a.x_min + a.x_max) / 2 else 1
                if direction > 0 and x > a.x_max:
                    direction = -1
                elif direction < 0 and x < a.x_min:
                    direction = 1
                if zone == 0x0E and z < a.z_target - 2:
                    tilt = a.max_tilt             # in the flat: climb
                elif zone == 0x05:
                    tilt = -a.max_tilt            # at the top: drop
                else:
                    tilt = max(-a.max_tilt, min(a.max_tilt, a.gain * (a.z_target - z)))
                want = math.atan2(math.sin(tilt), direction * math.cos(tilt))
                err = wrap(want - yaw)
                # Never turn through +z (straight up the face, over the lip):
                # if the short way round passes yaw = +pi/2, go the long way,
                # through -z (down the face, a cutback). Decided from the
                # whole arc, so it does not chatter at yaw = -pi/2.
                up = wrap(math.pi / 2 - yaw)
                if abs(up) > 0.3 and (0 < up < err or err < up < 0):
                    err -= math.copysign(2 * math.pi, err)
                err *= a.left_sign
                if err > a.deadband:
                    hold_only({"Left"})
                elif err < -a.deadband:
                    hold_only({"Right"})
                else:
                    hold_only(set())
            time.sleep(0.02)
    finally:
        hold_only(set())
        if stood is not None:
            rides.append((stood, time.time()))
        if log:
            log.close()
    lens = [round(e - s, 1) for s, e in rides]
    print("stand-ups: %d, wall-clock lengths (s): %s" % (len(lens), lens), flush=True)
    return None


def wait_until(pred, timeout, poll=0.25):
    t_end = time.time() + timeout
    while time.time() < t_end:
        try:
            if pred():
                return True
        except OSError:
            pass
        time.sleep(poll)
    return False


def screen(disp):
    """screen_rgb on one grab."""
    return screen_rgb(*disp.grab_rgb(disp.find(DESKTOP)))


def screen_rgb(rgb, w, h):
    """Classify the front-end screen from one grab: 'surfer', 'beach',
    'menu' (a boat menu or board select: same hint bar, no map), or None
    (title, demo, loading, the ride itself).

    The cue is the purple 'J SELECT' key glyph in the hint bar, which every
    front-end screen on the way to a ride draws and the title, demos,
    loading screens and the ride do not. Surfer select draws it at x ~328,
    the others at ~202. The beach map is told apart by the ocean blue of the
    map's right-hand side (x 560..620, y 40..360), or, when that side is land
    (the pause menu's BEACH SELECT map scrolls to the cursor: on BELLS NIGHT
    Australia fills it, 2026-12-10), by the green highlight ring on a beach spot."""
    if not rgb or w < 640 or h < 440:
        return None
    xs = []
    for y in range(395, 440, 2):
        row = y * w * 3
        for x in range(0, 640, 2):
            r, g, b = rgb[row + 3 * x:row + 3 * x + 3]
            if b > 120 and r > 60 and g < 70 and b > r + 30:
                xs.append(x)
    if len(xs) < 20:
        return None
    xs.sort()
    gx = xs[len(xs) // 2]
    if 300 <= gx <= 360:
        return "surfer"
    if not 180 <= gx <= 225:
        return None
    tot = [0, 0, 0]
    n = 0
    for y in range(40, 360, 8):
        for x in range(560, 620, 4):
            o = (y * w + x) * 3
            for c in range(3):
                tot[c] += rgb[o + c]
            n += 1
    r, g, b = (v / n for v in tot)
    if b > r + 30 and r < 70:
        return "beach"
    return "beach" if ring_spot_rgb(rgb, w, h) is not None else "menu"


def surfer_keys(text):
    """The --surfer-keys taps as a list. Only Left and Right are taken: the driver
    presses J itself once the taps are done, and a J (or Return, or any other key)
    among them would confirm a surfer or leave the screen unread. ValueError names
    the key refused."""
    keys = text.split()
    for k in keys:
        if k.lower() not in ("left", "right"):
            raise ValueError("--surfer-keys takes only Left and Right, not %r "
                             "(the driver presses J itself after the taps)" % k)
    return keys


def to_freesurf(disp, a):
    """Title screen, attract demo, or any screen up to board select -> a
    free-surf (infinite time) session at the highlighted beach.

    Menu layout (seen on this install, new profile): Return leaves the title
    for the boat, which opens on CAREER (on FREESURF once a free-surf session
    has been played); the boat's menus cycle with Right as CAREER, MULTIPLAYER,
    EXTRAS, OPTIONS, FREESURF, so FREESURF is one Left from CAREER and no key
    from FREESURF. `boat_menu` reads which of the two is on screen.
    Its first item, INFINITE TIME, is highlighted. Then J on surfer select,
    on the beach map (the cursor starts on the first unlocked beach), and on
    board select. Each step waits for the screen the next one draws (see
    `screen`) or for the game's memory, and repeats the key if the screen
    did not change: the menus drop key presses during their transitions.
    """
    # A game launched a moment ago has no window yet.
    if not wait_until(lambda: find_pid() and disp.find("Kelly Slater's Pro Surfer"), 120, 1.0):
        return "ksps.exe or its window is not there (start it with launch_real.sh)"
    inj = Injector(disp, a.method)
    m = Mem(find_pid())
    hold = max(a.hold, 0.3)          # menus miss shorter taps at ~20 fps
    t0 = time.time()

    def say(msg):
        print("%7.1fs %s" % (time.time() - t0, msg), flush=True)

    def riding():
        game = m.u32(G_GAME)
        pl = m.u32(game + 0x140) if game else 0
        if not pl or m.u32(pl + 0x2C) not in PRONE or m.u32(REPLAY_MODE) == 2:
            return False
        c = m.f32(G_CLOCK)
        time.sleep(0.3)
        return m.f32(G_CLOCK) != c

    def in_ride():
        """A session is running (any rider state; demos excluded)."""
        game = m.u32(G_GAME)
        pl = m.u32(game + 0x140) if game else 0
        if not pl or m.u32(REPLAY_MODE) == 2:
            return False
        c = m.f32(G_CLOCK)
        time.sleep(0.3)
        return m.f32(G_CLOCK) != c

    def step(key, want, timeout=8.0, tries=4):
        """Press key until screen() == want (a name, or a callable)."""
        ok = want if callable(want) else (lambda: screen(disp) == want)
        for _ in range(tries):
            inj.tap(key, hold)
            if wait_until(ok, timeout, poll=0.3):
                time.sleep(1.5)       # let the new screen take input
                return True
        return False

    def done():
        sess = m.u32(G_SESSION)
        row = m.u32(sess + 0x268)
        say("in session: beach row %d (%s)" % (row, BEACH_ROWS[row] if row < len(BEACH_ROWS)
                                               else "?"))
        return None

    if riding() or (getattr(a, "beach", "") and in_ride()):
        if not getattr(a, "beach", ""):
            say("already in a session")
            return done()
        say("in a session: pause menu -> BEACH SELECT")
        err = pause_to_beach_select(disp, inj, hold, say)
        if err:
            return err
    where = screen(disp)
    if where not in ("surfer", "beach"):
        # 1. To the boat: Return until a hint bar shows and no demo plays.
        def at_boat():
            return m.u32(REPLAY_MODE) != 2 and screen(disp) == "menu"
        for _ in range(12):
            if wait_until(at_boat, 2.5, poll=0.5):
                break
            say("Return (title / demo)")
            inj.tap("Return", hold)
            time.sleep(2.0)
        else:
            return "never reached the boat menu"
        time.sleep(2.0)               # the camera is still flying in
        # The boat opens on whichever menu it was left on (CAREER on a fresh
        # start, FREESURF after a free-surf session), so Left is pressed only
        # until the FREESURF panel is on screen, and J only once it is.
        for _ in range(6):
            which = None
            for _ in range(4):        # a panel still sliding in reads as None
                which = boat_menu(disp)
                if which:
                    break
                time.sleep(0.5)
            if which == "freesurf":
                break
            say("boat menu (%s); Left" % (which.upper() if which else "not CAREER or FREESURF"))
            inj.tap("Left", hold)
            time.sleep(2.0)
        else:
            return "FREESURF did not show on the boat after 6 Left (J not pressed)"
        say("FREESURF: J on INFINITE TIME")
        if not step("j", "surfer"):
            return "surfer select did not appear (was FREESURF on INFINITE TIME?)"
        where = "surfer"
    if where == "surfer" and getattr(a, "stop_at_surfer", False):
        say("surfer select: stopping here (--stop-at-surfer)")
        return None
    if where == "surfer":
        for k in surfer_keys(getattr(a, "surfer_keys", "")):
            say("surfer select: %s" % k)
            inj.tap(k, hold)
            time.sleep(1.5)
        say("surfer select: J")
        if not step("j", "beach"):
            return "beach select did not appear"
    for k in getattr(a, "beach_keys", "").split():
        say("beach select: %s" % k)
        inj.tap(k, hold)
        time.sleep(1.5)
    if getattr(a, "beach", ""):
        err = pick_beach(disp, inj, hold, a.beach, say)
        if err:
            return err
    say("beach select: J on the highlighted beach")
    # The pause menu's BEACH SELECT loads the beach straight away (no board select).
    if not step("j", lambda: screen(disp) == "menu" or riding(), timeout=90, tries=2):
        return "board select did not appear"
    if riding():
        return done()
    say("board select: J")
    if not step("j", riding, timeout=90, tries=2):
        return "no rider after loading"
    return done()


# The beach map's highlight ring (bright green) sits on the beach's dot; its
# centre in the 640x480 frame names the spot: first as the boat's map draws it
# (FREESURF -> surfer select -> map), then as the pause menu's BEACH SELECT
# draws it (a larger map; same order). Spots shared by several beaches
# list them in the order Right visits them. Measured on the unlocked profile
# (all 22 beaches), where Right cycles: Mundaka Cloudy, J-Bay, G-Land, G-Land
# Cloudy, Currens Point, Wave House, Bells, Bells Night, Kirra Dusk, Kirra,
# Pipeline, Jaws, Teahupoo, Teahupoo B.C., Teahupoo Evening, Cortez Bank,
# Mavericks, Trestles, Sebastian, Cosmos, Antarctica, Mundaka. The map cursor
# starts where it was last left, so a fixed key count is not a beach.
MAP_SPOTS = [
    ((313, 112), (312, 134), ["MUNDAKA", "MUNDAKA CLOUDY"]),
    ((363, 305), (360, 322), ["J-BAY"]),
    ((521, 242), (514, 261), ["G-LAND", "G-LAND CLOUDY"]),
    ((557, 132), (549, 154), ["CURRENS POINT"]),
    ((564, 117), (555, 138), ["WAVE HOUSE"]),
    ((567, 317), (559, 333), ["BELLS", "BELLS NIGHT"]),
    ((584, 292), (575, 308), ["KIRRA DUSK", "KIRRA"]),
    ((46, 163), (52, 184), ["PIPELINE"]),
    ((58, 172), (63, 193), ["JAWS"]),
    ((66, 265), (72, 282), ["TEAHUPOO", "TEAHUPOO B.C.", "TEAHUPOO EVENING"]),
    ((106, 143), (111, 164), ["CORTEZ BANK"]),
    ((114, 128), (118, 150), ["MAVERICKS"]),
    ((123, 142), (128, 163), ["TRESTLES"]),
    ((183, 151), (185, 172), ["SEBASTIAN"]),
    ((201, 156), (203, 176), ["COSMOS"]),
    ((210, 386), (212, 393), ["ANTARCTICA"]),
]


def ring_spot(disp):
    """Index into MAP_SPOTS of the highlight ring on the beach map, or None."""
    return ring_spot_rgb(*disp.grab_rgb(disp.find(DESKTOP)))


def ring_spot_rgb(rgb, w, h):
    """ring_spot on a 640x480 frame."""
    if not rgb or w < 640 or h < 400:
        return None
    sx = sy = n = 0
    for y in range(0, 400):
        row = y * w * 3
        for x in range(0, 640):
            o = row + 3 * x
            r, g, b = rgb[o], rgb[o + 1], rgb[o + 2]
            if g > 180 and r < 120 and b < 120:
                sx += x
                sy += y
                n += 1
    if n < 60:
        return None
    cx, cy = sx / n, sy / n
    d, i = min(((cx - x) ** 2 + (cy - y) ** 2, i)
               for i, (boat, pause, _) in enumerate(MAP_SPOTS) for x, y in (boat, pause))
    return i if d <= 25 else None


# Pause menu rows (640x480 frame, text centre y). The highlighted row is drawn
# yellow and pulses: seen from (195,162,0) to (249,247,94), so no fixed band of
# red or green holds it. What stays is the hue (blue far below red and green)
# and that the other rows are white.
PAUSE_ROWS = ["CONTINUE", "RETRY", "OPTIONS", "TRICK BOOK", "BEACH SELECT", "RETURN TO BOAT"]
PAUSE_ROW_Y = [168, 197, 225, 253, 281, 309]


def _panel_blue(r, g, b):
    """The dark blue body of the game's menu panels (pause menu, boat menus)."""
    return r < 50 and 30 < g < 75 and 45 < b < 100 and b > r + 20 and b > g + 5


def pause_row_counts(rgb, w, h):
    """Per pause-menu row, (yellow, white) pixel counts on a 2-px grid."""
    out = []
    for yc in PAUSE_ROW_Y:
        ny = nw = 0
        for y in range(yc - 6, yc + 7, 2):
            for x in range(200, 440, 2):
                o = (y * w + x) * 3
                r, g, b = rgb[o], rgb[o + 1], rgb[o + 2]
                if r > 170 and g > 170 and b > 170:
                    nw += 1
                elif r > 140 and g > 110 and b < min(r, g) - 60:
                    ny += 1
        out.append((ny, nw))
    return out


def pause_row_rgb(rgb, w, h):
    """Index into PAUSE_ROWS of the highlighted row in a 640x480 frame, or None.

    One row is yellow at any pulse brightness and holds no white; at least four
    of the other five are white text with no yellow; and the panel's blue body
    runs down both sides of the rows (x 112 and 528). The last two conditions
    keep out ride frames (sand and sunset are yellow too) and the boat's
    SAVE / LOAD list, whose rows fall on the same lines."""
    if not rgb or w < 640 or h < 400:
        return None
    side = [_panel_blue(*rgb[(y * w + x) * 3:(y * w + x) * 3 + 3])
            for x in (112, 528) for y in range(120, 361, 4)]
    if sum(side) < 0.9 * len(side):
        return None
    counts = pause_row_counts(rgb, w, h)
    order = sorted(range(len(counts)), key=lambda i: -counts[i][0])
    row, second = order[0], order[1]
    ny, nw = counts[row]
    if ny < 15 or nw * 4 > ny or counts[second][0] * 3 > ny:
        return None
    plain = sum(1 for i, (y, wh) in enumerate(counts) if i != row and wh >= 30 and y <= 5)
    return row if plain >= 4 else None


def pause_row(disp):
    """Index into PAUSE_ROWS of the highlighted pause-menu row, or None (one grab)."""
    return pause_row_rgb(*disp.grab_rgb(disp.find(DESKTOP)))


def pause_row_steady(read, tries=10, gap=0.15, sleep=time.sleep):
    """The row two grabs in a row agree on, or None. `read` is one reading
    (pause_row on the display). A grab that misses (a frame mid-change, or a
    pulse phase not seen yet) is read again rather than believed."""
    last = None
    for i in range(tries):
        row = read()
        if row is not None and row == last:
            return row
        last = row
        if i + 1 < tries:
            sleep(gap)
    return None


def pause_to_beach_select(disp, inj, hold, say):
    """In a ride: Escape opens the pause menu; move the highlight to BEACH SELECT
    (checked on screen after every tap, so a dropped tap cannot land on RETURN
    TO BOAT, which once hung the game) and J. Returns None, or an error string.
    If the highlight cannot be read once the menu is open, Escape closes the
    menu again (play resumes) and nothing is confirmed."""
    target = PAUSE_ROWS.index("BEACH SELECT")

    def read():
        return pause_row_steady(lambda: pause_row(disp))

    def give_up(why):
        inj.tap("Escape", hold)
        return why + "; Escape sent to close the pause menu (check the clock runs)"

    row = None
    for _ in range(4):
        inj.tap("Escape", hold)
        if wait_until(lambda: pause_row(disp) is not None, 4.0, poll=0.3):
            time.sleep(1.0)
            row = read()
            break
    if row is None:
        return "pause menu did not appear"
    for _ in range(12):
        if row == target:
            break
        inj.tap("Down" if row < target else "Up", hold)
        time.sleep(1.0)
        row = read()
        if row is None:
            return give_up("pause menu highlight lost")
    else:
        return give_up("could not reach BEACH SELECT in the pause menu")
    if read() != target:              # read once more: J on a wrong row cannot be undone
        return give_up("pause menu highlight moved off BEACH SELECT")
    say("pause menu: J on BEACH SELECT")
    inj.tap("j", hold)
    if not wait_until(lambda: screen(disp) == "beach", 15.0, poll=0.5):
        return "beach map did not appear after BEACH SELECT"
    time.sleep(1.5)
    return None


# The boat's menu panels (640x480 frame): the dark-blue panel body as
# (x0, y0, x1, y1). Only these two were captured; MULTIPLAYER, EXTRAS and
# OPTIONS read as None.
BOAT_PANELS = {"career": (87, 134, 282, 229), "freesurf": (198, 105, 392, 199)}


def boat_menu_rgb(rgb, w, h):
    """'career' or 'freesurf' for the boat menu panel in a 640x480 frame, else
    None. A panel is there when its body is mostly panel blue (text takes the
    rest) and the band 12..16 px outside it has none: a larger blue area (the
    pause menu, a loading screen) fails the second test."""
    if not rgb or w < 640 or h < 400:
        return None

    def blue(x, y):
        o = (y * w + x) * 3
        return _panel_blue(rgb[o], rgb[o + 1], rgb[o + 2])

    found = []
    for name, (x0, y0, x1, y1) in BOAT_PANELS.items():
        n = t = 0
        for y in range(y0, y1 + 1, 2):
            for x in range(x0, x1 + 1, 2):
                t += 1
                n += blue(x, y)
        if n < 0.55 * t:
            continue
        n = t = 0
        for y in range(y0 - 16, y1 + 17, 2):
            for x in range(x0 - 16, x1 + 17, 2):
                if x0 - 12 <= x <= x1 + 12 and y0 - 12 <= y <= y1 + 12:
                    continue
                t += 1
                n += blue(x, y)
        if n <= 0.08 * t:
            found.append(name)
    return found[0] if len(found) == 1 else None


def boat_menu(disp):
    return boat_menu_rgb(*disp.grab_rgb(disp.find(DESKTOP)))


def pick_beach(disp, inj, hold, name, say):
    """On the beach map, tap Right until `name` (a MAP_SPOTS name) is highlighted.
    Arrive at its spot from another spot, then tap Right once per beach listed
    before it at that spot. Returns None, or an error string."""
    want = name.strip().upper()
    spot = [i for i, (_, _, names) in enumerate(MAP_SPOTS) if want in names]
    if not spot:
        return "unknown beach %r (MAP_SPOTS names: %s)" % (
            name, ", ".join(n for _, _, ns in MAP_SPOTS for n in ns))
    spot = spot[0]
    extra = MAP_SPOTS[spot][2].index(want)

    def tap_right():
        inj.tap("Right", hold)
        time.sleep(1.5)
        return ring_spot(disp)

    cur = None
    for _ in range(20):              # the ring is drawn a moment after the map
        cur = ring_spot(disp)
        if cur is not None:
            break
        time.sleep(0.5)
    if cur is None:
        return "no highlight ring found on the beach map"
    left_target = cur != spot       # on the spot already: which beach is unknown
    for _ in range(60):
        if cur == spot and left_target:
            break
        cur = tap_right()
        if cur is None:
            return "highlight ring lost on the beach map"
        if cur != spot:
            left_target = True
    else:
        return "never reached %s on the beach map" % want
    for _ in range(extra):
        cur = tap_right()
        if cur != spot:
            return "%s: fewer beaches at its spot than MAP_SPOTS lists" % want
    say("beach select: %s highlighted" % want)
    return None


BEACH_ROWS = [
    "ANTARCTICA", "BELLS", "CORTESBANK", "GLAND", "JAWS", "JEFFERSONBAY",
    "MAVERICKS", "MUNDAKA", "PIPELINE", "SEBASTIAN", "TEAHUPOO", "TRESTLES",
    "INDOOR", "COSMOS", "CURRENSPOINT", "BELLSNIGHT", "GLAND2", "JAWSBIG",
    "KIRRA", "KIRRA2", "MAVBIG", "MUNDAKA2", "TEANIGHT", "TEAEVE", "OPENSEA",
]


if __name__ == "__main__":
    main()
