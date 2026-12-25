//! bash and zsh history files to entries, newest first and each command once.

use std::collections::HashSet;

use super::secrets;

/// Only this many of the newest entries are looked at.
pub const LIMIT: usize = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub command: String,
    /// Seconds since 1970, when the shell recorded it.
    pub at: Option<u64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct History {
    pub entries: Vec<Entry>,
    /// Left out because they may hold secrets.
    pub hidden: usize,
}

/// zsh stores some bytes as `0x83, byte ^ 32`.
fn unmetafy(bytes: &[u8]) -> Vec<u8> {
    let mut bytes = bytes.iter();
    let mut out = Vec::new();
    while let Some(&b) = bytes.next() {
        match b {
            0x83 => out.extend(bytes.next().map(|&next| next ^ 32)),
            _ => out.push(b),
        }
    }
    out
}

/// `#1700000000`, as bash writes it when `HISTTIMEFORMAT` is set.
fn bash_time(line: &str) -> Option<u64> {
    let digits = line.strip_prefix('#')?;
    (digits.len() >= 9).then(|| digits.parse().ok()).flatten()
}

fn parse_bash(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut time = None;
    // With timestamps, every line up to the next one belongs to one entry.
    let mut open = false;
    for line in text.lines() {
        if let Some(at) = bash_time(line) {
            (time, open) = (Some(at), false);
        } else if let Some(last) = entries.last_mut().filter(|_| open) {
            last.command.push('\n');
            last.command.push_str(line);
        } else {
            entries.push(Entry {
                command: line.to_string(),
                at: time,
            });
            open = time.is_some();
        }
    }
    entries
}

/// `: 1700000000:0;command` (extended format); the plain format is just the command.
fn zsh_extended(line: &str) -> Option<(u64, &str)> {
    let (time, rest) = line.strip_prefix(": ")?.split_once(':')?;
    let (_, command) = rest.split_once(';')?;
    Some((time.parse().ok()?, command))
}

fn parse_zsh(text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let (at, command) = match zsh_extended(line) {
            Some((at, command)) => (Some(at), command),
            None => (None, line),
        };
        let mut command = command.to_string();
        // A newline inside an entry is written as backslash, newline.
        while command.ends_with('\\') {
            let Some(next) = lines.next() else { break };
            command.pop();
            command.push('\n');
            command.push_str(next);
        }
        entries.push(Entry { command, at });
    }
    entries
}

pub fn parse(bytes: &[u8], zsh: bool) -> History {
    let entries = if zsh {
        parse_zsh(&String::from_utf8_lossy(&unmetafy(bytes)))
    } else {
        parse_bash(&String::from_utf8_lossy(bytes))
    };
    let skip = entries.len().saturating_sub(LIMIT);
    let mut history = History::default();
    let mut in_key = false;
    let mut kept = Vec::new();
    for entry in entries.into_iter().skip(skip) {
        // The body of a pasted private key may be spread over several entries.
        let marker = |word| entry.command.contains(word) && entry.command.contains("PRIVATE KEY");
        let secret = in_key || secrets::looks_secret(&entry.command);
        if marker("-----BEGIN") {
            in_key = true;
        }
        if marker("-----END") {
            in_key = false;
        }
        if secret {
            history.hidden += 1;
        } else if !entry.command.trim().is_empty() {
            kept.push(entry);
        }
    }
    let mut seen = HashSet::new();
    history.entries = kept
        .into_iter()
        .rev()
        .filter(|e| seen.insert(e.command.clone()))
        .collect();
    history
}

#[cfg(test)]
mod tests {
    use super::{parse, Entry, LIMIT};

    fn entry(command: &str, at: Option<u64>) -> Entry {
        Entry {
            command: command.into(),
            at,
        }
    }

    #[test]
    fn bash_with_and_without_timestamps() {
        let text = b"ls\n#1700000000\nfor x in a\ndo echo\ndone\n#1700000100\nls\n";
        assert_eq!(
            parse(text, false).entries,
            [
                entry("ls", Some(1700000100)),
                entry("for x in a\ndo echo\ndone", Some(1700000000)),
            ]
        );
        assert_eq!(
            parse(b"a\n# note\nb\na\n", false).entries,
            [entry("a", None), entry("b", None), entry("# note", None)]
        );
    }

    #[test]
    fn zsh_extended_multi_line_and_metafied() {
        let mut text = b": 1700000000:0;echo a \\\nb\n: 1700000001:2;echo ".to_vec();
        // "é" is C3 A9; zsh escapes the bytes in its reserved range as 0x83, byte ^ 32.
        text.extend([0xc3, 0x83, 0xa9 ^ 32, b'\n']);
        assert_eq!(
            parse(&text, true).entries,
            [
                entry("echo é", Some(1700000001)),
                entry("echo a \nb", Some(1700000000)),
            ]
        );
    }

    #[test]
    fn secrets_are_counted_and_key_bodies_go_with_them() {
        let text = b"ls\nexport TOKEN=abc\necho '-----BEGIN OPENSSH PRIVATE KEY-----\nb3Blbn\n-----END OPENSSH PRIVATE KEY-----'\npwd\n";
        let history = parse(text, false);
        assert_eq!(history.hidden, 4);
        assert_eq!(history.entries, [entry("pwd", None), entry("ls", None)]);
    }

    #[test]
    fn only_the_newest_entries_are_read() {
        let text: String = (0..LIMIT + 10).map(|i| format!("echo {i}\n")).collect();
        let entries = parse(text.as_bytes(), false).entries;
        assert_eq!(entries.len(), LIMIT);
        assert_eq!(entries.last().unwrap().command, "echo 10");
    }
}
