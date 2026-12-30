import { type ReactNode, useEffect, useRef, useState } from "react";
import { useBlocker } from "react-router-dom";
import { ConfirmDialog } from "../components/ui";
import type { Task } from "./types";
import { tr } from "./i18n";

/** The parts of a task that people edit; the engine keeps the rest up to date. */
function editable(t: Task) {
  const { name, description, enabled, triggers, steps, options } = t;
  return { name, description, enabled, triggers, steps, onFailure: t.onFailure ?? [], options, tags: t.tags ?? [] };
}

const content = (t: Task) => JSON.stringify(editable(t));

/**
 * A copy of `saved` to edit. The saved task is refetched whenever something changes, for
 * example after each run, and that must never replace what the user has typed.
 */
export function useTaskDraft(saved: Task | null | undefined) {
  const [draft, setDraft] = useState<Task | null>(null);
  /** What the draft started from. */
  const [base, setBase] = useState<Task | null>(null);
  const dirty = !!draft && !!base && content(draft) !== content(base);

  const start = (t: Task) => {
    setBase(t);
    setDraft(structuredClone(t));
  };

  useEffect(() => {
    if (!saved) return;
    if (!draft || !dirty) start(saved);
    else setDraft({ ...saved, ...editable(draft) });
  }, [saved]);

  return {
    draft,
    setDraft,
    dirty,
    /** Begin again from this version, e.g. after saving or choosing a template. */
    start,
    /** Someone saved another version meanwhile (e.g. switched the task off elsewhere). */
    changedElsewhere: dirty && !!saved && !!base && content(saved) !== content(base),
  };
}

/** Asks before leaving the page while `dirty`. Call `allow` right before leaving on purpose. */
export function useLeaveGuard(dirty: boolean): { dialog: ReactNode; allow: () => void } {
  const allowed = useRef(false);
  const blocker = useBlocker(({ currentLocation, nextLocation }) => dirty && !allowed.current && currentLocation.pathname !== nextLocation.pathname);
  return {
    allow: () => {
      allowed.current = true;
    },
    dialog: (
      <ConfirmDialog open={blocker.state === "blocked"} title={tr("Leave without saving?")} confirmLabel={tr("Discard changes")} cancelLabel={tr("Keep editing")} onClose={() => blocker.reset?.()} onConfirm={() => blocker.proceed?.()}>
        {tr("Your changes to this task haven't been saved.")}
      </ConfirmDialog>
    ),
  };
}
