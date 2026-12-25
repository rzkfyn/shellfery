use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use super::names::{self, check_local_name, check_local_target, remote_path as posix};
use super::transfer::{
    copy_with_progress, extract_filename, spawn_transfer, with_transfer_sftp, Emit, Failures,
    CANCELLED,
};
use crate::events::EventSink;
use crate::local_fs::{self, PathAccessMode};
use crate::session::SessionManager;

fn download_single_file(
    sftp: &ssh2::Sftp,
    remote_path: &str,
    local_path: &Path,
    cancel_token: &AtomicBool,
    emit: &Emit,
    transfer_id: &str,
    file_name: &str,
) -> Result<(), String> {
    local_fs::validate_local_path(local_path.to_str().unwrap_or_default(), PathAccessMode::Write)?;

    if let Some(parent) = local_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            format!("Failed to create local destination directory '{}': {}", parent.display(), e)
        })?;
    }

    let mut remote_file = sftp
        .open(Path::new(remote_path))
        .map_err(|e| format!("Failed to open remote file '{}': {}", remote_path, e))?;

    let stat = remote_file
        .stat()
        .map_err(|e| format!("Failed to stat remote file: {}", e))?;

    write_then_rename(local_path, |local_file| {
        copy_with_progress(
            &mut remote_file,
            local_file,
            stat.size.unwrap_or(0),
            cancel_token,
            emit,
            (transfer_id, file_name),
            ("Remote", "Local"),
        )
    })
}

/// A new empty file in the folder of `target`.
fn create_partial(target: &Path) -> std::io::Result<(PathBuf, File)> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    loop {
        let name = format!(
            ".shellferry-{}-{}.part",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = target.with_file_name(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
}

/// `target` changes only once `write` has finished; on any error it stays as it was.
fn write_then_rename(
    target: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let failed = |e| format!("Failed to create local file '{}': {}", target.display(), e);
    let (partial, mut file) = create_partial(target).map_err(failed)?;
    let written = write(&mut file).and_then(|()| file.flush().map_err(failed));
    // Windows cannot rename or remove an open file.
    drop(file);
    let done = written.and_then(|()| {
        #[cfg(unix)]
        if let Ok(old) = std::fs::metadata(target) {
            let _ = std::fs::set_permissions(&partial, old.permissions());
        }
        std::fs::rename(&partial, target).map_err(failed)
    });
    if done.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    done
}

/// `Err` aborts the whole transfer; per-item problems go into `failures`.
fn download_dir_recursive(
    sftp: &ssh2::Sftp,
    remote_dir: &str,
    local_dir: &Path,
    cancel_token: &AtomicBool,
    emit: &Emit,
    transfer_id: &str,
    failures: &mut Failures,
) -> Result<(), String> {
    if let Err(e) = std::fs::create_dir_all(local_dir) {
        let error = format!("Failed to create local directory '{}': {}", local_dir.display(), e);
        return failures.record(sftp, cancel_token, error);
    }

    let entries = match names::read_dir(sftp, remote_dir) {
        Ok(entries) => entries,
        Err(e) => {
            let error = format!("Failed to read remote directory '{}': {}", remote_dir, e);
            return failures.record(sftp, cancel_token, error);
        }
    };

    for (child_name, child_stat) in entries {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }
        // Checked before any local join: a server's "..\x" or "C:x" must not leave the folder.
        let checked = check_local_name(&child_name, cfg!(windows))
            .and_then(|()| posix(&names::child(remote_dir, &child_name)?));
        let remote_child = match checked {
            Ok(path) => path,
            Err(e) => {
                failures.add(e);
                continue;
            }
        };
        let local_child = local_dir.join(&child_name);

        if child_stat.is_dir() {
            download_dir_recursive(
                sftp,
                &remote_child,
                &local_child,
                cancel_token,
                emit,
                transfer_id,
                failures,
            )?;
        } else {
            // Symlinks are followed to files only: linked directories could loop.
            if child_stat.file_type().is_symlink()
                && !sftp.stat(Path::new(&remote_child)).is_ok_and(|s| s.is_file())
            {
                continue;
            }
            if let Err(e) = download_single_file(
                sftp,
                &remote_child,
                &local_child,
                cancel_token,
                emit,
                transfer_id,
                &child_name,
            ) {
                failures.record(sftp, cancel_token, e)?;
            }
        }
    }
    Ok(())
}

/// Synchronous Direct SFTP Download (Blocks until bytes are completely written to disk)
pub fn download_sftp_file_sync(
    manager: &SessionManager,
    session_id: &str,
    remote_path: &str,
    local_path: &str,
) -> Result<(), String> {
    check_local_target(local_path)?;
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Write)?;
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    let remote_path_buf = posix(remote_path)?;
    let local_clean = validated_local.to_string_lossy().to_string();
    let local_clean = local_clean.trim_start_matches(r"\\?\");
    let local_path_obj = Path::new(local_clean);

    with_transfer_sftp(&session, &AtomicBool::new(false), |sftp| {
        download_single_file(
            sftp,
            &remote_path_buf,
            local_path_obj,
            &AtomicBool::new(false),
            &|_| {},
            "",
            "",
        )
    })
}

/// Direct-to-Disk SFTP Download (Zero Binary in JavaScript)
pub fn download_sftp_file(
    events: EventSink,
    manager: &SessionManager,
    session_id: &str,
    remote_path: &str,
    local_path: &str,
    transfer_id: &str,
) -> Result<(), String> {
    check_local_target(local_path)?;
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Write)?;
    let remote_path_buf = posix(remote_path)?;
    let local_path_buf = validated_local.to_string_lossy().to_string();
    let id = transfer_id.to_string();

    spawn_transfer(
        events,
        manager,
        session_id,
        transfer_id,
        remote_path_buf.clone(),
        move |sftp, cancel_token, emit| {
            let local_path_obj = Path::new(local_path_buf.trim_start_matches(r"\\?\"));
            let is_remote_dir = sftp
                .stat(Path::new(&remote_path_buf))
                .is_ok_and(|s| s.is_dir());

            if is_remote_dir {
                let mut failures = Failures::default();
                download_dir_recursive(
                    sftp,
                    &remote_path_buf,
                    local_path_obj,
                    cancel_token,
                    emit,
                    &id,
                    &mut failures,
                )?;
                failures.into_result()
            } else {
                download_single_file(
                    sftp,
                    &remote_path_buf,
                    local_path_obj,
                    cancel_token,
                    emit,
                    &id,
                    &extract_filename(&remote_path_buf),
                )
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_changes_only_when_the_write_completes() {
        let dir = std::env::temp_dir().join(format!("shellferry-part-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("file.txt");
        std::fs::write(&target, "old").unwrap();

        let cancelled = write_then_rename(&target, |file| {
            file.write_all(b"ne").unwrap();
            Err(CANCELLED.to_string())
        });
        assert_eq!(cancelled.unwrap_err(), CANCELLED);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);

        write_then_rename(&target, |file| {
            file.write_all(b"new").map_err(|e| e.to_string())
        })
        .unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
