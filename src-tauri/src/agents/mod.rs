//! Running sessions, the providers that launch them, and the saved configuration they run.

pub mod configuration;
pub mod hierarchy;
pub mod providers;
pub mod session_manager;

pub use session_manager::{CreateSession, SessionError, SessionEvents, SessionManager};

pub mod worktrees;
