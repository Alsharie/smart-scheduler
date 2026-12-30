import {
  AlarmClock,
  Archive,
  BatteryLow,
  Camera,
  Coffee,
  FileArchive,
  FileInput,
  Globe,
  Keyboard,
  LockKeyhole,
  type LucideIcon,
  MessageCircleQuestionMark,
  MoonStar,
  PowerOff,
  Sparkles,
  TimerOff,
  Trash,
} from "lucide-react";
import { blankTask, newStep } from "./catalog";
import { localNow } from "./format";
import type { Action, Task } from "./types";

function step(action: Action, name = "") {
  return { ...newStep(action.type), action, name };
}

export interface Template {
  id: string;
  title: string;
  summary: string;
  icon: LucideIcon;
  build: () => Task;
}

const home = "%USERPROFILE%";

export const TEMPLATES: Template[] = [
  {
    id: "blank",
    title: "Start from scratch",
    summary: "An empty task: choose triggers and steps yourself.",
    icon: Sparkles,
    build: () => blankTask(),
  },
  {
    id: "workday",
    title: "Start my workday",
    summary: "Weekdays at 8:00: open the browser to your mail, launch an app, and say good morning.",
    icon: AlarmClock,
    build: () => ({
      ...blankTask(),
      name: "Start my workday",
      description: "Opens what I need every morning",
      triggers: [{ type: "weekly", days: [1, 2, 3, 4, 5], time: "08:00:00" }],
      steps: [
        step({ type: "openUrl", url: "https://outlook.office.com/mail/" }),
        step({ type: "wait", seconds: 5 }),
        step({ type: "openApp", path: "notepad", args: "", workingDir: "" }, "Launch my productivity app"),
        step({ type: "notify", title: "Your workday has started", message: "Have a good one." }),
      ],
    }),
  },
  {
    id: "downloads",
    title: "Tidy the Downloads folder",
    summary: "Every Sunday, move files older than 30 days to the Recycle Bin.",
    icon: Trash,
    build: () => ({
      ...blankTask(),
      name: "Tidy Downloads",
      triggers: [{ type: "weekly", days: [0], time: "10:00:00" }],
      steps: [step({ type: "deletePath", path: `${home}\\Downloads\\*`, recursive: true, permanent: false, olderThanDays: 30 })],
    }),
  },
  {
    id: "pdfs",
    title: "File new PDFs automatically",
    summary: "When a PDF lands in Downloads, move it to Documents\\PDFs.",
    icon: FileInput,
    build: () => ({
      ...blankTask(),
      name: "File new PDFs",
      triggers: [{ type: "fileChanged", path: `${home}\\Downloads`, recursive: false, pattern: "*.pdf", event: "created" }],
      steps: [
        step({ type: "createFolder", path: `${home}\\Documents\\PDFs` }),
        step({ type: "movePath", source: "{{file}}", destination: `${home}\\Documents\\PDFs\\`, overwrite: false }),
        step({ type: "notify", title: "Filed {{fileName}}", message: "Moved to Documents\\PDFs" }),
      ],
    }),
  },
  {
    id: "backup",
    title: "Back up a folder nightly",
    summary: "Every night at 23:00, copy a folder into a dated backup.",
    icon: Archive,
    build: () => ({
      ...blankTask(),
      name: "Nightly backup",
      triggers: [{ type: "daily", time: "23:00:00" }],
      options: { ...blankTask().options, runMissed: true, retryCount: 2, retryDelaySecs: 60 },
      steps: [
        step({ type: "copyPath", source: `${home}\\Documents\\Projects`, destination: "D:\\Backups\\Projects-{{date}}", overwrite: false }),
      ],
    }),
  },
  {
    id: "uptime",
    title: "Check that a website is up",
    summary: "Every 15 minutes, request a page and notify me if it doesn't answer with 200 OK.",
    icon: Globe,
    build: () => {
      const start = new Date();
      start.setSeconds(0, 0);
      return {
        ...blankTask(),
        name: "Website check",
        triggers: [{ type: "interval", every: 15, unit: "minutes", startAt: localNow(start) }],
        options: { ...blankTask().options, runMissed: false },
        steps: [
          {
            ...step({ type: "httpRequest", method: "GET", url: "https://example.com", headers: "", body: "", timeoutSecs: 20, failOnErrorStatus: false, saveTo: "" }),
            name: "Request the page",
            continueOnError: true,
          },
          {
            ...step({ type: "notify", title: "Website problem", message: "example.com answered {{step1.status}} (or did not answer)." }),
            condition: { type: "compare", left: "{{step1.status}}", op: "notEquals", right: "200", negate: false },
          },
        ],
      };
    },
  },
  {
    id: "quiet",
    title: "Quiet mode on a shortcut",
    summary: "Press Ctrl+Alt+Q to mute, show the desktop and lock the screen.",
    icon: Keyboard,
    build: () => ({
      ...blankTask(),
      name: "Quiet mode",
      triggers: [{ type: "hotkey", accelerator: "Ctrl+Alt+Q" }],
      steps: [
        step({ type: "system", op: { kind: "mute" } }),
        step({ type: "system", op: { kind: "showDesktop" } }),
        step({ type: "system", op: { kind: "lockScreen" } }),
      ],
    }),
  },
  {
    id: "battery",
    title: "Save battery when unplugged",
    summary: "When the charger is unplugged: lower the volume and remind me how long is left.",
    icon: BatteryLow,
    build: () => ({
      ...blankTask(),
      name: "On battery",
      triggers: [{ type: "power", event: "unplugged", threshold: 20 }],
      steps: [
        step({ type: "system", op: { kind: "setVolume", percent: 30 } }),
        step({ type: "notify", title: "Running on battery", message: "Volume lowered to save power." }),
      ],
    }),
  },
  {
    id: "evening",
    title: "Wind down in the evening",
    summary: "Every day at 19:00: dark mode, volume down to 25%, and a gentle reminder.",
    icon: MoonStar,
    build: () => ({
      ...blankTask(),
      name: "Wind down",
      triggers: [{ type: "daily", time: "19:00:00" }],
      steps: [
        step({ type: "system", op: { kind: "setTheme", dark: true } }),
        step({ type: "system", op: { kind: "setVolume", percent: 25 } }),
        step({ type: "notify", title: "Evening mode on", message: "Dark theme and quieter sound." }),
      ],
    }),
  },
  {
    id: "shutdown",
    title: "Shut down at night",
    summary: "Weeknights at 23:30: a spoken warning, then shut down with a 5-minute countdown.",
    icon: PowerOff,
    build: () => ({
      ...blankTask(),
      name: "Nightly shutdown",
      triggers: [{ type: "weekly", days: [0, 1, 2, 3, 4], time: "23:30:00" }],
      options: { ...blankTask().options, runMissed: false },
      steps: [
        step({ type: "notify", title: "Shutting down in 5 minutes", message: "Save your work. Cancel from Smart Scheduler or with Emergency stop." }),
        step({ type: "system", op: { kind: "speak", text: "The computer will shut down in five minutes." } }),
        step({ type: "system", op: { kind: "shutdown", delaySecs: 300, force: false } }),
      ],
    }),
  },
  {
    id: "ask-shutdown",
    title: "Ask before shutting down",
    summary: "Every night at 23:00, ask: shut down now, in 30 minutes, or not tonight. No answer in 2 minutes means shut down.",
    icon: MessageCircleQuestionMark,
    build: () => ({
      ...blankTask(),
      name: "Ask before shutting down",
      triggers: [{ type: "daily", time: "23:00:00" }],
      options: { ...blankTask().options, runMissed: false },
      steps: [
        step({
          type: "ask",
          title: "Shut down the PC now?",
          message: "Save your work first. If you don't answer in 2 minutes, the PC shuts down.",
          choices: ["Shut down", "In 30 minutes", "Not tonight"],
          input: false,
          defaultAnswer: "Shut down",
          timeoutSecs: 120,
        }),
        step({
          type: "if",
          when: { type: "compare", left: "{{step1.output}}", op: "equals", right: "Shut down", negate: false },
          thenSteps: [step({ type: "system", op: { kind: "shutdown", delaySecs: 60, force: false } })],
          elseSteps: [],
        }),
        step({
          type: "if",
          when: { type: "compare", left: "{{step1.output}}", op: "equals", right: "In 30 minutes", negate: false },
          thenSteps: [step({ type: "wait", seconds: 1800 }), step({ type: "system", op: { kind: "shutdown", delaySecs: 60, force: false } })],
          elseSteps: [],
        }),
      ],
    }),
  },
  {
    id: "camera",
    title: "Import photos from a memory card",
    summary: "When a camera card or phone is plugged in, copy its photos and videos into Pictures\\Imported, one folder per day.",
    icon: Camera,
    build: () => ({
      ...blankTask(),
      name: "Import photos",
      triggers: [{ type: "drive", event: "connected", label: "" }],
      steps: [
        {
          ...step(
            {
              type: "forEach",
              source: { kind: "files", folder: "{{drive}}DCIM", pattern: "*.jpg;*.jpeg;*.png;*.heic;*.mp4;*.mov", recursive: true, includeFolders: false },
              steps: [step({ type: "copyPath", source: "{{item}}", destination: `${home}\\Pictures\\Imported\\{{date}}\\`, overwrite: false })],
              maxItems: 5000,
            },
            "Copy each photo",
          ),
          condition: { type: "pathExists", path: "{{drive}}DCIM", negate: false },
        },
        {
          ...step({ type: "notify", title: "Photos imported", message: "From {{driveLabel}} into Pictures\\Imported\\{{date}}" }),
          condition: { type: "pathExists", path: "{{drive}}DCIM", negate: false },
        },
      ],
    }),
  },
  {
    id: "zip",
    title: "Zip a folder every week",
    summary: "Fridays at 17:00, zip Documents into a dated archive and delete archives older than 8 weeks.",
    icon: FileArchive,
    build: () => ({
      ...blankTask(),
      name: "Weekly archive",
      triggers: [{ type: "weekly", days: [5], time: "17:00:00" }],
      steps: [
        step({ type: "zip", source: `${home}\\Documents`, destination: `${home}\\Backups\\Documents-{{date}}.zip`, overwrite: false }),
        step({ type: "deletePath", path: `${home}\\Backups\\Documents-*.zip`, recursive: false, permanent: false, olderThanDays: 56 }),
        step({ type: "notify", title: "Weekly archive saved", message: "{{step1.output}}" }),
      ],
    }),
  },
  {
    id: "lock-mute",
    title: "Mute when I lock the PC",
    summary: "Locking the screen mutes the sound; unlocking turns it back on.",
    icon: LockKeyhole,
    build: () => ({
      ...blankTask(),
      name: "Mute while locked",
      triggers: [
        { type: "session", event: "lock" },
        { type: "session", event: "unlock" },
      ],
      steps: [
        step({
          type: "if",
          when: { type: "compare", left: "{{trigger}}", op: "equals", right: "screen locked", negate: false },
          thenSteps: [step({ type: "system", op: { kind: "mute" } })],
          elseSteps: [step({ type: "system", op: { kind: "unmute" } })],
        }),
      ],
    }),
  },
  {
    id: "time-doctor",
    title: "Stop Time Doctor after work",
    summary: "Weekdays at 17:00: open Time Doctor and press its timer button, but only if the timer is running.",
    icon: TimerOff,
    build: () => {
      const window = { process: "timedoctor2.exe", title: "" };
      const readTimer = () =>
        step({ type: "useControl", window, control: { id: "ActivityBar.contents.timeLabel", name: "", kind: "text" }, op: "read", text: "", timeoutSecs: 10 }, "Read the timer");
      // The button starts and stops, so it's only pressed when the two readings differ.
      const ticking = { type: "compare", left: "{{step2.output}}", op: "notEquals", right: "{{step4.output}}", negate: false } as const;
      return {
        ...blankTask(),
        name: "Stop Time Doctor",
        description: "Stops tracking when my shift ends",
        triggers: [{ type: "weekly", days: [1, 2, 3, 4, 5], time: "17:00:00" }],
        // Catching up later could press the button at the wrong time.
        options: { ...blankTask().options, runMissed: false },
        steps: [
          step({ type: "showApp", window, launch: `${home}\\TimeDoctor2\\timedoctor2.exe` }, "Open Time Doctor"),
          readTimer(),
          step({ type: "wait", seconds: 3 }),
          { ...readTimer(), name: "Read the timer again" },
          {
            ...step({ type: "useControl", window, control: { id: "ActivityBar.contents.actionButton", name: "", kind: "button" }, op: "click", text: "", timeoutSecs: 10 }, "Press the timer button"),
            condition: ticking,
          },
          { ...step({ type: "notify", title: "Pressed stop in Time Doctor", message: "The timer was at {{step4.output}}." }), condition: ticking },
        ],
      };
    },
  },
  {
    id: "break",
    title: "Remind me to take breaks",
    summary: "Every hour during working hours, a chime and a nudge to stand up.",
    icon: Coffee,
    build: () => {
      const start = new Date();
      start.setHours(9, 0, 0, 0);
      return {
        ...blankTask(),
        name: "Break reminder",
        triggers: [{ type: "interval", every: 1, unit: "hours", startAt: localNow(start) }],
        steps: [
          {
            ...step({ type: "playSound", path: "" }),
            condition: { type: "timeBetween", start: "09:00:00", end: "18:00:00", negate: false },
          },
          {
            ...step({ type: "notify", title: "Time for a break", message: "Stand up, stretch, look away from the screen." }),
            condition: { type: "previousStepSucceeded", negate: false },
          },
        ],
      };
    },
  },
];
