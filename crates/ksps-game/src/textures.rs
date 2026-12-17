//! Finding and loading the texture a material names.
//!
//! A material slot holds an extension-less, lowercase name — `cabin_wall` —
//! and `nglLoadTexture` resolves it by trying several extensions in turn. Two
//! things in the shipped data make this more than a filename join.
//!
//! **A texture is usually not in the stash that references it.** At runtime the
//! engine has several stashes open at once — the level's, the surfers', the
//! shared ones — and resolves against whatever is loaded. Guessing a small
//! fallback list resolves only about 75% of material slots, so instead this
//! indexes every stash in the data directory. The index is built by seeking:
//! an ST2 index is tens of kilobytes where the file can be tens of megabytes,
//! so the whole corpus costs little, and a payload is read on demand.
//!
//! **`.IFL` is a list, not a pointer.** `KS_TRSO.IFL` holds `KS_T_TRSO.tga`
//! and `KS_W_TRSO.tga` — the T-shirt and wetsuit torsos. That is the outfit
//! mechanism, and it is what the `_T_` / `_W_` / `_P_` infixes across the
//! surfer stashes mean. The list names authoring `.tga` files while the
//! shipped asset is a `.DDS`, so only the stem is meaningful.
//!
//! Every shipped texture is an ordinary DDS — 4,813 DXT1, 2,348 DXT5, 1,097
//! DXT3 and 181 uncompressed — so there is nothing to decode by hand: wgpu
//! consumes the BC formats directly.

use std::collections::HashMap;
use std::path::Path;

use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
    ImageSamplerDescriptor, ImageType,
};
use bevy::prelude::*;

use ksps_formats::st2;

use crate::data::GameData;

/// Where one asset lives: a stash, and the byte range of its payload.
#[derive(Debug, Clone)]
struct Location {
    stash: String,
    offset: u64,
    size: usize,
}

/// An index from `STEM.EXT` to a location, across every stash found.
#[derive(Default)]
pub struct TextureIndex {
    by_key: HashMap<String, Location>,
    /// Payloads already read, so a texture shared by many sections is read once.
    cache: HashMap<String, Vec<u8>>,
    /// Where payloads are read from, set by [`TextureIndex::build`].
    data: Option<std::sync::Arc<dyn GameData>>,
}

impl TextureIndex {
    /// Index every `.ST2` under `root`, reading only headers and indexes.
    ///
    /// `preferred` is indexed first so a stash's own art wins over a namesake
    /// elsewhere, which matters because names like `MISC_SURFER_TRSO` recur.
    ///
    /// An install that carries the prebuilt index (a pack's `TIDX`, see
    /// [`full_install_entries`]) is not scanned: `preferred`'s own index is
    /// read and the prebuilt one laid under it. That is the same map as the
    /// scan: a name in `preferred` wins either way, and any other name takes
    /// its first stash in path order, which is the prebuilt entry because
    /// `preferred` does not hold that name. So a pack holding a few stashes
    /// resolves every name to the same payload as the full install.
    ///
    /// That needs `preferred`'s own index. When `preferred` is not ready or
    /// its index does not read, the scan skips it and a name it first holds
    /// falls to the next stash that holds it, which the prebuilt index (one
    /// holder per name) cannot say; so then this scans, as an install
    /// without the prebuilt index does.
    pub fn build(data: &std::sync::Arc<dyn GameData>, preferred: &str) -> Self {
        let mut index = TextureIndex { data: Some(data.clone()), ..TextureIndex::default() };
        let data: &dyn GameData = &**data;
        let own = if data.ready(preferred) { read_index(data, preferred).ok() } else { None };
        let have_own = own.is_some();
        for (key, location) in own.into_iter().flatten() {
            index.by_key.entry(key).or_insert(location);
        }
        if have_own && let Some(prebuilt) = data.pack_tables().and_then(|t| t.texture_index()) {
            for e in prebuilt {
                // Every name `preferred` holds is in already.
                if e.stash.eq_ignore_ascii_case(preferred) {
                    continue;
                }
                index.by_key.entry(e.key).or_insert(Location {
                    stash: e.stash,
                    offset: e.offset,
                    size: e.size as usize,
                });
            }
            return index;
        }
        let mut stashes = find_stashes(data);
        stashes.sort_by(|a, b| Path::new(a).cmp(Path::new(b)));
        for path in stashes {
            if !path.eq_ignore_ascii_case(preferred) {
                index.add_stash(data, &path);
            }
        }
        index
    }

