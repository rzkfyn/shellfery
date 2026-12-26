//! Owner: security (vault, TOTP, app lock, biometrics, Monitor panel, Security tab).

mod audit;
mod guard;
mod lock;
mod modal;
mod monitor;
mod onboarding;
mod passkey;
mod remote;
mod settings_tab;
mod two_factor;
mod vault_dialog;
mod widgets;

pub use audit::SecurityPanel;
pub use guard::{entity, is_locked, is_secured, read};
pub use lock::LockScreen;
pub use monitor::MonitorPanel;
pub use onboarding::{open as open_onboarding, Onboarded};
pub use passkey::toggle as toggle_passkey;
pub use settings_tab::{ReportIssue, SecuritySettings};
pub use two_factor::open as open_two_factor;
pub use vault_dialog::open as open_vault;
pub use widgets::BIOMETRIC_NAME;
