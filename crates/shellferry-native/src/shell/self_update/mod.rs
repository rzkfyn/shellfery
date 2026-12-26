//! "Update and restart": download, verify, ask, install. `update.rs` finds the releases.

mod install;
mod package;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;

pub use install::{apply, AFTER_UPDATE, APPLY_UPDATE, UPDATE_FAILED};
pub use package::{this_install, Install};

use super::{dialogs, update};
use crate::common::{jobs, state};

/// Where releases come from. Only the update test build can be pointed elsewhere.
pub struct Source {
    pub releases: String,
    pub key: String,
    pub version: String,
    pub test: bool,
}

pub fn source() -> Source {
    #[cfg(feature = "update-test")]
    {
        let var = |name| std::env::var(name).ok();
        if let (Some(releases), Some(key), Some(version)) = (
            var("SHELLFERRY_UPDATE_URL").filter(|url| is_loopback(url)),
            var("SHELLFERRY_UPDATE_KEY"),
            var("SHELLFERRY_UPDATE_VERSION"),
        ) {
            return Source {
                releases,
                key,
                version,
                test: true,
            };
        }
    }
    Source {
        releases: update::RELEASES_URL.into(),
        key: package::PUBLIC_KEY.into(),
        version: update::VERSION.into(),
        test: false,
    }
}

#[cfg(any(test, feature = "update-test"))]
fn is_loopback(url: &str) -> bool {
    url.parse::<ureq::http::Uri>()
        .is_ok_and(|u| u.scheme_str() == Some("http") && u.host() == Some("127.0.0.1"))
}

/// Whether a package may be downloaded from `url`.
pub fn allowed_url(url: &str, _test: bool) -> bool {
    #[cfg(feature = "update-test")]
    if _test && is_loopback(url) {
        return true;
    }
    url.starts_with("https://")
}

#[derive(Default)]
pub enum Step {
    #[default]
    Idle,
    Downloading {
        got: Arc<AtomicU64>,
        total: u64,
        cancel: Arc<AtomicBool>,
    },
    /// Downloaded and verified, waiting for the go-ahead.
    Ready(PathBuf),
    Installing,
    Failed(SharedString),
}

/// The download for this install of the newest release, if it has one.
fn offer(updates: &update::Updates) -> Option<(package::Download, u64)> {
    let install = updates.target.as_ref()?;
    let release = updates.available.as_ref()?;
    let name = package::package_name(install, release.tag.strip_prefix("gpui-v")?);
    let asset = |name: &str| release.assets.iter().find(|a| a.name == name);
    let file = asset(&name)?;
    let signature = asset(&format!("{name}.sig"))?;
    let source = source();
    let download = package::Download {
        url: file.url.clone(),
        signature_url: signature.url.clone(),
        key: source.key,
        https_only: !source.test,
        name,
    };
    Some((download, file.size))
}

/// The label of the update button; `None` leaves only the release page.
pub fn label(cx: &App) -> Option<SharedString> {
    let updates = update::read(cx);
    Some(match &updates.step {
        Step::Downloading { got, total, .. } => {
            let percent = got.load(Ordering::Relaxed) * 100 / (*total).max(1);
            format!("Cancel download ({}%)", percent.min(100)).into()
        }
        Step::Ready(_) => "Restart to update".into(),
        Step::Installing => "Installing...".into(),
        Step::Idle => {
            offer(updates)?;
            "Update and restart".into()
        }
        Step::Failed(_) => {
            offer(updates)?;
            "Try update again".into()
        }
    })
}

/// Why the last attempt failed.
pub fn failure(cx: &App) -> Option<SharedString> {
    match &update::read(cx).step {
        Step::Failed(message) => Some(message.clone()),
        _ => None,
    }
}

fn set(step: Step, cx: &mut App) {
    update::entity(cx).update(cx, |updates, cx| {
        updates.step = step;
        cx.notify();
    });
}

/// Also written where the update test reads it: the app's own output is lost on a restart.
fn log(message: &str) {
    eprintln!("[ShellFerry] update: {message}");
    #[cfg(feature = "update-test")]
    if let Ok(path) = std::env::var("SHELLFERRY_UPDATE_LOG") {
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::File::options()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{message}");
        }
    }
}

/// The Windows setup failed after the app had quit, and started it again.
pub fn setup_failed(cx: &mut App) {
    let message = "The update could not be installed. This version is unchanged.";
    fail(message.into(), cx);
}

fn fail(message: String, cx: &mut App) {
    log(&format!("failed: {message}"));
    update::entity(cx).update(cx, |updates, _| updates.dismissed = false);
    set(Step::Failed(message.into()), cx);
}

