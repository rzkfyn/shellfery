//! Dragging files out of the window to the OS.
//!
//! GPUI can do this only on macOS and Wayland. Windows and macOS share the `drag`
//! crate here; Wayland uses GPUI (see `dnd.rs`); X11 has neither, so it is off.

use gpui_kit::*;

use super::dnd::DragFiles;
use super::FilesPane;

#[cfg(any(windows, target_os = "macos"))]
pub(in crate::files) use native::Outbound;

#[cfg(not(any(windows, target_os = "macos")))]
impl FilesPane {
    pub(super) fn drag_outside(
        &mut self,
        _: &DragMoveEvent<DragFiles>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod native {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, WindowHandle as RawHandle,
    };

    use super::*;
    use crate::common::{jobs, state};
    use crate::files::paths::CacheKind;
    use crate::files::{cache, Side};

    const ICON: &[u8] = include_bytes!("../../../../src-tauri/icons/drag-icon.png");

    struct Handle(RawWindowHandle);

    impl HasWindowHandle for Handle {
        fn window_handle(&self) -> Result<RawHandle<'_>, HandleError> {
            // SAFETY: taken from the window just before; the app has only this window
            // and it cannot close while the drag loop holds the mouse.
            Ok(unsafe { RawHandle::borrow_raw(self.0) })
        }
    }

    /// What was handed to the OS, so a drop back onto the window is a pane-to-pane one.
    pub(in crate::files) struct Outbound {
        pub side: Side,
        /// The paths in the pane they were dragged from.
        pub sources: Vec<String>,
        files: Vec<PathBuf>,
        ended: Arc<AtomicBool>,
    }

    impl Outbound {
        pub fn is_ours(&self, dropped: &[PathBuf]) -> bool {
            !self.ended.load(Ordering::Relaxed) && self.files == dropped
        }
    }

    impl FilesPane {
        /// Hands the drag to the OS once the pointer leaves the window.
        pub(in crate::files) fn drag_outside(
            &mut self,
            event: &DragMoveEvent<DragFiles>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let area = Bounds {
                origin: Point::default(),
                size: window.viewport_size(),
            };
            if area.contains(&event.event.position) || self.fetching_drag {
                return;
            }
            let drag = event.drag(cx).clone();
            let side = drag.side;
            let selected: Vec<String> = self.dragged(&drag).into_iter().map(|e| e.path).collect();
            if side == Side::Local {
                let files = selected.iter().map(PathBuf::from).collect();
                let selected_sources = selected;
                return self.start_os_drag(side, selected_sources, files, window, cx);
            }
            // The OS needs real files, so remote ones are downloaded first.
            let asked = self.session.clone();
            let session = asked.clone().unwrap_or_default();
            let sources = selected.clone();
            let label = self.drag_label.clone();
            let core = state::core(cx);
            self.fetching_drag = true;
            jobs::run(
                window,
                cx,
                move || {
                    selected
                        .iter()
                        .map(|path| cache::fetch(&core.sessions, &session, path, CacheKind::Export))
                        .collect::<Result<Vec<_>, _>>()
                },
                move |this, result, window, cx| {
                    this.fetching_drag = false;
                    if this.session != asked {
                        return;
                    }
                    // Released meanwhile: there is nothing left to hand over.
                    let held = cx.has_active_drag() && label.and_then(|l| l.upgrade()).is_some();
                    match result {
                        Ok(files) if held => this.start_os_drag(side, sources, files, window, cx),
                        Ok(_) => {}
                        Err(error) => {
                            this.report(side, format!("Failed to drag files: {error}"), cx)
                        }
                    }
                },
            );
        }

        fn start_os_drag(
            &mut self,
            side: Side,
            sources: Vec<String>,
            files: Vec<PathBuf>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) {
            let Ok(raw) = HasWindowHandle::window_handle(window).map(|h| h.as_raw()) else {
                return;
            };
            if files.is_empty() {
                return;
            }
            let ended = Arc::new(AtomicBool::new(false));
            self.outbound = Some(Outbound {
                side,
                sources,
                files: files.clone(),
                ended: ended.clone(),
            });
            cx.stop_active_drag(window);
            let view = cx.weak_entity();
            // The Windows drag loop blocks and calls back into the app, so it must
            // run while nothing borrows it.
            window
                .spawn(cx, async move |cx| {
                    let result = drag::start_drag(
                        &Handle(raw),
                        drag::DragItem::Files(files),
                        drag::Image::Raw(ICON.to_vec()),
                        // macOS returns at once and reports the end here.
                        move |_, _| ended.store(true, Ordering::Relaxed),
                        drag::Options::default(),
                    );
                    let _ = view.update(cx, |this, cx| {
                        if let Err(error) = result {
                            this.report(side, format!("Failed to drag files: {error}"), cx);
                        }
                    });
                })
                .detach();
        }
    }
}
