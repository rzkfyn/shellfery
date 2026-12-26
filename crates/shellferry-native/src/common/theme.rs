//! The theme presets: UI colours from `src/index.css`, terminal colours from
//! `src/stores/themeStore.ts`.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::ThemeColor;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

use super::settings;

#[derive(Clone, Copy)]
pub struct UiColors {
    pub app: u32,
    pub surface: u32,
    pub surface_subtle: u32,
    pub hover: u32,
    pub line: u32,
    pub text: u32,
    pub text_dim: u32,
    pub text_muted: u32,
    /// Links, selected markers and focus rings.
    pub accent: u32,
    /// Fill of primary buttons; white text is readable on it.
    pub primary: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
}

#[derive(Clone, Copy)]
pub struct TerminalColors {
    pub background: u32,
    pub foreground: u32,
    pub cursor: u32,
    /// 0xRRGGBBAA; every other colour is 0xRRGGBB.
    pub selection: u32,
    /// black, red, green, yellow, blue, magenta, cyan, white, then the bright ones.
    pub ansi: [u32; 16],
}

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub light: bool,
    pub ui: UiColors,
    pub terminal: TerminalColors,
}

/// The dark themes' values of `UiColors` (Tailwind names). Anything that must also be readable on a
/// light theme reads `current(cx).ui` instead.
pub const TEXT: u32 = 0xe2e8f0; // slate-200
pub const TEXT_DIM: u32 = 0xcbd5e1; // slate-300
pub const TEXT_MUTED: u32 = 0x94a3b8; // slate-400
pub const ACCENT: u32 = 0x818cf8; // indigo-400
pub const PRIMARY: u32 = 0x4f46e5; // indigo-600
pub const SUCCESS: u32 = 0x34d399; // emerald-400
pub const WARNING: u32 = 0xfbbf24; // amber-400
pub const DANGER: u32 = 0xfb7185; // rose-400

