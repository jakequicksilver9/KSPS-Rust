//! Level objects, read-only: the `spawn`, `billboard` and `event` lines of a
//! `.BEACH` script and of each wave's `.BREAK` script, the `collide` mesh an
//! entity's `.ENT` names, and the text meshes (`.TXTMESH`) those name
//! (`tools/compare/OBJECTS.md` sections 2 and 9).
//!
//! The scripts' vocabulary, read off every shipped script: a `spawn` line is
//! `spawn <class> <dir\type> <name> <keywords>`, a `billboard` line drops the
//! class, an `event` line is `event <name> <keywords>`. Keywords with values:
//! `position x y z`, `velocity x y z`, `time t`, `marker m`, `magnitude k`,
//! `spawn_count n`, `fade_distance d`, `scale s`, `rotate_x|y|z a`. Bare
//! flags: `smashable`, `never_despawn`, `dont_move`, `dont_rotate`,
//! `grindable`. The entity's `.ENT` is `<name>.ENT` (the fourth word).
//!
//! A text mesh lists `vert x y z` lines, then `wedge v ...` blocks (a wedge
//! is a vertex with its texture coordinates and normal), then `face_p a b c
//! m` blocks whose three indices are **wedge** indices. [`TextMesh`] keeps
//! the vertices and the faces resolved to vertex indices.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::chunk::{Entity, parse_entity, tokenize, unquote};
use crate::install::{DirInstall, Install, st2_paths};
use crate::st2::Stash;
use crate::{Error, Result};

/// What a script line creates (`FUN_004b7ff0` picks the spawn class by the
/// second word).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// `spawn static_entity`.
    Static,
    /// `spawn surfing_entity`.
    Surfing,
    /// `spawn floating_entity`.
    Floating,
    /// `billboard`.
    Billboard,
    /// `event`: no scene object.
    Event,
    /// A spawn class this reader does not know.
    Other(String),
}

/// One `spawn`, `billboard` or `event` line.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptLine {
    pub class: Class,
    /// The entity's type path (`dir\type`; empty for an event).
    pub kind: String,
    /// The entity's name (its `.ENT` is `<name>.ENT`), or the event's name.
    pub name: String,
    pub position: Option<[f32; 3]>,
    pub velocity: Option<[f32; 3]>,
    /// Placed by `marker` and `magnitude` instead of `position`.
    pub marker: Option<u32>,
    pub magnitude: f32,
    /// `time` (default 0).
    pub time: f32,
    /// `spawn_count` (default -1: unlimited).
    pub spawn_count: i32,
    /// `fade_distance` (default 0).
    pub fade_distance: f32,
    pub scale: Option<f32>,
    /// `rotate_x`, `rotate_y`, `rotate_z` in degrees (0 when absent).
    pub rotate: [f32; 3],
    pub smashable: bool,
    pub never_despawn: bool,
    pub dont_move: bool,
    pub dont_rotate: bool,
    pub grindable: bool,
    /// -1 for the beach script, else the wave's ordinal whose break script
    /// holds the line.
    pub break_index: i32,
}

fn num(s: Option<&&str>) -> Option<f32> {
    s.and_then(|v| v.parse::<f32>().ok())
}

