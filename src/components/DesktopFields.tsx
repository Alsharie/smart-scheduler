import { useQuery } from "@tanstack/react-query";
import { Crosshair, Play } from "lucide-react";
import { type ReactNode, useId, useState } from "react";
import { toast } from "sonner";
import { api, errorText } from "../lib/api";
import { CONTROL_KINDS } from "../lib/catalog";
import type { Action, ControlTarget, PickedTarget, WindowTarget } from "../lib/types";
import { PathInput } from "./PathInput";
import { Button, Checkbox, Field, Input, NumberInput, Select, TextArea } from "./ui";
import { tr } from "../lib/i18n";

type DesktopAction = Extract<Action, { type: "showApp" | "useControl" | "mouse" | "keyboard" }>;

/** Hides this window and lets the user point at something on the screen. */
export function PickButton({ onPick, children }: { onPick: (t: PickedTarget) => void; children: ReactNode }) {
  const [busy, setBusy] = useState(false);
  const pick = async () => {
    setBusy(true);
    try {
      const t = await api.pickTarget();
      if (t) onPick(t);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button icon={<Crosshair className="size-4" />} loading={busy} onClick={pick}>
      {children}
    </Button>
  );
}

/** Runs just this step for real and reports how it went. */
function TryButton({ action }: { action: DesktopAction }) {
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    try {
      const id = await api.runQuickAction(action);
      if (id === null) return;
      for (;;) {
        await new Promise((r) => setTimeout(r, 300));
        const result = await api.getRun(id);
        if (result?.status === "running") continue;
        if (result?.status === "success") {
          const log = (await api.runLogs(id)).filter((l) => l.level === "success" && l.stepName).pop();
          toast.success(log?.message ?? tr("It worked"));
        } else toast.error(result?.error ?? tr("The step didn't finish"));
        return;
      }
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Button icon={<Play className="size-4" />} loading={busy} onClick={run} title={tr("Does it for real, right now")}>
      {tr("Try it now")}
    </Button>
  );
}

export function WindowFields({ window: w, onChange, optional }: { window: WindowTarget; onChange: (w: WindowTarget) => void; optional?: string }) {
  const listId = useId();
  const { data: processes = [] } = useQuery({ queryKey: ["processes"], queryFn: api.listProcesses, staleTime: 15_000 });
  return (
    <div className="grid grid-cols-2 gap-3">
      <Field label={tr("App")} hint={optional ?? tr("Its program name, e.g. notepad.exe")}>
        <Input mono list={listId} value={w.process} onChange={(e) => onChange({ ...w, process: e.target.value })} placeholder={optional ? tr("Any") : "notepad.exe"} />
        <datalist id={listId}>
          {processes.map((p) => (
            <option key={p} value={p} />
          ))}
        </datalist>
      </Field>
      <Field label={tr("Window title contains")} hint={tr("Optional. Only if the app has several windows.")}>
        <Input value={w.title} onChange={(e) => onChange({ ...w, title: e.target.value })} disabled={!w.process.trim()} />
      </Field>
    </div>
  );
}

/** `pictures`: the picture can be used to find it (pressing and checking, not reading or filling in). */
export function ControlFields({ control: c, onChange, pictures }: { control: ControlTarget; onChange: (c: ControlTarget) => void; pictures?: boolean }) {
  return (
    <div className="grid grid-cols-2 gap-3">
      {pictures && c.picture && (
        <div className="col-span-2 space-y-2 rounded-lg border border-line bg-surface p-3">
          <div className="flex items-center gap-3">
            <img src={`data:image/png;base64,${c.picture}`} alt={tr("The button as it looked when you picked it")} className="max-h-16 max-w-40 rounded border border-line" />
            <p className="min-w-0 flex-1 text-[12.5px] text-ink-2">
              {c.pictureOnly || !(c.id || c.name) ? tr("Found by this picture.") : tr("Also recognised by this picture.")}
            </p>
            <Button onClick={() => onChange({ id: c.id, name: c.name, kind: c.kind })}>{tr("Remove")}</Button>
          </div>
          {(c.id || c.name) && (
            <Checkbox checked={!!c.pictureOnly} onChange={(pictureOnly) => onChange({ ...c, pictureOnly })}>
              {tr("Only when it looks like this (for buttons that change, like Start/Stop)")}
            </Checkbox>
          )}
        </div>
      )}
      <Field label={tr("Text on it")} hint={tr("Leave empty if the text changes.")}>
        <Input value={c.name} onChange={(e) => onChange({ ...c, name: e.target.value })} placeholder={tr("Stop")} />
      </Field>
      <Field label={tr("Kind")}>
        <Select value={c.kind} onChange={(e) => onChange({ ...c, kind: e.target.value })}>
          <option value="">{tr("Any")}</option>
          {Object.entries(CONTROL_KINDS).map(([k, label]) => (
            <option key={k} value={k}>
              {label}
            </option>
          ))}
        </Select>
      </Field>
      <Field label={tr("Internal id")} hint={tr("Filled in by picking. Keeps working when the text or language changes.")} className="col-span-2">
        <Input mono value={c.id} onChange={(e) => onChange({ ...c, id: e.target.value })} />
      </Field>
    </div>
  );
}

/** Warns when what was picked can't be found again reliably. Returns whether it's usable. */
export function checkPick(t: PickedTarget): boolean {
  if (!t.control.id && !t.control.name && !t.control.picture) {
    toast.error(tr("There's nothing to recognise at that spot. Point right at the button's text or icon."));
    return false;
  }
  // Either way of finding it is enough.
  if (t.matches === 1 || t.pictureMatches === 1) return true;
  const n = Math.max(t.matches, t.pictureMatches);
  toast.warning(
    n === 0
      ? tr("Picked, but it couldn't be found again. Try it before relying on it.")
      : tr("{0} items in that app look the same, so the step can't tell them apart. Add its text, or use a mouse step.", n),
  );
  return true;
}

export function DesktopFields({ action, onChange }: { action: DesktopAction; onChange: (a: Action) => void }) {
  const set = (patch: object) => onChange({ ...action, ...patch } as Action);
  return (
    <div className="space-y-3">
      {action.type === "useControl" && (
        <div className="space-y-2">
          <p className="text-[13px] text-ink-2">{tr("Open the app, then point at the button. The step finds it again even if the app has moved, is minimized or is in the tray.")}</p>
          <PickButton onPick={(t) => checkPick(t) && set({ window: t.window, control: t.control, launch: t.launch || action.launch })}>{tr("Pick on screen")}</PickButton>
        </div>
      )}
      <Fields action={action} set={set} />
      <div className="flex flex-wrap gap-2">
        {action.type === "showApp" && <PickButton onPick={(t) => set({ window: t.window, launch: action.launch || t.launch })}>{tr("Pick a window")}</PickButton>}
        {action.type === "keyboard" && <PickButton onPick={(t) => set({ window: t.window })}>{tr("Pick a window")}</PickButton>}
        {action.type === "mouse" && (
          <PickButton onPick={(t) => set(action.window.process ? { window: t.window, x: t.windowX, y: t.windowY } : { x: t.screenX, y: t.screenY })}>
            {tr("Pick a point")}
          </PickButton>
        )}
        <TryButton action={action} />
      </div>
    </div>
  );
}

function LaunchField({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  return (
    <Field label={tr("Start it from")} hint={tr("Optional. Used when the app isn't running, or can't be opened from the tray.")}>
      <PathInput value={value} onChange={onChange} filters={[{ name: tr("Programs"), extensions: ["exe", "lnk"] }, { name: tr("All files"), extensions: ["*"] }]} />
    </Field>
  );
}

function Fields({ action, set }: { action: DesktopAction; set: (patch: object) => void }) {
  switch (action.type) {
    case "showApp":
      return (
        <>
          <p className="text-[13px] text-ink-2">{tr("Brings the app to the front, whether it's minimized, behind other windows or closed to the tray.")}</p>
          <WindowFields window={action.window} onChange={(window) => set({ window })} />
          <LaunchField value={action.launch} onChange={(launch) => set({ launch })} />
        </>
      );
    case "useControl":
      return (
        <>
          <Field label={tr("What to do")}>
            <Select value={action.op} onChange={(e) => set({ op: e.target.value })}>
              <option value="click">{tr("Press it")}</option>
              <option value="read">{tr("Read its text")}</option>
              <option value="setText">{tr("Fill it in")}</option>
            </Select>
          </Field>
          <WindowFields window={action.window} onChange={(window) => set({ window })} />
          <LaunchField value={action.launch} onChange={(launch) => set({ launch })} />
          <ControlFields control={action.control} onChange={(control) => set({ control })} pictures={action.op === "click"} />
          {action.op === "setText" && (
            <Field label={tr("Text to enter")} hint={tr("Saved as plain text in the task, so don't put passwords here.")}>
              <Input value={action.text} onChange={(e) => set({ text: e.target.value })} />
            </Field>
          )}
          <Field label={tr("Wait for it up to")} className="w-40">
            <NumberInput suffix={tr("sec")} max={3600} value={action.timeoutSecs} onChange={(timeoutSecs) => set({ timeoutSecs })} />
          </Field>
          {action.op === "read" && <p className="text-[12px] text-ink-3">{tr("The text is this step's result, for example {{prev.output}} in the next step.")}</p>}
        </>
      );
    case "mouse":
      return (
        <>
          <Field label={tr("What to do")}>
            <Select value={action.op} onChange={(e) => set({ op: e.target.value })}>
              <option value="click">{tr("Click")}</option>
              <option value="doubleClick">{tr("Double-click")}</option>
              <option value="rightClick">{tr("Right-click")}</option>
              <option value="move">{tr("Move only")}</option>
            </Select>
          </Field>
          <WindowFields window={action.window} onChange={(window) => set({ window })} optional={tr("Leave empty to use a position on the screen.")} />
          <div className="grid grid-cols-2 gap-3">
            <Field label={tr("From the left")}>
              <NumberInput suffix={tr("px")} min={-32768} max={32767} value={action.x} onChange={(x) => set({ x })} />
            </Field>
            <Field label={tr("From the top")}>
              <NumberInput suffix={tr("px")} min={-32768} max={32767} value={action.y} onChange={(y) => set({ y })} />
            </Field>
          </div>
          <p className="text-[12px] text-ink-3">
            {tr("{0}“Use a button or field” is more reliable: it looks for the button itself.", action.window.process
              ? tr("Measured from the window's corner, so it still works when the window moves. ")
              : tr("Clicks whatever is at that spot when the step runs. "))}
          </p>
        </>
      );
    case "keyboard":
      return (
        <>
          <Field label={tr("What to do")}>
            <Select value={action.op} onChange={(e) => set({ op: e.target.value, value: "" })}>
              <option value="press">{tr("Press keys")}</option>
              <option value="type">{tr("Type text")}</option>
            </Select>
          </Field>
          {action.op === "press" ? (
            <Field label={tr("Keys")} hint={tr("Like Ctrl+S, Alt+F4, Enter or F5. Separate several with commas: Ctrl+A, Delete")}>
              <Input mono value={action.value} onChange={(e) => set({ value: e.target.value })} placeholder="Ctrl+S" />
            </Field>
          ) : (
            <Field label={tr("Text")} hint={tr("Saved as plain text in the task, so don't put passwords here.")}>
              <TextArea rows={3} value={action.value} onChange={(e) => set({ value: e.target.value })} />
            </Field>
          )}
          <WindowFields window={action.window} onChange={(window) => set({ window })} optional={tr("Recommended. Empty = whatever window is in front.")} />
        </>
      );
  }
}
