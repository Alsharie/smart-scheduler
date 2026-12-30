//! SQLite persistence. A single connection guarded by a mutex: every operation is
//! short, and WAL mode keeps the file consistent if the process is killed.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, Local, SecondsFormat, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::model::*;

pub struct Db {
    conn: Mutex<Connection>,
}

pub fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn parse_column<T: serde::de::DeserializeOwned + Default>(json: &str, what: &str, problems: &mut Vec<String>) -> T {
    serde_json::from_str(json).unwrap_or_else(|e| {
        problems.push(format!("{what}: {e}"));
        T::default()
    })
}

/// Tasks are read often (UI refreshes, monitors); report each unreadable one once per run of the app.
fn log_unreadable_once(id: &str, name: &str, problem: &str) {
    static LOGGED: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);
    let mut logged = LOGGED.lock().unwrap_or_else(|e| e.into_inner());
    if logged.get_or_insert_with(Default::default).insert(id.to_string()) {
        log::error!("task {id} (\"{name}\") could not be read and is kept unchanged: {problem}");
    }
}

fn parse_ts(s: Option<String>) -> Option<DateTime<Utc>> {
    s.and_then(|s| DateTime::parse_from_rfc3339(&s).ok()).map(|d| d.with_timezone(&Utc))
}

/// Deleted tasks can be brought back for this long.
pub const KEEP_DELETED_DAYS: i64 = 30;

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).with_context(|| format!("opening database {}", path.display()))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < 1 {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS tasks (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    description TEXT NOT NULL DEFAULT '',
                    enabled INTEGER NOT NULL DEFAULT 1,
                    triggers TEXT NOT NULL,
                    steps TEXT NOT NULL,
                    options TEXT NOT NULL,
                    approved_hash TEXT,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    last_run_at TEXT,
                    last_status TEXT,
                    next_run_at TEXT
                );
                CREATE TABLE IF NOT EXISTS runs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    task_id TEXT NOT NULL,
                    task_name TEXT NOT NULL,
                    source TEXT NOT NULL,
                    status TEXT NOT NULL,
                    started_at TEXT NOT NULL,
                    finished_at TEXT,
                    duration_ms INTEGER,
                    error TEXT,
                    steps_total INTEGER NOT NULL DEFAULT 0,
                    steps_ok INTEGER NOT NULL DEFAULT 0
                );
                CREATE INDEX IF NOT EXISTS idx_runs_started ON runs(started_at);
                CREATE INDEX IF NOT EXISTS idx_runs_task ON runs(task_id, started_at);
                CREATE TABLE IF NOT EXISTS run_logs (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    run_id INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
                    ts TEXT NOT NULL,
                    level TEXT NOT NULL,
                    step_index INTEGER,
                    step_name TEXT,
                    message TEXT NOT NULL,
                    output TEXT,
                    duration_ms INTEGER
                );
                CREATE INDEX IF NOT EXISTS idx_logs_run ON run_logs(run_id);
                CREATE TABLE IF NOT EXISTS events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts TEXT NOT NULL,
                    level TEXT NOT NULL,
                    message TEXT NOT NULL,
                    task_id TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_events_ts ON events(ts);
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );",
            )?;
            conn.execute_batch("PRAGMA user_version = 1")?;
        }
        if version < 2 {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE tasks ADD COLUMN on_failure TEXT NOT NULL DEFAULT '[]';
                 ALTER TABLE tasks ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
                 ALTER TABLE tasks ADD COLUMN deleted_at TEXT;
                 PRAGMA user_version = 2;
                 COMMIT;",
            )?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection itself usable.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------------------------------------------------------------- tasks

    fn row_to_task(row: &Row) -> rusqlite::Result<Task> {
        let id: String = row.get("id")?;
        let name: String = row.get("name")?;
        // A column that doesn't parse (e.g. written by a newer version) must not be
        // replaced by an empty default: the task would silently lose its steps the next
        // time it is saved. Keep it unreadable instead; the engine refuses to run or
        // overwrite it, and the stored JSON stays intact.
        let mut problems = Vec::new();
        let triggers = parse_column(&row.get::<_, String>("triggers")?, "triggers", &mut problems);
        let steps = parse_column(&row.get::<_, String>("steps")?, "steps", &mut problems);
        let on_failure = parse_column(&row.get::<_, String>("on_failure")?, "on_failure", &mut problems);
        let options = parse_column(&row.get::<_, String>("options")?, "options", &mut problems);
        let tags = parse_column(&row.get::<_, String>("tags")?, "tags", &mut problems);
        let load_error = if problems.is_empty() {
            None
        } else {
            let text = problems.join("; ");
            log_unreadable_once(&id, &name, &text);
            Some(text)
        };
        let mut task = Task {
            id,
            name,
            description: row.get("description")?,
            enabled: row.get::<_, i64>("enabled")? != 0,
            triggers,
            steps,
            on_failure,
            options,
            tags,
            approved_hash: row.get("approved_hash")?,
            created_at: parse_ts(row.get("created_at")?),
            updated_at: parse_ts(row.get("updated_at")?),
            last_run_at: parse_ts(row.get("last_run_at")?),
            last_status: row.get::<_, Option<String>>("last_status")?.map(|s| RunStatus::parse(&s)),
            next_run_at: parse_ts(row.get("next_run_at")?),
            approved: false,
            load_error,
        };
        task.approved = task.is_approved();
        Ok(task)
    }

    pub fn list_tasks(&self) -> Result<Vec<Task>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT * FROM tasks WHERE deleted_at IS NULL ORDER BY created_at")?;
        let rows = stmt.query_map([], Self::row_to_task)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>> {
        let conn = self.lock();
        Ok(conn
            .query_row("SELECT * FROM tasks WHERE id = ?1 AND deleted_at IS NULL", [id], Self::row_to_task)
            .optional()?)
    }

    /// Insert or replace the user-editable parts of a task plus engine fields.
    pub fn upsert_task(&self, t: &Task) -> Result<()> {
        Self::upsert_on(&self.lock(), t)
    }

    fn upsert_on(conn: &Connection, t: &Task) -> Result<()> {
        conn.execute(
            "INSERT INTO tasks (id, name, description, enabled, triggers, steps, options, approved_hash,
                                created_at, updated_at, last_run_at, last_status, next_run_at, on_failure, tags)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name, description = excluded.description, enabled = excluded.enabled,
                triggers = excluded.triggers, steps = excluded.steps, options = excluded.options,
                approved_hash = excluded.approved_hash, updated_at = excluded.updated_at,
                next_run_at = excluded.next_run_at, on_failure = excluded.on_failure, tags = excluded.tags,
                deleted_at = NULL",
            params![
                t.id,
                t.name,
                t.description,
                t.enabled as i64,
                serde_json::to_string(&t.triggers)?,
                serde_json::to_string(&t.steps)?,
                serde_json::to_string(&t.options)?,
                t.approved_hash,
                ts(t.created_at.unwrap_or_else(Utc::now)),
                ts(t.updated_at.unwrap_or_else(Utc::now)),
                t.last_run_at.map(ts),
                t.last_status.map(|s| s.as_str()),
                t.next_run_at.map(ts),
                serde_json::to_string(&t.on_failure)?,
                serde_json::to_string(&t.tags)?,
            ],
        )?;
        Ok(())
    }

    /// Hide a task. It can be brought back until [`Db::prune`] removes it for good.
    pub fn delete_task(&self, id: &str) -> Result<()> {
        self.lock().execute(
            "UPDATE tasks SET deleted_at = ?2, next_run_at = NULL WHERE id = ?1 AND deleted_at IS NULL",
            params![id, ts(Utc::now())],
        )?;
        Ok(())
    }

    /// Returns false when there is no such deleted task (any more).
    pub fn undelete_task(&self, id: &str) -> Result<bool> {
        let sql = "UPDATE tasks SET deleted_at = NULL WHERE id = ?1 AND deleted_at IS NOT NULL";
        Ok(self.lock().execute(sql, [id])? > 0)
    }

    /// Remove a deleted task for good.
    pub fn purge_task(&self, id: &str) -> Result<()> {
        self.lock().execute("DELETE FROM tasks WHERE id = ?1 AND deleted_at IS NOT NULL", [id])?;
        Ok(())
    }

    /// Deleted tasks that can still be brought back, newest first.
    pub fn list_deleted(&self) -> Result<Vec<DeletedTask>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, name, deleted_at FROM tasks WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, name",
        )?;
        let rows = stmt.query_map([], |r| {
            let deleted_at = parse_ts(r.get(2)?).unwrap_or_else(Utc::now);
            Ok(DeletedTask { id: r.get(0)?, name: r.get(1)?, deleted_at })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replace the current tasks (except `keep`) and the settings, or change nothing at all.
    pub fn replace_all(&self, tasks: &[Task], keep: &[String], settings: Option<&Settings>) -> Result<()> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let now = ts(Utc::now());
        let current: Vec<String> = {
            let mut stmt = tx.prepare("SELECT id FROM tasks WHERE deleted_at IS NULL")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for id in current.iter().filter(|id| !keep.contains(id)) {
            tx.execute("UPDATE tasks SET deleted_at = ?2, next_run_at = NULL WHERE id = ?1", params![id, now])?;
        }
        for t in tasks {
            Self::upsert_on(&tx, t)?;
        }
        if let Some(s) = settings {
            Self::save_settings_on(&tx, s)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_next_run(&self, id: &str, next: Option<DateTime<Utc>>) -> Result<()> {
        self.lock().execute("UPDATE tasks SET next_run_at = ?2 WHERE id = ?1", params![id, next.map(ts)])?;
        Ok(())
    }

    pub fn set_enabled(&self, id: &str, enabled: bool, next: Option<DateTime<Utc>>) -> Result<()> {
        self.lock().execute(
            "UPDATE tasks SET enabled = ?2, next_run_at = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, enabled as i64, next.map(ts), ts(Utc::now())],
        )?;
        Ok(())
    }

    pub fn set_last_run(&self, id: &str, at: DateTime<Utc>, status: RunStatus) -> Result<()> {
        self.lock().execute(
            "UPDATE tasks SET last_run_at = ?2, last_status = ?3 WHERE id = ?1",
            params![id, ts(at), status.as_str()],
        )?;
        Ok(())
    }

    // ----------------------------------------------------------------- runs

    pub fn insert_run(&self, task: &Task, source: &str, steps_total: usize) -> Result<i64> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO runs (task_id, task_name, source, status, started_at, steps_total)
             VALUES (?1, ?2, ?3, 'running', ?4, ?5)",
            params![task.id, task.name, source, ts(Utc::now()), steps_total as i64],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn finish_run(&self, run_id: i64, status: RunStatus, error: Option<&str>, steps_ok: usize) -> Result<()> {
        let conn = self.lock();
        let started: Option<String> =
            conn.query_row("SELECT started_at FROM runs WHERE id = ?1", [run_id], |r| r.get(0)).optional()?;
        let now = Utc::now();
        let duration = parse_ts(started).map(|s| (now - s).num_milliseconds());
        conn.execute(
            "UPDATE runs SET status = ?2, finished_at = ?3, duration_ms = ?4, error = ?5, steps_ok = ?6 WHERE id = ?1",
            params![run_id, status.as_str(), ts(now), duration, error, steps_ok as i64],
        )?;
        Ok(())
    }

    /// Runs left in "running" state by a crash or power loss.
    pub fn mark_interrupted_runs(&self) -> Result<usize> {
        let conn = self.lock();
        let n = conn.execute(
            "UPDATE runs SET status = 'interrupted', finished_at = ?1,
                    error = COALESCE(error, 'The app stopped before this run finished')
             WHERE status = 'running'",
            [ts(Utc::now())],
        )?;
        conn.execute("UPDATE tasks SET last_status = 'interrupted' WHERE last_status = 'running'", [])?;
        Ok(n)
    }

    fn row_to_run(row: &Row) -> rusqlite::Result<Run> {
        Ok(Run {
            id: row.get("id")?,
            task_id: row.get("task_id")?,
            task_name: row.get("task_name")?,
            source: row.get("source")?,
            status: RunStatus::parse(&row.get::<_, String>("status")?),
            started_at: parse_ts(row.get("started_at")?).unwrap_or_else(Utc::now),
            finished_at: parse_ts(row.get("finished_at")?),
            duration_ms: row.get("duration_ms")?,
            error: row.get("error")?,
            steps_total: row.get("steps_total")?,
            steps_ok: row.get("steps_ok")?,
        })
    }

    pub fn list_runs(&self, f: &RunFilter) -> Result<(Vec<Run>, i64)> {
        let mut sql = String::from(" FROM runs WHERE 1=1");
        let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
        if let Some(id) = &f.task_id {
            args.push(Box::new(id.clone()));
            sql.push_str(&format!(" AND task_id = ?{}", args.len()));
        }
        if let Some(st) = f.status {
            args.push(Box::new(st.as_str()));
            sql.push_str(&format!(" AND status = ?{}", args.len()));
        }
        if let Some(from) = f.from {
            args.push(Box::new(ts(from)));
            sql.push_str(&format!(" AND started_at >= ?{}", args.len()));
        }
        if let Some(to) = f.to {
            args.push(Box::new(ts(to)));
            sql.push_str(&format!(" AND started_at <= ?{}", args.len()));
        }
        if let Some(q) = f.search.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let like = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
            args.push(Box::new(like));
            let n = args.len();
            sql.push_str(&format!(
                " AND (task_name LIKE ?{n} ESCAPE '\\' OR error LIKE ?{n} ESCAPE '\\' OR source LIKE ?{n} ESCAPE '\\'
                   OR id IN (SELECT run_id FROM run_logs WHERE message LIKE ?{n} ESCAPE '\\' OR output LIKE ?{n} ESCAPE '\\'))"
            ));
        }
        let conn = self.lock();
        let refs: Vec<&dyn rusqlite::ToSql> = args.iter().map(|b| b.as_ref()).collect();
        let total: i64 = conn.query_row(&format!("SELECT COUNT(*){sql}"), refs.as_slice(), |r| r.get(0))?;
        let limit = f.limit.unwrap_or(50).min(500);
        let offset = f.offset.unwrap_or(0);
        let mut stmt =
            conn.prepare(&format!("SELECT *{sql} ORDER BY started_at DESC, id DESC LIMIT {limit} OFFSET {offset}"))?;
        let rows = stmt.query_map(refs.as_slice(), Self::row_to_run)?;
        Ok((rows.collect::<rusqlite::Result<_>>()?, total))
    }

    pub fn get_run(&self, id: i64) -> Result<Option<Run>> {
        Ok(self.lock().query_row("SELECT * FROM runs WHERE id = ?1", [id], Self::row_to_run).optional()?)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_log(
        &self,
        run_id: i64,
        level: LogLevel,
        step_index: Option<usize>,
        step_name: Option<&str>,
        message: &str,
        output: Option<&str>,
        duration_ms: Option<i64>,
    ) -> Result<()> {
        self.lock().execute(
            "INSERT INTO run_logs (run_id, ts, level, step_index, step_name, message, output, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run_id,
                ts(Utc::now()),
                level.as_str(),
                step_index.map(|i| i as i64),
                step_name,
                message,
                output,
                duration_ms
            ],
        )?;
        Ok(())
    }

    pub fn run_logs(&self, run_id: i64) -> Result<Vec<RunLog>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT * FROM run_logs WHERE run_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([run_id], |row| {
            Ok(RunLog {
                id: row.get("id")?,
                run_id: row.get("run_id")?,
                ts: parse_ts(row.get("ts")?).unwrap_or_else(Utc::now),
                level: LogLevel::parse(&row.get::<_, String>("level")?),
                step_index: row.get("step_index")?,
                step_name: row.get("step_name")?,
                message: row.get("message")?,
                output: row.get("output")?,
                duration_ms: row.get("duration_ms")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // --------------------------------------------------------------- events

    pub fn add_event(&self, level: LogLevel, message: &str, task_id: Option<&str>) -> Result<()> {
        self.lock().execute(
            "INSERT INTO events (ts, level, message, task_id) VALUES (?1, ?2, ?3, ?4)",
            params![ts(Utc::now()), level.as_str(), message, task_id],
        )?;
        Ok(())
    }

    pub fn list_events(&self, limit: u32) -> Result<Vec<ActivityEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare("SELECT * FROM events ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map([limit.min(500)], |row| {
            Ok(ActivityEvent {
                id: row.get("id")?,
                ts: parse_ts(row.get("ts")?).unwrap_or_else(Utc::now),
                level: LogLevel::parse(&row.get::<_, String>("level")?),
                message: row.get("message")?,
                task_id: row.get("task_id")?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ------------------------------------------------------------- settings

    pub fn load_settings(&self) -> Result<Settings> {
        let conn = self.lock();
        let raw: Option<String> =
            conn.query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        Self::save_settings_on(&self.lock(), s)
    }

    fn save_settings_on(conn: &Connection, s: &Settings) -> Result<()> {
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    pub fn get_value(&self, key: &str) -> Result<Option<String>> {
        Ok(self.lock().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_value(&self, key: &str, value: &str) -> Result<()> {
        self.lock().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    // ----------------------------------------------------- stats & cleanup

    pub fn stats(&self) -> Result<Stats> {
        let conn = self.lock();
        let tasks: Vec<(bool, Option<String>, String, String)> = {
            let mut stmt =
                conn.prepare("SELECT enabled, approved_hash, steps, on_failure FROM tasks WHERE deleted_at IS NULL")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)? != 0, r.get(1)?, r.get(2)?, r.get(3)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let needs_approval = tasks
            .iter()
            .filter(|(_, hash, steps, on_failure)| {
                let read = |json: &str| -> Vec<Step> { serde_json::from_str(json).unwrap_or_default() };
                hash.as_deref() != Some(crate::safety::task_hash(&read(steps), &read(on_failure)).as_str())
            })
            .count() as i64;

        let today_start = Local::now().date_naive().and_hms_opt(0, 0, 0).unwrap();
        let today_start = Local.from_local_datetime(&today_start).earliest().unwrap_or_else(Local::now);
        let today_utc = ts(today_start.with_timezone(&Utc));
        let (runs_today, failed_today): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(status IN ('failed','interrupted')), 0) FROM runs WHERE started_at >= ?1",
            [&today_utc],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let week_start = today_start - Duration::days(6);
        let since = ts(week_start.with_timezone(&Utc));
        let (done, ok, avg): (i64, i64, Option<f64>) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(status IN ('success','partial')), 0), AVG(duration_ms)
             FROM runs WHERE started_at >= ?1 AND status NOT IN ('running','cancelled')",
            [&since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        let mut activity: Vec<DayActivity> = (0..7)
            .map(|i| DayActivity {
                date: (week_start + Duration::days(i)).format("%Y-%m-%d").to_string(),
                success: 0,
                failed: 0,
            })
            .collect();
        {
            let mut stmt = conn.prepare("SELECT started_at, status FROM runs WHERE started_at >= ?1")?;
            let rows = stmt.query_map([&since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (started, status) = row?;
                if let Some(t) = parse_ts(Some(started)) {
                    let day = t.with_timezone(&Local).format("%Y-%m-%d").to_string();
                    if let Some(slot) = activity.iter_mut().find(|a| a.date == day) {
                        match status.as_str() {
                            "success" | "partial" => slot.success += 1,
                            "failed" | "interrupted" => slot.failed += 1,
                            _ => {}
                        }
                    }
                }
            }
        }

        Ok(Stats {
            total_tasks: tasks.len() as i64,
            enabled_tasks: tasks.iter().filter(|t| t.0).count() as i64,
            needs_approval,
            runs_today,
            failed_today,
            success_rate_7d: if done > 0 { Some(ok as f64 / done as f64) } else { None },
            avg_duration_ms_7d: avg,
            activity,
        })
    }

    /// Delete runs, logs and activity older than `days`. Returns runs removed.
    pub fn prune(&self, days: u32) -> Result<usize> {
        let gone = ts(Utc::now() - Duration::days(KEEP_DELETED_DAYS));
        self.lock().execute("DELETE FROM tasks WHERE deleted_at < ?1", [&gone])?;
        if days == 0 {
            return Ok(0);
        }
        let cutoff = ts(Utc::now() - Duration::days(days as i64));
        let conn = self.lock();
        let n = conn.execute("DELETE FROM runs WHERE started_at < ?1 AND status != 'running'", [&cutoff])?;
        conn.execute("DELETE FROM events WHERE ts < ?1", [&cutoff])?;
        Ok(n)
    }

    pub fn clear_history(&self) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM runs WHERE status != 'running'", [])?;
        conn.execute("DELETE FROM events", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Task {
        Task { id: "t1".into(), name: "Sample".into(), enabled: true, ..Default::default() }
    }

    #[test]
    fn upgrades_an_older_database_and_undoes_deletes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        // As version 1 left it: no on_failure, tags or deleted_at.
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE tasks (id TEXT PRIMARY KEY, name TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1, triggers TEXT NOT NULL, steps TEXT NOT NULL, options TEXT NOT NULL,
                approved_hash TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, last_run_at TEXT,
                last_status TEXT, next_run_at TEXT);
             INSERT INTO tasks (id, name, triggers, steps, options, created_at, updated_at) VALUES
                ('a', 'Old', '[{\"type\":\"weekly\",\"days\":[1],\"time\":\"09:00:00\"}]', '[]', '{}', '', '');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        drop(conn);
        let db = Db::open(&path).unwrap();
        let old = db.get_task("a").unwrap().unwrap();
        assert_eq!(old.load_error, None);
        assert!(matches!(old.triggers[0], Trigger::Weekly { every: 1, starts_on: None, .. }));

        db.delete_task("a").unwrap();
        assert!(db.list_tasks().unwrap().is_empty() && db.get_task("a").unwrap().is_none());
        assert_eq!(db.list_deleted().unwrap()[0].name, "Old");
        assert!(db.undelete_task("a").unwrap());
        assert_eq!(db.get_task("a").unwrap().unwrap(), old);
        assert!(!db.undelete_task("a").unwrap());
        // Opening it again doesn't upgrade twice.
        drop(db);
        assert_eq!(Db::open(&path).unwrap().list_tasks().unwrap().len(), 1);
    }

    #[test]
    fn task_roundtrip_and_runs() {
        let db = Db::open_in_memory().unwrap();
        db.upsert_task(&sample()).unwrap();
        let t = db.get_task("t1").unwrap().unwrap();
        assert_eq!(t.name, "Sample");

        let run = db.insert_run(&t, "manual", 2).unwrap();
        db.add_log(run, LogLevel::Info, Some(0), Some("step"), "hello world", None, Some(5)).unwrap();
        let (runs, total) = db.list_runs(&RunFilter { search: Some("hello".into()), ..Default::default() }).unwrap();
        assert_eq!((runs.len(), total), (1, 1));
        assert_eq!(runs[0].status, RunStatus::Running);

        assert_eq!(db.mark_interrupted_runs().unwrap(), 1);
        let r = db.get_run(run).unwrap().unwrap();
        assert_eq!(r.status, RunStatus::Interrupted);

        let stats = db.stats().unwrap();
        assert_eq!(stats.total_tasks, 1);
        assert_eq!(stats.runs_today, 1);
        assert_eq!(stats.activity.len(), 7);
    }
}
