import { useQuery } from "@tanstack/react-query";
import clsx from "clsx";
import { Plus, Trash2, X } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router-dom";
import { api } from "../lib/api";
import { DAY_LONG, DAY_SHORT, EVENT_TRIGGERS, MONTHS, TIME_TRIGGERS, TRIGGERS, WEEK_OF_MONTH, describeTrigger } from "../lib/catalog";
import { formatDateTime, fromDateTimeInput, fromTimeInput, localNow, relative, toDateTimeInput, toTimeInput } from "../lib/format";
import { useSettings } from "../lib/queries";
import type { TaskOptions, Trigger, TriggerType } from "../lib/types";
import { DaysOffEditor, describeDayOff } from "./DaysOff";
import { PathInput } from "./PathInput";
import { Checkbox, Field, IconButton, Input, NumberInput, Panel, Select, SettingRow, Switch } from "./ui";
import { tr } from "../lib/i18n";

export function DayPicker({ days, onChange }: { days: number[]; onChange: (d: number[]) => void }) {
  return (
    <div className="flex gap-1" role="group" aria-label={tr("Days of the week")}>
      {[1, 2, 3, 4, 5, 6, 0].map((d) => {
        const on = days.includes(d);
        return (
          <button
            key={d}
            type="button"
            aria-pressed={on}
            onClick={() => onChange(on ? days.filter((x) => x !== d) : [...days, d].sort())}
            className={clsx(
              "h-8 w-11 rounded-md border text-[12.5px] font-medium transition-colors",
              on ? "border-signal bg-signal-soft text-signal-text" : "border-line bg-panel text-ink-2 hover:border-line-strong",
            )}
          >
            {DAY_SHORT[d]}
          </button>
        );
      })}
    </div>
  );
}

function ProcessInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { data = [] } = useQuery({ queryKey: ["processes"], queryFn: api.listProcesses, staleTime: 30_000 });
  return (
    <>
      <Input mono list="running-processes" value={value} onChange={(e) => onChange(e.target.value)} placeholder="chrome.exe" />
      <datalist id="running-processes">
        {data.map((p) => (
          <option key={p} value={p} />
        ))}
      </datalist>
    </>
  );
}

const MODIFIER_CODES = ["ControlLeft", "ControlRight", "AltLeft", "AltRight", "ShiftLeft", "ShiftRight", "MetaLeft", "MetaRight", "OSLeft", "OSRight"];

/** Build a Tauri accelerator ("Ctrl+Alt+K") from a key event. */
export function acceleratorFromEvent(e: React.KeyboardEvent): string | null {
  if (MODIFIER_CODES.includes(e.code)) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean) as string[];
  if (mods.length === 0) return null;
  const key = e.code.startsWith("Key") ? e.code.slice(3) : e.code.startsWith("Digit") ? e.code.slice(5) : e.code;
  return [...mods, key].join("+");
}

