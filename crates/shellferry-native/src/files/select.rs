//! Filtering, ordering and selection of the listed files.

use std::collections::HashSet;

use shellferry_core::models::FileEntry;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Size,
    Modified,
}

/// Indices of the entries that match every word of `filter`: folders first, then by `key`.
pub fn visible(entries: &[FileEntry], filter: &str, key: SortKey, ascending: bool) -> Vec<usize> {
    let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
    let names: Vec<String> = entries.iter().map(|e| e.name.to_lowercase()).collect();
    let mut order: Vec<usize> = (0..entries.len())
        .filter(|&i| words.iter().all(|w| names[i].contains(w)))
        .collect();
    order.sort_by(|&a, &b| {
        let (x, y) = (&entries[a], &entries[b]);
        y.is_dir.cmp(&x.is_dir).then_with(|| {
            let found = match key {
                SortKey::Name => names[a].cmp(&names[b]),
                SortKey::Size => x.size.cmp(&y.size),
                SortKey::Modified => x.modified.cmp(&y.modified),
            };
            if ascending {
                found
            } else {
                found.reverse()
            }
        })
    });
    order
}

#[derive(Clone, Default)]
pub struct Selection {
    /// In the order they were selected.
    pub paths: Vec<String>,
    /// Where a range starts.
    pub anchor: Option<String>,
    /// The row the arrow keys move.
    pub cursor: Option<String>,
}

fn range<'a>(order: &[&'a str], from: &str, to: &'a str) -> Vec<String> {
    let at = |path: &str| order.iter().position(|p| *p == path);
    match (at(from), at(to)) {
        (Some(a), Some(b)) => order[a.min(b)..=a.max(b)]
            .iter()
            .map(|p| p.to_string())
            .collect(),
        _ => vec![to.to_string()],
    }
}

impl Selection {
    pub fn only(&mut self, path: &str) {
        self.paths = vec![path.to_string()];
        self.anchor = Some(path.to_string());
        self.cursor = Some(path.to_string());
    }

    /// Plain = one, ctrl = toggle, shift = range from the anchor, ctrl+shift = add the range.
    pub fn click(&mut self, order: &[&str], path: &str, ctrl: bool, shift: bool) {
        if shift {
            let from = self
                .anchor
                .clone()
                .filter(|a| order.contains(&a.as_str()))
                .unwrap_or_else(|| path.to_string());
            let found = range(order, &from, path);
            if ctrl {
                let have: HashSet<&String> = self.paths.iter().collect();
                let new: Vec<String> = found.into_iter().filter(|p| !have.contains(p)).collect();
                self.paths.extend(new);
            } else {
                self.paths = found;
            }
            self.anchor = Some(from);
        } else if ctrl {
            match self.paths.iter().position(|p| p == path) {
                Some(at) => {
                    self.paths.remove(at);
                }
                None => self.paths.push(path.to_string()),
            }
            self.anchor = Some(path.to_string());
        } else {
            return self.only(path);
        }
        self.cursor = Some(path.to_string());
    }

    /// Position of the cursor row in `order`, falling back to the first selected one.
    pub fn cursor_index(&self, order: &[&str]) -> Option<usize> {
        self.cursor
            .as_deref()
            .and_then(|c| order.iter().position(|p| *p == c))
            .or_else(|| {
                let selected: HashSet<&str> = self.paths.iter().map(String::as_str).collect();
                order.iter().position(|p| selected.contains(p))
            })
    }

    /// Arrow keys: moves the cursor by `step`, extending the range with shift.
    pub fn step(&mut self, order: &[&str], step: isize, shift: bool) -> Option<usize> {
        let last = order.len().checked_sub(1)?;
        let current = self.cursor_index(order);
        let next = current.map_or(0, |i| i.saturating_add_signed(step).min(last));
        let path = order[next];
        if shift {
            let from = order[current.unwrap_or(0)];
            let anchor = self
                .anchor
                .clone()
                .filter(|a| order.contains(&a.as_str()))
                .unwrap_or_else(|| from.to_string());
            self.paths = range(order, &anchor, path);
            self.anchor = Some(anchor);
            self.cursor = Some(path.to_string());
        } else {
            self.only(path);
        }
        Some(next)
    }

    /// Drops what is not in `listed`, so batch actions never touch unseen files.
    pub fn retain<'a>(&mut self, listed: impl Iterator<Item = &'a str>) {
        if self.paths.is_empty() {
            return;
        }
        let listed: HashSet<&str> = listed.collect();
        self.paths.retain(|p| listed.contains(p.as_str()));
    }
}

/// The first name starting with what was typed. A new single letter looks past the cursor.
pub fn type_ahead(names: &[&str], typed: &str, cursor: Option<usize>) -> Option<usize> {
    let typed = typed.to_lowercase();
    let start = match cursor {
        Some(at) if typed.chars().count() == 1 => at + 1,
        Some(at) => at,
        None => 0,
    };
    (0..names.len())
        .map(|i| (start + i) % names.len())
        .find(|&i| names[i].to_lowercase().starts_with(&typed))
}

/// "a, b, c and 4 more" for confirmations and failure summaries.
pub fn summarize(names: &[String]) -> String {
    let shown = names[..names.len().min(3)].join(", ");
    match names.len().saturating_sub(3) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

#[cfg(test)]
mod tests {
    use super::{summarize, type_ahead, visible, Selection, SortKey};
    use shellferry_core::models::FileEntry;

    fn entry(name: &str, size: u64, is_dir: bool) -> FileEntry {
        FileEntry {
            name: name.into(),
            path: name.into(),
            size,
            is_dir,
            is_symlink: false,
            modified: None,
            permissions: None,
        }
    }

    #[test]
    fn folders_stay_first_in_both_directions() {
        let entries = [
            entry("b.log", 1, false),
            entry("A.log", 9, false),
            entry("z", 0, true),
        ];
        assert_eq!(visible(&entries, "", SortKey::Name, true), [2, 1, 0]);
        assert_eq!(visible(&entries, "", SortKey::Size, false), [2, 1, 0]);
        assert_eq!(visible(&entries, "", SortKey::Name, false), [2, 0, 1]);
        assert_eq!(visible(&entries, "log a", SortKey::Name, true), [1]);
    }

    #[test]
    fn clicks_and_arrows_select_like_the_web_app() {
        let order = ["a", "b", "c", "d"];
        let mut s = Selection::default();
        s.click(&order, "b", false, false);
        s.click(&order, "d", false, true);
        assert_eq!(s.paths, ["b", "c", "d"]);
        s.click(&order, "c", true, false);
        assert_eq!(s.paths, ["b", "d"]);
        s.only("b");
        assert_eq!(s.step(&order, 1, true), Some(2));
        assert_eq!(s.paths, ["b", "c"]);
        assert_eq!(s.step(&order, 9, false), Some(3));
        s.retain(["a"].into_iter());
        assert!(s.paths.is_empty());
    }

    #[test]
    fn type_ahead_cycles_and_names_are_summarised() {
        let names = ["app", "api", "bin"];
        assert_eq!(type_ahead(&names, "a", Some(0)), Some(1));
        assert_eq!(type_ahead(&names, "a", Some(1)), Some(0));
        assert_eq!(type_ahead(&names, "ap", Some(0)), Some(0));
        assert_eq!(type_ahead(&names, "x", None), None);
        let five: Vec<String> = (1..6).map(|n| n.to_string()).collect();
        assert_eq!(summarize(&five), "1, 2, 3 and 2 more");
    }
}
