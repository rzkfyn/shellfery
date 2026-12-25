//! Shows a view as a dialog that can refuse to be dismissed (while codes must be saved).

use std::cell::Cell;

use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

pub trait Modal: Render + Sized {
    /// Escape, the backdrop and the close button work only while this is true.
    fn dismissible(&self) -> bool;
    /// Puts focus on the first field. Called once, when the dialog appears.
    fn focus_first(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
}

pub fn show<V: Modal>(view: Entity<V>, width: f32, window: &mut Window, cx: &mut App) -> DialogId {
    let first = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            let view = view.clone();
            // After the dialog has taken focus for itself.
            window.defer(cx, move |window, cx| {
                view.update(cx, |view, cx| view.focus_first(window, cx))
            });
        }
        let free = view.read(cx).dismissible();
        dialog
            .w(px(width))
            .close_button(false)
            .keyboard(free)
            .overlay_closable(free)
            .child(view.clone())
    })
}
