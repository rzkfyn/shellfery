//! Owner: files (directory trees, file panes, transfers, bookmarks, file editor).

mod bookmarks;
mod browse;
mod cache;
mod conflict;
mod dialogs;
mod dnd;
mod drag_out;
mod editor;
mod format;
mod headers;
mod keys;
pub use keys::SHORTCUTS as FILE_SHORTCUTS;
mod menu;
mod ops;
mod pane;
mod pathbar;
mod paths;
mod plan;
mod queue;
mod rows;
mod select;
mod strip;
mod sync;
mod transfers;
mod tree;
mod view;

use std::collections::HashMap;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use crate::common::bus::Bus;
use crate::common::settings;
use crate::common::state::{self, Status};
use crate::common::theme;
use pane::{Load, Pane};
pub use transfers::active as active_transfers;
use transfers::Transfers;
use tree::Tree;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Local,
    Remote,
}

/// The widgets of one pane.
struct PaneUi {
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    search: Entity<InputState>,
    search_open: bool,
    path: Entity<InputState>,
    crumbs: bool,
    copied: bool,
    /// Measured, so that narrow panes hide columns and buttons.
    width: Pixels,
    /// Entry the context menu was opened on.
    menu_target: Option<String>,
    typed: (String, std::time::Instant),
}

impl PaneUi {
    fn new(side: Side, window: &mut Window, cx: &mut Context<FilesPane>) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Filter files by name... (Esc to dismiss)")
        });
        let placeholder = match side {
            Side::Local if cfg!(windows) => r"C:\local\path",
            Side::Local => "/local/path",
            Side::Remote => "/remote/path",
        };
        let path = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe_in(
            &search,
            window,
            move |this, input, event, window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    this.pane_mut(side).set_filter(text);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.open_first_match(side, window, cx),
                _ => {}
            },
        )
        .detach();
        cx.subscribe_in(&path, window, move |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_path(side, window, cx);
            }
        })
        .detach();
        Self {
            focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            search,
            search_open: false,
            path,
            crumbs: false,
            copied: false,
            width: px(0.),
            menu_target: None,
            typed: (String::new(), std::time::Instant::now()),
        }
    }
}

pub struct FilesPane {
    panes: [Pane; 2],
    ui: [PaneUi; 2],
    trees: [Entity<Tree>; 2],
    transfers: Entity<Transfers>,
    /// The session whose files the remote pane shows.
    session: Option<String>,
    remote_paths: HashMap<String, String>,
    /// The remote pane must be listed again (new host, or the connection was away).
    stale: bool,
    /// The folder each session's shell was last sent to, or came from.
    synced_path: HashMap<String, String>,
    guard: sync::SyncGuard,
    /// The shell folder of each session already looked at.
    seen_cwd: HashMap<String, String>,
    /// The listing asked for because the shell moved.
    followed: Option<u64>,
    bookmarks_open: bool,
    /// Pointer and column width when a column resize began.
    column_start: (Pixels, f32),
    /// The drag now running in the OS.
    #[cfg(any(windows, target_os = "macos"))]
    outbound: Option<drag_out::Outbound>,
    /// The label of the last row drag; it dies with that drag.
    #[cfg(any(windows, target_os = "macos"))]
    drag_label: Option<WeakEntity<dnd::DragFiles>>,
    /// Remote files are being downloaded to drag them out.
    #[cfg(any(windows, target_os = "macos"))]
    fetching_drag: bool,
    /// Sessions whose externally edited files were just uploaded.
    uploaded: Bus<String>,
}

impl FilesPane {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let trees = [Side::Local, Side::Remote].map(|side| {
            let tree = cx.new(|cx| Tree::new(side, window, cx));
            cx.subscribe_in(
                &tree,
                window,
                move |this, _, path: &tree::Open, window, cx| {
                    this.load(side, path.0.clone(), Load::Navigate, window, cx);
                },
            )
            .detach();
            tree
        });
        let transfers = cx.new(Transfers::new);
        cx.subscribe_in(
            &transfers,
            window,
            |this, _, done: &transfers::BatchDone, window, cx| this.batch_done(done, window, cx),
        )
        .detach();
        cx.observe_in(&state::entity(cx), window, |this, _, window, cx| {
            this.follow(window, cx)
        })
        .detach();
        let uploaded: Bus<String> = Bus::new();
        let incoming = uploaded.clone();
        cx.spawn_in(window, async move |this, cx| loop {
            let sessions = incoming.recv().await;
            let seen = this.update_in(cx, |this, window, cx| {
                if this.session.as_ref().is_some_and(|s| sessions.contains(s)) {
                    this.refresh(Side::Remote, window, cx);
                }
            });
            if seen.is_err() {
                break;
            }
        })
        .detach();

