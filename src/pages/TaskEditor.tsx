import { useQueryClient } from "@tanstack/react-query";
import clsx from "clsx";
import { Check, ChevronLeft, ChevronRight, Save, ShieldCheck, Workflow } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { ApprovalReview } from "../components/ApprovalReview";
import { Page, PageHeader } from "../components/PageHeader";
import { TagsInput } from "../components/Tags";
import { TaskSteps } from "../components/TaskSteps";
import { ScheduleLimits, TriggerList } from "../components/TriggerEditor";
import { Button, Checkbox, Field, Input, Modal, NumberInput, Panel, SettingRow, Switch, TextArea } from "../components/ui";
import { api, errorText } from "../lib/api";
import { blankTask, describeTrigger, stepFor } from "../lib/catalog";
import { useLeaveGuard, useTaskDraft } from "../lib/draft";
import { SYSTEM_OPS } from "../lib/systemActions";
import { keys, useSettings, useTask, useTasks } from "../lib/queries";
import { TEMPLATES } from "../lib/templates";
import { taskSignature } from "../lib/steps";
import type { SystemOpKind, Task } from "../lib/types";

const STAGES = ["Basics", "When", "Steps", "Options", "Review"] as const;
type Stage = (typeof STAGES)[number];

/** Shared save flow: asks for approval when the executable steps changed. */
export function useSaveTask(onSaved: (t: Task) => void) {
  const qc = useQueryClient();
  const [review, setReview] = useState<Task | null>(null);
  const [saving, setSaving] = useState(false);

  const persist = async (task: Task, approve: boolean) => {
    setSaving(true);
    try {
      const saved = await api.saveTask(task, approve);
      qc.invalidateQueries({ queryKey: keys.tasks });
      toast.success(saved.approved ? `Saved “${saved.name}”` : `Saved “${saved.name}”. It won't run until you approve it.`);
      setReview(null);
      onSaved(saved);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setSaving(false);
    }
  };

  const save = async (task: Task, original: Task | null) => {
    const problem = await api.validateTask(task);
    if (problem) {
      toast.error(problem);
      return;
    }
    const unchanged = original?.approved && taskSignature(original) === taskSignature(task);
    const empty = task.steps.length === 0 && !task.onFailure?.length;
    if (unchanged || empty) await persist(task, empty);
    else setReview(task);
  };

  const dialog = (
    <Modal
      open={!!review}
      onClose={() => setReview(null)}
      title="Approve what this task runs"
      width={660}
      footer={
        <>
          <Button variant="ghost" onClick={() => review && persist(review, false)} disabled={saving}>
            Save without approving
          </Button>
          <Button variant="primary" icon={<ShieldCheck className="size-4" />} loading={saving} onClick={() => review && persist(review, true)}>
            Approve and save
          </Button>
        </>
      }
    >
      {review && <ApprovalReview task={review} allTasks={qc.getQueryData<Task[]>(keys.tasks) ?? []} />}
    </Modal>
  );
  return { save, persist, dialog, saving };
}

/** A task this version can't read: explain, and offer no editing (saving would replace its stored steps). */
export function UnreadableTask({ task, onBack }: { task: Task; onBack: () => void }) {
  return (
    <Page>
      <PageHeader title={task.name} description="This task can't be opened" actions={<Button onClick={onBack}>Back</Button>} />
      <Panel className="max-w-[70ch] p-5">
        <p className="text-[14px]">
          It was saved in a format this version of Smart Scheduler can't read, probably by a newer version. It is kept
          exactly as it was and won't run.
        </p>
        <p className="mt-2 text-[13.5px] text-ink-2">
          Update Smart Scheduler to use it again, or delete it from the Tasks page if you no longer need it.
        </p>
        <pre data-selectable className="mt-4 overflow-auto rounded-md border border-line bg-sunken px-3 py-2 font-mono text-[11.5px] text-ink-2">
          {task.loadError}
        </pre>
      </Panel>
    </Page>
  );
}

