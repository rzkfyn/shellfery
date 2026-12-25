pub use shellferry_core::{
    biometrics, events, local_fs, migrate, models, paths, session, sftp, ssh, storage, totp, vault,
};

use std::sync::Arc;

use events::{Event, EventSink};
use models::{PaginatedEntries, SessionConfig};
use session::SessionManager;
use storage::SavedConnection;
use tauri::{AppHandle, Emitter, Manager, State};
use totp::{TotpConfig, TotpSetupInfo};
use vault::{VaultState, VaultStatus};

/// Must match `identifier` in tauri.conf.json (enforced by test).
pub const IDENTIFIER: &str = "io.github.rzkfyn.shellferry";

/// Core events under the names the React side listens to.
pub fn event_sink<R: tauri::Runtime>(app: AppHandle<R>) -> EventSink {
    Arc::new(move |event| {
        let _ = match event {
            Event::SshData { session_id, data } => {
                app.emit(&format!("ssh:data:{session_id}"), data)
            }
            Event::SshClosed { session_id } => app.emit(&format!("ssh:closed:{session_id}"), ()),
            Event::TransferProgress(update) => {
                app.emit(&format!("transfer:progress:{}", update.transfer_id), update)
            }
        };
    })
}

/// Plain `fn` commands run on the main thread; anything that can block goes through here.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| format!("Task failed: {}", e))?
}

/// Vault, profile and TOTP files are read-modify-write: one command at a time, so concurrent saves
/// cannot lose data and a backup code cannot be used twice.
async fn data_task<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    static DATA_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    blocking(move || {
        let _guard = DATA_LOCK.lock();
        work()
    })
    .await
}

#[tauri::command]
fn ping() -> &'static str {
    "pong"
}

#[tauri::command]
fn trim_memory() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX)
            .map_err(|e| format!("Failed to trim working set: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Only http and https URLs are allowed".to_string());
    }
    if url.chars().any(|c| c.is_control() || c == '"' || c == '\'' || c == '`') {
        return Err("URL contains invalid characters".to_string());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL: {}", e))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map_err(|e| format!("Failed to open URL: {}", e))?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
async fn list_connections(vault_state: State<'_, VaultState>) -> Result<Vec<SavedConnection>, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::list_vault_connections(&vault_state)
    })
    .await
}

#[tauri::command]
async fn save_connection(
    vault_state: State<'_, VaultState>,
    connection: SavedConnection,
) -> Result<SavedConnection, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::save_vault_connection(&vault_state, connection)
    })
    .await
}

#[tauri::command]
async fn delete_connection(vault_state: State<'_, VaultState>, id: String) -> Result<(), String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::delete_vault_connection(&vault_state, &id)
    })
    .await
}

#[tauri::command]
async fn vault_get_status(vault_state: State<'_, VaultState>) -> Result<VaultStatus, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::get_status(&vault_state)
    })
    .await
}

#[tauri::command]
async fn vault_unlock(
    vault_state: State<'_, VaultState>,
    master_password: String,
) -> Result<Vec<SavedConnection>, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::unlock_vault(&vault_state, &master_password)
    })
    .await
}

#[tauri::command]
async fn vault_lock(vault_state: State<'_, VaultState>) -> Result<(), String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::lock_vault(&vault_state)
    })
    .await
}

#[tauri::command]
async fn vault_set_password(
    vault_state: State<'_, VaultState>,
    old_password: Option<String>,
    new_password: String,
) -> Result<String, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::set_master_password(
            &vault_state,
            old_password.as_deref(),
            &new_password,
        )
    })
    .await
}

#[tauri::command]
async fn vault_recover(
    vault_state: State<'_, VaultState>,
    recovery_key: String,
    totp_code: Option<String>,
    new_password: String,
) -> Result<String, String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::recover_vault(
            &vault_state,
            &recovery_key,
            totp_code.as_deref(),
            &new_password,
        )
    })
    .await
}

#[tauri::command]
async fn vault_remove_password(
    vault_state: State<'_, VaultState>,
    current_password: String,
) -> Result<(), String> {
    let vault_state = vault_state.inner().clone();
    data_task(move || {
        vault::remove_master_password(&vault_state, &current_password)
    })
    .await
}

#[tauri::command]
async fn totp_get_config() -> Result<TotpConfig, String> {
    data_task(move || {
        totp::get_config()
    })
    .await
}

#[tauri::command]
fn totp_generate_secret() -> TotpSetupInfo {
    totp::generate_new_totp_secret()
}

#[tauri::command]
async fn totp_update_idle_timeout(mins: u32) -> Result<(), String> {
    data_task(move || {
        totp::update_idle_timeout(mins)
    })
    .await
}

#[tauri::command]
async fn totp_enable(secret: String, code: String) -> Result<Vec<String>, String> {
    data_task(move || {
        totp::enable_totp(&secret, &code)
    })
    .await
}

