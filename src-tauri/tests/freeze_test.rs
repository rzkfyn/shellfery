//! The client code against a real SSH/SFTP server, through a TCP proxy that can be black-holed
//! (sockets stay open, no bytes pass), which is what a dropped VPN looks like.
//!
//! Server tests are `#[ignore]`d and need a disposable server with public key auth:
//!   SHELLFERRY_TEST_SSH_ADDR  host:port
//!   SHELLFERRY_TEST_SSH_USER  user name
//!   SHELLFERRY_TEST_SSH_KEY   path to the private key
//!   SHELLFERRY_TEST_SSH_DIR   writable directory, as the server spells it
//! Run with `cargo test --test freeze_test -- --include-ignored`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use shellferry_lib::event_sink;
use shellferry_lib::models::{AuthType, SessionConfig};
use shellferry_lib::session::SessionManager;
use shellferry_lib::ssh::{self, ConnectOptions};
use shellferry_lib::{sftp, ssh::connect_ssh_with};
use tauri::test::{mock_app, MockRuntime};
use tauri::{App, Listener};

const TIMEOUT_MS: u32 = 4_000;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("shellferry-freeze-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Clone)]
struct Proxy {
    port: u16,
    blackhole: Arc<AtomicBool>,
    /// Pause after each forwarded chunk, to keep a transfer running long enough to observe.
    delay_us: Arc<AtomicU64>,
}

impl Proxy {
    fn start(target: String) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = Proxy {
            port: listener.local_addr().unwrap().port(),
            blackhole: Arc::default(),
            delay_us: Arc::default(),
        };
        let shared = proxy.clone();
        thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let server = TcpStream::connect(&target).unwrap();
                shared.pump(client.try_clone().unwrap(), server.try_clone().unwrap());
                shared.pump(server, client);
            }
        });
        proxy
    }

    fn pump(&self, mut from: TcpStream, mut to: TcpStream) {
        let proxy = self.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                let n = match from.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                while proxy.blackhole.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(20));
                }
                if to.write_all(&buf[..n]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_micros(proxy.delay_us.load(Ordering::SeqCst)));
            }
            let _ = to.shutdown(std::net::Shutdown::Write);
        });
    }
}

struct Fixture {
    app: App<MockRuntime>,
    manager: SessionManager,
    proxy: Proxy,
    local: PathBuf,
    remote: String,
    known_hosts: PathBuf,
}

type Events = Arc<Mutex<Vec<String>>>;

impl Fixture {
    fn new() -> Self {
        let local = temp_dir();
        let remote = format!(
            "{}/{}",
            env("SHELLFERRY_TEST_SSH_DIR"),
            uuid::Uuid::new_v4().simple()
        );
        Fixture {
            app: mock_app(),
            manager: SessionManager::new(),
            proxy: Proxy::start(env("SHELLFERRY_TEST_SSH_ADDR")),
            known_hosts: local.join("known_hosts"),
            local,
            remote,
        }
    }

    fn connect(&self, id: &str) -> Result<(), String> {
        let config = SessionConfig {
            id: Some(id.to_string()),
            name: "test".into(),
            host: "127.0.0.1".into(),
            port: self.proxy.port,
            username: env("SHELLFERRY_TEST_SSH_USER"),
            auth_type: AuthType::Key,
            password: None,
            private_key_path: Some(env("SHELLFERRY_TEST_SSH_KEY")),
            passphrase: None,
        };
        let options = ConnectOptions {
            known_hosts: Some(self.known_hosts.clone()),
            timeout_ms: TIMEOUT_MS,
            ..Default::default()
        };
        connect_ssh_with(event_sink(self.app.handle().clone()), &self.manager, config, &options)?;
        let session = self.manager.get_session(id).unwrap();
        assert!(session.sftp.is_some(), "{:?}", session.sftp_error);
        Ok(())
    }

