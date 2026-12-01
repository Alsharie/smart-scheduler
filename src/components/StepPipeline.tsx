import { DndContext, type DragEndEvent, KeyboardSensor, PointerSensor, closestCenter, useSensor, useSensors } from "@dnd-kit/core";
import { SortableContext, arrayMove, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import clsx from "clsx";
import { CopyPlus, Flag, GitBranch, GripVertical, type LucideIcon, Plus, Search, ShieldAlert, Trash2, Zap } from "lucide-react";
import { useState } from "react";
import { ACTIONS, ACTION_GROUPS, actionMeta, describeAction, describeCheck, describeTrigger, stepFor } from "../lib/catalog";
import { SYSTEM_GROUPS, SYSTEM_OPS } from "../lib/systemActions";
import type { Action, ActionType, Step, SystemOpKind, Task, Trigger } from "../lib/types";
import { IconButton, Modal, Switch, Tag } from "./ui";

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

export function ActionPicker({ open, onClose, onPick }: { open: boolean; onClose: () => void; onPick: (a: Action) => void }) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const sections: [string, string, PickItem[]][] = [
    ...Object.entries(SYSTEM_ITEMS).map(([g, items]) => ["Prebuilt", g, items] as [string, string, PickItem[]]),
    ...Object.entries(BASIC_ITEMS).map(([g, items]) => ["Custom", g, items] as [string, string, PickItem[]]),
  ]
    .map(([kind, g, items]) => [kind, g, items.filter((i) => !q || i.label.toLowerCase().includes(q) || i.hint.toLowerCase().includes(q))] as [string, string, PickItem[]])
    .filter(([, , items]) => items.length > 0);

  return (
    <Modal open={open} onClose={onClose} title="Add a step" width={760}>
      <div className="sticky top-0 z-10 -mx-6 mb-4 bg-panel px-6 pb-3">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-ink-3" />
          <input autoFocus className="field-input pl-9" placeholder="Search actions: volume, shut down, copy files…" value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
      </div>
      <div className="space-y-5">
        {sections.map(([kind, g, items], i) => (
          <section key={g}>
            {(i === 0 || sections[i - 1][0] !== kind) && (
              <h3 className="mb-3 text-[14px] text-ink">{kind === "Prebuilt" ? "Prebuilt actions" : "Build your own"}</h3>
            )}
            <h4 className="mb-2 text-[12.5px] font-semibold text-ink-2">{g}</h4>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
              {items.map((m) => (
                <button
                  key={m.key}
                  onClick={() => {
                    onPick(m.make());
                    setQuery("");
                    onClose();
                  }}
                  className="flex items-start gap-3 rounded-lg border border-line bg-panel p-3 text-left transition-colors hover:border-signal hover:bg-signal-soft/40"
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
        {sections.length === 0 && <p className="py-6 text-center text-[13px] text-ink-2">No action matches “{query}”.</p>}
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

function StepNode({
  step,
  index,
  selected,
  onSelect,
  onChange,
  onRemove,
  onDuplicate,
  tasks,
}: {
  step: Step;
  index: number;
  selected: boolean;
  onSelect: () => void;
  onChange: (s: Step) => void;
  onRemove: () => void;
  onDuplicate: () => void;
  tasks: Task[];
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: step.id });
  const meta = actionMeta(step.action);
  const code = step.action.type === "runCommand" || step.action.type === "runScript";
  return (
    <div
      ref={setNodeRef}
      style={{ transform: CSS.Transform.toString(transform), transition }}
      className={clsx("relative", isDragging && "z-20")}
    >
      <div
        role="button"
        tabIndex={0}
        onClick={onSelect}
        onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), onSelect())}
        className={clsx(
          "group relative flex items-start gap-3 rounded-[10px] border bg-panel py-3 pr-3 pl-2 transition-[border-color,box-shadow]",
          selected ? "border-signal shadow-[0_0_0_3px_var(--signal-soft)]" : "border-line hover:border-line-strong",
          isDragging && "shadow-pop",
          !step.enabled && "opacity-55",
        )}
      >
        <button
          {...attributes}
          {...listeners}
          aria-label={`Reorder step ${index + 1}`}
          className="mt-1 cursor-grab touch-none rounded p-0.5 text-ink-3 hover:text-ink active:cursor-grabbing"
          onClick={(e) => e.stopPropagation()}
        >
          <GripVertical className="size-4" />
        </button>
        <div className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
          <meta.icon className="size-[17px]" strokeWidth={1.8} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-2">
            <span className="num text-[12px] font-semibold text-ink-3">{index + 1}</span>
            <span className="truncate text-[13.5px] font-semibold">{step.name || meta.label}</span>
          </div>
          <p className={clsx("mt-0.5 line-clamp-2 text-[12.5px] [overflow-wrap:anywhere] text-ink-2", code && "code")}>{describeAction(step.action, tasks)}</p>
          {(step.condition || step.continueOnError || meta.risk === "destructive" || meta.risk === "disruptive") && (
            <div className="mt-1.5 flex flex-wrap gap-1.5">
              {step.condition && (
                <Tag>
                  <GitBranch className="size-3" />
                  {describeCheck(step.condition)}
                </Tag>
              )}
              {step.continueOnError && <Tag>Continues on error</Tag>}
              {meta.risk === "destructive" && (
                <Tag tone="bad">
                  <ShieldAlert className="size-3" />
                  {step.action.type === "service" ? "System change" : "Deletes data"}
                </Tag>
              )}
              {meta.risk === "disruptive" && <Tag tone="signal">Interrupts work</Tag>}
            </div>
          )}
        </div>
        <div className="flex items-center gap-0.5" onClick={(e) => e.stopPropagation()}>
          <Switch size="sm" checked={step.enabled} label={step.enabled ? "Disable step" : "Enable step"} onChange={(enabled) => onChange({ ...step, enabled })} />
          <IconButton label="Duplicate step" onClick={onDuplicate} className="hidden group-focus-within:inline-flex group-hover:inline-flex">
            <CopyPlus className="size-4" />
          </IconButton>
          <IconButton label="Delete step" tone="danger" onClick={onRemove} className="hidden group-focus-within:inline-flex group-hover:inline-flex">
            <Trash2 className="size-4" />
          </IconButton>
        </div>
      </div>
    </div>
  );
}

/**
 * The workflow as a vertical pipeline: trigger → steps in order → done.
 * Steps can be reordered by drag (or keyboard), inserted between, toggled and selected for editing.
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
  const [pickerAt, setPickerAt] = useState<number | null>(null);
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );
  const onDragEnd = (e: DragEndEvent) => {
    if (!e.over || e.active.id === e.over.id) return;
    const from = steps.findIndex((s) => s.id === e.active.id);
    const to = steps.findIndex((s) => s.id === e.over!.id);
    onChange(arrayMove(steps, from, to));
  };
  const insert = (at: number, action: Action) => {
    const s = stepFor(action);
    const next = [...steps];
    next.splice(at, 0, s);
    onChange(next);
    onSelect(s.id);
  };

  return (
    <div className="group/pipe relative">
      {/* Spine */}
      <div className="absolute top-5 bottom-5 left-[27px] w-0.5 bg-line" aria-hidden />

      {triggers && (
        <div className="relative flex items-start gap-3 rounded-[10px] border border-dashed border-line-strong bg-sunken px-3 py-3">
          <div className="ml-6 flex size-8 shrink-0 items-center justify-center rounded-lg bg-signal text-signal-ink">
            <Zap className="size-[17px]" />
          </div>
          <div className="min-w-0">
            <div className="text-[13.5px] font-semibold">Starts</div>
            <p className="text-[12.5px] text-ink-2">
              {triggers.length === 0 ? "Only when run manually or by another workflow" : triggers.map(describeTrigger).join(" · or ")}
            </p>
          </div>
        </div>
      )}

      <Insert label="Add a step at the start" onClick={() => setPickerAt(0)} />
      <DndContext sensors={sensors} collisionDetection={closestCenter} onDragEnd={onDragEnd}>
        <SortableContext items={steps.map((s) => s.id)} strategy={verticalListSortingStrategy}>
          {steps.map((s, i) => (
            <div key={s.id}>
              <StepNode
                step={s}
                index={i}
                tasks={tasks}
                selected={s.id === selectedId}
                onSelect={() => onSelect(s.id)}
                onChange={(ns) => onChange(steps.map((x) => (x.id === s.id ? ns : x)))}
                onRemove={() => {
                  onChange(steps.filter((x) => x.id !== s.id));
                  if (selectedId === s.id) onSelect(null);
                }}
                onDuplicate={() => {
                  const copy = { ...structuredClone(s), id: crypto.randomUUID() };
                  const next = [...steps];
                  next.splice(i + 1, 0, copy);
                  onChange(next);
                  onSelect(copy.id);
                }}
              />
              <Insert label={`Add a step after step ${i + 1}`} onClick={() => setPickerAt(i + 1)} />
            </div>
          ))}
        </SortableContext>
      </DndContext>

      <button
        onClick={() => setPickerAt(steps.length)}
        className="relative flex w-full items-center gap-3 rounded-[10px] border border-dashed border-line-strong bg-panel px-3 py-3 text-left text-[13.5px] font-medium text-ink-2 transition-colors hover:border-signal hover:text-ink"
      >
        <span className="ml-6 flex size-8 items-center justify-center rounded-lg bg-sunken">
          <Plus className="size-4" />
        </span>
        {steps.length ? "Add a step" : "Add the first step"}
      </button>

      {steps.length > 0 && (
        <div className="relative mt-7 flex items-center gap-3 px-3 text-[12.5px] text-ink-3">
          <span className="ml-6 flex size-8 items-center justify-center rounded-full border border-line bg-panel">
            <Flag className="size-3.5" />
          </span>
          Done. The run is logged in Execution history.
        </div>
      )}

      <ActionPicker open={pickerAt !== null} onClose={() => setPickerAt(null)} onPick={(a) => pickerAt !== null && insert(pickerAt, a)} />
    </div>
  );
}
