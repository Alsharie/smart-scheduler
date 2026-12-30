import { CircleDot } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { api, errorText } from "../lib/api";
import { stepFor } from "../lib/catalog";
import type { LeftOut, Step } from "../lib/types";
import { Button, Modal } from "./ui";

const LEFT_OUT: Record<LeftOut, string> = {
  passwords: "Typing in password fields wasn't recorded. Add a step for it yourself if you need one.",
  drags: "Dragging with the mouse can't be recorded.",
  keys: "Some special keys can't be recorded.",
  tooMany: "The recording stopped at 200 steps.",
};

/** Turns the user's own clicks and typing into steps. */
export function RecordButton({ onRecorded }: { onRecorded: (steps: Step[]) => void }) {
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const record = async () => {
    setBusy(true);
    try {
      const r = await api.recordSteps();
      if (!r) return;
      if (r.actions.length) {
        onRecorded(r.actions.map(stepFor));
        toast.success(`Recorded ${r.actions.length} step(s). Check them before you save.`);
      } else toast.info("Nothing was recorded.");
      for (const what of r.leftOut) toast.warning(LEFT_OUT[what], { duration: 10_000 });
    } catch (e) {
      toast.error(errorText(e));
    } finally {
      setBusy(false);
      setAsking(false);
    }
  };
  return (
    <>
      <Button size="sm" icon={<CircleDot className="size-4" />} onClick={() => setAsking(true)}>
        Record my clicks
      </Button>
      <Modal
        open={asking}
        onClose={() => !busy && setAsking(false)}
        title="Record my clicks"
        width={500}
        footer={
          <>
            <Button variant="ghost" onClick={() => setAsking(false)} disabled={busy}>
              Cancel
            </Button>
            <Button variant="primary" icon={<CircleDot className="size-4" />} loading={busy} onClick={record}>
              Start recording
            </Button>
          </>
        }
      >
        <div className="space-y-3 text-[13.5px] text-ink-2">
          <p>This window hides. Do the task once as you normally would, then press Done in the small window at the top of the screen.</p>
          <p>Each button you click is recognised by itself, not by its place on the screen, so the steps keep working when the app moves.</p>
          <p>What you type becomes part of the task as plain text. Password fields are never recorded.</p>
        </div>
      </Modal>
    </>
  );
}