    fn listen(&self, event: String) -> Events {
        let events = Events::default();
        let sink = events.clone();
        self.app.listen_any(event, move |e| {
            sink.lock().unwrap().push(e.payload().to_string())
        });
        events
    }

    fn mkdir(&self, path: &str) {
        sftp::mkdir_sftp(&self.manager, "s", path).unwrap();
    }

    fn list(&self) -> Result<usize, String> {
        sftp::list_sftp_dir(&self.manager, "s", &self.remote, 0, 100).map(|p| p.total)
    }

    fn upload(&self, name: &str, remote_name: &str, transfer_id: &str) -> Events {
        let events = self.listen(format!("transfer:progress:{transfer_id}"));
        sftp::upload_sftp_file(
            event_sink(self.app.handle().clone()),
            &self.manager,
            "s",
            &self.local.join(name).to_string_lossy(),
            &format!("{}/{}", self.remote, remote_name),
            transfer_id,
        )
        .unwrap();
        events
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.local);
    }
}

fn wait_for(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn contains(events: &Events, needle: &str) -> bool {
    events.lock().unwrap().iter().any(|e| e.contains(needle))
}

fn finished(events: &Events) -> bool {
    ["\"completed\"", "\"failed\"", "\"cancelled\""]
        .iter()
        .any(|s| contains(events, s))
}

/// Runs without a server: a peer that accepts and never answers must not hang the handshake.
#[test]
fn silent_peer_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let holder = thread::spawn(move || listener.accept().map(|(s, _)| {
        thread::sleep(Duration::from_secs(15));
        drop(s);
    }));
    let app = mock_app();
    let config = SessionConfig {
        id: None,
        name: "silent".into(),
        host: "127.0.0.1".into(),
        port,
        username: "nobody".into(),
        auth_type: AuthType::Password,
        password: Some("x".into()),
        private_key_path: None,
        passphrase: None,
    };
    let options = ConnectOptions {
        known_hosts: None,
        timeout_ms: 1_000,
        ..Default::default()
    };
    let start = Instant::now();
    let result = ssh::connect_ssh_with(event_sink(app.handle().clone()), &SessionManager::new(), config, &options);
    assert!(result.unwrap_err().contains("handshake"));
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    drop(holder);
}

#[test]
#[ignore = "needs an SSH server"]
fn blackholed_connection_fails_in_time_and_disconnects_promptly() {
    let fx = Fixture::new();
    let closed = fx.listen("ssh:closed:s".into());
    fx.connect("s").unwrap();
    fx.mkdir(&fx.remote);
    assert_eq!(fx.list().unwrap(), 0);

    fx.proxy.blackhole.store(true, Ordering::SeqCst);
    let limit = Duration::from_millis(TIMEOUT_MS as u64 + 3_000);

    let start = Instant::now();
    assert!(fx.list().is_err());
    assert!(start.elapsed() < limit, "list took {:?}", start.elapsed());
    println!("list on dead link failed after {:?}", start.elapsed());

    let start = Instant::now();
    assert!(sftp::stat_sftp_path(&fx.manager, "s", &fx.remote).is_err());
    assert!(start.elapsed() < limit, "stat took {:?}", start.elapsed());

    let start = Instant::now();
    ssh::resize_pty(&fx.manager, "s", 100, 30).unwrap();
    ssh::write_ssh(&fx.manager, "s", b"x").unwrap();
    ssh::disconnect_ssh(&fx.manager, "s").unwrap();
    assert!(start.elapsed() < Duration::from_millis(200), "{:?}", start.elapsed());
    println!("disconnect on dead link returned after {:?}", start.elapsed());
    // The app asked for this, so no ssh:closed may reach a reconnect that reuses the id.
    thread::sleep(Duration::from_secs(1));
    assert!(closed.lock().unwrap().is_empty(), "disconnect emitted ssh:closed");

    // A dead link must not block connecting again either.
    let start = Instant::now();
    assert!(fx.connect("s").is_err());
    assert!(start.elapsed() < limit, "connect took {:?}", start.elapsed());
}

