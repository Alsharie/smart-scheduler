import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, FileText, FolderOpen, KeyRound, Plus, Trash2, Upload, X } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { toast } from "sonner";
import { DaysOffEditor } from "../components/DaysOff";
import { showSkipped } from "../components/ImportReport";
import { Page, PageHeader } from "../components/PageHeader";
import { UpdatesSection } from "../components/UpdatesSection";
import { Button, ConfirmDialog, IconButton, Input, Modal, NumberInput, Panel, Segmented, Select, SettingRow, Switch } from "../components/ui";
import { api, errorText } from "../lib/api";
import { keys, queryClient, useAppInfo, useSaveSettings, useSecrets, useSettings } from "../lib/queries";
import type { Language, Permissions, Settings } from "../lib/types";
import { LANGUAGES, tr } from "../lib/i18n";

const FILE_FILTER = [{ name: "Smart Scheduler", extensions: ["json"] }];

/** Shared by the Tasks page Import button. */
export async function importTasksFlow() {
  const path = await open({ multiple: false, filters: FILE_FILTER });
  if (typeof path !== "string") return;
  try {
    const report = await api.importTasks(path);
    queryClient.invalidateQueries({ queryKey: keys.tasks });
    if (report.count) toast.success(tr("Imported {0} task(s). They're off until you review and approve them.", report.count));
    else if (!report.skipped.length) toast.info(tr("This file has no tasks in it."));
    showSkipped(tr("Some tasks weren't imported"), report);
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
  { key: "apps", title: tr("Open and close applications"), description: tr("Launch programs, documents and shortcuts; close running programs.") },
  { key: "commands", title: tr("Run commands"), description: tr("PowerShell and Command Prompt commands.") },
  { key: "scripts", title: tr("Run scripts"), description: tr(".ps1, .bat, .py, .js and .sh files.") },
  { key: "files", title: tr("Create, copy, move and rename files"), description: tr("File and folder changes outside protected system locations.") },
  { key: "delete", title: tr("Delete files"), description: tr("Goes to the Recycle Bin unless a step says otherwise. System folders are always protected.") },
  { key: "system", title: tr("Power, sound, display and network"), description: tr("Prebuilt actions such as shut down, lock, volume, theme, wallpaper and Wi-Fi.") },
  { key: "network", title: tr("Send web requests"), description: tr("Call APIs and webhooks. Saved secrets can be used in headers with {{secret:NAME}}.") },
  { key: "input", title: tr("Control the mouse, keyboard and other apps"), description: tr("Click, type, and press buttons in other programs, as you would yourself.") },
  { key: "services", title: tr("Control system services"), description: tr("Start or stop services on the approved list below. Windows asks for administrator approval.") },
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
      toast.success(tr("Exported {0} task(s)", await api.exportTasks(path)));
    } catch (e) {
      toast.error(errorText(e));
    }
  };
  const backup = async () => {
    const stamp = new Date().toISOString().slice(0, 10);
    const path = await save({ defaultPath: `smart-scheduler-backup-${stamp}.json`, filters: FILE_FILTER });
    if (!path) return;
    try {
      toast.success(tr("Backed up {0} task(s) and your settings", await api.backup(path)));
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
      toast.success(tr("Restored {0} task(s). Review and approve them to run.", report.count));
      showSkipped(tr("Some tasks weren't restored"), report);
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setConfirmRestore(null);
    }
  };

  return (
    <Page>
      <PageHeader title={tr("Settings")} description={tr("Changes are saved as you make them.")} />
      <div className="divide-y divide-line px-8">
        <Section title={tr("General")}>
          <SettingRow title={tr("Appearance")}>
            <Segmented
              label={tr("Theme")}
              value={s.theme}
              onChange={(theme) => update({ theme })}
              options={[
                { value: "system", label: tr("System") },
                { value: "light", label: tr("Light") },
                { value: "dark", label: tr("Dark") },
              ]}
            />
          </SettingRow>
          <SettingRow title={tr("Language")}>
            <Select
              className="w-36"
              aria-label={tr("Language")}
              value={s.language}
              onChange={(e) => update({ language: e.target.value as Language })}
            >
              {LANGUAGES.map(([code, name]) => (
                <option key={code} value={code}>
                  {name}
                </option>
              ))}
            </Select>
          </SettingRow>
          <SettingRow title={tr("Start with Windows")} description={tr("Needed for schedules to keep working after a restart. Starts quietly in the tray.")}>
            <Switch checked={s.launchAtLogin} label={tr("Start with Windows")} onChange={(launchAtLogin) => update({ launchAtLogin })} />
          </SettingRow>
          <SettingRow title={tr("Start in the tray")} description={tr("When starting with Windows, don't open this window.")}>
            <Switch checked={s.startMinimized} label={tr("Start in the tray")} onChange={(startMinimized) => update({ startMinimized })} />
          </SettingRow>
          <SettingRow title={tr("Keep running when the window is closed")} description={tr("Closing the window hides it; automations keep running. Quit from the tray icon.")}>
            <Switch checked={s.closeToTray} label={tr("Keep running when closed")} onChange={(closeToTray) => update({ closeToTray })} />
          </SettingRow>
        </Section>

        <Section title={tr("Notifications")}>
          <SettingRow title={tr("When a run fails")} description={tr("Also when only some of its steps fail.")}>
            <Switch checked={s.notifyOnFailure} label={tr("Notify when a run fails")} onChange={(notifyOnFailure) => update({ notifyOnFailure })} />
          </SettingRow>
          <SettingRow title={tr("When a run succeeds")} description={tr("Can get noisy for frequent tasks.")}>
            <Switch checked={s.notifyOnSuccess} label={tr("Notify when a run succeeds")} onChange={(notifyOnSuccess) => update({ notifyOnSuccess })} />
          </SettingRow>
        </Section>

        <Section title={tr("My days off")} description={tr("Holidays and vacations. Tasks set to “Skip my days off” don't run on them.")}>
          <div className="py-3.5">
            <DaysOffEditor value={s.daysOff} onChange={(daysOff) => update({ daysOff })} />
          </div>
        </Section>

        <Section title={tr("Defaults for new tasks")}>
          <SettingRow title={tr("Retry a failing step")}>
            <div className="flex items-center gap-2">
              <NumberInput className="w-24" min={0} max={10} suffix="×" aria-label={tr("How often to retry")} value={s.defaultRetryCount} onChange={(defaultRetryCount) => update({ defaultRetryCount })} />
              <span className="text-[13px] text-ink-2">{tr("every")}</span>
              <NumberInput className="w-28" min={1} suffix={tr("sec")} aria-label={tr("Seconds between retries")} value={s.defaultRetryDelaySecs} onChange={(defaultRetryDelaySecs) => update({ defaultRetryDelaySecs })} />
            </div>
          </SettingRow>
          <SettingRow title={tr("Run missed schedules")} description={tr("Catch up once after the computer was off or asleep.")}>
            <Switch checked={s.defaultRunMissed} label={tr("Run missed schedules")} onChange={(defaultRunMissed) => update({ defaultRunMissed })} />
          </SettingRow>
        </Section>

        <Section title={tr("Safety and permissions")} description={tr("What automations are allowed to do. A blocked step fails with a message pointing here.")}>
          {PERMISSIONS.map((p) => (
            <SettingRow key={p.key} title={p.title} description={p.description}>
              <Switch checked={s.permissions[p.key]} label={p.title} onChange={(v) => setPerm({ [p.key]: v })} />
            </SettingRow>
          ))}
          <div className="py-3.5">
            <div className="text-[13.5px] font-medium">{tr("Approved services")}</div>
            <p className="mt-0.5 text-[12.5px] text-ink-2">{tr("Only these services can be started or stopped. Use the service name (e.g. Spooler), not its display name.")}</p>
            <div className="mt-3 flex flex-wrap gap-2">
              {s.permissions.approvedServices.map((name) => (
                <span key={name} className="inline-flex items-center gap-1 rounded-md bg-sunken py-1 pe-1 ps-2.5 font-mono text-[12px]">
                  {name}
                  <IconButton label={tr("Remove {0}", name)} className="size-6" onClick={() => setPerm({ approvedServices: s.permissions.approvedServices.filter((x) => x !== name) })}>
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
                <Input mono className="h-8 w-44 py-1" placeholder={tr("Service name")} aria-label={tr("Service name")} value={newService} onChange={(e) => setNewService(e.target.value)} />
                <Button size="sm" type="submit" icon={<Plus className="size-3.5" />}>
                  {tr("Add")}
                </Button>
              </form>
            </div>
          </div>
          <SettingRow title={tr("Allow PowerShell scripts")} description={tr("Run .ps1 files even if this PC's execution policy blocks scripts. Applies only to scripts started by Smart Scheduler.")}>
            <Switch checked={s.permissions.powershellBypass} label={tr("Allow PowerShell scripts")} onChange={(powershellBypass) => setPerm({ powershellBypass })} />
          </SettingRow>
          <HotkeyRow
            title={tr("Emergency stop shortcut")}
            description={tr("Works system-wide: cancels every running automation and pauses all schedules. Leave empty to turn off.")}
            placeholder="CommandOrControl+Alt+Shift+X"
            value={s.emergencyHotkey}
            onSave={(emergencyHotkey) => update({ emergencyHotkey })}
          />
          <HotkeyRow
            title={tr("Quick launcher shortcut")}
            description={tr("Opens a search box from anywhere: type a task or action name and press Enter to run it. Leave empty to turn off.")}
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
            <Section title={tr("Updates")} description={tr("New versions come from the official release page and are checked against Smart Scheduler's signing key before installing.")}>
              {children}
            </Section>
          )}
        />

        <Section title={tr("Data")} description={info ? tr("Stored in {0}", info.dataDir) : undefined}>
          <SettingRow title={tr("Keep history for")} description={tr("Older runs and logs are removed automatically. 0 keeps everything.")}>
            <NumberInput className="w-32" suffix={tr("days")} aria-label={tr("Days to keep history")} value={s.logRetentionDays} onChange={(logRetentionDays) => update({ logRetentionDays })} />
          </SettingRow>
          <SettingRow title={tr("Export and import tasks")} description={tr("Move tasks to another PC. Imported tasks arrive turned off and need your approval.")}>
            <div className="flex gap-2">
              <Button icon={<Download className="size-4" />} onClick={exportAll}>
                {tr("Export all")}
              </Button>
              <Button icon={<Upload className="size-4" />} onClick={importTasksFlow}>
                {tr("Import")}
              </Button>
            </div>
          </SettingRow>
          <SettingRow title={tr("Backup and restore")} description={tr("A backup holds all tasks and settings. Restoring replaces your current tasks.")}>
            <div className="flex gap-2">
              <Button onClick={backup}>{tr("Back up")}</Button>
              <Button onClick={pickRestore}>{tr("Restore")}</Button>
            </div>
          </SettingRow>
          <SettingRow title={tr("Clear execution history")}>
            <Button variant="danger" icon={<Trash2 className="size-4" />} onClick={() => setConfirmClear(true)}>
              {tr("Clear history")}
            </Button>
          </SettingRow>
          <SettingRow title={tr("Data folder")} description={info ? tr("Version {0}", info.version) : undefined}>
            <Button icon={<FolderOpen className="size-4" />} onClick={() => api.openDataFolder().catch((e) => toast.error(errorText(e)))}>
              {tr("Open folder")}
            </Button>
          </SettingRow>
          <SettingRow title={tr("Log files")} description={tr("Include these when reporting a problem.")}>
            <Button icon={<FileText className="size-4" />} onClick={() => api.openLogFolder().catch((e) => toast.error(errorText(e)))}>
              {tr("Open folder")}
            </Button>
          </SettingRow>
        </Section>
      </div>

      <ConfirmDialog
        open={confirmClear}
        title={tr("Clear execution history?")}
        confirmLabel={tr("Clear history")}
        onClose={() => setConfirmClear(false)}
        onConfirm={async () => {
          await api.clearHistory().catch((e) => toast.error(errorText(e)));
          queryClient.invalidateQueries();
          setConfirmClear(false);
          toast.success(tr("History cleared"));
        }}
      >
        {tr("All finished runs, their logs and the activity feed are deleted. Tasks are not affected.")}
      </ConfirmDialog>
      <ConfirmDialog
        open={!!confirmRestore}
        title={tr("Restore from backup?")}
        confirmLabel={tr("Replace my tasks")}
        onClose={() => setConfirmRestore(null)}
        onConfirm={restore}
      >
        {tr("Your current tasks are replaced by the ones in the backup, and your settings are restored. Restored tasks need your approval before they run. The tasks you have now can still be brought back from “Recently deleted” for 30 days.")}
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
          {tr("Save")}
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
      toast.success(tr("Saved secret {0}", name.trim().toUpperCase()));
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
    <Section title={tr("Secrets")} description={tr("Passwords and API keys for your commands and scripts, kept in Windows Credential Manager, never in task files or logs.")}>
      <div className="py-3.5">
        {names.length === 0 ? (
          <p className="text-[13px] text-ink-2">{tr("No secrets saved.")}</p>
        ) : (
          <ul className="space-y-1.5">
            {names.map((n) => (
              <li key={n} className="flex items-center gap-3">
                <KeyRound className="size-4 text-ink-3" />
                <code className="code flex-1">{n}</code>
                <span className="code text-[12px] text-ink-3">{tr("$env:SECRET_{0}", n)}</span>
                <IconButton
                  label={tr("Delete {0}", n)}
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
          {tr("Add secret")}
        </Button>
      </div>
      <Modal
        open={adding}
        onClose={() => setAdding(false)}
        title={tr("Add secret")}
        width={460}
        footer={
          <>
            <Button variant="ghost" onClick={() => setAdding(false)}>
              {tr("Cancel")}
            </Button>
            <Button variant="primary" loading={busy} disabled={!name.trim() || !value} onClick={add}>
              {tr("Save secret")}
            </Button>
          </>
        }
      >
        <div className="space-y-3">
          <label className="block text-[12.5px] font-semibold text-ink-2">
            {tr("Name")}
            <Input mono className="mt-1.5" value={name} onChange={(e) => setName(e.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_"))} placeholder="API_TOKEN" />
          </label>
          <label className="block text-[12.5px] font-semibold text-ink-2">
            {tr("Value")}
            <Input type="password" className="mt-1.5" value={value} onChange={(e) => setValue(e.target.value)} autoComplete="off" />
          </label>
          <p className="text-[12px] text-ink-3">{tr("Commands and scripts can read it as the environment variable SECRET_{0}. It is hidden from run output.", name || "NAME")}</p>
        </div>
      </Modal>
    </Section>
  );
}