/// The `spawn`, `billboard` and `event` lines of one script, in file order.
/// `break_index` is -1 for a beach script. Other lines (`wave`, `break`,
/// cameras, `aisurfer`) are skipped.
pub fn parse_script(text: &str, break_index: i32) -> Vec<ScriptLine> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or("");
        let w: Vec<&str> = line.split_whitespace().collect();
        let (class, kind, name, rest) = match w.first().copied() {
            Some("spawn") if w.len() >= 4 => {
                let class = match w[1] {
                    "static_entity" => Class::Static,
                    "surfing_entity" => Class::Surfing,
                    "floating_entity" => Class::Floating,
                    c => Class::Other(c.to_string()),
                };
                (class, w[2], w[3], &w[4..])
            }
            Some("billboard") if w.len() >= 3 => (Class::Billboard, w[1], w[2], &w[3..]),
            Some("event") if w.len() >= 2 => (Class::Event, "", w[1], &w[2..]),
            _ => continue,
        };
        let mut l = ScriptLine {
            class,
            kind: kind.to_string(),
            name: name.to_string(),
            position: None,
            velocity: None,
            marker: None,
            magnitude: 0.0,
            time: 0.0,
            spawn_count: -1,
            fade_distance: 0.0,
            scale: None,
            rotate: [0.0; 3],
            smashable: false,
            never_despawn: false,
            dont_move: false,
            dont_rotate: false,
            grindable: false,
            break_index,
        };
        let v3 = |i: usize| -> Option<[f32; 3]> {
            Some([num(rest.get(i + 1))?, num(rest.get(i + 2))?, num(rest.get(i + 3))?])
        };
        let mut i = 0;
        while i < rest.len() {
            let k = rest[i];
            let step = match k {
                "position" => {
                    l.position = v3(i);
                    4
                }
                "velocity" => {
                    l.velocity = v3(i);
                    4
                }
                "time" | "magnitude" | "fade_distance" | "scale" | "rotate_x" | "rotate_y"
                | "rotate_z" | "marker" | "spawn_count" => {
                    let v = num(rest.get(i + 1));
                    match (k, v) {
                        ("time", Some(v)) => l.time = v,
                        ("magnitude", Some(v)) => l.magnitude = v,
                        ("fade_distance", Some(v)) => l.fade_distance = v,
                        ("scale", v) => l.scale = v,
                        ("rotate_x", Some(v)) => l.rotate[0] = v,
                        ("rotate_y", Some(v)) => l.rotate[1] = v,
                        ("rotate_z", Some(v)) => l.rotate[2] = v,
                        ("marker", Some(v)) => l.marker = Some(v as u32),
                        ("spawn_count", Some(v)) => l.spawn_count = v as i32,
                        _ => {}
                    }
                    2
                }
                "smashable" => {
                    l.smashable = true;
                    1
                }
                "never_despawn" => {
                    l.never_despawn = true;
                    1
                }
                "dont_move" => {
                    l.dont_move = true;
                    1
                }
                "dont_rotate" => {
                    l.dont_rotate = true;
                    1
                }
                "grindable" => {
                    l.grindable = true;
                    1
                }
                _ => 1,
            };
            i += step;
        }
        out.push(l);
    }
    out
}

/// The mesh named by the first `collide` chunk's `meshfile` in an entity
/// (`chunk::nodes` keeps only the drawn mesh).
pub fn collide_mesh_name(entity: &Entity) -> Option<String> {
    entity.root.walk().into_iter().find_map(|(c, _)| {
        (c.keyword == "collide")
            .then(|| c.field("meshfile").and_then(|v| v.first()))
            .flatten()
            .map(|m| unquote(m).to_string())
    })
}

/// A text mesh's first mesh: vertices and triangles (vertex indices).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextMesh {
    pub verts: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
}

impl TextMesh {
    /// The axis-aligned box `(min, max)`; `None` with no vertices.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.verts.first()?;
        let (mut lo, mut hi) = (first, first);
        for v in &self.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        Some((lo, hi))
    }
}

/// Parse a text mesh: its `vert` lines, its `wedge` vertex indices and its
/// `face_p` triangles (three wedge indices, then a material). Faces whose
/// wedges or vertices are out of range are dropped.
pub fn parse_text_mesh(text: &str) -> Result<TextMesh> {
    let t = tokenize(text);
    let f = |i: usize| -> Result<f32> {
        t.get(i)
            .and_then(|s| s.parse::<f32>().ok())
            .ok_or_else(|| Error::Grammar {
                detail: format!("text mesh: no number at token {i}"),
            })
    };
    let u = |i: usize| -> Option<u32> { t.get(i).and_then(|s| s.parse::<u32>().ok()) };
    let mut m = TextMesh::default();
    let mut wedges: Vec<u32> = Vec::new();
    let mut faces: Vec<[u32; 3]> = Vec::new();
    let mut meshes = 0;
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            "mesh" => {
                meshes += 1;
                if meshes > 1 {
                    break;
                }
            }
            "vert" => {
                m.verts.push([f(i + 1)?, f(i + 2)?, f(i + 3)?]);
                i += 3;
            }
            "wedge" => {
                if let Some(v) = u(i + 1) {
                    wedges.push(v);
                    i += 1;
                }
            }
            "face_p" => {
                if let (Some(a), Some(b), Some(c)) = (u(i + 1), u(i + 2), u(i + 3)) {
                    faces.push([a, b, c]);
                    i += 3;
                }
            }
            _ => {}
        }
        i += 1;
    }
    let n = m.verts.len() as u32;
    for fc in faces {
        let w = |k: u32| wedges.get(k as usize).copied().filter(|&v| v < n);
        if let (Some(a), Some(b), Some(c)) = (w(fc[0]), w(fc[1]), w(fc[2])) {
            m.tris.push([a, b, c]);
        }
    }
    Ok(m)
}

/// A level's objects as the game files give them.
#[derive(Debug, Clone, Default)]
pub struct LevelData {
    /// The beach script's lines, then each wave's break script's.
    pub lines: Vec<ScriptLine>,
    /// Per entity name (upper case): its collide mesh, when its `.ENT`
    /// names one and the mesh is found.
    pub collide: BTreeMap<String, TextMesh>,
    /// The board's collide mesh (the `BOARD` node of the shared board
    /// entity), when found.
    pub board: Option<TextMesh>,
}

