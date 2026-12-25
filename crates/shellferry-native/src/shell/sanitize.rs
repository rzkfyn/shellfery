//! `sanitizeCrashData` of `crashReporter.ts`: strips keys, paths, secrets and addresses before
//! anything leaves the device.

use std::sync::LazyLock;

use regex::Regex;

const RULES: [(&str, &str); 11] = [
    (
        r"(?i)-----BEGIN[A-Z0-9_ -]*KEY-----[\s\S]*?-----END[A-Z0-9_ -]*KEY-----",
        "[REDACTED_SSH_KEY]",
    ),
    (
        r"(?i)-----(?:BEGIN|END)[^\r\n]*KEY-----",
        "[REDACTED_SSH_KEY]",
    ),
    (r"(?i)[a-z]:\\\\Users\\\\[a-z0-9_.-]+", r"C:\\Users\\[USER]"),
    (r"(?i)[a-z]:\\Users\\[a-z0-9_.-]+", r"C:\Users\[USER]"),
    (r"(?i)[a-z]:/Users/[a-z0-9_.-]+", "C:/Users/[USER]"),
    (r"/home/[a-zA-Z0-9_.-]+", "/home/[USER]"),
    (r"/Users/[a-zA-Z0-9_.-]+", "/Users/[USER]"),
    // The JS rule back-references the opening quote; here the three quotings are spelled out.
    (
        r#"(?i)(password|passwd|pwd|secret|token|api_key|apikey|access_token|private_key)(\s*[:=]\s*)(?:"[^\s'",;}{\]]+"|'[^\s'",;}{\]]+'|[^\s'",;}{\]]+)"#,
        "${1}${2}[REDACTED]",
    ),
    (
        r"(?i)((?:Bearer|Basic)\s+)[A-Za-z0-9\-._~+/]+=*",
        "${1}[REDACTED]",
    ),
    (
        r"\b(?:(?:25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\.){3}(?:25[0-5]|2[0-4][0-9]|[01]?[0-9][0-9]?)\b",
        "[IP]",
    ),
    (
        r"\b(?:[a-fA-F0-9]{1,4}:){2,7}(?:[a-fA-F0-9]{1,4}|:)\b",
        "[IP]",
    ),
];

pub fn sanitize(input: &str) -> String {
    static COMPILED: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        RULES
            .iter()
            .map(|(pattern, with)| (Regex::new(pattern).expect("fixed pattern"), *with))
            .collect()
    });
    COMPILED
        .iter()
        .fold(input.to_string(), |text, (rule, with)| {
            rule.replace_all(&text, *with).into_owned()
        })
}

#[cfg(test)]
mod tests {
    use super::sanitize;

    #[test]
    fn secrets_paths_and_addresses_are_removed() {
        assert_eq!(
            sanitize(r"C:\Users\someone\key and /home/someone/key"),
            r"C:\Users\[USER]\key and /home/[USER]/key"
        );
        assert_eq!(
            sanitize(r#"password="hunter2" token: abc123 Bearer a.b-c"#),
            r#"password=[REDACTED] token: [REDACTED] Bearer [REDACTED]"#
        );
        // Documentation ranges. The IPv6 rule stops at "::", as the web app's does.
        assert_eq!(
            sanitize("to 192.0.2.7 and 2001:db8:0:1::2"),
            "to [IP] and [IP]2"
        );
        assert_eq!(
            sanitize("-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----"),
            "[REDACTED_SSH_KEY]"
        );
    }
}
