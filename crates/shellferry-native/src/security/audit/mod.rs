//! The Security view: an audit of the server for signs of intrusion.

mod page;
mod password;
mod rules;
mod run;
mod store;

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use gpui_kit::*;
use shellferry_core::ssh;

use self::rules::Report;
use self::run::Update;
use self::store::Saved;
use crate::common::bus::Bus;
use crate::common::jobs;
use crate::common::settings::ViewMode;
use crate::common::state::{self, Session, Status};
use crate::security::guard;

/// The server the page is about.
#[derive(Clone, PartialEq)]
struct Target {
    session: String,
    /// `user@host:port`, which results are stored under.
    server: String,
    connected: bool,
}

struct Running {
    server: String,
    step: String,
    cancel: Arc<AtomicBool>,
}

pub struct SecurityPanel {
    target: Option<Target>,
    loading: bool,
    saved: Option<Saved>,
    /// Derived from `saved`.
    report: Report,
    running: Option<Running>,
    full: bool,
    error: Option<String>,
    /// Keys of the rows that are expanded.
    open: HashSet<String>,
    focus: FocusHandle,
}

fn target(session: &Session) -> Target {
    let config = &session.config;
    Target {
        session: session.id().to_string(),
        server: format!("{}@{}:{}", config.username, config.host, config.port),
        connected: session.status == Status::Connected,
    }
}

