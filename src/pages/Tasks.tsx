import { save } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { AlertTriangle, ArchiveRestore, CopyPlus, Download, ListChecks, Pencil, Play, Plus, Search, ShieldAlert, ShieldCheck, Tag as TagIcon, Trash2, Upload, Workflow } from "lucide-react";
import { useMemo, useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { ApprovalReview } from "../components/ApprovalReview";
import { DeletedTasksDialog, useDeletedTasks } from "../components/DeletedTasks";
import { Menu } from "../components/Menu";
import { Page, PageHeader } from "../components/PageHeader";
import { uniqueTags } from "../components/Tags";
import { Button, Empty, Field, IconButton, Input, Modal, Panel, Select, StatusPill, Switch, Tag } from "../components/ui";
import { api, errorText } from "../lib/api";
import { TIME_TRIGGERS, describeTrigger, triggerIcon } from "../lib/catalog";
import { formatClock, relative } from "../lib/format";
import { useTaskActions, useTasks } from "../lib/queries";
import type { Task } from "../lib/types";
import { importTasksFlow } from "./Settings";
import { tr } from "../lib/i18n";

type Filter = "all" | "enabled" | "disabled" | "approval" | "failing";

type Sort = "created" | "name" | "next" | "last";

const SORTS: [Sort, string][] = [
  ["created", tr("Oldest first")],
  ["name", tr("Name")],
  ["next", tr("Next run")],
  ["last", tr("Last run")],
];

/** Missing times go last. */
const compare: Record<Sort, (a: Task, b: Task) => number> = {
  created: () => 0,
  name: (a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }),
  next: (a, b) => (a.enabled && a.nextRunAt ? a.nextRunAt : "~").localeCompare(b.enabled && b.nextRunAt ? b.nextRunAt : "~"),
  last: (a, b) => (b.lastRunAt ?? "").localeCompare(a.lastRunAt ?? ""),
};

