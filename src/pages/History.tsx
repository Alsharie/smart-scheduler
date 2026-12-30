import { save } from "@tauri-apps/plugin-dialog";
import { Download, History as HistoryIcon, Search } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Page, PageHeader } from "../components/PageHeader";
import { RunDrawer } from "../components/RunDrawer";
import { Button, Empty, Input, Panel, Select, StatusPill } from "../components/ui";
import { api, errorText } from "../lib/api";
import { duration, formatDateTime, localNow } from "../lib/format";
import { useRuns, useTasks } from "../lib/queries";
import type { RunFilter, RunStatus } from "../lib/types";

const PAGE = 50;

function useDebounced<T>(value: T, ms = 250) {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return v;
}

export function History() {
  const { data: tasks = [] } = useTasks();
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState<RunStatus | "">("");
  const [taskId, setTaskId] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [page, setPage] = useState(0);
  const [openRun, setOpenRun] = useState<number | null>(null);
  const q = useDebounced(search);

  useEffect(() => setPage(0), [q, status, taskId, from, to]);

  const filter: RunFilter = {
    search: q || null,
    status: status || null,
    taskId: taskId || null,
    from: from ? new Date(`${from}T00:00:00`).toISOString() : null,
    to: to ? new Date(`${to}T23:59:59.999`).toISOString() : null,
    limit: PAGE,
    offset: page * PAGE,
  };
  const { data, isFetching } = useRuns(filter);
  const runs = data?.runs ?? [];
  const total = data?.total ?? 0;
  const filtered = !!(q || status || taskId || from || to);

  const exportAll = async () => {
    const path = await save({ defaultPath: `smart-scheduler-history-${localNow().slice(0, 10)}.csv`, filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (!path) return;
    try {
      await api.exportHistory(path, { ...filter, limit: undefined, offset: undefined });
      toast.success(`Exported ${total} run(s)`);
    } catch (e) {
      toast.error(errorText(e));
    }
  };

  return (
    <Page>
      <PageHeader
        title="Execution history"
        description="Every run, with each step's result, output and timing. Search looks inside step messages and command output too."
        actions={
          <Button icon={<Download className="size-4" />} disabled={total === 0} onClick={exportAll} title="Saves the runs shown here as a table for Excel">
            {filtered ? `Export these ${total}` : "Export"}
          </Button>
        }
      />
      <div className="px-8">
        <div className="mb-4 flex flex-wrap items-end gap-3">
          <div className="relative w-72">
            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-ink-3" />
            <input className="field-input pl-9" aria-label="Search runs" placeholder="Search runs, errors and output" value={search} onChange={(e) => setSearch(e.target.value)} />
          </div>
          <Select className="w-44" value={status} onChange={(e) => setStatus(e.target.value as RunStatus | "")} aria-label="Status">
            <option value="">Any result</option>
            <option value="success">Succeeded</option>
            <option value="failed">Failed</option>
            <option value="partial">Partly failed</option>
            <option value="cancelled">Cancelled</option>
            <option value="interrupted">Interrupted</option>
            <option value="running">Running</option>
          </Select>
          <Select className="w-56" value={taskId} onChange={(e) => setTaskId(e.target.value)} aria-label="Task">
            <option value="">All tasks</option>
            {tasks.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </Select>
          <div className="flex flex-wrap items-center gap-2 text-[13px] text-ink-2">
            <Input type="date" className="w-40" value={from} onChange={(e) => setFrom(e.target.value)} aria-label="From date" />
            to
            <Input type="date" className="w-40" value={to} onChange={(e) => setTo(e.target.value)} aria-label="To date" />
          </div>
          {filtered && (
            <Button
              variant="ghost"
              onClick={() => {
                setSearch("");
                setStatus("");
                setTaskId("");
                setFrom("");
                setTo("");
              }}
            >
              Clear filters
            </Button>
          )}
        </div>

        <Panel className={isFetching ? "opacity-80 transition-opacity" : ""}>
          {runs.length === 0 ? (
            <Empty icon={<HistoryIcon className="size-8" />} title={filtered ? "No runs match these filters" : "No runs yet"}>
              {filtered ? "Try a wider date range or another search." : "Runs appear here as soon as a task runs, on schedule or with “Run now”."}
            </Empty>
          ) : (
            <table className="w-full table-fixed text-[13px]">
              <colgroup>
                <col />
                <col className="w-[190px]" />
                <col className="w-[130px]" />
                <col className="w-[80px]" />
                <col className="w-[110px]" />
                <col className="w-[150px]" />
              </colgroup>
              <thead>
                <tr className="border-b border-line text-left text-[12px] text-ink-2">
                  <th className="py-2.5 pl-5 font-medium">Task</th>
                  <th className="py-2.5 font-medium">Started</th>
                  <th className="py-2.5 font-medium">Started by</th>
                  <th className="py-2.5 font-medium">Steps</th>
                  <th className="py-2.5 font-medium">Duration</th>
                  <th className="py-2.5 pr-5 text-right font-medium">Result</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {runs.map((r) => (
                  <tr key={r.id} className="cursor-pointer hover:bg-sunken/60" onClick={() => setOpenRun(r.id)}>
                    <td className="py-2.5 pr-4 pl-5">
                      <div className="truncate font-medium">{r.taskName}</div>
                      {r.error && <div className="truncate text-[12px] text-ink-3">{r.error}</div>}
                    </td>
                    <td className="num py-2.5 pr-4 whitespace-nowrap text-ink-2">{formatDateTime(r.startedAt)}</td>
                    <td className="py-2.5 pr-4 text-ink-2 capitalize">{r.source}</td>
                    <td className="num py-2.5 pr-4 text-ink-2">
                      {r.stepsOk}/{r.stepsTotal}
                    </td>
                    <td className="num py-2.5 pr-4 text-ink-2">{duration(r.durationMs)}</td>
                    <td className="py-2.5 pr-5 text-right">
                      <StatusPill status={r.status} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {total > PAGE && (
            <footer className="flex items-center justify-between border-t border-line px-5 py-2.5 text-[12.5px] text-ink-2">
              <span className="num">
                {page * PAGE + 1}–{Math.min(total, (page + 1) * PAGE)} of {total}
              </span>
              <div className="flex gap-2">
                <Button size="sm" disabled={page === 0} onClick={() => setPage(page - 1)}>
                  Newer
                </Button>
                <Button size="sm" disabled={(page + 1) * PAGE >= total} onClick={() => setPage(page + 1)}>
                  Older
                </Button>
              </div>
            </footer>
          )}
        </Panel>
      </div>
      <RunDrawer runId={openRun} onClose={() => setOpenRun(null)} />
    </Page>
  );
}
