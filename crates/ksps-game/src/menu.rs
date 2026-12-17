//! The beach list and the menu's cursor: pure, so it can be tested without a
//! window.

use std::path::{Path, PathBuf};

/// One beach the menu offers.
#[derive(Clone, Debug, PartialEq)]
pub struct BeachEntry {
    /// The `.BEACH` id (`BEACHDATA.DAT` column 0), or the stash stem when the
    /// table has no row for it.
    pub id: String,
    /// What the menu shows: the table's display name (column 1), else the id.
    pub name: String,
    /// The beach's stash.
    pub stash: PathBuf,
}

/// The beaches to offer, from the data itself: every `BEACHES/*.ST2`, in the
/// order of `BEACHDATA.DAT`'s rows (`rows` gives each row's stash stem, id and
/// display name), then any stash the table does not name, by file name.
pub fn entries(rows: &[(String, String, String)], stashes: &[PathBuf]) -> Vec<BeachEntry> {
    let stem = |p: &Path| {
        p.file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase())
    };
    let mut out = Vec::new();
    let mut used = vec![false; stashes.len()];
    for (row_stash, id, name) in rows {
        let Some(i) = stashes
            .iter()
            .enumerate()
            .position(|(i, p)| !used[i] && stem(p).eq_ignore_ascii_case(row_stash.trim()))
        else {
            continue;
        };
        used[i] = true;
        let id = id.trim().to_string();
        let name = name.trim();
        out.push(BeachEntry {
            name: if name.is_empty() { id.clone() } else { name.to_string() },
            id,
            stash: stashes[i].clone(),
        });
    }
    let mut rest: Vec<&PathBuf> = stashes
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .map(|(_, p)| p)
        .collect();
    rest.sort();
    for p in rest {
        out.push(BeachEntry {
            id: stem(p),
            name: stem(p),
            stash: p.clone(),
        });
    }
    out
}

/// A row above the beaches: Resume and Controls (touch mode) and Exit
/// fullscreen (while fullscreen), in that order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Resume,
    /// What the touch controls do ([`crate::touch::CONTROLS`]).
    Controls,
    ExitFullscreen,
}

impl Extra {
    pub fn label(self) -> &'static str {
        match self {
            Extra::Resume => "Resume",
            Extra::Controls => "Controls",
            Extra::ExitFullscreen => "Exit fullscreen",
        }
    }
}

/// The menu: the list, the highlighted row and the beach being ridden.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub entries: Vec<BeachEntry>,
    pub cursor: usize,
    /// The row of the beach on screen, when it is one of the entries.
    pub current: Option<usize>,
    /// The highlight is on this row above the beaches (else on `cursor`).
    pub focus: Option<Extra>,
}

impl Menu {
    /// A menu over `entries`, the cursor on the beach whose stash is
    /// `current` (or the first row).
    pub fn new(entries: Vec<BeachEntry>, current: &Path) -> Menu {
        let current = entries.iter().position(|e| same_file(&e.stash, current));
        Menu {
            cursor: current.unwrap_or(0),
            entries,
            current,
            focus: None,
        }
    }

    /// Move the cursor up one row, wrapping.
    pub fn up(&mut self) {
        let n = self.entries.len();
        if n > 0 {
            self.cursor = (self.cursor + n - 1) % n;
        }
    }

    /// Move the cursor down one row, wrapping.
    pub fn down(&mut self) {
        let n = self.entries.len();
        if n > 0 {
            self.cursor = (self.cursor + 1) % n;
        }
    }

    /// The highlighted entry.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn highlighted(&self) -> Option<&BeachEntry> {
        self.entries.get(self.cursor)
    }

    /// Up one row over `extras` (shown above the beaches) and the beaches,
    /// wrapping. With no extras, [`Menu::up`].
    pub fn up_with(&mut self, extras: &[Extra]) {
        self.drop_hidden_focus(extras);
        let n = self.entries.len();
        match self.focus {
            Some(e) => {
                let i = extras.iter().position(|x| *x == e).unwrap_or(0);
                if i > 0 {
                    self.focus = Some(extras[i - 1]);
                } else if n > 0 {
                    self.focus = None;
                    self.cursor = n - 1;
                }
            }
            None if self.cursor == 0 && !extras.is_empty() => self.focus = extras.last().copied(),
            None => self.up(),
        }
    }

    /// Down one row over `extras` and the beaches, wrapping.
    pub fn down_with(&mut self, extras: &[Extra]) {
        self.drop_hidden_focus(extras);
        let n = self.entries.len();
        match self.focus {
            Some(e) => {
                let i = extras.iter().position(|x| *x == e).unwrap_or(0);
                if i + 1 < extras.len() {
                    self.focus = Some(extras[i + 1]);
                } else if n > 0 {
                    self.focus = None;
                    self.cursor = 0;
                }
            }
            None if n > 0 && self.cursor + 1 == n && !extras.is_empty() => self.focus = extras.first().copied(),
            None => self.down(),
        }
    }

    /// A focus on a row no longer shown goes back to the beaches.
    pub fn drop_hidden_focus(&mut self, extras: &[Extra]) {
        if self.focus.is_some_and(|f| !extras.contains(&f)) {
            self.focus = None;
        }
    }

    /// Put the cursor back on the beach on screen (the menu opens there).
    pub fn reset_cursor(&mut self) {
        self.focus = None;
        if let Some(c) = self.current {
            self.cursor = c;
        }
    }
}

