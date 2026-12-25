//! The button strip between the columns, the splitters and the bookmarks popover.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::resizable::resize_handle;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::storage::ConnectionBookmark;

use super::pane::Load;
use super::view::icon_button;
use super::{FilesPane, Side};
use crate::common::{settings, state, theme};

#[derive(Clone)]
pub(super) struct SplitDrag;

#[derive(Clone)]
pub(super) struct TreeDrag(pub Side);

impl Render for SplitDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

impl Render for TreeDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

pub(super) fn tree_splitter(side: Side, cx: &App) -> Div {
    let line = theme::current(cx).ui.line;
    div()
        .relative()
        .flex_shrink_0()
        .h(px(7.))
        .w_full()
        .bg(rgb(line))
        .child(
            resize_handle(("tree-split", side as usize), Axis::Vertical)
                .on_drag(TreeDrag(side), |drag, _, _, cx| cx.new(|_| drag.clone())),
        )
}

fn strip_button(id: &'static str, icon: IconName, label: &'static str) -> Button {
    Button::new(id)
        .outline()
        .icon(Icon::new(icon))
        .tooltip(label)
        .w(px(28.))
        .h(px(28.))
}

impl FilesPane {
    pub(super) fn render_strip(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let s = settings::get(cx);
        let (trees, sync) = (s.sftp_show_trees, s.sftp_sync_to_terminal);
        let connected = self.session.is_some();
        let can = |side: Side| connected && !self.pane(side).selection.paths.is_empty();
        let (upload, download) = (can(Side::Local), can(Side::Remote));
        let separator = || div().mt_1().w(px(28.)).h(px(1.)).bg(rgb(ui.line));
        let buttons = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .h_full()
            .px(px(6.))
            .bg(rgb(ui.app))
            .border_l_1()
            .border_r_1()
            .border_color(rgb(ui.line))
            .child(
                strip_button(
                    "upload",
                    IconName::ArrowRight,
                    "Upload to Remote Host (Push)",
                )
                .disabled(!upload)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.transfer_selection(Side::Local, window, cx)
                })),
            )
            .child(
                strip_button(
                    "download",
                    IconName::ArrowLeft,
                    "Download to Local Machine (Pull)",
                )
                .disabled(!download)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.transfer_selection(Side::Remote, window, cx)
                })),
            )
            .child(
                strip_button(
                    "trees",
                    IconName::FolderTree,
                    if trees {
                        "Hide Directory Trees"
                    } else {
                        "Show Directory Trees"
                    },
                )
                .selected(trees)
                .when(trees, |b| b.text_color(rgb(ui.accent)))
                .on_click(cx.listener(|_, _, _, cx| {
                    settings::update(cx, |s| s.sftp_show_trees = !s.sftp_show_trees);
                    cx.notify();
                })),
            )
            .child(separator())
            .child(
                strip_button(
                    "auto-cd",
                    IconName::Repeat,
                    if sync {
                        "SFTP to Terminal Auto-CD Active (Navigating folders runs cd in terminal)"
                    } else {
                        "SFTP to Terminal Auto-CD Paused (Click to enable)"
                    },
                )
                .selected(sync)
                .when(sync, |b| b.text_color(rgb(ui.success)))
                .on_click(cx.listener(|this, _, _, cx| {
                    settings::update(cx, |s| s.sftp_sync_to_terminal = !s.sftp_sync_to_terminal);
                    this.auto_cd(cx);
                    cx.notify();
                })),
            )
            .child(separator())
            .child(self.render_bookmarks(cx));
        div().flex().flex_shrink_0().h_full().child(buttons).child(
            div().relative().w(px(7.)).h_full().bg(rgb(ui.line)).child(
                resize_handle("dual-split", Axis::Horizontal)
                    .on_drag(SplitDrag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                    .on_click(|event, _, cx| {
                        if event.click_count() == 2 {
                            settings::update(cx, |s| s.sftp_split_percent = 50.);
                        }
                    }),
            ),
        )
    }

    fn transfer_selection(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.pane(side).selection.paths.clone();
        self.transfer(side == Side::Local, paths, None, window, cx);
    }

    fn render_bookmarks(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let view = cx.weak_entity();
        Popover::new("bookmarks")
            .anchor(Anchor::TopLeft)
            .open(self.bookmarks_open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                this.bookmarks_open = *open;
                cx.notify();
            }))
            .trigger(
                strip_button("bookmarks-button", IconName::Bookmark, "SFTP Bookmarks")
                    .selected(self.bookmarks_open)
                    .text_color(rgb(ui.warning)),
            )
            .content(move |_, _, cx| bookmark_list(view.clone(), cx))
    }
}