fn text_of(stash: &Stash, name: &str) -> Option<String> {
    let e = stash.find(name)?;
    let b = stash.payload(e).ok()?;
    Some(String::from_utf8_lossy(b).into_owned())
}

/// The file name of entity `name` / of the mesh `mesh`.
fn ent_file(name: &str) -> String {
    format!("{name}.ENT")
}
fn mesh_file(mesh: &str) -> String {
    format!("{}.TXTMESH", mesh.to_ascii_uppercase())
}

fn collide_of(stash: &Stash, ent_name: &str) -> Option<TextMesh> {
    let ent = parse_entity(&text_of(stash, &ent_file(ent_name))?).ok()?;
    let mesh = collide_mesh_name(&ent)?;
    let text = text_of(stash, &mesh_file(&mesh))?;
    parse_text_mesh(&text).ok()
}

/// The board's collide mesh out of the install's derived tables, when they
/// carry it (see [`board_files`]).
fn board_from_tables(inst: &dyn Install) -> Option<TextMesh> {
    let t = inst.pack_tables()?;
    let ent = String::from_utf8_lossy(&t.stash_file(&ent_file(BOARD_ENTITY))?).into_owned();
    let mesh = collide_mesh_name(&parse_entity(&ent).ok()?)?;
    let text = t.stash_file(&mesh_file(&mesh))?;
    parse_text_mesh(&String::from_utf8_lossy(&text)).ok()
}

/// The two files the board's collide mesh is read from (the entity and its
/// mesh text), out of the first stash that has both, the stashes taken in
/// the order a load without an own stash visits them. A load otherwise
/// scans stashes until one has them.
pub(crate) fn board_files(inst: &dyn Install) -> Vec<(String, std::sync::Arc<[u8]>)> {
    let mut stashes: Vec<PathBuf> = st2_paths(inst).into_iter().map(PathBuf::from).collect();
    // Sorted by (depth, path) with no own-stash-first key, unlike `load_in`,
    // which visits the beach's own stash first and takes the board from it if
    // the stash has it. This function has no beach, so it cannot know the own
    // stash; it picks one stash for every beach. That matches native only if
    // the board mesh is the same in every stash that carries it (the
    // inference at `BOARD_ENTITY`); `install_tests` compares `LevelData`,
    // board included, between the full install and the pack subset on four
    // beaches, which would fail if the stashes disagreed.
    stashes.sort_by_key(|p| (p.components().count(), p.clone()));
    for path in &stashes {
        let Some(bytes) = inst.read(&path.to_string_lossy()) else {
            continue;
        };
        let Ok(stash) = Stash::parse(&bytes) else {
            continue;
        };
        let ent_name = ent_file(BOARD_ENTITY);
        let Some(ent) = text_of(&stash, &ent_name) else {
            continue;
        };
        let Some(mesh) = parse_entity(&ent).ok().and_then(|e| collide_mesh_name(&e)) else {
            continue;
        };
        let mesh_name = mesh_file(&mesh);
        let Some(text) = text_of(&stash, &mesh_name) else {
            continue;
        };
        if parse_text_mesh(&text).is_err() {
            continue;
        }
        let bytes_of = |n: &str| stash.find(n).and_then(|e| stash.payload(e).ok()).map(<[u8]>::to_vec);
        if let (Some(a), Some(b)) = (bytes_of(&ent_name), bytes_of(&mesh_name)) {
            return vec![(ent_name.to_ascii_uppercase(), a.into()), (mesh_name, b.into())];
        }
    }
    Vec::new()
}

/// The board entity every surfer's `BOARD` node shares the collide mesh of
/// (*inference*: the per-surfer board entities name meshes with the same
/// vertices).
const BOARD_ENTITY: &str = "BOARD";

impl LevelData {
    /// The objects of `beach` (its `.BEACH` name, spaces ignored) under the
    /// game folder: the beach script from the beach's own stash, each
    /// `wave` row's break script, the collide meshes of the spawned
    /// entities, and the board's collide mesh.
    pub fn load(game_dir: &Path, beach: &str) -> Result<LevelData> {
        LevelData::load_in(&DirInstall::new(game_dir), beach)
    }