/// Whether two paths name the same file, ignoring case and separators (the
/// game's paths are DOS paths).
pub fn same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .replace('\\', "/")
            .to_ascii_uppercase()
    };
    norm(a) == norm(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<(String, String, String)> {
        [("BETA", "B_ID", "Beta Point"), ("ALPHA", "A_ID", "Alpha Bay"), ("GONE", "G", "Gone")]
            .iter()
            .map(|(s, i, n)| (s.to_string(), i.to_string(), n.to_string()))
            .collect()
    }

    fn stashes() -> Vec<PathBuf> {
        ["d/BEACHES/ALPHA.ST2", "d/BEACHES/BETA.ST2", "d/BEACHES/EXTRA.ST2"]
            .iter()
            .map(PathBuf::from)
            .collect()
    }

    #[test]
    fn entries_follow_the_table_then_the_unnamed_stashes() {
        let e = entries(&rows(), &stashes());
        let names: Vec<&str> = e.iter().map(|e| e.name.as_str()).collect();
        // Table order; a row whose stash is missing is left out; a stash the
        // table does not name is offered under its stem.
        assert_eq!(names, ["Beta Point", "Alpha Bay", "EXTRA"]);
        assert_eq!(e[0].id, "B_ID");
        assert_eq!(e[0].stash, PathBuf::from("d/BEACHES/BETA.ST2"));
    }

    #[test]
    fn the_cursor_wraps_both_ways_and_starts_on_the_current_beach() {
        let mut m = Menu::new(entries(&rows(), &stashes()), Path::new("d\\beaches\\alpha.st2"));
        assert_eq!(m.current, Some(1));
        assert_eq!(m.cursor, 1);
        m.down();
        assert_eq!(m.cursor, 2);
        m.down();
        assert_eq!(m.cursor, 0);
        m.up();
        assert_eq!(m.cursor, 2);
        assert_eq!(m.highlighted().unwrap().name, "EXTRA");
        m.reset_cursor();
        assert_eq!(m.cursor, 1);
        let mut empty = Menu::default();
        empty.up();
        empty.down();
        assert!(empty.highlighted().is_none());
    }

    #[test]
    fn the_extras_sit_above_the_beaches() {
        let mut m = Menu::new(entries(&rows(), &stashes()), Path::new("d/BEACHES/BETA.ST2"));
        let ex = [Extra::Resume, Extra::ExitFullscreen];
        assert_eq!(m.cursor, 0);
        // With none, the old wrap.
        m.up_with(&[]);
        assert_eq!((m.cursor, m.focus), (2, None));
        m.down_with(&[]);
        assert_eq!((m.cursor, m.focus), (0, None));
        m.up_with(&ex);
        assert_eq!(m.focus, Some(Extra::ExitFullscreen));
        m.up_with(&ex);
        assert_eq!(m.focus, Some(Extra::Resume));
        m.up_with(&ex);
        assert_eq!((m.cursor, m.focus), (2, None));
        m.down_with(&ex);
        assert_eq!(m.focus, Some(Extra::Resume));
        m.down_with(&ex);
        m.down_with(&ex);
        assert_eq!((m.cursor, m.focus), (0, None));
        // A row that went away (touch mode off) lets the highlight go.
        m.focus = Some(Extra::Resume);
        m.down_with(&[Extra::ExitFullscreen]);
        assert_eq!((m.cursor, m.focus), (1, None));
        m.focus = Some(Extra::Resume);
        m.reset_cursor();
        assert_eq!(m.focus, None);
    }
}
