//! Reads the login shell's history over the session's SFTP channel. Nothing is written.

use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use shellferry_core::session::SessionManager;

use super::parse::{self, History};

/// Far more than 5,000 ordinary entries.
const TAIL: u64 = 2 * 1024 * 1024;

const SUPPORTED: &str = "Only bash and zsh history can be read.";

/// From the user's `/etc/passwd` entry; empty where there is none to read.
fn login_shell<'a>(passwd: &'a str, user: &str) -> &'a str {
    passwd
        .lines()
        .find(|line| line.split(':').next() == Some(user))
        .and_then(|line| line.trim_end().rsplit(':').next())
        .unwrap_or_default()
}

/// Drops the first line of a tail that started in the middle of the file.
fn whole_lines(mut bytes: Vec<u8>, cut: bool) -> Vec<u8> {
    if cut {
        let first = bytes.iter().position(|&b| b == b'\n');
        bytes.drain(..first.map_or(bytes.len(), |i| i + 1));
    }
    bytes
}

/// Runs off the UI thread. `$HISTFILE` is not used: only the interactive shell knows it, and
/// asking would type into the user's terminal.
pub fn read(manager: &SessionManager, session_id: &str, user: &str) -> Result<History, String> {
    let session = manager
        .get_session(session_id)
        .ok_or("Not connected. Reconnect to read the history.")?;
    let sftp = session.sftp.as_ref().ok_or_else(|| {
        let why = session.sftp_error.as_deref().unwrap_or("no SFTP subsystem");
        format!("SFTP is not available on this host, so the history cannot be read: {why}")
    })?;
    let sftp = sftp.lock();
    let home = sftp
        .realpath(Path::new("."))
        .map_err(|e| format!("Could not find the home folder: {e}"))?;

    let mut passwd = Vec::new();
    if let Ok(file) = sftp.open(Path::new("/etc/passwd")) {
        // Only picks which file to try first, so a failed read is not an error.
        let _ = file.take(TAIL).read_to_end(&mut passwd);
    }
    let passwd = String::from_utf8_lossy(&passwd);
    let shell = login_shell(&passwd, user);
    // An old bash history must not pass for the fish user's.
    if shell.ends_with("fish") {
        return Err(format!("History for fish is not supported. {SUPPORTED}"));
    }
    let mut files = [(".bash_history", false), (".zsh_history", true)];
    if shell.ends_with("zsh") {
        files.reverse();
    }

    for (name, zsh) in files {
        // Remote paths use `/` even when this computer does not.
        let path = PathBuf::from(format!(
            "{}/{name}",
            home.to_string_lossy().trim_end_matches('/')
        ));
        let failed = |e: std::io::Error| match e.kind() {
            ErrorKind::PermissionDenied => format!("No permission to read ~/{name}."),
            _ => format!("Could not read ~/{name} (no permission or a server error): {e}"),
        };
        let mut file = match sftp.open(&path) {
            Ok(file) => file,
            Err(e) => {
                let e = std::io::Error::from(e);
                if e.kind() == ErrorKind::NotFound {
                    continue;
                }
                return Err(failed(e));
            }
        };
        let size = file.stat().map_err(|e| failed(e.into()))?.size.unwrap_or(0);
        let start = size.saturating_sub(TAIL);
        file.seek(SeekFrom::Start(start)).map_err(failed)?;
        let mut bytes = Vec::new();
        file.take(TAIL).read_to_end(&mut bytes).map_err(failed)?;
        return Ok(parse::parse(&whole_lines(bytes, start > 0), zsh));
    }
    Err(format!("No history file found. {SUPPORTED}"))
}

#[cfg(test)]
mod tests {
    use super::{login_shell, whole_lines};

    #[test]
    fn shell_and_tail() {
        let passwd = "root:x:0:0::/root:/bin/bash\nme:x:1:1::/home/me:/usr/bin/zsh\n";
        assert_eq!(login_shell(passwd, "me"), "/usr/bin/zsh");
        assert_eq!(login_shell(passwd, "root"), "/bin/bash");
        assert_eq!(login_shell("", "me"), "");
        assert_eq!(whole_lines(b"lf\nls\n".to_vec(), true), b"ls\n");
        assert_eq!(whole_lines(b"ls\n".to_vec(), false), b"ls\n");
    }
}
