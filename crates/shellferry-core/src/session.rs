use std::collections::HashMap;
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use parking_lot::Mutex;
use ssh2::Session;
use tokio::sync::mpsc::UnboundedSender;

/// Work for the PTY writer thread. Sharing one queue keeps keystrokes and resizes in order.
pub enum PtyMsg {
    Data(Vec<u8>),
    Resize(u32, u32),
}

pub struct ActiveSession {
    pub id: String,
    pub name: String,
    pub session: Arc<Mutex<Session>>,
    pub channel: Arc<Mutex<ssh2::Channel>>,
    pub sftp_session: Option<Arc<Mutex<Session>>>,
    /// SFTP channel for browsing and small file operations. Transfers open their own channel.
    pub sftp: Option<Arc<Mutex<ssh2::Sftp>>>,
    pub sftp_error: Option<String>,
    pub pty_write_tx: Option<UnboundedSender<PtyMsg>>,
    pub is_alive: Arc<AtomicBool>,
    /// Set when the app itself closed or replaced this session.
    pub torn_down: Arc<AtomicBool>,
    /// Handles on the TCP sockets, so teardown can abort blocked libssh2 calls.
    pub sockets: Vec<TcpStream>,
    /// Number of transfer SFTP channels currently open.
    pub transfer_channels: AtomicUsize,
}

/// (session id, cancel flag)
type TransferToken = (String, Arc<AtomicBool>);

#[derive(Default, Clone)]
pub struct SessionManager {
    sessions: Arc<Mutex<HashMap<String, Arc<ActiveSession>>>>,
    /// transfer id -> its session and cancel flag
    transfer_cancel_tokens: Arc<Mutex<HashMap<String, TransferToken>>>,
    /// (session id, local path) -> id of the watcher that currently owns that file
    watchers: Arc<Mutex<HashMap<(String, String), u64>>>,
    next_watcher: Arc<AtomicU64>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_session(&self, session: ActiveSession) {
        let id = session.id.clone();
        // The map lock must be released before the old session is touched.
        let old = self.sessions.lock().insert(id, Arc::new(session));
        if let Some(old) = old {
            self.teardown(old);
        }
    }

    /// Puts `session`, now with SFTP, in place of its shell-only first version. If that one was
    /// closed or replaced meanwhile, the new connections are dropped.
    pub fn complete_session(&self, session: ActiveSession) {
        {
            let mut map = self.sessions.lock();
            if let Some(stored) = map.get_mut(&session.id) {
                if Arc::ptr_eq(&stored.is_alive, &session.is_alive) {
                    // Both share everything but the SFTP side, so nothing is torn down.
                    *stored = Arc::new(session);
                    return;
                }
            }
        }
        std::thread::spawn(move || {
            // Dead sockets keep the libssh2 drops from blocking.
            for socket in &session.sockets {
                let _ = socket.shutdown(Shutdown::Both);
            }
            drop(session);
        });
    }

    pub fn get_session(&self, session_id: &str) -> Option<Arc<ActiveSession>> {
        let map = self.sessions.lock();
        map.get(session_id).cloned()
    }

    /// Removes the session and closes it in the background. Returns false if there was none.
    pub fn close_session(&self, session_id: &str) -> bool {
        let old = self.sessions.lock().remove(session_id);
        match old {
            Some(old) => {
                self.teardown(old);
                true
            }
            None => false,
        }
    }

    /// Never blocks: a dead peer can stall libssh2 calls (including Drop) for a full timeout.
    fn teardown(&self, old: Arc<ActiveSession>) {
        old.torn_down.store(true, Ordering::SeqCst);
        old.is_alive.store(false, Ordering::SeqCst);
        for (session_id, cancel) in self.transfer_cancel_tokens.lock().values() {
            if *session_id == old.id {
                cancel.store(true, Ordering::SeqCst);
            }
        }
        std::thread::spawn(move || {
            // Non-blocking session: this only queues the goodbye packet.
            let _ = old.session.lock().disconnect(None, "User disconnected", None);
            for socket in &old.sockets {
                let _ = socket.shutdown(Shutdown::Both);
            }
            // Blocking mode lets libssh2 free everything; the dead socket makes it return at once.
            old.session.lock().set_blocking(true);
        });
    }

    pub fn register_transfer(&self, session_id: &str, transfer_id: String) -> Arc<AtomicBool> {
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let mut map = self.transfer_cancel_tokens.lock();
        map.insert(transfer_id, (session_id.to_string(), cancel_flag.clone()));
        cancel_flag
    }

    pub fn cancel_transfer(&self, transfer_id: &str) -> bool {
        let map = self.transfer_cancel_tokens.lock();
        if let Some((_, flag)) = map.get(transfer_id) {
            flag.store(true, Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn remove_transfer(&self, transfer_id: &str) {
        let mut map = self.transfer_cancel_tokens.lock();
        map.remove(transfer_id);
    }

    /// Makes the caller the only watcher of this file; any older one sees it lost ownership.
    pub fn claim_watcher(&self, key: &(String, String)) -> u64 {
        let id = self.next_watcher.fetch_add(1, Ordering::SeqCst);
        self.watchers.lock().insert(key.clone(), id);
        id
    }

    pub fn owns_watcher(&self, key: &(String, String), id: u64) -> bool {
        self.watchers.lock().get(key) == Some(&id)
    }

    pub fn release_watcher(&self, key: &(String, String), id: u64) {
        let mut map = self.watchers.lock();
        if map.get(key) == Some(&id) {
            map.remove(key);
        }
    }
}
