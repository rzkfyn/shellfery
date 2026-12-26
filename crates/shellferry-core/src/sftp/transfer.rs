//! What uploads and downloads share: channels, progress, failures and the worker thread.

use std::cell::RefCell;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use ssh2::ErrorCode;

use crate::events::{Event, EventSink};
use crate::models::{TransferProgress, TransferStatus};
use crate::session::{ActiveSession, SessionManager};

pub(super) fn extract_filename(path: &str) -> String {
    let cleaned = path.trim_start_matches(r"\\?\");
    // An absolute POSIX path: "\" is part of a name there.
    let posix = cleaned.starts_with('/');
    cleaned
        .split(|c| c == '/' || (c == '\\' && !posix))
        .filter(|s| !s.is_empty())
        .last()
        .unwrap_or(cleaned)
        .to_string()
}

/// SFTP channels that transfers may hold at once per session. OpenSSH allows 10 per connection.
const MAX_TRANSFER_CHANNELS: usize = 4;

pub(super) const CANCELLED: &str = "Transfer cancelled by user";

pub(super) type Emit<'a> = dyn Fn(TransferProgress) + 'a;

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
pub(super) fn with_transfer_sftp<T>(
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
pub(super) struct Failures {
    count: usize,
    first: Option<String>,
}

impl Failures {
    pub(super) fn add(&mut self, error: String) {
        self.count += 1;
        self.first.get_or_insert(error);
    }

    /// Records a failure, but stops the whole transfer on cancel or a lost connection.
    pub(super) fn record(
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

    pub(super) fn into_result(self) -> Result<(), String> {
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
pub(super) fn copy_with_progress(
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

/// Run a transfer on its own thread and report exactly one final status.
pub(super) fn spawn_transfer(
    events: EventSink,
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
        let file_name = extract_filename(&source_path);
        let last = RefCell::new((file_name.clone(), 0, 0));
        let emit = |update: TransferProgress| {
            *last.borrow_mut() =
                (update.file_name.clone(), update.bytes_transferred, update.total_bytes);
            events(Event::TransferProgress(update));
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
        events(Event::TransferProgress(update));

        manager.remove_transfer(&transfer_id);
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
}
