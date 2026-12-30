import {
  AppWindow,
  Bell,
  CalendarClock,
  CalendarDays,
  CalendarRange,
  Clock,
  Copy,
  Cpu,
  FilePlus2,
  FileScan,
  FolderInput,
  FolderPlus,
  Globe,
  Hourglass,
  LogIn,
  type LucideIcon,
  PencilLine,
  Play,
  Power,
  Repeat,
  ScrollText,
  Server,
  SquareTerminal,
  Timer,
  Trash2,
  Volume2,
  Workflow,
  XSquare,
  Zap,
  Send,
  Keyboard,
  Wifi,
  BatteryCharging,
  CircleStop,
  MessageCircleQuestionMark,
  Split,
  Repeat2,
  FileArchive,
  PackageOpen,
  Usb,
  LockKeyhole,
  AppWindowMac,
  MousePointer2,
  MousePointerClick,
} from "lucide-react";
import type { Action, ActionType, Check, CompareOp, ControlTarget, Step, Task, Trigger, TriggerType, WindowTarget } from "./types";
import { formatTime, localNow } from "./format";
import { SYSTEM_OPS, describeSystemOp } from "./systemActions";

export const isWindows = navigator.userAgent.includes("Windows");

// ----------------------------------------------------------------- actions

export type Risk = "safe" | "changes" | "disruptive" | "executes" | "destructive";

export interface ActionMeta {
  label: string;
  hint: string;
  icon: LucideIcon;
  group: "Apps & web" | "Control other apps" | "Run code" | "Files" | "Feedback" | "Logic" | "Flow & system";
  risk: Risk;
  make: () => Action;
}

