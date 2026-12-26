//! Turns the grid into shaped rows and quads. Rows are shaped once per content.

use std::ops::Range;

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Point as GridPoint;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{point_to_viewport, Term};
use alacritty_terminal::vte::ansi::{Color, CursorShape};

use super::colors;
use super::links::Link;
use super::search::Matches;
use crate::common::theme::TerminalColors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Style {
    pub fg: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

impl Style {
    /// Plain underlined text, for the IME composition.
    pub fn underlined(fg: u32) -> Self {
        Self {
            fg,
            bold: false,
            italic: false,
            underline: true,
            strike: false,
        }
    }
}

/// Text that can be shaped in one go: same style, one glyph per cell.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Segment {
    pub col: usize,
    pub text: String,
    pub style: Style,
    /// false for wide or combined cells, which are placed on their own.
    pub grid: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cursor {
    pub row: usize,
    pub col: usize,
    pub shape: CursorShape,
    pub width: usize,
}

#[derive(Default)]
pub struct Snapshot {
    pub rows: Vec<Vec<Segment>>,
    /// (row, columns, 0xRRGGBBAA)
    pub backgrounds: Vec<(usize, Range<usize>, u32)>,
    /// (row, column) of link cells.
    pub underlines: Vec<(usize, usize)>,
    pub cursor: Option<Cursor>,
    /// Where the cursor is even when hidden, for the IME.
    pub caret: (usize, usize),
}

fn push_quad(quads: &mut Vec<(usize, Range<usize>, u32)>, row: usize, cols: Range<usize>, c: u32) {
    match quads.last_mut() {
        Some((r, last, colour)) if *r == row && last.end == cols.start && *colour == c => {
            last.end = cols.end
        }
        _ => quads.push((row, cols, c)),
    }
}

pub fn snapshot<T: EventListener>(
    term: &Term<T>,
    theme: &TerminalColors,
    matches: Option<&Matches>,
    link: Option<&Link>,
) -> Snapshot {
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let rows = term.screen_lines();
    let mut snap = Snapshot {
        rows: vec![Vec::new(); rows],
        ..Default::default()
    };
    let mut selection = Vec::new();
    let found = matches.map(|m| m.on_screen(term)).unwrap_or_default();
    let mut cursor_width = 1;

    for indexed in content.display_iter {
        let row = (indexed.point.line.0 + offset) as usize;
        let col = indexed.point.column.0;
        let cell = indexed.cell;
        let flags = cell.flags;
        if row >= rows || flags.intersects(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let wide = flags.contains(Flags::WIDE_CHAR);
        let width = if wide { 2 } else { 1 };
        if indexed.point == content.cursor.point {
            cursor_width = width;
        }
        let mut fg = cell.fg;
        if flags.contains(Flags::BOLD) {
            if let Color::Named(n) = fg {
                fg = Color::Named(n.to_bright());
            }
        }
        let mut fg = colors::resolve(fg, content.colors, theme);
        let mut bg = colors::resolve(cell.bg, content.colors, theme);
        if flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if flags.contains(Flags::DIM) {
            // Halfway to the background: fainter on light themes too.
            fg = ((fg & 0xfefefe) + (bg & 0xfefefe)) >> 1;
        }
        if bg != theme.background {
            push_quad(&mut snap.backgrounds, row, col..col + width, bg << 8 | 0xff);
        }
        // Matches do not overlap and are in buffer order.
        let next = found.partition_point(|(m, _)| *m.end() < indexed.point);
        let hit = found.get(next).filter(|(m, _)| *m.start() <= indexed.point);
        if let Some(&(_, active)) = hit {
            // Translucent, so the text stays readable on light and dark themes.
            let colour = if active {
                theme.ansi[3] << 8 | 0x80
            } else {
                theme.foreground << 8 | 0x33
            };
            push_quad(&mut selection, row, col..col + width, colour);
        }
        if content.selection.is_some_and(|s| s.contains(indexed.point)) {
            push_quad(&mut selection, row, col..col + width, theme.selection);
        }
        if link.is_some_and(|l| l.contains(indexed.point)) {
            snap.underlines.extend((col..col + width).map(|c| (row, c)));
        }
        let style = Style {
            fg,
            bold: flags.contains(Flags::BOLD),
            italic: flags.contains(Flags::ITALIC),
            underline: flags.intersects(Flags::ALL_UNDERLINES),
            strike: flags.contains(Flags::STRIKEOUT),
        };
        let c = if flags.contains(Flags::HIDDEN) || cell.c == '\t' {
            ' '
        } else {
            cell.c
        };
        let zero_width = cell.zerowidth().unwrap_or(&[]);
        if c == ' ' && !style.underline && !style.strike && zero_width.is_empty() {
            continue;
        }
        let grid = !wide && zero_width.is_empty();
        let line = &mut snap.rows[row];
        match line.last_mut() {
            Some(s)
                if grid && s.grid && s.style == style && s.col + s.text.chars().count() == col =>
            {
                s.text.push(c)
            }
            _ => {
                let mut text = String::from(c);
                text.extend(zero_width);
                line.push(Segment {
                    col,
                    text,
                    style,
                    grid,
                });
            }
        }
    }
    // Over the cell backgrounds.
    snap.backgrounds.append(&mut selection);

    let caret: Option<alacritty_terminal::index::Point<usize>> = point_to_viewport(
        content.display_offset,
        GridPoint::new(content.cursor.point.line, content.cursor.point.column),
    );
    if let Some(p) = caret.filter(|p| p.line < rows) {
        snap.caret = (p.line, p.column.0);
        if content.cursor.shape != CursorShape::Hidden {
            snap.cursor = Some(Cursor {
                row: p.line,
                col: p.column.0,
                shape: content.cursor.shape,
                width: cursor_width,
            });
        }
    }
    snap
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::vte::ansi::CursorShape;
    use shellferry_core::session::SessionManager;

    use super::{snapshot, Snapshot};
    use crate::common::theme::PRESETS;
    use crate::terminal::emulator::{Emulator, Options};
    use crate::terminal::paint::pick_family;

    fn feed(bytes: &[u8]) -> Snapshot {
        let options = Options {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            scrollback: 10,
        };
        let mut emulator = Emulator::new(SessionManager::new(), "a", options);
        emulator.feed(bytes);
        snapshot(&emulator.term, &PRESETS[0].terminal, None, None)
    }

    #[test]
    fn wide_characters_keep_their_columns() {
        let snap = feed("a漢b".as_bytes());
        let got: Vec<(usize, &str, bool)> = snap.rows[0]
            .iter()
            .map(|s| (s.col, s.text.as_str(), s.grid))
            .collect();
        assert_eq!(got, [(0, "a", true), (1, "漢", false), (3, "b", true)]);
    }

    #[test]
    fn colours_and_cursor() {
        let snap = feed(b"\x1b[38;5;196;48;2;1;2;3mX\x1b[0m");
        assert_eq!(snap.rows[0][0].style.fg, 0xff0000);
        assert_eq!(snap.backgrounds, [(0, 0..1, 0x010203ff)]);
        assert_eq!(snap.cursor.map(|c| (c.row, c.col)), Some((0, 1)));
    }

    #[test]
    fn the_first_installed_family_wins() {
        let installed = ["Consolas".to_string(), "Menlo".to_string()];
        let stack = "'JetBrains Mono', Menlo, Consolas, monospace";
        assert_eq!(pick_family(stack, &installed), "Menlo");
    }
}
