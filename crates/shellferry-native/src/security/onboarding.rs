//! "Setup App Protection" (`SecurityOnboardingModal.tsx`): shown before credentials are first
//! saved to disk.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::{biometrics, totp};

use super::guard;
use super::modal::{self, Modal};
use super::two_factor;
use super::widgets::{self, BIOMETRIC_NAME};
use crate::common::{jobs, theme};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Onboarded {
    /// A protection method is on: go ahead and save.
    Secured,
    /// "Connect without saving".
    ConnectOnly,
}

type Done = Rc<dyn Fn(Onboarded, &mut Window, &mut App)>;

struct Onboarding {
    done: Done,
    can_connect_only: bool,
    codes: Option<Vec<String>>,
    busy: bool,
    copied: bool,
    error: Option<String>,
    id: Option<DialogId>,
}

/// Asks for app protection. `done` runs once with the choice; closing the dialog runs nothing.
pub fn open(
    can_connect_only: bool,
    window: &mut Window,
    cx: &mut App,
    done: impl Fn(Onboarded, &mut Window, &mut App) + 'static,
) {
    let view = cx.new(|cx| {
        guard::refresh(cx);
        let security = guard::entity(cx);
        cx.observe(&security, |_, _, cx| cx.notify()).detach();
        Onboarding {
            done: Rc::new(done),
            can_connect_only,
            codes: None,
            busy: false,
            copied: false,
            error: None,
            id: None,
        }
    });
    let id = modal::show(view.clone(), 448., window, cx);
    view.update(cx, |view, _| view.id = Some(id));
}

impl Onboarding {
    fn finish(&mut self, outcome: Onboarded, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let done = self.done.clone();
        window.defer(cx, move |window, cx| done(outcome, window, cx));
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.id.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn use_biometric(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let available = guard::read(cx).is_some_and(|s| s.biometric_available);
        if !available {
            self.error = Some(format!(
                "Biometric authentication not configured in OS. Set up {BIOMETRIC_NAME} in System Settings."
            ));
            return cx.notify();
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let reason = format!("Enable {BIOMETRIC_NAME} / Passkey for ShellFerry");
        jobs::run(
            window,
            cx,
            jobs::locked(move || {
                if !biometrics::request_biometric_verification(&reason)? {
                    return Err("Biometric verification cancelled or failed.".to_string());
                }
                // Without recovery codes a reset of the OS credentials would lock the user out.
                let codes = totp::generate_emergency_recovery_codes()?;
                if codes.is_empty() {
                    return Err("Failed to generate emergency recovery codes. Biometric lock was not enabled.".into());
                }
                Ok(codes)
            }),
            |view, result, _, cx| {
                view.busy = false;
                match result {
                    Ok(codes) => {
                        view.codes = Some(codes);
                        guard::set_biometric(true, cx);
                        // Not re-read from disk: the read could overtake the write.
                        guard::update(cx, |s| s.totp.has_backup_codes = true);
                    }
                    Err(e) => view.error = Some(e),
                }
                cx.notify();
            },
        );
    }

    /// The authenticator dialog takes over; this one closes first so it is not left underneath.
    fn use_authenticator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
        let done = self.done.clone();
        window.defer(cx, move |window, cx| {
            two_factor::open(
                window,
                cx,
                Some(Box::new(move |window, cx| {
                    done(Onboarded::Secured, window, cx)
                })),
            )
        });
    }

    fn choice(
        &self,
        id: &'static str,
        icon: IconName,
        color: u32,
        title: String,
        note: String,
        cx: &App,
    ) -> Stateful<Div> {
        let ui = theme::current(cx).ui;
        theme::focusable(div().id(id))
            .flex()
            .items_start()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(rgb(ui.app))
            .border_color(rgb(ui.line))
            .cursor_pointer()
            .hover(|d| d.bg(rgb(ui.hover)))
            .child(widgets::icon(icon, color).size_5())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(widgets::muted(note, cx)),
            )
    }

    fn codes_page(&self, codes: &[String], cx: &mut Context<Self>) -> Div {
        let all = codes.join("\n");
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("EMERGENCY RECOVERY CODES"),
                    )
                    .child(widgets::status(
                        theme::current(cx).ui.success,
                        format!("{BIOMETRIC_NAME} active"),
                    )),
            )
            .child(format!("Save these 8 one-time emergency recovery codes. If your system credentials or TPM reset ever clears {BIOMETRIC_NAME}, enter any code on the lock screen to regain access:"))
            .child(widgets::codes_grid(codes, cx))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        Button::new("onboard-copy")
                            .small()
                            .icon(if self.copied { IconName::Check } else { IconName::Copy })
                            .label(if self.copied { "Copied!" } else { "Copy All Codes" })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                widgets::copy(all.clone(), cx);
                                view.copied = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        widgets::solid_button("onboard-done", widgets::EMERALD, cx)
                            .label("Done")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.finish(Onboarded::Secured, window, cx)
                            })),
                    ),
            )
    }
}

impl Modal for Onboarding {
    fn dismissible(&self) -> bool {
        self.codes.is_none()
    }
}

impl Render for Onboarding {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(codes) = self.codes.clone() {
            return self.codes_page(&codes, cx);
        }
        let available = guard::read(cx).is_some_and(|s| s.biometric_available);
        let header = widgets::header(
            "Setup App Protection",
            widgets::muted("Required before saving credentials to disk", cx),
            true,
            cx,
        );
        let biometric_note = if !available {
            format!("Requires OS setup. Set up {BIOMETRIC_NAME} in System Settings.")
        } else if cfg!(target_os = "macos") {
            "Fastest. Unlock instantly using Touch ID or system passphrase.".into()
        } else {
            "Fastest. Unlock instantly using Windows Hello PIN, facial recognition, or fingerprint."
                .into()
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(header)
            .child("ShellFerry requires at least one protection method enabled to securely store passwords and keys on your computer. Choose how you want to unlock:")
            .children(self.error.clone().map(|e| widgets::error_box(e, cx)))
            .child(
                self.choice(
                    "onboard-biometric",
                    IconName::FingerprintPattern,
                    if available { theme::current(cx).ui.success } else { theme::current(cx).ui.text_muted },
                    format!("{BIOMETRIC_NAME} / Passkey"),
                    biometric_note,
                    cx,
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    if !view.busy {
                        view.use_biometric(window, cx)
                    }
                })),
            )
            .child(
                self.choice(
                    "onboard-totp",
                    IconName::Smartphone,
                    theme::current(cx).ui.accent,
                    "2FA Authenticator App".into(),
                    "Scan QR code with Google Authenticator, Aegis, or 1Password.".into(),
                    cx,
                )
                .on_click(cx.listener(|view, _, window, cx| {
                    if !view.busy {
                        view.use_authenticator(window, cx)
                    }
                })),
            )
            .when(self.can_connect_only, |page| {
                page.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(widgets::muted("Just doing a quick test?", cx))
                        .child(
                            Button::new("onboard-transient")
                                .link()
                                .small()
                                .label("Connect without saving")
                                .disabled(self.busy)
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.finish(Onboarded::ConnectOnly, window, cx)
                                })),
                        ),
                )
            })
    }
}
