//! Windows implementation of the OS integration layer.

use std::os::windows::process::CommandExt as _;
use std::path::Path;
use std::process::Stdio;

use anyhow::{anyhow, bail, Context, Result};

use crate::model::{Interpreter, ServiceOperation, Shell};

/// Don't flash a console window for background child processes.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

fn find_on_path(name: &str) -> Option<std::path::PathBuf> {
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
        .split(';')
        .map(|s| s.to_lowercase())
        .collect();
    let has_ext = Path::new(name).extension().is_some();
    for dir in std::env::split_paths(&std::env::var_os("PATH")?) {
        if has_ext {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Look up `HK{CU,LM}\...\App Paths\<name>.exe`, which is how Windows resolves
/// names like "chrome" or "winword" that aren't on PATH.
fn find_app_path(name: &str) -> Option<String> {
    let exe = if name.to_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    for hive in ["HKCU", "HKLM"] {
        let key = format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
        let out = std::process::Command::new("reg")
            .args(["query", &key, "/ve"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;
        if !out.status.success() {
            continue;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if let Some(idx) = line.find("REG_SZ").or_else(|| line.find("REG_EXPAND_SZ")) {
                let value = line[idx..].split_once(char::is_whitespace).map(|x| x.1).unwrap_or("").trim();
                let value = value.trim_matches('"');
                let expanded = expand_env(value);
                if Path::new(&expanded).is_file() {
                    return Some(expanded);
                }
            }
        }
    }
    None
}

/// Expand `%VAR%` environment references; unknown references are kept as-is.
pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) if b > 0 => match std::env::var(&after[..b]) {
                Ok(v) => {
                    out.push_str(&v);
                    rest = &after[b + 1..];
                }
                Err(_) => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Launch an application, document, shortcut or `shell:` URI without waiting for it.
pub fn open_app(target: &str, args: &str, working_dir: &str) -> Result<String> {
    let target = expand_env(target.trim().trim_matches('"'));
    if target.to_lowercase().starts_with("shell:") {
        std::process::Command::new("explorer.exe").arg(&target).spawn().context("launching explorer")?;
        return Ok(format!("Opened {target}"));
    }

    let resolved = if Path::new(&target).is_file() {
        Some(std::path::PathBuf::from(&target))
    } else if !target.contains(['\\', '/']) {
        find_on_path(&target).or_else(|| find_app_path(&target).map(Into::into))
    } else {
        None
    };
    let Some(path) = resolved else {
        bail!("Application not found: {target}");
    };

    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "exe" || ext == "com" {
        let mut cmd = std::process::Command::new(&path);
        if !args.trim().is_empty() {
            cmd.raw_arg(args);
        }
        if !working_dir.trim().is_empty() {
            cmd.current_dir(working_dir);
        } else if let Some(parent) = path.parent() {
            cmd.current_dir(parent);
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
        let child = cmd.spawn().with_context(|| format!("starting {}", path.display()))?;
        Ok(format!("Started {} (pid {})", path.display(), child.id()))
    } else {
        // Documents, shortcuts, .bat files: let the shell pick the handler.
        if !args.trim().is_empty() && (ext == "bat" || ext == "cmd") {
            let mut cmd = std::process::Command::new("cmd");
            cmd.raw_arg(format!("/S /C \"start \"\" \"{}\" {}\"", path.display(), args));
            cmd.creation_flags(CREATE_NO_WINDOW).spawn()?;
        } else {
            open::that_detached(&path).with_context(|| format!("opening {}", path.display()))?;
        }
        Ok(format!("Opened {}", path.display()))
    }
}

/// Close processes by executable name. Graceful close sends WM_CLOSE (like
/// clicking ×); `force` terminates immediately. Returns a description.
pub fn close_app(process: &str, force: bool) -> Result<String> {
    let name = super::processes::normalize(process);
    if !super::processes::is_running(&name) {
        return Ok(format!("{name} is not running"));
    }
    let mut cmd = std::process::Command::new("taskkill");
    cmd.args(["/IM", &name, "/T"]);
    if force {
        cmd.arg("/F");
    }
    let out = cmd.creation_flags(CREATE_NO_WINDOW).output().context("running taskkill")?;
    let text = format!("{}{}", decode(&out.stdout), decode(&out.stderr)).trim().to_string();
    if out.status.success() {
        Ok(if text.is_empty() { format!("Closed {name}") } else { text })
    } else if !force && text.to_lowercase().contains("forcefully") {
        Err(anyhow!("{name} can only be closed forcefully. Enable \"Force close\" for this step."))
    } else {
        Err(anyhow!("Could not close {name}: {text}"))
    }
}

/// Decode console output: UTF-8 when valid, otherwise the OEM code page via lossy UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => String::from_utf8_lossy(bytes).to_string(),
    }
}

/// Build a command that runs `command` through `shell`.
pub fn shell_command(shell: Shell, command: &str) -> Result<tokio::process::Command> {
    let mut cmd = match shell {
        Shell::PowerShell => {
            let mut c = tokio::process::Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive", "-Command"]);
            c.arg(format!(
                "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $ProgressPreference = 'SilentlyContinue'; {command}"
            ));
            c
        }
        Shell::Cmd => {
            let mut c = tokio::process::Command::new("cmd.exe");
            // /V:ON enables delayed expansion, so variable values (!NAME!) are not re-parsed.
            c.raw_arg(format!("/V:ON /S /C \"chcp 65001 >nul & {command}\""));
            c
        }
        Shell::Sh | Shell::Bash => {
            // Git Bash / WSL bash if installed.
            let mut c = tokio::process::Command::new("bash");
            c.args(["-c", command]);
            c
        }
    };
    cmd.creation_flags(CREATE_NO_WINDOW);
    Ok(cmd)
}

pub fn script_command(
    interpreter: Interpreter,
    path: &str,
    args: &str,
    ps_bypass: bool,
) -> Result<tokio::process::Command> {
    if !Path::new(path).is_file() {
        bail!("Script not found: {path}");
    }
    let interpreter = match interpreter {
        Interpreter::Auto => super::detect_interpreter(path),
        other => other,
    };
    let mut cmd = match interpreter {
        Interpreter::PowerShell => {
            let mut c = tokio::process::Command::new("powershell.exe");
            c.args(["-NoProfile", "-NonInteractive"]);
            if ps_bypass {
                c.args(["-ExecutionPolicy", "Bypass"]);
            }
            c.arg("-File").arg(path);
            if !args.trim().is_empty() {
                c.raw_arg(args);
            }
            c
        }
        Interpreter::Cmd | Interpreter::Auto => {
            let mut c = tokio::process::Command::new("cmd.exe");
            c.raw_arg(format!("/S /C \"\"{path}\" {args}\""));
            c
        }
        Interpreter::Python => {
            let exe = if find_on_path("python").is_some() { "python" } else { "py" };
            let mut c = tokio::process::Command::new(exe);
            c.arg(path);
            if !args.trim().is_empty() {
                c.raw_arg(args);
            }
            c
        }
        Interpreter::Node => {
            let mut c = tokio::process::Command::new("node");
            c.arg(path);
            if !args.trim().is_empty() {
                c.raw_arg(args);
            }
            c
        }
        Interpreter::Bash => {
            let mut c = tokio::process::Command::new("bash");
            c.arg(path);
            if !args.trim().is_empty() {
                c.raw_arg(args);
            }
            c
        }
    };
    cmd.creation_flags(CREATE_NO_WINDOW);
    Ok(cmd)
}

fn service_status(name: &str) -> Option<String> {
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("(Get-Service -Name '{name}').Status")])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let s = decode(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Start/stop/restart a Windows service. Tries without elevation first; when
/// Windows denies access, asks for elevation through the standard UAC prompt.
pub async fn control_service(name: &str, op: ServiceOperation) -> Result<String> {
    if !crate::safety::valid_service_name(name) {
        bail!("Invalid service name");
    }
    let name = name.to_string();
    tokio::task::spawn_blocking(move || -> Result<String> {
        if service_status(&name).is_none() {
            bail!("Service \"{name}\" was not found");
        }
        let ps = match op {
            ServiceOperation::Start => format!("Start-Service -Name '{name}' -ErrorAction Stop"),
            ServiceOperation::Stop => format!("Stop-Service -Name '{name}' -Force -ErrorAction Stop"),
            ServiceOperation::Restart => format!("Restart-Service -Name '{name}' -Force -ErrorAction Stop"),
        };
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        let mut elevated = false;
        if !out.status.success() {
            let err = decode(&out.stderr);
            let denied = err.contains("Access is denied")
                || err.contains("PermissionDenied")
                || err.contains("cannot be opened");
            if !denied {
                bail!("{}", err.lines().next().unwrap_or("Service operation failed").trim());
            }
            // Re-run elevated (UAC prompt). The inner command is a fixed template
            // with a validated service name, never user-supplied script text.
            let wrapper = format!(
                "$p = Start-Process -FilePath powershell.exe -Verb RunAs -WindowStyle Hidden -Wait -PassThru \
                 -ArgumentList '-NoProfile','-NonInteractive','-Command',\"{}\"; exit $p.ExitCode",
                ps.replace('`', "``").replace('$', "`$").replace('"', "`\"")
            );
            let out = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &wrapper])
                .creation_flags(CREATE_NO_WINDOW)
                .output()?;
            if !out.status.success() {
                let e = decode(&out.stderr);
                if e.contains("canceled by the user") || e.contains("cancelled by the user") {
                    bail!("Administrator permission was declined");
                }
                bail!("Elevated service operation failed: {}", e.lines().next().unwrap_or("").trim());
            }
            elevated = true;
        }
        let status = service_status(&name).unwrap_or_else(|| "unknown".into());
        let expected = match op {
            ServiceOperation::Stop => "Stopped",
            _ => "Running",
        };
        if !status.eq_ignore_ascii_case(expected) && !status.to_lowercase().contains("pending") {
            bail!("Service {name} is {status} (expected {expected})");
        }
        Ok(format!(
            "{} {name}: now {status}{}",
            super::service_verb(op),
            if elevated { " (with administrator approval)" } else { "" }
        ))
    })
    .await?
}

/// Seconds since the last keyboard/mouse input in this session.
pub fn idle_seconds() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is a properly sized, initialized LASTINPUTINFO.
    let ok = unsafe { GetLastInputInfo(&mut info) };
    if ok == 0 {
        return None;
    }
    // SAFETY: GetTickCount has no preconditions.
    let now = unsafe { GetTickCount() };
    Some((now.wrapping_sub(info.dwTime) / 1000) as u64)
}

/// Name of the Wi-Fi network this PC is connected to, if any.
pub fn wifi_ssid() -> Option<String> {
    let out = std::process::Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = decode(&out.stdout);
    text.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == "SSID").then(|| v.trim().to_string()).filter(|s| !s.is_empty())
    })
}

