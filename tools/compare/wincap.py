"""Win32 helpers shared by the compare tools: find windows, place them, grab
their client areas off the screen, and read/write PNGs.

Standard library plus ctypes only, so nothing has to be installed.

Why screen capture rather than the window's own DC: the real game runs under
Wine in WSL and reaches the Windows desktop as a WSLg RAIL window drawn by
msrdc. Asking that window for its contents (GetDC/PrintWindow) gives back a
black rectangle, and the Bevy window's swapchain is not reliably in its DC
either. Copying the region of the *screen* where the client area sits gets
exactly what a person sees, at the cost of needing both windows visible and
unobscured -- which is why the launcher puts them side by side and the
capturer can pin them topmost.
"""

import ctypes
import ctypes.wintypes as wt
import struct
import zlib

user32 = ctypes.windll.user32
gdi32 = ctypes.windll.gdi32
kernel32 = ctypes.windll.kernel32

# Physical pixels everywhere, whatever the display scale.
try:
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))  # PER_MONITOR_AWARE_V2
except Exception:
    try:
        ctypes.windll.shcore.SetProcessDpiAwareness(2)
    except Exception:
        user32.SetProcessDPIAware()

user32.GetDC.restype = wt.HDC
user32.GetDC.argtypes = [wt.HWND]
user32.ReleaseDC.argtypes = [wt.HWND, wt.HDC]
gdi32.CreateCompatibleDC.restype = wt.HDC
gdi32.CreateCompatibleDC.argtypes = [wt.HDC]
gdi32.CreateCompatibleBitmap.restype = wt.HBITMAP
gdi32.CreateCompatibleBitmap.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int]
gdi32.SelectObject.restype = wt.HGDIOBJ
gdi32.SelectObject.argtypes = [wt.HDC, wt.HGDIOBJ]
gdi32.BitBlt.argtypes = [wt.HDC, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int,
                         wt.HDC, ctypes.c_int, ctypes.c_int, wt.DWORD]
gdi32.DeleteObject.argtypes = [wt.HGDIOBJ]
gdi32.DeleteDC.argtypes = [wt.HDC]
gdi32.GetDIBits.argtypes = [wt.HDC, wt.HBITMAP, wt.UINT, wt.UINT, ctypes.c_void_p,
                            ctypes.c_void_p, wt.UINT]
user32.PrintWindow.argtypes = [wt.HWND, wt.HDC, wt.UINT]
user32.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int,
                                ctypes.c_int, ctypes.c_int, wt.UINT]
user32.GetWindowTextLengthW.argtypes = [wt.HWND]
user32.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.GetClassNameW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
user32.IsWindowVisible.argtypes = [wt.HWND]
user32.GetClientRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
user32.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
user32.ClientToScreen.argtypes = [wt.HWND, ctypes.POINTER(wt.POINT)]
user32.IsWindow.argtypes = [wt.HWND]
user32.IsIconic.argtypes = [wt.HWND]
user32.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
user32.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]

HWND_TOP = wt.HWND(0)
HWND_TOPMOST = wt.HWND(-1)
HWND_NOTOPMOST = wt.HWND(-2)
SWP_NOSIZE = 0x0001
SWP_NOMOVE = 0x0002
SWP_NOZORDER = 0x0004
SWP_NOACTIVATE = 0x0010
SWP_SHOWWINDOW = 0x0040
SRCCOPY = 0x00CC0020
CAPTUREBLT = 0x40000000
PW_RENDERFULLCONTENT = 0x00000002
SW_RESTORE = 9

# The rebuild's Bevy title is "KSPS viewer — <stash>". The real game sits in a
# Wine virtual desktop named "ksps", which WSLg titles "ksps - Wine desktop",
# usually with " (Ubuntu)" appended by the RAIL client.
REAL_TITLE = "Wine desktop"
OURS_TITLE = "KSPS viewer"


def window_text(hwnd):
    n = user32.GetWindowTextLengthW(hwnd)
    buf = ctypes.create_unicode_buffer(n + 1)
    user32.GetWindowTextW(hwnd, buf, n + 1)
    return buf.value


def class_name(hwnd):
    buf = ctypes.create_unicode_buffer(256)
    user32.GetClassNameW(hwnd, buf, 256)
    return buf.value


def windows():
    """Every visible top-level window as (hwnd, title, class)."""
    out = []
    proc = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)

    def cb(hwnd, _):
        if user32.IsWindowVisible(hwnd):
            t = window_text(hwnd)
            if t:
                out.append((hwnd, t, class_name(hwnd)))
        return True

    user32.EnumWindows(proc(cb), 0)
    return out


def find(substr):
    """First visible top-level window whose title contains `substr`."""
    for hwnd, title, _ in windows():
        if substr.lower() in title.lower():
            return hwnd
    return None


def client_rect(hwnd):
    """Client area in screen coordinates: (x, y, w, h)."""
    r = wt.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(r))
    p = wt.POINT(0, 0)
    user32.ClientToScreen(hwnd, ctypes.byref(p))
    return p.x, p.y, r.right - r.left, r.bottom - r.top


