//! Event monitoring: processes, folders, system conditions, network, power,
//! drives and session (lock/unlock/sleep/wake) events.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use chrono::Utc;
use notify::{EventKind, RecursiveMode, Watcher};

use crate::engine::{Engine, MonitorInfo};
use crate::model::*;
use crate::vars::RunContext;

const POLL: Duration = Duration::from_secs(2);
/// A folder trigger fires once the folder has been quiet this long (lets copies finish).
const FILE_QUIET: Duration = Duration::from_millis(1500);
/// Loop protection: max firings of one trigger per minute.
const MAX_FIRES_PER_MINUTE: usize = 12;

pub fn describe(t: &Trigger) -> (String, String) {
    match t {
        Trigger::ProcessStarted { process } => ("process".into(), format!("When {process} starts")),
        Trigger::ProcessStopped { process } => ("process".into(), format!("When {process} exits")),
        Trigger::FileChanged { path, pattern, event, recursive } => {
            let what = match event {
                FileEventKind::Any => "changes",
                FileEventKind::Created => "is created",
                FileEventKind::Modified => "is modified",
                FileEventKind::Removed => "is deleted",
            };
            let pat = if pattern.is_empty() { "a file".to_string() } else { format!("a {pattern} file") };
            (
                "file".into(),
                format!("When {pat} {what} in {path}{}", if *recursive { " (incl. subfolders)" } else { "" }),
            )
        }
        Trigger::SystemCondition { metric, comparison, threshold, sustain_secs, disk, .. } => {
            let m = match metric {
                Metric::CpuPercent => "CPU usage".to_string(),
                Metric::MemoryPercent => "Memory usage".to_string(),
                Metric::DiskFreePercent => {
                    format!("Free space on {}", if disk.is_empty() { "system drive" } else { disk })
                }
                Metric::IdleSeconds => "Idle time".to_string(),
            };
            let unit = if *metric == Metric::IdleSeconds { "s" } else { "%" };
            let cmp = if *comparison == Comparison::Above { "above" } else { "below" };
            let sustain = if *sustain_secs > 0 { format!(" for {sustain_secs}s") } else { String::new() };
            ("system".into(), format!("When {m} is {cmp} {threshold}{unit}{sustain}"))
        }
        Trigger::Hotkey { accelerator } => ("hotkey".into(), format!("When you press {accelerator}")),
        Trigger::Network { event, ssid } => {
            let net = if ssid.is_empty() { "any Wi-Fi network".to_string() } else { format!("Wi-Fi \"{ssid}\"") };
            let text = match event {
                NetworkEvent::WifiConnected => format!("When this PC joins {net}"),
                NetworkEvent::WifiDisconnected => format!("When this PC leaves {net}"),
                NetworkEvent::Online => "When the internet connection comes back".to_string(),
                NetworkEvent::Offline => "When the internet connection is lost".to_string(),
            };
            ("network".into(), text)
        }
        Trigger::Power { event, threshold } => {
            let text = match event {
                PowerEvent::PluggedIn => "When the charger is plugged in".to_string(),
                PowerEvent::Unplugged => "When the charger is unplugged".to_string(),
                PowerEvent::BatteryBelow => format!("When the battery drops below {threshold}%"),
            };
            ("power".into(), text)
        }
        Trigger::Drive { event, label } => {
            let what = if label.trim().is_empty() {
                "a USB drive or memory card".to_string()
            } else {
                format!("the drive \"{label}\"")
            };
            let verb = if *event == DriveEvent::Connected { "is connected" } else { "is removed" };
            ("drive".into(), format!("When {what} {verb}"))
        }
        Trigger::Session { event } => {
            let text = match event {
                SessionEvent::Lock => "When the screen is locked",
                SessionEvent::Unlock => "When the screen is unlocked",
                SessionEvent::Sleep => "When the PC goes to sleep",
                SessionEvent::Wake => "When the PC wakes from sleep",
            };
            ("session".into(), text.to_string())
        }
        Trigger::Startup { delay_secs } => ("startup".into(), format!("At system startup{}", delay_text(*delay_secs))),
        Trigger::Logon { delay_secs } => ("logon".into(), format!("When you sign in{}", delay_text(*delay_secs))),
        _ => ("time".into(), "Scheduled".into()),
    }
}

