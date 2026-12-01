import clsx from "clsx";
import { ShieldAlert } from "lucide-react";
import { actionMeta, describeAction, describeCheck, type Risk } from "../lib/catalog";
import type { Task } from "../lib/types";

const RISK: Record<Risk, { label: string; cls: string }> = {
  safe: { label: "Harmless", cls: "text-ink-3" },
  changes: { label: "Changes files, apps or settings", cls: "text-ink-2" },
  disruptive: { label: "Interrupts what you're doing", cls: "text-signal-text" },
  executes: { label: "Runs a program or code", cls: "text-signal-text" },
  destructive: { label: "Deletes data or changes the system", cls: "text-bad" },
};

/** Exactly what a task will execute, step by step, for the user to approve. */
export function ApprovalReview({ task, allTasks }: { task: Task; allTasks: Task[] }) {
  const destructive = task.steps.some((s) => s.enabled && actionMeta(s.action).risk === "destructive");
  return (
    <div className="space-y-4">
      <p className="text-[13.5px] text-ink-2">
        <strong className="text-ink">{task.name || "This task"}</strong> will run these steps automatically, without asking each time. Approval
        covers exactly what is listed. If the steps change later, the task stops running until you approve again.
      </p>
      {destructive && (
        <div className="flex gap-2 rounded-md border border-bad/30 bg-bad-soft px-3 py-2.5 text-[13px] text-bad">
          <ShieldAlert className="mt-0.5 size-4 shrink-0" />
          This task permanently deletes data or changes system services. Check the paths and names carefully.
        </div>
      )}
      <ol className="divide-y divide-line rounded-lg border border-line">
        {task.steps.map((s, i) => {
          const meta = actionMeta(s.action);
          const risk = RISK[meta.risk];
          return (
            <li key={s.id || i} className={clsx("flex gap-3 px-4 py-3", !s.enabled && "opacity-50")}>
              <span className="num w-5 shrink-0 pt-px text-[12.5px] font-semibold text-ink-3">{i + 1}</span>
              <meta.icon className="mt-0.5 size-4 shrink-0 text-ink-2" />
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-baseline justify-between gap-x-3">
                  <span className="text-[13px] font-semibold">{s.name || meta.label}</span>
                  <span className={clsx("text-[12px] font-medium", risk.cls)}>{s.enabled ? risk.label : "Disabled — will be skipped"}</span>
                </div>
                <pre className="code mt-1 text-[12px] [overflow-wrap:anywhere] whitespace-pre-wrap text-ink" data-selectable>
                  {describeAction(s.action, allTasks)}
                </pre>
                {s.condition && <p className="mt-1 text-[12px] text-ink-2">{describeCheck(s.condition)}</p>}
              </div>
            </li>
          );
        })}
        {task.steps.length === 0 && <li className="px-4 py-3 text-[13px] text-ink-2">No steps.</li>}
      </ol>
    </div>
  );
}
