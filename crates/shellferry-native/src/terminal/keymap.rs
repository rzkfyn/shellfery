//! The shortcuts of each preset, and what a key press does. The table drives the key handling,
//! the menu hints and the list in Settings.

use gpui_kit::Keystroke;

use super::keys;
use crate::common::settings::KeymapChoice;

/// Follows the computer the app runs on, never the server.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Windows,
    Linux,
    Mac,
}

impl Preset {
    pub fn current(choice: KeymapChoice) -> Self {
        match choice {
            _ if cfg!(target_os = "macos") => Self::Mac,
            KeymapChoice::Windows => Self::Windows,
            KeymapChoice::Linux => Self::Linux,
            KeymapChoice::Auto if cfg!(windows) => Self::Windows,
            KeymapChoice::Auto => Self::Linux,
        }
    }

    pub const ALL: [Self; 3] = [Self::Windows, Self::Linux, Self::Mac];

    /// Value of `keymap` in the terminal's key context.
    pub fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::Mac => "mac",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    RowStart,
    RowEnd,
    BufferStart,
    BufferEnd,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    DeleteWordLeft,
    DeleteWordRight,
    DeleteToLineStart,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zoom {
    In,
    Out,
    Reset,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Select(Motion),
    Copy,
    CopySelection,
    Paste,
    SelectAll,
    Find,
    /// Find at a prompt; a full-screen app gets the key.
    FindAtPrompt,
    Zoom(Zoom),
    Edit(Edit),
    NextTab,
    PreviousTab,
    PageUp,
    PageDown,
    Settings,
    /// The Keyboard Shortcuts dialog.
    Shortcuts,
}

pub struct Shortcut {
    pub label: &'static str,
    pub command: Command,
    /// Chords separated by spaces, by `Preset`: Windows, Linux, macOS.
    keys: [&'static str; 3],
}

impl Shortcut {
    pub fn chords(&self, preset: Preset) -> impl Iterator<Item = &'static str> {
        self.keys[preset as usize].split_whitespace()
    }

