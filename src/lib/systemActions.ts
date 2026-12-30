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
  lockScreen: { label: "Lock the screen", hint: "Same as pressing Win+L", icon: Lock, group: "Power & session", risk: "disruptive", make: () => ({ kind: "lockScreen" }) },
  sleep: { label: "Sleep", hint: "Put the PC to sleep", icon: Moon, group: "Power & session", risk: "disruptive", make: () => ({ kind: "sleep" }) },
  hibernate: { label: "Hibernate", hint: "Save everything and power off", icon: Snowflake, group: "Power & session", risk: "disruptive", make: () => ({ kind: "hibernate" }) },
  signOut: { label: "Sign out", hint: "Close all apps and sign out", icon: LogOut, group: "Power & session", risk: "disruptive", make: () => ({ kind: "signOut" }) },
  shutdown: {
    label: "Shut down",
    hint: "With a countdown you can cancel",
    icon: PowerOff,
    group: "Power & session",
    risk: "disruptive",
    configurable: true,
    make: () => ({ kind: "shutdown", delaySecs: 60, force: false }),
  },
  restart: {
    label: "Restart",
    hint: "With a countdown you can cancel",
    icon: RotateCcw,
    group: "Power & session",
    risk: "disruptive",
    configurable: true,
    make: () => ({ kind: "restart", delaySecs: 60, force: false }),
  },
  cancelShutdown: { label: "Cancel shutdown", hint: "Stop a pending shutdown or restart", icon: Undo2, group: "Power & session", risk: "safe", make: () => ({ kind: "cancelShutdown" }) },
  turnOffDisplay: { label: "Turn off the display", hint: "Screen off; any input wakes it", icon: MonitorOff, group: "Power & session", risk: "disruptive", make: () => ({ kind: "turnOffDisplay" }) },
  keepAwake: {
    label: "Keep the PC awake",
    hint: "No sleep or screen-off for a while",
    icon: Coffee,
    group: "Power & session",
    risk: "safe",
    configurable: true,
    make: () => ({ kind: "keepAwake", minutes: 60 }),
  },
  setVolume: { label: "Set volume", hint: "Set an exact level and unmute", icon: Volume1, group: "Sound & media", risk: "changes", configurable: true, make: () => ({ kind: "setVolume", percent: 30 }) },
  mute: { label: "Mute", hint: "Silence all sound", icon: VolumeX, group: "Sound & media", risk: "changes", make: () => ({ kind: "mute" }) },
  unmute: { label: "Unmute", hint: "Turn sound back on", icon: Volume2, group: "Sound & media", risk: "changes", make: () => ({ kind: "unmute" }) },
  mediaPlayPause: { label: "Play / pause", hint: "Like the media key", icon: Pause, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaPlayPause" }) },
  mediaNext: { label: "Next track", hint: "Like the media key", icon: SkipForward, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaNext" }) },
  mediaPrevious: { label: "Previous track", hint: "Like the media key", icon: SkipBack, group: "Sound & media", risk: "safe", make: () => ({ kind: "mediaPrevious" }) },
  speak: { label: "Say something", hint: "Read text aloud", icon: AudioLines, group: "Sound & media", risk: "safe", configurable: true, make: () => ({ kind: "speak", text: "Time to take a break." }) },
  setTheme: { label: "Switch light / dark mode", hint: "Windows and app theme", icon: SunMoon, group: "Display", risk: "changes", configurable: true, make: () => ({ kind: "setTheme", dark: true }) },
  setWallpaper: { label: "Change wallpaper", hint: "Use an image as the desktop background", icon: Image, group: "Display", risk: "changes", configurable: true, make: () => ({ kind: "setWallpaper", path: "" }) },
  showDesktop: { label: "Show the desktop", hint: "Minimize all windows", icon: Monitor, group: "Display", risk: "changes", make: () => ({ kind: "showDesktop" }) },
  emptyRecycleBin: { label: "Empty the Recycle Bin", hint: "Permanently delete its contents", icon: Trash2, group: "Maintenance", risk: "destructive", make: () => ({ kind: "emptyRecycleBin" }) },
  clearTempFiles: {
    label: "Clear temporary files",
    hint: "Delete old files from your Temp folder",
    icon: Eraser,
    group: "Maintenance",
    risk: "destructive",
    configurable: true,
    make: () => ({ kind: "clearTempFiles", olderThanDays: 7 }),
  },
  flushDns: { label: "Flush DNS cache", hint: "Fixes some “site can't be reached” errors", icon: Network, group: "Maintenance", risk: "safe", make: () => ({ kind: "flushDns" }) },
  wifiDisconnect: { label: "Disconnect Wi-Fi", hint: "Leave the current network", icon: WifiOff, group: "Network", risk: "disruptive", make: () => ({ kind: "wifiDisconnect" }) },
  wifiConnect: { label: "Connect to Wi-Fi", hint: "A network you've joined before", icon: Wifi, group: "Network", risk: "changes", configurable: true, make: () => ({ kind: "wifiConnect", profile: "" }) },
  screenshot: { label: "Take a screenshot", hint: "All screens, saved as PNG", icon: ScreenShare, group: "Productivity", risk: "changes", configurable: true, make: () => ({ kind: "screenshot", folder: pictures }) },
  openFolder: { label: "Open a folder", hint: "In File Explorer", icon: FolderOpen, group: "Productivity", risk: "safe", configurable: true, make: () => ({ kind: "openFolder", path: "%USERPROFILE%\\Downloads" }) },
  copyText: { label: "Copy text to clipboard", hint: "Ready to paste anywhere", icon: Copy, group: "Productivity", risk: "safe", configurable: true, make: () => ({ kind: "copyText", text: "" }) },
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
  system: "Power, sound, display and network",
  delete: "Delete files",
  files: "Create, copy, move and rename files",
  apps: "Open and close applications",
  input: "Control the mouse, keyboard and other apps",
} as const;

export function describeSystemOp(op: SystemOp): string {
  switch (op.kind) {
    case "shutdown":
    case "restart":
      return `${op.kind === "shutdown" ? "Shut down" : "Restart"} after ${op.delaySecs} s${op.force ? ", force-closing apps" : ""}`;
    case "keepAwake":
      return `Keep the PC awake for ${op.minutes} min`;
    case "setVolume":
      return `Set volume to ${op.percent}%`;
    case "speak":
      return `Say “${op.text || "…"}”`;
    case "setTheme":
      return `Switch Windows to ${op.dark ? "dark" : "light"} mode`;
    case "setWallpaper":
      return `Set wallpaper to ${op.path || "…"}`;
    case "clearTempFiles":
      return `Delete temporary files older than ${op.olderThanDays} days`;
    case "wifiConnect":
      return `Connect to Wi-Fi “${op.profile || "…"}”`;
    case "screenshot":
      return `Save a screenshot to ${op.folder || "…"}`;
    case "openFolder":
      return `Open ${op.path || "…"}`;
    case "copyText":
      return `Copy “${op.text || "…"}” to the clipboard`;
    default:
      return SYSTEM_OPS[op.kind].label;
  }
}
