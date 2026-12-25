//! Web links under the pointer, across wrapped lines.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::Term;

#[derive(Clone, PartialEq, Debug)]
pub struct Link {
    pub start: Point,
    pub end: Point,
    pub url: String,
}

impl Link {
    pub fn contains(&self, point: Point) -> bool {
        self.start <= point && point <= self.end
    }
}

fn wraps<T>(term: &Term<T>, line: Line) -> bool {
    term.grid()[line][Column(term.columns() - 1)]
        .flags
        .contains(Flags::WRAPLINE)
}

/// Byte ranges of the URLs in `text`.
fn urls(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|i| from + i) {
        let rest = &text[at..];
        from = at + 4;
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            continue;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || c.is_control() || "\"'<>`\0".contains(c))
            .unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
        if url
            .split_once("//")
            .is_some_and(|(_, host)| !host.is_empty())
        {
            found.push((at, at + url.len()));
            from = at + url.len();
        }
    }
    found
}

pub fn link_at<T: EventListener>(term: &Term<T>, point: Point) -> Option<Link> {
    let (top, bottom) = (term.topmost_line(), term.bottommost_line());
    let mut first = point.line;
    // ponytail: a URL over more than 50 wrapped rows is cut.
    while first > top && point.line.0 - first.0 < 50 && wraps(term, first - 1) {
        first -= 1;
    }
    let mut last = point.line;
    while last < bottom && last.0 - point.line.0 < 50 && wraps(term, last) {
        last += 1;
    }
    let mut text = String::new();
    let mut points = Vec::new();
    for line in first.0..=last.0 {
        for column in 0..term.columns() {
            let cell = &term.grid()[Line(line)][Column(column)];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            points.resize(
                text.len() + cell.c.len_utf8(),
                Point::new(Line(line), Column(column)),
            );
            text.push(cell.c);
        }
    }
    urls(&text)
        .into_iter()
        .map(|(start, end)| Link {
            start: points[start],
            end: points[end - 1],
            url: text[start..end].to_string(),
        })
        .find(|link| link.contains(point))
}

#[cfg(test)]
mod tests {
    use super::urls;

    #[test]
    fn urls_stop_before_punctuation() {
        let text = "see (https://example.com/a?b=1). http:// httpd http://[::1]:8/x";
        let found: Vec<&str> = urls(text).iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(found, ["https://example.com/a?b=1", "http://[::1]:8/x"]);
    }
}