#[tauri::command]
async fn totp_disable(code_or_backup: String) -> Result<(), String> {
    data_task(move || {
        totp::disable_totp(&code_or_backup)
    })
    .await
}

#[tauri::command]
async fn totp_generate_emergency_recovery_codes() -> Result<Vec<String>, String> {
    data_task(move || {
        totp::generate_emergency_recovery_codes()
    })
    .await
}

#[tauri::command]
async fn totp_validate_login(code_or_backup: String) -> Result<bool, String> {
    data_task(move || {
        totp::validate_login_code(&code_or_backup)
    })
    .await
}

#[tauri::command]
async fn ssh_connect(
    app: AppHandle,
    manager: State<'_, SessionManager>,
    config: SessionConfig,
) -> Result<String, String> {
    eprintln!("[ssh_connect] Connecting to {}:{} as {}", config.host, config.port, config.username);
    let mgr = manager.inner().clone();
    blocking(move || ssh::connect_ssh(event_sink(app), &mgr, config)).await
}

#[tauri::command]
fn ssh_disconnect(manager: State<SessionManager>, session_id: String) -> Result<(), String> {
    eprintln!("[ssh_disconnect] Disconnecting {}", session_id);
    ssh::disconnect_ssh(&manager, &session_id)
}

#[tauri::command]
fn ssh_write(
    manager: State<SessionManager>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    ssh::write_ssh(&manager, &session_id, data.as_bytes())
}

#[tauri::command]
fn ssh_resize_pty(
    manager: State<SessionManager>,
    session_id: String,
    cols: u32,
    rows: u32,
) -> Result<(), String> {
    ssh::resize_pty(&manager, &session_id, cols, rows)
}

#[tauri::command]
async fn local_list_dir(
    path: String,
    offset: usize,
    limit: usize,
) -> Result<PaginatedEntries, String> {
    blocking(move || {
        local_fs::read_local_dir(&path, offset, limit)
    })
    .await
}

#[tauri::command]
async fn sftp_list_dir(
    manager: State<'_, SessionManager>,
    session_id: String,
    remote_path: String,
    offset: usize,
    limit: usize,
) -> Result<PaginatedEntries, String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::list_sftp_dir(&manager, &session_id, &remote_path, offset, limit)
    })
    .await
}

#[tauri::command]
async fn sftp_download(
    app: AppHandle,
    manager: State<'_, SessionManager>,
    session_id: String,
    remote_path: String,
    local_path: String,
    transfer_id: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::download_sftp_file(
            event_sink(app),
            &manager,
            &session_id,
            &remote_path,
            &local_path,
            &transfer_id,
        )
    })
    .await
}

#[tauri::command]
async fn sftp_upload(
    app: AppHandle,
    manager: State<'_, SessionManager>,
    session_id: String,
    local_path: String,
    remote_path: String,
    transfer_id: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::upload_sftp_file(
            event_sink(app),
            &manager,
            &session_id,
            &local_path,
            &remote_path,
            &transfer_id,
        )
    })
    .await
}

#[tauri::command]
fn sftp_cancel_transfer(
    manager: State<SessionManager>,
    transfer_id: String,
) -> Result<(), String> {
    if manager.cancel_transfer(&transfer_id) {
        Ok(())
    } else {
        Err(format!("Transfer {} not active", transfer_id))
    }
}

#[tauri::command]
async fn local_stat(path: String) -> Result<models::FileStatInfo, String> {
    blocking(move || {
        Ok(local_fs::stat_local_path(&path))
    })
    .await
}

#[tauri::command]
async fn sftp_stat(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
) -> Result<models::FileStatInfo, String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::stat_sftp_path(&manager, &session_id, &path)
    })
    .await
}

#[tauri::command]
async fn local_remove(path: String, is_dir: bool) -> Result<(), String> {
    blocking(move || {
        local_fs::remove_local_path(&path, is_dir)
    })
    .await
}

#[tauri::command]
async fn local_rename(old_path: String, new_path: String) -> Result<(), String> {
    blocking(move || {
        local_fs::rename_local_path(&old_path, &new_path)
    })
    .await
}

#[tauri::command]
async fn local_mkdir(path: String) -> Result<(), String> {
    blocking(move || {
        local_fs::create_local_dir(&path)
    })
    .await
}

#[tauri::command]
async fn local_touch(path: String) -> Result<(), String> {
    blocking(move || {
        local_fs::create_local_file(&path)
    })
    .await
}

#[tauri::command]
async fn sftp_remove(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
    is_dir: bool,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::remove_sftp_path(&manager, &session_id, &path, is_dir)
    })
    .await
}

#[tauri::command]
async fn sftp_rename(
    manager: State<'_, SessionManager>,
    session_id: String,
    old_path: String,
    new_path: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::rename_sftp_path(&manager, &session_id, &old_path, &new_path)
    })
    .await
}

