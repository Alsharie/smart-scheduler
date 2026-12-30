//! Safety rails: action approval, protected paths, input validation.

use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::model::{Action, ControlOp, ControlTarget, KeyboardOp, LoopSource, Step, Task, WindowTarget};

/// Fingerprint of exactly what a task executes. The engine refuses to run a task
/// whose current steps don't match the fingerprint the user approved in the UI,
/// so imported, restored or externally modified tasks can't run unreviewed.
pub fn approval_hash(steps: &[Step]) -> String {
    let bytes = serde_json::to_vec(&canonical_steps(steps)).unwrap_or_default();
    hex::encode(Sha256::digest(&bytes))
}

/// Like [`approval_hash`], including the steps that run when the task fails. Tasks without
/// such steps keep the fingerprint they were approved with before those existed.
pub fn task_hash(steps: &[Step], on_failure: &[Step]) -> String {
    if on_failure.is_empty() {
        return approval_hash(steps);
    }
    let both = serde_json::json!({ "steps": canonical_steps(steps), "onFailure": canonical_steps(on_failure) });
    hex::encode(Sha256::digest(both.to_string().as_bytes()))
}

/// Only the executable content (actions, conditions, flags), not cosmetic ids or
/// names, including the steps nested inside If / For each blocks.
fn canonical_steps(steps: &[Step]) -> serde_json::Value {
    serde_json::Value::Array(
        steps
            .iter()
            .map(|s| {
                let mut action = serde_json::to_value(&s.action).unwrap_or_default();
                if let Some(obj) = action.as_object_mut() {
                    match &s.action {
                        Action::If { then_steps, else_steps, .. } => {
                            obj.insert("thenSteps".into(), canonical_steps(then_steps));
                            obj.insert("elseSteps".into(), canonical_steps(else_steps));
                        }
                        Action::ForEach { steps, .. } => {
                            obj.insert("steps".into(), canonical_steps(steps));
                        }
                        _ => {}
                    }
                }
                serde_json::json!({
                    "enabled": s.enabled,
                    "action": action,
                    "condition": s.condition,
                    "continueOnError": s.continue_on_error,
                })
            })
            .collect(),
    )
}

/// Blocks inside blocks deeper than this are rejected.
pub const MAX_BLOCK_DEPTH: usize = 4;

/// Lexically normalize a path (resolve `.` and `..`) without touching the disk.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn lower(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/').to_string();
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// Directories that automations must never delete, move or overwrite — either the
/// directory itself or anything inside it.
fn protected_trees() -> Vec<PathBuf> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        for var in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData"] {
            if let Ok(p) = std::env::var(var) {
                v.push(PathBuf::from(p));
            }
        }
        v.push(PathBuf::from(r"C:\Windows"));
        v.push(PathBuf::from(r"C:\Program Files"));
        v.push(PathBuf::from(r"C:\Program Files (x86)"));
    }
    #[cfg(not(windows))]
    {
        for p in [
            "/bin",
            "/boot",
            "/dev",
            "/etc",
            "/lib",
            "/lib64",
            "/proc",
            "/sbin",
            "/sys",
            "/usr",
            "/var",
            "/System",
            "/Library",
            "/Applications",
        ] {
            v.push(PathBuf::from(p));
        }
    }
    v
}