    fn add_stash(&mut self, data: &dyn GameData, path: &str) {
        let Ok(entries) = read_index(data, path) else {
            return;
        };
        for (key, location) in entries {
            self.by_key.entry(key).or_insert(location);
        }
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// Every key with its stash, offset and size, sorted by key.
    pub fn locations(&self) -> Vec<(String, String, u64, usize)> {
        let mut v: Vec<_> = self
            .by_key
            .iter()
            .map(|(k, l)| (k.clone(), l.stash.clone(), l.offset, l.size))
            .collect();
        v.sort();
        v
    }

    /// Bytes of payloads read and kept so far.
    pub fn cached_bytes(&self) -> usize {
        self.cache.values().map(Vec::len).sum()
    }

    fn read(&mut self, key: &str) -> Option<&[u8]> {
        if !self.cache.contains_key(key) {
            let location = self.by_key.get(key)?.clone();
            let bytes = (self.data.as_ref()?).read_range(&location.stash, location.offset, location.size)?;
            self.cache.insert(key.to_string(), bytes);
        }
        self.cache.get(key).map(Vec::as_slice)
    }

    /// Fetch one asset by its exact indexed name, e.g. `KELLYSLATER.ENT`.
    pub fn exact(&mut self, name: &str) -> Option<Vec<u8>> {
        let key = name.to_ascii_uppercase();
        self.read(&key).map(<[u8]>::to_vec)
    }

    /// Whether `name` resolves to an image of its own (a `.DDS` or `.TGA`),
    /// before any `.IFL` list is tried.
    pub fn has_image(&self, name: &str) -> bool {
        let stem = name.to_ascii_uppercase();
        ["DDS", "TGA"].iter().any(|ext| self.by_key.contains_key(&format!("{stem}.{ext}")))
    }

    /// The `.IFL` frames of a texture that is a list, as [`Self::variants`];
    /// empty when the name resolves to an image of its own.
    pub fn ifl_frames(&mut self, name: &str) -> Vec<String> {
        if self.has_image(name) { Vec::new() } else { self.variants(name) }
    }

    pub fn variants(&mut self, name: &str) -> Vec<String> {
        let key = format!("{}.IFL", name.to_ascii_uppercase());
        let Some(bytes) = self.read(&key) else {
            return Vec::new();
        };
        String::from_utf8_lossy(bytes)
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| {
                line.rsplit_once('.')
                    .map(|(stem, _)| stem)
                    .unwrap_or(line)
                    .to_ascii_uppercase()
            })
            .collect()
    }

    /// Resolve a material's texture name to image bytes and a label.
    ///
    /// Tries the name against the extensions the engine tries, then follows an
    /// `.IFL` to its first variant that exists.
    pub fn resolve(&mut self, name: &str) -> Option<(Vec<u8>, String)> {
        let stem = name.to_ascii_uppercase();
        for ext in ["DDS", "TGA"] {
            let key = format!("{stem}.{ext}");
            if self.by_key.contains_key(&key) {
                return self.read(&key).map(|b| (b.to_vec(), key));
            }
        }
        for variant in self.variants(&stem) {
            for ext in ["DDS", "TGA"] {
                let key = format!("{variant}.{ext}");
                if self.by_key.contains_key(&key) {
                    return self.read(&key).map(|b| (b.to_vec(), key));
                }
            }
        }
        None
    }
}

