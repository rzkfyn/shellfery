//! One terminal per session id, kept across tab switches and reconnects.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui_kit::{App, FocusHandle, Global};
use shellferry_core::ssh;

use super::emulator::{Emulator, Options};
use crate::common::events::Output;
use crate::common::settings::{self, CursorStyle, Settings};
use crate::common::state::{self, Status};

pub type Shared = Arc<FairMutex<Emulator>>;

pub struct Terminal {
    pub emulator: Shared,
    /// Size last accepted by the server for the current connection.
    sent: Option<(u32, u32)>,
    /// Has had a tab; dropped once the tab is gone.
    listed: bool,
}

#[derive(Default)]
pub struct Terminals {
    map: HashMap<String, Terminal>,
    /// The pane's focus, so other panels can hand the keyboard back to the terminal.
    pub focus: Option<FocusHandle>,
}

impl Global for Terminals {}

pub fn options(settings: &Settings) -> Options {
    Options {
        cursor_shape: match settings.cursor_style {
            CursorStyle::Block => CursorShape::Block,
            CursorStyle::Underline => CursorShape::Underline,
            CursorStyle::Bar => CursorShape::Beam,
        },
        cursor_blink: settings.cursor_blink,
        scrollback: settings.scrollback,
    }
}

/// Called before each connect, reconnects included, so keep one terminal per id. Returns the
/// parser for this session's output; it runs on the SSH reader thread.
pub fn open_output(session_id: &str, cx: &mut App) -> Output {
    let manager = state::core(cx).sessions;
    let options = options(settings::get(cx));
    let terminal = cx
        .default_global::<Terminals>()
        .map
        .entry(session_id.to_string())
        .or_insert_with(|| {
            let mut emulator = Emulator::new(manager, session_id, options);
            let banner = format!("\x1b[38;5;105m[ShellFerry]\x1b[0m Connected to session \x1b[38;5;222m{session_id}\x1b[0m\r\n\r\n");
            emulator.feed(banner.as_bytes());
            Terminal {
                emulator: Arc::new(FairMutex::new(emulator)),
                sent: None,
                listed: false,
            }
        });
    // A new connection starts with an 80x24 PTY.
    terminal.sent = None;
    let emulator = terminal.emulator.clone();
    Box::new(move |data| emulator.lock().feed(data.as_bytes()))
}

pub fn emulator(session_id: &str, cx: &App) -> Option<Shared> {
    let terminals = cx.try_global::<Terminals>()?;
    Some(terminals.map.get(session_id)?.emulator.clone())
}

/// Drops the terminals of closed tabs, tells connected servers their size and publishes the
/// working directories.
pub fn sync(cx: &mut App) {
    let sessions: Vec<(String, Status)> = state::read(cx)
        .sessions
        .iter()
        .map(|s| (s.id().to_string(), s.status))
        .collect();
    let manager = state::core(cx).sessions;
    let terminals = cx.default_global::<Terminals>();
    terminals.map.retain(|id, terminal| {
        let listed = sessions.iter().any(|(session, _)| session == id);
        // A second owner of the emulator is the output handler of a connect still running.
        let connecting = !terminal.listed && Arc::strong_count(&terminal.emulator) > 1;
        terminal.listed |= listed;
        listed || connecting
    });
    for (id, status) in &sessions {
        let Some(terminal) = terminals.map.get_mut(id) else {
            continue;
        };
        if *status != Status::Connected {
            terminal.sent = None;
            continue;
        }
        let size = {
            let emulator = terminal.emulator.lock();
            (
                emulator.term.columns() as u32,
                emulator.term.screen_lines() as u32,
            )
        };
        if terminal.sent != Some(size) && ssh::resize_pty(&manager, id, size.0, size.1).is_ok() {
            terminal.sent = Some(size);
        }
    }
    publish_cwd(cx);
}

/// Copies each terminal's OSC 7 directory into its session, where the file panes can see it.
pub fn publish_cwd(cx: &mut App) {
    let changed: Vec<(String, String)> = state::read(cx)
        .sessions
        .iter()
        .filter_map(|session| {
            let cwd = emulator(session.id(), cx)?.lock().cwd.clone()?;
            (session.cwd.as_ref() != Some(&cwd)).then(|| (session.id().to_string(), cwd))
        })
        .collect();
    if changed.is_empty() {
        return;
    }
    state::update(cx, |state| {
        for (id, cwd) in changed {
            if let Some(session) = state.sessions.iter_mut().find(|s| s.id() == id) {
                session.cwd = Some(cwd);
            }
        }
    });
}

/// Remembers the theme for colour queries answered on the reader thread.
pub fn set_theme(id: &str) {
    let index = crate::common::theme::PRESETS
        .iter()
        .position(|p| p.id == id)
        .unwrap_or(0);
    super::emulator::THEME.store(index, Ordering::Relaxed);
}
