//! The terminal view: state, the grid element and the context menu.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alacritty_terminal::index::Point as GridPoint;
use alacritty_terminal::term::TermMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::commands::Commands;
use super::find::Find;
use super::input::{
    self, BackTab, ClearBuffer, Copy, FindText, Paste, ResetTerminal, SelectAll, Tab,
};
use super::links::Link;
use super::paint::{Metrics, RowCache};
use super::scrollbar;
use super::sessions::{self, Shared, Terminals};
use crate::common::events::{self, AppEvent};
use crate::common::settings::ViewMode;
use crate::common::state::{self, Panel};
use crate::common::theme;
use crate::security;

/// Modes reset on the server by Reset Terminal, then the screen is redrawn.
const RESET_REMOTE: &[u8] = b"\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[0m\x0c";
/// How long the splitter must rest before the server hears the new size.
const RESIZE_DELAY: Duration = Duration::from_millis(30);

pub struct TerminalPane {
    pub focus: FocusHandle,
    pub find: Find,
    pub commands: Commands,
    pub metrics: Option<Metrics>,
    pub bounds: Bounds<Pixels>,
    pub marked: String,
    pub caret: (usize, usize),
    /// Set while the button is held to select; the task scrolls when the pointer is outside.
    pub selecting: Option<Task<()>>,
    pub keyboard_selection: Option<(GridPoint, GridPoint)>,
    /// (button, row, column) held down while the program takes the mouse.
    pub pressed: Option<(u8, usize, usize)>,
    pub hovered: (usize, usize),
    pub link: Option<Link>,
    pub last_paste: Option<(String, Instant)>,
    pub scroll_rest: f32,
    /// Height of the grid as last laid out, for the scrollbar.
    pub(super) height: Rc<Cell<Pixels>>,
    /// In the invisible half of the cursor blink.
    pub blink_off: bool,
    pub(super) blinking: bool,
    pub(super) cache: RowCache,
    /// (CSS font list, installed family picked from it)
    pub(super) family: (String, String),
    shown: Option<(String, ViewMode, bool)>,
    refocus: bool,
    resize: Option<Task<()>>,
    pub(super) sync_flush: Option<Task<()>>,
}

