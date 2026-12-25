//! "Master Password Vault" (`VaultModal.tsx`).

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, Selectable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::vault::{self, VaultStatus};

use super::guard;
use super::modal::{self, Modal};
use super::widgets;
use crate::common::{connections, jobs, state, theme};
use crate::shell::widgets as controls;

const LOCKED_OUT: &str = "Too many failed attempts. Vault unlock locked for 30 seconds.";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Unlock,
    Setup,
    Change,
    Remove,
    Recover,
    ShowKey,
}

struct VaultDialog {
    mode: Mode,
    current: Entity<InputState>,
    new: Entity<InputState>,
    confirm: Entity<InputState>,
    recovery: Entity<InputState>,
    code: Entity<InputState>,
    /// The new emergency recovery key, shown once.
    key: String,
    saved: bool,
    copied: bool,
    busy: bool,
    error: Option<String>,
    success: Option<&'static str>,
}

pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| VaultDialog::new(window, cx));
    modal::show(view, 448., window, cx);
}

fn mode_for(status: &VaultStatus) -> Mode {
    if !status.is_encrypted {
        Mode::Setup
    } else if !status.is_unlocked {
        Mode::Unlock
    } else {
        Mode::Change
    }
}

fn check_new(new: &str, confirm: &str, label: &str) -> Result<(), String> {
    if new.chars().count() < 6 {
        Err(format!("{label} must be at least 6 characters."))
    } else if new != confirm {
        Err("New passwords do not match.".into())
    } else {
        Ok(())
    }
}

/// The lockout message goes when the lockout does; any other error stays.
fn end_lockout(error: &mut Option<String>) {
    if error.as_deref() == Some(LOCKED_OUT) {
        *error = None;
    }
}

fn field(label: &'static str, input: &Entity<InputState>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(label)
        .child(controls::input(input, cx).aria_label(label))
}