/// Directories that may contain automation targets but must not be removed themselves.
fn protected_exact() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(home) = home_dir() {
        for sub in [
            "",
            "Desktop",
            "Documents",
            "Downloads",
            "Pictures",
            "Music",
            "Videos",
            "AppData",
            "AppData/Roaming",
            "AppData/Local",
            ".ssh",
            ".config",
        ] {
            v.push(if sub.is_empty() { home.clone() } else { home.join(sub) });
        }
        if let Some(parent) = home.parent() {
            v.push(parent.to_path_buf()); // C:\Users or /home
        }
    }
    v
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Returns an error message when `path` must not be deleted/moved/overwritten.
pub fn check_destructive_target(path: &Path, app_data: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("\"{}\" is not an absolute path", path.display()));
    }
    let norm = normalize(path);
    let p = lower(&norm);

    // Drive roots / filesystem root.
    if norm.parent().is_none() || p.len() <= 3 {
        return Err(format!("Refusing to modify drive root {}", norm.display()));
    }
    for tree in protected_trees() {
        let t = lower(&tree);
        if !t.is_empty() && (p == t || p.starts_with(&format!("{t}/"))) {
            return Err(format!("{} is inside protected system folder {}", norm.display(), tree.display()));
        }
    }
    for exact in protected_exact() {
        if p == lower(&exact) {
            return Err(format!("Refusing to delete or move protected folder {}", norm.display()));
        }
    }
    let data = lower(app_data);
    if p == data || p.starts_with(&format!("{data}/")) || data.starts_with(&format!("{p}/")) {
        return Err("Refusing to modify Smart Scheduler's own data folder".into());
    }
    Ok(())
}

/// Validate a service name so it can be passed to the service manager safely.
pub fn valid_service_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '$' | ' '))
}

/// Validate a process name (no paths, no shell metacharacters).
pub fn valid_process_name(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n.len() <= 260 && !n.contains(['/', '\\', '"', '\'', '&', '|', '<', '>', ';', '*', '?'])
}

/// Wi-Fi profile names are passed to netsh inside quotes.
pub fn valid_wifi_profile(name: &str) -> bool {
    let n = name.trim();
    !n.is_empty() && n.len() <= 256 && !n.chars().any(|c| c == '"' || c == '%' || c.is_control())
}

pub const ALLOWED_URL_SCHEMES: [&str; 4] = ["http", "https", "mailto", "ftp"];

/// Static validation of a task before it is saved.
pub fn validate_task(task: &Task) -> Result<(), String> {
    if task.name.trim().is_empty() {
        return Err("Task name is required".into());
    }
    if task.name.len() > 200 {
        return Err("Task name is too long".into());
    }
    for (i, trigger) in task.triggers.iter().enumerate() {
        crate::schedule::validate(trigger).map_err(|e| format!("Trigger {}: {e}", i + 1))?;
    }
    if task.tags.len() > 20 || task.tags.iter().any(|t| t.chars().count() > 40) {
        return Err("Use at most 20 tags of up to 40 characters".into());
    }
    if task.options.skip_dates.iter().any(|d| d.to < d.from) {
        return Err("A day off ends before it starts".into());
    }
    validate_steps(&task.steps, "", 0, 0)?;
    validate_steps(&task.on_failure, "", 0, 0).map_err(|e| format!("If it fails: {e}"))
}

/// Step labels match the UI: "2.1" inside step 2; Otherwise continues after
/// Then ("2.3" when Then has two steps).
fn validate_steps(steps: &[Step], prefix: &str, offset: usize, depth: usize) -> Result<(), String> {
    if depth > MAX_BLOCK_DEPTH {
        return Err(format!("Blocks can be nested at most {MAX_BLOCK_DEPTH} levels deep"));
    }
    for (i, step) in steps.iter().enumerate() {
        let label = format!("{prefix}{}", offset + i + 1);
        validate_action(&step.action).map_err(|e| format!("Step {label}: {e}"))?;
        if let Some(cond) = &step.condition {
            validate_condition(cond).map_err(|e| format!("Step {label}: {e}"))?;
        }
        match &step.action {
            Action::If { then_steps, else_steps, .. } => {
                validate_steps(then_steps, &format!("{label}."), 0, depth + 1)?;
                validate_steps(else_steps, &format!("{label}."), then_steps.len(), depth + 1)?;
            }
            Action::ForEach { steps, .. } => validate_steps(steps, &format!("{label}."), 0, depth + 1)?,
            _ => {}
        }
    }
    Ok(())
}

