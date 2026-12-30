//! In-app updates from GitHub Releases (tauri-plugin-updater).
//!
//! The endpoint and public key live in tauri.conf.json (`plugins.updater`). Every
//! download is checked against that key, so only builds signed with the matching
//! private key can be installed. `scripts/release.mjs` produces the files to publish.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;

/// First automatic check, after startup work has settled.
const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
const CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub struct UpdateState {
    pending: Mutex<Option<Update>>,
    info: Mutex<UpdateInfo>,
    installing: AtomicBool,
    /// Versions already announced with a notification during this session.
    notified: Mutex<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub available: Option<AvailableUpdate>,
    pub last_checked: Option<chrono::DateTime<chrono::Utc>>,
    pub error: Option<String>,
    pub checking: bool,
    pub installing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableUpdate {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

fn state(app: &AppHandle) -> tauri::State<'_, UpdateState> {
    app.state::<UpdateState>()
}

fn set_info(app: &AppHandle, f: impl FnOnce(&mut UpdateInfo)) -> UpdateInfo {
    let st = state(app);
    let mut info = st.info.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut info);
    info.current_version = app.package_info().version.to_string();
    info.installing = st.installing.load(Ordering::SeqCst);
    let out = info.clone();
    drop(info);
    let _ = app.emit("update-status", &out);
    out
}

pub fn status(app: &AppHandle) -> UpdateInfo {
    set_info(app, |_| {})
}

/// Ask the release feed whether a newer version exists.
pub async fn check(app: &AppHandle) -> Result<UpdateInfo, String> {
    set_info(app, |i| i.checking = true);
    let result = async {
        let updater = app
            .updater_builder()
            // Runs right before the installer starts and the app exits (Windows): stop
            // automations cleanly so their runs are recorded as cancelled, not interrupted.
            .on_before_exit({
                let app = app.clone();
                move || {
                    log::info!("closing for update");
                    if let Some(s) = app.try_state::<AppState>() {
                        s.engine.shutdown();
                    }
                }
            })
            .build()
            .map_err(|e| format!("Updates are not set up: {e}"))?;
        updater.check().await.map_err(|e| format!("Could not check for updates: {e}"))
    }
    .await;

    let now = Some(chrono::Utc::now());
    match result {
        Ok(found) => {
            let available = found.as_ref().map(|u| AvailableUpdate {
                version: u.version.clone(),
                notes: u.body.clone().filter(|b| !b.trim().is_empty()),
                date: u.date.map(|d| d.date().to_string()),
            });
            match &available {
                Some(a) => log::info!("update available: {} -> {}", app.package_info().version, a.version),
                None => log::info!("no update available"),
            }
            *state(app).pending.lock().unwrap_or_else(|e| e.into_inner()) = found;
            Ok(set_info(app, |i| {
                i.checking = false;
                i.available = available;
                i.last_checked = now;
                i.error = None;
            }))
        }
        Err(e) => {
            log::warn!("{e}");
            set_info(app, |i| {
                i.checking = false;
                i.last_checked = now;
                i.error = Some(e.clone());
            });
            Err(e)
        }
    }
}

/// Download, verify and install the update found by the last check. On Windows the
/// installer replaces the app and starts it again; this process exits.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let st = state(app);
    if st.installing.swap(true, Ordering::SeqCst) {
        return Err("An update is already being installed".into());
    }
    let update = st.pending.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let Some(update) = update else {
        st.installing.store(false, Ordering::SeqCst);
        return Err("No update to install. Check for updates first.".into());
    };
    set_info(app, |i| i.error = None);
    log::info!("downloading update {}", update.version);

    let mut downloaded: u64 = 0;
    let progress_app = app.clone();
    let result = update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress_app.emit("update-progress", Progress { downloaded, total });
            },
            || log::info!("update downloaded and verified; starting installer"),
        )
        .await;

    match result {
        Ok(()) => {
            // Reached on macOS/Linux; on Windows the process has already exited.
            app.restart();
        }
        Err(e) => {
            st.installing.store(false, Ordering::SeqCst);
            let msg = format!("The update could not be installed: {e}");
            log::error!("{msg}");
            set_info(app, |i| i.error = Some(msg.clone()));
            Err(msg)
        }
    }
}

/// Check shortly after startup and then daily, when the setting allows it.
/// A newly found version is announced once with a notification.
pub fn spawn_background_checks(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_DELAY).await;
        loop {
            let enabled = app.try_state::<AppState>().is_some_and(|s| s.engine.settings().auto_check_updates);
            if enabled {
                if let Ok(UpdateInfo { available: Some(a), .. }) = check(&app).await {
                    announce(&app, &a.version);
                }
            }
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}

fn announce(app: &AppHandle, version: &str) {
    let st = state(app);
    let mut notified = st.notified.lock().unwrap_or_else(|e| e.into_inner());
    if notified.iter().any(|v| v == version) {
        return;
    }
    notified.push(version.to_string());
    let s = app.state::<crate::AppState>().engine.settings();
    let _ = app
        .notification()
        .builder()
        .title(s.pick(format!("Smart Scheduler {version} is available"), format!("يتوفر Smart Scheduler {version}")))
        .body(s.pick("Open Settings → Updates to install it.", "افتح الإعدادات ← التحديثات لتثبيته."))
        .show();
}
