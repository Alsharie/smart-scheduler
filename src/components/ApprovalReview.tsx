import clsx from "clsx";
import { ShieldAlert } from "lucide-react";
import { Fragment } from "react";
import { actionMeta, describeAction, describeCheck, type Risk } from "../lib/catalog";
import { allSteps, laneStart, laneSteps, lanesOf } from "../lib/steps";
import type { Step, Task } from "../lib/types";
import { tr } from "../lib/i18n";

const RISK: Record<Risk, { label: string; cls: string }> = {
  safe: { label: tr("Harmless"), cls: "text-ink-3" },
  changes: { label: tr("Changes files, apps or settings"), cls: "text-ink-2" },
  disruptive: { label: tr("Interrupts what you're doing"), cls: "text-signal-text" },
  executes: { label: tr("Runs a program or code"), cls: "text-signal-text" },
  destructive: { label: tr("Deletes data or changes the system"), cls: "text-bad" },
};

/** Exactly what a task will execute, step by step, for the user to approve. */
export function ApprovalReview({ task, allTasks }: { task: Task; allTasks: Task[] }) {
  const destructive = allSteps([...task.steps, ...(task.onFailure ?? [])]).some((s) => s.enabled && actionMeta(s.action).risk === "destructive");
  return (
    <div className="space-y-4">
      <p className="text-[13.5px] text-ink-2">
        <strong className="text-ink">{task.name || tr("This task")}</strong>{" "}{tr("will run these steps automatically, without asking each time. Approval covers exactly what is listed. If the steps change later, the task stops running until you approve again.")}
      </p>
      {destructive && (
        <div className="flex gap-2 rounded-md border border-bad/30 bg-bad-soft px-3 py-2.5 text-[13px] text-bad">
          <ShieldAlert className="mt-0.5 size-4 shrink-0" />
          {tr("This task permanently deletes data or changes system services. Check the paths and names carefully.")}
        </div>
      )}
      <ol className="divide-y divide-line rounded-lg border border-line">
        <ReviewRows steps={task.steps} allTasks={allTasks} prefix="" depth={0} />
        {task.steps.length === 0 && <li className="px-4 py-3 text-[13px] text-ink-2">{tr("No steps.")}</li>}
      </ol>
      {!!task.onFailure?.length && (
        <>
          <h3 className="text-[13.5px]">{tr("If it fails, it also runs")}</h3>
          <ol className="divide-y divide-line rounded-lg border border-line">
            <ReviewRows steps={task.onFailure} allTasks={allTasks} prefix="" depth={0} />
          </ol>
        </>
      )}
    </div>
  );
}

/** One row per step, with the steps inside If / For each blocks indented below. */
function ReviewRows({
  steps,
  allTasks,
  prefix,
  depth,
  lane,
  offset = 0,
}: {
  steps: Step[];
  allTasks: Task[];
  prefix: string;
  depth: number;
  lane?: string;
  offset?: number;
}) {
  return (
    <>
      {lane && (
        <li className="py-1.5 pe-4 text-[11.5px] font-semibold tracking-wide text-ink-3 uppercase" style={{ paddingLeft: 16 + depth * 22 }}>
          {lane}
          {steps.length === 0 && <span className="ms-2 font-normal tracking-normal normal-case">{tr("nothing")}</span>}
        </li>
      )}
      {steps.map((s, i) => {
        const meta = actionMeta(s.action);
        const risk = RISK[meta.risk];
        const number = `${prefix}${offset + i + 1}`;
        return (
          <Fragment key={s.id || number}>
            <li className={clsx("flex gap-3 py-3 pe-4", !s.enabled && "opacity-50")} style={{ paddingLeft: 16 + depth * 22 }}>
              <span className="num w-7 shrink-0 pt-px text-[12.5px] font-semibold text-ink-3">{number}</span>
              <meta.icon className="mt-0.5 size-4 shrink-0 text-ink-2" />
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-baseline justify-between gap-x-3">
                  <span className="text-[13px] font-semibold">{s.name || meta.label}</span>
                  <span className={clsx("text-[12px] font-medium", risk.cls)}>{s.enabled ? risk.label : tr("Disabled — will be skipped")}</span>
                </div>
                <pre className="code mt-1 text-[12px] [overflow-wrap:anywhere] whitespace-pre-wrap text-ink" data-selectable>
                  {describeAction(s.action, allTasks)}
                </pre>
                {s.condition && <p className="mt-1 text-[12px] text-ink-2">{describeCheck(s.condition)}</p>}
              </div>
            </li>
            {lanesOf(s.action).map((l) => (
              <ReviewRows
                key={l.key}
                steps={laneSteps(s.action, l.key)}
                allTasks={allTasks}
                prefix={`${number}.`}
                offset={laneStart(s.action, l.key)}
                depth={depth + 1}
                lane={l.label}
              />
            ))}
          </Fragment>
        );
      })}
    </>
  );
}
