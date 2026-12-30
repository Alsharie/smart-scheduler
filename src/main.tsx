import { QueryClientProvider } from "@tanstack/react-query";
import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "./App";
import { ErrorBoundary, installGlobalErrorLogging } from "./components/ErrorBoundary";
import { LauncherWindow } from "./windows/Launcher";
import { PickerWindow } from "./windows/Picker";
import { RecorderWindow } from "./windows/Recorder";
import { PromptWindow } from "./windows/Prompt";
import { queryClient } from "./lib/queries";
import "./styles.css";

// Desktop app: no browser context menu except in text fields.
document.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest("input, textarea, pre, [data-selectable]")) e.preventDefault();
});

const inTauri = "__TAURI_INTERNALS__" in window;
if (inTauri) installGlobalErrorLogging();
// Every window loads this page; the label says which view it is.
// In a plain browser (preview) use ?window=launcher or ?window=prompt-<id>.
const previewLabel = new URLSearchParams(location.search).get("window") ?? "main";

// Opened in a plain browser during development: use the sample-data preview backend.
if (import.meta.env.DEV && !inTauri) {
  const { installMockBackend } = await import("./dev/mockBackend");
  installMockBackend(previewLabel);
}

const label = inTauri ? getCurrentWindow().label : previewLabel;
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
