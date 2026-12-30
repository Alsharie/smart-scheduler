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
import { locale, tr } from "./i18n";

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
    label: tr("Open an application"),
    hint: tr("Launch a program, document or shortcut"),
    icon: AppWindow,
    group: "Apps & web",
    risk: "executes",
    make: () => ({ type: "openApp", path: "", args: "", workingDir: "" }),
  },
  closeApp: {
    label: tr("Close an application"),
    hint: tr("Close every window of a program"),
    icon: XSquare,
    group: "Apps & web",
    risk: "changes",
    make: () => ({ type: "closeApp", process: "", force: false }),
  },
  openUrl: {
    label: tr("Open a website"),
    hint: tr("Open a URL in your default browser"),
    icon: Globe,
    group: "Apps & web",
    risk: "safe",
    make: () => ({ type: "openUrl", url: "https://" }),
  },
  runCommand: {
    label: tr("Run a command"),
    hint: tr("PowerShell or Command Prompt"),
    icon: SquareTerminal,
    group: "Run code",
    risk: "executes",
    make: () => ({ type: "runCommand", command: "", shell: isWindows ? "powerShell" : "bash", workingDir: "", timeoutSecs: 300 }),
  },
  runScript: {
    label: tr("Run a script"),
    hint: tr(".ps1, .bat, .py, .js, .sh"),
    icon: ScrollText,
    group: "Run code",
    risk: "executes",
    make: () => ({ type: "runScript", path: "", args: "", interpreter: "auto", workingDir: "", timeoutSecs: 600 }),
  },
  createFile: {
    label: tr("Create a file"),
    hint: tr("Write text to a new file"),
    icon: FilePlus2,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "createFile", path: "", content: "", overwrite: false }),
  },
  createFolder: {
    label: tr("Create a folder"),
    hint: tr("Including missing parent folders"),
    icon: FolderPlus,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "createFolder", path: "" }),
  },
  copyPath: {
    label: tr("Copy files"),
    hint: tr("Files, folders or a *.pattern"),
    icon: Copy,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "copyPath", source: "", destination: "", overwrite: false }),
  },
  movePath: {
    label: tr("Move files"),
    hint: tr("Files, folders or a *.pattern"),
    icon: FolderInput,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "movePath", source: "", destination: "", overwrite: false }),
  },
  renamePath: {
    label: tr("Rename a file"),
    hint: tr("Give a file or folder a new name"),
    icon: PencilLine,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "renamePath", path: "", newName: "" }),
  },
  deletePath: {
    label: tr("Delete files"),
    hint: tr("To the Recycle Bin by default"),
    icon: Trash2,
    group: "Files",
    risk: "destructive",
    make: () => ({ type: "deletePath", path: "", recursive: false, permanent: false, olderThanDays: 0 }),
  },
  notify: {
    label: tr("Show a notification"),
    hint: tr("A desktop notification"),
    icon: Bell,
    group: "Feedback",
    risk: "safe",
    make: () => ({ type: "notify", title: "", message: "" }),
  },
  playSound: {
    label: tr("Play a sound"),
    hint: tr("A chime or an audio file"),
    icon: Volume2,
    group: "Feedback",
    risk: "safe",
    make: () => ({ type: "playSound", path: "" }),
  },
  wait: {
    label: tr("Wait"),
    hint: tr("Pause before the next step"),
    icon: Hourglass,
    group: "Flow & system",
    risk: "safe",
    make: () => ({ type: "wait", seconds: 10 }),
  },
  runTask: {
    label: tr("Run another workflow"),
    hint: tr("Reuse another task's steps"),
    icon: Workflow,
    group: "Flow & system",
    risk: "executes",
    make: () => ({ type: "runTask", taskId: "" }),
  },
  system: {
    label: tr("Prebuilt action"),
    hint: tr("Power, sound, display and more"),
    icon: Zap,
    group: "Flow & system",
    risk: "changes",
    make: () => ({ type: "system", op: { kind: "lockScreen" } }),
  },
  httpRequest: {
    label: tr("Send a web request"),
    hint: tr("Call an API or webhook"),
    icon: Send,
    group: "Apps & web",
    risk: "changes",
    make: () => ({ type: "httpRequest", method: "GET", url: "https://", headers: "", body: "", timeoutSecs: 30, failOnErrorStatus: true, saveTo: "" }),
  },
  ask: {
    label: tr("Ask me"),
    hint: tr("A question with buttons or a text box"),
    icon: MessageCircleQuestionMark,
    group: "Logic",
    risk: "safe",
    make: () => ({ type: "ask", title: tr("Continue?"), message: "", choices: [tr("Yes"), tr("No")], input: false, defaultAnswer: "", timeoutSecs: 0 }),
  },
  if: {
    label: tr("If / otherwise"),
    hint: tr("Run different steps depending on a condition"),
    icon: Split,
    group: "Logic",
    risk: "safe",
    make: () => ({
      type: "if",
      when: { type: "compare", left: "{{prev.output}}", op: "equals", right: tr("Yes"), negate: false },
      thenSteps: [],
      elseSteps: [],
    }),
  },
  forEach: {
    label: tr("For each"),
    hint: tr("Repeat steps for every file or line"),
    icon: Repeat2,
    group: "Logic",
    risk: "safe",
    make: () => ({ type: "forEach", source: { kind: "files", folder: "", pattern: "", recursive: false, includeFolders: false }, steps: [], maxItems: 1000 }),
  },
  zip: {
    label: tr("Zip files"),
    hint: tr("Compress files or a folder into a .zip"),
    icon: FileArchive,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "zip", source: "", destination: "", overwrite: false }),
  },
  unzip: {
    label: tr("Unzip an archive"),
    hint: tr("Extract a .zip into a folder"),
    icon: PackageOpen,
    group: "Files",
    risk: "changes",
    make: () => ({ type: "unzip", archive: "", destination: "", overwrite: false }),
  },
  showApp: {
    label: tr("Show an app"),
    hint: tr("From the taskbar, the tray, or start it"),
    icon: AppWindowMac,
    group: "Control other apps",
    risk: "changes",
    make: () => ({ type: "showApp", window: { process: "", title: "" }, launch: "" }),
  },
  useControl: {
    label: tr("Use a button or field"),
    hint: tr("Finds it wherever the app is, and presses it"),
    icon: MousePointerClick,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "useControl", window: { process: "", title: "" }, launch: "", control: { id: "", name: "", kind: "" }, op: "click", text: "", timeoutSecs: 10 }),
  },
  mouse: {
    label: tr("Move or click the mouse"),
    hint: tr("At a point on the screen or in a window"),
    icon: MousePointer2,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "mouse", op: "click", x: 0, y: 0, window: { process: "", title: "" } }),
  },
  keyboard: {
    label: tr("Type or press keys"),
    hint: tr("Text or shortcuts like Ctrl+S"),
    icon: Keyboard,
    group: "Control other apps",
    risk: "disruptive",
    make: () => ({ type: "keyboard", op: "press", value: "", window: { process: "", title: "" } }),
  },
  service: {
    label: tr("Start or stop a service"),
    hint: tr("Approved Windows services only"),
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
  button: tr("Button"),
  checkbox: tr("Checkbox"),
  combobox: tr("Drop-down"),
  edit: tr("Text field"),
  image: tr("Image"),
  link: tr("Link"),
  listitem: tr("List item"),
  menuitem: tr("Menu item"),
  radio: tr("Radio button"),
  splitbutton: tr("Split button"),
  tab: tr("Tab"),
  text: tr("Text"),
  treeitem: tr("Tree item"),
};

