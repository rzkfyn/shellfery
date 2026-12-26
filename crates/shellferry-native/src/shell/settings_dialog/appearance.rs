//! `AppearanceTab.tsx`: theme, fonts, size and line height.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{section, Font, SettingsDialog};
use crate::common::{settings, theme};
use crate::shell::theme_picker;
use crate::shell::widgets::{self, icon};

/// `(name, value)` with the values of `settingsStore.ts`.
const TERMINAL_FONTS: [(&str, &str); 9] = [
    ("JetBrains Mono", "'JetBrains Mono', monospace"),
    ("Fira Code", "'Fira Code', monospace"),
    ("Cascadia Code", "'Cascadia Code', monospace"),
    ("SF Mono", "'SF Mono', monospace"),
    ("Menlo", "Menlo, monospace"),
    ("Monaco", "Monaco, monospace"),
    ("Consolas", "Consolas, monospace"),
    ("Source Code Pro", "'Source Code Pro', monospace"),
    ("System Monospace", "monospace"),
];

const APP_FONTS: [(&str, &str); 6] = [
    (
        "System Default",
        r#"-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif"#,
    ),
    (
        "Geist Sans",
        r#""Geist", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif"#,
    ),
    (
        "Inter",
        r#""Inter", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif"#,
    ),
    (
        "Segoe UI",
        r#""Segoe UI", -apple-system, BlinkMacSystemFont, Roboto, sans-serif"#,
    ),
    (
        "Roboto",
        r#""Roboto", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif"#,
    ),
    (
        "Ubuntu",
        r#""Ubuntu", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif"#,
    ),
];

const LINE_HEIGHTS: [(&str, f32); 4] = [
    ("1.0 (Dense)", 1.0),
    ("1.15 (Compact)", 1.15),
    ("1.25 (Default)", 1.25),
    ("1.4 (Spacious)", 1.4),
];

pub(super) fn terminal_font_index(value: &str) -> Option<usize> {
    TERMINAL_FONTS.iter().position(|(_, v)| *v == value)
}

pub(super) fn app_font_index(value: &str) -> Option<usize> {
    APP_FONTS.iter().position(|(_, v)| *v == value)
}

fn family(stack: &str) -> SharedString {
    let first = stack.split(',').next().unwrap_or_default();
    first.trim().trim_matches(['\'', '"']).to_string().into()
}

