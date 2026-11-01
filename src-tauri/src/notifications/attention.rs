//! Per-session attention state (decisions D37–D39). Pure: callers pass the time and whether the
//! session's agent is focused, so every transition is unit-testable.

use std::time::{Duration, Instant};

pub use crate::domain::Attention;
use crate::domain::AttentionReason;

/// Unfocused output needed before silence counts as "went quiet".
pub const QUIET_MIN_BYTES: u64 = 4 * 1024;
/// Minimum time between two OS notifications for one session.
pub const NOTIFY_INTERVAL: Duration = Duration::from_secs(10);

/// The result of raising a signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// Nothing changed (focused, weaker than the current reason, or a repeat).
    Ignored,
    /// The attention state changed; `notify` says whether an OS notification is due.
    Changed { notify: bool },
}

#[derive(Debug, Default)]
pub struct Tracker {
    current: Option<Attention>,
    unfocused_bytes: u64,
    last_output: Option<Instant>,
    last_notified: Option<Instant>,
}

impl Tracker {
    pub fn current(&self) -> Option<&Attention> {
        self.current.as_ref()
    }

    pub fn raise(
        &mut self,
        reason: AttentionReason,
        message: Option<String>,
        focused: bool,
        now: Instant,
        now_ms: u64,
    ) -> Raised {
        if focused {
            return Raised::Ignored;
        }
        let strength = reason.strength();
        let upgrade = match &self.current {
            None => true,
            Some(current) if strength < current.strength => return Raised::Ignored,
            Some(current) if current.reason == reason && current.message == message => {
                return Raised::Ignored;
            }
            Some(current) => strength > current.strength,
        };
        self.current = Some(Attention {
            reason,
            strength,
            message,
            since_ms: now_ms,
        });
        let notify = upgrade
            && self
                .last_notified
                .is_none_or(|t| now.duration_since(t) >= NOTIFY_INTERVAL);
        if notify {
            self.last_notified = Some(now);
        }
        Raised::Changed { notify }
    }

    /// Focus, stop or exit. Returns whether there was attention to clear.
    pub fn clear(&mut self) -> bool {
        self.unfocused_bytes = 0;
        self.current.take().is_some()
    }

    /// Counts output for quiet detection; output the user is watching doesn't count.
    pub fn output(&mut self, bytes: usize, focused: bool, now: Instant) {
        self.last_output = Some(now);
        self.unfocused_bytes = if focused {
            0
        } else {
            self.unfocused_bytes.saturating_add(bytes as u64)
        };
    }