fn delay_text(d: u32) -> String {
    if d == 0 {
        String::new()
    } else {
        format!(" (after {d}s)")
    }
}

pub fn spawn(engine: Engine) {
    let e = engine.clone();
    engine.runtime().spawn(async move { poll_loop(e).await });
    let e = engine.clone();
    engine.runtime().spawn(async move { file_loop(e).await });
    let e = engine.clone();
    engine.runtime().spawn(async move { event_loop(e).await });
}

fn set_info(engine: &Engine, key: (String, usize), f: impl FnOnce(&mut MonitorInfo)) {
    let mut m = engine.inner().monitors.lock().unwrap_or_else(|e| e.into_inner());
    f(m.entry(key).or_default());
}

struct RateLimiter {
    fires: HashMap<(String, usize), Vec<Instant>>,
}

impl RateLimiter {
    fn allow(&mut self, key: &(String, usize)) -> bool {
        let now = Instant::now();
        let v = self.fires.entry(key.clone()).or_default();
        v.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
        if v.len() >= MAX_FIRES_PER_MINUTE {
            return false;
        }
        v.push(now);
        true
    }
}

fn fire(engine: &Engine, limiter: &mut RateLimiter, task: &Task, idx: usize, source: &str, ctx: RunContext) {
    let key = (task.id.clone(), idx);
    if !limiter.allow(&key) {
        set_info(engine, key, |i| i.detail = Some("Paused for a minute: firing too often (loop protection)".into()));
        return;
    }
    set_info(engine, key, |i| i.last_fired_at = Some(Utc::now()));
    engine.fire_event(task, source, ctx);
}

// ------------------------------------------------------- process + system

#[derive(Clone, PartialEq)]
struct NetState {
    ssid: Option<String>,
    online: Option<bool>,
}

struct CondState {
    since: Option<Instant>,
    fired_this_episode: bool,
    last_fire: Option<Instant>,
}

