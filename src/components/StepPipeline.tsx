import { DndContext, type DragEndEvent, KeyboardSensor, PointerSensor, closestCenter, useSensor, useSensors } from "@dnd-kit/core";
import { SortableContext, arrayMove, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import clsx from "clsx";
import { CopyPlus, Flag, GitBranch, GripVertical, type LucideIcon, Plus, Search, ShieldAlert, Trash2, Zap } from "lucide-react";
import { useState } from "react";
import { ACTIONS, ACTION_GROUPS, BLOCK_TYPES, actionMeta, describeAction, describeCheck, describeTrigger, stepFor } from "../lib/catalog";
import { cloneStep, findStep, laneStart, laneSteps, lanesOf, withLane } from "../lib/steps";
import { SYSTEM_GROUPS, SYSTEM_OPS } from "../lib/systemActions";
import type { Action, ActionType, Step, SystemOpKind, Task, Trigger } from "../lib/types";
import { IconButton, Modal, Switch, Tag } from "./ui";
import { groupLabel, tr } from "../lib/i18n";

interface PickItem {
  key: string;
  label: string;
  hint: string;
  icon: LucideIcon;
  make: () => Action;
}

const BASIC_ITEMS: Record<string, PickItem[]> = Object.fromEntries(
  ACTION_GROUPS.map((g) => [
    g,
    (Object.keys(ACTIONS) as ActionType[])
      .filter((k) => ACTIONS[k].group === g && k !== "system")
      .map((k) => ({ key: k, label: ACTIONS[k].label, hint: ACTIONS[k].hint, icon: ACTIONS[k].icon, make: ACTIONS[k].make })),
  ]),
);

const SYSTEM_ITEMS: Record<string, PickItem[]> = Object.fromEntries(
  SYSTEM_GROUPS.map((g) => [
    g,
    (Object.keys(SYSTEM_OPS) as SystemOpKind[])
      .filter((k) => SYSTEM_OPS[k].group === g)
      .map((k) => ({
        key: `system:${k}`,
        label: SYSTEM_OPS[k].label,
        hint: SYSTEM_OPS[k].hint,
        icon: SYSTEM_OPS[k].icon,
        make: (): Action => ({ type: "system", op: SYSTEM_OPS[k].make() }),
      })),
  ]),
);

export function ActionPicker({
  open,
  onClose,
  onPick,
  allowBlocks = true,
}: {
  open: boolean;
  onClose: () => void;
  onPick: (a: Action) => void;
  allowBlocks?: boolean;
}) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const sections: [string, string, PickItem[]][] = [
    ...Object.entries(SYSTEM_ITEMS).map(([g, items]) => ["Prebuilt", g, items] as [string, string, PickItem[]]),
    ...Object.entries(BASIC_ITEMS).map(([g, items]) => ["Custom", g, items] as [string, string, PickItem[]]),
  ]
    .map(
      ([kind, g, items]) =>
        [
          kind,
          g,
          items.filter(
            (i) => (allowBlocks || !BLOCK_TYPES.includes(i.key as ActionType)) && (!q || i.label.toLowerCase().includes(q) || i.hint.toLowerCase().includes(q)),
          ),
        ] as [string, string, PickItem[]],
    )
    .filter(([, , items]) => items.length > 0);

  return (
    <Modal open={open} onClose={onClose} title={tr("Add a step")} width={760}>
      <div className="sticky top-0 z-10 -mx-6 mb-4 bg-panel px-6 pb-3">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 start-3 size-4 -translate-y-1/2 text-ink-3" />
          <input autoFocus className="field-input ps-9" placeholder={tr("Search actions: volume, shut down, copy files…")} value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
      </div>
      <div className="space-y-5">
        {sections.map(([kind, g, items], i) => (
          <section key={g}>
            {(i === 0 || sections[i - 1][0] !== kind) && (
              <h3 className="mb-3 text-[14px] text-ink">{kind === "Prebuilt" ? tr("Prebuilt actions") : tr("Build your own")}</h3>
            )}
            <h4 className="mb-2 text-[12.5px] font-semibold text-ink-2">{groupLabel(g)}</h4>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {items.map((m) => (
                <button
                  key={m.key}
                  onClick={() => {
                    onPick(m.make());
                    setQuery("");
                    onClose();
                  }}
                  className="flex items-start gap-3 rounded-lg border border-line bg-panel p-3 text-start transition-colors hover:border-signal hover:bg-signal-soft/40"
                >
                  <m.icon className="mt-0.5 size-[18px] shrink-0 text-ink-2" strokeWidth={1.8} />
                  <span>
                    <span className="block text-[13px] font-semibold">{m.label}</span>
                    <span className="block text-[12px] text-ink-2">{m.hint}</span>
                  </span>
                </button>
              ))}
            </div>
          </section>
        ))}
        {sections.length === 0 && <p className="py-6 text-center text-[13px] text-ink-2">{tr("No action matches “{0}”.", query)}</p>}
      </div>
    </Modal>
  );
}

