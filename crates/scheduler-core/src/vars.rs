//! Template variables usable in action fields, e.g. `D:\Backups\{{date}}`.
//!
//! | Variable                      | Example / meaning                          |
//! |-------------------------------|--------------------------------------------|
//! | `{{date}}` `{{time}}` `{{datetime}}` | 2026-05-01 · 08-30-00 · 2026-05-01_08-30-00 |
//! | `{{year}}` `{{month}}` `{{day}}` | 2026 · 05 · 01                          |
//! | `{{task}}` `{{trigger}}` `{{home}}` | task name · what started the run · profile folder |
//! | `{{file}}` `{{fileName}}`     | file that fired a folder trigger           |
//! | `{{process}}`                 | program that fired a process trigger       |
//! | `{{drive}}` `{{driveLabel}}`  | drive that fired a drive trigger (`E:\`, label) |
//! | `{{item}}` `{{itemName}}` `{{itemStem}}` `{{itemIndex}}` | current item of a "For each" loop |
//! | `{{stepN.output}}`            | output of step N (command stdout, response body, …) |
//! | `{{stepN.status}}`            | HTTP status of step N                      |
//! | `{{stepN.exitCode}}` `{{stepN.ok}}` | exit code · true/false               |
//! | `{{stepN.json.a.b.0}}`        | a field from step N's JSON output          |
//! | `{{prev.…}}`                  | same, for the previous step                |
//! | `{{error}}`                   | why the task failed ("If it fails" steps)  |
//! | `{{secret:NAME}}`             | a saved secret — web requests only         |
//!
//! *Dynamic* values (files, processes, step outputs) can contain anything, so
//! they are never pasted into shell command text: [`expand_for_shell`] turns
//! them into environment-variable references the shell treats as plain data.

use std::collections::HashMap;

use chrono::Local;

use crate::model::Shell;

#[derive(Debug, Clone, Default)]
pub struct StepVars {
    pub output: String,
    pub status: Option<u16>,
    pub exit_code: Option<i32>,
    pub ok: bool,
}

#[derive(Debug, Clone, Default)]
pub struct RunContext {
    pub task_name: String,
    pub source: String,
    pub file: Option<String>,
    pub process: Option<String>,
    pub drive: Option<String>,
    pub drive_label: Option<String>,
    /// Current "For each" item and its 1-based position.
    pub item: Option<String>,
    pub item_index: usize,
    /// Results of top-level steps, keyed by 1-based step number.
    pub steps: HashMap<usize, StepVars>,
    pub prev: Option<StepVars>,
    /// Why the task failed, for its "If it fails" steps.
    pub error: Option<String>,
}

const STATIC_KEYS: [&str; 9] = ["date", "time", "datetime", "year", "month", "day", "task", "trigger", "home"];

fn static_value(key: &str, ctx: &RunContext) -> Option<String> {
    let now = Local::now();
    Some(match key {
        "date" => now.format("%Y-%m-%d").to_string(),
        "time" => now.format("%H-%M-%S").to_string(),
        "datetime" => now.format("%Y-%m-%d_%H-%M-%S").to_string(),
        "year" => now.format("%Y").to_string(),
        "month" => now.format("%m").to_string(),
        "day" => now.format("%d").to_string(),
        "task" => ctx.task_name.clone(),
        "trigger" => ctx.source.clone(),
        "home" => crate::safety::home_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
        _ => return None,
    })
}

/// Walk a dotted path (`data.items.0.name`) through a JSON document.
pub fn json_path(doc: &str, path: &str) -> Option<String> {
    let mut v: serde_json::Value = serde_json::from_str(doc.trim()).ok()?;
    for part in path.split('.').filter(|p| !p.is_empty()) {
        v = match v {
            serde_json::Value::Object(mut m) => m.remove(part)?,
            serde_json::Value::Array(mut a) => {
                let i: usize = part.parse().ok()?;
                if i < a.len() {
                    a.swap_remove(i)
                } else {
                    return None;
                }
            }
            _ => return None,
        };
    }
    Some(match v {
        serde_json::Value::String(s) => s,
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    })
}

fn step_field(vars: &StepVars, field: &str) -> Option<String> {
    match field {
        "output" => Some(vars.output.clone()),
        "status" => Some(vars.status.map(|s| s.to_string()).unwrap_or_default()),
        "exitCode" => Some(vars.exit_code.map(|s| s.to_string()).unwrap_or_default()),
        "ok" => Some(vars.ok.to_string()),
        "json" => json_path(&vars.output, ""),
        f if f.starts_with("json.") => json_path(&vars.output, &f[5..]),
        _ => None,
    }
}

