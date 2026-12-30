import clsx from "clsx";
import { Plus, Radar } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { Page, PageHeader } from "../components/PageHeader";
import { Button, Empty, Panel } from "../components/ui";
import { EVENT_TRIGGERS, TRIGGERS, describeTrigger } from "../lib/catalog";
import { relative } from "../lib/format";
import { useAppInfo, useMonitors, useSettings, useTasks } from "../lib/queries";
import type { TriggerType } from "../lib/types";
import { tr } from "../lib/i18n";

const KIND_TO_TYPE: Record<string, TriggerType> = {
  process: "processStarted",
  file: "fileChanged",
  system: "systemCondition",
  startup: "startup",
  logon: "logon",
  hotkey: "hotkey",
  network: "network",
  power: "power",
  drive: "drive",
  session: "session",
};

export function Triggers() {
  const navigate = useNavigate();
  const { data: monitors = [] } = useMonitors();
  const { data: tasks = [] } = useTasks();
  const { data: settings } = useSettings();
  const { data: info } = useAppInfo();
  const paused = settings?.paused;

  return (
    <Page>
      <PageHeader
        title={tr("Event triggers")}
        description={tr("Automations that start when something happens on this PC, not at a set time. Live status updates every few seconds.")}
        actions={
          <Button variant="primary" icon={<Plus className="size-4" />} onClick={() => navigate("/create")}>
            {tr("New event automation")}
          </Button>
        }
      />
      <div className="space-y-6 px-8">
        {paused && (
          <div className="rounded-[10px] border border-signal/50 bg-signal-soft px-4 py-3 text-[13.5px]">
            {tr("Automations are paused. Events are still detected, but nothing runs until you resume.")}
          </div>
        )}
        <Panel>
          {monitors.length === 0 ? (
            <Empty icon={<Radar className="size-8" />} title={tr("No event triggers yet")}>
              {tr("Add a trigger like “When an app starts” or “When files change in a folder” to any task.")}
            </Empty>
          ) : (
            <table className="w-full text-[13px]">
              <thead>
                <tr className="border-b border-line text-start text-[12px] text-ink-2">
                  <th className="py-2.5 ps-5 font-medium">{tr("Trigger")}</th>
                  <th className="py-2.5 font-medium">{tr("Task")}</th>
                  <th className="py-2.5 font-medium">{tr("Status")}</th>
                  <th className="py-2.5 pe-5 font-medium">{tr("Last fired")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-line">
                {monitors.map((m) => {
                  const Icon = TRIGGERS[KIND_TO_TYPE[m.kind] ?? "startup"].icon;
                  const task = tasks.find((t) => t.id === m.taskId);
                  const trigger = task?.triggers[m.triggerIndex];
                  return (
                    <tr key={`${m.taskId}-${m.triggerIndex}`} className="cursor-pointer hover:bg-sunken/60" onClick={() => navigate(`/tasks/${m.taskId}/edit`)}>
                      <td className="py-3 ps-5">
                        <div className="flex items-start gap-2.5">
                          <Icon className="mt-0.5 size-4 shrink-0 text-ink-2" />
                          <span className="font-medium">{trigger ? describeTrigger(trigger) : m.description}</span>
                        </div>
                      </td>
                      <td className="py-3 pe-4 text-ink-2">{m.taskName}</td>
                      <td className="py-3 pe-4">
                        <div className="flex items-center gap-2">
                          <span className={clsx("size-2 shrink-0 rounded-full", m.active ? "bg-ok" : "bg-ink-3")} />
                          <span>{!task?.enabled ? tr("Task is off") : m.active ? tr("Listening") : tr("Not listening")}</span>
                        </div>
                        {m.detail && <div className="mt-0.5 text-[12px] text-ink-3">{m.detail}</div>}
                      </td>
                      <td className="py-3 pe-5 text-ink-2">{relative(m.lastFiredAt)}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </Panel>

        <section>
          <h2 className="mb-3 text-[15px]">{tr("What can start an automation")}</h2>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
            {EVENT_TRIGGERS.map((t) => {
              const meta = TRIGGERS[t];
              const note = {
                hotkey: tr("A keyboard shortcut that works anywhere, even with this window closed."),
                network: tr("Joining or leaving a Wi-Fi network, or the internet going down and coming back."),
                power: tr("Charger plugged in or unplugged, or the battery running low."),
                drive: tr("A USB stick, external disk or memory card is plugged in or removed."),
                session: tr("You lock or unlock the screen, or the PC goes to sleep or wakes up."),
                startup: tr("Once per boot, when Smart Scheduler starts with Windows."),
                logon: tr("Each time you sign in to Windows."),
                processStarted: tr("Checks running programs every 2 seconds."),
                processStopped: tr("Checks running programs every 2 seconds."),
                fileChanged: tr("Uses Windows change notifications. Waits for copies to finish."),
                systemCondition: info?.idleSupported === false ? tr("CPU, memory and disk. Idle time isn't available here.") : tr("CPU, memory, free disk space or idle time, sustained for a while."),
              }[t as string];
              return (
                <div key={t} className="flex gap-3 rounded-[10px] border border-line bg-panel p-4">
                  <meta.icon className="mt-0.5 size-[18px] shrink-0 text-signal-text" strokeWidth={1.8} />
                  <div>
                    <div className="text-[13.5px] font-semibold">{meta.label}</div>
                    <p className="mt-0.5 text-[12.5px] text-ink-2">{note}</p>
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      </div>
    </Page>
  );
}
