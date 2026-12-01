//! The engine talks to its host (the Tauri app today, a headless daemon later)
//! only through this trait, so it never depends on a UI framework.

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Tasks,
    Runs,
    Settings,
    Engine,
}

pub trait Host: Send + Sync + 'static {
    /// Show a desktop notification.
    fn notify(&self, title: &str, body: &str);
    /// Something the UI displays has changed; the UI re-fetches.
    fn changed(&self, what: Change);
}

/// Host that does nothing; used by tests and headless tools.
pub struct NullHost;

impl Host for NullHost {
    fn notify(&self, _title: &str, _body: &str) {}
    fn changed(&self, _what: Change) {}
}
