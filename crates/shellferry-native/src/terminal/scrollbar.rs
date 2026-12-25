//! The scrollbar of the scrollback, drawn by gpui-kit's `Scrollbar` over the grid's own state.

use std::cell::Cell;
use std::rc::Rc;

use alacritty_terminal::grid::{Dimensions, Scroll};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarMode};
use gpui_kit::*;

use super::sessions::Shared;

/// As wide as the web app's scrollbar, plus a pixel on each side.
pub const WIDTH: Pixels = px(8.);
const THUMB: Pixels = px(6.);

#[derive(Clone)]
struct Scrollback {
    emulator: Shared,
    line: Pixels,
    /// Height of the grid, known only once it has been laid out.
    height: Rc<Cell<Pixels>>,
}

/// Lines above the bottom for a scrollbar offset, which is 0 at the top and negative below.
fn display_offset(offset: Pixels, line: Pixels, history: usize) -> usize {
    let from_top = (-offset / line).round().max(0.) as usize;
    history.saturating_sub(from_top)
}

impl ScrollbarHandle for Scrollback {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        // Unused: the scrollbar takes its own layout bounds.
        Bounds::default()
    }

    fn offset(&self) -> Point<Pixels> {
        let emulator = self.emulator.lock();
        let above = emulator.term.history_size() - emulator.term.grid().display_offset();
        point(px(0.), -(self.line * above as f32))
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        let term = &mut self.emulator.lock().term;
        let target = display_offset(offset.y, self.line, term.history_size());
        let by = target as i32 - term.grid().display_offset() as i32;
        term.scroll_display(Scroll::Delta(by));
    }

    fn content_size(&self) -> Size<Pixels> {
        let history = self.emulator.lock().term.history_size();
        size(px(0.), self.height.get() + self.line * history as f32)
    }
}

/// Whether there is anything to scroll.
pub fn needed(emulator: &Shared) -> bool {
    emulator.lock().term.history_size() > 0
}

/// `colour` is the terminal's foreground, so it follows
/// light and dark themes.
pub fn scrollbar(
    emulator: Shared,
    line: Pixels,
    height: Rc<Cell<Pixels>>,
    colour: u32,
) -> impl IntoElement {
    let handle = Scrollback {
        emulator,
        line,
        height,
    };
    let thumb = move |alpha: f32| Hsla::from(rgb(colour)).opacity(alpha);
    div()
        .absolute()
        .top_1()
        .bottom_1()
        .right_0()
        .w(WIDTH)
        .child(
            Scrollbar::vertical(&handle)
                .id("terminal-scrollbar")
                .mode(ScrollbarMode::Always)
                .viewport_from_layout()
                .styles(|styles| {
                    styles
                        .track(|t| t.bg(transparent_black()).width(WIDTH))
                        .track_hover(|t| t.bg(transparent_black()).width(WIDTH))
                        .track_active(|t| t.bg(transparent_black()).width(WIDTH))
                        .thumb(|t| t.bg(thumb(0.2)).width(THUMB).inset(px(1.)))
                        .thumb_hover(|t| t.bg(thumb(0.35)).width(THUMB).inset(px(1.)))
                        .thumb_active(|t| t.bg(thumb(0.45)).width(THUMB).inset(px(1.)))
                }),
        )
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::display_offset;

    #[test]
    fn thumb_position_to_scrollback_lines() {
        let line = px(16.);
        assert_eq!(display_offset(px(0.), line, 100), 100);
        assert_eq!(display_offset(px(-1600.), line, 100), 0);
        assert_eq!(display_offset(px(-24.), line, 100), 98);
        assert_eq!(display_offset(px(-9999.), line, 100), 0);
    }
}
