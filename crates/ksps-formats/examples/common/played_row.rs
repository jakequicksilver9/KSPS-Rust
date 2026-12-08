//! The wave row whose tables the game ran, per recorded row word (AIRFIX.md
//! (e)). Shared by `stepcheck` and `handover` (`#[path]` include; not an
//! example of its own).
//!
//! Some recordings carry a row word (the 9th wave global, `wave.raw[32]`)
//! that is not the row whose tables the game had loaded: the live tools'
//! write-back of a start record restores the word but not the tables
//! (`plan6_land_seb_*`, the `plan7_face_*` files). The check examples load
//! the step's `WaveSetup` from that word, so those records run on the wrong
//! tables.
//!
//! The rule, as `engine::air::tests::played_row`: every 25th record (per
//! row word) with a solved query (`0xcf9`) is queried cold at its query
//! point (`0xcfc`) on each row's tables; a row reproduces the record when
//! its `surface_point` (`0xdf4`) x and y agree to 1e-4. The word maps to
//! another row only when that row reproduces strictly more sampled records
//! than the word's own row (ties keep the word), so a recording whose word
//! is right is scored as before. Reads record N's own fields only (the
//! surface point the game solved before the record was taken); no record
//! N+1 read.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use ksps_formats::engine::{WaveSetup, frame_from, query};
use ksps_formats::snapshot;

/// The row word of a record's wave globals.
pub fn row_word(raw: &[u8]) -> u32 {
    u32::from_le_bytes(raw[32..36].try_into().unwrap())
}

/// Per row word in the file: the played row, and the sampled hits per row
/// (rows 0..8, `None` where the row does not load).
pub struct RowMap {
    pub map: HashMap<u32, u32>,
    pub hits: BTreeMap<u32, [usize; 8]>,
}

impl RowMap {
    /// The row whose tables to load for a record carrying `word`.
    pub fn row(&self, word: u32) -> u32 {
        self.map.get(&word).copied().unwrap_or(word)
    }

    /// One line per row word: `word w -> row r (hits ...)`, overrides only.
    pub fn describe(&self) -> String {
        self.hits
            .iter()
            .filter(|(w, _)| self.row(**w) != **w)
            .map(|(w, h)| format!("word {w} -> row {} (hits per row {:?})", self.row(*w), h))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

pub fn played_rows(game: &Path, beach: &str, file: &Path) -> RowMap {
    let f32_at = |b: &[u8], o: usize| f32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let v3 = |b: &[u8], o: usize| [f32_at(b, o), f32_at(b, o + 4), f32_at(b, o + 8)];
    let setups: Vec<(u32, WaveSetup)> =
        (0..8u32).filter_map(|r| Some((r, WaveSetup::load(game, beach, r).ok()?))).collect();
    let mut hits: BTreeMap<u32, [usize; 8]> = BTreeMap::new();
    let mut seen: HashMap<u32, usize> = HashMap::new();
    let Ok((header, records)) = snapshot::open(file) else {
        return RowMap { map: HashMap::new(), hits };
    };
    for r in records {
        let Some(f) = frame_from(&header, &r) else { continue };
        let word = row_word(&f.wave.raw);
        let n = seen.entry(word).or_default();
        *n += 1;
        if (*n - 1) % 25 != 0 {
            continue;
        }
        let pr = &f.rider.raw_player;
        if f.wave.extra.is_none() || pr.len() < 0xe00 || pr[0xcf9] == 0 {
            continue;
        }
        let sp = v3(pr, 0xdf4);
        let h = hits.entry(word).or_insert([0; 8]);
        for (row, setup) in &setups {
            let hit = query(setup, &f.wave, v3(pr, 0xcfc));
            if (hit.surface_point[1] - sp[1]).abs() < 1e-4 && (hit.surface_point[0] - sp[0]).abs() < 1e-4 {
                h[*row as usize] += 1;
            }
        }
    }
    // FITTED: the played row is chosen by fit, not read. The game keeps no
    // field naming the row whose tables it loaded, and the live tools'
    // write-back restores the row word without those tables, so the row is
    // the one whose cold query reproduces the most of the recorded surface
    // points (every 25th solved record, x and y within 1e-4; strictly more
    // hits than the word's own row, ties keep the word). It fits the
    // recordings' own surface points, which is why it is a check-side fix
    // only: play has no recording and always uses the row word.
    let mut map = HashMap::new();
    for (&word, h) in &hits {
        let own = h.get(word as usize).copied().unwrap_or(0);
        let best = (0..8u32).max_by_key(|&r| (h[r as usize], std::cmp::Reverse(r))).unwrap();
        if h[best as usize] > own {
            map.insert(word, best);
        }
    }
    RowMap { map, hits }
}
