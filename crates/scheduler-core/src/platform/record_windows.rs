//! Watches the user's clicks and keys and turns them into steps.
//!
//! Three threads: the hooks (which must return at once or Windows drops them), the
//! recorder (which keeps noting what is under the pointer, so it knows what was clicked
//! even when the click made it disappear), and a checker that works out whether each
//! clicked button can be told apart from the others, which may take a while.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;

use super::*;
use crate::model::Action;
use crate::record::{LeftOut, Recorder, Recording};

const TICK: Duration = Duration::from_millis(30);
const GIVE_UP_AFTER: Duration = Duration::from_secs(15 * 60);
/// How far the pointer may move during a click before it counts as dragging.
const DRAG: i32 = 8;
/// An app opened from the taskbar or Start counts once it has been in front this long.
const SETTLED: Duration = Duration::from_millis(500);
/// Older observations may show something else than what was clicked.
const FRESH: Duration = Duration::from_millis(1_000);

// ------------------------------------------------------------------ hooks

#[derive(Clone, Copy)]
struct Mods {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    caps: bool,
}

enum Raw {
    Button { right: bool, down: bool, at: POINT, window: isize, corner: POINT, when: Instant },
    Key { vk: u16, scan: u32, mods: Mods, window: isize, secret: bool },
}

static SINK: Mutex<Option<Sender<Raw>>> = Mutex::new(None);
/// Whether a password field has the focus. True while unknown.
static SECRET: AtomicBool = AtomicBool::new(true);
static CAPS: AtomicBool = AtomicBool::new(false);

fn report(event: Raw) {
    if let Some(tx) = SINK.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = tx.send(event);
    }
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let button = match message.0 as u32 {
            WM_LBUTTONDOWN => Some((false, true)),
            WM_LBUTTONUP => Some((false, false)),
            WM_RBUTTONDOWN => Some((true, true)),
            WM_RBUTTONUP => Some((true, false)),
            _ => None,
        };
        if let Some((right, down)) = button {
            // Windows calls hooks with its own idea of the display scale, not this thread's.
            let _dpi = DpiScope::new();
            // SAFETY: Windows passes a valid MSLLHOOKSTRUCT for HC_ACTION.
            let at = unsafe { (*(data.0 as *const MSLLHOOKSTRUCT)).pt };
            let hwnd = root_window_at(at);
            let r = window_rect(hwnd).unwrap_or_default();
            // With swapped buttons the physical left one is the right button.
            let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
            report(Raw::Button {
                right: right != swapped,
                down,
                at,
                window: hwnd.0 as isize,
                corner: POINT { x: r.left, y: r.top },
                when: Instant::now(),
            });
        }
    }
    // SAFETY: passing the event on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(message.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: Windows passes a valid KBDLLHOOKSTRUCT for HC_ACTION.
        let k = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
        if vk == VK_CAPITAL {
            CAPS.fetch_xor(true, Ordering::SeqCst);
        }
        report(Raw::Key {
            vk: vk.0,
            scan: k.scanCode,
            mods: Mods {
                ctrl: held(VK_CONTROL),
                alt: held(VK_MENU),
                shift: held(VK_SHIFT),
                win: held(VK_LWIN) || held(VK_RWIN),
                caps: CAPS.load(Ordering::SeqCst),
            },
            window: unsafe { GetForegroundWindow() }.0 as isize,
            secret: SECRET.load(Ordering::SeqCst),
        });
    }
    // SAFETY: passing the event on unchanged.
    unsafe { CallNextHookEx(None, code, message, data) }
}

