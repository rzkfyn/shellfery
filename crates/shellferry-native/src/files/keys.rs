//! Keyboard handling, selection and what opening a row does.

use std::time::{Duration, Instant};

use gpui_kit::*;
use shellferry_core::models::FileEntry;

use super::{select, FilesPane, Side};
use crate::common::settings::{self, DoubleClickAction};

/// Chords that start with Cmd on macOS and Ctrl elsewhere (`Modifiers::secondary`).
macro_rules! secondary {
    ($keys:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $keys)
        } else {
            concat!("ctrl-", $keys)
        }
    };
}

/// What `pane_key`, `grid_key`, the tree, the filter and path fields and the editor handle, for
/// the Keyboard Shortcuts dialog.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Move in the list or tree", "up down"),
    ("Extend the selection", "shift-up shift-down"),
    ("Select all", secondary!("a")),
    ("Select or unselect (list), open (tree)", "space"),
    ("Open folder or file", "enter"),
    ("Expand or collapse (tree)", "right left"),
    ("Up one folder", "backspace alt-up"),
    ("Back and forward", "alt-left alt-right"),
    ("Edit the folder path", secondary!("l alt-d")),
    ("Filter by name", secondary!("f")),
    ("Clear selection, filter or path edit", "escape"),
    ("Refresh", secondary!("r f5")),
    ("New file", secondary!("n")),
    ("New folder", secondary!("shift-n")),
    ("Rename", "f2"),
    ("Delete", "delete"),
    ("Copy files", secondary!("c")),
    ("Context menu", "f10"),
    ("Editor: save", secondary!("s")),
    ("Editor: find", secondary!("f")),
    ("Editor: undo", secondary!("z")),
    #[cfg(target_os = "macos")]
    ("Editor: replace", "cmd-shift-f"),
    #[cfg(target_os = "macos")]
    ("Editor: redo", "cmd-shift-z"),
    #[cfg(not(target_os = "macos"))]
    ("Editor: replace", "ctrl-h"),
    #[cfg(not(target_os = "macos"))]
    ("Editor: redo", "ctrl-y"),
];

impl FilesPane {
    pub(super) fn click_row(
        &mut self,
        side: Side,
        path: &str,
        ctrl: bool,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let pane = self.pane_mut(side);
        let mut selection = std::mem::take(&mut pane.selection);
        selection.click(&pane.order(), path, ctrl, shift);
        pane.selection = selection;
        self.ui(side).focus.clone().focus(window, cx);
        cx.notify();
    }

    /// Double click.
    pub(super) fn activate(
        &mut self,
        side: Side,
        entry: &FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entry.is_dir {
            self.open_folder(side, entry.path.clone(), window, cx);
        } else if settings::get(cx).file_double_click_action == DoubleClickAction::Edit
            || self.session.is_none()
        {
            self.edit(side, entry.clone(), window, cx);
        } else {
            self.transfer(
                side == Side::Local,
                vec![entry.path.clone()],
                None,
                window,
                cx,
            );
        }
    }

    /// Enter: folders open, files are edited.
    fn open_entry(
        &mut self,
        side: Side,
        entry: FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if entry.is_dir {
            self.open_folder(side, entry.path, window, cx);
        } else {
            self.edit(side, entry, window, cx);
        }
    }