#[test]
#[ignore = "needs an SSH server"]
fn replacing_a_dead_session_does_not_close_the_new_one() {
    let fx = Fixture::new();
    let closed = fx.listen("ssh:closed:s".into());
    fx.connect("s").unwrap();
    fx.mkdir(&fx.remote);
    let old_session = fx.manager.get_session("s").unwrap();

    fx.proxy.blackhole.store(true, Ordering::SeqCst);
    // Something is stuck on the old connection while it gets replaced.
    let stuck = {
        let manager = fx.manager.clone();
        let remote = fx.remote.clone();
        thread::spawn(move || sftp::list_sftp_dir(&manager, "s", &remote, 0, 10).is_err())
    };
    thread::sleep(Duration::from_millis(300));

    // The replacement uses its own, healthy path to the server.
    let healthy = Proxy::start(env("SHELLFERRY_TEST_SSH_ADDR"));
    let fx2 = Fixture {
        app: mock_app(),
        manager: fx.manager.clone(),
        proxy: healthy,
        local: temp_dir(),
        remote: fx.remote.clone(),
        known_hosts: fx.known_hosts.clone(),
    };
    // Connected through the first app handle so its listeners see both sessions.
    let config = SessionConfig {
        id: Some("s".into()),
        name: "test".into(),
        host: "127.0.0.1".into(),
        port: fx2.proxy.port,
        username: env("SHELLFERRY_TEST_SSH_USER"),
        auth_type: AuthType::Key,
        password: None,
        private_key_path: Some(env("SHELLFERRY_TEST_SSH_KEY")),
        passphrase: None,
    };
    let options = ConnectOptions {
        known_hosts: Some(fx2.local.join("known_hosts")),
        timeout_ms: TIMEOUT_MS,
        ..Default::default()
    };
    connect_ssh_with(event_sink(fx.app.handle().clone()), &fx.manager, config, &options).unwrap();

    let start = Instant::now();
    assert!(stuck.join().unwrap());
    println!("stuck listing released {:?} after the replacement", start.elapsed());
    thread::sleep(Duration::from_secs(1));
    assert!(old_session.torn_down.load(Ordering::SeqCst));
    assert!(closed.lock().unwrap().is_empty(), "replaced session emitted ssh:closed");
    assert_eq!(fx.list().unwrap(), 0);
}

#[test]
#[ignore = "needs an SSH server"]
fn browsing_and_other_transfers_progress_during_a_large_upload() {
    let fx = Fixture::new();
    fx.connect("s").unwrap();
    fx.mkdir(&fx.remote);
    std::fs::write(fx.local.join("big.bin"), vec![7u8; 24 * 1024 * 1024]).unwrap();
    std::fs::write(fx.local.join("small.bin"), vec![1u8; 1024]).unwrap();
    fx.proxy.delay_us.store(4_000, Ordering::SeqCst);

    let big = fx.upload("big.bin", "big.bin", "big");
    wait_for("upload to start", Duration::from_secs(10), || {
        contains(&big, "\"transferring\"")
    });

    let mut slowest = Duration::ZERO;
    for _ in 0..5 {
        let start = Instant::now();
        fx.list().unwrap();
        sftp::stat_sftp_path(&fx.manager, "s", &fx.remote).unwrap();
        slowest = slowest.max(start.elapsed());
    }
    let small = fx.upload("small.bin", "small.bin", "small");
    wait_for("small upload", Duration::from_secs(10), || finished(&small));
    assert!(contains(&small, "\"completed\""), "{small:?}");
    assert!(!finished(&big), "large upload finished too early to prove anything");
    println!("slowest list+stat during upload: {slowest:?}");
    assert!(slowest < Duration::from_secs(2));

    wait_for("large upload", Duration::from_secs(120), || finished(&big));
    assert!(contains(&big, "\"completed\""));
    let stat = sftp::stat_sftp_path(&fx.manager, "s", &format!("{}/big.bin", fx.remote)).unwrap();
    assert_eq!(stat.size, 24 * 1024 * 1024);

    // Cancel ends as Cancelled, never followed by Failed.
    let cancelled = fx.upload("big.bin", "cancelled.bin", "cancel");
    wait_for("upload to start", Duration::from_secs(10), || {
        contains(&cancelled, "\"transferring\"")
    });
    assert!(fx.manager.cancel_transfer("cancel"));
    wait_for("cancel", Duration::from_secs(10), || finished(&cancelled));
    thread::sleep(Duration::from_millis(500));
    assert!(contains(&cancelled, "\"cancelled\""));
    assert!(!contains(&cancelled, "\"failed\""));

    // Disconnecting stops a running transfer and returns at once.
    let running = fx.upload("big.bin", "running.bin", "running");
    wait_for("upload to start", Duration::from_secs(10), || {
        contains(&running, "\"transferring\"")
    });
    let start = Instant::now();
    ssh::disconnect_ssh(&fx.manager, "s").unwrap();
    assert!(start.elapsed() < Duration::from_millis(200));
    wait_for("transfer to stop", Duration::from_secs(10), || finished(&running));
    assert!(contains(&running, "\"cancelled\""), "{running:?}");
}

