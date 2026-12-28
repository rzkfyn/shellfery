//! Selecting with the keyboard, and where a mouse press starts. For the keyboard, a position is the
//! gap before a cell, counted from the top of the scrollback, so a selection is the cells between
//! two positions.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;

use super::keymap::Motion;

struct Grid<'a, T> {
    term: &'a Term<T>,
    cols: usize,
    end: usize,
}

impl<'a, T: EventListener> Grid<'a, T> {
    fn new(term: &'a Term<T>) -> Self {
        let cols = term.columns();
        Self {
            term,
            cols,
            end: term.total_lines() * cols,
        }
    }

    fn point(&self, cell: usize) -> Point {
        let line = self.term.topmost_line().0 + (cell / self.cols) as i32;
        Point::new(Line(line), Column(cell % self.cols))
    }

    /// Clamped: a kept point may be gone after a resize, Clear Buffer or Reset Terminal.
    fn position(&self, point: Point) -> usize {
        let line = (point.line.0 - self.term.topmost_line().0).max(0) as usize;
        (line * self.cols + point.column.0.min(self.cols - 1)).min(self.end)
    }

    fn at(&self, cell: usize) -> (char, Flags) {
        let point = self.point(cell);
        let found = &self.term.grid()[point.line][point.column];
        (found.c, found.flags)
    }

    fn separator(&self, cell: usize) -> bool {
        let (c, flags) = self.at(cell);
        // The second half of a wide character belongs to it.
        !flags.contains(Flags::WIDE_CHAR_SPACER) && self.term.semantic_escape_chars().contains(c)
    }

    /// A line ends between this cell and the one before it.
    fn line_break(&self, cell: usize) -> bool {
        cell % self.cols == 0 && cell > 0 && !self.at(cell - 1).1.contains(Flags::WRAPLINE)
    }

    /// The end of the next word, or `from` if there is none.
    fn word_right(&self, from: usize) -> usize {
        let mut at = from;
        while at < self.end && self.separator(at) {
            at += 1;
        }
        if at == self.end {
            return from;
        }
        at += 1;
        while at < self.end && !self.line_break(at) && !self.separator(at) {
            at += 1;
        }
        at
    }

    /// The start of the previous word, or `from` if there is none.
    fn word_left(&self, from: usize) -> usize {
        let mut at = from;
        while at > 0 && self.separator(at - 1) {
            at -= 1;
        }
        if at == 0 {
            return from;
        }
        at -= 1;
        while at > 0 && !self.line_break(at) && !self.separator(at - 1) {
            at -= 1;
        }
        at
    }

    fn moved(&self, anchor: usize, from: usize, motion: Motion) -> usize {
        // The gap after a row's last cell is still that row's end when coming from the left.
        // So is it where the cursor waits to wrap.
        let cursor = &self.term.grid().cursor;
        let waiting = cursor.input_needs_wrap && from == self.position(cursor.point) + 1;
        let row = if (from > anchor || waiting) && from % self.cols == 0 {
            from / self.cols - 1
        } else {
            (from / self.cols).min(self.term.total_lines() - 1)
        };
        let start = row * self.cols;
        match motion {
            Motion::Left => from.saturating_sub(1),
            Motion::Right => (from + 1).min(self.end),
            Motion::Up => from.saturating_sub(self.cols),
            Motion::Down => (from + self.cols).min(self.end),
            Motion::WordLeft => self.word_left(from),
            Motion::WordRight => self.word_right(from),
            Motion::RowStart => start,
            Motion::RowEnd => (start..start + self.cols)
                .rev()
                .find(|&cell| self.at(cell).0 != ' ')
                .map_or(start, |cell| cell + 1),
            Motion::BufferStart => 0,
            Motion::BufferEnd => (0..self.end)
                .rev()
                .find(|&cell| self.at(cell).0 != ' ')
                .map_or(from, |cell| cell + 1),
        }
    }
}

/// The mouse button went down: extends the selection from where it began (the last plain click
/// leaves an empty one), or starts a new one.
pub fn press<T: EventListener>(
    term: &mut Term<T>,
    point: Point,
    side: Side,
    kind: SelectionType,
    extend: bool,
) {
    match term.selection.as_mut().filter(|_| extend) {
        Some(selection) => selection.update(point, side),
        None => term.selection = Some(Selection::new(kind, point, side)),
    }
}

