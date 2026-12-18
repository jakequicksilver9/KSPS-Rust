#!/usr/bin/env python
"""Web drift and budgets: the browser build against the native drift baseline.

    py tools/drift/web_check.py replay   --dist DIR --out DIR [--base B] [--input carve] [--seed 1]
    py tools/drift/web_check.py budgets  --dist DIR --out DIR [--mbit 50]
    py tools/drift/web_check.py nowebgpu --dist DIR --out DIR
    py tools/drift/web_check.py failures --dist DIR --out DIR
    py tools/drift/web_check.py wasmpin  --dist DIR --out DIR
    py tools/drift/web_check.py guide    --dist DIR --out DIR   (screenshots of the controls guide)
    py tools/drift/web_check.py touch    --dist DIR --out DIR   (touch controls, emulated; screenshots)
    py tools/drift/web_check.py shaders  --dist DIR --out DIR   (every WGSL module, as Safari checks it)
    py tools/drift/web_check.py --budgets ...   (the same as `budgets`; --replay, --no-webgpu likewise)
    py tools/drift/web_check.py test-dist --out DIR [--wasm target/wasm32-unknown-unknown/web/ksps_web.wasm]

Every run starts its own two local servers (127.0.0.1, random ports, stopped
at the end): the pack (tools/deploy/serve_pack.py over target/pack) and the
page (the dist directory: trunk's target/web-dist, or a test dist). The page
server sends the .wasm and .js brotli-compressed (quality 9, made once with
node's zlib and kept under <out>/br-cache) when the browser accepts it, as the
site's host would. Then it drives headed Chromium on the real GPU (Playwright,
--enable-unsafe-webgpu) with crates/ksps-web/tools/drive.mjs.

replay: `?replay=<input>&seed=<n>&capture=1` plays tools/drift/inputs/<input>.csv
(the file the native drift run plays) at the fixed tick with a fixed seed, the
guide and panel hidden, at 1280x720. It passes when
  - the telemetry CSV is byte-identical to the native baseline's
    (<base>/SEBASTIAN-<input>.telemetry.csv), and
  - each of the 8 frames has SSIM >= SSIM_MIN against the baseline's frame.
The baseline is captures/drift/base2 (the stick-level replay through
PlayerInput, seed 1, guide hidden; every game commit since G1a has been
checked no-drift against it). The camera trace is compared too and reported,
not gated (camera maths is not the engine's; E3 settled only the engine's).

budgets: a clean profile (fresh context, cache disabled) under CDP
Network.emulateNetworkConditions at --mbit (50) and 20 ms latency; passes when
the first responsive ride frame (the first frame with an engine tick after
which no frame takes over 100 ms for 2 s, timed from navigation) comes in
under FIRST_RIDE_S. The stalls counted from the first tick (full length) and
the longest frame after the responsive one are reported. Then, unthrottled,
frame times at 1920x1080 over --secs (30 s; reported: mean, p50, p95, p99, max; and again without the stalls, frames over
250 ms, which are listed). --trace FILE writes a Chrome trace of the start
and the first seconds of the ride (diagnosis). --visits 2 measures a
returning visit as well: the runs share one browser profile kept on disk
(<out>/profile, made afresh). Visit 1 is set up as a lone run is (the page
`no-store`, the cache disabled over CDP); then an unmeasured, unthrottled
load fills the profile's HTTP cache (the page server now lets the browser
keep the page and the wasm and revalidate them, as the site's host does),
and visit 2 starts with the HTTP cache, Chrome's compiled wasm and its GPU
shader cache warm (--trace: Chrome's start-up trace of each,
FILE.visit<n>.json). Each visit's budget is reported; the gate is the first
visit's. Each run lists every resource's timing and the page's and the
game's start-up marks (`ksps:*`) in its w3-budgets.json (the loader trace). --drive-arg=--pipelines=1 writes
every shader module and pipeline the page made (<out>[/visit<n>]/pipelines.json
and wgsl/), for finding which pipeline variants the start-up compiles.

failures: the start's files cannot be had, twice: no pack server (the page
pointed at a port nothing serves), and a damaged copy of the pack (made under
<out>/damaged: SEBASTIAN's stash replaced by a valid brotli stream of other
bytes, so it arrives but fails its size and hash). Passes when the page shows
the loader's own text for each (UNREACHABLE; "...damaged...") rather than
only that the game stopped.

wasmpin: the wasm is the build's, whatever the link says (index.html,
fetchWasm). A site is made from the dist (tools/deploy/site.py, under
<out>/pin) whose wasm is on a "good" pack host; an "evil" pack host serves
the real data but, as app/<the same name>, a different (valid, tiny) wasm.
The page is served twice: on 127.0.0.2 (a loopback address Chromium treats as
a secure context but the page does not count as local, so it stands for the
deployed site; no hosts file needed) and on 127.0.0.1 (local). Passes when
  - 127.0.0.2 with ?pack=<evil>: the game starts (first tick) on the good
    host's wasm, and the evil host was never asked for app/;
  - 127.0.0.1 with ?pack=<evil>: the wasm is fetched from the evil host (the
    local exemption) and the page refuses it (NOT_THIS_GAME): hash mismatch;
  - 127.0.0.2 with the good host's app/ file swapped for the evil one: refused
    the same way.

touch: Playwright's touch emulation (isMobile, hasTouch; multi-touch through
CDP Input.dispatchTouchEvent). Landscape 844x390: touch mode is on at the
start (coarse pointer); a left thumb dragged right and a right thumb on Jump
reach the engine in one tick record (stick x 1 and the Jump bit), and the
rider then moves otherwise than in the no-touch second before; a cancelled
finger lets go; a finger on Grab (circle) and another on Floater (triangle)
hold both bits in one record, and the empty top right cell (no F+G chip)
presses nothing; the pause button opens the menu with Resume and Controls
first, every row 44 px, no Exit item while windowed, the current beach's row
on screen; Controls shows its view and a tap goes back; a tapped beach row
switches beach; the Fullscreen corner button (the page's own pointerup)
enters fullscreen and hides, and the menu then offers Exit fullscreen, which
leaves it (the corner comes back). 667x375: steer and jump reach the engine.
Portrait 390x844: once the loading screen is gone the panel shows (published
from the panel itself), the ride waits (paused, no tick for 2 s) with no menu,
and runs again once turned. A tablet (1180x820, and upright) keeps playing. No
Fullscreen API: no corner button and no Exit item. Desktop 1280x720 (no
touch): touch mode off, the corner pill shown, no Exit item while windowed,
the pill clicked enters fullscreen and hides, and Exit, clicked, leaves.
Screenshots: <out>/touch-*.png.

shaders: the replay's run (--input, --seed) with drive.mjs --pipelines=1
keeps every WGSL module the page gives the browser (<out>/shaders/wgsl/);
`cargo run -p ksps-web --example wgsl_lets` parses and validates each with
naga and lists every `let` whose type is a texture, a sampler or a binding
array of them (WebKit refuses such a let: "'texture_2d<f32>' cannot be used
as the type of a 'let'"; Chrome and naga accept it, so only this sees it).
Passes when the page ran with no error, at least SHADERS_MIN modules came,
naga checked every one and none has such a let.

nowebgpu: Chromium with the GPU off (--disable-gpu: Chromium 1254 keeps
navigator.gpu whatever the feature flags say, so this is the "no adapter" path
of the page's check); passes when the page shows the WebGPU message with a
device line under it (the one for Chromium here; the page's lines for other
devices' user agents are checked too) and fetched no wasm.

Needs: node, Playwright's node module (--playwright DIR or KSPS_PLAYWRIGHT: the
directory holding node_modules/playwright) and its Chromium (--chrome, else the
newest under %LOCALAPPDATA%/ms-playwright), numpy and Pillow. Local only:
nothing is uploaded.
"""
import argparse
import functools
import http.server
import json
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import threading
import time
import urllib.parse

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
DRIVE = ROOT / "crates" / "ksps-web" / "tools" / "drive.mjs"
BEACH = "SEBASTIAN"
# Frames: structural similarity (grey levels, 7x7 window, as skimage's
# defaults) of each web frame against the native one. The native drift
# guard's per-pixel tolerance does not apply across GPUs' backends.
SSIM_MIN = 0.98
FRAMES = 8
FIRST_RIDE_S = 10.0
MBIT = 50
# A ride's page makes some dozens of WGSL modules; fewer means the hook
# missed them.
SHADERS_MIN = 10
NO_WEBGPU = "This needs WebGPU: current Chrome, Edge, Safari or Firefox"


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


