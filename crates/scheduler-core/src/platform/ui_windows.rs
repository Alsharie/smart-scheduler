//! Driving other apps on Windows: finding and showing their windows (also from the
//! tray), pressing and reading their controls through UI Automation, and sending
//! mouse and keyboard input.
//!
//! Everything here blocks; call it from a blocking thread.

use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use tokio_util::sync::CancellationToken;
use windows::core::{w, Interface, BOOL, BSTR, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetMonitorInfoW,
    MonitorFromPoint, MonitorFromWindow, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, SRCCOPY,
};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::executor::MAX_CONTROL_TEXT;
use crate::model::{ControlOp, ControlTarget, KeyboardOp, MouseOp, PickedTarget, WindowTarget};
use crate::picture::{self, Picture};

const POLL: Duration = Duration::from_millis(200);
/// How long an app gets to show its window after its tray icon is clicked / it's started.
const TRAY_WAIT: Duration = Duration::from_secs(4);
const LAUNCH_WAIT: Duration = Duration::from_secs(30);
/// UI Automation calls to an app that hangs give up after this long.
const UIA_TIMEOUT_MS: u32 = 5_000;
const UIA_E_TIMEOUT: i32 = 0x8013_1505_u32 as i32;

#[path = "record_windows.rs"]
mod record;
pub use record::record;

// ------------------------------------------------------------------ helpers

/// Real pixels on every monitor while this is alive, whatever the host process uses.
struct DpiScope(DPI_AWARENESS_CONTEXT);

impl DpiScope {
    fn new() -> Self {
        // SAFETY: only changes how this thread's window calls report coordinates.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for DpiScope {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: restores the value returned by the matching call above.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// Wait, but notice a cancelled run. Errors when cancelled.
fn pause(d: Duration, cancel: &CancellationToken) -> Result<()> {
    let end = Instant::now() + d;
    loop {
        if cancel.is_cancelled() {
            bail!("Cancelled");
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        std::thread::sleep(left.min(Duration::from_millis(50)));
    }
}

/// Input can't reach apps while the lock screen or a UAC prompt is showing.
fn ensure_desktop_available() -> Result<()> {
    // SAFETY: opens and closes a handle; no pointers involved.
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                Ok(())
            }
            Err(_) => bail!("The PC is locked (or showing an administrator prompt), so other apps can't be controlled"),
        }
    }
}

/// `C:\…\app.exe` → `app.exe`, lower case.
fn process_name(pid: u32) -> Option<String> {
    process_path(pid)?.rsplit('\\').next().map(str::to_lowercase)
}

fn process_path(pid: u32) -> Option<String> {
    // SAFETY: the buffer outlives the call and `len` holds its size; the handle is closed.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Windows ignores input sent to apps running as administrator unless we are too.
fn is_out_of_reach(pid: u32) -> bool {
    unsafe fn elevated(process: HANDLE) -> Option<bool> {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut info = TOKEN_ELEVATION::default();
        let mut len = 0;
        let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
        let ok = GetTokenInformation(token, TokenElevation, Some(&mut info as *mut _ as *mut _), size, &mut len);
        let _ = CloseHandle(token);
        ok.ok().map(|_| info.TokenIsElevated != 0)
    }
    // SAFETY: handles are checked and closed; the output struct matches the requested class.
    unsafe {
        if elevated(GetCurrentProcess()).unwrap_or(false) {
            return false;
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        // Reading an administrator app's token is itself denied.
        let r = elevated(h).unwrap_or(true);
        let _ = CloseHandle(h);
        r
    }
}

fn ensure_reachable(w: &Win) -> Result<()> {
    if is_out_of_reach(w.pid) {
        bail!("{} runs as administrator, so Windows doesn't let Smart Scheduler control it", w.process);
    }
    Ok(())
}

// ------------------------------------------------------------------ windows

#[derive(Debug, Clone)]
struct Win {
    hwnd: HWND,
    pid: u32,
    process: String,
    title: String,
    visible: bool,
    /// A normal app window, i.e. one that belongs on the taskbar.
    main: bool,
}

fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the slice carries its own length.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: `r` is a valid out pointer.
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some(r)
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut v = 0u32;
    // SAFETY: DWMWA_CLOAKED writes a DWORD.
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4).is_ok() && v != 0 }
}

/// Top-level windows of a process, front to back, including hidden ones.
fn windows_of(process: &str) -> Vec<Win> {
    unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the Vec passed to EnumWindows below, which is synchronous.
        let out = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
        out.push(hwnd);
        true.into()
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call.
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    let wanted = super::processes::normalize(process);
    let mut names: std::collections::HashMap<u32, Option<String>> = Default::default();
    handles
        .into_iter()
        .filter_map(|hwnd| {
            let pid = window_pid(hwnd);
            let name = names.entry(pid).or_insert_with(|| process_name(pid)).clone()?;
            if name != wanted {
                return None;
            }
            let title = window_title(hwnd);
            // SAFETY: plain queries on a window handle; stale handles just return 0.
            let (visible, tool, owned) = unsafe {
                (
                    IsWindowVisible(hwnd).as_bool(),
                    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0,
                    GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()),
                )
            };
            let main = visible && !tool && !owned && !title.is_empty();
            Some(Win { hwnd, pid, process: name, title, visible, main })
        })
        .collect()
}

fn title_matches(w: &Win, target: &WindowTarget) -> bool {
    let t = target.title.trim().to_lowercase();
    t.is_empty() || w.title.to_lowercase().contains(&t)
}

/// The window a person would call "the app": on the taskbar, matching the title.
fn main_window(target: &WindowTarget) -> Option<Win> {
    let mut all: Vec<Win> =
        windows_of(&target.process).into_iter().filter(|w| w.main && title_matches(w, target)).collect();
    // Windows of suspended Store apps and other virtual desktops come last. Stable sort keeps z-order.
    all.sort_by_key(|w| is_cloaked(w.hwnd));
    all.into_iter().next()
}

