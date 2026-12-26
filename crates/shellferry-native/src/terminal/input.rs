//! Keyboard, clipboard and IME input of the pane.

use std::ops::Range;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use shellferry_core::ssh;

use super::keymap::{self, Action, Command, Motion, Preset, Zoom};
use super::pane::TerminalPane;
use super::{keys, select};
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
    // Bound so the window's focus navigation does not take them.
    cx.bind_keys([
        KeyBinding::new("tab", Tab, context),
        KeyBinding::new("shift-tab", BackTab, context),
    ]);
    // The unconditional shortcuts are bound so the context menu shows them; `on_key` does the
    // rest. Each preset has its own context, so changing the setting applies at once.
    for preset in Preset::ALL {
        let context = format!("Terminal && keymap == {}", preset.name());
        let context = Some(context.as_str());
        for shortcut in keymap::SHORTCUTS {
            // Last bound is the one a menu shows.
            let chords: Vec<_> = shortcut.chords(preset).collect();
            for chord in chords.into_iter().rev() {
                cx.bind_keys([match shortcut.command {
                    Command::Copy => KeyBinding::new(chord, Copy, context),
                    Command::Paste => KeyBinding::new(chord, Paste, context),
                    Command::SelectAll => KeyBinding::new(chord, SelectAll, context),
                    Command::Find => KeyBinding::new(chord, FindText, context),
                    _ => continue,
                }]);
            }
        }
    }
}

pub fn preset(cx: &App) -> Preset {
    Preset::current(settings::get(cx).keymap)
}

fn zoom(to: Zoom, cx: &mut App) {
    let size = settings::get(cx).font_size;
    let next = match to {
        Zoom::In => size + 1.,
        Zoom::Out => size - 1.,
        Zoom::Reset => DEFAULT_FONT_SIZE,
    }
    .clamp(9., 28.);
    if next != size {
        settings::update(cx, |s| s.font_size = next);
    }
}

impl TerminalPane {
    /// Find and zoom while the terminal is on screen but something else has the keyboard. Keys
    /// an element or a binding already handled do not get here (the terminal and the file panes
    /// consume theirs).
    pub fn window_shortcut(
        &mut self,
        event: &KeystrokeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typing = event.context_stack.iter().any(|c| c.contains("Input"));
        let state = state::read(cx);
        let visible = state.active.is_some()
            && state.view != ViewMode::Sftp
            && state.panel != Some(Panel::Security);
        if event.action.is_some()
            || typing
            || !visible
            || window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
        {
            return;
        }
        match keymap::lookup(preset(cx), &event.keystroke) {
            Some(Command::Zoom(to)) => zoom(to, cx),
            Some(Command::Find | Command::FindAtPrompt) => self.open_find(window, cx),
            _ => {}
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

    /// Selects without sending anything to the program.
    fn extend_selection(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let Some(emulator) = self.emulator(cx) else {
            return;
        };
        let term = &mut emulator.lock().term;
        self.keyboard_selection = Some(select::extend(term, self.keyboard_selection, motion));
        cx.notify();
    }

    fn scroll_page(&mut self, scroll: Scroll, cx: &mut Context<Self>) {
        if let Some(emulator) = self.emulator(cx) {
            emulator.lock().term.scroll_display(scroll);
            cx.notify();
        }
    }

    fn key_state(&self, cx: &App) -> keymap::State {
        let original_keys = state::read(cx)
            .active_session()
            .is_some_and(|s| s.original_key_codes);
        let mut key_state = keymap::State {
            original_keys,
            option_as_alt: settings::get(cx).option_as_alt,
            ..Default::default()
        };
        if let Some(emulator) = self.emulator(cx) {
            let term = &emulator.lock().term;
            key_state.full_screen = term.mode().contains(TermMode::ALT_SCREEN);
            key_state.app_cursor = term.mode().contains(TermMode::APP_CURSOR);
            key_state.has_selection = term.selection.as_ref().is_some_and(|s| !s.is_empty());
        }
        key_state
    }

    pub fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match keymap::resolve(preset(cx), &event.keystroke, self.key_state(cx)) {
            Action::Copy => {
                self.copy(cx);
            }
            Action::Paste => self.paste_clipboard(cx),
            Action::SelectAll => self.select_all(cx),
            Action::Find => self.open_find(window, cx),
            Action::Zoom(to) => zoom(to, cx),
            Action::Select(motion) => self.extend_selection(motion, cx),
            Action::PageUp => self.scroll_page(Scroll::PageUp, cx),
            Action::PageDown => self.scroll_page(Scroll::PageDown, cx),
            Action::Send(bytes) => self.send(&bytes, cx),
            // Not ours: let it reach text input (WM_CHAR, IME).
            Action::Text | Action::Ignore => return,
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
