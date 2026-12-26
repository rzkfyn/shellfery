use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionBookmark {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub local_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote_path: Option<String>,
}

fn generate_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickCommand {
    #[serde(default = "generate_uuid")]
    pub id: String,
    pub label: String,
    pub command: String,
}

/// Saved connection profile — no password/passphrase stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedConnection {
    #[serde(default = "generate_uuid")]
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_type: crate::models::AuthType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_key_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bookmarks: Vec<ConnectionBookmark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub quick_commands: Vec<QuickCommand>,
    /// The native terminal sends plain xterm codes for the word, line and delete keys.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub original_key_codes: bool,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub updated_at: u64,
}

#[cfg(test)]
mod tests {
    use super::SavedConnection;

    #[test]
    fn old_profiles_load_and_the_default_key_choice_is_not_written() {
        let old = r#"[{"id":"a","name":"n","host":"example.invalid","port":22,
            "username":"user","authType":"password"}]"#;
        let mut read: Vec<SavedConnection> = serde_json::from_str(old).unwrap();
        assert!(!read[0].original_key_codes);
        assert!(!serde_json::to_string(&read).unwrap().contains("originalKeyCodes"));
        read[0].original_key_codes = true;
        let written = serde_json::to_string(&read).unwrap();
        assert!(written.contains(r#""originalKeyCodes":true"#));
        let again: Vec<SavedConnection> = serde_json::from_str(&written).unwrap();
        assert!(again[0].original_key_codes);
    }
}