# --------------------------------------------------------------------------
# The page server
# --------------------------------------------------------------------------

def brotli_file(src, cache):
    """<cache>/<name>.br for src (quality 9, node's zlib), made once."""
    cache.mkdir(parents=True, exist_ok=True)
    dst = cache / (src.name + ".br")
    stamp = cache / (src.name + ".src")
    key = f"{src.stat().st_size}:{src.stat().st_mtime_ns}"
    if dst.is_file() and stamp.is_file() and stamp.read_text() == key:
        return dst
    js = ("const z=require('zlib'),fs=require('fs');"
          "const b=z.brotliCompressSync(fs.readFileSync(process.argv[1]),{params:{"
          "[z.constants.BROTLI_PARAM_QUALITY]:9,[z.constants.BROTLI_PARAM_SIZE_HINT]:fs.statSync(process.argv[1]).size}});"
          "fs.writeFileSync(process.argv[2],b);")
    print(f"  brotli q9 {src.name} ...", flush=True)
    subprocess.run(["node", "-e", js, str(src), str(dst)], check=True)
    stamp.write_text(key)
    return dst


class PageHandler(http.server.SimpleHTTPRequestHandler):
    br = {}  # url path -> .br file
    # Cacheable with revalidation (no-cache plus validators, as the site's
    # host serves it) instead of no-store: a returning visit's run.
    revalidate = False

    def log_message(self, *a):
        pass

    def guess_type(self, path):
        if path.endswith(".wasm"):
            return "application/wasm"
        if path.endswith(".js"):
            return "text/javascript"
        return super().guess_type(path)

    def end_headers(self):
        self.send_header("Cache-Control", "no-cache" if self.revalidate else "no-store")
        self.send_header("Timing-Allow-Origin", "*")
        super().end_headers()

    def do_GET(self):
        path = urllib.parse.urlsplit(self.path).path
        br = self.br.get(path)
        if br and "br" in self.headers.get("Accept-Encoding", ""):
            st = br.stat()
            etag = f'"{st.st_size:x}-{st.st_mtime_ns:x}"'
            lm = self.date_time_string(int(st.st_mtime))
            if self.revalidate and (self.headers.get("If-None-Match") == etag
                                    or self.headers.get("If-Modified-Since") == lm):
                self.send_response(304)
                self.send_header("ETag", etag)
                self.send_header("Vary", "Accept-Encoding")
                self.end_headers()
                return
            data = br.read_bytes()
            self.send_response(200)
            if self.revalidate:
                self.send_header("ETag", etag)
                self.send_header("Last-Modified", lm)
            self.send_header("Content-Type", self.guess_type(path))
            self.send_header("Content-Encoding", "br")
            self.send_header("Vary", "Accept-Encoding")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)
            return
        super().do_GET()


