//! Parsing and validation of values that came from the server.

use std::net::IpAddr;

/// "1 key", "2 keys".
pub fn count(n: impl ToString, noun: &str) -> String {
    let n = n.to_string();
    let s = if n == "1" { "" } else { "s" };
    format!("{n} {noun}{s}")
}

/// A path safe to put between single quotes in a command.
pub fn safe_path(path: &str) -> Option<&str> {
    (path.starts_with('/')
        && path.len() < 300
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ._/@+=:,-".contains(c)))
    .then_some(path)
}

pub fn safe_name(name: &str) -> Option<&str> {
    let mut chars = name.chars();
    let first = chars.next()?;
    ((first.is_ascii_alphabetic() || first == '_')
        && name.len() <= 32
        && chars.all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)))
    .then_some(name)
}

pub(super) fn show(path: &str) -> Option<String> {
    safe_path(path).map(|p| format!("sudo ls -l -- '{p}'"))
}

pub(super) fn read(path: &str) -> Option<String> {
    safe_path(path).map(|p| format!("sudo cat -- '{p}'"))
}

pub(super) fn inspect(pid: &str) -> Option<String> {
    let pid: u32 = pid.parse().ok()?;
    Some(format!("sudo ls -l /proc/{pid}/exe /proc/{pid}/cwd"))
}

/// Reachable from the internet, as far as the address itself says.
pub(super) fn public_ip(text: &str) -> bool {
    match text.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                // Carrier-grade NAT, which VPN meshes use.
                || (a == 100 && (64..128).contains(&b)))
        }
        Ok(IpAddr::V6(ip)) => {
            !(ip.is_loopback()
                || ip.is_unspecified()
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                || (ip.segments()[0] & 0xffc0) == 0xfe80)
        }
        Err(_) => false,
    }
}

/// `address:port` as `ss` prints it: `0.0.0.0:22`, `[::]:22`, `*:22`, `127.0.0.53%lo:53`.
pub(super) fn split_address(text: &str) -> Option<(&str, u16)> {
    let (address, port) = text.rsplit_once(':')?;
    let address = address.trim_start_matches('[').trim_end_matches(']');
    let address = address.split('%').next().unwrap_or(address);
    Some((
        address.strip_prefix("::ffff:").unwrap_or(address),
        port.parse().ok()?,
    ))
}

/// An established connection as `ss` prints it without the state column.
pub(super) struct Connection<'a> {
    pub(super) local_port: u16,
    pub(super) address: &'a str,
    pub(super) port: u16,
    /// Empty when this run may not see whose it is.
    pub(super) name: &'a str,
    pub(super) pids: Vec<&'a str>,
}

pub(super) fn parse_connection(line: &str) -> Option<Connection<'_>> {
    let mut fields = line.split_whitespace();
    let (_, local_port) = split_address(fields.nth(2)?)?;
    let (address, port) = split_address(fields.next()?)?;
    let users = line.split_once("users:").map_or("", |(_, users)| users);
    Some(Connection {
        local_port,
        address,
        port,
        name: users.split('"').nth(1).unwrap_or_default(),
        pids: users
            .split("pid=")
            .skip(1)
            .filter_map(|rest| rest.split(',').next())
            .collect(),
    })
}

pub(super) fn listens_outside(address: &str) -> bool {
    !(address.starts_with("127.") || address == "::1")
}

pub(super) struct Port {
    pub(super) protocol: String,
    pub(super) address: String,
    pub(super) port: u16,
    pub(super) name: String,
    pub(super) pid: Option<String>,
}

pub(super) fn parse_port(line: &str) -> Option<Port> {
    let mut fields = line.split_whitespace();
    let protocol = fields.next()?.to_string();
    let (address, port) = split_address(fields.nth(3)?)?;
    let users = fields.find(|f| f.starts_with("users:")).unwrap_or_default();
    Some(Port {
        protocol,
        address: address.to_string(),
        port,
        name: users.split('"').nth(1).unwrap_or_default().to_string(),
        pid: users
            .split("pid=")
            .nth(1)
            .and_then(|rest| rest.split(',').next())
            .map(String::from),
    })
}

