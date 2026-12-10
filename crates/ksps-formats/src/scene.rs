//! `.SCN` scenes and `.TER` terrain — how a level is assembled.
//!
//! A level is not one big mesh. The `.SCN` names a terrain file and a script,
//! then lists entities; each entity gives a name, a type, and a 4x3 transform.
//! The type is the interesting part: it names an `.ENT` file in the same stash,
//! which in turn names the mesh. So `BEACH` resolves through `BEACH.ENT` to
//! `BEACH.XBMESH`. Of 332 entities across the 26 shipped scenes, **all 273
//! non-light ones have a matching `.ENT` in their own stash**; the other 59 are
//! exactly the 32 `_OMNI_LIGHT` and 27 `_DIR_LIGHT` entries, which carry light
//! parameters instead of geometry.
//!
//! The `.TER` is smaller than its name suggests. Its region names a mesh, but
//! for Jaws that mesh is 76 vertices spanning ±8756 units at a constant height
//! — a distant sea plane, not the beach. The scenery is all in the entities.
//! `.TER` also carries a BSP tree in text, which this reader records as
//! unparsed for now since nothing needs it to draw a scene.
//!
//! Grammar: the same keyword-and-`chunkend` form as `.ENT`, with `entity` and
//! `light` opening chunks along with the four quoted section headers
//! `"entities:"`, `"char_groups:"`, `"crawl_boxes:"` and `"camera_boxes:"`.
//! Verified by balancing all 26 shipped scenes.

use crate::chunk::{tokenize, unquote};
use crate::{Error, Result};

/// Section headers that open a chunk.
const SECTIONS: &[&str] = &[
    "\"entities:\"",
    "\"char_groups:\"",
    "\"crawl_boxes:\"",
    "\"camera_boxes:\"",
];

/// A light attached to a scene entity.
#[derive(Debug, Clone, Default)]
pub struct Light {
    /// 0 for an omni (point) light, 2 for a directional one.
    pub kind: u32,
    pub color: [f32; 4],
    pub add_color: [f32; 4],
    /// Omni lights only: the distance at which the light stops contributing.
    pub cutoff: f32,
    pub near: f32,
    pub flags: u32,
}

/// One entity placed in a scene.
#[derive(Debug, Clone)]
pub struct Placement {
    pub name: String,
    /// The entity type, which also names its `.ENT` file.
    pub kind: String,
    /// The 4x3 `po` transform: three rows of `[basis x, basis y, basis z, translation]`.
    pub transform: [f32; 12],
    pub light: Option<Light>,
    /// The region this entity is forced into, if any.
    pub region: Option<String>,
    pub status: u32,
}

impl Placement {
    /// Is this a light rather than a piece of geometry?
    pub fn is_light(&self) -> bool {
        self.light.is_some() || self.kind.starts_with('_')
    }

    /// The `.ENT` file this entity's type names.
    pub fn entity_file(&self) -> String {
        format!("{}.ENT", self.kind.to_ascii_uppercase())
    }
}

/// A parsed `.SCN`.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    /// The `.TER` file, as named in the scene.
    pub terrain: String,
    /// The `.SX` script object.
    pub script: String,
    pub placements: Vec<Placement>,
}

fn floats<const N: usize>(tokens: &[&str], at: usize) -> Option<[f32; N]> {
    let mut out = [0.0f32; N];
    for (k, slot) in out.iter_mut().enumerate() {
        *slot = tokens.get(at + k)?.parse().ok()?;
    }
    Some(out)
}

