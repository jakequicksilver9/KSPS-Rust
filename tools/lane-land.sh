#!/usr/bin/env bash
# Land one lane without waking its agent: rebase the lane's worktree onto the plan
# branch, run the lane's gate there, print three lines. Never forces anything.
#
#   tools/lane-land.sh <lane-worktree> <plan-branch> "<gate command>"
#
# Output (always exactly three lines):
#   REBASE: ok <old> -> <new> onto <plan> | CONFLICT (aborted; lane head <sha> unchanged) | <reason>
#   GATE: pass (<counts>; log <path>) | FAIL (exit N, <counts>; log <path>) | skipped
#   HEAD: <lane head sha> <lane branch>
# Exit: 0 clean + gate passed; 1 rebase conflict (aborted); 2 gate failed (the rebase is
# kept: the lane's commits are intact, only rebased); 3 usage or a dirty/missing worktree.
# Each landing keeps its own log, <worktree>/.superpowers/lane/land-gate-<new head>-<time>.log;
# <counts> sums its cargo `test result:` lines (passed, failed, ignored, over how many runs).
# The controller then runs `git merge --ff-only <lane-branch>` in the main checkout.
set -u
wt=${1:-}; plan=${2:-}; gate=${3:-}
if [ -z "$wt" ] || [ -z "$plan" ] || [ -z "$gate" ]; then
  printf 'REBASE: usage: lane-land.sh <lane-worktree> <plan-branch> "<gate command>"\nGATE: skipped\nHEAD: -\n'
  exit 3
fi
g() { git -C "$wt" "$@"; }
if ! g rev-parse --git-dir >/dev/null 2>&1; then
  printf 'REBASE: not a git worktree: %s\nGATE: skipped\nHEAD: -\n' "$wt"; exit 3
fi
if ! g rev-parse --verify -q "$plan^{commit}" >/dev/null; then
  printf 'REBASE: no such branch: %s\nGATE: skipped\nHEAD: -\n' "$plan"; exit 3
fi
if [ -n "$(g status --porcelain --untracked-files=no)" ]; then
  printf 'REBASE: worktree has uncommitted changes\nGATE: skipped\nHEAD: %s\n' "$(g rev-parse --short HEAD)"; exit 3
fi
branch=$(g rev-parse --abbrev-ref HEAD)
old=$(g rev-parse --short HEAD)
if ! g rebase "$plan" >/dev/null 2>&1; then
  g rebase --abort >/dev/null 2>&1
  printf 'REBASE: CONFLICT (aborted; lane head %s unchanged) onto %s\nGATE: skipped\nHEAD: %s %s\n' \
    "$old" "$plan" "$(g rev-parse --short HEAD)" "$branch"
  exit 1
fi
new=$(g rev-parse --short HEAD)
printf 'REBASE: ok %s -> %s onto %s\n' "$old" "$new" "$plan"
wt=$(cd "$wt" && pwd)
log="$wt/.superpowers/lane/land-gate-$new-$(date +%Y%m%d-%H%M%S).log"
mkdir -p "$(dirname "$log")"
( cd "$wt" && KSPS_REQUIRE_DATA=1 bash -c "$gate" ) >"$log" 2>&1
rc=$?
counts=$(grep -E '^test result:' "$log" | awk '
  { for (i = 1; i < NF; i++) {
      if ($(i + 1) ~ /^passed/) p += $i
      if ($(i + 1) ~ /^failed/) f += $i
      if ($(i + 1) ~ /^ignored/) ig += $i }
    n++ }
  END { if (n) printf "tests: %d passed, %d failed, %d ignored over %d runs", p, f, ig, n
        else printf "no test result lines" }')
if [ $rc -eq 0 ]; then
  printf 'GATE: pass (%s; log %s)\nHEAD: %s %s\n' "$counts" "$log" "$new" "$branch"
  exit 0
fi
printf 'GATE: FAIL (exit %s, %s; log %s)\nHEAD: %s %s\n' "$rc" "$counts" "$log" "$new" "$branch"
exit 2