def window_rect(hwnd):
    r = wt.RECT()
    user32.GetWindowRect(hwnd, ctypes.byref(r))
    return r.left, r.top, r.right - r.left, r.bottom - r.top


def place_client(hwnd, x, y, w, h):
    """Move/resize so the *client area* lands at (x, y) with size (w, h).

    Works from the measured frame thickness rather than AdjustWindowRect,
    because the RAIL window's decorations are not the standard ones.
    """
    if user32.IsIconic(hwnd):
        user32.ShowWindow(hwnd, SW_RESTORE)
    for _ in range(3):  # a resize can change the frame; converge
        wx, wy, ww, wh = window_rect(hwnd)
        cx, cy, cw, ch = client_rect(hwnd)
        left, top = cx - wx, cy - wy
        extra_w, extra_h = ww - cw, wh - ch
        user32.SetWindowPos(hwnd, HWND_TOP, x - left, y - top,
                            w + extra_w, h + extra_h, SWP_SHOWWINDOW)
        kernel32.Sleep(150)
        if client_rect(hwnd) == (x, y, w, h):
            return True
    return client_rect(hwnd) == (x, y, w, h)


def move_client(hwnd, x, y):
    """Move without resizing, client area to (x, y)."""
    wx, wy, _, _ = window_rect(hwnd)
    cx, cy, _, _ = client_rect(hwnd)
    user32.SetWindowPos(hwnd, HWND_TOP, x - (cx - wx), y - (cy - wy), 0, 0,
                        SWP_NOSIZE | SWP_SHOWWINDOW)


def square_corners(hwnd):
    """Turn off Windows 11's rounded window corners, which otherwise cut into
    the bottom corners of a captured client area. Best effort."""
    v = ctypes.c_int(1)  # DWMWCP_DONOTROUND
    try:
        ctypes.windll.dwmapi.DwmSetWindowAttribute(ctypes.c_void_p(hwnd), 33, ctypes.byref(v), 4)
    except Exception:
        pass