fn is_in_front(w: &Win) -> bool {
    // SAFETY: no arguments. A dialog of the same app also counts.
    window_pid(unsafe { GetForegroundWindow() }) == w.pid
}

/// Restore a window and bring it to the front. Returns whether Windows allowed it.
fn activate(w: &Win, cancel: &CancellationToken) -> Result<bool> {
    // SAFETY: window calls on a handle we just enumerated; `none` is a valid INPUT.
    unsafe {
        if IsIconic(w.hwnd).as_bool() {
            let _ = ShowWindowAsync(w.hwnd, SW_RESTORE);
            pause(Duration::from_millis(250), cancel)?;
        }
        for _ in 0..5 {
            if is_in_front(w) {
                return Ok(true);
            }
            // Windows only lets the process that produced the last input change the front
            // window. An empty mouse event satisfies that without doing anything.
            let none = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
            SendInput(&[none], std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(w.hwnd);
            pause(POLL, cancel)?;
        }
    }
    Ok(is_in_front(w))
}

fn wait_for_window(target: &WindowTarget, limit: Duration, cancel: &CancellationToken) -> Result<Option<Win>> {
    let end = Instant::now() + limit;
    loop {
        if let Some(w) = main_window(target) {
            return Ok(Some(w));
        }
        if Instant::now() >= end {
            return Ok(None);
        }
        pause(POLL, cancel)?;
    }
}

/// Bring an app to the front: its window, else its tray icon, else start it.
pub fn show_app(target: &WindowTarget, launch: &str, cancel: &CancellationToken) -> Result<String> {
    ensure_desktop_available()?;
    let _dpi = DpiScope::new();
    let finish = |w: Win, how: &str| -> Result<String> {
        if !activate(&w, cancel)? {
            bail!("Found \"{}\", but Windows didn't let it come to the front", w.title);
        }
        Ok(format!("{how} \"{}\"", w.title))
    };

    if let Some(w) = main_window(target) {
        return finish(w, "Brought to the front:");
    }
    let running = super::processes::is_running(&target.process);
    let mut tray_note = String::new();
    if running {
        match click_tray_icon(target, cancel) {
            Ok(()) => {
                if let Some(w) = wait_for_window(target, TRAY_WAIT, cancel)? {
                    return finish(w, "Opened from the tray:");
                }
                tray_note = " Clicking its tray icon didn't open a window.".into();
            }
            Err(_) if cancel.is_cancelled() => bail!("Cancelled"),
            Err(e) => tray_note = format!(" {e}."),
        }
    }
    if launch.trim().is_empty() {
        if running {
            bail!(
                "{} is running, but no matching window is open.{tray_note} Fill in \"Start it from\" to open it that way",
                target.describe()
            );
        }
        bail!("{} isn't running. Fill in \"Start it from\" to start it", target.process);
    }
    super::open_app(launch, "", "")?;
    match wait_for_window(target, LAUNCH_WAIT, cancel)? {
        Some(w) => finish(w, "Started"),
        None => bail!("Started {launch}, but no window of {} appeared", target.describe()),
    }
}

// ------------------------------------------------------------------ UI Automation

fn automation() -> Result<IUIAutomation> {
    // SAFETY: COM is initialised on this thread first; the interface is released on drop.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL).context("starting Windows UI Automation")?;
        if let Ok(v2) = uia.cast::<IUIAutomation2>() {
            let _ = v2.SetConnectionTimeout(UIA_TIMEOUT_MS);
            let _ = v2.SetTransactionTimeout(UIA_TIMEOUT_MS);
        }
        Ok(uia)
    }
}

const KINDS: &[(&str, UIA_CONTROLTYPE_ID)] = &[
    ("button", UIA_ButtonControlTypeId),
    ("checkbox", UIA_CheckBoxControlTypeId),
    ("combobox", UIA_ComboBoxControlTypeId),
    ("edit", UIA_EditControlTypeId),
    ("link", UIA_HyperlinkControlTypeId),
    ("image", UIA_ImageControlTypeId),
    ("listitem", UIA_ListItemControlTypeId),
    ("menuitem", UIA_MenuItemControlTypeId),
    ("radio", UIA_RadioButtonControlTypeId),
    ("splitbutton", UIA_SplitButtonControlTypeId),
    ("tab", UIA_TabItemControlTypeId),
    ("text", UIA_TextControlTypeId),
    ("treeitem", UIA_TreeItemControlTypeId),
];

/// Kinds that react to a click; a label or picture inside one stands for it.
const CLICKABLE: &[&str] =
    &["button", "checkbox", "combobox", "link", "listitem", "menuitem", "radio", "splitbutton", "tab", "treeitem"];

fn kind_of(e: &IUIAutomationElement) -> &'static str {
    // SAFETY: property read on a live COM interface (as in the helpers below).
    let id = unsafe { e.CurrentControlType() }.unwrap_or_default();
    KINDS.iter().find(|(_, k)| *k == id).map_or("", |(n, _)| n)
}

fn name_of(e: &IUIAutomationElement) -> String {
    unsafe { e.CurrentName() }.map(|s| s.to_string().trim().to_string()).unwrap_or_default()
}

fn id_of(e: &IUIAutomationElement) -> String {
    unsafe { e.CurrentAutomationId() }.map(|s| s.to_string()).unwrap_or_default()
}

fn descendants(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    property: UIA_PROPERTY_ID,
    value: &str,
) -> windows::core::Result<Vec<IUIAutomationElement>> {
    // SAFETY: COM calls with owned arguments.
    unsafe {
        let cond = uia.CreatePropertyConditionEx(property, &VARIANT::from(value), PropertyConditionFlags_IgnoreCase)?;
        let found = root.FindAll(TreeScope_Descendants, &cond)?;
        (0..found.Length()?).map(|i| found.GetElement(i)).collect()
    }
}

