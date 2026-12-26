//! One script on its own channel of a session's shell connection.
//!
//! That connection is non-blocking, so every call here retries and no libssh2 lock is held while
//! waiting: the terminal and SFTP are never held up. The script goes to `sh -s` on stdin, so
//! nothing variable is ever on a command line. Call only from a background thread.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use shellferry_core::session::SessionManager;

const WAIT: Duration = Duration::from_millis(10);
/// For one request: opening, starting, writing.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Longest line and most bytes accepted from a server.
const MAX_LINE: usize = 4096;
const MAX_TOTAL: usize = 4 << 20;

pub struct Exec {
    channel: ssh2::Channel,
    alive: Arc<AtomicBool>,
    closed: bool,
}

fn would_block(e: &ssh2::Error) -> bool {
    // LIBSSH2_ERROR_EAGAIN
    e.code() == ssh2::ErrorCode::Session(-37)
}

fn again<T>(wait: Duration, mut call: impl FnMut() -> Result<T, ssh2::Error>) -> Result<T, String> {
    let deadline = Instant::now() + wait;
    loop {
        match call() {
            Ok(value) => return Ok(value),
            Err(e) if would_block(&e) && Instant::now() < deadline => thread::sleep(WAIT),
            Err(e) if would_block(&e) => return Err("The server did not answer in time".into()),
            Err(e) => return Err(e.to_string()),
        }
    }
}

impl Exec {
    pub fn open(
        sessions: &SessionManager,
        session_id: &str,
        command: &str,
    ) -> Result<Self, String> {
        // libssh2 keeps one channel-open in progress per connection.
        static OPENING: Mutex<()> = Mutex::new(());
        let active = sessions.get_session(session_id).ok_or("Not connected")?;
        let session = active.session.lock().clone();
        let channel = {
            let _one = OPENING.lock().unwrap_or_else(|e| e.into_inner());
            again(TIMEOUT, || session.channel_session())?
        };
        let mut exec = Self {
            channel,
            alive: active.is_alive.clone(),
            closed: false,
        };
        // Unread stderr would fill the channel window and stall the script.
        again(TIMEOUT, || {
            exec.channel
                .handle_extended_data(ssh2::ExtendedData::Ignore)
        })?;
        again(TIMEOUT, || exec.channel.exec(command))?;
        Ok(exec)
    }

    pub fn send(&mut self, mut bytes: &[u8]) -> Result<(), String> {
        let deadline = Instant::now() + TIMEOUT;
        while !bytes.is_empty() {
            match self.channel.write(bytes) {
                Ok(n) if n > 0 => bytes = &bytes[n..],
                Ok(_) => thread::sleep(WAIT),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(WAIT),
                Err(e) => return Err(e.to_string()),
            }
            if Instant::now() > deadline {
                return Err("The server did not answer in time".into());
            }
        }
        Ok(())
    }

    pub fn send_eof(&mut self) -> Result<(), String> {
        again(TIMEOUT, || self.channel.send_eof())
    }

    /// Feeds what has arrived to `lines`. False once the remote side has finished.
    /// Sleeps briefly when there is nothing, so it can be called in a loop.
    pub fn poll(&mut self, lines: &mut Lines) -> Result<bool, String> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("The session ended".into());
        }
        let mut buf = [0u8; 8192];
        match self.channel.read(&mut buf) {
            Ok(0) if self.channel.eof() => Ok(false),
            Ok(0) => {
                thread::sleep(WAIT);
                Ok(true)
            }
            Ok(n) => lines.push(&buf[..n]).map(|()| true),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(30));
                Ok(true)
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Closes the channel and returns the script's exit status.
    pub fn finish(mut self) -> Result<i32, String> {
        self.closed = true;
        let _ = again(TIMEOUT, || self.channel.send_eof());
        again(TIMEOUT, || self.channel.close())?;
        again(TIMEOUT, || self.channel.wait_close())?;
        self.channel.exit_status().map_err(|e| e.to_string())
    }
}

impl Drop for Exec {
    fn drop(&mut self) {
        // End of input is what stops the remote script; say so before the handle goes.
        if !self.closed && self.alive.load(Ordering::SeqCst) {
            let _ = again(Duration::from_secs(2), || self.channel.send_eof());
            let _ = again(Duration::from_secs(2), || self.channel.close());
        }
    }
}

/// The script as `sh -s` wants it: a checkout with CRLF endings must not reach the server.
pub fn script(text: &str) -> Vec<u8> {
    text.replace('\r', "").into_bytes()
}

/// Splits server output into cleaned lines, with limits.
#[derive(Default)]
pub struct Lines {
    partial: Vec<u8>,
    total: usize,
    ready: Vec<String>,
}

impl Lines {
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.total += bytes.len();
        if self.total > MAX_TOTAL {
            return Err("The server sent more data than expected".into());
        }
        for &byte in bytes {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.partial);
                self.ready.push(clean(&String::from_utf8_lossy(&line)));
            } else if self.partial.len() < MAX_LINE {
                self.partial.push(byte);
            }
        }
        Ok(())
    }

    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.ready)
    }

    /// For a stream that runs for hours: the limit is per record.
    pub fn reset_total(&mut self) {
        self.total = 0;
    }
}

/// Server text is untrusted: no control characters or direction overrides reach the screen or a
/// file. Tabs separate fields, so they stay.
pub fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| {
            c == '\t'
                || !(c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{script, Lines, MAX_LINE, MAX_TOTAL};

    #[test]
    fn lines_are_split_cleaned_and_capped() {
        let mut lines = Lines::default();
        lines.push(b"a\x1b[31mb\r\npart").unwrap();
        assert_eq!(lines.take(), ["a[31mb"]);
        lines.push("ial\u{202e}x\tz\n".as_bytes()).unwrap();
        assert_eq!(lines.take(), ["partialx\tz"]);
        lines.push(&vec![b'x'; MAX_LINE * 2]).unwrap();
        lines.push(b"\n").unwrap();
        assert_eq!(lines.take()[0].len(), MAX_LINE);
        assert!(lines.push(&vec![b'x'; MAX_TOTAL]).is_err());
    }

    #[test]
    fn scripts_lose_carriage_returns() {
        assert_eq!(script("a\r\nb\n"), b"a\nb\n");
    }
}
