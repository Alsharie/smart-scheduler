import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Outlet, RouterProvider, createHashRouter, useLocation, useNavigate, useParams } from "react-router-dom";
import { Toaster } from "sonner";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { ImportReportDialog } from "./components/ImportReport";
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
import { isRtl, language } from "./lib/i18n";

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
  // Texts are chosen as the page loads, so another language means loading it again.
  const chosen = data?.language;
  useEffect(() => {
    if (chosen && chosen !== language) location.reload();
  }, [chosen]);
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

/** A different task is a different editor, so nothing of the previous one is left behind. */
function EditTask() {
  const { id } = useParams();
  return <TaskEditor key={id} />;
}

function Workflows() {
  const { id } = useParams();
  return <WorkflowBuilder key={id ?? ""} />;
}

function Shell() {
  const { pathname } = useLocation();
  useEngineEvents();
  useTheme();
  return (
    <>
      <NavigateListener />
      <div className="flex h-full">
        <Sidebar />
        <main className="min-w-0 flex-1 overflow-y-auto bg-surface">
          {/* A page that fails to render shows an error in place; the sidebar keeps working and navigating away recovers. */}
          <ErrorBoundary scope="page" resetKey={pathname}>
            <Outlet />
          </ErrorBoundary>
        </main>
      </div>
      <ImportReportDialog />
      <Toaster
        position={isRtl() ? "bottom-left" : "bottom-right"}
        dir={isRtl() ? "rtl" : "ltr"}
        toastOptions={{
          style: { background: "var(--panel)", color: "var(--ink)", border: "1px solid var(--line)", fontFamily: "var(--font-sans)" },
        }}
      />
    </>
  );
}

export const createRouter = () =>
  createHashRouter([
    {
      element: <Shell />,
      children: [
        { path: "/", element: <Dashboard /> },
        { path: "/tasks", element: <Tasks /> },
        { path: "/create", element: <TaskEditor key="new" /> },
        { path: "/tasks/:id/edit", element: <EditTask /> },
        { path: "/actions", element: <ActionLibrary /> },
        { path: "/workflows", element: <Workflows /> },
        { path: "/workflows/:id", element: <Workflows /> },
        { path: "/triggers", element: <Triggers /> },
        { path: "/history", element: <History /> },
        { path: "/settings", element: <SettingsPage /> },
      ],
    },
  ]);

export default function App() {
  const [router] = useState(createRouter);
  return <RouterProvider router={router} />;
}
