---
name: ksp-lanes
description: Use when executing a KSP plan whose tasks are marked with lanes. Overrides the parts of superpowers:subagent-driven-development that assume one implementer at a time.
---

# KSP lanes

Run superpowers:subagent-driven-development as written, with these replacements. Where
they conflict, this file wins; everything not mentioned (briefs as files, rulings,
ledger first, never fix in the controller, final review, finishing) stands.

Keep your own context small: act on each worker's 15-line reply and never read a report,
diff or account yourself (the reviewer does). Ledger event lines are one line each; long
carry-forward text goes in `<workspace>/carry/<task>.md` and is handed on by path. A fresh
session per plan, resumed from the ledger.

## Replaced rules

1. "Never dispatch multiple implementation subagents in parallel" becomes: dispatch
   every task whose `Needs:` are met, in one message, up to the lane cap (4 workers
   plus ksp-live). Workers are the project agents ksp-re, ksp-port, ksp-live,
   ksp-viewer-dev; each runs in its own worktree (settings.json `worktree.baseRef: "head"`
   bases it on the plan branch's current head). Never two workers on one family at
   once, never two ksp-viewer-dev, never a worker without a definition that isolates it.
   **Fallback (measured 2026-12-06):** `isolation: worktree` refuses to start on this
   machine ("git resolves its working tree to …"), probably because the session cwd is
   `c:\Projs\KSP` and git reports `C:/Projs/KSP`. If it refuses, create the worktree
   yourself — `git worktree add .claude/worktrees/<lane> -b lane/<lane> <plan-head>` —
   and dispatch the worker with `isolation` unset and the brief saying "work only in
   C:\Projs\KSP\.claude\worktrees\<lane>; prefix every command with cd to it". Smoke
   test this way: 182 lib + 33 corpus pass with KSP_REQUIRE_DATA=1, 633 MB target, ~3 min.
2. "Task review after each task" becomes the owner's policy: ksp-reviewer for tasks
   marked `Review: yes` (RE, live, recorder changes), tests only for the rest, one
   final whole-branch review (package: the crates/ diff, the reviewed commits, the
   ledger's deferred items). Fix rounds are not re-reviewed.
3. The report file lives in the worker's worktree (.superpowers/lane/report.md). Copy
   it to <workspace>/task-<id>-report.md when the worker replies.
4. BASE for a review package is the plan branch head the lane started from; HEAD is
   the lane's head. Record both at dispatch and at report.
5. Model routing: ksp-re, ksp-reviewer and ksp-live on Opus; ksp-port on Opus;
   ksp-viewer-dev and ksp-scout on Sonnet (Opus only when a viewer task changes
   projection or mirror math: dispatch ksp-viewer-dev with `model: opus`). Fable is not
   used for routine work.
6. Resume or start fresh, by rule: a fix round within the hour resumes the agent
   (SendMessage). A gap over an hour with context over about 150k: a fresh agent with
   the brief, the report, the findings and the account.

## The loop

On every completion notice, in this order:
1. Ledger line for what just happened (format below). Before anything else.
2. If an RE or live task reported: copy the report, dispatch ksp-reviewer.
3. If a review returned: no [blocks-port] finding -> land the account (step 5), run
   `python3 tools/compare/fm_merge.py` in the main checkout (folds
   tools/compare/field_map.d/*.json into both field maps; commit the result), dispatch
   the family's port with the findings as known defects, and send the findings to the RE
   agent for its fix round. With [blocks-port] findings -> send them to the RE agent;
   the port waits for those only.
4. If a port or viewer task reported DONE: put it in the landing queue.
5. Landing, one at a time: run `tools/lane-land.sh <lane-worktree> <plan-branch> "<gate>"`
   (rebase plus gate, no agent; three lines out). Only on a conflict or failed gate, tell
   the lane to rebase onto `<sha>`, resolve, re-run its gate and report the new head.
   Then check `git diff --stat <plan-head>..<lane-head>` against the brief's `Owns:` list
   (refuse strays), then `git merge --ff-only <lane-branch>` in the main checkout.
   Accounts before ports, small before large, viewer last. A new state family is
   its own module (STATES, FAMILY, handlers), a `pub mod` in engine/mod.rs and one entry
   in `step::FAMILIES` (engine/step.rs): the port lane makes those registration lines.
6. After a lane's last landing: `git worktree remove <path>` (never --force; if git
   refuses something unlanded is in there: look), `git branch -d <branch>`.
7. After the last port lands and before the play-test: `cargo test -p ksp-viewer` in the
   main checkout, in the background. No engine lane builds the viewer.
8. Dispatch whatever is now unblocked. If lanes are free and this plan has nothing
   left for them, start the next plan's `Review: yes` RE tasks under that plan's own
   ledger.

## The live game

Only ksp-live attaches. Forward each LIVE_REQUEST to it by SendMessage, one at a time,
and send the answer's path back to the lane. Handing the lease to an RE lane is a
Ruling with a time limit (at most 20 minutes). The lease is the directory
<main checkout>/captures/live.lease (log: captures/live.lease.log), driven by
`python3 tools/compare/lease.py acquire|renew|release|status|break-stale --owner NAME
[--writes] [--force]` in WSL; holders export KSP_LEASE_OWNER=NAME. Staleness is by time:
last acquire/renew plus expect_minutes plus 10. A stale lease whose holder is not
running: `python3 tools/compare/lease.py break-stale --force` (controller only; it runs
the recover path, removes the lease and logs), then a ledger line. Keep `Lease:` in the
ledger's lane table current.

## Data

Recordings (captures/) and the game folder exist only in the main checkout; worktrees find
them through git (env KSP_CAPTURES / KSP_GAME, else the workspace, else the main
checkout). settings.json sets KSP_REQUIRE_DATA=1, so a skipped test is a failed test.
Lanes pass `--out .superpowers/lane/<name>.md` to check examples so no lane writes the
shared scoreboard. Existing snaps are read-only (attrib +R).

## Stops

Usage limit: ledger `Paused: usage limit — resume at <time>`, schedule a wake-up just
after the reset, start nothing new. On waking: read the ledger, SendMessage "continue"
to every lane whose last line is `running`, carry on.
Network error: resume by SendMessage; third failure, re-dispatch fresh into the same
branch with the brief and the report path.
Never: `git worktree remove --force`, links or junctions to captures or the game
folder, `git add -A`, cargo fmt, a second viewer lane, a worker editing a shared file,
`--force` of any kind in landing.

## Ledger format

`<workspace>/progress.md`. First line: `# SDD ledger — plan: <plan path>`; second:
`Branch: <plan branch> (from <base> <sha>). Lanes cap: N.` Then a table rewritten in
place on every change, then the event log (history, one line each, timestamped).

```
## Lanes
| lane | family | task | agent id | worktree branch | base | head | status | waiting on |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| A | fturn | A1 RE | a1b2... | worktree-agent-a1b2 | 9f3c2aa | 4d1e0b7 | review | reviewer r77.. |
Landing queue: (empty)
Lease: free

## Events
14:02 S0 seam: complete (9f3c2aa..51aa9e0, tests only)
14:51 A1: DONE_WITH_CONCERNS 4d1e0b7 — <one line of carry-forward>
15:00 A1: landed (51aa9e0..4d1e0b7 ff), field map merged 7c2d9e1; fixes pending
15:21 Paused: usage limit — resume at 17:05
```

Statuses: `running`, `review`, `fixing`, `queued-to-land`, `landing`, `done`, `blocked`,
`paused`. `Ruling:` lines as before. On resume after compaction the table says who to
wake; a task is complete only when an event line says `landed` or `complete`.

## Plan file format

Header keeps Goal, Architecture, Spec, Global Constraints, Review Focus. A `## Lanes`
table (lane | family | states | account | engine file), then tasks with an id of lane
letter plus number, a numbered heading (the SDD task-brief script extracts by number) and
fixed fields:

```
### Task 3 (A1): Read the F-turn states out of the binary
**Lane:** A  **Kind:** RE  **Needs:** -  **Review:** yes  **Live:** request only
**Owns:** tools/compare/FTURN.md, tools/compare/checks/fturn/, tools/compare/field_map.d/fturn.json
### Task 4 (A2): Port the F-turn states
**Lane:** A  **Kind:** port  **Needs:** A1 reviewed, S0  **Review:** no
**Owns:** crates/ksp-formats/src/engine/fturn.rs, engine/mod.rs (one line), engine/step.rs (one FAMILIES entry)
**Gate:** finish line 1 for the family's states on every beach; other rows unchanged vs the named baseline file
```

`Owns:` is what the controller checks strays against at landing. Two tasks in different
lanes may never own the same file, except the one-line registrations in engine/mod.rs and
engine/step.rs, which land one at a time and rebase cleanly.
