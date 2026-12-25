//! Keeping the remote pane and the terminal in the same folder, in both directions.

use std::time::{Duration, Instant};

use gpui_kit::*;
use shellferry_core::ssh;

use super::pane::Load;
use super::{paths, FilesPane, Side};
use crate::common::state::Status;
use crate::common::{settings, state};

/// `SyncCoordinator` of the web app: the same folder is not passed on twice within 2 seconds,
/// so one direction does not set off the other.
#[derive(Default)]
pub(super) struct SyncGuard {
    last: Option<(String, String, Instant)>,
}

impl SyncGuard {
    fn should_sync(&mut self, session: &str, path: &str, now: Instant) -> bool {
        if path.is_empty() {
            return false;
        }
        let path = match path.trim_end_matches('/') {
            "" => "/",
            path => path,
        };
        if let Some((s, p, at)) = &self.last {
            if s == session && p == path && now.duration_since(*at) < Duration::from_secs(2) {
                return false;
            }
        }
        self.last = Some((session.into(), path.into(), now));
        true
    }
}

impl FilesPane {
    /// Sends the remote folder to the shell.
    pub(super) fn auto_cd(&mut self, cx: &mut Context<Self>) {
        let path = self.pane(Side::Remote).path.clone();
        let Some(session) = self.session.clone() else {
            return;
        };
        let listed = self.remote_paths.get(&session) == Some(&path);
        if !settings::get(cx).sftp_sync_to_terminal
            || !listed
            || self.synced_path.get(&session) == Some(&path)
        {
            return;
        }
        self.synced_path.insert(session.clone(), path.clone());
        if !self.guard.should_sync(&session, &path, Instant::now()) {
            return;
        }
        match paths::cd_command(&path) {
            Some(line) => {
                let _ = ssh::write_ssh(&state::core(cx).sessions, &session, line.as_bytes());
            }
            None => self.report(
                Side::Remote,
                "Folder not sent to the terminal: its name has a control character".into(),
                cx,
            ),
        }
    }

    /// Opens the folder the shell of the shown session has moved to.
    pub(super) fn follow_cwd(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, cwd)) = state::read(cx)
            .active_session()
            .filter(|s| s.status == Status::Connected && self.session.as_deref() == Some(s.id()))
            .and_then(|s| Some((s.id().to_string(), s.cwd.clone()?)))
        else {
            return;
        };
        // Only a move counts: other state changes must not pull the pane back.
        if self.seen_cwd.insert(id.clone(), cwd.clone()).as_ref() == Some(&cwd) {
            return;
        }
        if !settings::get(cx).sftp_sync_from_terminal
            || !self.guard.should_sync(&id, &cwd, Instant::now())
            || self.pane(Side::Remote).path == cwd
        {
            return;
        }
        self.followed = Some(self.load(Side::Remote, cwd, Load::Navigate, window, cx));
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::SyncGuard;

    #[test]
    fn the_same_folder_waits_two_seconds() {
        let mut guard = SyncGuard::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert!(guard.should_sync("a", "/srv", at(0)));
        assert!(!guard.should_sync("a", "/srv/", at(1999)));
        assert!(guard.should_sync("b", "/srv", at(1999)));
        assert!(guard.should_sync("b", "/", at(2000)));
        assert!(guard.should_sync("b", "/srv", at(2001)));
        assert!(guard.should_sync("b", "/srv", at(4001)));
        assert!(!guard.should_sync("b", "", at(9000)));
    }
}
