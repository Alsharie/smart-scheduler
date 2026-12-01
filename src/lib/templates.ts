import { AlarmClock, Archive, Coffee, FileInput, type LucideIcon, MoonStar, PowerOff, Sparkles, Trash } from "lucide-react";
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
