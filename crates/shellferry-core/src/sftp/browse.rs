//! Listing, stat and remote path handling.

use std::path::Path;

use ssh2::ErrorCode;

use crate::models::{FileEntry, FileStatInfo, PaginatedEntries};
use crate::session::SessionManager;

/// Normalizes a remote path into a clean POSIX path, resolving '.' and relative paths via SFTP realpath.
/// Fails only when the connection does, so that callers do not wait for a second timeout.
pub fn normalize_remote_path(sftp: &ssh2::Sftp, remote_path: &str) -> Result<String, String> {
    let clean = remote_path.replace('\\', "/");
    let target = if clean.is_empty() || clean == "." {
        Path::new(".")
    } else {
        Path::new(&clean)
    };

    let resolved = match sftp.realpath(target) {
        Ok(p) => p.to_string_lossy().replace('\\', "/"),
        Err(e) if matches!(e.code(), ErrorCode::Session(_)) => {
            return Err(format!("Failed to resolve remote path '{}': {}", clean, e))
        }
        Err(_) if clean.is_empty() || clean == "." => "/".to_string(),
        Err(_) => clean,
    };

    Ok(if resolved.is_empty() || resolved == "." {
        "/".to_string()
    } else {
        resolved
    })
}

pub fn list_sftp_dir(
    manager: &SessionManager,
    session_id: &str,
    remote_path: &str,
    offset: usize,
    limit: usize,
) -> Result<PaginatedEntries, String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| {
            session
                .sftp_error
                .as_deref()
                .map(|err| format!("SFTP unavailable: {}", err))
                .unwrap_or_else(|| "SFTP subsystem is not available for this host".to_string())
        })?;

    let sftp = sftp_arc.lock();

    let resolved_dir = normalize_remote_path(&sftp, remote_path)?;
    let path_to_read = Path::new(&resolved_dir);

    let dir_entries = sftp
        .readdir(path_to_read)
        .map_err(|e| format!("Failed to read remote directory '{}': {}", resolved_dir, e))?;

    let mut entries: Vec<FileEntry> = Vec::new();

    for (path_buf, stat) in dir_entries {
        let name = path_buf
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path_buf.to_string_lossy().to_string());

        // Skip current and parent relative directories
        if name == "." || name == ".." {
            continue;
        }

        let is_dir = stat.is_dir();
        // FileStat in ssh2 doesn't have is_symlink(), permissions type check can be used:
        let is_symlink = stat.perm.map(|p| (p & 0o170000) == 0o120000).unwrap_or(false);
        let size = stat.size.unwrap_or(0);
        let modified = stat.mtime;
        let permissions = stat.perm;

        // Build clean POSIX path for each entry
        let entry_path = if resolved_dir == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", resolved_dir.trim_end_matches('/'), name)
        };

        entries.push(FileEntry {
            name,
            path: entry_path,
            size,
            is_dir,
            is_symlink,
            modified,
            permissions,
        });
    }

    // Sort: directories first, then alphabetical
    entries.sort_by(|a, b| {
        match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });

    let total = entries.len();
    let paged: Vec<FileEntry> = entries
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect();

    let has_more = offset + paged.len() < total;

    Ok(PaginatedEntries {
        path: resolved_dir,
        entries: paged,
        total,
        offset,
        limit,
        has_more,
    })
}

pub fn stat_sftp_path(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
) -> Result<FileStatInfo, String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    let p = Path::new(&clean);
    match sftp.stat(p) {
        Ok(stat) => Ok(FileStatInfo {
            exists: true,
            size: stat.size.unwrap_or(0),
            modified: stat.mtime,
            is_dir: stat.is_dir(),
        }),
        Err(e) if matches!(e.code(), ErrorCode::Session(_)) => {
            Err(format!("Failed to stat remote path '{}': {}", clean, e))
        }
        Err(_) => Ok(FileStatInfo {
            exists: false,
            size: 0,
            modified: None,
            is_dir: false,
        }),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_clean_remote_path_normalization() {
        let windows_style = r"\var\www\html\sub";
        assert_eq!(windows_style.replace('\\', "/"), "/var/www/html/sub");

        let mixed_style = r"/var/www\html/assets\img";
        assert_eq!(mixed_style.replace('\\', "/"), "/var/www/html/assets/img");
    }
}
