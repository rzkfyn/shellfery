//! known_hosts: algorithm preference, verification and saving new keys.

use std::io::Write;
use std::path::Path;

use ssh2::{CheckResult, KnownHostFileKind, MethodType, Session};

/// Map an OpenSSH known_hosts key type to ordered candidate algorithms
fn map_key_type_to_algs(key_type: &str) -> &'static [&'static str] {
    match key_type {
        "ssh-rsa" => &["rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"],
        "ssh-ed25519" => &["ssh-ed25519"],
        "ecdsa-sha2-nistp256" => &["ecdsa-sha2-nistp256"],
        "ecdsa-sha2-nistp384" => &["ecdsa-sha2-nistp384"],
        "ecdsa-sha2-nistp521" => &["ecdsa-sha2-nistp521"],
        "rsa-sha2-512" => &["rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"],
        "rsa-sha2-256" => &["rsa-sha2-256", "rsa-sha2-512", "ssh-rsa"],
        _ => &[],
    }
}

/// Pure function to build the host key algorithm preference list.
/// Known key type algorithms come first, followed by remaining supported algorithms
/// in original order. Unrecognized/unsupported names are skipped and duplicates removed.
pub fn build_hostkey_preference(known_types: &[&str], supported_algs: &[&str]) -> String {
    let mut list: Vec<&str> = Vec::new();

    for &kt in known_types {
        for &alg in map_key_type_to_algs(kt) {
            if supported_algs.contains(&alg) && !list.contains(&alg) {
                list.push(alg);
            }
        }
    }

    for &alg in supported_algs {
        if !list.contains(&alg) {
            list.push(alg);
        }
    }

    list.join(",")
}

/// Parse known_hosts file content and collect key types for the specified host and port.
/// Plain `host` for port 22, `[host]:port` for other ports. Hashed `|1|` entries are skipped.
fn collect_known_key_types_from_str(content: &str, host: &str, port: u16) -> Vec<String> {
    let target = if port == 22 {
        host.to_string()
    } else {
        format!("[{}]:{}", host, port)
    };
    let alt_target_22 = if port == 22 {
        Some(format!("[{}]:22", host))
    } else {
        None
    };

    let mut key_types = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut tokens = trimmed.split_whitespace();
        let first = match tokens.next() {
            Some(t) => t,
            None => continue,
        };
        if first.starts_with("|1|") {
            continue;
        }

        let (host_patterns, key_type) = if first.starts_with('@') {
            let h = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            if h.starts_with("|1|") {
                continue;
            }
            let kt = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            (h, kt)
        } else {
            let kt = match tokens.next() {
                Some(t) => t,
                None => continue,
            };
            (first, kt)
        };

        let matches_host = host_patterns.split(',').any(|pattern| {
            pattern == target || alt_target_22.as_deref() == Some(pattern)
        });

        if matches_host && !key_types.iter().any(|k| k == key_type) {
            key_types.push(key_type.to_string());
        }
    }

    key_types
}

/// Helper called right before `handshake()`.
/// Reads known_hosts, finds known key types for `host:port`, and prioritizes
/// them via `sess.method_pref(MethodType::HostKey, ...)`.
/// Best effort: all failures are silently ignored, never failing the connection.
pub(super) fn prefer_known_host_key_algs(sess: &Session, host: &str, port: u16, known_hosts: Option<&Path>) {
    let Some(Ok(content)) = known_hosts.map(std::fs::read) else {
        return;
    };
    let known_types =
        collect_known_key_types_from_str(&String::from_utf8_lossy(&content), host, port);
    if known_types.is_empty() {
        return;
    }
    let supported = match sess.supported_algs(MethodType::HostKey) {
        Ok(algs) => algs,
        Err(_) => return,
    };
    let known_refs: Vec<&str> = known_types.iter().map(|s| s.as_str()).collect();
    let pref = build_hostkey_preference(&known_refs, &supported);
    if !pref.is_empty() {
        let _ = sess.method_pref(MethodType::HostKey, &pref);
    }
}

/// Append one line to known_hosts without rewriting what is already there.
/// Refuses to write if the existing file cannot be read.
fn append_known_host(path: &Path, line: &str) -> std::io::Result<()> {
    let existing = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut entry = String::new();
    if existing.last().is_some_and(|&b| b != b'\n') {
        entry.push('\n');
    }
    entry.push_str(line.trim_end());
    entry.push('\n');
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(entry.as_bytes())
}

