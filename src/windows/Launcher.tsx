import { listen } from "@tauri-apps/api/event";
import clsx from "clsx";
import {
  CirclePlay,
  History as HistoryIcon,
  LayoutDashboard,
  type LucideIcon,
  OctagonX,
  Pause,
  Play,
  Plus,
  Search,
  ShieldAlert,
  Volume1,
  Workflow,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText } from "../lib/api";
import { describeTrigger } from "../lib/catalog";
import { queryClient, useEngineEvents, useSettings, useTasks } from "../lib/queries";
import { SYSTEM_OPS } from "../lib/systemActions";
import type { Action, Settings, SystemOpKind, Task } from "../lib/types";
import { useTheme } from "../App";
import { groupLabel, tr } from "../lib/i18n";

interface Item {
  id: string;
  group: "Tasks" | "Prebuilt actions" | "Smart Scheduler";
  title: string;
  subtitle: string;
  icon: LucideIcon;
  keywords?: string;
  /** Ask for a second Enter before running. */
  confirm?: boolean;
  tone?: "warn";
  run: () => Promise<string | null>;
}

/** Prebuilt actions that make sense without filling in anything first. */
const QUICK_OPS: SystemOpKind[] = (Object.keys(SYSTEM_OPS) as SystemOpKind[]).filter(
  (k) => !SYSTEM_OPS[k].configurable || ["keepAwake", "screenshot", "openFolder", "clearTempFiles"].includes(k),
);

function runAction(action: Action, label: string) {
  return async () => {
    await api.runQuickAction(action);
    return tr("Started: {0}", label);
  };
}

function buildItems(tasks: Task[], settings: Settings | undefined, query: string): Item[] {
  const items: Item[] = [];
  const byRecent = [...tasks].sort((a, b) => (b.lastRunAt ?? "").localeCompare(a.lastRunAt ?? ""));
  for (const t of byRecent) {
    const needsReview = !t.approved && t.steps.length > 0;
    items.push({
      id: `task:${t.id}`,
      group: "Tasks",
      title: t.name,
      subtitle: needsReview
        ? tr("Needs your approval first: opens the editor")
        : t.triggers.length
          ? `${t.enabled ? "" : tr("Off · ")}${describeTrigger(t.triggers[0])}${t.triggers.length > 1 ? ` (+${t.triggers.length - 1})` : ""}`
          : tr("Runs when you start it"),
      icon: needsReview ? ShieldAlert : Workflow,
      keywords: t.description,
      tone: needsReview ? "warn" : undefined,
      run: async () => {
        if (needsReview || t.steps.length === 0) {
          await api.openMain(`/tasks/${t.id}/edit`);
          return null;
        }
        await api.runTaskNow(t.id);
        return tr("Started “{0}”", t.name);
      },
    });
  }

  // "volume 40" → Set volume to 40%
  const vol = /^(?:set\s+)?vol(?:ume)?\s+(\d{1,3})\s*%?$/i.exec(query.trim());
  if (vol) {
    const percent = Math.min(100, Number(vol[1]));
    items.push({
      id: "volume",
      group: "Prebuilt actions",
      title: tr("Set volume to {0}%", percent),
      subtitle: "Sound & media",
      icon: Volume1,
      keywords: query,
      run: runAction({ type: "system", op: { kind: "setVolume", percent } }, `volume ${percent}%`),
    });
  }
  for (const k of QUICK_OPS) {
    const m = SYSTEM_OPS[k];
    const op = m.make();
    items.push({
      id: `op:${k}`,
      group: "Prebuilt actions",
      title: m.label,
      subtitle: m.hint,
      icon: m.icon,
      keywords: `${m.group} ${k}`,
      confirm: m.risk === "disruptive" || m.risk === "destructive",
      run: runAction({ type: "system", op }, m.label.toLowerCase()),
    });
  }
  for (const dark of [true, false]) {
    items.push({
      id: `theme:${dark}`,
      group: "Prebuilt actions",
      title: dark ? tr("Dark mode") : tr("Light mode"),
      subtitle: tr("Switch Windows and app theme"),
      icon: SYSTEM_OPS.setTheme.icon,
      keywords: "theme display",
      run: runAction({ type: "system", op: { kind: "setTheme", dark } }, dark ? "dark mode" : "light mode"),
    });
  }

  const paused = settings?.paused;
  items.push(
    {
      id: "app:open",
      group: "Smart Scheduler",
      title: tr("Open Smart Scheduler"),
      subtitle: tr("Dashboard"),
      icon: LayoutDashboard,
      keywords: "dashboard window show",
      run: async () => (await api.openMain("/"), null),
    },
    {
      id: "app:new",
      group: "Smart Scheduler",
      title: tr("New automation"),
      subtitle: tr("Create a task"),
      icon: Plus,
      keywords: "create task add",
      run: async () => (await api.openMain("/create"), null),
    },
    {
      id: "app:history",
      group: "Smart Scheduler",
      title: tr("Execution history"),
      subtitle: tr("Recent runs and logs"),
      icon: HistoryIcon,
      keywords: "logs runs",
      run: async () => (await api.openMain("/history"), null),
    },
    {
      id: "app:pause",
      group: "Smart Scheduler",
      title: paused ? tr("Resume automations") : tr("Pause all automations"),
      subtitle: paused ? tr("Automations are paused") : tr("Nothing runs until you resume"),
      icon: paused ? Play : Pause,
      run: async () => {
        await api.setPaused(!paused);
        return paused ? tr("Automations resumed") : tr("All automations paused");
      },
    },
    {
      id: "app:stop",
      group: "Smart Scheduler",
      title: tr("Emergency stop"),
      subtitle: tr("Cancel everything that's running and pause all schedules"),
      icon: OctagonX,
      confirm: true,
      tone: "warn",
      run: async () => {
        const n = await api.emergencyStop();
        return tr("Stopped {0} running automation(s)", n);
      },
    },
  );
  return items;
}

