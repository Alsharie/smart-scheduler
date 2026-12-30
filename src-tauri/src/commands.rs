//! IPC commands exposed to the UI. Thin wrappers over the engine.

use scheduler_core::model::*;
use scheduler_core::BackupFile;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::AppState;

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn list_tasks(state: State<AppState>) -> Res<Vec<Task>> {
    state.engine.list_tasks().map_err(err)
}

#[tauri::command]
pub fn get_task(state: State<AppState>, id: String) -> Res<Option<Task>> {
    state.engine.get_task(&id).map_err(err)
}

#[tauri::command]
pub fn save_task(state: State<AppState>, task: Task, approve: bool) -> Res<Task> {
    state.engine.save_task(task, approve).map_err(err)
}

#[tauri::command]
pub fn approve_task(state: State<AppState>, id: String) -> Res<Task> {
    state.engine.approve_task(&id).map_err(err)
}

#[tauri::command]
pub fn delete_task(state: State<AppState>, id: String) -> Res<()> {
    state.engine.delete_task(&id).map_err(err)
}

#[tauri::command]
pub fn set_task_enabled(state: State<AppState>, id: String, enabled: bool) -> Res<()> {
    state.engine.set_enabled(&id, enabled).map_err(err)
}

#[tauri::command]
pub fn duplicate_task(state: State<AppState>, id: String) -> Res<Task> {
    state.engine.duplicate_task(&id).map_err(err)
}

#[tauri::command]
pub fn run_task_now(state: State<AppState>, id: String) -> Res<Option<i64>> {
    state.engine.run_now(&id).map_err(err)
}

#[tauri::command]
pub fn run_quick_action(state: State<AppState>, action: Action) -> Res<Option<i64>> {
    state.engine.run_quick(action).map_err(err)
}

#[tauri::command]
pub fn cancel_run(state: State<AppState>, run_id: i64) -> bool {
    state.engine.cancel_run(run_id)
}

#[tauri::command]
pub fn emergency_stop(state: State<AppState>) -> Res<usize> {
    state.engine.emergency_stop().map_err(err)
}

#[tauri::command]
pub fn set_paused(state: State<AppState>, paused: bool) -> Res<()> {
    state.engine.set_paused(paused).map_err(err)
}

#[tauri::command]
pub fn engine_status(state: State<AppState>) -> EngineStatus {
    state.engine.status()
}

#[tauri::command]
pub fn monitor_status(state: State<AppState>) -> Res<Vec<MonitorStatus>> {
    state.engine.monitor_status().map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPage {
    runs: Vec<Run>,
    total: i64,
}

#[tauri::command]
pub fn list_runs(state: State<AppState>, filter: RunFilter) -> Res<RunPage> {
    let (runs, total) = state.engine.list_runs(&filter).map_err(err)?;
    Ok(RunPage { runs, total })
}

#[tauri::command]
pub fn get_run(state: State<AppState>, run_id: i64) -> Res<Option<Run>> {
    state.engine.get_run(run_id).map_err(err)
}

#[tauri::command]
pub fn run_logs(state: State<AppState>, run_id: i64) -> Res<Vec<RunLog>> {
    state.engine.run_logs(run_id).map_err(err)
}

#[tauri::command]
pub fn list_events(state: State<AppState>, limit: Option<u32>) -> Res<Vec<ActivityEvent>> {
    state.engine.list_events(limit.unwrap_or(50)).map_err(err)
}

#[tauri::command]
pub fn get_stats(state: State<AppState>) -> Res<Stats> {
    state.engine.stats().map_err(err)
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Settings {
    state.engine.settings()
}

#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Res<Settings> {
    let previous = state.engine.settings();
    // Validate side effects first so a bad hotkey doesn't leave settings half-applied.
    if previous.emergency_hotkey != settings.emergency_hotkey || previous.launcher_hotkey != settings.launcher_hotkey {
        if let Err(e) =
            crate::sync_shortcuts_with(&app, Some(&settings.emergency_hotkey), Some(&settings.launcher_hotkey))
        {
            let _ = crate::sync_shortcuts_with(&app, Some(&previous.emergency_hotkey), Some(&previous.launcher_hotkey));
            return Err(e);
        }
    }
    if previous.launch_at_login != settings.launch_at_login {
        crate::apply_autostart(&app, settings.launch_at_login)?;
    }
    state.engine.save_settings(settings).map_err(err)
}

#[tauri::command]
pub fn preview_schedule(
    state: State<AppState>,
    triggers: Vec<Trigger>,
    options: Option<TaskOptions>,
    count: Option<usize>,
) -> Vec<chrono::DateTime<chrono::Utc>> {
    state.engine.preview(&triggers, &options.unwrap_or_default(), count.unwrap_or(5))
}

#[tauri::command]
pub fn describe_action(action: Action) -> String {
    action.describe()
}

/// Validate without saving (used by the editor to show inline errors).
#[tauri::command]
pub fn validate_task(task: Task) -> Option<String> {
    scheduler_core::safety::validate_task(&task).err()
}

#[tauri::command]
pub async fn list_processes() -> Vec<String> {
    tauri::async_runtime::spawn_blocking(scheduler_core::platform::processes::list).await.unwrap_or_default()
}

fn write_json(path: &str, value: &impl Serialize) -> Res<()> {
    let json = serde_json::to_string_pretty(value).map_err(err)?;
    std::fs::write(path, json).map_err(|e| format!("Could not write {path}: {e}"))
}

fn read_backup(path: &str) -> Res<BackupFile> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read {path}: {e}"))?;
    BackupFile::parse(&raw).map_err(err)
}

