//! `filezillaParser.ts` and `connectionExporter.ts`: FileZilla XML and ShellFerry JSON.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use roxmltree::Node;
use serde_json::{json, Value};
use shellferry_core::models::AuthType;
use shellferry_core::storage::{ConnectionBookmark, SavedConnection};

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn to_json(connections: &[SavedConnection]) -> Result<String, String> {
    serde_json::to_string_pretty(connections).map_err(|e| e.to_string())
}

/// The profiles in a file, by its name or content. Ids are whatever the file had.
pub fn parse(file_name: &str, text: &str) -> Result<Vec<SavedConnection>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let xml = file_name.to_lowercase().ends_with(".xml")
        || text.trim_start().starts_with("<?xml")
        || text.contains("<FileZilla3");
    if xml {
        from_filezilla(text)
    } else {
        from_json(text)
    }
}

/// Backups and hand-written files may leave fields out.
fn from_json(text: &str) -> Result<Vec<SavedConnection>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let items = match value {
        Value::Array(items) => items,
        other => vec![other],
    };
    items
        .into_iter()
        .map(|mut item| {
            let Some(object) = item.as_object_mut() else {
                return Err("Not a connection profile".to_string());
            };
            let host = object
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if host.is_empty() {
                return Err("A profile has no host".to_string());
            }
            let host = host.to_string();
            for (key, default) in [
                ("name", json!(host)),
                ("username", json!("")),
                ("port", json!(22)),
                ("authType", json!("password")),
            ] {
                object.entry(key).or_insert(default);
            }
            for list in ["bookmarks", "quickCommands"] {
                let entries = object.get_mut(list).and_then(Value::as_array_mut);
                for entry in entries.into_iter().flatten() {
                    if let Some(entry) = entry.as_object_mut() {
                        entry.entry("id").or_insert_with(|| json!(new_id()));
                    }
                }
            }
            serde_json::from_value(item).map_err(|e| e.to_string())
        })
        .collect()
}

fn child<'a>(node: Node<'a, 'a>, tag: &str) -> Option<Node<'a, 'a>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(tag))
}