/// Read a stash's header and index without loading its payloads.
fn read_index(data: &dyn GameData, path: &str) -> std::io::Result<Vec<(String, Location)>> {
    let short = |what: &str| std::io::Error::new(std::io::ErrorKind::UnexpectedEof, what.to_string());
    let header_bytes = data.read_range(path, 0, st2::HEADER_SIZE).ok_or_else(|| short("header"))?;
    let Ok(header) = st2::Header::parse(&header_bytes) else {
        return Ok(Vec::new());
    };
    if header.magic != st2::MAGIC {
        return Ok(Vec::new());
    }
    let count = header.index_entries as usize;
    let index_bytes = data.read_range(path, u64::from(header.index_offset), count * st2::ENTRY_SIZE)
        .ok_or_else(|| short("index"))?;

    let mut out = Vec::new();
    for i in 0..count {
        let raw = &index_bytes[i * st2::ENTRY_SIZE..(i + 1) * st2::ENTRY_SIZE];
        let Ok(entry) = st2::Entry::parse(i, raw) else {
            continue;
        };
        let Ok(name) = entry.name() else { continue };
        let Some((stem, ext)) = name.rsplit_once('.') else {
            continue;
        };
        // Animations, entities, meshes and the data tables are indexed too:
        // the viewer has to find a clip, an entity file, the surfer's own
        // mesh and the roster that names it, any of which may live in another
        // stash entirely -- the rider is in SURFERS while the clip he holds
        // and the roster that chose him are both in SYSTEM.
        if !matches!(ext, "DDS" | "TGA" | "IFL" | "ANMX" | "ENT" | "XBMESH" | "DAT") {
            continue;
        }
        let (offset, size) = entry.payload_range(&header);
        out.push((
            format!("{stem}.{ext}"),
            Location {
                stash: path.to_string(),
                offset,
                size,
            },
        ));
    }
    Ok(out)
}

/// The index a full install builds with no preferred stash: every stash in
/// path order, the first stash holding a name taking it, in that order. This
/// is what a pack ships as its `TIDX` section ([`TextureIndex::build`] lays
/// the beach's own index over it). Reads every stash's header and index.
pub fn full_install_entries(data: &dyn GameData) -> Vec<ksps_formats::engine::exe_tables::TextureEntry> {
    let mut stashes = find_stashes(data);
    stashes.sort_by(|a, b| Path::new(a).cmp(Path::new(b)));
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for path in stashes {
        let Ok(entries) = read_index(data, &path) else {
            continue;
        };
        for (key, l) in entries {
            if seen.insert(key.clone()) {
                out.push(ksps_formats::engine::exe_tables::TextureEntry {
                    key,
                    stash: l.stash,
                    offset: l.offset,
                    size: l.size as u32,
                });
            }
        }
    }
    out
}

/// Every `.ST2` of the install.
pub fn find_stashes(data: &dyn GameData) -> Vec<String> {
    ksps_formats::install::st2_paths(data)
}

/// The sampler these textures need.
///
/// **Repeat, not clamp.** An earlier version clamped, on the strength of the
/// engine setting `ADDRESSU`/`ADDRESSV` (D3D8 stage states 13 and 14) to `3` =
/// `D3DTADDRESS_CLAMP`. That call is in `FUN_005fa9a0`, which is a secondary
/// pass, and D3D8's own default is wrap — so it is evidence about one pass
/// rather than about the material. The data settles it: the Jaws sea plane runs
/// `u = -5.5 .. 5.5` and `v = -9.5 .. 5.5`, tiling its texture five to nine
/// times over. Clamped, one edge pixel is stretched across the whole plane,
/// which is what turned the sea bright white.
///
/// Still open: the engine evidently clamps somewhere, so addressing is probably
/// per-material. A material flag is the likely home for it.
///
/// Filtering is from the same stage states and is not in doubt: `MAGFILTER`
/// (16) and `MINFILTER` (17) are `2` = `D3DTEXF_LINEAR`, `MIPFILTER` (18) is
/// `0` = `D3DTEXF_NONE`, which also suits data where 7,962 of 8,439 textures
/// ship with no mip chain.
fn sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Nearest,
        ..default()
    })
}

