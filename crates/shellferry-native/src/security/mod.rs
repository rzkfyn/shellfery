//! Owner: security (vault, TOTP, app lock, biometrics, Monitor panel, Security tab).

mod guard;
mod lock;
mod monitor;
mod remote;
// Opened by screens the shell owner builds, so nothing here calls them yet.
#[allow(dead_code)]
mod modal;
#[allow(dead_code)]
mod onboarding;
#[allow(dead_code)]
mod settings_tab;
#[allow(dead_code)]
mod two_factor;
#[allow(dead_code)]
mod vault_dialog;
#[allow(dead_code)]
mod widgets;

use gpui_kit::*;

// For the shell owner: the dialogs, the Settings section and whether credentials may be saved.
#[allow(unused_imports)]
pub use guard::{is_locked, is_secured};
pub use lock::LockScreen;
pub use monitor::MonitorPanel;
#[allow(unused_imports)]
pub use onboarding::{open as open_onboarding, Onboarded};
#[allow(unused_imports)]
pub use settings_tab::{ReportIssue, SecuritySettings};
#[allow(unused_imports)]
pub use two_factor::open as open_two_factor;
#[allow(unused_imports)]
pub use vault_dialog::open as open_vault;

macro_rules! placeholder_panel {
    ($name:ident, $title:literal) => {
        pub struct $name {}

        impl $name {
            pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
                Self {}
            }
        }

        impl Render for $name {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().p_3().child($title)
            }
        }
    };
}

placeholder_panel!(SecurityPanel, "Security");
