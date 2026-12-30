//! Desktop steps against a real window: a small app built on the fly, so no other
//! program is touched. It takes over the mouse and keyboard for a few seconds and
//! needs a signed-in, unlocked desktop, so it only runs when asked:
//!
//!   cargo test -p scheduler-core --test desktop -- --ignored
#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Duration;

use scheduler_core::model::*;
use scheduler_core::platform::ui;
use tokio_util::sync::CancellationToken;

const SOURCE: &str = r#"
using System; using System.Drawing; using System.Windows.Forms;
class Fixture : Form {
  [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool SetProcessDPIAware();
  Label status = new Label { Name = "status", Text = "ready", Left = 10, Top = 10, Width = 360 };
  TextBox box = new TextBox { Name = "box", Left = 10, Top = 80, Width = 300, Multiline = true, Height = 50 };
  NotifyIcon tray = new NotifyIcon { Icon = SystemIcons.Information, Text = "SS Fixture Tray", Visible = true };
  int presses = 0, looks = 0; bool stop = true;
  // Draws its own buttons, like apps that tell Windows nothing about them. The left one
  // turns from "stop" (square) into "play" (triangle) when clicked, and it has a hover colour.
  Panel canvas = new Panel { Name = "canvas", Left = 10, Top = 260, Width = 360, Height = 60, BackColor = Color.White };
  int offset = 0; bool hover = false;
  void Draw(Graphics g) {
    g.FillRectangle(hover ? Brushes.Orange : Brushes.Navy, 20 + offset, 10, 60, 40);
    if (stop) g.FillRectangle(Brushes.White, 42 + offset, 22, 16, 16);
    else g.FillPolygon(Brushes.White, new[] { new Point(42 + offset, 20), new Point(60 + offset, 30), new Point(42 + offset, 40) });
    g.FillRectangle(Brushes.Navy, 280, 10, 60, 40); g.FillEllipse(Brushes.White, 302, 22, 16, 16);
  }
  Button Make(string name, string text, int left, EventHandler onClick) {
    var b = new Button { Name = name, Text = text, Left = left, Top = 40, Width = 90 }; b.Click += onClick; Controls.Add(b); return b;
  }
  Fixture() {
    Text = "SS Fixture Window"; Width = 420; Height = 380; StartPosition = FormStartPosition.Manual; Left = 60; Top = 40; // away from pop-ups
    Controls.Add(status); Controls.Add(box);
    Make("press", "Press me", 10, (s, e) => status.Text = "pressed " + (++presses));
    Make("twinA", "Twin", 110, null); Make("twinB", "Twin", 210, null);
    Make("off", "Disabled", 310, null).Enabled = false;
    var pad = new Panel { Name = "pad", Left = 10, Top = 150, Width = 360, Height = 100, BackColor = Color.SteelBlue };
    pad.MouseDown += (s, e) => status.Text = e.Button + " x" + e.Clicks;
    Controls.Add(pad);
    Controls.Add(canvas);
    canvas.Paint += (s, e) => Draw(e.Graphics);
    canvas.MouseMove += (s, e) => { bool h = e.X >= 20 + offset && e.X < 80 + offset; if (h != hover) { hover = h; canvas.Invalidate(); } };
    canvas.MouseLeave += (s, e) => { hover = false; canvas.Invalidate(); };
    canvas.MouseClick += (s, e) => {
      if (e.X >= 20 + offset && e.X < 80 + offset) { stop = !stop; status.Text = "canvas " + (++looks); } else status.Text = "canvas missed";
      canvas.Invalidate();
    };
    Make("shift", "Shift", 10, (s, e) => { offset = 120; stop = true; canvas.Invalidate(); Left += 30; Top += 20; }).Top = 325;
    tray.MouseClick += (s, e) => { Show(); WindowState = FormWindowState.Normal; Activate(); };
    FormClosing += (s, e) => { if (e.CloseReason == CloseReason.UserClosing) { e.Cancel = true; Hide(); } };
    FormClosed += (s, e) => tray.Dispose();
  }
  [STAThread] static void Main() { SetProcessDPIAware(); Application.Run(new Fixture()); }
}
"#;

struct Fixture(Child);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn build(dir: &Path) -> PathBuf {
    let (src, exe) = (dir.join("fixture.cs"), dir.join("ss-ui-fixture.exe"));
    std::fs::write(&src, SOURCE).unwrap();
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg("Add-Type -Path $env:SRC -OutputAssembly $env:EXE -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms, System.Drawing")
        .env("SRC", &src)
        .env("EXE", &exe)
        .output()
        .unwrap();
    assert!(exe.is_file(), "fixture didn't compile: {}", String::from_utf8_lossy(&out.stderr));
    exe
}

fn target() -> WindowTarget {
    WindowTarget { process: "ss-ui-fixture.exe".into(), title: String::new() }
}

fn by_id(id: &str) -> ControlTarget {
    ControlTarget { id: id.into(), ..Default::default() }
}

fn by_name(name: &str) -> ControlTarget {
    ControlTarget { name: name.into(), kind: "button".into(), ..Default::default() }
}

fn control(c: ControlTarget, op: ControlOp, text: &str, secs: u64) -> anyhow::Result<(String, Option<String>)> {
    ui::use_control(&target(), "", &c, op, text, Duration::from_secs(secs), &CancellationToken::new())
}

fn read(id: &str) -> String {
    std::thread::sleep(Duration::from_millis(300));
    control(by_id(id), ControlOp::Read, "", 3).unwrap().1.unwrap()
}

/// Do things like a person would while recording, then run the recorded steps.
fn record_and_replay(c: &CancellationToken, canvas_y: i32) {
    use std::sync::atomic::{AtomicBool, Ordering};
    let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
    let click = |op, x, y| {
        ui::mouse(MouseOp::Move, x, y, &target(), c).unwrap();
        pause(350);
        ui::mouse(op, x, y, &target(), c).unwrap();
        pause(900);
    };
    let box_text = read("box");
    let stop = AtomicBool::new(false);
    let recording = std::thread::scope(|s| {
        let recorder = s.spawn(|| ui::record(&|| stop.load(Ordering::SeqCst), &mut |_, _| {}));
        pause(800);
        click(MouseOp::Click, 60, 82);
        click(MouseOp::Click, 60, 130);
        ui::keyboard(KeyboardOp::Press, "Ctrl+End, 1, 2, Backspace", &target(), c).unwrap();
        pause(300);
        click(MouseOp::RightClick, 200, 230);
        click(MouseOp::Click, 188, canvas_y);
        stop.store(true, Ordering::SeqCst);
        recorder.join().unwrap().unwrap()
    });
    eprintln!("{:#?}", recording.actions.iter().map(Action::describe).collect::<Vec<_>>());
    assert_eq!(read("box"), format!("{box_text}1"));
    let [press, field, end, text, right, look] = recording.actions.as_slice() else {
        panic!("{:#?}", recording.actions)
    };
    assert!(matches!(press, Action::UseControl { control, .. } if control.id == "press"), "{press:?}");
    assert!(matches!(field, Action::UseControl { control, .. } if control.id == "box"), "{field:?}");
    assert!(matches!(end, Action::Keyboard { op: KeyboardOp::Press, value, .. } if value == "Ctrl+End"), "{end:?}");
    assert!(matches!(text, Action::Keyboard { op: KeyboardOp::Type, value, .. } if value == "1"), "{text:?}");
    assert!(matches!(right, Action::Mouse { op: MouseOp::RightClick, x: 200, y: 230, .. }), "{right:?}");
    let Action::UseControl { control: by_look, .. } = look else { panic!("{look:?}") };
    assert!(!by_look.has_identity() && !by_look.picture.is_empty(), "{by_look:?}");
    let press_count = |s: String| s.rsplit(' ').next().unwrap().parse::<u32>().unwrap();

    // The recorded click changed the self-drawn button, so it isn't pressed until it looks
    // like it did.
    assert!(control(by_look.clone(), ControlOp::Click, "", 0).is_err());
    ui::mouse(MouseOp::Click, 188, canvas_y, &target(), c).unwrap();
    let before = press_count({
        control(by_id("press"), ControlOp::Click, "", 3).unwrap();
        read("status")
    });
    let Action::UseControl { control: button, .. } = press else { unreachable!() };
    control(button.clone(), ControlOp::Click, "", 3).unwrap();
    assert_eq!(press_count(read("status")), before + 1);
    control(by_look.clone(), ControlOp::Click, "", 3).unwrap();
    assert!(read("status").starts_with("canvas "), "{}", read("status"));
}

#[test]
#[ignore = "uses the real mouse, keyboard and tray"]
fn drives_a_real_window() {
    let dir = tempfile::tempdir().unwrap();
    let exe = build(dir.path());
    let c = CancellationToken::new();

    // Not running, nothing to start it from.
    let e = ui::show_app(&target(), "", &c).unwrap_err().to_string();
    assert!(e.contains("isn't running"), "{e}");

    let _app = Fixture(Command::new(&exe).spawn().unwrap());
    control(by_id("status"), ControlOp::Read, "", 15).expect("fixture window");

    // Controls: by id, by text, ambiguous, disabled, missing.
    control(by_id("press"), ControlOp::Click, "", 3).unwrap();
    assert_eq!(read("status"), "pressed 1");
    control(by_name("press ME"), ControlOp::Click, "", 3).unwrap();
    assert_eq!(read("status"), "pressed 2");
    let e = control(by_name("Twin"), ControlOp::Click, "", 0).unwrap_err().to_string();
    assert!(e.contains("2 controls match"), "{e}");
    let e = control(by_id("off"), ControlOp::Click, "", 0).unwrap_err().to_string();
    assert!(e.contains("greyed out"), "{e}");
    assert!(ui::control_exists(&target(), &by_id("press")).unwrap());
    assert!(!ui::control_exists(&target(), &by_id("nope")).unwrap());

    // Text, by filling in and by typing (with characters no keyboard layout shares).
    control(by_id("box"), ControlOp::SetText, "filled", 3).unwrap();
    assert_eq!(read("box"), "filled");
    ui::show_app(&target(), "", &c).unwrap();
    ui::mouse(MouseOp::Click, 60, 130, &target(), &c).unwrap();
    ui::keyboard(KeyboardOp::Press, "Ctrl+End", &target(), &c).unwrap();
    ui::keyboard(KeyboardOp::Type, " typed مرحبا 👍", &target(), &c).unwrap();
    assert_eq!(read("box"), "filled typed مرحبا 👍");

    // Mouse, inside the window.
    for (op, want) in
        [(MouseOp::Click, "Left x1"), (MouseOp::RightClick, "Right x1"), (MouseOp::DoubleClick, "Left x2")]
    {
        std::thread::sleep(Duration::from_millis(700)); // not a double-click with the one before
        ui::mouse(op, 200, 230, &target(), &c).unwrap();
        assert_eq!(read("status"), want);
    }
    assert!(ui::mouse(MouseOp::Click, 5000, 10, &target(), &c).unwrap_err().to_string().contains("outside the window"));
    assert!(ui::mouse(MouseOp::Move, 90_000, 10, &Default::default(), &c)
        .unwrap_err()
        .to_string()
        .contains("outside the screen"));

    // Picking: the pointer is over the pad; then over the button.
    ui::mouse(MouseOp::Move, 60, 82, &target(), &c).unwrap();
    let p = ui::target_at_cursor(true).unwrap().expect("something under the pointer");
    assert_eq!((p.window.process.as_str(), p.control.id.as_str()), ("ss-ui-fixture.exe", "press"));
    assert_eq!((p.label.as_str(), p.matches, p.window_x, p.window_y), ("Press me", 1, 60, 82));

    // Recognising a button the app says nothing about, by its picture.
    let r = |x, y| ui::mouse(MouseOp::Move, x, y, &target(), &c).unwrap();
    let find_canvas = (240..360).step_by(4).find(|y| {
        r(50, *y);
        ui::target_at_cursor(false).unwrap().is_some_and(|p| p.control.id == "canvas")
    });
    r(68, find_canvas.expect("canvas") + 30);
    let started = std::time::Instant::now();
    let p = ui::target_at_cursor(true).unwrap().unwrap();
    eprintln!("picking took {:?}, launch {}", started.elapsed(), p.launch);
    assert!(p.launch.to_lowercase().ends_with("ss-ui-fixture.exe"));
    assert!(!p.control.picture.is_empty());
    assert_eq!(p.picture_matches, 1);
    assert!(p.control.picture_only, "its id only leads to the middle of the canvas");
    let by_look = ControlTarget { picture_only: true, ..p.control.clone() };
    assert!(ui::control_exists(&target(), &by_look).unwrap());
    let started = std::time::Instant::now();
    let how = control(by_look.clone(), ControlOp::Click, "", 3).unwrap().0;
    eprintln!("pressing by picture took {:?}", started.elapsed());
    assert!(how.contains("recognised by how it looks"), "{how}");
    assert_eq!(read("status"), "canvas 1");
    // It now shows "play", so it must not be pressed again, even though it's still there.
    assert!(!ui::control_exists(&target(), &by_look).unwrap());
    let e = control(by_look.clone(), ControlOp::Click, "", 0).unwrap_err().to_string();
    assert!(e.contains("Couldn't find"), "{e}");
    assert_eq!(read("status"), "canvas 1");
    // Moved within the window, and the window moved too.
    control(by_id("shift"), ControlOp::Click, "", 3).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    control(by_look.clone(), ControlOp::Click, "", 3).unwrap();
    assert_eq!(read("status"), "canvas 2");

    // One step does it all: minimized, it's restored and the button found by its look.
    control(by_id("shift"), ControlOp::Click, "", 3).unwrap();
    ui::keyboard(KeyboardOp::Press, "Alt+Space, N", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    control(by_look.clone(), ControlOp::Click, "", 5).unwrap();
    assert_eq!(read("status"), "canvas 3");
    // And from the tray.
    control(by_id("shift"), ControlOp::Click, "", 3).unwrap();
    ui::keyboard(KeyboardOp::Press, "Alt+F4", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    control(by_look, ControlOp::Click, "", 5).unwrap();
    assert_eq!(read("status"), "canvas 4");

    record_and_replay(&c, find_canvas.unwrap() + 30);

    // Minimized, then closed to the tray.
    ui::keyboard(KeyboardOp::Press, "Alt+Space, N", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(ui::show_app(&target(), "", &c).unwrap().starts_with("Brought to the front"));
    ui::keyboard(KeyboardOp::Press, "Alt+F4", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    let how = ui::show_app(&target(), "", &c).unwrap();
    assert!(how.starts_with("Opened from the tray"), "{how}");
    control(by_id("press"), ControlOp::Click, "", 3).unwrap();
    assert!(read("status").starts_with("pressed "));

    // Not running at all: the step starts it.
    drop(_app);
    let path = exe.to_string_lossy();
    ui::use_control(&target(), &path, &by_id("press"), ControlOp::Click, "", Duration::from_secs(10), &c).unwrap();
    assert_eq!(read("status"), "pressed 1");
    let _ = Command::new("taskkill").args(["/F", "/IM", "ss-ui-fixture.exe"]).output();
}
