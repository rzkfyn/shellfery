//! The theme presets: UI colours from `src/index.css`, terminal colours from
//! `src/stores/themeStore.ts`.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gpui_kit::*;

use super::settings;

#[derive(Clone, Copy)]
pub struct UiColors {
    pub app: u32,
    pub surface: u32,
    pub surface_subtle: u32,
    pub hover: u32,
    pub line: u32,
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
    pub ui: UiColors,
    pub terminal: TerminalColors,
}

/// Fixed colours the React components use in every theme (Tailwind names).
pub const TEXT: u32 = 0xe2e8f0; // slate-200
pub const TEXT_DIM: u32 = 0xcbd5e1; // slate-300
pub const TEXT_MUTED: u32 = 0x94a3b8; // slate-400
pub const ACCENT: u32 = 0x818cf8; // indigo-400
pub const PRIMARY: u32 = 0x4f46e5; // indigo-600
pub const SUCCESS: u32 = 0x34d399; // emerald-400
pub const WARNING: u32 = 0xfbbf24; // amber-400
pub const DANGER: u32 = 0xfb7185; // rose-400

pub const PRESETS: [Preset; 5] = [
    Preset {
        id: "midnight",
        name: "Midnight (Default)",
        ui: UiColors {
            app: 0x11111a,
            surface: 0x1e1e2d,
            surface_subtle: 0x181824,
            hover: 0x252538,
            line: 0x2a2b38,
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
        ui: UiColors {
            app: 0x21222c,
            surface: 0x282a36,
            surface_subtle: 0x1e1f29,
            hover: 0x343746,
            line: 0x44475a,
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
        ui: UiColors {
            app: 0x1e2227,
            surface: 0x282c34,
            surface_subtle: 0x21252b,
            hover: 0x2c313a,
            line: 0x3e4451,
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
        ui: UiColors {
            app: 0x242933,
            surface: 0x2e3440,
            surface_subtle: 0x2b303c,
            hover: 0x3b4252,
            line: 0x434c5e,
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
        ui: UiColors {
            app: 0x00212b,
            surface: 0x073642,
            surface_subtle: 0x002b36,
            hover: 0x0e4352,
            line: 0x0e4a5a,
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

/// Makes a clickable div reachable by Tab (Enter or Space then clicks it), with a ring when
/// focused from the keyboard. gpui-kit's `Button` already does this.
pub fn focusable<E: InteractiveElement + Styled>(element: E) -> E {
    element
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .focus_visible(|style| style.border_color(rgb(ACCENT)))
}

/// Pushes the active preset into gpui-component, so its widgets match.
pub fn apply(cx: &mut App) {
    if !cx.theme().mode.is_dark() {
        Theme::change(ThemeMode::Dark, None, cx);
    }
    let ui = current(cx).ui;
    let color = |hex: u32| -> Hsla { rgb(hex).into() };
    Theme::update(cx, |theme| {
        let c = &mut theme.colors;
        c.background = color(ui.app);
        c.foreground = color(TEXT);
        c.border = color(ui.line);
        c.input = color(ui.line);
        c.popover = color(ui.surface_subtle);
        c.popover_foreground = color(TEXT);
        c.muted = color(ui.surface);
        c.muted_foreground = color(TEXT_MUTED);
        c.accent = color(ui.hover);
        c.accent_foreground = color(TEXT);
        c.secondary = color(ui.surface);
        c.secondary_hover = color(ui.hover);
        c.secondary_foreground = color(TEXT);
        c.primary = color(PRIMARY);
        c.primary_foreground = color(0xffffff);
        c.ring = color(ACCENT);
    });
}

#[cfg(test)]
mod tests {
    use super::{preset, PRESETS};

    #[test]
    fn unknown_theme_falls_back_to_the_default() {
        assert_eq!(preset("nord").id, "nord");
        assert_eq!(preset("gone").id, PRESETS[0].id);
    }
}
