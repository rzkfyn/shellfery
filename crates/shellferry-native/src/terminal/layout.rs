//! What one frame of the grid needs: size, shaped rows and cursor.

use std::time::Instant;

use alacritty_terminal::vte::ansi::CursorShape;
use gpui_kit::*;

use super::emulator::GridSize;
use super::paint::{self, Frame, Metrics};
use super::pane::TerminalPane;
use super::screen;
use super::sessions;
use crate::common::events;
use crate::common::{settings, state, theme};

impl TerminalPane {
    /// Lays the grid out in `bounds` and shapes what changed.
    pub fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Frame> {
        let settings = settings::get(cx);
        let preset = theme::current(cx);
        if self.family.0 != settings.font_family {
            let installed = window.text_system().all_font_names();
            self.family = (
                settings.font_family.clone(),
                paint::pick_family(&settings.font_family, &installed),
            );
        }
        let metrics = Metrics::new(
            &self.family.1,
            settings.font_size,
            settings.line_height,
            window,
        );
        let options = sessions::options(settings);
        sessions::set_theme(preset.id);
        self.bounds = bounds;
        self.height.set(bounds.size.height);
        self.metrics = Some(metrics.clone());

        // Before reading the grid, so output arriving from here on asks for another frame.
        if let Some(id) = &state::read(cx).active {
            events::output_drawn(id, cx);
        }
        let emulator = self.emulator(cx)?;
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let (cols, rows) = paint::grid_size(bounds.size, &metrics);
        let (mut snap, resized, deadline) = {
            let mut emulator = emulator.lock();
            emulator.set_options(options);
            let resized = emulator.resize(GridSize { cols, rows });
            emulator.flush_stale_sync();
            self.blinking = emulator.term.cursor_style().blinking;
            let matches = self.find.open.then_some(&self.find.matches);
            let snap = screen::snapshot(
                &emulator.term,
                &preset.terminal,
                matches,
                self.link.as_ref(),
            );
            (snap, resized, emulator.sync_deadline())
        };
        if resized {
            self.schedule_resize(cx);
            // The lines were wrapped again.
            self.refresh_find(false, cx);
        }
        // A held-back update sends no further event, so come back for it.
        self.sync_flush = deadline.map(|at| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(at.saturating_duration_since(Instant::now()))
                    .await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
        });

        self.caret = snap.caret;
        if let Some(cursor) = &mut snap.cursor {
            if !focused {
                cursor.shape = CursorShape::HollowBlock;
            }
        }
        if self.blink_off && focused {
            snap.cursor = None;
        }
        let cursor_text = snap
            .cursor
            .filter(|c| c.shape == CursorShape::Block)
            .and_then(|c| {
                let segment = snap.rows.get(c.row)?.iter().find(|s| {
                    s.col <= c.col && c.col < s.col + s.text.chars().count().max(c.width)
                })?;
                let text = if segment.grid {
                    segment.text.chars().nth(c.col - segment.col)?.to_string()
                } else {
                    segment.text.clone()
                };
                let mut style = segment.style;
                style.fg = preset.terminal.background;
                Some(metrics.shape(text, style, segment.grid, window))
            });
        let marked = (!self.marked.is_empty()).then(|| {
            let style = screen::Style::underlined(preset.terminal.foreground);
            let text = self.marked.replace('\n', " ");
            (
                metrics.shape(text, style, false, window),
                preset.terminal.background,
            )
        });
        Some(Frame {
            rows: self.cache.shape(snap.rows, &metrics, window),
            backgrounds: snap.backgrounds,
            underlines: snap.underlines,
            cursor: snap.cursor,
            cursor_colour: preset.terminal.cursor,
            foreground: preset.terminal.foreground,
            cursor_text,
            marked,
            caret: snap.caret,
            metrics,
        })
    }
}
