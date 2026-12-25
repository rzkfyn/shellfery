//! `PrivacyConsentModal.tsx`: asked once, answered with one of its two buttons.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::*;

use super::widgets::{self, icon};
use crate::common::settings;

struct Privacy;

fn answer(allow: bool, window: &mut Window, cx: &mut App) {
    settings::update(cx, |s| {
        s.send_crash_reports = allow;
        s.privacy_acknowledged = true;
    });
    window.close_dialog(cx);
}

impl Render for Privacy {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let column = |glyph, colour: u32, title: &'static str, items: &[&'static str]| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_lg()
                .bg(rgb(ui.app))
                .border_1()
                .border_color(rgb(ui.line))
                .child(
                    div()
                        .flex()
                        .gap_1p5()
                        .items_center()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colour))
                        .child(icon(glyph))
                        .child(title),
                )
                .children(items.iter().map(|item| format!("• {item}")))
        };
        div()
            .child(widgets::dialog_header(
                Some(IconName::Shield),
                "Privacy & Diagnostic Telemetry",
                Some("Transparent, privacy-preserving error reporting for ShellFerry".into()),
                None,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(
                        "ShellFerry includes an optional diagnostic reporting mechanism designed \
                         to catch unexpected crashes and improve app stability. Before telemetry \
                         is sent, all data undergoes client-side sanitization.",
                    )
                    .child(
                        div()
                            .flex()
                            .gap_3()
                            .child(column(
                                IconName::CircleCheck,
                                ui.success,
                                "What is collected:",
                                &[
                                    "Anonymous error stack traces",
                                    "Operating system type & platform",
                                    "Application version",
                                    "Error location (component / line)",
                                ],
                            ))
                            .child(column(
                                IconName::CircleX,
                                ui.danger,
                                "What is NEVER collected:",
                                &[
                                    "SSH keys & certificates",
                                    "Credentials & vault passwords",
                                    "IP addresses (redacted to [IP])",
                                    "Terminal commands & session output",
                                    "Local usernames (redacted to [USER])",
                                ],
                            )),
                    )
                    .child(widgets::muted(cx).child(
                        "You can change this choice at any time in Settings -> Security & Privacy.",
                    )),
            )
            .child(
                widgets::dialog_footer(cx)
                    .child(
                        Button::new("disable")
                            .outline()
                            .small()
                            .label("Disable Diagnostics")
                            .on_click(|_, window, cx| answer(false, window, cx)),
                    )
                    .child(
                        Button::new("allow")
                            .primary()
                            .small()
                            .label("Allow Diagnostic Reports (Recommended)")
                            .on_click(|_, window, cx| answer(true, window, cx)),
                    ),
            )
    }
}

pub fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Privacy);
    widgets::open(
        &view,
        512.,
        false,
        |_, window, cx| answer(true, window, cx),
        window,
        cx,
    );
}
