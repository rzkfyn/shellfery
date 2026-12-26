//! App state shared by every feature, plus connecting, reconnecting and disconnecting.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Task, Window};
use shellferry_core::models::SessionConfig;
use shellferry_core::session::SessionManager;
use shellferry_core::ssh;
use shellferry_core::storage::{ConnectionBookmark, QuickCommand, SavedConnection};
use shellferry_core::vault::VaultState;

use super::settings::{self, ViewMode};
use super::{connections, events, jobs};
use crate::terminal;

const MAX_ATTEMPTS: u32 = 5;
/// A connection that lasted this long starts the count again. One that drops sooner does not: a
/// login shell that exits at once would otherwise be tried every second for ever.
const STABLE: Duration = Duration::from_secs(30);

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
    /// The saved connection this session was opened from. Its bookmarks and quick commands
    /// follow that profile.
    pub saved_id: Option<String>,
    pub bookmarks: Vec<ConnectionBookmark>,
    pub quick_commands: Vec<QuickCommand>,
    /// The connection's "Original key codes" choice.
    pub original_key_codes: bool,
    /// The shell's working directory as last reported with OSC 7, for terminal/SFTP sync.
    pub cwd: Option<String>,
}

impl Session {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            config,
            status: Status::Connecting,
            saved_id: None,
            bookmarks: Vec::new(),
            quick_commands: Vec::new(),
            original_key_codes: false,
            cwd: None,
        }
    }

    /// `config` is built by the caller, which may have asked for the password.
    pub fn from_saved(saved: &SavedConnection, config: SessionConfig) -> Self {
        Self {
            saved_id: Some(saved.id.clone()),
            bookmarks: saved.bookmarks.clone(),
            quick_commands: saved.quick_commands.clone(),
            original_key_codes: saved.original_key_codes,
            ..Self::new(config)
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
    /// Count shown on the rail's Security entry; 0 hides it.
    pub security_badge: u32,
    /// By session id. Removing an entry cancels its pending reconnect.
    retries: HashMap<String, Retry>,
}

#[derive(Default)]
struct Retry {
    attempts: u32,
    /// When the last attempt succeeded.
    connected: Option<Instant>,
    connecting: bool,
    timer: Option<Task<()>>,
}

impl AppState {
    pub fn active_session(&self) -> Option<&Session> {
        let id = self.active.as_deref()?;
        self.sessions.iter().find(|s| s.id() == id)
    }

    /// Adds or replaces by id. A new session is shown in `default_view`, unless the user has left
    /// `opened_from`, the tab it was started from: what they type elsewhere must not end up in it.
    pub fn upsert(&mut self, session: Session, default_view: ViewMode, opened_from: Option<&str>) {
        match self.sessions.iter_mut().find(|s| s.id() == session.id()) {
            Some(existing) => *existing = session,
            None => {
                if self.active.as_deref() == opened_from {
                    self.view = default_view;
                    self.active = Some(session.id().to_string());
                }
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
        security_badge: 0,
        retries: HashMap::new(),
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

/// Connects in the background. A new session is listed and made active on success, even if the
/// calling view is gone by then; a listed id is reconnected in place. `done` gets the outcome,
/// so a form can show the error. A tab closed while reconnecting stays closed.
pub fn connect<V: 'static>(
    session: Session,
    window: &mut Window,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Result<(), String>, &mut Window, &mut Context<V>) + 'static,
) {
    let view = cx.weak_entity();
    let handle = window.window_handle();
    start(session, cx, move |outcome, cx| {
        let _ = handle.update(cx, |_, window, cx| {
            let _ = view.update(cx, |view, cx| done(view, outcome, window, cx));
        });
    });
}

/// Reconnect button: tries now. If automatic attempts were under way they go on after a failure,
/// counted afresh; otherwise it tries just once.
pub fn reconnect(id: &str, cx: &mut App) {
    let mut waiting = false;
    update(cx, |state| {
        if let Some(retry) = state.retries.get_mut(id) {
            retry.attempts = 0;
            waiting = retry.timer.is_some();
        }
    });
    retry_now(id.to_string(), waiting, cx);
}

/// The core reported an unexpected end. Retries up to `MAX_ATTEMPTS` times with growing delays.
pub fn connection_lost(id: &str, cx: &mut App) {
    let busy = read(cx)
        .retries
        .get(id)
        .is_some_and(|r| r.connecting || r.timer.is_some());
    if !busy {
        schedule_retry(id.to_string(), cx);
    }
}

impl Retry {
    fn next_attempt(&self) -> u32 {
        match self.connected {
            Some(since) if since.elapsed() >= STABLE => 1,
            _ => self.attempts + 1,
        }
    }
}

fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((1 << (attempt - 1).min(4)).min(16))
}

fn listed(id: &str, cx: &App) -> Option<Session> {
    read(cx).sessions.iter().find(|s| s.id() == id).cloned()
}

fn schedule_retry(id: String, cx: &mut App) {
    if listed(&id, cx).is_none() {
        return;
    }
    let attempt = read(cx).retries.get(&id).map_or(1, Retry::next_attempt);
    if attempt > MAX_ATTEMPTS {
        update(cx, |state| {
            state.retries.remove(&id);
        });
        set_status(&id, Status::Disconnected, cx);
        events::write(
            &id,
            format!("\r\n\x1b[31m[ShellFerry: Auto-reconnect failed after {MAX_ATTEMPTS} attempts. Click Reconnect to retry.]\x1b[0m\r\n"),
            cx,
        );
        return;
    }

    let delay = retry_delay(attempt);
    set_status(&id, Status::Reconnecting, cx);
    events::write(
        &id,
        format!(
            "\r\n\x1b[33m[ShellFerry: Connection dropped. Auto-reconnecting (attempt {attempt}/{MAX_ATTEMPTS}) in {}s...]\x1b[0m\r\n",
            delay.as_secs()
        ),
        cx,
    );
    let due = id.clone();
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(delay).await;
        cx.update(|cx| retry_now(due, true, cx));
    });
    update(cx, |state| {
        let retry = state.retries.entry(id).or_default();
        retry.attempts = attempt;
        retry.connected = None;
        retry.timer = Some(timer);
    });
}