#[tauri::command]
pub fn export_tasks(state: State<AppState>, path: String, ids: Option<Vec<String>>) -> Res<usize> {
    let file = state.engine.export(ids.as_deref(), false).map_err(err)?;
    write_json(&path, &file)?;
    Ok(file.tasks.len())
}

#[tauri::command]
pub fn import_tasks(state: State<AppState>, path: String) -> Res<ImportReport> {
    state.engine.import(read_backup(&path)?).map_err(err)
}

#[tauri::command]
pub fn backup(state: State<AppState>, path: String) -> Res<usize> {
    let file = state.engine.export(None, true).map_err(err)?;
    write_json(&path, &file)?;
    Ok(file.tasks.len())
}

#[tauri::command]
pub fn restore(app: AppHandle, state: State<AppState>, path: String) -> Res<ImportReport> {
    let file = read_backup(&path)?;
    let report = state.engine.restore(file).map_err(err)?;
    let s = state.engine.settings();
    let _ = crate::sync_shortcuts_with(&app, Some(&s.emergency_hotkey), Some(&s.launcher_hotkey));
    let _ = crate::apply_autostart(&app, s.launch_at_login);
    Ok(report)
}

/// Save the runs matching the filter as a CSV table.
#[tauri::command]
pub async fn export_history(state: State<'_, AppState>, path: String, filter: RunFilter) -> Res<()> {
    let csv = state.engine.history_csv(&filter).map_err(err)?;
    std::fs::write(&path, csv).map_err(|e| format!("Could not write {path}: {e}"))
}

#[tauri::command]
pub fn undelete_task(state: State<AppState>, id: String) -> Res<Task> {
    state.engine.undelete_task(&id).map_err(err)
}

#[tauri::command]
pub fn list_deleted_tasks(state: State<AppState>) -> Res<Vec<DeletedTask>> {
    state.engine.list_deleted().map_err(err)
}

/// Remove a deleted task for good.
#[tauri::command]
pub fn purge_task(state: State<AppState>, id: String) -> Res<()> {
    state.engine.purge_task(&id).map_err(err)
}

#[tauri::command]
pub fn set_task_tag(state: State<AppState>, id: String, tag: String, on: bool) -> Res<()> {
    state.engine.set_tag(&id, &tag, on).map_err(err)
}

#[tauri::command]
pub fn clear_history(state: State<AppState>) -> Res<()> {
    state.engine.clear_history().map_err(err)
}

#[tauri::command]
pub fn list_secrets(state: State<AppState>) -> Vec<String> {
    scheduler_core::secrets::list(engine_db(&state))
}

#[tauri::command]
pub fn set_secret(state: State<AppState>, name: String, value: String) -> Res<()> {
    scheduler_core::secrets::set(engine_db(&state), &name, &value).map_err(err)
}

#[tauri::command]
pub fn delete_secret(state: State<AppState>, name: String) -> Res<()> {
    scheduler_core::secrets::delete(engine_db(&state), &name).map_err(err)
}

