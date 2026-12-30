import { QueryClient, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { toast } from "sonner";
import { api, errorText } from "./api";
import type { RunFilter, Settings, Task, UpdateInfo } from "./types";
import { tr } from "./i18n";

export const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: 5_000, refetchOnWindowFocus: false, retry: 1 } },
});

export const keys = {
  tasks: ["tasks"] as const,
  deleted: ["tasks", "deleted"] as const,
  task: (id: string) => ["tasks", id] as const,
  runs: (f: RunFilter) => ["runs", f] as const,
  logs: (id: number) => ["runs", "logs", id] as const,
  events: ["events"] as const,
  stats: ["stats"] as const,
  status: ["status"] as const,
  monitors: ["monitors"] as const,
  settings: ["settings"] as const,
  secrets: ["secrets"] as const,
  info: ["info"] as const,
  update: ["update"] as const,
};

/** The engine emits "engine-changed" with what changed; refetch the affected data. */
export function useEngineEvents() {
  const qc = useQueryClient();
  useEffect(() => {
    let timer: number | undefined;
    const pending = new Set<string>();
    const flush = () => {
      for (const what of pending) {
        if (what === "tasks") {
          qc.invalidateQueries({ queryKey: keys.tasks });
          qc.invalidateQueries({ queryKey: keys.monitors });
          qc.invalidateQueries({ queryKey: keys.stats });
        }
        if (what === "runs") {
          qc.invalidateQueries({ queryKey: ["runs"] });
          qc.invalidateQueries({ queryKey: keys.stats });
          qc.invalidateQueries({ queryKey: keys.events });
        }
        if (what === "settings") qc.invalidateQueries({ queryKey: keys.settings });
        if (what === "engine" || what === "settings") {
          qc.invalidateQueries({ queryKey: keys.status });
          qc.invalidateQueries({ queryKey: keys.events });
        }
      }
      pending.clear();
      timer = undefined;
    };
    const unlisten = listen<string>("engine-changed", (e) => {
      pending.add(e.payload);
      // Coalesce bursts (each step of a run emits).
      if (timer === undefined) timer = window.setTimeout(flush, 150);
    });
    return () => {
      unlisten.then((f) => f());
      if (timer) window.clearTimeout(timer);
    };
  }, [qc]);
}

export const useTasks = () => useQuery({ queryKey: keys.tasks, queryFn: api.listTasks });
export const useTask = (id: string | undefined) =>
  useQuery({ queryKey: keys.task(id ?? ""), queryFn: () => api.getTask(id!), enabled: !!id });
export const useStats = () => useQuery({ queryKey: keys.stats, queryFn: api.getStats, refetchInterval: 60_000 });
export const useEngineStatus = () =>
  useQuery({ queryKey: keys.status, queryFn: api.engineStatus, refetchInterval: 10_000 });
export const useMonitors = () => useQuery({ queryKey: keys.monitors, queryFn: api.monitorStatus, refetchInterval: 3_000 });
export const useEvents = (limit = 30) =>
  useQuery({ queryKey: [...keys.events, limit], queryFn: () => api.listEvents(limit) });
export const useRuns = (filter: RunFilter) =>
  useQuery({ queryKey: keys.runs(filter), queryFn: () => api.listRuns(filter), placeholderData: (p) => p });
export const useRunLogs = (id: number | null) =>
  useQuery({ queryKey: keys.logs(id ?? 0), queryFn: () => api.runLogs(id!), enabled: id !== null });
export const useSettings = () => useQuery({ queryKey: keys.settings, queryFn: api.getSettings });
export const useSecrets = () => useQuery({ queryKey: keys.secrets, queryFn: api.listSecrets });
export const useAppInfo = () => useQuery({ queryKey: keys.info, queryFn: api.appInfo });

/** Update state from the desktop shell, kept current by its "update-status" events. */
export function useUpdate() {
  const qc = useQueryClient();
  useEffect(() => {
    const un = listen<UpdateInfo>("update-status", (e) => qc.setQueryData(keys.update, e.payload));
    return () => {
      un.then((f) => f());
    };
  }, [qc]);
  return useQuery({ queryKey: keys.update, queryFn: api.updateStatus, staleTime: Infinity });
}

function onError(e: unknown) {
  toast.error(errorText(e));
}

export function useTaskActions() {
  const qc = useQueryClient();
  const refresh = () => qc.invalidateQueries({ queryKey: keys.tasks });
  return {
    runNow: useMutation({
      mutationFn: (t: Task) => api.runTaskNow(t.id),
      onSuccess: (runId, t) =>
        runId === null
          ? toast.info(tr("“{0}” is already running", t.name))
          : toast.success(tr("Started “{0}”", t.name)),
      onError,
    }),
    setEnabled: useMutation({
      mutationFn: ({ id, enabled }: { id: string; enabled: boolean }) => api.setTaskEnabled(id, enabled),
      onSuccess: refresh,
      onError,
    }),
    remove: useMutation({
      mutationFn: async (list: Task[]) => {
        for (const t of list) await api.deleteTask(t.id);
      },
      onSuccess: (_, list) => {
        const undo = async () => {
          try {
            for (const t of list) await api.undeleteTask(t.id);
          } catch (e) {
            onError(e);
          }
          refresh();
        };
        toast.success(list.length === 1 ? tr("Deleted “{0}”", list[0].name) : tr("Deleted {0} tasks", list.length), { duration: 10_000, action: { label: tr("Undo"), onClick: undo } });
      },
      onSettled: refresh,
      onError,
    }),
    /** Do something to several tasks; one that fails doesn't stop the others. */
    each: useMutation({
      mutationFn: async ({ tasks, change }: { tasks: Task[]; change: (t: Task) => Promise<unknown>; done: string }) => {
        const failed: string[] = [];
        for (const t of tasks) await change(t).catch((e) => failed.push(`${t.name}: ${errorText(e)}`));
        return failed;
      },
      onSuccess: (failed, { done }) => {
        if (failed.length) toast.error(failed.join("\n"));
        else toast.success(done);
      },
      onSettled: refresh,
    }),
    duplicate: useMutation({
      mutationFn: (t: Task) => api.duplicateTask(t.id),
      onSuccess: (copy) => {
        refresh();
        toast.success(tr("Created “{0}” (disabled)", copy.name));
      },
      onError,
    }),
    approve: useMutation({
      mutationFn: (t: Task) => api.approveTask(t.id),
      onSuccess: (t) => {
        refresh();
        toast.success(tr("Approved “{0}”", t.name));
      },
      onError,
    }),
  };
}

export function useSaveSettings() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (s: Settings) => api.saveSettings(s),
    onSuccess: (s) => qc.setQueryData(keys.settings, s),
    onError,
  });
}

export function useEngineControls() {
  const qc = useQueryClient();
  return {
    setPaused: useMutation({
      mutationFn: (paused: boolean) => api.setPaused(paused),
      onSuccess: (_, paused) => {
        qc.invalidateQueries({ queryKey: keys.status });
        qc.invalidateQueries({ queryKey: keys.settings });
        toast(paused ? tr("All automations paused") : tr("Automations resumed"));
      },
      onError,
    }),
    emergencyStop: useMutation({
      mutationFn: api.emergencyStop,
      onSuccess: (n) => {
        qc.invalidateQueries({ queryKey: keys.status });
        toast.warning(tr("Emergency stop: {0} run(s) cancelled, all automations paused", n));
      },
      onError,
    }),
  };
}
