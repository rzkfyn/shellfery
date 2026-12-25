//! Which history lines look like they hold a secret. Errs on the side of hiding.

const KEYWORDS: [&str; 9] = [
    "password",
    "passwd",
    "_pwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "api-key",
    "private_key",
];

fn names_secret(name: &str) -> bool {
    KEYWORDS.iter().any(|k| name.contains(k)) || name.ends_with("access_key")
}

/// `NAME=value`, `--name=value` and `"name": value` with a secret-sounding name.
fn assigns_secret(text: &str) -> bool {
    text.match_indices(['=', ':']).any(|(at, _)| {
        let name = text[..at].trim_end_matches(['"', '\'']);
        let start = name
            .rfind(|c: char| !c.is_ascii_alphanumeric() && !"_-.".contains(c))
            .map_or(0, |i| i + 1);
        let value = text[at + 1..].trim_start_matches([' ', '"', '\'', '=']);
        !value.is_empty() && names_secret(&name[start..])
    })
}

/// `scheme://user:pass@host`
fn url_with_password(text: &str) -> bool {
    text.match_indices("://").any(|(at, _)| {
        let authority = text[at + 3..]
            .split(|c: char| c.is_whitespace() || "/\"'".contains(c))
            .next()
            .unwrap_or_default();
        authority
            .rsplit_once('@')
            .is_some_and(|(user, _)| user.contains(':'))
    })
}

pub fn looks_secret(command: &str) -> bool {
    let lower = command.to_lowercase();
    if lower.contains("authorization:")
        || lower.contains("private key-----")
        || assigns_secret(&lower)
        || url_with_password(&lower)
    {
        return true;
    }
    // Words as typed: `-u` and `-U` are different flags.
    let words: Vec<&str> = command.split_whitespace().collect();
    let program = |name: &str| words.iter().any(|w| w.rsplit('/').next() == Some(name));
    let curl = program("curl");
    let mysql = ["mysql", "mysqldump", "mariadb"].iter().any(|p| program(p));
    program("sshpass")
        || words.iter().any(|&w| {
            let long = w.starts_with("--")
                && names_secret(&w.to_lowercase())
                // These only say where to read it from.
                && !w.ends_with("stdin")
                && !w.ends_with("file");
            let user = curl
                && (w.starts_with("--user")
                    || (w.starts_with('-') && !w.starts_with("--") && w.contains('u')));
            let inline = mysql && w.starts_with("-p") && w.len() > 2;
            long || user || inline
        })
}

#[cfg(test)]
mod tests {
    use super::looks_secret;

    #[test]
    fn secrets_are_recognised() {
        for command in [
            "export PASSWORD=x",
            "DB_PWD='x y' ./run",
            "AWS_SECRET_ACCESS_KEY=abc aws s3 ls",
            "export GITHUB_TOKEN=abc",
            "tool --api-key abc",
            "tool --password=abc",
            r#"echo '{"token": "abc"}'"#,
            "git clone https://user:pass@example.com/r.git",
            "sshpass -p x ssh host",
            "curl -u a:b https://example.com",
            "curl -sSu a:b https://example.com",
            "/usr/bin/curl --user a:b https://example.com",
            "curl -H 'Authorization: Bearer abc' https://example.com",
            "mysql -uroot -phunter2",
            "cat <<EOF\n-----BEGIN RSA PRIVATE KEY-----",
        ] {
            assert!(looks_secret(command), "{command}");
        }
    }

    #[test]
    fn ordinary_commands_are_kept() {
        for command in [
            "passwd",
            "cd $PWD",
            "docker run -v $PWD:/app image",
            "docker login --password-stdin",
            "git clone https://user@example.com/r.git",
            "ssh user@example.com",
            "curl https://example.com:8080/a",
            "mysql -p",
            "sudo -u postgres psql",
            "cat token.txt",
            "grep secret notes.md",
        ] {
            assert!(!looks_secret(command), "{command}");
        }
    }
}