impl SettingsDialog {
    fn font(
        &self,
        terminal: bool,
        title: &'static str,
        description: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let font: &Font = if terminal {
            &self.terminal_font
        } else {
            &self.app_font
        };
        let presets: &[(&str, &str)] = if terminal {
            &TERMINAL_FONTS
        } else {
            &APP_FONTS
        };
        let now = settings::get(cx);
        let value = if terminal {
            &now.font_family
        } else {
            &now.app_font_family
        };
        let selected = presets.iter().position(|(_, v)| v == value);
        let input: Entity<InputState> = font.input.clone();
        let custom = font.custom;

        let toggle = Button::new(if terminal {
            "custom-terminal-font"
        } else {
            "custom-app-font"
        })
        .link()
        .xsmall()
        .label(if custom {
            "Choose from Presets"
        } else {
            "Enter Custom Font"
        })
        .on_click(cx.listener(move |view, _, _, cx| {
            let font = if terminal {
                &mut view.terminal_font
            } else {
                &mut view.app_font
            };
            font.custom = !font.custom;
            cx.notify();
        }));
        let control = if custom {
            widgets::input(&input, cx)
                .font_family(widgets::MONO)
                .into_any_element()
        } else {
            let names = presets.iter().map(|(name, _)| (*name).into()).collect();
            widgets::dropdown(
                if terminal {
                    "terminal-font"
                } else {
                    "app-font"
                },
                title,
                names,
                selected,
                move |ix, window, cx| {
                    let value = if terminal {
                        TERMINAL_FONTS[ix].1
                    } else {
                        APP_FONTS[ix].1
                    };
                    // Keeps the custom field in step; its change also stores the value.
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                    settings::update(cx, |s| {
                        if terminal {
                            s.font_family = value.into();
                        } else {
                            s.app_font_family = value.into();
                        }
                    });
                    theme::apply(cx);
                },
            )
            .into_any_element()
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_3()
            .border_t_1()
            .border_color(rgb(widgets::ui(cx).line))
            .child(
                div()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().font_weight(FontWeight::MEDIUM).child(title))
                            .child(toggle),
                    )
                    .child(widgets::muted(cx).child(description)),
            )
            .child(control)
    }

    pub(super) fn appearance(&mut self, cx: &mut Context<Self>) -> Div {
        let ui = widgets::ui(cx);
        let now = settings::get(cx).clone();
        let current = theme::current(cx).id;

        let themes = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Application & Terminal Theme"),
                    )
                    .child(widgets::muted(cx).child(
                        "Applies full color palette across the application chrome and terminal \
                         session.",
                    )),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(3)
                    .gap_2()
                    .children(theme::PRESETS.iter().map(|preset| {
                        let active = preset.id == current;
                        let swatch = |colour: u32| {
                            div()
                                .size_3()
                                .rounded_full()
                                .border_1()
                                .border_color(rgb(ui.line))
                                .bg(rgb(colour))
                        };
                        Button::new(preset.id)
                            .outline()
                            .xsmall()
                            .h(px(54.))
                            .px_2p5()
                            .rounded(px(8.))
                            .when(active, |b| {
                                b.bg(rgb(ui.surface)).border_color(rgb(ui.accent))
                            })
                            .toggled(active)
                            .accessibility_label(preset.name)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(preset.name),
                                            )
                                            .child(
                                                widgets::muted(cx)
                                                    .text_size(px(11.))
                                                    .font_family(widgets::MONO)
                                                    .child(format!(
                                                        "#{:06x}",
                                                        preset.terminal.background
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_shrink_0()
                                            .gap_1()
                                            .child(swatch(preset.terminal.background))
                                            .child(swatch(preset.terminal.ansi[4])),
                                    ),
                            )
                            .on_click(move |_, _, cx| theme::set(preset.id, cx))
                    })),
            )
            .child(
                div().child(
                    Button::new("open-picker")
                        .link()
                        .xsmall()
                        .label("Open theme picker")
                        .on_click(|_, window, cx| theme_picker::open(|_, _| {}, window, cx)),
                ),
            );

        let step = |id: &'static str,
                    glyph,
                    label: &'static str,
                    delta: f32,
                    disabled: bool,
                    cx: &mut Context<Self>| {
            Button::new(id)
                .outline()
                .xsmall()
                .size(px(28.))
                .icon(icon(glyph))
                .accessibility_label(label)
                .tooltip(label)
                .disabled(disabled)
                .on_click(cx.listener(move |view, _, window, cx| {
                    let size = (settings::get(cx).font_size + delta).clamp(10., 24.);
                    settings::update(cx, |s| s.font_size = size);
                    view.font_size
                        .update(cx, |slider, cx| slider.set_value(size, window, cx));
                    cx.notify();
                }))
        };
        let size = div()
            .flex_1()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .font_weight(FontWeight::MEDIUM)
                    .child(format!("Font Size ({}px)", now.font_size))
                    .child(
                        widgets::muted(cx)
                            .text_size(px(11.))
                            .font_family(widgets::MONO)
                            .child("Cmd/Ctrl + / -"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .mt_1()
                    .child(step(
                        "font-smaller",
                        IconName::Minus,
                        "Decrease font size",
                        -1.,
                        now.font_size <= 10.,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .child(Slider::new(&self.font_size).accessibility_label("Font size")),
                    )
                    .child(step(
                        "font-larger",
                        IconName::Plus,
                        "Increase font size",
                        1.,
                        now.font_size >= 24.,
                        cx,
                    )),
            );
        let line_height = widgets::field(
            "Line Height",
            widgets::dropdown(
                "line-height",
                "Line Height",
                LINE_HEIGHTS
                    .iter()
                    .map(|(name, _)| (*name).into())
                    .collect(),
                LINE_HEIGHTS.iter().position(|(_, v)| *v == now.line_height),
                |ix, _, cx| settings::update(cx, |s| s.line_height = LINE_HEIGHTS[ix].1),
            ),
        )
        .flex_1();

        let terminal = theme::current(cx).terminal;
        let preview = div()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(rgb(ui.line))
            .bg(rgb(terminal.background))
            .font_family(family(&now.font_family))
            .text_size(px(now.font_size))
            .line_height(relative(now.line_height))
            .child(
                div()
                    .text_color(rgb(terminal.ansi[10]))
                    .child("user@shellferry:~$ git status"),
            )
            .child(
                div()
                    .text_color(rgb(terminal.foreground))
                    .child("On branch main (up to date with origin/main)"),
            )
            .child(
                div()
                    .text_color(rgb(terminal.ansi[8]))
                    .when(current == "solarized-dark", |d| {
                        d.text_color(rgb(terminal.foreground))
                    })
                    .child("SSH2 / AES-256 / Dual SFTP ready."),
            );

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(themes)
            .child(self.font(
                true,
                "Terminal Font Family",
                "Select a monospace typeface installed on your system.",
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .pt_3()
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .child(size)
                    .child(line_height),
            )
            .child(section("Live Terminal Font Preview", "", preview, cx))
            .child(self.font(
                false,
                "Application Interface Font",
                "Controls typography across the navigation, sidebar, dashboard, explorer, and \
                 modal interfaces.",
                cx,
            ))
    }
}
