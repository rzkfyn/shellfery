//! What one side of the explorer shows. No UI here.

use std::rc::Rc;

use shellferry_core::models::{FileEntry, PaginatedEntries};

use super::select::{self, Selection, SortKey};

/// Entries per request. The core reads the whole folder for every page, so not too small.
pub const PAGE: usize = 500;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Load {
    /// Adds to the history.
    Navigate,
    /// Back, forward and refresh.
    Stay,
    /// The next page of the folder shown.
    More,
}

pub struct Pane {
    pub path: String,
    history: Vec<String>,
    index: usize,
    pub entries: Vec<FileEntry>,
    pub total: usize,
    pub has_more: bool,
    pub loading: bool,
    /// Why the listing failed.
    pub error: Option<String>,
    /// Why a delete, rename, transfer etc. failed.
    pub op_error: Option<String>,
    pub selection: Selection,
    pub sort: SortKey,
    pub ascending: bool,
    pub filter: String,
    /// Indices into `entries`, filtered and sorted.
    pub visible: Rc<Vec<usize>>,
    /// Only the newest request may change the pane.
    request: u64,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            path: String::new(),
            history: Vec::new(),
            index: 0,
            entries: Vec::new(),
            total: 0,
            has_more: false,
            loading: false,
            error: None,
            op_error: None,
            selection: Selection::default(),
            sort: SortKey::Name,
            ascending: true,
            filter: String::new(),
            visible: Rc::default(),
            request: 0,
        }
    }
}

impl Pane {
    /// For another host: nothing carries over but the sort order.
    pub fn reset(&mut self, path: String) {
        *self = Pane {
            path,
            sort: self.sort,
            ascending: self.ascending,
            request: self.request + 1,
            ..Pane::default()
        };
    }

    pub fn begin(&mut self) -> u64 {
        self.request += 1;
        self.loading = true;
        self.error = None;
        self.request
    }

    /// Applies an answer unless a newer request was made meanwhile.
    pub fn finish(
        &mut self,
        request: u64,
        load: Load,
        result: Result<PaginatedEntries, String>,
    ) -> bool {
        if request != self.request {
            return false;
        }
        self.loading = false;
        match result {
            Ok(page) => {
                if load == Load::Navigate && self.history.get(self.index) != Some(&page.path) {
                    self.history.truncate(self.index + 1);
                    self.history.push(page.path.clone());
                    self.index = self.history.len() - 1;
                }
                if page.path != self.path {
                    self.filter.clear();
                }
                self.path = page.path;
                self.total = page.total;
                self.has_more = page.has_more;
                if load == Load::More {
                    self.entries.extend(page.entries);
                } else {
                    self.entries = page.entries;
                    self.selection
                        .retain(self.entries.iter().map(|e| e.path.as_str()));
                }
                self.arrange();
            }
            // Stop paging, or the list would ask again on every frame.
            Err(error) if load == Load::More => {
                self.has_more = false;
                self.op_error = Some(error);
            }
            Err(error) => self.error = Some(error),
        }
        true
    }

    /// Call after `entries`, `filter` or the sort order changed.
    pub fn arrange(&mut self) {
        self.visible = Rc::new(select::visible(
            &self.entries,
            &self.filter,
            self.sort,
            self.ascending,
        ));
    }

    pub fn set_filter(&mut self, filter: String) {
        self.filter = filter;
        self.arrange();
        let entries = &self.entries;
        self.selection
            .retain(self.visible.iter().map(|&i| entries[i].path.as_str()));
    }

    pub fn toggle_sort(&mut self, key: SortKey) {
        self.ascending = self.sort != key || !self.ascending;
        self.sort = key;
        self.arrange();
    }

    /// The listed paths in the order shown.
    pub fn order(&self) -> Vec<&str> {
        self.visible
            .iter()
            .map(|&i| self.entries[i].path.as_str())
            .collect()
    }

    pub fn entry(&self, path: &str) -> Option<&FileEntry> {
        self.entries.iter().find(|e| e.path == path)
    }

    /// The selected entries, in the order shown.
    pub fn selected(&self) -> Vec<FileEntry> {
        let chosen: std::collections::HashSet<&str> =
            self.selection.paths.iter().map(String::as_str).collect();
        self.visible
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|e| chosen.contains(e.path.as_str()))
            .cloned()
            .collect()
    }

    /// A row inside the selection acts on all of it; any other row acts alone.
    pub fn targets(&self, path: &str) -> Vec<FileEntry> {
        if self.selection.paths.iter().any(|p| p == path) {
            self.selected()
        } else {
            self.entry(path).cloned().into_iter().collect()
        }
    }

    pub fn can_go(&self, step: isize) -> bool {
        self.index
            .checked_add_signed(step)
            .is_some_and(|i| i < self.history.len())
    }

    /// Moves through the history and returns the folder to load with `Load::Stay`.
    pub fn go(&mut self, step: isize) -> Option<String> {
        if !self.can_go(step) {
            return None;
        }
        self.index = self.index.wrapping_add_signed(step);
        self.history.get(self.index).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::{Load, Pane};
    use shellferry_core::models::PaginatedEntries;

    fn page(path: &str) -> Result<PaginatedEntries, String> {
        Ok(PaginatedEntries {
            path: path.into(),
            entries: Vec::new(),
            total: 0,
            offset: 0,
            limit: 1,
            has_more: false,
        })
    }

    #[test]
    fn stale_answers_are_dropped_and_history_branches() {
        let mut pane = Pane::default();
        let old = pane.begin();
        let new = pane.begin();
        assert!(!pane.finish(old, Load::Navigate, page("/old")));
        assert!(pane.finish(new, Load::Navigate, page("/a")));
        for path in ["/b", "/c"] {
            let request = pane.begin();
            pane.finish(request, Load::Navigate, page(path));
        }
        assert_eq!(pane.go(-1).as_deref(), Some("/b"));
        let request = pane.begin();
        pane.finish(request, Load::Navigate, page("/d"));
        assert!(!pane.can_go(1));
        assert_eq!(pane.go(-1).as_deref(), Some("/b"));

        let request = pane.begin();
        pane.reset("/root".into());
        assert!(!pane.finish(request, Load::Stay, page("/b")));
    }
}