function Insert({ onClick, label }: { onClick: () => void; label: string }) {
  return (
    <div className="relative flex h-7 items-center justify-center">
      <button
        onClick={onClick}
        aria-label={label}
        title={label}
        className="z-10 inline-flex size-6 items-center justify-center rounded-full border border-line bg-panel text-ink-3 opacity-0 transition-opacity group-hover/pipe:opacity-100 hover:border-signal hover:text-ink focus:opacity-100"
      >
        <Plus className="size-3.5" />
      </button>
    </div>
  );
}

interface ListProps {
  steps: Step[];
  onChange: (s: Step[]) => void;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  tasks: Task[];
  /** "" at the top level, "2." inside step 2, … */
  numberPrefix: string;
  /** First number in this list minus one (see laneStart). */
  numberOffset?: number;
  depth: number;
}

function StepNode({
  step,
  number,
  selected,
  onChange,
  onRemove,
  onDuplicate,
  list,
}: {
  step: Step;
  number: string;
  selected: boolean;
  onChange: (s: Step) => void;
  onRemove: () => void;
  onDuplicate: () => void;
  list: Omit<ListProps, "steps" | "onChange" | "numberPrefix">;
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: step.id });
  const meta = actionMeta(step.action);
  const code = step.action.type === "runCommand" || step.action.type === "runScript";
  const lanes = lanesOf(step.action);
  return (
    <div ref={setNodeRef} style={{ transform: CSS.Transform.toString(transform), transition }} className={clsx("relative", isDragging && "z-20")}>
      <div
        role="button"
        tabIndex={0}
        onClick={(e) => {
          e.stopPropagation();
          list.onSelect(step.id);
        }}
        onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && e.target === e.currentTarget && (e.preventDefault(), list.onSelect(step.id))}
        className={clsx(
          "group relative flex items-start gap-3 rounded-[10px] border bg-panel py-3 pe-3 ps-2 transition-[border-color,box-shadow]",
          selected ? "border-signal shadow-[0_0_0_3px_var(--signal-soft)]" : "border-line hover:border-line-strong",
          isDragging && "shadow-pop",
          !step.enabled && "opacity-55",
        )}
      >
        <button
          {...attributes}
          {...listeners}
          aria-label={tr("Reorder step {0}", number)}
          className="mt-1 cursor-grab touch-none rounded p-0.5 text-ink-3 hover:text-ink active:cursor-grabbing"
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical className="size-4" />
        </button>
        <div className={clsx("flex size-8 shrink-0 items-center justify-center rounded-lg", lanes.length ? "bg-signal-soft text-signal-text" : "bg-sunken text-ink-2")}>
          <meta.icon className="size-[17px]" strokeWidth={1.8} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-2">
            <span className="num text-[12px] font-semibold text-ink-3">{number}</span>
            <span className="truncate text-[13.5px] font-semibold">{step.name || meta.label}</span>
          </div>
          <p className={clsx("mt-0.5 line-clamp-2 text-[12.5px] [overflow-wrap:anywhere] text-ink-2", code && "code")}>{describeAction(step.action, list.tasks)}</p>
          {(step.condition || step.continueOnError || meta.risk === "destructive" || meta.risk === "disruptive") && (
            <div className="mt-1.5 flex flex-wrap gap-1.5">
              {step.condition && (
                <Tag>
                  <GitBranch className="size-3" />
                  {describeCheck(step.condition)}
                </Tag>
              )}
              {step.continueOnError && <Tag>{tr("Continues on error")}</Tag>}
              {meta.risk === "destructive" && (
                <Tag tone="bad">
                  <ShieldAlert className="size-3" />
                  {step.action.type === "service" ? tr("System change") : tr("Deletes data")}
                </Tag>
              )}
              {meta.risk === "disruptive" && <Tag tone="signal">{tr("Interrupts work")}</Tag>}
            </div>
          )}
        </div>
        <div className="flex items-center gap-0.5" onClick={(e) => e.stopPropagation()}>
          <Switch size="sm" checked={step.enabled} label={step.enabled ? tr("Disable step") : tr("Enable step")} onChange={(enabled) => onChange({ ...step, enabled })} />
          <IconButton label={tr("Duplicate step")} onClick={onDuplicate} className="hidden group-focus-within:inline-flex group-hover:inline-flex">
            <CopyPlus className="size-4" />
          </IconButton>
          <IconButton label={tr("Delete step")} tone="danger" onClick={onRemove} className="hidden group-focus-within:inline-flex group-hover:inline-flex">
            <Trash2 className="size-4" />
          </IconButton>
        </div>
      </div>

      {lanes.length > 0 && (
        <div className={clsx("mt-1 ms-5 space-y-1 border-s-2 ps-4", selected ? "border-signal/60" : "border-line-strong", !step.enabled && "opacity-55")}>
          {lanes.map((lane) => (
            <section key={lane.key} aria-label={tr("{0} steps of step {1}", lane.label, number)} className="pt-2">
              <div className="mb-0.5 flex items-center gap-2">
                <span className="rounded bg-sunken px-1.5 py-0.5 text-[11.5px] font-semibold tracking-wide text-ink-2 uppercase">{lane.label}</span>
                {lane.key === "steps" && <span className="text-[11.5px] text-ink-3">{tr("Use {{item}} for the current file or line")}</span>}
              </div>
              <StepList
                {...list}
                steps={laneSteps(step.action, lane.key)}
                onChange={(children) => onChange({ ...step, action: withLane(step.action, lane.key, children) })}
                numberPrefix={`${number}.`}
                numberOffset={laneStart(step.action, lane.key)}
                depth={list.depth + 1}
                emptyLabel={lane.key === "elseSteps" ? tr("Add a step (optional)") : tr("Add a step")}
              />
            </section>
          ))}
        </div>
      )}
    </div>
  );
}

