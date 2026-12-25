//! Theme cards with a small terminal and file list each. A card applies its theme on focus or
//! click; arrows move, Enter keeps, Escape or Skip goes back.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{Cancel, DialogId};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::*;

use super::widgets;
use crate::common::theme::{self, Preset, PRESETS};

const COLUMNS: isize = 4;

type Done = Box<dyn FnOnce(&mut Window, &mut App)>;

struct Picker {
    /// The theme to go back to on Skip.
    previous: &'static str,
    cards: Vec<FocusHandle>,
    done: Option<Done>,
    dialog: Option<DialogId>,
}

impl Picker {
    fn finish(&mut self, keep: bool, window: &mut Window, cx: &mut App) {
        let Some(done) = self.done.take() else { return };
        if !keep {
            theme::set(self.previous, cx);
        }
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
        done(window, cx);
    }

    fn step(&mut self, by: isize, window: &mut Window, cx: &mut App) {
        let now = self
            .cards
            .iter()
            .position(|card| card.is_focused(window))
            .unwrap_or_default() as isize;
        let next = now + by;
        if let Some(card) = usize::try_from(next).ok().and_then(|i| self.cards.get(i)) {
            card.focus(window, cx);
        }
    }

    fn card(&self, ix: usize, preset: &'static Preset, cx: &mut Context<Self>) -> impl IntoElement {
        let (ui, term) = (preset.ui, preset.terminal);
        let current = theme::current(cx);
        let selected = current.id == preset.id;
        let line = |colour: u32, text: &'static str| div().text_color(rgb(colour)).child(text);
        let file = |colour: u32, name: &'static str, size: &'static str| {
            div()
                .flex()
                .justify_between()
                .px_1p5()
                .child(div().text_color(rgb(colour)).child(name))
                .child(div().text_color(rgb(ui.text_muted)).child(size))
        };
        div()
            .id(preset.id)
            .track_focus(&self.cards[ix])
            .w(px(170.))
            .flex()
            .flex_col()
            .rounded_lg()
            .overflow_hidden()
            .border_2()
            .border_color(rgb(if selected {
                current.ui.accent
            } else {
                current.ui.line
            }))
            .cursor_pointer()
            .text_size(px(10.))
            .child(
                div()
                    .p_1p5()
                    .bg(rgb(term.background))
                    .font_family(widgets::MONO)
                    .child(line(term.ansi[10], "user@host:~$ ls"))
                    .child(line(term.foreground, "notes.txt  build.sh"))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .children(term.ansi[1..7].iter().map(|c| line(*c, "■"))),
                    ),
            )
            .child(
                div()
                    .py_1()
                    .bg(rgb(ui.surface))
                    .child(file(ui.accent, "projects/", "--"))
                    .child(file(ui.text, "readme.md", "3 KB").bg(rgb(ui.hover)))
                    .child(file(ui.text_dim, "deploy.sh", "1 KB")),
            )
            .child(
                div()
                    .px_1p5()
                    .py_1()
                    .bg(rgb(ui.app))
                    .text_color(rgb(ui.text))
                    .text_size(px(11.))
                    .truncate()
                    .child(preset.name),
            )
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                theme::set(preset.id, cx);
                if event.is_keyboard() {
                    view.finish(true, window, cx);
                } else {
                    view.cards[ix].focus(window, cx);
                }
            }))
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards: Vec<AnyElement> = PRESETS
            .iter()
            .enumerate()
            .map(|(ix, preset)| self.card(ix, preset, cx).into_any_element())
            .collect();
        div()
            .on_action(cx.listener(|view, _: &Cancel, window, cx| view.finish(false, window, cx)))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                let by = match event.keystroke.key.as_str() {
                    "left" => -1,
                    "right" => 1,
                    "up" => -COLUMNS,
                    "down" => COLUMNS,
                    _ => return,
                };
                view.step(by, window, cx);
                cx.stop_propagation();
            }))
            .child(widgets::dialog_header(
                None,
                "Choose a theme",
                Some("Arrow keys to preview, Enter to keep. Change it later in Settings.".into()),
                None,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .p_3()
                    .children(cards),
            )
            .child(
                widgets::dialog_footer(cx)
                    .child(Button::new("skip").ghost().small().label("Skip").on_click(
                        cx.listener(|view, _, window, cx| view.finish(false, window, cx)),
                    ))
                    .child(
                        Button::new("keep")
                            .primary()
                            .small()
                            .label("Use this theme")
                            .on_click(
                                cx.listener(|view, _, window, cx| view.finish(true, window, cx)),
                            ),
                    ),
            )
    }
}

/// `done` runs once the picker is closed, kept or skipped.
pub fn open(done: impl FnOnce(&mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) {
    let previous = theme::current(cx).id;
    let view = cx.new(|cx| {
        let cards: Vec<FocusHandle> = PRESETS
            .iter()
            .map(|_| cx.focus_handle().tab_stop(true))
            .collect();
        for (card, preset) in cards.iter().zip(PRESETS.iter()) {
            cx.on_focus(card, window, |_, _, cx| cx.notify()).detach();
            cx.on_focus(card, window, move |_, _, cx| theme::set(preset.id, cx))
                .detach();
        }
        Picker {
            previous,
            cards,
            done: Some(Box::new(done)),
            dialog: None,
        }
    });
    // Four cards and their gaps.
    let id = widgets::open(
        &view,
        732.,
        false,
        |view, window, cx| view.finish(true, window, cx),
        window,
        cx,
    );
    let first = view.update(cx, |view, _| {
        view.dialog = Some(id);
        let now = PRESETS.iter().position(|p| p.id == previous).unwrap_or(0);
        view.cards[now].clone()
    });
    first.focus(window, cx);
}
