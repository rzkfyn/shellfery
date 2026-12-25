//! Asks for the sudo password. Closing the dialog any way cancels the check.

use std::sync::mpsc::Sender;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::*;

use crate::security::modal::{self, Modal};
use crate::security::widgets;

struct Password {
    input: Entity<InputState>,
    /// Dropped with the dialog, which tells the check to stop.
    reply: Option<Sender<String>>,
    wrong: bool,
}

pub fn ask(wrong: bool, reply: Sender<String>, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| {
        let input = cx.new(|cx| InputState::new(window, cx).masked(true));
        cx.subscribe_in(
            &input,
            window,
            |view: &mut Password, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.submit(window, cx);
                }
            },
        )
        .detach();
        Password {
            input,
            reply: Some(reply),
            wrong,
        }
    });
    modal::show(view, 420., window, cx);
}

impl Password {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let password = self.input.read(cx).value().to_string();
        if password.is_empty() {
            return;
        }
        if let Some(reply) = self.reply.take() {
            // Fails only if the check already ended.
            let _ = reply.send(password);
        }
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
        window.close_dialog(cx);
    }
}

impl Modal for Password {
    fn dismissible(&self) -> bool {
        true
    }

    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }
}

impl Render for Password {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(widgets::header(
                "sudo password",
                widgets::muted("The full check reads files only an administrator can read.", cx),
                true,
                cx,
            ))
            .child("The password is sent to sudo on this connection only and is not saved.")
            .children(
                self.wrong
                    .then(|| widgets::error_box("sudo did not accept that. The password is wrong, or this account may not use sudo.", cx)),
            )
            .child(Input::new(&self.input).aria_label("sudo password"))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("password-cancel")
                            .small()
                            .label("Cancel")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.reply = None;
                                window.close_dialog(cx);
                            })),
                    )
                    .child(
                        Button::new("password-ok")
                            .primary()
                            .small()
                            .label("Continue")
                            .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx))),
                    ),
            )
    }
}