fn retry_now(id: String, automatic: bool, cx: &mut App) {
    let Some(session) = listed(&id, cx) else {
        return;
    };
    start(session, cx, move |outcome, cx| {
        if automatic && outcome.is_err() {
            schedule_retry(id, cx);
        }
    });
}

fn start(
    mut session: Session,
    cx: &mut App,
    done: impl FnOnce(Result<(), String>, &mut App) + 'static,
) {
    let id = session
        .config
        .id
        .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
        .clone();
    if read(cx).retries.get(&id).is_some_and(|r| r.connecting) {
        return cx.defer(|cx| done(Err("Already connecting".into()), cx));
    }
    let was_listed = listed(&id, cx).is_some();
    let opened_from = read(cx).active.clone();
    update(cx, |state| {
        let retry = state.retries.entry(id.clone()).or_default();
        retry.connecting = true;
        retry.timer = None;
    });
    if was_listed {
        set_status(&id, Status::Reconnecting, cx);
    }
    events::register_output(&id, terminal::open_output(&id, cx), cx);
    let (sink, core, config) = (events::sink(cx), core(cx), session.config.clone());
    let result = jobs::blocking(move || {
        ssh::connect_ssh_with(sink, &core.sessions, config, &terminal::connect_options())
    });
    // Spawned on the app, not a view: the state must change even if a dialog was closed.
    cx.spawn(async move |cx| {
        let Some(result) = result.await else { return };
        cx.update(|cx| {
            let outcome = finish(session, was_listed, opened_from, result, cx);
            done(outcome, cx);
        });
    })
    .detach();
}

