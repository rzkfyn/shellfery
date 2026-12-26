//! `NewConnectionModal.tsx`: the new and edit connection profile form.

mod lists;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{Disableable as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::AuthType;
use shellferry_core::storage::{ConnectionBookmark, QuickCommand, SavedConnection};

use self::lists::{entry, Entry, List};
use super::connect::config_of;
use super::dialogs;
use super::widgets::{self, icon};
use crate::common::connections;
use crate::common::state::{self, Session};
use crate::security::{self, Onboarded};

struct Form {
    /// `None` for a new profile.
    editing: Option<SavedConnection>,
    id: String,
    name: Entity<InputState>,
    folder: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
    key_path: Entity<InputState>,
    passphrase: Entity<InputState>,
    auth: AuthType,
    remember: bool,
    original_keys: bool,
    bookmarks: Vec<Entry>,
    commands: Vec<Entry>,
    show: [bool; 2],
    error: Option<SharedString>,
    busy: bool,
    dialog: Option<DialogId>,
}

fn input(
    value: &str,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let value = value.to_string();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

impl Form {
    fn new(editing: Option<SavedConnection>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let conn = editing.as_ref();
        let text = |f: fn(&SavedConnection) -> Option<&str>| conn.and_then(f).unwrap_or_default();
        let name = input(
            text(|c| Some(&c.name)),
            "e.g. Production Server",
            window,
            cx,
        );
        let folder = input(
            text(|c| c.folder.as_deref()),
            "e.g. Production or Work/API",
            window,
            cx,
        );
        let host = input(text(|c| Some(&c.host)), "10.0.0.1", window, cx);
        let port = input(&conn.map_or(22, |c| c.port).to_string(), "22", window, cx);
        let username = input(conn.map_or("root", |c| &c.username), "", window, cx);
        let password = input(
            text(|c| c.password.as_deref()),
            "Not stored on device",
            window,
            cx,
        );
        let key_path = input(
            text(|c| c.private_key_path.as_deref()),
            "~/.ssh/id_ed25519",
            window,
            cx,
        );
        let passphrase = input(
            text(|c| c.passphrase.as_deref()),
            "Not stored on device",
            window,
            cx,
        );
        for secret in [&password, &passphrase] {
            secret.update(cx, |input, cx| input.set_masked(true, window, cx));
        }
        // The buttons follow these.
        cx.observe(&host, |_, _, cx| cx.notify()).detach();
        cx.observe(&username, |_, _, cx| cx.notify()).detach();

        let bookmarks: Vec<Entry> = conn
            .map_or(&[][..], |c| &c.bookmarks)
            .iter()
            .map(|b| {
                let values = [
                    b.name.as_str(),
                    b.local_path.as_deref().unwrap_or_default(),
                    b.remote_path.as_deref().unwrap_or_default(),
                ];
                entry(List::Bookmarks, b.id.clone(), &values, window, cx)
            })
            .collect();
        let commands: Vec<Entry> = conn
            .map_or(&[][..], |c| &c.quick_commands)
            .iter()
            .map(|q| {
                let values = [q.label.as_str(), q.command.as_str()];
                entry(List::Commands, q.id.clone(), &values, window, cx)
            })
            .collect();

        Self {
            id: conn.map_or_else(|| uuid::Uuid::new_v4().to_string(), |c| c.id.clone()),
            auth: conn.map_or(AuthType::Password, |c| c.auth_type.clone()),
            remember: conn.is_none_or(|c| c.password.is_some() || c.passphrase.is_some()),
            show: [!bookmarks.is_empty(), !commands.is_empty()],
            original_keys: conn.is_some_and(|c| c.original_key_codes),
            name,
            folder,
            host,
            port,
            username,
            password,
            key_path,
            passphrase,
            bookmarks,
            commands,
            editing,
            error: None,
            busy: false,
            dialog: None,
        }
    }

    fn complete(&self, cx: &App) -> bool {
        !self.host.read(cx).value().trim().is_empty()
            && !self.username.read(cx).value().trim().is_empty()
    }

    /// The profile as typed. Secrets are left out unless "remember" is ticked.
    fn profile(&self, cx: &App) -> SavedConnection {
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let optional = |text: String| Some(text).filter(|t| !t.is_empty());
        let host = value(&self.host).trim().to_string();
        let name = value(&self.name);
        let key = self.auth == AuthType::Key;
        SavedConnection {
            id: self.id.clone(),
            name: if name.is_empty() { host.clone() } else { name },
            host,
            port: value(&self.port)
                .trim()
                .parse()
                .ok()
                .filter(|p| *p != 0)
                .unwrap_or(22),
            username: value(&self.username).trim().to_string(),
            auth_type: self.auth.clone(),
            private_key_path: optional(value(&self.key_path)).filter(|_| key),
            password: optional(value(&self.password)).filter(|_| !key && self.remember),
            passphrase: optional(value(&self.passphrase)).filter(|_| key && self.remember),
            folder: optional(value(&self.folder).trim().to_string()),
            bookmarks: self
                .bookmarks
                .iter()
                .map(|e| ConnectionBookmark {
                    id: e.id.clone(),
                    name: value(&e.inputs[0]),
                    local_path: optional(value(&e.inputs[1])),
                    remote_path: optional(value(&e.inputs[2])),
                })
                .collect(),
            quick_commands: self
                .commands
                .iter()
                .map(|e| QuickCommand {
                    id: e.id.clone(),
                    label: value(&e.inputs[0]),
                    command: value(&e.inputs[1]),
                })
                .collect(),
            original_key_codes: self.original_keys,
            created_at: self.editing.as_ref().map_or(0, |c| c.created_at),
            updated_at: 0,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.complete(cx) {
            return;
        }
        // Nothing is written until the app has a lock. Closing the question writes nothing.
        if !security::is_secured(cx) {
            let view = cx.entity();
            security::open_onboarding(false, window, cx, move |_, window, cx| {
                view.update(cx, |view, cx| view.save(window, cx));
            });
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let profile = self.profile(cx);
        self.store(profile, window, cx);
    }

    /// Saves and closes, or shows why not.
    fn store(&mut self, profile: SavedConnection, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let handle = window.window_handle();
        connections::save(profile, cx, move |result, cx| {
            let _ = handle.update(cx, |_, window, cx| {
                view.update(cx, |view, cx| {
                    view.busy = false;
                    match result {
                        Ok(_) => view.close(window, cx),
                        Err(error) if view.dialog.is_some() => view.error = Some(error.into()),
                        // Save & Connect closed the form before saving.
                        Err(error) => dialogs::confirm(
                            "Profile Not Saved",
                            error,
                            "OK",
                            false,
                            |_, _| {},
                            window,
                            cx,
                        ),
                    }
                    cx.notify();
                })
            });
        });
    }

    fn save_and_connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.complete(cx) {
            return;
        }
        if !security::is_secured(cx) {
            let view = cx.entity();
            security::open_onboarding(true, window, cx, move |choice, window, cx| {
                view.update(cx, |view, cx| match choice {
                    Onboarded::Secured => view.save_and_connect(window, cx),
                    Onboarded::ConnectOnly => view.connect(false, window, cx),
                });
            });
            return;
        }
        self.connect(true, window, cx);
    }

    /// Connects with what was typed; `save` stores the profile once that worked.
    fn connect(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || !self.complete(cx) {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let profile = self.profile(cx);
        let value = |input: &Entity<InputState>| input.read(cx).value().to_string();
        // Connect with what was typed, remembered or not.
        let config = config_of(
            &profile,
            Some(value(&self.password)),
            Some(value(&self.passphrase)),
        );
        let session = if save {
            Session::from_saved(&profile, config)
        } else {
            // Not tied to a profile, so nothing later writes one for this tab.
            let mut session = Session::new(config);
            session.bookmarks = profile.bookmarks.clone();
            session.quick_commands = profile.quick_commands.clone();
            session.original_key_codes = profile.original_key_codes;
            session
        };
        // Kept alive until the outcome, so a closed dialog still saves the profile.
        let keep = cx.entity();
        state::connect(session, window, cx, move |view, outcome, window, cx| {
            let _keep = &keep;
            match outcome {
                Ok(()) => {
                    // Now, not after the save: see `close_for_session`.
                    widgets::close_for_session(view.dialog.take(), window, cx);
                    // Only a profile that connects is saved.
                    if save {
                        view.store(profile, window, cx);
                    }
                }
                Err(error) => {
                    view.busy = false;
                    view.error = Some(error.into());
                    cx.notify();
                }
            }
        });
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Select Private Key".into()),
        });
        cx.spawn_in(window, async move |view, cx| {
            let picked = paths.await;
            let _ = view.update_in(cx, |view, window, cx| match picked {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.first() {
                        let text = path.display().to_string();
                        view.key_path
                            .update(cx, |input, cx| input.set_value(text, window, cx));
                    }
                }
                Ok(Err(error)) => {
                    view.error = Some(format!("Could not open the file picker: {error}").into());
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn credentials(&self, cx: &mut Context<Self>) -> Div {
        let small = |input: &Entity<InputState>, cx: &App| widgets::input(input, cx);
        let auth = |auth: AuthType, label: &'static str, glyph, cx: &mut Context<Self>| {
            let selected = self.auth == auth;
            widgets::button(label)
                .flex_1()
                .map(|b| if selected { b.primary() } else { b })
                .icon(icon(glyph))
                .label(label)
                .toggled(selected)
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.auth = auth.clone();
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .flex_1()
            .min_w_0()
            .child(widgets::field("Profile Name", small(&self.name, cx)))
            .child(widgets::field(
                "Folder / Group (Optional)",
                small(&self.folder, cx),
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        widgets::field("Host / IP Target *", small(&self.host, cx))
                            .flex_1()
                            .min_w_0(),
                    )
                    .child(widgets::field("Port", small(&self.port, cx)).w(px(90.))),
            )
            .child(widgets::field("Username *", small(&self.username, cx)))
            .child(widgets::field(
                "Authentication Method",
                div()
                    .flex()
                    .gap_1()
                    .child(auth(AuthType::Password, "Password", IconName::Lock, cx))
                    .child(auth(AuthType::Key, "Private Key", IconName::Key, cx)),
            ))
            .map(|column| {
                if self.auth == AuthType::Password {
                    column.child(widgets::field("Password", small(&self.password, cx)))
                } else {
                    let browse = widgets::button("browse")
                        .w(px(32.))
                        .px_0()
                        .icon(icon(IconName::FolderOpen))
                        .accessibility_label("Browse for private key file")
                        .tooltip("Browse Files")
                        .on_click(cx.listener(|view, _, window, cx| view.browse(window, cx)));
                    column
                        .child(widgets::field(
                            "Key Path",
                            div()
                                .flex()
                                .gap_1p5()
                                .child(div().flex_1().min_w_0().child(small(&self.key_path, cx)))
                                .child(browse),
                        ))
                        .child(widgets::field(
                            "Passphrase (Optional)",
                            small(&self.passphrase, cx),
                        ))
                }
            })
            .child(
                Checkbox::new("remember")
                    .xsmall()
                    .label("Remember password/passphrase in profile")
                    .checked(self.remember)
                    .on_click(cx.listener(|view, checked, _, cx| {
                        view.remember = *checked;
                        cx.notify();
                    })),
            )
            .child(widgets::field(
                "Terminal keys",
                widgets::choices(
                    &[("Standard", false), ("Original key codes", true)],
                    self.original_keys,
                    {
                        let view = cx.entity();
                        move |original, _, cx| {
                            view.update(cx, |view, cx| {
                                view.original_keys = original;
                                cx.notify();
                            })
                        }
                    },
                ),
            ))
    }
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if self.editing.is_some() {
            "Edit Connection Profile"
        } else {
            "New Connection Profile"
        };
        let disabled = self.busy || !self.complete(cx);
        let body = div()
            .id("connection-form")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(self.error.clone(), |body, error| {
                body.child(widgets::error_box(error, cx))
            })
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_5()
                    .child(self.credentials(cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .flex_1()
                            .min_w_0()
                            .child(self.list_card(List::Bookmarks, cx))
                            .child(self.list_card(List::Commands, cx)),
                    ),
            );
        let footer = widgets::dialog_footer(cx)
            .child(
                widgets::button("cancel")
                    .ghost()
                    .label("Cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                widgets::button("save")
                    .icon(icon(IconName::Save))
                    .label("Save")
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, window, cx| view.save(window, cx))),
            )
            .child(
                widgets::button("save-connect")
                    .primary()
                    .icon(icon(IconName::ArrowRight))
                    .label(if self.busy {
                        "Connecting..."
                    } else {
                        "Save & Connect"
                    })
                    .loading(self.busy)
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, window, cx| view.save_and_connect(window, cx))),
            );
        div()
            .flex()
            .flex_col()
            .h(widgets::dialog_height(window, 620.))
            .child(widgets::dialog_header(
                None,
                title,
                None,
                widgets::close_top(),
                cx,
            ))
            .child(body)
            .child(footer)
    }
}

pub fn open(editing: Option<SavedConnection>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| Form::new(editing, window, cx));
    let id = widgets::open(&view, 768., true, Form::save_and_connect, window, cx);
    let name = view.update(cx, |view, _| {
        view.dialog = Some(id);
        view.name.clone()
    });
    name.update(cx, |input, cx| input.focus(window, cx));
}
