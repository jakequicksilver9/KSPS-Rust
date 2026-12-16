//! Column 42, the rider's outfit (LOOK_COLUMNS.md 4, plan Task 33).
//!
//! After the rider model loads (`FUN_00520bf0`, `0x521e40..0x521ffb`) the
//! outfit `v` is the override `[*0x71bea8 + 0x190]`, or column 42 when that is
//! -1 (it is -1 in free surf, live L3). Then:
//!
//! * `v = 0` hides the sections whose material id (`+0xcc`) is `0x5c` or
//!   `0x5d`, and draws the rider's `.IFL` textures at frame 0;
//! * `v = 1` hides `0x63`, `0x5f`, `0x5e` and draws frame 1 (the `_W_` set);
//! * any other value hides nothing and sets no frame.
//!
//! The frame is set only when the alternate-model flag
//! (`[session + 0x29c + slot]`, a career-mode flag; 0 in free surf) is clear
//! and the surfer's table field (`0x66a5a8 + 0x28c s`) is non-zero. Otherwise
//! the entity keeps its constructor value -1 and its `.IFL` textures run on
//! the global IFL clock (15 frames a second). That fallback is a static read
//! only: live L3 did not record a surfer whose field is 0, and the port does
//! not know which surfers have it, so it takes the field as non-zero (Kelly
//! Slater's reads 1).
//!
//! The hide mask is `R+0x8c |= 1 << index`, `index` the first section whose
//! material id matches (`FUN_005fd8a0`), with the original's two quirks: index
//! 0 is taken as not found (no bit), and not found (-1) shifts by 31, setting
//! bit 31. The draw skips section `i` when bit `i` is set.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::viewer_types::{AssetIndex, BeachRow};

/// The column that holds the outfit.
pub const COLUMN: usize = 42;
/// The global IFL rate, frames a second (`0x69c5f0`; `wave::FOAM_FPS`).
pub const IFL_RATE: f32 = crate::wave::FOAM_FPS;

/// The outfit: the override unless it is -1, else column 42.
pub fn outfit(override_v: i32, col42: i32) -> i32 {
    if override_v == -1 { col42 } else { override_v }
}

/// The material ids an outfit hides.
pub fn hide_ids(v: i32) -> &'static [u32] {
    match v {
        0 => &[0x5c, 0x5d],
        1 => &[0x63, 0x5f, 0x5e],
        _ => &[],
    }
}

/// `R+0x8c` for a mesh whose sections carry `ids` (in order).
pub fn hide_mask(ids: &[u32], v: i32) -> u32 {
    let mut mask = 0u32;
    for &want in hide_ids(v) {
        let index = ids.iter().position(|&id| id == want).map_or(-1, |i| i as i32);
        if index != 0 {
            mask |= 1u32 << (index as u32 & 31);
        }
    }
    mask
}

/// `R+0x90`, the IFL frame: `v` for an outfit of 0 or 1 when the
/// alternate-model flag is clear and the surfer field is non-zero; else
/// `None` (-1: the global IFL clock).
pub fn ifl_frame(v: i32, alternate_model: bool, surfer_field: u32) -> Option<usize> {
    (matches!(v, 0 | 1) && !alternate_model && surfer_field != 0).then_some(v as usize)
}

/// The frame drawn: the set frame mod the list's length, or the global clock
/// `round(15 t)` when none is set.
pub fn frame_index(frame: Option<usize>, clock: f32, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    match frame {
        Some(f) => f % count,
        None => (clock * IFL_RATE).round() as usize % count,
    }
}

/// One section of the rider mesh, tagged by `rider::spawn_rider`.
#[derive(Component, Clone, Debug)]
pub struct RiderSection {
    /// The section's index in the mesh (its bit in the hide mask).
    pub index: usize,
    /// Every section's material id (material `+0xcc`), in mesh order.
    pub mesh_ids: std::sync::Arc<[u32]>,
    /// The variant stems of its `.IFL` texture; empty when the texture is
    /// not a list.
    pub frames: Vec<String>,
}