/** Shown when the task was saved from somewhere else while it's being edited here. */
export function ChangedElsewhere({ onReload }: { onReload: () => void }): ReactNode {
  return (
    <div className="mb-5 flex max-w-[860px] flex-wrap items-center gap-3 rounded-md border border-signal/40 bg-signal-soft px-3.5 py-2.5 text-[13px]">
      <span className="flex-1">This task was changed somewhere else while you were editing. Saving replaces that version with yours.</span>
      <Button size="sm" onClick={onReload}>
        Discard mine and load it
      </Button>
    </div>
  );
}

export function TaskEditor() {
  const { id } = useParams();
  const navigate = useNavigate();
  const editing = !!id;
  const { data: existing, isLoading } = useTask(id);
  const { data: settings } = useSettings();
  const { data: tasks = [] } = useTasks();
  const { draft: task, setDraft: setTask, dirty, start, changedElsewhere } = useTaskDraft(editing ? existing : null);
  const [params] = useSearchParams();
  const [stage, setStage] = useState<Stage>(() => (STAGES.includes(params.get("stage") as Stage) ? (params.get("stage") as Stage) : "Basics"));
  const { save, persist, dialog, saving } = useSaveTask((t) => {
    guard.allow();
    navigate(editing ? "/tasks" : `/tasks?created=${t.id}`);
  });
  // A new automation is unsaved from the moment a starting point is chosen.
  const guard = useLeaveGuard(editing ? dirty : !!task);

  // "Schedule…" from the Action library: start with that action, on the When stage.
  useEffect(() => {
    const kind = params.get("system") as SystemOpKind | null;
    if (editing || task || !kind || !SYSTEM_OPS[kind]) return;
    const base = blankTask();
    start({ ...base, name: SYSTEM_OPS[kind].label, steps: [stepFor({ type: "system", op: SYSTEM_OPS[kind].make() })] });
    setStage("When");
  }, [editing, task, params]);

  const defaults = useMemo(
    () => (settings ? { retryCount: settings.defaultRetryCount, retryDelaySecs: settings.defaultRetryDelaySecs, runMissed: settings.defaultRunMissed } : undefined),
    [settings],
  );

  if (editing && !isLoading && existing === null) {
    return (
      <Page>
        <PageHeader title="Task not found" description="It may have been deleted." actions={<Button onClick={() => navigate("/tasks")}>Back to tasks</Button>} />
      </Page>
    );
  }

  if (editing && existing?.loadError) {
    return <UnreadableTask task={existing} onBack={() => navigate("/tasks")} />;
  }

  // New task: choose a starting point first.
  if (!editing && !task) {
    return (
      <Page>
        <PageHeader title="Create automation" description="Start from a ready-made automation and adjust it, or build your own." />
        <div className="grid grid-cols-1 gap-3 px-8 md:grid-cols-2 xl:grid-cols-3">
          {TEMPLATES.map((t) => (
            <button
              key={t.id}
              onClick={() => {
                const built = t.build();
                start({ ...built, options: t.id === "blank" || !defaults ? { ...built.options, ...defaults } : built.options });
              }}
              className={clsx(
                "flex gap-4 rounded-[10px] border p-5 text-left transition-colors",
                t.id === "blank" ? "border-dashed border-line-strong bg-transparent hover:border-signal" : "border-line bg-panel hover:border-signal",
              )}
            >
              <t.icon className="mt-0.5 size-5 shrink-0 text-signal-text" strokeWidth={1.8} />
              <span>
                <span className="block text-[14.5px] font-semibold">{t.title}</span>
                <span className="mt-1 block text-[13px] text-ink-2">{t.summary}</span>
              </span>
            </button>
          ))}
        </div>
      </Page>
    );
  }

  if (!task) return null;
  const set = (patch: Partial<Task>) => setTask({ ...task, ...patch });
  const stageIndex = STAGES.indexOf(stage);
  const canNext = stage !== "Basics" || task.name.trim().length > 0;

  return (
    <Page>
      <PageHeader
        title={editing ? `Edit “${existing?.name ?? ""}”` : task.name ? `New: ${task.name}` : "New automation"}
        actions={
          <>
            {editing && (
              <Button icon={<Workflow className="size-4" />} onClick={() => navigate(`/workflows/${task.id}`)}>
                Workflow builder
              </Button>
            )}
            <Button variant="ghost" onClick={() => navigate(-1)}>
              Cancel
            </Button>
            {editing && (
              <Button variant="primary" icon={<Save className="size-4" />} loading={saving} onClick={() => save(task, existing ?? null)}>
                Save changes
              </Button>
            )}
          </>
        }
      />

      <div className="px-8">
        {changedElsewhere && existing && <ChangedElsewhere onReload={() => start(existing)} />}
        {/* Stage rail: a real sequence, so it's numbered. */}
        <ol className="mb-6 flex items-center gap-2" aria-label="Steps">
          {STAGES.map((s, i) => {
            const done = i < stageIndex;
            const current = s === stage;
            const reachable = editing || i <= stageIndex || (i === stageIndex + 1 && canNext);
            return (
              <li key={s} className="flex items-center gap-2">
                <button
                  disabled={!reachable}
                  onClick={() => setStage(s)}
                  aria-current={current ? "step" : undefined}
                  className={clsx(
                    "flex items-center gap-2 rounded-full py-1 pr-3 pl-1 text-[13px] font-medium transition-colors disabled:cursor-not-allowed",
                    current ? "bg-ink text-panel" : "text-ink-2 hover:text-ink disabled:hover:text-ink-2",
                  )}
                >
                  <span
                    className={clsx(
                      "num flex size-6 items-center justify-center rounded-full text-[12px] font-semibold",
                      current ? "bg-signal text-signal-ink" : done ? "bg-ok-soft text-ok" : "bg-sunken text-ink-3",
                    )}
                  >
                    {done && !current ? <Check className="size-3.5" /> : i + 1}
                  </span>
                  {s}
                </button>
                {i < STAGES.length - 1 && <span className="h-px w-6 bg-line-strong" />}
              </li>
            );
          })}
        </ol>

        {stage === "Basics" && (
          <Panel className="max-w-[720px] space-y-4 p-6">
            <Field label="Name" htmlFor="task-name">
              <Input id="task-name" autoFocus value={task.name} onChange={(e) => set({ name: e.target.value })} placeholder="e.g. Start my workday" maxLength={200} />
            </Field>
            <Field label="Description" hint="Optional. A note for future you about what this does and why.">
              <TextArea rows={3} value={task.description} onChange={(e) => set({ description: e.target.value })} />
            </Field>
            <Field label="Tags" hint="Optional. Group tasks, for example by work and home.">
              <TagsInput value={task.tags ?? []} onChange={(tags) => set({ tags })} suggestions={tasks.flatMap((t) => t.tags ?? [])} />
            </Field>
            <div className="flex items-center gap-3 pt-1">
              <Switch checked={task.enabled} onChange={(enabled) => set({ enabled })} label="Task is on" />
              <span className="text-[13.5px]">{task.enabled ? "On: runs on its triggers once saved and approved" : "Off: saved, but never runs on its own"}</span>
            </div>
          </Panel>
        )}

        {stage === "When" && (
          <div className="max-w-[860px] space-y-6">
            <TriggerList triggers={task.triggers} options={task.options} onChange={(triggers) => set({ triggers })} />
            <ScheduleLimits options={task.options} onChange={(options) => set({ options })} />
          </div>
        )}

        {stage === "Steps" && (
          <div className="grid grid-cols-1 items-start gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
            <TaskSteps task={task} onChange={set} tasks={tasks} />
          </div>
        )}

        {stage === "Options" && (
          <Panel className="max-w-[720px] divide-y divide-line px-6 py-1">
            <SettingRow title="Retry a failing step" description="Try a failed step again before giving up.">
              <div className="flex items-center gap-2">
                <NumberInput className="w-24" min={0} max={10} suffix="×" aria-label="How often to retry" value={task.options.retryCount} onChange={(retryCount) => set({ options: { ...task.options, retryCount } })} />
                <span className="text-[13px] text-ink-2">every</span>
                <NumberInput className="w-28" min={1} suffix="sec" aria-label="Seconds between retries" value={task.options.retryDelaySecs} onChange={(retryDelaySecs) => set({ options: { ...task.options, retryDelaySecs } })} />
              </div>
            </SettingRow>
            <SettingRow title="Run missed schedules" description="If the computer was off or asleep at a scheduled time, run once as soon as it's back.">
              <Switch checked={task.options.runMissed} label="Run missed schedules" onChange={(runMissed) => set({ options: { ...task.options, runMissed } })} />
            </SettingRow>
            <SettingRow title="Allow overlapping runs" description="Off: if the previous run is still going, the new one is skipped.">
              <Switch checked={task.options.allowOverlap} label="Allow overlapping runs" onChange={(allowOverlap) => set({ options: { ...task.options, allowOverlap } })} />
            </SettingRow>
            <SettingRow title="Time limit for a whole run" description="Stop the run, and anything it started, after this long. 0 = no limit.">
              <NumberInput className="w-32" suffix="sec" aria-label="Time limit in seconds" value={task.options.timeoutSecs} onChange={(timeoutSecs) => set({ options: { ...task.options, timeoutSecs } })} />
            </SettingRow>
          </Panel>
        )}

        {stage === "Review" && (
          <div className="grid max-w-[1000px] grid-cols-1 gap-6 lg:grid-cols-[300px_minmax(0,1fr)]">
            <Panel className="space-y-4 p-5 text-[13px]">
              <div>
                <div className="text-[12px] text-ink-2">Name</div>
                <div className="font-semibold">{task.name}</div>
              </div>
              <div>
                <div className="text-[12px] text-ink-2">Runs</div>
                {task.triggers.length ? task.triggers.map((t, i) => <div key={i}>{describeTrigger(t)}</div>) : <div>Only when run manually</div>}
              </div>
              <div>
                <div className="text-[12px] text-ink-2">If a step fails</div>
                <div>{task.options.retryCount ? `Retry ${task.options.retryCount}× every ${task.options.retryDelaySecs} s` : "Stop the run"}</div>
                {!!task.onFailure?.length && <div>Then run {task.onFailure.length} step(s)</div>}
              </div>
              <Checkbox checked={task.enabled} onChange={(enabled) => set({ enabled })}>
                Turn the task on
              </Checkbox>
            </Panel>
            <Panel className="p-5">
              <ApprovalReview task={task} allTasks={tasks} />
            </Panel>
          </div>
        )}

        {!editing && (
          <div className="mt-8 flex max-w-[1000px] items-center justify-between border-t border-line pt-5">
            <Button variant="ghost" icon={<ChevronLeft className="size-4" />} disabled={stageIndex === 0} onClick={() => setStage(STAGES[stageIndex - 1])}>
              Back
            </Button>
            {stage !== "Review" ? (
              <Button variant="primary" disabled={!canNext} onClick={() => setStage(STAGES[stageIndex + 1])}>
                Continue <ChevronRight className="size-4" />
              </Button>
            ) : (
              <div className="flex gap-2">
                <Button variant="ghost" disabled={saving} onClick={() => persist(task, false)}>
                  Save without approving
                </Button>
                <Button variant="primary" icon={<ShieldCheck className="size-4" />} loading={saving} onClick={() => persist(task, true)}>
                  Approve and save
                </Button>
              </div>
            )}
          </div>
        )}
      </div>
      {dialog}
      {guard.dialog}
    </Page>
  );
}

