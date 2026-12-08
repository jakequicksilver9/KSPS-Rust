"""X11-side grabber for the real game. Runs *inside WSL* with python3.

    python3 xgrab.py --out DIR [--start EPOCH] --interval S --count N [--window NAME]

Without --start it prints READY and reads the start epoch from stdin.
    python3 xgrab.py --probe            # print X windows and one frame's stats

Why this exists: under WSLg the game's window reaches the Windows desktop
through RDP RAIL in "copy mode", and there it repaints only ~3 times a second
even though the game draws ~30. Reading the window straight out of the X
server (XGetImage) sees every frame. capture.py starts this with a wall-clock
start time and the same interval, so its ticks line up with the Windows-side
grabs of the rebuild; WSL2 keeps its clock synced to the host's, and
capture.py measures and records the offset.

Standard library + ctypes against libX11 (present because Wine needs it).
"""

import argparse
import concurrent.futures as cf
import ctypes
import ctypes.util
import os
import shutil
import struct
import sys
import tempfile
import time
import zlib

X = ctypes.CDLL(ctypes.util.find_library("X11") or "libX11.so.6")
X.XOpenDisplay.restype = ctypes.c_void_p
X.XOpenDisplay.argtypes = [ctypes.c_char_p]
X.XDefaultRootWindow.restype = ctypes.c_ulong
X.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
X.XQueryTree.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong),
                         ctypes.POINTER(ctypes.c_ulong), ctypes.POINTER(ctypes.POINTER(ctypes.c_ulong)),
                         ctypes.POINTER(ctypes.c_uint)]
X.XFetchName.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_char_p)]
X.XGetImage.restype = ctypes.c_void_p
X.XGetImage.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint,
                        ctypes.c_uint, ctypes.c_ulong, ctypes.c_int]
X.XFree.argtypes = [ctypes.c_void_p]
X.XGetGeometry.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(ctypes.c_ulong)] + \
    [ctypes.POINTER(ctypes.c_int)] * 2 + [ctypes.POINTER(ctypes.c_uint)] * 4
ZPIXMAP = 2


class XImage(ctypes.Structure):
    _fields_ = [("width", ctypes.c_int), ("height", ctypes.c_int), ("xoffset", ctypes.c_int),
                ("format", ctypes.c_int), ("data", ctypes.c_void_p), ("byte_order", ctypes.c_int),
                ("bitmap_unit", ctypes.c_int), ("bitmap_bit_order", ctypes.c_int),
                ("bitmap_pad", ctypes.c_int), ("depth", ctypes.c_int),
                ("bytes_per_line", ctypes.c_int), ("bits_per_pixel", ctypes.c_int)]


def windows(d):
    out = []

    def walk(w):
        name = ctypes.c_char_p()
        if X.XFetchName(d, w, ctypes.byref(name)) and name.value:
            out.append((w, name.value.decode("latin-1")))
        r, p, n = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.c_uint()
        ch = ctypes.POINTER(ctypes.c_ulong)()
        if X.XQueryTree(d, w, ctypes.byref(r), ctypes.byref(p), ctypes.byref(ch), ctypes.byref(n)):
            kids = [ch[i] for i in range(n.value)]
            if ch:
                X.XFree(ch)
            for k in kids:
                walk(k)

    walk(X.XDefaultRootWindow(d))
    return out


def geometry(d, w):
    root = ctypes.c_ulong()
    x, y = ctypes.c_int(), ctypes.c_int()
    ww, hh, bw, depth = ctypes.c_uint(), ctypes.c_uint(), ctypes.c_uint(), ctypes.c_uint()
    X.XGetGeometry(d, w, ctypes.byref(root), ctypes.byref(x), ctypes.byref(y), ctypes.byref(ww),
                   ctypes.byref(hh), ctypes.byref(bw), ctypes.byref(depth))
    return ww.value, hh.value


