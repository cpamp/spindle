//! Running sessions and the providers that launch them.

pub mod providers;
pub mod session_manager;

pub use session_manager::{CreateSession, SessionError, SessionEvents, SessionManager};
