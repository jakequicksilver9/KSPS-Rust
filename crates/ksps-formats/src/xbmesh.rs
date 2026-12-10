//! The XBMESH mesh container — the Xbox variant of the NGL engine's format.
//!
//! ```text
//! header (0x20) | mesh records | geometry blocks | index data | vertex data
//! ```
//!
//! Each mesh record carries its own size, so the records chain; bone matrices,
//! sections and materials all live inside the record they belong to.
//!
//! Three details matter for correctness and all three are handled here:
//!
//! * **Normals are packed.** A single `u32` holds `x:11, y:11, z:10`, signed and
//!   normalised. Decoded that way the slot is unit length for 100% of the
//!   216,339 shipped vertices; read as a `f32x3` it is unit length for none.
//! * **Sections are triangle strips** stitched with degenerate triangles, so a
//!   repeated index means "emit nothing here".
//! * **Skinning bone bytes index the *section's* palette**, not the mesh bone
//!   array, and the engine rewrites them in place after loading. A reader must
//!   use the on-disk meaning and resolve through [`Section::palette`].

use crate::{Bytes, Error, Result};

pub const MAGIC: &[u8; 4] = b"XBXM";
/// The only version `nglLoadMeshFile` accepts. `GALAXY.XBMESH` is `0x303` and
/// the shipped engine refuses it too.
pub const VERSION: u32 = 0x305;

pub const HEADER_SIZE: usize = 0x20;
pub const MESH_HEADER_SIZE: usize = 0x60;
pub const BONE_SIZE: usize = 0x40;
pub const SECTION_SIZE: usize = 0x54;
pub const GEOMETRY_SIZE: usize = 0x28;
pub const MATERIAL_SIZE: usize = 0xE0;
pub const NAME_SIZE: usize = 0x20;

/// Vertex stride for a static mesh: position, colour, normal, one UV set.
pub const STRIDE_STATIC: usize = 36;
/// Vertex stride for a skinned mesh: the above plus bone indices and weights.
pub const STRIDE_SKINNED: usize = 44;

/// Mesh flag bits we can name from the engine's own use of them.
pub mod mesh_flags {
    /// Set by the loader once pointers are resolved; never set on disk.
    pub const FIXED_UP: u32 = 0x10_0000;
    /// Selects an alternate draw path. Not set in any shipped file.
    pub const SCRATCH: u32 = 0x40_0000;
}

/// Material flag bits (the dword at material `+0`). The values are read in
/// the binary; the meanings follow their use (VISUALS.md section 4.1).
pub mod material_flags {
    /// Texture slot `n` is used: `0x10 << n`.
    pub const TEXTURE_SLOT_0: u32 = 0x10;
    /// Two-sided.
    pub const TWO_SIDED: u32 = 0x400;
    /// Back-face cull.
    pub const BACK_CULL: u32 = 0x800;
    /// Fogged: the vertex shader's fog constants (FogMin, FogNearZ,
    /// FogCoeff) are set only for sections with this bit (VISUALS.md 4.3).
    /// Set on the `<BEACH>R` region plane (`0x49010`).
    pub const FOG: u32 = 0x4_0000;
    /// Lit.
    pub const LIT: u32 = 0x10_0000;
    /// The uv scrolls by time at [`super::Material::uv_scroll`].
    pub const UV_SCROLL: u32 = 0x20_0000;
}

/// Decode an Xbox `NORMPACKED3` normal: `x:11, y:11, z:10`, signed-normalised.
pub fn unpack_normal(word: u32) -> [f32; 3] {
    let x = (word & 0x7FF) as i32;
    let y = ((word >> 11) & 0x7FF) as i32;
    let z = ((word >> 22) & 0x3FF) as i32;
    let x = if x >= 0x400 { x - 0x800 } else { x };
    let y = if y >= 0x400 { y - 0x800 } else { y };
    let z = if z >= 0x200 { z - 0x400 } else { z };
    [x as f32 / 1023.0, y as f32 / 1023.0, z as f32 / 511.0]
}

/// Encode a unit normal as `NORMPACKED3`. Inverse of [`unpack_normal`].
pub fn pack_normal(n: [f32; 3]) -> u32 {
    let x = (n[0] * 1023.0).round().clamp(-1024.0, 1023.0) as i32;
    let y = (n[1] * 1023.0).round().clamp(-1024.0, 1023.0) as i32;
    let z = (n[2] * 511.0).round().clamp(-512.0, 511.0) as i32;
    (x as u32 & 0x7FF) | ((y as u32 & 0x7FF) << 11) | ((z as u32 & 0x3FF) << 22)
}

