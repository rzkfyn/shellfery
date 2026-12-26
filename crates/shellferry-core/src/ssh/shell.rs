//! The interactive shell of a session: its threads, input and teardown.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use tokio::sync::mpsc::unbounded_channel;
use uuid::Uuid;

use super::connect::open_session;
use super::ConnectOptions;
use crate::events::{Event, EventSink};
use crate::models::SessionConfig;
use crate::session::{ActiveSession, PtyMsg, SessionManager};

/// How long the reader waits when there is nothing to read.
fn poll_delay(active: Option<Duration>, since_activity: Duration) -> Duration {
    const IDLE: Duration = Duration::from_millis(15);
    match active {
        Some(fast) if since_activity < Duration::from_millis(100) => fast,
        _ => IDLE,
    }
}

/// Decode PTY output, keeping an incomplete trailing character in `carry` for the next read.
/// Invalid bytes become U+FFFD and never stall the output.
fn decode_utf8_chunk(carry: &mut Vec<u8>, chunk: &[u8]) -> String {
    carry.extend_from_slice(chunk);
    let mut out = String::new();
    let mut used = 0;
    loop {
        match std::str::from_utf8(&carry[used..]) {
            Ok(text) => {
                out.push_str(text);
                used = carry.len();
                break;
            }
            Err(e) => {
                let valid = used + e.valid_up_to();
                out.push_str(&String::from_utf8_lossy(&carry[used..valid]));
                used = valid;
                match e.error_len() {
                    Some(bad) => {
                        out.push('\u{FFFD}');
                        used += bad;
                    }
                    None => break,
                }
            }
        }
    }
    carry.drain(..used);
    out
}

/// Resize on the non-blocking session, retrying while libssh2 reports "would block".
fn resize_channel(channel: &Mutex<ssh2::Channel>, cols: u32, rows: u32) {
    for _ in 0..400 {
        let result = channel.lock().request_pty_size(cols, rows, None, None);
        match result.map_err(std::io::Error::from) {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => {
                eprintln!("[PTY Writer] PTY resize failed: {}", e);
                return;
            }
        }
    }
    eprintln!("[PTY Writer] PTY resize timed out");
}

pub fn connect_ssh(
    events: EventSink,
    manager: &SessionManager,
    config: SessionConfig,
) -> Result<String, String> {
    connect_ssh_with(events, manager, config, &ConnectOptions::default())
}

