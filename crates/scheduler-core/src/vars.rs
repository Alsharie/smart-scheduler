//! Template variables usable in action fields, e.g. `D:\Backups\{{date}}`.
//!
//! | Variable          | Example                         |
//! |-------------------|---------------------------------|
//! | `{{date}}`        | 2026-05-01                      |
//! | `{{time}}`        | 08-30-00 (file-name safe)       |
//! | `{{datetime}}`    | 2026-05-01_08-30-00             |
//! | `{{year}}` `{{month}}` `{{day}}` | 2026 / 05 / 01   |
//! | `{{task}}`        | task name                       |
//! | `{{trigger}}`     | what started the run            |
//! | `{{file}}`        | file path that fired a folder trigger |
//! | `{{fileName}}`    | its file name                   |
//! | `{{process}}`     | process name that fired a process trigger |
//! | `{{home}}`        | user profile folder             |

use std::collections::HashMap;

use chrono::Local;

#[derive(Debug, Clone, Default)]
pub struct RunContext {
    pub task_name: String,
    pub source: String,
    pub file: Option<String>,
    pub process: Option<String>,
}

pub fn expand(input: &str, ctx: &RunContext) -> String {
    if !input.contains("{{") {
        return input.to_string();
    }
    let now = Local::now();
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("date", now.format("%Y-%m-%d").to_string());
    vars.insert("time", now.format("%H-%M-%S").to_string());
    vars.insert("datetime", now.format("%Y-%m-%d_%H-%M-%S").to_string());
    vars.insert("year", now.format("%Y").to_string());
    vars.insert("month", now.format("%m").to_string());
    vars.insert("day", now.format("%d").to_string());
    vars.insert("task", ctx.task_name.clone());
    vars.insert("trigger", ctx.source.clone());
    let file = ctx.file.clone().unwrap_or_default();
    let file_name = std::path::Path::new(&file)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    vars.insert("file", file);
    vars.insert("fileName", file_name);
    vars.insert("process", ctx.process.clone().unwrap_or_default());
    vars.insert(
        "home",
        crate::safety::home_dir().map(|p| p.to_string_lossy().to_string()).unwrap_or_default(),
    );

    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find("}}") {
            Some(end) => {
                let key = after[..end].trim();
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => {
                        // Unknown variable: leave it untouched.
                        out.push_str(&rest[start..start + 2 + end + 2]);
                    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_known_and_keeps_unknown() {
        let ctx = RunContext { task_name: "Backup".into(), file: Some(r"C:\in\a.pdf".into()), ..Default::default() };
        let out = expand("{{task}}-{{fileName}}-{{nope}}-{{ date }}", &ctx);
        assert!(out.starts_with("Backup-a.pdf-{{nope}}-20"), "{out}");
        assert_eq!(expand("no vars", &ctx), "no vars");
        assert_eq!(expand("open {{task", &ctx), "open {{task");
    }
}
