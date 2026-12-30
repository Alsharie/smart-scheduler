//! End-to-end engine tests: real scheduling, real file/command execution,
//! approval gate, cancellation and event triggers — no UI involved.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{Local, Timelike};
use scheduler_core::engine::{BackupFile, Engine, StartOptions};
use scheduler_core::host::{Change, Host};
use scheduler_core::model::*;

#[derive(Default)]
struct TestHost {
    notes: Mutex<Vec<(String, String)>>,
}

impl Host for TestHost {
    fn notify(&self, title: &str, body: &str) {
        self.notes.lock().unwrap().push((title.into(), body.into()));
    }
    fn changed(&self, _what: Change) {}
}

fn engine(dir: &std::path::Path) -> (Engine, Arc<TestHost>) {
    let host = Arc::new(TestHost::default());
    let e = Engine::start(StartOptions { data_dir: dir.join("data"), launched_at_login: false }, host.clone()).unwrap();
    (e, host)
}

fn step(action: Action) -> Step {
    Step { id: String::new(), enabled: true, name: String::new(), action, condition: None, continue_on_error: false }
}

fn task(name: &str, triggers: Vec<Trigger>, steps: Vec<Step>) -> Task {
    Task { name: name.into(), enabled: true, triggers, steps, ..Default::default() }
}

