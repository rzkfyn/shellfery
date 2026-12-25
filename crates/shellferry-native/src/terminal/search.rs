//! Searching a copy of the buffer, off the UI thread, and keeping the matches on their text.

use std::hash::{DefaultHasher, Hasher};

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
    /// (byte where the grid row starts, its line, hash of its cells), in order.
    rows: Vec<(usize, i32, u64)>,
    /// Bytes where a two-column character starts, in order.
    wide: Vec<usize>,
    /// Scrollback size at the time of the copy.
    history: usize,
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
            copy.rows
                .push((copy.text.len(), line, row_hash(term, line)));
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
        let row = self.rows.partition_point(|&(start, ..)| start <= byte) - 1;
        let (start, line, _) = self.rows[row];
        let before = |end| self.wide.partition_point(|&at| at < end);
        let column = self.text[start..byte].chars().count() + before(byte) - before(start);
        Point::new(Line(line), Column(column))
    }
}

fn row_hash<T: EventListener>(term: &Term<T>, line: i32) -> u64 {
    let mut hasher = DefaultHasher::new();
    for column in 0..term.columns() {
        hasher.write_u32(term.grid()[Line(line)][Column(column)].c.into());
    }
    hasher.finish()
}

fn combine(rows: impl Iterator<Item = u64>) -> u64 {
    rows.fold(0, |all, row| all.wrapping_mul(31).wrapping_add(row))
}

pub struct Found {
    /// Where it was when the buffer was copied.
    range: Match,
    /// The rows it covers, as they were then.
    rows: u64,
}

#[derive(Default)]
pub struct Matches {
    /// In buffer order.
    pub list: Vec<Found>,
    pub current: usize,
    /// There were more than `LIMIT`; only the newest are listed.
    pub limited: bool,
    /// Scrollback size at the time of the copy.
    history: usize,
}

impl Matches {
    /// Lines the text moved up since the copy. A full scrollback hides this, so every
    /// highlight also checks the text under it.
    fn moved<T: EventListener>(&self, term: &Term<T>) -> i32 {
        term.history_size() as i32 - self.history as i32
    }

    fn shifted(found: &Found, moved: i32) -> Match {
        let shift = |p: &Point| Point::new(p.line - moved, p.column);
        shift(found.range.start())..=shift(found.range.end())
    }

    /// Where match `index` should be now.
    pub fn start<T: EventListener>(&self, term: &Term<T>, index: usize) -> Option<Point> {
        let found = self.list.get(index)?;
        Some(*Self::shifted(found, self.moved(term)).start())
    }

    /// The matches in the viewport that are still over the text they were found in, in buffer
    /// order, with `true` for the current one.
    pub fn on_screen<T: EventListener>(&self, term: &Term<T>) -> Vec<(Match, bool)> {
        let moved = self.moved(term);
        let top = -(term.grid().display_offset() as i32);
        let bottom = top + term.screen_lines() as i32 - 1;
        let kept = term.topmost_line().0..=term.bottommost_line().0;
        let from = self
            .list
            .partition_point(|f| f.range.end().line.0 - moved < top);
        self.list
            .iter()
            .enumerate()
            .skip(from)
            .map(|(index, found)| (index, found.rows, Self::shifted(found, moved)))
            .take_while(|(.., range)| range.start().line.0 <= bottom)
            .filter(|(_, rows, range)| {
                let (first, last) = (range.start().line.0, range.end().line.0);
                kept.contains(&first)
                    && kept.contains(&last)
                    && combine((first..=last).map(|line| row_hash(term, line))) == *rows
            })
            .map(|(index, _, range)| (range, index == self.current))
            .collect()
    }

    /// Takes the results of a new search. `jump` picks a match from the selection (or the end);
    /// otherwise the current one is looked for again, as the listed window slides with output.
    pub fn replace<T: EventListener>(&mut self, results: Results, term: &Term<T>, jump: bool) {
        let old = (!jump)
            .then(|| self.list.get(self.current))
            .flatten()
            .map(|f| (f.rows, *Self::shifted(f, self.moved(term)).start()));
        self.list = results.list;
        self.limited = results.limited;
        self.history = results.history;
        let moved = self.moved(term);
        let newest = self.list.len().saturating_sub(1);
        self.current = if let Some((rows, at)) = old {
            (0..self.list.len())
                .min_by_key(|&i| {
                    let start = *Self::shifted(&self.list[i], moved).start();
                    (
                        self.list[i].rows != rows,
                        start.line.0.abs_diff(at.line.0),
                        start.column.0.abs_diff(at.column.0),
                    )
                })
                .unwrap_or(0)
        } else {
            let from = term
                .selection
                .as_ref()
                .and_then(|s| s.to_range(term))
                .map(|range| range.start);
            from.and_then(|from| {
                self.list
                    .iter()
                    .position(|f| *Self::shifted(f, moved).start() >= from)
            })
            .unwrap_or(if self.limited { newest } else { 0 })
        };
    }
}

pub struct Results {
    pub list: Vec<Found>,
    limited: bool,
    history: usize,
}