impl Scene {
    pub fn parse(text: &str) -> Result<Self> {
        let tokens = tokenize(text);
        let mut scene = Scene::default();
        let mut i = 0usize;
        // Depth tracks the chunk nesting so an entity is only taken from
        // inside "entities:", not from the box sections that follow it.
        let mut in_entities = false;
        let mut depth = 0usize;
        while i < tokens.len() {
            let t = tokens[i];
            match t {
                "\"terrain:\"" => {
                    scene.terrain = unquote(tokens.get(i + 1).copied().unwrap_or("")).to_string();
                    i += 2;
                }
                "\"script_file:\"" => {
                    scene.script = unquote(tokens.get(i + 1).copied().unwrap_or("")).to_string();
                    i += 2;
                }
                "chunkend" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        in_entities = false;
                    }
                    i += 1;
                }
                "entity" if in_entities => {
                    depth += 1;
                    let name = unquote(tokens.get(i + 1).copied().unwrap_or("")).to_string();
                    let kind = unquote(tokens.get(i + 2).copied().unwrap_or("")).to_string();
                    i += 3;
                    let mut placement = Placement {
                        name,
                        kind,
                        transform: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                        light: None,
                        region: None,
                        status: 0,
                    };
                    // Read this entity's own keywords until its chunkend.
                    while i < tokens.len() && tokens[i] != "chunkend" {
                        match tokens[i] {
                            "po" => {
                                placement.transform =
                                    floats::<12>(&tokens, i + 1).ok_or(Error::Grammar {
                                        detail: "scene: po needs 12 numbers".into(),
                                    })?;
                                i += 13;
                            }
                            "status" => {
                                placement.status =
                                    tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                                i += 2;
                            }
                            "forcergn" => {
                                placement.region = tokens
                                    .get(i + 1)
                                    .map(|v| unquote(v).to_string())
                                    .filter(|r| !r.is_empty());
                                i += 2;
                            }
                            "light" => {
                                let (light, next) = parse_light(&tokens, i + 1);
                                placement.light = Some(light);
                                i = next;
                            }
                            _ => i += 1,
                        }
                    }
                    i += 1; // the entity's chunkend
                    depth = depth.saturating_sub(1);
                    scene.placements.push(placement);
                }
                _ => {
                    if SECTIONS.contains(&t) {
                        depth += 1;
                        in_entities = t == "\"entities:\"";
                    }
                    i += 1;
                }
            }
        }
        if scene.terrain.is_empty() {
            return Err(Error::Grammar {
                detail: "scene names no terrain file".into(),
            });
        }
        Ok(scene)
    }

    /// The placements that have geometry rather than light parameters.
    pub fn geometry(&self) -> impl Iterator<Item = &Placement> {
        self.placements.iter().filter(|p| !p.is_light())
    }

    pub fn lights(&self) -> impl Iterator<Item = &Placement> {
        self.placements.iter().filter(|p| p.is_light())
    }
}

/// Read a `light` chunk, returning it and the index just past its `chunkend`.
fn parse_light(tokens: &[&str], mut i: usize) -> (Light, usize) {
    let mut light = Light::default();
    while i < tokens.len() && tokens[i] != "chunkend" {
        match tokens[i] {
            "type" => {
                light.kind = tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "color" => {
                light.color = floats::<4>(tokens, i + 1).unwrap_or_default();
                i += 5;
            }
            "addcolor" => {
                light.add_color = floats::<4>(tokens, i + 1).unwrap_or_default();
                i += 5;
            }
            "cutoff" => {
                light.cutoff = tokens
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0);
                i += 2;
            }
            "nearr" => {
                light.near = tokens
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0);
                i += 2;
            }
            "flags" => {
                light.flags = tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                i += 2;
            }
            _ => i += 1,
        }
    }
    (light, i + 1)
}

/// One region of a `.TER`.
#[derive(Debug, Clone, Default)]
pub struct Region {
    pub name: String,
    pub ambient: [f32; 4],
    pub meshfile: Option<String>,
}

/// A parsed `.TER`.
///
/// The BSP tree is deliberately not decoded: it is needed for collision and
/// visibility, not for drawing, and it is plain text whenever we want it.
#[derive(Debug, Clone, Default)]
pub struct Terrain {
    pub regions: Vec<Region>,
    /// Count from the `bsp_node` keyword, recorded but unused.
    pub bsp_nodes: u32,
}

impl Terrain {
    /// The region mesh, `<BEACH>R` (the first region's `meshfile`).
    ///
    /// The same construct on every beach (VISUALS.md section 4.1): a flat
    /// plane at y = -625, extent about 8760, uv tiled about +-5.5, textured
    /// `sky`, material `0x49010` with the fog bit
    /// ([`crate::xbmesh::material_flags::FOG`]) set. The engine draws it;
    /// *inferred* to be the far sea floor seen past the end of the water grid.
    /// Exposed for the caller to draw, not filtered here.
    pub fn region_mesh(&self) -> Option<&str> {
        self.regions.iter().find_map(|r| r.meshfile.as_deref())
    }

