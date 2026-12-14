//! Which beaches to prepare while the menu is open, and which to drop: pure.

/// How many beaches are prepared (or being prepared) at once.
pub const CAP: usize = 3;

/// The rows to have ready, nearest first: the highlighted row, then its
/// neighbours below and above (wrapping), then further out, never the beach
/// on screen, at most `cap`.
pub fn wanted(len: usize, cursor: usize, current: Option<usize>, cap: usize) -> Vec<usize> {
    let mut out = Vec::new();
    if len == 0 {
        return out;
    }
    let cursor = cursor % len;
    let push = |i: usize, out: &mut Vec<usize>| {
        if Some(i) != current && !out.contains(&i) && out.len() < cap {
            out.push(i);
        }
    };
    push(cursor, &mut out);
    for d in 1..len {
        push((cursor + d) % len, &mut out);
        push((cursor + len - d % len) % len, &mut out);
        if out.len() >= cap {
            break;
        }
    }
    out
}

/// The held rows to drop: those no longer wanted.
pub fn evict(held: &[usize], wanted: &[usize]) -> Vec<usize> {
    held.iter().copied().filter(|h| !wanted.contains(h)).collect()
}

/// The wanted rows not yet held, to start.
pub fn start(held: &[usize], wanted: &[usize]) -> Vec<usize> {
    wanted.iter().copied().filter(|w| !held.contains(w)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highlighted_row_and_its_neighbours_wrapping() {
        assert_eq!(wanted(10, 4, None, 3), vec![4, 5, 3]);
        assert_eq!(wanted(10, 0, None, 3), vec![0, 1, 9]);
        assert_eq!(wanted(10, 9, None, 3), vec![9, 0, 8]);
    }

    #[test]
    fn the_beach_on_screen_is_never_prepared() {
        // On the current beach: its two neighbours only... then the next out.
        assert_eq!(wanted(10, 4, Some(4), 3), vec![5, 3, 6]);
        // Next to it: the current one is skipped and the next one taken.
        assert_eq!(wanted(10, 5, Some(4), 3), vec![5, 6, 7]);
    }

    #[test]
    fn small_lists_and_the_cap() {
        assert_eq!(wanted(0, 0, None, 3), Vec::<usize>::new());
        assert_eq!(wanted(1, 0, Some(0), 3), Vec::<usize>::new());
        assert_eq!(wanted(2, 0, Some(0), 3), vec![1]);
        assert_eq!(wanted(3, 1, None, 3), vec![1, 2, 0]);
        assert_eq!(wanted(25, 12, None, 1), vec![12]);
        assert!(wanted(25, 12, Some(3), CAP).len() <= CAP);
    }

    #[test]
    fn moving_the_cursor_evicts_what_fell_out_and_starts_what_came_in() {
        let held = wanted(10, 4, None, 3); // 4 5 3
        let next = wanted(10, 5, None, 3); // 5 6 4
        assert_eq!(evict(&held, &next), vec![3]);
        assert_eq!(start(&held, &next), vec![6]);
        // Resuming wants nothing: everything goes.
        assert_eq!(evict(&next, &[]), next);
    }
}
