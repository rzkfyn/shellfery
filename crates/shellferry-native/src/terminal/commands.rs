//! The Commands menu (`QuickCommandsDropdown.tsx`).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::storage::{QuickCommand, SavedConnection};

use super::pane::TerminalPane;
use crate::common::{connections, state, theme};

const SNIPPETS: [(&str, &str); 6] = [
    ("System Monitor", "htop"),
    ("Disk Usage", "df -h"),
    ("Memory Info", "free -m"),
    ("Docker Containers", "docker ps"),
    ("Listening Ports", "ss -tulpn"),
    ("Uptime & Load", "uptime"),
];

pub struct Commands {
    open: bool,
    adding: bool,
    label: Entity<InputState>,
    command: Entity<InputState>,
    error: Option<String>,
}

impl Commands {
    pub fn new(window: &mut Window, cx: &mut Context<TerminalPane>) -> Self {
        let mut input =
            |placeholder: &'static str| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    match event {
                        InputEvent::PressEnter { .. } => this.add_command(window, cx),
                        InputEvent::Change => cx.notify(),
                        _ => {}
                    }
                })
                .detach();
                input
            };
        Self {
            open: false,
            adding: false,
            label: input("Label (e.g. Restart Nginx)"),
            command: input("Command (e.g. systemctl restart nginx)"),
            error: None,
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.adding = false;
        self.error = None;
    }
}

/// The saved connection of the active session, if it has one that is readable now.
pub fn saved_connection(cx: &App) -> Option<SavedConnection> {
    let id = state::read(cx).active_session()?.saved_id.as_deref()?;
    connections::read(cx).get(id).cloned()
}

impl TerminalPane {
    fn run_command(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.commands.close();
        self.send(format!("{command}\r").as_bytes(), cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save_commands(&mut self, profile: SavedConnection, cx: &mut Context<Self>) {
        self.commands.error = None;
        let view = cx.weak_entity();
        connections::save(profile, cx, move |result, cx| {
            if let Err(error) = result {
                let _ = view.update(cx, |this, cx| {
                    this.commands.error = Some(error);
                    cx.notify();
                });
            }
        });
        cx.notify();
    }

    fn add_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value =
            |input: &Entity<InputState>, cx: &App| input.read(cx).value().trim().to_string();
        let label = value(&self.commands.label, cx);
        let command = value(&self.commands.command, cx);
        if label.is_empty() || command.is_empty() {
            return;
        }
        let Some(mut profile) = saved_connection(cx) else {
            self.commands.error = Some("Save this host as a connection to keep commands.".into());
            cx.notify();
            return;
        };
        profile.quick_commands.push(QuickCommand {
            id: uuid::Uuid::new_v4().to_string(),
            label,
            command,
        });
        for input in [&self.commands.label, &self.commands.command] {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.commands.adding = false;
        self.save_commands(profile, cx);
    }

    fn delete_command(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(mut profile) = saved_connection(cx) {
            profile.quick_commands.retain(|c| c.id != id);
            self.save_commands(profile, cx);
        }
    }

    pub fn commands_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let toggle = view.clone();
        Popover::new("quick-commands")
            .open(self.commands.open)
            .on_open_change(move |open, _, cx| {
                toggle.update(cx, |this, cx| {
                    this.commands.close();
                    this.commands.open = *open;
                    cx.notify();
                });
            })
            .trigger(
                Button::new("commands")
                    .outline()
                    .xsmall()
                    .icon(Icon::new(IconName::Zap).text_color(rgb(theme::WARNING)))
                    .label("Commands")
                    .selected(self.commands.open)
                    .tooltip("Quick Commands"),
            )
            .content(move |_, _, cx| view.update(cx, |this, cx| this.commands_body(cx)))
    }

    fn commands_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let ui = theme::current(cx).ui;
        let commands = &self.commands;
        let (adding, error) = (commands.adding, commands.error.clone());
        let blank = |input: &Entity<InputState>| input.read(cx).value().trim().is_empty();
        let incomplete = blank(&commands.label) || blank(&commands.command);
        let (label_input, command_input) = (commands.label.clone(), commands.command.clone());
        let host = state::read(cx)
            .active_session()
            .map(|s| s.quick_commands.clone())
            .unwrap_or_default();
        let saved = saved_connection(cx).is_some();

        let heading = |text: &'static str| {
            div()
                .px_3()
                .py_1()
                .text_size(px(11.))
                .text_color(rgb(theme::TEXT_MUTED))
                .child(text)
        };
        let row = |id: SharedString, label: &str, command: &str| {
            let text = command.to_string();
            theme::focusable(div().id(id))
                .flex()
                .flex_1()
                .min_w_0()
                .flex_col()
                .px_3()
                .py_1()
                .cursor_pointer()
                .hover(|d| d.bg(rgb(ui.hover)))
                .child(div().truncate().child(label.to_string()))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(rgb(theme::TEXT_MUTED))
                        .child(command.to_string()),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.run_command(&text, window, cx)),
                )
        };

        let host_rows: Vec<AnyElement> = host
            .iter()
            .map(|c| {
                let id = c.id.clone();
                div()
                    .flex()
                    .items_center()
                    .child(row(format!("host-{}", c.id).into(), &c.label, &c.command))
                    .when(saved, |d| {
                        d.child(
                            Button::new(SharedString::from(format!("delete-{}", c.id)))
                                .ghost()
                                .xsmall()
                                .icon(IconName::Trash)
                                .tooltip(format!("Delete command {}", c.label))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.delete_command(&id, cx)),
                                ),
                        )
                    })
                    .into_any_element()
            })
            .collect();
        let snippet_rows: Vec<AnyElement> = SNIPPETS
            .iter()
            .map(|(label, command)| {
                div()
                    .flex()
                    .items_center()
                    .child(row((*label).into(), label, command))
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size_3()
                            .mr_2()
                            .text_color(rgb(theme::TEXT_MUTED)),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .w(px(256.))
            .flex()
            .flex_col()
            .text_size(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_2()
                    .pb_1()
                    .border_b_1()
                    .border_color(rgb(ui.line))
                    .child("Quick Commands")
                    .child(
                        Button::new("add-command")
                            .ghost()
                            .xsmall()
                            .icon(if adding { IconName::X } else { IconName::Plus })
                            .label(if adding { "Cancel" } else { "Add" })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.commands.adding = !this.commands.adding;
                                this.commands.error = None;
                                if this.commands.adding {
                                    this.commands
                                        .label
                                        .update(cx, |input, cx| input.focus(window, cx));
                                }
                                cx.notify();
                            })),
                    ),
            )
            .when(adding, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .py_2()
                        .child(
                            Input::new(&label_input)
                                .xsmall()
                                .aria_label("Command label"),
                        )
                        .child(
                            Input::new(&command_input)
                                .xsmall()
                                .aria_label("Shell command"),
                        )
                        .child(
                            Button::new("save-snippet")
                                .primary()
                                .xsmall()
                                .label("Save Snippet")
                                .disabled(incomplete)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_command(window, cx)),
                                ),
                        ),
                )
            })
            .when_some(error, |d, error| {
                d.child(div().px_2().text_color(rgb(theme::DANGER)).child(error))
            })
            .child(
                div()
                    .id("command-list")
                    .max_h(px(224.))
                    .overflow_y_scroll()
                    .py_1()
                    .when(!host_rows.is_empty(), |d| {
                        d.child(heading("HOST COMMANDS")).children(host_rows)
                    })
                    .child(heading("SYSTEM SNIPPETS"))
                    .children(snippet_rows),
            )
            .into_any_element()
    }
}
