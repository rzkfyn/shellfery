//! The dashboard's Passkey button (`Dashboard.tsx`, `handleTogglePasskey`): switches the
//! biometric lock after the OS verified the user.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::*;
use shellferry_core::biometrics;

use super::guard;
use super::widgets::BIOMETRIC_NAME;
use crate::common::jobs;
use crate::shell::dialogs;

fn notice(message: String, window: &mut Window, cx: &mut App) {
    dialogs::confirm(
        "Biometric Authentication",
        message,
        "OK",
        false,
        |_, _| {},
        window,
        cx,
    );
}

pub fn toggle(window: &mut Window, cx: &mut App) {
    // One OS prompt at a time.
    static ASKING: AtomicBool = AtomicBool::new(false);
    let Some(security) = guard::read(cx) else {
        return;
    };
    let (enabled, available) = (security.biometric_enabled, security.biometric_available);
    if !enabled && !available {
        let message = format!(
            "Biometric authentication not configured. Set up {BIOMETRIC_NAME} in System Settings."
        );
        return notice(message, window, cx);
    }
    if ASKING.swap(true, Ordering::SeqCst) {
        return;
    }
    let reason = if enabled {
        "Verify identity to disable Passkey".to_string()
    } else {
        format!("Enable {BIOMETRIC_NAME} / Passkey for ShellFerry")
    };
    let answer = jobs::blocking(move || biometrics::request_biometric_verification(&reason));
    window
        .spawn(cx, async move |cx| {
            let answer = answer.await;
            ASKING.store(false, Ordering::SeqCst);
            let _ = cx.update(|window, cx| {
                // An answer that arrives after the app locked changes nothing.
                if guard::is_locked(cx) {
                    return;
                }
                match answer {
                    Some(Ok(true)) => guard::set_biometric(!enabled, cx),
                    Some(Err(e)) => notice(e, window, cx),
                    _ => {}
                }
            });
        })
        .detach();
}
