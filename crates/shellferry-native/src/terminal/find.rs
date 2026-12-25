//! Find in terminal: the floating bar and the state of the background search.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::index::Point;
use alacritty_terminal::term::search::Match;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Selectable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::pane::TerminalPane;
use super::search::{self, FindOptions, Text};
use crate::common::{jobs, theme};

/// Between searches that only follow new output.
const FOLLOW_DELAY: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct Matches {
    pub list: Vec<Match>,
    pub current: usize,
}

impl Matches {
    /// `Some(true)` inside the current match, `Some(false)` inside another.
    pub fn at(&self, point: Point) -> Option<bool> {
        // Matches do not overlap and are in buffer order.
        let index = self.list.partition_point(|m| *m.end() < point);
        let found = self.list.get(index)?;
        (*found.start() <= point).then_some(index == self.current)
    }
}

pub struct Find {
    pub input: Entity<InputState>,
    pub open: bool,
    options: FindOptions,
    pub matches: Matches,
    invalid: bool,
    /// Bumped when what is searched for changes; an older search stops and is dropped.
    generation: Arc<AtomicU64>,
    /// One search at a time, so there is never more than one copy of the buffer.
    running: bool,
    /// Asked for while one was running; the flag is `jump`.
    queued: Option<bool>,
}

impl Find {
    pub fn new(window: &mut Window, cx: &mut Context<TerminalPane>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find in terminal..."));
        cx.subscribe(&input, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => this.refresh_find(true, cx),
            InputEvent::PressEnter { shift, .. } => this.step_find(if *shift { -1 } else { 1 }, cx),
            _ => {}
        })
        .detach();
        Self {
            input,
            open: false,
            options: FindOptions::default(),
            matches: Matches::default(),
            invalid: false,
            generation: Arc::default(),
            running: false,
            queued: None,
        }
    }

    /// Forgets the results; a search still running is dropped when it ends.
    pub fn reset(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.queued = None;
        self.open = false;
        self.matches = Matches::default();
    }
}

