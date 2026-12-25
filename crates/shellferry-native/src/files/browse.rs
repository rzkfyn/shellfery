//! Listing folders. Every answer carries its request number, so a slow one never replaces a
//! newer folder or another host's.

use gpui_kit::*;
use shellferry_core::{local_fs, sftp, ssh};

use super::pane::{Load, PAGE};
use super::{paths, FilesPane, Side};
use crate::common::{jobs, settings, state};

impl FilesPane {
    pub(super) fn load(
        &mut self,
        side: Side,
        path: String,
        load: Load,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.clone().unwrap_or_default();
        if side == Side::Remote && session.is_empty() {
            return;
        }
        let pane = self.pane_mut(side);
        let offset = if load == Load::More {
            pane.entries.len()
        } else {
            0
        };
        // A refresh keeps what was already scrolled into view.
        let limit = if load == Load::Stay && path == pane.path {
            pane.entries.len().max(PAGE)
        } else {
            PAGE
        };
        let request = pane.begin();
        let core = state::core(cx);
        cx.notify();
        jobs::run(
            window,
            cx,
            move || match side {
                Side::Local => local_fs::read_local_dir(&path, offset, limit),
                Side::Remote => sftp::list_sftp_dir(&core.sessions, &session, &path, offset, limit),
            },
            move |this, result, window, cx| {
                let before = this.pane(side).path.clone();
                if !this.pane_mut(side).finish(request, load, result) {
                    return;
                }
                let pane = this.pane(side);
                if pane.error.is_none() && pane.path != before {
                    this.entered(side, window, cx);
                }
                cx.notify();
            },
        );
    }

    /// A different folder is now shown.
    fn entered(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.pane(side).path.clone();
        let search = self.ui(side).search.clone();
        search.update(cx, |input, cx| input.set_value("", window, cx));
        self.ui_mut(side).search_open = false;
        self.ui(side).scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.show_path(side, window, cx);
        self.trees[side as usize].update(cx, |tree, cx| tree.set_current(&path, window, cx));
        if side == Side::Remote {
            if let Some(session) = &self.session {
                self.remote_paths.insert(session.clone(), path);
            }
            self.auto_cd(cx);
        }
    }

    pub(super) fn auto_cd(&mut self, cx: &mut Context<Self>) {
        let path = self.pane(Side::Remote).path.clone();
        let Some(session) = &self.session else { return };
        let listed = self.remote_paths.get(session) == Some(&path);
        if !settings::get(cx).sftp_sync_to_terminal || !listed || self.synced_path == path {
            return;
        }
        let _ = ssh::write_ssh(
            &state::core(cx).sessions,
            session,
            paths::cd_command(&path).as_bytes(),
        );
        self.synced_path = path;
    }

    pub(super) fn show_path(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let path = match self.pane(side).path.as_str() {
            "." => String::new(),
            path => path.to_string(),
        };
        let input = self.ui(side).path.clone();
        input.update(cx, |input, cx| input.set_value(path, window, cx));
    }

    /// Enter or leaving the path field.
    pub(super) fn commit_path(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.ui(side).path.read(cx).value().trim().to_string();
        if !typed.is_empty() && typed != self.pane(side).path {
            self.load(side, typed, Load::Navigate, window, cx);
        } else {
            self.show_path(side, window, cx);
        }
    }

    pub(super) fn open_folder(
        &mut self,
        side: Side,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.load(side, path, Load::Navigate, window, cx);
    }

    pub(super) fn refresh(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.pane(side).path.clone();
        if !path.is_empty() {
            self.load(side, path, Load::Stay, window, cx);
        }
    }

    pub(super) fn go_history(
        &mut self,
        side: Side,
        step: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.pane_mut(side).go(step) {
            self.load(side, path, Load::Stay, window, cx);
        }
    }

    pub(super) fn go_up(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = paths::parent(&self.pane(side).path) {
            self.load(side, path, Load::Navigate, window, cx);
        }
    }

    pub(super) fn load_more(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.pane(side);
        if pane.has_more && !pane.loading {
            let path = pane.path.clone();
            self.load(side, path, Load::More, window, cx);
        }
    }
}
