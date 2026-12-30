//! Executes a task's steps: conditions, permissions, retries, cancellation and
//! detailed per-step logging.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{anyhow, Context};
use tokio_util::sync::CancellationToken;

use crate::engine::Inner;
use crate::model::*;
use crate::vars::{expand, RunContext, StepVars};

const MAX_OUTPUT: usize = 32 * 1024;
/// Longest text taken from a control in another app, in characters.
pub(crate) const MAX_CONTROL_TEXT: usize = 8 * 1024;
const MAX_NESTING: usize = 5;

#[derive(Debug, Default)]
pub struct ActionOutput {
    pub message: String,
    pub output: Option<String>,
    /// The step's result for later steps (`{{stepN.output}}`); defaults to `message`.
    pub value: Option<String>,
    pub status: Option<u16>,
    pub exit_code: Option<i32>,
}

impl ActionOutput {
    fn msg(m: impl Into<String>) -> Self {
        Self { message: m.into(), ..Default::default() }
    }
}

#[derive(Debug, Default)]
pub struct ActionFailure {
    pub message: String,
    pub output: Option<String>,
    pub cancelled: bool,
    pub value: Option<String>,
    pub status: Option<u16>,
    pub exit_code: Option<i32>,
}

impl ActionFailure {
    fn cancelled() -> Self {
        Self { message: "Cancelled".into(), cancelled: true, ..Default::default() }
    }
}

impl<E: Into<anyhow::Error>> From<E> for ActionFailure {
    fn from(e: E) -> Self {
        let e: anyhow::Error = e.into();
        Self { message: format!("{e:#}"), ..Default::default() }
    }
}

type ActionResult = Result<ActionOutput, ActionFailure>;

#[derive(Debug, Default)]
pub struct StepsOutcome {
    pub ok: usize,
    pub soft_failures: usize,
    pub fatal: Option<String>,
    pub cancelled: bool,
}

pub struct Exec<'a> {
    pub inner: &'a Inner,
    pub run_id: i64,
    pub cancel: CancellationToken,
    pub ctx: RunContext,
    pub options: TaskOptions,
    pub stack: Vec<String>,
    /// Log prefix of the step list being executed (e.g. "Then › "); blocks build
    /// their children's prefixes from it.
    pub list_prefix: String,
}