pub fn connect_ssh_with(
    events: EventSink,
    manager: &SessionManager,
    config: SessionConfig,
    opts: &ConnectOptions,
) -> Result<String, String> {
    let session_id = config
        .id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let (sess, shell_socket) = open_session(&config, opts)?;
    let shell_only = shell_socket
        .try_clone()
        .map_err(|e| format!("Failed to share the connection: {}", e))?;

    // 4. Open Interactive PTY Channel
    let mut channel = sess
        .channel_session()
        .map_err(|e| format!("Failed to open session channel: {}", e))?;

    channel
        .request_pty("xterm-256color", None, Some((80, 24, 0, 0)))
        .map_err(|e| format!("Failed to request PTY: {}", e))?;

    channel
        .shell()
        .map_err(|e| format!("Failed to start shell: {}", e))?;

    // Enable TCP/SSH keepalive: send probe every 15 seconds
    sess.set_keepalive(true, 15);

    // Switch PTY channel to non-blocking so read() doesn't hang the thread/session
    sess.set_blocking(false);

    let is_alive = Arc::new(AtomicBool::new(true));
    let is_alive_reader = is_alive.clone();
    let is_alive_writer = is_alive.clone();

    let torn_down = Arc::new(AtomicBool::new(false));
    let torn_down_reader = torn_down.clone();

    let (write_tx, mut write_rx) = unbounded_channel::<PtyMsg>();
    let sess_arc = Arc::new(Mutex::new(sess));

    // Shared thread-safe channel reference for reading & writing
    let channel_arc = Arc::new(Mutex::new(channel));
    let channel_reader = channel_arc.clone();
    let channel_writer = channel_arc.clone();

    let active_poll = opts.active_poll;
    let activity = Arc::new(Mutex::new(Instant::now()));
    let activity_writer = activity.clone();

    // 5. PTY Reader Thread -> host event sink; started once the session is stored
    let s_id_reader = session_id.clone();
    let read = move || {
        let mut buf = [0u8; 8192];
        let mut carry = Vec::new();
        let send_data = |data: String| {
            events(Event::SshData { session_id: s_id_reader.clone(), data });
        };

        eprintln!("[PTY Reader] Thread started for session {}", s_id_reader);

        while is_alive_reader.load(Ordering::SeqCst) {
            let read_result = {
                let mut ch = channel_reader.lock();
                ch.read(&mut buf)
            };

            match read_result {
                Ok(0) => {
                    let is_eof = {
                        let ch = channel_reader.lock();
                        ch.eof()
                    };
                    if is_eof {
                        eprintln!("[ShellFerry] Remote channel reported EOF");
                        break;
                    }
                    thread::sleep(poll_delay(active_poll, activity.lock().elapsed()));
                }
                Ok(n) => {
                    *activity.lock() = Instant::now();
                    let chunk = decode_utf8_chunk(&mut carry, &buf[..n]);
                    if !chunk.is_empty() {
                        send_data(chunk);
                    }
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::Interrupted
                        || e.kind() == std::io::ErrorKind::TimedOut
                    {
                        thread::sleep(poll_delay(active_poll, activity.lock().elapsed()));
                    } else {
                        eprintln!("[ShellFerry] SSH read error: {}", e);
                        break;
                    }
                }
            }
        }

        is_alive_reader.store(false, Ordering::SeqCst);
        if !carry.is_empty() {
            send_data(String::from_utf8_lossy(&carry).to_string());
        }
        // Closed or replaced by the app: a late event would hit the listener of the next connection
        // that uses this id, so only an unexpected end is reported.
        if !torn_down_reader.load(Ordering::SeqCst) {
            events(Event::SshClosed { session_id: s_id_reader.clone() });
        }
        eprintln!("[PTY Reader] Thread finished for session {}", s_id_reader);
    };

    // 6. Spawn PTY Writer Thread
    thread::spawn(move || {
        while is_alive_writer.load(Ordering::SeqCst) {
            let Some(mut message) = write_rx.blocking_recv() else {
                break;
            };
            loop {
                let mut next = None;
                match message {
                    PtyMsg::Resize(cols, rows) => resize_channel(&channel_writer, cols, rows),
                    PtyMsg::Data(mut chunk) => {
                        *activity_writer.lock() = Instant::now();
                        // Coalesce already-queued writes to minimize per-packet overhead during key repeats
                        while let Ok(more) = write_rx.try_recv() {
                            match more {
                                PtyMsg::Data(bytes) => chunk.extend_from_slice(&bytes),
                                other => {
                                    next = Some(other);
                                    break;
                                }
                            }
                        }

                        let mut written = 0;
                        while written < chunk.len() && is_alive_writer.load(Ordering::SeqCst) {
                            let write_res = {
                                let mut ch = channel_writer.lock();
                                ch.write(&chunk[written..])
                            };
                            match write_res {
                                Ok(n) if n > 0 => {
                                    written += n;
                                }
                                Ok(_) => {
                                    thread::sleep(Duration::from_millis(5));
                                }
                                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                    thread::sleep(Duration::from_millis(5));
                                }
                                Err(e) => {
                                    eprintln!("[PTY Writer] SSH write error: {}", e);
                                    break;
                                }
                            }
                        }
                        // NOTE: Do NOT call ch.flush() here. In ssh2 / libssh2, channel.flush()
                        // invokes libssh2_channel_flush_ex, which discards incoming unread data
                        // packets and corrupts the receive window, causing remote drops during rapid input.
                    }
                }
                match next {
                    Some(queued) => message = queued,
                    None => break,
                }
            }
        }
        is_alive_writer.store(false, Ordering::SeqCst);
    });

    // 7. Spawn Keepalive Heartbeat Thread (15s interval)
    let sess_keepalive = sess_arc.clone();
    let is_alive_keepalive = is_alive.clone();
    thread::spawn(move || {
        while is_alive_keepalive.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_secs(15));
            if !is_alive_keepalive.load(Ordering::SeqCst) {
                break;
            }
            let sent = sess_keepalive.lock().keepalive_send();
            if let Err(e) = sent {
                // Only a real socket failure gets here; the reader then reports ssh:closed once.
                eprintln!("[ShellFerry] keepalive failed, closing session: {}", e);
                is_alive_keepalive.store(false, Ordering::SeqCst);
            }
        }
    });

    // 7. Store Active Session in Manager. Before SFTP connects: a program may ask the terminal
    // something at login, and the answer needs the stored session (fish waits 2 s for it).
    let with_sftp = |sockets, sftp_session, sftp, sftp_error| ActiveSession {
        id: session_id.clone(),
        name: config.name.clone(),
        session: sess_arc.clone(),
        channel: channel_arc.clone(),
        sftp_session,
        sftp,
        sftp_error,
        pty_write_tx: Some(write_tx.clone()),
        is_alive: is_alive.clone(),
        torn_down: torn_down.clone(),
        sockets,
        transfer_channels: Default::default(),
    };
    manager.insert_session(with_sftp(vec![shell_only], None, None, Some("still connecting".into())));
    thread::spawn(read);

    // Connect an isolated SSH session for SFTP
    let sftp_result = open_session(&config, opts).and_then(|(sftp_sess, socket)| {
        let sftp = sftp_sess.sftp().map_err(|e| e.to_string())?;
        Ok((sftp_sess, sftp, socket))
    });
    let complete = match sftp_result {
        Ok((sftp_sess, sftp, socket)) => {
            let sftp = Arc::new(Mutex::new(sftp));
            spawn_sftp_heartbeat(Arc::downgrade(&sftp), is_alive.clone());
            let sftp_sess = Arc::new(Mutex::new(sftp_sess));
            with_sftp(vec![shell_socket, socket], Some(sftp_sess), Some(sftp), None)
        }
        Err(e) => {
            eprintln!("[ShellFerry] SFTP initialization skipped/failed: {}", e);
            with_sftp(vec![shell_socket], None, None, Some(e))
        }
    };
    manager.complete_session(complete);

    Ok(session_id)
}