impl TerminalPane {
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .emulator(cx)
            .and_then(|e| e.lock().term.selection_to_string())
            .filter(|s| !s.is_empty() && !s.contains('\n'));
        let opening = !self.find.open;
        self.find.open = true;
        self.find.input.update(cx, |input, cx| {
            if let Some(text) = selected {
                input.set_value(text, window, cx);
            } else if opening {
                input.set_value("", window, cx);
            }
            input.focus(window, cx);
        });
        // After focusing, so the whole query is replaced by typing.
        window.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx);
        self.refresh_find(true, cx);
    }

    pub fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find.reset();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Searches again in the background. `jump` means the query changed: it also picks a match
    /// and scrolls to it. Without it the results only follow the output.
    pub fn refresh_find(&mut self, jump: bool, cx: &mut Context<Self>) {
        let find = &mut self.find;
        if !find.open {
            return;
        }
        if jump {
            find.generation.fetch_add(1, Ordering::Relaxed);
        }
        if find.running {
            find.queued = Some(jump || find.queued == Some(true));
        } else {
            self.start_find(jump, cx);
        }
    }

    fn start_find(&mut self, jump: bool, cx: &mut Context<Self>) {
        let query = self.find.input.read(cx).value();
        let options = self.find.options;
        let pattern = (!query.is_empty()).then(|| search::pattern(&query, options));
        self.find.invalid = matches!(pattern, Some(None));
        let (Some(Some(regex)), Some(emulator)) = (pattern, self.emulator(cx)) else {
            self.find.matches = Matches::default();
            cx.notify();
            return;
        };
        self.find.running = true;
        let latest = self.find.generation.clone();
        let generation = latest.load(Ordering::Relaxed);
        let job = jobs::blocking(move || {
            if !jump {
                std::thread::sleep(FOLLOW_DELAY);
            }
            let stale = || latest.load(Ordering::Relaxed) != generation;
            if stale() {
                return None;
            }
            // Locked only while copying; the search runs on the copy.
            let text = Text::new(&emulator.lock().term);
            let found = search::search(&text, &regex, options.word, stale)?;
            Some((found, text.history))
        });
        cx.spawn(async move |this, cx| {
            let found = job.await.flatten();
            let _ = this.update(cx, |this, cx| {
                this.find.running = false;
                let current = this.find.generation.load(Ordering::Relaxed) == generation;
                if let Some((found, history)) = found.filter(|_| current && this.find.open) {
                    this.show_matches(found, history, jump, cx);
                }
                if let Some(jump) = this.find.queued.take() {
                    this.start_find(jump, cx);
                }
            });
        })
        .detach();
    }

    /// `history` is the scrollback size the matches were found at.
    fn show_matches(
        &mut self,
        mut found: Vec<Match>,
        history: usize,
        jump: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(emulator) = self.emulator(cx) else {
            return;
        };
        let mut emulator = emulator.lock();
        // Output since the copy moved the lines up. At the scrollback limit this cannot be seen,
        // and the search queued by that output corrects it.
        let moved = emulator.term.history_size() as i32 - history as i32;
        for m in &mut found {
            let shift = |p: &Point| Point::new(p.line - moved, p.column);
            *m = shift(m.start())..=shift(m.end());
        }
        let matches = &mut self.find.matches;
        matches.list = found;
        if jump {
            let from = emulator
                .term
                .selection
                .as_ref()
                .and_then(|s| s.to_range(&emulator.term))
                .map(|range| range.start);
            matches.current = from
                .and_then(|from| matches.list.iter().position(|m| *m.start() >= from))
                .unwrap_or(0);
            if let Some(found) = matches.list.get(matches.current) {
                emulator.term.scroll_to_point(*found.start());
            }
        }
        matches.current = matches.current.min(matches.list.len().saturating_sub(1));
        cx.notify();
    }

    fn step_find(&mut self, by: isize, cx: &mut Context<Self>) {
        let len = self.find.matches.list.len();
        let Some(emulator) = self.emulator(cx).filter(|_| len > 0) else {
            return;
        };
        let current = &mut self.find.matches.current;
        *current = (*current as isize + by).rem_euclid(len as isize) as usize;
        let start = *self.find.matches.list[*current].start();
        emulator.lock().term.scroll_to_point(start);
        cx.notify();
    }

    fn toggle_find(&mut self, change: fn(&mut FindOptions), cx: &mut Context<Self>) {
        change(&mut self.find.options);
        self.refresh_find(true, cx);
    }

    pub fn find_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let find = &self.find;
        let empty = find.input.read(cx).value().is_empty();
        let count = if find.invalid {
            "Invalid regex".to_string()
        } else if find.matches.list.is_empty() {
            "0/0".to_string()
        } else {
            format!("{}/{}", find.matches.current + 1, find.matches.list.len())
        };
        let toggle = |id: &'static str,
                      label: &'static str,
                      name: &'static str,
                      on: bool,
                      change: fn(&mut FindOptions)| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .selected(on)
                .tooltip(name)
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_find(change, cx)))
        };
        let separator = || div().w(px(1.)).h(px(14.)).bg(rgb(ui.line));
        let options = find.options;
        div()
            .id("find-bar")
            .absolute()
            .top_2()
            .right_4()
            .occlude()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if find.invalid { ui.danger } else { ui.line }))
            .bg(rgb(ui.surface_subtle))
            .shadow_lg()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_find(window, cx);
                    cx.stop_propagation();
                }
            }))
            // Escape is an action inside the input.
            .on_action(
                cx.listener(|this, _: &gpui_kit::component::input::Escape, window, cx| {
                    this.close_find(window, cx)
                }),
            )
            .child(
                div().w(px(220.)).child(
                    Input::new(&find.input)
                        .xsmall()
                        .aria_label("Find in terminal")
                        .when(!empty, |input| {
                            input.suffix(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(if find.invalid {
                                        ui.danger
                                    } else {
                                        ui.text_muted
                                    }))
                                    .child(count),
                            )
                        }),
                ),
            )
            .child(
                Button::new("find-prev")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronUp)
                    .tooltip("Previous Match (Shift+Enter)")
                    .on_click(cx.listener(|this, _, _, cx| this.step_find(-1, cx))),
            )
            .child(
                Button::new("find-next")
                    .ghost()
                    .xsmall()
                    .icon(IconName::ChevronDown)
                    .tooltip("Next Match (Enter)")
                    .on_click(cx.listener(|this, _, _, cx| this.step_find(1, cx))),
            )
            .child(separator())
            .child(toggle(
                "find-case",
                "Aa",
                "Match Case (Aa)",
                options.case,
                |o| o.case = !o.case,
            ))
            .child(toggle(
                "find-word",
                "\\b",
                "Match Whole Word (\\b)",
                options.word,
                |o| o.word = !o.word,
            ))
            .child(toggle(
                "find-regex",
                ".*",
                "Use Regular Expression (.*)",
                options.regex,
                |o| o.regex = !o.regex,
            ))
            .child(separator())
            .child(
                Button::new("find-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::X)
                    .tooltip("Close Search (Escape)")
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            )
    }
}
