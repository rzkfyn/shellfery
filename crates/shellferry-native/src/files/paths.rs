//! Path handling for both panes, and where remote files are cached.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use shellferry_core::sftp::check_local_name;

/// What separates the parts of `path`. An absolute POSIX path (every remote one) has only "/":
/// a "\" in it is part of a name.
fn separators(path: &str) -> &'static [char] {
    if path.starts_with('/') {
        &['/']
    } else {
        &['/', '\\']
    }
}

/// `path` with "/" as its only separator.
pub fn slashed(path: &str) -> Cow<'_, str> {
    if path.starts_with('/') {
        path.into()
    } else {
        path.replace('\\', "/").into()
    }
}

/// Last component of a Windows or POSIX path.
pub fn basename(path: &str) -> &str {
    let path = path.trim_start_matches(r"\\?\");
    let separators = separators(path);
    path.trim_end_matches(separators)
        .rsplit(separators)
        .next()
        .unwrap_or_default()
}

fn is_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
}

pub fn join_local(base: &str, name: &str) -> String {
    let separator = if base.contains('\\') || is_drive(base) {
        '\\'
    } else {
        '/'
    };
    let trimmed: &[char] = if separator == '/' {
        &['/']
    } else {
        &['/', '\\']
    };
    format!(
        "{}{separator}{}",
        base.trim_end_matches(trimmed),
        name.trim_matches(trimmed)
    )
}

pub fn join_remote(base: &str, name: &str) -> String {
    let name = name.trim_matches('/');
    match base {
        "" | "." => name.to_string(),
        _ => format!("{}/{name}", base.trim_end_matches('/')),
    }
}

/// The folder above, or `None` at a root.
pub fn parent(path: &str) -> Option<String> {
    let norm = slashed(path);
    let norm = match norm.trim_end_matches('/') {
        "" => return None,
        trimmed => trimmed,
    };
    if norm.len() == 2 && is_drive(norm) {
        return None;
    }
    let parent = match norm.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(at) => norm[..at].to_string(),
    };
    // A bare "C:" means the current folder of that drive, not its root.
    Some(if parent.len() == 2 && is_drive(&parent) {
        parent + "/"
    } else {
        parent
    })
}

/// Name and extension; `.tar.gz` and friends stay together, dotfiles have none.
pub fn split_name(name: &str) -> (&str, &str) {
    const COMPOUND: [&str; 11] = [
        ".tar.gz",
        ".tar.bz2",
        ".tar.xz",
        ".tar.zst",
        ".d.ts",
        ".spec.ts",
        ".spec.tsx",
        ".test.ts",
        ".test.tsx",
        ".spec.js",
        ".test.js",
    ];
    let lower = name.to_ascii_lowercase();
    if let Some(ext) = COMPOUND
        .iter()
        .find(|ext| lower.ends_with(*ext) && name.len() > ext.len())
    {
        return name.split_at(name.len() - ext.len());
    }
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}

/// `file.txt` → `file (1).txt` → `file (2).txt`.
pub fn indexed(path: &str) -> String {
    let at = path.rfind(separators(path)).map_or(0, |i| i + 1);
    let (dir, name) = path.split_at(at);
    let lower = name.to_ascii_lowercase();
    let dot = [".tar.gz", ".tar.bz2", ".tar.xz"]
        .iter()
        .find(|ext| lower.ends_with(*ext))
        .map(|ext| name.len() - ext.len())
        .or_else(|| name.rfind('.'))
        .filter(|at| *at > 0)
        .unwrap_or(name.len());
    let (base, ext) = name.split_at(dot);
    let numbered = base
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .and_then(|(prefix, n)| Some((prefix, n.parse::<u64>().ok()?)));
    let base = match numbered {
        Some((prefix, n)) => format!("{prefix} ({})", n + 1),
        None => format!("{base} (1)"),
    };
    format!("{dir}{base}{ext}")
}

#[derive(Clone, Copy)]
pub enum CacheKind {
    /// Watched and uploaded on change.
    Edit,
    /// Copies handed to the OS (clipboard, drag out).
    Export,
}