/// Verify SSH host key against known_hosts (prevents MITM)
pub(super) fn verify_host_key(
    sess: &Session,
    host: &str,
    port: u16,
    known_hosts_path: Option<&Path>,
) -> Result<(), String> {
    let init = || {
        sess.known_hosts()
            .map_err(|e| format!("Failed to initialize known hosts: {}", e))
    };
    let mut known_hosts = init()?;

    if let Some(content) = known_hosts_path.and_then(|p| std::fs::read(p).ok()) {
        // Line by line: one entry libssh2 cannot parse must not hide the entries after it.
        for line in String::from_utf8_lossy(&content).lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                let _ = known_hosts.read_str(line, KnownHostFileKind::OpenSSH);
            }
        }
    }

    let (key, key_type) = sess
        .host_key()
        .ok_or_else(|| "Failed to get remote host key".to_string())?;

    match known_hosts.check_port(host, port, key) {
        CheckResult::Match => Ok(()),
        CheckResult::NotFound => {
            let host_entry = if port == 22 {
                host.to_string()
            } else {
                format!("[{}]:{}", host, port)
            };
            if let Some(path) = known_hosts_path {
                let mut fresh = init()?;
                let line = fresh
                    .add(
                        &host_entry,
                        key,
                        &format!("ShellFerry host key for {}:{}", host, port),
                        key_type.into(),
                    )
                    .and_then(|_| fresh.hosts())
                    .and_then(|hosts| match hosts.first() {
                        Some(h) => fresh.write_string(h, KnownHostFileKind::OpenSSH),
                        None => Ok(String::new()),
                    });
                match line {
                    Ok(line) if !line.is_empty() => {
                        if let Err(e) = append_known_host(path, &line) {
                            eprintln!("[ShellFerry] could not save host key: {}", e);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("[ShellFerry] could not save host key: {}", e),
                }
            }
            Ok(())
        }
        CheckResult::Mismatch => Err(format!(
            "Host key verification failed for {}:{}. Remote host identification has changed! Possible man-in-the-middle attack.",
            host, port
        )),
        CheckResult::Failure => Err(format!(
            "Host key check error for {}:{}",
            host, port
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn known_hosts_append_keeps_existing_content() {
        let dir = std::env::temp_dir().join(format!("shellferry-kh-{}", Uuid::new_v4()));
        let path = dir.join("known_hosts");
        append_known_host(&path, "a ssh-rsa AAAA\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "a ssh-rsa AAAA\n");

        // Comments, markers and unparseable lines stay; a missing newline is added.
        let old = "# mine\n@revoked * ssh-rsa BBBB\ngarbage";
        fs::write(&path, old).unwrap();
        append_known_host(&path, "b ssh-rsa CCCC").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{old}\nb ssh-rsa CCCC\n"));

        // Unreadable (a directory here): nothing is written.
        assert!(append_known_host(&dir, "c ssh-rsa DDDD").is_err());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_preference_rsa_only_known() {
        let supported = [
            "ssh-ed25519",
            "ecdsa-sha2-nistp256",
            "ecdsa-sha2-nistp384",
            "ecdsa-sha2-nistp521",
            "rsa-sha2-512",
            "rsa-sha2-256",
            "ssh-rsa",
        ];
        let pref = build_hostkey_preference(&["ssh-rsa"], &supported);
        assert!(pref.starts_with("rsa-sha2-512,rsa-sha2-256,ssh-rsa"));
        assert_eq!(
            pref,
            "rsa-sha2-512,rsa-sha2-256,ssh-rsa,ssh-ed25519,ecdsa-sha2-nistp256,ecdsa-sha2-nistp384,ecdsa-sha2-nistp521"
        );
    }

    #[test]
    fn test_preference_ed25519_known() {
        let supported = [
            "rsa-sha2-512",
            "rsa-sha2-256",
            "ssh-rsa",
            "ssh-ed25519",
        ];
        let pref = build_hostkey_preference(&["ssh-ed25519"], &supported);
        assert!(pref.starts_with("ssh-ed25519"));
        assert_eq!(
            pref,
            "ssh-ed25519,rsa-sha2-512,rsa-sha2-256,ssh-rsa"
        );
    }

    #[test]
    fn test_preference_unknown_and_unsupported_skipped() {
        let supported = ["ssh-rsa", "ssh-ed25519"];
        let pref = build_hostkey_preference(
            &["unknown-algo", "ssh-dss", "ssh-rsa"],
            &supported,
        );
        assert_eq!(pref, "ssh-rsa,ssh-ed25519");
    }

    #[test]
    fn test_preference_no_duplicates() {
        let supported = ["ssh-rsa", "rsa-sha2-512", "ssh-ed25519"];
        let pref = build_hostkey_preference(&["ssh-rsa", "ssh-rsa"], &supported);
        assert_eq!(pref, "rsa-sha2-512,ssh-rsa,ssh-ed25519");
        let items: Vec<&str> = pref.split(',').collect();
        let mut deduped = items.clone();
        deduped.dedup();
        assert_eq!(items, deduped);
    }

    #[test]
    fn test_preference_empty_known_list() {
        let supported = ["ssh-ed25519", "rsa-sha2-512", "ssh-rsa"];
        let pref = build_hostkey_preference(&[], &supported);
        assert_eq!(pref, "ssh-ed25519,rsa-sha2-512,ssh-rsa");
    }

    #[test]
    fn test_empty_known_list_no_preference() {
        let content = "43.129.54.11 ssh-rsa AAAA... OpenTerm\n";
        let types = collect_known_key_types_from_str(content, "different.host.com", 22);
        assert!(types.is_empty());
    }

    #[test]
    fn test_collect_known_key_types_formats() {
        let content = r#"
# Comment line
43.129.54.11 ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQC... OpenTerm host key
[43.129.54.11]:2222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5... non-standard port
|1|hashed123|salt456 ssh-rsa HASHED_KEY...
host1.com,host2.com ecdsa-sha2-nistp256 AAAAE2VjZHNh... multi-host
@cert-authority cert-host ssh-rsa CERT_KEY... marker
"#;
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 22),
            vec!["ssh-rsa"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 2222),
            vec!["ssh-ed25519"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "43.129.54.11", 8080),
            Vec::<String>::new()
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "host1.com", 22),
            vec!["ecdsa-sha2-nistp256"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "host2.com", 22),
            vec!["ecdsa-sha2-nistp256"]
        );
        assert_eq!(
            collect_known_key_types_from_str(content, "cert-host", 22),
            vec!["ssh-rsa"]
        );
    }
}
