//! Saved connections and vault status, as in `src/stores/savedConnectionStore.ts`.
//!
//! Every file operation runs on one writer thread, so saves land in the order they were made.
//! `save` and `remove` also change the list at once, so the next edit builds on this one.

use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, OnceLock};

use gpui_kit::{App, AppContext as _, Entity, Global};
use shellferry_core::storage::SavedConnection;
use shellferry_core::vault::{self, VaultState, VaultStatus};

use super::bus::Bus;
use super::jobs;
use super::state::{self, Session};

/// Observe with `cx.observe(&connections::entity(cx), ..)`.
pub struct Connections {
    pub connections: Vec<SavedConnection>,
    pub loading: bool,
    /// Why the last `load` or `unlock` failed.
    pub error: Option<String>,
    pub vault_status: VaultStatus,
    /// Only the newest operation's snapshot is applied.
    generation: u64,
}

impl Connections {
    pub fn get(&self, id: &str) -> Option<&SavedConnection> {
        self.connections.iter().find(|c| c.id == id)
    }
}

struct GlobalConnections(Entity<Connections>);

impl Global for GlobalConnections {}

pub fn init(cx: &mut App) {
    let store = cx.new(|_| Connections {
        connections: Vec::new(),
        loading: false,
        error: None,
        vault_status: VaultStatus {
            is_encrypted: false,
            is_unlocked: true,
            has_recovery_escrow: false,
        },
        generation: 0,
    });
    cx.set_global(GlobalConnections(store));
    load(cx);
}

pub fn entity(cx: &App) -> Entity<Connections> {
    cx.global::<GlobalConnections>().0.clone()
}

pub fn read(cx: &App) -> &Connections {
    cx.global::<GlobalConnections>().0.read(cx)
}

/// Reads the list and the vault status. Also call it after changing the vault yourself.
pub fn load(cx: &mut App) {
    run(true, |_| Ok(()), |_, _| {}, cx);
}

/// Refreshes `vault_status` (and the list with it) and hands the status to `done`.
pub fn status(cx: &mut App, done: impl FnOnce(VaultStatus, &mut App) + 'static) {
    run(
        false,
        |_| Ok(()),
        |_, cx| done(read(cx).vault_status.clone(), cx),
        cx,
    );
}

pub fn unlock(
    password: String,
    cx: &mut App,
    done: impl FnOnce(Result<(), String>, &mut App) + 'static,
) {
    run(
        true,
        move |vault| vault::unlock_vault(vault, &password).map(drop),
        done,
        cx,
    );
}

pub fn lock(cx: &mut App) {
    change(cx, |list| list.clear());
    run(false, vault::lock_vault, |_, _| {}, cx);
}

/// Creates or replaces by id; an empty id gets a new one. Open sessions of this connection see
/// the new bookmarks and quick commands at once. `done` gets the stored profile.
pub fn save(
    mut connection: SavedConnection,
    cx: &mut App,
    done: impl FnOnce(Result<SavedConnection, String>, &mut App) + 'static,
) {
    if connection.id.trim().is_empty() {
        connection.id = uuid::Uuid::new_v4().to_string();
    }
    let shown = connection.clone();
    change(cx, move |list| {
        match list.iter_mut().find(|c| c.id == shown.id) {
            Some(existing) => *existing = shown,
            None => list.push(shown),
        }
    });
    sync_sessions(cx);
    run(
        false,
        move |vault| vault::save_vault_connection(vault, connection),
        done,
        cx,
    );
}

pub fn remove(id: &str, cx: &mut App, done: impl FnOnce(Result<(), String>, &mut App) + 'static) {
    let id = id.to_string();
    change(cx, |list| list.retain(|c| c.id != id));
    run(
        false,
        move |vault| vault::delete_vault_connection(vault, &id),
        done,
        cx,
    );
}

pub fn duplicate(
    id: &str,
    cx: &mut App,
    done: impl FnOnce(Result<SavedConnection, String>, &mut App) + 'static,
) {
    let Some(mut copy) = read(cx).get(id).cloned() else {
        return cx.defer(|cx| done(Err("Connection not found".into()), cx));
    };
    copy.id = String::new();
    copy.name = format!("{} (Copy)", copy.name);
    copy.created_at = 0;
    copy.updated_at = 0;
    save(copy, cx, done);
}

