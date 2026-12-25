//! Searching a copy of the buffer, off the UI thread.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::search::Match;
use alacritty_terminal::term::Term;
use regex::{Regex, RegexBuilder};

/// Same cap as the web app's `highlightLimit`.
const LIMIT: usize = 1000;
/// xterm's `NON_WORD_CHARACTERS`, for whole-word matching.
const NON_WORD: &str = " ~!@#$%^&*()+`-=[]{}|\\;:\"',./<>?";

#[derive(Clone, Copy, Default)]
pub struct FindOptions {
    pub case: bool,
    pub word: bool,
    pub regex: bool,
}

/// `None` for a regular expression that does not compile.
pub fn pattern(query: &str, options: FindOptions) -> Option<Regex> {
    let escaped;
    let source = if options.regex {
        query
    } else {
        escaped = regex::escape(query);
        &escaped
    };
    RegexBuilder::new(source)
        .case_insensitive(!options.case)
        .build()
        .ok()
}

/// The buffer as text, one line per logical line: a few bytes per cell, at most the scrollback
/// limit of 20,000 lines.
pub struct Text {
    text: String,
    /// (byte where the grid row starts, its line), in order.
    rows: Vec<(usize, i32)>,
    /// Bytes where a two-column character starts, in order.
    wide: Vec<usize>,
    /// Scrollback size at the time of the copy.
    pub history: usize,
}

impl Text {
    pub fn new<T: EventListener>(term: &Term<T>) -> Self {
        let mut copy = Self {
            text: String::new(),
            rows: Vec::with_capacity(term.total_lines()),
            wide: Vec::new(),
            history: term.history_size(),
        };
        let spacers = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
        for line in term.topmost_line().0..=term.bottommost_line().0 {
            copy.rows.push((copy.text.len(), line));
            let mut wraps = false;
            for column in 0..term.columns() {
                let cell = &term.grid()[Line(line)][Column(column)];
                wraps = cell.flags.contains(Flags::WRAPLINE);
                if cell.flags.intersects(spacers) {
                    continue;
                }
                if cell.flags.contains(Flags::WIDE_CHAR) {
                    copy.wide.push(copy.text.len());
                }
                copy.text.push(if cell.c == '\t' { ' ' } else { cell.c });
            }
            if !wraps {
                // Only this row: an earlier row's start must stay inside the text.
                let row = copy.rows[copy.rows.len() - 1].0;
                let kept = row + copy.text[row..].trim_end_matches(' ').len();
                copy.text.truncate(kept);
                copy.text.push('\n');
            }
        }
        copy
    }

    /// Grid position of the character at `byte`.
    fn point(&self, byte: usize) -> Point {
        let row = self.rows.partition_point(|&(start, _)| start <= byte) - 1;
        let (start, line) = self.rows[row];
        let before = |end| self.wide.partition_point(|&at| at < end);
        let column = self.text[start..byte].chars().count() + before(byte) - before(start);
        Point::new(Line(line), Column(column))
    }
}

/// Matches from the top, or `None` once `stale` says nobody wants them.
pub fn search(
    copy: &Text,
    regex: &Regex,
    word: bool,
    stale: impl Fn() -> bool,
) -> Option<Vec<Match>> {
    let separates = |c: Option<char>| c.is_none_or(|c| NON_WORD.contains(c));
    let mut found = Vec::new();
    let mut offset = 0;
    for line in copy.text.split_terminator('\n') {
        if stale() {
            return None;
        }
        for m in regex.find_iter(line) {
            let whole = !word
                || (separates(line[..m.start()].chars().next_back())
                    && separates(line[m.end()..].chars().next()));
            let Some((last, _)) = m.as_str().char_indices().next_back() else {
                continue;
            };
            if !whole {
                continue;
            }
            let start = copy.point(offset + m.start());
            found.push(start..=copy.point(offset + m.start() + last));
            if found.len() == LIMIT {
                return Some(found);
            }
        }
        offset += line.len() + 1;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::vte::ansi::CursorShape;
    use shellferry_core::session::SessionManager;

    use super::{pattern, search, FindOptions, Text};
    use crate::terminal::emulator::{Emulator, GridSize, Options};

    fn emulator() -> Emulator {
        let options = Options {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            scrollback: 10,
        };
        Emulator::new(SessionManager::new(), "a", options)
    }

    #[test]
    fn case_word_and_regex_options() {
        let mut emulator = emulator();
        emulator.feed(b"Cat cat concat a.c abc");
        let text = Text::new(&emulator.term);
        let count = |query: &str, case, word, regex| {
            let regex = pattern(query, FindOptions { case, word, regex })?;
            search(&text, &regex, word, || false).map(|m| m.len())
        };
        assert_eq!(count("cat", false, false, false), Some(3));
        assert_eq!(count("Cat", true, false, false), Some(1));
        assert_eq!(count("cat", false, true, false), Some(2));
        assert_eq!(count("a.c", false, false, false), Some(1));
        assert_eq!(count("a.c", false, false, true), Some(2));
        assert_eq!(count("(", false, false, true), None);
        assert_eq!(count("x*", false, false, true), Some(0));
    }

    #[test]
    fn positions_count_wide_characters_and_wrapped_rows() {
        let mut emulator = emulator();
        emulator.resize(GridSize { cols: 6, rows: 4 });
        emulator.feed("漢ab cdef".as_bytes());
        let text = Text::new(&emulator.term);
        let regex = pattern("b cd", FindOptions::default()).unwrap();
        let found = search(&text, &regex, false, || false).unwrap();
        let at = |line, column| Point::new(Line(line), Column(column));
        assert_eq!(found, [at(0, 3)..=at(1, 0)]);

        // A wrapped row ending in spaces before a blank last row keeps later rows in place.
        emulator.feed(b"\x1b[2J\x1b[Hab     \r\nzz");
        let text = Text::new(&emulator.term);
        let regex = pattern("zz", FindOptions::default()).unwrap();
        let found = search(&text, &regex, false, || false).unwrap();
        assert_eq!(found, [at(2, 0)..=at(2, 1)]);
    }
}
