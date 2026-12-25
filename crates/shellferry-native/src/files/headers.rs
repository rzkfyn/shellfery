//! Column headers: sorting, resizing and the header menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::select::SortKey;
use super::{FilesPane, Side};
use crate::common::{settings, theme};

/// Which column the pointer is resizing.
#[derive(Clone)]
struct ColumnDrag(Side, SortKey);

impl Render for ColumnDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

/// Widths of the size and date columns in a list this wide; `None` when hidden.
pub(super) fn columns(width: Pixels, cx: &App) -> (Option<Pixels>, Option<Pixels>) {
    let s = settings::get(cx);
    let known = width > px(0.);
    let size = (s.sftp_show_size && !(known && width <= px(250.))).then(|| {
        let max = if known { width * 0.22 } else { px(240.) };
        px(s.sftp_size_width).min(max)
    });
    let modified = (s.sftp_show_modified && !(known && width <= px(360.))).then(|| {
        let max = if known { width * 0.30 } else { px(260.) };
        px(s.sftp_modified_width).min(max)
    });
    (size, modified)
}

impl FilesPane {
    pub(super) fn render_column_headers(
        &self,
        side: Side,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let pane = self.pane(side);
        let (size, modified) = columns(width, cx);
        let all = count_all(pane);
        let some = !pane.selection.paths.is_empty();
        let sort = |key: SortKey, label: &'static str, cx: &mut Context<Self>| {
            let pane = self.pane(side);
            let arrow = (pane.sort == key).then_some(if pane.ascending {
                IconName::ChevronUp
            } else {
                IconName::ChevronDown
            });
            theme::focusable(div().id(label))
                .flex()
                .items_center()
                .gap_1()
                .h_full()
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(theme::TEXT)))
                .child(label)
                .when_some(arrow, |d, icon| d.child(Icon::new(icon).size_3()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pane_mut(side).toggle_sort(key);
                    cx.notify();
                }))
        };
        let handle = |key: SortKey, current: f32, cx: &mut Context<Self>| {
            div()
                .id(("resize", key as usize))
                .flex()
                .w_2()
                .h_full()
                .items_center()
                .justify_center()
                .cursor_col_resize()
                .tooltip(|window, cx| Tooltip::new("Drag to resize column").build(window, cx))
                .child(div().w(px(1.)).h(px(14.)).bg(rgb(ui.line)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, _| {
                        this.column_start = (event.position.x, current);
                    }),
                )
                .on_drag(ColumnDrag(side, key), |drag, _, _, cx| {
                    cx.new(|_| drag.clone())
                })
        };
        let size_width = settings::get(cx).sftp_size_width;
        let modified_width = settings::get(cx).sftp_modified_width;
        let view = cx.weak_entity();
        div()
            .id("columns")
            .flex()
            .flex_shrink_0()
            .h(px(22.))
            .items_center()
            .px_3()
            .border_l_2()
            .border_color(transparent_black())
            .bg(rgb(ui.surface_subtle))
            .font_family("monospace")
            .text_color(rgb(theme::TEXT_MUTED))
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<ColumnDrag>, _, cx| {
                    let &ColumnDrag(dragged, key) = event.drag(cx);
                    if dragged != side {
                        return;
                    }
                    let (start, width) = this.column_start;
                    let width = width - f32::from(event.event.position.x - start);
                    settings::update(cx, |s| match key {
                        SortKey::Size => s.sftp_size_width = width.round().clamp(36., 240.),
                        _ => s.sftp_modified_width = width.round().clamp(50., 260.),
                    });
                }),
            )
            .child(
                div().w_6().flex_shrink_0().child(
                    Checkbox::new("select-all")
                        .accessibility_label("Select all visible files")
                        .checked(all)
                        .indeterminate(!all && some)
                        .disabled(pane.visible.is_empty())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let pane = this.pane_mut(side);
                            pane.selection.paths = if count_all(pane) {
                                Vec::new()
                            } else {
                                pane.order().into_iter().map(String::from).collect()
                            };
                            cx.notify();
                        })),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(sort(SortKey::Name, "Name", cx)),
            )
            .when_some(size, |d, width| {
                d.child(handle(SortKey::Size, size_width, cx)).child(
                    div()
                        .flex()
                        .justify_end()
                        .w(width)
                        .h_full()
                        .px_1()
                        .child(sort(SortKey::Size, "Size", cx)),
                )
            })
            .when_some(modified, |d, width| {
                d.child(handle(SortKey::Modified, modified_width, cx))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .w(width)
                            .h_full()
                            .px_1()
                            .child(sort(SortKey::Modified, "Modified", cx)),
                    )
            })
            .context_menu(move |menu, _, cx| {
                let s = settings::get(cx);
                let (size, modified) = (s.sftp_show_size, s.sftp_show_modified);
                let view = view.clone();
                menu.item(PopupMenuItem::label("Columns"))
                    .item(
                        PopupMenuItem::new("Size")
                            .checked(size)
                            .on_click(|_, _, cx| {
                                settings::update(cx, |s| s.sftp_show_size = !s.sftp_show_size)
                            }),
                    )
                    .item(
                        PopupMenuItem::new("Modified")
                            .checked(modified)
                            .on_click(|_, _, cx| {
                                settings::update(cx, |s| {
                                    s.sftp_show_modified = !s.sftp_show_modified
                                })
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new("Reset Columns")
                            .icon(Icon::new(IconName::RotateCcw))
                            .on_click(move |_, _, cx| {
                                settings::update(cx, |s| {
                                    let d = settings::Settings::default();
                                    s.sftp_size_width = d.sftp_size_width;
                                    s.sftp_modified_width = d.sftp_modified_width;
                                    s.sftp_show_size = d.sftp_show_size;
                                    s.sftp_show_modified = d.sftp_show_modified;
                                });
                                let _ = view.update(cx, |_, cx| cx.notify());
                            }),
                    )
            })
    }
}

fn count_all(pane: &super::pane::Pane) -> bool {
    !pane.visible.is_empty() && pane.selection.paths.len() >= pane.visible.len()
}
