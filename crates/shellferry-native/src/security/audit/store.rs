//! The last result per server, what changed since, and what the page concludes. Kept in the
//! native app's data folder, readable by the owner only.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use shellferry_core::paths;

use super::rules::{analyze, Facts, Report, Snapshot};

/// What is stored is the server's records, so a later version can judge them again.
#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Saved {
    /// `user@host:port`.
    pub server: String,
    pub took_secs: u64,
    pub full: bool,
    /// The check saw every account (root or sudo).
    pub complete: bool,
    pub client_ip: String,
    pub nopasswd_user: Option<String>,
    pub lines: Vec<String>,
    /// By address: true for "This was me", false for "Not me".
    #[serde(default)]
    pub marks: BTreeMap<String, bool>,
    #[serde(default)]
    pub snapshot: BTreeMap<String, BTreeSet<String>>,
    /// Some check so far saw every account.
    #[serde(default)]
    pub snapshot_complete: bool,
    /// What the checks so far could see (`Report::seen`). `None` in results saved before this was
    /// recorded.
    #[serde(default)]
    pub seen: Option<Snapshot>,
    /// `None` on the first check of a server.
    pub changes: Option<Vec<String>>,
}

impl Saved {
    pub fn report(&self) -> Report {
        analyze(
            &Facts::parse(self.lines.iter().map(String::as_str)),
            &self.client_ip,
            self.nopasswd_user.as_deref(),
        )
    }

    /// Takes over what the user said before and works out what changed.
    pub fn follow(&mut self, previous: Option<&Saved>) {
        let report = self.report();
        let (snapshot, mut seen) = (report.snapshot, report.seen);
        self.snapshot_complete = self.complete;
        match previous {
            None => self.snapshot = snapshot,
            Some(previous) => {
                self.marks = previous.marks.clone();
                self.snapshot_complete |= previous.snapshot_complete;
                // Without that record: a complete check saw everything, and partial checks all
                // saw the same things. Only a first complete one cannot be compared.
                let unrecorded = previous.snapshot_complete || !self.complete;
                self.changes = Some(compare(
                    &previous.snapshot,
                    &snapshot,
                    self.complete,
                    |category, source| match &previous.seen {
                        Some(seen) => seen.get(category).is_some_and(|s| covers(s, source)),
                        None => unrecorded,
                    },
                ));
                self.snapshot = merge(&previous.snapshot, snapshot, self.complete);
                for (category, sources) in previous.seen.iter().flatten() {
                    seen.entry(category.clone())
                        .or_default()
                        .extend(sources.iter().cloned());
                }
                if previous.seen.is_none() && previous.snapshot_complete {
                    for category in ["keys", "cron"] {
                        seen.entry(category.into()).or_default().insert("/".into());
                    }
                }
            }
        }
        self.seen = Some(seen);
    }
}

fn label(category: &str) -> &str {
    match category {
        "keys" => "SSH key",
        "users" => "User",
        "ports" => "Open port",
        "cron" => "Scheduled task",
        "suid" => "SUID file",
        other => other,
    }
}

/// The file an item was found in, for the categories where checks differ in what they can read.
fn source<'a>(category: &str, item: &'a str) -> Option<&'a str> {
    match category {
        "keys" => item.split_once(" in ").map(|(_, path)| path),
        "cron" => item.split_once(": ").map(|(path, _)| path),
        _ => None,
    }
}

fn covers(sources: &BTreeSet<String>, path: &str) -> bool {
    sources
        .iter()
        .any(|s| s == path || (s.ends_with('/') && path.starts_with(s.as_str())))
}

/// Removals are only believed from a check that saw everything. An addition is one only if
/// `could_see` says an earlier check would have found it.
fn compare(
    old: &Snapshot,
    new: &Snapshot,
    complete: bool,
    could_see: impl Fn(&str, &str) -> bool,
) -> Vec<String> {
    let mut changes = Vec::new();
    for (category, items) in new {
        let Some(before) = old.get(category) else {
            continue;
        };
        let name = label(category);
        changes.extend(
            items
                .difference(before)
                .filter(|i| source(category, i).is_none_or(|path| could_see(category, path)))
                .map(|i| format!("New {name}: {i}")),
        );
        if complete {
            changes.extend(
                before
                    .difference(items)
                    .map(|i| format!("Gone {name}: {i}")),
            );
        }
    }
    changes
}

