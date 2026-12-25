//! `ConnectModal.tsx`: asks for the password or passphrase of a saved connection.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::{AuthType, SessionConfig};
use shellferry_core::storage::SavedConnection;

use super::widgets::{self, icon};
use crate::common::connections;
use crate::common::state::{self, Session};

/// The session to open for a saved connection with these secrets.
pub fn config_of(
    conn: &SavedConnection,
    password: Option<String>,
    passphrase: Option<String>,
) -> SessionConfig {
    let key = conn.auth_type == AuthType::Key;
    SessionConfig {
        id: None,
        name: conn.name.clone(),
        host: conn.host.clone(),
        port: conn.port,
        username: conn.username.clone(),
        auth_type: conn.auth_type.clone(),
        password: password.filter(|_| !key),
        private_key_path: conn.private_key_path.clone().filter(|_| key),
        passphrase: passphrase.filter(|p| key && !p.is_empty()),
    }
}

struct ConnectDialog {
    conn: SavedConnection,
    secret: Entity<InputState>,
    error: Option<SharedString>,
    busy: bool,
    dialog: Option<DialogId>,
}

impl ConnectDialog {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let secret = self.secret.read(cx).value().to_string();
        let key = self.conn.auth_type == AuthType::Key;
        let config = config_of(
            &self.conn,
            Some(secret.clone()),
            key.then(|| secret.clone()),
        );
        let session = Session::from_saved(&self.conn, config);
        // Kept alive until the outcome, so a closed dialog still stores the new secret.
        let keep = cx.entity();
        state::connect(session, window, cx, move |view, outcome, window, cx| {
            let _keep = &keep;
            view.busy = false;
            match outcome {
                Ok(()) => {
                    view.remember(secret, cx);
                    if let Some(id) = view.dialog.take() {
                        window.close_dialog_by_id(id, cx);
                    }
                }
                Err(error) => view.error = Some(error.into()),
            }
            cx.notify();
        });
    }

    /// Replaces a stored secret that was just proven by a connection. Never adds one.
    fn remember(&self, secret: String, cx: &mut App) {
        // A typed secret reaches the disk only behind an app lock.
        if !crate::security::is_secured(cx) {
            return;
        }
        let Some(mut conn) = connections::read(cx).get(&self.conn.id).cloned() else {
            return;
        };
        let stored = if conn.auth_type == AuthType::Key {
            &mut conn.passphrase
        } else {
            &mut conn.password
        };
        if stored.as_ref().is_some_and(|old| *old != secret) && !secret.is_empty() {
            *stored = Some(secret);
            connections::save(conn, cx, |result, _| {
                if let Err(error) = result {
                    eprintln!("[ShellFerry] could not update the saved secret: {error}");
                }
            });
        }
    }
}

impl Render for ConnectDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let conn = &self.conn;
        let label = if conn.auth_type == AuthType::Key {
            "Passphrase (Optional)"
        } else {
            "Password"
        };
        let target = format!("{}@{}:{}", conn.username, conn.host, conn.port);
        div()
            .child(widgets::dialog_header(
                Some(IconName::Server),
                conn.name.clone(),
                Some(target.into()),
                widgets::close_top(),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .when_some(self.error.clone(), |body, error| {
                        body.child(widgets::error_box(error, cx))
                    })
                    .child(widgets::field(label, Input::new(&self.secret).small())),
            )
            .child(
                widgets::dialog_footer(cx)
                    .child(
                        Button::new("cancel")
                            .ghost()
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("connect")
                            .primary()
                            .small()
                            .label(if self.busy {
                                "Connecting..."
                            } else {
                                "Connect"
                            })
                            .icon(icon(IconName::ArrowRight))
                            .loading(self.busy)
                            .disabled(self.busy)
                            .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
                    ),
            )
    }
}

/// `error` is why connecting with the stored secret failed, if that was tried.
pub fn open(conn: SavedConnection, error: Option<String>, window: &mut Window, cx: &mut App) {
    let key = conn.auth_type == AuthType::Key;
    let stored = if key {
        conn.passphrase.clone()
    } else {
        conn.password.clone()
    };
    let secret = cx.new(|cx| {
        let input = InputState::new(window, cx)
            .masked(true)
            .default_value(stored.unwrap_or_default());
        if key {
            input.placeholder("Leave blank if unencrypted")
        } else {
            input
        }
    });
    let view = cx.new(|_| ConnectDialog {
        conn,
        secret: secret.clone(),
        error: error.map(Into::into),
        busy: false,
        dialog: None,
    });
    let id = widgets::open(&view, 384., true, ConnectDialog::submit, window, cx);
    view.update(cx, |view, _| view.dialog = Some(id));
    secret.update(cx, |input, cx| input.focus(window, cx));
}
