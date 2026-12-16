//! Column 42's hide masks on the shipped rider mesh (LOOK_COLUMNS.md 4):
//! the section material ids (material `+0xcc`) of Kelly Slater's model give
//! `R+0x8c` = 0x300 for outfit 0 and 0x80000c00 for outfit 1, the values
//! read live (L3).
use ksps_formats::engine::testdata;
use ksps_formats::{st2, xbmesh};
use ksps_game::look::outfit::{hide_mask, material_id};

#[test]
fn the_shipped_rider_gives_the_live_hide_masks() {
    let Some(stash) = testdata::game()
        .map(|g| g.join("Game/Data/SURFERS/KELLYSLA.ST2"))
        .filter(|p| p.is_file())
    else {
        return testdata::skip("the game folder with SURFERS/KELLYSLA.ST2");
    };
    let bytes = std::fs::read(&stash).expect("read the stash");
    let stash = st2::Stash::parse(&bytes).expect("parse the stash");
    let entry = stash.find("KELLYSLATER.XBMESH").expect("KELLYSLATER.XBMESH in the stash");
    let payload = stash.payload(entry).expect("payload");
    let file = xbmesh::MeshFile::parse(payload).expect("parse the mesh");
    let mesh = file.meshes.first().expect("a mesh");
    let ids: Vec<u32> = mesh.sections.iter().map(|s| material_id(payload, s.material_offset)).collect();
    assert_eq!(hide_mask(&ids, 0), 0x300, "ids {ids:x?}");
    assert_eq!(hide_mask(&ids, 1), 0x8000_0c00, "ids {ids:x?}");
}
