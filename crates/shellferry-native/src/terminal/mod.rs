//! Owner: terminal (terminal view, find, context menu, Commands menu, History panel).

mod bar;
mod colors;
mod commands;
mod emulator;
mod find;
mod history;
mod input;
mod keymap;
mod keys;
mod layout;
mod links;
mod mouse;
mod paint;
mod pane;
mod screen;
mod scrollbar;
mod search;
mod select;
mod sessions;

use std::time::Duration;

use shellferry_core::ssh::ConnectOptions;

pub use history::HistoryPanel;
pub use keymap::{display as display_chord, Command, Preset, SHORTCUTS};
pub use pane::TerminalPane;
pub use sessions::open_output;

/// Poll the shell every millisecond right after activity, so echo is not held back.
pub fn connect_options() -> ConnectOptions {
    ConnectOptions {
        active_poll: Some(Duration::from_millis(1)),
        ..Default::default()
    }
}
