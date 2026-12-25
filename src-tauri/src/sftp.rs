use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use ssh2::{ErrorCode, FileStat, OpenFlags, OpenType};
use tauri::{AppHandle, Emitter, Runtime};

use crate::local_fs::{self, PathAccessMode};
use crate::models::{FileEntry, FileStatInfo, PaginatedEntries, TransferProgress, TransferStatus};
use crate::session::{ActiveSession, SessionManager};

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

fn extract_filename(path: &str) -> String {
    let cleaned = path.trim_start_matches(r"\\?\");
    cleaned
        .split(|c| c == '/' || c == '\\')
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or(cleaned)
        .to_string()
}

/// SFTP channels that transfers may hold at once per session. OpenSSH allows 10 per connection.
const MAX_TRANSFER_CHANNELS: usize = 4;
const CANCELLED: &str = "Transfer cancelled by user";

type Emit<'a> = dyn Fn(TransferProgress) + 'a;

struct ChannelSlot<'a>(&'a ActiveSession);

impl Drop for ChannelSlot<'_> {
    fn drop(&mut self) {
        self.0.transfer_channels.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Run `run` on an SFTP channel of its own, so browsing and other transfers keep moving.
/// Waits for a free slot. If the server refuses another channel, the browse channel is shared.
///
/// Using one channel without its lock would be unsound: libssh2 can return from a write with a
/// request half sent, and another request on that channel would land in the middle of it.
fn with_transfer_sftp<T>(
    session: &ActiveSession,
    cancel_token: &AtomicBool,
    run: impl FnOnce(&ssh2::Sftp) -> Result<T, String>,
) -> Result<T, String> {
    let not_ready = || "SFTP subsystem not initialized".to_string();
    let sftp_session = session.sftp_session.as_ref().ok_or_else(not_ready)?;
    let shared = session.sftp.as_ref().ok_or_else(not_ready)?;

    loop {
        if cancel_token.load(Ordering::SeqCst) || session.torn_down.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }
        let claimed = session.transfer_channels.fetch_update(
            Ordering::SeqCst,
            Ordering::SeqCst,
            |n| (n < MAX_TRANSFER_CHANNELS).then_some(n + 1),
        );
        if claimed.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _slot = ChannelSlot(session);

    let own = sftp_session.lock().sftp();
    match own {
        Ok(sftp) => run(&sftp),
        Err(e) => {
            eprintln!("[ShellFerry] no extra SFTP channel, sharing the browse channel: {}", e);
            run(&shared.lock())
        }
    }
}

/// Individual failures inside a directory transfer. The walk continues past them.
#[derive(Default)]
struct Failures {
    count: usize,
    first: Option<String>,
}

impl Failures {
    fn add(&mut self, error: String) {
        self.count += 1;
        self.first.get_or_insert(error);
    }

    /// Records a failure, but stops the whole transfer on cancel or a lost connection.
    fn record(
        &mut self,
        sftp: &ssh2::Sftp,
        cancel_token: &AtomicBool,
        error: String,
    ) -> Result<(), String> {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }
        let lost = matches!(
            sftp.stat(Path::new(".")),
            Err(e) if matches!(e.code(), ErrorCode::Session(_))
        );
        if lost {
            return Err(error);
        }
        self.add(error);
        Ok(())
    }

    fn into_result(self) -> Result<(), String> {
        match self.first {
            None => Ok(()),
            Some(first) => Err(format!("{} item(s) failed. First error: {}", self.count, first)),
        }
    }
}

fn progress(
    transfer_id: &str,
    file_name: &str,
    bytes_transferred: u64,
    total_bytes: u64,
    status: TransferStatus,
) -> TransferProgress {
    TransferProgress {
        transfer_id: transfer_id.to_string(),
        file_name: file_name.to_string(),
        bytes_transferred,
        total_bytes,
        percentage: if total_bytes > 0 {
            (bytes_transferred as f32 / total_bytes as f32) * 100.0
        } else {
            0.0
        },
        status,
        error: None,
    }
}

/// Copy `from` to `to`, reporting each whole percent.
fn copy_with_progress(
    from: &mut dyn Read,
    to: &mut dyn Write,
    total_bytes: u64,
    cancel_token: &AtomicBool,
    emit: &Emit,
    (transfer_id, file_name): (&str, &str),
    sides: (&str, &str),
) -> Result<(), String> {
    let mut buffer = [0u8; 131072]; // 128 KB buffer
    let mut bytes_transferred: u64 = 0;
    let mut last_percent_reported = -1;

    loop {
        if cancel_token.load(Ordering::SeqCst) {
            return Err(CANCELLED.to_string());
        }

        let n = from
            .read(&mut buffer)
            .map_err(|e| format!("{} read error: {}", sides.0, e))?;

        if n == 0 {
            return Ok(());
        }

        to.write_all(&buffer[..n])
            .map_err(|e| format!("{} write error: {}", sides.1, e))?;

        bytes_transferred += n as u64;

        let update = progress(
            transfer_id,
            file_name,
            bytes_transferred,
            total_bytes,
            TransferStatus::Transferring,
        );
        let current_percent_int = update.percentage as i32;
        if current_percent_int != last_percent_reported || bytes_transferred == total_bytes {
            last_percent_reported = current_percent_int;
            emit(update);
        }
    }
}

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

