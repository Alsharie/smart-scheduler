//! Domain model shared by the engine, the database and the UI (via serde).
//!
//! Everything is serialized in camelCase with an internal `type` tag so the
//! TypeScript side can mirror these types one-to-one (see `src/lib/types.ts`).

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Tasks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub triggers: Vec<Trigger>,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// Run after the task failed, e.g. to send a message. Covered by the approval.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on_failure: Vec<Step>,
    #[serde(default)]
    pub options: TaskOptions,
    /// Free labels for finding and grouping tasks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,

    // ---- Maintained by the engine; ignored when the UI saves a task. ----
    #[serde(default)]
    pub approved_hash: Option<String>,
    #[serde(default)]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_run_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_status: Option<RunStatus>,
    #[serde(default)]
    pub next_run_at: Option<DateTime<Utc>>,
    /// Computed by the engine for the UI: the current steps match the approved ones.
    #[serde(default, skip_deserializing)]
    pub approved: bool,
    /// Set when the stored task could not be read (e.g. saved by a newer version).
    /// Such a task never runs and is never overwritten; see `Db::row_to_task`.
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub load_error: Option<String>,
}

fn yes() -> bool {
    true
}

impl Task {
    /// True when the steps the user approved are exactly the steps stored now.
    pub fn is_approved(&self) -> bool {
        self.load_error.is_none() && self.approved_hash.as_deref() == Some(self.current_hash().as_str())
    }

