import clsx from "clsx";
import {
  CirclePause,
  CirclePlay,
  Download,
  History,
  LayoutDashboard,
  ListChecks,
  OctagonX,
  Plus,
  Radar,
  Settings as SettingsIcon,
  Workflow,
  Zap,
} from "lucide-react";
import { useState } from "react";
import { NavLink } from "react-router-dom";
import { useEngineControls, useEngineStatus, useSettings, useStats, useUpdate } from "../lib/queries";
import { ConfirmDialog, Kbd } from "./ui";
import { tr } from "../lib/i18n";

const NAV = [
  { to: "/", label: tr("Dashboard"), icon: LayoutDashboard, end: true },
  { to: "/tasks", label: tr("Scheduled tasks"), icon: ListChecks },
  { to: "/create", label: tr("Create automation"), icon: Plus },
  { to: "/actions", label: tr("Action library"), icon: Zap },
  { to: "/workflows", label: tr("Workflow builder"), icon: Workflow },
  { to: "/triggers", label: tr("Event triggers"), icon: Radar },
  { to: "/history", label: tr("Execution history"), icon: History },
  { to: "/settings", label: tr("Settings"), icon: SettingsIcon },
];

function Mark() {
  // A clock face whose hand is the signal colour.
  return (
    <svg viewBox="0 0 32 32" className="size-7" aria-hidden>
      <circle cx="16" cy="16" r="13" fill="none" stroke="currentColor" strokeWidth="2.5" opacity="0.9" />
      <path d="M16 16 L16 7.5" stroke="var(--signal)" strokeWidth="3" strokeLinecap="round" />
      <path d="M16 16 L22 19" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" />
      <circle cx="16" cy="16" r="2" fill="var(--signal)" />
    </svg>
  );
}

export function Sidebar() {
  const { data: status } = useEngineStatus();
  const { data: stats } = useStats();
  const { data: settings } = useSettings();
  const { setPaused, emergencyStop } = useEngineControls();
  const [confirmStop, setConfirmStop] = useState(false);
  const paused = status?.paused ?? false;
  const running = status?.running.length ?? 0;
  const { data: update } = useUpdate();
  const hotkey = settings?.emergencyHotkey?.replace("CommandOrControl", "Ctrl");

  return (
    <aside className="flex w-[236px] shrink-0 flex-col bg-rail text-rail-ink">
      <div className="flex items-center gap-2.5 px-5 pt-5 pb-6 text-white">
        <Mark />
        <div className="leading-tight">
          <div className="font-display text-[16px] font-semibold tracking-tight">Smart Scheduler</div>
          <div className="text-[11.5px] text-rail-ink-dim">{tr("Automation for this PC")}</div>
        </div>
      </div>

      <nav className="flex flex-col gap-0.5 px-3" aria-label={tr("Main")}>
        {NAV.map(({ to, label, icon: Icon, end }) => (
          <NavLink
            key={to}
            to={to}
            end={end}
            className={({ isActive }) =>
              clsx(
                "group relative flex items-center gap-3 rounded-md px-3 py-2 text-[13.5px] font-medium transition-colors",
                isActive ? "bg-rail-hover text-white" : "text-rail-ink hover:bg-rail-hover hover:text-white",
              )
            }
          >
            {({ isActive }) => (
              <>
                <span className={clsx("absolute top-2 bottom-2 start-0 w-[3px] rounded-e bg-signal transition-opacity", isActive ? "opacity-100" : "opacity-0")} />
                <Icon className={clsx("size-[18px]", isActive ? "text-signal" : "text-rail-ink-dim group-hover:text-rail-ink")} strokeWidth={1.8} />
                <span className="flex-1">{label}</span>
                {to === "/tasks" && !!stats?.needsApproval && (
                  <span title={tr("Tasks waiting for your approval")} className="rounded-full bg-signal px-1.5 text-[11px] font-semibold text-signal-ink">
                    {stats.needsApproval}
                  </span>
                )}
              </>
            )}
          </NavLink>
        ))}
      </nav>

      <div className="mt-auto space-y-3 p-3">
        {update?.available && (
          <NavLink
            to="/settings"
            className="flex items-center gap-2 rounded-lg border border-white/10 px-3 py-2 text-[12.5px] text-white hover:bg-white/5"
          >
            <Download className="size-4 shrink-0 text-signal" />
            <span className="min-w-0 truncate">
              {tr("Update available")}{" "}<span className="text-rail-ink-dim">· {update.available.version}</span>
            </span>
          </NavLink>
        )}
        <div className="rounded-lg bg-rail-hover p-3.5">
          <div className="flex items-center gap-2 text-[12.5px]">
            <span
              className={clsx(
                "size-2 rounded-full",
                paused ? "bg-signal" : running ? "pulse bg-[var(--run)]" : "bg-[var(--ok)]",
              )}
            />
            <span className="font-semibold text-white">{paused ? tr("Paused") : running ? tr("{0} running", running) : tr("Scheduler on")}</span>
          </div>
          <p className="mt-1 text-[12px] leading-snug text-rail-ink-dim">
            {paused ? tr("Nothing runs on schedule until you resume.") : tr("Runs in the background, even with this window closed.")}
          </p>
          <div className="mt-3 flex gap-2">
            <button
              onClick={() => setPaused.mutate(!paused)}
              disabled={setPaused.isPending}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-md border border-white/10 py-1.5 text-[12.5px] font-medium text-white hover:bg-white/5"
            >
              {paused ? <CirclePlay className="size-4" /> : <CirclePause className="size-4" />}
              {paused ? tr("Resume") : tr("Pause all")}
            </button>
            <button
              onClick={() => setConfirmStop(true)}
              title={tr("Emergency stop: cancel everything and pause")}
              className="inline-flex items-center justify-center gap-1.5 rounded-md bg-[var(--bad)] px-2.5 py-1.5 text-[12.5px] font-semibold text-white hover:brightness-110"
            >
              <OctagonX className="size-4" />
              {tr("Stop")}
            </button>
          </div>
        </div>
      </div>

      <ConfirmDialog
        open={confirmStop}
        title={tr("Emergency stop")}
        confirmLabel={tr("Stop everything")}
        loading={emergencyStop.isPending}
        onClose={() => setConfirmStop(false)}
        onConfirm={() => emergencyStop.mutate(undefined, { onSettled: () => setConfirmStop(false) })}
      >
        <p>
          {tr("Cancels {0}, kills the programs and scripts they started, and pauses all schedules until you resume.", running ? tr("the {0} automation(s) running now", running) : tr("any running automation"))}
        </p>
        {hotkey && (
          <p className="mt-3">
            {tr("Works from anywhere with")}{" "}<Kbd>{hotkey}</Kbd>{tr(", even when this window is closed.")}
          </p>
        )}
      </ConfirmDialog>
    </aside>
  );
}