pub const PRESETS: [Preset; 8] = [
    Preset {
        id: "midnight",
        name: "Midnight (Default)",
        light: false,
        ui: UiColors {
            app: 0x11111a,
            surface: 0x1e1e2d,
            surface_subtle: 0x181824,
            hover: 0x252538,
            line: 0x2a2b38,
            text: TEXT,
            text_dim: TEXT_DIM,
            text_muted: TEXT_MUTED,
            accent: ACCENT,
            primary: PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
        terminal: TerminalColors {
            background: 0x13131d,
            foreground: 0xe2e8f0,
            cursor: 0x818cf8,
            selection: 0x6366f14d,
            ansi: [
                0x11111a, 0xf43f5e, 0x10b981, 0xf59e0b, 0x6366f1, 0xa855f7, 0x06b6d4, 0xf8fafc,
                0x475569, 0xfb7185, 0x34d399, 0xfbbf24, 0x818cf8, 0xc084fc, 0x22d3ee, 0xffffff,
            ],
        },
    },
    Preset {
        id: "dracula",
        name: "Dracula",
        light: false,
        ui: UiColors {
            app: 0x21222c,
            surface: 0x282a36,
            surface_subtle: 0x1e1f29,
            hover: 0x343746,
            line: 0x44475a,
            text: TEXT,
            text_dim: TEXT_DIM,
            text_muted: TEXT_MUTED,
            accent: ACCENT,
            primary: PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
        terminal: TerminalColors {
            background: 0x282a36,
            foreground: 0xf8f8f2,
            cursor: 0xf8f8f2,
            selection: 0x44475a80,
            ansi: [
                0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2,
                0x6272a4, 0xff6e6e, 0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
            ],
        },
    },
    Preset {
        id: "one-dark",
        name: "One Dark",
        light: false,
        ui: UiColors {
            app: 0x1e2227,
            surface: 0x282c34,
            surface_subtle: 0x21252b,
            hover: 0x2c313a,
            line: 0x3e4451,
            text: TEXT,
            text_dim: TEXT_DIM,
            text_muted: TEXT_MUTED,
            accent: ACCENT,
            primary: PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
        terminal: TerminalColors {
            background: 0x1e222a,
            foreground: 0xabb2bf,
            cursor: 0x528bff,
            selection: 0x3e445199,
            ansi: [
                0x282c34, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xabb2bf,
                0x5c6370, 0xbe5046, 0x98c379, 0xd19a66, 0x61afef, 0xc678dd, 0x56b6c2, 0xffffff,
            ],
        },
    },
    Preset {
        id: "nord",
        name: "Nord",
        light: false,
        ui: UiColors {
            app: 0x242933,
            surface: 0x2e3440,
            surface_subtle: 0x2b303c,
            hover: 0x3b4252,
            line: 0x434c5e,
            text: TEXT,
            text_dim: TEXT_DIM,
            text_muted: TEXT_MUTED,
            accent: ACCENT,
            primary: PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
        terminal: TerminalColors {
            background: 0x2e3440,
            foreground: 0xd8dee9,
            cursor: 0xd8dee9,
            selection: 0x434c5e99,
            ansi: [
                0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0,
                0x4c566a, 0xd08770, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
            ],
        },
    },
    Preset {
        id: "solarized-dark",
        name: "Solarized Dark",
        light: false,
        ui: UiColors {
            app: 0x00212b,
            surface: 0x073642,
            surface_subtle: 0x002b36,
            hover: 0x0e4352,
            line: 0x0e4a5a,
            text: TEXT,
            text_dim: TEXT_DIM,
            text_muted: TEXT_MUTED,
            accent: ACCENT,
            primary: PRIMARY,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
        terminal: TerminalColors {
            background: 0x002b36,
            foreground: 0x839496,
            cursor: 0x93a1a1,
            selection: 0x073642cc,
            ansi: [
                0x073642, 0xdc322f, 0x859900, 0xb58900, 0x268bd2, 0xd33682, 0x2aa198, 0xeee8d5,
                0x586e75, 0xcb4b16, 0x586e75, 0x657b83, 0x839496, 0x6c71c4, 0x93a1a1, 0xfdf6e3,
            ],
        },
    },
    Preset {
        id: "daylight",
        name: "Daylight (Light)",
        light: true,
        ui: UiColors {
            app: 0xf3f4f8,
            surface: 0xffffff,
            surface_subtle: 0xe9ebf1,
            hover: 0xdfe3ee,
            line: 0xc9cdd9,
            text: 0x1a1d27,
            text_dim: 0x2f3442,
            text_muted: 0x4d5466,
            accent: 0x3730a3,
            primary: 0x4338ca,
            success: 0x046c4e,
            warning: 0x8a4b00,
            danger: 0xb4123a,
        },
        terminal: TerminalColors {
            background: 0xffffff,
            foreground: 0x1a1d27,
            cursor: 0x4338ca,
            selection: 0x4338ca33,
            ansi: [
                0x1a1d27, 0xb4123a, 0x0b6b35, 0x7a5200, 0x1d4ed8, 0x8b1fa9, 0x0a6570, 0x565d6d,
                0x5b6272, 0xc21d48, 0x0f7a3e, 0x8a5d00, 0x2563eb, 0xa21caf, 0x0e7490, 0x3f4554,
            ],
        },
    },
    Preset {
        id: "high-contrast",
        name: "High Contrast",
        light: false,
        ui: UiColors {
            app: 0x000000,
            surface: 0x0a0a0a,
            surface_subtle: 0x000000,
            hover: 0x262626,
            line: 0x8a8a8a,
            text: 0xffffff,
            text_dim: 0xf0f0f0,
            text_muted: 0xd0d0d0,
            accent: 0x8ab4ff,
            primary: 0x1d4ed8,
            success: 0x4ade80,
            warning: 0xfde047,
            danger: 0xff8a8a,
        },
        terminal: TerminalColors {
            background: 0x000000,
            foreground: 0xffffff,
            cursor: 0xffffff,
            selection: 0x8ab4ff66,
            ansi: [
                0x8a8a8a, 0xff6b6b, 0x3ee06f, 0xffd83d, 0x6ea8ff, 0xff7ae0, 0x3fe0e8, 0xe6e6e6,
                0xb0b0b0, 0xff9c9c, 0x7dffa2, 0xffee80, 0x9cc4ff, 0xffabeb, 0x8ff6fc, 0xffffff,
            ],
        },
    },
    Preset {
        id: "ember",
        name: "Ember (Warm Dark)",
        light: false,
        ui: UiColors {
            app: 0x1c1714,
            surface: 0x272019,
            surface_subtle: 0x211b16,
            hover: 0x362c22,
            line: 0x4a3c2e,
            text: 0xf2e6d8,
            text_dim: 0xe0d0bc,
            text_muted: 0xbfac94,
            accent: 0xf0a35e,
            primary: 0x9a4a12,
            success: 0xa9c77a,
            warning: 0xf2c14e,
            danger: 0xf08a7a,
        },
        terminal: TerminalColors {
            background: 0x1f1915,
            foreground: 0xf2e6d8,
            cursor: 0xf0a35e,
            selection: 0xf0a35e40,
            ansi: [
                0x938474, 0xf07a68, 0xa9c77a, 0xe8b04b, 0x8fb0d8, 0xd99ac0, 0x83c2b4, 0xe0d0bc,
                0xa89886, 0xff9b88, 0xc3de96, 0xf6cd72, 0xadc8ea, 0xebb6d6, 0xa2dccf, 0xfff6ea,
            ],
        },
    },
];

/// An unknown id falls back to the first preset, as in the React store.
pub fn preset(id: &str) -> &'static Preset {
    PRESETS.iter().find(|p| p.id == id).unwrap_or(&PRESETS[0])
}

/// The active preset.
pub fn current(cx: &App) -> &'static Preset {
    preset(&settings::get(cx).terminal_theme)
}

/// Switches the theme at runtime and remembers it.
pub fn set(id: &str, cx: &mut App) {
    let id = preset(id).id.to_string();
    settings::update(cx, |s| s.terminal_theme = id);
    apply(cx);
}

/// The active accent, for `focusable`, which has no context to read the preset from.
static FOCUS: AtomicU32 = AtomicU32::new(ACCENT);

/// Makes a clickable div reachable by Tab (Enter or Space then clicks it), with a ring when
/// focused from the keyboard. gpui-kit's `Button` already does this.
pub fn focusable<E: InteractiveElement + Styled>(element: E) -> E {
    element
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(|style| style.border_color(rgb(FOCUS.load(Ordering::Relaxed))))
}

/// The first concrete family of a CSS font stack; the system font for the default stack.
fn ui_font(stack: &str) -> &str {
    let first = stack.split(',').next().unwrap_or_default();
    match first.trim().trim_matches(['"', '\'']) {
        "" | "-apple-system" | "system-ui" | "sans-serif" => ".SystemUIFont",
        family => family,
    }
}

/// Pushes the active preset into gpui-component, so its widgets match. Also call it after changing
/// the interface font.
pub fn apply(cx: &mut App) {
    let preset = current(cx);
    let mode = if preset.light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, None, cx);
    let ui = preset.ui;
    FOCUS.store(ui.accent, Ordering::Relaxed);
    let font = SharedString::from(ui_font(&settings::get(cx).app_font_family).to_string());
    let color = |hex: u32| -> Hsla { rgb(hex).into() };
    Theme::update(cx, |theme| {
        theme.font_family = font;
        let c = &mut theme.colors;
        c.background = color(ui.app);
        c.foreground = color(ui.text);
        c.border = color(ui.line);
        c.input = color(ui.line);
        c.popover = color(ui.surface_subtle);
        c.popover_foreground = color(ui.text);
        c.muted = color(ui.surface);
        c.muted_foreground = color(ui.text_muted);
        c.accent = color(ui.hover);
        c.accent_foreground = color(ui.text);
        c.secondary = color(ui.surface);
        c.secondary_hover = color(ui.hover);
        c.secondary_active = color(ui.hover);
        c.secondary_foreground = color(ui.text);
        c.primary = color(ui.primary);
        c.primary_hover = color(ui.primary).opacity(0.9);
        c.primary_active = color(ui.primary).opacity(0.8);
        c.primary_foreground = color(0xffffff);
        c.ring = color(ui.accent);
        c.caret = color(ui.text);
        c.selection = color(ui.accent).opacity(0.3);
        c.link = color(ui.accent);
        c.danger = color(ui.danger);
        c.danger_hover = color(ui.danger).opacity(0.9);
        c.danger_active = color(ui.danger).opacity(0.8);
        c.danger_foreground = color(ui.app);
        // `index.css` dims behind dialogs with 70% black.
        c.overlay = black().opacity(0.7);
        widget_tokens(c, ui);
        theme.radius_lg = px(12.);
    });
}

/// The colours each widget reads for itself. `Theme::change` derives them from its stock palette,
/// so setting `primary` and friends alone does not reach them.
fn widget_tokens(c: &mut ThemeColor, ui: UiColors) {
    let color = |hex: u32| -> Hsla { rgb(hex).into() };
    let (surface, hover, line) = (color(ui.surface), color(ui.hover), color(ui.line));
    let (text, muted, accent) = (color(ui.text), color(ui.text_muted), color(ui.accent));
    let (primary, app, white) = (color(ui.primary), color(ui.app), color(0xffffff));

    c.button = surface;
    c.button_hover = hover;
    c.button_active = hover;
    c.button_foreground = text;
    c.button_secondary = surface;
    c.button_secondary_hover = hover;
    c.button_secondary_active = hover;
    c.button_secondary_foreground = text;
    c.button_primary = primary;
    c.button_primary_hover = primary.opacity(0.9);
    c.button_primary_active = primary.opacity(0.8);
    c.button_primary_foreground = white;
    // `bg-rose-600`: white text reads on it in every preset.
    let rose = color(0xe11d48);
    c.button_danger = rose;
    c.button_danger_hover = rose.opacity(0.9);
    c.button_danger_active = rose.opacity(0.8);
    c.button_danger_foreground = white;
    c.success = color(ui.success);
    c.success_hover = c.success.opacity(0.9);
    c.success_active = c.success.opacity(0.8);
    c.success_foreground = app;
    c.warning = color(ui.warning);
    c.warning_hover = c.warning.opacity(0.9);
    c.warning_active = c.warning.opacity(0.8);
    c.warning_foreground = app;
    c.info = accent;
    c.info_hover = accent.opacity(0.9);
    c.info_active = accent.opacity(0.8);
    c.info_foreground = app;
    c.button_success = c.success;
    c.button_success_hover = c.success_hover;
    c.button_success_active = c.success_active;
    c.button_success_foreground = app;
    c.button_warning = c.warning;
    c.button_warning_hover = c.warning_hover;
    c.button_warning_active = c.warning_active;
    c.button_warning_foreground = app;
    c.button_info = c.info;
    c.button_info_hover = c.info_hover;
    c.button_info_active = c.info_active;
    c.button_info_foreground = app;
    c.link_hover = accent;
    c.link_active = accent;

    c.switch = line;
    c.switch_thumb = white;
    c.slider_bar = primary;
    c.slider_thumb = accent;
    c.progress_bar = primary;
    c.scrollbar = transparent_black();
    c.scrollbar_thumb = line;
    c.scrollbar_thumb_hover = muted;
    c.skeleton = surface;
    c.drag_border = accent;
    c.drop_target = accent.opacity(0.2);

    c.list = color(ui.surface_subtle);
    c.list_even = c.list;
    c.list_head = surface;
    c.list_hover = hover;
    c.list_active = accent.opacity(0.15);
    c.list_active_border = accent;
    c.table = c.list;
    c.table_even = c.list;
    c.table_head = surface;
    c.table_head_foreground = muted;
    c.table_foot = surface;
    c.table_foot_foreground = muted;
    c.table_hover = hover;
    c.table_active = c.list_active;
    c.table_active_border = accent;
    c.table_row_border = line;

    c.tab_bar = app;
    c.tab_bar_segmented = surface;
    c.tab = transparent_black();
    c.tab_foreground = muted;
    c.tab_active = surface;
    c.tab_active_foreground = text;
}

#[cfg(test)]
mod tests {
    use super::{preset, ui_font, PRESETS};

    fn contrast(a: u32, b: u32) -> f64 {
        let luminance = |colour: u32| {
            let channel = |shift: u32| {
                let v = f64::from((colour >> shift) & 0xff) / 255.;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn added_themes_are_readable() {
        for id in ["daylight", "high-contrast", "ember"] {
            let theme = preset(id);
            assert_eq!(theme.id, id);
            let ui = theme.ui;
            for background in [ui.app, ui.surface, ui.surface_subtle, ui.hover] {
                for text in [
                    ui.text,
                    ui.text_dim,
                    ui.text_muted,
                    ui.accent,
                    ui.success,
                    ui.warning,
                    ui.danger,
                ] {
                    assert!(
                        contrast(text, background) >= 4.5,
                        "{id}: {text:06x} on {background:06x}"
                    );
                }
            }
            assert!(contrast(0xffffff, ui.primary) >= 4.5, "{id}: primary");
            for colour in theme.terminal.ansi {
                assert!(
                    contrast(colour, theme.terminal.background) >= 4.5,
                    "{id}: ansi {colour:06x}"
                );
            }
        }
    }

    #[test]
    fn interface_font_takes_the_first_family() {
        assert_eq!(ui_font("\"Inter\", sans-serif"), "Inter");
        assert_eq!(ui_font("-apple-system, Roboto"), ".SystemUIFont");
    }

    #[test]
    fn unknown_theme_falls_back_to_the_default() {
        assert_eq!(preset("nord").id, "nord");
        assert_eq!(preset("gone").id, PRESETS[0].id);
    }
}