export function HotkeyInput({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const [recording, setRecording] = useState(false);
  return (
    <div className="flex items-center gap-2">
      <input
        readOnly
        value={recording ? tr("Press the keys…") : value}
        placeholder={tr("Click, then press a shortcut")}
        onFocus={() => setRecording(true)}
        onBlur={() => setRecording(false)}
        onKeyDown={(e) => {
          if (e.key === "Tab") return;
          e.preventDefault();
          if (e.key === "Escape") {
            (e.target as HTMLInputElement).blur();
            return;
          }
          const acc = acceleratorFromEvent(e);
          if (acc) {
            onChange(acc);
            (e.target as HTMLInputElement).blur();
          }
        }}
        className={clsx("field-input code w-64 cursor-pointer", recording && "border-signal")}
        aria-label={tr("Keyboard shortcut")}
      />
      {value && !recording && (
        <button type="button" className="text-[12.5px] font-medium text-ink-2 hover:text-ink" onClick={() => onChange("")}>
          {tr("Clear")}
        </button>
      )}
    </div>
  );
}

/** One or more times on the same day. */
function TimesInput({ time, moreTimes = [], onChange }: { time: string; moreTimes?: string[]; onChange: (t: { time: string; moreTimes: string[] }) => void }) {
  const all = [time, ...moreTimes];
  const set = (next: string[]) => onChange({ time: next[0], moreTimes: next.slice(1) });
  return (
    <Field label={all.length > 1 ? tr("Times") : tr("Time")}>
      <div className="flex flex-wrap items-center gap-2">
        {all.map((t, i) => (
          <div key={i} className="flex items-center">
            <Input type="time" className="w-32" aria-label={tr("Time {0}", i + 1)} value={toTimeInput(t)} onChange={(e) => e.target.value && set(all.map((x, j) => (j === i ? fromTimeInput(e.target.value) : x)))} />
            {all.length > 1 && (
              <IconButton label={tr("Remove time {0}", i + 1)} onClick={() => set(all.filter((_, j) => j !== i))}>
                <X className="size-3.5" />
              </IconButton>
            )}
          </div>
        ))}
        <button type="button" className="inline-flex h-9 items-center gap-1 px-1.5 text-[12.5px] font-medium text-ink-2 hover:text-ink" onClick={() => set([...all, later(all[all.length - 1])])}>
          <Plus className="size-3.5" />
          {tr("Add a time")}
        </button>
      </div>
    </Field>
  );
}

/** An hour after this time, on the same day. */
function later(time: string): string {
  const [h, m] = time.split(":").map(Number);
  return `${String(h < 23 ? h + 1 : 0).padStart(2, "0")}:${String(m).padStart(2, "0")}:00`;
}

/** Fields for one trigger. */
export function TriggerFields({ trigger, onChange }: { trigger: Trigger; onChange: (t: Trigger) => void }) {
  const set = (patch: Partial<Trigger>) => onChange({ ...trigger, ...patch } as Trigger);
  switch (trigger.type) {
    case "once":
      return (
        <Field label={tr("Date and time")}>
          <Input type="datetime-local" value={toDateTimeInput(trigger.at)} onChange={(e) => set({ at: fromDateTimeInput(e.target.value) })} />
        </Field>
      );
    case "interval":
      return (
        <div className="grid grid-cols-[120px_160px_1fr] gap-3">
          <Field label={tr("Every")}>
            <NumberInput min={1} value={trigger.every} onChange={(every) => set({ every })} />
          </Field>
          <Field label={tr("Unit")}>
            <Select value={trigger.unit} onChange={(e) => set({ unit: e.target.value as "minutes" })}>
              <option value="minutes">{tr("minutes")}</option>
              <option value="hours">{tr("hours")}</option>
              <option value="days">{tr("days")}</option>
            </Select>
          </Field>
          <Field label={tr("Starting from")}>
            <Input type="datetime-local" value={toDateTimeInput(trigger.startAt)} onChange={(e) => set({ startAt: fromDateTimeInput(e.target.value) })} />
          </Field>
        </div>
      );
    case "daily":
      return (
        <TimesInput time={trigger.time} moreTimes={trigger.moreTimes} onChange={set} />
      );
    case "weekly":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("Days")}>
            <DayPicker days={trigger.days} onChange={(days) => set({ days })} />
          </Field>
          <TimesInput time={trigger.time} moreTimes={trigger.moreTimes} onChange={set} />
          <Field label={tr("Repeat every")} className="w-32">
            <NumberInput
              min={1}
              max={52}
              suffix={tr("weeks")}
              aria-label={tr("Repeat every so many weeks")}
              value={trigger.every ?? 1}
              onChange={(every) => set({ every, startsOn: every > 1 ? (trigger.startsOn ?? localNow().slice(0, 10)) : null })}
            />
          </Field>
          {(trigger.every ?? 1) > 1 && (
            <Field label={tr("Starting in the week of")} className="w-44">
              <Input type="date" value={trigger.startsOn ?? ""} onChange={(e) => e.target.value && set({ startsOn: e.target.value })} />
            </Field>
          )}
        </div>
      );
    case "monthly":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("Day of the month")} className="w-48">
            <Select value={trigger.day} onChange={(e) => set({ day: Number(e.target.value) })}>
              {Array.from({ length: 31 }, (_, i) => i + 1).map((d) => (
                <option key={d} value={d}>
                  {d}
                </option>
              ))}
              <option value={-1}>{tr("Last day")}</option>
            </Select>
          </Field>
          <Field label={tr("Time")} className="w-40">
            <Input type="time" value={toTimeInput(trigger.time)} onChange={(e) => set({ time: fromTimeInput(e.target.value) })} />
          </Field>
        </div>
      );
    case "monthlyWeekday":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("Which one")} className="w-36">
            <Select value={trigger.week} onChange={(e) => set({ week: Number(e.target.value) })}>
              {WEEK_OF_MONTH.map(([w, label]) => (
                <option key={w} value={w}>
                  {label}
                </option>
              ))}
            </Select>
          </Field>
          <Field label={tr("Day")} className="w-40">
            <Select value={trigger.weekday} onChange={(e) => set({ weekday: Number(e.target.value) })}>
              {[1, 2, 3, 4, 5, 6, 0].map((d) => (
                <option key={d} value={d}>
                  {DAY_LONG[d]}
                </option>
              ))}
            </Select>
          </Field>
          <Field label={tr("Time")} className="w-40">
            <Input type="time" value={toTimeInput(trigger.time)} onChange={(e) => set({ time: fromTimeInput(e.target.value) })} />
          </Field>
        </div>
      );
    case "yearly":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("Month")} className="w-44">
            <Select value={trigger.month} onChange={(e) => set({ month: Number(e.target.value) })}>
              {MONTHS.map((m, i) => (
                <option key={m} value={i + 1}>
                  {m}
                </option>
              ))}
            </Select>
          </Field>
          <Field label={tr("Day")} className="w-24">
            <NumberInput min={1} max={31} value={trigger.day} onChange={(day) => set({ day })} />
          </Field>
          <Field label={tr("Time")} className="w-40">
            <Input type="time" value={toTimeInput(trigger.time)} onChange={(e) => set({ time: fromTimeInput(e.target.value) })} />
          </Field>
        </div>
      );
    case "cron":
      return (
        <Field label={tr("Cron expression")} hint={tr("minute hour day-of-month month day-of-week — e.g. “*/15 8-18 * * 1-5” runs every 15 minutes during working hours.")}>
          <Input mono value={trigger.expression} onChange={(e) => set({ expression: e.target.value })} />
        </Field>
      );
    case "startup":
    case "logon":
      return (
        <Field
          label={tr("Delay")}
          className="w-48"
          hint={trigger.type === "startup" ? tr("Runs once per boot, when Smart Scheduler starts within 10 minutes of the computer starting.") : tr("Runs when Windows signs you in and starts Smart Scheduler.")}
        >
          <NumberInput suffix={tr("sec")} value={trigger.delaySecs} onChange={(delaySecs) => set({ delaySecs })} />
        </Field>
      );
    case "processStarted":
    case "processStopped":
      return (
        <Field label={tr("Program")} hint={tr("The executable name as shown in Task Manager → Details.")}>
          <ProcessInput value={trigger.process} onChange={(process) => set({ process })} />
        </Field>
      );
    case "fileChanged":
      return (
        <div className="space-y-3">
          <Field label={tr("Folder to watch")}>
            <PathInput kind="folder" value={trigger.path} onChange={(path) => set({ path })} placeholder="C:\Users\you\Downloads" />
          </Field>
          <div className="flex flex-wrap items-end gap-4">
            <Field label={tr("When a file")} className="w-44">
              <Select value={trigger.event} onChange={(e) => set({ event: e.target.value as "any" })}>
                <option value="created">{tr("appears")}</option>
                <option value="modified">{tr("is modified")}</option>
                <option value="removed">{tr("is deleted")}</option>
                <option value="any">{tr("changes in any way")}</option>
              </Select>
            </Field>
            <Field label={tr("Matching")} className="w-44" hint={tr("Leave empty for any file")}>
              <Input mono value={trigger.pattern} onChange={(e) => set({ pattern: e.target.value })} placeholder="*.pdf" />
            </Field>
            <div className="pb-6">
              <Checkbox checked={trigger.recursive} onChange={(recursive) => set({ recursive })}>
                {tr("Include subfolders")}
              </Checkbox>
            </div>
          </div>
          <p className="text-[12px] text-ink-3">{tr("Fires once the folder is quiet for 1.5 seconds, so large copies finish first. Use {{file}} in actions for the file's path.")}</p>
        </div>
      );
    case "hotkey":
      return (
        <Field label={tr("Shortcut")} hint={tr("Works anywhere in Windows, even with this window closed. Use at least one of Ctrl, Alt, Shift or Win plus a key.")}>
          <HotkeyInput value={trigger.accelerator} onChange={(accelerator) => set({ accelerator })} />
        </Field>
      );
    case "network":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("When")} className="w-64">
            <Select value={trigger.event} onChange={(e) => set({ event: e.target.value as "online" })}>
              <option value="wifiConnected">{tr("this PC joins a Wi-Fi network")}</option>
              <option value="wifiDisconnected">{tr("this PC leaves a Wi-Fi network")}</option>
              <option value="online">{tr("the internet connection comes back")}</option>
              <option value="offline">{tr("the internet connection is lost")}</option>
            </Select>
          </Field>
          {(trigger.event === "wifiConnected" || trigger.event === "wifiDisconnected") && (
            <Field label={tr("Network name")} className="w-56" hint={tr("Leave empty for any network")}>
              <Input value={trigger.ssid} onChange={(e) => set({ ssid: e.target.value })} placeholder={tr("Office-WiFi")} />
            </Field>
          )}
        </div>
      );
    case "power":
      return (
        <div className="flex flex-wrap items-end gap-4">
          <Field label={tr("When")} className="w-64">
            <Select value={trigger.event} onChange={(e) => set({ event: e.target.value as "unplugged" })}>
              <option value="unplugged">{tr("the charger is unplugged")}</option>
              <option value="pluggedIn">{tr("the charger is plugged in")}</option>
              <option value="batteryBelow">{tr("the battery drops below")}</option>
            </Select>
          </Field>
          {trigger.event === "batteryBelow" && (
            <Field label={tr("Battery level")} className="w-32">
              <NumberInput min={1} max={99} suffix="%" value={trigger.threshold} onChange={(threshold) => set({ threshold })} />
            </Field>
          )}
        </div>
      );
    case "drive":
      return (
        <div className="space-y-3">
          <div className="flex flex-wrap items-end gap-4">
            <Field label={tr("When a drive is")} className="w-44">
              <Select value={trigger.event} onChange={(e) => set({ event: e.target.value as "connected" })}>
                <option value="connected">{tr("connected")}</option>
                <option value="removed">{tr("removed")}</option>
              </Select>
            </Field>
            <Field label={tr("Drive name")} className="w-56" hint={tr("Leave empty for any drive")}>
              <Input value={trigger.label} onChange={(e) => set({ label: e.target.value })} placeholder="BACKUP" />
            </Field>
          </div>
          <p className="text-[12px] text-ink-3">
            {tr("USB sticks, external disks and memory cards. The drive name is the label shown in File Explorer. Steps can use {{drive}} (e.g. E:\\) and {{driveLabel}}.")}
          </p>
        </div>
      );
    case "session":
      return (
        <div className="space-y-3">
          <Field label={tr("When")} className="w-64">
            <Select value={trigger.event} onChange={(e) => set({ event: e.target.value as "lock" })}>
              <option value="lock">{tr("the screen is locked")}</option>
              <option value="unlock">{tr("the screen is unlocked")}</option>
              <option value="sleep">{tr("the PC goes to sleep")}</option>
              <option value="wake">{tr("the PC wakes from sleep")}</option>
            </Select>
          </Field>
          {trigger.event === "sleep" && (
            <p className="text-[12px] text-ink-3">{tr("Windows gives apps only a moment before sleeping, so keep these steps quick (mute, pause media, lock).")}</p>
          )}
        </div>
      );
    case "systemCondition": {
      const unit = trigger.metric === "idleSeconds" ? "sec" : "%";
      return (
        <div className="space-y-3">
          <div className="flex flex-wrap items-end gap-3">
            <Field label={tr("When")} className="w-48">
              <Select value={trigger.metric} onChange={(e) => set({ metric: e.target.value as "cpuPercent" })}>
                <option value="cpuPercent">{tr("CPU usage")}</option>
                <option value="memoryPercent">{tr("Memory usage")}</option>
                <option value="diskFreePercent">{tr("Free disk space")}</option>
                <option value="idleSeconds">{tr("I've been idle (no input)")}</option>
              </Select>
            </Field>
            <Field label={tr("Is")} className="w-32">
              <Select value={trigger.comparison} onChange={(e) => set({ comparison: e.target.value as "above" })}>
                <option value="above">{tr("above")}</option>
                <option value="below">{tr("below")}</option>
              </Select>
            </Field>
            <Field label={tr("Threshold")} className="w-32">
              <NumberInput suffix={unit} value={trigger.threshold} onChange={(threshold) => set({ threshold })} />
            </Field>
            {trigger.metric === "diskFreePercent" && (
              <Field label={tr("Drive")} className="w-28">
                <Input mono value={trigger.disk} onChange={(e) => set({ disk: e.target.value })} placeholder="C:\" />
              </Field>
            )}
          </div>
          <div className="flex flex-wrap gap-3">
            <Field label={tr("For at least")} className="w-36">
              <NumberInput suffix={tr("sec")} value={trigger.sustainSecs} onChange={(sustainSecs) => set({ sustainSecs })} />
            </Field>
            <Field label={tr("Wait between runs")} className="w-40">
              <NumberInput suffix={tr("sec")} value={trigger.cooldownSecs} onChange={(cooldownSecs) => set({ cooldownSecs })} />
            </Field>
          </div>
        </div>
      );
    }
  }
}

