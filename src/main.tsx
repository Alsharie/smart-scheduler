import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "./lib/api";
import { loadLanguage } from "./lib/i18n";
import "./styles.css";

// Desktop app: no browser context menu except in text fields.
document.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest("input, textarea, pre, [data-selectable]")) e.preventDefault();
});

const inTauri = "__TAURI_INTERNALS__" in window;
// In a plain browser (preview) use ?window=launcher or ?window=prompt-<id>, and ?lang=ar.
const query = new URLSearchParams(location.search);
const previewLabel = query.get("window") ?? "main";

// Opened in a plain browser during development: use the sample-data preview backend.
if (import.meta.env.DEV && !inTauri) {
  const { installMockBackend } = await import("./dev/mockBackend");
  installMockBackend(previewLabel, query.get("lang") === "ar" ? "ar" : "en");
}

// The language first: the rest of the app uses it as soon as it loads.
try {
  await loadLanguage((await api.getSettings()).language);
} catch {
  // Unreachable settings or dictionary: start in English rather than not at all.
}
const { start } = await import("./start");
start(inTauri ? getCurrentWindow().label : previewLabel, inTauri);