const windowText = (w: WindowTarget) => `${w.process || "…"}${w.title ? tr(" (window “{0}”)", w.title) : ""}`;

function controlText(c: ControlTarget): string {
  const kind = (CONTROL_KINDS[c.kind] ?? tr("item")).toLowerCase();
  if (c.picture && (c.pictureOnly || !(c.name || c.id))) return tr("{0} in the picture", kind);
  if (!c.name && !c.id) return `${kind} …`;
  return `${kind}${c.name ? ` “${c.name}”` : ""}${c.id ? ` [${c.id}]` : ""}`;
}

const shellName = { powerShell: "PowerShell", cmd: tr("Command Prompt"), sh: "sh", bash: "bash" } as const;

/** Exact, human-readable statement of what an action will do. */
export function describeAction(a: Action, tasks?: Task[]): string {
  switch (a.type) {
    case "openApp":
      return tr("Open {0}{1}", a.path || "…", a.args ? ` ${a.args}` : "");
    case "closeApp":
      return `${a.force ? tr("Force-close") : tr("Close")} ${a.process || "…"}`;
    case "openUrl":
      return tr("Open {0}", a.url);
    case "runCommand":
      return `${shellName[a.shell]}: ${a.command || "…"}`;
    case "runScript":
      return tr("Run {0}{1}", a.path || "…", a.args ? ` ${a.args}` : "");
    case "createFile":
      return tr("Create {0}{1}", a.path || "…", a.overwrite ? tr(" (overwrite)") : "");
    case "createFolder":
      return tr("Create folder {0}", a.path || "…");
    case "copyPath":
      return tr("Copy {0} to {1}", a.source || "…", a.destination || "…");
    case "movePath":
      return tr("Move {0} to {1}", a.source || "…", a.destination || "…");
    case "renamePath":
      return tr("Rename {0} to {1}", a.path || "…", a.newName || "…");
    case "deletePath":
      return tr("Delete {0}{1}{2}", a.path || "…", a.olderThanDays ? tr(" older than {0} days", a.olderThanDays) : "", a.permanent ? tr(", permanently") : tr(" to the Recycle Bin"));
    case "notify":
      return tr("Notify “{0}”", a.title || "…");
    case "playSound":
      return a.path ? tr("Play {0}", a.path) : tr("Play the chime");
    case "runTask": {
      const t = tasks?.find((x) => x.id === a.taskId);
      return tr("Run workflow {0}", t ? `“${t.name}”` : a.taskId ? tr("(missing task)") : "…");
    }
    case "service":
      return { start: tr("Start service {0}", a.name || "…"), stop: tr("Stop service {0}", a.name || "…"), restart: tr("Restart service {0}", a.name || "…") }[a.operation];
    case "wait":
      return tr("Wait {0}", humanSeconds(a.seconds));
    case "system":
      return describeSystemOp(a.op);
    case "httpRequest":
      return `${a.method} ${a.url || "…"}`;
    case "ask":
      return a.input ? tr("Ask “{0}” (typed answer)", a.title || "…") : tr("Ask “{0}”: {1}", a.title || "…", a.choices.join(" / ") || "…");
    case "if": {
      const cond = (a.when.negate ? tr("not: ") : "") + checkText(a.when);
      return tr("If {0}", cond);
    }
    case "forEach":
      return a.source.kind === "files"
        ? tr("For each {0} in {1}{2}", a.source.pattern || tr("file"), a.source.folder || "…", a.source.recursive ? tr(" and subfolders") : "")
        : tr("For each line of {0}", a.source.text.length > 40 ? `${a.source.text.slice(0, 40)}…` : a.source.text || "…");
    case "zip":
      return tr("Zip {0} into {1}", a.source || "…", a.destination || "…");
    case "unzip":
      return tr("Unzip {0} into {1}", a.archive || "…", a.destination || "…");
    case "showApp":
      return tr("Show {0}{1}", windowText(a.window), a.launch ? tr(", or start {0}", a.launch) : "");
    case "useControl": {
      const where = tr("{0} in {1}{2}", controlText(a.control), windowText(a.window), a.launch ? tr(" (or start {0})", a.launch) : "");
      return { click: tr("Press {0}", where), read: tr("Read {0}", where), setText: tr("Enter “{0}” into {1}", a.text, where) }[a.op];
    }
    case "mouse": {
      const verb = { move: tr("Move the mouse to"), click: tr("Click at"), doubleClick: tr("Double-click at"), rightClick: tr("Right-click at") }[a.op];
      return `${verb} ${a.x}, ${a.y} ${a.window.process ? `in ${windowText(a.window)}` : tr("on the screen")}`;
    }
    case "keyboard":
      return tr("{0} in {1}", a.op === "type" ? tr("Type “{0}”", a.value || "…") : tr("Press {0}", a.value || "…"), a.window.process ? windowText(a.window) : tr("the window in front"));
  }
}