/** One sortable list of steps; blocks render their own nested lists. */
function StepList({ steps, onChange, selectedId, onSelect, tasks, numberPrefix, numberOffset = 0, depth, emptyLabel }: ListProps & { emptyLabel?: string }) {
  const [pickerAt, setPickerAt] = useState<number | null>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const from = steps.findIndex((s) => s.id === e.active.id);
    const to = steps.findIndex((s) => s.id === e.over!.id);
    if (from < 0 || to < 0) return;
    onChange(arrayMove(steps, from, to));
  };
  const insert = (at: number, action: Action) => {
    const s = stepFor(action);
    const next = [...steps];
    next.splice(at, 0, s);
    onChange(next);
    onSelect(s.id);
  };
  const nested = depth > 0;
  const where = nested ? "here" : "";

  return (
    <div className="group/pipe">
      {(!nested || steps.length > 0) && <Insert label={tr("Add a step at the start{0}", where ? " " + where : "")} onClick={() => setPickerAt(0)} />}
      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
        <SortableContext items={steps.map((s) => s.id)} strategy={verticalListSortingStrategy}>
          {steps.map((s, i) => (
            <div key={s.id}>
              <StepNode
                step={s}
                number={`${numberPrefix}${numberOffset + i + 1}`}
                selected={s.id === selectedId}
                list={{ selectedId, onSelect, tasks, depth }}
                onChange={(ns) => onChange(steps.map((x) => (x.id === s.id ? ns : x)))}
                onRemove={() => {
                  onChange(steps.filter((x) => x.id !== s.id));
                  if (selectedId && findStep([s], selectedId)) onSelect(null);
                }}
                onDuplicate={() => {
                  const copy = cloneStep(s);
                  const next = [...steps];
                  next.splice(i + 1, 0, copy);
                  onChange(next);
                  onSelect(copy.id);
                }}
              />
              <Insert label={tr("Add a step after step {0}{1}", numberPrefix, numberOffset + i + 1)} onClick={() => setPickerAt(i + 1)} />
            </div>
          ))}
        </SortableContext>
      </DndContext>

      <button
        onClick={() => setPickerAt(steps.length)}
        className={clsx(
          "relative flex w-full items-center gap-3 rounded-[10px] border border-dashed border-line-strong bg-panel text-start font-medium text-ink-2 transition-colors hover:border-signal hover:text-ink",
          nested ? "px-2.5 py-2 text-[12.5px]" : "px-3 py-3 text-[13.5px]",
        )}
      >
        <span className={clsx("flex items-center justify-center rounded-lg bg-sunken", nested ? "size-6" : "ms-6 size-8")}>
          <Plus className={nested ? "size-3.5" : "size-4"} />
        </span>
        {steps.length ? tr("Add a step") : (emptyLabel ?? tr("Add the first step"))}
      </button>

      <ActionPicker
        open={pickerAt !== null}
        onClose={() => setPickerAt(null)}
        onPick={(a) => pickerAt !== null && insert(pickerAt, a)}
        allowBlocks={depth < MAX_BLOCK_DEPTH}
      />
    </div>
  );
}

