#!/usr/bin/env bash
# Upload the asset pack (target/pack) to an R2 bucket with wrangler.
#
#   tools/deploy/upload_pack.sh [--dry-run] [--prefix v1] [--pack DIR] <bucket>
#
# f/<hash>.br  -> Content-Encoding: br, immutable, one year
# app/*.wasm   -> the site's wasm (tools/deploy/site.py puts it, brotli, in the
#                  pack): Content-Type application/wasm, Content-Encoding: br,
#                  immutable, one year. Uploaded before manifest.json.
# manifest.json -> Cache-Control: no-cache, uploaded LAST so a live manifest
#                  never names a file that is not there yet.
# --prefix is the key prefix in the bucket (match the path in web.toml's
# pack_url, e.g. https://kspsfiles.org/v1 -> --prefix v1).
# --dry-run prints each wrangler command and runs nothing.
#
# Files are named by content hash, so re-putting one is harmless; wrangler has
# no cheap "skip if present" (it would be one request per file), so a rerun
# re-uploads everything. Nothing here touches CORS; see r2-cors.json.
set -euo pipefail

dry=0; prefix=""; pack=""
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
pack="$here/../../target/pack"
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry=1 ;;
    --prefix) prefix="${2:?--prefix needs a value}"; shift ;;
    --pack) pack="${2:?--pack needs a value}"; shift ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
    -*) echo "unknown option $1" >&2; exit 2 ;;
    *) break ;;
  esac
  shift
done
[ $# -eq 1 ] || { echo "usage: $0 [--dry-run] [--prefix P] [--pack DIR] <bucket>" >&2; exit 2; }
bucket="$1"
prefix="${prefix#/}"; prefix="${prefix%/}"
[ -f "$pack/manifest.json" ] || { echo "$pack/manifest.json missing; build the pack first (cargo run --release -p ksps-pack -- --game <Game/Data> --out target/pack)" >&2; exit 1; }
shopt -s nullglob
files=("$pack"/f/*.br)
[ ${#files[@]} -gt 0 ] || { echo "$pack/f has no .br files" >&2; exit 1; }

key() { if [ -n "$prefix" ]; then echo "$prefix/$1"; else echo "$1"; fi; }
put() { # put <key> <file> <content-type> <cache-control> [content-encoding]
  local args=(r2 object put "$bucket/$(key "$1")" --file "$2" --content-type "$3" --cache-control "$4" --remote)
  [ -n "${5:-}" ] && args+=(--content-encoding "$5")
  if [ "$dry" = 1 ]; then printf 'wrangler'; printf ' %q' "${args[@]}"; printf '\n'
  else npx wrangler "${args[@]}"; fi
}

apps=("$pack"/app/*.wasm)
[ ${#apps[@]} -gt 0 ] || echo "note: $pack/app has no .wasm (run tools/deploy/site.py); the site's wasm will not be on the pack" >&2

for f in "${files[@]}"; do
  put "f/$(basename "$f")" "$f" application/octet-stream "public, max-age=31536000, immutable" br
done
for f in "${apps[@]}"; do
  put "app/$(basename "$f")" "$f" application/wasm "public, max-age=31536000, immutable" br
done
put manifest.json "$pack/manifest.json" application/json "no-cache"
echo "done: ${#files[@]} files + ${#apps[@]} app wasm + manifest.json to $bucket${prefix:+/$prefix}$([ "$dry" = 1 ] && echo ' (dry run)')" >&2