#[tauri::command]
async fn sftp_mkdir(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::mkdir_sftp(&manager, &session_id, &path)
    })
    .await
}

#[tauri::command]
async fn sftp_touch(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::touch_sftp(&manager, &session_id, &path)
    })
    .await
}

#[tauri::command]
async fn sftp_chmod(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
    mode: u32,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::chmod_sftp(&manager, &session_id, &path, mode)
    })
    .await
}

#[tauri::command]
async fn sftp_read_text_file(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
    max_bytes: Option<usize>,
) -> Result<String, String> {
    let manager = manager.inner().clone();
    blocking(move || {
        let limit = max_bytes.unwrap_or(2 * 1024 * 1024); // default 2MB
        sftp::read_sftp_text_file(&manager, &session_id, &path, limit)
    })
    .await
}

#[tauri::command]
async fn sftp_write_text_file(
    manager: State<'_, SessionManager>,
    session_id: String,
    path: String,
    content: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::write_sftp_text_file(&manager, &session_id, &path, &content)
    })
    .await
}

#[tauri::command]
async fn local_read_text_file(path: String, max_bytes: Option<usize>) -> Result<String, String> {
    blocking(move || {
        let limit = max_bytes.unwrap_or(2 * 1024 * 1024);
        local_fs::read_local_text_file(&path, limit)
    })
    .await
}

#[tauri::command]
async fn local_write_text_file(path: String, content: String) -> Result<(), String> {
    blocking(move || {
        local_fs::write_local_text_file(&path, &content)
    })
    .await
}

#[tauri::command]
async fn open_in_external_editor(path: String, custom_command: Option<String>) -> Result<(), String> {
    blocking(move || {
        local_fs::open_file_in_editor(&path, custom_command.as_deref())
    })
    .await
}

#[tauri::command]
fn copy_files_to_clipboard(paths: Vec<String>) -> Result<(), String> {
    local_fs::copy_files_to_system_clipboard(&paths)
}

#[tauri::command]
async fn start_native_drag<R: tauri::Runtime>(
    app: AppHandle<R>,
    window: tauri::Window<R>,
    paths: Vec<String>,
    icon: Option<Vec<u8>>,
) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }

    let mut resolved_paths: Vec<std::path::PathBuf> = Vec::new();
    for p in paths {
        let path_buf = if let Ok(val) = local_fs::validate_local_path(&p, local_fs::PathAccessMode::Read) {
            dunce::canonicalize(val).unwrap_or_else(|_| std::path::PathBuf::from(&p))
        } else {
            let mut resolved = p.clone();
            if resolved.starts_with('~') {
                if let Some(h) = dirs::home_dir() {
                    let rest = resolved.trim_start_matches('~').trim_start_matches(|c| c == '/' || c == '\\');
                    resolved = h.join(rest).to_string_lossy().to_string();
                }
            }
            let clean = resolved.trim_start_matches(r"\\?\").replace('/', "\\");
            dunce::canonicalize(&clean).unwrap_or_else(|_| std::path::PathBuf::from(&clean))
        };
        if path_buf.exists() {
            resolved_paths.push(path_buf);
        }
    }

    if resolved_paths.is_empty() {
        return Err("No valid files to drag".to_string());
    }

    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        #[cfg(target_os = "linux")]
        let raw_window = window.gtk_window();
        #[cfg(not(target_os = "linux"))]
        let raw_window = tauri::Result::Ok(window.clone());

        let icon_data = match &icon {
            Some(bytes) => drag::Image::Raw(bytes.clone()),
            None => drag::Image::Raw(include_bytes!("../icons/drag-icon.png").to_vec()),
        };

        let r = match raw_window {
            Ok(w) => drag::start_drag(
                &w,
                drag::DragItem::Files(resolved_paths),
                icon_data,
                |_result, _pos| {},
                drag::Options::default(),
            )
            .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        let _ = tx.send(r);
    })
    .map_err(|e| format!("Failed to dispatch drag: {}", e))?;

    rx.recv().map_err(|e| e.to_string())?
}
#[tauri::command]
async fn sftp_download_sync(
    manager: State<'_, SessionManager>,
    session_id: String,
    remote_path: String,
    local_path: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        sftp::download_sftp_file_sync(&manager, &session_id, &remote_path, &local_path)
    })
    .await
}

#[tauri::command]
async fn local_copy(src: String, dest: String) -> Result<(), String> {
    blocking(move || {
        local_fs::copy_local_item(&src, &dest)
    })
    .await
}

