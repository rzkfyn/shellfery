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
mod shortcuts;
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

use crate::common::settings::KeymapChoice;
use crate::common::state::{self, AppState, Panel, Session};
use crate::terminal::{Command, Preset, SHORTCUTS};

const REPO_URL: &str = "https://github.com/rzkfyn/openterm";

gpui_kit::actions!(
    shellferry_shell,
    [OpenSettings, OpenShortcuts, NextTab, PreviousTab]
);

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

/// The tab `by` places from the active one, wrapping around. From the dashboard, the first or
/// the last.
fn tab_after(sessions: &[Session], active: Option<&str>, by: isize) -> Option<String> {
    let count = sessions.len() as isize;
    let next = match sessions.iter().position(|s| Some(s.id()) == active) {
        Some(at) => at as isize + by,
        None if by > 0 => 0,
        None => -1,
    };
    let found = sessions.get(next.checked_rem_euclid(count)? as usize)?;
    Some(found.id().to_string())
}

fn switch_tab(by: isize, window: AnyWindowHandle, cx: &mut App) {
    // The window is busy dispatching the key.
    cx.defer(move |cx| {
        let _ = window.update(cx, |_, window, cx| {
            if locked(cx) || window.has_active_dialog(cx) || window.has_active_sheet(cx) {
                return;
            }
            let state = state::read(cx);
            let Some(id) = tab_after(&state.sessions, state.active.as_deref(), by) else {
                return;
            };
            state::update(cx, |s| {
                close_security(s);
                s.active = Some(id);
            });
        });
    });
}

/// Bound for the whole window, so they work wherever the focus is.
fn bind_window_keys(window: AnyWindowHandle, cx: &mut App) {
    // These are the same on Windows and Linux, so the keymap setting does not matter.
    let preset = Preset::current(KeymapChoice::Auto);
    for shortcut in SHORTCUTS {
        for chord in shortcut.chords(preset) {
            cx.bind_keys([match shortcut.command {
                Command::NextTab => KeyBinding::new(chord, NextTab, None),
                Command::PreviousTab => KeyBinding::new(chord, PreviousTab, None),
                Command::Settings => KeyBinding::new(chord, OpenSettings, None),
                Command::Shortcuts => KeyBinding::new(chord, OpenShortcuts, None),
                _ => continue,
            }]);
        }
    }
    cx.on_action(move |_: &NextTab, cx| switch_tab(1, window, cx));
    cx.on_action(move |_: &PreviousTab, cx| switch_tab(-1, window, cx));
    cx.on_action(move |_: &OpenShortcuts, cx| {
        // The window is busy dispatching the key.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                shortcuts::toggle(locked(cx), window, cx)
            });
        });
    });
}

/// Launch-time work, started by the header because `main.rs` belongs to the skeleton.
fn start(window: &mut Window, cx: &mut App) {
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
    bind_window_keys(window.window_handle(), cx);
    update::init(cx);
    #[cfg(feature = "update-test")]
    self_update::start_by_itself(window, cx);
    if std::env::args_os().any(|a| a == UPDATE_FAILED) {
        self_update::setup_failed(cx);
    }
    // Not before the window root exists.
    window.defer(cx, first_launch::run);
}

#[cfg(test)]
mod tests {
    use shellferry_core::models::{AuthType, SessionConfig};

    use super::{tab_after, Session};

    #[test]
    fn tab_switching_wraps_around() {
        let tabs = ["a", "b", "c"].map(|id| {
            Session::new(SessionConfig {
                id: Some(id.into()),
                name: id.into(),
                host: "example.invalid".into(),
                port: 22,
                username: "user".into(),
                auth_type: AuthType::Password,
                password: None,
                private_key_path: None,
                passphrase: None,
            })
        });
        let go = |active, by| tab_after(&tabs, active, by);
        assert_eq!(go(Some("c"), 1).as_deref(), Some("a"));
        assert_eq!(go(Some("a"), -1).as_deref(), Some("c"));
        assert_eq!(go(None, 1).as_deref(), Some("a"));
        assert_eq!(go(None, -1).as_deref(), Some("c"));
        assert_eq!(tab_after(&[], None, 1), None);
    }
}
