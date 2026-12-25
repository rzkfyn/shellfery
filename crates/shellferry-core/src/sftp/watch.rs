//! Upload a locally edited copy whenever it is saved.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use super::ops::write_sftp_file;
use crate::local_fs::{self, PathAccessMode};
use crate::session::SessionManager;

const WATCH_INTERVAL: Duration = Duration::from_millis(800);

const WATCH_RETRY: Duration = Duration::from_secs(5);

/// How long a watcher outlives a missing session, so a reconnect does not drop it.
const WATCH_GRACE: Duration = Duration::from_secs(600);

/// Size and modification time; `None` while the file is missing (editors replace on save).
fn file_stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Upload `local_path` (may start with `~`) to `remote_path` whenever it is saved, until the
/// session stays closed. Returns once the watcher thread is running.
pub fn watch_remote_file(
    manager: SessionManager,
    session_id: String,
    remote_path: String,
    local_path: String,
    on_synced: impl Fn() + Send + 'static,
) -> Result<(), String> {
    let path = local_fs::validate_local_path(&local_path, PathAccessMode::Read)?;
    let key = (session_id.clone(), path.to_string_lossy().to_string());
    let watcher = manager.claim_watcher(&key);
    let mut synced = file_stamp(&path);

    thread::spawn(move || {
        let mut last_seen_session = Instant::now();
        // The changed stamp and for how many polls it has stayed the same.
        let mut pending: Option<((SystemTime, u64), u32)> = None;
        let mut retry_after = Instant::now();
        loop {
            thread::sleep(WATCH_INTERVAL);
            if !manager.owns_watcher(&key, watcher) {
                break;
            }
            if manager.get_session(&session_id).is_none() {
                if last_seen_session.elapsed() > WATCH_GRACE {
                    break;
                }
                continue;
            }
            last_seen_session = Instant::now();

            let current = file_stamp(&path);
            let Some(current) = current.filter(|c| Some(*c) != synced) else {
                pending = None;
                continue;
            };
            let polls = match pending {
                Some((stamp, polls)) if stamp == current => polls + 1,
                _ => {
                    retry_after = Instant::now();
                    1
                }
            };
            pending = Some((current, polls));
            // An editor may truncate before writing: wait until the file settles, and longer
            // before believing it is really empty.
            let needed = if current.1 == 0 { 4 } else { 2 };
            if polls < needed || Instant::now() < retry_after {
                continue;
            }
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            if file_stamp(&path) != Some(current) || bytes.len() as u64 != current.1 {
                continue;
            }
            // Only a successful upload marks the edit as done.
            match write_sftp_file(&manager, &session_id, &remote_path, &bytes) {
                Ok(()) => {
                    synced = Some(current);
                    on_synced();
                }
                Err(e) => {
                    eprintln!("[ShellFerry] auto-sync failed, will retry: {}", e);
                    retry_after = Instant::now() + WATCH_RETRY;
                }
            }
        }
        manager.release_watcher(&key, watcher);
    });
    Ok(())
}
