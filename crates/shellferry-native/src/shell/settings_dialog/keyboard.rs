//! The terminal's keymap and the list of its shortcuts.

use gpui_kit::*;

use super::section;
use crate::common::settings::{self, KeymapChoice};
use crate::shell::widgets;
use crate::terminal::{display_chord, Preset, SHORTCUTS};

pub(super) fn tab(cx: &App) -> Div {
    let now = settings::get(cx);
    let preset = Preset::current(now.keymap);
    let line = widgets::ui(cx).line;
    let choice = if preset == Preset::Mac {
        widgets::setting_row(
            "Use Option as Alt",
            "Off: Option+key types the character it produces",
            widgets::switch(
                "option-as-alt",
                "Use Option as Alt",
                now.option_as_alt,
                |value, _, cx| settings::update(cx, |s| s.option_as_alt = value),
            ),
            cx,
        )
    } else {
        widgets::field(
            "Keymap",
            widgets::choices(
                &[
                    ("Auto", KeymapChoice::Auto),
                    ("Windows", KeymapChoice::Windows),
                    ("Linux", KeymapChoice::Linux),
                ],
                now.keymap,
                |keymap, _, cx| settings::update(cx, |s| s.keymap = keymap),
            ),
        )
    };
    let rows = SHORTCUTS.iter().filter_map(|shortcut| {
        let keys: Vec<String> = shortcut
            .chords(preset)
            // The second spelling of a zoom key is the same key.
            .filter(|chord| !matches!(*chord, "ctrl-+" | "ctrl-_" | "cmd-+" | "cmd-_"))
            .map(|chord| display_chord(chord, preset))
            .collect();
        (!keys.is_empty()).then(|| {
            div()
                .flex()
                .justify_between()
                .gap_4()
                .py_1()
                .border_b_1()
                .border_color(rgb(line))
                .child(shortcut.label)
                .child(div().font_family(widgets::MONO).child(keys.join(", ")))
        })
    });
    div().flex().flex_col().gap_4().child(choice).child(section(
        "Terminal shortcuts",
        "Full-screen apps such as editors receive the selection and editing keys themselves.",
        div().flex().flex_col().children(rows),
        cx,
    ))
}
