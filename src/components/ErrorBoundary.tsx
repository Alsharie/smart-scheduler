import { AlertTriangle, RotateCcw } from "lucide-react";
import { Component, type ErrorInfo, type ReactNode } from "react";
import { api } from "../lib/api";
import { Button } from "./ui";
import { tr } from "../lib/i18n";

type Props = {
  children: ReactNode;
  /** "page" keeps the sidebar usable and recovers when the route changes; "window" covers the whole window. */
  scope: "page" | "window";
  /** Changing this value clears the error (e.g. the current route). */
  resetKey?: string;
};

type State = { error: Error | null };

/**
 * Catches errors thrown while rendering, so one broken view shows a message
 * instead of a blank window. Errors are written to the app's log file.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    api.reportUiError(`Render error (${this.props.scope}): ${error.message}`, [error.stack, info.componentStack].filter(Boolean).join("\n"));
  }

  componentDidUpdate(prev: Props) {
    if (this.state.error && prev.resetKey !== this.props.resetKey) this.setState({ error: null });
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    const whole = this.props.scope === "window";
    return (
      <div className={whole ? "flex h-full items-center justify-center bg-surface p-6" : "px-8 py-16"}>
        <div className="mx-auto flex max-w-[52ch] flex-col items-center text-center">
          <AlertTriangle className="mb-3 size-7 text-bad" />
          <h2 className="text-[17px]">{whole ? tr("Smart Scheduler hit a problem") : tr("This page hit a problem")}</h2>
          <p className="mt-1.5 text-[13.5px] text-ink-2">
            {tr("Your tasks are safe and automations keep running in the background. The error was written to the log file{0}.", whole ? "" : tr("; other pages still work"))}
          </p>
          <pre
            data-selectable
            className="mt-4 max-h-32 w-full overflow-auto rounded-md border border-line bg-sunken px-3 py-2 text-start font-mono text-[11.5px] text-ink-2"
          >
            {error.message || String(error)}
          </pre>
          <div className="mt-4 flex gap-2">
            <Button
              variant="primary"
              icon={<RotateCcw className="size-4" />}
              onClick={() => (whole ? location.reload() : this.setState({ error: null }))}
            >
              {whole ? tr("Reload") : tr("Try again")}
            </Button>
            <Button onClick={() => api.openLogFolder().catch(() => {})}>{tr("Open log folder")}</Button>
          </div>
        </div>
      </div>
    );
  }
}

/** Errors outside React rendering (event handlers, promises) go to the log too. */
export function installGlobalErrorLogging() {
  window.addEventListener("error", (e) => {
    api.reportUiError(`Uncaught error: ${e.message}`, e.error instanceof Error ? e.error.stack : `${e.filename}:${e.lineno}`);
  });
  window.addEventListener("unhandledrejection", (e) => {
    const r = e.reason;
    api.reportUiError(`Unhandled promise rejection: ${r instanceof Error ? r.message : String(r)}`, r instanceof Error ? r.stack : undefined);
  });
}
