//! Where the untracked data lives: the recordings (`captures/`) and the game
//! folder. They exist only in the main checkout, so a worktree finds them
//! through its `.git` file. One lookup, used by every test and example.
//!
//! Order for each: the environment variable (`KSPS_CAPTURES`, `KSPS_GAME`), the
//! workspace's own copy if present, the main checkout's copy (parsed from the
//! worktree's `.git` file), else the workspace default (which may not exist).
//!
//! `KSPS_REQUIRE_DATA=1` turns every skip into a failure ([`skip`]).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

const CAPTURES: &str = "captures";
const GAME: &str = "Kelly Slater's Pro Surfer";

/// The workspace root this crate was built in.
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The main checkout a worktree belongs to, from the `.git` file's
/// `gitdir: <main>/.git/worktrees/<name>`. `None` in the main checkout itself
/// (where `.git` is a directory) or when there is no `.git`.
pub fn main_checkout(ws: &Path) -> Option<PathBuf> {
    let text = read_text(&ws.join(".git"))?;
    let gitdir = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    let gitdir = ws.join(gitdir); // absolute stays absolute
    let worktrees = gitdir.parent()?;
    if worktrees.file_name()? != "worktrees" {
        return None;
    }
    let dot_git = worktrees.parent()?;
    Some(dot_git.parent()?.to_path_buf())
}

/// A text file's contents (a capture log, the `.git` file), `None` when it
/// cannot be read. The one text read for tests and examples.
pub fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// The lookup order, on explicit inputs.
pub fn resolve(env: Option<OsString>, ws: &Path, rel: &str, main: Option<&Path>) -> PathBuf {
    if let Some(p) = env.filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let here = ws.join(rel);
    if here.exists() {
        return here;
    }
    if let Some(m) = main {
        let there = m.join(rel);
        if there.exists() {
            return there;
        }
    }
    here
}

fn lookup(var: &str, rel: &str) -> PathBuf {
    let ws = workspace_root();
    let main = main_checkout(&ws);
    resolve(std::env::var_os(var), &ws, rel, main.as_deref())
}

/// The `captures` directory (`KSPS_CAPTURES`).
pub fn captures() -> PathBuf {
    lookup("KSPS_CAPTURES", CAPTURES)
}

/// The recordings directory, `captures/compare/snap`.
pub fn snap_dir() -> PathBuf {
    captures().join("compare/snap")
}

/// The game folder (`KSPS_GAME`), if it exists.
pub fn game() -> Option<PathBuf> {
    Some(lookup("KSPS_GAME", GAME)).filter(|p| p.exists())
}

/// True when `KSPS_REQUIRE_DATA=1`: a missing input is a failure, not a skip.
pub fn require_data() -> bool {
    std::env::var_os("KSPS_REQUIRE_DATA").is_some_and(|v| v == "1")
}

/// Report that data is missing. Prints `SKIP: why`, or panics when
/// `KSPS_REQUIRE_DATA=1`. Callers `return` after it.
pub fn skip(why: &str) {
    skip_with(require_data(), why);
}

/// [`skip`] with the requirement given.
pub fn skip_with(require: bool, why: &str) {
    if require {
        panic!("KSPS_REQUIRE_DATA=1 but data is missing: {why}");
    }
    eprintln!("SKIP: {why}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ksps-testdata-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn env_wins_over_everything() {
        let ws = tmp("env");
        fs::create_dir_all(ws.join("captures")).unwrap();
        let got = resolve(Some("/elsewhere".into()), &ws, "captures", None);
        assert_eq!(got, PathBuf::from("/elsewhere"));
    }

    #[test]
    fn empty_env_is_ignored() {
        let ws = tmp("emptyenv");
        fs::create_dir_all(ws.join("captures")).unwrap();
        assert_eq!(resolve(Some("".into()), &ws, "captures", None), ws.join("captures"));
    }

    #[test]
    fn workspace_copy_before_main_checkout() {
        let ws = tmp("ws");
        let main = tmp("ws-main");
        fs::create_dir_all(ws.join("captures")).unwrap();
        fs::create_dir_all(main.join("captures")).unwrap();
        assert_eq!(resolve(None, &ws, "captures", Some(&main)), ws.join("captures"));
    }

    #[test]
    fn worktree_finds_the_main_checkouts_captures() {
        let main = tmp("wt-main");
        let ws = tmp("wt-ws");
        fs::create_dir_all(main.join("captures/compare/snap")).unwrap();
        fs::create_dir_all(main.join(".git/worktrees/lane")).unwrap();
        let gd = main.join(".git/worktrees/lane");
        fs::write(ws.join(".git"), format!("gitdir: {}\n", gd.display())).unwrap();
        assert_eq!(main_checkout(&ws).as_deref(), Some(main.as_path()));
        let got = resolve(None, &ws, "captures", main_checkout(&ws).as_deref());
        assert_eq!(got, main.join("captures"));
    }

    #[test]
    fn main_checkout_is_none_where_git_is_a_directory() {
        let ws = tmp("plain");
        fs::create_dir_all(ws.join(".git")).unwrap();
        assert_eq!(main_checkout(&ws), None);
    }

    #[test]
    fn default_when_nothing_exists() {
        let ws = tmp("none");
        assert_eq!(resolve(None, &ws, "captures", None), ws.join("captures"));
    }

    #[test]
    #[should_panic(expected = "KSPS_REQUIRE_DATA")]
    fn required_data_missing_fails() {
        skip_with(true, "no game install");
    }

    #[test]
    fn data_missing_skips_when_not_required() {
        skip_with(false, "no game install");
    }
}
