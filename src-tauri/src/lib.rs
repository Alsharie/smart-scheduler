//! Desktop shell: hosts the scheduling engine, the tray agent and the UI.
//!
//! Closing the window only hides it — the engine keeps running in the tray
//! until the user chooses Quit. The app registers itself to start at sign-in
//! (`--autostart`), so schedules survive reboots.

mod commands;
mod picker;
mod tray;
mod updates;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use scheduler_core::model::PromptRequest;
use scheduler_core::{Change, Engine, Host, StartOptions};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

pub const AUTOSTART_ARG: &str = "--autostart";

pub struct AppState {
    pub engine: Engine,
    hinted_tray: AtomicBool,
    shortcut_signature: std::sync::Mutex<String>,
}

struct TauriHost {
    app: AppHandle,
}

impl Host for TauriHost {
    fn notify(&self, title: &str, body: &str) {
        let mut b = self.app.notification().builder().title(title);
        if !body.is_empty() {
            b = b.body(body);
        }
        if let Err(e) = b.show() {
            log::warn!("notification failed: {e}");
        }
    }

    fn changed(&self, what: Change) {
        let _ = self.app.emit("engine-changed", what);
        if what == Change::Tasks {
            let _ = sync_shortcuts(&self.app, None);
        }
        if matches!(what, Change::Settings | Change::Engine) {
            tray::refresh(&self.app);
        }
    }

    /// Each question gets its own small always-on-top window (see src/windows/Prompt.tsx).
    fn show_prompt(&self, p: &PromptRequest) -> bool {
        let lines = (p.message.chars().count() / 52 + p.message.lines().count()) as f64;
        let height = if p.input { 290.0 } else { 230.0 } + (lines * 20.0).min(220.0);
        let built = WebviewWindowBuilder::new(&self.app, prompt_label(&p.id), WebviewUrl::App("index.html".into()))
            .title(format!("{} asks", p.task_name))
            .inner_size(460.0, height)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .always_on_top(true)
            .center()
            .focused(true)
            .build();
        match built {
            Ok(w) => {
                let _ = w.set_focus();
                true
            }
            Err(e) => {
                log::warn!("could not open the question window: {e}");
                false
            }
        }
    }

    fn close_prompt(&self, id: &str) {
        if let Some(w) = self.app.get_webview_window(&prompt_label(id)) {
            let _ = w.destroy();
        }
    }
}

const PROMPT_PREFIX: &str = "prompt-";

fn prompt_label(id: &str) -> String {
    format!("{PROMPT_PREFIX}{id}")
}