    /// The keys as a list shows them: without the second spellings of the same key.
    pub fn shown(&self, preset: Preset) -> String {
        const SPELLINGS: [&str; 6] = [
            "ctrl-+",
            "ctrl-_",
            "cmd-+",
            "cmd-_",
            "ctrl-?",
            "ctrl-shift-?",
        ];
        self.chords(preset)
            .filter(|chord| !SPELLINGS.contains(chord))
            .map(|chord| display(chord, preset))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

const fn all(label: &'static str, command: Command, keys: &'static str) -> Shortcut {
    Shortcut {
        label,
        command,
        keys: [keys, keys, keys],
    }
}

const fn per(
    label: &'static str,
    command: Command,
    windows: &'static str,
    linux: &'static str,
    mac: &'static str,
) -> Shortcut {
    Shortcut {
        label,
        command,
        keys: [windows, linux, mac],
    }
}

use Command as C;
use Motion as M;

#[rustfmt::skip] // One shortcut per line.
pub const SHORTCUTS: &[Shortcut] = &[
    all("Select left", C::Select(M::Left), "shift-left"),
    all("Select right", C::Select(M::Right), "shift-right"),
    per("Select row up", C::Select(M::Up), "shift-up ctrl-shift-up", "shift-up ctrl-shift-up", "shift-up"),
    per("Select row down", C::Select(M::Down), "shift-down ctrl-shift-down", "shift-down ctrl-shift-down", "shift-down"),
    per("Select word left", C::Select(M::WordLeft), "ctrl-shift-left", "ctrl-shift-left", "alt-shift-left"),
    per("Select word right", C::Select(M::WordRight), "ctrl-shift-right", "ctrl-shift-right", "alt-shift-right"),
    per("Select to row start", C::Select(M::RowStart), "shift-home", "shift-home", "cmd-shift-left shift-home"),
    per("Select to row end", C::Select(M::RowEnd), "shift-end", "shift-end", "cmd-shift-right shift-end"),
    per("Select to the top", C::Select(M::BufferStart), "ctrl-shift-home", "ctrl-shift-home", "cmd-shift-up"),
    per("Select to the bottom", C::Select(M::BufferEnd), "ctrl-shift-end", "ctrl-shift-end", "cmd-shift-down"),
    per("Copy", C::Copy, "ctrl-shift-c ctrl-insert", "ctrl-shift-c ctrl-insert", "cmd-c"),
    per("Copy, while text is selected", C::CopySelection, "ctrl-c", "", ""),
    per("Paste", C::Paste, "ctrl-shift-v ctrl-v shift-insert", "ctrl-shift-v shift-insert", "cmd-v"),
    per("Select all", C::SelectAll, "ctrl-shift-a", "ctrl-shift-a", "cmd-a cmd-shift-a"),
    per("Find", C::Find, "ctrl-shift-f", "ctrl-shift-f", "cmd-f"),
    per("Find, except in full-screen apps", C::FindAtPrompt, "ctrl-f", "", ""),
    per("Zoom in", C::Zoom(Zoom::In), "ctrl-= ctrl-+", "ctrl-= ctrl-+", "cmd-= cmd-+"),
    per("Zoom out", C::Zoom(Zoom::Out), "ctrl-- ctrl-_", "ctrl-- ctrl-_", "cmd-- cmd-_"),
    per("Reset zoom", C::Zoom(Zoom::Reset), "ctrl-0", "ctrl-0", "cmd-0"),
    per("Word left", C::Edit(Edit::WordLeft), "ctrl-left", "ctrl-left", "alt-left"),
    per("Word right", C::Edit(Edit::WordRight), "ctrl-right", "ctrl-right", "alt-right"),
    per("Line start", C::Edit(Edit::LineStart), "home", "home", "cmd-left home"),
    per("Line end", C::Edit(Edit::LineEnd), "end", "end", "cmd-right end"),
    per("Delete word left", C::Edit(Edit::DeleteWordLeft), "ctrl-backspace", "ctrl-backspace", "alt-backspace"),
    per("Delete word right", C::Edit(Edit::DeleteWordRight), "ctrl-delete", "ctrl-delete", "alt-delete"),
    per("Delete to line start", C::Edit(Edit::DeleteToLineStart), "", "", "cmd-backspace"),
    all("Next session tab", C::NextTab, "ctrl-tab"),
    all("Previous session tab", C::PreviousTab, "ctrl-shift-tab"),
    all("Scroll up a page", C::PageUp, "shift-pageup"),
    all("Scroll down a page", C::PageDown, "shift-pagedown"),
    per("Settings", C::Settings, "ctrl-,", "ctrl-,", "cmd-,"),
    per("Keyboard shortcuts", C::Shortcuts, "ctrl-shift-/ ctrl-? ctrl-shift-?", "ctrl-shift-/ ctrl-? ctrl-shift-?", "cmd-/"),
];

pub fn lookup(preset: Preset, pressed: &Keystroke) -> Option<Command> {
    let m = pressed.modifiers;
    SHORTCUTS
        .iter()
        .find(|s| {
            // Some layouts need Shift for the zoom characters.
            let zoom = matches!(s.command, C::Zoom(_));
            s.chords(preset).any(|chord| {
                Keystroke::parse(chord).is_ok_and(|k| {
                    let n = k.modifiers;
                    k.key == pressed.key
                        && n.control == m.control
                        && n.alt == m.alt
                        && n.platform == m.platform
                        && (zoom || n.shift == m.shift)
                })
            })
        })
        .map(|s| s.command)
}

/// A chord as written on a keyboard: `Ctrl+Shift+C`.
pub fn display(chord: &'static str, preset: Preset) -> String {
    let Ok(k) = Keystroke::parse(chord) else {
        return chord.to_string();
    };
    let m = k.modifiers;
    let mac = preset == Preset::Mac;
    let mut out = String::new();
    for (held, name) in [
        (m.control, "Ctrl"),
        (m.alt, if mac { "Option" } else { "Alt" }),
        (m.shift, "Shift"),
        (m.platform, "Cmd"),
    ] {
        if held {
            out.push_str(name);
            out.push('+');
        }
    }
    match k.key.as_str() {
        "pageup" => out.push_str("PageUp"),
        "pagedown" => out.push_str("PageDown"),
        "backspace" if mac => out.push_str("Delete"),
        "delete" if mac => out.push_str("Forward Delete"),
        key => {
            let mut chars = key.chars();
            out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
            out.extend(chars);
        }
    }
    out
}

#[derive(Clone, Copy, Default)]
pub struct State {
    /// A full-screen app is running (alternate screen).
    pub full_screen: bool,
    pub has_selection: bool,
    /// The connection asks for plain xterm codes for the word, line and delete keys.
    pub original_keys: bool,
    pub app_cursor: bool,
    pub option_as_alt: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Copy,
    Paste,
    SelectAll,
    Find,
    Zoom(Zoom),
    Select(Motion),
    PageUp,
    PageDown,
    Send(Vec<u8>),
    /// Not the terminal's: let it reach text input (plain characters, IME, AltGr).
    Text,
    /// Nothing here, and nothing to type.
    Ignore,
}

/// The normal xterm code of a key. xterm has none for Cmd: Cmd+arrows are Home and End.
fn xterm(k: &Keystroke, app_cursor: bool) -> Action {
    let m = k.modifiers;
    let key = match k.key.as_str() {
        "left" if m.platform => "home",
        "right" if m.platform => "end",
        key => key,
    };
    match keys::encode(key, m.control, m.alt, m.shift, app_cursor) {
        Some(bytes) => Action::Send(bytes),
        None => Action::Text,
    }
}

/// What a shell's line editor understands, where that differs from the key's own code.
fn at_prompt(edit: Edit, k: &Keystroke) -> Option<&'static [u8]> {
    let cmd = k.modifiers.platform;
    Some(match edit {
        Edit::WordLeft => b"\x1bb",
        Edit::WordRight => b"\x1bf",
        Edit::LineStart if cmd => b"\x01",
        Edit::LineEnd if cmd => b"\x05",
        Edit::LineStart | Edit::LineEnd => return None,
        Edit::DeleteWordLeft => b"\x1b\x7f",
        Edit::DeleteWordRight => b"\x1bd",
        Edit::DeleteToLineStart => b"\x15",
    })
}

pub fn resolve(preset: Preset, k: &Keystroke, state: State) -> Action {
    match lookup(preset, k) {
        Some(C::Select(_)) if state.full_screen => return xterm(k, state.app_cursor),
        Some(C::Select(motion)) => return Action::Select(motion),
        Some(C::Copy) => return Action::Copy,
        Some(C::CopySelection) if state.has_selection => return Action::Copy,
        Some(C::CopySelection) => {}
        Some(C::Paste) => return Action::Paste,
        Some(C::SelectAll) => return Action::SelectAll,
        Some(C::FindAtPrompt) if state.full_screen => return xterm(k, state.app_cursor),
        Some(C::Find | C::FindAtPrompt) => return Action::Find,
        Some(C::Zoom(zoom)) => return Action::Zoom(zoom),
        Some(C::Edit(edit)) => {
            return match at_prompt(edit, k) {
                Some(bytes) if !state.full_screen && !state.original_keys => {
                    Action::Send(bytes.to_vec())
                }
                _ => xterm(k, state.app_cursor),
            }
        }
        // Bound for the whole window, so they do not get here.
        Some(C::NextTab | C::PreviousTab | C::Settings | C::Shortcuts) => return Action::Ignore,
        Some(C::PageUp) => return Action::PageUp,
        Some(C::PageDown) => return Action::PageDown,
        None => {}
    }
    let m = k.modifiers;
    if m.platform {
        return Action::Ignore;
    }
    // Option composes characters on a Mac unless it is set to act as Alt.
    let composes = preset == Preset::Mac && !state.option_as_alt && m.alt && !m.control;
    if composes && k.key.chars().count() == 1 {
        return Action::Text;
    }
    match keys::encode(&k.key, m.control, m.alt, m.shift, state.app_cursor) {
        Some(bytes) => Action::Send(bytes),
        None => Action::Text,
    }
}

#[cfg(test)]
#[path = "keymap_tests.rs"]
mod tests;
