//! App lock state: whether the app is locked, what protects it, idle time and the vault attempt
//! limit. As in `App.tsx`, `totpStore.ts` and `biometricStore.ts`.

use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{App, AppContext as _, Entity, Global};
use shellferry_core::totp::{self, TotpConfig};
use shellferry_core::{biometrics, paths};

use crate::common::jobs;

const IDLE_CHECK: Duration = Duration::from_secs(10);
pub const VAULT_ATTEMPTS: u32 = 5;
const VAULT_LOCKOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    /// Security settings are still being read; nothing may show yet.
    Checking,
    Locked,
    Open,
}

pub struct Security {
    pub gate: Gate,
    pub totp: TotpConfig,
    pub biometric_enabled: bool,
    pub biometric_available: bool,
    /// Why the security settings could not be read at startup. The app stays locked.
    pub error: Option<String>,
    // Kept here, not in the dialog, so closing it cannot reset the limit.
    vault_failures: u32,
    vault_locked_until: Option<Instant>,
    last_activity: SystemTime,
}

impl Security {
    pub fn secured(&self) -> bool {
        self.totp.enabled || self.biometric_enabled
    }

    /// Seconds left of the vault lockout, 0 when unlocking is allowed.
    pub fn vault_wait(&self) -> u64 {
        self.vault_locked_until
            .and_then(|until| until.checked_duration_since(Instant::now()))
            .map_or(0, |left| left.as_secs() + 1)
    }

    /// Counts a wrong master password and returns the attempts left before the lockout.
    pub fn vault_failed(&mut self) -> u32 {
        if self.vault_locked_until.is_some_and(|u| u <= Instant::now()) {
            self.vault_reset();
        }
        self.vault_failures += 1;
        let left = VAULT_ATTEMPTS.saturating_sub(self.vault_failures);
        if left == 0 {
            self.vault_locked_until = Some(Instant::now() + VAULT_LOCKOUT);
        }
        left
    }

    pub fn vault_reset(&mut self) {
        self.vault_failures = 0;
        self.vault_locked_until = None;
    }
}

/// `idle_mins` 0 never locks. A clock that went backwards counts as no idle time.
fn idle_expired(idle_mins: u32, last: SystemTime, now: SystemTime) -> bool {
    idle_mins > 0
        && now
            .duration_since(last)
            .is_ok_and(|idle| idle.as_secs() >= u64::from(idle_mins) * 60)
}

struct GlobalSecurity(Entity<Security>);

impl Global for GlobalSecurity {}

/// Created on first use, which starts the startup check.
pub fn entity(cx: &mut App) -> Entity<Security> {
    if let Some(global) = cx.try_global::<GlobalSecurity>() {
        return global.0.clone();
    }
    let security = cx.new(|_| Security {
        gate: Gate::Checking,
        totp: TotpConfig {
            enabled: false,
            idle_timeout_mins: 15,
            has_backup_codes: false,
        },
        biometric_enabled: false,
        biometric_available: false,
        error: None,
        vault_failures: 0,
        vault_locked_until: None,
        last_activity: SystemTime::now(),
    });
    cx.set_global(GlobalSecurity(security.clone()));
    refresh(cx);
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(IDLE_CHECK).await;
        cx.update(lock_if_idle);
    })
    .detach();
    security
}

pub fn read(cx: &App) -> Option<&Security> {
    cx.try_global::<GlobalSecurity>().map(|g| g.0.read(cx))
}

/// True until the startup check passed and whenever the app is locked.
pub fn is_locked(cx: &App) -> bool {
    read(cx).is_none_or(|s| s.gate != Gate::Open)
}

/// Whether credentials may be saved: an authenticator or biometric lock is on.
// For the shell owner's save flows.
#[allow(dead_code)]
pub fn is_secured(cx: &App) -> bool {
    read(cx).is_some_and(Security::secured)
}

pub fn update<R>(cx: &mut App, change: impl FnOnce(&mut Security) -> R) -> R {
    entity(cx).update(cx, |security, cx| {
        cx.notify();
        change(security)
    })
}

