/**
 * Browser-only preview backend (`npm run dev` opened in a normal browser).
 * Never loaded inside the desktop app: main.tsx only imports this when the
 * Tauri runtime is absent. Uses Tauri's official IPC mock with sample data so
 * the UI can be reviewed without touching real scheduler data.
 */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { DeletedTask, ImportReport, Language, Recording, Run, RunLog, Settings, Task } from "../lib/types";

const now = Date.now();
const iso = (offsetMin: number) => new Date(now + offsetMin * 60_000).toISOString();
const todayAt = (h: number, m = 0) => {
  const d = new Date();
  d.setHours(h, m, 0, 0);
  return d.toISOString();
};
const step = (id: string, action: Task["steps"][number]["action"], extra: Partial<Task["steps"][number]> = {}) => ({
  id,
  enabled: true,
  name: "",
  action,
  condition: null,
  continueOnError: false,
  ...extra,
});
const opts = { retryCount: 0, retryDelaySecs: 30, runMissed: true, allowOverlap: false, timeoutSecs: 0 };

let tasks: Task[] = [
  {
    id: "t1",
    name: "Start my workday",
    description: "Opens what I need every morning",
    tags: ["Work"],
    enabled: true,
    triggers: [{ type: "weekly", days: [1, 2, 3, 4, 5], time: "08:00:00" }],
    steps: [
      step("s1", { type: "openUrl", url: "https://outlook.office.com/mail/" }),
      step("s2", { type: "wait", seconds: 5 }),
      step("s3", { type: "openApp", path: "C:\\Program Files\\Notion\\Notion.exe", args: "", workingDir: "" }, { name: "Launch Notion" }),
      step("s4", { type: "notify", title: "Your workday has started", message: "Have a good one." }),
    ],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: todayAt(8),
    lastStatus: "success",
    nextRunAt: iso(60 * 20),
  },
  {
    id: "t2",
    name: "Nightly backup",
    description: "Projects folder to D:\\Backups",
    tags: ["Work", "Home"],
    onFailure: [step("f1", { type: "notify", title: "The backup failed", message: "{{error}}" })],
    enabled: true,
    triggers: [{ type: "daily", time: "23:00:00" }],
    steps: [step("b1", { type: "copyPath", source: "%USERPROFILE%\\Documents\\Projects", destination: "D:\\Backups\\Projects-{{date}}", overwrite: false })],
    options: { ...opts, retryCount: 2 },
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: iso(-60 * 14),
    lastStatus: "failed",
    nextRunAt: todayAt(23),
  },
  {
    id: "t3",
    name: "Break reminder",
    description: "",
    enabled: true,
    triggers: [{ type: "interval", every: 1, unit: "hours", startAt: "2026-01-01T09:00:00" }],
    steps: [
      step("r1", { type: "playSound", path: "" }, { condition: { type: "timeBetween", start: "09:00:00", end: "18:00:00", negate: false } }),
      step("r2", { type: "notify", title: "Time for a break", message: "Stand up and stretch." }),
    ],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: iso(-25),
    lastStatus: "success",
    nextRunAt: iso(35),
  },
  {
    id: "t4",
    name: "File new PDFs",
    description: "Downloads → Documents\\PDFs",
    enabled: true,
    triggers: [{ type: "fileChanged", path: "%USERPROFILE%\\Downloads", recursive: false, pattern: "*.pdf", event: "created" }],
    steps: [
      step("p1", { type: "movePath", source: "{{file}}", destination: "%USERPROFILE%\\Documents\\PDFs\\", overwrite: false }),
      step("p2", { type: "runCommand", command: "Get-ChildItem $env:USERPROFILE\\Documents\\PDFs | Measure-Object", shell: "powerShell", workingDir: "", timeoutSecs: 60 }),
    ],
    options: opts,
    approvedHash: null,
    approved: false,
    createdAt: iso(-200),
    updatedAt: iso(-20),
    lastRunAt: null,
    lastStatus: null,
    nextRunAt: null,
  },
  {
    id: "t5",
    name: "Tidy Downloads",
    description: "",
    enabled: false,
    triggers: [{ type: "weekly", days: [0], time: "10:00:00" }],
    steps: [step("d1", { type: "deletePath", path: "%USERPROFILE%\\Downloads\\*", recursive: true, permanent: false, olderThanDays: 30 })],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: iso(-60 * 24 * 3),
    lastStatus: "success",
    nextRunAt: null,
  },
  {
    id: "t6",
    name: "Nightly shutdown",
    description: "",
    enabled: true,
    triggers: [{ type: "weekly", days: [0, 1, 2, 3, 4], time: "23:30:00" }],
    steps: [
      step("n1", { type: "system", op: { kind: "setVolume", percent: 25 } }),
      step("n2", { type: "system", op: { kind: "speak", text: "The computer will shut down in five minutes." } }),
      step("n3", { type: "system", op: { kind: "shutdown", delaySecs: 300, force: false } }),
    ],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: null,
    lastStatus: null,
    nextRunAt: todayAt(23, 30),
  },
  {
    id: "t7",
    name: "Website check",
    description: "",
    enabled: true,
    triggers: [{ type: "interval", every: 15, unit: "minutes", startAt: "2026-01-01T00:00:00" }, { type: "hotkey", accelerator: "Ctrl+Alt+W" }],
    steps: [
      step("w1", { type: "httpRequest", method: "GET", url: "https://example.com/health", headers: "Authorization: Bearer {{secret:API_TOKEN}}", body: "", timeoutSecs: 20, failOnErrorStatus: false, saveTo: "" }, { continueOnError: true, name: "Request the page" }),
      step("w2", { type: "notify", title: "Website problem", message: "Status {{step1.status}}" }, { condition: { type: "compare", left: "{{step1.status}}", op: "notEquals", right: "200", negate: false } }),
    ],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: iso(-10),
    lastStatus: "success",
    nextRunAt: iso(5),
  },
  {
    id: "t8",
    name: "Ask before shutting down",
    description: "",
    enabled: true,
    triggers: [{ type: "daily", time: "23:00:00" }],
    steps: [
      step("a1", { type: "ask", title: "Shut down the PC now?", message: "Save your work first.", choices: ["Shut down", "In 30 minutes", "Not tonight"], input: false, defaultAnswer: "Shut down", timeoutSecs: 120 }),
      step("a2", {
        type: "if",
        when: { type: "compare", left: "{{step1.output}}", op: "equals", right: "Shut down", negate: false },
        thenSteps: [step("a3", { type: "system", op: { kind: "shutdown", delaySecs: 60, force: false } })],
        elseSteps: [step("a4", { type: "notify", title: "Okay, not now", message: "Answer: {{step1.output}}" })],
      }),
      step("a5", {
        type: "forEach",
        source: { kind: "files", folder: "%USERPROFILE%\\Downloads", pattern: "*.tmp;*.part", recursive: false, includeFolders: false },
        steps: [step("a6", { type: "deletePath", path: "{{item}}", recursive: false, permanent: false, olderThanDays: 1 })],
        maxItems: 1000,
      }, { name: "Tidy Downloads" }),
      step("a7", { type: "zip", source: "%USERPROFILE%\\Documents\\Notes", destination: "%USERPROFILE%\\Backups\\Notes-{{date}}.zip", overwrite: false }),
    ],
    options: opts,
    approvedHash: "x",
    approved: true,
    createdAt: iso(-9000),
    updatedAt: iso(-900),
    lastRunAt: iso(-1400),
    lastStatus: "success",
    nextRunAt: iso(400),
  },
  {
    id: "t9",
    name: "Import photos",
    description: "",
    enabled: true,
    triggers: [{ type: "drive", event: "connected", label: "" }, { type: "session", event: "wake" }],
    steps: [
      step("p1", {
        type: "forEach",
        source: { kind: "files", folder: "{{drive}}DCIM", pattern: "*.jpg;*.heic;*.mp4", recursive: true, includeFolders: false },
        steps: [step("p2", { type: "copyPath", source: "{{item}}", destination: "%USERPROFILE%\\Pictures\\Imported\\{{date}}\\", overwrite: false })],
        maxItems: 5000,
      }),
    ],
    options: opts,
    approvedHash: null,
    approved: false,
    createdAt: iso(-60),
    updatedAt: iso(-60),
    lastRunAt: null,
    lastStatus: null,
    nextRunAt: null,
  },
];

