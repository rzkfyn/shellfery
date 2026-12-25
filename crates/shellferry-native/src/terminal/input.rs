//! Keyboard, clipboard and IME input of the pane.

use std::ops::Range;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Boundary, Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use shellferry_core::ssh;

use super::keys;
use super::pane::TerminalPane;
use crate::common::settings::{self, ViewMode};
use crate::common::state::{self, Panel};

actions!(
    terminal,
    [
        Tab,
        BackTab,
        Copy,
        Paste,
        SelectAll,
        FindText,
        ClearBuffer,
        ResetTerminal
    ]
);

const DEFAULT_FONT_SIZE: f32 = 13.;

pub fn bind_keys(cx: &mut App) {
    let context = Some("Terminal");
    cx.bind_keys([
        KeyBinding::new("tab", Tab, context),
        KeyBinding::new("shift-tab", BackTab, context),
        KeyBinding::new("ctrl-shift-c", Copy, context),
        KeyBinding::new("ctrl-shift-v", Paste, context),
        KeyBinding::new("ctrl-v", Paste, context),
        KeyBinding::new("ctrl-shift-a", SelectAll, context),
        KeyBinding::new("ctrl-f", FindText, context),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-c", Copy, context),
            KeyBinding::new("cmd-v", Paste, context),
            KeyBinding::new("cmd-shift-a", SelectAll, context),
            KeyBinding::new("cmd-f", FindText, context),
        ]);
    }
}

fn zoom(to: impl FnOnce(f32) -> f32, cx: &mut App) {
    let size = settings::get(cx).font_size;
    let next = to(size).clamp(9., 28.);
    if next != size {
        settings::update(cx, |s| s.font_size = next);
    }
}

/// What Ctrl/Cmd with this key does to the font size.
fn zoom_key(key: &str) -> Option<fn(f32) -> f32> {
    match key {
        "=" | "+" => Some(|size| size + 1.),
        "-" | "_" => Some(|size| size - 1.),
        "0" => Some(|_| DEFAULT_FONT_SIZE),
        _ => None,
    }
}

impl TerminalPane {
    /// Ctrl+F and zoom while the terminal is on screen but something else has the keyboard.
    /// Keys an element or a binding already handled do not get here (the terminal and the file
    /// panes consume theirs).
    pub fn window_shortcut(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let m = event.keystroke.modifiers;
        let typing = event.context_stack.iter().any(|c| c.contains("Input"));
        let state = state::read(cx);
        let visible = state.active.is_some()
            && state.view != ViewMode::Sftp
            && state.panel != Some(Panel::Security);
        if event.action.is_some()
            || !(m.control || m.platform)
            || m.alt
            || typing
            || !visible
            || window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if let Some(to) = zoom_key(key) {
            zoom(to, cx);
        } else if key == "f" {
            self.open_find(window, cx);
        }
    }

    pub fn write(&self, bytes: &[u8], cx: &App) {
        if let Some(id) = &state::read(cx).active {
            // Fails only while there is no connection; the bar already says so.
            let _ = ssh::write_ssh(&state::core(cx).sessions, id, bytes);
        }
    }

    /// Input typed by the user: also drops the selection and returns to the bottom.
    pub fn send(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.write(bytes, cx);
        self.keyboard_selection = None;
        self.blink_off = false;
        let Some(emulator) = self.emulator(cx) else {
            return;
        };
        let changed = {
            let term = &mut emulator.lock().term;
            let changed = term.selection.take().is_some() || term.grid().display_offset() != 0;
            term.scroll_display(Scroll::Bottom);
            changed
        };
        // Without a visible change, redraw only when the echo arrives: an empty frame here
        // can push the echo one frame later.
        if changed {
            cx.notify();
        }
    }

    pub fn mode(&self, cx: &App) -> TermMode {
        self.emulator(cx)
            .map_or(TermMode::empty(), |e| *e.lock().term.mode())
    }

    pub fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let text = self
            .emulator(cx)
            .and_then(|e| e.lock().term.selection_to_string())
            .filter(|s| !s.is_empty());
        let copied = text.is_some();
        if let Some(text) = text {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        copied
    }