/// Show the quick launcher, creating its window on first use; hide it if it is
/// already in front.
pub fn toggle_launcher(app: &AppHandle) {
    let app = app.clone();
    // Window creation waits on the event loop, so never do it on the event loop itself.
    std::thread::spawn(move || {
        let w = match app.get_webview_window("launcher") {
            Some(w) => {
                if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
                    let _ = w.hide();
                    return;
                }
                w
            }
            None => {
                match WebviewWindowBuilder::new(&app, "launcher", WebviewUrl::App("index.html".into()))
                    .title("Smart Scheduler launcher")
                    .inner_size(640.0, 440.0)
                    .resizable(false)
                    .decorations(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .visible(false)
                    .build()
                {
                    Ok(w) => w,
                    Err(e) => {
                        log::warn!("could not open the launcher: {e}");
                        return;
                    }
                }
            }
        };
        // Centered horizontally, in the upper third of the current screen.
        if let (Ok(Some(m)), Ok(size)) = (w.current_monitor().or_else(|_| w.primary_monitor()), w.outer_size()) {
            let (mp, ms) = (m.position(), m.size());
            let x = mp.x + (ms.width as i32 - size.width as i32) / 2;
            let y = mp.y + (ms.height as i32 / 5);
            let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
        }
        let _ = w.show();
        let _ = w.set_focus();
        let _ = w.emit("launcher-shown", ());
    });
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Register the emergency-stop and launcher shortcuts plus every task's hotkey
/// trigger, using the saved settings.
pub fn sync_shortcuts(app: &AppHandle, _unused: Option<&str>) -> Result<(), String> {
    sync_shortcuts_with(app, None, None)
}

/// Like [`sync_shortcuts`], but `emergency` / `launcher` override the saved
/// settings (used to try new shortcuts before saving them). Re-registers only
/// when the set of shortcuts changed. Returns an error when the emergency or
/// launcher shortcut can't be registered.
pub fn sync_shortcuts_with(app: &AppHandle, emergency: Option<&str>, launcher: Option<&str>) -> Result<(), String> {
    let Some(state) = app.try_state::<AppState>() else { return Ok(()) };
    let settings = state.engine.settings();
    let emergency = emergency.map(str::to_string).unwrap_or(settings.emergency_hotkey).trim().to_string();
    let launcher = launcher.map(str::to_string).unwrap_or(settings.launcher_hotkey).trim().to_string();
    if !emergency.is_empty() && emergency.eq_ignore_ascii_case(&launcher) {
        return Err("The launcher and Emergency stop need different shortcuts".into());
    }
    let bindings = state.engine.hotkey_bindings();
    let signature = format!("{emergency}|{launcher}|{bindings:?}");
    {
        let mut last = state.shortcut_signature.lock().unwrap_or_else(|e| e.into_inner());
        if *last == signature {
            return Ok(());
        }
        *last = signature;
    }

    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut result = Ok(());
    if !emergency.is_empty() {
        if let Err(e) = gs.on_shortcut(emergency.as_str(), |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                if let Some(state) = app.try_state::<AppState>() {
                    let _ = state.engine.emergency_stop();
                }
            }
        }) {
            result = Err(format!("Could not register hotkey \"{emergency}\": {e}"));
            // Force a retry on the next sync.
            state.shortcut_signature.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
    }
    if !launcher.is_empty() {
        if let Err(e) = gs.on_shortcut(launcher.as_str(), |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                toggle_launcher(app);
            }
        }) {
            if result.is_ok() {
                result = Err(format!(
                    "Could not register the launcher shortcut \"{launcher}\": {e}. Another app may be using it."
                ));
            }
            state.shortcut_signature.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
    }

    // Several tasks may share one shortcut: register it once, fire them all.
    let mut groups: std::collections::BTreeMap<String, (String, Vec<(String, usize)>)> = Default::default();
    for (acc, task_id, idx) in bindings {
        groups.entry(acc.to_lowercase()).or_insert_with(|| (acc.clone(), Vec::new())).1.push((task_id, idx));
    }
    for (key, (acc, targets)) in groups {
        if key == emergency.to_lowercase() || key == launcher.to_lowercase() {
            let which = if key == emergency.to_lowercase() { "Emergency stop" } else { "the quick launcher" };
            for (t, i) in &targets {
                state.engine.set_hotkey_status(t, *i, false, format!("Same shortcut as {which}; choose another"));
            }
            continue;
        }
        let fire = targets.clone();
        let registered = gs.on_shortcut(acc.as_str(), move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                if let Some(state) = app.try_state::<AppState>() {
                    for (t, i) in &fire {
                        state.engine.fire_hotkey(t, *i);
                    }
                }
            }
        });
        let (ok, detail) = match registered {
            Ok(()) => (true, format!("Listening for {acc}")),
            Err(e) => (false, format!("Couldn't register {acc}: {e}. Another app may be using it.")),
        };
        for (t, i) in &targets {
            state.engine.set_hotkey_status(t, *i, ok, detail.clone());
        }
    }
    result
}

/// Keep the OS "launch at sign-in" entry in sync with settings.
pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    // Development builds must not register target\debug\… to start with Windows.
    if cfg!(debug_assertions) {
        log::info!("skipping launch-at-sign-in registration in a debug build");
        return Ok(());
    }
    let al = app.autolaunch();
    let current = al.is_enabled().unwrap_or(false);
    let res = match (enabled, current) {
        (true, false) => al.enable(),
        (false, true) => al.disable(),
        _ => Ok(()),
    };
    res.map_err(|e| format!("Could not update launch at sign-in: {e}"))
}

/// Log file in the app's log folder (Windows: %LOCALAPPDATA%\com.smartlife.scheduler\logs),
/// so problems users report can be traced. Rotates at 2 MB and keeps the 5 newest files.
fn log_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};
    let mut targets = vec![Target::new(TargetKind::LogDir { file_name: Some(LOG_FILE_NAME.into()) })];
    if cfg!(debug_assertions) {
        targets.push(Target::new(TargetKind::Stdout));
    }
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets(targets)
        .level(log::LevelFilter::Info)
        // Window-system and HTTP internals are noisy at info level.
        .level_for("tao", log::LevelFilter::Warn)
        .level_for("wry", log::LevelFilter::Warn)
        .level_for("hyper", log::LevelFilter::Warn)
        .level_for("reqwest", log::LevelFilter::Warn)
        .max_file_size(2_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(5))
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .build()
}

