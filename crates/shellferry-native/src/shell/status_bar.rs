//! `StatusBar.tsx`: GitHub, version and update notice, connection, view modes, encoding, theme.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Selectable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{self, icon};
use super::{changelog, close_security, self_update, shortcuts, update, REPO_URL};
use crate::common::settings::{self, ViewMode};
use crate::common::state::{self, Panel, Session, Status};
use crate::common::theme;
use crate::terminal::Preset;

/// Narrower windows with a session have no room for the keymap's name.
// ponytail: a fixed width, not a measurement; measure if the bar gains more entries.
const NAMED_FROM: f32 = 1000.;

pub struct StatusBar {}

impl StatusBar {
    fn keymap(&self, named: bool, cx: &App) -> impl IntoElement {
        let preset = Preset::current(settings::get(cx).keymap);
        let (name, keys) = match preset {
            Preset::Windows => ("Windows", "Ctrl+Shift+/"),
            Preset::Linux => ("Linux", "Ctrl+Shift+/"),
            Preset::Mac => ("macOS", "Cmd+/"),
        };
        Button::new("status-keymap")
            .ghost()
            .xsmall()
            .icon(icon(IconName::Keyboard))
            .accessibility_label("Keyboard shortcuts")
            .tooltip(format!("Keyboard shortcuts ({keys})"))
            .when(named, |button| button.child(small(name)))
            .on_click(|_, window, cx| {
                if !window.has_active_dialog(cx) {
                    shortcuts::open(true, window, cx);
                }
            })
    }

    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state::entity(cx), |_, _, cx| cx.notify())
            .detach();
        // The header started the checker just before.
        cx.observe(&update::entity(cx), |_, _, cx| cx.notify())
            .detach();
        Self {}
    }

    fn version(&self, cx: &App) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let version = update::shown(update::VERSION);
        let (colour, note, tip): (u32, &str, SharedString) = match update::read(cx).status {
            update::Status::Checking => (ui.accent, "", "Checking for updates...".into()),
            update::Status::UpToDate => (
                ui.success,
                "✓ Up to date",
                "ShellFerry is up to date!".into(),
            ),
            update::Status::Failed => (
                ui.danger,
                "✗ Check failed",
                "Failed to check updates".into(),
            ),
            update::Status::Idle => (
                ui.text_dim,
                "",
                format!("{version} (Click to view changelog)").into(),
            ),
        };
        Button::new("version")
            .ghost()
            .xsmall()
            .tooltip(tip)
            .child(
                div()
                    .flex()
                    .gap_1()
                    .font_family(widgets::MONO)
                    .text_size(px(11.))
                    .text_color(rgb(colour))
                    .child(version.clone())
                    .child(note),
            )
            .on_click(|_, window, cx| changelog::open(None, window, cx))
    }

    fn update_pill(&self, cx: &App) -> Option<impl IntoElement> {
        let ui = widgets::ui(cx);
        let state = update::read(cx);
        let latest = state.available.clone().filter(|_| !state.dismissed)?;
        let (tag, url) = (latest.tag.clone(), latest.url.clone());
        Some(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .rounded_sm()
                .bg(rgb(ui.surface))
                .border_1()
                .border_color(rgb(ui.line))
                .child(
                    Button::new("update-notes")
                        .ghost()
                        .xsmall()
                        .icon(icon(IconName::CircleArrowUp).text_color(rgb(ui.accent)))
                        .child(small(match self_update::failure(cx) {
                            Some(_) => "Update failed".to_string(),
                            None => format!("Update {}", latest.label()),
                        }))
                        .tooltip(self_update::failure(cx).unwrap_or_else(|| {
                            format!(
                                "New version {} available! Click to view release notes.",
                                latest.label()
                            )
                            .into()
                        }))
                        .on_click(move |_, window, cx| {
                            changelog::open(Some(tag.clone()), window, cx)
                        }),
                )
                .children(self_update::label(cx).map(|label| {
                    Button::new("update-install")
                        .ghost()
                        .xsmall()
                        .child(small(label))
                        .on_click(|_, window, cx| self_update::click(window, cx))
                }))
                .child(
                    Button::new("update-open")
                        .ghost()
                        .xsmall()
                        .icon(icon(IconName::ExternalLink))
                        .accessibility_label("Open the release page")
                        .tooltip("Open the release page")
                        .on_click(move |_, _, cx| cx.open_url(&url)),
                )
                .child(
                    Button::new("update-dismiss")
                        .ghost()
                        .xsmall()
                        .icon(icon(IconName::X))
                        .accessibility_label("Dismiss update notification")
                        .tooltip("Dismiss update notification")
                        .on_click(|_, _, cx| update::dismiss(cx)),
                ),
        )
    }

    fn connection(&self, session: &Session, cx: &App) -> Div {
        let ui = widgets::ui(cx);
        let row = div()
            .flex()
            .items_center()
            .gap_1p5()
            .min_w_0()
            .font_family(widgets::MONO);
        match session.status {
            Status::Disconnected => {
                let id = session.id().to_string();
                row.text_color(rgb(ui.danger))
                    .child(icon(IconName::WifiOff))
                    .child("Disconnected")
                    .child(
                        Button::new("status-reconnect")
                            .accessibility_label("Reconnect")
                            .primary()
                            .xsmall()
                            .icon(icon(IconName::RotateCw))
                            .child(small("Reconnect"))
                            .on_click(move |_, _, cx| state::reconnect(&id, cx)),
                    )
            }
            Status::Reconnecting => row
                .text_color(rgb(ui.warning))
                .child(Spinner::new().xsmall().color(rgb(ui.warning).into()))
                .child("Reconnecting…"),
            _ => {
                let config = &session.config;
                row.text_color(rgb(ui.success))
                    .child(icon(IconName::Wifi))
                    .child(div().truncate().child(format!(
                        "{}@{}:{}",
                        config.username, config.host, config.port
                    )))
            }
        }
    }
}