/// Does this DDS actually *use* its alpha channel?
///
/// Having an alpha channel and using it are different things, and the
/// difference matters: a blended surface writes no depth and is sorted by
/// centre distance, so blending something opaque lets it paint over geometry
/// in front of it.
///
/// That is what hid the Jaws mountains. The card itself is a DXT5 cut-out and
/// genuinely does use alpha, so blending it is right. The sky dome's `sky`
/// texture is uncompressed 32-bit *with* an alpha channel whose every byte is
/// 255 — so trusting the format blended the dome too, and with the dome's
/// centre at the origin and the card 345 units away, facing the mountains put
/// the dome nearer in the sort and it drew straight over them.
///
/// So this inspects the alpha data rather than trusting the format.
pub fn uses_alpha(bytes: &[u8]) -> bool {
    if bytes.len() < 0x80 || &bytes[..4] != b"DDS " {
        return false;
    }
    let u32_at = |off: usize| {
        u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
    };
    let pf_flags = u32_at(0x50);
    let data = &bytes[0x80..];
    // DDPF_FOURCC
    if pf_flags & 0x4 != 0 {
        return match &bytes[0x54..0x58] {
            // One byte-pair of endpoints per 16-byte block. Both at 255 means
            // every interpolated value is 255 too, so the block is opaque.
            b"DXT5" => data
                .as_chunks::<16>()
                .0
                .iter()
                .any(|block| block[0] != 0xFF || block[1] != 0xFF),
            // Four bits of alpha per pixel, 16 pixels in the first 8 bytes.
            b"DXT3" => data
                .as_chunks::<16>()
                .0
                .iter()
                .any(|block| block[..8].iter().any(|&b| b != 0xFF)),
            // DXT1 carries alpha only where a punch-through block (first
            // endpoint not exceeding the second) actually selects index 3.
            // Testing the mode alone is too loose and was wrong: whitecap.dds
            // has 15 of 1,024 blocks in punch-through mode and not one of them
            // uses the transparent index, so it is fully opaque.
            b"DXT1" => data.as_chunks::<8>().0.iter().any(|block| {
                let c0 = u16::from_le_bytes([block[0], block[1]]);
                let c1 = u16::from_le_bytes([block[2], block[3]]);
                if c0 > c1 {
                    return false;
                }
                let indices = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
                (0..16).any(|t| (indices >> (2 * t)) & 3 == 3)
            }),
            _ => false,
        };
    }
    // Uncompressed: find the alpha byte from the mask and scan it.
    if pf_flags & 0x1 == 0 {
        return false;
    }
    let bits = u32_at(0x58) as usize / 8;
    let mask = u32_at(0x68);
    if bits == 0 || mask == 0 {
        return false;
    }
    let byte = (mask.trailing_zeros() / 8) as usize;
    byte < bits && data.chunks_exact(bits).any(|px| px[byte] != 0xFF)
}

/// Decode texture bytes into a Bevy image.
///
/// `is_srgb` is true because these are base-colour maps: the game authored them
/// in gamma space, so telling the GPU otherwise washes the scene out.
pub fn decode(bytes: &[u8], label: &str) -> Option<Image> {
    // A beach prepared off the main thread answers from its record
    // (`beach_switch::prepare`).
    if !crate::prepare::active() {
        return decode_bytes(bytes, label);
    }
    if let Some(image) = crate::prepare::replayed_image(label) {
        return Some(image);
    }
    let image = decode_bytes(bytes, label)?;
    crate::prepare::record_image(label, &image);
    Some(image)
}

static BC_SUPPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Tell the loader whether the GPU takes BC-compressed textures
/// (`TEXTURE_COMPRESSION_BC`). Desktop GPUs do; Safari and most mobile ones do
/// not, and then every DXT texture is decoded to RGBA8 here instead. Call
/// before the first beach loads.
pub fn set_bc_supported(supported: bool) {
    BC_SUPPORTED.store(supported, std::sync::atomic::Ordering::Relaxed);
}

fn decode_bytes(bytes: &[u8], label: &str) -> Option<Image> {
    decode_bytes_for(bytes, label, BC_SUPPORTED.load(std::sync::atomic::Ordering::Relaxed))
}

/// [`decode`] for a GPU that does (`bc`) or does not take BC textures.
pub fn decode_bytes_for(bytes: &[u8], label: &str, bc: bool) -> Option<Image> {
    let ext = Path::new(label)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("dds")
        .to_ascii_lowercase();
    if !bc
        && ext == "dds"
        && let Some(image) = decode_bc_to_rgba(bytes)
    {
        return Some(image);
    }
    match Image::from_buffer(
        bytes,
        ImageType::Extension(&ext),
        // Desktop GPUs support the BC family, which is what DXT1/3/5 decode
        // to; without it they are decoded above.
        if bc { CompressedImageFormats::BC } else { CompressedImageFormats::NONE },
        true,
        sampler(),
        RenderAssetUsages::RENDER_WORLD,
    ) {
        Ok(image) => Some(image),
        Err(err) => {
            warn!("{label}: {err}");
            None
        }
    }
}

