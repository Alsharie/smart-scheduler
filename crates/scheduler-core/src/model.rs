//! Domain model shared by the engine, the database and the UI (via serde).
//!
//! Everything is serialized in camelCase with an internal `type` tag so the
//! TypeScript side can mirror these types one-to-one (see `src/lib/types.ts`).

use chrono::{DateTime, NaiveDateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Tasks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
    #[serde(default)]
    pub options: TaskOptions,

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
        self.load_error.is_none()
            && self.approved_hash.as_deref() == Some(crate::safety::approval_hash(&self.steps).as_str())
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
}

fn default_retry_delay() -> u32 {
    30
}

impl Default for TaskOptions {
    fn default() -> Self {
        Self { retry_count: 0, retry_delay_secs: 30, run_missed: false, allow_overlap: false, timeout_secs: 0 }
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
    Daily { time: NaiveTime },
    /// On selected days of the week at a time.
    Weekly { days: Vec<u8>, time: NaiveTime },
    /// On a day of the month (1-31, or -1 for the last day) at a time.
    Monthly { day: i8, time: NaiveTime },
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
    None,
}

impl Action {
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
