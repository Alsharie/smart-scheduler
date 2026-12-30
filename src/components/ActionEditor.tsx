import { AlertTriangle, Plus, X } from "lucide-react";
import { toast } from "sonner";
import { useSettings, useTasks } from "../lib/queries";
import { COMPARE_TEXT, actionMeta, isWindows } from "../lib/catalog";
import { insideLoop, topLevelIndex } from "../lib/steps";
import type { Action, Check, Condition, LoopSource, Step } from "../lib/types";
import { ControlFields, DesktopFields, PickButton, WindowFields, checkPick } from "./DesktopFields";
import { PathInput, VARIABLES_HINT } from "./PathInput";
import { SystemOpFields } from "./SystemOpFields";
import { PERMISSION_LABEL, systemPermission } from "../lib/systemActions";
import { DayPicker } from "./TriggerEditor";
import { Checkbox, Field, IconButton, Input, NumberInput, Select, Switch, TextArea } from "./ui";
import { fromTimeInput, toTimeInput } from "../lib/format";

function Warning({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex gap-2 rounded-md border border-signal/40 bg-signal-soft px-3 py-2 text-[12.5px] text-ink">
      <AlertTriangle className="mt-0.5 size-4 shrink-0 text-signal-text" />
      <div>{children}</div>
    </div>
  );
}