/// A DXT1, DXT3 or DXT5 DDS decoded to RGBA8 (sRGB), with every mip level
/// the file has (what the BC upload has: the GPU then samples the same
/// chain); `None` for anything else (uncompressed DDS goes through Bevy as
/// it is).
pub fn decode_bc_to_rgba(bytes: &[u8]) -> Option<Image> {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    if bytes.len() < 0x80 || &bytes[..4] != b"DDS " {
        return None;
    }
    let u32_at = |off: usize| u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]);
    let (h, w) = (u32_at(0x0C) as usize, u32_at(0x10) as usize);
    // DDPF_FOURCC. A cube map gives its first face (its levels come first),
    // as a 2D image: the water reads CUBEENV itself (`water::CubeEnv`).
    if u32_at(0x50) & 0x4 == 0 || w == 0 || h == 0 {
        return None;
    }
    let (block, kind) = match &bytes[0x54..0x58] {
        b"DXT1" => (8, 1),
        b"DXT3" => (16, 3),
        b"DXT5" => (16, 5),
        _ => return None,
    };
    // DDSD_MIPMAPCOUNT, as Bevy's reader (ddsfile) takes it.
    let levels = if u32_at(0x08) & 0x2_0000 != 0 { u32_at(0x1C).max(1) as usize } else { 1 };
    let mut at = 0x80;
    let mut rgba = Vec::new();
    let mut kept = 0u32;
    for m in 0..levels.min(32) {
        let (lw, lh) = ((w >> m).max(1), (h >> m).max(1));
        let size = lw.div_ceil(4) * lh.div_ceil(4) * block;
        let Some(data) = bytes.get(at..at + size) else { break };
        rgba.extend_from_slice(&decode_level(data, lw, lh, block, kind));
        at += size;
        kept += 1;
        if lw == 1 && lh == 1 {
            break;
        }
    }
    if kept == 0 {
        return None;
    }
    let base = w * h * 4;
    let mut image = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        rgba[..base].to_vec(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(rgba);
    image.texture_descriptor.mip_level_count = kept;
    image.sampler = sampler();
    Some(image)
}

/// One mip level's blocks decoded to `w` x `h` RGBA8.
fn decode_level(data: &[u8], w: usize, h: usize, block: usize, kind: u8) -> Vec<u8> {
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    let mut rgba = vec![0u8; w * h * 4];
    for by in 0..bh {
        for bx in 0..bw {
            let b = &data[(by * bw + bx) * block..][..block];
            let (alpha_part, color_part) = if block == 16 { b.split_at(8) } else { (&b[..0], b) };
            let px = decode_bc1_colors(color_part, kind == 1);
            let alpha = match kind {
                3 => Some(bc2_alpha(alpha_part)),
                5 => Some(bc3_alpha(alpha_part)),
                _ => None,
            };
            for i in 0..16 {
                let (x, y) = (bx * 4 + i % 4, by * 4 + i / 4);
                if x >= w || y >= h {
                    continue;
                }
                let mut p = px[i];
                if let Some(a) = &alpha {
                    p[3] = a[i];
                }
                rgba[(y * w + x) * 4..][..4].copy_from_slice(&p);
            }
        }
    }
    rgba
}

fn rgb565(c: u16) -> [u8; 3] {
    let (r, g, b) = (u32::from(c >> 11) & 31, u32::from(c >> 5) & 63, u32::from(c) & 31);
    [((r * 255 + 15) / 31) as u8, ((g * 255 + 31) / 63) as u8, ((b * 255 + 15) / 31) as u8]
}

/// The 16 texels of a BC1 colour block. `punch` allows the three-colour mode
/// with a transparent fourth (DXT1 only).
fn decode_bc1_colors(b: &[u8], punch: bool) -> [[u8; 4]; 16] {
    let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
    let (a, z) = (rgb565(c0), rgb565(c1));
    let mix = |p: u32, q: u32| -> [u8; 4] {
        let f = |i: usize| ((u32::from(a[i]) * p + u32::from(z[i]) * q) / (p + q)) as u8;
        [f(0), f(1), f(2), 255]
    };
    let palette = if c0 > c1 || !punch {
        [[a[0], a[1], a[2], 255], [z[0], z[1], z[2], 255], mix(2, 1), mix(1, 2)]
    } else {
        [[a[0], a[1], a[2], 255], [z[0], z[1], z[2], 255], mix(1, 1), [0, 0, 0, 0]]
    };
    let bits = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    std::array::from_fn(|i| palette[((bits >> (2 * i)) & 3) as usize])
}

