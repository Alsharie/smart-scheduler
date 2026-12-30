//! Smart Scheduler core: scheduling, automation execution, OS integration,
//! event monitoring, persistence and logging. Has no UI dependencies so it can
//! be hosted by the desktop app or a headless background service.

pub mod archive;
pub mod conditions;
pub mod db;
pub mod engine;
pub mod executor;
pub mod host;
pub mod keys;
pub mod model;
pub mod monitors;
pub mod picture;
pub mod platform;
pub mod record;
pub mod safety;
pub mod schedule;
pub mod secrets;
pub mod sound;
pub mod system_actions;
pub mod vars;

pub use engine::{BackupFile, Engine, StartOptions};
pub use host::{Change, Host};