#[tauri::command]
async fn watch_and_sync_remote_file(
    app: AppHandle,
    manager: State<'_, SessionManager>,
    session_id: String,
    remote_path: String,
    local_path: String,
) -> Result<(), String> {
    let manager = manager.inner().clone();
    blocking(move || {
        let payload = serde_json::json!({
            "sessionId": session_id,
            "remotePath": remote_path,
        });
        sftp::watch_remote_file(manager, session_id, remote_path, local_path, move || {
            let _ = app.emit("remote-file-synced", payload.clone());
        })
    })
    .await
}

#[tauri::command]
async fn biometric_is_available() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| {
        biometrics::check_biometric_available()
    })
    .await
    .map_err(|e| format!("Task execution failed: {e}"))?
}

#[tauri::command]
async fn biometric_authenticate(reason: String) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        biometrics::request_biometric_verification(&reason)
    })
    .await
    .map_err(|e| format!("Task execution failed: {e}"))?
}

#[cfg(target_os = "windows")]
fn configure_webview2_environment() {
    let flags = "--disable-features=CalculateNativeWinOcclusion --renderer-process-limit=4 --js-flags=--max-old-space-size=256";
    let combined = match std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        Ok(existing) if !existing.trim().is_empty() => format!("{existing} {flags}"),
        _ => flags.to_string(),
    };
    std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", combined);
}

#[cfg(target_os = "windows")]
fn init_low_memory_listener(app_handle: AppHandle) {
    std::thread::Builder::new()
        .name("low-memory-listener".to_string())
        .spawn(move || unsafe {
            use windows::Win32::Foundation::WAIT_OBJECT_0;
            use windows::Win32::System::Memory::{
                CreateMemoryResourceNotification, LowMemoryResourceNotification,
            };
            use windows::Win32::System::Threading::{
                GetCurrentProcess, SetProcessWorkingSetSize, WaitForSingleObject,
            };

            let handle = match CreateMemoryResourceNotification(LowMemoryResourceNotification) {
                Ok(h) => h,
                Err(e) => {
                    eprintln!("[ShellFerry] Failed to create low memory resource notification: {e}");
                    return;
                }
            };

            loop {
                let wait_res = WaitForSingleObject(handle, 5000);
                if wait_res == WAIT_OBJECT_0 {
                    let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
                    let _ = app_handle.emit("system-low-memory", ());
                    std::thread::sleep(std::time::Duration::from_secs(15));
                }
            }
        })
        .expect("Failed to spawn low memory listener thread");
}

fn setup_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic_info| {
        let panic_msg = format!("{panic_info}");
        eprintln!("[ShellFerry PANIC] {panic_msg}");
        if let Ok(dir) = paths::config_dir() {
            let log_path = dir.join("panic.log");
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let log_line = format!("[{timestamp}] PANIC: {panic_msg}\n");
            use std::io::Write;
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_path) {
                let _ = file.write_all(log_line.as_bytes());
            }
        }
        default_hook(panic_info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First: the panic hook already needs the config dir.
    paths::set_identifier(IDENTIFIER);
    setup_panic_hook();

    #[cfg(target_os = "windows")]
    configure_webview2_environment();

    let session_manager = SessionManager::new();
    let vault_state = VaultState::new();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(move |app| {
            app.manage(session_manager);
            app.manage(vault_state);

            #[cfg(target_os = "windows")]
            init_low_memory_listener(app.handle().clone());

            // Migrate legacy data before the main window (and its WebView2 profile) exists.
            // The window is declared with `create: false` in tauri.conf.json for this reason.
            migrate::run();
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .ok_or("main window config missing")?;
            tauri::WebviewWindowBuilder::from_config(app.handle(), config)?.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ping,
            trim_memory,
            open_url,
            list_connections,
            save_connection,
            delete_connection,
            vault_get_status,
            vault_unlock,
            vault_lock,
            vault_set_password,
            vault_recover,
            vault_remove_password,
            totp_get_config,
            totp_generate_secret,
            totp_update_idle_timeout,
            totp_enable,
            totp_disable,
            totp_generate_emergency_recovery_codes,
            totp_validate_login,
            ssh_connect,
            ssh_disconnect,
            ssh_write,
            ssh_resize_pty,
            local_list_dir,
            sftp_list_dir,
            sftp_download,
            sftp_upload,
            sftp_cancel_transfer,
            local_remove,
            local_rename,
            local_mkdir,
            local_touch,
            local_stat,
            sftp_stat,
            sftp_remove,
            sftp_rename,
            sftp_mkdir,
            sftp_touch,
            sftp_chmod,
            sftp_read_text_file,
            sftp_write_text_file,
            local_read_text_file,
            local_write_text_file,
            open_in_external_editor,
            copy_files_to_clipboard,
            start_native_drag,
            sftp_download_sync,
            local_copy,
            watch_and_sync_remote_file,
            biometric_is_available,
            biometric_authenticate,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn identifier_matches_tauri_conf() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], super::IDENTIFIER);
    }
}
