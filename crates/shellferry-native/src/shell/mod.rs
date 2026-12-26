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
mod self_update;
mod settings_dialog;
mod status_bar;
mod theme_picker;
mod update;
pub mod widgets;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

pub use dashboard::Dashboard;
pub use header::Header;
pub use self_update::{apply as apply_update, AFTER_UPDATE, APPLY_UPDATE, UPDATE_FAILED};
pub use status_bar::StatusBar;

use crate::common::state::{AppState, Panel};

const REPO_URL: &str = "https://github.com/rzkfyn/openterm";

gpui_kit::actions!(shellferry_shell, [OpenSettings]);

#[derive(Default)]
struct Locked(bool);

impl Global for Locked {}

fn locked(cx: &App) -> bool {
    // Until the app lock has read its settings, the app counts as locked.
    cx.try_global::<Locked>().is_none_or(|l| l.0)
}

/// For the app lock (security owner): while locked, no dialog of the shell stays or opens.
pub fn set_locked(value: bool, window: &mut Window, cx: &mut App) {
    let was_locked = locked(cx);
    cx.set_global(Locked(value));
    if value {
        window.close_all_dialogs(cx);
    } else if was_locked {
        // Whatever of the first launch is still pending.
        window.defer(cx, first_launch::run);
    }
}

fn close_security(state: &mut AppState) {
    if state.panel == Some(Panel::Security) {
        state.panel = None;
    }
}

/// The Windows setup failed after the app had quit.
fn update_failed(window: &mut Window, cx: &mut App) {
    dialogs::confirm(
        "Update Failed",
        "The update could not be installed. This version is unchanged.",
        "Open release page",
        false,
        |_, cx| cx.open_url(&format!("{REPO_URL}/releases")),
        window,
        cx,
    );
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
    #[cfg(feature = "update-test")]
    self_update::start_by_itself(window, cx);
    if std::env::args().any(|a| a == UPDATE_FAILED) {
        window.defer(cx, update_failed);
    }
    // Not before the window root exists.
    window.defer(cx, first_launch::run);
}
