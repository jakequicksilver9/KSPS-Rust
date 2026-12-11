"""Check the rider's body in a wipe-out and WIPEOUT_CAM_2 (WIPEBODY.md) on the recordings.

Builds and runs probe/ (a detached Cargo crate on ksps-formats) over every recording that
holds a wipe-out and a `view` region: the camera recording (with the `timers` region, so
the animation controller is recorded), the query_* files (controller built by rule) and
the takeoff_* files (only the end of each wipe-out kept: the look test only).

What it predicts, and from what (WIPEBODY.md section 6 has the table):

  look    The view of record N looks at the BIP01 PELVIS bone posed from record N: the
          rider node's translation and rows plus the rows times the PELVIS position of the
          clip at the controller's time (the root node's translation dropped), blended
          node by node from the previous pose while a blend runs. Inputs from N (and the
          clip history of earlier records). Checked: the view's column 2.
  target  Call M of FUN_004e3bc0 from record M (phase, bone, wave) and record M-1's eye
          (the camera's matrix, where the water is asked): before phase 4 the held eye
          (pushed out to 3.0 from the pelvis), y = water + 1; in phases 4/5 the pelvis +
          3.5 * the direction frozen at the last earlier call, y = water - 0.8; y is
          clamped to the lowest so far in every phase. Checked against the target the
          spring's three eyes M-1, M, M+1 imply (record M+1's eye is the checked value,
          not an input).
  chain   The same on its own eye and state from the crash (spring reset at record
          a-1's eye). Inputs from N only. Beside it the viewer's model as of ab01fea
          (rider node, drawn surface, water held from the first frame under water).

usage: python check_wipebody.py [SNAP ...]   (detail: .superpowers/lane/wipebody/, full
       output .superpowers/lane/wipebody.txt)
"""
import glob
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', '..'))  # tools/compare (dataroot)
import dataroot  # noqa: E402

REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
LANE = os.path.join(REPO, '.superpowers', 'lane')
OUT = os.path.join(LANE, 'wipebody.txt')


def recordings():
    snap = dataroot.snap_dir()
    cam = os.path.join(dataroot.captures(), 'live', 'camera', 'sebastian', 'plan8_camera_seb.snap')
    out = [cam] if os.path.exists(cam) else []
    out += sorted(glob.glob(os.path.join(snap, 'query_*.snap')))
    out += sorted(glob.glob(os.path.join(snap, 'takeoff_*.snap')))
    return out


def main(argv):
    snaps = argv or recordings()
    if not snaps or not os.path.isdir(dataroot.game()):
        dataroot.skip('no recordings or game install')
        return 0
    os.makedirs(LANE, exist_ok=True)
    env = dict(os.environ, CARGO_TARGET_DIR=os.path.join(LANE, 'target'),
               KSPS_GAME=dataroot.game_root())
    cmd = ['cargo', 'run', '-q', '--release', '--', '--detail',
           os.path.join(LANE, 'wipebody')] + snaps
    p = subprocess.run(cmd, cwd=os.path.join(HERE, 'probe'), env=env,
                       capture_output=True, text=True)
    with open(OUT, 'w') as f:
        f.write(p.stdout)
        f.write(p.stderr)
    lines = p.stdout.strip().splitlines()
    for line in lines[:39]:
        print(line)
    if p.returncode != 0 and not any(l.startswith(('PASS', 'FAIL')) for l in lines):
        print('probe failed: ' + p.stderr.strip()[-300:])
    print('detail: %s' % OUT)
    return p.returncode


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
