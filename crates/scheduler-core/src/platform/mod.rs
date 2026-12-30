//! Operating-system integration layer. Everything OS-specific lives behind this
//! module so the engine stays portable; add `macos.rs` / `linux.rs` here to port.

use crate::model::{Interpreter, ServiceOperation, Shell};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(not(windows))]
mod unix;
#[cfg(not(windows))]
pub use self::unix::*;

/// Driving other apps: windows, tray icons, controls, mouse and keyboard.
#[cfg(windows)]
#[path = "ui_windows.rs"]
pub mod ui;
#[cfg(not(windows))]
#[path = "ui_unix.rs"]
pub mod ui;

/// Platform-neutral helpers built on sysinfo.
pub mod processes {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

    /// Normalize a process name for comparison ("Chrome" → "chrome.exe" on Windows).
    pub fn normalize(name: &str) -> String {
        let n = name.trim().to_lowercase();
        if cfg!(windows) && !n.contains('.') {
            format!("{n}.exe")
        } else {
            n
        }
    }

    pub fn new_system() -> Option<System> {
        System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing())).ok()
    }

    pub fn refresh(sys: &mut System) {
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    }

    /// Lower-cased names of all running processes.
    pub fn running_names(sys: &System) -> std::collections::HashSet<String> {
        sys.processes().values().map(|p| p.name().to_string_lossy().to_lowercase()).collect()
    }

    pub fn is_running(name: &str) -> bool {
        let Some(mut sys) = new_system() else { return false };
        refresh(&mut sys);
        running_names(&sys).contains(&normalize(name))
    }

    /// Distinct running process names, sorted (for pickers in the UI).
    pub fn list() -> Vec<String> {
        let Some(mut sys) = new_system() else { return Vec::new() };
        refresh(&mut sys);
        let mut v: Vec<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        v.sort_by_key(|s| s.to_lowercase());
        v
    }
}

/// Short label for the shell, used in logs.
pub fn shell_label(shell: Shell) -> &'static str {
    match shell {
        Shell::PowerShell => "PowerShell",
        Shell::Cmd => "Command Prompt",
        Shell::Sh => "sh",
        Shell::Bash => "bash",
    }
}

/// Pick an interpreter from a script's extension.
pub fn detect_interpreter(path: &str) -> Interpreter {
    let ext = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "ps1" => Interpreter::PowerShell,
        "bat" | "cmd" => Interpreter::Cmd,
        "py" | "pyw" => Interpreter::Python,
        "js" | "mjs" | "cjs" => Interpreter::Node,
        "sh" | "bash" => Interpreter::Bash,
        _ => {
            if cfg!(windows) {
                Interpreter::Cmd
            } else {
                Interpreter::Bash
            }
        }
    }
}

pub fn service_verb(op: ServiceOperation) -> &'static str {
    match op {
        ServiceOperation::Start => "start",
        ServiceOperation::Stop => "stop",
        ServiceOperation::Restart => "restart",
    }
}
