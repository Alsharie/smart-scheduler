// Helpers for step lists that contain blocks (If / otherwise, For each) with
// their own nested step lists.
import type { Action, Step } from "./types";

export interface Lane {
  key: "thenSteps" | "elseSteps" | "steps";
  label: string;
}

/** The nested step lists ("lanes") of a block action. */
export function lanesOf(a: Action): Lane[] {
  if (a.type === "if") {
    return [
      { key: "thenSteps", label: "Then" },
      { key: "elseSteps", label: "Otherwise" },
    ];
  }
  if (a.type === "forEach") return [{ key: "steps", label: "For each item" }];
  return [];
}

export function laneSteps(a: Action, key: Lane["key"]): Step[] {
  return ((a as unknown as Record<string, Step[]>)[key] ?? []) as Step[];
}

export function withLane(a: Action, key: Lane["key"], steps: Step[]): Action {
  return { ...a, [key]: steps } as Action;
}

/**
 * Where a lane's numbering starts. The two branches of an If never both run, so
 * Otherwise continues after Then (2.1, 2.2 | 2.3) and every number is unique.
 * Matches the step labels in the engine's validation messages.
 */
export function laneStart(a: Action, key: Lane["key"]): number {
  return key === "elseSteps" && a.type === "if" ? a.thenSteps.length : 0;
}

/** Find a step anywhere in the tree. */
export function findStep(steps: Step[], id: string | null): Step | null {
  if (!id) return null;
  for (const s of steps) {
    if (s.id === id) return s;
    for (const lane of lanesOf(s.action)) {
      const hit = findStep(laneSteps(s.action, lane.key), id);
      if (hit) return hit;
    }
  }
  return null;
}

/** Replace the step with the same id anywhere in the tree. */
export function replaceStep(steps: Step[], next: Step): Step[] {
  return steps.map((s) => {
    if (s.id === next.id) return next;
    const lanes = lanesOf(s.action);
    if (!lanes.length) return s;
    let action = s.action;
    for (const lane of lanes) action = withLane(action, lane.key, replaceStep(laneSteps(action, lane.key), next));
    return { ...s, action };
  });
}

/** Index of the top-level step that is or contains `id` (-1 if absent). */
export function topLevelIndex(steps: Step[], id: string): number {
  return steps.findIndex((s) => s.id === id || findStep(lanesOf(s.action).flatMap((l) => laneSteps(s.action, l.key)), id) !== null);
}

/** Whether `id` sits inside a For each block (so {{item}} is available). */
export function insideLoop(steps: Step[], id: string, inLoop = false): boolean {
  for (const s of steps) {
    if (s.id === id) return inLoop;
    for (const lane of lanesOf(s.action)) {
      const children = laneSteps(s.action, lane.key);
      if (findStep(children, id)) return insideLoop(children, id, inLoop || s.action.type === "forEach");
    }
  }
  return false;
}

/** Fresh ids for a copied step and everything inside it. */
export function cloneStep(s: Step): Step {
  const copy: Step = { ...structuredClone(s), id: crypto.randomUUID() };
  for (const lane of lanesOf(copy.action)) {
    copy.action = withLane(copy.action, lane.key, laneSteps(copy.action, lane.key).map(cloneStep));
  }
  return copy;
}

/** Number of steps including those inside blocks. */
export function countSteps(steps: Step[]): number {
  return steps.reduce((n, s) => n + 1 + lanesOf(s.action).reduce((m, l) => m + countSteps(laneSteps(s.action, l.key)), 0), 0);
}

/** Every step in the tree, depth first. */
export function allSteps(steps: Step[]): Step[] {
  return steps.flatMap((s) => [s, ...lanesOf(s.action).flatMap((l) => allSteps(laneSteps(s.action, l.key)))]);
}

/**
 * What the approval covers: actions, conditions and flags, but not ids or step
 * names (matches `canonical_steps` in crates/scheduler-core/src/safety.rs).
 */
export function executableSignature(steps: Step[]): string {
  const canon = (list: Step[]): unknown[] =>
    list.map((s) => {
      let a: Action = s.action;
      for (const lane of lanesOf(a)) a = withLane(a, lane.key, canon(laneSteps(a, lane.key)) as Step[]);
      return { e: s.enabled, a, c: s.condition, k: s.continueOnError };
    });
  return JSON.stringify(canon(steps));
}

/** Names changed anywhere in the tree (names don't need approval but must be saved). */
export function namesSignature(steps: Step[]): string {
  return allSteps(steps)
    .map((s) => `${s.id}:${s.name}`)
    .join("|");
}
