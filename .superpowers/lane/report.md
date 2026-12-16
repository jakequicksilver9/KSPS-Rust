# W4: wasm served from the pack domain

- tools/deploy/site.py: target/web-dist -> target/site (page with `app:{file,size,pack}` added to window.kspsWasm, glue js; no file > 25 MiB, asserted: 129 KB) and the wasm brotli q11 -> target/pack/app/<hashed name>.wasm (36,356,647 B -> 6,546,969 B).
- index.html: fetchWasm(): with `app`, loads <?pack= or app.pack>/app/<name>, else the same-origin file (trunk serve unchanged). Progress bar shows "Loading the game..." (decoded bytes vs app.size). Response handed to wasm-bindgen -> instantiateStreaming. Unreachable wasm host says "Can't reach the game data right now." (same text as the loader's).
- upload_pack.sh: app/*.wasm (application/wasm, br, immutable) after f/*.br, before manifest.json; dry-run shown. serve_pack.py serves app/*.wasm the same way (CORS, br, immutable).
- pages.md updated (output dir target/site, site.py step).
- Gates (web_check --dist target/site, pack with app/): replay PASS (telemetry identical, SSIM 1.0000), nowebgpu PASS, failures PASS, same-origin layout (--dist target/web-dist) replay PASS, budgets --visits 2: visit 1 first tick 16.4 s / 13.8 s (two runs), visit 2 6.2 s / 6.0 s. Wasm fetch: 2.0-2.2 s wire at 50 Mbit (6.5 MB), concurrent with the glue js; visit 2 cached (wire 0, 0.4 s). Vs G11 (15, 4.6-5.2 s): visit 2 about +1 s, visit 1 within noise of high end; not isolated (cold machine, no A/B on the same build).
- Not literally run: `trunk serve`; the same-origin branch was exercised via web_check on target/web-dist.
