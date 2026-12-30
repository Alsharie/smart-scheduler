//! The scheduling engine. Runs on its own Tokio runtime, independent of any UI.
//!
//! Responsibilities:
//! * time-based scheduling with missed-run handling after sleep/shutdown
//! * startup / logon triggers
//! * run lifecycle: approval check, overlap guard, timeout, cancellation, logging
//! * pause-all and emergency stop
//! * crash recovery (runs left "running" are marked interrupted)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::db::Db;
use crate::host::{Change, Host};
use crate::model::*;
use crate::schedule::{Blocked, Calendar};
use crate::vars::RunContext;

/// Task ids of one-off runs started from the Action library.
pub const QUICK_PREFIX: &str = "quick-";

/// A scheduled time that is this late counts as "missed" (computer off/asleep).
const MISSED_GRACE_SECS: i64 = 120;
/// Startup triggers fire only if the agent starts within this time after boot.
const BOOT_WINDOW_SECS: u64 = 600;

pub(crate) struct RunHandle {
    pub task_id: String,
    pub task_name: String,
    pub started_at: DateTime<Utc>,
    pub cancel: CancellationToken,
    pub current_step: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MonitorInfo {
    pub active: bool,
    pub detail: Option<String>,
    pub last_fired_at: Option<DateTime<Utc>>,
}

/// A question and the channel its answer (or `None` for dismissed) goes to.
pub(crate) type PendingPrompt = (PromptRequest, tokio::sync::oneshot::Sender<Option<String>>);

pub struct Inner {
    pub db: Db,
    pub host: Arc<dyn Host>,
    pub data_dir: PathBuf,
    settings: RwLock<Settings>,
    wake: tokio::sync::Notify,
    running: Mutex<HashMap<i64, RunHandle>>,
    pub(crate) monitors: Mutex<HashMap<(String, usize), MonitorInfo>>,
    /// Bumped whenever tasks change so monitors reload their configuration.
    pub(crate) tasks_version: AtomicU64,
    pub(crate) shutdown: CancellationToken,
    started_at: DateTime<Utc>,
    /// Questions from "Ask" steps waiting for an answer.
    pub(crate) prompts: Mutex<HashMap<String, PendingPrompt>>,
}

impl Inner {
    /// The days on which this task doesn't run on its own.
    fn calendar(&self, task: &Task) -> Calendar {
        Calendar::of(&task.options, &self.settings())
    }

    fn next_run(&self, task: &Task, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.calendar(task).next_run(&task.triggers, after)
    }

    /// Whether an automatic run has to be skipped today; says so in the activity list.
    fn is_off_today(&self, task: &Task) -> bool {
        match self.calendar(task).blocks_today() {
            None => false,
            Some(Blocked::Ended) => true,
            Some(Blocked::DayOff(name)) => {
                let why = if name.trim().is_empty() { "today is a day off".into() } else { format!("day off: {name}") };
                self.event(LogLevel::Info, &format!("Skipped \"{}\" ({why})", task.name), Some(&task.id));
                true
            }
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn set_current_step(&self, run_id: i64, step: Option<String>) {
        if let Some(h) = self.running.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&run_id) {
            h.current_step = step;
        }
        self.host.changed(Change::Engine);
    }

    fn event(&self, level: LogLevel, msg: &str, task_id: Option<&str>) {
        if let Err(e) = self.db.add_event(level, msg, task_id) {
            log::error!("failed to record event: {e:#}");
        }
    }

    fn is_task_running(&self, task_id: &str) -> bool {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).values().any(|h| h.task_id == task_id)
    }

    pub(crate) fn task_changed(&self) {
        self.tasks_version.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_one();
        self.host.changed(Change::Tasks);
    }
}

/// A copy of the tasks and settings as they were before the last restore.
pub const BEFORE_RESTORE: &str = "before-last-restore.json";

/// Why an unreadable task (see `Task::load_error`) can't be used.
pub const UNREADABLE: &str = "This task was saved in a format this version of Smart Scheduler can't read. It is kept unchanged and won't run. Update Smart Scheduler, or delete the task.";

/// Serialized backup format (also used for import/export with `settings: None`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub app: String,
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    #[serde(default)]
    pub settings: Option<Settings>,
    pub tasks: Vec<Task>,
    /// Entries of the file that this version can't read.
    #[serde(skip)]
    pub unreadable: Vec<SkippedTask>,
}

impl BackupFile {
    /// Read a file task by task, so one bad entry doesn't make the rest unusable.
    pub fn parse(text: &str) -> Result<Self> {
        let mut json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| anyhow!("This file is not a valid Smart Scheduler file: {e}"))?;
        let entries = match json.get_mut("tasks").map(serde_json::Value::take) {
            Some(serde_json::Value::Array(a)) => a,
            _ => bail!("This file is not a valid Smart Scheduler file: it has no tasks"),
        };
        json["tasks"] = serde_json::json!([]);
        let mut file: Self =
            serde_json::from_value(json).map_err(|e| anyhow!("This file is not a valid Smart Scheduler file: {e}"))?;
        for (i, entry) in entries.into_iter().enumerate() {
            let name = entry["name"].as_str().map_or_else(|| format!("Task {}", i + 1), str::to_string);
            match serde_json::from_value(entry) {
                Ok(t) => file.tasks.push(t),
                Err(e) => file.unreadable.push(SkippedTask { name, reason: format!("Can't be read: {e}") }),
            }
        }
        Ok(file)
    }
}