/// Whether Windows reports internet connectivity (Network List Manager; no traffic is sent).
pub fn internet_connected() -> Option<bool> {
    use windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    // SAFETY: COM initialised on this thread; the interface is released on drop.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let nlm: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        nlm.IsConnectedToInternet().ok().map(|b| b.as_bool())
    }
}

/// (on AC power, battery percent if the PC has a battery).
pub fn power_status() -> Option<(bool, Option<u8>)> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    // SAFETY: zeroed POD struct filled in by the call.
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 {
        return None;
    }
    let on_ac = s.ACLineStatus != 0; // 1 = online, 255 = unknown (desktops)
    let battery =
        if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent == 255 { None } else { Some(s.BatteryLifePercent) };
    Some((on_ac, battery))
}

/// Apply "no console window" to a std command (used by helpers outside this module).
pub fn hide_console(cmd: &mut std::process::Command) {
    cmd.creation_flags(CREATE_NO_WINDOW);
}

pub const DEFAULT_SHELL: Shell = Shell::PowerShell;

/// Terminate a process and all of its children.
pub fn kill_tree(pid: u32) {
    let _ = std::process::Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
}

fn wide(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Mounted drives that have media: (root like `E:\`, volume label).
/// Network drives are left out; empty card readers have no volume and are skipped.
pub fn drives() -> Vec<(String, String)> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    use windows_sys::Win32::System::Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS};
    use windows_sys::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_FIXED, DRIVE_REMOVABLE};

    let mut out = Vec::new();
    // SAFETY: plain Win32 calls with valid, NUL-terminated buffers. The error mode
    // stops Windows from showing "insert a disk" dialogs for empty drives.
    unsafe {
        let mut old = 0;
        SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut old);
        let mask = GetLogicalDrives();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let root = format!("{}:\\", (b'A' + i as u8) as char);
            let w = wide(&root);
            if !matches!(GetDriveTypeW(w.as_ptr()), DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_CDROM) {
                continue;
            }
            let mut label = [0u16; 261];
            let ok = GetVolumeInformationW(
                w.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            );
            if ok == 0 {
                continue;
            }
            let len = label.iter().position(|c| *c == 0).unwrap_or(0);
            out.push((root, String::from_utf16_lossy(&label[..len])));
        }
        SetThreadErrorMode(old, std::ptr::null_mut());
    }
    out
}

mod session {
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Power::RegisterSuspendResumeNotification;
    use windows_sys::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    use crate::model::SessionEvent;

    static CALLBACK: OnceLock<fn(SessionEvent)> = OnceLock::new();
    static LAST: Mutex<Option<(SessionEvent, Instant)>> = Mutex::new(None);

    /// Start the listener thread once per process. Returns whether it is running.
    pub fn start(cb: fn(SessionEvent)) -> bool {
        static STARTED: OnceLock<bool> = OnceLock::new();
        *STARTED.get_or_init(|| {
            let _ = CALLBACK.set(cb);
            let (tx, rx) = std::sync::mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("session-events".into())
                // SAFETY: the thread owns its hidden window and message loop.
                .spawn(move || unsafe { run(tx) })
                .is_ok();
            spawned && rx.recv_timeout(Duration::from_secs(5)).unwrap_or(false)
        })
    }

    /// A hidden top-level window: power broadcasts only reach top-level windows,
    /// and session (lock/unlock) notifications need a window to be delivered to.
    unsafe fn run(ready: std::sync::mpsc::Sender<bool>) {
        let class = super::wide("SmartSchedulerSessionEvents");
        let hinst = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            let _ = ready.send(false);
            return;
        }
        let session_ok = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) != 0;
        // Also delivers suspend/resume on Modern Standby PCs.
        RegisterSuspendResumeNotification(hwnd, DEVICE_NOTIFY_WINDOW_HANDLE);
        if !session_ok {
            log::warn!("could not register for lock/unlock notifications");
        }
        let _ = ready.send(true);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let ev = match msg {
            WM_WTSSESSION_CHANGE => match wparam as u32 {
                WTS_SESSION_LOCK => Some(SessionEvent::Lock),
                WTS_SESSION_UNLOCK => Some(SessionEvent::Unlock),
                _ => None,
            },
            WM_POWERBROADCAST => match wparam as u32 {
                PBT_APMSUSPEND => Some(SessionEvent::Sleep),
                PBT_APMRESUMEAUTOMATIC => Some(SessionEvent::Wake),
                _ => None,
            },
            _ => None,
        };
        if let Some(ev) = ev {
            // Both registrations can deliver the same transition; report it once.
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            let duplicate = last.is_some_and(|(e, t)| e == ev && t.elapsed() < Duration::from_secs(5));
            if !duplicate {
                *last = Some((ev, Instant::now()));
                drop(last);
                if let Some(cb) = CALLBACK.get() {
                    cb(ev);
                }
            }
            if msg == WM_POWERBROADCAST {
                return 1;
            }
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// Listen for lock/unlock/sleep/wake. `cb` runs on the listener thread.
pub fn start_session_listener(cb: fn(crate::model::SessionEvent)) -> bool {
    session::start(cb)
}
