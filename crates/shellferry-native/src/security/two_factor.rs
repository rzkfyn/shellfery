//! "App Security & 2FA" (`TotpModal.tsx`).

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::{biometrics, totp};

use super::guard::{self, Security};
use super::modal::{self, Modal};
use super::widgets::{self, BIOMETRIC_NAME};
use crate::common::{jobs, theme};

const IDLE_PRESETS: [(u32, &str); 5] = [
    (5, "5 Minutes"),
    (15, "15 Minutes (Default)"),
    (30, "30 Minutes"),
    (60, "1 Hour"),
    (0, "Disabled (Manual only)"),
];
const MAX_IDLE_MINS: u32 = 1440;

struct Setup {
    secret: String,
    qr: Option<(usize, Vec<bool>)>,
}

type OnEnabled = Box<dyn FnOnce(&mut Window, &mut App)>;

struct TwoFactor {
    security: Entity<Security>,
    setup: Option<Setup>,
    verify: Entity<InputState>,
    disable: Entity<InputState>,
    minutes: Entity<InputState>,
    custom: bool,
    codes: Option<Vec<String>>,
    needs_recovery: bool,
    busy: bool,
    verifying: bool,
    copied: bool,
    error: Option<String>,
    on_enabled: Option<OnEnabled>,
}

/// Opens the dialog. `on_enabled` runs once, right after an authenticator was set up.
pub fn open(window: &mut Window, cx: &mut App, on_enabled: Option<OnEnabled>) {
    let view = cx.new(|cx| TwoFactor::new(on_enabled, window, cx));
    modal::show(view, 448., window, cx);
}

/// A custom idle time in the allowed range; anything unreadable means the default.
fn idle_minutes(text: &str) -> u32 {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map_or(15, |n| n.round().clamp(1., f64::from(MAX_IDLE_MINS)) as u32)
}

fn setup() -> Setup {
    let info = totp::generate_new_totp_secret();
    let qr = qrcode::QrCode::new(&info.uri).ok().map(|code| {
        let dark = code
            .to_colors()
            .into_iter()
            .map(|c| c == qrcode::Color::Dark)
            .collect();
        (code.width(), dark)
    });
    Setup {
        secret: info.secret,
        qr,
    }
}

fn qr_code(width: usize, dark: Vec<bool>) -> impl IntoElement {
    div().p(px(6.)).rounded_md().bg(rgb(0xffffff)).child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let cell = bounds.size.width / width as f32;
                for (i, _) in dark.iter().enumerate().filter(|(_, d)| **d) {
                    let origin = point(
                        bounds.left() + cell * (i % width) as f32,
                        bounds.top() + cell * (i / width) as f32,
                    );
                    // Overlap by a hair so no seams show between modules.
                    let side = cell + px(0.5);
                    window.paint_quad(fill(Bounds::new(origin, size(side, side)), rgb(0)));
                }
            },
        )
        .size(px(132.)),
    )
}

