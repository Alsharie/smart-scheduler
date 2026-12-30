import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, FileText, FolderOpen, KeyRound, Plus, Trash2, Upload, X } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { toast } from "sonner";
import { DaysOffEditor } from "../components/DaysOff";
import { showSkipped } from "../components/ImportReport";
import { Page, PageHeader } from "../components/PageHeader";
import { UpdatesSection } from "../components/UpdatesSection";
import { Button, ConfirmDialog, IconButton, Input, Modal, NumberInput, Panel, Segmented, SettingRow, Switch } from "../components/ui";
import { api, errorText } from "../lib/api";
import { keys, queryClient, useAppInfo, useSaveSettings, useSecrets, useSettings } from "../lib/queries";
import type { Permissions, Settings } from "../lib/types";

const FILE_FILTER = [{ name: "Smart Scheduler", extensions: ["json"] }];

/** Shared by the Tasks page Import button. */
export async function importTasksFlow() {
  const path = await open({ multiple: false, filters: FILE_FILTER });
  if (typeof path !== "string") return;
  try {
    const report = await api.importTasks(path);
    queryClient.invalidateQueries({ queryKey: keys.tasks });
    if (report.count) toast.success(`Imported ${report.count} task(s). They're off until you review and approve them.`);
    else if (!report.skipped.length) toast.info("This file has no tasks in it.");
    showSkipped("Some tasks weren't imported", report);
  } catch (e) {
    toast.error(errorText(e));
  }
}

function Section({ title, description, children }: { title: string; description?: string; children: ReactNode }) {
  return (
    <section className="grid grid-cols-1 gap-4 py-7 lg:grid-cols-[260px_minmax(0,1fr)]">
      <div>
        <h2 className="text-[16px]">{title}</h2>
        {description && <p className="mt-1 text-[12.5px] text-ink-2">{description}</p>}
      </div>
      <Panel className="divide-y divide-line px-5 py-1">{children}</Panel>
    </section>
  );
}

const PERMISSIONS: { key: keyof Omit<Permissions, "approvedServices" | "powershellBypass">; title: string; description: string }[] = [
  { key: "apps", title: "Open and close applications", description: "Launch programs, documents and shortcuts; close running programs." },
  { key: "commands", title: "Run commands", description: "PowerShell and Command Prompt commands." },
  { key: "scripts", title: "Run scripts", description: ".ps1, .bat, .py, .js and .sh files." },
  { key: "files", title: "Create, copy, move and rename files", description: "File and folder changes outside protected system locations." },
  { key: "delete", title: "Delete files", description: "Goes to the Recycle Bin unless a step says otherwise. System folders are always protected." },
  { key: "system", title: "Power, sound, display and network", description: "Prebuilt actions such as shut down, lock, volume, theme, wallpaper and Wi-Fi." },
  { key: "network", title: "Send web requests", description: "Call APIs and webhooks. Saved secrets can be used in headers with {{secret:NAME}}." },
  { key: "input", title: "Control the mouse, keyboard and other apps", description: "Click, type, and press buttons in other programs, as you would yourself." },
  { key: "services", title: "Control system services", description: "Start or stop services on the approved list below. Windows asks for administrator approval." },
];

