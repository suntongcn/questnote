pub mod agents;
pub mod mcp;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow, WindowEvent,
};
use tauri_plugin_fs::FsExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

#[derive(Clone, Copy, Debug, Default, serde::Deserialize)]
pub struct LogicalRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBridgePaths {
    pub exe_path: String,
    pub mcp_script_path: String,
    pub cli_script_path: String,
}

fn content_signature(text: &str) -> (usize, u64) {
    // Fast 64-bit FNV-1a fingerprint to ignore our own internal saves
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    (text.len(), hash)
}

pub struct AppRuntimeState {
    pub locked: AtomicBool,
    pub poller_running: AtomicBool,
    pub unlock_rect: Mutex<Option<LogicalRect>>,
    pub is_quitting: AtomicBool,
    pub watched_file: Mutex<Option<PathBuf>>,
    pub watcher_running: AtomicBool,
    pub last_known_sig: Mutex<Option<(usize, u64)>>,
    pub last_agents_sig: Mutex<Option<(usize, u64)>>,
}

impl Default for AppRuntimeState {
    fn default() -> Self {
        Self {
            locked: AtomicBool::new(false),
            poller_running: AtomicBool::new(false),
            unlock_rect: Mutex::new(None),
            is_quitting: AtomicBool::new(false),
            watched_file: Mutex::new(None),
            watcher_running: AtomicBool::new(false),
            last_known_sig: Mutex::new(None),
            last_agents_sig: Mutex::new(None),
        }
    }
}

fn reveal_main_window(app: &AppHandle, focus_input: bool) {
    let state = app.state::<AppRuntimeState>();
    if state.locked.swap(false, Ordering::SeqCst) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_ignore_cursor_events(false);
        }
        let _ = app.emit("questnote://lock-changed", false);
    }

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if focus_input {
            let _ = app.emit("questnote://focus-quick-input", ());
        }
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let visible = window.is_visible().unwrap_or(false);
        let minimized = window.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = window.hide();
        } else {
            reveal_main_window(app, false);
        }
    }
}

#[tauri::command]
fn get_default_data_dir(app: AppHandle) -> Result<String, String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let portable_data = exe_dir.join("data");
            if portable_data.is_dir() {
                app.fs_scope()
                    .allow_directory(&portable_data, true)
                    .map_err(|e| format!("Failed to authorize install data directory: {e}"))?;
                return Ok(dunce_strip(&portable_data));
            }
        }
    }
    let fallback = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve appDataDir: {e}"))?;
    Ok(dunce_strip(&fallback))
}

#[tauri::command]
fn allow_storage_dir(app: AppHandle, path: String) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Storage path cannot be empty".into());
    }
    let dir = PathBuf::from(trimmed);
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    if !dir.is_dir() {
        return Err("Selected path is not a directory".into());
    }
    app.fs_scope()
        .allow_directory(&dir, true)
        .map_err(|e| format!("Failed to authorize directory scope: {e}"))?;
    Ok(dir.to_string_lossy().to_string())
}

#[tauri::command]
fn mark_internal_write(state: tauri::State<'_, AppRuntimeState>, content: String) {
    let sig = content_signature(&content);
    if let Ok(mut guard) = state.last_known_sig.lock() {
        *guard = Some(sig);
    }
}

