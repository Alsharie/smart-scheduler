import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { type QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { expect, test } from "vitest";
import type { Task } from "../lib/types";

/** Refetches everything and waits until the page has it: queries tell the page a moment later. */
const refetch = (client: QueryClient) =>
  act(async () => {
    await client.invalidateQueries();
    await new Promise((r) => setTimeout(r, 50));
  });

/** Opens the whole app on sample data at this address. */
async function open(path: string) {
  const { installMockBackend } = await import("../dev/mockBackend");
  installMockBackend();
  location.hash = `#${path}`;
  const { default: App } = await import("../App");
  const { queryClient } = await import("../lib/queries");
  render(
    <QueryClientProvider client={queryClient}>
      <App />
    </QueryClientProvider>,
  );
  return {
    user: userEvent.setup(),
    /** The task runs, and the app refetches everything as it does after a run. */
    runs: async (id: string) => {
      await invoke("run_task_now", { id });
      await refetch(queryClient);
    },
    refetch: () => refetch(queryClient),
  };
}

const saved = (id: string) => invoke<Task>("get_task", { id });

test("a run doesn't wipe what is being edited in the task editor", async () => {
  const { user, runs } = await open("/tasks/t1/edit");
  const name = await screen.findByDisplayValue("Start my workday");
  await user.clear(name);
  await user.type(name, "My morning");
  await runs("t1");
  expect(screen.getByDisplayValue("My morning")).toBeTruthy();
  expect(screen.queryByText(/changed somewhere else/)).toBeNull();
});

test("a run doesn't wipe what is being edited in the workflow builder", async () => {
  const { user, runs } = await open("/workflows/t1?step=s4");
  const message = await screen.findByDisplayValue("Have a good one.");
  await user.clear(message);
  await user.type(message, "Good morning");
  await runs("t1");
  expect(screen.getByDisplayValue("Good morning")).toBeTruthy();
  expect(screen.getByText("Unsaved changes")).toBeTruthy();
});

test("a change made elsewhere is pointed out, not silently overwritten", async () => {
  const { user, refetch } = await open("/tasks/t1/edit");
  await user.type(await screen.findByDisplayValue("Start my workday"), "!");
  await invoke("set_task_enabled", { id: "t1", enabled: false });
  await refetch();
  await user.click(await screen.findByRole("button", { name: "Discard mine and load it" }));
  expect(await screen.findByDisplayValue("Start my workday")).toBeTruthy();
});

test.each([
  ["/tasks/t1/edit", "Start my workday"],
  ["/workflows/t1?step=s4", "Have a good one."],
])("leaving %s with unsaved changes asks first", async (path, field) => {
  const { user } = await open(path);
  await user.type(await screen.findByDisplayValue(field), "!");
  await user.click(screen.getByRole("link", { name: /history/i }));
  await user.click(await screen.findByRole("button", { name: "Keep editing" }));
  expect(screen.getByDisplayValue(`${field}!`)).toBeTruthy();

  await user.click(screen.getByRole("link", { name: /history/i }));
  await user.click(await screen.findByRole("button", { name: "Discard changes" }));
  expect(await screen.findByRole("heading", { name: "Execution history" })).toBeTruthy();
});

test("leaving without changes, or after saving, doesn't ask", async () => {
  const { user } = await open("/tasks/t1/edit");
  const name = await screen.findByDisplayValue("Start my workday");
  await user.click(screen.getByRole("link", { name: /history/i }));
  await screen.findByRole("heading", { name: "Execution history" });
  expect(screen.queryByText("Leave without saving?")).toBeNull();
  expect(name.isConnected).toBe(false);

  await user.click(screen.getByRole("link", { name: /^Scheduled tasks/ }));
  await user.click(await screen.findByText("Start my workday"));
  await user.type(await screen.findByDisplayValue("Start my workday"), "!");
  await user.click(screen.getByRole("button", { name: /^Save/ }));
  await waitFor(async () => expect((await saved("t1")).name).toBe("Start my workday!"));
  expect(screen.queryByText("Leave without saving?")).toBeNull();
});

test("changing the steps for a failure asks for approval and shows them", async () => {
  const { user } = await open("/workflows/t2");
  await user.click(await screen.findByText(/The backup failed/));
  const title = await screen.findByDisplayValue("The backup failed");
  await user.clear(title);
  await user.type(title, "Backup problem");
  await user.click(screen.getByRole("button", { name: /^Save/ }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText("If it fails, it also runs")).toBeTruthy();
  expect(within(dialog).getByText(/Backup problem/)).toBeTruthy();
  expect((await saved("t2")).onFailure![0].action).toMatchObject({ title: "The backup failed" });
});

test("recorded clicks are added after the existing steps", async () => {
  const { user } = await open("/workflows/t1");
  await user.click(await screen.findByRole("button", { name: "Record my clicks" }));
  await user.click(screen.getByRole("button", { name: "Start recording" }));
  expect(await screen.findByText(/Done for today/)).toBeTruthy();
  expect(await screen.findByText(/password fields wasn't recorded/)).toBeTruthy();
  expect(screen.getByText("Unsaved changes")).toBeTruthy();
});

test("several tasks can be deleted at once and brought back", async () => {
  const { user } = await open("/tasks");
  await user.click(await screen.findByRole("checkbox", { name: "Select “Start my workday”" }));
  await user.click(screen.getByRole("checkbox", { name: "Select “Nightly backup”" }));
  await user.click(within(screen.getByRole("toolbar")).getByRole("button", { name: "Delete" }));
  await waitFor(() => expect(screen.queryByText("Nightly backup")).toBeNull());
  await user.click(await screen.findByRole("button", { name: "Undo" }));
  expect(await screen.findByText("Nightly backup")).toBeTruthy();
  expect(screen.getByText("Start my workday")).toBeTruthy();
});

test("tasks can be filtered by tag and sorted by name", async () => {
  const { user } = await open("/tasks");
  await user.click(await screen.findByRole("button", { name: "Home" }));
  await waitFor(() => expect(screen.queryByText("Start my workday")).toBeNull());
  expect(screen.getByText("Nightly backup")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Home" }));
  await user.selectOptions(screen.getByLabelText("Sort by"), "name");
  const names = screen.getAllByRole("checkbox", { name: /^Select “/ }).map((c) => c.getAttribute("aria-label")!);
  expect(names).toEqual([...names].sort((a, b) => a.localeCompare(b)));
});

test("a daily schedule can have several times, days off and an end", async () => {
  const { user } = await open("/tasks/t2/edit");
  await user.click(await screen.findByRole("button", { name: /When$/ }));
  await user.click(await screen.findByRole("button", { name: /Add a time/ }));
  await user.click(screen.getByRole("switch", { name: "Skip my days off" }));
  await user.type(screen.getByLabelText("Last day"), "2027-12-31");
  await user.click(screen.getByRole("button", { name: /^Save/ }));
  await waitFor(async () => {
    const t = await saved("t2");
    expect(t.triggers[0]).toMatchObject({ time: "23:00:00", moreTimes: ["00:00:00"] });
    expect(t.options).toMatchObject({ skipDaysOff: true, endsOn: "2027-12-31" });
  });
});