/// Every control in the app's visible windows that matches.
fn find_controls(
    uia: &IUIAutomation,
    windows: &[Win],
    c: &ControlTarget,
) -> windows::core::Result<Vec<(Win, IUIAutomationElement)>> {
    if !c.has_identity() {
        return Ok(Vec::new());
    }
    let (id, name, kind) = (c.id.trim(), c.name.trim(), c.kind.trim());
    let (property, value) = if id.is_empty() { (UIA_NamePropertyId, name) } else { (UIA_AutomationIdPropertyId, id) };
    let mut out: Vec<(Win, IUIAutomationElement)> = Vec::new();
    for w in windows {
        // A window may close while we look; the others still count.
        // SAFETY: a stale handle returns an error.
        let Ok(root) = (unsafe { uia.ElementFromHandle(w.hwnd) }) else { continue };
        let Ok(found) = descendants(uia, &root, property, value) else { continue };
        for e in found {
            let matches = (kind.is_empty() || kind_of(&e).eq_ignore_ascii_case(kind))
                && (name.is_empty() || name_of(&e).to_lowercase() == name.to_lowercase());
            // Dialogs are listed both on their own and under their owner window.
            // SAFETY: both elements are live.
            let seen =
                || out.iter().any(|(_, o)| unsafe { uia.CompareElements(o, &e) }.is_ok_and(|same| same.as_bool()));
            if matches && !seen() {
                out.push((w.clone(), e));
            }
        }
    }
    let on_screen = |e: &IUIAutomationElement| !unsafe { e.CurrentIsOffscreen() }.is_ok_and(|o| o.as_bool());
    if out.iter().any(|(_, e)| on_screen(e)) {
        out.retain(|(_, e)| on_screen(e));
    }
    Ok(out)
}

fn visible_windows(target: &WindowTarget) -> Vec<Win> {
    windows_of(&target.process).into_iter().filter(|w| w.visible && title_matches(w, target)).collect()
}

/// Whether at least one matching control is on screen right now.
pub fn control_exists(target: &WindowTarget, control: &ControlTarget) -> Result<bool> {
    let _dpi = DpiScope::new();
    let windows = visible_windows(target);
    if !control.picture_only && !find_controls(&automation()?, &windows, control)?.is_empty() {
        return Ok(true);
    }
    if control.picture.is_empty() || windows.is_empty() {
        return Ok(false);
    }
    ensure_desktop_available()?;
    let wanted = Picture::from_base64(&control.picture).map_err(|e| anyhow!(e))?;
    let seen = || !find_picture(&windows, &wanted, control.picture_dpi).is_empty();
    if seen() {
        return Ok(true);
    }
    // Buttons look different while the pointer is on them: look again with it out of the way.
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out pointer.
    let over = unsafe { GetCursorPos(&mut p) }.is_ok() && windows.iter().any(|w| w.hwnd == root_window_at(p));
    if !over {
        return Ok(false);
    }
    park_pointer(windows[0].hwnd);
    std::thread::sleep(HOVER_FADE);
    let found = seen();
    // SAFETY: no pointers involved.
    let _ = unsafe { SetCursorPos(p.x, p.y) };
    Ok(found)
}

/// Where a control was found: as the app describes it, or by its picture.
enum Found {
    Control(Win, IUIAutomationElement),
    Spot(Win, POINT),
}

