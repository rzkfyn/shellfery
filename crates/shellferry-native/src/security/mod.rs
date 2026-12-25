//! Owner: security (vault, TOTP, app lock, biometrics, Monitor panel, Security tab).

mod audit;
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

pub use audit::SecurityPanel;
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
