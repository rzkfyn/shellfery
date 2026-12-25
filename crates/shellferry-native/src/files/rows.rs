//! The file list: column headers and the virtualised rows.

use std::collections::HashSet;
use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::dnd::DragFiles;
use super::select::SortKey;
use super::view::{error_box, message};
use super::{format, paths, FilesPane, Side};
use crate::common::{settings, theme};

const ROW: f32 = 24.;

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
    pub(super) fn render_grid(
        &self,
        side: Side,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let pane = self.pane(side);
        let count = pane.visible.len();
        let body = if pane.loading && pane.entries.is_empty() {
            div()
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().small())
                .child("Loading...")
                .into_any_element()
        } else if let Some(error) = pane.error.clone() {
            div()
                .flex_1()
                .child(
                    div()
                        .m_2()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0x9f1239))
                        .bg(rgb(0x2a0f17))
                        .child(error_box(error))
                        .child(
                            div().flex().mt_2().child(
                                Button::new("retry")
                                    .outline()
                                    .xsmall()
                                    .label("Retry")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.refresh_or_home(side, window, cx)
                                    })),
                            ),
                        ),
                )
                .into_any_element()
        } else if pane.entries.is_empty() {
            message("Empty folder").into_any_element()
        } else if count == 0 {
            message("No files match the filter").into_any_element()
        } else {
            uniform_list(
                "rows",
                count,
                cx.processor(move |this, range: Range<usize>, window, cx| {
                    this.render_rows(side, width, range, window, cx)
                }),
            )
            .track_scroll(&self.ui(side).scroll)
            .flex_1()
            .into_any_element()
        };
        let view = cx.weak_entity();
        let focus = self.ui(side).focus.clone();
        div()
            .id("grid")
            .track_focus(&focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(rgb(theme::ACCENT)))
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.grid_key(side, event, window, cx)),
            )
            .child(self.render_column_headers(side, width, cx))
            .child(
                div()
                    .id("body")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .capture_any_mouse_down(
                        cx.listener(move |this, _, _, _| this.ui_mut(side).menu_target = None),
                    )
                    .child(body)
                    .context_menu(move |menu, _, cx| match view.upgrade() {
                        Some(this) => this.read(cx).context_menu(side, menu, view.clone()),
                        None => menu,
                    }),
            )
    }

    fn render_column_headers(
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

    fn render_rows(
        &mut self,
        side: Side,
        width: Pixels,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let pane = self.pane(side);
        let visible = pane.visible.clone();
        if pane.has_more && !pane.loading && range.end + 50 >= visible.len() {
            cx.defer_in(window, move |this, window, cx| {
                this.load_more(side, window, cx)
            });
        }
        let selected: HashSet<&str> = pane.selection.paths.iter().map(String::as_str).collect();
        let cursor = self
            .ui(side)
            .focus
            .is_focused(window)
            .then(|| pane.selection.cursor_index(&pane.order()))
            .flatten();
        let (size, modified) = columns(width, cx);
        let hover = theme::current(cx).ui.hover;
        range
            .filter_map(|ix| {
                let entry = pane.entries.get(*visible.get(ix)?)?.clone();
                let is_selected = selected.contains(entry.path.as_str());
                let (icon, color) = format::icon(&entry);
                let (base, ext) = paths::split_name(&entry.name);
                let (base, ext) = (base.to_string(), ext.to_string());
                let drag = DragFiles::new(side, entry.path.clone());
                let row = div()
                    .id(("row", ix))
                    .flex()
                    .h(px(ROW))
                    .w_full()
                    .items_center()
                    .px_3()
                    .border_l_2()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .text_color(rgb(theme::TEXT_DIM))
                    .map(|d| {
                        if is_selected {
                            d.bg(rgba(0x4f46e540))
                                .border_color(rgb(theme::ACCENT))
                                .text_color(rgb(0xffffff))
                        } else {
                            d.hover(|s| s.bg(rgb(hover)).text_color(rgb(0xffffff)))
                        }
                    })
                    .when(cursor == Some(ix), |d| {
                        d.border_1().border_color(rgb(0xa5b4fc))
                    })
                    .on_click(cx.listener({
                        let entry = entry.clone();
                        move |this, event: &ClickEvent, window, cx| {
                            if event.click_count() == 2 {
                                return this.activate(side, &entry, window, cx);
                            }
                            let m = event.modifiers();
                            this.click_row(side, &entry.path, m.secondary(cx), m.shift, window, cx);
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener({
                            let path = entry.path.clone();
                            move |this, _, window, cx| {
                                this.ui_mut(side).menu_target = Some(path.clone());
                                if !this.pane(side).selection.paths.contains(&path) {
                                    this.click_row(side, &path, false, false, window, cx);
                                }
                            }
                        }),
                    )
                    .child(
                        div()
                            .id(("cell", ix))
                            .w_6()
                            .flex_shrink_0()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(
                                Checkbox::new(("check", ix))
                                    .accessibility_label(format!("Select {}", entry.name))
                                    .tab_stop(false)
                                    .checked(is_selected)
                                    .on_click(cx.listener({
                                        let path = entry.path.clone();
                                        move |this, _, window, cx| {
                                            let shift = window.modifiers().shift;
                                            this.click_row(side, &path, true, shift, window, cx);
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap_2()
                            .pr_2()
                            .overflow_hidden()
                            .child(div().text_color(rgb(color)).child(Icon::new(icon).size_4()))
                            .child(
                                div()
                                    .flex()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(div().truncate().child(base))
                                    .child(div().flex_shrink_0().child(ext)),
                            ),
                    )
                    .when_some(size, |d, width| {
                        let text = if entry.is_dir {
                            "--".to_string()
                        } else {
                            format::bytes(entry.size)
                        };
                        d.child(cell(width + px(8.), text))
                    })
                    .when_some(modified, |d, width| {
                        d.child(cell(width + px(8.), format::date(entry.modified)))
                    });
                Some(
                    self.draggable(row, side, drag, &entry, cx)
                        .into_any_element(),
                )
            })
            .collect()
    }
}

fn count_all(pane: &super::pane::Pane) -> bool {
    !pane.visible.is_empty() && pane.selection.paths.len() >= pane.visible.len()
}

fn cell(width: Pixels, text: String) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .justify_end()
        .w(width)
        .px_1()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(rgb(theme::TEXT_MUTED))
        .child(text)
}
