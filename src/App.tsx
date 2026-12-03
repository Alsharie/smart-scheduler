import { listen } from "@tauri-apps/api/event";
import { useEffect } from "react";
import { HashRouter, Route, Routes, useLocation, useNavigate } from "react-router-dom";
import { Toaster } from "sonner";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Sidebar } from "./components/Sidebar";
import { useEngineEvents, useSettings } from "./lib/queries";
import { ActionLibrary } from "./pages/ActionLibrary";
import { Dashboard } from "./pages/Dashboard";
import { History } from "./pages/History";
import { SettingsPage } from "./pages/Settings";
import { TaskEditor } from "./pages/TaskEditor";
import { Tasks } from "./pages/Tasks";
import { Triggers } from "./pages/Triggers";
import { WorkflowBuilder } from "./pages/WorkflowBuilder";

export function useTheme() {
  const { data } = useSettings();
  const pref = data?.theme ?? "system";
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = pref === "dark" || (pref === "system" && mq.matches);
      document.documentElement.dataset.theme = dark ? "dark" : "light";
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [pref]);
}

/** The launcher asks the main window to open a page ("navigate" event). */
function NavigateListener() {
  const navigate = useNavigate();
  useEffect(() => {
    const un = listen<string>("navigate", (e) => navigate(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, [navigate]);
  return null;
}

/** A page that fails to render shows an error in place; the sidebar keeps working and navigating away recovers. */
function PageRoutes() {
  const { pathname } = useLocation();
  return (
    <ErrorBoundary scope="page" resetKey={pathname}>
      <Routes>
        <Route path="/" element={<Dashboard />} />
        <Route path="/tasks" element={<Tasks />} />
        <Route path="/create" element={<TaskEditor />} />
        <Route path="/tasks/:id/edit" element={<TaskEditor />} />
        <Route path="/actions" element={<ActionLibrary />} />
        <Route path="/workflows" element={<WorkflowBuilder />} />
        <Route path="/workflows/:id" element={<WorkflowBuilder />} />
        <Route path="/triggers" element={<Triggers />} />
        <Route path="/history" element={<History />} />
        <Route path="/settings" element={<SettingsPage />} />
      </Routes>
    </ErrorBoundary>
  );
}

export default function App() {
  useEngineEvents();
  useTheme();
  return (
    <HashRouter>
      <NavigateListener />
      <div className="flex h-full">
        <Sidebar />
        <main className="min-w-0 flex-1 overflow-y-auto bg-surface">
          <PageRoutes />
        </main>
      </div>
      <Toaster
        position="bottom-right"
        toastOptions={{
          style: { background: "var(--panel)", color: "var(--ink)", border: "1px solid var(--line)", fontFamily: "var(--font-sans)" },
        }}
      />
    </HashRouter>
  );
}
