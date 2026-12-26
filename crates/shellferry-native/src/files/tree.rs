//! The directory tree of one side. Flat and virtualised; arrows walk it.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::{local_fs, sftp};

use super::view::icon_button;
use super::Side;
use crate::common::{jobs, state, theme};

/// Entries asked for per folder, as in the React app.
const LIMIT: usize = 300;

/// The user chose a folder.
pub struct Open(pub String);

#[derive(Clone)]
struct Folder {
    path: String,
    name: String,
}

pub struct Tree {
    side: Side,
    session: Option<String>,
    root: String,
    current: String,
    expanded: HashSet<String>,
    /// Sub-folders by parent path; missing while not loaded.
    children: HashMap<String, Vec<Folder>>,
    loading: HashSet<String>,
    errors: HashMap<String, String>,
    cursor: usize,
    /// Answers from an earlier root or session are dropped.
    generation: u64,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Open> for Tree {}

fn trim(path: &str) -> &str {
    if path.starts_with('/') {
        path.trim_end_matches('/')
    } else {
        path.trim_end_matches(['/', '\\'])
    }
}

/// The drive of a Windows path, else "/".
fn root_of(path: &str) -> String {
    let bytes = path.as_bytes();
    if bytes.len() >= 3 && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/') {
        path[..3].to_ascii_uppercase()
    } else {
        "/".into()
    }
}