fn finish(
    mut session: Session,
    was_listed: bool,
    opened_from: Option<String>,
    result: Result<String, String>,
    cx: &mut App,
) -> Result<(), String> {
    let id = session.id().to_string();
    update(cx, |state| {
        if let Some(retry) = state.retries.get_mut(&id) {
            retry.connecting = false;
        }
    });
    let closed_meanwhile = was_listed && listed(&id, cx).is_none();
    match result {
        Ok(_) if closed_meanwhile => {
            disconnect(&id, cx);
            Ok(())
        }
        Ok(_) => {
            session.status = Status::Connected;
            let default_view = settings::get(cx).default_view_mode;
            update(cx, |state| {
                state.retries.entry(id.clone()).or_default().connected = Some(Instant::now());
                match state.sessions.iter_mut().find(|s| s.id() == id) {
                    // Keep what was edited meanwhile, and do not steal the active tab.
                    Some(existing) => {
                        existing.config = session.config;
                        existing.status = Status::Connected;
                    }
                    None => state.upsert(session, default_view, opened_from.as_deref()),
                }
            });
            connections::sync_sessions(cx);
            if was_listed {
                events::write(
                    &id,
                    "\r\n\x1b[32m[ShellFerry: Connection restored successfully!]\x1b[0m\r\n".into(),
                    cx,
                );
            }
            // It may have dropped again before it was listed.
            let alive = core(cx)
                .sessions
                .get_session(&id)
                .is_some_and(|s| s.is_alive.load(Ordering::SeqCst));
            if !alive {
                connection_lost(&id, cx);
            }
            Ok(())
        }
        Err(error) => {
            if was_listed {
                set_status(&id, Status::Disconnected, cx);
            } else {
                events::unregister_output(&id, cx);
                update(cx, |state| {
                    state.retries.remove(&id);
                });
            }
            Err(error)
        }
    }
}

/// Closes the session and its tab, and cancels any reconnect. The core only queues the goodbye,
/// so this does not block.
pub fn disconnect(id: &str, cx: &mut App) {
    // Fails only for a session that never connected or is already gone.
    let _ = ssh::disconnect_ssh(&core(cx).sessions, id);
    events::unregister_output(id, cx);
    update(cx, |state| {
        state.retries.remove(id);
        state.remove(id);
    });
}

#[cfg(test)]
mod tests {
    use shellferry_core::models::{AuthType, SessionConfig};

    use std::time::Instant;

    use super::{retry_delay, AppState, Retry, Session, ViewMode, MAX_ATTEMPTS, STABLE};

    #[test]
    fn retry_delays_double_up_to_sixteen_seconds() {
        let delays: Vec<u64> = (1..=MAX_ATTEMPTS)
            .map(|n| retry_delay(n).as_secs())
            .collect();
        assert_eq!(delays, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn only_a_lasting_connection_starts_the_count_again() {
        let mut retry = Retry {
            attempts: 3,
            connected: Some(Instant::now()),
            ..Default::default()
        };
        assert_eq!(retry.next_attempt(), 4);
        retry.connected = Instant::now().checked_sub(STABLE);
        assert_eq!(retry.next_attempt(), 1);
    }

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
            security_badge: 0,
            retries: Default::default(),
        };
        state.upsert(session("a"), ViewMode::Split, None);
        state.upsert(session("b"), ViewMode::Sftp, Some("a"));
        assert_eq!((state.view, state.sessions.len()), (ViewMode::Sftp, 2));
        // Reconnecting keeps the tab and the view.
        state.upsert(session("a"), ViewMode::Terminal, None);
        assert_eq!((state.view, state.sessions.len()), (ViewMode::Sftp, 2));
        state.remove("a");
        assert_eq!(state.active.as_deref(), Some("b"));
        // Started from the dashboard, but the user is in another tab by now.
        state.upsert(session("c"), ViewMode::Terminal, None);
        assert_eq!(state.active.as_deref(), Some("b"));
        assert_eq!((state.view, state.sessions.len()), (ViewMode::Sftp, 2));
        state.remove("c");
        state.remove("b");
        assert_eq!(state.active, None);
    }
}
