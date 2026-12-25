use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread;
use std::time::Duration;

use parking_lot::Mutex;
use ssh2::{CheckResult, KnownHostFileKind, MethodType, Session};
use tauri::{AppHandle, Emitter, Runtime};
use tokio::sync::mpsc::unbounded_channel;
use uuid::Uuid;

use crate::models::{AuthType, SessionConfig};
use crate::session::{ActiveSession, PtyMsg, SessionManager};

/// Upper bound for one blocking libssh2 call (handshake, auth, SFTP request).
///
/// Do not combine with `set_keepalive` on a session that makes blocking calls: with a keepalive
/// interval shorter than the timeout, libssh2's `_libssh2_wait_socket` gives up as soon as the
/// next keepalive is due, so slow but healthy operations fail early.
pub const SSH_TIMEOUT_MS: u32 = 30_000;

pub struct ConnectOptions {
    pub known_hosts: Option<PathBuf>,
    pub timeout_ms: u32,
}

impl Default for ConnectOptions {
    fn default() -> Self {
        Self {
            known_hosts: dirs::home_dir().map(|h| h.join(".ssh").join("known_hosts")),
            timeout_ms: SSH_TIMEOUT_MS,
        }
    }
}

/// Resolve an existing public key associated with a private key path if available.
/// Checks `<path>.pub` (direct append, e.g. `id_ed25519` -> `id_ed25519.pub`)
/// and extension replacement if an extension exists (e.g. `id_rsa.pem` -> `id_rsa.pub`).
fn resolve_public_key_path(priv_path: &Path) -> Option<PathBuf> {
    let pub_direct = PathBuf::from(format!("{}.pub", priv_path.display()));
    if pub_direct.is_file() {
        return Some(pub_direct);
    }
    if priv_path.extension().is_some() {
        let pub_ext = priv_path.with_extension("pub");
        if pub_ext.is_file() {
            return Some(pub_ext);
        }
    }
    None
}

/// Authenticate an SSH session using public key.
/// Supports PuTTY (.ppk v2/v3), OpenSSH format, and traditional OpenSSL PEM keys.
fn authenticate_pubkey(
    sess: &Session,
    username: &str,
    key_path: &Path,
    passphrase: Option<&str>,
) -> Result<(), String> {
    // 1. Read key file content
    let content = std::fs::read_to_string(key_path)
        .map_err(|e| format!("Failed to read private key file '{}': {}", key_path.display(), e))?;

    let trimmed = content.trim_start();

    // Strategy 1: PuTTY PPK format (.ppk, PuTTY-User-Key-File-2 or 3)
    if trimmed.starts_with("PuTTY-User-Key-File") {
        let priv_key = ssh_key::PrivateKey::from_ppk(
            &content,
            passphrase.filter(|s| !s.is_empty()).map(str::to_string),
        )
        .map_err(|e| {
            let err_str = e.to_string();
            if err_str.contains("MAC") || err_str.contains("password") || err_str.contains("passphrase") {
                "Passphrase incorrect or missing for encrypted PuTTY (.ppk) key".to_string()
            } else {
                format!("Failed to parse PuTTY (.ppk) key: {}", e)
            }
        })?;

        let openssh_priv = priv_key
            .to_openssh(ssh_key::LineEnding::LF)
            .map_err(|e| format!("Failed to export private key from PPK: {}", e))?;
        let openssh_pub = priv_key
            .public_key()
            .to_openssh()
            .map_err(|e| format!("Failed to export public key from PPK: {}", e))?;

        return sess
            .userauth_pubkey_memory(username, Some(&openssh_pub), &openssh_priv, None)
            .map_err(|e| format!("Public key authentication failed with PPK: {}", e));
    }

    // Strategy 2: Modern OpenSSH format (-----BEGIN OPENSSH PRIVATE KEY-----)
    if trimmed.contains("BEGIN OPENSSH PRIVATE KEY") {
        let priv_key = match ssh_key::PrivateKey::from_openssh(&content) {
            Ok(key) => {
                if key.is_encrypted() {
                    let pass = passphrase.unwrap_or("");
                    key.decrypt(pass).map_err(|e| {
                        format!("Passphrase incorrect or decryption failed for OpenSSH key: {}", e)
                    })?
                } else {
                    key
                }
            }
            Err(_) => {
                // If direct parse failed, let libssh2 fallback try
                return sess
                    .userauth_pubkey_file(
                        username,
                        resolve_public_key_path(key_path).as_deref(),
                        key_path,
                        passphrase,
                    )
                    .map_err(|e| format!("Public key authentication failed: {}", e));
            }
        };

        let openssh_priv = priv_key
            .to_openssh(ssh_key::LineEnding::LF)
            .map_err(|e| format!("Failed to export OpenSSH private key: {}", e))?;
        let openssh_pub = priv_key
            .public_key()
            .to_openssh()
            .map_err(|e| format!("Failed to export OpenSSH public key: {}", e))?;

        return sess
            .userauth_pubkey_memory(username, Some(&openssh_pub), &openssh_priv, None)
            .map_err(|e| format!("Public key authentication failed: {}", e));
    }

    // Strategy 3: Standard OpenSSL PEM / PKCS#8 file auth with companion .pub if exists
    let pub_key = resolve_public_key_path(key_path);
    if let Ok(()) = sess.userauth_pubkey_file(username, pub_key.as_deref(), key_path, passphrase) {
        return Ok(());
    }

    // Strategy 4: Direct in-memory raw fallback
    let pub_content = pub_key.and_then(|p| std::fs::read_to_string(p).ok());
    sess.userauth_pubkey_memory(username, pub_content.as_deref(), &content, passphrase)
        .map_err(|e| format!("Public key authentication failed: {}", e))
}

