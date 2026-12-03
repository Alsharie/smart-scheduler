import { save } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { AlertTriangle, CopyPlus, Download, ListChecks, Pencil, Play, Plus, Search, ShieldAlert, ShieldCheck, Trash2, Upload, Workflow } from "lucide-react";
import { useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { ApprovalReview } from "../components/ApprovalReview";
import { Menu } from "../components/Menu";
import { Page, PageHeader } from "../components/PageHeader";
import { Button, ConfirmDialog, Empty, IconButton, Modal, Panel, StatusPill, Switch, Tag } from "../components/ui";
import { api, errorText } from "../lib/api";
import { describeTrigger, triggerIcon } from "../lib/catalog";
import { formatClock, relative } from "../lib/format";
import { useTaskActions, useTasks } from "../lib/queries";
import type { Task } from "../lib/types";
import { importTasksFlow } from "./Settings";

type Filter = "all" | "enabled" | "disabled" | "approval" | "failing";

export function Tasks() {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const filter = (params.get("filter") as Filter) || "all";
  const [query, setQuery] = useState("");
  const { data: tasks = [], isLoading } = useTasks();
  const actions = useTaskActions();
  const [toDelete, setToDelete] = useState<Task | null>(null);
  const [toApprove, setToApprove] = useState<Task | null>(null);

  const unapproved = (t: Task) => !t.approved && !t.loadError;

  const counts = useMemo(
    () => ({
      all: tasks.length,
      enabled: tasks.filter((t) => t.enabled).length,
      disabled: tasks.filter((t) => !t.enabled).length,
      approval: tasks.filter(unapproved).length,
      failing: tasks.filter((t) => t.lastStatus === "failed" || t.lastStatus === "interrupted").length,
    }),
    [tasks],
  );

  const shown = tasks.filter((t) => {
    if (filter === "enabled" && !t.enabled) return false;
    if (filter === "disabled" && t.enabled) return false;
    if (filter === "approval" && !unapproved(t)) return false;
    if (filter === "failing" && !(t.lastStatus === "failed" || t.lastStatus === "interrupted")) return false;
    const q = query.trim().toLowerCase();
    return !q || t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q);
  });

  const exportOne = async (t: Task) => {
    const path = await save({ defaultPath: `${t.name.replace(/[\\/:*?"<>|]/g, "_")}.scheduler.json`, filters: [{ name: "Smart Scheduler", extensions: ["json"] }] });
    if (!path) return;
    try {
      await api.exportTasks(path, [t.id]);
      toast.success(`Exported “${t.name}”`);
    } catch (e) {
      toast.error(errorText(e));
    }
  };

  return (
    <Page>
      <PageHeader
        title="Scheduled tasks"
        description="Everything this PC does on its own. Turn a task off to keep it without running it."
        actions={
          <>
            <Button icon={<Upload className="size-4" />} onClick={importTasksFlow}>
              Import
            </Button>
            <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
              Create automation
            </Button>
          </>
        }
      />
      <div className="px-8">
        <div className="mb-4 flex flex-wrap items-center gap-3">
          <div className="flex flex-wrap gap-1.5" role="tablist" aria-label="Filter tasks">
            {(
              [
                ["all", "All"],
                ["enabled", "On"],
                ["disabled", "Off"],
                ["approval", "Needs approval"],
                ["failing", "Failing"],
              ] as [Filter, string][]
            ).map(([key, label]) => (
              <button
                key={key}
                role="tab"
                aria-selected={filter === key}
                onClick={() => setParams(key === "all" ? {} : { filter: key })}
                className={clsx(
                  "rounded-full border px-3 py-1 text-[12.5px] font-medium transition-colors",
                  filter === key ? "border-ink bg-ink text-panel" : "border-line bg-panel text-ink-2 hover:border-line-strong hover:text-ink",
                )}
              >
                {label} <span className="num opacity-60">{counts[key]}</span>
              </button>
            ))}
          </div>
          <div className="relative ml-auto w-64">
            <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-ink-3" />
            <input className="field-input pl-9" placeholder="Search tasks" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        </div>

        <Panel>
          {!isLoading && shown.length === 0 ? (
            tasks.length === 0 ? (
              <Empty
                icon={<ListChecks className="size-8" />}
                title="No tasks yet"
                action={
                  <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
                    Create automation
                  </Button>
                }
              >
                Create one from scratch, or import tasks exported from another PC.
              </Empty>
            ) : (
              <Empty title="No tasks match">Try another filter or search.</Empty>
            )
          ) : (
            <table className="w-full table-fixed text-[13px]">
              <colgroup>
                <col className="w-[68px]" />
                <col />
                <col className="w-[26%]" />
                <col className="w-[130px]" />
                <col className="w-[120px]" />
                <col className="w-[124px]" />
              </colgroup>
              <thead>
                <tr className="border-b border-line text-left text-[12px] text-ink-2">
                  <th className="py-2.5 pl-5 font-medium">
                    <span className="sr-only">On</span>
                  </th>
                  <th className="py-2.5 font-medium">Task</th>
                  <th className="py-2.5 font-medium">Runs</th>
                  <th className="py-2.5 font-medium">Last run</th>
                  <th className="py-2.5 font-medium">Next run</th>
                  <th />
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {shown.map((t) => {
                  const pending = unapproved(t);
                  const TrigIcon = t.triggers[0] ? triggerIcon(t.triggers[0]) : null;
                  return (
                    <tr key={t.id} className={clsx("group hover:bg-sunken/60", !t.enabled && "text-ink-2")}>
                      <td className="py-3 pl-5 align-top">
                        <Switch
                          checked={t.enabled}
                          disabled={!!t.loadError && !t.enabled}
                          label={t.enabled ? `Turn off “${t.name}”` : `Turn on “${t.name}”`}
                          onChange={(enabled) => actions.setEnabled.mutate({ id: t.id, enabled })}
                        />
                      </td>
                      <td className="py-3 pr-4 align-top">
                        <button className="block max-w-full text-left" onClick={() => navigate(`/tasks/${t.id}/edit`)}>
                          <span className="block truncate text-[14px] font-semibold text-ink">{t.name}</span>
                          {t.description && <span className="block truncate text-[12.5px] text-ink-2">{t.description}</span>}
                        </button>
                        <div className="mt-1.5 flex flex-wrap gap-1.5">
                          {t.loadError ? (
                            <Tag tone="bad" title="Saved in a format this version can't read. It is kept unchanged and won't run.">
                              <AlertTriangle className="size-3" /> Can't be read
                            </Tag>
                          ) : (
                            <>
                              {pending && (
                                <Tag tone="signal" title="This task won't run until you review its actions">
                                  <ShieldAlert className="size-3" /> Needs approval
                                </Tag>
                              )}
                              <Tag>{t.steps.length} step{t.steps.length === 1 ? "" : "s"}</Tag>
                            </>
                          )}
                        </div>
                      </td>
                      <td className="py-3 pr-4 align-top text-ink-2">
                        {t.triggers.length === 0 ? (
                          <span className="text-ink-3">Only when run manually</span>
                        ) : (
                          <span className="flex items-start gap-1.5">
                            {TrigIcon && <TrigIcon className="mt-0.5 size-3.5 shrink-0 text-ink-3" />}
                            <span>
                              {describeTrigger(t.triggers[0])}
                              {t.triggers.length > 1 && <span className="text-ink-3"> +{t.triggers.length - 1} more</span>}
                            </span>
                          </span>
                        )}
                      </td>
                      <td className="py-3 pr-4 align-top">
                        {t.lastStatus ? (
                          <div className="flex flex-col items-start gap-1">
                            <StatusPill status={t.lastStatus} />
                            <span className="text-[12px] text-ink-3">{relative(t.lastRunAt)}</span>
                          </div>
                        ) : (
                          <span className="text-ink-3">Never</span>
                        )}
                      </td>
                      <td className="py-3 pr-4 align-top">
                        {t.enabled && t.nextRunAt ? (
                          <div>
                            <div className="num font-medium text-ink">{formatClock(t.nextRunAt)}</div>
                            <div className="text-[12px] text-ink-3">{relative(t.nextRunAt)}</div>
                          </div>
                        ) : (
                          <span className="text-ink-3">{t.enabled ? (t.triggers.some((x) => !["once", "interval", "daily", "weekly", "monthly", "yearly", "cron"].includes(x.type)) ? "On event" : "—") : "Off"}</span>
                        )}
                      </td>
                      <td className="py-3 pr-3 align-top">
                        <div className="flex justify-end gap-0.5">
                          <IconButton label={`Run “${t.name}” now`} onClick={() => (pending ? setToApprove(t) : actions.runNow.mutate(t))}>
                            <Play className="size-4" />
                          </IconButton>
                          <IconButton label={`Edit “${t.name}”`} onClick={() => navigate(`/tasks/${t.id}/edit`)}>
                            <Pencil className="size-4" />
                          </IconButton>
                          <Menu
                            items={[
                              pending && { label: "Review and approve", icon: <ShieldCheck />, onSelect: () => setToApprove(t) },
                              { label: "Open in workflow builder", icon: <Workflow />, onSelect: () => navigate(`/workflows/${t.id}`) },
                              { label: "Duplicate", icon: <CopyPlus />, onSelect: () => actions.duplicate.mutate(t) },
                              { label: "Export", icon: <Download />, onSelect: () => exportOne(t) },
                              { label: "Delete", icon: <Trash2 />, tone: "danger", onSelect: () => setToDelete(t) },
                            ]}
                          />
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </Panel>
      </div>

      <ConfirmDialog
        open={!!toDelete}
        title={`Delete “${toDelete?.name}”?`}
        confirmLabel="Delete task"
        onClose={() => setToDelete(null)}
        onConfirm={() => {
          if (toDelete) actions.remove.mutate(toDelete);
          setToDelete(null);
        }}
      >
        The task and its schedule are removed. Its past runs stay in Execution history.
      </ConfirmDialog>

      <Modal
        open={!!toApprove}
        onClose={() => setToApprove(null)}
        title="Review and approve"
        width={640}
        footer={
          <>
            <Button variant="ghost" onClick={() => setToApprove(null)}>
              Cancel
            </Button>
            <Button
              variant="primary"
              icon={<ShieldCheck className="size-4" />}
              loading={actions.approve.isPending}
              onClick={() => toApprove && actions.approve.mutate(toApprove, { onSuccess: () => setToApprove(null) })}
            >
              Approve these actions
            </Button>
          </>
        }
      >
        {toApprove && <ApprovalReview task={toApprove} allTasks={tasks} />}
      </Modal>
    </Page>
  );
}