    /// Fingerprint of everything the task executes now.
    pub fn current_hash(&self) -> String {
        crate::safety::task_hash(&self.steps, &self.on_failure)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskOptions {
    /// How many times a failing step is retried before the step counts as failed.
    #[serde(default)]
    pub retry_count: u32,
    #[serde(default = "default_retry_delay")]
    pub retry_delay_secs: u32,
    /// When the computer was off/asleep at a scheduled time, run once as soon as possible.
    #[serde(default)]
    pub run_missed: bool,
    /// Allow a new run while a previous run of the same task is still in progress.
    #[serde(default)]
    pub allow_overlap: bool,
    /// Hard limit for the whole run (0 = no limit).
    #[serde(default)]
    pub timeout_secs: u32,
    /// Last day the task runs on its own.
    #[serde(default)]
    pub ends_on: Option<NaiveDate>,
    /// Don't run on the days off listed in Settings.
    #[serde(default)]
    pub skip_days_off: bool,
    /// Further days on which this task doesn't run.
    #[serde(default)]
    pub skip_dates: Vec<DayOff>,
}

/// A day, or several in a row, on which tasks don't run on their own.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DayOff {
    #[serde(default)]
    pub name: String,
    pub from: NaiveDate,
    /// Last day, inclusive.
    pub to: NaiveDate,
    /// Same dates every year.
    #[serde(default)]
    pub yearly: bool,
}

impl DayOff {
    pub fn covers(&self, day: NaiveDate) -> bool {
        if !self.yearly {
            return (self.from..=self.to).contains(&day);
        }
        let length = self.to - self.from;
        // The range may have begun late last year.
        [day.year(), day.year() - 1].into_iter().any(|y| {
            // February 29 counts as March 1 in other years.
            let start = self.from.with_year(y).or_else(|| {
                NaiveDate::from_ymd_opt(y, self.from.month(), self.from.day() - 1).map(|d| d + Duration::days(1))
            });
            start.is_some_and(|s| (s..=s + length).contains(&day))
        })
    }
}

fn default_retry_delay() -> u32 {
    30
}

impl Default for TaskOptions {
    fn default() -> Self {
        Self {
            retry_count: 0,
            retry_delay_secs: 30,
            run_missed: false,
            allow_overlap: false,
            timeout_secs: 0,
            ends_on: None,
            skip_days_off: false,
            skip_dates: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Triggers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IntervalUnit {
    Minutes,
    Hours,
    Days,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FileEventKind {
    Any,
    Created,
    Modified,
    Removed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Metric {
    CpuPercent,
    MemoryPercent,
    DiskFreePercent,
    IdleSeconds,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Comparison {
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NetworkEvent {
    WifiConnected,
    WifiDisconnected,
    Online,
    Offline,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DriveEvent {
    Connected,
    Removed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SessionEvent {
    Lock,
    Unlock,
    Sleep,
    Wake,
}

impl SessionEvent {
    /// Run source / `{{trigger}}` value.
    pub fn source(&self) -> &'static str {
        match self {
            SessionEvent::Lock => "screen locked",
            SessionEvent::Unlock => "screen unlocked",
            SessionEvent::Sleep => "going to sleep",
            SessionEvent::Wake => "woke from sleep",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PowerEvent {
    PluggedIn,
    Unplugged,
    BatteryBelow,
}

/// When a task runs. Days of week use 0 = Sunday … 6 = Saturday.
/// Times (`HH:MM`) are wall-clock local time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Trigger {
    /// Run once at a local date-time.
    Once { at: NaiveDateTime },
    /// Run every N minutes/hours/days, aligned to `start_at` (local).
    Interval { every: u32, unit: IntervalUnit, start_at: NaiveDateTime },
    /// Every day at a time.
    Daily {
        time: NaiveTime,
        /// Further times on the same day.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more_times: Vec<NaiveTime>,
    },
    /// On selected days of the week at a time.
    Weekly {
        days: Vec<u8>,
        time: NaiveTime,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more_times: Vec<NaiveTime>,
        /// 2 = every second week, counted from the week (Sunday to Saturday) of `starts_on`.
        #[serde(default = "one")]
        every: u32,
        #[serde(default)]
        starts_on: Option<NaiveDate>,
    },
    /// On a day of the month (1-31, or -1 for the last day) at a time.
    Monthly { day: i8, time: NaiveTime },
    /// On e.g. the first Monday of the month: `week` is 1-4, or -1 for the last one.
    MonthlyWeekday { week: i8, weekday: u8, time: NaiveTime },
    /// Once a year on month/day at a time.
    Yearly { month: u8, day: u8, time: NaiveTime },
    /// Classic 5-field cron expression (min hour dom mon dow).
    Cron { expression: String },
    /// When the computer has just booted (agent started within 10 minutes of boot).
    Startup {
        #[serde(default)]
        delay_secs: u32,
    },
    /// When the user logs in (the agent is launched automatically at sign-in).
    Logon {
        #[serde(default)]
        delay_secs: u32,
    },
    /// When a process with this executable name starts.
    ProcessStarted { process: String },
    /// When a process with this executable name exits.
    ProcessStopped { process: String },
    /// When a file in a watched folder changes.
    FileChanged {
        path: String,
        #[serde(default)]
        recursive: bool,
        /// Optional filename glob, e.g. `*.pdf`.
        #[serde(default)]
        pattern: String,
        #[serde(default = "any_file_event")]
        event: FileEventKind,
    },
    /// When a system metric crosses a threshold for a sustained time.
    SystemCondition {
        metric: Metric,
        comparison: Comparison,
        threshold: f64,
        #[serde(default)]
        sustain_secs: u32,
        /// Minimum time between two firings.
        #[serde(default = "default_cooldown")]
        cooldown_secs: u32,
        /// Drive/mount for disk metrics, e.g. `C:\`.
        #[serde(default)]
        disk: String,
    },
    /// A global keyboard shortcut, e.g. `Ctrl+Alt+K`.
    Hotkey { accelerator: String },
    /// Wi-Fi joined/left (optionally a specific network) or internet up/down.
    Network {
        event: NetworkEvent,
        /// Wi-Fi network name; empty = any network.
        #[serde(default)]
        ssid: String,
    },
    /// Charger plugged in/unplugged, or battery dropping below a level.
    Power {
        event: PowerEvent,
        #[serde(default = "default_battery_threshold")]
        threshold: u8,
    },
    /// A USB stick, external disk or memory card is connected or removed.
    Drive {
        event: DriveEvent,
        /// Volume label to match; empty = any drive.
        #[serde(default)]
        label: String,
    },
    /// The screen is locked/unlocked, or the PC goes to sleep / wakes up.
    Session { event: SessionEvent },
}

fn one() -> u32 {
    1
}

fn default_battery_threshold() -> u8 {
    20
}

fn any_file_event() -> FileEventKind {
    FileEventKind::Any
}
fn default_cooldown() -> u32 {
    600
}

impl Trigger {
    /// Time-based triggers are handled by the scheduler loop; the rest by monitors.
    pub fn is_time_based(&self) -> bool {
        matches!(
            self,
            Trigger::Once { .. }
                | Trigger::Interval { .. }
                | Trigger::Daily { .. }
                | Trigger::Weekly { .. }
                | Trigger::Monthly { .. }
                | Trigger::MonthlyWeekday { .. }
                | Trigger::Yearly { .. }
                | Trigger::Cron { .. }
        )
    }

    pub fn is_event_based(&self) -> bool {
        matches!(
            self,
            Trigger::ProcessStarted { .. }
                | Trigger::ProcessStopped { .. }
                | Trigger::FileChanged { .. }
                | Trigger::SystemCondition { .. }
                | Trigger::Hotkey { .. }
                | Trigger::Network { .. }
                | Trigger::Power { .. }
                | Trigger::Drive { .. }
                | Trigger::Session { .. }
        )
    }
}

// ---------------------------------------------------------------------------
// Steps, actions and conditions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    #[serde(default)]
    pub id: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub name: String,
    pub action: Action,
    #[serde(default)]
    pub condition: Option<Condition>,
    #[serde(default)]
    pub continue_on_error: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Shell {
    PowerShell,
    Cmd,
    Sh,
    Bash,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Interpreter {
    Auto,
    PowerShell,
    Cmd,
    Python,
    Node,
    Bash,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ServiceOperation {
    Start,
    Stop,
    Restart,
}

/// Which app's windows a desktop step works with.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct WindowTarget {
    /// Executable name, e.g. `notepad.exe`. Empty = the whole screen (mouse)
    /// or whatever window is in front (keyboard).
    pub process: String,
    /// Only windows whose title contains this text; empty = any window of the app.
    pub title: String,
}

impl WindowTarget {
    pub fn is_empty(&self) -> bool {
        self.process.trim().is_empty()
    }

    pub fn describe(&self) -> String {
        if self.title.trim().is_empty() {
            self.process.clone()
        } else {
            format!("{} (window \"{}\")", self.process, self.title)
        }
    }
}

/// A button, field or label inside another app. It's found by what the app says about it
/// (id, text, kind; every part that is filled in must match), else by its picture.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ControlTarget {
    /// The app's internal id for the control. Survives language and text changes.
    pub id: String,
    /// The visible text (ignoring upper/lower case).
    pub name: String,
    /// `button`, `edit`, `text`, …; empty = any kind.
    pub kind: String,
    /// What it looks like (PNG, base64). Finds it in apps that don't describe their buttons.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub picture: String,
    /// The display scale the picture was taken at, as DPI (96 = 100 %).
    #[serde(skip_serializing_if = "is_zero")]
    pub picture_dpi: u32,
    /// Go by the picture alone, for buttons that change (Start/Stop) but keep their id.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub picture_only: bool,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl ControlTarget {
    /// Whether the app's own description of the control can be used to find it.
    pub fn has_identity(&self) -> bool {
        !(self.id.trim().is_empty() && self.name.trim().is_empty())
    }

    pub fn describe(&self) -> String {
        let kind = if self.kind.is_empty() { "control" } else { self.kind.as_str() };
        if !self.picture.is_empty() && (self.picture_only || !self.has_identity()) {
            return format!("{kind} in the picture");
        }
        match (self.name.trim(), self.id.trim()) {
            ("", id) => format!("{kind} [{id}]"),
            (name, "") => format!("{kind} \"{name}\""),
            (name, id) => format!("{kind} \"{name}\" [{id}]"),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ControlOp {
    Click,
    /// The control's text becomes the step's result.
    Read,
    SetText,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MouseOp {
    Move,
    Click,
    DoubleClick,
    RightClick,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum KeyboardOp {
    /// Type `value` as text.
    Type,
    /// Press shortcuts such as `Ctrl+S` or `Ctrl+A, Delete`.
    Press,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Action {
    OpenApp {
        path: String,
        #[serde(default)]
        args: String,
        #[serde(default)]
        working_dir: String,
    },
    CloseApp {
        process: String,
        #[serde(default)]
        force: bool,
    },
    OpenUrl {
        url: String,
    },
    RunCommand {
        command: String,
        shell: Shell,
        #[serde(default)]
        working_dir: String,
        #[serde(default)]
        timeout_secs: u32,
    },
    RunScript {
        path: String,
        #[serde(default)]
        args: String,
        #[serde(default = "auto_interpreter")]
        interpreter: Interpreter,
        #[serde(default)]
        working_dir: String,
        #[serde(default)]
        timeout_secs: u32,
    },
    CreateFile {
        path: String,
        #[serde(default)]
        content: String,
        #[serde(default)]
        overwrite: bool,
    },
    CreateFolder {
        path: String,
    },
    CopyPath {
        source: String,
        destination: String,
        #[serde(default)]
        overwrite: bool,
    },
    MovePath {
        source: String,
        destination: String,
        #[serde(default)]
        overwrite: bool,
    },
    RenamePath {
        path: String,
        new_name: String,
    },
    DeletePath {
        path: String,
        #[serde(default)]
        recursive: bool,
        /// Skip the Recycle Bin. Off by default.
        #[serde(default)]
        permanent: bool,
        /// Only delete items older than N days (0 = any age).
        #[serde(default)]
        older_than_days: u32,
    },
    Notify {
        title: String,
        #[serde(default)]
        message: String,
    },
    PlaySound {
        /// Audio file (wav/mp3/ogg/flac). Empty = built-in chime.
        #[serde(default)]
        path: String,
    },
    RunTask {
        task_id: String,
    },
    Service {
        name: String,
        operation: ServiceOperation,
    },
    Wait {
        seconds: u32,
    },
    /// A prebuilt system action (power, sound, display, maintenance, …).
    System {
        op: SystemOp,
    },
    /// Call a web API or webhook.
    HttpRequest {
        method: HttpMethod,
        url: String,
        /// One `Name: value` per line.
        #[serde(default)]
        headers: String,
        #[serde(default)]
        body: String,
        #[serde(default = "default_http_timeout")]
        timeout_secs: u32,
        /// Treat 4xx/5xx responses as a failed step.
        #[serde(default = "yes")]
        fail_on_error_status: bool,
        /// Optional file to save the response body to.
        #[serde(default)]
        save_to: String,
    },
    /// Ask the user a question in a small window; the answer is the step's output.
    Ask {
        title: String,
        #[serde(default)]
        message: String,
        /// Buttons to choose from (when `input` is off).
        #[serde(default)]
        choices: Vec<String>,
        /// Ask for typed text instead of a button choice.
        #[serde(default)]
        input: bool,
        /// Used when nobody answers within `timeout_secs`.
        #[serde(default)]
        default_answer: String,
        /// 0 = wait until answered.
        #[serde(default)]
        timeout_secs: u32,
    },
    /// Run one list of steps or another depending on a condition.
    If {
        when: Condition,
        #[serde(default)]
        then_steps: Vec<Step>,
        #[serde(default)]
        else_steps: Vec<Step>,
    },
    /// Repeat steps for every file in a folder or every line of a text.
    ForEach {
        source: LoopSource,
        #[serde(default)]
        steps: Vec<Step>,
        /// Refuse to start when there are more items than this (runaway protection).
        #[serde(default = "default_max_items")]
        max_items: u32,
    },
    /// Compress files or folders into a .zip archive.
    Zip {
        source: String,
        destination: String,
        #[serde(default)]
        overwrite: bool,
    },
    /// Extract a .zip archive into a folder.
    Unzip {
        archive: String,
        destination: String,
        #[serde(default)]
        overwrite: bool,
    },
    /// Bring an app's window to the front, wherever it is: minimized, behind
    /// others, or closed to the tray.
    ShowApp {
        window: WindowTarget,
        /// Started when the app isn't running or its window can't be brought back.
        #[serde(default)]
        launch: String,
    },
    /// Press, read or fill in a control inside another app, opening the app if needed.
    UseControl {
        window: WindowTarget,
        /// Started when the app isn't running or its window can't be brought back.
        #[serde(default)]
        launch: String,
        control: ControlTarget,
        op: ControlOp,
        /// The text for `ControlOp::SetText`.
        #[serde(default)]
        text: String,
        /// How long to wait for the control to appear.
        #[serde(default = "default_control_timeout")]
        timeout_secs: u32,
    },
    /// Move the mouse to a point and optionally click.
    Mouse {
        op: MouseOp,
        /// Pixels from the window's top-left corner, or from the main screen's
        /// when no app is given.
        x: i32,
        y: i32,
        #[serde(default)]
        window: WindowTarget,
    },
    /// Type text or press shortcuts.
    Keyboard {
        op: KeyboardOp,
        value: String,
        #[serde(default)]
        window: WindowTarget,
    },
}

fn default_control_timeout() -> u32 {
    10
}

fn default_max_items() -> u32 {
    1000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LoopSource {
    /// Files in a folder, optionally filtered by patterns like `*.pdf;*.jpg`.
    Files {
        folder: String,
        #[serde(default)]
        pattern: String,
        #[serde(default)]
        recursive: bool,
        #[serde(default)]
        include_folders: bool,
    },
    /// Each non-empty line of a text (e.g. `{{step1.output}}`).
    Lines { text: String },
}

fn default_http_timeout() -> u32 {
    30
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
}

impl HttpMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
        }
    }
}

/// Prebuilt actions that need no commands or scripts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SystemOp {
    // Power & session
    LockScreen,
    Sleep,
    Hibernate,
    SignOut,
    Shutdown {
        #[serde(default = "default_power_delay")]
        delay_secs: u32,
        #[serde(default)]
        force: bool,
    },
    Restart {
        #[serde(default = "default_power_delay")]
        delay_secs: u32,
        #[serde(default)]
        force: bool,
    },
    CancelShutdown,
    TurnOffDisplay,
    KeepAwake {
        minutes: u32,
    },
    // Sound & media
    SetVolume {
        percent: u8,
    },
    Mute,
    Unmute,
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
    Speak {
        text: String,
    },
    // Display
    SetTheme {
        dark: bool,
    },
    SetWallpaper {
        path: String,
    },
    ShowDesktop,
    // Maintenance
    EmptyRecycleBin,
    ClearTempFiles {
        #[serde(default = "default_temp_age")]
        older_than_days: u32,
    },
    FlushDns,
    // Network
    WifiDisconnect,
    WifiConnect {
        profile: String,
    },
    // Productivity
    Screenshot {
        folder: String,
    },
    OpenFolder {
        path: String,
    },
    CopyText {
        text: String,
    },
}

fn default_power_delay() -> u32 {
    60
}
fn default_temp_age() -> u32 {
    7
}

impl SystemOp {
    pub fn permission(&self) -> PermissionKind {
        match self {
            SystemOp::EmptyRecycleBin | SystemOp::ClearTempFiles { .. } => PermissionKind::Delete,
            SystemOp::Screenshot { .. } => PermissionKind::Files,
            SystemOp::OpenFolder { .. } => PermissionKind::Apps,
            SystemOp::CopyText { .. }
            | SystemOp::Speak { .. }
            | SystemOp::MediaPlayPause
            | SystemOp::MediaNext
            | SystemOp::MediaPrevious => PermissionKind::None,
            _ => PermissionKind::System,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            SystemOp::LockScreen => "Lock the screen".into(),
            SystemOp::Sleep => "Put the PC to sleep".into(),
            SystemOp::Hibernate => "Hibernate the PC".into(),
            SystemOp::SignOut => "Sign out of Windows".into(),
            SystemOp::Shutdown { delay_secs, force } => {
                format!("Shut down in {delay_secs}s{}", if *force { " (force-close apps)" } else { "" })
            }
            SystemOp::Restart { delay_secs, force } => {
                format!("Restart in {delay_secs}s{}", if *force { " (force-close apps)" } else { "" })
            }
            SystemOp::CancelShutdown => "Cancel a pending shutdown or restart".into(),
            SystemOp::TurnOffDisplay => "Turn off the display".into(),
            SystemOp::KeepAwake { minutes } => format!("Keep the PC awake for {minutes} min"),
            SystemOp::SetVolume { percent } => format!("Set volume to {percent}%"),
            SystemOp::Mute => "Mute sound".into(),
            SystemOp::Unmute => "Unmute sound".into(),
            SystemOp::MediaPlayPause => "Play / pause media".into(),
            SystemOp::MediaNext => "Next track".into(),
            SystemOp::MediaPrevious => "Previous track".into(),
            SystemOp::Speak { text } => format!("Say \"{text}\""),
            SystemOp::SetTheme { dark } => format!("Switch Windows to {} mode", if *dark { "dark" } else { "light" }),
            SystemOp::SetWallpaper { path } => format!("Set wallpaper to {path}"),
            SystemOp::ShowDesktop => "Minimize all windows".into(),
            SystemOp::EmptyRecycleBin => "Empty the Recycle Bin".into(),
            SystemOp::ClearTempFiles { older_than_days } => {
                format!("Delete temporary files older than {older_than_days} days")
            }
            SystemOp::FlushDns => "Flush the DNS cache".into(),
            SystemOp::WifiDisconnect => "Disconnect Wi-Fi".into(),
            SystemOp::WifiConnect { profile } => format!("Connect to Wi-Fi \"{profile}\""),
            SystemOp::Screenshot { folder } => format!("Save a screenshot to {folder}"),
            SystemOp::OpenFolder { path } => format!("Open folder {path}"),
            SystemOp::CopyText { text } => format!("Copy \"{text}\" to the clipboard"),
        }
    }
}

fn auto_interpreter() -> Interpreter {
    Interpreter::Auto
}

/// Permission category an action needs (see [`Permissions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionKind {
    Apps,
    Commands,
    Scripts,
    Files,
    Delete,
    Services,
    System,
    Network,
    Input,
    None,
}

impl Action {
    /// Whether the step may start a program besides what [`Self::permission`] covers.
    pub fn may_start_app(&self) -> bool {
        matches!(self, Action::UseControl { launch, .. } if !launch.trim().is_empty())
    }

    pub fn permission(&self) -> PermissionKind {
        match self {
            Action::OpenApp { .. } | Action::CloseApp { .. } => PermissionKind::Apps,
            Action::RunCommand { .. } => PermissionKind::Commands,
            Action::RunScript { .. } => PermissionKind::Scripts,
            Action::CreateFile { .. }
            | Action::CreateFolder { .. }
            | Action::CopyPath { .. }
            | Action::MovePath { .. }
            | Action::RenamePath { .. } => PermissionKind::Files,
            Action::DeletePath { .. } => PermissionKind::Delete,
            Action::Service { .. } => PermissionKind::Services,
            Action::System { op } => op.permission(),
            Action::HttpRequest { .. } => PermissionKind::Network,
            Action::Zip { .. } | Action::Unzip { .. } => PermissionKind::Files,
            Action::ShowApp { .. } => PermissionKind::Apps,
            Action::UseControl { .. } | Action::Mouse { .. } | Action::Keyboard { .. } => PermissionKind::Input,
            // Blocks check each inner step's permission when it runs.
            Action::If { .. } | Action::ForEach { .. } | Action::Ask { .. } => PermissionKind::None,
            Action::OpenUrl { .. }
            | Action::Notify { .. }
            | Action::PlaySound { .. }
            | Action::RunTask { .. }
            | Action::Wait { .. } => PermissionKind::None,
        }
    }

    /// Human-readable, exact description of what this action will execute.
    pub fn describe(&self) -> String {
        match self {
            Action::OpenApp { path, args, .. } => {
                if args.is_empty() {
                    format!("Open {path}")
                } else {
                    format!("Open {path} {args}")
                }
            }
            Action::CloseApp { process, force } => {
                format!("{} {process}", if *force { "Force-close" } else { "Close" })
            }
            Action::OpenUrl { url } => format!("Open {url}"),
            Action::RunCommand { command, shell, .. } => format!("{shell:?}: {command}"),
            Action::RunScript { path, args, .. } => format!("Run script {path} {args}").trim_end().to_string(),
            Action::CreateFile { path, .. } => format!("Create file {path}"),
            Action::CreateFolder { path } => format!("Create folder {path}"),
            Action::CopyPath { source, destination, .. } => format!("Copy {source} → {destination}"),
            Action::MovePath { source, destination, .. } => format!("Move {source} → {destination}"),
            Action::RenamePath { path, new_name } => format!("Rename {path} → {new_name}"),
            Action::DeletePath { path, permanent, .. } => {
                format!("Delete {path}{}", if *permanent { " (permanently)" } else { " (to Recycle Bin)" })
            }
            Action::Notify { title, .. } => format!("Notify \"{title}\""),
            Action::PlaySound { path } => {
                if path.is_empty() {
                    "Play chime".into()
                } else {
                    format!("Play {path}")
                }
            }
            Action::RunTask { task_id } => format!("Run task {task_id}"),
            Action::Service { name, operation } => format!("{operation:?} service {name}"),
            Action::Wait { seconds } => format!("Wait {seconds}s"),
            Action::System { op } => op.describe(),
            Action::HttpRequest { method, url, .. } => format!("{} {url}", method.as_str()),
            Action::Ask { title, .. } => format!("Ask \"{title}\""),
            Action::If { .. } => "If / otherwise".into(),
            Action::ForEach { source: LoopSource::Files { folder, pattern, .. }, .. } => {
                if pattern.trim().is_empty() {
                    format!("For each file in {folder}")
                } else {
                    format!("For each {pattern} in {folder}")
                }
            }
            Action::ForEach { source: LoopSource::Lines { .. }, .. } => "For each line".into(),
            Action::Zip { source, destination, .. } => format!("Zip {source} → {destination}"),
            Action::Unzip { archive, destination, .. } => format!("Unzip {archive} → {destination}"),
            Action::ShowApp { window, launch } => {
                if launch.trim().is_empty() {
                    format!("Show {}", window.describe())
                } else {
                    format!("Show {} (or start {launch})", window.describe())
                }
            }
            Action::UseControl { window, control, op, text, launch, .. } => {
                let (c, mut w) = (control.describe(), window.describe());
                if !launch.trim().is_empty() {
                    w = format!("{w} (or start {launch})");
                }
                match op {
                    ControlOp::Click => format!("Press {c} in {w}"),
                    ControlOp::Read => format!("Read {c} in {w}"),
                    ControlOp::SetText => format!("Enter \"{text}\" into {c} in {w}"),
                }
            }
            Action::Mouse { op, x, y, window } => {
                let verb = match op {
                    MouseOp::Move => "Move the mouse to",
                    MouseOp::Click => "Click at",
                    MouseOp::DoubleClick => "Double-click at",
                    MouseOp::RightClick => "Right-click at",
                };
                let place =
                    if window.is_empty() { "on the screen".into() } else { format!("in {}", window.describe()) };
                format!("{verb} {x}, {y} {place}")
            }
            Action::Keyboard { op, value, window } => {
                let what = match op {
                    KeyboardOp::Type => format!("Type \"{value}\""),
                    KeyboardOp::Press => format!("Press {value}"),
                };
                if window.is_empty() {
                    format!("{what} in the window in front")
                } else {
                    format!("{what} in {}", window.describe())
                }
            }
        }
    }

    /// Blocks and questions run once; retrying them would repeat whole step lists.
    pub fn is_retryable(&self) -> bool {
        !matches!(self, Action::If { .. } | Action::ForEach { .. } | Action::Ask { .. })
    }

    /// Nested step lists of a block action.
    pub fn children(&self) -> Vec<&Vec<Step>> {
        match self {
            Action::If { then_steps, else_steps, .. } => vec![then_steps, else_steps],
            Action::ForEach { steps, .. } => vec![steps],
            _ => vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Condition {
    #[serde(flatten)]
    pub check: Check,
    /// Invert the result ("run if NOT …").
    #[serde(default)]
    pub negate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Check {
    ProcessRunning {
        process: String,
    },
    PathExists {
        path: String,
    },
    TimeBetween {
        start: NaiveTime,
        end: NaiveTime,
    },
    DayOfWeek {
        days: Vec<u8>,
    },
    PreviousStepSucceeded,
    /// Compare two values; either side may use variables like `{{step1.status}}`.
    Compare {
        left: String,
        op: CompareOp,
        right: String,
    },
    /// A button, field or label is on screen in another app.
    ControlExists {
        window: WindowTarget,
        control: ControlTarget,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CompareOp {
    Equals,
    NotEquals,
    Contains,
    NotContains,
    GreaterThan,
    LessThan,
    IsEmpty,
    IsNotEmpty,
}

// ---------------------------------------------------------------------------
// Runs and logs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Success,
    /// Some steps failed but were marked "continue on error".
    Partial,
    Failed,
    Cancelled,
    /// The app/computer stopped while the run was in progress.
    Interrupted,
}

impl RunStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunStatus::Running => "running",
            RunStatus::Success => "success",
            RunStatus::Partial => "partial",
            RunStatus::Failed => "failed",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Interrupted => "interrupted",
        }
    }

    pub fn parse(s: &str) -> RunStatus {
        match s {
            "running" => RunStatus::Running,
            "success" => RunStatus::Success,
            "partial" => RunStatus::Partial,
            "cancelled" => RunStatus::Cancelled,
            "interrupted" => RunStatus::Interrupted,
            _ => RunStatus::Failed,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: i64,
    pub task_id: String,
    pub task_name: String,
    /// What started the run: "schedule", "manual", "startup", "process", …
    pub source: String,
    pub status: RunStatus,
    pub started_at: DateTime<Utc>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    pub error: Option<String>,
    pub steps_total: i64,
    pub steps_ok: i64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LogLevel {
    Info,
    Success,
    Warning,
    Error,
}

impl LogLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            LogLevel::Info => "info",
            LogLevel::Success => "success",
            LogLevel::Warning => "warning",
            LogLevel::Error => "error",
        }
    }
    pub fn parse(s: &str) -> LogLevel {
        match s {
            "success" => LogLevel::Success,
            "warning" => LogLevel::Warning,
            "error" => LogLevel::Error,
            _ => LogLevel::Info,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunLog {
    pub id: i64,
    pub run_id: i64,
    pub ts: DateTime<Utc>,
    pub level: LogLevel,
    pub step_index: Option<i64>,
    pub step_name: Option<String>,
    pub message: String,
    pub output: Option<String>,
    pub duration_ms: Option<i64>,
}

/// System-level activity (engine started, paused, task created, …).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEvent {
    pub id: i64,
    pub ts: DateTime<Utc>,
    pub level: LogLevel,
    pub message: String,
    pub task_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunFilter {
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub status: Option<RunStatus>,
    #[serde(default)]
    pub search: Option<String>,
    #[serde(default)]
    pub from: Option<DateTime<Utc>>,
    #[serde(default)]
    pub to: Option<DateTime<Utc>>,
    #[serde(default)]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: Option<u32>,
}

// ---------------------------------------------------------------------------
// Settings
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
    pub apps: bool,
    pub commands: bool,
    pub scripts: bool,
    pub files: bool,
    pub delete: bool,
    pub services: bool,
    /// Power, sound, display, theme and network actions.
    pub system: bool,
    /// Web requests (APIs, webhooks).
    pub network: bool,
    /// Use the mouse and keyboard, and press controls in other apps.
    pub input: bool,
    /// Service names that automations may start/stop.
    pub approved_services: Vec<String>,
    /// Pass `-ExecutionPolicy Bypass` when running .ps1 scripts (this process only).
    pub powershell_bypass: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            apps: true,
            commands: true,
            scripts: true,
            files: true,
            delete: true,
            services: false,
            system: true,
            network: true,
            input: true,
            approved_services: vec![],
            powershell_bypass: false,
        }
    }
}

impl Permissions {
    pub fn allows(&self, kind: PermissionKind) -> bool {
        match kind {
            PermissionKind::Apps => self.apps,
            PermissionKind::Commands => self.commands,
            PermissionKind::Scripts => self.scripts,
            PermissionKind::Files => self.files,
            PermissionKind::Delete => self.delete,
            PermissionKind::Services => self.services,
            PermissionKind::System => self.system,
            PermissionKind::Network => self.network,
            PermissionKind::Input => self.input,
            PermissionKind::None => true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "system" | "light" | "dark"
    pub theme: String,
    pub launch_at_login: bool,
    /// Closing the window keeps automations running in the tray.
    pub close_to_tray: bool,
    /// When launched at sign-in, start hidden in the tray.
    pub start_minimized: bool,
    pub notify_on_failure: bool,
    pub notify_on_success: bool,
    pub log_retention_days: u32,
    pub default_retry_count: u32,
    pub default_retry_delay_secs: u32,
    pub default_run_missed: bool,
    /// Global emergency-stop hotkey (Tauri accelerator syntax). Empty = disabled.
    pub emergency_hotkey: String,
    /// Opens the quick launcher from anywhere. Empty = disabled.
    pub launcher_hotkey: String,
    /// All automations paused (persisted across restarts).
    pub paused: bool,
    pub permissions: Permissions,
    /// Look for a new version on startup and once a day (the desktop shell does the checking).
    pub auto_check_updates: bool,
    /// Holidays and vacations; tasks with "Skip my days off" don't run on them.
    pub days_off: Vec<DayOff>,
    /// Interface language: "en" | "ar"
    pub language: String,
}

impl Settings {
    /// The text in the language the user chose for the interface.
    pub fn pick<T>(&self, english: T, arabic: T) -> T {
        if self.language == "ar" {
            arabic
        } else {
            english
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            launch_at_login: true,
            close_to_tray: true,
            start_minimized: true,
            notify_on_failure: true,
            notify_on_success: false,
            log_retention_days: 30,
            default_retry_count: 0,
            default_retry_delay_secs: 30,
            default_run_missed: true,
            emergency_hotkey: "CommandOrControl+Alt+Shift+X".into(),
            launcher_hotkey: "CommandOrControl+Alt+Space".into(),
            paused: false,
            days_off: Vec::new(),
            language: "en".into(),
            permissions: Permissions::default(),
            auto_check_updates: true,
        }
    }
}

// ---------------------------------------------------------------------------
// Dashboard / monitoring DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayActivity {
    /// Local date, YYYY-MM-DD.
    pub date: String,
    pub success: i64,
    pub failed: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total_tasks: i64,
    pub enabled_tasks: i64,
    pub needs_approval: i64,
    pub runs_today: i64,
    pub failed_today: i64,
    pub success_rate_7d: Option<f64>,
    pub avg_duration_ms_7d: Option<f64>,
    pub activity: Vec<DayActivity>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningRun {
    pub run_id: i64,
    pub task_id: String,
    pub task_name: String,
    pub started_at: DateTime<Utc>,
    pub current_step: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorStatus {
    pub task_id: String,
    pub task_name: String,
    pub trigger_index: usize,
    pub kind: String,
    pub description: String,
    pub active: bool,
    pub detail: Option<String>,
    pub last_fired_at: Option<DateTime<Utc>>,
}

/// What is under the mouse pointer, for "Pick on screen" in the editor.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PickedTarget {
    pub window: WindowTarget,
    /// The window's full title, for display.
    pub window_title: String,
    pub control: ControlTarget,
    /// The control's visible text even when it isn't used to find it.
    pub label: String,
    /// How many controls match `control` (1 = it identifies exactly one).
    pub matches: usize,
    /// How many places in the app look like `control.picture`.
    pub picture_matches: usize,
    /// Full path of the app, when it can be started from there.
    pub launch: String,
    /// Position on the screen, and from the window's top-left corner.
    pub screen_x: i32,
    pub screen_y: i32,
    pub window_x: i32,
    pub window_y: i32,
}

/// A task that was deleted but can still be brought back.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeletedTask {
    pub id: String,
    pub name: String,
    pub deleted_at: DateTime<Utc>,
}

/// What an import or restore did.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub count: usize,
    pub skipped: Vec<SkippedTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedTask {
    pub name: String,
    pub reason: String,
}

/// A question an "Ask" step is waiting on.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptRequest {
    pub id: String,
    pub run_id: i64,
    pub task_name: String,
    pub title: String,
    pub message: String,
    pub choices: Vec<String>,
    pub input: bool,
    pub default_answer: String,
    pub timeout_secs: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    pub paused: bool,
    pub started_at: DateTime<Utc>,
    pub running: Vec<RunningRun>,
}