def serve_page(dist, cache, revalidate=False, host="127.0.0.1"):
    br = {}
    for p in dist.iterdir():
        if p.suffix in (".wasm", ".js") and p.is_file():
            br["/" + p.name] = brotli_file(p, cache)
    handler = type("H", (PageHandler,), {"br": br, "revalidate": revalidate})
    srv = http.server.ThreadingHTTPServer((host, 0), functools.partial(handler, directory=str(dist)))
    # Switched between visits (`revalidate`).
    srv.handler = handler
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def serve_pack(pack):
    port = free_port()
    p = subprocess.Popen([sys.executable, str(ROOT / "tools" / "deploy" / "serve_pack.py"),
                          "--root", str(pack), "--port", str(port)],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=0.2):
                return p, port
        except OSError:
            time.sleep(0.1)
    p.kill()
    sys.exit("the pack server did not start")


# --------------------------------------------------------------------------
# The browser
# --------------------------------------------------------------------------

def find_chrome(arg):
    if arg:
        return arg
    base = pathlib.Path(os.environ.get("LOCALAPPDATA", "")) / "ms-playwright"
    for d in sorted(base.glob("chromium-*"), key=lambda p: int(p.name.split("-")[1]), reverse=True):
        exe = d / "chrome-win64" / "chrome.exe"
        if exe.is_file():
            return str(exe)
    return None


def drive(a, mode, url, out, extra=()):
    pw = a.playwright or os.environ.get("KSPS_PLAYWRIGHT")
    if not pw or not (pathlib.Path(pw) / "node_modules" / "playwright").is_dir():
        sys.exit("no Playwright: pass --playwright DIR (holding node_modules/playwright) or set KSPS_PLAYWRIGHT")
    cmd = ["node", str(DRIVE), str(pathlib.Path(pw) / "node_modules"), str(out)]
    chrome = find_chrome(a.chrome)
    if chrome:
        cmd.append(chrome)
    cmd += [f"--mode={mode}", f"--url={url}", *extra]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=3600)
    try:
        return json.loads(r.stdout[r.stdout.index("{"):])
    except ValueError:
        sys.exit(f"drive.mjs gave no result (exit {r.returncode})\n{r.stdout[-2000:]}\n{r.stderr[-2000:]}")


class Servers:
    def __init__(self, a):
        self.dist = pathlib.Path(a.dist).resolve()
        if not (self.dist / "index.html").is_file():
            sys.exit(f"{self.dist}: no index.html (trunk build --release, or `web_check.py test-dist`)")
        pack = pathlib.Path(a.pack).resolve()
        if not (pack / "manifest.json").is_file():
            sys.exit(f"{pack}: no manifest.json")
        self.page = serve_page(self.dist, pathlib.Path(a.out).resolve() / "br-cache")
        self.pack, self.pack_port = serve_pack(pack)

    def url(self, query=""):
        return f"http://127.0.0.1:{self.page.server_port}/?pack=http://127.0.0.1:{self.pack_port}{query}"

    def stop(self):
        self.page.shutdown()
        self.pack.kill()
        self.pack.wait()


# --------------------------------------------------------------------------
# Comparison
# --------------------------------------------------------------------------

def grey(path):
    import numpy as np
    from PIL import Image
    x = np.asarray(Image.open(path).convert("RGB"), dtype=np.float64)
    return x @ np.array([0.299, 0.587, 0.114])


def box(x, w):
    """Mean over every w x w window (valid positions only)."""
    import numpy as np
    c = np.cumsum(np.cumsum(np.pad(x, ((1, 0), (1, 0))), 0), 1)
    return (c[w:, w:] - c[:-w, w:] - c[w:, :-w] + c[:-w, :-w]) / (w * w)


def ssim(a, b, w=7, L=255.0):
    """Mean SSIM of two grey images (Wang et al.; skimage's defaults: a 7x7
    uniform window, sample covariance, K1 0.01, K2 0.03)."""
    n = w * w
    cov = n / (n - 1)
    ma, mb = box(a, w), box(b, w)
    va = cov * (box(a * a, w) - ma * ma)
    vb = cov * (box(b * b, w) - mb * mb)
    vab = cov * (box(a * b, w) - ma * mb)
    c1, c2 = (0.01 * L) ** 2, (0.03 * L) ** 2
    s = ((2 * ma * mb + c1) * (2 * vab + c2)) / ((ma * ma + mb * mb + c1) * (va + vb + c2))
    return float(s.mean())


def pixel_stats(pa, pb):
    import numpy as np
    from PIL import Image
    x = np.asarray(Image.open(pa).convert("RGB"), dtype=np.int16)
    y = np.asarray(Image.open(pb).convert("RGB"), dtype=np.int16)
    d = np.abs(x - y).max(axis=2)
    return int(d.max()), float((d > 8).mean())


def first_diff(a, b):
    la, lb = a.splitlines(), b.splitlines()
    for i, (x, y) in enumerate(zip(la, lb)):
        if x != y:
            return f"line {i + 1}\n  native: {x}\n  web:    {y}"
    return f"{len(la)} lines against {len(lb)}"


# --------------------------------------------------------------------------
# The checks
# --------------------------------------------------------------------------