fn validate_condition(cond: &crate::model::Condition) -> Result<(), String> {
    match &cond.check {
        crate::model::Check::ProcessRunning { process } if !valid_process_name(process) => {
            Err("invalid process name in condition".into())
        }
        crate::model::Check::ControlExists { window, control } => {
            validate_window(window, true)?;
            validate_control(control)
        }
        _ => Ok(()),
    }
}

fn validate_window(w: &WindowTarget, required: bool) -> Result<(), String> {
    if w.is_empty() {
        return if required { Err("Choose the app (its program name, e.g. notepad.exe)".into()) } else { Ok(()) };
    }
    if valid_process_name(&w.process) {
        Ok(())
    } else {
        Err("Enter a valid program name, e.g. notepad.exe".into())
    }
}

fn validate_control(c: &ControlTarget) -> Result<(), String> {
    if !c.picture.is_empty() {
        let p = crate::picture::Picture::from_base64(&c.picture)?;
        if p.is_plain() {
            return Err("The button's picture is just one colour. Pick it again, pointing at its text or icon".into());
        }
    } else if c.picture_only {
        return Err("Pick the button on screen first, so there is a picture to compare with".into());
    } else if !c.has_identity() {
        return Err("Choose a button or field: pick it on screen, or enter its text or id".into());
    }
    Ok(())
}

fn require(value: &str, what: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("{what} is required"))
    } else {
        Ok(())
    }
}

pub fn validate_action(action: &Action) -> Result<(), String> {
    match action {
        Action::OpenApp { path, .. } => require(path, "Application"),
        Action::CloseApp { process, .. } => {
            if valid_process_name(process) {
                Ok(())
            } else {
                Err("Enter a valid process name, e.g. notepad.exe".into())
            }
        }
        Action::OpenUrl { url } => {
            let parsed = url::Url::parse(url).map_err(|_| "Enter a full URL, e.g. https://example.com".to_string())?;
            if ALLOWED_URL_SCHEMES.contains(&parsed.scheme()) {
                Ok(())
            } else {
                Err(format!("URLs must use http, https, mailto or ftp (got {}:)", parsed.scheme()))
            }
        }
        Action::RunCommand { command, .. } => require(command, "Command"),
        Action::RunScript { path, .. } => require(path, "Script path"),
        Action::CreateFile { path, .. } | Action::CreateFolder { path } => require(path, "Path"),
        Action::CopyPath { source, destination, .. } | Action::MovePath { source, destination, .. } => {
            require(source, "Source")?;
            require(destination, "Destination")
        }
        Action::RenamePath { path, new_name } => {
            require(path, "Path")?;
            require(new_name, "New name")?;
            if new_name.contains(['/', '\\']) || new_name == ".." || new_name == "." {
                Err("New name must be a plain file name".into())
            } else {
                Ok(())
            }
        }
        Action::DeletePath { path, .. } => require(path, "Path"),
        Action::Notify { title, .. } => require(title, "Title"),
        Action::PlaySound { .. } | Action::Wait { .. } => Ok(()),
        Action::RunTask { task_id } => require(task_id, "Task"),
        Action::Service { name, .. } => {
            if valid_service_name(name) {
                Ok(())
            } else {
                Err("Invalid service name".into())
            }
        }
        Action::System { op } => validate_system(op),
        Action::Ask { title, choices, input, default_answer, timeout_secs, .. } => {
            require(title, "Question")?;
            if !input {
                if choices.is_empty() || choices.len() > 5 {
                    return Err("Give 1 to 5 answers to choose from".into());
                }
                if choices.iter().any(|c| c.trim().is_empty() || c.len() > 40) {
                    return Err("Answers must be 1-40 characters".into());
                }
                if !default_answer.is_empty() && !choices.iter().any(|c| c == default_answer) {
                    return Err("The answer used when nobody responds must be one of the choices".into());
                }
            }
            if *timeout_secs > 86_400 {
                return Err("Wait at most 24 hours for an answer".into());
            }
            Ok(())
        }
        Action::If { when, .. } => validate_condition(when),
        Action::ForEach { source, max_items, .. } => {
            match source {
                LoopSource::Files { folder, pattern, .. } => {
                    require(folder, "Folder")?;
                    for p in pattern.split([';', ',']).map(str::trim).filter(|p| !p.is_empty()) {
                        glob::Pattern::new(p).map_err(|_| format!("Invalid file pattern \"{p}\""))?;
                    }
                }
                LoopSource::Lines { text } => require(text, "Text")?,
            }
            if *max_items == 0 || *max_items > 100_000 {
                return Err("The item limit must be 1-100000".into());
            }
            Ok(())
        }
        Action::Zip { source, destination, .. } => {
            require(source, "What to zip")?;
            require(destination, "Archive")
        }
        Action::Unzip { archive, destination, .. } => {
            require(archive, "Archive")?;
            require(destination, "Destination folder")
        }
        Action::ShowApp { window, .. } => validate_window(window, true),
        Action::UseControl { window, control, op, timeout_secs, .. } => {
            validate_window(window, true)?;
            validate_control(control)?;
            if *op != ControlOp::Click && !control.has_identity() {
                return Err(
                    "This app doesn't describe that spot, so it can only be pressed, not read or filled in".into()
                );
            }
            if *timeout_secs > 3600 {
                return Err("Wait at most an hour for the control to appear".into());
            }
            Ok(())
        }
        Action::Mouse { window, .. } => validate_window(window, false),
        Action::Keyboard { op, value, window } => {
            validate_window(window, false)?;
            match op {
                KeyboardOp::Press => crate::keys::parse(value).map(|_| ()),
                KeyboardOp::Type if value.is_empty() => Err("Text is required".into()),
                KeyboardOp::Type if value.chars().count() > 10_000 => Err("Type at most 10000 characters".into()),
                KeyboardOp::Type => Ok(()),
            }
        }
        Action::HttpRequest { url, headers, timeout_secs, .. } => {
            require(url, "Address")?;
            // Addresses built from variables are checked when the step runs.
            if !url.trim_start().starts_with("{{") {
                let parsed = url::Url::parse(url.trim())
                    .map_err(|_| "Enter a full address, e.g. https://api.example.com/items".to_string())?;
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err("Only http and https addresses can be requested".into());
                }
            }
            if let Some(bad) = headers.lines().map(str::trim).find(|l| !l.is_empty() && !l.contains(':')) {
                return Err(format!("Header lines must look like \"Name: value\" (got \"{bad}\")"));
            }
            if *timeout_secs == 0 || *timeout_secs > 3600 {
                return Err("Timeout must be 1-3600 seconds".into());
            }
            Ok(())
        }
    }
}

