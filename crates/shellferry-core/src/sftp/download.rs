use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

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

    let mut local_file = File::create(local_path)
        .map_err(|e| format!("Failed to create local file '{}': {}", local_path.display(), e))?;

    copy_with_progress(
        &mut remote_file,
        &mut local_file,
        stat.size.unwrap_or(0),
        cancel_token,
        emit,
        (transfer_id, file_name),
        ("Remote", "Local"),
    )?;

    local_file.flush().ok();
    Ok(())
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

    let entries = match sftp.readdir(Path::new(remote_dir)) {
        Ok(entries) => entries,
        Err(e) => {
            let error = format!("Failed to read remote directory '{}': {}", remote_dir, e);
            return failures.record(sftp, cancel_token, error);
        }
    };

    for (child_path, child_stat) in entries {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }
        let child_name = child_path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        if child_name == "." || child_name == ".." || child_name.is_empty() {
            continue;
        }

        let remote_child = format!("{}/{}", remote_dir.trim_end_matches('/'), child_name);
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
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Write)?;
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    let remote_path_buf = remote_path.replace('\\', "/");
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
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Write)?;
    let remote_path_buf = remote_path.replace('\\', "/");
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