impl Exec<'_> {
    fn log(
        &self,
        level: LogLevel,
        idx: Option<usize>,
        name: Option<&str>,
        msg: &str,
        output: Option<&str>,
        dur: Option<i64>,
    ) {
        if let Err(e) = self.inner.db.add_log(self.run_id, level, idx, name, msg, output, dur) {
            log::error!("failed to write run log: {e:#}");
        }
    }

    /// Make a step's result available to later steps.
    fn record(&mut self, idx: Option<usize>, vars: StepVars) {
        if let Some(i) = idx {
            self.ctx.steps.insert(i + 1, vars.clone());
        }
        self.ctx.prev = Some(vars);
    }

    fn set_current_step(&self, name: Option<String>) {
        self.inner.set_current_step(self.run_id, name);
    }

    /// Run a list of steps. Boxed so `RunTask` can recurse into another task.
    pub fn run_steps<'b>(
        &'b mut self,
        steps: &'b [Step],
        prefix: &'b str,
    ) -> Pin<Box<dyn Future<Output = StepsOutcome> + Send + 'b>> {
        Box::pin(async move {
            let mut out = StepsOutcome::default();
            let mut prev_ok = true;
            for (i, step) in steps.iter().enumerate() {
                if self.cancel.is_cancelled() {
                    out.cancelled = true;
                    return out;
                }
                let label = if step.name.trim().is_empty() { step.action.describe() } else { step.name.clone() };
                let name = format!("{prefix}{label}");
                let idx = if prefix.is_empty() { Some(i) } else { None };

                if !step.enabled {
                    self.log(LogLevel::Info, idx, Some(&name), "Skipped (step disabled)", None, None);
                    continue;
                }
                if let Some(cond) = &step.condition {
                    let (pass, why) = crate::conditions::evaluate(cond, prev_ok, &self.ctx).await;
                    if !pass {
                        self.log(
                            LogLevel::Info,
                            idx,
                            Some(&name),
                            &format!("Skipped: condition not met ({why})"),
                            None,
                            None,
                        );
                        continue;
                    }
                }

                self.set_current_step(Some(name.clone()));
                self.list_prefix = prefix.to_string();
                let perms = self.inner.settings().permissions;
                let mut kind = step.action.permission();
                if perms.allows(kind) && step.action.may_start_app() {
                    kind = PermissionKind::Apps;
                }
                let result = if !perms.allows(kind) {
                    Err((
                        ActionFailure {
                            message: format!(
                                "Blocked: \"{}\" permission is turned off in Settings → Permissions",
                                permission_label(kind)
                            ),
                            ..Default::default()
                        },
                        0,
                    ))
                } else {
                    self.run_with_retries(step, &name, idx).await
                };

                match result {
                    Ok((o, ms)) => {
                        self.log(LogLevel::Success, idx, Some(&name), &o.message, o.output.as_deref(), Some(ms));
                        let vars = StepVars {
                            output: o.value.unwrap_or(o.message),
                            status: o.status,
                            exit_code: o.exit_code,
                            ok: true,
                        };
                        self.record(idx, vars);
                        out.ok += 1;
                        prev_ok = true;
                    }
                    Err((f, ms)) => {
                        let vars = StepVars {
                            output: f.value.clone().or_else(|| f.output.clone()).unwrap_or_else(|| f.message.clone()),
                            status: f.status,
                            exit_code: f.exit_code,
                            ok: false,
                        };
                        self.record(idx, vars);
                        if f.cancelled || self.cancel.is_cancelled() {
                            self.log(LogLevel::Warning, idx, Some(&name), "Cancelled", f.output.as_deref(), Some(ms));
                            out.cancelled = true;
                            return out;
                        }
                        prev_ok = false;
                        if step.continue_on_error {
                            self.log(
                                LogLevel::Warning,
                                idx,
                                Some(&name),
                                &format!("{} (continuing)", f.message),
                                f.output.as_deref(),
                                Some(ms),
                            );
                            out.soft_failures += 1;
                        } else {
                            self.log(LogLevel::Error, idx, Some(&name), &f.message, f.output.as_deref(), Some(ms));
                            out.fatal = Some(format!("{name}: {}", f.message));
                            return out;
                        }
                    }
                }
            }
            self.set_current_step(None);
            out
        })
    }

    async fn run_with_retries(
        &mut self,
        step: &Step,
        name: &str,
        idx: Option<usize>,
    ) -> Result<(ActionOutput, i64), (ActionFailure, i64)> {
        let attempts = if step.action.is_retryable() { self.options.retry_count + 1 } else { 1 };
        let mut attempt = 1;
        loop {
            let started = Instant::now();
            let res = self.execute(&step.action).await;
            let ms = started.elapsed().as_millis() as i64;
            match res {
                Ok(o) => return Ok((o, ms)),
                Err(f) if f.cancelled || attempt >= attempts || self.cancel.is_cancelled() => return Err((f, ms)),
                Err(f) => {
                    let delay = self.options.retry_delay_secs.max(1);
                    self.log(
                        LogLevel::Warning,
                        idx,
                        Some(name),
                        &format!("Attempt {attempt}/{attempts} failed: {} — retrying in {delay}s", f.message),
                        f.output.as_deref(),
                        Some(ms),
                    );
                    if !sleep_or_cancel(&self.cancel, Duration::from_secs(delay as u64)).await {
                        return Err((ActionFailure::cancelled(), ms));
                    }
                    attempt += 1;
                }
            }
        }
    }

    fn path(&self, raw: &str) -> Result<PathBuf, ActionFailure> {
        let expanded = crate::platform::expand_env(&expand(raw.trim(), &self.ctx));
        let p = PathBuf::from(expanded.trim_matches('"'));
        if !p.is_absolute() {
            return Err(anyhow!("\"{}\" must be a full path (e.g. C:\\Folder\\file.txt)", p.display()).into());
        }
        Ok(crate::safety::normalize(&p))
    }

    fn text(&self, raw: &str) -> String {
        expand(raw, &self.ctx)
    }

    async fn execute(&mut self, action: &Action) -> ActionResult {
        match action {
            Action::OpenApp { path, args, working_dir } => {
                let (p, a, w) = (self.text(path), self.text(args), self.text(working_dir));
                let msg = tokio::task::spawn_blocking(move || crate::platform::open_app(&p, &a, &w)).await??;
                Ok(ActionOutput::msg(msg))
            }
            Action::CloseApp { process, force } => {
                let (p, f) = (self.text(process), *force);
                if !crate::safety::valid_process_name(&p) {
                    return Err(anyhow!("Invalid process name: {p}").into());
                }
                let msg = tokio::task::spawn_blocking(move || crate::platform::close_app(&p, f)).await??;
                Ok(ActionOutput::msg(msg))
            }
            Action::OpenUrl { url } => {
                let u = self.text(url);
                let parsed = url::Url::parse(&u).map_err(|_| anyhow!("Invalid URL: {u}"))?;
                if !crate::safety::ALLOWED_URL_SCHEMES.contains(&parsed.scheme()) {
                    return Err(anyhow!("URL scheme {} is not allowed", parsed.scheme()).into());
                }
                open::that_detached(parsed.as_str()).context("opening the default browser")?;
                Ok(ActionOutput::msg(format!("Opened {parsed}")))
            }
            Action::RunCommand { command, shell, working_dir, timeout_secs } => {
                // Dynamic values reach the shell as environment variables, never as code.
                let (text, var_env) = crate::vars::expand_for_shell(command, &self.ctx, *shell);
                let mut cmd = crate::platform::shell_command(*shell, &text)?;
                for (k, v) in var_env {
                    cmd.env(k, v);
                }
                let label = format!("{} command", crate::platform::shell_label(*shell));
                self.run_process(cmd, working_dir, *timeout_secs, &label).await
            }
            Action::RunScript { path, args, interpreter, working_dir, timeout_secs } => {
                let p = self.path(path)?;
                let bypass = self.inner.settings().permissions.powershell_bypass;
                let cmd = crate::platform::script_command(
                    *interpreter,
                    &p.to_string_lossy(),
                    &crate::vars::expand_static(args, &self.ctx),
                    bypass,
                )?;
                let wd = if working_dir.trim().is_empty() {
                    p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default()
                } else {
                    working_dir.clone()
                };
                self.run_process(cmd, &wd, *timeout_secs, "Script").await
            }
            Action::CreateFile { path, content, overwrite } => {
                let p = self.path(path)?;
                if p.exists() {
                    if !overwrite {
                        return Err(anyhow!("{} already exists (enable Overwrite to replace it)", p.display()).into());
                    }
                    self.check_target(&p)?;
                }
                if let Some(parent) = p.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .with_context(|| format!("creating {}", parent.display()))?;
                }
                tokio::fs::write(&p, self.text(content)).await.with_context(|| format!("writing {}", p.display()))?;
                Ok(ActionOutput::msg(format!("Created {}", p.display())))
            }
            Action::CreateFolder { path } => {
                let p = self.path(path)?;
                let existed = p.is_dir();
                tokio::fs::create_dir_all(&p).await.with_context(|| format!("creating {}", p.display()))?;
                Ok(ActionOutput::msg(if existed {
                    format!("{} already exists", p.display())
                } else {
                    format!("Created {}", p.display())
                }))
            }
            Action::CopyPath { source, destination, overwrite } => {
                self.copy_or_move(source, destination, *overwrite, false).await
            }
            Action::MovePath { source, destination, overwrite } => {
                self.copy_or_move(source, destination, *overwrite, true).await
            }
            Action::RenamePath { path, new_name } => {
                let p = self.path(path)?;
                let new_name = self.text(new_name);
                if new_name.contains(['/', '\\']) {
                    return Err(anyhow!("New name must not contain a folder").into());
                }
                if !p.exists() {
                    return Err(anyhow!("{} not found", p.display()).into());
                }
                self.check_target(&p)?;
                let target = p.with_file_name(&new_name);
                if target.exists() {
                    return Err(anyhow!("{} already exists", target.display()).into());
                }
                tokio::fs::rename(&p, &target).await.with_context(|| format!("renaming {}", p.display()))?;
                Ok(ActionOutput::msg(format!("Renamed to {}", target.display())))
            }
            Action::DeletePath { path, recursive, permanent, older_than_days } => {
                self.delete(path, *recursive, *permanent, *older_than_days).await
            }
            Action::Notify { title, message } => {
                let (t, m) = (self.text(title), self.text(message));
                self.inner.host.notify(&t, &m);
                Ok(ActionOutput::msg(format!("Notification shown: {t}")))
            }
            Action::PlaySound { path } => {
                let p = if path.trim().is_empty() { None } else { Some(self.path(path)?) };
                let msg = crate::sound::play(p, self.cancel.clone()).await?;
                Ok(ActionOutput::msg(msg))
            }
            Action::RunTask { task_id } => self.run_nested(task_id).await,
            Action::Service { name, operation } => {
                let perms = self.inner.settings().permissions;
                if !perms.approved_services.iter().any(|s| s.eq_ignore_ascii_case(name)) {
                    return Err(anyhow!(
                        "Service \"{name}\" is not on the approved list (Settings → Permissions → Approved services)"
                    )
                    .into());
                }
                let msg = crate::platform::control_service(name, *operation).await?;
                Ok(ActionOutput::msg(msg))
            }
            Action::System { op } => {
                let op = self.resolve_system(op)?;
                match crate::system_actions::run(&op, self.cancel.clone()).await {
                    Ok(msg) => Ok(ActionOutput::msg(msg)),
                    Err(_) if self.cancel.is_cancelled() => Err(ActionFailure::cancelled()),
                    Err(e) => Err(e.into()),
                }
            }
            Action::HttpRequest { method, url, headers, body, timeout_secs, fail_on_error_status, save_to } => {
                self.http_request(*method, url, headers, body, *timeout_secs, *fail_on_error_status, save_to).await
            }
            Action::Ask { title, message, choices, input, default_answer, timeout_secs } => {
                self.ask(title, message, choices, *input, default_answer, *timeout_secs).await
            }
            Action::If { when, then_steps, else_steps } => {
                let base = self.list_prefix.clone();
                let prev_ok = self.ctx.prev.as_ref().is_none_or(|p| p.ok);
                let (pass, why) = crate::conditions::evaluate(when, prev_ok, &self.ctx).await;
                let (branch, label) = if pass { (then_steps, "Then") } else { (else_steps, "Otherwise") };
                let head = format!("{why}? {}", if pass { "Yes" } else { "No" });
                if branch.is_empty() {
                    return Ok(ActionOutput {
                        message: format!("{head}, nothing to do"),
                        value: Some(String::new()),
                        ..Default::default()
                    });
                }
                let outcome = self.run_steps(branch, &format!("{base}{label} › ")).await;
                self.block_result(outcome, format!("{head}, so the \"{label}\" steps ran"))
            }
            Action::ForEach { source, steps, max_items } => self.for_each(source, steps, *max_items).await,
            Action::Zip { source, destination, overwrite } => self.zip(source, destination, *overwrite).await,
            Action::Unzip { archive, destination, overwrite } => {
                let a = self.path(archive)?;
                if !a.is_file() {
                    return Err(anyhow!("{} not found", a.display()).into());
                }
                let d = self.path(destination)?;
                if *overwrite && d.exists() {
                    self.check_target(&d)?;
                }
                let (token, a2, d2, ow) = (self.cancel.clone(), a.clone(), d.clone(), *overwrite);
                match tokio::task::spawn_blocking(move || crate::archive::unzip(&a2, &d2, ow, &token)).await? {
                    Ok(s) => {
                        let skipped =
                            if s.skipped > 0 { format!(", skipped {} existing", s.skipped) } else { String::new() };
                        Ok(ActionOutput {
                            message: format!(
                                "Extracted {} file(s) ({}) to {}{skipped}",
                                s.files,
                                crate::archive::human_bytes(s.bytes),
                                d.display()
                            ),
                            value: Some(d.to_string_lossy().to_string()),
                            ..Default::default()
                        })
                    }
                    Err(_) if self.cancel.is_cancelled() => Err(ActionFailure::cancelled()),
                    Err(e) => Err(e.into()),
                }
            }
            Action::ShowApp { window, launch } => {
                let (w, l) = (crate::vars::expand_window(window, &self.ctx), self.text(launch));
                self.desktop(move |cancel| crate::platform::ui::show_app(&w, &l, cancel).map(ActionOutput::msg)).await
            }
            Action::UseControl { window, launch, control, op, text, timeout_secs } => {
                let w = crate::vars::expand_window(window, &self.ctx);
                let c = crate::vars::expand_control(control, &self.ctx);
                let launch = self.text(launch);
                let (op, text, wait) = (*op, self.text(text), Duration::from_secs(*timeout_secs as u64));
                self.desktop(move |cancel| {
                    let (message, value) = crate::platform::ui::use_control(&w, &launch, &c, op, &text, wait, cancel)?;
                    Ok(ActionOutput { message, value, ..Default::default() })
                })
                .await
            }
            Action::Mouse { op, x, y, window } => {
                let (op, x, y, w) = (*op, *x, *y, crate::vars::expand_window(window, &self.ctx));
                self.desktop(move |cancel| crate::platform::ui::mouse(op, x, y, &w, cancel).map(ActionOutput::msg))
                    .await
            }
            Action::Keyboard { op, value, window } => {
                let (op, v, w) = (*op, self.text(value), crate::vars::expand_window(window, &self.ctx));
                self.desktop(move |cancel| crate::platform::ui::keyboard(op, &v, &w, cancel).map(ActionOutput::msg))
                    .await
            }
            Action::Wait { seconds } => {
                if sleep_or_cancel(&self.cancel, Duration::from_secs(*seconds as u64)).await {
                    Ok(ActionOutput::msg(format!("Waited {seconds}s")))
                } else {
                    Err(ActionFailure::cancelled())
                }
            }
        }
    }

    /// Run a step that drives other apps, on a blocking thread. One at a time: two
    /// tasks sharing the mouse, keyboard and front window would garble each other.
    async fn desktop(
        &self,
        f: impl FnOnce(&CancellationToken) -> anyhow::Result<ActionOutput> + Send + 'static,
    ) -> ActionResult {
        static DESKTOP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _turn = tokio::select! {
            guard = DESKTOP.lock() => guard,
            _ = self.cancel.cancelled() => return Err(ActionFailure::cancelled()),
        };
        let cancel = self.cancel.clone();
        match tokio::task::spawn_blocking(move || f(&cancel)).await? {
            Ok(o) => Ok(o),
            Err(_) if self.cancel.is_cancelled() => Err(ActionFailure::cancelled()),
            Err(e) => Err(e.into()),
        }
    }

    /// Turn a block's inner outcome into this step's result. The block's output
    /// is the result of the last step that ran inside it.
    fn block_result(&self, outcome: StepsOutcome, message: String) -> ActionResult {
        if outcome.cancelled {
            return Err(ActionFailure::cancelled());
        }
        let last = self.ctx.prev.clone().unwrap_or_default();
        if let Some(e) = outcome.fatal {
            return Err(ActionFailure {
                message: e,
                value: Some(last.output),
                status: last.status,
                exit_code: last.exit_code,
                ..Default::default()
            });
        }
        let soft =
            if outcome.soft_failures > 0 { format!(" ({} with errors)", outcome.soft_failures) } else { String::new() };
        Ok(ActionOutput {
            message: format!("{message}{soft}"),
            output: None,
            value: Some(last.output),
            status: last.status,
            exit_code: last.exit_code,
        })
    }

    async fn for_each(&mut self, source: &LoopSource, steps: &[Step], max_items: u32) -> ActionResult {
        let base = self.list_prefix.clone();
        let limit = max_items.max(1) as usize;
        let items: Vec<String> = match source {
            LoopSource::Files { folder, pattern, recursive, include_folders } => {
                let dir = self.path(folder)?;
                if !dir.is_dir() {
                    return Err(anyhow!("Folder not found: {}", dir.display()).into());
                }
                let pats = pattern
                    .split([';', ','])
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(|p| glob::Pattern::new(p).map_err(|_| anyhow!("Invalid file pattern \"{p}\"")))
                    .collect::<anyhow::Result<Vec<_>>>()?;
                let (rec, folders) = (*recursive, *include_folders);
                tokio::task::spawn_blocking(move || list_files(&dir, &pats, rec, folders, limit + 1)).await??
            }
            LoopSource::Lines { text } => {
                self.text(text).lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect()
            }
        };
        if items.len() > limit {
            return Err(anyhow!(
                "Found more than {limit} items, which is over this step's limit. Raise the limit if that's expected."
            )
            .into());
        }
        if items.is_empty() {
            return Ok(ActionOutput {
                message: "No matching items, nothing to do".into(),
                value: Some(String::new()),
                ..Default::default()
            });
        }

        let saved = (self.ctx.item.take(), self.ctx.item_index);
        let total = items.len();
        let mut done = 0;
        let mut soft = 0;
        let mut failure: Option<String> = None;
        let mut cancelled = false;
        for (i, item) in items.iter().enumerate() {
            if self.cancel.is_cancelled() {
                cancelled = true;
                break;
            }
            self.ctx.item = Some(item.clone());
            self.ctx.item_index = i + 1;
            let short = item_label(item);
            let outcome = self.run_steps(steps, &format!("{base}{}/{total} {short} › ", i + 1)).await;
            if outcome.cancelled {
                cancelled = true;
                break;
            }
            soft += outcome.soft_failures;
            if let Some(e) = outcome.fatal {
                failure = Some(format!("Item {} of {total} ({short}): {e}", i + 1));
                break;
            }
            done += 1;
        }
        (self.ctx.item, self.ctx.item_index) = saved;
        if cancelled {
            return Err(ActionFailure::cancelled());
        }
        let list = items[..done].join("\n");
        if let Some(message) = failure {
            return Err(ActionFailure { message, value: Some(list), ..Default::default() });
        }
        let soft_text = if soft > 0 { format!(" ({soft} step(s) with errors)") } else { String::new() };
        Ok(ActionOutput {
            message: format!("Repeated for {done} item(s){soft_text}"),
            output: Some(truncate(&list, MAX_OUTPUT)),
            value: Some(list),
            ..Default::default()
        })
    }

    async fn zip(&self, source: &str, destination: &str, overwrite: bool) -> ActionResult {
        let sources = self.expand_sources(source)?;
        if sources.is_empty() {
            return Ok(ActionOutput::msg("Nothing matched, so no archive was created"));
        }
        let mut dest = self.path(destination)?;
        if dest.is_dir() || destination.trim_end().ends_with(['\\', '/']) {
            let stem = if sources.len() == 1 {
                sources[0].file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "archive".into())
            } else {
                "archive".into()
            };
            dest = dest.join(format!("{stem}.zip"));
        } else if dest.extension().is_none() {
            dest.set_extension("zip");
        }
        if dest.exists() {
            if !overwrite {
                return Err(anyhow!("{} already exists (enable Replace to overwrite it)", dest.display()).into());
            }
            self.check_target(&dest)?;
        }
        if let Some(parent) = dest.parent() {
            tokio::fs::create_dir_all(parent).await.with_context(|| format!("creating {}", parent.display()))?;
        }
        let (token, d2) = (self.cancel.clone(), dest.clone());
        match tokio::task::spawn_blocking(move || crate::archive::zip(&sources, &d2, &token)).await? {
            Ok(s) => Ok(ActionOutput {
                message: format!(
                    "Zipped {} file(s), {} → {}, into {}",
                    s.files,
                    crate::archive::human_bytes(s.bytes_in),
                    crate::archive::human_bytes(s.bytes_out),
                    dest.display()
                ),
                value: Some(dest.to_string_lossy().to_string()),
                ..Default::default()
            }),
            Err(_) if self.cancel.is_cancelled() => Err(ActionFailure::cancelled()),
            Err(e) => Err(e.into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn ask(
        &self,
        title: &str,
        message: &str,
        choices: &[String],
        input: bool,
        default_answer: &str,
        timeout_secs: u32,
    ) -> ActionResult {
        let req = PromptRequest {
            id: uuid::Uuid::new_v4().to_string(),
            run_id: self.run_id,
            task_name: self.ctx.task_name.clone(),
            title: self.text(title),
            message: self.text(message),
            choices: choices.iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect(),
            input,
            default_answer: default_answer.to_string(),
            timeout_secs,
            created_at: chrono::Utc::now(),
        };
        let (tx, rx) = tokio::sync::oneshot::channel::<Option<String>>();
        let id = req.id.clone();
        self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).insert(id.clone(), (req.clone(), tx));
        if !self.inner.host.show_prompt(&req) {
            self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            return Err(anyhow!("Couldn't show the question: asking needs the Smart Scheduler desktop app").into());
        }
        enum Outcome {
            Answer(String),
            Dismissed,
            TimedOut,
            Cancelled,
        }
        let wait = if timeout_secs == 0 {
            Duration::from_secs(60 * 60 * 24 * 30)
        } else {
            Duration::from_secs(timeout_secs as u64)
        };
        let outcome = tokio::select! {
            r = rx => match r { Ok(Some(a)) => Outcome::Answer(a), _ => Outcome::Dismissed },
            _ = self.cancel.cancelled() => Outcome::Cancelled,
            _ = tokio::time::sleep(wait) => Outcome::TimedOut,
        };
        self.inner.prompts.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        self.inner.host.close_prompt(&id);
        match outcome {
            Outcome::Answer(a) => {
                Ok(ActionOutput { message: format!("Answered \"{a}\""), value: Some(a), ..Default::default() })
            }
            Outcome::Dismissed => Err(anyhow!("The question was closed without an answer").into()),
            Outcome::Cancelled => Err(ActionFailure::cancelled()),
            Outcome::TimedOut if !default_answer.is_empty() => Ok(ActionOutput {
                message: format!("No answer after {timeout_secs}s, so \"{default_answer}\" was used"),
                value: Some(default_answer.to_string()),
                ..Default::default()
            }),
            Outcome::TimedOut => Err(anyhow!("No answer after {timeout_secs}s").into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn http_request(
        &self,
        method: HttpMethod,
        url: &str,
        headers: &str,
        body: &str,
        timeout_secs: u32,
        fail_on_error_status: bool,
        save_to: &str,
    ) -> ActionResult {
        let secrets = crate::secrets::all(&self.inner.db);
        let secret_values: Vec<(String, String)> = secrets.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let x = |s: &str| crate::vars::expand_with_secrets(s, &self.ctx, &secrets);

        let url_text = x(url.trim());
        let parsed =
            url::Url::parse(&url_text).map_err(|_| anyhow!("Invalid URL: {}", redact(&url_text, &secret_values)))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(anyhow!("Only http and https addresses can be requested").into());
        }
        let shown_url = redact(parsed.as_str(), &secret_values);

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.clamp(1, 3600) as u64))
            .user_agent(concat!("SmartScheduler/", env!("CARGO_PKG_VERSION")))
            .build()
            .context("creating HTTP client")?;
        let m = reqwest::Method::from_bytes(method.as_str().as_bytes()).expect("valid method");
        let mut req = client.request(m, parsed);
        let mut has_content_type = false;
        for line in headers.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (name, value) = line
                .split_once(':')
                .ok_or_else(|| anyhow!("Header lines must look like \"Name: value\" (got \"{line}\")"))?;
            has_content_type |= name.trim().eq_ignore_ascii_case("content-type");
            req = req.header(name.trim(), x(value.trim()));
        }
        let body_text = x(body);
        if !body_text.is_empty() && !matches!(method, HttpMethod::Get | HttpMethod::Head) {
            let t = body_text.trim_start();
            if !has_content_type && (t.starts_with('{') || t.starts_with('[')) {
                req = req.header("Content-Type", "application/json");
            }
            req = req.body(body_text);
        }

        let started = Instant::now();
        let resp = tokio::select! {
            r = req.send() => r.map_err(|e| anyhow!("{} {shown_url} failed: {}", method.as_str(), describe_http_error(&e)))?,
            _ = self.cancel.cancelled() => return Err(ActionFailure::cancelled()),
        };
        let status = resp.status();
        let bytes = tokio::select! {
            b = resp.bytes() => b.context("reading the response")?,
            _ = self.cancel.cancelled() => return Err(ActionFailure::cancelled()),
        };
        let ms = started.elapsed().as_millis();

        if !save_to.trim().is_empty() {
            let p = self.path(save_to)?;
            if p.exists() {
                self.check_target(&p)?;
            }
            if let Some(parent) = p.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            tokio::fs::write(&p, &bytes).await.with_context(|| format!("saving the response to {}", p.display()))?;
        }

        let text = redact(&String::from_utf8_lossy(&bytes[..bytes.len().min(1024 * 1024)]), &secret_values);
        let size = if bytes.len() < 1024 {
            format!("{} B", bytes.len())
        } else {
            format!("{:.1} KB", bytes.len() as f64 / 1024.0)
        };
        let summary = format!("{} {shown_url} -> {} ({ms} ms, {size})", method.as_str(), status);
        let shown = if text.trim().is_empty() { None } else { Some(truncate(&text, MAX_OUTPUT)) };
        if fail_on_error_status && (status.is_client_error() || status.is_server_error()) {
            return Err(ActionFailure {
                message: summary,
                output: shown,
                value: Some(text),
                status: Some(status.as_u16()),
                ..Default::default()
            });
        }
        Ok(ActionOutput {
            message: summary,
            output: shown,
            value: Some(text),
            status: Some(status.as_u16()),
            exit_code: None,
        })
    }

    /// Expand variables in a system action's paths and text.
    fn resolve_system(&self, op: &SystemOp) -> Result<SystemOp, ActionFailure> {
        Ok(match op.clone() {
            SystemOp::SetWallpaper { path } => {
                SystemOp::SetWallpaper { path: self.path(&path)?.to_string_lossy().to_string() }
            }
            SystemOp::Screenshot { folder } => {
                SystemOp::Screenshot { folder: self.path(&folder)?.to_string_lossy().to_string() }
            }
            SystemOp::OpenFolder { path } => {
                SystemOp::OpenFolder { path: self.path(&path)?.to_string_lossy().to_string() }
            }
            SystemOp::Speak { text } => SystemOp::Speak { text: self.text(&text) },
            SystemOp::CopyText { text } => SystemOp::CopyText { text: self.text(&text) },
            other => other,
        })
    }

    fn check_target(&self, p: &Path) -> Result<(), ActionFailure> {
        crate::safety::check_destructive_target(p, &self.inner.data_dir).map_err(|e| anyhow!(e).into())
    }

    async fn run_process(
        &self,
        mut cmd: tokio::process::Command,
        working_dir: &str,
        timeout_secs: u32,
        label: &str,
    ) -> ActionResult {
        let wd = self.text(working_dir);
        if !wd.trim().is_empty() {
            let wd = crate::platform::expand_env(wd.trim());
            if !Path::new(&wd).is_dir() {
                return Err(anyhow!("Working folder not found: {wd}").into());
            }
            cmd.current_dir(wd);
        }
        for (k, v) in crate::vars::standard_env(&self.ctx) {
            cmd.env(k, v);
        }
        let secrets = crate::secrets::env_vars(&self.inner.db);
        for (k, v) in &secrets {
            cmd.env(k, v);
        }
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        let child = cmd.spawn().map_err(|e| anyhow!("Could not start {label}: {e}"))?;
        let pid = child.id();
        let timeout = if timeout_secs == 0 {
            Duration::from_secs(60 * 60 * 24)
        } else {
            Duration::from_secs(timeout_secs as u64)
        };

        let result = tokio::select! {
            r = child.wait_with_output() => Some(r),
            _ = self.cancel.cancelled() => None,
            _ = tokio::time::sleep(timeout) => {
                if let Some(pid) = pid { crate::platform::kill_tree(pid); }
                return Err(anyhow!("{label} timed out after {timeout_secs}s and was stopped").into());
            }
        };
        let Some(result) = result else {
            if let Some(pid) = pid {
                crate::platform::kill_tree(pid);
            }
            return Err(ActionFailure::cancelled());
        };
        let out = result.context("waiting for process")?;
        let mut text = crate::platform::decode(&out.stdout);
        let err = crate::platform::decode(&out.stderr);
        if !err.trim().is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&err);
        }
        let text = truncate(&redact(&text, &secrets), MAX_OUTPUT);
        let output = if text.trim().is_empty() { None } else { Some(text) };
        let code = out.status.code();
        let stdout = truncate(&redact(crate::platform::decode(&out.stdout).trim(), &secrets), 1024 * 1024);
        if out.status.success() {
            Ok(ActionOutput {
                message: format!("{label} finished (exit code 0)"),
                output,
                value: Some(stdout),
                status: None,
                exit_code: code,
            })
        } else {
            let first_err = err
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(|l| format!(": {}", redact(l, &secrets)))
                .unwrap_or_default();
            Err(ActionFailure {
                message: format!(
                    "{label} failed with exit code {}{first_err}",
                    code.map(|c| c.to_string()).unwrap_or_else(|| "?".into())
                ),
                output,
                value: Some(stdout),
                exit_code: code,
                ..Default::default()
            })
        }
    }

    fn expand_sources(&self, raw: &str) -> Result<Vec<PathBuf>, ActionFailure> {
        let p = self.path(raw)?;
        let s = p.to_string_lossy().to_string();
        if s.contains(['*', '?']) {
            let opts = glob::MatchOptions { case_sensitive: !cfg!(windows), ..Default::default() };
            let paths: Vec<PathBuf> = glob::glob_with(&s, opts)
                .map_err(|e| anyhow!("Invalid pattern: {e}"))?
                .filter_map(Result::ok)
                .collect();
            Ok(paths)
        } else if p.exists() {
            Ok(vec![p])
        } else {
            Err(anyhow!("{} not found", p.display()).into())
        }
    }

    async fn copy_or_move(&self, source: &str, destination: &str, overwrite: bool, is_move: bool) -> ActionResult {
        let sources = self.expand_sources(source)?;
        let verb = if is_move { "Moved" } else { "Copied" };
        if sources.is_empty() {
            return Ok(ActionOutput::msg("No matching files — nothing to do"));
        }
        let dest = self.path(destination)?;
        let multi = sources.len() > 1 || source.contains(['*', '?']);
        let dest_is_dir = dest.is_dir() || destination.ends_with(['\\', '/']) || multi;
        if dest_is_dir {
            tokio::fs::create_dir_all(&dest).await.with_context(|| format!("creating {}", dest.display()))?;
        }
        let mut done = Vec::new();
        let mut skipped = 0;
        for src in &sources {
            if is_move {
                self.check_target(src)?;
            }
            let target = if dest_is_dir { dest.join(src.file_name().unwrap_or_default()) } else { dest.clone() };
            if target.exists() {
                if !overwrite {
                    if multi {
                        skipped += 1;
                        continue;
                    }
                    return Err(anyhow!("{} already exists (enable Overwrite to replace it)", target.display()).into());
                }
                self.check_target(&target)?;
                if target.is_dir() {
                    tokio::fs::remove_dir_all(&target).await?;
                } else {
                    tokio::fs::remove_file(&target).await?;
                }
            }
            let (s, t) = (src.clone(), target.clone());
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                if is_move {
                    if std::fs::rename(&s, &t).is_ok() {
                        return Ok(());
                    }
                    copy_recursive(&s, &t)?;
                    if s.is_dir() {
                        std::fs::remove_dir_all(&s)?
                    } else {
                        std::fs::remove_file(&s)?
                    }
                    Ok(())
                } else {
                    copy_recursive(&s, &t)
                }
            })
            .await?
            .with_context(|| format!("{} → {}", src.display(), target.display()))?;
            done.push(format!("{} → {}", src.display(), target.display()));
        }
        let mut msg = format!("{verb} {} item(s)", done.len());
        if skipped > 0 {
            msg.push_str(&format!(", skipped {skipped} existing"));
        }
        Ok(ActionOutput { message: msg, output: Some(done.join("\n")).filter(|s| !s.is_empty()), ..Default::default() })
    }

    async fn delete(&self, path: &str, recursive: bool, permanent: bool, older_than_days: u32) -> ActionResult {
        let sources = match self.expand_sources(path) {
            Ok(s) => s,
            Err(_) if !path.contains(['*', '?']) => {
                return Ok(ActionOutput::msg("Nothing to delete (path does not exist)"))
            }
            Err(e) => return Err(e),
        };
        let cutoff = SystemTime::now() - Duration::from_secs(older_than_days as u64 * 86_400);
        let mut targets = Vec::new();
        for p in sources {
            self.check_target(&p)?;
            if older_than_days > 0 {
                let modified = std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(SystemTime::now());
                if modified > cutoff {
                    continue;
                }
            }
            if p.is_dir() && !recursive && std::fs::read_dir(&p).map(|mut d| d.next().is_some()).unwrap_or(false) {
                return Err(anyhow!(
                    "{} is a folder with contents — enable \"Include folder contents\" to delete it",
                    p.display()
                )
                .into());
            }
            targets.push(p);
        }
        if targets.is_empty() {
            return Ok(ActionOutput::msg("No matching items — nothing to delete"));
        }
        let list = targets.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n");
        let n = targets.len();
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            if permanent {
                for p in &targets {
                    if p.is_dir() {
                        std::fs::remove_dir_all(p)?
                    } else {
                        std::fs::remove_file(p)?
                    }
                }
                Ok(())
            } else {
                trash::delete_all(&targets).map_err(|e| anyhow!("Recycle Bin: {e}"))
            }
        })
        .await??;
        Ok(ActionOutput {
            message: format!("Deleted {n} item(s){}", if permanent { " permanently" } else { " to the Recycle Bin" }),
            output: Some(list),
            ..Default::default()
        })
    }

    /// The task's "If it fails" steps. Their own failures are logged but change nothing.
    pub async fn run_failure_steps(&mut self, steps: &[Step], prefix: &str, error: &str) {
        self.log(LogLevel::Info, None, None, "The task failed, so its \"If it fails\" steps run now", None, None);
        let before = self.ctx.error.replace(error.to_string());
        let prefix = format!("{prefix}If it fails › ");
        let outer = std::mem::replace(&mut self.list_prefix, prefix.clone());
        self.run_steps(steps, &prefix).await;
        self.list_prefix = outer;
        self.ctx.error = before;
    }

    async fn run_nested(&mut self, task_id: &str) -> ActionResult {
        if self.stack.iter().any(|id| id == task_id) {
            return Err(anyhow!("Workflow loop detected: this task is already running in the chain").into());
        }
        if self.stack.len() >= MAX_NESTING {
            return Err(anyhow!("Too many nested workflows (max {MAX_NESTING})").into());
        }
        let task =
            self.inner.db.get_task(task_id)?.ok_or_else(|| anyhow!("Workflow task {task_id} no longer exists"))?;
        if task.load_error.is_some() {
            return Err(anyhow!("Workflow \"{}\": {}", task.name, crate::engine::UNREADABLE).into());
        }
        if !task.is_approved() {
            return Err(
                anyhow!("Workflow \"{}\" has unapproved changes — review it before it can run", task.name).into()
            );
        }
        self.stack.push(task.id.clone());
        let prefix = format!("{} › ", task.name);
        let outcome = self.run_steps(&task.steps, &prefix).await;
        if let (Some(e), false) = (&outcome.fatal, task.on_failure.is_empty()) {
            self.run_failure_steps(&task.on_failure, &prefix, e).await;
        }
        self.stack.pop();
        if outcome.cancelled {
            return Err(ActionFailure::cancelled());
        }
        match outcome.fatal {
            Some(e) => Err(anyhow!("Workflow \"{}\" failed — {e}", task.name).into()),
            None => Ok(ActionOutput::msg(format!(
                "Workflow \"{}\" finished ({} step(s) ok{})",
                task.name,
                outcome.ok,
                if outcome.soft_failures > 0 {
                    format!(", {} with errors", outcome.soft_failures)
                } else {
                    String::new()
                }
            ))),
        }
    }
}

