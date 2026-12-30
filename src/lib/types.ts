// Mirrors crates/scheduler-core/src/model.rs (serde camelCase, `type` tags).

export type IntervalUnit = "minutes" | "hours" | "days";
export type FileEventKind = "any" | "created" | "modified" | "removed";
export type Metric = "cpuPercent" | "memoryPercent" | "diskFreePercent" | "idleSeconds";
export type Comparison = "above" | "below";

/** Local wall-clock date-time "YYYY-MM-DDTHH:MM:SS" (no zone). */
export type NaiveDateTime = string;
/** "YYYY-MM-DD" */
export type NaiveDate = string;
/** "HH:MM:SS" */
export type NaiveTime = string;

export type Trigger =
  | { type: "once"; at: NaiveDateTime }
  | { type: "interval"; every: number; unit: IntervalUnit; startAt: NaiveDateTime }
  | { type: "daily"; time: NaiveTime; moreTimes?: NaiveTime[] }
  /** `every` 2 = every second week, counted from the week of `startsOn`. */
  | { type: "weekly"; days: number[]; time: NaiveTime; moreTimes?: NaiveTime[]; every?: number; startsOn?: NaiveDate | null }
  | { type: "monthly"; day: number; time: NaiveTime }
  /** `week` 1 to 4, or -1 for the last one. */
  | { type: "monthlyWeekday"; week: number; weekday: number; time: NaiveTime }
  | { type: "yearly"; month: number; day: number; time: NaiveTime }
  | { type: "cron"; expression: string }
  | { type: "startup"; delaySecs: number }
  | { type: "logon"; delaySecs: number }
  | { type: "processStarted"; process: string }
  | { type: "processStopped"; process: string }
  | { type: "fileChanged"; path: string; recursive: boolean; pattern: string; event: FileEventKind }
  | {
      type: "systemCondition";
      metric: Metric;
      comparison: Comparison;
      threshold: number;
      sustainSecs: number;
      cooldownSecs: number;
      disk: string;
    }
  | { type: "hotkey"; accelerator: string }
  | { type: "network"; event: NetworkEvent; ssid: string }
  | { type: "power"; event: PowerEvent; threshold: number }
  | { type: "drive"; event: DriveEvent; label: string }
  | { type: "session"; event: SessionEvent };

export type DriveEvent = "connected" | "removed";
export type SessionEvent = "lock" | "unlock" | "sleep" | "wake";

export type NetworkEvent = "wifiConnected" | "wifiDisconnected" | "online" | "offline";
export type PowerEvent = "pluggedIn" | "unplugged" | "batteryBelow";
export type HttpMethod = "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD";
export type CompareOp = "equals" | "notEquals" | "contains" | "notContains" | "greaterThan" | "lessThan" | "isEmpty" | "isNotEmpty";

export type TriggerType = Trigger["type"];

export type Shell = "powerShell" | "cmd" | "sh" | "bash";
export type Interpreter = "auto" | "powerShell" | "cmd" | "python" | "node" | "bash";
export type ServiceOperation = "start" | "stop" | "restart";

export type Action =
  | { type: "openApp"; path: string; args: string; workingDir: string }
  | { type: "closeApp"; process: string; force: boolean }
  | { type: "openUrl"; url: string }
  | { type: "runCommand"; command: string; shell: Shell; workingDir: string; timeoutSecs: number }
  | { type: "runScript"; path: string; args: string; interpreter: Interpreter; workingDir: string; timeoutSecs: number }
  | { type: "createFile"; path: string; content: string; overwrite: boolean }
  | { type: "createFolder"; path: string }
  | { type: "copyPath"; source: string; destination: string; overwrite: boolean }
  | { type: "movePath"; source: string; destination: string; overwrite: boolean }
  | { type: "renamePath"; path: string; newName: string }
  | { type: "deletePath"; path: string; recursive: boolean; permanent: boolean; olderThanDays: number }
  | { type: "notify"; title: string; message: string }
  | { type: "playSound"; path: string }
  | { type: "runTask"; taskId: string }
  | { type: "service"; name: string; operation: ServiceOperation }
  | { type: "wait"; seconds: number }
  | { type: "system"; op: SystemOp }
  | {
      type: "httpRequest";
      method: HttpMethod;
      url: string;
      headers: string;
      body: string;
      timeoutSecs: number;
      failOnErrorStatus: boolean;
      saveTo: string;
    }
  | { type: "ask"; title: string; message: string; choices: string[]; input: boolean; defaultAnswer: string; timeoutSecs: number }
  | { type: "if"; when: Condition; thenSteps: Step[]; elseSteps: Step[] }
  | { type: "forEach"; source: LoopSource; steps: Step[]; maxItems: number }
  | { type: "zip"; source: string; destination: string; overwrite: boolean }
  | { type: "unzip"; archive: string; destination: string; overwrite: boolean }
  | { type: "showApp"; window: WindowTarget; launch: string }
  | { type: "useControl"; window: WindowTarget; launch: string; control: ControlTarget; op: ControlOp; text: string; timeoutSecs: number }
  | { type: "mouse"; op: MouseOp; x: number; y: number; window: WindowTarget }
  | { type: "keyboard"; op: KeyboardOp; value: string; window: WindowTarget };

