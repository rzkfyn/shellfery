//! Process and network checks.

use super::*;

pub(super) fn processes(out: &mut Out, facts: &Facts) {
    for line in facts.all("proc") {
        let mut fields = line.split_whitespace();
        let (Some(pid), Some(user)) = (fields.next(), fields.next()) else {
            continue;
        };
        let args = fields.collect::<Vec<_>>().join(" ");
        if suspicious_command(&args) {
            out.fix(
                true,
                "A suspicious program is running",
                format!("pid {pid}, user {user}"),
                WHY_PROCESS,
                HOW_PROCESS,
                inspect(pid),
                args.clone(),
            );
        }
        if args.starts_with('[') && args.ends_with(']') {
            let program = facts
                .all("exe")
                .filter_map(|l| l.split_once('\t'))
                .find(|(p, _)| *p == pid);
            if let Some((_, program)) = program {
                out.fix(
                    true,
                    "A program pretends to be part of the kernel",
                    format!("pid {pid}, user {user}"),
                    WHY_PROCESS,
                    HOW_PROCESS,
                    inspect(pid),
                    format!("{args} is really {program}"),
                );
            }
        }
    }
    let mut replaced = Vec::new();
    for (pid, program) in facts.all("exe").filter_map(|l| l.split_once('\t')) {
        let hidden_place = ["/tmp/", "/var/tmp/", "/dev/shm/", "/memfd:"]
            .iter()
            .any(|p| program.starts_with(p));
        if hidden_place {
            out.fix(
                true,
                "A program runs from a temporary place",
                program,
                WHY_PROCESS,
                HOW_PROCESS,
                inspect(pid),
                format!("pid {pid}: {program}"),
            );
        } else if program.ends_with("(deleted)") {
            replaced.push(format!("pid {pid}: {program}"));
        }
    }
    if !replaced.is_empty() {
        out.info(
            "Programs replaced since they started",
            "Usually an update; restarting the service clears it",
            replaced.join("\n"),
        );
    }
    for line in facts.all("hidden") {
        let (pid, args) = line.split_once('\t').unwrap_or((line, ""));
        out.fix(
            true,
            "A process is hidden from the process list",
            format!("pid {pid}"),
            "Only tampering tools hide processes.",
            HOW_PROCESS,
            inspect(pid),
            args,
        );
    }
    for line in facts.all("ldpreload") {
        let (pid, value) = line.split_once('\t').unwrap_or((line, ""));
        let library = value.trim_start_matches("LD_PRELOAD=");
        if ["/tmp/", "/dev/shm/", "/var/tmp/", "/home/"]
            .iter()
            .any(|p| library.contains(p))
        {
            out.fix(
                true,
                "A process loads an extra library from an unusual place",
                format!("pid {pid}"),
                "A preloaded library can change what a program does without changing the program.",
                HOW_PROCESS,
                inspect(pid),
                value,
            );
        } else {
            out.info(
                "A process loads an extra library",
                format!("pid {pid}"),
                value,
            );
        }
    }
}

pub(super) fn network(out: &mut Out, facts: &Facts, nopasswd_user: Option<&str>) {
    let users: BTreeMap<&str, &str> = facts
        .all("proc")
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some((fields.next()?, fields.next()?))
        })
        .collect();
    let mut nopasswd: BTreeSet<&str> = facts
        .all("sudoers")
        .filter(|l| l.contains("NOPASSWD") && l.trim_end().ends_with("ALL"))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    nopasswd.extend(nopasswd_user);
    nopasswd.remove("root");

    let mut open = Vec::new();
    let mut seen = BTreeSet::new();
    for port in facts.all("port").filter_map(parse_port) {
        // High UDP ports are one-off client sockets.
        if !listens_outside(&port.address) || (port.protocol == "udp" && port.port >= 32768) {
            continue;
        }
        if !seen.insert((port.protocol.clone(), port.port)) {
            continue;
        }
        out.keep("ports", format!("{} port {}", port.protocol, port.port));
        open.push(format!("{} {}  {}", port.protocol, port.port, port.name));
        let database = matches!(port.port, 3306 | 5432 | 6379 | 27017 | 9200 | 11211);
        if database
            && port.protocol == "tcp"
            && matches!(port.address.as_str(), "0.0.0.0" | "::" | "*")
        {
            out.fix(
                false,
                format!("A database port listens on every address: {}", port.port),
                if port.name.is_empty() { "unknown program".into() } else { port.name.clone() },
                "Databases open to the internet are attacked constantly. A provider firewall may block it, which cannot be seen from here.",
                "Make it listen on 127.0.0.1 only, or block the port in the firewall.",
                Some("sudo ufw status verbose".into()),
                format!("{} {}:{}", port.protocol, port.address, port.port),
            );
        }
        let user = port.pid.as_deref().and_then(|pid| users.get(pid)).copied();
        if let (Some(user), Some(pid)) = (user, port.pid.as_deref()) {
            if nopasswd.contains(user) && port.name != "sshd" {
                out.fix(
                    false,
                    format!("{} is a shortcut to root", port.name),
                    format!("Port {} is open and it runs as {user}, which can use sudo without a password", port.port),
                    "If this program is broken into, the attacker controls the whole server.",
                    "Run it as a separate user that has no sudo.",
                    pid.parse::<u32>().ok().map(|p| format!("ps -o user,pid,args -p {p}")),
                    format!("{} {}:{} \"{}\" user {user}", port.protocol, port.address, port.port, port.name),
                );
            }
        }
    }
    if !open.is_empty() {
        out.info(
            "Listening ports",
            format!("{} reachable from other machines", open.len()),
            open.join("\n"),
        );
    }
    for line in facts.all("promisc") {
        out.fix(
            false,
            "A network card takes in all traffic",
            line.split(':').nth(1).unwrap_or(line).trim(),
            "This mode is how network traffic is sniffed. Capture tools and some virtual machine hosts use it too.",
            "If you are not capturing packets yourself, find the program that did this.",
            Some("ip -d link show".into()),
            line,
        );
    }
    for line in facts.all("est") {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some((address, port)) = fields.get(3).and_then(|a| split_address(a)) else {
            continue;
        };
        if public_ip(address) && matches!(port, 3333 | 4444 | 5555 | 7777 | 14444 | 14433 | 45700) {
            out.fix(
                true,
                "A connection to a port miners use",
                format!("{address}:{port}"),
                WHY_PROCESS,
                HOW_PROCESS,
                Some("sudo ss -tnp state established".into()),
                line,
            );
        }
    }
}