#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
    rt: Arc<tokio::runtime::Runtime>,
}

pub struct StartOptions {
    pub data_dir: PathBuf,
    /// The OS launched us at sign-in (fires Logon triggers).
    pub launched_at_login: bool,
}

impl Engine {
    pub fn start(opts: StartOptions, host: Arc<dyn Host>) -> Result<Self> {
        std::fs::create_dir_all(&opts.data_dir)?;
        let db = Db::open(&opts.data_dir.join("scheduler.db"))?;
        Self::start_with_db(db, opts, host)
    }

    pub fn start_with_db(db: Db, opts: StartOptions, host: Arc<dyn Host>) -> Result<Self> {
        let settings = db.load_settings()?;
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .thread_name("scheduler")
            .enable_all()
            .build()?;
        let inner = Arc::new(Inner {
            db,
            host,
            data_dir: opts.data_dir.clone(),
            settings: RwLock::new(settings),
            wake: tokio::sync::Notify::new(),
            running: Mutex::new(HashMap::new()),
            monitors: Mutex::new(HashMap::new()),
            tasks_version: AtomicU64::new(1),
            shutdown: CancellationToken::new(),
            started_at: Utc::now(),
            prompts: Mutex::new(HashMap::new()),
        });
        let engine = Engine { inner, rt: Arc::new(rt) };

        let interrupted = engine.inner.db.mark_interrupted_runs()?;
        if interrupted > 0 {
            engine.inner.event(
                LogLevel::Warning,
                &format!("Recovered {interrupted} run(s) interrupted by a shutdown or crash"),
                None,
            );
        }
        let pruned = engine.inner.db.prune(engine.inner.settings().log_retention_days)?;
        engine.inner.event(
            LogLevel::Info,
            &format!(
                "Scheduler started{}{}",
                if engine.inner.settings().paused { " (automations paused)" } else { "" },
                if pruned > 0 { format!(", removed {pruned} old run(s)") } else { String::new() }
            ),
            None,
        );

        let e = engine.clone();
        engine.rt.spawn(async move { e.scheduler_loop().await });
        let e = engine.clone();
        engine.rt.spawn(async move { e.fire_boot_triggers(opts.launched_at_login).await });
        crate::monitors::spawn(engine.clone());
        let e = engine.clone();
        engine.rt.spawn(async move { e.maintenance_loop().await });
        Ok(engine)
    }

    pub(crate) fn inner(&self) -> &Arc<Inner> {
        &self.inner
    }

    pub(crate) fn runtime(&self) -> &tokio::runtime::Runtime {
        &self.rt
    }

    pub fn db(&self) -> &Db {
        &self.inner.db
    }

    pub fn data_dir(&self) -> &std::path::Path {
        &self.inner.data_dir
    }

    // ------------------------------------------------------------------ loop