fn bc2_alpha(b: &[u8]) -> [u8; 16] {
    std::array::from_fn(|i| {
        let n = (b[i / 2] >> (4 * (i % 2))) & 15;
        n * 17
    })
}

fn bc3_alpha(b: &[u8]) -> [u8; 16] {
    let (a0, a1) = (u32::from(b[0]), u32::from(b[1]));
    let table: [u32; 8] = if a0 > a1 {
        std::array::from_fn(|i| match i {
            0 => a0,
            1 => a1,
            _ => ((8 - i as u32) * a0 + (i as u32 - 1) * a1) / 7,
        })
    } else {
        std::array::from_fn(|i| match i {
            0 => a0,
            1 => a1,
            6 => 0,
            7 => 255,
            _ => ((6 - i as u32) * a0 + (i as u32 - 1) * a1) / 5,
        })
    };
    let bits = b[2..8].iter().enumerate().fold(0u64, |acc, (i, &v)| acc | (u64::from(v) << (8 * i)));
    std::array::from_fn(|i| table[((bits >> (3 * i)) & 7) as usize] as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dds(fourcc: &[u8; 4], w: u32, h: u32, blocks: &[u8]) -> Vec<u8> {
        let mut v = vec![0u8; 0x80];
        v[..4].copy_from_slice(b"DDS ");
        v[0x0C..0x10].copy_from_slice(&h.to_le_bytes());
        v[0x10..0x14].copy_from_slice(&w.to_le_bytes());
        v[0x50..0x54].copy_from_slice(&4u32.to_le_bytes());
        v[0x54..0x58].copy_from_slice(fourcc);
        v.extend_from_slice(blocks);
        v
    }

    #[test]
    fn bc_texture_decodes_to_rgba_when_unsupported() {
        // DXT1: endpoint 0 pure red, 1 black, every texel index 0.
        let bytes = dds(b"DXT1", 4, 4, &[0x00, 0xF8, 0, 0, 0, 0, 0, 0]);
        let image = decode_bytes_for(&bytes, "RED.DDS", false).expect("decodes");
        assert_eq!(image.texture_descriptor.format, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb);
        let data = image.data.as_ref().unwrap();
        assert_eq!(data.len(), 4 * 4 * 4);
        assert_eq!(&data[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn dxt5_alpha_and_dxt3_alpha_decode() {
        // DXT5: alpha endpoints 255 and 0, every index 0 -> alpha 255; colours white.
        let mut b = vec![255u8, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
        let image = decode_bc_to_rgba(&dds(b"DXT5", 4, 4, &b)).unwrap();
        assert_eq!(&image.data.as_ref().unwrap()[..4], &[255, 255, 255, 255]);
        // DXT3: first texel alpha nibble 8 -> 136.
        let mut b = vec![0x08u8, 0, 0, 0, 0, 0, 0, 0];
        b.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0]);
        let image = decode_bc_to_rgba(&dds(b"DXT3", 4, 4, &b)).unwrap();
        assert_eq!(image.data.as_ref().unwrap()[3], 136);
    }

    /// Every shipped DXT texture decodes, and where its decoded base level
    /// has a texel under full alpha, [`uses_alpha`] says it uses alpha (a
    /// miss would draw a cut-out opaque). The converse is not required:
    /// `uses_alpha` reads endpoints and every mip level, so it may call a
    /// texture blended whose base level decodes opaque; those are counted.
    #[test]
    fn every_shipped_dxt_decodes_and_alpha_agrees() {
        use ksps_formats::engine::testdata;
        let Some(game) = testdata::game() else {
            return testdata::skip("the game folder");
        };
        let data = crate::data::DirData::new(&game.join("Game/Data"));
        let (mut decoded, mut conservative, mut short_chain) = (0usize, Vec::new(), 0usize);
        for stash in find_stashes(&data) {
            let Ok(entries) = read_index(&data, &stash) else { continue };
            for (key, l) in entries {
                if !key.ends_with(".DDS") {
                    continue;
                }
                let Some(bytes) = data.read_range(&l.stash, l.offset, l.size) else {
                    panic!("{stash} {key}: unreadable");
                };
                if bytes.len() < 0x80 || u32::from_le_bytes(bytes[0x50..0x54].try_into().unwrap()) & 4 == 0 {
                    continue;
                }
                if !matches!(&bytes[0x54..0x58], b"DXT1" | b"DXT3" | b"DXT5") {
                    continue;
                }
                let image = decode_bc_to_rgba(&bytes).unwrap_or_else(|| panic!("{stash} {key}: no decode"));
                // The same mip chain as the BC upload (Bevy's DDS reader), and
                // every level's texels.
                let bc = decode_bytes_for(&bytes, &key, true).unwrap_or_else(|| panic!("{stash} {key}: no BC image"));
                let levels = image.texture_descriptor.mip_level_count;
                assert_eq!(levels, bc.texture_descriptor.mip_level_count, "{stash} {key}: mip levels");
                let (w, h) = (image.width() as usize, image.height() as usize);
                let texels: usize = (0..levels as usize).map(|m| (w >> m).max(1) * (h >> m).max(1)).sum();
                assert_eq!(image.data.as_ref().unwrap().len(), texels * 4, "{stash} {key}: data");
                if levels < 32 - (w.max(h) as u32).leading_zeros() {
                    short_chain += 1;
                }
                let rgba = image.data.as_ref().unwrap();
                let transparent = rgba.chunks_exact(4).any(|p| p[3] != 255);
                let uses = uses_alpha(&bytes);
                assert!(!transparent || uses, "{stash} {key}: decodes with alpha, uses_alpha says opaque");
                if uses && !transparent {
                    conservative.push(format!("{stash} {key}"));
                }
                decoded += 1;
            }
        }
        eprintln!(
            "{decoded} DXT textures decoded ({short_chain} with a mip chain short of 1x1, as their files have it); \
             {} called blended with an opaque base level, e.g. {:?}",
            conservative.len(),
            conservative.iter().take(5).collect::<Vec<_>>()
        );
        assert!(decoded > 5000, "{decoded}");
    }

    #[test]
    fn every_mip_level_is_decoded() {
        // 8x4 DXT1 with three levels (8x4, 4x2, 2x1): red, green, blue.
        let mut b = Vec::new();
        for _ in 0..2 {
            b.extend_from_slice(&[0x00, 0xF8, 0, 0, 0, 0, 0, 0]);
        }
        b.extend_from_slice(&[0xE0, 0x07, 0, 0, 0, 0, 0, 0]);
        b.extend_from_slice(&[0x1F, 0x00, 0, 0, 0, 0, 0, 0]);
        let mut bytes = dds(b"DXT1", 8, 4, &b);
        bytes[0x08..0x0C].copy_from_slice(&0x2_0000u32.to_le_bytes());
        bytes[0x1C..0x20].copy_from_slice(&3u32.to_le_bytes());
        let image = decode_bc_to_rgba(&bytes).unwrap();
        assert_eq!(image.texture_descriptor.mip_level_count, 3);
        let d = image.data.as_ref().unwrap();
        assert_eq!(d.len(), (32 + 8 + 2) * 4);
        assert_eq!(&d[..4], &[255, 0, 0, 255]);
        assert_eq!(&d[32 * 4..32 * 4 + 4], &[0, 255, 0, 255]);
        assert_eq!(&d[40 * 4..40 * 4 + 4], &[0, 0, 255, 255]);
        // No mip count flag: the base level only, as Bevy's reader takes it.
        bytes[0x08..0x0C].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(decode_bc_to_rgba(&bytes).unwrap().texture_descriptor.mip_level_count, 1);
    }

    #[test]
    fn dxt1_punch_through_is_transparent_black() {
        // c0 <= c1: three colours and a transparent index 3; every texel index 3.
        let bytes = dds(b"DXT1", 4, 4, &[0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        let image = decode_bc_to_rgba(&bytes).unwrap();
        assert_eq!(&image.data.as_ref().unwrap()[..4], &[0, 0, 0, 0]);
    }
}
