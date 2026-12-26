//! Local copies of remote files, in this app's own folder.

use std::path::PathBuf;

use shellferry_core::session::SessionManager;
use shellferry_core::{local_fs, paths, sftp};

use super::paths::{cache_file, CacheKind};

/// Downloads one remote file into the cache and returns where. Blocks.
pub fn fetch(
    sessions: &SessionManager,
    session: &str,
    remote: &str,
    kind: CacheKind,
) -> Result<PathBuf, String> {
    let root = paths::config_dir()?.join("remote-cache");
    let file = cache_file(&root, session, remote, kind)?;
    if let Some(dir) = file.parent() {
        local_fs::create_local_dir(&dir.to_string_lossy())?;
    }
    sftp::download_sftp_file_sync(sessions, session, remote, &file.to_string_lossy())?;
    Ok(file)
}
