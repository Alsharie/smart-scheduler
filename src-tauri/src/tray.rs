//! System tray: open, pause/resume, emergency stop, quit.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::AppState;

pub struct TrayItems {
    pause: CheckMenuItem<Wry>,
    status: MenuItem<Wry>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Smart Scheduler", true, None::<&str>)?;
    let status = MenuItem::with_id(app, "status", "Running", false, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause all automations", true, false, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Emergency stop", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &status,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &stop,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Smart Scheduler")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => crate::show_main_window(app),
            "pause" => {
                let state = app.state::<AppState>();
                let paused = state.engine.settings().paused;
                let _ = state.engine.set_paused(!paused);
            }
            "stop" => {
                let _ = app.state::<AppState>().engine.emergency_stop();
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                crate::show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayItems { pause, status });
    refresh(app);
    Ok(())
}

/// Sync tray labels with engine state.
pub fn refresh(app: &AppHandle) {
    let (Some(items), Some(state)) = (app.try_state::<TrayItems>(), app.try_state::<AppState>()) else { return };
    let status = state.engine.status();
    let _ = items.pause.set_checked(status.paused);
    let label = match (status.paused, status.running.len()) {
        (true, _) => "Paused — automations will not run".to_string(),
        (false, 0) => "Running — idle".to_string(),
        (false, n) => format!("Running — {n} automation(s) in progress"),
    };
    let _ = items.status.set_text(label);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if status.paused { "Smart Scheduler (paused)" } else { "Smart Scheduler" }));
    }
}