/// Agents cloud providers install, which run as root and fetch their own updates.
pub(super) fn provider_agent(text: &str) -> bool {
    [
        "/usr/local/qcloud/",
        "/usr/local/aegis/",
        "/usr/local/cloudmonitor/",
        "/usr/local/share/aliyun",
        "amazon-ssm-agent",
        "google-cloud",
        "google_guest_agent",
        "walinuxagent",
        "/opt/digitalocean/",
        "/usr/local/hwclouds",
        "/usr/local/telescope/",
    ]
    .iter()
    .any(|p| text.contains(p))
}

pub(super) fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Ports mining pools and their proxies usually listen on.
pub(super) const MINER_PORTS: [u16; 7] = [3333, 4444, 5555, 7777, 14444, 14433, 45700];

pub(super) const MINERS: [&str; 14] = [
    "xmrig",
    "xmr-stak",
    "kinsing",
    "kdevtmpfsi",
    "kthreaddi",
    "minerd",
    "cpuminer",
    "nanominer",
    "lolminer",
    "nbminer",
    "phoenixminer",
    "xorddos",
    "dofloo",
    "gafgyt",
];

/// A miner or a shell wired to the network. Looks at whole words, so `ssh -i` is not `sh -i`.
pub(super) fn suspicious_command(args: &str) -> bool {
    let words: Vec<&str> = args.split_whitespace().collect();
    let lower = args.to_ascii_lowercase();
    let program = words.first().map(|w| base_name(w)).unwrap_or_default();
    let has = |flag: &str| words.iter().skip(1).any(|w| *w == flag);
    MINERS.iter().any(|n| base_name_matches(&words, n))
        || lower.contains("stratum+")
        || lower.contains("/dev/tcp/")
        || lower.contains("/dev/udp/")
        || (matches!(program, "nc" | "ncat" | "netcat") && has("-e"))
        || (program == "socat" && (lower.contains("exec:") || lower.contains("system:")))
        || ((lower.contains("curl ") || lower.contains("wget "))
            && (lower.contains("| sh")
                || lower.contains("| bash")
                || lower.contains("|sh")
                || lower.contains("|bash")))
}

pub(super) fn base_name_matches(words: &[&str], name: &str) -> bool {
    words
        .iter()
        .take(2)
        .any(|w| base_name(w).to_ascii_lowercase().starts_with(name))
}

pub(super) fn risky_cron(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let download = lower.contains("curl ") || lower.contains("wget ");
    let piped = ["|sh", "| sh", "|bash", "| bash"]
        .iter()
        .any(|p| lower.contains(p));
    (download && piped)
        || lower.contains("base64 -d")
        || lower.contains("/dev/tcp/")
        || lower.contains("nc -e")
        || lower.contains(" /tmp/")
        || lower.contains("/dev/shm/")
}

/// `alias ls='ls --color=auto'` keeps the command; `alias ls=/tmp/x` replaces it.
pub(super) fn alias_replaces(line: &str) -> bool {
    let Some((_, rest)) = line.split_once("alias ") else {
        return false;
    };
    let Some((name, value)) = rest.split_once('=') else {
        return false;
    };
    let value = value.trim().trim_matches(|c| c == '\'' || c == '"');
    let first = value.split_whitespace().next().unwrap_or_default();
    first != name.trim()
}

/// End of standard support, as far as this release knows.
pub(super) fn unsupported_os(id: &str, version: &str) -> bool {
    match id {
        "ubuntu" => [
            "14.04", "16.04", "18.04", "18.10", "19.04", "19.10", "20.04", "20.10", "21.04",
            "21.10", "22.10", "23.04", "23.10", "24.10", "25.04",
        ]
        .contains(&version),
        "debian" => version.parse::<u32>().is_ok_and(|v| v <= 10),
        "centos" => version.parse::<u32>().is_ok_and(|v| v <= 8),
        _ => false,
    }
}
