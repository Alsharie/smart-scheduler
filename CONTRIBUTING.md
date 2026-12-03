# Contributing

Thanks for helping. Bug reports, ideas and pull requests are all welcome.

## Setting up

You need Windows, Node.js 20.19 or newer, Rust (stable, MSVC toolchain) and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev              # the app with hot reload
cargo test --workspace         # engine tests
```

`npm run dev` alone serves the UI at http://localhost:1420 with sample data, which is the
quickest way to work on screens. It never touches your real tasks.

**Development builds never register to start with Windows**, on purpose. When you try
things in the real app, you can keep your own tasks separate by running it under another
identifier:

```sh
npx tauri dev --config "{\"identifier\":\"com.smartlife.scheduler.dev\"}"
```

## Before opening a pull request

CI runs these on Windows; running them first saves a round trip:

```sh
npm run build
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Where things live

- `crates/scheduler-core/`: the engine (scheduling, triggers, steps, safety, storage). It
  has no UI dependencies; most behaviour changes belong here, with a test in `tests/`.
- `src-tauri/`: the desktop shell (windows, tray, hotkeys, IPC commands, updater).
- `src/`: the React UI. `src/dev/mockBackend.ts` provides the sample data for the preview.
- OS-specific code goes behind `crates/scheduler-core/src/platform/`.

## Safety rules for new actions and triggers

Smart Scheduler runs things on people's computers, so new features must:

- be covered by a permission in Settings → Safety and by the approval fingerprint;
- respect protected paths (`safety.rs`) for anything that writes, moves or deletes;
- pass dynamic values (step results, file names) to shells as environment variables, never
  by pasting them into command text;
- record what they did in the run log.

## Releases

Maintainers release by tagging; see "Publishing a release" in the [README](README.md#publishing-a-release).
