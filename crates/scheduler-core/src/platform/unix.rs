//! macOS / Linux implementation of the OS integration layer.
//!
//! Most actions already work here; service control and idle detection are the
//! pieces still to be implemented when the app is ported (see README → Porting).

use std::path::Path;
use std::process::Stdio;

use anyhow::{bail, Context, Result};

use crate::model::{Interpreter, ServiceOperation, Shell};

pub fn expand_env(s: &str) -> String {
    s.to_string()
}

pub fn open_app(target: &str, args: &str, working_dir: &str) -> Result<String> {
    let target = target.trim();
    let path = Path::new(target);
    if cfg!(target_os = "macos") && (target.ends_with(".app") || !target.contains('/')) && args.trim().is_empty() {
        std::process::Command::new("open").args(["-a", target]).spawn().context("running open -a")?;
        return Ok(format!("Opened {target}"));
    }
    if path.is_file() || !target.contains('/') {
        let mut cmd = std::process::Command::new(target);
        cmd.args(args.split_whitespace());
        if !working_dir.is_empty() {
            cmd.current_dir(working_dir);
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let child = cmd.spawn().with_context(|| format!("starting {target}"))?;
        return Ok(format!("Started {target} (pid {})", child.id()));
    }
    open::that_detached(target).with_context(|| format!("opening {target}"))?;
    Ok(format!("Opened {target}"))
}

pub fn close_app(process: &str, force: bool) -> Result<String> {
    use sysinfo::Signal;
    let name = super::processes::normalize(process);
    let Some(mut sys) = super::processes::new_system() else { bail!("Cannot read the process list") };
    super::processes::refresh(&mut sys);
    let mut n = 0;
    for p in sys.processes().values() {
        if p.name().to_string_lossy().to_lowercase() == name {
            let ok = if force { p.kill() } else { p.kill_with(Signal::Term).unwrap_or(false) };
            if ok {
                n += 1;
            }
        }
    }
    if n == 0 {
        Ok(format!("{name} is not running"))
    } else {
        Ok(format!("Closed {n} process(es) named {name}"))
    }
}

pub fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

pub fn shell_command(shell: Shell, command: &str) -> Result<tokio::process::Command> {
    let (exe, flag) = match shell {
        Shell::Bash => ("bash", "-c"),
        Shell::Sh => ("sh", "-c"),
        Shell::PowerShell => ("pwsh", "-Command"),
        Shell::Cmd => bail!("Command Prompt is only available on Windows"),
    };
    let mut c = tokio::process::Command::new(exe);
    c.args([flag, command]);
    Ok(c)
}

pub fn script_command(
    interpreter: Interpreter,
    path: &str,
    args: &str,
    _ps_bypass: bool,
) -> Result<tokio::process::Command> {
    if !Path::new(path).is_file() {
        bail!("Script not found: {path}");
    }
    let interpreter = match interpreter {
        Interpreter::Auto => super::detect_interpreter(path),
        other => other,
    };
    let exe = match interpreter {
        Interpreter::PowerShell => "pwsh",
        Interpreter::Python => "python3",
        Interpreter::Node => "node",
        Interpreter::Bash | Interpreter::Auto => "bash",
        Interpreter::Cmd => bail!("Batch files are only supported on Windows"),
    };
    let mut c = tokio::process::Command::new(exe);
    c.arg(path).args(args.split_whitespace());
    Ok(c)
}

pub async fn control_service(_name: &str, _op: ServiceOperation) -> Result<String> {
    bail!("Service control is not implemented on this platform yet")
}

pub fn idle_seconds() -> Option<u64> {
    None
}

pub fn hide_console(_cmd: &mut std::process::Command) {}

pub fn wifi_ssid() -> Option<String> {
    None
}

pub fn internet_connected() -> Option<bool> {
    None
}

pub fn power_status() -> Option<(bool, Option<u8>)> {
    None
}

pub const DEFAULT_SHELL: Shell = Shell::Bash;

/// Terminate a process (children are reaped by their parent's exit).
pub fn kill_tree(pid: u32) {
    let Some(mut sys) = super::processes::new_system() else { return };
    super::processes::refresh(&mut sys);
    if let Some(p) = sys.process(sysinfo::Pid::from_u32(pid)) {
        p.kill();
    }
}

/// Mounted removable volumes: (mount point, label). macOS: /Volumes; Linux: udisks mounts.
pub fn drives() -> Vec<(String, String)> {
    let user = std::env::var("USER").unwrap_or_default();
    let roots = if cfg!(target_os = "macos") {
        vec!["/Volumes".to_string()]
    } else {
        vec![format!("/media/{user}"), format!("/run/media/{user}")]
    };
    let mut out = Vec::new();
    for r in roots {
        let Ok(entries) = std::fs::read_dir(&r) else { continue };
        for e in entries.flatten() {
            if e.path().is_dir() {
                let label = e.file_name().to_string_lossy().to_string();
                out.push((format!("{}/", e.path().display()), label));
            }
        }
    }
    out
}

/// Lock/sleep notifications are not implemented on this platform yet.
pub fn start_session_listener(_cb: fn(crate::model::SessionEvent)) -> bool {
    false
}