export const ACTIONS: Record<ActionType, ActionMeta> = {
  openApp: {
    label: "Open an application",
    hint: "Launch a program, document or shortcut",
    icon: AppWindow,
    group: "Apps & web",
    risk: "executes",
    make: () => ({ type: "openApp", path: "", args: "", workingDir: "" }),
  },
  closeApp: {
    label: "Close an application",
    hint: "Close every window of a program",
    icon: XSquare,
    group: "Apps & web",
    risk: "changes",
    make: () => ({ type: "closeApp", process: "", force: false }),
  },
  openUrl: {
    label: "Open a website",
    hint: "Open a URL in your default browser",
    icon: Globe,
    group: "Apps & web",
    risk: "safe",
    make: () => ({ type: "openUrl", url: "https://" }),
  },
  runCommand: {
    label: "Run a command",
    hint: "PowerShell or Command Prompt",
    icon: SquareTerminal,
    group: "Run code",
    risk: "executes",
    make: () => ({ type: "runCommand", command: "", shell: isWindows ? "powerShell" : "bash", workingDir: "", timeoutSecs: 300 }),
  },
  runScript: {
    label: "Run a script",
    hint: ".ps1, .bat, .py, .js, .sh",
    icon: ScrollText,
    group: "Run code",
    risk: "executes",
    make: () => ({ type: "runScript", path: "", args: "", interpreter: "auto", workingDir: "", timeoutSecs: 600 }),
  },
  createFile: {
    label: "Create a file",
    hint: "Write text to a new file",
    icon: FilePlus2,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "createFile", path: "", content: "", overwrite: false }),
  },
  createFolder: {
    label: "Create a folder",
    hint: "Including missing parent folders",
    icon: FolderPlus,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "createFolder", path: "" }),
  },
  copyPath: {
    label: "Copy files",
    hint: "Files, folders or a *.pattern",
    icon: Copy,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "copyPath", source: "", destination: "", overwrite: false }),
  },
  movePath: {
    label: "Move files",
    hint: "Files, folders or a *.pattern",
    icon: FolderInput,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "movePath", source: "", destination: "", overwrite: false }),
  },
  renamePath: {
    label: "Rename a file",
    hint: "Give a file or folder a new name",
    icon: PencilLine,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "renamePath", path: "", newName: "" }),
  },
  deletePath: {
    label: "Delete files",
    hint: "To the Recycle Bin by default",
    icon: Trash2,
    group: "Files",
    risk: "destructive",
    make: () => ({ type: "deletePath", path: "", recursive: false, permanent: false, olderThanDays: 0 }),
  },
  notify: {
    label: "Show a notification",
    hint: "A desktop notification",
    icon: Bell,
    group: "Feedback",
    risk: "safe",
    make: () => ({ type: "notify", title: "", message: "" }),
  },
  playSound: {
    label: "Play a sound",
    hint: "A chime or an audio file",
    icon: Volume2,
    group: "Feedback",
    risk: "safe",
    make: () => ({ type: "playSound", path: "" }),
  },
  wait: {
    label: "Wait",
    hint: "Pause before the next step",
    icon: Hourglass,
    group: "Flow & system",
    risk: "safe",
    make: () => ({ type: "wait", seconds: 10 }),
  },
  runTask: {
    label: "Run another workflow",
    hint: "Reuse another task's steps",
    icon: Workflow,
    group: "Flow & system",
    risk: "executes",
    make: () => ({ type: "runTask", taskId: "" }),
  },
  system: {
    label: "Prebuilt action",
    hint: "Power, sound, display and more",
    icon: Zap,
    group: "Flow & system",
    risk: "changes",
    make: () => ({ type: "system", op: { kind: "lockScreen" } }),
  },
  httpRequest: {
    label: "Send a web request",
    hint: "Call an API or webhook",
    icon: Send,
    group: "Apps & web",
    risk: "changes",
    make: () => ({ type: "httpRequest", method: "GET", url: "https://", headers: "", body: "", timeoutSecs: 30, failOnErrorStatus: true, saveTo: "" }),
  },
  ask: {
    label: "Ask me",
    hint: "A question with buttons or a text box",
    icon: MessageCircleQuestionMark,
    group: "Logic",
    risk: "safe",
    make: () => ({ type: "ask", title: "Continue?", message: "", choices: ["Yes", "No"], input: false, defaultAnswer: "", timeoutSecs: 0 }),
  },
  if: {
    label: "If / otherwise",
    hint: "Run different steps depending on a condition",
    icon: Split,
    group: "Logic",
    risk: "safe",
    make: () => ({
      type: "if",
      when: { type: "compare", left: "{{prev.output}}", op: "equals", right: "Yes", negate: false },
      thenSteps: [],
      elseSteps: [],
    }),
  },
  forEach: {
    label: "For each",
    hint: "Repeat steps for every file or line",
    icon: Repeat2,
    group: "Logic",
    risk: "safe",
    make: () => ({ type: "forEach", source: { kind: "files", folder: "", pattern: "", recursive: false, includeFolders: false }, steps: [], maxItems: 1000 }),
  },
  zip: {
    label: "Zip files",
    hint: "Compress files or a folder into a .zip",
    icon: FileArchive,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "zip", source: "", destination: "", overwrite: false }),
  },
  unzip: {
    label: "Unzip an archive",
    hint: "Extract a .zip into a folder",
    icon: PackageOpen,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "unzip", archive: "", destination: "", overwrite: false }),
  },
  showApp: {
    label: "Show an app",
    hint: "From the taskbar, the tray, or start it",
    icon: AppWindowMac,
    group: "Control other apps",
    risk: "changes",
    make: () => ({ type: "showApp", window: { process: "", title: "" }, launch: "" }),
  },
  useControl: {
    label: "Use a button or field",
    hint: "Finds it wherever the app is, and presses it",
    icon: MousePointerClick,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "useControl", window: { process: "", title: "" }, launch: "", control: { id: "", name: "", kind: "" }, op: "click", text: "", timeoutSecs: 10 }),
  },
  mouse: {
    label: "Move or click the mouse",
    hint: "At a point on the screen or in a window",
    icon: MousePointer2,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "mouse", op: "click", x: 0, y: 0, window: { process: "", title: "" } }),
  },
  keyboard: {
    label: "Type or press keys",
    hint: "Text or shortcuts like Ctrl+S",
    icon: Keyboard,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "keyboard", op: "press", value: "", window: { process: "", title: "" } }),
  },
  service: {
    label: "Start or stop a service",
    hint: "Approved Windows services only",
    icon: Server,
    group: "Flow & system",
    risk: "destructive",
    make: () => ({ type: "service", name: "", operation: "start" }),
  },
};

