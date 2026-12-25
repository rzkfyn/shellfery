//! `SecurityTab.tsx`. The vault, biometric and TOTP rows are the security owner's: replace the
//! bodies of `vault_controls`, `biometric_controls` and `totp_controls` (see ARCHITECTURE.md).

use gpui_kit::component::button::Button;
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::*;

use crate::common::{connections, settings};
use crate::shell::widgets;
use crate::shell::{bug_report, open_security};

/// Closes Settings and shows the Security view.
fn manage(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .outline()
        .small()
        .label(label)
        .on_click(|_, window, cx| {
            window.close_dialog(cx);
            open_security(cx);
        })
}

/// Mount point: master password vault.
fn vault_controls(_: &mut Window, cx: &mut App) -> Div {
    let status = &connections::read(cx).vault_status;
    let state = if !status.is_encrypted {
        "Unencrypted"
    } else if status.is_unlocked {
        "Unlocked"
    } else {
        "Locked"
    };
    widgets::setting_row(
        format!("Master Password Vault · {state}"),
        "AES-256-GCM encryption with PBKDF2 key derivation for saved passwords",
        manage("manage-vault", "Manage Vault"),
        cx,
    )
}

/// Mount point: biometrics and passkey.
fn biometric_controls(_: &mut Window, cx: &mut App) -> Div {
    widgets::setting_row(
        "Passkey",
        "Hardware-backed biometric authentication",
        manage("manage-passkey", "Manage Passkey"),
        cx,
    )
}

/// Mount point: two-factor app lock.
fn totp_controls(_: &mut Window, cx: &mut App) -> Div {
    widgets::setting_row(
        "Two-Factor Authentication",
        "Time-based one-time password (TOTP) app lock",
        manage("manage-totp", "Configure 2FA"),
        cx,
    )
}

pub(super) fn tab(window: &mut Window, cx: &mut App) -> Div {
    let ui = widgets::ui(cx);
    let row = |content: Div| content.p_3().border_b_1().border_color(rgb(ui.line));
    let send = settings::get(cx).send_crash_reports;
    let rows = [
        vault_controls(window, cx),
        biometric_controls(window, cx),
        totp_controls(window, cx),
    ];
    let crash = widgets::setting_row(
        "Send anonymous crash reports",
        "Helps improve ShellFerry stability by sending sanitized error logs to CrashPulse. No \
         personal data or credentials are ever collected.",
        widgets::switch(
            "crash-reports",
            "Send anonymous crash reports",
            send,
            |value, _, cx| settings::update(cx, |s| s.send_crash_reports = value),
        ),
        cx,
    );
    let feedback = widgets::setting_row(
        "Feedback & Diagnostics",
        "Encountered a bug or want to suggest an improvement? Send a report directly.",
        Button::new("report")
            .outline()
            .small()
            .label("Report an issue or send feedback")
            .on_click(|_, window, cx| {
                window.close_dialog(cx);
                bug_report::open(window, cx);
            }),
        cx,
    );
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            "Manage app lock, hardware passkeys, and AES-256 disk encryption protecting your \
             saved credentials.",
        )
        .child(
            widgets::card(cx)
                .children(rows.map(row))
                .child(row(crash))
                .child(feedback.p_3()),
        )
}