/// A partial check adds to what is known; a complete one replaces what it looked at.
fn merge(old: &Snapshot, new: Snapshot, complete: bool) -> Snapshot {
    let mut merged = old.clone();
    for (category, items) in new {
        if complete {
            merged.insert(category, items);
        } else {
            merged.entry(category).or_default().extend(items);
        }
    }
    merged
}

/// Items that need the user: things to fix and addresses not confirmed as theirs.
pub fn attention(report: &Report, marks: &BTreeMap<String, bool>) -> u32 {
    let logins = report
        .logins
        .iter()
        .filter(|l| {
            marks.get(&l.ip) == Some(&false) || (!l.this_computer && !marks.contains_key(&l.ip))
        })
        .count();
    (report.fixes.len() + logins) as u32
}

/// One sentence for the top of the page. It never says the server is safe.
pub fn verdict(report: &Report, marks: &BTreeMap<String, bool>) -> String {
    let plural = |n: usize| if n == 1 { "" } else { "s" };
    if report
        .logins
        .iter()
        .any(|l| marks.get(&l.ip) == Some(&false))
    {
        return "Someone else logged in. Replace your SSH key now.".into();
    }
    let intrusions = report.fixes.iter().filter(|f| f.intrusion).count();
    if intrusions > 0 {
        return format!(
            "Possible signs of a break-in: check {intrusions} item{}",
            plural(intrusions)
        );
    }
    let unknown = report
        .logins
        .iter()
        .filter(|l| !l.this_computer && !marks.contains_key(&l.ip))
        .count();
    if unknown > 0 {
        return format!(
            "No clear sign of a break-in, but {unknown} IP{} need{} your confirmation",
            plural(unknown),
            if unknown == 1 { "s" } else { "" }
        );
    }
    let fixes = report.fixes.len();
    if fixes > 0 {
        return format!(
            "No sign of a break-in, {fixes} thing{} to fix",
            plural(fixes)
        );
    }
    "No sign of a break-in in what was checked".into()
}

/// Named by a hash (FNV-1a) of the server, so host text never becomes part of a path.
fn file(server: &str) -> Result<PathBuf, String> {
    let hash = server.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    Ok(paths::config_dir()?
        .join("audit")
        .join(format!("{hash:016x}.json")))
}