/// 64-bit FNV-1a: distinct remote files get distinct folders, on case-insensitive disks too.
fn hash(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")
}

/// `<root>/<kind>/<hash of session and remote path>/<name>`.
pub fn cache_file(
    root: &Path,
    session: &str,
    remote: &str,
    kind: CacheKind,
) -> Result<PathBuf, String> {
    let name = basename(remote);
    check_local_name(name, cfg!(windows))?;
    let kind = match kind {
        CacheKind::Edit => "edit",
        CacheKind::Export => "export",
    };
    Ok(root
        .join(kind)
        .join(hash(&format!("{session}\0{remote}")))
        .join(name))
}

/// The line that moves the terminal to `path`. `None` for a name with a control character: the
/// shell's line editor acts on those even inside quotes (a newline or ^C would run the rest).
pub fn cd_command(path: &str) -> Option<String> {
    if path.chars().any(char::is_control) {
        return None;
    }
    // `--` does not stop `cd -` from meaning the previous folder.
    let here = if path.starts_with('-') { "./" } else { "" };
    Some(format!("cd -- '{here}{}'\r", path.replace('\'', r"'\''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_and_parents() {
        assert_eq!(basename(r"C:\a\b\"), "b");
        assert_eq!(join_local(r"C:\", "x"), r"C:\x");
        assert_eq!(join_local("/home/a/", "x"), "/home/a/x");
        assert_eq!(join_remote("/", "x"), "/x");
        assert_eq!(join_remote(".", "x"), "x");
        assert_eq!(parent("/var/www").as_deref(), Some("/var"));
        assert_eq!(parent("/var").as_deref(), Some("/"));
        assert_eq!(parent(r"C:\Users").as_deref(), Some("C:/"));
        assert_eq!(parent("C:/"), None);
        assert_eq!(parent("/"), None);
    }

    #[test]
    fn names_split_and_index() {
        assert_eq!(split_name("a.tar.gz"), ("a", ".tar.gz"));
        assert_eq!(split_name(".env"), (".env", ""));
        assert_eq!(indexed("/d/file.txt"), "/d/file (1).txt");
        assert_eq!(indexed(r"C:\d\file (1).txt"), r"C:\d\file (2).txt");
        assert_eq!(indexed("/d/a.tar.gz"), "/d/a (1).tar.gz");
        assert_eq!(indexed("/d/.env"), "/d/.env (1)");
    }

    #[test]
    fn cache_files_stay_apart_and_storable() {
        let root = Path::new("cache");
        let file = |s, p, k| cache_file(root, s, p, k).unwrap();
        assert_ne!(
            file("a", "/x/f", CacheKind::Edit),
            file("b", "/x/f", CacheKind::Edit)
        );
        assert_ne!(
            file("a", "/x/f", CacheKind::Edit),
            file("a", "/x/f", CacheKind::Export)
        );
        // Never cached under another name.
        for bad in ["/x/a:b", r"/x/a\b", "/x/con"] {
            let cached = cache_file(root, "a", bad, CacheKind::Edit);
            assert_eq!(cached.is_err(), cfg!(windows), "{bad}");
        }
    }

    #[test]
    fn a_backslash_in_a_remote_path_is_part_of_the_name() {
        assert_eq!(basename(r"/d/a\b"), r"a\b");
        assert_eq!(join_remote("/d", r"a\b"), r"/d/a\b");
        assert_eq!(parent(r"/d/a\b").as_deref(), Some("/d"));
    }

    #[test]
    fn cd_quotes_the_folder() {
        let cd = |path| cd_command(path).unwrap();
        assert_eq!(cd("/it's"), "cd -- '/it'\\''s'\r");
        assert_eq!(cd("/a b;$(x)`y`"), "cd -- '/a b;$(x)`y`'\r");
        assert_eq!(cd("-"), "cd -- './-'\r");
        assert_eq!(cd("-rf"), "cd -- './-rf'\r");
        for bad in ["/a\nb", "/a\rb", "/a\u{3}b", "/a\tb"] {
            assert_eq!(cd_command(bad), None);
        }
    }
}