/// Press, read or fill in a control, opening the app first if its window is minimized,
/// closed to the tray or not there. Returns (message, the control's text for `Read`).
pub fn use_control(
    target: &WindowTarget,
    launch: &str,
    control: &ControlTarget,
    op: ControlOp,
    text: &str,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<(String, Option<String>)> {
    let _dpi = DpiScope::new();
    let uia = automation()?;
    let what = control.describe();
    // Reading and filling in need the app's cooperation; a picture only says where to click.
    let wanted = if op == ControlOp::Click && !control.picture.is_empty() {
        Some(Picture::from_base64(&control.picture).map_err(|e| anyhow!(e))?)
    } else {
        None
    };
    let by_picture_only = control.picture_only && wanted.is_some();
    let mut end = Instant::now() + timeout;
    let (mut opened, mut parked) = (false, false);
    let found = loop {
        let windows = visible_windows(target);
        let mut found = if by_picture_only { Vec::new() } else { find_controls(&uia, &windows, control)? };
        let count = found.len();
        // SAFETY: plain query on a window handle.
        let on_desktop = || main_window(target).is_some_and(|w| !unsafe { IsIconic(w.hwnd) }.as_bool());
        let problem = if count == 1 {
            let (w, e) = found.remove(0);
            // SAFETY: property read on a live element.
            if op == ControlOp::Read || unsafe { e.CurrentIsEnabled() }.is_ok_and(|b| b.as_bool()) {
                break Found::Control(w, e);
            }
            format!("The {what} is greyed out")
        } else if count == 0 && !opened && !on_desktop() {
            opened = true;
            if let Err(e) = show_app(target, launch, cancel) {
                // Some apps only show small windows that don't count as the app's main one.
                if cancel.is_cancelled() || visible_windows(target).is_empty() {
                    return Err(e);
                }
            }
            end = Instant::now() + timeout;
            continue;
        } else if windows.is_empty() {
            format!("{} has no open window", target.describe())
        } else {
            ensure_reachable(&windows[0])?;
            let spots = match &wanted {
                Some(p) => {
                    ensure_desktop_available()?;
                    let front = main_window(target).unwrap_or_else(|| windows[0].clone());
                    if !activate(&front, cancel)? {
                        bail!("Windows didn't let {} come to the front", front.process);
                    }
                    // Buttons look different while the pointer is on them, which could leave a
                    // similar one as the only match.
                    if !parked {
                        parked = true;
                        park_pointer(front.hwnd);
                        pause(HOVER_FADE, cancel)?;
                    }
                    find_picture(&visible_windows(target), p, control.picture_dpi)
                }
                None => Vec::new(),
            };
            match (spots.len(), count) {
                (1, _) => {
                    let (w, p) = spots.into_iter().next().expect("one spot");
                    break Found::Spot(w, p);
                }
                (0, 0) => format!("Couldn't find the {what} in {}", target.describe()),
                // Never guess which one was meant.
                (0, n) => {
                    format!("{n} controls match {what} in {}. Pick it again or add its text or kind", target.describe())
                }
                (n, _) => format!("{n} places in {} look like the {what}, so nothing was pressed", target.describe()),
            }
        };
        if Instant::now() >= end {
            bail!("{problem}");
        }
        pause(POLL, cancel)?;
    };
    if cancel.is_cancelled() {
        bail!("Cancelled");
    }
    let (win, element) = match found {
        Found::Control(w, e) => (w, e),
        Found::Spot(w, p) => {
            click_at(p, MouseOp::Click, Some(&w), cancel).with_context(|| format!("pressing the {what}"))?;
            return Ok((format!("Pressed the {what}, recognised by how it looks"), None));
        }
    };
    match op {
        ControlOp::Click => {
            press(&win, &element, cancel).with_context(|| format!("pressing the {what}"))?;
            Ok((format!("Pressed the {what}"), None))
        }
        ControlOp::Read => {
            let value: String = read(&element).chars().take(MAX_CONTROL_TEXT).collect();
            Ok((format!("Read the {what}: \"{value}\""), Some(value)))
        }
        ControlOp::SetText => {
            // SAFETY: pattern calls on a live element.
            unsafe {
                let v: IUIAutomationValuePattern = element.GetCurrentPatternAs(UIA_ValuePatternId).map_err(|_| {
                    anyhow!("The {what} can't be filled in directly. Press it, then use \"Type or press keys\"")
                })?;
                if v.CurrentIsReadOnly().is_ok_and(|b| b.as_bool()) {
                    bail!("The {what} is read-only");
                }
                v.SetValue(&BSTR::from(text)).with_context(|| format!("filling in the {what}"))?;
            }
            Ok((format!("Filled in the {what}"), None))
        }
    }
}

/// Activate a control the way its app intends, or with a real click if it offers no way.
fn press(win: &Win, e: &IUIAutomationElement, cancel: &CancellationToken) -> Result<()> {
    // SAFETY: pattern calls on a live element.
    let direct = unsafe {
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
            Some(p.Invoke())
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            Some(p.Toggle())
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId) {
            Some(p.Select())
        } else if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId) {
            let open = p.CurrentExpandCollapseState().is_ok_and(|s| s == ExpandCollapseState_Expanded);
            Some(if open { p.Collapse() } else { p.Expand() })
        } else {
            None
        }
    };
    match direct {
        Some(Ok(())) => return Ok(()),
        // The app is busy handling the press, typically because it opened a dialog.
        Some(Err(err)) if err.code().0 == UIA_E_TIMEOUT => return Ok(()),
        // Don't click as well: the press may have gone through.
        Some(Err(err)) => return Err(err.into()),
        None => {}
    }
    ensure_desktop_available()?;
    ensure_reachable(win)?;
    if !activate(win, cancel)? {
        bail!("Windows didn't let {} come to the front", win.process);
    }
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out pointer.
    let has_point = unsafe { e.GetClickablePoint(&mut p) }.is_ok_and(|b| b.as_bool());
    if !has_point {
        let r = unsafe { e.CurrentBoundingRectangle()? };
        if r.right <= r.left || r.bottom <= r.top {
            bail!("It isn't visible on the screen");
        }
        p = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
    }
    click_at(p, MouseOp::Click, Some(win), cancel)
}

fn read(e: &IUIAutomationElement) -> String {
    // SAFETY: pattern calls on a live element.
    unsafe {
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            if let Ok(s) = p.CurrentToggleState() {
                return if s == ToggleState_On { "on" } else { "off" }.into();
            }
        }
        if let Ok(p) = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) {
            if let Ok(v) = p.CurrentValue() {
                if !v.is_empty() {
                    return v.to_string();
                }
            }
        }
    }
    name_of(e)
}

// ------------------------------------------------------------------ tray (Windows 11)

/// What Windows remembers about a program's tray icons.
#[derive(Debug, Default)]
struct IconMemory {
    tooltips: Vec<String>,
    /// Kept next to the clock rather than in the hidden icons.
    pinned: bool,
}

fn icon_memory(process: &str) -> IconMemory {
    fn text(key: HKEY, sub: &HSTRING, value: windows::core::PCWSTR) -> Option<String> {
        let mut buf = [0u16; 1024];
        let mut size = std::mem::size_of_val(&buf) as u32;
        // SAFETY: `size` is the buffer's size in bytes; RRF_RT_REG_SZ guarantees a NUL.
        let r = unsafe {
            RegGetValueW(key, sub, value, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size))
        };
        r.is_ok().then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
    }
    fn flag(key: HKEY, sub: &HSTRING, value: windows::core::PCWSTR) -> bool {
        let mut v = 0u32;
        let mut size = 4;
        // SAFETY: RRF_RT_REG_DWORD writes exactly four bytes.
        let r = unsafe {
            RegGetValueW(key, sub, value, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut size))
        };
        r.is_ok() && v != 0
    }
    let wanted = super::processes::normalize(process);
    let mut out = IconMemory::default();
    // SAFETY: the key is closed below and the name buffer outlives each call.
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, w!("Control Panel\\NotifyIconSettings"), None, KEY_READ, &mut key).is_err()
        {
            return out;
        }
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut len, None, None, None, None).is_err() {
                break;
            }
            let sub = HSTRING::from_wide(&name[..len as usize]);
            let exe = text(key, &sub, w!("ExecutablePath")).unwrap_or_default().to_lowercase();
            if exe.rsplit('\\').next() == Some(wanted.as_str()) {
                out.tooltips.extend(text(key, &sub, w!("InitialTooltip")).filter(|t| !t.trim().is_empty()));
                out.pinned |= flag(key, &sub, w!("IsPromoted"));
            }
        }
        let _ = RegCloseKey(key);
    }
    out
}