function TriggerTypeSelect({ value, onChange }: { value: TriggerType; onChange: (t: TriggerType) => void }) {
  return (
    <Select value={value} onChange={(e) => onChange(e.target.value as TriggerType)} className="w-64">
      <optgroup label={tr("On a schedule")}>
        {TIME_TRIGGERS.map((t) => (
          <option key={t} value={t}>
            {TRIGGERS[t].label}
          </option>
        ))}
      </optgroup>
      <optgroup label={tr("When something happens")}>
        {EVENT_TRIGGERS.map((t) => (
          <option key={t} value={t}>
            {TRIGGERS[t].label}
          </option>
        ))}
      </optgroup>
    </Select>
  );
}

/** Editable list of triggers with a live preview of upcoming runs. */
export function TriggerList({ triggers, options, onChange }: { triggers: Trigger[]; options: TaskOptions; onChange: (t: Trigger[]) => void }) {
  const [adding, setAdding] = useState<TriggerType>("daily");
  const { data: preview = [] } = useQuery({
    queryKey: ["preview", JSON.stringify([triggers, options.endsOn, options.skipDaysOff, options.skipDates])],
    queryFn: () => api.previewSchedule(triggers, options, 5),
    enabled: triggers.some((t) => TIME_TRIGGERS.includes(t.type)),
  });

  return (
    <div className="space-y-3">
      {triggers.map((t, i) => {
        const Icon = TRIGGERS[t.type].icon;
        return (
          <div key={i} className="rounded-lg border border-line bg-panel">
            <div className="flex items-center gap-3 border-b border-line px-4 py-2.5">
              <Icon className="size-4 text-signal-text" />
              <TriggerTypeSelect value={t.type} onChange={(type) => onChange(triggers.map((x, j) => (j === i ? TRIGGERS[type].make() : x)))} />
              <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink-2">{describeTrigger(t)}</span>
              <IconButton label={tr("Remove trigger")} tone="danger" onClick={() => onChange(triggers.filter((_, j) => j !== i))}>
                <Trash2 className="size-4" />
              </IconButton>
            </div>
            <div className="p-4">
              <TriggerFields trigger={t} onChange={(nt) => onChange(triggers.map((x, j) => (j === i ? nt : x)))} />
            </div>
          </div>
        );
      })}

      <div className="flex items-center gap-2">
        <TriggerTypeSelect value={adding} onChange={setAdding} />
        <button
          type="button"
          onClick={() => onChange([...triggers, TRIGGERS[adding].make()])}
          className="inline-flex h-9 items-center gap-1.5 rounded-md border border-dashed border-line-strong px-3 text-[13px] font-medium text-ink-2 hover:border-signal hover:text-ink"
        >
          <Plus className="size-4" />
          {triggers.length ? tr("Add another trigger") : tr("Add trigger")}
        </button>
      </div>
      {triggers.length === 0 && <p className="text-[12.5px] text-ink-3">{tr("Without a trigger the task only runs when you press “Run now” or another workflow calls it.")}</p>}

      {preview.length > 0 && (
        <div className="rounded-lg bg-sunken px-4 py-3">
          <div className="mb-1.5 text-[12.5px] font-semibold text-ink-2">{tr("Next runs")}</div>
          <ol className="space-y-0.5 text-[13px]">
            {preview.map((p) => (
              <li key={p} className="num flex gap-3">
                <span className="w-48">{formatDateTime(p)}</span>
                <span className="text-ink-3">{relative(p)}</span>
              </li>
            ))}
          </ol>
        </div>
      )}
    </div>
  );
}

