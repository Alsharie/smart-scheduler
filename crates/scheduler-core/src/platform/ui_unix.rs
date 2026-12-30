//! Driving other apps is not implemented on this platform yet.

use std::time::Duration;

use anyhow::{bail, Result};
use tokio_util::sync::CancellationToken;

use crate::model::{Action, ControlOp, ControlTarget, KeyboardOp, MouseOp, PickedTarget, WindowTarget};

use crate::record::Recording;

const UNSUPPORTED: &str = "Controlling other apps is only available on Windows for now";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickKey {
    Choose,
    Cancel,
}

pub fn show_app(_target: &WindowTarget, _launch: &str, _cancel: &CancellationToken) -> Result<String> {
    bail!(UNSUPPORTED)
}

pub fn control_exists(_target: &WindowTarget, _control: &ControlTarget) -> Result<bool> {
    bail!(UNSUPPORTED)
}

pub fn use_control(
    _target: &WindowTarget,
    _launch: &str,
    _control: &ControlTarget,
    _op: ControlOp,
    _text: &str,
    _timeout: Duration,
    _cancel: &CancellationToken,
) -> Result<(String, Option<String>)> {
    bail!(UNSUPPORTED)
}

pub fn mouse(_op: MouseOp, _x: i32, _y: i32, _target: &WindowTarget, _cancel: &CancellationToken) -> Result<String> {
    bail!(UNSUPPORTED)
}

pub fn keyboard(_op: KeyboardOp, _value: &str, _target: &WindowTarget, _cancel: &CancellationToken) -> Result<String> {
    bail!(UNSUPPORTED)
}

pub fn pick_key() -> Option<PickKey> {
    None
}

pub fn target_at_cursor(_verify: bool) -> Result<Option<PickedTarget>> {
    bail!(UNSUPPORTED)
}

pub fn record(_stop: &dyn Fn() -> bool, _progress: &mut dyn FnMut(usize, Option<&Action>)) -> Result<Recording> {
    bail!(UNSUPPORTED)
}