/// Whether a tray icon's tooltip belongs to an app known by any of `hints`.
fn tooltip_matches(tooltip: &str, hints: &[String]) -> bool {
    // Tooltips often continue with a changing status, so compare the first line loosely.
    let first = |s: &str| s.lines().next().unwrap_or("").trim().to_lowercase();
    let tip = first(tooltip);
    tip.chars().count() >= 3
        && hints.iter().map(|h| first(h)).any(|h| h.chars().count() >= 3 && (tip.contains(&h) || h.contains(&tip)))
}

/// Click an app's tray icon, opening the "hidden icons" flyout if it's in there.
fn click_tray_icon(target: &WindowTarget, cancel: &CancellationToken) -> Result<()> {
    let uia = automation()?;
    let memory = icon_memory(&target.process);
    let nameless = memory.tooltips.is_empty();
    let mut hints = memory.tooltips;
    // The titles of the app's hidden windows usually resemble its tooltip.
    hints.extend(windows_of(&target.process).into_iter().filter(|w| w.title.contains(' ')).map(|w| w.title));
    hints.push(target.title.clone());
    hints.push(target.process.trim().to_lowercase().trim_end_matches(".exe").to_string());

    // SAFETY: COM and window calls with owned or static arguments.
    unsafe {
        let click_in = |class: windows::core::PCWSTR, pinned: bool| -> Result<bool> {
            let Ok(bar) = FindWindowW(class, None) else { return Ok(false) };
            let root = uia.ElementFromHandle(bar)?;
            let icons = descendants(&uia, &root, UIA_AutomationIdPropertyId, "NotifyItemIcon")?;
            let pick = |test: &dyn Fn(&str) -> bool| -> Vec<&IUIAutomationElement> {
                icons.iter().filter(|i| test(&name_of(i))).collect()
            };
            let mut hits = pick(&|name| tooltip_matches(name, &hints));
            if hits.is_empty() && nameless && memory.pinned == pinned {
                // Some apps never set a tooltip. A lone unnamed icon in the
                // part of the tray where this app's icon lives has to be it.
                hits = pick(&|name| name.is_empty());
                if hits.len() > 1 {
                    hits.clear();
                }
            }
            let Some(icon) = hits.first() else { return Ok(false) };
            if hits.len() > 1 {
                bail!("More than one tray icon looks like it belongs to {}", target.process);
            }
            icon.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke()?;
            Ok(true)
        };
        if click_in(w!("Shell_TrayWnd"), true)? {
            return Ok(());
        }
        let flyout = w!("TopLevelWindowForOverflowXamlIsland");
        let bar = FindWindowW(w!("Shell_TrayWnd"), None).context("finding the taskbar")?;
        let root = uia.ElementFromHandle(bar)?;
        // The arrow has no id of its own: it's the first plain system button in the tray.
        let arrow = descendants(&uia, &root, UIA_AutomationIdPropertyId, "SystemTrayIcon")?
            .into_iter()
            .find(|e| e.CurrentClassName().is_ok_and(|c| c == "SystemTray.NormalButton"));
        if let Some(arrow) = arrow {
            let arrow: IUIAutomationInvokePattern = arrow.GetCurrentPatternAs(UIA_InvokePatternId)?;
            let is_open = || FindWindowW(flyout, None).is_ok_and(|f| IsWindowVisible(f).as_bool());
            if !is_open() {
                arrow.Invoke()?;
            }
            for _ in 0..10 {
                pause(POLL, cancel)?;
                if is_open() && click_in(flyout, false)? {
                    return Ok(());
                }
            }
            if is_open() {
                let _ = arrow.Invoke();
            }
        }
    }
    bail!("Its tray icon wasn't found")
}

// ------------------------------------------------------------------ recognising pictures

/// How long hover effects and tooltips get to fade once the pointer has moved away.
const HOVER_FADE: Duration = Duration::from_millis(400);
/// `PW_RENDERFULLCONTENT`: include what the graphics card draws (browsers, Electron, Qt).
const FULL_CONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);

/// The scale of the monitor a window is on, as DPI.
fn dpi_of(hwnd: HWND) -> u32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: valid out pointers.
    let _ = unsafe {
        GetDpiForMonitor(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y)
    };
    x
}

/// Move the pointer to the monitor's top-left corner, out of the way of buttons.
fn park_pointer(hwnd: HWND) {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is a valid out pointer with its size set.
    unsafe {
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            let _ = SetCursorPos(info.rcMonitor.left, info.rcMonitor.top);
        }
    }
}

