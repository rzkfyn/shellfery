//! `SettingsModal.tsx`: a tab list on the left, the chosen tab on the right.

mod about;
mod appearance;
mod keyboard;
mod security;
mod sftp;
mod terminal;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::widgets::{self, icon};
use super::{first_launch, update};
use crate::common::settings::{self, Settings};
use crate::common::{connections, theme};

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Appearance,
    Terminal,
    Keyboard,
    Sftp,
    Security,
    About,
}

const TABS: [(Tab, &str, IconName); 6] = [
    (Tab::Appearance, "Appearance", IconName::Palette),
    (Tab::Terminal, "Terminal", IconName::Terminal),
    (Tab::Keyboard, "Keyboard", IconName::Keyboard),
    (Tab::Sftp, "SFTP Explorer", IconName::FolderTree),
    (Tab::Security, "Security", IconName::Shield),
    (Tab::About, "About", IconName::Info),
];

/// A text setting with its preset list and the "custom" switch of the React tab.
struct Font {
    input: Entity<InputState>,
    custom: bool,
}

pub struct SettingsDialog {
    tab: Tab,
    terminal_font: Font,
    app_font: Font,
    editor_command: Entity<InputState>,
    font_size: Entity<SliderState>,
}

/// An input that writes each change into the settings.
fn bound(
    value: String,
    placeholder: &'static str,
    store: fn(&mut Settings, String),
    window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) -> Entity<InputState> {
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    });
    cx.subscribe(&input, move |_, input, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let value = input.read(cx).value().to_string();
            settings::update(cx, |s| store(s, value));
            theme::apply(cx);
        }
    })
    .detach();
    input
}

impl SettingsDialog {
    fn new(tab: Tab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The vault and update states are shown here and change underneath.
        cx.observe(&connections::entity(cx), |_, _, cx| cx.notify())
            .detach();
        cx.observe(&update::entity(cx), |_, _, cx| cx.notify())
            .detach();
        let now = settings::get(cx).clone();
        let terminal_font = Font {
            custom: appearance::terminal_font_index(&now.font_family).is_none(),
            input: bound(
                now.font_family,
                "e.g. 'JetBrains Mono', 'Fira Code', monospace",
                |s, v| s.font_family = v,
                window,
                cx,
            ),
        };
        let app_font = Font {
            custom: appearance::app_font_index(&now.app_font_family).is_none(),
            input: bound(
                now.app_font_family,
                "e.g. 'Geist', 'Inter', sans-serif",
                |s, v| s.app_font_family = v,
                window,
                cx,
            ),
        };
        let editor_command = bound(
            now.custom_editor_command,
            "e.g. code, notepad++, subl, /usr/bin/cursor",
            |s, v| s.custom_editor_command = v,
            window,
            cx,
        );
        let font_size = cx.new(|_| {
            SliderState::new()
                .min(10.)
                .max(24.)
                .step(1.)
                .default_value(now.font_size)
        });
        cx.subscribe(&font_size, |_, _, event: &SliderEvent, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            let value = value.start();
            settings::update(cx, |s| s.font_size = value);
            cx.notify();
        })
        .detach();
        Self {
            tab,
            font_size,

            terminal_font,
            app_font,
            editor_command,
        }
    }

    /// Everything the React app keeps in its settings object. The theme, the split and the
    /// one-time flags are not part of it.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        settings::update(cx, |s| {
            *s = Settings {
                terminal_theme: std::mem::take(&mut s.terminal_theme),
                terminal_split_percent: s.terminal_split_percent,
                theme_picked: s.theme_picked,
                import_offered: s.import_offered,
                vault_banner_dismissed: s.vault_banner_dismissed,
                recovery_banner_dismissed: s.recovery_banner_dismissed,
                ..Settings::default()
            }
        });
        theme::apply(cx);
        let tab = self.tab;
        *self = Self::new(tab, window, cx);
        cx.notify();
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = widgets::ui(cx);
        let nav = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_0p5()
            .w(px(176.))
            .p_2()
            .bg(rgb(ui.app))
            // The dialog does not clip its corners: follow it, inside its 1 px border.
            .rounded_bl(cx.theme().radius_lg - px(1.))
            .border_r_1()
            .border_color(rgb(ui.line))
            .children(TABS.map(|(tab, label, glyph)| {
                let active = self.tab == tab;
                Button::new(label)
                    .ghost()
                    .xsmall()
                    .w_full()
                    .h(px(30.))
                    .px_2p5()
                    .border_1()
                    .border_color(transparent_black())
                    .when(active, |b| b.bg(rgb(ui.surface)).border_color(rgb(ui.line)))
                    .toggled(active)
                    .accessibility_label(label)
                    // A child: the button centres its own label row.
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .font_weight(FontWeight::MEDIUM)
                            .child(icon(glyph).text_color(rgb(if active {
                                ui.accent
                            } else {
                                ui.text_muted
                            })))
                            .child(label),
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.tab = tab;
                        cx.notify();
                    }))
            }))
            .child(
                div()
                    .mt_4()
                    .pt_4()
                    .border_t_1()
                    .border_color(rgb(ui.line))
                    .child(
                        Button::new("reset-settings")
                            .ghost()
                            .xsmall()
                            .icon(icon(IconName::RotateCcw))
                            .label("Reset to Defaults")
                            .tooltip("Reset all settings to default values")
                            .on_click(cx.listener(|view, _, window, cx| view.reset(window, cx))),
                    ),
            );

        let content = match self.tab {
            Tab::Appearance => self.appearance(cx),
            Tab::Terminal => terminal::tab(cx),
            Tab::Keyboard => keyboard::tab(cx),
            Tab::Sftp => self.sftp(cx),
            Tab::Security => security::tab(window, cx),
            Tab::About => about::tab(cx),
        };

        div()
            .flex()
            .flex_col()
            .h(widgets::dialog_height(window, 560.))
            .child(widgets::dialog_header(
                Some(IconName::Type),
                "Settings",
                Some("Configure appearance, terminal fonts, and workspace preferences".into()),
                widgets::close_top(),
                cx,
            ))
            .child(
                div().flex().flex_1().min_h_0().child(nav).child(
                    div()
                        .id("settings-content")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_y_scroll()
                        .p_5()
                        .child(content),
                ),
            )
    }
}

pub fn open(tab: Tab, window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| SettingsDialog::new(tab, window, cx));
    widgets::open(&view, 672., true, |_, _, _| {}, window, cx);
}

/// A label, its explanation and the control below them, under a divider.
fn section(
    title: impl Into<SharedString>,
    description: &'static str,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .pt_3()
        .border_t_1()
        .border_color(rgb(widgets::ui(cx).line))
        .child(
            div()
                .child(div().font_weight(FontWeight::MEDIUM).child(title.into()))
                .child(widgets::muted(cx).child(description)),
        )
        .child(control)
}

fn rerun_import(window: &mut Window, cx: &mut App) {
    first_launch::offer_import(window, cx);
}
