//! Drag and drop: between the panes, onto folders, from the OS and out to it.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::local_fs;
use shellferry_core::models::FileEntry;

use super::{paths, select, FilesPane, Side};
use crate::common::{jobs, theme};

/// A row being dragged. The selection is read at drop time.
#[derive(Clone)]
pub(super) struct DragFiles {
    pub(super) side: Side,
    path: String,
    label: SharedString,
}

impl DragFiles {
    pub fn new(side: Side, path: String) -> Self {
        Self {
            side,
            path,
            label: SharedString::default(),
        }
    }
}

impl Render for DragFiles {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = theme::current(cx).ui;
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(ui.accent))
            .bg(rgb(ui.surface))
            .text_color(rgb(ui.text))
            .text_size(px(12.))
            .child(self.label.clone())
    }
}

impl FilesPane {
    /// The dragged row, or the whole selection if it is part of it.
    pub(super) fn dragged(&self, drag: &DragFiles) -> Vec<FileEntry> {
        self.pane(drag.side).targets(&drag.path)
    }

    /// Makes a row draggable, and a folder row a drop target.
    pub(super) fn draggable(
        &self,
        row: Stateful<Div>,
        side: Side,
        drag: DragFiles,
        entry: &FileEntry,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ui = theme::current(cx).ui;
        let view = cx.entity();
        let folder = entry.is_dir.then(|| entry.path.clone());
        let row = row
            .on_drag(drag, move |drag, _, _, cx| {
                let names: Vec<String> = view
                    .read(cx)
                    .dragged(drag)
                    .into_iter()
                    .map(|e| e.name)
                    .collect();
                let mut drag = drag.clone();
                drag.label = select::summarize(&names).into();
                let label = cx.new(|_| drag);
                #[cfg(any(windows, target_os = "macos"))]
                view.update(cx, |this, _| this.drag_label = Some(label.downgrade()));
                label
            })
            .when_some(folder.clone(), |row, folder| {
                let target = folder.clone();
                row.drag_over::<DragFiles>(move |style, drag, _, _| {
                    if drag.side == side {
                        style
                    } else {
                        style.bg(rgba((ui.accent << 8) | 0x40))
                    }
                })
                .drag_over::<ExternalPaths>(move |style, _, _, _| {
                    style.bg(rgba((ui.accent << 8) | 0x40))
                })
                .on_drop(cx.listener(move |this, drag: &DragFiles, window, cx| {
                    this.drop_files(side, Some(folder.clone()), drag, window, cx)
                }))
                .on_drop(cx.listener(
                    move |this, files: &ExternalPaths, window, cx| {
                        this.drop_external(side, Some(target.clone()), files, window, cx)
                    },
                ))
            });
        self.wayland_drag_out(row, side, cx)
    }

    /// GPUI hands local files to a Wayland compositor itself.
    #[cfg(target_os = "linux")]
    fn wayland_drag_out(
        &self,
        row: Stateful<Div>,
        side: Side,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if side != Side::Local {
            return row;
        }
        let view = cx.entity();
        row.external_drag_payload(move |drag: &DragFiles, _, cx| {
            let entries = view.read(cx).dragged(drag);
            Some(ExternalDragPayload::Files(FileDragPaths::new(
                entries.into_iter().map(|e| (e.path.into(), e.is_dir)),
            )))
        })
    }

    #[cfg(not(target_os = "linux"))]
    fn wayland_drag_out(
        &self,
        row: Stateful<Div>,
        _: Side,
        _: &mut Context<Self>,
    ) -> Stateful<Div> {
        row
    }

    /// Dropped from the other pane, onto `folder` or the pane itself.
    pub(super) fn drop_files(
        &mut self,
        side: Side,
        folder: Option<String>,
        drag: &DragFiles,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if drag.side != side {
            let sources = self.dragged(drag).into_iter().map(|e| e.path).collect();
            self.transfer(side == Side::Remote, sources, folder, window, cx);
        }
    }

    /// Files from the OS: uploaded on the remote side, copied on the local one.
    pub(super) fn drop_external(
        &mut self,
        side: Side,
        folder: Option<String>,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Our own drag, come back over the window.
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(out) = self.outbound.take().filter(|o| o.is_ours(files.paths())) {
            if out.side != side {
                self.transfer(side == Side::Remote, out.sources, folder, window, cx);
            }
            return;
        }
        let sources: Vec<String> = files
            .paths()
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect();
        if side == Side::Remote {
            return self.transfer(true, sources, folder, window, cx);
        }
        let folder = folder.unwrap_or_else(|| self.pane(Side::Local).path.clone());
        if folder.is_empty() {
            return;
        }
        jobs::run(
            window,
            cx,
            move || {
                let failures: Vec<String> = sources
                    .iter()
                    .filter_map(|source| {
                        let dest = paths::join_local(&folder, paths::basename(source));
                        // Dropped where it already is.
                        if dest == *source || *source == folder {
                            return None;
                        }
                        local_fs::copy_local_item(source, &dest)
                            .err()
                            .map(|e| format!("{} ({e})", paths::basename(source)))
                    })
                    .collect();
                failures
            },
            |this, failures, window, cx| {
                this.refresh(Side::Local, window, cx);
                if !failures.is_empty() {
                    let error = format!("Failed to copy: {}", select::summarize(&failures));
                    this.report(Side::Local, error, cx);
                }
            },
        );
    }
}
