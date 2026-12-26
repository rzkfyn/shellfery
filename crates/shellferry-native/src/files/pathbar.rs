//! The path bar: history buttons, raw path or breadcrumbs, copy and refresh.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::view::icon_button;
use super::{FilesPane, Side};
use crate::common::theme;

impl FilesPane {
    pub(super) fn render_path_bar(&self, side: Side, width: Pixels, cx: &mut Context<Self>) -> Div {
        let ui = theme::current(cx).ui;
        let pane = self.pane(side);
        let roomy = width == px(0.) || width > px(260.);
        let crumbs = self.ui(side).crumbs;
        let copied = self.ui(side).copied;
        div()
            .flex()
            .flex_shrink_0()
            .h(px(28.))
            .items_center()
            .gap_1()
            .px_2()
            .bg(rgb(ui.surface_subtle))
            .border_b_1()
            .border_color(rgb(ui.line))
            .when(roomy, |d| {
                d.child(
                    icon_button("back", IconName::ArrowLeft, "Back (Alt+Left or Mouse 4)")
                        .disabled(!pane.can_go(-1))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.go_history(side, -1, window, cx)
                        })),
                )
                .child(
                    icon_button(
                        "forward",
                        IconName::ArrowRight,
                        "Forward (Alt+Right or Mouse 5)",
                    )
                    .disabled(!pane.can_go(1))
                    .on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.go_history(side, 1, window, cx)
                        }),
                    ),
                )
            })
            .child(
                icon_button("up", IconName::FolderUp, "Up one directory level (Alt+Up)")
                    .on_click(cx.listener(move |this, _, window, cx| this.go_up(side, window, cx))),
            )
            .child(if crumbs {
                self.render_crumbs(side, cx).into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_w_0()
                    .mx_1()
                    .font_family("monospace")
                    .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "escape" {
                            cx.stop_propagation();
                            this.show_path(side, window, cx);
                            this.ui(side).focus.clone().focus(window, cx);
                        }
                    }))
                    .child(
                        Input::new(&self.ui(side).path)
                            .xsmall()
                            .aria_label("Folder path"),
                    )
                    .into_any_element()
            })
            .when(roomy, |d| {
                let (icon, label) = if copied {
                    (IconName::Check, "Copied")
                } else {
                    (IconName::Copy, "Copy path to clipboard")
                };
                d.child(icon_button("copy-path", icon, label).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let path = this.pane(side).path.clone();
                        if path.is_empty() {
                            return;
                        }
                        cx.write_to_clipboard(ClipboardItem::new_string(path));
                        this.ui_mut(side).copied = true;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor().timer(Duration::from_secs(2)).await;
                            let _ = this.update(cx, |this, cx| {
                                this.ui_mut(side).copied = false;
                                cx.notify();
                            });
                        })
                        .detach();
                        cx.notify();
                    },
                )))
                .child(
                    icon_button(
                        "crumbs",
                        IconName::SlidersHorizontal,
                        if crumbs {
                            "Switch to raw path"
                        } else {
                            "Switch to breadcrumb segments"
                        },
                    )
                    .selected(crumbs)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ui_mut(side).crumbs = !this.ui(side).crumbs;
                        cx.notify();
                    })),
                )
            })
            .child(
                icon_button("refresh", IconName::RefreshCw, "Refresh directory (F5)").on_click(
                    cx.listener(move |this, _, window, cx| this.refresh(side, window, cx)),
                ),
            )
    }

    fn render_crumbs(&self, side: Side, cx: &mut Context<Self>) -> impl IntoElement {
        let path = super::paths::slashed(&self.pane(side).path);
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        // A remote folder may be named "a:"; its path is absolute.
        let drive = !path.starts_with('/') && parts.first().is_some_and(|p| p.ends_with(':'));
        let home = match side {
            Side::Local => "/",
            Side::Remote => ".",
        };
        let last = parts.len().saturating_sub(1);
        div()
            .id("crumb-bar")
            .flex()
            .flex_1()
            .min_w_0()
            .mx_1()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .child(
                icon_button("root", IconName::House, "Root directory").on_click(cx.listener(
                    move |this, _, window, cx| this.open_folder(side, home.into(), window, cx),
                )),
            )
            .children(parts.iter().enumerate().map(|(i, part)| {
                let joined = parts[..=i].join("/");
                let target = if !drive {
                    format!("/{joined}")
                } else if i == 0 {
                    format!("{joined}/")
                } else {
                    joined
                };
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .child(Icon::new(IconName::ChevronRight).size_3())
                    .child(
                        Button::new(("crumb", i))
                            .ghost()
                            .xsmall()
                            .selected(i == last)
                            .label(part.to_string())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_folder(side, target.clone(), window, cx)
                            })),
                    )
            }))
    }
}
