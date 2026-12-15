//! Keep the GPU buffers of the meshes rewritten every frame (the wave, the
//! CPU-lit rider and board, the shadow quad, the spray) alive between frames.
//!
//! Bevy's mesh allocator frees a modified mesh before placing it again, and a
//! slab that the free leaves empty is destroyed and made anew: a mesh whose
//! vertex layout no other mesh shares (the wave's, the skinned rider's) got a
//! new GPU buffer every frame, the costliest system of a frame in the profile
//! (`captures/drift/perf-after.md`). One unchanging copy of such a mesh (its
//! "anchor") sits in the same slab, so the slab is never empty. Nothing draws
//! the anchors; what is drawn is unchanged.
//!
//! The anchors live for the whole session: one per vertex layout (the first
//! mesh seen modified with it), never freed, kept across beach switches. A
//! CPU and a GPU copy each; a handful of layouts, so bounded.

use std::collections::HashSet;

use bevy::mesh::{Indices, MeshVertexAttributeId, VertexFormat};
use bevy::prelude::*;

pub(crate) struct MeshAnchorPlugin;

impl Plugin for MeshAnchorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Anchors>().add_systems(Last, anchor_modified);
    }
}

/// A vertex layout: the attributes with their formats, and the index type.
type Layout = (Vec<(MeshVertexAttributeId, VertexFormat)>, Option<bool>);

/// The anchors, one per layout of a mesh seen modified.
#[derive(Resource, Default)]
struct Anchors {
    seen: HashSet<Layout>,
    handles: Vec<Handle<Mesh>>,
}

fn layout(mesh: &Mesh) -> Option<Layout> {
    let mut attrs: Vec<_> = mesh.try_attributes().ok()?.map(|(a, _)| (a.id, a.format)).collect();
    attrs.sort_by_key(|a| a.0);
    let index = mesh.indices().map(|i| matches!(i, Indices::U32(_)));
    Some((attrs, index))
}

/// Give each layout of a mesh modified this frame its anchor: a copy of the
/// mesh, held and never touched again.
fn anchor_modified(
    mut events: MessageReader<AssetEvent<Mesh>>,
    mut anchors: ResMut<Anchors>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for event in events.read() {
        let AssetEvent::Modified { id } = event else { continue };
        let Some(mesh) = meshes.get(*id) else { continue };
        // A mesh whose data went to the render world has no layout here.
        let Some(key) = layout(mesh) else { continue };
        if mesh.count_vertices() == 0 || anchors.seen.contains(&key) {
            continue;
        }
        let copy = mesh.clone();
        anchors.seen.insert(key);
        let handle = meshes.add(copy);
        anchors.handles.push(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::PrimitiveTopology;

    fn tri(color: bool) -> Mesh {
        let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; 3])
            .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
        if color {
            m.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; 3]);
        }
        m
    }

    #[test]
    fn one_anchor_per_layout_of_a_modified_mesh() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .add_plugins(MeshAnchorPlugin);
        let (a, b, c) = {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            (meshes.add(tri(false)), meshes.add(tri(false)), meshes.add(tri(true)))
        };
        app.update();
        // Added, not modified: no anchor.
        assert_eq!(app.world().resource::<Anchors>().handles.len(), 0);
        for _ in 0..3 {
            let mut meshes = app.world_mut().resource_mut::<Assets<Mesh>>();
            for h in [&a, &b, &c] {
                // A mutable borrow marks the mesh modified.
                let mut m = meshes.get_mut(h).unwrap();
                let _: &mut Mesh = &mut m;
            }
            drop(meshes);
            app.update();
        }
        // Two layouts (with and without colour), one anchor each, kept.
        let anchors = app.world().resource::<Anchors>();
        assert_eq!(anchors.handles.len(), 2);
        let meshes = app.world().resource::<Assets<Mesh>>();
        assert!(anchors.handles.iter().all(|h| meshes.get(h).is_some()));
    }
}
