//! Blocking work (network, disk) off the UI thread, result back on it.

use std::future::Future;
use std::sync::Mutex;

use gpui_kit::{Context, Window};

use super::bus::Bus;

/// Runs `work` on its own thread. An OS thread rather than GPUI's background executor, because a
/// dead link can hold a libssh2 call for 30 seconds. `None` only if the future is polled again.
pub fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> impl Future<Output = Option<T>> {
    let result = Bus::new();
    let sender = result.clone();
    std::thread::spawn(move || sender.send(work()));
    async move { result.recv().await.pop() }
}

/// Runs `work` off the UI thread, then `done` on it. `done` is skipped if the view was dropped
/// meanwhile.
pub fn run<V: 'static, T: Send + 'static>(
    window: &mut Window,
    cx: &mut Context<V>,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) {
    let result = blocking(work);
    cx.spawn_in(window, async move |view, cx| {
        let Some(value) = result.await else { return };
        let _ = view.update_in(cx, |view, window, cx| done(view, value, window, cx));
    })
    .detach();
}

/// Wraps work that reads and rewrites the vault, profile or TOTP files: one at a time, so
/// concurrent saves cannot lose data and a backup code cannot be used twice.
pub fn locked<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    static DATA_LOCK: Mutex<()> = Mutex::new(());
    move || {
        let _guard = DATA_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        work()
    }
}