/// Map an OpenSSH known_hosts key type to ordered candidate algorithms
fn map_key_type_to_algs(key_type: &str) -> &'static [&'static str] {
    match key_type {
        "ssh-rsa" => &["rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"],
        "ssh-ed25519" => &["ssh-ed25519"],
        "ecdsa-sha2-nistp256" => &["ecdsa-sha2-nistp256"],
        "ecdsa-sha2-nistp384" => &["ecdsa-sha2-nistp384"],
        "ecdsa-sha2-nistp521" => &["ecdsa-sha2-nistp521"],
        "rsa-sha2-512" => &["rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"],
        "rsa-sha2-256" => &["rsa-sha2-256", "rsa-sha2-512", "ssh-rsa"],
        _ => &[],
    }
}

/// Pure function to build the host key algorithm preference list.
/// Known key type algorithms come first, followed by remaining supported algorithms
/// in original order. Unrecognized/unsupported names are skipped and duplicates removed.
pub fn build_hostkey_preference(known_types: &[&str], supported_algs: &[&str]) -> String {
    let mut list: Vec<&str> = Vec::new();

    for &kt in known_types {
        for &alg in map_key_type_to_algs(kt) {
            if supported_algs.contains(&alg) && !list.contains(&alg) {
                list.push(alg);
            }
        }
    }

    for &alg in supported_algs {
        if !list.contains(&alg) {
            list.push(alg);
        }
    }

    list.join(",")
}

/// Parse known_hosts file content and collect key types for the specified host and port.
/// Plain `host` for port 22, `[host]:port` for other ports. Hashed `|1|` entries are skipped.
fn collect_known_key_types_from_str(content: &str, host: &str, port: u16) -> Vec<String> {
    let target = if port == 22 {
        host.to_string()
    } else {
        format!("[{}]:{}", host, port)
    };
    let alt_target_22 = if port == 22 {
        Some(format!("[{}]:22", host))
    } else {
        None
    };

    let mut key_types = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut tokens = trimmed.split_whitespace();
        let first = match tokens.next() {
            Some(t) => t,
            None => continue,
        };
        if first.starts_with("|1|") {
            continue;
        }

        let (host_patterns, key_type) = if first.starts_with('@') {
            let h = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            if h.starts_with("|1|") {
                continue;
            }
            let kt = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            (h, kt)
        } else {
            let kt = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            (first, kt)
        };

        let matches_host = host_patterns.split(',').any(|pattern| {
            pattern == target || alt_target_22.as_deref() == Some(pattern)
        });

        if matches_host && !key_types.iter().any(|k| k == key_type) {
            key_types.push(key_type.to_string());
        }
    }

    key_types
}

