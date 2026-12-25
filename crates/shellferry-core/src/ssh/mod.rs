//! SSH sessions.

use std::path::PathBuf;

mod auth;
mod connect;
mod host_keys;
mod shell;

pub use host_keys::build_hostkey_preference;
pub use shell::{connect_ssh, connect_ssh_with, disconnect_ssh, resize_pty, write_ssh};

/// Upper bound for one blocking libssh2 call (handshake, auth, SFTP request).
///
/// Do not combine with `set_keepalive` on a session that makes blocking calls: with a keepalive
/// interval shorter than the timeout, libssh2's `_libssh2_wait_socket` gives up as soon as the
/// next keepalive is due, so slow but healthy operations fail early.
pub const SSH_TIMEOUT_MS: u32 = 30_000;

pub struct ConnectOptions {
    pub known_hosts: Option<PathBuf>,
    pub timeout_ms: u32,
    /// Shorter output poll for the moments after input or output; `None` always polls every 15 ms.
    pub active_poll: Option<std::time::Duration>,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            known_hosts: dirs::home_dir().map(|h| h.join(".ssh").join("known_hosts")),
            timeout_ms: SSH_TIMEOUT_MS,
            active_poll: None,
        }
    }
}
