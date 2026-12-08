"""Turn a capture run into things a person can look at.

    python tools/compare/compose.py <run> [--no-pairs] [--embed]

Writes, inside captures/compare/<run>/:
  pairs/NNNNN.png  real | ours side by side, one per tick
  index.html       a frame scrubber: side by side, difference, blink, and
                   real/ours alone; arrow keys step, space plays

index.html loads the frames from real/ and ours/ next to it by relative path,
so keep it in the run folder. --embed inlines every frame as base64 instead,
giving one file that can be moved anywhere (large: ~1 MB per pair).

Difference mode is done with CSS mix-blend-mode, not canvas pixel reads, so
it works when the page is opened straight from disk (file://).
"""

import argparse
import base64
import concurrent.futures as cf
import csv
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dataroot  # noqa: E402
import wincap  # noqa: E402

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
GAP = 8


def pair(real_path, ours_path, out_path):
    a, aw, ah = wincap.read_png(real_path)
    b, bw, bh = wincap.read_png(ours_path)
    h = max(ah, bh)
    w = aw + GAP + bw
    row_gap = b"\x40" * (GAP * 3)
    rows = []
    for y in range(h):
        ra = a[y * aw * 3:(y + 1) * aw * 3] if y < ah else b"\x00" * (aw * 3)
        rb = b[y * bw * 3:(y + 1) * bw * 3] if y < bh else b"\x00" * (bw * 3)
        rows.append(ra + row_gap + rb)
    wincap.write_png(out_path, b"".join(rows), w, h, 3)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("run", help="run name under captures/compare, or a path to the run folder")
    ap.add_argument("--no-pairs", action="store_true", help="skip the side-by-side PNGs")
    ap.add_argument("--embed", action="store_true", help="inline the frames into index.html")
    a = ap.parse_args()
    run = a.run if os.path.isdir(a.run) else os.path.join(dataroot.captures(), "compare", a.run)
    if not os.path.isdir(os.path.join(run, "real")):
        sys.exit(f"no run at {run}")

    names = sorted(set(os.listdir(os.path.join(run, "real"))) & set(os.listdir(os.path.join(run, "ours"))))
    names = [n for n in names if n.endswith(".png")]
    if not names:
        sys.exit("run has no frame pairs")

    times = {}
    fcsv = os.path.join(run, "frames.csv")
    if os.path.exists(fcsv):
        with open(fcsv) as f:
            for r in csv.DictReader(f):
                times[f"{int(r['index']):05d}.png"] = float(r["t_real"])
    meta = {}
    if os.path.exists(os.path.join(run, "meta.json")):
        with open(os.path.join(run, "meta.json")) as f:
            meta = json.load(f)

    if not a.no_pairs:
        os.makedirs(os.path.join(run, "pairs"), exist_ok=True)
        with cf.ThreadPoolExecutor(max_workers=os.cpu_count() or 4) as pool:
            list(pool.map(lambda n: pair(os.path.join(run, "real", n), os.path.join(run, "ours", n),
                                         os.path.join(run, "pairs", n)), names))
        print(f"wrote {len(names)} side-by-side PNGs to {os.path.join(run, 'pairs')}")

    def src(side, n):
        if not a.embed:
            return f"{side}/{n}"
        with open(os.path.join(run, side, n), "rb") as f:
            return "data:image/png;base64," + base64.b64encode(f.read()).decode()

    frames = [{"n": n[:-4], "t": times.get(n), "real": src("real", n), "ours": src("ours", n)} for n in names]
    _, w, h = wincap.read_png(os.path.join(run, "real", names[0]))
    html = PAGE.replace("__TITLE__", os.path.basename(os.path.normpath(run))) \
               .replace("__W__", str(w)).replace("__H__", str(h)) \
               .replace("__META__", json.dumps(meta)) \
               .replace("__FRAMES__", json.dumps(frames))
    out = os.path.join(run, "index.html")
    with open(out, "w", encoding="utf-8") as f:
        f.write(html)
    print(f"wrote {out} ({len(frames)} frames)")


PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Compare __TITLE__</title>
<style>
:root { --bg:#16181c; --fg:#e6e6e6; --dim:#9aa0a6; --line:#33373d; --acc:#5aa9ff; }
* { box-sizing:border-box; }
body { margin:0; background:var(--bg); color:var(--fg); font:14px/1.4 system-ui, sans-serif; }
header { padding:10px 16px; display:flex; flex-wrap:wrap; gap:8px 16px; align-items:center; border-bottom:1px solid var(--line); }
h1 { font-size:15px; margin:0; font-weight:600; }
.meta { color:var(--dim); font-size:12px; }
.bar { padding:10px 16px; display:flex; flex-wrap:wrap; gap:8px 12px; align-items:center; }
.bar input[type=range] { flex:1 1 300px; accent-color:var(--acc); }
button { background:#24272c; color:var(--fg); border:1px solid var(--line); border-radius:4px; padding:4px 10px; cursor:pointer; font:inherit; }
button.on { border-color:var(--acc); color:var(--acc); }
#readout { font-variant-numeric:tabular-nums; min-width:14ch; }
main { padding:0 16px 16px; }
.sbs { display:flex; flex-wrap:wrap; gap:8px; }
figure { margin:0; flex:1 1 320px; max-width:__W__px; }
figcaption { color:var(--dim); font-size:12px; margin-bottom:4px; }
img { display:block; width:100%; height:auto; image-rendering:pixelated; background:#000; }
.stack { position:relative; max-width:__W__px; }
.stack img + img { position:absolute; inset:0; }
.diff img + img { mix-blend-mode:difference; }
.hide { display:none !important; }
.help { color:var(--dim); font-size:12px; }
</style></head>
<body>
<header><h1>__TITLE__</h1><span class="meta" id="meta"></span></header>
<div class="bar">
  <button id="play">Play</button>
  <input type="range" id="scrub" min="0" value="0">
  <span id="readout"></span>
</div>
<div class="bar" id="modes">
  <button data-m="sbs" class="on">Side by side</button>
  <button data-m="diff">Difference</button>
  <button data-m="blink">Blink</button>
  <button data-m="real">Real</button>
  <button data-m="ours">Ours</button>
  <label class="help">blink ms <input id="blinkms" type="number" value="400" min="50" step="50" style="width:6ch"></label>
  <span class="help">&larr;/&rarr; step, shift = 10, space play, 1-5 modes</span>
</div>
<main>
  <div class="sbs" id="sbs">
    <figure><figcaption>Real (ksps.exe under Wine)</figcaption><img id="a1" alt="real"></figure>
    <figure><figcaption>Ours (ksps-viewer)</figcaption><img id="b1" alt="ours"></figure>
  </div>
  <div class="stack hide" id="stack"><figcaption id="stackcap"></figcaption><div style="position:relative"><img id="a2" alt="real"><img id="b2" alt="ours"></div></div>
</main>
<script>
const F = __FRAMES__, META = __META__;
const $ = id => document.getElementById(id);
let i = 0, mode = "sbs", playing = null, blinkT = null, blinkOn = false;
$("scrub").max = F.length - 1;
if (META.interval) $("meta").textContent = `${F.length} frames every ${META.interval}s · real from ${META.real_source || "window"}, ours by ${META.method || "screen"} · ${META.captured || ""}`;
// Preload so scrubbing is not waiting on decode.
for (const f of F) { new Image().src = f.real; new Image().src = f.ours; }
function show() {
  const f = F[i];
  $("a1").src = $("a2").src = f.real;
  $("b1").src = $("b2").src = f.ours;
  $("scrub").value = i;
  $("readout").textContent = `#${f.n}` + (f.t != null ? `  t=${f.t.toFixed(2)}s` : "");
}
function setMode(m) {
  mode = m;
  for (const b of document.querySelectorAll("#modes button")) b.classList.toggle("on", b.dataset.m === m);
  $("sbs").classList.toggle("hide", m !== "sbs");
  $("stack").classList.toggle("hide", m === "sbs");
  $("stack").classList.toggle("diff", m === "diff");
  clearInterval(blinkT); blinkT = null;
  const a = $("a2"), b = $("b2"), cap = $("stackcap");
  a.style.visibility = b.style.visibility = "visible";
  if (m === "diff") cap.textContent = "Difference |real - ours| (black = identical)";
  if (m === "real") { b.style.visibility = "hidden"; cap.textContent = "Real"; }
  if (m === "ours") { cap.textContent = "Ours"; }
  if (m === "blink") {
    const tick = () => { blinkOn = !blinkOn; b.style.visibility = blinkOn ? "visible" : "hidden"; cap.textContent = blinkOn ? "Blink: ours" : "Blink: real"; };
    tick(); blinkT = setInterval(tick, +$("blinkms").value || 400);
  }
}
function step(d) { i = Math.max(0, Math.min(F.length - 1, i + d)); show(); }
function togglePlay() {
  if (playing) { clearInterval(playing); playing = null; $("play").textContent = "Play"; return; }
  const ms = (META.interval || 0.1) * 1000;
  playing = setInterval(() => { if (i >= F.length - 1) i = -1; step(1); }, ms);
  $("play").textContent = "Pause";
}
$("scrub").oninput = e => { i = +e.target.value; show(); };
$("play").onclick = togglePlay;
$("blinkms").onchange = () => { if (mode === "blink") setMode("blink"); };
for (const b of document.querySelectorAll("#modes button")) b.onclick = () => setMode(b.dataset.m);
addEventListener("keydown", e => {
  if (e.target.tagName === "INPUT" && e.target.type === "number") return;
  if (e.key === "ArrowRight") step(e.shiftKey ? 10 : 1);
  else if (e.key === "ArrowLeft") step(e.shiftKey ? -10 : -1);
  else if (e.key === " ") togglePlay();
  else if ("12345".includes(e.key)) setMode(["sbs","diff","blink","real","ours"][+e.key - 1]);
  else return;
  e.preventDefault();
});
// #i=12&m=diff opens on a given frame and mode, so a view can be linked.
const H = new URLSearchParams(location.hash.slice(1));
if (H.has("i")) i = Math.max(0, Math.min(F.length - 1, +H.get("i") || 0));
show();
if (H.has("m")) setMode(H.get("m"));
</script>
</body></html>
"""

if __name__ == "__main__":
    main()