const runs: Run[] = [
  { id: 9, taskId: "t3", taskName: "Break reminder", source: "schedule", status: "running", startedAt: iso(-0.2), finishedAt: null, durationMs: null, error: null, stepsTotal: 2, stepsOk: 1 },
  { id: 8, taskId: "t3", taskName: "Break reminder", source: "schedule", status: "success", startedAt: iso(-25), finishedAt: iso(-25), durationMs: 1240, error: null, stepsTotal: 2, stepsOk: 2 },
  { id: 7, taskId: "t3", taskName: "Break reminder", source: "schedule", status: "success", startedAt: iso(-85), finishedAt: iso(-85), durationMs: 1180, error: null, stepsTotal: 2, stepsOk: 2 },
  { id: 6, taskId: "t1", taskName: "Start my workday", source: "schedule", status: "success", startedAt: todayAt(8), finishedAt: todayAt(8), durationMs: 6400, error: null, stepsTotal: 4, stepsOk: 4 },
  { id: 5, taskId: "t2", taskName: "Nightly backup", source: "missed", status: "failed", startedAt: todayAt(7, 2), finishedAt: todayAt(7, 2), durationMs: 812, error: "Copy Documents\\Projects: D:\\Backups not found", stepsTotal: 1, stepsOk: 0 },
  { id: 4, taskId: "t3", taskName: "Break reminder", source: "manual", status: "cancelled", startedAt: todayAt(6, 30), finishedAt: todayAt(6, 30), durationMs: 300, error: "Stopped by user", stepsTotal: 2, stepsOk: 0 },
];

