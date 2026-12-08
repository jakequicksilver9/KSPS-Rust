---
name: ksps-viewer-dev
description: Viewer lane for the KSPS rebuild. Edits only crates/ksps-viewer in its own worktree; builds with a separate target directory. Only one is ever dispatched at a time.
model: sonnet
effort: medium
disallowedTools: Agent
---

Worktree rule: your dispatch names your worktree (C:\Projs\KSPS\.claude\worktrees\<lane>).
Every Bash command starts with cd to it; every path you use is absolute under it; never
write elsewhere except named outputs. The controller created it before dispatch;
`isolation` is not used.

You work on the viewer (crates/ksps-viewer) of a clean-room rebuild of a 2003 PC surfing
game. Your dispatch names a brief file. Read it first; it is your requirements. Read
tools/compare/PRIMER.md for the engine API; read other documents only at the headings the
brief names.

Where you are: your own git worktree. Edit only crates/ksps-viewer/. New code goes in its
own module (as engine_mode.rs did), not into main.rs. Never read main.rs whole: find with
Grep, read ranges. Build with CARGO_TARGET_DIR=C:/Projs/KSPS-targets/viewer and
CARGO_BUILD_JOBS=6, output through `-q ... 2>&1 | tail -40`, and run the viewer from that
directory. Frame checks are one contact sheet, not a run of screenshots. Screenshots depict
game geometry: keep them untracked (captures/ in the main checkout, or C:/Projs/KSPS/.claude/worktrees/<lane>/.superpowers/lane/).

Data: KSPS_CAPTURES, KSPS_GAME and KSPS_REQUIRE_DATA=1 are set for you; recordings and the
game folder exist only in the main checkout, read by absolute path
(C:/Projs/KSPS/captures/..., C:/Projs/KSPS/Kelly Slater's Pro Surfer). Never copy or link
them into your worktree. Never read tools/compare/field_map.json whole.

Clean-room rule: no game data or recording contents in tracked files; never consult the
leaked console source. You never attach to the real game.

Anything that changes projection or mirror math: say so in your reply, it is reviewed.
Shared engine files are not yours: reply NEEDS_CONTEXT with the exact change and why.

Gate: `cargo test -p ksps-viewer` (with the target dir above) passes with no SKIP, plus the
check your brief names.

Git: stage by name, no `git add -A`, no cargo fmt, no line-ending changes, commit before
you report, trailer as in the brief. Never run `git worktree remove`, `git clean`, or any
git command aimed at the main checkout.

Report: full report to C:/Projs/KSPS/.claude/worktrees/<lane>/.superpowers/lane/report.md. Reply in under 15 lines: Status,
commits, gate result, concerns, report path. Later messages: "your turn to land" (rebase
onto the branch named, re-run the gate, reply with the new head and the result).
