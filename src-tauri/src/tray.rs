//! System tray: open, pause/resume, emergency stop, quit.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::AppState;

pub struct TrayItems {
    pause: CheckMenuItem<Wry>,
    status: MenuItem<Wry>,
    open: MenuItem<Wry>,
    stop: MenuItem<Wry>,
    quit: MenuItem<Wry>,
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
    app.manage(TrayItems { pause, status, open, stop, quit });
    refresh(app);
    Ok(())
}

/// Sync tray labels with engine state.
pub fn refresh(app: &AppHandle) {
    let (Some(items), Some(state)) = (app.try_state::<TrayItems>(), app.try_state::<AppState>()) else { return };
    let status = state.engine.status();
    let _ = items.pause.set_checked(status.paused);
    let s = state.engine.settings();
    let _ = items.open.set_text(s.pick("Open Smart Scheduler", "فتح Smart Scheduler"));
    let _ = items.pause.set_text(s.pick("Pause all automations", "إيقاف كل المهام مؤقتًا"));
    let _ = items.stop.set_text(s.pick("Emergency stop", "إيقاف طارئ"));
    let _ = items.quit.set_text(s.pick("Quit", "إنهاء"));
    let label = match (status.paused, status.running.len()) {
        (true, _) => s.pick("Paused — automations will not run", "متوقف مؤقتًا: لن تعمل أي مهمة").to_string(),
        (false, 0) => s.pick("Running — idle", "يعمل: لا توجد مهام جارية").to_string(),
        (false, n) => s.pick(format!("Running — {n} automation(s) in progress"), format!("يعمل: المهام الجارية {n}")),
    };
    let _ = items.status.set_text(label);
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(if status.paused {
            s.pick("Smart Scheduler (paused)", "Smart Scheduler (متوقف مؤقتًا)")
        } else {
            "Smart Scheduler"
        }));
    }
}