        let mut this = Self {
            panes: Default::default(),
            ui: [Side::Local, Side::Remote].map(|side| PaneUi::new(side, window, cx)),
            trees,
            transfers,
            session: None,
            remote_paths: HashMap::new(),
            stale: true,
            synced_path: HashMap::new(),
            guard: Default::default(),
            seen_cwd: HashMap::new(),
            followed: None,
            bookmarks_open: false,
            column_start: (px(0.), 0.),
            #[cfg(any(windows, target_os = "macos"))]
            outbound: None,
            #[cfg(any(windows, target_os = "macos"))]
            drag_label: None,
            #[cfg(any(windows, target_os = "macos"))]
            fetching_drag: false,
            uploaded,
        };
        this.follow(window, cx);
        this
    }

    fn pane(&self, side: Side) -> &Pane {
        &self.panes[side as usize]
    }

    fn pane_mut(&mut self, side: Side) -> &mut Pane {
        &mut self.panes[side as usize]
    }

    fn ui(&self, side: Side) -> &PaneUi {
        &self.ui[side as usize]
    }

    fn ui_mut(&mut self, side: Side) -> &mut PaneUi {
        &mut self.ui[side as usize]
    }

    fn report(&mut self, side: Side, error: String, cx: &mut Context<Self>) {
        self.pane_mut(side).op_error = Some(error);
        cx.notify();
    }

    fn column(&mut self, side: Side, cx: &mut Context<Self>) -> Div {
        let settings = settings::get(cx);
        let (trees, percent) = (
            settings.sftp_show_trees,
            match side {
                Side::Local => settings.sftp_local_tree_percent,
                Side::Remote => settings.sftp_remote_tree_percent,
            },
        );
        let column = div().flex().flex_col().h_full().min_w_0().overflow_hidden();
        if side == Side::Remote && self.session.is_none() {
            return column.child(view::offline(cx));
        }
        let column = column.on_drag_move(cx.listener(
            move |_, event: &DragMoveEvent<strip::TreeDrag>, _, cx| {
                let height = event.bounds.size.height;
                if event.drag(cx).0 != side || height <= px(0.) {
                    return;
                }
                let y = event.event.position.y - event.bounds.top();
                let percent = (y / height * 100.).clamp(15., 80.);
                settings::update(cx, |s| match side {
                    Side::Local => s.sftp_local_tree_percent = percent,
                    Side::Remote => s.sftp_remote_tree_percent = percent,
                });
            },
        ));
        let column = if trees {
            column
                .child(
                    div()
                        .flex_shrink_0()
                        .h(relative(percent / 100.))
                        .min_h(px(90.))
                        .overflow_hidden()
                        .child(self.trees[side as usize].clone()),
                )
                .child(strip::tree_splitter(side, cx))
        } else {
            column
        };
        column.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(120.))
                .overflow_hidden()
                .child(self.render_pane(side, cx)),
        )
    }
}

impl Render for FilesPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        let percent = settings::get(cx).sftp_split_percent;
        let local = self.column(Side::Local, cx);
        let remote = self.column(Side::Remote, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ui.surface))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .on_drag_move(cx.listener(
                        |_, event: &DragMoveEvent<strip::SplitDrag>, _, cx| {
                            let width = event.bounds.size.width;
                            if width <= px(0.) {
                                return;
                            }
                            let x = event.event.position.x - event.bounds.left();
                            let percent = (x / width * 100.).clamp(20., 80.);
                            settings::update(cx, |s| s.sftp_split_percent = percent);
                        },
                    ))
                    .on_drag_move(cx.listener(Self::drag_outside))
                    .child(local.w(relative(percent / 100.)).min_w(px(150.)))
                    .child(self.render_strip(cx))
                    .child(remote.flex_1().min_w(px(150.))),
            )
            .child(self.transfers.clone())
    }
}

impl FilesPane {
    /// Follows the active session: another host, or the same one coming back.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = state::read(cx);
        let shown = state.view != settings::ViewMode::Terminal;
        let active = state
            .active_session()
            .map(|s| (s.id().to_string(), s.status));
        cx.notify();

        let local = self.pane(Side::Local);
        if shown && local.path.is_empty() && !local.loading && local.error.is_none() {
            self.load(Side::Local, "~".into(), Load::Navigate, window, cx);
        }

        let id = active.as_ref().map(|(id, _)| id.clone());
        if id != self.session {
            let cached = id
                .as_ref()
                .and_then(|id| self.remote_paths.get(id))
                .cloned();
            self.session = id.clone();
            self.stale = true;
            self.pane_mut(Side::Remote)
                .reset(cached.unwrap_or_else(|| ".".into()));
            let search = self.ui(Side::Remote).search.clone();
            search.update(cx, |input, cx| input.set_value("", window, cx));
            self.ui_mut(Side::Remote).search_open = false;
            self.show_path(Side::Remote, window, cx);
            self.trees[Side::Remote as usize]
                .update(cx, |tree, cx| tree.set_session(id, window, cx));
        }
        match active {
            Some((_, Status::Connected)) if shown && self.stale => {
                self.stale = false;
                let path = self.pane(Side::Remote).path.clone();
                if path != "." {
                    // Back in a known folder: the listing does not count as a move, which is what
                    // fills the tree otherwise.
                    self.trees[Side::Remote as usize]
                        .update(cx, |tree, cx| tree.set_current(&path, window, cx));
                }
                self.load(Side::Remote, path, Load::Navigate, window, cx);
            }
            Some((_, status)) if status != Status::Connected => self.stale = true,
            _ => {}
        }
        if shown {
            self.follow_cwd(window, cx);
        }
    }
}