/// Run a transfer on its own thread and report exactly one final status.
fn spawn_transfer<R: Runtime>(
    app: AppHandle<R>,
    manager: &SessionManager,
    session_id: &str,
    transfer_id: &str,
    source_path: String,
    run: impl FnOnce(&ssh2::Sftp, &AtomicBool, &Emit) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    let cancel_token = manager.register_transfer(session_id, transfer_id.to_string());
    let transfer_id = transfer_id.to_string();
    let manager = manager.clone();

    thread::spawn(move || {
        let event_name = format!("transfer:progress:{}", transfer_id);
        let file_name = extract_filename(&source_path);
        let last = RefCell::new((file_name.clone(), 0, 0));
        let emit = |update: TransferProgress| {
            *last.borrow_mut() =
                (update.file_name.clone(), update.bytes_transferred, update.total_bytes);
            let _ = app.emit(&event_name, update);
        };

        let result = with_transfer_sftp(&session, &cancel_token, |sftp| {
            run(sftp, &cancel_token, &emit)
        });

        let update = match result {
            Ok(()) => TransferProgress {
                percentage: 100.0,
                ..progress(&transfer_id, &file_name, 0, 0, TransferStatus::Completed)
            },
            Err(_) if cancel_token.load(Ordering::SeqCst) => {
                let (name, bytes, total) = last.borrow().clone();
                progress(&transfer_id, &name, bytes, total, TransferStatus::Cancelled)
            }
            Err(error) => TransferProgress {
                error: Some(error),
                ..progress(&transfer_id, &source_path, 0, 0, TransferStatus::Failed)
            },
        };
        let _ = app.emit(&event_name, update);

        manager.remove_transfer(&transfer_id);
    });

    Ok(())
}

/// Direct-to-Disk SFTP Download (Zero Binary in JavaScript)
pub fn download_sftp_file<R: Runtime>(
    app: AppHandle<R>,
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
        app,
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

/// Direct-to-Disk SFTP Upload (Zero Binary in JavaScript)
pub fn upload_sftp_file<R: Runtime>(
    app: AppHandle<R>,
    manager: &SessionManager,
    session_id: &str,
    local_path: &str,
    remote_path: &str,
    transfer_id: &str,
) -> Result<(), String> {
    let validated_local = local_fs::validate_local_path(local_path, PathAccessMode::Read)?;
    let local_path_buf = validated_local.to_string_lossy().to_string();
    let remote_path_buf = remote_path.replace('\\', "/");
    let id = transfer_id.to_string();

    spawn_transfer(
        app,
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

fn write_sftp_file(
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_failures_are_summarised() {
        assert!(Failures::default().into_result().is_ok());
        let mut failures = Failures::default();
        failures.add("first".into());
        failures.add("second".into());
        assert_eq!(
            failures.into_result().unwrap_err(),
            "2 item(s) failed. First error: first"
        );
    }

    #[test]
    fn test_extract_filename_windows() {
        assert_eq!(extract_filename(r"C:\Users\tester\file.txt"), "file.txt");
        assert_eq!(extract_filename(r"\\?\C:\Users\tester\file.txt"), "file.txt");
        assert_eq!(extract_filename(r"folder\nested\test.zip"), "test.zip");
    }

    #[test]
    fn test_extract_filename_unix() {
        assert_eq!(extract_filename("/var/log/nginx.log"), "nginx.log");
        assert_eq!(extract_filename("relative/path/test.tar.gz"), "test.tar.gz");
    }

    #[test]
    fn test_extract_filename_mixed() {
        assert_eq!(extract_filename(r"C:/Users/tester\nested/file.bin"), "file.bin");
    }

    #[test]
    fn test_clean_remote_path_normalization() {
        let windows_style = r"\var\www\html\sub";
        assert_eq!(windows_style.replace('\\', "/"), "/var/www/html/sub");

        let mixed_style = r"/var/www\html/assets\img";
        assert_eq!(mixed_style.replace('\\', "/"), "/var/www/html/assets/img");
    }
}
