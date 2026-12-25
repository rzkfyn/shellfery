//! Cell colours to 0xRRGGBB, using the active theme.

use alacritty_terminal::term::color::Colors;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};

use crate::common::theme::TerminalColors;

/// Index of a colour in the xterm 256-colour palette or a named default.
pub fn indexed(index: usize, theme: &TerminalColors) -> u32 {
    match index {
        0..=15 => theme.ansi[index],
        16..=231 => {
            let n = index as u32 - 16;
            let c = |x: u32| if x == 0 { 0 } else { 55 + 40 * x };
            c(n / 36) << 16 | c(n / 6 % 6) << 8 | c(n % 6)
        }
        232..=255 => {
            let g = 8 + 10 * (index as u32 - 232);
            g << 16 | g << 8 | g
        }
        i if i == NamedColor::Background as usize => theme.background,
        i if i == NamedColor::Cursor as usize => theme.cursor,
        i if i >= NamedColor::DimBlack as usize && i <= NamedColor::DimWhite as usize => {
            theme.ansi[i - NamedColor::DimBlack as usize]
        }
        _ => theme.foreground,
    }
}

pub fn to_rgb(v: u32) -> Rgb {
    Rgb {
        r: (v >> 16) as u8,
        g: (v >> 8) as u8,
        b: v as u8,
    }
}

/// `overrides` are colours the program set itself (OSC 4, 10, 11).
pub fn resolve(color: Color, overrides: &Colors, theme: &TerminalColors) -> u32 {
    let pack = |c: Rgb| (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32;
    match color {
        Color::Spec(rgb) => pack(rgb),
        Color::Indexed(i) => overrides[i as usize].map_or_else(|| indexed(i as usize, theme), pack),
        Color::Named(n) => overrides[n as usize].map_or_else(|| indexed(n as usize, theme), pack),
    }
}