def check_replay(a, srv, out):
    base = pathlib.Path(a.base).resolve()
    name = f"{BEACH}-{a.input}"
    run = out / f"replay-{a.input}"
    if run.exists():
        shutil.rmtree(run)
    run.mkdir(parents=True)
    r = drive(a, "replay", srv.url(f"&replay={a.input}&seed={a.seed}&capture=1{a.query}"), run)
    ok = True
    lines = [f"replay {a.input} seed {a.seed} against {base / name}.*",
             f"  page: {r.get('ms')} ms, {r.get('rows')} telemetry rows, canvas {r.get('canvas')}"]
    if r.get("error") or r.get("stopped") or r.get("errors"):
        lines.append(f"  page trouble: {r.get('error') or r.get('stopped') or r.get('errors')}")
        ok = False
    web_tel = (run / "telemetry.csv").read_bytes().decode() if (run / "telemetry.csv").is_file() else ""
    nat_tel = (base / f"{name}.telemetry.csv").read_bytes().decode()
    if web_tel == nat_tel:
        lines.append(f"  telemetry: identical ({len(nat_tel.splitlines())} lines)")
    else:
        lines.append("  telemetry: DIFFERS, first at " + first_diff(nat_tel, web_tel))
        ok = False
    cam_n = base / f"{name}.camtrace.csv"
    if cam_n.is_file() and (run / "camtrace.csv").is_file():
        nc, wc = cam_n.read_bytes().decode(), (run / "camtrace.csv").read_bytes().decode()
        lines.append("  camera trace (reported, not gated): " +
                     ("identical" if nc == wc else "differs, first at " + first_diff(nc, wc)))
    scores = []
    for k in range(FRAMES):
        nf = base / f"{name}.frames" / f"frame_{k:03d}.png"
        wf = run / "frames" / f"frame_{k:03d}.png"
        if not wf.is_file():
            lines.append(f"  frame {k}: missing from the web run")
            ok = False
            continue
        s = ssim(grey(nf), grey(wf))
        mx, share = pixel_stats(nf, wf)
        scores.append(s)
        good = s >= SSIM_MIN
        ok &= good
        lines.append(f"  frame {k}: SSIM {s:.4f} {'ok' if good else 'BELOW ' + str(SSIM_MIN)}"
                     f" (max channel diff {mx}, {share * 100:.2f} % of pixels over 8)")
    if scores:
        lines.append(f"  frames: min SSIM {min(scores):.4f}, threshold {SSIM_MIN}")
    lines.append("REPLAY PASS" if ok else "REPLAY FAIL")
    (out / f"w3-replay-{a.input}.json").write_text(json.dumps(r, indent=1))
    return ok, lines


def check_budgets(a, srv, out):
    if a.visits <= 1:
        return check_budget_visit(a, srv, out, [])
    profile = out / "profile"
    shutil.rmtree(profile, ignore_errors=True)
    ok, lines = True, []
    for v in range(1, a.visits + 1):
        vout = out / f"visit{v}"
        vout.mkdir(parents=True, exist_ok=True)
        more = [f"--profile={profile}"]
        if v == 1:
            # As a lone run: nothing kept, the cache off.
            srv.page.handler.revalidate = False
            more.append("--nocache=1")
        else:
            srv.page.handler.revalidate = True
            if v == 2:
                prime = drive(a, "prime", srv.url(), vout, [f"--profile={profile}"])
                lines.append(f"(unmeasured load filling the HTTP cache: first tick at {prime.get('firstRideMs')} ms, "
                             f"errors {prime.get('errors')})")
        vok, vlines = check_budget_visit(a, srv, vout, more,
                                          trace=a.trace and f"{a.trace}.visit{v}.json")
        ok = ok and vok if v == 1 else ok
        lines += [f"visit {v} (profile {profile}):"] + ["  " + x for x in vlines]
    lines.append("BUDGETS PASS (first visit)" if ok else "BUDGETS FAIL (first visit)")
    return ok, lines


def check_budget_visit(a, srv, out, more, trace="default"):
    extra = [f"--mbit={a.mbit}", f"--size={a.size}", f"--secs={a.secs}", *more]
    trace = a.trace if trace == "default" else trace
    if trace:
        extra.append(f"--trace={pathlib.Path(trace).resolve()}")
    r = drive(a, "budget", srv.url(), out, [*extra, *a.drive_arg])
    (out / "w3-budgets.json").write_text(json.dumps(r, indent=1))
    first = r.get("firstRideMs")
    resp = r.get("firstResponsiveMs")
    ok = resp is not None and resp < FIRST_RIDE_S * 1000 and not r.get("error")
    ftt = r.get("fromFirstTick") or {}
    ft = r.get("frameTime") or {}
    lines = [f"budgets ({srv.dist})",
             f"  throttle: {r.get('throttle')}",
             f"  first responsive ride frame: {resp} ms from navigation (budget {FIRST_RIDE_S:.0f} s) {'ok' if ok else 'OVER'}"
             f"; first tick {ftt.get('firstTickMs')} ms (seen by the poll at {first} ms)",
             f"  from the first tick: stalls over 250 ms {ftt.get('stalls')}; longest frame after the responsive one "
             f"{ftt.get('maxFrameAfterResponsiveMs')} ms over {ftt.get('framesAfterResponsive')} frames",
             f"  transferred: {r.get('bytes')}, wasm {r.get('wasm')}",
             f"  marks (ms from navigation): {r.get('marks')}",
             f"  page and game marks (ms from navigation): {r.get('pageMarks')}",
             "  resources (start, first byte, last byte ms; wire bytes): " + "; ".join(
                 f"{e['n'][:16]} {e['start']}/{e['first']}/{e['end']} {e['wire']}" for e in (r.get('resources') or [])),
             "  pack files in the game (fetch asked, body in, checked and installed ms): " + "; ".join(
                 f"{e.get('url', '?')[-19:]} {e.get('asked')}/{e.get('body')}/{e.get('done')}" for e in (r.get('load') or [])),
             f"  game frames over the frame-time window: {r.get('gameFrames')}",
             f"  {a.size} (canvas {r.get('canvas')}): {ft.get('frames')} frames, mean {ft.get('meanMs') or 0:.2f} ms, "
             f"p50 {ft.get('p50Ms') or 0:.2f}, p99 {ft.get('p99Ms') or 0:.2f}, max {ft.get('maxMs') or 0:.2f} ms; "
             f"{r.get('ticksOn')} engine ticks",
             f"  stalls (frames over 250 ms, at ms into the window): {ft.get('hitches')}",
             f"  without the stalls: {(ft.get('steady') or {}).get('frames')} frames, mean {(ft.get('steady') or {}).get('meanMs') or 0:.2f} ms, "
             f"p50 {(ft.get('steady') or {}).get('p50Ms') or 0:.2f}, p95 {(ft.get('steady') or {}).get('p95Ms') or 0:.2f}, "
             f"p99 {(ft.get('steady') or {}).get('p99Ms') or 0:.2f}, max {(ft.get('steady') or {}).get('maxMs') or 0:.2f} ms",
             f"  errors: {r.get('errors')}",
             "BUDGETS PASS" if ok else "BUDGETS FAIL"]
    return ok, lines