impl TerminalPane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        input::bind_keys(cx);
        let focus = cx.focus_handle().tab_stop(true);
        cx.default_global::<Terminals>().focus = Some(focus.clone());

        cx.subscribe(&events::hub(cx), |this, _, event: &AppEvent, cx| {
            let AppEvent::Output(id) = event else { return };
            let state = state::read(cx);
            let shown = Some(id) == state.active.as_ref()
                && state.view != ViewMode::Sftp
                && state.panel != Some(Panel::Security);
            if shown {
                this.refresh_find(false, cx);
                cx.notify();
            } else {
                // Nothing will draw it, so ask for the next event now.
                events::output_drawn(id, cx);
            }
            sessions::publish_cwd(cx);
        })
        .detach();
        cx.observe(&state::entity(cx), |this, _, cx| this.on_state(cx))
            .detach();

        // Ctrl+F and the zoom keys work anywhere in the window, as in the web app.
        let handle = window.window_handle();
        cx.observe_keystrokes(move |this, event, window, cx| {
            if window.window_handle() == handle {
                this.window_shortcut(event, window, cx);
            }
        })
        .detach();

        cx.on_focus(&focus, window, |this, _, cx| this.report_focus(true, cx))
            .detach();
        cx.on_blur(&focus, window, |this, _, cx| this.report_focus(false, cx))
            .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if this.focus.is_focused(window) {
                this.report_focus(window.is_window_active(), cx);
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(600))
                .await;
            let alive = this.update_in(cx, |this, window, cx| {
                let blinks =
                    this.blinking && this.focus.is_focused(window) && window.is_window_active();
                let off = blinks && !this.blink_off;
                if off != this.blink_off {
                    this.blink_off = off;
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();

        Self {
            focus,
            find: Find::new(window, cx),
            commands: Commands::new(window, cx),
            metrics: None,
            bounds: Bounds::default(),
            marked: String::new(),
            caret: (0, 0),
            selecting: None,
            keyboard_selection: None,
            pressed: None,
            hovered: (0, 0),
            link: None,
            last_paste: None,
            scroll_rest: 0.,
            height: Rc::default(),
            blink_off: false,
            blinking: false,
            cache: RowCache::default(),
            family: Default::default(),
            shown: None,
            refocus: false,
            resize: None,
            sync_flush: None,
        }
    }

    pub fn emulator(&self, cx: &App) -> Option<Shared> {
        sessions::emulator(state::read(cx).active.as_deref()?, cx)
    }

    fn on_state(&mut self, cx: &mut Context<Self>) {
        sessions::sync(cx);
        let state = state::read(cx);
        let covered = state.panel == Some(Panel::Security);
        let shown = state.active.clone().map(|id| (id, state.view, covered));
        if shown != self.shown {
            // Another tab or view: hand it the keyboard and forget the old one's state.
            if shown.as_ref().map(|s| &s.0) != self.shown.as_ref().map(|s| &s.0) {
                self.find.reset();
                self.commands.close();
                self.link = None;
                self.selecting = None;
                self.keyboard_selection = None;
                self.marked.clear();
            }
            self.shown = shown;
            self.refocus = true;
        }
        cx.notify();
    }

    fn report_focus(&mut self, focused: bool, cx: &mut Context<Self>) {
        if self.mode(cx).contains(TermMode::FOCUS_IN_OUT) {
            self.write(if focused { b"\x1b[I" } else { b"\x1b[O" }, cx);
        }
        self.blink_off = false;
        cx.notify();
    }

    fn clear_buffer(&mut self, cx: &mut Context<Self>) {
        if let Some(emulator) = self.emulator(cx) {
            emulator.lock().clear();
            self.refresh_find(false, cx);
            cx.notify();
        }
    }

    fn reset_terminal(&mut self, cx: &mut Context<Self>) {
        if let Some(emulator) = self.emulator(cx) {
            emulator.lock().reset();
            self.write(RESET_REMOTE, cx);
            cx.notify();
        }
    }

    /// Sends the size once it has stopped changing.
    pub(super) fn schedule_resize(&mut self, cx: &mut Context<Self>) {
        self.resize = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(RESIZE_DELAY).await;
            cx.update(sessions::sync);
        }));
    }

    fn grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let input = view.clone();
        canvas(
            move |bounds, window, cx| view.update(cx, |this, cx| this.prepare(bounds, window, cx)),
            move |bounds, frame, window, cx| {
                let focus = input.read(cx).focus.clone();
                window.handle_input(&focus, ElementInputHandler::new(bounds, input.clone()), cx);
                if let Some(frame) = frame {
                    frame.paint(bounds.origin, window, cx);
                }
            },
        )
        .size_full()
    }

    fn viewport(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        let has_selection = self.emulator(cx).is_some_and(|e| {
            e.lock()
                .term
                .selection
                .as_ref()
                .is_some_and(|s| !s.is_empty())
        });
        let screen = div()
            .id("terminal-screen")
            .size_full()
            .py_1()
            .pl_1()
            // The scrollbar's lane.
            .pr(scrollbar::WIDTH)
            .bg(rgb(theme::current(cx).terminal.background))
            .map(|d| {
                if self.link.is_some() {
                    d.cursor_pointer()
                } else {
                    d.cursor_text()
                }
            })
            .key_context(format!("Terminal keymap={}", input::preset(cx).name()).as_str())
            .track_focus(&self.focus)
            // Bound as actions so the window's focus navigation does not take them.
            .on_action(cx.listener(|this, _: &Tab, _, cx| this.send(b"\t", cx)))
            .on_action(cx.listener(|this, _: &BackTab, _, cx| this.send(b"\x1b[Z", cx)))
            .on_action(cx.listener(|this, _: &Copy, _, cx| {
                this.copy(cx);
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste_clipboard(cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &FindText, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &ClearBuffer, _, cx| this.clear_buffer(cx)))
            .on_action(cx.listener(|this, _: &ResetTerminal, _, cx| this.reset_terminal(cx)))
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(self.grid(cx))
            .context_menu(move |menu, _, _| {
                menu.action_context(focus.clone())
                    .menu_with_icon_and_disabled(
                        "Copy",
                        IconName::Copy,
                        Box::new(Copy),
                        !has_selection,
                    )
                    .menu_with_icon("Paste", IconName::Clipboard, Box::new(Paste))
                    .menu_with_icon("Select All", IconName::SquareCheckBig, Box::new(SelectAll))
                    .menu_with_icon("Find...", IconName::Search, Box::new(FindText))
                    .separator()
                    .menu_with_icon("Clear Buffer", IconName::Trash, Box::new(ClearBuffer))
                    .menu_with_icon(
                        "Reset Terminal",
                        IconName::RotateCcw,
                        Box::new(ResetTerminal),
                    )
            });
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(screen)
            .children(
                self.metrics
                    .as_ref()
                    .zip(self.emulator(cx).filter(scrollbar::needed))
                    .map(|(metrics, emulator)| {
                        let colour = theme::current(cx).terminal.foreground;
                        scrollbar::scrollbar(emulator, metrics.line, self.height.clone(), colour)
                    }),
            )
            .when(self.find.open, |d| d.child(self.find_bar(cx)))
    }
}

impl Render for TerminalPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Never from behind a dialog or the app lock: what is typed there would run on the server.
        // It stays pending, and closing them draws the window again.
        if self.refocus
            && !window.has_active_dialog(cx)
            && !window.has_active_sheet(cx)
            && !security::is_locked(cx)
        {
            self.refocus = false;
            window.focus(&self.focus, cx);
        }
        let root = div().size_full().flex().flex_col();
        if state::read(cx).active_session().is_none() {
            return root
                .items_center()
                .justify_center()
                .gap_1()
                .bg(rgb(theme::current(cx).ui.surface))
                .child("No Active Terminal Session")
                .child(
                    div()
                        .text_color(rgb(theme::current(cx).ui.text_muted))
                        .child("Connect to an SSH host to open an interactive PTY shell."),
                );
        }
        root.overflow_hidden()
            .child(self.bar(window, cx))
            .child(self.viewport(cx))
    }
}