impl TwoFactor {
    fn new(on_enabled: Option<OnEnabled>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let security = guard::entity(cx);
        cx.observe(&security, |_, _, cx| cx.notify()).detach();
        guard::refresh(cx);

        let config = security.read(cx).totp.clone();
        let mins = config.idle_timeout_mins;
        let verify = cx.new(|cx| InputState::new(window, cx).placeholder("123456"));
        let disable = cx
            .new(|cx| InputState::new(window, cx).placeholder("Enter 6-digit code or backup code"));
        let minutes = cx.new(|cx| InputState::new(window, cx).default_value(mins.to_string()));
        cx.subscribe_in(
            &verify,
            window,
            |view, input, event, window, cx| match event {
                InputEvent::Change => {
                    let value = input.read(cx).value().to_string();
                    let digits: String =
                        value.chars().filter(char::is_ascii_digit).take(6).collect();
                    if digits != value {
                        input.update(cx, |input, cx| input.set_value(digits, window, cx));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => view.enable(window, cx),
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(&disable, window, |view, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => view.disable_totp(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&minutes, window, |view, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) && view.custom {
                view.commit_minutes(window, cx);
            }
        })
        .detach();

        Self {
            setup: (!config.enabled).then(setup),
            custom: !IDLE_PRESETS.iter().any(|(m, _)| *m == mins),
            security,
            verify,
            disable,
            minutes,
            codes: None,
            needs_recovery: false,
            busy: false,
            verifying: false,
            copied: false,
            error: None,
            on_enabled,
        }
    }

    fn enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.verify.read(cx).value().to_string();
        let Some(secret) = self.setup.as_ref().map(|s| s.secret.clone()) else {
            return;
        };
        if code.len() != 6 || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            jobs::locked(move || totp::enable_totp(&secret, &code)),
            |view, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(codes) => {
                        view.codes = Some(codes);
                        view.copied = false;
                        guard::update(cx, |s| {
                            s.totp.enabled = true;
                            s.totp.has_backup_codes = true;
                        });
                        guard::refresh(cx);
                        if let Some(done) = view.on_enabled.take() {
                            // Behind this dialog, which still shows the codes.
                            done(window, cx);
                        }
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn disable_totp(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let code = self.disable.read(cx).value().to_string();
        if code.is_empty() || self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        jobs::run(
            window,
            cx,
            jobs::locked(move || totp::disable_totp(&code)),
            |view, result, window, cx| {
                view.busy = false;
                match result {
                    Ok(()) => {
                        view.disable
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        guard::update(cx, |s| {
                            s.totp.enabled = false;
                            s.totp.has_backup_codes = false;
                        });
                        guard::refresh(cx);
                        if view.security.read(cx).biometric_enabled {
                            view.needs_recovery = true;
                        } else {
                            window.close_dialog(cx);
                        }
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn set_idle(&mut self, mins: u32, window: &mut Window, cx: &mut Context<Self>) {
        guard::update(cx, |s| s.totp.idle_timeout_mins = mins);
        jobs::run(
            window,
            cx,
            jobs::locked(move || totp::update_idle_timeout(mins)),
            |view, result, _, cx| {
                view.error = result
                    .err()
                    .map(|e| format!("Failed to update idle timeout: {e}"));
                guard::refresh(cx);
                cx.notify();
            },
        );
    }

    fn commit_minutes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mins = idle_minutes(&self.minutes.read(cx).value());
        self.minutes.update(cx, |input, cx| {
            input.set_value(mins.to_string(), window, cx)
        });
        self.set_idle(mins, window, cx);
    }

    fn toggle_biometric(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.security.read(cx).biometric_enabled {
            return guard::set_biometric(false, cx);
        }
        self.verifying = true;
        self.error = None;
        cx.notify();
        let reason = format!("Enable {BIOMETRIC_NAME} / Passkey for ShellFerry");
        jobs::run(
            window,
            cx,
            move || biometrics::request_biometric_verification(&reason),
            |view, result, _, cx| {
                view.verifying = false;
                match result {
                    Ok(true) => guard::set_biometric(true, cx),
                    Ok(false) => {
                        view.error = Some("Biometric verification cancelled or failed.".into())
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn generate_codes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.verifying = true;
        self.error = None;
        cx.notify();
        let reason =
            format!("Verify identity with {BIOMETRIC_NAME} to generate emergency recovery codes");
        jobs::run(
            window,
            cx,
            jobs::locked(move || {
                if !biometrics::request_biometric_verification(&reason)? {
                    return Err(
                        "Verification cancelled or failed. Recovery codes were not generated."
                            .to_string(),
                    );
                }
                totp::generate_emergency_recovery_codes()
            }),
            |view, result, _, cx| {
                view.verifying = false;
                match result {
                    Ok(codes) => {
                        view.needs_recovery = false;
                        view.codes = Some(codes);
                        view.copied = false;
                        guard::refresh(cx);
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        widgets::copy(text, cx);
        self.copied = true;
        cx.notify();
        cx.spawn(async move |view, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = view.update(cx, |view, cx| {
                view.copied = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn codes_page(&self, codes: &[String], cx: &mut Context<Self>) -> Div {
        let all = codes.join("\n");
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(widgets::status(theme::current(cx).ui.success, "2FA Activated Successfully!"))
            .child("Save these one-time recovery backup codes in a safe place. You can use them to unlock ShellFerry if you lose your phone:")
            .child(widgets::codes_grid(codes, cx))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        Button::new("copy-codes")
                            .small()
                            .icon(if self.copied { IconName::Check } else { IconName::Copy })
                            .label(if self.copied { "Copied!" } else { "Copy All Codes" })
                            .on_click(cx.listener(move |view, _, _, cx| view.copy(all.clone(), cx))),
                    )
                    .child(
                        Button::new("codes-done")
                            .primary()
                            .small()
                            .label("Done")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
            )
    }

    fn recovery_prompt(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(widgets::warning_box(format!(
                "Recovery codes were cleared. 2FA was disabled, so your backup recovery codes have been removed. Because {BIOMETRIC_NAME} / Passkey lock is still enabled, generate new emergency recovery codes so you don't get locked out if biometrics reset."
            ), cx))
            .children(self.error.clone().map(|e| widgets::error_box(e, cx)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("recovery-close")
                            .small()
                            .label("Close")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("recovery-generate")
                            .primary()
                            .small()
                            .icon(IconName::KeyRound)
                            .label(if self.verifying { "Verifying..." } else { "Generate Recovery Codes" })
                            .disabled(self.verifying)
                            .on_click(cx.listener(|view, _, window, cx| view.generate_codes(window, cx))),
                    ),
            )
    }

    fn timeout_menu(&self, current: u32, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let custom = self.custom;
        let label = if custom {
            "Custom…".to_string()
        } else {
            IDLE_PRESETS
                .iter()
                .find(|(m, _)| *m == current)
                .map_or_else(|| format!("{current} Minutes"), |(_, l)| l.to_string())
        };
        Button::new("idle-timeout")
            .small()
            .outline()
            .label(label)
            .dropdown_caret(true)
            .tooltip("Auto-Lock on Idle")
            .dropdown_menu(move |mut menu, _, _| {
                for (mins, label) in IDLE_PRESETS {
                    let view = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(!custom && mins == current)
                            .on_click(move |_, window, cx| {
                                view.update(cx, |view, cx| {
                                    view.custom = false;
                                    view.set_idle(mins, window, cx);
                                })
                            }),
                    );
                }
                let view = view.clone();
                menu.item(PopupMenuItem::new("Custom…").checked(custom).on_click(
                    move |_, window, cx| {
                        view.update(cx, |view, cx| {
                            view.custom = true;
                            let mins = if current > 0 { current } else { 15 };
                            view.minutes.update(cx, |input, cx| {
                                input.set_value(mins.to_string(), window, cx)
                            });
                            cx.notify();
                        })
                    },
                ))
            })
    }

    fn manage_page(&self, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let security = self.security.read(cx);
        let (available, enabled) = (security.biometric_available, security.biometric_enabled);
        let has_codes = security.totp.has_backup_codes;
        let idle = security.totp.idle_timeout_mins;
        let disable_empty = self.disable.read(cx).value().is_empty();
        let row = || {
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .p_3()
                .border_b_1()
                .border_color(rgb(ui.line))
        };
        let text = |title: String, note: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(widgets::muted(note, cx))
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .rounded_md()
                    .bg(rgb(ui.app))
                    .border_1()
                    .border_color(rgb(ui.line))
                    .when(available, |card| {
                        card.child(
                            row()
                                .child(widgets::icon(
                                    IconName::FingerprintPattern,
                                    theme::current(cx).ui.text_muted,
                                ))
                                .child(text(
                                    format!("{BIOMETRIC_NAME} / Passkey"),
                                    "Unlock using biometric authentication alongside 2FA",
                                ))
                                .children(enabled.then(|| {
                                    widgets::status(theme::current(cx).ui.success, "Active")
                                }))
                                .child(
                                    Button::new("biometric-toggle")
                                        .small()
                                        .when(!enabled, |b| b.primary())
                                        .label(match (self.verifying, enabled) {
                                            (true, _) => "Verifying...",
                                            (false, true) => "Disable",
                                            (false, false) => "Enable",
                                        })
                                        .disabled(self.verifying)
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.toggle_biometric(window, cx)
                                        })),
                                ),
                        )
                    })
                    .when(enabled, |card| {
                        card.child(
                            row()
                                .child(widgets::icon(
                                    IconName::KeyRound,
                                    theme::current(cx).ui.text_muted,
                                ))
                                .child(text(
                                    "Emergency Recovery Kit".into(),
                                    "Backup codes in case biometrics or device reset",
                                ))
                                .child(if has_codes {
                                    widgets::status(theme::current(cx).ui.success, "Configured")
                                } else {
                                    widgets::status(theme::current(cx).ui.warning, "Missing")
                                })
                                .child(
                                    Button::new("codes-generate")
                                        .small()
                                        .icon(IconName::ShieldCheck)
                                        .label(if self.verifying {
                                            "Verifying..."
                                        } else if has_codes {
                                            "Regenerate Emergency Codes"
                                        } else {
                                            "Generate Emergency Codes"
                                        })
                                        .disabled(self.verifying)
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.generate_codes(window, cx)
                                        })),
                                ),
                        )
                    })
                    .child(
                        row()
                            .border_b_0()
                            .child(text(
                                "Auto-Lock on Idle".into(),
                                "Lock workspace after inactivity",
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_end()
                                    .gap_2()
                                    .child(self.timeout_menu(idle, cx))
                                    .when(self.custom, |column| {
                                        column.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    Input::new(&self.minutes)
                                                        .small()
                                                        .w(px(72.))
                                                        .aria_label(
                                                            "Custom idle timeout in minutes",
                                                        ),
                                                )
                                                .child(widgets::muted("min (1–1440)", cx)),
                                        )
                                    }),
                            ),
                    ),
            )
            .child("Disable Two-Factor Authentication")
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Input::new(&self.disable)
                            .small()
                            .flex_1()
                            .aria_label("Disable Two-Factor Authentication"),
                    )
                    .child(
                        widgets::solid_button("disable-totp", widgets::ROSE, cx)
                            .label(if self.busy {
                                "Checking..."
                            } else {
                                "Disable 2FA"
                            })
                            .disabled(self.busy || disable_empty)
                            .on_click(
                                cx.listener(|view, _, window, cx| view.disable_totp(window, cx)),
                            ),
                    ),
            )
            .children(self.error.clone().map(|e| widgets::error_box(e, cx)))
    }

    fn setup_page(&self, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let complete = self.verify.read(cx).value().len() == 6;
        let boxed = || {
            div()
                .p_3()
                .rounded_md()
                .bg(rgb(ui.app))
                .border_1()
                .border_color(rgb(ui.line))
        };
        let mut page = div().flex().flex_col().gap_3().child(
            "Scan barcode or enter key in your authenticator app (Google Authenticator, Aegis, 1Password, etc.):",
        );
        if let Some(setup) = &self.setup {
            if let Some((width, dark)) = &setup.qr {
                page = page.child(
                    boxed()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .child(qr_code(*width, dark.clone()))
                        .child(widgets::muted("Scan with Authenticator app camera", cx)),
                );
            }
            let secret = setup.secret.clone();
            page = page.child(
                boxed()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .items_center()
                            .child(widgets::muted("Secret Key:", cx))
                            .child(
                                Button::new("copy-secret")
                                    .ghost()
                                    .xsmall()
                                    .icon(if self.copied {
                                        IconName::Check
                                    } else {
                                        IconName::Copy
                                    })
                                    .label(if self.copied { "Copied" } else { "Copy" })
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        view.copy(secret.clone(), cx)
                                    })),
                            ),
                    )
                    .child(div().font_family("Consolas").child(setup.secret.clone())),
            );
        }
        page.child("Enter 6-digit code from app to verify:")
            .child(Input::new(&self.verify).aria_label("6-digit code from your authenticator app"))
            .children(self.error.clone().map(|e| widgets::error_box(e, cx)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("totp-cancel")
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("totp-activate")
                            .primary()
                            .small()
                            .label(if self.busy {
                                "Verifying..."
                            } else {
                                "Activate 2FA"
                            })
                            .disabled(self.busy || !complete)
                            .on_click(cx.listener(|view, _, window, cx| view.enable(window, cx))),
                    ),
            )
    }
}

impl Modal for TwoFactor {
    fn dismissible(&self) -> bool {
        self.codes.is_none()
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setup.is_some() {
            self.verify.update(cx, |input, cx| input.focus(window, cx));
        }
    }
}

impl Render for TwoFactor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = self.security.read(cx).totp.enabled;
        let subtitle = if enabled {
            "Two-factor authentication is active"
        } else {
            "Secure ShellFerry with an Authenticator App"
        };
        let header = widgets::header(
            "App Security & 2FA",
            widgets::muted(subtitle, cx),
            self.codes.is_none(),
            cx,
        );
        let body = if let Some(codes) = self.codes.clone() {
            self.codes_page(&codes, cx)
        } else if self.needs_recovery {
            self.recovery_prompt(cx)
        } else if enabled {
            self.manage_page(cx)
        } else {
            self.setup_page(cx)
        };
        // Long pages scroll inside the dialog on small windows.
        div().flex().flex_col().gap_3().child(header).child(
            div()
                .id("two-factor-body")
                .max_h(px(520.))
                .overflow_y_scroll()
                .child(body),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::idle_minutes;

    #[test]
    fn custom_idle_time_stays_in_range() {
        assert_eq!(idle_minutes("20"), 20);
        assert_eq!(idle_minutes(" 2.6 "), 3);
        assert_eq!(idle_minutes("0"), 1);
        assert_eq!(idle_minutes("99999"), 1440);
        assert_eq!(idle_minutes("soon"), 15);
    }
}
