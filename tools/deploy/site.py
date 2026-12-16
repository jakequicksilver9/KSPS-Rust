#!/usr/bin/env python3
"""Make what Cloudflare Pages gets: target/site, from trunk's target/web-dist.

    python tools/deploy/site.py [--dist target/web-dist] [--pack target/pack]
                                [--out target/site] [--pack-url URL]

Pages refuses any file over 25 MiB and the wasm is about 36 MB, so it is not
part of the site: it is brotli-compressed (quality 11) into
<pack>/app/<its hashed name>.wasm, where upload_pack.sh sends it to the pack's
bucket with `Content-Type: application/wasm` and `Content-Encoding: br`. The
site's index.html is the trunk one with `app: {file, size, pack, sha256}`
added to `window.kspsWasm`; the page then loads <pack>/app/<name> and runs it
only if the SHA-256 of its (decoded) bytes is `sha256`. `?pack=<url>` moves
the data but not the wasm, unless the page itself is on localhost/127.0.0.1
(index.html, fetchWasm). Run after `trunk build --release`.
Older app/ files in the pack are left alone (a page still open may name one).
Asserts that no file in the output is over 25 MiB. Needs node (zlib).
"""
import argparse
import hashlib
import pathlib
import re
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
LIMIT = 25 * 1024 * 1024


def pack_url_from_toml():
    t = (ROOT / "crates" / "ksps-web" / "web.toml").read_text()
    m = re.search(r'^\s*pack_url\s*=\s*"([^"]+)"', t, re.M)
    if not m:
        sys.exit("web.toml has no pack_url")
    return m.group(1).rstrip("/")


def brotli(src, dst):
    js = ("const z=require('zlib'),fs=require('fs');const d=fs.readFileSync(process.argv[1]);"
          "fs.writeFileSync(process.argv[2],z.brotliCompressSync(d,{params:{"
          "[z.constants.BROTLI_PARAM_QUALITY]:11,[z.constants.BROTLI_PARAM_LGWIN]:24,"
          "[z.constants.BROTLI_PARAM_SIZE_HINT]:d.length}}));")
    subprocess.run(["node", "-e", js, str(src), str(dst)], check=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--dist", default=str(ROOT / "target" / "web-dist"))
    ap.add_argument("--pack", default=str(ROOT / "target" / "pack"))
    ap.add_argument("--out", default=str(ROOT / "target" / "site"))
    ap.add_argument("--pack-url", help="default: web.toml's pack_url")
    a = ap.parse_args()
    dist, pack, out = (pathlib.Path(x).resolve() for x in (a.dist, a.pack, a.out))
    url = (a.pack_url or pack_url_from_toml()).rstrip("/")
    if not (dist / "index.html").is_file():
        sys.exit(f"{dist}: no index.html (trunk build --release in crates/ksps-web)")
    wasms = sorted(dist.glob("*.wasm"))
    if len(wasms) != 1:
        sys.exit(f"{dist}: expected one .wasm, found {[w.name for w in wasms]}")
    wasm = wasms[0]
    if not (pack / "manifest.json").is_file():
        sys.exit(f"{pack}: no manifest.json (build the pack first)")

    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    for p in dist.iterdir():
        if p == wasm:
            continue
        if p.is_dir():
            shutil.copytree(p, out / p.name)
        elif p.name not in ("index.html", ".trunk-lock"):
            shutil.copy2(p, out / p.name)

    html = (dist / "index.html").read_text(encoding="utf-8")
    app = {"file": f"app/{wasm.name}", "size": wasm.stat().st_size,
           "sha256": hashlib.sha256(wasm.read_bytes()).hexdigest()}
    html, n = re.subn(r'(window\.kspsWasm = \{[^}]*?wasm: "[^"]+")(\s*\})',
                      lambda m: f'{m.group(1)}, app: {{ file: "{app["file"]}", size: {app["size"]}, pack: "{url}", sha256: "{app["sha256"]}" }}{m.group(2)}',
                      html, count=1)
    if n != 1:
        sys.exit(f"{dist / 'index.html'}: no window.kspsWasm = {{ ... wasm: ... }} (Trunk.toml pattern_script)")
    (out / "index.html").write_text(html, encoding="utf-8")

    dst = pack / "app" / wasm.name
    dst.parent.mkdir(parents=True, exist_ok=True)
    brotli(wasm, dst)

    big = [(p, p.stat().st_size) for p in out.rglob("*") if p.is_file() and p.stat().st_size > LIMIT]
    if big:
        sys.exit("over Pages' 25 MiB per-file limit: " + ", ".join(f"{p} {s}" for p, s in big))
    total = sum(p.stat().st_size for p in out.rglob("*") if p.is_file())
    print(f"site {out}: {sum(1 for p in out.rglob('*') if p.is_file())} files, {total} B, none over 25 MiB")
    print(f"wasm {wasm.name} {app['size']} B -> {dst} ({dst.stat().st_size} B brotli), page loads it from {url}/{app['file']}, sha256 {app['sha256']}")


if __name__ == "__main__":
    main()