export const ACTION_GROUPS = ["Logic", "Apps & web", "Control other apps", "Run code", "Files", "Feedback", "Flow & system"] as const;

/** Actions that contain their own lists of steps. */
export const BLOCK_TYPES: ActionType[] = ["if", "forEach"];

export function newStep(type: ActionType): Step {
  return { id: crypto.randomUUID(), enabled: true, name: "", action: ACTIONS[type].make(), condition: null, continueOnError: false };
}

export function stepFor(action: Action): Step {
  return { id: crypto.randomUUID(), enabled: true, name: "", action, condition: null, continueOnError: false };
}

/** Label, icon and risk for any action, resolving prebuilt system actions. */
export function actionMeta(a: Action): { label: string; icon: LucideIcon; risk: Risk } {
  if (a.type === "system") {
    const m = SYSTEM_OPS[a.op.kind];
    return { label: m.label, icon: m.icon, risk: m.risk };
  }
  const m = ACTIONS[a.type];
  return { label: m.label, icon: m.icon, risk: m.risk };
}

/** Kinds of controls the engine tells apart (KINDS in platform/ui_windows.rs). */
export const CONTROL_KINDS: Record<string, string> = {
  button: "Button",
  checkbox: "Checkbox",
  combobox: "Drop-down",
  edit: "Text field",
  image: "Image",
  link: "Link",
  listitem: "List item",
  menuitem: "Menu item",
  radio: "Radio button",
  splitbutton: "Split button",
  tab: "Tab",
  text: "Text",
  treeitem: "Tree item",
};

const windowText = (w: WindowTarget) => `${w.process || "…"}${w.title ? ` (window “${w.title}”)` : ""}`;

function controlText(c: ControlTarget): string {
  const kind = (CONTROL_KINDS[c.kind] ?? "item").toLowerCase();
  if (c.picture && (c.pictureOnly || !(c.name || c.id))) return `${kind} in the picture`;
  if (!c.name && !c.id) return `${kind} …`;
  return `${kind}${c.name ? ` “${c.name}”` : ""}${c.id ? ` [${c.id}]` : ""}`;
}

const shellName = { powerShell: "PowerShell", cmd: "Command Prompt", sh: "sh", bash: "bash" } as const;

