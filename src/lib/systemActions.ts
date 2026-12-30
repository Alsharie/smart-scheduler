import {
  AudioLines,
  Coffee,
  Copy,
  Eraser,
  FolderOpen,
  Image,
  Lock,
  LogOut,
  type LucideIcon,
  Monitor,
  MonitorOff,
  Moon,
  Network,
  Pause,
  PowerOff,
  RotateCcw,
  ScreenShare,
  SkipBack,
  SkipForward,
  Snowflake,
  SunMoon,
  Trash2,
  Undo2,
  Volume1,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import type { Risk } from "./catalog";
import type { SystemOp, SystemOpKind } from "./types";
import { tr } from "./i18n";

export const SYSTEM_GROUPS = ["Power & session", "Sound & media", "Display", "Maintenance", "Network", "Productivity"] as const;
export type SystemGroup = (typeof SYSTEM_GROUPS)[number];

export interface SystemOpMeta {
  label: string;
  hint: string;
  icon: LucideIcon;
  group: SystemGroup;
  risk: Risk;
  make: () => SystemOp;
  /** True when the action has settings worth reviewing before running it. */
  configurable?: boolean;
}

const pictures = "%USERPROFILE%\\Pictures\\Screenshots";

export const SYSTEM_OPS: Record<SystemOpKind, SystemOpMeta> = {
  lockScreen: { label: tr("Lock the screen"), hint: tr("Same as pressing Win+L"), icon: Lock, group: "Power & session", risk: "disruptive", make: () => ({ kind: "lockScreen" }) },
  sleep: { label: tr("Sleep"), hint: tr("Put the PC to sleep"), icon: Moon, group: "Power & session", risk: "disruptive", make: () => ({ kind: "sleep" }) },
  hibernate: { label: tr("Hibernate"), hint: tr("Save everything and power off"), icon: Snowflake, group: "Power & session", risk: "disruptive", make: () => ({ kind: "hibernate" }) },
  signOut: { label: tr("Sign out"), hint: tr("Close all apps and sign out"), icon: LogOut, group: "Power & session", risk: "disruptive", make: () => ({ kind: "signOut" }) },
  shutdown: {
    label: tr("Shut down"),
    hint: tr("With a countdown you can cancel"),
    icon: PowerOff,
    group: "Power & session",
    risk: "disruptive",
    configurable: true,
    make: () => ({ kind: "shutdown", delaySecs: 60, force: false }),
  },
  restart: {
    label: tr("Restart"),
    hint: tr("With a countdown you can cancel"),
    icon: RotateCcw,
    group: "Power & session",
    risk: "disruptive",
    configurable: true,
    make: () => ({ kind: "restart", delaySecs: 60, force: false }),
  },
  cancelShutdown: { label: tr("Cancel shutdown"), hint: tr("Stop a pending shutdown or restart"), icon: Undo2, group: "Power & session", risk: "safe", make: () => ({ kind: "cancelShutdown" }) },
  turnOffDisplay: { label: tr("Turn off the display"), hint: tr("Screen off; any input wakes it"), icon: MonitorOff, group: "Power & session", risk: "disruptive", make: () => ({ kind: "turnOffDisplay" }) },
  keepAwake: {
    label: tr("Keep the PC awake"),
    hint: tr("No sleep or screen-off for a while"),
    icon: Coffee,
    group: "Power & session",
    risk: "safe",
    configurable: true,
    make: () => ({ kind: "keepAwake", minutes: 60 }),
  },
  setVolume: { label: tr("Set volume"), hint: tr("Set an exact level and unmute"), icon: Volume1, group: "Sound & media", risk: "changes", configurable: true, make: () => ({ kind: "setVolume", percent: 30 }) },
  mute: { label: tr("Mute"), hint: tr("Silence all sound"), icon: VolumeX, group: "Sound & media", risk: "changes", make: () => ({ kind: "mute" }) },
  unmute: { label: tr("Unmute"), hint: tr("Turn sound back on"), icon: Volume2, group: "Sound & media", risk: "changes", make: () => ({ kind: "unmute" }) },
  mediaPlayPause: { label: tr("Play / pause"), hint: tr("Like the media key"), icon: Pause, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaPlayPause" }) },
  mediaNext: { label: tr("Next track"), hint: tr("Like the media key"), icon: SkipForward, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaNext" }) },
  mediaPrevious: { label: tr("Previous track"), hint: tr("Like the media key"), icon: SkipBack, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaPrevious" }) },
  speak: { label: tr("Say something"), hint: tr("Read text aloud"), icon: AudioLines, group: "Sound & media", risk: "safe", configurable: true, make: () => ({ kind: "speak", text: tr("Time to take a break.") }) },
  setTheme: { label: tr("Switch light / dark mode"), hint: tr("Windows and app theme"), icon: SunMoon, group: "Display", risk: "changes", configurable: true, make: () => ({ kind: "setTheme", dark: true }) },
  setWallpaper: { label: tr("Change wallpaper"), hint: tr("Use an image as the desktop background"), icon: Image, group: "Display", risk: "changes", configurable: true, make: () => ({ kind: "setWallpaper", path: "" }) },
  showDesktop: { label: tr("Show the desktop"), hint: tr("Minimize all windows"), icon: Monitor, group: "Display", risk: "changes", make: () => ({ kind: "showDesktop" }) },
  emptyRecycleBin: { label: tr("Empty the Recycle Bin"), hint: tr("Permanently delete its contents"), icon: Trash2, group: "Maintenance", risk: "destructive", make: () => ({ kind: "emptyRecycleBin" }) },
  clearTempFiles: {
    label: tr("Clear temporary files"),
    hint: tr("Delete old files from your Temp folder"),
    icon: Eraser,
    group: "Maintenance",
    risk: "destructive",
    configurable: true,
    make: () => ({ kind: "clearTempFiles", olderThanDays: 7 }),
  },
  flushDns: { label: tr("Flush DNS cache"), hint: tr("Fixes some “site can't be reached” errors"), icon: Network, group: "Maintenance", risk: "safe", make: () => ({ kind: "flushDns" }) },
  wifiDisconnect: { label: tr("Disconnect Wi-Fi"), hint: tr("Leave the current network"), icon: WifiOff, group: "Network", risk: "disruptive", make: () => ({ kind: "wifiDisconnect" }) },
  wifiConnect: { label: tr("Connect to Wi-Fi"), hint: tr("A network you've joined before"), icon: Wifi, group: "Network", risk: "changes", configurable: true, make: () => ({ kind: "wifiConnect", profile: "" }) },
  screenshot: { label: tr("Take a screenshot"), hint: tr("All screens, saved as PNG"), icon: ScreenShare, group: "Productivity", risk: "changes", configurable: true, make: () => ({ kind: "screenshot", folder: pictures }) },
  openFolder: { label: tr("Open a folder"), hint: tr("In File Explorer"), icon: FolderOpen, group: "Productivity", risk: "safe", configurable: true, make: () => ({ kind: "openFolder", path: "%USERPROFILE%\\Downloads" }) },
  copyText: { label: tr("Copy text to clipboard"), hint: tr("Ready to paste anywhere"), icon: Copy, group: "Productivity", risk: "safe", configurable: true, make: () => ({ kind: "copyText", text: "" }) },
};

/** Which permission a prebuilt action needs (mirrors SystemOp::permission in Rust). */
export function systemPermission(kind: SystemOpKind): "system" | "delete" | "files" | "apps" | null {
  switch (kind) {
    case "emptyRecycleBin":
    case "clearTempFiles":
      return "delete";
    case "screenshot":
      return "files";
    case "openFolder":
      return "apps";
    case "copyText":
    case "speak":
    case "mediaPlayPause":
    case "mediaNext":
    case "mediaPrevious":
      return null;
    default:
      return "system";
  }
}

export const PERMISSION_LABEL = {
  system: tr("Power, sound, display and network"),
  delete: tr("Delete files"),
  files: tr("Create, copy, move and rename files"),
  apps: tr("Open and close applications"),
  input: tr("Control the mouse, keyboard and other apps"),
} as const;

export function describeSystemOp(op: SystemOp): string {
  switch (op.kind) {
    case "shutdown":
    case "restart":
      return tr("{0} after {1} s{2}", op.kind === "shutdown" ? tr("Shut down") : tr("Restart"), op.delaySecs, op.force ? tr(", force-closing apps") : "");
    case "keepAwake":
      return tr("Keep the PC awake for {0} min", op.minutes);
    case "setVolume":
      return tr("Set volume to {0}%", op.percent);
    case "speak":
      return tr("Say “{0}”", op.text || "…");
    case "setTheme":
      return tr("Switch Windows to {0} mode", op.dark ? tr("dark") : tr("light"));
    case "setWallpaper":
      return tr("Set wallpaper to {0}", op.path || "…");
    case "clearTempFiles":
      return tr("Delete temporary files older than {0} days", op.olderThanDays);
    case "wifiConnect":
      return tr("Connect to Wi-Fi “{0}”", op.profile || "…");
    case "screenshot":
      return tr("Save a screenshot to {0}", op.folder || "…");
    case "openFolder":
      return tr("Open {0}", op.path || "…");
    case "copyText":
      return tr("Copy “{0}” to the clipboard", op.text || "…");
    default:
      return SYSTEM_OPS[op.kind].label;
  }
}
