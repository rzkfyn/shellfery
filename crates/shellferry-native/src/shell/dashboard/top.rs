//! The head of the dashboard page, and its locked and empty states. The vault, 2FA and passkey
//! controls open the security owner's dialogs.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::rows::{self, UNCATEGORIZED};
use super::Dashboard;
use crate::common::connections;
use crate::common::settings::{self, Settings};
use crate::security;
use crate::shell::widgets::{self, icon};
use crate::shell::{connection_form, import_export, settings_dialog};

impl Dashboard {
    pub(super) fn top(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let store = connections::read(cx);
        let status = store.vault_status.clone();
        let count = store.connections.len();
        let list_error = store.error.clone();
        let has_secrets = store
            .connections
            .iter()
            .any(|c| c.password.is_some() || c.passphrase.is_some());
        let folders: Vec<(String, usize)> = rows::folders(&store.connections)
            .into_iter()
            .map(|name| {
                let n = store
                    .connections
                    .iter()
                    .filter(|c| rows::folder_of(c) == name)
                    .count();
                (name.to_string(), n)
            })
            .collect();
        let loose = store
            .connections
            .iter()
            .filter(|c| rows::folder_of(c) == UNCATEGORIZED)
            .count();
        let locked = status.is_encrypted && !status.is_unlocked;
        let banner =
            !status.is_encrypted && !settings::get(cx).vault_banner_dismissed && has_secrets;
        let no_codes = !settings::get(cx).recovery_banner_dismissed
            && security::read(cx).is_some_and(|s| s.biometric_enabled && !s.totp.has_backup_codes);

        let segment =
            |id: &'static str, glyph: IconName, label: &'static str, tip: &'static str| {
                widgets::button(id)
                    .ghost()
                    .h(px(28.))
                    .icon(icon(glyph))
                    .label(label)
                    .tooltip(tip)
                    .on_click(|_, window, cx| security::open_vault(window, cx))
            };
        let vault_dot = if status.is_unlocked {
            ui.success
        } else {
            ui.warning
        };
        let (passkey_on, passkey_available, totp_on) = security::read(cx)
            .map_or((false, false, false), |s| {
                (s.biometric_enabled, s.biometric_available, s.totp.enabled)
            });
        // As in React: a dot when on, "Off" otherwise.
        let toggle = |id: &'static str,
                      glyph: IconName,
                      label: &'static str,
                      on: bool,
                      tip: SharedString| {
            widgets::button(id)
                .ghost()
                .h(px(28.))
                .icon(icon(glyph).text_color(rgb(if on { ui.text_dim } else { ui.text_muted })))
                .label(label)
                .tooltip(tip)
                .map(|b| {
                    if on {
                        b.child(div().size_1p5().rounded_full().bg(rgb(ui.success)))
                    } else {
                        b.child(widgets::off_mark(cx))
                    }
                })
        };
        let passkey_tip = if passkey_on {
            format!(
                "{} / Passkey is active (Click to disable)",
                security::BIOMETRIC_NAME
            )
        } else if passkey_available {
            format!("Enable {} / Passkey", security::BIOMETRIC_NAME)
        } else {
            format!(
                "Passkey not configured in OS ({})",
                security::BIOMETRIC_NAME
            )
        };
        let totp_tip = if totp_on {
            "2FA App Lock is active (Click to manage)"
        } else {
            "Enable 2FA App Lock"
        };
        let security = div()
            .flex()
            .items_center()
            .h(px(30.))
            .rounded_md()
            .bg(rgb(ui.surface))
            .border_1()
            .border_color(rgb(ui.line))
            .child(
                toggle(
                    "passkey",
                    IconName::FingerprintPattern,
                    "Passkey",
                    passkey_on,
                    passkey_tip.into(),
                )
                .on_click(|_, window, cx| security::toggle_passkey(window, cx)),
            )
            .child(
                toggle(
                    "totp",
                    IconName::Smartphone,
                    "2FA",
                    totp_on,
                    totp_tip.into(),
                )
                .on_click(|_, window, cx| security::open_two_factor(window, cx, None)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(segment(
                        "vault",
                        IconName::Shield,
                        "Vault",
                        "Master Password Vault",
                    ))
                    .map(|d| {
                        if status.is_encrypted {
                            d.child(div().mr_2().size_1p5().rounded_full().bg(rgb(vault_dot)))
                        } else {
                            d.child(widgets::off_mark(cx).mr_2())
                        }
                    }),
            )
            .when(status.is_encrypted && status.is_unlocked, |group| {
                group.child(
                    Button::new("lock-vault")
                        .ghost()
                        .xsmall()
                        .icon(icon(IconName::Lock))
                        .label("Lock")
                        .tooltip("Lock Vault now")
                        .on_click(|_, _, cx| connections::lock(cx)),
                )
            });

        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_4()
            .pb_6()
            .mb_8()
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size_10()
                            .rounded_lg()
                            .bg(rgb(ui.surface))
                            .border_1()
                            .border_color(rgb(ui.line))
                            .child(widgets::app_icon(28.)),
                    )
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("ShellFerry"),
                            )
                            .child(widgets::muted(cx).child("SSH Terminal & Dual SFTP Explorer")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2p5()
                    .child(security)
                    .child(
                        widgets::button("dashboard-settings")
                            .icon(icon(IconName::Settings))
                            .label("Settings")
                            .tooltip("Preferences & Typography Settings (Cmd/Ctrl+,)")
                            .on_click(|_, window, cx| {
                                settings_dialog::open(settings_dialog::Tab::Appearance, window, cx)
                            }),
                    )
                    .child(
                        widgets::button("import-export")
                            .icon(icon(IconName::ArrowUpDown))
                            .label("Import / Export")
                            .tooltip(if locked {
                                "Unlock Vault to Import / Export"
                            } else {
                                "Import or Export connections"
                            })
                            .on_click(move |_, window, cx| {
                                if locked {
                                    security::open_vault(window, cx);
                                } else {
                                    import_export::open(window, cx);
                                }
                            }),
                    )
                    .child(
                        widgets::button("dashboard-new")
                            .primary()
                            .icon(icon(IconName::Plus))
                            .label("New Connection")
                            .on_click(|_, window, cx| connection_form::open(None, window, cx)),
                    ),
            );

        let reminder = |colour: u32,
                        glyph: IconName,
                        title: &'static str,
                        text: SharedString,
                        action: Button,
                        dismiss: fn(&mut Settings)| {
            div()
                .mb_4()
                .p_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .rounded_lg()
                .border_1()
                .border_color(rgb(colour))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(icon(glyph).size_4().text_color(rgb(colour)))
                        .child(
                            div()
                                .child(
                                    div()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(colour))
                                        .child(title),
                                )
                                .child(widgets::muted(cx).child(text)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .child(action.h(px(26.)))
                        .child(
                            widgets::icon_button(title)
                                .icon(icon(IconName::X))
                                .accessibility_label("Dismiss reminder")
                                .tooltip("Dismiss reminder")
                                .on_click(move |_, _, cx| settings::update(cx, dismiss)),
                        ),
                )
        };
        let vault_reminder = banner.then(|| {
            reminder(
                ui.warning,
                IconName::ShieldAlert,
                "Protect Saved Passwords with Disk Encryption",
                "You have saved SSH credentials. Set an AES-256 Master Password to encrypt \
                 connection profiles at rest."
                    .into(),
                widgets::button("set-master")
                    .label("Set Master Password")
                    .on_click(|_, window, cx| security::open_vault(window, cx)),
                |s| s.vault_banner_dismissed = true,
            )
        });
        let recovery_reminder = no_codes.then(|| {
            reminder(
                ui.accent,
                IconName::KeyRound,
                "Generate Emergency Recovery Kit",
                format!(
                    "{} is enabled without emergency codes. Generate 8 backup codes to prevent \
                     lockout if your system credentials reset.",
                    security::BIOMETRIC_NAME
                )
                .into(),
                widgets::button("generate-codes")
                    .label("Generate Codes")
                    .on_click(|_, window, cx| security::open_two_factor(window, cx, None)),
                |s| s.recovery_banner_dismissed = true,
            )
        });

        let errors = div()
            .when_some(list_error, |d, error| {
                d.mb_4().child(
                    widgets::error_box(error, cx).child(
                        Button::new("reload")
                            .outline()
                            .xsmall()
                            .label("Retry")
                            .on_click(|_, _, cx| connections::load(cx)),
                    ),
                )
            })
            .when_some(self.error.clone(), |d, error| {
                d.mb_4().child(widgets::error_box(error, cx))
            });

        let search = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .mb_4()
            .child(
                div().flex_1().max_w(px(448.)).child(
                    widgets::input(&self.search, cx)
                        .bg(rgb(ui.surface))
                        .prefix(icon(IconName::Search).text_color(rgb(ui.text_muted)))
                        .aria_label("Search connection profiles"),
                ),
            )
            .child(
                widgets::muted(cx)
                    .font_family(widgets::MONO)
                    .child(format!("{count} saved")),
            );

        let chips = (!folders.is_empty()).then(|| {
            let chip =
                |ix: usize, folder: Option<String>, label: String, cx: &mut Context<Self>| {
                    let selected = self.folder == folder;
                    Button::new(("chip", ix))
                        .xsmall()
                        .h(px(24.))
                        .px_2p5()
                        .map(|b| if selected { b.primary() } else { b.outline() })
                        .label(label)
                        .selected(selected)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.folder = folder.clone();
                            cx.notify();
                        }))
                };
            let mut row = div()
                .id("folder-chips")
                .flex()
                .gap_1p5()
                .pb_1()
                .overflow_x_scroll()
                .child(chip(0, None, format!("All ({count})"), cx));
            let named = folders.len();
            for (ix, (name, n)) in folders.into_iter().enumerate() {
                let label = format!("{name} ({n})");
                row = row.child(chip(ix + 1, Some(name), label, cx).icon(icon(IconName::Folder)));
            }
            if loose > 0 {
                row = row.child(chip(
                    named + 1,
                    Some(UNCATEGORIZED.into()),
                    format!("{UNCATEGORIZED} ({loose})"),
                    cx,
                ));
            }
            row
        });

        div()
            .pt_8()
            .child(head)
            .children(vault_reminder)
            .children(recovery_reminder)
            .child(errors)
            .child(search)
            .children(chips)
    }
}

