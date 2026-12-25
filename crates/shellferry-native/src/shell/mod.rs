//! Owner: shell (dashboard, header and tabs, status bar, connection forms, settings, import,
//! themes and first-launch theme picker).

mod bug_report;
mod changelog;
mod connect;
mod connection_form;
mod dashboard;
pub mod dialogs;
mod exchange;
mod first_launch;
mod header;
mod import_export;
mod legacy_import;
mod osc7;
mod sanitize;
mod settings_dialog;
mod status_bar;
mod theme_picker;
mod update;
mod widgets;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

pub use dashboard::Dashboard;
pub use header::Header;
pub use status_bar::StatusBar;

use crate::common::state::{self, AppState, Panel};

const REPO_URL: &str = "https://github.com/rzkfyn/openterm";

gpui_kit::actions!(shellferry_shell, [OpenSettings]);

#[derive(Default)]
struct Locked(bool);

impl Global for Locked {}

fn locked(cx: &App) -> bool {
    cx.try_global::<Locked>().is_some_and(|l| l.0)
}

/// For the app lock (security owner): while locked, no dialog of the shell stays or opens.
#[allow(dead_code)]
pub fn set_locked(value: bool, window: &mut Window, cx: &mut App) {
    cx.set_global(Locked(value));
    if value {
        window.close_all_dialogs(cx);
    }
}

fn close_security(state: &mut AppState) {
    if state.panel == Some(Panel::Security) {
        state.panel = None;
    }
}

fn open_security(cx: &mut App) {
    state::update(cx, |s| s.panel = Some(Panel::Security));
}

/// Launch-time work, started by the header because `main.rs` belongs to the skeleton.
fn start(window: &mut Window, cx: &mut App) {
    // KeyBinding::new panics on GPUI's secondary- prefix.
    let key = if cfg!(target_os = "macos") {
        "cmd-,"
    } else {
        "ctrl-,"
    };
    cx.bind_keys([KeyBinding::new(key, OpenSettings, None)]);
    let handle = window.window_handle();
    cx.on_action(move |_: &OpenSettings, cx| {
        // The window is busy dispatching the key.
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                if !locked(cx) && !window.has_active_dialog(cx) {
                    settings_dialog::open(settings_dialog::Tab::Appearance, window, cx);
                }
            });
        });
    });
    update::init(cx);
    // Not before the window root exists.
    window.defer(cx, first_launch::run);
}