def set_topmost(hwnd, on):
    user32.SetWindowPos(hwnd, HWND_TOPMOST if on else HWND_NOTOPMOST, 0, 0, 0, 0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [("biSize", wt.DWORD), ("biWidth", wt.LONG), ("biHeight", wt.LONG),
                ("biPlanes", wt.WORD), ("biBitCount", wt.WORD),
                ("biCompression", wt.DWORD), ("biSizeImage", wt.DWORD),
                ("biXPelsPerMeter", wt.LONG), ("biYPelsPerMeter", wt.LONG),
                ("biClrUsed", wt.DWORD), ("biClrImportant", wt.DWORD)]


class Grabber:
    """Reusable GDI objects for repeated grabs of one size."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.screen = user32.GetDC(None)
        self.mem = gdi32.CreateCompatibleDC(self.screen)
        self.bmp = gdi32.CreateCompatibleBitmap(self.screen, w, h)
        self.old = gdi32.SelectObject(self.mem, self.bmp)
        self.bi = BITMAPINFOHEADER()
        self.bi.biSize = ctypes.sizeof(BITMAPINFOHEADER)
        self.bi.biWidth = w
        self.bi.biHeight = -h  # top-down rows
        self.bi.biPlanes = 1
        self.bi.biBitCount = 32
        self.buf = ctypes.create_string_buffer(w * h * 4)

    def _read(self):
        gdi32.GetDIBits(self.mem, self.bmp, 0, self.h, self.buf, ctypes.byref(self.bi), 0)
        return self.buf.raw

    def screen_region(self, x, y):
        """BGRA bytes of the w x h screen region at (x, y)."""
        gdi32.BitBlt(self.mem, 0, 0, self.w, self.h, self.screen, x, y, SRCCOPY | CAPTUREBLT)
        return self._read()

    def print_window(self, hwnd):
        """BGRA bytes via PrintWindow (whole window, not just client)."""
        user32.PrintWindow(hwnd, self.mem, PW_RENDERFULLCONTENT)
        return self._read()

    def close(self):
        gdi32.SelectObject(self.mem, self.old)
        gdi32.DeleteObject(self.bmp)
        gdi32.DeleteDC(self.mem)
        user32.ReleaseDC(None, self.screen)


FRAME_GREY = 191  # the Wine desktop window's decoration grey under WSLg


def find_framed_content(rgb, w, h):
    """Locate the game picture inside a grab of the real game's RAIL window.

    The RAIL window is bigger than what it shows: a transparent shadow margin
    (black in a PrintWindow grab), then Wine's grey frame and title bar, then
    the virtual desktop. Returns (x, y, w, h) of the desktop inside the grab,
    or None if the grey frame is not where it should be.
    """
    def grey(x, y):
        i = (y * w + x) * 3
        return rgb[i] == rgb[i + 1] == rgb[i + 2] == FRAME_GREY

    def inner_edge(coords):
        """Walk coords from outside in: past non-grey, past grey, stop."""
        seen = False
        for n, (x, y) in enumerate(coords):
            g = grey(x, y)
            if g:
                seen = True
            elif seen:
                return n
        return None

    my, mx = h // 2, w // 2
    left = inner_edge([(x, my) for x in range(w)])
    right = inner_edge([(x, my) for x in range(w - 1, -1, -1)])
    bottom = inner_edge([(mx, y) for y in range(h - 1, -1, -1)])
    if None in (left, right, bottom):
        return None
    x0, x1, y1 = left, w - right, h - bottom  # x1/y1 exclusive
    # Top: the title bar has text and icons in it, so take, over several
    # columns, the first row from which 24 rows in a row are all non-grey.
    tops = []
    for cx in range(x0 + 4, x1 - 4, max(1, (x1 - x0) // 16)):
        run, start = 0, None
        for y in range(h):
            if grey(cx, y):
                run, start = 0, None
            else:
                if start is None:
                    start = y
                run += 1
                if run >= 24 and start > 0 and any(grey(cx, yy) for yy in range(0, start)):
                    tops.append(start)
                    break
    if not tops:
        return None
    y0 = max(set(tops), key=tops.count)
    return x0, y0, x1 - x0, y1 - y0


class Target:
    """One window to grab, cropped to a rect given relative to its window rect.

    method "print" uses PrintWindow (works when the window is covered, and is
    what makes the WSLg window come out with content); "screen" copies the
    screen region (needs the window visible and on top).
    """

    def __init__(self, hwnd, crop, method="print"):
        self.hwnd, self.method = hwnd, method
        self.ox, self.oy, self.w, self.h = crop
        _, _, ww, wh = window_rect(hwnd)
        self.ww, self.wh = ww, wh
        self.g = Grabber(ww, wh) if method == "print" else Grabber(self.w, self.h)

    def grab(self):
        """RGB bytes, self.w x self.h."""
        if self.method == "screen":
            wx, wy, _, _ = window_rect(self.hwnd)
            return bgra_to_rgb(self.g.screen_region(wx + self.ox, wy + self.oy), self.w, self.h)
        full = self.g.print_window(self.hwnd)
        rs = self.ww * 4
        rows = b"".join(full[(self.oy + y) * rs + self.ox * 4:(self.oy + y) * rs + (self.ox + self.w) * 4]
                        for y in range(self.h))
        return bgra_to_rgb(rows, self.w, self.h)

    def screen_rect(self):
        wx, wy, _, _ = window_rect(self.hwnd)
        return wx + self.ox, wy + self.oy, self.w, self.h

    def close(self):
        self.g.close()


def real_target(hwnd, method="print"):
    """Target for the real game: the virtual desktop inside the RAIL window."""
    _, _, ww, wh = window_rect(hwnd)
    g = Grabber(ww, wh)
    rgb = bgra_to_rgb(g.print_window(hwnd), ww, wh)
    g.close()
    crop = find_framed_content(rgb, ww, wh)
    if crop is None:
        raise RuntimeError("could not find the Wine desktop's grey frame in the real game's window")
    return Target(hwnd, crop, method)


def ours_target(hwnd, method="print"):
    """Target for the rebuild: its client area."""
    wx, wy, _, _ = window_rect(hwnd)
    cx, cy, cw, ch = client_rect(hwnd)
    return Target(hwnd, (cx - wx, cy - wy, cw, ch), method)


def bgra_to_rgb(bgra, w, h):
    n = w * h
    rgb = bytearray(n * 3)
    rgb[0::3] = bgra[2::4]
    rgb[1::3] = bgra[1::4]
    rgb[2::3] = bgra[0::4]
    return bytes(rgb)


def is_blank(rgb, threshold=8):
    """True if a sparse sample of the image is all near-black."""
    step = max(3, (len(rgb) // 3 // 4096) * 3)
    return max(rgb[0::step] + rgb[1::step] + rgb[2::step], default=0) < threshold


def write_png(path, rgb, w, h, level=1):
    """8-bit RGB PNG, filter 0 on every row."""
    stride = w * 3
    raw = b"".join(b"\x00" + rgb[i * stride:(i + 1) * stride] for i in range(h))

    def chunk(tag, data):
        return (struct.pack(">I", len(data)) + tag + data
                + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF))

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(raw, level)))
        f.write(chunk(b"IEND", b""))


def read_png(path):
    """Read an 8-bit RGB/RGBA non-interlaced PNG -> (rgb bytes, w, h).

    Handles all five row filters, so it reads more than what write_png makes,
    but only the common colour types.
    """
    with open(path, "rb") as f:
        data = f.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", path
    pos, idat = 8, []
    while pos < len(data):
        n, tag = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if tag == b"IHDR":
            w, h, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and ctype in (2, 6) and not interlace, path
        elif tag == b"IDAT":
            idat.append(body)
        pos += 12 + n
    bpp = 3 if ctype == 2 else 4
    stride = w * bpp
    raw = zlib.decompress(b"".join(idat))
    out = bytearray(h * stride)
    prev = bytearray(stride)
    for y in range(h):
        ft = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        if ft == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif ft == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif ft == 3:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 255
        elif ft == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        out[y * stride:(y + 1) * stride] = line
        prev = line
    if bpp == 4:
        rgb = bytearray(w * h * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = out[0::4], out[1::4], out[2::4]
        out = rgb
    return bytes(out), w, h
