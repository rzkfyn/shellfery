//! File and service checks.

use super::*;

pub(super) fn files(out: &mut Out, facts: &Facts) {
    if let Some(value) = facts.first("preload") {
        out.fix(
            true,
            "A library is forced into every program",
            "/etc/ld.so.preload is not empty",
            "Rootkits use this file to hide themselves.",
            HOW_FILE,
            Some("sudo cat /etc/ld.so.preload".into()),
            value,
        );
    }
    for line in facts.all("alias").filter(|l| alias_replaces(l)) {
        let path = line.split(':').next().unwrap_or_default();
        out.fix(
            true,
            "An important command is replaced by an alias",
            path,
            "A replaced sudo or ls can steal passwords or hide files.",
            "Remove the alias if you did not add it.",
            read(path),
            line,
        );
    }
    for path in facts.all("loginscript") {
        out.info("A login script downloads something", path, path);
    }
    for line in facts.all("pam") {
        if !provider_agent(line) {
            let path = line.split(':').next().unwrap_or_default();
            out.fix(
                true,
                "Sign-in runs an extra program",
                path,
                "pam_exec can copy every password that is typed.",
                "Check the program it runs.",
                read(path),
                line,
            );
        }
    }
    for line in facts.all("suid") {
        let (path, package) = line.split_once('\t').unwrap_or((line, "-"));
        out.keep("suid", path.to_string());
        if package == "-" && !provider_agent(path) {
            out.fix(
                true,
                "A program with root rights that no package installed",
                path,
                "SUID files run as their owner. An unknown one is a classic back door.",
                HOW_FILE,
                show(path),
                path,
            );
        }
    }
    for line in facts.all("pkgmod") {
        let path = line.find('/').map(|i| &line[i..]).unwrap_or(line);
        let program = ["/bin/", "/sbin/", "/lib/security/"]
            .iter()
            .any(|p| path.contains(p))
            || path.ends_with(".so");
        if program && !provider_agent(path) {
            out.fix(
                true,
                "A system file differs from its package",
                path,
                WHY_FILE,
                HOW_FILE,
                show(path),
                line,
            );
        } else {
            out.info("A packaged file was changed", path, line);
        }
    }
    for path in facts.all("immutable") {
        out.fix(
            false,
            "A system file is locked against changes",
            path,
            "Intruders lock their files so they cannot be removed. Some hardening tools do the same.",
            "If you did not lock it, check what the file is before unlocking it.",
            safe_path(path).map(|p| format!("sudo lsattr -d -- '{p}'")),
            path,
        );
    }
    for path in facts.all("webshell") {
        out.fix(
            true,
            "A web file looks like a remote control script",
            path,
            "A web shell lets anyone run commands through your website.",
            "Read it. If it is not yours, take the site offline and check how it got there.",
            read(path),
            path,
        );
    }
    for path in facts.all("worldwritable") {
        out.fix(
            false,
            "Anyone on the server can change this",
            path,
            "Any user, including a broken-into service, could alter it.",
            "Remove write permission for others.",
            safe_path(path).map(|p| format!("sudo chmod o-w -- '{p}'")),
            path,
        );
    }
    for (kind, title) in [
        ("tmpfile", "Programs and hidden files in temporary folders"),
        ("recent", "Startup files changed in the last 30 days"),
    ] {
        let lines: Vec<&str> = facts.all(kind).collect();
        if !lines.is_empty() {
            out.info(title, count(lines.len(), "file"), lines.join("\n"));
        }
    }
    if let Some(skipped) = facts.first("suidskipped").filter(|&n| n != "0") {
        out.report.unchecked.push((
            "Programs inside containers".into(),
            format!(
                "{} in container storage {} counted, not inspected.",
                count(skipped, "SUID file"),
                if skipped == "1" { "was" } else { "were" }
            ),
        ));
    }
}

pub(super) fn services(out: &mut Out, facts: &Facts) {
    let sshd: BTreeMap<&str, &str> = facts
        .all("sshd")
        .filter_map(|l| l.split_once(' '))
        .collect();
    let on = |key: &str| sshd.get(key) == Some(&"yes");
    if on("permitemptypasswords") {
        out.fix(
            false,
            "SSH accepts empty passwords",
            "PermitEmptyPasswords yes",
            "An account without a password can be used from anywhere.",
            "Set PermitEmptyPasswords no, then reload SSH.",
            Some("sudoedit /etc/ssh/sshd_config".into()),
            "permitemptypasswords yes",
        );
    }
    if on("permitrootlogin") && on("passwordauthentication") {
        out.fix(
            false,
            "Root can log in with a password",
            "Guessing one password would give away the server",
            "Bots try root passwords all day.",
            "Set PermitRootLogin prohibit-password or PasswordAuthentication no, then reload SSH.",
            Some("sudoedit /etc/ssh/sshd_config".into()),
            "permitrootlogin yes\npasswordauthentication yes",
        );
    } else if on("passwordauthentication") {
        out.info(
            "Password login is on",
            "Keys are safer than passwords",
            "passwordauthentication yes",
        );
    }
    if facts.first("firewall") == Some("inactive") {
        out.fix(
            false,
            "The firewall is off",
            "Every listening port is reachable unless your provider blocks it",
            "A firewall limits what a mistake can expose.",
            "Allow SSH first, then turn it on.",
            Some("sudo ufw allow OpenSSH && sudo ufw enable".into()),
            "ufw status: inactive",
        );
    }
    let scans: Vec<String> = facts
        .all("fw")
        .filter_map(|l| {
            let mut fields = l.split('\t');
            Some(format!(
                "{}  {}, {}",
                fields.next()?,
                count(fields.next()?, "packet"),
                count(fields.next()?, "port")
            ))
        })
        .collect();
    if !scans.is_empty() {
        out.info(
            "Scanners blocked by the firewall",
            format!("{} in 14 days", count(scans.len(), "busiest source")),
            scans.join("\n"),
        );
    }
    for line in facts.all("container") {
        if line.contains("privileged=true")
            || line.contains("docker.sock")
            || line.contains(" /:")
            || line.contains("=/:")
        {
            if !provider_agent(line) {
                out.fix(
                    false,
                    "A container can take over the server",
                    line.split_whitespace().next().unwrap_or_default().trim_start_matches('/'),
                    "A privileged container, or one holding the Docker socket or the whole disk, is as powerful as root.",
                    "Remove those rights unless the container needs them.",
                    Some("docker ps".into()),
                    line,
                );
            }
        }
    }
    for line in facts.all("pghba") {
        let path = line.split(':').next().unwrap_or_default();
        out.fix(
            false,
            "PostgreSQL trusts too much",
            path,
            "This rule lets any address try, or lets users in without a password.",
            "Limit the address and require scram-sha-256.",
            read(path),
            line,
        );
    }
    for user in facts.all("mysqlany") {
        out.fix(
            false,
            format!("MySQL user {user} may connect from anywhere"),
            "Host is %",
            "A leaked password works from any computer.",
            "Limit the account to the hosts that need it.",
            Some("sudo mysql -e \"select user,host from mysql.user\"".into()),
            format!("{user}@%"),
        );
    }
    for path in facts.all("redisnopass") {
        out.fix(
            false,
            "Redis has no password",
            path,
            "An open Redis is a well-known way to take over a server.",
            "Set requirepass and bind to 127.0.0.1.",
            read(path),
            "no requirepass or user with a password",
        );
    }
}
