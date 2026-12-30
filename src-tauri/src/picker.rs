//! "Pick on screen": hides the main window and shows a small guide that names whatever
//! is under the pointer, until the user presses Ctrl (choose) or Esc (cancel).
//! Nothing is clicked, so pointing at a button never triggers it. Recording works the
//! same way, with a guide that counts the steps so far.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use scheduler_core::model::{Action, PickedTarget};
use scheduler_core::platform::ui::{self, PickKey};
use scheduler_core::record::Recording;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const LABEL: &str = "picker";
pub const RECORDER: &str = "recorder";
const GIVE_UP_AFTER: Duration = Duration::from_secs(120);

static ACTIVE: AtomicBool = AtomicBool::new(false);
static CANCELLED: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);

/// The guide window was closed.
pub fn cancel() {
    CANCELLED.store(true, Ordering::SeqCst);
}

/// Puts everything back however picking ends.
struct Session<'a>(&'a AppHandle);

impl Drop for Session<'_> {
    fn drop(&mut self) {
        for label in [LABEL, RECORDER] {
            if let Some(w) = self.0.get_webview_window(label) {
                let _ = w.destroy();
            }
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

    let guide = open_guide(app, LABEL, "Pick on screen", 460.0)?;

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

/// A small window at the top of the screen, in place of the main one.
fn open_guide(app: &AppHandle, label: &str, title: &str, width: f64) -> Result<WebviewWindow, String> {
    let guide = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, 128.0)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .build()
        .map_err(|e| format!("Could not open the guide: {e}"))?;
    // Top center, where it rarely covers anything; it can be dragged away.
    if let (Ok(Some(m)), Ok(size)) = (guide.primary_monitor(), guide.outer_size()) {
        let x = m.position().x + (m.size().width as i32 - size.width as i32) / 2;
        let _ = guide.set_position(tauri::PhysicalPosition::new(x, m.position().y + 12));
    }
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.hide();
    }
    Ok(guide)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    count: usize,
    last: Option<&'a Action>,
}

/// End the recording from its guide window; `keep` turns it into steps.
pub fn finish_recording(keep: bool) {
    if !keep {
        cancel();
    }
    FINISHED.store(true, Ordering::SeqCst);
}

/// Record clicks and keys until the user is done. Blocks; run it on a blocking thread.
pub fn record(app: &AppHandle) -> Result<Option<Recording>, String> {
    if ACTIVE.swap(true, Ordering::SeqCst) {
        return Err("Already picking something on the screen".into());
    }
    let _session = Session(app);
    CANCELLED.store(false, Ordering::SeqCst);
    FINISHED.store(false, Ordering::SeqCst);
    let guide = open_guide(app, RECORDER, "Recording", 520.0)?;
    let done = || FINISHED.load(Ordering::SeqCst) || CANCELLED.load(Ordering::SeqCst);
    let recording = ui::record(&done, &mut |count, last| {
        let _ = guide.emit("recorder-progress", Progress { count, last });
    })
    .map_err(|e| format!("{e:#}"))?;
    Ok((!CANCELLED.load(Ordering::SeqCst)).then_some(recording))
}
