//! The engine's text chunk grammar, and the `.ENT` entity format.
//!
//! The engine has **one** chunk reader with two serialisations, selected by a
//! flag in its context (`FUN_0058c800`): a text form, and a binary form in
//! which a token is a 4-byte length followed by that many bytes. That is why
//! these text assets read like a binary format transcribed one token per line,
//! and why `.TXTMESH` exists alongside `.XBMESH`. Only the text form ships in
//! the data we have, so only it is implemented here.
//!
//! `chunkend` terminates a chunk, but **which keywords open one is not
//! inferable from the token stream** — chunk balance is degenerate. In
//! `node "X" po <12 floats> entity meshfile "Y" chunkend chunkend` both
//! `{node, entity}` and `{po, entity}` balance. The opener set below therefore
//! comes from the entity loader at `0x571140`, whose dispatch chain names
//! exactly the keywords it accepts and raises "unknown chunk" on anything else.

use crate::{Error, Result};

/// Keywords that open a chunk terminated by `chunkend`.
///
/// The loader requires a `node` chunk ("expected 'node' chunk") and dispatches
/// `po, physical, entity, light, partsys, lensflare, conglom, char, item,
/// polytube, ladder, sky` below it. `po` takes its 12 floats inline, so it is
/// an inline keyword rather than an opener. The rest here are the nested
/// chunks those handlers read, plus `PARTICLE` as the second top-level form.
pub const OPENERS: &[&str] = &[
    "node",
    "physical",
    "entity",
    "light",
    "partsys",
    "lensflare",
    "conglom",
    "char",
    "item",
    "polytube",
    "ladder",
    "sky",
    "flare",
    "material",
    "bone",
    "collide",
    "billboard",
    "PARTICLE",
];

/// Keywords that consume a fixed number of value tokens. Counts measured over
/// every shipped `.ENT`; `po` is 12 in all 1,626 of its uses.
pub const INLINE: &[(&str, usize)] = &[
    ("po", 12),
    ("animid", 1),
    ("meshfile", 1),
    ("texture", 1),
    ("color", 3),
    ("flags", 1),
    ("radius", 1),
    ("speed", 1),
    ("farrange", 1),
    ("nflares", 1),
    ("offset", 1),
    ("size", 1),
    ("life", 1),
    ("rate", 1),
    ("variance", 1),
    ("offaxis", 1),
    ("offplane", 1),
    ("offscale", 1),
    ("growfor", 1),
    ("fadefor", 1),
    ("motion", 1),
    ("height", 1),
    ("rotation", 1),
    ("fadein", 1),
    ("fadeout", 1),
];

/// Bare markers that take nothing at all.
pub const MARKERS: &[&str] = &["capsule", "visrep", "DIRECTION_ORIENTED", "LOCAL_SPACE"];

fn inline_arity(keyword: &str) -> Option<usize> {
    INLINE.iter().find(|(k, _)| *k == keyword).map(|&(_, n)| n)
}

/// Split a text asset into tokens, stripping comments.
///
/// A token is a quoted string or a run of non-whitespace. `//` starts a comment
/// to end of line, and `;;` does too — `.FON` files use it.
pub fn tokenize(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = match (line.find("//"), line.find(";;")) {
            (Some(a), Some(b)) => &line[..a.min(b)],
            (Some(a), None) => &line[..a],
            (None, Some(b)) => &line[..b],
            (None, None) => line,
        };
        let mut rest = line;
        while !rest.is_empty() {
            rest = rest.trim_start();
            if rest.is_empty() {
                break;
            }
            if let Some(tail) = rest.strip_prefix('"') {
                match tail.find('"') {
                    // Keep the quotes so a caller can tell `"terrain"` the
                    // string from `terrain` the keyword.
                    Some(end) => {
                        out.push(&rest[..end + 2]);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push(rest);
                        break;
                    }
                }
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                out.push(&rest[..end]);
                rest = &rest[end..];
            }
        }
    }
    out
}

/// Strip the surrounding quotes from a token, if it has them.
pub fn unquote(token: &str) -> &str {
    token
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .unwrap_or(token)
}

/// One item inside a chunk.
#[derive(Debug, Clone)]
pub enum Item {
    /// A nested chunk.
    Chunk(Chunk),
    /// A keyword and its values, already unquoted.
    Field {
        keyword: String,
        values: Vec<String>,
    },
}

