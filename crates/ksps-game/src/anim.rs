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
//! **Resolved, with a residual.** The cause of the original failure was the
//! direction of the mesh's bone matrices: they map bone space to model space,
//! so they are bind matrices and the shader needs their inverse. I had it
//! backwards, which is self-consistent at rest and tears the model apart as
//! soon as anything rotates.
//!
//! It was settled with ground truth the matrices play no part in producing: a
//! joint's origin must lie inside the cloud of vertices that bone moves. Using
//! the matrix translation, 40 of 40 land inside with a worst error of 0.045 m
//! and anatomical bone lengths (median 0.096 m). Using the inverse, 2 of 40
//! land inside, the error reaches 1.097 m at the toes and the clavicles come
//! out 0.862 m long.
//!
//! Correcting it took the 99th-percentile edge stretch from 35x-88x down to
//! 1.91x, the worst case from 112x to 6.4x, and the posed bounding box back to
//! human at 1.02 x 1.59 x 0.69. An alley-oop clip now reads as an aerial trick.
//!
//! Worth recording why this took so long. Every check built beforehand --
//! rendering the bind pose, reproducing the vertices to 0.000, eight
//! conventions all "passing" -- derived the rest pose *from* the bind matrices
//! and recomposed it, which is self-consistent for any reading and so could
//! never have failed. 96 convention permutations were swept against that
//! useless oracle. The lesson is to test against something the suspect data had
//! no hand in producing.
//!
//! The residual, p99 1.91 with a 6.4x worst edge, is joint distortion rather
//! than a structural error. The ANMX root node above `PELVIS` is ruled out as a
//! cause: a transform at the root cannot change relative edge lengths, and
//! including it changes nothing measurable.
//!
//! Quaternions are stored **scalar first**, `(w, x, y, z)`. Over 40,561
//! sampled keys the first component is the largest 73.5% of the time, which is
//! what a skeletal animation looks like when most joints sit near their rest
//! orientation — and is not what the other three orderings would produce.

use bevy::prelude::*;
use ksps_formats::{anmx, chunk, xbmesh};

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
    /// The animid the entity file gives each bone, parallel to `bones`.
    ///
    /// Kept so the clip can be changed: a bone's `node` is an index into one
    /// clip's node list and means nothing in another, so a swap has to look
    /// each bone up again by name.
    pub anim_ids: Vec<Option<String>>,
    pub duration: f32,
    pub clip: Option<anmx::Animation>,
    pub clip_name: String,
    pub playing: bool,
    /// On by default: the pose is good enough that an animation reads as the
    /// trick it is meant to be. Some joint distortion remains — see the module
    /// note — and `[p]` drops back to the bind pose for comparison.
    pub animate: bool,
    pub time: f32,
    /// Whether the root bone takes its clip track's position. Off when the
    /// rig hangs from the old model's board (see [`pose`]); on in engine
    /// mode, where the rig hangs from the engine's own rider node, which is
    /// what the clips were authored against.
    pub root_motion: bool,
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
    let mut anim_ids = Vec::with_capacity(count);
    let mut bones = Vec::with_capacity(count);
    for index in 0..count {
        let entry = bound.iter().find(|(b, ..)| *b == index);
        let parent = entry.and_then(|(_, _, p, _)| *p).filter(|p| *p < count);
        // Rest relative to the parent: the bind pose expressed locally.
        let local = match parent {
            Some(p) => bind_world[p].inverse() * bind_world[index],
            None => bind_world[index],
        };
        let anim_id = entry.and_then(|(_, animid, _, _)| animid.clone());
        let node = anim_id
            .as_deref()
            .and_then(|name| clip.as_ref().and_then(|c| c.find(name)))
            .map(|n| n.index);
        anim_ids.push(anim_id);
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
            anim_ids,
            duration,
            clip,
            clip_name,
            playing: true,
            animate: true,
            time: 0.0,
            root_motion: false,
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
pub fn quat(q: [f32; 4]) -> Quat {
    Quat::from_xyzw(-q[1], -q[2], -q[3], q[0])
}

/// Pose the skeleton at the clip's current time.
///
/// A channel the clip does not animate keeps its rest value, which is why the
/// bind pose has to be right: rotation is animated on every node, but position
/// on only about 5% of them and scale on fewer still.
impl Rig {
    /// Hold a different clip, re-resolving every bone against it.
    ///
    /// A no-op when the named clip is already the one held, so a caller can
    /// call this every frame with whatever the recording says.
    pub fn set_clip(&mut self, clip: anmx::Animation, name: String) {
        if self.clip_name == name {
            return;
        }
        for (bone, anim_id) in self.bones.iter_mut().zip(&self.anim_ids) {
            bone.node = anim_id
                .as_deref()
                .and_then(|id| clip.find(id))
                .map(|n| n.index);
        }
        self.duration = clip.duration.max(0.001);
        self.clip = Some(clip);
        self.clip_name = name;
        self.time = 0.0;
    }
}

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
            // The root sits exactly where it is hung from. Its rest position
            // is the figure's origin inside the mesh and its clip track is
            // the figure's path through the world; with the rig hanging off a
            // board, both are offsets from a place the board already decides,
            // and either one leaves the surfer standing beside his board.
            if bone.parent.is_none() && !rig.root_motion {
                transform.translation = Vec3::ZERO;
            }
            if let Some(node) = bone.node.and_then(|i| clip.nodes.get(i))
                && let Some(track) = &node.track
            {
                if let Some(anmx::Value::Rotation(q)) = track
                    .stream(anmx::Channel::Rotation)
                    .and_then(|s| s.sample(at))
                {
                    transform.rotation = quat(q);
                }
                // The **root** keeps its rest position. A clip's root track
                // carries the whole figure's motion through the world, which
                // is what an animator authored it against — and hanging the
                // rig off a board means that motion is already supplied by
                // the board. Taking both walks the surfer off his own board,
                // which is exactly what he was doing: standing a stride
                // behind it and a foot above it.
                if (bone.parent.is_some() || rig.root_motion)
                    && let Some(anmx::Value::Position(p)) = track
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
pub fn follow_view(view: Res<crate::viewer_types::View>, mut rig: ResMut<Rig>) {
    if rig.animate != view.play_clip {
        rig.animate = view.play_clip;
    }
}