async fn poll_loop(engine: Engine) {
    use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

    let mut procs = crate::platform::processes::new_system();
    let mut sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_usage())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    )
    .ok();
    let mut disks = Disks::new_with_refreshed_list().ok();
    let mut prev_names: Option<HashSet<String>> = None;
    let mut cond_state: HashMap<(String, usize), CondState> = HashMap::new();
    let mut limiter = RateLimiter { fires: HashMap::new() };
    let mut version = 0;
    let mut tasks: Vec<Task> = Vec::new();
    let mut tick: u64 = 0;
    let mut net_prev: Option<NetState> = None;
    let mut power_prev: Option<(bool, Option<u8>)> = None;

    loop {
        tokio::select! {
            _ = tokio::time::sleep(POLL) => {}
            _ = engine.inner().shutdown.cancelled() => return,
        }
        let v = engine.inner().tasks_version.load(Ordering::SeqCst);
        if v != version {
            version = v;
            tasks = engine.list_tasks().unwrap_or_default();
            tasks.retain(|t| {
                t.enabled
                    && t.triggers.iter().any(|tr| {
                        matches!(
                            tr,
                            Trigger::ProcessStarted { .. }
                                | Trigger::ProcessStopped { .. }
                                | Trigger::SystemCondition { .. }
                                | Trigger::Network { .. }
                                | Trigger::Power { .. }
                        )
                    })
            });
        }
        if tasks.is_empty() {
            prev_names = None;
            net_prev = None;
            power_prev = None;
            continue;
        }

        let wants_procs = tasks.iter().any(|t| {
            t.triggers.iter().any(|tr| matches!(tr, Trigger::ProcessStarted { .. } | Trigger::ProcessStopped { .. }))
        });
        let names = match (&mut procs, wants_procs) {
            (Some(p), true) => {
                crate::platform::processes::refresh(p);
                Some(crate::platform::processes::running_names(p))
            }
            _ => None,
        };
        let wants_sys = tasks.iter().any(|t| t.triggers.iter().any(|tr| matches!(tr, Trigger::SystemCondition { .. })));
        if wants_sys {
            if let Some(s) = sys.as_mut() {
                s.refresh_cpu_usage();
                s.refresh_memory();
            }
            if let Some(d) = disks.as_mut() {
                d.refresh(true);
            }
        }

        tick += 1;
        let wants_net = tasks.iter().any(|t| t.triggers.iter().any(|tr| matches!(tr, Trigger::Network { .. })));
        let net_now = if wants_net && (tick % 3 == 1 || net_prev.is_none()) {
            let (ssid, online) =
                tokio::task::spawn_blocking(|| (crate::platform::wifi_ssid(), crate::platform::internet_connected()))
                    .await
                    .unwrap_or((None, None));
            Some(NetState { ssid, online })
        } else {
            None
        };
        let wants_power = tasks.iter().any(|t| t.triggers.iter().any(|tr| matches!(tr, Trigger::Power { .. })));
        let power_now = if wants_power { crate::platform::power_status() } else { None };

        for task in &tasks {
            for (idx, trig) in task.triggers.iter().enumerate() {
                let key = (task.id.clone(), idx);
                match trig {
                    Trigger::Network { event, ssid } => {
                        let Some(now) = &net_now else { continue };
                        let detail = match (&now.ssid, now.online) {
                            (Some(s), Some(true)) => format!("On Wi-Fi \"{s}\", online"),
                            (Some(s), _) => format!("On Wi-Fi \"{s}\""),
                            (None, Some(true)) => "Online (not on Wi-Fi)".to_string(),
                            (None, Some(false)) => "Offline".to_string(),
                            (None, None) => "Network status unavailable".to_string(),
                        };
                        set_info(&engine, key.clone(), |i| {
                            i.active = true;
                            i.detail = Some(detail);
                        });
                        let Some(prev) = &net_prev else { continue };
                        let matches_ssid = |s: &Option<String>| {
                            s.as_ref().is_some_and(|s| ssid.is_empty() || s.eq_ignore_ascii_case(ssid.trim()))
                        };
                        let fired = match event {
                            NetworkEvent::WifiConnected => matches_ssid(&now.ssid) && prev.ssid != now.ssid,
                            NetworkEvent::WifiDisconnected => matches_ssid(&prev.ssid) && prev.ssid != now.ssid,
                            NetworkEvent::Online => prev.online == Some(false) && now.online == Some(true),
                            NetworkEvent::Offline => prev.online == Some(true) && now.online == Some(false),
                        };
                        if fired {
                            let ctx = RunContext { source: "network".into(), ..Default::default() };
                            fire(&engine, &mut limiter, task, idx, "network", ctx);
                        }
                    }
                    Trigger::Power { event, threshold } => {
                        let Some((on_ac, battery)) = power_now else {
                            set_info(&engine, key, |i| {
                                i.active = false;
                                i.detail = Some("Power status unavailable".into());
                            });
                            continue;
                        };
                        if *event == PowerEvent::BatteryBelow && battery.is_none() {
                            set_info(&engine, key, |i| {
                                i.active = false;
                                i.detail = Some("This PC has no battery".into());
                            });
                            continue;
                        }
                        let detail = match battery {
                            Some(b) => format!("{} · battery {b}%", if on_ac { "Plugged in" } else { "On battery" }),
                            None => {
                                if on_ac {
                                    "Plugged in".to_string()
                                } else {
                                    "On battery".to_string()
                                }
                            }
                        };
                        set_info(&engine, key.clone(), |i| {
                            i.active = true;
                            i.detail = Some(detail);
                        });
                        let Some((prev_ac, prev_batt)) = power_prev else { continue };
                        let fired = match event {
                            PowerEvent::PluggedIn => !prev_ac && on_ac,
                            PowerEvent::Unplugged => prev_ac && !on_ac,
                            PowerEvent::BatteryBelow => {
                                let t = *threshold;
                                !on_ac
                                    && battery.is_some_and(|b| b < t)
                                    && (prev_ac || prev_batt.is_none_or(|p| p >= t))
                            }
                        };
                        if fired {
                            let ctx = RunContext { source: "power".into(), ..Default::default() };
                            fire(&engine, &mut limiter, task, idx, "power", ctx);
                        }
                    }
                    Trigger::ProcessStarted { process } | Trigger::ProcessStopped { process } => {
                        let Some(names) = &names else { continue };
                        let target = crate::platform::processes::normalize(process);
                        let now_running = names.contains(&target);
                        set_info(&engine, key.clone(), |i| {
                            i.active = true;
                            i.detail = Some(if now_running {
                                format!("{target} is running")
                            } else {
                                format!("{target} is not running")
                            });
                        });
                        if let Some(prev) = &prev_names {
                            let was_running = prev.contains(&target);
                            let started = matches!(trig, Trigger::ProcessStarted { .. });
                            if (started && now_running && !was_running) || (!started && was_running && !now_running) {
                                let source = if started { "process started" } else { "process exited" };
                                let ctx = RunContext {
                                    source: source.into(),
                                    process: Some(target.clone()),
                                    ..Default::default()
                                };
                                fire(&engine, &mut limiter, task, idx, source, ctx);
                            }
                        }
                    }
                    Trigger::SystemCondition { metric, comparison, threshold, sustain_secs, cooldown_secs, disk } => {
                        let value = match metric {
                            Metric::CpuPercent => sys.as_ref().map(|s| s.global_cpu_usage() as f64),
                            Metric::MemoryPercent => sys.as_ref().and_then(|s| {
                                let total = s.total_memory();
                                if total == 0 {
                                    None
                                } else {
                                    Some(s.used_memory() as f64 * 100.0 / total as f64)
                                }
                            }),
                            Metric::DiskFreePercent => disks.as_ref().and_then(|d| disk_free_percent(d, disk)),
                            Metric::IdleSeconds => crate::platform::idle_seconds().map(|s| s as f64),
                        };
                        let Some(value) = value else {
                            set_info(&engine, key, |i| {
                                i.active = false;
                                i.detail = Some("Not available on this system".into());
                            });
                            continue;
                        };
                        let unit = if *metric == Metric::IdleSeconds { "s" } else { "%" };
                        set_info(&engine, key.clone(), |i| {
                            i.active = true;
                            i.detail = Some(format!("Now {value:.0}{unit}"));
                        });
                        let met = match comparison {
                            Comparison::Above => value > *threshold,
                            Comparison::Below => value < *threshold,
                        };
                        let st = cond_state.entry(key).or_insert(CondState {
                            since: None,
                            fired_this_episode: false,
                            last_fire: None,
                        });
                        if !met {
                            st.since = None;
                            st.fired_this_episode = false;
                            continue;
                        }
                        let since = *st.since.get_or_insert_with(Instant::now);
                        let sustained = since.elapsed() >= Duration::from_secs(*sustain_secs as u64);
                        let cooled =
                            st.last_fire.is_none_or(|t| t.elapsed() >= Duration::from_secs(*cooldown_secs as u64));
                        if sustained && cooled && !st.fired_this_episode {
                            st.fired_this_episode = true;
                            st.last_fire = Some(Instant::now());
                            let ctx = RunContext { source: "system condition".into(), ..Default::default() };
                            fire(&engine, &mut limiter, task, idx, "system condition", ctx);
                        }
                    }
                    _ => {}
                }
            }
        }
        if names.is_some() {
            prev_names = names;
        }
        if net_now.is_some() {
            net_prev = net_now;
        }
        if power_now.is_some() {
            power_prev = power_now;
        }
    }
}