    pub(super) fn open_search(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.ui_mut(side).search_open = true;
        let search = self.ui(side).search.clone();
        search.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_search(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.ui_mut(side).search_open = false;
        self.pane_mut(side).set_filter(String::new());
        let search = self.ui(side).search.clone();
        search.update(cx, |input, cx| input.set_value("", window, cx));
        self.ui(side).focus.clone().focus(window, cx);
        cx.notify();
    }

    fn first_match(&mut self, side: Side) -> Option<FileEntry> {
        let pane = self.pane_mut(side);
        let entry = pane.entries.get(*pane.visible.first()?)?.clone();
        pane.selection.only(&entry.path);
        Some(entry)
    }

    /// Down arrow in the filter field.
    pub(super) fn select_first(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.first_match(side).is_some() {
            self.ui(side).scroll.scroll_to_item(0, ScrollStrategy::Top);
            self.ui(side).focus.clone().focus(window, cx);
            cx.notify();
        }
    }

    /// Enter in the filter field.
    pub(super) fn open_first_match(
        &mut self,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.first_match(side) {
            self.open_entry(side, entry, window, cx);
            cx.notify();
        }
    }

    /// Keys that work anywhere in the pane, text fields included.
    pub(super) fn pane_key(
        &mut self,
        side: Side,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        if key.modifiers.secondary(cx) && key.key == "f" {
            self.open_search(side, window, cx);
        } else if key.key == "escape" && self.ui(side).search_open {
            self.close_search(side, window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    pub(super) fn grid_key(
        &mut self,
        side: Side,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stroke = &event.keystroke;
        let key = stroke.key.as_str();
        let m = stroke.modifiers;
        let on_list = self.ui(side).focus.is_focused(window);
        // Let focused header buttons and checkboxes activate themselves.
        if !on_list && matches!(key, "enter" | "space") {
            return;
        }
        let pane = self.pane(side);
        let only = match pane.selected().as_slice() {
            [entry] => Some(entry.clone()),
            _ => None,
        };

        match key {
            "escape" if !self.ui(side).search_open && !pane.selection.paths.is_empty() => {
                self.pane_mut(side).selection.paths.clear()
            }
            "a" if m.secondary(cx) => {
                let pane = self.pane_mut(side);
                pane.selection.paths = pane.order().into_iter().map(String::from).collect();
            }
            "f5" => self.refresh_or_home(side, window, cx),
            "r" if m.secondary(cx) => self.refresh_or_home(side, window, cx),
            "n" if m.secondary(cx) => self.new_entry(side, m.shift, window, cx),
            "l" if m.secondary(cx) => self.focus_path(side, window, cx),
            "d" if m.alt => self.focus_path(side, window, cx),
            "c" if m.secondary(cx) => self.copy_files(side, window, cx),
            "f2" => {
                if let Some(entry) = only {
                    self.rename(side, entry, window, cx);
                }
            }
            "delete" => {
                let entries = pane.selected();
                self.delete(side, entries, window, cx);
            }
            "left" if m.alt => self.go_history(side, -1, window, cx),
            "right" if m.alt => self.go_history(side, 1, window, cx),
            "up" if m.alt => self.go_up(side, window, cx),
            "backspace" => self.go_up(side, window, cx),
            "up" | "down" => {
                let step = if key == "down" { 1 } else { -1 };
                let pane = self.pane_mut(side);
                let mut selection = std::mem::take(&mut pane.selection);
                let next = selection.step(&pane.order(), step, m.shift);
                pane.selection = selection;
                if let Some(next) = next {
                    self.ui(side)
                        .scroll
                        .scroll_to_item(next, ScrollStrategy::Nearest);
                }
            }
            "space" => {
                let order = pane.order();
                if let Some(at) = pane.selection.cursor_index(&order) {
                    let path = order[at].to_string();
                    self.click_row(side, &path, true, false, window, cx);
                }
            }
            "enter" => {
                if let Some(entry) = only {
                    self.open_entry(side, entry, window, cx);
                }
            }
            // The keyboard menu acts on the cursor row.
            "f10" | "menu" | "apps" => {
                let order = pane.order();
                let target = pane
                    .selection
                    .cursor_index(&order)
                    .map(|at| order[at].to_string());
                self.ui_mut(side).menu_target = target;
                return;
            }
            _ => {
                if m.secondary(cx) || m.alt || !on_list {
                    return;
                }
                let Some(typed) = stroke.key_char.clone() else {
                    return;
                };
                if typed.chars().any(char::is_control) {
                    return;
                }
                self.type_to_select(side, &typed);
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn type_to_select(&mut self, side: Side, typed: &str) {
        let ui = self.ui_mut(side);
        if ui.typed.1.elapsed() > Duration::from_millis(800) {
            ui.typed.0.clear();
        }
        ui.typed.1 = Instant::now();
        ui.typed.0.push_str(typed);
        let typed = ui.typed.0.clone();

        let pane = self.pane_mut(side);
        let names: Vec<&str> = pane
            .visible
            .iter()
            .map(|&i| pane.entries[i].name.as_str())
            .collect();
        let cursor = pane.selection.cursor_index(&pane.order());
        if let Some(at) = select::type_ahead(&names, &typed, cursor) {
            let path = pane.entries[pane.visible[at]].path.clone();
            pane.selection.only(&path);
            self.ui(side)
                .scroll
                .scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn focus_path(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.ui_mut(side).crumbs = false;
        let input = self.ui(side).path.clone();
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// The local pane has nothing to refresh until its first listing worked.
    pub(super) fn refresh_or_home(
        &mut self,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if side == Side::Local && self.pane(side).path.is_empty() {
            self.open_folder(side, "~".into(), window, cx);
        } else {
            self.refresh(side, window, cx);
        }
    }
}