    /// Raises `Quiet` once unfocused output has been silent for `quiet_after`.
    pub fn tick(
        &mut self,
        focused: bool,
        quiet_after: Option<Duration>,
        now: Instant,
        now_ms: u64,
    ) -> Raised {
        let Some(quiet_after) = quiet_after else {
            return Raised::Ignored;
        };
        let silent = self
            .last_output
            .is_some_and(|t| now.duration_since(t) >= quiet_after);
        if focused || !silent || self.unfocused_bytes < QUIET_MIN_BYTES {
            return Raised::Ignored;
        }
        self.unfocused_bytes = 0;
        self.raise(AttentionReason::Quiet, None, false, now, now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Strength;
    use AttentionReason::*;

    const QUIET: Option<Duration> = Some(Duration::from_secs(20));

    fn at(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    #[test]
    fn hook_event_on_unfocused_session_raises_and_notifies() {
        let mut t = Tracker::default();
        let now = Instant::now();
        let raised = t.raise(Permission, Some("Bash".into()), false, now, 5);
        assert_eq!(raised, Raised::Changed { notify: true });
        assert_eq!(
            t.current(),
            Some(&Attention {
                reason: Permission,
                strength: Strength::Hook,
                message: Some("Bash".into()),
                since_ms: 5,
            })
        );
    }

    #[test]
    fn focused_session_ignores_events() {
        let mut t = Tracker::default();
        assert_eq!(
            t.raise(TurnComplete, None, true, Instant::now(), 0),
            Raised::Ignored
        );
        assert_eq!(t.current(), None);
    }

    #[test]
    fn clearing_on_focus() {
        let mut t = Tracker::default();
        t.raise(TurnComplete, None, false, Instant::now(), 0);
        assert!(t.clear());
        assert_eq!(t.current(), None);
        assert!(!t.clear());
    }

    #[test]
    fn fallback_never_replaces_a_hook_event() {
        let mut t = Tracker::default();
        let now = Instant::now();
        t.raise(Permission, None, false, now, 0);
        assert_eq!(t.raise(Bell, None, false, now, 1), Raised::Ignored);
        assert_eq!(t.raise(Quiet, None, false, now, 1), Raised::Ignored);
        assert_eq!(t.current().unwrap().reason, Permission);
    }

    #[test]
    fn hook_event_upgrades_a_fallback_and_notifies_again_after_the_interval() {
        let mut t = Tracker::default();
        let start = Instant::now();
        assert_eq!(
            t.raise(Bell, None, false, start, 0),
            Raised::Changed { notify: true }
        );
        // Upgrade inside the debounce interval: state changes, no second notification.
        assert_eq!(
            t.raise(TurnComplete, None, false, at(start, 2), 2),
            Raised::Changed { notify: false }
        );
        assert_eq!(t.current().unwrap().strength, Strength::Hook);

        let mut t = Tracker::default();
        t.raise(Quiet, None, false, start, 0);
        assert_eq!(
            t.raise(Permission, None, false, at(start, 11), 11),
            Raised::Changed { notify: true }
        );
    }

    #[test]
    fn same_strength_replaces_without_notifying_and_repeats_are_ignored() {
        let mut t = Tracker::default();
        let now = Instant::now();
        t.raise(TurnComplete, None, false, now, 0);
        assert_eq!(
            t.raise(Input, Some("idle".into()), false, at(now, 60), 60),
            Raised::Changed { notify: false }
        );
        assert_eq!(t.current().unwrap().reason, Input);
        assert_eq!(
            t.raise(Input, Some("idle".into()), false, at(now, 61), 61),
            Raised::Ignored
        );
        t.raise(Bell, None, false, now, 0);
        assert_eq!(t.current().unwrap().reason, Input);
    }

    #[test]
    fn notifications_are_debounced_across_episodes() {
        let mut t = Tracker::default();
        let start = Instant::now();
        assert_eq!(
            t.raise(TurnComplete, None, false, start, 0),
            Raised::Changed { notify: true }
        );
        t.clear();
        assert_eq!(
            t.raise(TurnComplete, None, false, at(start, 3), 3),
            Raised::Changed { notify: false }
        );
        t.clear();
        assert_eq!(
            t.raise(TurnComplete, None, false, at(start, 10), 10),
            Raised::Changed { notify: true }
        );
    }

    #[test]
    fn quiet_after_unfocused_activity() {
        let mut t = Tracker::default();
        let start = Instant::now();
        t.output(QUIET_MIN_BYTES as usize, false, start);
        assert_eq!(t.tick(false, QUIET, at(start, 19), 19), Raised::Ignored);
        assert_eq!(
            t.tick(false, QUIET, at(start, 20), 20),
            Raised::Changed { notify: true }
        );
        assert_eq!(t.current().unwrap().reason, Quiet);
        assert_eq!(t.current().unwrap().strength, Strength::Fallback);
        // Fires once per burst of activity.
        t.clear();
        assert_eq!(t.tick(false, QUIET, at(start, 40), 40), Raised::Ignored);
    }

    #[test]
    fn quiet_needs_enough_unfocused_output_and_an_enabled_setting() {
        let start = Instant::now();
        let mut small = Tracker::default();
        small.output(100, false, start);
        assert_eq!(small.tick(false, QUIET, at(start, 60), 60), Raised::Ignored);

        // Output while focused (the user typing) resets the count.
        let mut watched = Tracker::default();
        watched.output(QUIET_MIN_BYTES as usize, false, start);
        watched.output(10, true, at(start, 1));
        assert_eq!(
            watched.tick(false, QUIET, at(start, 60), 60),
            Raised::Ignored
        );

        let mut disabled = Tracker::default();
        disabled.output(QUIET_MIN_BYTES as usize, false, start);
        assert_eq!(
            disabled.tick(false, None, at(start, 60), 60),
            Raised::Ignored
        );
        assert_eq!(
            disabled.tick(true, QUIET, at(start, 60), 60),
            Raised::Ignored
        );
        assert_eq!(disabled.current(), None);
    }
}
