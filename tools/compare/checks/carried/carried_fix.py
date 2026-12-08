"""CARRIED.md's fixes, as edits to a COPY of crates/ksps-formats/src (argv[1]).

Run by build.sh (FIX=1) on a scratch copy; never on the tree. It is the
smallest change that makes each item of CARRIED.md match the binary, so the
port lane can apply it by hand (or diff the copy). Each edit names its
section. Line endings are normalised to LF in the copy it edits.
Left for the port: the now-unused takeoff.rs `duck_settle`, `slerp_game`,
`SLERP_DEAD`, `SLERP_MIN_ANGLE` (warnings only), and the module docs that
list `flight_orientation` / `jump_settle` as ORACLE-FED reads.
"""
import re, sys, os
CRLF, LF = chr(13) + chr(10), chr(10)
root = sys.argv[1]
def edit(rel, old, new, count=1):
    p = os.path.join(root, rel)
    s = open(p, encoding='utf-8', newline='').read().replace(CRLF, LF)
    n = s.count(old)
    if n != count:
        sys.exit("%s: %d matches for %r" % (rel, n, old[:60]))
    s = s.replace(old, new)
    open(p, 'w', encoding='utf-8', newline='').write(s)

L = 'engine/limits.rs'
# 1. The game's quaternion conversions and slerp (CARRIED.md 1).
s = open(os.path.join(root, L), encoding='utf-8', newline='').read().replace(CRLF, LF)
a = s.index('/// The unit quaternion `(w, x, y, z)` of rows `m` (row vectors).')
b = s.index('/// A controller time as the pose samples it')
new = '''/// `FUN_0059b0d0` then `FUN_0049ece0` (CARRIED.md 1): the rows scaled by
/// `1 / |row 0|`, then the quaternion `(w, x, y, z)`, trace branch first,
/// every operation in f32 in the binary's order.
pub(super) fn rows_quat(m: [V; 3]) -> [f32; 4] {
    let l = ((m[0][0] * m[0][0] + m[0][1] * m[0][1]) + m[0][2] * m[0][2]).sqrt();
    let inv = if l == 0.0 { 1.0 } else { 1.0 / l };
    let m = m.map(|r| r.map(|c| c * inv));
    let tr = (m[1][1] + m[0][0]) + m[2][2];
    if tr > 0.0 {
        let s = (tr + 1.0).sqrt();
        let w = s * 0.5;
        let s = 0.5 / s;
        return [w, (m[2][1] - m[1][2]) * s, (m[0][2] - m[2][0]) * s, (m[1][0] - m[0][1]) * s];
    }
    let (mut u, mut i6, mut i4) = (0, 1, 2);
    if m[0][0] < m[1][1] {
        (u, i6, i4) = (1, 2, 0);
    }
    if m[u][u] < m[2][2] {
        (u, i6, i4) = (2, 0, 1);
    }
    let mut s = ((m[u][u] - m[i6][i6]) - m[i4][i4] + 1.0).sqrt();
    let mut c = [0.0f32; 3];
    c[u] = s * 0.5;
    if s != 0.0 {
        s = 0.5 / s;
    }
    c[i6] = (m[i6][u] + m[u][i6]) * s;
    c[i4] = (m[i4][u] + m[u][i4]) * s;
    [(m[i4][i6] - m[i6][i4]) * s, c[0], c[1], c[2]]
}

/// `FUN_0049ee20`: the rows of quaternion `q` (`(w, x, y, z)`).
pub(super) fn quat_rows(q: [f32; 4]) -> [V; 3] {
    let [w, x, y, z] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (wx2, xx2) = (x2 * w, x2 * x);
    [
        [1.0 - (z2 * z + y2 * y), y2 * x - z2 * w, z2 * x + y2 * w],
        [y2 * x + z2 * w, 1.0 - (z2 * z + xx2), z2 * y - wx2],
        [z2 * x - y2 * w, z2 * y + wx2, 1.0 - (y2 * y + xx2)],
    ]
}

/// `0x632f84`: the slerp's dead zone; `0x632f80`: its least angle.
const SLERP_DEAD: f32 = 0.999999;
const SLERP_MIN_ANGLE: f32 = 1e-7;

/// `FUN_0049ef10` then `FUN_004d6000` (CARRIED.md 1): the dot in the order
/// 0, 3, 2, 1, in f32; above 0.999999 the start unchanged; the shorter arc;
/// the angle from the table `0x6d21c8` (`FUN_004a35a0`: `acos((i - 8192) /
/// 8192)`) at `i = trunc((d + 1) 8192)`; below 1e-7 the start again. The
/// settle normalises every result, the early returns included (`0x4d5f63`).
fn slerp(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    norm_quat(slerp_raw(a, b, u))
}

/// `FUN_004d6000`: `s = ((q0 q0 + q1 q1) + q2 q2) + q3 q3`; when `s` exceeds
/// `9.9999994e-11`, `q *= 1 / sqrt(s)`.
fn norm_quat(q: [f32; 4]) -> [f32; 4] {
    let n2 = ((q[0] * q[0] + q[1] * q[1]) + q[2] * q[2]) + q[3] * q[3];
    if n2 > 9.999_999_4e-11 {
        let k = 1.0 / n2.sqrt();
        return q.map(|c| k * c);
    }
    q
}

/// `FUN_0049ef10` alone (no normalisation).
fn slerp_raw(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    let mut d = ((a[0] * b[0] + b[3] * a[3]) + b[2] * a[2]) + b[1] * a[1];
    if d > SLERP_DEAD {
        return a;
    }
    let mut b = b;
    if !(d >= 0.0) {
        d = (-d).min(1.0);
        b = b.map(|c| -c);
    }
    let i = ((d + 1.0) * 8192.0) as i32;
    let th = (f64::from((i - 0x2000) as f32 * (1.0 / 8192.0))).acos() as f32;
    if th.abs() < SLERP_MIN_ANGLE {
        return a;
    }
    let sin = |v: f32| f64::from(v).sin() as f32;
    let inv = 1.0 / sin(th);
    let (k0, k1) = (sin((1.0 - u) * th) * inv, sin(th * u) * inv);
    [0, 1, 2, 3].map(|j| b[j] * k1 + k0 * a[j])
}

'''
s = s[:a] + new + s[b:]
open(os.path.join(root, L), 'w', encoding='utf-8', newline='').write(s)

