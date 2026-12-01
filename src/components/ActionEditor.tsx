import { AlertTriangle } from "lucide-react";
import { toast } from "sonner";
import { useSettings, useTasks } from "../lib/queries";
import { COMPARE_TEXT, actionMeta, isWindows } from "../lib/catalog";
import type { Action, Check, Condition, Step } from "../lib/types";
import { PathInput, VARIABLES_HINT } from "./PathInput";
import { SystemOpFields } from "./SystemOpFields";
import { PERMISSION_LABEL, systemPermission } from "../lib/systemActions";
import { DayPicker } from "./TriggerEditor";
import { Checkbox, Field, Input, NumberInput, Select, Switch, TextArea } from "./ui";
import { fromTimeInput, toTimeInput } from "../lib/format";

function Warning({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex gap-2 rounded-md border border-signal/40 bg-signal-soft px-3 py-2 text-[12.5px] text-ink">
      <AlertTriangle className="mt-0.5 size-4 shrink-0 text-signal-text" />
      <div>{children}</div>
    </div>
  );
}

export function ActionFields({ action, onChange, currentTaskId }: { action: Action; onChange: (a: Action) => void; currentTaskId?: string }) {
  const set = (patch: Partial<Action>) => onChange({ ...action, ...patch } as Action);
  const { data: tasks = [] } = useTasks();
  const { data: settings } = useSettings();
  const perms = settings?.permissions;

  switch (action.type) {
    case "openApp":
      return (
        <div className="space-y-3">
          <Field label="Application, document or shortcut" hint="A full path, or a program name Windows knows (chrome, notepad, winword). shell:AppsFolder\… works for Store apps.">
            <PathInput value={action.path} onChange={(path) => set({ path })} placeholder="C:\Program Files\Google\Chrome\Application\chrome.exe" filters={[{ name: "Programs", extensions: ["exe", "lnk", "bat", "cmd", "com"] }, { name: "All files", extensions: ["*"] }]} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Arguments">
              <Input mono value={action.args} onChange={(e) => set({ args: e.target.value })} placeholder="--new-window" />
            </Field>
            <Field label="Start in folder">
              <PathInput kind="folder" value={action.workingDir} onChange={(workingDir) => set({ workingDir })} />
            </Field>
          </div>
        </div>
      );
    case "closeApp":
      return (
        <div className="space-y-3">
          <Field label="Program" hint="Executable name from Task Manager → Details, e.g. chrome.exe">
            <Input mono value={action.process} onChange={(e) => set({ process: e.target.value })} placeholder="notepad.exe" />
          </Field>
          <Checkbox checked={action.force} onChange={(force) => set({ force })}>
            Force close (unsaved work in that program is lost)
          </Checkbox>
        </div>
      );
    case "openUrl":
      return (
        <Field label="Address" hint="http, https, mailto and ftp addresses are allowed.">
          <Input mono value={action.url} onChange={(e) => set({ url: e.target.value })} placeholder="https://mail.example.com" />
        </Field>
      );
    case "runCommand":
      return (
        <div className="space-y-3">
          <div className="flex gap-3">
            <Field label="Shell" className="w-48">
              <Select value={action.shell} onChange={(e) => set({ shell: e.target.value as "cmd" })}>
                {isWindows ? (
                  <>
                    <option value="powerShell">PowerShell</option>
                    <option value="cmd">Command Prompt</option>
                    <option value="bash">bash (Git Bash / WSL)</option>
                  </>
                ) : (
                  <>
                    <option value="bash">bash</option>
                    <option value="sh">sh</option>
                    <option value="powerShell">PowerShell (pwsh)</option>
                  </>
                )}
              </Select>
            </Field>
            <Field label="Stop after" className="w-36" hint="0 = no limit">
              <NumberInput suffix="sec" value={action.timeoutSecs} onChange={(timeoutSecs) => set({ timeoutSecs })} />
            </Field>
          </div>
          <Field label="Command" hint={`Output is saved in the run log. Secrets are available as $env:SECRET_NAME. ${VARIABLES_HINT}`}>
            <TextArea mono rows={4} value={action.command} onChange={(e) => set({ command: e.target.value })} placeholder="Get-ChildItem $env:TEMP | Measure-Object" />
          </Field>
          <Field label="Run in folder">
            <PathInput kind="folder" value={action.workingDir} onChange={(workingDir) => set({ workingDir })} />
          </Field>
          {perms && !perms.commands && <Warning>Running commands is turned off in Settings → Permissions. This step will be blocked.</Warning>}
        </div>
      );
    case "runScript":
      return (
        <div className="space-y-3">
          <Field label="Script">
            <PathInput value={action.path} onChange={(path) => set({ path })} filters={[{ name: "Scripts", extensions: ["ps1", "bat", "cmd", "py", "js", "mjs", "sh"] }]} />
          </Field>
          <div className="grid grid-cols-[1fr_180px_140px] gap-3">
            <Field label="Arguments">
              <Input mono value={action.args} onChange={(e) => set({ args: e.target.value })} />
            </Field>
            <Field label="Run with">
              <Select value={action.interpreter} onChange={(e) => set({ interpreter: e.target.value as "auto" })}>
                <option value="auto">From file extension</option>
                <option value="powerShell">PowerShell</option>
                <option value="cmd">Command Prompt</option>
                <option value="python">Python</option>
                <option value="node">Node.js</option>
                <option value="bash">bash</option>
              </Select>
            </Field>
            <Field label="Stop after" hint="0 = no limit">
              <NumberInput suffix="sec" value={action.timeoutSecs} onChange={(timeoutSecs) => set({ timeoutSecs })} />
            </Field>
          </div>
          {perms && !perms.scripts && <Warning>Running scripts is turned off in Settings → Permissions. This step will be blocked.</Warning>}
          {perms && action.path.toLowerCase().endsWith(".ps1") && !perms.powershellBypass && (
            <p className="text-[12px] text-ink-3">.ps1 scripts follow your PowerShell execution policy. If scripts are blocked on this PC, allow them in Settings → Permissions.</p>
          )}
        </div>
      );
    case "createFile":
      return (
        <div className="space-y-3">
          <Field label="File" hint={VARIABLES_HINT}>
            <Input mono value={action.path} onChange={(e) => set({ path: e.target.value })} placeholder="D:\Notes\{{date}}.md" />
          </Field>
          <Field label="Contents">
            <TextArea mono rows={4} value={action.content} onChange={(e) => set({ content: e.target.value })} />
          </Field>
          <Checkbox checked={action.overwrite} onChange={(overwrite) => set({ overwrite })}>
            Replace the file if it already exists
          </Checkbox>
        </div>
      );
    case "createFolder":
      return (
        <Field label="Folder" hint={VARIABLES_HINT}>
          <Input mono value={action.path} onChange={(e) => set({ path: e.target.value })} placeholder="D:\Backups\{{date}}" />
        </Field>
      );
    case "copyPath":
    case "movePath":
      return (
        <div className="space-y-3">
          <Field label="From" hint="A file, a folder, or a pattern like C:\Downloads\*.pdf">
            <PathInput value={action.source} onChange={(source) => set({ source })} />
          </Field>
          <Field label="To" hint="A folder (end with \ to make sure) or a full file path.">
            <PathInput kind="folder" value={action.destination} onChange={(destination) => set({ destination })} />
          </Field>
          <Checkbox checked={action.overwrite} onChange={(overwrite) => set({ overwrite })}>
            Replace items that already exist at the destination
          </Checkbox>
        </div>
      );
    case "renamePath":
      return (
        <div className="space-y-3">
          <Field label="File or folder">
            <PathInput value={action.path} onChange={(path) => set({ path })} />
          </Field>
          <Field label="New name" hint={VARIABLES_HINT}>
            <Input mono value={action.newName} onChange={(e) => set({ newName: e.target.value })} placeholder="report-{{date}}.xlsx" />
          </Field>
        </div>
      );
    case "deletePath":
      return (
        <div className="space-y-3">
          <Field label="What to delete" hint="A file, a folder, or a pattern like C:\Users\you\Downloads\*.tmp">
            <PathInput value={action.path} onChange={(path) => set({ path })} />
          </Field>
          <div className="flex flex-wrap items-end gap-4">
            <Field label="Only items older than" className="w-44" hint="0 = any age">
              <NumberInput suffix="days" value={action.olderThanDays} onChange={(olderThanDays) => set({ olderThanDays })} />
            </Field>
            <div className="space-y-2 pb-6">
              <Checkbox checked={action.recursive} onChange={(recursive) => set({ recursive })}>
                Include folder contents
              </Checkbox>
              <Checkbox checked={action.permanent} onChange={(permanent) => set({ permanent })}>
                Delete permanently (skip the Recycle Bin)
              </Checkbox>
            </div>
          </div>
          <Warning>
            System folders, drive roots, your user folder and its main folders (Desktop, Documents, Downloads…) can never be deleted.
            {action.permanent ? " Permanently deleted files cannot be recovered." : " Deleted items go to the Recycle Bin."}
          </Warning>
        </div>
      );
    case "notify":
      return (
        <div className="space-y-3">
          <Field label="Title">
            <Input value={action.title} onChange={(e) => set({ title: e.target.value })} placeholder="Your workday has started" />
          </Field>
          <Field label="Message" hint={VARIABLES_HINT}>
            <TextArea rows={2} value={action.message} onChange={(e) => set({ message: e.target.value })} />
          </Field>
        </div>
      );
    case "playSound":
      return (
        <Field label="Sound file" hint="Leave empty for the built-in chime. wav, mp3, ogg and flac are supported.">
          <PathInput value={action.path} onChange={(path) => set({ path })} filters={[{ name: "Audio", extensions: ["wav", "mp3", "ogg", "flac"] }]} />
        </Field>
      );
    case "system":
      return (
        <div className="space-y-3">
          <SystemOpFields op={action.op} onChange={(op) => onChange({ type: "system", op })} />
          {(() => {
            const need = systemPermission(action.op.kind);
            return perms && need && !perms[need] ? (
              <Warning>“{PERMISSION_LABEL[need]}” is turned off in Settings → Permissions. This step will be blocked.</Warning>
            ) : null;
          })()}
        </div>
      );
    case "httpRequest": {
      const hasBody = action.method !== "GET" && action.method !== "HEAD";
      return (
        <div className="space-y-3">
          <div className="flex gap-2">
            <Field label="Method" className="w-32">
              <Select value={action.method} onChange={(e) => set({ method: e.target.value as "GET" })}>
                {["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].map((m) => (
                  <option key={m}>{m}</option>
                ))}
              </Select>
            </Field>
            <Field label="Address" className="flex-1">
              <Input mono value={action.url} onChange={(e) => set({ url: e.target.value })} placeholder="https://api.example.com/items" />
            </Field>
          </div>
          <Field label="Headers" hint="One per line. Use {{secret:NAME}} for tokens saved in Settings → Secrets; they're hidden in logs.">
            <TextArea mono rows={3} value={action.headers} onChange={(e) => set({ headers: e.target.value })} placeholder={"Authorization: Bearer {{secret:API_TOKEN}}\nAccept: application/json"} />
          </Field>
          {hasBody && (
            <Field label="Body" hint="JSON bodies get a Content-Type header automatically. Variables work here too.">
              <TextArea mono rows={5} value={action.body} onChange={(e) => set({ body: e.target.value })} placeholder={'{"text": "Backup finished at {{time}}"}'} />
            </Field>
          )}
          <div className="flex flex-wrap items-end gap-4">
            <Field label="Give up after" className="w-36">
              <NumberInput min={1} max={3600} suffix="sec" value={action.timeoutSecs} onChange={(timeoutSecs) => set({ timeoutSecs })} />
            </Field>
            <div className="pb-2.5">
              <Checkbox checked={action.failOnErrorStatus} onChange={(failOnErrorStatus) => set({ failOnErrorStatus })}>
                Fail the step on error responses (4xx/5xx)
              </Checkbox>
            </div>
          </div>
          <Field label="Save the response to a file" hint="Optional.">
            <Input mono value={action.saveTo} onChange={(e) => set({ saveTo: e.target.value })} placeholder="D:\Reports\data-{{date}}.json" />
          </Field>
          {perms && !perms.network && <Warning>Web requests are turned off in Settings → Permissions. This step will be blocked.</Warning>}
        </div>
      );
    }
    case "wait":
      return (
        <Field label="Wait for" className="w-48">
          <NumberInput suffix="sec" value={action.seconds} onChange={(seconds) => set({ seconds })} />
        </Field>
      );
    case "runTask":
      return (
        <Field label="Workflow" hint="Runs that task's steps here, in order. Disabled tasks can be used as reusable workflows.">
          <Select value={action.taskId} onChange={(e) => set({ taskId: e.target.value })}>
            <option value="">Choose a task…</option>
            {tasks
              .filter((t) => t.id !== currentTaskId)
              .map((t) => (
                <option key={t.id} value={t.id}>
                  {t.name}
                  {t.enabled ? "" : " (off)"}
                </option>
              ))}
          </Select>
        </Field>
      );
    case "service":
      return (
        <div className="space-y-3">
          <div className="flex gap-3">
            <Field label="Action" className="w-36">
              <Select value={action.operation} onChange={(e) => set({ operation: e.target.value as "start" })}>
                <option value="start">Start</option>
                <option value="stop">Stop</option>
                <option value="restart">Restart</option>
              </Select>
            </Field>
            <Field label="Service name" className="flex-1" hint="The service's name (not display name), e.g. Spooler.">
              {perms?.approvedServices.length ? (
                <Select value={action.name} onChange={(e) => set({ name: e.target.value })}>
                  <option value="">Choose an approved service…</option>
                  {perms.approvedServices.map((s) => (
                    <option key={s} value={s}>
                      {s}
                    </option>
                  ))}
                </Select>
              ) : (
                <Input mono value={action.name} onChange={(e) => set({ name: e.target.value })} />
              )}
            </Field>
          </div>
          {perms && (!perms.services || !perms.approvedServices.some((s) => s.toLowerCase() === action.name.toLowerCase())) && (
            <Warning>
              Services can only be controlled when “Control system services” is on and the service is on the approved list in Settings → Permissions.
              Windows will ask for administrator approval if needed.
            </Warning>
          )}
        </div>
      );
  }
}

