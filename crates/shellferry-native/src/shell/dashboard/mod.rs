//! `Dashboard.tsx`: the saved connections. The page is one virtualised list.

mod rows;
mod top;

use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::AuthType;
use shellferry_core::storage::SavedConnection;

pub use self::rows::civil_date;
use self::rows::Row;
use super::widgets::{self, icon};
use super::{connect, connection_form};
use crate::common::state::{self, Session};
use crate::common::{connections, theme};

pub struct Dashboard {
    search: Entity<InputState>,
    /// `None` is "All".
    folder: Option<String>,
    collapsed: HashSet<String>,
    /// The profile whose delete button asks for confirmation.
    confirm_delete: Option<String>,
    confirm_focus: FocusHandle,
    connecting: Option<String>,
    /// A failed duplicate or delete.
    error: Option<SharedString>,
    rows: Vec<Row>,
    list: ListState,
}

impl Dashboard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search by profile name, host, or username...")
        });
        cx.observe(&search, |_, _, cx| cx.notify()).detach();
        cx.observe(&connections::entity(cx), |_, _, cx| cx.notify())
            .detach();
        // The Passkey and 2FA buttons show this.
        let security = crate::security::entity(cx);
        cx.observe(&security, |_, _, cx| cx.notify()).detach();
        let confirm_focus = cx.focus_handle();
        // The confirmation reverts as soon as it loses focus.
        cx.on_blur(&confirm_focus, window, |view, _, cx| {
            view.confirm_delete = None;
            cx.notify();
        })
        .detach();
        Self {
            search,
            folder: None,
            collapsed: HashSet::new(),
            confirm_delete: None,
            confirm_focus,
            connecting: None,
            error: None,
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, px(300.)),
        }
    }

    fn connect(&mut self, conn: SavedConnection, window: &mut Window, cx: &mut Context<Self>) {
        if self.connecting.is_some() {
            return;
        }
        let stored = conn.password.as_ref().is_some_and(|p| !p.is_empty());
        if conn.auth_type == AuthType::Password && !stored {
            return connect::open(conn, None, window, cx);
        }
        self.connecting = Some(conn.id.clone());
        self.error = None;
        cx.notify();
        let config = connect::config_of(&conn, conn.password.clone(), conn.passphrase.clone());
        let session = Session::from_saved(&conn, config);
        state::connect(session, window, cx, move |view, outcome, window, cx| {
            view.connecting = None;
            cx.notify();
            match outcome {
                Ok(()) => {
                    // The focus may be on the header: see `close_for_session`. If the user went on
                    // to another tab, the new one opened behind it and the focus stays there.
                    let state = state::read(cx);
                    let newest = state.sessions.last().map(|s| s.id());
                    if state.active.as_deref() == newest {
                        widgets::close_for_session(None, window, cx);
                    }
                }
                // A wrong or missing secret: ask for it.
                Err(error) => connect::open(conn, Some(error), window, cx),
            }
        });
    }

    fn delete_button(&self, ix: usize, conn: &SavedConnection, cx: &mut Context<Self>) -> Button {
        let id = conn.id.clone();
        if self.confirm_delete.as_ref() == Some(&conn.id) {
            return widgets::button(("confirm-delete", ix))
                .danger()
                .label("Confirm")
                .track_focus(&self.confirm_focus)
                .on_click(cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    view.confirm_delete = None;
                    let dashboard = cx.weak_entity();
                    connections::remove(&id, cx, move |result, cx| {
                        if let Err(error) = result {
                            let _ = dashboard.update(cx, |view, cx| {
                                view.error = Some(format!("Could not delete: {error}").into());
                                cx.notify();
                            });
                        }
                    });
                }));
        }
        widgets::icon_button(("delete", ix))
            .icon(icon(IconName::Trash))
            .accessibility_label(format!("Delete profile {}", conn.name))
            .tooltip("Delete profile")
            .on_click(cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.confirm_delete = Some(id.clone());
                view.confirm_focus.focus(window, cx);
                cx.notify();
            }))
    }

    fn connection_row(
        &self,
        ix: usize,
        conn: &SavedConnection,
        first: bool,
        last: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let ui = widgets::ui(cx);
        let badge = |glyph: IconName, text: String, colour: u32| {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap_1()
                .px_1p5()
                .rounded_sm()
                .bg(rgb(ui.app))
                .border_1()
                .border_color(rgb(ui.line))
                .text_size(px(11.))
                .text_color(rgb(colour))
                .child(icon(glyph).size_3())
                .child(text)
        };
        let key = conn.auth_type == AuthType::Key;
        let folder = conn.folder.clone().filter(|_| self.folder.is_none());
        let busy = self.connecting.as_ref() == Some(&conn.id);

        let info = div()
            .flex()
            .items_center()
            .gap_3()
            .min_w_0()
            .pr_4()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .size_8()
                    .rounded_md()
                    .bg(rgb(ui.app))
                    .border_1()
                    .border_color(rgb(ui.line))
                    .map(|d| {
                        if busy {
                            d.child(Spinner::new().small())
                        } else {
                            d.child(
                                icon(IconName::Server)
                                    .size_4()
                                    .text_color(rgb(ui.text_muted)),
                            )
                        }
                    }),
            )
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(conn.name.clone()),
                            )
                            .child(if key {
                                badge(IconName::Key, "key".into(), ui.text_muted)
                            } else {
                                badge(IconName::Lock, "pwd".into(), ui.text_muted)
                            })
                            .when_some(folder, |row, folder| {
                                row.child(badge(IconName::Folder, folder, ui.text_muted))
                            })
                            .when(!conn.bookmarks.is_empty(), |row| {
                                row.child(badge(
                                    IconName::Bookmark,
                                    conn.bookmarks.len().to_string(),
                                    ui.warning,
                                ))
                            }),
                    )
                    .child(
                        widgets::muted(cx)
                            .font_family(widgets::MONO)
                            .truncate()
                            .child(format!("{}@{}:{}", conn.username, conn.host, conn.port)),
                    ),
            );

        let (open, edit, copy) = (conn.clone(), conn.clone(), conn.id.clone());
        let soft = ButtonCustomVariant::new(cx)
            .color(Hsla::from(rgb(ui.primary)).opacity(0.18))
            .foreground(rgb(ui.accent).into())
            .hover(Hsla::from(rgb(ui.primary)).opacity(0.35));
        let actions = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .child(
                widgets::muted(cx)
                    .mr_2()
                    .font_family(widgets::MONO)
                    .child(rows::short_date(conn.updated_at)),
            )
            .child(
                widgets::button(("connect", ix))
                    .custom(soft)
                    .icon(icon(IconName::ArrowRight))
                    .label(if busy { "Connecting..." } else { "Connect" })
                    .tooltip("Connect session")
                    .loading(busy)
                    .disabled(self.connecting.is_some())
                    .on_click(cx.listener(move |view, _, window, cx| {
                        cx.stop_propagation();
                        view.connect(open.clone(), window, cx);
                    })),
            )
            .child(
                widgets::icon_button(("edit", ix))
                    .icon(icon(IconName::Pencil))
                    .accessibility_label(format!("Edit profile {}", conn.name))
                    .tooltip("Edit profile")
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        connection_form::open(Some(edit.clone()), window, cx);
                    }),
            )
            .child(
                widgets::icon_button(("duplicate", ix))
                    .icon(icon(IconName::Copy))
                    .accessibility_label(format!("Duplicate profile {}", conn.name))
                    .tooltip("Duplicate profile")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        let dashboard = cx.weak_entity();
                        connections::duplicate(&copy, cx, move |result, cx| {
                            if let Err(error) = result {
                                let _ = dashboard.update(cx, |view, cx| {
                                    view.error =
                                        Some(format!("Could not duplicate: {error}").into());
                                    cx.notify();
                                });
                            }
                        });
                    })),
            )
            .child(self.delete_button(ix, conn, cx));

        let whole = conn.clone();
        div().child(
            div()
                .id(("row", ix))
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .py_3()
                .bg(rgb(ui.surface))
                .border_l_1()
                .border_r_1()
                .border_b_1()
                .border_color(rgb(ui.line))
                .when(first, |d| d.border_t_1().rounded_t_lg())
                .when(last, |d| d.rounded_b_lg())
                .cursor_pointer()
                .hover(|d| d.bg(rgb(ui.hover)))
                // The keyboard way in is the Connect button.
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.connect(whole.clone(), window, cx);
                }))
                .child(info)
                .child(actions),
        )
    }

    fn row(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(ix).cloned() else {
            return Empty.into_any_element();
        };
        let ui = widgets::ui(cx);
        let body = match row {
            Row::Top => self.top(window, cx),
            Row::Locked => top::locked(cx),
            Row::Loading => div()
                .py_12()
                .flex()
                .justify_center()
                .gap_2()
                .text_color(rgb(ui.text_muted))
                .child(Spinner::new().small())
                .child("Loading connection profiles..."),
            Row::Empty => top::empty(!self.search.read(cx).value().is_empty(), cx),
            Row::Folder {
                name,
                count,
                collapsed,
            } => {
                let toggle = name.clone();
                div().pt_4().pb_1p5().child(
                    theme::focusable(div().id(("folder", ix)))
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_1()
                        .py_1()
                        .rounded_sm()
                        .cursor_pointer()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        }))
                        .child(icon(IconName::Folder).text_color(rgb(ui.accent)))
                        .child(name)
                        .child(
                            widgets::muted(cx)
                                .px_1p5()
                                .rounded_sm()
                                .bg(rgb(ui.surface))
                                .border_1()
                                .border_color(rgb(ui.line))
                                .child(count.to_string()),
                        )
                        .on_click(cx.listener(move |view, _, _, cx| {
                            if !view.collapsed.remove(&toggle) {
                                view.collapsed.insert(toggle.clone());
                            }
                            cx.notify();
                        })),
                )
            }
            Row::Connection { index, first, last } => {
                match connections::read(cx).connections.get(index).cloned() {
                    Some(conn) => self.connection_row(ix, &conn, first, last, cx),
                    None => div(),
                }
            }
        };
        // A column of at most 1280 px in the middle.
        div()
            .flex()
            .justify_center()
            .w_full()
            .child(div().w_full().max_w(px(1280.)).px_8().child(body))
            .when(ix + 1 == self.rows.len(), |d| d.pb_8())
            .into_any_element()
    }

    fn current_rows(&self, cx: &App) -> Vec<Row> {
        let store = connections::read(cx);
        let status = &store.vault_status;
        let mut rows = vec![Row::Top];
        if status.is_encrypted && !status.is_unlocked {
            rows.push(Row::Locked);
        } else if store.loading {
            rows.push(Row::Loading);
        } else {
            let found = rows::connection_rows(
                &store.connections,
                &self.search.read(cx).value(),
                self.folder.as_deref(),
                &self.collapsed,
            );
            if found.is_empty() {
                rows.push(Row::Empty);
            } else {
                rows.extend(found);
            }
        }
        rows
    }
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.current_rows(cx);
        // Replace only what changed, so the scroll position holds.
        let same = |a: &Row, b: &Row| a == b;
        let prefix = self
            .rows
            .iter()
            .zip(&rows)
            .take_while(|(a, b)| same(a, b))
            .count();
        let suffix = self.rows[prefix..]
            .iter()
            .rev()
            .zip(rows[prefix..].iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        let (old_end, new_end) = (self.rows.len() - suffix, rows.len() - suffix);
        if prefix != old_end || prefix != new_end {
            self.list.splice(prefix..old_end, new_end - prefix);
        }
        self.rows = rows;

        let view = cx.entity();
        div()
            .size_full()
            .bg(rgb(widgets::ui(cx).app))
            .text_size(px(12.))
            .line_height(relative(4. / 3.))
            .child(
                list(self.list.clone(), move |ix, window, cx| {
                    view.update(cx, |view, cx| view.row(ix, window, cx))
                })
                .size_full(),
            )
    }
}
