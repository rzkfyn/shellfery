//! What the probe's facts mean. Severity is decided here, not on the server, so it can be tested
//! and the server's text is never run.

mod files;
mod host;
mod running;
#[cfg(test)]
mod tests;
mod values;

use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;

use self::files::{files, services};
use self::host::{accounts, cron, system};
use self::running::{network, processes};
pub use self::values::count;
use self::values::*;

/// Raw lines of one run: `R`, `X` records from `probe.sh`.
#[derive(Default)]
pub struct Facts {
    records: Vec<(String, String)>,
    pub unchecked: Vec<(String, String)>,
}

impl Facts {
    pub fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut facts = Facts::default();
        for line in lines {
            let mut parts = line.splitn(3, '\t');
            match (parts.next(), parts.next(), parts.next()) {
                (Some("R"), Some(kind), Some(data)) => {
                    facts.records.push((kind.into(), data.into()))
                }
                (Some("X"), Some(check), Some(reason)) => {
                    let item = (check.to_string(), reason.to_string());
                    if !facts.unchecked.contains(&item) {
                        facts.unchecked.push(item);
                    }
                }
                _ => {}
            }
        }
        facts
    }

    pub fn all<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a str> {
        self.records
            .iter()
            .filter(move |(k, _)| k == kind)
            .map(|(_, data)| data.as_str())
    }

    fn first(&self, kind: &str) -> Option<&str> {
        self.records
            .iter()
            .find(|(k, _)| k == kind)
            .map(|(_, data)| data.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub title: String,
    pub summary: String,
    pub why: &'static str,
    pub how: &'static str,
    /// From a fixed template; safe to type into a terminal (no Enter).
    pub command: Option<String>,
    pub evidence: String,
    /// Looks like someone got in, not just a weak setting.
    pub intrusion: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub ip: String,
    pub count: u32,
    pub first: String,
    pub last: String,
    pub users: BTreeSet<String>,
    pub methods: BTreeSet<String>,
    pub this_computer: bool,
}

/// What is compared between checks, per category.
pub type Snapshot = BTreeMap<String, BTreeSet<String>>;

#[derive(Default)]
pub struct Report {
    pub date: String,
    pub logins: Vec<Login>,
    pub fixes: Vec<Finding>,
    pub info: Vec<Finding>,
    pub unchecked: Vec<(String, String)>,
    pub snapshot: Snapshot,
    /// Per category, the files this run could have found entries in; one ending in `/` stands for
    /// everything under it.
    pub seen: Snapshot,
    /// Every login used one key and only that key is registered.
    pub single_key: bool,
}

struct Out {
    report: Report,
}

impl Out {
    #[allow(clippy::too_many_arguments)]
    fn fix(
        &mut self,
        intrusion: bool,
        title: impl Into<String>,
        summary: impl Into<String>,
        why: &'static str,
        how: &'static str,
        command: Option<String>,
        evidence: impl Into<String>,
    ) {
        self.report.fixes.push(Finding {
            title: title.into(),
            summary: summary.into(),
            why,
            how,
            command,
            evidence: evidence.into(),
            intrusion,
        });
    }

    fn info(
        &mut self,
        title: impl Into<String>,
        summary: impl Into<String>,
        evidence: impl Into<String>,
    ) {
        self.report.info.push(Finding {
            title: title.into(),
            summary: summary.into(),
            why: "",
            how: "",
            command: None,
            evidence: evidence.into(),
            intrusion: false,
        });
    }

    fn keep(&mut self, category: &str, item: String) {
        self.report
            .snapshot
            .entry(category.into())
            .or_default()
            .insert(item);
    }
}

/// `2026-01-02T03:04:05+00:00 host sshd[1]: Accepted publickey for bob from 192.0.2.1 port 5 ssh2: ED25519 SHA256:x`
fn parse_login(line: &str) -> Option<(String, String, String, String, Option<String>)> {
    let (head, rest) = line.split_once(": Accepted ")?;
    let mut words = rest.split_whitespace();
    let method = words.next()?.to_string();
    (words.next()? == "for").then_some(())?;
    let user = words.next()?.to_string();
    (words.next()? == "from").then_some(())?;
    let ip: IpAddr = words.next()?.parse().ok()?;
    let fingerprint = words.find(|w| w.starts_with("SHA256:")).map(String::from);
    let mut head = head.split_whitespace();
    let first = head.next()?;
    // ISO from the journal and new syslogs, "Jan 2 03:04:05" from old ones.
    let time = if first.contains('T') {
        first.get(..16)?.replace('T', " ")
    } else {
        format!("{first} {} {}", head.next()?, head.next()?)
    };
    Some((time, method, user, ip.to_string(), fingerprint))
}

const WHY_PROCESS: &str = "Programs like this are how intruders mine coins or keep a way back in.";
const HOW_PROCESS: &str = "Find out where it came from before stopping it. If you did not start it, assume the server is compromised.";
const WHY_FILE: &str = "Files that differ from what packages installed can hide a back door.";
const HOW_FILE: &str =
    "Check what the file is and who changed it. Reinstall the package if you did not.";

/// Turns facts into the page. `client_ip` is the address this computer connects from;
/// `nopasswd_user` is the signed-in user when sudo asks them for no password.
pub fn analyze(facts: &Facts, client_ip: &str, nopasswd_user: Option<&str>) -> Report {
    let mut out = Out {
        report: Report {
            date: facts.first("date").unwrap_or_default().to_string(),
            unchecked: facts.unchecked.clone(),
            ..Report::default()
        },
    };
    let failed: BTreeMap<&str, u32> = facts
        .all("failed")
        .filter_map(|l| {
            let (ip, count) = l.split_once('\t')?;
            Some((ip, count.parse().ok()?))
        })
        .collect();
    let keys = logins(&mut out, facts, client_ip, &failed);
    system(&mut out, facts);
    accounts(&mut out, facts, &keys);
    cron(&mut out, facts);
    processes(&mut out, facts);
    network(&mut out, facts, client_ip, nopasswd_user);
    files(&mut out, facts);
    services(&mut out, facts);
    // A category with a readable source was looked at, even when nothing was in it.
    for (category, source) in facts.all("seen").filter_map(|l| l.split_once('\t')) {
        let sources = out.report.seen.entry(category.into()).or_default();
        sources.insert(source.into());
        out.report.snapshot.entry(category.into()).or_default();
    }
    for category in looked(facts) {
        out.report.snapshot.entry(category.into()).or_default();
    }
    out.report
}

/// The categories this run really read. One of these with nothing in it was empty; one that is
/// missing from the snapshot was never checked or could not be read.
fn looked(facts: &Facts) -> Vec<&'static str> {
    let mut categories = Vec::new();
    if facts.first("passwd").is_some() {
        categories.push("users");
    }
    // This SSH connection is a port, so no record at all means `ss` gave nothing.
    if facts.first("port").is_some() {
        categories.push("ports");
    }
    // Sent by the full check with a package manager, after it has listed the files.
    if facts.first("suidskipped").is_some() {
        categories.push("suid");
    }
    categories
}

