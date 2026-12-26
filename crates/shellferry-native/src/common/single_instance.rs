//! One running app per user: a locked file in the config folder, and a loopback port on which
//! the running app is asked to come to the front.

use std::fs::{self, File};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::Path;

use super::bus::Bus;

/// Keep it alive as long as the app runs.
pub struct Instance {
    _lock: File,
    /// One item for each later launch.
    pub launches: Bus<()>,
}

/// `Ok(None)` means another instance is running and has been asked to show itself.
pub fn acquire(dir: &Path) -> std::io::Result<Option<Instance>> {
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("instance.lock"))?;
    let port_file = dir.join("instance.port");
    match lock.try_lock() {
        Ok(()) => {}
        Err(fs::TryLockError::WouldBlock) => {
            let port = fs::read_to_string(port_file)?
                .trim()
                .parse()
                .unwrap_or(0u16);
            let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, port));
            return Ok(None);
        }
        Err(fs::TryLockError::Error(e)) => return Err(e),
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    fs::write(port_file, listener.local_addr()?.port().to_string())?;
    let launches = Bus::new();
    let sender = launches.clone();
    std::thread::spawn(move || {
        // Nothing is read from the caller: connecting is the whole message.
        for _ in listener.incoming().flatten() {
            sender.send(());
        }
    });
    Ok(Some(Instance {
        _lock: lock,
        launches,
    }))
}