def check_guide(a, srv, out):
    """Screenshots of the controls guide (hint, collapsed, keys, pad), at 1280x720 and 960x600.
    Nothing is compared: the shots are for the eye (hidden in the drift runs)."""
    ok, lines = True, ["controls guide screenshots"]
    for size in ("1280x720", "960x600"):
        r = drive(a, "guide", srv.url(), out, [f"--size={size}"])
        good = r.get("firstRideMs") is not None and not r.get("errors")
        ok &= good
        lines.append(f"  {size}: first tick {r.get('firstRideMs')}, errors {r.get('errors')} {'ok' if good else 'WRONG'}")
    lines.append("GUIDE PASS" if ok else "GUIDE FAIL")
    return ok, lines


def moved_differently(L):
    """The rider's velocity under the touch run differs from the no-touch
    run's just before it (steering right turned him)."""
    def vel(run):
        run = run or {}
        a, b, n = run.get("from"), run.get("to"), run.get("ticks") or 0
        if not a or not b or n <= 0:
            return None
        return [(y - x) / n for x, y in zip(a, b)]
    v0, v1 = vel(L.get("idle")), vel(L.get("touched"))
    if v0 is None or v1 is None:
        return False, None
    d = sum((x - y) ** 2 for x, y in zip(v0, v1)) ** 0.5
    scale = max(sum(x * x for x in v0) ** 0.5, 1e-6)
    return d > 0.01 * scale, round(d / scale, 4)


