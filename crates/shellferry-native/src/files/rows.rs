//! The file list: the virtualised rows.

use std::collections::HashSet;
use std::ops::Range;

use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::dnd::DragFiles;
use super::headers::columns;
use super::view::{error_box, message};
use super::{format, paths, FilesPane, Side};
use crate::common::theme;

const ROW: f32 = 24.;

impl FilesPane {
    pub(super) fn render_grid(
        &self,
        side: Side,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ui = theme::current(cx).ui;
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
                        .border_color(rgb(ui.danger))
                        .bg(rgba((ui.danger << 8) | 0x1f))
                        .child(error_box(error, cx))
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
            message("Empty folder", cx).into_any_element()
        } else if count == 0 {
            message("No files match the filter", cx).into_any_element()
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
            .focus_visible(move |s| s.border_color(rgb(ui.accent)))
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
        let ui = theme::current(cx).ui;
        let hover = ui.hover;
        range
            .filter_map(|ix| {
                let entry = pane.entries.get(*visible.get(ix)?)?.clone();
                let is_selected = selected.contains(entry.path.as_str());
                let (icon, color) = format::icon(&entry, &ui);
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
                    .text_color(rgb(ui.text_dim))
                    .map(|d| {
                        if is_selected {
                            d.bg(rgba((ui.primary << 8) | 0x40))
                                .border_color(rgb(ui.accent))
                                .text_color(rgb(ui.text))
                        } else {
                            d.hover(|s| s.bg(rgb(hover)).text_color(rgb(ui.text)))
                        }
                    })
                    .when(cursor == Some(ix), |d| {
                        d.border_1().border_color(rgb(ui.accent))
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
                        d.child(cell(width + px(8.), text, ui.text_muted))
                    })
                    .when_some(modified, |d, width| {
                        d.child(cell(
                            width + px(8.),
                            format::date(entry.modified),
                            ui.text_muted,
                        ))
                    });
                Some(
                    self.draggable(row, side, drag, &entry, cx)
                        .into_any_element(),
                )
            })
            .collect()
    }
}

fn cell(width: Pixels, text: String, color: u32) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .justify_end()
        .w(width)
        .px_1()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(rgb(color))
        .child(text)
}
