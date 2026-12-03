//! Questions, If/otherwise and For each blocks, zip/unzip, and drive/session
//! triggers, exercised through the real engine.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use scheduler_core::engine::{Engine, StartOptions};
use scheduler_core::host::{Change, Host};
use scheduler_core::model::*;
use scheduler_core::monitors::SystemEvent;

/// A host that can "show" questions, like the desktop app.
#[derive(Default)]
struct PromptHost {
    asks_supported: bool,
    shown: Mutex<Vec<PromptRequest>>,
    closed: Mutex<Vec<String>>,
}

impl Host for PromptHost {
    fn notify(&self, _title: &str, _body: &str) {}
    fn changed(&self, _what: Change) {}
    fn show_prompt(&self, prompt: &PromptRequest) -> bool {
        self.shown.lock().unwrap().push(prompt.clone());
        self.asks_supported
    }
    fn close_prompt(&self, id: &str) {
        self.closed.lock().unwrap().push(id.to_string());
    }
}

fn engine_with(dir: &std::path::Path, asks_supported: bool) -> (Engine, Arc<PromptHost>) {
    let host = Arc::new(PromptHost { asks_supported, ..Default::default() });
    let e = Engine::start(StartOptions { data_dir: dir.join("data"), launched_at_login: false }, host.clone()).unwrap();
    (e, host)
}

fn step(action: Action) -> Step {
    Step { id: String::new(), enabled: true, name: String::new(), action, condition: None, continue_on_error: false }
}

fn task(name: &str, triggers: Vec<Trigger>, steps: Vec<Step>) -> Task {
    Task {
        id: String::new(),
        name: name.into(),
        description: String::new(),
        enabled: true,
        triggers,
        steps,
        options: TaskOptions::default(),
        approved_hash: None,
        created_at: None,
        updated_at: None,
        last_run_at: None,
        last_status: None,
        next_run_at: None,
        approved: false,
        load_error: None,
    }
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
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn compare(left: &str, op: CompareOp, right: &str) -> Condition {
    Condition { check: Check::Compare { left: left.into(), op, right: right.into() }, negate: false }
}

fn write(path: &std::path::Path, text: &str) -> Action {
    Action::CreateFile { path: path.to_string_lossy().into(), content: text.into(), overwrite: true }
}

fn ask(choices: &[&str], default_answer: &str, timeout_secs: u32) -> Action {
    Action::Ask {
        title: "Shut down {{task}}?".into(),
        message: "It's late.".into(),
        choices: choices.iter().map(|c| c.to_string()).collect(),
        input: false,
        default_answer: default_answer.into(),
        timeout_secs,
    }
}

fn logs_text(e: &Engine, run_id: i64) -> String {
    e.run_logs(run_id)
        .unwrap()
        .iter()
        .map(|l| format!("{} | {}", l.step_name.clone().unwrap_or_default(), l.message))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn answer_drives_the_if_branch() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, host) = engine_with(tmp.path(), true);
    let yes = tmp.path().join("yes.txt");
    let no = tmp.path().join("no.txt");
    let t = task(
        "Night",
        vec![],
        vec![
            step(ask(&["Shut down", "Not tonight"], "", 0)),
            step(Action::If {
                when: compare("{{step1.output}}", CompareOp::Equals, "Shut down"),
                then_steps: vec![step(write(&yes, "answer={{step1.output}}"))],
                else_steps: vec![step(write(&no, "no"))],
            }),
            // The block passes the last inner step's result on.
            step(Action::Notify { title: "after {{prev.output}}".into(), message: String::new() }),
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();

    assert!(wait_until(Duration::from_secs(5), || !e.pending_prompts().is_empty()), "question was not asked");
    let prompt = e.pending_prompts().remove(0);
    assert_eq!(prompt.title, "Shut down Night?");
    assert_eq!(prompt.choices, vec!["Shut down", "Not tonight"]);
    assert_eq!(e.get_prompt(&prompt.id).unwrap().run_id, run_id);
    assert!(e.answer_prompt(&prompt.id, Some("Shut down".into())));
    assert!(!e.answer_prompt(&prompt.id, Some("again".into())), "a question can only be answered once");

    let run = wait_for_run(&e, run_id, Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Success, "{:?}\n{}", run.error, logs_text(&e, run_id));
    assert_eq!(std::fs::read_to_string(&yes).unwrap(), "answer=Shut down");
    assert!(!no.exists());
    assert!(host.closed.lock().unwrap().contains(&prompt.id));
    assert!(e.pending_prompts().is_empty());
    let logs = logs_text(&e, run_id);
    assert!(logs.contains("Then › "), "{logs}");
    assert!(logs.contains("? Yes, so the \"Then\" steps ran"), "{logs}");
}

#[test]
fn unanswered_question_uses_default_or_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let out = tmp.path().join("out.txt");

    let t = task("Default", vec![], vec![step(ask(&["Go", "Stop"], "Go", 1)), step(write(&out, "{{step1.output}}"))]);
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Success, "{:?}", run.error);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "Go");

    // Closing the window without answering stops the run.
    let t = task("Dismiss", vec![], vec![step(ask(&["Go"], "", 0)), step(write(&out, "should not happen"))]);
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    assert!(wait_until(Duration::from_secs(5), || !e.pending_prompts().is_empty()));
    e.answer_prompt(&e.pending_prompts()[0].id, None);
    let run = wait_for_run(&e, run_id, Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("closed without an answer"));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "Go");
}