export function ActionFields({
  action,
  onChange,
  currentTaskId,
  earlier = [],
}: {
  action: Action;
  onChange: (a: Action) => void;
  currentTaskId?: string;
  /** Top-level steps that run before this one (for "branch on an answer"). */
  earlier?: Step[];
}) {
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
    case "ask":
      return <AskFields action={action} onChange={onChange} />;
    case "if":
      return (
        <div className="space-y-3">
          <p className="text-[13px] text-ink-2">
            Runs the <strong className="text-ink">Then</strong> steps when this is true, otherwise the <strong className="text-ink">Otherwise</strong> steps. Add
            steps to each branch in the workflow on the left.
          </p>
          <AnswerShortcuts earlier={earlier} onPick={(when) => onChange({ ...action, when })} />
          <ConditionFields condition={action.when} onChange={(when) => onChange({ ...action, when })} />
        </div>
      );
    case "forEach":
      return <ForEachFields action={action} onChange={onChange} />;
    case "zip":
      return (
        <div className="space-y-3">
          <Field label="What to zip" hint="A folder, a file, or a pattern like D:\Reports\*.xlsx">
            <PathInput kind="folder" value={action.source} onChange={(source) => set({ source })} />
          </Field>
          <Field label="Save the archive as" hint={`A .zip file, or a folder to save it in. ${VARIABLES_HINT}`}>
            <Input mono value={action.destination} onChange={(e) => set({ destination: e.target.value })} placeholder="D:\Backups\Projects-{{date}}.zip" />
          </Field>
          <Checkbox checked={action.overwrite} onChange={(overwrite) => set({ overwrite })}>
            Replace the archive if it already exists
          </Checkbox>
          <p className="text-[12px] text-ink-3">To keep only recent backups, add a “Delete files” step for D:\Backups\*.zip older than N days.</p>
        </div>
      );
    case "unzip":
      return (
        <div className="space-y-3">
          <Field label="Archive">
            <PathInput value={action.archive} onChange={(archive) => set({ archive })} filters={[{ name: "Zip archives", extensions: ["zip"] }]} />
          </Field>
          <Field label="Extract into folder" hint="Created if it doesn't exist.">
            <PathInput kind="folder" value={action.destination} onChange={(destination) => set({ destination })} />
          </Field>
          <Checkbox checked={action.overwrite} onChange={(overwrite) => set({ overwrite })}>
            Replace files that already exist (otherwise they're skipped)
          </Checkbox>
        </div>
      );
    case "showApp":
    case "useControl":
    case "mouse":
    case "keyboard": {
      const need = action.type === "showApp" ? "apps" : "input";
      return (
        <div className="space-y-3">
          <DesktopFields action={action} onChange={onChange} />
          {perms && !perms[need] && <Warning>“{PERMISSION_LABEL[need]}” is turned off in Settings → Permissions. This step will be blocked.</Warning>}
          <p className="text-[12px] text-ink-3">Works while you're signed in and the PC is unlocked. Apps running as administrator can't be controlled.</p>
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
  {
    type: "controlExists",
    label: "A button or text is on screen",
    make: () => ({ type: "controlExists", window: { process: "", title: "" }, control: { id: "", name: "", kind: "" } }),
  },
  { type: "compare", label: "A value matches…", make: () => ({ type: "compare", left: "{{prev.status}}", op: "equals", right: "200" }) },
];

export function ConditionEditor({ condition, onChange }: { condition: Condition | null; onChange: (c: Condition | null) => void }) {
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <Switch checked={!!condition} label="Only run this step if…" onChange={(on) => onChange(on ? { ...CHECKS[0].make(), negate: false } : null)} />
        <span className="text-[13px] font-medium">Only run this step if…</span>
      </div>
      {condition && <ConditionFields condition={condition} onChange={onChange} />}
    </div>
  );
}

/** Polarity, check type and the check's own fields. */
export function ConditionFields({ condition, onChange }: { condition: Condition; onChange: (c: Condition) => void }) {
  return (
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
          {condition.type === "controlExists" && (
            <div className="space-y-3">
              <PickButton onPick={(t) => checkPick(t) && onChange({ ...condition, window: t.window, control: t.control })}>Pick on screen</PickButton>
              <WindowFields window={condition.window} onChange={(window) => onChange({ ...condition, window })} />
              <ControlFields control={condition.control} onChange={(control) => onChange({ ...condition, control })} pictures />
            </div>
          )}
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
  );
}

/** For an If block: one click to branch on the answer of an earlier "Ask me" step. */
function AnswerShortcuts({ earlier, onPick }: { earlier: Step[]; onPick: (c: Condition) => void }) {
  const asks = earlier.map((s, i) => ({ s, n: i + 1 })).filter(({ s }) => s.action.type === "ask" && !s.action.input);
  if (!asks.length) return null;
  return (
    <div className="space-y-1.5">
      {asks.map(({ s, n }) =>
        s.action.type === "ask" ? (
          <div key={s.id} className="flex flex-wrap items-center gap-1.5 text-[12.5px]">
            <span className="text-ink-2">Answer to step {n} is</span>
            {s.action.choices.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => onPick({ type: "compare", left: `{{step${n}.output}}`, op: "equals", right: c, negate: false })}
                className="rounded-md border border-line bg-panel px-2 py-0.5 font-medium hover:border-signal"
              >
                {c}
              </button>
            ))}
          </div>
        ) : null,
      )}
    </div>
  );
}