#[tauri::command]
fn watch_data_file(app: AppHandle, path: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Watched file path cannot be empty".into());
    }
    let file_path = PathBuf::from(trimmed);
    let state = app.state::<AppRuntimeState>();

    if let Ok(text) = std::fs::read_to_string(&file_path) {
        if let Ok(mut sig_guard) = state.last_known_sig.lock() {
            *sig_guard = Some(content_signature(&text));
        }
    }
    if let Ok(mut path_guard) = state.watched_file.lock() {
        *path_guard = Some(file_path);
    }

    if !state.watcher_running.swap(true, Ordering::SeqCst) {
        let agents_path = agents::resolve_agents_path();
        if let Ok(text) = std::fs::read_to_string(&agents_path) {
            if let Ok(mut sig_guard) = state.last_agents_sig.lock() {
                *sig_guard = Some(content_signature(&text));
            }
        }

        let app_handle = app.clone();
        std::thread::spawn(move || {
            let mut last_path: Option<PathBuf> = None;
            let mut last_meta: Option<(Option<SystemTime>, u64)> = None;
            let mut last_agents_meta: Option<(Option<SystemTime>, u64)> =
                std::fs::metadata(&agents_path)
                    .ok()
                    .map(|m| (m.modified().ok(), m.len()));
            let mut auto_waiting_steps: std::collections::HashMap<String, i64> =
                std::collections::HashMap::new();

            loop {
                std::thread::sleep(Duration::from_millis(600));
                let runtime = app_handle.state::<AppRuntimeState>();
                if runtime.is_quitting.load(Ordering::SeqCst) {
                    runtime.watcher_running.store(false, Ordering::SeqCst);
                    break;
                }

                // 1. Watch primary tasks JSON file (questnote-data.json)
                if let Some(path) = runtime.watched_file.lock().ok().and_then(|g| g.clone()) {
                    if last_path.as_ref() != Some(&path) {
                        last_path = Some(path.clone());
                        last_meta = std::fs::metadata(&path)
                            .ok()
                            .map(|m| (m.modified().ok(), m.len()));
                    } else if let Ok(meta) = std::fs::metadata(&path) {
                        let cur_meta = (meta.modified().ok(), meta.len());
                        if last_meta.as_ref() != Some(&cur_meta) {
                            if let Ok(text) = std::fs::read_to_string(&path) {
                                if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
                                    last_meta = Some(cur_meta);
                                    let sig = content_signature(&text);
                                    let is_external = runtime
                                        .last_known_sig
                                        .lock()
                                        .ok()
                                        .map(|mut guard| {
                                            if *guard == Some(sig) {
                                                false
                                            } else {
                                                *guard = Some(sig);
                                                true
                                            }
                                        })
                                        .unwrap_or(false);

                                    if is_external {
                                        let _ = app_handle
                                            .emit("questnote://external-data-changed", text);
                                    }
                                }
                            }
                        }
                    }
                }

                // 2. Watch local AI Agent Party status file (questnote-agents.json)
                if let Ok(meta) = std::fs::metadata(&agents_path) {
                    let cur_meta = (meta.modified().ok(), meta.len());
                    if last_agents_meta.as_ref() != Some(&cur_meta) {
                        if let Ok(text) = std::fs::read_to_string(&agents_path) {
                            if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
                                last_agents_meta = Some(cur_meta);
                                let sig = content_signature(&text);
                                let is_external = runtime
                                    .last_agents_sig
                                    .lock()
                                    .ok()
                                    .map(|mut guard| {
                                        if *guard == Some(sig) {
                                            false
                                        } else {
                                            *guard = Some(sig);
                                            true
                                        }
                                    })
                                    .unwrap_or(false);

                                if is_external {
                                    let _ = app_handle.emit("questnote://agents-changed", text);
                                }
                            }
                        }
                    }
                }

                // 3. Detect Antigravity approval-wait prompts from active sessions' transcript.jsonl
                if let Some(updated_json) =
                    agents::poll_antigravity_approval_waits(&mut auto_waiting_steps)
                {
                    last_agents_meta = std::fs::metadata(&agents_path)
                        .ok()
                        .map(|m| (m.modified().ok(), m.len()));
                    let sig = content_signature(&updated_json);
                    if let Ok(mut guard) = runtime.last_agents_sig.lock() {
                        *guard = Some(sig);
                    }
                    let _ = app_handle.emit("questnote://agents-changed", updated_json);
                }
            }
        });
    }

    Ok(())
}

