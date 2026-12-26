//! The History side panel: the server's shell history, searchable, with favorites kept as the
//! saved connection's quick commands.

mod fill;
mod parse;
mod read;
mod secrets;
mod view;

use std::ops::Range;
use std::rc::Rc;
use std::time::SystemTime;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use shellferry_core::storage::QuickCommand;

use self::parse::{Entry, History};
use crate::common::state::{self, Panel, Status};
use crate::common::{connections, jobs};
use crate::terminal::commands::saved_connection;

enum Load {
    Loading,
    Ready(History),
    Failed(String),
}

pub struct HistoryPanel {
    search: Entity<InputState>,
    favorites: bool,
    load: Load,
    /// Session the history belongs to; `None` while the panel is closed.
    session: Option<String>,
    /// Only the newest read is shown.
    generation: u64,
    /// The rows shown, after the All/Favorites switch and the search.
    rows: Rc<Vec<Entry>>,
    notice: Option<SharedString>,
    waiting: bool,
}

/// Byte ranges of `query` in `text`, ignoring ASCII case.
fn matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let query = query.to_ascii_lowercase();
    text.to_ascii_lowercase()
        .match_indices(&query)
        .map(|(at, found)| at..at + found.len())
        .collect()
}

fn filter(entries: &[Entry], query: &str) -> Vec<Entry> {
    let query = query.to_ascii_lowercase();
    entries
        .iter()
        .filter(|e| e.command.to_ascii_lowercase().contains(&query))
        .cloned()
        .collect()
}

fn age(at: u64, now: u64) -> String {
    match now.saturating_sub(at) {
        0..60 => "just now".into(),
        s @ 60..3600 => format!("{} min ago", s / 60),
        s @ 3600..86400 => format!("{} h ago", s / 3600),
        86400..172800 => "yesterday".into(),
        s => format!("{} days ago", s / 86400),
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl HistoryPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search history"));
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        })
        .detach();
        cx.observe_in(&state::entity(cx), window, |this, _, window, cx| {
            this.follow(window, cx)
        })
        .detach();
        // Stars follow the Commands menu and the other way round.
        cx.observe(&connections::entity(cx), |this, _, cx| this.refilter(cx))
            .detach();
        Self {
            search,
            favorites: false,
            load: Load::Loading,
            session: None,
            generation: 0,
            rows: Rc::default(),
            notice: None,
            waiting: false,
        }
    }

    /// Reads when the panel opens or shows another session; forgets everything when it closes.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = state::read(cx);
        let shown = (state.panel == Some(Panel::History))
            .then(|| state.active.clone())
            .flatten();
        if shown != self.session {
            self.session = shown;
            self.notice = None;
            self.load = Load::Loading;
            self.generation += 1;
            if self.session.is_some() {
                self.refresh(window, cx);
            }
        }
        // Opened while the session was away: read as soon as it is back.
        let connected = state::read(cx)
            .active_session()
            .is_some_and(|s| s.status == Status::Connected);
        if self.session.is_some() && self.waiting && connected {
            self.refresh(window, cx);
        } else if self.favorites {
            self.refilter(cx);
        } else {
            cx.notify();
        }
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = state::read(cx).active_session() else {
            return;
        };
        let (id, user) = (session.id().to_string(), session.config.username.clone());
        self.waiting = session.status != Status::Connected;
        if self.waiting {
            self.load =
                Load::Failed("Not connected. The history is read once the session is back.".into());
        } else {
            self.load = Load::Loading;
            self.generation += 1;
            let generation = self.generation;
            let core = state::core(cx);
            jobs::run(
                window,
                cx,
                move || read::read(&core.sessions, &id, &user),
                move |this, result, _, cx| {
                    if this.generation == generation {
                        this.load = match result {
                            Ok(history) => Load::Ready(history),
                            Err(error) => Load::Failed(error),
                        };
                        this.refilter(cx);
                    }
                },
            );
        }
        self.refilter(cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value();
        let rows = if self.favorites {
            let saved: Vec<Entry> = self
                .quick_commands(cx)
                .into_iter()
                .map(|c| Entry {
                    command: c.command,
                    at: None,
                })
                .collect();
            filter(&saved, &query)
        } else if let Load::Ready(history) = &self.load {
            filter(&history.entries, &query)
        } else {
            Vec::new()
        };
        self.rows = Rc::new(rows);
        cx.notify();
    }

    fn quick_commands(&self, cx: &App) -> Vec<QuickCommand> {
        state::read(cx)
            .active_session()
            .map(|s| s.quick_commands.clone())
            .unwrap_or_default()
    }

    /// Why the star cannot be used, if it cannot.
    fn star_blocked(&self, cx: &App) -> Option<&'static str> {
        let session = state::read(cx).active_session()?;
        if session.saved_id.is_none() {
            Some("Favorites need a saved connection. Save this host first.")
        } else if saved_connection(cx).is_none() {
            Some("The saved connection is not available. Unlock the vault to use favorites.")
        } else {
            None
        }
    }

    fn toggle_star(&mut self, command: &str, cx: &mut Context<Self>) {
        let Some(mut profile) = saved_connection(cx) else {
            return;
        };
        let count = profile.quick_commands.len();
        profile.quick_commands.retain(|c| c.command != command);
        if profile.quick_commands.len() == count {
            profile.quick_commands.push(QuickCommand {
                id: uuid::Uuid::new_v4().to_string(),
                label: command.to_string(),
                command: command.to_string(),
            });
        }
        self.notice = None;
        let view = cx.weak_entity();
        connections::save(profile, cx, move |result, cx| {
            if let Err(error) = result {
                let _ = view.update(cx, |this, cx| {
                    this.notice = Some(format!("Could not save the favorite: {error}").into());
                    cx.notify();
                });
            }
        });
    }

    fn fill(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = match fill::fill(command, window, cx) {
            Ok(note) => note.map(Into::into),
            Err(error) => Some(error.into()),
        };
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{age, filter, matches, Entry};

    #[test]
    fn search_ignores_case_and_marks_every_match() {
        let entry = |command: &str| Entry {
            command: command.into(),
            at: None,
        };
        let all = [entry("Git pull"), entry("ls"), entry("git push é")];
        assert_eq!(filter(&all, "git"), [all[0].clone(), all[2].clone()]);
        assert_eq!(matches("é Git git", "GIT"), [3..6, 7..10]);
        assert!(matches("ls", "").is_empty());
    }

    #[test]
    fn ages() {
        assert_eq!(age(100, 130), "just now");
        assert_eq!(age(0, 3599), "59 min ago");
        assert_eq!(age(0, 90_000), "yesterday");
        assert_eq!(age(0, 400_000), "4 days ago");
    }
}
