//! The "Keyboard Shortcuts" dialog.

use gpui_kit::component::dialog::{DialogEntrance, DialogId};
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use super::widgets;
use crate::common::settings::{self, KeymapChoice};
use crate::files::FILE_SHORTCUTS;
use crate::terminal::{display_chord, Command, Preset, SHORTCUTS};

/// The dialog, while it is open.
#[derive(Default)]
struct Open(Option<DialogId>);

impl Global for Open {}

/// The keymap choice of Windows and Linux, here and in Settings.
pub fn keymap_choices(now: KeymapChoice) -> Div {
    widgets::field(
        "Keymap",
        widgets::choices(
            &[
                ("Auto", KeymapChoice::Auto),
                ("Windows", KeymapChoice::Windows),
                ("Linux", KeymapChoice::Linux),
            ],
            now,
            |keymap, _, cx| settings::update(cx, |s| s.keymap = keymap),
        ),
    )
}

struct Shortcuts;

fn group(title: &'static str, rows: Vec<(&'static str, String)>, cx: &App) -> Div {
    let line = widgets::ui(cx).line;
    div()
        .flex()
        .flex_col()
        .child(div().font_weight(FontWeight::SEMIBOLD).pb_1().child(title))
        .children(rows.into_iter().map(|(label, keys)| {
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .py_1()
                .border_b_1()
                .border_color(rgb(line))
                .child(div().flex_1().min_w_0().child(label))
                .child(div().flex_shrink_0().font_family(widgets::MONO).child(keys))
        }))
}

/// Keys of the files view.
fn file_keys(chords: &'static str, preset: Preset) -> String {
    chords
        .split_whitespace()
        .map(|chord| display_chord(chord, preset))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Render for Shortcuts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choice = settings::get(cx).keymap;
        let preset = Preset::current(choice);
        let table = |general: bool| {
            SHORTCUTS
                .iter()
                .filter(|s| {
                    general
                        == matches!(
                            s.command,
                            Command::NextTab
                                | Command::PreviousTab
                                | Command::Settings
                                | Command::Shortcuts
                        )
                })
                .map(|s| (s.label, s.shown(preset)))
                .filter(|(_, keys)| !keys.is_empty())
                .collect()
        };
        let files = FILE_SHORTCUTS
            .iter()
            .map(|&(label, chords)| (label, file_keys(chords, preset)))
            .collect();
        div()
            .flex()
            .flex_col()
            .h(widgets::dialog_height(window, 560.))
            .child(widgets::dialog_header(
                Some(gpui_kit::assets::IconName::Keyboard),
                "Keyboard Shortcuts",
                None,
                Some(Box::new(|window, cx| close(window, cx))),
                cx,
            ))
            .child(
                div()
                    .id("shortcuts")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .children((preset != Preset::Mac).then(|| keymap_choices(choice)))
                    .child(group("Terminal", table(false), cx))
                    .child(
                        div()
                            .text_color(rgb(widgets::ui(cx).text_dim))
                            .child("Full-screen apps such as vim and tmux receive the select, word and line keys themselves."),
                    )
                    .child(group("Files", files, cx))
                    .child(group("General", table(true), cx)),
            )
    }
}

fn close(window: &mut Window, cx: &mut App) {
    if let Some(id) = cx.default_global::<Open>().0.take() {
        window.close_dialog_by_id(id, cx);
    }
}

/// Opens it over whatever is on screen. `animate` is for the mouse.
pub fn open(animate: bool, window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Shortcuts);
    let id = window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .p_0()
            .w(px(560.))
            .centered()
            .bg(rgb(widgets::ui(cx).surface_subtle))
            .text_size(px(12.))
            .line_height(relative(4. / 3.))
            .close_button(false)
            .entrance(if animate {
                DialogEntrance::default()
            } else {
                DialogEntrance::None
            })
            // Enter must not close it.
            .on_ok(|_, _, _| false)
            .on_close(|_, _, cx| cx.default_global::<Open>().0 = None)
            .child(view.clone())
    });
    cx.default_global::<Open>().0 = Some(id);
}

/// The shortcut: closes the dialog if it is open, and opens it unless another one is.
pub fn toggle(locked: bool, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        close(window, cx);
    } else if !locked && !window.has_active_sheet(cx) {
        open(false, window, cx);
    }
}
