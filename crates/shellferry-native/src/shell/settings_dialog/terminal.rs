//! `TerminalTab.tsx`.

use gpui_kit::*;

use super::section;
use crate::common::settings::{self, CursorStyle};
use crate::shell::widgets;

const SCROLLBACK: [(&str, usize); 4] = [
    ("1,000 lines", 1000),
    ("5,000 lines (Default)", 5000),
    ("10,000 lines", 10_000),
    ("20,000 lines", 20_000),
];

pub(super) fn tab(cx: &App) -> Div {
    let now = settings::get(cx);
    let cursor = widgets::choices(
        &[
            ("Block ( █ )", CursorStyle::Block),
            ("Underline ( _ )", CursorStyle::Underline),
            ("Bar ( │ )", CursorStyle::Bar),
        ],
        now.cursor_style,
        |style, _, cx| settings::update(cx, |s| s.cursor_style = style),
    );
    let toggle = |id,
                  title: &'static str,
                  description: &'static str,
                  checked,
                  store: fn(&mut settings::Settings, bool)| {
        widgets::setting_row(
            title,
            description,
            widgets::switch(id, title, checked, move |value, _, cx| {
                settings::update(cx, |s| store(s, value))
            }),
            cx,
        )
        .pt_3()
        .border_t_1()
        .border_color(rgb(widgets::ui(cx).line))
    };
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(widgets::field("Cursor Style", cursor))
        .child(toggle(
            "cursor-blink",
            "Cursor Blinking",
            "Animate cursor pulse in active terminal",
            now.cursor_blink,
            |s, v| s.cursor_blink = v,
        ))
        .child(section(
            "Scrollback Buffer Lines",
            "Maximum lines of terminal history kept in memory per session.",
            div().flex().child(widgets::dropdown(
                "scrollback",
                "Scrollback Buffer Lines",
                SCROLLBACK.iter().map(|(name, _)| (*name).into()).collect(),
                SCROLLBACK.iter().position(|(_, v)| *v == now.scrollback),
                |ix, _, cx| settings::update(cx, |s| s.scrollback = SCROLLBACK[ix].1),
            )),
            cx,
        ))
        .child(toggle(
            "copy-on-select",
            "Copy on Select",
            "Automatically copy highlighted text to clipboard",
            now.copy_on_select,
            |s, v| s.copy_on_select = v,
        ))
        .child(toggle(
            "confirm-close",
            "Confirm on Close Tab",
            "Ask confirmation before terminating active SSH session",
            now.confirm_close_session,
            |s, v| s.confirm_close_session = v,
        ))
}
