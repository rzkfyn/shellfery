//! App state shared by every feature, plus the two calls that change the session list.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Window};
use shellferry_core::models::SessionConfig;
use shellferry_core::session::SessionManager;
use shellferry_core::ssh;
use shellferry_core::storage::{ConnectionBookmark, QuickCommand};
use shellferry_core::vault::VaultState;

use super::settings::{self, ViewMode};
use super::{events, jobs};
use crate::terminal;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Connected,
    Connecting,
    Reconnecting,
    Disconnected,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Panel {
    Monitor,
    History,
    Security,
}

#[derive(Clone)]
pub struct Session {
    /// `config.id` is always set for a listed session.
    pub config: SessionConfig,
    pub status: Status,
    pub bookmarks: Vec<ConnectionBookmark>,
    pub quick_commands: Vec<QuickCommand>,
}

impl Session {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            config,
            status: Status::Connecting,
            bookmarks: Vec::new(),
            quick_commands: Vec::new(),
        }
    }

    pub fn id(&self) -> &str {
        self.config.id.as_deref().unwrap_or_default()
    }
}

/// Observe with `cx.observe(&state::entity(cx), ..)`; after changing a field call `cx.notify()`.
pub struct AppState {
    pub sessions: Vec<Session>,
    /// `None` shows the dashboard.
    pub active: Option<String>,
    pub view: ViewMode,
    pub panel: Option<Panel>,
}

impl AppState {
    pub fn active_session(&self) -> Option<&Session> {
        let id = self.active.as_deref()?;
        self.sessions.iter().find(|s| s.id() == id)
    }

    /// Adds or replaces by id and makes it active. A new session starts in `default_view`.
    pub fn upsert(&mut self, session: Session, default_view: ViewMode) {
        self.active = Some(session.id().to_string());
        match self.sessions.iter_mut().find(|s| s.id() == session.id()) {
            Some(existing) => *existing = session,
            None => {
                self.view = default_view;
                self.sessions.push(session);
            }
        }
    }

    /// Removes a session; if it was active, the first remaining one takes over.
    pub fn remove(&mut self, id: &str) {
        self.sessions.retain(|s| s.id() != id);
        if self.active.as_deref() == Some(id) {
            self.active = self.sessions.first().map(|s| s.id().to_string());
        }
    }
}

struct GlobalState(Entity<AppState>);

impl Global for GlobalState {}

/// The core's shared objects. Clone what a background job needs.
#[derive(Clone)]
pub struct Core {
    pub sessions: SessionManager,
    pub vault: Arc<VaultState>,
}

impl Global for Core {}

pub fn init(cx: &mut App) {
    let view = settings::get(cx).default_view_mode;
    let state = cx.new(|_| AppState {
        sessions: Vec::new(),
        active: None,
        view,
        panel: None,
    });
    cx.set_global(GlobalState(state));
    cx.set_global(Core {
        sessions: SessionManager::new(),
        vault: Arc::new(VaultState::new()),
    });
}

pub fn entity(cx: &App) -> Entity<AppState> {
    cx.global::<GlobalState>().0.clone()
}

pub fn read(cx: &App) -> &AppState {
    cx.global::<GlobalState>().0.read(cx)
}

pub fn update(cx: &mut App, change: impl FnOnce(&mut AppState)) {
    entity(cx).update(cx, |state, cx| {
        change(state);
        cx.notify();
    });
}

pub fn set_status(id: &str, status: Status, cx: &mut App) {
    update(cx, |state| {
        if let Some(session) = state.sessions.iter_mut().find(|s| s.id() == id) {
            session.status = status;
        }
    });
}

pub fn core(cx: &App) -> Core {
    cx.global::<Core>().clone()
}

/// Connects (or reconnects, when the id is already listed) in the background. On success the
/// session is listed and active, even if the calling view is gone by then. `done` gets the
/// outcome, so a form can show the error. A tab closed while reconnecting stays closed.
pub fn connect<V: 'static>(
    mut session: Session,
    window: &mut Window,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Result<(), String>, &mut Window, &mut Context<V>) + 'static,
) {
    let id = session
        .config
        .id
        .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
        .clone();
    let listed = read(cx).sessions.iter().any(|s| s.id() == id);
    if listed {
        set_status(&id, Status::Reconnecting, cx);
    }
    events::register_output(&id, terminal::open_output(&id, cx), cx);
    let (sink, core, config) = (events::sink(cx), core(cx), session.config.clone());
    let result = jobs::blocking(move || ssh::connect_ssh(sink, &core.sessions, config));
    // Spawned on the window, not the view: the state must change even if a dialog was closed.
    let view = cx.weak_entity();
    window
        .spawn(cx, async move |cx| {
            let Some(result) = result.await else { return };
            let _ = cx.update(|window, cx| {
                let outcome = finish(session, listed, result, cx);
                let _ = view.update(cx, |view, cx| done(view, outcome, window, cx));
            });
        })
        .detach();
}

fn finish(
    mut session: Session,
    listed: bool,
    result: Result<String, String>,
    cx: &mut App,
) -> Result<(), String> {
    let id = session.id().to_string();
    let closed_meanwhile = listed && !read(cx).sessions.iter().any(|s| s.id() == id);
    match result {
        Ok(_) if closed_meanwhile => {
            disconnect(&id, cx);
            Ok(())
        }
        Ok(_) => {
            session.status = Status::Connected;
            let default_view = settings::get(cx).default_view_mode;
            update(cx, |state| state.upsert(session, default_view));
            Ok(())
        }
        Err(error) => {
            if listed {
                set_status(&id, Status::Disconnected, cx);
            } else {
                events::unregister_output(&id, cx);
            }
            Err(error)
        }
    }
}

/// Closes the session and its tab. The core only queues the goodbye, so this does not block.
pub fn disconnect(id: &str, cx: &mut App) {
    // Fails only for a session that never connected or is already gone.
    let _ = ssh::disconnect_ssh(&core(cx).sessions, id);
    events::unregister_output(id, cx);
    update(cx, |state| state.remove(id));
}

#[cfg(test)]
mod tests {
    use shellferry_core::models::{AuthType, SessionConfig};

    use super::{AppState, Session, ViewMode};

    fn session(id: &str) -> Session {
        Session::new(SessionConfig {
            id: Some(id.into()),
            name: id.into(),
            host: "example.invalid".into(),
            port: 22,
            username: "user".into(),
            auth_type: AuthType::Password,
            password: None,
            private_key_path: None,
            passphrase: None,
        })
    }

    #[test]
    fn closing_the_active_tab_falls_back_to_the_first_one() {
        let mut state = AppState {
            sessions: Vec::new(),
            active: None,
            view: ViewMode::Terminal,
            panel: None,
        };
        state.upsert(session("a"), ViewMode::Split);
        state.upsert(session("b"), ViewMode::Sftp);
        assert_eq!((state.view, state.sessions.len()), (ViewMode::Sftp, 2));
        // Reconnecting keeps the tab and the view.
        state.upsert(session("a"), ViewMode::Terminal);
        assert_eq!((state.view, state.sessions.len()), (ViewMode::Sftp, 2));
        state.remove("a");
        assert_eq!(state.active.as_deref(), Some("b"));
        state.remove("b");
        assert_eq!(state.active, None);
    }
}
