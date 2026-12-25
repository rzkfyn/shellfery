//! Prompt, confirmation, permissions and conflict dialogs.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::models::FileStatInfo;

use super::conflict::{Action, ACTIONS};
use super::{format, FilesPane};
use crate::common::bus::Bus;
use crate::common::theme;

/// `cancelled` runs on the cancel button: closing from code skips the dialog's own callbacks.
fn footer(cancel: &'static str, confirm: Button, cancelled: impl Fn() + 'static) -> Div {
    div()
        .flex()
        .justify_end()
        .gap_2()
        .child(
            Button::new("cancel")
                .outline()
                .label(cancel)
                .on_click(move |_, window, cx| {
                    cancelled();
                    window.close_dialog(cx)
                }),
        )
        .child(confirm)
}

type Done = dyn Fn(&mut FilesPane, String, &mut Window, &mut Context<FilesPane>);

pub struct Prompt {
    pub title: String,
    pub message: Option<String>,
    /// `None` asks only for confirmation.
    pub input: Option<(String, &'static str)>,
    pub confirm: &'static str,
    pub danger: bool,
}

/// Enter confirms, Escape cancels. `done` gets the trimmed text, never an empty one.
pub fn prompt(
    prompt: Prompt,
    window: &mut Window,
    cx: &mut Context<FilesPane>,
    done: impl Fn(&mut FilesPane, String, &mut Window, &mut Context<FilesPane>) + 'static,
) {
    let view = cx.weak_entity();
    let done: Rc<Done> = Rc::new(done);
    let input = prompt.input.map(|(value, placeholder)| {
        cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(value)
        })
    });
    let (title, message) = (prompt.title, prompt.message);
    let (confirm, danger) = (prompt.confirm, prompt.danger);
    let first = Rc::new(Cell::new(true));
    window.open_dialog(cx, move |dialog, window, cx| {
        let ui = theme::current(cx).ui;
        if first.replace(false) {
            if let Some(input) = input.clone() {
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| {
                        input.focus(window, cx);
                        input.select_all(window, cx);
                    })
                });
            }
        }
        let accept = {
            let (view, done, input) = (view.clone(), done.clone(), input.clone());
            move |window: &mut Window, cx: &mut App| {
                let text = input
                    .as_ref()
                    .map(|i| i.read(cx).value().trim().to_string());
                if text.as_deref() == Some("") {
                    return false;
                }
                let _ = view.update(cx, |view, cx| {
                    done(view, text.unwrap_or_default(), window, cx)
                });
                true
            }
        };
        let button = Button::new("confirm").label(confirm);
        let button = if danger {
            button.danger()
        } else {
            button.primary()
        };
        let clicked = accept.clone();
        dialog
            .title(title.clone())
            .w(px(384.))
            .on_ok(move |_, window, cx| accept(window, cx))
            .when_some(message.clone(), |d, message| {
                d.child(div().text_color(rgb(ui.text_dim)).child(message))
            })
            .when_some(input.as_ref(), |d, input| {
                d.child(Input::new(input).aria_label(title.clone()))
            })
            .footer(footer(
                "Cancel",
                button.on_click(move |_, window, cx| {
                    if clicked(window, cx) {
                        window.close_dialog(cx);
                    }
                }),
                || {},
            ))
    });
}

struct Permissions {
    name: String,
    mode: u32,
}

impl Render for Permissions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let cell = || div().flex().justify_center().w(px(72.));
        let header = div()
            .flex()
            .text_color(rgb(ui.text_muted))
            .child(div().flex_1().child("Class"))
            .child(cell().child("Read (4)"))
            .child(cell().child("Write (2)"))
            .child(cell().child("Exec (1)"));
        let rows = [("Owner", 6), ("Group", 3), ("Public", 0)].map(|(class, shift)| {
            div().flex().child(div().flex_1().child(class)).children(
                [(4, "read"), (2, "write"), (1, "execute")].map(|(bit, verb)| {
                    let bit = bit << shift;
                    cell().child(
                        Checkbox::new(SharedString::from(format!("{class}-{verb}")))
                            .accessibility_label(format!("{class} {verb}"))
                            .checked(self.mode & bit != 0)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.mode ^= bit;
                                cx.notify();
                            })),
                    )
                }),
            )
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().truncate().child(format!("Target: {}", self.name)))
            .child(header)
            .children(rows)
            .child(
                div().flex().justify_between().child("Octal Mode:").child(
                    div()
                        .font_family("monospace")
                        .text_color(rgb(ui.accent))
                        .child(format!("0{:03o}", self.mode)),
                ),
            )
    }
}