fn engine_db<'a>(state: &'a State<AppState>) -> &'a scheduler_core::db::Db {
    state.engine.db()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    data_dir: String,
    platform: String,
    autostart_enabled: bool,
    idle_supported: bool,
}

#[tauri::command]
pub fn app_info(app: AppHandle, state: State<AppState>) -> AppInfo {
    use tauri_plugin_autostart::ManagerExt;
    AppInfo {
        version: app.package_info().version.to_string(),
        data_dir: state.engine.data_dir().display().to_string(),
        platform: std::env::consts::OS.to_string(),
        autostart_enabled: app.autolaunch().is_enabled().unwrap_or(false),
        idle_supported: scheduler_core::platform::idle_seconds().is_some(),
    }
}

#[tauri::command]
pub fn open_data_folder(app: AppHandle, state: State<AppState>) -> Res<()> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_path(state.engine.data_dir().display().to_string(), None::<&str>).map_err(err)
}

#[tauri::command]
pub fn open_log_folder(app: AppHandle) -> Res<()> {
    use tauri::Manager;
    use tauri_plugin_opener::OpenerExt;
    let dir = app.path().app_log_dir().map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    app.opener().open_path(dir.display().to_string(), None::<&str>).map_err(err)
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> crate::updates::UpdateInfo {
    crate::updates::status(&app)
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle) -> Res<crate::updates::UpdateInfo> {
    crate::updates::check(&app).await
}

/// Downloads and installs the update; on Windows the app closes and the new version starts.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Res<()> {
    crate::updates::install(&app).await
}

/// The UI reports crashes and unhandled errors here so they land in the log file.
#[tauri::command]
pub fn report_ui_error(window: tauri::WebviewWindow, message: String, detail: Option<String>) {
    const MAX: usize = 8_000;
    let mut text = message;
    if let Some(d) = detail.filter(|d| !d.is_empty()) {
        text.push('\n');
        text.push_str(&d);
    }
    if text.len() > MAX {
        let cut = (0..=MAX).rev().find(|&i| text.is_char_boundary(i)).unwrap_or(0);
        text.truncate(cut);
        text.push_str(" …(truncated)");
    }
    log::error!(target: "ui", "[window {}] {text}", window.label());
}

#[tauri::command]
pub fn get_prompt(state: State<AppState>, id: String) -> Option<PromptRequest> {
    state.engine.get_prompt(&id)
}

/// `answer: None` dismisses the question. The window closes either way (also
/// when the question already timed out).
#[tauri::command]
pub fn answer_prompt(app: AppHandle, state: State<AppState>, id: String, answer: Option<String>) -> bool {
    use tauri::Manager;
    let ok = state.engine.answer_prompt(&id, answer);
    if let Some(w) = app.get_webview_window(&format!("prompt-{id}")) {
        let _ = w.destroy();
    }
    ok
}

#[tauri::command]
pub fn pending_prompts(state: State<AppState>) -> Vec<PromptRequest> {
    state.engine.pending_prompts()
}

/// Let the user point at something on the screen and describe it for a workflow step.
/// Resolves to `null` when cancelled.
#[tauri::command]
pub async fn pick_target(app: AppHandle) -> Res<Option<PickedTarget>> {
    tauri::async_runtime::spawn_blocking(move || crate::picker::run(&app)).await.map_err(err)?
}

/// Turn the user's own clicks and typing into steps. `None` when they cancel.
#[tauri::command]
pub async fn record_steps(app: AppHandle) -> Res<Option<scheduler_core::record::Recording>> {
    tauri::async_runtime::spawn_blocking(move || crate::picker::record(&app)).await.map_err(err)?
}

#[tauri::command]
pub fn finish_recording(keep: bool) {
    crate::picker::finish_recording(keep);
}

#[tauri::command]
pub fn hide_launcher(app: AppHandle) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("launcher") {
        let _ = w.hide();
    }
}

/// Bring the main window forward, optionally at a route such as `/tasks/abc/edit`.
#[tauri::command]
pub fn open_main(app: AppHandle, route: Option<String>) {
    use tauri::Emitter;
    crate::show_main_window(&app);
    if let Some(r) = route {
        let _ = app.emit_to("main", "navigate", r);
    }
}