/// Helper called right before `handshake()`.
/// Reads known_hosts, finds known key types for `host:port`, and prioritizes
/// them via `sess.method_pref(MethodType::HostKey, ...)`.
/// Best effort: all failures are silently ignored, never failing the connection.
fn prefer_known_host_key_algs(sess: &Session, host: &str, port: u16, known_hosts: Option<&Path>) {
    let Some(Ok(content)) = known_hosts.map(std::fs::read) else {
        return;
    };
    let known_types =
        collect_known_key_types_from_str(&String::from_utf8_lossy(&content), host, port);
    if known_types.is_empty() {
        return;
    }
    let supported = match sess.supported_algs(MethodType::HostKey) {
        Ok(algs) => algs,
        Err(_) => return,
    };
    let known_refs: Vec<&str> = known_types.iter().map(|s| s.as_str()).collect();
    let pref = build_hostkey_preference(&known_refs, &supported);
    if !pref.is_empty() {
        let _ = sess.method_pref(MethodType::HostKey, &pref);
    }
}

/// Append one line to known_hosts without rewriting what is already there.
/// Refuses to write if the existing file cannot be read.
fn append_known_host(path: &Path, line: &str) -> std::io::Result<()> {
    let existing = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut entry = String::new();
    if existing.last().is_some_and(|&b| b != b'\n') {
        entry.push('\n');
    }
    entry.push_str(line.trim_end());
    entry.push('\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(entry.as_bytes())
}

/// Verify SSH host key against known_hosts (prevents MITM)
fn verify_host_key(
    sess: &Session,
    host: &str,
    port: u16,
    known_hosts_path: Option<&Path>,
) -> Result<(), String> {
    let init = || {
        sess.known_hosts()
            .map_err(|e| format!("Failed to initialize known hosts: {}", e))
    };
    let mut known_hosts = init()?;

    if let Some(content) = known_hosts_path.and_then(|p| std::fs::read(p).ok()) {
        // Line by line: one entry libssh2 cannot parse must not hide the entries after it.
        for line in String::from_utf8_lossy(&content).lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                let _ = known_hosts.read_str(line, KnownHostFileKind::OpenSSH);
            }
        }
    }

    let (key, key_type) = sess
        .host_key()
        .ok_or_else(|| "Failed to get remote host key".to_string())?;

    match known_hosts.check_port(host, port, key) {
        CheckResult::Match => Ok(()),
        CheckResult::NotFound => {
            let host_entry = if port == 22 {
                host.to_string()
            } else {
                format!("[{}]:{}", host, port)
            };
            if let Some(path) = known_hosts_path {
                let mut fresh = init()?;
                let line = fresh
                    .add(
                        &host_entry,
                        key,
                        &format!("ShellFerry host key for {}:{}", host, port),
                        key_type.into(),
                    )
                    .and_then(|_| fresh.hosts())
                    .and_then(|hosts| match hosts.first() {
                        Some(h) => fresh.write_string(h, KnownHostFileKind::OpenSSH),
                        None => Ok(String::new()),
                    });
                match line {
                    Ok(line) if !line.is_empty() => {
                        if let Err(e) = append_known_host(path, &line) {
                            eprintln!("[ShellFerry] could not save host key: {}", e);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("[ShellFerry] could not save host key: {}", e),
                }
            }
            Ok(())
        }
        CheckResult::Mismatch => Err(format!(
            "Host key verification failed for {}:{}. Remote host identification has changed! Possible man-in-the-middle attack.",
            host, port
        )),
        CheckResult::Failure => Err(format!(
            "Host key check error for {}:{}",
            host, port
        )),
    }
}

/// Connect, verify the host key and authenticate one SSH session.
/// Also returns a second handle on its socket, used to abort the session on teardown.
fn open_session(
    config: &SessionConfig,
    opts: &ConnectOptions,
) -> Result<(Session, TcpStream), String> {
    // Brackets are URL syntax for IPv6 literals, not part of the address.
    let host = config.host.trim_start_matches('[').trim_end_matches(']');
    let addr = format!("{}:{}", config.host, config.port);

    // 1. Establish TCP Stream with 10s timeout, trying every resolved address
    let resolved = (host, config.port)
        .to_socket_addrs()
        .map_err(|e| format!("Failed to resolve or parse address {}: {}", addr, e))?;
    let mut last_error = "Host not found".to_string();
    let mut tcp = None;
    for candidate in resolved {
        match TcpStream::connect_timeout(&candidate, Duration::from_secs(10)) {
            Ok(stream) => {
                tcp = Some(stream);
                break;
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    let tcp = tcp.ok_or_else(|| format!("Failed to connect to {}: {}", addr, last_error))?;
    tcp.set_nodelay(true).ok();
    let socket = tcp
        .try_clone()
        .map_err(|e| format!("Failed to connect to {}: {}", addr, e))?;

    // 2. Init SSH Session
    let mut sess = Session::new().map_err(|e| format!("Failed to init SSH session: {}", e))?;
    sess.set_timeout(opts.timeout_ms);
    sess.set_tcp_stream(tcp);
    let known_hosts = opts.known_hosts.as_deref();
    prefer_known_host_key_algs(&sess, host, config.port, known_hosts);
    sess.handshake()
        .map_err(|e| format!("SSH handshake failed: {}", e))?;

    // Host key verification (MITM protection)
    verify_host_key(&sess, host, config.port, known_hosts)?;

    // 3. Authenticate
    match config.auth_type {
        AuthType::Password => {
            let pass = config
                .password
                .as_deref()
                .ok_or_else(|| "Password is required for password authentication".to_string())?;
            sess.userauth_password(&config.username, pass)
                .map_err(|e| format!("Password authentication failed: {}", e))?;
        }
        AuthType::Key => {
            let key_path_str = config
                .private_key_path
                .as_deref()
                .ok_or_else(|| "Private key path is required".to_string())?;
            let key_path = Path::new(key_path_str);
            if !key_path.exists() {
                return Err(format!("Private key does not exist at: {}", key_path_str));
            }
            authenticate_pubkey(
                &sess,
                &config.username,
                key_path,
                config.passphrase.as_deref(),
            )?;
        }
    }

    if !sess.authenticated() {
        return Err("Authentication failed: invalid credentials".to_string());
    }

    Ok((sess, socket))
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

pub fn connect_ssh<R: Runtime>(
    app: AppHandle<R>,
    manager: &SessionManager,
    config: SessionConfig,
) -> Result<String, String> {
    connect_ssh_with(app, manager, config, &ConnectOptions::default())
}

pub fn connect_ssh_with<R: Runtime>(
    app: AppHandle<R>,
    manager: &SessionManager,
    config: SessionConfig,
    opts: &ConnectOptions,
) -> Result<String, String> {
    let session_id = config
        .id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let (sess, shell_socket) = open_session(&config, opts)?;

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

    // 5. Spawn PTY Reader Thread -> Tauri Event Emitter
    let app_reader = app.clone();
    let s_id_reader = session_id.clone();
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut carry = Vec::new();
        let event_name = format!("ssh:data:{}", s_id_reader);
        let closed_event = format!("ssh:closed:{}", s_id_reader);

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
                    thread::sleep(Duration::from_millis(15));
                }
                Ok(n) => {
                    let chunk = decode_utf8_chunk(&mut carry, &buf[..n]);
                    if !chunk.is_empty() {
                        let _ = app_reader.emit(&event_name, chunk);
                    }
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::Interrupted
                        || e.kind() == std::io::ErrorKind::TimedOut
                    {
                        thread::sleep(Duration::from_millis(15));
                    } else {
                        eprintln!("[ShellFerry] SSH read error: {}", e);
                        break;
                    }
                }
            }
        }

        is_alive_reader.store(false, Ordering::SeqCst);
        if !carry.is_empty() {
            let _ = app_reader.emit(&event_name, String::from_utf8_lossy(&carry).to_string());
        }
        // Closed or replaced by the app: a late event would hit the listener of the next connection
        // that uses this id, so only an unexpected end is reported.
        if !torn_down_reader.load(Ordering::SeqCst) {
            let _ = app_reader.emit(&closed_event, ());
        }
        eprintln!("[PTY Reader] Thread finished for session {}", s_id_reader);
    });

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

    // Connect an isolated SSH session for SFTP
    let sftp_result = open_session(&config, opts).and_then(|(sftp_sess, socket)| {
        let sftp = sftp_sess.sftp().map_err(|e| e.to_string())?;
        Ok((sftp_sess, sftp, socket))
    });
    let mut sockets = vec![shell_socket];
    let (sftp_session, sftp, sftp_error) = match sftp_result {
        Ok((sftp_sess, sftp, socket)) => {
            sockets.push(socket);
            let sftp = Arc::new(Mutex::new(sftp));
            spawn_sftp_heartbeat(Arc::downgrade(&sftp), is_alive.clone());
            (Some(Arc::new(Mutex::new(sftp_sess))), Some(sftp), None)
        }
        Err(e) => {
            eprintln!("[ShellFerry] SFTP initialization skipped/failed: {}", e);
            (None, None, Some(e))
        }
    };

    // 7. Store Active Session in Manager
    let active_session = ActiveSession {
        id: session_id.clone(),
        name: config.name,
        session: sess_arc,
        channel: channel_arc,
        sftp_session,
        sftp,
        sftp_error,
        pty_write_tx: Some(write_tx),
        is_alive,
        torn_down,
        sockets,
        transfer_channels: Default::default(),
    };

    manager.insert_session(active_session);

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
    use std::fs;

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

    #[test]
    fn known_hosts_append_keeps_existing_content() {
        let dir = std::env::temp_dir().join(format!("shellferry-kh-{}", Uuid::new_v4()));
        let path = dir.join("known_hosts");
        append_known_host(&path, "a ssh-rsa AAAA\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "a ssh-rsa AAAA\n");

        // Comments, markers and unparseable lines stay; a missing newline is added.
        let old = "# mine\n@revoked * ssh-rsa BBBB\ngarbage";
        fs::write(&path, old).unwrap();
        append_known_host(&path, "b ssh-rsa CCCC").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{old}\nb ssh-rsa CCCC\n"));

        // Unreadable (a directory here): nothing is written.
        assert!(append_known_host(&dir, "c ssh-rsa DDDD").is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_resolve_public_key_path_direct_pub() {
        let temp_dir = std::env::temp_dir().join("openterm_key_test_direct");
        let _ = fs::create_dir_all(&temp_dir);
        let priv_key = temp_dir.join("id_ed25519");
        let pub_key = temp_dir.join("id_ed25519.pub");
        fs::write(&priv_key, "private").unwrap();
        fs::write(&pub_key, "public").unwrap();

        let resolved = resolve_public_key_path(&priv_key);
        assert_eq!(resolved, Some(pub_key));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_resolve_public_key_path_with_extension() {
        let temp_dir = std::env::temp_dir().join("openterm_key_test_ext");
        let _ = fs::create_dir_all(&temp_dir);
        let priv_key = temp_dir.join("server.pem");
        let pub_key = temp_dir.join("server.pub");
        fs::write(&priv_key, "private").unwrap();
        fs::write(&pub_key, "public").unwrap();

        let resolved = resolve_public_key_path(&priv_key);
        assert_eq!(resolved, Some(pub_key));

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_resolve_public_key_path_nonexistent() {
        let temp_dir = std::env::temp_dir().join("openterm_key_test_none");
        let _ = fs::create_dir_all(&temp_dir);
        let priv_key = temp_dir.join("id_rsa");
        fs::write(&priv_key, "private").unwrap();

        let resolved = resolve_public_key_path(&priv_key);
        assert_eq!(resolved, None);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_parse_ppk_format_error() {
        let fake_ppk = "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: none\nComment: test\nPublic-Lines: 0\nPrivate-Lines: 0\n";
        let res = ssh_key::PrivateKey::from_ppk(fake_ppk, None);
        assert!(res.is_err());
    }

    #[test]
    fn test_openssh_key_load_and_to_memory() {
        use ssh_key::PrivateKey;
        use ssh_key::LineEnding;

        // Test unencrypted OpenSSH format key
        let openssh_content = "-----BEGIN OPENSSH PRIVATE KEY-----\n\
b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZW\n\
QyNTUxOQAAACBObuKoQh6rEKnx66+X4usXRXg5BHsRWpPj8MeXch8DUAAAAIgy3urLMt7q\n\
ywAAAAtzc2gtZWQyNTUxOQAAACBObuKoQh6rEKnx66+X4usXRXg5BHsRWpPj8MeXch8DUA\n\
AAAEAx2y59MX8iKVKTcrHPw7iXImOJF278X18G1Tin57uHNk5u4qhCHqsQqfHrr5fi6xdF\n\
eDkEexFak+Pwx5dyHwNQAAAABHRlc3QB\n\
-----END OPENSSH PRIVATE KEY-----\n";

        let priv_key = PrivateKey::from_openssh(openssh_content).unwrap();
        let pub_str = priv_key.public_key().to_openssh().unwrap();
        let priv_str = priv_key.to_openssh(LineEnding::LF).unwrap();

        assert!(pub_str.starts_with("ssh-ed25519 "));
        assert!(priv_str.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    }

    #[test]
    fn test_preference_rsa_only_known() {
        let supported = [
            "ssh-ed25519",
            "ecdsa-sha2-nistp256",
            "ecdsa-sha2-nistp384",
            "ecdsa-sha2-nistp521",
            "rsa-sha2-512",
            "rsa-sha2-256",
            "ssh-rsa",
        ];
        let pref = build_hostkey_preference(&["ssh-rsa"], &supported);
        assert!(pref.starts_with("rsa-sha2-512,rsa-sha2-256,ssh-rsa"));
        assert_eq!(
            pref,
            "rsa-sha2-512,rsa-sha2-256,ssh-rsa,ssh-ed25519,ecdsa-sha2-nistp256,ecdsa-sha2-nistp384,ecdsa-sha2-nistp521"
        );
    }

    #[test]
    fn test_preference_ed25519_known() {
        let supported = [
            "rsa-sha2-512",
            "rsa-sha2-256",
            "ssh-rsa",
            "ssh-ed25519",
        ];
        let pref = build_hostkey_preference(&["ssh-ed25519"], &supported);
        assert!(pref.starts_with("ssh-ed25519"));
        assert_eq!(
            pref,
            "ssh-ed25519,rsa-sha2-512,rsa-sha2-256,ssh-rsa"
        );
    }

    #[test]
    fn test_preference_unknown_and_unsupported_skipped() {
        let supported = ["ssh-rsa", "ssh-ed25519"];
        let pref = build_hostkey_preference(
            &["unknown-algo", "ssh-dss", "ssh-rsa"],
            &supported,
        );
        assert_eq!(pref, "ssh-rsa,ssh-ed25519");
    }

    #[test]
    fn test_preference_no_duplicates() {
        let supported = ["ssh-rsa", "rsa-sha2-512", "ssh-ed25519"];
        let pref = build_hostkey_preference(&["ssh-rsa", "ssh-rsa"], &supported);
        assert_eq!(pref, "rsa-sha2-512,ssh-rsa,ssh-ed25519");
        let items: Vec<&str> = pref.split(',').collect();
        let mut deduped = items.clone();
        deduped.dedup();
        assert_eq!(items, deduped);
    }

    #[test]
    fn test_preference_empty_known_list() {
        let supported = ["ssh-ed25519", "rsa-sha2-512", "ssh-rsa"];
        let pref = build_hostkey_preference(&[], &supported);
        assert_eq!(pref, "ssh-ed25519,rsa-sha2-512,ssh-rsa");
    }

    #[test]
    fn test_empty_known_list_no_preference() {
        let content = "43.129.54.11 ssh-rsa AAAA... OpenTerm\n";
        let types = collect_known_key_types_from_str(content, "different.host.com", 22);
        assert!(types.is_empty());
    }

    #[test]
    fn test_collect_known_key_types_formats() {
        let content = r#"
# Comment line
43.129.54.11 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQC... OpenTerm host key
[43.129.54.11]:2222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5... non-standard port
|1|hashed123|salt456 ssh-rsa HASHED_KEY...
host1.com,host2.com ecdsa-sha2-nistp256 AAAAE2VjZHNh... multi-host
@cert-authority cert-host ssh-rsa CERT_KEY... marker
"#;
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 22),
            vec!["ssh-rsa"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 2222),
            vec!["ssh-ed25519"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 8080),
            Vec::<String>::new()
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "host1.com", 22),
            vec!["ecdsa-sha2-nistp256"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "host2.com", 22),
            vec!["ecdsa-sha2-nistp256"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "cert-host", 22),
            vec!["ssh-rsa"]
        );
    }
}