/// The line under the name, and the tooltip.
fn bookmark_text(bookmark: &ConnectionBookmark) -> (String, String) {
    let (local, remote) = (&bookmark.local_path, &bookmark.remote_path);
    let or_na = |path: &Option<String>| path.clone().unwrap_or_else(|| "N/A".into());
    let line = match (local, remote) {
        (Some(l), Some(r)) => format!("{l} ↔ {r}"),
        (None, Some(r)) => format!("Remote: {r}"),
        (l, None) => format!("Local: {}", or_na(l)),
    };
    let tooltip = format!(
        "{}\nLocal: {}\nRemote: {}",
        bookmark.name,
        or_na(local),
        or_na(remote)
    );
    (line, tooltip)
}

fn bookmark_list(view: WeakEntity<FilesPane>, cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    let session = state::read(cx).active_session();
    let bookmarks = session.map(|s| s.bookmarks.clone()).unwrap_or_default();
    let connected = session.is_some();
    let current = view.clone();
    let empty = bookmarks.is_empty();
    let rows = bookmarks.into_iter().enumerate().map(|(i, bookmark)| {
        let (paths, label) = bookmark_text(&bookmark);
        let (open, remove) = (view.clone(), view.clone());
        let id = bookmark.id.clone();
        let name = bookmark.name.clone();
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div().flex_1().min_w_0().overflow_hidden().child(
                    Button::new(("bookmark", i))
                        .ghost()
                        .w_full()
                        .h_auto()
                        .py_1()
                        .justify_start()
                        .accessibility_label(name.clone())
                        .tooltip(label)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_start()
                                .w_full()
                                .min_w_0()
                                .child(div().max_w_full().truncate().child(name))
                                .child(
                                    div()
                                        .max_w_full()
                                        .truncate()
                                        .font_family("monospace")
                                        .text_color(rgb(ui.text_muted))
                                        .child(paths),
                                ),
                        )
                        .on_click(move |_, window, cx| {
                            let _ = open.update(cx, |this, cx| {
                                if let Some(path) = bookmark.local_path.clone() {
                                    this.load(Side::Local, path, Load::Navigate, window, cx);
                                }
                                if let Some(path) = bookmark.remote_path.clone() {
                                    this.load(Side::Remote, path, Load::Navigate, window, cx);
                                }
                                this.bookmarks_open = false;
                                cx.notify();
                            });
                        }),
                ),
            )
            .child(
                icon_button(("remove-bookmark", i), IconName::X, "Delete bookmark").on_click(
                    move |_, _, cx| {
                        let _ = remove.update(cx, |this, cx| this.remove_bookmark(id.clone(), cx));
                    },
                ),
            )
    });
    div()
        .flex()
        .flex_col()
        .w(px(240.))
        .gap_1()
        .text_size(px(12.))
        .child(div().text_color(rgb(ui.text_muted)).child("SFTP BOOKMARKS"))
        .child(
            Button::new("bookmark-current")
                .ghost()
                .icon(Icon::new(IconName::Plus))
                .label("Bookmark Current Locations")
                .disabled(!connected)
                .on_click(move |_, window, cx| {
                    let _ = current.update(cx, |this, cx| this.bookmark_current(window, cx));
                }),
        )
        .children(rows)
        .when(empty, |d| {
            d.child(
                div()
                    .py_2()
                    .text_color(rgb(ui.text_muted))
                    .child("No bookmarks saved for this host yet"),
            )
        })
}
