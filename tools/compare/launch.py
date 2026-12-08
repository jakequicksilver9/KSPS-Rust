"""Start the real game and the rebuild on the same beach, side by side.

    python tools/compare/launch.py [--beach BELLS] [--size 640x480] [--demo]

- The real game is started through launch_real.sh in WSL only if no ksps.exe
  is already running there. Nothing is ever killed.
- The rebuild is started only if no "KSPS viewer" window is open.
- Both windows are then placed with their client areas side by side, at the
  same client size (the real game's virtual desktop size; the rebuild is
  resized to match).

The real game boots to its menus; picking the beach there is still a human
job. The rebuild loads the beach given here directly.
"""

import argparse
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wincap  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
VIEWER = os.path.join(REPO, "target", "debug", "ksps-viewer.exe")
CARGO = os.path.expanduser(r"~\.cargo\bin\cargo.exe")
DETACH = 0x00000008 | 0x00000200 | 0x08000000  # DETACHED | NEW_GROUP | NO_WINDOW


def real_running():
    r = subprocess.run(["wsl.exe", "-d", "Ubuntu", "--", "pgrep", "-f", r"ksps\.exe"],
                       capture_output=True, text=True)
    return r.returncode == 0


def wait_for(title, seconds):
    end = time.time() + seconds
    while time.time() < end:
        hwnd = wincap.find(title)
        if hwnd:
            return hwnd
        time.sleep(0.5)
    return None


def start_real(size):
    if real_running():
        print("real: already running, not touching it")
        return
    print("real: starting under Wine")
    subprocess.Popen(["wsl.exe", "-d", "Ubuntu", "--", "bash",
                      "/mnt/c/Projs/KSPS/tools/compare/launch_real.sh", size],
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                     stderr=subprocess.DEVNULL, creationflags=DETACH)


def start_ours(beach, demo, build, release):
    if wincap.find(wincap.OURS_TITLE):
        print("ours: viewer window already open, reusing it")
        return
    viewer = VIEWER.replace(os.sep + "debug" + os.sep, os.sep + "release" + os.sep) if release else VIEWER
    if build or not os.path.exists(viewer):
        cmd = [CARGO, "build", "-p", "ksps-viewer"] + (["--release"] if release else [])
        print("ours: " + " ".join(cmd[1:]))
        subprocess.run(cmd, cwd=REPO, check=True)
    st2 = f"Kelly Slater's Pro Surfer/Game/Data/BEACHES/{beach.upper()}.ST2"
    env = dict(os.environ)
    if demo:
        env["KSPS_DEMO"] = "1"
    for k in ("KSPS_CAPTURE", "KSPS_CAPTURE_EVERY", "KSPS_CAPTURE_COUNT"):
        env.pop(k, None)  # the viewer's own capture exits when done
    log = open(os.path.join(REPO, "captures", "compare", "viewer.log"), "w")
    print(f"ours: starting viewer on {st2}")
    subprocess.Popen([viewer, st2], cwd=REPO, env=env, stdin=subprocess.DEVNULL,
                     stdout=log, stderr=subprocess.STDOUT, creationflags=DETACH)


def arrange(x0=16, y0=64, gap=16, size=None, timeout=90):
    real = wait_for(wincap.REAL_TITLE, timeout)
    ours = wait_for(wincap.OURS_TITLE, timeout)
    if not real:
        print(f"real: no window titled *{wincap.REAL_TITLE}* after {timeout}s")
    if not ours:
        print(f"ours: no window titled *{wincap.OURS_TITLE}* after {timeout}s")
    if not (real and ours):
        print("visible windows:", *[f"  {t!r} [{c}]" for _, t, c in wincap.windows()], sep="\n")
        return None
    # The real window is a WSLg RAIL window: shadow margin, Wine's frame and
    # title bar, then the game's virtual desktop. Only move it -- its size is
    # the desktop size launch_real.sh chose -- so that the *picture* lands at
    # (x0, y0), then give the rebuild a client area the same size beside it.
    rt = wincap.real_target(real)
    wx, wy, _, _ = wincap.window_rect(real)
    wincap.user32.SetWindowPos(real, wincap.HWND_TOP, x0 - rt.ox, y0 - rt.oy, 0, 0,
                               wincap.SWP_NOSIZE | wincap.SWP_SHOWWINDOW)
    time.sleep(0.4)
    rx, ry, rw, rh = rt.screen_rect()
    if size and size != (rw, rh):
        print(f"note: real game's picture is {rw}x{rh}, not the {size[0]}x{size[1]} asked for "
              "(it was already running at that size)")
    wincap.square_corners(ours)
    ok = wincap.place_client(ours, rx + rw + gap, ry, rw, rh)
    rt.close()
    print(f"real: {wincap.window_text(real)!r} picture at {(rx, ry, rw, rh)}")
    print(f"ours: {wincap.window_text(ours)!r} client at {wincap.client_rect(ours)}"
          + ("" if ok else "  (did not reach the requested size)"))
    return real, ours


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--beach", default="BELLS", help="beach stash name for the rebuild (default BELLS)")
    ap.add_argument("--size", default="640x480", help="real game's virtual desktop size, WxH")
    ap.add_argument("--demo", action="store_true", help="start the rebuild's demo replay (KSPS_DEMO=1)")
    ap.add_argument("--build", action="store_true", help="cargo build the viewer first")
    ap.add_argument("--release", action="store_true",
                    help="use target/release (the debug build draws only ~9 fps; built if missing)")
    ap.add_argument("--arrange-only", action="store_true", help="do not start anything, just place windows")
    a = ap.parse_args()
    os.makedirs(os.path.join(REPO, "captures", "compare"), exist_ok=True)
    if not a.arrange_only:
        start_real(a.size)
        start_ours(a.beach, a.demo, a.build, a.release)
    size = tuple(int(v) for v in a.size.lower().split("x"))
    if not arrange(size=size):
        sys.exit(1)


if __name__ == "__main__":
    main()
