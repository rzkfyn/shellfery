//! The "Security" section of Settings (`settings/SecurityTab.tsx`), for the shell to mount.

use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::*;

use super::guard::{self, Security};
use super::two_factor;
use super::vault_dialog;
use super::widgets::{self, BIOMETRIC_NAME};
use crate::common::{connections, settings, theme};

/// The shell owns the bug report form; it opens it on this event.
pub struct ReportIssue;

pub struct SecuritySettings {
    security: Entity<Security>,
}

impl EventEmitter<ReportIssue> for SecuritySettings {}

impl SecuritySettings {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let security = guard::entity(cx);
        cx.observe(&security, |_, _, cx| cx.notify()).detach();
        cx.observe(&connections::entity(cx), |_, _, cx| cx.notify())
            .detach();
        guard::refresh(cx);
        Self { security }
    }
}

impl Render for SecuritySettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let vault = connections::read(cx).vault_status.clone();
        let security = self.security.read(cx);
        let (totp, biometric, available) = (
            security.totp.enabled,
            security.biometric_enabled,
            security.biometric_available,
        );
        let reports = settings::get(cx).send_crash_reports;

        let row = |title: SharedString, state: Div, note: &'static str| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_color(rgb(ui.line))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().flex().gap_2().child(title).child(state))
                        .child(widgets::muted(note, cx)),
                )
        };
        let on_off = |on: bool, label: &'static str, off: &'static str| {
            if on {
                widgets::status(theme::current(cx).ui.success, label)
            } else {
                widgets::muted(off, cx).text_size(px(11.))
            }
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child("Manage app lock, hardware passkeys, and AES-256 disk encryption protecting your saved credentials.")
            .child(
                div()
                    .rounded_md()
                    .bg(rgb(ui.app))
                    .border_1()
                    .border_color(rgb(ui.line))
                    .child(
                        row(
                            "Master Password Vault".into(),
                            on_off(
                                vault.is_encrypted,
                                if vault.is_unlocked { "Unlocked" } else { "Locked" },
                                "Unencrypted",
                            ),
                            "AES-256-GCM encryption with PBKDF2 key derivation for saved passwords",
                        )
                        .child(
                            Button::new("manage-vault")
                                .small()
                                .label("Manage Vault")
                                .on_click(|_, window, cx| {
                                    window.close_all_dialogs(cx);
                                    window.defer(cx, vault_dialog::open);
                                }),
                        ),
                    )
                    .child(row(
                        format!("{BIOMETRIC_NAME} / Passkey").into(),
                        on_off(
                            biometric,
                            "Active",
                            if available { "Disabled" } else { "Not Configured" },
                        ),
                        "Hardware-backed biometric authentication",
                    ))
                    .child(
                        row(
                            "Two-Factor Authentication".into(),
                            on_off(totp, "Active", "Disabled"),
                            "Time-based one-time password (TOTP) app lock",
                        )
                        .child(
                            Button::new("configure-totp")
                                .small()
                                .label("Configure 2FA")
                                .on_click(|_, window, cx| {
                                    window.close_all_dialogs(cx);
                                    window.defer(cx, |window, cx| two_factor::open(window, cx, None));
                                }),
                        ),
                    )
                    .child(
                        row(
                            "Send anonymous crash reports".into(),
                            div(),
                            "Helps improve ShellFerry stability by sending sanitized error logs to CrashPulse. No personal data or credentials are ever collected.",
                        )
                        .child(
                            Switch::new("crash-reports")
                                .checked(reports)
                                .on_click(|checked, _, cx| {
                                    let checked = *checked;
                                    settings::update(cx, |s| s.send_crash_reports = checked);
                                }),
                        ),
                    )
                    .child(
                        row(
                            "Feedback & Diagnostics".into(),
                            div(),
                            "Encountered a bug or want to suggest an improvement? Send a report directly.",
                        )
                        .border_b_0()
                        .child(
                            Button::new("report-issue")
                                .small()
                                .label("Report an issue or send feedback")
                                .on_click(cx.listener(|_, _, window, cx| {
                                    window.close_all_dialogs(cx);
                                    cx.emit(ReportIssue);
                                })),
                        ),
                    ),
            )
    }
}
