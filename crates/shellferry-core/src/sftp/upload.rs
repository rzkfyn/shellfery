use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::names::remote_path as posix;
use super::transfer::{
    copy_with_progress, extract_filename, spawn_transfer, Emit, Failures, CANCELLED,
};
use crate::events::EventSink;
use crate::local_fs::{self, PathAccessMode};
use crate::session::SessionManager;

fn upload_single_file(
    sftp: &ssh2::Sftp,
    local_path: &Path,
    remote_path: &str,
    cancel_token: &AtomicBool,
    emit: &Emit,
    transfer_id: &str,
    file_name: &str,
) -> Result<(), String> {
    let mut local_file = File::open(local_path)
        .map_err(|e| format!("Failed to open local file '{}': {}", local_path.display(), e))?;

    let meta = local_file
        .metadata()
        .map_err(|e| format!("Failed to read metadata: {}", e))?;

    let mut remote_file = sftp
        .create(Path::new(remote_path))
        .map_err(|e| format!("Failed to create remote file '{}': {}", remote_path, e))?;

    copy_with_progress(
        &mut local_file,
        &mut remote_file,
        meta.len(),
        cancel_token,
        emit,
        (transfer_id, file_name),
        ("Local", "Remote"),
    )?;

    remote_file.flush().ok();
    Ok(())
}

/// `Err` aborts the whole transfer; per-item problems go into `failures`.
fn upload_dir_recursive(
    sftp: &ssh2::Sftp,
    local_dir: &Path,
    remote_dir: &str,
    cancel_token: &AtomicBool,
    emit: &Emit,
    transfer_id: &str,
    failures: &mut Failures,
) -> Result<(), String> {
    if let Err(e) = sftp.mkdir(Path::new(remote_dir), 0o755) {
        // Already existing is fine.
        if !sftp.stat(Path::new(remote_dir)).is_ok_and(|s| s.is_dir()) {
            let error = format!("Failed to create remote directory '{}': {}", remote_dir, e);
            return failures.record(sftp, cancel_token, error);
        }
    }

    let read_error =
        |e: std::io::Error| format!("Failed to read directory '{}': {}", local_dir.display(), e);
    let entries = match std::fs::read_dir(local_dir) {
        Ok(entries) => entries,
        Err(e) => return failures.record(sftp, cancel_token, read_error(e)),
    };

    for entry_res in entries {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }
        let (entry, file_type) = match entry_res.and_then(|e| e.file_type().map(|t| (e, t))) {
            Ok(found) => found,
            Err(e) => {
                failures.add(read_error(e));
                continue;
            }
        };
        // Skip symlinks to prevent traversal attacks
        if file_type.is_symlink() {
            continue;
        }
        let entry_path = entry.path();
        let child_name = entry.file_name().to_string_lossy().to_string();
        let remote_child = format!("{}/{}", remote_dir.trim_end_matches('/'), child_name);
        let remote_child = match posix(&remote_child) {
            Ok(path) => path,
            Err(e) => {
                failures.add(e);
                continue;
            }
        };

        if file_type.is_dir() {
            upload_dir_recursive(
                sftp,
                &entry_path,
                &remote_child,
                cancel_token,
                emit,
                transfer_id,
                failures,
            )?;
        } else if file_type.is_file() {
            if let Err(e) = upload_single_file(
                sftp,
                &entry_path,
                &remote_child,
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

/// Direct-to-Disk SFTP Upload (Zero Binary in JavaScript)
pub fn upload_sftp_file(
    events: EventSink,
    manager: &SessionManager,
    session_id: &str,
    local_path: &str,
    remote_path: &str,
    transfer_id: &str,
) -> Result<(), String> {
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Read)?;
    let local_path_buf = validated_local.to_string_lossy().to_string();
    let remote_path_buf = posix(remote_path)?;
    let id = transfer_id.to_string();

    spawn_transfer(
        events,
        manager,
        session_id,
        transfer_id,
        local_path_buf.clone(),
        move |sftp, cancel_token, emit| {
            let local_path_obj = Path::new(local_path_buf.trim_start_matches(r"\\?\"));

            if local_path_obj.is_dir() {
                let mut failures = Failures::default();
                upload_dir_recursive(
                    sftp,
                    local_path_obj,
                    &remote_path_buf,
                    cancel_token,
                    emit,
                    &id,
                    &mut failures,
                )?;
                failures.into_result()
            } else {
                upload_single_file(
                    sftp,
                    local_path_obj,
                    &remote_path_buf,
                    cancel_token,
                    emit,
                    &id,
                    &extract_filename(&local_path_buf),
                )
            }
        },
    )
}
