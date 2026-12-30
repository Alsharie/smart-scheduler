//! Turns what someone does on the screen into steps. The platform's recorder reports
//! clicks and keys (see `platform/record_windows.rs`); this decides what they become.

use std::collections::BTreeSet;

use serde::Serialize;

use crate::model::{Action, KeyboardOp, WindowTarget};

pub const MAX_STEPS: usize = 200;
/// How many shortcuts one step may press (see `keys::parse`).
const MAX_KEYS: usize = 50;

/// Something the user did that didn't become a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftOut {
    /// Typing in a password field.
    Passwords,
    /// Dragging with the mouse.
    Drags,
    /// Keys without a name a step can use.
    Keys,
    /// Whatever came after the step limit.
    TooMany,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub actions: Vec<Action>,
    pub left_out: Vec<LeftOut>,
}

/// Characters typed one after another, without a click or another key in between.
#[derive(Default)]
struct Typing {
    /// The step holding them, once there is something to hold.
    id: Option<u64>,
    /// Part of it went into a password field, so none of it is kept.
    secret: bool,
}

#[derive(Default)]
pub struct Recorder {
    steps: Vec<(u64, Action)>,
    next_id: u64,
    typing: Option<Typing>,
    /// The app the last step worked with, which is in front when the next one runs.
    current: String,
    left_out: BTreeSet<LeftOut>,
}

impl Recorder {
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    pub fn last(&self) -> Option<&Action> {
        self.steps.last().map(|(_, a)| a)
    }

    pub fn leave_out(&mut self, what: LeftOut) {
        self.left_out.insert(what);
    }

    fn push(&mut self, action: Action) -> u64 {
        self.next_id += 1;
        if self.steps.len() < MAX_STEPS {
            self.steps.push((self.next_id, action));
        } else {
            self.leave_out(LeftOut::TooMany);
        }
        self.next_id
    }

    /// The user brought this app to the front.
    pub fn show(&mut self, window: WindowTarget, launch: &str) {
        self.typing = None;
        if self.current != window.process {
            self.current = window.process.clone();
            self.push(Action::ShowApp { window, launch: launch.into() });
        }
    }

    /// A press on something recognised. Such a step opens the app itself.
    pub fn press_control(&mut self, action: Action, process: &str) -> u64 {
        self.typing = None;
        self.current = process.into();
        self.push(action)
    }

    /// A click on a position, which needs the app to be open already.
    pub fn click_position(&mut self, action: Action, window: &WindowTarget, launch: &str) -> u64 {
        self.show(window.clone(), launch);
        self.push(action)
    }

    /// Replace a step once more is known about it. Does nothing if it's gone.
    pub fn replace(&mut self, id: u64, action: Action, launch: &str) {
        let Some(i) = self.steps.iter().position(|s| s.0 == id) else { return };
        // A click on a position doesn't open the app, unlike the press it replaces.
        if let Action::Mouse { window, .. } = &action {
            let before = i.checked_sub(1).and_then(|b| window_of(&self.steps[b].1));
            if before.is_none_or(|w| w.process != window.process) {
                self.next_id += 1;
                let show = Action::ShowApp { window: window.clone(), launch: launch.into() };
                self.steps.insert(i, (self.next_id, show));
                self.steps[i + 1].1 = action;
                return;
            }
        }
        self.steps[i].1 = action;
    }

    pub fn remove(&mut self, id: u64) {
        self.steps.retain(|s| s.0 != id);
    }

    pub fn text(&mut self, text: &str, secret: bool, window: &WindowTarget, launch: &str) {
        let mut run = self.typing.take().unwrap_or_default();
        if secret || run.secret {
            run.secret = true;
            if let Some(id) = run.id.take() {
                self.remove(id);
            }
            self.leave_out(LeftOut::Passwords);
        } else if let Some((_, Action::Keyboard { value, .. })) =
            run.id.and_then(|id| self.steps.iter_mut().find(|s| s.0 == id))
        {
            value.push_str(text);
        } else {
            self.show(window.clone(), launch);
            let action = Action::Keyboard { op: KeyboardOp::Type, value: text.into(), window: window.clone() };
            run.id = Some(self.push(action));
        }
        self.typing = Some(run);
    }

    /// Backspace corrects what was just typed instead of becoming a step.
    pub fn backspace(&mut self, window: &WindowTarget, launch: &str) {
        match &mut self.typing {
            Some(run) if run.secret => {}
            Some(Typing { id: Some(id), .. }) => {
                let id = *id;
                let Some((_, Action::Keyboard { value, .. })) = self.steps.iter_mut().find(|s| s.0 == id) else {
                    return;
                };
                value.pop();
                if value.is_empty() {
                    self.remove(id);
                    self.typing = None;
                }
            }
            _ => self.keys("Backspace", window, launch),
        }
    }

