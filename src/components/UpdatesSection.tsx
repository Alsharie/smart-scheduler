import { listen } from "@tauri-apps/api/event";
import { Download, RefreshCw } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { toast } from "sonner";
import { api, errorText } from "../lib/api";
import { relative } from "../lib/format";
import { keys, queryClient, useEngineStatus, useUpdate } from "../lib/queries";
import type { UpdateProgress } from "../lib/types";
import { Button, ConfirmDialog, SettingRow, Switch } from "./ui";

function mb(bytes: number) {
  return `${(bytes / 1_048_576).toFixed(1)} MB`;
}

/** Settings → Updates: current version, manual check, install with progress. */
export function UpdatesSection({
  autoCheck,
  onAutoCheck,
  wrap,
}: {
  autoCheck: boolean;
  onAutoCheck: (v: boolean) => void;
  wrap: (children: ReactNode) => ReactNode;
}) {
  const { data: info } = useUpdate();
  const { data: status } = useEngineStatus();
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [confirm, setConfirm] = useState(false);
  const running = status?.running.length ?? 0;
  const installing = !!info?.installing || progress !== null;

  useEffect(() => {
    const un = listen<UpdateProgress>("update-progress", (e) => setProgress(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const check = async () => {
    try {
      const result = await api.checkForUpdate();
      queryClient.setQueryData(keys.update, result);
      if (!result.available) toast.success("Smart Scheduler is up to date");
    } catch (e) {
      toast.error(errorText(e));
    }
  };

  const install = async () => {
    setConfirm(false);
    setProgress({ downloaded: 0, total: null });
    try {
      // On success the app closes and the installer starts the new version.
      await api.installUpdate();
    } catch (e) {
      setProgress(null);
      toast.error(errorText(e));
    }
  };

  const available = info?.available;
  const pct = progress?.total ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null;

  let statusLine: string;
  if (info?.checking) statusLine = "Checking…";
  else if (info?.error) statusLine = info.error;
  else if (available) statusLine = `Version ${available.version} is available.`;
  else if (info?.lastChecked) statusLine = `Up to date. Last checked ${relative(info.lastChecked)}.`;
  else statusLine = "Not checked yet.";

  return (
    <>
      {wrap(
        <>
          <SettingRow title={`Smart Scheduler ${info?.currentVersion ?? ""}`} description={statusLine}>
            <Button icon={<RefreshCw className="size-4" />} loading={info?.checking} disabled={installing} onClick={check}>
              Check now
            </Button>
          </SettingRow>
          {available && (
            <div className="py-4">
              <div className="flex items-start justify-between gap-4">
                <div className="min-w-0">
                  <p className="text-[14px] font-semibold">
                    Version {available.version}
                    {available.date && <span className="ml-2 font-normal text-ink-3">{available.date}</span>}
                  </p>
                  {available.notes && (
                    <p data-selectable className="mt-1.5 max-h-40 overflow-auto whitespace-pre-wrap text-[13px] text-ink-2">
                      {available.notes}
                    </p>
                  )}
                </div>
                <Button variant="primary" icon={<Download className="size-4" />} loading={installing} onClick={() => setConfirm(true)}>
                  Install and restart
                </Button>
              </div>
              {progress && (
                <div className="mt-3">
                  <div className="h-1.5 overflow-hidden rounded-full bg-sunken">
                    <div
                      className="h-full rounded-full bg-signal transition-[width]"
                      style={{ width: pct === null ? "30%" : `${pct}%` }}
                    />
                  </div>
                  <p className="mt-1.5 text-[12px] text-ink-3">
                    {pct === null
                      ? `Downloading… ${mb(progress.downloaded)}`
                      : pct < 100
                        ? `Downloading… ${mb(progress.downloaded)} of ${mb(progress.total!)}`
                        : "Verifying and starting the installer…"}
                  </p>
                </div>
              )}
            </div>
          )}
          <SettingRow title="Check for updates automatically" description="On startup and once a day. You choose when to install.">
            <Switch checked={autoCheck} label="Check for updates automatically" onChange={onAutoCheck} />
          </SettingRow>
        </>,
      )}
      <ConfirmDialog
        open={confirm}
        title={`Install version ${available?.version ?? ""}?`}
        confirmLabel="Install and restart"
        tone="primary"
        onClose={() => setConfirm(false)}
        onConfirm={install}
      >
        <p>
          Smart Scheduler downloads the update, checks its signature, then closes and installs it. It starts again on its
          own in a few seconds.
        </p>
        {running > 0 && (
          <p className="mt-3 font-medium text-bad">
            {running} automation{running === 1 ? " is" : "s are"} running now and will be stopped.
          </p>
        )}
      </ConfirmDialog>
    </>
  );
}
