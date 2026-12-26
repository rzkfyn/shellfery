//! Shows a view as a dialog that can refuse to be dismissed (while codes must be saved). Enter
//! never closes a dialog by itself; the view decides what it does.

use std::cell::Cell;

use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;

use crate::common::theme;

pub trait Modal: Render + Sized {
    /// Escape, the backdrop and the close button work only while this is true.
    fn dismissible(&self) -> bool;
    /// Puts focus on the first field, if there is one. Called once, when the dialog appears.
    fn focus_first(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
    /// Enter outside a focused button: what the primary button does, or nothing.
    fn enter(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}
}

pub fn show<V: Modal>(view: Entity<V>, width: f32, window: &mut Window, cx: &mut App) -> DialogId {
    let first = Cell::new(true);
    // Where focus rests in a dialog with no field, so that it never starts on the close button.
    let rest = cx.focus_handle();
    window.open_dialog(cx, move |dialog, window, cx| {
        if first.replace(false) {
            let (view, rest) = (view.clone(), rest.clone());
            // After the dialog has taken focus for itself.
            window.defer(cx, move |window, cx| {
                rest.focus(window, cx);
                view.update(cx, |view, cx| view.focus_first(window, cx))
            });
        }
        let free = view.read(cx).dismissible();
        let (entered, cancelled) = (view.clone(), view.clone());
        dialog
            .w(px(width))
            .centered()
            .text_size(px(12.))
            .line_height(relative(4. / 3.))
            .text_color(rgb(theme::current(cx).ui.text))
            .close_button(false)
            .keyboard(free)
            .overlay_closable(free)
            .on_ok(move |_, window, cx| {
                entered.update(cx, |view, cx| view.enter(window, cx));
                false
            })
            .on_cancel(move |_, _, cx| cancelled.read(cx).dismissible())
            .child(div().track_focus(&rest).child(view.clone()))
    })
}