const logs: RunLog[] = [
  { id: 1, runId: 5, ts: todayAt(7, 2), level: "info", stepIndex: null, stepName: null, message: "Run started (missed)", output: null, durationMs: null },
  { id: 2, runId: 5, ts: todayAt(7, 2), level: "warning", stepIndex: 0, stepName: "Copy files", message: "Attempt 1/3 failed: D:\\Backups not found — retrying in 30s", output: null, durationMs: 12 },
  { id: 3, runId: 5, ts: todayAt(7, 2), level: "error", stepIndex: 0, stepName: "Copy files", message: "D:\\Backups not found", output: "C:\\Users\\you\\Documents\\Projects → D:\\Backups\\Projects-2026-12-01", durationMs: 9 },
];

let settings: Settings = {
  theme: "system",
  launchAtLogin: true,
  closeToTray: true,
  startMinimized: true,
  notifyOnFailure: true,
  notifyOnSuccess: false,
  logRetentionDays: 30,
  defaultRetryCount: 0,
  defaultRetryDelaySecs: 30,
  defaultRunMissed: true,
  emergencyHotkey: "CommandOrControl+Alt+Shift+X",
    launcherHotkey: "CommandOrControl+Alt+Space",
  paused: false,
  permissions: { apps: true, commands: true, scripts: true, files: true, delete: true, services: false, system: true, network: true, input: true, approvedServices: ["Spooler"], powershellBypass: false },
  autoCheckUpdates: true,
  daysOff: [
    { name: "New Year", from: "2026-01-01", to: "2026-01-01", yearly: true },
    { name: "Vacation", from: "2027-07-12", to: "2027-07-23", yearly: false },
  ],
  language: "en",
};

let deleted: { task: Task; entry: DeletedTask }[] = [];

/** Replaces one task by a changed copy, as the real backend would. */
function patch(id: unknown, change: (t: Task) => Partial<Task>) {
  tasks = tasks.map((t) => (t.id === id ? { ...t, ...change(t), updatedAt: new Date().toISOString() } : t));
  return tasks.find((t) => t.id === id) ?? null;
}

function preview(count: number) {
  return Array.from({ length: count }, (_, i) => iso(35 + i * 60));
}