fn disk_free_percent(disks: &sysinfo::Disks, mount: &str) -> Option<f64> {
    let want = if mount.trim().is_empty() {
        if cfg!(windows) {
            std::env::var("SystemDrive").map(|d| format!("{d}\\")).unwrap_or_else(|_| "C:\\".into())
        } else {
            "/".into()
        }
    } else {
        mount.trim().to_string()
    };
    let norm = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    disks
        .iter()
        .find(|d| norm(&d.mount_point().to_string_lossy()) == norm(&want))
        .filter(|d| d.total_space() > 0)
        .map(|d| d.available_space() as f64 * 100.0 / d.total_space() as f64)
}

// ---------------------------------------------------------------- folders

struct Pending {
    path: PathBuf,
    last: Instant,
}

async fn file_loop(engine: Engine) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<notify::Event>();
    let mut watcher: Option<notify::RecommendedWatcher> = None;
    let mut watched: Vec<(Task, usize, PathBuf, bool, glob::Pattern, FileEventKind)> = Vec::new();
    let mut version = 0;
    let mut pending: HashMap<(String, usize), Pending> = HashMap::new();
    let mut limiter = RateLimiter { fires: HashMap::new() };
    let data_dir = engine.data_dir().to_path_buf();

    loop {
        let v = engine.inner().tasks_version.load(Ordering::SeqCst);
        if v != version {
            version = v;
            watched.clear();
            pending.clear();
            drop(watcher.take()); // drop old watches before creating new ones
            let tasks = engine.list_tasks().unwrap_or_default();
            let mut w: Option<notify::RecommendedWatcher> = None;
            for task in tasks.into_iter().filter(|t| t.enabled) {
                for (idx, trig) in task.triggers.iter().enumerate() {
                    let Trigger::FileChanged { path, recursive, pattern, event } = trig else { continue };
                    let key = (task.id.clone(), idx);
                    let dir = PathBuf::from(crate::platform::expand_env(path.trim()));
                    if !dir.is_dir() {
                        set_info(&engine, key, |i| {
                            i.active = false;
                            i.detail = Some(format!("Folder not found: {}", dir.display()));
                        });
                        continue;
                    }
                    if w.is_none() {
                        let tx = tx.clone();
                        match notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                            if let Ok(ev) = res {
                                let _ = tx.send(ev);
                            }
                        }) {
                            Ok(new) => w = Some(new),
                            Err(e) => {
                                log::error!("cannot create file watcher: {e}");
                                continue;
                            }
                        }
                    }
                    let mode = if *recursive { RecursiveMode::Recursive } else { RecursiveMode::NonRecursive };
                    match w.as_mut().unwrap().watch(&dir, mode) {
                        Ok(()) => {
                            set_info(&engine, key, |i| {
                                i.active = true;
                                i.detail = Some(format!("Watching {}", dir.display()));
                            });
                            let pat = glob::Pattern::new(if pattern.trim().is_empty() { "*" } else { pattern.trim() })
                                .unwrap_or_else(|_| glob::Pattern::new("*").unwrap());
                            watched.push((task.clone(), idx, dir, *recursive, pat, *event));
                        }
                        Err(e) => set_info(&engine, key, |i| {
                            i.active = false;
                            i.detail = Some(format!("Cannot watch folder: {e}"));
                        }),
                    }
                }
            }
            watcher = w;
        }
        let _keep_alive = &watcher;

        tokio::select! {
            ev = rx.recv() => {
                let Some(ev) = ev else { return };
                let kind = match ev.kind {
                    EventKind::Create(_) => FileEventKind::Created,
                    EventKind::Modify(notify::event::ModifyKind::Name(_)) => {
                        if ev.paths.last().is_some_and(|p| p.exists()) { FileEventKind::Created } else { FileEventKind::Removed }
                    }
                    EventKind::Modify(_) => FileEventKind::Modified,
                    EventKind::Remove(_) => FileEventKind::Removed,
                    _ => continue,
                };
                let opts = glob::MatchOptions { case_sensitive: !cfg!(windows), ..Default::default() };
                for path in &ev.paths {
                    if path.starts_with(&data_dir) {
                        continue;
                    }
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    for (task, idx, dir, recursive, pat, want) in &watched {
                        let inside = if *recursive { path.starts_with(dir) } else { path.parent() == Some(dir.as_path()) };
                        if !inside || !pat.matches_with(&name, opts) {
                            continue;
                        }
                        if *want != FileEventKind::Any && *want != kind {
                            continue;
                        }
                        pending.insert((task.id.clone(), *idx), Pending { path: path.clone(), last: Instant::now() });
                    }
                }
            }
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            _ = engine.inner().shutdown.cancelled() => return,
        }

        let ready: Vec<(String, usize)> =
            pending.iter().filter(|(_, p)| p.last.elapsed() >= FILE_QUIET).map(|(k, _)| k.clone()).collect();
        for key in ready {
            let Some(p) = pending.remove(&key) else { continue };
            if let Some((task, idx, ..)) = watched.iter().find(|w| w.0.id == key.0 && w.1 == key.1) {
                let ctx = RunContext {
                    source: "file changed".into(),
                    file: Some(p.path.to_string_lossy().to_string()),
                    ..Default::default()
                };
                fire(&engine, &mut limiter, task, *idx, "file changed", ctx);
            }
        }
    }
}