/// Returns the key fingerprints used to log in, `None` among them for other methods.
fn logins(
    out: &mut Out,
    facts: &Facts,
    client_ip: &str,
    failed: &BTreeMap<&str, u32>,
) -> BTreeSet<Option<String>> {
    let mut by_ip: Vec<Login> = Vec::new();
    let mut keys = BTreeSet::new();
    for (time, method, user, ip, fingerprint) in facts.all("accepted").filter_map(parse_login) {
        keys.insert(fingerprint);
        let index = by_ip.iter().position(|l| l.ip == ip).unwrap_or_else(|| {
            by_ip.push(Login {
                this_computer: ip == client_ip,
                ip,
                count: 0,
                first: time.clone(),
                last: time.clone(),
                users: BTreeSet::new(),
                methods: BTreeSet::new(),
            });
            by_ip.len() - 1
        });
        let login = &mut by_ip[index];
        login.count += 1;
        login.last = time;
        login.users.insert(user);
        login.methods.insert(method);
    }
    by_ip.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.ip.cmp(&b.ip)));

    for login in &by_ip {
        let tries = failed.get(login.ip.as_str()).copied().unwrap_or(0);
        if tries >= 10 && !login.this_computer && login.methods.contains("password") {
            out.fix(
                true,
                format!("{} guessed a password", login.ip),
                format!("{tries} failed attempts, then a successful password login"),
                "A run of failures followed by success is how password guessing looks.",
                "If this was not you, change that password, turn password login off and check for new keys and users.",
                Some("sudoedit /etc/ssh/sshd_config".into()),
                format!("{}: {tries} failed, {} accepted, first {}", login.ip, login.count, login.first),
            );
        }
    }
    let total: u32 = failed.values().sum();
    if total > 0 {
        let mut top: Vec<_> = failed.iter().collect();
        top.sort_by(|a, b| b.1.cmp(a.1));
        out.info(
            "Failed login attempts",
            format!(
                "{} in 14 days. Attempts that never succeed are normal for a server on the internet.",
                count(total, "failed log line")
            ),
            top.iter()
                .take(10)
                .map(|(ip, n)| format!("{ip}  {n}"))
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    out.report.logins = by_ip;
    keys
}
