//! Shaders Safari accepts: no `let` holding a texture or a sampler.
//!
//! WebKit's WGSL compiler follows the spec: a `let` needs a constructible
//! type, so `let texture = pbr_bindings::base_color_texture;` is refused
//! ("'texture_2d<f32>' cannot be used as the type of a 'let'") and the page
//! stops. Chrome's compiler and naga let it pass. Bevy 0.20's PBR shaders
//! bind textures and samplers that way (`pbr_fragment.wesl`,
//! `pbr_prepass.wesl`, `pbr_prepass_functions.wesl`, both `@if(BINDLESS)`
//! and `@else`), and 0.20.1 still does.
//!
//! [`ShaderLetsPlugin`] rewrites every shader as it loads, before the
//! renderer sees it (same asset, same import path): such a `let` goes, and
//! each statement that used it names the binding itself. Where the `let`
//! came in variants (`@if(BINDLESS) let t = a; @else let t = b;`) the
//! statement using it is repeated under each, its own condition joined in
//! (`@if(MESHLET) s(t);` becomes `@if(MESHLET && BINDLESS) s(a);
//! @elif(MESHLET) s(b);`), so every set of shader defs composes to the same
//! WGSL with the binding written out where the `let` stood. The value is
//! a path or an index into a binding array, read only, so naming it at the
//! use is the same program. Native and web both get it (one code path, and
//! the native drift check sees it). A shape it does not know is left as it
//! is, with a warning; `tools/drift/web_check.py shaders` checks the WGSL
//! the browser is given.

use bevy::prelude::*;
use bevy::shader::{Shader, Source};

/// Rewrites each shader as it loads ([module docs](self)).
pub struct ShaderLetsPlugin;

impl Plugin for ShaderLetsPlugin {
    fn build(&self, app: &mut App) {
        // After the asset events are sent (an asset loaded in `PreUpdate`
        // is announced in `PostUpdate`) and before the render world
        // extracts this frame's shaders, so it never sees the original.
        app.add_systems(Last, fix_shaders);
    }
}

fn fix_shaders(mut events: MessageReader<AssetEvent<Shader>>, mut shaders: ResMut<Assets<Shader>>) {
    for e in events.read() {
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = *e else {
            continue;
        };
        let Some(shader) = shaders.get(id) else {
            continue;
        };
        let (text, wesl) = match &shader.source {
            Source::Wesl(s) => (s, true),
            // A preprocessor's `#if` is not a statement attribute: such a
            // file is left alone.
            Source::Wgsl(s) if !s.contains("#if") => (s, false),
            _ => continue,
        };
        match rewrite(text) {
            Ok(None) => {}
            Ok(Some((new, n))) => {
                debug!("{}: {n} texture or sampler lets written out (WebKit)", shader.path);
                if let Some(s) = shaders.get_mut_untracked(id) {
                    s.source = if wesl { Source::Wesl(new.into()) } else { Source::Wgsl(new.into()) };
                }
            }
            Err(why) => warn!("{}: a texture or sampler let left as it is ({why}); Safari will refuse it", shader.path),
        }
    }
}

/// `src` with no `let` holding a texture or a sampler, and how many went;
/// `None` when it has none. An error names a shape this does not rewrite.
pub fn rewrite(src: &str) -> Result<Option<(String, usize)>, String> {
    let mut text = src.to_string();
    let mut gone = 0;
    for _ in 0..1000 {
        match rewrite_one(&text)? {
            Some((t, n)) => {
                text = t;
                gone += n;
            }
            None => return Ok((gone > 0).then_some((text, gone))),
        }
    }
    Err("too many lets".into())
}

/// Whether `src` still binds a texture or a sampler with `let` (as
/// [`rewrite`] judges one).
pub fn has_handle_let(src: &str) -> bool {
    let m = mask(src);
    let locals = local_vars(&m);
    lets(&m).any(|p| parse_let(&m, p).is_some_and(|l| l.handle(&locals)))
}