/** Which app's windows a desktop step works with. */
export interface WindowTarget {
  process: string;
  title: string;
}
/** A button, field or label in another app: found by id, text and kind (every filled-in part must match), else by its picture. */
export interface ControlTarget {
  id: string;
  name: string;
  kind: string;
  /** What it looks like (PNG, base64), and the display scale it was taken at. */
  picture?: string;
  pictureDpi?: number;
  /** Go by the picture alone. */
  pictureOnly?: boolean;
}
export type ControlOp = "click" | "read" | "setText";
export type MouseOp = "move" | "click" | "doubleClick" | "rightClick";
export type KeyboardOp = "type" | "press";

/** What was under the pointer when picking on screen. */
export interface PickedTarget {
  window: WindowTarget;
  windowTitle: string;
  control: ControlTarget;
  label: string;
  matches: number;
  pictureMatches: number;
  launch: string;
  screenX: number;
  screenY: number;
  windowX: number;
  windowY: number;
}

export type LoopSource =
  | { kind: "files"; folder: string; pattern: string; recursive: boolean; includeFolders: boolean }
  | { kind: "lines"; text: string };

/** Prebuilt system actions (crates/scheduler-core/src/model.rs → SystemOp). */
export type SystemOp =
  | { kind: "lockScreen" }
  | { kind: "sleep" }
  | { kind: "hibernate" }
  | { kind: "signOut" }
  | { kind: "shutdown"; delaySecs: number; force: boolean }
  | { kind: "restart"; delaySecs: number; force: boolean }
  | { kind: "cancelShutdown" }
  | { kind: "turnOffDisplay" }
  | { kind: "keepAwake"; minutes: number }
  | { kind: "setVolume"; percent: number }
  | { kind: "mute" }
  | { kind: "unmute" }
  | { kind: "mediaPlayPause" }
  | { kind: "mediaNext" }
  | { kind: "mediaPrevious" }
  | { kind: "speak"; text: string }
  | { kind: "setTheme"; dark: boolean }
  | { kind: "setWallpaper"; path: string }
  | { kind: "showDesktop" }
  | { kind: "emptyRecycleBin" }
  | { kind: "clearTempFiles"; olderThanDays: number }
  | { kind: "flushDns" }
  | { kind: "wifiDisconnect" }
  | { kind: "wifiConnect"; profile: string }
  | { kind: "screenshot"; folder: string }
  | { kind: "openFolder"; path: string }
  | { kind: "copyText"; text: string };

export type SystemOpKind = SystemOp["kind"];

export type ActionType = Action["type"];

export type Check =
  | { type: "processRunning"; process: string }
  | { type: "pathExists"; path: string }
  | { type: "timeBetween"; start: NaiveTime; end: NaiveTime }
  | { type: "dayOfWeek"; days: number[] }
  | { type: "previousStepSucceeded" }
  | { type: "compare"; left: string; op: CompareOp; right: string }
  | { type: "controlExists"; window: WindowTarget; control: ControlTarget };

export type Condition = Check & { negate: boolean };

export interface Step {
  id: string;
  enabled: boolean;
  name: string;
  action: Action;
  condition: Condition | null;
  continueOnError: boolean;
}

export interface TaskOptions {
  retryCount: number;
  retryDelaySecs: number;
  runMissed: boolean;
  allowOverlap: boolean;
  timeoutSecs: number;
  /** Last day it runs on its own. */
  endsOn?: NaiveDate | null;
  skipDaysOff?: boolean;
  skipDates?: DayOff[];
}

export interface DayOff {
  name: string;
  from: NaiveDate;
  /** Last day, inclusive. */
  to: NaiveDate;
  yearly: boolean;
}