/// What a window looks like now, with its position. In front, that's what is on the
/// screen; otherwise the window is asked to draw itself.
fn capture(w: &Win) -> Option<(RECT, Picture)> {
    let r = window_rect(w.hwnd)?;
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    if !(1..=16_384).contains(&width) || !(1..=16_384).contains(&height) {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // rows from the top
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: every handle is released below; `bgra` holds width × height 32-bit pixels.
    let ok = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(memory, bitmap.into());
        let drawn = if is_in_front(w) {
            BitBlt(memory, 0, 0, width, height, Some(screen), r.left, r.top, SRCCOPY).is_ok()
        } else {
            PrintWindow(w.hwnd, memory, FULL_CONTENT).as_bool()
        };
        SelectObject(memory, before);
        let lines =
            GetDIBits(memory, bitmap, 0, height as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        drawn && lines == height
    };
    let rgb = bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    ok.then_some((r, Picture { width: width as usize, height: height as usize, rgb }))
}

/// The centres of all places in these windows that look like `wanted`.
fn find_picture(windows: &[Win], wanted: &Picture, taken_at_dpi: u32) -> Vec<(Win, POINT)> {
    let mut hits: Vec<((Win, POINT), f64)> = Vec::new();
    for w in windows {
        // SAFETY: plain query on a window handle.
        if unsafe { IsIconic(w.hwnd) }.as_bool() || is_cloaked(w.hwnd) {
            continue;
        }
        let Some((r, scene)) = capture(w) else { continue };
        let factor = if taken_at_dpi == 0 { 1.0 } else { dpi_of(w.hwnd) as f64 / taken_at_dpi as f64 };
        let resized = (factor - 1.0).abs() > 0.01;
        let scaled = if resized { wanted.resized(factor) } else { wanted.clone() };
        for m in scaled.find_in(&scene, picture::min_score(resized)) {
            let p = POINT { x: r.left + (m.x + scaled.width / 2) as i32, y: r.top + (m.y + scaled.height / 2) as i32 };
            // A dialog is also visible through its owner's rectangle.
            let seen = |o: &POINT| (o.x - p.x).abs() < 4 && (o.y - p.y).abs() < 4;
            if !hits.iter().any(|((_, o), _)| seen(o)) {
                hits.push(((w.clone(), p), m.score));
            }
        }
    }
    picture::contenders(hits)
}

/// The part of a window to remember: the button itself, or the surroundings of the
/// pointer when the app doesn't say where its buttons are. `p` ends up in the middle.
fn area_to_remember(p: POINT, element: Option<RECT>, window: RECT, dpi: u32) -> Option<RECT> {
    let px = |n: i32| n * dpi as i32 / 96;
    if let Some(e) = element {
        let (w, h) = (e.right - e.left, e.bottom - e.top);
        let inside =
            e.left >= window.left && e.top >= window.top && e.right <= window.right && e.bottom <= window.bottom;
        if inside && (px(10)..=px(320)).contains(&w) && (px(10)..=px(120)).contains(&h) {
            return Some(e);
        }
    }
    let half_w = px(32).min(p.x - window.left).min(window.right - p.x);
    let half_h = px(18).min(p.y - window.top).min(window.bottom - p.y);
    (half_w >= 5 && half_h >= 5).then(|| RECT {
        left: p.x - half_w,
        top: p.y - half_h,
        right: p.x + half_w,
        bottom: p.y + half_h,
    })
}

/// Take the picture of what's under the pointer, with the pointer out of the way.
fn remember_look(w: &Win, p: POINT, element: Option<RECT>, target: &WindowTarget, out: &mut PickedTarget) {
    let dpi = dpi_of(w.hwnd);
    park_pointer(w.hwnd);
    std::thread::sleep(HOVER_FADE);
    let shot = capture(w);
    if let Some((r, scene)) = shot {
        if let Some(a) = area_to_remember(p, element, r, dpi) {
            let look = scene.crop(
                (a.left - r.left) as usize,
                (a.top - r.top) as usize,
                (a.right - a.left) as usize,
                (a.bottom - a.top) as usize,
            );
            if let (false, Ok(encoded)) = (look.is_plain(), look.to_base64()) {
                out.picture_matches = find_picture(&visible_windows(target), &look, dpi).len();
                (out.control.picture, out.control.picture_dpi) = (encoded, dpi);
            }
        }
    }
    // SAFETY: no pointers involved.
    let _ = unsafe { SetCursorPos(p.x, p.y) };
}

// ------------------------------------------------------------------ mouse and keyboard

fn send(inputs: &[INPUT]) -> Result<()> {
    // SAFETY: the slice holds initialised INPUT values of the size passed.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        bail!("Windows blocked the input. Another app may be running as administrator");
    }
    Ok(())
}

/// The top-level window at a point on the screen.
fn root_window_at(p: POINT) -> HWND {
    // SAFETY: no pointers; a null result is handled by the callers' lookups.
    unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) }
}

/// Move to a screen position and click. With `expected`, refuses to click another app
/// that happens to cover the spot.
fn click_at(p: POINT, op: MouseOp, expected: Option<&Win>, cancel: &CancellationToken) -> Result<()> {
    // SAFETY: no pointers involved.
    unsafe {
        if MonitorFromPoint(p, MONITOR_DEFAULTTONULL).is_invalid() {
            bail!("Position {}, {} is outside the screen", p.x, p.y);
        }
    }
    if op != MouseOp::Move {
        let pid = window_pid(root_window_at(p));
        let process = process_name(pid).unwrap_or_else(|| "Another app".into());
        if let Some(w) = expected.filter(|w| w.pid != pid) {
            bail!("{process} is covering that spot in {}, so nothing was clicked", w.process);
        }
        if is_out_of_reach(pid) {
            bail!("{process} runs as administrator, so Windows doesn't let Smart Scheduler click it");
        }
    }
    // SAFETY: no pointers involved.
    unsafe { SetCursorPos(p.x, p.y).context("moving the mouse")? };
    if op == MouseOp::Move {
        return Ok(());
    }
    // Let the app notice the pointer first, as menus and web pages expect.
    pause(Duration::from_millis(80), cancel)?;
    // With swapped buttons, the "main" button is the right one.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (down, up) = if (op == MouseOp::RightClick) != swapped {
        (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
    } else {
        (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
    };
    let event = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } },
    };
    for _ in 0..if op == MouseOp::DoubleClick { 2 } else { 1 } {
        send(&[event(down), event(up)])?;
    }
    Ok(())
}

