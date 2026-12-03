//! Prebuilt system actions (power, sound, display, maintenance, network, productivity).
//!
//! Windows uses native APIs where they exist (LockWorkStation, SetSuspendState,
//! Core Audio, SystemParametersInfo, SHEmptyRecycleBin, …) and fixed helper
//! scripts otherwise. User-supplied text is passed to helpers through
//! environment variables, never spliced into script source.

use anyhow::Result;
use tokio_util::sync::CancellationToken;

use crate::model::SystemOp;

/// Shortest allowed shutdown/restart delay, so the run can be logged first.
pub const MIN_POWER_DELAY_SECS: u32 = 5;

pub async fn run(op: &SystemOp, cancel: CancellationToken) -> Result<String> {
    imp::run(op, cancel).await
}

/// Current master volume in percent (Windows only).
#[cfg(windows)]
pub fn volume_percent() -> Result<u8> {
    imp::volume_percent()
}

/// Best-effort: abort a pending shutdown/restart (used by emergency stop).
pub fn abort_pending_shutdown() {
    imp::abort_pending_shutdown();
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt as _;
    use std::time::{Duration, Instant, SystemTime};

    use anyhow::{anyhow, bail, Context, Result};
    use tokio_util::sync::CancellationToken;

    use super::MIN_POWER_DELAY_SECS;
    use crate::model::SystemOp;
    use crate::platform::{decode, CREATE_NO_WINDOW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Run a program hidden and return its output; non-zero exit is an error.
    fn run_hidden(exe: &str, args: &[&str], raw: Option<&str>) -> Result<(i32, String)> {
        let mut cmd = std::process::Command::new(exe);
        cmd.args(args).creation_flags(CREATE_NO_WINDOW);
        if let Some(r) = raw {
            cmd.raw_arg(r);
        }
        let out = cmd.output().with_context(|| format!("starting {exe}"))?;
        let text = format!("{}{}", decode(&out.stdout), decode(&out.stderr)).trim().to_string();
        Ok((out.status.code().unwrap_or(-1), text))
    }

    fn checked(exe: &str, args: &[&str], raw: Option<&str>) -> Result<String> {
        let (code, text) = run_hidden(exe, args, raw)?;
        if code != 0 {
            bail!("{}", if text.is_empty() { format!("{exe} failed (exit code {code})") } else { text });
        }
        Ok(text)
    }

    /// A fixed PowerShell script; `env` carries any user-supplied values.
    async fn powershell(script: &'static str, env: &[(&str, String)], cancel: &CancellationToken) -> Result<String> {
        let mut cmd = tokio::process::Command::new("powershell.exe");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let child = cmd.spawn().context("starting PowerShell")?;
        let pid = child.id();
        tokio::select! {
            out = child.wait_with_output() => {
                let out = out?;
                let err = decode(&out.stderr);
                if !out.status.success() {
                    bail!("{}", err.lines().find(|l| !l.trim().is_empty()).unwrap_or("PowerShell failed").trim());
                }
                Ok(decode(&out.stdout).trim().to_string())
            }
            _ = cancel.cancelled() => {
                if let Some(pid) = pid { crate::platform::kill_tree(pid); }
                bail!("Cancelled")
            }
        }
    }

    fn press_key(vk: u16) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
        // SAFETY: synthesizes a key press/release; no pointers involved.
        unsafe {
            keybd_event(vk as u8, 0, KEYEVENTF_EXTENDEDKEY, 0);
            keybd_event(vk as u8, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, 0);
        }
    }

    fn with_volume<R>(
        f: impl FnOnce(&windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume) -> windows::core::Result<R>,
    ) -> Result<R> {
        use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
        use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
        // SAFETY: standard Core Audio sequence on a dedicated blocking thread;
        // COM objects are released when they go out of scope.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            Ok(f(&volume)?)
        }
    }

    fn broadcast_setting_change(area: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
        };
        let w = wide(area);
        let mut result = 0usize;
        // SAFETY: `w` outlives the call; the timeout prevents hanging on unresponsive windows.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                w.as_ptr() as isize,
                SMTO_ABORTIFHUNG,
                2000,
                &mut result,
            );
        }
    }

    fn power_comment(verb: &str, delay: u32) -> String {
        format!("/c \"Smart Scheduler: {verb} in {delay} seconds. Use the Cancel shutdown action or run 'shutdown /a' to stop it.\"")
    }

    pub fn abort_pending_shutdown() {
        let _ = run_hidden("shutdown", &["/a"], None);
    }

    pub fn volume_percent() -> Result<u8> {
        let level = with_volume(|v| unsafe { v.GetMasterVolumeLevelScalar() })?;
        Ok((level * 100.0).round() as u8)
    }

    pub async fn run(op: &SystemOp, cancel: CancellationToken) -> Result<String> {
        let op = op.clone();
        match op {
            SystemOp::KeepAwake { minutes } => keep_awake(minutes, cancel).await,
            SystemOp::Speak { text } => {
                powershell(
                    "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Speak($env:SS_TEXT)",
                    &[("SS_TEXT", text.clone())],
                    &cancel,
                )
                .await?;
                Ok(format!("Said \"{text}\""))
            }
            SystemOp::CopyText { text } => {
                powershell("Set-Clipboard -Value $env:SS_TEXT", &[("SS_TEXT", text)], &cancel).await?;
                Ok("Copied text to the clipboard".into())
            }
            SystemOp::ShowDesktop => {
                powershell("(New-Object -ComObject Shell.Application).MinimizeAll()", &[], &cancel).await?;
                Ok("Minimized all windows".into())
            }
            SystemOp::Screenshot { folder } => {
                std::fs::create_dir_all(&folder).with_context(|| format!("creating {folder}"))?;
                let file = std::path::Path::new(&folder)
                    .join(format!("Screenshot {}.png", chrono::Local::now().format("%Y-%m-%d %H-%M-%S")));
                powershell(
                    "Add-Type -Namespace SS -Name Dpi -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();'; \
                     [SS.Dpi]::SetProcessDPIAware() | Out-Null; \
                     Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
                     $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; \
                     $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; \
                     $g = [System.Drawing.Graphics]::FromImage($bmp); \
                     $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); \
                     $bmp.Save($env:SS_PATH, [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()",
                    &[("SS_PATH", file.to_string_lossy().to_string())],
                    &cancel,
                )
                .await?;
                Ok(format!("Saved {}", file.display()))
            }
            other => tokio::task::spawn_blocking(move || blocking(other)).await?,
        }
    }

    async fn keep_awake(minutes: u32, cancel: CancellationToken) -> Result<String> {
        use windows_sys::Win32::System::Power::{
            SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
        };
        let started = Instant::now();
        let finished = tokio::task::spawn_blocking(move || {
            // The execution state belongs to this thread, so it holds and releases it here.
            // SAFETY: plain flag call.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
            let deadline = started + Duration::from_secs(minutes as u64 * 60);
            let mut completed = true;
            while Instant::now() < deadline {
                if cancel.is_cancelled() {
                    completed = false;
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
            // SAFETY: restore normal power behaviour.
            unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            completed
        })
        .await?;
        if finished {
            Ok(format!("Kept the PC awake for {minutes} min"))
        } else {
            bail!("Cancelled")
        }
    }

    fn blocking(op: SystemOp) -> Result<String> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
        };
        Ok(match op {
            SystemOp::LockScreen => {
                // SAFETY: no arguments.
                if unsafe { windows_sys::Win32::System::Shutdown::LockWorkStation() } == 0 {
                    bail!("Windows refused to lock the screen");
                }
                "Locked the screen".into()
            }
            SystemOp::Sleep | SystemOp::Hibernate => {
                let hibernate = matches!(op, SystemOp::Hibernate);
                // SAFETY: plain call; returns after the PC wakes up again.
                let ok = unsafe { windows_sys::Win32::System::Power::SetSuspendState(hibernate, false, false) };
                if !ok {
                    bail!(if hibernate {
                        "Hibernate failed. Hibernation may be turned off on this PC (enable it with: powercfg /hibernate on)"
                    } else {
                        "Windows refused to sleep"
                    });
                }
                if hibernate {
                    "Hibernated and resumed".into()
                } else {
                    "Slept and woke up".into()
                }
            }
            SystemOp::SignOut => {
                checked("shutdown", &["/l"], None)?;
                "Signing out".into()
            }
            SystemOp::Shutdown { delay_secs, force } | SystemOp::Restart { delay_secs, force } => {
                let restart = matches!(op, SystemOp::Restart { .. });
                let delay = delay_secs.max(MIN_POWER_DELAY_SECS);
                let mut args = vec![if restart { "/r" } else { "/s" }, "/t"];
                let d = delay.to_string();
                args.push(&d);
                if force {
                    args.push("/f");
                }
                let verb = if restart { "restarting" } else { "shutting down" };
                checked("shutdown", &args, Some(&power_comment(verb, delay)))?;
                format!("{} in {delay} seconds", if restart { "Restarting" } else { "Shutting down" })
            }
            SystemOp::CancelShutdown => {
                let (code, text) = run_hidden("shutdown", &["/a"], None)?;
                match code {
                    0 => "Cancelled the pending shutdown".into(),
                    1116 => "No shutdown was pending".into(),
                    _ => bail!("{text}"),
                }
            }
            SystemOp::TurnOffDisplay => {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    PostMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
                };
                // SAFETY: asynchronous broadcast; lParam 2 = power off.
                unsafe { PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2) };
                "Turned off the display".into()
            }
            SystemOp::SetVolume { percent } => {
                let p = percent.min(100);
                with_volume(|v| unsafe {
                    v.SetMute(false, std::ptr::null())?;
                    v.SetMasterVolumeLevelScalar(p as f32 / 100.0, std::ptr::null())
                })?;
                format!("Volume set to {p}%")
            }
            SystemOp::Mute | SystemOp::Unmute => {
                let mute = matches!(op, SystemOp::Mute);
                with_volume(|v| unsafe { v.SetMute(mute, std::ptr::null()) })?;
                if mute {
                    "Muted".into()
                } else {
                    "Unmuted".into()
                }
            }
            SystemOp::MediaPlayPause => {
                press_key(VK_MEDIA_PLAY_PAUSE);
                "Sent play/pause".into()
            }
            SystemOp::MediaNext => {
                press_key(VK_MEDIA_NEXT_TRACK);
                "Sent next track".into()
            }
            SystemOp::MediaPrevious => {
                press_key(VK_MEDIA_PREV_TRACK);
                "Sent previous track".into()
            }
            SystemOp::SetTheme { dark } => {
                let value = if dark { "0" } else { "1" };
                for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
                    checked(
                        "reg",
                        &[
                            "add",
                            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                            "/v",
                            name,
                            "/t",
                            "REG_DWORD",
                            "/d",
                            value,
                            "/f",
                        ],
                        None,
                    )?;
                }
                broadcast_setting_change("ImmersiveColorSet");
                format!("Switched to {} mode", if dark { "dark" } else { "light" })
            }
            SystemOp::SetWallpaper { path } => {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
                };
                if !std::path::Path::new(&path).is_file() {
                    bail!("Image not found: {path}");
                }
                let w = wide(&path);
                // SAFETY: `w` is a NUL-terminated buffer that outlives the call.
                let ok = unsafe {
                    SystemParametersInfoW(
                        SPI_SETDESKWALLPAPER,
                        0,
                        w.as_ptr() as *mut _,
                        SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                    )
                };
                if ok == 0 {
                    bail!("Windows could not use {path} as wallpaper");
                }
                format!("Wallpaper set to {path}")
            }
            SystemOp::EmptyRecycleBin => {
                use windows_sys::Win32::UI::Shell::{
                    SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
                };
                // SAFETY: null window and root path = all drives.
                let hr = unsafe {
                    SHEmptyRecycleBinW(
                        std::ptr::null_mut(),
                        std::ptr::null(),
                        SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                    )
                };
                if hr < 0 {
                    // E_UNEXPECTED is returned when the bin is already empty.
                    if hr as u32 == 0x8000_FFFF {
                        "The Recycle Bin was already empty".into()
                    } else {
                        bail!("Could not empty the Recycle Bin (0x{:08X})", hr as u32)
                    }
                } else {
                    "Emptied the Recycle Bin".into()
                }
            }
            SystemOp::ClearTempFiles { older_than_days } => clear_temp(older_than_days)?,
            SystemOp::FlushDns => {
                checked("ipconfig", &["/flushdns"], None)?;
                "Flushed the DNS cache".into()
            }
            SystemOp::WifiDisconnect => {
                checked("netsh", &["wlan", "disconnect"], None)?;
                "Disconnected Wi-Fi".into()
            }
            SystemOp::WifiConnect { profile } => {
                if !crate::safety::valid_wifi_profile(&profile) {
                    bail!("Invalid Wi-Fi profile name");
                }
                checked("netsh", &["wlan", "connect"], Some(&format!("name=\"{profile}\"")))?;
                format!("Connecting to \"{profile}\"")
            }
            SystemOp::OpenFolder { path } => {
                if !std::path::Path::new(&path).is_dir() {
                    bail!("Folder not found: {path}");
                }
                std::process::Command::new("explorer.exe").arg(&path).spawn().context("starting Explorer")?;
                format!("Opened {path}")
            }
            SystemOp::KeepAwake { .. }
            | SystemOp::Speak { .. }
            | SystemOp::CopyText { .. }
            | SystemOp::ShowDesktop
            | SystemOp::Screenshot { .. } => {
                return Err(anyhow!("internal: async action routed to blocking path"));
            }
        })
    }

    fn clear_temp(older_than_days: u32) -> Result<String> {
        let temp = std::env::temp_dir();
        let cutoff = SystemTime::now() - Duration::from_secs(older_than_days as u64 * 86_400);
        let (mut removed, mut skipped, mut bytes) = (0u64, 0u64, 0u64);
        for entry in std::fs::read_dir(&temp).with_context(|| format!("reading {}", temp.display()))?.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.modified().map(|m| m > cutoff).unwrap_or(true) {
                continue;
            }
            let size = if meta.is_dir() { dir_size(&path) } else { meta.len() };
            let res = if meta.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            match res {
                Ok(()) => {
                    removed += 1;
                    bytes += size;
                }
                Err(_) => skipped += 1, // in use by a running program
            }
        }
        Ok(format!(
            "Removed {removed} item(s) from {} and freed {:.1} MB{}",
            temp.display(),
            bytes as f64 / 1_048_576.0,
            if skipped > 0 { format!("; {skipped} in-use item(s) skipped") } else { String::new() }
        ))
    }

    fn dir_size(p: &std::path::Path) -> u64 {
        std::fs::read_dir(p)
            .map(|rd| {
                rd.flatten()
                    .map(|e| match e.metadata() {
                        Ok(m) if m.is_dir() => dir_size(&e.path()),
                        Ok(m) => m.len(),
                        Err(_) => 0,
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
}

#[cfg(not(windows))]
mod imp {
    use anyhow::{bail, Result};
    use tokio_util::sync::CancellationToken;

    use crate::model::SystemOp;

    pub fn abort_pending_shutdown() {}

    pub async fn run(op: &SystemOp, _cancel: CancellationToken) -> Result<String> {
        match op {
            SystemOp::OpenFolder { path } => {
                open::that_detached(path)?;
                Ok(format!("Opened {path}"))
            }
            other => bail!("\"{}\" isn't available on this platform yet", other.describe()),
        }
    }
}