    pub fn parse(text: &str) -> Result<Self> {
        let tokens = tokenize(text);
        let mut terrain = Terrain::default();
        let mut i = 0usize;
        while i < tokens.len() {
            match tokens[i] {
                "region" => {
                    let mut region = Region {
                        name: unquote(tokens.get(i + 1).copied().unwrap_or("")).to_string(),
                        ..Region::default()
                    };
                    i += 2;
                    while i < tokens.len() && tokens[i] != "chunkend" {
                        match tokens[i] {
                            "ambient" => {
                                region.ambient = floats::<4>(&tokens, i + 1).unwrap_or_default();
                                i += 5;
                            }
                            "meshfile" => {
                                region.meshfile = tokens
                                    .get(i + 1)
                                    .map(|v| unquote(v).to_string())
                                    .filter(|m| !m.is_empty());
                                i += 2;
                            }
                            _ => i += 1,
                        }
                    }
                    terrain.regions.push(region);
                    i += 1;
                }
                "bsp_node" => {
                    terrain.bsp_nodes = tokens.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                    i += 2;
                }
                _ => i += 1,
            }
        }
        Ok(terrain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JAWS: &str = r#"
"terrain:"
"Jaws.ter"
"script_file:"
"Jaws.sx"
"entities:"
entity
"OMNI01"
"_OMNI_LIGHT"
po
-1.000000 0.000000 -0.000000 -5.035472 0.000000 1.000000 0.000000 -5.506853 0.000000 0.000000 -1.000000 -49.794689
light
type
0
color
0.1 0.2 0.3 1.0
cutoff
307.015625
flags
1
chunkend
status
0
chunkend
entity
"BEACH"
"BEACH"
po
1.000000 0.000000 0.000000 0.000000 0.000000 1.000000 0.000000 0.000000 0.000000 0.000000 1.000000 0.000000
status
16640
forcergn
"terrain"
chunkend
chunkend
"char_groups:"
chunkend
"crawl_boxes:"
chunkend
"camera_boxes:"
chunkend
"#;

    #[test]
    fn parses_a_beach_scene() {
        let scene = Scene::parse(JAWS).expect("parses");
        assert_eq!(scene.terrain, "Jaws.ter");
        assert_eq!(scene.script, "Jaws.sx");
        assert_eq!(scene.placements.len(), 2);

        let light = &scene.placements[0];
        assert!(light.is_light());
        assert_eq!(light.light.as_ref().unwrap().kind, 0);
        assert_eq!(light.light.as_ref().unwrap().cutoff, 307.015_63);
        assert_eq!(light.transform[3], -5.035472);

        let beach = &scene.placements[1];
        assert!(!beach.is_light());
        assert_eq!(beach.entity_file(), "BEACH.ENT");
        assert_eq!(beach.region.as_deref(), Some("terrain"));
        assert_eq!(beach.status, 16640);
        assert_eq!(scene.geometry().count(), 1);
        assert_eq!(scene.lights().count(), 1);
    }

    #[test]
    fn the_box_sections_contribute_no_entities() {
        // Only "entities:" holds placements; the three box sections that follow
        // must not leak into the list even though they are chunks too.
        let scene = Scene::parse(JAWS).expect("parses");
        assert!(scene.placements.iter().all(|p| !p.name.is_empty()));
    }

    #[test]
    fn a_scene_without_a_terrain_is_rejected() {
        assert!(Scene::parse("\"script_file:\"\n\"x.sx\"\n").is_err());
    }

    #[test]
    fn parses_terrain_regions() {
        let terrain = Terrain::parse(
            "regions\nregion\n\"terrain\"\nambient\n0.5 0.6 0.7 1.0\nmeshfile\n\"Jaws000R\"\nchunkend\nchunkend\nbsp_node\n6\n",
        )
        .expect("parses");
        assert_eq!(terrain.regions.len(), 1);
        assert_eq!(terrain.regions[0].name, "terrain");
        assert_eq!(terrain.regions[0].meshfile.as_deref(), Some("Jaws000R"));
        assert_eq!(terrain.bsp_nodes, 6);
        assert_eq!(terrain.region_mesh(), Some("Jaws000R"));
    }
}