# 1. The flight: node from the pre-settle rows, then the settle (no oracle).
edit(L, '''        self.flight_orientation();
        self.node_from_body();
        self.node_t = new_pos;''', '''        // 0x4b5cfe: the node takes the rows before the settle (CARRIED.md 1).
        self.node_from_body();
        self.node_t = new_pos;
        self.flight_orientation();''')
s = open(os.path.join(root, L), encoding='utf-8', newline='').read().replace(CRLF, LF)
a = s.index('    pub(super) fn flight_orientation(&mut self) {')
b = s.index('    /// `FUN_004b0110` and `FUN_004cbf80`: the respawn (LIMITS.md 4.1).')
s = s[:a] + '''    pub(super) fn flight_orientation(&mut self) {
        // 0x4b5d27: FUN_004d5bc0(0, h, 1) on the body.
        let rows = self.settle(false, self.rows());
        self.set_rows(rows);
    }

''' + s[b:]
open(os.path.join(root, L), 'w', encoding='utf-8', newline='').write(s)
edit(L, '''pub const ORACLE_READS: &[&str] = &[
    "flight_orientation",
''', '''pub const ORACLE_READS: &[&str] = &[
''')
# 3. The respawn keeps the rows when base_state is 7 (0x4b01e4).
edit(L, '''        // `Ry(pi)` applied to the matrix at `0x6e6668` (.bss, not read;
        // taken as the identity).
        let r = [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
        self.set_rows(r);''', '''        // `Ry(pi)` applied to the matrix at `0x6e6668` (.bss, not read;
        // taken as the identity), unless base_state is 7 (`0x4b01e4`: the
        // duck dive's wave call keeps the rows, CARRIED.md 3).
        let r = if self.u(p::BASE_STATE) == 7 {
            self.rows()
        } else {
            [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]
        };
        self.set_rows(r);''')

R = 'engine/ride.rs'
# 1. The launch frame: no settle (FUN_004b2480 calls none).
edit(R, '''                            self.node_kept = true;
                            self.flight_orientation();
                            return;''', '''                            self.node_kept = true;
                            return;''')
# 2. The driver's per-frame clears (0x4d6f56..0x4d6f6b).
edit(R, '''        self.set_u(p::SM_DONE, 0);
        wb(&mut self.pl, p::B1913, 0);
        self.done = false;''', '''        wb(&mut self.pl, p::SM_DONE, 0);
        wb(&mut self.pl, 0x1824, 0);
        wb(&mut self.pl, 0x1828, 0);
        wb(&mut self.pl, p::B1913, 0);
        self.done = false;''')
# 5. The picks' clip calls (0x4d1131..0x4d119b, 0x4d1214..0x4d1296).
edit(R, '''        let next = if Self::bucket(st) < 0 { left } else { right };
        self.set_u(p::STATE, next);
    }''', '''        let next = if Self::bucket(st) < 0 { left } else { right };
        let alt = self.u(0x190c) as u16;
        let clips = match next {
            0x29 => Some((0x10a + alt, 0x66 + alt, false)),
            0x2a => Some((0x10b - alt, 0x67 - alt, false)),
            0x2b => Some((0xd - alt, 0, true)),
            0x2c => Some((0xc + alt, 0, true)),
            _ => None,
        };
        if let Some((c, c2, looped)) = clips {
            self.set_clip(c, 0.175, looped);
            self.set_clip2(c2);
        }
        self.set_u(p::STATE, next);
    }''')

