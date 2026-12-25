//! One session's terminal state: the grid, its parsers and what it answers to the program.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::event::{Event as TermEvent, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Line;
use alacritty_terminal::term::{Config, Osc52, Term};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor};
use alacritty_terminal::vte::{Parser, Perform};
use shellferry_core::session::SessionManager;
use shellferry_core::ssh;

use super::colors;
use crate::common::theme;

/// Theme preset the pane last drew with, for programs that ask for colours.
pub static THEME: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
pub struct Listener {
    manager: SessionManager,
    session_id: String,
    /// Grid size as `cols << 16 | rows`.
    size: Arc<AtomicU32>,
}

impl EventListener for Listener {
    /// Answers to terminal queries go back to the program, or it would hang waiting. OSC 52,
    /// titles and the bell are ignored, as in the web app.
    fn send_event(&self, event: TermEvent) {
        let reply = match event {
            TermEvent::PtyWrite(text) => text,
            TermEvent::ColorRequest(index, format) => {
                let preset = &theme::PRESETS[THEME.load(Ordering::Relaxed)];
                format(colors::to_rgb(colors::indexed(index, &preset.terminal)))
            }
            TermEvent::TextAreaSizeRequest(format) => {
                let size = self.size.load(Ordering::Relaxed);
                format(WindowSize {
                    num_cols: (size >> 16) as u16,
                    num_lines: size as u16,
                    cell_width: 8,
                    cell_height: 16,
                })
            }
            _ => return,
        };
        // Only queues; fails harmlessly while the session is still connecting.
        let _ = ssh::write_ssh(&self.manager, &self.session_id, reply.as_bytes());
    }
}

#[derive(Clone, Copy)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Options {
    pub cursor_shape: CursorShape,
    pub cursor_blink: bool,
    pub scrollback: usize,
}

impl Options {
    fn config(self) -> Config {
        Config {
            scrolling_history: self.scrollback,
            default_cursor_style: CursorStyle {
                shape: self.cursor_shape,
                blinking: self.cursor_blink,
            },
            osc52: Osc52::Disabled,
            ..Default::default()
        }
    }
}

pub struct Emulator {
    pub term: Term<Listener>,
    parser: Processor,
    /// alacritty ignores OSC 7, so a second parser watches for it.
    osc: Parser,
    pub cwd: Option<String>,
    options: Options,
    size: Arc<AtomicU32>,
}

struct Osc7<'a>(&'a mut Option<String>);

impl Perform for Osc7<'_> {
    fn osc_dispatch(&mut self, params: &[&[u8]], _bell: bool) {
        if params.len() > 1 && params[0] == b"7" {
            // A `;` in the path splits the parameters.
            let raw = String::from_utf8_lossy(&params[1..].join(&b';')).into_owned();
            if let Some(path) = parse_osc7_path(&raw) {
                *self.0 = Some(path);
            }
        }
    }
}

/// `parseOsc7Path` of `src/utils/syncUtils.ts`.
fn parse_osc7_path(raw: &str) -> Option<String> {
    let mut path = raw.trim();
    if let Some(rest) = path.strip_prefix("file://") {
        path = &rest[rest.find('/')?..];
    }
    path.starts_with('/')
        .then(|| percent_decode(path).unwrap_or_else(|| path.to_string()))
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::with_capacity(text.len());
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

impl Emulator {
    pub fn new(manager: SessionManager, session_id: &str, options: Options) -> Self {
        let size = Arc::new(AtomicU32::new(80 << 16 | 24));
        let listener = Listener {
            manager,
            session_id: session_id.to_string(),
            size: size.clone(),
        };
        let grid = GridSize { cols: 80, rows: 24 };
        Self {
            term: Term::new(options.config(), &grid, listener),
            parser: Processor::new(),
            osc: Parser::new(),
            cwd: None,
            options,
            size,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.flush_stale_sync();
        self.osc.advance(&mut Osc7(&mut self.cwd), bytes);
        self.parser.advance(&mut self.term, bytes);
    }

    /// Deadline of a synchronised update (mode 2026) that is holding output back.
    pub fn sync_deadline(&self) -> Option<Instant> {
        self.parser.sync_timeout().sync_timeout()
    }

    /// Shows what a program held back if it never finished its update.
    pub fn flush_stale_sync(&mut self) {
        if self.sync_deadline().is_some_and(|at| at <= Instant::now()) {
            self.parser.stop_sync(&mut self.term);
        }
    }

    pub fn set_options(&mut self, options: Options) {
        if self.options != options {
            self.options = options;
            self.term.set_options(options.config());
        }
    }

    /// True if the size changed.
    pub fn resize(&mut self, size: GridSize) -> bool {
        if self.term.columns() == size.cols && self.term.screen_lines() == size.rows {
            return false;
        }
        self.term.resize(size);
        self.size.store(
            (size.cols as u32) << 16 | size.rows as u32,
            Ordering::Relaxed,
        );
        true
    }

    /// Clear Buffer: drops the scrollback and everything but the cursor's line, now at the top.
    pub fn clear(&mut self) {
        let rows = self.term.screen_lines() as i32;
        let cursor = self.term.grid().cursor.point.line.0;
        let grid = self.term.grid_mut();
        if cursor > 0 {
            grid.scroll_up(&(Line(0)..Line(rows)), cursor as usize);
        }
        grid.clear_history();
        if rows > 1 {
            grid.reset_region(Line(1)..);
        }
        grid.cursor.point.line = Line(0);
        self.term.selection = None;
        // Marks the whole grid as changed.
        self.term
            .scroll_display(alacritty_terminal::grid::Scroll::Bottom);
    }

    /// Reset Terminal: the local half; the caller also tells the program.
    pub fn reset(&mut self) {
        self.parser = Processor::new();
        self.osc = Parser::new();
        self.parser.advance(&mut self.term, b"\x1bc");
    }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::index::{Column, Line};
    use alacritty_terminal::vte::ansi::CursorShape;
    use shellferry_core::session::SessionManager;

    use super::{parse_osc7_path, Emulator, Options};

    fn emulator() -> Emulator {
        let options = Options {
            cursor_shape: CursorShape::Block,
            cursor_blink: false,
            scrollback: 100,
        };
        Emulator::new(SessionManager::new(), "a", options)
    }

    #[test]
    fn osc7_paths() {
        assert_eq!(
            parse_osc7_path("file://host/a%20b").as_deref(),
            Some("/a b")
        );
        assert_eq!(parse_osc7_path("/tmp/100%").as_deref(), Some("/tmp/100%"));
        assert_eq!(parse_osc7_path("file://host"), None);
        assert_eq!(parse_osc7_path("relative"), None);
    }

    #[test]
    fn osc7_split_across_reads() {
        let mut emulator = emulator();
        emulator.feed(b"\x1b]7;file://host/var");
        emulator.feed(b"/log\x07");
        assert_eq!(emulator.cwd.as_deref(), Some("/var/log"));
    }

    #[test]
    fn clear_keeps_only_the_cursor_line() {
        let mut emulator = emulator();
        emulator.feed(b"one\r\ntwo\r\nprompt");
        emulator.clear();
        assert_eq!(emulator.term.grid()[Line(0)][Column(0)].c, 'p');
        assert_eq!(emulator.term.grid()[Line(1)][Column(0)].c, ' ');
        assert_eq!(emulator.term.grid().cursor.point.line, Line(0));
    }
}