/** Exact, human-readable statement of what an action will do. */
export function describeAction(a: Action, tasks?: Task[]): string {
  switch (a.type) {
    case "openApp":
      return `Open ${a.path || "…"}${a.args ? ` ${a.args}` : ""}`;
    case "closeApp":
      return `${a.force ? "Force-close" : "Close"} ${a.process || "…"}`;
    case "openUrl":
      return `Open ${a.url}`;
    case "runCommand":
      return `${shellName[a.shell]}: ${a.command || "…"}`;
    case "runScript":
      return `Run ${a.path || "…"}${a.args ? ` ${a.args}` : ""}`;
    case "createFile":
      return `Create ${a.path || "…"}${a.overwrite ? " (overwrite)" : ""}`;
    case "createFolder":
      return `Create folder ${a.path || "…"}`;
    case "copyPath":
      return `Copy ${a.source || "…"} to ${a.destination || "…"}`;
    case "movePath":
      return `Move ${a.source || "…"} to ${a.destination || "…"}`;
    case "renamePath":
      return `Rename ${a.path || "…"} to ${a.newName || "…"}`;
    case "deletePath":
      return `Delete ${a.path || "…"}${a.olderThanDays ? ` older than ${a.olderThanDays} days` : ""}${a.permanent ? ", permanently" : " to the Recycle Bin"}`;
    case "notify":
      return `Notify “${a.title || "…"}”`;
    case "playSound":
      return a.path ? `Play ${a.path}` : "Play the chime";
    case "runTask": {
      const t = tasks?.find((x) => x.id === a.taskId);
      return `Run workflow ${t ? `“${t.name}”` : a.taskId ? "(missing task)" : "…"}`;
    }
    case "service":
      return `${a.operation[0].toUpperCase()}${a.operation.slice(1)} service ${a.name || "…"}`;
    case "wait":
      return `Wait ${humanSeconds(a.seconds)}`;
    case "system":
      return describeSystemOp(a.op);
    case "httpRequest":
      return `${a.method} ${a.url || "…"}`;
    case "ask":
      return a.input ? `Ask “${a.title || "…"}” (typed answer)` : `Ask “${a.title || "…"}”: ${a.choices.join(" / ") || "…"}`;
    case "if": {
      const cond = describeCheck(a.when).replace(/^only if (not: )?/, (_m, not) => (not ? "not: " : ""));
      return `If ${cond}`;
    }
    case "forEach":
      return a.source.kind === "files"
        ? `For each ${a.source.pattern || "file"} in ${a.source.folder || "…"}${a.source.recursive ? " and subfolders" : ""}`
        : `For each line of ${a.source.text.length > 40 ? `${a.source.text.slice(0, 40)}…` : a.source.text || "…"}`;
    case "zip":
      return `Zip ${a.source || "…"} into ${a.destination || "…"}`;
    case "unzip":
      return `Unzip ${a.archive || "…"} into ${a.destination || "…"}`;
    case "showApp":
      return `Show ${windowText(a.window)}${a.launch ? `, or start ${a.launch}` : ""}`;
    case "useControl": {
      const where = `${controlText(a.control)} in ${windowText(a.window)}${a.launch ? ` (or start ${a.launch})` : ""}`;
      return { click: `Press ${where}`, read: `Read ${where}`, setText: `Enter “${a.text}” into ${where}` }[a.op];
    }
    case "mouse": {
      const verb = { move: "Move the mouse to", click: "Click at", doubleClick: "Double-click at", rightClick: "Right-click at" }[a.op];
      return `${verb} ${a.x}, ${a.y} ${a.window.process ? `in ${windowText(a.window)}` : "on the screen"}`;
    }
    case "keyboard":
      return `${a.op === "type" ? `Type “${a.value || "…"}”` : `Press ${a.value || "…"}`} in ${a.window.process ? windowText(a.window) : "the window in front"}`;
  }
}