/// The target app's window, brought to the front so it can receive input.
fn front_window(target: &WindowTarget, cancel: &CancellationToken) -> Result<Win> {
    let Some(w) = main_window(target) else {
        bail!("{} has no open window. Add a \"Show an app\" step before this one", target.describe());
    };
    ensure_reachable(&w)?;
    if !activate(&w, cancel)? {
        bail!("Windows didn't let {} come to the front, so no input was sent", w.process);
    }
    Ok(w)
}

pub fn mouse(op: MouseOp, x: i32, y: i32, target: &WindowTarget, cancel: &CancellationToken) -> Result<String> {
    ensure_desktop_available()?;
    let _dpi = DpiScope::new();
    let verb = match op {
        MouseOp::Move => "Moved the mouse to",
        MouseOp::Click => "Clicked at",
        MouseOp::DoubleClick => "Double-clicked at",
        MouseOp::RightClick => "Right-clicked at",
    };
    if target.is_empty() {
        click_at(POINT { x, y }, op, None, cancel)?;
        return Ok(format!("{verb} {x}, {y}"));
    }
    let w = front_window(target, cancel)?;
    let r = window_rect(w.hwnd).ok_or_else(|| anyhow!("{} closed its window", w.process))?;
    let p = POINT { x: r.left + x, y: r.top + y };
    if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom {
        bail!("Position {x}, {y} is outside the window, which is {} × {}", r.right - r.left, r.bottom - r.top);
    }
    click_at(p, op, Some(&w), cancel)?;
    Ok(format!("{verb} {x}, {y} in \"{}\"", w.title))
}

fn key_event(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, ..Default::default() },
        },
    }
}

fn chord_events(chord: &[u16]) -> Vec<INPUT> {
    let event = |vk: u16, up: bool| {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if crate::keys::is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        // Some apps read the scan code instead of the key.
        // SAFETY: no pointers involved.
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        key_event(vk, scan, flags)
    };
    let down = chord.iter().map(|&k| event(k, false));
    let up = chord.iter().rev().map(|&k| event(k, true));
    down.chain(up).collect()
}

