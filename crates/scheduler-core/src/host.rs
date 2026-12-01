//! The engine talks to its host (the Tauri app today, a headless daemon later)
//! only through this trait, so it never depends on a UI framework.

use serde::Serialize;

use crate::model::PromptRequest;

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
    /// Show an "Ask" step's question. Returns false when this host has no way
    /// to ask (headless); the step then fails instead of waiting forever.
    fn show_prompt(&self, _prompt: &PromptRequest) -> bool {
        false
    }
    /// The question was answered, timed out or its run was cancelled.
    fn close_prompt(&self, _id: &str) {}
}

/// Host that does nothing; used by tests and headless tools.
pub struct NullHost;

impl Host for NullHost {
    fn notify(&self, _title: &str, _body: &str) {}
    fn changed(&self, _what: Change) {}
}