export function humanSeconds(s: number): string {
  if (s < 60) return tr("{0} s", s);
  if (s < 3600) return tr("{0} min", Math.round((s / 60) * 10) / 10);
  return tr("{0} h", Math.round((s / 3600) * 10) / 10);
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
  once: { label: tr("Once"), icon: CalendarClock, kind: "time", make: () => ({ type: "once", at: nowPlusMinutes(60) }) },
  interval: {
    label: tr("Every N minutes / hours"),
    icon: Repeat,
    kind: "time",
    make: () => ({ type: "interval", every: 30, unit: "minutes", startAt: nowPlusMinutes(1) }),
  },
  daily: { label: tr("Daily"), icon: Clock, kind: "time", make: () => ({ type: "daily", time: "09:00:00" }) },
  weekly: { label: tr("On days of the week"), icon: CalendarDays, kind: "time", make: () => ({ type: "weekly", days: [1, 2, 3, 4, 5], time: "09:00:00" }) },
  monthly: { label: tr("Monthly"), icon: CalendarRange, kind: "time", make: () => ({ type: "monthly", day: 1, time: "09:00:00" }) },
  monthlyWeekday: { label: tr("Monthly, on a weekday"), icon: CalendarRange, kind: "time", make: () => ({ type: "monthlyWeekday", week: 1, weekday: 1, time: "09:00:00" }) },
  yearly: { label: tr("Yearly"), icon: CalendarRange, kind: "time", make: () => ({ type: "yearly", month: 1, day: 1, time: "09:00:00" }) },
  cron: { label: tr("Custom (cron)"), icon: Timer, kind: "time", make: () => ({ type: "cron", expression: "0 9 * * 1-5" }) },
  startup: { label: tr("At system startup"), icon: Power, kind: "event", make: () => ({ type: "startup", delaySecs: 0 }) },
  logon: { label: tr("When I sign in"), icon: LogIn, kind: "event", make: () => ({ type: "logon", delaySecs: 30 }) },
  processStarted: { label: tr("When an app starts"), icon: Play, kind: "event", make: () => ({ type: "processStarted", process: "" }) },
  processStopped: { label: tr("When an app closes"), icon: CircleStop, kind: "event", make: () => ({ type: "processStopped", process: "" }) },
  fileChanged: {
    label: tr("When files change in a folder"),
    icon: FileScan,
    kind: "event",
    make: () => ({ type: "fileChanged", path: "", recursive: false, pattern: "", event: "created" }),
  },
  hotkey: { label: tr("When I press a shortcut"), icon: Keyboard, kind: "event", make: () => ({ type: "hotkey", accelerator: "" }) },
  network: { label: tr("When the network changes"), icon: Wifi, kind: "event", make: () => ({ type: "network", event: "wifiConnected", ssid: "" }) },
  power: { label: tr("When the power source changes"), icon: BatteryCharging, kind: "event", make: () => ({ type: "power", event: "unplugged", threshold: 20 }) },
  drive: { label: tr("When a USB drive is connected"), icon: Usb, kind: "event", make: () => ({ type: "drive", event: "connected", label: "" }) },
  session: { label: tr("When I lock or wake the PC"), icon: LockKeyhole, kind: "event", make: () => ({ type: "session", event: "lock" }) },
  systemCondition: {
    label: tr("When a system condition is met"),
    icon: Cpu,
    kind: "event",
    make: () => ({ type: "systemCondition", metric: "cpuPercent", comparison: "above", threshold: 90, sustainSecs: 60, cooldownSecs: 600, disk: "" }),
  },
};

