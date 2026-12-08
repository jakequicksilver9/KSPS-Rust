# Kelly Slater's Pro Surfer → Rust: Attack Plan

**Target:** KSPS **PC/Windows** (2003, published by Aspyr, ported by Beenox from Treyarch's 2002 console original).
**Engine:** Treyarch **NGL** ("Next-Generation Libraries" — a cross-team rendering library Treyarch formed around 2002).
**Output:** A Rust reimplementation that loads assets from the user's own installed copy. No assets, no original code, ever committed.

Why the PC build is the right target: it is a **32-bit x86 PE**. That means Ghidra decompiles it well, REA's Windows provider accepts it, and it runs natively under a debugger on this machine — so the original can serve as a live oracle. The PS2 (MIPS R5900) and GameCube (PowerPC) builds offer none of that.

---

## 0. The decision that has to happen first

A GitHub repo, `historicalsource/kelly-slaters-pro-surfer`, contains what is presented as the original 2002 PS2 source, laid out as `KS/`, `NGL/`, `NSL/`, `NVL/`. This is Activision's proprietary code under no open license.

**Two paths:**

- **Path A — clean.** Nobody who writes code for this project reads that repo. Everything is derived from the binary you own, plus public documentation. The result is publishable and defensible; this is what every decomp/reimplementation project that has survived does.
- **Path B — read it.** Much faster, but the output is a derivative work of leaked proprietary source. It is unpublishable, and the contamination is permanent and per-contributor — you cannot un-read it later.

**Recommendation: Path A.** Two reasons beyond the legal one. First, that source is the **PS2** build — its renderer, file layout, and memory model are precisely the things that differ in your PC target, so it would actively mislead on the platform details that matter most. Second, everything structural you'd want from it, REA can recover from your binary anyway.

What *is* fine: public facts about the architecture. That NGL is the renderer, NSL the audio/streaming layer, and NVL the FMV layer is documented in Treyarch's own published postmortem and visible in a directory listing. Use that as a map. Don't open the files.

The rest of this plan assumes Path A.

---

## 1. Phase 0 — Environment (do this now, during the download)

Three things are currently blocking, all fixable in under an hour.

**STATUS: COMPLETE — 2026-10-13.** All items below are done and verified.

| Item | Was | Now |
|---|---|---|
| Node.js | v20.19.2 — too old | **v24.21.0** via nvm (clears the ≥24.11 floor) |
| Ghidra | not installed | **12.1.4** at `C:\Users\jakeq\tools\ghidra_12.1.4_PUBLIC` — REA's exact verified version |
| JDK | Java 22, `JAVA_HOME` unset | **JDK 22** at `C:\Program Files\Java\jdk-22`; `JAVA_HOME` set persistently. Full JDK with `javac` confirmed |
| `GHIDRA_INSTALL_DIR` | unset | set persistently |
| REA | cloned only | **npm `rea-agents@6.4.0` installed globally**, registered with Claude Code |

### The npm-vs-source question — resolved by testing, and it inverted

The original reasoning was: REA's docs say *"Native x86 (32-bit) PE support is available on repository main; npm releases through 5.0.0 admit x86-64 PE targets on Windows"* — so run from the clone, because KSPS's exe is 32-bit.

**That was wrong, in both directions:**

1. The source clone **cannot** work on Windows. Its Windows native addon is not prebuilt, and `npm run build:windows-native` fails with *"The Windows x64 artifact build lane currently requires Linux and MinGW-w64."* Without it, `ghidra-native_authority` reports `unsupported_host` and native analysis is dead.
2. The npm package at **6.4.0 does admit 32-bit PE** — the "through 5.0.0" caveat referred to older releases, and npm's latest now matches main's version. It also ships the prebuilt native addon.

**Verified empirically** against a known 32-bit PE (`C:\Windows\SysWOW64\attrib.exe`):

```
format: pe
architecture: x86
provider: Ghidra 12.1.4
```

So: **use the global npm package for analysis.** Keep the clone at `../rea` as readable source — it is still the best documentation of REA's internals and contracts, and that is how the above was diagnosed.

Windows x86 PE support remains explicitly **experimental** ("P0", read-only, 25 operations). It is read-only by design, which is what we want.

### Verified state of `rea doctor`

Green: `node`, `host`, `ghidra`, `ghidra-platform`, `ghidra-architecture`, `ghidra-installation`, `ghidra-version`, `ghidra-headless`, `ghidra-native_decompiler` (`win_x86_64`, matches host), `ghidra-java`, `ghidra-native_authority`, and the Claude Code registration.

`healthy: false` overall, driven entirely by things that do not apply here:

- `hopper` — macOS-only engine; we use Ghidra.
- `ida-registration` — no IDA license.
- `skill:identity` — stale metadata probe. The skill is genuinely installed at `~/.claude/skills/reverse-engineer-anything/` and loads correctly.
- `registration:{copilot_cli,cursor,gemini_cli,opencode,vscode}` — editors not in use.

Treat `healthy: false` as expected on this machine. The signal to watch is the `ghidra-*` block.

### Claude Code MCP registration

Written to `C:\Users\jakeq\.claude.json`, correctly carrying both env vars so the MCP server does not depend on an incidental shell PATH:

```json
"rea": {
  "command": "C:\\nvm4w\\nodejs\\node.exe",
  "args": ["C:\\nvm4w\\nodejs\\node_modules\\rea-agents\\scripts\\rea.mjs", "mcp"],
  "env": {
    "GHIDRA_INSTALL_DIR": "C:\\Users\\jakeq\\tools\\ghidra_12.1.4_PUBLIC",
    "JAVA_HOME": "C:\\Program Files\\Java\\jdk-22"
  }
}
```

**Restart Claude Code** to pick up the MCP server.

### Static vs dynamic, on Windows

- **Static (Ghidra via REA): Windows-supported.** This is the main analysis path.
- **Dynamic (Frida): REA's Frida lane is Linux-verified.** Frida itself works fine on Windows, so plan to drive **Frida directly** for runtime instrumentation rather than through REA. This matters in Phase 3.

---

## 2. Phase 1 — Recon (the hour the download lands)

Inventory before analysis. Produce `docs/recon.md`.

1. **Install tree** — every file, size, extension. Archives vs loose data. Which DLLs ship alongside.
2. **The executable** — PE32 confirmation, linker/compiler version, imports (`d3d8.dll`? `dinput8`? Bink?), exports, section layout.
3. **Hunt for free symbols.** This is the highest-value hour in the whole project:
   - **Assert strings.** C++ titles of this era routinely leave `__FILE__` paths in shipped asserts. If present, they hand you the original source tree — directory names, file names, sometimes function names — straight from *your* binary. Entirely legitimate.
   - **RTTI.** MSVC-era C++ with RTTI enabled leaks class names and inheritance graphs.
   - **Leftover `.pdb` path**, debug sections, logging format strings.

   A binary that leaks its class names is a dramatically different project from one that doesn't. Find out immediately — it reshapes every later phase.

---

## 3. Phase 2 — Asset pipeline (before any engine code)

**Do this first.** It is counterintuitive but it is why projects succeed. You cannot test anything without loading real data; container and texture formats are far easier to reverse than game logic; and the first rendered level is the morale and validation milestone that carries the project.

Order: **container/archive → textures → static geometry → level/wave data → animation → audio banks → script & stat tables.**

**Method per format.** Locate the loader in Ghidra through REA by tracing from the file APIs (`CreateFileA`/`fopen`) and from the extension string literals; read the parse loop; write a Rust parser; validate.

**The validation rule that keeps you honest:** a parser is only correct when it consumes **100% of every file of that type in the install, with zero unexplained trailing bytes**. That is falsifiable, automatable, and catches the "I guessed the header and it looked plausible" failure that silently poisons later phases.

Ship these as real crates with a headless CLI from day one so they run in CI.

---

## 4. Phase 3 — The differential harness (the spine of the project)

This is the part most projects skip and later wish they hadn't. Build it before the physics, not after.

The original runs natively on your machine. Exploit that:

1. Attach **Frida** to the running game; hook the per-frame update.
2. Dump per-frame state — surfer position, velocity, orientation, wave parameters, raw input — to a trace file.
3. Record **deterministic input sequences** (scripted controller input, fixed start state).
4. Replay the identical inputs through the Rust port.
5. **Diff the trajectories numerically.**

The payoff: every physics function you port gets a **pass/fail against the original**, not a judgment call. For a game whose entire value is how the board feels on the wave, "looks about right" is not a standard you can ship on. This converts the hardest, most subjective part of the project into a regression suite.

This maps onto REA's own model — its `compare-authority-candidate` stage and reconstruction obligation ledgers exist to track exactly this kind of claim-with-evidence.

---

## 5. Phase 4 — Renderer

**Recommendation: Bevy, dropping to raw `wgpu` for passes where NGL's semantics demand it.** Bevy gives you ECS, asset handling, input, and windowing immediately, and it is what the comparable Rust reimplementation projects converged on. Bare `wgpu` buys control you don't need yet and costs months you do.

**Milestone:** one static level, correct geometry and textures, free camera. This is the "it's real" moment — target it hard.

---

## 6. Phase 5 — Simulation (the soul of the game)

Strict order, because each depends on the last: **wave → board/water interaction → trick state machine → scoring.**

- **The wave is the world.** Everything else is defined relative to it. Reverse its surface representation first — whether it's an animated mesh, a parametric surface, or a height function — because every downstream system queries it.
- **Board/water interaction is the hard part.** Budget accordingly and lean on the Phase 3 harness continuously.
- **Watch for x87.** A 2003 MSVC build uses the x87 FPU with 80-bit internal intermediates. Rust uses SSE doubles/floats. This *will* produce divergence that looks like a logic bug and isn't. Decide early whether to chase bit-exactness or accept a documented drift tolerance.
- **Tricks and scoring are often data, not code** — table- or script-driven. A good chunk may simply fall out of Phase 2.

---

## 7. Phase 6 — Systems, audio, video, UI

- **Audio (NSL role):** 3D positional + streaming music. `kira` or `rodio`, or Bevy's audio.
- **FMV (NVL role):** likely **Bink** (`.bik`) on the PC build. Bink is proprietary — plan to stub cutscenes initially rather than take on a decoder dependency.
- Career/progression, menus, save format.

---

## 8. Phase 7 — Hardening and release posture

- **Never commit assets or original code.** The loader points at the user's own installed copy and refuses to run without it. This is the single rule that keeps the project alive.
- CI: format round-trip tests + trace diffs on every commit.
- Document each format under `docs/formats/` as you go — this is the durable artifact even if the port stalls.
- Ship a `DISCLAIMER.md` early: unaffiliated, requires an owned copy, no assets distributed.

---

## 9. Proposed repo layout

```
KSPS/
  crates/
    ksps-formats/   # parsers — archives, textures, models, levels
    ksps-extract/   # headless CLI over ksps-formats
    ksps-trace/     # Frida capture format + trajectory differ
    ksps-render/    # wgpu/Bevy rendering
    ksps-sim/       # wave + board physics
    ksps-game/      # glue, state, progression
  tools/
    frida/         # instrumentation scripts
    ghidra/        # analysis scripts
  docs/
    ATTACK_PLAN.md
    recon.md
    formats/       # one spec per reversed format
    findings/      # per-function evidence records
```

---

## 10. The working loop

The repeatable unit of work, once set up:

1. Pick **one** concrete behavior ("how does the combo multiplier decay").
2. REA locates the function and returns pseudocode **with its evidence**.
3. Write the Rust equivalent plus test vectors captured from the original.
4. Verify numerically through the Phase 3 harness.
5. Record the finding and its evidence under `docs/findings/`.

Small, evidence-backed, verified increments. The discipline is what makes a project this size finishable.

---

## 11. Risks, stated plainly

| Risk | Reality | Mitigation |
|---|---|---|
| **Scope** | A full 3D game. This is a multi-year effort at solo pace. | Vertical slice first; aggressive milestones; formats documented early so the work survives a stall. |
| **Float divergence (x87)** | Near-certain, and it mimics logic bugs. | Decide the tolerance policy early; the trace harness localizes it. |
| **REA Windows x86 is experimental** | Explicitly "P0", read-only, 25 operations. | Ghidra standalone is the fallback for anything REA won't admit. |
| **Bink FMV** | Proprietary. | Stub cutscenes. |
| **Asset-format wall** | A compressed or obfuscated container could stall Phase 2. | Attack it with the runtime harness — hook the decompressor and read its output buffer. |

---

## 12. Definition of the first vertical slice

> One level loads from the user's installed copy. One surfer renders on the wave. The board responds to controller input, and its trajectory tracks a captured trace from the original within a documented tolerance for ten seconds of play.

Hitting that proves the pipeline, the renderer, the physics approach, and the verification method all work together. Everything after it is volume, not risk.
