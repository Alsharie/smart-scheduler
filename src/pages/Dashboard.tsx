import { CirclePause, ListChecks, Play, Plus, ShieldAlert, Square } from "lucide-react";
import { useMemo, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { DayTrack } from "../components/DayTrack";
import { Page, PageHeader } from "../components/PageHeader";
import { RunDrawer } from "../components/RunDrawer";
import { Button, Empty, IconButton, Panel, PanelHeader, StatusPill } from "../components/ui";
import { api } from "../lib/api";
import { describeTrigger } from "../lib/catalog";
import { duration, formatClock, relative } from "../lib/format";
import { useEngineControls, useEngineStatus, useEvents, useRuns, useStats, useTaskActions, useTasks } from "../lib/queries";
import type { DayActivity, LogLevel } from "../lib/types";

function todayStartIso() {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.toISOString();
}

export function Dashboard() {
  const navigate = useNavigate();
  const { data: tasks = [] } = useTasks();
  const { data: stats } = useStats();
  const { data: status } = useEngineStatus();
  const { data: events = [] } = useEvents(14);
  const from = useMemo(todayStartIso, []);
  const { data: today } = useRuns({ from, limit: 500 });
  const { data: recent } = useRuns({ limit: 8 });
  const { runNow } = useTaskActions();
  const { setPaused } = useEngineControls();
  const [openRun, setOpenRun] = useState<number | null>(null);

  const upNext = useMemo(
    () =>
      tasks
        .filter((t) => t.enabled && t.nextRunAt)
        .sort((a, b) => a.nextRunAt!.localeCompare(b.nextRunAt!))
        .slice(0, 6),
    [tasks],
  );
  const next = upNext[0];

  if (tasks.length === 0) {
    return (
      <Page>
        <PageHeader title="Dashboard" />
        <div className="px-8">
          <Panel>
            <Empty
              icon={<ListChecks className="size-8" />}
              title="Automate your first task"
              action={
                <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
                  Create automation
                </Button>
              }
            >
              Pick when it runs (a time, a schedule, or an event like signing in) and what it does: open apps, run scripts, tidy folders, show
              reminders.
            </Empty>
          </Panel>
        </div>
      </Page>
    );
  }

  return (
    <Page>
      <PageHeader
        title="Dashboard"
        description={
          status?.paused ? (
            <span className="text-signal-text">All automations are paused. Scheduled runs are skipped until you resume.</span>
          ) : next ? (
            <>
              Next up: <strong className="font-semibold text-ink">{next.name}</strong> {relative(next.nextRunAt)}, at{" "}
              {formatClock(next.nextRunAt!)}.
            </>
          ) : (
            "No scheduled runs coming up."
          )
        }
        actions={
          <>
            {status?.paused && (
              <Button icon={<CirclePause className="size-4" />} onClick={() => setPaused.mutate(false)}>
                Resume automations
              </Button>
            )}
            <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
              Create automation
            </Button>
          </>
        }
      />

      <div className="space-y-6 px-8">
        {!!stats?.needsApproval && (
          <Link
            to="/tasks?filter=approval"
            className="flex items-center gap-3 rounded-[10px] border border-signal/50 bg-signal-soft px-4 py-3 text-[13.5px] text-ink hover:border-signal"
          >
            <ShieldAlert className="size-5 text-signal-text" />
            <span>
              <strong>{stats.needsApproval === 1 ? "1 task" : `${stats.needsApproval} tasks`}</strong> won't run until you review and approve{" "}
              {stats.needsApproval === 1 ? "its" : "their"} actions.
            </span>
          </Link>
        )}

        <Panel className="px-6 pt-5 pb-5">
          <div className="mb-5 flex items-baseline justify-between">
            <h2 className="text-[17px]">Today</h2>
            <span className="text-[12.5px] text-ink-2">{new Date().toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })}</span>
          </div>
          <DayTrack tasks={tasks} runs={today?.runs ?? []} />
        </Panel>

        <div className="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1fr)_380px]">
          <div className="space-y-6">
            {!!status?.running.length && (
              <Panel>
                <PanelHeader title="Running now" />
                <ul className="divide-y divide-line">
                  {status.running.map((r) => (
                    <li key={r.runId} className="flex items-center gap-4 px-5 py-3">
                      <span className="pulse size-2.5 shrink-0 rounded-full bg-run" />
                      <button className="min-w-0 flex-1 text-left" onClick={() => setOpenRun(r.runId)}>
                        <div className="truncate font-medium">{r.taskName}</div>
                        <div className="truncate text-[12.5px] text-ink-2">
                          {r.currentStep ?? "Starting…"} · started {relative(r.startedAt)}
                        </div>
                      </button>
                      <Button size="sm" variant="danger" icon={<Square className="size-3.5" />} onClick={() => api.cancelRun(r.runId)}>
                        Stop
                      </Button>
                    </li>
                  ))}
                </ul>
              </Panel>
            )}

            <Panel>
              <PanelHeader
                title="Up next"
                action={
                  <Link to="/tasks" className="text-[12.5px] font-medium text-ink-2 hover:text-ink">
                    All tasks
                  </Link>
                }
              />
              {upNext.length === 0 ? (
                <p className="px-5 py-6 text-[13px] text-ink-2">No time-based schedules are enabled.</p>
              ) : (
                <ul className="divide-y divide-line">
                  {upNext.map((t) => (
                    <li key={t.id} className="group flex items-center gap-4 px-5 py-2.5">
                      <div className="num w-[72px] shrink-0 font-display text-[17px] font-semibold">{formatClock(t.nextRunAt!)}</div>
                      <Link to={`/tasks/${t.id}/edit`} className="min-w-0 flex-1">
                        <div className="truncate font-medium">{t.name}</div>
                        <div className="truncate text-[12.5px] text-ink-2">
                          {relative(t.nextRunAt)} · {t.triggers[0] ? describeTrigger(t.triggers[0]) : ""}
                        </div>
                      </Link>
                      <IconButton label={`Run “${t.name}” now`} onClick={() => runNow.mutate(t)} className="opacity-0 group-hover:opacity-100 focus:opacity-100">
                        <Play className="size-4" />
                      </IconButton>
                    </li>
                  ))}
                </ul>
              )}
            </Panel>

            <Panel>
              <PanelHeader
                title="Recent runs"
                action={
                  <Link to="/history" className="text-[12.5px] font-medium text-ink-2 hover:text-ink">
                    Execution history
                  </Link>
                }
              />
              {recent?.runs.length ? (
                <table className="w-full text-[13px]">
                  <tbody className="divide-y divide-line">
                    {recent.runs.map((r) => (
                      <tr key={r.id} className="cursor-pointer hover:bg-sunken" onClick={() => setOpenRun(r.id)}>
                        <td className="py-2.5 pl-5">
                          <div className="font-medium">{r.taskName}</div>
                          <div className="text-[12px] text-ink-3">{r.error ?? `Started by ${r.source}`}</div>
                        </td>
                        <td className="px-3 text-ink-2">{relative(r.startedAt)}</td>
                        <td className="num px-3 text-ink-2">{duration(r.durationMs)}</td>
                        <td className="pr-5 text-right">
                          <StatusPill status={r.status} />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : (
                <p className="px-5 py-6 text-[13px] text-ink-2">No runs yet. Use “Run now” on a task to try it.</p>
              )}
            </Panel>
          </div>

          <div className="space-y-6">
            <Panel className="p-5">
              <h2 className="text-[15px]">Automation activity</h2>
              <dl className="mt-4 grid grid-cols-2 gap-x-4 gap-y-4">
                <Stat label="Runs today" value={stats?.runsToday ?? 0} />
                <Stat label="Failed today" value={stats?.failedToday ?? 0} tone={stats?.failedToday ? "bad" : undefined} />
                <Stat
                  label="Success rate, 7 days"
                  value={stats?.successRate7d == null ? "—" : `${Math.round(stats.successRate7d * 100)}%`}
                />
                <Stat label="Average run time" value={duration(stats?.avgDurationMs7d == null ? null : Math.round(stats.avgDurationMs7d))} />
                <Stat label="Enabled tasks" value={`${stats?.enabledTasks ?? 0} of ${stats?.totalTasks ?? 0}`} />
              </dl>
              {stats && <WeekBars days={stats.activity} />}
            </Panel>

            <Panel>
              <PanelHeader title="System activity" />
              <ol className="max-h-[360px] space-y-0 overflow-y-auto px-5 py-3">
                {events.map((e) => (
                  <li key={e.id} className="flex gap-3 py-1.5 text-[12.5px]">
                    <span className={`mt-1.5 size-1.5 shrink-0 rounded-full ${levelDot[e.level]}`} />
                    <span className="min-w-0 flex-1 text-ink">{e.message}</span>
                    <span className="shrink-0 text-ink-3" title={new Date(e.ts).toLocaleString()}>
                      {relative(e.ts)}
                    </span>
                  </li>
                ))}
              </ol>
            </Panel>
          </div>
        </div>
      </div>
      <RunDrawer runId={openRun} onClose={() => setOpenRun(null)} />
    </Page>
  );
}

const levelDot: Record<LogLevel, string> = { info: "bg-ink-3", success: "bg-ok", warning: "bg-signal", error: "bg-bad" };

function Stat({ label, value, tone }: { label: string; value: React.ReactNode; tone?: "bad" }) {
  return (
    <div>
      <dt className="text-[12px] text-ink-2">{label}</dt>
      <dd className={`num mt-0.5 font-display text-[22px] leading-tight font-semibold ${tone === "bad" ? "text-bad" : ""}`}>{value}</dd>
    </div>
  );
}

/** Seven days of runs: succeeded (solid) with failed stacked on top (hatched). */
function WeekBars({ days }: { days: DayActivity[] }) {
  const max = Math.max(1, ...days.map((d) => d.success + d.failed));
  const H = 72;
  const [hover, setHover] = useState<number | null>(null);
  return (
    <figure className="mt-6">
      <figcaption className="mb-2 flex items-center justify-between text-[12px] text-ink-2">
        <span>Runs per day</span>
        <span className="flex gap-3">
          <span className="inline-flex items-center gap-1">
            <span className="size-2.5 rounded-sm bg-ok" /> Succeeded
          </span>
          <span className="inline-flex items-center gap-1">
            <svg className="size-2.5 rounded-sm" viewBox="0 0 10 10" aria-hidden>
              <rect width="10" height="10" fill="var(--bad)" />
              <path d="M-2 8 L8 -2 M2 12 L12 2" stroke="var(--panel)" strokeWidth="1.6" />
            </svg>
            Failed
          </span>
        </span>
      </figcaption>
      <div className="relative">
        <svg viewBox={`0 0 ${days.length * 40} ${H + 18}`} className="w-full" role="img" aria-label="Runs per day for the last 7 days">
          <defs>
            <pattern id="hatch" width="5" height="5" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
              <rect width="5" height="5" fill="var(--bad)" />
              <line x1="0" y1="0" x2="0" y2="5" stroke="var(--panel)" strokeWidth="1.6" />
            </pattern>
          </defs>
          <line x1="0" x2={days.length * 40} y1={H} y2={H} stroke="var(--line)" />
          {days.map((d, i) => {
            const okH = (d.success / max) * (H - 4);
            const badH = (d.failed / max) * (H - 4);
            const x = i * 40 + 10;
            const label = new Date(`${d.date}T12:00:00`).toLocaleDateString(undefined, { weekday: "narrow" });
            return (
              <g key={d.date} onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)}>
                <rect x={i * 40} y={0} width={40} height={H + 18} fill="transparent" />
                {okH > 0 && <rect x={x} y={H - okH} width={20} height={okH} rx={3} fill="var(--ok)" opacity={hover === null || hover === i ? 1 : 0.5} />}
                {badH > 0 && (
                  <rect x={x} y={H - okH - badH - (okH > 0 ? 2 : 0)} width={20} height={badH} rx={3} fill="url(#hatch)" opacity={hover === null || hover === i ? 1 : 0.5} />
                )}
                <text x={x + 10} y={H + 14} textAnchor="middle" fontSize="10.5" fill="var(--ink-3)">
                  {label}
                </text>
              </g>
            );
          })}
        </svg>
        {hover !== null && (
          <div
            className="pointer-events-none absolute -top-2 z-10 -translate-x-1/2 -translate-y-full rounded-md border border-line bg-panel px-2.5 py-1.5 text-[12px] whitespace-nowrap shadow-pop"
            style={{ left: `${((hover + 0.5) / days.length) * 100}%` }}
          >
            <div className="font-medium">{new Date(`${days[hover].date}T12:00:00`).toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" })}</div>
            <div className="text-ink-2">
              {days[hover].success} succeeded · {days[hover].failed} failed
            </div>
          </div>
        )}
      </div>
    </figure>
  );
}
