//! `AppHeader.tsx`: brand, session tabs, new connection, view modes, bug report, settings.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{self, icon};
use super::{bug_report, close_security, connection_form, settings_dialog};
use crate::common::settings::ViewMode;
use crate::common::state::{self, Panel, Session, Status};
use crate::common::theme;

const VIEWS: [(ViewMode, &str, &str, IconName); 3] = [
    (
        ViewMode::Terminal,
        "Terminal view",
        "Terminal",
        IconName::Terminal,
    ),
    (
        ViewMode::Split,
        "Split view (Terminal and SFTP)",
        "Split (Terminal + SFTP)",
        IconName::Columns2,
    ),
    (
        ViewMode::Sftp,
        "SFTP Explorer view",
        "SFTP Explorer",
        IconName::FolderTree,
    ),
];

pub struct Header {}

impl Header {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state::entity(cx), |_, _, cx| cx.notify())
            .detach();
        super::start(window, cx);
        Self {}
    }

    fn brand(&self, selected: bool, cx: &App) -> impl IntoElement {
        let ui = widgets::ui(cx);
        theme::focusable(div().id("brand"))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| d.bg(rgb(ui.surface)))
            .hover(|d| d.bg(rgb(ui.surface)))
            .tooltip(|window, cx| Tooltip::new("Go to Dashboard").build(window, cx))
            .child(widgets::app_icon(16.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("ShellFerry"))
            .on_click(|_, _, cx| {
                state::update(cx, |s| {
                    close_security(s);
                    s.active = None;
                })
            })
    }

    fn tab(
        &self,
        ix: usize,
        session: &Session,
        active: bool,
        many: bool,
        cx: &App,
    ) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let id: SharedString = session.id().to_string().into();
        let config = &session.config;
        let status = session.status;
        let (label, colour) = match status {
            Status::Connected => ("Connected", ui.success),
            Status::Connecting => ("Connecting", ui.warning),
            Status::Reconnecting => ("Reconnecting", ui.warning),
            Status::Disconnected => ("Disconnected", ui.danger),
        };
        let tip: SharedString = format!(
            "{} ({label}) — {}@{}:{}",
            config.name, config.username, config.host, config.port
        )
        .into();
        let dead = status == Status::Disconnected;
        let state_icon = match status {
            Status::Connected => icon(IconName::Wifi)
                .text_color(rgb(colour))
                .into_any_element(),
            Status::Disconnected => icon(IconName::WifiOff)
                .text_color(rgb(colour))
                .into_any_element(),
            _ => Spinner::new()
                .xsmall()
                .color(rgb(colour).into())
                .into_any_element(),
        };

        let select = id.clone();
        let main = theme::focusable(div().id(("tab-select", ix)))
            .flex()
            .items_center()
            .gap_1p5()
            .rounded_sm()
            .cursor_pointer()
            .child(state_icon)
            .child(icon(IconName::Server).text_color(rgb(if active {
                ui.accent
            } else {
                ui.text_muted
            })))
            .child(
                div()
                    .max_w(px(130.))
                    .truncate()
                    .font_family(widgets::MONO)
                    .when(dead, |d| d.line_through().text_color(rgb(ui.text_muted)))
                    .child(config.name.clone()),
            )
            .on_click(move |_, _, cx| {
                state::update(cx, |s| {
                    close_security(s);
                    s.active = Some(select.to_string());
                })
            });

        let (reconnect, close) = (id.clone(), id.clone());
        div()
            .id(("tab", ix))
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .h(px(30.))
            .rounded_t_md()
            .border_t_1()
            .border_l_1()
            .border_r_1()
            .border_color(transparent_black())
            .map(|d| {
                if active {
                    d.bg(rgb(ui.surface))
                        .border_color(rgb(ui.accent))
                        .font_weight(FontWeight::MEDIUM)
                } else {
                    d.text_color(rgb(ui.text_dim))
                        .hover(|d| d.bg(rgb(ui.surface_subtle)))
                }
            })
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(main)
            .when(dead, |d| {
                d.child(
                    Button::new(("reconnect", ix))
                        .ghost()
                        .xsmall()
                        .icon(icon(IconName::RotateCw))
                        .accessibility_label(format!("Reconnect {}", config.name))
                        .tooltip("Reconnect")
                        .on_click(move |_, _, cx| state::reconnect(&reconnect, cx)),
                )
            })
            .child(
                Button::new(("close", ix))
                    .ghost()
                    .xsmall()
                    .icon(icon(IconName::X))
                    .accessibility_label(format!("Close tab {}", config.name))
                    .tooltip("Close Tab")
                    .on_click(move |_, _, cx| state::disconnect(&close, cx)),
            )
            .context_menu(move |mut menu, _, _| {
                if matches!(status, Status::Disconnected | Status::Reconnecting) {
                    let id = id.clone();
                    menu = menu.item(
                        PopupMenuItem::new("Reconnect")
                            .icon(icon(IconName::RotateCw))
                            .on_click(move |_, _, cx| state::reconnect(&id, cx)),
                    );
                }
                let this = id.clone();
                menu = menu.item(
                    PopupMenuItem::new("Close Tab")
                        .icon(icon(IconName::X))
                        .on_click(move |_, _, cx| state::disconnect(&this, cx)),
                );
                if many {
                    let keep = id.clone();
                    menu = menu.item(
                        PopupMenuItem::new("Close Other Tabs")
                            .icon(icon(IconName::CircleX))
                            .on_click(move |_, _, cx| close_tabs(Some(&keep), cx)),
                    );
                }
                menu.separator().item(
                    PopupMenuItem::new("Close All Tabs")
                        .icon(icon(IconName::CircleX))
                        .danger()
                        .on_click(|_, _, cx| close_tabs(None, cx)),
                )
            })
    }
}

