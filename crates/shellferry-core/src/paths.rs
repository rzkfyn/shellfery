use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Identifier used before the ShellFerry rename. Shared with an unrelated app, so only our own
/// files are migrated out of it.
pub const LEGACY_IDENTIFIER: &str = "com.openterm.app";

static IDENTIFIER: OnceLock<&str> = OnceLock::new();

/// Names the config directory and the keyring service. The host app calls this once, before
/// anything else in this crate. Later calls are ignored.
pub fn set_identifier(identifier: &'static str) {
    let _ = IDENTIFIER.set(identifier);
}

/// Panics if the host never chose one: a default would let one app write into another's files.
pub fn identifier() -> &'static str {
    IDENTIFIER.get().expect("paths::set_identifier was not called")
}

/// Per-user config dir for app data (`%APPDATA%\<id>` on Windows).
pub fn config_dir() -> Result<PathBuf, String> {
    let dir = dirs::config_dir()
        .ok_or("Cannot resolve config directory")?
        .join(identifier());
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create config dir: {e}"))?;
    Ok(dir)
}

/// Replace a file so that a crash leaves either the old or the new content, never a partial one.
/// Owner-only (0600) on unix from the moment the temp file exists.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Write through a symlinked data file instead of replacing the link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4().simple()));

    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);

    let result = options.open(&temp).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_and_leaves_no_temp() {
        let dir = std::env::temp_dir().join(format!("shellferry-atomic-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("data.json");
        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }

        // A failed replace leaves the target and no temp file behind.
        let blocked = dir.join("subdir");
        fs::create_dir_all(blocked.join("keep")).unwrap();
        assert!(write_atomic(&blocked, b"x").is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let _ = fs::remove_dir_all(dir);
    }
}
