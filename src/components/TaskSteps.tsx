import { LifeBuoy } from "lucide-react";
import { type ReactNode, useState } from "react";
import { actionMeta } from "../lib/catalog";
import { findStep, replaceStep } from "../lib/steps";
import type { Step, Task } from "../lib/types";
import { StepEditor } from "./ActionEditor";
import { RecordButton } from "./RecordButton";
import { StepPipeline } from "./StepPipeline";
import { Button, Panel } from "./ui";
import { tr } from "../lib/i18n";

/** A task's steps, the ones for when it fails, and the editor for the selected one. */
export function TaskSteps({
  task,
  onChange,
  tasks,
  initialStep = null,
  heading,
}: {
  task: Task;
  onChange: (patch: Partial<Task>) => void;
  tasks: Task[];
  initialStep?: string | null;
  heading?: ReactNode;
}) {
  const [selected, setSelected] = useState<string | null>(initialStep);
  const onFailure = task.onFailure ?? [];
  const [showFailure, setShowFailure] = useState(false);
  const main = findStep(task.steps, selected);
  const step = main ?? findStep(onFailure, selected);

  const update = (next: Step) => onChange(main ? { steps: replaceStep(task.steps, next) } : { onFailure: replaceStep(onFailure, next) });

  return (
    <>
      <div className="min-w-0">
        {heading}
        <div className="mb-3 flex justify-end">
          <RecordButton onRecorded={(recorded) => onChange({ steps: [...task.steps, ...recorded] })} />
        </div>
        <StepPipeline steps={task.steps} onChange={(steps) => onChange({ steps })} selectedId={selected} onSelect={setSelected} triggers={task.triggers} tasks={tasks} />

        <section className="mt-8 border-t border-line pt-5" aria-label={tr("If it fails")}>
          <div className="mb-2 flex items-center gap-2.5">
            <LifeBuoy className="size-[18px] text-ink-3" strokeWidth={1.8} />
            <div>
              <h3 className="text-[14px]">{tr("If it fails")}</h3>
              <p className="text-[12.5px] text-ink-2">{tr("Steps to run when this task fails, for example to send you a message.")}</p>
            </div>
          </div>
          {onFailure.length || showFailure ? (
            <>
              <StepPipeline steps={onFailure} onChange={(steps) => onChange({ onFailure: steps })} selectedId={selected} onSelect={setSelected} tasks={tasks} />
              <p className="mt-2 text-[12px] text-ink-3">{tr("Use {{error}} for the reason it failed. They don't run when you stop the task yourself.")}</p>
            </>
          ) : (
            <Button size="sm" onClick={() => setShowFailure(true)}>
              {tr("Add steps for this")}
            </Button>
          )}
        </section>
      </div>
      <Panel className="sticky top-4 p-5">
        {step ? (
          <>
            <h2 className="mb-4 text-[15px]">{actionMeta(step.action).label}</h2>
            <StepEditor key={step.id} step={step} currentTaskId={task.id} steps={main ? task.steps : onFailure} onChange={update} forFailure={!main} />
          </>
        ) : (
          <div className="py-8 text-center text-[13px] text-ink-2">
            <p>{task.steps.length ? tr("Select a step to edit it.") : tr("Add a step to say what this task does.")}</p>
            {task.steps.length > 0 && <p className="mt-2 text-ink-3">{tr("Drag the handle to reorder. Hover between steps to insert one.")}</p>}
          </div>
        )}
      </Panel>
    </>
  );
}
