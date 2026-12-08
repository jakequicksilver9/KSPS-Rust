"""Where the untracked data lives: recordings (captures/) and the game folder.

They exist only in the main checkout; a worktree finds them through git.
Order for each: env var (KSPS_CAPTURES, KSPS_GAME), the workspace's own copy if
present, the main checkout's copy, else the workspace default (may not exist).
KSPS_REQUIRE_DATA=1 turns every skip() into a failure.
"""
import os
import re
import subprocess

REPO = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GAME_NAME = "Kelly Slater's Pro Surfer"


class DataMissing(RuntimeError):
    pass


def main_checkout(ws=REPO):
    """The main checkout `ws` belongs to (itself when it is the main one),
    from `git rev-parse --git-common-dir`; None if git cannot say."""
    try:
        out = subprocess.run(
            ["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
            cwd=ws, capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return main_from_gitfile(ws)
    return os.path.dirname(out) if out else main_from_gitfile(ws)


def main_from_gitfile(ws):
    """Fallback for a linked worktree whose .git file git cannot resolve (WSL
    python in a worktree made by Windows git: `gitdir: C:/...`). Parse
    `gitdir: <main>/.git/worktrees/<name>` and map `X:/` to `/mnt/x/`."""
    try:
        with open(os.path.join(ws, ".git")) as f:
            line = f.readline().strip()
    except OSError:
        return None
    if not line.startswith("gitdir:"):
        return None
    gd = line[len("gitdir:"):].strip().replace("\\", "/")
    m = re.match(r"^([A-Za-z]):/(.*)$", gd)
    if m and os.sep == "/":
        gd = "/mnt/" + m.group(1).lower() + "/" + m.group(2)
    parts = gd.rstrip("/").split("/")
    if len(parts) < 4 or parts[-2] != "worktrees" or parts[-3] != ".git":
        return None
    return "/".join(parts[:-3]) or None


def resolve(env, ws, rel, main):
    if env:
        return env
    here = os.path.join(ws, rel)
    if os.path.exists(here):
        return here
    if main:
        there = os.path.join(main, rel)
        if os.path.exists(there):
            return there
    return here


def _lookup(var, rel):
    return resolve(os.environ.get(var), REPO, rel, main_checkout(REPO))


def captures():
    return _lookup("KSPS_CAPTURES", "captures")


def snap_dir():
    return os.path.join(captures(), "compare", "snap")


def game_root():
    """The game folder (the one holding Game/)."""
    return _lookup("KSPS_GAME", GAME_NAME)


def game():
    return os.path.join(game_root(), "Game")


def require_data():
    return os.environ.get("KSPS_REQUIRE_DATA") == "1"


def skip(why, require=None):
    """Report missing data: print SKIP, or raise under KSPS_REQUIRE_DATA=1."""
    if require is None:
        require = require_data()
    if require:
        raise DataMissing("KSPS_REQUIRE_DATA=1 but data is missing: " + why)
    print("SKIP: " + why)