// ---------------------------------------------------------------------------
// Scanning. All of it runs over a masked copy of the source (comments
// blanked, bytes kept in place) and cuts from the source by position.
// ---------------------------------------------------------------------------

fn mask(src: &str) -> Vec<u8> {
    let b = src.as_bytes();
    let mut m = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                m[i] = b' ';
                i += 1;
            }
        } else if b[i..].starts_with(b"/*") {
            let mut depth = 0;
            while i < b.len() {
                if b[i..].starts_with(b"/*") {
                    depth += 1;
                    m[i] = b' ';
                    m[i + 1] = b' ';
                    i += 2;
                } else if b[i..].starts_with(b"*/") {
                    depth -= 1;
                    m[i] = b' ';
                    m[i + 1] = b' ';
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    if b[i] != b'\n' {
                        m[i] = b' ';
                    }
                    i += 1;
                }
            }
        } else {
            if b[i] >= 0x80 {
                m[i] = b' ';
            }
            i += 1;
        }
    }
    m
}

fn is_id(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

fn skip_ws(m: &[u8], mut i: usize) -> usize {
    while i < m.len() && m[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

/// The identifier starting at `i` (its end), if one does.
fn ident_at(m: &[u8], i: usize) -> Option<usize> {
    if i >= m.len() || !(m[i].is_ascii_alphabetic() || m[i] == b'_') || (i > 0 && is_id(m[i - 1])) {
        return None;
    }
    let mut j = i;
    while j < m.len() && is_id(m[j]) {
        j += 1;
    }
    Some(j)
}

fn word_at(m: &[u8], i: usize, w: &str) -> bool {
    ident_at(m, i).is_some_and(|j| &m[i..j] == w.as_bytes())
}

/// The bracket closing the one at `open` (any of `([{`, counted together).
fn matching(m: &[u8], open: usize) -> Result<usize, String> {
    let mut depth = 0usize;
    for (i, &c) in m.iter().enumerate().skip(open) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            _ => {}
        }
    }
    Err("unbalanced brackets".into())
}

/// Whitespace runs as one space, trimmed.
fn collapse(m: &[u8]) -> String {
    String::from_utf8_lossy(m).split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

/// Every `let` keyword's position.
fn lets(m: &[u8]) -> impl Iterator<Item = usize> + '_ {
    (0..m.len()).filter(|&i| word_at(m, i, "let"))
}

/// The names declared `var` inside a function (not a module's bindings).
fn local_vars(m: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < m.len() {
        match m[i] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ if depth > 0 && word_at(m, i, "var") => {
                let mut j = skip_ws(m, i + 3);
                if m.get(j) == Some(&b'<') {
                    while j < m.len() && m[j] != b'>' {
                        j += 1;
                    }
                    j = skip_ws(m, j + 1);
                }
                if let Some(e) = ident_at(m, j) {
                    out.push(String::from_utf8_lossy(&m[j..e]).into_owned());
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

struct Let {
    name: String,
    ty: String,
    rhs: String,
}

impl Let {
    /// Whether the value is a texture or a sampler: a path to a binding
    /// named so (`pbr_bindings::base_color_texture`, `..._sampler`), or an
    /// index into a binding array of them (`bindless_textures_2d[..]`),
    /// or a declared handle type.
    fn handle(&self, locals: &[String]) -> bool {
        let typed = ["texture", "sampler", "binding_array"].iter().any(|t| self.ty.starts_with(t));
        let Some((head, last, indexed)) = path(&self.rhs) else {
            return typed;
        };
        if !head.contains("::") && locals.iter().any(|v| *v == head) {
            return typed;
        }
        let named = if indexed {
            ["bindless_textures", "bindless_samplers"].iter().any(|p| last.starts_with(p))
                || last.ends_with("_textures")
                || last.ends_with("_samplers")
        } else {
            last.ends_with("texture") || last.ends_with("sampler") || last.ends_with("sampler_")
        };
        typed || named
    }
}

/// `a::b::c` or `a::b::c[..]`: (the path, its last name, indexed).
fn path(rhs: &str) -> Option<(&str, &str, bool)> {
    let (p, indexed) = match rhs.find('[') {
        Some(i) if rhs.ends_with(']') => (&rhs[..i], true),
        Some(_) => return None,
        None => (rhs, false),
    };
    let p = p.trim();
    let parts: Vec<&str> = p.split("::").map(str::trim).collect();
    if parts.iter().any(|s| s.is_empty() || !s.bytes().all(is_id) || s.as_bytes()[0].is_ascii_digit()) {
        return None;
    }
    if indexed && matching(rhs.as_bytes(), rhs.find('[')?).ok()? != rhs.len() - 1 {
        return None;
    }
    Some((p, parts.last()?, indexed))
}

/// The `let` at `p` (`let name [: type] = value;`).
fn parse_let(m: &[u8], p: usize) -> Option<Let> {
    let a = skip_ws(m, p + 3);
    let b = ident_at(m, a)?;
    let mut i = skip_ws(m, b);
    let mut ty = String::new();
    if m.get(i) == Some(&b':') {
        let t = i + 1;
        while i < m.len() && m[i] != b'=' && m[i] != b';' {
            i += 1;
        }
        ty = collapse(&m[t..i]);
    }
    if m.get(i) != Some(&b'=') {
        return None;
    }
    let v = i + 1;
    let mut j = v;
    while j < m.len() && m[j] != b';' {
        if matches!(m[j], b'(' | b'[' | b'{') {
            j = matching(m, j).ok()?;
        }
        j += 1;
    }
    Some(Let { name: String::from_utf8_lossy(&m[a..b]).into_owned(), ty, rhs: collapse(m.get(v..j)?) })
}

#[derive(Clone, PartialEq, Debug)]
enum Attr {
    None,
    If(String),
    Elif(String),
    Else,
}

/// A statement in a block, with its `@if`/`@elif`/`@else`.
struct Item {
    /// Where it starts (its attribute, else its statement).
    start: usize,
    attr: Attr,
    /// Where its statement starts.
    body: usize,
    /// Just past its `;` or its last `}`.
    end: usize,
    compound: bool,
}

/// The statements of the block between `from` and `to` (its `}`).
fn items(m: &[u8], mut i: usize, to: usize) -> Result<Vec<Item>, String> {
    let mut out = Vec::new();
    loop {
        i = skip_ws(m, i);
        if i >= to {
            return Ok(out);
        }
        let start = i;
        let mut attr = Attr::None;
        if m[i] == b'@' {
            if let Some(e) = ident_at(m, i + 1) {
                match &m[i + 1..e] {
                    b"if" | b"elif" => {
                        let p = skip_ws(m, e);
                        if m.get(p) != Some(&b'(') {
                            return Err("an @if with no condition".into());
                        }
                        let q = matching(m, p)?;
                        let c = collapse(&m[p + 1..q]);
                        attr = if &m[i + 1..e] == b"if" { Attr::If(c) } else { Attr::Elif(c) };
                        i = q + 1;
                    }
                    b"else" => {
                        attr = Attr::Else;
                        i = e;
                    }
                    _ => {}
                }
            }
            i = skip_ws(m, i);
        }
        let body = i;
        let mut j = i;
        let mut compound = false;
        loop {
            if j >= to {
                return Err("a statement runs past its block".into());
            }
            match m[j] {
                b'(' | b'[' => j = matching(m, j)? + 1,
                b';' => {
                    j += 1;
                    break;
                }
                b'{' => {
                    compound = true;
                    j = matching(m, j)? + 1;
                    let k = skip_ws(m, j);
                    if word_at(m, k, "else") {
                        j = k + 4;
                        continue;
                    }
                    break;
                }
                b'}' => return Err("an unexpected }".into()),
                _ => j += 1,
            }
        }
        out.push(Item { start, attr, body, end: j, compound });
        i = j;
    }
}

/// The `{` of the block holding `p`.
fn enclosing(m: &[u8], p: usize) -> Option<usize> {
    let mut depth = 0usize;
    for i in (0..p).rev() {
        match m[i] {
            b'}' => depth += 1,
            b'{' if depth == 0 => return Some(i),
            b'{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Uses of `name` between `a` and `b`: identifier tokens not after `.` or `::`.
fn uses(m: &[u8], a: usize, b: usize, name: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = a;
    while i < b {
        if let Some(e) = ident_at(m, i) {
            if &m[i..e] == name.as_bytes() {
                let before = m[a..i].iter().rev().find(|c| !c.is_ascii_whitespace());
                if !matches!(before, Some(b'.') | Some(b':')) {
                    out.push((i, e));
                }
            }
            i = e;
        } else {
            i += 1;
        }
    }
    out
}

/// The names `let`, `var` or `const` declares between `a` and `b`.
fn declared(m: &[u8], a: usize, b: usize) -> Vec<String> {
    let mut out = Vec::new();
    for i in a..b {
        if ["let", "var", "const"].iter().any(|w| word_at(m, i, w)) {
            let mut j = skip_ws(m, ident_at(m, i).unwrap_or(i));
            if m.get(j) == Some(&b'<') {
                while j < b && m[j] != b'>' {
                    j += 1;
                }
                j = skip_ws(m, j + 1);
            }
            if let Some(e) = ident_at(m, j) {
                out.push(String::from_utf8_lossy(&m[j..e]).into_owned());
            }
        }
    }
    out
}

fn identifiers(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match ident_at(b, i) {
            Some(e) => {
                out.push(s[i..e].to_string());
                i = e;
            }
            None => i += 1,
        }
    }
    out
}

/// `src[a..b]` with each use of a name in `map` replaced by its value.
fn substitute(src: &str, m: &[u8], a: usize, b: usize, map: &[(String, String)]) -> String {
    let mut cuts: Vec<(usize, usize, &str)> = Vec::new();
    for (name, value) in map {
        cuts.extend(uses(m, a, b, name).into_iter().map(|(s, e)| (s, e, value.as_str())));
    }
    cuts.sort();
    let mut out = String::new();
    let mut at = a;
    for (s, e, v) in cuts {
        out.push_str(&src[at..s]);
        out.push_str(v);
        at = e;
    }
    out.push_str(&src[at..b]);
    out
}

/// A condition to join with `&&`: bare when it is a name (or `!name`).
fn term(c: &str) -> String {
    let n = c.strip_prefix('!').unwrap_or(c).trim();
    if !n.is_empty() && n.bytes().all(is_id) { c.to_string() } else { format!("({c})") }
}

fn both(c: &str, b: &str) -> String {
    format!("{} && {}", term(c), term(b))
}

/// The leading whitespace of `pos`'s line, if only whitespace comes before
/// it there.
fn indent(src: &str, pos: usize) -> &str {
    let line = src[..pos].rfind('\n').map_or(0, |n| n + 1);
    let lead = &src[line..pos];
    if lead.bytes().all(|c| c == b' ' || c == b'\t') { lead } else { "" }
}

/// The first texture or sampler let (with the lets beside it under the same
/// conditions) taken out.
fn rewrite_one(src: &str) -> Result<Option<(String, usize)>, String> {
    let m = mask(src);
    let locals = local_vars(&m);
    let Some(p) = lets(&m).find(|&p| parse_let(&m, p).is_some_and(|l| l.handle(&locals))) else {
        return Ok(None);
    };
    let at = |why: &str| format!("{why}, line {}", src[..p].matches('\n').count() + 1);
    let open = enclosing(&m, p).ok_or_else(|| at("a let outside a block"))?;
    let close = matching(&m, open)?;
    let its = items(&m, open + 1, close).map_err(|e| at(&e))?;
    let k = its.iter().position(|it| it.body == p).ok_or_else(|| at("a let not a statement of its block"))?;
    // The let's chain (`@if .. @elif .. @else`) starts at it: an earlier
    // member would have been found first.
    if matches!(its[k].attr, Attr::Elif(_) | Attr::Else) {
        return Err(at("a let chained to another statement"));
    }

    // One chain of lets of the one name, under the conditions `conds`.
    let chain = |c: usize| -> Option<(Vec<Attr>, String, Vec<String>, usize)> {
        let mut conds = Vec::new();
        let mut values = Vec::new();
        let mut name = None;
        let mut i = c;
        while i < its.len() && (i == c || matches!(its[i].attr, Attr::Elif(_) | Attr::Else)) {
            let it = &its[i];
            if it.compound || !word_at(&m, it.body, "let") {
                return None;
            }
            let l = parse_let(&m, it.body)?;
            if !l.handle(&locals) || name.as_ref().is_some_and(|n| *n != l.name) {
                return None;
            }
            name = Some(l.name);
            conds.push(it.attr.clone());
            values.push(l.rhs);
            i += 1;
        }
        let complete = match conds.as_slice() {
            [Attr::None] => true,
            [Attr::If(_), mid @ .., Attr::Else] => mid.iter().all(|a| matches!(a, Attr::Elif(_))),
            _ => false,
        };
        complete.then(|| (conds, name.unwrap_or_default(), values, i))
    };
    let (conds, name, values, mut next) = chain(k).ok_or_else(|| at("a let in a chain this cannot rewrite"))?;
    // Each variant: its condition and the names' values under it.
    let mut variants: Vec<(Attr, Vec<(String, String)>)> =
        conds.iter().cloned().zip(values.into_iter().map(|v| vec![(name.clone(), v)])).collect();
    while let Some((c2, n2, v2, after)) = (next < its.len()).then(|| chain(next)).flatten() {
        if c2 != conds || variants[0].1.iter().any(|(n, _)| *n == n2) {
            break;
        }
        for (var, v) in variants.iter_mut().zip(v2) {
            var.1.push((n2.clone(), v));
        }
        next = after;
    }
    let names: Vec<String> = variants[0].1.iter().map(|(n, _)| n.clone()).collect();
    let value_ids: Vec<String> = variants.iter().flat_map(|v| v.1.iter().flat_map(|(_, x)| identifiers(x))).collect();

    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    // The lets go, with their lines when they stand alone on them.
    let (g0, g1) = (its[k].start, its[next - 1].end);
    let line0 = src[..g0].rfind('\n').map_or(0, |n| n + 1);
    let rest = src[g1..].find('\n').map_or(src.len(), |n| g1 + n + 1);
    let whole = src[line0..g0].trim().is_empty() && src[g1..rest].trim().is_empty();
    edits.push(if whole { (line0, rest, String::new()) } else { (g0, g1, String::new()) });

    for it in &its[next..] {
        let decl = declared(&m, it.body, it.end);
        if decl.iter().any(|d| names.contains(d) || (it.compound && value_ids.contains(d))) {
            return Err(at("a name the let's value needs is declared again after it"));
        }
        if !names.iter().any(|n| !uses(&m, it.body, it.end, n).is_empty()) {
            continue;
        }
        if variants.len() == 1 {
            edits.push((it.body, it.end, substitute(src, &m, it.body, it.end, &variants[0].1)));
            continue;
        }
        if it.compound {
            return Err(at("a let with variants used in a compound statement"));
        }
        let pad = indent(src, it.start);
        let mut out = Vec::new();
        for (i, (cond, map)) in variants.iter().enumerate() {
            let b = match cond {
                Attr::If(b) | Attr::Elif(b) => Some(b.as_str()),
                _ => None,
            };
            let attr = match (&it.attr, b) {
                (Attr::None, Some(b)) if i == 0 => format!("@if({b})"),
                (Attr::None, Some(b)) | (Attr::Else, Some(b)) => format!("@elif({b})"),
                (Attr::None | Attr::Else, None) => "@else".into(),
                (Attr::If(c), Some(b)) if i == 0 => format!("@if({})", both(c, b)),
                (Attr::If(c) | Attr::Elif(c), Some(b)) => format!("@elif({})", both(c, b)),
                (Attr::If(c) | Attr::Elif(c), None) => format!("@elif({c})"),
            };
            out.push(format!("{attr}\n{pad}{}", substitute(src, &m, it.body, it.end, map)));
        }
        edits.push((it.start, it.end, out.join(&format!("\n{pad}"))));
    }

    edits.sort_by_key(|e| e.0);
    let mut text = String::with_capacity(src.len() + 1024);
    let mut at_ = 0;
    for (s, e, t) in edits {
        text.push_str(&src[at_..s]);
        text.push_str(&t);
        at_ = e;
    }
    text.push_str(&src[at_..]);
    Ok(Some((text, names.len() * conds.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bevy's shape (pbr_fragment.wesl): a texture and a sampler under
    /// `@if(BINDLESS)`/`@else`, used by a statement under
    /// `@if(MESHLET)`/`@else`.
    const BEVY_SHAPE: &str = "
@group(2) @binding(0) var base_color_texture: texture_2d<f32>;
@group(2) @binding(1) var base_color_sampler: sampler;
@group(2) @binding(2) var bindless_textures_2d: binding_array<texture_2d<f32>, 16>;
@group(2) @binding(3) var bindless_samplers_filtering: binding_array<sampler, 16>;
@group(2) @binding(4) var<storage> material_indices: array<u32>;

fn shade(uv: vec2<f32>, slot: u32) -> vec4<f32> {
    var color = vec4(1.0);
    if (slot != 7u) {
        // The base colour.
        @if(BINDLESS)
        let texture = bindless_textures_2d[
            material_indices[slot]
        ];
        @else
        let texture = base_color_texture;
        @if(BINDLESS)
        let sampler_ = bindless_samplers_filtering[material_indices[slot]];
        @else
        let sampler_ = base_color_sampler;
        let coords = uv;
        @if(MESHLET)
        color *= textureSampleGrad(texture, sampler_, coords, vec2(0.0), vec2(0.0));
        @else
        color *= textureSampleBias(texture, sampler_, coords, 0.0);
        let size = textureDimensions(texture);
        color.x += f32(size.x);
    }
    return color;
}
";

    #[test]
    fn bevy_shape_is_written_out_under_each_condition() {
        let (out, n) = rewrite(BEVY_SHAPE).unwrap().unwrap();
        assert_eq!(n, 4);
        assert!(!has_handle_let(&out), "{out}");
        assert!(has_handle_let(BEVY_SHAPE));
        let want = "
        let coords = uv;
        @if(MESHLET && BINDLESS)
        color *= textureSampleGrad(bindless_textures_2d[ material_indices[slot] ], bindless_samplers_filtering[material_indices[slot]], coords, vec2(0.0), vec2(0.0));
        @elif(MESHLET)
        color *= textureSampleGrad(base_color_texture, base_color_sampler, coords, vec2(0.0), vec2(0.0));
        @elif(BINDLESS)
        color *= textureSampleBias(bindless_textures_2d[ material_indices[slot] ], bindless_samplers_filtering[material_indices[slot]], coords, 0.0);
        @else
        color *= textureSampleBias(base_color_texture, base_color_sampler, coords, 0.0);
        @if(BINDLESS)
        let size = textureDimensions(bindless_textures_2d[ material_indices[slot] ]);
        @else
        let size = textureDimensions(base_color_texture);
        color.x += f32(size.x);";
        assert!(out.contains(want), "{out}");
        assert!(out.contains("        // The base colour.\n        let coords = uv;"), "{out}");
    }

    /// The rewrite and conditional compilation commute: for every set of
    /// shader defs, compiling the rewritten source gives what compiling the
    /// original gives with its (now unconditional) lets written out.
    #[test]
    fn same_program_under_every_set_of_defs() {
        for (bindless, meshlet) in [(false, false), (false, true), (true, false), (true, true)] {
            let compile = |src: &str| {
                let path = wesl::syntax::ModulePath::new(wesl::syntax::PathOrigin::Absolute, vec!["main".into()]);
                let mut r = wesl::resolver::VirtualResolver::new();
                r.add_module(path.clone(), src.to_string().into());
                let mut o = wesl::CompileOptions { visibility: false, strip: false, ..Default::default() };
                o.features.flags.insert("BINDLESS".into(), bindless.into());
                o.features.flags.insert("MESHLET".into(), meshlet.into());
                wesl::compile(&path, &o, &r).unwrap_or_else(|e| panic!("{e}\n{src}")).to_string()
            };
            let flat = |s: &str| s.split_ascii_whitespace().collect::<String>();
            let rewritten = rewrite(BEVY_SHAPE).unwrap().unwrap().0;
            let plain = compile(BEVY_SHAPE);
            let expected = match rewrite(&plain).unwrap() {
                Some((t, _)) => flat(&t),
                None => panic!("no lets after compiling:\n{plain}"),
            };
            let got = compile(&rewritten);
            assert!(!has_handle_let(&got));
            let got = flat(&got);
            assert_eq!(got, expected, "BINDLESS {bindless} MESHLET {meshlet}");
        }
    }

    /// The plugin rewrites a shader as it is added, before the frame ends
    /// (the render world extracts after `Last`).
    #[test]
    fn the_plugin_rewrites_an_added_shader_in_its_frame() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Shader>()
            .add_plugins(ShaderLetsPlugin);
        let handle = app.world_mut().resource_mut::<Assets<Shader>>().add(Shader::from_wesl(BEVY_SHAPE, "t.wesl"));
        app.update();
        let s = app.world().resource::<Assets<Shader>>().get(&handle).unwrap();
        assert!(matches!(s.source, Source::Wesl(_)));
        assert!(!has_handle_let(s.source.as_str()), "{}", s.source.as_str());
        assert_eq!(s.source.as_str(), rewrite(BEVY_SHAPE).unwrap().unwrap().0);
    }

    #[test]
    fn plain_lets_and_comments_are_left() {
        let src = "fn f(t: texture_2d<f32>) -> f32 {\n    // let texture = base_color_texture;\n    let texture_size = vec2(1.0);\n    let x = a.base_color_texture;\n    return 1.0;\n}\n";
        assert!(rewrite(src).unwrap().is_none());
    }

    #[test]
    fn a_local_var_is_not_a_binding() {
        let src = "fn f() -> f32 {\n    var my_texture = 1.0;\n    let t = my_texture;\n    my_texture = 2.0;\n    return t;\n}\n";
        assert!(rewrite(src).unwrap().is_none());
    }

    #[test]
    fn an_unconditional_let_is_substituted_in_nested_blocks() {
        let src = "fn f(uv: vec2<f32>) -> vec4<f32> {\n    let t = pbr_bindings::x_texture;\n    let s = pbr_bindings::x_sampler;\n    if (uv.x > 0.5) {\n        return textureSample(t, s, uv);\n    }\n    return vec4(0.0);\n}\n";
        let (out, n) = rewrite(src).unwrap().unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            out,
            "fn f(uv: vec2<f32>) -> vec4<f32> {\n    if (uv.x > 0.5) {\n        return textureSample(pbr_bindings::x_texture, pbr_bindings::x_sampler, uv);\n    }\n    return vec4(0.0);\n}\n"
        );
    }

    #[test]
    fn a_shape_it_does_not_know_is_an_error() {
        // Variants used in a compound statement.
        let src = "fn f(uv: vec2<f32>) -> vec4<f32> {\n@if(B)\n    let t = a_texture;\n@else\n    let t = b_texture;\n    if (uv.x > 0.5) {\n        return textureSample(t, s, uv);\n    }\n    return vec4(0.0);\n}\n";
        assert!(rewrite(src).is_err());
    }
}