#[test]
fn emergency_stop_cancels_a_waiting_question() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, host) = engine_with(tmp.path(), true);
    let t = task("Waits", vec![], vec![step(ask(&["OK"], "", 0))]);
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    assert!(wait_until(Duration::from_secs(5), || !e.pending_prompts().is_empty()));
    let id = e.pending_prompts()[0].id.clone();
    e.emergency_stop().unwrap();
    let run = wait_for_run(&e, run_id, Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Cancelled);
    assert!(e.pending_prompts().is_empty());
    assert!(host.closed.lock().unwrap().contains(&id));
    e.set_paused(false).unwrap();
}

#[test]
fn headless_host_cannot_ask() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), false);
    let saved = e.save_task(task("Headless", vec![], vec![step(ask(&["OK"], "", 0))]), true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(5));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("desktop app"));
    assert!(e.pending_prompts().is_empty());
}

#[test]
fn for_each_file_with_nested_if_and_loop_variables() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let inbox = tmp.path().join("inbox");
    let big = tmp.path().join("big");
    let small = tmp.path().join("small");
    std::fs::create_dir_all(inbox.join("nested")).unwrap();
    std::fs::write(inbox.join("a.pdf"), "aaaaaaaaaa").unwrap();
    std::fs::write(inbox.join("b.pdf"), "b").unwrap();
    std::fs::write(inbox.join("notes.txt"), "skip me").unwrap();
    std::fs::write(inbox.join("nested").join("c.PDF"), "cccccccccccc").unwrap();
    std::fs::create_dir_all(&big).unwrap();
    std::fs::create_dir_all(&small).unwrap();

    // Command output decides which folder each file goes to.
    #[cfg(windows)]
    let size_cmd = Action::RunCommand {
        command: "(Get-Item -LiteralPath $env:SS_ITEM).Length".into(),
        shell: Shell::PowerShell,
        working_dir: String::new(),
        timeout_secs: 60,
    };
    #[cfg(not(windows))]
    let size_cmd = Action::RunCommand {
        command: "wc -c < \"$SS_ITEM\" | tr -d ' '".into(),
        shell: Shell::Sh,
        working_dir: String::new(),
        timeout_secs: 60,
    };

    let t = task(
        "Sort PDFs",
        vec![],
        vec![
            step(Action::ForEach {
                source: LoopSource::Files {
                    folder: inbox.to_string_lossy().into(),
                    pattern: "*.pdf".into(),
                    recursive: true,
                    include_folders: false,
                },
                steps: vec![
                    step(size_cmd),
                    step(Action::If {
                        when: compare("{{prev.output}}", CompareOp::GreaterThan, "5"),
                        then_steps: vec![step(Action::CopyPath {
                            source: "{{item}}".into(),
                            destination: format!("{}\\{{{{itemIndex}}}}-{{{{itemName}}}}", big.to_string_lossy())
                                .replace('\\', std::path::MAIN_SEPARATOR_STR),
                            overwrite: false,
                        })],
                        else_steps: vec![step(Action::CopyPath {
                            source: "{{item}}".into(),
                            destination: format!(
                                "{}{}{{{{itemStem}}}}.copy",
                                small.to_string_lossy(),
                                std::path::MAIN_SEPARATOR
                            ),
                            overwrite: false,
                        })],
                    }),
                ],
                max_items: 100,
            }),
            step(write(&tmp.path().join("list.txt"), "{{step1.output}}")),
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    let run = wait_for_run(&e, run_id, Duration::from_secs(60));
    assert_eq!(run.status, RunStatus::Success, "{:?}\n{}", run.error, logs_text(&e, run_id));

    let mut bigs: Vec<String> =
        std::fs::read_dir(&big).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    bigs.sort();
    assert_eq!(bigs, vec!["1-a.pdf", "3-c.PDF"]);
    assert!(small.join("b.copy").exists());
    let list = std::fs::read_to_string(tmp.path().join("list.txt")).unwrap();
    assert_eq!(list.lines().count(), 3, "{list}");
    assert!(!list.contains("notes.txt"));
    let logs = logs_text(&e, run_id);
    assert!(logs.contains("2/3 b.pdf › "), "{logs}");
    assert!(logs.contains("Repeated for 3 item(s)"), "{logs}");
}

#[test]
fn for_each_line_limit_and_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let out = tmp.path().join("lines");
    let t = task(
        "Lines",
        vec![],
        vec![step(Action::ForEach {
            source: LoopSource::Lines { text: "alpha\n\n  beta  \ngamma".into() },
            steps: vec![step(write(&out.join("{{itemIndex}}.txt"), "{{item}}"))],
            max_items: 10,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Success, "{:?}", run.error);
    assert_eq!(std::fs::read_to_string(out.join("2.txt")).unwrap(), "beta");
    assert!(!out.join("4.txt").exists());

    // Over the limit: refuses to start.
    let t = task(
        "Too many",
        vec![],
        vec![step(Action::ForEach {
            source: LoopSource::Lines { text: "1\n2\n3".into() },
            steps: vec![],
            max_items: 2,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(10));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("limit"));

    // A failing inner step stops the loop and names the item.
    let made = tmp.path().join("made");
    std::fs::create_dir_all(&made).unwrap();
    std::fs::write(made.join("bad.txt"), "already here").unwrap();
    let t = task(
        "Fails",
        vec![],
        vec![step(Action::ForEach {
            source: LoopSource::Lines { text: "ok\nbad\nnever".into() },
            steps: vec![step(Action::CreateFile {
                path: made.join("{{item}}.txt").to_string_lossy().into(),
                content: "x".into(),
                overwrite: false,
            })],
            max_items: 10,
        })],
    );
    let saved = e.save_task(t, true).unwrap();
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(30));
    assert_eq!(run.status, RunStatus::Failed);
    let err = run.error.unwrap();
    assert!(err.contains("Item 2 of 3 (bad)"), "{err}");
    assert!(made.join("ok.txt").exists() && !made.join("never.txt").exists());
}

#[test]
fn nested_step_changes_need_new_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let block = |secs| {
        vec![step(Action::If {
            when: Condition { check: Check::PreviousStepSucceeded, negate: false },
            then_steps: vec![step(Action::Wait { seconds: secs })],
            else_steps: vec![],
        })]
    };
    let saved = e.save_task(task("Nested", vec![], block(0)), true).unwrap();
    assert!(saved.approved);
    let mut changed = saved.clone();
    changed.steps = block(1);
    let changed = e.save_task(changed, false).unwrap();
    assert!(!changed.approved, "editing a step inside a block must require approval again");
    assert!(e.run_now(&changed.id).is_err());

    // Too deeply nested blocks are rejected.
    let mut deep = vec![step(Action::Wait { seconds: 0 })];
    for _ in 0..6 {
        deep =
            vec![step(Action::ForEach { source: LoopSource::Lines { text: "x".into() }, steps: deep, max_items: 10 })];
    }
    assert!(e.save_task(task("Deep", vec![], deep), true).unwrap_err().to_string().contains("nested"));
}

#[test]
fn zip_and_unzip_steps() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let project = tmp.path().join("Project");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.rs"), "fn main() {}\n".repeat(200)).unwrap();
    let backups = tmp.path().join("backups");
    let restored = tmp.path().join("restored");
    let archive = backups.join("Project-{{date}}.zip");
    let t = task(
        "Zip",
        vec![],
        vec![
            step(Action::Zip {
                source: project.to_string_lossy().into(),
                destination: archive.to_string_lossy().into(),
                overwrite: false,
            }),
            step(Action::Unzip {
                archive: "{{step1.output}}".into(),
                destination: restored.to_string_lossy().into(),
                overwrite: false,
            }),
        ],
    );
    let saved = e.save_task(t, true).unwrap();
    let run_id = e.run_now(&saved.id).unwrap().unwrap();
    let run = wait_for_run(&e, run_id, Duration::from_secs(30));
    assert_eq!(run.status, RunStatus::Success, "{:?}\n{}", run.error, logs_text(&e, run_id));
    let zips: Vec<_> = std::fs::read_dir(&backups).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(zips.len(), 1);
    assert!(zips[0].file_name().unwrap().to_string_lossy().starts_with("Project-20"));
    assert_eq!(
        std::fs::read_to_string(restored.join("Project").join("src").join("main.rs")).unwrap(),
        "fn main() {}\n".repeat(200)
    );

    // Running again: the archive exists and Replace is off.
    let run = wait_for_run(&e, e.run_now(&saved.id).unwrap().unwrap(), Duration::from_secs(30));
    assert_eq!(run.status, RunStatus::Failed);
    assert!(run.error.unwrap().contains("already exists"));
}

#[test]
fn session_and_drive_triggers_fire_with_variables() {
    let tmp = tempfile::tempdir().unwrap();
    let (e, _host) = engine_with(tmp.path(), true);
    let out = tmp.path().join("events");
    let lock = task(
        "On lock",
        vec![Trigger::Session { event: SessionEvent::Lock }],
        vec![step(write(&out.join("lock.txt"), "{{trigger}}"))],
    );
    let drive = task(
        "On camera card",
        vec![Trigger::Drive { event: DriveEvent::Connected, label: "camera".into() }],
        vec![step(write(&out.join("drive.txt"), "{{drive}}|{{driveLabel}}|{{trigger}}"))],
    );
    let lock = e.save_task(lock, true).unwrap();
    e.save_task(drive, true).unwrap();
    // Give the event loop a moment to load the tasks.
    std::thread::sleep(Duration::from_millis(500));

    e.simulate_event(SystemEvent::Session(SessionEvent::Unlock));
    e.simulate_event(SystemEvent::Drive { event: DriveEvent::Connected, root: "Q:\\".into(), label: "BACKUP".into() });
    e.simulate_event(SystemEvent::Session(SessionEvent::Lock));
    e.simulate_event(SystemEvent::Drive { event: DriveEvent::Connected, root: "R:\\".into(), label: "CAMERA".into() });

    assert!(wait_until(Duration::from_secs(10), || out.join("lock.txt").exists() && out.join("drive.txt").exists()));
    assert!(wait_until(Duration::from_secs(5), || std::fs::read_to_string(out.join("drive.txt"))
        .is_ok_and(|s| !s.is_empty())));
    assert_eq!(std::fs::read_to_string(out.join("lock.txt")).unwrap(), "screen locked");
    assert_eq!(std::fs::read_to_string(out.join("drive.txt")).unwrap(), "R:\\|CAMERA|drive connected");

    let monitors = e.monitor_status().unwrap();
    let m = monitors.iter().find(|m| m.task_id == lock.id).unwrap();
    assert_eq!(m.kind, "session");
    assert!(m.last_fired_at.is_some());
}

#[test]
fn drive_listing_includes_the_system_drive() {
    let drives = scheduler_core::platform::drives();
    #[cfg(windows)]
    {
        let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        assert!(drives.iter().any(|(root, _)| root.eq_ignore_ascii_case(&format!("{sys}\\"))), "{drives:?}");
        // The hidden window for lock/unlock/sleep/wake notifications starts.
        assert!(scheduler_core::platform::start_session_listener(|_| {}));
    }
    let _ = drives;
}
