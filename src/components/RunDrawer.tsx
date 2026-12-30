import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { ChevronDown, Square, X } from "lucide-react";
import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { api } from "../lib/api";
import { duration, formatDateTime, sourceLabel } from "../lib/format";
import { useRunLogs } from "../lib/queries";
import type { LogLevel, RunLog } from "../lib/types";
import { Button, IconButton, StatusPill } from "./ui";
import { locale, tr } from "../lib/i18n";

const levelStyle: Record<LogLevel, string> = {
  info: "bg-ink-3",
  success: "bg-ok",
  warning: "bg-signal",
  error: "bg-bad",
};

/** Side panel with a run's summary and its step-by-step log. */
export function RunDrawer({ runId, onClose }: { runId: number | null; onClose: () => void }) {
  const { data: run } = useQuery({
    queryKey: ["runs", "one", runId],
    queryFn: () => api.getRun(runId!),
    enabled: runId !== null,
    refetchInterval: (q) => (q.state.data?.status === "running" ? 1000 : false),
  });
  const { data: logs = [], refetch } = useRunLogs(runId);

  useEffect(() => {
    if (run?.status === "running") {
      const t = window.setInterval(() => refetch(), 1000);
      return () => window.clearInterval(t);
    }
  }, [run?.status, refetch]);

  useEffect(() => {
    if (runId === null) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [runId, onClose]);

  if (runId === null) return null;
  return (
    <div className="fixed inset-0 z-40 flex justify-end bg-black/25" onClick={onClose}>
      <aside
        role="dialog"
        aria-label={tr("Run details")}
        className="drawer-in flex h-full w-[min(640px,100vw)] flex-col border-s border-line bg-panel shadow-pop"
        onClick={(e) => e.stopPropagation()}
      >
        <header className="flex items-start justify-between gap-4 border-b border-line px-6 pt-5 pb-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h2 className="truncate text-[18px]">{run?.taskName ?? tr("Run")}</h2>
              {run && <StatusPill status={run.status} />}
            </div>
            {run && (
              <p className="mt-1 text-[12.5px] text-ink-2">
                {tr("Run #{0} · started {1} by {2} · {3} · {4}/{5} steps succeeded", run.id, formatDateTime(run.startedAt), sourceLabel(run.source), duration(run.durationMs), run.stepsOk, run.stepsTotal)}
              </p>
            )}
          </div>
          <div className="flex items-center gap-1">
            {run?.status === "running" && (
              <Button size="sm" variant="danger" icon={<Square className="size-3.5" />} onClick={() => api.cancelRun(run.id)}>
                {tr("Stop")}
              </Button>
            )}
            <IconButton label={tr("Close")} onClick={onClose}>
              <X className="size-4" />
            </IconButton>
          </div>
        </header>
        {run?.error && (
          <div className="mx-6 mt-4 rounded-md border border-bad/30 bg-bad-soft px-3.5 py-2.5 text-[13px] text-bad" data-selectable>
            {run.error}
          </div>
        )}
        <ol className="flex-1 overflow-y-auto px-6 py-4">
          {logs.map((l) => (
            <LogLine key={l.id} log={l} />
          ))}
          {logs.length === 0 && <p className="text-[13px] text-ink-2">{tr("No log entries.")}</p>}
        </ol>
        {run && !run.taskId.startsWith("quick-") && (
          <footer className="border-t border-line px-6 py-3 text-[12.5px]">
            <Link to={`/tasks/${run.taskId}/edit`} className="font-medium text-ink-2 hover:text-ink" onClick={onClose}>
              {tr("Open task")}
            </Link>
          </footer>
        )}
      </aside>
    </div>
  );
}

function LogLine({ log }: { log: RunLog }) {
  const [open, setOpen] = useState(log.level === "error");
  return (
    <li className="relative border-s border-line pb-3.5 ps-5 last:pb-0">
      <span className={clsx("absolute top-1.5 -start-[5px] size-[9px] rounded-full ring-2 ring-panel", levelStyle[log.level])} />
      <div className="flex items-baseline gap-2">
        <span className="num shrink-0 text-[11.5px] text-ink-3">{new Date(log.ts).toLocaleTimeString(locale)}</span>
        {log.stepName && <span className="min-w-0 truncate text-[12.5px] font-semibold">{log.stepName}</span>}
        {log.durationMs !== null && <span className="num shrink-0 text-[11.5px] text-ink-3">{duration(log.durationMs)}</span>}
      </div>
      <p className={clsx("mt-0.5 text-[13px]", log.level === "error" ? "text-bad" : "text-ink-2")} data-selectable>
        {log.message}
      </p>
      {log.output && (
        <div className="mt-1.5">
          <button onClick={() => setOpen(!open)} className="inline-flex items-center gap-1 text-[12px] font-medium text-ink-2 hover:text-ink">
            <ChevronDown className={clsx("size-3.5 transition-transform", !open && "-rotate-90 rtl:rotate-90")} />
            {tr("Output")}
          </button>
          {open && (
            <pre className="code mt-1.5 max-h-72 overflow-auto rounded-md bg-sunken p-3 text-[12px] whitespace-pre-wrap text-ink">{log.output}</pre>
          )}
        </div>
      )}
    </li>
  );
}
