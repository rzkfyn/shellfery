//! Bookmarked folders, kept with the saved connection.

use gpui_kit::*;
use shellferry_core::models::FileEntry;
use shellferry_core::storage::ConnectionBookmark;

use super::dialogs::{self, Prompt};
use super::{paths, FilesPane, Side};
use crate::common::{connections, state};

impl FilesPane {
    pub(super) fn bookmark_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let local = self.pane(Side::Local).path.clone();
        let remote = self.pane(Side::Remote).path.clone();
        let named = |path: &str, fallback: &str| match paths::basename(path) {
            "" => fallback.to_string(),
            name => name.to_string(),
        };
        let name = format!("{} ↔ {}", named(&local, "Local"), named(&remote, "Remote"));
        self.ask_bookmark(
            "Bookmark Current Locations".into(),
            "Enter a display label for this bookmark pair:",
            name,
            Some(local),
            Some(remote),
            window,
            cx,
        );
    }

    pub(super) fn bookmark_folder(
        &mut self,
        side: Side,
        entry: FileEntry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (kind, local, remote) = match side {
            Side::Local => ("Local", Some(entry.path), None),
            Side::Remote => ("Remote", None, Some(entry.path)),
        };
        self.ask_bookmark(
            format!("Bookmark {kind} Folder"),
            "Enter a display label for this bookmark:",
            entry.name,
            local,
            remote,
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn ask_bookmark(
        &mut self,
        title: String,
        message: &str,
        name: String,
        local_path: Option<String>,
        remote_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.clone();
        let prompt = Prompt {
            title,
            message: Some(message.into()),
            input: Some((name, "")),
            confirm: "Save Bookmark",
            danger: false,
        };
        dialogs::prompt(prompt, window, cx, move |this, name, _, cx| {
            let bookmark = ConnectionBookmark {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                local_path: local_path.clone(),
                remote_path: remote_path.clone(),
            };
            if let Some(session) = &session {
                this.change_bookmarks(session, |list| list.push(bookmark.clone()), cx);
            }
            this.bookmarks_open = false;
            cx.notify();
        });
    }

    pub(super) fn remove_bookmark(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(session) = self.session.clone() {
            self.change_bookmarks(&session, |list| list.retain(|b| b.id != id), cx);
        }
    }

    /// Changes the session's list and, for a saved connection, the stored profile.
    fn change_bookmarks(
        &mut self,
        session: &str,
        change: impl Fn(&mut Vec<ConnectionBookmark>),
        cx: &mut Context<Self>,
    ) {
        let mut saved = None;
        state::update(cx, |state| {
            if let Some(s) = state.sessions.iter_mut().find(|s| s.id() == session) {
                change(&mut s.bookmarks);
                saved = s.saved_id.clone();
            }
        });
        let profile = saved.and_then(|id| connections::read(cx).get(&id).cloned());
        let Some(mut profile) = profile else { return };
        change(&mut profile.bookmarks);
        let view = cx.weak_entity();
        connections::save(profile, cx, move |result, cx| {
            if let Err(error) = result {
                let _ = view.update(cx, |this, cx| {
                    this.report(
                        Side::Remote,
                        format!("Failed to save bookmark: {error}"),
                        cx,
                    )
                });
            }
        });
    }
}