/** Mirrors MAX_BLOCK_DEPTH in crates/scheduler-core/src/safety.rs. */
const MAX_BLOCK_DEPTH = 4;

/**
 * The workflow as a vertical pipeline: trigger → steps in order → done.
 * Steps can be reordered by drag (or keyboard), inserted between, toggled and
 * selected for editing. If / For each blocks show their nested steps inline.
 */
export function StepPipeline({
  steps,
  onChange,
  selectedId,
  onSelect,
  triggers,
  tasks,
}: {
  steps: Step[];
  onChange: (s: Step[]) => void;
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  triggers?: Trigger[];
  tasks: Task[];
}) {
  return (
    <div className="relative">
      {/* Spine */}
      <div className="absolute top-5 bottom-5 start-[27px] w-0.5 bg-line" aria-hidden />

      {triggers && (
        <div className="relative flex items-start gap-3 rounded-[10px] border border-dashed border-line-strong bg-sunken px-3 py-3">
          <div className="ms-6 flex size-8 shrink-0 items-center justify-center rounded-lg bg-signal text-signal-ink">
            <Zap className="size-[17px]" />
          </div>
          <div className="min-w-0">
            <div className="text-[13.5px] font-semibold">{tr("Starts")}</div>
            <p className="text-[12.5px] text-ink-2">
              {triggers.length === 0 ? tr("Only when run manually or by another workflow") : triggers.map(describeTrigger).join(" · or ")}
            </p>
          </div>
        </div>
      )}

      <StepList steps={steps} onChange={onChange} selectedId={selectedId} onSelect={onSelect} tasks={tasks} numberPrefix="" depth={0} />

      {steps.length > 0 && (
        <div className="relative mt-7 flex items-center gap-3 px-3 text-[12.5px] text-ink-3">
          <span className="ms-6 flex size-8 items-center justify-center rounded-full border border-line bg-panel">
            <Flag className="size-3.5" />
          </span>
          {tr("Done. The run is logged in Execution history.")}
        </div>
      )}
    </div>
  );
}