pub fn permissions(
    name: String,
    mode: Option<u32>,
    window: &mut Window,
    cx: &mut Context<FilesPane>,
    done: impl Fn(&mut FilesPane, u32, &mut Window, &mut Context<FilesPane>) + 'static,
) {
    let view = cx.weak_entity();
    let mode = mode.filter(|m| *m != 0).unwrap_or(0o644) & 0o777;
    let form = cx.new(|_| Permissions { name, mode });
    let done = Rc::new(done);
    window.open_dialog(cx, move |dialog, _, _| {
        let accept = {
            let (view, done, form) = (view.clone(), done.clone(), form.clone());
            move |window: &mut Window, cx: &mut App| {
                let mode = form.read(cx).mode;
                let _ = view.update(cx, |view, cx| done(view, mode, window, cx));
                true
            }
        };
        let clicked = accept.clone();
        dialog
            .title("Change Permissions")
            .w(px(384.))
            .on_ok(move |_, window, cx| accept(window, cx))
            .child(form.clone())
            .footer(footer(
                "Cancel",
                Button::new("apply")
                    .primary()
                    .label("Apply (chmod)")
                    .on_click(move |_, window, cx| {
                        clicked(window, cx);
                        window.close_dialog(cx);
                    }),
                || {},
            ))
    });
}

pub struct Conflict {
    pub name: String,
    pub upload: bool,
    pub source: FileStatInfo,
    pub dest: FileStatInfo,
}

struct ConflictForm {
    conflict: Rc<Conflict>,
    action: Action,
    all: bool,
}

impl Render for ConflictForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let c = &self.conflict;
        let card = |title: String, stat: &FileStatInfo| {
            div()
                .flex_1()
                .min_w_0()
                .child(div().text_color(rgb(ui.text_muted)).child(title))
                .child(div().truncate().child(c.name.clone()))
                .child(format!("Size: {}", format::bytes(stat.size)))
                .child(format!("Modified: {}", format::date_long(stat.modified)))
        };
        let source = if c.upload { "Local" } else { "Remote" };
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(format!(
                "A file named {} already exists at the destination.",
                c.name
            ))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme::current(cx).ui.line))
                    .child(card(format!("SOURCE FILE ({source})"), &c.source))
                    .child(card("EXISTING DESTINATION".into(), &c.dest)),
            )
            .children(
                ACTIONS
                    .iter()
                    .enumerate()
                    .map(|(i, &(action, label, help))| {
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                Radio::new(("action", i))
                                    .label(label)
                                    .checked(self.action == action)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.action = action;
                                        cx.notify();
                                    })),
                            )
                            .child(div().pl_6().text_color(rgb(ui.text_muted)).child(help))
                    }),
            )
            .child(
                Checkbox::new("apply-all")
                    .label("Apply this action to all remaining transfers in current queue")
                    .checked(self.all)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.all = !this.all;
                        cx.notify();
                    })),
            )
    }
}

/// The chosen action and "apply to all", or `None` if the user cancelled.
pub async fn ask_conflict(
    conflict: Rc<Conflict>,
    cx: &mut AsyncWindowContext,
) -> Option<(Action, bool)> {
    let answer: Bus<Option<(Action, bool)>> = Bus::new();
    let sender = answer.clone();
    cx.update(|window, cx| {
        let form = cx.new(|_| ConflictForm {
            conflict,
            action: Action::Overwrite,
            all: false,
        });
        window.open_dialog(cx, move |dialog, _, _| {
            let accept = {
                let (sender, form) = (sender.clone(), form.clone());
                move |cx: &mut App| {
                    let form = form.read(cx);
                    sender.send(Some((form.action, form.all)));
                }
            };
            let clicked = accept.clone();
            let closed = sender.clone();
            let cancelled = sender.clone();
            dialog
                .title("Transfer Conflict: Target Exists")
                .w(px(512.))
                .overlay_closable(false)
                .on_ok(move |_, _, cx| {
                    accept(cx);
                    true
                })
                // After any way of closing; the first answer wins.
                .on_close(move |_, _, _| closed.send(None))
                .child(form.clone())
                .footer(footer(
                    "Cancel Transfer",
                    Button::new("apply")
                        .primary()
                        .label("Apply Action")
                        .on_click(move |_, window, cx| {
                            clicked(cx);
                            window.close_dialog(cx);
                        }),
                    move || cancelled.send(None),
                ))
        });
    })
    .ok()?;
    answer.recv().await.into_iter().next().flatten()
}
