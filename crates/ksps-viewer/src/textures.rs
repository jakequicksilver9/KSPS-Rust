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
use crate::data::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler,
    ImageSamplerDescriptor, ImageType,
};
use bevy::prelude::*;

use ksps_formats::st2;

/// Where one asset lives: a stash, and the byte range of its payload.
#[derive(Debug, Clone)]
struct Location {
    stash: PathBuf,
    offset: u64,
    size: usize,
}

/// An index from `STEM.EXT` to a location, across every stash found.
#[derive(Default)]
pub struct TextureIndex {
    by_key: HashMap<String, Location>,
    /// Payloads already read, so a texture shared by many sections is read once.
    cache: HashMap<String, Vec<u8>>,
}

impl TextureIndex {
    /// Index every `.ST2` under `root`, reading only headers and indexes.
    ///
    /// `preferred` is indexed first so a stash's own art wins over a namesake
    /// elsewhere, which matters because names like `MISC_SURFER_TRSO` recur.
    pub fn build(root: &Path, preferred: &Path) -> Self {
        let mut index = TextureIndex::default();
        if crate::data::is_file(&preferred) {
            index.add_stash(preferred);
        }
        let mut stashes = find_stashes(root);
        stashes.sort();
        for path in stashes {
            if path != preferred {
                index.add_stash(&path);
            }
        }
        index
    }

    fn add_stash(&mut self, path: &Path) {
        let Ok(entries) = read_index(path) else {
            return;
        };
        for (key, location) in entries {
            self.by_key.entry(key).or_insert(location);
        }
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    /// Bytes of payloads read and kept so far.
    pub fn cached_bytes(&self) -> usize {
        self.cache.values().map(Vec::len).sum()
    }

    fn read(&mut self, key: &str) -> Option<&[u8]> {
        if !self.cache.contains_key(key) {
            let location = self.by_key.get(key)?.clone();
            let bytes = read_at(&location)?;
            self.cache.insert(key.to_string(), bytes);
        }
        self.cache.get(key).map(Vec::as_slice)
    }

    /// Fetch one asset by its exact indexed name, e.g. `KELLYSLATER.ENT`.
    pub fn exact(&mut self, name: &str) -> Option<Vec<u8>> {
        let key = name.to_ascii_uppercase();
        self.read(&key).map(<[u8]>::to_vec)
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
fn read_index(path: &Path) -> std::io::Result<Vec<(String, Location)>> {
    let mut file = File::open(path)?;
    let mut header_bytes = [0u8; st2::HEADER_SIZE];
    file.read_exact(&mut header_bytes)?;
    let Ok(header) = st2::Header::parse(&header_bytes) else {
        return Ok(Vec::new());
    };
    if header.magic != st2::MAGIC {
        return Ok(Vec::new());
    }
    let count = header.index_entries as usize;
    let mut index_bytes = vec![0u8; count * st2::ENTRY_SIZE];
    file.seek(SeekFrom::Start(u64::from(header.index_offset)))?;
    file.read_exact(&mut index_bytes)?;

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
                stash: path.to_path_buf(),
                offset,
                size,
            },
        ));
    }
    Ok(out)
}

fn read_at(location: &Location) -> Option<Vec<u8>> {
    let mut file = File::open(&location.stash).ok()?;
    file.seek(SeekFrom::Start(location.offset)).ok()?;
    let mut bytes = vec![0u8; location.size];
    file.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

/// Every `.ST2` under `root`, recursively.
pub fn find_stashes(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = crate::data::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if crate::data::is_dir(&path) {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("st2"))
            {
                out.push(path);
            }
        }
    }
    out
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
    if !crate::beach_switch::prepare::active() {
        return decode_bytes(bytes, label);
    }
    if let Some(image) = crate::beach_switch::prepare::replayed_image(label) {
        return Some(image);
    }
    let image = decode_bytes(bytes, label)?;
    crate::beach_switch::prepare::record_image(label, &image);
    Some(image)
}

fn decode_bytes(bytes: &[u8], label: &str) -> Option<Image> {
    let ext = Path::new(label)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("dds")
        .to_ascii_lowercase();
    match Image::from_buffer(
        bytes,
        ImageType::Extension(&ext),
        // Every desktop GPU we target supports the BC family, which is what
        // DXT1/3/5 decode to.
        CompressedImageFormats::BC,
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