const samplePrompt = {
  id: "demo",
  runId: 9,
  taskName: "Shut down at night",
  title: "Shut down the PC now?",
  message: "It's 23:00. Unsaved work in open apps may be lost.",
  choices: ["Shut down", "In 30 minutes", "Not tonight"],
  input: false,
  defaultAnswer: "Shut down",
  timeoutSecs: 120,
  createdAt: new Date().toISOString(),
};

const samplePick = {
  window: { process: "exampleapp.exe", title: "" },
  windowTitle: "Example App",
  control: { id: "", name: "Stop", kind: "button", picture: "iVBORw0KGgoAAAANSUhEUgAAAGAAAAAoCAIAAACO8WhuAAAAgklEQVR42u3Yuw3AIAwFQAaiz/5lpiILRJFBdhHr0Kv4CHGFBYz7mvKRgQAQIECAAAECBEgAAQLUG2gFWmRy+pxMoK1DAgJUA3S2Y2TorAcQoGZAW2uzgLoVaUCAygpNXcUBBOjXQHU1KHKT7vZYBQTIfxAgAQQIECBAgAABAiTveQABclm/BUEysQAAAABJRU5ErkJggg==", pictureDpi: 96 },
  label: "Stop",
  matches: 1,
  pictureMatches: 1,
  launch: "C:\\Program Files\\Example App\\exampleapp.exe",
  screenX: 1240,
  screenY: 990,
  windowX: 40,
  windowY: 14,
};

