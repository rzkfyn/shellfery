//! Process and network checks.

use super::*;

/// Steps shown from a process up to the one that started it all.
const ANCESTORS: usize = 12;

/// What is known about each process, by pid.
struct Processes<'a> {
    /// User and command line.
    running: BTreeMap<&'a str, (&'a str, &'a str)>,
    parents: BTreeMap<&'a str, &'a str>,
    programs: BTreeMap<&'a str, &'a str>,
    /// Present but empty when nothing was open; missing when it could not be read.
    files: BTreeMap<&'a str, Vec<&'a str>>,
    connections: BTreeMap<&'a str, Vec<String>>,
}

impl<'a> Processes<'a> {
    fn new(facts: &'a Facts) -> Self {
        let pairs = |kind: &'a str| facts.all(kind).filter_map(|l| l.split_once('\t'));
        let mut files: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (pid, path) in pairs("fd") {
            let open = files.entry(pid).or_default();
            if !path.is_empty() {
                open.push(path);
            }
        }
        let mut connections: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for connection in facts.all("est").filter_map(parse_connection) {
            for pid in connection.pids {
                connections
                    .entry(pid)
                    .or_default()
                    .push(format!("{} port {}", connection.address, connection.port));
            }
        }
        Self {
            running: facts
                .all("proc")
                .filter_map(|line| {
                    let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
                    let (user, args) = rest.trim_start().split_once(char::is_whitespace)?;
                    Some((pid, (user, args.trim())))
                })
                .collect(),
            parents: pairs("parent").collect(),
            programs: pairs("exe").collect(),
            files,
            connections,
        }
    }

    fn label(&self, pid: &str) -> String {
        let args = self.running.get(pid).map_or("", |p| p.1);
        match args.split_whitespace().next() {
            Some(program) => format!("{} ({pid})", base_name(program)),
            None => format!("pid {pid}"),
        }
    }

    /// The processes above this one, the oldest first.
    fn started_by(&self, pid: &str) -> String {
        let mut chain = Vec::new();
        let mut pid = pid;
        while let Some(parent) = self.parents.get(pid).copied() {
            if matches!(parent, "" | "0") || chain.len() == ANCESTORS || chain.contains(&parent) {
                break;
            }
            chain.push(parent);
            pid = parent;
        }
        match chain[..] {
            [] => "unknown".into(),
            // Whatever loses its parent is handed to pid 1.
            ["1"] => format!("{}, or a program that has ended", self.label("1")),
            _ => {
                let names: Vec<String> = chain.iter().rev().map(|p| self.label(p)).collect();
                names.join(" > ")
            }
        }
    }

    /// The evidence, then who started the process and what it has open.
    fn details(&self, pid: &str, evidence: &str) -> String {
        let mut lines = vec![evidence.to_string(), String::new()];
        lines.push(format!("Started by: {}", self.started_by(pid)));
        if let Some((user, _)) = self.running.get(pid) {
            lines.push(format!("User: {user}"));
        }
        if let Some(program) = self.programs.get(pid) {
            lines.push(format!("Program file: {program}"));
        }
        match self.files.get(pid).map(Vec::as_slice) {
            None => lines.push("Open files: could not be read".into()),
            Some([]) => lines.push("Open files: none".into()),
            Some(files) => {
                lines.push("Open files:".into());
                lines.extend(files.iter().map(|f| format!("  {f}")));
            }
        }
        if let Some(connections) = self.connections.get(pid) {
            lines.push("Connected to:".into());
            lines.extend(connections.iter().take(20).map(|c| format!("  {c}")));
            if connections.len() > 20 {
                lines.push(format!("  and {} more", connections.len() - 20));
            }
        }
        lines.join("\n")
    }
}

pub(super) fn processes(out: &mut Out, facts: &Facts) {
    let known = Processes::new(facts);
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
                known.details(pid, &args),
            );
        }
        if args.starts_with('[') && args.ends_with(']') {
            if let Some(program) = known.programs.get(pid) {
                out.fix(
                    true,
                    "A program pretends to be part of the kernel",
                    format!("pid {pid}, user {user}"),
                    WHY_PROCESS,
                    HOW_PROCESS,
                    inspect(pid),
                    known.details(pid, &format!("{args} is really {program}")),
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
                known.details(pid, &format!("pid {pid}: {program}")),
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
            known.details(pid, args),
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
                known.details(pid, value),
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

pub(super) fn network(out: &mut Out, facts: &Facts, client_ip: &str, nopasswd_user: Option<&str>) {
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
    connections(out, facts, client_ip);
}

/// Who the server is talking to outside its own network.
fn connections(out: &mut Out, facts: &Facts, client_ip: &str) {
    let known = Processes::new(facts);
    let listening: BTreeSet<u16> = facts
        .all("port")
        .filter_map(parse_port)
        .filter(|p| p.protocol == "tcp")
        .map(|p| p.port)
        .collect();
    let mut groups: BTreeMap<(&str, String, &str), usize> = BTreeMap::new();
    for line in facts.all("est") {
        let Some(connection) = parse_connection(line) else {
            continue;
        };
        let Connection { address, port, .. } = connection;
        if !public_ip(address) {
            continue;
        }
        let way = if listening.contains(&connection.local_port) {
            format!("in, to port {}", connection.local_port)
        } else {
            format!("out, to port {port}")
        };
        *groups.entry((address, way, connection.name)).or_default() += 1;
        if MINER_PORTS.contains(&port) && !listening.contains(&connection.local_port) {
            out.fix(
                true,
                "A connection to a port miners use",
                format!("{address}:{port}"),
                WHY_PROCESS,
                HOW_PROCESS,
                Some("sudo ss -tnp state established".into()),
                match connection.pids.first() {
                    Some(pid) => known.details(pid, line),
                    None => line.to_string(),
                },
            );
        }
    }
    if groups.is_empty() {
        return;
    }
    let addresses: BTreeSet<&str> = groups.keys().map(|(address, ..)| *address).collect();
    let mut rows: Vec<_> = groups.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1));
    let rows: Vec<String> = rows
        .into_iter()
        .map(|((address, way, name), n)| {
            let name = if name.is_empty() {
                "unknown program"
            } else {
                name
            };
            let mine = if *address == client_ip {
                ", this computer"
            } else {
                ""
            };
            format!("{address}  {name}  {way}, {}{mine}", count(n, "connection"))
        })
        .collect();
    out.info(
        "Active connections",
        format!(
            "{} on the internet at the time of the check",
            if addresses.len() == 1 {
                "1 address".to_string()
            } else {
                format!("{} addresses", addresses.len())
            }
        ),
        rows.join("\n"),
    );
}