def check_touch(a, srv, out):
    r = drive(a, "touch", srv.url(), out, a.drive_arg)
    (out / "touch.json").write_text(json.dumps(r, indent=1))
    t = r.get("touch") or {}
    L, S, P, D = (t.get(k) or {} for k in ("landscape", "small", "portrait", "desktop"))
    T, N = t.get("tablet") or {}, t.get("nofs") or {}
    TL, TU = T.get("landscape") or {}, T.get("upright") or {}
    differs, ratio = moved_differently(L)
    heights = L.get("rowHeights") or []
    after = L.get("after") or {}
    checks = [
        ("landscape: touch mode on at the start", L.get("touchModeAtStart") is True),
        ("landscape: stick right and Jump together in one tick record", L.get("stickAndJumpInOneRecord") is True),
        (f"landscape: the rider moves otherwise than with no touch (velocity change {ratio})", differs),
        ("landscape: fingers up, nothing held", after.get("stick") == [0, 0] and not after.get("buttons")),
        ("landscape: a cancelled finger lets go of Jump", L.get("jumpHeld") is True and L.get("cancelLetsGo") is True),
        ("landscape: Floater + Grab with two fingers (circle held, triangle pressed)", L.get("floaterGrabTwoFingers") is True),
        ("landscape: the hollow centre of the diamond presses nothing", L.get("hollowPressesNothing") is True),
        ("landscape: a press just off the cross still jumps", L.get("nearMissJumps") is True),
        ("landscape: the pause button opens the menu", L.get("pauseOpensMenu") is True),
        ("landscape: Resume, then Controls, first", (L.get("firstRows") or [])[:2] == ["Resume", "Controls"]),
        ("landscape: every menu row 44 px (+-1)", bool(heights) and all(abs(h - 44) <= 1 for h in heights)),
        ("landscape: no Exit fullscreen while windowed", L.get("noExitWhenWindowed") is True),
        ("landscape: the menu opens on the current beach's row (inside the list's view)", L.get("currentRowOnScreen") is True),
        ("landscape: a drag scrolls the list back to Resume and Controls", L.get("scrollsToTop") is True),
        ("landscape: Controls shows what the buttons do; a tap goes back",
         L.get("controlsShows") is True and L.get("controlsBack") is True),
        ("landscape: a tapped beach row switches beach",
         bool(L.get("tapRow")) and L.get("switchedTo") == (L.get("tapRow") or {}).get("id")),
        ("landscape: the corner button shows (fullscreen false) and enters fullscreen",
         L.get("fullscreenAtStart") is False and L.get("cornerShownAtStart") is True and L.get("cornerEntersFullscreen") is True),
        ("landscape: the corner button hides once fullscreen", L.get("cornerHiddenWhenFullscreen") is True),
        ("landscape: Exit fullscreen in the menu while fullscreen, and it leaves (the corner comes back)",
         L.get("exitItemWhileFullscreen") is True and L.get("exitLeavesFullscreen") is True
         and L.get("cornerBackWhenWindowed") is True),
        ("667x375: steer + jump reach the engine", S.get("stickAndJumpInOneRecord") is True),
        ("portrait: the loading screen gone, the panel shows", P.get("bootHidden") is True and P.get("panelShown") is True),
        ("portrait: the ride waits (paused, no tick for 2 s), no menu", P.get("waits") is True and P.get("noMenu") is True),
        ("portrait: turned sideways, the ride runs again (panel gone)", P.get("resumesSideways") is True),
        ("tablet 1180x820: touch mode, playing", TL.get("touchMode") is True and TL.get("plays") is True),
        ("tablet upright 820x1180: keeps playing, no panel", TU.get("plays") is True),
        ("no Fullscreen API: no corner button, no Exit item",
         N.get("firstTick") is True and N.get("fullscreen") is None and N.get("cornerShown") is False and N.get("noExit") is True),
        ("desktop: touch mode off, corner pill (fullscreen false)", D.get("touchMode") is False and D.get("fullscreen") is False
         and bool(D.get("cornerRect"))),
        ("desktop: no Exit item while windowed", D.get("noExitWhenWindowed") is True),
        ("desktop: the pill enters fullscreen and hides; Exit in the menu, clicked, leaves",
         D.get("pillEntersFullscreen") is True and D.get("cornerHiddenWhenFullscreen") is True
         and D.get("exitItemWhileFullscreen") is True and D.get("exitLeavesFullscreen") is True),
    ]
    phase_errors = [x.get("errors") for x in (L, S, P, TL, TU, N, D) if x.get("errors")]
    checks.append(("no page errors", not (r.get("error") or phase_errors)))
    ok = all(c for _, c in checks)
    lines = ["touch controls (emulated)"] + [f"  {name}: {'ok' if c else 'WRONG'}" for name, c in checks]
    lines.append(f"  landscape idle {L.get('idle')}, touched {L.get('touched')}; tapped {L.get('tapRow')} -> {L.get('switchedTo')}")
    lines.append(f"  menu rows (touch) {L.get('menuRows')} heights {sorted(set(heights))}; no API {N.get('menuRows')}; desktop {D.get('menuRows')}")
    lines.append(f"  portrait ticks {P.get('ticks')}")
    if r.get("error") or phase_errors:
        lines.append(f"  errors: {r.get('error')} {phase_errors}")
    lines.append("TOUCH PASS" if ok else "TOUCH FAIL")
    return ok, lines


# The device line Chromium on Windows gets, and the page's lines for others'
# user agents (index.html deviceLine).
DEVICE_LINES = {
    "here": "Update your browser, or use current Chrome or Edge.",
    "iphone": "On iPhone and iPad: update to iOS or iPadOS 26 or later.",
    "ipad": "On iPhone and iPad: update to iOS or iPadOS 26 or later.",
    "androidChrome": "On Android: use current Chrome, on Android 12 or later.",
    "androidFirefox": "Firefox for Android has no WebGPU yet: open this page in Chrome.",
    "firefox": "Firefox has no WebGPU on some systems yet: update it, or use Chrome or Edge.",
    "macSafari": "On a Mac: update to macOS 26 or later, or use Chrome.",
}


def check_shaders(a, srv, out):
    run = out / "shaders"
    if run.exists():
        shutil.rmtree(run)
    run.mkdir(parents=True)
    r = drive(a, "replay", srv.url(f"&replay={a.input}&seed={a.seed}&capture=1{a.query}"), run,
              ["--pipelines=1", *a.drive_arg])
    (out / "w3-shaders.json").write_text(json.dumps(r, indent=1))
    wgsl = run / "wgsl"
    n = len(list(wgsl.glob("*.wgsl"))) if wgsl.is_dir() else 0
    ok = True
    lines = [f"every WGSL module of a replay ({a.input}, seed {a.seed}) as Safari checks it",
             f"  page: {r.get('ms')} ms, {n} modules"]
    if r.get("error") or r.get("stopped") or r.get("errors"):
        lines.append(f"  page trouble: {r.get('error') or r.get('stopped') or r.get('errors')}")
        ok = False
    if n < SHADERS_MIN:
        lines.append(f"  only {n} modules (at least {SHADERS_MIN} expected)")
        ok = False
    c = subprocess.run(["cargo", "run", "-q", "-p", "ksps-web", "--example", "wgsl_lets", "--", str(wgsl)],
                       cwd=ROOT, capture_output=True, text=True, timeout=3600)
    found = c.stdout.strip().splitlines()
    (out / "shaders-lets.txt").write_text(c.stdout + c.stderr, encoding="utf-8")
    lines += ["  " + x for x in found[:40]]
    if len(found) > 40:
        lines.append(f"  ... {len(found) - 40} more lines in {out / 'shaders-lets.txt'}")
    if c.returncode != 0:
        if not found:
            lines.append("  the checker failed: " + c.stderr.strip()[-2000:])
        ok = False
    lines.append("SHADERS PASS" if ok else "SHADERS FAIL")
    return ok, lines


