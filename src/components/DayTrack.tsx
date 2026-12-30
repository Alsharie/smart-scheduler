import { locale, tr } from "../lib/i18n";
import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { api } from "../lib/api";
import { formatClock } from "../lib/format";
import type { Run, Task } from "../lib/types";
import { statusDot, statusLabel } from "./ui";

const HOURS = [0, 3, 6, 9, 12, 15, 18, 21, 24];
const MAX_ROWS = 7;

function dayBounds() {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  const end = new Date(start);
  end.setDate(end.getDate() + 1);
  return { start: start.getTime(), end: end.getTime() };
}

const pct = (t: number, b: { start: number; end: number }) => ((t - b.start) / (b.end - b.start)) * 100;

/**
 * Today as a timetable: one row per automation, finished runs as filled
 * signal dots, upcoming scheduled runs as hollow markers, and a live "now" line.
 */
export function DayTrack({ tasks, runs }: { tasks: Task[]; runs: Run[] }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(t);
  }, []);
  const bounds = dayBounds();
  const nowPct = pct(now, bounds);

  const scheduled = tasks.filter((t) => t.enabled && t.nextRunAt);
  const { data: upcoming } = useQuery({
    queryKey: ["daytrack", scheduled.map((t) => `${t.id}:${t.updatedAt}:${t.nextRunAt}`).join("|")],
    queryFn: async () => {
      const entries = await Promise.all(
        scheduled.map(async (t) => [t.id, (await api.previewSchedule(t.triggers, t.options, 48)).map((s) => new Date(s).getTime())] as const),
      );
      return new Map(entries);
    },
    staleTime: 60_000,
  });

  const rows = useMemo(() => {
    const ranRows = new Map<string, Run[]>();
    for (const r of runs) {
      const t = new Date(r.startedAt).getTime();
      if (t < bounds.start || r.taskId.startsWith("quick-")) continue;
      ranRows.set(r.taskId, [...(ranRows.get(r.taskId) ?? []), r]);
    }
    const ids = new Set([...ranRows.keys(), ...scheduled.map((t) => t.id)]);
    const list = [...ids]
      .map((id) => {
        const task = tasks.find((t) => t.id === id);
        const future = (upcoming?.get(id) ?? []).filter((t) => t > now && t < bounds.end);
        const past = ranRows.get(id) ?? [];
        const name = task?.name ?? past[0]?.taskName ?? tr("Deleted task");
        return { id, name, task, future, past, sort: future[0] ?? Infinity };
      })
      .filter((r) => r.future.length || r.past.length);
    list.sort((a, b) => a.sort - b.sort || a.name.localeCompare(b.name));
    return list;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [runs, tasks, upcoming, now, bounds.start, bounds.end]);

  const shown = rows.slice(0, MAX_ROWS);

  return (
    <div className="relative">
      {/* Hour ruler */}
      <div className="relative ms-[180px] h-7">
        {HOURS.filter((h) => Math.abs((h / 24) * 100 - nowPct) > 5).map((h) => (
          <span
            key={h}
            className={clsx(
              "num absolute bottom-1 -translate-x-1/2 rtl:translate-x-1/2 font-display text-[12px] font-medium text-ink-3",
              h === 0 && "translate-x-0 rtl:translate-x-0",
              h === 24 && "-translate-x-full rtl:translate-x-full",
            )}
            style={{ insetInlineStart: `${(h / 24) * 100}%` }}
          >
            {String(h % 24).padStart(2, "0")}:00
          </span>
        ))}
      </div>

      <div className="relative">
        {/* Grid lines */}
        <div className="pointer-events-none absolute inset-y-0 end-0 start-[180px]">
          {HOURS.map((h) => (
            <div key={h} className="absolute inset-y-0 w-px bg-line" style={{ insetInlineStart: `${(h / 24) * 100}%` }} />
          ))}
          <div className="absolute inset-y-0 start-0 bg-sunken/70" style={{ width: `${nowPct}%` }} />
          <div className="absolute -top-1.5 -bottom-1 w-0.5 rounded bg-signal" style={{ insetInlineStart: `${nowPct}%` }}>
            <span className="num absolute -top-6 left-1/2 -translate-x-1/2 rounded bg-signal px-1.5 py-px font-display text-[11.5px] font-semibold whitespace-nowrap text-signal-ink">
              {new Date(now).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })}
            </span>
          </div>
        </div>

        {shown.length === 0 && (
          <div className="relative ms-[180px] py-8 text-center text-[13px] text-ink-2">{tr("Nothing has run or is scheduled for the rest of today.")}</div>
        )}

        {shown.map((row) => (
          <div key={row.id} className="relative flex h-11 items-center border-b border-line/70 last:border-b-0">
            <div className="w-[180px] shrink-0 truncate pe-4 text-[13px] font-medium">
              {row.task ? (
                <Link to={`/tasks/${row.id}/edit`} className="hover:text-signal-text">
                  {row.name}
                </Link>
              ) : (
                <span className="text-ink-3">{row.name}</span>
              )}
            </div>
            <div className="relative h-full flex-1">
              {row.past.map((r) => (
                <span
                  key={r.id}
                  title={`${formatClock(r.startedAt)} · ${statusLabel(r.status)}`}
                  className={clsx("absolute top-1/2 size-2.5 -translate-x-1/2 rtl:translate-x-1/2 -translate-y-1/2 rounded-full ring-2 ring-panel", statusDot(r.status))}
                  style={{ insetInlineStart: `${pct(new Date(r.startedAt).getTime(), bounds)}%` }}
                />
              ))}
              {row.future.slice(0, 40).map((t) => (
                <span
                  key={t}
                  title={tr("Scheduled {0}", formatClock(new Date(t).toISOString()))}
                  className="absolute top-1/2 size-2.5 -translate-x-1/2 rtl:translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-ink-2 bg-panel"
                  style={{ insetInlineStart: `${pct(t, bounds)}%` }}
                />
              ))}
            </div>
          </div>
        ))}
      </div>
      {rows.length > MAX_ROWS && (
        <p className="mt-2 ms-[180px] text-[12px] text-ink-3">
          {tr("{0} more automation(s) today — see", rows.length - MAX_ROWS)}{" "}<Link to="/tasks" className="underline">{tr("Scheduled tasks")}</Link>.
        </p>
      )}
      <div className="mt-4 ms-[180px] flex flex-wrap gap-4 text-[12px] text-ink-2">
        <Legend cls="bg-ok" label={tr("Succeeded")} />
        <Legend cls="bg-bad" label={tr("Failed")} />
        <Legend cls="bg-run" label={tr("Running")} />
        <Legend cls="border-2 border-ink-2 bg-panel" label={tr("Scheduled")} />
      </div>
    </div>
  );
}

function Legend({ cls, label }: { cls: string; label: string }) {
  return (
    <span className="inline-flex items-center gap-1.5">
      <span className={clsx("size-2.5 rounded-full", cls)} />
      {label}
    </span>
  );
}