export const TIME_TRIGGERS: TriggerType[] = ["once", "interval", "daily", "weekly", "monthly", "monthlyWeekday", "yearly", "cron"];
export const EVENT_TRIGGERS: TriggerType[] = ["hotkey", "startup", "logon", "session", "drive", "network", "power", "processStarted", "processStopped", "fileChanged", "systemCondition"];

export const DAY_SHORT = [tr("Sun"), tr("Mon"), tr("Tue"), tr("Wed"), tr("Thu"), tr("Fri"), tr("Sat")];
export const DAY_LONG = [tr("Sunday"), tr("Monday"), tr("Tuesday"), tr("Wednesday"), tr("Thursday"), tr("Friday"), tr("Saturday")];
export const WEEK_OF_MONTH: [number, string][] = [
  [1, tr("First")],
  [2, tr("Second")],
  [3, tr("Third")],
  [4, tr("Fourth")],
  [-1, tr("Last")],
];
export const MONTHS = [tr("January"), tr("February"), tr("March"), tr("April"), tr("May"), tr("June"), tr("July"), tr("August"), tr("September"), tr("October"), tr("November"), tr("December")];

function daysText(days: number[]): string {
  const s = [...days].sort();
  if (s.length === 7) return tr("every day");
  if (s.join() === "1,2,3,4,5") return tr("weekdays");
  if (s.join() === "0,6") return tr("weekends");
  return s.map((d) => DAY_SHORT[d]).join(tr(", "));
}

