//! Thin Tauri command layer: argument shaping and error-to-message mapping only.

pub mod agents;
pub mod git;
pub mod projects;
pub mod sessions;

/// Errors reach the frontend as their user-readable `Display` text.
fn user_error(error: impl std::fmt::Display) -> String {
    let message = error.to_string();
    tracing::warn!(%message, "command failed");
    message
}
