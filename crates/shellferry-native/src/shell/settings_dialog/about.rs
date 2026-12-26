//! `AboutTab.tsx`, plus starting the import from the Tauri app again.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::*;

use super::rerun_import;
use crate::shell::widgets::{self, icon};
use crate::shell::{bug_report, changelog, self_update, update, REPO_URL};

pub(super) fn tab(cx: &App) -> Div {
    let ui = widgets::ui(cx);
    let state = update::read(cx);
    let checking = state.status == update::Status::Checking;
    let result = match (&state.available, state.status) {
        _ if self_update::failure(cx).is_some() => self_update::failure(cx).map(|m| m.to_string()),
        (_, update::Status::Failed) => Some("Failed to check updates".to_string()),
        (Some(found), _) => Some(format!("Version v{} is available", found.version)),
        (None, update::Status::UpToDate) => Some("ShellFerry is up to date!".to_string()),
        _ => None,
    };
    let release = state.available.as_ref().map(|found| found.url.clone());

    let button = |id: &'static str, label: &'static str| widgets::button(id).label(label);
    let updates = div()
        .flex()
        .items_center()
        .gap_2()
        .children(self_update::label(cx).map(|label| {
            widgets::button("self-update")
                .primary()
                .label(label)
                .on_click(|_, window, cx| self_update::click(window, cx))
        }))
        .children(release.map(|url| {
            button("open-release", "Open release page").on_click(move |_, _, cx| cx.open_url(&url))
        }))
        .child(
            button(
                "check-updates",
                if checking {
                    "Checking..."
                } else {
                    "Check for Updates"
                },
            )
            .disabled(checking)
            .on_click(|_, _, cx| update::check(true, cx)),
        );
    let description = result.unwrap_or_else(|| {
        "Check for new releases. Download them from the release page.".to_string()
    });

    let rows = [
        widgets::setting_row("Software Updates", description, updates, cx),
        widgets::setting_row(
            "Release Notes",
            "View changelog and release history",
            button("view-changelog", "View Changelog")
                .on_click(|_, window, cx| changelog::open(None, window, cx)),
            cx,
        ),
        widgets::setting_row(
            "Feedback & Bug Reporting",
            "Report bugs, UI glitches, or suggest feature ideas",
            button("about-report", "Report an issue or send feedback").on_click(|_, window, cx| {
                window.close_dialog(cx);
                bug_report::open(window, cx);
            }),
            cx,
        ),
        widgets::setting_row(
            "Import from ShellFerry",
            "Copy the saved connections of the other ShellFerry app on this computer",
            button("rerun-import", "Import…").on_click(|_, window, cx| rerun_import(window, cx)),
            cx,
        ),
        widgets::setting_row(
            "GitHub Repository",
            "Open source project repository",
            Button::new("repository")
                .link()
                .xsmall()
                .icon(icon(IconName::ExternalLink))
                .label("rzkfyn/openterm")
                .on_click(|_, _, cx| cx.open_url(REPO_URL)),
            cx,
        ),
    ];
    let last = rows.len() - 1;

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            widgets::card(cx)
                .flex_row()
                .items_center()
                .gap_3()
                .p_4()
                .child(widgets::app_icon(40.))
                .child(
                    div()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("ShellFerry Native"),
                                )
                                .child(
                                    widgets::muted(cx)
                                        .font_family(widgets::MONO)
                                        .child(format!("v{}", update::VERSION)),
                                ),
                        )
                        .child(widgets::muted(cx).child(
                            "Lightweight, Secure Dual SSH & SFTP Client for Modern Developers",
                        )),
                ),
        )
        .child(
            widgets::card(cx).children(rows.into_iter().enumerate().map(|(ix, row)| {
                let row = row.p_3();
                if ix == last {
                    row
                } else {
                    row.border_b_1().border_color(rgb(ui.line))
                }
            })),
        )
}
