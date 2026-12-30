# Smart Scheduler

**Desktop automation for Windows.** Smart Scheduler runs real actions on your PC. A task
can start on a schedule, when something happens (a USB drive is plugged in, a file
appears, the PC wakes up), or from a keyboard shortcut. Workflows are built visually, every
run is recorded in detail, and safety rails stop anything from running before you've approved it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dashboard-dark.png">
  <img alt="Smart Scheduler dashboard: a timeline of today's runs, a running task, and activity statistics" src="docs/screenshots/dashboard.png">
</picture>

**[⬇ Download the latest version](../../releases/latest)** for Windows 10 and 11 (64-bit).

Built with **Tauri 2 + React + TypeScript** on a **Rust** engine with **SQLite** storage.
Windows today; macOS and Linux are planned ([what's left](#porting-to-macos-and-linux)).

- **Schedules and events.** Once, every N minutes, several times a day, every second week, the
  first Monday of the month, cron, at sign-in, with your days off skipped.
  Or react to hotkeys, Wi-Fi changes, the charger, USB drives, lock/sleep/wake, apps
  starting, folder changes and CPU/memory/disk/idle conditions.
- **Visual workflows.** Chain steps with conditions, retries, *If / otherwise*, *For each*,
  questions to the user, and results passed from one step to the next.
- **27 ready-made actions.** Lock, sleep, shut down with a countdown, set the volume, dark mode,
  empty the Recycle Bin, connect to Wi-Fi, take a screenshot. No scripting needed.
- **Controls other apps.** Bring an app back from the taskbar or tray, press its buttons, read
  its text, move the mouse, type. Point at the target on screen to choose it, or do the task
  once and let it be recorded as steps.
- **Safe by default.** A task runs only once you've approved its exact steps. Every kind
  of action has its own permission. System folders are protected. One Emergency stop
  halts everything.
- **Runs in the background.** It lives in the tray, starts with Windows, catches up on
  missed schedules, and keeps a full history of every run.
- **English and Arabic**, with a right-to-left layout (Settings → General → Language).

## Contents

- [A tour](#a-tour)
- [Install](#install) · [Getting started](#getting-started)
- [Triggers](#triggers) · [If a task fails](#if-a-task-fails)
- [Steps, web requests and variables](#steps-web-requests-and-variables)
- [Questions, branches and loops](#questions-branches-and-loops)
- [Controlling other apps](#controlling-other-apps)
- [Prebuilt actions](#prebuilt-actions)
- [Quick launcher](#quick-launcher)
- [Security model](#security-model)
- [Background operation and reliability](#background-operation-and-reliability)
- [Updates](#updates)
- [Limitations](#limitations)
- [Development](#development) · [Releases](#publishing-a-release) · [Architecture](#architecture) · [Porting](#porting-to-macos-and-linux)
- [Data and logs](#data-and-logs)

## A tour

*Screenshots use the built-in sample data.*

### Scheduled tasks

Everything the PC does on its own, with each task's trigger, last result and next run.
You can filter by on/off, *Needs approval*, *Failing* and your own tags, and sort the list.
Tasks can be run, edited, duplicated or exported from here, several at once if you select
them. A deleted task can be brought back for 30 days.

![Scheduled tasks list with filters, run status and next run times](docs/screenshots/tasks.png)

### Workflow builder

Steps run from top to bottom. Drag the handle to reorder, hover between steps to insert one,
and select a step to edit it on the right. *If / otherwise* and *For each* blocks hold their
own nested steps.

![Workflow builder: a question step, an If/otherwise branch with nested steps, and the step editor](docs/screenshots/workflow-builder.png)

### Review and approve

Before a task can run on its own, you review exactly what it will do. Each step is
labelled with its risk ("Changes files", "Runs a program or code"). If the steps change
later, the task stops until you approve it again.

![Review step listing each action with its risk level before approval](docs/screenshots/approval-review.png)

### Event triggers

Live status for every event-based automation, such as "Listening" or "Watching
C:\Users\you\Downloads", plus everything that can start one.

![Event triggers page with live listener status and the available trigger types](docs/screenshots/triggers.png)

### Action library

Ready-made actions that need no commands or scripts. Run one now, schedule it with one
click, or add it as a step in a workflow.

![Action library with power, session and sound actions](docs/screenshots/action-library.png)

### Execution history

Every run with each step's result, output, retries and timing. Search also looks inside
step messages and command output. **Export** saves the runs shown as a CSV table.

![Run details for a failed backup: error, retry attempt, and the step's output](docs/screenshots/history.png)

### Quick launcher and questions

<table>
  <tr>
    <td width="58%"><img alt="Quick launcher listing tasks to run" src="docs/screenshots/launcher.png"></td>
    <td width="42%"><img alt="An Ask me question window with three answer buttons and a countdown" src="docs/screenshots/ask-me.png"></td>
  </tr>
  <tr>
    <td><b>Ctrl+Alt+Space</b> anywhere: type, press Enter, done.</td>
    <td><b>Ask me</b> steps pause a run for your answer. Here the default is chosen in 1:59.</td>
  </tr>
</table>

### Updates

New versions are checked daily and installed only when you choose, after the
signature is verified.

![Settings, Updates: version 0.2.0 available with release notes and an Install and restart button](docs/screenshots/settings-updates.png)

## Install

1. Open the [latest release](../../releases/latest) and download
   **`SmartScheduler_<version>_x64-setup.exe`** (the `.msi` is the same app, for IT
   departments and managed installs).
2. Run it. The installer doesn't need administrator rights; it installs for your user.
3. **Windows SmartScreen may say "Windows protected your PC"**, because the installer isn't
   code-signed yet. Choose **More info → Run anyway**.

Smart Scheduler opens, adds itself to the tray, and starts with Windows from then on
(Settings → General). New versions install from inside the app (Settings → Updates).
To uninstall, use **Settings → Apps → Installed apps → Smart Scheduler**; your tasks
stay in `%APPDATA%\com.smartlife.scheduler` unless you delete that folder.

## Getting started

1. **Create automation** → name it, choose *When* (a schedule or an event), add *Steps*.
2. Check the **Review** page and approve. The task now runs on its own.
3. Watch it in **Execution history**. Closing the window keeps it running in the tray;
   **Quit** is in the tray menu.

**Building it yourself or contributing:** see [Development](#development) and
[CONTRIBUTING.md](CONTRIBUTING.md). Found a security problem? See [SECURITY.md](SECURITY.md).

## Triggers

Time-based triggers: once, every N minutes/hours/days, daily, chosen weekdays (every week or
every N weeks), monthly on a date or on a weekday such as the first Monday, yearly, cron, at
system startup, and at sign-in. Daily and weekday triggers can have several times.

**Days it doesn't run.** A task can skip your days off (a list of holidays and vacations in
Settings), skip other days of its own, and stop after a last day. This applies to everything
that starts the task by itself; you can still run it by hand.

Event triggers:
- **Keyboard shortcut.** A global hotkey (e.g. `Ctrl+Alt+Q`) runs the task from
  anywhere. The Event triggers page shows whether Windows accepted the shortcut or
  another app already uses it.
- **Network.** Joining or leaving a Wi-Fi network (any network or a named one), and
  internet lost or restored. Uses the Windows Network List Manager, so no test traffic
  is sent.
- **Power.** Charger plugged in or unplugged, or the battery dropping below a level.
- **Drives.** A USB stick, external disk or memory card is connected or removed
  (optionally only a drive with a given label). Steps get `{{drive}}` (e.g. `E:\`) and
  `{{driveLabel}}`.
- **Lock, unlock, sleep, wake.** Delivered by Windows to a hidden window
  (`WTSRegisterSessionNotification`, `WM_POWERBROADCAST`). `{{trigger}}` is
  `screen locked`, `screen unlocked`, `going to sleep` or `woke from sleep`. Windows
  allows only a moment before sleeping, so "goes to sleep" suits quick steps.
- **Programs.** An app starts or exits.
- **Folders.** A file appears, changes or is deleted. Steps get `{{file}}`.
- **System conditions.** CPU, memory, free disk space or idle time.

## If a task fails

A task can have steps for when it fails, for example to send you a message. They run after a
failed run, with the reason in `{{error}}`, and are part of what you approve. They don't run
when you stop the task yourself.

## Steps, web requests and variables

Steps can open apps and URLs, close apps, run PowerShell / Command Prompt / bash
commands and scripts, create, copy, move, rename, delete, zip and unzip files and folders,
show notifications, play sounds, wait, send web requests, start or stop allowed services,
[control other apps](#controlling-other-apps), run another task, and run any [prebuilt action](#prebuilt-actions). Each step can have a condition ("Only run this step
if…"), retries, a timeout, and "continue on error".

**Send a web request** calls any API or webhook (GET/POST/PUT/PATCH/DELETE/HEAD) with
headers and a body. JSON bodies get their `Content-Type` automatically. The response
can be saved to a file, and 4xx/5xx responses can count as failures or not.

Every step's result is available to the steps after it:

| Variable | Meaning |
|---|---|
| `{{step1.output}}` | command output (stdout), response body, or the step's message |
| `{{step1.status}}` | HTTP status code |
| `{{step1.exitCode}}`, `{{step1.ok}}` | exit code; whether the step succeeded |
| `{{step1.json.data.items.0.name}}` | a field from a JSON output |
| `{{prev.…}}` | the same, for the step right before |
| `{{secret:NAME}}` | a saved secret (web requests only; redacted in logs) |
| `{{error}}` | why the task failed, in the steps under *If it fails* |
| `{{date}}`, `{{time}}`, `{{task}}`, `%ENV%` | the current date and time, the task's name, environment variables |

The **"A value matches…"** condition compares values (equals, contains, greater than,
is empty…). For example, "notify me only if `{{step1.status}}` does not equal 200".

**Command injection protection.** Dynamic values (step results, the `{{file}}` that
fired a folder trigger, process names) can contain anything, so they are never pasted
into command text. In PowerShell, Command Prompt and bash steps they become
environment variables referenced in the shell's own syntax (`$env:SS_VAR_1`,
`!SS_VAR_1!` with delayed expansion, `${SS_VAR_1}`). The shell treats them as data,
never as code. Scripts receive `SS_FILE`, `SS_PREV_OUTPUT`, `SS_STEP<N>_OUTPUT` and
similar environment variables.

## Questions, branches and loops

- **Ask me** opens a small always-on-top window with buttons (1-5) or a text box. The
  answer becomes the step's result (`{{stepN.output}}`). With a timeout, a default
  answer is used when nobody responds; without one, the run stops. Closing the window
  stops the run, and Stop / Emergency stop close the question.
- **If / otherwise** runs one of two nested step lists depending on a condition (any
  condition the "Only run this step if" option supports). Its result is the result of
  the last step that ran inside it. In the editor, one click branches on an earlier
  question's answer.
- **For each** repeats nested steps for every file in a folder (patterns like
  `*.jpg;*.png`, optional subfolders) or every line of a text such as
  `{{prev.output}}`. Inside it use `{{item}}`, `{{itemName}}`, `{{itemStem}}` and
  `{{itemIndex}}`. Files are listed before the first repeat, so moving them is safe.
  A safety limit (default 1000 items) stops runaway loops before they start; a failing
  inner step stops the loop and names the item.
- Blocks can be nested up to 4 levels. Approval covers every nested step, and editing
  one asks for approval again.
- **Zip files / Unzip an archive.** Zips are written to a temporary file and renamed
  when complete, so a cancelled run never leaves half an archive. Unzip skips existing
  files unless Replace is on, and refuses entries that would escape the destination
  folder ("zip slip").

## Controlling other apps

- **Show an app** brings its window to the front if it's minimized or behind others. If it was
  closed to the tray, its tray icon is clicked (Windows 11). If that doesn't work or the app
  isn't running, it's started from the path you give.
- **Use a button or field** presses, reads or fills in one control. It opens the app first if
  it's minimized, in the tray or not running. Then it looks for the control in two ways:
  1. By what the app tells Windows about it (UI Automation: id, text, kind). This doesn't move
     the mouse and works even when the window is covered.
  2. By how it looks. Picking a button also saves a small picture of it, which is searched for in
     the app's window. This works in apps that don't describe their buttons (pressing only). A
     changed theme or design needs a new pick.

  *Only when it looks like this* uses the picture alone, for buttons that change between, say,
  Start and Stop. If several controls or places match, the step fails instead of guessing.
- **Move or click the mouse** works at a point on the screen, or in a window (which it brings
  to the front first). It won't click if another app is covering the spot in that window.
- **Type or press keys** sends text or shortcuts such as `Ctrl+A, Delete`. With an app chosen, it
  stops if another window takes over.

**Record my clicks** turns what you do into these steps: press *Start recording*, do the task once
as usual, then press *Done*. Each button is remembered by what it is, not by its place on the
screen. Typing in password fields and dragging aren't recorded. Check the steps before saving.

**Pick on screen** fills these in: point at something and press **Ctrl** (nothing is clicked).
**Try it now** runs just that step. The condition *A button or text is on screen* checks a
control, by id, text or picture, without touching it. The *Press a button in any app* template
is a starting point.

## Prebuilt actions

The **Action library** page lists ready-made actions that need no commands or scripts.
Each one can be run immediately, turned into a scheduled task with one click, or added
as a step in any workflow.

| Group | Actions |
|---|---|
| Power & session | Lock, sleep, hibernate, sign out, shut down / restart (with a cancellable countdown), cancel shutdown, turn off the display, keep the PC awake |
| Sound & media | Set an exact volume, mute, unmute, play/pause, next/previous track, say text aloud |
| Display | Light/dark mode, change wallpaper, show the desktop |
| Maintenance | Empty the Recycle Bin, clear old temp files, flush DNS |
| Network | Connect to a known Wi-Fi network, disconnect Wi-Fi |
| Productivity | Screenshot of all screens, open a folder, copy text to the clipboard |

They use native Windows APIs where they exist (LockWorkStation, SetSuspendState, Core
Audio, SystemParametersInfo, SHEmptyRecycleBin). Otherwise they run fixed helper scripts
that receive user text through environment variables, never inside the script source.
Shutdown and restart always keep at least a 5-second countdown so the run can be logged,
and **Emergency stop also aborts a pending shutdown**. They're governed by the
"Power, sound, display and network" permission; the Recycle Bin and temp cleanup also
need "Delete files". Quick runs from the library appear in Execution history as
"Quick action: …".

## Quick launcher

Press **Ctrl+Alt+Space** (change it in Settings → Safety) anywhere to open a search box.
Type part of a task or action name and press Enter: tasks run (unapproved ones open the
editor), prebuilt actions run as quick actions, and app commands open pages, pause or
stop everything. Disruptive actions (shut down, sign out, Emergency stop…) need a second
Enter. `volume 40` sets the volume to 40%. The launcher hides when it loses focus.

## Security model

- **Approval.** Every task carries a SHA-256 fingerprint of the exact steps you approved
  in the review screen. If the steps change (edit, import, restore, or tampering with the
  database), the task stops running until you approve again. Exported files never carry
  approval.
- **Permissions** (Settings → Safety): apps, commands, scripts, file changes, deletion,
  web requests, system actions and services can each be turned off. Blocked steps fail
  with a message pointing to the setting.
- **Protected paths.** Drive roots, `Windows`, `Program Files`, `ProgramData`, your profile
  folder and its main folders, and the app's own data can never be deleted, moved or
  overwritten. Deletes go to the Recycle Bin unless a step explicitly says otherwise.
- **URLs.** Only http, https, mailto and ftp addresses can be opened (no `file:` or
  custom protocol handlers).
- **Services.** Only services on an explicit allowlist can be started or stopped. Elevation
  uses the normal UAC prompt; nothing bypasses it. Service names are validated and passed
  through a fixed command template.
- **PowerShell.** `.ps1` scripts follow the machine's execution policy unless you opt in
  to bypassing it for Smart Scheduler's own scripts.
- **Secrets** live in Windows Credential Manager, are passed to commands as
  `SECRET_<NAME>` environment variables, and are redacted from captured output.
- **Emergency stop** (sidebar, tray, or global hotkey `Ctrl+Alt+Shift+X`) cancels every
  run, kills the process trees they started, and pauses all automations.
- **Updates** are verified against a signing key before they install (see [Updates](#updates)).

## Background operation and reliability

Closing the window only hides it; the engine keeps running in the tray until you choose
**Quit**. The app registers itself to start at sign-in (`--autostart`, starts hidden), so
schedules survive reboots. A single-instance guard ensures two engines can never run the
same schedule.

- `next_run_at` is advanced *before* a run starts, so a tick can't fire twice.
- An overlap guard skips a new run while the previous one is in progress (configurable).
- Runs left "running" by a crash or power loss are marked *interrupted* on the next start.
- Missed schedules (PC off or asleep) either run once on wake or are logged as missed,
  per task.
- The scheduler sleeps at most 30 s, so clock jumps after sleep or hibernate are noticed.
- A task this version can't read (for example one saved by a newer version) is never
  emptied or overwritten: it's marked "Can't be read", won't run, and is left out of
  exports and backups (and kept on restore) until the app is updated or the task is deleted.
- UI errors are caught per page (the rest of the app keeps working) and written to the
  [log file](#data-and-logs) together with engine warnings and crashes.

## Updates

The app checks GitHub Releases for a new version a minute after startup and then once a
day, unless Settings → Updates says not to. A new version shows a notification and an
"Update available" item in the sidebar. Nothing installs until you choose **Install and
restart**; running automations are then stopped cleanly before the installer starts.

Every update is verified against the public key in `src-tauri/tauri.conf.json`
(`plugins.updater.pubkey`) before it's installed. The signature must also name the
version being offered (`requireSignedVersion`), so an old signed build can't be replayed
as a new one.

## Limitations

- **Runs while you're signed in.** The engine is a per-user tray agent. A Windows
  *service* can't open apps or show notifications on your desktop (session 0 isolation), so
  "at system startup" means "when Smart Scheduler starts within 10 minutes of boot", i.e.
  at your sign-in.
- Network triggers check every ~6 seconds; power, drive and process triggers every 2 seconds,
  so very short-lived processes can be missed.
- Phones connected over MTP don't get a drive letter, so they don't fire drive triggers.
- Shortcuts that Windows reserves (e.g. `Win+L`) or another app already owns can't be
  registered. The Event triggers page says so.
- Folder triggers fire after the folder has been quiet for 1.5 seconds, and are capped at
  12 firings per minute to protect against loops.
- During `tauri dev`, Windows shows notifications as coming from PowerShell; installed
  builds use the app's own name.
- Sleep and hibernate runs finish when the PC wakes up. If hibernation is disabled on
  the PC (`powercfg /hibernate off`), Windows may refuse to hibernate.
- "Connect to Wi-Fi" only works for networks this PC has joined before (saved profiles).
- Closing an app gracefully (`taskkill` without `/F`) only works for programs with windows;
  console programs need **Force close**.
- Controlling other apps needs the PC to be unlocked, and doesn't work on apps running as
  administrator. In apps that don't describe their buttons to Windows, a button is found by its
  picture, so it has to look the way it did when you picked it. Opening an app by its tray icon needs Windows 11.
- In Arabic, messages written by the engine (run logs, errors, the activity feed) are still in
  English.
- Typed text is saved in the task as plain text, so don't use it for passwords.
- The installers aren't code-signed yet, so Windows SmartScreen warns on first install.

## Development

Requirements: Node.js 20.19 or newer, Rust (stable, MSVC toolchain) and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```sh
npm install
npm run tauri dev              # the app with hot reload
npm test                       # UI tests (the real pages on sample data)
cargo test -p scheduler-core   # engine tests (real commands, files, schedules, triggers)
cargo test -p scheduler-core --test desktop -- --ignored   # controls a real window; hands off the mouse for a minute
npm run release                # signed installers + update feed → release/v<version>/
```

**UI preview in a browser.** While `npm run dev` runs, `http://localhost:1420` shows the
UI with sample data (Tauri's IPC mock, `src/dev/mockBackend.ts`; never loaded in the app).
Add `?window=launcher`, `?window=prompt-demo`, `?window=picker` or `?window=recorder` to see the
popup windows, and `?lang=ar` for Arabic.

**Texts** are written in English inside `tr("…")`; the Arabic for each is in `src/lib/ar.ts`. `npm test`
fails if one is missing.

**Screenshots** in `docs/screenshots/` come from that preview:

```sh
pip install playwright pillow && python -m playwright install chromium   # once
python scripts/screenshots.py              # all, or name some: python scripts/screenshots.py tasks history
```

### Continuous integration

GitHub Actions (`.github/workflows/`):

| Workflow | When | What |
|---|---|---|
| **CI** (`ci.yml`) | every push to `main` and every pull request | builds, type-checks and tests the UI, `cargo fmt --check`, Clippy with warnings as errors, all tests, on Windows |
| **Release** (`release.yml`) | pushing a tag `v1.2.3` | runs the engine tests, builds and signs both installers, writes `latest.json`, and creates a **draft** GitHub release |

Dependabot opens grouped dependency update PRs (weekly for npm and Cargo, monthly for Actions).

### Publishing a release

```sh
npm run bump -- 0.2.0                 # sets the version in package.json, tauri.conf.json, Cargo.toml (+ lockfiles)
# write release-notes/0.2.0.md: what changed, for users (shown in the app's update screen)
git commit -am "Release 0.2.0"
git tag v0.2.0
git push && git push origin v0.2.0    # the Release workflow takes it from here
```

When the workflow finishes, a draft release `v0.2.0` holds both installers and
`latest.json`. Installed copies don't see drafts: download the installer, check it, then
press **Publish release**. From then on, every installed copy finds the update within a day.

One-time setup: add the repository secret **`TAURI_SIGNING_PRIVATE_KEY`** (Settings →
Secrets and variables → Actions) with the contents of the updater key file. The
releases must be downloadable without signing in, so the repository has to be public.
The update address is taken from the repository the workflow runs in, or from
`plugins.updater.endpoints` in `src-tauri/tauri.conf.json` when that's set.

To build a release on your own PC instead, run `npm run release` (add `--repo owner/name`
while the endpoint isn't set, and `--publish --draft` to upload it with the GitHub CLI).
It writes `release/v<version>/` with the same three files.

The updater's private key is **not** in the repo: it lives at
`%USERPROFILE%\.tauri\smart-scheduler-updater.key` (or `TAURI_SIGNING_PRIVATE_KEY`).
Keep a backup of it somewhere safe (a password manager). If it's lost, installed copies
can never update again. If it leaks, anyone can build an update they will accept.
A plain `npm run tauri build` needs the key too (`createUpdaterArtifacts` is on), since
every installer is also an update package.

### Architecture

```
┌────────────── Smart Scheduler process (per-user, tray agent) ──────────────┐
│                                                                            │
│  React UI (src/)  ──IPC commands──▶  Tauri shell (src-tauri/)              │
│        ▲                              tray · autostart · single instance   │
│        └──── "engine-changed" events ─ emergency hotkey · notifications    │
│                                       updater · log file                   │
│                                              │                             │
│                                              ▼                             │
│  scheduler-core (crates/scheduler-core) — no UI dependencies, own runtime  │
│   engine.rs     scheduling loop, run lifecycle, pause, emergency stop      │
│   schedule.rs   next-run maths (once/interval/daily/weekly/monthly/yearly/ │
│                 cron), DST-safe                                            │
│   monitors.rs   process start/stop, folder changes, CPU/RAM/disk/idle      │
│   executor.rs   steps: conditions, permissions, retries, timeouts, logging │
│   system_actions.rs  prebuilt actions (power, sound, display, network…)    │
│   platform/ui_*.rs   other apps' windows, controls, mouse and keyboard     │
│   platform/     OS integration layer (windows.rs today; unix.rs started)   │
│   safety.rs     approval fingerprint, protected paths, input validation    │
│   db.rs         SQLite (WAL): tasks, runs, run_logs, events, settings      │
│   secrets.rs    OS credential store (Windows Credential Manager)           │
└────────────────────────────────────────────────────────────────────────────┘
```

| Folder | What's there |
|---|---|
| `crates/scheduler-core/` | the engine: everything that schedules and runs tasks, with its own tests |
| `src-tauri/` | the desktop shell: windows, tray, hotkeys, IPC commands, updater, logging |
| `src/` | the React UI (`pages/`, `components/`, `windows/` for the launcher and questions) |
| `scripts/` | `release.mjs` (signed builds + update feed), `screenshots.py` |

### Porting to macOS and Linux

Everything OS-specific is behind `crates/scheduler-core/src/platform/`. `unix.rs` already
covers opening and closing apps, shells, scripts and process control. What remains:

| Piece | macOS | Linux |
|---|---|---|
| Service control | `launchctl` | `systemctl` (+ polkit for elevation) |
| Prebuilt actions (`system_actions.rs`) | `pmset`, `osascript`, `defaults` | `loginctl`, `systemctl suspend`, `pactl`, `nmcli`, `gsettings` |
| Controlling other apps (`platform/ui_unix.rs`) | Accessibility API, `CGEvent` | AT-SPI, XTest / `ydotool` |
| Idle time | `IOHIDSystem` / `ioreg` | XScreenSaver / logind `IdleHint` |
| Wi-Fi / internet / power | `networksetup`, `SCNetworkReachability`, `pmset -g batt` | `nmcli`, NetworkManager, UPower |
| Drives | `/Volumes` (implemented) | `/media/$USER`, `/run/media/$USER` (implemented) |
| Lock / sleep / wake | `NSWorkspace` notifications | logind `PrepareForSleep`, `Lock`/`Unlock` signals |
| Protected paths | already listed in `safety.rs` | already listed |
| Autostart | LaunchAgent (configured in `lib.rs`) | XDG autostart (plugin handles it) |
| Bundle targets | add `dmg`/`app` to `tauri.conf.json` | add `deb`/`appimage` |

Secrets already work through the Keychain and the Secret Service via the `keyring` crate.

## Data and logs

| What | Where |
|---|---|
| Tasks, history, settings | `%APPDATA%\com.smartlife.scheduler\scheduler.db` (SQLite) |
| Log file | `%LOCALAPPDATA%\com.smartlife.scheduler\logs\smart-scheduler.log` (2 MB, 5 files kept) |
| Secrets | Windows Credential Manager |

History is pruned after the retention period (default 30 days). The log records engine
warnings, crashes and UI errors; **Settings → Data → Log files** opens its folder, so
it's easy to attach to a bug report. Backups (Settings → Data) are JSON files with tasks
and settings. Restored and imported tasks need approval before they run.

## License

[MIT](LICENSE)