// ------------------------------------------------------ drives + session

/// OS events delivered to the event loop (also used by tests to simulate them).
#[derive(Debug, Clone)]
pub enum SystemEvent {
    Session(SessionEvent),
    Drive { event: DriveEvent, root: String, label: String },
}

fn bus() -> &'static tokio::sync::broadcast::Sender<SystemEvent> {
    static BUS: OnceLock<tokio::sync::broadcast::Sender<SystemEvent>> = OnceLock::new();
    BUS.get_or_init(|| tokio::sync::broadcast::channel(64).0)
}

pub fn publish(ev: SystemEvent) {
    let _ = bus().send(ev);
}

fn publish_session(ev: SessionEvent) {
    publish(SystemEvent::Session(ev));
}

fn drive_text(root: &str, label: &str) -> String {
    if label.is_empty() {
        root.to_string()
    } else {
        format!("{root} ({label})")
    }
}

/// Drives added and removed between two snapshots (root → label).
fn drive_changes(prev: &HashMap<String, String>, now: &HashMap<String, String>) -> Vec<SystemEvent> {
    let mut out = Vec::new();
    for (root, label) in now {
        if prev.get(root) != Some(label) {
            out.push(SystemEvent::Drive { event: DriveEvent::Connected, root: root.clone(), label: label.clone() });
        }
    }
    for (root, label) in prev {
        if now.get(root) != Some(label) {
            out.push(SystemEvent::Drive { event: DriveEvent::Removed, root: root.clone(), label: label.clone() });
        }
    }
    out
}

