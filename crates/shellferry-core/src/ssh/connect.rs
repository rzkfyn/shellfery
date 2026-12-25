//! One connected, verified and authenticated SSH session.

use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use ssh2::Session;

use super::auth::authenticate_pubkey;
use super::host_keys::{prefer_known_host_key_algs, verify_host_key};
use super::ConnectOptions;
use crate::models::{AuthType, SessionConfig};

/// Connect, verify the host key and authenticate one SSH session.
/// Also returns a second handle on its socket, used to abort the session on teardown.
pub(super) fn open_session(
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
