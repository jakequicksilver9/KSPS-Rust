"""AIRFIX.md checker: every headline of the account, from the recordings.

Builds `examples/airfix.rs` twice against the committed crate (`build.sh`):
as committed (HEAD) and with the fix of item (a) applied to the copy
(OPEN_SPINS=1). Then runs, on the recordings found through dataroot:

  (a) spin   free runs of plan7_spinkeys_seb_{c,25,b3} (+ one-step on
             {bj3,bl3,bany}, whose S cannot seed a session) at HEAD and opened
  (b) axis   one step into each first 0x12 pass: the rotation axis
  (c) collide.py: airborne crashes with code 0xc in every recording
  (d) node59.py: the rider node in 0x59 (no step)
  (e) contact / rows: plan6_land_seb_steer 18484, the wave-row word
  slide      free runs of plan7_slide_{seb,tre,ind}_1 (touchdowns)

Prints at most 40 lines (the SUMMARY lines); detail goes to
.superpowers/lane/airfix_*.txt. Nothing here reads record N+1 into a
prediction: the free runs use the recorded inputs only, the one-step runs
seed from record N and score against N+1.

    python tools/compare/checks/airfix/check_airfix.py [--work DIR] [--no-build]
"""
import argparse
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
LANE = os.path.join(ROOT, ".superpowers", "lane")
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
import dataroot  # noqa: E402


def bash():
    """Git Bash on Windows (the System32 bash is WSL's and cannot see C:/)."""
    if os.name != "nt":
        return "bash"
    for c in (os.environ.get("KSPS_BASH"), "C:/Program Files/Git/bin/bash.exe"):
        if c and os.path.exists(c):
            return c
    return "bash"


def build(work, open_spins):
    env = dict(os.environ)
    env["OPEN_SPINS"] = "1" if open_spins else "0"
    fwd = lambda s: s.replace("\\", "/")  # noqa: E731 (bash on Windows)
    subprocess.run([bash(), fwd(os.path.join(HERE, "build.sh")), fwd(work)], check=True, env=env,
                   stdout=subprocess.DEVNULL)
    exe = os.path.join(work, "target", "release", "examples", "airfix")
    return exe + (".exe" if os.name == "nt" else "")


def run(exe, args, tag, out):
    r = subprocess.run([exe] + args, capture_output=True, text=True)
    path = os.path.join(LANE, "airfix_%s.txt" % tag)
    with open(path, "a") as f:
        f.write(r.stdout + r.stderr)
    for line in r.stdout.splitlines():
        if line.startswith("SUMMARY"):
            out.append(line[len("SUMMARY "):])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--work", default=os.path.join(LANE, "airfix-build"))
    ap.add_argument("--no-build", action="store_true")
    a = ap.parse_args()
    os.makedirs(LANE, exist_ok=True)
    for f in os.listdir(LANE):
        if f.startswith("airfix_") and f.endswith(".txt"):
            os.remove(os.path.join(LANE, f))
    head_w, open_w = a.work + "-head", a.work + "-open"
    if a.no_build:
        ext = ".exe" if os.name == "nt" else ""
        head = os.path.join(head_w, "target", "release", "examples", "airfix" + ext)
        opened = os.path.join(open_w, "target", "release", "examples", "airfix" + ext)
    else:
        head, opened = build(head_w, False), build(open_w, True)
    game = dataroot.game_root()
    comp = os.path.join(dataroot.captures(), "compare")
    snap = dataroot.snap_dir()
    out = []

    def c(name):
        return os.path.join(comp, name)

    # (a)
    for tag, exe in (("HEAD", head), ("open", opened)):
        for f in ("c", "25", "b3"):
            n = "plan7_spinkeys_seb_%s" % f
            before = len(out)
            run(exe, ["spin", game, c(n + ".snap"), c(n + ".log")], "spin_" + tag, out)
            out[before:] = ["[%s] %s" % (tag, x) for x in out[before:] if not x.startswith("spin1")
                            and (tag == "HEAD" or "differed" not in x)]
    for f in ("bj3", "bl3", "bany"):
        n = "plan7_spinkeys_seb_%s" % f
        before = len(out)
        run(head, ["spin", game, c(n + ".snap"), c(n + ".log")], "spin1", out)
        out[before:] = [x for x in out[before:] if x.startswith("spin1")]
    # (b)
    snaps = [os.path.join(snap, x) for x in sorted(os.listdir(snap))
             if x.endswith(".snap") and x.split("_")[0] in ("coverage", "query", "takeoff")]
    snaps += [c(x) for x in sorted(os.listdir(comp)) if x.startswith("plan7_") and x.endswith(".snap")]
    run(head, ["axis", game] + snaps, "axis", out)
    # (e)
    for row in ("0", "1"):
        run(head, ["contact", game, c("plan6_land_seb_steer.snap"), "18484", row], "contact", out)
    for n in ("plan6_land_seb_steer", "plan6_land_seb_sm2b", "plan6_land_seb_jumps", "plan7_slide_seb_1"):
        before = len(out)
        run(head, ["rows", game, c(n + ".snap")], "rows", out)
    # slide launches
    for f in ("seb_1", "tre_1", "ind_1"):
        n = "plan7_slide_" + f
        run(head, ["slide", game, c(n + ".snap"), c(n + ".log")], "slide", out)
    # (c), (d)
    for script in ("collide.py", "node59.py"):
        r = subprocess.run([sys.executable, os.path.join(HERE, script)], capture_output=True, text=True)
        with open(os.path.join(LANE, "airfix_%s_out.txt" % script[:-3]), "w") as f:
            f.write(r.stdout + r.stderr)
        out += [script[:-3] + ": " + x.strip() for x in r.stdout.splitlines()[:4]]
    for line in out[:40]:
        print(line)


if __name__ == "__main__":
    main()