// --------------------------------------------------------------- conditions

const CHECKS: { type: Check["type"]; label: string; make: () => Check }[] = [
  { type: "processRunning", label: "A program is running", make: () => ({ type: "processRunning", process: "" }) },
  { type: "pathExists", label: "A file or folder exists", make: () => ({ type: "pathExists", path: "" }) },
  { type: "timeBetween", label: "The time is between", make: () => ({ type: "timeBetween", start: "09:00:00", end: "17:00:00" }) },
  { type: "dayOfWeek", label: "Today is one of", make: () => ({ type: "dayOfWeek", days: [1, 2, 3, 4, 5] }) },
  { type: "previousStepSucceeded", label: "The previous step succeeded", make: () => ({ type: "previousStepSucceeded" }) },
  { type: "compare", label: "A value matches…", make: () => ({ type: "compare", left: "{{prev.status}}", op: "equals", right: "200" }) },
];

export function ConditionEditor({ condition, onChange }: { condition: Condition | null; onChange: (c: Condition | null) => void }) {
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <Switch checked={!!condition} label="Only run this step if…" onChange={(on) => onChange(on ? { ...CHECKS[0].make(), negate: false } : null)} />
        <span className="text-[13px] font-medium">Only run this step if…</span>
      </div>
      {condition && (
        <div className="space-y-3 rounded-lg bg-sunken p-3.5">
          <div className="flex flex-wrap items-center gap-2">
            <Select
              className="w-24"
              value={condition.negate ? "not" : "is"}
              onChange={(e) => onChange({ ...condition, negate: e.target.value === "not" })}
              aria-label="Condition polarity"
            >
              <option value="is">If</option>
              <option value="not">If not</option>
            </Select>
            <Select
              className="w-64"
              value={condition.type}
              onChange={(e) => onChange({ ...CHECKS.find((c) => c.type === e.target.value)!.make(), negate: condition.negate })}
              aria-label="Condition"
            >
              {CHECKS.map((c) => (
                <option key={c.type} value={c.type}>
                  {c.label}
                </option>
              ))}
            </Select>
          </div>
          {condition.type === "processRunning" && (
            <Input mono value={condition.process} onChange={(e) => onChange({ ...condition, process: e.target.value })} placeholder="outlook.exe" />
          )}
          {condition.type === "pathExists" && <PathInput value={condition.path} onChange={(path) => onChange({ ...condition, path })} />}
          {condition.type === "timeBetween" && (
            <div className="flex items-center gap-2">
              <Input type="time" className="w-36" value={toTimeInput(condition.start)} onChange={(e) => onChange({ ...condition, start: fromTimeInput(e.target.value) })} />
              <span className="text-ink-2">and</span>
              <Input type="time" className="w-36" value={toTimeInput(condition.end)} onChange={(e) => onChange({ ...condition, end: fromTimeInput(e.target.value) })} />
            </div>
          )}
          {condition.type === "dayOfWeek" && <DayPicker days={condition.days} onChange={(days) => onChange({ ...condition, days })} />}
          {condition.type === "compare" && (
            <div className="space-y-2">
              <Input mono value={condition.left} onChange={(e) => onChange({ ...condition, left: e.target.value })} placeholder="{{step1.status}}" aria-label="Value" />
              <div className="grid grid-cols-[minmax(0,170px)_minmax(0,1fr)] gap-2">
                <Select value={condition.op} onChange={(e) => onChange({ ...condition, op: e.target.value as "equals" })} aria-label="Comparison">
                  {Object.entries(COMPARE_TEXT).map(([k, v]) => (
                    <option key={k} value={k}>
                      {v}
                    </option>
                  ))}
                </Select>
                {condition.op !== "isEmpty" && condition.op !== "isNotEmpty" ? (
                  <Input mono value={condition.right} onChange={(e) => onChange({ ...condition, right: e.target.value })} placeholder="200" aria-label="Compare with" />
                ) : (
                  <span />
                )}
              </div>
              <p className="text-[12px] text-ink-3">Numbers compare as numbers; “contains” ignores upper/lower case.</p>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/** Clickable list of earlier steps' results, copied as {{stepN.…}} on click. */
function EarlierResults({ index, steps }: { index: number; steps: Step[] }) {
  if (index === 0) return null;
  const isShell = steps[index]?.action.type === "runCommand";
  const copy = (text: string) => {
    navigator.clipboard?.writeText(text);
    toast.success(`Copied ${text}`);
  };
  return (
    <details className="group rounded-lg bg-sunken px-3.5 py-2.5">
      <summary className="cursor-pointer text-[12.5px] font-semibold text-ink-2 select-none">Use results from earlier steps</summary>
      <div className="mt-2 space-y-1.5">
        {steps.slice(0, index).map((s, i) => {
          const n = i + 1;
          const isHttp = s.action.type === "httpRequest";
          const vars = [`{{step${n}.output}}`, ...(isHttp ? [`{{step${n}.status}}`, `{{step${n}.json.field}}`] : []), ...(s.action.type === "runCommand" || s.action.type === "runScript" ? [`{{step${n}.exitCode}}`] : [])];
          return (
            <div key={s.id} className="flex flex-wrap items-center gap-1.5 text-[12px]">
              <span className="w-28 truncate text-ink-2">
                {n}. {s.name || actionMeta(s.action).label}
              </span>
              {vars.map((v) => (
                <button key={v} type="button" onClick={() => copy(v)} className="code rounded bg-panel px-1.5 py-0.5 text-[11.5px] text-ink hover:text-signal-text" title="Copy">
                  {v}
                </button>
              ))}
            </div>
          );
        })}
        <p className="pt-1 text-[11.5px] text-ink-3">
          {isShell
            ? "In commands these become environment variables (e.g. $env:SS_VAR_1), so their content is never run as code."
            : "Also available: {{prev.output}} for the step right before this one."}
        </p>
      </div>
    </details>
  );
}

/** Full editor for one step: name, action fields, condition, error handling. */
export function StepEditor({
  step,
  onChange,
  currentTaskId,
  index = 0,
  steps = [],
}: {
  step: Step;
  onChange: (s: Step) => void;
  currentTaskId?: string;
  index?: number;
  steps?: Step[];
}) {
  const meta = actionMeta(step.action);
  return (
    <div className="space-y-5">
      <Field label="Step name" hint="Optional. Shown in logs instead of the action description.">
        <Input value={step.name} onChange={(e) => onChange({ ...step, name: e.target.value })} placeholder={meta.label} />
      </Field>
      <ActionFields action={step.action} onChange={(action) => onChange({ ...step, action })} currentTaskId={currentTaskId} />
      <EarlierResults index={index} steps={steps} />
      <div className="border-t border-line pt-4">
        <ConditionEditor condition={step.condition} onChange={(condition) => onChange({ ...step, condition })} />
      </div>
      <div className="flex items-center gap-3 border-t border-line pt-4">
        <Switch checked={step.continueOnError} label="Continue if this step fails" onChange={(continueOnError) => onChange({ ...step, continueOnError })} />
        <div>
          <div className="text-[13px] font-medium">Continue if this step fails</div>
          <div className="text-[12px] text-ink-2">Otherwise the run stops at this step.</div>
        </div>
      </div>
    </div>
  );
}