/** Higher is better; 0 = no match. Every word of the query must match. */
function score(item: Item, q: string): number {
  if (!q) return 1;
  const title = item.title.toLowerCase();
  const hay = `${title} ${item.subtitle.toLowerCase()} ${(item.keywords ?? "").toLowerCase()}`;
  let total = 0;
  for (const word of q.split(/\s+/).filter(Boolean)) {
    if (title.startsWith(word)) total += 4;
    else if (title.split(/[\s/·-]+/).some((w) => w.startsWith(word))) total += 3;
    else if (title.includes(word)) total += 2;
    else if (hay.includes(word)) total += 1;
    else return 0;
  }
  return total;
}

export function LauncherWindow() {
  useEngineEvents();
  useTheme();
  const { data: tasks = [] } = useTasks();
  const { data: settings } = useSettings();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [confirming, setConfirming] = useState<string | null>(null);
  const [status, setStatus] = useState<{ text: string; bad?: boolean } | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLDivElement>(null);

  const reset = () => {
    setQuery("");
    setActive(0);
    setConfirming(null);
    setStatus(null);
    input.current?.focus();
  };

  useEffect(() => {
    const un = listen("launcher-shown", () => {
      reset();
      queryClient.invalidateQueries();
    });
    return () => {
      un.then((f) => f());
    };
  }, []);

  const results = useMemo(() => {
    const q = query.trim().toLowerCase();
    const all = buildItems(tasks, settings, query);
    if (!q) return all.filter((i) => i.group !== "Prebuilt actions").slice(0, 40);
    return all
      .map((i) => ({ i, s: score(i, q) }))
      .filter((x) => x.s > 0)
      .sort((a, b) => b.s - a.s)
      .slice(0, 40)
      .map((x) => x.i);
  }, [tasks, settings, query]);

  useEffect(() => {
    setActive(0);
    setConfirming(null);
  }, [query]);

  useEffect(() => {
    list.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const hide = () => api.hideLauncher();

  const choose = async (item: Item | undefined) => {
    if (!item) return;
    if (item.confirm && confirming !== item.id) {
      setConfirming(item.id);
      return;
    }
    try {
      const msg = await item.run();
      if (msg) {
        setStatus({ text: msg });
        setTimeout(hide, 650);
      } else hide();
    } catch (e) {
      setStatus({ text: errorText(e), bad: true });
    }
  };

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (confirming) setConfirming(null);
      else if (query) setQuery("");
      else hide();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((a) => Math.min(results.length - 1, a + 1));
      setConfirming(null);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((a) => Math.max(0, a - 1));
      setConfirming(null);
    } else if (e.key === "Enter") {
      e.preventDefault();
      choose(results[active]);
    }
  };

  let lastGroup = "";
  return (
    <div className="flex h-full flex-col border border-line-strong bg-panel text-ink" onKeyDown={onKey}>
      <div className="flex items-center gap-3 border-b border-line px-4">
        <Search className="size-5 shrink-0 text-ink-3" />
        <input
          ref={input}
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={tr("Run a task or action…")}
          aria-label={tr("Search tasks and actions")}
          role="combobox"
          aria-expanded
          aria-controls="launcher-results"
          aria-activedescendant={results[active] ? `launcher-${active}` : undefined}
          className="h-14 min-w-0 flex-1 bg-transparent text-[17px] outline-none placeholder:text-ink-3"
        />
      </div>
      <div ref={list} id="launcher-results" role="listbox" className="min-h-0 flex-1 overflow-y-auto px-2 py-2">
        {results.length === 0 && <p className="px-3 py-8 text-center text-[13.5px] text-ink-2">{tr("Nothing matches “{0}”.", query)}</p>}
        {results.map((item, i) => {
          const header = item.group !== lastGroup ? item.group : null;
          lastGroup = item.group;
          const isActive = i === active;
          const isConfirming = confirming === item.id;
          return (
            <div key={item.id}>
              {header && <div className="px-3 pt-2 pb-1 text-[11.5px] font-semibold tracking-wide text-ink-3 uppercase">{groupLabel(header)}</div>}
              <div
                id={`launcher-${i}`}
                data-index={i}
                role="option"
                aria-selected={isActive}
                onMouseMove={() => i !== active && setActive(i)}
                onClick={() => choose(item)}
                className={clsx("flex cursor-default items-center gap-3 rounded-lg px-3 py-2", isActive ? "bg-signal-soft" : "")}
              >
                <item.icon className={clsx("size-[18px] shrink-0", item.tone === "warn" ? "text-signal-text" : "text-ink-2")} strokeWidth={1.8} />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[14px] font-medium">{item.title}</div>
                  <div className={clsx("truncate text-[12.5px]", isConfirming ? "font-medium text-signal-text" : "text-ink-2")}>
                    {isConfirming ? tr("Press Enter again to confirm, Esc to cancel") : item.subtitle}
                  </div>
                </div>
                {isActive && (
                  <span className="flex shrink-0 items-center gap-1 text-[12px] text-ink-3">
                    <CirclePlay className="size-3.5" />
                    {item.id.startsWith("app:") && !["app:pause", "app:stop"].includes(item.id) ? tr("Open") : tr("Run")}
                  </span>
                )}
              </div>
            </div>
          );
        })}
      </div>
      <div className={clsx("flex items-center justify-between border-t border-line px-4 py-2 text-[12px]", status?.bad ? "text-bad" : "text-ink-3")}>
        <span className="truncate">{status ? status.text : tr("↑ ↓ to move · Enter to run · Esc to close")}</span>
        {!status && <span>{tr("Type “volume 40” to set the volume")}</span>}
      </div>
    </div>
  );
}
