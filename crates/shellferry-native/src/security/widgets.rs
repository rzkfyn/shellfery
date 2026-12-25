//! Small pieces shared by the security dialogs and views.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, WindowExt as _};
use gpui_kit::*;

use crate::common::theme;

pub const BIOMETRIC_NAME: &str = if cfg!(target_os = "macos") {
    "Touch ID"
} else if cfg!(target_os = "windows") {
    "Windows Hello"
} else {
    "Biometrics"
};

/// emerald-600, amber-600, rose-600 with their hover shades.
pub const EMERALD: (u32, u32) = (0x059669, 0x10b981);
pub const AMBER: (u32, u32) = (0xd97706, 0xf59e0b);
pub const ROSE: (u32, u32) = (0xe11d48, 0xf43f5e);

pub fn solid_button(id: &'static str, shade: (u32, u32), cx: &App) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(rgb(shade.0).into())
                .foreground(rgb(0xffffff).into())
                .hover(rgb(shade.1).into())
                .active(rgb(shade.0).into()),
        )
        .small()
}

pub fn icon(name: IconName, color: u32) -> Icon {
    Icon::new(name).size_4().text_color(rgb(color))
}

pub fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(theme::TEXT_MUTED))
        .child(text.into())
}

fn message(name: IconName, text: String, color: u32, background: u32, border: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(rgba(background))
        .border_1()
        .border_color(rgba(border))
        .text_color(rgb(color))
        .child(icon(name, color))
        .child(div().flex_1().min_w_0().child(text))
}

pub fn error_box(text: impl Into<String>) -> Div {
    message(
        IconName::CircleAlert,
        text.into(),
        0xfda4af,
        0x4c051966,
        0x9f123966,
    )
}

pub fn warning_box(text: impl Into<String>) -> Div {
    message(
        IconName::CircleAlert,
        text.into(),
        0xfde68a,
        0x451a0366,
        0x92400e66,
    )
}

pub fn success_box(text: impl Into<String>) -> Div {
    message(
        IconName::Check,
        text.into(),
        0x6ee7b7,
        0x022c2266,
        0x065f4666,
    )
}

/// A coloured dot with a label, the React status mark.
pub fn status(color: u32, text: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .text_size(px(11.))
        .text_color(rgb(color))
        .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
        .child(text.into())
}

/// Dialog title, subtitle and close button. `closable` is false while codes must be saved.
pub fn header(title: &'static str, subtitle: impl IntoElement, closable: bool, cx: &App) -> Div {
    let line = theme::current(cx).ui.line;
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .pb_3()
        .border_b_1()
        .border_color(rgb(line))
        .child(
            div()
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(subtitle),
        )
        .children(closable.then(|| {
            Button::new("close-dialog")
                .ghost()
                .small()
                .icon(IconName::X)
                .tooltip("Close")
                .on_click(|_, window, cx| window.close_dialog(cx))
        }))
}

pub fn codes_grid(codes: &[String], cx: &App) -> Div {
    let ui = theme::current(cx).ui;
    div()
        .grid()
        .grid_cols(2)
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(rgb(ui.app))
        .border_1()
        .border_color(rgb(ui.line))
        .font_family("Consolas")
        .children(codes.iter().map(|code| {
            div()
                .flex()
                .justify_center()
                .py_1()
                .rounded_sm()
                .bg(rgb(ui.surface_subtle))
                .border_1()
                .border_color(rgb(ui.line))
                .child(code.clone())
        }))
}

pub fn copy(text: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
}
