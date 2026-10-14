//! Driving the skeleton from an `.ANMX` clip.
//!
//! Three files meet here, and the entity is what joins them:
//!
//! * `.XBMESH` gives the skin and the inverse bind matrices.
//! * `.ANMX` gives the animation — a local rotation per node per key, plus
//!   position and scale where they are animated at all.
//! * `.ENT` declares which animation node drives which mesh bone, as an
//!   `animid` / `bone` pair per node, and the node nesting gives the
//!   hierarchy. Nothing has to be inferred.
//!
//! Rest transforms come from the bind pose rather than from the entity's `po`
//! values. The bone matrices and the `po` chain are in different spaces — see
//! the commit history — but the bind pose derived from the bone matrices is
//! self-consistent with the inverse bind matrices the shader uses, which is
//! what matters: at the bind pose every skinning matrix is the identity by
//! construction, and the animation perturbs it from there.
//!
//! **Unresolved:** applying the clip's rotations breaks the pose. The bind
//! pose itself is exact — skinning it reproduces the mesh's own vertices to
//! 0.000 — so the inverse bind matrices, the hierarchy, the palette remap and
//! the weight blending are all right. But with the clip applied, the
//! extremities fly apart, and the severity tracks depth in the chain: fingers
//! worst, then hands and forearms, then feet. Thirty-two combinations of
//! quaternion order, conjugation, replace/pre/post composition, bind-pose
//! versus entity `po` rest, and local versus model-space rotation all fail the
//! same way, with 99th-percentile edge stretch of 35x to 88x while the median
//! stays exactly 1.000.
//!
//! The lead worth chasing is in the engine's own `animation.txt` dumper, which
//! prints `start_quaternion`, `start_position` and `start_scale` beside the
//! current values. That suggests a clip is evaluated **relative to a start
//! pose** captured when it begins, rather than giving absolute joint
//! orientations — which would make applying the keys directly meaningless, and
//! would explain why no amount of convention-shuffling helps. Reading the
//! engine's evaluator is the way to settle it, not more guessing.
//!
//! Quaternions are stored **scalar first**, `(w, x, y, z)`. Over 40,561
//! sampled keys the first component is the largest 73.5% of the time, which is
//! what a skeletal animation looks like when most joints sit near their rest
//! orientation — and is not what the other three orderings would produce.

use bevy::prelude::*;
use ksp_formats::{anmx, chunk, xbmesh};

/// One bone of the rig, and everything needed to pose it.
//
// `index` and `name` are carried for diagnostics: when a pose goes wrong it
// matters a great deal which named joint is responsible.
#[allow(dead_code)]
pub struct Bone {
    /// Index into the mesh's bone array, and into the shader's joint list.
    pub index: usize,
    /// The bone this one hangs from, or `None` for the root.
    pub parent: Option<usize>,
    /// The `.ANMX` node that drives it, resolved to a node index.
    pub node: Option<usize>,
    /// Rest pose relative to the parent, from the bind pose.
    pub rest: Transform,
    pub name: String,
}

/// The rig, in mesh bone order.
#[derive(Resource)]
pub struct Rig {
    pub bones: Vec<Bone>,
    /// The joint entities, parallel to `bones`.
    pub joints: Vec<Entity>,
    pub duration: f32,
    pub clip: Option<anmx::Animation>,
    pub clip_name: String,
    pub playing: bool,
    /// Off by default. The clip's rotations do not yet compose correctly with
    /// the bind pose — see the module note — so the viewer shows the bind pose
    /// unless asked, rather than presenting a known-wrong pose as finished.
    pub animate: bool,
    pub time: f32,
}

