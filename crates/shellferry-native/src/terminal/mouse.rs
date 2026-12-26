//! Selection, links, scrolling and mouse reporting.

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Point as GridPoint, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{viewport_to_point, TermMode};
use gpui_kit::*;

use super::keys::{self, MouseCoding};
use super::links;
use super::paint::cell_at;
use super::pane::TerminalPane;
use crate::common::settings;

/// The pointer in grid terms.
#[derive(Clone, Copy)]
struct Hit {
    row: usize,
    col: usize,
    point: GridPoint,
    side: Side,
}

fn reports(mode: TermMode, modifiers: Modifiers) -> bool {
    // Shift always selects locally, as in xterm.
    mode.intersects(TermMode::MOUSE_MODE) && !modifiers.shift
}

fn coding(mode: TermMode) -> MouseCoding {
    if mode.contains(TermMode::SGR_MOUSE) {
        MouseCoding::Sgr
    } else if mode.contains(TermMode::UTF8_MOUSE) {
        MouseCoding::Utf8
    } else {
        MouseCoding::Normal
    }
}

fn modifier_bits(m: Modifiers) -> u8 {
    4 * m.shift as u8 + 8 * m.alt as u8 + 16 * m.control as u8
}

impl TerminalPane {
    fn hit(&self, position: Point<Pixels>, cx: &App) -> Option<Hit> {
        let metrics = self.metrics.as_ref()?;
        let emulator = self.emulator(cx)?;
        let emulator = emulator.lock();
        let (row, col, left) = cell_at(&emulator.term, position - self.bounds.origin, metrics);
        let offset = emulator.term.grid().display_offset();
        Some(Hit {
            row,
            col,
            point: viewport_to_point(
                offset,
                alacritty_terminal::index::Point::new(row, Column(col)),
            ),
            side: if left { Side::Left } else { Side::Right },
        })
    }

    fn report(&self, button: u8, release: bool, hit: Hit, mode: TermMode, cx: &App) {
        if let Some(bytes) = keys::mouse(coding(mode), button, release, hit.col, hit.row) {
            self.write(&bytes, cx);
        }
    }

    pub fn on_mouse_down(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let Some(hit) = self.hit(e.position, cx) else {
            return;
        };
        let mode = self.mode(cx);
        let button = match e.button {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            // The right button opens the context menu, and middle-click never pastes.
            _ => return,
        };
        if reports(mode, e.modifiers) {
            self.pressed = Some((button, hit.row, hit.col));
            self.report(button + modifier_bits(e.modifiers), false, hit, mode, cx);
            return;
        }
        if button != 0 {
            return;
        }
        let Some(emulator) = self.emulator(cx) else {
            return;
        };
        let kind = match e.click_count {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ => SelectionType::Simple,
        };
        emulator.lock().term.selection = Some(Selection::new(kind, hit.point, hit.side));
        self.keyboard_selection = None;
        self.selecting = true;
        cx.notify();
    }

    pub fn on_mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(hit) = self.hit(e.position, cx) else {
            return;
        };
        let mode = self.mode(cx);
        if let Some((button, row, col)) = self.pressed {
            if (row, col) != (hit.row, hit.col)
                && mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION)
            {
                self.pressed = Some((button, hit.row, hit.col));
                self.report(button + keys::MOTION, false, hit, mode, cx);
            }
            return;
        }
        if self.selecting && e.pressed_button == Some(MouseButton::Left) {
            if let Some(emulator) = self.emulator(cx) {
                if let Some(s) = emulator.lock().term.selection.as_mut() {
                    s.update(hit.point, hit.side);
                }
                cx.notify();
            }
            return;
        }
        if reports(mode, e.modifiers)
            && mode.contains(TermMode::MOUSE_MOTION)
            && self.hovered != (hit.row, hit.col)
        {
            self.report(keys::RELEASE + keys::MOTION, false, hit, mode, cx);
        }
        self.hovered = (hit.row, hit.col);
        let link = self
            .emulator(cx)
            .filter(|_| !reports(mode, e.modifiers) && self.bounds.contains(&e.position))
            .and_then(|emulator| links::link_at(&emulator.lock().term, hit.point));
        if link != self.link {
            self.link = link;
            cx.notify();
        }
    }

    pub fn on_mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((button, row, col)) = self.pressed.take() {
            let mode = self.mode(cx);
            let hit = self.hit(e.position, cx).unwrap_or(Hit {
                row,
                col,
                point: GridPoint::default(),
                side: Side::Left,
            });
            self.report(button + modifier_bits(e.modifiers), true, hit, mode, cx);
        }
        if !std::mem::take(&mut self.selecting) {
            return;
        }
        let selected = self.emulator(cx).is_some_and(|emu| {
            emu.lock()
                .term
                .selection
                .as_ref()
                .is_some_and(|s| !s.is_empty())
        });
        if selected {
            if settings::get(cx).copy_on_select {
                self.copy(cx);
            }
            return;
        }
        // A plain click leaves an empty selection behind; drop it.
        if let Some(emulator) = self.emulator(cx) {
            emulator.lock().term.selection = None;
        }
        if let Some(link) = &self.link {
            if self
                .hit(e.position, cx)
                .is_some_and(|h| link.contains(h.point))
            {
                cx.open_url(&link.url);
            }
        }
    }

    pub fn on_scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.metrics.as_ref().map(|m| m.line) else {
            return;
        };
        let delta = f32::from(e.delta.pixel_delta(line).y) + self.scroll_rest;
        let lines = (delta / f32::from(line)) as i32;
        self.scroll_rest = delta - lines as f32 * f32::from(line);
        if lines == 0 {
            return;
        }
        let mode = self.mode(cx);
        if reports(mode, e.modifiers) {
            if let Some(hit) = self.hit(e.position, cx) {
                let button = if lines > 0 {
                    keys::WHEEL_UP
                } else {
                    keys::WHEEL_DOWN
                };
                for _ in 0..lines.unsigned_abs() {
                    self.report(button + modifier_bits(e.modifiers), false, hit, mode, cx);
                }
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // Full-screen programs have no scrollback: send arrows, as xterm does.
            let key = if lines > 0 { "up" } else { "down" };
            let app = mode.contains(TermMode::APP_CURSOR);
            if let Some(arrow) = keys::encode(key, false, false, false, app) {
                self.write(&arrow.repeat(lines.unsigned_abs() as usize), cx);
            }
        } else if let Some(emulator) = self.emulator(cx) {
            let term = &mut emulator.lock().term;
            let before = term.grid().display_offset();
            term.scroll_display(Scroll::Delta(lines));
            if term.grid().display_offset() != before {
                cx.notify();
            }
        }
    }
}