fn read_name(data: &[u8], off: usize) -> Result<String> {
    let raw = data.slice_at(off, NAME_SIZE, "mesh name")?;
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    Ok(String::from_utf8_lossy(&raw[..end]).into_owned())
}

/// A bounding sphere. Conservative over its geometry, not minimal.
#[derive(Debug, Clone, Copy)]
pub struct Sphere {
    pub center: [f32; 3],
    pub radius: f32,
}

/// One vertex, decoded.
#[derive(Debug, Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Diffuse colour as stored: a D3DCOLOR, alpha in the high byte.
    pub color: u32,
    /// Up to three (palette index, weight) influences; weights are out of 255.
    /// Empty for a static mesh.
    pub skin: [(u8, u8); 3],
}

/// A 40-byte vertex/index buffer descriptor, shared between sections.
#[derive(Debug, Clone, Copy)]
pub struct Geometry {
    pub offset: usize,
    pub skinned: bool,
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub index_offset: u32,
    pub index_count: u32,
}

/// A 40-byte texture reference inside a material.
#[derive(Debug, Clone)]
pub struct TextureRef {
    pub slot: usize,
    pub used: bool,
    /// Extension-less, lowercase. `nglLoadTexture` tries four extensions and
    /// clears the slot's flag bit if none resolves.
    pub name: String,
    /// The slot's blend operation, at `+0x20`. The engine reads it:
    /// `FUN_005fcbd0` branches on `material + 0x38`, which is slot 0's copy of
    /// this field, according to whether it is 0 or 1 versus higher.
    ///
    /// Across the corpus it is a small enum, and the sets are coherent:
    /// 0 for ordinary geometry (1,228 materials: rooms, boats, surfers, sky),
    /// 1 for surfboards (40), 2 for beaches, shorebreak and crowds (479),
    /// **3 for additive glow** (146: lightshafts, whitecaps, animclouds, and
    /// the three meshes named `icon_glow_*`), 4 for fog and starfield (4).
    pub blend_op: u32,
    /// The slot's reference value, at `+0x24`. 255 almost everywhere; 127 on
    /// the animated clouds, which suggests an intensity or alpha reference.
    pub reference: u32,
}

/// A 224-byte material. Only slot 0 is ever used in shipped PC data.
#[derive(Debug, Clone)]
pub struct Material {
    pub offset: usize,
    /// See [`material_flags`].
    pub flags: u32,
    pub textures: Vec<TextureRef>,
    /// The uv scroll rate, `(u, v)` per second, at material `+0xd8` and
    /// `+0xdc` (VISUALS.md section 4.1). Applied when
    /// [`material_flags::UV_SCROLL`] is set: `ANIMCLOUDS` at Sebastian
    /// scrolls `(0.04, 0)`, at Bells `(0.02, 0)`. Exposed as stored whatever
    /// the flag says.
    pub uv_scroll: [f32; 2],
}

impl Material {
    const SLOT_OFFSETS: [usize; 4] = [0x18, 0x40, 0x68, 0x90];