/// One `<keyword> [name] ... chunkend` block.
#[derive(Debug, Clone)]
pub struct Chunk {
    pub keyword: String,
    pub name: Option<String>,
    pub items: Vec<Item>,
}

impl Chunk {
    /// Nested chunks, optionally filtered by keyword.
    pub fn chunks<'a>(&'a self, keyword: Option<&'a str>) -> impl Iterator<Item = &'a Chunk> {
        self.items.iter().filter_map(move |i| match i {
            Item::Chunk(c) if keyword.is_none_or(|k| c.keyword == k) => Some(c),
            _ => None,
        })
    }

    /// The values of the first field with this keyword.
    pub fn field(&self, keyword: &str) -> Option<&[String]> {
        self.items.iter().find_map(|i| match i {
            Item::Field { keyword: k, values } if k == keyword => Some(values.as_slice()),
            _ => None,
        })
    }

    /// Depth-first over this chunk and its descendants.
    pub fn walk(&self) -> Vec<(&Chunk, usize)> {
        let mut out = Vec::new();
        let mut stack = vec![(self, 0usize)];
        while let Some((c, depth)) = stack.pop() {
            out.push((c, depth));
            for child in c.chunks(None).collect::<Vec<_>>().into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }
        out
    }
}

/// A parsed entity file.
#[derive(Debug, Clone)]
pub struct Entity {
    pub root: Chunk,
    /// Chunks still open at EOF. Non-zero only for `LENSFLARE.ENT`, which is
    /// one `chunkend` short in the shipped asset: its author commented out six
    /// `flare` blocks and the terminator went with them.
    pub unbalanced: usize,
}

/// Parse a `.ENT` file.
///
/// Recursive descent over the loader's grammar. An unknown keyword is an
/// error, so a wrong assumption about the format cannot pass quietly.
pub fn parse_entity(text: &str) -> Result<Entity> {
    let tokens = tokenize(text);
    let mut cursor = 0usize;
    let mut depth = 0usize;
    let mut root = Chunk {
        keyword: "<file>".to_string(),
        name: None,
        items: Vec::new(),
    };
    parse_items(&tokens, &mut cursor, &mut depth, &mut root)?;
    Ok(Entity {
        root,
        unbalanced: depth,
    })
}

fn parse_items(
    tokens: &[&str],
    cursor: &mut usize,
    depth: &mut usize,
    parent: &mut Chunk,
) -> Result<()> {
    while *cursor < tokens.len() {
        let token = tokens[*cursor];
        if token == "chunkend" {
            *cursor += 1;
            *depth = depth.saturating_sub(1);
            return Ok(());
        }
        *cursor += 1;
        if OPENERS.contains(&token) {
            // `node` is the only opener that takes a quoted name, in all 1,627
            // of its uses.
            let name = tokens.get(*cursor).filter(|t| t.starts_with('"')).map(|t| {
                *cursor += 1;
                unquote(t).to_string()
            });
            let mut child = Chunk {
                keyword: token.to_string(),
                name,
                items: Vec::new(),
            };
            *depth += 1;
            parse_items(tokens, cursor, depth, &mut child)?;
            parent.items.push(Item::Chunk(child));
        } else if let Some(arity) = inline_arity(token) {
            let end = (*cursor + arity).min(tokens.len());
            let values = tokens[*cursor..end]
                .iter()
                .map(|t| unquote(t).to_string())
                .collect();
            *cursor = end;
            parent.items.push(Item::Field {
                keyword: token.to_string(),
                values,
            });
        } else if MARKERS.contains(&token) {
            parent.items.push(Item::Field {
                keyword: token.to_string(),
                values: Vec::new(),
            });
        } else if token.starts_with('"') || token.parse::<f64>().is_ok() {
            // A bare value: the quoted header `"NEWENT"`, or a number that
            // belongs to the enclosing chunk, such as a bone index.
            parent.items.push(Item::Field {
                keyword: String::new(),
                values: vec![unquote(token).to_string()],
            });
        } else {
            return Err(Error::Grammar {
                detail: format!("unknown keyword {token:?} in an entity file"),
            });
        }
    }
    Ok(())
}