/// The hooks, for as long as this lives.
struct Hooks {
    thread: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Hooks {
    fn install() -> Result<(Self, Receiver<Raw>)> {
        let (tx, rx) = channel();
        *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        SECRET.store(true, Ordering::SeqCst);
        let (ready, started) = channel();
        let join = std::thread::spawn(move || {
            // SAFETY: the callbacks are valid for the whole program and unhooked below.
            unsafe {
                CAPS.store(GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0, Ordering::SeqCst);
                let module = GetModuleHandleW(None).ok().map(|m| m.into());
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0);
                let keys = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
                let mut msg = MSG::default();
                // Creates this thread's queue, so the stop message below can't get lost.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let problem = mouse.as_ref().err().or(keys.as_ref().err()).cloned();
                let ok = problem.is_none();
                let _ = ready.send(problem.map_or(Ok(GetCurrentThreadId()), Err));
                while ok && GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                for hook in [mouse, keys].into_iter().flatten() {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
        });
        let thread = started.recv().context("starting to record")?.context("Windows didn't allow recording")?;
        Ok((Self { thread, join: Some(join) }, rx))
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        *SINK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // SAFETY: no pointers involved.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

// ------------------------------------------------------------------ what's on the screen

/// What a window looked like while the pointer was at `pointer`.
struct Scene {
    hwnd: HWND,
    rect: RECT,
    picture: Picture,
    pointer: POINT,
    dpi: u32,
    when: Instant,
}

/// A button's picture, and the window it was cut from.
type Look = (Picture, Arc<Scene>);

/// What was under the pointer at some moment.
struct Sample {
    at: POINT,
    seen: Seen,
    when: Instant,
}

/// A click on something recognised, to be checked in the background.
struct Check {
    id: u64,
    window: WindowTarget,
    launch: String,
    label: String,
    control: ControlTarget,
    look: Option<Look>,
    /// What to do instead if the button can't be told apart.
    fallback: Action,
}

// SAFETY: the window handles inside are plain numbers for Windows, valid on any thread.
unsafe impl Send for Scene {}
unsafe impl Sync for Scene {}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: the buffer outlives the call.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The taskbar, tray, Start, search and desktop: ways to get to an app, not steps.
fn is_shell(hwnd: HWND, process: &str) -> bool {
    matches!(process, "startmenuexperiencehost.exe" | "searchhost.exe" | "searchapp.exe" | "shellexperiencehost.exe")
        || matches!(
            class_of(hwnd).as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "ForegroundStaging"
                | "Progman"
                | "WorkerW"
        )
}

enum Place {
    /// Smart Scheduler itself, or a window that's gone.
    Nothing,
    Shell,
    App {
        window: WindowTarget,
        launch: String,
    },
}

fn place(hwnd: HWND) -> Place {
    let pid = window_pid(hwnd);
    if hwnd.is_invalid() || pid == std::process::id() {
        return Place::Nothing;
    }
    let Some(process) = process_name(pid) else { return Place::Nothing };
    if is_shell(hwnd, &process) {
        return Place::Shell;
    }
    let window = window_target(hwnd, process);
    let launch = launch_path(pid, &window);
    Place::App { window, launch }
}

fn contains(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn near(a: POINT, b: POINT, by: i32) -> bool {
    (a.x - b.x).abs() <= by && (a.y - b.y).abs() <= by
}

/// The text a key press produces with the keyboard layout of the window it goes to.
fn typed(vk: u16, scan: u32, mods: Mods, window: isize) -> Option<String> {
    if vk == VK_PACKET.0 {
        return String::from_utf16(&[scan as u16]).ok();
    }
    let mut state = [0u8; 256];
    let mut hold = |k: VIRTUAL_KEY, on: bool| state[k.0 as usize] = if on { 0x80 } else { 0 };
    hold(VK_SHIFT, mods.shift);
    hold(VK_CONTROL, mods.ctrl);
    hold(VK_MENU, mods.alt);
    state[VK_CAPITAL.0 as usize] = mods.caps as u8;
    let mut buf = [0u16; 8];
    // SAFETY: valid buffers. Flag 4 leaves the user's own keyboard state alone.
    let n = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(HWND(window as *mut _), None));
        ToUnicodeEx(vk as u32, scan, &state, &mut buf, 4, Some(layout))
    };
    let text = String::from_utf16(&buf[..n.clamp(0, 8) as usize]).ok()?;
    (!text.is_empty() && !text.chars().any(char::is_control)).then_some(text)
}

// ------------------------------------------------------------------ recorder

struct LastClick {
    id: u64,
    at: POINT,
    right: bool,
    when: Instant,
    /// Pressing it twice means two presses, not a double-click.
    button: bool,
}

struct Watch {
    uia: IUIAutomation,
    recorder: Recorder,
    samples: VecDeque<Sample>,
    scenes: VecDeque<Arc<Scene>>,
    last: Option<LastClick>,
    /// The user went to the taskbar, Start or desktop; the window in front since then.
    leaving: Option<(isize, Instant)>,
    checks: Sender<Check>,
}

/// Follow the user until `stop` says so. `progress` hears about every new step.
pub fn record(stop: &dyn Fn() -> bool, progress: &mut dyn FnMut(usize, Option<&Action>)) -> Result<Recording> {
    let _dpi = DpiScope::new();
    let uia = automation()?;
    let (checks, to_check) = channel::<Check>();
    let (verdicts, checked) = channel();
    let checker = std::thread::spawn(move || {
        let _dpi = DpiScope::new();
        let Ok(uia) = automation() else { return };
        for c in to_check {
            let (id, launch) = (c.id, c.launch.clone());
            let _ = verdicts.send((id, judge(&uia, c), launch));
        }
    });
    let mut watch = Watch {
        uia,
        recorder: Recorder::default(),
        samples: VecDeque::new(),
        scenes: VecDeque::new(),
        last: None,
        leaving: None,
        checks,
    };
    let (hooks, events) = Hooks::install()?;
    let started = Instant::now();
    let mut reported = usize::MAX;
    while !stop() && started.elapsed() < GIVE_UP_AFTER {
        watch.look();
        if let Ok(e) = events.recv_timeout(TICK) {
            watch.handle(e);
            while let Ok(e) = events.try_recv() {
                watch.handle(e);
            }
        }
        watch.notice_opened_app();
        for (id, action, launch) in checked.try_iter() {
            watch.recorder.replace(id, action, &launch);
        }
        if reported != watch.recorder.len() {
            reported = watch.recorder.len();
            progress(reported, watch.recorder.last());
        }
    }
    drop(hooks);
    for e in events.try_iter() {
        watch.handle(e);
    }
    let Watch { mut recorder, checks, .. } = watch;
    drop(checks);
    // Ends when the checker is through with the clicks it was given.
    for (id, action, launch) in checked.iter() {
        recorder.replace(id, action, &launch);
    }
    let _ = checker.join();
    Ok(recorder.finish())
}

/// Whether playback will find exactly the button that was clicked.
fn judge(uia: &IUIAutomation, c: Check) -> Action {
    let Check { window, launch, label, mut control, look, fallback, .. } = c;
    let alike = |(look, scene): &Look| {
        let found = look.find_in(&scene.picture, picture::min_score(false));
        picture::contenders(found.into_iter().map(|m| (m, m.score)).collect()).len()
    };
    let by_look = look.as_ref().is_some_and(|l| alike(l) == 1);
    if control.has_identity() {
        let windows = visible_windows(&window);
        let count = |c: &ControlTarget| find_controls(uia, &windows, c).map_or(0, |f| f.len());
        let mut n = count(&control);
        if n > 1 && !control.id.is_empty() && !label.is_empty() {
            let named = ControlTarget { name: label, ..control.clone() };
            if count(&named) == 1 {
                (control, n) = (named, 1);
            }
        }
        // None left usually means that the click closed its window.
        if n > 1 && !by_look {
            return fallback;
        }
    } else if !by_look {
        return fallback;
    }
    press_action(window, launch, control)
}

fn press_action(window: WindowTarget, launch: String, control: ControlTarget) -> Action {
    Action::UseControl { window, launch, control, op: ControlOp::Click, text: String::new(), timeout_secs: 10 }
}

impl Watch {
    /// Note what's under the pointer and what its window looks like.
    fn look(&mut self) {
        // SAFETY: property read on a live element.
        let secret =
            unsafe { self.uia.GetFocusedElement().and_then(|e| e.CurrentIsPassword()) }.map_or(true, |b| b.as_bool());
        SECRET.store(secret, Ordering::SeqCst);

        let mut p = POINT::default();
        // SAFETY: `p` is a valid out pointer.
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return;
        }
        if self.samples.back().is_some_and(|s| s.at == p && s.when.elapsed() < Duration::from_millis(150)) {
            return;
        }
        let Ok(Some(seen)) = describe_at(&self.uia, p) else { return };
        let (hwnd, over) = (seen.hwnd, seen.outline.filter(|_| seen.is_button()));
        self.samples.push_back(Sample { at: p, seen, when: Instant::now() });
        if self.samples.len() > 12 {
            self.samples.pop_front();
        }
        // Buttons look different with the pointer on them, so keep pictures from before it
        // got there: one per place the pointer has been.
        let latest = self.scenes.back().filter(|s| s.hwnd == hwnd).map(|s| (near(s.pointer, p, 40), s.when.elapsed()));
        match latest {
            Some((true, age)) if over.is_some() || age < Duration::from_secs(1) => {}
            Some((true, _)) => {
                self.scenes.pop_back();
                self.take_picture(hwnd, p);
            }
            Some((false, age)) if over.is_some() || age < Duration::from_millis(150) => {}
            _ => self.take_picture(hwnd, p),
        }
    }

    fn take_picture(&mut self, hwnd: HWND, pointer: POINT) {
        let pid = window_pid(hwnd);
        let w = Win {
            hwnd,
            pid,
            process: process_name(pid).unwrap_or_default(),
            title: String::new(),
            visible: true,
            main: true,
        };
        if let Some((rect, picture)) = capture(&w) {
            let scene = Scene { hwnd, rect, picture, pointer, dpi: dpi_of(hwnd), when: Instant::now() };
            self.scenes.push_back(Arc::new(scene));
            if self.scenes.len() > 3 {
                self.scenes.pop_front();
            }
        }
    }

    fn notice_opened_app(&mut self) {
        let Some((before, since)) = self.leaving else { return };
        // SAFETY: no arguments.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0 as isize != before {
            self.leaving = Some((hwnd.0 as isize, Instant::now()));
        } else if since.elapsed() > SETTLED {
            if let Place::App { window, launch } = place(hwnd) {
                if main_window(&window).is_some() {
                    self.recorder.show(window, &launch);
                    self.leaving = None;
                }
            }
        }
    }

    fn handle(&mut self, event: Raw) {
        match event {
            Raw::Button { right, down: true, at, window, corner, when } => {
                self.click(right, at, HWND(window as *mut _), corner, when)
            }
            Raw::Button { right, down: false, at, .. } => {
                if let Some(l) = self.last.take_if(|l| l.right == right && !near(l.at, at, DRAG)) {
                    self.recorder.remove(l.id);
                    self.recorder.leave_out(LeftOut::Drags);
                }
            }
            Raw::Key { vk, scan, mods, window, secret } => self.key(vk, scan, mods, window, secret),
        }
    }

    fn click(&mut self, right: bool, at: POINT, hwnd: HWND, corner: POINT, when: Instant) {
        let previous = self.last.take();
        let (window, launch) = match place(hwnd) {
            Place::Nothing => return,
            Place::Shell => {
                self.leaving = Some((0, Instant::now()));
                return;
            }
            Place::App { window, launch } => (window, launch),
        };
        self.leaving = None;
        let mouse = |op| Action::Mouse { op, x: at.x - corner.x, y: at.y - corner.y, window: window.clone() };

        // SAFETY: no arguments.
        let double = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        if let Some(l) = previous
            .filter(|l| !right && !l.right && !l.button && near(l.at, at, 4) && when.duration_since(l.when) < double)
        {
            self.recorder.remove(l.id);
            self.recorder.click_position(mouse(MouseOp::DoubleClick), &window, &launch);
            return;
        }

        let position = mouse(if right { MouseOp::RightClick } else { MouseOp::Click });
        let seen = (!right).then(|| self.seen_before(hwnd, at, when)).flatten();
        let target = seen.as_ref().and_then(|s| self.recognise(s, at));
        let button = seen.as_ref().is_some_and(|s| s.is_button() && !matches!(s.kind, "listitem" | "treeitem"));
        let id = match target {
            Some((control, look)) => {
                let action = press_action(window.clone(), launch.clone(), control.clone());
                let id = self.recorder.press_control(action, &window.process);
                let label = seen.map(|s| s.label).unwrap_or_default();
                let fallback = position;
                let _ = self.checks.send(Check { id, window, launch, label, control, look, fallback });
                id
            }
            None => self.recorder.click_position(position, &window, &launch),
        };
        // The click may change how things look.
        self.scenes.clear();
        self.last = Some(LastClick { id, at, right, when, button });
    }

    /// What was at this point just before the click.
    fn seen_before(&self, hwnd: HWND, at: POINT, when: Instant) -> Option<Seen> {
        let covers =
            |s: &Sample| near(s.at, at, 3) || s.seen.outline.is_some_and(|r| s.seen.is_button() && contains(&r, at));
        self.samples
            .iter()
            .rev()
            .find(|s| s.seen.hwnd == hwnd && s.when <= when && when - s.when < FRESH && covers(s))
            .map(|s| s.seen.clone())
            // Too soon for the app to have changed.
            .or_else(|| {
                (when.elapsed() < Duration::from_millis(80))
                    .then(|| describe_at(&self.uia, at).ok().flatten())
                    .flatten()
            })
    }

    /// How to find what was clicked again, with its look if there is a picture.
    fn recognise(&self, s: &Seen, at: POINT) -> Option<(ControlTarget, Option<Look>)> {
        if s.is_page {
            return None;
        }
        let known = s.stands_for(at);
        // Where the pointer changes how the button looks.
        let spot = s.outline.filter(|_| s.is_button());
        let outside =
            |c: &&Arc<Scene>| area_to_remember(at, spot, c.rect, c.dpi).is_none_or(|a| !contains(&a, c.pointer));
        let of_window = || self.scenes.iter().rev().filter(|c| c.hwnd == s.hwnd);
        let scene = of_window().find(outside).or_else(|| of_window().next());
        let look = scene.and_then(|c| {
            let a = area_to_remember(at, spot, c.rect, c.dpi)?;
            let look = c.picture.crop(
                (a.left - c.rect.left) as usize,
                (a.top - c.rect.top) as usize,
                (a.right - a.left) as usize,
                (a.bottom - a.top) as usize,
            );
            (!look.is_plain()).then(|| (look, c.clone()))
        });
        // An edit field looks like whatever is in it, so only what the app says counts.
        let look = look.filter(|_| s.kind != "edit");
        let mut control = if known { s.control.clone() } else { ControlTarget::default() };
        if let Some((picture, scene)) = &look {
            if let Ok(encoded) = picture.to_base64() {
                (control.picture, control.picture_dpi) = (encoded, scene.dpi);
            }
        }
        (control.has_identity() || !control.picture.is_empty()).then_some((control, look))
    }

    fn key(&mut self, vk: u16, scan: u32, mods: Mods, window: isize, secret: bool) {
        let code = VIRTUAL_KEY(vk);
        if [VK_LWIN, VK_RWIN].contains(&code) || (code == VK_TAB && mods.alt) {
            self.leaving = Some((0, Instant::now()));
            return;
        }
        let modifiers = [
            VK_CONTROL,
            VK_LCONTROL,
            VK_RCONTROL,
            VK_SHIFT,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_MENU,
            VK_LMENU,
            VK_RMENU,
            VK_CAPITAL,
            VK_NUMLOCK,
        ];
        if modifiers.contains(&code) {
            return;
        }
        self.last = None;
        if mods.win {
            self.leaving = None;
            match crate::keys::describe(mods.ctrl, mods.alt, mods.shift, true, vk) {
                Some(k) => self.recorder.keys(&k, &WindowTarget::default(), ""),
                None => self.recorder.leave_out(LeftOut::Keys),
            }
            return;
        }
        // Typing in Start or search only leads to the app that opens next.
        let Place::App { window: target, launch } = place(HWND(window as *mut _)) else { return };
        self.leaving = None;
        // Ctrl+Alt is AltGr, which types characters on many keyboards.
        let shortcut = mods.ctrl != mods.alt;
        if let Some(text) = (!shortcut).then(|| typed(vk, scan, mods, window)).flatten() {
            self.recorder.text(&text, secret, &target, &launch);
        } else if code == VK_BACK && !mods.ctrl && !mods.alt && !mods.shift {
            self.recorder.backspace(&target, &launch);
        } else if let Some(k) = crate::keys::describe(mods.ctrl, mods.alt, mods.shift, false, vk) {
            self.recorder.keys(&k, &target, &launch);
        } else {
            self.recorder.leave_out(LeftOut::Keys);
        }
    }
}
