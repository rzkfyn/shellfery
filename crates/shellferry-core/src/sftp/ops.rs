//! Rename, delete, create, permissions and small file read/write.

use std::io::{Read, Write};
use std::path::Path;

use ssh2::{FileStat, OpenFlags, OpenType};

use crate::session::SessionManager;

fn remove_remote_dir_recursive(sftp: &ssh2::Sftp, remote_dir: &str) -> Result<(), String> {
    let path = Path::new(remote_dir);
    let entries = sftp
        .readdir(path)
        .map_err(|e| format!("Failed to read remote directory '{}': {}", remote_dir, e))?;

    for (child_path, stat) in entries {
        let name = child_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if name == "." || name == ".." {
            continue;
        }

        // On Windows a backslash inside a remote name would become a separator below and
        // delete something else.
        let raw = child_path.to_string_lossy();
        let raw_name = raw.strip_prefix(remote_dir).unwrap_or(&name);
        let raw_name = raw_name.strip_prefix(['/', '\\']).unwrap_or(raw_name);
        if cfg!(windows) && raw_name.contains('\\') {
            return Err(format!("Cannot safely delete '{}': name contains a backslash", raw));
        }

        let child_str = raw.replace('\\', "/");
        if stat.is_dir() {
            remove_remote_dir_recursive(sftp, &child_str)?;
        } else {
            sftp.unlink(Path::new(&child_str))
                .map_err(|e| format!("Failed to delete remote file '{}': {}", child_str, e))?;
        }
    }

    sftp.rmdir(path)
        .map_err(|e| format!("Failed to delete remote directory '{}': {}", remote_dir, e))?;
    Ok(())
}

pub fn rename_sftp_path(
    manager: &SessionManager,
    session_id: &str,
    old_path: &str,
    new_path: &str,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean_old = old_path.replace('\\', "/");
    let clean_new = new_path.replace('\\', "/");
    sftp.rename(Path::new(&clean_old), Path::new(&clean_new), None)
        .map_err(|e| format!("Failed to rename '{}' to '{}': {}", clean_old, clean_new, e))
}

pub fn remove_sftp_path(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
    is_dir: bool,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    if is_dir {
        remove_remote_dir_recursive(&sftp, &clean)
    } else {
        sftp.unlink(Path::new(&clean))
            .map_err(|e| format!("Failed to delete remote file '{}': {}", clean, e))
    }
}

pub fn mkdir_sftp(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    sftp.mkdir(Path::new(&clean), 0o755)
        .map_err(|e| format!("Failed to create remote directory '{}': {}", clean, e))
}

pub fn touch_sftp(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    let target = Path::new(&clean);
    // EXCLUSIVE: "new file" must never truncate an existing one.
    let _file = sftp
        .open_mode(target, OpenFlags::WRITE | OpenFlags::EXCLUSIVE, 0o644, OpenType::File)
        .map_err(|e| {
            if sftp.lstat(target).is_ok() {
                format!("File already exists: '{}'", clean)
            } else {
                format!("Failed to create remote file '{}': {}", clean, e)
            }
        })?;
    Ok(())
}

pub fn chmod_sftp(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
    mode: u32,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    let stat = FileStat {
        size: None,
        uid: None,
        gid: None,
        perm: Some(mode),
        atime: None,
        mtime: None,
    };
    sftp.setstat(Path::new(&clean), stat)
        .map_err(|e| format!("Failed to change permissions for '{}': {}", clean, e))
}

pub fn read_sftp_text_file(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
    max_bytes: usize,
) -> Result<String, String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    let mut remote_file = sftp
        .open(Path::new(&clean))
        .map_err(|e| format!("Failed to open remote file '{}': {}", clean, e))?;

    let stat = remote_file
        .stat()
        .map_err(|e| format!("Failed to stat remote file '{}': {}", path, e))?;

    if let Some(sz) = stat.size {
        if sz > max_bytes as u64 {
            return Err(format!(
                "File size ({} bytes) exceeds maximum editor limit ({} bytes)",
                sz, max_bytes
            ));
        }
    }

    let mut buffer = Vec::new();
    let mut chunk = [0u8; 16384];
    let mut total_read = 0;

    loop {
        let n = remote_file
            .read(&mut chunk)
            .map_err(|e| format!("Failed reading remote file '{}': {}", path, e))?;
        if n == 0 {
            break;
        }
        total_read += n;
        if total_read > max_bytes {
            return Err(format!(
                "File exceeds maximum allowable size ({} bytes)",
                max_bytes
            ));
        }
        buffer.extend_from_slice(&chunk[..n]);
    }

    String::from_utf8(buffer)
        .map_err(|_| "File appears to be binary (non UTF-8 content)".to_string())
}

pub fn write_sftp_text_file(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
    content: &str,
) -> Result<(), String> {
    write_sftp_file(manager, session_id, path, content.as_bytes())
}

pub(super) fn write_sftp_file(
    manager: &SessionManager,
    session_id: &str,
    path: &str,
    content: &[u8],
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;
    let sftp_arc = session
        .sftp
        .as_ref()
        .ok_or_else(|| "SFTP subsystem is not available".to_string())?;
    let sftp = sftp_arc.lock();

    let clean = path.replace('\\', "/");
    let mut remote_file = sftp
        .create(Path::new(&clean))
        .map_err(|e| format!("Failed to open remote file for writing '{}': {}", clean, e))?;

    remote_file
        .write_all(content)
        .map_err(|e| format!("Failed to write to remote file '{}': {}", clean, e))?;

    Ok(())
}
