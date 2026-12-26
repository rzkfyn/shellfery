//! Settings with the fields and JSON names of `src/stores/settingsStore.ts`, saved to
//! `settings.json` in the native app's config folder.

use std::path::PathBuf;
use std::sync::Mutex;

use gpui_kit::{App, Global};
use serde::{Deserialize, Serialize};
use shellferry_core::paths;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    Block,
    Underline,
    Bar,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Terminal,
    Split,
    Sftp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DoubleClickAction {
    Transfer,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileEditor {
    Builtin,
    System,
    Custom,
}

/// Which keyboard shortcuts the terminal uses. macOS always uses its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeymapChoice {
    Auto,
    Windows,
    Linux,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub app_font_family: String,
    pub font_size: f32,
    pub font_family: String,
    pub line_height: f32,
    pub cursor_style: CursorStyle,
    pub cursor_blink: bool,
    pub scrollback: usize,
    pub copy_on_select: bool,
    pub confirm_close_session: bool,
    pub sftp_show_hidden_files: bool,
    pub sftp_sync_to_terminal: bool,
    pub sftp_sync_from_terminal: bool,
    pub default_view_mode: ViewMode,
    pub file_double_click_action: DoubleClickAction,
    pub file_editor_type: FileEditor,
    pub custom_editor_command: String,
    pub keymap: KeymapChoice,
    /// macOS: Option sends ESC and the key instead of typing a character.
    pub option_as_alt: bool,
    // The React app keeps these two outside its settings object.
    pub terminal_theme: String,
    /// Width of the terminal in split view, 20 to 80.
    pub terminal_split_percent: f32,
    // One-time flags, outside the React settings object too.
    pub theme_picked: bool,
    pub import_offered: bool,
    pub vault_banner_dismissed: bool,
    pub recovery_banner_dismissed: bool,
    // The SFTP view: the React app keeps these in localStorage.
    /// Width of the local column, 20 to 80.
    pub sftp_split_percent: f32,
    /// Height of each directory tree, 15 to 80.
    pub sftp_local_tree_percent: f32,
    pub sftp_remote_tree_percent: f32,
    pub sftp_show_trees: bool,
    pub sftp_size_width: f32,
    pub sftp_modified_width: f32,
    pub sftp_show_size: bool,
    pub sftp_show_modified: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            app_font_family: r#"-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Helvetica, Arial, sans-serif"#.into(),
            font_size: 13.,
            font_family: "'JetBrains Mono', Menlo, Monaco, 'Cascadia Code', Consolas, monospace".into(),
            line_height: 1.25,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
            scrollback: 5000,
            copy_on_select: false,
            confirm_close_session: true,
            sftp_show_hidden_files: true,
            sftp_sync_to_terminal: true,
            sftp_sync_from_terminal: false,
            default_view_mode: ViewMode::Terminal,
            file_double_click_action: DoubleClickAction::Transfer,
            file_editor_type: FileEditor::Builtin,
            custom_editor_command: String::new(),
            keymap: KeymapChoice::Auto,
            option_as_alt: false,
            terminal_theme: "midnight".into(),
            terminal_split_percent: 50.,
            theme_picked: false,
            import_offered: false,
            vault_banner_dismissed: false,
            recovery_banner_dismissed: false,
            sftp_split_percent: 50.,
            sftp_local_tree_percent: 35.,
            sftp_remote_tree_percent: 35.,
            sftp_show_trees: true,
            sftp_size_width: 64.,
            sftp_modified_width: 96.,
            sftp_show_size: true,
            sftp_show_modified: true,
        }
    }
}

struct Store(Settings);

impl Global for Store {}

/// Newest unwritten content. `flush` holds `WRITING`, so the last change always wins.
static PENDING: Mutex<Option<String>> = Mutex::new(None);
static WRITING: Mutex<()> = Mutex::new(());

fn file() -> Result<PathBuf, String> {
    Ok(paths::config_dir()?.join("settings.json"))
}

/// Writes what `update` queued. Also called on quit.
pub fn flush() {
    let _writing = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let pending = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(json) = pending else { return };
    let written = file()
        .and_then(|path| paths::write_atomic(&path, json.as_bytes()).map_err(|e| e.to_string()));
    if let Err(e) = written {
        eprintln!("[ShellFerry] could not save settings: {e}");
    }
}

/// Reads the file once, before the window opens.
pub fn init(cx: &mut App) {
    let settings = file()
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    cx.set_global(Store(settings));
}

pub fn get(cx: &App) -> &Settings {
    &cx.global::<Store>().0
}

/// Changes settings, saves them off the UI thread and redraws every window.
pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let store = cx.global_mut::<Store>();
    change(&mut store.0);
    match serde_json::to_string_pretty(&store.0) {
        Ok(json) => {
            *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(json);
            std::thread::spawn(flush);
        }
        Err(e) => eprintln!("[ShellFerry] could not serialise settings: {e}"),
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::{Settings, ViewMode};

    #[test]
    fn missing_fields_take_the_defaults_and_names_match_the_web_app() {
        let settings: Settings =
            serde_json::from_str(r#"{"defaultViewMode":"sftp","sftpShowHiddenFiles":false}"#)
                .unwrap();
        assert_eq!(settings.default_view_mode, ViewMode::Sftp);
        assert!(!settings.sftp_show_hidden_files);
        assert_eq!(settings.scrollback, Settings::default().scrollback);
    }
}
