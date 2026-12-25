//! The 32 px bar above the grid.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::pane::TerminalPane;
use crate::common::state::{self, Status};
use crate::common::theme;

fn status(colour: u32, text: &'static str, mark: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .text_color(rgb(colour))
        .child(mark)
        .child(text)
}

impl TerminalPane {
    pub fn bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let Some(session) = state::read(cx).active_session() else {
            return div();
        };
        let id = session.id().to_string();
        let name = session.config.name.clone();
        let short: String = id.chars().take(8).collect();
        let current = session.status;
        let width = window.viewport_size().width;
        let reconnect = |label: &'static str, tooltip: &'static str| {
            let id = id.clone();
            Button::new("reconnect")
                .primary()
                .xsmall()
                .label(label)
                .tooltip(tooltip)
                .on_click(move |_, _, cx| state::reconnect(&id, cx))
        };
        let right = match current {
            Status::Disconnected => div()
                .flex()
                .items_center()
                .gap_2()
                .child(status(
                    theme::DANGER,
                    "Disconnected",
                    Icon::new(IconName::CircleAlert).size_3p5(),
                ))
                .child(reconnect("Reconnect", "Reconnect now").icon(IconName::RotateCw)),
            Status::Reconnecting => div()
                .flex()
                .items_center()
                .gap_2()
                .child(status(
                    theme::WARNING,
                    "Reconnecting…",
                    Spinner::new().xsmall(),
                ))
                .child(reconnect("Retry Now", "Retry now")),
            Status::Connecting => status(theme::WARNING, "Connecting…", Spinner::new().xsmall()),
            Status::Connected => status(
                theme::SUCCESS,
                "Connected",
                div().size(px(6.)).rounded_full().bg(rgb(theme::SUCCESS)),
            ),
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .h(px(32.))
            .px_3()
            .overflow_hidden()
            .bg(rgb(ui.app))
            .border_b_1()
            .border_color(rgb(ui.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(
                        if name.is_empty() {
                            "terminal".to_string()
                        } else {
                            name
                        },
                    ))
                    .when(width >= px(768.), |d| {
                        d.child(
                            div()
                                .flex_shrink_0()
                                .px_1p5()
                                .rounded_sm()
                                .border_1()
                                .border_color(rgb(ui.line))
                                .bg(rgb(ui.surface))
                                .text_size(px(11.))
                                .text_color(rgb(theme::TEXT_DIM))
                                .child(format!("#{short}")),
                        )
                    })
                    .child(self.commands_menu(cx))
                    .child(
                        Button::new("find")
                            .outline()
                            .xsmall()
                            .icon(IconName::Search)
                            .label("Find")
                            .tooltip(if cfg!(target_os = "macos") {
                                "Find in terminal (Cmd+F)"
                            } else {
                                "Find in terminal (Ctrl+F)"
                            })
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_find(window, cx)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .text_size(px(11.))
                    .child(right)
                    .when(width >= px(1024.), |d| {
                        d.child(
                            div()
                                .text_color(rgb(theme::TEXT_DIM))
                                .child("·  xterm-256color"),
                        )
                    }),
            )
    }
}
