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
//! **Unresolved, and the cause is now identified.** Applying the clip's
//! rotations tears the model apart. The reason is the bind pose, not the
//! rotations: rotating a rigid skeleton cannot stretch it, so a 30x to 112x
//! edge stretch means the *pivots* are wrong.
//!
//! This corrects something stated in an earlier commit. I claimed the space the
//! bone matrices live in "does not block animation" because the rig stays
//! self-consistent at rest. That was wrong, and here is why: deriving the rest
//! pose from the bind matrices and recomposing it reproduces them *by
//! construction*, for any reading of the matrices, so the bind pose rendering
//! correctly proves only the algebra. Eight different conventions reproduce it
//! exactly. The errors cancel at rest and are exposed the moment anything
//! rotates.
//!
//! What the bind pose actually looks like when recovered as
//! `inverse(bone[i]).translation`: right in places — all 17 left/right pairs
//! mirror exactly, the pelvis-to-head chain measures 0.63 m, median bone length
//! 0.134 m — and wrong in ten bones, which come in exact left/right pairs with
//! identical lengths: 1.063 m toes, 0.893 m fingers, 0.862 m clavicles, 0.735 m
//! hands, 0.565 m feet. Self-consistent, so not corrupt data, but not anatomy
//! either. All 40 matrices are proper rotations with no reflections.
//!
//! The decisive measurement: fitting a least-squares affine map from those
//! matrix origins onto each bone's skin-weighted vertex centroid — ground truth
//! the mesh supplies for free — gives a median residual of 0.53 m and a matrix
//! that is nowhere near a rotation (row lengths 0.10, 0.40, 0.26). So there is
//! no frame, rigid or affine, in which `inverse(bone).translation` is the bone
//! origin. The misreading is structural, not a convention swap, and no amount
//! of permuting axes or multiplication orders will fix it.
//!
//! Things ruled out by measurement, so that nobody repeats them: 96
//! combinations of quaternion order, conjugation, replace/pre/post composition,
//! bind-pose versus entity `po` rest, local versus model-space rotation, matrix
//! read as rows versus columns, parent-times-local versus the reverse, and both
//! skinning multiplication orders. Also rotations taken relative to each
//! stream's own first key, which is exact at t=0 by construction and breaks
//! identically after it. Treating the matrices as parent-local rather than
//! global makes the skeleton worse, not better (median bone length 0.573 m).
//!
//! The way forward is the engine, not the data: find the function that fills
//! the per-instance bone array the draw path reads at `instance + 0x104` and
//! see what it actually composes. A secondary lead is the `animation.txt`
//! dumper printing `start_quaternion` / `start_position` / `start_scale`
//! alongside the current values, which suggests a clip is evaluated relative to
//! a pose captured when it starts.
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

    // `mesh.bone[i]` is the **bind** matrix: bone space to model space. Its own
    // translation is the joint's origin in the vertex space, which is how it
    // was identified -- all 40 origins land inside the cloud of vertices that
    // bone moves, worst case 0.045 m, and the bone lengths come out anatomical
    // (median 0.096 m). Read as its inverse, only 2 of 40 land inside and the
    // toes come out 1.06 m long.
    //
    // Reading the file's row-major floats as columns performs the D3D-to-glam
    // transpose, so this is the column-vector form of the same transform.
    let bind_world: Vec<Mat4> = (0..count)
        .map(|i| {
            file.bone(mesh, i)
                .map(|m| Mat4::from_cols_array(&m))
                .unwrap_or(Mat4::IDENTITY)
        })
        .collect();
    // What the shader wants is the other direction, model to bone.
    let inverse: Vec<Mat4> = bind_world.iter().map(|m| m.inverse()).collect();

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
///
/// Conjugated, for the same reason the matrices are transposed: the file is
/// written for D3D's row-vector convention, and a rotation expressed for row
/// vectors is the conjugate of the one for column vectors. Measured rather than
/// assumed -- conjugating cuts the 99th-percentile edge stretch from 2.41 to
/// 1.91, and every other sign and ordering choice is worse.
fn quat(q: [f32; 4]) -> Quat {
    Quat::from_xyzw(-q[1], -q[2], -q[3], q[0])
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