/// The newest `LIMIT` matches in buffer order, or `None` once `stale` says nobody wants them.
pub fn search(copy: &Text, regex: &Regex, word: bool, stale: impl Fn() -> bool) -> Option<Results> {
    let separates = |c: Option<char>| c.is_none_or(|c| NON_WORD.contains(c));
    let top = copy.rows.first().map_or(0, |&(_, line, _)| line);
    let mut list = Vec::new();
    let mut limited = false;
    let mut offset = copy.text.len();
    // From the bottom, so the cap drops the oldest.
    for piece in copy.text.split_inclusive('\n').rev() {
        if stale() {
            return None;
        }
        offset -= piece.len();
        let line = piece.strip_suffix('\n').unwrap_or(piece);
        let spans: Vec<(usize, usize)> = regex
            .find_iter(line)
            .filter(|m| {
                !word
                    || (separates(line[..m.start()].chars().next_back())
                        && separates(line[m.end()..].chars().next()))
            })
            .filter_map(|m| {
                let (last, _) = m.as_str().char_indices().next_back()?;
                Some((m.start(), m.start() + last))
            })
            .collect();
        for &(start, last) in spans.iter().rev() {
            if list.len() == LIMIT {
                limited = true;
                break;
            }
            let start = copy.point(offset + start);
            let end = copy.point(offset + last);
            let covered = (start.line.0 - top) as usize..=(end.line.0 - top) as usize;
            list.push(Found {
                rows: combine(copy.rows[covered].iter().map(|&(.., hash)| hash)),
                range: start..=end,
            });
        }
        if limited {
            break;
        }
    }
    list.reverse();
    Some(Results {
        list,
        limited,
        history: copy.history,
    })
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::grid::Scroll;
    use alacritty_terminal::index::{Column, Line, Point};
    use alacritty_terminal::term::search::Match;
    use alacritty_terminal::vte::ansi::CursorShape;
    use shellferry_core::session::SessionManager;

    use super::{pattern, search, FindOptions, Matches, Text};
    use crate::terminal::emulator::{Emulator, GridSize, Options};

    fn emulator() -> Emulator {
        let options = Options {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            scrollback: 10,
        };
        Emulator::new(SessionManager::new(), "a", options)
    }

    fn ranges(text: &Text, regex: &regex::Regex) -> Vec<Match> {
        let found = search(text, regex, false, || false).unwrap();
        found.list.into_iter().map(|f| f.range).collect()
    }

    #[test]
    fn the_cap_keeps_the_newest() {
        let mut emulator = emulator();
        emulator.feed("x".repeat(1200).as_bytes());
        let text = Text::new(&emulator.term);
        let regex = pattern("x", FindOptions::default()).unwrap();
        let found = search(&text, &regex, false, || false).unwrap();
        assert!(found.limited);
        assert_eq!(found.list.len(), 1000);
        // Character 200 is the oldest kept, character 1199 the newest.
        let at = |line, column| Point::new(Line(line), Column(column));
        assert_eq!(*found.list[0].range.start(), at(2, 40));
        assert_eq!(*found.list[999].range.start(), at(14, 79));
        // A new query starts at the newest.
        let mut matches = Matches::default();
        matches.replace(found, &emulator.term, true);
        assert_eq!(matches.current, 999);
    }

    #[test]
    fn highlights_stay_on_their_text() {
        let mut emulator = emulator();
        emulator.resize(GridSize { cols: 20, rows: 4 });
        let regex = pattern("needle", FindOptions::default()).unwrap();
        let find = |emulator: &Emulator| {
            let text = Text::new(&emulator.term);
            let found = search(&text, &regex, false, || false).unwrap();
            let mut matches = Matches::default();
            matches.replace(found, &emulator.term, true);
            matches
        };
        let lines = |matches: &Matches, emulator: &Emulator| -> Vec<i32> {
            let shown = matches.on_screen(&emulator.term);
            shown.iter().map(|(m, _)| m.start().line.0).collect()
        };

        emulator.feed(b"needle\r\na\r\nb");
        let matches = find(&emulator);
        assert_eq!(lines(&matches, &emulator), [0]);
        // Into the scrollback and scrolled up to it: the highlight follows.
        emulator.feed(b"\r\nc\r\nd");
        emulator.term.scroll_display(Scroll::Top);
        assert_eq!(lines(&matches, &emulator), [-1]);
        // Full scrollback drops lines unseen: hidden rather than over other text.
        emulator.feed("\r\ne".repeat(10).as_bytes());
        emulator.term.scroll_display(Scroll::Top);
        assert!(lines(&matches, &emulator).is_empty());
        // Rewritten in place.
        emulator.feed(b"\x1b[2J\x1b[Hneedle");
        emulator.term.scroll_display(Scroll::Bottom);
        let matches = find(&emulator);
        assert_eq!(lines(&matches, &emulator), [0]);
        emulator.feed(b"\x1b[Hother ");
        assert!(lines(&matches, &emulator).is_empty());
    }

    #[test]
    fn case_word_and_regex_options() {
        let mut emulator = emulator();
        emulator.feed(b"Cat cat concat a.c abc");
        let text = Text::new(&emulator.term);
        let count = |query: &str, case, word, regex| {
            let regex = pattern(query, FindOptions { case, word, regex })?;
            search(&text, &regex, word, || false).map(|m| m.list.len())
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
        let found = ranges(&text, &regex);
        let at = |line, column| Point::new(Line(line), Column(column));
        assert_eq!(found, [at(0, 3)..=at(1, 0)]);

        // A wrapped row ending in spaces before a blank last row keeps later rows in place.
        emulator.feed(b"\x1b[2J\x1b[Hab     \r\nzz");
        let text = Text::new(&emulator.term);
        let regex = pattern("zz", FindOptions::default()).unwrap();
        let found = ranges(&text, &regex);
        assert_eq!(found, [at(2, 0)..=at(2, 1)]);
    }
}