fn permission_label(kind: PermissionKind) -> &'static str {
    match kind {
        PermissionKind::Apps => "Open and close applications",
        PermissionKind::Commands => "Run commands",
        PermissionKind::Scripts => "Run scripts",
        PermissionKind::Files => "Create, copy and move files",
        PermissionKind::Delete => "Delete files",
        PermissionKind::Services => "Control system services",
        PermissionKind::System => "Power, sound, display and network",
        PermissionKind::Network => "Send web requests",
        PermissionKind::Input => "Control the mouse, keyboard and other apps",
        PermissionKind::None => "",
    }
}

/// Sleep unless cancelled. Returns false when cancelled.
pub async fn sleep_or_cancel(cancel: &CancellationToken, d: Duration) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(d) => true,
        _ = cancel.cancelled() => false,
    }
}

/// Files (and optionally folders) in `dir` whose names match any pattern, sorted.
/// Stops after `cap` items so a huge folder can't stall the run.
fn list_files(
    dir: &Path,
    pats: &[glob::Pattern],
    recursive: bool,
    include_folders: bool,
    cap: usize,
) -> anyhow::Result<Vec<String>> {
    let opts = glob::MatchOptions { case_sensitive: !cfg!(windows), ..Default::default() };
    let matches = |name: &str| pats.is_empty() || pats.iter().any(|p| p.matches_with(name, opts));
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        let mut entries: Vec<_> =
            std::fs::read_dir(&d).with_context(|| format!("reading {}", d.display()))?.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_string();
            if ft.is_dir() {
                if include_folders && matches(&name) {
                    out.push(e.path().to_string_lossy().to_string());
                }
                if recursive {
                    dirs.push(e.path());
                }
            } else if ft.is_file() && matches(&name) {
                out.push(e.path().to_string_lossy().to_string());
            }
            if out.len() >= cap {
                return Ok(out);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// Short label for a loop item in logs: the file name, or the start of a line.
fn item_label(item: &str) -> String {
    let p = Path::new(item);
    let name = if p.is_absolute() {
        p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| item.to_string())
    } else {
        item.to_string()
    };
    if name.chars().count() > 40 {
        format!("{}…", name.chars().take(40).collect::<String>())
    } else {
        name
    }
}

fn copy_recursive(src: &Path, dst: &Path) -> anyhow::Result<()> {
    if src.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

fn describe_http_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "the server did not answer in time".into()
    } else if e.is_connect() {
        "could not connect (check the address and your internet connection)".into()
    } else {
        let mut msg = e.to_string();
        let mut src = std::error::Error::source(e);
        while let Some(s) = src {
            msg = format!("{msg}: {s}");
            src = s.source();
        }
        msg
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… output truncated ({} bytes total)", &s[..end], s.len())
}

fn redact(s: &str, secrets: &[(String, String)]) -> String {
    let mut out = s.to_string();
    for (_, v) in secrets {
        if v.len() >= 3 {
            out = out.replace(v.as_str(), "••••••");
        }
    }
    out
}