pub const LOG_FILE_NAME: &str = "smart-scheduler";

/// Record panics (on any thread) in the log file before the default handler runs.
fn install_panic_logging() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!("panic on thread '{name}': {info}\n{backtrace}");
        default_hook(info);
    }));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_logging();
    let launched_at_login = std::env::args().any(|a| a == AUTOSTART_ARG);

    let app = tauri::Builder::default()
        // Must be first: a second launch just focuses the running instance, so two
        // engines can never execute the same schedule.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)))
        .plugin(log_plugin())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            log::info!(
                "Smart Scheduler {} starting ({}; data: {})",
                app.package_info().version,
                if launched_at_login { "at sign-in" } else { "manual launch" },
                data_dir.display()
            );
            let host = Arc::new(TauriHost { app: handle.clone() });
            let engine = Engine::start(StartOptions { data_dir, launched_at_login }, host)
                .map_err(|e| format!("Failed to start the scheduler: {e:#}"))?;
            let settings = engine.settings();
            app.manage(AppState {
                engine,
                hinted_tray: AtomicBool::new(false),
                shortcut_signature: Default::default(),
            });
            app.manage(updates::UpdateState::default());
            updates::spawn_background_checks(handle.clone());

            tray::create(&handle)?;
            if let Err(e) = sync_shortcuts(&handle, None) {
                log::warn!("{e}");
            }
            if let Err(e) = apply_autostart(&handle, settings.launch_at_login) {
                log::warn!("{e}");
            }
            if !(launched_at_login && settings.start_minimized) {
                show_main_window(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label();
            if label == "launcher" {
                match event {
                    WindowEvent::Focused(false) => {
                        let _ = window.hide();
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    _ => {}
                }
                return;
            }
            if label == picker::LABEL || label == picker::RECORDER {
                if let WindowEvent::CloseRequested { .. } = event {
                    picker::cancel();
                }
                return;
            }
            if let Some(id) = label.strip_prefix(PROMPT_PREFIX) {
                // Closing a question window without answering dismisses the question.
                if let WindowEvent::CloseRequested { .. } = event {
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        state.engine.answer_prompt(id, None);
                    }
                }
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                if state.engine.settings().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                    if !state.hinted_tray.swap(true, Ordering::SeqCst) {
                        let s = state.engine.settings();
                        let _ = app
                            .notification()
                            .builder()
                            .title(s.pick("Smart Scheduler is still running", "ما زال Smart Scheduler يعمل"))
                            .body(s.pick(
                                "Automations keep running in the background. Use the tray icon to open or quit.",
                                "تستمر المهام في العمل في الخلفية. استخدم أيقونة شريط المهام للفتح أو الإنهاء.",
                            ))
                            .show();
                    }
                } else {
                    app.exit(0);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_tasks,
            commands::get_task,
            commands::save_task,
            commands::approve_task,
            commands::delete_task,
            commands::undelete_task,
            commands::list_deleted_tasks,
            commands::purge_task,
            commands::set_task_tag,
            commands::export_history,
            commands::set_task_enabled,
            commands::duplicate_task,
            commands::run_task_now,
            commands::run_quick_action,
            commands::cancel_run,
            commands::emergency_stop,
            commands::set_paused,
            commands::engine_status,
            commands::monitor_status,
            commands::list_runs,
            commands::get_run,
            commands::run_logs,
            commands::list_events,
            commands::get_stats,
            commands::get_settings,
            commands::save_settings,
            commands::preview_schedule,
            commands::describe_action,
            commands::validate_task,
            commands::list_processes,
            commands::export_tasks,
            commands::import_tasks,
            commands::backup,
            commands::restore,
            commands::clear_history,
            commands::list_secrets,
            commands::set_secret,
            commands::delete_secret,
            commands::app_info,
            commands::open_data_folder,
            commands::open_log_folder,
            commands::report_ui_error,
            commands::update_status,
            commands::check_for_update,
            commands::install_update,
            commands::get_prompt,
            commands::answer_prompt,
            commands::pending_prompts,
            commands::pick_target,
            commands::record_steps,
            commands::finish_recording,
            commands::hide_launcher,
            commands::open_main,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Smart Scheduler");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            if let Some(state) = app.try_state::<AppState>() {
                state.engine.shutdown();
            }
        }
    });
}
