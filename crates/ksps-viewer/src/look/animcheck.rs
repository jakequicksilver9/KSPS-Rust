//! Diagnostic (`KSPS_ANIMCHECK=1`): where the rider's hands and feet are in
//! the board's frame, each frame, with the state, mode and clip. Two board
//! frames are logged: the drawn one (the board node) and the one the viewer
//! drew before 984a022 (the body origin and orientation), so a mismatch can
//! be told from a regression.

use bevy::mesh::VertexAttributeValues as V;
use bevy::prelude::*;

use crate::{anim, game_types};

pub struct AnimCheckPlugin;

impl Plugin for AnimCheckPlugin {
    fn build(&self, app: &mut App) {
        if crate::dev_env::var_os("KSPS_ANIMCHECK").is_some() {
            app.add_systems(PostUpdate, check.after(bevy::transform::TransformSystems::Propagate));
        }
    }
}

fn check(
    engine: Option<NonSend<crate::engine_mode::Engine>>,
    rig: Option<Res<anim::Rig>>,
    joints: Query<&GlobalTransform>,
    board: Query<(&GlobalTransform, &Children), With<game_types::Board>>,
    parts: Query<&Mesh3d>,
    meshes: Res<Assets<Mesh>>,
    mut frame: Local<u32>,
    mut last_clip: Local<String>,
) {
    let (Some(e), Some(rig)) = (engine, rig) else { return };
    *frame += 1;
    let Some((bt, children)) = board.iter().next() else { return };
    let r = e.session.rider();
    let mode = r.raw_player.get(0x34..0x38).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // The hull: every vertex of the big pieces, in board-local units.
    let mut hull: Vec<Vec3> = Vec::new();
    for ch in children.iter() {
        let Ok(m3) = parts.get(ch) else { continue };
        let Some(m) = meshes.get(&m3.0) else { continue };
        let Some(V::Float32x3(ps)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { continue };
        if ps.len() >= 55 {
            hull.extend(ps.iter().map(|p| Vec3::from(*p)));
        }
    }
    if hull.is_empty() {
        return;
    }
    if *frame == 2 {
        let names: Vec<&str> = rig.bones.iter().map(|b| b.name.as_str()).collect();
        eprintln!("BONES {names:?}");
    }
    let inv_node = bt.to_matrix().inverse();
    // The old frame: the body origin and the same orientation family, i.e.
    // the node's frame less the node offset and the lean.
    {
        static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let st = r.state as u32;
        if LAST.swap(st, std::sync::atomic::Ordering::Relaxed) != st {
            let zone = r.raw_player.get(0xdb4..0xdb8).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            eprintln!(
                "STATE f={} state={:#04x} mode={} zone={:#x} body=({:.1},{:.1},{:.1}) vel=({:.1},{:.1},{:.1})",
                *frame, r.state, mode, zone, r.body_pos[0], r.body_pos[1], r.body_pos[2], r.velocity[0], r.velocity[1], r.velocity[2]
            );
        }
    }
    let c2 = r.raw_player.get(0x216..0x218).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    if *frame % 20 == 1 {
        eprintln!("CLIP2 f={} state={:#04x} clip={} clip2={:#x} name={:?}", *frame, r.state, rig.clip_name, c2, e.clip_name(c2));
    }
    let rows = crate::engine_mode::body_rows_pub(&r.raw_body);
    let old_t = Transform {
        translation: Vec3::from(r.body_pos),
        rotation: crate::engine_mode::board_rotation_pub(rows),
        scale: Vec3::splat(game_types::BOARD_SCALE),
    };
    let inv_old = old_t.to_matrix().inverse();
    // The rider node against the board node, in the board node's rows.
    let nr = crate::engine_mode::board_node_rows(&r);
    let d = Vec3::from(r.pos) - crate::engine_mode::board_node(&r);
    let comp = |row: [f32; 3]| d.dot(Vec3::from(row));
    eprintln!(
        "RN f={} state={:#04x} mode={} clip={} rn_in_node_rows=({:+.3},{:+.3},{:+.3}) len={:.3}",
        *frame, r.state, mode, rig.clip_name, comp(nr[0]), comp(nr[1]), comp(nr[2]), d.length()
    );
    if *last_clip != rig.clip_name {
        *last_clip = rig.clip_name.clone();
        if let Some(c) = &rig.clip {
            let range = |name: &str| -> String {
                let Some(n) = c.nodes.iter().find(|n| n.name == name) else { return "none".into() };
                let Some(tr) = &n.track else { return "no track".into() };
                let Some(st) = tr.stream(ksps_formats::anmx::Channel::Position) else { return "no position stream".into() };
                let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
                for i in 0..64 {
                    let Some((_, ksps_formats::anmx::Value::Position(p))) = st.key(i) else { break };
                    for k in 0..3 {
                        lo[k] = lo[k].min(p[k]);
                        hi[k] = hi[k].max(p[k]);
                    }
                }
                format!("y {:.3}..{:.3} x {:.3}..{:.3} z {:.3}..{:.3}", lo[1], hi[1], lo[0], hi[0], lo[2], hi[2])
            };
            let names: Vec<String> = c
                .nodes
                .iter()
                .map(|n| {
                    let p = n.track.as_ref().and_then(|t| t.stream(ksps_formats::anmx::Channel::Position)).map_or(0, |s| s.size());
                    format!("{}:{}", n.name, p)
                })
                .collect();
            eprintln!("CLIPNODES {} {:?}", rig.clip_name, names);
            eprintln!(
                "CLIPROOT {} f={} dur={:.2} node0='{}' root[{}] PELVIS[{}] field_0c={:.4}",
                rig.clip_name, *frame, c.duration,
                c.nodes.first().map_or("", |n| n.name.as_str()),
                c.nodes.first().map_or("none".into(), |n| range(&n.name)),
                range("BIP01 PELVIS"),
                c.field_0c
            );
        }
    }
    let clip = rig.clip_name.as_str();
    for (b, &j) in rig.bones.iter().zip(&rig.joints) {
        let n = b.name.to_ascii_uppercase();
        let kind = if n.contains("HAND") {
            "hand"
        } else if n.contains("FOOT") || n.contains("TOE") {
            "foot"
        } else {
            continue;
        };
        let Ok(g) = joints.get(j) else { continue };
        let w = g.translation();
        for (tag, inv) in [("node", inv_node), ("old", inv_old)] {
            let l = inv.transform_point3(w);
            // Deck and bottom under the bone, by the vertices within 0.06 in
            // x and z; and the nearest vertex.
            let (mut top, mut bot) = (f32::MIN, f32::MAX);
            let mut near = f32::MAX;
            for v in &hull {
                near = near.min(v.distance(l));
                if (v.x - l.x).abs() < 0.06 && (v.z - l.z).abs() < 0.06 {
                    top = top.max(v.y);
                    bot = bot.min(v.y);
                }
            }
            let under = if top > bot { format!("{:+.3}", top - l.y) } else { "off".into() };
            eprintln!(
                "ANIM f={} state={:#04x} mode={} air={} clip={} bone={} {} frame={} local=({:.2},{:.2},{:.2}) nearest={:.3} below_deck={}",
                *frame, r.state, mode, r.airborne, clip, b.name, kind, tag, l.x, l.y, l.z, near, under
            );
        }
    }
}
