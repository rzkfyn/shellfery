//! System, account and scheduled task checks.

use super::*;

pub(super) fn system(out: &mut Out, facts: &Facts) {
    if let Some(os) = facts.first("os") {
        let mut fields = os.split('\t');
        let (id, version) = (
            fields.next().unwrap_or_default(),
            fields.next().unwrap_or_default(),
        );
        if unsupported_os(id, version) {
            out.fix(
                false,
                "This system no longer gets security updates",
                fields.next().unwrap_or(id).to_string(),
                "Holes found from now on stay open.",
                "Plan an upgrade to a supported release.",
                None,
                os.replace('\t', " "),
            );
        }
    }
    if let Some(count) = facts
        .first("updates")
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|&n| n > 0)
    {
        out.fix(
            false,
            "Security updates are waiting",
            values::count(count, "package"),
            "These fix holes that are already public.",
            "Install them, then restart if asked.",
            Some("sudo apt update && sudo apt upgrade".into()),
            format!(
                "apt lists {} from a security repository",
                values::count(count, "upgrade")
            ),
        );
    }
    if facts.first("reboot").is_some() {
        let kernels = format!(
            "running {}, newest installed {}",
            facts.first("kernel").unwrap_or("?"),
            facts.first("newkernel").unwrap_or("?")
        );
        out.fix(
            false,
            "A restart is needed to finish updates",
            "The old version is still running",
            "Updated parts do nothing until the server restarts.",
            "Restart at a quiet moment.",
            Some("sudo reboot".into()),
            kernels,
        );
    }
    for path in facts.all("emptylog") {
        out.fix(
            true,
            "A log file is empty",
            path,
            "Intruders empty logs to remove their traces.",
            "Check whether log rotation explains it.",
            show(path),
            path,
        );
    }
    for path in facts.all("nohist") {
        out.fix(
            true,
            "Command history is switched off",
            path,
            "Turning history off hides what was typed.",
            "If you did not do this, look at the file and undo it.",
            show(path),
            path,
        );
    }
}

pub(super) fn accounts(out: &mut Out, facts: &Facts, used_keys: &BTreeSet<Option<String>>) {
    let mut roots = Vec::new();
    for line in facts.all("passwd") {
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, uid, _, _, _, shell] = fields[..] else {
            continue;
        };
        if uid == "0" {
            roots.push(name);
        }
        if !["nologin", "false", "sync", "halt", "shutdown"]
            .iter()
            .any(|s| shell.ends_with(s))
        {
            out.keep("users", format!("{name} (uid {uid}, {shell})"));
        }
    }
    for line in facts.all("group") {
        let mut fields = line.split(':');
        let group = fields.next().unwrap_or_default();
        for member in fields.nth(2).unwrap_or_default().split(',') {
            if !member.is_empty() {
                out.keep("users", format!("{member} in group {group}"));
            }
        }
    }
    for name in roots.iter().filter(|&&n| n != "root") {
        out.fix(
            true,
            format!("A second administrator account: {name}"),
            "It has user id 0, the same as root",
            "Such an account is a common back door.",
            "If you did not create it, lock it and check what it did.",
            safe_name(name).map(|n| format!("sudo passwd -l {n}")),
            format!("{name} has uid 0"),
        );
    }
    for name in facts.all("nopassword") {
        out.fix(
            false,
            format!("Account without a password: {name}"),
            "Its password field is empty",
            "Anyone who reaches a login prompt can use it.",
            "Set a password or lock the account.",
            safe_name(name).map(|n| format!("sudo passwd -l {n}")),
            format!("{name}: empty password field"),
        );
    }

    let mut registered = BTreeSet::new();
    let mut listed = Vec::new();
    for line in facts.all("key") {
        let Some((path, key)) = line.split_once('\t') else {
            continue;
        };
        let Some(fingerprint) = key.split_whitespace().nth(1) else {
            continue;
        };
        registered.insert(fingerprint.to_string());
        out.keep("keys", format!("{fingerprint} in {path}"));
        listed.push(format!("{path}: {key}"));
    }
    if !listed.is_empty() {
        out.info(
            "SSH keys that can log in",
            values::count(listed.len(), "key"),
            listed.join("\n"),
        );
    }
    out.report.single_key = registered.len() == 1
        && used_keys.len() == 1
        && used_keys
            .iter()
            .all(|k| k.as_ref().is_some_and(|k| registered.contains(k)));
    for line in facts.all("keyopt") {
        let (path, option) = line.split_once('\t').unwrap_or((line, ""));
        out.info("A key runs its own command at login", path, option);
    }
}

pub(super) fn cron(out: &mut Out, facts: &Facts) {
    let mut listed = Vec::new();
    for line in facts.all("cron") {
        let (file, job) = line.split_once('\t').unwrap_or(("crontab", line));
        out.keep("cron", format!("{file}: {job}"));
        listed.push(format!("{file}: {job}"));
        if risky_cron(job) && !provider_agent(job) {
            out.fix(
                true,
                "A scheduled task downloads or runs hidden code",
                file,
                "This is a usual way for malware to come back after it is removed.",
                "Read the task. Remove it if you did not add it.",
                read(file),
                job,
            );
        }
    }
    if !listed.is_empty() {
        out.info(
            "Scheduled tasks",
            values::count(listed.len(), "line"),
            listed.join("\n"),
        );
    }
}