fn close_tabs(keep: Option<&str>, cx: &mut App) {
    let ids: Vec<String> = state::read(cx)
        .sessions
        .iter()
        .map(|s| s.id().to_string())
        .filter(|id| Some(id.as_str()) != keep)
        .collect();
    for id in ids {
        state::disconnect(&id, cx);
    }
    if let Some(keep) = keep {
        state::update(cx, |s| s.active = Some(keep.to_string()));
    }
}

impl Render for Header {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let state = state::read(cx);
        let security = state.panel == Some(Panel::Security);
        let (view, active) = (state.view, state.active.clone());
        let sessions = state.sessions.clone();

        let security_tab = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .px_2p5()
            .h(px(30.))
            .rounded_t_md()
            .border_t_1()
            .border_color(rgb(ui.accent))
            .bg(rgb(ui.surface))
            .child(icon(IconName::Shield).text_color(rgb(ui.accent)))
            .child("Security")
            .child(
                Button::new("close-security")
                    .ghost()
                    .xsmall()
                    .icon(icon(IconName::X))
                    .accessibility_label("Close Security")
                    .tooltip("Close Security")
                    .on_click(|_, _, cx| state::update(cx, close_security)),
            );

        let left = div()
            .id("header-tabs")
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap_2()
            .overflow_x_scroll()
            .child(self.brand(active.is_none() && !security, cx))
            .child(div().flex_shrink_0().w(px(1.)).h(px(14.)).bg(rgb(ui.line)))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap_1()
                    .h_full()
                    .children(sessions.iter().enumerate().map(|(ix, session)| {
                        let selected = !security && Some(session.id()) == active.as_deref();
                        self.tab(ix, session, selected, sessions.len() > 1, cx)
                    }))
                    .when(security, |row| row.child(security_tab))
                    .child(
                        div().flex().items_center().h(px(30.)).child(
                            Button::new("new-connection")
                                .ghost()
                                .small()
                                .icon(icon(IconName::Plus))
                                .accessibility_label("New connection")
                                .tooltip("New Connection")
                                .on_click(|_, window, cx| connection_form::open(None, window, cx)),
                        ),
                    ),
            );

        let right = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .when(active.is_some(), |row| {
                row.child(
                    div()
                        .flex()
                        .p_0p5()
                        .rounded_md()
                        .bg(rgb(ui.surface))
                        .border_1()
                        .border_color(rgb(ui.line))
                        .children(VIEWS.map(|(mode, name, tip, glyph)| {
                            Button::new(name)
                                .ghost()
                                .xsmall()
                                .icon(icon(glyph))
                                .accessibility_label(name)
                                .tooltip(tip)
                                .selected(view == mode && !security)
                                .on_click(move |_, _, cx| {
                                    state::update(cx, |s| {
                                        close_security(s);
                                        s.view = mode;
                                    })
                                })
                        })),
                )
            })
            .child(
                Button::new("bug")
                    .ghost()
                    .small()
                    .icon(icon(IconName::Bug))
                    .accessibility_label("Report bug or send feedback")
                    .tooltip("Report Bug / Send Feedback")
                    .on_click(|_, window, cx| bug_report::open(window, cx)),
            )
            .child(
                Button::new("settings")
                    .ghost()
                    .small()
                    .icon(icon(IconName::Settings))
                    .accessibility_label("Settings")
                    .tooltip("Settings (Cmd/Ctrl+,)")
                    .on_click(|_, window, cx| {
                        settings_dialog::open(settings_dialog::Tab::Appearance, window, cx)
                    }),
            );

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .size_full()
            .px_3()
            .bg(rgb(ui.app))
            .child(left)
            .child(right)
    }
}