def check_nowebgpu(a, srv, out):
    r = drive(a, "nowebgpu", srv.url(), out)
    (out / "w3-nowebgpu.json").write_text(json.dumps(r, indent=1))
    lines_ok = r.get("deviceLine") == DEVICE_LINES["here"] and all(
        (r.get("deviceLines") or {}).get(k) == v for k, v in DEVICE_LINES.items() if k != "here")
    ok = (r.get("message") == NO_WEBGPU and lines_ok and not r.get("wasmFetched") and not r.get("errors"))
    lines = ["no WebGPU",
             f"  navigator.gpu: {r.get('navigatorGpu')}; message: {r.get('message')!r}; wasm fetched: {r.get('wasmFetched')}",
             f"  device line: {r.get('deviceLine')!r} {'ok' if r.get('deviceLine') == DEVICE_LINES['here'] else 'WRONG'}",
             f"  other devices' lines: {'ok' if lines_ok else 'WRONG ' + json.dumps(r.get('deviceLines'))}",
             "NOWEBGPU PASS" if ok else "NOWEBGPU FAIL"]
    return ok, lines


UNREACHABLE = "Can't reach the game data right now."
DAMAGED = "The game data on the server is damaged"


def damaged_pack(pack, out):
    """A copy of the pack whose SEBASTIAN stash is a valid brotli stream of
    other bytes (the copy's f/ links nothing: the files are copied)."""
    dst = out / "damaged"
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(pack, dst)
    m = json.loads((dst / "manifest.json").read_text())
    entry = next(v for k, v in m["files"].items() if k.upper() == "BEACHES/SEBASTIA.ST2")
    js = ("const z=require('zlib'),fs=require('fs');"
          "fs.writeFileSync(process.argv[1],z.brotliCompressSync(Buffer.from('not the stash')));")
    subprocess.run(["node", "-e", js, str(dst / "f" / (entry["hash"] + ".br"))], check=True)
    return dst


def check_failures(a, srv, out):
    ok, lines = True, ["the start's files cannot be had"]
    dead = free_port()
    url = f"http://127.0.0.1:{srv.page.server_port}/?pack=http://127.0.0.1:{dead}"
    for d in ("no-pack", "damaged-run"):
        (out / d).mkdir(parents=True, exist_ok=True)
    r = drive(a, "message", url, out / "no-pack")
    good = r.get("message") == UNREACHABLE
    ok &= good
    lines.append(f"  no pack server: {r.get('message')!r} {'ok' if good else 'WRONG'}")
    srv.pack.kill()
    srv.pack.wait()
    srv.pack, srv.pack_port = serve_pack(damaged_pack(pathlib.Path(a.pack).resolve(), out))
    r = drive(a, "message", srv.url(), out / "damaged-run")
    good = (r.get("message") or "").startswith(DAMAGED)
    ok &= good
    lines.append(f"  damaged pack: {r.get('message')!r} {'ok' if good else 'WRONG'}")
    lines.append("FAILURES PASS" if ok else "FAILURES FAIL")
    return ok, lines


NOT_THIS_GAME = "The game on the server does not match this page. Reload the page to try again."
TINY_WASM = b"\0asm\x01\0\0\0"  # a valid, empty module