export function SettingsPage() {
  const { data: loaded } = useSettings();
  const { data: info } = useAppInfo();
  const saveSettings = useSaveSettings();
  const [s, setS] = useState<Settings | null>(null);
  const [newService, setNewService] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [confirmRestore, setConfirmRestore] = useState<string | null>(null);

  useEffect(() => {
    if (loaded) setS(loaded);
  }, [loaded]);
  if (!s) return null;

  /** Settings apply immediately, like OS preferences. */
  const update = (patch: Partial<Settings>) => {
    const next = { ...s, ...patch };
    setS(next);
    saveSettings.mutate(next, { onError: () => loaded && setS(loaded) });
  };
  const setPerm = (patch: Partial<Permissions>) => update({ permissions: { ...s.permissions, ...patch } });

  const exportAll = async () => {
    const path = await save({ defaultPath: "smart-scheduler-tasks.json", filters: FILE_FILTER });
    if (!path) return;
    try {
      toast.success(`Exported ${await api.exportTasks(path)} task(s)`);
    } catch (e) {
      toast.error(errorText(e));
    }
  };
  const backup = async () => {
    const stamp = new Date().toISOString().slice(0, 10);
    const path = await save({ defaultPath: `smart-scheduler-backup-${stamp}.json`, filters: FILE_FILTER });
    if (!path) return;
    try {
      toast.success(`Backed up ${await api.backup(path)} task(s) and your settings`);
    } catch (e) {
      toast.error(errorText(e));
    }
  };
  const pickRestore = async () => {
    const path = await open({ multiple: false, filters: FILE_FILTER });
    if (typeof path === "string") setConfirmRestore(path);
  };
  const restore = async () => {
    if (!confirmRestore) return;
    try {
      const report = await api.restore(confirmRestore);
      queryClient.invalidateQueries();
      toast.success(`Restored ${report.count} task(s). Review and approve them to run.`);
      showSkipped("Some tasks weren't restored", report);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setConfirmRestore(null);
    }
  };

  return (
    <Page>
      <PageHeader title="Settings" description="Changes are saved as you make them." />
      <div className="divide-y divide-line px-8">
        <Section title="General">
          <SettingRow title="Appearance">
            <Segmented
              label="Theme"
              value={s.theme}
              onChange={(theme) => update({ theme })}
              options={[
                { value: "system", label: "System" },
                { value: "light", label: "Light" },
                { value: "dark", label: "Dark" },
              ]}
            />
          </SettingRow>
          <SettingRow title="Start with Windows" description="Needed for schedules to keep working after a restart. Starts quietly in the tray.">
            <Switch checked={s.launchAtLogin} label="Start with Windows" onChange={(launchAtLogin) => update({ launchAtLogin })} />
          </SettingRow>
          <SettingRow title="Start in the tray" description="When starting with Windows, don't open this window.">
            <Switch checked={s.startMinimized} label="Start in the tray" onChange={(startMinimized) => update({ startMinimized })} />
          </SettingRow>
          <SettingRow title="Keep running when the window is closed" description="Closing the window hides it; automations keep running. Quit from the tray icon.">
            <Switch checked={s.closeToTray} label="Keep running when closed" onChange={(closeToTray) => update({ closeToTray })} />
          </SettingRow>
        </Section>

        <Section title="Notifications">
          <SettingRow title="When a run fails" description="Also when only some of its steps fail.">
            <Switch checked={s.notifyOnFailure} label="Notify when a run fails" onChange={(notifyOnFailure) => update({ notifyOnFailure })} />
          </SettingRow>
          <SettingRow title="When a run succeeds" description="Can get noisy for frequent tasks.">
            <Switch checked={s.notifyOnSuccess} label="Notify when a run succeeds" onChange={(notifyOnSuccess) => update({ notifyOnSuccess })} />
          </SettingRow>
        </Section>

        <Section title="My days off" description="Holidays and vacations. Tasks set to “Skip my days off” don't run on them.">
          <div className="py-3.5">
            <DaysOffEditor value={s.daysOff} onChange={(daysOff) => update({ daysOff })} />
          </div>
        </Section>

        <Section title="Defaults for new tasks">
          <SettingRow title="Retry a failing step">
            <div className="flex items-center gap-2">
              <NumberInput className="w-24" min={0} max={10} suffix="×" aria-label="How often to retry" value={s.defaultRetryCount} onChange={(defaultRetryCount) => update({ defaultRetryCount })} />
              <span className="text-[13px] text-ink-2">every</span>
              <NumberInput className="w-28" min={1} suffix="sec" aria-label="Seconds between retries" value={s.defaultRetryDelaySecs} onChange={(defaultRetryDelaySecs) => update({ defaultRetryDelaySecs })} />
            </div>
          </SettingRow>
          <SettingRow title="Run missed schedules" description="Catch up once after the computer was off or asleep.">
            <Switch checked={s.defaultRunMissed} label="Run missed schedules" onChange={(defaultRunMissed) => update({ defaultRunMissed })} />
          </SettingRow>
        </Section>

        <Section title="Safety and permissions" description="What automations are allowed to do. A blocked step fails with a message pointing here.">
          {PERMISSIONS.map((p) => (
            <SettingRow key={p.key} title={p.title} description={p.description}>
              <Switch checked={s.permissions[p.key]} label={p.title} onChange={(v) => setPerm({ [p.key]: v })} />
            </SettingRow>
          ))}
          <div className="py-3.5">
            <div className="text-[13.5px] font-medium">Approved services</div>
            <p className="mt-0.5 text-[12.5px] text-ink-2">Only these services can be started or stopped. Use the service name (e.g. Spooler), not its display name.</p>
            <div className="mt-3 flex flex-wrap gap-2">
              {s.permissions.approvedServices.map((name) => (
                <span key={name} className="inline-flex items-center gap-1 rounded-md bg-sunken py-1 pr-1 pl-2.5 font-mono text-[12px]">
                  {name}
                  <IconButton label={`Remove ${name}`} className="size-6" onClick={() => setPerm({ approvedServices: s.permissions.approvedServices.filter((x) => x !== name) })}>
                    <X className="size-3.5" />
                  </IconButton>
                </span>
              ))}
              <form
                className="flex gap-1.5"
                onSubmit={(e) => {
                  e.preventDefault();
                  const n = newService.trim();
                  if (!n) return;
                  setPerm({ approvedServices: [...s.permissions.approvedServices, n] });
                  setNewService("");
                }}
              >
                <Input mono className="h-8 w-44 py-1" placeholder="Service name" aria-label="Service name" value={newService} onChange={(e) => setNewService(e.target.value)} />
                <Button size="sm" type="submit" icon={<Plus className="size-3.5" />}>
                  Add
                </Button>
              </form>
            </div>
          </div>
          <SettingRow title="Allow PowerShell scripts" description="Run .ps1 files even if this PC's execution policy blocks scripts. Applies only to scripts started by Smart Scheduler.">
            <Switch checked={s.permissions.powershellBypass} label="Allow PowerShell scripts" onChange={(powershellBypass) => setPerm({ powershellBypass })} />
          </SettingRow>
          <HotkeyRow
            title="Emergency stop shortcut"
            description="Works system-wide: cancels every running automation and pauses all schedules. Leave empty to turn off."
            placeholder="CommandOrControl+Alt+Shift+X"
            value={s.emergencyHotkey}
            onSave={(emergencyHotkey) => update({ emergencyHotkey })}
          />
          <HotkeyRow
            title="Quick launcher shortcut"
            description="Opens a search box from anywhere: type a task or action name and press Enter to run it. Leave empty to turn off."
            placeholder="CommandOrControl+Alt+Space"
            value={s.launcherHotkey}
            onSave={(launcherHotkey) => update({ launcherHotkey })}
          />
        </Section>

        <Secrets />

        <UpdatesSection
          autoCheck={s.autoCheckUpdates}
          onAutoCheck={(autoCheckUpdates) => update({ autoCheckUpdates })}
          wrap={(children) => (
            <Section title="Updates" description="New versions come from the official release page and are checked against Smart Scheduler's signing key before installing.">
              {children}
            </Section>
          )}
        />

        <Section title="Data" description={info ? `Stored in ${info.dataDir}` : undefined}>
          <SettingRow title="Keep history for" description="Older runs and logs are removed automatically. 0 keeps everything.">
            <NumberInput className="w-32" suffix="days" aria-label="Days to keep history" value={s.logRetentionDays} onChange={(logRetentionDays) => update({ logRetentionDays })} />
          </SettingRow>
          <SettingRow title="Export and import tasks" description="Move tasks to another PC. Imported tasks arrive turned off and need your approval.">
            <div className="flex gap-2">
              <Button icon={<Download className="size-4" />} onClick={exportAll}>
                Export all
              </Button>
              <Button icon={<Upload className="size-4" />} onClick={importTasksFlow}>
                Import
              </Button>
            </div>
          </SettingRow>
          <SettingRow title="Backup and restore" description="A backup holds all tasks and settings. Restoring replaces your current tasks.">
            <div className="flex gap-2">
              <Button onClick={backup}>Back up</Button>
              <Button onClick={pickRestore}>Restore</Button>
            </div>
          </SettingRow>
          <SettingRow title="Clear execution history">
            <Button variant="danger" icon={<Trash2 className="size-4" />} onClick={() => setConfirmClear(true)}>
              Clear history
            </Button>
          </SettingRow>
          <SettingRow title="Data folder" description={info ? `Version ${info.version}` : undefined}>
            <Button icon={<FolderOpen className="size-4" />} onClick={() => api.openDataFolder().catch((e) => toast.error(errorText(e)))}>
              Open folder
            </Button>
          </SettingRow>
          <SettingRow title="Log files" description="Include these when reporting a problem.">
            <Button icon={<FileText className="size-4" />} onClick={() => api.openLogFolder().catch((e) => toast.error(errorText(e)))}>
              Open folder
            </Button>
          </SettingRow>
        </Section>
      </div>

      <ConfirmDialog
        open={confirmClear}
        title="Clear execution history?"
        confirmLabel="Clear history"
        onClose={() => setConfirmClear(false)}
        onConfirm={async () => {
          await api.clearHistory().catch((e) => toast.error(errorText(e)));
          queryClient.invalidateQueries();
          setConfirmClear(false);
          toast.success("History cleared");
        }}
      >
        All finished runs, their logs and the activity feed are deleted. Tasks are not affected.
      </ConfirmDialog>
      <ConfirmDialog
        open={!!confirmRestore}
        title="Restore from backup?"
        confirmLabel="Replace my tasks"
        onClose={() => setConfirmRestore(null)}
        onConfirm={restore}
      >
        Your current tasks are replaced by the ones in the backup, and your settings are restored. Restored tasks need your approval before they run. The
        tasks you have now can still be brought back from “Recently deleted” for 30 days.
      </ConfirmDialog>
    </Page>
  );
}