export function humanSeconds(s: number): string {
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.round((s / 60) * 10) / 10} min`;
  return `${Math.round((s / 3600) * 10) / 10} h`;
}

// ---------------------------------------------------------------- triggers

export interface TriggerMeta {
  label: string;
  icon: LucideIcon;
  kind: "time" | "event";
  make: () => Trigger;
}

const nowPlusMinutes = (m: number) => {
  const d = new Date(Date.now() + m * 60_000);
  d.setSeconds(0, 0);
  return localNow(d);
};

export const TRIGGERS: Record<TriggerType, TriggerMeta> = {
  once: { label: "Once", icon: CalendarClock, kind: "time", make: () => ({ type: "once", at: nowPlusMinutes(60) }) },
  interval: {
    label: "Every N minutes / hours",
    icon: Repeat,
    kind: "time",
    make: () => ({ type: "interval", every: 30, unit: "minutes", startAt: nowPlusMinutes(1) }),
  },
  daily: { label: "Daily", icon: Clock, kind: "time", make: () => ({ type: "daily", time: "09:00:00" }) },
  weekly: { label: "On days of the week", icon: CalendarDays, kind: "time", make: () => ({ type: "weekly", days: [1, 2, 3, 4, 5], time: "09:00:00" }) },
  monthly: { label: "Monthly", icon: CalendarRange, kind: "time", make: () => ({ type: "monthly", day: 1, time: "09:00:00" }) },
  monthlyWeekday: { label: "Monthly, on a weekday", icon: CalendarRange, kind: "time", make: () => ({ type: "monthlyWeekday", week: 1, weekday: 1, time: "09:00:00" }) },
  yearly: { label: "Yearly", icon: CalendarRange, kind: "time", make: () => ({ type: "yearly", month: 1, day: 1, time: "09:00:00" }) },
  cron: { label: "Custom (cron)", icon: Timer, kind: "time", make: () => ({ type: "cron", expression: "0 9 * * 1-5" }) },
  startup: { label: "At system startup", icon: Power, kind: "event", make: () => ({ type: "startup", delaySecs: 0 }) },
  logon: { label: "When I sign in", icon: LogIn, kind: "event", make: () => ({ type: "logon", delaySecs: 30 }) },
  processStarted: { label: "When an app starts", icon: Play, kind: "event", make: () => ({ type: "processStarted", process: "" }) },
  processStopped: { label: "When an app closes", icon: CircleStop, kind: "event", make: () => ({ type: "processStopped", process: "" }) },
  fileChanged: {
    label: "When files change in a folder",
    icon: FileScan,
    kind: "event",
    make: () => ({ type: "fileChanged", path: "", recursive: false, pattern: "", event: "created" }),
  },
  hotkey: { label: "When I press a shortcut", icon: Keyboard, kind: "event", make: () => ({ type: "hotkey", accelerator: "" }) },
  network: { label: "When the network changes", icon: Wifi, kind: "event", make: () => ({ type: "network", event: "wifiConnected", ssid: "" }) },
  power: { label: "When the power source changes", icon: BatteryCharging, kind: "event", make: () => ({ type: "power", event: "unplugged", threshold: 20 }) },
  drive: { label: "When a USB drive is connected", icon: Usb, kind: "event", make: () => ({ type: "drive", event: "connected", label: "" }) },
  session: { label: "When I lock or wake the PC", icon: LockKeyhole, kind: "event", make: () => ({ type: "session", event: "lock" }) },
  systemCondition: {
    label: "When a system condition is met",
    icon: Cpu,
    kind: "event",
    make: () => ({ type: "systemCondition", metric: "cpuPercent", comparison: "above", threshold: 90, sustainSecs: 60, cooldownSecs: 600, disk: "" }),
  },
};

export const TIME_TRIGGERS: TriggerType[] = ["once", "interval", "daily", "weekly", "monthly", "monthlyWeekday", "yearly", "cron"];
export const EVENT_TRIGGERS: TriggerType[] = ["hotkey", "startup", "logon", "session", "drive", "network", "power", "processStarted", "processStopped", "fileChanged", "systemCondition"];

export const DAY_SHORT = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
export const DAY_LONG = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
export const WEEK_OF_MONTH: [number, string][] = [
  [1, "First"],
  [2, "Second"],
  [3, "Third"],
  [4, "Fourth"],
  [-1, "Last"],
];
export const MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

function daysText(days: number[]): string {
  const s = [...days].sort();
  if (s.length === 7) return "every day";
  if (s.join() === "1,2,3,4,5") return "weekdays";
  if (s.join() === "0,6") return "weekends";
  return s.map((d) => DAY_SHORT[d]).join(", ");
}

const ordinal = (n: number) => {
  const s = ["th", "st", "nd", "rd"];
  const v = n % 100;
  return n + (s[(v - 20) % 10] || s[v] || s[0]);
};

const timesText = (t: { time: string; moreTimes?: string[] }) => [t.time, ...(t.moreTimes ?? [])].sort().map(formatTime).join(", ");

const metricText = {
  cpuPercent: "CPU usage",
  memoryPercent: "Memory usage",
  diskFreePercent: "Free disk space",
  idleSeconds: "Idle time",
} as const;

export function describeTrigger(t: Trigger): string {
  switch (t.type) {
    case "once":
      return `Once on ${new Date(t.at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}`;
    case "interval":
      return `Every ${t.every} ${t.every === 1 ? t.unit.slice(0, -1) : t.unit}`;
    case "daily":
      return `Every day at ${timesText(t)}`;
    case "weekly": {
      const days = daysText(t.days);
      const text = `${days.charAt(0).toUpperCase()}${days.slice(1)} at ${timesText(t)}`;
      const every = t.every ?? 1;
      return every === 1 ? text : every === 2 ? `${text}, every second week` : `${text}, every ${every} weeks`;
    }
    case "monthly":
      return `Monthly on the ${t.day === -1 ? "last day" : ordinal(t.day)} at ${formatTime(t.time)}`;
    case "monthlyWeekday":
      return `${WEEK_OF_MONTH.find(([w]) => w === t.week)?.[1]} ${DAY_LONG[t.weekday]} of the month at ${formatTime(t.time)}`;
    case "yearly":
      return `Every ${MONTHS[t.month - 1]} ${t.day} at ${formatTime(t.time)}`;
    case "cron":
      return `Cron ${t.expression}`;
    case "startup":
      return `At system startup${t.delaySecs ? `, after ${humanSeconds(t.delaySecs)}` : ""}`;
    case "logon":
      return `When I sign in${t.delaySecs ? `, after ${humanSeconds(t.delaySecs)}` : ""}`;
    case "processStarted":
      return `When ${t.process || "an app"} starts`;
    case "processStopped":
      return `When ${t.process || "an app"} closes`;
    case "fileChanged": {
      const ev = { any: "changes", created: "appears", modified: "is modified", removed: "is deleted" }[t.event];
      return `When ${t.pattern ? `a ${t.pattern} file` : "a file"} ${ev} in ${t.path || "…"}`;
    }
    case "hotkey":
      return t.accelerator ? `When I press ${t.accelerator}` : "When I press a shortcut";
    case "network": {
      const net = t.ssid ? `Wi-Fi “${t.ssid}”` : "any Wi-Fi network";
      return {
        wifiConnected: `When this PC joins ${net}`,
        wifiDisconnected: `When this PC leaves ${net}`,
        online: "When the internet connection comes back",
        offline: "When the internet connection is lost",
      }[t.event];
    }
    case "power":
      return {
        pluggedIn: "When the charger is plugged in",
        unplugged: "When the charger is unplugged",
        batteryBelow: `When the battery drops below ${t.threshold}%`,
      }[t.event];
    case "drive": {
      const what = t.label ? `the drive “${t.label}”` : "a USB drive or memory card";
      return `When ${what} is ${t.event === "connected" ? "connected" : "removed"}`;
    }
    case "session":
      return {
        lock: "When the screen is locked",
        unlock: "When the screen is unlocked",
        sleep: "When the PC goes to sleep",
        wake: "When the PC wakes from sleep",
      }[t.event];
    case "systemCondition": {
      const unit = t.metric === "idleSeconds" ? " s" : "%";
      return `When ${metricText[t.metric].toLowerCase()} is ${t.comparison} ${t.threshold}${unit}${t.sustainSecs ? ` for ${humanSeconds(t.sustainSecs)}` : ""}`;
    }
  }
}

export const COMPARE_TEXT: Record<CompareOp, string> = {
  equals: "equals",
  notEquals: "does not equal",
  contains: "contains",
  notContains: "does not contain",
  greaterThan: "is greater than",
  lessThan: "is less than",
  isEmpty: "is empty",
  isNotEmpty: "is not empty",
};

export function describeCheck(c: Check & { negate?: boolean }): string {
  const base = (() => {
    switch (c.type) {
      case "processRunning":
        return `${c.process || "…"} is running`;
      case "pathExists":
        return `${c.path || "…"} exists`;
      case "timeBetween":
        return `time is between ${formatTime(c.start)} and ${formatTime(c.end)}`;
      case "dayOfWeek":
        return `today is ${daysText(c.days)}`;
      case "previousStepSucceeded":
        return "the previous step succeeded";
      case "compare":
        return `${c.left || "…"} ${COMPARE_TEXT[c.op]}${c.op === "isEmpty" || c.op === "isNotEmpty" ? "" : ` ${c.right}`}`;
      case "controlExists":
        return `the ${controlText(c.control)} is on screen in ${windowText(c.window)}`;
    }
  })();
  return c.negate ? `only if not: ${base}` : `only if ${base}`;
}

export const triggerIcon = (t: Trigger) => TRIGGERS[t.type].icon;

export function blankTask(defaults?: { retryCount: number; retryDelaySecs: number; runMissed: boolean }): Task {
  return {
    id: "",
    name: "",
    description: "",
    enabled: true,
    triggers: [],
    steps: [],
    options: {
      retryCount: defaults?.retryCount ?? 0,
      retryDelaySecs: defaults?.retryDelaySecs ?? 30,
      runMissed: defaults?.runMissed ?? true,
      allowOverlap: false,
      timeoutSecs: 0,
    },
    approvedHash: null,
    createdAt: null,
    updatedAt: null,
    lastRunAt: null,
    lastStatus: null,
    nextRunAt: null,
  };
}
