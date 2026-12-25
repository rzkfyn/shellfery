//! Copies the saved connections of the Tauri app. Its files are only ever read. TOTP and
//! biometric secrets are never copied, and `migrate::*` (which moves files) is never used.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use shellferry_core::paths::{self, write_atomic, LEGACY_IDENTIFIER};
use shellferry_core::storage::SavedConnection;
use shellferry_core::vault::{self, EncryptedVaultPayload, VaultState};

const TAURI_IDENTIFIER: &str = "io.github.rzkfyn.shellferry";
const VAULT: &str = "vault.enc";
const PLAIN: &str = "connections.json";

#[derive(Clone)]
pub struct Source {
    dir: PathBuf,
    pub encrypted: bool,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The vault was copied; the same master password opens it.
    Vault,
    Added(usize),
    /// Copying the vault would set aside what this app already has. Ask first.
    NeedsReplace,
}

fn source_in(dirs: &[PathBuf]) -> Option<Source> {
    dirs.iter().find_map(|dir| {
        let encrypted = dir.join(VAULT).is_file();
        (encrypted || dir.join(PLAIN).is_file()).then(|| Source {
            dir: dir.clone(),
            encrypted,
        })
    })
}

/// The Tauri app's folder, or the one it used before the rename. Creates nothing. Blocking.
pub fn find() -> Option<Source> {
    let native = paths::config_dir().ok()?;
    let base = native.parent()?;
    source_in(&[base.join(TAURI_IDENTIFIER), base.join(LEGACY_IDENTIFIER)])
}

fn profiles(path: &Path) -> Result<Vec<SavedConnection>, String> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{} is damaged: {e}", path.display()))
}

fn copy_vault(
    from: &Path,
    into: &Path,
    state: &VaultState,
    replace: bool,
) -> Result<Outcome, String> {
    let bytes = fs::read(from.join(VAULT)).map_err(|e| format!("Could not read the vault: {e}"))?;
    serde_json::from_slice::<EncryptedVaultPayload>(&bytes)
        .map_err(|e| format!("The vault file is damaged: {e}"))?;
    let (target, plain) = (into.join(VAULT), into.join(PLAIN));
    if fs::read(&target).is_ok_and(|old| old == bytes) {
        return Ok(Outcome::Vault);
    }
    let has_plain = profiles(&plain).map_or(true, |list| !list.is_empty());
    if (target.exists() || has_plain) && !replace {
        return Ok(Outcome::NeedsReplace);
    }
    let set_aside = |path: &Path, name: &str| match path.exists() {
        true => fs::rename(path, into.join(name))
            .map_err(|e| format!("Could not set the old file aside: {e}")),
        false => Ok(()),
    };
    set_aside(&target, "vault.replaced.enc")?;
    write_atomic(&target, &bytes).map_err(|e| format!("Could not write the vault: {e}"))?;
    // Only once the vault is in place.
    set_aside(&plain, "connections.replaced.json")?;
    state.clear_key();
    Ok(Outcome::Vault)
}

/// Adds the profiles whose id this app does not have yet; never changes one it has.
fn merge_plain(from: &Path, into: &Path, state: &VaultState) -> Result<Outcome, String> {
    let incoming = profiles(&from.join(PLAIN))?;
    let encrypted = into.join(VAULT).exists();
    if encrypted && !state.is_unlocked() {
        return Err("Unlock your vault first, then import again from Settings.".into());
    }
    let mut mine = if encrypted {
        vault::list_vault_connections(state)?
    } else {
        profiles(&into.join(PLAIN))?
    };
    let known: HashSet<String> = mine.iter().map(|c| c.id.clone()).collect();
    let new: Vec<SavedConnection> = incoming
        .into_iter()
        .filter(|c| !known.contains(&c.id))
        .collect();
    let added = new.len();
    if added == 0 {
        return Ok(Outcome::Added(0));
    }
    if encrypted {
        for conn in new {
            vault::save_vault_connection(state, conn)?;
        }
    } else {
        mine.extend(new);
        let json = serde_json::to_vec_pretty(&mine).map_err(|e| e.to_string())?;
        write_atomic(&into.join(PLAIN), &json).map_err(|e| format!("Could not save: {e}"))?;
    }
    Ok(Outcome::Added(added))
}

fn copy_into(
    source: &Source,
    into: &Path,
    state: &VaultState,
    replace: bool,
) -> Result<Outcome, String> {
    if source.encrypted {
        copy_vault(&source.dir, into, state, replace)
    } else {
        merge_plain(&source.dir, into, state)
    }
}

/// Run it under `jobs::locked`.
pub fn copy(source: &Source, state: &VaultState, replace: bool) -> Result<Outcome, String> {
    copy_into(source, &paths::config_dir()?, state, replace)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use shellferry_core::vault::VaultState;

    use super::{copy_into, source_in, Outcome};

    fn dirs() -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("shellferry-import-{}", uuid::Uuid::new_v4()));
        let (old, new) = (root.join("old"), root.join("new"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        (root, old, new)
    }

    fn profile(id: &str, name: &str) -> String {
        format!(
            r#"{{"id":"{id}","name":"{name}","host":"example.invalid","port":22,"username":"user","authType":"password"}}"#
        )
    }

    #[test]
    fn plain_profiles_merge_by_id_and_the_source_is_untouched() {
        let (root, old, new) = dirs();
        let source_text = format!("[{},{}]", profile("a", "theirs"), profile("b", "extra"));
        fs::write(old.join("connections.json"), &source_text).unwrap();
        fs::write(old.join("totp.json"), "secret").unwrap();
        fs::write(
            new.join("connections.json"),
            format!("[{}]", profile("a", "mine")),
        )
        .unwrap();

        let source = source_in(&[root.join("missing"), old.clone()]).unwrap();
        let state = VaultState::new();
        assert_eq!(
            copy_into(&source, &new, &state, false),
            Ok(Outcome::Added(1))
        );
        assert_eq!(
            copy_into(&source, &new, &state, false),
            Ok(Outcome::Added(0))
        );
        let mine = fs::read_to_string(new.join("connections.json")).unwrap();
        assert!(mine.contains("mine") && mine.contains("extra") && !mine.contains("theirs"));
        assert_eq!(
            fs::read_to_string(old.join("connections.json")).unwrap(),
            source_text
        );
        assert!(!new.join("totp.json").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_vault_replaces_profiles_only_when_told_to() {
        let (root, old, new) = dirs();
        let vault = r#"{"version":1,"salt_hex":"00","nonce_hex":"00","ciphertext_hex":"00"}"#;
        fs::write(old.join("vault.enc"), vault).unwrap();
        let mine = format!("[{}]", profile("a", "mine"));
        fs::write(new.join("connections.json"), &mine).unwrap();

        let source = source_in(&[old.clone()]).unwrap();
        let state = VaultState::new();
        assert_eq!(
            copy_into(&source, &new, &state, false),
            Ok(Outcome::NeedsReplace)
        );
        assert!(!new.join("vault.enc").exists());
        assert_eq!(copy_into(&source, &new, &state, true), Ok(Outcome::Vault));
        assert_eq!(fs::read_to_string(new.join("vault.enc")).unwrap(), vault);
        assert_eq!(
            fs::read_to_string(new.join("connections.replaced.json")).unwrap(),
            mine
        );
        assert_eq!(fs::read_to_string(old.join("vault.enc")).unwrap(), vault);
        let _ = fs::remove_dir_all(root);
    }
}