function HotkeyRow({
  title,
  description,
  placeholder,
  value,
  onSave,
}: {
  title: string;
  description: string;
  placeholder: string;
  value: string;
  onSave: (v: string) => void;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <SettingRow title={title} description={description}>
      <form
        className="flex gap-1.5"
        onSubmit={(e) => {
          e.preventDefault();
          onSave(draft.trim());
        }}
      >
        <Input mono className="w-64" value={draft} onChange={(e) => setDraft(e.target.value)} placeholder={placeholder} aria-label={title} />
        <Button type="submit" disabled={draft === value}>
          Save
        </Button>
      </form>
    </SettingRow>
  );
}

function Secrets() {
  const { data: names = [] } = useSecrets();
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [busy, setBusy] = useState(false);
  const refresh = () => queryClient.invalidateQueries({ queryKey: keys.secrets });

  const add = async () => {
    setBusy(true);
    try {
      await api.setSecret(name.trim().toUpperCase(), value);
      refresh();
      toast.success(`Saved secret ${name.trim().toUpperCase()}`);
      setAdding(false);
      setName("");
      setValue("");
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Section title="Secrets" description="Passwords and API keys for your commands and scripts, kept in Windows Credential Manager, never in task files or logs.">
      <div className="py-3.5">
        {names.length === 0 ? (
          <p className="text-[13px] text-ink-2">No secrets saved.</p>
        ) : (
          <ul className="space-y-1.5">
            {names.map((n) => (
              <li key={n} className="flex items-center gap-3">
                <KeyRound className="size-4 text-ink-3" />
                <code className="code flex-1">{n}</code>
                <span className="code text-[12px] text-ink-3">$env:SECRET_{n}</span>
                <IconButton
                  label={`Delete ${n}`}
                  tone="danger"
                  onClick={async () => {
                    await api.deleteSecret(n).catch((e) => toast.error(errorText(e)));
                    refresh();
                  }}
                >
                  <Trash2 className="size-4" />
                </IconButton>
              </li>
            ))}
          </ul>
        )}
        <Button className="mt-3" size="sm" icon={<Plus className="size-3.5" />} onClick={() => setAdding(true)}>
          Add secret
        </Button>
      </div>
      <Modal
        open={adding}
        onClose={() => setAdding(false)}
        title="Add secret"
        width={460}
        footer={
          <>
            <Button variant="ghost" onClick={() => setAdding(false)}>
              Cancel
            </Button>
            <Button variant="primary" loading={busy} disabled={!name.trim() || !value} onClick={add}>
              Save secret
            </Button>
          </>
        }
      >
        <div className="space-y-3">
          <label className="block text-[12.5px] font-semibold text-ink-2">
            Name
            <Input mono className="mt-1.5" value={name} onChange={(e) => setName(e.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"))} placeholder="API_TOKEN" />
          </label>
          <label className="block text-[12.5px] font-semibold text-ink-2">
            Value
            <Input type="password" className="mt-1.5" value={value} onChange={(e) => setValue(e.target.value)} autoComplete="off" />
          </label>
          <p className="text-[12px] text-ink-3">Commands and scripts can read it as the environment variable SECRET_{name || "NAME"}. It is hidden from run output.</p>
        </div>
      </Modal>
    </Section>
  );
}