/// A button label at the status bar's 11 px.
fn small(text: impl Into<SharedString>) -> Div {
    div().text_size(px(11.)).child(text.into())
}

impl Render for StatusBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let current = theme::current(cx);
        let state = state::read(cx);
        let session = state.active_session().cloned();
        let view = state.view;
        let security = state.panel == Some(Panel::Security);
        let named = session.is_none() || window.viewport_size().width >= px(NAMED_FROM);

        let left = div()
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .child(
                        Button::new("github")
                            .ghost()
                            .xsmall()
                            .icon(icon(IconName::Github))
                            .accessibility_label("Open repository on GitHub")
                            .tooltip("Open repository on GitHub (rzkfyn/openterm)")
                            .on_click(|_, _, cx| cx.open_url(REPO_URL)),
                    )
                    .child(self.version(cx)),
            )
            .children(self.update_pill(cx))
            .when_some(session.as_ref(), |row, session| {
                row.child(div().flex_shrink_0().text_color(rgb(ui.line)).child("|"))
                    .child(self.connection(session, cx))
            });

        let right = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .when(session.is_some(), |row| {
                row.child(
                    div()
                        .flex()
                        .rounded_sm()
                        .bg(rgb(ui.surface))
                        .border_1()
                        .border_color(rgb(ui.line))
                        .children(
                            [
                                (ViewMode::Terminal, "Terminal", IconName::Terminal),
                                (ViewMode::Split, "Split", IconName::Columns2),
                                (ViewMode::Sftp, "SFTP", IconName::FolderTree),
                            ]
                            .map(|(mode, label, glyph)| {
                                Button::new(label)
                                    .ghost()
                                    .xsmall()
                                    .accessibility_label(label)
                                    .icon(icon(glyph))
                                    .child(small(label))
                                    .selected(view == mode && !security)
                                    .on_click(move |_, _, cx| {
                                        state::update(cx, |s| {
                                            close_security(s);
                                            s.view = mode;
                                        })
                                    })
                            }),
                        ),
                )
            })
            .child(
                div()
                    .ml_2()
                    .font_family(widgets::MONO)
                    .text_color(rgb(ui.text_muted))
                    .child("UTF-8"),
            )
            .child(self.keymap(named, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .ml_2()
                    .pl_2()
                    .border_l_1()
                    .border_color(rgb(ui.line))
                    .child(icon(IconName::Palette).text_color(rgb(ui.text_muted)))
                    .child(widgets::dropdown_from(
                        Button::new("status-theme").ghost().xsmall(),
                        11.,
                        "Color theme preset",
                        theme::PRESETS.iter().map(|p| p.name.into()).collect(),
                        theme::PRESETS.iter().position(|p| p.id == current.id),
                        |ix, _, cx| theme::set(theme::PRESETS[ix].id, cx),
                    )),
            );

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .size_full()
            .px_2p5()
            .overflow_hidden()
            .bg(rgb(ui.app))
            .text_size(px(11.))
            .text_color(rgb(ui.text_dim))
            .child(left)
            .child(right)
    }
}