/// Read an entity file's bone bindings: `(bone index, animid, parent bone)`.
///
/// Walks the `node` nesting, carrying the nearest ancestor that owns a bone so
/// nodes without one — the root that holds the mesh, for instance — do not
/// break the chain.
pub fn bindings(entity: &chunk::Entity) -> Vec<(usize, Option<String>, Option<usize>, String)> {
    fn walk(
        chunk: &chunk::Chunk,
        parent: Option<usize>,
        out: &mut Vec<(usize, Option<String>, Option<usize>, String)>,
    ) {
        for sub in chunk.chunks(None) {
            if sub.keyword != "node" {
                walk(sub, parent, out);
                continue;
            }
            // `bone` is a chunk whose body is a bare index, nested inside the
            // node's visual representation.
            let mut bone = None;
            for vis in sub.chunks(None) {
                for b in vis.chunks(Some("bone")) {
                    if let Some(values) = b.field("") {
                        bone = values.first().and_then(|v| v.parse::<usize>().ok());
                    }
                }
            }
            let animid = sub
                .field("animid")
                .and_then(|v| v.first().cloned())
                .filter(|s| !s.is_empty());
            let name = sub.name.clone().unwrap_or_default();
            match bone {
                Some(index) => {
                    out.push((index, animid, parent, name));
                    walk(sub, Some(index), out);
                }
                None => walk(sub, parent, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(&entity.root, None, &mut out);
    out
}

/// Build the rig: bind-pose rest transforms, parented joint entities, and the
/// animation node for each bone.
pub fn build(
    file: &xbmesh::MeshFile,
    mesh: &xbmesh::Mesh,
    entity: Option<&chunk::Entity>,
    clip: Option<anmx::Animation>,
    clip_name: String,
    commands: &mut Commands,
) -> Option<(Rig, Vec<Mat4>)> {
    if !mesh.skinned() {
        return None;
    }
    let count = mesh.bone_count;

    // The inverse bind matrices, exactly as the shader wants them. Reading the
    // file's row-major floats as columns performs the D3D-to-glam transpose.
    let inverse: Vec<Mat4> = (0..count)
        .map(|i| {
            file.bone(mesh, i)
                .map(|m| Mat4::from_cols_array(&m))
                .unwrap_or(Mat4::IDENTITY)
        })
        .collect();
    let bind_world: Vec<Mat4> = inverse.iter().map(|m| m.inverse()).collect();

    let bound = entity.map(bindings).unwrap_or_default();
    let mut bones = Vec::with_capacity(count);
    for index in 0..count {
        let entry = bound.iter().find(|(b, ..)| *b == index);
        let parent = entry.and_then(|(_, _, p, _)| *p).filter(|p| *p < count);
        // Rest relative to the parent: the bind pose expressed locally.
        let local = match parent {
            Some(p) => bind_world[p].inverse() * bind_world[index],
            None => bind_world[index],
        };
        let node = entry
            .and_then(|(_, animid, _, _)| animid.as_deref())
            .and_then(|name| clip.as_ref().and_then(|c| c.find(name)))
            .map(|n| n.index);
        bones.push(Bone {
            index,
            parent,
            node,
            rest: Transform::from_matrix(local),
            name: entry
                .map(|(_, _, _, n)| n.clone())
                .unwrap_or_else(|| format!("bone {index}")),
        });
    }

    // Spawn joints first, then parent them, since a parent's entity id has to
    // exist before a child can reference it.
    let joints: Vec<Entity> = bones
        .iter()
        .map(|b| commands.spawn((b.rest, Visibility::default())).id())
        .collect();
    for (bone, &joint) in bones.iter().zip(&joints) {
        if let Some(parent) = bone.parent {
            commands.entity(joint).insert(ChildOf(joints[parent]));
        }
    }

    let duration = clip.as_ref().map_or(0.0, |c| c.duration).max(0.001);
    Some((
        Rig {
            bones,
            joints,
            duration,
            clip,
            clip_name,
            playing: true,
            animate: false,
            time: 0.0,
        },
        inverse,
    ))
}

/// glam's quaternion from the file's scalar-first storage.
fn quat(q: [f32; 4]) -> Quat {
    Quat::from_xyzw(q[1], q[2], q[3], q[0])
}

/// Pose the skeleton at the clip's current time.
///
/// A channel the clip does not animate keeps its rest value, which is why the
/// bind pose has to be right: rotation is animated on every node, but position
/// on only about 5% of them and scale on fewer still.
pub fn pose(mut rig: ResMut<Rig>, time: Res<Time>, mut joints: Query<&mut Transform>) {
    if rig.clip.is_none() || !rig.animate {
        // Hold the bind pose: every skinning matrix is then the identity and
        // the mesh renders exactly as the unskinned version does.
        if rig.time != 0.0 {
            rig.time = 0.0;
            let flat: Vec<(Entity, Transform)> = rig
                .bones
                .iter()
                .zip(&rig.joints)
                .map(|(b, &j)| (j, b.rest))
                .collect();
            for (joint, transform) in flat {
                if let Ok(mut existing) = joints.get_mut(joint) {
                    *existing = transform;
                }
            }
        }
        return;
    }
    if rig.playing {
        rig.time = (rig.time + time.delta_secs()) % rig.duration;
    }
    let at = rig.time;
    let Some(clip) = &rig.clip else { return };
    let sampled: Vec<(Entity, Transform)> = rig
        .bones
        .iter()
        .zip(&rig.joints)
        .map(|(bone, &joint)| {
            let mut transform = bone.rest;
            if let Some(node) = bone.node.and_then(|i| clip.nodes.get(i))
                && let Some(track) = &node.track
            {
                if let Some(anmx::Value::Rotation(q)) = track
                    .stream(anmx::Channel::Rotation)
                    .and_then(|s| s.sample(at))
                {
                    transform.rotation = quat(q);
                }
                if let Some(anmx::Value::Position(p)) = track
                    .stream(anmx::Channel::Position)
                    .and_then(|s| s.sample(at))
                {
                    transform.translation = Vec3::from(p);
                }
                if let Some(anmx::Value::Scale(s)) = track
                    .stream(anmx::Channel::Scale)
                    .and_then(|s| s.sample(at))
                {
                    transform.scale = Vec3::splat(s);
                }
            }
            (joint, transform)
        })
        .collect();
    for (joint, transform) in sampled {
        if let Ok(mut existing) = joints.get_mut(joint) {
            *existing = transform;
        }
    }
}

/// Mirror the viewer's play toggle onto the rig.
pub fn follow_view(view: Res<crate::View>, mut rig: ResMut<Rig>) {
    if rig.animate != view.play_clip {
        rig.animate = view.play_clip;
    }
}
