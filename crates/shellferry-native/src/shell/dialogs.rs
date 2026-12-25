//! `ConfirmModal` and `PromptModal`, for every feature folder.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets;

type Done = Box<dyn FnOnce(String, &mut Window, &mut App)>;

struct Ask {
    title: SharedString,
    message: SharedString,
    confirm_label: SharedString,
    danger: bool,
    input: Option<Entity<InputState>>,
    done: Option<Done>,
}

impl Ask {
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .input
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_string());
        if value.as_deref() == Some("") {
            return;
        }
        let Some(done) = self.done.take() else { return };
        window.close_dialog(cx);
        done(value.unwrap_or_default(), window, cx);
    }
}

impl Render for Ask {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lead = if self.danger {
            IconName::TriangleAlert
        } else {
            IconName::Info
        };
        let confirm = Button::new("confirm")
            .small()
            .map(|b| if self.danger { b.danger() } else { b.primary() })
            .label(self.confirm_label.clone())
            .on_click(cx.listener(|view, _, window, cx| view.submit(window, cx)));
        div()
            .child(widgets::dialog_header(
                Some(lead),
                self.title.clone(),
                None,
                widgets::close_top(),
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .p_4()
                    .when(!self.message.is_empty(), |body| {
                        body.child(self.message.clone())
                    })
                    .when_some(self.input.as_ref(), |body, input| {
                        body.child(Input::new(input).small())
                    }),
            )
            .child(
                widgets::dialog_footer(cx)
                    .child(
                        Button::new("cancel")
                            .outline()
                            .small()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(confirm),
            )
    }
}

fn ask(ask: Ask, window: &mut Window, cx: &mut App) {
    let input = ask.input.clone();
    let view = cx.new(|_| ask);
    widgets::open(&view, 384., true, Ask::submit, window, cx);
    if let Some(input) = input {
        input.update(cx, |input, cx| input.focus(window, cx));
    }
}

/// `done` runs after the dialog closed, only on confirmation.
pub fn confirm(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    danger: bool,
    done: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    ask(
        Ask {
            title: title.into(),
            message: message.into(),
            confirm_label: confirm_label.into(),
            danger,
            input: None,
            done: Some(Box::new(|_, window, cx| done(window, cx))),
        },
        window,
        cx,
    );
}

/// Asks for one line of text. `done` gets it trimmed and never empty.
#[allow(dead_code)] // For the files owner (new folder, rename).
pub fn prompt(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    initial: impl Into<SharedString>,
    confirm_label: impl Into<SharedString>,
    done: impl FnOnce(String, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let initial: SharedString = initial.into();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    ask(
        Ask {
            title: title.into(),
            message: message.into(),
            confirm_label: confirm_label.into(),
            danger: false,
            input: Some(input),
            done: Some(Box::new(done)),
        },
        window,
        cx,
    );
}