export function installMockBackend(label = "main", language: Language = "en") {
  settings = { ...settings, language };
  mockWindows(label);
  mockIPC((cmd, args) => {
    const a = (args ?? {}) as Record<string, unknown>;
    switch (cmd) {
      case "list_tasks":
        return tasks;
      case "get_task":
        return tasks.find((t) => t.id === a.id) ?? null;
      case "save_task": {
        const task = { ...(a.task as Task) };
        task.id ||= `new-${tasks.length + 1}`;
        task.approved = Boolean(a.approve);
        tasks = tasks.some((t) => t.id === task.id) ? tasks.map((t) => (t.id === task.id ? task : t)) : [...tasks, task];
        return task;
      }
      case "set_task_enabled":
        return patch(a.id, () => ({ enabled: Boolean(a.enabled) }));
      case "set_task_tag":
        return patch(a.id, (t) => ({ tags: [...(t.tags ?? []).filter((x) => x !== a.tag), ...(a.on ? [a.tag as string] : [])] })) && null;
      case "run_task_now":
        patch(a.id, () => ({ lastRunAt: new Date().toISOString(), lastStatus: "success" }));
        return 42;
      case "delete_task": {
        const task = tasks.find((t) => t.id === a.id);
        if (task) deleted = [{ task, entry: { id: task.id, name: task.name, deletedAt: new Date().toISOString() } }, ...deleted];
        tasks = tasks.filter((t) => t.id !== a.id);
        return null;
      }
      case "undelete_task": {
        const found = deleted.find((d) => d.task.id === a.id);
        deleted = deleted.filter((d) => d !== found);
        if (found) tasks = [...tasks, found.task];
        return found?.task ?? null;
      }
      case "list_deleted_tasks":
        return deleted.map((d) => d.entry);
      case "purge_task":
        deleted = deleted.filter((d) => d.task.id !== a.id);
        return null;
      case "import_tasks":
      case "restore":
        return { count: 1, skipped: [{ name: "Old task", reason: "Step 1: unknown action “fax”" }] } satisfies ImportReport;
      case "record_steps":
        return {
          actions: [
            { type: "useControl", window: samplePick.window, control: samplePick.control, op: "click", text: "", launch: samplePick.launch, timeoutSecs: 10 },
            { type: "keyboard", op: "type", value: "Done for today", window: samplePick.window },
          ],
          leftOut: ["passwords"],
        } satisfies Recording;
      case "get_stats":
        return {
          totalTasks: tasks.length,
          enabledTasks: 4,
          needsApproval: 1,
          runsToday: 5,
          failedToday: 1,
          successRate7d: 0.94,
          avgDurationMs7d: 2140,
          activity: [6, 5, 7, 4, 8, 3, 5].map((s, i) => ({ date: new Date(now - (6 - i) * 86_400_000).toISOString().slice(0, 10), success: s, failed: i === 2 || i === 6 ? 1 : 0 })),
        };
      case "engine_status":
        return { paused: settings.paused, startedAt: iso(-300), running: [{ runId: 9, taskId: "t3", taskName: "Break reminder", startedAt: iso(-0.2), currentStep: "Time for a break" }] };
      case "list_runs": {
        const f = (a.filter ?? {}) as { from?: string };
        const list = f.from ? runs.filter((r) => r.startedAt >= f.from!) : runs;
        return { runs: list, total: list.length };
      }
      case "get_run":
        return runs.find((r) => r.id === a.runId) ?? null;
      case "run_logs":
        return logs.filter((l) => l.runId === a.runId);
      case "list_events":
        return [
          { id: 5, ts: iso(-0.2), level: "info", message: "Skipped “File new PDFs” — needs approval", taskId: "t4" },
          { id: 4, ts: iso(-20), level: "info", message: "Created “File new PDFs” (needs approval)", taskId: "t4" },
          { id: 3, ts: todayAt(7, 2), level: "warning", message: "Missed “Nightly backup” scheduled for 23:00 — running now", taskId: "t2" },
          { id: 2, ts: todayAt(7), level: "info", message: "Scheduler started", taskId: null },
        ];
      case "monitor_status":
        return [
          { taskId: "t4", taskName: "File new PDFs", triggerIndex: 0, kind: "file", description: "When a *.pdf file is created in C:\\Users\\you\\Downloads", active: true, detail: "Watching C:\\Users\\you\\Downloads", lastFiredAt: iso(-90) },
          { taskId: "t9", taskName: "Import photos", triggerIndex: 0, kind: "drive", description: "When a USB drive or memory card is connected", active: false, detail: "Drives now: C:\\ (Windows), D:\\ (Data)", lastFiredAt: null },
          { taskId: "t9", taskName: "Import photos", triggerIndex: 1, kind: "session", description: "When the PC wakes from sleep", active: false, detail: "Listening", lastFiredAt: iso(-600) },
        ];
      case "get_settings":
        return settings;
      case "save_settings":
        settings = a.settings as Settings;
        return settings;
      case "preview_schedule":
        return preview((a.count as number) ?? 5);
      case "list_secrets":
        return ["GITHUB_TOKEN"];
      case "list_processes":
        return ["chrome.exe", "explorer.exe", "Notion.exe", "Code.exe"];
      case "app_info":
        return { version: "0.1.0", dataDir: "C:\\Users\\you\\AppData\\Roaming\\com.smartlife.scheduler", platform: "windows", autostartEnabled: true, idleSupported: true };
      case "update_status":
      case "check_for_update":
        return {
          currentVersion: "0.1.0",
          available: { version: "0.2.0", notes: "Faster folder triggers.\nFixes a crash when a task has no steps.", date: "2026-12-10" },
          lastChecked: iso(-3600),
          error: null,
          checking: false,
          installing: false,
        };
      case "pick_target":
        return samplePick;
      case "run_quick_action":
        return 42;
      case "validate_task":
        return null;
      case "plugin:event|listen":
        // ?window=picker: act as if the pointer were over something.
        if (a.event === "picker-target") {
          const { runCallback } = (window as unknown as { __TAURI_INTERNALS__: { runCallback: (id: unknown, data: unknown) => void } }).__TAURI_INTERNALS__;
          setTimeout(() => runCallback(a.handler, { event: a.event, id: 1, payload: samplePick }), 100);
        }
        return 1;
      case "get_prompt":
        return a.id === "demo" || a.id === "text" ? (a.id === "text" ? { ...samplePrompt, id: "text", title: "Name for today's backup folder?", message: "", input: true, choices: [], defaultAnswer: "", timeoutSecs: 0 } : samplePrompt) : null;
      case "pending_prompts":
        return [samplePrompt];
      case "answer_prompt":
        return true;
      default:
        return null;
    }
  });
}