async fn event_loop(engine: Engine) {
    let mut rx = bus().subscribe();
    let session_ok = crate::platform::start_session_listener(publish_session);
    let mut limiter = RateLimiter { fires: HashMap::new() };
    let mut version = 0;
    let mut tasks: Vec<Task> = Vec::new();
    let mut drives_prev: Option<HashMap<String, String>> = None;

    loop {
        let v = engine.inner().tasks_version.load(Ordering::SeqCst);
        if v != version {
            version = v;
            tasks = engine.list_tasks().unwrap_or_default();
            tasks.retain(|t| {
                t.enabled && t.triggers.iter().any(|tr| matches!(tr, Trigger::Drive { .. } | Trigger::Session { .. }))
            });
            for task in &tasks {
                for (idx, trig) in task.triggers.iter().enumerate() {
                    if matches!(trig, Trigger::Session { .. }) {
                        set_info(&engine, (task.id.clone(), idx), |i| {
                            i.active = session_ok;
                            i.detail = Some(if session_ok {
                                "Listening".into()
                            } else {
                                "Not available on this system yet".into()
                            });
                        });
                    }
                }
            }
        }
        let wants_drives = tasks.iter().any(|t| t.triggers.iter().any(|tr| matches!(tr, Trigger::Drive { .. })));

        tokio::select! {
            ev = rx.recv() => {
                let ev = match ev {
                    Ok(ev) => ev,
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                };
                handle_system_event(&engine, &mut limiter, &tasks, &ev);
            }
            _ = tokio::time::sleep(POLL) => {
                if !wants_drives {
                    drives_prev = None;
                    continue;
                }
                let now: HashMap<String, String> = tokio::task::spawn_blocking(crate::platform::drives)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                if let Some(prev) = &drives_prev {
                    for ev in drive_changes(prev, &now) {
                        publish(ev);
                    }
                }
                let mut list: Vec<String> = now.iter().map(|(r, l)| drive_text(r, l)).collect();
                list.sort();
                for task in &tasks {
                    for (idx, trig) in task.triggers.iter().enumerate() {
                        if matches!(trig, Trigger::Drive { .. }) {
                            let detail = format!("Drives now: {}", if list.is_empty() { "none".to_string() } else { list.join(", ") });
                            set_info(&engine, (task.id.clone(), idx), |i| {
                                i.active = true;
                                i.detail = Some(detail);
                            });
                        }
                    }
                }
                drives_prev = Some(now);
            }
            _ = engine.inner().shutdown.cancelled() => return,
        }
    }
}

