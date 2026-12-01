//! Desktop shell: hosts the scheduling engine, the tray agent and the UI.
//!
//! Closing the window only hides it — the engine keeps running in the tray
//! until the user chooses Quit. The app registers itself to start at sign-in
//! (`--autostart`), so schedules survive reboots.

mod commands;
mod tray;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use scheduler_core::{Change, Engine, Host, StartOptions};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

pub const AUTOSTART_ARG: &str = "--autostart";

pub struct AppState {
    pub engine: Engine,
    hinted_tray: AtomicBool,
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
        if matches!(what, Change::Settings | Change::Engine) {
            tray::refresh(&self.app);
        }
    }
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Register (or clear) the global emergency-stop hotkey.
pub fn apply_hotkey(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if accelerator.trim().is_empty() {
        return Ok(());
    }
    gs.on_shortcut(accelerator.trim(), |app, _shortcut, event| {
        if event.state() == ShortcutState::Pressed {
            if let Some(state) = app.try_state::<AppState>() {
                let _ = state.engine.emergency_stop();
            }
        }
    })
    .map_err(|e| format!("Could not register hotkey \"{accelerator}\": {e}"))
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launched_at_login = std::env::args().any(|a| a == AUTOSTART_ARG);

    let app = tauri::Builder::default()
        // Must be first: a second launch just focuses the running instance, so two
        // engines can never execute the same schedule.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main_window(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            let data_dir = app.path().app_data_dir()?;
            let host = Arc::new(TauriHost { app: handle.clone() });
            let engine = Engine::start(StartOptions { data_dir, launched_at_login }, host)
                .map_err(|e| format!("Failed to start the scheduler: {e:#}"))?;
            let settings = engine.settings();
            app.manage(AppState { engine, hinted_tray: AtomicBool::new(false) });

            tray::create(&handle)?;
            if let Err(e) = apply_hotkey(&handle, &settings.emergency_hotkey) {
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
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                if state.engine.settings().close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                    if !state.hinted_tray.swap(true, Ordering::SeqCst) {
                        let _ = app
                            .notification()
                            .builder()
                            .title("Smart Scheduler is still running")
                            .body("Automations keep running in the background. Use the tray icon to open or quit.")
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