/// Value of a dynamic variable, or None when the key isn't dynamic/known.
fn dynamic_value(key: &str, ctx: &RunContext) -> Option<String> {
    match key {
        "file" => return Some(ctx.file.clone().unwrap_or_default()),
        "fileName" => {
            let f = ctx.file.clone().unwrap_or_default();
            return Some(
                std::path::Path::new(&f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            );
        }
        "error" => return Some(ctx.error.clone().unwrap_or_default()),
        "process" => return Some(ctx.process.clone().unwrap_or_default()),
        "drive" => return Some(ctx.drive.clone().unwrap_or_default()),
        "driveLabel" => return Some(ctx.drive_label.clone().unwrap_or_default()),
        "item" => return Some(ctx.item.clone().unwrap_or_default()),
        "itemName" | "itemStem" => {
            let item = ctx.item.clone().unwrap_or_default();
            let p = std::path::Path::new(&item);
            let part = if key == "itemName" { p.file_name() } else { p.file_stem() };
            return Some(part.map(|n| n.to_string_lossy().to_string()).unwrap_or(item));
        }
        "itemIndex" => return Some(if ctx.item.is_some() { ctx.item_index.to_string() } else { String::new() }),
        _ => {}
    }
    if let Some(rest) = key.strip_prefix("prev.") {
        // An unknown previous step resolves to empty values, not an error.
        return step_field(&ctx.prev.clone().unwrap_or_default(), rest);
    }
    let rest = key.strip_prefix("step")?;
    let (num, field) = rest.split_once('.')?;
    let n: usize = num.parse().ok()?;
    step_field(&ctx.steps.get(&n).cloned().unwrap_or_default(), field)
}

fn is_dynamic_key(key: &str) -> bool {
    matches!(
        key,
        "error"
            | "file"
            | "fileName"
            | "process"
            | "drive"
            | "driveLabel"
            | "item"
            | "itemName"
            | "itemStem"
            | "itemIndex"
    ) || key.starts_with("prev.")
        || key.strip_prefix("step").and_then(|r| r.split_once('.')).is_some_and(|(n, _)| n.parse::<usize>().is_ok())
}

/// Replace every `{{key}}` using `f`; keys `f` declines are left untouched.
fn replace_vars(input: &str, mut f: impl FnMut(&str) -> Option<String>) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match f(key) {
                    Some(v) => out.push_str(&v),
                    None => out.push_str(&rest[start..start + 2 + end + 2]),
                }
                rest = &after[end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Expand all variables except secrets (paths, notifications, file contents…).
pub fn expand(input: &str, ctx: &RunContext) -> String {
    replace_vars(input, |k| static_value(k, ctx).or_else(|| dynamic_value(k, ctx)))
}

/// Expand the variables in a desktop step's app and window title.
pub fn expand_window(w: &crate::model::WindowTarget, ctx: &RunContext) -> crate::model::WindowTarget {
    crate::model::WindowTarget { process: w.process.clone(), title: expand(&w.title, ctx) }
}

/// Expand the variables in the description of a control.
pub fn expand_control(c: &crate::model::ControlTarget, ctx: &RunContext) -> crate::model::ControlTarget {
    crate::model::ControlTarget { name: expand(&c.name, ctx), ..c.clone() }
}

/// Expand variables including `{{secret:NAME}}` (web requests only).
pub fn expand_with_secrets(input: &str, ctx: &RunContext, secrets: &HashMap<String, String>) -> String {
    replace_vars(input, |k| match k.strip_prefix("secret:") {
        Some(name) => secrets.get(name.trim()).cloned(),
        None => static_value(k, ctx).or_else(|| dynamic_value(k, ctx)),
    })
}

/// Expand only fixed values (dates, task name, home). Dynamic placeholders stay literal.
pub fn expand_static(input: &str, ctx: &RunContext) -> String {
    replace_vars(input, |k| if STATIC_KEYS.contains(&k) { static_value(k, ctx) } else { None })
}

/// Prepare a shell command: fixed values are substituted; dynamic values become
/// environment variables referenced in the shell's own syntax, so their content
/// is never parsed as code. Returns the command and the variables to set.
pub fn expand_for_shell(input: &str, ctx: &RunContext, shell: Shell) -> (String, Vec<(String, String)>) {
    let mut env: Vec<(String, String)> = Vec::new();
    let mut names: HashMap<String, String> = HashMap::new();
    let cmd = replace_vars(input, |k| {
        if STATIC_KEYS.contains(&k) {
            return static_value(k, ctx);
        }
        if !is_dynamic_key(k) {
            return None;
        }
        let value = dynamic_value(k, ctx).unwrap_or_default();
        let name = names
            .entry(k.to_string())
            .or_insert_with(|| {
                let n = format!("SS_VAR_{}", env.len() + 1);
                env.push((n.clone(), value));
                n
            })
            .clone();
        Some(match shell {
            Shell::PowerShell => format!("$env:{name}"),
            Shell::Cmd => format!("!{name}!"), // delayed expansion: not re-parsed by cmd
            Shell::Sh | Shell::Bash => format!("${{{name}}}"),
        })
    });
    (cmd, env)
}

/// Standard environment variables for commands and scripts.
pub fn standard_env(ctx: &RunContext) -> Vec<(String, String)> {
    let mut env = vec![
        ("SS_TASK".to_string(), ctx.task_name.clone()),
        ("SS_TRIGGER".to_string(), ctx.source.clone()),
        ("SS_FILE".to_string(), ctx.file.clone().unwrap_or_default()),
        ("SS_PROCESS".to_string(), ctx.process.clone().unwrap_or_default()),
        ("SS_DRIVE".to_string(), ctx.drive.clone().unwrap_or_default()),
    ];
    if let Some(item) = &ctx.item {
        env.push(("SS_ITEM".into(), truncate_env(item)));
        env.push(("SS_ITEM_INDEX".into(), ctx.item_index.to_string()));
    }
    if let Some(p) = &ctx.prev {
        env.push(("SS_PREV_OUTPUT".into(), truncate_env(&p.output)));
        env.push(("SS_PREV_STATUS".into(), p.status.map(|s| s.to_string()).unwrap_or_default()));
    }
    for (n, v) in &ctx.steps {
        env.push((format!("SS_STEP{n}_OUTPUT"), truncate_env(&v.output)));
        if let Some(s) = v.status {
            env.push((format!("SS_STEP{n}_STATUS"), s.to_string()));
        }
    }
    env
}

/// Windows limits a single environment variable to 32,767 characters.
fn truncate_env(s: &str) -> String {
    let max = 30_000;
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> RunContext {
        let mut c =
            RunContext { task_name: "Backup".into(), file: Some(r"C:\in\a & calc.pdf".into()), ..Default::default() };
        c.steps.insert(
            1,
            StepVars {
                output: r#"{"data":{"items":[{"name":"first"}],"count":2}}"#.into(),
                status: Some(200),
                exit_code: None,
                ok: true,
            },
        );
        c.prev = c.steps.get(&1).cloned();
        c
    }

    #[test]
    fn expands_known_and_keeps_unknown() {
        let out = expand("{{task}}-{{fileName}}-{{nope}}-{{ date }}", &ctx());
        assert!(out.starts_with("Backup-a & calc.pdf-{{nope}}-20"), "{out}");
        assert_eq!(expand("no vars", &ctx()), "no vars");
        assert_eq!(expand("open {{task", &ctx()), "open {{task");
    }

    #[test]
    fn step_outputs_and_json() {
        let c = ctx();
        assert_eq!(expand("{{step1.status}}", &c), "200");
        assert_eq!(expand("{{step1.json.data.items.0.name}}", &c), "first");
        assert_eq!(expand("{{prev.json.data.count}}", &c), "2");
        assert_eq!(expand("[{{step9.output}}]", &c), "[]");
    }

    #[test]
    fn secrets_only_when_allowed() {
        let mut s = HashMap::new();
        s.insert("TOKEN".to_string(), "abc".to_string());
        assert_eq!(expand("Bearer {{secret:TOKEN}}", &ctx()), "Bearer {{secret:TOKEN}}");
        assert_eq!(expand_with_secrets("Bearer {{secret:TOKEN}}", &ctx(), &s), "Bearer abc");
    }

    #[test]
    fn shell_commands_never_contain_dynamic_text() {
        let (cmd, env) =
            expand_for_shell("Move-Item \"{{file}}\" D:\\{{date}}\\ ; echo {{file}}", &ctx(), Shell::PowerShell);
        assert!(!cmd.contains("calc"), "{cmd}");
        assert!(cmd.contains("$env:SS_VAR_1") && cmd.matches("SS_VAR_1").count() == 2);
        assert_eq!(env, vec![("SS_VAR_1".to_string(), r"C:\in\a & calc.pdf".to_string())]);
        let (cmd, _) = expand_for_shell("type {{file}}", &ctx(), Shell::Cmd);
        assert_eq!(cmd, "type !SS_VAR_1!");
        let (cmd, _) = expand_for_shell("cat \"{{step1.output}}\"", &ctx(), Shell::Bash);
        assert_eq!(cmd, "cat \"${SS_VAR_1}\"");
    }

    #[test]
    fn loop_items() {
        let mut c = ctx();
        assert_eq!(expand("[{{item}}|{{itemIndex}}]", &c), "[|]");
        c.item = Some("D:/in/report.final.pdf".into());
        c.item_index = 3;
        assert_eq!(expand("{{itemName}}|{{itemStem}}|{{itemIndex}}", &c), "report.final.pdf|report.final|3");
        let (cmd, env) = expand_for_shell("echo {{itemName}}", &c, Shell::Cmd);
        assert_eq!(cmd, "echo !SS_VAR_1!");
        assert_eq!(env[0].1, "report.final.pdf");
        c.item = Some("just a line".into());
        assert_eq!(expand("{{itemName}}", &c), "just a line");
    }
}