/** Days on which the task doesn't run on its own, whatever its triggers say. */
export function ScheduleLimits({ options, onChange }: { options: TaskOptions; onChange: (o: TaskOptions) => void }) {
  const { data: settings } = useSettings();
  const daysOff = settings?.daysOff ?? [];
  const set = (patch: Partial<TaskOptions>) => onChange({ ...options, ...patch });
  return (
    <section>
      <h3 className="mb-2 text-[14px]">{tr("Days it doesn't run")}</h3>
      <Panel className="divide-y divide-line px-5 py-1">
        <SettingRow
          title={tr("Skip my days off")}
          description={
            daysOff.length ? (
              <>
                {daysOff.slice(0, 3).map((d) => d.name || describeDayOff(d)).join(tr(", "))}
                {daysOff.length > 3 && ` +${daysOff.length - 3}`}. <Link to="/settings" className="underline hover:text-ink">{tr("Change them in Settings")}</Link>
              </>
            ) : (
              <>
                {tr("You haven't added any yet.")}{" "}<Link to="/settings" className="underline hover:text-ink">{tr("Add holidays and vacations in Settings")}</Link>
              </>
            )
          }
        >
          <Switch checked={!!options.skipDaysOff} label={tr("Skip my days off")} onChange={(skipDaysOff) => set({ skipDaysOff })} />
        </SettingRow>
        <SettingRow title={tr("Last day")} description={tr("Optional. The task stops running on its own after this day.")}>
          <div className="flex items-center gap-1">
            <Input type="date" className="w-40" aria-label={tr("Last day")} value={options.endsOn ?? ""} onChange={(e) => set({ endsOn: e.target.value || null })} />
            {options.endsOn && (
              <IconButton label={tr("Remove the last day")} onClick={() => set({ endsOn: null })}>
                <X className="size-4" />
              </IconButton>
            )}
          </div>
        </SettingRow>
        <div className="py-3.5">
          <div className="text-[13.5px] font-medium">{tr("Other days to skip")}</div>
          <p className="mt-0.5 mb-3 text-[12.5px] text-ink-2">{tr("Only for this task.")}</p>
          <DaysOffEditor value={options.skipDates ?? []} onChange={(skipDates) => set({ skipDates })} />
        </div>
      </Panel>
    </section>
  );
}