T = 'engine/takeoff.rs'
edit(T, '''    fn set_clip2(&mut self, id: u16) {''', '''    pub(super) fn set_clip2(&mut self, id: u16) {''')
# 6. The duck's settle is limits' settle (FUN_004d5bc0(1, h, 1)).
edit(T, '''        let rows = self.duck_settle(self.rows());''', '''        let rows = self.settle(true, self.rows());''')
# 1. The 0xe settle (FUN_004d5bc0(1, h, 1|4)) without the oracle.
edit(T, '''        if let Some(o) = self.world.oracle {
            note("oracle:jump_settle");
            let ob = &o.raw_body;
            let o_rows = [
                rv(ob, b::ORIENTATION), // ORACLE-FED: jump_settle
                rv(ob, b::ORIENTATION + 16),
                rv(ob, b::ORIENTATION + 32),
            ];
            self.set_rows(o_rows);
        } else {
            let rows = self.settle(true, self.rows());
            self.set_rows(rows);
        }''', '''        let rows = self.settle(true, self.rows());
        self.set_rows(rows);''')
edit(T, '''pub const ORACLE_READS: &[&str] = &["jump_settle"];''', '''pub const ORACLE_READS: &[&str] = &[];''')
print("ok")

# 4. The session clock: the +5 s, the +10 s and the freeze (CARRIED.md 4).
edit(T, '''    static WAVE_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}''', '''    static WAVE_CALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static PENALTY: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Seconds the last step added to the session clock `0x71c07c` (single
/// player): 5 on the duck dive's entry (`0x4ce63c`), 10 on a crash
/// (`0x4b06f5`). Reset by the call.
pub fn take_penalty() -> f32 {
    PENALTY.with(|c| c.replace(0.0))
}

pub(super) fn add_penalty(s: f32) {
    PENALTY.with(|c| c.set(c.get() + s));
}''')
edit(T, '''            // TODO(EXTRA.md section 5): the +5 s penalty on the session
            // clock (single player), and the clock freeze while in state 7.''', '''            // 0x4ce63c: the session clock's five-second penalty.
            add_penalty(5.0);''')
edit(L, '''        self.pelvis_setup(code, &row);
        if row.flags1 & 0x20 != 0 {''', '''        self.pelvis_setup(code, &row);
        // 0x4b06f5 (single player, after the 0x20 test, which skips only
        // the launch): the session clock's ten-second penalty.
        super::takeoff::add_penalty(10.0);
        if row.flags1 & 0x20 != 0 {''')
TL = 'engine/timeline.rs'
edit(TL, '''    /// The restart's gate (`FUN_005be040`, `0x5be040..0x5be060`): infinite''', '''    /// `FUN_00577840(dt, advance)` from `FUN_00517340` (`0x5174a7..0x5174be`):
    /// the session clock `0x71c07c` advances by `dt` unless the rider is in
    /// mode 3 or state 7 (read before the frame's rider update); the step is
    /// 1/60 when `0x71c088 & 1`. `remaining` is `[0x71c080] - [0x71c07c]`.
    pub fn session_clock(&mut self, dt: f32, frozen: bool) {
        if !frozen {
            self.remaining -= dt;
        }
    }

    /// The restart's gate (`FUN_005be040`, `0x5be040..0x5be060`): infinite''')
S = 'engine/session.rs'
edit(S, '''        let prev_wave = self.wave.clone();
        self.timeline.tick(DT, Some(self.rider.body_pos[0]));''', '''        let prev_wave = self.wave.clone();
        // 0x5174be, before the wave tick: the session clock, frozen in mode
        // 3 and state 7 (CARRIED.md 4).
        let mode = u32::from_le_bytes(self.rider.raw_player[0x34..0x38].try_into().unwrap());
        self.timeline
            .session_clock(DT, mode == 3 || self.rider.state == 7);
        self.timeline.tick(DT, Some(self.rider.body_pos[0]));''')
edit(S, '''            (next, timers) = self.step(&now, &inputs, &prev_wave);
            let _ = takeoff::take_wave_call();
        }''', '''            let _ = takeoff::take_penalty();
            (next, timers) = self.step(&now, &inputs, &prev_wave);
            let _ = takeoff::take_wave_call();
        }
        self.timeline.remaining -= takeoff::take_penalty();''')
edit(S, '''        let _ = takeoff::take_wave_call();
        let (mut next, mut timers) = self.step(&now, &inputs, &prev_wave);''', '''        let _ = takeoff::take_wave_call();
        let _ = takeoff::take_penalty();
        let (mut next, mut timers) = self.step(&now, &inputs, &prev_wave);''')
print("ok 4")