/// What a click on the update button does.
pub fn click(window: &mut Window, cx: &mut App) {
    match &update::read(cx).step {
        Step::Idle | Step::Failed(_) => start(window, cx),
        Step::Downloading { cancel, .. } => {
            cancel.store(true, Ordering::Relaxed);
            set(Step::Idle, cx);
        }
        Step::Ready(_) => ask_and_install(window, cx),
        Step::Installing => {}
    }
}

fn downloading(cancel: &Arc<AtomicBool>, cx: &App) -> bool {
    matches!(&update::read(cx).step, Step::Downloading { cancel: c, .. } if Arc::ptr_eq(c, cancel))
}

fn start(window: &mut Window, cx: &mut App) {
    let Some((download, total)) = offer(update::read(cx)) else {
        return;
    };
    let cancel = Arc::new(AtomicBool::new(false));
    let got = Arc::new(AtomicU64::new(0));
    let step = Step::Downloading {
        got: got.clone(),
        total,
        cancel: cancel.clone(),
    };
    set(step, cx);

    let shown = cancel.clone();
    cx.spawn(async move |cx| loop {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        let going = cx.update(|cx| {
            let going = downloading(&shown, cx);
            if going {
                update::entity(cx).update(cx, |_, cx| cx.notify());
            }
            going
        });
        if !going {
            break;
        }
    })
    .detach();

    let flag = cancel.clone();
    let result = jobs::blocking(move || package::fetch(&download, &flag, &got));
    window
        .spawn(cx, async move |cx| {
            let Some(result) = result.await else { return };
            let _ = cx.update(|_, cx| {
                // Cancelled, or replaced by a later attempt.
                if !downloading(&cancel, cx) {
                    return;
                }
                match result {
                    Ok(package) => {
                        set(Step::Ready(package), cx);
                        // A question nobody asked for could be answered by an Enter meant
                        // for a terminal, so with work open it waits for the next click.
                        if open_work(cx).is_none() {
                            install(cx);
                        }
                    }
                    Err(error) => fail(error, cx),
                }
            });
        })
        .detach();
}

/// "2 sessions and 1 transfer", or `None` when a restart ends nothing.
fn ending(sessions: usize, transfers: usize) -> Option<String> {
    let count = |n: usize, what: &str| match n {
        0 => None,
        1 => Some(format!("1 {what}")),
        n => Some(format!("{n} {what}s")),
    };
    let parts: Vec<String> = [count(sessions, "session"), count(transfers, "transfer")]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(" and "))
}

/// What a restart would end now.
fn open_work(cx: &App) -> Option<String> {
    let sessions = state::read(cx).sessions.len();
    ending(sessions, crate::files::active_transfers(cx))
}

fn ask_and_install(window: &mut Window, cx: &mut App) {
    let Some(what) = open_work(cx) else {
        return install(cx);
    };
    dialogs::confirm(
        "Restart to Update",
        format!("Updating restarts ShellFerry and ends {what}. Unsaved editor changes are lost."),
        "Update and restart",
        false,
        |_, cx| install(cx),
        window,
        cx,
    );
}

fn install(cx: &mut App) {
    let updates = update::read(cx);
    let (Step::Ready(package), Some(target)) = (&updates.step, updates.target.clone()) else {
        return;
    };
    let package = package.clone();
    set(Step::Installing, cx);
    log("installing");
    let result = jobs::blocking(move || install::install(&target, &package));
    cx.spawn(async move |cx| {
        let Some(result) = result.await else { return };
        cx.update(|cx| match result {
            Ok(()) => cx.quit(),
            Err(error) => fail(error, cx),
        });
    })
    .detach();
}

/// The update test starts the update without a click.
#[cfg(feature = "update-test")]
pub fn start_by_itself(window: &mut Window, cx: &mut App) {
    if !source().test {
        return;
    }
    let mut started = false;
    let updates = update::entity(cx);
    window
        .observe(&updates, cx, move |_, window, cx| {
            if !started && label(cx).is_some() {
                started = true;
                window.defer(cx, click);
            }
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::{allowed_url, ending, is_loopback};

    #[test]
    fn a_restart_names_what_it_ends() {
        assert_eq!(ending(0, 0), None);
        assert_eq!(ending(1, 0).as_deref(), Some("1 session"));
        assert_eq!(ending(2, 1).as_deref(), Some("2 sessions and 1 transfer"));
    }

    #[test]
    fn only_this_computer_is_loopback() {
        assert!(is_loopback("http://127.0.0.1:8000/releases"));
        assert!(!is_loopback("http://127.0.0.1.example.invalid/"));
        assert!(!is_loopback("http://127.0.0.1:80@example.invalid/"));
        assert!(!is_loopback("https://example.invalid/"));
        assert!(!allowed_url("http://example.invalid/a", false));
    }
}