export function Tasks() {
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const filter = (params.get("filter") as Filter) || "all";
  const [query, setQuery] = useState("");
  const { data: tasks = [], isLoading } = useTasks();
  const actions = useTaskActions();
  const [sort, setSort] = useState<Sort>(() => (localStorage.getItem("tasks-sort") as Sort) in compare ? (localStorage.getItem("tasks-sort") as Sort) : "created");
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [showDeleted, setShowDeleted] = useState(false);
  const [tagging, setTagging] = useState(false);
  const { data: deleted = [] } = useDeletedTasks();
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

  const tags = useMemo(() => uniqueTags(tasks.flatMap((t) => t.tags ?? [])), [tasks]);
  // A tag whose last task lost it can't be chosen any more.
  const tag = tags.includes(params.get("tag") ?? "") ? params.get("tag") : null;
  const hasTag = (t: Task, wanted: string) => !!t.tags?.some((x) => x.toLowerCase() === wanted.toLowerCase());
  const go = (next: { filter?: Filter; tag?: string | null }) => {
    const f = next.filter ?? filter;
    const g = next.tag === undefined ? tag : next.tag;
    setParams({ ...(f !== "all" && { filter: f }), ...(g && { tag: g }) });
  };

  const matching = tasks.filter((t) => {
    if (filter === "enabled" && !t.enabled) return false;
    if (filter === "disabled" && t.enabled) return false;
    if (filter === "approval" && !unapproved(t)) return false;
    if (filter === "failing" && !(t.lastStatus === "failed" || t.lastStatus === "interrupted")) return false;
    if (tag && !hasTag(t, tag)) return false;
    const q = query.trim().toLowerCase();
    return !q || [t.name, t.description, ...(t.tags ?? [])].some((x) => x.toLowerCase().includes(q));
  });
  const shown = [...matching].sort(compare[sort]);
  // Only what is visible is acted on.
  const selected = shown.filter((t) => picked.has(t.id));
  const pick = (ids: string[], on: boolean) => {
    const next = new Set(picked);
    for (const id of ids) if (on) next.add(id); else next.delete(id);
    setPicked(next);
  };
  const change = (list: Task[], done: string, work: (t: Task) => Promise<unknown>) => actions.each.mutate({ tasks: list, change: work, done });

  const exportTasks = async (list: Task[]) => {
    const name = list.length === 1 ? `${list[0].name.replace(/[\\/:*?"<>|]/g, "_")}.scheduler.json` : "smart-scheduler-tasks.json";
    const path = await save({ defaultPath: name, filters: [{ name: "Smart Scheduler", extensions: ["json"] }] });
    if (!path) return;
    try {
      const n = await api.exportTasks(path, list.map((t) => t.id));
      toast.success(list.length === 1 ? tr("Exported “{0}”", list[0].name) : tr("Exported {0} task(s)", n));
    } catch (e) {
      toast.error(errorText(e));
    }
  };

  return (
    <Page>
      <PageHeader
        title={tr("Scheduled tasks")}
        description={tr("Everything this PC does on its own. Turn a task off to keep it without running it.")}
        actions={
          <>
            {deleted.length > 0 && (
              <Button variant="ghost" icon={<ArchiveRestore className="size-4" />} onClick={() => setShowDeleted(true)}>
                {tr("Recently deleted")}
              </Button>
            )}
            <Button icon={<Upload className="size-4" />} onClick={importTasksFlow}>
              {tr("Import")}
            </Button>
            <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
              {tr("Create automation")}
            </Button>
          </>
        }
      />
      <div className="px-8">
        <div className="mb-4 flex flex-wrap items-center gap-3">
          <div className="flex flex-wrap gap-1.5" role="tablist" aria-label={tr("Filter tasks")}>
            {(
              [
                ["all", tr("All")],
                ["enabled", tr("On")],
                ["disabled", tr("Off")],
                ["approval", tr("Needs approval")],
                ["failing", tr("Failing")],
              ] as [Filter, string][]
            ).map(([key, label]) => (
              <button
                key={key}
                role="tab"
                aria-selected={filter === key}
                onClick={() => go({ filter: key })}
                className={clsx(
                  "rounded-full border px-3 py-1 text-[12.5px] font-medium transition-colors",
                  filter === key ? "border-ink bg-ink text-panel" : "border-line bg-panel text-ink-2 hover:border-line-strong hover:text-ink",
                )}
              >
                {label} <span className="num opacity-60">{counts[key]}</span>
              </button>
            ))}
          </div>
          <label className="ml-auto flex items-center gap-2 text-[12.5px] whitespace-nowrap text-ink-2">
            {tr("Sort by")}
            <Select
              className="w-36 !py-1.5"
              value={sort}
              onChange={(e) => {
                setSort(e.target.value as Sort);
                localStorage.setItem("tasks-sort", e.target.value);
              }}
            >
              {SORTS.map(([key, label]) => (
                <option key={key} value={key}>
                  {label}
                </option>
              ))}
            </Select>
          </label>
          <div className="relative w-56">
            <Search className="pointer-events-none absolute top-1/2 start-3 size-4 -translate-y-1/2 text-ink-3" />
            <input className="field-input ps-9" placeholder={tr("Search tasks")} aria-label={tr("Search tasks")} value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        </div>

        {tags.length > 0 && (
          <div className="mb-4 flex flex-wrap items-center gap-1.5" role="group" aria-label={tr("Filter by tag")}>
            <TagIcon className="me-1 size-3.5 text-ink-3" />
            {tags.map((t) => (
              <button
                key={t}
                aria-pressed={tag === t}
                onClick={() => go({ tag: tag === t ? null : t })}
                className={clsx(
                  "rounded border px-2 py-0.5 text-[12.5px] transition-colors",
                  tag === t ? "border-signal bg-signal-soft text-signal-text" : "border-line bg-panel text-ink-2 hover:border-line-strong hover:text-ink",
                )}
              >
                {t}
              </button>
            ))}
          </div>
        )}

        {selected.length > 0 && (
          <div className="sticky top-2 z-20 mb-3 flex flex-wrap items-center gap-2 rounded-[10px] border border-signal bg-panel px-4 py-2 shadow-pop" role="toolbar" aria-label={tr("Change the selected tasks")}>
            <span className="me-2 text-[13px] font-semibold">{tr("{0} selected", selected.length)}</span>
            <Button size="sm" onClick={() => change(selected, tr("Turned on {0} task(s)", selected.length), (t) => api.setTaskEnabled(t.id, true))}>
              {tr("Turn on")}
            </Button>
            <Button size="sm" onClick={() => change(selected, tr("Turned off {0} task(s)", selected.length), (t) => api.setTaskEnabled(t.id, false))}>
              {tr("Turn off")}
            </Button>
            <Button size="sm" onClick={() => setTagging(true)}>
              {tr("Tags")}
            </Button>
            <Button size="sm" onClick={() => exportTasks(selected)}>
              {tr("Export")}
            </Button>
            <Button size="sm" variant="danger" onClick={() => actions.remove.mutate(selected, { onSuccess: () => setPicked(new Set()) })}>
              {tr("Delete")}
            </Button>
            <Button size="sm" variant="ghost" className="ms-auto" onClick={() => setPicked(new Set())}>
              {tr("Clear selection")}
            </Button>
          </div>
        )}

        <Panel>
          {!isLoading && shown.length === 0 ? (
            tasks.length === 0 ? (
              <Empty
                icon={<ListChecks className="size-8" />}
                title={tr("No tasks yet")}
                action={
                  <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
                    {tr("Create automation")}
                  </Button>
                }
              >
                {tr("Create one from scratch, or import tasks exported from another PC.")}
              </Empty>
            ) : (
              <Empty title={tr("No tasks match")}>{tr("Try another filter or search.")}</Empty>
            )
          ) : (
            <table className="w-full table-fixed text-[13px]">
              <colgroup>
                <col className="w-[44px]" />
                <col className="w-[54px]" />
                <col />
                <col className="w-[26%]" />
                <col className="w-[130px]" />
                <col className="w-[120px]" />
                <col className="w-[124px]" />
              </colgroup>
              <thead>
                <tr className="border-b border-line text-start text-[12px] text-ink-2">
                  <th className="py-2.5 ps-5">
                    <input
                      type="checkbox"
                      aria-label={tr("Select all")}
                      className="size-4 align-middle accent-[var(--signal)]"
                      checked={shown.length > 0 && selected.length === shown.length}
                      ref={(el) => {
                        if (el) el.indeterminate = selected.length > 0 && selected.length < shown.length;
                      }}
                      onChange={(e) => pick(shown.map((t) => t.id), e.target.checked)}
                    />
                  </th>
                  <th className="py-2.5 font-medium">
                    <span className="sr-only">{tr("On")}</span>
                  </th>
                  <th className="py-2.5 font-medium">{tr("Task")}</th>
                  <th className="py-2.5 font-medium">{tr("Runs")}</th>
                  <th className="py-2.5 font-medium">{tr("Last run")}</th>
                  <th className="py-2.5 font-medium">{tr("Next run")}</th>
                  <th />
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {shown.map((t) => {
                  const pending = unapproved(t);
                  const TrigIcon = t.triggers[0] ? triggerIcon(t.triggers[0]) : null;
                  return (
                    <tr key={t.id} className={clsx("group hover:bg-sunken/60", !t.enabled && "text-ink-2")}>
                      <td className="py-3 ps-5 align-top">
                        <input type="checkbox" aria-label={tr("Select “{0}”", t.name)} className="mt-0.5 size-4 accent-[var(--signal)]" checked={picked.has(t.id)} onChange={(e) => pick([t.id], e.target.checked)} />
                      </td>
                      <td className="py-3 align-top">
                        <Switch
                          checked={t.enabled}
                          disabled={!!t.loadError && !t.enabled}
                          label={t.enabled ? tr("Turn off “{0}”", t.name) : tr("Turn on “{0}”", t.name)}
                          onChange={(enabled) => actions.setEnabled.mutate({ id: t.id, enabled })}
                        />
                      </td>
                      <td className="py-3 pe-4 align-top">
                        <button className="block max-w-full text-start" onClick={() => navigate(`/tasks/${t.id}/edit`)}>
                          <span className="block truncate text-[14px] font-semibold text-ink">{t.name}</span>
                          {t.description && <span className="block truncate text-[12.5px] text-ink-2">{t.description}</span>}
                        </button>
                        <div className="mt-1.5 flex flex-wrap gap-1.5">
                          {t.loadError ? (
                            <Tag tone="bad" title={tr("Saved in a format this version can't read. It is kept unchanged and won't run.")}>
                              <AlertTriangle className="size-3" />{" "}{tr("Can't be read")}
                            </Tag>
                          ) : (
                            <>
                              {pending && (
                                <Tag tone="signal" title={tr("This task won't run until you review its actions")}>
                                  <ShieldAlert className="size-3" />{" "}{tr("Needs approval")}
                                </Tag>
                              )}
                              <Tag>{tr("{0} step{1}", t.steps.length, t.steps.length === 1 ? "" : "s")}</Tag>
                              {t.tags?.map((x) => (
                                <span key={x} className="rounded border border-line px-1.5 py-px text-[11.5px] text-ink-2">
                                  {x}
                                </span>
                              ))}
                            </>
                          )}
                        </div>
                      </td>
                      <td className="py-3 pe-4 align-top text-ink-2">
                        {t.triggers.length === 0 ? (
                          <span className="text-ink-3">{tr("Only when run manually")}</span>
                        ) : (
                          <span className="flex items-start gap-1.5">
                            {TrigIcon && <TrigIcon className="mt-0.5 size-3.5 shrink-0 text-ink-3" />}
                            <span>
                              {describeTrigger(t.triggers[0])}
                              {t.triggers.length > 1 && <span className="text-ink-3">{" "}{tr("+{0} more", t.triggers.length - 1)}</span>}
                            </span>
                          </span>
                        )}
                      </td>
                      <td className="py-3 pe-4 align-top">
                        {t.lastStatus ? (
                          <div className="flex flex-col items-start gap-1">
                            <StatusPill status={t.lastStatus} />
                            <span className="text-[12px] text-ink-3">{relative(t.lastRunAt)}</span>
                          </div>
                        ) : (
                          <span className="text-ink-3">{tr("Never")}</span>
                        )}
                      </td>
                      <td className="py-3 pe-4 align-top">
                        {t.enabled && t.nextRunAt ? (
                          <div>
                            <div className="num font-medium text-ink">{formatClock(t.nextRunAt)}</div>
                            <div className="text-[12px] text-ink-3">{relative(t.nextRunAt)}</div>
                          </div>
                        ) : (
                          <span className="text-ink-3">{t.enabled ? (t.triggers.some((x) => !TIME_TRIGGERS.includes(x.type)) ? tr("On event") : "—") : tr("Off")}</span>
                        )}
                      </td>
                      <td className="py-3 pe-3 align-top">
                        <div className="flex justify-end gap-0.5">
                          <IconButton label={tr("Run “{0}” now", t.name)} onClick={() => (pending ? setToApprove(t) : actions.runNow.mutate(t))}>
                            <Play className="size-4" />
                          </IconButton>
                          <IconButton label={tr("Edit “{0}”", t.name)} onClick={() => navigate(`/tasks/${t.id}/edit`)}>
                            <Pencil className="size-4" />
                          </IconButton>
                          <Menu
                            items={[
                              pending && { label: tr("Review and approve"), icon: <ShieldCheck />, onSelect: () => setToApprove(t) },
                              { label: tr("Open in workflow builder"), icon: <Workflow />, onSelect: () => navigate(`/workflows/${t.id}`) },
                              { label: tr("Duplicate"), icon: <CopyPlus />, onSelect: () => actions.duplicate.mutate(t) },
                              { label: tr("Export"), icon: <Download />, onSelect: () => exportTasks([t]) },
                              { label: tr("Delete"), icon: <Trash2 />, tone: "danger", onSelect: () => actions.remove.mutate([t]) },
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

      <DeletedTasksDialog open={showDeleted} onClose={() => setShowDeleted(false)} />
      <BulkTags open={tagging} onClose={() => setTagging(false)} selected={selected} all={tags} apply={change} />

      <Modal
        open={!!toApprove}
        onClose={() => setToApprove(null)}
        title={tr("Review and approve")}
        width={640}
        footer={
          <>
            <Button variant="ghost" onClick={() => setToApprove(null)}>
              {tr("Cancel")}
            </Button>
            <Button
              variant="primary"
              icon={<ShieldCheck className="size-4" />}
              loading={actions.approve.isPending}
              onClick={() => toApprove && actions.approve.mutate(toApprove, { onSuccess: () => setToApprove(null) })}
            >
              {tr("Approve these actions")}
            </Button>
          </>
        }
      >
        {toApprove && <ApprovalReview task={toApprove} allTasks={tasks} />}
      </Modal>
    </Page>
  );
}

/** Add a tag to the selected tasks, or take one away. */
function BulkTags({
  open,
  onClose,
  selected,
  all,
  apply,
}: {
  open: boolean;
  onClose: () => void;
  selected: Task[];
  all: string[];
  apply: (list: Task[], done: string, work: (t: Task) => Promise<unknown>) => void;
}) {
  const [name, setName] = useState("");
  const has = (t: Task, tag: string) => !!t.tags?.some((x) => x.toLowerCase() === tag.toLowerCase());
  const set = (tag: string, on: boolean) => {
    const list = selected.filter((t) => has(t, tag) !== on);
    apply(list, on ? tr("Added “{0}” to {1} task(s)", tag, list.length) : tr("Removed “{0}” from {1} task(s)", tag, list.length), (t) => api.setTaskTag(t.id, tag, on));
  };
  return (
    <Modal open={open} onClose={onClose} title={tr("Tags")} width={440} footer={<Button onClick={onClose}>{tr("Done")}</Button>}>
      <form
        className="mb-4 flex items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) set(name.trim(), true);
          setName("");
        }}
      >
        <Field label={tr("New tag")} className="flex-1" htmlFor="bulk-tag">
          <Input id="bulk-tag" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} placeholder={tr("Work")} />
        </Field>
        <Button type="submit" variant="primary" disabled={!name.trim()}>
          {tr("Add")}
        </Button>
      </form>
      <ul className="space-y-1">
        {all.map((tag) => {
          const n = selected.filter((t) => has(t, tag)).length;
          return (
            <li key={tag}>
              <label className="flex cursor-pointer items-center gap-2.5 rounded-md px-2 py-1.5 text-[13px] hover:bg-sunken">
                <input
                  type="checkbox"
                  className="size-4 accent-[var(--signal)]"
                  checked={n > 0 && n === selected.length}
                  ref={(el) => {
                    if (el) el.indeterminate = n > 0 && n < selected.length;
                  }}
                  onChange={(e) => set(tag, e.target.checked)}
                />
                {tag}
              </label>
            </li>
          );
        })}
      </ul>
    </Modal>
  );
}