/// What a level loader needs out of one node.
#[derive(Debug, Clone)]
pub struct EntityNode {
    pub name: String,
    /// The 4x3 `po` transform: three rows of `[basis.x, basis.y, basis.z, translation]`.
    pub transform: Option<[f32; 12]>,
    /// The `.XBMESH` mesh this node draws, if any.
    pub meshfile: Option<String>,
    /// The `.ANMX` node that drives it, if any.
    pub animid: Option<String>,
    /// The `.XBMESH` bone index it moves, if any.
    pub bone: Option<u32>,
    /// Which visual-representation chunk it carries.
    pub visrep: Option<String>,
}

/// Flatten a parsed entity into its nodes.
pub fn nodes(entity: &Entity) -> Vec<EntityNode> {
    const VISREPS: &[&str] = &[
        "entity",
        "sky",
        "conglom",
        "char",
        "item",
        "light",
        "partsys",
        "lensflare",
        "polytube",
        "ladder",
    ];
    let mut out = Vec::new();
    for (chunk, _depth) in entity.root.walk() {
        if chunk.keyword != "node" {
            continue;
        }
        let transform = chunk.field("po").and_then(|v| {
            let parsed: Vec<f32> = v.iter().filter_map(|s| s.parse().ok()).collect();
            <[f32; 12]>::try_from(parsed.as_slice()).ok()
        });
        let mut meshfile = None;
        let mut bone = None;
        let mut visrep = None;
        for sub in chunk.chunks(None) {
            if VISREPS.contains(&sub.keyword.as_str()) && visrep.is_none() {
                visrep = Some(sub.keyword.clone());
            }
            if let Some(m) = sub.field("meshfile") {
                meshfile = m.first().cloned();
            }
            // `bone` is a chunk whose body is a bare index.
            for b in sub.chunks(Some("bone")) {
                if let Some(v) = b.field("") {
                    bone = v.first().and_then(|s| s.parse().ok());
                }
            }
        }
        out.push(EntityNode {
            name: chunk.name.clone().unwrap_or_default(),
            transform,
            meshfile,
            animid: chunk.field("animid").and_then(|v| v.first().cloned()),
            bone,
            visrep,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOREBREAK: &str = r#"
"NEWENT"
node
"SHOREBREAK"
po
1.000000 0.000000 0.000000 0.000000 0.000000 1.000000 0.000000 0.000000 0.000000 0.000000 1.000000 0.000000
entity
meshfile
"Shorebreak000"
chunkend
chunkend
"#;

    #[test]
    fn tokenizer_keeps_quoted_strings_whole() {
        let t = tokenize("meshfile \"two words\" // ignored\n");
        assert_eq!(t, vec!["meshfile", "\"two words\""]);
    }

    #[test]
    fn tokenizer_strips_both_comment_styles() {
        assert_eq!(tokenize("a // b\nc ;; d\n"), vec!["a", "c"]);
    }

    #[test]
    fn parses_a_simple_entity() {
        let ent = parse_entity(SHOREBREAK).expect("parses");
        assert_eq!(ent.unbalanced, 0, "balanced");
        let nodes = nodes(&ent);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].name, "SHOREBREAK");
        assert_eq!(nodes[0].meshfile.as_deref(), Some("Shorebreak000"));
        assert_eq!(nodes[0].visrep.as_deref(), Some("entity"));
        assert_eq!(nodes[0].transform.unwrap()[0], 1.0);
    }

    #[test]
    fn nested_nodes_carry_their_bone_and_animid() {
        // The shape of a character entity: `node` nests, and each node names
        // both the animation node that drives it and the mesh bone it moves.
        let text = r#"
"NEWENT"
node
"BIP01"
conglom
meshfile
"PERSONALITYKR000"
node
"BIP01 PELVIS"
animid
PELVIS
entity
bone
0
chunkend
chunkend
chunkend
chunkend
chunkend
"#;
        let ent = parse_entity(text).expect("parses");
        let nodes = nodes(&ent);
        let pelvis = nodes
            .iter()
            .find(|n| n.name == "BIP01 PELVIS")
            .expect("pelvis");
        assert_eq!(pelvis.animid.as_deref(), Some("PELVIS"));
        assert_eq!(pelvis.bone, Some(0));
    }

    #[test]
    fn an_unknown_keyword_is_an_error() {
        let err = parse_entity("\"NEWENT\"\nnode\n\"X\"\nnonsense\nchunkend\n");
        assert!(err.is_err(), "unknown keywords must not pass quietly");
    }
}