pub(super) fn locked(cx: &App) -> Div {
    let ui = widgets::ui(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_4()
        .py_12()
        .px_8()
        .rounded_lg()
        .bg(rgb(ui.surface))
        .border_1()
        .border_color(rgb(ui.line))
        .child(icon(IconName::Lock).size_8().text_color(rgb(ui.warning)))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("Vault is Locked"),
        )
        .child(widgets::muted(cx).max_w(px(384.)).text_center().child(
            "Your connection profiles and credentials are securely encrypted with AES-256-GCM. \
             Enter your master password to unlock.",
        ))
        .child(
            widgets::button("unlock-vault")
                .primary()
                .icon(icon(IconName::LockOpen))
                .label("Unlock Vault")
                .on_click(|_, window, cx| security::open_vault(window, cx)),
        )
}

pub(super) fn empty(searching: bool, cx: &App) -> Div {
    let ui = widgets::ui(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .py_12()
        .px_4()
        .rounded_lg()
        .border_1()
        .border_dashed()
        .border_color(rgb(ui.line))
        .child(
            icon(IconName::Server)
                .size_8()
                .mb_2()
                .text_color(rgb(ui.text_muted)),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ui.text_dim))
                .child("No connection profiles"),
        )
        .child(widgets::muted(cx).mt_1().child(if searching {
            "No matches for your search."
        } else {
            "Add your first SSH target to get started."
        }))
}