def serve_pack_logged(root, app_root=None):
    """serve_pack.py's handler in-process (127.0.0.1, a free port), keeping
    every path asked in `srv.asked`; app/<name> from `app_root` when given."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("serve_pack", ROOT / "tools" / "deploy" / "serve_pack.py")
    sp = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(sp)
    asked = []

    class H(sp.PackHandler):
        def log_message(self, *a):
            pass

        def translate_path(self, path):
            p = urllib.parse.urlsplit(path).path
            asked.append(p)
            if app_root and p.startswith("/app/"):
                return str(pathlib.Path(app_root) / "app" / pathlib.PurePosixPath(p).name)
            return super().translate_path(path)

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(H, directory=str(root)))
    srv.asked = asked
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


def brotli_bytes(data, dst):
    js = ("const z=require('zlib'),fs=require('fs');"
          "fs.writeFileSync(process.argv[1],z.brotliCompressSync(Buffer.from(process.argv[2],'hex')));")
    subprocess.run(["node", "-e", js, str(dst), data.hex()], check=True)


def check_wasmpin(a, out):
    dist, pack = pathlib.Path(a.dist).resolve(), pathlib.Path(a.pack).resolve()
    pin = out / "pin"
    shutil.rmtree(pin, ignore_errors=True)
    good = pin / "good"
    good.mkdir(parents=True)
    shutil.copy(pack / "manifest.json", good / "manifest.json")
    servers = []
    try:
        g = serve_pack_logged(good)
        servers.append(g)
        good_url = f"http://127.0.0.1:{g.server_port}"
        subprocess.run([sys.executable, str(ROOT / "tools" / "deploy" / "site.py"), "--dist", str(dist),
                        "--pack", str(good), "--out", str(pin / "site"), "--pack-url", good_url], check=True)
        name = next((good / "app").glob("*.wasm")).name
        (pin / "evil" / "app").mkdir(parents=True)
        brotli_bytes(TINY_WASM, pin / "evil" / "app" / name)
        e = serve_pack_logged(pack, app_root=pin / "evil")
        servers.append(e)
        evil_url = f"http://127.0.0.1:{e.server_port}"
        cache = out / "br-cache"
        far = serve_page(pin / "site", cache, host="127.0.0.2")
        near = serve_page(pin / "site", cache, host="127.0.0.1")
        servers += [far, near]
        ok, lines = True, [f"the wasm is the build's (good host {good_url}, evil host {evil_url})"]
        app = f"/app/{name}"

        (out / "pin-far").mkdir(parents=True, exist_ok=True)
        r = drive(a, "prime", f"http://127.0.0.2:{far.server_port}/?pack={evil_url}", out / "pin-far")
        evil_app = [p for p in e.asked if p.startswith("/app/")]
        good_ok = r.get("firstRideMs") is not None and app in g.asked and not evil_app
        ok &= good_ok
        lines.append(f"  127.0.0.2 ?pack=evil: first tick at {r.get('firstRideMs')} ms, good host asked {app in g.asked} for "
                     f"the wasm, evil host asked for app/: {evil_app}; errors {r.get('errors')} {'ok' if good_ok else 'WRONG'}")

        (out / "pin-near").mkdir(parents=True, exist_ok=True)
        n = len(e.asked)
        r = drive(a, "message", f"http://127.0.0.1:{near.server_port}/?pack={evil_url}", out / "pin-near")
        asked = app in e.asked[n:]
        near_ok = r.get("message") == NOT_THIS_GAME and asked
        ok &= near_ok
        lines.append(f"  127.0.0.1 ?pack=evil: evil host asked for the wasm {asked}; page: {r.get('message')!r} "
                     f"{'ok' if near_ok else 'WRONG'}")

        shutil.copy(pin / "evil" / "app" / name, good / "app" / name)
        (out / "pin-swapped").mkdir(parents=True, exist_ok=True)
        r = drive(a, "message", f"http://127.0.0.2:{far.server_port}/?pack={evil_url}", out / "pin-swapped")
        sw_ok = r.get("message") == NOT_THIS_GAME
        ok &= sw_ok
        lines.append(f"  127.0.0.2, the good host's wasm swapped: page: {r.get('message')!r} {'ok' if sw_ok else 'WRONG'}")
    finally:
        for s in servers:
            s.shutdown()
    lines.append("WASMPIN PASS" if ok else "WASMPIN FAIL")
    return ok, lines


def test_dist(a):
    """A dist from a plain `cargo build --profile web` (no wasm-opt): wasm-bindgen
    output plus the page, which loads ./ksps-web.js when trunk named nothing."""
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    wasm = pathlib.Path(a.wasm).resolve()
    subprocess.run(["wasm-bindgen", "--target", "web", "--no-typescript", "--out-dir", str(out),
                    "--out-name", "ksps-web", str(wasm)], check=True)
    shutil.copy(ROOT / "crates" / "ksps-web" / "index.html", out / "index.html")
    print(f"test dist in {out} (from {wasm}, no wasm-opt)")
    return 0


def provenance(a):
    """Which commit and which dist a run used (each run's first lines)."""
    def git(*args):
        r = subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, text=True)
        return r.stdout.strip()
    head = git("rev-parse", "--short=10", "HEAD") or "?"
    dirty = git("status", "--porcelain", "--untracked-files=no")
    dist = pathlib.Path(a.dist).resolve()
    wasm = sorted(dist.glob("*.wasm"))
    w = ", ".join(f"{x.name} {x.stat().st_size} B, built {time.strftime('%Y-%m-%d %H:%M:%S', time.localtime(x.stat().st_mtime))}"
                  for x in wasm) or "no wasm"
    return [f"commit {head}{' (working tree differs)' if dirty else ''}", f"dist {dist}: {w}"]


def main():
    argv = [{"--replay": "replay", "--budgets": "budgets", "--no-webgpu": "nowebgpu"}.get(x, x) for x in sys.argv[1:]]
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cmd", choices=["replay", "budgets", "nowebgpu", "failures", "wasmpin", "guide", "touch", "shaders",
                                    "test-dist"])
    ap.add_argument("--dist", default=str(ROOT / "target" / "web-dist"))
    ap.add_argument("--pack", default=str(ROOT / "target" / "pack"))
    ap.add_argument("--out", required=True)
    ap.add_argument("--base", default=str(ROOT / "captures" / "drift" / "base2"))
    ap.add_argument("--input", default="carve")
    ap.add_argument("--seed", default="1")
    ap.add_argument("--mbit", type=float, default=MBIT)
    ap.add_argument("--size", default="1920x1080", help="the budget run's viewport")
    ap.add_argument("--secs", type=float, default=30, help="the budget run's frame-time window, seconds")
    ap.add_argument("--visits", type=int, default=1, help="budgets: 2 measures a returning visit too (one profile kept on disk)")
    ap.add_argument("--trace", help="the budget run writes a Chrome trace here (diagnosis)")
    ap.add_argument("--query", default="", help="more of the page query for a replay (`&x=y`), for diagnosis")
    ap.add_argument("--drive-arg", action="append", default=[], help="passed to drive.mjs as is (diagnosis)")
    ap.add_argument("--playwright")
    ap.add_argument("--chrome")
    ap.add_argument("--wasm", default=str(ROOT / "target" / "wasm32-unknown-unknown" / "web" / "ksps_web.wasm"))
    a = ap.parse_args(argv)
    if a.cmd == "test-dist":
        return test_dist(a)
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    if a.cmd == "wasmpin":
        ok, lines = check_wasmpin(a, out)
        lines = provenance(a) + lines
        print("\n".join(lines))
        (out / "run-wasmpin.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        return 0 if ok else 1
    srv = Servers(a)
    try:
        ok, lines = {"replay": check_replay, "budgets": check_budgets, "nowebgpu": check_nowebgpu,
                     "failures": check_failures, "guide": check_guide, "touch": check_touch,
                     "shaders": check_shaders}[a.cmd](a, srv, out)
    finally:
        srv.stop()
    lines = provenance(a) + lines
    print("\n".join(lines))
    (out / f"run-{a.cmd}.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