    /// [`LevelData::load`] over any install.
    pub fn load_in(inst: &dyn Install, beach: &str) -> Result<LevelData> {
        let want = beach.to_ascii_uppercase().replace(' ', "");
        let mut stashes: Vec<PathBuf> = st2_paths(inst).into_iter().map(PathBuf::from).collect();
        stashes.sort_by_key(|p| {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_uppercase())
                .unwrap_or_default();
            let own = !stem.is_empty() && want.starts_with(&stem);
            (!own, p.components().count(), p.clone())
        });
        let mut out = LevelData::default();
        let table_board = board_from_tables(inst);
        let mut found = false;
        for path in &stashes {
            let Some(bytes) = inst.read(&path.to_string_lossy()) else {
                continue;
            };
            let Ok(stash) = Stash::parse(&bytes) else {
                continue;
            };
            if !found {
                let script = stash.entries.iter().find_map(|e| {
                    let n = e.name().ok()?.to_ascii_uppercase();
                    let base = n.rsplit(['\\', '/']).next().unwrap_or(&n).replace(' ', "");
                    (base == format!("{want}.BEACH"))
                        .then(|| stash.payload(e).ok())
                        .flatten()
                });
                if let Some(script) = script {
                    found = true;
                    let text = String::from_utf8_lossy(script).into_owned();
                    out.lines = parse_script(&text, -1);
                    let rows = crate::wave::parse_beach(script)?;
                    for (k, row) in rows.iter().enumerate() {
                        let name = format!("{}.BREAK", row.brk.to_ascii_uppercase());
                        if let Some(t) = text_of(&stash, &name) {
                            out.lines.extend(parse_script(&t, k as i32));
                        }
                    }
                    for l in &out.lines {
                        if matches!(l.class, Class::Event) {
                            continue;
                        }
                        let n = l.name.to_ascii_uppercase();
                        if out.collide.contains_key(&n) {
                            continue;
                        }
                        if let Some(m) = collide_of(&stash, &n) {
                            out.collide.insert(n, m);
                        }
                    }
                }
            }
            if out.board.is_none() {
                out.board = collide_of(&stash, BOARD_ENTITY);
            }
            if found && (out.board.is_some() || table_board.is_some()) {
                break;
            }
        }
        if out.board.is_none() {
            out.board = table_board;
        }
        if !found {
            return Err(Error::Grammar {
                detail: format!("no {want}.BEACH in the install"),
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_lines() {
        let s = "// c\nspawn static_entity items\\p P_A position -50 0 -25 time 25\n\
                 billboard items\\b b position 1 2 3 velocity 1 0 0 time 0 scale 9 dont_rotate never_despawn\n\
                 wave A a a a 1 1 1000\n\
                 spawn surfing_entity items\\c c marker 4 magnitude 4 time 10 spawn_count 1 smashable\n\
                 event tube_spit time 40\n\
                 spawn static_entity items\\g g position 1 2 3 time 0 fade_distance -1 dont_move scale 1.2 rotate_y 180\n";
        let v = parse_script(s, -1);
        assert_eq!(v.len(), 5);
        assert_eq!(v[0].class, Class::Static);
        assert_eq!(v[0].name, "P_A");
        assert_eq!(v[0].position, Some([-50.0, 0.0, -25.0]));
        assert_eq!(v[0].time, 25.0);
        assert_eq!(v[0].spawn_count, -1);
        assert_eq!(v[0].fade_distance, 0.0);
        assert_eq!(v[1].class, Class::Billboard);
        assert!(v[1].never_despawn && v[1].dont_rotate);
        assert_eq!(v[1].scale, Some(9.0));
        assert_eq!(v[2].class, Class::Surfing);
        assert_eq!((v[2].marker, v[2].magnitude, v[2].spawn_count), (Some(4), 4.0, 1));
        assert!(v[2].smashable);
        assert_eq!(v[3].class, Class::Event);
        assert_eq!(v[3].time, 40.0);
        assert_eq!(v[4].fade_distance, -1.0);
        assert!(v[4].dont_move);
        assert_eq!(v[4].rotate, [0.0, 180.0, 0.0]);
    }

    #[test]
    fn text_mesh_faces_go_through_wedges() {
        let t = "nomeshes 1 mesh meshname \"m\" version 504 noverts 3 \
                 vert 0 0 0 vert 1 0 0 vert 0 1 0 nowedges 3 \
                 wedge 2 normal 0 0 1 chunkend wedge 0 chunkend wedge 1 chunkend \
                 nofaces 1 face_p 0 1 2 0 chunkend chunkend";
        let m = parse_text_mesh(t).unwrap();
        assert_eq!(m.verts.len(), 3);
        assert_eq!(m.tris, vec![[2, 0, 1]]);
        assert_eq!(m.bounds(), Some(([0.0; 3], [1.0, 1.0, 0.0])));
    }

    #[test]
    fn collide_name_from_entity() {
        let t = "\"NEWENT\"\nnode\n\"N\"\npo\n1 0 0 0 0 1 0 0 0 0 1 0\nentity\nmeshfile\n\"m000\"\n\
                 collide\nmeshfile\n\"m000C\"\nchunkend\nchunkend\nchunkend\n";
        let e = parse_entity(t).unwrap();
        assert_eq!(collide_mesh_name(&e).as_deref(), Some("m000C"));
    }
}
