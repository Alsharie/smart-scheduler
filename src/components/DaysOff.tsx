import { CalendarOff, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { formatDay, localNow } from "../lib/format";
import type { DayOff } from "../lib/types";
import { Button, Checkbox, Field, IconButton, Input } from "./ui";
import { tr } from "../lib/i18n";

export function describeDayOff(d: DayOff): string {
  const range = d.from === d.to ? formatDay(d.from, !d.yearly) : `${formatDay(d.from, !d.yearly)} – ${formatDay(d.to, !d.yearly)}`;
  return d.yearly ? tr("{0}, every year", range) : range;
}

/** A list of holidays or vacations, with a small form to add one. */
export function DaysOffEditor({ value, onChange }: { value: DayOff[]; onChange: (d: DayOff[]) => void }) {
  const today = localNow().slice(0, 10);
  const blank: DayOff = { name: "", from: today, to: today, yearly: false };
  const [adding, setAdding] = useState<DayOff | null>(null);
  const sorted = value.map((d, i) => ({ d, i })).sort((a, b) => a.d.from.localeCompare(b.d.from));
  const valid = adding && adding.from && adding.to && adding.to >= adding.from;

  return (
    <div className="space-y-2">
      {sorted.length > 0 && (
        <ul className="divide-y divide-line rounded-lg border border-line">
          {sorted.map(({ d, i }) => (
            <li key={i} className="flex items-center gap-3 py-1.5 ps-3.5 pe-1.5 text-[13px]">
              <CalendarOff className="size-4 shrink-0 text-ink-3" />
              <span className="min-w-0 flex-1 truncate font-medium">{d.name || tr("Day off")}</span>
              <span className="num text-ink-2">{describeDayOff(d)}</span>
              <IconButton label={tr("Remove {0}", d.name || describeDayOff(d))} tone="danger" onClick={() => onChange(value.filter((_, j) => j !== i))}>
                <Trash2 className="size-4" />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
      {adding ? (
        <form
          className="flex flex-wrap items-end gap-3 rounded-lg border border-line p-3.5"
          onSubmit={(e) => {
            e.preventDefault();
            if (!valid) return;
            onChange([...value, { ...adding, name: adding.name.trim() }]);
            setAdding(null);
          }}
        >
          <Field label={tr("Name")} className="w-44" htmlFor="day-off-name">
            <Input id="day-off-name" autoFocus value={adding.name} onChange={(e) => setAdding({ ...adding, name: e.target.value })} placeholder={tr("Vacation")} maxLength={80} />
          </Field>
          <Field label={tr("First day")} className="w-40" htmlFor="day-off-from">
            <Input id="day-off-from" type="date" required value={adding.from} onChange={(e) => setAdding({ ...adding, from: e.target.value, to: adding.to < e.target.value ? e.target.value : adding.to })} />
          </Field>
          <Field label={tr("Last day")} className="w-40" htmlFor="day-off-to">
            <Input id="day-off-to" type="date" required min={adding.from} value={adding.to} onChange={(e) => setAdding({ ...adding, to: e.target.value })} />
          </Field>
          <div className="pb-2">
            <Checkbox checked={adding.yearly} onChange={(yearly) => setAdding({ ...adding, yearly })}>
              {tr("Every year")}
            </Checkbox>
          </div>
          <div className="flex gap-2">
            <Button type="submit" variant="primary" disabled={!valid}>
              {tr("Add")}
            </Button>
            <Button variant="ghost" type="button" onClick={() => setAdding(null)}>
              {tr("Cancel")}
            </Button>
          </div>
        </form>
      ) : (
        <Button size="sm" icon={<Plus className="size-3.5" />} onClick={() => setAdding(blank)}>
          {tr("Add days off")}
        </Button>
      )}
    </div>
  );
}