pub fn load(server: &str) -> Result<Option<Saved>, String> {
    match std::fs::read(file(server)?) {
        Ok(bytes) => {
            let saved: Saved = serde_json::from_slice(&bytes)
                .map_err(|e| format!("The saved result is unreadable: {e}"))?;
            Ok((saved.server == server).then_some(saved))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save(saved: &Saved) -> Result<(), String> {
    let path = file(&saved.server)?;
    let folder = path.parent().ok_or("No folder for the result")?;
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec(saved).map_err(|e| e.to_string())?;
    paths::write_atomic(&path, &json).map_err(|e| e.to_string())
}

pub fn delete(server: &str) -> Result<(), String> {
    match std::fs::remove_file(file(server)?) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{attention, verdict, Saved};

    fn saved(lines: &[&str], complete: bool) -> Saved {
        Saved {
            complete,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            ..Saved::default()
        }
    }

    const ALICE: &str = "R\tpasswd\talice:x:1000:1000::/home/alice:/bin/bash";
    const BOB: &str = "R\tpasswd\tbob:x:1001:1001::/home/bob:/bin/bash";
    const KEY_A: &str = "R\tkey\t/home/alice/.ssh/authorized_keys\t256 SHA256:aaa a (ED25519)";
    const KEY_B: &str = "R\tkey\t/root/.ssh/authorized_keys\t256 SHA256:bbb b (ED25519)";
    const KEY_C: &str = "R\tkey\t/home/alice/.ssh/authorized_keys\t256 SHA256:ccc c (ED25519)";
    const OWN_KEYS: &str = "R\tseen\tkeys\t/home/alice/.ssh/authorized_keys";
    const ALL_KEYS: &str = "R\tseen\tkeys\t/";
    const OWN_CRON: &str = "R\tseen\tcron\t/var/spool/cron/crontabs/alice";
    const ALL_CRON: &str = "R\tseen\tcron\t/";
    const JOB_ALICE: &str = "R\tcron\t/var/spool/cron/crontabs/alice\t0 * * * * true";
    const JOB_ROOT: &str = "R\tcron\t/var/spool/cron/crontabs/root\t0 * * * * true";

    #[test]
    fn changes_are_reported_and_partial_checks_do_not_invent_them() {
        let mut first = saved(&[ALICE, KEY_A, OWN_KEYS], false);
        first.follow(None);
        assert_eq!(first.changes, None);

        // Root's key was only out of reach before.
        let mut full = saved(&[ALICE, BOB, KEY_A, KEY_B, ALL_KEYS], true);
        full.follow(Some(&first));
        assert_eq!(full.changes.as_ref().unwrap().len(), 1);
        assert!(full.changes.as_ref().unwrap()[0].starts_with("New User: bob"));

        let mut quick = saved(&[ALICE, BOB, KEY_A, OWN_KEYS], false);
        quick.follow(Some(&full));
        assert_eq!(quick.changes, Some(Vec::new()));

        let mut removed = saved(&[ALICE, KEY_A, KEY_B, ALL_KEYS], true);
        removed.follow(Some(&quick));
        assert_eq!(removed.changes.as_ref().unwrap().len(), 1);
        assert!(removed.changes.as_ref().unwrap()[0].starts_with("Gone User: bob"));
    }

    #[test]
    fn the_first_item_of_a_category_is_a_change_only_if_it_was_looked_at() {
        let mut empty = saved(&[ALICE, ALL_KEYS], true);
        empty.follow(None);
        let mut added = saved(&[ALICE, KEY_A, ALL_KEYS], true);
        added.follow(Some(&empty));
        assert_eq!(added.changes.as_ref().unwrap().len(), 1);
        assert!(added.changes.as_ref().unwrap()[0].starts_with("New SSH key"));

        let mut unread = saved(&[ALICE, "X\tSSH keys\tssh-keygen is not installed"], true);
        unread.follow(None);
        let mut read = saved(&[ALICE, KEY_A, ALL_KEYS], true);
        read.follow(Some(&unread));
        assert_eq!(read.changes, Some(Vec::new()));
    }

    #[test]
    fn what_the_first_full_check_adds_is_new_only_where_the_quick_one_looked() {
        let mut quick = saved(&[ALICE, KEY_A, OWN_KEYS, OWN_CRON], false);
        quick.follow(None);
        let lines = [
            ALICE, KEY_A, KEY_B, KEY_C, JOB_ALICE, JOB_ROOT, ALL_KEYS, ALL_CRON,
        ];
        let mut full = saved(&lines, true);
        full.follow(Some(&quick));
        let changes = full.changes.clone().unwrap();
        assert_eq!(changes.len(), 2, "{changes:?}");
        assert!(changes.iter().any(|c| c.contains("SHA256:ccc")));
        assert!(changes.iter().any(|c| c.contains("crontabs/alice")));

        // Once only.
        let mut again = saved(&lines, true);
        again.follow(Some(&full));
        assert_eq!(again.changes, Some(Vec::new()));
    }

    #[test]
    fn verdict_and_badge_follow_the_answers() {
        let report = saved(
            &["R\taccepted\t2026-01-02T03:04:05+00:00 h sshd[1]: Accepted publickey for a from 203.0.113.5 port 1 ssh2"],
            true,
        )
        .report();
        let mut marks = BTreeMap::new();
        assert_eq!(attention(&report, &marks), 1);
        assert!(verdict(&report, &marks).contains("1 IP needs your confirmation"));
        marks.insert("203.0.113.5".to_string(), false);
        assert_eq!(attention(&report, &marks), 1);
        assert!(verdict(&report, &marks).starts_with("Someone else"));
        marks.insert("203.0.113.5".to_string(), true);
        assert_eq!(attention(&report, &marks), 0);
        assert!(!verdict(&report, &marks).to_lowercase().contains("safe"));
    }
}