function AskFields({ action, onChange }: { action: Extract<Action, { type: "ask" }>; onChange: (a: Action) => void }) {
  const set = (patch: Partial<typeof action>) => onChange({ ...action, ...patch });
  const setChoice = (i: number, v: string) => {
    const choices = action.choices.map((c, j) => (j === i ? v : c));
    set({ choices, defaultAnswer: action.defaultAnswer === action.choices[i] ? v : action.defaultAnswer });
  };
  const timeoutText = action.timeoutSecs ? humanWait(action.timeoutSecs) : "";
  return (
    <div className="space-y-3">
      <Field label="Question">
        <Input value={action.title} onChange={(e) => set({ title: e.target.value })} placeholder="Shut down the PC now?" />
      </Field>
      <Field label="Details" hint={`Optional. ${VARIABLES_HINT}`}>
        <TextArea rows={2} value={action.message} onChange={(e) => set({ message: e.target.value })} />
      </Field>
      <Field label="Answer with">
        <Select value={action.input ? "text" : "buttons"} onChange={(e) => set({ input: e.target.value === "text", defaultAnswer: "" })}>
          <option value="buttons">Buttons to choose from</option>
          <option value="text">A text box</option>
        </Select>
      </Field>
      {!action.input && (
        <div className="space-y-1.5">
          <div className="text-[12.5px] font-medium text-ink-2">Buttons</div>
          {action.choices.map((c, i) => (
            <div key={i} className="flex items-center gap-1.5">
              <Input value={c} maxLength={40} onChange={(e) => setChoice(i, e.target.value)} aria-label={`Button ${i + 1}`} />
              <IconButton
                label={`Remove button ${i + 1}`}
                disabled={action.choices.length <= 1}
                onClick={() => set({ choices: action.choices.filter((_, j) => j !== i), defaultAnswer: action.defaultAnswer === c ? "" : action.defaultAnswer })}
              >
                <X className="size-4" />
              </IconButton>
            </div>
          ))}
          {action.choices.length < 5 && (
            <button type="button" onClick={() => set({ choices: [...action.choices, `Option ${action.choices.length + 1}`] })} className="inline-flex items-center gap-1 text-[12.5px] font-medium text-ink-2 hover:text-ink">
              <Plus className="size-3.5" /> Add a button
            </button>
          )}
        </div>
      )}
      <div className="grid grid-cols-[minmax(0,150px)_minmax(0,1fr)] gap-3">
        <Field label="Stop waiting after" hint="0 = wait for an answer">
          <NumberInput suffix="sec" min={0} max={86400} value={action.timeoutSecs} onChange={(timeoutSecs) => set({ timeoutSecs })} />
        </Field>
        <Field label="Then answer">
          {action.input ? (
            <Input value={action.defaultAnswer} onChange={(e) => set({ defaultAnswer: e.target.value })} placeholder="(leave empty to stop the run)" disabled={!action.timeoutSecs} />
          ) : (
            <Select value={action.defaultAnswer} onChange={(e) => set({ defaultAnswer: e.target.value })} disabled={!action.timeoutSecs}>
              <option value="">Nothing: stop the run</option>
              {action.choices.filter(Boolean).map((c) => (
                <option key={c} value={c}>
                  {c}
                </option>
              ))}
            </Select>
          )}
        </Field>
      </div>
      <p className="text-[12px] text-ink-3">
        The answer is this step’s result: use it in an “If / otherwise” step or as {"{{stepN.output}}"}.
        {action.timeoutSecs > 0 && (action.defaultAnswer ? ` If nobody answers within ${timeoutText}, “${action.defaultAnswer}” is used.` : ` If nobody answers within ${timeoutText}, the run stops.`)}
        {" "}Closing the question without answering stops the run.
      </p>
    </div>
  );
}

function humanWait(s: number): string {
  if (s < 60) return `${s} seconds`;
  if (s % 60 === 0 && s < 3600) return `${s / 60} minute${s === 60 ? "" : "s"}`;
  if (s % 3600 === 0) return `${s / 3600} hour${s === 3600 ? "" : "s"}`;
  return `${Math.round(s / 6) / 10} minutes`;
}