impl Tree {
    pub fn new(side: Side, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            side,
            session: None,
            root: String::new(),
            current: String::new(),
            expanded: HashSet::new(),
            children: HashMap::new(),
            loading: HashSet::new(),
            errors: HashMap::new(),
            cursor: 0,
            generation: 0,
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn set_session(&mut self, id: Option<String>, _: &mut Window, cx: &mut Context<Self>) {
        self.session = id;
        self.root.clear();
        self.current.clear();
        self.clear();
        cx.notify();
    }

    /// The pane moved; the first call also loads the root.
    pub fn set_current(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.current = path.to_string();
        let root = match self.side {
            Side::Local => root_of(path),
            Side::Remote => "/".into(),
        };
        if root != self.root {
            self.root = root;
            self.reload(window, cx);
        }
        cx.notify();
    }

    fn clear(&mut self) {
        self.generation += 1;
        self.expanded.clear();
        self.children.clear();
        self.loading.clear();
        self.errors.clear();
        self.cursor = 0;
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear();
        if !self.root.is_empty() {
            self.expand(self.root.clone(), window, cx);
        }
        cx.notify();
    }

    fn expand(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        self.expanded.insert(path.clone());
        if self.children.contains_key(&path) || !self.loading.insert(path.clone()) {
            return;
        }
        self.errors.remove(&path);
        let (side, session, generation) = (self.side, self.session.clone(), self.generation);
        let core = state::core(cx);
        let asked = path.clone();
        jobs::run(
            window,
            cx,
            move || {
                let page = match side {
                    Side::Local => local_fs::read_local_dir(&asked, 0, LIMIT),
                    Side::Remote => sftp::list_sftp_dir(
                        &core.sessions,
                        session.as_deref().unwrap_or_default(),
                        &asked,
                        0,
                        LIMIT,
                    ),
                }?;
                // The core already sorts folders first, by name.
                Ok::<_, String>(
                    page.entries
                        .into_iter()
                        .filter(|e| e.is_dir)
                        .map(|e| Folder {
                            path: e.path,
                            name: e.name,
                        })
                        .collect::<Vec<_>>(),
                )
            },
            move |tree, result, _, cx| {
                if tree.generation != generation {
                    return;
                }
                tree.loading.remove(&path);
                match result {
                    Ok(folders) => {
                        tree.children.insert(path, folders);
                    }
                    Err(error) => {
                        tree.expanded.remove(&path);
                        tree.errors.insert(path, error);
                    }
                }
                cx.notify();
            },
        );
    }

    fn toggle(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.expanded.remove(&path) {
            self.expand(path, window, cx);
        }
        cx.notify();
    }

    /// Depth, path and name of every row shown.
    fn rows(&self) -> Vec<(usize, &str, &str)> {
        fn walk<'a>(
            tree: &'a Tree,
            depth: usize,
            path: &'a str,
            name: &'a str,
            rows: &mut Vec<(usize, &'a str, &'a str)>,
        ) {
            rows.push((depth, path, name));
            if !tree.expanded.contains(path) {
                return;
            }
            for child in tree.children.get(path).into_iter().flatten() {
                walk(tree, depth + 1, &child.path, &child.name, rows);
            }
        }
        let mut rows = Vec::new();
        if !self.root.is_empty() {
            walk(self, 0, &self.root, &self.root, &mut rows);
        }
        rows
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let at = self.cursor.min(last);
        let (depth, path) = (rows[at].0, rows[at].1.to_string());
        let parent = rows[..at].iter().rposition(|row| row.0 < depth);
        let mut next = at;
        match event.keystroke.key.as_str() {
            "up" => next = at.saturating_sub(1),
            "down" => next = (at + 1).min(last),
            "right" if !self.expanded.contains(&path) => self.expand(path, window, cx),
            "right" => next = (at + 1).min(last),
            "left" if self.expanded.contains(&path) => {
                self.expanded.remove(&path);
            }
            "left" => next = parent.unwrap_or(at),
            "enter" | "space" => cx.emit(Open(path)),
            "f5" => self.reload(window, cx),
            _ => return,
        }
        self.cursor = next;
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let ui = theme::current(cx).ui;
        let hover = ui.hover;
        let focused = self.focus.is_focused(window);
        let rows = self.rows();
        range
            .filter_map(|ix| {
                let &(depth, path, name) = rows.get(ix)?;
                let open = self.expanded.contains(path);
                let current = trim(&self.current) == trim(path);
                let (chevron_path, select_path) = (path.to_string(), path.to_string());
                let chevron = if self.loading.contains(path) {
                    Spinner::new().xsmall().into_any_element()
                } else {
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size_3()
                    .into_any_element()
                };
                Some(
                    div()
                        .id(("node", ix))
                        .flex()
                        .h(px(24.))
                        .w_full()
                        .items_center()
                        .gap_1()
                        .pr_2()
                        .pl(px(depth as f32 * 14. + 6.))
                        .rounded_md()
                        .border_1()
                        .border_color(transparent_black())
                        .when(focused && ix == self.cursor, |d| {
                            d.border_color(rgb(ui.accent))
                        })
                        .cursor_pointer()
                        .text_color(rgb(ui.text_dim))
                        .map(|d| {
                            if current {
                                d.bg(rgba((ui.primary << 8) | 0x4d))
                                    .text_color(rgb(ui.text))
                            } else {
                                d.hover(|s| s.bg(rgb(hover)))
                            }
                        })
                        .on_click(cx.listener(move |tree, _, window, cx| {
                            tree.cursor = ix;
                            tree.focus.focus(window, cx);
                            cx.emit(Open(select_path.clone()));
                            cx.notify();
                        }))
                        .child(div().id(("chevron", ix)).p_0p5().child(chevron).on_click(
                            cx.listener(move |tree, _, window, cx| {
                                cx.stop_propagation();
                                tree.toggle(chevron_path.clone(), window, cx);
                            }),
                        ))
                        .child(
                            div().text_color(rgb(ui.warning)).child(
                                Icon::new(if open {
                                    IconName::FolderOpen
                                } else {
                                    IconName::Folder
                                })
                                .size_4(),
                            ),
                        )
                        .child(
                            div()
                                .truncate()
                                .font_family("monospace")
                                .child(name.to_string()),
                        )
                        .into_any_element(),
                )
            })
            .collect()
    }
}

impl Render for Tree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let count = self.rows().len();
        let error = self.errors.values().next().cloned();
        div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(rgb(ui.surface_subtle))
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .h(px(24.))
                    .items_center()
                    .justify_between()
                    .px_2()
                    .bg(rgb(ui.app))
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .text_color(rgb(ui.text_muted))
                    .child("DIRECTORY TREE")
                    .child(
                        icon_button(
                            "refresh-tree",
                            IconName::RefreshCw,
                            "Refresh Directory Tree",
                        )
                        .on_click(cx.listener(|tree, _, window, cx| tree.reload(window, cx))),
                    ),
            )
            .when_some(error, |d, error| {
                d.child(
                    div()
                        .px_2()
                        .max_h(px(48.))
                        .overflow_hidden()
                        .text_color(rgb(ui.danger))
                        .child(error),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::key))
                    .child(
                        uniform_list(
                            "tree",
                            count,
                            cx.processor(|tree, range, window, cx| {
                                tree.render_rows(range, window, cx)
                            }),
                        )
                        .track_scroll(&self.scroll)
                        .flex_1(),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::root_of;

    #[test]
    fn the_root_is_the_drive_on_windows() {
        assert_eq!(root_of(r"c:\Users\tester"), r"C:\");
        assert_eq!(root_of("/home/tester"), "/");
    }
}