/// Keeps idle VPN/NAT paths to the SFTP session alive with a tiny request every 15s.
/// A request is used instead of libssh2 keepalive, which would shorten `SSH_TIMEOUT_MS`.
fn spawn_sftp_heartbeat(sftp: Weak<Mutex<ssh2::Sftp>>, is_alive: Arc<AtomicBool>) {
    thread::spawn(move || {
        for second in 1u64.. {
            thread::sleep(Duration::from_secs(1));
            if !is_alive.load(Ordering::SeqCst) {
                break;
            }
            let Some(sftp) = sftp.upgrade() else { break };
            if second % 15 == 0 {
                // Busy means there is traffic already.
                if let Some(sftp) = sftp.try_lock() {
                    let _ = sftp.realpath(Path::new("."));
                }
            }
        }
    });
}

pub fn write_ssh(manager: &SessionManager, session_id: &str, data: &[u8]) -> Result<(), String> {
    let session = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    if let Some(ref tx) = session.pty_write_tx {
        tx.send(PtyMsg::Data(data.to_vec()))
            .map_err(|e| format!("Failed to send data to PTY writer: {}", e))?;
        Ok(())
    } else {
        Err("No active PTY writer channel for this session".to_string())
    }
}

/// Only queues the new size, so it is safe on the main thread.
pub fn resize_pty(manager: &SessionManager, session_id: &str, cols: u32, rows: u32) -> Result<(), String> {
    let active = manager
        .get_session(session_id)
        .ok_or_else(|| format!("Session {} not found", session_id))?;

    active
        .pty_write_tx
        .as_ref()
        .ok_or_else(|| "No active PTY writer channel for this session".to_string())?
        .send(PtyMsg::Resize(cols, rows))
        .map_err(|e| format!("PTY resize failed: {}", e))
}

pub fn disconnect_ssh(manager: &SessionManager, session_id: &str) -> Result<(), String> {
    if manager.close_session(session_id) {
        Ok(())
    } else {
        Err(format!("Session {} not found", session_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_is_fast_only_right_after_activity() {
        let fast = Duration::from_millis(1);
        assert_eq!(poll_delay(Some(fast), Duration::ZERO), fast);
        assert_eq!(poll_delay(Some(fast), Duration::from_secs(1)).as_millis(), 15);
        assert_eq!(poll_delay(None, Duration::ZERO).as_millis(), 15);
    }

    #[test]
    fn utf8_split_across_reads_is_reassembled() {
        let bytes = "héllo ─ 🚀".as_bytes();
        for split in 0..=bytes.len() {
            let mut carry = Vec::new();
            let mut out = decode_utf8_chunk(&mut carry, &bytes[..split]);
            out += &decode_utf8_chunk(&mut carry, &bytes[split..]);
            assert_eq!(out, "héllo ─ 🚀", "split at {split}");
            assert!(carry.is_empty());
        }
    }

    #[test]
    fn invalid_utf8_is_replaced_without_stalling() {
        let mut carry = Vec::new();
        assert_eq!(decode_utf8_chunk(&mut carry, b"a\xffb\xfe"), "a\u{FFFD}b\u{FFFD}");
        assert!(carry.is_empty());
        // A truncated character followed by ASCII is invalid, not pending.
        assert_eq!(decode_utf8_chunk(&mut carry, b"\xe2\x94"), "");
        assert_eq!(decode_utf8_chunk(&mut carry, b"x"), "\u{FFFD}x");
    }
}
