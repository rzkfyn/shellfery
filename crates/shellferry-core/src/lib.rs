//! ShellFerry's backend, shared by the Tauri app and the native app. No UI code.

pub mod biometrics;
pub mod events;
pub mod local_fs;
pub mod migrate;
pub mod models;
pub mod paths;
pub mod session;
pub mod sftp;
pub mod ssh;
pub mod storage;
pub mod totp;
pub mod vault;