function ForEachFields({ action, onChange }: { action: Extract<Action, { type: "forEach" }>; onChange: (a: Action) => void }) {
  const src = action.source;
  const setSource = (source: LoopSource) => onChange({ ...action, source });
  return (
    <div className="space-y-3">
      <Field label="Repeat for each">
        <Select
          value={src.kind}
          onChange={(e) =>
            setSource(e.target.value === "files" ? { kind: "files", folder: "", pattern: "", recursive: false, includeFolders: false } : { kind: "lines", text: "{{prev.output}}" })
          }
        >
          <option value="files">File in a folder</option>
          <option value="lines">Line of text (e.g. an earlier step's output)</option>
        </Select>
      </Field>
      {src.kind === "files" ? (
        <>
          <Field label="Folder" hint={VARIABLES_HINT}>
            <PathInput kind="folder" value={src.folder} onChange={(folder) => setSource({ ...src, folder })} />
          </Field>
          <Field label="Only files named" hint="Optional. Separate patterns with ; e.g. *.jpg;*.png">
            <Input mono value={src.pattern} onChange={(e) => setSource({ ...src, pattern: e.target.value })} placeholder="*.pdf" />
          </Field>
          <div className="space-y-2">
            <Checkbox checked={src.recursive} onChange={(recursive) => setSource({ ...src, recursive })}>
              Include subfolders
            </Checkbox>
            <Checkbox checked={src.includeFolders} onChange={(includeFolders) => setSource({ ...src, includeFolders })}>
              Also repeat for folders, not just files
            </Checkbox>
          </div>
        </>
      ) : (
        <Field label="Text" hint="Each non-empty line becomes one item.">
          <TextArea mono rows={3} value={src.text} onChange={(e) => setSource({ ...src, text: e.target.value })} />
        </Field>
      )}
      <Field label="Safety limit" className="w-44" hint="The step refuses to start above this many items.">
        <NumberInput min={1} max={100000} suffix="items" value={action.maxItems} onChange={(maxItems) => onChange({ ...action, maxItems })} />
      </Field>
      <div className="rounded-lg bg-sunken px-3.5 py-2.5 text-[12.5px] text-ink-2">
        Inside the loop, use <code className="code">{"{{item}}"}</code> (full path or line), <code className="code">{"{{itemName}}"}</code>,{" "}
        <code className="code">{"{{itemStem}}"}</code> (name without extension) and <code className="code">{"{{itemIndex}}"}</code>. Files are listed once, before the
        first repeat, so moving them inside the loop is safe.
      </div>
    </div>
  );
}

/** Clickable list of earlier steps' results, copied as {{stepN.…}} on click. */
function EarlierResults({ step, index, steps, inLoop }: { step: Step; index: number; steps: Step[]; inLoop: boolean }) {
  if (index <= 0 && !inLoop) return null;
  const isShell = step.action.type === "runCommand";
  const copy = (text: string) => {
    navigator.clipboard?.writeText(text);
    toast.success(`Copied ${text}`);
  };
  return (
    <details className="group rounded-lg bg-sunken px-3.5 py-2.5">
      <summary className="cursor-pointer text-[12.5px] font-semibold text-ink-2 select-none">Use results from earlier steps</summary>
      <div className="mt-2 space-y-1.5">
        {inLoop && (
          <div className="flex flex-wrap items-center gap-1.5 text-[12px]">
            <span className="w-28 truncate text-ink-2">Current item</span>
            {["{{item}}", "{{itemName}}", "{{itemStem}}", "{{itemIndex}}"].map((v) => (
              <button key={v} type="button" onClick={() => copy(v)} className="code rounded bg-panel px-1.5 py-0.5 text-[11.5px] text-ink hover:text-signal-text" title="Copy">
                {v}
              </button>
            ))}
          </div>
        )}
        {steps.slice(0, Math.max(index, 0)).map((s, i) => {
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
  steps = [],
  forFailure,
}: {
  step: Step;
  onChange: (s: Step) => void;
  currentTaskId?: string;
  /** The whole workflow (the step may be nested inside a block). */
  steps?: Step[];
  /** One of the "If it fails" steps: numbered results belong to the task's own steps. */
  forFailure?: boolean;
}) {
  const meta = actionMeta(step.action);
  const index = topLevelIndex(steps, step.id);
  const inLoop = insideLoop(steps, step.id);
  return (
    <div className="space-y-5">
      <Field label="Step name" hint="Optional. Shown in logs instead of the action description.">
        <Input value={step.name} onChange={(e) => onChange({ ...step, name: e.target.value })} placeholder={meta.label} />
      </Field>
      <ActionFields action={step.action} onChange={(action) => onChange({ ...step, action })} currentTaskId={currentTaskId} earlier={forFailure ? [] : steps.slice(0, Math.max(index, 0))} />
      {!forFailure && <EarlierResults step={step} index={index} steps={steps} inLoop={inLoop} />}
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