#[test]
#[ignore = "needs an SSH server"]
fn file_operations_keep_existing_data() {
    let fx = Fixture::new();
    fx.connect("s").unwrap();
    fx.mkdir(&fx.remote);
    let pinned = std::fs::read_to_string(&fx.known_hosts).unwrap();
    assert_eq!(pinned.lines().count(), 1, "shell and SFTP connect add one entry: {pinned}");

    // New file never truncates.
    let file = format!("{}/notes.txt", fx.remote);
    sftp::write_sftp_text_file(&fx.manager, "s", &file, "keep me").unwrap();
    let error = sftp::touch_sftp(&fx.manager, "s", &file).unwrap_err();
    assert!(error.contains("already exists"), "{error}");
    assert_eq!(
        sftp::read_sftp_text_file(&fx.manager, "s", &file, 100).unwrap(),
        "keep me"
    );
    sftp::touch_sftp(&fx.manager, "s", &format!("{}/new.txt", fx.remote)).unwrap();

    // One file of a directory cannot be written: the rest still goes, and the result is Failed.
    let tree = fx.local.join("tree");
    std::fs::create_dir_all(&tree).unwrap();
    for name in ["a.txt", "blocked", "z.txt"] {
        std::fs::write(tree.join(name), name).unwrap();
    }
    fx.mkdir(&format!("{}/tree", fx.remote));
    fx.mkdir(&format!("{}/tree/blocked", fx.remote));
    let events = fx.upload("tree", "tree", "tree");
    wait_for("directory upload", Duration::from_secs(20), || finished(&events));
    assert!(contains(&events, "\"failed\"") && contains(&events, "1 item(s) failed"), "{events:?}");
    for name in ["a.txt", "z.txt"] {
        let path = format!("{}/tree/{name}", fx.remote);
        assert!(sftp::stat_sftp_path(&fx.manager, "s", &path).unwrap().exists, "{name}");
    }

    // More transfers than channel slots: the extra ones queue and still finish.
    std::fs::write(fx.local.join("q.bin"), vec![3u8; 512 * 1024]).unwrap();
    let queued: Vec<Events> = (0..12)
        .map(|i| fx.upload("q.bin", &format!("q{i}.bin"), &format!("q{i}")))
        .collect();
    for events in &queued {
        wait_for("queued upload", Duration::from_secs(60), || finished(events));
        assert!(contains(events, "\"completed\""), "{events:?}");
    }

    // A changed host key is rejected and the file is left alone.
    let other = "[127.0.0.1]:1 ssh-ed25519 AAAA\n# comment\n";
    let wrong = pinned.replace("AAAAC3NzaC1lZDI1NTE5AAAAI", "AAAAC3NzaC1lZDI1NTE5AAAAJ");
    assert_ne!(wrong, pinned);
    let tampered = format!("{other}{wrong}");
    std::fs::write(&fx.known_hosts, &tampered).unwrap();
    let error = fx.connect("m").unwrap_err();
    assert!(error.contains("verification failed"), "{error}");
    assert_eq!(std::fs::read_to_string(&fx.known_hosts).unwrap(), tampered);
}

