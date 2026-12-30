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
  int presses = 0;
  Button Make(string name, string text, int left, EventHandler onClick) {
    var b = new Button { Name = name, Text = text, Left = left, Top = 40, Width = 90 }; b.Click += onClick; Controls.Add(b); return b;
  }
  Fixture() {
    Text = "SS Fixture Window"; Width = 420; Height = 320; StartPosition = FormStartPosition.CenterScreen;
    Controls.Add(status); Controls.Add(box);
    Make("press", "Press me", 10, (s, e) => status.Text = "pressed " + (++presses));
    Make("twinA", "Twin", 110, null); Make("twinB", "Twin", 210, null);
    Make("off", "Disabled", 310, null).Enabled = false;
    var pad = new Panel { Name = "pad", Left = 10, Top = 150, Width = 360, Height = 100, BackColor = Color.SteelBlue };
    pad.MouseDown += (s, e) => status.Text = e.Button + " x" + e.Clicks;
    Controls.Add(pad);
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
    ui::use_control(&target(), &c, op, text, Duration::from_secs(secs), &CancellationToken::new())
}

fn read(id: &str) -> String {
    std::thread::sleep(Duration::from_millis(300));
    control(by_id(id), ControlOp::Read, "", 3).unwrap().1.unwrap()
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

    // Minimized, then closed to the tray.
    ui::keyboard(KeyboardOp::Press, "Alt+Space, N", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(ui::show_app(&target(), "", &c).unwrap().starts_with("Brought to the front"));
    ui::keyboard(KeyboardOp::Press, "Alt+F4", &target(), &c).unwrap();
    std::thread::sleep(Duration::from_millis(600));
    let e = control(by_id("press"), ControlOp::Click, "", 0).unwrap_err().to_string();
    assert!(e.contains("no open window"), "{e}");
    let how = ui::show_app(&target(), "", &c).unwrap();
    assert!(how.starts_with("Opened from the tray"), "{how}");
    control(by_id("press"), ControlOp::Click, "", 3).unwrap();
    assert_eq!(read("status"), "pressed 3");
}