fn wait_for_run(e: &Engine, run_id: i64, timeout: Duration) -> Run {
    let start = Instant::now();
    loop {
        let run = e.get_run(run_id).unwrap().unwrap();
        if run.status != RunStatus::Running {
            return run;
        }
        assert!(start.elapsed() < timeout, "run {run_id} did not finish in time");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn runs_file_and_command_actions_end_to_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, host) = engine(tmp.path());
    let work = tmp.path().join("work");
    let file = work.join("{{task}}.txt");
    let copy_dir = tmp.path().join("copies");

    #[cfg(windows)]
    let cmd = step(Action::RunCommand {
        command: "Write-Output \"hello from $env:COMPUTERNAME\"".into(),
        shell: Shell::PowerShell,
        working_dir: String::new(),
        timeout_secs: 60,
    });
    #[cfg(not(windows))]
    let cmd = step(Action::RunCommand {
        command: "echo hello".into(),
        shell: Shell::Sh,
        working_dir: String::new(),
        timeout_secs: 60,
    });

    let t = task(
        "E2E",
        vec![],
        vec![
            step(Action::CreateFolder { path: work.to_string_lossy().into() }),
            step(Action::CreateFile {
                path: file.to_string_lossy().into(),
                content: "made by {{task}}".into(),
                overwrite: false,
            }),
            step(Action::CopyPath {
                source: work.join("*.txt").to_string_lossy().into(),
                destination: copy_dir.to_string_lossy().into(),
                overwrite: false,
            }),
            cmd,
            step(Action::Notify { title: "Done {{task}}".into(), message: String::new() }),
            step(Action::DeletePath {
                path: work.join("E2E.txt").to_string_lossy().into(),
                recursive: false,
                permanent: true,
                older_than_days: 0,
            }),
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    assert!(saved.is_approved());

    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    let run = wait_for_run(&e, run_id, Duration::from_secs(60));
    let logs = e.run_logs(run_id).unwrap();
    assert_eq!(run.status, RunStatus::Success, "logs: {logs:#?}");
    assert_eq!(run.steps_ok, 6);

    assert!(!work.join("E2E.txt").exists(), "file should be deleted");
    assert_eq!(std::fs::read_to_string(copy_dir.join("E2E.txt")).unwrap(), "made by E2E");
    assert!(logs.iter().any(|l| l.output.as_deref().is_some_and(|o| o.contains("hello"))), "{logs:#?}");
    assert_eq!(host.notes.lock().unwrap()[0].0, "Done E2E");

    let t = e.get_task(&saved.id).unwrap().unwrap();
    assert_eq!(t.last_status, Some(RunStatus::Success));
    e.shutdown();
}

#[test]
fn unapproved_or_changed_tasks_do_not_run() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let saved = e.save_task(task("Unapproved", vec![], vec![step(Action::Wait { seconds: 0 })]), false).unwrap();
    assert!(e.run_now(&saved.id).is_err());

    let approved = e.approve_task(&saved.id).unwrap();
    assert!(approved.is_approved());

    // Changing an action without approving invalidates the approval.
    let mut changed = approved.clone();
    changed.steps[0].action = Action::Wait { seconds: 1 };
    let changed = e.save_task(changed, false).unwrap();
    assert!(!changed.is_approved());
    assert!(e.run_now(&changed.id).is_err());

    // Imports never carry approval and arrive disabled.
    let export = e.export(None, false).unwrap();
    assert!(export.tasks.iter().all(|t| t.approved_hash.is_none()));
    assert_eq!(e.import(export).unwrap().count, 1);
    let imported = e.list_tasks().unwrap().into_iter().find(|t| t.id != saved.id).unwrap();
    assert!(!imported.enabled && !imported.is_approved());
    e.shutdown();
}

#[test]
fn cancel_and_emergency_stop() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let saved = e.save_task(task("Long", vec![], vec![step(Action::Wait { seconds: 60 })]), true).unwrap();

    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    // Overlap guard: a second run is skipped while the first is in progress.
    assert_eq!(e.run_now(&saved.id).unwrap(), None);
    assert!(e.cancel_run(run_id));
    assert_eq!(wait_for_run(&e, run_id, Duration::from_secs(5)).status, RunStatus::Cancelled);

    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(e.emergency_stop().unwrap(), 1);
    assert_eq!(wait_for_run(&e, run_id, Duration::from_secs(5)).status, RunStatus::Cancelled);
    assert!(e.settings().paused);
    e.set_paused(false).unwrap();
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn cancelling_kills_long_running_command() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let t = task(
        "Sleepy",
        vec![],
        vec![step(Action::RunCommand {
            command: "Start-Sleep -Seconds 60".into(),
            shell: Shell::PowerShell,
            working_dir: String::new(),
            timeout_secs: 0,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let started = Instant::now();
    e.cancel_run(run_id);
    assert_eq!(wait_for_run(&e, run_id, Duration::from_secs(10)).status, RunStatus::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(10));
    e.shutdown();
}

#[test]
fn failures_retries_conditions_and_protection() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let missing = tmp.path().join("does-not-exist.txt");

    let mut skip = step(Action::CreateFile {
        path: tmp.path().join("skipped.txt").to_string_lossy().into(),
        content: String::new(),
        overwrite: false,
    });
    skip.condition =
        Some(Condition { check: Check::PathExists { path: missing.to_string_lossy().into() }, negate: false });

    let mut soft = step(Action::RenamePath { path: missing.to_string_lossy().into(), new_name: "x.txt".into() });
    soft.continue_on_error = true;

    let mut t = task(
        "Mixed",
        vec![],
        vec![
            skip,
            soft,
            step(Action::DeletePath {
                path: std::env::var("SystemRoot").unwrap_or("/etc".into()),
                recursive: true,
                permanent: true,
                older_than_days: 0,
            }),
        ],
    );
    t.options.retry_count = 1;
    t.options.retry_delay_secs = 1;
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    let run = wait_for_run(&e, run_id, Duration::from_secs(30));
    let logs = e.run_logs(run_id).unwrap();

    assert_eq!(run.status, RunStatus::Failed, "{logs:#?}");
    assert!(!tmp.path().join("skipped.txt").exists());
    assert!(logs.iter().any(|l| l.message.starts_with("Skipped: condition not met")));
    assert!(logs.iter().any(|l| l.message.contains("Attempt 1/2 failed")), "{logs:#?}");
    assert!(logs.iter().any(|l| l.message.contains("(continuing)")));
    assert!(run.error.unwrap().contains("protected"), "system folder must be refused");
    e.shutdown();
}

#[test]
fn nested_workflows_and_loop_detection() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let out = tmp.path().join("nested.txt");
    let child = e
        .save_task(
            task(
                "Child",
                vec![],
                vec![step(Action::CreateFile {
                    path: out.to_string_lossy().into(),
                    content: "{{task}}".into(),
                    overwrite: true,
                })],
            ),
            true,
        )
        .unwrap();
    let parent =
        e.save_task(task("Parent", vec![], vec![step(Action::RunTask { task_id: child.id.clone() })]), true).unwrap();
    let run = wait_for_run(&e, e.run_now(&parent.id).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Success);
    assert!(out.exists());

    // Make the child call the parent → loop.
    let mut looped = e.get_task(&child.id).unwrap().unwrap();
    looped.steps = vec![step(Action::RunTask { task_id: parent.id.clone() })];
    e.save_task(looped, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&parent.id).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("loop"));
    e.shutdown();
}

#[test]
fn scheduler_fires_due_task_and_advances_next_run() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let marker = tmp.path().join("scheduled.txt");
    // Fire 2 seconds from now (avoid a minute rollover making `at` land in the past).
    let at = (Local::now() + chrono::Duration::seconds(2)).naive_local().with_nanosecond(0).unwrap();
    let t = task(
        "Soon",
        vec![Trigger::Once { at }],
        vec![step(Action::CreateFile {
            path: marker.to_string_lossy().into(),
            content: "tick".into(),
            overwrite: true,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    assert!(saved.next_run_at.is_some());
    assert!(wait_until(Duration::from_secs(15), || marker.exists()), "scheduled run did not happen");
    assert!(wait_until(Duration::from_secs(5), || {
        let t = e.get_task(&saved.id).unwrap().unwrap();
        t.next_run_at.is_none() && t.last_status == Some(RunStatus::Success)
    }));
    let (runs, _) = e.list_runs(&RunFilter::default()).unwrap();
    assert_eq!(runs.len(), 1, "a one-time task must run exactly once");
    assert_eq!(runs[0].source, "schedule");
    e.shutdown();
}

#[test]
fn folder_trigger_fires_with_file_variable() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let inbox = tmp.path().join("inbox");
    let outbox = tmp.path().join("outbox");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::create_dir_all(&outbox).unwrap();
    let t = task(
        "Sort PDFs",
        vec![Trigger::FileChanged {
            path: inbox.to_string_lossy().into(),
            recursive: false,
            pattern: "*.pdf".into(),
            event: FileEventKind::Created,
        }],
        vec![step(Action::MovePath {
            source: "{{file}}".into(),
            destination: format!("{}{}", outbox.to_string_lossy(), std::path::MAIN_SEPARATOR),
            overwrite: false,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    // The watch is attached on the file monitor's next pass. A fixed sleep raced with
    // that under load (parallel tests), and a file written before the watch exists is
    // never seen. Wait until the engine reports the watch as active instead.
    assert!(
        wait_until(Duration::from_secs(10), || {
            e.monitor_status().unwrap().iter().any(|m| m.task_id == saved.id && m.active)
        }),
        "folder watch never became active"
    );
    std::fs::write(inbox.join("ignored.txt"), "x").unwrap();
    std::fs::write(inbox.join("report.pdf"), "pdf").unwrap();
    assert!(
        wait_until(Duration::from_secs(15), || outbox.join("report.pdf").exists()),
        "file trigger did not move the file"
    );
    assert!(inbox.join("ignored.txt").exists());
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn secrets_reach_commands_and_are_redacted() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let name = format!("ZZ_TEST_{}", std::process::id());
    scheduler_core::secrets::set(e.db(), &name, "hunter2-secret").unwrap();
    let t = task(
        "Secret",
        vec![],
        vec![step(Action::RunCommand {
            command: format!("Write-Output \"len=$($env:SECRET_{name}.Length) val=$env:SECRET_{name}\""),
            shell: Shell::PowerShell,
            working_dir: String::new(),
            timeout_secs: 60,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(60));
    let logs = e.run_logs(run.id).unwrap();
    scheduler_core::secrets::delete(e.db(), &name).unwrap();
    assert_eq!(run.status, RunStatus::Success, "{logs:#?}");
    let out = logs.iter().find_map(|l| l.output.clone()).unwrap();
    assert!(out.contains("len=14"), "secret not passed: {out}");
    assert!(!out.contains("hunter2-secret"), "secret leaked into log: {out}");
    assert!(scheduler_core::secrets::list(e.db()).is_empty());
    e.shutdown();
}

#[test]
fn system_action_json_shape_and_validation() {
    let a: Action =
        serde_json::from_str(r#"{"type":"system","op":{"kind":"shutdown","delaySecs":120,"force":false}}"#).unwrap();
    assert_eq!(a, Action::System { op: SystemOp::Shutdown { delay_secs: 120, force: false } });
    let lock: Action = serde_json::from_str(r#"{"type":"system","op":{"kind":"lockScreen"}}"#).unwrap();
    assert_eq!(lock.permission(), PermissionKind::System);
    assert!(
        scheduler_core::safety::validate_action(&Action::System { op: SystemOp::SetVolume { percent: 101 } }).is_err()
    );
    assert!(scheduler_core::safety::validate_action(&Action::System {
        op: SystemOp::WifiConnect { profile: "Home\" & calc".into() }
    })
    .is_err());
    assert!(
        scheduler_core::safety::validate_action(&Action::System { op: SystemOp::KeepAwake { minutes: 0 } }).is_err()
    );
}

#[cfg(windows)]
#[test]
fn harmless_system_actions_run_as_quick_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let shots = tmp.path().join("shots");

    for op in [
        SystemOp::CancelShutdown,
        SystemOp::ClearTempFiles { older_than_days: 36_500 }, // nothing is that old: deletes nothing
        SystemOp::Screenshot { folder: shots.to_string_lossy().into() },
    ] {
        let label = format!("{op:?}");
        let run = wait_for_run(&e, e.run_quick(Action::System { op }).unwrap().unwrap(), Duration::from_secs(60));
        let logs = e.run_logs(run.id).unwrap();
        assert_eq!(run.status, RunStatus::Success, "{label}: {logs:#?}");
        assert!(run.task_name.starts_with("Quick action:"));
    }
    let png = std::fs::read_dir(&shots).unwrap().flatten().next().expect("screenshot written").path();
    assert!(std::fs::metadata(&png).unwrap().len() > 1000, "screenshot looks empty");

    // Turning the permission off blocks system actions with a clear message.
    let mut s = e.settings();
    s.permissions.system = false;
    e.save_settings(s).unwrap();
    let run = wait_for_run(
        &e,
        e.run_quick(Action::System { op: SystemOp::CancelShutdown }).unwrap().unwrap(),
        Duration::from_secs(10),
    );
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("Power, sound, display and network"));
    e.shutdown();
}

#[test]
fn desktop_steps_json_shape_and_validation() {
    use scheduler_core::safety::validate_action;
    let press: Action = serde_json::from_str(
        r#"{"type":"useControl","window":{"process":"app.exe","title":""},"control":{"id":"stop","name":"","kind":"button"},"op":"click","text":"","timeoutSecs":10}"#,
    )
    .unwrap();
    assert_eq!(press.permission(), PermissionKind::Input);
    assert_eq!(press.describe(), "Press button [stop] in app.exe");
    assert!(validate_action(&press).is_ok());

    let window = WindowTarget { process: "app.exe".into(), title: String::new() };
    let nothing = Action::UseControl {
        window: window.clone(),
        launch: String::new(),
        control: ControlTarget { kind: "button".into(), ..Default::default() },
        op: ControlOp::Click,
        text: String::new(),
        timeout_secs: 1,
    };
    assert!(validate_action(&nothing).is_err());

    // A picture is enough to press something, but not to read it.
    let look = scheduler_core::picture::Picture {
        width: 20,
        height: 20,
        rgb: (0..400).flat_map(|i| if i % 20 < 10 { [0; 3] } else { [255; 3] }).collect(),
    };
    let by_look = |op, picture: String| Action::UseControl {
        window: window.clone(),
        launch: String::new(),
        control: ControlTarget { picture, picture_dpi: 96, ..Default::default() },
        op,
        text: String::new(),
        timeout_secs: 1,
    };
    let encoded = look.to_base64().unwrap();
    assert!(validate_action(&by_look(ControlOp::Click, encoded.clone())).is_ok());
    assert!(validate_action(&by_look(ControlOp::Read, encoded)).is_err());
    assert!(validate_action(&by_look(ControlOp::Click, "broken".into())).is_err());
    assert!(validate_action(&Action::ShowApp { window: WindowTarget::default(), launch: String::new() }).is_err());
    let press_keys =
        |value: &str| Action::Keyboard { op: KeyboardOp::Press, value: value.into(), window: window.clone() };
    assert!(validate_action(&press_keys("Ctrl+S, Enter")).is_ok());
    assert!(validate_action(&press_keys("Ctrl+Nope")).is_err());

    // Settings saved before this permission existed keep working.
    let old: Permissions = serde_json::from_str(r#"{"apps":true,"services":false}"#).unwrap();
    assert!(old.input);
}

#[test]
fn desktop_steps_respect_their_permission_and_condition() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let mut s = e.settings();
    s.permissions.input = false;
    e.save_settings(s).unwrap();
    // Blocked before anything moves.
    let mv = Action::Mouse { op: MouseOp::Move, x: 0, y: 0, window: WindowTarget::default() };
    let run = wait_for_run(&e, e.run_quick(mv).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("Control the mouse, keyboard and other apps"));

    // A button step that may start its app also needs the permission to open apps.
    let mut s = e.settings();
    (s.permissions.input, s.permissions.apps) = (true, false);
    e.save_settings(s).unwrap();
    let press = Action::UseControl {
        window: WindowTarget { process: "no-such-app-ss.exe".into(), title: String::new() },
        launch: "no-such-app-ss.exe".into(),
        control: ControlTarget { name: "Stop".into(), ..Default::default() },
        op: ControlOp::Click,
        text: String::new(),
        timeout_secs: 0,
    };
    let run = wait_for_run(&e, e.run_quick(press).unwrap().unwrap(), Duration::from_secs(10));
    assert!(run.error.unwrap().contains("permission is turned off"));

    // An app that isn't running has nothing on screen.
    let when = Condition {
        check: Check::ControlExists {
            window: WindowTarget { process: "no-such-app-ss.exe".into(), title: String::new() },
            control: ControlTarget { name: "Stop".into(), ..Default::default() },
        },
        negate: false,
    };
    let branch = Action::If { when, then_steps: vec![], else_steps: vec![] };
    let run = wait_for_run(&e, e.run_quick(branch).unwrap().unwrap(), Duration::from_secs(20));
    assert_eq!(run.status, RunStatus::Success);
    assert!(e.run_logs(run.id).unwrap().iter().any(|l| l.message.contains("? No")));
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn volume_roundtrip_through_core_audio() {
    // Sets the volume to its current value, so nothing audible changes.
    let Ok(before) = scheduler_core::system_actions::volume_percent() else {
        eprintln!("no audio endpoint on this machine; skipping");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let run = wait_for_run(
        &e,
        e.run_quick(Action::System { op: SystemOp::SetVolume { percent: before } }).unwrap().unwrap(),
        Duration::from_secs(20),
    );
    assert_eq!(run.status, RunStatus::Success, "{:?}", e.run_logs(run.id).unwrap());
    assert_eq!(scheduler_core::system_actions::volume_percent().unwrap(), before);
    e.shutdown();
}

/// Minimal HTTP server for tests: answers every request with `status` and `body`.
fn test_server(status: u16, body: &'static str) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            let reason = if status == 200 { "OK" } else { "Internal Server Error" };
            let resp = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/api")
}

fn http(url: &str) -> Action {
    Action::HttpRequest {
        method: HttpMethod::Get,
        url: url.into(),
        headers: "Accept: application/json\nX-Token: {{secret:NOPE}}".into(),
        body: String::new(),
        timeout_secs: 10,
        fail_on_error_status: true,
        save_to: String::new(),
    }
}

#[cfg(windows)]
#[test]
fn web_request_variables_flow_into_later_steps() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let url = test_server(200, r#"{"status":"ok","count":3,"items":[{"name":"alpha"}]}"#);
    let marker = tmp.path().join("ok.txt");

    let mut write_if_ok = step(Action::CreateFile {
        path: marker.to_string_lossy().into(),
        content: "{{step1.json.items.0.name}}".into(),
        overwrite: true,
    });
    write_if_ok.condition = Some(Condition {
        check: Check::Compare { left: "{{step1.status}}".into(), op: CompareOp::Equals, right: "200".into() },
        negate: false,
    });

    let t = task(
        "API",
        vec![],
        vec![
            step(http(&url)),
            step(Action::RunCommand {
                command: "Write-Output \"count={{step1.json.count}}\"".into(),
                shell: Shell::PowerShell,
                working_dir: String::new(),
                timeout_secs: 30,
            }),
            write_if_ok,
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(60));
    let logs = e.run_logs(run.id).unwrap();
    assert_eq!(run.status, RunStatus::Success, "{logs:#?}");
    assert!(logs.iter().any(|l| l.message.contains("200 OK")), "{logs:#?}");
    assert!(logs.iter().any(|l| l.output.as_deref().is_some_and(|o| o.contains("count=3"))), "{logs:#?}");
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "alpha");
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn error_status_fails_step_but_stays_usable() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let url = test_server(500, r#"{"error":"down"}"#);
    let marker = tmp.path().join("alert.txt");
    let mut call = step(http(&url));
    call.continue_on_error = true;
    let mut alert = step(Action::CreateFile {
        path: marker.to_string_lossy().into(),
        content: "status {{prev.status}}: {{prev.json.error}}".into(),
        overwrite: true,
    });
    alert.condition = Some(Condition {
        check: Check::Compare { left: "{{step1.status}}".into(), op: CompareOp::GreaterThan, right: "399".into() },
        negate: false,
    });
    let saved = e.save_task(task("Health", vec![], vec![call, alert]), true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(60));
    assert_eq!(run.status, RunStatus::Partial, "{:#?}", e.run_logs(run.id).unwrap());
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "status 500: down");
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn step_output_cannot_inject_shell_commands() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let t = task(
        "Injection",
        vec![],
        vec![
            step(Action::RunCommand {
                command: "Write-Output 'hello & echo PWNED'".into(),
                shell: Shell::PowerShell,
                working_dir: String::new(),
                timeout_secs: 30,
            }),
            step(Action::RunCommand {
                command: "echo {{prev.output}}".into(),
                shell: Shell::Cmd,
                working_dir: String::new(),
                timeout_secs: 30,
            }),
            step(Action::RunCommand {
                command: "Write-Output \"{{step1.output}}\"; $x = 1".into(),
                shell: Shell::PowerShell,
                working_dir: String::new(),
                timeout_secs: 30,
            }),
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(60));
    let logs = e.run_logs(run.id).unwrap();
    assert_eq!(run.status, RunStatus::Success, "{logs:#?}");
    let outputs: Vec<String> = logs.iter().filter_map(|l| l.output.clone()).collect();
    assert_eq!(outputs.len(), 3, "{logs:#?}");
    for o in &outputs[1..] {
        assert!(o.contains("hello & echo PWNED"), "value must arrive as plain text: {o}");
        assert!(!o.lines().any(|l| l.trim() == "PWNED"), "injected command ran: {o}");
    }
    e.shutdown();
}

#[test]
fn hotkey_bindings_and_firing() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let marker = tmp.path().join("hotkey.txt");
    assert!(e
        .save_task(
            task("Bad key", vec![Trigger::Hotkey { accelerator: "K".into() }], vec![step(Action::Wait { seconds: 0 })]),
            true
        )
        .is_err());
    let saved = e
        .save_task(
            task(
                "Hotkey",
                vec![Trigger::Hotkey { accelerator: "Ctrl+Alt+K".into() }],
                vec![step(Action::CreateFile {
                    path: marker.to_string_lossy().into(),
                    content: "{{trigger}}".into(),
                    overwrite: true,
                })],
            ),
            true,
        )
        .unwrap();
    assert_eq!(e.hotkey_bindings(), vec![("Ctrl+Alt+K".to_string(), saved.id.clone(), 0)]);
    e.fire_hotkey(&saved.id, 0);
    assert!(wait_until(Duration::from_secs(10), || marker.exists()));
    assert_eq!(std::fs::read_to_string(&marker).unwrap(), "hotkey");
    e.set_enabled(&saved.id, false).unwrap();
    assert!(e.hotkey_bindings().is_empty());
    e.shutdown();
}

#[cfg(windows)]
#[test]
fn network_and_power_probes_work() {
    // Read-only probes used by the network/power monitors.
    assert!(scheduler_core::platform::power_status().is_some());
    let _ = scheduler_core::platform::wifi_ssid();
    assert!(scheduler_core::platform::internet_connected().is_some());
}

/// A task written by a newer version (unknown action type) must not lose its steps:
/// it is reported as unreadable, never runs, and nothing overwrites the stored JSON.
#[test]
fn unreadable_task_is_kept_unchanged_and_never_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let marker = tmp.path().join("ran.txt");
    let t = task(
        "From the future",
        vec![],
        vec![step(Action::CreateFile { path: marker.to_string_lossy().into(), content: "x".into(), overwrite: true })],
    );
    let saved = e.save_task(t, true).unwrap();
    assert!(saved.approved);

    let future_steps = r#"[{"id":"s1","enabled":true,"name":"","action":{"type":"teleport","to":"mars"}}]"#;
    let db_path = tmp.path().join("data").join("scheduler.db");
    let read_steps = || -> String {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.query_row("SELECT steps FROM tasks WHERE id = ?1", [&saved.id], |r| r.get(0)).unwrap()
    };
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute("UPDATE tasks SET steps = ?1 WHERE id = ?2", [future_steps, saved.id.as_str()]).unwrap();
    }

    let loaded = e.get_task(&saved.id).unwrap().unwrap();
    assert!(loaded.load_error.as_deref().is_some_and(|m| m.starts_with("steps:")), "{:?}", loaded.load_error);
    assert!(!loaded.approved, "an unreadable task must never count as approved");
    assert!(e.list_tasks().unwrap().iter().any(|t| t.id == saved.id), "it stays visible so the user can see it");

    assert!(e.run_now(&saved.id).is_err());
    assert!(e.save_task(loaded.clone(), true).is_err(), "saving would replace the stored steps");
    assert!(e.approve_task(&saved.id).is_err());
    assert!(e.duplicate_task(&saved.id).is_err());
    assert!(e.set_enabled(&saved.id, true).is_err());
    e.set_enabled(&saved.id, false).unwrap(); // turning it off is harmless

    let backup = e.export(None, true).unwrap();
    assert!(backup.tasks.is_empty(), "a backup can't hold its real steps, so it is left out");
    e.restore(backup).unwrap();
    assert!(e.get_task(&saved.id).unwrap().is_some(), "restore must not delete what the backup couldn't contain");

    assert_eq!(read_steps(), future_steps, "stored JSON must be untouched");
    std::thread::sleep(Duration::from_millis(300));
    assert!(!marker.exists());

    e.delete_task(&saved.id).unwrap(); // the user can still remove it
    assert!(e.get_task(&saved.id).unwrap().is_none());
    e.shutdown();
}

fn save_and_run(e: &Engine, t: Task) -> (Run, Vec<RunLog>) {
    let saved = e.save_task(t, true).unwrap();
    let id = e.run_now(&saved.id).unwrap().unwrap();
    (wait_for_run(e, id, Duration::from_secs(20)), e.run_logs(id).unwrap())
}

fn write_file(path: &std::path::Path, content: &str) -> Step {
    step(Action::CreateFile { path: path.to_string_lossy().into(), content: content.into(), overwrite: true })
}

fn failing_step() -> Step {
    step(Action::RenamePath { path: "Z:/does/not/exist".into(), new_name: "x".into() })
}

#[test]
fn failure_steps_run_only_when_the_task_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let note = tmp.path().join("note.txt");
    let mut t = task("Fails", vec![], vec![failing_step()]);
    t.on_failure = vec![write_file(&note, "{{task}}: {{error}}")];
    let (run, logs) = save_and_run(&e, t.clone());
    assert_eq!(run.status, RunStatus::Failed);
    let text = std::fs::read_to_string(&note).unwrap();
    assert!(text.starts_with("Fails: ") && text.len() > 10, "{text}");
    assert!(logs.iter().any(|l| l.step_name.as_deref().is_some_and(|n| n.starts_with("If it fails › "))), "{logs:#?}");
    assert_eq!(run.error.as_deref(), text.strip_prefix("Fails: "), "the original error is what's reported");

    // After a time limit too, although that cancels the run itself.
    std::fs::remove_file(&note).unwrap();
    t.steps = vec![step(Action::Wait { seconds: 60 })];
    t.options.timeout_secs = 1;
    assert_eq!(save_and_run(&e, t.clone()).0.status, RunStatus::Failed);
    assert!(note.exists());

    // Not when it works, and not when the user stops it.
    std::fs::remove_file(&note).unwrap();
    t.steps = vec![step(Action::Wait { seconds: 0 })];
    assert_eq!(save_and_run(&e, t.clone()).0.status, RunStatus::Success);
    t.steps = vec![step(Action::Wait { seconds: 60 })];
    t.options.timeout_secs = 0;
    let saved = e.save_task(t, true).unwrap();
    let id = e.run_now(&saved.id).unwrap().unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert!(e.cancel_run(id));
    assert_eq!(wait_for_run(&e, id, Duration::from_secs(5)).status, RunStatus::Cancelled);
    assert!(!note.exists());

    // They need approval like any other step.
    let mut changed = e.get_task(&saved.id).unwrap().unwrap();
    changed.on_failure = vec![write_file(&note, "changed")];
    assert!(!e.save_task(changed, false).unwrap().is_approved());
    e.shutdown();
}

#[test]
fn a_run_with_errors_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, host) = engine(tmp.path());
    let mut soft = failing_step();
    soft.continue_on_error = true;
    let (run, _) = save_and_run(&e, task("Half", vec![], vec![soft, step(Action::Wait { seconds: 0 })]));
    assert_eq!(run.status, RunStatus::Partial);
    assert!(wait_until(Duration::from_secs(3), || !host.notes.lock().unwrap().is_empty()));
    let notes = host.notes.lock().unwrap().clone();
    assert!(notes[0].0.contains("Half") && notes[0].0.contains("errors"), "{notes:?}");
    e.shutdown();
}

#[test]
fn restore_is_all_or_nothing_and_says_what_it_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let wait = || vec![step(Action::Wait { seconds: 0 })];
    let keep = e.save_task(task("Keep me", vec![], wait()), true).unwrap();
    let keep = e.get_task(&keep.id).unwrap().unwrap();
    let file = |tasks: serde_json::Value| {
        let text = serde_json::json!({ "app": "smart-scheduler", "version": 1, "exportedAt": "2026-01-01T00:00:00Z", "tasks": tasks });
        BackupFile::parse(&text.to_string()).unwrap()
    };
    let good = |id: &str, name: &str| serde_json::json!({ "id": id, "name": name, "enabled": true, "triggers": [], "steps": [] });

    // Nothing usable: the current tasks stay as they were, approval included.
    let nameless = serde_json::json!({ "id": "n", "name": " ", "enabled": true, "triggers": [], "steps": [] });
    assert!(e.restore(file(serde_json::json!([nameless]))).is_err());
    assert_eq!(e.list_tasks().unwrap(), vec![keep.clone()]);

    // Two good ones (sharing an id), one from a newer version, one invalid.
    let newer = serde_json::json!({ "id": "x", "name": "Newer", "enabled": true, "triggers": [], "steps": [{ "action": { "type": "teleport" } }] });
    let mixed = serde_json::json!([good("a", "One"), good("a", "Two"), newer, nameless]);
    let report = e.restore(file(mixed.clone())).unwrap();
    assert_eq!(report.count, 2);
    let skipped: Vec<&str> = report.skipped.iter().map(|s| s.name.as_str()).collect();
    assert!(skipped.contains(&"Newer") && skipped.len() == 2, "{:?}", report.skipped);
    assert!(report.skipped.iter().any(|s| s.reason.contains("teleport")), "{:?}", report.skipped);
    let mut names: Vec<String> = e.list_tasks().unwrap().into_iter().map(|t| t.name).collect();
    names.sort();
    assert_eq!(names, ["One", "Two"]);
    // What was there before can be brought back.
    assert!(std::fs::read_to_string(tmp.path().join("data/before-last-restore.json")).unwrap().contains("Keep me"));
    assert!(e.undelete_task(&keep.id).unwrap().is_approved());

    // Importing reports the same way.
    let report = e.import(file(mixed)).unwrap();
    assert_eq!((report.count, report.skipped.len()), (2, 2));
    e.shutdown();
}

#[test]
fn deleted_tasks_come_back_and_days_off_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    let today = Local::now().date_naive();
    let daily = Trigger::Daily { time: "12:00:00".parse().unwrap(), more_times: vec![] };
    let mut t = task("Daily", vec![daily], vec![step(Action::Wait { seconds: 0 })]);
    t.options.skip_days_off = true;
    t.tags = vec![" Work ".into(), "work".into(), "".into()];
    let saved = e.save_task(t, true).unwrap();
    assert_eq!(saved.tags, ["Work"]);
    e.set_tag(&saved.id, "Home", true).unwrap();
    e.set_tag(&saved.id, "WORK", false).unwrap();
    let tagged = e.get_task(&saved.id).unwrap().unwrap();
    assert!(tagged.is_approved() && tagged.tags == ["Home"]);

    // Adding days off moves the next run, and removing them moves it back.
    let mut s = e.settings();
    let week = chrono::Duration::days(7);
    s.days_off = vec![DayOff { name: "Vacation".into(), from: today, to: today + week, yearly: false }];
    let s = e.save_settings(s).unwrap();
    let day = |e: &Engine| {
        let next = e.get_task(&saved.id).unwrap().unwrap().next_run_at.unwrap();
        next.with_timezone(&Local).date_naive()
    };
    assert_eq!(day(&e), today + week + chrono::Duration::days(1));
    e.save_settings(Settings { days_off: vec![], ..s }).unwrap();
    assert!(day(&e) <= today + chrono::Duration::days(1));

    e.delete_task(&saved.id).unwrap();
    assert!(e.run_now(&saved.id).is_err());
    assert_eq!(e.list_deleted().unwrap().len(), 1);
    let back = e.undelete_task(&saved.id).unwrap();
    assert!(back.is_approved() && back.enabled);
    assert!(e.get_task(&saved.id).unwrap().unwrap().next_run_at.is_some());
    e.delete_task(&saved.id).unwrap();
    e.purge_task(&saved.id).unwrap();
    assert!(e.undelete_task(&saved.id).is_err());
    e.shutdown();
}

#[test]
fn history_exports_as_a_safe_table() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _) = engine(tmp.path());
    save_and_run(&e, task("=1+1, \"quoted\"", vec![], vec![step(Action::Wait { seconds: 0 })]));
    let csv = e.history_csv(&RunFilter::default()).unwrap();
    let lines: Vec<&str> = csv.trim_end().split("\r\n").collect();
    assert_eq!(lines.len(), 2, "{csv}");
    assert!(lines[1].contains("\"'=1+1, \"\"quoted\"\"\"") && lines[1].contains("success"), "{csv}");
    let none = RunFilter { status: Some(RunStatus::Failed), ..Default::default() };
    assert_eq!(e.history_csv(&none).unwrap().trim_end().split("\r\n").count(), 1);
    e.shutdown();
}