#[test]
#[ignore = "needs an SSH server"]
fn terminal_and_auto_sync_work() {
    let fx = Fixture::new();
    let data = fx.listen("ssh:data:s".into());
    let closed = fx.listen("ssh:closed:s".into());
    fx.connect("s").unwrap();
    fx.mkdir(&fx.remote);

    // Typing before the shell has started can be discarded by the server side terminal.
    wait_for("shell prompt", Duration::from_secs(20), || contains(&data, "$ "));
    ssh::resize_pty(&fx.manager, "s", 132, 40).unwrap();
    ssh::write_ssh(&fx.manager, "s", b"unset HISTFILE; stty size; printf 'm\\303\\251\\n'\r").unwrap();
    let start = Instant::now();
    loop {
        let all = data.lock().unwrap().join("");
        if all.contains("40 132") && all.contains("mé") {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(15), "terminal output: {all:?}");
        thread::sleep(Duration::from_millis(50));
    }

    let local = fx.local.join("edit.txt");
    std::fs::write(&local, "before").unwrap();
    let remote = format!("{}/edit.txt", fx.remote);
    let synced = Arc::new(AtomicU64::new(0));
    let count = synced.clone();
    sftp::watch_remote_file(
        fx.manager.clone(),
        "s".into(),
        remote.clone(),
        local.to_string_lossy().to_string(),
        move || {
            count.fetch_add(1, Ordering::SeqCst);
        },
    )
    .unwrap();
    let remote_content =
        || sftp::read_sftp_text_file(&fx.manager, "s", &remote, 100).unwrap_or_default();
    let syncs = |n: u64| {
        wait_for("auto-sync", Duration::from_secs(15), || synced.load(Ordering::SeqCst) == n)
    };
    std::fs::write(&local, "first edit").unwrap();
    syncs(1);
    assert_eq!(remote_content(), "first edit");

    // The session is absent for a moment (reconnect): the edit made meanwhile is still synced.
    ssh::disconnect_ssh(&fx.manager, "s").unwrap();
    std::fs::write(&local, "after").unwrap();
    thread::sleep(Duration::from_secs(2));
    fx.connect("s").unwrap();
    syncs(2);
    assert_eq!(remote_content(), "after");

    // A truncate-then-write save must not upload the empty moment in between.
    std::fs::write(&local, "").unwrap();
    thread::sleep(Duration::from_millis(1200));
    assert_eq!(remote_content(), "after");
    std::fs::write(&local, [0xffu8, 0x00, 0xfe]).unwrap(); // not UTF-8: uploaded as raw bytes
    syncs(3);
    let stat = |fx: &Fixture| sftp::stat_sftp_path(&fx.manager, "s", &remote).unwrap().size;
    assert_eq!(stat(&fx), 3);
    // A file the user really emptied is synced.
    std::fs::write(&local, "").unwrap();
    syncs(4);
    assert_eq!(stat(&fx), 0);

    // The disconnect above was silent; exiting the shell reports closed once.
    assert!(closed.lock().unwrap().is_empty());
    ssh::write_ssh(&fx.manager, "s", b"exit\r").unwrap();
    wait_for("ssh:closed", Duration::from_secs(10), || !closed.lock().unwrap().is_empty());
    thread::sleep(Duration::from_millis(300));
    assert_eq!(closed.lock().unwrap().len(), 1);
}
