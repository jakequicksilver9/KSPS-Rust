//! Diagnostic (`KSPS_CLIPCHECK=1`): logs the frames where a board vertex lies
//! under the drawn water, by how much, with the rider's state, mode and the
//! board's roll.

use bevy::mesh::{Indices, VertexAttributeValues as V};
use bevy::prelude::*;

use crate::game_types;

pub struct ClipCheckPlugin;

impl Plugin for ClipCheckPlugin {
    fn build(&self, app: &mut App) {
        if crate::dev_env::var_os("KSPS_CLIPCHECK").is_some() {
            app.add_systems(PostUpdate, check.after(bevy::transform::TransformSystems::Propagate));
        }
    }
}

fn check(
    engine: Option<NonSend<crate::engine_mode::Engine>>,
    board: Query<(&GlobalTransform, &Children), With<game_types::Board>>,
    parts: Query<(&Mesh3d, &GlobalTransform, &Transform)>,
    meshes: Res<Assets<Mesh>>,
    mut frame: Local<u32>,
) {
    let Some(e) = engine else { return };
    *frame += 1;
    let s = &e.session;
    let mesh = crate::engine_mode::wave_mesh(s.setup(), s.wave());
    let Some(V::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
    let idx: Vec<usize> = match mesh.indices() {
        Some(Indices::U32(i)) => i.iter().map(|&x| x as usize).collect(),
        Some(Indices::U16(i)) => i.iter().map(|&x| x as usize).collect(),
        None => return,
    };
    let Some(V::Float32x3(nrm)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else { return };
    // How far `p` lies behind the drawn surface (positive: under it), by the
    // nearest triangle in 3-D and its outward normal.
    let depth_of = |p: Vec3| -> Option<(f32, f32, Vec3)> {
        let mut best: Option<(f32, f32, f32, Vec3)> = None;
        for t in idx.chunks_exact(3) {
            let (a, b, c) = (Vec3::from(pos[t[0]]), Vec3::from(pos[t[1]]), Vec3::from(pos[t[2]]));
            let q = closest(p, a, b, c);
            let d2 = q.distance_squared(p);
            if best.is_none_or(|m| d2 < m.0) {
                let mut n = (b - a).cross(c - a).normalize_or_zero();
                let avg = Vec3::from(nrm[t[0]]) + Vec3::from(nrm[t[1]]) + Vec3::from(nrm[t[2]]);
                if n.dot(avg) < 0.0 {
                    n = -n;
                }
                best = Some((d2, (q - p).dot(n), q.y, n));
            }
        }
        best.map(|m| (m.1, m.2, m.3))
    };
    let Some((bt, children)) = board.iter().next() else { return };
    let mut worst: Option<(f32, Vec3, f32, Vec3, Vec3)> = None;
    for ch in children.iter() {
        let Ok((m3, gt, _)) = parts.get(ch) else { continue };
        let Some(m) = meshes.get(&m3.0) else { continue };
        let Some(V::Float32x3(ps)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
        if ps.len() < 55 {
            continue; // the fins
        }
        let model = gt.to_matrix();
        for p in ps {
            let w = model.transform_point3(Vec3::from(*p));
            if let Some((depth, h, sn)) = depth_of(w) {
                if worst.is_none_or(|b| depth > b.0) {
                    worst = Some((depth, w, h, sn, Vec3::from(*p)));
                }
            }
        }
    }
    let r = s.rider();
    let mode = r.raw_player.get(0x34..0x38).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (_, rot, pos_b) = bt.to_scale_rotation_translation();
    let up = rot * Vec3::Y;
    let roll = up.x.hypot(up.z).atan2(up.y).to_degrees();
    let qh = crate::engine_mode::water_height(&e, pos_b);
    if let Some((od, oh, _)) = depth_of(pos_b) {
        eprintln!("ORIGIN f={} state={:#04x} mode={} origin_y={:.3} drawn_surface_near={:.3} query={:.3} signed={:+.3}", *frame, r.state, mode, pos_b.y, oh, qh, od);
    }
    if let Some((depth, w, h, sn, local)) = worst {
        let bn = (rot * Vec3::Y).angle_between(sn).to_degrees();
        eprintln!(
            "CLIP f={} state={:#04x} mode={} air={} depth={:+.3} at=({:.2},{:.2},{:.2}) surf={:.3} qh={:.3} tilt={:.1}deg vs_normal={:.1}deg local=({:.2},{:.2},{:.2})",
            *frame, r.state, mode, r.airborne, depth, w.x, w.y, w.z, h, qh, roll, bn, local.x, local.y, local.z
        );
    }
}

/// One-off: the board pieces' local boxes.
pub fn describe(board: &Query<(&GlobalTransform, &Children), With<game_types::Board>>, parts: &Query<(&Mesh3d, &GlobalTransform, &Transform)>, meshes: &Assets<Mesh>) {
    for (_, children) in board.iter() {
        for ch in children.iter() {
            let Ok((m3, _, tr)) = parts.get(ch) else { continue };
            let Some(m) = meshes.get(&m3.0) else { continue };
            let Some(V::Float32x3(ps)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
            let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for p in ps {
                lo = lo.min(Vec3::from(*p));
                hi = hi.max(Vec3::from(*p));
            }
            eprintln!("BOARDPART verts={} lo={lo:?} hi={hi:?} local_tr={:?} scale={:?}", ps.len(), tr.translation, tr.scale);
        }
    }
}

/// The closest point of triangle `abc` to `p` (Ericson, Real-Time Collision Detection).
fn closest(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}