const ordinal = (n: number) => {
  const s = ["th", "st", "nd", "rd"];
  const v = n % 100;
  return n + (s[(v - 20) % 10] || s[v] || s[0]);
};

const timesText = (t: { time: string; moreTimes?: string[] }) => [t.time, ...(t.moreTimes ?? [])].sort().map(formatTime).join(tr(", "));

const metricText = {
  cpuPercent: tr("CPU usage"),
  memoryPercent: tr("Memory usage"),
  diskFreePercent: tr("Free disk space"),
  idleSeconds: tr("Idle time"),
} as const;

export function describeTrigger(t: Trigger): string {
  switch (t.type) {
    case "once":
      return tr("Once on {0}", new Date(t.at).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" }));
    case "interval":
      {
      const one = t.every === 1;
      if (t.unit === "minutes") return one ? tr("Every minute") : tr("Every {0} minutes", t.every);
      if (t.unit === "hours") return one ? tr("Every hour") : tr("Every {0} hours", t.every);
      return one ? tr("Every day") : tr("Every {0} days", t.every);
    }
    case "daily":
      return tr("Every day at {0}", timesText(t));
    case "weekly": {
      const days = daysText(t.days);
      const text = tr("{0} at {1}", days.charAt(0).toUpperCase() + days.slice(1), timesText(t));
      const every = t.every ?? 1;
      return every === 1 ? text : every === 2 ? tr("{0}, every second week", text) : tr("{0}, every {1} weeks", text, every);
    }
    case "monthly":
      return tr("Monthly on the {0} at {1}", t.day === -1 ? tr("last day") : ordinal(t.day), formatTime(t.time));
    case "monthlyWeekday":
      return tr("{0} {1} of the month at {2}", WEEK_OF_MONTH.find(([w]) => w === t.week)?.[1], DAY_LONG[t.weekday], formatTime(t.time));
    case "yearly":
      return tr("Every {0} {1} at {2}", MONTHS[t.month - 1], t.day, formatTime(t.time));
    case "cron":
      return tr("Cron {0}", t.expression);
    case "startup":
      return tr("At system startup{0}", t.delaySecs ? tr(", after {0}", humanSeconds(t.delaySecs)) : "");
    case "logon":
      return tr("When I sign in{0}", t.delaySecs ? tr(", after {0}", humanSeconds(t.delaySecs)) : "");
    case "processStarted":
      return tr("When {0} starts", t.process || tr("an app"));
    case "processStopped":
      return tr("When {0} closes", t.process || tr("an app"));
    case "fileChanged": {
      const ev = { any: tr("changes in any way"), created: tr("appears"), modified: tr("is modified"), removed: tr("is deleted") }[t.event];
      return tr("When {0} {1} in {2}", t.pattern ? tr("a {0} file", t.pattern) : tr("a file"), ev, t.path || "…");
    }
    case "hotkey":
      return t.accelerator ? tr("When I press {0}", t.accelerator) : tr("When I press a shortcut");
    case "network": {
      const net = t.ssid ? tr("Wi-Fi “{0}”", t.ssid) : tr("any Wi-Fi network");
      return {
        wifiConnected: tr("When this PC joins {0}", net),
        wifiDisconnected: tr("When this PC leaves {0}", net),
        online: tr("When the internet connection comes back"),
        offline: tr("When the internet connection is lost"),
      }[t.event];
    }
    case "power":
      return {
        pluggedIn: tr("When the charger is plugged in"),
        unplugged: tr("When the charger is unplugged"),
        batteryBelow: tr("When the battery drops below {0}%", t.threshold),
      }[t.event];
    case "drive": {
      const what = t.label ? tr("the drive “{0}”", t.label) : tr("a USB drive or memory card");
      return tr("When {0} is {1}", what, t.event === "connected" ? tr("connected") : tr("removed"));
    }
    case "session":
      return {
        lock: tr("When the screen is locked"),
        unlock: tr("When the screen is unlocked"),
        sleep: tr("When the PC goes to sleep"),
        wake: tr("When the PC wakes from sleep"),
      }[t.event];
    case "systemCondition": {
      const unit = t.metric === "idleSeconds" ? " s" : "%";
      return tr("When {0} is {1} {2}{3}{4}", metricText[t.metric].toLowerCase(), t.comparison === "above" ? tr("above") : tr("below"), t.threshold, unit, t.sustainSecs ? tr(" for {0}", humanSeconds(t.sustainSecs)) : "");
    }
  }
}

export const COMPARE_TEXT: Record<CompareOp, string> = {
  equals: tr("equals"),
  notEquals: tr("does not equal"),
  contains: tr("contains"),
  notContains: tr("does not contain"),
  greaterThan: tr("is greater than"),
  lessThan: tr("is less than"),
  isEmpty: tr("is empty"),
  isNotEmpty: tr("is not empty"),
};

function checkText(c: Check): string {
  switch (c.type) {
    case "processRunning":
      return tr("{0} is running", c.process || "…");
    case "pathExists":
      return tr("{0} exists", c.path || "…");
    case "timeBetween":
      return tr("time is between {0} and {1}", formatTime(c.start), formatTime(c.end));
    case "dayOfWeek":
      return tr("today is {0}", daysText(c.days));
    case "previousStepSucceeded":
      return tr("the previous step succeeded");
    case "compare":
      return `${c.left || "…"} ${COMPARE_TEXT[c.op]}${c.op === "isEmpty" || c.op === "isNotEmpty" ? "" : ` ${c.right}`}`;
    case "controlExists":
      return tr("the {0} is on screen in {1}", controlText(c.control), windowText(c.window));
  }
}

export function describeCheck(c: Check & { negate?: boolean }): string {
  return c.negate ? tr("only if not: {0}", checkText(c)) : tr("only if {0}", checkText(c));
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