impl SecurityPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&state::entity(cx), window, |view, _, window, cx| {
            view.follow(window, cx)
        })
        .detach();
        // Locking stops a running check, which closes its channel on the server.
        let security = guard::entity(cx);
        cx.observe(&security, |view, _, cx| {
            if view.running.is_some() && guard::is_locked(cx) {
                view.cancel(cx);
                view.error = Some("The check was stopped because the app locked.".into());
            }
        })
        .detach();
        Self {
            target: None,
            loading: false,
            saved: None,
            report: Report::default(),
            running: None,
            full: false,
            error: None,
            open: HashSet::new(),
            focus: cx.focus_handle(),
        }
    }

    /// Shows the active session's server and its last result.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = state::read(cx).active_session().map(target);
        if wanted == self.target {
            return;
        }
        let changed = wanted.as_ref().map(|t| &t.server) != self.target.as_ref().map(|t| &t.server);
        self.target = wanted;
        if changed {
            self.show(None, cx);
            self.error = None;
            self.open.clear();
            if let Some(server) = self.target.as_ref().map(|t| t.server.clone()) {
                self.loading = true;
                let wanted = server.clone();
                jobs::run(
                    window,
                    cx,
                    move || store::load(&wanted),
                    move |view, result, _, cx| {
                        if view.server() != Some(server.as_str()) {
                            return;
                        }
                        view.loading = false;
                        match result {
                            Ok(saved) => view.show(saved, cx),
                            Err(e) => view.error = Some(e),
                        }
                        cx.notify();
                    },
                );
            } else {
                self.loading = false;
            }
        }
        cx.notify();
    }

    fn server(&self) -> Option<&str> {
        self.target.as_ref().map(|t| t.server.as_str())
    }

    fn show(&mut self, saved: Option<Saved>, cx: &mut Context<Self>) {
        self.report = saved.as_ref().map(Saved::report).unwrap_or_default();
        self.saved = saved;
        self.badge(cx);
        cx.notify();
    }

    fn badge(&self, cx: &mut Context<Self>) {
        let count = self
            .saved
            .as_ref()
            .map_or(0, |s| store::attention(&self.report, &s.marks));
        // Deferred: this may run while the state is being observed.
        cx.defer(move |cx| {
            if state::read(cx).security_badge != count {
                state::update(cx, |s| s.security_badge = count);
            }
        });
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone().filter(|t| t.connected) else {
            return;
        };
        if self.running.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.running = Some(Running {
            server: target.server.clone(),
            step: "Connecting".into(),
            cancel: cancel.clone(),
        });
        self.error = None;
        // Keeps Tab inside the page when the button under the focus is replaced.
        self.focus.focus(window, cx);
        cx.notify();

        let (sessions, bus, full) = (state::core(cx).sessions, Bus::new(), self.full);
        let (sender, stopped) = (bus.clone(), cancel.clone());
        let server = target.server.clone();
        thread::spawn(move || {
            let send = |update| sender.send(update);
            let result = run::check(
                &sessions,
                &target.session,
                target.server,
                full,
                &stopped,
                &send,
            )
            .and_then(|mut saved| {
                jobs::locked(move || {
                    // An unreadable old result must not stop the new one.
                    let previous = store::load(&saved.server).ok().flatten();
                    saved.follow(previous.as_ref());
                    let stored = store::save(&saved);
                    Ok((saved, stored.err()))
                })()
            });
            match result {
                Ok((saved, warning)) => {
                    if let Some(e) = warning {
                        sender.send(Update::Warning(format!("Not saved: {e}")));
                        eprintln!("[ShellFerry] could not save the security result: {e}");
                    }
                    sender.send(Update::Done(Ok(Box::new(saved))));
                }
                Err(e) => sender.send(Update::Done(Err(e))),
            }
        });
        cx.spawn_in(window, async move |view, cx| loop {
            for update in bus.recv().await {
                let done = matches!(update, Update::Done(_));
                let alive = view.update_in(cx, |view, window, cx| {
                    view.take(update, &server, &cancel, window, cx)
                });
                if alive.is_err() || done {
                    return;
                }
            }
        })
        .detach();
    }

    fn take(
        &mut self,
        update: Update,
        server: &str,
        cancel: &Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A cancelled check says nothing more, and cannot touch a newer one.
        if cancel.load(Ordering::SeqCst) {
            return;
        }
        match update {
            Update::Step(step) => {
                if let Some(running) = &mut self.running {
                    running.step = step;
                }
            }
            Update::Warning(warning) => self.error = Some(warning),
            Update::Password { wrong, reply } => password::ask(wrong, reply, window, cx),
            Update::Done(result) => {
                self.running = None;
                if self.server() == Some(server) {
                    match result {
                        Ok(saved) => self.show(Some(*saved), cx),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(running) = self.running.take() {
            running.cancel.store(true, Ordering::SeqCst);
        }
        cx.notify();
    }

    /// "This was me" / "Not me"; `None` takes it back.
    fn mark(
        &mut self,
        ip: String,
        mine: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(saved) = &mut self.saved else {
            return;
        };
        match mine {
            Some(mine) => saved.marks.insert(ip, mine),
            None => saved.marks.remove(&ip),
        };
        let copy = saved.clone();
        self.badge(cx);
        self.focus.focus(window, cx);
        cx.notify();
        jobs::run(
            window,
            cx,
            jobs::locked(move || store::save(&copy)),
            |view, result, _, cx| {
                view.error = result.err().map(|e| format!("Could not save: {e}"));
                cx.notify();
            },
        );
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(server) = self.server().map(String::from) else {
            return;
        };
        self.show(None, cx);
        self.focus.focus(window, cx);
        jobs::run(
            window,
            cx,
            jobs::locked(move || store::delete(&server)),
            |view, result, _, cx| {
                view.error = result.err().map(|e| format!("Could not delete: {e}"));
                cx.notify();
            },
        );
    }

    /// Types a command into the terminal and leaves it for the user to read and run.
    fn fill_terminal(&mut self, command: &str, cx: &mut Context<Self>) {
        let Some(target) = self.target.as_ref().filter(|t| t.connected) else {
            self.error = Some("Connect the session first".into());
            return cx.notify();
        };
        // Templates are fixed and their values checked; still, never send Enter or controls.
        if command.chars().any(char::is_control) {
            return;
        }
        match ssh::write_ssh(
            &state::core(cx).sessions,
            &target.session,
            command.as_bytes(),
        ) {
            Ok(()) => state::update(cx, |s| {
                s.panel = None;
                if s.view == ViewMode::Sftp {
                    s.view = ViewMode::Terminal;
                }
            }),
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }

    fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.open.remove(key) {
            self.open.insert(key.to_string());
        }
        cx.notify();
    }
}
