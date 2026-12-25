//! Owner: shell (dashboard, header and tabs, status bar, connection forms, settings, import,
//! themes and first-launch theme picker).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::{AuthType, SessionConfig};

use crate::common::settings::{self, ViewMode};
use crate::common::state::{self, AppState, Panel, Session, Status};
use crate::common::theme;

fn close_security(state: &mut AppState) {
    if state.panel == Some(Panel::Security) {
        state.panel = None;
    }
}

pub struct Header {}

impl Header {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state::entity(cx), |_, _, cx| cx.notify())
            .detach();
        Self {}
    }
}

impl Render for Header {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = state::read(cx);
        let (connected, view) = (state.active.is_some(), state.view);
        let security = state.panel == Some(Panel::Security);
        div()
            .flex()
            .items_center()
            .justify_between()
            .size_full()
            .px_3()
            .child(
                Button::new("brand")
                    .ghost()
                    .small()
                    .label("ShellFerry")
                    .on_click(|_, _, cx| {
                        state::update(cx, |s| {
                            close_security(s);
                            s.active = None;
                        })
                    }),
            )
            .when(security, |header| {
                header.child(
                    div().flex().items_center().gap_1().child("Security").child(
                        Button::new("close-security")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Close Security")
                            .on_click(|_, _, cx| state::update(cx, close_security)),
                    ),
                )
            })
            .when(connected, |header| {
                header.child(
                    div().flex().gap_1().children(
                        [
                            (ViewMode::Terminal, "Terminal"),
                            (ViewMode::Split, "Split"),
                            (ViewMode::Sftp, "SFTP"),
                        ]
                        .map(|(mode, label)| {
                            Button::new(label)
                                .small()
                                .label(label)
                                .when(view == mode && !security, |b| b.primary())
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
    }
}

pub struct StatusBar {}

impl StatusBar {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }
}

impl Render for StatusBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = theme::current(cx);
        div()
            .flex()
            .items_center()
            .justify_end()
            .size_full()
            .px_2()
            .text_size(px(11.))
            .text_color(rgb(theme::TEXT_DIM))
            .child(
                theme::focusable(div().id("theme"))
                    .cursor_pointer()
                    .child(current.name)
                    .on_click(|_, _, cx| {
                        let id = &settings::get(cx).terminal_theme;
                        let index = theme::PRESETS.iter().position(|p| p.id == id).unwrap_or(0);
                        theme::set(theme::PRESETS[(index + 1) % theme::PRESETS.len()].id, cx);
                    }),
            )
    }
}

pub struct Dashboard {}

impl Dashboard {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .items_center()
            .justify_center()
            .child("Dashboard")
            // Until there is a connection form: lists a tab without connecting, so the
            // workspace regions can be seen.
            .child(
                Button::new("preview")
                    .label("Preview workspace")
                    .on_click(|_, _, cx| {
                        let mut session = Session::new(SessionConfig {
                            id: Some("preview".into()),
                            name: "Preview".into(),
                            host: String::new(),
                            port: 22,
                            username: String::new(),
                            auth_type: AuthType::Password,
                            password: None,
                            private_key_path: None,
                            passphrase: None,
                        });
                        session.status = Status::Disconnected;
                        let view = settings::get(cx).default_view_mode;
                        state::update(cx, |s| s.upsert(session, view));
                    }),
            )
    }
}