/// Runs `work` off the UI thread and `done` on it, for work not tied to a view.
pub fn background<T: Send + 'static>(
    cx: &mut App,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(T, &mut App) + 'static,
) {
    let result = jobs::blocking(work);
    cx.spawn(async move |cx| {
        if let Some(value) = result.await {
            cx.update(|cx| done(value, cx));
        }
    })
    .detach();
}

fn biometric_file() -> Result<std::path::PathBuf, String> {
    // Its own file: "Reset to Defaults" must never switch the lock off.
    Ok(paths::config_dir()?.join("biometric-lock"))
}

/// Re-reads what protects the app. The first call also decides whether to start locked.
pub fn refresh(cx: &mut App) {
    background(
        cx,
        jobs::locked(|| {
            let available = biometrics::check_biometric_available().unwrap_or(false);
            let enabled = biometric_file().and_then(|path| match std::fs::read(path) {
                Ok(text) => Ok(text == b"true"),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(e) => Err(format!("Failed to read security configuration: {e}")),
            });
            (available, enabled, totp::get_config())
        }),
        |(available, enabled, config), cx| {
            update(cx, |s| {
                s.biometric_available = available;
                let error = enabled.as_ref().err().or(config.as_ref().err()).cloned();
                s.biometric_enabled = enabled.unwrap_or(s.biometric_enabled);
                if let Ok(config) = config {
                    s.totp = config;
                }
                if s.gate == Gate::Checking {
                    // Fail closed: an unreadable configuration locks.
                    s.gate = if s.secured() || error.is_some() {
                        Gate::Locked
                    } else {
                        Gate::Open
                    };
                    s.error = error;
                }
            })
        },
    );
}

/// Turns the biometric lock on or off and saves that.
pub fn set_biometric(enabled: bool, cx: &mut App) {
    update(cx, |s| s.biometric_enabled = enabled);
    background(
        cx,
        jobs::locked(move || {
            let text: &[u8] = if enabled { b"true" } else { b"false" };
            biometric_file()
                .and_then(|path| paths::write_atomic(&path, text).map_err(|e| e.to_string()))
        }),
        |result, _| {
            if let Err(e) = result {
                eprintln!("[ShellFerry] could not save the biometric setting: {e}");
            }
        },
    );
}

pub fn unlock(cx: &mut App) {
    update(cx, |s| {
        s.gate = Gate::Open;
        s.error = None;
        s.last_activity = SystemTime::now();
    });
}

pub fn touch(cx: &mut App) {
    if let Some(global) = cx.try_global::<GlobalSecurity>() {
        // No notify: this runs on every mouse move.
        global.0.clone().update(cx, |s, _| {
            // While locked the clock does not matter; `unlock` restarts it.
            s.last_activity = SystemTime::now();
        });
    }
}

fn lock_if_idle(cx: &mut App) {
    let due = read(cx).is_some_and(|s| {
        s.gate == Gate::Open
            && s.secured()
            && idle_expired(s.totp.idle_timeout_mins, s.last_activity, SystemTime::now())
    });
    if due {
        update(cx, |s| s.gate = Gate::Locked);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use shellferry_core::totp::TotpConfig;

    use super::{idle_expired, Gate, Security};

    #[test]
    fn idle_lock_respects_the_timeout() {
        let start = SystemTime::UNIX_EPOCH;
        let after = |secs| start + Duration::from_secs(secs);
        assert!(!idle_expired(5, start, after(299)));
        assert!(idle_expired(5, start, after(300)));
        assert!(!idle_expired(0, start, after(1 << 30)));
        assert!(!idle_expired(5, after(10), start));
    }

    #[test]
    fn five_wrong_passwords_lock_the_vault() {
        let mut security = Security {
            gate: Gate::Open,
            totp: TotpConfig {
                enabled: false,
                idle_timeout_mins: 15,
                has_backup_codes: false,
            },
            biometric_enabled: false,
            biometric_available: false,
            error: None,
            vault_failures: 0,
            vault_locked_until: None,
            last_activity: SystemTime::now(),
        };
        let left: Vec<u32> = (0..5).map(|_| security.vault_failed()).collect();
        assert_eq!(left, [4, 3, 2, 1, 0]);
        assert!(security.vault_wait() > 0);
    }
}
