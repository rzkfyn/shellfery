//! One file pane: title bar, filter, path bar, column headers and the rows.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::dnd::DragFiles;
use super::{FilesPane, Side};
use crate::common::theme;

/// The remote side's blue, which the presets have no colour for.
pub(super) fn sky(cx: &App) -> u32 {
    if theme::current(cx).light {
        0x0369a1
    } else {
        0x38bdf8
    }
}

/// A small icon button; its tooltip is also its accessible name.
pub(super) fn icon_button(id: impl Into<ElementId>, icon: IconName, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .icon(Icon::new(icon))
        .tooltip(label)
}

pub(super) fn offline(cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .p_8()
        .gap_1()
        .bg(rgb(ui.surface))
        .child(
            div()
                .size(px(40.))
                .mb_2()
                .flex()
                .items_center()
                .justify_center()
                .rounded_lg()
                .bg(rgb(ui.app))
                .border_1()
                .border_color(rgb(ui.line))
                .text_color(rgb(ui.text_muted))
                .child(Icon::new(IconName::CloudOff).size_5()),
        )
        .child(div().text_color(rgb(ui.text_dim)).child("Remote Offline"))
        .child(
            div()
                .text_center()
                .text_color(rgb(ui.text_muted))
                .child("Connect to an active SSH profile to browse remote filesystem."),
        )
}

pub(super) fn message(text: &'static str, cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    div()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .font_family("monospace")
        .text_color(rgb(ui.text_muted))
        .child(text)
}

pub(super) fn error_box(error: String, cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    div()
        .flex_1()
        .min_w_0()
        .max_h(px(80.))
        .overflow_hidden()
        .text_color(rgb(ui.danger))
        .child(error)
}

impl FilesPane {
    pub(super) fn render_pane(&mut self, side: Side, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let group: SharedString = match side {
            Side::Local => "pane-local",
            Side::Remote => "pane-remote",
        }
        .into();
        let width = self.ui(side).width;
        let entity = cx.entity();
        let banner = match side {
            Side::Local => "Drop to Download to Local",
            Side::Remote => "Drop to Upload to Remote",
        };
        div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(ui.surface))
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.pane_key(side, event, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(move |this, _, window, cx| this.go_history(side, -1, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(move |this, _, window, cx| this.go_history(side, 1, window, cx)),
            )
            .on_drop(cx.listener(move |this, drag: &DragFiles, window, cx| {
                this.drop_files(side, None, drag, window, cx)
            }))
            .on_drop(cx.listener(move |this, files: &ExternalPaths, window, cx| {
                this.drop_external(side, None, files, window, cx)
            }))
            .child(
                // Measures the pane: there are no container queries.
                canvas(
                    move |bounds, window, cx| {
                        if entity.read(cx).ui(side).width != bounds.size.width {
                            let entity = entity.clone();
                            window.on_next_frame(move |_, cx| {
                                entity.update(cx, |this, cx| {
                                    this.ui_mut(side).width = bounds.size.width;
                                    cx.notify();
                                })
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(self.render_title(side, width, cx))
            .when(self.ui(side).search_open, |d| {
                d.child(self.render_search(side, cx))
            })
            .child(self.render_path_bar(side, width, cx))
            .when_some(self.pane(side).op_error.clone(), |d, error| {
                d.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .bg(rgba((ui.danger << 8) | 0x1f))
                        .border_b_1()
                        .border_color(rgb(ui.danger))
                        .child(error_box(error, cx))
                        .child(
                            icon_button("dismiss-error", IconName::X, "Dismiss error").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.pane_mut(side).op_error = None;
                                    cx.notify();
                                }),
                            ),
                        ),
                )
            })
            .child(self.render_grid(side, width, cx))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .invisible()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_2()
                    .border_dashed()
                    .border_color(rgb(ui.accent))
                    .bg(rgba((ui.primary << 8) | 0x33))
                    .group_drag_over::<DragFiles>(group.clone(), |s| s.visible())
                    .group_drag_over::<ExternalPaths>(group, |s| s.visible())
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ui.app))
                            .border_1()
                            .border_color(rgb(ui.accent))
                            .child(Icon::new(IconName::ArrowDownToLine).size_4())
                            .child(banner),
                    ),
            )
    }

    fn render_title(&self, side: Side, width: Pixels, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let pane = self.pane(side);
        let narrow = width > px(0.) && width <= px(220.);
        let selected = pane.selection.paths.len();
        let count = if pane.filter.is_empty() {
            format!("{}/{}", pane.entries.len(), pane.total)
        } else {
            format!(
                "{}/{}/{}",
                pane.visible.len(),
                pane.entries.len(),
                pane.total
            )
        };
        let (title, dot) = match side {
            Side::Local => ("Local Machine", ui.accent),
            Side::Remote => ("Remote SFTP", sky(cx)),
        };
        div()
            .flex()
            .flex_shrink_0()
            .h(px(28.))
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .bg(rgb(ui.app))
            .border_b_1()
            .border_color(rgb(ui.line))
            .text_color(rgb(ui.text_dim))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .flex_shrink_0()
                            .size(px(6.))
                            .rounded_full()
                            .bg(rgb(dot)),
                    )
                    .child(div().truncate().child(title)),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .when(selected > 0, |d| {
                        d.child(div().text_color(rgb(ui.accent)).child(if narrow {
                            selected.to_string()
                        } else {
                            format!("{selected} selected")
                        }))
                        .child(
                            icon_button(
                                "delete-selected",
                                IconName::Trash,
                                "Delete selected (Del)",
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    let entries = this.pane(side).selected();
                                    this.delete(side, entries, window, cx)
                                },
                            )),
                        )
                    })
                    .child(
                        icon_button("search", IconName::Search, "Search & Filter Files (Ctrl+F)")
                            .selected(self.ui(side).search_open)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.ui(side).search_open {
                                    this.close_search(side, window, cx)
                                } else {
                                    this.open_search(side, window, cx)
                                }
                            })),
                    )
                    .when(!narrow, |d| {
                        d.child(
                            div()
                                .font_family("monospace")
                                .text_color(rgb(ui.text_muted))
                                .child(count),
                        )
                    }),
            )
    }

    fn render_search(&self, side: Side, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let pane = self.pane(side);
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .bg(rgb(ui.surface_subtle))
            .border_b_1()
            .border_color(rgb(ui.line))
            .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "down" {
                    cx.stop_propagation();
                    this.select_first(side, window, cx);
                }
            }))
            .child(
                div()
                    .text_color(rgb(ui.accent))
                    .child(Icon::new(IconName::Search).size_4()),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.ui(side).search)
                        .xsmall()
                        .aria_label("Filter files by name"),
                ),
            )
            .when(!pane.filter.is_empty(), |d| {
                d.child(
                    div()
                        .text_color(rgb(ui.accent))
                        .child(format!("{} found", pane.visible.len())),
                )
            })
            .child(
                icon_button("close-search", IconName::X, "Close search").on_click(
                    cx.listener(move |this, _, window, cx| this.close_search(side, window, cx)),
                ),
            )
    }
}
