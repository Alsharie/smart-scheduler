import { listen } from "@tauri-apps/api/event";
import { Download, RefreshCw } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { toast } from "sonner";
import { api, errorText } from "../lib/api";
import { relative } from "../lib/format";
import { keys, queryClient, useEngineStatus, useUpdate } from "../lib/queries";
import type { UpdateProgress } from "../lib/types";
import { Button, ConfirmDialog, SettingRow, Switch } from "./ui";
import { tr } from "../lib/i18n";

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
      if (!result.available) toast.success(tr("Smart Scheduler is up to date"));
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
  if (info?.checking) statusLine = tr("Checking…");
  else if (info?.error) statusLine = info.error;
  else if (available) statusLine = tr("Version {0} is available.", available.version);
  else if (info?.lastChecked) statusLine = tr("Up to date. Last checked {0}.", relative(info.lastChecked));
  else statusLine = tr("Not checked yet.");

  return (
    <>
      {wrap(
        <>
          <SettingRow title={tr("Smart Scheduler {0}", info?.currentVersion ?? "")} description={statusLine}>
            <Button icon={<RefreshCw className="size-4" />} loading={info?.checking} disabled={installing} onClick={check}>
              {tr("Check now")}
            </Button>
          </SettingRow>
          {available && (
            <div className="py-4">
              <div className="flex items-start justify-between gap-4">
                <div className="min-w-0">
                  <p className="text-[14px] font-semibold">
                    {tr("Version {0}", available.version)}
                    {available.date && <bdi className="ms-2 font-normal text-ink-3">{available.date}</bdi>}
                  </p>
                  {available.notes && (
                    <p data-selectable className="mt-1.5 max-h-40 overflow-auto whitespace-pre-wrap text-[13px] text-ink-2">
                      {available.notes}
                    </p>
                  )}
                </div>
                <Button variant="primary" icon={<Download className="size-4" />} loading={installing} onClick={() => setConfirm(true)}>
                  {tr("Install and restart")}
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
                      ? tr("Downloading… {0}", mb(progress.downloaded))
                      : pct < 100
                        ? tr("Downloading… {0} of {1}", mb(progress.downloaded), mb(progress.total!))
                        : tr("Verifying and starting the installer…")}
                  </p>
                </div>
              )}
            </div>
          )}
          <SettingRow title={tr("Check for updates automatically")} description={tr("On startup and once a day. You choose when to install.")}>
            <Switch checked={autoCheck} label={tr("Check for updates automatically")} onChange={onAutoCheck} />
          </SettingRow>
        </>,
      )}
      <ConfirmDialog
        open={confirm}
        title={tr("Install version {0}?", available?.version ?? "")}
        confirmLabel={tr("Install and restart")}
        tone="primary"
        onClose={() => setConfirm(false)}
        onConfirm={install}
      >
        <p>
          {tr("Smart Scheduler downloads the update, checks its signature, then closes and installs it. It starts again on its own in a few seconds.")}
        </p>
        {running > 0 && (
          <p className="mt-3 font-medium text-bad">
            {tr("{0} automation{1} running now and will be stopped.", running, running === 1 ? tr(" is") : tr("s are"))}
          </p>
        )}
      </ConfirmDialog>
    </>
  );
}
