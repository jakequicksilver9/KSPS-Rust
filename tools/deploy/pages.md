# Deploying the browser build

Two hosts: the **site** (Cloudflare Pages: the page and the 120 KB glue js)
and the **pack** (an R2 bucket on a *separate domain*: the game's data, and
the game's wasm under `app/`; at 36 MB it is over Pages' 25 MiB per-file
limit). Nothing here is run by
the repo; the owner does each step.

## Site (Cloudflare Pages)

- Build: `trunk build --release` (run in `crates/ksps-web`; writes
  `target/web-dist`), then `python tools/deploy/site.py` (needs node). It
  writes `target/site` (what Pages gets: the page and the js, no file over
  25 MiB, asserted) and puts the wasm, brotli-compressed, in the pack as
  `target/pack/app/<hashed name>.wasm`. The page it writes names that file on
  the pack host (`pack_url` from `web.toml`) with its SHA-256; the page runs
  it only if the bytes match. `?pack=` does not move the wasm unless the page
  itself is on localhost/127.0.0.1 (the wasm is the page's own code).
- Output directory: `target/site` (the repo's, not `crates/ksps-web/dist`).
  Cloudflare Pages is now part of Workers: the site is the Worker `ksps`
  (static assets only, custom domain ksps.io, no workers.dev address), deployed
  with `npx wrangler deploy -c tools/deploy/wrangler.jsonc`. Keep `target/site`
  to the page and the js: wrangler serves everything in it.
- Run `site.py` before `upload_pack.sh`: the wasm goes up with the pack.
- `trunk serve` still works as is: not deployed, the page loads its own
  same-origin wasm.
- Install `wasm-bindgen-cli` at the version in `Cargo.lock` (currently
  0.2.129): `cargo install wasm-bindgen-cli --version 0.2.129 --locked`.
  Trunk must use that exact version or the wasm and its glue disagree.

## Pack

- Build: `cargo run --release -p ksps-pack -- --game <Game/Data> --out target/pack`
- Upload: `tools/deploy/upload_pack.sh --prefix v1 <bucket>` (try `--dry-run`
  first). `f/*.br` go up first with `Content-Encoding: br` and a one-year
  immutable cache; then `app/*.wasm` (`Content-Type: application/wasm`,
  `Content-Encoding: br`, one-year immutable; old hashed ones stay, so a page
  still open keeps working); `manifest.json` goes last with `no-cache`.
  Upload the pack before (or with) the site: a site whose wasm is not there
  yet says the game data cannot be reached.
- CORS: `wrangler r2 bucket cors set <bucket> --file tools/deploy/r2-cors.json`
  (its origin is the site, https://ksps.io; the wasm fetch is a CORS GET too).
- Serve the bucket on its own custom domain (not the site's), so the site's
  cookies and cache rules never apply to it.

## Pointing the page at the pack

`crates/ksps-web/web.toml` holds the one constant, `pack_url` (now
`https://kspsfiles.org/v1`; the path part matches `--prefix`). A page URL
`?pack=<url>` overrides it for the data, e.g. `?pack=http://127.0.0.1:8787` with
`python tools/deploy/serve_pack.py` for local work (and for the wasm only on a
local page).