impl VaultDialog {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let security = guard::entity(cx);
        cx.observe(&security, |_, _, cx| cx.notify()).detach();
        let mut input = |placeholder: &'static str, masked: bool, cx: &mut Context<Self>| {
            let state = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .masked(masked)
            });
            cx.subscribe_in(&state, window, |_, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            state
        };
        let view = Self {
            mode: mode_for(&connections::read(cx).vault_status),
            current: input("••••••••", true, cx),
            new: input("At least 6 characters", true, cx),
            confirm: input("••••••••", true, cx),
            recovery: input("OT-XXXX-XXXX-XXXX-XXXX", false, cx),
            code: input("6-digit code or backup code", false, cx),
            key: String::new(),
            saved: false,
            copied: false,
            busy: false,
            error: None,
            success: None,
        };
        // Reopened while locked out: the wait still has to count down.
        if security.read(cx).vault_wait() > 0 {
            view.count_down(cx);
        }
        view
    }

    fn value(input: &Entity<InputState>, cx: &App) -> String {
        input.read(cx).value().to_string()
    }

    fn switch(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        self.error = None;
        self.focus_first(window, cx);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.success = None;
        let checked = match self.mode {
            Mode::Unlock => return self.unlock(window, cx),
            Mode::Remove => return self.remove(window, cx),
            Mode::ShowKey => return,
            Mode::Setup => check_new(
                &Self::value(&self.new, cx),
                &Self::value(&self.confirm, cx),
                "Master password",
            ),
            Mode::Change => check_new(
                &Self::value(&self.new, cx),
                &Self::value(&self.confirm, cx),
                "Master password",
            )
            .and_then(|()| {
                if Self::value(&self.current, cx).is_empty() {
                    Err("Current master password is required.".into())
                } else {
                    Ok(())
                }
            }),
            Mode::Recover => {
                if Self::value(&self.recovery, cx).trim().is_empty() {
                    Err("Emergency recovery key is required.".into())
                } else {
                    check_new(
                        &Self::value(&self.new, cx),
                        &Self::value(&self.confirm, cx),
                        "New master password",
                    )
                }
            }
        };
        if let Err(e) = checked {
            self.error = Some(e);
            return cx.notify();
        }

        let vault = state::core(cx).vault;
        let new = Self::value(&self.new, cx);
        let old = (self.mode == Mode::Change).then(|| Self::value(&self.current, cx));
        let recover = (self.mode == Mode::Recover).then(|| {
            (
                Self::value(&self.recovery, cx).trim().to_string(),
                Self::value(&self.code, cx).trim().to_string(),
            )
        });
        self.busy = true;
        self.error = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            jobs::locked(move || match recover {
                Some((key, code)) => vault::recover_vault(
                    &vault,
                    &key,
                    (!code.is_empty()).then_some(code.as_str()),
                    &new,
                ),
                None => vault::set_master_password(&vault, old.as_deref(), &new),
            }),
            |view, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(key) => {
                        view.clear(window, cx);
                        view.key = key;
                        view.saved = false;
                        view.copied = false;
                        view.mode = Mode::ShowKey;
                        guard::update(cx, |s| s.vault_reset());
                        connections::load(cx);
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for input in [
            &self.current,
            &self.new,
            &self.confirm,
            &self.recovery,
            &self.code,
        ] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    fn unlock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = Self::value(&self.current, cx);
        if password.is_empty() || guard::read(cx).is_some_and(|s| s.vault_wait() > 0) {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let (view, handle) = (cx.weak_entity(), window.window_handle());
        connections::unlock(password, cx, move |result, cx| {
            // Counted even if the dialog was closed while the key was derived.
            let left = match &result {
                Ok(()) => {
                    guard::update(cx, |s| s.vault_reset());
                    0
                }
                Err(_) => guard::update(cx, |s| s.vault_failed()),
            };
            let _ = handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |view, cx| {
                    view.busy = false;
                    match result {
                        Ok(()) => window.close_dialog(cx),
                        Err(_) if left == 0 => {
                            view.error = Some(LOCKED_OUT.into());
                            view.count_down(cx);
                        }
                        Err(e) => {
                            view.error = Some(format!(
                                "{e} ({left} attempt{} remaining before temporary lockout)",
                                if left == 1 { "" } else { "s" }
                            ))
                        }
                    }
                    cx.notify();
                });
            });
        });
    }

    /// Redraws once a second while the lockout runs.
    fn count_down(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let waiting = view.update(cx, |view, cx| {
                let waiting = guard::read(cx).is_some_and(|s| s.vault_wait() > 0);
                if !waiting {
                    end_lockout(&mut view.error);
                }
                cx.notify();
                waiting
            });
            if !matches!(waiting, Ok(true)) {
                return;
            }
        })
        .detach();
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = Self::value(&self.current, cx);
        if password.is_empty() {
            self.error = Some("Current master password is required.".into());
            return cx.notify();
        }
        let vault = state::core(cx).vault;
        self.busy = true;
        self.error = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            jobs::locked(move || vault::remove_master_password(&vault, &password)),
            |view, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        view.success = Some("Vault decrypted. Master password removed.");
                        view.clear(window, cx);
                        connections::load(cx);
                        cx.spawn_in(window, async move |view, cx| {
                            cx.background_executor().timer(Duration::from_secs(1)).await;
                            let _ = view.update_in(cx, |_, window, cx| window.close_dialog(cx));
                        })
                        .detach();
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn actions(&self, label: &'static str, ready: bool, cx: &mut Context<Self>) -> Div {
        let submit = if self.mode == Mode::Remove {
            widgets::solid_button("vault-submit", widgets::ROSE, cx)
        } else if self.mode == Mode::Recover {
            widgets::solid_button("vault-submit", widgets::AMBER, cx)
        } else {
            controls::button("vault-submit").primary()
        };
        div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                controls::button("vault-cancel")
                    .ghost()
                    .label("Cancel")
                    .disabled(self.busy)
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                submit
                    .label(label)
                    .disabled(self.busy || !ready)
                    .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
            )
    }

    fn link(&self, label: &'static str, mode: Mode, cx: &mut Context<Self>) -> Button {
        controls::button(label)
            .link()
            .label(label)
            .on_click(cx.listener(move |view, _, window, cx| view.switch(mode, window, cx)))
    }

    fn body(&mut self, status: &VaultStatus, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let filled = |input: &Entity<InputState>, cx: &App| !input.read(cx).value().is_empty();
        let messages = |d: Div| {
            d.children(self.error.clone().map(|e| widgets::error_box(e, cx)))
                .children(self.success.map(|t| widgets::success_box(t, cx)))
        };
        let form = div().flex().flex_col().gap_3();
        match self.mode {
            Mode::Unlock => {
                let wait = guard::read(cx).map_or(0, |s| s.vault_wait());
                let ready = filled(&self.current, cx) && wait == 0;
                form.child(
                    "Enter your master password to decrypt saved SSH profiles and credentials.",
                )
                .when(wait > 0, |f| {
                    f.child(widgets::warning_box(
                        format!("Temporary lockout active: wait {wait}s before trying again."),
                        cx,
                    ))
                })
                .child(field("Master Password", &self.current, cx))
                .map(messages)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(self.link("Forgot Password? Recover", Mode::Recover, cx))
                        .child(self.actions(
                            if self.busy {
                                "Decrypting..."
                            } else {
                                "Unlock Vault"
                            },
                            ready,
                            cx,
                        )),
                )
            }
            Mode::Setup | Mode::Change => {
                let setup = self.mode == Mode::Setup;
                let ready = filled(&self.new, cx);
                form.child(if setup {
                    "Protect all saved hosts, passwords, and private keys with a master password (PBKDF2-SHA256 + AES-256-GCM)."
                } else {
                    "Enter your existing master password and set a new one."
                })
                .when(status.is_encrypted, |f| {
                    f.child(field("Current Master Password", &self.current, cx))
                })
                .child(field("New Master Password", &self.new, cx))
                .child(field("Confirm New Password", &self.confirm, cx))
                .map(messages)
                .child(self.actions(
                    match (self.busy, setup) {
                        (true, _) => "Encrypting...",
                        (false, true) => "Enable Vault",
                        (false, false) => "Update Password",
                    },
                    ready,
                    cx,
                ))
            }
            Mode::Remove => {
                let ready = filled(&self.current, cx);
                form.child(widgets::error_box(
                    "Warning: Disabling the vault will save your profiles in unencrypted plaintext on disk.", cx))
                .child(field("Current Master Password", &self.current, cx))
                .map(messages)
                .child(self.actions(
                    if self.busy { "Decrypting..." } else { "Disable & Decrypt Vault" },
                    ready,
                    cx,
                ))
            }
            Mode::Recover => {
                let ready =
                    !self.recovery.read(cx).value().trim().is_empty() && filled(&self.new, cx);
                form.child(widgets::warning_box(
                    "Emergency Vault Recovery. Enter your emergency recovery key to regain access to your encrypted connection profiles and set a new master password.", cx))
                .child(field("Emergency Recovery Key", &self.recovery, cx))
                .child(field("2FA Authenticator Code (Optional / if 2FA is active)", &self.code, cx))
                .child(field("New Master Password", &self.new, cx))
                .child(field("Confirm New Password", &self.confirm, cx))
                .map(messages)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(self.link("Back to Unlock", Mode::Unlock, cx))
                        .child(self.actions(
                            if self.busy { "Recovering..." } else { "Recover Vault" },
                            ready,
                            cx,
                        )),
                )
            }
            Mode::ShowKey => {
                let key = self.key.clone();
                form.child(widgets::success_box(
                    "Vault Encrypted Successfully! Save your Emergency Recovery Key now. If you ever forget your master password, this key is the only way to recover your saved profiles.", cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .p_3()
                        .rounded_md()
                        .bg(rgb(ui.app))
                        .border_1()
                        .border_color(rgb(ui.line))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .items_center()
                                .child("Emergency Recovery Key")
                                .child(
                                    Button::new("copy-key")
                                        .ghost()
                                        .xsmall()
                                        .icon(if self.copied { IconName::Check } else { IconName::Copy })
                                        .label(if self.copied { "Copied!" } else { "Copy" })
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            widgets::copy(key.clone(), cx);
                                            view.copied = true;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_center()
                                .p_2()
                                .font_family("Consolas")
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(theme::current(cx).ui.warning))
                                .child(self.key.clone()),
                        ),
                )
                .child(
                    Checkbox::new("key-saved").xsmall()
                        .label("I have copied and securely saved this recovery key.")
                        .checked(self.saved)
                        .on_click(cx.listener(|view, checked: &bool, _, cx| {
                            view.saved = *checked;
                            cx.notify();
                        })),
                )
                .child(
                    div().flex().justify_end().child(
                        controls::button("key-done")
                            .primary()
                            .label("Done")
                            .disabled(!self.saved)
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
            }
        }
    }
}

