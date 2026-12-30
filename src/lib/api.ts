import { invoke } from "@tauri-apps/api/core";
import type {
  Action,
  ActivityEvent,
  AppInfo,
  DeletedTask,
  EngineStatus,
  ImportReport,
  MonitorStatus,
  PickedTarget,
  PromptRequest,
  Recording,
  Run,
  RunFilter,
  RunLog,
  Settings,
  UpdateInfo,
  Stats,
  Task,
  TaskOptions,
  Trigger,
} from "./types";

/** Typed wrappers over the Rust commands in src-tauri/src/commands.rs. */
export const api = {
  listTasks: () => invoke<Task[]>("list_tasks"),
  getTask: (id: string) => invoke<Task | null>("get_task", { id }),
  saveTask: (task: Task, approve: boolean) => invoke<Task>("save_task", { task, approve }),
  approveTask: (id: string) => invoke<Task>("approve_task", { id }),
  deleteTask: (id: string) => invoke<void>("delete_task", { id }),
  undeleteTask: (id: string) => invoke<Task>("undelete_task", { id }),
  listDeletedTasks: () => invoke<DeletedTask[]>("list_deleted_tasks"),
  /** Removes a deleted task for good. */
  purgeTask: (id: string) => invoke<void>("purge_task", { id }),
  setTaskTag: (id: string, tag: string, on: boolean) => invoke<void>("set_task_tag", { id, tag, on }),
  setTaskEnabled: (id: string, enabled: boolean) => invoke<void>("set_task_enabled", { id, enabled }),
  duplicateTask: (id: string) => invoke<Task>("duplicate_task", { id }),
  runTaskNow: (id: string) => invoke<number | null>("run_task_now", { id }),
  runQuickAction: (action: Action) => invoke<number | null>("run_quick_action", { action }),
  cancelRun: (runId: number) => invoke<boolean>("cancel_run", { runId }),
  emergencyStop: () => invoke<number>("emergency_stop"),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),
  engineStatus: () => invoke<EngineStatus>("engine_status"),
  monitorStatus: () => invoke<MonitorStatus[]>("monitor_status"),
  listRuns: (filter: RunFilter) => invoke<{ runs: Run[]; total: number }>("list_runs", { filter }),
  getRun: (runId: number) => invoke<Run | null>("get_run", { runId }),
  runLogs: (runId: number) => invoke<RunLog[]>("run_logs", { runId }),
  listEvents: (limit = 50) => invoke<ActivityEvent[]>("list_events", { limit }),
  getStats: () => invoke<Stats>("get_stats"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  previewSchedule: (triggers: Trigger[], options: TaskOptions, count = 5) => invoke<string[]>("preview_schedule", { triggers, options, count }),
  describeAction: (action: Action) => invoke<string>("describe_action", { action }),
  validateTask: (task: Task) => invoke<string | null>("validate_task", { task }),
  listProcesses: () => invoke<string[]>("list_processes"),
  exportTasks: (path: string, ids?: string[]) => invoke<number>("export_tasks", { path, ids: ids ?? null }),
  importTasks: (path: string) => invoke<ImportReport>("import_tasks", { path }),
  backup: (path: string) => invoke<number>("backup", { path }),
  restore: (path: string) => invoke<ImportReport>("restore", { path }),
  exportHistory: (path: string, filter: RunFilter) => invoke<void>("export_history", { path, filter }),
  clearHistory: () => invoke<void>("clear_history"),
  listSecrets: () => invoke<string[]>("list_secrets"),
  setSecret: (name: string, value: string) => invoke<void>("set_secret", { name, value }),
  deleteSecret: (name: string) => invoke<void>("delete_secret", { name }),
  appInfo: () => invoke<AppInfo>("app_info"),
  openDataFolder: () => invoke<void>("open_data_folder"),
  openLogFolder: () => invoke<void>("open_log_folder"),
  updateStatus: () => invoke<UpdateInfo>("update_status"),
  checkForUpdate: () => invoke<UpdateInfo>("check_for_update"),
  /** Downloads and installs; on Windows the app closes and the new version starts. */
  installUpdate: () => invoke<void>("install_update"),
  /** Writes a UI error to the app's log file. Never throws. */
  reportUiError: (message: string, detail?: string) =>
    invoke<void>("report_ui_error", { message, detail: detail ?? null }).catch(() => {}),
  getPrompt: (id: string) => invoke<PromptRequest | null>("get_prompt", { id }),
  /** `answer: null` dismisses the question. */
  answerPrompt: (id: string, answer: string | null) => invoke<boolean>("answer_prompt", { id, answer }),
  pendingPrompts: () => invoke<PromptRequest[]>("pending_prompts"),
  /** Lets the user point at something on the screen; null when cancelled. */
  pickTarget: () => invoke<PickedTarget | null>("pick_target"),
  /** Records the user's clicks and typing until they press Done; null when cancelled. */
  recordSteps: () => invoke<Recording | null>("record_steps"),
  finishRecording: (keep: boolean) => invoke<void>("finish_recording", { keep }),
  hideLauncher: () => invoke<void>("hide_launcher"),
  openMain: (route?: string) => invoke<void>("open_main", { route: route ?? null }),
};

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}