    fn parse(data: &[u8], off: usize) -> Result<Self> {
        let flags = data.u32_at(off, "material")?;
        let textures = Self::SLOT_OFFSETS
            .iter()
            .enumerate()
            .map(|(slot, &so)| {
                Ok(TextureRef {
                    slot,
                    used: flags & (0x10 << slot) != 0,
                    name: read_name(data, off + so)?,
                    blend_op: data.u32_at(off + so + 0x20, "texture slot")?,
                    reference: data.u32_at(off + so + 0x24, "texture slot")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let uv_scroll = [
            data.f32_at(off + Self::UV_SCROLL_OFFSET, "material uv scroll")?,
            data.f32_at(off + Self::UV_SCROLL_OFFSET + 4, "material uv scroll")?,
        ];
        Ok(Material {
            offset: off,
            flags,
            textures,
            uv_scroll,
        })
    }

    /// Where the uv scroll rate sits in the material.
    pub const UV_SCROLL_OFFSET: usize = 0xd8;

    /// [`material_flags::FOG`] is set.
    pub fn fogged(&self) -> bool {
        self.flags & material_flags::FOG != 0
    }

    /// [`material_flags::UV_SCROLL`] is set.
    pub fn scrolls(&self) -> bool {
        self.flags & material_flags::UV_SCROLL != 0
    }

    /// The textures the material actually uses.
    pub fn used(&self) -> impl Iterator<Item = &TextureRef> {
        self.textures.iter().filter(|t| t.used)
    }
}

/// An 84-byte draw batch: one material over a slice of the index buffer.
///
/// The engine submits it as
/// `DrawIndexedPrimitive(TRIANGLESTRIP, 0, vertex_count, first_index,
/// index_count - 2)`.
#[derive(Debug, Clone)]
pub struct Section {
    pub index: usize,
    pub geometry_offset: usize,
    pub first_index: u32,
    pub index_count: u32,
    pub material_offset: usize,
    pub bounds: Sphere,
    /// The section's bone palette: indices into the mesh's bone array.
    pub palette: Vec<u16>,
}

impl Section {
    fn parse(data: &[u8], off: usize, index: usize) -> Result<Self> {
        let w = "mesh section";
        let palette_size = data.u32_at(off + 0x24, w)? as usize;
        let palette_offset = data.u32_at(off + 0x28, w)? as usize;
        let palette = if palette_size == 0 || palette_offset == 0 {
            Vec::new()
        } else {
            let raw = data.slice_at(palette_offset, palette_size * 2, "bone palette")?;
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect()
        };
        Ok(Section {
            index,
            geometry_offset: data.u32_at(off + 0x00, w)? as usize,
            first_index: data.u32_at(off + 0x04, w)?,
            index_count: data.u32_at(off + 0x08, w)?,
            material_offset: data.u32_at(off + 0x0C, w)? as usize,
            // Radius first here, unlike the mesh record.
            bounds: Sphere {
                radius: data.f32_at(off + 0x10, w)?,
                center: [
                    data.f32_at(off + 0x14, w)?,
                    data.f32_at(off + 0x18, w)?,
                    data.f32_at(off + 0x1C, w)?,
                ],
            },
            palette,
        })
    }

    pub fn triangle_count(&self) -> u32 {
        self.index_count.saturating_sub(2)
    }
}

/// One mesh inside the file.
#[derive(Debug, Clone)]
pub struct Mesh {
    pub offset: usize,
    pub flags: u32,
    pub size: usize,
    pub name: String,
    pub bounds: Sphere,
    pub bone_offset: usize,
    pub bone_count: usize,
    pub vertex_stride: usize,
    pub sections: Vec<Section>,
}

impl Mesh {
    pub fn skinned(&self) -> bool {
        self.bone_count > 0
    }
}

/// A parsed `.XBMESH` file, borrowing its bytes.
#[derive(Debug)]
pub struct MeshFile<'a> {
    data: &'a [u8],
    pub version: u32,
    pub meshes: Vec<Mesh>,
    geometries: Vec<Geometry>,
    meshes_end: usize,
    geometry_base: usize,
}

impl<'a> MeshFile<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        let magic = data.slice_at(0, 4, "XBMESH magic")?;
        if magic != MAGIC {
            return Err(Error::BadMagic {
                what: "XBMESH",
                found: [magic[0], magic[1], magic[2], magic[3]],
            });
        }
        let w = "XBMESH header";
        let version = data.u32_at(0x04, w)?;
        if version != VERSION {
            return Err(Error::BadVersion {
                what: "XBMESH",
                found: version,
                expected: VERSION,
            });
        }
        let mesh_count = data.u32_at(0x08, w)? as usize;
        if mesh_count == 0 {
            return Err(Error::Invariant {
                what: "XBMESH",
                detail: "file contains no meshes",
            });
        }
        let skinned_count = data.u32_at(0x0C, w)? as usize;
        let static_count = data.u32_at(0x10, w)? as usize;
        let skinned_offset = data.u32_at(0x14, w)? as usize;
        let static_offset = data.u32_at(0x18, w)? as usize;

        let mut geometries = Vec::with_capacity(skinned_count + static_count);
        for (skinned, count, base) in [
            (true, skinned_count, skinned_offset),
            (false, static_count, static_offset),
        ] {
            for i in 0..count {
                let off = base + i * GEOMETRY_SIZE;
                let g = "geometry block";
                geometries.push(Geometry {
                    offset: off,
                    skinned,
                    vertex_offset: data.u32_at(off + 0x00, g)?,
                    vertex_count: data.u32_at(off + 0x10, g)?,
                    index_offset: data.u32_at(off + 0x14, g)?,
                    index_count: data.u32_at(off + 0x24, g)?,
                });
            }
        }

        let mut meshes = Vec::with_capacity(mesh_count);
        let mut off = HEADER_SIZE;
        for _ in 0..mesh_count {
            let m = "mesh record";
            let flags = data.u32_at(off + 0x00, m)?;
            if flags & mesh_flags::FIXED_UP != 0 {
                return Err(Error::Invariant {
                    what: "XBMESH",
                    detail: "fixed-up flag is already set on disk",
                });
            }
            let size = data.u32_at(off + 0x0C, m)? as usize;
            let bone_count = data.u32_at(off + 0x4C, m)? as usize;
            let bone_offset = data.u32_at(off + 0x50, m)? as usize;
            let section_count = data.u32_at(off + 0x54, m)? as usize;
            let section_offset = data.u32_at(off + 0x58, m)? as usize;
            let vertex_stride = data.u32_at(off + 0x5C, m)? as usize;
            if vertex_stride != STRIDE_STATIC && vertex_stride != STRIDE_SKINNED {
                return Err(Error::Invariant {
                    what: "XBMESH",
                    detail: "vertex stride is neither 36 nor 44",
                });
            }
            let sections = (0..section_count)
                .map(|i| Section::parse(data, section_offset + i * SECTION_SIZE, i))
                .collect::<Result<Vec<_>>>()?;
            meshes.push(Mesh {
                offset: off,
                flags,
                size,
                name: read_name(data, off + 0x10)?,
                // Centre first here, unlike a section.
                bounds: Sphere {
                    center: [
                        data.f32_at(off + 0x30, m)?,
                        data.f32_at(off + 0x34, m)?,
                        data.f32_at(off + 0x38, m)?,
                    ],
                    radius: data.f32_at(off + 0x40, m)?,
                },
                bone_offset,
                bone_count,
                vertex_stride,
                sections,
            });
            off += size;
        }

        Ok(MeshFile {
            data,
            version,
            meshes,
            geometries,
            meshes_end: off,
            geometry_base: skinned_offset,
        })
    }

    /// The geometry block a section draws from.
    pub fn geometry(&self, section: &Section) -> Option<&Geometry> {
        self.geometries
            .iter()
            .find(|g| g.offset == section.geometry_offset)
    }

    pub fn material(&self, section: &Section) -> Result<Material> {
        Material::parse(self.data, section.material_offset)
    }

    /// Bone `i`'s 4x4 matrix, as the 16 floats stored in the file.
    pub fn bone(&self, mesh: &Mesh, i: usize) -> Result<[f32; 16]> {
        let raw = self
            .data
            .slice_at(mesh.bone_offset + i * BONE_SIZE, BONE_SIZE, "bone matrix")?;
        let mut out = [0.0f32; 16];
        for (k, c) in raw.as_chunks::<4>().0.iter().enumerate() {
            out[k] = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        }
        Ok(out)
    }

    pub fn indices(&self, geom: &Geometry) -> Result<Vec<u16>> {
        let raw = self.data.slice_at(
            geom.index_offset as usize,
            geom.index_count as usize * 2,
            "index data",
        )?;
        Ok(raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect())
    }

    /// Decode vertex `i` of `geom`, using `mesh`'s stride.
    pub fn vertex(&self, mesh: &Mesh, geom: &Geometry, i: u32) -> Result<Vertex> {
        let base = geom.vertex_offset as usize + i as usize * mesh.vertex_stride;
        let v = "vertex";
        let mut skin = [(0u8, 0u8); 3];
        if mesh.vertex_stride == STRIDE_SKINNED {
            let bones = self.data.u32_at(base + 0x24, v)?;
            let weights = self.data.u32_at(base + 0x28, v)?;
            // One bone index and one weight per byte; the fourth byte of each
            // is zero in all 132,584 shipped skinned vertices.
            for (k, slot) in skin.iter_mut().enumerate() {
                *slot = (
                    ((bones >> (8 * k)) & 0xFF) as u8,
                    ((weights >> (8 * k)) & 0xFF) as u8,
                );
            }
        }
        Ok(Vertex {
            position: [
                self.data.f32_at(base + 0x00, v)?,
                self.data.f32_at(base + 0x04, v)?,
                self.data.f32_at(base + 0x08, v)?,
            ],
            color: self.data.u32_at(base + 0x0C, v)?,
            normal: unpack_normal(self.data.u32_at(base + 0x10, v)?),
            uv: [
                self.data.f32_at(base + 0x14, v)?,
                self.data.f32_at(base + 0x18, v)?,
            ],
            skin,
        })
    }

    /// Every vertex of a geometry block, in order.
    pub fn vertices(&self, mesh: &Mesh, geom: &Geometry) -> Result<Vec<Vertex>> {
        (0..geom.vertex_count)
            .map(|i| self.vertex(mesh, geom, i))
            .collect()
    }

    /// Unstrip a section into triangles, dropping the degenerate stitches and
    /// flipping winding on odd steps so every triangle faces the same way.
    pub fn triangles(&self, section: &Section) -> Result<Vec<[u16; 3]>> {
        let geom = self.geometry(section).ok_or(Error::Invariant {
            what: "XBMESH",
            detail: "section geometry pointer does not name a block",
        })?;
        let idx = self.indices(geom)?;
        let first = section.first_index as usize;
        let mut out = Vec::new();
        for k in 0..section.index_count.saturating_sub(2) as usize {
            let (a, b, c) = (idx[first + k], idx[first + k + 1], idx[first + k + 2]);
            if a == b || b == c || a == c {
                continue;
            }
            out.push(if k % 2 == 1 { [a, c, b] } else { [a, b, c] });
        }
        Ok(out)
    }

    /// Every structural violation in this file. Empty means fully conformant.
    pub fn problems(&self) -> Vec<String> {
        let mut bad = Vec::new();
        if self.meshes_end != self.geometry_base {
            bad.push(format!(
                "meshes end at {} but geometry blocks start at {}",
                self.meshes_end, self.geometry_base
            ));
        }
        // Sections across every mesh must tile each block's index range.
        let mut spans: Vec<(usize, u32, u32)> = Vec::new();
        for m in &self.meshes {
            let after_bones = m.offset + MESH_HEADER_SIZE + m.bone_count * BONE_SIZE;
            if m.bone_count > 0 && m.bone_offset != m.offset + MESH_HEADER_SIZE {
                bad.push(format!("{}: bones are not at mesh+0x60", m.name));
            }
            for s in &m.sections {
                if s.index == 0 && s.geometry_offset == 0 {
                    bad.push(format!("{}: section 0 has no geometry", m.name));
                }
                if s.palette.len() > m.bone_count {
                    bad.push(format!(
                        "{}: section {} palette holds {} of {} bones",
                        m.name,
                        s.index,
                        s.palette.len(),
                        m.bone_count
                    ));
                }
                if s.palette.iter().any(|&b| b as usize >= m.bone_count) {
                    bad.push(format!(
                        "{}: section {} palette names a bone outside the array",
                        m.name, s.index
                    ));
                }
                match self.geometry(s) {
                    None => bad.push(format!(
                        "{}: section {} geometry pointer {} is not a block",
                        m.name, s.index, s.geometry_offset
                    )),
                    Some(g) => spans.push((g.offset, s.first_index, s.index_count)),
                }
            }
            let _ = after_bones;
        }
        for g in &self.geometries {
            let mut mine: Vec<_> = spans
                .iter()
                .filter(|(o, _, _)| *o == g.offset)
                .map(|&(_, f, c)| (f, c))
                .collect();
            mine.sort_unstable();
            let mut cursor = 0;
            for (first, count) in mine {
                if first != cursor {
                    bad.push(format!(
                        "geometry @{}: section starts at index {first}, expected {cursor}",
                        g.offset
                    ));
                }
                cursor = first + count;
            }
            if cursor != g.index_count {
                bad.push(format!(
                    "geometry @{}: sections cover {cursor} of {} indices",
                    g.offset, g.index_count
                ));
            }
            if let Ok(idx) = self.indices(g)
                && idx.iter().any(|&i| u32::from(i) >= g.vertex_count)
            {
                bad.push(format!("geometry @{}: index past vertex count", g.offset));
            }
        }
        bad
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_packing_round_trips() {
        for n in [
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.5773, 0.5773, 0.5773],
        ] {
            let back = unpack_normal(pack_normal(n));
            for k in 0..3 {
                assert!(
                    (back[k] - n[k]).abs() < 0.003,
                    "component {k} of {n:?} became {back:?}"
                );
            }
        }
    }

    #[test]
    fn packed_normals_are_unit_length() {
        // The property that identified the encoding in the first place.
        for n in [[0.0, 1.0, 0.0], [-0.267, 0.535, 0.802]] {
            let d = unpack_normal(pack_normal(n));
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            assert!((len - 1.0).abs() < 0.01, "length {len} for {n:?}");
        }
    }
}
