//! The few shared pieces of `src/components/Common/ui.tsx` that gpui-kit does not provide.

use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::common::theme::{self, UiColors};

/// A monospace family each system ships.
pub const MONO: &str = if cfg!(windows) {
    "Consolas"
} else if cfg!(target_os = "macos") {
    "Menlo"
} else {
    "DejaVu Sans Mono"
};

pub fn ui(cx: &App) -> UiColors {
    theme::current(cx).ui
}

pub fn icon(name: IconName) -> Icon {
    Icon::new(name).size_3p5()
}

pub fn app_icon(size: f32) -> Img {
    static ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let bytes = include_bytes!("../../../../src-tauri/icons/128x128.png");
        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
    });
    img(ICON.clone()).size(px(size)).flex_shrink_0()
}

/// Opens `view` as a dialog. `enter` is what Enter does when no focused control takes it. A dialog
/// that is not `dismissible` ignores Escape and the backdrop.
pub fn open<V: Render>(
    view: &Entity<V>,
    width: f32,
    dismissible: bool,
    enter: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let view = view.clone();
    let enter = Rc::new(enter);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (target, enter) = (view.clone(), enter.clone());
        dialog
            .p_0()
            .w(px(width))
            .margin_top(px(40.))
            .bg(rgb(ui(cx).surface_subtle))
            .close_button(false)
            .keyboard(dismissible)
            .overlay_closable(dismissible)
            .on_ok(move |_, window, cx| {
                target.update(cx, |view, cx| enter(view, window, cx));
                false
            })
            .child(view.clone())
    })
}

/// The tallest a dialog's content may be in this window.
pub fn dialog_height(window: &Window, preferred: f32) -> Pixels {
    px(preferred).min(window.viewport_size().height - px(80.))
}

/// A dialog's title row. `on_close` adds the X button.
pub fn dialog_header(
    lead: Option<IconName>,
    title: impl Into<SharedString>,
    subtitle: Option<SharedString>,
    on_close: Option<Box<dyn Fn(&mut Window, &mut App)>>,
    cx: &App,
) -> Div {
    let ui = ui(cx);
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap_2()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(rgb(ui.line))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .when_some(lead, |row, name| {
                    row.child(icon(name).size_4().text_color(rgb(ui.accent)))
                })
                .child(
                    div()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title.into()),
                        )
                        .when_some(subtitle, |column, text| {
                            column.child(muted(cx).truncate().child(text))
                        }),
                ),
        )
        .when_some(on_close, |row, close| {
            row.child(
                Button::new("dialog-close")
                    .ghost()
                    .xsmall()
                    .icon(icon(IconName::X))
                    .accessibility_label("Close")
                    .tooltip("Close (Esc)")
                    .on_click(move |_, window, cx| close(window, cx)),
            )
        })
}

pub fn close_top() -> Option<Box<dyn Fn(&mut Window, &mut App)>> {
    Some(Box::new(|window, cx| window.close_dialog(cx)))
}

/// Right-aligned buttons under a dialog's content.
pub fn dialog_footer(cx: &App) -> Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_end()
        .gap_2()
        .px_4()
        .py_3()
        .border_t_1()
        .border_color(rgb(ui(cx).line))
}

pub fn muted(cx: &App) -> Div {
    div().text_size(px(11.)).text_color(rgb(ui(cx).text_muted))
}

/// A label above its control.
pub fn field(label: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().font_weight(FontWeight::MEDIUM).child(label.into()))
        .child(control)
}

pub fn error_box(message: impl Into<SharedString>, cx: &App) -> Div {
    let danger = rgb(ui(cx).danger);
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(danger)
        .text_color(danger)
        .child(icon(IconName::CircleAlert))
        .child(div().flex_1().min_w_0().child(message.into()))
}

/// The bordered list of rows used in Settings.
pub fn card(cx: &App) -> Div {
    let ui = ui(cx);
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .bg(rgb(ui.app))
        .border_1()
        .border_color(rgb(ui.line))
}

/// Title and description on the left, `control` on the right.
pub fn setting_row(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .min_w_0()
                .child(div().font_weight(FontWeight::MEDIUM).child(title.into()))
                .child(muted(cx).child(description.into())),
        )
        .child(div().flex_shrink_0().child(control))
}

pub fn switch(
    id: &'static str,
    label: &'static str,
    checked: bool,
    change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Switch {
    Switch::new(id)
        .checked(checked)
        .accessibility_label(label)
        .on_click(move |checked, window, cx| change(*checked, window, cx))
}

/// A row of mutually exclusive buttons.
pub fn choices<T: Copy + PartialEq + 'static>(
    options: &[(&'static str, T)],
    selected: T,
    pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let pick = Rc::new(pick);
    div()
        .flex()
        .gap_2()
        .children(options.iter().map(|(label, value)| {
            let (value, pick) = (*value, pick.clone());
            Button::new(*label)
                .small()
                .flex_1()
                .map(|b| {
                    if value == selected {
                        b.primary()
                    } else {
                        b.outline()
                    }
                })
                .label(*label)
                .toggled(value == selected)
                .on_click(move |_, window, cx| pick(value, window, cx))
        }))
}

/// A `<select>`: a button that opens a checked menu.
pub fn dropdown(
    id: &'static str,
    label: &'static str,
    options: Vec<SharedString>,
    selected: Option<usize>,
    pick: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let pick = Rc::new(pick);
    let shown = selected
        .and_then(|ix| options.get(ix).cloned())
        .unwrap_or_else(|| "Custom".into());
    Button::new(id)
        .outline()
        .small()
        .label(shown)
        .dropdown_caret(true)
        .accessibility_label(label)
        .tooltip(label)
        .dropdown_menu(move |mut menu, _, _| {
            for (ix, option) in options.iter().enumerate() {
                let pick = pick.clone();
                menu = menu.item(
                    PopupMenuItem::new(option.clone())
                        .checked(selected == Some(ix))
                        .on_click(move |_, window, cx| pick(ix, window, cx)),
                );
            }
            menu
        })
}
