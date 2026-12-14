# Deploying the browser build

Two hosts: the **site** (Cloudflare Pages, the wasm and page) and the **pack**
(an R2 bucket on a *separate domain*, the game's data). Nothing here is run by
the repo; the owner does each step.

## Site (Cloudflare Pages)

- Build command: `trunk build --release` (run in `crates/ksps-web`)
- Output directory: `crates/ksps-web/dist`
- Install `wasm-bindgen-cli` at the version in `Cargo.lock` (currently
  0.2.129): `cargo install wasm-bindgen-cli --version 0.2.129 --locked`.
  Trunk must use that exact version or the wasm and its glue disagree.

## Pack

- Build: `cargo run --release -p ksps-pack -- --game <Game/Data> --out target/pack`
- Upload: `tools/deploy/upload_pack.sh --prefix v1 <bucket>` (try `--dry-run`
  first). `f/*.br` go up first with `Content-Encoding: br` and a one-year
  immutable cache; `manifest.json` goes last with `no-cache`.
- CORS: `wrangler r2 bucket cors set <bucket> --file tools/deploy/r2-cors.json`
  after replacing `SITE-DOMAIN.example` with the site's real origin.
- Serve the bucket on its own custom domain (not the site's), so the site's
  cookies and cache rules never apply to it.

## Pointing the page at the pack

`crates/ksps-web/web.toml` holds the one constant, `pack_url` (placeholder
`https://PACK-DOMAIN.example/v1`; the path part matches `--prefix`). A page URL
`?pack=<url>` overrides it, e.g. `?pack=http://127.0.0.1:8787` with
`python tools/deploy/serve_pack.py` for local work.
