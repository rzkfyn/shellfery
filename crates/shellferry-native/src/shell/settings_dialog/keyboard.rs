//! The terminal's keymap and the way to the list of shortcuts.

use gpui_kit::assets::IconName;
use gpui_kit::*;

use crate::common::settings;
use crate::shell::shortcuts;
use crate::shell::widgets::{self, icon};
use crate::terminal::Preset;

pub(super) fn tab(cx: &App) -> Div {
    let now = settings::get(cx);
    let choice = if Preset::current(now.keymap) == Preset::Mac {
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
        shortcuts::keymap_choices(now.keymap)
    };
    let view = widgets::button("view-shortcuts")
        .icon(icon(IconName::Keyboard))
        .label("View shortcuts")
        .on_click(|_, window, cx| shortcuts::open(true, window, cx));
    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(choice)
        .child(div().flex().child(view))
}
