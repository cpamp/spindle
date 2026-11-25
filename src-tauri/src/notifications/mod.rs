//! Attention detection and notifications (Spec §7): provider hook events, terminal fallbacks,
//! per-session attention state, and OS notifications.

pub mod activity;
pub mod attention;
pub mod bell;
pub mod events;
pub mod hook;
pub mod status_line;
pub mod toast;
pub mod turns;

pub use attention::{Attention, Raised, Tracker};
pub use events::{AttentionReason, HookMessage, Strength};

/// An OS notification the app should show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub agent_id: String,
    pub title: String,
    pub body: String,
}

impl Notification {
    pub fn body_for(reason: AttentionReason, message: Option<&str>) -> String {
        match reason {
            AttentionReason::Permission => message.unwrap_or("Needs your permission").into(),
            AttentionReason::Input => message.unwrap_or("Waiting for your input").into(),
            AttentionReason::TurnComplete => "Finished its turn".into(),
            AttentionReason::Bell => "Rang the terminal bell (may need attention)".into(),
            AttentionReason::Quiet => "Output went quiet (may be waiting)".into(),
        }
    }
}
