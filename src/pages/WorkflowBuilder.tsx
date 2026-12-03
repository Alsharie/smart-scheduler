import clsx from "clsx";
import { Pencil, Play, Plus, Save, ShieldAlert, Workflow } from "lucide-react";
import { useEffect, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { StepEditor } from "../components/ActionEditor";
import { Page, PageHeader } from "../components/PageHeader";
import { StepPipeline } from "../components/StepPipeline";
import { Button, Empty, Panel, Tag } from "../components/ui";
import { actionMeta } from "../lib/catalog";
import { useTask, useTaskActions, useTasks } from "../lib/queries";
import type { Task } from "../lib/types";
import { countSteps, executableSignature, findStep, namesSignature, replaceStep } from "../lib/steps";
import { UnreadableTask, useSaveTask } from "./TaskEditor";

export function WorkflowBuilder() {
  const { id } = useParams();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const { data: tasks = [] } = useTasks();
  const { data: loaded } = useTask(id);
  const { runNow } = useTaskActions();
  const [draft, setDraft] = useState<Task | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const { save, dialog, saving } = useSaveTask((t) => setDraft(structuredClone(t)));

  useEffect(() => {
    if (loaded) {
      setDraft(structuredClone(loaded));
      setSelected(params.get("step"));
    } else if (!id) setDraft(null);
  }, [loaded, id]);

  const dirty = !!draft && !!loaded && (executableSignature(draft.steps) !== executableSignature(loaded.steps) || namesSignature(draft.steps) !== namesSignature(loaded.steps));
  const selectedStep = draft ? findStep(draft.steps, selected) : null;

  const switchTo = (tid: string) => {
    if (dirty && !window.confirm("Discard unsaved changes to this workflow?")) return;
    navigate(`/workflows/${tid}`);
  };

  if (loaded?.loadError) return <UnreadableTask task={loaded} onBack={() => navigate("/workflows")} />;

  return (
    <Page>
      <PageHeader
        title="Workflow builder"
        description="Chain steps into a workflow: they run top to bottom, with optional conditions, delays and error handling."
        actions={
          draft && (
            <>
              <Button icon={<Pencil className="size-4" />} onClick={() => navigate(`/tasks/${draft.id}/edit`)}>
                Triggers and options
              </Button>
              <Button icon={<Play className="size-4" />} disabled={dirty || !draft.approved} onClick={() => runNow.mutate(draft)} title={dirty ? "Save first" : undefined}>
                Run now
              </Button>
              <Button variant="primary" icon={<Save className="size-4" />} disabled={!dirty} loading={saving} onClick={() => save(draft, loaded ?? null)}>
                Save workflow
              </Button>
            </>
          )
        }
      />
      <div className="grid grid-cols-1 items-start gap-6 px-8 lg:grid-cols-[190px_minmax(0,1fr)_minmax(0,380px)]">
        <nav aria-label="Workflows" className="space-y-0.5">
          <div className="mb-2 flex items-center justify-between px-2">
            <span className="text-[12.5px] font-semibold text-ink-2">Workflows</span>
            <Link to="/create" className="text-ink-2 hover:text-ink" title="New workflow" aria-label="New workflow">
              <Plus className="size-4" />
            </Link>
          </div>
          {tasks.map((t) => (
            <button
              key={t.id}
              onClick={() => switchTo(t.id)}
              className={clsx(
                "flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-left text-[13px]",
                t.id === id ? "bg-panel font-semibold text-ink shadow-panel" : "text-ink-2 hover:bg-sunken hover:text-ink",
              )}
            >
              <span className="min-w-0 flex-1 truncate">{t.name}</span>
              <span className="num text-[11.5px] text-ink-3">{countSteps(t.steps)}</span>
            </button>
          ))}
        </nav>

        {!draft ? (
          <Panel className="lg:col-span-2">
            <Empty
              icon={<Workflow className="size-8" />}
              title={tasks.length ? "Choose a workflow" : "No workflows yet"}
              action={
                <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
                  Create automation
                </Button>
              }
            >
              Every task is a workflow. Pick one on the left to arrange its steps, or create a new one.
            </Empty>
          </Panel>
        ) : (
          <>
            <div>
              <div className="mb-4 flex items-center gap-2">
                <h2 className="truncate text-[18px]">{draft.name}</h2>
                {dirty ? <Tag tone="signal">Unsaved changes</Tag> : !draft.approved && (
                  <Tag tone="signal">
                    <ShieldAlert className="size-3" /> Needs approval
                  </Tag>
                )}
              </div>
              <StepPipeline
                steps={draft.steps}
                onChange={(steps) => setDraft({ ...draft, steps })}
                selectedId={selected}
                onSelect={setSelected}
                triggers={draft.triggers}
                tasks={tasks}
              />
            </div>
            <Panel className="sticky top-4 p-5">
              {selectedStep ? (
                <>
                  <h2 className="mb-4 text-[15px]">{actionMeta(selectedStep.action).label}</h2>
                  <StepEditor
                    step={selectedStep}
                    currentTaskId={draft.id}
                    steps={draft.steps}
                    onChange={(ns) => setDraft({ ...draft, steps: replaceStep(draft.steps, ns) })}
                  />
                </>
              ) : (
                <div className="py-8 text-center text-[13px] text-ink-2">
                  <p>Select a step to edit it.</p>
                  <p className="mt-2 text-ink-3">Drag the handle to reorder. Hover between steps to insert one.</p>
                </div>
              )}
            </Panel>
          </>
        )}
      </div>
      {dialog}
    </Page>
  );
}