def grab(d, w, width, height):
    """RGB bytes of the window, or None."""
    p = X.XGetImage(d, w, 0, 0, width, height, 0xFFFFFFFF, ZPIXMAP)
    if not p:
        return None
    im = XImage.from_address(p)
    assert im.bits_per_pixel == 32, im.bits_per_pixel
    bpl = im.bytes_per_line
    raw = ctypes.string_at(im.data, bpl * height)
    # XDestroyImage is a macro; free the image's two allocations directly.
    X.XFree(ctypes.c_void_p(im.data))
    X.XFree(ctypes.c_void_p(p))
    if bpl != width * 4:
        raw = b"".join(raw[y * bpl:y * bpl + width * 4] for y in range(height))
    rgb = bytearray(width * height * 3)
    rgb[0::3], rgb[1::3], rgb[2::3] = raw[2::4], raw[1::4], raw[0::4]  # BGRX little-endian
    return bytes(rgb)


def write_png(path, rgb, w, h, level=1):
    stride = w * 3
    raw = b"".join(b"\x00" + rgb[i * stride:(i + 1) * stride] for i in range(h))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    tmp = path + ".tmp"
    with open(tmp, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                + chunk(b"IDAT", zlib.compress(raw, level)) + chunk(b"IEND", b""))
    os.replace(tmp, path)


def pick(d, name):
    for w, n in windows(d):
        if n == name:
            return w
    for w, n in windows(d):
        if name.lower() in n.lower():
            return w
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out")
    ap.add_argument("--start", type=float, help="wall-clock epoch seconds of tick 0")
    ap.add_argument("--interval", type=float, default=0.1)
    ap.add_argument("--count", type=int, default=50)
    ap.add_argument("--window", default="ksps - Wine Desktop")
    ap.add_argument("--display", default=os.environ.get("DISPLAY", ":0"))
    ap.add_argument("--probe", action="store_true")
    a = ap.parse_args()

    d = X.XOpenDisplay(a.display.encode())
    if not d:
        sys.exit(f"cannot open X display {a.display}")
    w = pick(d, a.window)
    if a.probe:
        for win, n in windows(d):
            print(hex(win), repr(n), geometry(d, win))
        if w:
            gw, gh = geometry(d, w)
            img = grab(d, w, gw, gh)
            print("picked", hex(w), gw, gh, "max byte", max(img[::97]) if img else None)
        return
    if not w:
        sys.exit(f"no X window named {a.window!r}")
    gw, gh = geometry(d, w)
    os.makedirs(a.out, exist_ok=True)
    if a.start is None:
        # Handshake for capture.py: say we are ready, then read tick 0's
        # wall-clock time (already on this side's clock) from stdin. This
        # keeps wsl.exe's variable start-up time out of the schedule.
        print("READY", flush=True)
        a.start = float(sys.stdin.readline())
    # Stage on the distro's own disk: writing straight to /mnt/c goes over 9p
    # and can stall the loop. Frames are moved to --out after the last tick.
    stage = tempfile.mkdtemp(prefix="xgrab-")
    pool = cf.ThreadPoolExecutor(max_workers=2)
    futs, rows = [], []
    for i in range(a.count):
        due = a.start + i * a.interval
        now = time.time()
        if due > now:
            time.sleep(due - now)
        t = time.time()
        img = grab(d, w, gw, gh)
        rows.append((i, t, (time.time() - t) * 1000))
        if img is None:
            print(f"tick {i}: XGetImage failed", file=sys.stderr)
            continue
        futs.append(pool.submit(write_png, os.path.join(stage, f"{i:05d}.png"), img, gw, gh))
    for f in futs:
        f.result()
    pool.shutdown()
    for n in sorted(os.listdir(stage)):
        shutil.move(os.path.join(stage, n), os.path.join(a.out, n))
    os.rmdir(stage)
    # One line per tick on stdout: index, wall-clock time of the grab, how
    # long XGetImage took (ms).
    for i, t, ms in rows:
        print(f"{i},{t:.4f},{ms:.1f}")
    print(f"# size {gw}x{gh}", file=sys.stderr)


if __name__ == "__main__":
    main()
