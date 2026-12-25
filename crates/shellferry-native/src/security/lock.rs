//! The lock screen (`AppLockOverlay.tsx`) and the startup check screen. Drawn above dialogs and
//! menus; while it is up no key reaches anything behind it.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::{biometrics, totp};

use super::guard::{self, Gate};
use super::widgets::{self, BIOMETRIC_NAME};
use crate::common::{jobs, theme};

pub struct LockScreen {
    focus: FocusHandle,
    code: Entity<InputState>,
    gate: Gate,
    busy: bool,
    verifying_biometric: bool,
    error: Option<String>,
    /// What had focus when the app locked.
    previous: Option<FocusHandle>,
    _keys: Subscription,
}

/// An authenticator code or a backup code typed in full, which submits by itself.
fn complete_code(input: &str) -> bool {
    let clean: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    (clean.len() == 6 && clean.bytes().all(|b| b.is_ascii_digit()))
        || (clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Editing keys that may carry Ctrl or Cmd while locked. Every other shortcut is swallowed.
fn editing_key(key: &str) -> bool {
    matches!(
        key,
        "a" | "c"
            | "v"
            | "x"
            | "y"
            | "z"
            | "left"
            | "right"
            | "backspace"
            | "delete"
            | "home"
            | "end"
    )
}

impl LockScreen {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let security = guard::entity(cx);
        cx.observe_in(&security, window, |view, _, window, cx| {
            view.follow_gate(window, cx)
        })
        .detach();
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("123456 or XXXX-XXXX"));
        cx.subscribe_in(&code, window, |view, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => view.submit(false, window, cx),
            InputEvent::Change => {
                view.error = None;
                if complete_code(&view.code.read(cx).value()) {
                    view.submit(true, window, cx);
                }
                cx.notify();
            }
            _ => {}
        })
        .detach();

        let view = cx.weak_entity();
        let handle = window.window_handle();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != handle {
                return;
            }
            guard::touch(cx);
            if !guard::is_locked(cx) {
                return;
            }
            let Some(view) = view.upgrade() else {
                return cx.stop_propagation();
            };
            let focus = view.read(cx).focus.clone();
            let key = &event.keystroke.key;
            let modifiers = event.keystroke.modifiers;
            if !focus.contains_focused(window, cx) {
                view.update(cx, |view, cx| view.take_focus(window, cx));
                cx.stop_propagation();
            } else if key == "tab" {
                // Walk the window's tab order until it lands inside the lock again.
                for _ in 0..500 {
                    if modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    if focus.contains_focused(window, cx) {
                        break;
                    }
                }
                if !focus.contains_focused(window, cx) {
                    view.update(cx, |view, cx| view.take_focus(window, cx));
                }
                cx.stop_propagation();
            } else if (modifiers.control || modifiers.platform)
                && !modifiers.alt
                && !editing_key(key)
            {
                cx.stop_propagation();
            }
        });

        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            focus,
            code,
            gate: Gate::Checking,
            busy: false,
            verifying_biometric: false,
            error: None,
            previous: None,
            _keys: keys,
        }
    }

    fn follow_gate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(gate) = guard::read(cx).map(|s| s.gate) else {
            return;
        };
        if gate != self.gate {
            // Before focus is read: closing a dialog hands focus back to what was behind it.
            crate::shell::set_locked(gate != Gate::Open, window, cx);
            self.gate = gate;
            self.busy = false;
            self.verifying_biometric = false;
            self.error = None;
            self.code
                .update(cx, |code, cx| code.set_value("", window, cx));
            match gate {
                Gate::Open => {
                    if let Some(previous) = self.previous.take() {
                        window.focus(&previous, cx);
                    } else {
                        window.blur(cx);
                    }
                }
                Gate::Locked => {
                    if !self.focus.contains_focused(window, cx) {
                        self.previous = window.focused(cx);
                    }
                    self.take_focus(window, cx);
                    // Hardware may have changed since startup.
                    guard::refresh(cx);
                }
                Gate::Checking => {}
            }
        }
        cx.notify();
    }

    fn code_shown(&self, cx: &App) -> bool {
        guard::read(cx)
            .is_some_and(|s| self.error_on_load(cx) || s.totp.enabled || s.totp.has_backup_codes)
    }

    fn error_on_load(&self, cx: &App) -> bool {
        guard::read(cx).is_some_and(|s| s.error.is_some())
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.gate == Gate::Locked && self.code_shown(cx) {
            self.code.update(cx, |code, cx| code.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn submit(&mut self, automatic: bool, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.code.read(cx).value().trim().to_string();
        if code.is_empty() || self.gate != Gate::Locked || (!automatic && self.busy) {
            return;
        }
        if !automatic {
            self.busy = true;
            self.error = None;
            cx.notify();
        }
        jobs::run(
            window,
            cx,
            jobs::locked(move || totp::validate_login_code(&code)),
            move |view, result, _, cx| {
                if !automatic {
                    view.busy = false;
                }
                match result {
                    Ok(true) => guard::unlock(cx),
                    Ok(false) if !automatic => {
                        view.error =
                            Some("Invalid authentication code or backup recovery code.".into())
                    }
                    Err(e) if !automatic => view.error = Some(e),
                    _ => {}
                }
                cx.notify();
            },
        );
    }

    fn biometric(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.verifying_biometric = true;
        self.error = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            || biometrics::request_biometric_verification("Unlock ShellFerry"),
            |view, result, _, cx| {
                view.verifying_biometric = false;
                if view.gate != Gate::Locked {
                    return;
                }
                match result {
                    Ok(true) => guard::unlock(cx),
                    Ok(false) => {
                        view.error = Some(format!(
                            "{BIOMETRIC_NAME} verification cancelled or failed."
                        ))
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn card(&self, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let security = guard::read(cx);
        let biometric = security.is_some_and(|s| s.biometric_available && s.biometric_enabled);
        let load_error = security.and_then(|s| s.error.clone());
        let code_shown = self.code_shown(cx);
        let biometric_only = !code_shown;
        let error = self.error.clone().or(load_error);
        let explanation = if biometric_only {
            format!("No authenticator app or recovery codes are configured. Unlock with {BIOMETRIC_NAME} / Passkey.")
        } else if biometric {
            format!(
                "Unlock with {BIOMETRIC_NAME} / Passkey or enter your 6-digit authenticator code."
            )
        } else {
            "Enter your 6-digit authenticator code or an 8-character backup recovery code to unlock."
                .into()
        };
        let empty = self.code.read(cx).value().trim().is_empty();

        div()
            .w(px(384.))
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .p_6()
            .rounded_xl()
            .bg(rgb(ui.surface_subtle))
            .border_1()
            .border_color(rgb(ui.line))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(56.))
                    .rounded_full()
                    .bg(Hsla::from(rgb(ui.accent)).opacity(0.1))
                    .border_1()
                    .border_color(Hsla::from(rgb(ui.accent)).opacity(0.2))
                    .child(widgets::icon(IconName::Lock, theme::current(cx).ui.accent).size_6()),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("ShellFerry Locked"),
            )
            .child(widgets::muted(explanation, cx).text_center())
            // Also offered when the recovery-code-less biometric lock is all there is.
            .when(biometric || biometric_only, |card| {
                card.child(
                    widgets::solid_button("lock-biometric", widgets::EMERALD, cx)
                        .w_full()
                        .icon(IconName::FingerprintPattern)
                        .label(if self.verifying_biometric {
                            "Verifying...".to_string()
                        } else {
                            format!("Unlock with {BIOMETRIC_NAME} / Passkey")
                        })
                        .disabled(self.verifying_biometric)
                        .on_click(cx.listener(|view, _, window, cx| view.biometric(window, cx))),
                )
            })
            .when(biometric && code_shown, |card| {
                card.child(widgets::muted("OR ENTER CODE", cx).text_size(px(11.)))
            })
            .when(code_shown, |card| {
                card.child(
                    Input::new(&self.code)
                        .w_full()
                        .aria_label("Authentication or backup recovery code"),
                )
            })
            .children(error.map(|e| widgets::error_box(e, cx).w_full()))
            .when(code_shown, |card| {
                card.child(
                    Button::new("lock-unlock")
                        .primary()
                        .w_full()
                        .label(if self.busy {
                            "Verifying..."
                        } else {
                            "Unlock App"
                        })
                        .disabled(self.busy || empty)
                        .on_click(
                            cx.listener(|view, _, window, cx| view.submit(false, window, cx)),
                        ),
                )
            })
    }
}

/// Any pointer use counts as activity, without covering or consuming anything.
fn activity() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |_, _, window, _| {
            window.on_mouse_event(|_: &MouseMoveEvent, _, _, cx| guard::touch(cx));
            window.on_mouse_event(|_: &MouseDownEvent, _, _, cx| guard::touch(cx));
            window.on_mouse_event(|_: &ScrollEvent, _, _, cx| guard::touch(cx));
        },
    )
    .absolute()
    .size_0()
}

impl Render for LockScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.gate == Gate::Open {
            return div().absolute().child(activity()).into_any_element();
        }
        // Opening a dialog redraws the window, so one that arrives late (a failed connect, a
        // background task) is closed here.
        if window.has_active_dialog(cx) {
            cx.defer_in(window, |view, window, cx| {
                if view.gate != Gate::Open {
                    window.close_all_dialogs(cx);
                    view.take_focus(window, cx);
                }
            });
        }
        let ui = theme::current(cx).ui;
        let shield = div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(ui.app))
            .text_color(rgb(theme::current(cx).ui.text))
            .text_size(px(12.));
        let shield = if self.gate == Gate::Checking {
            shield
                .gap_2()
                .child(Spinner::new())
                .child("Checking security settings…")
        } else {
            shield.child(self.card(cx))
        };
        // Above dialogs, menus, notifications and tooltips.
        deferred(shield)
            .with_priority(gpui_kit::base::TOP_PRIORITY + 2)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{complete_code, editing_key};

    #[test]
    fn only_full_codes_submit_themselves() {
        assert!(complete_code("123456"));
        assert!(complete_code("123 456"));
        assert!(complete_code("ABCD-2345"));
        assert!(!complete_code("12345"));
        assert!(!complete_code("ABCD-23"));
        assert!(!complete_code("abc!-2345"));
    }

    #[test]
    fn app_shortcuts_are_not_editing_keys() {
        assert!(editing_key("v"));
        assert!(!editing_key(","));
        assert!(!editing_key("t"));
    }
}
