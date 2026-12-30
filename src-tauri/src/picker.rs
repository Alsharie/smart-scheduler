//! "Pick on screen": hides the main window and shows a small guide that names whatever
//! is under the pointer, until the user presses Ctrl (choose) or Esc (cancel).
//! Nothing is clicked, so pointing at a button never triggers it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use scheduler_core::model::PickedTarget;
use scheduler_core::platform::ui::{self, PickKey};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "picker";
const GIVE_UP_AFTER: Duration = Duration::from_secs(120);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);

/// The guide window was closed.
pub fn cancel() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Puts everything back however picking ends.
struct Session<'a>(&'a AppHandle);

impl Drop for Session<'_> {
    fn drop(&mut self) {
        if let Some(w) = self.0.get_webview_window(LABEL) {
            let _ = w.destroy();
        }
        crate::show_main_window(self.0);
        ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// Blocks until the user chooses or cancels; run it on a blocking thread.
pub fn run(app: &AppHandle) -> Result<Option<PickedTarget>, String> {
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("Already picking something on the screen".into());
    }
    let _session = Session(app);
    CANCELLED.store(false, Ordering::SeqCst);

    let guide = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Pick on screen")
        .inner_size(460.0, 128.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .build()
        .map_err(|e| format!("Could not open the picker: {e}"))?;
    // Top center, where it rarely covers anything; it can be dragged away.
    if let (Ok(Some(m)), Ok(size)) = (guide.primary_monitor(), guide.outer_size()) {
        let x = m.position().x + (m.size().width as i32 - size.width as i32) / 2;
        let _ = guide.set_position(tauri::PhysicalPosition::new(x, m.position().y + 12));
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }

    let started = Instant::now();
    let mut last: Option<PickedTarget> = None;
    // A key still held from before doesn't count.
    let mut armed = false;
    while started.elapsed() < GIVE_UP_AFTER && !CANCELLED.load(Ordering::SeqCst) {
        match ui::pick_key() {
            None => armed = true,
            Some(PickKey::Cancel) if armed => return Ok(None),
            Some(PickKey::Choose) if armed => {
                if let Some(t) = ui::target_at_cursor(true).map_err(|e| format!("{e:#}"))? {
                    return Ok(Some(t));
                }
            }
            Some(_) => {}
        }
        // An app may refuse to be inspected for a moment; keep going.
        let now = ui::target_at_cursor(false).unwrap_or_default();
        if now != last {
            let _ = guide.emit("picker-target", &now);
            last = now;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    Ok(None)
}
