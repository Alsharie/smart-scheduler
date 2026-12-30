import { QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ErrorBoundary, installGlobalErrorLogging } from "./components/ErrorBoundary";
import { queryClient } from "./lib/queries";
import { LauncherWindow } from "./windows/Launcher";
import { PickerWindow } from "./windows/Picker";
import { PromptWindow } from "./windows/Prompt";
import { RecorderWindow } from "./windows/Recorder";

/** Every window loads the same page; the label says which view it is. */
export function start(label: string, inTauri: boolean) {
  if (inTauri) installGlobalErrorLogging();
  const root =
    label === "launcher" ? (
      <LauncherWindow />
    ) : label === "picker" ? (
      <PickerWindow />
    ) : label === "recorder" ? (
      <RecorderWindow />
    ) : label.startsWith("prompt-") ? (
      <PromptWindow id={label.slice("prompt-".length)} />
    ) : (
      <App />
    );
  if (label !== "main") document.documentElement.classList.add("popup-window");

  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <ErrorBoundary scope="window">
        <QueryClientProvider client={queryClient}>{root}</QueryClientProvider>
      </ErrorBoundary>
    </React.StrictMode>,
  );
}