/// The material id of a mesh file's section material: the dword at material
/// `+0xcc` (the engine uses the file's material record in place).
pub fn material_id(payload: &[u8], material_offset: usize) -> u32 {
    let o = material_offset + 0xcc;
    payload.get(o..o + 4).map_or(u32::MAX, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub struct OutfitPlugin;

impl Plugin for OutfitPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, apply);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply(
    time: Res<Time>,
    row: Option<Res<BeachRow>>,
    added: Query<(), Added<RiderSection>>,
    mut sections: Query<(&RiderSection, &MeshMaterial3d<StandardMaterial>, &mut Visibility)>,
    index: Option<ResMut<AssetIndex>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut decoded: Local<HashMap<String, Option<Handle<Image>>>>,
    mut clocked: Local<bool>,
) {
    let Some(row) = row else { return };
    let changed = row.is_changed() || !added.is_empty();
    if !changed && !*clocked {
        return;
    }
    // The override is -1 in free surf (live L3); the surfer field is taken
    // as non-zero and the alternate-model flag as clear (see the module).
    // A beach missing from the table (no row, or no column 42) reads -1: an
    // outfit of neither 0 nor 1, so no section is hidden and no frame is set,
    // and the rider's `.IFL` textures run on the global clock (cycling
    // `_T_` / `_W_`). That differs from the old port, which drew frame 0
    // everywhere. The account does not say what the original does there (its
    // level word always indexes a row), so it is left as this reading gives.
    let v = outfit(-1, row.int(COLUMN).unwrap_or(-1));
    let frame = ifl_frame(v, false, 1);
    *clocked = frame.is_none();
    let mask = sections.iter().next().map_or(0, |(s, _, _)| hide_mask(&s.mesh_ids, v));
    let mut index = index;
    for (s, handle, mut vis) in &mut sections {
        if changed {
            let want = if s.index < 32 && mask & (1 << s.index) != 0 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            if *vis != want {
                *vis = want;
            }
        }
        if s.frames.is_empty() {
            continue;
        }
        let stem = &s.frames[frame_index(frame, time.elapsed_secs(), s.frames.len())];
        let image = match decoded.get(stem) {
            Some(h) => h.clone(),
            None => {
                let Some(index) = index.as_mut() else { continue };
                let h = index
                    .0
                    .resolve(stem)
                    .and_then(|(bytes, label)| crate::textures::decode(&bytes, &label))
                    .map(|i| images.add(i));
                decoded.insert(stem.clone(), h.clone());
                h
            }
        };
        if image.is_some()
            && let Some(m) = materials.get(&handle.0)
            && m.base_color_texture != image
            && let Some(mut m) = materials.get_mut(&handle.0)
        {
            m.base_color_texture = image;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_42_picks_the_hidden_sections() {
        // Sections 0..=11; ids 0x5c, 0x5d at 8 and 9, 0x5e, 0x5f at 10 and
        // 11, 0x63 absent.
        let mut ids: Vec<u32> = (0..12).map(|i| 0x10 + i).collect();
        ids[8] = 0x5c;
        ids[9] = 0x5d;
        ids[10] = 0x5e;
        ids[11] = 0x5f;
        assert_eq!(hide_mask(&ids, 0), (1 << 8) | (1 << 9));
        // 0x63 not found sets bit 31, as the original's shift by -1 does.
        assert_eq!(hide_mask(&ids, 1), (1 << 10) | (1 << 11) | (1 << 31));
        assert_eq!(hide_mask(&ids, 180), 0);
        // A match at index 0 is taken as not found: no bit at all.
        ids[0] = 0x5c;
        assert_eq!(hide_mask(&ids, 0), 1 << 9);
    }

    #[test]
    fn the_frame_follows_the_outfit_and_its_conditions() {
        assert_eq!(outfit(-1, 1), 1);
        assert_eq!(outfit(0, 1), 0);
        assert_eq!(ifl_frame(0, false, 1), Some(0));
        assert_eq!(ifl_frame(1, false, 1), Some(1));
        // Alternate model, surfer field 0, or another outfit: the global clock.
        assert_eq!(ifl_frame(1, true, 1), None);
        assert_eq!(ifl_frame(1, false, 0), None);
        assert_eq!(ifl_frame(2, false, 1), None);
        assert_eq!(frame_index(Some(1), 9.0, 2), 1);
        assert_eq!(frame_index(Some(0), 9.0, 2), 0);
        // The clock: round(15 t) mod count.
        assert_eq!(frame_index(None, 1.0 / 15.0, 2), 1);
        assert_eq!(frame_index(None, 2.0 / 15.0, 2), 0);
    }

    #[test]
    fn the_material_id_is_the_dword_at_0xcc() {
        let mut b = vec![0u8; 0x200];
        b[0x40 + 0xcc..0x40 + 0xd0].copy_from_slice(&0x5du32.to_le_bytes());
        assert_eq!(material_id(&b, 0x40), 0x5d);
        assert_eq!(material_id(&b, 0x1f0), u32::MAX);
    }
}