#[tauri::command]
fn get_agent_bridge_paths(app: AppHandle) -> AgentBridgePaths {
    let exe_path = std::env::current_exe()
        .map(|p| dunce_strip(&p))
        .unwrap_or_else(|_| "questnote.exe".into());

    let mut candidate_roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidate_roots.push(cwd.clone());
        if let Some(parent) = cwd.parent() {
            candidate_roots.push(parent.to_path_buf());
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(5) {
            candidate_roots.push(ancestor.to_path_buf());
        }
    }
    if let Ok(res_dir) = app.path().resource_dir() {
        candidate_roots.push(res_dir);
    }

    for root in &candidate_roots {
        let mcp = root.join("agent").join("questnote-mcp.mjs");
        let cli = root.join("agent").join("questnote-cli.mjs");
        if mcp.exists() {
            return AgentBridgePaths {
                exe_path,
                mcp_script_path: dunce_strip(&mcp),
                cli_script_path: dunce_strip(&cli),
            };
        }
    }

    AgentBridgePaths {
        exe_path,
        mcp_script_path: "agent/questnote-mcp.mjs".into(),
        cli_script_path: "agent/questnote-cli.mjs".into(),
    }
}

fn dunce_strip(p: &PathBuf) -> String {
    let raw = p
        .canonicalize()
        .unwrap_or_else(|_| p.clone())
        .to_string_lossy()
        .to_string();
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
}

#[tauri::command]
fn load_agent_sessions() -> Result<String, String> {
    agents::load_board_json()
}

#[tauri::command]
fn dismiss_agent_session(
    state: tauri::State<'_, AppRuntimeState>,
    session_id: String,
) -> Result<String, String> {
    let (_, serialized) = agents::dismiss_session(&session_id)?;
    if let Ok(mut guard) = state.last_agents_sig.lock() {
        *guard = Some(content_signature(&serialized));
    }
    Ok(serialized)
}

#[tauri::command]
fn clear_done_agent_sessions(state: tauri::State<'_, AppRuntimeState>) -> Result<String, String> {
    let (_, serialized) = agents::clear_done_sessions()?;
    if let Ok(mut guard) = state.last_agents_sig.lock() {
        *guard = Some(content_signature(&serialized));
    }
    Ok(serialized)
}

#[tauri::command]
fn set_agent_session_status(
    state: tauri::State<'_, AppRuntimeState>,
    session_id: String,
    status: String,
) -> Result<String, String> {
    let serialized = agents::set_session_status_only(&session_id, &status)?;
    if let Ok(mut guard) = state.last_agents_sig.lock() {
        *guard = Some(content_signature(&serialized));
    }
    Ok(serialized)
}

#[tauri::command]
fn read_backup_file(path: String) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Backup file path cannot be empty".into());
    }
    let content =
        std::fs::read_to_string(trimmed).map_err(|e| format!("读取备份文件失败: {e}"))?;
    serde_json::from_str::<serde_json::Value>(&content)
        .map_err(|e| format!("文件不是有效的 JSON 格式: {e}"))?;
    Ok(content)
}

#[tauri::command]
fn write_backup_file(path: String, content: String) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Export path cannot be empty".into());
    }
    let file_path = PathBuf::from(trimmed);
    if let Some(parent) = file_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败: {e}"))?;
        }
    }
    std::fs::write(&file_path, content).map_err(|e| format!("写入备份文件失败: {e}"))?;
    Ok(())
}

#[tauri::command]
fn update_unlock_button_rect(
    state: tauri::State<'_, AppRuntimeState>,
    rect: LogicalRect,
) -> Result<(), String> {
    let mut guard = state
        .unlock_rect
        .lock()
        .map_err(|_| "Lock poisoned".to_string())?;
    *guard = Some(rect);
    Ok(())
}

