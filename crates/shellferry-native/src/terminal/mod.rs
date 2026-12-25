//! Owner: terminal (terminal view, find, context menu, Commands menu, History panel).

use gpui_kit::*;

use crate::common::events::{self, AppEvent, Output};
use crate::common::{state, theme};

/// Called before each connect, reconnects included, so keep one terminal per id. Return the
/// parser for this session's output; it runs on the SSH reader thread. Drop a terminal when its id
/// leaves `AppState::sessions`.
pub fn open_output(_session_id: &str, _cx: &mut App) -> Output {
    // Placeholder: the real handler feeds an alacritty_terminal::Term shared with the view.
    Box::new(|_data| {})
}

pub struct TerminalPane {}

impl TerminalPane {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&events::hub(cx), |_, _, event: &AppEvent, cx| {
            if matches!(event, AppEvent::Output(id) if Some(id) == state::read(cx).active.as_ref())
            {
                cx.notify();
            }
        })
        .detach();
        Self {}
    }
}

impl Render for TerminalPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(id) = &state::read(cx).active {
            events::output_drawn(id, cx);
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(theme::current(cx).terminal.background))
            .text_color(rgb(theme::current(cx).terminal.foreground))
            .child("Terminal")
    }
}

pub struct HistoryPanel {}

impl HistoryPanel {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {}
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_3().child("History")
    }
}