impl Modal for VaultDialog {
    fn dismissible(&self) -> bool {
        // Not while busy either: the key that is being made could never be shown.
        self.mode != Mode::ShowKey && !self.busy
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The key screen closes by its button only, and `success` is about to close by itself.
        if self.success.is_none() {
            self.submit(window, cx);
        }
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = match self.mode {
            Mode::Unlock | Mode::Change | Mode::Remove => &self.current,
            Mode::Setup => &self.new,
            Mode::Recover => &self.recovery,
            Mode::ShowKey => return,
        };
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Render for VaultDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = connections::read(cx).vault_status.clone();
        let (color, label) = match (status.is_encrypted, status.is_unlocked) {
            (false, _) => (theme::current(cx).ui.text_muted, "Unencrypted (Plaintext)"),
            (true, true) => (theme::current(cx).ui.success, "Unlocked · AES-256-GCM"),
            (true, false) => (theme::current(cx).ui.warning, "Locked"),
        };
        let header = widgets::header(
            "Master Password Vault",
            widgets::status(color, label),
            self.dismissible(),
            cx,
        );
        let tabs = (status.is_encrypted
            && status.is_unlocked
            && matches!(self.mode, Mode::Change | Mode::Remove))
        .then(|| {
            div().flex().gap_1().children(
                [
                    (Mode::Change, "Change Password"),
                    (Mode::Remove, "Disable Vault"),
                ]
                .map(|(mode, label)| {
                    controls::button(label)
                        .ghost()
                        .flex_1()
                        .label(label)
                        .selected(self.mode == mode)
                        .on_click(
                            cx.listener(move |view, _, window, cx| view.switch(mode, window, cx)),
                        )
                }),
            )
        });
        let body = self.body(&status, cx);
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .children(tabs)
            .child(
                div()
                    .id("vault-body")
                    .max_h(controls::dialog_height(window, 480.) - px(110.))
                    .overflow_y_scroll()
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    use shellferry_core::vault::VaultStatus;

    use super::{check_new, end_lockout, mode_for, Mode, LOCKED_OUT};

    #[test]
    fn the_dialog_opens_on_the_right_page() {
        let status = |is_encrypted, is_unlocked| VaultStatus {
            is_encrypted,
            is_unlocked,
            has_recovery_escrow: false,
        };
        assert!(mode_for(&status(false, true)) == Mode::Setup);
        assert!(mode_for(&status(true, false)) == Mode::Unlock);
        assert!(mode_for(&status(true, true)) == Mode::Change);
    }

    #[test]
    fn only_the_lockout_message_ends_with_the_lockout() {
        let mut error = Some(LOCKED_OUT.to_string());
        end_lockout(&mut error);
        assert_eq!(error, None);
        let mut error = Some("Emergency recovery key is required.".to_string());
        end_lockout(&mut error);
        assert!(error.is_some());
    }

    #[test]
    fn new_passwords_need_six_characters_and_a_match() {
        assert!(check_new("12345", "12345", "Master password").is_err());
        assert!(check_new("123456", "123457", "Master password").is_err());
        assert!(check_new("123456", "123456", "Master password").is_ok());
    }
}
