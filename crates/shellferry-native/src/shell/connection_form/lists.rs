//! The form's two editable lists: SFTP bookmarks and quick commands.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{input, Form};
use crate::shell::widgets::{self, icon};

/// A bookmark (name, local, remote) or a quick command (label, command).
pub(super) struct Entry {
    pub(super) id: String,
    pub(super) inputs: Vec<Entity<InputState>>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum List {
    Bookmarks,
    Commands,
}

impl List {
    fn placeholders(self) -> &'static [&'static str] {
        match self {
            List::Bookmarks => &[
                "Bookmark Name (e.g. Web Root)",
                "Local Dir (Optional)",
                "Remote Dir (/var/www)",
            ],
            List::Commands => &[
                "Label (e.g. Docker Status)",
                "Command (e.g. docker compose ps)",
            ],
        }
    }
}

pub(super) fn entry(
    list: List,
    id: String,
    values: &[&str],
    window: &mut Window,
    cx: &mut App,
) -> Entry {
    let inputs = list
        .placeholders()
        .iter()
        .zip(values)
        .map(|(placeholder, value)| input(value, placeholder, window, cx))
        .collect();
    Entry { id, inputs }
}

impl Form {
    fn add(&mut self, list: List, window: &mut Window, cx: &mut Context<Self>) {
        let id = uuid::Uuid::new_v4().to_string();
        let (entries, label) = match list {
            List::Bookmarks => (&mut self.bookmarks, "Bookmark"),
            List::Commands => (&mut self.commands, "Command"),
        };
        let first = format!("{label} {}", entries.len() + 1);
        let added = entry(list, id, &[first.as_str(), "", ""], window, cx);
        entries.push(added);
        self.show[list as usize] = true;
        cx.notify();
    }

    pub(super) fn list_card(&self, list: List, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let (entries, title, glyph, key) = match list {
            List::Bookmarks => (&self.bookmarks, "SFTP Bookmarks", IconName::Bookmark, "bm"),
            List::Commands => (&self.commands, "Quick Commands", IconName::Zap, "qc"),
        };
        let shown = self.show[list as usize];
        let ids = match list {
            List::Bookmarks => ["toggle-bookmarks", "add-bookmark", "bookmark-list"],
            List::Commands => ["toggle-commands", "add-command", "command-list"],
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                Button::new(ids[0])
                    .ghost()
                    .xsmall()
                    .icon(icon(glyph).text_color(rgb(ui.warning)))
                    .label(format!("{title} ({})", entries.len()))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.show[list as usize] = !view.show[list as usize];
                        cx.notify();
                    })),
            )
            .child(
                Button::new(ids[1])
                    .ghost()
                    .xsmall()
                    .icon(icon(IconName::Plus))
                    .label("Add")
                    .on_click(cx.listener(move |view, _, window, cx| view.add(list, window, cx))),
            );
        let rows = entries.iter().enumerate().map(|(ix, entry)| {
            let id = entry.id.clone();
            let remove = Button::new((key, ix))
                .ghost()
                .xsmall()
                .icon(icon(IconName::Trash))
                .accessibility_label(format!("Remove {title} entry {}", ix + 1))
                .tooltip("Remove")
                .on_click(cx.listener(move |view, _, _, cx| {
                    let entries = match list {
                        List::Bookmarks => &mut view.bookmarks,
                        List::Commands => &mut view.commands,
                    };
                    entries.retain(|e| e.id != id);
                    cx.notify();
                }));
            div()
                .flex()
                .flex_col()
                .gap_1p5()
                .p_2()
                .rounded_md()
                .bg(rgb(ui.app))
                .border_1()
                .border_color(rgb(ui.line))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&entry.inputs[0]).small()))
                        .child(remove),
                )
                .child(
                    div().flex().gap_2().children(
                        entry.inputs[1..]
                            .iter()
                            .map(|input| div().flex_1().child(Input::new(input).small())),
                    ),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .bg(rgb(ui.surface_subtle))
            .border_1()
            .border_color(rgb(ui.line))
            .child(head)
            .when(shown && !entries.is_empty(), |card| {
                card.child(
                    div()
                        .id(ids[2])
                        .flex()
                        .flex_col()
                        .gap_2()
                        .max_h(px(160.))
                        .overflow_y_scroll()
                        .children(rows),
                )
            })
    }
}