pub fn keyboard(op: KeyboardOp, value: &str, target: &WindowTarget, cancel: &CancellationToken) -> Result<String> {
    ensure_desktop_available()?;
    let win = if target.is_empty() { None } else { Some(front_window(target, cancel)?) };
    // Text must never end up in another app because a window popped up midway.
    let check = || -> Result<()> {
        match &win {
            Some(w) if !is_in_front(w) => bail!("Another window took over, so typing into {} stopped", w.process),
            _ => Ok(()),
        }
    };
    let place = win.as_ref().map(|w| format!(" in \"{}\"", w.title)).unwrap_or_default();
    match op {
        KeyboardOp::Press => {
            for chord in crate::keys::parse(value).map_err(|e| anyhow!(e))? {
                check()?;
                send(&chord_events(&chord))?;
                pause(Duration::from_millis(60), cancel)?;
            }
            Ok(format!("Pressed {value}{place}"))
        }
        KeyboardOp::Type => {
            let text = value.replace("\r\n", "\n");
            let chars: Vec<char> = text.chars().collect();
            for chunk in chars.chunks(16) {
                check()?;
                let mut events = Vec::with_capacity(chunk.len() * 2);
                for c in chunk {
                    match c {
                        '\n' => events.extend(chord_events(&[VK_RETURN.0])),
                        '\t' => events.extend(chord_events(&[VK_TAB.0])),
                        c => {
                            for unit in c.encode_utf16(&mut [0; 2]) {
                                events.push(key_event(0, *unit, KEYEVENTF_UNICODE));
                                events.push(key_event(0, *unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                            }
                        }
                    }
                }
                send(&events)?;
                pause(Duration::from_millis(15), cancel)?;
            }
            // The text itself stays out of the log.
            Ok(format!("Typed {} characters{place}", chars.len()))
        }
    }
}

// ------------------------------------------------------------------ picking a target

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKey {
    Choose,
    Cancel,
}

/// Ctrl chooses what's under the pointer and Esc cancels. Neither clicks anything.
pub fn pick_key() -> Option<PickKey> {
    // SAFETY: no pointers involved. The high bit means "held down now".
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
    if held(VK_ESCAPE) {
        Some(PickKey::Cancel)
    } else if held(VK_CONTROL) {
        Some(PickKey::Choose)
    } else {
        None
    }
}

/// Something under the pointer, as its app describes it.
#[derive(Clone)]
struct Seen {
    hwnd: HWND,
    pid: u32,
    window: WindowTarget,
    window_title: String,
    label: String,
    kind: &'static str,
    /// A document or web page rather than one item.
    is_page: bool,
    control: ControlTarget,
    outline: Option<RECT>,
}

impl Seen {
    fn is_button(&self) -> bool {
        CLICKABLE.contains(&self.kind)
    }

    /// Whether going by the app's description, which presses the element's middle, presses
    /// what is at `p`. Something without a kind may be a surface with several buttons drawn
    /// on it; that has to be recognised by its look.
    fn stands_for(&self, p: POINT) -> bool {
        if self.is_button() || self.kind == "edit" {
            return true;
        }
        let px = |n: i32| n * dpi_of(self.hwnd) as i32 / 96;
        !self.kind.is_empty()
            && self.outline.is_some_and(|r| {
                (p.x - (r.left + r.right) / 2).abs() <= px(32) && (p.y - (r.top + r.bottom) / 2).abs() <= px(18)
            })
    }
}

fn window_target(hwnd: HWND, process: String) -> WindowTarget {
    // These host many unrelated windows, so the program alone says nothing.
    let shared = matches!(process.as_str(), "applicationframehost.exe" | "explorer.exe");
    WindowTarget { process, title: if shared { window_title(hwnd) } else { String::new() } }
}

/// What starts the app. Store apps can't be started from their file, and Explorer hosts other things.
fn launch_path(pid: u32, target: &WindowTarget) -> String {
    let path = process_path(pid).unwrap_or_default();
    if target.title.is_empty() && !path.to_lowercase().contains("\\windowsapps\\") {
        path
    } else {
        String::new()
    }
}

/// `None` over Smart Scheduler itself.
fn describe_at(uia: &IUIAutomation, p: POINT) -> Result<Option<Seen>> {
    let hwnd = root_window_at(p);
    let pid = window_pid(hwnd);
    if hwnd.is_invalid() || pid == std::process::id() {
        return Ok(None);
    }
    let Some(process) = process_name(pid) else { return Ok(None) };
    let mut seen = Seen {
        hwnd,
        pid,
        window: window_target(hwnd, process),
        window_title: window_title(hwnd),
        label: String::new(),
        kind: "",
        is_page: false,
        control: ControlTarget::default(),
        outline: None,
    };
    // SAFETY: COM calls on live interfaces.
    let Ok(mut e) = (unsafe { uia.ElementFromPoint(p) }) else { return Ok(Some(seen)) };
    if !CLICKABLE.contains(&kind_of(&e)) {
        // The pointer is usually over the label or icon inside a button.
        if let Ok(walker) = unsafe { uia.ControlViewWalker() } {
            let mut up = e.clone();
            for _ in 0..3 {
                let Ok(parent) = (unsafe { walker.GetParentElement(&up) }) else { break };
                if CLICKABLE.contains(&kind_of(&parent)) {
                    e = parent;
                    break;
                }
                up = parent;
            }
        }
    }
    seen.label = name_of(&e);
    seen.kind = kind_of(&e);
    // SAFETY: property reads on a live element.
    unsafe {
        seen.is_page = e.CurrentControlType().is_ok_and(|t| t == UIA_DocumentControlTypeId);
        seen.outline = e.CurrentBoundingRectangle().ok().filter(|r| r.right > r.left && r.bottom > r.top);
    }
    let (id, kind) = (id_of(&e), seen.kind.to_string());
    // The text may change (a clock, a counter) or be translated, so prefer the id alone.
    seen.control = if id.is_empty() {
        ControlTarget { id, name: seen.label.clone(), kind, ..Default::default() }
    } else {
        ControlTarget { id, kind, ..Default::default() }
    };
    Ok(Some(seen))
}

/// Describe what's under the pointer. `None` over Smart Scheduler itself. With
/// `verify`, also works out the smallest description that finds it again (slower).
pub fn target_at_cursor(verify: bool) -> Result<Option<PickedTarget>> {
    let _dpi = DpiScope::new();
    let mut p = POINT::default();
    // SAFETY: `p` is a valid out pointer.
    unsafe { GetCursorPos(&mut p).context("reading the mouse position")? };
    let uia = automation()?;
    let Some(seen) = describe_at(&uia, p)? else { return Ok(None) };
    let Some(r) = window_rect(seen.hwnd) else { return Ok(None) };
    let mut out = PickedTarget {
        window: seen.window.clone(),
        window_title: seen.window_title.clone(),
        control: seen.control.clone(),
        label: seen.label.clone(),
        screen_x: p.x,
        screen_y: p.y,
        window_x: p.x - r.left,
        window_y: p.y - r.top,
        ..Default::default()
    };
    if !verify {
        return Ok(Some(out));
    }
    if out.control.has_identity() {
        let windows = visible_windows(&out.window);
        let count = |c: &ControlTarget| find_controls(&uia, &windows, c).map_or(0, |f| f.len());
        out.matches = count(&out.control);
        if out.matches != 1 && !out.control.id.is_empty() && !out.label.is_empty() {
            let named = ControlTarget { name: out.label.clone(), ..out.control.clone() };
            let n = count(&named);
            if n == 1 {
                (out.control, out.matches) = (named, n);
            }
        }
    }
    finish_pick(&seen, p, &mut out);
    Ok(Some(out))
}

/// Add what the pick needs to work later: the button's look, and where the app starts from.
fn finish_pick(seen: &Seen, p: POINT, out: &mut PickedTarget) {
    let w = Win {
        hwnd: seen.hwnd,
        pid: seen.pid,
        process: seen.window.process.clone(),
        title: seen.window_title.clone(),
        visible: true,
        main: true,
    };
    // Only a button's own outline is worth remembering, not a whole page or panel.
    remember_look(&w, p, seen.outline.filter(|_| seen.is_button()), &seen.window, out);
    if !out.control.picture.is_empty() && !seen.stands_for(p) {
        out.control.picture_only = true;
    }
    out.launch = launch_path(seen.pid, &seen.window);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltips_match_loosely_but_not_blindly() {
        let hints = vec!["Music Player 2".to_string(), "musicplayer2".to_string(), String::new()];
        assert!(tooltip_matches("Music Player 2\nPlaying: 02:20", &hints));
        assert!(tooltip_matches("music player", &hints));
        assert!(!tooltip_matches("", &hints));
        assert!(!tooltip_matches("Windscribe", &hints));
        assert!(!tooltip_matches("2", &hints));
    }

    #[test]
    fn missing_apps_are_reported() {
        let ghost = WindowTarget { process: "no-such-app-ss.exe".into(), title: String::new() };
        let c = ControlTarget { name: "OK".into(), ..Default::default() };
        assert!(!control_exists(&ghost, &c).unwrap());
        let e =
            use_control(&ghost, "", &c, ControlOp::Click, "", Duration::ZERO, &CancellationToken::new()).unwrap_err();
        assert!(e.to_string().contains("isn't running"), "{e}");
    }
}