/// Moves the loose end of the selection and returns both ends, fixed one first. `kept` is what the
/// last call returned; without it the selection, or else the cursor, is where this starts.
pub fn extend<T: EventListener>(
    term: &mut Term<T>,
    kept: Option<(Point, Point)>,
    motion: Motion,
) -> (Point, Point) {
    let grid = Grid::new(term);
    let (anchor, active) = match kept {
        Some((anchor, active)) => (grid.position(anchor), grid.position(active)),
        None => match term.selection.as_ref().and_then(|s| s.to_range(term)) {
            Some(range) => (grid.position(range.start), grid.position(range.end) + 1),
            None => {
                let cursor = &term.grid().cursor;
                // Waiting to wrap, the cursor is past the last column it sits on.
                let at = grid.position(cursor.point) + usize::from(cursor.input_needs_wrap);
                (at, at)
            }
        },
    };
    let active = grid.moved(anchor, active, motion);
    let (from, to) = (anchor.min(active), anchor.max(active));
    let ends = (from < to).then(|| (grid.point(from), grid.point(to - 1)));
    // The position after the very last cell has no point of its own.
    let point = |at: usize| {
        if at < grid.end {
            grid.point(at)
        } else {
            Point::new(term.bottommost_line() + 1, Column(0))
        }
    };
    let result = (point(anchor), point(active));
    let shown = grid.point(active.min(grid.end - 1));
    term.selection = ends.map(|(from, to)| {
        // From the fixed end, so that Shift+click extends from it too.
        let ends = [(from, Side::Left), (to, Side::Right)];
        let [fixed, loose] = if anchor < active {
            [ends[0], ends[1]]
        } else {
            [ends[1], ends[0]]
        };
        let mut selection = Selection::new(SelectionType::Simple, fixed.0, fixed.1);
        selection.update(loose.0, loose.1);
        selection
    });
    term.scroll_to_point(shown);
    result
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::vte::ansi::CursorShape;
    use shellferry_core::session::SessionManager;

    use super::*;
    use crate::terminal::emulator::{Emulator, GridSize, Options};
    use crate::terminal::keymap::Motion;

    fn emulator(bytes: &str) -> Emulator {
        let options = Options {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            scrollback: 10,
        };
        let mut emulator = Emulator::new(SessionManager::new(), "a", options);
        emulator.resize(GridSize { cols: 8, rows: 4 });
        emulator.feed(bytes.as_bytes());
        emulator
    }

    /// The selected text after each motion in turn.
    fn selected(bytes: &str, motions: &[Motion]) -> Vec<String> {
        let mut emulator = emulator(bytes);
        let mut kept = None;
        motions
            .iter()
            .map(|&motion| {
                kept = Some(extend(&mut emulator.term, kept, motion));
                emulator.term.selection_to_string().unwrap_or_default()
            })
            .collect()
    }

    #[test]
    fn words_follow_wrapped_rows_and_stop_at_separators() {
        use Motion::{WordLeft, WordRight};
        // "aa bbbbbbbbbb" wraps after "aa bbbbb".
        let text = "aa bbbbbbbbbb";
        assert_eq!(selected(text, &[WordLeft, WordLeft]), ["bbbbbbbbbb", text]);
        assert_eq!(
            selected(&format!("{text}\x1b[H"), &[WordRight, WordRight]),
            ["aa", text]
        );
        // A real line break ends the word; punctuation from alacritty's list does too.
        assert_eq!(
            selected("cd\r\nef:gh", &[WordLeft, WordLeft]),
            ["gh", "ef:gh"]
        );
        assert_eq!(
            selected("cd\r\nef", &[WordLeft, WordLeft]),
            ["ef", "cd\nef"]
        );
        // Nothing but blanks ahead: stay.
        assert_eq!(selected("ab", &[WordRight]), [""]);
    }

    #[test]
    fn a_kept_selection_survives_clear_and_resize() {
        let mut emulator = emulator("a\r\nb\r\nc\r\nd\r\ne\r\nf");
        let mut kept = None;
        for _ in 0..5 {
            kept = Some(extend(&mut emulator.term, kept, Motion::Up));
        }
        emulator.clear();
        kept = Some(extend(&mut emulator.term, kept, Motion::WordLeft));
        emulator.resize(GridSize { cols: 4, rows: 2 });
        extend(&mut emulator.term, kept, Motion::WordRight);
    }

    #[test]
    fn shift_click_extends_from_the_last_click() {
        let mut e = emulator("one\r\ntwo\r\nsix");
        let simple = SelectionType::Simple;
        let at = |line, column| Point::new(Line(line), Column(column));
        press(&mut e.term, at(1, 0), Side::Left, simple, false);
        assert_eq!(e.term.selection_to_string(), None);
        // Output moves the clicked text into the scrollback; the start goes with it.
        e.feed(b"\r\nten\r\nred\r\nsky\r\nend");
        press(&mut e.term, at(2, 2), Side::Right, simple, true);
        let text = |e: &Emulator| e.term.selection_to_string().unwrap_or_default();
        assert_eq!(text(&e), "two\nsix\nten\nred\nsky");
        // Again, now above the start: still the same start.
        press(&mut e.term, at(-3, 1), Side::Left, simple, true);
        assert_eq!(text(&e), "ne");
        press(&mut e.term, at(0, 0), Side::Left, simple, false);
        assert_eq!(text(&e), "");
    }

    #[test]
    fn shift_click_keeps_the_fixed_end_of_a_keyboard_selection() {
        let mut e = emulator("ab cd ef\x1b[1;6H");
        extend(&mut e.term, None, Motion::WordLeft);
        assert_eq!(e.term.selection_to_string().as_deref(), Some("cd"));
        let first = Point::new(Line(0), Column(0));
        press(&mut e.term, first, Side::Left, SelectionType::Simple, true);
        assert_eq!(e.term.selection_to_string().as_deref(), Some("ab cd"));
    }

    #[test]
    fn row_ends_stop_at_the_last_non_blank_cell() {
        use Motion::{Left, RowEnd, RowStart};
        assert_eq!(
            selected("ab cd   \x1b[H", &[RowEnd, Left]),
            ["ab cd", "ab c"]
        );
        assert_eq!(selected("ab cd", &[RowStart]), ["ab cd"]);
        // A full row, then back to its start and to its end again.
        assert_eq!(
            selected("12345678\x1b[H", &[RowEnd, RowStart, RowEnd]),
            ["12345678", "", "12345678"]
        );
        // Waiting to wrap after the last column.
        assert_eq!(selected("12345678", &[RowStart]), ["12345678"]);
    }

    #[test]
    fn to_the_top_and_to_the_last_text() {
        use Motion::{BufferEnd, BufferStart};
        let text = "ab\r\ncd\r\nef";
        assert_eq!(selected(text, &[BufferStart]), ["ab\ncd\nef"]);
        assert_eq!(
            selected(&format!("{text}\x1b[2;1H"), &[BufferEnd]),
            ["cd\nef"]
        );
    }
}