#[tauri::command]
fn set_click_through_lock(
    app: AppHandle,
    window: WebviewWindow,
    locked: bool,
    unlock_rect: Option<LogicalRect>,
) -> Result<(), String> {
    let state = app.state::<AppRuntimeState>();
    if let Some(rect) = unlock_rect {
        if let Ok(mut guard) = state.unlock_rect.lock() {
            *guard = Some(rect);
        }
    }

    state.locked.store(locked, Ordering::SeqCst);
    window
        .set_ignore_cursor_events(locked)
        .map_err(|e| format!("Failed to toggle cursor events: {e}"))?;
    let _ = app.emit("questnote://lock-changed", locked);

    if locked && !state.poller_running.swap(true, Ordering::SeqCst) {
        let app_handle = app.clone();
        std::thread::spawn(move || {
            let mut currently_ignoring = true;
            loop {
                std::thread::sleep(Duration::from_millis(60));
                let runtime = app_handle.state::<AppRuntimeState>();
                if !runtime.locked.load(Ordering::SeqCst) {
                    if let Some(win) = app_handle.get_webview_window("main") {
                        let _ = win.set_ignore_cursor_events(false);
                    }
                    runtime.poller_running.store(false, Ordering::SeqCst);
                    break;
                }

                let rect_opt = runtime.unlock_rect.lock().ok().and_then(|g| *g);
                if let (Some(rect), Some(win)) = (rect_opt, app_handle.get_webview_window("main")) {
                    if let (Ok(cursor), Ok(win_pos), Ok(scale)) = (
                        win.cursor_position(),
                        win.inner_position(),
                        win.scale_factor(),
                    ) {
                        let safe_scale = if scale > 0.0 { scale } else { 1.0 };
                        let lx = (cursor.x - win_pos.x as f64) / safe_scale;
                        let ly = (cursor.y - win_pos.y as f64) / safe_scale;
                        let pad = 6.0;
                        let inside_unlock = lx >= rect.x - pad
                            && lx <= rect.x + rect.width + pad
                            && ly >= rect.y - pad
                            && ly <= rect.y + rect.height + pad;

                        let should_ignore = !inside_unlock;
                        if should_ignore != currently_ignoring {
                            if win.set_ignore_cursor_events(should_ignore).is_ok() {
                                currently_ignoring = should_ignore;
                            }
                        }
                    }
                }
            }
        });
    }

    Ok(())
}

#[tauri::command]
fn summon_main_window(app: AppHandle) {
    reveal_main_window(&app, true);
}

#[tauri::command]
fn hide_to_tray(window: WebviewWindow) -> Result<(), String> {
    let _ = window
        .app_handle()
        .save_window_state(StateFlags::POSITION | StateFlags::SIZE);
    window.hide().map_err(|e| format!("Failed to hide window: {e}"))
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    let state = app.state::<AppRuntimeState>();
    state.is_quitting.store(true, Ordering::SeqCst);
    let _ = app.save_window_state(StateFlags::POSITION | StateFlags::SIZE);
    app.exit(0);
}

fn setup_system_tray(app: &AppHandle) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "显示 / 隐藏面板", true, None::<&str>)?;
    let quick_add_item = MenuItem::with_id(app, "quick_add", "快速新建任务", true, None::<&str>)?;
    let unlock_item = MenuItem::with_id(app, "unlock", "解除防误触锁定", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出应用", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&toggle_item, &quick_add_item, &unlock_item, &separator, &quit_item],
    )?;

    let mut builder = TrayIconBuilder::with_id("questnote-tray")
        .menu(&menu)
        .tooltip("QuestNote - 桌面任务追踪面板")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_main_window(app),
            "quick_add" => reveal_main_window(app, true),
            "unlock" => {
                let state = app.state::<AppRuntimeState>();
                state.locked.store(false, Ordering::SeqCst);
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_ignore_cursor_events(false);
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let _ = app.emit("questnote://lock-changed", false);
            }
            "quit" => {
                let state = app.state::<AppRuntimeState>();
                state.is_quitting.store(true, Ordering::SeqCst);
                let _ = app.save_window_state(StateFlags::POSITION | StateFlags::SIZE);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppRuntimeState::default())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_default_data_dir,
            allow_storage_dir,
            mark_internal_write,
            watch_data_file,
            get_agent_bridge_paths,
            load_agent_sessions,
            dismiss_agent_session,
            clear_done_agent_sessions,
            set_agent_session_status,
            read_backup_file,
            write_backup_file,
            update_unlock_button_rect,
            set_click_through_lock,
            summon_main_window,
            hide_to_tray,
            quit_app
        ])
        .setup(|app| {
            setup_system_tray(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<AppRuntimeState>();
                if !state.is_quitting.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window
                        .app_handle()
                        .save_window_state(StateFlags::POSITION | StateFlags::SIZE);
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running QuestNote Tauri application");
}