export type RunStatus = "running" | "success" | "partial" | "failed" | "cancelled" | "interrupted";

export interface Task {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
  triggers: Trigger[];
  steps: Step[];
  /** Run when the task fails. Absent when empty, like `tags`. */
  onFailure?: Step[];
  options: TaskOptions;
  tags?: string[];
  approvedHash: string | null;
  createdAt: string | null;
  updatedAt: string | null;
  lastRunAt: string | null;
  lastStatus: RunStatus | null;
  nextRunAt: string | null;
  /** Computed by the engine: current steps match what the user approved. */
  approved?: boolean;
  /** Set when the stored task can't be read (e.g. saved by a newer version). It never runs and can't be edited. */
  loadError?: string;
}

export interface Run {
  id: number;
  taskId: string;
  taskName: string;
  source: string;
  status: RunStatus;
  startedAt: string;
  finishedAt: string | null;
  durationMs: number | null;
  error: string | null;
  stepsTotal: number;
  stepsOk: number;
}

export type LogLevel = "info" | "success" | "warning" | "error";

export interface RunLog {
  id: number;
  runId: number;
  ts: string;
  level: LogLevel;
  stepIndex: number | null;
  stepName: string | null;
  message: string;
  output: string | null;
  durationMs: number | null;
}

export interface ActivityEvent {
  id: number;
  ts: string;
  level: LogLevel;
  message: string;
  taskId: string | null;
}

export interface RunFilter {
  taskId?: string | null;
  status?: RunStatus | null;
  search?: string | null;
  from?: string | null;
  to?: string | null;
  limit?: number;
  offset?: number;
}

export interface Permissions {
  apps: boolean;
  commands: boolean;
  scripts: boolean;
  files: boolean;
  delete: boolean;
  services: boolean;
  system: boolean;
  network: boolean;
  input: boolean;
  approvedServices: string[];
  powershellBypass: boolean;
}

export interface Settings {
  theme: "system" | "light" | "dark";
  launchAtLogin: boolean;
  closeToTray: boolean;
  startMinimized: boolean;
  notifyOnFailure: boolean;
  notifyOnSuccess: boolean;
  logRetentionDays: number;
  defaultRetryCount: number;
  defaultRetryDelaySecs: number;
  defaultRunMissed: boolean;
  emergencyHotkey: string;
  launcherHotkey: string;
  paused: boolean;
  permissions: Permissions;
  autoCheckUpdates: boolean;
  daysOff: DayOff[];
  language: Language;
}

export type Language = "en" | "ar";

export interface DeletedTask {
  id: string;
  name: string;
  deletedAt: string;
}

export interface ImportReport {
  count: number;
  skipped: { name: string; reason: string }[];
}

export type LeftOut = "passwords" | "drags" | "keys" | "tooMany";

export interface Recording {
  actions: Action[];
  leftOut: LeftOut[];
}

export interface AvailableUpdate {
  version: string;
  notes: string | null;
  date: string | null;
}

export interface UpdateInfo {
  currentVersion: string;
  available: AvailableUpdate | null;
  lastChecked: string | null;
  error: string | null;
  checking: boolean;
  installing: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export interface DayActivity {
  date: string;
  success: number;
  failed: number;
}

export interface Stats {
  totalTasks: number;
  enabledTasks: number;
  needsApproval: number;
  runsToday: number;
  failedToday: number;
  successRate7d: number | null;
  avgDurationMs7d: number | null;
  activity: DayActivity[];
}

export interface RunningRun {
  runId: number;
  taskId: string;
  taskName: string;
  startedAt: string;
  currentStep: string | null;
}

export interface EngineStatus {
  paused: boolean;
  startedAt: string;
  running: RunningRun[];
}

export interface MonitorStatus {
  taskId: string;
  taskName: string;
  triggerIndex: number;
  kind: string;
  description: string;
  active: boolean;
  detail: string | null;
  lastFiredAt: string | null;
}

/** A question an "Ask" step is waiting on. */
export interface PromptRequest {
  id: string;
  runId: number;
  taskName: string;
  title: string;
  message: string;
  choices: string[];
  input: boolean;
  defaultAnswer: string;
  timeoutSecs: number;
  createdAt: string;
}

export interface AppInfo {
  version: string;
  dataDir: string;
  platform: string;
  autostartEnabled: boolean;
  idleSupported: boolean;
}
