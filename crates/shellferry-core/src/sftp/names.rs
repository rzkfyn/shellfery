//! Remote names are POSIX names: never handle them with `std::path`, whose rules are the client's.

use std::path::Path;

use ssh2::{ErrorCode, FileStat};

/// `LIBSSH2_ERROR_FILE`: no more entries.
const END_OF_DIRECTORY: ErrorCode = ErrorCode::Session(-16);

/// Names and stats in `dir`, without "." and "..". `Sftp::readdir` joins each name to `dir`
/// with the client's path rules, which on Windows turns "a:b" into a drive-relative path.
pub(super) fn read_dir(
    sftp: &ssh2::Sftp,
    dir: &str,
) -> Result<Vec<(String, FileStat)>, ssh2::Error> {
    let mut handle = sftp.opendir(Path::new(dir))?;
    let mut entries = Vec::new();
    loop {
        match handle.readdir() {
            Ok((name, stat)) => {
                let name = name.to_string_lossy().into_owned();
                if name != "." && name != ".." {
                    entries.push((name, stat));
                }
            }
            Err(e) if e.code() == END_OF_DIRECTORY => return Ok(entries),
            Err(e) => return Err(e),
        }
    }
}

/// The path of the entry `name` in `dir`.
pub(super) fn child(dir: &str, name: &str) -> Result<String, String> {
    if name.contains('/') {
        return Err(format!("\"{name}\" in '{dir}' is not a valid file name"));
    }
    Ok(format!("{}/{name}", dir.trim_end_matches('/')))
}

/// The path to hand to ssh2. In an absolute path "\" is part of a name, but ssh2 on Windows
/// sends it as "/", which would reach another file. Other paths are typed Windows-style ones.
pub(super) fn remote_path(path: &str) -> Result<String, String> {
    if !path.starts_with('/') {
        return Ok(path.replace('\\', "/"));
    }
    if cfg!(windows) && path.contains('\\') {
        return Err(format!(
            "Cannot use '{path}': names with a backslash are not supported on Windows"
        ));
    }
    Ok(path.to_string())
}

/// Fails when `name`, as sent by a server, cannot be a local file of exactly that name.
pub fn check_local_name(name: &str, windows: bool) -> Result<(), String> {
    let refuse = |why: &str| Err(format!("Cannot save \"{name}\" on this computer: {why}"));
    if matches!(name, "" | "." | "..") || name.contains('/') {
        return refuse("it is not a file name");
    }
    if !windows {
        return Ok(());
    }
    if name.contains(|c: char| c < ' ' || r#"\:*?"<>|"#.contains(c)) {
        return refuse("Windows does not allow \\ : * ? \" < > | or control characters");
    }
    if name.ends_with(['.', ' ']) {
        return refuse("Windows does not allow a name ending in a dot or space");
    }
    let stem = name.split('.').next().unwrap_or_default();
    let stem = stem.trim_end_matches(' ').to_ascii_lowercase();
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"))
        .is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
    if numbered || ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str()) {
        return refuse("the name is reserved by Windows");
    }
    Ok(())
}

/// [`check_local_name`] for the last part of a local download target.
pub(super) fn check_local_target(path: &str) -> Result<(), String> {
    let separators: &[char] = if cfg!(windows) { &['/', '\\'] } else { &['/'] };
    match path.trim_end_matches(separators).rsplit_once(separators) {
        Some((_, name)) => check_local_name(name, cfg!(windows)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_names() {
        for bad in ["", ".", "..", "a/b", "../x"] {
            assert!(check_local_name(bad, false).is_err(), "{bad}");
        }
        for bad in [
            "a:b", "a?b", "a*b", "a\"b", "a<b", "a>b", "a|b", r"a\b", "a.", "a ", "CON",
            "nul.txt", "com1.log", "lpt9", "a\u{1}",
        ] {
            assert!(check_local_name(bad, true).is_err(), "{bad}");
            assert!(check_local_name(bad, false).is_ok(), "{bad}");
        }
        for good in ["a.txt", ".env", "console", "com10", "com", "it's [1]"] {
            assert!(check_local_name(good, true).is_ok(), "{good}");
        }
    }

    #[test]
    fn remote_paths_stay_posix() {
        assert_eq!(child("/", "a:b?c*.txt").unwrap(), "/a:b?c*.txt");
        assert_eq!(child("/d/", "x").unwrap(), "/d/x");
        assert!(child("/d", "../x").is_err());
        assert_eq!(remote_path("/d/a:b").unwrap(), "/d/a:b");
        assert_eq!(remote_path(r"\var\www").unwrap(), "/var/www");
        assert_eq!(remote_path(r"/d/a\b").is_err(), cfg!(windows));
    }
}