fn handle_system_event(engine: &Engine, limiter: &mut RateLimiter, tasks: &[Task], ev: &SystemEvent) {
    for task in tasks {
        for (idx, trig) in task.triggers.iter().enumerate() {
            match (trig, ev) {
                (Trigger::Session { event }, SystemEvent::Session(e)) if event == e => {
                    let ctx = RunContext { source: e.source().into(), ..Default::default() };
                    fire(engine, limiter, task, idx, e.source(), ctx);
                }
                (Trigger::Drive { event, label: want }, SystemEvent::Drive { event: e, root, label })
                    if event == e && (want.trim().is_empty() || want.trim().eq_ignore_ascii_case(label.trim())) =>
                {
                    let source = if *e == DriveEvent::Connected { "drive connected" } else { "drive removed" };
                    let ctx = RunContext {
                        source: source.into(),
                        drive: Some(root.clone()),
                        drive_label: Some(label.clone()),
                        ..Default::default()
                    };
                    fire(engine, limiter, task, idx, source, ctx);
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_added_and_removed_drives() {
        let prev: HashMap<String, String> =
            [("C:\\".to_string(), "Windows".to_string()), ("E:\\".to_string(), "OLD".to_string())].into();
        let now: HashMap<String, String> =
            [("C:\\".to_string(), "Windows".to_string()), ("F:\\".to_string(), "CAMERA".to_string())].into();
        let changes = drive_changes(&prev, &now);
        assert_eq!(changes.len(), 2);
        assert!(changes.iter().any(|c| matches!(c, SystemEvent::Drive { event: DriveEvent::Connected, root, label } if root == "F:\\" && label == "CAMERA")));
        assert!(changes
            .iter()
            .any(|c| matches!(c, SystemEvent::Drive { event: DriveEvent::Removed, root, .. } if root == "E:\\")));
        assert!(drive_changes(&now, &now).is_empty());
    }
}