    pub fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) else {
            return;
        };
        // The same text twice within 150 ms is one paste delivered twice (`pasteTracker.ts`).
        let repeated = self
            .last_paste
            .as_ref()
            .is_some_and(|(last, at)| *last == text && at.elapsed() < Duration::from_millis(150));
        if text.is_empty() || repeated {
            return;
        }
        let bracketed = self.mode(cx).contains(TermMode::BRACKETED_PASTE);
        self.send(&keys::paste(&text, bracketed), cx);
        self.last_paste = Some((text, Instant::now()));
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        if let Some(emulator) = self.emulator(cx) {
            let term = &mut emulator.lock().term;
            let start = GridPoint::new(term.topmost_line(), Column(0));
            let end = GridPoint::new(term.bottommost_line(), term.last_column());
            let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);
            selection.update(end, Side::Right);
            term.selection = Some(selection);
            cx.notify();
        }
    }

    /// Shift+Arrow selects without sending anything to the program.
    fn extend_selection(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(emulator) = self.emulator(cx) else {
            return;
        };
        let term = &mut emulator.lock().term;
        let (anchor, mut active) = self.keyboard_selection.unwrap_or_else(|| {
            match term.selection.as_ref().and_then(|s| s.to_range(term)) {
                Some(range) => (range.start, range.end.add(term, Boundary::Grid, 1)),
                None => (term.grid().cursor.point, term.grid().cursor.point),
            }
        });
        active = match key {
            "left" => active.sub(term, Boundary::Grid, 1),
            "right" => active.add(term, Boundary::Grid, 1),
            "up" => active.sub(term, Boundary::Grid, term.columns()),
            _ => active.add(term, Boundary::Grid, term.columns()),
        };
        self.keyboard_selection = Some((anchor, active));
        let (from, to) = (anchor.min(active), anchor.max(active));
        term.selection = (from != to).then(|| {
            let mut selection = Selection::new(SelectionType::Simple, from, Side::Left);
            selection.update(to.sub(term, Boundary::Grid, 1), Side::Right);
            selection
        });
        term.scroll_to_point(active);
        cx.notify();
    }

    pub fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let m = k.modifiers;
        let key = k.key.as_str();
        let command = m.control || m.platform;
        let arrow = matches!(key, "left" | "right" | "up" | "down");
        if arrow && m.shift && !command && !m.alt {
            self.extend_selection(key, cx);
        } else if let Some(to) = zoom_key(key).filter(|_| command && !m.alt) {
            zoom(to, cx);
        } else if command && key == "c" && self.copy(cx) {
        } else if m.shift && key == "insert" {
            self.paste_clipboard(cx);
        } else if m.shift && (key == "pageup" || key == "pagedown") {
            let scroll = if key == "pageup" {
                Scroll::PageUp
            } else {
                Scroll::PageDown
            };
            if let Some(emulator) = self.emulator(cx) {
                emulator.lock().term.scroll_display(scroll);
                cx.notify();
            }
        } else if m.platform {
            return;
        } else {
            if arrow && self.keyboard_selection.take().is_some() {
                if let Some(emulator) = self.emulator(cx) {
                    emulator.lock().term.selection = None;
                    cx.notify();
                }
            }
            let app_cursor = self.mode(cx).contains(TermMode::APP_CURSOR);
            match keys::encode(key, m.control, m.alt, m.shift, app_cursor) {
                Some(bytes) => self.send(&bytes, cx),
                // Not ours: let it reach text input (WM_CHAR, IME).
                None => return,
            }
        }
        cx.stop_propagation();
    }
}

/// Text input: plain characters and IME composition end up here.
impl EntityInputHandler for TerminalPane {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !std::mem::take(&mut self.marked).is_empty() {
            cx.notify();
        }
        if !text.is_empty() {
            self.send(text.as_bytes(), cx);
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.to_string();
        window.invalidate_character_coordinates();
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let metrics = self.metrics.as_ref()?;
        let (row, col) = self.caret;
        Some(Bounds::new(
            point(
                self.bounds.origin.x + metrics.cell * col as f32,
                self.bounds.origin.y + metrics.line * row as f32,
            ),
            size(metrics.cell, metrics.line),
        ))
    }
    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