fn text_of<'a>(node: Node<'a, 'a>, tag: &str) -> Option<&'a str> {
    child(node, tag)
        .and_then(|c| c.text())
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

/// FileZilla writes remote folders as `1 0 3 opt 8 service1`: a type, then length and name pairs.
fn decode_remote_dir(raw: &str) -> String {
    let raw = raw.trim();
    if raw == "1 0" {
        return "/".to_string();
    }
    let decoded = (|| {
        let mut rest = raw.strip_prefix("1 0 ")?;
        let mut path = String::new();
        while !rest.is_empty() {
            let (length, after) = rest.split_once(' ')?;
            let length: usize = length.parse().ok()?;
            // The length counts characters.
            let end = after
                .char_indices()
                .nth(length)
                .map_or(after.len(), |(i, _)| i);
            path.push('/');
            path.push_str(&after[..end]);
            rest = after[end..].trim_start();
        }
        Some(path).filter(|p| !p.is_empty())
    })();
    decoded.unwrap_or_else(|| raw.to_string())
}

fn encode_remote_dir(path: &str) -> String {
    let mut out = String::from("1 0");
    for part in path.split('/').filter(|p| !p.is_empty()) {
        out.push_str(&format!(" {} {part}", part.chars().count()));
    }
    out
}

fn from_filezilla(text: &str) -> Result<Vec<SavedConnection>, String> {
    let document = roxmltree::Document::parse(text).map_err(|e| e.to_string())?;
    let mut found = Vec::new();
    walk(document.root_element(), "", &mut found);
    Ok(found)
}

fn walk(node: Node, folder: &str, found: &mut Vec<SavedConnection>) {
    for element in node.children().filter(Node::is_element) {
        let tag = element.tag_name().name();
        if tag.eq_ignore_ascii_case("folder") {
            let name = element
                .attribute("name")
                .or_else(|| element.text())
                .unwrap_or_default()
                .trim();
            let next = match (folder.is_empty(), name.is_empty()) {
                (_, true) => folder.to_string(),
                (true, false) => name.to_string(),
                (false, false) => format!("{folder}/{name}"),
            };
            walk(element, &next, found);
        } else if tag.eq_ignore_ascii_case("server") {
            found.push(server(element, folder));
        } else {
            walk(element, folder, found);
        }
    }
}

fn server(node: Node, folder: &str) -> SavedConnection {
    let host = text_of(node, "Host").unwrap_or_default().to_string();
    let key = text_of(node, "Keyfile").map(String::from);
    let password = child(node, "Pass").and_then(|pass| {
        let text = pass.text()?;
        if pass.attribute("encoding") != Some("base64") {
            return Some(text.to_string());
        }
        match STANDARD.decode(text.trim()) {
            Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(_) => Some(text.to_string()),
        }
    });
    let bookmarks = node
        .children()
        .filter(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case("bookmark"))
        .map(|bookmark| ConnectionBookmark {
            id: new_id(),
            name: text_of(bookmark, "Name").unwrap_or("Bookmark").to_string(),
            local_path: text_of(bookmark, "LocalDir").map(String::from),
            remote_path: text_of(bookmark, "RemoteDir").map(decode_remote_dir),
        })
        .collect();
    SavedConnection {
        id: String::new(),
        name: text_of(node, "Name").unwrap_or(&host).to_string(),
        port: text_of(node, "Port")
            .and_then(|p| p.parse().ok())
            .unwrap_or(22),
        username: text_of(node, "User").unwrap_or_default().to_string(),
        auth_type: if key.is_some() {
            AuthType::Key
        } else {
            AuthType::Password
        },
        private_key_path: key,
        password: password.filter(|p| !p.is_empty()),
        passphrase: None,
        folder: Some(folder.to_string()).filter(|f| !f.is_empty()),
        bookmarks,
        quick_commands: Vec::new(),
        // Our own element; FileZilla skips it.
        original_key_codes: text_of(node, "OriginalKeyCodes") == Some("1"),
        host,
        created_at: 0,
        updated_at: 0,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn to_filezilla(connections: &[SavedConnection]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <FileZilla3 version=\"3.71.1\" platform=\"all\">\n\t<Servers>\n",
    );
    let tag = |xml: &mut String, indent: &str, name: &str, value: &str| {
        xml.push_str(&format!("{indent}<{name}>{}</{name}>\n", escape(value)));
    };
    for conn in connections {
        if let Some(folder) = &conn.folder {
            xml.push_str(&format!("\t\t<Folder name=\"{}\">\n", escape(folder)));
        }
        xml.push_str("\t\t<Server>\n");
        tag(&mut xml, "\t\t\t", "Host", &conn.host);
        tag(&mut xml, "\t\t\t", "Port", &conn.port.to_string());
        tag(&mut xml, "\t\t\t", "Protocol", "1");
        tag(&mut xml, "\t\t\t", "User", &conn.username);
        if let Some(password) = conn.password.as_ref().filter(|p| !p.is_empty()) {
            xml.push_str(&format!(
                "\t\t\t<Pass encoding=\"base64\">{}</Pass>\n",
                STANDARD.encode(password)
            ));
        }
        if let Some(key) = &conn.private_key_path {
            tag(&mut xml, "\t\t\t", "Keyfile", key);
        }
        tag(&mut xml, "\t\t\t", "Name", &conn.name);
        if conn.original_key_codes {
            tag(&mut xml, "\t\t\t", "OriginalKeyCodes", "1");
        }
        for bookmark in &conn.bookmarks {
            xml.push_str("\t\t\t<Bookmark>\n");
            tag(&mut xml, "\t\t\t\t", "Name", &bookmark.name);
            if let Some(local) = &bookmark.local_path {
                tag(&mut xml, "\t\t\t\t", "LocalDir", local);
            }
            if let Some(remote) = &bookmark.remote_path {
                tag(
                    &mut xml,
                    "\t\t\t\t",
                    "RemoteDir",
                    &encode_remote_dir(remote),
                );
            }
            xml.push_str("\t\t\t</Bookmark>\n");
        }
        xml.push_str("\t\t</Server>\n");
        if conn.folder.is_some() {
            xml.push_str("\t\t</Folder>\n");
        }
    }
    xml.push_str("\t</Servers>\n</FileZilla3>\n");
    xml
}

#[cfg(test)]
mod tests {
    use shellferry_core::models::AuthType;

    use super::{decode_remote_dir, parse, to_filezilla, to_json};

    #[test]
    fn remote_folders_keep_spaces() {
        assert_eq!(decode_remote_dir("1 0 3 opt 8 my files"), "/opt/my files");
        assert_eq!(decode_remote_dir("/var/www"), "/var/www");
        assert_eq!(decode_remote_dir(&super::encode_remote_dir("/")), "/");
    }

    #[test]
    fn both_formats_round_trip() {
        let json = r#"[{"host":"example.invalid","username":"a&b","password":"pä<ss",
            "folder":"Work","originalKeyCodes":true,"bookmarks":[{"name":"web","remotePath":"/var/www"}]}]"#;
        let read = parse("backup.json", json).unwrap();
        assert_eq!((read[0].port, &read[0].name[..]), (22, "example.invalid"));
        assert_eq!(read[0].auth_type, AuthType::Password);
        let old = parse("old.json", r#"{"host":"example.invalid"}"#).unwrap();
        assert!(!old[0].original_key_codes);

        for (file, text) in [
            ("sites.xml", to_filezilla(&read)),
            ("backup.json", to_json(&read).unwrap()),
        ] {
            let again = parse(file, &text).unwrap();
            assert_eq!(again.len(), 1, "{file}");
            assert_eq!(again[0].username, "a&b");
            assert!(again[0].original_key_codes, "{file}");
            assert_eq!(again[0].password.as_deref(), Some("pä<ss"));
            assert_eq!(again[0].folder.as_deref(), Some("Work"));
            assert_eq!(
                again[0].bookmarks[0].remote_path.as_deref(),
                Some("/var/www")
            );
        }
        assert!(parse("x.json", "[{}]").is_err());
    }
}
