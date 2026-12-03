# Smart Scheduler

A desktop automation app for Windows: schedule tasks, react to system events, and run
real actions on the computer, with a visual workflow builder, full execution history,
and safety rails. Built with **Tauri 2 + React + TypeScript** on a **Rust** engine with
**SQLite** storage.

## Running it

```sh
npm install
npm run tauri dev      # develop (hot reload)
npm run tauri build    # installer → target/release/bundle/{nsis,msi}
cargo test -p scheduler-core   # engine tests (real commands, files, schedules, triggers)
```

Opening `http://localhost:1420` in a normal browser while `npm run dev` runs shows the UI
with sample data (Tauri's IPC mock, `src/dev/mockBackend.ts`). It is never loaded in the app.

## Triggers

Time-based triggers: once, every N minutes/hours/days, daily, chosen weekdays,
monthly, yearly, cron, at system startup, and at sign-in.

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
- **Folders.** A file appears, changes or is deleted.
- **System conditions.** CPU, memory, free disk space or idle time.

## Web requests and step results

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

## Quick launcher

Press **Ctrl+Alt+Space** (change it in Settings → Safety) anywhere to open a search box.
Type part of a task or action name and press Enter: tasks run (unapproved ones open the
editor), prebuilt actions run as quick actions, and app commands open pages, pause or
stop everything. Disruptive actions (shut down, sign out, Emergency stop…) need a second
Enter. `volume 40` sets the volume to 40%. The launcher hides when it loses focus.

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

## Architecture

```
┌────────────── Smart Scheduler process (per-user, tray agent) ──────────────┐
│                                                                            │
│  React UI (src/)  ──IPC commands──▶  Tauri shell (src-tauri/)              │
│        ▲                              tray · autostart · single instance   │
│        └──── "engine-changed" events ─ emergency hotkey · notifications    │
│                                              │                             │
│                                              ▼                             │
│  scheduler-core (crates/scheduler-core) — no UI dependencies, own runtime  │
│   engine.rs     scheduling loop, run lifecycle, pause, emergency stop      │
│   schedule.rs   next-run maths (once/interval/daily/weekly/monthly/yearly/ │
│                 cron), DST-safe                                            │
│   monitors.rs   process start/stop, folder changes, CPU/RAM/disk/idle      │
│   executor.rs   steps: conditions, permissions, retries, timeouts, logging │
│   system_actions.rs  prebuilt actions (power, sound, display, network…)    │
│   platform/     OS integration layer (windows.rs today; unix.rs started)   │
│   safety.rs     approval fingerprint, protected paths, input validation    │
│   db.rs         SQLite (WAL): tasks, runs, run_logs, events, settings      │
│   secrets.rs    OS credential store (Windows Credential Manager)           │
└────────────────────────────────────────────────────────────────────────────┘
```

**Background operation.** Closing the window only hides it; the engine keeps running in
the tray until you choose **Quit**. The app registers itself to start at sign-in (`--autostart`,
starts hidden), so schedules survive reboots. A single-instance guard ensures two engines
can never run the same schedule.

**Reliability.**
- `next_run_at` is advanced *before* a run starts, so a tick can't fire twice.
- An overlap guard skips a new run while the previous one is in progress (configurable).
- Runs left "running" by a crash or power loss are marked *interrupted* on the next start.
- Missed schedules (PC off or asleep) either run once on wake or are logged as missed,
  per task.
- The scheduler sleeps at most 30 s, so clock jumps after sleep or hibernate are noticed.
- A task this version can't read (for example one saved by a newer version) is never
  emptied or overwritten: it's marked "Can't be read", won't run, and is left out of
  exports and backups (and kept on restore) until the app is updated or the task is deleted.

## Security model

- **Approval.** Every task carries a SHA-256 fingerprint of the exact steps you approved
  in the review screen. If the steps change (edit, import, restore, or tampering with the
  database), the task stops running until you approve again. Exported files never carry
  approval.
- **Permissions** (Settings → Safety): apps, commands, scripts, file changes, deletion,
  web requests, system actions and services can each be turned off. Blocked steps fail with a message pointing to the setting.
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

## Limitations (honest list)

- **Runs while you're signed in.** The engine is a per-user tray agent. A Windows
  *service* can't open apps or show notifications on your desktop (session 0 isolation), so
  "at system startup" means "when Smart Scheduler starts within 10 minutes of boot", i.e.
  at your sign-in.
- Network triggers check every ~6 seconds, power, drive and process triggers every 2 seconds.
- Phones connected over MTP don't get a drive letter, so they don't fire drive triggers.
- Shortcuts that Windows reserves (e.g. `Win+L`) or another app already owns can't be
  registered. The Event triggers page says so.
- Process triggers poll every 2 seconds, so very short-lived processes can be missed.
- Folder triggers fire after the folder has been quiet for 1.5 seconds, and are capped at
  12 firings per minute to protect against loops.
- During `tauri dev`, Windows shows notifications as coming from PowerShell; installed
  builds use the app's own name.
- Sleep and hibernate runs finish when the PC wakes up. If hibernation is disabled on
  the PC (`powercfg /hibernate off`), Windows may refuse to hibernate.
- "Connect to Wi-Fi" only works for networks this PC has joined before (saved profiles).
- Closing an app gracefully (`taskkill` without `/F`) only works for programs with windows;
  console programs need **Force close**.

## Porting to macOS and Linux

Everything OS-specific is behind `crates/scheduler-core/src/platform/`. `unix.rs` already
covers opening and closing apps, shells, scripts and process control. What remains:

| Piece | macOS | Linux |
|---|---|---|
| Service control | `launchctl` | `systemctl` (+ polkit for elevation) |
| Prebuilt actions (`system_actions.rs`) | `pmset`, `osascript`, `defaults` | `loginctl`, `systemctl suspend`, `pactl`, `nmcli`, `gsettings` |
| Idle time | `IOHIDSystem` / `ioreg` | XScreenSaver / logind `IdleHint` |
| Wi-Fi / internet / power | `networksetup`, `SCNetworkReachability`, `pmset -g batt` | `nmcli`, NetworkManager, UPower |
| Drives | `/Volumes` (implemented) | `/media/$USER`, `/run/media/$USER` (implemented) |
| Lock / sleep / wake | `NSWorkspace` notifications | logind `PrepareForSleep`, `Lock`/`Unlock` signals |
| Protected paths | already listed in `safety.rs` | already listed |
| Autostart | LaunchAgent (configured in `lib.rs`) | XDG autostart (plugin handles it) |
| Bundle targets | add `dmg`/`app` to `tauri.conf.json` | add `deb`/`appimage` |

Secrets already work through the Keychain and the Secret Service via the `keyring` crate.

## Data

`%APPDATA%\com.smartlife.scheduler\scheduler.db` (SQLite). History is pruned after the
retention period (default 30 days). The log file is
`%LOCALAPPDATA%\com.smartlife.scheduler\logs\smart-scheduler.log` (2 MB, 5 files kept;
Settings → Data → Log files); it records engine warnings, crashes and UI errors. Backups (Settings → Data) are JSON files with tasks and
settings. Restored and imported tasks need approval before they run.

## License

[MIT](LICENSE)
