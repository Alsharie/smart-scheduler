import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { useTheme } from "../App";
import { Button } from "../components/ui";
import { api } from "../lib/api";
import { describeAction } from "../lib/catalog";
import type { Action } from "../lib/types";
import { tr } from "../lib/i18n";

/** The small guide shown while recording (src-tauri/src/picker.rs). Clicks on it aren't recorded. */
export function RecorderWindow() {
  useTheme();
  const [progress, setProgress] = useState<{ count: number; last: Action | null }>({ count: 0, last: null });
  useEffect(() => {
    const unlisten = listen<typeof progress>("recorder-progress", (e) => setProgress(e.payload));
    return () => {
      unlisten.then((f) => f());
    };
  }, []);
  return (
    <div className="flex h-full items-center gap-4 bg-panel px-5 text-ink">
      <span className="pulse size-3 shrink-0 rounded-full bg-bad" aria-hidden />
      <div className="min-w-0 flex-1" aria-live="polite">
        <div className="text-[14px] font-semibold">{progress.count ? tr("Recording: {0} step(s)", progress.count) : tr("Recording: do the task now")}</div>
        <div className="mt-0.5 line-clamp-2 text-[12.5px] [overflow-wrap:anywhere] text-ink-2">
          {progress.last ? describeAction(progress.last, []) : tr("Passwords are never recorded.")}
        </div>
      </div>
      <Button variant="ghost" onClick={() => api.finishRecording(false)}>
        {tr("Cancel")}
      </Button>
      <Button variant="primary" onClick={() => api.finishRecording(true)}>
        {tr("Done")}
      </Button>
    </div>
  );
}
