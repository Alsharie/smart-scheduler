import { useSyncExternalStore } from "react";
import type { ImportReport } from "../lib/types";
import { Button, Modal } from "./ui";
import { tr } from "../lib/i18n";

let current: { title: string; report: ImportReport } | null = null;
const listeners = new Set<() => void>();

function set(next: typeof current) {
  current = next;
  listeners.forEach((l) => l());
}

/** Says which tasks of a file weren't taken over, and why. */
export function showSkipped(title: string, report: ImportReport) {
  if (report.skipped.length) set({ title, report });
}

export function ImportReportDialog() {
  const shown = useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => current,
  );
  const close = () => set(null);
  return (
    <Modal open={!!shown} onClose={close} title={shown?.title ?? ""} width={600} footer={<Button onClick={close}>{tr("Close")}</Button>}>
      {shown && (
        <div className="space-y-3 text-[13.5px]">
          <p className="text-ink-2">{tr("These {0} task(s) in the file couldn't be used. The others are fine.", shown.report.skipped.length)}</p>
          <ul className="divide-y divide-line rounded-lg border border-line" data-selectable>
            {shown.report.skipped.map((s, i) => (
              <li key={i} className="px-4 py-2.5">
                <div className="font-semibold">{s.name || tr("Task without a name")}</div>
                <div className="text-[12.5px] [overflow-wrap:anywhere] text-ink-2">{s.reason}</div>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Modal>
  );
}