/// Copies bookmarks and quick commands into the sessions opened from a saved connection.
pub fn sync_sessions(cx: &mut App) {
    let list = read(cx).connections.clone();
    state::update(cx, |state| apply_saved(&mut state.sessions, &list));
}

fn apply_saved(sessions: &mut [Session], list: &[SavedConnection]) {
    for session in sessions {
        let saved = list
            .iter()
            .find(|c| Some(c.id.as_str()) == session.saved_id.as_deref());
        if let Some(saved) = saved {
            session.bookmarks = saved.bookmarks.clone();
            session.quick_commands = saved.quick_commands.clone();
            session.original_key_codes = saved.original_key_codes;
        }
    }
}

fn change(cx: &mut App, change: impl FnOnce(&mut Vec<SavedConnection>)) {
    entity(cx).update(cx, |store, cx| {
        change(&mut store.connections);
        cx.notify();
    });
}

/// Queues `work`, then reads back the status and list and applies them.
fn run<T: Send + 'static>(
    reports: bool,
    work: impl FnOnce(&VaultState) -> Result<T, String> + Send + 'static,
    done: impl FnOnce(Result<T, String>, &mut App) + 'static,
    cx: &mut App,
) {
    let generation = entity(cx).update(cx, |store, cx| {
        store.generation += 1;
        if reports {
            store.loading = true;
            store.error = None;
        }
        cx.notify();
        store.generation
    });
    let vault = state::core(cx).vault;
    let job = queue(move || {
        let result = work(&vault);
        let status = vault::get_status(&vault);
        (result, status, vault::list_vault_connections(&vault))
    });
    cx.spawn(async move |cx| {
        let Some((result, status, list)) = job.await else {
            return;
        };
        cx.update(|cx| {
            let latest = entity(cx).update(cx, |store, cx| {
                if store.generation != generation {
                    return false;
                }
                store.loading = false;
                if let Ok(status) = status {
                    store.vault_status = status;
                }
                match list {
                    Ok(list) => store.connections = list,
                    Err(_) if !store.vault_status.is_unlocked => store.connections.clear(),
                    Err(ref error) if reports => store.error = Some(error.clone()),
                    Err(_) => {}
                }
                if reports {
                    if let Err(error) = &result {
                        store.error = Some(error.clone());
                    }
                }
                cx.notify();
                true
            });
            if latest {
                sync_sessions(cx);
            }
            done(result, cx);
        });
    })
    .detach();
}

type Job = Box<dyn FnOnce() + Send>;

/// Runs `work` under `jobs::locked` on the writer thread, first in, first out.
fn queue<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> {
    static WRITER: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (sender, jobs) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            for job in jobs {
                // A panicking job must not stop the ones behind it.
                let _ = catch_unwind(AssertUnwindSafe(job));
            }
        });
        sender
    });
    let result = Bus::new();
    let sender = result.clone();
    let _ = writer.send(Box::new(move || sender.send(jobs::locked(work)())));
    async move { result.recv().await.pop() }
}

#[cfg(test)]
mod tests {
    use shellferry_core::models::{AuthType, SessionConfig};
    use shellferry_core::storage::{QuickCommand, SavedConnection};

    use super::{apply_saved, Session};

    #[test]
    fn saved_lists_follow_the_id_not_the_name_or_host() {
        let profile = |id: &str, command: &str| SavedConnection {
            id: id.into(),
            name: "same".into(),
            host: "example.invalid".into(),
            port: 22,
            username: "user".into(),
            auth_type: AuthType::Password,
            private_key_path: None,
            password: None,
            passphrase: None,
            folder: None,
            bookmarks: Vec::new(),
            quick_commands: vec![QuickCommand {
                id: command.into(),
                label: command.into(),
                command: command.into(),
            }],
            original_key_codes: false,
            created_at: 0,
            updated_at: 0,
        };
        let session = |saved_id: Option<&str>| {
            let mut session = Session::new(SessionConfig {
                id: None,
                name: "same".into(),
                host: "example.invalid".into(),
                port: 22,
                username: "user".into(),
                auth_type: AuthType::Password,
                password: None,
                private_key_path: None,
                passphrase: None,
            });
            session.saved_id = saved_id.map(String::from);
            session
        };
        let mut sessions = [session(Some("b")), session(None)];
        apply_saved(&mut sessions, &[profile("a", "one"), profile("b", "two")]);
        assert_eq!(sessions[0].quick_commands[0].command, "two");
        assert!(sessions[1].quick_commands.is_empty());
    }
}
