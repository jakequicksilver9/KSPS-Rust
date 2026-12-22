# KSPS

A Rust reimplementation of *Kelly Slater's Pro Surfer* (PC, 2003) that runs in
your browser.

**[Play it at ksps.io](https://ksps.io)**: nothing to install, works with
keyboard, gamepad or touch.

This is a reimplementation, not a recompilation. The surfing, wave simulation,
cameras and rendering are new Rust code, written from analysis of the original
Windows executable and checked against recordings of the original running.

## Status

Free surf is playable on 25 beaches, including night and big-wave versions,
with one surfer. You can paddle, take off, carve, ride the tube, get air, do
tricks and wipe out. Career mode, the other surfers and the original menus are
not included. A few things differ from the original on purpose: there is no
balance or special meter, and trick names are not shown.

## Playing

The browser version needs WebGPU: a current version of Chrome, Edge, Safari or
Firefox. iPhones and iPads need iOS or iPadOS 26. Android needs Chrome on
Android 12 or later.

For fullscreen on a phone, add the site to your home screen. Safari on iPhone
does not let web pages go fullscreen any other way.

| Action | Keyboard | Gamepad (Xbox names) |
| --- | --- | --- |
| Steer and paddle | WASD | Left stick |
| Jump | Space or Down | A |
| Floater, stand up | Up | Y |
| Grab turns | Right | B |
| Carve, snaps | Left | X |
| Spin left, spin right | Q, E | LB, RB |
| Camera mode, rear view | C, V | |
| Pause, change beach | Esc or P | Start |
| Show the controls | H | |

Touch controls appear by themselves on phones and tablets.

## Building

The repository does not contain any game files. To build and run it yourself
you need your own installed copy of the PC game and a current stable Rust
toolchain.

### Native viewer

Point `KSPS_GAME` at the game's folder (the one that holds `Game/Data`), then
name a beach:

```sh
export KSPS_GAME="/path/to/Kelly Slater's Pro Surfer"
cargo run --release -p ksps-viewer -- BEACHES/SEBASTIA.ST2
```

In PowerShell, set the variable with `$env:KSPS_GAME = "..."`.

### Browser build

This also needs [Trunk](https://trunkrs.dev), the `wasm32-unknown-unknown`
target, and Python 3 for the local file server.

```sh
rustup target add wasm32-unknown-unknown

# Build an asset pack from your own copy, and serve it on port 8787
cargo run --release -p ksps-pack -- --game "$KSPS_GAME/Game/Data" --out target/pack
python tools/deploy/serve_pack.py

# In a second terminal
cd crates/ksps-web
trunk serve --release
```

Then open <http://127.0.0.1:8080/?pack=http://127.0.0.1:8787>.

### Tests

```sh
cargo test --workspace
```

Tests that need the game files or recordings are skipped when they are missing.

## Layout

| Path | Contents |
| --- | --- |
| `crates/ksps-formats` | File format readers and the simulation engine, with no dependencies |
| `crates/ksps-game` | The game itself on [Bevy](https://bevyengine.org): rendering, input, cameras, menus |
| `crates/ksps-web` | The browser shell and asset loader |
| `crates/ksps-viewer` | The native viewer and development tools |
| `tools/pack` | Builds the browser asset pack from an installed copy |
| `tools/compare` | Records the original game and compares it with this one |
| `docs` | File format notes, plans and design documents |

## How it was made

The original executable was studied with Ghidra through
[REA](https://www.npmjs.com/package/rea-agents), and the game was run under
Wine so its state could be recorded frame by frame. Each part of the engine was
written up first and then ported, and its output was scored against those
recordings. Most of the code and notes were written with Claude Code.

Good places to start reading:

- [`tools/compare/PRIMER.md`](tools/compare/PRIMER.md): how a frame works, and
  which document covers what
- [`docs/st2-format.md`](docs/st2-format.md): the game's archive format
- [`tools/compare/WAVE_QUERY.md`](tools/compare/WAVE_QUERY.md): how the wave
  surface is computed

The notes quote short decompiled excerpts where they are needed to explain a
format or a behavior.

## License

The code in this repository is licensed under MIT or Apache-2.0, at your
option. That covers only this project's own code, not the original game or its
assets.

This is an unofficial fan project. It is not affiliated with or endorsed by
Kelly Slater, Activision, Treyarch, Beenox or Aspyr. All names and trademarks
belong to their owners.
