//! The window: header, main area, side panel, rail, status bar. Each region is a view owned by
//! one feature folder, so this file rarely changes.

use gpui_kit::assets::IconName;
use gpui_kit::component::resizable::resize_handle;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::Icon;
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
const PANEL_WIDTH: f32 = 268.;
/// Narrower windows lay the side panel over the workspace.
const OVERLAY_BELOW: f32 = 1080.;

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

    fn side_panel(&self, panel: Panel, overlay: bool, cx: &App) -> Div {
        let ui = theme::current(cx).ui;
        let frame = div()
            .w(px(PANEL_WIDTH))
            .h_full()
            .overflow_hidden()
            .bg(rgb(ui.surface_subtle))
            .border_l_1()
            .border_color(rgb(ui.line))
            .map(|d| {
                if overlay {
                    d.absolute().top_0().right_0().occlude().shadow_lg()
                } else {
                    d.flex_shrink_0()
                }
            });
        match panel {
            Panel::Monitor => frame.child(self.monitor.clone()),
            Panel::History => frame.child(self.history.clone()),
            // Full width, not a side panel; `render` places it.
            Panel::Security => frame,
        }
    }

    fn rail(&self, open: Option<Panel>, badge: u32, cx: &mut Context<Self>) -> Div {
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
                    (Panel::Monitor, "Monitor", IconName::Activity),
                    (Panel::History, "History", IconName::RotateCcwClock),
                    (Panel::Security, "Security", IconName::Shield),
                ]
                .map(|(panel, label, icon)| {
                    let selected = open == Some(panel);
                    let count = if panel == Panel::Security { badge } else { 0 };
                    theme::focusable(div().id(label))
                        .relative()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .w_full()
                        .h(px(52.))
                        .text_size(px(10.))
                        .cursor_pointer()
                        .text_color(rgb(if selected {
                            theme::TEXT
                        } else {
                            theme::TEXT_DIM
                        }))
                        .hover(|d| d.bg(rgb(ui.surface)))
                        .child(Icon::new(icon).size_4())
                        .child(label)
                        .when(selected, |d| {
                            d.bg(rgb(ui.hover)).child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .right_0()
                                    .w(px(2.))
                                    .bg(rgb(theme::ACCENT)),
                            )
                        })
                        .when(count > 0, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .top(px(2.))
                                    .right(px(8.))
                                    .px_1()
                                    .rounded_full()
                                    .bg(rgb(theme::DANGER))
                                    .text_color(rgb(ui.app))
                                    .child(count.to_string()),
                            )
                        })
                        .tooltip(move |window, cx| Tooltip::new(label).build(window, cx))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let state = state::read(cx);
        let (connected, view, panel) = (state.active.is_some(), state.view, state.panel);
        let badge = state.security_badge;
        let security = panel == Some(Panel::Security);
        let overlay = window.viewport_size().width < px(OVERLAY_BELOW);

        let content = div().relative().flex().flex_1().min_w_0().h_full();
        let content = if security {
            content.child(self.security.clone())
        } else if connected {
            content
                .bg(rgb(ui.surface))
                .child(self.workspace(view, cx))
                .when_some(panel, |content, panel| {
                    content.child(self.side_panel(panel, overlay, cx))
                })
        } else {
            content.child(self.dashboard.clone())
        };
        let main = div()
            .flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(content)
            .when(connected || security, |main| {
                main.child(self.rail(panel, badge, cx))
            });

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
