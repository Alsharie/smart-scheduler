import clsx from "clsx";
import { Pencil, Play, Plus, Save, ShieldAlert, Workflow } from "lucide-react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { Page, PageHeader } from "../components/PageHeader";
import { TaskSteps } from "../components/TaskSteps";
import { Button, Empty, Panel, Tag } from "../components/ui";
import { useLeaveGuard, useTaskDraft } from "../lib/draft";
import { useTask, useTaskActions, useTasks } from "../lib/queries";
import { countSteps } from "../lib/steps";
import { ChangedElsewhere, UnreadableTask, useSaveTask } from "./TaskEditor";
import { tr } from "../lib/i18n";

export function WorkflowBuilder() {
  const { id } = useParams();
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const { data: tasks = [] } = useTasks();
  const { data: loaded } = useTask(id);
  const { runNow } = useTaskActions();
  const { draft, setDraft, dirty, start, changedElsewhere } = useTaskDraft(loaded);
  const guard = useLeaveGuard(dirty);
  const { save, dialog, saving } = useSaveTask(start);

  if (loaded?.loadError) return <UnreadableTask task={loaded} onBack={() => navigate("/workflows")} />;

  return (
    <Page>
      <PageHeader
        title={tr("Workflow builder")}
        description={tr("Chain steps into a workflow: they run top to bottom, with optional conditions, delays and error handling.")}
        actions={
          draft && (
            <>
              <Button icon={<Pencil className="size-4" />} onClick={() => navigate(`/tasks/${draft.id}/edit`)}>
                {tr("Triggers and options")}
              </Button>
              <Button icon={<Play className="size-4" />} disabled={dirty || !draft.approved} onClick={() => runNow.mutate(draft)} title={dirty ? tr("Save first") : undefined}>
                {tr("Run now")}
              </Button>
              <Button variant="primary" icon={<Save className="size-4" />} disabled={!dirty} loading={saving} onClick={() => save(draft, loaded ?? null)}>
                {tr("Save workflow")}
              </Button>
            </>
          )
        }
      />
      <div className="grid grid-cols-1 items-start gap-6 px-8 lg:grid-cols-[190px_minmax(0,1fr)_minmax(0,380px)]">
        <nav aria-label={tr("Workflows")} className="space-y-0.5">
          <div className="mb-2 flex items-center justify-between px-2">
            <span className="text-[12.5px] font-semibold text-ink-2">{tr("Workflows")}</span>
            <Link to="/create" className="text-ink-2 hover:text-ink" title={tr("New workflow")} aria-label={tr("New workflow")}>
              <Plus className="size-4" />
            </Link>
          </div>
          {tasks.map((t) => (
            <button
              key={t.id}
              onClick={() => navigate(`/workflows/${t.id}`)}
              className={clsx(
                "flex w-full items-center gap-2 rounded-md px-2.5 py-2 text-start text-[13px]",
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
              title={tasks.length ? tr("Choose a workflow") : tr("No workflows yet")}
              action={
                <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
                  {tr("Create automation")}
                </Button>
              }
            >
              {tr("Every task is a workflow. Pick one on the left to arrange its steps, or create a new one.")}
            </Empty>
          </Panel>
        ) : (
          <>
            <TaskSteps
              task={draft}
              onChange={(patch) => setDraft({ ...draft, ...patch })}
              tasks={tasks}
              initialStep={params.get("step")}
              heading={
                <>
                  {changedElsewhere && loaded && <ChangedElsewhere onReload={() => start(loaded)} />}
                  <div className="mb-4 flex items-center gap-2">
                    <h2 className="truncate text-[18px]">{draft.name}</h2>
                    {dirty ? <Tag tone="signal">{tr("Unsaved changes")}</Tag> : !draft.approved && (
                      <Tag tone="signal">
                        <ShieldAlert className="size-3" />{" "}{tr("Needs approval")}
                      </Tag>
                    )}
                  </div>
                </>
              }
            />
          </>
        )}
      </div>
      {dialog}
      {guard.dialog}
    </Page>
  );
}
