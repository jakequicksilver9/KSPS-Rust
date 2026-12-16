#!/usr/bin/env python3
"""Serve the asset pack (target/pack) locally for the browser build.

The pack's host sends every f/<hash>.br and app/<name>.wasm (the site's
wasm, application/wasm) with `Content-Encoding: br`, so the
browser decodes it and the game sees the raw file; this does the same, plus
CORS so a page on another port (`trunk serve`) may fetch it. Point the page
at it with `?pack=http://127.0.0.1:8787`.

    python tools/deploy/serve_pack.py [--root target/pack] [--port 8787]

Local development only: binds 127.0.0.1, serves files under the root and
nothing else, uploads nothing.
"""
import argparse
import http.server
import os
import posixpath
import urllib.parse


def _is_app(path):
    """app/<hashed name>.wasm: the site's wasm, stored brotli-compressed."""
    return path.startswith("/app/") and path.endswith(".wasm")


class PackHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self):
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "*")
        # The page may read the transfer and decoded sizes of these
        # cross-origin fetches (Resource Timing), to see brotli decoded.
        self.send_header("Timing-Allow-Origin", "*")
        path = urllib.parse.urlsplit(self.path).path
        if path.endswith("/manifest.json") or path == "/manifest.json":
            self.send_header("Cache-Control", "no-cache")
        elif (posixpath.basename(path).endswith(".br") or _is_app(path)) and getattr(self, "_code", 0) == 200:
            # Named by their content's hash, so never stale: kept for a year
            # and never revalidated, as the real host sends them.
            self.send_header("Cache-Control", "public, max-age=31536000, immutable")
        super().end_headers()

    def do_OPTIONS(self):
        self.send_response(204)
        self.end_headers()

    def guess_type(self, path):
        if path.endswith(".br"):
            return "application/octet-stream"
        if path.endswith(".wasm"):
            return "application/wasm"
        if path.endswith(".json"):
            return "application/json"
        return super().guess_type(path)

    def send_head(self):
        path = urllib.parse.urlsplit(self.path).path
        if posixpath.basename(path).endswith(".br") or _is_app(path):
            # SimpleHTTPRequestHandler has no hook for extra headers on one
            # file; send them from here and let it serve the bytes.
            self._br = True
        else:
            self._br = False
        return super().send_head()

    def send_response(self, code, message=None):
        self._code = code
        super().send_response(code, message)

    def send_header(self, keyword, value):
        super().send_header(keyword, value)
        # Only the file itself is brotli; an error page is not.
        if keyword.lower() == "content-type" and getattr(self, "_br", False) and getattr(self, "_code", 0) == 200:
            super().send_header("Content-Encoding", "br")
            # The bytes differ by encoding; caches must keep them apart.
            super().send_header("Vary", "Accept-Encoding")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    here = os.path.dirname(os.path.abspath(__file__))
    ap.add_argument("--root", default=os.path.join(here, "..", "..", "target", "pack"))
    ap.add_argument("--port", type=int, default=8787)
    a = ap.parse_args()
    root = os.path.abspath(a.root)
    if not os.path.isfile(os.path.join(root, "manifest.json")):
        raise SystemExit(f"{root}: no manifest.json (build it: cargo run --release -p ksps-pack -- --game <Game/Data> --out target/pack)")

    def handler(*args, **kw):
        return PackHandler(*args, directory=root, **kw)

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", a.port), handler)
    print(f"serving {root} at http://127.0.0.1:{a.port}  (page: ?pack=http://127.0.0.1:{a.port})")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
