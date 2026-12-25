//! Dragging files out of the window to the OS.
//!
//! GPUI can do this only on macOS and Wayland. Windows and macOS share the `drag`
//! crate here; Wayland uses GPUI (see `dnd.rs`); X11 has neither, so it is off.

use gpui_kit::*;

use super::dnd::DragFiles;
use super::FilesPane;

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
                let files = selected.into_iter().map(PathBuf::from).collect();
                return self.start_os_drag(drag, files, window, cx);
            }
            // The OS needs real files, so remote ones are downloaded first.
            let session = self.session.clone().unwrap_or_default();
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
                    match result {
                        // Released meanwhile: there is nothing left to hand over.
                        Ok(files) if cx.has_active_drag() => {
                            this.start_os_drag(drag, files, window, cx)
                        }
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
            drag: DragFiles,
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
            let side = drag.side;
            self.outbound = Some((drag, files.clone()));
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
                        |_, _| {},
                        drag::Options::default(),
                    );
                    let _ = view.update(cx, |this, cx| {
                        // macOS returns at once; its drop back onto us still needs this.
                        if cfg!(windows) {
                            this.outbound = None;
                        }
                        if let Err(error) = result {
                            this.report(side, format!("Failed to drag files: {error}"), cx);
                        }
                    });
                })
                .detach();
        }
    }
}
