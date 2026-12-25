//! The window: header, main area, side panel, rail, status bar. Each region is a view owned by
//! one feature folder, so this file rarely changes.

use gpui_kit::component::resizable::resize_handle;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::settings::{self, ViewMode};
use super::state::{self, Panel};
use super::theme;
use crate::files::FilesPane;
use crate::security::{LockScreen, MonitorPanel, SecurityPanel};
use crate::shell::{Dashboard, Header, StatusBar};
use crate::terminal::{HistoryPanel, TerminalPane};

const HEADER_HEIGHT: f32 = 38.;
const STATUS_HEIGHT: f32 = 26.;
const RAIL_WIDTH: f32 = 64.;
const PANEL_WIDTH: f32 = 320.;

#[derive(Clone)]
struct SplitDrag;

impl Render for SplitDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub struct Layout {
    header: Entity<Header>,
    status_bar: Entity<StatusBar>,
    dashboard: Entity<Dashboard>,
    terminal: Entity<TerminalPane>,
    files: Entity<FilesPane>,
    history: Entity<HistoryPanel>,
    monitor: Entity<MonitorPanel>,
    security: Entity<SecurityPanel>,
    lock: Entity<LockScreen>,
}

impl Layout {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state::entity(cx), |_, _, cx| cx.notify())
            .detach();
        Self {
            header: cx.new(|cx| Header::new(window, cx)),
            status_bar: cx.new(|cx| StatusBar::new(window, cx)),
            dashboard: cx.new(|cx| Dashboard::new(window, cx)),
            terminal: cx.new(|cx| TerminalPane::new(window, cx)),
            files: cx.new(|cx| FilesPane::new(window, cx)),
            history: cx.new(|cx| HistoryPanel::new(window, cx)),
            monitor: cx.new(|cx| MonitorPanel::new(window, cx)),
            security: cx.new(|cx| SecurityPanel::new(window, cx)),
            lock: cx.new(|cx| LockScreen::new(window, cx)),
        }
    }

    fn workspace(&self, view: ViewMode, cx: &mut Context<Self>) -> Div {
        let row = div().flex().flex_1().min_w_0().h_full();
        match view {
            ViewMode::Terminal => row.child(self.terminal.clone()),
            ViewMode::Sftp => row.child(self.files.clone()),
            ViewMode::Split => {
                let percent = settings::get(cx).terminal_split_percent;
                row.on_drag_move(cx.listener(|_, event: &DragMoveEvent<SplitDrag>, _, cx| {
                    let width = event.bounds.size.width;
                    if width <= px(0.) {
                        return;
                    }
                    let x = event.event.position.x - event.bounds.left();
                    let percent = (x / width * 100.).clamp(20., 80.);
                    settings::update(cx, |s| s.terminal_split_percent = percent);
                }))
                .child(
                    div()
                        .w(relative(percent / 100.))
                        .h_full()
                        .min_w(px(200.))
                        .overflow_hidden()
                        .child(self.terminal.clone()),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h_full()
                        .min_w(px(200.))
                        .overflow_hidden()
                        .border_l_1()
                        .border_color(rgb(theme::current(cx).ui.line))
                        .child(self.files.clone())
                        .child(
                            resize_handle("split", Axis::Horizontal)
                                .inside(gpui_kit::component::resizable::HandleEdge::Leading)
                                .on_drag(SplitDrag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                                .on_click(|event, _, cx| {
                                    if event.click_count() == 2 {
                                        settings::update(cx, |s| s.terminal_split_percent = 50.);
                                    }
                                }),
                        ),
                )
            }
        }
    }

    fn rail(&self, open: Option<Panel>, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(RAIL_WIDTH))
            .h_full()
            .py_1()
            .gap_1()
            .bg(rgb(ui.app))
            .border_l_1()
            .border_color(rgb(ui.line))
            .children(
                [
                    (Panel::Monitor, "Monitor"),
                    (Panel::History, "History"),
                    (Panel::Security, "Security"),
                ]
                .map(|(panel, label)| {
                    let selected = open == Some(panel);
                    div()
                        .id(label)
                        .flex()
                        .justify_center()
                        .py_2()
                        .text_size(px(11.))
                        .cursor_pointer()
                        .text_color(rgb(if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_DIM
                        }))
                        .when(selected, |d| d.bg(rgb(ui.hover)))
                        .hover(|d| d.bg(rgb(ui.surface)))
                        .child(label)
                        .on_click(move |_, _, cx| {
                            state::update(cx, |s| {
                                s.panel = (s.panel != Some(panel)).then_some(panel);
                            })
                        })
                }),
            )
    }
}

impl Render for Layout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let state = state::read(cx);
        let (connected, view, panel) = (state.active.is_some(), state.view, state.panel);

        let main = div().flex().flex_1().min_h_0().w_full();
        let main = if connected {
            main.bg(rgb(ui.surface))
                .child(self.workspace(view, cx))
                .when_some(panel, |main, panel| {
                    main.child(
                        div()
                            .flex_shrink_0()
                            .w(px(PANEL_WIDTH))
                            .h_full()
                            .overflow_hidden()
                            .bg(rgb(ui.surface_subtle))
                            .border_l_1()
                            .border_color(rgb(ui.line))
                            .map(|d| match panel {
                                Panel::Monitor => d.child(self.monitor.clone()),
                                Panel::History => d.child(self.history.clone()),
                                Panel::Security => d.child(self.security.clone()),
                            }),
                    )
                })
                .child(self.rail(panel, cx))
        } else {
            main.child(self.dashboard.clone())
        };

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(ui.app))
            .text_color(rgb(theme::TEXT))
            .text_size(px(12.))
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .h(px(HEADER_HEIGHT))
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .child(self.header.clone()),
            )
            .child(main)
            .child(
                div()
                    .flex_shrink_0()
                    .w_full()
                    .h(px(STATUS_HEIGHT))
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .child(self.status_bar.clone()),
            )
            .child(self.lock.clone())
    }
}