    /// A shortcut or a named key such as `Ctrl+S` or `Enter`.
    pub fn keys(&mut self, keys: &str, window: &WindowTarget, launch: &str) {
        self.typing = None;
        if let Some((_, Action::Keyboard { op: KeyboardOp::Press, value, window: w })) = self.steps.last_mut() {
            if w == window && value.split(',').count() < MAX_KEYS {
                value.push_str(", ");
                value.push_str(keys);
                return;
            }
        }
        if !window.is_empty() {
            self.show(window.clone(), launch);
        }
        self.push(Action::Keyboard { op: KeyboardOp::Press, value: keys.into(), window: window.clone() });
    }

    pub fn finish(self) -> Recording {
        Recording {
            actions: self.steps.into_iter().map(|(_, a)| a).collect(),
            left_out: self.left_out.into_iter().collect(),
        }
    }
}

fn window_of(a: &Action) -> Option<&WindowTarget> {
    match a {
        Action::ShowApp { window, .. }
        | Action::UseControl { window, .. }
        | Action::Mouse { window, .. }
        | Action::Keyboard { window, .. } => Some(window),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> WindowTarget {
        WindowTarget { process: name.into(), title: String::new() }
    }

    fn texts(r: Recorder) -> Vec<String> {
        r.finish()
            .actions
            .iter()
            .map(|a| match a {
                Action::Keyboard { op: KeyboardOp::Type, value, .. } => format!("type {value}"),
                Action::Keyboard { value, .. } => format!("keys {value}"),
                Action::ShowApp { window, .. } => format!("show {}", window.process),
                _ => "other".into(),
            })
            .collect()
    }

    #[test]
    fn typing_becomes_one_step_per_field() {
        let (mut r, w) = (Recorder::default(), app("a.exe"));
        for c in ["H", "e", "y", "y"] {
            r.text(c, false, &w, "");
        }
        r.backspace(&w, "");
        r.keys("Tab", &w, "");
        r.keys("Enter", &w, "");
        r.text("x", false, &w, "");
        r.backspace(&w, "");
        r.backspace(&w, "");
        r.text("1", false, &app("b.exe"), "");
        assert_eq!(
            texts(r),
            ["show a.exe", "type Hey", "keys Tab, Enter, Backspace", "show b.exe", "type 1"],
            "the app is shown once, until another one is used"
        );
    }

    #[test]
    fn passwords_never_become_steps() {
        let (mut r, w) = (Recorder::default(), app("a.exe"));
        r.text("user", false, &w, "");
        r.keys("Tab", &w, "");
        // The first characters arrive before the field is known to be a password field,
        // and the last ones after the focus has moved on.
        r.text("s", false, &w, "");
        r.text("ecre", true, &w, "");
        r.backspace(&w, "");
        r.text("t", false, &w, "");
        r.keys("Enter", &w, "");
        r.text("after", false, &w, "");
        let done = r.finish();
        assert_eq!(done.left_out, [LeftOut::Passwords]);
        let all = serde_json::to_string(&done.actions).unwrap();
        assert!(all.contains("user") && all.contains("after") && !all.contains("ecre"), "{all}");
        assert_eq!(done.actions.len(), 4, "show, user, Tab + Enter, after: {all}");
    }

    #[test]
    fn a_position_click_opens_its_app_first() {
        let click =
            |w: &WindowTarget| Action::Mouse { op: crate::model::MouseOp::Click, x: 1, y: 2, window: w.clone() };
        let press = Action::Wait { seconds: 0 }; // stands for a press on a button
        let (mut r, a, b) = (Recorder::default(), app("a.exe"), app("b.exe"));
        let first = r.press_control(press.clone(), "a.exe");
        r.click_position(click(&a), &a, "");
        let gone = r.press_control(press, "b.exe");
        r.remove(gone);
        r.replace(first, click(&a), "a-path");
        r.replace(gone, click(&b), "");
        assert_eq!(texts(r), ["show a.exe", "other", "other"]);
    }

    #[test]
    fn stops_at_the_limit() {
        let mut r = Recorder::default();
        for i in 0..MAX_STEPS + 5 {
            r.show(app(&format!("{i}.exe")), "");
        }
        let done = r.finish();
        assert_eq!((done.actions.len(), done.left_out), (MAX_STEPS, vec![LeftOut::TooMany]));
    }
}