    async fn scheduler_loop(&self) {
        loop {
            let now = Utc::now();
            let mut next_wake = now + chrono::Duration::seconds(30);
            match self.inner.db.list_tasks() {
                Ok(tasks) => {
                    let paused = self.inner.settings().paused;
                    for task in tasks.into_iter().filter(|t| t.enabled && t.triggers.iter().any(Trigger::is_time_based))
                    {
                        match task.next_run_at {
                            None => {
                                if let Some(next) = self.inner.next_run(&task, now) {
                                    let _ = self.inner.db.set_next_run(&task.id, Some(next));
                                    next_wake = next_wake.min(next);
                                    self.inner.host.changed(Change::Tasks);
                                }
                            }
                            Some(due) if due <= now => {
                                // Advance first so the same tick can never fire twice.
                                let next = self.inner.next_run(&task, now);
                                let _ = self.inner.db.set_next_run(&task.id, next);
                                if let Some(n) = next {
                                    next_wake = next_wake.min(n);
                                }
                                let late = (now - due).num_seconds();
                                if paused {
                                    // Skipped silently: pausing is logged once, not per tick.
                                } else if late > MISSED_GRACE_SECS && !task.options.run_missed {
                                    self.inner.event(
                                        LogLevel::Warning,
                                        &format!(
                                            "Missed \"{}\" scheduled for {} (computer was off or asleep)",
                                            task.name,
                                            due.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
                                        ),
                                        Some(&task.id),
                                    );
                                } else if late > MISSED_GRACE_SECS && self.inner.is_off_today(&task) {
                                    // Catching up on a day off would defeat its purpose.
                                } else {
                                    let source = if late > MISSED_GRACE_SECS { "missed" } else { "schedule" };
                                    let ctx = RunContext { source: source.into(), ..Default::default() };
                                    let _ = self.spawn_run(task, source, ctx);
                                }
                                self.inner.host.changed(Change::Tasks);
                            }
                            Some(due) => next_wake = next_wake.min(due),
                        }
                    }
                }
                Err(e) => log::error!("scheduler: cannot list tasks: {e:#}"),
            }

            let wait = (next_wake - Utc::now()).to_std().unwrap_or(Duration::from_millis(10));
            // Cap the sleep so wall-clock jumps (sleep/hibernate, clock changes) are noticed.
            let wait = wait.min(Duration::from_secs(30));
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.inner.wake.notified() => {}
                _ = self.inner.shutdown.cancelled() => return,
            }
        }
    }

    async fn fire_boot_triggers(&self, launched_at_login: bool) {
        let uptime = sysinfo::System::uptime().unwrap_or(u64::MAX);
        let boot_time = (Utc::now().timestamp() - uptime.min(i64::MAX as u64) as i64) / 60; // minute resolution
        let fresh_boot = uptime < BOOT_WINDOW_SECS && self.claim_boot(boot_time);
        let Ok(tasks) = self.inner.db.list_tasks() else { return };
        for task in tasks.into_iter().filter(|t| t.enabled) {
            for trigger in &task.triggers {
                let (fire, delay, source) = match trigger {
                    Trigger::Startup { delay_secs } => (fresh_boot, *delay_secs, "startup"),
                    Trigger::Logon { delay_secs } => (launched_at_login, *delay_secs, "logon"),
                    _ => continue,
                };
                if !fire {
                    continue;
                }
                let e = self.clone();
                let task = task.clone();
                self.rt.spawn(async move {
                    if delay > 0 {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_secs(delay as u64)) => {}
                            _ = e.inner.shutdown.cancelled() => return,
                        }
                    }
                    if e.inner.settings().paused {
                        e.inner.event(
                            LogLevel::Info,
                            &format!("Skipped \"{}\" ({source}) — automations are paused", task.name),
                            Some(&task.id),
                        );
                        return;
                    }
                    if e.inner.is_off_today(&task) {
                        return;
                    }
                    let ctx = RunContext { source: source.into(), ..Default::default() };
                    let _ = e.spawn_run(task, source, ctx);
                });
                break; // one run per task even if it has both triggers
            }
        }
    }

    /// Record that startup triggers ran for this boot; false if already done.
    fn claim_boot(&self, boot_minute: i64) -> bool {
        let key_path = self.inner.data_dir.join("last-boot");
        let prev = std::fs::read_to_string(&key_path).ok().and_then(|s| s.trim().parse::<i64>().ok());
        if prev.is_some_and(|p| (p - boot_minute).abs() <= 1) {
            return false;
        }
        let _ = std::fs::write(&key_path, boot_minute.to_string());
        true
    }

    async fn maintenance_loop(&self) {
        loop {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(6 * 3600)) => {}
                _ = self.inner.shutdown.cancelled() => return,
            }
            let days = self.inner.settings().log_retention_days;
            match self.inner.db.prune(days) {
                Ok(n) if n > 0 => {
                    self.inner.event(LogLevel::Info, &format!("Log retention: removed {n} old run(s)"), None)
                }
                Err(e) => log::error!("prune failed: {e:#}"),
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------------ runs

    /// Start a run in the background. Returns the run id, or None when skipped.
    pub(crate) fn spawn_run(&self, task: Task, source: &str, ctx: RunContext) -> Result<Option<i64>> {
        let inner = &self.inner;
        if task.load_error.is_some() {
            inner.event(LogLevel::Error, &format!("\"{}\" was not run: {UNREADABLE}", task.name), Some(&task.id));
            inner.host.changed(Change::Runs);
            bail!(UNREADABLE);
        }
        if !task.is_approved() {
            inner.event(
                LogLevel::Warning,
                &format!("\"{}\" was not run: its actions changed and need to be reviewed and approved", task.name),
                Some(&task.id),
            );
            inner.host.changed(Change::Runs);
            bail!("This task's actions need to be reviewed and approved before it can run");
        }
        if !task.options.allow_overlap && inner.is_task_running(&task.id) {
            inner.event(
                LogLevel::Info,
                &format!("Skipped \"{}\" ({source}) — the previous run is still in progress", task.name),
                Some(&task.id),
            );
            return Ok(None);
        }

        let run_id = inner.db.insert_run(&task, source, task.steps.len())?;
        let cancel = inner.shutdown.child_token();
        inner.running.lock().unwrap_or_else(|e| e.into_inner()).insert(
            run_id,
            RunHandle {
                task_id: task.id.clone(),
                task_name: task.name.clone(),
                started_at: Utc::now(),
                cancel: cancel.clone(),
                current_step: None,
            },
        );
        let _ = inner.db.set_last_run(&task.id, Utc::now(), RunStatus::Running);
        inner.host.changed(Change::Runs);
        inner.host.changed(Change::Engine);

        let e = self.clone();
        let mut ctx = ctx;
        ctx.task_name = task.name.clone();
        self.rt.spawn(async move { e.execute_run(task, run_id, cancel, ctx).await });
        Ok(Some(run_id))
    }

    /// Cancel `cancel` after `secs` (0 = never). The flag tells a timeout from other reasons.
    fn watch_time_limit(&self, secs: u32, cancel: &CancellationToken) -> Arc<std::sync::atomic::AtomicBool> {
        let timed_out = Arc::new(std::sync::atomic::AtomicBool::new(false));
        if secs > 0 {
            let (c, flag) = (cancel.clone(), timed_out.clone());
            self.rt.spawn(async move {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(secs as u64)) => {
                        flag.store(true, Ordering::SeqCst);
                        c.cancel();
                    }
                    _ = c.cancelled() => {}
                }
            });
        }
        timed_out
    }

    async fn execute_run(&self, task: Task, run_id: i64, cancel: CancellationToken, ctx: RunContext) {
        let inner = &self.inner;
        let source = ctx.source.clone();
        let _ = inner.db.add_log(run_id, LogLevel::Info, None, None, &format!("Run started ({source})"), None, None);

        let timeout_secs = task.options.timeout_secs;
        let timed_out = self.watch_time_limit(timeout_secs, &cancel);

        let mut exec = crate::executor::Exec {
            inner,
            run_id,
            cancel: cancel.clone(),
            ctx,
            options: task.options.clone(),
            stack: vec![task.id.clone()],
            list_prefix: String::new(),
        };
        let outcome = exec.run_steps(&task.steps, "").await;
        let was_timeout = timed_out.load(Ordering::SeqCst);
        cancel.cancel(); // stop the timeout watcher

        let (status, error) = if was_timeout {
            (RunStatus::Failed, Some(format!("Run exceeded its {timeout_secs}s time limit and was stopped")))
        } else if outcome.cancelled {
            (RunStatus::Cancelled, Some("Stopped by user".to_string()))
        } else if let Some(err) = outcome.fatal {
            (RunStatus::Failed, Some(err))
        } else if outcome.soft_failures > 0 {
            (RunStatus::Partial, Some(format!("{} step(s) failed but were set to continue", outcome.soft_failures)))
        } else {
            (RunStatus::Success, None)
        };

        if status == RunStatus::Failed && !task.on_failure.is_empty() && !inner.shutdown.is_cancelled() {
            // A fresh token: the run's own may be used up by its time limit.
            let cancel = inner.shutdown.child_token();
            if let Some(h) = inner.running.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&run_id) {
                h.cancel = cancel.clone();
            }
            exec.cancel = cancel.clone();
            self.watch_time_limit(timeout_secs, &cancel);
            exec.run_failure_steps(&task.on_failure, "", error.as_deref().unwrap_or_default()).await;
            cancel.cancel();
        }

        let summary = match status {
            RunStatus::Success => format!("Run finished successfully ({} step(s))", outcome.ok),
            _ => format!("Run ended: {}", error.clone().unwrap_or_else(|| status.as_str().into())),
        };
        let level = match status {
            RunStatus::Success => LogLevel::Success,
            RunStatus::Partial | RunStatus::Cancelled => LogLevel::Warning,
            _ => LogLevel::Error,
        };
        let _ = inner.db.add_log(run_id, level, None, None, &summary, None, None);
        if let Err(e) = inner.db.finish_run(run_id, status, error.as_deref(), outcome.ok) {
            log::error!("finish_run failed: {e:#}");
        }
        let _ = inner.db.set_last_run(&task.id, Utc::now(), status);
        inner.running.lock().unwrap_or_else(|e| e.into_inner()).remove(&run_id);

        let s = inner.settings();
        match status {
            RunStatus::Failed if s.notify_on_failure => {
                inner.host.notify(
                    &s.pick(format!("“{}” failed", task.name), format!("فشلت «{}»", task.name)),
                    error.as_deref().unwrap_or(s.pick("See execution history for details", "التفاصيل في سجل التنفيذ")),
                );
            }
            RunStatus::Partial if s.notify_on_failure => {
                inner.host.notify(
                    &s.pick(format!("“{}” finished with errors", task.name), format!("انتهت «{}» مع أخطاء", task.name)),
                    error.as_deref().unwrap_or(&summary),
                );
            }
            RunStatus::Success | RunStatus::Partial if s.notify_on_success => {
                inner
                    .host
                    .notify(&s.pick(format!("“{}” finished", task.name), format!("انتهت «{}»", task.name)), &summary);
            }
            _ => {}
        }
        inner.host.changed(Change::Runs);
        inner.host.changed(Change::Tasks);
        inner.host.changed(Change::Engine);
    }

    /// Global shortcuts wanted by enabled tasks: (accelerator, task id, trigger index).
    pub fn hotkey_bindings(&self) -> Vec<(String, String, usize)> {
        self.list_tasks()
            .unwrap_or_default()
            .into_iter()
            .filter(|t| t.enabled)
            .flat_map(|t| {
                t.triggers
                    .iter()
                    .enumerate()
                    .filter_map(|(i, tr)| match tr {
                        Trigger::Hotkey { accelerator } => Some((accelerator.trim().to_string(), t.id.clone(), i)),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The shell reports whether a task's shortcut could be registered.
    pub fn set_hotkey_status(&self, task_id: &str, idx: usize, registered: bool, detail: String) {
        let mut m = self.inner.monitors.lock().unwrap_or_else(|e| e.into_inner());
        let info = m.entry((task_id.to_string(), idx)).or_default();
        info.active = registered;
        info.detail = Some(detail);
    }

    /// A task's global shortcut was pressed.
    pub fn fire_hotkey(&self, task_id: &str, idx: usize) {
        let Ok(Some(task)) = self.inner.db.get_task(task_id) else { return };
        if !task.enabled {
            return;
        }
        {
            let mut m = self.inner.monitors.lock().unwrap_or_else(|e| e.into_inner());
            m.entry((task_id.to_string(), idx)).or_default().last_fired_at = Some(Utc::now());
        }
        let ctx = RunContext { source: "hotkey".into(), ..Default::default() };
        self.fire_event(&task, "hotkey", ctx);
    }

    /// Fire a task from an event trigger (used by monitors).
    pub(crate) fn fire_event(&self, task: &Task, source: &str, ctx: RunContext) {
        if self.inner.settings().paused || self.inner.is_off_today(task) {
            return;
        }
        let _ = self.spawn_run(task.clone(), source, ctx);
    }

    // ---------------------------------------------------------------- prompts

    /// Questions currently waiting for an answer, oldest first.
    pub fn pending_prompts(&self) -> Vec<PromptRequest> {
        let mut v: Vec<PromptRequest> =
            self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).values().map(|(p, _)| p.clone()).collect();
        v.sort_by_key(|p| p.created_at);
        v
    }

    pub fn get_prompt(&self, id: &str) -> Option<PromptRequest> {
        self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).get(id).map(|(p, _)| p.clone())
    }

    /// Answer a question. `None` means the user dismissed it. Returns false when
    /// the question is no longer waiting (answered, timed out or cancelled).
    pub fn answer_prompt(&self, id: &str, answer: Option<String>) -> bool {
        let entry = self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        match entry {
            Some((_, tx)) => tx.send(answer).is_ok(),
            None => false,
        }
    }

    /// Deliver a simulated OS event (screen lock, drive connected, …) to the
    /// event triggers. Used by tests and diagnostics.
    #[doc(hidden)]
    pub fn simulate_event(&self, ev: crate::monitors::SystemEvent) {
        crate::monitors::publish(ev);
    }

    // ------------------------------------------------------------- public API

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        self.inner.db.list_tasks()
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>> {
        self.inner.db.get_task(id)
    }

    /// Save a task from the UI. `approve` records that the user reviewed exactly
    /// these actions; without it, changed actions leave the task unapproved.
    pub fn save_task(&self, mut task: Task, approve: bool) -> Result<Task> {
        crate::safety::validate_task(&task).map_err(|e| anyhow!(e))?;
        let existing = if task.id.is_empty() { None } else { self.inner.db.get_task(&task.id)? };
        if existing.as_ref().is_some_and(|t| t.load_error.is_some()) {
            bail!(UNREADABLE);
        }
        let now = Utc::now();
        let mut tags: Vec<String> = Vec::new();
        for tag in task.tags.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
            if !tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
                tags.push(tag.to_string());
            }
        }
        task.tags = tags;
        for step in task.steps.iter_mut().chain(task.on_failure.iter_mut()) {
            if step.id.is_empty() {
                step.id = uuid::Uuid::new_v4().to_string();
            }
        }
        let is_new = existing.is_none();
        match &existing {
            Some(old) => {
                task.created_at = old.created_at;
                task.last_run_at = old.last_run_at;
                task.last_status = old.last_status;
                task.approved_hash = old.approved_hash.clone();
            }
            None => {
                if task.id.is_empty() {
                    task.id = uuid::Uuid::new_v4().to_string();
                }
                task.created_at = Some(now);
                task.approved_hash = None;
                task.last_run_at = None;
                task.last_status = None;
            }
        }
        if approve {
            task.approved_hash = Some(task.current_hash());
        }
        task.updated_at = Some(now);
        task.approved = task.is_approved();
        task.next_run_at = if task.enabled { self.inner.next_run(&task, now) } else { None };
        self.inner.db.upsert_task(&task)?;
        self.inner.event(
            LogLevel::Info,
            &format!(
                "{} \"{}\"{}",
                if is_new { "Created" } else { "Updated" },
                task.name,
                if task.is_approved() { "" } else { " (needs approval)" }
            ),
            Some(&task.id),
        );
        self.inner.task_changed();
        Ok(task)
    }

    /// Approve the task's current actions as they are stored.
    pub fn approve_task(&self, id: &str) -> Result<Task> {
        let task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        self.save_task(task, true)
    }

    pub fn delete_task(&self, id: &str) -> Result<()> {
        let name = self.inner.db.get_task(id)?.map(|t| t.name).unwrap_or_default();
        self.inner.db.delete_task(id)?;
        self.inner.event(LogLevel::Info, &format!("Deleted \"{name}\""), None);
        self.inner.task_changed();
        Ok(())
    }

    /// Bring back a deleted task as it was, including its approval.
    pub fn undelete_task(&self, id: &str) -> Result<Task> {
        if !self.inner.db.undelete_task(id)? {
            bail!("This task was already restored or removed for good");
        }
        let task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        if task.enabled {
            self.inner.db.set_next_run(id, self.inner.next_run(&task, Utc::now()))?;
        }
        self.inner.event(LogLevel::Info, &format!("Brought back \"{}\"", task.name), Some(id));
        self.inner.task_changed();
        Ok(task)
    }

    pub fn list_deleted(&self) -> Result<Vec<DeletedTask>> {
        self.inner.db.list_deleted()
    }

    /// Remove a deleted task for good.
    pub fn purge_task(&self, id: &str) -> Result<()> {
        self.inner.db.purge_task(id)?;
        self.inner.host.changed(Change::Tasks);
        Ok(())
    }

    /// Add or remove one tag without touching anything else, so the approval stays.
    pub fn set_tag(&self, id: &str, tag: &str, on: bool) -> Result<()> {
        let mut task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        task.tags.retain(|t| !t.eq_ignore_ascii_case(tag.trim()));
        if on {
            task.tags.push(tag.trim().to_string());
        }
        self.save_task(task, false).map(|_| ())
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        let task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        if enabled && task.load_error.is_some() {
            bail!(UNREADABLE);
        }
        let next = if enabled { self.inner.next_run(&task, Utc::now()) } else { None };
        self.inner.db.set_enabled(id, enabled, next)?;
        self.inner.event(
            LogLevel::Info,
            &format!("{} \"{}\"", if enabled { "Enabled" } else { "Disabled" }, task.name),
            Some(id),
        );
        self.inner.task_changed();
        Ok(())
    }

    pub fn duplicate_task(&self, id: &str) -> Result<Task> {
        let mut task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        if task.load_error.is_some() {
            bail!(UNREADABLE);
        }
        let approved = task.is_approved();
        task.id = String::new();
        task.name = format!("{} (copy)", task.name);
        task.enabled = false;
        for s in task.steps.iter_mut().chain(task.on_failure.iter_mut()) {
            s.id = String::new();
        }
        // The user already approved these exact actions on the original.
        self.save_task(task, approved)
    }

    /// Run a task now, regardless of schedule or pause state.
    pub fn run_now(&self, id: &str) -> Result<Option<i64>> {
        let task = self.inner.db.get_task(id)?.ok_or_else(|| anyhow!("Task not found"))?;
        let ctx = RunContext { source: "manual".into(), ..Default::default() };
        self.spawn_run(task, "manual", ctx)
    }

    /// Run a single action immediately (Action library "Run now"). The user's
    /// click is the authorization; the run is logged like any other.
    pub fn run_quick(&self, action: Action) -> Result<Option<i64>> {
        crate::safety::validate_action(&action).map_err(|e| anyhow!(e))?;
        let label = action.describe();
        let steps = vec![Step {
            id: uuid::Uuid::new_v4().to_string(),
            enabled: true,
            name: String::new(),
            action,
            condition: None,
            continue_on_error: false,
        }];
        let task = Task {
            id: format!("{QUICK_PREFIX}{}", uuid::Uuid::new_v4()),
            name: format!("Quick action: {label}"),
            enabled: true,
            approved_hash: Some(crate::safety::approval_hash(&steps)),
            steps,
            approved: true,
            ..Default::default()
        };
        let ctx = RunContext { source: "quick action".into(), ..Default::default() };
        self.spawn_run(task, "quick action", ctx)
    }

    pub fn cancel_run(&self, run_id: i64) -> bool {
        let guard = self.inner.running.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(&run_id) {
            Some(h) => {
                h.cancel.cancel();
                true
            }
            None => false,
        }
    }

    /// Cancel every running automation and pause all scheduling.
    pub fn emergency_stop(&self) -> Result<usize> {
        let n = {
            let guard = self.inner.running.lock().unwrap_or_else(|e| e.into_inner());
            for h in guard.values() {
                h.cancel.cancel();
            }
            guard.len()
        };
        self.set_paused(true)?;
        crate::system_actions::abort_pending_shutdown();
        self.inner.event(
            LogLevel::Error,
            &format!("Emergency stop: cancelled {n} running automation(s) and paused all schedules"),
            None,
        );
        let s = self.settings();
        self.inner.host.notify(
            s.pick("Emergency stop", "إيقاف طارئ"),
            &s.pick(
                format!("Stopped {n} running automation(s). All automations are paused."),
                format!("عدد المهام التي أُوقفت: {n}. كل المهام متوقفة مؤقتًا الآن."),
            ),
        );
        Ok(n)
    }

    pub fn set_paused(&self, paused: bool) -> Result<()> {
        let mut s = self.inner.settings();
        if s.paused == paused {
            return Ok(());
        }
        s.paused = paused;
        self.inner.db.save_settings(&s)?;
        *self.inner.settings.write().unwrap_or_else(|e| e.into_inner()) = s;
        self.inner.event(
            LogLevel::Warning,
            if paused { "All automations paused" } else { "Automations resumed" },
            None,
        );
        self.inner.wake.notify_one();
        self.inner.host.changed(Change::Settings);
        self.inner.host.changed(Change::Engine);
        Ok(())
    }

    pub fn status(&self) -> EngineStatus {
        let running = self
            .inner
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(id, h)| RunningRun {
                run_id: *id,
                task_id: h.task_id.clone(),
                task_name: h.task_name.clone(),
                started_at: h.started_at,
                current_step: h.current_step.clone(),
            })
            .collect();
        EngineStatus { paused: self.inner.settings().paused, started_at: self.inner.started_at, running }
    }

    pub fn monitor_status(&self) -> Result<Vec<MonitorStatus>> {
        let tasks = self.inner.db.list_tasks()?;
        let monitors = self.inner.monitors.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut out = Vec::new();
        for t in tasks {
            for (i, trig) in t.triggers.iter().enumerate() {
                if trig.is_time_based() {
                    continue;
                }
                let info = monitors.get(&(t.id.clone(), i)).cloned().unwrap_or_default();
                let (kind, description) = crate::monitors::describe(trig);
                let active = info.active && t.enabled && !self.inner.settings().paused;
                out.push(MonitorStatus {
                    task_id: t.id.clone(),
                    task_name: t.name.clone(),
                    trigger_index: i,
                    kind,
                    description,
                    active: active || (matches!(trig, Trigger::Startup { .. } | Trigger::Logon { .. }) && t.enabled),
                    detail: info.detail,
                    last_fired_at: info.last_fired_at,
                });
            }
        }
        Ok(out)
    }

    pub fn list_runs(&self, filter: &RunFilter) -> Result<(Vec<Run>, i64)> {
        self.inner.db.list_runs(filter)
    }

    pub fn run_logs(&self, run_id: i64) -> Result<Vec<RunLog>> {
        self.inner.db.run_logs(run_id)
    }

    pub fn get_run(&self, run_id: i64) -> Result<Option<Run>> {
        self.inner.db.get_run(run_id)
    }

    pub fn list_events(&self, limit: u32) -> Result<Vec<ActivityEvent>> {
        self.inner.db.list_events(limit)
    }

    pub fn stats(&self) -> Result<Stats> {
        self.inner.db.stats()
    }

    pub fn settings(&self) -> Settings {
        self.inner.settings()
    }

    pub fn save_settings(&self, mut s: Settings) -> Result<Settings> {
        // Pause state is changed only through set_paused / emergency_stop.
        let before = self.inner.settings();
        s.paused = before.paused;
        Self::tidy_settings(&mut s)?;
        self.inner.db.save_settings(&s)?;
        *self.inner.settings.write().unwrap_or_else(|e| e.into_inner()) = s.clone();
        self.inner.host.changed(Change::Settings);
        if s.days_off != before.days_off {
            self.reschedule_after_days_off_changed()?;
        }
        Ok(s)
    }

    fn reschedule_after_days_off_changed(&self) -> Result<()> {
        for task in self.inner.db.list_tasks()?.into_iter().filter(|t| t.enabled && t.options.skip_days_off) {
            self.inner.db.set_next_run(&task.id, self.inner.next_run(&task, Utc::now()))?;
        }
        self.inner.task_changed();
        Ok(())
    }

    fn tidy_settings(s: &mut Settings) -> Result<()> {
        if s.days_off.iter().any(|d| d.to < d.from) {
            bail!("A day off ends before it starts");
        }
        s.permissions.approved_services.retain(|n| crate::safety::valid_service_name(n.trim()));
        for n in s.permissions.approved_services.iter_mut() {
            *n = n.trim().to_string();
        }
        s.permissions.approved_services.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.inner.db.clear_history()?;
        self.inner.event(LogLevel::Info, "Execution history cleared", None);
        self.inner.host.changed(Change::Runs);
        Ok(())
    }

    pub fn preview(&self, triggers: &[Trigger], options: &TaskOptions, count: usize) -> Vec<DateTime<Utc>> {
        crate::schedule::preview(&Calendar::of(options, &self.inner.settings()), triggers, count.min(20))
    }

    /// Every run that matches the filter, as a table for Excel and similar programs.
    pub fn history_csv(&self, filter: &RunFilter) -> Result<String> {
        // Excel would run a cell that starts like a formula.
        let cell = |s: &str| {
            let guard = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { "'" } else { "" };
            format!("\"{guard}{}\"", s.replace('"', "\"\""))
        };
        let local = |t: DateTime<Utc>| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string();
        // The byte order mark makes Excel read it as UTF-8.
        let mut out =
            String::from("\u{feff}Run,Task,Started by,Started,Finished,Seconds,Result,Steps ok,Steps,Error\r\n");
        let mut f = RunFilter { limit: Some(500), offset: Some(0), ..filter.clone() };
        loop {
            let (runs, _) = self.inner.db.list_runs(&f)?;
            for r in &runs {
                out.push_str(&format!(
                    "{},{},{},{},{},{},{},{},{},{}\r\n",
                    r.id,
                    cell(&r.task_name),
                    cell(&r.source),
                    local(r.started_at),
                    r.finished_at.map(local).unwrap_or_default(),
                    r.duration_ms.map(|ms| format!("{:.1}", ms as f64 / 1000.0)).unwrap_or_default(),
                    r.status.as_str(),
                    r.steps_ok,
                    r.steps_total,
                    cell(r.error.as_deref().unwrap_or_default()),
                ));
            }
            if runs.len() < 500 {
                return Ok(out);
            }
            f.offset = f.offset.map(|o| o + 500);
        }
    }

    // ---------------------------------------------------- import / backup

    pub fn export(&self, ids: Option<&[String]>, include_settings: bool) -> Result<BackupFile> {
        let mut tasks = self.inner.db.list_tasks()?;
        if let Some(ids) = ids {
            tasks.retain(|t| ids.contains(&t.id));
        }
        // Their steps couldn't be read, so a file would carry an empty copy of them.
        let unreadable = tasks.iter().filter(|t| t.load_error.is_some()).count();
        if unreadable > 0 {
            tasks.retain(|t| t.load_error.is_none());
            self.inner.event(
                LogLevel::Warning,
                &format!("{unreadable} task(s) that this version can't read were left out of the export"),
                None,
            );
        }
        for t in tasks.iter_mut() {
            t.approved_hash = None; // approval never travels with a file
            t.approved = false;
            t.last_run_at = None;
            t.last_status = None;
            t.next_run_at = None;
        }
        Ok(BackupFile {
            app: "smart-scheduler".into(),
            version: 1,
            exported_at: Utc::now(),
            settings: if include_settings { Some(self.inner.settings()) } else { None },
            tasks,
            unreadable: Vec::new(),
        })
    }

    /// Import tasks as new, disabled and unapproved — the user reviews each one.
    pub fn import(&self, file: BackupFile) -> Result<ImportReport> {
        if file.app != "smart-scheduler" {
            bail!("This file is not a Smart Scheduler export");
        }
        let mut report = ImportReport { count: 0, skipped: file.unreadable };
        for mut t in file.tasks {
            t.id = String::new();
            t.enabled = false;
            t.approved_hash = None;
            for s in t.steps.iter_mut().chain(t.on_failure.iter_mut()) {
                s.id = String::new();
            }
            let name = t.name.clone();
            match self.save_task(t, false) {
                Ok(_) => report.count += 1,
                Err(e) => report.skipped.push(SkippedTask { name, reason: format!("{e:#}") }),
            }
        }
        self.log_skipped("Import", &report.skipped);
        self.inner.event(
            LogLevel::Info,
            &format!("Imported {} task(s) — review and approve them to enable", report.count),
            None,
        );
        Ok(report)
    }

    fn log_skipped(&self, what: &str, skipped: &[SkippedTask]) {
        for t in skipped {
            self.inner.event(LogLevel::Warning, &format!("{what} skipped \"{}\": {}", t.name, t.reason), None);
        }
    }

    /// Replace all tasks (and settings, if present) with a backup's contents. Everything is
    /// checked first and then changed in one go, so a problem leaves the current tasks alone.
    pub fn restore(&self, file: BackupFile) -> Result<ImportReport> {
        if file.app != "smart-scheduler" {
            bail!("This file is not a Smart Scheduler backup");
        }
        let current = self.inner.db.list_tasks()?;
        let mut skipped = file.unreadable;
        let mut ids = std::collections::HashSet::new();
        // Unreadable tasks can't be in any backup (export leaves them out), so keep them.
        let mut keep: Vec<String> = current.iter().filter(|t| t.load_error.is_some()).map(|t| t.id.clone()).collect();
        let mut tasks = Vec::new();
        let now = Utc::now();
        for mut t in file.tasks {
            let problem = if keep.contains(&t.id) {
                Some(
                    "The current version of this task was saved by a newer Smart Scheduler, so it was kept".to_string(),
                )
            } else {
                crate::safety::validate_task(&t).err()
            };
            if let Some(reason) = problem {
                keep.push(t.id);
                skipped.push(SkippedTask { name: t.name, reason });
                continue;
            }
            if t.id.is_empty() || !ids.insert(t.id.clone()) {
                t.id = uuid::Uuid::new_v4().to_string();
            }
            for s in t.steps.iter_mut().chain(t.on_failure.iter_mut()).filter(|s| s.id.is_empty()) {
                s.id = uuid::Uuid::new_v4().to_string();
            }
            t.approved_hash = None; // "enabled" is remembered, but it won't run until approved
            (t.last_run_at, t.last_status, t.next_run_at) = (None, None, None);
            t.updated_at = Some(now);
            tasks.push(t);
        }
        if tasks.is_empty() && !skipped.is_empty() {
            self.log_skipped("Restore", &skipped);
            bail!(
                "Nothing was restored: none of the tasks in this backup can be used. \"{}\": {}",
                skipped[0].name,
                skipped[0].reason
            );
        }
        let settings = match file.settings {
            Some(mut s) => {
                s.paused = self.inner.settings().paused;
                Self::tidy_settings(&mut s)?;
                Some(s)
            }
            None => None,
        };
        if !current.is_empty() {
            let copy = serde_json::to_string_pretty(&self.export(None, true)?)?;
            std::fs::write(self.inner.data_dir.join(BEFORE_RESTORE), copy)
                .map_err(|e| anyhow!("Nothing was changed: your current tasks couldn't be saved first ({e})"))?;
        }
        self.inner.db.replace_all(&tasks, &keep, settings.as_ref())?;
        if let Some(s) = settings {
            *self.inner.settings.write().unwrap_or_else(|e| e.into_inner()) = s;
            self.inner.host.changed(Change::Settings);
        }
        self.log_skipped("Restore", &skipped);
        self.inner.event(
            LogLevel::Warning,
            &format!(
                "Restored {} task(s) from backup — review and approve them to run. The previous ones are in {BEFORE_RESTORE} in the data folder",
                tasks.len()
            ),
            None,
        );
        self.inner.task_changed();
        Ok(ImportReport { count: tasks.len(), skipped })
    }

    /// Stop everything (app is quitting). Running runs are cancelled.
    pub fn shutdown(&self) {
        let running: Vec<i64> = self.inner.running.lock().unwrap_or_else(|e| e.into_inner()).keys().copied().collect();
        self.inner.shutdown.cancel();
        // Give runs a moment to record their cancellation.
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !running.is_empty()
            && !self.inner.running.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        self.inner.event(LogLevel::Info, "Scheduler stopped", None);
    }
}