/// Basic shape check for a global shortcut such as `Ctrl+Alt+K`; the desktop
/// shell reports shortcuts the OS rejects.
pub fn valid_accelerator(acc: &str) -> bool {
    let parts: Vec<&str> = acc.split('+').map(str::trim).collect();
    let modifiers = [
        "ctrl",
        "control",
        "alt",
        "shift",
        "super",
        "cmd",
        "command",
        "commandorcontrol",
        "cmdorctrl",
        "option",
        "win",
        "meta",
    ];
    parts.len() >= 2
        && parts.iter().all(|p| !p.is_empty())
        && parts[..parts.len() - 1].iter().all(|p| modifiers.contains(&p.to_lowercase().as_str()))
        && !modifiers.contains(&parts[parts.len() - 1].to_lowercase().as_str())
}

fn validate_system(op: &crate::model::SystemOp) -> Result<(), String> {
    use crate::model::SystemOp::*;
    match op {
        Shutdown { delay_secs, .. } | Restart { delay_secs, .. } if *delay_secs > 86_400 => {
            Err("Delay can be at most 24 hours".into())
        }
        KeepAwake { minutes } if *minutes == 0 || *minutes > 24 * 60 => Err("Keep awake for 1 to 1440 minutes".into()),
        SetVolume { percent } if *percent > 100 => Err("Volume must be 0-100%".into()),
        Speak { text } | CopyText { text } => require(text, "Text"),
        SetWallpaper { path } => require(path, "Image"),
        Screenshot { folder } => require(folder, "Folder"),
        OpenFolder { path } => require(path, "Folder"),
        WifiConnect { profile } => {
            if valid_wifi_profile(profile) {
                Ok(())
            } else {
                Err("Enter the Wi-Fi profile name (no quotes)".into())
            }
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Step};

    fn step(action: Action) -> Step {
        Step { id: "a".into(), enabled: true, name: String::new(), action, condition: None, continue_on_error: false }
    }

    #[test]
    fn hash_ignores_ids_but_not_content() {
        let a = vec![step(Action::Wait { seconds: 1 })];
        let mut b = a.clone();
        b[0].id = "different".into();
        b[0].name = "renamed".into();
        assert_eq!(approval_hash(&a), approval_hash(&b));
        b[0].action = Action::Wait { seconds: 2 };
        assert_ne!(approval_hash(&a), approval_hash(&b));
    }

    #[test]
    fn hash_covers_nested_steps_but_not_their_names() {
        use crate::model::{Check, Condition};
        let block = |inner: Step| {
            vec![step(Action::If {
                when: Condition { check: Check::PreviousStepSucceeded, negate: false },
                then_steps: vec![inner],
                else_steps: vec![],
            })]
        };
        let a = block(step(Action::Wait { seconds: 1 }));
        let mut renamed = step(Action::Wait { seconds: 1 });
        renamed.id = "other".into();
        renamed.name = "pause".into();
        assert_eq!(approval_hash(&a), approval_hash(&block(renamed)));
        assert_ne!(approval_hash(&a), approval_hash(&block(step(Action::Wait { seconds: 5 }))));
        // Existing (flat) tasks keep their approval: same canonical form as before.
        let flat = vec![step(Action::Wait { seconds: 1 })];
        let old = serde_json::to_vec(&vec![serde_json::json!({
            "enabled": true, "action": flat[0].action, "condition": None::<Condition>, "continueOnError": false,
        })])
        .unwrap();
        assert_eq!(approval_hash(&flat), hex::encode(Sha256::digest(&old)));
    }

    #[cfg(windows)]
    #[test]
    fn protects_system_and_roots() {
        let data = Path::new(r"C:\Users\x\AppData\Roaming\SmartScheduler");
        assert!(check_destructive_target(Path::new(r"C:\"), data).is_err());
        assert!(check_destructive_target(Path::new(r"C:\Windows\System32\drivers"), data).is_err());
        assert!(check_destructive_target(Path::new(r"C:\temp\..\Windows"), data).is_err());
        assert!(check_destructive_target(Path::new(r"C:\Program Files\App"), data).is_err());
        assert!(check_destructive_target(Path::new(r"relative\path"), data).is_err());
        assert!(check_destructive_target(data, data).is_err());
        assert!(check_destructive_target(Path::new(r"C:\temp\old-logs"), data).is_ok());
        let home = home_dir().unwrap();
        assert!(check_destructive_target(&home, data).is_err());
        assert!(check_destructive_target(&home.join("Downloads"), data).is_err());
        assert!(check_destructive_target(&home.join("Downloads").join("file.zip"), data).is_ok());
    }

    #[test]
    fn url_scheme_allowlist() {
        assert!(validate_action(&Action::OpenUrl { url: "https://example.com".into() }).is_ok());
        assert!(validate_action(&Action::OpenUrl { url: "file:///C:/Windows".into() }).is_err());
        assert!(validate_action(&Action::OpenUrl { url: "javascript:alert(1)".into() }).is_err());
    }

    #[test]
    fn service_and_process_names() {
        assert!(valid_service_name("Spooler"));
        assert!(!valid_service_name("x'; rm -rf /"));
        assert!(valid_process_name("chrome.exe"));
        assert!(!valid_process_name("a & b"));
    }
}
